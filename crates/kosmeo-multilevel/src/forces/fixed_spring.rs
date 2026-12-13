//! `multilevel`'s force model on integers: the forces of [`super::spring`] on Q8 positions and Q16 forces, so the same
//! steps run on the GPU and give the same bytes.
//!
//! The natural spring length K is [`SPRING`] layout units, so a position has 4,096 steps of it. Per-run constants (the
//! centre's pull, the first step) are computed once in f64 and quantised; every iteration is integer only. Where the
//! integer form approximates the f64 formulas:
//!
//! - Repulsion is the integer tree's (an 8-bit mantissa per pair, see [`kosmeo_fixed::pair_term`]), a cell opened for a
//!   leaf's nodes together, under a theta of 0.7 for 0.6.
//! - An edge's length is the floor square root, its pull cut towards 0, so both ends get the same one.
//! - The centre is floored to a Q8 unit.
//! - A move's direction comes from the force's 30 leading bits; what a move leaves below a Q8 unit joins the next one.
//!
//! Each node's force saturates at plus or minus 2^50 in Q16, per axis, and positions at the Q8 range. The energy is an
//! exact sum in 128 bits.

use kosmeo_core::Graph;
use kosmeo_core::engine::{LevelJob, LevelState};
use kosmeo_fixed::{Lists, Tree, floor, isqrt, quantise, to_f64};

use super::fixed::{LevelStop, Moved, adjacency, mean_edge, reach};
use super::spring::GRAVITY;

/// The natural spring length K in layout units.
pub const SPRING: f64 = 16.0;
/// `C K²`, the repulsion's strength, in Q8.
const REPEL: u32 = 13_107;
/// Theta 0.7 in Q8. The f64 model's is 0.6, per node; opening cells for a leaf's nodes together sums 1.2 times the pairs
/// of that at 0.6 and as many at 0.7, for layouts as good.
const THETA: u32 = 179;
/// What an edge's length times a distance, both in Q8, is divided by for a pull in Q16: K in Q8, over 2^8.
const STIFF: i64 = 16;
/// A node's force bound in Q16, per axis.
const FORCE_CAP: i64 = 1 << 50;
/// The bits a force's direction is taken from.
const LEAD: u32 = 30;
/// The longest step, 256 layout units: a force's 30 bits times it fit an `i64`.
const STEP_CAP: u64 = 1 << 32;
/// The step's cooling factor (Hu's t), and one over it, in Q16.
const COOL: u64 = 58_982;
const WARM: u64 = 72_818;
/// Improving iterations in a row before the step grows again.
const PROGRESS: u32 = 5;

/// A spring-electrical run on integers between iterations, in 2D: Hu's step, last energy and progress count.
#[derive(Debug, Clone)]
pub struct FixedSpring {
    edges: Vec<[u32; 2]>,
    /// The bits of the largest degree.
    degree: u32,
    mass: Vec<u32>,
    /// The centre's pull per unit of distance, in Q32.
    gravity: u32,
    /// In Q16 of a Q8 unit.
    step: u64,
    /// The last iteration's sum of squared forces, in Q32.
    energy: u128,
    progress: u32,
    /// Hu's adaptive step; otherwise the step only cools.
    adaptive: bool,
    q: Vec<[i32; 2]>,
    force: Vec<[i64; 2]>,
    /// Per node, what its moves left below a Q8 unit, in Q16 and from 0 up to one unit; it starts at half a unit, so a
    /// first move rounds to the nearest.
    rest: Vec<[i32; 2]>,
    evaluations: u64,
    /// An iteration whose forces are part evaluated, when one is.
    pass: Option<Pass>,
}

/// An iteration between its parts: the tree of the positions at its start, which no part moves, the leaves due, and the
/// pairs summed.
#[derive(Debug, Clone)]
struct Pass {
    tree: Tree,
    lists: Lists,
    pairs: u64,
}

