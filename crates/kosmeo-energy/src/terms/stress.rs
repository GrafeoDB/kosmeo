//! `stress`, `repel` and `length`: distances against the graph.

use crate::scene::Scene;
use kosmeo_core::{Graph, math};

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

/// What an edge off its own length counts for against the plain pull, so it keeps its length against the terms that
/// move its ends: from 60 up the drawn lengths of `kosmeo` follow the wanted ones on the lab's small graphs too, and
/// `springs` draws up to a quarter more crossings on them (2026-12-13).
const OWN: f64 = 60.0;

/// What the edge `ends` adds to `length`, `drawn` long: that, or where the edges have lengths how far it is off its own
/// in the layout's own `unit`, as stress measures a pair, in edge lengths of `edge_length`.
#[inline]
pub fn pull(graph: &Graph, ends: [u32; 2], drawn: f64, unit: f64, edge_length: f64) -> f64 {
    if graph.has_lengths() {
        edge_length * off(graph, ends, drawn / unit)
    } else {
        drawn
    }
}

/// How far the edge `ends` is off its own length, `drawn` units long. On its own, as a run without lengths never asks.
#[inline(never)]
fn off(graph: &Graph, ends: [u32; 2], drawn: f64) -> f64 {
    let own = graph.relative_length(ends[0] as usize, ends[1] as usize);
    OWN * math::powi(drawn / own - 1.0, 2)
}

/// The length of `v`'s edges, in edge lengths ([`pull`]).
pub fn length(scene: &Scene, v: usize) -> f64 {
    let prepared = &scene.prepared;
    prepared.incident[v]
        .iter()
        .map(|&e| {
            let ends = prepared.edges[e as usize];
            let drawn = scene.distance(ends[0] as usize, ends[1] as usize);
            pull(&prepared.graph, ends, drawn, scene.unit, scene.edge_length)
        })
        .sum::<f64>()
        / scene.edge_length
}
