// Custom-painted interactive rows, charts and controls for Mem0 Monitor.
use crate::model::*;
use crate::theme::*;
use chrono::{Duration, Local, NaiveDate};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Rangef, Response, RichText, Sense, Stroke, Ui, Vec2,
};
use std::f32::consts::{FRAC_PI_2, TAU};

pub fn kind_color(kind: &str) -> Color32 {
    match kind {
        "error_resolution" => col_red(),
        "decision" => col_cyan(),
        "implementation" => col_accent(),
        "verification" => col_mint(),
        "session_summary" | "session_digest" => col_gold(),
        "auto_capture" => col_accent(),
        "user" => col_mint(),
        "agent" => col_gold(),
        "app" => col_cyan(),
        "run" => col_coral(),
        _ => col_dim(),
    }
}

pub fn status_color(code: u16) -> Color32 {
    match code {
        200..=299 => col_mint(),
        300..=399 => col_cyan(),
        400..=499 => col_gold(),
        _ => col_red(),
    }
}

pub fn method_color(method: &str) -> Color32 {
    match method.to_uppercase().as_str() {
        "GET" => col_mint(),
        "POST" => col_accent(),
        "PUT" | "PATCH" => col_gold(),
        "DELETE" => col_red(),
        _ => col_dim(),
    }
}

pub fn latency_color(ms: f64) -> Color32 {
    if ms >= 1000.0 {
        col_red()
    } else if ms >= 300.0 {
        col_gold()
    } else {
        col_accent_dim()
    }
}

/// Circular refresh control. Lime arc shows time left before the next auto refresh.
pub fn refresh_ring(ui: &mut Ui, loading: bool, progress: f32, now: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(34.0, 34.0), Sense::click());
    let p = ui.painter_at(rect);
    let c = rect.center();
    if resp.hovered() {
        p.circle_filled(c, 16.0, col_card_hi());
    }
    p.circle_stroke(c, 13.0, Stroke::new(1.2, col_rule()));
    if loading {
        let a = now * 5.5;
        draw_arc(&p, c, 13.0, a, a + 2.1, Stroke::new(1.8, col_accent()));
        draw_arc(
            &p,
            c,
            13.0,
            a + 2.8,
            a + 3.4,
            Stroke::new(1.8, tint(col_accent(), 90)),
        );
    } else {
        let frac = (1.0 - progress).clamp(0.0, 1.0);
        if frac > 0.01 {
            draw_arc(
                &p,
                c,
                13.0,
                -FRAC_PI_2,
                -FRAC_PI_2 + frac * TAU,
                Stroke::new(1.8, col_accent()),
            );
        }
        let col = if resp.hovered() {
            col_accent()
        } else {
            col_text()
        };
        draw_arc(&p, c, 5.2, 0.7, 5.1, Stroke::new(1.4, col));
        let a = 5.1f32;
        let tip = c + Vec2::new(a.cos(), a.sin()) * 5.2;
        p.circle_filled(tip, 1.5, col);
    }
    resp
}

pub const REQ_TIME_X: f32 = 12.0;
pub const REQ_METHOD_X: f32 = 86.0;
pub const REQ_PATH_X: f32 = 148.0;
const REQ_RIGHT_STATUS: f32 = 196.0;
const REQ_RIGHT_BAR: f32 = 74.0;
const REQ_RIGHT_TEXT: f32 = 12.0;

