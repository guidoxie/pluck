mod buttons;
mod drag;
mod layout;

use super::popup::popup_behavior;
use block2::RcBlock;
pub use buttons::{ButtonBounds, Buttons, Interaction};
use dispatch2::{MainThreadBound, run_on_main};
use drag::ToolbarPanel;
use layout::Anchor;
pub use layout::{MenuSize, Offsets};
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSColor, NSEvent, NSEventMask, NSFloatingWindowLevel, NSScreen, NSWindow};
use std::{cell::RefCell, ptr::NonNull};
use tauri::{AppHandle, Manager, WebviewWindow};

struct Panel {
    panel: Retained<ToolbarPanel>,
    monitor: RefCell<Option<Retained<AnyObject>>>,
}

// Tauri keeps ownership of its hidden window and the webview's IPC channel.
// Host its content in a real non-activating panel, without changing the
// Objective-C class of a live Tao window or granting JS native window access.
pub fn install(host: &WebviewWindow) -> tauri::Result<()> {
    run_on_main(|mtm| {
        let ptr = host.ns_window()?.cast::<NSWindow>();
        // SAFETY: host owns this NSWindow for the lifetime of the call, on the main thread.
        let original = unsafe { ptr.as_ref() }.ok_or(tauri::Error::WindowNotFound)?;
        let view = original.contentView().ok_or(tauri::Error::WindowNotFound)?;
        let panel = ToolbarPanel::new(mtm, original.frame());
        panel.setFloatingPanel(true);
        panel.setLevel(NSFloatingWindowLevel);
        panel.setBecomesKeyOnlyIfNeeded(true);
        panel.setHidesOnDeactivate(false);
        panel.setHasShadow(false);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setAcceptsMouseMovedEvents(true);
        panel.setCollectionBehavior(popup_behavior(
            panel.collectionBehavior(),
            objc2::available!(macos = 13.0),
        ));
        original.setContentView(None);
        panel.setContentView(Some(&view));
        panel.track_hover(&view);
        host.manage(MainThreadBound::new(
            Panel {
                panel,
                monitor: RefCell::new(None),
            },
            mtm,
        ));
        Ok(())
    })
}

// The webview removes the menu immediately. Shrinking the transparent panel
// under the window server's drag would change the grab point.
pub async fn wait_for_native_drag(app: &AppHandle) {
    while NSEvent::pressedMouseButtons() & 1 != 0
        && run_on_main(|mtm| {
            app.try_state::<MainThreadBound<Panel>>()
                .is_some_and(|host| host.get(mtm).panel.dragging_natively())
        })
    {
        tokio::time::sleep(std::time::Duration::from_millis(16)).await;
    }
}

pub fn show(
    app: &AppHandle,
    id: &str,
    width: u32,
    height: u32,
    menu: Option<MenuSize>,
    buttons: Buttons,
) -> Result<Offsets, String> {
    run_on_main(|mtm| {
        let state = app
            .try_state::<MainThreadBound<Panel>>()
            .ok_or("划词浮条未就绪。")?;
        let host = state.get(mtm);
        let (anchor, screen) = if let Some(anchor) = host.panel.anchor() {
            (anchor, host.panel.screen())
        } else {
            let cursor = NSEvent::mouseLocation();
            let screen = NSScreen::screens(mtm).iter().find(|screen| {
                let r = screen.frame();
                (r.origin.x..r.origin.x + r.size.width).contains(&cursor.x)
                    && (r.origin.y..r.origin.y + r.size.height).contains(&cursor.y)
            });
            (Anchor::Cursor(cursor), screen)
        };
        let screen = screen
            .or_else(|| NSScreen::screens(mtm).firstObject())
            .ok_or("无法获取浮条所在的屏幕。")?;
        let (frame, offsets, strip) =
            layout::layout(anchor, screen.visibleFrame(), width, height, menu);
        host.panel.set_strip(strip, buttons);
        host.panel.setFrame_display(frame, true);
        host.panel.orderFrontRegardless();
        host.panel.refresh_hover();

        // Only dismiss an already visible panel. Never observe selection gestures
        // or read event contents. Remove the observer as soon as it is hidden.
        if host.monitor.borrow().is_none() {
            let app = app.clone();
            let id = id.to_owned();
            let handler = RcBlock::new(move |_: NonNull<NSEvent>| {
                crate::windows::dismiss_offer(&app, &id);
            });
            let mask = NSEventMask::LeftMouseDown
                | NSEventMask::RightMouseDown
                | NSEventMask::OtherMouseDown
                | NSEventMask::KeyDown;
            *host.monitor.borrow_mut() =
                NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &handler);
        }
        Ok(offsets)
    })
}

pub fn hide(app: &AppHandle) {
    run_on_main(|mtm| {
        let Some(state) = app.try_state::<MainThreadBound<Panel>>() else {
            return;
        };
        let host = state.get(mtm);
        if let Some(token) = host.monitor.take() {
            // SAFETY: token was returned by addGlobalMonitor and is taken exactly once.
            unsafe { NSEvent::removeMonitor(&token) };
        }
        host.panel.clear_strip();
        host.panel.orderOut(None);
    });
}
