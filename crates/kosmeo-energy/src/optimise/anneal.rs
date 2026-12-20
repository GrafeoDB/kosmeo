//! Annealing (design section 6.2): one node at a time, scored on the terms it touches, accepted by the Metropolis
//! rule under a falling temperature, alternating with the scale step to the target area; the size floor grows while a
//! round leaves overlaps the projection can't clear without tangling. Ported from `layout` in `lab/energy.py`.

use kosmeo_core::math;
use std::f64::consts::TAU;

use kosmeo_core::budget::{Budget, ROOM_BUDGET};
use kosmeo_core::clear::{Room, SHARE, clear_overlaps};
use kosmeo_core::engine::{Job, LevelRun};
use kosmeo_core::geometry::Point;
use kosmeo_core::measure::{crossings, hard_overlaps, measure};
use kosmeo_core::options::Tuning;
use kosmeo_core::output::{LayoutResult, Measures};
use kosmeo_core::project::{
    fill_frame, frame_turn, missed, project, project_in_frame, project_until, pull_outliers,
    pull_tail, room_for_edges, stretch, turn,
};
use kosmeo_core::rng::Rng;
use kosmeo_core::{BudgetUse, Engine, Progress, Step, Switch};

use crate::optimise::sgd::Sgd;
use crate::prepared::Prepared;
use crate::scene::Scene;

/// Compactness 0 is this many times the size floor, geometric in between (design section 4.4).
pub const RANGE: f64 = Tuning::DEFAULT.area_range;
/// How much the size floor grows after a round without room.
pub const FLOOR_STEP: f64 = Tuning::DEFAULT.floor_step;
/// The share of the steps a run below compactness 1 spends first at compactness 1, to learn the floor.
pub const FLOOR_PHASE: f64 = Tuning::DEFAULT.floor_phase;
/// The share of the steps a run in one phase ([`Area::One`], below the band) spends: twice the floor phase's, which
/// brings the near-planar 34-node graphs back to their crossings before the band (sample 7 on 4 of 5 seeds, not 2).
pub const ONE_PHASE: f64 = Tuning::DEFAULT.one_phase;
/// Room checks per run, spread evenly (coordinator ruling 2026-11-30): 1.1^24 = 9.8, enough to reach an 8x cap.
pub const FLOOR_CHECKS: usize = 24;
/// Nodes outside the shape by more than this are reported as missing the shape goal.
pub(crate) const OUTSIDE: f64 = 1.05;
/// A room check's projection spends this share of [`ROOM_BUDGET`] at most.
pub(crate) const ROOM_SHARE: u64 = 10;
/// The share of the projection's budget the tail fix may spend: on a large graph a few far nodes' tries cost more than
/// all of it, and the overlaps would stay.
pub(crate) const TAIL_SHARE: f64 = 0.5;
/// A room check counts the crossings its projection added every this many passes, and gives up once they pass the
/// line.
const ROOM_EVERY: u32 = 4;

/// How a run reaches its area: the phases it runs and the moves per node of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    /// Below compactness 1, a floor phase at compactness 1 that learns the size floor, then the main phase at the
    /// run's compactness from the start again, with all its moves per node.
    Schedule,
    /// One phase at the run's compactness, the floor learned throughout, with [`ONE_PHASE`] of the moves.
    One,
    /// The floor phase alone, its share of the moves at compactness 1, then one scale step to the run's area.
    Floor,
}

/// Which moves a run may keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crossings {
    /// Any the Metropolis rule keeps.
    Free,
    /// None that adds a crossing (forests: their planar start has none).
    Held,
}

impl Area {
    /// The name `chosen.area` reports.
    pub fn name(self) -> &'static str {
        match self {
            Self::Schedule => "schedule",
            Self::One => "one",
            Self::Floor => "floor",
        }
    }
}

/// The area the node boxes need, each grown by the node clearance: the size floor's starting estimate.
pub fn min_area(prepared: &Prepared, edge_length: f64) -> f64 {
    let gap = prepared.tuning.delta_node * edge_length;
    (0..prepared.n())
        .map(|v| {
            let [left, right, top, bottom] = prepared.boxes.extent(v, [0.0, 0.0]);
            (right - left + gap) * (bottom - top + gap)
        })
        .sum()
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "positions and measures are reported in f32; layouts stay far inside its range"
)]
fn narrow(value: f64) -> f32 {
    value as f32
}

/// How `result()` finishes a run: whether it projects, how much work it may spend, and the frame it draws for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finish {
    /// Whether the hard projection runs.
    pub project: bool,
    /// Whether a last pass clears the overlaps left ([`clear_overlaps`]).
    pub clear: Switch,
    /// The candidate checks the projection and the measures may spend.
    pub result_budget: u64,
    /// The stage the layout will be fitted to, in drawn units, if any.
    pub frame: Option<[f64; 2]>,
    /// With a frame, the push's cap in radii, if it pushes at all.
    pub push_cap: Option<f64>,
    /// Whether the full measures are taken.
    pub measures: bool,
}

/// A phase's line through a run's cap on work: how far along its moves the work it did puts it. A run whose moves are
/// behind the line skips ahead, so it cools by its work and ends by the cap; one ahead of it runs as without a cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pace {
    /// The most work of the whole run, in the scene's units.
    cap: u64,
    /// The work done when the phase began, and what it may spend.
    from: u64,
    share: u64,
}

impl Pace {
    /// The share of a phase's work it may spend before the line counts, one in this many: the setup and the first,
    /// dearest moves of a run that fits its cap don't put it behind.
    const FREE: u64 = 8;

    pub(crate) fn new(cap: u64) -> Self {
        Self {
            cap,
            from: 0,
            share: cap,
        }
    }

    /// A phase of `moves` moves begins with `work` done and `left` moves to the end of the run, its own included: it
    /// takes its share of the work left.
    pub(crate) fn begin(&mut self, work: u64, moves: u64, left: u64) {
        self.from = work;
        self.share = part(self.cap.saturating_sub(work), moves, left);
    }

    /// The move, of the phase's `moves`, that `work` in all has reached.
    fn reached(&self, work: u64, moves: u64) -> u64 {
        let free = self.share / Self::FREE;
        let spent = work.saturating_sub(self.from).saturating_sub(free);
        part(moves, spent, self.share - free).min(moves)
    }

