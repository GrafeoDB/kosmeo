//! The engine behind the [`Engine`] trait: candidates, levels and iterations with the convergence test, and the
//! result (scaled to the edge length, given room, projected and measured). In `D` dimensions: 2, or 3 for the 3D mode,
//! whose result has no frame and no room growth, nodes as spheres and the 3D measures.

use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::engine::{DRAG_UNSUPPORTED, LevelJob, LevelRun};
use kosmeo_core::geometry::Point;
use kosmeo_core::math;
use kosmeo_core::measure::{crossings, hard_overlaps, measure};
use kosmeo_core::measure3;
use kosmeo_core::output::{LayoutResult, Measures};
use kosmeo_core::pairs::Pairs;
use kosmeo_core::project::{
    MAX_PASSES, OUTLIER_SHARE, fill_frame, fit_scale, frame_turn, missed, pack_components, project,
    project_in_frame, pull_outliers, stretch, turn,
};
use kosmeo_core::rng::Rng;
use kosmeo_core::warm::Warm;
use kosmeo_core::{
    BudgetUse, Engine, Graph, GraphInput, LayoutError, Place, Progress, Result, Shape, Step,
    WorkBudget,
};

use crate::coarsen::{Level, coarsen};
use crate::forces::classic::{ClassicForces, Settings};
use crate::forces::fixed::{FixedClassic, LevelStop};
use crate::forces::fixed_spring::{FixedSpring, SPRING};
use crate::forces::spring::Spring;
use crate::space::{cast, in_ball, length, sub};

/// Each step of the growth for room before the projection.
const ROOM_STEP: f64 = kosmeo_core::options::Tuning::DEFAULT.room_step;
/// The projection moves nodes off edges only up to this many edges.
pub const FULL_PROJECTION: usize = 2000;
/// The most nodes whose spring forces one `step` evaluates: a larger level's iteration spreads over several steps, so
/// `runLayout`'s slices stay short from 9,000 nodes (one finest iteration there took 9 ms in Node); the positions are
/// the same to the bit.
pub(crate) const PART: usize = 2_048;

/// The forces of a preset.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Model {
    /// `classic`'s forces with these settings; each level gets the slow-down for its own node count.
    Classic(Settings),
    /// Spring-electrical.
    Spring,
}

/// Where each candidate starts.
#[derive(Debug, Clone, PartialEq)]
pub enum Begin<const D: usize> {
    /// grafeo-ui's seed spiral on the coarsest level (2D).
    Spiral,
    /// Uniformly at random on the coarsest level, in a square of side sqrt(n) units of the plan (2D).
    Random,
    /// Uniformly at random on the coarsest level, in a ball of radius cbrt(n) edge lengths, as grafeo-ui's 3D layout
    /// starts.
    Ball,
    /// These positions, in output units, on the input graph without coarsening.
    Given(Vec<[f64; D]>),
    /// A warm start (design section 11, 2D), on the input graph without coarsening: placed nodes from their previous
    /// positions, new ones seeded, pinned ones held; the output stays in the caller's coordinates.
    Warm(Warm),
    /// A start from previous positions in space, on the input graph without coarsening: placed nodes start there,
    /// pinned ones stay there, the others start in the ball; the output stays in the caller's coordinates.
    Held(Held<D>),
    /// A given hierarchy, finest first, and positions of its coarsest level's nodes in any unit: the run refines
    /// down from there without coarsening (multilevel `kosmeo`, whose coarsest level the energy engine lays out).
    Coarse {
        /// The levels above the input graph.
        levels: Vec<Level>,
        /// Per node of the last level, its position.
        p: Vec<[f64; D]>,
    },
}

/// Previous positions in space, for [`Begin::Held`].
#[derive(Debug, Clone, PartialEq)]
pub struct Held<const D: usize> {
    /// Per node, its previous position; NaN for a new node.
    pub previous: Vec<[f64; D]>,
    /// Per node, whether it keeps its previous position exactly.
    pub pinned: Vec<bool>,
}

impl<const D: usize> Held<D> {
    /// Whether node `v` has a previous position.
    pub fn placed(&self, v: usize) -> bool {
        !self.previous[v][0].is_nan()
    }
}

/// How a warm or held run maps to the caller's coordinates: internal = (caller - `centre`) `shrink`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Warmed<const D: usize> {
    centre: [f64; D],
    shrink: f64,
    /// The caller's edge length: the mean placed edge, the unit of the move cap.
    length: f64,
}

/// How a run stops: a level is done when the mean move per node in an iteration falls below `tolerance` mean edge
/// lengths, or at its iteration cap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    /// The convergence threshold, in edge lengths per node per iteration.
    pub tolerance: f64,
    /// Iterations per level at most.
    pub cap: u32,
    /// Node updates per level at most, if limited: a level of n nodes stops after `work / n` iterations, but no
    /// sooner than `floor`.
    pub work: Option<(u64, u32)>,
}

impl Stop {
    /// The iteration cap of a level of `n` nodes.
    pub fn cap_of(&self, n: usize) -> u32 {
        self.work.map_or(self.cap, |(work, floor)| {
            let share = u32::try_from(work / n.max(1) as u64).unwrap_or(u32::MAX);
            self.cap.min(share.max(floor))
        })
    }
}

/// What a run draws.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan<const D: usize> {
    /// The forces.
    pub model: Model,
    /// The start.
    pub begin: Begin<D>,
    /// Coarsening stops at this many nodes.
    pub coarsest: usize,
    /// Runs from different coarsenings; the one with the fewest crossings is kept.
    pub candidates: u32,
    /// When a level is done.
    pub stop: Stop,
    /// Internal length of one `edge_length`, for graphs without edges, and of a given start's mean edge length.
    pub unit: f64,
    /// The settings that shape a layout in space (unused in the plane).
    pub space: Space,
    /// The work the whole run may do, every candidate's together; `Auto` is [`crate::AUTO_UNITS`].
    pub budget: WorkBudget,
}

/// The settings of a layout in space, each today's value by default: set from grafeo-ui's layout and the ladder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Space {
    /// The ball start's radius in edge lengths, times the cube root of the node count (grafeo-ui's 1).
    pub ball: f64,
    /// The room growth's step: each scale tried is the last over this.
    pub room_step: f64,
    /// The share of nodes whose spheres may still clash for a scale to count as room.
    pub room_share: f64,
    /// How far past touching the sphere projection moves two spheres apart, as a share of their radii summed, so the
    /// strict overlap test passes after rounding.
    pub sphere_gap: f64,
    /// The sphere projection's passes at most.
    pub sphere_passes: u32,
    /// On the finest level, one pass of the sphere projection every this many iterations (0: none), as grafeo-ui's
    /// layout separates spheres every tick: overlaps are cleared while the layout still moves.
    pub collide_every: u32,
}

impl Default for Space {
    fn default() -> Self {
        Self {
            ball: 1.0,
            room_step: ROOM_STEP,
            room_share: 0.01,
            sphere_gap: 0.01,
            sphere_passes: MAX_PASSES,
            collide_every: 0,
        }
    }
}

/// The forces of a level in progress.
#[derive(Debug, Clone)]
enum Forces<const D: usize> {
    Classic(ClassicForces<D>),
    /// `classic` on integers, in 2D.
    Fixed(FixedClassic),
    Spring(Spring<D>),
    /// The spring-electrical ones on integers, in 2D.
    FixedSpring(FixedSpring),
}

/// How `result()` finishes a run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finish {
    /// With the projection, how far the layout may grow for room, in multiples of its length.
    pub project: Option<f64>,
    /// The candidate checks the room check, the projection and the measures may spend.
    pub result_budget: u64,
    /// The stage the layout will be fitted to, in drawn units, if any.
    pub frame: Option<[f64; 2]>,
    /// With a frame, the push's cap in radii, if it pushes at all.
    pub push_cap: Option<f64>,
    /// Whether the full measures are taken.
    pub measures: bool,
    /// The gap in edge lengths at which the smaller components are packed near the main body; `None` leaves them
    /// where the forces put them.
    pub pack: Option<f64>,
    /// The engine constants (`place: "new"`'s reach and the drag's region and cap).
    pub tuning: kosmeo_core::options::Tuning,
}

/// A force layout in progress, in `D` dimensions.
#[derive(Debug)]
pub struct Run<const D: usize> {
    plan: Plan<D>,
    /// The engine constants the caller tuned.
    tuning: kosmeo_core::options::Tuning,
    /// The input graph and the coarser levels above it, finest first.
    graph: Graph,
    levels: Vec<Level>,
    /// The level being laid out: 0 is the input graph, `levels.len()` the coarsest.
    level: usize,
    /// Per input node, its node on the current level.
    ancestor: Vec<u32>,
    /// On a coarse level, the level's edges with the input edges each stands for, built when a frame first asks.
    framing: std::cell::OnceCell<Vec<([u32; 2], u32)>>,
    p: Vec<[f64; D]>,
    forces: Forces<D>,
    edge_length: f64,
    boxes: Boxes,
    /// With the projection, how far the layout may grow for room, in multiples of its length.
    project: Option<f64>,
    /// The candidate checks `result()` may spend on the room check, the projection and the measures.
    result_budget: u64,
    /// The stage the layout will be fitted to, in drawn units, if the caller gave it.
    frame: Option<[f64; 2]>,
    /// With a frame, the push's cap in radii, if it pushes at all.
    push_cap: Option<f64>,
    /// Whether `result()` takes the full measures.
    measures: bool,
    rng: Rng,
    iterations: u32,
    /// The iterations of every level and candidate so far.
    total_iterations: u32,
    /// Candidates still to run after this one, and the best finished so far with its crossings and nodes on edges.
    left: u32,
    best: Option<((u32, u32), Vec<[f64; D]>, Option<Turned>)>,
    /// With a frame, in the plane and not warm: the turn onto the frame's long side, fixed once on the finest level so
    /// its frames and the result turn alike (see [`Turned`]).
    turned: Option<Turned>,
    /// The result, once the run is done: the done frame is its positions, and `result()` builds it once.
    finished: std::cell::OnceCell<LayoutResult>,
    /// A run ended by [`Engine::finish`]: the share of its work it ran.
    stopped: Option<f32>,
    ran: u64,
    done: bool,
    energy: f64,
    /// The budget in units, for every candidate together.
    budget: u64,
    /// Units spent so far, by every candidate, and by this one.
    spent: u64,
    spent_here: u64,
    /// This candidate's share of the budget: what was left when it began, over the candidates still to run.
    share: u64,
    /// What the current level may spend, planned at its start, and what it has spent.
    allowance: u64,
    spent_level: u64,
    /// The units of the last iteration of the current level (0 before its first).
    last: u64,
    /// Per level (0 the finest), its iterations as planned: run on the finished levels, estimated on the current one
    /// and the finer ones. For `expected_iterations`.
    limits: Vec<u32>,
    /// The iterations of the candidates before this one.
    before: u32,
    /// This candidate's progress denominator: its units as currently estimated, never falling; and the finished
    /// candidates' denominators, summed.
    estimate: u64,
    estimated: u64,
    /// The fraction shown so far, never falling.
    shown: f32,
    /// Whether the budget ended a level before convergence or its cap.
    cut: bool,
    /// The positions as `positions()` hands them out, built when first asked for after a step: a caller that steps
    /// one iteration at a time but draws once a frame doesn't pay for every iteration's mapping and packing.
    flat: std::cell::OnceCell<Vec<f32>>,
    /// For a warm or held run, its mapping to the caller's coordinates.
    warmed: Option<Warmed<D>>,
    /// The nodes that move, for the convergence test of a warm run (pinned ones don't).
    free: usize,
    /// The connected components, the main body first, when there are several and they are packed: packed near the
    /// main body, `pack_gap` edge lengths out.
    parts: Vec<Vec<usize>>,
    pack_gap: f64,
    /// Per input edge, its ends and weight, when the input has weights.
    weighted: Option<Vec<([u32; 2], f64)>>,
    /// With `place: "new"`, per node where it is shown until the run is done, in the caller's coordinates: a new node
    /// at its origin ([`Warm::origins`]).
    origins: Option<Vec<Point>>,
    /// A live drag: per node, where the caller holds it, or pinned it by a drag, in the coordinates it draws; empty
    /// until the first drag.
    targets: Vec<Option<[f64; D]>>,
    /// After done, the local relax a drag or an unpin reopened.
    reopen: Option<Reopen<D>>,
    /// The finished run's own mean edge length, internal: the scale every reopen relaxes at.
    done_unit: Option<f64>,
    /// While the current level is handed out ([`Engine::take_level`]): the run as the level started.
    taken: Option<Taken<D>>,
}

