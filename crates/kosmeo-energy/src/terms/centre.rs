//! `centre`: important nodes (PageRank) near the middle, the main node most.

use crate::scene::Scene;
use kosmeo_core::math;

/// Node `v`'s importance times its squared distance from the centre, in the layout's unit.
pub fn centre(scene: &Scene, v: usize) -> f64 {
    let [x, y] = scene.p[v];
    let distance2 = math::powi(x - scene.centre[0], 2) + math::powi(y - scene.centre[1], 2);
    scene.prepared.importance[v] * distance2 / math::powi(scene.unit, 2)
}
