use super::*;
use crate::model::*;
use crate::widgets;
use chrono::{Duration, Local};
use eframe::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2};

pub fn overview(app: &mut App, ui: &mut Ui) {
    page(ui, "overview_scroll", |ui| {
        let right = format!(
            "LAST SYNC {}  /  SNAPSHOT {} MS",
            app.snap
                .fetched_at
                .map(|d| d.format("%H:%M:%S").to_string())
                .unwrap_or_else(|| "-".into()),
            app.snap.latency_ms
        );
        masthead(ui, "OPERATIONS  /  OVERVIEW", "System pulse", &right);

        if !app.snap.errors.is_empty() {
            let errors = app.snap.errors.clone();
            let count = errors.len();
            let needs_settings = errors.iter().any(|e| {
                let l = e.to_lowercase();
                l.contains("gateway url")
                    || l.contains("authentication")
                    || l.contains("api key")
                    || l.contains("settings")
            });
            let mut open_settings = false;
            Frame::new()
                .fill(tint(col_gold(), 16))
                .stroke(Stroke::new(1.0, tint(col_gold(), 95)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (dot, _) =
                            ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::hover());
                        let p = ui.painter_at(dot);
                        p.circle_filled(dot.center(), 8.5, tint(col_gold(), 34));
                        p.circle_stroke(dot.center(), 8.5, Stroke::new(1.0, tint(col_gold(), 150)));
                        p.text(
                            dot.center(),
                            Align2::CENTER_CENTER,
                            "!",
                            mono_id(11.0),
                            col_gold(),
                        );
                        let reserve = if needs_settings { 104.0 } else { 0.0 };
                        let text_w = (ui.available_width() - reserve - 8.0).max(140.0);
                        ui.vertical(|ui| {
                            ui.set_width(text_w);
                            ui.label(mono(
                                if count == 1 {
                                    "SYNC ISSUE  /  1 ITEM NEEDS ATTENTION".to_string()
                                } else {
                                    format!("SYNC ISSUES  /  {count} ITEMS NEED ATTENTION")
                                },
                                7.9,
                                col_gold(),
                            ));
                            ui.add_space(2.0);
                            ui.add(
                                egui::Label::new(mono(errors.join("\n"), 9.0, col_text())).wrap(),
                            );
                        });
                        if needs_settings {
                            ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                                if ghost_button(ui, "OPEN SETTINGS", false).clicked() {
                                    open_settings = true;
                                }
                            });
                        }
                    });
                });
            if open_settings {
                app.open_settings();
            }
            ui.add_space(4.0);
        }

        // ---------- stat tiles ----------
        if app.snap.memories_truncated || app.snap.entities_truncated {
            let mut parts = Vec::new();
            if app.snap.memories_truncated {
                parts.push(format!(
                    "Loaded {} of {} memories (cap reached)",
                    app.snap.memories.len(),
                    fmt_count(app.snap.memories_total)
                ));
            }
            if app.snap.entities_truncated {
                parts.push(format!(
                    "Loaded {} entities (cap reached)",
                    app.snap.entities.len()
                ));
            }
            Frame::new()
                .fill(tint(col_gold(), 14))
                .stroke(Stroke::new(1.0, tint(col_gold(), 85)))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(egui::Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(mono(parts.join("  /  "), 8.2, col_gold()));
                });
            ui.add_space(4.0);
        }

        let gap = 8.0;
        let w = ((ui.available_width() - gap * 3.0) / 4.0).max(96.0);
        let req_stats = request_stats(&app.snap.requests);
        let today_writes = writes_since(&app.snap.memories, 1);
        let week_writes = writes_since(&app.snap.memories, 7);
        let vps_state = app
            .snap
            .vps
            .as_ref()
            .and_then(|v| v.state.clone())
            .unwrap_or_else(|| "NOT LINKED".into());
        let vps_up = app
            .snap
            .vps
            .as_ref()
            .map(|v| uptime_since(v.run_started_at.as_deref()))
            .unwrap_or_else(|| "-".into());
        let vps_running =
            vps_state.eq_ignore_ascii_case("running") || vps_state.eq_ignore_ascii_case("started");
        let (_, conn_label, _) = app.connect_status();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            stat_tile(
                ui,
                w,
                "MEMORIES",
                &fmt_count(app.snap.memories_total),
                &format!("+{} today  /  +{} in 7d", today_writes, week_writes),
                col_accent(),
                1,
                &write_spark(&app.snap.memories),
            );
            stat_tile(
                ui,
                w,
                "REQUESTS LOGGED",
                &fmt_count(app.snap.requests.len() as u64),
                &format!(
                    "avg {:.0} ms  /  p95 {:.0} ms",
                    req_stats.avg, req_stats.p95
                ),
                col_cyan(),
                2,
                &latency_spark(&app.snap.requests),
            );
            stat_tile(
                ui,
                w,
                "TOTAL ENTITIES",
                &fmt_count(app.snap.entities.len() as u64),
                &format!(
                    "{} users  /  {} agents  /  {} apps",
                    app.snap.stats.as_ref().map(|s| s.users.len()).unwrap_or(0),
                    app.snap.stats.as_ref().map(|s| s.agents.len()).unwrap_or(0),
                    app.snap.stats.as_ref().map(|s| s.apps.len()).unwrap_or(0),
                ),
                col_gold(),
                3,
                &[],
            );
            stat_tile(
                ui,
                w,
                "VPS RUNTIME",
                if vps_running { &vps_up } else { &vps_state },
                &format!("{}  /  state {}", conn_label, vps_state.to_lowercase()),
                if vps_running { col_mint() } else { col_coral() },
                5,
                &[],
            );
        });

        ui.add_space(4.0);

        // ---------- main two-column grid ----------
        let total = ui.available_width();
        let left_w = ((total - 12.0) * 0.62).floor();
        let right_w = total - 12.0 - left_w;
        let mut open_mem: Option<String> = None;
        let mut goto_tab: Option<crate::app::Tab> = None;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left_w);
                    activity_card(app, ui);
                    ui.add_space(10.0);
                    latest_captures(app, ui, &mut open_mem, &mut goto_tab);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(right_w);
                    signal_card(app, ui, &req_stats);
                    ui.add_space(10.0);
                    vps_card(app, ui);
                    ui.add_space(10.0);
                    ingest_card(app, ui);
                },
            );
        });

        if let Some(id) = open_mem {
            app.selected_memory = Some(id);
            app.selected_entity = None;
        }
        if let Some(t) = goto_tab {
            app.goto(t);
        }
    });
}

