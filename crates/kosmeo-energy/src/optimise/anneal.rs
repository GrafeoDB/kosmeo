//! Annealing (design section 6.2): one node at a time, scored on the terms it touches, accepted by the Metropolis
//! rule under a falling temperature, alternating with the scale step to the target area; the size floor grows while a
//! round leaves overlaps the projection can't clear without tangling. Ported from `layout` in `lab/energy.py`.

use kosmeo_core::math;
use std::f64::consts::TAU;

use kosmeo_core::budget::{Budget, ROOM_BUDGET};
use kosmeo_core::geometry::Point;
use kosmeo_core::measure::{crossings, hard_overlaps, measure};
use kosmeo_core::output::{LayoutResult, Measures};
use kosmeo_core::project::{fill_frame, missed, project, project_in_frame, pull_outliers};
use kosmeo_core::rng::Rng;
use kosmeo_core::{Engine, Step};

use crate::prepared::Prepared;
use crate::scene::Scene;
use crate::terms::DELTA_NODE;

/// Compactness 0 is this many times the size floor, geometric in between (design section 4.4).
pub const RANGE: f64 = 3.60;
/// How much the size floor grows after a round without room.
pub const FLOOR_STEP: f64 = 1.1;
/// The share of the steps a run below compactness 1 spends first at compactness 1, to learn the floor.
pub const FLOOR_PHASE: f64 = 0.3;
/// Room checks per run, spread evenly (coordinator ruling 2026-11-30): 1.1^24 = 9.8, enough to reach an 8x cap.
pub const FLOOR_CHECKS: usize = 24;
/// The start is shrunk to this before the first scale step, so the layout grows into its size.
const START_SCALE: f64 = 0.6;
/// How far a move may jump at the start, in edge lengths; it shrinks to 0.07 over the run.
const REACH: f64 = 1.6;
/// Scale steps per run.
const ROUNDS: usize = 8;
/// Nodes outside the shape by more than this are reported as missing the shape goal.
const OUTSIDE: f64 = 1.05;

/// The area the node boxes need, each grown by the node clearance: the size floor's starting estimate.
pub fn min_area(prepared: &Prepared, edge_length: f64) -> f64 {
    let gap = DELTA_NODE * edge_length;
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
    /// The candidate checks the projection and the measures may spend.
    pub result_budget: u64,
    /// The stage the layout will be fitted to, in drawn units, if any.
    pub frame: Option<[f64; 2]>,
    /// With a frame, the push's cap in radii, if it pushes at all.
    pub push_cap: Option<f64>,
    /// Whether the full measures are taken.
    pub measures: bool,
}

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
    start: Vec<Point>,
    seed: u64,
    rng: Rng,
    phase: Phase,
    compactness: f64,
    steps_per_node: usize,
    steps: usize,
    step: usize,
    every: usize,
    check_every: usize,
    floor: f64,
    cap: f64,
    sized: bool,
    project: bool,
    result_budget: u64,
    frame: Option<[f64; 2]>,
    push_cap: Option<f64>,
    measures: bool,
    ran: u64,
    energy: f64,
    flat: Vec<f32>,
}

impl Annealing {
    /// A run from the scene's positions. Below compactness 1 it first learns the size floor (design section 4.4).
    pub fn new(
        scene: Scene,
        compactness: f64,
        steps_per_node: u32,
        floor_cap: f64,
        seed: u64,
        finish: Finish,
    ) -> Self {
        let estimate = min_area(&scene.prepared, scene.edge_length);
        let sized = scene.p.len() > 1;
        let start = scene.p.clone();
        let mut run = Self {
            scene,
            start,
            seed,
            rng: Rng::new(seed),
            phase: if sized && compactness < 1.0 {
                Phase::Floor
            } else {
                Phase::Main
            },
            compactness,
            steps_per_node: steps_per_node as usize,
            steps: 0,
            step: 0,
            every: 1,
            check_every: 1,
            floor: estimate,
            cap: floor_cap * estimate,
            sized,
            project: finish.project,
            result_budget: finish.result_budget,
            frame: finish.frame,
            push_cap: finish.push_cap,
            measures: finish.measures,
            ran: 0,
            energy: 0.0,
            flat: Vec::new(),
        };
        run.begin();
        run.flatten();
        run
    }

