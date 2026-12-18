use crate::models::{AppSettings, GamePhase, MatchSnapshot, PlayerRow};
use crate::riot::constants::WEAPONS;
use crate::ui::icons::{
    draw_alert_circle, draw_check_circle, draw_close, draw_gear, draw_layers, draw_maximize,
    draw_minimize, draw_overlay_icon, draw_refresh, draw_swords, draw_users, draw_vrc_logo,
};
use crate::ui::scoreboard::{phase_status, render_scoreboard, span, text, LayoutMode};
use crate::ui::textures::TextureCache;
use crate::ui::theme::{
    glass_card_fill, glass_panel_fill, glass_shadow, paint_hairline, ACCENT_RED, ALLY_COLOR,
    ENEMY_COLOR, GLASS_BORDER, GLASS_BORDER_STRONG, GLASS_DIVIDER, SUCCESS_COLOR, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{
    pos2, vec2, Align, Color32, CursorIcon, Frame, Layout, Rect, RichText, Rounding, Sense, Stroke,
    Ui, Vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DashboardTab {
    Overview,
    Loadouts,
    Accounts,
}

pub enum TitlebarAction {
    None,
    SelectTab(DashboardTab),
    Refresh,
    SwitchToOverlay,
}

pub(super) fn tool_button(
    ui: &mut Ui,
    tooltip: &str,
    close: bool,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let resp = resp
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tooltip));
    let highlight = resp.hovered() || resp.has_focus();
    if highlight {
        ui.painter()
            .rect_filled(r, 5.0, if close { ACCENT_RED } else { GLASS_BORDER });
    }
    draw(
        ui.painter(),
        r.center(),
        if highlight {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
    );
    resp
}

pub(super) fn settings_button(
    ui: &mut Ui,
    settings: &mut AppSettings,
    overlay: bool,
    hotkey_ready: bool,
) {
    let button = tool_button(ui, "顯示設定", false, |p, c, col| {
        draw_gear(p, c, 17.0, col)
    });
    let popup_id = button.id.with("display_options");
    if button.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    egui::popup_below_widget(
        ui,
        popup_id,
        &button,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            let v = ui.visuals_mut();
            v.widgets.inactive.bg_fill = Color32::from_rgb(52, 54, 62);
            v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, GLASS_BORDER_STRONG);
            v.widgets.hovered.bg_fill = Color32::from_rgb(68, 71, 82);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ALLY_COLOR);
            v.widgets.active.bg_fill = ALLY_COLOR.gamma_multiply(0.35);
            v.selection.bg_fill = ALLY_COLOR;
            v.selection.stroke = Stroke::new(1.5_f32, Color32::WHITE);

            ui.set_width(244.0);
            ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
            ui.spacing_mut().slider_width = 112.0;
            ui.label(RichText::new("顯示設定").size(13.5).strong().color(TEXT_PRIMARY));
            paint_hairline(ui);
            ui.horizontal(|ui| {
                ui.label(RichText::new("不透明度").size(12.5).color(TEXT_SECONDARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{:.0}%", settings.ui_opacity * 100.0))
                            .size(12.0)
                            .monospace()
                            .color(TEXT_PRIMARY),
                    );
                    ui.add(
                        egui::Slider::new(&mut settings.ui_opacity, 0.45..=0.96)
                            .step_by(0.01)
                            .show_value(false),
                    );
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("懸浮窗字級").size(12.5).color(TEXT_SECONDARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{}", settings.overlay_font_adjust + 12))
                            .size(12.0)
                            .monospace()
                            .color(TEXT_PRIMARY),
                    );
                    ui.add(
                        egui::Slider::new(&mut settings.overlay_font_adjust, -1..=3)
                            .show_value(false),
                    );
                });
            });
            ui.checkbox(&mut settings.show_skin_icons, "顯示武器造型圖片");
            ui.checkbox(&mut settings.hide_names, "隱藏非組隊玩家名稱");
            if overlay
                && ui
                    .add_enabled(hotkey_ready, egui::Button::new("啟用滑鼠穿透"))
                    .clicked()
            {
                settings.click_through = true;
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::MousePassthrough(true));
                ui.memory_mut(|m| m.close_popup());
            }
            paint_hairline(ui);
            let hint = if !hotkey_ready {
                "Alt+Shift+V 無法使用，請確認快捷鍵沒有被占用。"
            } else if overlay {
                "穿透時按 Alt+Shift+V 恢復操作"
            } else {
                "Alt+Shift+V  顯示或隱藏視窗"
            };
            ui.label(RichText::new(hint).color(TEXT_MUTED).size(11.5));
        },
    );
}

