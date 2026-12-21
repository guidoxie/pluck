use super::{AiError, agy::valid_conversation_id};
use serde_json::Value;

#[derive(Default)]
pub(super) struct Decoder {
    has_delta: bool,
    done: bool,
    conversation_id: Option<String>,
}

impl Decoder {
    pub fn line(
        &mut self,
        line: &[u8],
        emit: &mut impl FnMut(&str),
        on_session: &mut impl FnMut(&str),
    ) -> Result<(), AiError> {
        if line.iter().all(u8::is_ascii_whitespace) || self.done {
            return Ok(());
        }
        let item: Value = serde_json::from_slice(line).map_err(|_| AiError::InvalidStream)?;
        self.record_session(&item, on_session);
        match item["event"].as_str() {
            Some("init") => {}
            Some("step_update") => {
                let step = &item["step_update"];
                if is_forbidden_step(step) {
                    return Err(AiError::Rejected);
                }
                if step["step_type"] == "agent_response"
                    && let Some(delta) = step["text_delta"].as_str()
                    && !delta.is_empty()
                {
                    self.has_delta = true;
                    emit(delta);
                }
            }
            Some("result") => {
                let result = &item["result"];
                if result["status"].as_str() != Some("SUCCESS") {
                    return Err(AiError::Rejected);
                }
                if !self.has_delta
                    && let Some(text) = result["response"].as_str()
                    && !text.is_empty()
                {
                    emit(text);
                }
                self.done = true;
            }
            Some("error") => return Err(AiError::Rejected),
            _ => {}
        }
        Ok(())
    }

    pub fn finish(self) -> Result<(), AiError> {
        if self.done {
            Ok(())
        } else {
            Err(AiError::Incomplete)
        }
    }

    fn record_session(&mut self, item: &Value, on_session: &mut impl FnMut(&str)) {
        if self.conversation_id.is_some() {
            return;
        }
        let candidate = item["conversation_id"]
            .as_str()
            .or_else(|| item["step_update"]["conversation_id"].as_str())
            .or_else(|| item["result"]["conversation_id"].as_str());
        if let Some(id) = candidate
            && valid_conversation_id(id)
        {
            self.conversation_id = Some(id.to_owned());
            on_session(id);
        }
    }
}

fn is_forbidden_step(step: &Value) -> bool {
    matches!(step["step_type"].as_str(), Some("tool" | "subagent"))
        || step.get("tool_name").is_some_and(|v| !v.is_null())
        || step.get("tool_info").is_some_and(|v| !v.is_null())
        || step.get("subagent_info").is_some_and(|v| !v.is_null())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_agent_response_deltas_records_session_and_does_not_repeat_result() {
        let mut decoder = Decoder::default();
        let mut output = Vec::new();
        let mut sessions = Vec::new();
        for line in [
            r#"{"event":"init","conversation_id":"9ec58bfd-4d67-4f5e-83a5-9d907e9c6b1f","init":{}}"#,
            r#"{"event":"step_update","step_update":{"conversation_id":"9ec58bfd-4d67-4f5e-83a5-9d907e9c6b1f","step_type":"user_input","state":"DONE"}}"#,
            r#"{"event":"step_update","step_update":{"conversation_id":"9ec58bfd-4d67-4f5e-83a5-9d907e9c6b1f","step_type":"agent_response","state":"ACTIVE","text_delta":"你"}}"#,
            r#"{"event":"step_update","step_update":{"conversation_id":"9ec58bfd-4d67-4f5e-83a5-9d907e9c6b1f","step_type":"agent_response","state":"DONE","text_delta":"好"}}"#,
            r#"{"event":"step_update","step_update":{"conversation_id":"9ec58bfd-4d67-4f5e-83a5-9d907e9c6b1f","step_type":"checkpoint","state":"DONE"}}"#,
            r#"{"event":"result","result":{"conversation_id":"9ec58bfd-4d67-4f5e-83a5-9d907e9c6b1f","status":"SUCCESS","response":"你好"}}"#,
        ] {
            decoder
                .line(
                    line.as_bytes(),
                    &mut |s| output.push(s.to_owned()),
                    &mut |id| sessions.push(id.to_owned()),
                )
                .unwrap();
        }
        decoder.finish().unwrap();
        assert_eq!(output, ["你", "好"]);
        assert_eq!(sessions, ["9ec58bfd-4d67-4f5e-83a5-9d907e9c6b1f"]);
    }

    #[test]
    fn falls_back_to_result_response_when_no_delta_was_emitted() {
        let mut decoder = Decoder::default();
        let mut output = String::new();
        decoder
            .line(
                r#"{"event":"result","result":{"conversation_id":"abc-123","status":"SUCCESS","response":"最终回复"}}"#.as_bytes(),
                &mut |s| output.push_str(s),
                &mut |_| {},
            )
            .unwrap();
        decoder.finish().unwrap();
        assert_eq!(output, "最终回复");
    }

    #[test]
    fn rejects_tool_subagent_error_and_incomplete_streams() {
        let mut decoder = Decoder::default();
        let mut emit = |_: &str| panic!();
        assert!(matches!(
            decoder.line(
                br#"{"event":"step_update","step_update":{"step_type":"tool","tool_name":"run_command"}}"#,
                &mut emit,
                &mut |_| {}
            ),
            Err(AiError::Rejected)
        ));
        assert!(matches!(
            decoder.line(
                br#"{"event":"step_update","step_update":{"step_type":"subagent","subagent_info":{}}}"#,
                &mut emit,
                &mut |_| {}
            ),
            Err(AiError::Rejected)
        ));
        assert!(matches!(
            decoder.line(
                br#"{"event":"result","result":{"status":"ERROR","error":"secret"}}"#,
                &mut emit,
                &mut |_| {}
            ),
            Err(AiError::Rejected)
        ));
        assert!(matches!(
            decoder.line(b"not-json", &mut emit, &mut |_| {}),
            Err(AiError::InvalidStream)
        ));
        assert!(matches!(decoder.finish(), Err(AiError::Incomplete)));
    }
}
