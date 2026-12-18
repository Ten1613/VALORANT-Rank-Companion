use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GamePhase {
    Disconnected,
    Menus,
    Pregame,
    Ingame,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionDiagnostics {
    pub lockfile_found: bool,
    pub log_found: bool,
    pub entitlements_ready: bool,
    pub region: Option<String>,
    pub client_version: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankInfo {
    pub tier: u32,
    pub name: String,
    pub short_name: String,
    pub color: String,
    pub icon: Option<String>,
    pub rr: u32,
    pub leaderboard_rank: u32,
    pub peak_tier: u32,
    pub peak_name: String,
    pub peak_color: String,
    pub peak_icon: Option<String>,
    pub peak_act_label: Option<String>,
    pub win_rate: Option<u32>,
    pub games_played: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayerStatsDto {
    pub kd: Option<f32>,
    pub hs_percent: Option<u32>,
    pub rr_earned: Option<i32>,
    pub afk_penalty: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeaponSkinSummary {
    pub weapon_name: String,
    pub skin_name: String,
    pub rarity_name: String,
    pub rarity_color: String,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SprayItem {
    pub slot: usize,
    pub display_name: String,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeaponLoadoutItem {
    pub weapon_uuid: String,
    pub weapon_name: String,
    pub category: String,
    pub skin_name: String,
    pub rarity_name: String,
    pub rarity_color: String,
    pub skin_icon: Option<String>,
    pub buddy_name: Option<String>,
    pub buddy_icon: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayerLoadoutDetail {
    pub player_card_url: Option<String>,
    pub title: Option<String>,
    pub sprays: Vec<SprayItem>,
    pub weapons: Vec<WeaponLoadoutItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerRow {
    pub puuid: String,
    pub display_name: String,
    pub real_name: String,
    pub is_self: bool,
    pub is_incognito: bool,
    pub team_id: String,
    pub agent_id: String,
    pub agent_name: String,
    pub agent_icon: Option<String>,
    pub agent_color: String,
    pub party_group_index: Option<usize>,
    pub party_color: Option<String>,
    pub account_level: u32,
    pub rank: RankInfo,
    pub stats: PlayerStatsDto,
    pub tracked_skin: Option<WeaponSkinSummary>,
    pub loadout: Option<PlayerLoadoutDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoggedInProfile {
    pub puuid: String,
    pub riot_id: String,
    pub rank: RankInfo,
    pub player_card_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchSnapshot {
    pub phase: GamePhase,
    pub map_name: String,
    pub map_splash: Option<String>,
    pub queue_name: String,
    pub server_name: Option<String>,
    pub ally_score: Option<u32>,
    pub enemy_score: Option<u32>,
    pub tracked_weapon: String,
    pub ally_avg_rank: Option<String>,
    pub enemy_avg_rank: Option<String>,
    pub players: Vec<PlayerRow>,
    #[serde(default)]
    pub logged_in_profile: Option<LoggedInProfile>,
    pub updated_at: i64,
    pub diagnostics: ConnectionDiagnostics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub cooldown: u64,
    pub weapon: String,
    pub hide_names: bool,
    pub short_ranks: bool,
    pub ui_opacity: f32,
    pub always_on_top: bool,
    #[serde(default)]
    pub detailed_rows: bool,
    #[serde(default)]
    pub overlay_font_adjust: i32,
    #[serde(default = "default_true")]
    pub show_skin_icons: bool,
    #[serde(skip)]
    pub click_through: bool,
    pub hotkey: String,
}

fn default_true() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            cooldown: 10,
            weapon: "Vandal".to_string(),
            hide_names: false,
            short_ranks: false,
            ui_opacity: 0.86,
            always_on_top: true,
            detailed_rows: false,
            overlay_font_adjust: 0,
            show_skin_icons: true,
            click_through: false,
            hotkey: "Alt+Shift+V".to_string(),
        }
    }
}
