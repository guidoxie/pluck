use rquickjs::{CatchResultExt, CaughtError, Context, Function, Runtime, Value};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Read},
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};
use tokio_util::sync::CancellationToken;

pub const TIMESTAMP_SCRIPT: &str = include_str!("tools/timestamp.js");
pub const JSON_SCRIPT: &str = include_str!("tools/json.js");
pub const WORKER: &str = "--pluck-tool-worker";
const MAX_SCRIPT: usize = 128 * 1024;
const MAX_INPUT: usize = 1024 * 1024;
const MAX_OUTPUT: usize = 2 * 1024 * 1024;
const TIME_LIMIT: Duration = Duration::from_secs(1);

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("脚本或原文过长，请缩短后重试。")]
    Input,
    #[error("脚本执行超时，请检查循环或缩短原文。")]
    Timeout,
    #[error("脚本执行已停止。")]
    Cancelled,
    #[error("本地工具进程异常退出，请检查脚本和内存用量。")]
    Worker,
    #[error("无法运行本地工具。{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Script(String),
}

#[derive(Deserialize, Serialize)]
struct Input {
    script: String,
    text: String,
}

impl Input {
    fn validate(&self) -> Result<(), ToolError> {
        if self.script.len() > MAX_SCRIPT || self.text.len() > MAX_INPUT {
            return Err(ToolError::Input);
        }
        Ok(())
    }
}

pub async fn run(
    script: String,
    text: String,
    cancel: CancellationToken,
) -> Result<String, ToolError> {
    let input = Input { script, text };
    input.validate()?;
    if cancel.is_cancelled() {
        return Err(ToolError::Cancelled);
    }

    // Start before Tauri, with no plugins, credentials or JS host bindings.
    // A child process also bounds time inside non-interruptible engine calls.
    let mut child = Command::new(std::env::current_exe()?)
        .arg(WORKER)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let transfer = async {
        let bytes = serde_json::to_vec(&input).map_err(|_| ToolError::Input)?;
        let mut stdin = child.stdin.take().ok_or(ToolError::Worker)?;
        stdin.write_all(&bytes).await?;
        drop(stdin);
        let mut output = Vec::new();
        child
            .stdout
            .take()
            .ok_or(ToolError::Worker)?
            .read_to_end(&mut output)
            .await?;
        if !child.wait().await?.success() {
            return Err(ToolError::Worker);
        }
        let result: Result<String, String> =
            serde_json::from_slice(&output).map_err(|_| ToolError::Worker)?;
        result.map_err(ToolError::Script)
    };
    let result = tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(ToolError::Cancelled),
        result = tokio::time::timeout(TIME_LIMIT + Duration::from_secs(1), transfer) => result.unwrap_or(Err(ToolError::Timeout)),
    };
    if child.id().is_some() {
        let _ = child.kill().await;
    }
    result
}

pub fn worker() {
    // JSON string escaping can expand a code point to six ASCII bytes.
    let reader = io::stdin()
        .lock()
        .take((6 * (MAX_INPUT + MAX_SCRIPT) + 128) as u64);
    let result = serde_json::from_reader(reader)
        .map_err(|_| ToolError::Input)
        .and_then(evaluate)
        .map_err(|err| err.to_string());
    let _ = serde_json::to_writer(io::stdout().lock(), &result);
}

fn evaluate(input: Input) -> Result<String, ToolError> {
    input.validate()?;
    let engine = Runtime::new().map_err(|_| ToolError::Worker)?;
    engine.set_memory_limit(24 * 1024 * 1024);
    engine.set_max_stack_size(512 * 1024);
    let start = Instant::now();
    engine.set_interrupt_handler(Some(Box::new(move || start.elapsed() >= TIME_LIMIT)));
    let context = Context::full(&engine).map_err(|_| ToolError::Worker)?;
    let result = context.with(|ctx| {
        let error = |cause: CaughtError<'_>| {
            if start.elapsed() >= TIME_LIMIT {
                return ToolError::Timeout;
            }
            let message = match cause {
                CaughtError::Exception(e) => e.message(),
                CaughtError::Value(v) => v.as_string().and_then(|s| s.to_string().ok()),
                _ => None,
            }
            .unwrap_or_else(|| "请检查脚本语法及内存用量。".into());
            ToolError::Script(format!(
                "脚本执行失败：{}",
                message.chars().take(300).collect::<String>()
            ))
        };
        ctx.eval::<(), _>(input.script).catch(&ctx).map_err(error)?;
        let transform: Function = ctx
            .eval("transform")
            .catch(&ctx)
            .map_err(|_| ToolError::Script("请定义 function transform(text) 函数。".into()))?;
        // Pass user text as a JS argument, never concatenate it into executable source.
        let result: Value = transform.call((input.text,)).catch(&ctx).map_err(error)?;
        let value = result
            .as_string()
            .ok_or_else(|| ToolError::Script("transform 必须返回字符串。".into()))?
            .to_string()
            .map_err(|_| ToolError::Script("结果无法转换为文本。".into()))?;
        if value.len() > MAX_OUTPUT || value.trim().is_empty() {
            return Err(ToolError::Script(
                "请返回非空文本，结果不能超过 2 MiB。".into(),
            ));
        }
        Ok(value)
    });
    // QuickJS built-ins can run past the deadline without polling the interrupt handler.
    enforce_time_limit(result, start.elapsed())
}

