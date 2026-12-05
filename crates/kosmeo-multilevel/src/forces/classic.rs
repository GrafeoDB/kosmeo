//! The force model of `classic` (Jacomy et al. 2014), as grafeo-ui runs it: repulsion
//! `scaling (deg a + 1)(deg b + 1) / d` by Barnes-Hut, linear attraction along edges, gravity towards the origin, and
//! a per-node adaptive speed. With the inferred settings (scaling 10, gravity
//! 0.05, strong gravity, slow-down 1 + ln n) it is the layout grafeo-ui draws today. The options of design section
//! 18.1 set the fields of [`Settings`].

use kosmeo_core::Graph;
use kosmeo_core::math;

use crate::barnes_hut::Tree;
use crate::space::{length, squared, sub};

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
    /// 2,000 nodes. Theta is tested per leaf against the leaf's box (`Tree::repulsions`), stricter than per node, so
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

/// A `classic` run's state between iterations, in `D` dimensions (2 or 3): the same forces in space, with a
/// quadtree (2D) or an octree (3D) for the repulsion.
#[derive(Debug, Clone)]
pub struct ClassicForces<const D: usize> {
    settings: Settings,
    edges: Vec<[u32; 2]>,
    /// Per edge, its weight to the power `edge_weight_power`.
    pull: Vec<f64>,
    /// Per node, 1 plus its weighted degree.
    mass: Vec<f64>,
    force: Vec<[f64; D]>,
    old: Vec<[f64; D]>,
    /// Per node, graphology's convergence factor (smooth motion).
    convergence: Vec<f64>,
    /// Gephi's global speed and its efficiency (fast motion).
    speed: f64,
    efficiency: f64,
    /// Per node, whether it stays where it is (a pinned node of a warm start); empty when none does.
    fixed: Vec<bool>,
    /// Whether the repulsion is summed for the moving nodes alone, one tree walk each (see [`Self::walking_moving`]).
    walk_moving: bool,
    /// Per node, the share of its step it takes (a drag's falloff); empty when every node takes all of it.
    share: Vec<f64>,
    /// Per node, the repulsion of the iteration in progress (kept to reuse its memory).
    pushes: Vec<[f64; D]>,
    /// The force evaluations of the last iteration.
    evaluations: u64,
}

impl<const D: usize> ClassicForces<D> {
    /// A run over `graph`, each edge weighing `weight` (1 when `None`), one entry per edge of `graph.edges()`.
    pub fn new(graph: &Graph, weight: Option<&[f64]>, settings: Settings) -> Self {
        let n = graph.node_count();
        let edges = graph.edges();
        let weight_of = |e: usize| weight.map_or(1.0, |w| w[e]);
        let mut mass = vec![1.0; n];
        for (e, &[a, b]) in edges.iter().enumerate() {
            mass[a as usize] += weight_of(e);
            mass[b as usize] += weight_of(e);
        }
        let pull = (0..edges.len())
            .map(|e| math::powf(weight_of(e), settings.edge_weight_power))
            .collect();
        Self {
            settings,
            edges,
            pull,
            mass,
            force: vec![[0.0; D]; n],
            old: vec![[0.0; D]; n],
            convergence: vec![1.0; n],
            speed: 1.0,
            efficiency: 1.0,
            fixed: Vec::new(),
            walk_moving: false,
            share: Vec::new(),
            pushes: Vec::new(),
            evaluations: 0,
        }
    }

    /// The same run with the nodes `fixed` marks held where they are: they still push and pull the others, but take
    /// no force and never move.
    #[must_use]
    pub fn fixing(self, fixed: Vec<bool>) -> Self {
        Self { fixed, ..self }
    }

    /// The same run summing the repulsion only for the nodes that move, one tree walk each, instead of one walk per
    /// leaf for every node: far cheaper when a few nodes move among many held ones (`place: "new"`), but not the same
    /// sums, so only the runs that ask for it get it.
    #[must_use]
    pub fn walking_moving(self) -> Self {
        Self {
            walk_moving: true,
            ..self
        }
    }

    /// The same run with each node taking `share` of its step: a drag's falloff, the global speed set as before.
    #[must_use]
    pub fn sharing(self, share: Vec<f64>) -> Self {
        Self { share, ..self }
    }

    /// Holds the nodes `fixed` marks from the next iteration on (see [`Self::fixing`]).
    pub fn set_fixed(&mut self, fixed: Vec<bool>) {
        self.fixed = fixed;
    }

    /// The share of its step node `v` takes.
    fn share_of(&self, v: usize) -> f64 {
        self.share.get(v).copied().unwrap_or(1.0)
    }

    /// Whether `v` is held, in a loop compiled once with fixed nodes and once without, so a run without any pays
    /// nothing for them.
    fn held<const FIXED: bool>(&self, v: usize) -> bool {
        FIXED && self.fixed[v]
    }

