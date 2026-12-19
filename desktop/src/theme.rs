// Visual language for Mem0 Monitor: a compact instrument panel.
// Warm carbon surfaces, cream type, acid-lime signal, hairline rules and
// procedurally drawn icons/charts instead of boxed generic dashboard cards.
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, RichText, Stroke,
    Ui, Vec2,
};
use std::sync::Arc;

pub const INK: Color32 = Color32::from_rgb(9, 11, 10);
pub const SURFACE: Color32 = Color32::from_rgb(14, 17, 15);
pub const CARD: Color32 = Color32::from_rgb(19, 24, 21);
pub const CARD_HI: Color32 = Color32::from_rgb(27, 35, 30);
pub const RULE: Color32 = Color32::from_rgb(38, 48, 42);
pub const RULE_SOFT: Color32 = Color32::from_rgb(27, 34, 30);
pub const TEXT: Color32 = Color32::from_rgb(233, 230, 219);
pub const DIM: Color32 = Color32::from_rgb(139, 151, 141);
pub const FAINT: Color32 = Color32::from_rgb(88, 99, 92);
pub const LIME: Color32 = Color32::from_rgb(214, 255, 107);
pub const LIME_DIM: Color32 = Color32::from_rgb(132, 158, 74);
pub const CORAL: Color32 = Color32::from_rgb(255, 138, 76);
pub const MINT: Color32 = Color32::from_rgb(110, 231, 168);
pub const GOLD: Color32 = Color32::from_rgb(255, 200, 87);
pub const RED: Color32 = Color32::from_rgb(255, 107, 107);
pub const CYAN: Color32 = Color32::from_rgb(88, 199, 214);

pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    load_font(
        &mut fonts,
        FontFamily::Proportional,
        "bahnschrift",
        &[
            r"C:\Windows\Fonts\bahnschrift.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
        ],
    );
    load_font(
        &mut fonts,
        FontFamily::Monospace,
        "cascadia",
        &[
            r"C:\Windows\Fonts\CascadiaMono.ttf",
            r"C:\Windows\Fonts\consola.ttf",
        ],
    );
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = INK;
    v.window_fill = SURFACE;
    v.extreme_bg_color = Color32::from_rgb(6, 8, 7);
    v.faint_bg_color = CARD;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(214, 255, 107, 34);
    v.selection.stroke = Stroke::new(1.0, LIME);
    v.widgets.noninteractive.bg_fill = SURFACE;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, RULE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, DIM);
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, RULE);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.bg_fill = CARD_HI;
    v.widgets.hovered.weak_bg_fill = CARD_HI;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(150, 180, 75));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.active.bg_fill = Color32::from_rgb(42, 54, 44);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(42, 54, 44);
    v.widgets.active.bg_stroke = Stroke::new(1.0, LIME);
    v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.open.bg_fill = CARD_HI;
    let radius = CornerRadius::same(4);
    v.widgets.noninteractive.corner_radius = radius;
    v.widgets.inactive.corner_radius = radius;
    v.widgets.hovered.corner_radius = radius;
    v.widgets.active.corner_radius = radius;
    v.widgets.open.corner_radius = radius;
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(9.0, 4.0);
        style.spacing.interact_size.y = 24.0;
        style.spacing.window_margin = egui::Margin::same(10);
        style.text_styles.insert(
            egui::TextStyle::Body,
            FontId::new(13.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            FontId::new(11.5, FontFamily::Monospace),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            FontId::new(10.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Monospace,
            FontId::new(11.0, FontFamily::Monospace),
        );
        style.text_styles.insert(
            egui::TextStyle::Heading,
            FontId::new(20.0, FontFamily::Proportional),
        );
    });
}

fn load_font(fonts: &mut egui::FontDefinitions, family: FontFamily, name: &str, paths: &[&str]) {
    for path in paths {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                name.to_string(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(family.clone())
                .or_default()
                .insert(0, name.to_string());
            return;
        }
    }
}

pub fn disp(size: f32, _color: Color32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn mono_id(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn mono(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).family(FontFamily::Monospace).size(size).color(color)
}

pub fn body(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).family(FontFamily::Proportional).size(size).color(color)
}

pub fn caps(text: &str) -> RichText {
    mono(text.to_uppercase(), 9.0, DIM)
}

pub fn tint(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub fn panel_frame(fill: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, RULE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::same(16))
}

/// Horizontal hairline spanning the current ui width.
pub fn rule(ui: &mut Ui, color: Color32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), egui::Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, color));
}

