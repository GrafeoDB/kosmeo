//! `node`, `node_edge` and `label`: the clearance terms, each the penalty `phi_d(x) = max(0, 1 - x / d)^2` on a gap.
//! The penalty is zero beyond `d`, so each term asks the scene's grids only for what lies within reach (exact).

use kosmeo_core::geometry::{Point, phi, point_segment, segment_segment};
use kosmeo_core::grid::{grow, segment_rect};
use kosmeo_core::math;

use crate::scene::Scene;

/// Node `v`'s box against every other: the gap between the boxes, across and down.
pub fn node(scene: &Scene, v: usize) -> f64 {
    let boxes = &scene.prepared.boxes;
    let delta = scene.prepared.tuning.delta_node * scene.edge_length;
    let [left_v, right_v, top_v, bottom_v] = boxes.extent(v, scene.p[v]);
    let mut sum = 0.0;
    let query = grow([left_v, right_v, top_v, bottom_v], delta);
    scene.node_grid.visit(
        &query,
        |u| scene.node_rect(u as usize),
        |u| {
            let u = u as usize;
            if u == v {
                return;
            }
            let [left_u, right_u, top_u, bottom_u] = boxes.extent(u, scene.p[u]);
            let across = (left_u - right_v).max(left_v - right_u).max(0.0);
            let reach = (bottom_v - top_v + bottom_u - top_u) / 2.0;
            let down = ((scene.p[u][1] - scene.p[v][1]).abs() - reach).max(0.0);
            sum += phi(math::hypot(across, down), delta);
        },
    );
    sum
}

/// Node `v` against edges it doesn't touch, and every node against `v`'s edges, gaps measured from the node's rim.
pub fn node_edge(scene: &Scene, v: usize) -> f64 {
    let prepared = &scene.prepared;
    let delta = scene.prepared.tuning.delta_node_edge * scene.edge_length;
    let rim = |u: usize, a: Point, b: Point| {
        phi(
            (point_segment(scene.p[u], a, b) - prepared.boxes.radius[u]).max(0.0),
            delta,
        )
    };
    let mut sum = 0.0;
    let at = scene.p[v];
    let query = grow(
        [at[0], at[0], at[1], at[1]],
        prepared.boxes.radius[v] + delta,
    );
    scene.edge_grid.near_rect(
        &query,
        |e| scene.edge_rect(e as usize),
        |e| {
            let [a, b] = prepared.edges[e as usize].map(|x| x as usize);
            if a != v && b != v {
                sum += rim(v, scene.p[a], scene.p[b]);
            }
        },
    );
    for &e in &prepared.incident[v] {
        let [a, b] = prepared.edges[e as usize].map(|x| x as usize);
        let query = grow(segment_rect(scene.p[a], scene.p[b]), scene.reach[0] + delta);
        scene.node_grid.visit(
            &query,
            |u| scene.node_rect(u as usize),
            |u| {
                let u = u as usize;
                if u != a && u != b {
                    sum += rim(u, scene.p[a], scene.p[b]);
                }
            },
        );
    }
    sum
}

/// Node `u`'s caption as a segment along its middle, and half its height, or `None` without a caption.
fn caption(scene: &Scene, u: usize) -> Option<(Point, Point, f64)> {
    let [width, height] = scene.prepared.boxes.caption[u];
    (width > 0.0).then(|| {
        let start = [
            scene.p[u][0] + scene.prepared.boxes.caption_gap,
            scene.p[u][1],
        ];
        (start, [start[0] + width, start[1]], height / 2.0)
    })
}

/// Edges clear of captions: `v`'s caption against edges it doesn't touch; `v`'s edges against other nodes'
/// captions; and an end's own caption against the part of its edge past the caption's start, so only an edge heading
/// into its own caption counts.
pub fn label(scene: &Scene, v: usize) -> f64 {
    let prepared = &scene.prepared;
    let delta = scene.prepared.tuning.delta_label * scene.edge_length;
    let gap = |a: Point, b: Point, (start, end, half): (Point, Point, f64)| {
        phi((segment_segment(a, b, start, end) - half).max(0.0), delta)
    };
    let mut sum = 0.0;
    if let Some(own) = caption(scene, v) {
        let query = grow(segment_rect(own.0, own.1), own.2 + delta);
        scene.edge_grid.near_rect(
            &query,
            |e| scene.edge_rect(e as usize),
            |e| {
                let [a, b] = prepared.edges[e as usize].map(|x| x as usize);
                if a != v && b != v {
                    sum += gap(scene.p[a], scene.p[b], own);
                }
            },
        );
    }
    for &e in &prepared.incident[v] {
        let [a, b] = prepared.edges[e as usize].map(|x| x as usize);
        let query = grow(segment_rect(scene.p[a], scene.p[b]), scene.reach[1] + delta);
        scene.node_grid.visit(
            &query,
            |u| scene.node_rect(u as usize),
            |u| {
                let u = u as usize;
                if u != a
                    && u != b
                    && let Some(other) = caption(scene, u)
                {
                    sum += gap(scene.p[a], scene.p[b], other);
                }
            },
        );
        for (end, far) in [(a, b), (b, a)] {
            let (near, far) = (scene.p[end], scene.p[far]);
            let length = math::hypot(far[0] - near[0], far[1] - near[1]);
            if length <= scene.prepared.boxes.caption_gap {
                continue;
            }
            if let Some(own) = caption(scene, end) {
                let t = scene.prepared.boxes.caption_gap / length;
                let cut = [
                    near[0] + (far[0] - near[0]) * t,
                    near[1] + (far[1] - near[1]) * t,
                ];
                sum += gap(cut, far, own);
            }
        }
    }
    sum
}
