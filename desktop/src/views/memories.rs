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
        let modes = facet_options(&[], &app.snap.memories, "mode");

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
                widgets::combo(ui, "mem_mode", "mode", &mut app.mem_mode, &modes, 155.0);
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
                ui.add_space(6.0);
                if ghost_button(ui, "+ ADD", app.ops.mem_add_open).clicked() {
                    app.ops.mem_add_open = !app.ops.mem_add_open;
                    if app.ops.mem_add_open {
                        app.ops.mem_sem_open = false;
                        app.ops.forget_open = false;
                    }
                }
                if ghost_button(ui, "SEMANTIC", app.ops.mem_sem_open).clicked() {
                    app.ops.mem_sem_open = !app.ops.mem_sem_open;
                    if app.ops.mem_sem_open {
                        app.ops.mem_add_open = false;
                        app.ops.forget_open = false;
                    }
                }
                if ghost_button(ui, "FORGET...", app.ops.forget_open).clicked() {
                    app.ops.forget_open = !app.ops.forget_open;
                    if app.ops.forget_open {
                        app.ops.mem_add_open = false;
                        app.ops.mem_sem_open = false;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let dirty = !app.mem_search.is_empty()
                        || !app.mem_user.is_empty()
                        || !app.mem_agent.is_empty()
                        || !app.mem_app.is_empty()
                        || !app.mem_kind.is_empty()
                        || !app.mem_mode.is_empty();
                    if dirty && ghost_button(ui, "CLEAR FILTERS  X", false).clicked() {
                        app.mem_search.clear();
                        app.mem_user.clear();
                        app.mem_agent.clear();
                        app.mem_app.clear();
                        app.mem_kind.clear();
                        app.mem_mode.clear();
                        app.mem_page = 0;
                    }
                });
            });
        });

        // Inline operator panels: Add Memory, Live Semantic Search, Two-step Forget.
        if app.ops.mem_add_open {
            let mut save_add = false;
            card().show(ui, |ui| {
                section_head(ui, "+", "ADD MEMORY", "USER: RAFLY");
                ui.add_space(4.0);
                ui.add(
                    egui::TextEdit::multiline(&mut app.ops.mem_add_text)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text(
                            egui::RichText::new("Store a durable fact, decision, or fix...")
                                .font(mono_id(9.6))
                                .color(col_faint()),
                        )
                        .font(mono_id(10.0))
                        .text_color(col_text()),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    filter_input(ui, "app", "workspace/app (optional)", &mut app.ops.mem_add_app, 220.0);
                    filter_input(ui, "kind", "project_learning", &mut app.ops.mem_add_kind, 200.0);
                    let busy = app.ops.mem_op_busy;
                    let can_save = !busy && !app.ops.mem_add_text.trim().is_empty();
                    if ui
                        .add_enabled(can_save, |ui: &mut Ui| {
                            primary_button(ui, if busy { "SAVING..." } else { "SAVE" })
                        })
                        .clicked()
                    {
                        save_add = true;
                    }
                    if ghost_button(ui, "CANCEL", false).clicked() {
                        app.ops.mem_add_open = false;
                    }
                });
            });
            if save_add {
                app.add_memory_now();
            }
        }

        if app.ops.mem_sem_open {
            let mut run_sem = false;
            let mut clear_sem = false;
            let mut copy_text: Option<String> = None;
            let mut inspect_id: Option<String> = None;
            card().show(ui, |ui| {
                section_head(ui, "S", "LIVE SEMANTIC SEARCH", "GATEWAY /V1/MEMORIES/SEARCH");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    let resp = filter_input(
                        ui,
                        "query",
                        "semantic query (uses vector + hybrid ranking)",
                        &mut app.ops.mem_sem_query,
                        360.0,
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        run_sem = true;
                    }
                    let busy = app.ops.mem_sem_busy;
                    if ui
                        .add_enabled(!busy && !app.ops.mem_sem_query.trim().is_empty(), |ui: &mut Ui| {
                            primary_button(ui, if busy { "SEARCHING..." } else { "SEARCH" })
                        })
                        .clicked()
                    {
                        run_sem = true;
                    }
                    if app.ops.mem_sem_results.is_some()
                        && ghost_button(ui, "CLEAR", false).clicked()
                    {
                        clear_sem = true;
                    }
                });
                if let Some(results) = app.ops.mem_sem_results.as_ref() {
                    ui.add_space(6.0);
                    if results.is_empty() {
                        ui.label(mono("No semantic matches returned.", 8.8, col_faint()));
                    } else {
                        ui.label(mono(
                            format!("{} MATCH(ES)", results.len()),
                            8.0,
                            col_accent_dim(),
                        ));
                        ui.add_space(4.0);
                        for m in results {
                            let in_snap = app.snap.memories.iter().any(|x| x.id == m.id);
                            inset().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    let kind = memory_kind(m);
                                    chip(ui, kind, widgets::kind_color(kind), false);
                                    if let Some(mode) = memory_capture_mode(m) {
                                        chip(ui, mode, widgets::capture_mode_color(mode), false);
                                    }
                                    if let Some(a) = m.app_id.as_deref() {
                                        chip(ui, a, col_dim(), false);
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if in_snap
                                                && ghost_button(ui, "INSPECT", false).clicked()
                                            {
                                                inspect_id = Some(m.id.clone());
                                            }
                                            if ghost_button(ui, "COPY", false).clicked() {
                                                copy_text = Some(m.memory.clone());
                                            }
                                        },
                                    );
                                });
                                ui.add_space(2.0);
                                ui.add(
                                    egui::Label::new(body(truncate(&m.memory, 260), 11.4, col_text()))
                                        .wrap(),
                                );
                            });
                            ui.add_space(4.0);
                        }
                    }
                }
            });
            if let Some(txt) = copy_text {
                ui.ctx().copy_text(txt);
                app.toast_info("Copied to clipboard", "Search hit copied.");
            }
            if let Some(id) = inspect_id {
                app.selected_memory = Some(id);
                app.selected_entity = None;
                app.ops.mem_edit_id = None;
                app.ops.mem_delete_confirm = None;
            }
            if clear_sem {
                app.ops.mem_sem_results = None;
            }
            if run_sem {
                app.search_memories_semantic();
            }
        }

        if app.ops.forget_open {
            let mut run_preview = false;
            let mut run_exec = false;
            let mut clear_prev = false;
            card().show(ui, |ui| {
                section_head(ui, "F", "SEMANTIC FORGET", "TWO-STEP CONFIRM");
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(mono(
                        "Step 1 previews candidate memories and issues a single-use token. Step 2 permanently deletes only the checked IDs.",
                        8.4,
                        col_gold(),
                    ))
                    .wrap(),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    let resp = filter_input(
                        ui,
                        "query",
                        "topic or memory to forget",
                        &mut app.ops.forget_query,
                        280.0,
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        run_preview = true;
                    }
                    filter_input(
                        ui,
                        "app",
                        "app scope (optional)",
                        &mut app.ops.forget_app,
                        180.0,
                    );
                    let busy = app.ops.forget_busy;
                    if ui
                        .add_enabled(
                            !busy && !app.ops.forget_query.trim().is_empty(),
                            |ui: &mut Ui| {
                                primary_button(ui, if busy { "WORKING..." } else { "PREVIEW" })
                            },
                        )
                        .clicked()
                    {
                        run_preview = true;
                    }
                    if ghost_button(ui, "CLOSE", false).clicked() {
                        app.ops.forget_open = false;
                    }
                });
                if let Some(prev) = app.ops.forget_preview.clone() {
                    ui.add_space(8.0);
                    hairline(ui);
                    ui.add_space(6.0);
                    ui.label(mono(
                        format!(
                            "PREVIEW {} CANDIDATE(S)  /  {} SELECTED",
                            prev.candidates.len(),
                            app.ops.forget_selected.len()
                        ),
                        8.2,
                        col_accent(),
                    ));
                    if prev.candidates.is_empty() {
                        ui.label(mono("No candidates matched that query.", 8.8, col_faint()));
                    } else {
                        ScrollArea::vertical()
                            .id_salt("forget_candidates_scroll")
                            .max_height(210.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for c in &prev.candidates {
                                    let mut checked = app.ops.forget_selected.contains(&c.id);
                                    let score = c
                                        .score
                                        .map(|s| format!("  ({s:.2})"))
                                        .unwrap_or_default();
                                    let kind = c.kind.as_deref().unwrap_or("record");
                                    let label = format!(
                                        "[{kind}]{score}  {}",
                                        truncate(&c.memory, 120)
                                    );
                                    if ui.checkbox(&mut checked, mono(label, 8.6, col_text())).changed() {
                                        if checked {
                                            app.ops.forget_selected.insert(c.id.clone());
                                        } else {
                                            app.ops.forget_selected.remove(&c.id);
                                        }
                                    }
                                }
                            });
                        ui.add_space(6.0);
                        ui.checkbox(
                            &mut app.ops.forget_confirm,
                            mono(
                                "I confirm permanent deletion of the selected memories.",
                                8.6,
                                col_red(),
                            ),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let can_exec = !app.ops.forget_busy
                                && app.ops.forget_confirm
                                && !app.ops.forget_selected.is_empty();
                            if ui
                                .add_enabled(can_exec, |ui: &mut Ui| {
                                    ghost_button(ui, "DELETE SELECTED", can_exec)
                                })
                                .clicked()
                            {
                                run_exec = true;
                            }
                            if ghost_button(ui, "DISCARD PREVIEW", false).clicked() {
                                clear_prev = true;
                            }
                        });
                    }
                }
            });
            if clear_prev {
                app.ops.forget_preview = None;
                app.ops.forget_selected.clear();
                app.ops.forget_confirm = false;
            }
            if run_preview {
                app.run_forget_preview();
            }
            if run_exec {
                app.run_forget_execute();
            }
        }

        // Filter state must be applied after rendering; we temporarily render from computed refs.
        let mut items: Vec<&Memory> = filter_memories(
            &app.snap.memories,
            &app.mem_search,
            &app.mem_user,
            &app.mem_agent,
            &app.mem_app,
            &app.mem_kind,
            &app.mem_mode,
        );
        sort_memories(&mut items, app.mem_sort);
        let total = items.len();
        let pages = total.div_ceil(PAGE_SIZE).max(1);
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
            p.text(
                Pos2::new(head.right() - 12.0, head.center().y),
                Align2::RIGHT_CENTER,
                "KIND / MODE",
                mono_id(8.8),
                col_faint(),
            );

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
                    app.ops.mem_edit_id = None;
                    app.ops.mem_delete_confirm = None;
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
        &app.mem_mode,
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
    app.ensure_memory_detail(&m.id);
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
    let close = ui.interact(close_rect, ui.scope_id().with("drawer_close_mem"), Sense::click());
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
        app.ops.mem_edit_id = None;
        app.ops.mem_delete_confirm = None;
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
                    // kind + capture_mode badges
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                        let kind = memory_kind(&m);
                        chip(ui, kind, widgets::kind_color(kind), true);
                        if let Some(mode) = memory_capture_mode(&m) {
                            chip(ui, mode, widgets::capture_mode_color(mode), false);
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(mono(
                        format!(
                            "{}  /  {}  /  {}",
                            fmt_time_hms(m.created_at.as_deref()),
                            fmt_date_time(m.created_at.as_deref()),
                            m.created_at
                                .as_deref()
                                .map(|_| fmt_relative(m.created_at.as_deref()))
                                .unwrap_or_else(|| "-".into())
                        ),
                        8.0,
                        col_accent_dim(),
                    ));
                    ui.add_space(8.0);
                    hairline(ui);
                    ui.add_space(8.0);

                    // full record text (or inline editor)
                    let editing = app.ops.mem_edit_id.as_deref() == Some(m.id.as_str());
                    let mut save_edit: Option<String> = None;
                    let mut cancel_edit = false;
                    if editing {
                        ui.add(
                            egui::TextEdit::multiline(&mut app.ops.mem_edit_text)
                                .desired_rows(4)
                                .desired_width(f32::INFINITY)
                                .font(mono_id(10.0))
                                .text_color(col_text()),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let busy = app.ops.mem_op_busy;
                            let can_save = !busy && !app.ops.mem_edit_text.trim().is_empty();
                            if ui
                                .add_enabled(can_save, |ui: &mut Ui| {
                                    primary_button(ui, if busy { "SAVING..." } else { "SAVE" })
                                })
                                .clicked()
                            {
                                save_edit = Some(app.ops.mem_edit_text.clone());
                            }
                            if ghost_button(ui, "CANCEL", false).clicked() {
                                cancel_edit = true;
                            }
                        });
                    } else {
                        ui.label(
                            egui::RichText::new(&m.memory)
                                .font(disp(13.4, col_text()))
                                .color(col_text()),
                        );
                    }
                    if cancel_edit {
                        app.ops.mem_edit_id = None;
                    }
                    if let Some(txt) = save_edit {
                        app.save_memory_edit(m.id.clone(), txt);
                    }
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        if !editing && ghost_button(ui, "EDIT", false).clicked() {
                            app.ops.mem_edit_id = Some(m.id.clone());
                            app.ops.mem_edit_text = m.memory.clone();
                            app.ops.mem_delete_confirm = None;
                        }
                        let armed = app.ops.mem_delete_confirm.as_deref() == Some(m.id.as_str());
                        if armed {
                            let busy = app.ops.mem_op_busy;
                            if ui
                                .add_enabled(!busy, |ui: &mut Ui| {
                                    ghost_button(ui, if busy { "DELETING..." } else { "CONFIRM DELETE" }, true)
                                })
                                .clicked()
                            {
                                app.delete_memory_now(m.id.clone());
                            }
                            if ghost_button(ui, "CANCEL", false).clicked() {
                                app.ops.mem_delete_confirm = None;
                            }
                        } else if ghost_button(ui, "DELETE", false).clicked() {
                            app.ops.mem_delete_confirm = Some(m.id.clone());
                        }
                    });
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
                    if let Some(v) = memory_capture_mode(&m) {
                        route.push(("capture_mode", v.to_string()));
                    }
                    if let Some(v) = meta_str(&m, "raw_kind") {
                        route.push(("raw_kind", v.to_string()));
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

                    // Bi-temporal validity badge (Graphiti-style).
                    if let Some(v) = app.ops.mem_validity.as_ref() {
                        ui.add_space(10.0);
                        hairline(ui);
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(mono("VALIDITY", 8.0, col_accent_dim()));
                            if v.is_current {
                                chip(ui, "CURRENT", col_mint(), false);
                            } else {
                                chip(ui, "SUPERSEDED", col_gold(), false);
                            }
                        });
                        if let Some(vf) = v.valid_from.as_deref() {
                            kv_row(ui, "Valid from", &fmt_date_time(Some(vf)));
                        }
                        if let Some(vu) = v.valid_until.as_deref() {
                            kv_row(ui, "Valid until", &fmt_date_time(Some(vu)));
                        }
                        if let Some(sb) = v.superseded_by.as_deref() {
                            kv_row(ui, "Replaced by", &truncate(sb, 20));
                        }
                    }

                    // Live history & relations loaded on demand when drawer opens.
                    ui.add_space(10.0);
                    hairline(ui);
                    ui.add_space(8.0);
                    ui.label(mono("HISTORY", 8.0, col_accent_dim()));
                    ui.add_space(4.0);
                    if app.ops.mem_history.is_empty() {
                        ui.label(mono("No history entries recorded.", 8.2, col_faint()));
                    } else {
                        for h in app.ops.mem_history.iter().take(10) {
                            inset().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(mono(
                                    format!(
                                        "{}  ·  {}",
                                        h.event.as_deref().unwrap_or("EVENT"),
                                        fmt_date_time(h.created_at.as_deref())
                                    ),
                                    7.8,
                                    col_accent(),
                                ));
                                if let Some(new_t) = h.new_memory.as_deref() {
                                    ui.add(
                                        egui::Label::new(mono(truncate(new_t, 160), 8.2, col_text()))
                                            .wrap(),
                                    );
                                } else if let Some(old_t) = h.old_memory.as_deref() {
                                    ui.add(
                                        egui::Label::new(mono(truncate(old_t, 160), 8.2, col_dim()))
                                            .wrap(),
                                    );
                                }
                            });
                            ui.add_space(3.0);
                        }
                    }

                    ui.add_space(8.0);
                    hairline(ui);
                    ui.add_space(8.0);
                    ui.label(mono("RELATIONS", 8.0, col_accent_dim()));
                    ui.add_space(4.0);
                    if app.ops.mem_relations.is_empty() {
                        ui.label(mono("No linked relations.", 8.2, col_faint()));
                    } else {
                        for r in app.ops.mem_relations.iter().take(12) {
                            inset().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    chip(ui, &r.relation, col_accent(), false);
                                    chip(ui, &r.status, col_dim(), false);
                                    if !r.direction.is_empty() {
                                        ui.label(mono(&r.direction, 7.6, col_faint()));
                                    }
                                });
                                if let Some(txt) = r.memory.as_deref() {
                                    ui.add(
                                        egui::Label::new(mono(truncate(txt, 140), 8.2, col_dim()))
                                            .wrap(),
                                    );
                                } else {
                                    ui.label(mono(truncate(&r.memory_id, 28), 7.8, col_faint()));
                                }
                            });
                            ui.add_space(3.0);
                        }
                    }
                });
        });
}