/// Rough character budget for a proportional Bahnschrift label of `size`.
pub fn fit_chars(px: f32, size: f32) -> usize {
    ((px / (size * 0.55)).floor() as usize).max(4)
}

pub fn truncate(text: &str, max_chars: usize) -> String {
    let clean = text.replace(['\r', '\n', '\t'], " ");
    let trimmed = clean.trim();
    let mut out = String::with_capacity(max_chars.min(trimmed.len()) + 3);
    let mut chars = trimmed.chars();
    for _ in 0..max_chars {
        match chars.next() {
            Some(c) => out.push(c),
            None => return out,
        }
    }
    if chars.next().is_some() {
        out.push_str("...");
    }
    out
}

/// Draws a compact uppercase mono pill and returns its bounding rect.
pub fn paint_pill(p: &Painter, pos: Pos2, text: &str, color: Color32, filled: bool) -> Rect {
    let galley = p.layout_no_wrap(text.to_uppercase(), mono_id(8.8), if filled { INK } else { color });
    let size = galley.size() + Vec2::new(12.0, 5.0);
    let rect = Rect::from_min_size(pos, size);
    if filled {
        p.rect_filled(rect, CornerRadius::same(3), color);
    } else {
        p.rect_filled(rect, CornerRadius::same(3), tint(color, 18));
        p.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.0, tint(color, 95)),
            egui::StrokeKind::Inside,
        );
    }
    p.galley(
        rect.center() - galley.size() / 2.0,
        galley,
        if filled { INK } else { color },
    );
    rect
}

pub fn pill_width(p: &Painter, text: &str) -> f32 {
    let galley = p.layout_no_wrap(text.to_uppercase(), mono_id(8.8), TEXT);
    galley.size().x + 12.0
}

pub fn draw_arc(p: &Painter, center: Pos2, radius: f32, a0: f32, a1: f32, stroke: Stroke) {
    let sweep = (a1 - a0).abs();
    let n = ((sweep * radius / 2.5).ceil() as usize).clamp(3, 72);
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * (i as f32 / n as f32);
            center + Vec2::new(a.cos(), a.sin()) * radius
        })
        .collect();
    p.add(egui::Shape::line(pts, stroke));
}

pub fn pulse_dot(p: &Painter, center: Pos2, color: Color32, now: f32) {
    p.circle_filled(center, 3.6, color);
    let phase = (now * 0.9) % 1.0;
    let radius = 4.0 + phase * 8.0;
    let alpha = ((1.0 - phase) * 90.0) as u8;
    p.circle_stroke(center, radius, Stroke::new(1.2, tint(color, alpha)));
}

/// Brand glyph: three instrument "eyes".
pub fn brand_glyph(p: &Painter, center: Pos2, color: Color32) {
    p.circle_stroke(center, 11.5, Stroke::new(1.0, tint(color, 55)));
    p.circle_stroke(center, 8.5, Stroke::new(1.0, tint(color, 35)));
    let eyes = [(-5.2f32, 2.0f32), (0.0, 2.9), (5.2, 2.0)];
    for (dx, r) in eyes {
        p.circle_filled(center + Vec2::new(dx, 0.0), r, color);
    }
    p.circle_filled(center, 1.3, INK);
}