#[derive(Default)]
struct ReqStats {
    avg: f64,
    p95: f64,
    errors: usize,
    max: f64,
}

fn request_stats(reqs: &[RequestLog]) -> ReqStats {
    if reqs.is_empty() {
        return ReqStats::default();
    }
    let mut lat: Vec<f64> = reqs.iter().map(|r| r.latency_ms).collect();
    lat.sort_by(|a, b| a.total_cmp(b));
    let sum: f64 = lat.iter().sum();
    let p95_idx = (((lat.len() as f64) * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(lat.len() - 1);
    ReqStats {
        avg: sum / lat.len() as f64,
        p95: lat[p95_idx],
        errors: reqs.iter().filter(|r| r.status_code >= 400).count(),
        max: *lat.last().unwrap_or(&0.0),
    }
}

fn writes_since(memories: &[Memory], days: i64) -> usize {
    let cutoff = Local::now() - Duration::days(days);
    memories
        .iter()
        .filter(|m| {
            parse_iso(m.created_at.as_deref())
                .map(|d| d >= cutoff)
                .unwrap_or(false)
        })
        .count()
}

/// Writes per day for the last 14 days, normalised 0..1.
fn write_spark(memories: &[Memory]) -> Vec<f32> {
    let today = Local::now().date_naive();
    let mut buckets = [0f32; 14];
    for m in memories {
        if let Some(dt) = parse_iso(m.created_at.as_deref()) {
            let delta = (today - dt.date_naive()).num_days();
            if (0..14).contains(&delta) {
                buckets[(13 - delta) as usize] += 1.0;
            }
        }
    }
    let max = buckets.iter().copied().fold(0.0f32, f32::max).max(1.0);
    buckets.iter().map(|v| *v / max).collect()
}

fn latency_spark(reqs: &[RequestLog]) -> Vec<f32> {
    let max = reqs
        .iter()
        .map(|r| r.latency_ms)
        .fold(0.0f32, |a, b| a.max(b as f32))
        .max(1.0);
    let mut out: Vec<f32> = reqs
        .iter()
        .rev()
        .take(18)
        .map(|r| (r.latency_ms as f32 / max).max(0.08))
        .collect();
    out.reverse();
    out
}

#[allow(clippy::too_many_arguments)]
fn stat_tile(
    ui: &mut Ui,
    width: f32,
    label: &str,
    value: &str,
    sub: &str,
    accent: Color32,
    icon: u8,
    spark: &[f32],
) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 88.0), Sense::hover());
    let p = ui.painter_at(rect);
    let hovered = resp.hovered();
    p.rect_filled(
        rect,
        CornerRadius::same(6),
        if hovered { col_card() } else { col_surface() },
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, if hovered { col_rule() } else { col_rule_soft() }),
        egui::StrokeKind::Inside,
    );
    p.rect_filled(
        Rect::from_min_size(rect.left_top(), Vec2::new(rect.width(), 2.0)),
        CornerRadius {
            nw: 2,
            ne: 2,
            sw: 0,
            se: 0,
        },
        tint(accent, 200),
    );
    p.circle_stroke(
        Pos2::new(rect.right() - 18.0, rect.top() + 18.0),
        11.0,
        Stroke::new(1.0, tint(accent, 40)),
    );
    nav_icon(
        &p,
        Pos2::new(rect.right() - 18.0, rect.top() + 18.0),
        icon,
        tint(accent, 185),
    );
    p.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 16.0),
        Align2::LEFT_TOP,
        label,
        mono_id(8.2),
        col_faint(),
    );
    let value_fit = truncate(value, fit_chars(rect.width() - 62.0, 22.0).max(4));
    p.text(
        Pos2::new(rect.left() + 11.0, rect.top() + 29.0),
        Align2::LEFT_TOP,
        value_fit,
        mono_id(23.0),
        col_text(),
    );
    let sub_fit = truncate(sub, fit_chars(rect.width() - 24.0, 8.0).max(6));
    p.text(
        Pos2::new(rect.left() + 12.0, rect.bottom() - 20.0),
        Align2::LEFT_CENTER,
        sub_fit,
        mono_id(8.0),
        col_dim(),
    );
    if !spark.is_empty() {
        let area = Rect::from_min_max(
            Pos2::new(rect.right() - 64.0, rect.bottom() - 26.0),
            Pos2::new(rect.right() - 12.0, rect.bottom() - 10.0),
        );
        let n = spark.len();
        let step = area.width() / n.max(1) as f32;
        for (i, v) in spark.iter().enumerate() {
            let h = (area.height() * v.clamp(0.08, 1.0)).max(2.0);
            let x = area.left() + i as f32 * step;
            let bar = Rect::from_min_size(
                Pos2::new(x, area.bottom() - h),
                Vec2::new((step - 1.5).max(1.5), h),
            );
            p.rect_filled(
                bar,
                CornerRadius::same(1),
                if i + 1 == n { accent } else { tint(accent, 70) },
            );
        }
    }
}