pub fn requests_header(ui: &mut Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, col_rule()),
    );
    let y = rect.center().y;
    paint_caps(
        &p,
        egui::pos2(rect.left() + REQ_TIME_X, y - 4.0),
        "time",
        col_faint(),
    );
    paint_caps(
        &p,
        egui::pos2(rect.left() + REQ_METHOD_X, y - 4.0),
        "method",
        col_faint(),
    );
    paint_caps(
        &p,
        egui::pos2(rect.left() + REQ_PATH_X, y - 4.0),
        "path",
        col_faint(),
    );
    paint_caps(
        &p,
        egui::pos2(rect.right() - REQ_RIGHT_STATUS, y - 4.0),
        "status",
        col_faint(),
    );
    paint_caps(
        &p,
        egui::pos2(rect.right() - 130.0, y - 4.0),
        "latency",
        col_faint(),
    );
    p.text(
        egui::pos2(rect.right() - REQ_RIGHT_TEXT, y),
        Align2::RIGHT_CENTER,
        "ms",
        mono_id(8.8),
        col_faint(),
    );
}

pub fn request_row(ui: &mut Ui, r: &RequestLog, max_latency: f64) -> Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
    let p = ui.painter_at(rect);
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(3), col_card());
    }
    p.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, col_rule_soft()),
    );
    let y = rect.center().y;
    p.text(
        egui::pos2(rect.left() + REQ_TIME_X, y),
        Align2::LEFT_CENTER,
        fmt_time_hms(r.created_at.as_deref()),
        mono_id(10.2),
        col_dim(),
    );
    p.text(
        egui::pos2(rect.left() + REQ_METHOD_X, y),
        Align2::LEFT_CENTER,
        r.method.to_uppercase(),
        mono_id(10.0),
        method_color(&r.method),
    );
    let path_max = (rect.right() - REQ_RIGHT_STATUS - 10.0 - (rect.left() + REQ_PATH_X)).max(40.0);
    p.text(
        egui::pos2(rect.left() + REQ_PATH_X, y),
        Align2::LEFT_CENTER,
        truncate(&r.path, fit_chars(path_max, 11.0)),
        mono_id(10.8),
        col_text(),
    );
    let status_x = rect.right() - REQ_RIGHT_STATUS;
    let sc = status_color(r.status_code);
    p.circle_filled(egui::pos2(status_x, y), 2.6, sc);
    p.text(
        egui::pos2(status_x + 10.0, y),
        Align2::LEFT_CENTER,
        r.status_code.to_string(),
        mono_id(10.2),
        sc,
    );
    let bar_right = rect.right() - REQ_RIGHT_BAR;
    let bar_left = bar_right - 56.0;
    let track = egui::Rect::from_min_size(
        egui::pos2(bar_left, y - 2.0),
        Vec2::new(bar_right - bar_left, 4.0),
    );
    p.rect_filled(track, CornerRadius::same(2), col_rule_soft());
    let frac = if max_latency > 1.0 {
        ((1.0 + r.latency_ms.max(0.0)).ln() / (1.0 + max_latency).ln()).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let fill_w = ((bar_right - bar_left) * frac).max(if r.latency_ms > 0.0 { 3.0 } else { 0.0 });
    if fill_w > 0.0 {
        let fill = egui::Rect::from_min_size(egui::pos2(bar_left, y - 2.0), Vec2::new(fill_w, 4.0));
        p.rect_filled(fill, CornerRadius::same(2), latency_color(r.latency_ms));
    }
    p.text(
        egui::pos2(rect.right() - REQ_RIGHT_TEXT, y),
        Align2::RIGHT_CENTER,
        format!("{:.1}", r.latency_ms),
        mono_id(10.2),
        if r.latency_ms >= 300.0 {
            latency_color(r.latency_ms)
        } else {
            col_dim()
        },
    );
    resp
}

pub fn entities_header(ui: &mut Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, col_rule()),
    );
    let y = rect.center().y - 4.0;
    paint_caps(&p, egui::pos2(rect.left() + 12.0, y), "type", col_faint());
    paint_caps(&p, egui::pos2(rect.left() + 86.0, y), "entity", col_faint());
    paint_caps(
        &p,
        egui::pos2(rect.right() - 234.0, y),
        "memories",
        col_faint(),
    );
    paint_caps(
        &p,
        egui::pos2(rect.right() - 86.0, y),
        "updated",
        col_faint(),
    );
}

