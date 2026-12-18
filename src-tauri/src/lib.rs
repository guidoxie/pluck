mod ai;
mod commands;
mod config;
mod macos;
mod shortcut;
mod streams;
mod tray;
mod windows;

use commands::{ai as translation, system};
use tauri::{Manager, webview::PageLoadEvent};

fn build_runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
}

pub fn run() {
    // Tauri keeps only the handle. Keep the runtime alive for the entire event loop.
    let runtime = build_runtime().expect("failed to build Pluck's async runtime");
    tauri::async_runtime::set(runtime.handle().clone());

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(config::ConfigLock::default())
        .manage(streams::Streams::default())
        .manage(windows::Popup::default())
        .setup(|app| {
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            windows::prepare_popup(app.handle())?;
            tray::install(app.handle())?;
            shortcut::register(app.handle());
            macos::accessibility::request_access();
            Ok(())
        })
        .on_page_load(|webview, payload| {
            if webview.label() == "popup" && matches!(payload.event(), PageLoadEvent::Started) {
                windows::loading(webview.app_handle());
            }
        })
        .on_window_event(windows::on_window_event)
        .invoke_handler(tauri::generate_handler![
            system::get_settings,
            system::save_settings,
            system::get_status,
            system::open_settings,
            system::open_accessibility,
            system::popup_ready,
            system::set_popup_pinned,
            system::hide_popup,
            system::copy_result,
            translation::start_ai_stream,
            translation::cancel_ai_stream,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Pluck")
        .run(streams::on_exit);
}

#[cfg(test)]
mod tests {
    #[test]
    fn runtime_uses_two_async_workers() {
        let runtime = super::build_runtime().unwrap();
        assert_eq!(runtime.metrics().num_workers(), 2);
    }
}
