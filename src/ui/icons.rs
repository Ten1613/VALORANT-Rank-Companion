use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

pub fn draw_vrc_logo(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let pt = |x: f32, y: f32| pos2(center.x + x * size, center.y + y * size);
    let left_arm = vec![
        pt(-0.46, -0.34),
        pt(-0.24, -0.34),
        pt(0.02, 0.16),
        pt(0.00, 0.40),
    ];
    let stem = vec![
        pt(-0.04, -0.34),
        pt(0.10, -0.34),
        pt(0.10, 0.25),
        pt(0.00, 0.40),
        pt(-0.04, 0.32),
    ];
    let right_wing = vec![pt(0.21, -0.34), pt(0.46, -0.34), pt(0.21, 0.10)];

    for poly in [left_arm, stem, right_wing] {
        painter.add(Shape::convex_polygon(poly, color, Stroke::NONE));
    }
}

pub fn draw_crosshair(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.36;
    let stroke = Stroke::new(1.5_f32, color);
    painter.circle_stroke(center, r, stroke);
    let arm = size * 0.48;
    let gap = size * 0.18;
    painter.line_segment([pos2(center.x - arm, center.y), pos2(center.x - gap, center.y)], stroke);
    painter.line_segment([pos2(center.x + gap, center.y), pos2(center.x + arm, center.y)], stroke);
    painter.line_segment([pos2(center.x, center.y - arm), pos2(center.x, center.y - gap)], stroke);
    painter.line_segment([pos2(center.x, center.y + gap), pos2(center.x, center.y + arm)], stroke);
}

pub fn draw_swords(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let d = size * 0.36;
    let stroke = Stroke::new(1.5_f32, color);
    painter.line_segment([pos2(center.x - d, center.y + d), pos2(center.x + d, center.y - d)], stroke);
    painter.line_segment([pos2(center.x + d, center.y + d), pos2(center.x - d, center.y - d)], stroke);
    painter.line_segment(
        [pos2(center.x - d * 0.7, center.y + d * 0.1), pos2(center.x - d * 0.1, center.y + d * 0.7)],
        stroke,
    );
    painter.line_segment(
        [pos2(center.x + d * 0.7, center.y + d * 0.1), pos2(center.x + d * 0.1, center.y + d * 0.7)],
        stroke,
    );
}

pub fn draw_layers(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let w = size * 0.4;
    let h = size * 0.18;
    let stroke = Stroke::new(1.4_f32, color);
    let top = [
        pos2(center.x, center.y - h * 1.9),
        pos2(center.x + w, center.y - h * 0.7),
        pos2(center.x, center.y + h * 0.5),
        pos2(center.x - w, center.y - h * 0.7),
    ];
    for i in 0..4 {
        painter.line_segment([top[i], top[(i + 1) % 4]], stroke);
    }
    painter.line_segment(
        [pos2(center.x - w, center.y + h * 0.35), pos2(center.x, center.y + h * 1.55)],
        stroke,
    );
    painter.line_segment(
        [pos2(center.x, center.y + h * 1.55), pos2(center.x + w, center.y + h * 0.35)],
        stroke,
    );
}

pub fn draw_shield(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let w = size * 0.34;
    let h = size * 0.42;
    let stroke = Stroke::new(1.5_f32, color);
    let pts = [
        pos2(center.x, center.y - h),
        pos2(center.x + w, center.y - h * 0.55),
        pos2(center.x + w * 0.85, center.y + h * 0.25),
        pos2(center.x, center.y + h),
        pos2(center.x - w * 0.85, center.y + h * 0.25),
        pos2(center.x - w, center.y - h * 0.55),
    ];
    for i in 0..pts.len() {
        painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], stroke);
    }
}

