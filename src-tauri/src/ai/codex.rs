use tokio::process::Command;

pub(super) fn configure(cmd: &mut Command, prompt: &str, effort: &str) {
    cmd.args([
        "exec",
        "--json",
        "--ephemeral",
        "--ignore-user-config",
        "--skip-git-repo-check",
        "--sandbox",
        "read-only",
        "-c",
        "approval_policy=\"never\"",
        "-c",
        "web_search=\"disabled\"",
        "-c",
        "project_doc_max_bytes=0",
        "-c",
        "skills.include_instructions=false",
        "-c",
        "history.persistence=\"none\"",
    ]);
    // A read-only sandbox alone still permits commands and user-configured integrations.
    for feature in [
        "shell_tool",
        "shell_snapshot",
        "view_image",
        "apps",
        "plugins",
        "hooks",
        "memories",
        "image_generation",
        "browser_use",
        "computer_use",
        "multi_agent",
    ] {
        cmd.args(["--disable", feature]);
    }
    // Codex parses -c values as TOML. A quoted string preserves newlines and quotes.
    let instructions = format!(
        "Only process the provided text. Do not use tools or ask for more input.\n{prompt}"
    );
    cmd.arg("-c").arg(format!(
        "developer_instructions={}",
        serde_json::Value::String(instructions)
    ));
    if !effort.is_empty() {
        cmd.arg("-c")
            .arg(format!("model_reasoning_effort=\"{effort}\""));
    }
    cmd.arg("-");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_instructions_separate_from_stdin_and_disables_integrations() {
        let mut cmd = Command::new("codex");
        configure(&mut cmd, "translate \"x\"\n[tools]", "");
        let args: Vec<_> = cmd.as_std().get_args().filter_map(|s| s.to_str()).collect();
        assert!(
            args.iter()
                .any(|arg| arg.starts_with("developer_instructions=\"")
                    && arg.ends_with(r#"\ntranslate \"x\"\n[tools]""#))
        );
        assert!(args.windows(2).any(|a| a == ["--sandbox", "read-only"]));
        assert!(args.windows(2).any(|a| a == ["--disable", "shell_tool"]));
        for flag in [
            "--ephemeral",
            "--ignore-user-config",
            "--json",
            "web_search=\"disabled\"",
        ] {
            assert!(args.contains(&flag));
        }
        assert!(
            !args
                .iter()
                .any(|arg| arg.contains("model_reasoning_effort"))
        );
        assert_eq!(args.last(), Some(&"-"));
    }
}