pub fn render_titlebar(
    ui: &mut Ui,
    snapshot: &MatchSnapshot,
    active_tab: DashboardTab,
    is_maximized: bool,
    refreshing: bool,
    refresh_cooldown_secs: u64,
    settings: &mut AppSettings,
    hotkey_ready: bool,
) -> TitlebarAction {
    let ctx = ui.ctx().clone();
    let mut action = TitlebarAction::None;
    let (bar, drag) = ui.allocate_exact_size(
        vec2(
            ui.available_width(),
            if ctx.screen_rect().height() < 650.0 {
                46.0
            } else {
                54.0
            },
        ),
        Sense::click_and_drag(),
    );
    let radius = if is_maximized { 0.0 } else { 14.0 };
    let p = ui.painter();
    p.rect_filled(
        bar,
        Rounding {
            nw: radius,
            ne: radius,
            ..Default::default()
        },
        Color32::from_rgb(25, 25, 28),
    );
    p.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0_f32, GLASS_DIVIDER),
    );
    let center = bar.left_center();
    draw_vrc_logo(p, center + vec2(26.0, 0.0), 22.0, TEXT_PRIMARY);
    let narrow = bar.width() < 880.0;
    let separator_x = bar.left() + 52.0;
    p.vline(
        separator_x,
        bar.shrink(16.0).y_range(),
        Stroke::new(1.0_f32, GLASS_BORDER_STRONG),
    );

    let mut inner = bar.shrink2(vec2(14.0, 0.0));
    inner.min.x = separator_x + 12.0;
    let mut tools = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let ui = &mut tools;
    ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
    for (tab, label, draw) in [
        (
            DashboardTab::Accounts,
            "帳號管理",
            draw_users as fn(&egui::Painter, egui::Pos2, f32, Color32),
        ),
        (DashboardTab::Overview, "對戰總覽", draw_swords),
        (DashboardTab::Loadouts, "造型檢視", draw_layers),
    ] {
        let active = active_tab == tab;
        let (rect, resp) = ui.allocate_exact_size(
            vec2(if narrow { 87.0 } else { 106.0 }, bar.height()),
            Sense::click(),
        );
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, label)
        });
        let highlighted = resp.hovered() || resp.has_focus();
        let color = if active || highlighted {
            TEXT_PRIMARY
        } else {
            TEXT_MUTED
        };
        let p = ui.painter();
        if highlighted {
            p.rect_filled(rect.shrink2(vec2(4.0, 7.0)), 5.0, GLASS_DIVIDER);
        }
        if active {
            let underline = Rect::from_center_size(
                rect.center_bottom() - vec2(0.0, 1.5),
                vec2(if narrow { 68.0 } else { 81.0 }, 2.0),
            );
            p.rect_filled(underline, 1.5, ALLY_COLOR);
        }
        draw(
            p,
            rect.left_center() + vec2(17.0, 0.0),
            16.0,
            if active { ALLY_COLOR } else { color },
        );
        text(
            p,
            span(rect, rect.left() + 29.0, rect.width() - 30.0),
            Align::Min,
            label,
            12.0,
            color,
        );
        if resp.clicked() {
            action = TitlebarAction::SelectTab(tab);
        }
    }
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if tool_button(ui, "關閉視窗", true, |p, c, col| {
            draw_close(p, c, 14.0, col)
        })
        .clicked()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if tool_button(ui, "最大化 / 還原", false, |p, c, col| {
            draw_maximize(p, c, 14.0, col, is_maximized)
        })
        .clicked()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
        }
        if tool_button(ui, "最小化", false, |p, c, col| {
            draw_minimize(p, c, 14.0, col)
        })
        .clicked()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        ui.add_space(12.0);
        if icon_text_pill_button(
            ui,
            "overlay",
            "懸浮窗",
            Color32::from_rgb(43, 42, 49),
            GLASS_BORDER_STRONG,
            TEXT_PRIMARY,
            |p, c, col| draw_overlay_icon(p, c, 16.0, col),
        ) {
            action = TitlebarAction::SwitchToOverlay;
        }
        ui.add_space(4.0);
        settings_button(ui, settings, false, hotkey_ready);
        if refreshing {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            egui::Spinner::new()
                .size(14.0)
                .color(ALLY_COLOR)
                .paint_at(ui, r.shrink(8.0));
        } else if refresh_cooldown_secs > 0 {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            draw_refresh(ui.painter(), r.center(), 16.0, TEXT_MUTED.gamma_multiply(0.55));
            resp.on_hover_text(format!("請稍候 {refresh_cooldown_secs} 秒後再重新整理"));
        } else if tool_button(ui, "重新整理 (F5)", false, |p, c, col| {
            draw_refresh(p, c, 16.0, col)
        })
        .clicked()
        {
            action = TitlebarAction::Refresh;
        }
        ui.add_space(10.0);
        let (color, phase) = phase_status(snapshot);
        ui.label(RichText::new(phase).size(12.5).color(TEXT_SECONDARY));
        let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 3.5, color);
    });
    if drag.drag_started_by(egui::PointerButton::Primary) && super::app::can_drag_titlebar(&ctx) {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if drag.double_clicked_by(egui::PointerButton::Primary) && super::app::can_drag_titlebar(&ctx) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
    }
    action
}

