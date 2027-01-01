//! `kosmeo`, `stress` and `springs` in 3D: the plane's energy and annealing with a third free coordinate. The same
//! start band (below [`crate::AUTO_BAND`] nodes 3D Pivot MDS and one phase, from it `classic`'s 3D result and the floor phase
//! alone), the same single-node moves under the same falling temperature, scale steps and room checks, `finish()` and
//! guard, frames at the end's size. Areas become volumes: the target is a ball, and every area ratio of the plane
//! (the compactness range, the floor's step and cap) is taken to the power 1.5, so a layout grows by the same lengths.
//! The terms that keep their meaning in space keep their weights: edge length, centre, siblings, stress, repulsion,
//! node clearance between spheres, node-edge clearance from a sphere's rim and edge-edge clearance between segments.
//! Edges don't cross in space, so the two clearances carry the plane's goal against clutter at their own weights
//! (the crossing term's weight added to either drew more clutter, not less: the run froze sooner). Shape's 3D form
//! is the ball term (`ball_weight`, 1,000 unless tuned); angles, captions and the crossing terms have no 3D form and are left out.

use std::cell::{Cell, OnceCell};
use std::f64::consts::{PI, TAU};

use kosmeo_core::budget::{Budget, ROOM_BUDGET};
use kosmeo_core::clear::{Room, SHARE, clear_overlaps};
use kosmeo_core::engine::{Job, LevelRun};
use kosmeo_core::geometry::phi;
use kosmeo_core::grid3::{Grid3, point_segment, segment_segment};
use kosmeo_core::measure3::{self, Point3};
use kosmeo_core::output::{LayoutResult, Measures};
use kosmeo_core::project::{TAIL_STEPS, missed, room_for_edges, tail_checks};
use kosmeo_core::rng::Rng;
use kosmeo_core::sphere;
use kosmeo_core::{
    BudgetUse, Chosen, Engine, GraphInput, LayoutOptions, Preset, Progress, Result, Start, Step,
    Switch, Term, WorkBudget, math,
};
use kosmeo_multilevel::run::{Space as Spheres, separate_spheres};
use kosmeo_multilevel::space::in_ball;

use crate::optimise::anneal::{FLOOR_CHECKS, OUTSIDE, Pace, ROOM_SHARE, TAIL_SHARE, fitting};
use crate::optimise::sgd::Sgd;
use crate::prepared::Prepared;
use crate::presets::{PresetStart, Settings};
use crate::start::parts::around_in_space;
use crate::start::pivot_mds::pivot_mds3;
use crate::terms::stress::pull;
use crate::weights::Weights;

/// A plane area ratio as a volume ratio: the same growth in length.
fn cubed(ratio: f64) -> f64 {
    math::powf(ratio, 1.5)
}

fn sub(a: &Point3, b: &Point3) -> Point3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn size(a: &Point3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn mean(p: &[Point3]) -> Point3 {
    let n = p.len().max(1) as f64;
    std::array::from_fn(|axis| p.iter().map(|q| q[axis]).sum::<f64>() / n)
}

/// The volume the nodes fill: the ball whose mean squared radius theirs is (a full ball's is 3/5 of its radius
/// squared), from 20 nodes up without the farthest `share` of them, so a node that wandered off doesn't shrink the
/// rest at the next scale step.
fn volume(p: &[Point3], share: f64) -> f64 {
    let c = mean(p);
    let mut far: Vec<f64> = p.iter().map(|q| math::powi(size(&sub(q, &c)), 2)).collect();
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small share of a node count"
    )]
    if far.len() >= 20 {
        far.sort_by(f64::total_cmp);
        far.truncate(far.len() - (far.len() as f64 * share).ceil() as usize);
    }
    let spread = far.iter().sum::<f64>() / far.len().max(1) as f64;
    4.0 / 3.0 * PI * math::powf(5.0 / 3.0 * spread, 1.5)
}

/// The volume the node spheres need, each in a cube its diameter plus the node clearance wide: the size floor's
/// starting estimate.
fn min_volume(prepared: &Prepared, edge_length: f64) -> f64 {
    let gap = prepared.tuning.delta_node * edge_length;
    prepared
        .boxes
        .radius
        .iter()
        .map(|r| math::powi(2.0 * r + gap, 3))
        .sum()
}

/// `p` scaled about its middle by `scale`.
fn scale_about(p: &mut [Point3], scale: f64) {
    let c = mean(p);
    for q in p {
        *q = std::array::from_fn(|axis| c[axis] + (q[axis] - c[axis]) * scale);
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "positions and measures are reported in f32; layouts stay far inside its range"
)]
fn narrow(value: f64) -> f32 {
    value as f32
}

/// The ball term's weight, the 3D form of `shape`: each node past the radius of the ball the layout fills pays the
/// square of how far past, so the outline holds round without charging any axis (a sparse or disconnected graph spread
/// into a slab without it). The same on every 3D energy preset, whatever the preset's plane shape weight; the
/// caller's `shape` dial or raw weight turns it.
#[cfg(test)]
const BALL: f64 = kosmeo_core::options::Tuning::DEFAULT.ball_weight;

/// The weights of the terms that have a 3D form, the ball's last.
fn weights_in_space(weights: &Weights, options: &LayoutOptions) -> [f64; 9] {
    let ball = Weights::default()
        .with(Term::Shape, options.tuning.ball_weight)
        .dials(&options.dials)
        .raw(&options.term_weights)
        .get(Term::Shape);
    [
        weights.get(Term::Length),
        weights.get(Term::Centre),
        weights.get(Term::Sibling),
        weights.get(Term::Stress),
        weights.get(Term::Node),
        weights.get(Term::NodeEdge),
        weights.get(Term::Repel),
        weights.get(Term::EdgeEdge),
        ball,
    ]
}

const LENGTH: usize = 0;
const CENTRE: usize = 1;
const SIBLING: usize = 2;
const STRESS: usize = 3;
const NODE: usize = 4;
const NODE_EDGE: usize = 5;
const REPEL: usize = 6;
const EDGE_EDGE: usize = 7;
const BALL_TERM: usize = 8;

/// The energy's state in space: [`crate::scene::Scene`]'s, with spheres for boxes and cubes for cells.
#[derive(Clone)]
struct Scene3 {
    prepared: Prepared,
    p: Vec<Point3>,
    /// The weights by the slots above.
    w: [f64; 9],
    edge_length: f64,
    centre: Point3,
    /// The radius of the ball the layout fills (as [`volume`]'s, all nodes counted).
    ball: f64,
    /// The layout's own unit: the slope of drawn distance on hops (as the plane's).
    unit: f64,
    /// How far the queries reach: a node's sphere to another's, past the node clearance; a node's sphere to an edge,
    /// past the node-edge clearance; an edge to another, the edge-edge clearance.
    reach: [f64; 3],
    nodes: Grid3,
    lines: Grid3,
    /// Whether what the terms read follows the positions as they are (see [`Scene3::renew`]).
    renewed: bool,
    /// As the plane's: the cubes and listings the grid queries looked at and the node pairs compared.
    work: Cell<u64>,
    /// As the plane's: for a run from `previous`, per node, whether it keeps its position.
    pinned: Option<Vec<bool>>,
}

