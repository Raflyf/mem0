//! Interactive Obsidian-style force-directed memory graph view.
//!
//! Layout runs off the UI thread in `crate::api::fetch_graph_with`; this module
//! handles filtering, live elastic node dragging, smooth 1-hop/2-hop focus
//! choreography, curved neural synapses with travelling signal pulses,
//! non-overlapping hub labels, clickable edge-type filters, hover preview cards,
//! and the selected-node inspector.
use super::{card, chip, filter_input, ghost_button, hairline, kv_row, masthead};
use crate::app::{App, GraphMode};
use crate::model::{fmt_date_time, fmt_relative, GraphEdge, GraphNode};
use crate::theme::*;
use crate::widgets::kind_color;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Layout, Margin, Painter, Pos2,
    Rect, Response, ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};
use std::collections::HashMap;
use std::time::Duration;

const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 6.0;
const MAX_WORLD_COORD: f32 = 1.8;
const MAX_AUTO_LABELS: usize = 42;
const LABEL_ZOOM_THRESHOLD: f32 = 2.15;
// 0 = ALL nodes (uncapped up to gateway safety ceiling).
const NODE_LIMIT_STEPS: [u32; 4] = [300, 500, 800, 0];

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

pub fn edge_bucket(edge: &GraphEdge) -> &'static str {
    if !edge.implicit {
        return "explicit";
    }
    match edge.relation.as_str() {
        "similar" => "similar",
        "session" => "session",
        "file" => "file",
        "project" => "project",
        _ => "similar",
    }
}