pub enum WaitingAction {
    None,
    GoAccounts,
    Refresh,
}

pub fn render_waiting_state(
    ui: &mut egui::Ui,
    snapshot: &MatchSnapshot,
    refreshing: bool,
    refresh_cooldown_secs: u64,
    opacity: f32,
) -> WaitingAction {
    let mut action = WaitingAction::None;

    ui.add_space((ui.available_height() * 0.16).max(28.0));
    ui.vertical_centered(|ui| {
        Frame::none()
            .fill(glass_panel_fill(opacity))
            .stroke(Stroke::new(1.0_f32, GLASS_BORDER_STRONG))
            .rounding(Rounding::same(14.0))
            .shadow(glass_shadow())
            .inner_margin(24.0)
            .show(ui, |ui| {
                ui.set_width(520.0);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.label(
                        RichText::new("等待連線至 VALORANT")
                            .size(19.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("啟動遊戲並登入後，這裡會自動顯示隊伍、段位與武器造型。")
                            .size(12.5)
                            .color(TEXT_SECONDARY),
                    );

                    ui.add_space(16.0);
                    Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(18, 18, 21, 185))
                        .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
                        .rounding(Rounding::same(11.0))
                        .inner_margin(14.0)
                        .show(ui, |ui| {
                            let d = &snapshot.diagnostics;
                            let items = [
                                ("Riot Client", d.lockfile_found),
                                ("遊戲伺服器區域", d.log_found),
                                ("遊戲登入狀態", d.entitlements_ready),
                            ];
                            for (idx, (label, ok)) in items.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(*label).size(12.5).color(TEXT_SECONDARY),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                        ui.label(
                                            RichText::new(if *ok {
                                                "已就緒"
                                            } else {
                                                "尚未偵測到"
                                            })
                                            .size(12.0)
                                            .strong()
                                            .color(if *ok { SUCCESS_COLOR } else { TEXT_MUTED }),
                                        );
                                        let (ir, _) = ui.allocate_exact_size(
                                            Vec2::splat(14.0),
                                            egui::Sense::hover(),
                                        );
                                        if *ok {
                                            draw_check_circle(
                                                ui.painter(),
                                                ir.center(),
                                                14.0,
                                                SUCCESS_COLOR,
                                            );
                                        } else {
                                            draw_alert_circle(
                                                ui.painter(),
                                                ir.center(),
                                                14.0,
                                                TEXT_MUTED,
                                            );
                                        }
                                    });
                                });
                                if idx + 1 < items.len() {
                                    ui.add_space(6.0);
                                }
                            }
                            if let Some(err) = &d.last_error {
                                ui.add_space(8.0);
                                paint_hairline(ui);
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format!("狀態訊息：{err}"))
                                        .size(11.5)
                                        .color(TEXT_MUTED),
                                );
                            }
                        });

                    ui.add_space(16.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
                        if icon_text_pill_button(
                            ui,
                            "wait_go_accounts",
                            "前往帳號管理",
                            Color32::from_rgba_unmultiplied(255, 70, 85, 228),
                            Color32::from_rgba_unmultiplied(255, 118, 129, 165),
                            Color32::WHITE,
                            |painter, center, col| draw_users(painter, center, 13.0, col),
                        ) {
                            action = WaitingAction::GoAccounts;
                        }

                        let wait_label = if refreshing {
                            "偵測中…".to_string()
                        } else if refresh_cooldown_secs > 0 {
                            format!("請稍候 {refresh_cooldown_secs}s")
                        } else {
                            "重新偵測遊戲".to_string()
                        };
                        if icon_text_pill_button(
                            ui,
                            "wait_refresh",
                            &wait_label,
                            glass_card_fill(opacity),
                            GLASS_BORDER,
                            if refresh_cooldown_secs > 0 {
                                TEXT_MUTED
                            } else {
                                TEXT_PRIMARY
                            },
                            |painter, center, col| draw_refresh(painter, center, 13.0, col),
                        ) && refresh_cooldown_secs == 0
                            && !refreshing
                        {
                            action = WaitingAction::Refresh;
                        }
                    });
                });
            });
    });

    action
}