    /// The step after `step` of a phase's `steps`, with `work` done in all: the next, or the one the work has reached.
    pub(crate) fn after(pace: Option<&Self>, work: u64, step: usize, steps: usize) -> usize {
        let reached = pace.map_or(0, |pace| pace.reached(work, steps as u64));
        // At most `steps`, a usize
        (step + 1).max(usize::try_from(reached).unwrap_or(steps))
    }
}

/// `whole` x `some` / `all`, all of it without any.
fn part(whole: u64, some: u64, all: u64) -> u64 {
    (u128::from(whole) * u128::from(some))
        .checked_div(u128::from(all))
        .map_or(whole, |part| u64::try_from(part).unwrap_or(u64::MAX))
}

/// The most work one call of [`Annealing::anneal_one`] spends on filling the sums after a scale step, in the scene's
/// units (about 20 ms natively): below it, the sums are filled and the move made in one call.
const SLICE: u64 = 1_000_000;

/// Where a run is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The short run at compactness 1 that learns the size floor.
    Floor,
    /// The run itself.
    Main,
    /// Finished.
    Done,
}

/// A layout annealed in steps, behind the [`Engine`] trait.
#[derive(Debug)]
pub struct Annealing {
    scene: Scene,
    /// `stress`: the descent the run begins with. While it runs, `step` and `steps` count its batches.
    descent: Option<Sgd<2>>,
    start: Vec<Point>,
    seed: u64,
    rng: Rng,
    phase: Phase,
    compactness: f64,
    steps_per_node: usize,
    steps: usize,
    step: usize,
    /// The step before this one: one less, or more where the pace skipped moves.
    last: usize,
    every: usize,
    check_every: usize,
    floor: f64,
    /// The floor before its last growth and the move it grew at: frames ease to the new floor over the next check.
    grew: Option<(f64, usize)>,
    cap: f64,
    sized: bool,
    area: Area,
    /// Whether a move that adds a crossing may be kept.
    crossings: Crossings,
    /// The start the run began from, and why `start: Auto` picked it (see [`kosmeo_core::Chosen::start`]).
    started: (&'static str, Option<&'static str>),
    project: bool,
    clear: Switch,
    result_budget: u64,
    frame: Option<[f64; 2]>,
    push_cap: Option<f64>,
    measures: bool,
    ran: u64,
    /// The moves of the whole schedule, the floor phase's included: the denominator of the progress.
    planned: u64,
    /// A numeric budget: the most moves the run makes; `None` for `auto`, the schedule as set.
    budget: Option<u64>,
    /// The moves of the schedule as set, before a budget shortened it.
    full: u64,
    /// The budget the classic start spent before this run, reported with the run's own.
    after: Option<BudgetUse>,
    /// Under `budget: "auto"`, the cap on the run's work.
    pace: Option<Pace>,
    /// The moves the pace skipped.
    skipped: u64,
    /// The units of `ran` the descent spent.
    descended: u64,
    energy: f64,
    flat: Vec<f32>,
    /// A framed run's turn onto the frame's long side, fixed halfway through the main phase, so its frames and its
    /// result turn alike (see [`Turned`]).
    turned: Option<Turned>,
    /// The result of a done run, built once: a done run's frame is its result.
    finished: std::cell::OnceCell<LayoutResult>,
    /// A run ended by [`Engine::finish`]: the share of its planned moves it ran.
    stopped: Option<f32>,
}

/// The turn a framed run's result makes, fixed once the main phase has run half its moves: the frames ease into it
/// over the next quarter, from move `from` over `over` moves.
#[derive(Debug, Clone, Copy)]
struct Turned {
    angle: f64,
    from: usize,
    over: usize,
}

