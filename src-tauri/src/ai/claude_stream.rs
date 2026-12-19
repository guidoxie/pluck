use super::AiError;
use serde_json::Value;

#[derive(Default)]
pub(super) struct Decoder {
    has_delta: bool,
    done: bool,
}

impl Decoder {
    pub fn line(&mut self, line: &[u8], emit: &mut impl FnMut(&str)) -> Result<(), AiError> {
        if line.iter().all(u8::is_ascii_whitespace) || self.done {
            return Ok(());
        }
        let item: Value = serde_json::from_slice(line).map_err(|_| AiError::InvalidStream)?;
        match item["type"].as_str() {
            Some("stream_event") => {
                let event = &item["event"];
                if event["type"] == "content_block_start"
                    && matches!(
                        event["content_block"]["type"].as_str(),
                        Some("tool_use" | "server_tool_use")
                    )
                {
                    return Err(AiError::Rejected);
                }
                if event["type"] == "content_block_delta" && event["delta"]["type"] == "text_delta"
                {
                    let text = event["delta"]["text"]
                        .as_str()
                        .ok_or(AiError::InvalidStream)?;
                    if !text.is_empty() {
                        self.has_delta = true;
                        emit(text);
                    }
                }
            }
            Some("result") => {
                if item["is_error"] == true
                    || item["subtype"].as_str().is_some_and(|s| s != "success")
                {
                    return Err(AiError::Rejected);
                }
                // The assistant and result records repeat the streamed answer.
                if !self.has_delta
                    && let Some(text) = item["result"].as_str()
                {
                    emit(text);
                }
                self.done = true;
            }
            Some("error") => return Err(AiError::Rejected),
            _ => {}
        }
        Ok(())
    }

    pub fn finish(self) -> Result<(), AiError> {
        if self.done {
            Ok(())
        } else {
            Err(AiError::Incomplete)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_reasoning_and_does_not_repeat_assistant_or_result() {
        let mut decoder = Decoder::default();
        let mut output = Vec::new();
        for line in [
            r#"{"type":"system","subtype":"init"}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"hidden"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"你"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"好"}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"你好"}]}}"#,
            r#"{"type":"result","subtype":"success","result":"你好","is_error":false}"#,
        ] {
            decoder
                .line(line.as_bytes(), &mut |s| output.push(s.to_owned()))
                .unwrap();
        }
        decoder.finish().unwrap();
        assert_eq!(output, ["你", "好"]);
    }

    #[test]
    fn rejects_error_results_malformed_or_truncated_output() {
        let mut decoder = Decoder::default();
        let mut emit = |_: &str| panic!();
        assert!(matches!(
            decoder.line(
                br#"{"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"tool_use"}}}"#,
                &mut emit
            ),
            Err(AiError::Rejected)
        ));
        assert!(matches!(
            decoder.line(
                br#"{"type":"result","is_error":true,"result":"secret"}"#,
                &mut emit
            ),
            Err(AiError::Rejected)
        ));
        assert!(matches!(
            decoder.line(b"not-json", &mut emit),
            Err(AiError::InvalidStream)
        ));
        assert!(matches!(decoder.finish(), Err(AiError::Incomplete)));
    }
}