/// What a level handed out may change before it comes back: the run as it was when the level started.
#[derive(Debug, Clone)]
struct Taken<const D: usize> {
    p: Vec<[f64; D]>,
    total_iterations: u32,
    ran: u64,
    spent: u64,
    spent_here: u64,
    estimate: u64,
}

/// A relax reopened after done around the nodes dragged or unpinned since (T4): those within [`DRAG_HOPS`] hops move,
/// less with each hop, the rest stay exactly where they were drawn.
#[derive(Debug, Clone)]
struct Reopen<const D: usize> {
    /// Every node where it was drawn when the relax began, in the caller's coordinates; the fixed ones stay there.
    base: Vec<[f64; D]>,
    /// internal = (caller - `centre`) `shrink`.
    centre: [f64; D],
    shrink: f64,
    /// Per node, the share of its step it takes: 0 for the fixed ones.
    share: Vec<f64>,
    /// The nodes dragged or unpinned since done, which the region is measured from.
    sources: Vec<u32>,
    /// The nodes that move, and the iterations since the last drag or release.
    moving: usize,
    iterations: u32,
}

/// A drag's defaults (`tuning`'s `dragHops`, `dragRegion` and `dragCap`): the nodes 3 hops from a dragged node move,
/// taking 1, 2/3 and 1/3 of their step; the region holds whole rings while it stays within 1,000 nodes (the first ring
/// always); a drag or an unpin after done runs at most 100 iterations, ending sooner once the region's mean move falls
/// below [`crate::CLASSIC_TOLERANCE`] (as `place: "new"`'s relax).
pub use kosmeo_core::options::{DRAG_CAP, DRAG_HOPS, DRAG_REGION};

/// The turn a framed run's result makes onto the frame's long side, fixed on the finest level: at its first iteration
/// when the run has coarser levels (their work has set the shape), else once the level has run half its plan or
/// [`TURN_BY`] iterations, whichever is fewer. The frames ease into it over `over` iterations from `from`, so the last
/// frames and the result turn alike.
#[derive(Debug, Clone, Copy)]
struct Turned {
    angle: f64,
    from: u32,
    over: u32,
}

/// The share of its plan a single-level run runs before its turn is fixed, and the share its frames ease over; each
/// at most a count of iterations, as a level that converges ends well inside its plan (`multilevel` at 1,000 nodes ran
/// 74 of 500).
const TURN_AT: u32 = 2;
const TURN_BY: u32 = 32;
const EASE_OVER: u32 = 4;
const EASE_BY: u32 = 16;

#[allow(
    clippy::cast_possible_truncation,
    reason = "positions and measures are reported in f32; layouts stay far inside its range"
)]
fn narrow(value: f64) -> f32 {
    value as f32
}

/// The mean edge length of `p` on `graph`, if it has edges of any length.
fn mean_edge<const D: usize>(graph: &Graph, p: &[[f64; D]]) -> Option<f64> {
    let (mut sum, mut count) = (0.0, 0);
    for v in 0..graph.node_count() {
        for &u in graph.neighbours(v).iter().filter(|&&u| u as usize > v) {
            sum += length(&sub(&p[v], &p[u as usize]));
            count += 1;
        }
    }
    (sum > 0.0).then(|| sum / f64::from(count))
}

/// The most children of one parent that start on its spot: `classic`'s pairs, whose bytes this keeps; more are spread out.
const SPREAD_FROM: u32 = 2;

/// The `i`th of `count` spots spread evenly over a disc (or a ball in space) whose area (or volume) grows with
/// `count`, half an edge `unit` between neighbours: Vogel's sunflower, and its Fibonacci-sphere form in space.
fn sunflower<const D: usize>(i: u32, count: u32, unit: f64) -> [f64; D] {
    const GOLDEN: f64 = 2.399_963_229_728_653;
    let at = f64::from(i) + 0.5;
    let turn = GOLDEN * f64::from(i);
    let mut spot = [0.0; D];
    if D == 2 {
        let r = 0.5 * unit * at.sqrt();
        spot[0] = r * math::cos(turn);
        spot[1] = r * math::sin(turn);
    } else {
        let r = 0.5 * unit * math::powf(at, 1.0 / 3.0);
        let z = 1.0 - 2.0 * at / f64::from(count);
        let ring = (1.0 - z * z).sqrt();
        spot[0] = r * ring * math::cos(turn);
        spot[1] = r * ring * math::sin(turn);
        spot[2] = r * z;
    }
    spot
}

/// The radius of a ball start of `count` nodes, `unit` the edge length: `ball` L cbrt(n), grafeo-ui's at 1.
fn ball_radius(unit: f64, ball: f64, count: usize) -> f64 {
    ball * unit * math::powf(count as f64, 1.0 / 3.0)
}

/// `p` about its mean, times `scale`.
fn centred<const D: usize>(p: &[[f64; D]], scale: f64) -> Vec<[f64; D]> {
    let count = p.len().max(1) as f64;
    let centre: [f64; D] =
        std::array::from_fn(|axis| p.iter().map(|q| q[axis]).sum::<f64>() / count);
    p.iter()
        .map(|q| std::array::from_fn(|axis| (q[axis] - centre[axis]) * scale))
        .collect()
}

impl<const D: usize> Run<D> {
    /// A run of `plan` over `input`, seeded with `seed`.
    pub fn new(
        input: &GraphInput,
        plan: Plan<D>,
        edge_length: f64,
        finish: Finish,
        seed: u64,
    ) -> Self {
        let graph = Graph::new(input);
        let n = graph.node_count();
        let mut parts = graph.components();
        // Without edges every node is a part of its own, and packing them would pull them all onto one ring
        if parts.len() < 2 || input.edges.is_empty() || finish.pack.is_none() {
            parts.clear();
        }
        let plan_budget = plan.budget;
        let mut run = Self {
            left: plan.candidates.max(1) - 1,
            plan,
            graph,
            levels: Vec::new(),
            level: 0,
            ancestor: Vec::new(),
            framing: std::cell::OnceCell::new(),
            p: Vec::new(),
            forces: Forces::Spring(Spring::new(0, 0.0)),
            edge_length,
            boxes: Boxes::new(input, &finish.tuning),
            project: finish.project,
            result_budget: finish.result_budget,
            frame: finish.frame,
            push_cap: finish.push_cap,
            measures: finish.measures,
            rng: Rng::new(seed),
            iterations: 0,
            total_iterations: 0,
            best: None,
            turned: None,
            finished: std::cell::OnceCell::new(),
            stopped: None,
            ran: 0,
            // Under two nodes, or without edges, there are no forces to balance: the start is the result
            done: n < 2 || input.edges.is_empty(),
            energy: 0.0,
            budget: match plan_budget {
                WorkBudget::Auto => kosmeo_core::options::AUTO_UNITS,
                WorkBudget::Units(units) => units,
            },
            spent: 0,
            spent_here: 0,
            share: 0,
            allowance: 0,
            spent_level: 0,
            last: 0,
            limits: Vec::new(),
            before: 0,
            estimate: 0,
            estimated: 0,
            shown: 0.0,
            cut: false,
            flat: std::cell::OnceCell::new(),
            warmed: None,
            free: n,
            parts,
            pack_gap: finish.pack.unwrap_or(0.0),
            tuning: finish.tuning,
            weighted: input.edge_weights.as_ref().map(|weight| {
                input
                    .edges
                    .iter()
                    .copied()
                    .zip(weight.iter().map(|&w| f64::from(w)))
                    .collect()
            }),
            origins: None,
            targets: Vec::new(),
            reopen: None,
            done_unit: None,
            taken: None,
        };
        run.begin();
        run
    }

