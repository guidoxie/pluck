use super::{AiError, Message, Role, TIMEOUT, sse::Decoder};
use reqwest::{Client, Url, redirect::Policy};
use serde_json::json;
use std::{net::IpAddr, time::Duration};

pub fn chat_url(base_url: &str) -> Result<Url, AiError> {
    let mut url = Url::parse(base_url.trim()).map_err(|_| AiError::InvalidUrl)?;
    let host = url.host_str().ok_or(AiError::InvalidUrl)?;
    let local = host == "localhost"
        || host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    if !(url.scheme() == "https" || (url.scheme() == "http" && local))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AiError::InvalidUrl);
    }
    url.set_path(&format!(
        "{}/chat/completions",
        url.path().trim_end_matches('/')
    ));
    Ok(url)
}

// Do not forward server response bodies or request details to the WebView.
impl From<reqwest::Error> for AiError {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else {
            Self::Network
        }
    }
}

pub(super) async fn stream(
    base_url: &str,
    model: &str,
    api_key: Option<&str>,
    system_prompt: &str,
    messages: &[Message],
    emit: &mut impl FnMut(&str),
) -> Result<(), AiError> {
    let url = chat_url(base_url)?;
    let mut builder = Client::builder()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(15))
        .timeout(TIMEOUT);
    if url.scheme() == "http" {
        builder = builder.no_proxy();
    }
    let mut payload_messages = Vec::with_capacity(messages.len() + 1);
    payload_messages.push(json!({"role": "system", "content": system_prompt}));
    for message in messages {
        let role = match message.role {
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        payload_messages.push(json!({"role": role, "content": message.content}));
    }
    let mut request = builder
        .build()?
        .post(url)
        .header("Accept", "text/event-stream")
        .json(&json!({
            "model": model,
            "stream": true,
            "messages": payload_messages,
        }));
    if let Some(key) = api_key.filter(|key| !key.is_empty()) {
        request = request.bearer_auth(key);
    }
    let mut response = request.send().await?;
    if !response.status().is_success() {
        return Err(AiError::Http(response.status().as_u16()));
    }

    let mut decoder = Decoder::default();
    while let Some(bytes) = response.chunk().await? {
        if decoder.push(&bytes, emit)? {
            return Ok(());
        }
    }
    decoder.finish(emit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{Provider, run};
    use std::sync::Mutex;
    use tokio::{
        io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
        time::timeout,
    };
    use tokio_util::sync::CancellationToken;

    #[test]
    fn endpoint_preserves_prefix_and_allows_plain_http_only_for_loopback() {
        for origin in [
            "https://example.com",
            "http://127.0.0.1:1234",
            "http://localhost",
            "http://[::1]",
        ] {
            let url = chat_url(&format!("{origin}/api/v1/")).unwrap();
            assert_eq!(url.as_str(), format!("{origin}/api/v1/chat/completions"));
        }
        for invalid in [
            "http://example.com",
            "http://localhost.example.com",
            "https://user:pwd@example.com",
            "ftp://localhost",
            "https://example.com?key=secret",
            "https://example.com/#x",
        ] {
            assert!(matches!(chat_url(invalid), Err(AiError::InvalidUrl)));
        }
    }

    async fn mock_service(
        response: &str,
    ) -> (
        Provider,
        tokio::task::JoinHandle<(String, serde_json::Value)>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let provider = Provider::OpenAi {
            base_url: format!("http://{}/v1", listener.local_addr().unwrap()),
            model: "demo".into(),
            api_key: Some("fake-key".into()),
        };
        let response = response.to_owned();
        let handle = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(stream);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut headers).await.unwrap(), 0);
            }
            let lowercase = headers.to_ascii_lowercase();
            let length = lowercase
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "))
                .unwrap()
                .parse()
                .unwrap();
            let mut body = vec![0; length];
            reader.read_exact(&mut body).await.unwrap();
            reader
                .get_mut()
                .write_all(response.as_bytes())
                .await
                .unwrap();
            (lowercase, serde_json::from_slice(&body).unwrap())
        });
        (provider, handle)
    }

    #[tokio::test]
    async fn posts_user_text_separately_and_emits_only_content() {
        let (provider, server) = mock_service(concat!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}\n\n",
            "data: [DONE]\n\n"
        ))
        .await;
        let text = "Hello\n\"{{text}}\"";
        let output = Mutex::new(String::new());
        let prompt = "Explain {{text}} literally";
        run(provider, prompt, text, CancellationToken::new(), |s| {
            output.lock().unwrap().push_str(s)
        })
        .await
        .unwrap();
        let (headers, body) = server.await.unwrap();
        assert!(headers.starts_with("post /v1/chat/completions "));
        assert!(headers.contains("authorization: bearer fake-key"));
        assert_eq!(
            body["messages"],
            json!([
                {"role": "system", "content": prompt},
                {"role": "user", "content": text},
            ])
        );
        assert_eq!(body["stream"], true);
        assert_eq!(body["model"], "demo");
        assert_eq!(output.into_inner().unwrap(), "你好");
    }

    #[tokio::test]
    async fn posts_multi_turn_follow_up_messages_in_order() {
        let (provider, server) = mock_service(concat!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"因为语境\"}}]}\n\n",
            "data: [DONE]\n\n"
        ))
        .await;
        let messages = vec![
            Message::user("hello"),
            Message::assistant("你好"),
            Message::user("为什么？"),
        ];
        let output = Mutex::new(String::new());
        crate::ai::run_messages(
            provider,
            "Follow up",
            &messages,
            CancellationToken::new(),
            |s| output.lock().unwrap().push_str(s),
            |_, _| {},
        )
        .await
        .unwrap();
        let (_, body) = server.await.unwrap();
        assert_eq!(
            body["messages"],
            json!([
                {"role": "system", "content": "Follow up"},
                {"role": "user", "content": "hello"},
                {"role": "assistant", "content": "你好"},
                {"role": "user", "content": "为什么？"},
            ])
        );
        assert_eq!(output.into_inner().unwrap(), "因为语境");
    }

    #[tokio::test]
    async fn rejects_redirects_without_forwarding_private_data() {
        let (provider, server) = mock_service(
            "HTTP/1.1 307 Redirect\r\nLocation: /other\r\nConnection: close\r\n\r\nfake-key",
        )
        .await;
        let error = run(
            provider,
            "Explain",
            "test",
            CancellationToken::new(),
            |_| panic!(),
        )
        .await
        .unwrap_err();
        server.await.unwrap();
        assert!(matches!(error, AiError::Http(307)));
        assert!(!error.to_string().contains("fake-key"));
    }

    #[tokio::test]
    async fn cancels_while_waiting_for_response_headers() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cancel = CancellationToken::new();
        let provider = Provider::OpenAi {
            base_url: format!("http://{}", listener.local_addr().unwrap()),
            model: "demo".into(),
            api_key: None,
        };
        let task = tokio::spawn(run(
            provider,
            "Explain",
            "hello",
            cancel.clone(),
            |_| panic!(),
        ));
        let _socket = timeout(Duration::from_secs(5), listener.accept())
            .await
            .unwrap()
            .unwrap();
        cancel.cancel();
        timeout(Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}
