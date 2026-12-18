use serde::Deserialize;
use std::collections::HashSet;

pub(super) const MAX_METADATA: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EditorCopy {
    Selection,
    Empty,
    Ambiguous,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Metadata {
    version: u32,
    is_from_empty_selection: bool,
    is_block: bool,
    // A required unit field accepts only an explicit JSON null. Multiple
    // cursors can copy entire lines even when isFromEmptySelection is false.
    #[serde(rename = "multicursorText")]
    _single_cursor: (),
}

/// Only pass the complete org.chromium.web-custom-data representation.
pub(super) fn editor_copy(bytes: &[u8]) -> EditorCopy {
    let Some(metadata) = metadata(bytes) else {
        return EditorCopy::Ambiguous;
    };
    if metadata.version != 1 || metadata.is_block {
        EditorCopy::Ambiguous
    } else if metadata.is_from_empty_selection {
        EditorCopy::Empty
    } else {
        EditorCopy::Selection
    }
}

fn metadata(mut bytes: &[u8]) -> Option<Metadata> {
    // Limit work on untrusted clipboard metadata, independently of text size.
    if bytes.len() > MAX_METADATA {
        return None;
    }
    let payload_size = word(&mut bytes)?;
    if bytes.len() != payload_size {
        return None;
    }
    let count = word(&mut bytes)?;
    if count > bytes.len() / 8 {
        return None;
    }
    let mut keys = HashSet::new();
    let mut found = None;
    for _ in 0..count {
        let key = string(&mut bytes)?;
        let value = string(&mut bytes)?;
        if key == "vscode-editor-data" {
            // Serde also accepts positional arrays for structs. Require an object.
            if !value.trim_start().starts_with('{') {
                return None;
            }
            found = Some(serde_json::from_str(&value).ok()?);
        }
        if key.is_empty() || !keys.insert(key) {
            return None;
        }
    }
    if !bytes.is_empty() {
        return None;
    }
    found
}

fn word(bytes: &mut &[u8]) -> Option<usize> {
    let (value, rest) = bytes.split_first_chunk::<4>()?;
    *bytes = rest;
    Some(u32::from_le_bytes(*value) as usize)
}

fn string(bytes: &mut &[u8]) -> Option<String> {
    let size = word(bytes)?.checked_mul(2)?;
    let (padded, rest) = bytes.split_at_checked(size.checked_next_multiple_of(4)?)?;
    let (data, padding) = padded.split_at(size);
    if padding.iter().any(|&byte| byte != 0) {
        return None;
    }
    *bytes = rest;
    let units = data
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes);
    char::decode_utf16(units).collect::<Result<_, _>>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "vscode-editor-data";
    const SINGLE: &str = r#"{"version":1,"id":"123","isFromEmptySelection":false,"isBlock":false,"multicursorText":null,"mode":"rust"}"#;

    fn pickle(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut bytes = vec![0; 4];
        bytes.extend((entries.len() as u32).to_le_bytes());
        for &(key, value) in entries {
            for field in [key, value] {
                bytes.extend((field.encode_utf16().count() as u32).to_le_bytes());
                bytes.extend(field.encode_utf16().flat_map(u16::to_le_bytes));
                bytes.resize(bytes.len().next_multiple_of(4), 0);
            }
        }
        let size = (bytes.len() - 4) as u32;
        bytes[..4].copy_from_slice(&size.to_le_bytes());
        bytes
    }

    #[test]
    fn reads_exact_entry_among_padded_and_non_bmp_fields() {
        let bytes = pickle(&[("a", "字🦀"), (KEY, SINGLE), ("other", "")]);
        assert_eq!(editor_copy(&bytes), EditorCopy::Selection);
        let empty = SINGLE.replacen("false", "true", 1);
        assert_eq!(editor_copy(&pickle(&[(KEY, &empty)])), EditorCopy::Empty);
    }

    #[test]
    fn rejects_missing_duplicate_and_lookalike_custom_entries() {
        assert_eq!(editor_copy(SINGLE.as_bytes()), EditorCopy::Ambiguous);
        for entries in [
            pickle(&[]),
            pickle(&[("text/plain", SINGLE), ("vscode-editor-data-extra", SINGLE)]),
            pickle(&[(KEY, SINGLE), (KEY, SINGLE)]),
            pickle(&[("a", ""), (KEY, SINGLE), ("a", "b")]),
        ] {
            assert_eq!(editor_copy(&entries), EditorCopy::Ambiguous);
        }
    }

    #[test]
    fn rejects_unknown_or_ambiguous_editor_metadata() {
        for value in [
            SINGLE.replace("version\":1", "version\":2"),
            SINGLE.replace("isBlock\":false", "isBlock\":true"),
            SINGLE.replace("null", "[\"line\"]"),
            SINGLE.replace("\"multicursorText\":null,", ""),
            SINGLE.replace("\"isFromEmptySelection\":false,", ""),
            SINGLE.replacen("false", "\"false\"", 1),
            SINGLE.replacen("false", "true,\"isFromEmptySelection\":false", 1),
            "[1,false,false,null]".into(),
            "{".into(),
        ] {
            assert_eq!(
                editor_copy(&pickle(&[(KEY, &value)])),
                EditorCopy::Ambiguous
            );
        }
    }

    #[test]
    fn rejects_invalid_lengths_padding_utf16_and_trailing_data() {
        let bytes = pickle(&[("a", "b"), (KEY, SINGLE)]);
        for end in 0..bytes.len() {
            assert_eq!(editor_copy(&bytes[..end]), EditorCopy::Ambiguous);
        }
        for offset in [0, 4, 8, 16] {
            let mut broken = bytes.clone();
            broken[offset..offset + 4].copy_from_slice(&u32::MAX.to_le_bytes());
            assert_eq!(editor_copy(&broken), EditorCopy::Ambiguous);
        }
        for (offset, value) in [(12, 0xd800_u16), (14, 1)] {
            let mut broken = bytes.clone();
            broken[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
            assert_eq!(editor_copy(&broken), EditorCopy::Ambiguous);
        }
        let mut trailing = pickle(&[(KEY, SINGLE), ("extra", "ignored")]);
        trailing[4..8].copy_from_slice(&1_u32.to_le_bytes());
        assert_eq!(editor_copy(&trailing), EditorCopy::Ambiguous);
    }
}