fn activity_card(app: &App, ui: &mut Ui) {
    card().show(ui, |ui| {
        // Summary strip
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::hover());
        let p = ui.painter_at(rect);
        let tag_rect = paint_pill(
            &p,
            Pos2::new(rect.left(), rect.top() + 4.0),
            "01",
            col_accent_dim(),
            false,
        );
        p.text(
            Pos2::new(tag_rect.right() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            "WRITE ACTIVITY",
            disp(13.4, col_text()),
            col_text(),
        );
        p.text(
            Pos2::new(rect.right(), rect.center().y),
            Align2::RIGHT_CENTER,
            "LAST 14 DAYS  /  LOCAL TIME",
            mono_id(7.8),
            col_faint(),
        );

        // Stats row: totals over the rolling window
        let today = Local::now().date_naive();
        let start = today - Duration::days(13);
        let mut counts = [0u32; 14];
        for m in &app.snap.memories {
            if let Some(dt) = parse_iso(m.created_at.as_deref()) {
                let idx = (dt.date_naive() - start).num_days();
                if (0..14).contains(&idx) {
                    counts[idx as usize] += 1;
                }
            }
        }
        let in_window: u32 = counts.iter().sum();
        let peak = counts.iter().copied().max().unwrap_or(0);
        let peak_idx = counts.iter().position(|c| *c == peak).unwrap_or(13);
        let active_days = counts.iter().filter(|c| **c > 0).count();
        let peak_label = if peak > 0 {
            (start + Duration::days(peak_idx as i64))
                .format("%d %b")
                .to_string()
        } else {
            "-".into()
        };

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            mini_stat(ui, "WRITES / 14D", &in_window.to_string(), col_accent());
            mini_stat(ui, "PEAK DAY", &format!("{peak}  {peak_label}"), col_text());
            mini_stat(ui, "TODAY", &counts[13].to_string(), col_mint());
            mini_stat(ui, "ACTIVE DAYS", &format!("{active_days}/14"), col_text());
        });
        ui.add_space(4.0);
        let cw = ui.available_width();
        widgets::activity_chart(ui, &app.snap, cw, 108.0);
        ui.add_space(2.0);
        let last = app.snap.stats.as_ref().and_then(|s| s.latest_at.as_deref());
        ui.horizontal(|ui| {
            ui.label(mono("LATEST WRITE", 7.8, col_faint()));
            ui.label(mono(
                last.map(|v| fmt_date_time(Some(v)))
                    .unwrap_or_else(|| "-".into()),
                8.4,
                col_dim(),
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(mono("HOVER A BAR FOR THE EXACT COUNT", 7.4, col_faint()));
            });
        });
    });
}

