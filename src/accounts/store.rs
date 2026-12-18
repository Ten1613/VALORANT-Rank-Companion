use crate::accounts::dpapi::{protect_bytes, unprotect_bytes};
use crate::models::{LoggedInProfile, RankInfo};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoginMode {
    SessionFirst,
    AutofillOnly,
}

impl Default for LoginMode {
    fn default() -> Self {
        Self::SessionFirst
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountTheme {
    Emerald,
    Violet,
    Amber,
    Crimson,
    Slate,
}

impl Default for AccountTheme {
    fn default() -> Self {
        Self::Crimson
    }
}

impl AccountTheme {
    pub fn label(self) -> &'static str {
        match self {
            Self::Emerald => "翡翠綠",
            Self::Violet => "紫羅蘭",
            Self::Amber => "琥珀金",
            Self::Crimson => "熾熱紅",
            Self::Slate => "鈦金灰",
        }
    }

    pub fn all() -> [Self; 5] {
        [
            Self::Emerald,
            Self::Violet,
            Self::Amber,
            Self::Crimson,
            Self::Slate,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountRecord {
    pub id: String,
    #[serde(default)]
    pub puuid: Option<String>,
    pub alias: String,
    pub riot_id: String,
    pub username: String,
    pub password_dpapi_b64: String,
    pub region: String,
    pub group: String,
    pub rank_label: String,
    pub rank_color: String,
    pub player_card_url: Option<String>,
    #[serde(default)]
    pub theme: AccountTheme,
    #[serde(default)]
    pub login_mode: LoginMode,
    pub session_saved_at: Option<i64>,
    #[serde(default)]
    pub last_used_at: Option<i64>,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoLoginSettings {
    pub kill_before_switch: bool,
    pub launch_valorant: bool,
    pub auto_login_on_launch: bool,
    pub fallback_autofill: bool,
    pub riot_client_path: String,
}

impl Default for AutoLoginSettings {
    fn default() -> Self {
        Self {
            kill_before_switch: true,
            launch_valorant: true,
            auto_login_on_launch: false,
            fallback_autofill: true,
            riot_client_path: detect_riot_client_path(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AccountVault {
    #[serde(default)]
    pub accounts: Vec<AccountRecord>,
    #[serde(default)]
    pub settings: AutoLoginSettings,
}

pub fn vault_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let legacy = PathBuf::from(&local).join("vry-desktop");
        if legacy.exists() {
            return legacy;
        }
        return PathBuf::from(local).join("vrc");
    }
    PathBuf::from("vrc-data")
}

pub fn vault_file_path() -> PathBuf {
    vault_dir().join("accounts.json")
}

pub fn session_snapshot_path(account_id: &str) -> PathBuf {
    let safe_id: String = account_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let name = if safe_id.is_empty() {
        "default".to_string()
    } else {
        safe_id
    };
    vault_dir().join("sessions").join(format!("{name}.dpapi"))
}

pub fn riot_private_settings_path() -> Option<PathBuf> {
    let local = std::env::var("LOCALAPPDATA").ok()?;
    Some(
        PathBuf::from(local)
            .join("Riot Games")
            .join("Riot Client")
            .join("Data")
            .join("RiotGamesPrivateSettings.yaml"),
    )
}

pub fn detect_riot_client_path() -> String {
    if let Ok(program_data) = std::env::var("PROGRAMDATA") {
        let installs_path = PathBuf::from(program_data)
            .join("Riot Games")
            .join("RiotClientInstalls.json");
        if let Ok(raw) = fs::read_to_string(installs_path) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                for key in ["rc_live", "rc_default", "rc_beta"] {
                    if let Some(p) = val.get(key).and_then(Value::as_str) {
                        if Path::new(p).exists() {
                            return p.to_string();
                        }
                    }
                }
                if let Some(obj) = val.get("associated_client").and_then(Value::as_object) {
                    for (_, v) in obj {
                        if let Some(p) = v.as_str() {
                            if Path::new(p).exists() {
                                return p.to_string();
                            }
                        }
                    }
                }
            }
        }
    }

    let fallback = r"C:\Riot Games\Riot Client\RiotClientServices.exe";
    fallback.to_string()
}

pub fn load_vault() -> AccountVault {
    let path = vault_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return AccountVault::default();
    };
    let mut vault = serde_json::from_str::<AccountVault>(&raw).unwrap_or_default();
    if vault.settings.riot_client_path.trim().is_empty() {
        vault.settings.riot_client_path = detect_riot_client_path();
    }
    for acc in &mut vault.accounts {
        if acc.group == "本尊" {
            acc.group = "本帳".to_string();
        }
    }
    vault
}

pub fn save_vault(vault: &AccountVault) -> Result<(), String> {
    let dir = vault_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("建立儲存目錄失敗: {e}"))?;
    let json = serde_json::to_string_pretty(vault).map_err(|e| format!("序列化帳號庫失敗: {e}"))?;
    fs::write(vault_file_path(), json).map_err(|e| format!("寫入帳號庫失敗: {e}"))
}

pub fn has_session_snapshot(account_id: &str) -> bool {
    session_snapshot_path(account_id).exists()
}

pub fn capture_current_session(account_id: &str) -> Result<i64, String> {
    let src = riot_private_settings_path()
        .ok_or_else(|| "找不到 LOCALAPPDATA 環境變數".to_string())?;
    if !src.exists() {
        return Err("找不到本機 RiotGamesPrivateSettings.yaml，請先登入一次 Riot Client".into());
    }
    let raw = fs::read(&src).map_err(|e| format!("讀取 Riot Session 失敗: {e}"))?;
    if raw.is_empty() {
        return Err("Riot Session 設定檔為空，無法擷取".into());
    }
    let encrypted = protect_bytes(&raw)?;
    let dst = session_snapshot_path(account_id);
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("建立 sessions 目錄失敗: {e}"))?;
    }
    fs::write(&dst, encrypted).map_err(|e| format!("儲存加密 Session 失敗: {e}"))?;
    Ok(Utc::now().timestamp())
}

pub fn restore_session_snapshot(account_id: &str) -> Result<bool, String> {
    let snap = session_snapshot_path(account_id);
    if !snap.exists() {
        return Ok(false);
    }
    let encrypted = fs::read(&snap).map_err(|e| format!("讀取 Session 快照失敗: {e}"))?;
    let plain = unprotect_bytes(&encrypted)?;
    let dst = riot_private_settings_path()
        .ok_or_else(|| "找不到 LOCALAPPDATA 環境變數".to_string())?;
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("建立 Riot Client 設定目錄失敗: {e}"))?;
    }
    fs::write(&dst, plain).map_err(|e| format!("還原 Riot Session 失敗: {e}"))?;
    Ok(true)
}

