//! The engine behind the [`Engine`] trait: candidates, levels and iterations with the convergence test, and the
//! result (scaled to the edge length, given room, projected and measured). In `D` dimensions: 2, or 3 for the 3D mode,
//! whose result has no frame and no room growth, nodes as spheres and the 3D measures.

use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::geometry::Point;
use kosmeo_core::math;
use kosmeo_core::measure::{crossings, hard_overlaps, measure};
use kosmeo_core::measure3;
use kosmeo_core::output::{LayoutResult, Measures};
use kosmeo_core::pairs::Pairs;
use kosmeo_core::project::{
    MAX_PASSES, OUTLIER_SHARE, PACK_GAP, fill_frame, fit_scale, missed, pack_components, project,
    project_in_frame, pull_outliers,
};
use kosmeo_core::rng::Rng;
use kosmeo_core::warm::Warm;
use kosmeo_core::{Engine, Graph, GraphInput, Shape, Step};

use crate::coarsen::{Level, coarsen};
use crate::forces::fa2::{ForceAtlas2, Settings};
use crate::forces::spring::Spring;
use crate::space::{cast, in_ball, length, sub};

/// Each step of the growth for room before the projection.
const ROOM_STEP: f64 = 1.1;
/// The projection moves nodes off edges only up to this many edges.
pub const FULL_PROJECTION: usize = 2000;

/// The forces of a preset.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Model {
    /// ForceAtlas2 with these settings; each level gets graphology's slow-down for its own node count.
    Atlas(Settings),
    /// Spring-electrical.
    Spring,
}

/// Where each candidate starts.
#[derive(Debug, Clone, PartialEq)]
pub enum Begin<const D: usize> {
    /// grafeo-ui's seed spiral on the coarsest level (2D).
    Spiral,
    /// Uniformly at random on the coarsest level, in a square of side sqrt(n) (2D).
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
    Atlas(ForceAtlas2<D>),
    Spring(Spring<D>),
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
}

/// A force layout in progress, in `D` dimensions.
#[derive(Debug)]
pub struct Run<const D: usize> {
    plan: Plan<D>,
    /// The input graph and the coarser levels above it, finest first.
    graph: Graph,
    levels: Vec<Level>,
    /// The level being laid out: 0 is the input graph, `levels.len()` the coarsest.
    level: usize,
    /// Per input node, its node on the current level.
    ancestor: Vec<u32>,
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
    /// Candidates still to run after this one, and the best finished so far with its crossings and nodes on edges.
    left: u32,
    best: Option<((u32, u32), Vec<[f64; D]>)>,
    ran: u64,
    done: bool,
    energy: f64,
    /// The positions as `positions()` hands them out, built when first asked for after a step: a caller that steps
    /// one iteration at a time but draws once a frame doesn't pay for every iteration's mapping and packing.
    flat: std::cell::OnceCell<Vec<f32>>,
    /// For a warm or held run, its mapping to the caller's coordinates.
    warmed: Option<Warmed<D>>,
    /// The nodes that move, for the convergence test of a warm run (pinned ones don't).
    free: usize,
    /// The connected components, the main body first, when there are several: packed near the main body.
    parts: Vec<Vec<usize>>,
}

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