impl Annealing {
    /// A run from the scene's positions. Below compactness 1 it first learns the size floor (design section 4.4). A
    /// `budget` of moves shortens the schedule to the most moves per node that fit it, so a cut run anneals the whole
    /// schedule faster rather than stopping halfway; below one move per node, the run stops at the budget. `area` sets
    /// the phases; with [`Crossings::Held`] no move that adds a crossing is kept. With a `descent`, it runs first, in
    /// [`Area::Floor`], and the annealing from where it ends; with no steps per node it is the whole run.
    #[allow(
        clippy::too_many_arguments,
        reason = "the run's settings, each its own"
    )]
    pub fn new(
        mut scene: Scene,
        descent: Option<Sgd<2>>,
        area: Area,
        crossings: Crossings,
        compactness: f64,
        steps_per_node: u32,
        floor_cap: f64,
        seed: u64,
        finish: Finish,
        budget: Option<u64>,
        work_cap: Option<u64>,
    ) -> Self {
        // Held crossings count even with no crossing term on: the sums must hold them
        scene.held = crossings == Crossings::Held;
        let estimate = min_area(&scene.prepared, scene.edge_length);
        // A run from `previous` keeps the caller's frame: no scale step grows or centres it
        let sized = scene.p.len() > 1 && scene.pinned.is_none();
        let start = scene.p.clone();
        let mut run = Self {
            scene,
            descent,
            start,
            seed,
            rng: Rng::new(seed),
            phase: match area {
                Area::Schedule if sized && compactness < 1.0 => Phase::Floor,
                Area::Floor if sized => Phase::Floor,
                _ => Phase::Main,
            },
            compactness,
            steps_per_node: steps_per_node as usize,
            steps: 0,
            step: 0,
            last: 0,
            every: 1,
            check_every: 1,
            floor: estimate,
            grew: None,
            cap: floor_cap * estimate,
            sized,
            area,
            crossings,
            started: ("given", None),
            project: finish.project,
            result_budget: finish.result_budget,
            frame: finish.frame,
            push_cap: finish.push_cap,
            clear: finish.clear,
            measures: finish.measures,
            ran: 0,
            planned: 0,
            budget,
            full: 0,
            after: None,
            pace: work_cap.map(Pace::new),
            skipped: 0,
            descended: 0,
            energy: 0.0,
            flat: Vec::new(),
            turned: None,
            finished: std::cell::OnceCell::new(),
            stopped: None,
        };
        run.planned = run.schedule();
        run.full = run.planned;
        let descent = run
            .descent
            .as_ref()
            .map(|sgd| (sgd.planned(), sgd.full(), sgd.batches()));
        let spent = descent.map_or(0, |(planned, ..)| planned);
        if let Some(budget) = budget
            .map(|b| b.saturating_sub(spent))
            .filter(|&b| b < run.planned)
        {
            run.fit(budget);
        }
        if let Some((planned, full, [round, all])) = descent {
            run.planned += planned;
            run.full += full;
            run.check_every = round;
            run.steps = all;
        } else {
            run.begin();
        }
        run.flatten();
        run
    }

    /// Shortens the schedule to the most moves per node that fit `budget` moves.
    fn fit(&mut self, budget: u64) {
        self.steps_per_node = fitting(self.steps_per_node, budget, |steps| {
            self.steps_per_node = steps;
            self.schedule()
        });
        self.planned = self.schedule().min(budget);
    }

    /// Names the start the run began from, and why `start: Auto` picked it, for `chosen`.
    #[must_use]
    pub fn started(mut self, start: &'static str, reason: Option<&'static str>) -> Self {
        self.started = (start, reason);
        self
    }

    /// Adds the budget a start run spent before this one to what `chosen` reports.
    #[must_use]
    pub fn after(mut self, spent: Option<BudgetUse>) -> Self {
        self.after = spent;
        self
    }

    /// The moves of the whole schedule at the current moves per node, the floor phase's included.
    fn schedule(&self) -> u64 {
        let n = self.scene.p.len() as u64;
        match self.area {
            Area::Schedule if self.phase == Phase::Floor => {
                (self.floor_steps() + self.main_steps()) * n
            }
            Area::Schedule => self.main_steps() * n,
            Area::One | Area::Floor => self.phase_steps() * n,
        }
    }

    /// The moves per node of the current phase.
    fn phase_steps(&self) -> u64 {
        match (self.area, self.phase) {
            (_, Phase::Floor) => self.floor_steps(),
            (Area::One, _) if self.main_steps() > 0 => {
                self.share_steps(self.scene.prepared.tuning.one_phase)
            }
            _ => self.main_steps(),
        }
    }

    /// What `focus` and `grouped` chose on their own: the focus node and the rings, the group source and the groups.
    fn chosen(&self) -> kosmeo_core::Chosen {
        let rings = self.scene.rings.as_ref().map(|term| &term.rings);
        let groups = self.scene.groups.as_ref().map(|term| &term.groups);
        kosmeo_core::Chosen {
            focus_node: rings.and_then(|rings| u32::try_from(rings.focus).ok()),
            // Ring 0 is the focus node itself
            rings: rings.and_then(|rings| u32::try_from(rings.radius.len() - 1).ok()),
            group_source: groups.map(|groups| groups.source.name()),
            groups: groups.and_then(|groups| u32::try_from(groups.count()).ok()),
            start: Some(self.started.0),
            area: Some(self.area.name()),
            start_reason: self.started.1,
            crossing_work: self
                .pace
                .filter(|_| self.scene.counts_crossings())
                .and_then(|_| {
                    let moves = self.ran - self.descended;
                    self.scene.work.get().checked_div(moves)
                }),
            stopped: self.stopped,
            ..kosmeo_core::Chosen::default()
        }
    }

    fn target(&self) -> f64 {
        let compactness = if self.phase == Phase::Floor {
            1.0
        } else {
            self.compactness
        };
        self.floor * math::powf(self.scene.prepared.tuning.area_range, 1.0 - compactness)
    }

    /// Starts the current phase from the start positions, shrunk, with a fresh generator.
    fn begin(&mut self) {
        let mut p = self.start.clone();
        if self.sized {
            let n = p.len() as f64;
            let centre = [
                p.iter().map(|q| q[0]).sum::<f64>() / n,
                p.iter().map(|q| q[1]).sum::<f64>() / n,
            ];
            for q in &mut p {
                *q = [
                    centre[0] + (q[0] - centre[0]) * self.scene.prepared.tuning.start_scale,
                    centre[1] + (q[1] - centre[1]) * self.scene.prepared.tuning.start_scale,
                ];
            }
        }
        self.scene.reset(p);
        self.rng = Rng::new(self.seed);
        self.energy = 0.0;
        self.grew = None;
        #[allow(
            clippy::cast_possible_truncation,
            reason = "a step count per node, at most the u32 steps_per_node"
        )]
        let per_node = self.phase_steps() as usize;
        self.steps = per_node * self.scene.p.len();
        (self.step, self.last) = (0, 0);
        let (moves, left) = (self.steps as u64, self.schedule());
        if let Some(pace) = &mut self.pace {
            pace.begin(self.scene.work.get(), moves, left);
        }
        self.every = (self.steps / self.scene.prepared.tuning.rounds as usize).max(1);
        self.check_every = (self.steps / FLOOR_CHECKS).max(1);
        if self.steps == 0 {
            self.finish_phase();
        }
    }

    /// One batch of the descent. At three quarters, where the layout has its shape, the run learns the least area with
    /// room, so the frames ease to the size the result has.
    fn descend(&mut self) {
        let Some(sgd) = &mut self.descent else {
            return;
        };
        sgd.batch(&self.scene.prepared.pairs);
        self.reach(1);
    }

    /// Past `batches` of the descent, up to the next of its [`stops`](Self::stops) at most.
    fn reach(&mut self, batches: usize) {
        let Some(sgd) = &self.descent else {
            return;
        };
        self.ran = sgd.spent();
        self.descended = self.ran;
        self.step += batches;
        let done = sgd.done();
        if self.sized && self.step == self.steps - self.steps / 4 {
            self.place();
            let before = self.floor;
            self.learn_floor();
            self.grew = Some((before, self.step));
        }
        if done {
            self.settle();
        }
        self.fix_turn();
    }

    /// The batches at which the run looks at the descent's positions, which a job may not pass.
    fn stops(&self) -> [usize; 3] {
        let turns = self.frame.is_some() && self.turned.is_none();
        let half = if turns { self.steps / 2 } else { 0 };
        [half, self.steps - self.steps / 4, self.steps]
    }

    /// Takes the descent's job as far as it ran; false for one that isn't out.
    fn land(&mut self, run: &[i32], costs: &[u64]) -> bool {
        let batches = self.descent.as_mut().and_then(|sgd| sgd.land(run, costs));
        if let Some(batches) = batches.filter(|&batches| batches > 0) {
            self.reach(batches);
        }
        batches.is_some()
    }

    /// The descent's positions as the scene's.
    fn place(&mut self) {
        if let Some(sgd) = &self.descent {
            self.scene.p = sgd.positions();
        }
    }

    /// Ends the descent where it is: its positions at an area with room, then the annealing from there, if it has any.
    fn settle(&mut self) {
        self.place();
        self.descent = None;
        while self.sized {
            self.scene.scale(self.floor, 0.0, f64::INFINITY);
            if !self.grow_floor() {
                break;
            }
        }
        if self.main_steps() > 0 {
            self.start = self.scene.p.clone();
            if let Some(turned) = &mut self.turned {
                // The turn the descent's frames made, kept
                (turned.from, turned.over) = (0, 1);
            }
            self.begin();
        } else {
            self.phase = Phase::Main;
            if self.sized {
                let target = self.target();
                self.scene.scale(target, 0.0, f64::INFINITY);
            }
            self.phase = Phase::Done;
        }
    }

    /// The least floor with room for the positions as they are, of the floors [`Annealing::grow_floor`] would step
    /// through, found by halving: what fits an area fits a larger one.
    fn learn_floor(&mut self) {
        let step = self.scene.prepared.tuning.floor_step;
        let floors = floors(self.floor, step, self.cap);
        let (mut low, mut high) = (0, floors.len() - 1);
        while low < high {
            let middle = usize::midpoint(low, high);
            self.scene.scale(floors[middle], 0.0, f64::INFINITY);
            if self.has_room() {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        self.floor = floors[low];
    }

    /// The floor phase's moves per node: a rounded share of the run's, at least one unless the run has none.
    fn floor_steps(&self) -> u64 {
        self.share_steps(self.scene.prepared.tuning.floor_phase)
    }

    /// This share of the run's moves per node, rounded, at least one unless the run has none.
    fn share_steps(&self, share: f64) -> u64 {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a small positive step count"
        )]
        let steps = (self.steps_per_node as f64 * share).round() as u64;
        steps.max(1).min(self.steps_per_node as u64)
    }

    /// The main phase's moves per node; none for a single node, which has nowhere to go (it stays at the origin).
    fn main_steps(&self) -> u64 {
        if self.scene.p.len() < 2 {
            0
        } else {
            self.steps_per_node as u64
        }
    }

    /// The last scale step of a phase, then the next phase.
    fn finish_phase(&mut self) {
        if self.sized {
            self.grow_floor();
            let target = self.target();
            self.scene.scale(target, 0.0, f64::INFINITY);
        }
        match self.phase {
            Phase::Floor if self.area == Area::Floor => {
                // The floor phase alone: one scale step to the run's own area, then done
                self.phase = Phase::Main;
                if self.sized {
                    let target = self.target();
                    self.scene.scale(target, 0.0, f64::INFINITY);
                }
                self.phase = Phase::Done;
            }
            Phase::Floor => {
                self.phase = Phase::Main;
                self.begin();
            }
            Phase::Main | Phase::Done => self.phase = Phase::Done,
        }
    }

    /// After a round: is there room? The projection, on a copy, must clear every hard overlap adding at most
    /// max(2, 10 % of the crossings) crossings; otherwise the floor grows, up to its cap. The projection spends at most
    /// a tenth of [`ROOM_BUDGET`] candidate checks and gives up as soon as the crossings it added pass the line (counted
    /// every few passes), and each crossing scan at most [`ROOM_BUDGET`], so a step stays bounded; a check or a scan
    /// that runs out finds no room. Returns whether it grew.
    fn grow_floor(&mut self) -> bool {
        // The floor belongs to compactness 1: learned in the floor phase (or a run at 1, or throughout one phase), then
        // fixed
        if self.phase == Phase::Main && self.compactness < 1.0 && self.area != Area::One {
            return false;
        }
        if self.has_room() {
            return false;
        }
        let grown = (self.floor * self.scene.prepared.tuning.floor_step).min(self.cap);
        let changed = grown > self.floor;
        self.floor = grown;
        changed
    }

    /// Whether the scene's positions have room, as [`Annealing::grow_floor`] asks.
    fn has_room(&self) -> bool {
        let prepared = &self.scene.prepared;
        let (graph, boxes, edges) = (&prepared.graph, &prepared.boxes, &prepared.edges);
        let mut budget = Budget::new(ROOM_BUDGET);
        let clear = hard_overlaps(&self.scene.p, graph, boxes, &mut budget) == 0;
        self.scene.spend(ROOM_BUDGET - budget.left());
        if clear && !budget.ran_out() {
            return true;
        }
        let scan = |p: &[Point]| {
            let mut budget = Budget::new(ROOM_BUDGET);
            let count = crossings(p, edges, &mut budget);
            self.scene.spend(ROOM_BUDGET - budget.left());
            count
        };
        scan(&self.scene.p).is_some_and(|before| {
            let line = (0.1 * f64::from(before)).max(2.0);
            let added = |p: &[Point]| {
                scan(p).is_none_or(|after| f64::from(after.saturating_sub(before)) > line)
            };
            let mut copy = self.scene.p.clone();
            let fixed = vec![false; copy.len()];
            let mut budget = Budget::new(ROOM_BUDGET / ROOM_SHARE);
            let (_, tangled) = project_until(
                &mut copy,
                graph,
                boxes,
                None,
                &fixed,
                &mut budget,
                ROOM_EVERY,
                &mut |p| added(p),
            );
            !tangled
                && hard_overlaps(&copy, graph, boxes, &mut budget) == 0
                && !budget.ran_out()
                && scan(&copy).is_some_and(|after| f64::from(after.saturating_sub(before)) <= line)
        })
    }

    /// One move: a node jumps (a leaf sometimes into its neighbour's widest gap), kept when the energy falls or by the
    /// Metropolis rule; a scale step every `every` moves. After a scale step the sums are filled first, in slices of
    /// [`SLICE`]: a call that leaves some for the next makes no move.
    fn anneal_one(&mut self) {
        if self.sized && !self.scene.building() {
            // At every multiple of the interval, and where a skip passed one
            let due = |every: usize| self.step / every != self.last / every;
            let (check, scale) = (due(self.check_every), due(self.every));
            if check {
                let before = self.floor;
                if self.grow_floor() {
                    self.grew = Some((before, self.step));
                }
            }
            if self.step == 0 || scale {
                let target = self.target();
                self.scene.scale(target, 0.8, 1.25);
                self.scene.start_renew();
            }
        }
        if !self.scene.build(SLICE) {
            return;
        }
        let v = self.rng.below(self.scene.p.len());
        let progress = self.step as f64 / self.steps as f64;
        let old = self.scene.p[v];
        let before = self
            .scene
            .score(v, true, |_| false)
            .expect("a score without a stop is never cut");
        let unit = self.scene.edge_length;
        let graph = &self.scene.prepared.graph;
        if graph.degree(v) == 1 && self.rng.next_f64() < 0.1 {
            // A leaf into the widest gap at its neighbour
            let hub = graph.neighbours(v)[0] as usize;
            let at = self.scene.p[hub];
            let mut turns: Vec<f64> = graph
                .neighbours(hub)
                .iter()
                .map(|&u| u as usize)
                .filter(|&u| u != v)
                .map(|u| math::atan2(self.scene.p[u][1] - at[1], self.scene.p[u][0] - at[0]))
                .collect();
            let turn = if turns.is_empty() {
                self.rng.next_f64() * TAU
            } else {
                turns.sort_by(f64::total_cmp);
                let wrap = turns[0] + TAU - turns[turns.len() - 1];
                let gaps = turns.windows(2).map(|pair| pair[1] - pair[0]).chain([wrap]);
                let (widest, gap) =
                    gaps.enumerate()
                        .fold((0, f64::NEG_INFINITY), |best, (i, g)| {
                            if g > best.1 { (i, g) } else { best }
                        });
                turns[widest] + gap / 2.0
            };
            let far = unit * graph.relative_length(v, hub);
            self.scene.p[v] = [at[0] + far * math::cos(turn), at[1] + far * math::sin(turn)];
        } else {
            let jump = unit * (0.07 + self.scene.prepared.tuning.move_reach * (1.0 - progress));
            let dx = (2.0 * self.rng.next_f64() - 1.0) * jump;
            let dy = (2.0 * self.rng.next_f64() - 1.0) * jump;
            self.scene.p[v] = [old[0] + dx, old[1] + dy];
        }
        let heat = if progress > 0.8 {
            0.0
        } else {
            4.0 * math::powf(0.005_f64, progress / 0.8)
        };
        // The Metropolis threshold first, -heat ln u, so scoring stops as soon as the move can't be kept
        let u = self.rng.next_f64();
        let limit = if heat > 0.0 { -heat * math::ln(u) } else { 0.0 };
        let after = self.scene.score(v, false, |energy| {
            let worse = energy - before.energy;
            worse > 0.0 && worse >= limit
        });
        let kept = after.and_then(|after| {
            let worse = after.energy - before.energy;
            let crossed = after.crossings > before.crossings;
            let vetoed = self.crossings == Crossings::Held && crossed;
            ((worse <= 0.0 || worse < limit) && !vetoed).then_some(worse)
        });
        if let Some(worse) = kept {
            self.scene.moved(v, old);
            self.energy += worse;
        } else {
            self.scene.p[v] = old;
        }
        self.ran += 1;
        self.last = self.step;
        let work = self.scene.work.get();
        self.step = Pace::after(self.pace.as_ref(), work, self.last, self.steps);
        self.skipped += (self.step - self.last - 1) as u64;
        if self.step == self.steps {
            self.finish_phase();
        }
    }

    fn flatten(&mut self) {
        // Done: the frame is the result, so a caller's last frame jumps to nothing
        if self.phase == Phase::Done {
            self.flat = self.finished().positions.clone();
            return;
        }
        let mut p = self.shown();
        // Each frame at the area the run would end at now, so the floor phase and the scale steps don't show, and a
        // growing floor grows the frames smoothly
        if self.sized {
            let n = p.len() as f64;
            let centre = [
                p.iter().map(|q| q[0]).sum::<f64>() / n,
                p.iter().map(|q| q[1]).sum::<f64>() / n,
            ];
            let floor = self.grew.map_or(self.floor, |(old, at)| {
                let ease = (self.step.saturating_sub(at) as f64 / self.check_every as f64).min(1.0);
                old + (self.floor - old) * ease
            });
            let end = floor
                * math::powf(
                    self.scene.prepared.tuning.area_range,
                    1.0 - self.compactness,
                );
            let scale = (end / self.scene.shape.area(&p).max(1e-9)).sqrt();
            for q in &mut p {
                *q = [
                    centre[0] + (q[0] - centre[0]) * scale,
                    centre[1] + (q[1] - centre[1]) * scale,
                ];
            }
        }
        if let (Some(turned), Some(frame)) = (self.turned, self.frame) {
            let ease = (self.step.saturating_sub(turned.from) as f64 / turned.over as f64).min(1.0);
            // As the result: the outliers in, so they don't jump at done
            pull_outliers(&mut p, &self.scene.prepared.tuning);
            turn(&mut p, turned.angle, ease);
            stretch(&mut p, frame, ease, &self.scene.prepared.tuning);
        }
        self.flat = p
            .iter()
            .flat_map(|q| [narrow(q[0]), narrow(q[1])])
            .collect();
    }

    /// The positions under way, whatever their size.
    fn shown(&self) -> Vec<Point> {
        match &self.descent {
            Some(sgd) => sgd.positions(),
            None => self.scene.p.clone(),
        }
    }

    /// Fixes a framed run's turn once its last phase has run half its moves: [`frame_turn`] after the outliers are
    /// pulled in, as `result()` takes it. A floor phase that a main phase follows starts over, so its shape does not
    /// count; in the floor area the floor phase is the last.
    fn fix_turn(&mut self) {
        // A run from `previous` keeps the caller's frame: it doesn't turn
        let Some(frame) = self.frame.filter(|_| self.scene.pinned.is_none()) else {
            return;
        };
        let last = if self.area == Area::Floor {
            Phase::Floor
        } else {
            Phase::Main
        };
        if self.turned.is_some() || self.phase != last || self.step < self.steps / 2 {
            return;
        }
        let mut p = self.shown();
        pull_outliers(&mut p, &self.scene.prepared.tuning);
        self.turned = Some(Turned {
            angle: frame_turn(&p, frame),
            from: self.step,
            over: (self.steps / 4).max(1),
        });
    }

    /// The result of a done run, built once.
    fn finished(&self) -> &LayoutResult {
        self.finished.get_or_init(|| self.build_result())
    }
}

