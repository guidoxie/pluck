use tokio::process::Command;

pub(super) fn configure(cmd: &mut Command, prompt: &str, effort: &str) {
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
        prompt,
    ]);
    if !effort.is_empty() {
        cmd.args(["--effort", effort]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disables_tools_and_session_persistence() {
        let prompt = "Explain {{text}}\n$(echo test)";
        let mut cmd = Command::new("claude");
        configure(&mut cmd, prompt, "");
        let args: Vec<_> = cmd.as_std().get_args().filter_map(|s| s.to_str()).collect();
        assert!(args.windows(2).any(|a| a == ["--system-prompt", prompt]));
        assert!(!args.contains(&"--effort"));
        assert!(args.windows(2).any(|a| a == ["--tools", ""]));
        for flag in [
            "--safe-mode",
            "--no-session-persistence",
            "--include-partial-messages",
        ] {
            assert!(args.contains(&flag));
        }
    }
}
