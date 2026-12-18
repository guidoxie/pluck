use super::{SelectionError, SelectionText, vscode::EditorCopy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::macos) enum Evidence {
    Unknown,
    Range(usize),
    Terminal,
}

pub(super) fn classify(
    text: String,
    evidence: Evidence,
    metadata: Option<EditorCopy>,
) -> Result<SelectionText, SelectionError> {
    // A pasteboard change alone does not prove which text was selected.
    // A metadata-free copy may be the line under the cursor in an editor.
    let requires_confirmation = match (evidence, metadata) {
        (_, Some(EditorCopy::Empty)) => return Err(SelectionError::Empty),
        (_, Some(EditorCopy::Ambiguous)) => true,
        (Evidence::Range(units), _) => text.encode_utf16().count() != units,
        (_, Some(EditorCopy::Selection)) => text.ends_with(['\n', '\r']),
        (Evidence::Terminal, None) => false,
        (Evidence::Unknown, None) => true,
    };
    Ok(SelectionText {
        text,
        requires_confirmation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_evidence_before_sending_a_copy() {
        use Evidence::{Range, Terminal, Unknown};
        for (text, evidence, metadata, review) in [
            ("single line", Unknown, None, true),
            ("line\n", Unknown, None, true),
            ("line\r\n", Unknown, None, true),
            ("terminal\n", Terminal, None, false),
            ("中🦀", Range(3), None, false),
            ("中🦀", Range(2), None, true),
            ("first\nsecond", Unknown, Some(EditorCopy::Selection), false),
            ("line\n", Unknown, Some(EditorCopy::Selection), true),
            ("line", Range(8), Some(EditorCopy::Selection), true),
            ("line", Terminal, Some(EditorCopy::Ambiguous), true),
        ] {
            let actual = classify(text.into(), evidence, metadata).unwrap();
            assert_eq!(actual.text, text);
            assert_eq!(actual.requires_confirmation, review);
        }
        assert_eq!(
            classify("line\n".into(), Range(5), Some(EditorCopy::Empty)),
            Err(SelectionError::Empty)
        );
    }
}
