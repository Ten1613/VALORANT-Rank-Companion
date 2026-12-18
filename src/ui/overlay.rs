use super::dashboard::{settings_button, tool_button};
use super::icons::{draw_pin, draw_refresh};
use super::scoreboard::{phase_status, render_scoreboard, text, LayoutMode};
use super::textures::TextureCache;
use super::theme::{ALLY_COLOR, GLASS_DIVIDER, SELF_COLOR, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::models::{AppSettings, MatchSnapshot};
use egui::{vec2, Align, Color32, Frame, Layout, RichText, Rounding, Sense, Stroke, Ui};

pub enum OverlayAction {
    None,
    ToggleAlwaysOnTop,
    Refresh,
    ExpandDashboard,
}

pub fn render_overlay(
    ui: &mut Ui,
    snapshot: &MatchSnapshot,
    settings: &mut AppSettings,
    hotkey_ready: bool,
    refreshing: bool,
    refresh_cooldown_secs: u64,
    expanded_puuid: &mut Option<String>,
    textures: &mut TextureCache,
) -> OverlayAction {
    let mut action = OverlayAction::None;
    ui.spacing_mut().item_spacing.y = 0.0;
    let (bar, drag) =
        ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click_and_drag());
    let painter = &ui.painter().clone();
    painter.rect_filled(
        bar,
        Rounding {
            nw: 14.0,
            ne: 14.0,
            ..Default::default()
        },
        Color32::from_rgba_unmultiplied(25, 25, 28, 230),
    );
    painter.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0_f32, GLASS_DIVIDER),
    );

    let mut controls = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar.shrink2(vec2(12.0, 0.0)))
            .layout(Layout::right_to_left(Align::Center)),
    );
    let (dot, label) = phase_status(snapshot);
    if settings.click_through {
        controls.label(
            RichText::new("滑鼠穿透中   Alt+Shift+V 恢復操作")
                .color(SELF_COLOR)
                .size(12.5),
        );
    } else {
        controls.spacing_mut().item_spacing.x = 3.0;
        if controls
            .add(
                egui::Button::new(RichText::new("展開").size(12.0).color(TEXT_PRIMARY))
                    .rounding(5.0),
            )
            .on_hover_text("回到完整儀表板")
            .clicked()
        {
            action = OverlayAction::ExpandDashboard;
        }
        settings_button(&mut controls, settings, true, hotkey_ready);
        if refreshing {
            let (r, _) = controls.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
            egui::Spinner::new()
                .size(14.0)
                .color(ALLY_COLOR)
                .paint_at(&controls, r.shrink(8.0));
        } else if refresh_cooldown_secs > 0 {
            let (r, resp) = controls.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
            draw_refresh(
                controls.painter(),
                r.center(),
                16.0,
                crate::ui::theme::TEXT_MUTED.gamma_multiply(0.55),
            );
            resp.on_hover_text(format!("請稍候 {refresh_cooldown_secs} 秒後再重新整理"));
        } else if tool_button(&mut controls, "重新整理 (F5)", false, |p, c, col| {
            draw_refresh(p, c, 16.0, col)
        })
        .clicked()
        {
            action = OverlayAction::Refresh;
        }
        let pinned = settings.always_on_top;
        if tool_button(
            &mut controls,
            if pinned {
                "取消置頂"
            } else {
                "視窗置頂"
            },
            false,
            |p, c, col| draw_pin(p, c, 17.0, if pinned { ALLY_COLOR } else { col }, pinned),
        )
        .clicked()
        {
            action = OverlayAction::ToggleAlwaysOnTop;
        }
        controls.add_space(8.0);
        controls.label(RichText::new(label).size(11.5).color(dot));
    }
    let mut name = controls.available_rect_before_wrap();
    painter.circle_filled(name.left_center() + vec2(4.0, 0.0), 3.5, dot);
    name.min.x += 16.0;
    text(painter, name, Align::Min, &snapshot.map_name, 14.0, TEXT_PRIMARY);
    if drag.drag_started_by(egui::PointerButton::Primary)
        && !settings.click_through
        && super::app::can_drag_titlebar(ui.ctx())
    {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    Frame::none().inner_margin(8.0).show(ui, |ui| {
        let available = ui.available_height();
        egui::ScrollArea::vertical()
            .id_salt("overlay_scroll")
            .show(ui, |ui| {
                if snapshot.players.is_empty() {
                    ui.add_space(32.0);
                    ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 12.0;
                        ui.strong("等待 VALORANT 玩家資料");
                        ui.label(RichText::new("登入遊戲後會自動顯示隊伍。").color(TEXT_SECONDARY));
                    });
                    return;
                }
                if let Some(player) = render_scoreboard(
                    ui,
                    snapshot,
                    LayoutMode::Overlay {
                        font_adjust: settings.overlay_font_adjust,
                    },
                    expanded_puuid.as_deref(),
                    textures,
                    settings.ui_opacity,
                    available,
                ) {
                    *expanded_puuid = (expanded_puuid.as_deref() != Some(&player.puuid))
                        .then(|| player.puuid.clone());
                }
            });
    });
    action
}