impl Scene3 {
    /// At positions `p` alone: no term may be read before [`Scene3::renew`]. A large layout's edges take hundreds of MB
    /// in the grid, so a run that only descends never files them.
    fn new(prepared: Prepared, p: Vec<Point3>, w: [f64; 9], edge_length: f64) -> Self {
        let largest = prepared.boxes.radius.iter().copied().fold(0.0, f64::max);
        let reach = [
            2.0 * largest + prepared.tuning.delta_node * edge_length,
            largest + prepared.tuning.delta_node_edge * edge_length,
            prepared.tuning.delta_edge_edge * edge_length,
        ];
        Self {
            prepared,
            p,
            w,
            edge_length,
            centre: [0.0; 3],
            ball: 0.0,
            unit: edge_length,
            reach,
            nodes: Grid3::new(1.0, 0),
            lines: Grid3::new(1.0, 0),
            renewed: false,
            work: Cell::new(0),
            pinned: None,
        }
    }

    fn spend(&self, looked: u64) {
        self.work.set(self.work.get() + looked);
    }

    fn ends(&self, e: usize) -> [Point3; 2] {
        self.prepared.edges[e].map(|end| self.p[end as usize])
    }

    fn distance(&self, a: usize, b: usize) -> f64 {
        size(&sub(&self.p[a], &self.p[b]))
    }

    /// What the terms read beside the positions, from the positions as they are.
    fn renew(&mut self) {
        self.centre = mean(&self.p);
        let spread = self
            .p
            .iter()
            .map(|q| math::powi(size(&sub(q, &self.centre)), 2))
            .sum::<f64>()
            / self.p.len().max(1) as f64;
        self.ball = (5.0 / 3.0 * spread).sqrt();
        self.unit = self.regress();
        // Cubes as wide as the node query's reach, and twice the edge query's (so it searches one cube around)
        self.nodes = Grid3::new(self.reach[0], self.p.len());
        self.lines = Grid3::new(2.0 * self.reach[2], self.prepared.edges.len());
        for (v, q) in (0..).zip(&self.p) {
            self.nodes.insert(v, q, q);
        }
        for e in 0..self.prepared.edges.len() {
            let [a, b] = self.ends(e);
            self.lines.insert(index(e), &a, &b);
        }
        self.spend((self.p.len() + self.prepared.edges.len()) as u64);
        self.renewed = true;
    }

    /// The scale step: the uniform scale about the middle that brings the volume to `target`, held between `low` and
    /// `high`, of the positions alone: no term may be read before [`Scene3::renew`].
    fn scale(&mut self, target: f64, low: f64, high: f64) {
        let scale = math::powf(
            target / volume(&self.p, self.prepared.tuning.outlier_share).max(1e-9),
            1.0 / 3.0,
        )
        .clamp(low, high);
        scale_about(&mut self.p, scale);
        self.renewed = false;
    }

    /// Node `v` moved from `old` to where it is now, and the move is kept: it and its edges move in the grids.
    fn moved(&mut self, v: usize, old: Point3) {
        let new = self.p[v];
        self.nodes.remove(index(v), &old, &old);
        self.nodes.insert(index(v), &new, &new);
        for &e in &self.prepared.incident[v] {
            let [a, b] = self.prepared.edges[e as usize].map(|end| end as usize);
            let other = self.p[if a == v { b } else { a }];
            let (from, to) = if a == v { (old, other) } else { (other, old) };
            self.lines.remove(e, &from, &to);
            let [a, b] = self.ends(e as usize);
            self.lines.insert(e, &a, &b);
        }
    }

    /// As [`crate::scene::Scene::regress`].
    fn regress(&self) -> f64 {
        let (mut above, mut below, mut pairs) = (0.0, 0.0, 0);
        for a in 0..self.prepared.n() {
            self.prepared.pairs.each(&self.prepared.graph, a, |b, hop| {
                if b > a {
                    above += self.distance(a, b) / f64::from(hop);
                    below += 1.0;
                    pairs += 1;
                }
            });
        }
        self.spend(pairs);
        let unit = above / below;
        if below > 0.0 && unit > 0.0 {
            unit
        } else {
            self.edge_length
        }
    }

    /// The length of `v`'s edges, as the plane's `length` sums them. One copy for every [`Scene3::score`], as `stress`.
    #[inline(never)]
    fn length(&self, v: usize) -> f64 {
        let prepared = &self.prepared;
        let pulls = prepared.incident[v].iter().map(|&edge| {
            let ends = prepared.edges[edge as usize];
            let drawn = self.distance(ends[0] as usize, ends[1] as usize);
            pull(&prepared.graph, ends, drawn, self.unit, self.edge_length)
        });
        pulls.sum()
    }

    /// As the plane's `stress`.
    #[inline(never)]
    fn stress(&self, v: usize) -> f64 {
        let (mut sum, mut looked) = (0.0, 0);
        self.prepared.pairs.each(&self.prepared.graph, v, |u, hop| {
            let want = self.unit * f64::from(hop);
            sum += math::powi((self.distance(v, u) - want) / want, 2);
            looked += 1;
        });
        self.spend(looked);
        sum
    }