/// The most moves per node, below `most` and at least one, whose `schedule` fits `budget` moves, found by halving: the
/// schedule grows with them.
pub(crate) fn fitting(most: usize, budget: u64, mut schedule: impl FnMut(usize) -> u64) -> usize {
    let (mut low, mut high) = (1, most);
    while high - low > 1 {
        let mid = usize::midpoint(low, high);
        if schedule(mid) <= budget {
            low = mid;
        } else {
            high = mid;
        }
    }
    low
}

/// The sizes from `floor` up to `cap`, each `step` times the one before.
pub(crate) fn floors(floor: f64, step: f64, cap: f64) -> Vec<f64> {
    let mut all = vec![floor];
    while let Some(&last) = all.last().filter(|&&last| last < cap && step > 1.0) {
        all.push((last * step).min(cap));
    }
    all
}

/// The measures that need the energy's graph: the main node's distance from the centre and the mean sibling distance,
/// both in mean edge lengths.
fn graph_measures(m: &mut Measures, prepared: &Prepared, p: &[Point]) {
    if prepared.edges.is_empty() {
        return;
    }
    let distance = |a: usize, b: usize| math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1]);
    let mean = prepared
        .edges
        .iter()
        .map(|&[a, b]| distance(a as usize, b as usize))
        .sum::<f64>()
        / prepared.edges.len() as f64;
    if mean <= 0.0 {
        return;
    }
    let n = p.len() as f64;
    let centre = [
        p.iter().map(|q| q[0]).sum::<f64>() / n,
        p.iter().map(|q| q[1]).sum::<f64>() / n,
    ];
    let main = (0..p.len()).fold(0, |best, v| {
        if prepared.importance[v] > prepared.importance[best] {
            v
        } else {
            best
        }
    });
    m.centre = narrow(math::hypot(p[main][0] - centre[0], p[main][1] - centre[1]) / mean);
    let (mut weighted, mut total) = (0.0, 0.0);
    for (v, siblings) in prepared.siblings.iter().enumerate() {
        for &(u, alike) in siblings.iter().filter(|&&(u, _)| u as usize > v) {
            weighted += alike * distance(v, u as usize) / mean;
            total += alike;
        }
    }
    if total > 0.0 {
        m.sibling = narrow(weighted / total);
    }
}

