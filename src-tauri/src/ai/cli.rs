use super::{
    AiError, MAX_FRAME_BYTES, Message, TIMEOUT, agy, agy_stream, claude, claude_stream, codex,
    codex_stream, pi, pi_stream, prompt,
};
use crate::{agents, macos};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{self, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStderr, ChildStdout, Command},
    time::timeout,
};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy)]
pub enum Agent {
    Claude,
    Codex,
    Pi,
    Agy,
}

pub(super) struct Process {
    agent: Agent,
    command: Command,
    // Don't load local workspace instructions, tools or hooks from the active project.
    _workspace: tempfile::TempDir,
}

impl Agent {
    fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Pi => "Pi",
            Self::Agy => "Antigravity",
        }
    }

    pub(super) async fn prepare(
        self,
        bin: String,
        model: String,
        effort: String,
        prompt: String,
    ) -> Result<Process, AiError> {
        tokio::task::spawn_blocking(move || {
            let path = agents::resolve(&bin).ok_or(AiError::Missing(self.name()))?;
            let workspace = tempfile::tempdir()?;
            let mut command = Command::new(path);
            match self {
                Self::Claude => claude::configure(&mut command, &prompt, &effort),
                Self::Codex => codex::configure(&mut command, &prompt, &effort),
                Self::Pi => pi::configure(&mut command, &prompt, &effort),
                Self::Agy => agy::configure(&mut command, &effort),
            }
            if !model.is_empty() {
                command.args(["--model", &model]);
            }
            command
                .current_dir(workspace.path())
                .env("PATH", agents::command_path())
                .env("NO_COLOR", "1")
                .env("TERM", "dumb")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .process_group(0)
                .kill_on_drop(true);
            Ok(Process {
                agent: self,
                command,
                _workspace: workspace,
            })
        })
        .await
        .map_err(|e| AiError::Start(self.name(), io::Error::other(e)))?
    }
}

impl Process {
    pub(super) async fn stream(
        mut self,
        system_prompt: &str,
        messages: &[Message],
        cancel: &CancellationToken,
        emit: &mut impl FnMut(&str),
        on_session: &mut impl FnMut(&str),
    ) -> Result<(), AiError> {
        if cancel.is_cancelled() {
            return Ok(());
        }
        let input = match self.agent {
            Agent::Agy => agy::encode_input(system_prompt, messages)?,
            Agent::Claude | Agent::Codex | Agent::Pi => prompt::format_cli_input(messages),
        };
        let mut child = self
            .command
            .spawn()
            .map_err(|e| AiError::Start(self.agent.name(), e))?;
        run(
            self.agent, &mut child, &input, cancel, TIMEOUT, emit, on_session,
        )
        .await
    }
}

async fn run(
    agent: Agent,
    child: &mut Child,
    input: &str,
    cancel: &CancellationToken,
    limit: Duration,
    emit: &mut impl FnMut(&str),
    on_session: &mut impl FnMut(&str),
) -> Result<(), AiError> {
    let result = tokio::select! {
        biased;
        _ = cancel.cancelled() => Ok(()),
        result = timeout(limit, exchange(agent, child, input, emit, on_session)) => result.unwrap_or(Err(AiError::Timeout)),
    };
    if child.id().is_some() {
        macos::stop_agent_group(child);
        child.kill().await?;
    }
    result
}