/// `v` with the leading bit of its larger part at [`LEAD`]: its direction.
fn lead(v: [i64; 2]) -> [i64; 2] {
    let bits = (v[0].unsigned_abs() | v[1].unsigned_abs()).bit_width();
    if bits > LEAD {
        // Cut towards 0, so opposite forces stay opposite
        #[allow(clippy::cast_possible_wrap, reason = "30 bits")]
        v.map(|x| ((x.unsigned_abs() >> (bits - LEAD)) as i64) * x.signum())
    } else {
        v.map(|x| x << (LEAD - bits))
    }
}

/// The sum of a force's squares.
fn squared(force: [i64; 2]) -> u128 {
    let [x, y] = force.map(i64::unsigned_abs);
    if (x | y) < 1 << 31 {
        // WASM multiplies 128 bits in software
        return u128::from(x * x + y * y);
    }
    u128::from(x).pow(2) + u128::from(y).pow(2)
}

impl FixedSpring {
    /// A run over `graph`, starting with this step in layout units.
    pub fn new(graph: &Graph, step: f64) -> Self {
        let n = graph.node_count();
        let edges = graph.edges();
        let mut degree = vec![0_u32; n];
        for &end in edges.iter().flatten() {
            degree[end as usize] += 1;
        }
        let degree = degree.into_iter().max().unwrap_or(0).bit_width();
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "small constants"
        )]
        let (gravity, step) = (
            (GRAVITY / (n.max(1) as f64).sqrt() * 65_536.0 * 65_536.0).round() as u32,
            (step * 256.0 * 65_536.0).round() as u64,
        );
        Self {
            edges,
            degree,
            mass: vec![1; n],
            gravity,
            step: step.min(STEP_CAP),
            energy: u128::MAX,
            progress: 0,
            adaptive: true,
            q: Vec::new(),
            force: vec![[0; 2]; n],
            rest: vec![[1 << 15; 2]; n],
            evaluations: 0,
            pass: None,
        }
    }

    /// A run whose step only cools, for a layout that has settled: no node travels more than `step / (1 - 0.9)`.
    pub fn cooling(graph: &Graph, step: f64) -> Self {
        Self {
            adaptive: false,
            ..Self::new(graph, step)
        }
    }

    /// The level starting at `p`, as a job in the words [`super::fixed::FixedClassic::job`] has, marked by its first
    /// constant: each node has mass 1, the one repulsion and the one gravity (Q32), the first wide constant is the step.
    pub fn job(&self, p: &[[f64; 2]], stop: &LevelStop) -> LevelJob {
        debug_assert!(!self.under_way());
        let n = self.mass.len();
        let (offsets, neighbours, _) = adjacency(n, &self.edges);
        let degree = offsets.windows(2).map(|at| at[1] - at[0]).max();
        let mut constants = vec![0; 32];
        constants[0] = 4 | u32::from(!self.adaptive) << 3;
        constants[1] = THETA;
        constants[4] = degree.unwrap_or(0).bit_width();
        constants[15..18].copy_from_slice(&[stop.cap, stop.tolerance, stop.unit]);
        for (at, x) in [(18, self.step), (30, stop.allowance)] {
            #[allow(clippy::cast_possible_truncation, reason = "its two halves")]
            constants[at..at + 2].copy_from_slice(&[x as u32, (x >> 32) as u32]);
        }
        LevelJob {
            offsets,
            neighbours,
            pulls: Vec::new(),
            node: vec![[1, REPEL, self.gravity]; n],
            start: p.iter().map(|q| q.map(quantise)).collect(),
            constants,
        }
    }

    /// Goes on from `state`, a level's that ran elsewhere.
    pub fn resume(&mut self, state: LevelState) {
        self.energy = state.force.iter().map(|&force| squared(force)).sum();
        self.force = state.force;
        self.rest = state.rest;
        self.step = state.speed;
        self.progress = u32::try_from(state.efficiency).unwrap_or(0);
    }

    /// The force evaluations of the last iteration: tree node-body pairs, plus one per node and one per edge.
    pub fn evaluations(&self) -> u64 {
        self.evaluations
    }

    /// Whether an iteration is under way: some forces evaluated, the moves not yet made.
    pub fn under_way(&self) -> bool {
        self.pass.is_some()
    }

    /// One iteration: `p` quantised to Q8 (exact when it came from the last call), every force from those positions, then
    /// every node moved by the step along its force, and `p` written back.
    pub fn iterate(&mut self, p: &mut [[f64; 2]]) -> Moved {
        loop {
            if let (_, Some(moved)) = self.iterate_part(p, usize::MAX) {
                return moved;
            }
        }
    }

    /// At least `nodes` nodes' repulsions of the current iteration (starting one if none is under way; a tree's leaves
    /// aren't split), and once every node has its own, the rest of it: in parts, the same iteration to the bit. Returns
    /// how many repulsions it summed and, when the iteration ended, what it did.
    ///
    /// The caller must leave `p` as it is between the parts of one iteration.
    pub fn iterate_part(&mut self, p: &mut [[f64; 2]], nodes: usize) -> (usize, Option<Moved>) {
        let mut pass = self.pass.take().unwrap_or_else(|| {
            self.q.clear();
            for at in &mut *p {
                let q = at.map(quantise);
                self.q.push(q);
                // Whole Q8 units from here on, so the edge loops can read them in f64
                *at = q.map(to_f64);
            }
            let tree = Tree::new(&self.q, &self.mass, THETA);
            Pass {
                lists: tree.lists(),
                tree,
                pairs: 0,
            }
        });
        let (summed, pairs) = pass
            .tree
            .repulsions_part(&mut pass.lists, nodes, &mut self.force);
        pass.pairs += pairs;
        if !pass.lists.done(&pass.tree) {
            self.pass = Some(pass);
            return (summed, None);
        }
        (summed, Some(self.end(p, pass.pairs)))
    }

    /// The other forces and the moves that end an iteration once every repulsion is in.
    fn end(&mut self, p: &mut [[f64; 2]], pairs: u64) -> Moved {
        self.pull(p);
        let (moved, energy) = self.step();
        self.cool(energy);
        for (to, from) in p.iter_mut().zip(&self.q) {
            *to = from.map(to_f64);
        }
        self.evaluations = pairs + (p.len() + self.edges.len()) as u64;
        Moved {
            // From Q16 of a Q8 unit, and energies in units of K
            moved_q16: moved >> 8,
            energy_q16: u64::try_from(energy >> 24).unwrap_or(u64::MAX),
            length_q8: mean_edge(&self.q, p, &self.edges),
        }
    }

    /// Scales the tree's sums in `force` to the repulsion, and adds the edges' pulls and the centre's.
    fn pull(&mut self, p: &[[f64; 2]]) {
        let mut centre = [0_i64; 2];
        for at in &self.q {
            centre = [0, 1].map(|axis| centre[axis] + i64::from(at[axis]));
        }
        let n = i64::try_from(self.q.len().max(1)).expect("a node count");
        let (centre, gravity) = (centre.map(|x| x.div_euclid(n)), i64::from(self.gravity));
        for (force, at) in self.force.iter_mut().zip(&self.q) {
            *force = [0, 1].map(|axis| {
                // Below 2^58 and 2^60
                let push = (force[axis] * i64::from(REPEL)) >> 8;
                push - (((i64::from(at[axis]) - centre[axis]) * gravity) >> 24)
            });
        }
        if self.exact() {
            self.pull_exact(p);
        } else {
            self.pull_wide();
        }
        for force in &mut self.force {
            *force = force.map(|x| x.clamp(-FORCE_CAP, FORCE_CAP));
        }
    }

    /// Whether [`FixedSpring::pull_exact`] may add the edges' pulls: for positions of `r` bits a length is below
    /// `2^(r + 2)`, its product with a distance below `2^(2r + 3)` and a node's sum of pulls below
    /// `2^(2r - 1 + degree)`.
    fn exact(&self) -> bool {
        let bits = reach(&self.q);
        bits < 25 && 2 * bits + self.degree <= 54
    }

    /// Adds the edges' pulls to `force`, in f64: every value is a whole number below 2^53 (or one over 2^8) and no pull
    /// at its bound, so the result is [`FixedSpring::pull_wide`]'s to the bit.
    fn pull_exact(&mut self, p: &[[f64; 2]]) {
        let mut sums = vec![[0.0_f64; 2]; p.len()];
        for &[a, b] in &self.edges {
            let (a, b) = (a as usize, b as usize);
            let along = [p[b][0] - p[a][0], p[b][1] - p[a][1]];
            let length = floor((along[0] * along[0] + along[1] * along[1]).sqrt() * 256.0);
            // `along` is in layout units, 2^8 of Q8, and `STIFF` takes 2^4
            let by = length * 16.0;
            let pull = along.map(|x| floor(x.abs() * by).copysign(x));
            sums[a] = [sums[a][0] + pull[0], sums[a][1] + pull[1]];
            sums[b] = [sums[b][0] - pull[0], sums[b][1] - pull[1]];
        }
        for (force, sum) in self.force.iter_mut().zip(&sums) {
            #[allow(clippy::cast_possible_truncation, reason = "whole numbers below 2^53")]
            let sum = sum.map(|x| x as i64);
            *force = [force[0] + sum[0], force[1] + sum[1]];
        }
    }

    /// Adds the edges' pulls to `force`, whatever the positions; each bounded so that a node's sum fits an `i64`.
    fn pull_wide(&mut self) {
        let most = 1 << (62 - self.degree).min(50);
        for &[a, b] in &self.edges {
            let (a, b) = (a as usize, b as usize);
            let (from, to) = (self.q[a], self.q[b]);
            let along = [to[0] - from[0], to[1] - from[1]].map(i64::from);
            #[allow(clippy::cast_sign_loss, reason = "a sum of squares, below 2^60")]
            let length = isqrt((along[0] * along[0] + along[1] * along[1]) as u64);
            let pull = along.map(|x| (x * i64::from(length) / STIFF).clamp(-most, most));
            self.force[a] = [self.force[a][0] + pull[0], self.force[a][1] + pull[1]];
            self.force[b] = [self.force[b][0] - pull[0], self.force[b][1] - pull[1]];
        }
    }

    /// Moves every node with a force by the step along it; the distance in all (Q16 of a Q8 unit) and the energy (Q32).
    fn step(&mut self) -> (u64, u128) {
        let (mut moved, mut energy) = (0_u64, 0_u128);
        #[allow(clippy::cast_possible_wrap, reason = "at most 2^32")]
        let step = self.step as i64;
        for (v, &force) in self.force.iter().enumerate() {
            if force == [0, 0] {
                continue;
            }
            energy += squared(force);
            moved = moved.saturating_add(self.step);
            let way = lead(force);
            #[allow(clippy::cast_sign_loss, reason = "a sum of squares")]
            let length = i64::from(isqrt((way[0] * way[0] + way[1] * way[1]) as u64));
            for axis in 0..2 {
                // Below 2^62
                let by = way[axis] * step / length + i64::from(self.rest[v][axis]);
                let end = i64::from(kosmeo_fixed::POS_MAX);
                #[allow(clippy::cast_possible_truncation, reason = "masked and clamped")]
                {
                    self.rest[v][axis] = (by & 0xFFFF) as i32;
                    let x = i64::from(self.q[v][axis]) + (by >> 16);
                    self.q[v][axis] = x.clamp(-end, end) as i32;
                }
            }
        }
        (moved, energy)
    }

    /// Hu's step for the next iteration: it grows after five better ones in a row and shrinks after any worse one.
    fn cool(&mut self, energy: u128) {
        let mut by = COOL;
        if self.adaptive && energy < self.energy {
            self.progress += 1;
            by = 1 << 16;
            if self.progress >= PROGRESS {
                self.progress = 0;
                by = WARM;
            }
        } else {
            self.progress = 0;
        }
        self.step = ((self.step * by) >> 16).min(STEP_CAP);
        self.energy = energy;
    }
}

