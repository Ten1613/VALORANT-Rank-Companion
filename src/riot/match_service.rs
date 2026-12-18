use crate::models::{
    ConnectionDiagnostics, GamePhase, LoggedInProfile, MatchSnapshot, PlayerLoadoutDetail,
    PlayerRow, PlayerStatsDto, RankInfo, SprayItem, WeaponLoadoutItem, WeaponSkinSummary,
};
use crate::riot::catalog::ValorantCatalog;
use crate::riot::client::{lockfile_path, read_lockfile, shooter_log_path, RiotClient, RiotError};
use crate::riot::constants::{
    format_server_name, gamemode_name, is_before_ascendant_season, rank_meta, PARTY_COLORS,
    SOCKET_SKIN, SOCKET_SKIN_BUDDY, SOCKET_SKIN_CHROMA, SPRAY_TYPE_ID,
};
use crate::riot::presence::{
    compute_party_groups, decode_private_presence, extract_presence_fields, find_self_presence,
};
use chrono::Utc;
use reqwest::Method;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

pub struct MatchService {
    pub client: RiotClient,
    pub match_details_cache: HashMap<String, Value>,
    pub mmr_cache: HashMap<String, Value>,
    pub names_cache: HashMap<String, String>,
    pub player_stats_cache: HashMap<String, PlayerStatsDto>,
    pub cached_seasons: Vec<Value>,
    pub active_season_id: Option<String>,
    last_match_id: Option<String>,
    cached_snapshot: Option<MatchSnapshot>,
    last_phase: GamePhase,
    last_menus_fingerprint: Option<String>,
    pregame_all_locked: bool,
    cached_catalog_ready: bool,
    last_self_puuid: Option<String>,
    cached_self_profile: Option<LoggedInProfile>,
}

struct RawPlayer {
    puuid: String,
    team_id: String,
    agent_id: String,
    account_level: u32,
    player_card_id: String,
    player_title_id: String,
    is_incognito: bool,
}

impl MatchService {
    pub fn new() -> Self {
        Self {
            client: RiotClient::new(),
            match_details_cache: HashMap::new(),
            mmr_cache: HashMap::new(),
            names_cache: HashMap::new(),
            player_stats_cache: HashMap::new(),
            cached_seasons: Vec::new(),
            active_season_id: None,
            last_match_id: None,
            cached_snapshot: None,
            last_phase: GamePhase::Disconnected,
            last_menus_fingerprint: None,
            pregame_all_locked: false,
            cached_catalog_ready: false,
            last_self_puuid: None,
            cached_self_profile: None,
        }
    }

    fn clear_match_caches(&mut self) {
        self.mmr_cache.clear();
        self.names_cache.clear();
        self.player_stats_cache.clear();
        self.match_details_cache.clear();
        self.last_match_id = None;
        self.cached_snapshot = None;
        self.last_menus_fingerprint = None;
        self.pregame_all_locked = false;
    }

    pub fn diagnostics(&self, last_error: Option<String>) -> ConnectionDiagnostics {
        ConnectionDiagnostics {
            lockfile_found: lockfile_path().map(|p| p.exists()).unwrap_or(false),
            log_found: shooter_log_path().map(|p| p.exists()).unwrap_or(false),
            entitlements_ready: self.client.auth.is_some(),
            region: self.client.log_info.as_ref().map(|i| i.pd_region.clone()),
            client_version: self
                .client
                .log_info
                .as_ref()
                .map(|i| i.client_version.clone())
                .filter(|s| !s.is_empty()),
            last_error,
        }
    }

    pub async fn fetch_live_snapshot(
        &mut self,
        catalog: &ValorantCatalog,
        tracked_weapon: &str,
        hide_names: bool,
        force_refresh: bool,
    ) -> MatchSnapshot {
        if force_refresh {
            self.clear_match_caches();
        }

        if let Err(err) = self.client.ensure_ready().await {
            self.last_phase = GamePhase::Disconnected;
            self.cached_snapshot = None;
            let local_profile = if matches!(err, RiotError::LogMissing | RiotError::RegionNotFound) {
                self.try_local_chat_profile(catalog).await
            } else {
                None
            };
            if local_profile.is_none() {
                self.cached_self_profile = None;
                self.last_self_puuid = None;
            }
            let mut snap = self.disconnected_snapshot(tracked_weapon, Some(err.to_string()));
            snap.logged_in_profile = local_profile;
            return snap;
        }

        let self_puuid = self
            .client
            .auth
            .as_ref()
            .map(|a| a.puuid.clone())
            .unwrap_or_default();

        if !self_puuid.is_empty()
            && self.last_self_puuid.as_deref() != Some(self_puuid.as_str())
        {
            self.clear_match_caches();
            self.active_season_id = None;
            self.cached_seasons.clear();
            self.cached_self_profile = None;
            self.last_self_puuid = Some(self_puuid.clone());
        }

        let presences_val = match self.client.fetch_local_json("/chat/v4/presences").await {
            Ok(v) => v,
            Err(err) => {
                if matches!(err, RiotError::Api(401, _) | RiotError::LockfileMissing) {
                    self.client.auth = None;
                }
                self.last_phase = GamePhase::Disconnected;
                self.cached_snapshot = None;
                let mut snap = self.disconnected_snapshot(tracked_weapon, Some(err.to_string()));
                snap.logged_in_profile = self.cached_self_profile.clone();
                return snap;
            }
        };

        let presences = presences_val
            .get("presences")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let Some(self_presence) = find_self_presence(&presences, &self_puuid) else {
            self.last_phase = GamePhase::Disconnected;
            self.cached_snapshot = None;
            let profile = if self_puuid.is_empty() {
                None
            } else {
                self.fetch_self_profile_cached(catalog, &self_puuid).await
            };
            let mut snap = self.disconnected_snapshot(
                tracked_weapon,
                Some("等待 VALORANT 進入大廳狀態...".to_string()),
            );
            snap.logged_in_profile = profile;
            return snap;
        };

        let phase = match self_presence.session_state.as_deref() {
            Some("PREGAME") => GamePhase::Pregame,
            Some("INGAME") => GamePhase::Ingame,
            _ => GamePhase::Menus,
        };

        if self.cached_seasons.is_empty() || self.active_season_id.is_none() {
            let _ = self.load_seasons().await;
        }
        let season_id = self.active_season_id.clone().unwrap_or_default();

        let result = match phase {
            GamePhase::Ingame => {
                self.build_ingame_snapshot(
                    catalog,
                    &presences,
                    &self_puuid,
                    &self_presence,
                    &season_id,
                    tracked_weapon,
                    hide_names,
                    force_refresh,
                )
                .await
            }
            GamePhase::Pregame => {
                self.build_pregame_snapshot(
                    catalog,
                    &presences,
                    &self_puuid,
                    &self_presence,
                    &season_id,
                    tracked_weapon,
                    hide_names,
                    force_refresh,
                )
                .await
            }
            GamePhase::Menus | GamePhase::Disconnected => {
                self.build_menus_snapshot(
                    catalog,
                    &presences,
                    &self_puuid,
                    &self_presence,
                    &season_id,
                    tracked_weapon,
                    force_refresh,
                )
                .await
            }
        };

        match result {
            Ok(snap) => {
                self.last_phase = snap.phase;
                self.cached_catalog_ready = !catalog.agents.is_empty();
                self.cached_snapshot = Some(snap.clone());
                snap
            }
            Err(err) => {
                self.last_phase = GamePhase::Disconnected;
                self.cached_snapshot = None;
                self.disconnected_snapshot(tracked_weapon, Some(err.to_string()))
            }
        }
    }