pub fn draw_refresh(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.34;
    let stroke = Stroke::new(1.5_f32, color);
    let steps = 16;
    for i in 0..steps {
        let a0 = (i as f32 / steps as f32) * std::f32::consts::TAU * 0.78 - 0.3;
        let a1 = ((i + 1) as f32 / steps as f32) * std::f32::consts::TAU * 0.78 - 0.3;
        painter.line_segment(
            [
                pos2(center.x + a0.cos() * r, center.y + a0.sin() * r),
                pos2(center.x + a1.cos() * r, center.y + a1.sin() * r),
            ],
            stroke,
        );
    }
    let tip = pos2(center.x + (-0.3_f32).cos() * r, center.y + (-0.3_f32).sin() * r);
    painter.line_segment([tip, pos2(tip.x - 4.0, tip.y - 1.5)], stroke);
    painter.line_segment([tip, pos2(tip.x + 0.5, tip.y - 4.5)], stroke);
}

pub fn draw_eye(painter: &Painter, center: Pos2, size: f32, color: Color32, hidden: bool) {
    let w = size * 0.45;
    let h = size * 0.27;
    let stroke = Stroke::new(1.5_f32, color);
    let steps = 10;

    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let x0 = center.x - w + t0 * (2.0 * w);
        let x1 = center.x - w + t1 * (2.0 * w);
        let y0 = (t0 * std::f32::consts::PI).sin() * h;
        let y1 = (t1 * std::f32::consts::PI).sin() * h;
        painter.line_segment([pos2(x0, center.y - y0), pos2(x1, center.y - y1)], stroke);
        painter.line_segment([pos2(x0, center.y + y0), pos2(x1, center.y + y1)], stroke);
    }

    painter.circle_stroke(center, size * 0.14, stroke);
    if hidden {
        let d = size * 0.36;
        painter.line_segment(
            [pos2(center.x - d, center.y + d), pos2(center.x + d, center.y - d)],
            stroke,
        );
    }
}

pub fn draw_overlay_icon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(1.4_f32, color);
    let outer = Rect::from_center_size(center, vec2(size * 0.78, size * 0.62));
    painter.rect_stroke(outer, 2.5, stroke);
    let inner = Rect::from_min_max(
        pos2(outer.center().x, outer.center().y - 0.5),
        pos2(outer.right() - 2.0, outer.bottom() - 2.0),
    );
    painter.rect_filled(inner, 1.5, color);
}

pub fn draw_pin(painter: &Painter, center: Pos2, size: f32, color: Color32, pinned: bool) {
    let stroke = Stroke::new(1.5_f32, color);
    let r = size * 0.24;
    if pinned {
        painter.circle_filled(pos2(center.x, center.y - r * 0.4), r * 0.85, color);
    } else {
        painter.circle_stroke(pos2(center.x, center.y - r * 0.4), r * 0.85, stroke);
    }
    painter.line_segment(
        [pos2(center.x, center.y + r * 0.4), pos2(center.x, center.y + size * 0.38)],
        stroke,
    );
}

pub fn draw_check_circle(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    painter.circle_stroke(center, size * 0.38, stroke);
    let r = size * 0.18;
    painter.line_segment(
        [pos2(center.x - r, center.y + r * 0.1), pos2(center.x - r * 0.2, center.y + r * 0.85)],
        stroke,
    );
    painter.line_segment(
        [pos2(center.x - r * 0.2, center.y + r * 0.85), pos2(center.x + r * 1.15, center.y - r * 0.65)],
        stroke,
    );
}

pub fn draw_alert_circle(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    painter.circle_stroke(center, size * 0.38, stroke);
    painter.line_segment(
        [pos2(center.x, center.y - size * 0.18), pos2(center.x, center.y + size * 0.08)],
        stroke,
    );
    painter.circle_filled(pos2(center.x, center.y + size * 0.21), 1.0, color);
}

pub fn draw_minimize(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let half = size * 0.32;
    painter.line_segment(
        [pos2(center.x - half, center.y + 1.0), pos2(center.x + half, center.y + 1.0)],
        Stroke::new(1.5_f32, color),
    );
}