fn next_limit_step(current: u32) -> u32 {
    if let Some(pos) = NODE_LIMIT_STEPS.iter().position(|&step| step == current) {
        return NODE_LIMIT_STEPS[(pos + 1) % NODE_LIMIT_STEPS.len()];
    }
    for &step in &NODE_LIMIT_STEPS {
        if step > current {
            return step;
        }
    }
    0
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

fn node_radius_for(degree: u32, total_nodes: usize) -> f32 {
    let base = (2.1 + (degree as f32).sqrt() * 1.12).clamp(2.2, 6.0);
    let density = if total_nodes > 400 {
        (400.0 / total_nodes as f32).powf(0.45).clamp(0.46, 1.0)
    } else {
        1.0
    };
    (base * density).max(1.25)
}

/// Strictly isotropic (1:1) screen projection so the galaxy stays genuinely circular.
fn graph_scales(rect: Rect, zoom: f32) -> (f32, f32) {
    let base = (rect.width().min(rect.height()) * 0.455).max(40.0);
    (base * zoom, base * zoom)
}

fn quadratic_ctrl(a: Pos2, b: Pos2, bend_sign: f32) -> Pos2 {
    let diff = b - a;
    let len = diff.length().max(0.001);
    let mid = Pos2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
    let normal = Vec2::new(-diff.y / len, diff.x / len);
    let offset = (len * 0.11).clamp(3.0, 24.0) * bend_sign;
    mid + normal * offset
}

fn eval_quad(a: Pos2, ctrl: Pos2, b: Pos2, t: f32) -> Pos2 {
    let inv = 1.0 - t;
    Pos2::new(
        inv * inv * a.x + 2.0 * inv * t * ctrl.x + t * t * b.x,
        inv * inv * a.y + 2.0 * inv * t * ctrl.y + t * t * b.y,
    )
}

fn draw_curved_edge(
    p: &Painter,
    ends: [Pos2; 2],
    bend_sign: f32,
    stroke: Stroke,
    glow: Option<Stroke>,
    pulse: Option<(f32, Color32)>,
    coarse: bool,
) {
    let [a, b] = ends;
    let len = a.distance(b);
    if len < 14.0 {
        if let Some(g) = glow {
            p.line_segment([a, b], g);
        }
        p.line_segment([a, b], stroke);
        return;
    }
    let ctrl = quadratic_ctrl(a, b, bend_sign);
    let steps = if glow.is_some() {
        12usize
    } else if coarse {
        4usize
    } else {
        8usize
    };
    let mut pts: Vec<Pos2> = Vec::with_capacity(steps + 1);
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        pts.push(eval_quad(a, ctrl, b, t));
    }
    if let Some(g) = glow {
        p.add(Shape::line(pts.clone(), g));
    }
    p.add(Shape::line(pts, stroke));
    if let Some((u, col)) = pulse {
        let q = eval_quad(a, ctrl, b, u.clamp(0.0, 1.0));
        p.circle_filled(q, 4.2, tint(col, 68));
        p.circle_filled(q, 2.0, tint(col, 245));
        p.circle_filled(q, 1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 210));
    }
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
                "MEMORY GRAPH  /  SECOND-BRAIN CONSTELLATION",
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

            // Toolbar: mode switch + counts on left, interactive view controls on right.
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
                    let hop_label = if app.graph_hop_depth >= 2 {
                        "2-HOP"
                    } else {
                        "1-HOP"
                    };
                    if ghost_button(ui, hop_label, app.graph_hop_depth >= 2).clicked() {
                        app.graph_hop_depth = if app.graph_hop_depth >= 2 { 1 } else { 2 };
                    }
                    let lim_label = if app.graph_params.limit == 0 {
                        "ALL NODES".to_string()
                    } else {
                        format!("{} MAX", app.graph_params.limit)
                    };
                    let lim_active = app.graph_params.limit == 0 || app.graph_params.limit > 300;
                    if ghost_button(ui, &lim_label, lim_active).clicked() {
                        app.graph_params.limit = next_limit_step(app.graph_params.limit);
                        server_filter_changed = true;
                    }
                    if ghost_button(ui, "SUPERSEDED", app.graph_params.include_superseded).clicked()
                    {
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
            let filter_active = !query_lc.is_empty()
                || !app.graph_kind.is_empty()
                || !app.graph_app.is_empty()
                || !app.graph_hidden_rels.is_empty();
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
                    app.graph_hidden_rels.clear();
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
            let avail_h = (ui.available_height() - 4.0).max(224.0);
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
            let mut next_inspector_hover: Option<String> = None;
            let node_filter_active =
                !query_lc.is_empty() || !app.graph_kind.is_empty() || !app.graph_app.is_empty();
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
                            let size = Vec2::new(canvas_w - 2.0, (avail_h - 2.0).max(220.0));
                            let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
                            draw_graph(app, ui, rect, &resp, &matched, node_filter_active);
                        });

                    if show_inspector {
                        ui.add_space(gap);
                        let (act, hov) = draw_inspector(app, ui, inspector_w, avail_h);
                        inspector_action = act;
                        next_inspector_hover = hov;
                    }
                },
            );
            app.graph_inspector_hover = next_inspector_hover;

            match inspector_action {
                InspectorAction::None => {}
                InspectorAction::Close => {
                    app.graph_selected = None;
                    app.graph_inspector_hover = None;
                }
                InspectorAction::SelectNode(id) => {
                    app.graph_selected = Some(id);
                    app.graph_inspector_hover = None;
                }
                InspectorAction::CenterNode(idx) => {
                    if let Some(&(wx, wy)) = app.graph.pos.get(idx) {
                        let c_rect = Rect::from_min_size(
                            Pos2::ZERO,
                            Vec2::new(canvas_w - 2.0, (avail_h - 2.0).max(220.0)),
                        );
                        let (sx, sy) = graph_scales(c_rect, app.graph_zoom);
                        app.graph_pan = (-wx * sx, -wy * sy);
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

    // Subtle cosmic dot grid so panning and zoom have a spatial anchor.
    let step = 34.0;
    let dot_col = tint(col_rule(), 75);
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

    // Build widescreen screen-space positions so the graph breathes across the full canvas.
    let (scale_x, scale_y) = graph_scales(rect, app.graph_zoom);
    let center = rect.center() + Vec2::new(app.graph_pan.0, app.graph_pan.1);

    let mut edge_pairs: Vec<(usize, usize, usize)> = Vec::with_capacity(app.graph.resp.edges.len());
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut active_deg: Vec<u32> = vec![0; n];
    for (ei, edge) in app.graph.resp.edges.iter().enumerate() {
        if app.graph_hidden_rels.contains(edge_bucket(edge)) {
            continue;
        }
        let (Some(&a), Some(&b)) = (
            id_to_idx.get(edge.source.as_str()),
            id_to_idx.get(edge.target.as_str()),
        ) else {
            continue;
        };
        if a != b {
            edge_pairs.push((ei, a, b));
            adj[a].push(b);
            adj[b].push(a);
            active_deg[a] += 1;
            active_deg[b] += 1;
        }
    }

    let mut screen_pos: Vec<Pos2> = Vec::with_capacity(n);
    let mut degrees: Vec<u32> = Vec::with_capacity(n);
    for (i, node) in app.graph.resp.nodes.iter().enumerate() {
        let &(wx, wy) = app.graph.pos.get(i).unwrap_or(&(0.0, 0.0));
        screen_pos.push(center + Vec2::new(wx * scale_x, wy * scale_y));
        let deg = if app.graph_hidden_rels.is_empty() {
            node.degree.max(active_deg[i])
        } else {
            active_deg[i]
        };
        degrees.push(deg);
    }

    // Reserve exact-width bottom-left legend rect so nothing clips or collides with node clicks.
    let mut legend_needed_w = 16.0_f32;
    for (label, _, _) in LEGEND_EDGES {
        let g = p.layout_no_wrap(label.to_uppercase(), mono_id(7.4), col_dim());
        legend_needed_w += 14.0 + g.size().x + 12.0;
    }
    let legend_w = legend_needed_w.min((rect.width() - 110.0).max(168.0));
    let legend_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.bottom() - 34.0),
        Vec2::new(legend_w, 24.0),
    );

    // Hit-test hovered node (skipping legend area).
    let hit_test = |pt: Option<Pos2>| -> Option<usize> {
        let ptr = pt?;
        if !rect.contains(ptr) || legend_rect.contains(ptr) {
            return None;
        }
        let mut best: Option<usize> = None;
        let mut best_dist = f32::MAX;
        let mut best_matched = false;
        for (i, &sp) in screen_pos.iter().enumerate() {
            let hit_r = (node_radius_for(degrees[i], n) + 5.0).max(9.0);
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
        if scroll_y.abs() > 0.1 && scale_x > 0.001 && scale_y > 0.001 {
            let factor = (scroll_y * 0.0018).exp();
            let new_zoom = (app.graph_zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
            if (new_zoom - app.graph_zoom).abs() > 1e-4 {
                let anchor = pointer.unwrap_or(rect.center());
                let (new_sx, new_sy) = graph_scales(rect, new_zoom);
                let wx = (anchor.x - center.x) / scale_x;
                let wy = (anchor.y - center.y) / scale_y;
                let new_px = anchor.x - rect.center().x - wx * new_sx;
                let new_py = anchor.y - rect.center().y - wy * new_sy;
                if new_px.is_finite() && new_py.is_finite() {
                    app.graph_zoom = new_zoom;
                    app.graph_pan = (new_px, new_py);
                }
            }
        }
    }

    // Drag node (with gentle Obsidian elastic spring pull on direct neighbors) or pan canvas.
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin()).or(pointer);
        app.graph_drag_node = hit_test(origin).map(|i| app.graph.resp.nodes[i].id.clone());
    }
    if resp.dragged() {
        let delta = resp.drag_delta();
        if let Some(drag_id) = app.graph_drag_node.as_deref() {
            if let Some(&idx) = id_to_idx.get(drag_id) {
                if scale_x > 0.001 && scale_y > 0.001 {
                    let dwx = delta.x / scale_x;
                    let dwy = delta.y / scale_y;
                    if let Some(slot) = app.graph.pos.get_mut(idx) {
                        slot.0 = (slot.0 + dwx).clamp(-MAX_WORLD_COORD, MAX_WORLD_COORD);
                        slot.1 = (slot.1 + dwy).clamp(-MAX_WORLD_COORD, MAX_WORLD_COORD);
                    }
                    // Elastic tug on connected neighbors so dragging feels live & organic.
                    let pull = 0.16_f32;
                    for &nb in &adj[idx] {
                        if let Some(slot) = app.graph.pos.get_mut(nb) {
                            slot.0 = (slot.0 + dwx * pull).clamp(-MAX_WORLD_COORD, MAX_WORLD_COORD);
                            slot.1 = (slot.1 + dwy * pull).clamp(-MAX_WORLD_COORD, MAX_WORLD_COORD);
                        }
                    }
                    // Refresh screen_pos immediately for the dragged cluster so there is zero frame lag.
                    for (i, pos_out) in screen_pos.iter_mut().enumerate() {
                        let &(wx, wy) = app.graph.pos.get(i).unwrap_or(&(0.0, 0.0));
                        *pos_out = center + Vec2::new(wx * scale_x, wy * scale_y);
                    }
                    ui.ctx().request_repaint();
                }
            }
        } else if !pointer.is_some_and(|pt| legend_rect.contains(pt)) {
            app.graph_pan.0 += delta.x;
            app.graph_pan.1 += delta.y;
        }
    }
    if resp.drag_stopped() {
        app.graph_drag_node = None;
    }
    if resp.clicked() && !pointer.is_some_and(|pt| legend_rect.contains(pt)) {
        app.graph_selected = hovered_idx.map(|i| app.graph.resp.nodes[i].id.clone());
    }
    app.graph_hovered = hovered_idx.map(|i| app.graph.resp.nodes[i].id.clone());

    if resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    } else if hovered_idx.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    } else if resp.hovered() && !pointer.is_some_and(|pt| legend_rect.contains(pt)) {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }

    // Smooth Obsidian focus set: hovered node dynamically previews its neighborhood
    // (or selected node holds focus when pointer is not hovering another node).
    let selected_idx = app
        .graph_selected
        .as_deref()
        .and_then(|id| id_to_idx.get(id).copied());
    let inspector_hover_idx = app
        .graph_inspector_hover
        .as_deref()
        .and_then(|id| id_to_idx.get(id).copied());
    let focus_idx = hovered_idx.or(selected_idx);
    let focus_t = anim_bool(
        ui.ctx(),
        ui.scope_id().with("graph_focus_t"),
        focus_idx.is_some(),
        0.16,
    );
    let mut hop_dist = vec![255u8; n];
    if let Some(fi) = focus_idx {
        hop_dist[fi] = 0;
        for &nb in &adj[fi] {
            if hop_dist[nb] > 1 {
                hop_dist[nb] = 1;
            }
        }
        if app.graph_hop_depth >= 2 {
            for &nb in &adj[fi] {
                for &nb2 in &adj[nb] {
                    if hop_dist[nb2] > 2 {
                        hop_dist[nb2] = 2;
                    }
                }
            }
        }
    }

    let now_s = ui.ctx().input(|i| i.time) as f32;
    let pulse_active = focus_idx.is_some() && app.cfg.ambient_motion && app.is_visible();
    if pulse_active {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }

    // Curved neural synapses.
    let cull_rect = rect.expand(56.0);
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
        let bend_sign = if ((a ^ b) & 1) == 0 { 1.0 } else { -1.0 };

        let is_inspector_pair = match (selected_idx, inspector_hover_idx) {
            (Some(s), Some(h)) => (a == s && b == h) || (a == h && b == s),
            _ => false,
        };
        let is_direct = focus_idx.is_some_and(|fi| a == fi || b == fi);
        let is_second_hop = app.graph_hop_depth >= 2
            && !is_direct
            && focus_idx.is_some()
            && ((hop_dist[a] == 1 && hop_dist[b] <= 2) || (hop_dist[b] == 1 && hop_dist[a] <= 2));

        let base_alpha: f32 = if filter_active {
            if both_match {
                if edge.implicit { 95.0 } else { 175.0 }
            } else {
                12.0
            }
        } else if edge.implicit {
            if n > 900 { 26.0 } else { 50.0 }
        } else {
            if n > 900 { 118.0 } else { 155.0 }
        };
        let (target_alpha, width) = if is_inspector_pair {
            (250.0_f32, 2.4_f32)
        } else if is_direct {
            (
                if edge.implicit { 220.0 } else { 248.0 },
                if edge.implicit { 1.45 } else { 2.0 },
            )
        } else if is_second_hop {
            (if edge.implicit { 76.0 } else { 115.0 }, 0.95)
        } else if focus_idx.is_some() {
            (11.0, 0.65)
        } else {
            (base_alpha, if edge.implicit { 0.8 } else { 1.4 })
        };

        let alpha = (base_alpha + (target_alpha - base_alpha) * focus_t).clamp(10.0, 255.0) as u8;
        let glow = if is_inspector_pair {
            Some(Stroke::new(width + 4.5, tint(col, 95)))
        } else if is_direct {
            Some(Stroke::new(width + 3.0, tint(col, (52.0 * focus_t) as u8)))
        } else {
            None
        };
        let pulse = if pulse_active && (is_direct || is_inspector_pair) {
            let phase = ((ei as f32 * 0.273) + now_s * 0.52).fract();
            let u = if focus_idx == Some(b) {
                1.0 - phase
            } else {
                phase
            };
            Some((u, col))
        } else {
            None
        };

        let stroke = Stroke::new(width, tint(col, alpha));
        if focus_idx.is_some() && !is_direct && !is_second_hop && !is_inspector_pair {
            p.line_segment([pa, pb], stroke);
        } else {
            draw_curved_edge(
                &p,
                [pa, pb],
                bend_sign,
                stroke,
                glow,
                pulse,
                edge_pairs.len() > 1200,
            );
        }
    }

    // Nodes (with luminous Obsidian hub halos & specular centers).
    let rim_col = col_ink();
    for (i, node) in app.graph.resp.nodes.iter().enumerate() {
        let sp = screen_pos[i];
        if !cull_rect.contains(sp) {
            continue;
        }
        let mut r = node_radius_for(degrees[i], n);
        let is_selected = selected_idx == Some(i);
        let is_hovered = hovered_idx == Some(i);
        let is_insp_hov = inspector_hover_idx == Some(i);
        if is_selected || is_insp_hov {
            r += 2.0;
        } else if is_hovered {
            r += 1.5;
        }
        let dense_starfield = n > 850 && app.graph_zoom < 1.35;
        let is_matched = !filter_active || matched.get(i).copied().unwrap_or(true);
        let base_alpha: f32 = if is_matched {
            if dense_starfield && degrees[i] < 4 {
                202.0
            } else {
                236.0
            }
        } else {
            34.0
        };
        let focused_alpha: f32 = if is_selected || is_hovered || is_insp_hov {
            255.0
        } else if hop_dist[i] == 1 && is_matched {
            245.0
        } else if hop_dist[i] == 2 && is_matched {
            155.0
        } else {
            34.0
        };
        let alpha = if focus_idx.is_some() {
            (base_alpha + (focused_alpha - base_alpha) * focus_t).clamp(24.0, 255.0) as u8
        } else {
            base_alpha as u8
        };

        let col = graph_kind_color(&node.kind);
        if is_selected || is_hovered || is_insp_hov {
            let breathe = if app.cfg.ambient_motion && app.is_visible() {
                (now_s * 3.0).sin() * 1.4
            } else {
                0.0
            };
            p.circle_filled(sp, r + 9.5 + breathe, tint(col, 24));
            p.circle_filled(sp, r + 5.5 + breathe * 0.5, tint(col, 56));
            p.circle_stroke(
                sp,
                r + 3.2,
                Stroke::new(
                    if is_selected || is_insp_hov { 1.6 } else { 1.2 },
                    tint(col_text(), if is_selected { 245 } else { 220 }),
                ),
            );
        } else if alpha > 140 && degrees[i] >= 4 {
            p.circle_filled(sp, r + 6.5, tint(col, 16));
            p.circle_filled(sp, r + 3.0, tint(col, 32));
        }

        if node.superseded {
            p.circle_filled(sp, r, tint(col_surface(), alpha));
            p.circle_stroke(sp, r, Stroke::new(1.4, tint(col, alpha)));
        } else {
            p.circle_filled(sp, r, tint(col, alpha));
            let draw_rim = is_selected || is_hovered || is_insp_hov || !dense_starfield;
            if alpha > 90 && draw_rim {
                p.circle_stroke(sp, r, Stroke::new(1.0, tint(rim_col, alpha)));
            }
            if alpha > 90 && (degrees[i] >= 3 && !dense_starfield || is_hovered || is_selected) {
                p.circle_filled(
                    Pos2::new(sp.x - r * 0.22, sp.y - r * 0.22),
                    (r * 0.30).max(1.0),
                    Color32::from_rgba_unmultiplied(255, 255, 255, alpha / 3),
                );
            }
        }
    }

    // Clean, clutter-free progressive labels:
    // - Unfocused default zoom stays serene (no overlapping text wall)
    // - Hover/selection shows up to 8 well-spaced 1-hop neighbor labels
    // - Toggle LABELS or zoom >= 2.15x reveals up to MAX_AUTO_LABELS with wide collision padding.
    let show_all_labels = app.graph_show_labels || app.graph_zoom >= LABEL_ZOOM_THRESHOLD;
    let label_cap = if focus_idx.is_some() {
        8
    } else if show_all_labels {
        MAX_AUTO_LABELS
    } else {
        0
    };
    if label_cap > 0 {
        let mut label_order: Vec<usize> = (0..n)
            .filter(|&i| {
                if selected_idx == Some(i) || hovered_idx == Some(i) {
                    return false;
                }
                if !rect.shrink(14.0).contains(screen_pos[i]) {
                    return false;
                }
                let is_matched = !filter_active || matched.get(i).copied().unwrap_or(true);
                if !is_matched {
                    return false;
                }
                if focus_idx.is_some() {
                    hop_dist[i] == 1
                } else {
                    true
                }
            })
            .collect();
        label_order.sort_by(|&a, &b| degrees[b].cmp(&degrees[a]).then_with(|| a.cmp(&b)));

        let mut placed_labels: Vec<Rect> = Vec::with_capacity(label_cap);
        let pad_collide = if focus_idx.is_some() { 10.0 } else { 14.0 };
        for i in label_order {
            if placed_labels.len() >= label_cap {
                break;
            }
            let node = &app.graph.resp.nodes[i];
            let text = truncate(&node.label, 24);
            if text.is_empty() {
                continue;
            }
            let sp = screen_pos[i];
            let r = node_radius_for(degrees[i], n);
            let font = mono_id(if focus_idx.is_some() { 8.0 } else { 7.6 });
            let txt_col = if focus_idx.is_some() {
                tint(col_text(), 225)
            } else {
                tint(col_dim(), 185)
            };
            let galley = p.layout_no_wrap(text, font, txt_col);
            let pos = Pos2::new(sp.x - galley.size().x * 0.5, sp.y + r + 4.0);
            let tight = Rect::from_min_size(pos, galley.size()).expand(2.5);
            let guard = tight.expand(pad_collide);
            if tight.bottom() > legend_rect.top() - 4.0
                || placed_labels.iter().any(|prev| prev.intersects(guard))
            {
                continue;
            }
            if focus_idx.is_some() {
                p.rect_filled(tight, CornerRadius::same(3), tint(col_surface(), 205));
            }
            p.galley(pos, galley, txt_col);
            placed_labels.push(tight);
        }
    }

    // Minimal 1-line anchor tag right under the hovered/selected node (never blocks neighbors).
    if let Some(sel) = selected_idx {
        if hovered_idx != Some(sel) {
            draw_node_pill(
                &p,
                rect,
                screen_pos[sel],
                node_radius_for(degrees[sel], n),
                &app.graph.resp.nodes[sel],
            );
        }
    }
    if let Some(hov) = hovered_idx {
        draw_node_pill(
            &p,
            rect,
            screen_pos[hov],
            node_radius_for(degrees[hov], n),
            &app.graph.resp.nodes[hov],
        );
        // Full detail preview lives in a fixed, non-blocking corner HUD (auto-flips away from cursor).
        draw_hover_hud(
            &p,
            rect,
            pointer,
            degrees[hov],
            &app.graph.resp.nodes[hov],
            &app.graph.resp.edges,
            &app.graph_hidden_rels,
        );
    }

    // Interactive bottom-left edge legend filter pill (click any edge type to toggle).
    p.rect_filled(legend_rect, CornerRadius::same(5), tint(col_popup(), 218));
    p.rect_stroke(
        legend_rect,
        CornerRadius::same(5),
        Stroke::new(1.0, tint(col_rule(), 145)),
        StrokeKind::Inside,
    );
    let mut lx = legend_rect.left() + 8.0;
    let ly = legend_rect.center().y;
    for (label, rel, implicit) in LEGEND_EDGES {
        let g = p.layout_no_wrap(label.to_uppercase(), mono_id(7.4), col_dim());
        let item_w = 14.0 + g.size().x + 8.0;
        if lx + item_w > legend_rect.right() - 4.0 {
            break;
        }
        let item_rect = Rect::from_min_size(
            Pos2::new(lx - 3.0, legend_rect.top() + 2.0),
            Vec2::new(item_w, legend_rect.height() - 4.0),
        );
        let lresp = ui.interact(
            item_rect,
            ui.scope_id().with(("legend_toggle", label)),
            Sense::click(),
        );
        if lresp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            p.rect_filled(item_rect, CornerRadius::same(3), tint(col_card_hi(), 180));
        }
        if lresp.clicked() && !app.graph_hidden_rels.remove(label) {
            app.graph_hidden_rels.insert(label.to_string());
        }
        let hidden = app.graph_hidden_rels.contains(label);
        let col = relation_color(rel, implicit);
        let line_col = if hidden { tint(col_faint(), 90) } else { col };
        let txt_col = if hidden { tint(col_faint(), 110) } else { col_dim() };
        p.line_segment(
            [Pos2::new(lx, ly), Pos2::new(lx + 10.0, ly)],
            Stroke::new(if implicit { 1.4 } else { 2.1 }, line_col),
        );
        p.galley(Pos2::new(lx + 13.0, ly - g.size().y / 2.0), g, txt_col);
        lx += item_w + 4.0;
    }

    // Bottom-right zoom readout (shortened on narrow canvases to avoid legend overlap).
    let zoom_label = if rect.width() < 600.0 {
        format!("{:.0}%", app.graph_zoom * 100.0)
    } else {
        format!(
            "{:.0}%  /  SCROLL ZOOM  ·  DRAG NODE/PAN  ·  CLICK LEGEND",
            app.graph_zoom * 100.0
        )
    };
    p.text(
        Pos2::new(rect.right() - 12.0, rect.bottom() - 15.0),
        Align2::RIGHT_BOTTOM,
        zoom_label,
        mono_id(7.5),
        col_faint(),
    );
}

