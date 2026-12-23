use super::*;
use crate::model::*;
use crate::widgets;
use eframe::egui::{
    self, Align2, CornerRadius, Frame, Margin, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, Vec2,
};

const PAGE_SIZE: usize = 40;

pub fn requests(app: &mut App, ui: &mut Ui) {
    page(ui, "requests_scroll", |ui| {
        let right = format!(
            "{}  /  LOG {}",
            app.req_sort.label().to_uppercase(),
            app.snap.requests.len()
        );
        masthead(ui, "TELEMETRY  /  REQUESTS", "Request trace", &right);

        // headline metrics from unfiltered log
        let all = &app.snap.requests;
        let total = all.len();
        let avg = if total > 0 {
            all.iter().map(|r| r.latency_ms).sum::<f64>() / total as f64
        } else {
            0.0
        };
        let mut lats: Vec<f64> = all.iter().map(|r| r.latency_ms).collect();
        lats.sort_by(|a, b| a.total_cmp(b));
        let p95 = lats
            .get(
                (((total as f64) * 0.95).ceil() as usize)
                    .saturating_sub(1)
                    .min(total.saturating_sub(1)),
            )
            .copied()
            .unwrap_or(0.0);
        let errs = all.iter().filter(|r| r.status_code >= 400).count();
        let slow = lats.last().copied().unwrap_or(0.0);

        let gap = 10.0;
        let w = ((ui.available_width() - gap * 4.0) / 5.0).max(100.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            metric(ui, w, "CALLS LOADED", &total.to_string(), col_cyan());
            metric(ui, w, "AVERAGE", &format!("{avg:.1} ms"), col_accent());
            metric(
                ui,
                w,
                "P95 LATENCY",
                &format!("{p95:.1} ms"),
                if p95 > 500.0 { col_gold() } else { col_mint() },
            );
            metric(
                ui,
                w,
                "SLOWEST",
                &format!("{slow:.1} ms"),
                if slow > 900.0 { col_red() } else { col_dim() },
            );
            metric(
                ui,
                w,
                "NON-2XX",
                &errs.to_string(),
                if errs > 0 { col_gold() } else { col_mint() },
            );
        });

        // toolbar
        card().show(ui, |ui| {
            let narrow = ui.available_width() < 540.0;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
                filter_input(
                    ui,
                    "trace",
                    "path, method, status ...",
                    &mut app.req_search,
                    280.0,
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(mono("METHOD", 7.8, col_faint()));
                    for m in ["GET", "POST", "PUT", "DELETE"] {
                        let active = app.req_method == m;
                        if ghost_button(ui, m, active).clicked() {
                            app.req_method = if active { String::new() } else { m.to_string() };
                            app.req_page = 0;
                        }
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(mono("CLASS", 7.8, col_faint()));
                    for cls in ["2xx", "3xx", "4xx", "5xx"] {
                        let active = app.req_status == cls;
                        if ghost_button(ui, cls, active).clicked() {
                            app.req_status = if active {
                                String::new()
                            } else {
                                cls.to_string()
                            };
                            app.req_page = 0;
                        }
                    }
                });
                if !narrow {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(mono("ORDER", 7.8, col_faint()));
                        for sort in ReqSort::ALL {
                            if ghost_button(ui, sort.label(), app.req_sort == sort).clicked() {
                                app.req_sort = sort;
                                app.req_page = 0;
                            }
                        }
                    });
                }
                let dirty = !app.req_search.is_empty()
                    || !app.req_method.is_empty()
                    || !app.req_status.is_empty();
                if dirty && ghost_button(ui, "CLEAR  X", false).clicked() {
                    app.req_search.clear();
                    app.req_method.clear();
                    app.req_status.clear();
                    app.req_page = 0;
                }
            });
            if narrow {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    ui.label(mono("ORDER", 7.8, col_faint()));
                    for sort in ReqSort::ALL {
                        if ghost_button(ui, sort.label(), app.req_sort == sort).clicked() {
                            app.req_sort = sort;
                            app.req_page = 0;
                        }
                    }
                });
            }
        });

        let mut items = filter_requests(
            &app.snap.requests,
            &app.req_search,
            &app.req_method,
            &app.req_status,
        );
        sort_requests(&mut items, app.req_sort);
        let count = items.len();
        let pages = ((count + PAGE_SIZE - 1) / PAGE_SIZE).max(1);
        if app.req_page >= pages {
            app.req_page = pages - 1;
        }
        let start = app.req_page * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(count);
        let max_latency = items
            .iter()
            .map(|r| r.latency_ms)
            .fold(0.0f64, f64::max)
            .max(1.0);

        card().show(ui, |ui| {
            widgets::requests_header(ui);
            if count == 0 {
                widgets::empty_state(
                    ui,
                    "NO REQUESTS MATCH",
                    "Clear a method, status class, or search term.",
                );
            } else {
                let mut clicked: Option<String> = None;
                for r in &items[start..end] {
                    let selected = app
                        .selected_request
                        .as_ref()
                        .map(|id| id == &r.id)
                        .unwrap_or(false);
                    let resp = widgets::request_row(ui, r, max_latency);
                    if selected {
                        ui.painter().rect_stroke(
                            resp.rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0, col_accent_dim()),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if resp.clicked() {
                        clicked = Some(r.id.clone());
                    }
                }
                if let Some(id) = clicked {
                    app.selected_request = Some(id);
                }
                if let Some(step) = widgets::pager(ui, app.req_page, pages, start, end, count) {
                    app.req_page =
                        ((app.req_page as i32) + step).clamp(0, pages as i32 - 1) as usize;
                }
            }
        });
    });
}