    fn target(&self) -> f64 {
        let compactness = if self.phase == Phase::Floor {
            1.0
        } else {
            self.compactness
        };
        self.floor * math::powf(RANGE, 1.0 - compactness)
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
                    centre[0] + (q[0] - centre[0]) * START_SCALE,
                    centre[1] + (q[1] - centre[1]) * START_SCALE,
                ];
            }
        }
        self.scene.reset(p);
        self.rng = Rng::new(self.seed);
        self.energy = 0.0;
        let per_node = if self.phase == Phase::Floor {
            // Rounded share of the steps, at least one per node
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a small positive step count"
            )]
            let share = (self.steps_per_node as f64 * FLOOR_PHASE).round() as usize;
            share.max(1)
        } else {
            self.steps_per_node
        };
        self.steps = per_node * self.scene.p.len();
        self.step = 0;
        self.every = (self.steps / ROUNDS).max(1);
        self.check_every = (self.steps / FLOOR_CHECKS).max(1);
        if self.steps == 0 {
            self.finish_phase();
        }
    }

    /// The last scale step of a phase, then the next phase.
    fn finish_phase(&mut self) {
        if self.sized {
            self.grow_floor();
            let target = self.target();
            self.scene.rescale(target, 0.0, f64::INFINITY);
        }
        match self.phase {
            Phase::Floor => {
                self.phase = Phase::Main;
                self.begin();
            }
            Phase::Main | Phase::Done => self.phase = Phase::Done,
        }
    }

    /// After a round: is there room? The projection, on a copy, must clear every hard overlap adding at most
    /// max(2, 10 % of the crossings) crossings; otherwise the floor grows, up to its cap. The check spends at most
    /// [`ROOM_BUDGET`] candidate checks, so a step stays bounded; a check that runs out finds no room. Returns whether
    /// it grew.
    fn grow_floor(&mut self) -> bool {
        // The floor belongs to compactness 1: learned in the floor phase (or a run at 1), then fixed
        if self.phase == Phase::Main && self.compactness < 1.0 {
            return false;
        }
        let prepared = &self.scene.prepared;
        let (graph, boxes) = (&prepared.graph, &prepared.boxes);
        let mut budget = Budget::new(ROOM_BUDGET);
        if hard_overlaps(&self.scene.p, graph, boxes, &mut budget) == 0 && !budget.ran_out() {
            return false;
        }
        let mut copy = self.scene.p.clone();
        let fixed = vec![false; copy.len()];
        let before = crossings(&self.scene.p, &prepared.edges, &mut budget);
        project(&mut copy, graph, boxes, None, &fixed, &mut budget);
        let clean = hard_overlaps(&copy, graph, boxes, &mut budget) == 0;
        let after = crossings(&copy, &prepared.edges, &mut budget);
        if let (Some(before), Some(after)) = (before, after)
            && clean
            && !budget.ran_out()
            && f64::from(after.saturating_sub(before)) <= (0.1 * f64::from(before)).max(2.0)
        {
            return false;
        }
        let grown = (self.floor * FLOOR_STEP).min(self.cap);
        let changed = grown > self.floor;
        self.floor = grown;
        changed
    }

    /// One move: a node jumps (a leaf sometimes into its neighbour's widest gap), kept when the energy falls or by the
    /// Metropolis rule; a scale step every `every` moves.
    fn anneal_one(&mut self) {
        if self.sized && self.step > 0 && self.step.is_multiple_of(self.check_every) {
            self.grow_floor();
        }
        if self.sized && self.step.is_multiple_of(self.every) {
            let target = self.target();
            self.scene.rescale(target, 0.8, 1.25);
        }
        let v = self.rng.below(self.scene.p.len());
        let progress = self.step as f64 / self.steps as f64;
        let old = self.scene.p[v];
        let before = self.scene.local(v);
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
            self.scene.p[v] = [
                at[0] + unit * math::cos(turn),
                at[1] + unit * math::sin(turn),
            ];
        } else {
            let jump = unit * (0.07 + REACH * (1.0 - progress));
            let dx = (2.0 * self.rng.next_f64() - 1.0) * jump;
            let dy = (2.0 * self.rng.next_f64() - 1.0) * jump;
            self.scene.p[v] = [old[0] + dx, old[1] + dy];
        }
        let worse = self.scene.local(v) - before;
        let heat = if progress > 0.8 {
            0.0
        } else {
            4.0 * math::powf(0.005_f64, progress / 0.8)
        };
        if worse > 0.0 && (heat == 0.0 || self.rng.next_f64() >= math::exp(-worse / heat)) {
            self.scene.p[v] = old;
        } else {
            self.scene.moved(v, old);
            self.energy += worse;
        }
        self.step += 1;
        self.ran += 1;
        if self.step == self.steps {
            self.finish_phase();
        }
    }

    fn flatten(&mut self) {
        self.flat = self
            .scene
            .p
            .iter()
            .flat_map(|q| [narrow(q[0]), narrow(q[1])])
            .collect();
    }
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
            if self.phase == Phase::Done {
                break;
            }
            self.anneal_one();
        }
        self.flatten();
        Step {
            energy: narrow(self.energy),
            done: self.phase == Phase::Done,
        }
    }

    fn positions(&self) -> &[f32] {
        &self.flat
    }

    fn result(&self) -> LayoutResult {
        let prepared = &self.scene.prepared;
        let (graph, boxes) = (&prepared.graph, &prepared.boxes);
        let n = self.scene.p.len();
        let mut p = self.scene.p.clone();
        // The projection may spend 60 % of the budget; the measures keep 40 % and whatever it leaves
        let mut budget = Budget::new(self.result_budget);
        let mut moving = budget.split(0.6);
        match (self.project, self.frame) {
            (project, Some(frame)) => {
                pull_outliers(&mut p);
                fill_frame(&mut p, frame);
                if let (true, Some(cap)) = (project, self.push_cap) {
                    project_in_frame(&mut p, boxes, frame, &vec![false; n], cap, &mut moving);
                }
            }
            (true, None) => {
                project(&mut p, graph, boxes, None, &vec![false; n], &mut moving);
            }
            (false, None) => {}
        }
        budget.reclaim(&moving);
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
            self.floor * math::powf(RANGE, 1.0 - self.compactness)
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
            group_bounds: Vec::new(),
            drawn_as: "",
            drawn_reason: "",
            chosen: kosmeo_core::Chosen::default(),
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

    use crate::create;
    use crate::prepared::Prepared;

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
        let (graph, boxes) = (Graph::new(&input), Boxes::new(&input));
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
}