#[cfg(test)]
impl FixedSpring {
    /// The run a job describes, built from the job alone, and its stop rule.
    ///
    /// # Panics
    ///
    /// If the job isn't a spring level's.
    pub fn from_job(job: &LevelJob) -> (Self, LevelStop) {
        let n = job.node.len();
        let node = |v: usize| u32::try_from(v).expect("a node");
        let edges = (0..n)
            .flat_map(|v| {
                let at = job.offsets[v] as usize..job.offsets[v + 1] as usize;
                job.neighbours[at].iter().map(move |&u| [node(v), u])
            })
            .filter(|[v, u]| v < u)
            .collect();
        let graph = Graph::new(&kosmeo_core::GraphInput::new(node(n), edges));
        let wide = |i: usize| u64::from(job.constants[i]) | u64::from(job.constants[i + 1]) << 32;
        assert!(job.pulls.is_empty() && job.constants[1] == THETA);
        assert!(job.node.iter().all(|x| [x[0], x[1]] == [1, REPEL]));
        let run = Self {
            degree: job.constants[4],
            gravity: job.node[0][2],
            step: wide(18),
            adaptive: job.constants[0] & 8 == 0,
            ..Self::new(&graph, 0.0)
        };
        (run, LevelStop::of(&job.constants))
    }

