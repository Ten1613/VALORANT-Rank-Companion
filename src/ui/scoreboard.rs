use super::icons::draw_rank_hex;
use super::textures::TextureCache;
use super::theme::{
    glass_hover_fill, glass_panel_fill, hs_color, parse_hex_color, wr_color, ALLY_COLOR,
    DANGER_COLOR, ENEMY_COLOR, GLASS_BORDER, GLASS_DIVIDER, SELF_COLOR, SUCCESS_COLOR, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::models::{GamePhase, MatchSnapshot, PlayerRow};
use egui::{
    pos2,
    text::{LayoutJob, TextWrapping},
    vec2, Align, Color32, FontId, Painter, Rect, Rounding, Sense, Stroke, Ui, Vec2,
};

pub(super) fn phase_status(snapshot: &MatchSnapshot) -> (Color32, &'static str) {
    match snapshot.phase {
        GamePhase::Disconnected => (TEXT_MUTED, "等待連線"),
        GamePhase::Menus => (ALLY_COLOR, "大廳中"),
        GamePhase::Pregame => (SELF_COLOR, "選角中"),
        GamePhase::Ingame => (SUCCESS_COLOR, "對戰中"),
    }
}

// The same rectangles position headers, text and hit targets. A long ID, translated
// skin name or a texture arriving late must never push the next cell sideways.
pub(super) fn text(
    painter: &Painter,
    rect: Rect,
    align: Align,
    label: impl Into<String>,
    size: f32,
    color: Color32,
) -> f32 {
    text_with_font(
        painter,
        rect,
        align,
        label,
        FontId::proportional(size),
        color,
    )
}

fn text_with_font(
    painter: &Painter,
    rect: Rect,
    align: Align,
    label: impl Into<String>,
    font: FontId,
    color: Color32,
) -> f32 {
    if rect.width() <= 0.0 {
        return 0.0;
    }
    let mut job = LayoutJob::simple_singleline(label.into(), font, color);
    job.wrap = TextWrapping::truncate_at_width(rect.width());
    let galley = painter.layout_job(job);
    let width = galley.size().x;
    let x = match align {
        Align::Min => rect.left(),
        Align::Center => rect.center().x - width / 2.0,
        Align::Max => rect.right() - width,
    };
    painter.galley(
        pos2(x, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    width
}

pub(super) fn span(row: Rect, x: f32, width: f32) -> Rect {
    Rect::from_min_size(pos2(x, row.top()), vec2(width, row.height()))
}

fn icon(ui: &Ui, textures: &mut TextureCache, url: Option<&str>, rect: Rect) -> bool {
    if let Some(tex) = url.and_then(|url| textures.get_or_fetch(ui.ctx(), url)) {
        egui::Image::new(tex).rounding(4.0).paint_at(ui, rect);
        true
    } else {
        false
    }
}

#[derive(Clone, Copy)]
pub(super) enum LayoutMode {
    Dashboard {
        detailed: bool,
        show_skin_icons: bool,
    },
    Overlay { font_adjust: i32 },
}

impl LayoutMode {
    fn overlay(self) -> bool {
        matches!(self, Self::Overlay { .. })
    }
    fn detailed(self) -> bool {
        matches!(self, Self::Dashboard { detailed: true, .. })
    }
    fn show_skin_icons(self) -> bool {
        matches!(
            self,
            Self::Dashboard {
                show_skin_icons: true,
                ..
            }
        )
    }
    fn font(self) -> f32 {
        match self {
            Self::Overlay { font_adjust } => 12.0 + font_adjust as f32,
            Self::Dashboard { detailed, .. } => {
                if detailed {
                    13.0
                } else {
                    12.0
                }
            }
        }
    }
    fn header(self) -> f32 {
        if self.overlay() {
            29.0
        } else {
            22.0
        }
    }
    fn row_height(self, available: f32) -> f32 {
        match self {
            Self::Overlay { .. } => (self.font() * 2.0 + 21.0).max(43.0),
            Self::Dashboard { detailed: true, .. } => 64.0,
            Self::Dashboard { detailed: false, .. } => {
                // Leave room for both team headers, the gap and rounding on fractional DPI.
                ((available - 2.0 * self.header() - 35.0) / 10.0)
                    .floor()
                    .clamp(22.0, 36.0)
            }
        }
    }
}

struct Columns {
    player: Rect,
    rank: Rect,
    rr: Rect,
    peak: Rect,
    wins: Rect,
    hs: Rect,
    kd: Rect,
    skin: Rect,
}

const NARROW_TABLE_WIDTH: f32 = 790.0;

impl Columns {
    fn new(row: Rect, mode: LayoutMode) -> Self {
        let overlay = mode.overlay();
        let w = row.width();
        // In the narrow HUD, rank and numbers keep a readable minimum.
        // On desktop let player, rank and loadout columns share the extra space.
        let widths = if overlay {
            let stat = (w * 0.115).clamp(43.0, 68.0);
            let rank = (w * 0.235).clamp(87.0, 145.0);
            [w - 3.0 * stat - rank, rank, 0.0, 0.0, stat, stat, stat]
        } else if w < NARROW_TABLE_WIDTH {
            // Keep a full name and the rank glyphs readable on the smallest dashboard.
            // The tracked skin is still available on hover and in the player drawer.
            [
                w * 0.26,
                w * 0.20,
                w * 0.086,
                w * 0.225,
                w * 0.077,
                w * 0.077,
                w * 0.075,
            ]
        } else {
            [
                w * 0.205,
                w * 0.155,
                w * 0.07,
                w * 0.165,
                w * 0.065,
                w * 0.065,
                w * 0.065,
            ]
        };
        let mut x = row.left();
        let [player, rank, rr, peak, wins, hs, kd] = widths.map(|width| {
            let cell = span(row, x, width);
            x += width;
            cell
        });
        Self {
            player,
            rank,
            rr,
            peak,
            wins,
            hs,
            kd,
            skin: span(
                row,
                x,
                if !overlay && w >= NARROW_TABLE_WIDTH {
                    (row.right() - x).max(0.0)
                } else {
                    0.0
                },
            ),
        }
    }
}

fn header(ui: &Ui, row: Rect, mode: LayoutMode, title: &str, color: Color32) {
    let p = ui.painter();
    let cols = Columns::new(row.shrink2(vec2(8.0, 0.0)), mode);
    let size = if mode.overlay() { 11.0 } else { 12.0 };
    let rounding = Rounding {
        nw: 8.0,
        ne: 8.0,
        ..Default::default()
    };
    p.rect_filled(row, rounding, color.gamma_multiply(0.08));
    let mark = Rect::from_center_size(pos2(row.left() + 4.0, row.center().y), vec2(3.0, 14.0));
    p.rect_filled(mark, 1.0, color);
    let mut team_cell = cols.player;
    team_cell.min.x += 14.0;
    team_cell.max.x -= 8.0;
    text(p, team_cell, Align::Min, title, size + 1.5, color);
    text(
        p,
        cols.rank,
        Align::Min,
        if mode.overlay() {
            "段位"
        } else {
            "目前段位 / RR"
        },
        size,
        TEXT_SECONDARY,
    );
    for (cell, name) in [
        (cols.wins, "勝率"),
        (cols.hs, if mode.overlay() { "HS%" } else { "爆頭率" }),
        (cols.kd, "K/D"),
    ] {
        text(p, cell, Align::Center, name, size, TEXT_SECONDARY);
    }
}

fn number_cell(mut cell: Rect) -> Rect {
    cell.max.x -= 12.0;
    cell
}

fn desktop_header(ui: &Ui, row: Rect, mode: LayoutMode, weapon: &str) {
    let p = ui.painter();
    let cols = Columns::new(row.shrink2(vec2(8.0, 0.0)), mode);
    p.rect_filled(row, 0.0, Color32::from_rgb(27, 27, 31));
    p.hline(
        row.x_range(),
        row.bottom(),
        Stroke::new(1.0_f32, GLASS_DIVIDER),
    );
    for (cell, label) in [
        (cols.player, "玩家"),
        (cols.rank, "目前牌位"),
        (cols.peak, "歷史最高牌位"),
    ] {
        text(
            p,
            cell.translate(vec2(4.0, 0.0)),
            Align::Min,
            label,
            11.5,
            TEXT_MUTED,
        );
    }
    for (cell, label) in [(cols.wins, "勝率"), (cols.hs, "爆頭率"), (cols.kd, "K/D")] {
        text(p, number_cell(cell), Align::Max, label, 11.5, TEXT_MUTED);
    }
    let rr = number_cell(cols.rr);
    text(
        p,
        rr.translate(vec2(0.0, -6.0)),
        Align::Max,
        "RR",
        11.0,
        TEXT_SECONDARY,
    );
    text(
        p,
        rr.translate(vec2(0.0, 7.0)),
        Align::Max,
        "上一場",
        10.0,
        TEXT_MUTED,
    );
    if cols.skin.width() > 0.0 {
        text(
            p,
            cols.skin.shrink2(vec2(10.0, 0.0)),
            Align::Min,
            format!("{weapon} 造型"),
            11.5,
            TEXT_MUTED,
        );
    }
}

fn desktop_team(ui: &Ui, row: Rect, title: &str, color: Color32) {
    let p = ui.painter();
    p.rect_filled(row, 0.0, color.gamma_multiply(0.10));
    p.rect_filled(
        Rect::from_center_size(row.left_center() + vec2(6.0, 0.0), vec2(3.0, 10.0)),
        1.0,
        color,
    );
    text(
        p,
        span(row, row.left() + 16.0, row.width() - 16.0),
        Align::Min,
        title,
        12.0,
        color,
    );
}

// These two baselines are shared by RR and the historical rank.
const PRIMARY_LINE_Y: f32 = -5.5;
const SECONDARY_LINE_Y: f32 = 6.0;
const METADATA_SIZE: f32 = 10.0;

fn stat_text(painter: &Painter, rect: Rect, label: impl Into<String>, size: f32, color: Color32) {
    text_with_font(
        painter,
        rect,
        Align::Max,
        label,
        FontId::monospace(size),
        color,
    );
}

fn last_match_rr(painter: &Painter, cell: Rect, player: &PlayerRow) {
    let cell = number_cell(cell);
    let current = if player.rank.tier >= 3 {
        player.rank.rr.to_string()
    } else {
        "—".into()
    };
    stat_text(
        painter,
        cell.translate(vec2(0.0, PRIMARY_LINE_Y)),
        current,
        12.0,
        TEXT_PRIMARY,
    );

    let (change, color) = match player.stats.rr_earned {
        Some(delta) if delta > 0 => (format!("+{delta}"), SUCCESS_COLOR),
        Some(delta) if delta < 0 => (format!("−{}", delta.unsigned_abs()), DANGER_COLOR),
        Some(_) => ("0".into(), TEXT_MUTED),
        None => ("—".into(), TEXT_MUTED),
    };
    stat_text(
        painter,
        cell.translate(vec2(0.0, SECONDARY_LINE_Y)),
        change,
        METADATA_SIZE,
        color,
    );
}

fn identity(
    ui: &Ui,
    textures: &mut TextureCache,
    cell: Rect,
    player: &PlayerRow,
    mode: LayoutMode,
) {
    let painter = ui.painter();
    let size = mode.font();
    let overlay = mode.overlay();
    let side = if overlay {
        25.0
    } else {
        (cell.height() - 8.0).min(38.0)
    };
    let portrait = Rect::from_center_size(
        pos2(cell.left() + side * 0.5 + 4.0, cell.center().y),
        Vec2::splat(side),
    );
    painter.rect_filled(
        portrait,
        5.0,
        parse_hex_color(&player.agent_color).gamma_multiply(0.12),
    );
    if !icon(ui, textures, player.agent_icon.as_deref(), portrait) {
        let initial = player.agent_name.chars().next().unwrap_or('—');
        text(
            painter,
            portrait,
            Align::Center,
            initial.to_string(),
            size,
            TEXT_SECONDARY,
        );
    }
    let mut body = cell;
    body.min.x = portrait.right() + if overlay { 6.0 } else { 10.0 };
    body.max.x -= if overlay { 4.0 } else { 12.0 };
    let show_agent =
        overlay || mode.detailed() || (cell.height() >= 28.0 && player.party_group_index.is_some());
    let top = body.translate(vec2(0.0, if show_agent { -7.0 } else { 0.0 }));
    let bottom = body.translate(vec2(0.0, 7.0));
    text_with_font(
        painter,
        top,
        Align::Min,
        &player.display_name,
        if overlay {
            FontId::proportional(size)
        } else {
            super::theme::scoreboard_name_font(size)
        },
        TEXT_PRIMARY,
    );
    if !show_agent {
        return;
    }
    let mut agent = bottom;
    if player.party_group_index.is_some() {
        agent.max.x -= 29.0;
    }
    let width = text(
        painter,
        agent,
        Align::Min,
        &player.agent_name,
        (size - 2.0).max(10.5),
        TEXT_MUTED,
    );
    if let Some(group) = player.party_group_index {
        let col = player
            .party_color
            .as_deref()
            .map(parse_hex_color)
            .unwrap_or(TEXT_SECONDARY);
        let bar = Rect::from_center_size(
            pos2(agent.left() + width + 7.0, agent.center().y),
            vec2(2.0, 10.0),
        );
        painter.rect_filled(bar, 1.0, col);
        text(
            painter,
            span(bottom, bar.right() + 3.0, 20.0),
            Align::Min,
            format!("P{}", group + 1),
            10.0,
            TEXT_SECONDARY,
        );
    }
}

fn rank_cell(
    ui: &Ui,
    textures: &mut TextureCache,
    cell: Rect,
    player: &PlayerRow,
    mode: LayoutMode,
    peak: bool,
) {
    let painter = ui.painter();
    let rank = &player.rank;
    let overlay = mode.overlay();
    let side = 21.0;
    if peak && rank.peak_tier < 3 {
        text(
            painter,
            cell.translate(vec2(4.0, 0.0)),
            Align::Min,
            "—",
            13.0,
            TEXT_MUTED,
        );
        return;
    }
    let (url, color) = if peak {
        (rank.peak_icon.as_deref(), parse_hex_color(&rank.peak_color))
    } else {
        (rank.icon.as_deref(), parse_hex_color(&rank.color))
    };
    let badge = Rect::from_center_size(
        pos2(cell.left() + side * 0.5, cell.center().y),
        Vec2::splat(side),
    );
    if !icon(ui, textures, url, badge) {
        draw_rank_hex(painter, badge.center(), side, color);
    }
    let mut body = cell;
    body.min.x = badge.right() + if overlay { 4.0 } else { 8.0 };
    body.max.x -= if overlay { 2.0 } else { 6.0 };
    let lines = if peak {
        rank.peak_act_label.is_some()
    } else {
        overlay && rank.tier >= 3
    };
    let top = body.translate(vec2(0.0, if lines { PRIMARY_LINE_Y } else { 0.0 }));
    let bottom = body.translate(vec2(0.0, SECONDARY_LINE_Y));
    if peak {
        text(
            painter,
            top,
            Align::Min,
            &rank.peak_name,
            11.5,
            TEXT_SECONDARY,
        );
        if let Some(act) = &rank.peak_act_label {
            text(painter, bottom, Align::Min, act, METADATA_SIZE, TEXT_MUTED);
        }
        return;
    }

    let name = if overlay {
        &rank.short_name
    } else {
        &rank.name
    };
    let rank_label = if mode.detailed() && rank.leaderboard_rank > 0 {
        format!("{name}  #{}", rank.leaderboard_rank)
    } else {
        name.clone()
    };
    let rank_color = if overlay {
        color.lerp_to_gamma(TEXT_PRIMARY, 0.22)
    } else {
        TEXT_PRIMARY
    };
    text(
        painter,
        top,
        Align::Min,
        rank_label,
        mode.font(),
        rank_color,
    );
    if !lines {
        return;
    }
    text(
        painter,
        bottom,
        Align::Min,
        format!("{} RR", rank.rr),
        (mode.font() - 2.0).max(10.5),
        TEXT_SECONDARY,
    );
}

fn stats(painter: &Painter, cols: &Columns, player: &PlayerRow, mode: LayoutMode) {
    let size = mode.font();
    for (cell, stat, color, show_games) in [
        (
            cols.wins,
            player.rank.win_rate,
            wr_color as fn(u32) -> Color32,
            mode.detailed(),
        ),
        (cols.hs, player.stats.hs_percent, hs_color, false),
    ] {
        if let Some(value) = stat {
            let games = show_games && player.rank.games_played > 0;
            let y = if games { -8.0 } else { 0.0 };
            let (cell, align) = if mode.overlay() {
                (cell, Align::Center)
            } else {
                (number_cell(cell), Align::Max)
            };
            let value_cell = cell.translate(vec2(0.0, y));
            if mode.overlay() {
                text(
                    painter,
                    value_cell,
                    align,
                    format!("{value}%"),
                    size,
                    color(value),
                );
            } else {
                stat_text(painter, value_cell, format!("{value}%"), size, TEXT_PRIMARY);
            }
            if games {
                text(
                    painter,
                    cell.translate(vec2(0.0, 9.0)),
                    align,
                    format!("{} 場", player.rank.games_played),
                    11.0,
                    TEXT_MUTED,
                );
            }
        } else if mode.overlay() {
            text(painter, cell, Align::Center, "—", size, TEXT_MUTED);
        } else {
            stat_text(painter, number_cell(cell), "—", size, TEXT_MUTED);
        }
    }
    let (kd, color) = match player.stats.kd {
        Some(kd) => (
            format!("{kd:.2}"),
            if kd >= 1.2 {
                SUCCESS_COLOR
            } else if kd < 0.8 {
                DANGER_COLOR
            } else {
                TEXT_PRIMARY
            },
        ),
        None => ("—".to_owned(), TEXT_MUTED),
    };
    if mode.overlay() {
        text(painter, cols.kd, Align::Center, kd, size, color);
    } else {
        stat_text(painter, number_cell(cols.kd), kd, size, TEXT_SECONDARY);
    }
}

fn skin_cell(
    ui: &Ui,
    textures: &mut TextureCache,
    mut cell: Rect,
    player: &PlayerRow,
    detailed: bool,
    show_skin_icons: bool,
) {
    let painter = ui.painter();
    cell.min.x += 12.0;
    cell.max.x -= 12.0;
    let Some(skin) = &player.tracked_skin else {
        text(painter, cell, Align::Min, "—", 13.0, TEXT_MUTED);
        return;
    };

    if show_skin_icons {
        if let Some(tex) = skin
            .icon_url
            .as_deref()
            .and_then(|url| textures.get_or_fetch(ui.ctx(), url))
        {
            let bar = Rect::from_center_size(
                pos2(cell.left() + 1.5, cell.center().y),
                vec2(2.5, (cell.height() - 16.0).clamp(12.0, 22.0)),
            );
            painter.rect_filled(bar, 1.5, parse_hex_color(&skin.rarity_color));

            let tex_sz = tex.size_vec2();
            if tex_sz.x > 0.0 && tex_sz.y > 0.0 {
                let max_w = (cell.width() - 28.0).max(24.0);
                let max_h = (cell.height() - 8.0).clamp(16.0, 26.0);
                let scale = (max_w / tex_sz.x).min(max_h / tex_sz.y);
                let draw_size = tex_sz * scale;
                let img_rect = Rect::from_min_size(
                    pos2(bar.right() + 8.0, cell.center().y - draw_size.y * 0.5),
                    draw_size,
                );
                painter.image(
                    tex.id(),
                    img_rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                return;
            }
        }
    }

    let name = if detailed {
        cell.translate(vec2(0.0, -8.0))
    } else {
        cell
    };
    text(
        painter,
        name,
        Align::Min,
        &skin.skin_name,
        11.5,
        TEXT_PRIMARY,
    );
    if detailed {
        text(
            painter,
            cell.translate(vec2(0.0, 10.0)),
            Align::Min,
            &skin.rarity_name,
            11.5,
            TEXT_MUTED,
        );
    }
}

fn expanded_skins(ui: &mut Ui, player: &PlayerRow) {
    egui::Frame::none()
        .fill(Color32::from_black_alpha(65))
        .inner_margin(vec2(14.0, 8.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
            if let Some(skin) = &player.tracked_skin {
                ui.label(
                    egui::RichText::new(format!("{}   /   {}", skin.weapon_name, skin.skin_name))
                        .size(12.5)
                        .color(TEXT_PRIMARY),
                );
            }
            let Some(loadout) = &player.loadout else {
                if player.tracked_skin.is_none() {
                    ui.label("尚無造型資料");
                }
                return;
            };
            if loadout.weapons.is_empty() && player.tracked_skin.is_none() {
                ui.label("尚無造型資料");
            }
            for pair in loadout.weapons.chunks(2) {
                let (line, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 17.0), Sense::hover());
                let width = line.width() / 2.0;
                for (i, item) in pair.iter().enumerate() {
                    let cell = span(line, line.left() + i as f32 * width, width - 5.0);
                    ui.painter().circle_filled(
                        pos2(cell.left() + 3.0, cell.center().y),
                        2.5,
                        parse_hex_color(&item.rarity_color),
                    );
                    text(
                        ui.painter(),
                        span(cell, cell.left() + 11.0, cell.width() - 11.0),
                        Align::Min,
                        &item.skin_name,
                        11.5,
                        TEXT_SECONDARY,
                    );
                    ui.interact(
                        cell,
                        ui.id().with((&player.puuid, &item.weapon_uuid)),
                        Sense::hover(),
                    )
                    .on_hover_text(format!("{} · {}", item.weapon_name, item.skin_name));
                }
            }
        });
}

pub(super) fn render_scoreboard<'a>(
    ui: &mut Ui,
    snapshot: &'a MatchSnapshot,
    mode: LayoutMode,
    expanded: Option<&str>,
    textures: &mut TextureCache,
    opacity: f32,
    available: f32,
) -> Option<&'a PlayerRow> {
    let own = snapshot
        .players
        .iter()
        .find(|p| p.is_self)
        .map(|p| p.team_id.as_str())
        .unwrap_or("Blue");
    let (allies, enemies): (Vec<_>, Vec<_>) =
        snapshot.players.iter().partition(|p| p.team_id == own);
    let ally_title = if snapshot.phase == GamePhase::Menus {
        "目前組隊"
    } else {
        "我方隊伍"
    };
    let has_allies = !allies.is_empty();
    let height = mode.row_height(available);
    let mut clicked = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        if !mode.overlay() {
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 29.0), Sense::hover());
            desktop_header(ui, row, mode, &snapshot.tracked_weapon);
        }
        for (players, title, color, average) in [
            (allies, ally_title, ALLY_COLOR, &snapshot.ally_avg_rank),
            (enemies, "敵方隊伍", ENEMY_COLOR, &snapshot.enemy_avg_rank),
        ] {
            if players.is_empty() {
                continue;
            }
            if color == ENEMY_COLOR && has_allies {
                ui.add_space(if mode.overlay() { 7.0 } else { 4.0 });
            }
            let label = match average {
                Some(avg) if mode.overlay() => {
                    let team = if color == ALLY_COLOR {
                        "我方"
                    } else {
                        "敵方"
                    };
                    let rank = if ui.available_width() < 405.0 {
                        crate::riot::constants::RANK_TABLE
                            .iter()
                            .find(|t| t.name == avg)
                            .map_or(avg.as_str(), |t| t.short_name)
                    } else {
                        avg.as_str()
                    };
                    format!("{team} · {rank}")
                }
                _ if mode.overlay() => format!("{title}   {}", players.len()),
                _ => title.to_owned(),
            };
            egui::Frame::none()
                .fill(if mode.overlay() {
                    glass_panel_fill(opacity)
                } else {
                    Color32::TRANSPARENT
                })
                .rounding(if mode.overlay() { 8.0 } else { 0.0 })
                .stroke(if mode.overlay() {
                    Stroke::new(1.0_f32, GLASS_BORDER)
                } else {
                    Stroke::NONE
                })
                .show(ui, |ui| {
                    let (r, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), mode.header()),
                        Sense::hover(),
                    );
                    if mode.overlay() {
                        header(ui, r, mode, &label, color);
                    } else {
                        desktop_team(ui, r, &label, color);
                    }
                    for player in players {
                        let (row, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), height),
                            Sense::hover(),
                        );
                        let resp = ui
                            .interact(row, ui.id().with(("player", &player.puuid)), Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        resp.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                true,
                                format!("{} · 檢視造型", player.display_name),
                            )
                        });
                        if resp.clicked() {
                            clicked = Some(player);
                        }
                        let open = expanded == Some(player.puuid.as_str());
                        if ui.is_rect_visible(row) {
                            let p = ui.painter();
                            let hover = ui.ctx().animate_bool_with_time(
                                resp.id.with("hover"),
                                resp.hovered() || resp.has_focus() || open,
                                0.09,
                            );
                            if hover > 0.0 {
                                p.rect_filled(
                                    row,
                                    4.0,
                                    glass_hover_fill(opacity).gamma_multiply(hover),
                                );
                            }
                            if player.is_self {
                                p.rect_filled(row, 0.0, ALLY_COLOR.gamma_multiply(0.12));
                                p.rect_filled(
                                    span(row, row.left(), 3.0).shrink2(vec2(0.0, 3.0)),
                                    2.0,
                                    ALLY_COLOR,
                                );
                            }
                            p.line_segment(
                                [row.left_top(), row.right_top()],
                                Stroke::new(1.0_f32, GLASS_DIVIDER),
                            );
                            if resp.has_focus() {
                                p.rect_stroke(row.shrink(1.0), 3.0, Stroke::new(1.0_f32, color));
                            }
                            let cells = Columns::new(row.shrink2(vec2(8.0, 0.0)), mode);
                            identity(ui, textures, cells.player, player, mode);
                            rank_cell(ui, textures, cells.rank, player, mode, false);
                            stats(p, &cells, player, mode);
                            if !mode.overlay() {
                                p.line_segment(
                                    [
                                        cells.peak.left_top() - vec2(3.0, 0.0),
                                        cells.peak.left_bottom() - vec2(3.0, 0.0),
                                    ],
                                    Stroke::new(1.0_f32, GLASS_DIVIDER),
                                );
                                last_match_rr(p, cells.rr, player);
                                rank_cell(ui, textures, cells.peak, player, mode, true);
                                if cells.skin.width() > 0.0 {
                                    skin_cell(
                                        ui,
                                        textures,
                                        cells.skin,
                                        player,
                                        mode.detailed(),
                                        mode.show_skin_icons(),
                                    );
                                }
                                if resp.hovered() && cells.skin.width() > 0.0 {
                                    let c = pos2(row.right() - 13.0, row.center().y);
                                    p.add(egui::Shape::line(
                                        vec![
                                            c + vec2(-2.0, -4.0),
                                            c + vec2(2.0, 0.0),
                                            c + vec2(-2.0, 4.0),
                                        ],
                                        Stroke::new(1.5_f32, TEXT_SECONDARY),
                                    ));
                                }
                            }
                            resp.on_hover_ui(|ui| {
                                ui.strong(&player.display_name);
                                ui.label(format!(
                                    "{}   ·   {}   ·   Lv.{}",
                                    player.agent_name, player.rank.name, player.account_level
                                ));
                                if !mode.overlay() {
                                    if player.rank.leaderboard_rank > 0 {
                                        ui.label(format!(
                                            "排行榜 #{}",
                                            player.rank.leaderboard_rank
                                        ));
                                    }
                                    if let Some(skin) = &player.tracked_skin {
                                        ui.label(&skin.skin_name);
                                    }
                                }
                                ui.weak(if open {
                                    "點擊收合造型"
                                } else {
                                    "點擊檢視武器造型"
                                });
                            });
                        }
                        if open {
                            expanded_skins(ui, player);
                        }
                    }
                });
        }
    });
    clicked
}
