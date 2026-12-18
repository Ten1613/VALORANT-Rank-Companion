use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, USER_AGENT};
use reqwest::{Client, Method, StatusCode};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RiotError {
    #[error("找不到 Riot lockfile（請確認 VALORANT 已開啟）")]
    LockfileMissing,
    #[error("lockfile 格式無效")]
    LockfileInvalid,
    #[error("找不到 ShooterGame.log")]
    LogMissing,
    #[error("無法從 ShooterGame.log 解析伺服器區域")]
    RegionNotFound,
    #[error("Riot 本地授權尚未就緒")]
    EntitlementsNotReady,
    #[error("網路請求錯誤: {0}")]
    Http(#[from] reqwest::Error),
    #[error("API 回應錯誤 ({0}): {1}")]
    Api(u16, String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockfileData {
    pub name: String,
    pub pid: String,
    pub port: String,
    pub password: String,
    pub protocol: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShooterLogInfo {
    pub pd_region: String,
    pub glz_sub: String,
    pub glz_region: String,
    pub client_version: String,
}

#[derive(Debug, Clone)]
pub struct AuthHeaders {
    pub puuid: String,
    pub access_token: String,
    pub entitlements_jwt: String,
    pub client_version: String,
}

#[derive(Clone)]
pub struct RiotClient {
    http: Client,
    pub lockfile: Option<LockfileData>,
    pub log_info: Option<ShooterLogInfo>,
    pub auth: Option<AuthHeaders>,
}

impl RiotClient {
    pub fn new() -> Self {
        let http = Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            http,
            lockfile: None,
            log_info: None,
            auth: None,
        }
    }

    pub fn pd_base_url(&self) -> Result<String, RiotError> {
        let info = self.log_info.as_ref().ok_or(RiotError::RegionNotFound)?;
        Ok(format!("https://pd.{}.a.pvp.net", info.pd_region))
    }

    pub fn glz_base_url(&self) -> Result<String, RiotError> {
        let info = self.log_info.as_ref().ok_or(RiotError::RegionNotFound)?;
        Ok(format!(
            "https://glz-{}.{}.a.pvp.net",
            info.glz_sub, info.glz_region
        ))
    }

    pub fn shared_base_url(&self) -> Result<String, RiotError> {
        let info = self.log_info.as_ref().ok_or(RiotError::RegionNotFound)?;
        Ok(format!("https://shared.{}.a.pvp.net", info.pd_region))
    }

    pub async fn ensure_ready(&mut self) -> Result<(), RiotError> {
        let lockfile = read_lockfile()?;
        let lock_changed = self.lockfile.as_ref() != Some(&lockfile);
        self.lockfile = Some(lockfile);

        let log_info = read_shooter_log()?;
        let new_version = log_info.client_version.clone();
        self.log_info = Some(log_info);

        if self.auth.is_none() || lock_changed {
            self.refresh_entitlements().await?;
        } else if !new_version.is_empty() {
            if let Some(auth) = self.auth.as_mut() {
                if auth.client_version != new_version {
                    auth.client_version = new_version;
                }
            }
        }
        Ok(())
    }

    pub async fn refresh_entitlements(&mut self) -> Result<(), RiotError> {
        let lockfile = self.lockfile.as_ref().ok_or(RiotError::LockfileMissing)?;
        let client_version = self
            .log_info
            .as_ref()
            .map(|l| l.client_version.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "release-10.00-shipping-1-0000000".to_string());

        let basic = BASE64.encode(format!("riot:{}", lockfile.password));
        let url = format!("https://127.0.0.1:{}/entitlements/v1/token", lockfile.port);
        let resp = self
            .http
            .get(&url)
            .header(AUTHORIZATION, format!("Basic {basic}"))
            .send()
            .await?;

        let val: Value = resp.json().await?;
        if let Some(msg) = val.get("message").and_then(Value::as_str) {
            if msg.contains("not ready") || msg.contains("Invalid URI") {
                return Err(RiotError::EntitlementsNotReady);
            }
        }

        let puuid = val
            .get("subject")
            .and_then(Value::as_str)
            .ok_or(RiotError::EntitlementsNotReady)?
            .to_string();
        let access_token = val
            .get("accessToken")
            .and_then(Value::as_str)
            .ok_or(RiotError::EntitlementsNotReady)?
            .to_string();
        let entitlements_jwt = val
            .get("token")
            .and_then(Value::as_str)
            .ok_or(RiotError::EntitlementsNotReady)?
            .to_string();

        self.auth = Some(AuthHeaders {
            puuid,
            access_token,
            entitlements_jwt,
            client_version,
        });
        Ok(())
    }

    pub async fn fetch_local_json(&self, endpoint: &str) -> Result<Value, RiotError> {
        let lockfile = self.lockfile.as_ref().ok_or(RiotError::LockfileMissing)?;
        let basic = BASE64.encode(format!("riot:{}", lockfile.password));
        let url = format!("https://127.0.0.1:{}{}", lockfile.port, endpoint);
        let resp = self
            .http
            .get(&url)
            .header(AUTHORIZATION, format!("Basic {basic}"))
            .send()
            .await?;
        let status = resp.status();
        let val: Value = resp.json().await?;
        if !status.is_success() || val.get("errorCode").and_then(Value::as_str) == Some("RPC_ERROR") {
            return Err(RiotError::Api(status.as_u16(), val.to_string()));
        }
        Ok(val)
    }

    pub async fn fetch_remote_json(
        &mut self,
        url: &str,
        method: Method,
        body: Option<Value>,
    ) -> Result<(StatusCode, Value), RiotError> {
        for attempt in 0..3 {
            let headers = self.build_riot_headers()?;
            let mut req = self.http.request(method.clone(), url).headers(headers);
            if let Some(ref b) = body {
                req = req.json(b);
            }
            let resp = req.send().await?;
            let status = resp.status();
            let retry_after_secs = resp
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .map(|s| s.clamp(2, 30));
            let text = resp.text().await.unwrap_or_default();
            let parsed = serde_json::from_str::<Value>(&text).unwrap_or(Value::Null);

            if parsed.get("errorCode").and_then(Value::as_str) == Some("BAD_CLAIMS")
                || status == StatusCode::UNAUTHORIZED
            {
                let _ = self.refresh_entitlements().await;
                continue;
            }

            if status == StatusCode::TOO_MANY_REQUESTS && attempt < 2 {
                let wait = retry_after_secs.unwrap_or(4 + attempt * 4);
                tokio::time::sleep(Duration::from_secs(wait)).await;
                continue;
            }

            return Ok((status, parsed));
        }
        Err(RiotError::Api(429, "Rate limited after retries".to_string()))
    }

    pub fn build_riot_headers(&self) -> Result<HeaderMap, RiotError> {
        let auth = self.auth.as_ref().ok_or(RiotError::EntitlementsNotReady)?;
        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {}", auth.access_token))
                .map_err(|_| RiotError::EntitlementsNotReady)?,
        );
        headers.insert(
            "X-Riot-Entitlements-JWT",
            HeaderValue::from_str(&auth.entitlements_jwt)
                .map_err(|_| RiotError::EntitlementsNotReady)?,
        );
        headers.insert(
            "X-Riot-ClientPlatform",
            HeaderValue::from_static(
                "ew0KCSJwbGF0Zm9ybVR5cGUiOiAiUEMiLA0KCSJwbGF0Zm9ybU9TIjogIldpbmRvd3MiLA0KCSJwbGF0Zm9ybU9TVmVyc2lvbiI6ICIxMC4wLjE5MDQyLjEuMjU2LjY0Yml0IiwNCgkicGxhdGZvcm1DaGlwc2V0IjogIlVua25vd24iDQp9",
            ),
        );
        headers.insert(
            "X-Riot-ClientVersion",
            HeaderValue::from_str(&auth.client_version)
                .map_err(|_| RiotError::EntitlementsNotReady)?,
        );
        headers.insert(
            USER_AGENT,
            HeaderValue::from_static("ShooterGame/13 Windows/10.0.19043.1.256.64bit"),
        );
        Ok(headers)
    }
}

pub fn lockfile_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|base| base.join("Riot Games").join("Riot Client").join("Config").join("lockfile"))
}

