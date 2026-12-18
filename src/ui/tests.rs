//! Exercise UI behavior against egui itself, without a desktop, credentials or a network.
use super::dashboard::{
    render_match_banner, render_overview, render_titlebar, DashboardTab, TitlebarAction,
};
use super::overlay::render_overlay;
use super::textures::TextureCache;
use super::theme::{apply_hud_visuals, install_cjk_fonts};
use crate::models::{
    AppSettings, ConnectionDiagnostics, GamePhase, MatchSnapshot, PlayerLoadoutDetail, PlayerRow,
    PlayerStatsDto, RankInfo, WeaponLoadoutItem, WeaponSkinSummary,
};
use egui::{
    vec2, Context, Event, FullOutput, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2,
};
use std::sync::Arc;

pub(crate) fn test_ingame_snapshot(tracked_weapon: &str) -> MatchSnapshot {
    let make_player = |idx: usize| -> PlayerRow {
        let is_ally = idx < 5;
        let team_id = if is_ally { "Blue" } else { "Red" }.to_string();
        let weapons: Vec<WeaponLoadoutItem> = [
            ("Vandal", "步槍", "Premium", "#D1548D"),
            ("Phantom", "步槍", "Exclusive", "#F1B82D"),
            ("Operator", "狙擊槍", "Premium", "#D1548D"),
            ("Sheriff", "手槍", "Select", "#5A9FE2"),
            ("Ghost", "手槍", "Deluxe", "#009587"),
            ("Classic", "手槍", "Standard", "#7B8A9E"),
            ("Spectre", "衝鋒槍", "Premium", "#D1548D"),
            ("Marshal", "狙擊槍", "Deluxe", "#009587"),
            ("Guardian", "步槍", "Ultra", "#EFEB65"),
            ("Melee", "近戰武器", "Exclusive", "#F1B82D"),
        ]
        .into_iter()
        .map(|(name, cat, rar, col)| WeaponLoadoutItem {
            weapon_uuid: format!("{name}-uuid"),
            weapon_name: name.to_string(),
            category: cat.to_string(),
            skin_name: format!("{name} Skin {idx}"),
            rarity_name: rar.to_string(),
            rarity_color: col.to_string(),
            skin_icon: None,
            buddy_name: None,
            buddy_icon: None,
        })
        .collect();
        let tracked_skin = weapons
            .iter()
            .find(|w| w.weapon_name.eq_ignore_ascii_case(tracked_weapon))
            .map(|w| WeaponSkinSummary {
                weapon_name: w.weapon_name.clone(),
                skin_name: w.skin_name.clone(),
                rarity_name: w.rarity_name.clone(),
                rarity_color: w.rarity_color.clone(),
                icon_url: None,
            });
        let party_group_index = if idx < 2 { Some(0) } else { None };
        PlayerRow {
            puuid: format!("test-puuid-{idx}"),
            display_name: format!("Player{idx}#TW1"),
            real_name: format!("Player{idx}#TW1"),
            is_self: idx == 0,
            is_incognito: false,
            team_id,
            agent_id: format!("agent-{idx}"),
            agent_name: if is_ally { "Jett" } else { "Omen" }.to_string(),
            agent_icon: None,
            agent_color: "#9ADEFF".to_string(),
            party_group_index,
            party_color: party_group_index.map(|_| "#E34343".to_string()),
            account_level: 100 + idx as u32,
            rank: RankInfo {
                tier: 15,
                name: "Platinum 1".to_string(),
                short_name: "Plat 1".to_string(),
                color: "#22C1D6".to_string(),
                icon: None,
                rr: 50,
                leaderboard_rank: 0,
                peak_tier: 18,
                peak_name: "Diamond 1".to_string(),
                peak_color: "#D864C7".to_string(),
                peak_icon: None,
                peak_act_label: Some("E8 A1".to_string()),
                win_rate: Some(52),
                games_played: 30,
            },
            stats: PlayerStatsDto {
                kd: Some(1.15),
                hs_percent: Some(24),
                rr_earned: if is_ally { Some(22) } else { Some(-14) },
                afk_penalty: None,
            },
            tracked_skin,
            loadout: Some(PlayerLoadoutDetail {
                weapons,
                sprays: Vec::new(),
                player_card_url: None,
                title: None,
            }),
        }
    };

    MatchSnapshot {
        phase: GamePhase::Ingame,
        map_name: "Ascent".to_string(),
        map_splash: None,
        queue_name: "Competitive".to_string(),
        server_name: Some("HongKong".to_string()),
        ally_score: Some(7),
        enemy_score: Some(5),
        tracked_weapon: tracked_weapon.to_string(),
        ally_avg_rank: Some("Plat 1".to_string()),
        enemy_avg_rank: Some("Plat 1".to_string()),
        players: (0..10).map(make_player).collect(),
        logged_in_profile: None,
        updated_at: 0,
        diagnostics: ConnectionDiagnostics::default(),
    }
}

