mod catalog;
mod models;

pub use catalog::AgentModel;
pub use models::list;

use crate::{config::ProviderKind, macos::is_executable_file};
use serde::Serialize;
use std::{
    env,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

const PRESETS: [(ProviderKind, &str); 4] = [
    (ProviderKind::Codex, "codex"),
    (ProviderKind::Claude, "claude"),
    (ProviderKind::Pi, "pi"),
    (ProviderKind::Agy, "agy"),
];
const SYSTEM_PATH: &str = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin";
const CHATGPT_CODEX: &str =
    "ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedAgent {
    kind: ProviderKind,
    path: Option<String>,
}

pub fn valid_command(kind: ProviderKind, command: &str) -> bool {
    PRESETS.contains(&(kind, command))
        || (Path::new(command).is_absolute() && !command.contains(char::is_control))
}

pub fn valid_effort(kind: ProviderKind, value: &str) -> bool {
    match value {
        "" => true,
        "low" | "medium" | "high" | "xhigh" | "max" => kind != ProviderKind::OpenAi,
        "none" => matches!(kind, ProviderKind::Codex | ProviderKind::Agy),
        "ultra" => kind == ProviderKind::Codex,
        "minimal" => matches!(kind, ProviderKind::Codex | ProviderKind::Pi),
        "off" => kind == ProviderKind::Pi,
        _ => false,
    }
}

pub fn command_path() -> OsString {
    search_path(
        &env::var_os("PATH").unwrap_or_default(),
        env::var_os("HOME").map(PathBuf::from),
    )
}

fn search_path(inherited: &OsStr, home: Option<PathBuf>) -> OsString {
    // A Finder launch may omit the user's usual package manager directories.
    let mut paths: Vec<_> = env::split_paths(inherited)
        .filter(|path| path.is_absolute())
        .collect();
    paths.extend(env::split_paths(SYSTEM_PATH));
    if let Some(home) = home.filter(|path| path.is_absolute()) {
        for dir in [
            ".local/bin",
            ".cargo/bin",
            ".bun/bin",
            ".volta/bin",
            ".npm-global/bin",
            "Library/pnpm",
        ] {
            paths.push(home.join(dir));
        }
    }
    env::join_paths(paths).unwrap_or_else(|_| OsString::from(SYSTEM_PATH))
}

fn application_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/Applications")];
    if let Some(home) = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        dirs.push(home.join("Applications"));
    }
    dirs
}

