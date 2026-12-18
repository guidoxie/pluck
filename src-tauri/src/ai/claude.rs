use super::{AiError, MAX_FRAME_BYTES, TIMEOUT, claude_stream::Decoder};
use std::{env, ffi::OsString, path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{self, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStderr, ChildStdout, Command},
    time::timeout,
};
use tokio_util::sync::CancellationToken;

fn command_path() -> OsString {
    let mut paths: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|path| path.is_absolute())
        .collect();
    paths.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    if let Some(home) = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        paths.extend([home.join(".local/bin"), home.join(".cargo/bin")]);
    }
    env::join_paths(paths)
        .unwrap_or_else(|_| OsString::from("/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"))
}

fn command(bin: &str, model: &str, system_prompt: &str) -> Command {
    let mut cmd = Command::new(bin);
    cmd.args([
        "--print",
        "--safe-mode",
        "--tools",
        "",
        "--no-session-persistence",
        "--verbose",
        "--output-format",
        "stream-json",
        "--include-partial-messages",
        "--system-prompt",
        system_prompt,
    ])
    .env("PATH", command_path())
    .env("NO_COLOR", "1")
    .env("TERM", "dumb")
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
    if !model.is_empty() {
        cmd.args(["--model", model]);
    }
    cmd
}

pub(super) async fn stream(
    bin: &str,
    model: &str,
    system_prompt: &str,
    text: &str,
    cancel: &CancellationToken,
    emit: &mut impl FnMut(&str),
) -> Result<(), AiError> {
    let mut child = command(bin, model, system_prompt)
        .spawn()
        .map_err(AiError::Start)?;
    run(&mut child, text, cancel, TIMEOUT, emit).await
}

async fn run(
    child: &mut Child,
    input: &str,
    cancel: &CancellationToken,
    limit: Duration,
    emit: &mut impl FnMut(&str),
) -> Result<(), AiError> {
    let result = tokio::select! {
        biased;
        _ = cancel.cancelled() => Ok(()),
        result = timeout(limit, exchange(child, input, emit)) => result.unwrap_or(Err(AiError::Timeout)),
    };
    if child.id().is_some() {
        // Tokio's async kill also waits for the process, including on cancellation.
        child.kill().await?;
    }
    result
}

async fn exchange(
    child: &mut Child,
    input: &str,
    emit: &mut impl FnMut(&str),
) -> Result<(), AiError> {
    let mut stdin = child.stdin.take().ok_or(AiError::InvalidStream)?;
    let stdout = child.stdout.take().ok_or(AiError::InvalidStream)?;
    let stderr = child.stderr.take().ok_or(AiError::InvalidStream)?;
    // Drain both output pipes while writing. Dropping stdin signals EOF to --print.
    let (status, write, output, diagnostic) = tokio::join!(
        child.wait(),
        async move { stdin.write_all(input.as_bytes()).await },
        read_output(stdout, emit),
        read_diagnostic(stderr),
    );
    if !status?.success() {
        return Err(AiError::Claude(diagnostic?));
    }
    write?;
    output
}

async fn read_output(stdout: ChildStdout, emit: &mut impl FnMut(&str)) -> Result<(), AiError> {
    let mut reader = BufReader::new(stdout);
    let mut decoder = Decoder::default();
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = (&mut reader)
            .take(MAX_FRAME_BYTES as u64 + 1)
            .read_until(b'\n', &mut line)
            .await?;
        if read == 0 {
            return decoder.finish();
        }
        if read > MAX_FRAME_BYTES {
            return Err(AiError::InvalidStream);
        }
        decoder.line(&line, emit)?;
    }
}

async fn read_diagnostic(mut stderr: ChildStderr) -> io::Result<String> {
    let mut bytes = Vec::new();
    (&mut stderr).take(4096).read_to_end(&mut bytes).await?;
    io::copy(&mut stderr, &mut io::sink()).await?;
    let message = String::from_utf8_lossy(&bytes);
    if message.contains("unknown option") {
        return Ok("当前版本不支持所需的命令行参数，请升级 Claude Code。".into());
    }
    let first = message
        .lines()
        .find(|s| !s.trim().is_empty())
        .unwrap_or("请检查 Claude 的登录状态。");
    Ok(first
        .chars()
        .filter(|c| !c.is_control())
        .take(240)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(bin: &str, args: &[&str]) -> Child {
        Command::new(bin)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap()
    }

    #[test]
    fn disables_tools_and_session_persistence() {
        let prompt = "Explain {{text}}\n$(echo test)";
        let cmd = command("claude", "haiku", prompt);
        let args: Vec<_> = cmd.as_std().get_args().filter_map(|s| s.to_str()).collect();
        assert!(args.windows(2).any(|a| a == ["--system-prompt", prompt]));
        assert!(args.windows(2).any(|a| a == ["--model", "haiku"]));
        let default = command("claude", "", prompt);
        assert!(!default.as_std().get_args().any(|s| s == "--model"));
        assert!(args.windows(2).any(|a| a == ["--tools", ""]));
        for flag in [
            "--safe-mode",
            "--no-session-persistence",
            "--include-partial-messages",
        ] {
            assert!(args.contains(&flag));
        }
        let paths: Vec<_> = env::split_paths(&command_path()).collect();
        assert!(paths.contains(&PathBuf::from("/opt/homebrew/bin")));
        assert!(paths.iter().all(|p| p.is_absolute()));
    }

    #[tokio::test]
    async fn sends_stdin_literally_and_accepts_result_only_output() {
        let mut child = process("/bin/cat", &[]);
        let mut output = String::new();
        let input = r#"{"type":"result","result":"$(echo test)\n\"{{text}}\""}"#;
        run(
            &mut child,
            input,
            &CancellationToken::new(),
            Duration::from_secs(5),
            &mut |s| output.push_str(s),
        )
        .await
        .unwrap();
        assert_eq!(output, "$(echo test)\n\"{{text}}\"");
        assert!(child.id().is_none());
    }

    #[tokio::test]
    async fn cancellation_reaps_child_even_with_blocked_stdin() {
        let mut child = process("/bin/sleep", &["30"]);
        let cancel = CancellationToken::new();
        let input = "a".repeat(1024 * 1024);
        let mut emit = |_: &str| panic!();
        let (result, _) = tokio::join!(
            run(
                &mut child,
                &input,
                &cancel,
                Duration::from_secs(5),
                &mut emit
            ),
            async {
                tokio::time::sleep(Duration::from_millis(20)).await;
                cancel.cancel();
            }
        );
        result.unwrap();
        assert!(child.id().is_none());
    }

    #[tokio::test]
    async fn timeout_reaps_child() {
        let mut child = process("/bin/sleep", &["30"]);
        let result = run(
            &mut child,
            "hello",
            &CancellationToken::new(),
            Duration::from_millis(20),
            &mut |_| panic!(),
        )
        .await;
        assert!(matches!(result, Err(AiError::Timeout)));
        assert!(child.id().is_none());
    }
}