/// Procedural nav icons drawn in a 24x24 box around `center`.
pub fn nav_icon(p: &Painter, center: Pos2, kind: u8, color: Color32) {
    let s = Stroke::new(1.5, color);
    match kind {
        0 => {
            // Overview: 2x2 cells, one active
            let off = 4.2;
            let cell = 5.2;
            for (i, (dx, dy)) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
                .iter()
                .enumerate()
            {
                let r = Rect::from_center_size(
                    center + Vec2::new(dx * off, dy * off),
                    Vec2::splat(cell),
                );
                if i == 0 {
                    p.rect_filled(r, CornerRadius::same(1), color);
                } else {
                    p.rect_stroke(r, CornerRadius::same(1), s, egui::StrokeKind::Inside);
                }
            }
        }
        1 => {
            // Memories: ledger lines with markers
            for (i, dy) in [-5.0f32, 0.0, 5.0].iter().enumerate() {
                p.circle_filled(center + Vec2::new(-6.5, *dy), 1.15, color);
                let end = match i {
                    0 => 6.5,
                    1 => 4.0,
                    _ => 5.5,
                };
                p.line_segment(
                    [
                        center + Vec2::new(-3.0, *dy),
                        center + Vec2::new(end, *dy),
                    ],
                    Stroke::new(1.4, color),
                );
            }
        }
        2 => {
            // Requests: pulse trace
            let pts = [
                (-7.0, 1.5),
                (-3.5, 1.5),
                (-1.5, -5.5),
                (1.5, 6.0),
                (3.8, 0.0),
                (7.0, 0.0),
            ]
            .iter()
            .map(|(x, y)| center + Vec2::new(*x, *y))
            .collect();
            p.add(egui::Shape::line(pts, s));
        }
        3 => {
            // Entities: nodes and links
            let a = center + Vec2::new(0.0, -6.0);
            let b = center + Vec2::new(-6.0, 4.5);
            let c = center + Vec2::new(6.0, 4.5);
            p.line_segment([a, b], Stroke::new(1.2, tint(color, 150)));
            p.line_segment([a, c], Stroke::new(1.2, tint(color, 150)));
            p.line_segment([b, c], Stroke::new(1.2, tint(color, 150)));
            p.circle_filled(a, 2.4, color);
            p.circle_filled(b, 2.1, color);
            p.circle_filled(c, 2.1, color);
        }
        4 => {
            // Settings: sliders
            for (y, knob) in [(-4.0f32, -2.5f32), (4.0, 3.0)] {
                p.line_segment(
                    [
                        center + Vec2::new(-7.0, y),
                        center + Vec2::new(7.0, y),
                    ],
                    Stroke::new(1.4, color),
                );
                p.circle_filled(center + Vec2::new(knob, y), 2.3, INK);
                p.circle_stroke(center + Vec2::new(knob, y), 2.3, Stroke::new(1.5, color));
            }
        }
        5 => {
            // VPS: two stacked server trays with LEDs
            for (dy, led) in [(-3.6f32, 3.0f32), (3.2, -1.5f32)] {
                let tray = Rect::from_min_size(
                    center + Vec2::new(-7.5, dy - 2.2),
                    Vec2::new(15.0, 4.8),
                );
                p.rect_stroke(
                    tray,
                    CornerRadius::same(1),
                    Stroke::new(1.2, color),
                    egui::StrokeKind::Inside,
                );
                p.circle_filled(center + Vec2::new(led, dy + 0.2), 1.05, color);
            }
        }
        _ => {}
    }
}

/// Small painted button used across the app.
pub fn text_button(ui: &mut Ui, label: &str, color: Color32) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), mono_id(9.5), color);
    let size = Vec2::new(galley.size().x + 18.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hov = resp.hovered();
    let p = ui.painter_at(rect);
    let bg = if hov { CARD_HI } else { CARD };
    p.rect_filled(rect, CornerRadius::same(4), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, if hov { color } else { RULE }),
        egui::StrokeKind::Inside,
    );
    p.galley(
        rect.center() - galley.size() / 2.0,
        galley,
        if hov { color } else { TEXT },
    );
    resp
}

pub fn primary_button(ui: &mut Ui, label: &str) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), mono_id(10.0), INK);
    let size = Vec2::new(galley.size().x + 26.0, 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter_at(rect);
    let fill = if resp.hovered() {
        Color32::from_rgb(230, 255, 150)
    } else {
        LIME
    };
    p.rect_filled(rect, CornerRadius::same(4), fill);
    p.galley(rect.center() - galley.size() / 2.0, galley, INK);
    resp
}

pub fn switch(ui: &mut Ui, on: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, 16.0), egui::Sense::click());
    let p = ui.painter_at(rect);
    let track = Rect::from_center_size(rect.center(), Vec2::new(28.0, 14.0));
    if on {
        p.rect_filled(track, CornerRadius::same(7), tint(LIME, 60));
        p.rect_stroke(
            track,
            CornerRadius::same(7),
            Stroke::new(1.0, LIME_DIM),
            egui::StrokeKind::Inside,
        );
    } else {
        p.rect_filled(track, CornerRadius::same(7), CARD);
        p.rect_stroke(
            track,
            CornerRadius::same(7),
            Stroke::new(1.0, RULE),
            egui::StrokeKind::Inside,
        );
    }
    let knob_x = if on {
        track.right() - 8.0
    } else {
        track.left() + 8.0
    };
    p.circle_filled(Pos2::new(knob_x, track.center().y), 4.2, if on { LIME } else { DIM });
    resp
}

pub fn paint_caps(p: &Painter, pos: Pos2, text: &str, color: Color32) {
    p.text(
        pos,
        Align2::LEFT_TOP,
        text.to_uppercase(),
        mono_id(8.8),
        color,
    );
}