fn draw_node_pill(p: &Painter, bounds: Rect, sp: Pos2, r: f32, node: &GraphNode) {
    let text = if node.label.trim().is_empty() {
        truncate(&node.id, 24)
    } else {
        truncate(&node.label, 30)
    };
    let galley = p.layout_no_wrap(text, mono_id(8.0), col_text());
    let pad = Vec2::new(6.0, 2.5);
    let mut box_rect = Rect::from_center_size(
        Pos2::new(sp.x, sp.y + r + galley.size().y * 0.5 + 8.0),
        galley.size() + pad * 2.0,
    );
    if box_rect.bottom() > bounds.bottom() - 40.0 {
        box_rect = box_rect.translate(Vec2::new(0.0, -(r * 2.0 + box_rect.height() + 14.0)));
    }
    let dx = if box_rect.left() < bounds.left() + 6.0 {
        bounds.left() + 6.0 - box_rect.left()
    } else if box_rect.right() > bounds.right() - 6.0 {
        bounds.right() - 6.0 - box_rect.right()
    } else {
        0.0
    };
    box_rect = box_rect.translate(Vec2::new(dx, 0.0));
    let accent = graph_kind_color(&node.kind);
    p.rect_filled(box_rect, CornerRadius::same(4), tint(col_popup(), 224));
    p.rect_stroke(
        box_rect,
        CornerRadius::same(4),
        Stroke::new(1.0, tint(accent, 165)),
        StrokeKind::Inside,
    );
    p.galley(box_rect.min + pad, galley, col_text());
}

