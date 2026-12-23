use super::*;
use crate::model::*;
use crate::widgets;
use eframe::egui::{
    self, Align2, CornerRadius, Frame, Margin, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, Vec2,
};

const PAGE_SIZE: usize = 50;

pub fn memories(app: &mut App, ui: &mut Ui) {
    page(ui, "memories_scroll", |ui| {
        let sorted_desc = format!(
            "{}  /  FILTERED {} OF {}",
            app.mem_sort.label().to_uppercase(),
            filtered_count(app),
            app.snap.memories.len()
        );
        masthead(ui, "LEDGER  /  MEMORIES", "Memory vault", &sorted_desc);

        let users = facet_options(
            app.snap
                .stats
                .as_ref()
                .map(|s| s.users.as_slice())
                .unwrap_or(&[]),
            &app.snap.memories,
            "user",
        );
        let agents = facet_options(
            app.snap
                .stats
                .as_ref()
                .map(|s| s.agents.as_slice())
                .unwrap_or(&[]),
            &app.snap.memories,
            "agent",
        );
        let apps = facet_options(
            app.snap
                .stats
                .as_ref()
                .map(|s| s.apps.as_slice())
                .unwrap_or(&[]),
            &app.snap.memories,
            "app",
        );
        let kinds = facet_options(&[], &app.snap.memories, "kind");

        // Toolbar card
        card().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                let resp = filter_input(
                    ui,
                    "find",
                    "text, id, tag, metadata ...",
                    &mut app.mem_search,
                    270.0,
                );
                if app.focus_search {
                    resp.request_focus();
                    app.focus_search = false;
                }
                widgets::combo(ui, "mem_user", "user", &mut app.mem_user, &users, 140.0);
                widgets::combo(ui, "mem_agent", "agent", &mut app.mem_agent, &agents, 140.0);
                widgets::combo(ui, "mem_app", "app", &mut app.mem_app, &apps, 130.0);
                widgets::combo(ui, "mem_kind", "kind", &mut app.mem_kind, &kinds, 150.0);
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.label(mono("SORT", 7.8, col_faint()));
                for sort in MemSort::ALL {
                    if ghost_button(ui, sort.label(), app.mem_sort == sort).clicked() {
                        app.mem_sort = sort;
                        app.mem_page = 0;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let dirty = !app.mem_search.is_empty()
                        || !app.mem_user.is_empty()
                        || !app.mem_agent.is_empty()
                        || !app.mem_app.is_empty()
                        || !app.mem_kind.is_empty();
                    if dirty && ghost_button(ui, "CLEAR FILTERS  X", false).clicked() {
                        app.mem_search.clear();
                        app.mem_user.clear();
                        app.mem_agent.clear();
                        app.mem_app.clear();
                        app.mem_kind.clear();
                        app.mem_page = 0;
                    }
                });
            });
        });

        // Filter state must be applied after rendering; we temporarily render from computed refs.
        let mut items: Vec<&Memory> = filter_memories(
            &app.snap.memories,
            &app.mem_search,
            &app.mem_user,
            &app.mem_agent,
            &app.mem_app,
            &app.mem_kind,
        );
        sort_memories(&mut items, app.mem_sort);
        let total = items.len();
        let pages = ((total + PAGE_SIZE - 1) / PAGE_SIZE).max(1);
        if app.mem_page >= pages {
            app.mem_page = pages - 1;
        }
        let start = app.mem_page * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(total);

        card().show(ui, |ui| {
            // table header
            let w = ui.available_width();
            let (head, _) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
            let p = ui.painter_at(head);
            p.hline(
                head.x_range(),
                head.bottom() - 0.5,
                Stroke::new(1.0, col_rule_soft()),
            );
            let y = head.center().y - 4.0;
            paint_caps(&p, Pos2::new(head.left() + 12.0, y), "time", col_faint());
            paint_caps(&p, Pos2::new(head.left() + 92.0, y), "record", col_faint());
            paint_caps(&p, Pos2::new(head.right() - 150.0, y), "kind", col_faint());

            if total == 0 {
                widgets::empty_state(
                    ui,
                    "NO MATCHING MEMORIES",
                    "Adjust filters or press / to search another phrase.",
                );
            } else {
                let mut clicked: Option<String> = None;
                for m in &items[start..end] {
                    let selected = app.selected_memory.as_deref() == Some(m.id.as_str());
                    let resp = widgets::memory_row(ui, m, selected);
                    if resp.clicked() {
                        clicked = Some(m.id.clone());
                    }
                }
                if let Some(id) = clicked {
                    app.selected_memory = Some(id);
                    app.selected_entity = None;
                }
                if let Some(step) = widgets::pager(ui, app.mem_page, pages, start, end, total) {
                    app.mem_page =
                        ((app.mem_page as i32) + step).clamp(0, pages as i32 - 1) as usize;
                }
                let _ = app.mem_sort.label(); // keep label usage explicit for future combos
            }
        });
    });
}