pub fn draw_maximize(painter: &Painter, center: Pos2, size: f32, color: Color32, maximized: bool) {
    let stroke = Stroke::new(1.4_f32, color);
    if maximized {
        let back = Rect::from_center_size(pos2(center.x + 1.5, center.y - 1.5), Vec2::splat(size * 0.48));
        let front = Rect::from_center_size(pos2(center.x - 1.5, center.y + 1.5), Vec2::splat(size * 0.48));
        painter.rect_stroke(back, 1.5, stroke);
        painter.rect_filled(front, 1.5, Color32::from_rgb(25, 25, 28));
        painter.rect_stroke(front, 1.5, stroke);
    } else {
        let box_rect = Rect::from_center_size(center, Vec2::splat(size * 0.56));
        painter.rect_stroke(box_rect, 1.5, stroke);
    }
}

pub fn draw_close(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let d = size * 0.28;
    let stroke = Stroke::new(1.5_f32, color);
    painter.line_segment([pos2(center.x - d, center.y - d), pos2(center.x + d, center.y + d)], stroke);
    painter.line_segment([pos2(center.x + d, center.y - d), pos2(center.x - d, center.y + d)], stroke);
}

pub fn draw_users(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(1.4_f32, color);
    painter.circle_stroke(pos2(center.x - size * 0.12, center.y - size * 0.16), size * 0.18, stroke);
    painter.line_segment(
        [
            pos2(center.x - size * 0.38, center.y + size * 0.34),
            pos2(center.x - size * 0.24, center.y + size * 0.12),
        ],
        stroke,
    );
    painter.line_segment(
        [
            pos2(center.x - size * 0.24, center.y + size * 0.12),
            pos2(center.x + size * 0.04, center.y + size * 0.12),
        ],
        stroke,
    );
    painter.line_segment(
        [
            pos2(center.x + size * 0.04, center.y + size * 0.12),
            pos2(center.x + size * 0.16, center.y + size * 0.34),
        ],
        stroke,
    );
    painter.circle_stroke(pos2(center.x + size * 0.24, center.y - size * 0.12), size * 0.13, stroke);
    painter.line_segment(
        [
            pos2(center.x + size * 0.24, center.y + size * 0.10),
            pos2(center.x + size * 0.42, center.y + size * 0.32),
        ],
        stroke,
    );
}

pub fn draw_gear(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(1.4_f32, color);
    painter.circle_stroke(center, size * 0.16, stroke);
    painter.circle_stroke(center, size * 0.32, stroke);
    for i in 0..6 {
        let a = (i as f32 / 6.0) * std::f32::consts::TAU;
        let inner = pos2(center.x + a.cos() * size * 0.32, center.y + a.sin() * size * 0.32);
        let outer = pos2(center.x + a.cos() * size * 0.44, center.y + a.sin() * size * 0.44);
        painter.line_segment([inner, outer], stroke);
    }
}

pub fn draw_play(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.34;
    let pts = vec![
        pos2(center.x - r * 0.65, center.y - r),
        pos2(center.x + r * 0.95, center.y),
        pos2(center.x - r * 0.65, center.y + r),
    ];
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

pub fn draw_plus(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.34;
    let stroke = Stroke::new(1.7_f32, color);
    painter.line_segment([pos2(center.x - r, center.y), pos2(center.x + r, center.y)], stroke);
    painter.line_segment([pos2(center.x, center.y - r), pos2(center.x, center.y + r)], stroke);
}

pub fn draw_more_horiz(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let step = size * 0.25;
    let rad = (size * 0.085).max(1.3);
    painter.circle_filled(pos2(center.x - step, center.y), rad, color);
    painter.circle_filled(center, rad, color);
    painter.circle_filled(pos2(center.x + step, center.y), rad, color);
}

pub fn draw_rank_hex(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.42;
    let mut hex = Vec::with_capacity(6);
    for i in 0..6 {
        let a = (i as f32 / 6.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        hex.push(pos2(center.x + a.cos() * r, center.y + a.sin() * r));
    }
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 34);
    painter.add(egui::Shape::convex_polygon(hex, fill, Stroke::new(1.5_f32, color)));

    let ir = r * 0.48;
    let inner = vec![
        pos2(center.x, center.y - ir),
        pos2(center.x + ir * 0.78, center.y),
        pos2(center.x, center.y + ir),
        pos2(center.x - ir * 0.78, center.y),
    ];
    painter.add(egui::Shape::convex_polygon(inner, color, Stroke::NONE));
}