    /// Starts a candidate: the levels, the start on the coarsest, and its forces.
    fn begin(&mut self) {
        let start = match &mut self.plan.begin {
            Begin::Given(p) => {
                // Centred, and read up to scale: their mean edge length becomes the plan's unit
                self.levels = Vec::new();
                let unit = mean_edge(&self.graph, p).unwrap_or(self.edge_length);
                centred(p, self.plan.unit / unit)
            }
            Begin::Coarse { levels, p } => {
                // Centred, and read up to scale: the coarsest level's mean edge length becomes the plan's unit
                // Moved out on the last start (the coarse path has one); a restart needs them again
                self.levels = if self.left == 0 {
                    std::mem::take(levels)
                } else {
                    levels.clone()
                };
                let coarsest = self.levels.last().map_or(&self.graph, |level| &level.graph);
                let shrink = mean_edge(coarsest, p).map_or(1.0, |unit| self.plan.unit / unit);
                centred(p, shrink)
            }
            Begin::Warm(warm) => {
                self.levels = Vec::new();
                let length = warm.length(&self.graph).unwrap_or(self.edge_length);
                let start = warm.start(&self.graph, &self.boxes.radius, length);
                let placed: Vec<Point> = (0..start.len())
                    .filter(|&v| warm.placed(v))
                    .map(|v| start[v])
                    .collect();
                let count = placed.len() as f64;
                let centre = placed.iter().fold([0.0; 2], |sum, q| {
                    [sum[0] + q[0] / count, sum[1] + q[1] / count]
                });
                let shrink = self.plan.unit / length;
                self.free = warm.pinned.iter().filter(|&&pin| !pin).count().max(1);
                self.warmed = Some(Warmed {
                    centre: cast(&centre),
                    shrink,
                    length,
                });
                if warm.place == Place::New {
                    self.origins = Some(warm.origins(&self.graph, &start));
                }
                start
                    .iter()
                    .map(|q| cast(&[(q[0] - centre[0]) * shrink, (q[1] - centre[1]) * shrink]))
                    .collect()
            }
            Begin::Held(held) => {
                self.levels = Vec::new();
                let n = held.previous.len();
                let placed: Vec<usize> = (0..n).filter(|&v| held.placed(v)).collect();
                let count = placed.len().max(1) as f64;
                let mut centre = [0.0; D];
                for &v in &placed {
                    for axis in 0..D {
                        centre[axis] += held.previous[v][axis] / count;
                    }
                }
                // The caller's edge length is the unit: grafeo-ui passes its L, and the pins are in its units
                let shrink = self.plan.unit / self.edge_length;
                self.free = held.pinned.iter().filter(|&&pin| !pin).count().max(1);
                self.warmed = Some(Warmed {
                    centre,
                    shrink,
                    length: self.edge_length,
                });
                let radius = ball_radius(self.plan.unit, self.plan.space.ball, n);
                (0..n)
                    .map(|v| {
                        if held.placed(v) {
                            std::array::from_fn(|axis| {
                                (held.previous[v][axis] - centre[axis]) * shrink
                            })
                        } else {
                            in_ball(&mut self.rng, radius)
                        }
                    })
                    .collect()
            }
            begin => {
                let begin = begin.clone();
                // A run done at create has nothing to coarsen: its start is its result
                self.levels = if self.done {
                    Vec::new()
                } else {
                    coarsen(
                        &self.graph,
                        self.plan.coarsest,
                        self.tuning.shrink,
                        &mut self.rng,
                    )
                };
                let count = self
                    .levels
                    .last()
                    .map_or(self.graph.node_count(), |level| level.graph.node_count());
                match begin {
                    Begin::Spiral => crate::spiral(count).iter().map(cast).collect(),
                    Begin::Ball => {
                        let radius = ball_radius(self.plan.unit, self.plan.space.ball, count);
                        (0..count).map(|_| in_ball(&mut self.rng, radius)).collect()
                    }
                    // The seed spiral in place of a random start, at classic's spacing in the plan's unit
                    _ if self.done => {
                        let spacing = self.plan.unit / crate::CLASSIC_UNIT;
                        crate::spiral(count)
                            .iter()
                            .map(|q| cast(&[q[0] * spacing, q[1] * spacing]))
                            .collect()
                    }
                    _ => {
                        let k = self.plan.unit / crate::MULTILEVEL_UNIT;
                        let side = k * (count as f64).sqrt();
                        (0..count)
                            .map(|_| std::array::from_fn(|_| side * (self.rng.next_f64() - 0.5)))
                            .collect()
                    }
                }
            }
        };
        self.p = start;
        self.level = self.levels.len();
        self.turned = None;
        let first = if self.settled() {
            crate::GIVEN_STEP
        } else {
            crate::COARSEST_STEP
        };
        self.forces = self.forces_at(first);
        self.iterations = 0;
        self.trace();
        // Each candidate gets an equal share of what is left when it starts
        self.share = self.budget.saturating_sub(self.spent) / u64::from(self.left + 1);
        self.spent_here = 0;
        self.estimated = self.estimated.saturating_add(self.estimate);
        self.estimate = 0;
        self.before = self.total_iterations;
        self.limits = vec![0; self.levels.len() + 1];
        self.replan();
        self.update_progress();
    }

    /// The iteration cap of level `l` from [`Stop`]: what the level gets when the budget doesn't bind.
    fn full(&self, l: usize) -> u32 {
        // A cap of 0 runs one iteration, as it always has
        self.plan.stop.cap_of(self.graph_at(l).node_count()).max(1)
    }

    /// Units one iteration of level `l` is expected to cost: the current level's last iteration once it has run one,
    /// else [`UNSEEN`] per node and edge.
    fn cost(&self, l: usize) -> u64 {
        if l == self.level && self.last > 0 {
            return self.last;
        }
        let graph = self.graph_at(l);
        ((graph.node_count() + graph.edge_count()) as u64)
            .saturating_mul(UNSEEN)
            .max(1)
    }

    /// Plans the current level with what is left of this candidate's share, coarse levels first: the finer levels
    /// keep their part of [`fit`]'s plan at their expected cost, and the current level may spend the rest.
    fn replan(&mut self) {
        self.last = 0;
        self.spent_level = 0;
        let left = self.share.saturating_sub(self.spent_here);
        let order: Vec<usize> = (0..=self.level).rev().collect();
        let full: Vec<u32> = order.iter().map(|&l| self.full(l)).collect();
        let cost: Vec<u64> = order.iter().map(|&l| self.cost(l)).collect();
        let fitted = fit(&full, &cost, left);
        let finer: u64 = fitted
            .iter()
            .zip(&cost)
            .skip(1)
            .map(|(&i, &c)| u64::from(i).saturating_mul(c))
            .sum();
        self.allowance = left.saturating_sub(finer);
        for (&l, &iterations) in order.iter().zip(&fitted) {
            self.limits[l] = iterations;
        }
        self.limits[self.level] = self.expected_here();
    }

    /// The iterations the current level is expected to run: what its allowance pays for at its expected cost, up to
    /// its cap.
    fn expected_here(&self) -> u32 {
        let paid = self.allowance.saturating_sub(self.spent_level) / self.cost(self.level);
        let more = u32::try_from(paid).unwrap_or(u32::MAX);
        self.iterations
            .saturating_add(more)
            .min(self.full(self.level))
    }

    /// The progress after a change: this candidate's denominator is its share, or less when its plan is expected to
    /// spend less, and never falls; the fraction never falls either.
    fn update_progress(&mut self) {
        if self.done {
            self.shown = 1.0;
            return;
        }
        let here = self.cost(self.level).saturating_mul(u64::from(
            self.full(self.level).saturating_sub(self.iterations),
        ));
        let ahead = self.allowance.saturating_sub(self.spent_level).min(here)
            + (0..self.level)
                .map(|l| u64::from(self.limits[l]).saturating_mul(self.cost(l)))
                .sum::<u64>();
        self.limits[self.level] = self.expected_here();
        let estimate = self.share.min(self.spent_here.saturating_add(ahead));
        self.estimate = self.estimate.max(estimate).max(self.spent_here);
        let candidates = self.plan.candidates.max(1);
        #[allow(clippy::cast_precision_loss, reason = "a share from 0 to 1")]
        let within = if self.estimate == 0 {
            0.0
        } else {
            self.spent_here as f64 / self.estimate as f64
        };
        let index = candidates - 1 - self.left;
        #[allow(clippy::cast_possible_truncation, reason = "a share from 0 to 1")]
        let fraction = ((f64::from(index) + within) / f64::from(candidates)) as f32;
        // Below 1 until done: f32 rounding must not report a run done early
        self.shown = self.shown.max(fraction.min(0.999_999));
    }

    fn graph_at(&self, level: usize) -> &Graph {
        if level == 0 {
            &self.graph
        } else {
            &self.levels[level - 1].graph
        }
    }

    /// Whether the run starts from a layout that has settled: given positions, a warm start, or previous positions
    /// for every node in space.
    fn settled(&self) -> bool {
        match &self.plan.begin {
            Begin::Given(_) | Begin::Warm(_) | Begin::Coarse { .. } => true,
            Begin::Held(held) => (0..held.previous.len()).all(|v| held.placed(v)),
            _ => false,
        }
    }

    /// The pinned nodes of a warm or held run.
    fn pinned(&self) -> Option<&Vec<bool>> {
        match &self.plan.begin {
            Begin::Warm(warm) => Some(&warm.pinned),
            Begin::Held(held) => Some(&held.pinned),
            _ => None,
        }
    }

    /// Fresh forces for the current level; a spring run starts with `step`, and from a settled start only cools.
    fn forces_at(&self, step: f64) -> Forces<D> {
        let graph = self.graph_at(self.level);
        match self.plan.model {
            Model::Classic(settings) => {
                let weight = self.weighted.as_deref().map(|w| self.level_weights(w));
                let settings = Settings {
                    slow_down: Settings::inferred(graph.node_count()).slow_down,
                    ..settings
                };
                if D == 2 {
                    let forces = FixedClassic::new(graph, weight.as_deref(), settings);
                    return Forces::Fixed(match self.pinned() {
                        Some(pinned) if self.origins.is_some() => {
                            forces.fixing(pinned.clone()).walking_moving()
                        }
                        Some(pinned) => forces.fixing(pinned.clone()),
                        None => forces,
                    });
                }
                let forces = ClassicForces::new(graph, weight.as_deref(), settings);
                Forces::Classic(match self.pinned() {
                    Some(pinned) => forces.fixing(pinned.clone()),
                    None => forces,
                })
            }
            Model::Spring if D == 2 => {
                let step = step * SPRING;
                Forces::FixedSpring(if self.settled() {
                    FixedSpring::cooling(graph, step)
                } else {
                    FixedSpring::new(graph, step)
                })
            }
            Model::Spring => {
                let spring = if self.settled() {
                    Spring::cooling(graph.node_count(), step)
                } else {
                    Spring::new(graph.node_count(), step)
                };
                Forces::Spring(match &self.plan.begin {
                    Begin::Held(held) => spring.fixing(held.pinned.clone()),
                    _ => spring,
                })
            }
        }
    }

    /// Per edge of the current level's graph (`Graph::edges`), the mean weight of the input edges it stands for:
    /// parallel and reversed edges merge, a coarse edge is every input edge between its two merged nodes, and loops
    /// drop out. All weights 1 is the same run as no weights.
    fn level_weights(&self, weighted: &[([u32; 2], f64)]) -> Vec<f64> {
        let edges = self.graph_at(self.level).edges();
        let mut sum = vec![(0.0, 0.0); edges.len()];
        let up = |v: u32| {
            self.levels[..self.level]
                .iter()
                .fold(v, |at, level| level.parent[at as usize])
        };
        for &([a, b], w) in weighted {
            let (a, b) = (up(a), up(b));
            if a == b {
                continue;
            }
            let e = edges
                .binary_search(&[a.min(b), a.max(b)])
                .expect("every edge of a level comes from an input edge");
            sum[e].0 += w;
            sum[e].1 += 1.0;
        }
        sum.iter().map(|&(total, count)| total / count).collect()
    }

    /// Recomputes each input node's node on the current level.
    fn trace(&mut self) {
        self.ancestor = (0..self.graph.node_count())
            .map(|v| {
                self.levels[..self.level]
                    .iter()
                    .fold(index(v), |at, level| level.parent[at as usize])
            })
            .collect();
        self.framing = std::cell::OnceCell::new();
    }

    /// The input edges counted per pair of their ends' nodes on the current level.
    fn framing(&self) -> Vec<([u32; 2], u32)> {
        let n = self.graph.node_count();
        let mut pairs: Vec<[u32; 2]> = Vec::new();
        for v in 0..n {
            for &u in self.graph.neighbours(v).iter().filter(|&&u| u as usize > v) {
                let (a, b) = (self.ancestor[v], self.ancestor[u as usize]);
                pairs.push([a.min(b), a.max(b)]);
            }
        }
        pairs.sort_unstable();
        let mut links: Vec<([u32; 2], u32)> = Vec::new();
        for pair in pairs {
            match links.last_mut() {
                Some((last, count)) if *last == pair => *count += 1,
                _ => links.push((pair, 1)),
            }
        }
        links
    }

