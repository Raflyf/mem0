use super::*;
use crate::app::GraphMode;
use crate::model::*;
use crate::widgets;
use eframe::egui::{
    self, Align2, CornerRadius, Frame, Margin, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, Vec2,
};

const PAGE_SIZE: usize = 30;

pub fn entities(app: &mut App, ui: &mut Ui) {
    match app.graph_mode {
        GraphMode::Graph => super::graph::graph_view(app, ui),
        GraphMode::Entities => entities_index(app, ui),
    }
}

fn entities_index(app: &mut App, ui: &mut Ui) {
    page(ui, "entities_scroll", |ui| {
        let kinds: Vec<String> = {
            let mut k: Vec<String> = app
                .snap
                .entities
                .iter()
                .filter_map(|e| e.kind.clone())
                .collect();
            k.sort();
            k.dedup();
            k
        };
        let right = format!(
            "{}  /  {} KINDS",
            app.ent_sort.label().to_uppercase(),
            kinds.len()
        );
        masthead(ui, "GRAPH  /  ENTITIES", "Entity index", &right);
        super::graph::graph_mode_switch(app, ui);

        // kind distribution band
        let mut counts: Vec<(String, usize)> = kinds
            .iter()
            .map(|k| {
                (
                    k.clone(),
                    app.snap
                        .entities
                        .iter()
                        .filter(|e| e.kind.as_deref() == Some(k.as_str()))
                        .count(),
                )
            })
            .collect();
        counts.sort_by_key(|a| std::cmp::Reverse(a.1));
        let total_ent = app.snap.entities.len().max(1);
        card().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                let all_active = app.ent_kind.is_empty();
                let label = format!("all  {}", app.snap.entities.len());
                if ghost_button(ui, &label, all_active).clicked() {
                    app.ent_kind.clear();
                    app.ent_page = 0;
                }
                for (kind, count) in &counts {
                    let active = app.ent_kind == *kind;
                    if ghost_button(ui, &format!("{kind}  {count}"), active).clicked() {
                        app.ent_kind = if active { String::new() } else { kind.clone() };
                        app.ent_page = 0;
                    }
                }
            });
            ui.add_space(2.0);
            // stacked proportion bar
            let w = ui.available_width();
            let (bar, _) = ui.allocate_exact_size(Vec2::new(w, 8.0), Sense::hover());
            let p = ui.painter_at(bar);
            let palette = [
                col_accent(),
                col_cyan(),
                col_gold(),
                col_mint(),
                col_coral(),
            ];
            let mut x = bar.left();
            for (i, (_, count)) in counts.iter().enumerate() {
                let seg = (bar.width() * (*count as f32 / total_ent as f32)).max(2.0);
                let seg = seg.min(bar.right() - x);
                if seg <= 0.0 {
                    break;
                }
                let r = Rect::from_min_size(
                    Pos2::new(x, bar.top()),
                    Vec2::new((seg - 2.0).max(1.0), 8.0),
                );
                p.rect_filled(r, CornerRadius::same(2), palette[i % palette.len()]);
                x += seg;
            }
        });

        card().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                filter_input(
                    ui,
                    "find",
                    "entity id or name ...",
                    &mut app.ent_search,
                    260.0,
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(mono("ORDER", 7.8, col_faint()));
                    for sort in EntSort::ALL {
                        if ghost_button(ui, sort.label(), app.ent_sort == sort).clicked() {
                            app.ent_sort = sort;
                            app.ent_page = 0;
                        }
                    }
                });
                let dirty = !app.ent_search.is_empty() || !app.ent_kind.is_empty();
                if dirty && ghost_button(ui, "CLEAR  X", false).clicked() {
                    app.ent_search.clear();
                    app.ent_kind.clear();
                    app.ent_page = 0;
                }
            });
        });

        let mut items = filter_entities(&app.snap.entities, &app.ent_search, &app.ent_kind);
        sort_entities(&mut items, app.ent_sort);
        let total = items.len();
        let pages = total.div_ceil(PAGE_SIZE).max(1);
        if app.ent_page >= pages {
            app.ent_page = pages - 1;
        }
        let start = app.ent_page * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(total);
        let max_count = items
            .iter()
            .map(|e| e.total_memories.unwrap_or(0))
            .max()
            .unwrap_or(0)
            .max(1);

        card().show(ui, |ui| {
            widgets::entities_header(ui);
            if total == 0 {
                widgets::empty_state(
                    ui,
                    "NO ENTITIES MATCH",
                    "Entities are facets stored alongside memories.",
                );
            } else {
                let mut clicked: Option<(String, String)> = None;
                for e in &items[start..end] {
                    let e_kind = e.kind.clone().unwrap_or_else(|| "node".into());
                    let selected = app
                        .selected_entity
                        .as_ref()
                        .is_some_and(|(k, id)| k == &e_kind && id == &e.id);
                    let resp = widgets::entity_row(ui, e, max_count);
                    if selected {
                        ui.painter().rect_stroke(
                            resp.rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0, col_accent_dim()),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if resp.clicked() {
                        clicked = Some((e_kind, e.id.clone()));
                    }
                }
                if let Some(key) = clicked {
                    app.selected_entity = Some(key);
                    app.selected_memory = None;
                    app.selected_request = None;
                }
                if let Some(step) = widgets::pager(ui, app.ent_page, pages, start, end, total) {
                    app.ent_page =
                        ((app.ent_page as i32) + step).clamp(0, pages as i32 - 1) as usize;
                }
            }
        });
    });
}

