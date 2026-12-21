use super::{AgentModel, catalog, command_path, resolve, valid_command};
use crate::{config::ProviderKind, macos};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    time::timeout,
};
use tokio_util::sync::CancellationToken;

const LIMIT: u64 = 8 * 1024 * 1024;
const FAILED: &str = "无法读取模型列表，请检查智能体路径和版本。";
const CANCELLED: &str = "已停止读取模型列表。";
const INITIALIZE: &[u8] =
    b"{\"type\":\"control_request\",\"request_id\":\"pluck-models\",\"request\":{\"subtype\":\"initialize\"}}\n";
const GET_MODELS: &[u8] = b"{\"type\":\"get_available_models\",\"id\":\"pluck-models\"}\n";

fn prepare(kind: ProviderKind, bin: &str) -> Result<(Command, tempfile::TempDir), &'static str> {
    if kind == ProviderKind::OpenAi || !valid_command(kind, bin) {
        return Err("智能体或命令无效。");
    }
    let path = resolve(bin).ok_or("未找到可执行的智能体，请检查执行路径。")?;
    let workspace = tempfile::tempdir().map_err(|_| FAILED)?;
    let mut cmd = Command::new(path);
    cmd.current_dir(workspace.path())
        .env("PATH", command_path())
        .env("NO_COLOR", "1")
        .env("TERM", "dumb")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .kill_on_drop(true);
    match kind {
        ProviderKind::Codex => {
            cmd.args(["debug", "models", "--bundled"]);
        }
        ProviderKind::Claude => {
            // Initialize the control protocol only. Never send a user message.
            cmd.args([
                "--print",
                "--safe-mode",
                "--tools",
                "",
                "--no-session-persistence",
                "--verbose",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
            ])
            .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
            .env("DISABLE_AUTOUPDATER", "1")
            .stdin(Stdio::piped());
        }
        ProviderKind::Pi => {
            cmd.args([
                "--offline",
                "--no-session",
                "--no-tools",
                "--no-extensions",
                "--no-mcp",
                "--no-approve",
                "--no-context-files",
                "--no-skills",
                "--no-prompt-templates",
                "--mode",
                "rpc",
            ])
            .stdin(Stdio::piped());
        }
        ProviderKind::Agy => {
            cmd.arg("models");
        }
        ProviderKind::OpenAi => return Err(FAILED),
    }
    Ok((cmd, workspace))
}

async fn exchange(kind: ProviderKind, child: &mut Child) -> Result<Vec<u8>, &'static str> {
    let mut bytes = Vec::new();
    let mut stdout = BufReader::new(child.stdout.take().ok_or(FAILED)?.take(LIMIT + 1));
    if let Some(mut stdin) = child.stdin.take() {
        if kind == ProviderKind::Pi {
            stdin.write_all(GET_MODELS).await.map_err(|_| FAILED)?;
            // Pi shuts its RPC server down on EOF. Keep stdin open until the reply.
            #[derive(serde::Deserialize)]
            struct Reply<'a> {
                id: &'a str,
            }
            loop {
                let start = bytes.len();
                if stdout
                    .read_until(b'\n', &mut bytes)
                    .await
                    .map_err(|_| FAILED)?
                    == 0
                    || serde_json::from_slice::<Reply>(&bytes[start..])
                        .is_ok_and(|r| r.id == "pluck-models")
                {
                    break;
                }
            }
        } else {
            stdin.write_all(INITIALIZE).await.map_err(|_| FAILED)?;
        }
    }
    stdout.read_to_end(&mut bytes).await.map_err(|_| FAILED)?;
    if bytes.len() as u64 > LIMIT {
        return Err("智能体返回的模型列表过大。");
    }
    if !child.wait().await.map_err(|_| FAILED)?.success() {
        return Err(FAILED);
    }
    Ok(bytes)
}

fn exchange_timeout(kind: ProviderKind) -> Duration {
    match kind {
        // `agy models` boots an embedded server and fetches available models remotely.
        ProviderKind::Agy => Duration::from_secs(30),
        ProviderKind::Codex | ProviderKind::Claude | ProviderKind::Pi | ProviderKind::OpenAi => {
            Duration::from_secs(8)
        }
    }
}