/// The radius of a ball start of `count` nodes, `unit` the edge length: `ball` L cbrt(n), grafeo-ui's at 1.
fn ball_radius(unit: f64, ball: f64, count: usize) -> f64 {
    ball * unit * math::powf(count as f64, 1.0 / 3.0)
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
        if parts.len() < 2 {
            parts.clear();
        }
        let mut run = Self {
            left: plan.candidates.max(1) - 1,
            plan,
            graph,
            levels: Vec::new(),
            level: 0,
            ancestor: Vec::new(),
            p: Vec::new(),
            forces: Forces::Spring(Spring::new(0, 0.0)),
            edge_length,
            boxes: Boxes::new(input),
            project: finish.project,
            result_budget: finish.result_budget,
            frame: finish.frame,
            push_cap: finish.push_cap,
            measures: finish.measures,
            rng: Rng::new(seed),
            iterations: 0,
            best: None,
            ran: 0,
            done: n < 2,
            energy: 0.0,
            flat: std::cell::OnceCell::new(),
            warmed: None,
            free: n,
            parts,
        };
        run.begin();
        run
    }

    /// Starts a candidate: the levels, the start on the coarsest, and its forces.
    fn begin(&mut self) {
        let start = match &self.plan.begin {
            Begin::Given(p) => {
                // Read up to scale: their mean edge length becomes the plan's unit
                self.levels = Vec::new();
                let unit = mean_edge(&self.graph, p).unwrap_or(self.edge_length);
                let shrink = self.plan.unit / unit;
                p.iter().map(|q| q.map(|x| x * shrink)).collect()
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
                self.levels = coarsen(&self.graph, self.plan.coarsest, &mut self.rng);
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
                    _ => {
                        let side = (count as f64).sqrt();
                        (0..count)
                            .map(|_| std::array::from_fn(|_| side * (self.rng.next_f64() - 0.5)))
                            .collect()
                    }
                }
            }
        };
        self.p = start;
        self.level = self.levels.len();
        let first = if self.settled() {
            crate::GIVEN_STEP
        } else {
            crate::COARSEST_STEP
        };
        self.forces = self.forces_at(first);
        self.iterations = 0;
        self.trace();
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
            Begin::Given(_) | Begin::Warm(_) => true,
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
            Model::Atlas(settings) => {
                let fa2 = ForceAtlas2::new(
                    graph,
                    None,
                    Settings {
                        slow_down: Settings::inferred(graph.node_count()).slow_down,
                        ..settings
                    },
                );
                Forces::Atlas(match self.pinned() {
                    Some(pinned) => fa2.fixing(pinned.clone()),
                    None => fa2,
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

    /// Recomputes each input node's node on the current level.
    fn trace(&mut self) {
        self.ancestor = (0..self.graph.node_count())
            .map(|v| {
                self.levels[..self.level]
                    .iter()
                    .fold(index(v), |at, level| level.parent[at as usize])
            })
            .collect();
    }

    /// One iteration on the current level, then the convergence test.
    fn iterate(&mut self) {
        // In space, the spheres pushed apart before the forces' step, every `collide_every` iterations
        let every = self.plan.space.collide_every;
        if D == 3 && self.level == 0 && every > 0 && self.iterations.is_multiple_of(every) {
            self.collide();
        }
        let graph = if self.level == 0 {
            &self.graph
        } else {
            &self.levels[self.level - 1].graph
        };
        let (moved, energy) = match &mut self.forces {
            Forces::Atlas(fa2) => fa2.iterate(&mut self.p),
            Forces::Spring(spring) => spring.iterate(&mut self.p, graph),
        };
        let n = self.p.len();
        let length = mean_edge(graph, &self.p).unwrap_or(self.plan.unit);
        self.energy = energy;
        self.iterations += 1;
        self.ran += n as u64;
        // A warm run's pinned nodes don't move, so the mean is over the ones that do
        let free = if self.warmed.is_some() { self.free } else { n };
        if moved / free as f64 / length < self.plan.stop.tolerance
            || self.iterations >= self.plan.stop.cap_of(n)
        {
            self.finish_level();
        }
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
        if self.level == 0 {
            self.finish_candidate();
            return;
        }
        let level = &self.levels[self.level - 1];
        // The spread grows with the nodes per area, or per volume in space
        let ratio = level.parent.len() as f64 / self.p.len() as f64;
        let grow = if D == 2 {
            ratio.sqrt()
        } else {
            math::powf(ratio, 1.0 / D as f64)
        };
        let mut p = Vec::with_capacity(level.parent.len());
        for &up in &level.parent {
            let at = self.p[up as usize];
            let jitter: [f64; D] = std::array::from_fn(|_| self.rng.next_f64() - 0.5);
            p.push(std::array::from_fn(|axis| {
                at[axis] * grow + 0.1 * jitter[axis]
            }));
        }
        self.p = p;
        self.level -= 1;
        self.iterations = 0;
        self.forces = self.forces_at(crate::FINER_STEP);
        self.trace();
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
                .is_none_or(|(least, _)| (count, hits) < *least)
            {
                self.best = Some(((count, hits), self.p.clone()));
            }
        }
        if self.left > 0 {
            self.left -= 1;
            self.begin();
        } else {
            if let Some((_, best)) = self.best.take() {
                self.p = best;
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
        let mut p: Vec<[f64; D]> = self
            .ancestor
            .iter()
            .map(|&at| {
                let q = self.p[at as usize];
                std::array::from_fn(|axis| (q[axis] - centre[axis]) * scale)
            })
            .collect();
        // A few far pieces would set a fit's scale (FA2's gravity keeps them close; spring forces have none)
        if D == 2 {
            let mut flat: Vec<Point> = p.iter().map(cast).collect();
            pack_components(&mut flat, &self.parts, PACK_GAP * self.edge_length);
            return flat.iter().map(cast).collect();
        }
        pack(&mut p, &self.parts, PACK_GAP * self.edge_length);
        p
    }

    fn flatten(&self) -> Vec<f32> {
        self.output().iter().flatten().map(|&x| narrow(x)).collect()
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
            ..LayoutResult::default()
        }
    }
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
fn separate_spheres(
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
        if fits || budget.ran_out() || grow * ROOM_STEP > cap {
            return (grow, fits);
        }
        grow *= ROOM_STEP;
    }
}

fn index(value: usize) -> u32 {
    u32::try_from(value).expect("node counts fit in u32")
}

impl<const D: usize> Engine for Run<D> {
    fn step(&mut self, n: u32) -> Step {
        let mut units = 0;
        while !self.done {
            self.iterate();
            units += self.p.len();
            if units >= n as usize {
                break;
            }
        }
        self.flat = std::cell::OnceCell::new();
        Step {
            energy: narrow(self.energy),
            done: self.done,
        }
    }

    fn positions(&self) -> &[f32] {
        self.flat.get_or_init(|| self.flatten())
    }

    fn result(&self) -> LayoutResult {
        if D != 2 {
            return self.result_in_space();
        }
        let n = self.graph.node_count();
        let mut p: Vec<Point> = self.output().iter().map(cast).collect();
        // The room check and the projection may spend 60 % of the budget; the measures keep 40 % and what they leave
        let mut measuring = Budget::new(self.result_budget);
        let mut budget = measuring.split(0.6);
        if let Begin::Warm(warm) = &self.plan.begin {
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
                    let graph = if self.graph.edge_count() <= FULL_PROJECTION {
                        &self.graph
                    } else {
                        &edgeless
                    };
                    project(&mut p, graph, &self.boxes, None, &old, &mut budget);
                }
                _ => {}
            }
        } else if let Some(frame) = self.frame {
            // Drawn after a fit to the frame: the layout is shaped to fill it, growing for room changes nothing there,
            // and the projection works as drawn
            pull_outliers(&mut p);
            fill_frame(&mut p, frame);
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
            let (grow, fits) = room(&p, graph, &edgeless, &self.boxes, cap, &mut budget);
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
            drawn_as: "",
            drawn_reason: "",
            chosen: kosmeo_core::Chosen::default(),
            missed: missed(&m, 0),
            measures: m,
        }
    }
}