pub fn shooter_log_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|base| base.join("VALORANT").join("Saved").join("Logs").join("ShooterGame.log"))
}

pub fn read_lockfile() -> Result<LockfileData, RiotError> {
    let path = lockfile_path().ok_or(RiotError::LockfileMissing)?;
    let raw = fs::read_to_string(path).map_err(|_| RiotError::LockfileMissing)?;
    parse_lockfile_str(&raw)
}

pub fn parse_lockfile_str(raw: &str) -> Result<LockfileData, RiotError> {
    let parts: Vec<&str> = raw.trim().split(':').collect();
    if parts.len() < 5 {
        return Err(RiotError::LockfileInvalid);
    }
    Ok(LockfileData {
        name: parts[0].to_string(),
        pid: parts[1].to_string(),
        port: parts[2].to_string(),
        password: parts[3].to_string(),
        protocol: parts[4].to_string(),
    })
}

pub fn read_shooter_log() -> Result<ShooterLogInfo, RiotError> {
    use std::io::Read;
    let path = shooter_log_path().ok_or(RiotError::LogMissing)?;
    let file = fs::File::open(&path).map_err(|_| RiotError::LogMissing)?;
    let mut head = Vec::with_capacity(128 * 1024);
    let _ = file.take(128 * 1024).read_to_end(&mut head);
    let head_str = String::from_utf8_lossy(&head);
    if let Ok(info) = parse_shooter_log(&head_str) {
        return Ok(info);
    }
    let raw = fs::read_to_string(path).map_err(|_| RiotError::LogMissing)?;
    parse_shooter_log(&raw)
}

