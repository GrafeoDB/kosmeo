//! `cross`, `cross_angle` and `edge_edge`: `v`'s edges against every edge they share no node with. Two edges that
//! cross or come within the clearance pass through cells within the clearance of each other, so the edge index finds
//! them all, and hands them over in id order.

use kosmeo_core::geometry::{cos2, cross, phi, segment_segment};

use super::DELTA_EDGE_EDGE;
use crate::scene::Scene;

/// The crossings of `v`'s edges, the sum of their cos² (0 when square, 1 when grazing), and the clearance penalty of
/// the edge pairs that neither cross nor meet.
pub fn edges(scene: &Scene, v: usize) -> [f64; 3] {
    let prepared = &scene.prepared;
    let delta = DELTA_EDGE_EDGE * scene.edge_length;
    let [mut crossings, mut shallow, mut close] = [0.0; 3];
    for &e in &prepared.incident[v] {
        let ends = prepared.edges[e as usize];
        let [pa, pb] = ends.map(|end| scene.p[end as usize]);
        scene.edge_grid.near_segment(
            pa,
            pb,
            delta,
            |f| scene.edge_rect(f as usize),
            |f| {
                let other = prepared.edges[f as usize];
                if ends.iter().any(|end| other.contains(end)) {
                    return;
                }
                let [pc, pd] = other.map(|end| scene.p[end as usize]);
                if cross(pa, pb, pc, pd) {
                    crossings += 1.0;
                    shallow += cos2(pa, pb, pc, pd);
                } else {
                    close += phi(segment_segment(pa, pb, pc, pd), delta);
                }
            },
        );
    }
    [crossings, shallow, close]
}
