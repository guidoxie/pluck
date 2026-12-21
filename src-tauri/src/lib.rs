mod actions;
mod agents;
mod ai;
mod commands;
mod config;
mod macos;
mod shortcut;
mod streams;
mod tools;
mod tray;
mod windows;

use commands::{ai as execution, system, toolbar};
use tauri::{Manager, webview::PageLoadEvent};

fn build_runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
}

pub fn run() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(tools::WORKER)) {
        tools::worker();
        return;
    }

    // Tauri keeps only the handle. Keep the runtime alive for the entire event loop.
    let runtime = build_runtime().expect("failed to build Pluck's async runtime");
    tauri::async_runtime::set(runtime.handle().clone());

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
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
            if matches!(webview.label(), "popup" | "toolbar")
                && matches!(payload.event(), PageLoadEvent::Started)
            {
                windows::loading(webview.app_handle(), webview.label());
            }
        })
        .on_window_event(windows::on_window_event)
        .invoke_handler(tauri::generate_handler![
            system::get_settings,
            system::detect_agents,
            system::resolve_blacklist_apps,
            system::list_agent_models,
            system::cancel_agent_models,
            system::save_settings,
            system::set_shortcut,
            system::get_status,
            system::login_item,
            system::open_settings,
            system::open_accessibility,
            system::popup_ready,
            system::resize_popup,
            system::set_popup_pinned,
            system::hide_popup,
            system::copy_result,
            toolbar::toolbar_ready,
            toolbar::size_toolbar,
            toolbar::choose_action,
            commands::context::disable_source_app,
            toolbar::hide_toolbar,
            execution::start_action,
            execution::follow_up,
            execution::retry_last,
            execution::cancel_action,
            execution::reserve_trial,
            execution::test_action,
            execution::cancel_test_action,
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