fn mini_stat(ui: &mut Ui, label: &str, value: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.label(mono(label, 7.6, col_faint()));
        ui.label(mono(value, 12.4, color));
    });
}

fn latest_captures(
    app: &mut App,
    ui: &mut Ui,
    open_mem: &mut Option<String>,
    goto_tab: &mut Option<crate::app::Tab>,
) {
    card().show(ui, |ui| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(170.0, 24.0), Sense::hover());
            let p = ui.painter_at(rect);
            let tag = paint_pill(
                &p,
                Pos2::new(rect.left(), rect.top() + 4.0),
                "02",
                col_accent_dim(),
                false,
            );
            p.text(
                Pos2::new(tag.right() + 8.0, rect.center().y),
                Align2::LEFT_CENTER,
                "LATEST CAPTURES",
                disp(13.4, col_text()),
                col_text(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ghost_button(ui, "OPEN LEDGER  ->", false).clicked() {
                    *goto_tab = Some(crate::app::Tab::Memories);
                }
            });
        });
        ui.add_space(2.0);
        let mut ordered: Vec<&Memory> = app.snap.memories.iter().collect();
        ordered.sort_by(|a, b| {
            ts_millis(b.created_at.as_deref()).cmp(&ts_millis(a.created_at.as_deref()))
        });
        if ordered.is_empty() {
            widgets::empty_state(
                ui,
                "NO MEMORY RECORDS YET",
                "Captures appear here after the next agent write.",
            );
            return;
        }
        for (i, m) in ordered.iter().take(7).enumerate() {
            let selected = app.selected_memory.as_deref() == Some(m.id.as_str());
            if widgets::overview_memory_row(ui, i, m).clicked() {
                *open_mem = Some(m.id.clone());
            }
            let _ = selected;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(mono(
                format!("SHOWING 7 OF {}", ordered.len()),
                7.8,
                col_faint(),
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(mono("CLICK A ROW TO INSPECT METADATA", 7.6, col_faint()));
            });
        });
    });
}