pub fn entity_row(ui: &mut Ui, e: &Entity, max_count: u64) -> Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 42.0), Sense::click());
    let hover_t = anim_bool(ui.ctx(), resp.id.with("hover"), resp.hovered(), 0.13);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter_at(rect);
    if hover_t > 0.01 {
        p.rect_filled(rect, CornerRadius::same(4), tint(col_card(), (255.0 * hover_t) as u8));
        let bar_h = (rect.height() - 14.0) * ease_out_cubic(hover_t);
        p.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.center().y - bar_h * 0.5),
                Vec2::new(2.5, bar_h),
            ),
            CornerRadius::same(1),
            tint(col_accent(), (220.0 * hover_t) as u8),
        );
    }
    p.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, col_rule_soft()),
    );
    let y = rect.center().y;
    let kind = e.kind.as_deref().unwrap_or("node");
    paint_pill(
        &p,
        egui::pos2(rect.left() + 12.0, y - 8.5),
        kind,
        kind_color(kind),
        false,
    );
    let name = e.name.as_deref().unwrap_or(&e.id);
    let name_max = (rect.right() - 246.0 - (rect.left() + 86.0)).max(60.0);
    p.text(
        egui::pos2(rect.left() + 86.0, y),
        Align2::LEFT_CENTER,
        truncate(name, fit_chars(name_max, 12.0)),
        mono_id(11.8),
        col_text(),
    );
    let count = e.total_memories.unwrap_or(0);
    let bar_right = rect.right() - 152.0;
    let bar_left = rect.right() - 234.0;
    let track = egui::Rect::from_min_size(
        egui::pos2(bar_left, y - 2.0),
        Vec2::new(bar_right - bar_left, 4.0),
    );
    p.rect_filled(track, CornerRadius::same(2), col_rule_soft());
    let frac = if max_count > 0 {
        (count as f32 / max_count as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    if frac > 0.0 {
        let fill = egui::Rect::from_min_size(
            egui::pos2(bar_left, y - 2.0),
            Vec2::new(((bar_right - bar_left) * frac).max(2.0), 4.0),
        );
        p.rect_filled(fill, CornerRadius::same(2), kind_color(kind));
    }
    p.text(
        egui::pos2(rect.right() - 102.0, y),
        Align2::RIGHT_CENTER,
        fmt_count(count),
        mono_id(10.8),
        col_text(),
    );
    let updated = parse_iso(e.updated_at.as_deref())
        .map(|d| d.format("%b %d, %H:%M").to_string())
        .unwrap_or_else(|| "-".to_string());
    p.text(
        egui::pos2(rect.right() - 12.0, y),
        Align2::RIGHT_CENTER,
        updated,
        mono_id(9.6),
        col_dim(),
    );
    resp
}

/// Full memory ledger row (56px tall): time block, record text, metadata and kind pill.
pub fn memory_row(ui: &mut Ui, m: &Memory, selected: bool) -> Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 56.0), Sense::click());
    let hover_t = anim_bool(ui.ctx(), resp.id.with("hover"), resp.hovered(), 0.13);
    let sel_t = anim_bool(ui.ctx(), resp.id.with("sel"), selected, 0.18);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter_at(rect);
    let bg_t = hover_t.max(sel_t);
    if bg_t > 0.01 {
        let bg = lerp_color(col_card(), col_card_hi(), sel_t);
        p.rect_filled(rect, CornerRadius::same(4), tint(bg, (255.0 * bg_t) as u8));
        let bar_h = (rect.height() - 12.0) * ease_out_cubic(bg_t);
        p.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.center().y - bar_h * 0.5),
                Vec2::new(if selected { 3.0 } else { 2.0 }, bar_h),
            ),
            CornerRadius::same(1),
            tint(col_accent(), (255.0 * bg_t) as u8),
        );
    }
    p.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, col_rule_soft()),
    );
    let dt = parse_iso(m.created_at.as_deref());
    let (hm, md) = match dt {
        Some(d) => (d.format("%H:%M").to_string(), d.format("%b %d").to_string()),
        None => ("-".into(), "-".into()),
    };
    p.text(
        egui::pos2(rect.left() + 12.0, rect.top() + 20.0),
        Align2::LEFT_CENTER,
        hm,
        mono_id(12.6),
        if selected { col_accent() } else { col_text() },
    );
    p.text(
        egui::pos2(rect.left() + 12.0, rect.top() + 38.0),
        Align2::LEFT_CENTER,
        md,
        mono_id(8.8),
        col_faint(),
    );
    p.vline(
        rect.left() + 78.0,
        Rangef::new(rect.top() + 10.0, rect.bottom() - 10.0),
        Stroke::new(1.0, col_rule_soft()),
    );
    let kind = meta_str(m, "kind")
        .or_else(|| meta_str(m, "type"))
        .unwrap_or("record");
    let pw = pill_width(&p, kind);
    paint_pill(
        &p,
        egui::pos2(rect.right() - 12.0 - pw, rect.top() + 11.0),
        kind,
        kind_color(kind),
        selected,
    );
    let text_x = rect.left() + 92.0;
    let text_w = (rect.right() - 12.0 - pw - 10.0 - text_x).max(80.0);
    p.text(
        egui::pos2(text_x, rect.top() + 20.0),
        Align2::LEFT_CENTER,
        truncate(&m.memory, fit_chars(text_w, 12.2)),
        disp(12.2, col_text()),
        col_text(),
    );
    let mut parts: Vec<String> = Vec::new();
    if let Some(v) = &m.user_id {
        parts.push(format!("user {v}"));
    }
    if let Some(v) = &m.agent_id {
        parts.push(format!("agent {v}"));
    }
    if let Some(v) = &m.app_id {
        parts.push(format!("app {v}"));
    }
    if let Some(v) = meta_str(m, "session_id") {
        parts.push(format!("session {}", truncate(v, 16)));
    }
    p.text(
        egui::pos2(text_x, rect.top() + 38.0),
        Align2::LEFT_CENTER,
        truncate(
            &parts.join("  /  "),
            fit_chars(rect.right() - 12.0 - text_x, 9.0),
        ),
        mono_id(8.9),
        col_faint(),
    );
    resp
}

