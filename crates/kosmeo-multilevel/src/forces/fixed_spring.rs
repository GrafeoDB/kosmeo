//! `multilevel`'s force model, the spring-electrical one of Hu (2005): attraction `d² / K` along edges, repulsion
//! `C K² / d` between every pair by Barnes-Hut, a weak pull towards the centre, and every node moved a common step along
//! its force, the step set by Hu's adaptive cooling. On integers, Q8 positions and Q16 forces, so the same steps run on
//! the GPU and give the same bytes.
//!
//! The natural spring length K is [`SPRING`] layout units, so a position has 4,096 steps of it. Per-run constants (the
//! centre's pull, the first step) are computed once in f64 and quantised; every iteration is integer only. Where the
//! integer form approximates the formulas:
//!
//! - Repulsion is the integer tree's (an 8-bit mantissa per pair, see [`kosmeo_fixed::pair_term`]), a cell opened for a
//!   leaf's nodes together, under a theta of 0.7.
//! - An edge's length is the floor square root, its pull cut towards 0, so both ends get the same one.
//! - The centre is floored to a Q8 unit.
//! - A move's direction comes from the force's 30 leading bits; what a move leaves below a Q8 unit joins the next one.
//!
//! Each node's force saturates at plus or minus 2^50 in Q16, per axis, and positions at the Q8 range. The energy is an
//! exact sum in 128 bits.

use kosmeo_core::Graph;
use kosmeo_core::engine::{LevelJob, LevelState};
use kosmeo_fixed::{Lists, Tree, floor, isqrt, quantise, to_f64};

use super::fixed::{LevelStop, Moved, adjacency, less, listed, mean_edge, plus, reach, vectors};

/// The natural spring length K in layout units.
pub const SPRING: f64 = 16.0;
/// The bit of a job's first constant that marks a spring level; the GPU driver's `kindOf` reads it too.
pub(crate) const SPRING_LEVEL: u32 = 4;
/// A weak pull towards the centre, over the square root of the node count: without it components and nodes without
/// edges drift ever further apart (107 edge lengths for two rings and five lone nodes). Chosen on the lab graphs and
/// clustered 1,000 / 4,000, where it also lowered crossings (199,035 to 194,670) and stress.
const GRAVITY: f64 = 0.3;
/// `C K²`, the repulsion's strength, in Q8, with Hu's C at 0.2.
const REPEL: u32 = 13_107;
/// Theta 0.7 in Q8, the side over the distance at which a cell opens for a leaf's nodes together: as many pairs, and
/// layouts as good, as 0.6 tested per node.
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

/// A spring-electrical run on integers between iterations, in `D` dimensions (2 or 3): Hu's step, last energy and
/// progress count.
#[derive(Debug, Clone)]
pub struct FixedSpring<const D: usize = 2> {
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
    /// Per node, whether it stays where it is (a pinned node); empty when none does.
    fixed: Vec<bool>,
    q: Vec<[i32; D]>,
    force: Vec<[i64; D]>,
    /// Per node, what its moves left below a Q8 unit, in Q16 and from 0 up to one unit; it starts at half a unit, so a
    /// first move rounds to the nearest.
    rest: Vec<[i32; D]>,
    evaluations: u64,
    /// An iteration whose forces are part evaluated, when one is.
    pass: Option<Pass<D>>,
}

/// An iteration between its parts: the tree of the positions at its start, which no part moves, the leaves due, and the
/// pairs summed.
#[derive(Debug, Clone)]
struct Pass<const D: usize> {
    tree: Tree<D>,
    lists: Lists<D>,
    pairs: u64,
}

/// `v` with the leading bit of its largest part at [`LEAD`]: its direction.
fn lead<const D: usize>(v: [i64; D]) -> [i64; D] {
    let bits = v
        .iter()
        .fold(0, |most, x| most | x.unsigned_abs())
        .bit_width();
    if bits > LEAD {
        // Cut towards 0, so opposite forces stay opposite
        #[allow(clippy::cast_possible_wrap, reason = "30 bits")]
        v.map(|x| ((x.unsigned_abs() >> (bits - LEAD)) as i64) * x.signum())
    } else {
        v.map(|x| x << (LEAD - bits))
    }
}

/// The sum of a force's squares.
fn squared<const D: usize>(force: [i64; D]) -> u128 {
    let size = force.map(i64::unsigned_abs);
    if size.iter().fold(0, |most, x| most | x) < 1 << 31 {
        // WASM multiplies 128 bits in software
        return u128::from(size.iter().map(|x| x * x).sum::<u64>());
    }
    size.iter().map(|&x| u128::from(x).pow(2)).sum()
}

