use egui::{
    epaint::Shadow, vec2, Color32, FontData, FontDefinitions, FontFamily, Painter, Rect, Rounding,
    Stroke, Visuals,
};
use std::path::Path;
use std::sync::Arc;

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(242, 240, 243);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(197, 194, 208);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(167, 165, 174);

pub const ALLY_COLOR: Color32 = Color32::from_rgb(169, 185, 252);
pub const ENEMY_COLOR: Color32 = Color32::from_rgb(239, 173, 179);
pub const SELF_COLOR: Color32 = Color32::from_rgb(232, 200, 117);
pub const ACCENT_RED: Color32 = Color32::from_rgb(255, 70, 85);
pub const SUCCESS_COLOR: Color32 = Color32::from_rgb(144, 215, 176);
pub const WARNING_COLOR: Color32 = Color32::from_rgb(245, 185, 66);
pub const DANGER_COLOR: Color32 = Color32::from_rgb(239, 161, 169);

pub const GLASS_BORDER: Color32 = Color32::from_rgba_premultiplied(16, 16, 18, 28);
pub const GLASS_BORDER_STRONG: Color32 = Color32::from_rgba_premultiplied(37, 36, 40, 56);
pub const GLASS_DIVIDER: Color32 = Color32::from_rgba_premultiplied(13, 13, 16, 18);

pub fn glass_shell_fill(opacity: f32) -> Color32 {
    let a = (opacity.clamp(0.45, 0.96) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(21, 21, 23, a)
}

pub fn glass_panel_fill(opacity: f32) -> Color32 {
    let a = ((opacity * 0.9).clamp(0.42, 0.92) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(34, 34, 38, a)
}

pub fn glass_card_fill(opacity: f32) -> Color32 {
    let a = ((opacity * 0.85).clamp(0.38, 0.88) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(40, 40, 46, a)
}

pub fn glass_hover_fill(opacity: f32) -> Color32 {
    let a = ((opacity * 0.92).clamp(0.45, 0.94) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(47, 45, 58, a)
}

pub fn glass_shadow() -> Shadow {
    Shadow {
        offset: vec2(0.0, 10.0),
        blur: 28.0,
        spread: 0.0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
    }
}

pub fn scoreboard_name_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("scoreboard_name".into()))
}

pub fn install_cjk_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let groups: [(&str, bool, &[&str]); 4] = [
        (
            "cjk_primary",
            true,
            &[
                r"C:\Windows\Fonts\msjh.ttc",
                r"C:\Windows\Fonts\msyh.ttc",
                r"C:\Windows\Fonts\mingliu.ttc",
            ],
        ),
        (
            "cjk_kr",
            false,
            &[
                r"C:\Windows\Fonts\malgun.ttf",
                r"C:\Windows\Fonts\gulim.ttc",
            ],
        ),
        (
            "cjk_jp",
            false,
            &[
                r"C:\Windows\Fonts\YuGothM.ttc",
                r"C:\Windows\Fonts\meiryo.ttc",
                r"C:\Windows\Fonts\msgothic.ttc",
            ],
        ),
        ("ui_symbols", false, &[r"C:\Windows\Fonts\seguisym.ttf"]),
    ];

    for (font_name, insert_front_prop, paths) in groups {
        for path in paths {
            if Path::new(path).exists() {
                if let Ok(bytes) = std::fs::read(path) {
                    fonts
                        .font_data
                        .insert(font_name.to_owned(), Arc::new(FontData::from_owned(bytes)));
                    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
                    if insert_front_prop {
                        prop.insert(0, font_name.to_owned());
                    } else {
                        prop.push(font_name.to_owned());
                    }
                    fonts
                        .families
                        .entry(FontFamily::Monospace)
                        .or_default()
                        .push(font_name.to_owned());
                    break;
                }
            }
        }
    }

    let mut name_fonts = Vec::new();
    for (name, path) in [
        ("ui_semibold", r"C:\Windows\Fonts\seguisb.ttf"),
        ("cjk_bold", r"C:\Windows\Fonts\msjhbd.ttc"),
        ("cjk_kr_bold", r"C:\Windows\Fonts\malgunbd.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            name_fonts.push(name.into());
        }
    }
    name_fonts.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("scoreboard_name".into()), name_fonts);
    ctx.set_fonts(fonts);
}

pub fn apply_hud_visuals(ctx: &egui::Context, opacity: f32) {
    let mut visuals = Visuals::dark();
    visuals.window_fill = Color32::from_rgba_unmultiplied(34, 34, 38, 242);
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.extreme_bg_color = Color32::from_rgba_unmultiplied(16, 16, 19, 235);
    visuals.faint_bg_color = Color32::from_rgba_unmultiplied(38, 38, 44, 165);
    visuals.window_rounding = Rounding::same(14.0);
    visuals.window_stroke = Stroke::new(1.0_f32, GLASS_BORDER_STRONG);
    visuals.window_shadow = glass_shadow();
    visuals.popup_shadow = glass_shadow();

    visuals.widgets.noninteractive.bg_fill = glass_panel_fill(opacity);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, GLASS_BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.noninteractive.rounding = Rounding::same(9.0);

    visuals.widgets.inactive.bg_fill = glass_card_fill(opacity);
    visuals.widgets.inactive.weak_bg_fill = glass_card_fill(opacity);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, GLASS_BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);

    visuals.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(47, 45, 58, 225);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgba_unmultiplied(47, 45, 58, 225);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, GLASS_BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.rounding = Rounding::same(8.0);

    visuals.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(59, 56, 80, 240);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgba_unmultiplied(59, 56, 80, 240);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ALLY_COLOR);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.rounding = Rounding::same(8.0);

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(169, 185, 252, 72);
    visuals.selection.stroke = Stroke::new(1.0_f32, ALLY_COLOR);

    ctx.style_mut(|style| {
        style.visuals = visuals;
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.interact_size = vec2(32.0, 28.0);
        style.spacing.scroll = egui::style::ScrollStyle::thin();
        style.interaction.selectable_labels = false;
    });
}

pub fn paint_hud_backdrop(painter: &Painter, rect: Rect, rounding: Rounding, opacity: f32) {
    painter.rect_filled(rect, rounding, glass_shell_fill(opacity));

    painter.rect_stroke(rect, rounding, Stroke::new(1.0_f32, GLASS_BORDER_STRONG));
}

pub fn paint_hairline(ui: &mut egui::Ui) {
    let avail = ui.available_width().max(1.0);
    let (rect, _) = ui.allocate_exact_size(vec2(avail, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, GLASS_DIVIDER);
}

pub fn load_window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../../assets/vrc-icon.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

pub fn parse_hex_color(hex: &str) -> Color32 {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    TEXT_SECONDARY
}

pub fn wr_color(wr: u32) -> Color32 {
    if wr >= 55 {
        SUCCESS_COLOR
    } else if wr >= 45 {
        TEXT_PRIMARY
    } else {
        DANGER_COLOR
    }
}

pub fn hs_color(hs: u32) -> Color32 {
    if hs >= 28 {
        SUCCESS_COLOR
    } else if hs >= 18 {
        TEXT_PRIMARY
    } else {
        DANGER_COLOR
    }
}