fn filtered_count(app: &App) -> usize {
    filter_memories(
        &app.snap.memories,
        &app.mem_search,
        &app.mem_user,
        &app.mem_agent,
        &app.mem_app,
        &app.mem_kind,
    )
    .len()
}

pub fn memory_drawer(app: &mut App, ui: &mut Ui) {
    let Some(m) = app
        .selected_memory
        .as_ref()
        .and_then(|id| app.snap.memories.iter().find(|m| &m.id == id))
        .cloned()
    else {
        return;
    };
    let w = ui.available_width();
    // Header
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
        "MEMORY RECORD",
        mono_id(9.0),
        col_accent(),
    );
    p.text(
        Pos2::new(head.left() + 16.0, head.top() + 27.0),
        Align2::LEFT_TOP,
        format!("INSPECTOR  /  {}", truncate(&m.id, 22)),
        mono_id(7.8),
        col_faint(),
    );
    let close_rect = Rect::from_min_size(
        Pos2::new(head.right() - 38.0, head.top() + 11.0),
        Vec2::new(26.0, 26.0),
    );
    let close = ui.interact(close_rect, ui.id().with("drawer_close_mem"), Sense::click());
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
        app.selected_memory = None;
        return;
    }

    ScrollArea::vertical()
        .id_salt("memory_drawer_scroll")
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
                    // kind + timestamp
                    ui.horizontal(|ui| {
                        let kind = memory_kind(&m);
                        chip(ui, kind, widgets::kind_color(kind), true);
                        if let Some(mode) = meta_str(&m, "capture_mode") {
                            chip(ui, mode, col_dim(), false);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(mono(
                                fmt_time_hms(m.created_at.as_deref()),
                                10.6,
                                col_accent(),
                            ));
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(mono(
                        format!(
                            "{}  /  {}",
                            fmt_date_time(m.created_at.as_deref()),
                            m.created_at
                                .as_deref()
                                .map(|_| fmt_relative(m.created_at.as_deref()))
                                .unwrap_or_else(|| "-".into())
                        ),
                        8.0,
                        col_faint(),
                    ));
                    ui.add_space(8.0);
                    hairline(ui);
                    ui.add_space(8.0);

                    // full record text
                    ui.label(
                        egui::RichText::new(&m.memory)
                            .font(disp(13.4, col_text()))
                            .color(col_text()),
                    );
                    ui.add_space(10.0);
                    hairline(ui);
                    ui.add_space(8.0);

                    // routing / ownership
                    let mut route: Vec<(&str, String)> = Vec::new();
                    if let Some(v) = &m.user_id {
                        route.push(("user_id", v.clone()));
                    }
                    if let Some(v) = &m.agent_id {
                        route.push(("agent_id", v.clone()));
                    }
                    if let Some(v) = &m.app_id {
                        route.push(("app_id", v.clone()));
                    }
                    if let Some(v) = &m.run_id {
                        route.push(("run_id", v.clone()));
                    }
                    if let Some(v) = &m.source {
                        route.push(("source", v.clone()));
                    }
                    if let Some(v) = &m.updated_at {
                        route.push(("updated_at", fmt_date_time(Some(v))));
                    }
                    if let Some(v) = meta_str(&m, "session_id") {
                        route.push(("session_id", truncate(v, 26)));
                    }
                    for (k, v) in route {
                        kv_row(ui, k, &v);
                    }
                    ui.add_space(8.0);
                    hairline(ui);
                    ui.add_space(8.0);

                    ui.label(mono("METADATA  /  RAW JSON", 8.0, col_accent_dim()));
                    ui.add_space(4.0);
                    inset().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ScrollArea::both()
                            .id_salt("meta_scroll")
                            .max_height(220.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(metadata_pretty(&m))
                                        .font(mono_id(9.0))
                                        .color(col_mint()),
                                );
                            });
                    });

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ghost_button(ui, "COPY TEXT", false).clicked() {
                            ui.ctx().copy_text(m.memory.clone());
                            app.toast_info("Copied to clipboard", "Memory text copied.");
                        }
                        if ghost_button(ui, "COPY ID", false).clicked() {
                            ui.ctx().copy_text(m.id.clone());
                            app.toast_info("Copied to clipboard", "Memory ID copied.");
                        }
                        if ghost_button(ui, "COPY JSON", false).clicked() {
                            ui.ctx().copy_text(metadata_pretty(&m));
                            app.toast_info("Copied to clipboard", "Metadata JSON copied.");
                        }
                    });
                    if let Some(same) = m.agent_id.as_deref() {
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(mono("SAME AGENT", 7.8, col_faint()));
                            ui.label(mono(
                                format!(
                                    "{}  ({} total records)",
                                    same,
                                    app.snap
                                        .memories
                                        .iter()
                                        .filter(|x| x.agent_id.as_deref() == Some(same))
                                        .count()
                                ),
                                8.6,
                                col_dim(),
                            ));
                        });
                    }
                });
        });
}
