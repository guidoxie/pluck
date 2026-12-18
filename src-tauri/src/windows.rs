use crate::{macos::selection::Selection, streams::Streams};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewWindow, WindowEvent,
};

#[derive(Default)]
pub struct Popup {
    pub ready: tokio::sync::watch::Sender<bool>,
    pinned: AtomicBool,
    visible: AtomicBool,
}

impl Popup {
    pub fn set_pinned(&self, pinned: bool) {
        if self.visible.load(Ordering::SeqCst) {
            self.pinned.store(pinned, Ordering::SeqCst);
        }
    }
}

pub fn loading(app: &AppHandle) {
    let popup = app.state::<Popup>();
    popup.ready.send_replace(false);
    if let Err(error) = hide(app) {
        eprintln!("Failed to reset reloading popup: {error}");
    }
}

fn find(app: &AppHandle, label: &str) -> tauri::Result<WebviewWindow> {
    app.get_webview_window(label)
        .ok_or(tauri::Error::WindowNotFound)
}

pub fn prepare_popup(app: &AppHandle) -> tauri::Result<()> {
    crate::macos::popup::allow_fullscreen(&find(app, "popup")?)
}

pub fn settings(app: &AppHandle) -> tauri::Result<()> {
    let window = find(app, "settings")?;
    window.unminimize()?;
    window.show()?;
    window.set_focus()
}

pub fn hide(app: &AppHandle) -> tauri::Result<()> {
    let popup = app.state::<Popup>();
    if popup.visible.swap(false, Ordering::SeqCst) {
        app.state::<Streams>().select(None);
        popup.pinned.store(false, Ordering::SeqCst);
        find(app, "popup")?.hide()?;
        if *popup.ready.borrow() {
            app.emit_to("popup", "pluck:popup-hidden", ())?;
        }
    }
    Ok(())
}

pub fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    let app = window.app_handle();
    let result = match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if window.label() == "popup" {
                hide(app)
            } else {
                window.hide()
            }
        }
        WindowEvent::Focused(false)
            if window.label() == "popup" && !app.state::<Popup>().pinned.load(Ordering::SeqCst) =>
        {
            hide(app)
        }
        _ => return,
    };
    if let Err(error) = result {
        eprintln!("Failed to hide {}: {error}", window.label());
    }
}

pub fn present(app: &AppHandle, result: Result<Selection, String>) -> tauri::Result<()> {
    let popup = find(app, "popup")?;
    position(app, &popup)?;
    let (name, payload) = match result {
        Ok(Selection {
            content,
            source_app,
        }) => {
            let payload = json!({
                "text": content.text,
                "sourceApp": source_app,
                "actionId": "translate",
                "requiresConfirmation": content.requires_confirmation,
            });
            app.state::<Streams>().select(Some(content));
            ("pluck:selection", payload)
        }
        Err(message) => {
            app.state::<Streams>().select(None);
            ("pluck:selection-error", json!({"message": message}))
        }
    };
    popup.show()?;
    popup.set_focus()?;
    app.state::<Popup>().visible.store(true, Ordering::SeqCst);
    app.emit_to("popup", name, payload)
}

fn position(app: &AppHandle, popup: &WebviewWindow) -> tauri::Result<()> {
    let Some(primary) = app.primary_monitor()? else {
        return popup.center();
    };
    // Tao for macOS reports the cursor in primary-display pixels, but tests
    // monitor membership in points and returns each work area in its own pixels.
    let point = app
        .cursor_position()?
        .to_logical::<f64>(primary.scale_factor());
    let monitor = app.monitor_from_point(point.x, point.y)?.unwrap_or(primary);
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let location = place(
        point,
        area.position.to_logical(scale),
        area.size.to_logical(scale),
        popup.outer_size()?.to_logical(popup.scale_factor()?),
    );
    popup.set_position(location)
}

fn place(
    point: LogicalPosition<f64>,
    origin: LogicalPosition<f64>,
    screen: LogicalSize<f64>,
    card: LogicalSize<f64>,
) -> LogicalPosition<f64> {
    fn axis(pointer: f64, start: f64, length: f64, size: f64) -> f64 {
        let end = start + length - size;
        let preferred = if pointer + 12.0 <= end {
            pointer + 12.0
        } else {
            pointer - size - 12.0
        };
        preferred.clamp(start, end.max(start))
    }
    LogicalPosition::new(
        axis(point.x, origin.x, screen.width, card.width),
        axis(point.y, origin.y, screen.height, card.height),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flips_above_and_left_at_edges_of_an_offset_display() {
        let pos = place(
            (-5., 797.).into(),
            (-1280., 24.).into(),
            (1280., 776.).into(),
            (440., 340.).into(),
        );
        assert_eq!(pos, (-457., 445.).into());
    }

    #[test]
    fn mixed_density_retains_logical_offset() {
        let point = tauri::PhysicalPosition::new(3060., 100.).to_logical(2.);
        let work = tauri::PhysicalPosition::new(1440, 24).to_logical(1.);
        let card = tauri::PhysicalSize::new(880, 680).to_logical(2.);
        assert_eq!(
            place(point, work, (1024., 700.).into(), card),
            (1542., 62.).into()
        );
    }

    #[test]
    fn tiny_work_area_never_inverts_clamp_bounds() {
        let pos = place(
            (20., 20.).into(),
            (0., 24.).into(),
            (320., 300.).into(),
            (440., 340.).into(),
        );
        assert_eq!(pos, (0., 24.).into());
    }
}