    /// Node `v`'s local energy where it is now, the terms in the plane's order; `None` once `stop` says so.
    fn score(&self, v: usize, stop: impl Fn(f64) -> bool) -> Option<f64> {
        let (weight, prepared) = (&self.w, &self.prepared);
        let norm = &prepared.norm;
        let radius = &prepared.boxes.radius;
        let mut energy = 0.0;
        macro_rules! add {
            ($value:expr) => {{
                energy += $value;
                if stop(energy) {
                    return None;
                }
            }};
        }
        let at = self.p[v];
        let unit2 = self.unit * self.unit;
        if weight[LENGTH] != 0.0 {
            add!(weight[LENGTH] * self.length(v) / self.edge_length / norm.edges);
        }
        if weight[BALL_TERM] != 0.0 {
            let out = (size(&sub(&at, &self.centre)) - self.ball).max(0.0);
            add!(weight[BALL_TERM] * out * out / unit2 / self.p.len() as f64);
        }
        if weight[CENTRE] != 0.0 {
            let far = math::powi(size(&sub(&at, &self.centre)), 2);
            add!(weight[CENTRE] * prepared.importance[v] * far / unit2 / norm.importance);
        }
        if weight[SIBLING] != 0.0 {
            self.spend(prepared.siblings[v].len() as u64);
            let sum: f64 = prepared.siblings[v]
                .iter()
                .map(|&(u, alike)| {
                    alike * math::powi((self.distance(v, u as usize) / self.unit - 1.0).max(0.0), 2)
                })
                .sum();
            add!(weight[SIBLING] * sum / norm.sibling);
        }
        if weight[STRESS] != 0.0 {
            add!(weight[STRESS] * self.stress(v) / norm.pairs);
        }
        let mut near = Vec::new();
        if weight[NODE] != 0.0 {
            let delta = self.prepared.tuning.delta_node * self.edge_length;
            self.spend(self.nodes.near(&at, &at, self.reach[0], &mut near));
            let sum: f64 = near
                .iter()
                .map(|&u| u as usize)
                .filter(|&u| u != v)
                .map(|u| {
                    phi(
                        (self.distance(v, u) - radius[v] - radius[u]).max(0.0),
                        delta,
                    )
                })
                .sum();
            add!(weight[NODE] * sum / norm.nodes);
        }
        if weight[NODE_EDGE] != 0.0 {
            let delta = self.prepared.tuning.delta_node_edge * self.edge_length;
            let rim = |u: usize, a: &Point3, b: &Point3| {
                phi(
                    (point_segment(&self.p[u], a, b) - radius[u]).max(0.0),
                    delta,
                )
            };
            let mut sum = 0.0;
            self.spend(self.lines.near(&at, &at, self.reach[1], &mut near));
            for &edge in &near {
                let [a, b] = prepared.edges[edge as usize].map(|end| end as usize);
                if a != v && b != v {
                    sum += rim(v, &self.p[a], &self.p[b]);
                }
            }
            for &edge in &prepared.incident[v] {
                let [a, b] = prepared.edges[edge as usize].map(|end| end as usize);
                let (from, to) = (&self.p[a], &self.p[b]);
                self.spend(self.nodes.near(from, to, self.reach[1], &mut near));
                for &u in &near {
                    let u = u as usize;
                    if u != a && u != b {
                        sum += rim(u, &self.p[a], &self.p[b]);
                    }
                }
            }
            add!(weight[NODE_EDGE] * sum / norm.nodes);
        }
        if weight[REPEL] != 0.0 {
            self.spend(prepared.n() as u64);
            let floor = 0.1 * self.unit;
            let sum: f64 = (0..prepared.n())
                .filter(|&u| u != v)
                .map(|u| self.unit / self.distance(v, u).max(floor))
                .sum();
            add!(weight[REPEL] * sum / norm.all_pairs);
        }
        if weight[EDGE_EDGE] != 0.0 {
            let delta = self.prepared.tuning.delta_edge_edge * self.edge_length;
            let mut sum = 0.0;
            for &edge in &prepared.incident[v] {
                let [a, b] = prepared.edges[edge as usize];
                let (pa, pb) = (self.p[a as usize], self.p[b as usize]);
                self.spend(self.lines.near(&pa, &pb, self.reach[2], &mut near));
                for &other in &near {
                    let [from, to] = prepared.edges[other as usize];
                    if from != a && from != b && to != a && to != b {
                        sum += phi(
                            segment_segment(&pa, &pb, &self.p[from as usize], &self.p[to as usize]),
                            delta,
                        );
                    }
                }
            }
            add!(weight[EDGE_EDGE] * sum / norm.edges);
        }
        Some(energy)
    }

    /// The clutter the room check and the guard count: nodes near edges and edges near edges, at the clearances;
    /// `None` when the count passes [`ROOM_BUDGET`] checks.
    fn clutter(&self, p: &[Point3]) -> Option<u32> {
        let gaps = [
            self.prepared.tuning.delta_node_edge * self.edge_length,
            self.prepared.tuning.delta_edge_edge * self.edge_length,
        ];
        let mut budget = Budget::new(ROOM_BUDGET);
        let [nodes, edges] = measure3::clutter(
            p,
            &self.prepared.edges,
            &self.prepared.boxes.radius,
            gaps,
            &mut budget,
        );
        self.spend(ROOM_BUDGET - budget.left());
        (!budget.ran_out()).then_some(nodes + edges)
    }
}

fn index(v: usize) -> u32 {
    u32::try_from(v).expect("node and edge indices come from u32 counts")
}

/// Where a run is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Floor,
    Main,
    Done,
}

/// How a run reaches its volume, as [`crate::optimise::anneal::Area`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Area {
    Schedule,
    One,
    Floor,
}

impl Area {
    fn name(self) -> &'static str {
        match self {
            Self::Schedule => "schedule",
            Self::One => "one",
            Self::Floor => "floor",
        }
    }
}

/// A layout in space annealed in steps: [`crate::optimise::anneal::Annealing`] without frames and crossings.
struct Annealing3 {
    scene: Scene3,
    /// As the plane's: `stress`'s descent, counted by `step` and `steps` while it runs.
    descent: Option<Sgd<3>>,
    start: Vec<Point3>,
    seed: u64,
    rng: Rng,
    phase: Phase,
    compactness: f64,
    steps_per_node: usize,
    steps: usize,
    step: usize,
    /// As the plane's: the step before this one.
    last: usize,
    every: usize,
    check_every: usize,
    floor: f64,
    grew: Option<(f64, usize)>,
    cap: f64,
    sized: bool,
    area: Area,
    started: (&'static str, Option<&'static str>),
    /// Whether a last pass clears the overlaps left.
    clear: Switch,
    result_budget: u64,
    measures: bool,
    ran: u64,
    planned: u64,
    /// As the plane's: a numeric budget of moves, the moves of the whole schedule, what the classic start spent, the
    /// cap on the run's work and the moves it skipped.
    budget: Option<u64>,
    full: u64,
    after: Option<BudgetUse>,
    pace: Option<Pace>,
    skipped: u64,
    energy: f64,
    flat: Vec<f32>,
    finished: OnceCell<LayoutResult>,
    stopped: Option<f32>,
}

/// Whether every term but `stress` has the preset's own weight in space, as the plane's [`crate::plain`], with the
/// ball's weight, which has an option of its own: the descent then leaves the annealing nothing to do.
pub(crate) fn plain(settings: &Settings, options: &LayoutOptions) -> bool {
    let w = weights_in_space(&crate::weights(settings, options), options);
    let preset = LayoutOptions::preset(options.preset);
    let own = weights_in_space(&crate::weights(settings, &preset), &preset);
    (0..w.len()).all(|term| term == STRESS || w[term] == own[term])
}