    /// What the next iteration needs, to hand a level back.
    pub fn state(&self) -> LevelState {
        LevelState {
            force: self.force.clone(),
            rest: self.rest.clone(),
            convergence: Vec::new(),
            speed: self.step,
            efficiency: u64::from(self.progress),
        }
    }
}

#[cfg(test)]
mod tests {
    use kosmeo_core::{GraphInput, math, rng::Rng};

    use super::*;
    use crate::forces::fixed::{self_check_grid, self_check_hash};
    use crate::forces::spring::{REPULSION, Spring};

    fn star(leaves: u32) -> Graph {
        Graph::new(&GraphInput::new(
            leaves + 1,
            (1..=leaves).map(|v| [0, v]).collect(),
        ))
    }

    fn clustered(n: u32, m: u32) -> Graph {
        Graph::new(&GraphInput::new(
            n,
            kosmeo_test_graphs::clustered(n, m).edges,
        ))
    }

    /// A random start at the density `multilevel` begins with, in layout units.
    fn scattered(n: usize) -> Vec<[f64; 2]> {
        let side = SPRING * (n as f64).sqrt();
        let mut rng = Rng::new(3);
        (0..n)
            .map(|_| [0, 1].map(|_| to_f64(quantise(side * (rng.next_f64() - 0.5)))))
            .collect()
    }

