use crate::{
    actions::{Choice, Offer},
    macos::panel,
    shortcut::ShortcutStateInfo,
    streams::Streams,
};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewWindow, WindowEvent,
};

mod readiness;
use readiness::Readiness;

#[derive(Default)]
pub struct Popup {
    pub ready: Readiness,
    pub toolbar_ready: Readiness,
    pinned: AtomicBool,
    visible: AtomicBool,
}

impl Popup {
    pub fn retry_failed(&self, app: &AppHandle) {
        for (label, state) in [("popup", &self.ready), ("toolbar", &self.toolbar_ready)] {
            if state.begin_retry()
                && let Err(error) = find(app, label).and_then(|window| window.reload())
            {
                state.report(false);
                eprintln!("Failed to reload {label}: {error}");
            }
        }
    }

    pub fn set_pinned(&self, pinned: bool) {
        if self.visible.load(Ordering::SeqCst) {
            self.pinned.store(pinned, Ordering::SeqCst);
        }
    }
}

pub fn loading(app: &AppHandle, label: &str) {
    let popup = app.state::<Popup>();
    if label == "toolbar" {
        popup.toolbar_ready.loading();
    } else {
        popup.ready.loading();
    }
    clear_offer(app);
    if let Err(error) = hide(app) {
        eprintln!("Failed to reset reloading popup: {error}");
    }
}

fn find(app: &AppHandle, label: &str) -> tauri::Result<WebviewWindow> {
    app.get_webview_window(label)
        .ok_or(tauri::Error::WindowNotFound)
}

pub fn prepare_popup(app: &AppHandle) -> tauri::Result<()> {
    crate::macos::popup::allow_fullscreen(&find(app, "popup")?)?;
    panel::install(&find(app, "toolbar")?)
}

pub fn settings(app: &AppHandle) -> tauri::Result<()> {
    clear_offer(app);
    let window = find(app, "settings")?;
    window.unminimize()?;
    window.show()?;
    window.set_focus()
}

pub fn hide(app: &AppHandle) -> tauri::Result<()> {
    let popup = app.state::<Popup>();
    if popup.visible.swap(false, Ordering::SeqCst) {
        app.state::<Streams>().reset();
        popup.pinned.store(false, Ordering::SeqCst);
        find(app, "popup")?.hide()?;
        if popup.ready.is_ready() {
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
            } else if window.label() == "toolbar" {
                clear_offer(app);
                Ok(())
            } else {
                app.state::<Streams>().cancel_trial(None);
                app.state::<Streams>().cancel_models(None);
                window.hide()
            }
        }
        WindowEvent::Focused(true) if window.label() == "settings" => {
            clear_offer(app);
            Ok(())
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

fn hide_panel(app: &AppHandle) {
    panel::hide(app);
    if app.state::<Popup>().toolbar_ready.is_ready() {
        let _ = app.emit_to("toolbar", "pluck:toolbar-hidden", ());
    }
}

fn clear_offer(app: &AppHandle) {
    if app.state::<Streams>().clear_offer() {
        hide_panel(app);
    }
}

pub fn dismiss_offer(app: &AppHandle, id: &str) {
    dispatch2::run_on_main(|_| {
        if app.state::<Streams>().pending(id) {
            clear_offer(app);
        }
    });
}

pub fn invalidate(app: &AppHandle) {
    dispatch2::run_on_main(|_| {
        if let Some(shortcut) = app.try_state::<ShortcutStateInfo>() {
            shortcut.advance();
        }
        hide_panel(app);
        app.state::<Streams>().reset();
        if let Err(error) = hide(app) {
            eprintln!("Failed to clear previous result: {error}");
        }
    });
}

pub fn present(app: &AppHandle, result: Result<Offer, String>) -> tauri::Result<()> {
    match result {
        Ok(offer) => {
            let payload = offer.payload();
            app.state::<Streams>().offer(offer);
            app.emit_to("toolbar", "pluck:toolbar", payload)
        }
        Err(message) => show_result(app, "pluck:selection-error", json!({"message": message})),
    }
}

pub fn choose(app: &AppHandle, id: &str, action: &str) -> Result<(), String> {
    dispatch2::run_on_main(|_| {
        let selected = app.state::<Streams>().choose(id, action)?;
        hide_panel(app);
        match selected {
            Choice::Run(execution) => {
                show_result(app, "pluck:selection", execution.payload()).map_err(|e| e.to_string())
            }
            Choice::Configure { action_id } => {
                settings(app).map_err(|e| e.to_string())?;
                app.emit_to(
                    "settings",
                    "pluck:provider-needed",
                    json!({"actionId":action_id}),
                )
                .map_err(|e| e.to_string())
            }
        }
    })
}

fn show_result(app: &AppHandle, name: &str, payload: serde_json::Value) -> tauri::Result<()> {
    let popup = find(app, "popup")?;
    position(app, &popup)?;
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
    let work = area.size.to_logical(scale);
    let previous = popup.outer_size()?.to_logical(popup.scale_factor()?);
    let size = fit_card(previous, work);
    if size != previous {
        popup.set_size(size)?;
    }
    let location = place(point, area.position.to_logical(scale), work, size);
    popup.set_position(location)
}

// The same card can reopen on a smaller display after it has been enlarged.
fn fit_card(previous: LogicalSize<f64>, work: LogicalSize<f64>) -> LogicalSize<f64> {
    LogicalSize::new(
        previous.width.min(work.width),
        previous.height.min(work.height),
    )
}

pub(crate) fn place(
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
    fn reopening_keeps_the_last_size_within_the_new_work_area() {
        let large = LogicalSize::new(1640., 850.);
        assert_eq!(fit_card(large, (1920., 1080.).into()), large);
        assert_eq!(fit_card(large, (1280., 900.).into()), (1280., 850.).into());
        assert_eq!(fit_card(large, (1024., 740.).into()), (1024., 740.).into());
    }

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