/// Starts `kosmeo`, `stress` or `springs` in 3D on `input` with `settings`.
pub(crate) fn create(
    input: &GraphInput,
    options: &LayoutOptions,
    settings: &Settings,
) -> Result<Box<dyn Engine>> {
    let exact_below = options.exact_below.min(options.tuning.exact_cap) as usize;
    let weights = crate::weights(settings, options);
    let w = weights_in_space(&weights, options);
    let plain = plain(settings, options);
    let alone = settings.descent && plain && weights.get(Term::Stress) > 0.0;
    let tuning = crate::tuning(options, input.node_count, alone);
    let prepared = Prepared::exact_below(input, exact_below, &tuning);
    let n = prepared.n();
    // `previous` and `pinned`, read as `classic` reads them in space; refused before here unless the descent draws alone
    let held = kosmeo_multilevel::held(options, n)?;
    let compactness = f64::from(options.compactness.unwrap_or(settings.compactness));
    let length = f64::from(options.edge_length);
    let edgeless = input.edges.is_empty();
    // As the plane's: the components a descent keeps together
    let parts = if settings.descent && held.is_none() {
        prepared.graph.components()
    } else {
        Vec::new()
    };
    let auto = matches!(
        (&options.start, settings.start),
        (Start::Auto, _) | (Start::Preset, PresetStart::Auto)
    );
    // No crossings to hold in space, so forests take the band like any graph
    let pick = (auto && n >= 2 && !edgeless && held.is_none()).then_some(
        if n < options.tuning.auto_band as usize {
            Area::One
        } else {
            Area::Floor
        },
    );
    // A computed start, grown to the target volume so the run starts at its size
    let target = min_volume(&prepared, length)
        * cubed(math::powf(options.tuning.area_range, 1.0 - compactness));
    let scaled = |mut p: Vec<Point3>| {
        let grow = math::powf(
            target / volume(&p, options.tuning.outlier_share).max(1e-9),
            1.0 / 3.0,
        );
        for q in &mut p {
            *q = q.map(|x| x * grow);
        }
        p
    };
    // The classic start's use of a numeric budget
    let mut bootstrap = None;
    let (start, started) = if let Some(held) = &held {
        // From `previous` in the caller's coordinates, the others in the ball around the placed nodes, as `classic`
        // starts them in space
        let placed: Vec<usize> = (0..n).filter(|&v| held.placed(v)).collect();
        let count = placed.len() as f64;
        let centre: Point3 = std::array::from_fn(|axis| {
            placed.iter().map(|&v| held.previous[v][axis]).sum::<f64>() / count
        });
        let radius = length * math::powf(n as f64, 1.0 / 3.0);
        let mut rng = Rng::new(options.seed);
        let p = (0..n)
            .map(|v| {
                if held.placed(v) {
                    held.previous[v]
                } else {
                    let q: Point3 = in_ball(&mut rng, radius);
                    std::array::from_fn(|axis| centre[axis] + q[axis])
                }
            })
            .collect();
        (p, "previous")
    } else if n < 2 {
        (vec![[0.0; 3]; n], "origin")
    } else if pick == Some(Area::Floor) {
        // From the band's edge up, classic's 3D result, which the floor phase refines
        let classic = LayoutOptions {
            seed: options.seed,
            dimensions: kosmeo_core::Dimensions::Three,
            measures: Some(false),
            // The plane's gravity: the ball term holds the outline, and the start stays as it was tuned
            gravity: Some(kosmeo_core::options::AUTO_GRAVITY),
            ..LayoutOptions::preset(Preset::Classic)
        };
        let (flat, spent) = crate::classic_start(input, options.budget, classic)?;
        bootstrap = spent;
        let flat = flat.as_chunks::<3>().0;
        (flat.iter().map(|q| q.map(f64::from)).collect(), "classic")
    } else if edgeless {
        // The sphere's spiral, each point drawn in to fill the ball
        let count = n as f64;
        let p = sphere::spiral(n, -1.0)
            .iter()
            .enumerate()
            .map(|(i, q)| q.map(|x| x * math::powf((i as f64 + 0.5) / count, 1.0 / 3.0)))
            .collect();
        (scaled(p), "spiral")
    } else {
        // The plane's planar, pivot and spectral starts in one: 3D Pivot MDS, with every component on one spot unless a
        // descent draws them (side by side they made a slab)
        let mut p = pivot_mds3(&prepared.graph);
        around_in_space(&mut p, &parts, 1.0);
        (scaled(p), "pivot")
    };
    let descent = (settings.descent && n >= 2 && !edgeless && weights.get(Term::Stress) > 0.0)
        .then(|| match &held {
            // As the plane's: pinned nodes take no step, and the result stays in the caller's coordinates
            Some(held) => Sgd::held(
                &prepared.graph,
                &prepared.pairs,
                &start,
                held.pinned.clone(),
                length,
                options.seed,
                crate::numeric(options.budget),
            ),
            None => Sgd::new(
                &prepared.graph,
                &prepared.pairs,
                &start,
                options.seed,
                crate::numeric(options.budget),
            )
            .with_parts(parts),
        });
    let moves = if edgeless || descent.is_some() && plain {
        0
    } else {
        options.steps_per_node
    };
    let mut scene = Scene3::new(prepared, start, w, length);
    scene.pinned = held.map(|held| held.pinned);
    let area = pick.unwrap_or(if descent.is_some() {
        Area::Floor
    } else {
        Area::Schedule
    });
    let mut run = Annealing3::new(
        scene,
        descent,
        area,
        compactness,
        moves,
        f64::from(options.floor_cap),
        options.seed,
        options.result_budget,
        options.measures.unwrap_or(true),
        crate::left(options.budget, bootstrap),
        settings
            .work_cap
            .filter(|_| options.budget == WorkBudget::Auto),
    );
    run.after = bootstrap;
    run.started = (started, pick.map(|_| "size"));
    run.clear = options.clear_overlaps;
    Ok(Box::new(run))
}