impl Engine for Annealing {
    fn step(&mut self, n: u32) -> Step {
        for _ in 0..n {
            if self.descent.is_some() {
                self.descend();
                continue;
            }
            if self.budget.is_some_and(|budget| self.ran >= budget) {
                self.phase = Phase::Done;
            }
            if self.phase == Phase::Done {
                break;
            }
            self.anneal_one();
            // After every move, not once a call, so the turn is taken at the same move however the run is stepped
            self.fix_turn();
        }
        self.flatten();
        Step {
            energy: narrow(self.energy),
            done: self.phase == Phase::Done,
            fraction: self.progress().fraction,
        }
    }

    fn progress(&self) -> Progress {
        let done = self.phase == Phase::Done;
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            reason = "a share from 0 to 1"
        )]
        let fraction = if done || self.planned == 0 {
            1.0
        } else {
            // Below 1 until the last move: f32 rounding must not report a run done early
            (((self.ran + self.skipped) as f64 / self.planned as f64) as f32).min(0.999_999)
        };
        Progress {
            fraction,
            iterations: u32::try_from(self.ran).unwrap_or(u32::MAX),
            expected_iterations: Some(u32::try_from(self.planned).unwrap_or(u32::MAX)),
            level: 0,
            levels: 1,
        }
    }

    /// The descent's next batches, up to where the run looks at the positions.
    fn take_level(&mut self, at_least: u32) -> Option<Job> {
        let stop = self.stops().into_iter().find(|&stop| stop > self.step)?;
        let sgd = self.descent.as_mut()?;
        if self.scene.p.len() < at_least as usize {
            return None;
        }
        let job = sgd.job(&self.scene.prepared.pairs, stop - self.step)?;
        Some(Job::Descent(job))
    }

    fn level_frame(&mut self, positions: &[i32], costs: &[u64]) {
        if self.land(positions, costs) {
            self.flatten();
        }
    }

    fn give_level(&mut self, run: &LevelRun) -> bool {
        let landed = self.land(&run.positions, &run.costs);
        if landed {
            self.flatten();
        }
        landed
    }

    fn positions(&self) -> &[f32] {
        &self.flat
    }

    fn energy(&self) -> Option<f64> {
        let total = |scene: &Scene| (0..scene.prepared.n()).map(|v| scene.local(v)).sum();
        if !self.scene.stale() {
            return Some(total(&self.scene));
        }
        // While the descent runs, and before the first move, the scene holds positions alone; a done run's last scale
        // step leaves the grids to whoever asks
        (self.phase == Phase::Done).then(|| {
            let mut scene = self.scene.clone();
            scene.start_renew();
            total(&scene)
        })
    }

    fn budget(&self) -> Option<BudgetUse> {
        let own = BudgetUse {
            units: self.ran,
            planned: self.planned,
            auto: self.budget.is_none(),
            cut: self.skipped > 0 || self.budget.is_some_and(|budget| budget < self.full),
        };
        Some(self.after.map_or(own, |spent| spent.and(own)))
    }

    fn result(&self) -> LayoutResult {
        if self.phase == Phase::Done {
            return self.finished().clone();
        }
        self.build_result()
    }

    /// The last scale step to the run's own area (a run stopped in the floor phase is still at compactness 1), then
    /// the guard: a run started from `classic`'s result returns that start, scaled alike, when it stopped with more
    /// crossings than it. `result()` then runs the plain finish.
    fn finish(&mut self) {
        if self.phase == Phase::Done {
            return;
        }
        self.stopped = Some(self.progress().fraction);
        if self.descent.is_some() {
            self.steps_per_node = 0;
            self.settle();
        } else if self.sized {
            self.grow_floor();
            self.phase = Phase::Main;
            let target = self.target();
            self.scene.scale(target, 0.0, f64::INFINITY);
        }
        self.phase = Phase::Done;
        if self.started.0 == "classic" {
            let edges = &self.scene.prepared.edges;
            let count = |p: &[Point]| crossings(p, edges, &mut Budget::unlimited());
            if count(&self.start) < count(&self.scene.p) {
                self.scene.reset(self.start.clone());
                if self.sized {
                    let target = self.target();
                    self.scene.scale(target, 0.0, f64::INFINITY);
                }
            }
        }
        self.flatten();
    }
}