pub fn render_match_banner(
    ui: &mut Ui,
    snapshot: &MatchSnapshot,
    selected_weapon: &mut String,
    detailed: &mut bool,
    textures: &mut TextureCache,
    opacity: f32,
) -> Option<String> {
    let compact = ui.ctx().screen_rect().height() < 650.0;
    let narrow = ui.available_width() < 806.0;
    let banner_height = if narrow && compact {
        62.0
    } else if compact {
        72.0
    } else {
        112.0
    };
    let (banner, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), banner_height), Sense::hover());
    let p = ui.painter();
    let banner_fill = glass_panel_fill(opacity);
    p.rect_filled(banner, 9.0, banner_fill);
    if let Some(tex) = snapshot
        .map_splash
        .as_deref()
        .and_then(|url| textures.get_or_fetch(ui.ctx(), url))
    {
        let art = span(
            banner,
            banner.right() - banner.width() * 0.31,
            banner.width() * 0.31,
        );
        let uv = super::accounts::cover_uv_rect(tex.size_vec2(), art.size());
        // Fade the artwork into the summary surface without dimming the score.
        let mut image = egui::Mesh::with_texture(tex.id());
        for (factor, alpha) in [(0.0, 0), (0.58, 154), (1.0, 185)] {
            let x = egui::lerp(art.x_range(), factor);
            let u = egui::lerp(uv.x_range(), factor);
            for (y, v) in [(art.top(), uv.top()), (art.bottom(), uv.bottom())] {
                image.vertices.push(egui::epaint::Vertex {
                    pos: pos2(x, y),
                    uv: pos2(u, v),
                    color: Color32::from_white_alpha(alpha),
                });
            }
        }
        for i in [0, 2] {
            image.add_triangle(i, i + 1, i + 2);
            image.add_triangle(i + 1, i + 2, i + 3);
        }
        p.add(image);
    }
    p.rect_stroke(banner, 9.0, Stroke::new(1.0_f32, GLASS_BORDER_STRONG));

    let map = span(banner, banner.left() + 23.0, banner.width() * 0.31);
    let (_, phase) = phase_status(snapshot);
    let offset = if narrow && compact {
        0.49
    } else if compact {
        0.60
    } else {
        0.84
    };
    p.circle_filled(
        map.left_center() + vec2(3.0, -39.0 * offset),
        3.0,
        TEXT_MUTED,
    );
    text(
        p,
        span(map, map.left() + 13.0, map.width() - 13.0).translate(vec2(0.0, -39.0 * offset)),
        Align::Min,
        phase,
        11.0,
        TEXT_MUTED,
    );
    text(
        p,
        map,
        Align::Min,
        &snapshot.map_name,
        if narrow && compact {
            21.0
        } else if compact {
            23.0
        } else {
            34.0
        },
        TEXT_PRIMARY,
    );
    let queue = if snapshot.queue_name.eq_ignore_ascii_case("competitive") {
        "競技模式"
    } else {
        &snapshot.queue_name
    };
    let queue = match snapshot.server_name.as_deref() {
        Some(server) if !server.is_empty() => format!("{queue}  /  {server}"),
        _ => queue.to_owned(),
    };
    text(
        p,
        map.translate(vec2(0.0, 37.0 * offset)),
        Align::Min,
        queue,
        12.0,
        TEXT_SECONDARY,
    );

    let mid = banner.center().x;
    let versus = snapshot.phase == GamePhase::Ingame || snapshot.enemy_avg_rank.is_some();
    if versus || snapshot.ally_avg_rank.is_some() {
        if versus {
            text(
                p,
                span(banner, mid - 24.0, 48.0),
                Align::Center,
                "VS",
                16.0,
                TEXT_MUTED,
            );
        }
        for (ally, avg, label, color) in [
            (true, &snapshot.ally_avg_rank, "我方", ALLY_COLOR),
            (false, &snapshot.enemy_avg_rank, "敵方", ENEMY_COLOR),
        ] {
            if !ally && !versus {
                continue;
            }
            let x = mid
                + if !versus {
                    0.0
                } else if ally {
                    -74.0
                } else {
                    74.0
                };
            let region = span(banner, x - 57.0, 114.0);
            text(
                p,
                region.translate(vec2(0.0, -12.0)),
                Align::Center,
                label,
                12.0,
                color,
            );
            text(
                p,
                region.translate(vec2(0.0, 11.0)),
                Align::Center,
                avg.as_deref().unwrap_or("—"),
                11.5,
                TEXT_MUTED,
            );
        }
    }

    ui.add_space(if compact { 6.0 } else { 12.0 });
    let prev = selected_weapon.clone();
    let (tools, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let p = &ui.painter().clone();
    let mut controls = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(tools)
            .layout(Layout::right_to_left(Align::Center)),
    );
    {
        let (switch, _) = controls.allocate_exact_size(vec2(100.0, 30.0), Sense::hover());
        p.rect_filled(switch, 6.0, Color32::from_black_alpha(105));
        p.rect_stroke(switch, 6.0, Stroke::new(1.0_f32, GLASS_BORDER));
        for (value, label) in [(false, "精簡"), (true, "詳細")] {
            let cell = span(switch, switch.left() + if value { 50.0 } else { 0.0 }, 50.0);
            let resp = ui
                .interact(cell, ui.id().with(("density", value)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            resp.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    true,
                    *detailed == value,
                    label,
                )
            });
            if resp.clicked() {
                *detailed = value;
            }
            let active = *detailed == value;
            if active || resp.hovered() || resp.has_focus() {
                p.rect_filled(
                    cell.shrink(2.0),
                    4.0,
                    if active {
                        Color32::from_rgb(59, 56, 80)
                    } else {
                        GLASS_BORDER
                    },
                );
            }
            text(
                p,
                cell,
                Align::Center,
                label,
                12.5,
                if active { TEXT_PRIMARY } else { TEXT_MUTED },
            );
        }
    }
    egui::ComboBox::from_id_salt("tracked_weapon_combo")
        .selected_text(
            RichText::new(selected_weapon.as_str())
                .size(13.0)
                .color(TEXT_PRIMARY),
        )
        .width(112.0)
        .show_ui(&mut controls, |ui| {
            for weapon in WEAPONS {
                ui.selectable_value(selected_weapon, weapon.to_string(), weapon);
            }
        })
        .response
        .on_hover_text("選擇要追蹤的武器造型");
    (prev != *selected_weapon).then(|| selected_weapon.clone())
}