impl Annealing3 {
    #[allow(
        clippy::too_many_arguments,
        reason = "the run's settings, each its own"
    )]
    fn new(
        scene: Scene3,
        descent: Option<Sgd<3>>,
        area: Area,
        compactness: f64,
        steps_per_node: u32,
        floor_cap: f64,
        seed: u64,
        result_budget: u64,
        measures: bool,
        budget: Option<u64>,
        work_cap: Option<u64>,
    ) -> Self {
        let estimate = min_volume(&scene.prepared, scene.edge_length);
        // As the plane's: a run from `previous` keeps the caller's frame, so no scale step grows or centres it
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
            cap: cubed(floor_cap) * estimate,
            sized,
            area,
            started: ("given", None),
            clear: Switch::Auto,
            result_budget,
            measures,
            ran: 0,
            planned: 0,
            budget,
            full: 0,
            after: None,
            pace: work_cap.map(Pace::new),
            skipped: 0,
            energy: 0.0,
            flat: Vec::new(),
            finished: OnceCell::new(),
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
            run.steps_per_node = fitting(run.steps_per_node, budget, |steps| {
                run.steps_per_node = steps;
                run.schedule()
            });
            run.planned = run.schedule().min(budget);
        }
        if let Some((planned, full, [round, all])) = descent {
            run.planned += planned;
            run.full += full;
            (run.check_every, run.steps) = (round, all);
        } else {
            run.begin();
        }
        run.flatten();
        run
    }

    fn schedule(&self) -> u64 {
        let n = self.scene.p.len() as u64;
        match self.area {
            Area::Schedule if self.phase == Phase::Floor => {
                (self.share_steps(self.scene.prepared.tuning.floor_phase) + self.main_steps()) * n
            }
            Area::Schedule => self.main_steps() * n,
            Area::One | Area::Floor => self.phase_steps() * n,
        }
    }

    fn phase_steps(&self) -> u64 {
        match (self.area, self.phase) {
            (_, Phase::Floor) => self.share_steps(self.scene.prepared.tuning.floor_phase),
            (Area::One, _) if self.main_steps() > 0 => {
                self.share_steps(self.scene.prepared.tuning.one_phase)
            }
            _ => self.main_steps(),
        }
    }

    fn share_steps(&self, share: f64) -> u64 {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a small positive step count"
        )]
        let steps = (self.steps_per_node as f64 * share).round() as u64;
        steps.max(1).min(self.steps_per_node as u64)
    }

    fn main_steps(&self) -> u64 {
        if self.scene.p.len() < 2 {
            0
        } else {
            self.steps_per_node as u64
        }
    }

    /// The volume the run ends at, from `floor`.
    fn end(&self, floor: f64) -> f64 {
        floor
            * cubed(math::powf(
                self.scene.prepared.tuning.area_range,
                1.0 - self.compactness,
            ))
    }

    fn target(&self) -> f64 {
        if self.phase == Phase::Floor {
            self.floor
        } else {
            self.end(self.floor)
        }
    }

    fn begin(&mut self) {
        let mut p = self.start.clone();
        if self.sized {
            scale_about(&mut p, self.scene.prepared.tuning.start_scale);
        }
        self.scene.p = p;
        self.scene.renewed = false;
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

    fn finish_phase(&mut self) {
        if self.sized {
            self.grow_floor();
            let target = self.target();
            self.scene.scale(target, 0.0, f64::INFINITY);
        }
        match self.phase {
            Phase::Floor if self.area == Area::Floor => {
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

    /// As the plane's: one batch, the size learned at three quarters.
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
    }

    /// The batches at which the run looks at the descent's positions, which a job may not pass.
    fn stops(&self) -> [usize; 2] {
        [self.steps - self.steps / 4, self.steps]
    }

    /// Takes the descent's job as far as it ran; false for one that isn't out.
    fn land(&mut self, run: &[i32], costs: &[u64]) -> bool {
        let batches = self.descent.as_mut().and_then(|sgd| sgd.land(run, costs));
        if let Some(batches) = batches.filter(|&batches| batches > 0) {
            self.reach(batches);
        }
        batches.is_some()
    }

    fn place(&mut self) {
        if let Some(sgd) = &self.descent {
            self.scene.p = sgd.drawn();
            self.scene.renewed = false;
        }
    }

    /// As the plane's: ends the descent at a volume with room, then the annealing from there, if it has any.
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

    /// As the plane's: the least floor with room, found by halving.
    fn learn_floor(&mut self) {
        let step = cubed(self.scene.prepared.tuning.floor_step);
        let floors = crate::optimise::anneal::floors(self.floor, step, self.cap);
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

    /// After a round: is there room? The sphere projection, on a copy, must clear every overlap adding at most
    /// max(2, 10 %) to the clutter; otherwise the floor grows, up to its cap. A count that runs out finds no room.
    /// Returns whether it grew.
    fn grow_floor(&mut self) -> bool {
        if self.phase == Phase::Main && self.compactness < 1.0 && self.area != Area::One {
            return false;
        }
        if self.has_room() {
            return false;
        }
        let grown = (self.floor * cubed(self.scene.prepared.tuning.floor_step)).min(self.cap);
        let changed = grown > self.floor;
        self.floor = grown;
        changed
    }

    fn has_room(&self) -> bool {
        let radius = &self.scene.prepared.boxes.radius;
        let mut budget = Budget::new(ROOM_BUDGET);
        let clear = measure3::sphere_overlaps(&self.scene.p, radius, &mut budget).is_empty();
        self.scene.spend(ROOM_BUDGET - budget.left());
        if clear && !budget.ran_out() {
            return true;
        }
        // The clutter there takes gigabytes to count, and its budget ends the count before an answer
        if self.scene.p.len() > crate::NODE_LIMIT as usize {
            return false;
        }
        let mut copy = self.scene.p.clone();
        let mut budget = Budget::new(ROOM_BUDGET / ROOM_SHARE);
        separate_spheres(
            &mut copy,
            radius,
            &vec![false; radius.len()],
            Spheres::default(),
            &mut budget,
        );
        // The clutter last: counting it takes far longer than the spheres
        measure3::sphere_overlaps(&copy, radius, &mut budget).is_empty()
            && !budget.ran_out()
            && self.scene.clutter(&self.scene.p).is_some_and(|before| {
                self.scene.clutter(&copy).is_some_and(|after| {
                    f64::from(after.saturating_sub(before)) <= (0.1 * f64::from(before)).max(2.0)
                })
            })
    }

    /// One move: a node jumps (a leaf sometimes to the far side of its neighbour), kept when the energy falls or by the
    /// Metropolis rule; a scale step every `every` moves.
    fn anneal_one(&mut self) {
        if self.sized {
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
                self.scene.renew();
            }
        }
        let v = self.rng.below(self.scene.p.len());
        let progress = self.step as f64 / self.steps as f64;
        let old = self.scene.p[v];
        let before = self
            .scene
            .score(v, |_| false)
            .expect("a score without a stop is never cut");
        let unit = self.scene.edge_length;
        let graph = &self.scene.prepared.graph;
        if graph.degree(v) == 1 && self.rng.next_f64() < 0.1 {
            // A leaf away from its neighbour's other edges
            let hub = graph.neighbours(v)[0] as usize;
            let at = self.scene.p[hub];
            let mut away = [0.0; 3];
            for &u in graph.neighbours(hub) {
                let along = sub(&self.scene.p[u as usize], &at);
                let length = size(&along);
                if u as usize != v && length > 0.0 {
                    away = std::array::from_fn(|axis| away[axis] - along[axis] / length);
                }
            }
            let length = size(&away);
            let towards = if length > 1e-9 {
                away.map(|x| x / length)
            } else {
                sphere::direction(self.rng.next_f64() * TAU, 2.0 * self.rng.next_f64() - 1.0)
            };
            let far = unit * graph.relative_length(v, hub);
            self.scene.p[v] = std::array::from_fn(|axis| at[axis] + far * towards[axis]);
        } else {
            let jump = unit * (0.07 + self.scene.prepared.tuning.move_reach * (1.0 - progress));
            let shift: Point3 = std::array::from_fn(|_| (2.0 * self.rng.next_f64() - 1.0) * jump);
            self.scene.p[v] = std::array::from_fn(|axis| old[axis] + shift[axis]);
        }
        let heat = if progress > 0.8 {
            0.0
        } else {
            4.0 * math::powf(0.005_f64, progress / 0.8)
        };
        let u = self.rng.next_f64();
        let limit = if heat > 0.0 { -heat * math::ln(u) } else { 0.0 };
        let after = self.scene.score(v, |energy| {
            let worse = energy - before;
            worse > 0.0 && worse >= limit
        });
        let kept = after.and_then(|after| {
            let worse = after - before;
            (worse <= 0.0 || worse < limit).then_some(worse)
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

    /// The frame: the positions at the volume the run would end at now, so the floor phase and the scale steps don't
    /// show; a done run's frame is its result.
    fn flatten(&mut self) {
        if self.phase == Phase::Done {
            self.flat = self.finished().positions.clone();
            return;
        }
        let mut p = match &self.descent {
            Some(sgd) => sgd.drawn(),
            None => self.scene.p.clone(),
        };
        if self.sized {
            let floor = self.grew.map_or(self.floor, |(old, at)| {
                let ease = (self.step.saturating_sub(at) as f64 / self.check_every as f64).min(1.0);
                old + (self.floor - old) * ease
            });
            let scale = math::powf(
                self.end(floor) / volume(&p, self.scene.prepared.tuning.outlier_share).max(1e-9),
                1.0 / 3.0,
            );
            scale_about(&mut p, scale);
        }
        self.flat = p.iter().flatten().map(|&x| narrow(x)).collect();
    }

    fn finished(&self) -> &LayoutResult {
        self.finished.get_or_init(|| self.build_result())
    }

    fn build_result(&self) -> LayoutResult {
        let prepared = &self.scene.prepared;
        let radius = &prepared.boxes.radius;
        let n = self.scene.p.len();
        let mut p = self.scene.p.clone();
        let mut budget = Budget::new(self.result_budget);
        let mut moving = budget.split(0.6);
        let gaps = [
            prepared.tuning.delta_node_edge * self.scene.edge_length,
            prepared.tuning.delta_edge_edge * self.scene.edge_length,
        ];
        // As the plane's: a run from `previous` keeps the caller's frame, so nothing grows it or pulls its tail in, and
        // only the free nodes move apart, around the pinned ones
        let pinned = self.scene.pinned.as_ref();
        let fixed = pinned.cloned().unwrap_or_else(|| vec![false; n]);
        if pinned.is_none() {
            let grow = room_for_edges(p.as_flattened(), 3, &prepared.graph, &prepared.boxes);
            p.as_flattened_mut().iter_mut().for_each(|x| *x *= grow);
            let mut tail = moving.split(TAIL_SHARE);
            pull_tail(&mut p, prepared, gaps, &mut tail);
            moving.reclaim(&tail);
        }
        separate_spheres(&mut p, radius, &fixed, Spheres::default(), &mut moving);
        budget.reclaim(&moving);
        if self.clear == Switch::On {
            let room = if pinned.is_some() {
                Room::Held
            } else {
                Room::Share(SHARE)
            };
            clear_overlaps(&mut p, &prepared.boxes, &fixed, room, &mut budget);
        }
        for v in (0..n).filter(|&v| fixed[v]) {
            p[v] = self.start[v];
        }
        let length = self.scene.edge_length;
        let mut m = if self.measures {
            let mut m = measure3::measure(
                &p,
                &prepared.graph,
                &prepared.pairs,
                radius,
                [prepared.boxes.clearance, prepared.boxes.edge_gap],
                length,
                &mut budget,
            );
            graph_measures(&mut m, prepared, &p);
            m
        } else {
            Measures::default()
        };
        let target = if self.sized {
            self.end(self.floor)
        } else {
            0.0
        };
        let per_node = |volume: f64| narrow(volume / (n.max(1) as f64) / math::powi(length, 3));
        m.target = per_node(target);
        m.floor = per_node(self.floor);
        m.steps = u32::try_from(self.ran).unwrap_or(u32::MAX);
        let outside = if target > 0.0 {
            let c = mean(&p);
            let ball = math::powf(target * 3.0 / (4.0 * PI), 1.0 / 3.0);
            let beyond = p
                .iter()
                .filter(|q| size(&sub(q, &c)) / ball > OUTSIDE)
                .count();
            u32::try_from(beyond).unwrap_or(u32::MAX)
        } else {
            0
        };
        LayoutResult {
            positions: p.iter().flatten().map(|&x| narrow(x)).collect(),
            layer: vec![0; n],
            opacity: vec![1.0; n],
            missed: missed(&m, outside),
            measures: m,
            chosen: Chosen {
                start: Some(self.started.0),
                start_reason: self.started.1,
                area: Some(self.area.name()),
                budget: self.budget(),
                stopped: self.stopped,
                ..Chosen::default()
            },
            ..LayoutResult::default()
        }
    }
}

/// The plane's tail fix in space: the nodes past the ball around the per-axis median that holds all but
/// `outlier_share` of them (`outlier_margin` wider) are pulled in, farthest first, only as far as they go without
/// adding to the overlaps and the clutter at their sphere and edges. Each tries spots on the way to the ball's rim and
/// to its neighbours' middle, and takes the one nearest the centre that passes. A node with nothing to hold it (no
/// pair, no centre term) wanders off while a run anneals; this brings it back. Each node's tries are paid from
/// `budget` before they start, as the plane's are.
fn pull_tail(
    p: &mut [Point3],
    prepared: &Prepared,
    [node_gap, edge_gap]: [f64; 2],
    budget: &mut Budget,
) {
    let count_all = p.len();
    if count_all < 20 {
        return;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small share of a node count"
    )]
    let cut = ((count_all as f64) * prepared.tuning.outlier_share).ceil() as usize;
    let centre: Point3 = std::array::from_fn(|axis| {
        let mut values: Vec<f64> = p.iter().map(|q| q[axis]).collect();
        values.sort_by(f64::total_cmp);
        values[count_all / 2]
    });
    let reach = |q: &Point3| size(&sub(q, &centre));
    let mut sorted: Vec<f64> = p.iter().map(reach).collect();
    sorted.sort_by(f64::total_cmp);
    let limit = sorted[count_all - 1 - cut] * (1.0 + prepared.tuning.outlier_margin);
    let (graph, edges, radius) = (&prepared.graph, &prepared.edges, &prepared.boxes.radius);
    // The overlaps and the near pairs node `v` at `q` takes part in
    let around = |p: &[Point3], v: usize, q: &Point3| -> usize {
        let mut count = 0;
        for u in (0..count_all).filter(|&u| u != v) {
            count += usize::from(size(&sub(q, &p[u])) < radius[u] + radius[v]);
        }
        for &[a, b] in edges {
            let (a, b) = (a as usize, b as usize);
            if a != v && b != v {
                count += usize::from(point_segment(q, &p[a], &p[b]) < radius[v] + node_gap);
            }
        }
        for &u in graph.neighbours(v) {
            let u = u as usize;
            for other in (0..count_all).filter(|&other| other != u && other != v) {
                count += usize::from(point_segment(&p[other], q, &p[u]) < radius[other] + node_gap);
            }
            for &[a, b] in edges {
                let (a, b) = (a as usize, b as usize);
                if a != v && b != v && a != u && b != u {
                    count += usize::from(segment_segment(q, &p[u], &p[a], &p[b]) < edge_gap);
                }
            }
        }
        count
    };
    let mut far: Vec<usize> = (0..count_all).filter(|&v| reach(&p[v]) > limit).collect();
    // Farthest first, the first of equals first
    while let Some(next) =
        (0..far.len()).min_by(|&a, &b| reach(&p[far[b]]).total_cmp(&reach(&p[far[a]])))
    {
        let v = far.remove(next);
        if !budget.spend(tail_checks(
            count_all,
            edges.len(),
            graph.neighbours(v).len(),
        )) {
            return;
        }
        let at = p[v];
        let before = around(p, v, &at);
        let out = reach(&at);
        let mut spots: Vec<Point3> = vec![std::array::from_fn(|axis| {
            centre[axis] + (at[axis] - centre[axis]) * limit / out
        })];
        let own = graph.neighbours(v);
        if !own.is_empty() {
            let degree = own.len() as f64;
            spots.push(std::array::from_fn(|axis| {
                own.iter().map(|&u| p[u as usize][axis]).sum::<f64>() / degree
            }));
        }
        let mut best: Option<(Point3, f64)> = None;
        for spot in spots {
            for t in TAIL_STEPS {
                let q: Point3 = std::array::from_fn(|axis| at[axis] + (spot[axis] - at[axis]) * t);
                let near = reach(&q);
                if near < best.map_or(out, |(_, near)| near) && around(p, v, &q) <= before {
                    best = Some((q, near));
                }
            }
        }
        if let Some((q, _)) = best {
            p[v] = q;
        }
    }
}

/// As the plane's: the main node's distance from the middle and the mean sibling distance, in mean edge lengths.
fn graph_measures(m: &mut Measures, prepared: &Prepared, p: &[Point3]) {
    if prepared.edges.is_empty() {
        return;
    }
    let distance = |a: usize, b: usize| size(&sub(&p[a], &p[b]));
    let mean_edge = prepared
        .edges
        .iter()
        .map(|&[a, b]| distance(a as usize, b as usize))
        .sum::<f64>()
        / prepared.edges.len() as f64;
    if mean_edge <= 0.0 {
        return;
    }
    let main = (0..p.len()).fold(0, |best, v| {
        if prepared.importance[v] > prepared.importance[best] {
            v
        } else {
            best
        }
    });
    m.centre = narrow(size(&sub(&p[main], &mean(p))) / mean_edge);
    let (mut weighted, mut total) = (0.0, 0.0);
    for (v, siblings) in prepared.siblings.iter().enumerate() {
        for &(u, alike) in siblings.iter().filter(|&&(u, _)| u as usize > v) {
            weighted += alike * distance(v, u as usize) / mean_edge;
            total += alike;
        }
    }
    if total > 0.0 {
        m.sibling = narrow(weighted / total);
    }
}

impl Engine for Annealing3 {
    fn energy(&self) -> Option<f64> {
        let total = |scene: &Scene3| {
            let local = |v| scene.score(v, |_| false);
            (0..scene.p.len()).filter_map(local).sum()
        };
        if self.scene.renewed {
            return Some(total(&self.scene));
        }
        // As the plane's: a done run's last scale step leaves the grids to whoever asks
        (self.phase == Phase::Done).then(|| {
            let mut scene = self.scene.clone();
            scene.renew();
            total(&scene)
        })
    }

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
        }
        self.flatten();
        Step {
            energy: narrow(self.energy),
            done: self.phase == Phase::Done,
            fraction: self.progress().fraction,
        }
    }

    fn progress(&self) -> Progress {
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            reason = "a share from 0 to 1"
        )]
        let fraction = if self.phase == Phase::Done || self.planned == 0 {
            1.0
        } else {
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

    /// As the plane's: the last scale step, then the guard, with clutter for crossings.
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
            // Clutter is counted at the clearances, so both at the run's volume
            let mut start = self.start.clone();
            let scale = math::powf(
                self.target() / volume(&start, self.scene.prepared.tuning.outlier_share).max(1e-9),
                1.0 / 3.0,
            );
            scale_about(&mut start, scale);
            // A count that runs out keeps the run
            let ran = self.scene.clutter(&self.scene.p);
            if self
                .scene
                .clutter(&start)
                .zip(ran)
                .is_some_and(|(start, ran)| start < ran)
            {
                self.scene.p = start;
            }
        }
        self.phase = Phase::Done;
        self.flatten();
    }
}

