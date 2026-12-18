use crate::models::{PlayerRow, WeaponLoadoutItem};
use crate::ui::icons::{draw_close, draw_layers};
use crate::ui::scoreboard::{span, text};
use crate::ui::textures::TextureCache;
use crate::ui::theme::{
    glass_card_fill, glass_hover_fill, glass_panel_fill, glass_shadow, paint_hairline,
    parse_hex_color, ALLY_COLOR, GLASS_BORDER, GLASS_BORDER_STRONG, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use egui::{vec2, Align, Color32, CursorIcon, Frame, Layout, RichText, Rounding, Stroke, Vec2};

const CATEGORIES: [&str; 7] = ["全部", "步槍", "狙擊", "手槍", "衝鋒/霰彈", "重武", "近戰"];

pub fn render_loadout_viewer(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    players: &[PlayerRow],
    selected_puuid: &mut String,
    selected_category: &mut String,
    textures: &mut TextureCache,
    opacity: f32,
) {
    if players.is_empty() {
        Frame::none()
            .fill(glass_panel_fill(opacity))
            .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
            .rounding(Rounding::same(12.0))
            .inner_margin(20.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("尚無對戰造型資料")
                        .size(16.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(6.0);
                ui.label(RichText::new("進入選角或對戰後即可查看。").color(TEXT_SECONDARY));
            });
        return;
    }

    let previous_player = selected_puuid.clone();
    let previous_category = selected_category.clone();
    if !players.iter().any(|p| p.puuid == *selected_puuid) {
        *selected_puuid = players[0].puuid.clone();
    }

    let scroll_salt = "loadout_catalog_scroll";
    let scroll_id = ui.make_persistent_id(egui::Id::new(scroll_salt));
    let at_top =
        egui::scroll_area::State::load(ctx, scroll_id).is_none_or(|state| state.offset.y < 1.0);
    let mut return_to_top = false;

    Frame::none()
        .fill(glass_panel_fill(opacity))
        .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
        .rounding(8.0)
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let cols = 5;
            let width = ((ui.available_width() - (cols - 1) as f32 * 6.0) / cols as f32).floor();
            for group in players.chunks(cols) {
                ui.horizontal(|ui| {
                    for player in group {
                        let active = player.puuid == *selected_puuid;
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(width, 34.0), egui::Sense::click());
                        let resp = resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(&player.display_name);
                        let highlighted = resp.hovered() || resp.has_focus();
                        let bg = if active {
                            ALLY_COLOR.gamma_multiply(0.18)
                        } else if highlighted {
                            glass_hover_fill(opacity)
                        } else {
                            glass_card_fill(opacity)
                        };
                        ui.painter().rect_filled(rect, 5.0, bg);
                        ui.painter().rect_stroke(
                            rect,
                            5.0,
                            Stroke::new(1.0_f32, if active { ALLY_COLOR } else { GLASS_BORDER }),
                        );
                        let portrait = egui::Rect::from_center_size(
                            rect.left_center() + vec2(20.0, 0.0),
                            Vec2::splat(24.0),
                        );
                        if let Some(tex) = player
                            .agent_icon
                            .as_deref()
                            .and_then(|url| textures.get_or_fetch(ctx, url))
                        {
                            egui::Image::new(tex).rounding(4.0).paint_at(ui, portrait);
                        } else {
                            draw_layers(ui.painter(), portrait.center(), 16.0, TEXT_MUTED);
                        }
                        text(
                            ui.painter(),
                            span(rect, rect.left() + 40.0, width - 48.0),
                            Align::Min,
                            &player.display_name,
                            13.0,
                            if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
                        );
                        resp.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::SelectableLabel,
                                true,
                                active,
                                &player.display_name,
                            )
                        });
                        if resp.clicked() {
                            *selected_puuid = player.puuid.clone();
                        }
                    }
                });
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for cat in CATEGORIES {
                    let active = *selected_category == cat;
                    let btn = egui::Button::new(RichText::new(cat).size(12.5).color(if active {
                        TEXT_PRIMARY
                    } else {
                        TEXT_SECONDARY
                    }))
                    .fill(if active {
                        Color32::from_rgb(59, 56, 80)
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::NONE)
                    .rounding(5.0);
                    if ui
                        .add(btn)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        *selected_category = cat.to_string();
                    }
                }
                if !at_top {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        return_to_top = ui.button("回到頂端").clicked();
                    });
                }
            });
        });
    ui.add_space(12.0);

    let Some(active_player) = players.iter().find(|p| p.puuid == *selected_puuid) else {
        return;
    };

    let Some(loadout) = &active_player.loadout else {
        Frame::none()
            .fill(glass_panel_fill(opacity))
            .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
            .rounding(Rounding::same(12.0))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(RichText::new("進入選角或對戰後即可查看造型。").color(TEXT_SECONDARY));
            });
        return;
    };

    let filtered: Vec<&WeaponLoadoutItem> = loadout
        .weapons
        .iter()
        .filter(|w| selected_category == "全部" || w.category == *selected_category)
        .collect();

    let reset_scroll = return_to_top
        || *selected_puuid != previous_player
        || *selected_category != previous_category;

    let mut scroll = egui::ScrollArea::vertical()
        .id_salt(scroll_salt)
        .auto_shrink([false, false]);
    if reset_scroll {
        scroll = scroll.vertical_scroll_offset(0.0);
    }
    let output = scroll.show(ui, |ui| {
        render_weapon_cards_grid(ui, ctx, &filtered, 4, textures, opacity);
    });

    // Mark the boundary below the pinned controls only once content has moved beneath them.
    if output.state.offset.y >= 1.0 {
        ui.painter().hline(
            output.inner_rect.x_range(),
            output.inner_rect.top(),
            Stroke::new(1.0_f32, GLASS_BORDER_STRONG),
        );
    }
}