fn signal_card(app: &App, ui: &mut Ui, stats: &ReqStats) {
    card().show(ui, |ui| {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::hover());
        let p = ui.painter_at(rect);
        let tag = paint_pill(
            &p,
            Pos2::new(rect.left(), rect.top() + 3.0),
            "03",
            col_accent_dim(),
            false,
        );
        p.text(
            Pos2::new(tag.right() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            "GATEWAY SIGNAL",
            disp(13.4, col_text()),
            col_text(),
        );

        let (conn, label, col) = app.connect_status();
        let now = ui.input(|i| i.time) as f32;
        let host = app
            .cfg
            .trimmed_gateway()
            .replace("https://", "")
            .replace("http://", "");
        let host = host.split('/').next().unwrap_or("-").to_string();

        // Signal header band
        let (band, _) = ui.allocate_exact_size(Vec2::new(w, 48.0), Sense::hover());
        let p = ui.painter_at(band);
        p.rect_filled(band, CornerRadius::same(5), col_ink());
        p.rect_stroke(
            band,
            CornerRadius::same(5),
            Stroke::new(1.0, col_rule_soft()),
            egui::StrokeKind::Inside,
        );
        pulse_dot(
            &p,
            Pos2::new(band.left() + 16.0, band.center().y),
            col,
            if app.loading { now * 2.0 } else { now },
        );
        p.text(
            Pos2::new(band.left() + 30.0, band.center().y - 7.0),
            Align2::LEFT_CENTER,
            label,
            mono_id(10.4),
            col,
        );
        p.text(
            Pos2::new(band.left() + 30.0, band.center().y + 8.0),
            Align2::LEFT_CENTER,
            truncate(&host, fit_chars(band.width() - 110.0, 8.0)),
            mono_id(8.0),
            col_dim(),
        );
        let gw_rtt = if app.snap.gateway_latency_ms > 0 {
            app.snap.gateway_latency_ms
        } else {
            app.snap.latency_ms
        };
        p.text(
            Pos2::new(band.right() - 10.0, band.center().y),
            Align2::RIGHT_CENTER,
            format!("{gw_rtt} ms"),
            mono_id(11.4),
            if gw_rtt < 400 {
                col_text()
            } else {
                col_gold()
            },
        );

        ui.add_space(2.0);
        kv_row(
            ui,
            "Health",
            app.snap
                .health
                .as_ref()
                .and_then(|h| h.version.as_deref())
                .map(|v| format!("v{v}"))
                .unwrap_or_else(|| "-".into())
                .as_str(),
        );
        kv_row(
            ui,
            "Backend",
            app.snap
                .stats
                .as_ref()
                .and_then(|s| s.backend.as_deref())
                .or_else(|| app.snap.health.as_ref().and_then(|h| h.backend.as_deref()))
                .map(|s| truncate(s, 26))
                .unwrap_or_else(|| "-".into())
                .as_str(),
        );
        let models = app
            .snap
            .stats
            .as_ref()
            .map(|s| {
                if s.models.is_empty() {
                    "-".to_string()
                } else {
                    s.models.join(", ")
                }
            })
            .unwrap_or_else(|| "-".into());
        kv_row(ui, "Model", &truncate(&models, 28));
        let emb = app
            .snap
            .stats
            .as_ref()
            .map(|s| {
                format!(
                    "{}{}",
                    s.embedder.as_deref().unwrap_or("-"),
                    s.embedding_dims
                        .map(|d| format!(" / {d}d"))
                        .unwrap_or_default()
                )
            })
            .unwrap_or_else(|| "-".into());
        kv_row(ui, "Embedder", &truncate(&emb, 28));
        if let Some(s) = &app.snap.stats {
            if let (Some(docs), Some(chunks)) = (s.documents, s.chunks) {
                kv_row(ui, "Docs / Chunks", &format!("{docs} / {chunks}"));
            }
            if let (Some(rels), Some(rev)) = (s.relations, s.review_pending) {
                kv_row(ui, "Rel / Review", &format!("{rels} / {rev}"));
            }
            if let Some(sup) = s.superseded {
                kv_row(ui, "Superseded", &sup.to_string());
            }
        }
        kv_row(
            ui,
            "Collection",
            app.snap
                .stats
                .as_ref()
                .and_then(|s| s.collection.as_deref())
                .unwrap_or("-"),
        );
        ui.add_space(4.0);
        hairline(ui);
        ui.add_space(4.0);
        // request quality strip
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            mini_stat(ui, "AVG", &format!("{:.0} ms", stats.avg), col_text());
            mini_stat(
                ui,
                "P95",
                &format!("{:.0} ms", stats.p95),
                if stats.p95 > 500.0 {
                    col_gold()
                } else {
                    col_text()
                },
            );
            mini_stat(ui, "MAX", &format!("{:.0} ms", stats.max), col_dim());
            mini_stat(
                ui,
                "4XX/5XX",
                &stats.errors.to_string(),
                if stats.errors > 0 {
                    col_gold()
                } else {
                    col_mint()
                },
            );
        });
        let _ = conn;
    });
}