pub fn parse_shooter_log(content: &str) -> Result<ShooterLogInfo, RiotError> {
    let mut pd_region: Option<String> = None;
    let mut glz_pair: Option<(String, String)> = None;
    let mut client_version = String::new();

    for line in content.lines() {
        if pd_region.is_none() {
            if let Some(idx) = line.find(".a.pvp.net/account-xp/v1/") {
                let prefix = &line[..idx];
                if let Some(region) = prefix.rsplit('.').next() {
                    if !region.is_empty() {
                        pd_region = Some(region.to_string());
                    }
                }
            }
        }
        if glz_pair.is_none() {
            if let Some(idx) = line.find("https://glz-") {
                let rest = &line[idx + "https://glz-".len()..];
                let mut parts = rest.split('.');
                if let (Some(sub), Some(region)) = (parts.next(), parts.next()) {
                    if !sub.is_empty() && !region.is_empty() {
                        glz_pair = Some((sub.to_string(), region.to_string()));
                    }
                }
            }
        }
        if client_version.is_empty() {
            if let Some(idx) = line.find("CI server version:") {
                client_version = line[idx + "CI server version:".len()..].trim().to_string();
            }
        }
        if pd_region.is_some() && glz_pair.is_some() && !client_version.is_empty() {
            break;
        }
    }

    let pd = pd_region.ok_or(RiotError::RegionNotFound)?;
    let (glz_sub, glz_region) = glz_pair.ok_or(RiotError::RegionNotFound)?;
    if pd == "pbe" {
        return Ok(ShooterLogInfo {
            pd_region: "na".to_string(),
            glz_sub: "na-1".to_string(),
            glz_region: "na".to_string(),
            client_version,
        });
    }

    Ok(ShooterLogInfo {
        pd_region: pd,
        glz_sub,
        glz_region,
        client_version,
    })
}
