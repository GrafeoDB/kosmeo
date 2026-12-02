//! `stress`, `repel` and `length`: distances against the graph.

use crate::scene::Scene;
use kosmeo_core::math;

/// Drawn distance against hop distance in the layout's own unit, over the pairs `v` is joined to by a path.
pub fn stress(scene: &Scene, v: usize) -> f64 {
    let prepared = &scene.prepared;
    let mut sum = 0.0;
    prepared.pairs.each(&prepared.graph, v, |u, hop| {
        let want = scene.unit * f64::from(hop);
        sum += math::powi((scene.distance(v, u) - want) / want, 2);
    });
    sum
}

/// Every other node pushed away, `u / d` with `d` at least `0.1 u`, so it can't blow up.
pub fn repel(scene: &Scene, v: usize) -> f64 {
    let floor = 0.1 * scene.unit;
    (0..scene.prepared.n())
        .filter(|&u| u != v)
        .map(|u| scene.unit / scene.distance(v, u).max(floor))
        .sum()
}

/// The length of `v`'s edges, in edge lengths.
pub fn length(scene: &Scene, v: usize) -> f64 {
    let prepared = &scene.prepared;
    prepared.incident[v]
        .iter()
        .map(|&e| {
            let [a, b] = prepared.edges[e as usize];
            scene.distance(a as usize, b as usize)
        })
        .sum::<f64>()
        / scene.edge_length
}
