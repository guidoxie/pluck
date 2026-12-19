use super::{AiError, MAX_FRAME_BYTES};
use serde_json::Value;

#[derive(Default)]
enum Phase {
    #[default]
    Streaming,
    Confirmed,
    Settled,
}

#[derive(Default)]
pub(super) struct Decoder {
    phase: Phase,
    streamed: String,
}

impl Decoder {
    pub fn line(&mut self, line: &[u8], emit: &mut impl FnMut(&str)) -> Result<(), AiError> {
        if line.iter().all(u8::is_ascii_whitespace) || matches!(self.phase, Phase::Settled) {
            return Ok(());
        }
        let item: Value = serde_json::from_slice(line).map_err(|_| AiError::InvalidStream)?;
        match item["type"].as_str().ok_or(AiError::InvalidStream)? {
            "message_update" => {
                let event = &item["assistantMessageEvent"];
                match event["type"].as_str().ok_or(AiError::InvalidStream)? {
                    "text_delta" => {
                        let text = event["delta"].as_str().ok_or(AiError::InvalidStream)?;
                        // The complete answer must also fit in a single message_end frame.
                        if !matches!(self.phase, Phase::Streaming)
                            || self.streamed.len() + text.len() > MAX_FRAME_BYTES
                        {
                            return Err(AiError::InvalidStream);
                        }
                        if !text.is_empty() {
                            self.streamed.push_str(text);
                            emit(text);
                        }
                    }
                    "error" | "toolcall_start" | "toolcall_delta" | "toolcall_end" => {
                        return Err(AiError::Rejected);
                    }
                    "done" if event["reason"] == "toolUse" => return Err(AiError::Rejected),
                    _ => {}
                }
            }
            "message_start" | "message_end" => {
                let message = &item["message"];
                match message["role"].as_str().ok_or(AiError::InvalidStream)? {
                    "assistant" if item["type"] == "message_end" => self.confirm(message, emit)?,
                    "toolResult" | "bashExecution" => return Err(AiError::Rejected),
                    _ => {}
                }
            }
            "error" | "tool_execution_start" | "tool_execution_update" | "tool_execution_end" => {
                return Err(AiError::Rejected);
            }
            "turn_end"
                if item["toolResults"]
                    .as_array()
                    .is_some_and(|tools| !tools.is_empty()) =>
            {
                return Err(AiError::Rejected);
            }
            "auto_retry_end" if item["success"] == false => return Err(AiError::Rejected),
            // agent_end alone can still be followed by a retry.
            "agent_settled" => {
                if item["aborted"].as_bool().ok_or(AiError::InvalidStream)?
                    || !matches!(self.phase, Phase::Confirmed)
                {
                    return Err(AiError::Incomplete);
                }
                self.phase = Phase::Settled;
            }
            _ => {}
        }
        Ok(())
    }

    fn confirm(&mut self, message: &Value, emit: &mut impl FnMut(&str)) -> Result<(), AiError> {
        match message["stopReason"].as_str() {
            Some("stop") => {}
            Some("toolUse" | "error") => return Err(AiError::Rejected),
            Some("length" | "aborted" | "pending" | "deferred") => return Err(AiError::Incomplete),
            _ => return Err(AiError::InvalidStream),
        }
        if !matches!(self.phase, Phase::Streaming) {
            return Err(AiError::InvalidStream);
        }
        let mut answer = String::new();
        for block in message["content"]
            .as_array()
            .ok_or(AiError::InvalidStream)?
        {
            match block["type"].as_str() {
                Some("text") => {
                    answer.push_str(block["text"].as_str().ok_or(AiError::InvalidStream)?)
                }
                Some("thinking") => {}
                Some("toolCall") => return Err(AiError::Rejected),
                _ => return Err(AiError::InvalidStream),
            }
        }
        // Pluck can append missing text, but cannot replace a conflicting prefix.
        let suffix = answer
            .strip_prefix(&self.streamed)
            .ok_or(AiError::InvalidStream)?;
        if !suffix.is_empty() {
            emit(suffix);
        }
        self.streamed = answer;
        self.phase = Phase::Confirmed;
        Ok(())
    }

