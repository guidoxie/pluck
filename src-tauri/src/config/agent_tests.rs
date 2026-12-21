use super::{ProviderKind, Settings, test_provider};
use crate::ai;
use std::{fs, os::unix::fs::PermissionsExt, sync::Mutex};
use tokio_util::sync::CancellationToken;

#[test]
fn agent_settings_follow_the_chosen_service() {
    let mut settings = Settings::default();
    for (kind, name, effort) in [
        (ProviderKind::Pi, "pi", "low"),
        (ProviderKind::Codex, "codex", "high"),
    ] {
        let mut provider = test_provider(name);
        provider.kind = kind;
        provider.command = name.into();
        provider.effort = effort.into();
        settings.providers.push(provider);
    }
    settings.default_provider_id = Some("pi".into());
    assert!(
        matches!(settings.provider(None), Ok(ai::Provider::Agent { kind: ai::Agent::Pi, command, model, effort })
        if command == "pi" && model == "model-pi" && effort == "low")
    );
    assert!(
        matches!(settings.provider(Some("codex")), Ok(ai::Provider::Agent { kind: ai::Agent::Codex, command, model, effort })
        if command == "codex" && model == "model-codex" && effort == "high")
    );
}

// This test double captures only the synthetic input below. It never invokes a model.
const FIXTURE: &str = r#"#!/bin/sh
set -eu
printf '%s\n' "$@" > "$0.args"
cat > "$0.input"
cat "$0.response"
"#;

#[tokio::test]
async fn unexpected_tool_activity_stops_the_process_before_its_next_response() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("mock");
    fs::write(
        &bin,
        r#"#!/bin/sh
printf '%s\n' '{"type":"item.started","item":{"type":"command_execution"}}'
sleep 10
"#,
    )
    .unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    let agent = ai::Provider::Agent {
        kind: ai::Agent::Codex,
        command: bin.to_str().unwrap().into(),
        model: String::new(),
        effort: String::new(),
    };
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        ai::run(
            agent,
            "Explain",
            "sample",
            CancellationToken::new(),
            |_| panic!(),
        ),
    )
    .await
    .unwrap();
    assert!(matches!(result, Err(ai::AiError::Rejected)));
}

#[tokio::test]
async fn agent_executables_receive_literal_input_and_return_only_the_answer() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("test agent");
    fs::write(&bin, FIXTURE).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    let input = "  A\n$(echo forbidden) \"{{text}}\" 中文\n";
    for (kind, flag, reply) in [
        (
            ProviderKind::Claude,
            "--no-session-persistence",
            r#"{"type":"result","subtype":"success","result":"ok"}"#,
        ),
        (
            ProviderKind::Codex,
            "--ephemeral",
            r#"{"type":"thread.started","thread_id":"id"}
{"type":"turn.started"}
{"type":"item.completed","item":{"type":"reasoning","text":"hidden"}}
{"type":"item.completed","item":{"type":"agent_message","text":"ok"}}
{"type":"turn.completed","usage":{}}"#,
        ),
        (
            ProviderKind::Pi,
            "--no-session",
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","delta":"ok"}}
{"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"text","text":"ok"}]}}
{"type":"agent_settled","aborted":false}"#,
        ),
    ] {
        fs::write(bin.with_extension("response"), reply).unwrap();
        let mut service = test_provider("test");
        service.kind = kind;
        service.command = bin.to_str().unwrap().into();
        service.effort = "medium".into();
        let mut settings = Settings::default();
        settings.providers.push(service);
        let output = Mutex::new(String::new());
        ai::run(
            settings.provider(Some("test")).unwrap(),
            "Explain briefly",
            input,
            CancellationToken::new(),
            |text| output.lock().unwrap().push_str(text),
        )
        .await
        .unwrap();
        assert_eq!(output.into_inner().unwrap(), "ok");
        assert_eq!(
            fs::read_to_string(bin.with_extension("input")).unwrap(),
            input
        );
        let args = fs::read_to_string(bin.with_extension("args")).unwrap();
        assert!(args.lines().any(|arg| arg == flag));
        for value in ["Explain briefly", "medium", "model-test"] {
            assert!(args.contains(value), "{kind:?}: missing {value}");
        }
        assert!(!args.contains("forbidden"));
    }
}

#[tokio::test]
async fn agy_sends_stream_json_captures_session_and_rejects_tool_steps() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("mock-agy");
    fs::write(&bin, FIXTURE).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(
        bin.with_extension("response"),
        concat!(
            r#"{"event":"init","conversation_id":"61692dbb-a598-427f-b607-6350133839ca","init":{}}"#,
            "\n",
            r#"{"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"你"}}"#,
            "\n",
            r#"{"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"好"}}"#,
            "\n",
            r#"{"event":"result","result":{"conversation_id":"61692dbb-a598-427f-b607-6350133839ca","status":"SUCCESS","response":"你好"}}"#,
            "\n",
        ),
    )
    .unwrap();

    let mut service = test_provider("agy-test");
    service.kind = ProviderKind::Agy;
    service.command = bin.to_str().unwrap().into();
    service.model = "gemini-4-neon".into();
    service.effort = "high".into();
    let mut settings = Settings::default();
    settings.providers.push(service);

    let output = Mutex::new(String::new());
    let sessions = Mutex::new(Vec::new());
    ai::run_messages(
        settings.provider(Some("agy-test")).unwrap(),
        "翻译为中文",
        &[ai::Message::user("hello\n$(echo forbidden)")],
        CancellationToken::new(),
        |text| output.lock().unwrap().push_str(text),
        |cmd, id| {
            sessions
                .lock()
                .unwrap()
                .push((cmd.to_owned(), id.to_owned()))
        },
    )
    .await
    .unwrap();

    assert_eq!(output.into_inner().unwrap(), "你好");
    assert_eq!(
        sessions.into_inner().unwrap(),
        vec![(
            bin.to_str().unwrap().to_owned(),
            "61692dbb-a598-427f-b607-6350133839ca".to_owned()
        )]
    );
    let stdin_json: serde_json::Value = serde_json::from_str(
        fs::read_to_string(bin.with_extension("input"))
            .unwrap()
            .trim(),
    )
    .unwrap();
    assert_eq!(stdin_json["event"], "user");
    let content = stdin_json["message"]["content"].as_str().unwrap();
    assert!(content.contains("翻译为中文"));
    assert!(content.contains("hello\n$(echo forbidden)"));
    let args = fs::read_to_string(bin.with_extension("args")).unwrap();
    for flag in [
        "--sandbox",
        "--disable-slash-commands",
        "--settings",
        "gemini-4-neon",
        "high",
    ] {
        assert!(args.contains(flag), "missing {flag}");
    }
    assert!(!args.contains("forbidden"));
}