pub(super) fn frame(
    ctx: &Context,
    size: Vec2,
    events: Vec<Event>,
    render: impl FnMut(&Context),
) -> FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        events,
        ..Default::default()
    };
    ctx.run(input, render)
}

pub(super) fn label(output: &FullOutput, label: &str) -> Rect {
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let rect = Rect::from_min_size(t.pos, t.galley.size());
                assert!(
                    shape.clip_rect.contains_rect(rect),
                    "clipped {label}: {rect:?} in {:?}",
                    shape.clip_rect
                );
                Some(rect)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {label}"))
}

pub(super) fn click(pos: Pos2) -> Vec<Event> {
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    vec![Event::PointerMoved(pos), button(true), button(false)]
}

fn fixture() -> (Context, MatchSnapshot, TextureCache) {
    let ctx = Context::default();
    install_cjk_fonts(&ctx);
    apply_hud_visuals(&ctx, 0.86);
    let mut snap = test_ingame_snapshot("Vandal");
    snap.map_splash = None;
    for p in &mut snap.players {
        p.rank.icon = None;
        p.rank.peak_icon = None;
        p.agent_icon = None;
    }
    let textures = TextureCache::new(Arc::new(
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap(),
    ));
    (ctx, snap, textures)
}
#[test]
fn overview_fits_both_teams_and_honors_clicks() {
    let (ctx, mut snap, mut textures) = fixture();
    snap.players[3].display_name = "超長的玩家名稱測試".repeat(10);
    let mut settings = AppSettings::default();
    let mut weapon = "Vandal".to_string();
    for size in [
        vec2(1220.0, 780.0),
        vec2(920.0, 580.0),
        super::app::DASHBOARD_MIN_SIZE.into(),
    ] {
        let mut selected = None;
        let mut show = |ctx: &Context| {
            egui::CentralPanel::default()
                .frame(egui::Frame::none())
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let action = render_titlebar(
                        ui,
                        &snap,
                        DashboardTab::Overview,
                        false,
                        false,
                        0,
                        &mut settings,
                        true,
                    );
                    assert!(matches!(action, TitlebarAction::None));
                    egui::Frame::none()
                        .inner_margin(if size.y < 650.0 {
                            vec2(18.0, 10.0)
                        } else {
                            vec2(28.0, 20.0)
                        })
                        .show(ui, |ui| {
                            let body = ui.available_height();
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                let start = ui.next_widget_position().y;
                                render_match_banner(
                                    ui,
                                    &snap,
                                    &mut weapon,
                                    &mut settings.detailed_rows,
                                    &mut textures,
                                    settings.ui_opacity,
                                );
                                ui.add_space(6.0);
                                let room = body - (ui.next_widget_position().y - start);
                                if let Some(player) =
                                    render_overview(ui, &snap, &mut textures, &settings, room)
                                {
                                    selected = Some(player.puuid.clone());
                                }
                            });
                        });
                });
        };
        let output = frame(&ctx, size, vec![], &mut show);
        for p in &snap.players {
            let id = label(&output, &p.display_name);
            if size.x >= 920.0 {
                let skin = label(&output, &p.tracked_skin.as_ref().unwrap().skin_name);
                assert!(id.right() < skin.left() && skin.right() < size.x);
            }
            assert!(id.bottom() < size.y);
        }
        let rr = label(&output, "+22");
        let peak = label(&output, "歷史最高牌位");
        assert!(rr.right() < peak.left());
        assert!(label(&output, "−14").left() < peak.left());
        label(&output, "E8 A1");
        let last = &snap.players[9];
        let pos = label(&output, &last.display_name).center();
        frame(&ctx, size, click(pos), &mut show);
        assert_eq!(selected.as_ref(), Some(&last.puuid));
    }
}