    pub fn finish(self) -> Result<(), AiError> {
        if !matches!(self.phase, Phase::Settled) {
            Err(AiError::Incomplete)
        } else if self.streamed.trim().is_empty() {
            Err(AiError::Empty)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELTA: &str = r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","contentIndex":1,"delta":"你"}}"#;
    const END: &str = r#"{"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"thinking","thinking":"hidden"},{"type":"text","text":"你"},{"type":"text","text":"好"}]}}"#;
    const SETTLED: &str = r#"{"type":"agent_settled","aborted":false}"#;

    fn decode(lines: &[&str]) -> Result<Vec<String>, AiError> {
        let mut decoder = Decoder::default();
        let mut output = Vec::new();
        for line in lines {
            decoder.line(line.as_bytes(), &mut |s| output.push(s.to_owned()))?;
        }
        decoder.finish()?;
        Ok(output)
    }

    #[test]
    fn only_streams_assistant_text_once() {
        let output = decode(&[
            r#"{"type":"session","version":3}"#,
            r#"{"type":"message_end","message":{"role":"user","content":"input"}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"thinking_delta","delta":"hidden"}}"#,
            DELTA,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","contentIndex":2,"delta":"好"}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_end","content":"好"}}"#,
            END,
            r#"{"type":"turn_end","message":{"content":"ignored"},"toolResults":[]}"#,
            r#"{"type":"agent_end","messages":[],"willRetry":false}"#,
            SETTLED,
        ]).unwrap();
        assert_eq!(output, ["你", "好"]);
    }

    #[test]
    fn fills_missing_text_only_from_a_matching_final_message() {
        assert_eq!(decode(&[END, SETTLED]).unwrap(), ["你好"]);
        assert_eq!(decode(&[DELTA, END, SETTLED]).unwrap(), ["你", "好"]);
        assert!(matches!(
            decode(&[DELTA, DELTA, END, SETTLED]),
            Err(AiError::InvalidStream)
        ));
    }

    #[test]
    fn requires_a_completed_message_and_successful_settlement() {
        for lines in [
            &[END, r#"{"type":"agent_end","willRetry":false}"#][..],
            &[DELTA, SETTLED],
            &[END, r#"{"type":"agent_settled","aborted":true}"#],
            &[r#"{"type":"message_end","message":{"role":"assistant","stopReason":"length"}}"#],
        ] {
            assert!(matches!(decode(lines), Err(AiError::Incomplete)));
        }
        let empty = r#"{"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"thinking","thinking":"hidden"}]}}"#;
        assert!(matches!(decode(&[empty, SETTLED]), Err(AiError::Empty)));
    }

    #[test]
    fn rejects_errors_and_tools_without_forwarding_their_content() {
        for line in [
            r#"{"type":"error","message":"secret"}"#,
            r#"{"type":"message_end","message":{"role":"assistant","stopReason":"error","errorMessage":"secret"}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_delta","delta":"secret"}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"done","reason":"toolUse"}}"#,
            r#"{"type":"message_end","message":{"role":"assistant","stopReason":"toolUse"}}"#,
            r#"{"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"text","text":"secret"},{"type":"toolCall"}]}}"#,
            r#"{"type":"tool_execution_update","partialResult":"secret"}"#,
            r#"{"type":"turn_end","toolResults":[{"content":"secret"}]}"#,
            r#"{"type":"message_end","message":{"role":"toolResult","content":"secret"}}"#,
        ] {
            assert!(matches!(
                Decoder::default().line(line.as_bytes(), &mut |_| panic!()),
                Err(AiError::Rejected)
            ));
        }
    }

    #[test]
    fn rejects_malformed_frames() {
        for line in [
            "not-json",
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta"}}"#,
            r#"{"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"text"}]}}"#,
            r#"{"type":"agent_settled"}"#,
        ] {
            assert!(matches!(decode(&[line]), Err(AiError::InvalidStream)));
        }
    }
}