impl Annealing {
    fn build_result(&self) -> LayoutResult {
        let prepared = &self.scene.prepared;
        let (graph, boxes) = (&prepared.graph, &prepared.boxes);
        let n = self.scene.p.len();
        let mut p = self.scene.p.clone();
        // The projection may spend 60 % of the budget; the measures keep 40 % and whatever it leaves
        let mut budget = Budget::new(self.result_budget);
        let mut moving = budget.split(0.6);
        // A run from `previous` keeps the caller's frame: only the free nodes move apart, around the pinned ones, and
        // nothing grows, turns or fills the frame
        let pinned = self.scene.pinned.as_ref();
        let fixed = pinned.cloned().unwrap_or_else(|| vec![false; n]);
        match (self.project, self.frame) {
            (project, Some(frame)) if pinned.is_some() => {
                if let (true, Some(cap)) = (project, self.push_cap) {
                    project_in_frame(&mut p, boxes, frame, &fixed, cap, &mut moving);
                }
            }
            (true, None) if pinned.is_some() => {
                project(&mut p, graph, boxes, None, &fixed, &mut moving);
            }
            (project, Some(frame)) => {
                pull_outliers(&mut p, &prepared.tuning);
                if let Some(turned) = self.turned {
                    turn(&mut p, turned.angle, 1.0);
                    stretch(&mut p, frame, 1.0, &prepared.tuning);
                } else {
                    fill_frame(&mut p, frame, &prepared.tuning);
                }
                if let (true, Some(cap)) = (project, self.push_cap) {
                    project_in_frame(&mut p, boxes, frame, &vec![false; n], cap, &mut moving);
                }
            }
            (true, None) => {
                // Not on rings: there the distance from the focus is what the drawing says
                if self.scene.rings.is_none() {
                    let grow = room_for_edges(p.as_flattened(), 2, graph, boxes);
                    p.as_flattened_mut().iter_mut().for_each(|x| *x *= grow);
                    let mut tail = moving.split(TAIL_SHARE);
                    pull_tail(&mut p, &prepared.edges, boxes, &prepared.tuning, &mut tail);
                    moving.reclaim(&tail);
                }
                project(&mut p, graph, boxes, None, &vec![false; n], &mut moving);
            }
            (false, None) => {}
        }
        budget.reclaim(&moving);
        if self.clear == Switch::On && self.frame.is_none() {
            let room = if pinned.is_some() {
                Room::Held
            } else {
                Room::Share(SHARE)
            };
            clear_overlaps(&mut p, boxes, &fixed, room, &mut budget);
        }
        // The projection may work at the frame's scale and map back: pinned nodes end where they came, to the bit
        for v in (0..n).filter(|&v| fixed[v]) {
            p[v] = self.start[v];
        }
        let unit2 = math::powi(self.scene.edge_length, 2);
        let mut m = if self.measures {
            let mut m = measure(
                &p,
                graph,
                &prepared.pairs,
                boxes,
                self.scene.shape,
                self.scene.edge_length,
                &mut budget,
            );
            graph_measures(&mut m, prepared, &p);
            m
        } else {
            Measures::default()
        };
        let target = if self.sized {
            self.floor
                * math::powf(
                    self.scene.prepared.tuning.area_range,
                    1.0 - self.compactness,
                )
        } else {
            0.0
        };
        let per_node = |area: f64| narrow(area / (n.max(1) as f64) / unit2);
        m.target = per_node(target);
        m.floor = per_node(self.floor);
        m.steps = u32::try_from(self.ran).unwrap_or(u32::MAX);
        let outside = if target > 0.0 {
            let count = n.max(1) as f64;
            let centre = [
                p.iter().map(|q| q[0]).sum::<f64>() / count,
                p.iter().map(|q| q[1]).sum::<f64>() / count,
            ];
            let scale = target.sqrt();
            let beyond = p
                .iter()
                .filter(|q| {
                    self.scene.shape.gauge(q[0] - centre[0], q[1] - centre[1]) / scale > OUTSIDE
                })
                .count();
            u32::try_from(beyond).unwrap_or(u32::MAX)
        } else {
            0
        };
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
            group_bounds: self.scene.groups.as_ref().map_or_else(Vec::new, |term| {
                crate::grouped::bounds(&term.groups, &p, &boxes.radius)
            }),
            group: self
                .scene
                .groups
                .as_ref()
                .map(|term| term.groups.of.clone()),
            drawn_as: "",
            drawn_reason: "",
            chosen: kosmeo_core::Chosen {
                budget: self.budget(),
                ..self.chosen()
            },
            missed: missed(&m, outside),
            measures: m,
        }
    }
}