#[test]
fn loadout_gallery_keeps_filters_visible_and_returns_to_top() {
    let (ctx, snapshot, mut textures) = fixture();
    let size = vec2(760.0, 480.0);
    let mut player = String::new();
    let mut category = "全部".to_owned();
    let mut show = |ctx: &Context| {
        egui::CentralPanel::default().show(ctx, |ui| {
            super::loadout::render_loadout_viewer(
                ui,
                ctx,
                &snapshot.players,
                &mut player,
                &mut category,
                &mut textures,
                0.86,
            );
        });
    };
    let empty = Vec::new;
    let initial = frame(&ctx, size, empty(), &mut show);
    let filter = label(&initial, "全部");
    let bottom_skin = &snapshot.players[0]
        .loadout
        .as_ref()
        .unwrap()
        .weapons
        .last()
        .unwrap()
        .skin_name;
    frame(
        &ctx,
        size,
        vec![
            Event::PointerMoved(egui::pos2(400.0, 420.0)),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -1400.0),
                modifiers: Modifiers::NONE,
            },
        ],
        &mut show,
    );
    let scrolled = frame(&ctx, size, empty(), &mut show);
    assert_eq!(filter, label(&scrolled, "全部"));
    assert!(label(&scrolled, bottom_skin).top() > filter.bottom());

    let back = label(&scrolled, "回到頂端");
    frame(&ctx, size, click(back.center()), &mut show);
    let reset = frame(&ctx, size, empty(), &mut show);
    assert_eq!(filter, label(&reset, "全部"));
    label(
        &reset,
        &snapshot.players[0].loadout.as_ref().unwrap().weapons[0].skin_name,
    );
}

#[test]
fn overlay_all_players_fit_and_expand_on_demand() {
    let (ctx, snap, mut textures) = fixture();
    let size = vec2(460.0, 580.0);
    let mut expanded = None;
    let mut show = |ctx: &Context| {
        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                render_overlay(
                    ui,
                    &snap,
                    &mut AppSettings::default(),
                    true,
                    false,
                    0,
                    &mut expanded,
                    &mut textures,
                );
            });
    };
    let output = frame(&ctx, size, vec![], &mut show);
    for p in &snap.players {
        assert!(label(&output, &p.display_name).bottom() < size.y);
    }
    let pos = label(&output, &snap.players[0].display_name).center();
    frame(&ctx, size, click(pos), &mut show);
    let output = frame(&ctx, size, vec![], &mut show);
    let skin = snap.players[0].tracked_skin.as_ref().unwrap();
    label(
        &output,
        &format!("{}   /   {}", skin.weapon_name, skin.skin_name),
    );
    frame(&ctx, size, click(pos), &mut show);
    assert!(expanded.is_none());
}

#[test]
fn passthrough_requires_an_available_hotkey() {
    for registered in [false, true] {
        let ctx = Context::default();
        let mut settings = AppSettings::default();
        let size = vec2(380.0, 360.0);
        let mut show = |ctx: &Context| {
            egui::CentralPanel::default()
                .frame(egui::Frame::none())
                .show(ctx, |ui| {
                    super::dashboard::settings_button(ui, &mut settings, true, registered);
                });
        };
        frame(&ctx, size, vec![], &mut show);
        frame(&ctx, size, click(egui::pos2(15.0, 15.0)), &mut show);
        frame(&ctx, size, vec![], &mut show);
        let output = frame(&ctx, size, vec![], &mut show);
        let target = label(&output, "啟用滑鼠穿透");
        frame(&ctx, size, click(target.center()), &mut show);
        assert_eq!(settings.click_through, registered);
    }
}