pub async fn list(
    kind: ProviderKind,
    command: String,
    cancel: CancellationToken,
) -> Result<Vec<AgentModel>, &'static str> {
    let (mut cmd, _dir) = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(CANCELLED),
        result = timeout(Duration::from_secs(3), tokio::task::spawn_blocking(move || prepare(kind, &command))) => {
            result.map_err(|_| "查找智能体超时。")?.map_err(|_| FAILED)??
        }
    };
    if cancel.is_cancelled() {
        return Err(CANCELLED);
    }
    let mut child = cmd.spawn().map_err(|_| FAILED)?;
    let result = tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(CANCELLED),
        result = timeout(exchange_timeout(kind), exchange(kind, &mut child)) =>
            result.unwrap_or(Err("读取模型列表超时。")),
    };
    if child.id().is_some() {
        macos::stop_agent_group(&child);
        child.kill().await.map_err(|_| FAILED)?;
    }
    let bytes = result?;
    tokio::task::spawn_blocking(move || catalog::parse(kind, &bytes))
        .await
        .map_err(|_| FAILED)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt, path::Path};

    fn executable(path: &Path, body: &str) -> String {
        fs::write(path, body).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        path.to_str().unwrap().to_owned()
    }

    #[tokio::test]
    async fn queries_only_metadata_and_closes_stdin_for_each_protocol() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("agent mock");
        let command = executable(
            &path,
            r#"#!/bin/sh
set -eu
printf '%s\n' "$@" > "$0.args"
case "$1" in
  debug)
    echo '{"models":[{"slug":"test","visibility":"list"}]}'
    ;;
  --print)
    cat > "$0.input"
    echo '{"type":"control_response","response":{"subtype":"success","request_id":"pluck-models","response":{"models":[{"value":"test"}]}}}'
    ;;
  --offline)
    IFS= read -r line
    printf '%s\n' "$line" > "$0.input"
    echo '{"type":"ready"}'
    echo '{"id":"pluck-models","type":"response","command":"get_available_models","success":true,"data":{"models":[{"provider":"custom","id":"test"}]}}'
    ;;
  models)
    : > "$0.input"
    echo 'Fetching available models...'
    printf 'gemini-4-neon-high\tGemini Neon (High)\n'
    printf 'gemini-4-neon-low\tGemini Neon (Low)\n'
    ;;
esac
cat >> "$0.input"
"#,
        );
        for (kind, input, flags) in [
            (
                ProviderKind::Codex,
                &[][..],
                &["debug", "models", "--bundled"][..],
            ),
            (
                ProviderKind::Claude,
                INITIALIZE,
                &["--safe-mode", "--tools", "--no-session-persistence"][..],
            ),
            (
                ProviderKind::Pi,
                GET_MODELS,
                &[
                    "--offline",
                    "--no-tools",
                    "--no-session",
                    "--no-extensions",
                    "--no-mcp",
                    "rpc",
                ][..],
            ),
            (ProviderKind::Agy, &[][..], &["models"][..]),
        ] {
            let models = list(kind, command.clone(), CancellationToken::new())
                .await
                .unwrap();
            assert_eq!(models.len(), 1);
            assert_eq!(fs::read(path.with_extension("input")).unwrap(), input);
            let args = fs::read_to_string(path.with_extension("args")).unwrap();
            for flag in flags {
                assert!(args.lines().any(|arg| arg == *flag));
            }
        }
    }

    #[tokio::test]
    async fn rejects_invalid_commands_and_does_not_return_stderr() {
        for (kind, bin) in [
            (ProviderKind::OpenAi, "/bin/echo"),
            (ProviderKind::Codex, "pi"),
            (ProviderKind::Pi, "pi --help"),
        ] {
            assert!(prepare(kind, bin).is_err());
        }
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("mock");
        let bin = executable(&path, "#!/bin/sh\necho private >&2\nexit 1\n");
        assert_eq!(
            list(ProviderKind::Codex, bin, CancellationToken::new()).await,
            Err(FAILED)
        );
    }

    #[tokio::test]
    async fn cancellation_terminates_a_stalled_catalog_request() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("mock");
        let bin = executable(&path, "#!/bin/sh\ntouch \"$0.started\"\nsleep 15\n");
        let cancel = CancellationToken::new();
        let task = tokio::spawn(list(ProviderKind::Codex, bin, cancel.clone()));
        timeout(Duration::from_secs(3), async {
            while !path.with_extension("started").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            cancel.cancel();
            assert_eq!(task.await.unwrap(), Err(CANCELLED));
        })
        .await
        .unwrap();
    }
}
