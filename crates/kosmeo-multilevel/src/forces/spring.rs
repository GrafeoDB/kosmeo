//! The spring-electrical model of Hu (2005), as Graphviz sfdp runs it, for `multilevel`: attraction `d² / K` along
//! edges, repulsion `C K² / d` between every pair by Barnes-Hut, a weak pull towards the centre, and every node
//! moved a common step along its force, the step set by Hu's adaptive cooling. Lengths are in units of the natural
//! spring length K = 1.

use kosmeo_core::Graph;

use crate::barnes_hut::Tree;
use crate::space::{length, sub};

/// The relative strength of repulsion (Hu's C; sfdp's default).
pub const REPULSION: f64 = 0.2;
/// Barnes-Hut accuracy (side over distance); looser than `classic`'s 0.5, as sfdp's forces need less (chosen by
/// measurement on the ladder).
pub const THETA: f64 = 0.6;
/// A weak pull towards the centre, over the square root of the node count, which sfdp lacks: without it components
/// and nodes without edges drift ever further apart (107 edge lengths for two rings and five lone nodes). Chosen on
/// the lab graphs and clustered 1,000 / 4,000, where it also lowered crossings (199,035 to 194,670) and stress.
pub const GRAVITY: f64 = 0.3;
/// The step's cooling factor (Hu's t).
const COOL: f64 = 0.9;
/// Improving iterations in a row before the step grows again.
const PROGRESS: u32 = 5;

/// A spring-electrical run's state between iterations, in `D` dimensions (2 or 3): Hu's step, last energy and
/// progress count.
#[derive(Debug, Clone)]
pub struct Spring<const D: usize> {
    step: f64,
    energy: f64,
    progress: u32,
    force: Vec<[f64; D]>,
    mass: Vec<f64>,
    /// Hu's adaptive step; otherwise the step only cools.
    adaptive: bool,
    /// Per node, whether it stays where it is (a pinned node); empty when none does.
    fixed: Vec<bool>,
    /// The force evaluations of the last iteration.
    evaluations: u64,
}

impl<const D: usize> Spring<D> {
    /// A run over `n` nodes, starting with this step.
    pub fn new(n: usize, step: f64) -> Self {
        Self {
            step,
            energy: f64::INFINITY,
            progress: 0,
            force: vec![[0.0; D]; n],
            mass: vec![1.0; n],
            adaptive: true,
            fixed: Vec::new(),
            evaluations: 0,
        }
    }

    /// The force evaluations of the last iteration: Barnes-Hut node-body pairs, plus one per node and one per edge.
    pub fn evaluations(&self) -> u64 {
        self.evaluations
    }

    /// A run whose step only cools, for a layout that has settled: no node travels more than `step / (1 - 0.9)`.
    pub fn cooling(n: usize, step: f64) -> Self {
        Self {
            adaptive: false,
            ..Self::new(n, step)
        }
    }

    /// The same run with the nodes `fixed` marks held where they are: they still push and pull the others, but never
    /// move.
    #[must_use]
    pub fn fixing(self, fixed: Vec<bool>) -> Self {
        Self { fixed, ..self }
    }

    /// One iteration: forces from the positions at its start, then every node moved by the step along its force.
    /// Returns the total distance moved and the energy (the sum of squared forces).
    pub fn iterate(&mut self, p: &mut [[f64; D]], graph: &Graph) -> (f64, f64) {
        let tree = Tree::new(p, &self.mass);
        let count = p.len().max(1) as f64;
        let mut centre = [0.0; D];
        for q in p.iter() {
            for axis in 0..D {
                centre[axis] += q[axis] / count;
            }
        }
        let pull = GRAVITY / count.sqrt();
        let mut pairs = 0;
        for v in 0..p.len() {
            let push = tree.repulsion_counted(p, &self.mass, v, THETA, &mut pairs);
            let mut force: [f64; D] = std::array::from_fn(|axis| {
                REPULSION * push[axis] - pull * (p[v][axis] - centre[axis])
            });
            for &u in graph.neighbours(v) {
                let along = sub(&p[u as usize], &p[v]);
                let d = length(&along);
                for axis in 0..D {
                    force[axis] += along[axis] * d;
                }
            }
            self.force[v] = force;
        }
        let (mut moved, mut energy) = (0.0, 0.0);
        for (v, (q, force)) in p.iter_mut().zip(&self.force).enumerate() {
            // A pinned node's force counts nowhere, as in fa2, so the adaptive step follows only the nodes that move
            if self.fixed.get(v).is_some_and(|&pin| pin) {
                continue;
            }
            let size = length(force);
            if size > 0.0 {
                for axis in 0..D {
                    q[axis] += self.step * force[axis] / size;
                }
                moved += self.step;
            }
            energy += size * size;
        }
        // Hu's adaptive step: grow after five better iterations in a row, shrink after any worse one
        if !self.adaptive {
            self.step *= COOL;
        } else if energy < self.energy {
            self.progress += 1;
            if self.progress >= PROGRESS {
                self.progress = 0;
                self.step /= COOL;
            }
        } else {
            self.progress = 0;
            self.step *= COOL;
        }
        self.energy = energy;
        self.evaluations = pairs + (p.len() + graph.edge_count()) as u64;
        (moved, energy)
    }
}

#[cfg(test)]
mod tests {
    use kosmeo_core::GraphInput;
    use kosmeo_core::math;

    use super::*;

    #[test]
    fn an_edge_settles_where_attraction_meets_repulsion() {
        // Attraction d² and the pull (G / sqrt 2) d / 2 against repulsion C / d
        let graph = Graph::new(&GraphInput::new(2, vec![[0, 1]]));
        let mut run = Spring::new(2, 0.1);
        let mut p = vec![[0.0, 0.0], [2.0, 1.0]];
        for _ in 0..500 {
            run.iterate(&mut p, &graph);
        }
        let d = math::hypot(p[0][0] - p[1][0], p[0][1] - p[1][1]);
        let balance = math::powi(d, 3) + GRAVITY / 2_f64.sqrt() / 2.0 * d * d - REPULSION;
        assert!(balance.abs() < 0.01, "{d}");
    }
}
