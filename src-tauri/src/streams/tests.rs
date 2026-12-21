use super::*;
use crate::config::{Action, ActionKind, Settings};
use crate::macos::selection::{Selection, SelectionText};

fn offer(id: &str) -> Offer {
    let mut action = Action {
        id: "format".into(),
        label: "Format".into(),
        enabled: true,
        kind: ActionKind::Tool,
        script: "function transform(text) { return text; }".into(),
        provider_id: None,
        system_prompt: String::new(),
    };
    let mut actions = vec![action.clone()];
    action.id = "disabled".into();
    action.enabled = false;
    actions.push(action.clone());
    action.id = "summary".into();
    action.enabled = true;
    action.kind = ActionKind::Ai;
    action.script.clear();
    action.system_prompt = "Summarize".into();
    actions.push(action);
    Offer {
        id: id.to_owned(),
        selection: Selection {
            content: SelectionText {
                text: "line\n".into(),
                requires_confirmation: true,
            },
            source_app: "Test".into(),
            bundle_id: Some("com.example.Test".into()),
        },
        settings: Settings {
            shortcut: crate::shortcut::default_shortcut(),
            providers: vec![],
            actions,
            default_provider_id: None,
            blacklist: vec![],
        },
    }
}

#[test]
fn uncertain_text_stays_out_of_the_toolbar_and_only_the_current_action_can_run_once() {
    let streams = Streams::default();
    let pending = offer("a");
    let toolbar = pending.payload();
    assert!(toolbar.get("preview").is_none());
    assert!(toolbar.get("text").is_none());
    assert_eq!(toolbar["sourceApp"], "Test");
    assert_eq!(toolbar["canDisableApp"], true);
    assert!(toolbar.get("bundleId").is_none());
    assert_eq!(toolbar["actions"].as_array().unwrap().len(), 2);
    assert!(toolbar["actions"][0].get("script").is_none());
    streams.offer(pending);
    assert!(streams.begin("1", "a").is_err());
    assert!(streams.choose("a", "disabled").is_err());
    assert!(streams.clear_offer());
    assert!(streams.choose("a", "format").is_err());
    streams.offer(offer("b"));
    assert!(streams.choose("a", "format").is_err());
    assert!(matches!(streams.choose("b", "format"), Ok(Choice::Run(_))));
    assert!(streams.choose("b", "summary").is_err());
    let (cancel, execution) = streams.begin("2", "b").unwrap();
    assert_eq!(execution.action.id, "format");
    assert_eq!(execution.text, "line\n");
    streams.reset();
    assert!(cancel.is_cancelled());
    assert!(streams.begin("3", "b").is_err());
}

#[test]
fn empty_selections_are_rejected_even_after_a_click() {
    let streams = Streams::default();
    let mut empty = offer("c");
    empty.selection.content.text = " \n".into();
    streams.offer(empty);
    assert!(matches!(streams.choose("c", "format"), Err(STALE)));
}

#[test]
fn disabling_uses_only_the_pending_source_and_does_not_consume_it_before_saving() {
    let streams = Streams::default();
    streams.offer(offer("a"));
    assert_eq!(streams.offered_bundle_id("a").unwrap(), "com.example.Test");
    assert!(streams.pending("a"));
    for bundle_id in [None, Some(""), Some("not an id"), Some("com..app")] {
        let mut next = offer("b");
        next.selection.bundle_id = bundle_id.map(str::to_owned);
        assert_eq!(next.payload()["canDisableApp"], false);
        streams.offer(next);
        assert_eq!(streams.offered_bundle_id("a"), Err(STALE));
        assert!(streams.offered_bundle_id("b").is_err());
    }
    streams.offer(offer("c"));
    streams.clear_offer();
    assert_eq!(streams.offered_bundle_id("c"), Err(STALE));
}

#[test]
fn retries_and_trials_have_independent_cancellation() {
    let streams = Streams::default();
    let mut pending = offer("a");
    pending.selection.content.requires_confirmation = false;
    assert!(pending.payload().get("preview").is_none());
    streams.offer(pending);
    streams.choose("a", "format").unwrap();
    let (first, _) = streams.begin("1", "a").unwrap();
    let trial = streams.begin_trial("1").unwrap();
    let (next, _) = streams.begin("2", "a").unwrap();
    assert!(first.is_cancelled());
    streams.cancel("1");
    assert!(!next.is_cancelled());
    streams.offer(offer("b"));
    assert!(next.is_cancelled());
    assert!(!trial.is_cancelled());
    streams.cancel_trial(None);
    assert!(trial.is_cancelled());
}

#[test]
fn missing_service_consumes_the_offer_without_starting_anything() {
    let streams = Streams::default();
    streams.offer(offer("a"));
    assert!(matches!(
        streams.choose("a", "summary"),
        Ok(Choice::Configure { action_id: None })
    ));
    assert!(!streams.pending("a"));
    assert!(streams.begin("1", "a").is_err());
}