fn metric(ui: &mut Ui, width: f32, label: &str, value: &str, accent: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 60.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(6), col_surface());
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, col_rule_soft()),
        egui::StrokeKind::Inside,
    );
    p.rect_filled(
        Rect::from_min_size(rect.left_top(), Vec2::new(2.0, rect.height())),
        CornerRadius::same(1),
        tint(accent, 190),
    );
    p.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 12.0),
        Align2::LEFT_TOP,
        label,
        mono_id(7.8),
        col_faint(),
    );
    p.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 28.0),
        Align2::LEFT_TOP,
        truncate(value, fit_chars(width - 24.0, 14.0)),
        mono_id(15.0),
        col_text(),
    );
}

pub fn request_drawer(app: &mut App, ui: &mut Ui) {
    let Some(r) = app
        .selected_request
        .as_ref()
        .and_then(|id| app.snap.requests.iter().find(|r| &r.id == id))
        .cloned()
    else {
        return;
    };
    let w = ui.available_width();
    let (head, _) = ui.allocate_exact_size(Vec2::new(w, 52.0), Sense::hover());
    let p = ui.painter_at(head);
    p.hline(
        head.x_range(),
        head.bottom() - 0.5,
        Stroke::new(1.0, col_rule()),
    );
    p.text(
        Pos2::new(head.left() + 16.0, head.top() + 12.0),
        Align2::LEFT_TOP,
        "REQUEST TRACE",
        mono_id(9.0),
        col_accent(),
    );
    p.text(
        Pos2::new(head.left() + 16.0, head.top() + 27.0),
        Align2::LEFT_TOP,
        format!("{}  {}", r.method, truncate(&r.path, 26)),
        mono_id(7.8),
        col_faint(),
    );
    let close_rect = Rect::from_min_size(
        Pos2::new(head.right() - 38.0, head.top() + 11.0),
        Vec2::new(26.0, 26.0),
    );
    let close = ui.interact(close_rect, ui.id().with("drawer_close_req"), Sense::click());
    let cp = ui.painter_at(close_rect);
    if close.hovered() {
        cp.rect_filled(close_rect, CornerRadius::same(4), col_card_hi());
    }
    cp.rect_stroke(
        close_rect,
        CornerRadius::same(4),
        Stroke::new(
            1.0,
            if close.hovered() {
                col_red()
            } else {
                col_rule()
            },
        ),
        egui::StrokeKind::Inside,
    );
    let cc = close_rect.center();
    let xcol = if close.hovered() {
        col_red()
    } else {
        col_dim()
    };
    cp.line_segment(
        [cc + Vec2::new(-4.0, -4.0), cc + Vec2::new(4.0, 4.0)],
        Stroke::new(1.4, xcol),
    );
    cp.line_segment(
        [cc + Vec2::new(4.0, -4.0), cc + Vec2::new(-4.0, 4.0)],
        Stroke::new(1.4, xcol),
    );
    if close.clicked() {
        app.selected_request = None;
        return;
    }

    ScrollArea::vertical()
        .id_salt("request_drawer_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            Frame::new()
                .inner_margin(Margin {
                    left: 16,
                    right: 16,
                    top: 14,
                    bottom: 20,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        chip(ui, &r.method, widgets::method_color(&r.method), true);
                        chip(
                            ui,
                            &r.status_code.to_string(),
                            widgets::status_color(r.status_code),
                            false,
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(mono(
                                format!("{:.1} ms", r.latency_ms),
                                mono_size_for(r.latency_ms),
                                widgets::latency_color(r.latency_ms),
                            ));
                        });
                    });
                    ui.add_space(10.0);
                    inset().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(&r.path)
                                .font(mono_id(11.2))
                                .color(col_text()),
                        );
                    });
                    ui.add_space(10.0);
                    kv_row(ui, "Timestamp", &fmt_full(r.created_at.as_deref()));
                    kv_row(ui, "Local date", &fmt_date_time(r.created_at.as_deref()));
                    kv_row(ui, "Latency", &format!("{:.2} ms", r.latency_ms));
                    kv_row(ui, "Status", &r.status_code.to_string());
                    kv_row(
                        ui,
                        "Auth type",
                        if r.auth_type.is_empty() {
                            "-"
                        } else {
                            &r.auth_type
                        },
                    );
                    kv_row(ui, "Request id", &truncate(&r.id, 24));
                    ui.add_space(8.0);
                    hairline(ui);
                    ui.add_space(8.0);
                    ui.label(mono("LATENCY VS LOG", 8.0, col_accent_dim()));
                    ui.add_space(4.0);
                    // percentile bar
                    let mut lats: Vec<f64> =
                        app.snap.requests.iter().map(|x| x.latency_ms).collect();
                    lats.sort_by(|a, b| a.total_cmp(b));
                    let pos = lats.iter().position(|v| *v >= r.latency_ms).unwrap_or(0);
                    let pct = if lats.is_empty() {
                        0.0
                    } else {
                        (pos as f32 / lats.len() as f32) * 100.0
                    };
                    let w = ui.available_width();
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::hover());
                    let p = ui.painter_at(bar);
                    let track = Rect::from_min_size(
                        Pos2::new(bar.left(), bar.top() + 8.0),
                        Vec2::new(bar.width(), 6.0),
                    );
                    p.rect_filled(track, CornerRadius::same(3), col_rule_soft());
                    let fill = Rect::from_min_size(
                        track.min,
                        Vec2::new((track.width() * (pct / 100.0)).max(3.0), 6.0),
                    );
                    p.rect_filled(
                        fill,
                        CornerRadius::same(3),
                        widgets::latency_color(r.latency_ms),
                    );
                    p.text(
                        Pos2::new(bar.left(), bar.bottom() - 2.0),
                        Align2::LEFT_BOTTOM,
                        format!("SLOWER THAN {:.0}% OF {} CALLS", pct, lats.len()),
                        mono_id(7.4),
                        col_faint(),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ghost_button(ui, "COPY PATH", false).clicked() {
                            ui.ctx().copy_text(r.path.clone());
                            app.toast_info("Copied to clipboard", "Request path copied.");
                        }
                        if ghost_button(ui, "COPY ID", false).clicked() {
                            ui.ctx().copy_text(r.id.clone());
                            app.toast_info("Copied to clipboard", "Request ID copied.");
                        }
                    });
                });
        });
}

fn mono_size_for(_ms: f64) -> f32 {
    13.0
}
