//! The spring-electrical model of Hu (2005), for `multilevel`: attraction `d² / K` along
//! edges, repulsion `C K² / d` between every pair by Barnes-Hut, a weak pull towards the centre, and every node
//! moved a common step along its force, the step set by Hu's adaptive cooling. Lengths are in units of the natural
//! spring length K = 1.

use kosmeo_core::Graph;

use crate::barnes_hut::Tree;
use crate::space::{length, sub};

/// The relative strength of repulsion (Hu's C).
pub const REPULSION: f64 = 0.2;
/// Barnes-Hut accuracy (side over distance); looser than `classic`'s 0.5, as these forces need less (chosen by
/// measurement on the ladder).
pub const THETA: f64 = 0.6;
/// A weak pull towards the centre, over the square root of the node count: without it components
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
    /// An iteration whose forces are part evaluated, when one is.
    pass: Option<Pass<D>>,
}

/// An iteration between its parts: the tree, centre and pull of the positions at its start, which no part moves, and
/// the next node whose force is due.
#[derive(Debug, Clone)]
struct Pass<const D: usize> {
    tree: Tree<D>,
    centre: [f64; D],
    pull: f64,
    next: usize,
    pairs: u64,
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
            pass: None,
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

    /// Whether an iteration is under way: some forces evaluated, the moves not yet made.
    pub fn under_way(&self) -> bool {
        self.pass.is_some()
    }

    /// One iteration: forces from the positions at its start, then every node moved by the step along its force.
    /// Returns the total distance moved and the energy (the sum of squared forces).
    pub fn iterate(&mut self, p: &mut [[f64; D]], graph: &Graph) -> (f64, f64) {
        // One part over every node ends the iteration: the loop runs once, through the one copy of the code
        loop {
            if let (_, Some(ended)) = self.iterate_part(p, graph, usize::MAX) {
                return ended;
            }
        }
    }

    /// Up to `nodes` nodes' forces of the current iteration (starting one if none is under way), and once every node
    /// has its force, the moves that end it. Each force reads only the positions at the iteration's start, which
    /// nothing moves until the last part, so an iteration in parts is the whole iteration to the bit. Returns how many
    /// forces it evaluated and, when the iteration ended, the total distance moved and the energy.
    ///
    /// The caller must leave `p` and `graph` as they are between the parts of one iteration (from the part that starts
    /// it until the one that ends it): nothing checks that, and a change between parts makes the result no longer the
    /// whole iteration's.
    pub fn iterate_part(
        &mut self,
        p: &mut [[f64; D]],
        graph: &Graph,
        nodes: usize,
    ) -> (usize, Option<(f64, f64)>) {
        let mut pass = self.pass.take().unwrap_or_else(|| self.begin(p));
        let evaluated = self.evaluate(&mut pass, p, graph, nodes);
        if pass.next < p.len() {
            self.pass = Some(pass);
            return (evaluated, None);
        }
        (evaluated, Some(self.end(p, graph, pass.pairs)))
    }

    /// The tree, centre and pull of the positions at an iteration's start.
    fn begin(&self, p: &[[f64; D]]) -> Pass<D> {
        let count = p.len().max(1) as f64;
        let mut centre = [0.0; D];
        for q in p {
            for axis in 0..D {
                centre[axis] += q[axis] / count;
            }
        }
        Pass {
            tree: Tree::new(p, &self.mass),
            centre,
            pull: GRAVITY / count.sqrt(),
            next: 0,
            pairs: 0,
        }
    }

    /// The forces of up to `nodes` nodes from `pass.next` on; returns how many.
    fn evaluate(
        &mut self,
        pass: &mut Pass<D>,
        p: &[[f64; D]],
        graph: &Graph,
        nodes: usize,
    ) -> usize {
        let from = pass.next;
        let to = from.saturating_add(nodes).min(p.len());
        for v in from..to {
            let push = pass
                .tree
                .repulsion_counted(p, &self.mass, v, THETA, &mut pass.pairs);
            let mut force: [f64; D] = std::array::from_fn(|axis| {
                REPULSION * push[axis] - pass.pull * (p[v][axis] - pass.centre[axis])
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
        pass.next = to;
        to - from
    }

    /// The moves that end an iteration once every force is in, and Hu's step for the next.
    fn end(&mut self, p: &mut [[f64; D]], graph: &Graph, pairs: u64) -> (f64, f64) {
        let (mut moved, mut energy) = (0.0, 0.0);
        for (v, (q, force)) in p.iter_mut().zip(&self.force).enumerate() {
            // A pinned node's force counts nowhere, as in `classic`, so the adaptive step follows only the nodes that move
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

    #[test]
    fn a_pass_in_parts_is_the_whole_pass() {
        let n = 60_u32;
        let edges: Vec<[u32; 2]> = (0..n).map(|v| [v, (v * 7 + 3) % n]).collect();
        let graph = Graph::new(&GraphInput::new(n, edges));
        let start: Vec<[f64; 2]> = (0..n)
            .map(|v| {
                [
                    f64::from(v * 37 % 101) / 10.0,
                    f64::from(v * 53 % 97) / 10.0,
                ]
            })
            .collect();
        let n = start.len();
        let (mut whole, mut parts) = (Spring::new(n, 0.5), Spring::new(n, 0.5));
        let (mut p, mut q) = (start.clone(), start);
        for _ in 0..20 {
            let want = whole.iterate(&mut p, &graph);
            let (mut evaluated, before) = (0, q.clone());
            let got = loop {
                let (count, ended) = parts.iterate_part(&mut q, &graph, 7);
                assert!(count <= 7);
                evaluated += count;
                if let Some(ended) = ended {
                    assert!(!parts.under_way(), "the pass has ended");
                    break ended;
                }
                assert!(parts.under_way(), "a pass is under way between its parts");
                assert_eq!(q, before, "no node moves before the pass ends");
            };
            assert_eq!(evaluated, n);
            assert_eq!(want.0.to_bits(), got.0.to_bits());
            assert_eq!(want.1.to_bits(), got.1.to_bits());
            assert_eq!(whole.evaluations(), parts.evaluations());
            for (a, b) in p.iter().zip(&q) {
                assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits));
            }
        }
    }
}
