use super::{ShortcutStateInfo, trigger};
use crate::config::ConfigError;
use std::sync::atomic::{AtomicU32, Ordering};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

pub fn default_shortcut() -> String {
    "Option+D".into()
}

fn parse(value: &str) -> Result<Shortcut, ConfigError> {
    let invalid = ConfigError::Invalid(
        "请使用 Control、Option 或 Command 搭配字母、数字、空格或 F1–F12，可加 Shift。",
    );
    let Some((mods, key)) = value.rsplit_once('+') else {
        return Err(invalid);
    };
    let mut remaining = mods.split('+').peekable();
    for name in ["Control", "Option", "Shift", "Command"] {
        remaining.next_if_eq(&name);
    }
    let valid_key = matches!(key.as_bytes(), [b'A'..=b'Z' | b'0'..=b'9'] | b"Space" | [b'F', b'1'..=b'9'] | [b'F', b'1', b'0'..=b'2']);
    if remaining.next().is_some() || mods == "Shift" || !valid_key {
        return Err(invalid);
    }
    let shortcut = value.parse::<Shortcut>().map_err(|_| invalid)?;
    // The clipboard fallback synthesizes Command+C.
    if shortcut.matches(Modifiers::SUPER, Code::KeyC) {
        return Err(ConfigError::Invalid("Command+C 用于复制，请换一个快捷键。"));
    }
    Ok(shortcut)
}

// Called during setup or under the settings transaction lock. Never hold a
// lock needed by the main-thread shortcut handler while registering a key.
pub fn apply(
    app: &AppHandle,
    previous: Option<&str>,
    value: &str,
    save: impl FnOnce() -> Result<(), ConfigError>,
) -> Result<(), ConfigError> {
    let state = app.state::<ShortcutStateInfo>();
    let next = parse(value)?;
    let old = previous
        .and_then(|key| parse(key).ok())
        .filter(|key| state.accepts(*key));
    switch(
        &state.active,
        old,
        next,
        |shortcut| {
            app.global_shortcut()
                .on_shortcut(shortcut, |app, key, event| {
                    if event.state() == ShortcutState::Released
                        && app.state::<ShortcutStateInfo>().accepts(*key)
                    {
                        trigger(app);
                    }
                })
                .map_err(|_| {
                    ConfigError::Invalid("无法注册划词快捷键，请检查是否与系统或其他应用冲突。")
                })
        },
        |shortcut| {
            if let Err(error) = app.global_shortcut().unregister(shortcut) {
                eprintln!("Failed to unregister shortcut: {error}");
            }
        },
        save,
    )?;
    if old != Some(next)
        && let Some(tray) = app.tray_by_id("pluck")
        && let Err(error) = tray.set_tooltip(Some(format!("Pluck · {value} 显示划词浮条")))
    {
        eprintln!("Failed to update tray tooltip: {error}");
    }
    Ok(())
}

fn switch(
    active: &AtomicU32,
    old: Option<Shortcut>,
    next: Shortcut,
    register: impl FnOnce(Shortcut) -> Result<(), ConfigError>,
    unregister: impl FnOnce(Shortcut),
    save: impl FnOnce() -> Result<(), ConfigError>,
) -> Result<(), ConfigError> {
    if old == Some(next) {
        return save();
    }
    register(next)?;
    if let Err(error) = save() {
        unregister(next);
        return Err(error);
    }
    active.store(next.id(), Ordering::SeqCst);
    if let Some(old) = old {
        unregister(old);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_supported_combinations_can_be_registered() {
        assert!(
            parse(&default_shortcut())
                .unwrap()
                .matches(Modifiers::ALT, Code::KeyD)
        );
        for value in [
            "Control+Shift+4",
            "Option+Command+Space",
            "Command+F12",
            "Control+Option+Shift+Command+C",
        ] {
            assert!(parse(value).is_ok(), "{value}");
        }
        for value in [
            "D",
            "Shift+A",
            "Command+C",
            "Option+Option+D",
            "Control+F13",
            "Option+Enter",
            "Option+",
            "Command+AA",
            "+D",
        ] {
            assert!(parse(value).is_err(), "{value}");
        }
    }

    #[test]
    fn conflicts_and_failed_saves_keep_the_previous_key_active() {
        let old = parse("Option+D").unwrap();
        let new = parse("Control+G").unwrap();
        let active = AtomicU32::new(old.id());
        assert!(
            switch(
                &active,
                Some(old),
                new,
                |_| Err(ConfigError::Task),
                |_| unreachable!(),
                || unreachable!()
            )
            .is_err()
        );
        assert_eq!(active.load(Ordering::SeqCst), old.id());
        let mut released = None;
        assert!(
            switch(
                &active,
                Some(old),
                new,
                |_| Ok(()),
                |key| released = Some(key),
                || Err(ConfigError::Store)
            )
            .is_err()
        );
        assert_eq!(released, Some(new));
        assert_eq!(active.load(Ordering::SeqCst), old.id());
        switch(
            &active,
            Some(old),
            new,
            |_| Ok(()),
            |key| released = Some(key),
            || Ok(()),
        )
        .unwrap();
        assert_eq!(released, Some(old));
        assert_eq!(active.load(Ordering::SeqCst), new.id());
        switch(
            &active,
            Some(new),
            new,
            |_| unreachable!(),
            |_| unreachable!(),
            || Ok(()),
        )
        .unwrap();
    }
}