impl<const D: usize> FixedSpring<D> {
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
            fixed: Vec::new(),
            q: Vec::new(),
            force: vec![[0; D]; n],
            rest: vec![[1 << 15; D]; n],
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

    /// The same run with the nodes `fixed` marks held where they are: they still push and pull the others, but never move,
    /// and count in neither the energy nor the distance moved.
    #[must_use]
    pub fn fixing(self, fixed: Vec<bool>) -> Self {
        Self { fixed, ..self }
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
    pub fn iterate(&mut self, p: &mut [[f64; D]]) -> Moved {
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
    pub fn iterate_part(&mut self, p: &mut [[f64; D]], nodes: usize) -> (usize, Option<Moved>) {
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
    fn end(&mut self, p: &mut [[f64; D]], pairs: u64) -> Moved {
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
    fn pull(&mut self, p: &[[f64; D]]) {
        let mut centre = [0_i64; D];
        for at in &self.q {
            centre = plus(centre, at.map(i64::from));
        }
        let n = i64::try_from(self.q.len().max(1)).expect("a node count");
        let (centre, gravity) = (centre.map(|x| x.div_euclid(n)), i64::from(self.gravity));
        for (force, at) in self.force.iter_mut().zip(&self.q) {
            *force = std::array::from_fn(|axis| {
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
    fn pull_exact(&mut self, p: &[[f64; D]]) {
        let mut sums = vec![[0.0_f64; D]; p.len()];
        for &[a, b] in &self.edges {
            let (a, b) = (a as usize, b as usize);
            let along = crate::space::sub(&p[b], &p[a]);
            let length = floor(crate::space::length(&along) * 256.0);
            // `along` is in layout units, 2^8 of Q8, and `STIFF` takes 2^4
            let by = length * 16.0;
            let pull = along.map(|x| floor(x.abs() * by).copysign(x));
            for axis in 0..D {
                sums[a][axis] += pull[axis];
                sums[b][axis] -= pull[axis];
            }
        }
        for (force, sum) in self.force.iter_mut().zip(&sums) {
            #[allow(clippy::cast_possible_truncation, reason = "whole numbers below 2^53")]
            let sum = sum.map(|x| x as i64);
            *force = plus(*force, sum);
        }
    }

    /// Adds the edges' pulls to `force`, whatever the positions; each bounded so that a node's sum fits an `i64`.
    fn pull_wide(&mut self) {
        let most = 1 << (62 - self.degree).min(50);
        for &[a, b] in &self.edges {
            let (a, b) = (a as usize, b as usize);
            let along = less(self.q[b].map(i64::from), self.q[a].map(i64::from));
            #[allow(clippy::cast_sign_loss, reason = "a sum of squares, below 2^60")]
            let length = isqrt(along.iter().map(|x| x * x).sum::<i64>() as u64);
            let pull = along.map(|x| (x * i64::from(length) / STIFF).clamp(-most, most));
            self.force[a] = plus(self.force[a], pull);
            self.force[b] = less(self.force[b], pull);
        }
    }

    /// Moves every node that has a force and isn't held by the step along it; the distance in all (Q16 of a Q8 unit) and the energy (Q32).
    fn step(&mut self) -> (u64, u128) {
        let (mut moved, mut energy) = (0_u64, 0_u128);
        #[allow(clippy::cast_possible_wrap, reason = "at most 2^32")]
        let step = self.step as i64;
        for (v, &force) in self.force.iter().enumerate() {
            if force == [0; D] || self.fixed.get(v).is_some_and(|&held| held) {
                continue;
            }
            energy += squared(force);
            moved = moved.saturating_add(self.step);
            let way = lead(force);
            #[allow(clippy::cast_sign_loss, reason = "a sum of squares")]
            let length = i64::from(isqrt(way.iter().map(|x| x * x).sum::<i64>() as u64));
            for axis in 0..D {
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

/// The level starting at `start`, `axes` numbers per node, as a job in the words [`super::fixed::FixedClassic::job`]
/// has, marked by its first constant: each node has mass 1, the one repulsion and the one gravity (Q32), the first wide
/// constant is the step.
fn job_of(
    axes: u32,
    start: Vec<i32>,
    edges: &[[u32; 2]],
    [gravity, adaptive]: [u32; 2],
    step: u64,
    stop: &LevelStop,
) -> LevelJob {
    let n = start.len() / axes as usize;
    let (offsets, neighbours, _) = adjacency(n, edges);
    let degree = offsets.windows(2).map(|at| at[1] - at[0]).max();
    let mut constants = vec![0; 32];
    constants[0] = SPRING_LEVEL | (1 - adaptive) << 3;
    constants[1] = THETA;
    constants[4] = degree.unwrap_or(0).bit_width();
    constants[15..18].copy_from_slice(&[stop.cap, stop.tolerance, stop.unit]);
    for (at, x) in [(18, step), (30, stop.allowance)] {
        #[allow(clippy::cast_possible_truncation, reason = "its two halves")]
        constants[at..at + 2].copy_from_slice(&[x as u32, (x >> 32) as u32]);
    }
    LevelJob {
        axes,
        offsets,
        neighbours,
        pulls: Vec::new(),
        node: vec![[1, REPEL, gravity]; n],
        start,
        constants,
    }
}

impl<const D: usize> FixedSpring<D> {
    /// The level starting at `p`, as a job. A run that holds nodes has none.
    pub fn job(&self, p: &[[f64; D]], stop: &LevelStop) -> LevelJob {
        debug_assert!(!self.under_way() && !self.fixed.contains(&true));
        let by = [self.gravity, u32::from(self.adaptive)];
        job_of(
            if D == 3 { 3 } else { 2 },
            listed(p),
            &self.edges,
            by,
            self.step,
            stop,
        )
    }

    /// Goes on from `state`, a level's that ran elsewhere.
    pub fn resume(&mut self, state: &LevelState) {
        self.force = vectors(&state.force);
        self.rest = vectors(&state.rest);
        self.energy = self.force.iter().map(|&force| squared(force)).sum();
        self.step = state.speed;
        self.progress = u32::try_from(state.efficiency).unwrap_or(0);
    }
}

#[cfg(test)]
impl<const D: usize> FixedSpring<D> {
    /// The run a job describes, built from the job alone, and its stop rule.
    ///
    /// # Panics
    ///
    /// If the job isn't a spring level's of these axes.
    pub fn from_job(job: &LevelJob) -> (Self, LevelStop) {
        assert_eq!(job.axes as usize, D);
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
            force: self.force.as_flattened().to_vec(),
            rest: self.rest.as_flattened().to_vec(),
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
    use crate::forces::fixed::tests::off_course;
    use crate::forces::fixed::{self_check_grid, self_check_hash};

    /// Hu's C.
    const REPULSION: f64 = 0.2;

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

    /// How far off the formulas' way the first move goes from `start` drawn `smaller` times as small, see [`off_course`]:
    /// the size at which an edge pulls about as hard as the rest push, or the test sees only one of them.
    fn first_move_off<const D: usize>(graph: &Graph, start: &[[f64; D]], smaller: f64) -> f64 {
        let start: Vec<[f64; D]> = start.iter().map(|q| q.map(|x| x / smaller)).collect();
        let mut end = start.clone();
        FixedSpring::new(graph, SPRING).iterate(&mut end);
        let n = start.len();
        // In units of K, where attraction is d² and repulsion C / d
        let in_k =
            |p: &[[f64; D]]| -> Vec<[f64; D]> { p.iter().map(|q| q.map(|x| x / SPRING)).collect() };
        let gravity = GRAVITY / (n as f64).sqrt();
        off_course(
            &graph.edges(),
            [&in_k(&start), &in_k(&end)],
            |_, _, d| REPULSION / (d * d),
            |d| d,
            |_| gravity,
        )
    }

    #[test]
    fn the_first_move_follows_the_formulas() {
        let graph = clustered(1_000, 3_000);
        let off = [
            first_move_off(&graph, &scattered(1_000), 8.0),
            first_move_off(&graph, &in_ball(1_000), 2.5),
        ];
        assert!(off.iter().all(|&off| off < 0.04), "{off:?}");
    }

    #[test]
    fn an_iteration_in_parts_is_the_whole_one() {
        let (graph, start) = (clustered(3_000, 9_000), in_ball(3_000));
        let [mut whole, mut parts] = [(); 2].map(|()| FixedSpring::new(&graph, SPRING));
        let (mut p, mut q) = (start.clone(), start);
        for _ in 0..10 {
            let want = whole.iterate(&mut p);
            let (mut summed, before) = (0, q.clone());
            let got = loop {
                let (count, ended) = parts.iterate_part(&mut q, 100);
                summed += count;
                if let Some(ended) = ended {
                    assert!(!parts.under_way(), "the iteration has ended");
                    break ended;
                }
                assert!(parts.under_way(), "one is under way between its parts");
                assert_eq!(q, before, "no node moves before it ends");
            };
            assert_eq!((summed, got), (3_000, want));
            assert_eq!(whole.evaluations(), parts.evaluations());
            assert_eq!(p, q);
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
        assert_eq!(
            [self_check::<2>(), self_check::<3>()],
            [3_936_277_002, 3_892_725_280]
        );
    }

    /// The hash the level ends at.
    fn self_check<const D: usize>() -> u32 {
        let (graph, start) = self_check_grid::<D>();
        let stop = LevelStop {
            cap: 40,
            tolerance: 0,
            unit: 0,
            allowance: u64::MAX,
        };
        // Long enough to overshoot: the step both shrinks and grows
        let job = FixedSpring::<D>::new(&graph, 8.0 * SPRING).job(&start, &stop);
        println!("constants {:?}", job.constants);
        println!("node {:?}", job.node[0]);
        let (mut run, stop) = FixedSpring::<D>::from_job(&job);
        let mut p = start;
        let (mut grew, mut shrank) = (0, 0);
        for _ in 0..stop.cap {
            let before = run.step;
            run.iterate(&mut p);
            grew += u32::from(run.step > before);
            shrank += u32::from(run.step < before);
        }
        assert!(grew > 0 && shrank > 0, "{grew}, {shrank}");
        self_check_hash(&run.q)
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

    /// A random start in a ball with as much room a node as a sphere of one spring length has, on the Q8 grid.
    fn in_ball(n: usize) -> Vec<[f64; 3]> {
        let mut rng = Rng::new(3);
        let radius = SPRING * math::powf(n as f64, 1.0 / 3.0);
        (0..n)
            .map(|_| crate::space::in_ball(&mut rng, radius).map(|x| to_f64(quantise(x))))
            .collect()
    }

    #[test]
    fn a_plane_in_space_is_the_plane() {
        let (graph, mut p) = (clustered(1_000, 3_000), scattered(1_000));
        let mut q: Vec<[f64; 3]> = p.iter().map(|&[x, y]| [x, y, 0.0]).collect();
        let mut plane = FixedSpring::new(&graph, SPRING);
        let mut space = FixedSpring::new(&graph, SPRING);
        for i in 0..50 {
            assert_eq!(plane.iterate(&mut p), space.iterate(&mut q), "{i}");
            assert_eq!(plane.evaluations(), space.evaluations());
        }
        let flat: Vec<[f64; 3]> = p.iter().map(|&[x, y]| [x, y, 0.0]).collect();
        assert_eq!(flat, q);
    }

    #[test]
    fn a_huge_hub_in_space_stays_finite() {
        let (graph, start) = (star(20_000), in_ball(20_001));
        let [a, b] = [(); 2].map(|()| {
            let (mut run, mut p) = (FixedSpring::new(&graph, SPRING), start.clone());
            for _ in 0..40 {
                run.iterate(&mut p);
            }
            p
        });
        let limit = to_f64(kosmeo_fixed::POS_MAX);
        assert!(a.iter().flatten().all(|x| x.abs() < limit));
        assert_eq!(a, b);
    }

    #[test]
    fn a_held_node_stays_and_the_rest_settle() {
        let (graph, start) = (clustered(1_000, 3_000), in_ball(1_000));
        let held: Vec<bool> = (0..1_000).map(|v| v % 10 == 0).collect();
        let mut run = FixedSpring::new(&graph, SPRING).fixing(held.clone());
        let (mut p, mut moved) = (start.clone(), Vec::new());
        for _ in 0..200 {
            let step = run.step;
            let free: u128 = {
                moved.push(run.iterate(&mut p));
                (0..1_000)
                    .filter(|&v| !held[v])
                    .map(|v| squared(run.force[v]))
                    .sum()
            };
            assert_eq!(run.energy, free);
            assert!(moved.last().expect("one").moved_q16 <= (900 * step) >> 8);
        }
        for v in 0..1_000 {
            assert_eq!(p[v] == start[v], held[v], "node {v}");
        }
        // The free ones come to rest around them
        assert!(moved[199].moved_q16 * 20 < moved[0].moved_q16, "{moved:?}");
        // With every node held nothing moves
        let mut all = FixedSpring::new(&graph, SPRING).fixing(vec![true; 1_000]);
        let mut q = start.clone();
        assert_eq!(all.iterate(&mut q).moved_q16, 0);
        assert_eq!(q, start);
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
