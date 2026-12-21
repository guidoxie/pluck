use super::valid_effort;
use crate::config::ProviderKind;
use serde_json::Value;
use std::collections::HashSet;

const INVALID: &str = "无法识别智能体返回的模型列表。";
const EMPTY: &str = "智能体未返回可选模型。";

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentModel {
    pub id: String,
    pub name: String,
    pub efforts: Option<Vec<String>>,
}

pub(super) fn parse(kind: ProviderKind, bytes: &[u8]) -> Result<Vec<AgentModel>, &'static str> {
    let text = std::str::from_utf8(bytes).map_err(|_| INVALID)?;
    let mut models: Vec<_> = match kind {
        ProviderKind::Codex => {
            let data: Value = serde_json::from_str(text).map_err(|_| INVALID)?;
            let items = data["models"].as_array().ok_or(INVALID)?;
            items.iter().filter_map(codex_model).collect()
        }
        ProviderKind::Claude => claude_models(text)?,
        ProviderKind::Pi => pi_models(text)?,
        ProviderKind::Agy => agy_models(text)?,
        ProviderKind::OpenAi => return Err(INVALID),
    };
    let mut seen = HashSet::new();
    models.retain(|model| seen.insert(model.id.clone()));
    if models.is_empty() {
        return Err(EMPTY);
    }
    Ok(models)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.trim() == id
        && !id.starts_with('-')
        && !id.contains(char::is_control)
        && id.len() <= 512
}

fn model(id: &str, label: &Value, efforts: Option<Vec<String>>) -> Option<AgentModel> {
    if !valid_id(id) {
        return None;
    }
    let name = label
        .as_str()
        .filter(|s| !s.trim().is_empty() && !s.contains(char::is_control) && s.len() <= 512)
        .unwrap_or(id);
    Some(AgentModel {
        id: id.to_owned(),
        name: name.to_owned(),
        efforts,
    })
}

fn levels(kind: ProviderKind, values: &Value) -> Option<Vec<String>> {
    let mut result = Vec::new();
    for value in values.as_array()? {
        let level = if kind == ProviderKind::Codex {
            &value["effort"]
        } else {
            value
        };
        if let Some(s) = level.as_str()
            && !s.is_empty()
            && valid_effort(kind, s)
            && !result.iter().any(|existing| existing == s)
        {
            result.push(s.to_owned());
        }
    }
    Some(result)
}

fn codex_model(item: &Value) -> Option<AgentModel> {
    if item["visibility"] != "list" {
        return None;
    }
    model(
        item["slug"].as_str()?,
        &item["display_name"],
        levels(ProviderKind::Codex, &item["supported_reasoning_levels"]),
    )
}

fn claude_models(text: &str) -> Result<Vec<AgentModel>, &'static str> {
    for line in text.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let response = &event["response"];
        if event["type"] != "control_response" || response["request_id"] != "pluck-models" {
            continue;
        }
        if response["subtype"] != "success" {
            return Err("Claude Code 无法提供模型列表。");
        }
        let items = response["response"]["models"].as_array().ok_or(INVALID)?;
        return Ok(items.iter().filter_map(claude_model).collect());
    }
    Err(INVALID)
}

fn claude_model(item: &Value) -> Option<AgentModel> {
    let value = item["value"].as_str()?;
    if value == "default" {
        return None;
    }
    let efforts = if item["supportsEffort"] == false {
        Some(Vec::new())
    } else {
        levels(ProviderKind::Claude, &item["supportedEffortLevels"])
    };
    model(value, &item["displayName"], efforts)
}

fn pi_models(text: &str) -> Result<Vec<AgentModel>, &'static str> {
    for line in text.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if event["type"] != "response"
            || event["id"] != "pluck-models"
            || event["command"] != "get_available_models"
        {
            continue;
        }
        if event["success"] != true {
            return Err("Pi 无法提供模型列表。");
        }
        let items = event["data"]["models"].as_array().ok_or(INVALID)?;
        return Ok(items.iter().filter_map(pi_model).collect());
    }
    Err(INVALID)
}

fn pi_model(item: &Value) -> Option<AgentModel> {
    let provider = item["provider"].as_str()?;
    let id = item["id"].as_str()?;
    if !valid_id(provider) || !valid_id(id) {
        return None;
    }
    model(&format!("{provider}/{id}"), &item["name"], pi_efforts(item))
}

fn pi_efforts(item: &Value) -> Option<Vec<String>> {
    if !item["reasoning"].as_bool()? {
        return Some(Vec::new());
    }
    // Pi disables explicit nulls and requires an opt-in for its two highest levels.
    let map = &item["thinkingLevelMap"];
    let mut levels = Vec::new();
    for level in ["off", "minimal", "low", "medium", "high", "xhigh", "max"] {
        let supported = match map.get(level) {
            Some(value) => !value.is_null(),
            None => !matches!(level, "xhigh" | "max"),
        };
        if supported && valid_effort(ProviderKind::Pi, level) {
            levels.push(level.to_owned());
        }
    }
    Some(levels)
}