    async fn load_seasons(&mut self) -> Result<(), RiotError> {
        let shared = self.client.shared_base_url()?;
        let url = format!("{shared}/content-service/v3/content");
        let (status, val) = self.client.fetch_remote_json(&url, Method::GET, None).await?;
        if !status.is_success() {
            return Err(RiotError::Api(status.as_u16(), "content-service failed".into()));
        }
        if let Some(seasons) = val.get("Seasons").and_then(Value::as_array) {
            for s in seasons {
                if s.get("IsActive").and_then(Value::as_bool) == Some(true)
                    && s.get("Type").and_then(Value::as_str) == Some("act")
                {
                    self.active_season_id =
                        s.get("ID").and_then(Value::as_str).map(ToString::to_string);
                    break;
                }
            }
            self.cached_seasons = seasons.clone();
        }
        Ok(())
    }

    async fn build_ingame_snapshot(
        &mut self,
        catalog: &ValorantCatalog,
        presences: &[Value],
        self_puuid: &str,
        self_presence: &crate::riot::presence::PresenceFields,
        season_id: &str,
        tracked_weapon: &str,
        hide_names: bool,
        force_refresh: bool,
    ) -> Result<MatchSnapshot, RiotError> {
        let catalog_ready = !catalog.agents.is_empty();
        // Same active INGAME match already resolved -> reuse cached roster/ranks/loadouts,
        // refreshing only live scoreboard scores from local presence (0 remote calls).
        if !force_refresh
            && self.last_phase == GamePhase::Ingame
            && self.last_match_id.is_some()
            && self.cached_catalog_ready == catalog_ready
        {
            if let Some(mut cached) = self.cached_snapshot.clone() {
                if !cached.players.iter().any(|p| p.real_name == "Player") {
                    cached.ally_score = self_presence.ally_score;
                    cached.enemy_score = self_presence.enemy_score;
                    cached.updated_at = Utc::now().timestamp();
                    cached.diagnostics = self.diagnostics(None);
                    if cached.tracked_weapon != tracked_weapon {
                        rebind_tracked_weapon(&mut cached, tracked_weapon);
                    }
                    rebind_hide_names(&mut cached, hide_names);
                    return Ok(cached);
                }
            }
        }

        let glz = self.client.glz_base_url()?;
        let player_url = format!("{glz}/core-game/v1/players/{self_puuid}");
        let (status, player_data) = self
            .client
            .fetch_remote_json(&player_url, Method::GET, None)
            .await?;

        if !status.is_success() || player_data.get("MatchID").is_none() {
            return self
                .build_menus_snapshot(
                    catalog,
                    presences,
                    self_puuid,
                    self_presence,
                    season_id,
                    tracked_weapon,
                    force_refresh,
                )
                .await;
        }

        let match_id = player_data["MatchID"].as_str().unwrap_or_default().to_string();
        if self.last_match_id.as_deref() != Some(&match_id) {
            self.clear_match_caches();
            self.last_match_id = Some(match_id.clone());
        }

        let match_url = format!("{glz}/core-game/v1/matches/{match_id}");
        let loadouts_url = format!("{glz}/core-game/v1/matches/{match_id}/loadouts");
        let mut loadouts_client = self.client.clone();
        let (match_res, loadouts_res) = tokio::join!(
            self.client.fetch_remote_json(&match_url, Method::GET, None),
            loadouts_client.fetch_remote_json(&loadouts_url, Method::GET, None),
        );
        let (_, match_json) = match_res?;
        let (_, loadouts_json) = loadouts_res?;

        let map_id = match_json
            .get("MapID")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let map_meta = catalog.maps_by_url.get(&map_id);
        let map_name = map_meta
            .map(|m| m.name.clone())
            .unwrap_or_else(|| fallback_map_name(&map_id));
        let map_splash = map_meta.and_then(|m| m.splash.clone());
        let server_name = match_json
            .get("GamePodID")
            .and_then(Value::as_str)
            .map(format_server_name)
            .filter(|s| !s.is_empty());

        let raw_players = parse_coregame_players(&match_json);
        let loadouts_map = parse_loadouts_map(&loadouts_json, false);

        self.assemble_match_snapshot(
            GamePhase::Ingame,
            catalog,
            presences,
            self_puuid,
            raw_players,
            loadouts_map,
            map_name,
            map_splash,
            gamemode_name(self_presence.queue_id.as_deref()).to_string(),
            server_name,
            self_presence.ally_score,
            self_presence.enemy_score,
            season_id,
            tracked_weapon,
            hide_names,
        )
        .await
    }