/// Non-blocking corner HUD for hover details: docked at top-right (auto-flips to top-left
/// when the pointer is in the top-right quadrant) so neighboring nodes stay unobstructed.
fn draw_hover_hud(
    p: &Painter,
    bounds: Rect,
    pointer: Option<Pos2>,
    deg: u32,
    node: &GraphNode,
    edges: &[GraphEdge],
    hidden_rels: &std::collections::HashSet<String>,
) {
    let accent = graph_kind_color(&node.kind);
    let card_w = 324.0_f32.min((bounds.width() - 24.0).max(200.0));
    let pad = Vec2::new(11.0, 9.0);
    let inner_w = (card_w - pad.x * 2.0 - 6.0).max(140.0);

    // Separate left header (kind + app) and right link count badge so neither truncates awkwardly.
    let link_str = format!("{deg} {}", if deg == 1 { "LINK" } else { "LINKS" });
    let link_galley = p.layout_no_wrap(link_str, mono_id(7.4), col_dim());
    let head_left_room = (inner_w - link_galley.size().x - 22.0).max(60.0);
    let app_part = node
        .app_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(|a| format!("  ·  {a}"))
        .unwrap_or_default();
    let head_left = truncate(
        &format!("{}{}", node.kind.to_uppercase(), app_part),
        fit_chars(head_left_room, 7.6),
    );
    let head_galley = p.layout_no_wrap(head_left, mono_id(7.6), accent);

    // Wrapped full memory preview.
    let body_text = if node.label.trim().is_empty() {
        truncate(&node.id, 48)
    } else {
        truncate(&node.label, 180)
    };
    let body_galley = p.layout(body_text, mono_id(8.5), col_text(), inner_w);

    // Relation breakdown footer + subtle hint.
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for e in edges {
        if hidden_rels.contains(edge_bucket(e)) {
            continue;
        }
        if e.source == node.id || e.target == node.id {
            *counts.entry(edge_bucket(e)).or_insert(0) += 1;
        }
    }
    let mut parts: Vec<String> = Vec::new();
    for (bucket, _, _) in LEGEND_EDGES {
        if let Some(&c) = counts.get(bucket) {
            parts.push(format!("{c} {}", bucket.to_uppercase()));
        }
    }
    let footer_str = if parts.is_empty() {
        "STANDALONE  ·  CLICK TO INSPECT".to_string()
    } else {
        format!("{}  ·  CLICK TO INSPECT", parts.join("  ·  "))
    };
    let footer_galley = p.layout(footer_str, mono_id(7.2), col_faint(), inner_w);

    let head_h = head_galley.size().y.max(link_galley.size().y);
    let body_h = body_galley.size().y;
    let footer_h = footer_galley.size().y;
    let card_h = pad.y * 2.0 + head_h + 5.0 + body_h + 6.0 + footer_h;

    let dock_left = pointer.is_some_and(|ptr| ptr.x > bounds.center().x && ptr.y < bounds.center().y);
    let card_x = if dock_left {
        bounds.left() + 12.0
    } else {
        bounds.right() - card_w - 12.0
    };
    let card_rect = Rect::from_min_size(Pos2::new(card_x, bounds.top() + 12.0), Vec2::new(card_w, card_h));

    p.rect_filled(
        card_rect.translate(Vec2::new(0.0, 3.0)),
        CornerRadius::same(7),
        Color32::from_black_alpha(70),
    );
    p.rect_filled(card_rect, CornerRadius::same(6), tint(col_popup(), 238));
    p.rect_stroke(
        card_rect,
        CornerRadius::same(6),
        Stroke::new(1.0, tint(accent, 185)),
        StrokeKind::Inside,
    );
    p.rect_filled(
        Rect::from_min_size(card_rect.left_top(), Vec2::new(2.5, card_rect.height())),
        CornerRadius::same(2),
        accent,
    );

    let x0 = card_rect.left() + pad.x + 5.0;
    let mut y0 = card_rect.top() + pad.y;
    p.circle_filled(Pos2::new(x0 + 3.0, y0 + head_h * 0.5), 3.0, accent);
    p.galley(Pos2::new(x0 + 10.0, y0), head_galley, accent);
    p.galley(
        Pos2::new(card_rect.right() - pad.x - link_galley.size().x, y0),
        link_galley,
        col_dim(),
    );
    y0 += head_h + 5.0;
    p.galley(Pos2::new(x0, y0), body_galley, col_text());
    y0 += body_h + 6.0;
    p.galley(Pos2::new(x0, y0), footer_galley, col_faint());
}