/// Compact clickable row used on the Overview ledger.
pub fn overview_memory_row(ui: &mut Ui, idx: usize, m: &Memory) -> Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 38.0), Sense::click());
    let hover_t = anim_bool(ui.ctx(), resp.id.with("hover"), resp.hovered(), 0.13);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter_at(rect);
    if hover_t > 0.01 {
        p.rect_filled(rect, CornerRadius::same(4), tint(col_card(), (255.0 * hover_t) as u8));
        let bar_h = (rect.height() - 14.0) * ease_out_cubic(hover_t);
        p.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.center().y - bar_h * 0.5),
                Vec2::new(2.0, bar_h),
            ),
            CornerRadius::same(1),
            tint(col_accent(), (220.0 * hover_t) as u8),
        );
    }
    p.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, col_rule_soft()),
    );
    let y = rect.center().y;
    p.text(
        egui::pos2(rect.left() + 4.0 + hover_t * 2.5, y),
        Align2::LEFT_CENTER,
        format!("{:02}", idx + 1),
        mono_id(8.6),
        lerp_color(col_faint(), col_accent_dim(), hover_t),
    );
    let time = parse_iso(m.created_at.as_deref())
        .map(|d| d.format("%H:%M").to_string())
        .unwrap_or_else(|| "-".into());
    p.text(
        egui::pos2(rect.left() + 32.0 + hover_t * 2.5, y),
        Align2::LEFT_CENTER,
        time,
        mono_id(10.4),
        col_accent(),
    );
    let kind = meta_str(m, "kind")
        .or_else(|| meta_str(m, "type"))
        .unwrap_or("record");
    p.circle_filled(egui::pos2(rect.left() + 78.0 + hover_t * 2.5, y), 2.4 + hover_t * 0.6, kind_color(kind));
    let tx = rect.left() + 90.0 + hover_t * 3.0;
    let tw = (rect.right() - 12.0 - tx).max(80.0);
    p.text(
        egui::pos2(tx, y),
        Align2::LEFT_CENTER,
        truncate(&m.memory, fit_chars(tw, 11.8)),
        disp(11.8, col_text()),
        lerp_color(col_dim(), col_text(), hover_t),
    );
    resp
}