    /// One iteration on the current level, then the convergence test; a level the plan gives no iterations ends
    /// without one. A spring level past [`PART`] nodes runs its iteration in parts, one per call. Returns the nodes
    /// whose forces it evaluated (a whole level's count for an iteration in one, or none run).
    fn iterate(&mut self) -> usize {
        let n = self.p.len();
        if self.reopen.is_some() {
            self.iterate_reopen();
            return n;
        }
        let under_way = match &self.forces {
            Forces::Spring(spring) => spring.under_way(),
            Forces::FixedSpring(spring) => spring.under_way(),
            _ => false,
        };
        if !under_way {
            // The allowance is checked between iterations: a level overshoots it by at most the iteration that
            // crossed it
            if self.spent_level >= self.allowance {
                self.cut = true;
                self.finish_level();
                self.update_progress();
                return n;
            }
            // In space, the spheres pushed apart before the forces' step, every `collide_every` iterations
            let every = self.plan.space.collide_every;
            if D == 3 && self.level == 0 && every > 0 && self.iterations.is_multiple_of(every) {
                self.collide();
            }
            if D == 2 && !self.targets.is_empty() {
                self.hold();
            }
        }
        let graph = if self.level == 0 {
            &self.graph
        } else {
            &self.levels[self.level - 1].graph
        };
        let mut exact = None;
        let (evaluated, moved, energy, cost) = match &mut self.forces {
            // Known when compiled, so the 2D run carries none of the f64 loop
            Forces::Classic(_) | Forces::Spring(_) if D == 2 => {
                unreachable!("2D runs on integers")
            }
            Forces::Classic(forces) => {
                let (moved, energy) = forces.iterate(&mut self.p);
                (n, moved, energy, forces.evaluations())
            }
            Forces::Fixed(forces) => {
                let moved = in_plane(&mut self.p, |p| forces.iterate(p));
                exact = Some(moved);
                (
                    n,
                    0.0,
                    moved.energy_q16 as f64 / 65_536.0,
                    forces.evaluations(),
                )
            }
            Forces::Spring(spring) => match spring.iterate_part(&mut self.p, graph, PART) {
                (evaluated, Some((moved, energy))) => {
                    (evaluated, moved, energy, spring.evaluations())
                }
                (evaluated, None) => return evaluated,
            },
            Forces::FixedSpring(spring) => {
                let (evaluated, ended) = in_plane(&mut self.p, |p| spring.iterate_part(p, PART));
                let Some(moved) = ended else {
                    return evaluated;
                };
                exact = Some(moved);
                let energy = moved.energy_q16 as f64 / 65_536.0;
                (evaluated, 0.0, energy, spring.evaluations())
            }
        };
        self.energy = energy;
        self.tally(cost);
        // A warm run's pinned nodes don't move, so the mean is over the ones that do
        let free = if self.warmed.is_some() { self.free } else { n };
        let settled = if let Some(moved) = exact {
            self.level_stop().settled(&moved, free)
        } else {
            let length = mean_edge(self.graph_at(self.level), &self.p).unwrap_or(self.plan.unit);
            moved / free as f64 / length < self.plan.stop.tolerance
        };
        self.end_iteration(settled);
        evaluated
    }

    /// Counts an iteration of the current level that took `cost` units.
    fn tally(&mut self, cost: u64) {
        self.iterations += 1;
        self.total_iterations = self.total_iterations.saturating_add(1);
        self.ran += self.p.len() as u64;
        self.spent = self.spent.saturating_add(cost);
        self.spent_here = self.spent_here.saturating_add(cost);
        self.spent_level = self.spent_level.saturating_add(cost);
        self.last = cost;
    }

    /// After an iteration: ends the level if it `settled` or is at its cap.
    fn end_iteration(&mut self, settled: bool) {
        if settled || self.iterations >= self.full(self.level) {
            self.finish_level();
        }
        self.update_progress();
    }