#[cfg(test)]
mod tests {
    use kosmeo_core::Dimensions;

    use super::*;

    fn space(preset: Preset) -> LayoutOptions {
        LayoutOptions {
            dimensions: Dimensions::Three,
            ..LayoutOptions::preset(preset)
        }
    }

    fn to_end(input: &GraphInput, options: &LayoutOptions) -> LayoutResult {
        let mut run = crate::create(input, options).unwrap();
        while !run.step(1_000).done {}
        run.result()
    }

    #[test]
    fn each_preset_lays_out_in_space_without_overlaps_and_with_depth() {
        let input = GraphInput::new(60, kosmeo_test_graphs::gnm(60, 150));
        for preset in [Preset::Kosmeo, Preset::Stress, Preset::Springs] {
            let result = to_end(&input, &space(preset));
            let m = &result.measures;
            assert_eq!(result.positions.len(), 180, "{preset:?}");
            assert_eq!(m.node_overlaps, 0, "{preset:?}");
            assert!(m.thickness > 0.4, "{preset:?}: {m:?}");
        }
    }

    #[test]
    fn kosmeo_starts_by_the_band() {
        let small = GraphInput::new(30, kosmeo_test_graphs::gnm(30, 60));
        let large = GraphInput::new(60, kosmeo_test_graphs::gnm(60, 150));
        let chosen = |input| to_end(input, &space(Preset::Kosmeo)).chosen;
        let (small, large) = (chosen(&small), chosen(&large));
        assert_eq!((small.start, small.area), (Some("pivot"), Some("one")));
        assert_eq!((large.start, large.area), (Some("classic"), Some("floor")));
        assert_eq!(large.start_reason, Some("size"));
    }