async fn exchange(
    agent: Agent,
    child: &mut Child,
    input: &str,
    emit: &mut impl FnMut(&str),
    on_session: &mut impl FnMut(&str),
) -> Result<(), AiError> {
    let mut stdin = child.stdin.take().ok_or(AiError::InvalidStream)?;
    let stdout = child.stdout.take().ok_or(AiError::InvalidStream)?;
    let stderr = child.stderr.take().ok_or(AiError::InvalidStream)?;
    // Stop the whole group immediately on forbidden tool events or broken frames.
    // Defer EOF and broken-pipe errors to preserve the CLI's startup diagnostics.
    let (write, decoder, diagnostic) = tokio::try_join!(
        async move { Ok::<_, AiError>(stdin.write_all(input.as_bytes()).await) },
        read_output(agent, stdout, emit, on_session),
        read_diagnostic(stderr),
    )?;
    if !child.wait().await?.success() {
        return Err(AiError::Agent(agent.name(), diagnostic));
    }
    write?;
    match decoder {
        Decoder::Claude(state) => state.finish(),
        Decoder::Codex(state) => state.finish(),
        Decoder::Pi(state) => state.finish(),
        Decoder::Agy(state) => state.finish(),
    }
}

enum Decoder {
    Claude(claude_stream::Decoder),
    Codex(codex_stream::Decoder),
    Pi(pi_stream::Decoder),
    Agy(agy_stream::Decoder),
}

async fn read_output(
    agent: Agent,
    stdout: ChildStdout,
    emit: &mut impl FnMut(&str),
    on_session: &mut impl FnMut(&str),
) -> Result<Decoder, AiError> {
    let mut reader = BufReader::new(stdout);
    let mut decoder = match agent {
        Agent::Claude => Decoder::Claude(Default::default()),
        Agent::Codex => Decoder::Codex(Default::default()),
        Agent::Pi => Decoder::Pi(Default::default()),
        Agent::Agy => Decoder::Agy(Default::default()),
    };
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = (&mut reader)
            .take(MAX_FRAME_BYTES as u64 + 1)
            .read_until(b'\n', &mut line)
            .await?;
        if read == 0 {
            return Ok(decoder);
        }
        if read > MAX_FRAME_BYTES {
            return Err(AiError::InvalidStream);
        }
        match &mut decoder {
            Decoder::Claude(state) => state.line(&line, emit),
            Decoder::Codex(state) => state.line(&line, emit),
            Decoder::Pi(state) => state.line(&line, emit),
            Decoder::Agy(state) => state.line(&line, emit, on_session),
        }?;
    }
}

async fn read_diagnostic(mut stderr: ChildStderr) -> Result<&'static str, AiError> {
    let mut bytes = Vec::new();
    (&mut stderr).take(4096).read_to_end(&mut bytes).await?;
    io::copy(&mut stderr, &mut io::sink()).await?;
    // Diagnostics may echo user input, paths or account information.
    let message = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
    if [
        "unknown option",
        "unexpected argument",
        "unknown flag",
        "unknown feature",
        "unknown argument",
    ]
    .iter()
    .any(|msg| message.contains(msg))
    {
        return Ok("当前版本不支持所需的命令行参数，请升级智能体。");
    }
    Ok("请检查终端中的登录状态、模型和推理强度设置。")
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
            .process_group(0)
            .kill_on_drop(true)
            .spawn()
            .unwrap()
    }

    #[tokio::test]
    async fn sends_stdin_literally_and_accepts_result_only_output() {
        let mut child = process("/bin/cat", &[]);
        let mut output = String::new();
        let input = r#"{"type":"result","result":"$(echo test)\n\"{{text}}\""}"#;
        run(
            Agent::Claude,
            &mut child,
            input,
            &CancellationToken::new(),
            Duration::from_secs(5),
            &mut |s| output.push_str(s),
            &mut |_| {},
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
        let mut on_session = |_: &str| {};
        let (result, _) = tokio::join!(
            run(
                Agent::Claude,
                &mut child,
                &input,
                &cancel,
                Duration::from_secs(5),
                &mut emit,
                &mut on_session,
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
            Agent::Claude,
            &mut child,
            "hello",
            &CancellationToken::new(),
            Duration::from_millis(20),
            &mut |_| panic!(),
            &mut |_| {},
        )
        .await;
        assert!(matches!(result, Err(AiError::Timeout)));
        assert!(child.id().is_none());
    }
}