    /// The current level's stop rule, on integers.
    fn level_stop(&self) -> LevelStop {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a small positive tolerance"
        )]
        let tolerance = (self.plan.stop.tolerance * 65_536.0).round().max(0.0) as u32;
        LevelStop {
            cap: self.full(self.level),
            tolerance,
            unit: kosmeo_fixed::quantise(self.plan.unit).unsigned_abs(),
            allowance: self.allowance,
        }
    }

    /// Puts a handed-out level's counts back to its start.
    fn rewind(&mut self) {
        if let Some(taken) = &self.taken {
            self.total_iterations = taken.total_iterations;
            self.ran = taken.ran;
            self.spent = taken.spent;
            self.spent_here = taken.spent_here;
            self.estimate = taken.estimate;
            self.iterations = 0;
            self.spent_level = 0;
            self.last = 0;
        }
    }

    /// Starts a handed-out level again here.
    fn put_back(&mut self) {
        self.rewind();
        if let Some(taken) = self.taken.take() {
            self.p = taken.p;
            self.flat = std::cell::OnceCell::new();
        }
    }

    /// Counts the iterations a handed-out level has run, as they would have been counted here one by one, short of
    /// what follows the last.
    fn replay(&mut self, costs: &[u64]) {
        self.rewind();
        for (i, &cost) in costs.iter().enumerate() {
            if i > 0 {
                self.update_progress();
            }
            self.tally(cost);
        }
    }

    /// Positions that came back from elsewhere, as the run has them.
    fn land(&mut self, positions: &[[i32; 2]]) {
        self.p = positions
            .iter()
            .map(|q| cast(&q.map(kosmeo_fixed::to_f64)))
            .collect();
        self.flat = std::cell::OnceCell::new();
    }

    /// One iteration of a reopened relax: the region moves, the rest is fixed; it ends at [`DRAG_CAP`] iterations or
    /// once the region's mean move falls below the tolerance. Its units count into the budget's spent and planned.
    fn iterate_reopen(&mut self) {
        let Some(reopen) = &mut self.reopen else {
            return;
        };
        // Only 2D `classic` reopens
        let Forces::Fixed(forces) = &mut self.forces else {
            return;
        };
        let moved = in_plane(&mut self.p, |p| forces.iterate(p));
        let cost = forces.evaluations();
        self.energy = moved.energy_q16 as f64 / 65_536.0;
        let moved = moved.moved_q16 as f64 / 65_536.0;
        self.total_iterations = self.total_iterations.saturating_add(1);
        self.ran += self.p.len() as u64;
        self.spent = self.spent.saturating_add(cost);
        self.estimated = self.estimated.saturating_add(cost);
        reopen.iterations += 1;
        let unit = self.done_unit.unwrap_or(self.plan.unit);
        if moved / reopen.moving.max(1) as f64 / unit < self.plan.stop.tolerance
            || reopen.iterations >= self.tuning.drag_cap
        {
            self.done = true;
        }
        self.finished = std::cell::OnceCell::new();
    }

    /// The node a drag or release names, if this run drags.
    fn dragged(&self, node: u32) -> Result<usize> {
        if D != 2 || !matches!(self.plan.model, Model::Classic(_)) {
            return Err(DRAG_UNSUPPORTED);
        }
        if node as usize >= self.graph.node_count() {
            return Err(LayoutError::OptionOutOfRange {
                option: "node",
                value: f64::from(node),
                range: "a node index below the node count",
            });
        }
        Ok(node as usize)
    }

    /// The positions as drawn now, in the caller's coordinates.
    fn drawn(&self) -> Vec<[f64; D]> {
        self.positions()
            .as_chunks::<D>()
            .0
            .iter()
            .map(|q| q.map(f64::from))
            .collect()
    }

    /// After done: reopens the relax around `v` from `base`, the layout as drawn before the drag or release. A node
    /// already dragged in this relax, while it runs, only moves its target and gets a fresh [`DRAG_CAP`]; a new one,
    /// or any drag once the relax is done, re-bases the relax from `base`, so nothing jumps. The region is the [`DRAG_HOPS`]-hop ball around the dragged and unpinned
    /// nodes, by whole rings within [`DRAG_REGION`] nodes, each node taking (`DRAG_HOPS` + 1 - hops) / `DRAG_HOPS`
    /// of its step; a held, dragged or caller-pinned node is fixed, an unpinned one moves freely.
    fn reopen_from(&mut self, v: usize, base: Vec<[f64; D]>) {
        let Model::Classic(settings) = self.plan.model else {
            return;
        };
        self.flat = std::cell::OnceCell::new();
        self.finished = std::cell::OnceCell::new();
        // Only while the relax runs: once it is done, the drawn layout is its finished one, so a new relax re-bases
        // from it like any other drag
        let running = !self.done;
        if let (Some(reopen), Some(target)) = (&mut self.reopen, self.targets[v])
            && running
            && reopen.sources.contains(&index(v))
        {
            self.p[v] =
                std::array::from_fn(|axis| (target[axis] - reopen.centre[axis]) * reopen.shrink);
            reopen.iterations = 0;
            self.done = reopen.moving == 0;
            return;
        }
        let n = self.graph.node_count();
        let unit = self.done_unit.unwrap_or_else(|| {
            mean_edge(self.graph_at(self.level), &self.p).unwrap_or(self.plan.unit)
        });
        self.done_unit = Some(unit);
        let shrink = unit / mean_edge(&self.graph, &base).unwrap_or(self.edge_length);
        let mut centre = [0.0; D];
        for q in &base {
            for axis in 0..D {
                centre[axis] += q[axis] / n as f64;
            }
        }
        let mut sources = self.reopen.take().map_or_else(Vec::new, |r| r.sources);
        if !sources.contains(&index(v)) {
            sources.push(index(v));
        }
        // Hops from the sources, ring by ring
        let mut hops = vec![u32::MAX; n];
        let mut ring: Vec<usize> = sources.iter().map(|&s| s as usize).collect();
        for &s in &ring {
            hops[s] = 0;
        }
        let mut region = 0;
        let (hops_out, most) = (self.tuning.drag_hops, self.tuning.drag_region as usize);
        for h in 1..=hops_out {
            let mut next = Vec::new();
            for &u in &ring {
                for &w in self.graph.neighbours(u) {
                    if hops[w as usize] == u32::MAX {
                        hops[w as usize] = h;
                        next.push(w as usize);
                    }
                }
            }
            if h > 1 && region + next.len() > most {
                for &w in &next {
                    hops[w] = u32::MAX;
                }
                break;
            }
            region += next.len();
            ring = next;
        }
        let pinned = |u: usize| match &self.plan.begin {
            Begin::Warm(warm) => warm.caller[u],
            _ => false,
        };
        let share: Vec<f64> = (0..n)
            .map(|u| match hops[u] {
                _ if self.held(u) || pinned(u) => 0.0,
                0 => 1.0,
                u32::MAX => 0.0,
                h => f64::from(hops_out + 1 - h) / f64::from(hops_out),
            })
            .collect();
        let moving = share.iter().filter(|&&s| s > 0.0).count();
        self.p = (0..n)
            .map(|u| {
                let at = self.targets.get(u).copied().flatten().unwrap_or(base[u]);
                std::array::from_fn(|axis| (at[axis] - centre[axis]) * shrink)
            })
            .collect();
        self.level = 0;
        self.trace();
        let weight = self.weighted.as_deref().map(|w| self.level_weights(w));
        let settings = Settings {
            slow_down: Settings::inferred(n).slow_down,
            ..settings
        };
        let held: Vec<bool> = share.iter().map(|&s| s == 0.0).collect();
        // A drag is 2D only, so on integers
        self.forces = Forces::Fixed(
            FixedClassic::new(&self.graph, weight.as_deref(), settings)
                .fixing(held)
                .walking_moving()
                .sharing(share.clone()),
        );
        self.done = moving == 0;
        self.reopen = Some(Reopen {
            base,
            centre,
            shrink,
            share,
            sources,
            moving,
            iterations: 0,
        });
    }

    /// One pass of the sphere projection in the run's own units (each radius over the output scale), pinned nodes
    /// held: in space the layout clears overlaps as it moves, as grafeo-ui's does every tick.
    fn collide(&mut self) {
        let scale = self.scale();
        if !(scale.is_finite() && scale > 0.0) {
            return;
        }
        let radius: Vec<f64> = self.boxes.radius.iter().map(|r| r / scale).collect();
        let n = self.p.len();
        let free = vec![false; n];
        let fixed = self.pinned().cloned().unwrap_or(free);
        let mut q: Vec<[f64; 3]> = self.p.iter().map(cast).collect();
        let once = Space {
            sphere_passes: 1,
            ..self.plan.space
        };
        separate_spheres(
            &mut q,
            &radius,
            &fixed,
            once,
            &mut Budget::new(COLLIDE_CHECKS),
        );
        for (to, from) in self.p.iter_mut().zip(&q) {
            *to = cast(from);
        }
    }

    /// On the finest level, the candidate is done; otherwise the positions are carried down a level, each node of
    /// the finer level at its parent's spot, spread by the growth in nodes, plus a little jitter so merged pairs come
    /// apart.
    fn finish_level(&mut self) {
        self.limits[self.level] = self.iterations;
        if self.level == 0 {
            self.finish_candidate();
            return;
        }
        #[cfg(test)]
        let before = self.coarse_frame();
        let level = &self.levels[self.level - 1];
        // The spread grows with the nodes per area, or per volume in space
        let ratio = level.parent.len() as f64 / self.p.len() as f64;
        let grow = if D == 2 {
            ratio.sqrt()
        } else {
            math::powf(ratio, 1.0 / D as f64)
        };
        // A coarse path folds many nodes into one parent (a hub's leaves; classic's pairing gives at most two): more
        // than SPREAD_FROM start on a sunflower around the parent, not on one spot the forces would blow apart
        let mut count = vec![0_u32; self.p.len()];
        for &up in &level.parent {
            count[up as usize] += 1;
        }
        let mut rank = vec![0_u32; self.p.len()];
        let mut p = Vec::with_capacity(level.parent.len());
        // On integers: each finer node at its parent times the growth (Q16), plus jitter and its sunflower spot in Q8,
        // from the same draws; the three arrays a GPU run is given
        if D == 2 {
            // A tenth of a unit, or of K
            let tenths = if matches!(self.forces, Forces::Fixed(_)) {
                1
            } else {
                16
            };
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a growth near 1"
            )]
            let grow = (grow * 65_536.0).round() as u32;
            for &up in &level.parent {
                let up = up as usize;
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_possible_wrap,
                    reason = "the top 8 bits"
                )]
                let jitter: [i32; D] = std::array::from_fn(|_| {
                    ((self.rng.next_u64() >> 56) as i32 - 128) * tenths / 10
                });
                let spot = if count[up] > SPREAD_FROM {
                    rank[up] += 1;
                    sunflower::<D>(rank[up] - 1, count[up], self.plan.unit)
                        .map(kosmeo_fixed::quantise)
                } else {
                    [0; D]
                };
                p.push(std::array::from_fn(|axis| {
                    let x = kosmeo_fixed::mul_q16(kosmeo_fixed::quantise(self.p[up][axis]), grow)
                        .saturating_add(jitter[axis])
                        .saturating_add(spot[axis])
                        .clamp(-kosmeo_fixed::POS_MAX, kosmeo_fixed::POS_MAX);
                    kosmeo_fixed::to_f64(x)
                }));
            }
        } else {
            for &up in &level.parent {
                let up = up as usize;
                let at = self.p[up];
                let jitter: [f64; D] = std::array::from_fn(|_| self.rng.next_f64() - 0.5);
                let placed: [f64; D] =
                    std::array::from_fn(|axis| at[axis] * grow + 0.1 * jitter[axis]);
                if count[up] > SPREAD_FROM {
                    let spot = sunflower::<D>(rank[up], count[up], self.plan.unit);
                    rank[up] += 1;
                    p.push(std::array::from_fn(|axis| placed[axis] + spot[axis]));
                } else {
                    p.push(placed);
                }
            }
        }
        #[cfg(test)]
        OFF_GRID.with_borrow_mut(|off| {
            off.push(
                p.iter()
                    .flatten()
                    .filter(|&&x| kosmeo_fixed::to_f64(kosmeo_fixed::quantise(x)) != x)
                    .count(),
            );
        });
        self.p = p;
        self.level -= 1;
        self.iterations = 0;
        self.forces = self.forces_at(crate::FINER_STEP);
        self.trace();
        self.replan();
        #[cfg(test)]
        {
            let after = if self.level == 0 {
                self.output()
            } else {
                self.coarse_frame()
            };
            let jump = before
                .iter()
                .zip(&after)
                .map(|(p, q)| length(&sub(p, q)))
                .fold(0.0, f64::max);
            FRAME_JUMPS.with_borrow_mut(|jumps| jumps.push(jump / self.edge_length));
        }
    }

    /// Keeps the candidate if it crosses least so far, ties going to the fewest nodes on edges (as drawn, with a
    /// frame), then starts the next or ends with the best.
    fn finish_candidate(&mut self) {
        if self.plan.candidates > 1 {
            // Candidates run only on small graphs (SMALL) in the plane, so the counts need no budget
            let flat: Vec<Point> = self.p.iter().map(cast).collect();
            let count =
                crossings(&flat, &self.graph.edges(), &mut Budget::unlimited()).unwrap_or(u32::MAX);
            let mut drawn: Vec<Point> = self.output().iter().map(cast).collect();
            if let Some(frame) = self.frame {
                let fit = fit_scale(&drawn, frame);
                for q in &mut drawn {
                    *q = [q[0] * fit, q[1] * fit];
                }
            }
            let edgeless = Graph::new(&GraphInput::new(index(drawn.len()), Vec::new()));
            let mut budget = Budget::unlimited();
            let hits = hard_overlaps(&drawn, &self.graph, &self.boxes, &mut budget)
                - hard_overlaps(&drawn, &edgeless, &self.boxes, &mut budget);
            if self
                .best
                .as_ref()
                .is_none_or(|(least, ..)| (count, hits) < *least)
            {
                self.best = Some(((count, hits), self.p.clone(), self.turned));
            }
        }
        if self.left > 0 {
            self.left -= 1;
            self.begin();
        } else {
            if let Some((_, best, turned)) = self.best.take() {
                self.p = best;
                self.turned = turned;
            }
            self.done = true;
        }
    }

    /// The scale from internal units to the output's: the mean edge length becomes `edge_length`.
    fn scale(&self) -> f64 {
        self.edge_length / mean_edge(self.graph_at(self.level), &self.p).unwrap_or(self.plan.unit)
    }

    /// The positions of the input nodes, in output units and centred on the origin: on a coarse level, each at its
    /// node's spot.
    fn output(&self) -> Vec<[f64; D]> {
        if let (Some(reopen), 2) = (&self.reopen, D) {
            return (0..self.p.len())
                .map(|v| {
                    if reopen.share[v] > 0.0 {
                        std::array::from_fn(|axis| {
                            self.p[v][axis] / reopen.shrink + reopen.centre[axis]
                        })
                    } else {
                        reopen.base[v]
                    }
                })
                .collect();
        }
        if let Some(warmed) = self.warmed {
            // In the caller's coordinates, held to the pins (and in the plane to the move cap)
            let mut p: Vec<[f64; D]> = self
                .p
                .iter()
                .map(|q| std::array::from_fn(|axis| q[axis] / warmed.shrink + warmed.centre[axis]))
                .collect();
            match &self.plan.begin {
                Begin::Warm(warm) => {
                    let mut flat: Vec<Point> = p.iter().map(cast).collect();
                    warm.hold(&mut flat, warmed.length);
                    // Until the relax is done the new nodes show at their origins: the last frame places them, and
                    // a caller tweens them out from there
                    if let Some(origins) = &self.origins
                        && !self.done
                    {
                        for v in (0..flat.len()).filter(|&v| !warm.placed(v)) {
                            flat[v] = origins[v];
                        }
                    }
                    // Done: each new node at most PLACE_REACH edge lengths from its origin, before the result's separation
                    if let Some(origins) = &self.origins
                        && self.done
                    {
                        let reach = self.tuning.place_reach * self.edge_length;
                        for v in (0..flat.len()).filter(|&v| !warm.placed(v)) {
                            let away = [flat[v][0] - origins[v][0], flat[v][1] - origins[v][1]];
                            let d = math::hypot(away[0], away[1]);
                            if d > reach {
                                flat[v] = [
                                    origins[v][0] + away[0] * reach / d,
                                    origins[v][1] + away[1] * reach / d,
                                ];
                            }
                        }
                    }
                    // A held node as the run has it, which a drag maps to and the display overrides
                    for v in (0..flat.len()).filter(|&v| self.held(v)) {
                        flat[v] = cast(&p[v]);
                    }
                    return flat.iter().map(cast).collect();
                }
                Begin::Held(held) => {
                    for (v, q) in p.iter_mut().enumerate().filter(|&(v, _)| held.pinned[v]) {
                        *q = held.previous[v];
                    }
                    return p;
                }
                _ => {}
            }
        }
        let scale = self.scale();
        let count = self.p.len().max(1) as f64;
        let mut centre = [0.0; D];
        for q in &self.p {
            for axis in 0..D {
                centre[axis] += q[axis];
            }
        }
        let centre = centre.map(|sum| sum / count);
        let p: Vec<[f64; D]> = self
            .ancestor
            .iter()
            .map(|&at| {
                let q = self.p[at as usize];
                std::array::from_fn(|axis| (q[axis] - centre[axis]) * scale)
            })
            .collect();
        self.packed(p)
    }

    /// A coarse level's frame: each input node at its node's spot, scaled so the mean over every input edge of the
    /// distance between its ends' spots is the edge length, and centred on the input nodes, as the finest level's frames
    /// are: a level change keeps the scale and the centre. An edge within one node counts at length 0, as the finer
    /// level counts it near 0 after prolongation.
    fn coarse_frame(&self) -> Vec<[f64; D]> {
        let n = self.graph.node_count();
        let at = |v: usize| &self.p[self.ancestor[v] as usize];
        let scale = self.coarse_scale();
        let mut centre = [0.0; D];
        for v in 0..n {
            for axis in 0..D {
                centre[axis] += at(v)[axis];
            }
        }
        let centre = centre.map(|sum| sum / n.max(1) as f64);
        let p = self
            .ancestor
            .iter()
            .map(|&up| {
                let q = &self.p[up as usize];
                std::array::from_fn(|axis| (q[axis] - centre[axis]) * scale)
            })
            .collect();
        self.packed(p)
    }

    /// The scale of a coarse level's frame (see [`Self::coarse_frame`]).
    fn coarse_scale(&self) -> f64 {
        let links = self.framing.get_or_init(|| self.framing());
        let (mut sum, mut total) = (0.0, 0);
        for &([a, b], count) in links {
            sum += f64::from(count) * length(&sub(&self.p[a as usize], &self.p[b as usize]));
            total += count;
        }
        // Every input edge within one node: the level's own scale
        if sum > 0.0 {
            self.edge_length * f64::from(total) / sum
        } else {
            self.scale()
        }
    }

    /// The smaller components packed near the main body.
    fn packed(&self, mut p: Vec<[f64; D]>) -> Vec<[f64; D]> {
        // A few far pieces would set a fit's scale (`classic`'s gravity keeps them close; spring forces have none)
        if D == 2 {
            let mut flat: Vec<Point> = p.iter().map(cast).collect();
            pack_components(
                &mut flat,
                &self.parts,
                self.pack_gap * self.edge_length,
                &self.tuning,
            );
            return flat.iter().map(cast).collect();
        }
        pack(&mut p, &self.parts, self.pack_gap * self.edge_length);
        p
    }

    fn flatten(&self) -> Vec<f32> {
        // Done: the frame is the result, so a caller's last frame jumps to nothing
        if self.done {
            return self.finished().positions.clone();
        }
        let (mut p, _) = self.frame();
        self.place_held(&mut p);
        p.iter().flatten().map(|&x| narrow(x)).collect()
    }

    /// The frame as drawn before a held node is put at its target, and the turn and stretch on the finest level of a
    /// framed run. A held node is left out of the outliers' pull, so the frame maps it as it maps the rest.
    fn frame(&self) -> (Vec<[f64; D]>, Option<(f64, f64)>) {
        let mut p = if self.level == 0 {
            self.output()
        } else {
            self.coarse_frame()
        };
        let mut shaped = None;
        if let (Some(turned), Some(frame), true, None) = (
            self.turned,
            self.frame,
            D == 2 && self.level == 0,
            &self.reopen,
        ) {
            let ease = (f64::from(self.iterations.saturating_sub(turned.from))
                / f64::from(turned.over))
            .min(1.0);
            let mut flat: Vec<Point> = p.iter().map(cast).collect();
            let unpulled = flat.clone();
            // As the result: the outliers in, so they don't jump at done
            pull_outliers(&mut flat, &self.tuning);
            for v in (0..flat.len()).filter(|&v| self.held(v)) {
                flat[v] = unpulled[v];
            }
            turn(&mut flat, turned.angle, ease);
            let stretched = stretch(&mut flat, frame, ease, &self.tuning);
            shaped = Some((turned.angle * ease, stretched));
            p = flat.iter().map(cast).collect();
        }
        (p, shaped)
    }

    /// Whether node `v` is held by a drag (or pinned by one).
    fn held(&self, v: usize) -> bool {
        self.targets.get(v).is_some_and(Option::is_some)
    }

    /// Puts each held node at its target.
    fn place_held(&self, p: &mut [[f64; D]]) {
        for (q, target) in p.iter_mut().zip(&self.targets) {
            if let Some(target) = target {
                *q = *target;
            }
        }
    }

    /// Before an iteration of a running layout: each held node's node on this level fixed in the forces and moved so
    /// the frame maps it onto its target (two dragged nodes in one coarse node: onto their mean). The frame is a
    /// uniform scale (and on the finest level of a framed run a turn and a stretch) plus translations, so the miss
    /// mapped back by the linear part closes it up to the shift of the centre the move makes.
    fn hold(&mut self) {
        let mut fixed = self
            .pinned()
            .cloned()
            .unwrap_or_else(|| vec![false; self.p.len()]);
        if self.targets.iter().any(Option::is_some) {
            let (frame, shaped) = self.frame();
            let scale = match (self.level, self.warmed) {
                (0, Some(warmed)) => 1.0 / warmed.shrink,
                (0, None) => self.scale(),
                _ => self.coarse_scale(),
            };
            // The frame's linear part, diag(s, 1 / s) R(angle) scale, inverted
            let (angle, s) = shaped.unwrap_or((0.0, 1.0));
            let (cos, sin) = (math::cos(angle), math::sin(angle));
            let back = |d: [f64; 2]| {
                let (x, y) = (d[0] / s / scale, d[1] * s / scale);
                [cos * x + sin * y, cos * y - sin * x]
            };
            // Per node on this level that holds one: its targets summed and counted, and where the frame draws it
            let mut at: Vec<(u32, [f64; 2], f64, [f64; 2])> = Vec::new();
            for (v, target) in self.targets.iter().enumerate() {
                if let Some(target) = target {
                    let a = self.ancestor[v];
                    let i = at.iter().position(|e| e.0 == a).unwrap_or_else(|| {
                        at.push((a, [0.0; 2], 0.0, [frame[v][0], frame[v][1]]));
                        at.len() - 1
                    });
                    at[i].1 = [at[i].1[0] + target[0], at[i].1[1] + target[1]];
                    at[i].2 += 1.0;
                }
            }
            for (a, sum, count, drawn) in at {
                let miss = back([sum[0] / count - drawn[0], sum[1] / count - drawn[1]]);
                let q = &mut self.p[a as usize];
                q[0] += miss[0];
                q[1] += miss[1];
                fixed[a as usize] = true;
            }
        }
        match &mut self.forces {
            Forces::Classic(forces) => forces.set_fixed(fixed),
            Forces::Fixed(forces) => forces.set_fixed(fixed),
            Forces::Spring(_) | Forces::FixedSpring(_) => {}
        }
    }

    /// Fixes the turn of a framed run in the plane (not warm) on the finest level (see [`Turned`]).
    fn fix_turn(&mut self) {
        let Some(frame) = self.frame else {
            return;
        };
        if D != 2
            || self.warmed.is_some()
            || self.turned.is_some()
            || self.level != 0
            || self.done
            || self.reopen.is_some()
        {
            return;
        }
        let plan = self.limits.first().copied().unwrap_or(0);
        if self.levels.is_empty() && self.iterations < (plan / TURN_AT).min(TURN_BY) {
            return;
        }
        self.turned = Some(Turned {
            angle: self.turn_now(frame),
            from: self.iterations,
            over: (plan / EASE_OVER).clamp(1, EASE_BY),
        });
    }

    /// The turn `result()` makes from the current positions: [`frame_turn`] after the outliers are pulled in.
    fn turn_now(&self, frame: [f64; 2]) -> f64 {
        let mut p: Vec<Point> = self.output().iter().map(cast).collect();
        pull_outliers(&mut p, &self.tuning);
        frame_turn(&p, frame)
    }

    /// The result of a done run, built once.
    fn finished(&self) -> &LayoutResult {
        self.finished.get_or_init(|| self.build_result())
    }

    /// The result in space: no frame; grown for room (not around pins), then overlapping spheres pushed apart, the
    /// pinned ones held; the 3D measures.
    fn result_in_space(&self) -> LayoutResult {
        let n = self.graph.node_count();
        let mut p: Vec<[f64; 3]> = self.output().iter().map(cast).collect();
        let mut measuring = Budget::new(self.result_budget);
        let mut budget = measuring.split(0.6);
        if let Some(cap) = self.project {
            let free = vec![false; n];
            let fixed = self.pinned().unwrap_or(&free);
            if self.warmed.is_none() {
                let grow = room_in_space(&p, &self.boxes.radius, cap, self.plan.space, &mut budget);
                for q in &mut p {
                    *q = q.map(|x| x * grow);
                }
            }
            separate_spheres(
                &mut p,
                &self.boxes.radius,
                fixed,
                self.plan.space,
                &mut budget,
            );
        }
        measuring.reclaim(&budget);
        let mut m = if self.measures {
            measure3::measure(
                &p,
                &self.graph,
                &Pairs::of(&self.graph),
                &self.boxes.radius,
                [self.boxes.clearance, self.boxes.edge_gap],
                self.edge_length,
                &mut measuring,
            )
        } else {
            Measures::default()
        };
        m.steps = u32::try_from(self.ran).unwrap_or(u32::MAX);
        LayoutResult {
            positions: p.iter().flatten().map(|&x| narrow(x)).collect(),
            layer: vec![0; n],
            opacity: vec![1.0; n],
            missed: missed(&m, 0),
            measures: m,
            chosen: kosmeo_core::Chosen {
                budget: self.budget(),
                stopped: self.stopped,
                ..kosmeo_core::Chosen::default()
            },
            ..LayoutResult::default()
        }
    }
}

