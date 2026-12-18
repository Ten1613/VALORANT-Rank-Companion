use reqwest::header::USER_AGENT;
use reqwest::Client;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

/// Target GitHub repository (`owner/repo`) for automatic release checks.
pub const GITHUB_REPO: &str = "Ten1613/VALORANT-Rank-Companion";

#[derive(Debug, Clone)]
pub struct UpdateReleaseInfo {
    pub version: String,
    pub notes: String,
    pub html_url: String,
    pub download_url: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Remove leftover `.old` executable from a previous self-update.
pub fn cleanup_old_binary() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let old_path = PathBuf::from(format!("{}.old", exe.display()));
    if old_path.exists() {
        let _ = fs::remove_file(old_path);
    }
}

/// Ensure a `VRC.lnk` shortcut exists on the user's Windows Desktop.
#[cfg(windows)]
pub fn ensure_desktop_shortcut() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe_str = exe.to_string_lossy();
    let work_dir = exe
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();

    let escaped_exe = exe_str.replace('\'', "''");
    let escaped_dir = work_dir.replace('\'', "''");
    let script = format!(
        "$desk = [Environment]::GetFolderPath('Desktop'); \
         $lnkPath = Join-Path $desk 'VRC.lnk'; \
         if (-not (Test-Path $lnkPath)) {{ \
             $ws = New-Object -ComObject WScript.Shell; \
             $sc = $ws.CreateShortcut($lnkPath); \
             $sc.TargetPath = '{escaped_exe}'; \
             $sc.WorkingDirectory = '{escaped_dir}'; \
             $sc.IconLocation = '{escaped_exe},0'; \
             $sc.Description = 'VALORANT-Rank-Companion'; \
             $sc.Save(); \
         }}"
    );

    let _ = std::process::Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

#[cfg(not(windows))]
pub fn ensure_desktop_shortcut() {}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next()?.trim();
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(latest_tag: &str, current: &str) -> bool {
    match (parse_semver(latest_tag), parse_semver(current)) {
        (Some(latest), Some(cur)) => latest > cur,
        _ => false,
    }
}

pub async fn check_for_update() -> Option<UpdateReleaseInfo> {
    let client = Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .ok()?;
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let resp = client
        .get(&url)
        .header(USER_AGENT, format!("VRC/{}", current_version()))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let tag_name = val.get("tag_name").and_then(Value::as_str)?.trim().to_string();
    if !is_newer_version(&tag_name, current_version()) {
        return None;
    }

    let notes = val
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let html_url = val
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let download_url = val
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|assets| {
            assets
                .iter()
                .find(|a| {
                    a.get("name")
                        .and_then(Value::as_str)
                        .is_some_and(|n| n.eq_ignore_ascii_case("vrc.exe"))
                })
                .or_else(|| {
                    assets.iter().find(|a| {
                        a.get("name")
                            .and_then(Value::as_str)
                            .is_some_and(|n| n.to_ascii_lowercase().ends_with(".exe"))
                    })
                })
                .and_then(|a| a.get("browser_download_url"))
                .and_then(Value::as_str)
                .map(ToString::to_string)
        });

    Some(UpdateReleaseInfo {
        version: tag_name,
        notes,
        html_url,
        download_url,
    })
}

/// Download the new executable and swap it into place of the running binary.
pub async fn download_and_replace_exe(download_url: &str) -> Result<PathBuf, String> {
    let exe_path = std::env::current_exe().map_err(|e| format!("無法取得執行檔路徑: {e}"))?;
    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("建立下載連線失敗: {e}"))?;

    let resp = client
        .get(download_url)
        .header(USER_AGENT, format!("VRC/{}", current_version()))
        .send()
        .await
        .map_err(|e| format!("下載更新失敗: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("下載伺服器回應錯誤 ({})", resp.status().as_u16()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("讀取更新檔失敗: {e}"))?;
    if bytes.len() < 1024 || &bytes[..2] != b"MZ" {
        return Err("下載的檔案不是有效的 Windows 執行檔".to_string());
    }

    let new_path = PathBuf::from(format!("{}.new", exe_path.display()));
    let old_path = PathBuf::from(format!("{}.old", exe_path.display()));

    fs::write(&new_path, &bytes).map_err(|e| format!("寫入暫存更新檔失敗: {e}"))?;
    if old_path.exists() {
        let _ = fs::remove_file(&old_path);
    }
    if let Err(e) = fs::rename(&exe_path, &old_path) {
        let _ = fs::remove_file(&new_path);
        return Err(format!("無法替換執行中的程式: {e}"));
    }
    if let Err(e) = fs::rename(&new_path, &exe_path) {
        let _ = fs::rename(&old_path, &exe_path);
        let _ = fs::remove_file(&new_path);
        return Err(format!("套用新版執行檔失敗: {e}"));
    }

    Ok(exe_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_tags_accurately() {
        assert_eq!(parse_semver("v3.0.1"), Some((3, 0, 1)));
        assert_eq!(parse_semver("3.10.2-beta"), Some((3, 10, 2)));
        assert!(is_newer_version("v3.0.1", "3.0.0"));
        assert!(is_newer_version("v3.1.0", "3.0.9"));
        assert!(!is_newer_version("v3.0.0", "3.0.0"));
        assert!(!is_newer_version("v2.9.9", "3.0.0"));
    }
}