    /// The run's settings.
    pub fn settings(&self) -> Settings {
        self.settings
    }

    /// The force evaluations of the last iteration: Barnes-Hut node-body pairs, plus one per node (gravity) and one
    /// per edge (attraction).
    pub fn evaluations(&self) -> u64 {
        self.evaluations
    }

    /// One iteration over every node: forces, then moves. Returns the total distance moved and the sum of the
    /// squared forces.
    pub fn iterate(&mut self, p: &mut [[f64; D]]) -> (f64, f64) {
        if self.fixed.is_empty() {
            self.iterate_with::<false>(p)
        } else {
            self.iterate_with::<true>(p)
        }
    }

    fn iterate_with<const FIXED: bool>(&mut self, p: &mut [[f64; D]]) -> (f64, f64) {
        let count = p.len();
        let settings = self.settings;
        std::mem::swap(&mut self.old, &mut self.force);
        let tree = Tree::new(p, &self.mass);
        // One tree walk per leaf for every node's repulsion (experiment 25)
        self.pushes.resize(count, [0.0; D]);
        let pairs = if self.walk_moving {
            let mut pairs = 0;
            for v in 0..count {
                if !self.held::<FIXED>(v) {
                    self.pushes[v] =
                        tree.repulsion_counted(p, &self.mass, v, settings.theta, &mut pairs);
                }
            }
            pairs
        } else {
            tree.repulsions(p, &self.mass, settings.theta, &mut self.pushes)
        };
        self.evaluations = pairs + (count + self.edges.len()) as u64;
        for v in 0..count {
            if self.held::<FIXED>(v) {
                self.force[v] = [0.0; D];
                continue;
            }
            let push = self.pushes[v];
            let repel = settings.scaling * self.mass[v];
            let pull = if settings.gravity_grows {
                settings.gravity * self.mass[v]
            } else {
                let d = length(&p[v]);
                if d > 0.0 {
                    settings.gravity * self.mass[v] / d
                } else {
                    0.0
                }
            };
            self.force[v] = std::array::from_fn(|axis| push[axis] * repel - p[v][axis] * pull);
        }
        let mean_mass = self.mass.iter().sum::<f64>() / count as f64;
        let hub = |mass: f64| match settings.hubs {
            Hubs::Centre => mass / mean_mass,
            Hubs::Neutral => 1.0,
            Hubs::Outside => mean_mass / mass,
        };
        for (e, &[a, b]) in self.edges.iter().enumerate() {
            let (a, b) = (a as usize, b as usize);
            let along = sub(&p[a], &p[b]);
            let d = length(&along);
            if d == 0.0 {
                continue;
            }
            // Force over distance: 1 for linear attraction, ln(1 + d) / d for LinLog; exactly 1 at no separation, so
            // the logarithm is skipped there
            let blend = if settings.cluster_separation == 0.0 {
                1.0
            } else {
                1.0 - settings.cluster_separation + settings.cluster_separation * math::ln_1p(d) / d
            };
            let pull = self.pull[e] * blend;
            let (at_a, at_b) = (pull * hub(self.mass[a]), pull * hub(self.mass[b]));
            if !self.held::<FIXED>(a) {
                for axis in 0..D {
                    self.force[a][axis] -= along[axis] * at_a;
                }
            }
            if !self.held::<FIXED>(b) {
                for axis in 0..D {
                    self.force[b][axis] += along[axis] * at_b;
                }
            }
        }
        match settings.motion {
            Motion::Smooth => self.move_smooth(p),
            Motion::Fast => self.move_fast(p),
        }
    }

    /// The swinging (change of force, times mass) and traction (mean of the last two forces) of node `v`.
    fn swing(&self, v: usize) -> (f64, f64) {
        let (force, old) = (&self.force[v], &self.old[v]);
        (
            self.mass[v] * length(&sub(old, force)),
            length::<D>(&std::array::from_fn(|axis| old[axis] + force[axis])) / 2.0,
        )
    }

    /// graphology's moves: per node, speed = convergence ln(1 + traction) / (1 + sqrt(swinging)).
    fn move_smooth(&mut self, p: &mut [[f64; D]]) -> (f64, f64) {
        let (mut moved, mut energy) = (0.0, 0.0);
        for v in 0..p.len() {
            let (swinging, traction) = self.swing(v);
            let damp = 1.0 + swinging.sqrt();
            let speed = self.convergence[v] * math::ln_1p(traction) / damp;
            let force = self.force[v];
            let f2 = squared(&force);
            self.convergence[v] = (speed * f2 / damp).sqrt().min(1.0);
            let step = speed / self.settings.slow_down * self.share_of(v);
            for axis in 0..D {
                p[v][axis] += force[axis] * step;
            }
            moved += step * f2.sqrt();
            energy += f2;
        }
        (moved, energy)
    }

