use super::AiError;
use serde_json::Value;

#[derive(Default)]
pub(super) struct Decoder {
    answer: String,
    done: bool,
}

impl Decoder {
    pub fn line(&mut self, line: &[u8], emit: &mut impl FnMut(&str)) -> Result<(), AiError> {
        if self.done || line.iter().all(u8::is_ascii_whitespace) {
            return Ok(());
        }
        let event: Value = serde_json::from_slice(line).map_err(|_| AiError::InvalidStream)?;
        let kind = event["type"].as_str().ok_or(AiError::InvalidStream)?;
        match kind {
            "thread.started" | "turn.started" => {}
            "item.started" | "item.updated" | "item.completed" => {
                let item = &event["item"];
                match item["type"].as_str() {
                    Some("agent_message") if kind == "item.completed" => {
                        // Older versions omit the phase. Keep only the last candidate
                        // until the turn succeeds, as a later event may still fail.
                        if item["phase"].is_null() || item["phase"] == "final_answer" {
                            self.answer = item["text"]
                                .as_str()
                                .ok_or(AiError::InvalidStream)?
                                .to_owned();
                        }
                    }
                    Some("agent_message" | "reasoning" | "todo_list") => {}
                    // Reject tool activity at its first event, including new tool kinds.
                    Some(_) => return Err(AiError::Rejected),
                    None => return Err(AiError::InvalidStream),
                }
            }
            "turn.completed" => {
                if self.answer.trim().is_empty() {
                    return Err(AiError::Empty);
                }
                emit(&self.answer);
                self.done = true;
            }
            "error" | "turn.failed" => return Err(AiError::Rejected),
            _ => return Err(AiError::InvalidStream),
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_only_the_last_answer_once_the_turn_succeeds() {
        let mut decoder = Decoder::default();
        for line in [
            "",
            r#"{"type":"thread.started","thread_id":"thread"}"#,
            r#"{"type":"turn.started"}"#,
            r#"{"type":"item.completed","item":{"type":"reasoning","text":"private"}}"#,
            r#"{"type":"item.updated","item":{"type":"agent_message","text":"partial"}}"#,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"draft"}}"#,
            r#"{"type":"item.completed","item":{"type":"agent_message","phase":"final_answer","text":"答复\n"}}"#,
            r#"{"type":"item.completed","item":{"type":"agent_message","phase":"commentary","text":"private"}}"#,
        ] {
            decoder.line(line.as_bytes(), &mut |_| panic!()).unwrap();
        }
        let mut output = Vec::new();
        for _ in 0..2 {
            decoder
                .line(br#"{"type":"turn.completed"}"#, &mut |s| {
                    output.push(s.to_owned())
                })
                .unwrap();
        }
        decoder.finish().unwrap();
        assert_eq!(output, ["答复\n"]);
    }

    #[test]
    fn unphased_messages_require_a_successful_turn() {
        let answer = br#"{"type":"item.completed","item":{"type":"agent_message","text":"final"}}"#;
        let mut decoder = Decoder::default();
        decoder.line(answer, &mut |_| panic!()).unwrap();
        let mut output = String::new();
        decoder
            .line(br#"{"type":"turn.completed"}"#, &mut |s| output.push_str(s))
            .unwrap();
        decoder.finish().unwrap();
        assert_eq!(output, "final");

        for failure in [
            r#"{"type":"error","message":"private"}"#,
            r#"{"type":"turn.failed","error":{"message":"private"}}"#,
            r#"{"type":"item.started","item":{"type":"command_execution"}}"#,
            r#"{"type":"item.updated","item":{"type":"mcp_tool_call"}}"#,
            r#"{"type":"item.completed","item":{"type":"file_change"}}"#,
            r#"{"type":"item.completed","item":{"type":"web_search"}}"#,
        ] {
            let mut decoder = Decoder::default();
            decoder.line(answer, &mut |_| panic!()).unwrap();
            assert!(matches!(
                decoder.line(failure.as_bytes(), &mut |_| panic!()),
                Err(AiError::Rejected)
            ));
        }
        let mut decoder = Decoder::default();
        decoder.line(answer, &mut |_| panic!()).unwrap();
        assert!(matches!(decoder.finish(), Err(AiError::Incomplete)));
    }

    #[test]
    fn rejects_malformed_events_and_empty_answers() {
        for line in [
            "not-json",
            r#"{"type":"item.completed"}"#,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":1}}"#,
        ] {
            assert!(matches!(
                Decoder::default().line(line.as_bytes(), &mut |_| panic!()),
                Err(AiError::InvalidStream)
            ));
        }
        for line in [
            "",
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"  "}}"#,
            r#"{"type":"item.completed","item":{"type":"agent_message","phase":"commentary","text":"private"}}"#,
        ] {
            let mut decoder = Decoder::default();
            decoder.line(line.as_bytes(), &mut |_| panic!()).unwrap();
            assert!(matches!(
                decoder.line(br#"{"type":"turn.completed"}"#, &mut |_| panic!()),
                Err(AiError::Empty)
            ));
        }
    }
}