    async fn build_pregame_snapshot(
        &mut self,
        catalog: &ValorantCatalog,
        presences: &[Value],
        self_puuid: &str,
        self_presence: &crate::riot::presence::PresenceFields,
        season_id: &str,
        tracked_weapon: &str,
        hide_names: bool,
        force_refresh: bool,
    ) -> Result<MatchSnapshot, RiotError> {
        let catalog_ready = !catalog.agents.is_empty();
        if !force_refresh
            && self.last_phase == GamePhase::Pregame
            && self.pregame_all_locked
            && self.cached_catalog_ready == catalog_ready
        {
            if let Some(mut cached) = self.cached_snapshot.clone() {
                if !cached.players.iter().any(|p| p.real_name == "Player") {
                    cached.updated_at = Utc::now().timestamp();
                    cached.diagnostics = self.diagnostics(None);
                    if cached.tracked_weapon != tracked_weapon {
                        rebind_tracked_weapon(&mut cached, tracked_weapon);
                    }
                    rebind_hide_names(&mut cached, hide_names);
                    return Ok(cached);
                }
            }
        }

        let glz = self.client.glz_base_url()?;
        let player_url = format!("{glz}/pregame/v1/players/{self_puuid}");
        let (status, player_data) = self
            .client
            .fetch_remote_json(&player_url, Method::GET, None)
            .await?;

        if !status.is_success() || player_data.get("MatchID").is_none() {
            return self
                .build_menus_snapshot(
                    catalog,
                    presences,
                    self_puuid,
                    self_presence,
                    season_id,
                    tracked_weapon,
                    force_refresh,
                )
                .await;
        }

        let match_id = player_data["MatchID"].as_str().unwrap_or_default().to_string();
        if self.last_match_id.as_deref() != Some(&match_id) {
            self.clear_match_caches();
            self.last_match_id = Some(match_id.clone());
        }

        let match_url = format!("{glz}/pregame/v1/matches/{match_id}");
        let loadouts_url = format!("{glz}/pregame/v1/matches/{match_id}/loadouts");
        let mut loadouts_client = self.client.clone();
        let (match_res, loadouts_res) = tokio::join!(
            self.client.fetch_remote_json(&match_url, Method::GET, None),
            loadouts_client.fetch_remote_json(&loadouts_url, Method::GET, None),
        );
        let (_, match_json) = match_res?;
        let (_, loadouts_json) = loadouts_res?;

        self.pregame_all_locked = match_json
            .get("AllyTeam")
            .and_then(|a| a.get("Players"))
            .and_then(Value::as_array)
            .map(|arr| {
                !arr.is_empty()
                    && arr.iter().all(|p| {
                        p.get("CharacterSelectionState")
                            .and_then(Value::as_str)
                            .map(|s| s.eq_ignore_ascii_case("locked"))
                            .unwrap_or(false)
                            && !p
                                .get("CharacterID")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .is_empty()
                    })
            })
            .unwrap_or(false);

        let map_id = match_json
            .get("MapID")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let map_meta = catalog.maps_by_url.get(&map_id);
        let map_name = map_meta
            .map(|m| m.name.clone())
            .unwrap_or_else(|| fallback_map_name(&map_id));
        let map_splash = map_meta.and_then(|m| m.splash.clone());
        let server_name = match_json
            .get("GamePodID")
            .and_then(Value::as_str)
            .map(format_server_name)
            .filter(|s| !s.is_empty());

        let raw_players = parse_pregame_players(&match_json);
        let loadouts_map = parse_loadouts_map(&loadouts_json, true);

        self.assemble_match_snapshot(
            GamePhase::Pregame,
            catalog,
            presences,
            self_puuid,
            raw_players,
            loadouts_map,
            map_name,
            map_splash,
            gamemode_name(
                match_json
                    .get("QueueID")
                    .and_then(Value::as_str)
                    .or(self_presence.queue_id.as_deref()),
            )
            .to_string(),
            server_name,
            None,
            None,
            season_id,
            tracked_weapon,
            hide_names,
        )
        .await
    }

    async fn build_menus_snapshot(
        &mut self,
        catalog: &ValorantCatalog,
        presences: &[Value],
        self_puuid: &str,
        self_presence: &crate::riot::presence::PresenceFields,
        season_id: &str,
        tracked_weapon: &str,
        force_refresh: bool,
    ) -> Result<MatchSnapshot, RiotError> {
        // Clear stale match-level caches only when leaving a match back to Menus.
        if matches!(self.last_phase, GamePhase::Ingame | GamePhase::Pregame) {
            self.clear_match_caches();
        }

        let mut raw_players = Vec::new();
        let self_party = self_presence.party_id.as_deref().unwrap_or("");

        raw_players.push(RawPlayer {
            puuid: self_puuid.to_string(),
            team_id: "Blue".to_string(),
            agent_id: String::new(),
            account_level: self_presence.account_level,
            player_card_id: String::new(),
            player_title_id: String::new(),
            is_incognito: false,
        });

        for p in presences {
            let Some(puuid) = p.get("puuid").and_then(Value::as_str) else { continue };
            if puuid.eq_ignore_ascii_case(self_puuid) {
                continue;
            }
            let Some(decoded) = p.get("private").and_then(decode_private_presence) else { continue };
            if decoded.get("isValid").and_then(Value::as_bool) != Some(true) {
                continue;
            }
            let fields = extract_presence_fields(&decoded);
            if !self_party.is_empty() && fields.party_id.as_deref() == Some(self_party) {
                raw_players.push(RawPlayer {
                    puuid: puuid.to_string(),
                    team_id: "Blue".to_string(),
                    agent_id: String::new(),
                    account_level: fields.account_level,
                    player_card_id: String::new(),
                    player_title_id: String::new(),
                    is_incognito: false,
                });
            }
        }

        let party_puuids: Vec<String> = raw_players.iter().map(|p| p.puuid.clone()).collect();
        let fingerprint = compute_menus_fingerprint(&party_puuids, self_presence.queue_id.as_deref());
        let catalog_ready = !catalog.agents.is_empty();

        if !force_refresh
            && self.last_phase == GamePhase::Menus
            && self.last_menus_fingerprint.as_deref() == Some(&fingerprint)
            && self.cached_catalog_ready == catalog_ready
        {
            if let Some(mut cached) = self.cached_snapshot.clone() {
                if !cached.players.iter().any(|p| p.real_name == "Player") {
                    cached.updated_at = Utc::now().timestamp();
                    cached.diagnostics = self.diagnostics(None);
                    if cached.tracked_weapon != tracked_weapon {
                        rebind_tracked_weapon(&mut cached, tracked_weapon);
                    }
                    return Ok(cached);
                }
            }
        }

        let snap = self
            .assemble_match_snapshot(
                GamePhase::Menus,
                catalog,
                presences,
                self_puuid,
                raw_players,
                HashMap::new(),
                "大廳組隊".to_string(),
                None,
                gamemode_name(self_presence.queue_id.as_deref()).to_string(),
                None,
                None,
                None,
                season_id,
                tracked_weapon,
                false,
            )
            .await?;

        self.last_menus_fingerprint = Some(fingerprint);
        Ok(snap)
    }

