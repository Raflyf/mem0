//! Lightweight ambient motion for themed backgrounds: sakura petals and
//! rising embers. Everything is painted analytically per frame on a
//! non-interactive layer and pauses when the window is hidden.
use crate::theme::{self, AmbientKind, ThemeId};
use eframe::egui::{self, Color32, LayerId, Order, Painter, Pos2, Shape, Stroke, Vec2};

pub fn paint(ctx: &egui::Context, theme: ThemeId, now: f32) {
    let kind = theme.ambient();
    if kind == AmbientKind::None {
        return;
    }
    let rect = ctx.content_rect();
    if rect.width() < 40.0 || rect.height() < 40.0 {
        return;
    }
    let painter = ctx
        .layer_painter(LayerId::new(Order::Background, egui::Id::unique("ambient_fx")))
        .with_clip_rect(rect);
    match kind {
        AmbientKind::Petals => paint_petals(&painter, rect, now),
        AmbientKind::Embers => paint_embers(&painter, rect, now),
        AmbientKind::Stars => paint_stars(&painter, rect, now),
        AmbientKind::None => {}
    }
}

fn hash(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B1) ^ salt.wrapping_mul(0x85EB_CA77);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0x00FF_FFFF) as f32 / 0x0100_0000 as f32
}

// ---------------------------------------------------------------------------
// Sakura petals
// ---------------------------------------------------------------------------

const PETAL_BODY: [(f32, f32); 10] = [
    (-0.96, 0.0),
    (-0.56, 0.40),
    (-0.08, 0.56),
    (0.42, 0.44),
    (0.84, 0.18),
    (1.0, 0.0),
    (0.84, -0.18),
    (0.42, -0.44),
    (-0.08, -0.56),
    (-0.56, -0.40),
];

const PETAL_LIGHT: [(f32, f32); 8] = [
    (-0.58, 0.0),
    (-0.30, 0.24),
    (0.06, 0.30),
    (0.42, 0.20),
    (0.68, 0.04),
    (0.42, -0.16),
    (0.06, -0.26),
    (-0.30, -0.20),
];

fn transform(
    center: Pos2,
    pts: &[(f32, f32)],
    len: f32,
    wid: f32,
    angle: f32,
    offset: Vec2,
) -> Vec<Pos2> {
    let (sin, cos) = angle.sin_cos();
    pts.iter()
        .map(|&(a, b)| {
            let lx = a * len;
            let ly = b * wid;
            let x = lx * cos - ly * sin;
            let y = lx * sin + ly * cos;
            center + offset + Vec2::new(x, y)
        })
        .collect()
}

