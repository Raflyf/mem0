//! Deterministic community-aware force-directed layout for the memory graph.
//!
//! Runs in the background fetch worker, never on the UI thread. Positions are
//! normalized back into roughly [-1, 1] so the screen transform only needs a
//! zoom factor and a pan offset.
use crate::model::{GraphEdge, GraphNode};
use std::collections::HashMap;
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
    let lobe_orbit = if lobe_count > 1 { 210.0_f32 } else { 0.0_f32 };

    // Seed positions on an organic multi-lobe galaxy spiral keyed by node id.
    let mut pos: Vec<(f32, f32)> = vec![(0.0, 0.0); n];
    let golden = 2.399_963_2_f32;
    for (i, node) in nodes.iter().enumerate() {
        let sector = app_rank[node_app[i]] as f32 / lobe_count as f32 * TAU;
        let lobe_cx = lobe_orbit * sector.cos();
        let lobe_cy = lobe_orbit * sector.sin();
        let local_angle = hash_unit(&node.id) * TAU + i as f32 * golden * 0.17;
        let jitter = hash_unit(&node.label).sqrt();
        let local_r = if degree[i] == 0 {
            115.0 + 170.0 * jitter + 10.0 * (i as f32).sqrt()
        } else {
            28.0 + 185.0 * jitter + 14.0 * (i as f32).sqrt()
        };
        pos[i] = (
            lobe_cx + local_r * local_angle.cos(),
            lobe_cy + local_r * local_angle.sin(),
        );
    }

    // Airy Fruchterman-Reingold forces with hub breathing room and soft lobe cohesion.
    let width = 1440.0_f32;
    let k = (width * width / n as f32).sqrt().max(58.0);
    let gravity = 0.0095_f32;
    let iterations = if n > 420 {
        130
    } else if n > 220 {
        165
    } else {
        210
    };
    let mut disp: Vec<(f32, f32)> = vec![(0.0, 0.0); n];
    let mut temp = k * 0.70;

    for iter in 0..iterations {
        for slot in disp.iter_mut() {
            *slot = (0.0, 0.0);
        }
        // Pairwise repulsion with subtle hub expansion so connected constellations open up.
        for i in 0..n {
            let deg_i = degree[i].min(8) as f32;
            for j in (i + 1)..n {
                let mut dx = pos[i].0 - pos[j].0;
                let mut dy = pos[i].1 - pos[j].1;
                let mut dist = (dx * dx + dy * dy).sqrt();
                if dist < 0.01 {
                    dx = 0.01 + hash_unit(&nodes[i].id) * 0.02;
                    dy = 0.01 + hash_unit(&nodes[j].id) * 0.02;
                    dist = (dx * dx + dy * dy).sqrt().max(0.01);
                }
                let hub_factor = 1.0 + 0.045 * (deg_i + degree[j].min(8) as f32);
                let force = (k * k * 1.48 * hub_factor) / dist;
                let fx = dx / dist * force;
                let fy = dy / dist * force;
                disp[i].0 += fx;
                disp[i].1 += fy;
                disp[j].0 -= fx;
                disp[j].1 -= fy;
            }
        }
        // Weighted spring attraction along synapses pulls strong topic clusters together
        // while keeping longer session/project chains open and readable.
        for &(a, b, weight) in &links {
            let dx = pos[a].0 - pos[b].0;
            let dy = pos[a].1 - pos[b].1;
            let dist = (dx * dx + dy * dy).sqrt().max(0.01);
            let force = (dist * dist) / (k * 1.52) * weight;
            let fx = dx / dist * force;
            let fy = dy / dist * force;
            disp[a].0 -= fx;
            disp[a].1 -= fy;
            disp[b].0 += fx;
            disp[b].1 += fy;
        }
        // Soft early-stage app-lobe cohesion so same-project memories cluster organically.
        let lobe_pull = if lobe_count > 1 && iter < (iterations * 2) / 3 {
            0.0042 * k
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

    // Post-layout degree-aware anti-overlap relaxation so hubs and neighbors stay crisp.
    let base_sep = k * 0.72;
    for _ in 0..24 {
        let mut moved = false;
        for i in 0..n {
            let pad_i = (degree[i].min(10) as f32) * 1.8;
            for j in (i + 1)..n {
                let min_sep = base_sep + pad_i + (degree[j].min(10) as f32) * 1.8;
                let mut dx = pos[i].0 - pos[j].0;
                let mut dy = pos[i].1 - pos[j].1;
                let mut dist = (dx * dx + dy * dy).sqrt();
                if dist < min_sep {
                    if dist < 0.001 {
                        dx = 0.01 + hash_unit(&nodes[i].id) * 0.02;
                        dy = 0.01 + hash_unit(&nodes[j].id) * 0.02;
                        dist = (dx * dx + dy * dy).sqrt().max(0.001);
                    }
                    let push = (min_sep - dist) * 0.45;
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

    // Recenter on the centroid and normalize the largest extent to 1.0.
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
    for &(x, y) in &pos {
        cx += x;
        cy += y;
    }
    cx /= n as f32;
    cy /= n as f32;
    let mut extent = 0.0_f32;
    for p in pos.iter_mut() {
        p.0 -= cx;
        p.1 -= cy;
        extent = extent.max(p.0.abs()).max(p.1.abs());
    }
    let scale = if extent > 0.001 { 1.0 / extent } else { 1.0 };
    for p in pos.iter_mut() {
        p.0 = clamp(p.0 * scale, -1.0, 1.0);
        p.1 = clamp(p.1 * scale, -1.0, 1.0);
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
}