/// `place: "new"` on a graph whose projection only moves boxes apart: the projection over the new nodes and the kept
/// ones their boxes come near, so overlaps among kept nodes, which never move, don't spend the budget (20 new nodes on
/// gnm 9,001 / 36,004: 12 overlaps of new nodes were left when it ran out). Grown and run again while a new node's box
/// reaches a kept node left out.
pub(crate) fn separate_new(p: &mut [Point], boxes: &Boxes, old: &[bool], budget: &mut Budget) {
    let moving: Vec<usize> = (0..p.len()).filter(|&v| !old[v]).collect();
    let mut chosen: Vec<bool> = old.iter().map(|&o| !o).collect();
    // The new nodes are separated from each other once even when no kept node is near
    let mut grew = true;
    loop {
        // Kept nodes a new node's box, grown by its own size on each side, reaches
        let rects: Vec<[f64; 4]> = moving
            .iter()
            .map(|&v| {
                let [left, right, top, bottom] = boxes.extent(v, p[v]);
                let [w, h] = [right - left, bottom - top];
                [left - w, right + w, top - h, bottom + h]
            })
            .collect();
        for u in 0..p.len() {
            let [left, right, top, bottom] = boxes.extent(u, p[u]);
            if !chosen[u]
                && rects
                    .iter()
                    .any(|r| left < r[1] && r[0] < right && top < r[3] && r[2] < bottom)
            {
                chosen[u] = true;
                grew = true;
            }
        }
        if !grew || budget.ran_out() {
            return;
        }
        grew = false;
        let nodes: Vec<usize> = (0..p.len()).filter(|&v| chosen[v]).collect();
        let mut part: Vec<Point> = nodes.iter().map(|&v| p[v]).collect();
        let part_boxes = Boxes {
            radius: nodes.iter().map(|&v| boxes.radius[v]).collect(),
            caption: nodes.iter().map(|&v| boxes.caption[v]).collect(),
            ..*boxes
        };
        let fixed: Vec<bool> = nodes.iter().map(|&v| old[v]).collect();
        let edgeless = Graph::new(&GraphInput::new(index(nodes.len()), Vec::new()));
        project(&mut part, &edgeless, &part_boxes, None, &fixed, budget);
        for (&v, q) in nodes.iter().zip(part) {
            p[v] = q;
        }
    }
}

/// `place: "new"`'s default reach (`tuning`'s `placeReach`): how far a new node may end from its origin, in edge
/// lengths. The relax alone puts leaves of a node at the kept graph's edge 14 to 71 L out (its whole repulsion against
/// one edge); grafeo-ui's layout, 4 to 21 L.
pub use kosmeo_core::options::PLACE_REACH;

