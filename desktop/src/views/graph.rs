//! Interactive force-directed memory graph view.
//!
//! Layout runs off the UI thread in `crate::api::fetch_graph`; this module
//! handles filtering, pan/zoom/node dragging, focus highlighting, and the
//! selected-node inspector.
use super::{card, chip, filter_input, ghost_button, hairline, kv_row, masthead};
use crate::app::{App, GraphMode};
use crate::model::{fmt_date_time, fmt_relative, GraphEdge, GraphNode};
use crate::theme::*;
use crate::widgets::kind_color;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Layout, Margin, Pos2, Rect,
    Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use std::collections::HashMap;

const MIN_ZOOM: f32 = 0.35;
const MAX_ZOOM: f32 = 4.5;
const MAX_WORLD_COORD: f32 = 1.8;
const MAX_AUTO_LABELS: usize = 80;
const LABEL_ZOOM_THRESHOLD: f32 = 1.8;

const LEGEND_EDGES: [(&str, &str, bool); 5] = [
    ("similar", "similar", true),
    ("session", "session", true),
    ("file", "file", true),
    ("project", "project", true),
    ("explicit", "linked", false),
];

/// Segmented mode switcher shared by the graph canvas and the entity index.
pub fn graph_mode_switch(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if ghost_button(ui, "GRAPH", app.graph_mode == GraphMode::Graph).clicked() {
            app.graph_mode = GraphMode::Graph;
        }
        if ghost_button(ui, "ENTITIES", app.graph_mode == GraphMode::Entities).clicked() {
            app.graph_mode = GraphMode::Entities;
        }
    });
}

fn graph_kind_color(kind: &str) -> Color32 {
    match kind {
        "error_resolution" => col_red(),
        "project_learning" => col_violet(),
        "implementation" => col_accent(),
        "decision" => col_cyan(),
        "verification" => col_mint(),
        "session_summary" | "session_digest" => col_gold(),
        "auto_capture" => col_coral(),
        "record" => col_dim(),
        _ => {
            let base = kind_color(kind);
            if base != col_dim() {
                return base;
            }
            let palette = [
                col_violet(),
                col_cyan(),
                col_gold(),
                col_mint(),
                col_coral(),
                col_accent(),
            ];
            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
            for b in kind.as_bytes() {
                h ^= *b as u64;
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
            palette[(h as usize) % palette.len()]
        }
    }
}

pub fn relation_color(relation: &str, implicit: bool) -> Color32 {
    match relation {
        "similar" => col_cyan(),
        "session" => col_gold(),
        "file" => col_mint(),
        "project" => col_coral(),
        "updates" | "linked" => col_accent(),
        "extends" => col_mint(),
        "derives" => col_violet(),
        "duplicate" | "contradicts" => col_red(),
        _ if implicit => col_faint(),
        _ => col_accent(),
    }
}

fn node_matches(node: &GraphNode, query: &str, kind: &str, app_filter: &str) -> bool {
    if !kind.is_empty() && node.kind != kind {
        return false;
    }
    if !app_filter.is_empty() && node.app_id.as_deref().unwrap_or("") != app_filter {
        return false;
    }
    if query.is_empty() {
        return true;
    }
    node.label.to_ascii_lowercase().contains(query)
        || node.id.to_ascii_lowercase().contains(query)
        || node.kind.to_ascii_lowercase().contains(query)
        || node
            .app_id
            .as_deref()
            .is_some_and(|s| s.to_ascii_lowercase().contains(query))
        || node
            .session_id
            .as_deref()
            .is_some_and(|s| s.to_ascii_lowercase().contains(query))
        || node
            .project_id
            .as_deref()
            .is_some_and(|s| s.to_ascii_lowercase().contains(query))
        || node
            .files
            .iter()
            .any(|f| f.to_ascii_lowercase().contains(query))
}

fn node_radius(degree: u32) -> f32 {
    (2.5 + (degree as f32).sqrt() * 1.35).clamp(2.6, 7.6)
}

fn kind_filter_chip(ui: &mut Ui, label: &str, dot: Option<Color32>, active: bool) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), mono_id(8.8), Color32::PLACEHOLDER);
    let dot_space = if dot.is_some() { 11.0 } else { 0.0 };
    let size = Vec2::new(galley.size().x + 16.0 + dot_space, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter_at(rect);
    let hover_t = anim_bool(ui.ctx(), resp.id.with("hover"), resp.hovered(), 0.12);
    let active_t = anim_bool(ui.ctx(), resp.id.with("active"), active, 0.16);
    let base = lerp_color(col_card(), col_card_hi(), hover_t);
    p.rect_filled(
        rect,
        CornerRadius::same(4),
        lerp_color(base, col_accent(), active_t),
    );
    let border = if active {
        col_accent()
    } else if let Some(c) = dot {
        lerp_color(tint(c, 95), c, hover_t)
    } else {
        lerp_color(col_rule(), col_accent_dim(), hover_t)
    };
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let text_x = if let Some(c) = dot {
        let dot_color = if active { col_on_accent() } else { c };
        p.circle_filled(Pos2::new(rect.left() + 9.0, rect.center().y), 3.2, dot_color);
        rect.left() + 17.0
    } else {
        rect.left() + 8.0
    };
    let txt_base = lerp_color(col_text(), Color32::WHITE, hover_t * 0.35);
    let txt = lerp_color(txt_base, col_on_accent(), active_t);
    p.galley(
        Pos2::new(text_x, rect.center().y - galley.size().y / 2.0),
        galley,
        txt,
    );
    resp
}