    fn settle(graph: &Graph, start: &[[f64; 2]], iterations: u32) -> Vec<[f64; 2]> {
        let (mut run, mut p) = (FixedSpring::new(graph, SPRING), start.to_vec());
        for _ in 0..iterations {
            run.iterate(&mut p);
        }
        p
    }

    fn finite(p: &[[f64; 2]]) -> bool {
        let limit = to_f64(kosmeo_fixed::POS_MAX);
        p.iter()
            .flatten()
            .all(|x| x.is_finite() && x.abs() <= limit)
    }

    #[test]
    fn an_edge_settles_where_attraction_meets_repulsion() {
        // Attraction d² and the pull (G / sqrt 2) d / 2 against repulsion C / d, in units of K
        let graph = Graph::new(&GraphInput::new(2, vec![[0, 1]]));
        let mut run = FixedSpring::new(&graph, 0.1 * SPRING);
        let mut p = vec![[0.0, 0.0], [2.0 * SPRING, SPRING]];
        for _ in 0..500 {
            run.iterate(&mut p);
        }
        let d = math::hypot(p[0][0] - p[1][0], p[0][1] - p[1][1]) / SPRING;
        let balance = math::powi(d, 3) + GRAVITY / 2_f64.sqrt() / 2.0 * d * d - REPULSION;
        assert!(balance.abs() < 0.01, "{d}");
    }

    #[test]
    fn it_moves_as_the_f64_model_does() {
        let graph = clustered(1_000, 3_000);
        let start = scattered(1_000);
        let mut p = start.clone();
        let mut q: Vec<[f64; 2]> = start.iter().map(|at| at.map(|x| x / SPRING)).collect();
        FixedSpring::new(&graph, SPRING).iterate(&mut p);
        Spring::new(1_000, 1.0).iterate(&mut q, &graph);
        // Each moved a whole step, so this is the angle between the two
        for (v, (p, q)) in p.iter().zip(&q).enumerate() {
            let apart = math::hypot(p[0] / SPRING - q[0], p[1] / SPRING - q[1]);
            assert!(apart < 0.02, "node {v}: {apart}");
        }
    }

