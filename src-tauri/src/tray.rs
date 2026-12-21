use crate::{commands::system, macos::accessibility};
use tauri::{
    AppHandle, Emitter,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
};

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let settings = MenuItem::with_id(app, "settings", "打开 Pluck 设置…", true, None::<&str>)?;
    let access = MenuItem::with_id(app, "access", "检查辅助功能权限…", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit-pluck", "退出 Pluck", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings, &access, &separator, &quit])?;
    TrayIconBuilder::with_id("pluck")
        .icon_templated(tauri::include_image!("icons/tray.png"))
        .tooltip("Pluck")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "settings" => {
                if let Err(error) = system::open_settings(app.clone()) {
                    eprintln!("Failed to open settings: {error}");
                }
            }
            "access" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let result = if accessibility::is_trusted() {
                        system::open_settings(app.clone()).and_then(|_| {
                            app.emit_to("settings", "pluck:show-general", ())
                                .map_err(|e| e.to_string())
                        })
                    } else {
                        system::open_accessibility(app).await
                    };
                    if let Err(error) = result {
                        eprintln!("Failed to check accessibility: {error}");
                    }
                });
            }
            "quit-pluck" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}
