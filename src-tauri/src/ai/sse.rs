use super::{AiError, MAX_FRAME_BYTES};
use serde_json::Value;

/// Keep undecoded bytes until a complete event arrives. Network chunks can
/// split a UTF-8 code point, a CRLF pair or a JSON message at any byte.
#[derive(Default)]
pub(super) struct Decoder {
    line: Vec<u8>,
    data: Vec<u8>,
    after_cr: bool,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8], emit: &mut impl FnMut(&str)) -> Result<bool, AiError> {
        for &byte in bytes {
            if std::mem::replace(&mut self.after_cr, byte == b'\r') && byte == b'\n' {
                continue;
            }
            if !matches!(byte, b'\n' | b'\r') {
                if self.line.len() + self.data.len() >= MAX_FRAME_BYTES {
                    return Err(AiError::InvalidStream);
                }
                self.line.push(byte);
                continue;
            }
            if self.line.is_empty() && !self.data.is_empty() {
                let done = dispatch(&self.data, emit)?;
                self.data.clear();
                if done {
                    return Ok(true);
                }
            } else if let Some(value) = self.line.strip_prefix(b"data:") {
                self.data
                    .extend_from_slice(value.strip_prefix(b" ").unwrap_or(value));
                self.data.push(b'\n');
            }
            self.line.clear();
        }
        Ok(false)
    }

    pub fn finish(&mut self, emit: &mut impl FnMut(&str)) -> Result<(), AiError> {
        if self.push(b"\n\n", emit)? {
            Ok(())
        } else {
            Err(AiError::Incomplete)
        }
    }
}

fn dispatch(data: &[u8], emit: &mut impl FnMut(&str)) -> Result<bool, AiError> {
    let data = std::str::from_utf8(data)
        .map_err(|_| AiError::InvalidStream)?
        .trim();
    if data.is_empty() || data == "[DONE]" {
        return Ok(!data.is_empty());
    }
    let event: Value = serde_json::from_str(data).map_err(|_| AiError::InvalidStream)?;
    if !event["error"].is_null() {
        return Err(AiError::Rejected);
    }
    let choice = &event["choices"][0];
    if let Some(text) = choice["delta"]["content"].as_str() {
        emit(text);
    }
    match choice["finish_reason"].as_str() {
        Some("stop") => Ok(true),
        Some(_) => Err(AiError::Incomplete),
        None => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_arbitrary_utf8_splits_comments_crlf_and_multiline_data() {
        let input = concat!(
            ": ping\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\r\n\r\n",
            "data: {\"choices\":\r\ndata:[{\"delta\":{\"content\":\"你\"}}]}\r\n\r\n",
            "data:{\"choices\":[{\"delta\":{\"content\":\" 好\"}}]}\r\r",
            "data: [DONE]\n\n",
        );
        let mut decoder = Decoder::default();
        let mut output = Vec::new();
        let mut done = false;
        for byte in input.as_bytes().chunks(1) {
            done = decoder
                .push(byte, &mut |s| output.push(s.to_owned()))
                .unwrap();
        }
        assert!(done);
        assert_eq!(output, ["你", " 好"]);
    }

    #[test]
    fn accepts_final_stop_without_trailing_blank_line() {
        let mut decoder = Decoder::default();
        decoder
            .push(
                br#"data: {"choices":[{"finish_reason":"stop"}]}"#,
                &mut |_| {},
            )
            .unwrap();
        decoder.finish(&mut |_| {}).unwrap();
    }

    #[test]
    fn reports_malformed_error_and_partial_streams() {
        let mut ignore = |_: &str| {};
        assert!(matches!(
            dispatch(b"bad data", &mut ignore),
            Err(AiError::InvalidStream)
        ));
        assert!(matches!(
            dispatch(br#"{"error":{"message":"bad"}}"#, &mut ignore),
            Err(AiError::Rejected)
        ));
        assert!(matches!(
            dispatch(br#"{"choices":[{"finish_reason":"length"}]}"#, &mut ignore),
            Err(AiError::Incomplete)
        ));
        assert!(matches!(
            Decoder::default().finish(&mut ignore),
            Err(AiError::Incomplete)
        ));
        assert!(matches!(
            Decoder::default().push(&vec![b'a'; MAX_FRAME_BYTES + 1], &mut ignore),
            Err(AiError::InvalidStream)
        ));
    }
}