#[cfg(test)]
mod tests {
    use kosmeo_core::boxes::Boxes;
    use kosmeo_core::budget::Budget;
    use kosmeo_core::geometry::Point;
    use kosmeo_core::measure::hard_overlaps;
    use kosmeo_core::project::project;
    use kosmeo_core::{Graph, GraphInput, LayoutOptions, LayoutResult, Preset, Start};

    use super::Pace;
    use crate::create;
    use crate::prepared::Prepared;

    #[test]
    fn a_pace_reaches_the_end_of_each_phase_by_its_share_of_the_cap() {
        let mut pace = Pace::new(1_000);
        // A floor phase of 30 of the run's 130 moves, after a setup of 100: 900 x 30 / 130 = 207 units, an eighth free
        pace.begin(100, 30, 130);
        assert_eq!(pace.reached(125, 30), 0);
        assert!((12..=16).contains(&pace.reached(215, 30)));
        assert_eq!(pace.reached(307, 30), 30);
        // The main phase has the rest
        pace.begin(307, 100, 100);
        assert_eq!(pace.reached(1_000, 100), 100);
        assert_eq!(pace.reached(u64::MAX, 100), 100);
        // Nothing left: the phase ends at its first move
        pace.begin(1_200, 100, 100);
        assert_eq!(pace.reached(1_201, 100), 100);
        // No product wraps
        let mut wide = Pace::new(u64::MAX);
        wide.begin(0, u64::MAX, u64::MAX);
        assert_eq!(wide.reached(1, u64::MAX), 0);
        assert_eq!(wide.reached(u64::MAX, u64::MAX), u64::MAX);
    }

    fn complete(n: u32) -> GraphInput {
        let edges = (0..n)
            .flat_map(|a| (a + 1..n).map(move |b| [a, b]))
            .collect();
        GraphInput {
            caption: Some(vec![[54.0, 12.0]; n as usize]),
            ..GraphInput::new(n, edges)
        }
    }