fn vps_card(app: &App, ui: &mut Ui) {
    card().show(ui, |ui| {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::hover());
        let p = ui.painter_at(rect);
        let tag = paint_pill(
            &p,
            Pos2::new(rect.left(), rect.top() + 3.0),
            "04",
            col_accent_dim(),
            false,
        );
        p.text(
            Pos2::new(tag.right() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            "VPS TELEMETRY",
            disp(13.4, col_text()),
            col_text(),
        );

        match (&app.snap.vps, &app.snap.vps_error) {
            (Some(v), _) => {
                let state = v.state.clone().unwrap_or_else(|| "unknown".into());
                let running = state.eq_ignore_ascii_case("running")
                    || state.eq_ignore_ascii_case("started");
                let sy = (w * 0.24).clamp(44.0, 62.0);
                let (band, _) = ui.allocate_exact_size(Vec2::new(w, sy), Sense::hover());
                let p = ui.painter_at(band);
                let accent = if running { col_mint() } else { col_coral() };
                let cx = band.left() + 44.0;
                let cy = band.center().y;
                let radius = (sy * 0.34).clamp(17.0, 23.0);
                p.circle_stroke(Pos2::new(cx, cy), radius, Stroke::new(2.4, col_rule_soft()));
                let frac = if running { 1.0 } else { 0.25 };
                draw_arc(
                    &p,
                    Pos2::new(cx, cy),
                    radius,
                    -std::f32::consts::FRAC_PI_2,
                    -std::f32::consts::FRAC_PI_2 + frac * std::f32::consts::TAU,
                    Stroke::new(2.6, accent),
                );
                p.text(
                    Pos2::new(cx, cy),
                    Align2::CENTER_CENTER,
                    if running { "RUN" } else { "IDLE" },
                    mono_id(8.6),
                    accent,
                );
                p.text(
                    Pos2::new(band.left() + 88.0, band.top() + 10.0),
                    Align2::LEFT_TOP,
                    state.to_uppercase(),
                    mono_id(11.4),
                    accent,
                );
                p.text(
                    Pos2::new(band.left() + 88.0, band.top() + 26.0),
                    Align2::LEFT_TOP,
                    format!("UP {}", uptime_since(v.run_started_at.as_deref())),
                    mono_id(9.4),
                    col_text(),
                );
                p.text(
                    Pos2::new(band.left() + 88.0, band.top() + 40.0),
                    Align2::LEFT_TOP,
                    format!("SINCE {}", fmt_date_time(v.run_started_at.as_deref())),
                    mono_id(7.8),
                    col_faint(),
                );
                ui.add_space(2.0);
                kv_row(
                    ui,
                    "Machine",
                    &truncate(v.name.as_deref().or(v.id.as_deref()).unwrap_or("-"), 26),
                );
                let auto = v
                    .auto_suspend_after_seconds
                    .map(|s| format!("{} min idle", s / 60))
                    .unwrap_or_else(|| "-".into());
                kv_row(ui, "Auto-suspend", &auto);
                if let Some(cd) = v.cooldown_until.as_deref() {
                    kv_row(ui, "Cooldown until", &fmt_date_time(Some(cd)));
                }
                if let Some(upd) = v.updated_at.as_deref() {
                    kv_row(
                        ui,
                        "Updated",
                        &format!("{} ({})", fmt_date_time(Some(upd)), fmt_relative(Some(upd))),
                    );
                }
            }
            (None, Some(err)) => {
                let (band, _) = ui.allocate_exact_size(Vec2::new(w, 54.0), Sense::hover());
                let p = ui.painter_at(band);
                p.rect_filled(band, CornerRadius::same(5), tint(col_gold(), 14));
                p.text(
                    Pos2::new(band.left() + 12.0, band.top() + 12.0),
                    Align2::LEFT_TOP,
                    "TELEMETRY UNAVAILABLE",
                    mono_id(9.4),
                    col_gold(),
                );
                p.text(
                    Pos2::new(band.left() + 12.0, band.top() + 28.0),
                    Align2::LEFT_TOP,
                    truncate(err, fit_chars(w - 24.0, 8.0)),
                    mono_id(8.0),
                    col_dim(),
                );
            }
            (None, None) => {
                let (band, _) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::hover());
                let p = ui.painter_at(band);
                p.rect_filled(band, CornerRadius::same(5), col_ink());
                p.text(
                    Pos2::new(band.center().x, band.center().y - 7.0),
                    Align2::CENTER_CENTER,
                    "NOT LINKED",
                    mono_id(9.2),
                    col_dim(),
                );
                p.text(
                    Pos2::new(band.center().x, band.center().y + 8.0),
                    Align2::CENTER_CENTER,
                    "Add InstaBox key + machine ID in Settings",
                    mono_id(7.8),
                    col_faint(),
                );
            }
        }
    });
}

