use crate::config;
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSCalibratedRGBColorSpace, NSCompositingOperation,
    NSGraphicsContext, NSImage, NSImageInterpolation, NSRunningApplication, NSWorkspace,
};
use objc2_foundation::{NSBundle, NSDictionary, NSFileManager, NSPoint, NSRect, NSSize, NSString};
use serde::Serialize;
use std::collections::HashMap;

const ICON_SIZE: isize = 72;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub bundle_id: String,
    pub name: Option<String>,
    pub icon: Option<String>,
}

pub fn resolve_apps(bundle_ids: Vec<String>) -> Vec<AppInfo> {
    autoreleasepool(|_| {
        let mut cache: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();
        bundle_ids
            .into_iter()
            .map(|raw| {
                let id = raw.trim().to_owned();
                if !config::valid_bundle_id(&id) {
                    return AppInfo {
                        bundle_id: id,
                        name: None,
                        icon: None,
                    };
                }
                let key = id.to_ascii_lowercase();
                let (name, icon) = cache
                    .entry(key)
                    .or_insert_with(|| lookup_app_metadata(&id))
                    .clone();
                AppInfo {
                    bundle_id: id,
                    name,
                    icon,
                }
            })
            .collect()
    })
}

fn lookup_app_metadata(bundle_id: &str) -> (Option<String>, Option<String>) {
    let workspace = NSWorkspace::sharedWorkspace();
    let ns_id = NSString::from_str(bundle_id);

    if let Some(url) = workspace.URLForApplicationWithBundleIdentifier(&ns_id)
        && let Some(ns_path) = url.path()
    {
        let bundle = NSBundle::bundleWithURL(&url);
        let name = display_name_for_path(&ns_path, bundle.as_deref());
        let icon = icon_for_path(&ns_path);
        return (name, icon);
    }

    let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&ns_id);
    if running.count() > 0 {
        let app = running.objectAtIndex(0);
        if let Some(url) = app.bundleURL()
            && let Some(ns_path) = url.path()
        {
            let bundle = NSBundle::bundleWithURL(&url);
            let name = display_name_for_path(&ns_path, bundle.as_deref()).or_else(|| {
                app.localizedName()
                    .and_then(|n| normalize_display_name(&n.to_string()))
            });
            let icon = icon_for_path(&ns_path)
                .or_else(|| app.icon().and_then(|img| render_icon_png(&img)));
            return (name, icon);
        }
        let name = app
            .localizedName()
            .and_then(|n| normalize_display_name(&n.to_string()));
        let icon = app.icon().and_then(|img| render_icon_png(&img));
        return (name, icon);
    }

    (None, None)
}

fn display_name_for_path(ns_path: &NSString, bundle: Option<&NSBundle>) -> Option<String> {
    let fm_name = NSFileManager::defaultManager().displayNameAtPath(ns_path);
    if let Some(name) = normalize_display_name(&fm_name.to_string()) {
        return Some(name);
    }
    let bundle = bundle?;
    for key in ["CFBundleDisplayName", "CFBundleName"] {
        if let Some(obj) = bundle.objectForInfoDictionaryKey(&NSString::from_str(key))
            && let Ok(value) = obj.downcast::<NSString>()
            && let Some(name) = normalize_display_name(&value.to_string())
        {
            return Some(name);
        }
    }
    None
}

fn normalize_display_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_suffix(".app")
        .or_else(|| trimmed.strip_suffix(".APP"))
        .unwrap_or(trimmed)
        .trim();
    if stripped.is_empty() {
        None
    } else {
        Some(stripped.to_owned())
    }
}

fn icon_for_path(ns_path: &NSString) -> Option<String> {
    let image = NSWorkspace::sharedWorkspace().iconForFile(ns_path);
    render_icon_png(&image)
}

fn render_icon_png(image: &NSImage) -> Option<String> {
    let size = ICON_SIZE as f64;
    // SAFETY: Passing null planes tells AppKit to allocate and own the RGBA pixel buffer
    // for the 72x72 bitmap representation.
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            ICON_SIZE,
            ICON_SIZE,
            8,
            4,
            true,
            false,
            NSCalibratedRGBColorSpace,
            0,
            0,
        )
    }?;
    rep.setSize(NSSize::new(size, size));

    let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&ctx));
    ctx.setImageInterpolation(NSImageInterpolation::High);
    image.drawInRect_fromRect_operation_fraction(
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(size, size)),
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0)),
        NSCompositingOperation::Copy,
        1.0,
    );
    NSGraphicsContext::restoreGraphicsState_class();

    let props = NSDictionary::new();
    // SAFETY: `props` is a valid empty dictionary matching `NSBitmapImageRepPropertyKey` -> `AnyObject`.
    let png_data =
        unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props) }?;
    // SAFETY: `png_data` is retained for the duration of this borrow and never mutated.
    let bytes = unsafe { png_data.as_bytes_unchecked() };
    if bytes.is_empty() {
        return None;
    }
    let mut uri = String::with_capacity(22 + bytes.len().div_ceil(3) * 4);
    uri.push_str("data:image/png;base64,");
    encode_base64_into(bytes, &mut uri);
    Some(uri)
}

fn encode_base64_into(input: &[u8], out: &mut String) {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_display_names_and_strips_app_suffix() {
        assert_eq!(normalize_display_name("Safari.app"), Some("Safari".into()));
        assert_eq!(
            normalize_display_name("  Safari 浏览器.app  "),
            Some("Safari 浏览器".into())
        );
        assert_eq!(normalize_display_name("微信"), Some("微信".into()));
        assert_eq!(normalize_display_name("   .app "), None);
        assert_eq!(normalize_display_name(""), None);
    }

    #[test]
    fn base64_encodes_rfc4648_vectors() {
        for (input, expected) in [
            (&b""[..], ""),
            (&b"f"[..], "Zg=="),
            (&b"fo"[..], "Zm8="),
            (&b"foo"[..], "Zm9v"),
            (&b"foobar"[..], "Zm9vYmFy"),
        ] {
            let mut out = String::new();
            encode_base64_into(input, &mut out);
            assert_eq!(out, expected);
        }
    }

    #[test]
    fn resolves_installed_macos_app_and_handles_unknown_ids() {
        let results = resolve_apps(vec![
            "com.apple.finder".into(),
            "com.example.definitely-not-installed-pluck-test".into(),
            "invalid id".into(),
        ]);
        assert_eq!(results.len(), 3);
        assert_eq!(results[0].bundle_id, "com.apple.finder");
        assert!(results[0].name.as_deref().is_some_and(|n| !n.is_empty()));
        let icon = results[0]
            .icon
            .as_deref()
            .expect("Finder icon should resolve to PNG data URI");
        assert!(icon.starts_with("data:image/png;base64,iVBORw0KGgo"));
        assert_eq!(
            results[1],
            AppInfo {
                bundle_id: "com.example.definitely-not-installed-pluck-test".into(),
                name: None,
                icon: None,
            }
        );
        assert_eq!(
            results[2],
            AppInfo {
                bundle_id: "invalid id".into(),
                name: None,
                icon: None,
            }
        );
    }
}