/// 14-day write activity bar chart with per-day hover readout.
pub fn activity_chart(ui: &mut Ui, snap: &Snapshot, width: f32, height: f32) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let p = ui.painter_at(rect);
    let today = Local::now().date_naive();
    let start = today - Duration::days(13);
    let mut counts = [0u32; 14];
    for m in &snap.memories {
        if let Some(dt) = parse_iso(m.created_at.as_deref()) {
            let d = dt.date_naive();
            let idx = (d - start).num_days();
            if (0..14).contains(&idx) {
                counts[idx as usize] += 1;
            }
        }
    }
    let max_count = counts.iter().copied().max().unwrap_or(0).max(1);
    let label_h = 14.0;
    let base_y = rect.bottom() - label_h;
    let top_y = rect.top() + 4.0;
    let chart_h = (base_y - top_y).max(10.0);
    for frac in [0.0f32, 0.5, 1.0] {
        let y = base_y - chart_h * frac;
        p.hline(
            rect.x_range(),
            y,
            Stroke::new(
                1.0,
                if frac == 0.0 {
                    col_rule()
                } else {
                    col_rule_soft()
                },
            ),
        );
    }
    let gap = 4.0;
    let bar_w = ((width - gap * 13.0) / 14.0).max(3.0);
    let mut hovered: Option<(usize, NaiveDate, u32)> = None;
    if let Some(pos) = resp.hover_pos() {
        if rect.contains(pos) {
            let idx =
                (((pos.x - rect.left()) / (bar_w + gap)).floor() as isize).clamp(0, 13) as usize;
            hovered = Some((idx, start + Duration::days(idx as i64), counts[idx]));
        }
    }
    for i in 0..14 {
        let x = rect.left() + i as f32 * (bar_w + gap);
        let count = counts[i];
        let is_hover = matches!(hovered, Some((h, _, _)) if h == i);
        if count == 0 {
            p.hline(
                x..=(x + bar_w),
                base_y - 1.5,
                Stroke::new(
                    1.6,
                    if is_hover {
                        col_accent_dim()
                    } else {
                        col_rule()
                    },
                ),
            );
        } else {
            let h = ((count as f32 / max_count as f32) * (chart_h - 3.0)).max(4.0);
            let bar = egui::Rect::from_min_size(egui::pos2(x, base_y - h), Vec2::new(bar_w, h));
            let col = if is_hover {
                col_accent()
            } else if i == 13 {
                lerp_color(col_accent_dim(), col_accent(), 0.65)
            } else {
                col_accent_dim()
            };
            p.rect_filled(bar, CornerRadius::same(2), col);
        }
        if i == 0 || i == 4 || i == 9 || i == 13 {
            let d = start + Duration::days(i as i64);
            p.text(
                egui::pos2(x + bar_w * 0.5, base_y + 7.0),
                Align2::CENTER_CENTER,
                d.format("%d %b").to_string().to_uppercase(),
                mono_id(7.6),
                col_faint(),
            );
        }
    }
    if let Some((_, date, count)) = hovered {
        resp.on_hover_ui_at_pointer(|ui| {
            ui.label(caps(&date.format("%a, %d %b %Y").to_string()));
            ui.label(mono(
                format!("{count} {}", if count == 1 { "write" } else { "writes" }),
                12.0,
                col_accent(),
            ));
        });
    }
}

