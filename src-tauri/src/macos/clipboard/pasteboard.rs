use dispatch2::{MainThreadBound, run_on_main};
use objc2::{ClassType, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSPasteboard, NSPasteboardAccessBehavior, NSPasteboardContentsOptions, NSPasteboardItem,
    NSPasteboardTypeString, NSPasteboardWriting,
};
use objc2_foundation::{NSArray, NSData, NSString};

use super::{Evidence, Pasteboard, SelectionError, SelectionText, vscode};

type SystemBoard = MainThreadBound<Retained<NSPasteboard>>;

pub(super) fn general() -> Result<SystemBoard, SelectionError> {
    run_on_main(|mtm| {
        // SAFETY: +generalPasteboard takes no arguments and returns an
        // NSPasteboard. A disconnected pasteboard server can return nil.
        let board: Option<Retained<NSPasteboard>> =
            unsafe { objc2::msg_send![NSPasteboard::class(), generalPasteboard] };
        board
            .map(|board| MainThreadBound::new(board, mtm))
            .ok_or(SelectionError::ClipboardUnavailable)
    })
}

// AppKit may have to ask the original owner for a promised representation.
// Keep AppKit objects on the main thread; polling and delays stay on the worker.
impl Pasteboard for SystemBoard {
    type Backup = MainThreadBound<<NSPasteboard as Pasteboard>::Backup>;

    fn version(&self) -> isize {
        self.get_on_main(|board| board.changeCount())
    }

    fn backup(&self) -> Result<Self::Backup, SelectionError> {
        run_on_main(|mtm| {
            self.get(mtm)
                .backup()
                .map(|items| MainThreadBound::new(items, mtm))
        })
    }

    fn text(&self, evidence: Evidence) -> Result<SelectionText, SelectionError> {
        self.get_on_main(|board| board.text(evidence))
    }

    fn restore(&self, backup: Self::Backup, expected: isize) -> Result<(), SelectionError> {
        run_on_main(move |mtm| self.get(mtm).restore(backup.into_inner(mtm), expected))
    }
}

impl Pasteboard for NSPasteboard {
    type Backup = Retained<NSArray<ProtocolObject<dyn NSPasteboardWriting>>>;

    fn version(&self) -> isize {
        self.changeCount()
    }

    fn backup(&self) -> Result<Self::Backup, SelectionError> {
        if objc2::available!(macos = 15.4)
            && self.accessBehavior() == NSPasteboardAccessBehavior::AlwaysDeny
        {
            return Err(SelectionError::ClipboardDenied);
        }
        let items = self
            .pasteboardItems()
            .ok_or(SelectionError::ClipboardUnavailable)?;
        if items.iter().any(|item| concealed(&item)) {
            return Err(SelectionError::ClipboardProtected);
        }
        if items.is_empty() && self.types().is_some_and(|types| !types.is_empty()) {
            return Err(SelectionError::ClipboardUnavailable);
        }
        // Board-level reads can combine multiple items. Only use that
        // representation if it unambiguously belongs to this one item.
        let single = (items.len() == 1).then_some(self);
        let mut copies = Vec::with_capacity(items.len());
        for item in items.iter() {
            let copy = duplicate(&item.types(), |kind| {
                item.dataForType(kind)
                    .or_else(|| single.and_then(|board| board.dataForType(kind)))
            })?;
            copies.push(ProtocolObject::from_retained(copy));
        }
        Ok(NSArray::from_retained_slice(&copies))
    }

    fn text(&self, evidence: Evidence) -> Result<SelectionText, SelectionError> {
        let items = self
            .pasteboardItems()
            .ok_or(SelectionError::ClipboardUnavailable)?;
        if items.iter().any(|item| concealed(&item)) {
            return Err(SelectionError::ClipboardProtected);
        }
        // SAFETY: AppKit exports this immutable NSString for the lifetime of the process.
        let plain_text = unsafe { NSPasteboardTypeString };
        let text = self
            .stringForType(plain_text)
            .map(|text| text.to_string())
            .ok_or(SelectionError::Empty)?;
        if items.len() != 1 {
            return Ok(SelectionText {
                text,
                requires_confirmation: true,
            });
        }
        let kind = NSString::from_str("org.chromium.web-custom-data");
        let metadata = items
            .firstObject()
            .and_then(|item| item.dataForType(&kind))
            .map(|data| {
                if data.length() > vscode::MAX_METADATA {
                    vscode::EditorCopy::Ambiguous
                } else {
                    vscode::editor_copy(&data.to_vec())
                }
            });
        super::evidence::classify(text, evidence, metadata)
    }

    fn restore(&self, backup: Self::Backup, expected: isize) -> Result<(), SelectionError> {
        // Recheck inside the same main-thread operation as the clear.
        if self.changeCount() != expected {
            return Err(SelectionError::ClipboardChanged);
        }
        let version =
            self.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
        if self.changeCount() != version {
            return Err(SelectionError::ClipboardChanged);
        }
        if !backup.is_empty() && !self.writeObjects(&backup) {
            return Err(SelectionError::Restore);
        }
        Ok(())
    }
}