#[test]
fn invalid_binding_redirects_to_its_action_instead_of_the_global_default() {
    let mut pending = offer("missing");
    pending.settings.actions[2].provider_id = Some("deleted".into());
    assert!(
        matches!(pending.choose("summary"), Ok(Choice::Configure{action_id:Some(id)}) if id=="summary")
    );
}

#[test]
fn model_lookups_cancel_independently_of_trials_and_ignore_late_cleanup() {
    let streams = Streams::default();
    let trial = streams.begin_trial("test").unwrap();
    let first = streams.begin_models("first").unwrap();
    let second = streams.begin_models("second").unwrap();
    assert!(first.is_cancelled());
    streams.cancel_models(Some("first"));
    assert!(!second.is_cancelled());
    streams.cancel_models(None);
    assert!(second.is_cancelled());
    assert!(!trial.is_cancelled());
    streams.tasks.close();
    assert!(streams.begin_models("late").is_err());
}

#[test]
fn stopped_or_replaced_trial_cannot_start_late() {
    let streams = Streams::default();
    streams.begin_trial("a").unwrap();
    streams.cancel_trial(Some("a"));
    assert!(streams.trial_token("a").is_err());
    streams.begin_trial("b").unwrap();
    streams.begin_trial("c").unwrap();
    assert!(streams.trial_token("b").is_err());
    assert!(!streams.trial_token("c").unwrap().is_cancelled());
}

#[test]
fn follow_up_is_rejected_for_tools_and_uncompleted_initial_turns_and_tracks_retry() {
    let streams = Streams::default();
    let mut pending = offer("tool-sel");
    streams.offer(pending);
    streams.choose("tool-sel", "format").unwrap();
    let (_, _) = streams.begin("r1", "tool-sel").unwrap();
    streams.commit_initial("r1", "tool-sel", "formatted".into());
    assert!(streams.begin_follow_up("r2", "tool-sel", "why?").is_err());

    pending = offer("ai-sel");
    pending
        .settings
        .providers
        .push(crate::config::ProviderConfig {
            id: "p1".into(),
            name: "Test".into(),
            kind: crate::config::ProviderKind::Agy,
            command: "agy".into(),
            base_url: String::new(),
            model: "gemini-4-neon".into(),
            effort: "medium".into(),
            has_api_key: false,
        });
    pending.settings.default_provider_id = Some("p1".into());
    streams.offer(pending);
    streams.choose("ai-sel", "summary").unwrap();

    let (_, _) = streams.begin("t1", "ai-sel").unwrap();
    assert!(streams.begin_follow_up("t2", "ai-sel", "detail?").is_err());
    streams.commit_initial("t1", "ai-sel", "first summary".into());
    streams.cancel("t1");

    let follow = streams
        .begin_follow_up("t2", "ai-sel", " detail? ")
        .unwrap();
    assert_eq!(follow.question, "detail?");
    assert_eq!(follow.messages.len(), 3);
    // Cancel before commit (simulates user clicking Stop): retry re-runs "detail?".
    streams.cancel("t2");
    let (_, _, plan) = streams.begin_retry("t3", "ai-sel").unwrap();
    assert!(matches!(plan, RetryPlan::FollowUp { question, .. } if question == "detail?"));
    streams.commit_follow_up("t3", "ai-sel", "detail?".into(), "more info".into());
    streams.cancel("t3");

    // Next follow-up includes the completed turn.
    let follow2 = streams.begin_follow_up("t4", "ai-sel", "next?").unwrap();
    assert_eq!(follow2.messages.len(), 5);
}

#[test]
fn reset_from_a_non_tokio_thread_still_spawns_agy_cleanup() {
    use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("mock-agy-clean");
    fs::write(&bin, "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.args\"\n").unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();

    let streams = Streams::default();
    let mut pending = offer("agy-sel");
    pending
        .settings
        .providers
        .push(crate::config::ProviderConfig {
            id: "p1".into(),
            name: "Agy".into(),
            kind: crate::config::ProviderKind::Agy,
            command: bin.to_str().unwrap().into(),
            base_url: String::new(),
            model: String::new(),
            effort: String::new(),
            has_api_key: false,
        });
    pending.settings.default_provider_id = Some("p1".into());
    streams.offer(pending);
    streams.choose("agy-sel", "summary").unwrap();
    streams.record_agy_session(
        "agy-sel",
        bin.to_str().unwrap(),
        "61692dbb-a598-427f-b607-6350133839ca",
    );

    // Run reset() on a plain OS thread (simulating macOS main thread where Handle::try_current() is Err).
    let tasks = streams.tasks.clone();
    std::thread::spawn(move || {
        assert!(tokio::runtime::Handle::try_current().is_err());
        streams.reset();
        streams.tasks.close();
    })
    .join()
    .unwrap();

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        tokio::time::timeout(Duration::from_secs(5), tasks.wait())
            .await
            .unwrap();
    });
    let args = fs::read_to_string(bin.with_extension("args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        [
            "conversations",
            "clean",
            "-y",
            "61692dbb-a598-427f-b607-6350133839ca"
        ]
    );
}