pub fn clear_riot_private_settings() {
    if let Some(path) = riot_private_settings_path() {
        if path.exists() {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn delete_session_snapshot(account_id: &str) -> std::io::Result<()> {
    match fs::remove_file(session_snapshot_path(account_id)) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

pub fn format_rank_label(rank: &RankInfo) -> String {
    if rank.tier >= 3 {
        format!("{} · {} RR", rank.name, rank.rr)
    } else {
        rank.name.clone()
    }
}

fn apply_profile_to_record(acc: &mut AccountRecord, profile: &LoggedInProfile) -> bool {
    let mut changed = false;
    let target_name = profile.riot_id.trim();
    if !profile.puuid.is_empty()
        && acc
            .puuid
            .as_deref()
            .map(|p| !p.eq_ignore_ascii_case(&profile.puuid))
            .unwrap_or(true)
    {
        acc.puuid = Some(profile.puuid.clone());
        changed = true;
    }
    if !target_name.is_empty() && acc.riot_id != target_name {
        acc.riot_id = target_name.to_string();
        changed = true;
    }
    let rank_label = format_rank_label(&profile.rank);
    if acc.rank_label != rank_label {
        acc.rank_label = rank_label;
        changed = true;
    }
    if acc.rank_color != profile.rank.color {
        acc.rank_color = profile.rank.color.clone();
        changed = true;
    }
    if let Some(ref card_url) = profile.player_card_url {
        if acc.player_card_url.as_deref() != Some(card_url.as_str()) {
            acc.player_card_url = Some(card_url.clone());
            changed = true;
        }
    }
    changed
}

pub fn sync_active_player_metadata(
    vault: &mut AccountVault,
    profile: &LoggedInProfile,
    last_launched_account_id: Option<&str>,
) -> bool {
    let target = profile.riot_id.trim();
    if target.is_empty() || target.eq_ignore_ascii_case("Player") {
        return false;
    }

    let matched_idx = vault
        .accounts
        .iter()
        .position(|acc| {
            !profile.puuid.is_empty()
                && acc
                    .puuid
                    .as_deref()
                    .map(|p| p.eq_ignore_ascii_case(&profile.puuid))
                    == Some(true)
        })
        .or_else(|| {
            vault
                .accounts
                .iter()
                .position(|acc| !acc.riot_id.is_empty() && acc.riot_id.eq_ignore_ascii_case(target))
        })
        .or_else(|| {
            last_launched_account_id
                .and_then(|id| vault.accounts.iter().position(|acc| acc.id == id))
        })
        .or_else(|| {
            if vault.accounts.len() == 1
                && vault.accounts[0].puuid.is_none()
                && vault.accounts[0].riot_id.is_empty()
            {
                Some(0)
            } else {
                None
            }
        });

    let Some(idx) = matched_idx else {
        return false;
    };

    apply_profile_to_record(&mut vault.accounts[idx], profile)
}

pub fn bind_profile_to_account(
    vault: &mut AccountVault,
    account_id: &str,
    profile: &LoggedInProfile,
) -> bool {
    let mut changed = false;
    if !profile.puuid.is_empty() {
        for acc in &mut vault.accounts {
            if acc.id != account_id
                && acc
                    .puuid
                    .as_deref()
                    .map(|p| p.eq_ignore_ascii_case(&profile.puuid))
                    == Some(true)
            {
                acc.puuid = None;
                changed = true;
            }
        }
    }
    if let Some(acc) = vault.accounts.iter_mut().find(|a| a.id == account_id) {
        if apply_profile_to_record(acc, profile) {
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
pub fn demo_preview_accounts() -> Vec<AccountRecord> {
    vec![
        AccountRecord {
            id: "demo-acc-1".into(),
            puuid: None,
            alias: "主帳號".into(),
            riot_id: "Kaze#TW01".into(),
            username: "kaze_main_tw".into(),
            password_dpapi_b64: String::new(),
            region: "AP".into(),
            group: "本帳".into(),
            rank_label: "Ascendant 2 · 78 RR".into(),
            rank_color: "#2DD48F".into(),
            player_card_url: None,
            theme: AccountTheme::Emerald,
            login_mode: LoginMode::SessionFirst,
            session_saved_at: Some(Utc::now().timestamp() - 1200),
            last_used_at: Some(Utc::now().timestamp() - 1200),
            is_default: false,
        },
        AccountRecord {
            id: "demo-acc-2".into(),
            puuid: None,
            alias: "副帳號 1".into(),
            riot_id: "NightOwl#AP9".into(),
            username: "nightowl_duo99".into(),
            password_dpapi_b64: String::new(),
            region: "AP".into(),
            group: "小號".into(),
            rank_label: "鑽石 1 · 38 RR".into(),
            rank_color: "#B57BFF".into(),
            player_card_url: None,
            theme: AccountTheme::Violet,
            login_mode: LoginMode::SessionFirst,
            session_saved_at: Some(Utc::now().timestamp() - 86400),
            last_used_at: Some(Utc::now().timestamp() - 86400),
            is_default: true,
        },
        AccountRecord {
            id: "demo-acc-3".into(),
            puuid: None,
            alias: "副帳號 2".into(),
            riot_id: "SeoulDiff#KR1".into(),
            username: "kr_ranked_seoul".into(),
            password_dpapi_b64: String::new(),
            region: "KR".into(),
            group: "小號".into(),
            rank_label: "黃金 3 · 82 RR".into(),
            rank_color: "#E8BA46".into(),
            player_card_url: None,
            theme: AccountTheme::Amber,
            login_mode: LoginMode::AutofillOnly,
            session_saved_at: None,
            last_used_at: None,
            is_default: false,
        },
        AccountRecord {
            id: "demo-acc-4".into(),
            puuid: None,
            alias: "備用帳號".into(),
            riot_id: "AimLabOnly#001".into(),
            username: "aim_practice_na".into(),
            password_dpapi_b64: String::new(),
            region: "NA".into(),
            group: "小號".into(),
            rank_label: "未定級".into(),
            rank_color: "#7B8A9E".into(),
            player_card_url: None,
            theme: AccountTheme::Slate,
            login_mode: LoginMode::SessionFirst,
            session_saved_at: Some(Utc::now().timestamp() - 18 * 86400),
            last_used_at: Some(Utc::now().timestamp() - 18 * 86400),
            is_default: false,
        },
    ]
}
