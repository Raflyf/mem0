//! Deterministic community-aware force-directed layout for the memory graph.
//!
//! Runs in the background fetch worker, never on the UI thread. Positions are
//! normalized back into roughly [-1, 1] so the screen transform only needs a
//! zoom factor and a pan offset.
use crate::model::{GraphEdge, GraphNode};
use std::collections::{BTreeMap, HashMap};
use std::f32::consts::TAU;

fn hash_unit(id: &str) -> f32 {
    // FNV-1a: stable across runs and independent from node ordering.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in id.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    ((h >> 40) as f32) / ((1u32 << 24) as f32)
}

fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

fn edge_spring_weight(edge: &GraphEdge) -> f32 {
    if !edge.implicit {
        return 0.78;
    }
    match edge.relation.as_str() {
        "similar" => 0.56 + (edge.confidence as f32).clamp(0.0, 1.0) * 0.24,
        "file" => 0.62,
        "session" => 0.42,
        "project" => 0.30,
        _ => 0.45,
    }
}

pub fn layout(nodes: &[GraphNode], edges: &[GraphEdge]) -> Vec<(f32, f32)> {
    let n = nodes.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![(0.0, 0.0)];
    }

    let mut index: HashMap<&str, usize> = HashMap::with_capacity(n);
    for (i, node) in nodes.iter().enumerate() {
        index.insert(node.id.as_str(), i);
    }

    let mut links: Vec<(usize, usize, f32)> = Vec::new();
    let mut degree = vec![0usize; n];
    for edge in edges {
        let (Some(&a), Some(&b)) = (
            index.get(edge.source.as_str()),
            index.get(edge.target.as_str()),
        ) else {
            continue;
        };
        if a == b {
            continue;
        }
        links.push((a, b, edge_spring_weight(edge)));
        degree[a] += 1;
        degree[b] += 1;
    }

    // Group nodes by app_id into organic constellation lobes instead of
    // throwing degree-0 nodes into a detached outer ring.
    let mut app_names: Vec<String> = Vec::new();
    let mut app_lookup: HashMap<String, usize> = HashMap::new();
    let mut node_app: Vec<usize> = Vec::with_capacity(n);
    for node in nodes {
        let key = node
            .app_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("workspace")
            .to_ascii_lowercase();
        let idx = if let Some(&existing) = app_lookup.get(&key) {
            existing
        } else {
            let next = app_names.len();
            app_names.push(key.clone());
            app_lookup.insert(key, next);
            next
        };
        node_app.push(idx);
    }
    // Sort app indices deterministically so lobe placement does not jump.
    let mut sorted_apps = app_names.clone();
    sorted_apps.sort();
    let mut app_rank: Vec<usize> = vec![0; app_names.len()];
    for (i, name) in app_names.iter().enumerate() {
        app_rank[i] = sorted_apps.iter().position(|s| s == name).unwrap_or(i);
    }
    let lobe_count = sorted_apps.len().max(1);
    let lobe_orbit = if lobe_count > 1 { 320.0_f32 } else { 0.0_f32 };

    // Seed positions on an airy multi-lobe galaxy spiral keyed by node id.
    let mut pos: Vec<(f32, f32)> = vec![(0.0, 0.0); n];
    let golden = 2.399_963_2_f32;
    for (i, node) in nodes.iter().enumerate() {
        let sector = app_rank[node_app[i]] as f32 / lobe_count as f32 * TAU;
        let lobe_cx = lobe_orbit * sector.cos();
        let lobe_cy = lobe_orbit * sector.sin();
        let local_angle = hash_unit(&node.id) * TAU + i as f32 * golden * 0.17;
        let jitter = hash_unit(&node.label).sqrt();
        let local_r = if degree[i] == 0 {
            165.0 + 240.0 * jitter + 14.0 * (i as f32).sqrt()
        } else {
            48.0 + 260.0 * jitter + 18.0 * (i as f32).sqrt()
        };
        pos[i] = (
            lobe_cx + local_r * local_angle.cos(),
            lobe_cy + local_r * local_angle.sin(),
        );
    }

    // Generous Fruchterman-Reingold forces so clusters spread cleanly and links stay visible.
    let width = 2200.0_f32.max((n as f32).sqrt() * 118.0);
    let k = (width * width / n as f32).sqrt().max(88.0);
    let gravity = 0.0068_f32;
    let iterations = if n > 900 {
        88
    } else if n > 550 {
        110
    } else if n > 420 {
        130
    } else if n > 220 {
        165
    } else {
        210
    };
    let mut disp: Vec<(f32, f32)> = vec![(0.0, 0.0); n];
    let mut temp = k * 0.72;

    for iter in 0..iterations {
        for slot in disp.iter_mut() {
            *slot = (0.0, 0.0);
        }
        // Strong pairwise repulsion keeps every node clearly separated.
        // For large ALL-mode graphs (>550 nodes), use a deterministic spatial
        // grid (exact 3x3 near-field + cell-centroid far-field) to stay fast.
        if n > 550 {
            let cell = (k * 3.4).max(160.0);
            let inv_cell = 1.0 / cell;
            let mut grid: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
            let mut node_cell: Vec<(i32, i32)> = Vec::with_capacity(n);
            for (i, &(px, py)) in pos.iter().enumerate() {
                let gx = (px * inv_cell).clamp(-10_000.0, 10_000.0).floor() as i32;
                let gy = (py * inv_cell).clamp(-10_000.0, 10_000.0).floor() as i32;
                node_cell.push((gx, gy));
                grid.entry((gx, gy)).or_default().push(i);
            }
            let mut centroids: Vec<((i32, i32), f32, f32, f32)> = Vec::with_capacity(grid.len());
            for (&key, members) in &grid {
                let mut sx = 0.0_f32;
                let mut sy = 0.0_f32;
                let mut mass = 0.0_f32;
                for &idx in members {
                    let w = 1.0 + 0.075 * degree[idx].min(10) as f32;
                    sx += pos[idx].0 * w;
                    sy += pos[idx].1 * w;
                    mass += w;
                }
                if mass > 0.0 {
                    centroids.push((key, sx / mass, sy / mass, mass));
                }
            }
            for i in 0..n {
                let (gx, gy) = node_cell[i];
                let deg_i = degree[i].min(10) as f32;
                for nx in (gx - 1)..=(gx + 1) {
                    for ny in (gy - 1)..=(gy + 1) {
                        if let Some(members) = grid.get(&(nx, ny)) {
                            for &j in members {
                                if j <= i {
                                    continue;
                                }
                                let mut dx = pos[i].0 - pos[j].0;
                                let mut dy = pos[i].1 - pos[j].1;
                                let mut dist = (dx * dx + dy * dy).sqrt();
                                if dist < 0.01 {
                                    dx = 0.01 + hash_unit(&nodes[i].id) * 0.02;
                                    dy = 0.01 + hash_unit(&nodes[j].id) * 0.02;
                                    dist = (dx * dx + dy * dy).sqrt().max(0.01);
                                }
                                let hub_factor = 1.0 + 0.075 * (deg_i + degree[j].min(10) as f32);
                                let force = (k * k * 2.15 * hub_factor) / dist;
                                let fx = dx / dist * force;
                                let fy = dy / dist * force;
                                disp[i].0 += fx;
                                disp[i].1 += fy;
                                disp[j].0 -= fx;
                                disp[j].1 -= fy;
                            }
                        }
                    }
                }
                let self_w = 1.0 + 0.075 * deg_i;
                for &((ox, oy), cx, cy, mass) in &centroids {
                    if (ox - gx).abs() <= 1 && (oy - gy).abs() <= 1 {
                        continue;
                    }
                    let dx = pos[i].0 - cx;
                    let dy = pos[i].1 - cy;
                    let dist = (dx * dx + dy * dy).sqrt().max(cell * 0.5);
                    let force = (k * k * 2.15 * mass * self_w) / dist;
                    disp[i].0 += dx / dist * force;
                    disp[i].1 += dy / dist * force;
                }
            }
        } else {
            for i in 0..n {
                let deg_i = degree[i].min(10) as f32;
                for j in (i + 1)..n {
                    let mut dx = pos[i].0 - pos[j].0;
                    let mut dy = pos[i].1 - pos[j].1;
                    let mut dist = (dx * dx + dy * dy).sqrt();
                    if dist < 0.01 {
                        dx = 0.01 + hash_unit(&nodes[i].id) * 0.02;
                        dy = 0.01 + hash_unit(&nodes[j].id) * 0.02;
                        dist = (dx * dx + dy * dy).sqrt().max(0.01);
                    }
                    let hub_factor = 1.0 + 0.075 * (deg_i + degree[j].min(10) as f32);
                    let force = (k * k * 2.15 * hub_factor) / dist;
                    let fx = dx / dist * force;
                    let fy = dy / dist * force;
                    disp[i].0 += fx;
                    disp[i].1 += fy;
                    disp[j].0 -= fx;
                    disp[j].1 -= fy;
                }
            }
        }
        // Calmer spring attraction keeps clusters airy instead of collapsing into dense balls.
        for &(a, b, weight) in &links {
            let dx = pos[a].0 - pos[b].0;
            let dy = pos[a].1 - pos[b].1;
            let dist = (dx * dx + dy * dy).sqrt().max(0.01);
            let force = (dist * dist) / (k * 2.05) * (weight * 0.78);
            let fx = dx / dist * force;
            let fy = dy / dist * force;
            disp[a].0 -= fx;
            disp[a].1 -= fy;
            disp[b].0 += fx;
            disp[b].1 += fy;
        }
        // Soft early-stage app-lobe cohesion so same-project memories cluster organically.
        let lobe_pull = if lobe_count > 1 && iter < iterations / 2 {
            0.0028 * k
        } else {
            0.0
        };
        if lobe_pull > 0.0 {
            let mut lobe_sum = vec![(0.0_f32, 0.0_f32, 0usize); app_names.len()];
            for i in 0..n {
                let a = node_app[i];
                lobe_sum[a].0 += pos[i].0;
                lobe_sum[a].1 += pos[i].1;
                lobe_sum[a].2 += 1;
            }
            for i in 0..n {
                let (sx, sy, cnt) = lobe_sum[node_app[i]];
                if cnt > 1 {
                    let cx = sx / cnt as f32;
                    let cy = sy / cnt as f32;
                    disp[i].0 -= (pos[i].0 - cx) * lobe_pull;
                    disp[i].1 -= (pos[i].1 - cy) * lobe_pull;
                }
            }
        }
        // Uniform gentle center gravity keeps isolated nodes integrated rather than ringed.
        for i in 0..n {
            let g = if degree[i] == 0 {
                gravity * 1.05
            } else {
                gravity
            };
            disp[i].0 -= pos[i].0 * g * k;
            disp[i].1 -= pos[i].1 * g * k;
        }
        let cool = 1.0 - (iter as f32 / iterations as f32) * 0.9;
        for i in 0..n {
            let len = (disp[i].0 * disp[i].0 + disp[i].1 * disp[i].1)
                .sqrt()
                .max(0.001);
            let step = len.min(temp * cool);
            pos[i].0 += disp[i].0 / len * step;
            pos[i].1 += disp[i].1 / len * step;
        }
        temp *= 0.986;
    }

    // Stronger degree-aware anti-overlap relaxation so nodes never stack or touch.
    let base_sep = k * 1.08;
    let relax_passes = if n > 550 { 22 } else { 34 };
    if n > 550 {
        let max_sep = base_sep + 76.0;
        let inv_sep = 1.0 / max_sep;
        for _ in 0..relax_passes {
            let mut moved = false;
            let mut grid: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
            let mut node_cell: Vec<(i32, i32)> = Vec::with_capacity(n);
            for (i, &(px, py)) in pos.iter().enumerate() {
                let gx = (px * inv_sep).clamp(-10_000.0, 10_000.0).floor() as i32;
                let gy = (py * inv_sep).clamp(-10_000.0, 10_000.0).floor() as i32;
                node_cell.push((gx, gy));
                grid.entry((gx, gy)).or_default().push(i);
            }
            for i in 0..n {
                let (gx, gy) = node_cell[i];
                let pad_i = (degree[i].min(10) as f32) * 3.8;
                for nx in (gx - 1)..=(gx + 1) {
                    for ny in (gy - 1)..=(gy + 1) {
                        if let Some(members) = grid.get(&(nx, ny)) {
                            for &j in members {
                                if j <= i {
                                    continue;
                                }
                                let min_sep =
                                    base_sep + pad_i + (degree[j].min(10) as f32) * 3.8;
                                let mut dx = pos[i].0 - pos[j].0;
                                let mut dy = pos[i].1 - pos[j].1;
                                let mut dist = (dx * dx + dy * dy).sqrt();
                                if dist < min_sep {
                                    if dist < 0.001 {
                                        dx = 0.01 + hash_unit(&nodes[i].id) * 0.02;
                                        dy = 0.01 + hash_unit(&nodes[j].id) * 0.02;
                                        dist = (dx * dx + dy * dy).sqrt().max(0.001);
                                    }
                                    let push = (min_sep - dist) * 0.48;
                                    let nx_v = dx / dist * push;
                                    let ny_v = dy / dist * push;
                                    pos[i].0 += nx_v;
                                    pos[i].1 += ny_v;
                                    pos[j].0 -= nx_v;
                                    pos[j].1 -= ny_v;
                                    moved = true;
                                }
                            }
                        }
                    }
                }
            }
            if !moved {
                break;
            }
        }
    } else {
        for _ in 0..relax_passes {
            let mut moved = false;
            for i in 0..n {
                let pad_i = (degree[i].min(10) as f32) * 3.8;
                for j in (i + 1)..n {
                    let min_sep = base_sep + pad_i + (degree[j].min(10) as f32) * 3.8;
                    let mut dx = pos[i].0 - pos[j].0;
                    let mut dy = pos[i].1 - pos[j].1;
                    let mut dist = (dx * dx + dy * dy).sqrt();
                    if dist < min_sep {
                        if dist < 0.001 {
                            dx = 0.01 + hash_unit(&nodes[i].id) * 0.02;
                            dy = 0.01 + hash_unit(&nodes[j].id) * 0.02;
                            dist = (dx * dx + dy * dy).sqrt().max(0.001);
                        }
                        let push = (min_sep - dist) * 0.48;
                        let nx = dx / dist * push;
                        let ny = dy / dist * push;
                        pos[i].0 += nx;
                        pos[i].1 += ny;
                        pos[j].0 -= nx;
                        pos[j].1 -= ny;
                        moved = true;
                    }
                }
            }
            if !moved {
                break;
            }
        }
    }

    // Recenter on the centroid and normalize by the 96th-percentile extent (soft-clamping
    // extreme outliers into [-1, 1]) so a few distant nodes cannot crush the main graph.
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
    for &(x, y) in &pos {
        cx += x;
        cy += y;
    }
    cx /= n as f32;
    cy /= n as f32;
    let mut extents: Vec<f32> = Vec::with_capacity(n);
    for p in pos.iter_mut() {
        p.0 -= cx;
        p.1 -= cy;
        extents.push(p.0.abs().max(p.1.abs()));
    }
    extents.sort_by(|a, b| a.total_cmp(b));
    let p_idx = ((n as f32 * 0.96).floor() as usize).min(n - 1);
    let ref_extent = extents[p_idx].max(0.001);
    let scale = 0.94 / ref_extent;
    for p in pos.iter_mut() {
        let sx = p.0 * scale;
        let sy = p.1 * scale;
        // Softly compress only values beyond 0.94 so interior spacing stays completely linear.
        p.0 = if sx.abs() > 0.94 {
            sx.signum() * (0.94 + 0.06 * ((sx.abs() - 0.94) / 0.5).tanh())
        } else {
            sx
        };
        p.1 = if sy.abs() > 0.94 {
            sy.signum() * (0.94 + 0.06 * ((sy.abs() - 0.94) / 0.5).tanh())
        } else {
            sy
        };
        p.0 = clamp(p.0, -1.0, 1.0);
        p.1 = clamp(p.1, -1.0, 1.0);
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::GraphEdge;

    fn node(id: &str, label: &str) -> GraphNode {
        GraphNode {
            id: id.to_string(),
            label: label.to_string(),
            kind: "project_learning".to_string(),
            app_id: Some("rafly-workspace".to_string()),
            ..Default::default()
        }
    }

    fn edge(a: &str, b: &str) -> GraphEdge {
        GraphEdge {
            id: format!("{a}-{b}"),
            source: a.to_string(),
            target: b.to_string(),
            relation: "similar".to_string(),
            confidence: 0.85,
            implicit: true,
            ..Default::default()
        }
    }

    #[test]
    fn layout_is_deterministic_and_finite() {
        let nodes = vec![
            node("a", "alpha"),
            node("b", "beta"),
            node("c", "gamma"),
            node("d", "delta"),
        ];
        let edges = vec![edge("a", "b"), edge("b", "c")];
        let first = layout(&nodes, &edges);
        let second = layout(&nodes, &edges);
        assert_eq!(first.len(), 4);
        assert_eq!(first, second);
        for (x, y) in &first {
            assert!(x.is_finite() && y.is_finite());
            assert!(x.abs() <= 1.0 + 1e-4 && y.abs() <= 1.0 + 1e-4);
        }
        assert_eq!(layout(&[], &[]).len(), 0);
        assert_eq!(layout(&[node("solo", "solo")], &[]), vec![(0.0, 0.0)]);
    }

    #[test]
    fn layout_handles_unknown_edge_endpoints() {
        let nodes = vec![node("a", "alpha"), node("b", "beta")];
        let edges = vec![edge("a", "missing")];
        let pos = layout(&nodes, &edges);
        assert_eq!(pos.len(), 2);
        assert!(pos.iter().all(|(x, y)| x.is_finite() && y.is_finite()));
    }

    #[test]
    fn layout_keeps_orphans_integrated_without_detached_ring() {
        let mut nodes = Vec::new();
        let mut edges = Vec::new();
        for i in 0..16 {
            nodes.push(node(&format!("c{i}"), &format!("connected topic {i}")));
        }
        for i in 0..15 {
            edges.push(edge(&format!("c{i}"), &format!("c{}", i + 1)));
        }
        for i in 0..8 {
            nodes.push(node(&format!("o{i}"), &format!("standalone note {i}")));
        }
        let pos = layout(&nodes, &edges);
        let conn_avg_r: f32 = pos[..16]
            .iter()
            .map(|(x, y)| (x * x + y * y).sqrt())
            .sum::<f32>()
            / 16.0;
        let orphan_avg_r: f32 = pos[16..]
            .iter()
            .map(|(x, y)| (x * x + y * y).sqrt())
            .sum::<f32>()
            / 8.0;
        // Orphans should sit organically near the graph, not pushed to a huge ring.
        assert!(
            orphan_avg_r < conn_avg_r * 2.1 + 0.2,
            "orphans detached: orphan_avg_r={orphan_avg_r:.2}, conn_avg_r={conn_avg_r:.2}"
        );
    }

    #[test]
    fn layout_scales_cleanly_for_large_all_graph() {
        let count = 720;
        let nodes: Vec<GraphNode> = (0..count)
            .map(|i| node(&format!("n{i}"), &format!("memory item number {i}")))
            .collect();
        let mut edges = Vec::new();
        for i in 0..(count - 1) {
            edges.push(edge(&format!("n{i}"), &format!("n{}", i + 1)));
            if i + 7 < count && i % 3 == 0 {
                edges.push(edge(&format!("n{i}"), &format!("n{}", i + 7)));
            }
        }
        let first = layout(&nodes, &edges);
        let second = layout(&nodes, &edges);
        assert_eq!(first.len(), count);
        assert_eq!(first, second);
        assert!(first
            .iter()
            .all(|(x, y)| x.is_finite() && y.is_finite() && x.abs() <= 1.0 && y.abs() <= 1.0));
    }
}
