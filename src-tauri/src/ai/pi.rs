use tokio::process::Command;

pub(super) fn configure(cmd: &mut Command, prompt: &str, effort: &str) {
    cmd.args([
        "--print",
        "--mode",
        "json",
        "--no-tools",
        "--no-session",
        "--no-extensions",
        "--no-mcp",
        "--no-approve",
        "--no-context-files",
        "--no-skills",
        "--no-prompt-templates",
        "--system-prompt",
    ]);
    // Pi also accepts a file path here. Keep the value relative to our empty directory.
    cmd.arg(format!("\n{prompt}"));
    if !effort.is_empty() {
        cmd.args(["--thinking", effort]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disables_tools_and_customizations_and_treats_a_path_as_text() {
        let mut cmd = Command::new("pi");
        configure(&mut cmd, "/etc/hosts", "");
        let args: Vec<_> = cmd.as_std().get_args().filter_map(|s| s.to_str()).collect();
        for flag in [
            "--no-tools",
            "--no-mcp",
            "--no-session",
            "--no-extensions",
            "--no-context-files",
        ] {
            assert!(args.contains(&flag));
        }
        assert!(!args.contains(&"--thinking"));
        assert!(
            args.windows(2)
                .any(|a| a == ["--system-prompt", "\n/etc/hosts"])
        );
    }
}
