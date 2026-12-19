use crate::{macos::panel, streams::Streams, windows};
use tauri::{Manager, WebviewWindow};

#[tauri::command]
pub fn toolbar_ready(window: WebviewWindow, ready: bool) -> Result<(), String> {
    super::require_window(&window, "toolbar")?;
    window.state::<windows::Popup>().toolbar_ready.report(ready);
    Ok(())
}

#[tauri::command]
pub async fn size_toolbar(
    window: WebviewWindow,
    selection_id: String,
    width: u32,
    height: u32,
    menu: Option<panel::MenuSize>,
    buttons: Vec<panel::ButtonBounds>,
    interaction: tauri::ipc::Channel<panel::Interaction>,
) -> Result<panel::Offsets, String> {
    super::require_window(&window, "toolbar")?;
    if menu.is_none() {
        panel::wait_for_native_drag(window.app_handle()).await;
    }
    dispatch2::run_on_main(|_| {
        if !window.state::<Streams>().pending(&selection_id) {
            return Err(crate::actions::STALE.to_owned());
        }
        let buttons = panel::Buttons::new(buttons, interaction);
        panel::show(
            window.app_handle(),
            &selection_id,
            width,
            height,
            menu,
            buttons,
        )
    })
}

#[tauri::command]
pub fn choose_action(
    window: WebviewWindow,
    selection_id: String,
    action_id: String,
) -> Result<(), String> {
    super::require_window(&window, "toolbar")?;
    windows::choose(window.app_handle(), &selection_id, &action_id)
}

#[tauri::command]
pub fn hide_toolbar(window: WebviewWindow, selection_id: String) -> Result<(), String> {
    super::require_window(&window, "toolbar")?;
    windows::dismiss_offer(window.app_handle(), &selection_id);
    Ok(())
}