pub fn graph_view(app: &mut App, ui: &mut Ui) {
    Frame::new()
        .inner_margin(Margin {
            left: 18,
            right: 18,
            top: 12,
            bottom: 14,
        })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

            let node_count = app.graph.resp.nodes.len();
            let edge_count = app.graph.resp.edges.len();
            let right = if app.graph_loading && app.graph.is_empty() {
                "LOADING".to_string()
            } else if app.graph.fetched_at.is_none() {
                "NOT LOADED".to_string()
            } else if app.graph.resp.truncated {
                format!("{node_count} NODES  /  {edge_count} LINKS  /  TRUNCATED")
            } else {
                format!("{node_count} NODES  /  {edge_count} LINKS")
            };
            masthead(
                ui,
                "MEMORY GRAPH  /  IMPLICIT + EXPLICIT LINKS",
                "Memory graph",
                &right,
            );

            if let Some(err) = app.graph.error.as_deref() {
                if !app.graph.is_empty() {
                    Frame::new()
                        .fill(tint(col_red(), 18))
                        .stroke(Stroke::new(1.0, tint(col_red(), 90)))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.label(mono(truncate(err, 220), 8.4, col_red()));
                        });
                }
            }

            // Toolbar: mode switch + counts on left, view controls on right.
            let mut request_reload = false;
            let mut request_fit = false;
            let mut server_filter_changed = false;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                graph_mode_switch(app, ui);
                if node_count > 0 {
                    let implicit = app.graph.resp.implicit_edges as usize;
                    let explicit = edge_count.saturating_sub(implicit);
                    let mut meta = format!("{explicit} EXP  /  {implicit} IMP");
                    if app.graph.resp.hidden_nodes > 0 {
                        meta.push_str(&format!("  /  {} SUP", app.graph.resp.hidden_nodes));
                    }
                    ui.label(mono(meta, 8.0, col_faint()));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let refresh_label = if app.graph_loading {
                        "LOADING..."
                    } else {
                        "REFRESH"
                    };
                    if ui
                        .add_enabled(!app.graph_loading, |ui: &mut Ui| {
                            ghost_button(ui, refresh_label, app.graph_loading)
                        })
                        .clicked()
                    {
                        request_reload = true;
                    }
                    if ghost_button(ui, "FIT", false).clicked() {
                        request_fit = true;
                    }
                    if ghost_button(ui, "LABELS", app.graph_show_labels).clicked() {
                        app.graph_show_labels = !app.graph_show_labels;
                    }
                    if ghost_button(ui, "SUPERSEDED", app.graph_params.include_superseded).clicked() {
                        app.graph_params.include_superseded = !app.graph_params.include_superseded;
                        server_filter_changed = true;
                    }
                    if ghost_button(ui, "DECLINED", app.graph_params.include_declined).clicked() {
                        app.graph_params.include_declined = !app.graph_params.include_declined;
                        server_filter_changed = true;
                    }
                    if ghost_button(ui, "IMPLICIT", app.graph_params.include_implicit).clicked() {
                        app.graph_params.include_implicit = !app.graph_params.include_implicit;
                        server_filter_changed = true;
                    }
                });
            });
            if request_reload || server_filter_changed {
                app.force_load_graph();
            }
            if request_fit {
                app.graph_zoom = 1.0;
                app.graph_pan = (0.0, 0.0);
            }

            // Collect kind & app counts once for filter chips.
            let (kind_counts, app_counts) = {
                let mut kc: HashMap<&str, usize> = HashMap::new();
                let mut ac: HashMap<&str, usize> = HashMap::new();
                for node in &app.graph.resp.nodes {
                    *kc.entry(node.kind.as_str()).or_insert(0) += 1;
                    if let Some(aid) = node.app_id.as_deref() {
                        if !aid.is_empty() {
                            *ac.entry(aid).or_insert(0) += 1;
                        }
                    }
                }
                let mut kv: Vec<(String, usize)> =
                    kc.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
                kv.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                let mut av: Vec<(String, usize)> =
                    ac.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
                av.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                av.truncate(6);
                (kv, av)
            };

            let query_lc = app.graph_search.trim().to_ascii_lowercase();
            let filter_active =
                !query_lc.is_empty() || !app.graph_kind.is_empty() || !app.graph_app.is_empty();
            let matched: Vec<bool> = app
                .graph
                .resp
                .nodes
                .iter()
                .map(|n| node_matches(n, &query_lc, &app.graph_kind, &app.graph_app))
                .collect();
            let matched_count = matched.iter().filter(|&&m| m).count();

            // Filter row: search + kind chips (with node colors) + optional app chips.
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                filter_input(
                    ui,
                    "find",
                    "text, app, file, session ...",
                    &mut app.graph_search,
                    220.0,
                );
                let all_label = if filter_active {
                    format!("all  {matched_count}/{node_count}")
                } else {
                    format!("all  {node_count}")
                };
                if kind_filter_chip(ui, &all_label, None, app.graph_kind.is_empty()).clicked() {
                    app.graph_kind.clear();
                }
                for (kind, count) in &kind_counts {
                    let active = app.graph_kind == *kind;
                    let col = graph_kind_color(kind);
                    if kind_filter_chip(ui, &format!("{kind}  {count}"), Some(col), active)
                        .clicked()
                    {
                        app.graph_kind = if active {
                            String::new()
                        } else {
                            kind.clone()
                        };
                    }
                }
                if filter_active && kind_filter_chip(ui, "CLEAR", None, false).clicked() {
                    app.graph_search.clear();
                    app.graph_kind.clear();
                    app.graph_app.clear();
                }
            });

            if app_counts.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                    ui.label(mono("APP", 7.8, col_faint()));
                    if kind_filter_chip(ui, "any", None, app.graph_app.is_empty()).clicked() {
                        app.graph_app.clear();
                    }
                    for (aid, count) in &app_counts {
                        let active = app.graph_app == *aid;
                        if kind_filter_chip(ui, &format!("{aid}  {count}"), None, active).clicked()
                        {
                            app.graph_app = if active { String::new() } else { aid.clone() };
                        }
                    }
                });
            }

            // Main body: graph canvas + optional inline node inspector.
            let avail_h = (ui.available_height() - 4.0).max(260.0);
            let total_w = ui.available_width();
            let show_inspector = app.selected_memory.is_none()
                && app.graph_selected.as_deref().is_some_and(|id| {
                    app.graph.resp.nodes.iter().any(|n| n.id == id)
                });
            let inspector_w = if show_inspector {
                (total_w * 0.29).clamp(260.0, 320.0)
            } else {
                0.0
            };
            let gap = if show_inspector { 8.0 } else { 0.0 };
            let canvas_w = (total_w - inspector_w - gap).max(240.0);

            let mut inspector_action: InspectorAction = InspectorAction::None;
            ui.allocate_ui_with_layout(
                Vec2::new(total_w, avail_h),
                Layout::left_to_right(Align::TOP),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    Frame::new()
                        .fill(col_surface())
                        .stroke(Stroke::new(1.0, col_rule_soft()))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(0))
                        .show(ui, |ui| {
                            let size = Vec2::new(canvas_w - 2.0, (avail_h - 2.0).max(280.0));
                            let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
                            draw_graph(app, ui, rect, &resp, &matched, filter_active);
                        });

                    if show_inspector {
                        ui.add_space(gap);
                        inspector_action = draw_inspector(app, ui, inspector_w, avail_h);
                    }
                },
            );

            match inspector_action {
                InspectorAction::None => {}
                InspectorAction::Close => app.graph_selected = None,
                InspectorAction::SelectNode(id) => app.graph_selected = Some(id),
                InspectorAction::CenterNode(idx) => {
                    if let Some(&(wx, wy)) = app.graph.pos.get(idx) {
                        let base = (canvas_w - 2.0).min((avail_h - 2.0).max(280.0)) * 0.44;
                        let scale = base * app.graph_zoom;
                        app.graph_pan = (-wx * scale, -wy * scale);
                    }
                }
                InspectorAction::OpenMemory(id) => {
                    app.selected_entity = None;
                    app.selected_request = None;
                    app.selected_memory = Some(id);
                }
                InspectorAction::CopyId(id) => {
                    ui.ctx().copy_text(id);
                    app.toast_info("Copied to clipboard", "Memory ID copied.");
                }
            }
        });
}

