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