    /// Gephi's moves: one global speed set from the total swinging against the total traction, with jitter
    /// tolerance 1; per node, speed / (1 + sqrt(speed swinging)).
    fn move_fast(&mut self, p: &mut [[f64; D]]) -> (f64, f64) {
        let n = p.len() as f64;
        let (mut swinging, mut traction) = (0.0, 0.0);
        for v in 0..p.len() {
            let (swing, pull) = self.swing(v);
            swinging += swing;
            traction += self.mass[v] * pull;
        }
        let optimal = 0.05 * n.sqrt();
        let mut jitter = optimal.sqrt().max((optimal * traction / (n * n)).min(10.0));
        const MIN_EFFICIENCY: f64 = 0.05;
        if swinging / traction > 2.0 {
            if self.efficiency > MIN_EFFICIENCY {
                self.efficiency *= 0.5;
            }
            jitter = jitter.max(1.0);
        }
        let target = if swinging > 0.0 {
            jitter * self.efficiency * traction / swinging
        } else {
            f64::INFINITY
        };
        if swinging > jitter * traction {
            if self.efficiency > MIN_EFFICIENCY {
                self.efficiency *= 0.7;
            }
        } else if self.speed < 1000.0 {
            self.efficiency *= 1.3;
        }
        self.speed += (target - self.speed).min(0.5 * self.speed);
        let (mut moved, mut energy) = (0.0, 0.0);
        for v in 0..p.len() {
            let (swing, _) = self.swing(v);
            let step = self.speed / (1.0 + (self.speed * swing).sqrt()) * self.share_of(v);
            let force = self.force[v];
            for axis in 0..D {
                p[v][axis] += force[axis] * step;
            }
            let f2 = squared(&force);
            moved += step * f2.sqrt();
            energy += f2;
        }
        (moved, energy)
    }
}

#[cfg(test)]
mod tests {
    use kosmeo_core::GraphInput;

    use super::*;

    #[test]
    fn inferred_settings_are_the_classic_values() {
        let s = Settings::inferred(100);
        assert_eq!((s.scaling, s.gravity, s.gravity_grows), (10.0, 0.05, true));
        assert!((s.slow_down - (1.0 + math::ln(100_f64))).abs() < 1e-12);
    }

    #[test]
    fn an_edge_settles_where_attraction_meets_repulsion() {
        // Two nodes of mass 2: attraction d against repulsion 10 * 4 / d, gravity aside, so d near sqrt(40). Smooth
        // motion slows each node as it goes, so it ends close, not exact
        let graph = Graph::new(&GraphInput::new(2, vec![[0, 1]]));
        let settings = Settings {
            gravity: 0.0,
            ..Settings::inferred(2)
        };
        for motion in [Motion::Smooth, Motion::Fast] {
            let mut run = ClassicForces::new(&graph, None, Settings { motion, ..settings });
            let mut p = vec![[0.0, 0.0], [1.0, 0.5]];
            for _ in 0..2000 {
                run.iterate(&mut p);
            }
            let d = math::hypot(p[0][0] - p[1][0], p[0][1] - p[1][1]);
            assert!((d - 40_f64.sqrt()).abs() < 0.1, "{motion:?}: {d}");
        }
    }

    #[test]
    fn every_planned_option_changes_the_layout_and_stays_finite() {
        let edges = vec![
            [0, 1],
            [0, 2],
            [0, 3],
            [0, 4],
            [4, 5],
            [5, 6],
            [6, 4],
            [2, 7],
        ];
        let graph = Graph::new(&GraphInput::new(8, edges));
        let base = Settings::inferred(8);
        let settle = |settings: Settings, weight: Option<&[f64]>| {
            let mut run = ClassicForces::new(&graph, weight, settings);
            let mut p = crate::spiral(8);
            for _ in 0..300 {
                run.iterate(&mut p);
            }
            p
        };
        let plain = settle(base, None);
        let variants = [
            settle(
                Settings {
                    hubs: Hubs::Centre,
                    ..base
                },
                None,
            ),
            settle(
                Settings {
                    hubs: Hubs::Outside,
                    ..base
                },
                None,
            ),
            settle(
                Settings {
                    cluster_separation: 1.0,
                    ..base
                },
                None,
            ),
            settle(
                Settings {
                    motion: Motion::Fast,
                    ..base
                },
                None,
            ),
            settle(
                Settings {
                    gravity_grows: false,
                    ..base
                },
                None,
            ),
            settle(base, Some(&[2.0; 8])),
        ];
        for (i, p) in variants.iter().enumerate() {
            assert!(p.iter().flatten().all(|x| x.is_finite()), "variant {i}");
            assert_ne!(*p, plain, "variant {i}");
        }
    }
}