enum InspectorAction {
    None,
    Close,
    SelectNode(String),
    CenterNode(usize),
    OpenMemory(String),
    CopyId(String),
}

fn draw_graph(
    app: &mut App,
    ui: &mut Ui,
    rect: Rect,
    resp: &Response,
    matched: &[bool],
    filter_active: bool,
) {
    let p = ui.painter_at(rect);

    // Subtle dot grid so panning and zoom have a spatial anchor.
    let step = 34.0;
    let dot_col = tint(col_rule(), 85);
    let mut y = rect.top() + 17.0;
    while y < rect.bottom() {
        let mut x = rect.left() + 17.0;
        while x < rect.right() {
            p.circle_filled(Pos2::new(x, y), 1.0, dot_col);
            x += step;
        }
        y += step;
    }

    if app.graph_loading && app.graph.is_empty() {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Loading memory graph...",
            mono_id(10.0),
            col_dim(),
        );
        return;
    }
    if app.graph.is_empty() {
        let msg = app
            .graph
            .error
            .as_deref()
            .unwrap_or("No memories to graph yet. Click REFRESH to load.");
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            truncate(msg, 120),
            mono_id(9.6),
            if app.graph.error.is_some() {
                col_red()
            } else {
                col_dim()
            },
        );
        return;
    }

    let n = app.graph.resp.nodes.len();
    let mut id_to_idx: HashMap<&str, usize> = HashMap::with_capacity(n);
    for (i, node) in app.graph.resp.nodes.iter().enumerate() {
        id_to_idx.insert(node.id.as_str(), i);
    }

    // Build screen-space positions and index edge endpoints once per frame.
    let base = (rect.width().min(rect.height()) * 0.48).max(40.0);
    let scale = base * app.graph_zoom;
    let center = rect.center() + Vec2::new(app.graph_pan.0, app.graph_pan.1);

    let mut screen_pos: Vec<Pos2> = Vec::with_capacity(n);
    let mut degrees: Vec<u32> = Vec::with_capacity(n);
    for (i, node) in app.graph.resp.nodes.iter().enumerate() {
        let &(wx, wy) = app.graph.pos.get(i).unwrap_or(&(0.0, 0.0));
        screen_pos.push(center + Vec2::new(wx * scale, wy * scale));
        degrees.push(node.degree);
    }

    let mut edge_pairs: Vec<(usize, usize, usize)> = Vec::with_capacity(app.graph.resp.edges.len());
    for (ei, edge) in app.graph.resp.edges.iter().enumerate() {
        let (Some(&a), Some(&b)) = (
            id_to_idx.get(edge.source.as_str()),
            id_to_idx.get(edge.target.as_str()),
        ) else {
            continue;
        };
        if a != b {
            edge_pairs.push((ei, a, b));
        }
    }

    // Hit-test hovered node (and press origin on drag start so fast drags grab small nodes).
    let hit_test = |pt: Option<Pos2>| -> Option<usize> {
        let ptr = pt?;
        if !rect.contains(ptr) {
            return None;
        }
        let mut best: Option<usize> = None;
        let mut best_dist = f32::MAX;
        let mut best_matched = false;
        for (i, &sp) in screen_pos.iter().enumerate() {
            let hit_r = (node_radius(degrees[i]) + 4.5).max(10.0);
            let dist = sp.distance(ptr);
            if dist <= hit_r {
                let is_matched = !filter_active || matched.get(i).copied().unwrap_or(true);
                let better = (is_matched && !best_matched)
                    || (is_matched == best_matched && dist < best_dist);
                if better {
                    best_dist = dist;
                    best_matched = is_matched;
                    best = Some(i);
                }
            }
        }
        best
    };
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let hovered_idx = hit_test(pointer);

    // Handle pointer-anchored wheel zoom.
    if resp.hovered() {
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_y.abs() > 0.1 && scale > 0.001 {
            let factor = (scroll_y * 0.0018).exp();
            let new_zoom = (app.graph_zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
            if (new_zoom - app.graph_zoom).abs() > 1e-4 {
                let anchor = pointer.unwrap_or(rect.center());
                let new_scale = base * new_zoom;
                let world = (anchor - center) / scale;
                let new_pan = anchor - rect.center() - world * new_scale;
                if new_pan.x.is_finite() && new_pan.y.is_finite() {
                    app.graph_zoom = new_zoom;
                    app.graph_pan = (new_pan.x, new_pan.y);
                }
            }
        }
    }

    // Drag node or pan canvas.
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin()).or(pointer);
        app.graph_drag_node = hit_test(origin).map(|i| app.graph.resp.nodes[i].id.clone());
    }
    if resp.dragged() {
        let delta = resp.drag_delta();
        if let Some(drag_id) = app.graph_drag_node.as_deref() {
            if let Some(&idx) = id_to_idx.get(drag_id) {
                if let Some(slot) = app.graph.pos.get_mut(idx) {
                    if scale > 0.001 {
                        slot.0 = (slot.0 + delta.x / scale).clamp(-MAX_WORLD_COORD, MAX_WORLD_COORD);
                        slot.1 = (slot.1 + delta.y / scale).clamp(-MAX_WORLD_COORD, MAX_WORLD_COORD);
                    }
                }
            }
        } else {
            app.graph_pan.0 += delta.x;
            app.graph_pan.1 += delta.y;
        }
    }
    if resp.drag_stopped() {
        app.graph_drag_node = None;
    }
    if resp.clicked() {
        app.graph_selected = hovered_idx.map(|i| app.graph.resp.nodes[i].id.clone());
    }
    app.graph_hovered = hovered_idx.map(|i| app.graph.resp.nodes[i].id.clone());

    if resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    } else if hovered_idx.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    } else if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }

    // Focus set: selected node takes precedence over hover for edge dimming.
    let selected_idx = app
        .graph_selected
        .as_deref()
        .and_then(|id| id_to_idx.get(id).copied());
    let focus_idx = selected_idx.or(hovered_idx);
    let mut is_neighbor = vec![false; n];
    if let Some(fi) = focus_idx {
        is_neighbor[fi] = true;
        for &(_, a, b) in &edge_pairs {
            if a == fi {
                is_neighbor[b] = true;
            } else if b == fi {
                is_neighbor[a] = true;
            }
        }
    }

    // Edges.
    let cull_rect = rect.expand(40.0);
    for &(ei, a, b) in &edge_pairs {
        let pa = screen_pos[a];
        let pb = screen_pos[b];
        if !cull_rect.contains(pa) && !cull_rect.contains(pb) {
            continue;
        }
        let edge = &app.graph.resp.edges[ei];
        let col = relation_color(&edge.relation, edge.implicit);
        let both_match = !filter_active
            || (matched.get(a).copied().unwrap_or(true) && matched.get(b).copied().unwrap_or(true));
        let (alpha, width) = if let Some(fi) = focus_idx {
            if a == fi || b == fi {
                (
                    if edge.implicit { 195 } else { 235 },
                    if edge.implicit { 1.4 } else { 1.9 },
                )
            } else {
                (20, 0.8)
            }
        } else if filter_active {
            if both_match {
                (
                    if edge.implicit { 130 } else { 195 },
                    if edge.implicit { 1.1 } else { 1.5 },
                )
            } else {
                (18, 0.7)
            }
        } else if edge.implicit {
            (125, 1.05)
        } else {
            (215, 1.55)
        };
        p.line_segment([pa, pb], Stroke::new(width, tint(col, alpha)));
        // Subtle luminous highlight on active neighbor edges.
        if let Some(fi) = focus_idx {
            if a == fi || b == fi {
                p.line_segment([pa, pb], Stroke::new(width + 2.4, tint(col, 42)));
            }
        }
    }

    // Nodes.
    let rim_col = col_ink();
    for (i, node) in app.graph.resp.nodes.iter().enumerate() {
        let sp = screen_pos[i];
        if !cull_rect.contains(sp) {
            continue;
        }
        let mut r = node_radius(degrees[i]);
        let is_selected = selected_idx == Some(i);
        let is_hovered = hovered_idx == Some(i);
        if is_selected {
            r += 1.6;
        } else if is_hovered {
            r += 0.9;
        }
        let is_matched = !filter_active || matched.get(i).copied().unwrap_or(true);
        let is_focused = focus_idx.is_none() || is_neighbor[i];
        let alpha = if is_selected || is_hovered {
            255
        } else if focus_idx.is_some() {
            if is_focused && is_matched {
                235
            } else {
                55
            }
        } else if is_matched {
            240
        } else {
            42
        };

        let col = graph_kind_color(&node.kind);
        if is_selected {
            p.circle_filled(sp, r + 6.5, tint(col, 52));
            p.circle_stroke(sp, r + 3.4, Stroke::new(1.5, col_text()));
        } else if is_hovered {
            p.circle_filled(sp, r + 5.0, tint(col, 44));
            p.circle_stroke(sp, r + 2.8, Stroke::new(1.2, tint(col_text(), 220)));
        } else if alpha > 160 && degrees[i] >= 5 {
            p.circle_filled(sp, r + 2.6, tint(col, 24));
        }
        if node.superseded {
            p.circle_filled(sp, r, tint(col_surface(), alpha));
            p.circle_stroke(sp, r, Stroke::new(1.6, tint(col, alpha)));
        } else {
            p.circle_filled(sp, r, tint(col, alpha));
            if alpha > 90 {
                p.circle_stroke(sp, r, Stroke::new(1.0, tint(rim_col, alpha)));
            }
        }
    }

    // Labels: optional auto-labels (capped) plus always-on selected/hovered badge.
    if app.graph_show_labels || app.graph_zoom >= LABEL_ZOOM_THRESHOLD {
        let mut label_order: Vec<usize> = (0..n)
            .filter(|&i| {
                if selected_idx == Some(i) || hovered_idx == Some(i) {
                    return false;
                }
                if !rect.contains(screen_pos[i]) {
                    return false;
                }
                let is_matched = !filter_active || matched.get(i).copied().unwrap_or(true);
                if focus_idx.is_some() {
                    is_neighbor[i] && is_matched
                } else {
                    is_matched
                }
            })
            .collect();
        label_order.sort_by(|&a, &b| degrees[b].cmp(&degrees[a]).then_with(|| a.cmp(&b)));
        label_order.truncate(MAX_AUTO_LABELS);
        for i in label_order {
            let node = &app.graph.resp.nodes[i];
            let text = truncate(&node.label, 28);
            if text.is_empty() {
                continue;
            }
            let sp = screen_pos[i];
            let r = node_radius(degrees[i]);
            p.text(
                Pos2::new(sp.x, sp.y + r + 3.0),
                Align2::CENTER_TOP,
                text,
                mono_id(7.8),
                tint(col_dim(), 220),
            );
        }
    }

    // Draw pill callout for hovered and selected node on top without duplicating.
    let callouts = if hovered_idx == selected_idx {
        [selected_idx, None]
    } else {
        [hovered_idx, selected_idx]
    };
    for idx in callouts.into_iter().flatten() {
        let node = &app.graph.resp.nodes[idx];
        let text = if node.label.trim().is_empty() {
            truncate(&node.id, 36)
        } else {
            truncate(&node.label, 48)
        };
        let sp = screen_pos[idx];
        let r = node_radius(degrees[idx]);
        let galley = p.layout_no_wrap(text, mono_id(8.6), col_text());
        let pad = Vec2::new(8.0, 4.0);
        let mut box_rect = Rect::from_center_size(
            Pos2::new(sp.x, sp.y - r - galley.size().y / 2.0 - 8.0),
            galley.size() + pad * 2.0,
        );
        // Clamp pill inside canvas bounds.
        if box_rect.top() < rect.top() + 4.0 {
            box_rect = box_rect.translate(Vec2::new(0.0, r * 2.0 + box_rect.height() + 14.0));
        }
        let dx = if box_rect.left() < rect.left() + 4.0 {
            rect.left() + 4.0 - box_rect.left()
        } else if box_rect.right() > rect.right() - 4.0 {
            rect.right() - 4.0 - box_rect.right()
        } else {
            0.0
        };
        box_rect = box_rect.translate(Vec2::new(dx, 0.0));
        let accent = graph_kind_color(&node.kind);
        p.rect_filled(box_rect, CornerRadius::same(4), tint(col_popup(), 238));
        p.rect_stroke(
            box_rect,
            CornerRadius::same(4),
            Stroke::new(1.0, tint(accent, 180)),
            StrokeKind::Inside,
        );
        p.galley(box_rect.min + pad, galley, col_text());
    }

    // Bottom-left edge legend pill.
    let legend_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.bottom() - 32.0),
        Vec2::new(346.0_f32.min((rect.width() - 120.0).max(160.0)), 22.0),
    );
    p.rect_filled(legend_rect, CornerRadius::same(4), tint(col_popup(), 205));
    p.rect_stroke(
        legend_rect,
        CornerRadius::same(4),
        Stroke::new(1.0, tint(col_rule(), 140)),
        StrokeKind::Inside,
    );
    let mut lx = legend_rect.left() + 10.0;
    let ly = legend_rect.center().y;
    for (label, rel, implicit) in LEGEND_EDGES {
        if lx + 56.0 > legend_rect.right() {
            break;
        }
        let col = relation_color(rel, implicit);
        p.line_segment(
            [Pos2::new(lx, ly), Pos2::new(lx + 11.0, ly)],
            Stroke::new(if implicit { 1.3 } else { 2.0 }, col),
        );
        let g = p.layout_no_wrap(label.to_uppercase(), mono_id(7.4), col_dim());
        let w = g.size().x;
        p.galley(Pos2::new(lx + 15.0, ly - g.size().y / 2.0), g, col_dim());
        lx += 15.0 + w + 12.0;
    }

    // Bottom-right zoom readout (shortened on narrow canvases to avoid legend overlap).
    let zoom_label = if rect.width() < 560.0 {
        format!("{:.0}%", app.graph_zoom * 100.0)
    } else {
        format!("{:.0}%  /  SCROLL ZOOM  ·  DRAG PAN", app.graph_zoom * 100.0)
    };
    p.text(
        Pos2::new(rect.right() - 12.0, rect.bottom() - 14.0),
        Align2::RIGHT_BOTTOM,
        zoom_label,
        mono_id(7.6),
        col_faint(),
    );
}

