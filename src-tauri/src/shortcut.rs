use crate::{config, macos::selection, streams::Streams, windows};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[derive(Default)]
pub struct ShortcutStateInfo {
    pub error: Option<String>,
    revision: AtomicU64,
    // Simulated Cmd+C and explicit result copies share the system pasteboard.
    pub clipboard: tokio::sync::Mutex<()>,
}

pub fn register(app: &AppHandle) {
    let shortcut = Shortcut::new(Some(Modifiers::ALT), Code::KeyD);
    let result = app
        .global_shortcut()
        .on_shortcut(shortcut, |app, _, event| {
            if event.state() == ShortcutState::Released {
                trigger(app);
            }
        });
    let error = result
        .err()
        .map(|_| "无法注册 Option+D，请检查快捷键冲突并重新启动 Pluck。".to_owned());
    let failed = error.is_some();
    app.manage(ShortcutStateInfo {
        error,
        ..Default::default()
    });
    if failed && let Err(error) = windows::settings(app) {
        eprintln!("Failed to open settings: {error}");
    }
}

fn trigger(app: &AppHandle) {
    let streams = app.state::<Streams>();
    if streams.tasks.is_closed() {
        return;
    }
    let source = selection::frontmost_pid();
    let revision = app
        .state::<ShortcutStateInfo>()
        .revision
        .fetch_add(1, Ordering::SeqCst)
        + 1;
    let app = app.clone();
    tauri::async_runtime::spawn(streams.tasks.track_future(async move {
        let state = app.state::<ShortcutStateInfo>();
        let result = match config::load(app.clone()).await {
            Ok(settings) if !settings.configured => {
                if let Err(error) = windows::settings(&app) {
                    eprintln!("Failed to open settings: {error}");
                }
                return;
            }
            Ok(_) => {
                let _guard = state.clipboard.lock().await;
                if state.revision.load(Ordering::SeqCst) != revision {
                    return;
                }
                match tokio::task::spawn_blocking(move || selection::read(source)).await {
                    Ok(Err(selection::SelectionError::FocusChanged)) => return,
                    Ok(read) => read.map_err(|e| e.to_string()),
                    Err(_) => Err("读取选区失败，请重试。".to_string()),
                }
            }
            Err(error) => Err(error.to_string()),
        };

        let mut ready = app.state::<windows::Popup>().ready.subscribe();
        if !matches!(
            tokio::time::timeout(Duration::from_secs(5), ready.wait_for(|value| *value)).await,
            Ok(Ok(_))
        ) {
            if let Err(error) = windows::settings(&app) {
                eprintln!("Failed to open settings: {error}");
            }
            return;
        }
        let handle = app.clone();
        if let Err(error) = app.run_on_main_thread(move || {
            let state = handle.state::<ShortcutStateInfo>();
            if state.revision.load(Ordering::SeqCst) != revision
                || handle.state::<Streams>().tasks.is_closed()
                || !*ready.borrow()
                || selection::frontmost_pid() != source
            {
                return;
            }
            if let Err(error) = windows::present(&handle, result) {
                eprintln!("Failed to present selection: {error}");
            }
        }) {
            eprintln!("Failed to schedule popup: {error}");
        }
    }));
}