fn ingest_card(app: &App, ui: &mut Ui) {
    card().show(ui, |ui| {
        section_head(ui, "05", "INGEST MIX", "BY AGENT");
        let mut rows: Vec<(String, u64)> = app
            .snap
            .stats
            .as_ref()
            .map(|s| s.agents.iter().map(|f| (f.id.clone(), f.count)).collect())
            .unwrap_or_default();
        if rows.is_empty() {
            let mut counts: std::collections::BTreeMap<String, u64> =
                std::collections::BTreeMap::new();
            for m in &app.snap.memories {
                if let Some(a) = &m.agent_id {
                    *counts.entry(a.clone()).or_default() += 1;
                }
            }
            rows = counts.into_iter().collect();
        }
        rows.sort_by_key(|a| std::cmp::Reverse(a.1));
        let total: u64 = rows.iter().map(|r| r.1).sum::<u64>().max(1);
        let palette = [
            col_accent(),
            col_cyan(),
            col_gold(),
            col_mint(),
            col_coral(),
            col_dim(),
        ];
        for (i, (name, count)) in rows.iter().take(6).enumerate() {
            let col = palette[i % palette.len()];
            let w = ui.available_width();
            let (row, _) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
            let p = ui.painter_at(row);
            p.rect_filled(
                Rect::from_min_size(Pos2::new(row.left(), row.top() + 7.0), Vec2::new(7.0, 7.0)),
                CornerRadius::same(2),
                col,
            );
            // Fixed columns: name | bar | value. The bar used to run under the
            // right-aligned count/percentage text.
            let value_w = 84.0_f32.min((row.width() * 0.30).max(64.0));
            let name_w = (row.width() * 0.26).clamp(70.0, 130.0);
            let bar_left = row.left() + 14.0 + name_w + 10.0;
            let bar_right = (row.right() - value_w - 10.0).max(bar_left + 20.0);
            p.text(
                Pos2::new(row.left() + 14.0, row.center().y),
                Align2::LEFT_CENTER,
                truncate(name, fit_chars(name_w, 9.4)),
                mono_id(9.4),
                col_text(),
            );
            p.text(
                Pos2::new(row.right() - 4.0, row.center().y),
                Align2::RIGHT_CENTER,
                format!(
                    "{}  /  {:.0}%",
                    count,
                    (*count as f64 / total as f64) * 100.0
                ),
                mono_id(8.6),
                col_dim(),
            );
            let bar_w = bar_right - bar_left;
            if bar_w > 20.0 {
                let bar = Rect::from_min_size(
                    Pos2::new(bar_left, row.center().y - 2.5),
                    Vec2::new(bar_w, 5.0),
                );
                p.rect_filled(bar, CornerRadius::same(2), col_rule_soft());
                let fill = Rect::from_min_size(
                    bar.min,
                    Vec2::new((bar_w * (*count as f32 / total as f32)).max(2.0), 5.0),
                );
                p.rect_filled(fill, CornerRadius::same(2), col);
            }
        }
        if rows.is_empty() {
            ui.label(mono(
                "No agent facets returned by /v1/stats.",
                8.4,
                col_dim(),
            ));
        }
    });
}
