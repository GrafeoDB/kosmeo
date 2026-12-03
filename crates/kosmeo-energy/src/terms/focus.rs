//! `ring`, for `focus`: each node held at its ring's radius around the focus node (a radial stress), measured in the
//! ring spacing that fits the current drawing best, so the term judges the rings' proportions and leaves the size to
//! the scale step.

use kosmeo_core::geometry::Point;
use kosmeo_core::math;

use crate::focus::Rings;
use crate::scene::Scene;

/// The rings and the spacing fitted to the positions.
#[derive(Debug, Clone, PartialEq)]
pub struct RingTerm {
    /// Each node's ring.
    pub rings: Rings,
    /// The drawn length of one ring spacing: the least-squares slope of drawn radius on ring radius.
    pub spacing: f64,
    /// The term's weight, per node.
    pub weight: f64,
}

impl RingTerm {
    /// The term for these rings at positions `p`.
    pub fn new(rings: Rings, weight: f64, p: &[Point], fallback: f64) -> Self {
        let mut term = Self {
            rings,
            spacing: fallback,
            weight,
        };
        term.fit(p, fallback);
        term
    }

    /// Refits the spacing to `p` (least squares through the origin); `fallback` when nothing is off the middle.
    pub fn fit(&mut self, p: &[Point], fallback: f64) {
        let at = p[self.rings.focus];
        let (mut above, mut below) = (0.0, 0.0);
        for (v, q) in p.iter().enumerate() {
            let want = self.rings.of(v);
            above += math::hypot(q[0] - at[0], q[1] - at[1]) * want;
            below += want * want;
        }
        let spacing = above / below;
        self.spacing = if below > 0.0 && spacing > 0.0 {
            spacing
        } else {
            fallback
        };
    }

    /// Node `u`'s squared distance from its ring, in ring spacings.
    fn off(&self, p: &[Point], u: usize) -> f64 {
        let at = p[self.rings.focus];
        let r = math::hypot(p[u][0] - at[0], p[u][1] - at[1]);
        math::powi(r / self.spacing - self.rings.of(u), 2)
    }
}

/// What node `v`'s place changes: its own distance from its ring, or, for the focus node, every node's.
pub fn ring(scene: &Scene, term: &RingTerm, v: usize) -> f64 {
    if v == term.rings.focus {
        (0..scene.p.len()).map(|u| term.off(&scene.p, u)).sum()
    } else {
        term.off(&scene.p, v)
    }
}

/// Mean distance of a node from its ring, in ring spacings (for tests and the ladder).
pub fn adherence(term: &RingTerm, p: &[Point]) -> f64 {
    let n = p.len().max(1) as f64;
    (0..p.len()).map(|u| term.off(p, u).sqrt()).sum::<f64>() / n
}
