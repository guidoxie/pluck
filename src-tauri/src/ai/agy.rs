use super::{AiError, Message, prompt};
use crate::{agents, macos};
use serde_json::json;
use std::{collections::BTreeMap, path::PathBuf, process::Stdio, time::Duration};
use tokio::{process::Command, time::timeout};

// Session-only settings passed via --settings (never saved by agy).
// Deny takes precedence over user allow/ask rules in Antigravity CLI.
const RESTRICTED_SETTINGS: &str = concat!(
    r#"{"allowNonWorkspaceAccess":false,"permissions":{"deny":["#,
    r#""command(*)","#,
    r#""read_file(*)","#,
    r#""write_file(*)","#,
    r#""edit_file(*)","#,
    r#""web_search(*)","#,
    r#""read_url(*)","#,
    r#""execute_url(*)","#,
    r#""mcp(*)""#,
    r#"]}}"#
);

const CLEANUP_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) fn configure(cmd: &mut Command, effort: &str) {
    cmd.args([
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--disable-slash-commands",
        "--sandbox",
        "--settings",
        RESTRICTED_SETTINGS,
        "--print-timeout",
        "90s",
    ]);
    if !effort.is_empty() {
        cmd.args(["--effort", effort]);
    }
}

pub(super) fn encode_input(system_prompt: &str, messages: &[Message]) -> Result<String, AiError> {
    let content = prompt::format_agy_prompt(system_prompt, messages);
    let mut line = serde_json::to_string(&json!({
        "event": "user",
        "message": { "content": content },
    }))
    .map_err(|_| AiError::InvalidStream)?;
    line.push('\n');
    Ok(line)
}

pub fn valid_conversation_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('-')
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

#[derive(Default)]
pub struct SessionBag(BTreeMap<String, Vec<String>>);

impl SessionBag {
    pub fn record(&mut self, command: String, id: String) {
        if !valid_conversation_id(&id) {
            return;
        }
        let ids = self.0.entry(command).or_default();
        if !ids.iter().any(|existing| existing == &id) {
            ids.push(id);
        }
    }

    pub fn drain(&mut self) -> Vec<(String, Vec<String>)> {
        std::mem::take(&mut self.0).into_iter().collect()
    }
}

// Best-effort cleanup via official `agy conversations clean -y <id...>`.
// Only Pluck-created conversation IDs are passed; never touches internal directories.
pub async fn cleanup(bin: String, conversation_ids: Vec<String>) {
    let ids: Vec<String> = conversation_ids
        .into_iter()
        .filter(|id| valid_conversation_id(id))
        .collect();
    if ids.is_empty() {
        return;
    }
    let prepared: Option<(PathBuf, tempfile::TempDir)> = tokio::task::spawn_blocking(move || {
        let path = agents::resolve(&bin)?;
        let workspace = tempfile::tempdir().ok()?;
        Some((path, workspace))
    })
    .await
    .ok()
    .flatten();
    let Some((path, workspace)) = prepared else {
        return;
    };
    let mut cmd = Command::new(path);
    cmd.args(["conversations", "clean", "-y"])
        .args(&ids)
        .current_dir(workspace.path())
        .env("PATH", agents::command_path())
        .env("NO_COLOR", "1")
        .env("TERM", "dumb")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .kill_on_drop(true);
    let Ok(mut child) = cmd.spawn() else {
        return;
    };
    let _ = timeout(CLEANUP_TIMEOUT, child.wait()).await;
    if child.id().is_some() {
        macos::stop_agent_group(&child);
        let _ = child.kill().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn configures_stream_json_sandbox_and_denied_permissions() {
        let mut cmd = Command::new("agy");
        configure(&mut cmd, "high");
        let args: Vec<_> = cmd.as_std().get_args().filter_map(|s| s.to_str()).collect();
        assert!(
            args.windows(2)
                .any(|a| a == ["--input-format", "stream-json"])
        );
        assert!(
            args.windows(2)
                .any(|a| a == ["--output-format", "stream-json"])
        );
        assert!(args.contains(&"--disable-slash-commands"));
        assert!(args.contains(&"--sandbox"));
        assert!(args.windows(2).any(|a| a == ["--effort", "high"]));
        let settings = args
            .windows(2)
            .find_map(|a| (a[0] == "--settings").then_some(a[1]))
            .unwrap();
        let parsed: serde_json::Value = serde_json::from_str(settings).unwrap();
        assert_eq!(parsed["allowNonWorkspaceAccess"], false);
        let deny = parsed["permissions"]["deny"].as_array().unwrap();
        assert!(deny.iter().any(|v| v == "command(*)"));
        assert!(deny.iter().any(|v| v == "read_file(*)"));
        assert!(deny.iter().any(|v| v == "mcp(*)"));
    }

    #[test]
    fn encodes_valid_stream_json_user_event() {
        let encoded = encode_input("翻译", &[Message::user("hello\n\"world\"")]).unwrap();
        assert!(encoded.ends_with('\n'));
        let parsed: serde_json::Value = serde_json::from_str(encoded.trim_end()).unwrap();
        assert_eq!(parsed["event"], "user");
        let content = parsed["message"]["content"].as_str().unwrap();
        assert!(content.contains("翻译"));
        assert!(content.contains("hello\n\"world\""));
    }

    #[test]
    fn validates_conversation_ids_strictly() {
        assert!(valid_conversation_id(
            "61692dbb-a598-427f-b607-6350133839ca"
        ));
        for invalid in ["", "-y", "--all", "../other", "a b", "id\nnext"] {
            assert!(!valid_conversation_id(invalid));
        }
    }

    #[tokio::test]
    async fn cleanup_passes_only_valid_ids_to_clean_subcommand() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("mock-agy");
        fs::write(&bin, "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.args\"\n").unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
        cleanup(
            bin.to_str().unwrap().into(),
            vec![
                "61692dbb-a598-427f-b607-6350133839ca".into(),
                "--older-than".into(),
                "../bad".into(),
            ],
        )
        .await;
        let args = fs::read_to_string(bin.with_extension("args")).unwrap();
        let lines: Vec<_> = args.lines().collect();
        assert_eq!(
            lines,
            [
                "conversations",
                "clean",
                "-y",
                "61692dbb-a598-427f-b607-6350133839ca"
            ]
        );
    }
}