fn resolve_in(command: &str, search: &OsStr, applications: &[PathBuf]) -> Option<PathBuf> {
    let path = Path::new(command);
    if path.is_absolute() {
        // A broken explicit path must never redirect selected text to a different program.
        return is_executable_file(path).then(|| path.to_owned());
    }
    if !PRESETS.iter().any(|&(_, name)| name == command) {
        return None;
    }
    // ChatGPT can prepend its embedded CLI to PATH. Prefer a standalone installation
    // even in that environment and keep the bundle out of other agents' search paths.
    let mut embedded = None;
    for dir in env::split_paths(search).filter(|dir| dir.is_absolute()) {
        let candidate = dir.join(command);
        if command == "codex" && candidate.ends_with(CHATGPT_CODEX) {
            if embedded.is_none() && is_executable_file(&candidate) {
                embedded = Some(candidate);
            }
        } else if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    if command != "codex" {
        return None;
    }
    embedded.or_else(|| {
        applications
            .iter()
            .map(|dir| dir.join(CHATGPT_CODEX))
            .find(|path| is_executable_file(path))
    })
}

pub fn resolve(command: &str) -> Option<PathBuf> {
    resolve_in(command, &command_path(), &application_dirs())
}

pub fn detect() -> [DetectedAgent; PRESETS.len()] {
    detect_in(&command_path(), &application_dirs())
}

fn detect_in(search: &OsStr, applications: &[PathBuf]) -> [DetectedAgent; PRESETS.len()] {
    PRESETS.map(|(kind, command)| DetectedAgent {
        kind,
        path: resolve_in(command, search, applications)
            .and_then(|path| path.into_os_string().into_string().ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    fn make_executable(path: &Path) {
        fs::write(path, "").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn finder_can_detect_chatgpt_without_a_standalone_codex() {
        let root = tempfile::tempdir().unwrap();
        let apps = [
            root.path().join("Applications"),
            root.path().join("Test User/Applications"),
        ];
        let search = root.path().as_os_str();
        let bundled = "ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex";
        let system = apps[0].join(bundled);
        let user = apps[1].join(bundled);
        fs::create_dir_all(system.parent().unwrap()).unwrap();
        fs::create_dir_all(user.parent().unwrap()).unwrap();
        fs::write(&system, "").unwrap();
        assert_eq!(resolve_in("codex", search, &apps), None);
        make_executable(&user);
        assert_eq!(resolve_in("codex", search, &apps), Some(user));
        make_executable(&system);
        make_executable(&system.with_file_name("pi"));
        make_executable(&system.with_file_name("claude"));
        let detected = detect_in(search, &apps);
        assert_eq!(detected[0].path.as_deref(), system.to_str());
        assert!(detected[1..].iter().all(|agent| agent.path.is_none()));
        assert_eq!(resolve_in("codex", search, &apps), Some(system));
    }

    #[test]
    fn explicit_paths_and_standalone_codex_take_priority_over_chatgpt() {
        let root = tempfile::tempdir().unwrap();
        let apps = [root.path().join("Applications")];
        let bundled = apps[0].join(CHATGPT_CODEX);
        let bundle_dir = bundled.parent().unwrap();
        fs::create_dir_all(bundle_dir).unwrap();
        make_executable(&bundled);
        let search = env::join_paths([bundle_dir, root.path()]).unwrap();
        assert_eq!(resolve_in("codex", &search, &[]).as_ref(), Some(&bundled));
        let standalone = root.path().join("codex");
        make_executable(&standalone);
        assert_eq!(resolve_in("codex", &search, &apps), Some(standalone));
        assert_eq!(
            resolve_in(bundled.to_str().unwrap(), &search, &apps),
            Some(bundled)
        );
        let missing = root.path().join("missing/codex");
        assert_eq!(resolve_in(missing.to_str().unwrap(), &search, &apps), None);
    }

    #[test]
    fn path_excludes_working_directory_and_includes_finder_fallbacks() {
        let path = search_path(
            OsStr::new(":/custom/bin:.:relative/bin::"),
            Some("/Users/Test Name".into()),
        );
        let paths: Vec<_> = env::split_paths(&path).collect();
        assert_eq!(paths[0], Path::new("/custom/bin"));
        assert!(paths.iter().all(|p| p.is_absolute()));
        for dir in [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/Users/Test Name/.local/bin",
            "/Users/Test Name/.cargo/bin",
        ] {
            assert!(paths.contains(&PathBuf::from(dir)));
        }
    }

    #[test]
    fn detection_only_reports_supported_executable_files_in_search_order() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("first");
        let second = root.path().join("other tools");
        fs::create_dir(&first).unwrap();
        fs::create_dir(&second).unwrap();
        let path = env::join_paths([&first, &second]).unwrap();
        fs::create_dir(first.join("pi")).unwrap();
        fs::write(first.join("codex"), "").unwrap();
        make_executable(&second.join("codex"));
        make_executable(&second.join("claude"));
        make_executable(&second.join("agy"));
        make_executable(&second.join("gemini"));
        symlink(second.join("claude"), first.join("claude")).unwrap();

        let detected = serde_json::to_value(detect_in(&path, &[])).unwrap();
        assert_eq!(
            detected,
            serde_json::json!([
                {"kind": "codex", "path": second.join("codex")},
                {"kind": "claude", "path": first.join("claude")},
                {"kind": "pi", "path": null},
                {"kind": "agy", "path": second.join("agy")}
            ])
        );
        for invalid in ["gemini", "./codex", "codex --print", ""] {
            assert_eq!(resolve_in(invalid, &path, &[]), None);
        }
        // An unavailable override must not fall through to the other codex.
        for dir in [&first, root.path()] {
            assert_eq!(
                resolve_in(dir.join("codex").to_str().unwrap(), &path, &[]),
                None
            );
        }
        let custom = second.join("custom agent");
        make_executable(&custom);
        assert_eq!(resolve(custom.to_str().unwrap()), Some(custom));
    }
}