pub fn render_player_drawer(
    ctx: &egui::Context,
    player: &PlayerRow,
    textures: &mut TextureCache,
    opacity: f32,
) -> bool {
    let mut keep_open = true;
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return false;
    }

    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("drawer_backdrop"))
        .fixed_pos(screen.min)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            let resp = ui.allocate_response(screen.size(), egui::Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(8, 8, 10, 155));
            if resp.clicked() {
                keep_open = false;
            }
        });

    let drawer_width = (screen.width() * 0.44).clamp(420.0, 500.0);
    egui::Window::new("player_loadout_drawer")
        .order(egui::Order::Foreground)
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .fixed_pos(egui::pos2(
            screen.right() - drawer_width - 10.0,
            screen.top() + 10.0,
        ))
        .fixed_size(vec2(drawer_width, screen.height() - 20.0))
        .frame(
            Frame::none()
                .fill(Color32::from_rgba_unmultiplied(26, 26, 30, 248))
                .stroke(Stroke::new(1.0_f32, GLASS_BORDER_STRONG))
                .rounding(Rounding::same(14.0))
                .shadow(glass_shadow())
                .inner_margin(16.0),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(url) = &player.agent_icon {
                    if let Some(tex) = textures.get_or_fetch(ctx, url) {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(vec2(36.0, 36.0))
                                .rounding(Rounding::same(9.0)),
                        );
                    }
                }
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(&player.display_name)
                            .size(15.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} · {} ({} RR)",
                            player.agent_name, player.rank.name, player.rank.rr
                        ))
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                    );
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(30.0, 30.0), egui::Sense::click());
                    let resp = resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("關閉造型詳情 (Esc)");
                    if resp.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            Rounding::same(8.0),
                            Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                        );
                    }
                    draw_close(
                        ui.painter(),
                        rect.center(),
                        13.0,
                        if resp.hovered() {
                            TEXT_PRIMARY
                        } else {
                            TEXT_SECONDARY
                        },
                    );
                    if resp.clicked() {
                        keep_open = false;
                    }
                });
            });

            ui.add_space(10.0);
            paint_hairline(ui);
            ui.add_space(10.0);

            egui::ScrollArea::vertical().show(ui, |ui| {
                let Some(loadout) = &player.loadout else {
                    ui.label(
                        RichText::new("目前無武器造型資料（需進入選角或對戰中）。")
                            .color(TEXT_SECONDARY),
                    );
                    return;
                };

                Frame::none()
                    .fill(glass_card_fill(opacity))
                    .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(card_url) = &loadout.player_card_url {
                                if let Some(tex) = textures.get_or_fetch(ctx, card_url) {
                                    ui.add(
                                        egui::Image::new(tex)
                                            .fit_to_exact_size(vec2(58.0, 84.0))
                                            .rounding(Rounding::same(8.0)),
                                    );
                                }
                            }
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(
                                        loadout.title.as_deref().unwrap_or("特務裝備總覽"),
                                    )
                                    .size(14.5)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "帳號等級 Lv.{} · 歷史最高 {}",
                                        player.account_level, player.rank.peak_name
                                    ))
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
                                );
                                if !loadout.sprays.is_empty() {
                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        for s in &loadout.sprays {
                                            Frame::none()
                                                .fill(Color32::from_rgba_unmultiplied(
                                                    255, 255, 255, 16,
                                                ))
                                                .stroke(Stroke::new(1.0_f32, GLASS_BORDER))
                                                .rounding(Rounding::same(99.0))
                                                .inner_margin(vec2(9.0, 3.0))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new(&s.display_name)
                                                            .size(11.0)
                                                            .color(TEXT_SECONDARY),
                                                    );
                                                });
                                        }
                                    });
                                }
                            });
                        });
                    });

                ui.add_space(12.0);
                let items: Vec<&WeaponLoadoutItem> = loadout.weapons.iter().collect();
                render_weapon_cards_grid(ui, ctx, &items, 2, textures, opacity);
            });
        });

    keep_open
}

