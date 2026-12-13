//! The settings of `classic`'s force model, which [`super::fixed`] runs; the model (Jacomy et al. 2014), as grafeo-ui runs it: repulsion
//! `scaling (deg a + 1)(deg b + 1) / d` by Barnes-Hut, linear attraction along edges, gravity towards the origin, and
//! a per-node adaptive speed. With the inferred settings (scaling 10, gravity
//! 0.05, strong gravity, slow-down 1 + ln n) it is the layout grafeo-ui draws today. The options of design section
//! 18.1 set the fields of [`Settings`].

use kosmeo_core::math;

pub use kosmeo_core::Hubs;

/// How a node's step is set from its force.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Motion {
    /// A speed per node: each node's own convergence factor, damped by its swinging. Slow and steady.
    #[default]
    Smooth,
    /// One speed for the whole layout, jitter tolerance 1: faster early, more jitter.
    Fast,
}

/// The settings of a `classic` run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// The repulsion coefficient (the scaling ratio).
    pub scaling: f64,
    /// The pull towards the origin.
    pub gravity: f64,
    /// Gravity growing with distance instead of constant.
    pub gravity_grows: bool,
    /// Divides every move; fast motion ignores it.
    pub slow_down: f64,
    /// Barnes-Hut accuracy (design section 18.1): a cell counts as one body when its side over its distance is below
    /// it.
    pub theta: f64,
    /// 0 to 1: a blend from linear attraction (0) towards logarithmic attraction `ln(1 + d)` (1).
    pub cluster_separation: f64,
    /// Where hubs go.
    pub hubs: Hubs,
    /// Attraction is scaled by each edge's weight to this power.
    pub edge_weight_power: f64,
    /// How steps are set.
    pub motion: Motion,
}

impl Settings {
    /// The inferred settings for `n` nodes, with Barnes-Hut at theta 0.9 always rather than summing every pair below
    /// 2,000 nodes. Theta is tested per leaf against the leaf's box (`kosmeo_fixed::Tree::repulsions`), stricter than per node, so
    /// 0.9 holds the quality of 0.7 per node: 0.7 cut 20 to 25 % of the time against 0.5 (experiment 16), 0.9 under
    /// the per-leaf test another 18 to 22 % (experiment 28), as good against grafeo-ui's layout both times.
    /// The options of design section 18.1 at grafeo-ui's values: linear attraction, neutral hubs, smooth motion.
    pub fn inferred(n: usize) -> Self {
        Self {
            scaling: 10.0,
            gravity: kosmeo_core::options::AUTO_GRAVITY,
            gravity_grows: true,
            slow_down: 1.0 + math::ln(n.max(1) as f64),
            theta: 0.9,
            cluster_separation: 0.0,
            hubs: Hubs::Neutral,
            edge_weight_power: 1.0,
            motion: Motion::Smooth,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inferred_settings_are_the_classic_values() {
        let s = Settings::inferred(100);
        assert_eq!((s.scaling, s.gravity, s.gravity_grows), (10.0, 0.05, true));
        assert!((s.slow_down - (1.0 + math::ln(100_f64))).abs() < 1e-12);
    }
}
