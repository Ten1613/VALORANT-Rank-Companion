use crate::models::AppSettings;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

/// Locate config.json in current directory, parent workspace, or executable directory.
pub fn locate_config_path() -> PathBuf {
    let candidates = [
        PathBuf::from("config.json"),
        PathBuf::from("../config.json"),
        PathBuf::from("../../config.json"),
    ];
    for candidate in &candidates {
        if candidate.exists() {
            return candidate.clone();
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let exe_cfg = dir.join("config.json");
            if exe_cfg.exists() {
                return exe_cfg;
            }
            if let Some(parent_cfg) = dir
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.parent())
                .map(|p| p.join("config.json"))
            {
                if parent_cfg.exists() {
                    return parent_cfg;
                }
            }
        }
    }
    let legacy_cfg = PathBuf::from("vry-desktop-config.json");
    if legacy_cfg.exists() {
        return legacy_cfg;
    }
    PathBuf::from("vrc-config.json")
}

/// Load settings while preserving compatibility with Python vRY config.json keys.
pub fn load_settings() -> AppSettings {
    let path = locate_config_path();
    let mut settings = AppSettings::default();
    let Ok(raw) = fs::read_to_string(&path) else {
        return settings;
    };
    let Ok(json) = serde_json::from_str::<Value>(&raw) else {
        return settings;
    };

    if let Some(weapon) = json.get("weapon").and_then(Value::as_str) {
        if !weapon.trim().is_empty() {
            settings.weapon = weapon.to_string();
        }
    }
    if let Some(cd) = json.get("cooldown").and_then(Value::as_u64) {
        settings.cooldown = cd.clamp(3, 60);
    }
    if let Some(flags) = json.get("flags").and_then(Value::as_object) {
        if let Some(short) = flags.get("short_ranks").and_then(Value::as_bool) {
            settings.short_ranks = short;
        }
        if let Some(hide) = flags.get("hide_names").and_then(Value::as_bool) {
            settings.hide_names = hide;
        }
    }
    if let Some(desktop) = json.get("desktop_hud").and_then(Value::as_object) {
        settings.detailed_rows = desktop
            .get("detailed_rows")
            .and_then(Value::as_bool)
            .unwrap_or_default();
        settings.overlay_font_adjust = desktop
            .get("overlay_font_adjust")
            .and_then(Value::as_i64)
            .unwrap_or_default()
            .clamp(-1, 3) as i32;
        if let Some(opacity) = desktop.get("ui_opacity").and_then(Value::as_f64) {
            settings.ui_opacity = (opacity as f32).clamp(0.45, 0.96);
        }
        if let Some(show_icons) = desktop.get("show_skin_icons").and_then(Value::as_bool) {
            settings.show_skin_icons = show_icons;
        }
        if let Some(aot) = desktop.get("always_on_top").and_then(Value::as_bool) {
            settings.always_on_top = aot;
        }
        if let Some(hotkey) = desktop.get("hotkey").and_then(Value::as_str) {
            if !hotkey.trim().is_empty() {
                settings.hotkey = hotkey.to_string();
            }
        }
    }

    settings
}

/// Persist updated settings without dropping existing config.json fields used by main.py.
pub fn save_settings(settings: &AppSettings) {
    let path = locate_config_path();
    let mut root = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();

    root.insert("weapon".to_string(), Value::String(settings.weapon.clone()));
    root.insert("cooldown".to_string(), Value::from(settings.cooldown));

    let mut flags = root
        .get("flags")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    flags.insert("short_ranks".to_string(), Value::Bool(settings.short_ranks));
    flags.insert("hide_names".to_string(), Value::Bool(settings.hide_names));
    root.insert("flags".to_string(), Value::Object(flags));

    let mut desktop = root
        .remove("desktop_hud")
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    desktop.insert("detailed_rows".into(), Value::Bool(settings.detailed_rows));
    desktop.insert(
        "overlay_font_adjust".into(),
        Value::from(settings.overlay_font_adjust),
    );
    desktop.insert("ui_opacity".to_string(), Value::from(settings.ui_opacity));
    desktop.insert(
        "show_skin_icons".into(),
        Value::Bool(settings.show_skin_icons),
    );
    desktop.insert(
        "always_on_top".to_string(),
        Value::Bool(settings.always_on_top),
    );
    desktop.insert("hotkey".to_string(), Value::String(settings.hotkey.clone()));
    root.insert("desktop_hud".to_string(), Value::Object(desktop));

    if let Ok(pretty) = serde_json::to_string_pretty(&Value::Object(root)) {
        let _ = fs::write(path, pretty);
    }
}