    #[allow(clippy::too_many_arguments)]
    async fn assemble_match_snapshot(
        &mut self,
        phase: GamePhase,
        catalog: &ValorantCatalog,
        presences: &[Value],
        self_puuid: &str,
        raw_players: Vec<RawPlayer>,
        loadouts_map: HashMap<String, Value>,
        map_name: String,
        map_splash: Option<String>,
        queue_name: String,
        server_name: Option<String>,
        ally_score: Option<u32>,
        enemy_score: Option<u32>,
        season_id: &str,
        tracked_weapon: &str,
        hide_names: bool,
    ) -> Result<MatchSnapshot, RiotError> {
        let puuids: Vec<String> = raw_players.iter().map(|p| p.puuid.clone()).collect();
        let names_map = self.fetch_names(&puuids).await;
        let party_groups = compute_party_groups(&puuids, presences);

        // Fetch uncached MMR and recent competitive stats one player at a time with a brief delay
        // to avoid triggering Riot PD rate limits.
        let mut mmr_results: HashMap<String, Value> = HashMap::new();
        let mut stats_results: HashMap<String, PlayerStatsDto> = HashMap::new();

        let pd = self.client.pd_base_url().unwrap_or_default();
        let mut comp_summaries: HashMap<String, (String, Option<i32>, Option<i32>)> = HashMap::new();
        let mut comp_succeeded_empty: Vec<String> = Vec::new();
        let mut match_ids_to_fetch: Vec<String> = Vec::new();

        for puuid in &puuids {
            let lower = puuid.to_ascii_lowercase();
            let cached_mmr = self.mmr_cache.get(&lower).cloned();
            let cached_stats = self.player_stats_cache.get(&lower).cloned();

            if let Some(ref c) = cached_mmr {
                mmr_results.insert(lower.clone(), c.clone());
            }
            if let Some(ref s) = cached_stats {
                stats_results.insert(lower.clone(), s.clone());
            }

            if cached_mmr.is_some() && cached_stats.is_some() {
                continue;
            }

            if cached_mmr.is_none() {
                let url = format!("{pd}/mmr/v1/players/{puuid}");
                if let Ok((st, v)) = self.client.fetch_remote_json(&url, Method::GET, None).await {
                    if st.is_success() && !v.is_null() {
                        self.mmr_cache.insert(lower.clone(), v.clone());
                        mmr_results.insert(lower.clone(), v);
                    }
                }
                tokio::time::sleep(Duration::from_millis(120)).await;
            }

            if cached_stats.is_none() {
                let comp_url = format!(
                    "{pd}/mmr/v1/players/{puuid}/competitiveupdates?startIndex=0&endIndex=1&queue=competitive"
                );
                if let Ok((st, comp_val)) = self.client.fetch_remote_json(&comp_url, Method::GET, None).await {
                    if let Some(first_match) = comp_val
                        .get("Matches")
                        .and_then(Value::as_array)
                        .and_then(|arr| arr.first())
                    {
                        if let Some(mid) = first_match.get("MatchID").and_then(Value::as_str) {
                            let rr_earned = first_match
                                .get("RankedRatingEarned")
                                .and_then(Value::as_i64)
                                .map(|v| v as i32);
                            let afk_penalty = first_match
                                .get("AFKPenalty")
                                .and_then(Value::as_i64)
                                .map(|v| v as i32);
                            comp_summaries.insert(
                                lower.clone(),
                                (mid.to_string(), rr_earned, afk_penalty),
                            );
                            if !self.match_details_cache.contains_key(mid)
                                && !match_ids_to_fetch.contains(&mid.to_string())
                            {
                                match_ids_to_fetch.push(mid.to_string());
                            }
                        } else if st.is_success() {
                            comp_succeeded_empty.push(lower.clone());
                        }
                    } else if st.is_success() {
                        comp_succeeded_empty.push(lower.clone());
                    }
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        }

        // Fetch uncached match details for HS% and K/D one by one with a brief delay.
        for mid in match_ids_to_fetch {
            let url = format!("{pd}/match-details/v1/matches/{mid}");
            if let Ok((st, v)) = self.client.fetch_remote_json(&url, Method::GET, None).await {
                if st.is_success() {
                    self.match_details_cache.insert(mid, v);
                }
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }

        for puuid_lower in comp_succeeded_empty {
            let dto = PlayerStatsDto::default();
            self.player_stats_cache.insert(puuid_lower.clone(), dto.clone());
            stats_results.insert(puuid_lower, dto);
        }

        for (puuid_lower, (mid, rr_earned, afk_penalty)) in comp_summaries {
            let mut dto = PlayerStatsDto {
                kd: None,
                hs_percent: None,
                rr_earned,
                afk_penalty,
            };
            if let Some(md) = self.match_details_cache.get(&mid) {
                let (kd, hs) = extract_kd_hs_from_match_details(&puuid_lower, md);
                dto.kd = kd;
                dto.hs_percent = hs;
                self.player_stats_cache.insert(puuid_lower.clone(), dto.clone());
            }
            stats_results.insert(puuid_lower, dto);
        }

        // Determine self team so "Blue" is always normalized as ally team for UI consistency if needed,
        // keeping Riot's team_id ("Blue" / "Red").
        let self_team = raw_players
            .iter()
            .find(|p| p.puuid.eq_ignore_ascii_case(self_puuid))
            .map(|p| p.team_id.clone())
            .unwrap_or_else(|| "Blue".to_string());

        let mut players: Vec<PlayerRow> = Vec::with_capacity(raw_players.len());
        for rp in raw_players {
            let lower = rp.puuid.to_ascii_lowercase();
            let is_self = rp.puuid.eq_ignore_ascii_case(self_puuid);
            let agent_meta = catalog.agents.get(&rp.agent_id.to_ascii_lowercase());
            let agent_name = agent_meta
                .map(|a| a.name.clone())
                .unwrap_or_else(|| if rp.agent_id.is_empty() { "待定".into() } else { "特務".into() });
            let agent_icon = agent_meta.and_then(|a| a.icon.clone());
            let agent_color = agent_meta
                .map(|a| a.color.clone())
                .unwrap_or_else(|| "#8A97AB".to_string());

            let real_name = names_map
                .get(&lower)
                .cloned()
                .unwrap_or_else(|| "Player".to_string());

            let party_group_index = party_groups.get(&lower).copied();
            let party_color = party_group_index
                .map(|idx| PARTY_COLORS[idx % PARTY_COLORS.len()].to_string());

            let in_self_party = is_self
                || (party_group_index.is_some()
                    && party_group_index == party_groups.get(&self_puuid.to_ascii_lowercase()).copied());

            let display_name = if !is_self && !in_self_party && hide_names {
                if agent_name != "待定" {
                    agent_name.clone()
                } else {
                    "隱藏玩家".to_string()
                }
            } else {
                real_name.clone()
            };

            let rank = mmr_results
                .get(&lower)
                .map(|mmr| self.parse_rank_info(mmr, season_id, catalog))
                .unwrap_or_else(|| default_rank_info(catalog));

            let stats = stats_results.get(&lower).cloned().unwrap_or_default();

            let (tracked_skin, loadout) = if let Some(raw_loadout) = loadouts_map.get(&lower) {
                let detail = build_loadout_detail(
                    raw_loadout,
                    &rp.player_card_id,
                    &rp.player_title_id,
                    catalog,
                );
                let tracked = find_tracked_skin(&detail, tracked_weapon);
                (tracked, Some(detail))
            } else {
                (None, None)
            };

            players.push(PlayerRow {
                puuid: rp.puuid,
                display_name,
                real_name,
                is_self,
                is_incognito: rp.is_incognito,
                team_id: rp.team_id,
                agent_id: rp.agent_id,
                agent_name,
                agent_icon,
                agent_color,
                party_group_index,
                party_color,
                account_level: rp.account_level,
                rank,
                stats,
                tracked_skin,
                loadout,
            });
        }

        let ally_avg_rank = average_rank_label(&players, &self_team);
        let enemy_team = if self_team == "Blue" { "Red" } else { "Blue" };
        let enemy_avg_rank = average_rank_label(&players, enemy_team);
        let logged_in_profile = players
            .iter()
            .find(|p| p.is_self && !p.real_name.is_empty() && !p.real_name.eq_ignore_ascii_case("Player"))
            .map(|p| LoggedInProfile {
                puuid: p.puuid.clone(),
                riot_id: p.real_name.clone(),
                rank: p.rank.clone(),
                player_card_url: p.loadout.as_ref().and_then(|l| l.player_card_url.clone()),
            });
        if logged_in_profile.is_some() {
            self.cached_self_profile = logged_in_profile.clone();
        }

        Ok(MatchSnapshot {
            phase,
            map_name,
            map_splash,
            queue_name,
            server_name,
            ally_score,
            enemy_score,
            tracked_weapon: tracked_weapon.to_string(),
            ally_avg_rank,
            enemy_avg_rank,
            players,
            logged_in_profile,
            updated_at: Utc::now().timestamp(),
            diagnostics: self.diagnostics(None),
        })
    }

    async fn try_local_chat_profile(&mut self, catalog: &ValorantCatalog) -> Option<LoggedInProfile> {
        let lock = read_lockfile().ok()?;
        self.client.lockfile = Some(lock);
        let val = self.client.fetch_local_json("/chat/v1/session").await.ok()?;
        let game_name = val.get("game_name").and_then(Value::as_str)?.trim();
        let game_tag = val.get("game_tag").and_then(Value::as_str).unwrap_or("").trim();
        if game_name.is_empty() {
            return None;
        }
        let riot_id = if game_tag.is_empty() {
            game_name.to_string()
        } else {
            format!("{game_name}#{game_tag}")
        };
        let puuid = val
            .get("puuid")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !puuid.is_empty() {
            if let Some(ref cached) = self.cached_self_profile {
                if cached.puuid.eq_ignore_ascii_case(&puuid) {
                    return Some(cached.clone());
                }
            }
        }
        Some(LoggedInProfile {
            puuid,
            riot_id,
            rank: default_rank_info(catalog),
            player_card_url: None,
        })
    }

    async fn fetch_self_profile_cached(
        &mut self,
        catalog: &ValorantCatalog,
        self_puuid: &str,
    ) -> Option<LoggedInProfile> {
        if let Some(ref cached) = self.cached_self_profile {
            if cached.puuid.eq_ignore_ascii_case(self_puuid)
                && !cached.riot_id.is_empty()
                && !cached.riot_id.eq_ignore_ascii_case("Player")
            {
                return Some(cached.clone());
            }
        }

        if self.cached_seasons.is_empty() || self.active_season_id.is_none() {
            let _ = self.load_seasons().await;
        }
        let season_id = self.active_season_id.clone().unwrap_or_default();

        let lower = self_puuid.to_ascii_lowercase();
        let mut riot_id = self
            .fetch_names(&[self_puuid.to_string()])
            .await
            .get(&lower)
            .cloned()
            .unwrap_or_default();

        if riot_id.is_empty() || riot_id.eq_ignore_ascii_case("Player") {
            if let Ok(chat_val) = self.client.fetch_local_json("/chat/v1/session").await {
                if let Some(gn) = chat_val.get("game_name").and_then(Value::as_str) {
                    let gn = gn.trim();
                    if !gn.is_empty() {
                        let gt = chat_val
                            .get("game_tag")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .trim();
                        riot_id = if gt.is_empty() {
                            gn.to_string()
                        } else {
                            format!("{gn}#{gt}")
                        };
                    }
                }
            }
        }

        if riot_id.is_empty() || riot_id.eq_ignore_ascii_case("Player") {
            return None;
        }

        let mmr_val = if let Some(cached) = self.mmr_cache.get(&lower) {
            Some(cached.clone())
        } else if let Ok(pd) = self.client.pd_base_url() {
            let url = format!("{pd}/mmr/v1/players/{self_puuid}");
            match self.client.fetch_remote_json(&url, Method::GET, None).await {
                Ok((st, v)) if st.is_success() && !v.is_null() => {
                    self.mmr_cache.insert(lower.clone(), v.clone());
                    Some(v)
                }
                _ => None,
            }
        } else {
            None
        };

        let rank = mmr_val
            .as_ref()
            .map(|m| self.parse_rank_info(m, &season_id, catalog))
            .unwrap_or_else(|| default_rank_info(catalog));

        let profile = LoggedInProfile {
            puuid: self_puuid.to_string(),
            riot_id,
            rank,
            player_card_url: None,
        };
        self.cached_self_profile = Some(profile.clone());
        Some(profile)
    }

    async fn fetch_names(&mut self, puuids: &[String]) -> HashMap<String, String> {
        let mut map = HashMap::new();
        if puuids.is_empty() {
            return map;
        }

        let missing: Vec<String> = puuids
            .iter()
            .filter(|p| !self.names_cache.contains_key(&p.to_ascii_lowercase()))
            .cloned()
            .collect();

        if !missing.is_empty() {
            if let Ok(pd) = self.client.pd_base_url() {
                let url = format!("{pd}/name-service/v2/players");
                if let Ok((st, val)) = self
                    .client
                    .fetch_remote_json(&url, Method::PUT, Some(json!(missing)))
                    .await
                {
                    if st.is_success() {
                        if let Some(arr) = val.as_array() {
                            for entry in arr {
                                if let (Some(subj), Some(gn), Some(tl)) = (
                                    entry.get("Subject").and_then(Value::as_str),
                                    entry.get("GameName").and_then(Value::as_str),
                                    entry.get("TagLine").and_then(Value::as_str),
                                ) {
                                    let gn = gn.trim();
                                    let tl = tl.trim();
                                    if !gn.is_empty() {
                                        let formatted = if tl.is_empty() {
                                            gn.to_string()
                                        } else {
                                            format!("{gn}#{tl}")
                                        };
                                        self.names_cache
                                            .insert(subj.to_ascii_lowercase(), formatted);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        for p in puuids {
            let lower = p.to_ascii_lowercase();
            if let Some(name) = self.names_cache.get(&lower) {
                map.insert(lower, name.clone());
            }
        }
        map
    }

    fn parse_rank_info(
        &self,
        mmr: &Value,
        season_id: &str,
        catalog: &ValorantCatalog,
    ) -> RankInfo {
        let seasonal_map = mmr
            .get("QueueSkills")
            .and_then(|q| q.get("competitive"))
            .and_then(|c| c.get("SeasonalInfoBySeasonID"))
            .and_then(Value::as_object);

        let mut tier = 0u32;
        let mut rr = 0u32;
        let mut leaderboard_rank = 0u32;
        let mut win_rate: Option<u32> = None;
        let mut games_played = 0u32;

        if let Some(seasons) = seasonal_map {
            if let Some(cur) = seasons.get(season_id).and_then(Value::as_object) {
                let raw_tier = cur
                    .get("CompetitiveTier")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32;
                if raw_tier >= 21 {
                    tier = raw_tier;
                    rr = cur.get("RankedRating").and_then(Value::as_u64).unwrap_or(0) as u32;
                    leaderboard_rank = cur
                        .get("LeaderboardRank")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as u32;
                } else if raw_tier > 2 {
                    tier = raw_tier;
                    rr = cur.get("RankedRating").and_then(Value::as_u64).unwrap_or(0) as u32;
                }

                let wins = cur
                    .get("NumberOfWinsWithPlacements")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32;
                games_played = cur
                    .get("NumberOfGames")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32;
                if games_played > 0 {
                    win_rate = Some(((wins as f32 / games_played as f32) * 100.0) as u32);
                }
            }
        }

        let (peak_tier, peak_season) = compute_peak_rank(tier, season_id, seasonal_map);
        let meta = rank_meta(tier);
        let peak_meta = rank_meta(peak_tier);

        let peak_act_label = peak_season
            .as_deref()
            .and_then(|sid| resolve_act_label(&self.cached_seasons, sid));

        RankInfo {
            tier,
            name: meta.name.to_string(),
            short_name: meta.short_name.to_string(),
            color: meta.color.to_string(),
            icon: catalog.rank_icons.get(&tier).cloned(),
            rr,
            leaderboard_rank,
            peak_tier,
            peak_name: peak_meta.name.to_string(),
            peak_color: peak_meta.color.to_string(),
            peak_icon: catalog.rank_icons.get(&peak_tier).cloned(),
            peak_act_label,
            win_rate,
            games_played,
        }
    }

    pub fn disconnected_snapshot(
        &self,
        tracked_weapon: &str,
        error: Option<String>,
    ) -> MatchSnapshot {
        MatchSnapshot {
            phase: GamePhase::Disconnected,
            map_name: "尚未連線至遊戲".to_string(),
            map_splash: None,
            queue_name: "離線待機".to_string(),
            server_name: None,
            ally_score: None,
            enemy_score: None,
            tracked_weapon: tracked_weapon.to_string(),
            ally_avg_rank: None,
            enemy_avg_rank: None,
            players: Vec::new(),
            logged_in_profile: None,
            updated_at: Utc::now().timestamp(),
            diagnostics: self.diagnostics(error),
        }
    }
}

fn default_rank_info(catalog: &ValorantCatalog) -> RankInfo {
    let meta = rank_meta(0);
    RankInfo {
        tier: 0,
        name: meta.name.to_string(),
        short_name: meta.short_name.to_string(),
        color: meta.color.to_string(),
        icon: catalog.rank_icons.get(&0).cloned(),
        rr: 0,
        leaderboard_rank: 0,
        peak_tier: 0,
        peak_name: meta.name.to_string(),
        peak_color: meta.color.to_string(),
        peak_icon: catalog.rank_icons.get(&0).cloned(),
        peak_act_label: None,
        win_rate: None,
        games_played: 0,
    }
}

pub fn compute_peak_rank(
    current_tier: u32,
    current_season_id: &str,
    seasonal_map: Option<&serde_json::Map<String, Value>>,
) -> (u32, Option<String>) {
    let mut max_rank = current_tier;
    let mut max_season = if current_season_id.is_empty() {
        None
    } else {
        Some(current_season_id.to_string())
    };

    if let Some(seasons) = seasonal_map {
        for (sid, sdata) in seasons {
            if let Some(wins_by_tier) = sdata.get("WinsByTier").and_then(Value::as_object) {
                for tier_key in wins_by_tier.keys() {
                    if let Ok(mut t) = tier_key.parse::<u32>() {
                        if is_before_ascendant_season(sid) && t > 20 {
                            t += 3;
                        }
                        if t > max_rank {
                            max_rank = t;
                            max_season = Some(sid.clone());
                        }
                    }
                }
            }
        }
    }

    (max_rank, max_season)
}

pub fn extract_kd_hs_from_match_details(
    puuid_lower: &str,
    match_data: &Value,
) -> (Option<f32>, Option<u32>) {
    let mut kills = 0u32;
    let mut deaths = 0u32;
    let mut found_player = false;

    if let Some(players) = match_data.get("players").and_then(Value::as_array) {
        for p in players {
            let subj = p
                .get("subject")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            if subj == puuid_lower {
                if let Some(stats) = p.get("stats") {
                    kills = stats.get("kills").and_then(Value::as_u64).unwrap_or(0) as u32;
                    deaths = stats.get("deaths").and_then(Value::as_u64).unwrap_or(0) as u32;
                    found_player = true;
                }
                break;
            }
        }
    }

    let mut total_hits = 0u32;
    let mut total_headshots = 0u32;

    if let Some(rounds) = match_data.get("roundResults").and_then(Value::as_array) {
        for r in rounds {
            if let Some(pstats) = r.get("playerStats").and_then(Value::as_array) {
                for ps in pstats {
                    let subj = ps
                        .get("subject")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if subj == puuid_lower {
                        if let Some(dmgs) = ps.get("damage").and_then(Value::as_array) {
                            for d in dmgs {
                                let legs = d.get("legshots").and_then(Value::as_u64).unwrap_or(0) as u32;
                                let body = d.get("bodyshots").and_then(Value::as_u64).unwrap_or(0) as u32;
                                let head = d.get("headshots").and_then(Value::as_u64).unwrap_or(0) as u32;
                                total_hits += legs + body + head;
                                total_headshots += head;
                            }
                        }
                    }
                }
            }
        }
    }

    let kd = if found_player {
        let raw = if deaths == 0 {
            kills as f32
        } else {
            kills as f32 / deaths as f32
        };
        Some((raw * 100.0).round() / 100.0)
    } else {
        None
    };

    let hs = if total_hits > 0 {
        Some(((total_headshots as f32 / total_hits as f32) * 100.0).round() as u32)
    } else {
        None
    };

    (kd, hs)
}

fn parse_coregame_players(match_json: &Value) -> Vec<RawPlayer> {
    let Some(arr) = match_json.get("Players").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|p| {
            let puuid = p.get("Subject").and_then(Value::as_str)?.to_string();
            let team_id = p.get("TeamID").and_then(Value::as_str).unwrap_or("Blue").to_string();
            let agent_id = p.get("CharacterID").and_then(Value::as_str).unwrap_or("").to_string();
            let ident = p.get("PlayerIdentity");
            let account_level = ident
                .and_then(|i| i.get("AccountLevel"))
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32;
            let player_card_id = ident
                .and_then(|i| i.get("PlayerCardID"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let player_title_id = ident
                .and_then(|i| i.get("PlayerTitleID"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let is_incognito = ident
                .and_then(|i| i.get("Incognito"))
                .and_then(Value::as_bool)
                .unwrap_or(false);

            Some(RawPlayer {
                puuid,
                team_id,
                agent_id,
                account_level,
                player_card_id,
                player_title_id,
                is_incognito,
            })
        })
        .collect()
}

fn parse_pregame_players(match_json: &Value) -> Vec<RawPlayer> {
    let team_id = match_json
        .get("Teams")
        .and_then(Value::as_array)
        .and_then(|t| t.first())
        .and_then(|t| t.get("TeamID"))
        .and_then(Value::as_str)
        .unwrap_or("Blue")
        .to_string();

    let Some(arr) = match_json
        .get("AllyTeam")
        .and_then(|a| a.get("Players"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };

    arr.iter()
        .filter_map(|p| {
            let puuid = p.get("Subject").and_then(Value::as_str)?.to_string();
            let agent_id = p.get("CharacterID").and_then(Value::as_str).unwrap_or("").to_string();
            let ident = p.get("PlayerIdentity");
            let account_level = ident
                .and_then(|i| i.get("AccountLevel"))
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32;
            let player_card_id = ident
                .and_then(|i| i.get("PlayerCardID"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let player_title_id = ident
                .and_then(|i| i.get("PlayerTitleID"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let is_incognito = ident
                .and_then(|i| i.get("Incognito"))
                .and_then(Value::as_bool)
                .unwrap_or(false);

            Some(RawPlayer {
                puuid,
                team_id: team_id.clone(),
                agent_id,
                account_level,
                player_card_id,
                player_title_id,
                is_incognito,
            })
        })
        .collect()
}

fn parse_loadouts_map(loadouts_json: &Value, is_pregame: bool) -> HashMap<String, Value> {
    let mut map = HashMap::new();
    let Some(arr) = loadouts_json.get("Loadouts").and_then(Value::as_array) else {
        return map;
    };
    for entry in arr {
        let Some(subj) = entry.get("Subject").and_then(Value::as_str) else { continue };
        let loadout_val = if is_pregame {
            entry.clone()
        } else {
            entry.get("Loadout").cloned().unwrap_or_else(|| entry.clone())
        };
        map.insert(subj.to_ascii_lowercase(), loadout_val);
    }
    map
}

fn build_loadout_detail(
    loadout: &Value,
    card_id: &str,
    title_id: &str,
    catalog: &ValorantCatalog,
) -> PlayerLoadoutDetail {
    let player_card_url = catalog
        .player_cards
        .get(&card_id.to_ascii_lowercase())
        .cloned();
    let title = catalog
        .player_titles
        .get(&title_id.to_ascii_lowercase())
        .cloned();

    let mut sprays = Vec::new();
    if let Some(selections) = loadout
        .get("Expressions")
        .and_then(|e| e.get("AESSelections"))
        .and_then(Value::as_array)
    {
        let mut slot = 0usize;
        for s in selections {
            if s.get("TypeID").and_then(Value::as_str) == Some(SPRAY_TYPE_ID) {
                if let Some(asset_id) = s.get("AssetID").and_then(Value::as_str) {
                    if let Some(meta) = catalog.sprays.get(&asset_id.to_ascii_lowercase()) {
                        sprays.push(SprayItem {
                            slot,
                            display_name: meta.name.clone(),
                            icon_url: meta.icon.clone(),
                        });
                        slot += 1;
                    }
                }
            }
        }
    }

    let mut weapons = Vec::new();
    if let Some(items) = loadout.get("Items").and_then(Value::as_object) {
        for (weapon_uuid, item_val) in items {
            let lower_weapon = weapon_uuid.to_ascii_lowercase();
            let Some(wmeta) = catalog.weapons_by_uuid.get(&lower_weapon) else { continue };
            let Some(sockets) = item_val.get("Sockets").and_then(Value::as_object) else { continue };

            let skin_id = sockets
                .get(SOCKET_SKIN)
                .and_then(|s| s.get("Item"))
                .and_then(|i| i.get("ID"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();

            let chroma_id = sockets
                .get(SOCKET_SKIN_CHROMA)
                .and_then(|s| s.get("Item"))
                .and_then(|i| i.get("ID"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();

            let buddy_id = sockets
                .get(SOCKET_SKIN_BUDDY)
                .and_then(|s| s.get("Item"))
                .and_then(|i| i.get("ID"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();

            let (skin_name, rarity_name, rarity_color, skin_icon) =
                if let Some(skin) = catalog.skins_by_uuid.get(&skin_id) {
                    let is_standard = skin.display_name.starts_with("Standard")
                        || skin.display_name.starts_with("Melee");
                    let icon = if is_standard {
                        wmeta.default_icon.clone()
                    } else {
                        skin.chromas
                            .get(&chroma_id)
                            .and_then(|c| c.clone())
                            .or_else(|| skin.icon_url.clone())
                            .or_else(|| wmeta.default_icon.clone())
                    };
                    let clean_name = skin
                        .display_name
                        .replace(&format!(" {}", wmeta.name), "")
                        .trim()
                        .to_string();
                    (
                        if clean_name.is_empty() {
                            skin.display_name.clone()
                        } else {
                            clean_name
                        },
                        skin.rarity_name.clone(),
                        skin.rarity_color.clone(),
                        icon,
                    )
                } else {
                    (
                        "Standard".to_string(),
                        "Standard".to_string(),
                        "#7B8A9E".to_string(),
                        wmeta.default_icon.clone(),
                    )
                };

            let buddy_meta = catalog.buddies.get(&buddy_id);
            weapons.push(WeaponLoadoutItem {
                weapon_uuid: lower_weapon,
                weapon_name: wmeta.name.clone(),
                category: wmeta.category.clone(),
                skin_name,
                rarity_name,
                rarity_color,
                skin_icon,
                buddy_name: buddy_meta.map(|b| b.name.clone()),
                buddy_icon: buddy_meta.and_then(|b| b.icon.clone()),
            });
        }
    }

    weapons.sort_by(|a, b| a.weapon_name.cmp(&b.weapon_name));

    PlayerLoadoutDetail {
        player_card_url,
        title,
        sprays,
        weapons,
    }
}

pub fn find_tracked_skin(
    detail: &PlayerLoadoutDetail,
    tracked_weapon: &str,
) -> Option<WeaponSkinSummary> {
    detail
        .weapons
        .iter()
        .find(|w| w.weapon_name.eq_ignore_ascii_case(tracked_weapon))
        .map(|w| WeaponSkinSummary {
            weapon_name: w.weapon_name.clone(),
            skin_name: w.skin_name.clone(),
            rarity_name: w.rarity_name.clone(),
            rarity_color: w.rarity_color.clone(),
            icon_url: w.skin_icon.clone(),
        })
}

pub fn rebind_tracked_weapon(snapshot: &mut MatchSnapshot, tracked_weapon: &str) {
    snapshot.tracked_weapon = tracked_weapon.to_string();
    for player in &mut snapshot.players {
        if let Some(ref detail) = player.loadout {
            player.tracked_skin = find_tracked_skin(detail, tracked_weapon);
        }
    }
}

pub fn rebind_hide_names(snapshot: &mut MatchSnapshot, hide_names: bool) {
    let self_party = snapshot
        .players
        .iter()
        .find(|p| p.is_self)
        .and_then(|p| p.party_group_index);
    for player in &mut snapshot.players {
        let in_self_party = player.is_self
            || (player.party_group_index.is_some() && player.party_group_index == self_party);
        player.display_name = if !player.is_self && !in_self_party && hide_names {
            if player.agent_name != "待定" {
                player.agent_name.clone()
            } else {
                "隱藏玩家".to_string()
            }
        } else {
            player.real_name.clone()
        };
    }
}

pub fn compute_menus_fingerprint(party_puuids: &[String], queue_id: Option<&str>) -> String {
    let mut sorted: Vec<String> = party_puuids.iter().map(|s| s.to_ascii_lowercase()).collect();
    sorted.sort();
    sorted.dedup();
    format!(
        "{}|{}",
        queue_id.unwrap_or("").to_ascii_lowercase(),
        sorted.join(",")
    )
}

fn average_rank_label(players: &[PlayerRow], team: &str) -> Option<String> {
    let rated: Vec<u32> = players
        .iter()
        .filter(|p| p.team_id.eq_ignore_ascii_case(team) && p.rank.tier >= 3)
        .map(|p| p.rank.tier)
        .collect();
    if rated.is_empty() {
        return None;
    }
    let avg = (rated.iter().sum::<u32>() as f32 / rated.len() as f32).round() as u32;
    Some(rank_meta(avg).name.to_string())
}

fn fallback_map_name(map_id: &str) -> String {
    map_id
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("Unknown Map")
        .to_string()
}

fn resolve_act_label(seasons: &[Value], act_id: &str) -> Option<String> {
    let mut act_found = false;
    let mut act_label: Option<String> = None;
    let mut last_episode: Option<&str> = seasons.first().and_then(|s| s.get("Name").and_then(Value::as_str));

    for s in seasons {
        let id = s.get("ID").and_then(Value::as_str).unwrap_or("");
        let kind = s.get("Type").and_then(Value::as_str).unwrap_or("");
        let name = s.get("Name").and_then(Value::as_str).unwrap_or("");

        if id.eq_ignore_ascii_case(act_id) {
            act_label = name.split_whitespace().last().map(|p| p.to_string());
            act_found = true;
        }
        if act_found && kind == "episode" {
            let ep = last_episode
                .and_then(|e| e.split_whitespace().last())
                .unwrap_or("?");
            return Some(format!("E{} A{}", ep, act_label.as_deref().unwrap_or("?")));
        }
        if kind == "episode" {
            last_episode = Some(name);
        }
    }
    act_label.map(|a| format!("Act {a}"))
}
