mod agy;
mod agy_stream;
mod claude;
mod claude_stream;
mod cli;
mod codex;
mod codex_stream;
mod openai;
mod pi;
mod pi_stream;
mod prompt;
mod sse;

use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub use agy::{SessionBag as AgySessionBag, cleanup as cleanup_agy};
pub use cli::Agent;
pub use openai::chat_url;
pub use prompt::{FOLLOW_UP_SYSTEM_PROMPT, Message, Role, TurnRecord, build_follow_up_messages};

const TIMEOUT: Duration = Duration::from_secs(90);
const MAX_FRAME_BYTES: usize = 1024 * 1024;

pub enum Provider {
    Agent {
        kind: Agent,
        command: String,
        model: String,
        effort: String,
    },
    OpenAi {
        base_url: String,
        model: String,
        api_key: Option<String>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum AiError {
    #[error("请填写不含凭据、查询参数和片段的 HTTPS 服务地址。本机回环地址也可使用 HTTP。")]
    InvalidUrl,
    #[error("模型请求超时，请稍后重试。")]
    Timeout,
    #[error("无法连接模型服务或连接已中断，请检查网络和服务地址。")]
    Network,
    #[error("模型服务返回 HTTP {0}，请检查服务地址、模型、密钥和可用额度。")]
    Http(u16),
    #[error("找不到可执行的 {0}，请检查安装位置、执行路径和文件权限。")]
    Missing(&'static str),
    #[error("无法启动 {0}。{1}")]
    Start(&'static str, std::io::Error),
    #[error("与智能体通信失败。{0}")]
    Io(#[from] std::io::Error),
    #[error("{0} 执行失败。{1}")]
    Agent(&'static str, &'static str),
    #[error("模型服务返回了错误，请检查模型配置和可用额度。")]
    Rejected,
    #[error("无法解析模型服务返回的流式数据，请检查接口格式。")]
    InvalidStream,
    #[error("生成提前结束，结果可能不完整，请重试或缩短原文。")]
    Incomplete,
    #[error("模型服务没有返回内容，请重试。")]
    Empty,
}

#[cfg(test)]
pub async fn run(
    provider: Provider,
    system_prompt: &str,
    text: &str,
    cancel: CancellationToken,
    emit: impl Fn(&str) + Send + Sync,
) -> Result<(), AiError> {
    let messages = [Message::user(text)];
    run_messages(provider, system_prompt, &messages, cancel, emit, |_, _| {}).await
}

pub async fn run_messages(
    provider: Provider,
    system_prompt: &str,
    messages: &[Message],
    cancel: CancellationToken,
    emit: impl Fn(&str) + Send + Sync,
    on_session: impl Fn(&str, &str) + Send + Sync,
) -> Result<(), AiError> {
    if cancel.is_cancelled() {
        return Ok(());
    }
    let mut has_text = false;
    let mut forward = |delta: &str| {
        if !cancel.is_cancelled() && !delta.is_empty() {
            has_text |= !delta.trim().is_empty();
            emit(delta);
        }
    };
    match provider {
        Provider::Agent {
            kind,
            command,
            model,
            effort,
        } => {
            let bin = command.clone();
            let mut session = |id: &str| on_session(&bin, id);
            let process = kind
                .prepare(command, model, effort, system_prompt.to_owned())
                .await?;
            process
                .stream(system_prompt, messages, &cancel, &mut forward, &mut session)
                .await?;
        }
        Provider::OpenAi {
            base_url,
            model,
            api_key,
        } => {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return Ok(()),
                result = openai::stream(&base_url, &model, api_key.as_deref(), system_prompt, messages, &mut forward) => result?,
            }
        }
    }
    if !has_text && !cancel.is_cancelled() {
        return Err(AiError::Empty);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancellation_before_start_never_launches_a_provider() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let provider = Provider::Agent {
            kind: Agent::Claude,
            command: "/missing/claude".into(),
            model: String::new(),
            effort: String::new(),
        };
        run(provider, "Explain", "hello", cancel, |_| panic!())
            .await
            .unwrap();
    }
}