fn enforce_time_limit(
    result: Result<String, ToolError>,
    elapsed: Duration,
) -> Result<String, ToolError> {
    if elapsed >= TIME_LIMIT {
        return Err(ToolError::Timeout);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evaluate_text(script: &str, text: &str) -> Result<String, ToolError> {
        evaluate(Input {
            script: script.into(),
            text: text.into(),
        })
    }

    #[test]
    fn presets_run_in_the_embedded_engine_without_losing_data() {
        assert_eq!(
            evaluate_text(JSON_SCRIPT, r#"{"id":9007199254740993,"id":1e400}"#).unwrap(),
            "{\n  \"id\": 9007199254740993,\n  \"id\": 1e400\n}"
        );
        assert!(
            evaluate_text(JSON_SCRIPT, "{")
                .unwrap_err()
                .to_string()
                .contains("JSON")
        );
        let seconds = evaluate_text(TIMESTAMP_SCRIPT, "1700000000").unwrap();
        assert_eq!(seconds.len(), "YYYY-MM-DD HH:mm:ss".len());
        assert_eq!(
            evaluate_text(TIMESTAMP_SCRIPT, "1700000000123").unwrap(),
            format!("{seconds}.123")
        );
    }

    #[test]
    fn input_is_literal_and_globals_are_neither_shared_nor_privileged() {
        let text = "'; throw Error('hi'); // \\n \"\n";
        let script = "function transform(t) { globalThis.secret = 1; return t; }";
        assert_eq!(evaluate_text(script, text).unwrap(), text);
        let test = "function transform() {return [typeof secret, typeof fetch, typeof process, typeof require, typeof document, typeof navigator, typeof __TAURI_INTERNALS__].join(',');}";
        assert_eq!(
            evaluate_text(test, "x").unwrap(),
            ["undefined"; 7].join(",")
        );
    }

    #[test]
    fn invalid_scripts_and_oversized_inputs_are_rejected() {
        for code in [
            "",
            "function {",
            "function transform(){return 123}",
            "async function transform(){return 'a'}",
            "function transform(){ return 'x'.repeat(40*1024*1024); }",
        ] {
            assert!(evaluate_text(code, "input").is_err());
        }
        assert!(matches!(
            evaluate_text("", &"a".repeat(MAX_INPUT + 1)),
            Err(ToolError::Input)
        ));
    }

    #[test]
    fn late_results_are_rejected_even_without_an_interrupt() {
        let tick = Duration::from_nanos(1);
        assert_eq!(
            enforce_time_limit(Ok("ok".into()), TIME_LIMIT - tick).unwrap(),
            "ok"
        );
        for elapsed in [TIME_LIMIT, TIME_LIMIT + tick] {
            assert!(matches!(
                enforce_time_limit(Ok("late".into()), elapsed),
                Err(ToolError::Timeout)
            ));
        }
        assert!(matches!(
            enforce_time_limit(Err(ToolError::Script("late".into())), TIME_LIMIT),
            Err(ToolError::Timeout)
        ));
    }

    #[test]
    fn interrupt_terminates_a_loop() {
        assert!(matches!(
            evaluate_text("function transform() { while(true) {} }", "x"),
            Err(ToolError::Timeout)
        ));
    }

    #[tokio::test]
    async fn cancelled_task_does_not_spawn() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(matches!(
            run("".into(), "x".into(), cancel).await,
            Err(ToolError::Cancelled)
        ));
    }
}
