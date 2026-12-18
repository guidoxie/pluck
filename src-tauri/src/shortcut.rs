use crate::{actions::Offer, config, macos::selection, streams::Streams, windows};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

const RETRY: &str = "请回到原应用重新选中文字，按 Option+D 重试。";

#[derive(Default)]
pub struct ShortcutStateInfo {
    pub error: Option<String>,
    revision: AtomicU64,
    // Simulated Cmd+C and explicit result copies share the system pasteboard.
    pub clipboard: tokio::sync::Mutex<()>,
}

impl ShortcutStateInfo {
    pub fn advance(&self) {
        self.revision.fetch_add(1, Ordering::SeqCst);
    }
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
    let (source, revision) = dispatch2::run_on_main(|_| {
        let source = selection::frontmost_pid();
        windows::invalidate(app);
        app.state::<windows::Popup>().retry_failed(app);
        (
            source,
            app.state::<ShortcutStateInfo>()
                .revision
                .load(Ordering::SeqCst),
        )
    });
    let app = app.clone();
    tauri::async_runtime::spawn(streams.tasks.track_future(async move {
        let state = app.state::<ShortcutStateInfo>();
        let result = match config::load(app.clone()).await {
            Ok(saved) => {
                let _guard = state.clipboard.lock().await;
                if state.revision.load(Ordering::SeqCst) != revision {
                    return;
                }
                match tokio::task::spawn_blocking(move || {
                    let settings = saved.settings;
                    let selection = selection::read(source, &settings.blacklist)?;
                    Ok(Offer {
                        id: revision.to_string(),
                        selection,
                        settings,
                    })
                })
                .await
                {
                    Ok(Err(selection::SelectionError::FocusChanged)) => return,
                    Ok(read) => read.map_err(|e: selection::SelectionError| e.to_string()),
                    Err(_) => Err("读取选区失败，请重试。".to_string()),
                }
            }
            Err(error) => Err(error.to_string()),
        };

        let popup = app.state::<windows::Popup>();
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(popup.ready.wait(), popup.toolbar_ready.wait());
            result
        })
        .await
        .unwrap_or_else(|_| Err(format!("划词窗口初始化超时。{RETRY}")));
        let handle = app.clone();
        if let Err(error) = app.run_on_main_thread(move || {
            let state = handle.state::<ShortcutStateInfo>();
            if state.revision.load(Ordering::SeqCst) != revision
                || handle.state::<Streams>().tasks.is_closed()
                || selection::frontmost_pid() != source
            {
                return;
            }
            if let Err(error) = present(&handle, result) {
                eprintln!("Failed to present selection: {error}");
            }
        }) {
            eprintln!("Failed to schedule popup: {error}");
        }
    }));
}

fn present(app: &AppHandle, result: Result<Offer, String>) -> tauri::Result<()> {
    let popup = app.state::<windows::Popup>();
    let toolbar = popup.toolbar_ready.check_after_wait();
    if let Err(reason) = popup.ready.check_after_wait() {
        windows::settings(app)?;
        return app.emit_to(
            "settings",
            "pluck:window-error",
            serde_json::json!({"message": format!("结果卡片{reason}。{RETRY}")}),
        );
    }
    let ready = toolbar.map_err(|reason| format!("划词浮条{reason}。{RETRY}"));
    windows::present(app, ready.and(result))
}
