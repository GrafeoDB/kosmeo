//! `sibling`: nodes with the same neighbours by the same edge type kept within about one edge length.

use crate::scene::Scene;
use kosmeo_core::math;

/// Each sibling's distance past one unit, squared, weighted by how alike the two are.
pub fn sibling(scene: &Scene, v: usize) -> f64 {
    scene.prepared.siblings[v]
        .iter()
        .map(|&(u, alike)| {
            alike
                * math::powi(
                    (scene.distance(v, u as usize) / scene.unit - 1.0).max(0.0),
                    2,
                )
        })
        .sum()
}
