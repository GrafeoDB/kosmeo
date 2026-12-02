//! `stability`: nodes near their previous positions, for the warm start.

use crate::scene::Scene;
use kosmeo_core::math;

/// Node `v`'s squared distance from where it was, in edge lengths; 0 without previous positions.
pub fn stability(scene: &Scene, v: usize) -> f64 {
    scene.previous.as_ref().map_or(0.0, |previous| {
        let (now, then) = (scene.p[v], previous[v]);
        (math::powi(now[0] - then[0], 2) + math::powi(now[1] - then[1], 2))
            / math::powi(scene.edge_length, 2)
    })
}