pub fn entity_drawer(app: &mut App, ui: &mut Ui) {
    let Some(e) = app
        .selected_entity
        .as_ref()
        .and_then(|(k, id)| {
            app.snap
                .entities
                .iter()
                .find(|e| e.id == *id && e.kind.as_deref().unwrap_or("node") == k.as_str())
        })
        .cloned()
    else {
        return;
    };
    let kind = e.kind.clone().unwrap_or_else(|| "node".into());
    let col = widgets::kind_color(&kind);
    let label = e.name.clone().unwrap_or_else(|| e.id.clone());
    let mut open_memory: Option<String> = None;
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
        "ENTITY PROFILE",
        mono_id(9.0),
        col_accent(),
    );
    p.text(
        Pos2::new(head.left() + 16.0, head.top() + 27.0),
        Align2::LEFT_TOP,
        format!("{}  /  {}", kind.to_uppercase(), truncate(&e.id, 24)),
        mono_id(7.8),
        col_faint(),
    );
    let close_rect = Rect::from_min_size(
        Pos2::new(head.right() - 38.0, head.top() + 11.0),
        Vec2::new(26.0, 26.0),
    );
    let close = ui.interact(close_rect, ui.scope_id().with("drawer_close_ent"), Sense::click());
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
        app.selected_entity = None;
        return;
    }

    let count = e.total_memories.unwrap_or(0);
    let max_count = app
        .snap
        .entities
        .iter()
        .map(|x| x.total_memories.unwrap_or(0))
        .max()
        .unwrap_or(1)
        .max(1);
    let related: Vec<Memory> = app
        .snap
        .memories
        .iter()
        .filter(|m| match kind.as_str() {
            "user" => m.user_id.as_deref() == Some(e.id.as_str()),
            "agent" => m.agent_id.as_deref() == Some(e.id.as_str()),
            "app" => m.app_id.as_deref() == Some(e.id.as_str()),
            "run" => m.run_id.as_deref() == Some(e.id.as_str()),
            _ => false,
        })
        .cloned()
        .collect();

    ScrollArea::vertical()
        .id_salt("entity_drawer_scroll")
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
                        chip(ui, &kind, col, true);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(mono(
                                format!("{} MEMORIES", fmt_count(count)),
                                10.4,
                                col_text(),
                            ));
                        });
                    });
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(&label)
                            .font(disp(20.0, col_text()))
                            .color(col_text()),
                    );
                    ui.add_space(2.0);
                    ui.label(mono(&e.id, 9.0, col_dim()));
                    ui.add_space(10.0);
                    hairline(ui);
                    ui.add_space(8.0);
                    kv_row(ui, "Type", &kind);
                    kv_row(ui, "Memories", &fmt_count(count));
                    kv_row(ui, "Updated", &fmt_date_time(e.updated_at.as_deref()));
                    kv_row(ui, "Relative", &fmt_relative(e.updated_at.as_deref()));

                    ui.add_space(8.0);
                    ui.label(mono("SHARE OF LARGEST NODE", 8.0, col_accent_dim()));
                    ui.add_space(4.0);
                    let w = ui.available_width();
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(w, 10.0), Sense::hover());
                    let p = ui.painter_at(bar);
                    p.rect_filled(bar, CornerRadius::same(3), col_rule_soft());
                    let frac = (count as f32 / max_count as f32).clamp(0.0, 1.0);
                    if frac > 0.0 {
                        let fill = Rect::from_min_size(
                            bar.min,
                            Vec2::new((bar.width() * frac).max(3.0), bar.height()),
                        );
                        p.rect_filled(fill, CornerRadius::same(3), col);
                    }
                    ui.add_space(10.0);
                    hairline(ui);
                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        ui.label(mono("LINKED RECORDS", 8.0, col_accent_dim()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(mono(format!("{} LOADED", related.len()), 7.8, col_faint()));
                        });
                    });
                    ui.add_space(4.0);
                    if related.is_empty() {
                        ui.label(mono(
                            "No loaded memory references this entity directly.",
                            8.6,
                            col_dim(),
                        ));
                    } else {
                        for (i, m) in related.iter().take(8).enumerate() {
                            if widgets::overview_memory_row(ui, i, m).clicked() {
                                open_memory = Some(m.id.clone());
                            }
                        }
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ghost_button(ui, "COPY ID", false).clicked() {
                            ui.ctx().copy_text(e.id.clone());
                            app.toast_info("Copied to clipboard", "Entity ID copied.");
                        }
                        if ghost_button(ui, "COPY NAME", false).clicked() {
                            ui.ctx().copy_text(label.clone());
                            app.toast_info("Copied to clipboard", "Entity name copied.");
                        }
                    });
                });
        });
    if let Some(id) = open_memory {
        app.selected_entity = None;
        app.selected_memory = Some(id);
    }
}