fn paint_petals(p: &Painter, rect: egui::Rect, t: f32) {
    let count = ((rect.width() / 54.0).round() as usize).clamp(14, 30);
    let margin = 28.0;
    let span = rect.height() + margin * 2.0;
    let mut order: Vec<(usize, f32)> = (0..count).map(|i| (i, hash(i as u32, 11))).collect();
    order.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

    let pale = Color32::from_rgb(255, 226, 237);
    let deep = Color32::from_rgb(247, 148, 184);
    let edge = Color32::from_rgb(216, 102, 146);

    for (i, z_raw) in order {
        let idx = i as u32;
        let z = 0.32 + z_raw * 0.68; // depth: far petals small/slow/faint
        let speed = 24.0 + 30.0 * z;
        let phase = hash(idx, 37) * std::f32::consts::TAU;
        let travel = (t * speed + hash(idx, 23) * span) % span;
        let y = rect.top() - margin + travel;
        let sway_speed = 0.45 + 0.55 * hash(idx, 31);
        let sway_amp = 8.0 + 20.0 * z;
        let wind = hash(idx, 47) * (rect.width() + 60.0) - 30.0;
        let x = rect.left()
            + wind
            + sway_amp * (t * sway_speed + phase).sin()
            + 10.0 * (t * 0.17 + phase * 1.7).sin();
        let angle = t * (0.45 + 0.8 * hash(idx, 53)) + phase;
        let tumble_speed = 1.1 + 1.5 * hash(idx, 61);
        let flutter = 0.26 + 0.74 * (t * tumble_speed + phase * 0.8).cos().abs();
        let len = 6.0 + 7.0 * z;
        let wid = len * 0.62 * flutter;
        let center = Pos2::new(x, y);
        let breath = 0.80 + 0.20 * (t * (0.7 + hash(idx, 71)) + phase).sin();
        let alpha = ((0.30 + 0.56 * z) * breath * 255.0) as u8;
        let mix = hash(idx, 73);
        let body = theme::lerp_color(pale, deep, mix * 0.82);

        if z > 0.62 {
            let shadow = transform(
                center,
                &PETAL_BODY,
                len * 1.04,
                wid * 1.04,
                angle,
                Vec2::new(1.6, 2.4),
            );
            p.add(Shape::convex_polygon(
                shadow,
                Color32::from_rgba_unmultiplied(120, 48, 82, alpha / 7),
                Stroke::NONE,
            ));
        }

        let outline = transform(center, &PETAL_BODY, len, wid, angle, Vec2::ZERO);
        let fill = Color32::from_rgba_unmultiplied(body.r(), body.g(), body.b(), alpha);
        let stroke_alpha = (alpha as f32 * 0.52) as u8;
        p.add(Shape::convex_polygon(
            outline,
            fill,
            Stroke::new(
                0.7,
                Color32::from_rgba_unmultiplied(edge.r(), edge.g(), edge.b(), stroke_alpha),
            ),
        ));

        // Soft highlight on the petal shoulder for a two-tone silk look.
        if alpha > 70 {
            let light = transform(
                center,
                &PETAL_LIGHT,
                len * 0.86,
                wid * 0.82,
                angle,
                Vec2::new(0.0, 0.0),
            );
            p.add(Shape::convex_polygon(
                light,
                Color32::from_rgba_unmultiplied(255, 245, 249, ((alpha as f32) * 0.34) as u8),
                Stroke::NONE,
            ));
        }

        // Fine centre vein from base toward the tip.
        if z > 0.5 {
            let (sin, cos) = angle.sin_cos();
            let axis = Vec2::new(cos, sin) * len;
            let a = center - axis * 0.72;
            let b = center + axis * 0.55;
            p.line_segment(
                [a, b],
                Stroke::new(
                    0.6,
                    Color32::from_rgba_unmultiplied(
                        edge.r(),
                        edge.g(),
                        edge.b(),
                        (alpha as f32 * 0.35) as u8,
                    ),
                ),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Sapphire night sky: gentle twinkling stars and occasional shooting stars
// ---------------------------------------------------------------------------

fn paint_stars(p: &Painter, rect: egui::Rect, t: f32) {
    let count = ((rect.width() * rect.height()) / 28000.0) as usize;
    let count = count.clamp(34, 78);
    for i in 0..count {
        let idx = i as u32;
        let x = rect.left() + hash(idx, 301) * rect.width();
        // Slightly denser toward the top of the window like a real night sky.
        let y = rect.top() + hash(idx, 303).powf(1.18) * rect.height();
        let phase = hash(idx, 305) * std::f32::consts::TAU;
        let speed = 0.22 + 0.55 * hash(idx, 307);
        let z = hash(idx, 309);
        let twinkle = 0.52 + 0.48 * (t * speed + phase).sin();
        let alpha = (twinkle * (30.0 + 105.0 * z)) as u8;
        let radius = 0.55 + 1.25 * z * z;
        let color = if hash(idx, 311) > 0.74 {
            Color32::from_rgb(186, 214, 255)
        } else {
            Color32::from_rgb(238, 245, 255)
        };
        let c = Pos2::new(x, y);
        p.circle_filled(
            c,
            radius,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
        );
        if z > 0.70 && twinkle > 0.62 {
            p.circle_filled(
                c,
                radius * 3.2,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha / 8),
            );
            let arm = radius * 4.4;
            let cross = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha / 3);
            if z > 0.86 {
                p.line_segment(
                    [Pos2::new(x - arm, y), Pos2::new(x + arm, y)],
                    Stroke::new(0.7, cross),
                );
                p.line_segment(
                    [Pos2::new(x, y - arm), Pos2::new(x, y + arm)],
                    Stroke::new(0.7, cross),
                );
            }
        }
    }

    // Shooting stars: at most two brief meteors on staggered cycles.
    let period = 6.8f32;
    let duration = 0.9f32;
    for idx in 0..2u32 {
        let shift = if idx == 0 { 0.9 } else { 4.3 };
        let local = t + shift;
        let cycle = (local / period).floor();
        let u = (local % period) / duration;
        if u > 1.0 {
            continue;
        }
        let seed = (cycle as u32).wrapping_mul(17).wrapping_add(idx * 31 + 7);
        let dir = if hash(seed, 401) > 0.5 { 1.0f32 } else { -1.0 };
        let sx = rect.left() + (0.14 + 0.72 * hash(seed, 403)) * rect.width();
        let sy = rect.top() + (0.04 + 0.34 * hash(seed, 405)) * rect.height();
        let travel = 170.0 + 110.0 * hash(seed, 407);
        let slope = 0.48 + 0.22 * hash(seed, 409);
        let dx = dir * travel;
        let dy = travel * slope;
        let head = Pos2::new(sx + dx * u, sy + dy * u);
        let tail_px = 78.0 + 66.0 * hash(seed, 411);
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let dirv = Vec2::new(dx / len, dy / len);
        let tail = Pos2::new(head.x - dirv.x * tail_px, head.y - dirv.y * tail_px);
        let fade = if u < 0.16 {
            u / 0.16
        } else if u > 0.62 {
            ((1.0 - u) / 0.38).max(0.0)
        } else {
            1.0
        };
        if fade <= 0.01 {
            continue;
        }
        let base_alpha = (fade * 205.0) as u8;
        let segments = 9;
        for k in 0..segments {
            let t0 = k as f32 / segments as f32;
            let t1 = (k + 1) as f32 / segments as f32;
            let a = tail.lerp(head, t0);
            let b = tail.lerp(head, t1);
            let alpha = (base_alpha as f32 * t1 * t1) as u8;
            p.line_segment(
                [a, b],
                Stroke::new(
                    0.8 + 1.3 * t1,
                    Color32::from_rgba_unmultiplied(188, 216, 255, alpha),
                ),
            );
        }
        p.circle_filled(
            head,
            6.0,
            Color32::from_rgba_unmultiplied(170, 204, 255, base_alpha / 9),
        );
        p.circle_filled(
            head,
            2.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, base_alpha),
        );
    }
}

// ---------------------------------------------------------------------------
// Rising warm embers
// ---------------------------------------------------------------------------

fn paint_embers(p: &Painter, rect: egui::Rect, t: f32) {
    let count = ((rect.width() / 46.0).round() as usize).clamp(16, 32);
    let margin = 30.0;
    let span = rect.height() + margin * 2.0;
    let gold = Color32::from_rgb(255, 196, 116);
    let coral = Color32::from_rgb(255, 138, 96);
    for i in 0..count {
        let idx = i as u32;
        let z = 0.3 + hash(idx, 201) * 0.7;
        let speed = 12.0 + 26.0 * z;
        let offset = hash(idx, 203) * span;
        let travel = (t * speed + offset) % span;
        let y = rect.bottom() + margin - travel;
        let u = travel / span;
        let envelope = (u * std::f32::consts::PI).sin().powf(0.8);
        let x = rect.left()
            + hash(idx, 207) * rect.width()
            + (10.0 + 18.0 * z) * (t * (0.28 + 0.4 * hash(idx, 209)) + hash(idx, 211) * std::f32::consts::TAU).sin();
        let wobble = 0.65 + 0.35 * (t * (1.1 + hash(idx, 213) * 1.7) + hash(idx, 215) * std::f32::consts::TAU).sin();
        let alpha = (envelope * wobble * (60.0 + 115.0 * z)) as u8;
        if alpha < 4 {
            continue;
        }
        let color = theme::lerp_color(gold, coral, hash(idx, 217));
        let radius = 0.9 + 2.0 * z * hash(idx, 219).max(0.35);
        let center = Pos2::new(x, y);
        p.circle_filled(
            center,
            radius * 3.6,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha / 8),
        );
        p.circle_filled(
            center,
            radius,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
        );
        if z > 0.72 {
            let tail = Pos2::new(x, y + radius * 3.4);
            p.line_segment(
                [center, tail],
                Stroke::new(
                    (radius * 0.7).max(0.8),
                    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha / 3),
                ),
            );
        }
    }
}