fn render_weapon_cards_grid(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    weapons: &[&WeaponLoadoutItem],
    max_cols: usize,
    textures: &mut TextureCache,
    opacity: f32,
) {
    if weapons.is_empty() {
        ui.label(RichText::new("此分類無造型").color(TEXT_MUTED));
        return;
    }
    let avail = ui.available_width();
    let cols = ((avail / 210.0).floor() as usize).clamp(1, max_cols);
    let spacing = 10.0;
    let width = ((avail - spacing * (cols as f32 - 1.0)) / cols as f32).floor();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(spacing);
        for row in weapons.chunks(cols) {
            ui.horizontal(|ui| {
                for weapon in row {
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(width, 164.0), egui::Sense::hover());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let painter = ui.painter();
                    let highlighted = resp.hovered();
                    painter.rect_filled(
                        rect,
                        8.0,
                        if highlighted {
                            glass_hover_fill(opacity)
                        } else {
                            glass_panel_fill(opacity)
                        },
                    );
                    painter.rect_stroke(
                        rect,
                        8.0,
                        Stroke::new(
                            1.0_f32,
                            if highlighted {
                                GLASS_BORDER_STRONG
                            } else {
                                GLASS_BORDER
                            },
                        ),
                    );
                    let inner = rect.shrink(14.0);
                    let line = |offset| {
                        egui::Rect::from_min_size(
                            inner.min + vec2(0.0, offset),
                            vec2(inner.width(), 18.0),
                        )
                    };
                    let title = line(0.0);
                    let rarity = parse_hex_color(&weapon.rarity_color);
                    painter.circle_filled(title.left_center() + vec2(3.0, 0.0), 3.0, rarity);
                    text(
                        painter,
                        span(title, title.left() + 12.0, title.width() * 0.5),
                        Align::Min,
                        &weapon.weapon_name,
                        12.5,
                        TEXT_SECONDARY,
                    );
                    text(
                        painter,
                        span(title, title.center().x + 12.0, title.width() * 0.5 - 12.0),
                        Align::Max,
                        &weapon.rarity_name,
                        11.5,
                        TEXT_MUTED,
                    );
                    let art = egui::Rect::from_min_size(
                        inner.min + vec2(0.0, 26.0),
                        vec2(inner.width(), 62.0),
                    );
                    if let Some(tex) = weapon
                        .skin_icon
                        .as_deref()
                        .and_then(|url| textures.get_or_fetch(ctx, url))
                    {
                        let size = tex.size_vec2();
                        let scale = (art.width() / size.x).min(art.height() / size.y);
                        egui::Image::new(tex)
                            .paint_at(ui, egui::Rect::from_center_size(art.center(), size * scale));
                    } else {
                        draw_layers(painter, art.center(), 26.0, GLASS_BORDER_STRONG);
                    }
                    text(
                        painter,
                        line(98.0),
                        Align::Min,
                        &weapon.skin_name,
                        13.5,
                        TEXT_PRIMARY,
                    );
                    if let Some(buddy) = &weapon.buddy_name {
                        text(
                            painter,
                            line(119.0),
                            Align::Min,
                            format!("吊飾 · {buddy}"),
                            11.5,
                            TEXT_MUTED,
                        );
                    }
                    resp.on_hover_ui(|ui| {
                        ui.strong(&weapon.skin_name);
                        ui.label(format!(
                            "{} · {} · {}",
                            weapon.weapon_name, weapon.category, weapon.rarity_name
                        ));
                        if let Some(buddy) = &weapon.buddy_name {
                            ui.label(format!("吊飾 · {buddy}"));
                        }
                    });
                }
            });
        }
    });
}