#[cfg(test)]
thread_local! {
    /// Per level change, the most a node moves between the frames of the same state before and after prolongation, in
    /// edge lengths: what the frames add at a level change, apart from the iterations' own moves.
    pub(crate) static FRAME_JUMPS: std::cell::RefCell<Vec<f64>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Per level change on integers, the coordinates prolongation left off the Q8 grid (none, when it works).
    pub(crate) static OFF_GRID: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// What `iterate`, an integer force model's, gives on a `D`-dimensional run's positions (2D only), through a 2D copy.
fn in_plane<const D: usize, T>(
    p: &mut [[f64; D]],
    iterate: impl FnOnce(&mut [[f64; 2]]) -> T,
) -> T {
    let mut flat: Vec<[f64; 2]> = p.iter().map(cast).collect();
    let out = iterate(&mut flat);
    for (to, from) in p.iter_mut().zip(&flat) {
        *to = cast(from);
    }
    out
}

/// Candidate checks one in-loop collision pass may spend.
const COLLIDE_CHECKS: u64 = 20_000_000;

/// How much a layout in space grows before the sphere projection: the least of `cap` divided by the room step (1.1) a
/// whole number of times, or 1, at which at most the room share (1 %) of the nodes' spheres clash, or `cap` when none
/// is. A uniform scale keeps
/// every crossing seen from the camera and the order in depth, where pushing a crowd of spheres apart tangles it (gnm
/// 3,000 / 12,000 at edge length L: 20,968 clashes, 9,070 overlaps left after the projection's budget, stress 0.36).
/// Searched from the cap down, where the counts are cheap, stopping at the first scale that doesn't fit: a crowd costs
/// one count, not one per step. Spends `budget`; once it runs out the growth stays at the last scale that fit.
fn room_in_space(
    p: &[[f64; 3]],
    radius: &[f64],
    cap: f64,
    space: Space,
    budget: &mut Budget,
) -> f64 {
    let fits = |grow: f64, budget: &mut Budget| {
        let q: Vec<[f64; 3]> = p.iter().map(|q| q.map(|x| x * grow)).collect();
        let clashes = measure3::sphere_overlaps(&q, radius, budget).len();
        clashes as f64 <= space.room_share * p.len() as f64 && !budget.ran_out()
    };
    let mut grow = cap.max(1.0);
    if !fits(grow, budget) {
        return grow;
    }
    loop {
        let next = (grow / space.room_step).max(1.0);
        if next == grow || !fits(next, budget) {
            return grow;
        }
        grow = next;
    }
}

/// Pushes overlapping spheres apart, as grafeo-ui's 3D collision step does: a pair moves half each along the line of
/// their centres (all of it the free one's when the other is `fixed`; two fixed ones stay), pass after pass over the
/// pairs the grid finds, until none overlaps, `space.sphere_passes` have run or `budget` runs out; each pair ends
/// `space.sphere_gap` of its radii past touching.
pub fn separate_spheres(
    p: &mut [[f64; 3]],
    radius: &[f64],
    fixed: &[bool],
    space: Space,
    budget: &mut Budget,
) {
    // After the first pass only the spheres a pass moved can overlap anew: the next searches around them alone
    let mut active: Option<Vec<bool>> = None;
    for _ in 0..space.sphere_passes {
        let mut moved = false;
        let mut touched = vec![false; p.len()];
        for [a, b] in measure3::sphere_overlaps_of(p, radius, active.as_deref(), budget) {
            let (a, b) = (a as usize, b as usize);
            let need = (radius[a] + radius[b]) * (1.0 + space.sphere_gap);
            let mut along = sub(&p[b], &p[a]);
            let d = length(&along);
            if (fixed[a] && fixed[b]) || d >= need {
                continue;
            }
            let mut unit = d;
            if d == 0.0 {
                // On one spot: apart along an axis the pair picks, so the result stays deterministic
                along = [0.0; 3];
                along[(a + b) % 3] = 1.0;
                unit = 1.0;
            }
            let share = if fixed[a] || fixed[b] { 1.0 } else { 0.5 };
            let push = (need - d) / unit * share;
            for axis in 0..3 {
                if !fixed[a] {
                    p[a][axis] -= along[axis] * push;
                }
                if !fixed[b] {
                    p[b][axis] += along[axis] * push;
                }
            }
            moved = true;
            touched[a] = true;
            touched[b] = true;
        }
        if !moved || budget.ran_out() {
            return;
        }
        active = Some(touched);
    }
}

/// [`pack_components`] in `D` dimensions, for space (the plane keeps the core's): each other part keeps its shape and
/// its direction from the main body's centre, and comes in until its own sphere sits `gap` outside the sphere that
/// holds all but [`OUTLIER_SHARE`] of the main body; a part already closer stays.
fn pack<const D: usize>(p: &mut [[f64; D]], parts: &[Vec<usize>], gap: f64) {
    let Some((main, rest)) = parts.split_first() else {
        return;
    };
    if rest.is_empty() || main.is_empty() {
        return;
    }
    let centre_of = |nodes: &[usize], p: &[[f64; D]]| {
        let count = nodes.len() as f64;
        let mut centre = [0.0; D];
        for &v in nodes {
            for axis in 0..D {
                centre[axis] += p[v][axis] / count;
            }
        }
        centre
    };
    let centre = centre_of(main, p);
    let mut reach: Vec<f64> = main.iter().map(|&v| length(&sub(&p[v], &centre))).collect();
    reach.sort_by(f64::total_cmp);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small share of a node count"
    )]
    let cut = ((reach.len() as f64) * OUTLIER_SHARE).ceil() as usize;
    let radius = reach[reach.len() - 1 - cut.min(reach.len() - 1)];
    for part in rest {
        let at = centre_of(part, p);
        let own = part
            .iter()
            .map(|&v| length(&sub(&p[v], &at)))
            .fold(0.0, f64::max);
        let away = sub(&at, &centre);
        let distance = length(&away);
        let target = radius + gap + own;
        if distance <= target {
            continue;
        }
        // Past the target, so away from the centre: its direction is defined
        let keep = (target - distance) / distance;
        for &v in part {
            for axis in 0..D {
                p[v][axis] += away[axis] * keep;
            }
        }
    }
}

/// How much the layout grows before the projection, and whether that makes room (the energy engine's room check,
/// design section 4.4): by steps of 10 % up to `cap`, until the projection, tried on a copy, clears every overlap it
/// handles while adding at most max(2, 10 %) crossings. Without edges in `graph` (large graphs), until at most 1 % of
/// the nodes' boxes clash instead. A uniform scale keeps every crossing and angle. Spends `budget`; once it runs out
/// the growth stops where it is, without room.
fn room(
    p: &[Point],
    graph: &Graph,
    edgeless: &Graph,
    boxes: &Boxes,
    cap: f64,
    step: f64,
    budget: &mut Budget,
) -> (f64, bool) {
    let fixed = vec![false; p.len()];
    let edges = graph.edges();
    let mut grow = 1.0;
    loop {
        let mut q: Vec<Point> = p.iter().map(|q| [q[0] * grow, q[1] * grow]).collect();
        let fits = if graph.edge_count() > 0 {
            let before = crossings(&q, &edges, budget);
            project(&mut q, graph, boxes, None, &fixed, budget);
            let clean = hard_overlaps(&q, graph, boxes, budget) == 0;
            let after = crossings(&q, &edges, budget);
            match (before, after) {
                (Some(before), Some(after)) => {
                    clean
                        && f64::from(after.saturating_sub(before))
                            <= (0.1 * f64::from(before)).max(2.0)
                }
                _ => false,
            }
        } else {
            hard_overlaps(&q, edgeless, boxes, budget) as usize * 100 <= p.len()
        };
        let fits = fits && !budget.ran_out();
        if fits || budget.ran_out() || grow * step > cap {
            return (grow, fits);
        }
        grow *= step;
    }
}

/// Force evaluations per node and edge expected of an iteration on a level that hasn't run yet: on the high side
/// (gnm 9,001's finest level measured 21.7, middle levels 1 to 5), so the plan keeps enough for the finer levels.
pub const UNSEEN: u64 = 24;

/// Steps of the factor [`fit`] scales the caps by.
const FIT_STEPS: u64 = 1 << 16;

/// Iterations per level that fit `units`, levels in `full`'s order (the coarsest first), each costing its `cost` per
/// iteration: `full` itself when it fits; else every level's full count scaled by one factor (at least one
/// iteration), the largest that fits; and when even one each doesn't fit, one for each level in order while they
/// last. Whole numbers only, so every platform plans the same.
pub fn fit(full: &[u32], cost: &[u64], units: u64) -> Vec<u32> {
    let total = |k: u64| -> u64 {
        full.iter().zip(cost).fold(0_u64, |sum, (&f, &c)| {
            sum.saturating_add(scaled(f, k).saturating_mul(c))
        })
    };
    let scaled_by = |k: u64| -> Vec<u32> {
        full.iter()
            .map(|&f| u32::try_from(scaled(f, k)).unwrap_or(u32::MAX))
            .collect()
    };
    if total(FIT_STEPS) <= units {
        return full.to_vec();
    }
    if total(0) <= units {
        // The largest k with total(k) within units: total(0) fits, total(FIT_STEPS) doesn't
        let (mut low, mut high) = (0, FIT_STEPS);
        while high - low > 1 {
            let mid = u64::midpoint(low, high);
            if total(mid) <= units {
                low = mid;
            } else {
                high = mid;
            }
        }
        return scaled_by(low);
    }
    let mut left = units;
    full.iter()
        .zip(cost)
        .map(|(&f, &c)| {
            let one = f > 0 && c <= left;
            if one {
                left -= c;
            }
            u32::from(one)
        })
        .collect()
}

/// `full` iterations scaled by `k` of [`FIT_STEPS`], rounded down, at least one (none when `full` is none).
fn scaled(full: u32, k: u64) -> u64 {
    if full == 0 {
        0
    } else {
        (u64::from(full) * k / FIT_STEPS).max(1)
    }
}

fn index(value: usize) -> u32 {
    u32::try_from(value).expect("node counts fit in u32")
}

impl<const D: usize> Engine for Run<D> {
    fn step(&mut self, n: u32) -> Step {
        if D == 2 && !self.done {
            self.put_back();
        }
        let mut units = 0;
        while !self.done {
            units += self.iterate();
            self.fix_turn();
            if units >= n as usize {
                break;
            }
        }
        self.flat = std::cell::OnceCell::new();
        Step {
            energy: narrow(self.energy),
            done: self.done,
            fraction: self.progress().fraction,
        }
    }

    /// Each candidate is an equal share; within one, units done over its denominator (see `update_progress`).
    /// `expected_iterations` follows the plan: the iterations run, the current level's expected ones and the finer
    /// levels' planned ones, the candidates still to come counted as this one.
    fn progress(&self) -> Progress {
        let levels = self.levels.len() + 1;
        let planned = self
            .limits
            .iter()
            .fold(0_u32, |sum, &limit| sum.saturating_add(limit));
        let expected = self
            .before
            .saturating_add(planned.saturating_mul(self.left + 1));
        Progress {
            fraction: self.shown,
            iterations: self.total_iterations,
            // A finished run's plan is what it ran, none for a run done at create
            expected_iterations: Some(match &self.reopen {
                _ if self.done => self.total_iterations,
                Some(reopen) => self
                    .total_iterations
                    .saturating_add(self.tuning.drag_cap.saturating_sub(reopen.iterations)),
                None => expected,
            }),
            level: u32::try_from(self.levels.len() - self.level).unwrap_or(u32::MAX),
            levels: u32::try_from(levels).unwrap_or(u32::MAX),
        }
    }