struct GroupedAgyModel {
    id: String,
    name: String,
    efforts: Vec<String>,
}

fn agy_models(text: &str) -> Result<Vec<AgentModel>, &'static str> {
    const ORDER: [&str; 6] = ["none", "low", "medium", "high", "xhigh", "max"];
    let mut grouped: Vec<GroupedAgyModel> = Vec::new();
    let mut found_row = false;

    for line in text.lines() {
        let Some((raw_id, raw_name)) = line.split_once('\t') else {
            continue;
        };
        let id = raw_id.trim();
        let name = raw_name.trim();
        if !valid_id(id) {
            continue;
        }
        found_row = true;
        let clean_name =
            if !name.is_empty() && !name.contains(char::is_control) && name.len() <= 512 {
                name
            } else {
                id
            };

        if let Some((base_id, base_name, effort)) = split_agy_effort_variant(id, clean_name)
            && valid_id(base_id)
        {
            if let Some(entry) = grouped.iter_mut().find(|entry| entry.id == base_id) {
                if !entry.efforts.iter().any(|existing| existing == effort) {
                    entry.efforts.push(effort.to_owned());
                }
            } else {
                let display = if base_name.is_empty() {
                    base_id.to_owned()
                } else {
                    base_name.to_owned()
                };
                grouped.push(GroupedAgyModel {
                    id: base_id.to_owned(),
                    name: display,
                    efforts: vec![effort.to_owned()],
                });
            }
        } else if !grouped.iter().any(|entry| entry.id == id) {
            grouped.push(GroupedAgyModel {
                id: id.to_owned(),
                name: clean_name.to_owned(),
                efforts: Vec::new(),
            });
        }
    }

    if !found_row {
        return Err(INVALID);
    }
    Ok(grouped
        .into_iter()
        .map(|mut entry| {
            entry.efforts.sort_by_key(|level| {
                ORDER
                    .iter()
                    .position(|candidate| candidate == level)
                    .unwrap_or(ORDER.len())
            });
            AgentModel {
                id: entry.id,
                name: entry.name,
                efforts: Some(entry.efforts),
            }
        })
        .collect())
}