fn draw_inspector(app: &App, ui: &mut Ui, width: f32, height: f32) -> (InspectorAction, Option<String>) {
    let Some(sel_id) = app.graph_selected.as_deref() else {
        return (InspectorAction::None, None);
    };
    let Some((sel_idx, node)) = app
        .graph
        .resp
        .nodes
        .iter()
        .enumerate()
        .find(|(_, n)| n.id == sel_id)
    else {
        return (InspectorAction::None, None);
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
    let mut hovered_neighbor: Option<String> = None;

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
                                    ui.add(
                                        egui::Label::new(mono(truncate(f, 36), 8.2, col_dim()))
                                            .wrap(),
                                    );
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
                                    let rel_col =
                                        relation_color(&nb.edge.relation, nb.edge.implicit);
                                    let conf =
                                        (nb.edge.confidence * 100.0).round().clamp(0.0, 100.0);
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
                                            ui.add(
                                                egui::Label::new(mono(preview, 8.2, col_text()))
                                                    .wrap(),
                                            );
                                        })
                                        .response;
                                    let click = ui.interact(
                                        row_resp.rect,
                                        ui.scope_id().with(("graph_nb", &nb.edge.id)),
                                        Sense::click(),
                                    );
                                    if click.hovered() {
                                        hovered_neighbor = Some(nb.node.id.clone());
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

    (action, hovered_neighbor)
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

    #[test]
    fn edge_bucket_and_limit_steps_behave_deterministically() {
        let imp_sim = GraphEdge {
            relation: "similar".into(),
            implicit: true,
            ..Default::default()
        };
        let imp_file = GraphEdge {
            relation: "file".into(),
            implicit: true,
            ..Default::default()
        };
        let exp = GraphEdge {
            relation: "updates".into(),
            implicit: false,
            ..Default::default()
        };
        assert_eq!(edge_bucket(&imp_sim), "similar");
        assert_eq!(edge_bucket(&imp_file), "file");
        assert_eq!(edge_bucket(&exp), "explicit");
        assert_eq!(next_limit_step(300), 500);
        assert_eq!(next_limit_step(500), 800);
        assert_eq!(next_limit_step(800), 0);
        assert_eq!(next_limit_step(0), 300);

        let a = Pos2::new(0.0, 0.0);
        let b = Pos2::new(100.0, 0.0);
        let ctrl = quadratic_ctrl(a, b, 1.0);
        assert!((ctrl.x - 50.0).abs() < 1e-3);
        assert!(ctrl.y > 0.0);
        let mid = eval_quad(a, ctrl, b, 0.5);
        assert!((mid.x - 50.0).abs() < 1e-3);
        assert!(mid.y > 0.0);
    }
}