pub fn pager(
    ui: &mut Ui,
    page: usize,
    pages: usize,
    start: usize,
    end: usize,
    total: usize,
) -> Option<i32> {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.hline(
        rect.x_range(),
        rect.top() + 0.5,
        Stroke::new(1.0, col_rule_soft()),
    );
    p.text(
        egui::pos2(rect.left() + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        format!(
            "SHOWING {:02}-{:02} OF {:02}  /  PAGE {} OF {}",
            start + 1,
            end,
            total,
            page + 1,
            pages
        ),
        mono_id(8.8),
        col_dim(),
    );
    let next_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 16.0, rect.center().y),
        Vec2::new(28.0, 22.0),
    );
    let prev_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 50.0, rect.center().y),
        Vec2::new(28.0, 22.0),
    );
    let next_resp = ui.interact(
        next_rect,
        ui.id().with("pager_next"),
        if page + 1 < pages {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let prev_resp = ui.interact(
        prev_rect,
        ui.id().with("pager_prev"),
        if page > 0 {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    for (r, resp, enabled, forward) in [
        (prev_rect, &prev_resp, page > 0, false),
        (next_rect, &next_resp, page + 1 < pages, true),
    ] {
        let hov = enabled && resp.hovered();
        p.rect_filled(
            r,
            CornerRadius::same(3),
            if hov { col_card_hi() } else { col_card() },
        );
        p.rect_stroke(
            r,
            CornerRadius::same(3),
            Stroke::new(1.0, if hov { col_accent() } else { col_rule() }),
            egui::StrokeKind::Inside,
        );
        let col = if !enabled {
            col_faint()
        } else if hov {
            col_accent()
        } else {
            col_text()
        };
        let c = r.center();
        let dx = if forward { 2.5 } else { -2.5 };
        let pts = vec![
            egui::pos2(c.x - dx, c.y - 4.0),
            egui::pos2(c.x + dx, c.y),
            egui::pos2(c.x - dx, c.y + 4.0),
        ];
        p.add(egui::Shape::line(pts, Stroke::new(1.5, col)));
    }
    if page + 1 < pages && next_resp.clicked() {
        Some(1)
    } else if page > 0 && prev_resp.clicked() {
        Some(-1)
    } else {
        None
    }
}

pub fn empty_state(ui: &mut Ui, title: &str, hint: &str) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 132.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(5), col_surface());
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, col_rule_soft()),
        egui::StrokeKind::Inside,
    );
    p.text(
        egui::pos2(rect.center().x, rect.center().y - 12.0),
        Align2::CENTER_CENTER,
        title.to_uppercase(),
        mono_id(10.5),
        col_dim(),
    );
    p.text(
        egui::pos2(rect.center().x, rect.center().y + 10.0),
        Align2::CENTER_CENTER,
        hint,
        disp(11.5, col_faint()),
        col_faint(),
    );
}

pub fn combo(
    ui: &mut Ui,
    id: &str,
    prefix: &str,
    current: &mut String,
    options: &[String],
    width: f32,
) {
    let shown = if current.is_empty() {
        format!("{prefix} · all")
    } else {
        format!("{prefix} · {}", truncate(current, 11))
    };
    let color = if current.is_empty() {
        col_dim()
    } else {
        col_accent()
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(
            RichText::new(shown.to_uppercase())
                .family(egui::FontFamily::Monospace)
                .size(9.0)
                .color(color),
        )
        .width(width)
        .show_ui(ui, |ui| {
            if ui.selectable_label(current.is_empty(), "All").clicked() {
                current.clear();
            }
            for opt in options {
                if ui.selectable_label(current == opt, opt.as_str()).clicked() {
                    *current = opt.clone();
                }
            }
        });
}

pub fn delta_dot(p: &egui::Painter, center: egui::Pos2, color: Color32) {
    p.circle_filled(center, 2.2, color);
}