pub fn render_overview<'a>(
    ui: &mut Ui,
    snapshot: &'a MatchSnapshot,
    textures: &mut TextureCache,
    settings: &AppSettings,
    available: f32,
) -> Option<&'a PlayerRow> {
    if snapshot.players.is_empty() {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("等待玩家資料…")
                    .color(TEXT_SECONDARY)
                    .size(14.0),
            );
        });
        return None;
    }
    render_scoreboard(
        ui,
        snapshot,
        LayoutMode::Dashboard {
            detailed: settings.detailed_rows,
            show_skin_icons: settings.show_skin_icons,
        },
        None,
        textures,
        settings.ui_opacity,
        available,
    )
}

fn icon_text_pill_button(
    ui: &mut egui::Ui,
    _id_salt: impl std::hash::Hash,
    label: &str,
    fill: Color32,
    border: Color32,
    text_color: Color32,
    draw_icon: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> bool {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(12.0),
        text_color,
    );
    let btn_w = 10.0 + 13.0 + 6.0 + galley.size().x + 10.0;
    let btn_h = 30.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(btn_w, btn_h), egui::Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let hovered = resp.hovered() || resp.has_focus();
    let final_fill = if hovered && fill == Color32::TRANSPARENT {
        Color32::from_rgba_unmultiplied(255, 255, 255, 18)
    } else if hovered {
        fill.gamma_multiply(1.12)
    } else {
        fill
    };
    let final_border = if hovered && border == Color32::TRANSPARENT {
        GLASS_BORDER
    } else if hovered {
        GLASS_BORDER_STRONG
    } else {
        border
    };
    if final_fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, Rounding::same(6.0), final_fill);
    }
    if final_border != Color32::TRANSPARENT {
        ui.painter().rect_stroke(
            rect,
            Rounding::same(6.0),
            Stroke::new(1.0_f32, final_border),
        );
    }

    let icon_center = pos2(rect.left() + 16.5, rect.center().y);
    draw_icon(ui.painter(), icon_center, text_color);
    let text_pos = pos2(rect.left() + 29.0, rect.center().y - galley.size().y * 0.5);
    ui.painter().galley(text_pos, galley, text_color);

    resp.clicked()
}