    #[test]
    fn the_clearance_ends_clutter_a_classic_start_leaves() {
        let input = GraphInput::new(100, kosmeo_test_graphs::gnm(100, 250));
        let mut classic = kosmeo_multilevel::create(&input, &space(Preset::Classic)).unwrap();
        while !classic.step(1_000).done {}
        let (start, own) = (
            classic.result().measures,
            to_end(&input, &space(Preset::Kosmeo)).measures,
        );
        assert!(
            own.node_edge * 4 < start.node_edge,
            "{own:?} against {start:?}"
        );
        assert!(
            own.edge_edge * 4 < start.edge_edge,
            "{own:?} against {start:?}"
        );
    }

    /// A scene of a random graph crowded into a small cube, only the clearance terms on.
    fn crowded(seed: u64, side: f64) -> Scene3 {
        let mut rng = Rng::new(seed);
        let input = GraphInput::new(80, kosmeo_test_graphs::gnm(80, 160));
        let p = (0..80)
            .map(|_| std::array::from_fn(|_| rng.next_f64() * side))
            .collect();
        let mut w = [0.0; 9];
        w[NODE] = 1.0;
        w[NODE_EDGE] = 10.0;
        w[EDGE_EDGE] = 100.0;
        let mut scene = Scene3::new(Prepared::new(&input), p, w, 55.0);
        scene.renew();
        scene
    }