fn draw_inspector(app: &App, ui: &mut Ui, width: f32, height: f32) -> InspectorAction {
    let Some(sel_id) = app.graph_selected.as_deref() else {
        return InspectorAction::None;
    };
    let Some((sel_idx, node)) = app
        .graph
        .resp
        .nodes
        .iter()
        .enumerate()
        .find(|(_, n)| n.id == sel_id)
    else {
        return InspectorAction::None;
    };

    let mut id_to_idx: HashMap<&str, usize> = HashMap::with_capacity(app.graph.resp.nodes.len());
    for (i, n) in app.graph.resp.nodes.iter().enumerate() {
        id_to_idx.insert(n.id.as_str(), i);
    }

    struct Neighbor<'a> {
        edge: &'a GraphEdge,
        node: &'a GraphNode,
    }
    let mut neighbors: Vec<Neighbor<'_>> = Vec::new();
    for edge in &app.graph.resp.edges {
        let other_id = if edge.source == node.id {
            edge.target.as_str()
        } else if edge.target == node.id {
            edge.source.as_str()
        } else {
            continue;
        };
        if let Some(&idx) = id_to_idx.get(other_id) {
            neighbors.push(Neighbor {
                edge,
                node: &app.graph.resp.nodes[idx],
            });
        }
    }
    neighbors.sort_by(|a, b| {
        a.edge
            .implicit
            .cmp(&b.edge.implicit)
            .then_with(|| b.edge.confidence.total_cmp(&a.edge.confidence))
    });

    let has_memory = app.snap.memories.iter().any(|m| m.id == node.id);
    let mut action = InspectorAction::None;

    ui.allocate_ui_with_layout(
        Vec2::new(width, height),
        Layout::top_down(Align::Min),
        |ui| {
            ui.set_min_size(Vec2::new(width, height));
            ui.set_max_size(Vec2::new(width, height));
            let inner_w = (width - 26.0).max(160.0);
            card()
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.set_height((height - 26.0).max(200.0));
                    ui.horizontal(|ui| {
                        ui.set_width(inner_w);
                        ui.label(mono("NODE DETAIL", 8.6, col_accent()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ghost_button(ui, "X", false).clicked() {
                                action = InspectorAction::Close;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    hairline(ui);
                    ui.add_space(6.0);

                    ScrollArea::vertical()
                        .id_salt("graph_inspector_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(inner_w);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                chip(ui, &node.kind, graph_kind_color(&node.kind), true);
                                if node.superseded {
                                    chip(ui, "superseded", col_gold(), false);
                                }
                            });
                            ui.add_space(6.0);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(if node.label.trim().is_empty() {
                                        "(no text)"
                                    } else {
                                        node.label.as_str()
                                    })
                                    .font(mono_id(9.4))
                                    .color(col_text()),
                                )
                                .wrap(),
                            );
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                                if ghost_button(ui, "COPY ID", false).clicked() {
                                    action = InspectorAction::CopyId(node.id.clone());
                                }
                                if ghost_button(ui, "FOCUS", false).clicked() {
                                    action = InspectorAction::CenterNode(sel_idx);
                                }
                                if has_memory && ghost_button(ui, "OPEN", false).clicked() {
                                    action = InspectorAction::OpenMemory(node.id.clone());
                                }
                            });
                            ui.add_space(8.0);
                            hairline(ui);
                            ui.add_space(6.0);

                            kv_row(ui, "ID", &truncate(&node.id, 18));
                            if let Some(app_id) = node.app_id.as_deref() {
                                if !app_id.is_empty() {
                                    kv_row(ui, "App", app_id);
                                }
                            }
                            if let Some(user_id) = node.user_id.as_deref() {
                                if !user_id.is_empty() {
                                    kv_row(ui, "User", user_id);
                                }
                            }
                            if let Some(proj) = node.project_id.as_deref() {
                                if !proj.is_empty() {
                                    kv_row(ui, "Project", proj);
                                }
                            }
                            if let Some(sess) = node.session_id.as_deref() {
                                if !sess.is_empty() {
                                    kv_row(ui, "Session", &truncate(sess, 18));
                                }
                            }
                            kv_row(ui, "Created", &fmt_date_time(node.created_at.as_deref()));
                            kv_row(ui, "Updated", &fmt_relative(node.updated_at.as_deref()));
                            kv_row(ui, "Links", &neighbors.len().to_string());

                            if !node.files.is_empty() {
                                ui.add_space(6.0);
                                ui.label(mono("FILES", 7.8, col_accent_dim()));
                                ui.add_space(3.0);
                                for f in node.files.iter().take(6) {
                                    ui.add(egui::Label::new(mono(truncate(f, 36), 8.2, col_dim())).wrap());
                                }
                            }

                            ui.add_space(8.0);
                            hairline(ui);
                            ui.add_space(6.0);
                            ui.label(mono(
                                format!("CONNECTIONS  ({})", neighbors.len()),
                                7.8,
                                col_accent_dim(),
                            ));
                            ui.add_space(4.0);
                            if neighbors.is_empty() {
                                ui.label(mono("No linked nodes in this graph.", 8.4, col_dim()));
                            } else {
                                for nb in neighbors.iter().take(24) {
                                    let rel_col = relation_color(&nb.edge.relation, nb.edge.implicit);
                                    let conf = (nb.edge.confidence * 100.0).round().clamp(0.0, 100.0);
                                    let row_w = (inner_w - 18.0).max(120.0);
                                    let row_resp = Frame::new()
                                        .fill(col_ink())
                                        .stroke(Stroke::new(1.0, col_rule_soft()))
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(8, 6))
                                        .show(ui, |ui| {
                                            ui.set_width(row_w);
                                            ui.horizontal(|ui| {
                                                chip(ui, &nb.edge.relation, rel_col, false);
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(mono(
                                                            format!("{conf:.0}%"),
                                                            7.8,
                                                            col_faint(),
                                                        ));
                                                    },
                                                );
                                            });
                                            ui.add_space(2.0);
                                            let preview = if nb.node.label.trim().is_empty() {
                                                truncate(&nb.node.id, 32)
                                            } else {
                                                truncate(&nb.node.label, 84)
                                            };
                                            ui.add(egui::Label::new(mono(preview, 8.2, col_text())).wrap());
                                        })
                                        .response;
                                    let click = ui.interact(
                                        row_resp.rect,
                                        ui.scope_id().with(("graph_nb", &nb.edge.id)),
                                        Sense::click(),
                                    );
                                    if click.hovered() {
                                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                        ui.painter().rect_stroke(
                                            row_resp.rect,
                                            CornerRadius::same(4),
                                            Stroke::new(1.0, tint(rel_col, 190)),
                                            StrokeKind::Inside,
                                        );
                                    }
                                    if click.clicked() {
                                        action = InspectorAction::SelectNode(nb.node.id.clone());
                                    }
                                    ui.add_space(4.0);
                                }
                            }
                        });
                });
        },
    );

    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn sample_node() -> GraphNode {
        GraphNode {
            id: "mem-42".to_string(),
            label: "Fix timeout in Qdrant client".to_string(),
            kind: "error_resolution".to_string(),
            app_id: Some("chat-bot".to_string()),
            session_id: Some("sess-9".to_string()),
            project_id: Some("repo-alpha".to_string()),
            files: vec!["src/client.rs".to_string()],
            ..Default::default()
        }
    }

    #[test]
    fn node_matches_filters_by_kind_app_and_query() {
        let n = sample_node();
        assert!(node_matches(&n, "", "", ""));
        assert!(node_matches(&n, "qdrant", "", ""));
        assert!(node_matches(&n, "client.rs", "", ""));
        assert!(node_matches(&n, "sess-9", "error_resolution", "chat-bot"));
        assert!(!node_matches(&n, "qdrant", "decision", ""));
        assert!(!node_matches(&n, "qdrant", "", "other-app"));
        assert!(!node_matches(&n, "missing", "", ""));
    }

    #[test]
    fn primary_graph_kinds_use_distinct_palette_colors() {
        let kinds = [
            "error_resolution",
            "project_learning",
            "implementation",
            "decision",
            "verification",
            "session_summary",
        ];
        let colors: HashSet<[u8; 4]> = kinds
            .iter()
            .map(|k| graph_kind_color(k).to_array())
            .collect();
        assert_eq!(colors.len(), kinds.len());
    }

    #[test]
    fn relation_colors_cover_implicit_and_explicit_edges() {
        assert_eq!(relation_color("similar", true), col_cyan());
        assert_eq!(relation_color("session", true), col_gold());
        assert_eq!(relation_color("file", true), col_mint());
        assert_eq!(relation_color("project", true), col_coral());
        assert_eq!(relation_color("updates", false), col_accent());
        assert_eq!(relation_color("duplicate", false), col_red());
        assert_eq!(relation_color("custom", true), col_faint());
        assert_eq!(relation_color("custom", false), col_accent());
    }
}