    fn options(compactness: f32) -> LayoutOptions {
        LayoutOptions {
            compactness: Some(compactness),
            steps_per_node: 30,
            start: Start::Spectral,
            project: false,
            ..LayoutOptions::preset(Preset::Kosmeo)
        }
    }

    fn run(input: &GraphInput, options: &LayoutOptions) -> LayoutResult {
        let mut engine = create(input, options).expect("the energy presets are built");
        while !engine.step(1000).done {}
        engine.result()
    }

    fn points(result: &LayoutResult) -> Vec<Point> {
        result
            .positions
            .as_chunks::<2>()
            .0
            .iter()
            .map(|xy| [f64::from(xy[0]), f64::from(xy[1])])
            .collect()
    }

    #[test]
    fn the_same_seed_gives_the_same_positions() {
        let input = complete(6);
        let bits = |r: LayoutResult| r.positions.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert_eq!(
            bits(run(&input, &options(0.3))),
            bits(run(&input, &options(0.3)))
        );
    }

    #[test]
    fn compactness_1_ends_clean_after_the_projection() {
        let input = complete(6);
        let (graph, boxes) = (
            Graph::new(&input),
            Boxes::new(&input, &kosmeo_core::options::Tuning::DEFAULT),
        );
        let mut p = points(&run(&input, &options(1.0)));
        project(
            &mut p,
            &graph,
            &boxes,
            None,
            &[false; 6],
            &mut Budget::unlimited(),
        );
        assert_eq!(
            hard_overlaps(&p, &graph, &boxes, &mut Budget::unlimited()),
            0
        );
    }

    #[test]
    fn a_floor_cap_of_one_keeps_the_estimate() {
        let input = complete(6);
        let capped = LayoutOptions {
            floor_cap: 1.0,
            ..options(1.0)
        };
        let estimate = crate::optimise::anneal::min_area(&Prepared::new(&input), 55.0)
            / 6.0
            / kosmeo_core::math::powi(55.0_f64, 2);
        let floor = f64::from(run(&input, &capped).measures.floor);
        assert!(
            (floor - estimate).abs() < 1e-4 * estimate,
            "{floor} against {estimate}"
        );
    }

    #[test]
    fn area_lands_on_target() {
        let m = run(&complete(6), &options(0.3)).measures;
        assert!(
            (m.area - m.target).abs() < 1e-4 * m.target,
            "{} against {}",
            m.area,
            m.target
        );
    }

    #[test]
    fn stepping_in_pieces_equals_one_run() {
        let input = complete(5);
        let whole = run(&input, &options(0.3)).positions;
        let mut engine = create(&input, &options(0.3)).expect("built");
        while !engine.step(7).done {}
        assert_eq!(engine.result().positions, whole);
    }

    #[test]
    fn a_graph_with_no_edges_lays_out() {
        let result = run(&GraphInput::new(4, vec![]), &options(0.3));
        assert!(result.positions.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn the_planar_start_runs_without_given_positions() {
        let planar = LayoutOptions {
            start: Start::Preset,
            ..options(0.3)
        };
        let run = create(&complete(4), &planar).expect("the planar start is built");
        assert!(run.positions().iter().all(|x| x.is_finite()));
    }

    #[test]
    fn a_budget_of_moves_shortens_the_schedule_and_never_passes_it() {
        let input = GraphInput::new(40, kosmeo_test_graphs::gnm(40, 80));
        let run = |budget| {
            let options = LayoutOptions {
                budget,
                steps_per_node: 50,
                ..LayoutOptions::preset(Preset::Kosmeo)
            };
            let mut engine = create(&input, &options).unwrap();
            while !engine.step(100).done {}
            engine.result().chosen.budget.unwrap()
        };
        let auto = run(kosmeo_core::WorkBudget::Auto);
        assert!(
            auto.auto && !auto.cut && auto.units == auto.planned,
            "{auto:?}"
        );
        // Under the schedule: fewer moves per node, the whole schedule annealed; below one per node, a stop
        for budget in [auto.units / 3, 10] {
            let cut = run(kosmeo_core::WorkBudget::Units(budget));
            assert!(
                cut.cut && !cut.auto && cut.units <= budget && cut.planned <= budget,
                "{cut:?}"
            );
        }
        assert_eq!(run(kosmeo_core::WorkBudget::Units(10)).units, 10);
        let more = run(kosmeo_core::WorkBudget::Units(auto.units * 2));
        assert_eq!((more.units, more.cut), (auto.units, false));
    }

    /// The best-fit turn between two frames about their centres (Procrustes), in degrees.
    fn turn_between(a: &[f32], b: &[f32]) -> f64 {
        let centre = |p: &[f32]| {
            let n = (p.len() / 2) as f64;
            p.as_chunks::<2>().0.iter().fold([0.0, 0.0], |sum, q| {
                [sum[0] + f64::from(q[0]) / n, sum[1] + f64::from(q[1]) / n]
            })
        };
        let (ca, cb) = (centre(a), centre(b));
        let (mut cross, mut dot) = (0.0, 0.0);
        for (p, q) in a.as_chunks::<2>().0.iter().zip(b.as_chunks::<2>().0) {
            let from = [f64::from(p[0]) - ca[0], f64::from(p[1]) - ca[1]];
            let to = [f64::from(q[0]) - cb[0], f64::from(q[1]) - cb[1]];
            cross += from[0] * to[1] - from[1] * to[0];
            dot += from[0] * to[0] + from[1] * to[1];
        }
        kosmeo_core::math::atan2(cross, dot).abs().to_degrees()
    }

    #[test]
    fn a_framed_runs_last_frame_is_turned_as_its_result_and_the_done_frame_is_the_result() {
        let input = GraphInput::new(120, kosmeo_test_graphs::gnm(120, 240));
        for preset in [Preset::Kosmeo, Preset::Springs] {
            let options = LayoutOptions {
                frame: Some([1280.0, 800.0]),
                steps_per_node: 30,
                ..LayoutOptions::preset(preset)
            };
            let mut engine = create(&input, &options).expect("built");
            let mut before = engine.positions().to_vec();
            while !engine.step(50).done {
                before = engine.positions().to_vec();
            }
            let result = engine.result().positions;
            assert_eq!(
                engine.positions(),
                result.as_slice(),
                "{preset:?}: the done frame is the result"
            );
            let angle = turn_between(&before, &result);
            assert!(
                angle < 1.0,
                "{preset:?}: the last frame is {angle} degrees off the result"
            );
        }
    }
}
