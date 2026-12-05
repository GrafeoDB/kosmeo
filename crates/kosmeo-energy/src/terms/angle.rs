//! `angle` and `fan`: edges at a node at least `min_angle` (25) degrees apart, and spread evenly.

use kosmeo_core::geometry::phi;
use kosmeo_core::math;

use crate::scene::Scene;

/// At node `u`: the gaps between its edges' directions against the least angle (`tuning.min_angle`), and against an
/// even spread.
pub fn at_node(scene: &Scene, u: usize) -> [f64; 2] {
    let alpha = scene.prepared.tuning.min_angle * std::f64::consts::PI / 180.0;
    let around = scene.prepared.graph.neighbours(u);
    if around.len() < 2 {
        return [0.0; 2];
    }
    let at = scene.p[u];
    let mut turns: Vec<f64> = around
        .iter()
        .map(|&w| {
            math::atan2(
                scene.p[w as usize][1] - at[1],
                scene.p[w as usize][0] - at[0],
            )
        })
        .collect();
    turns.sort_by(f64::total_cmp);
    let even = std::f64::consts::TAU / around.len() as f64;
    let wrap = turns[0] + std::f64::consts::TAU - turns[turns.len() - 1];
    turns
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .chain([wrap])
        .fold([0.0; 2], |[angle, fan], gap| {
            [angle + phi(gap, alpha), fan + phi(gap, even)]
        })
}

/// The angle and fan terms node `v`'s place changes: at `v` and at each of its neighbours.
pub fn around(scene: &Scene, v: usize) -> [f64; 2] {
    let neighbours = scene
        .prepared
        .graph
        .neighbours(v)
        .iter()
        .map(|&u| u as usize);
    std::iter::once(v)
        .chain(neighbours)
        .fold([0.0; 2], |[angle, fan], u| {
            let [a, f] = at_node(scene, u);
            [angle + a, fan + f]
        })
}