    /// The clearance terms of node `v`, every pair checked.
    fn every_pair(scene: &Scene3, v: usize) -> f64 {
        let (prepared, at) = (&scene.prepared, &scene.p);
        let (radius, norm, length) = (&prepared.boxes.radius, &prepared.norm, scene.edge_length);
        let node: f64 = (0..at.len())
            .filter(|&u| u != v)
            .map(|u| {
                let gap = size(&sub(&at[v], &at[u])) - radius[v] - radius[u];
                phi(gap.max(0.0), crate::terms::DELTA_NODE * length)
            })
            .sum();
        let rim = |u: usize, [a, b]: [u32; 2]| {
            let gap = point_segment(&at[u], &at[a as usize], &at[b as usize]) - radius[u];
            phi(gap.max(0.0), crate::terms::DELTA_NODE_EDGE * length)
        };
        let mut near_edges = 0.0;
        let mut edge_pairs = 0.0;
        for &[a, b] in &prepared.edges {
            let (a, b) = (a as usize, b as usize);
            let own = a == v || b == v;
            for u in (0..at.len()).filter(|&u| u != a && u != b) {
                if own || u == v {
                    near_edges += rim(u, [a, b].map(index));
                }
            }
            if !own {
                continue;
            }
            for &[from, to] in &prepared.edges {
                let (from, to) = (from as usize, to as usize);
                if from != a && from != b && to != a && to != b {
                    let gap = segment_segment(&at[a], &at[b], &at[from], &at[to]);
                    edge_pairs += phi(gap, crate::terms::DELTA_EDGE_EDGE * length);
                }
            }
        }
        node / norm.nodes + 10.0 * near_edges / norm.nodes + 100.0 * edge_pairs / norm.edges
    }

    fn assert_exact(scene: &Scene3) {
        for v in 0..scene.p.len() {
            let (grid, all) = (scene.score(v, |_| false).unwrap(), every_pair(scene, v));
            assert!(
                (grid - all).abs() <= 1e-9 * all.max(1.0),
                "node {v}: {grid} against {all}"
            );
        }
    }

    #[test]
    fn the_clearance_terms_equal_checking_every_pair_after_moves_and_a_rescale() {
        for (seed, side) in [(1, 150.0), (2, 400.0), (3, 40.0)] {
            let mut scene = crowded(seed, side);
            assert_exact(&scene);
            let mut rng = Rng::new(seed + 10);
            for _ in 0..300 {
                let v = rng.below(scene.p.len());
                let old = scene.p[v];
                scene.p[v] = std::array::from_fn(|axis| old[axis] + 60.0 * rng.next_f64() - 30.0);
                if rng.next_f64() < 0.5 {
                    scene.moved(v, old);
                } else {
                    scene.p[v] = old;
                }
            }
            assert_exact(&scene);
            scene.scale(
                2.0 * volume(&scene.p, kosmeo_core::project::OUTLIER_SHARE),
                0.0,
                f64::INFINITY,
            );
            scene.renew();
            assert_exact(&scene);
        }
    }

    #[test]
    fn a_node_without_pairs_does_not_wander_off() {
        // stress has no centre term: node 40 has nothing to hold it while the run anneals
        let input = GraphInput::new(41, kosmeo_test_graphs::gnm(40, 90));
        let result = to_end(&input, &space(Preset::Stress));
        let p: Vec<Point3> = result
            .positions
            .as_chunks::<3>()
            .0
            .iter()
            .map(|q| q.map(f64::from))
            .collect();
        let c = mean(&p[..40]);
        let farthest = p[..40]
            .iter()
            .map(|q| size(&sub(q, &c)))
            .fold(0.0, f64::max);
        assert!(size(&sub(&p[40], &c)) < 2.0 * farthest, "{:?}", p[40]);
    }

    #[test]
    fn a_run_stopped_mid_way_ends_clean() {
        let input = GraphInput::new(60, kosmeo_test_graphs::gnm(60, 150));
        let mut run = crate::create(&input, &space(Preset::Kosmeo)).unwrap();
        while run.progress().fraction < 0.4 {
            run.step(500);
        }
        run.finish();
        assert!(run.step(1).done);
        let result = run.result();
        assert_eq!(result.measures.node_overlaps, 0);
        assert!(result.chosen.stopped.is_some_and(|f| f >= 0.4));
        assert_eq!(
            run.positions(),
            &result.positions[..],
            "the last frame is the result"
        );
    }

    #[test]
    fn trivial_graphs_are_done_at_create() {
        for input in [
            GraphInput::new(0, Vec::new()),
            GraphInput::new(1, Vec::new()),
            GraphInput::new(19, Vec::new()),
        ] {
            let mut run = crate::create(&input, &space(Preset::Kosmeo)).unwrap();
            assert_eq!(run.progress().fraction, 1.0);
            assert!(run.step(1).done);
            let result = run.result();
            assert_eq!(result.positions.len(), 3 * input.node_count as usize);
            assert!(result.positions.iter().all(|x| x.is_finite()));
            assert_eq!(result.measures.node_overlaps, 0);
        }
        // A disconnected graph with isolated nodes starts where Pivot MDS puts it and still ends clear
        let mut edges = vec![[0, 1], [1, 2], [2, 0], [3, 4], [4, 5], [5, 6]];
        edges.extend((7..20).map(|v| [v, v + 1]));
        let input = GraphInput::new(26, edges);
        let mut run = crate::create(&input, &space(Preset::Kosmeo)).unwrap();
        while !run.step(1000).done {}
        let result = run.result();
        assert!(result.positions.iter().all(|x| x.is_finite()));
        assert_eq!(result.measures.node_overlaps, 0);
    }

    /// The ball term is shape's 3D form: on by default on every preset, turned by the shape dial and raw weight.
    #[test]
    fn the_shape_dial_turns_the_ball() {
        let ball = |options: &LayoutOptions| {
            let settings = crate::presets::settings(options.preset).unwrap();
            weights_in_space(&crate::weights(&settings, options), options)[BALL_TERM]
        };
        for preset in [Preset::Kosmeo, Preset::Stress, Preset::Springs] {
            assert_eq!(ball(&space(preset)), BALL);
        }
        let off = LayoutOptions {
            dials: vec![(Term::Shape, 0.0)],
            ..space(Preset::Stress)
        };
        assert_eq!(ball(&off), 0.0);
        let raw = LayoutOptions {
            term_weights: vec![(Term::Shape, 5.0)],
            ..space(Preset::Kosmeo)
        };
        assert_eq!(ball(&raw), 5.0);
    }
}
