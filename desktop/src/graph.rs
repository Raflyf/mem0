//! Deterministic force-directed layout for the memory graph.
//!
//! Runs in the background fetch worker, never on the UI thread.  Positions are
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

    let mut links: Vec<(usize, usize)> = Vec::new();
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
        links.push((a, b));
        degree[a] += 1;
        degree[b] += 1;
    }

    // Seed positions on a golden-angle spiral keyed by node id hash so the
    // layout stays stable when list order changes.
    let mut pos: Vec<(f32, f32)> = vec![(0.0, 0.0); n];
    let golden = 2.399_963_2_f32;
    for (i, node) in nodes.iter().enumerate() {
        let angle = hash_unit(&node.id) * TAU + i as f32 * golden * 0.07;
        let radius = 120.0 + 320.0 * (hash_unit(&node.label).sqrt()) + 18.0 * (i as f32).sqrt();
        pos[i] = (radius * angle.cos(), radius * angle.sin());
    }

    let width = 900.0_f32;
    let k = (width * width / n as f32).sqrt().max(24.0);
    let gravity = 0.028_f32;
    let iterations = if n > 220 { 150 } else { 190 };
    let mut disp: Vec<(f32, f32)> = vec![(0.0, 0.0); n];
    let mut temp = k * 0.55;

    for iter in 0..iterations {
        for slot in disp.iter_mut() {
            *slot = (0.0, 0.0);
        }
        // Repulsion between every pair (O(n^2), fine for <= 1000 nodes).
        for i in 0..n {
            for j in (i + 1)..n {
                let mut dx = pos[i].0 - pos[j].0;
                let mut dy = pos[i].1 - pos[j].1;
                let mut dist = (dx * dx + dy * dy).sqrt();
                if dist < 0.01 {
                    dx = 0.01 + hash_unit(&nodes[i].id) * 0.02;
                    dy = 0.01 + hash_unit(&nodes[j].id) * 0.02;
                    dist = (dx * dx + dy * dy).sqrt().max(0.01);
                }
                let force = (k * k) / dist;
                let fx = dx / dist * force;
                let fy = dy / dist * force;
                disp[i].0 += fx;
                disp[i].1 += fy;
                disp[j].0 -= fx;
                disp[j].1 -= fy;
            }
        }
        // Attraction along edges.
        for &(a, b) in &links {
            let dx = pos[a].0 - pos[b].0;
            let dy = pos[a].1 - pos[b].1;
            let dist = (dx * dx + dy * dy).sqrt().max(0.01);
            let force = (dist * dist) / k * 0.85;
            let fx = dx / dist * force;
            let fy = dy / dist * force;
            disp[a].0 -= fx;
            disp[a].1 -= fy;
            disp[b].0 += fx;
            disp[b].1 += fy;
        }
        // Gravity keeps disconnected components from drifting to infinity.
        for i in 0..n {
            let g = if degree[i] == 0 { gravity * 1.6 } else { gravity };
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
        temp *= 0.985;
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
            ..Default::default()
        }
    }

    fn edge(a: &str, b: &str) -> GraphEdge {
        GraphEdge {
            id: format!("{a}-{b}"),
            source: a.to_string(),
            target: b.to_string(),
            relation: "similar".to_string(),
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
}