fn concealed(item: &NSPasteboardItem) -> bool {
    item.types().iter().any(|kind| {
        matches!(
            kind.to_string().as_str(),
            "org.nspasteboard.ConcealedType" | "com.agilebits.onepassword"
        )
    })
}

fn marker_only(kind: &NSString) -> bool {
    // The dynamic UTI is the AppKit representation of WebKit's
    // "NeXT smart paste pasteboard type". Do not generalize to other dyn.* types.
    const SMART_PASTE: &str =
        "dyn.ah62d4rv4gu8y63n2nuuhg5pbsm4ca6dbsr4gnkduqf31k3pcr7u1e3basv61a3k";
    matches!(
        kind.to_string().as_str(),
        "org.nspasteboard.AutoGeneratedType" | "org.nspasteboard.TransientType" | SMART_PASTE
    )
}

// Pasteboard items are tied to their owner. Materialize every type before
// copying, including deferred representations and non-text binary content.
fn duplicate(
    types: &NSArray<NSString>,
    read: impl Fn(&NSString) -> Option<Retained<NSData>>,
) -> Result<Retained<NSPasteboardItem>, SelectionError> {
    let copy = NSPasteboardItem::new();
    let mut has_payload = false;
    for kind in types.iter() {
        let bytes = match read(&kind) {
            Some(data) => {
                has_payload = true;
                data
            }
            // These flags convey meaning by their presence alone. Keep
            // any actual bytes supplied, and never invent text or binary data.
            None if marker_only(&kind) => NSData::new(),
            None => return Err(SelectionError::Backup),
        };
        if !copy.setData_forType(&bytes, &kind) {
            return Err(SelectionError::Backup);
        }
    }
    has_payload.then_some(copy).ok_or(SelectionError::Backup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::rc::autoreleasepool;
    use objc2_foundation::{NSData, NSString};

    #[test]
    fn text_with_a_presence_only_marker_preserves_both_types() {
        autoreleasepool(|_| {
            let plain = NSString::from_str("public.utf8-plain-text");
            for name in [
                "org.nspasteboard.AutoGeneratedType",
                "org.nspasteboard.TransientType",
                "dyn.ah62d4rv4gu8y63n2nuuhg5pbsm4ca6dbsr4gnkduqf31k3pcr7u1e3basv61a3k",
            ] {
                let marker = NSString::from_str(name);
                let types = NSArray::from_slice(&[&*plain, &*marker]);
                let copy = duplicate(&types, |kind| {
                    (kind == &*plain).then(|| NSData::with_bytes(b"original"))
                })
                .unwrap();
                assert_eq!(copy.dataForType(&plain).unwrap().to_vec(), b"original");
                assert_eq!(copy.dataForType(&marker).unwrap().length(), 0);
            }
        });
    }

    #[test]
    fn missing_payloads_are_not_empty_markers() {
        autoreleasepool(|_| {
            let plain = NSString::from_str("public.utf8-plain-text");
            for name in [
                "public.rtf",
                "public.png",
                "com.example.opaque",
                "org.nspasteboard.source",
            ] {
                let kind = NSString::from_str(name);
                let types = NSArray::from_slice(&[&*plain, &*kind]);
                let result = duplicate(&types, |kind| {
                    (kind == &*plain).then(|| NSData::with_bytes(b"original"))
                });
                assert!(matches!(result, Err(SelectionError::Backup)));
            }
            let marker = NSString::from_str("org.nspasteboard.AutoGeneratedType");
            let types = NSArray::from_slice(&[&*marker]);
            assert!(matches!(
                duplicate(&types, |_| None),
                Err(SelectionError::Backup)
            ));
        });
    }

    #[test]
    fn snapshot_preserves_all_bytes_of_detached_item() {
        autoreleasepool(|_| {
            let item = NSPasteboardItem::new();
            let plain = NSString::from_str("public.utf8-plain-text");
            let binary = NSString::from_str("public.png");
            assert!(item.setData_forType(&NSData::with_bytes(b"text"), &plain));
            assert!(item.setData_forType(&NSData::with_bytes(&[255, 0, 1]), &binary));
            let copy = duplicate(&item.types(), |kind| item.dataForType(kind)).unwrap();
            assert_eq!(copy.dataForType(&plain).unwrap().to_vec(), b"text");
            assert_eq!(copy.dataForType(&binary).unwrap().to_vec(), [255, 0, 1]);
        });
    }

    #[test]
    fn cannot_copy_unavailable_or_concealed_item() {
        autoreleasepool(|_| {
            let item = NSPasteboardItem::new();
            assert!(matches!(
                duplicate(&item.types(), |kind| item.dataForType(kind)),
                Err(SelectionError::Backup)
            ));
            let concealed = NSString::from_str("org.nspasteboard.ConcealedType");
            assert!(item.setData_forType(&NSData::with_bytes(&[]), &concealed));
            assert!(super::concealed(&item));
        });
    }
}