    /// Levels in 2D, unless nodes are held or the start is warm. A framed run without coarser levels stays
    /// here too: it fixes its turn from its positions midway (see [`Run::fix_turn`]).
    fn take_level(&mut self, at_least: u32) -> Option<LevelJob> {
        // `D` is known when compiled, so the 3D run carries none of this
        if D != 2 || self.done {
            return None;
        }
        self.put_back();
        let turns = self.frame.is_some() && self.turned.is_none() && self.levels.is_empty();
        let held = self.warmed.is_some()
            || self.reopen.is_some()
            || self.targets.iter().any(Option::is_some);
        if turns
            || held
            || self.iterations > 0
            || self.allowance == 0
            || self.p.len() < at_least as usize
        {
            return None;
        }
        let (p, stop): (Vec<Point>, _) = (self.p.iter().map(cast).collect(), self.level_stop());
        let job = match &self.forces {
            Forces::Fixed(forces) => forces.job(&p, &stop),
            Forces::FixedSpring(forces) if !forces.under_way() => forces.job(&p, &stop),
            _ => return None,
        };
        self.taken = Some(Taken {
            p: self.p.clone(),
            total_iterations: self.total_iterations,
            ran: self.ran,
            spent: self.spent,
            spent_here: self.spent_here,
            estimate: self.estimate,
        });
        Some(job)
    }

    fn level_frame(&mut self, positions: &[[i32; 2]], costs: &[u64]) {
        if D != 2 || self.done || self.taken.is_none() || positions.len() != self.p.len() {
            return;
        }
        self.replay(costs);
        self.land(positions);
        self.update_progress();
    }

    fn give_level(&mut self, run: LevelRun) -> bool {
        if D != 2
            || self.done
            || self.taken.is_none()
            || run.costs.is_empty()
            || run.positions.len() != self.p.len()
        {
            return false;
        }
        self.replay(&run.costs);
        let ended = run.settled
            || self.iterations >= self.full(self.level)
            || self.spent_level >= self.allowance;
        match (&mut self.forces, run.state) {
            (Forces::Fixed(forces), Some(state)) => forces.resume(state),
            (Forces::FixedSpring(forces), Some(state)) => forces.resume(state),
            _ if ended => {}
            _ => {
                self.put_back();
                return false;
            }
        }
        self.taken = None;
        self.land(&run.positions);
        self.energy = run.energy_q16 as f64 / 65_536.0;
        self.end_iteration(run.settled);
        self.fix_turn();
        true
    }

    /// Units spent (exact), the progress denominators summed as `planned`, and whether the budget ended a level.
    fn budget(&self) -> Option<BudgetUse> {
        Some(BudgetUse {
            units: self.spent,
            planned: self.estimated.saturating_add(self.estimate),
            auto: self.plan.budget == WorkBudget::Auto,
            cut: self.cut,
        })
    }

    fn positions(&self) -> &[f32] {
        self.flat.get_or_init(|| self.flatten())
    }

    fn result(&self) -> LayoutResult {
        if self.done {
            return self.finished().clone();
        }
        self.build_result()
    }

    /// A force run is clean at any iteration: the result's room check and projection finish it as they finish a
    /// run that converged.
    fn finish(&mut self) {
        if self.done {
            return;
        }
        // A level that is out ends where it was last shown
        self.taken = None;
        self.flat = std::cell::OnceCell::new();
        // A reopened relax ends where it stands; the run itself had finished
        if self.reopen.is_some() {
            self.done = true;
            return;
        }
        self.stopped = Some(self.shown);
        self.done = true;
        self.shown = 1.0;
    }

    /// Running: the node is held at its target from the next iteration (on a coarse level its node there), the rest
    /// of the run unchanged. Done: the relax reopens around it (see [`Run::reopen_from`]).
    fn drag(&mut self, node: u32, x: f32, y: f32) -> Result<()> {
        if D != 2 {
            return Err(DRAG_UNSUPPORTED);
        }
        let v = self.dragged(node)?;
        if let Some(bad) = [x, y].into_iter().find(|c| !c.is_finite()) {
            return Err(LayoutError::OptionOutOfRange {
                option: "drag",
                value: f64::from(bad),
                range: "a finite position",
            });
        }
        let base = (self.done || self.reopen.is_some()).then(|| self.drawn());
        if self.targets.is_empty() {
            self.targets = vec![None; self.graph.node_count()];
        }
        let mut at = [0.0; D];
        at[0] = f64::from(x);
        at[1] = f64::from(y);
        self.targets[v] = Some(at);
        self.flat = std::cell::OnceCell::new();
        if let Some(base) = base {
            self.reopen_from(v, base);
        }
        Ok(())
    }

    /// Held and pinned by a drag are one state, so without `unpin` the node simply stays. With it, a dragged node or
    /// a caller's pin is freed: running, it rejoins the forces; done, the relax reopens with it moving.
    fn release(&mut self, node: u32, unpin: bool) -> Result<()> {
        if D != 2 {
            return Err(DRAG_UNSUPPORTED);
        }
        let v = self.dragged(node)?;
        let caller = matches!(&self.plan.begin, Begin::Warm(warm) if warm.pinned[v]);
        if !unpin || !(self.held(v) || caller) {
            return Ok(());
        }
        let base = (self.done || self.reopen.is_some()).then(|| self.drawn());
        if self.held(v) {
            self.targets[v] = None;
        }
        if let Begin::Warm(warm) = &mut self.plan.begin
            && warm.pinned[v]
        {
            warm.pinned[v] = false;
            warm.caller[v] = false;
            self.free += 1;
        }
        if self.targets.is_empty() {
            self.targets = vec![None; self.graph.node_count()];
        }
        self.flat = std::cell::OnceCell::new();
        if let Some(base) = base {
            self.reopen_from(v, base);
        }
        Ok(())
    }
}

impl<const D: usize> Run<D> {
    fn build_result(&self) -> LayoutResult {
        if D != 2 {
            return self.result_in_space();
        }
        let n = self.graph.node_count();
        let mut p: Vec<Point> = self.output().iter().map(cast).collect();
        // The room check and the projection may spend 60 % of the budget; the measures keep 40 % and what they leave
        let mut measuring = Budget::new(self.result_budget);
        let mut budget = measuring.split(0.6);
        if let Some(reopen) = &self.reopen {
            // A reopened relax: only the region is projected, with the rest kept, and the rest stays as drawn
            let old: Vec<bool> = reopen.share.iter().map(|&s| s == 0.0).collect();
            match (self.frame, self.project, self.push_cap) {
                (Some(frame), Some(_), Some(cap)) => {
                    project_in_frame(&mut p, &self.boxes, frame, &old, cap, &mut budget);
                }
                (None, Some(_), _) => separate_new(&mut p, &self.boxes, &old, &mut budget),
                _ => {}
            }
            for v in (0..n).filter(|&v| old[v]) {
                p[v] = cast(&reopen.base[v]);
            }
        } else if let Begin::Warm(warm) = &self.plan.begin {
            // The old nodes stay where the run left them (held to the cap): no fit-shaping and no growth, and the
            // projection moves only the new nodes
            let old: Vec<bool> = (0..n).map(|v| warm.placed(v)).collect();
            match (self.frame, self.project) {
                (Some(frame), Some(_)) => {
                    if let Some(cap) = self.push_cap {
                        project_in_frame(&mut p, &self.boxes, frame, &old, cap, &mut budget);
                    }
                }
                (None, Some(_)) => {
                    let edgeless = Graph::new(&GraphInput::new(index(n), Vec::new()));
                    if self.graph.edge_count() <= FULL_PROJECTION {
                        project(&mut p, &self.graph, &self.boxes, None, &old, &mut budget);
                    } else if warm.place == Place::New {
                        separate_new(&mut p, &self.boxes, &old, &mut budget);
                    } else {
                        project(&mut p, &edgeless, &self.boxes, None, &old, &mut budget);
                    }
                }
                _ => {}
            }
            // The projection works at another scale and maps back: pinned nodes end at their exact positions
            for v in (0..n).filter(|&v| warm.pinned[v]) {
                p[v] = warm.previous[v];
            }
        } else if let Some(frame) = self.frame {
            // Drawn after a fit to the frame: the layout is shaped to fill it, growing for room changes nothing there,
            // and the projection works as drawn
            pull_outliers(&mut p, &self.tuning);
            // The turn fixed on the finest level, which the frames eased into; a run done before it fixes it now
            match self.turned {
                Some(turned) => {
                    turn(&mut p, turned.angle, 1.0);
                    stretch(&mut p, frame, 1.0, &self.tuning);
                }
                None => fill_frame(&mut p, frame, &self.tuning),
            }
            if let (Some(_), Some(cap)) = (self.project, self.push_cap) {
                project_in_frame(
                    &mut p,
                    &self.boxes,
                    frame,
                    &vec![false; n],
                    cap,
                    &mut budget,
                );
            }
        } else if let Some(cap) = self.project {
            // shortcut: above FULL_PROJECTION edges only the node boxes are moved apart; moving nodes off edges runs
            // all 200 passes on a tangled layout (91 s at 1,000 nodes / 4,000 edges), until core's projection caps
            // its own work
            let edgeless = Graph::new(&GraphInput::new(index(n), Vec::new()));
            let full = self.graph.edge_count() <= FULL_PROJECTION;
            let graph = if full { &self.graph } else { &edgeless };
            let (grow, fits) = room(
                &p,
                graph,
                &edgeless,
                &self.boxes,
                cap,
                self.tuning.room_step,
                &mut budget,
            );
            for q in &mut p {
                *q = [q[0] * grow, q[1] * grow];
            }
            // Pushing boxes apart in a layout without room tangles it (crossings doubled at 1,000 / 4,000) and still
            // leaves overlaps; those are reported in `missed` instead
            if full || fits {
                project(
                    &mut p,
                    graph,
                    &self.boxes,
                    None,
                    &vec![false; n],
                    &mut budget,
                );
            }
        }
        measuring.reclaim(&budget);
        for (q, target) in p.iter_mut().zip(&self.targets) {
            if let Some(target) = target {
                *q = cast(target);
            }
        }
        // With a frame, measured as drawn: positions at the fit's scale, boxes in drawn units
        let scale = self.frame.map_or(1.0, |frame| fit_scale(&p, frame));
        let drawn: Vec<Point> = p.iter().map(|q| [q[0] * scale, q[1] * scale]).collect();
        let mut m = if self.measures {
            measure(
                &drawn,
                &self.graph,
                &Pairs::of(&self.graph),
                &self.boxes,
                Shape::default(),
                self.edge_length * scale,
                &mut measuring,
            )
        } else {
            Measures::default()
        };
        m.steps = u32::try_from(self.ran).unwrap_or(u32::MAX);
        LayoutResult {
            positions: p
                .iter()
                .flat_map(|q| [narrow(q[0]), narrow(q[1])])
                .collect(),
            layer: vec![0; n],
            opacity: vec![1.0; n],
            derived: Vec::new(),
            hidden: Vec::new(),
            hide_candidates: Vec::new(),
            group_bounds: Vec::new(),
            group: None,
            drawn_as: "",
            drawn_reason: "",
            chosen: kosmeo_core::Chosen {
                budget: self.budget(),
                stopped: self.stopped,
                ..kosmeo_core::Chosen::default()
            },
            missed: missed(&m, 0),
            measures: m,
        }
    }
}
