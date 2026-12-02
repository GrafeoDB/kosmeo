//! `shape`: each node's squared gauge against the shape of the target area (design section 4.4).

use crate::scene::Scene;
use kosmeo_core::math;

/// Node `v`'s squared gauge about the centre, over the area.
pub fn shape(scene: &Scene, v: usize) -> f64 {
    let [x, y] = scene.p[v];
    math::powi(
        scene.shape.gauge(x - scene.centre[0], y - scene.centre[1]),
        2,
    ) / scene.area
}