fn split_agy_effort_variant<'a>(
    id: &'a str,
    name: &'a str,
) -> Option<(&'a str, &'a str, &'static str)> {
    // Check xhigh before high so "-xhigh" is never partially matched as "-high".
    const LEVELS: [&str; 6] = ["xhigh", "none", "low", "medium", "high", "max"];
    for level in LEVELS {
        let suffix = format!("-{level}");
        let Some(base_id) = id.strip_suffix(&suffix) else {
            continue;
        };
        if base_id.is_empty() {
            continue;
        }
        let open = name.rfind('(')?;
        let close = name.ends_with(')').then_some(name.len() - 1)?;
        let paren = name.get(open + 1..close)?;
        if paren.eq_ignore_ascii_case(level) {
            return Some((base_id, name[..open].trim_end(), level));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn codex_keeps_the_first_visible_model_and_filters_levels_in_order() {
        let catalog = json!({"models": [
            {"slug": "private", "visibility": "hide"},
            {"slug": "missing"},
            {"slug": "one", "display_name": "One", "visibility": "list",
             "supported_reasoning_levels": [
                {"effort": "high"}, {"effort": ""}, {"effort": "unknown"},
                {"effort": "low"}, {"effort": "high"}, {"effort": "off"},
                {"effort": "xhigh"}, {"effort": "max"}, {"effort": "ultra"}
             ]},
            {"slug": "one", "visibility": "list"},
            {"slug": "two", "visibility": "list", "display_name": "bad\nname"},
            {"slug": "--help", "visibility": "list"},
            {"slug": "a\nb", "visibility": "list"},
            {"slug": " ", "visibility": "list"}
        ]});
        let result = parse(ProviderKind::Codex, catalog.to_string().as_bytes()).unwrap();
        assert_eq!(
            json!(result),
            json!([
                {"id": "one", "name": "One", "efforts": ["high", "low", "xhigh", "max", "ultra"]},
                {"id": "two", "name": "two", "efforts": null}
            ])
        );
    }

    #[test]
    fn claude_only_reads_the_requested_response_and_keeps_aliases() {
        let lines = [
            json!({"type": "system", "account": "private"}),
            json!({"type": "control_response", "response": {
                "request_id": "other", "subtype": "success",
                "response": {"models": [{"value": "private"}]}
            }}),
            json!({"type": "control_response", "response": {
                "request_id": "pluck-models", "subtype": "success",
                "response": {"models": [
                    {"value": "default"},
                    {"value": "opus", "resolvedModel": "resolved", "displayName": "Opus",
                     "supportedEffortLevels": ["low", "high", "ultra", "--invalid"]},
                    {"value": "small", "supportsEffort": false, "supportedEffortLevels": ["medium"]},
                    {"value": "other", "supportsEffort": true}
                ]}
            }}),
        ]
        .map(|line| line.to_string())
        .join("\n");
        let result = parse(ProviderKind::Claude, lines.as_bytes()).unwrap();
        assert_eq!(
            json!(result),
            json!([
                {"id": "opus", "name": "Opus", "efforts": ["low", "high"]},
                {"id": "small", "name": "small", "efforts": []},
                {"id": "other", "name": "other", "efforts": null}
            ])
        );
    }

    #[test]
    fn pi_only_returns_selected_fields_and_provider_qualified_ids() {
        let lines = [
            json!({"type": "response", "id": "other", "command": "get_available_models"}),
            json!({"type": "response", "id": "pluck-models", "command": "get_state"}),
            json!({"type": "response", "id": "pluck-models", "command": "get_available_models",
                "success": true, "data": {"models": [
                    {"provider": "mock", "id": "reasoner", "name": "Test 2", "reasoning": true,
                     "thinkingLevelMap": {"minimal": null, "max": "max"}, "baseUrl": "private"},
                    {"provider": "Acme AI", "id": "reasoner", "name": "Fast", "reasoning": false},
                    {"provider": "mock", "id": "reasoner", "name": "duplicate"},
                    {"provider": "mock", "id": "unknown"},
                    {"provider": "bad", "id": "--help"},
                    {"provider": "", "id": "invalid"}
                ]}
            }),
        ]
        .map(|line| line.to_string())
        .join("\n");
        let result = parse(ProviderKind::Pi, lines.as_bytes()).unwrap();
        assert_eq!(
            json!(result),
            json!([
                {"id": "mock/reasoner", "name": "Test 2", "efforts": ["off", "low", "medium", "high", "max"]},
                {"id": "Acme AI/reasoner", "name": "Fast", "efforts": []},
                {"id": "mock/unknown", "name": "mock/unknown", "efforts": null}
            ])
        );
    }

    #[test]
    fn pi_requires_explicit_support_for_xhigh_and_max() {
        let mut item = json!({"reasoning": true});
        assert_eq!(
            pi_efforts(&item).unwrap(),
            ["off", "minimal", "low", "medium", "high"]
        );
        item["thinkingLevelMap"] = json!({"off": null, "high": null, "xhigh": "high", "max": null});
        assert_eq!(
            pi_efforts(&item).unwrap(),
            ["minimal", "low", "medium", "xhigh"]
        );
        item["reasoning"] = json!(false);
        assert_eq!(pi_efforts(&item), Some(vec![]));
    }

    #[test]
    fn agy_groups_effort_variants_and_orders_levels() {
        let text = concat!(
            "Fetching available models...\n",
            "gemini-4-neon-high\tGemini Neon (High)\n",
            "gemini-4-neon-xhigh\tGemini Neon (XHigh)\n",
            "gemini-4-neon-medium\tGemini Neon (Medium)\n",
            "gemini-4-neon-low\tGemini Neon (Low)\n",
            "gemini-pro-orchestrator-neon\tOrchestrator (Neon)\n",
            "claude-opus-5-5-high\tClaude Opus 5.5 (High)\n",
            "claude-opus-5-5-low\tClaude Opus 5.5 (Low)\n",
            "--bad\tIgnored\n",
        );
        let result = parse(ProviderKind::Agy, text.as_bytes()).unwrap();
        assert_eq!(
            json!(result),
            json!([
                {"id": "gemini-4-neon", "name": "Gemini Neon", "efforts": ["low", "medium", "high", "xhigh"]},
                {"id": "gemini-pro-orchestrator-neon", "name": "Orchestrator (Neon)", "efforts": []},
                {"id": "claude-opus-5-5", "name": "Claude Opus 5.5", "efforts": ["low", "high"]}
            ])
        );
    }

    #[test]
    fn empty_and_malformed_catalogs_never_expose_diagnostics() {
        assert_eq!(parse(ProviderKind::Codex, br#"{"models":[]}"#), Err(EMPTY));
        for kind in [
            ProviderKind::Codex,
            ProviderKind::Claude,
            ProviderKind::Pi,
            ProviderKind::Agy,
        ] {
            assert_eq!(parse(kind, b"private"), Err(INVALID));
            assert_eq!(parse(kind, b"\xff"), Err(INVALID));
        }
        let failed = json!({"type": "control_response", "response": {
            "request_id": "pluck-models", "subtype": "error", "error": "private"
        }});
        let error = parse(ProviderKind::Claude, failed.to_string().as_bytes()).unwrap_err();
        assert!(!error.contains("private"));
        let failed = json!({"type": "response", "id": "pluck-models",
            "command": "get_available_models", "success": false, "error": "private"});
        let error = parse(ProviderKind::Pi, failed.to_string().as_bytes()).unwrap_err();
        assert!(!error.contains("private"));
    }
}
