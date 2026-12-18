#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod accounts;
pub mod config;
pub mod models;
pub mod riot;
pub mod ui;
pub mod updater;

use crate::ui::app::{parse_launch_options, VrcApp, DASHBOARD_MIN_SIZE};
use crate::ui::theme::load_window_icon;
use std::sync::Arc;
use tokio::runtime::Runtime;

fn main() -> eframe::Result<()> {
    #[cfg(not(debug_assertions))]
    updater::ensure_desktop_shortcut();

    let args: Vec<String> = std::env::args().collect();
    let launch = parse_launch_options(&args);
    let runtime = Arc::new(Runtime::new().expect("failed to create tokio runtime for VRC"));

    let (init_size, min_size) = if launch.overlay {
        ([460.0, 580.0], [380.0, 360.0])
    } else {
        ([1220.0, 780.0], DASHBOARD_MIN_SIZE)
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("VRC")
        .with_inner_size(init_size)
        .with_min_inner_size(min_size)
        .with_decorations(false)
        .with_resizable(true)
        .with_transparent(true);

    if launch.overlay && config::load_settings().always_on_top {
        viewport = viewport.with_always_on_top();
    }

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let rt_for_app = runtime.clone();
    eframe::run_native(
        "VRC",
        options,
        Box::new(move |cc| Ok(Box::new(VrcApp::new(cc, rt_for_app, launch)))),
    )
}

#[cfg(test)]
mod tests {
    use crate::riot::client::{parse_lockfile_str, parse_shooter_log};
    use crate::riot::match_service::{
        compute_menus_fingerprint, compute_peak_rank, extract_kd_hs_from_match_details,
        rebind_hide_names, rebind_tracked_weapon,
    };
    use crate::riot::presence::{extract_presence_fields, find_self_presence};
    use crate::ui::app::parse_launch_options;
    use crate::ui::dashboard::DashboardTab;
    use crate::ui::theme::parse_hex_color;
    use egui::Color32;
    use serde_json::{json, Value};

    #[test]
    fn formats_game_pod_ids_into_server_names() {
        use crate::riot::constants::format_server_name;
        assert_eq!(
            format_server_name("aresriot.aws-ape1-prod.ap-gp-hongkong-1"),
            "HongKong"
        );
        assert_eq!(
            format_server_name("aresriot.aws-apne1-prod.ap-gp-tokyo-2"),
            "Tokyo"
        );
        assert_eq!(
            format_server_name("aresriot.aws-apse1-prod.ap-gp-singapore-1"),
            "Singapore"
        );
        assert_eq!(
            format_server_name("aresriot.aws-custom-prod.na-gp-dallas-1"),
            "Dallas"
        );
    }

    #[test]
    fn parses_valid_lockfile() {
        let parsed = parse_lockfile_str("Riot Client:12345:54321:secret-pass:https\n").unwrap();
        assert_eq!(parsed.name, "Riot Client");
        assert_eq!(parsed.pid, "12345");
        assert_eq!(parsed.port, "54321");
        assert_eq!(parsed.password, "secret-pass");
        assert_eq!(parsed.protocol, "https");
    }

    #[test]
    fn parses_shooter_log_regions_and_version() {
        let sample = "\
LogShooter: CI server version: release-10.04-shipping-8-3214567
LogHttp: Requesting https://pd.ap.a.pvp.net/account-xp/v1/players/abc
LogHttp: Connecting to https://glz-ap-1.ap.a.pvp.net/core-game/v1/players/abc
";
        let info = parse_shooter_log(sample).unwrap();
        assert_eq!(info.pd_region, "ap");
        assert_eq!(info.glz_sub, "ap-1");
        assert_eq!(info.glz_region, "ap");
        assert_eq!(info.client_version, "release-10.04-shipping-8-3214567");
    }

    #[test]
    fn extracts_nested_and_flat_presence() {
        let nested = json!({
            "isValid": true,
            "matchPresenceData": {
                "sessionLoopState": "INGAME",
                "matchMap": "/Game/Maps/Ascent/Ascent",
                "queueId": "competitive"
            },
            "partyPresenceData": {
                "partyId": "party-123",
                "partySize": 3,
                "partyOwnerMatchScoreAllyTeam": 9,
                "partyOwnerMatchScoreEnemyTeam": 7
            },
            "playerPresenceData": {
                "accountLevel": 245
            }
        });
        let f = extract_presence_fields(&nested);
        assert!(f.known_structure);
        assert_eq!(f.session_state.as_deref(), Some("INGAME"));
        assert_eq!(f.queue_id.as_deref(), Some("competitive"));
        assert_eq!(f.party_id.as_deref(), Some("party-123"));
        assert_eq!(f.party_size, 3);
        assert_eq!(f.ally_score, Some(9));
        assert_eq!(f.enemy_score, Some(7));
        assert_eq!(f.account_level, 245);

        let flat = json!({
            "sessionLoopState": "PREGAME",
            "partyId": "p-flat",
            "partySize": 2,
            "accountLevel": 80
        });
        let f2 = extract_presence_fields(&flat);
        assert!(f2.known_structure);
        assert_eq!(f2.session_state.as_deref(), Some("PREGAME"));
        assert_eq!(f2.party_size, 2);
        assert_eq!(f2.account_level, 80);
    }

    #[test]
    fn applies_before_ascendant_peak_rank_shift() {
        let seasonal_json: Value = json!({
            "0df5adb9-4dcb-6899-1306-3e9860661dd3": {
                "WinsByTier": {
                    "21": 5
                }
            },
            "current-season-id": {
                "WinsByTier": {
                    "22": 10
                }
            }
        });
        let map = seasonal_json.as_object();
        let (peak, peak_season) = compute_peak_rank(22, "current-season-id", map);
        assert_eq!(peak, 24);
        assert_eq!(
            peak_season.as_deref(),
            Some("0df5adb9-4dcb-6899-1306-3e9860661dd3")
        );
    }

    #[test]
    fn calculates_kd_and_headshot_percent_safely() {
        let match_data = json!({
            "players": [
                { "subject": "player-a", "stats": { "kills": 20, "deaths": 10 } },
                { "subject": "player-b", "stats": { "kills": 7, "deaths": 0 } }
            ],
            "roundResults": [
                {
                    "playerStats": [
                        {
                            "subject": "player-a",
                            "damage": [
                                { "headshots": 5, "bodyshots": 10, "legshots": 5 }
                            ]
                        },
                        {
                            "subject": "player-b",
                            "damage": []
                        }
                    ]
                }
            ]
        });

        let (kd_a, hs_a) = extract_kd_hs_from_match_details("player-a", &match_data);
        assert_eq!(kd_a, Some(2.0));
        assert_eq!(hs_a, Some(25));

        let (kd_b, hs_b) = extract_kd_hs_from_match_details("player-b", &match_data);
        assert_eq!(kd_b, Some(7.0));
        assert_eq!(hs_b, None);
    }

    #[test]
    fn parses_hex_colors_cleanly() {
        assert_eq!(parse_hex_color("#FF4655"), Color32::from_rgb(255, 70, 85));
        assert_eq!(parse_hex_color("4C97ED"), Color32::from_rgb(76, 151, 237));
    }

    #[test]
    fn parses_launch_options() {
        let args = vec![
            "vrc.exe".into(),
            "--overlay".into(),
            "--tab".into(),
            "loadouts".into(),
            "--inspect".into(),
            "0".into(),
            "--expand".into(),
            "1".into(),
        ];
        let opts = parse_launch_options(&args);
        assert!(opts.overlay);
        assert_eq!(opts.tab, DashboardTab::Loadouts);
        assert_eq!(opts.inspect_index, Some(0));
        assert_eq!(opts.expand_overlay_index, Some(1));
    }

    #[test]
    fn rebinds_tracked_weapon_locally_without_refetch() {
        let mut snap = crate::ui::tests::test_ingame_snapshot("Vandal");
        assert_eq!(snap.tracked_weapon, "Vandal");
        let before_phantom = snap
            .players
            .iter()
            .filter_map(|p| p.tracked_skin.as_ref().map(|s| s.weapon_name.clone()))
            .collect::<Vec<_>>();
        assert!(before_phantom.iter().all(|w| w == "Vandal"));

        rebind_tracked_weapon(&mut snap, "Phantom");
        assert_eq!(snap.tracked_weapon, "Phantom");
        let after_phantom = snap
            .players
            .iter()
            .filter_map(|p| p.tracked_skin.as_ref().map(|s| s.weapon_name.clone()))
            .collect::<Vec<_>>();
        assert!(!after_phantom.is_empty());
        assert!(after_phantom.iter().all(|w| w == "Phantom"));
    }

    #[test]
    fn computes_stable_menus_fingerprint_regardless_of_order() {
        let a = compute_menus_fingerprint(
            &["Puuid-B".into(), "puuid-a".into(), "puuid-a".into()],
            Some("Competitive"),
        );
        let b =
            compute_menus_fingerprint(&["PUUID-A".into(), "puuid-b".into()], Some("competitive"));
        let c = compute_menus_fingerprint(&["PUUID-A".into(), "puuid-b".into()], Some("unrated"));
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn dpapi_roundtrip_encrypts_and_decrypts_password() {
        let secret = "RiotPass!2026#Taiwan";
        let encrypted = crate::accounts::dpapi::protect_string_b64(secret).unwrap();
        assert_ne!(encrypted, secret);
        assert!(!encrypted.contains(secret));
        let decrypted = crate::accounts::dpapi::unprotect_string_b64(&encrypted).unwrap();
        assert_eq!(decrypted, secret);
    }

    #[test]
    fn vault_serializes_without_plaintext_password() {
        let secret = "TopSecret#9988";
        let enc = crate::accounts::dpapi::protect_string_b64(secret).unwrap();
        let rec = crate::accounts::store::AccountRecord {
            id: "test-1".into(),
            puuid: None,
            alias: "主帳號".into(),
            riot_id: "Kaze#TW1".into(),
            username: "kaze_login".into(),
            password_dpapi_b64: enc,
            region: "AP".into(),
            group: "本帳".into(),
            rank_label: "超凡 2".into(),
            rank_color: "#2DD48F".into(),
            player_card_url: None,
            theme: crate::accounts::store::AccountTheme::Emerald,
            login_mode: crate::accounts::store::LoginMode::SessionFirst,
            session_saved_at: None,
            last_used_at: None,
            is_default: true,
        };
        let vault = crate::accounts::store::AccountVault {
            accounts: vec![rec],
            settings: crate::accounts::store::AutoLoginSettings::default(),
        };
        let serialized = serde_json::to_string(&vault).unwrap();
        assert!(!serialized.contains(secret));
    }

    #[test]
    fn parses_accounts_tab_launch_option() {
        let default_opts = parse_launch_options(&["vrc.exe".into()]);
        assert_eq!(default_opts.tab, DashboardTab::Accounts);
        assert!(!default_opts.explicit_tab);

        let overview_opts =
            parse_launch_options(&["vrc.exe".into(), "--tab".into(), "overview".into()]);
        assert_eq!(overview_opts.tab, DashboardTab::Overview);
        assert!(overview_opts.explicit_tab);

        let args = vec![
            "vrc.exe".into(),
            "--tab".into(),
            "accounts".into(),
        ];
        let opts = parse_launch_options(&args);
        assert_eq!(opts.tab, DashboardTab::Accounts);
        assert!(opts.explicit_tab);
    }

    #[cfg(all(windows, target_pointer_width = "64"))]
    #[test]
    fn win32_input_struct_matches_x64_size() {
        assert_eq!(crate::accounts::autologin::win32_input_struct_size(), 40);
    }

    #[test]
    fn syncs_profile_metadata_to_launched_blank_account_and_matches_by_puuid() {
        use crate::accounts::store::{
            bind_profile_to_account, sync_active_player_metadata, AccountRecord, AccountTheme,
            AccountVault, AutoLoginSettings, LoginMode,
        };
        use crate::models::{LoggedInProfile, RankInfo};

        let make_rec = |id: &str, alias: &str| AccountRecord {
            id: id.into(),
            puuid: None,
            alias: alias.into(),
            riot_id: String::new(),
            username: format!("{id}_user"),
            password_dpapi_b64: String::new(),
            region: "AP".into(),
            group: "小號".into(),
            rank_label: "未定級".into(),
            rank_color: "#7B8A9E".into(),
            player_card_url: None,
            theme: AccountTheme::Crimson,
            login_mode: LoginMode::SessionFirst,
            session_saved_at: None,
            last_used_at: None,
            is_default: false,
        };

        let mut vault = AccountVault {
            accounts: vec![make_rec("acc-1", "帳號一"), make_rec("acc-2", "帳號二")],
            settings: AutoLoginSettings::default(),
        };

        let profile1 = LoggedInProfile {
            puuid: "puuid-111".into(),
            riot_id: "Kaze#TW01".into(),
            rank: RankInfo {
                tier: 18,
                name: "鑽石 1".into(),
                short_name: "D1".into(),
                color: "#B57BFF".into(),
                icon: None,
                rr: 38,
                leaderboard_rank: 0,
                peak_tier: 20,
                peak_name: "鑽石 3".into(),
                peak_color: "#B57BFF".into(),
                peak_icon: None,
                peak_act_label: None,
                win_rate: None,
                games_played: 0,
            },
            player_card_url: None,
        };

        assert!(sync_active_player_metadata(
            &mut vault,
            &profile1,
            Some("acc-2")
        ));
        assert_eq!(vault.accounts[0].puuid, None);
        assert_eq!(vault.accounts[1].puuid.as_deref(), Some("puuid-111"));
        assert_eq!(vault.accounts[1].riot_id, "Kaze#TW01");
        assert_eq!(vault.accounts[1].rank_label, "鑽石 1 · 38 RR");
        assert_eq!(vault.accounts[1].rank_color, "#B57BFF");

        let mut profile_updated = profile1.clone();
        profile_updated.riot_id = "Renamed#TW01".into();
        profile_updated.rank.rr = 64;
        assert!(sync_active_player_metadata(
            &mut vault,
            &profile_updated,
            None
        ));
        assert_eq!(vault.accounts[1].riot_id, "Renamed#TW01");
        assert_eq!(vault.accounts[1].rank_label, "鑽石 1 · 64 RR");

        assert!(bind_profile_to_account(
            &mut vault,
            "acc-1",
            &profile_updated
        ));
        assert_eq!(vault.accounts[0].puuid.as_deref(), Some("puuid-111"));
        assert_eq!(vault.accounts[1].puuid, None);
    }

    #[test]
    fn computes_aspect_preserving_cover_uv_rect() {
        let narrow_dst =
            crate::ui::accounts::cover_uv_rect(egui::vec2(452.0, 128.0), egui::vec2(260.0, 88.0));
        assert!(narrow_dst.min.x > 0.0 && narrow_dst.max.x < 1.0);
        assert!((narrow_dst.min.y - 0.0).abs() < 1e-5 && (narrow_dst.max.y - 1.0).abs() < 1e-5);

        let wide_dst =
            crate::ui::accounts::cover_uv_rect(egui::vec2(452.0, 128.0), egui::vec2(360.0, 88.0));
        assert!((wide_dst.min.x - 0.0).abs() < 1e-5 && (wide_dst.max.x - 1.0).abs() < 1e-5);
        assert!(wide_dst.min.y >= 0.0 && wide_dst.max.y <= 1.0 && wide_dst.height() < 1.0);

        let portrait =
            crate::ui::accounts::cover_uv_rect(egui::vec2(268.0, 640.0), egui::vec2(360.0, 88.0));
        assert!((portrait.min.x - 0.0).abs() < 1e-5 && (portrait.max.x - 1.0).abs() < 1e-5);
        assert!(portrait.min.y >= 0.0 && portrait.max.y <= 1.0 && portrait.height() < 0.2);
    }

    #[test]
    fn find_self_presence_skips_riot_client_entry_without_private() {
        use base64::engine::general_purpose::STANDARD as BASE64;
        use base64::Engine;

        let encoded = BASE64.encode(
            r#"{"isValid":true,"matchPresenceData":{"sessionLoopState":"INGAME"}}"#,
        );
        let presences = vec![
            json!({
                "puuid": "self-puuid-1",
                "product": "riot_client"
            }),
            json!({
                "puuid": "self-puuid-1",
                "product": "valorant",
                "private": encoded
            }),
        ];
        let found = find_self_presence(&presences, "SELF-PUUID-1").unwrap();
        assert_eq!(found.session_state.as_deref(), Some("INGAME"));
    }

    #[test]
    fn rebinds_hide_names_locally_respecting_party_members() {
        let mut snap = crate::ui::tests::test_ingame_snapshot("Vandal");
        snap.players[2].is_incognito = true;

        rebind_hide_names(&mut snap, false);
        assert!(snap.players.iter().all(|p| p.display_name == p.real_name));

        rebind_hide_names(&mut snap, true);
        assert_eq!(snap.players[0].display_name, snap.players[0].real_name);
        assert_eq!(snap.players[1].display_name, snap.players[1].real_name);
        assert_ne!(snap.players[5].display_name, snap.players[5].real_name);
        assert_eq!(snap.players[5].display_name, snap.players[5].agent_name);
    }
}