    #[test]
    fn the_same_input_gives_the_same_bytes() {
        let (graph, start) = (clustered(1_000, 3_000), scattered(1_000));
        let p = settle(&graph, &start, 300);
        assert!(finite(&p));
        assert_eq!(p, settle(&graph, &start, 300));
    }

    #[test]
    fn a_huge_hub_stays_finite() {
        let (graph, start) = (star(20_000), scattered(20_001));
        let p = settle(&graph, &start, 40);
        assert!(finite(&p));
        assert_eq!(p, settle(&graph, &start, 40));
        // Far out too, where every term is at its bound
        let far: Vec<[f64; 2]> = (0..20_001)
            .map(|v| [if v == 0 { -2e6 } else { 2e6 }, f64::from(v)])
            .collect();
        assert!(finite(&settle(&graph, &far, 20)));
    }

    #[test]
    fn one_spot_and_no_edges_stay_finite() {
        let bare = Graph::new(&GraphInput::new(1_000, vec![]));
        assert!(finite(&settle(
            &clustered(1_000, 3_000),
            &[[0.0; 2]; 1_000],
            50
        )));
        assert!(finite(&settle(&bare, &[[0.0; 2]; 1_000], 50)));
        assert!(finite(&settle(&bare, &scattered(1_000), 200)));
    }

    /// When this fails, the driver's constants and hash have to follow: `CHECKS.spring` in
    /// `crates/bindings/wasm/gpu/driver.ts` takes the ones printed here.
    #[test]
    fn the_gpu_self_check_s_level_is_the_one_its_driver_knows() {
        let (graph, start) = self_check_grid();
        let stop = LevelStop {
            cap: 40,
            tolerance: 0,
            unit: 0,
            allowance: u64::MAX,
        };
        // Long enough to overshoot: the step both shrinks and grows
        let job = FixedSpring::new(&graph, 8.0 * SPRING).job(&start, &stop);
        println!("constants {:?}", job.constants);
        println!("node {:?}", job.node[0]);
        let (mut run, stop) = FixedSpring::from_job(&job);
        let mut p = start;
        let (mut grew, mut shrank) = (0, 0);
        for _ in 0..stop.cap {
            let before = run.step;
            run.iterate(&mut p);
            grew += u32::from(run.step > before);
            shrank += u32::from(run.step < before);
        }
        assert!(grew > 0 && shrank > 0, "{grew}, {shrank}");
        assert_eq!(self_check_hash(&run.q), 3_936_277_002);
    }

    #[test]
    fn a_settled_run_only_cools() {
        let (graph, start) = (clustered(1_000, 3_000), scattered(1_000));
        let first = 0.02 * SPRING;
        let (mut run, mut p) = (FixedSpring::cooling(&graph, first), start.clone());
        for _ in 0..200 {
            run.iterate(&mut p);
        }
        for (p, q) in p.iter().zip(&start) {
            // The steps sum to 10 times the first, and the rest of a Q8 unit
            let moved = math::hypot(p[0] - q[0], p[1] - q[1]);
            assert!(moved <= 10.0 * first + 0.01, "{moved}");
        }
    }

    #[test]
    fn exact_f64_pulls_are_the_wide_ones_to_the_bit() {
        let mut rng = kosmeo_core::rng::Rng::new(9);
        let graph = Graph::new(&GraphInput::new(
            1_000,
            kosmeo_test_graphs::clustered(1_000, 4_000).edges,
        ));
        // From a few units wide to the widest the exact loop takes
        for side in [4.0, 900.0, 60_000.0, 130_000.0] {
            let mut run = FixedSpring::new(&graph, 1.0);
            run.q = (0..1_000)
                .map(|_| [0; 2].map(|_: i32| quantise(side * (rng.next_f64() - 0.5))))
                .collect();
            let p: Vec<[f64; 2]> = run.q.iter().map(|q| q.map(to_f64)).collect();
            assert!(run.exact(), "{side}");
            run.pull_exact(&p);
            let exact = std::mem::replace(&mut run.force, vec![[0; 2]; 1_000]);
            run.pull_wide();
            assert_eq!(exact, run.force, "{side}");
        }
    }
}
