//! `classic`'s force model on integers: the forces [`super::classic`] describes, on Q8 positions and Q16 forces, so the same
//! steps run on the GPU and give the same bytes.
//!
//! Per-run constants (each node's mass, repulsion and gravity factors, each edge's pull at either end, the slow-down,
//! theta, a drag's shares) are computed once in f64 and quantised; every iteration is integer only. Where the integer
//! form approximates the formulas:
//!
//! - `sqrt` is [`isqrt`], the floor square root (swinging, traction, lengths, the convergence factor).
//! - `ln(1 + x)` is [`ln_1p_q16`], within 2 units of Q16 (smooth motion's speed, LinLog's blend).
//! - Repulsion is the integer tree's (an 8-bit mantissa per pair, see [`kosmeo_fixed::pair_term`]).
//! - Masses are kept in Q4 (exact for unweighted graphs), below 2^24; an edge's pull per unit of distance below 2^16.
//! - Weights are scaled out: masses and pulls are divided by their means and the layout drawn at the size it has without
//!   weights ([`Scales`]), and the constants take the bits their largest leaves free, so light nodes keep theirs.
//! - Speeds and steps are kept in Q32: a node of heavy edges takes steps far below 2^-16.
//!
//! Each node's force saturates at plus or minus 2^50 in Q16 (about 1.7e10 units), and positions at the Q8 range; a
//! node's terms are summed in 128 bits, and a force meets a step in 128 bits.

use kosmeo_core::Graph;
use kosmeo_core::engine::{LevelJob, LevelState};
use kosmeo_core::math;
use kosmeo_fixed::{Tree, floor, isqrt, ln_1p_q16, quantise, to_f64};

use super::classic::{Hubs, Motion, Settings};

/// A node's force bound in Q16, per axis.
const FORCE_CAP: i64 = 1 << 50;
/// The bits of an edge's pull bound in Q16, per axis, on nodes of up to 2^20 edges; one less per doubling past that, so
/// a node's sum of them fits an `i64`.
const PULL_CAP_BITS: u32 = 42;
/// Masses below this, in their own fraction bits (the tree's limit).
const MASS_CAP: f64 = ((1 << 24) - 1) as f64;
/// One in Q16.
const ONE: u64 = 1 << 16;

/// What one iteration did, as exact integers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Moved {
    /// The total distance moved, in Q16: finer than the positions, so a level of moves below 1/256 isn't taken for a
    /// still one.
    pub moved_q16: u64,
    /// The sum of the squared forces, in Q16 (saturating, so order-free).
    pub energy_q16: u64,
    /// The mean edge length after the moves, in Q8 (0 without edges).
    pub length_q8: u64,
}

/// The fraction bits of a run's constants: [`Point::PLAIN`] without weights.
#[derive(Debug, Clone, Copy)]
struct Point {
    pull: u32,
    mass: u32,
    repel: u32,
    gravity: u32,
}

impl Point {
    const PLAIN: Self = Self {
        pull: 16,
        mass: 4,
        repel: 8,
        gravity: 16,
    };
}

/// When a level is done, on integers.
#[derive(Debug, Clone, Copy)]
pub struct LevelStop {
    /// The most iterations.
    pub cap: u32,
    /// The mean move that counts as settled, in Q16 edge lengths.
    pub tolerance: u32,
    /// The length the test measures in, in Q8, where the edges have none.
    pub unit: u32,
    /// The units the level may spend; it ends after the iteration that reaches them.
    pub allowance: u64,
}

impl LevelStop {
    /// Whether the `iteration`th, counted from 1, has settled: it moved `free` nodes by `moved`. The second never has: it
    /// is damped by the change from the first one's force, which throws merged nodes apart from next to one spot, so
    /// its move says nothing of the forces left.
    pub fn settled(&self, moved: &Moved, free: usize, iteration: u32) -> bool {
        let length = if moved.length_q8 > 0 {
            u128::from(moved.length_q8)
        } else {
            u128::from(self.unit)
        };
        // moved / free / length < tolerance, all in Q8 and Q16
        iteration != 2
            && u128::from(moved.moved_q16) << 8 < u128::from(self.tolerance) * free as u128 * length
    }
}

/// Each node's neighbours as a [`LevelJob`] lists them: the offsets, the neighbours, and per edge the entries of its
/// first and second end.
pub(super) fn adjacency(n: usize, edges: &[[u32; 2]]) -> (Vec<u32>, Vec<u32>, Vec<[usize; 2]>) {
    let mut offsets = vec![0_u32; n + 1];
    for &end in edges.iter().flatten() {
        offsets[end as usize + 1] += 1;
    }
    for v in 0..n {
        offsets[v + 1] += offsets[v];
    }
    let mut next = offsets.clone();
    let mut neighbours = vec![0; 2 * edges.len()];
    let entries = edges
        .iter()
        .map(|&[a, b]| {
            [(a, b), (b, a)].map(|(v, u)| {
                let entry = next[v as usize] as usize;
                next[v as usize] += 1;
                neighbours[entry] = u;
                entry
            })
        })
        .collect();
    (offsets, neighbours, entries)
}

/// What a run computes once, the same in the plane and in space.
#[derive(Debug, Clone)]
struct Constants {
    settings: Settings,
    edges: Vec<[u32; 2]>,
    /// Per edge, its pull at its first and second end: the weight to its power, times each end's hub factor. In the
    /// fraction bits of `point`, as the three below.
    pull: Vec<[u32; 2]>,
    /// Per edge, `pull` as f64 in Q16; the bits of the largest pull and of the largest degree (see `pull_exact`).
    pull_f64: Vec<[f64; 2]>,
    pull_bits: [u32; 2],
    /// Per node, 1 plus its weighted degree.
    mass: Vec<u32>,
    /// Per node, `scaling * mass`.
    repel: Vec<u32>,
    /// Per node, `gravity * mass`.
    gravity: Vec<u32>,
    point: Point,
    pace: Pace,
    /// One over [`Scales::size`] in Q16: what LinLog's logarithm reads a distance in.
    unscale: u64,
    /// `1 / slow_down` in Q16.
    slow: u64,
    /// Theta in Q8.
    theta: u32,
    /// LinLog's share in Q16.
    separation: u32,
    /// `0.05 sqrt(n)`, its square root, both in Q16 (fast motion).
    optimal: u64,
    optimal_root: u64,
}

/// A `classic` run on integers between iterations, in the plane or (`D` = 3) in space.
#[derive(Debug, Clone)]
pub struct FixedClassic<const D: usize = 2> {
    by: Constants,
    force: Vec<[i64; D]>,
    old: Vec<[i64; D]>,
    /// Per node, the convergence factor in Q16 (smooth motion).
    convergence: Vec<u32>,
    /// The global speed in Q32 and efficiency in Q16 (fast motion).
    speed: u64,
    efficiency: u64,
    fixed: Vec<bool>,
    walk_moving: bool,
    /// Per node, the share of its step in Q16; empty when every node takes all of it.
    share: Vec<u32>,
    q: Vec<[i32; D]>,
    /// Per node, what its steps left below a Q8 unit, in Q32 and from 0 up to one unit, carried into its next step: a
    /// floor alone drags every node towards minus infinity, and rounding alone stalls a node whose steps are small. It
    /// starts at half a unit, so a first step rounds to the nearest.
    rest: Vec<[i32; D]>,
    pushes: Vec<[i64; D]>,
    evaluations: u64,
}

/// `x` rounded to a whole number and clamped to `0..=cap`. Never inlined: it runs once per level, and every loop around
/// it would be unrolled into the WASM module.
#[inline(never)]
fn whole(x: f64, cap: f64) -> u32 {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped first"
    )]
    let x = x.round().clamp(0.0, cap) as u32;
    x
}

/// `x` in Q16 as a `u32`, clamped to `0..=cap`.
fn q16(x: f64, cap: f64) -> u32 {
    whole(x * 65_536.0, cap)
}

/// `x` (an exact integer sum) saturated to plus or minus [`FORCE_CAP`].
fn cap(x: i64) -> i64 {
    x.clamp(-FORCE_CAP, FORCE_CAP)
}

/// `(a * b) >> shift`, in 64 bits where the product fits them (WASM has no 128-bit product).
fn mul_wide(a: u64, b: u64, shift: u32) -> u128 {
    if a.bit_width() + b.bit_width() <= 64 {
        u128::from((a * b) >> shift)
    } else {
        (u128::from(a) * u128::from(b)) >> shift
    }
}

/// `x` as a `u64`, saturated.
fn narrow(x: u128) -> u64 {
    u64::try_from(x).unwrap_or(u64::MAX)
}

/// [`mul_wide`], saturated to 64 bits.
fn mul_shift(a: u64, b: u64, shift: u32) -> u64 {
    narrow(mul_wide(a, b, shift))
}

/// The bits of the largest coordinate's magnitude.
pub(super) fn reach<const D: usize>(q: &[[i32; D]]) -> u32 {
    q.iter()
        .flatten()
        .fold(0, |most, x| most | x.unsigned_abs())
        .bit_width()
}

/// How a run's weights are scaled out: the masses divided by `mass`, the pulls by `pull`. With the repulsion's factor
/// left as it is, that is the same layout drawn `size` times as large, at the size it has without weights; gravity
/// follows suit. Every one is 1 without weights.
struct Scales {
    mass: f64,
    pull: f64,
    size: f64,
}

impl Scales {
    const NONE: Self = Self {
        mass: 1.0,
        pull: 1.0,
        size: 1.0,
    };

    /// From the mean mass, the mean mass without weights, and the mean pull, hubs left out.
    fn of(mass: f64, unweighted: f64, pull: f64) -> Self {
        let (mass, pull) = (mass / unweighted, if pull > 0.0 { pull } else { 1.0 });
        Self {
            mass,
            pull,
            size: pull.sqrt() / mass,
        }
    }
}

/// The exponent of a positive, normal `x`: the largest `e` with `2^e <= x`.
fn exponent(x: f64) -> i32 {
    #[allow(clippy::cast_possible_truncation, reason = "11 bits")]
    let e = (x.to_bits() >> 52) as i32;
    e - 1023
}

/// A positive factor as a 17-bit mantissa and a shift: exactly 1 for 1.
#[derive(Debug, Clone, Copy)]
struct Factor {
    by: u32,
    shift: i32,
}

impl Factor {
    fn new(x: f64) -> Self {
        // x = by / 2^shift, with by from 2^16 up to 2^17
        let up = 16 - exponent(x);
        Self {
            by: whole(x * math::powi(2.0, up), 131_071.0),
            shift: up,
        }
    }

    /// `x` times the factor, saturated.
    fn times(self, x: u64) -> u64 {
        let wide = u128::from(x) * u128::from(self.by);
        narrow(shifted(wide, self.shift))
    }
}

/// `x >> by`, or `x << -by` saturated.
fn shifted(x: u128, by: i32) -> u128 {
    let bits = by.unsigned_abs();
    if by >= 0 {
        x.checked_shr(bits).unwrap_or(0)
    } else if x != 0 && x.bit_width() + bits > 128 {
        u128::MAX
    } else {
        x.checked_shl(bits).unwrap_or(0)
    }
}

/// What keeps each node's speed the one `classic`'s formulas give it, whatever [`Scales`] made of its force: they
/// add 1 to the root of the swinging, so they depend on the forces' size. Every factor is 1 without weights.
#[derive(Debug, Clone, Copy)]
struct Pace {
    /// The 1 and the swinging's root of `1 + sqrt(swinging)`, in Q16, both divided by the pull's scale and times
    /// `2^lift`, which brings the larger one near 1.
    one: u64,
    root: u64,
    lift: i32,
    /// The bits a swinging has past Q16, 16 with weights: a light node's is far below 2^-16 there, and one rounded to
    /// nothing would take the step of a node at rest.
    fine: u32,
    /// Smooth motion: the traction, and the convergence factor.
    traction: Factor,
    convergence: Factor,
}

impl Pace {
    fn of(scales: &Scales) -> Self {
        // The swinging is mass times force: both scales, and the size the forces grew by
        let swinging = scales.mass * scales.pull / scales.size;
        let (one, root) = (1.0 / scales.pull, swinging.sqrt() / scales.pull);
        let lift = -exponent(one.max(root));
        let up = math::powi(2.0, lift);
        Self {
            one: u64::from(q16(one * up, f64::from(u32::MAX))),
            root: u64::from(q16(root * up, f64::from(u32::MAX))),
            lift,
            fine: if scales.mass == 1.0 && scales.pull == 1.0 {
                0
            } else {
                16
            },
            traction: Factor::new(scales.pull / scales.size),
            convergence: Factor::new(up / scales.size),
        }
    }

    /// `1 + sqrt(x)` in Q16, scaled as the fields are, for `x` (a swinging) in Q16 plus `fine` more bits.
    fn damp(&self, x: u128) -> u64 {
        let root = if self.fine == 0 {
            // The root in Q8
            u128::from(isqrt(narrow(x))) << 8
        } else {
            // In Q16, its argument past 64 bits shifted down by whole pairs
            let shift = x.bit_width().saturating_sub(64).next_multiple_of(2);
            u128::from(isqrt(narrow(x >> shift))) << (shift / 2)
        };
        narrow(u128::from(self.one) + ((root * u128::from(self.root)) >> 16)).max(1)
    }

    /// A step over [`Pace::damp`], the scales taken out again.
    fn step(&self, x: u64) -> u64 {
        narrow(shifted(u128::from(x), -self.lift))
    }
}

/// The fraction bits for values up to `most` in `room` bits, within `least..=up_to`.
fn bits_for(most: f64, room: u32, least: u32, up_to: u32) -> u32 {
    let whole = whole(most.ceil(), f64::from(u32::MAX)).bit_width();
    room.saturating_sub(whole).clamp(least, up_to)
}

/// `x` with `bits` fraction bits, clamped to `0..=cap`.
fn with_bits(x: f64, bits: u32, cap: f64) -> u32 {
    whole(x * f64::from(1_u32 << bits), cap)
}

/// The length of `v`, floored: exact while every part is below 2^31, else all shifted right until they are and the
/// root shifted back.
fn norm<const D: usize>(v: [i64; D]) -> u64 {
    let v = v.map(i64::unsigned_abs);
    // Three squares of 31 bits fit 64
    let root = |v: [u64; D]| u64::from(isqrt(v.iter().map(|x| x * x).sum()));
    let most = v.iter().fold(0, |most, x| most | x).bit_width();
    if most <= 31 {
        return root(v);
    }
    let shift = most - 31;
    root(v.map(|x| x >> shift)) << shift
}

/// The mean length of `edges` in Q8 between the positions `q`, which `p` has in layout units; 0 without edges.
pub(super) fn mean_edge<const D: usize>(q: &[[i32; D]], p: &[[f64; D]], edges: &[[u32; 2]]) -> u64 {
    let sum = if reach(q) < 25 {
        // Squared lengths below 2^52 and roots below 2^26: exact in f64, as `isqrt` has it
        let sum: f64 = edges
            .iter()
            .map(|&[a, b]| {
                let (a, b) = (p[a as usize], p[b as usize]);
                floor(crate::space::distance2(&a, &b).sqrt() * 256.0)
            })
            .sum();
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a whole number"
        )]
        let sum = sum as u64;
        sum
    } else {
        edges
            .iter()
            .map(|&[a, b]| {
                // Below 2^29 per axis, so the squares fit
                let (a, b) = (q[a as usize], q[b as usize]);
                let square = |axis: usize| u64::from(a[axis].abs_diff(b[axis])).pow(2);
                u64::from(isqrt((0..D).map(square).sum()))
            })
            .fold(0_u64, u64::saturating_add)
    };
    sum / edges.len().max(1) as u64
}

/// `a` plus `b`, per axis.
pub(super) fn plus<const D: usize>(a: [i64; D], b: [i64; D]) -> [i64; D] {
    std::array::from_fn(|axis| a[axis] + b[axis])
}

/// `a` less `b`, per axis.
pub(super) fn less<const D: usize>(a: [i64; D], b: [i64; D]) -> [i64; D] {
    std::array::from_fn(|axis| a[axis] - b[axis])
}

impl Constants {
    fn new(graph: &Graph, weight: Option<&[f64]>, settings: Settings) -> Self {
        let n = graph.node_count();
        let edges = graph.edges();
        let weight_of = |e: usize| weight.map_or(1.0, |w| w[e]);
        let mut mass = vec![1.0; n];
        for (e, &[a, b]) in edges.iter().enumerate() {
            mass[a as usize] += weight_of(e);
            mass[b as usize] += weight_of(e);
        }
        let mean_mass = mass.iter().sum::<f64>() / n.max(1) as f64;
        let hub = |m: f64| match settings.hubs {
            Hubs::Centre => m / mean_mass,
            Hubs::Neutral => 1.0,
            Hubs::Outside => mean_mass / m,
        };
        let strength = |e: usize| math::powf(weight_of(e), settings.edge_weight_power);
        let count = edges.len();
        let plain = (0..count).all(|e| weight_of(e) == 1.0);
        let scales = if plain {
            Scales::NONE
        } else {
            let pulls = (0..count).map(strength).sum::<f64>();
            let unweighted = 1.0 + 2.0 * count as f64 / n as f64;
            Scales::of(mean_mass, unweighted, pulls / count as f64)
        };
        let pull: Vec<[f64; 2]> = edges
            .iter()
            .enumerate()
            .map(|(e, &[a, b])| {
                let pull = strength(e) / scales.pull;
                [a, b].map(|end| pull * hub(mass[end as usize]))
            })
            .collect();
        // A constant pull is per node, not per unit of distance, so it grows with the layout
        let grown = if settings.gravity_grows {
            1.0
        } else {
            scales.size
        };
        let gravity = settings.gravity * scales.mass / scales.pull * grown;
        let mass: Vec<f64> = mass.iter().map(|m| m / scales.mass).collect();
        let most_mass = mass.iter().copied().fold(0.0, f64::max);
        let most_pull = pull.iter().flatten().copied().fold(0.0, f64::max);
        let point = if plain {
            Point::PLAIN
        } else {
            Point {
                // 26 bits in all, so the edge loop stays in f64 (see `pull_exact`)
                pull: bits_for(most_pull, 26, 16, 24),
                mass: bits_for(most_mass, 24, 0, 16),
                repel: bits_for(settings.scaling * most_mass, 32, 8, 24),
                gravity: bits_for(gravity * most_mass, 32, 16, 30),
            }
        };
        let pull: Vec<[u32; 2]> = pull
            .iter()
            .map(|ends| ends.map(|x| with_bits(x, point.pull, f64::from(u32::MAX))))
            .collect();
        let per_node = |by: f64, bits: u32, cap: f64| -> Vec<u32> {
            mass.iter().map(|&m| with_bits(by * m, bits, cap)).collect()
        };
        // Against the traction, so in its scale; past 2^40 the jitter is at its most long before
        let grown = scales.mass * scales.pull / scales.size;
        let fast = (0.05 * (n as f64).sqrt() * 65_536.0 * grown)
            .round()
            .min(f64::from(1 << 20) * f64::from(1 << 20));
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "small"
        )]
        let (optimal, optimal_root) = (
            fast as u64,
            ((0.05 * (n as f64).sqrt()).sqrt() * 65_536.0).round() as u64,
        );
        let mut degree = vec![0_u32; n];
        for &end in edges.iter().flatten() {
            degree[end as usize] += 1;
        }
        let most = |x: Option<u32>| x.unwrap_or(0).bit_width();
        let pull_bits = [
            most(pull.iter().flatten().copied().max()),
            most(degree.into_iter().max()),
        ];
        Self {
            settings,
            edges,
            pull_f64: pull
                .iter()
                .map(|ends| ends.map(|x| f64::from(x) / f64::from(1_u32 << (point.pull - 16))))
                .collect(),
            pull_bits,
            pull,
            repel: per_node(settings.scaling, point.repel, f64::from(u32::MAX)),
            gravity: per_node(gravity, point.gravity, f64::from(u32::MAX)),
            mass: per_node(1.0, point.mass, MASS_CAP)
                .into_iter()
                .map(|m| m.max(1))
                .collect(),
            point,
            pace: Pace::of(&scales),
            unscale: u64::from(q16(1.0 / scales.size, f64::from(u32::MAX))).max(1),
            slow: u64::from(q16(1.0 / settings.slow_down, f64::from(u32::MAX))),
            theta: whole(settings.theta * 256.0, f64::from(u32::MAX)),
            separation: q16(settings.cluster_separation, 65_536.0),
            optimal,
            optimal_root,
        }
    }
}

impl<const D: usize> FixedClassic<D> {
    /// A run over `graph`, each edge weighing `weight` (1 when `None`), one entry per edge of `graph.edges()`.
    pub fn new(graph: &Graph, weight: Option<&[f64]>, settings: Settings) -> Self {
        let n = graph.node_count();
        Self {
            by: Constants::new(graph, weight, settings),
            force: vec![[0; D]; n],
            old: vec![[0; D]; n],
            convergence: vec![1 << 16; n],
            speed: ONE << 16,
            efficiency: ONE,
            fixed: Vec::new(),
            walk_moving: false,
            share: Vec::new(),
            q: Vec::new(),
            rest: vec![[1 << 23; D]; n],
            pushes: Vec::new(),
            evaluations: 0,
        }
    }

    /// The same run with the nodes `fixed` marks held where they are: they still push and pull the others, but take no
    /// force and never move.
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

    /// The same run with each node taking `share` of its step (a drag's falloff), quantised to Q16.
    #[must_use]
    pub fn sharing(self, share: Vec<f64>) -> Self {
        Self {
            share: share.iter().map(|&s| q16(s, 65_536.0)).collect(),
            ..self
        }
    }

    /// Holds the nodes `fixed` marks from the next iteration on.
    pub fn set_fixed(&mut self, fixed: Vec<bool>) {
        self.fixed = fixed;
    }

    /// The run's settings.
    pub fn settings(&self) -> Settings {
        self.by.settings
    }

    /// The force evaluations of the last iteration: tree node-body pairs, plus one per node and one per edge.
    pub fn evaluations(&self) -> u64 {
        self.evaluations
    }

    fn held(&self, v: usize) -> bool {
        self.fixed.get(v).copied().unwrap_or(false)
    }

    fn share_of(&self, v: usize) -> u64 {
        self.share.get(v).map_or(ONE, |&s| u64::from(s))
    }

    /// One iteration over every node: `p` quantised to Q8 (exact when it came from the last call), forces, then moves,
    /// and `p` written back.
    pub fn iterate(&mut self, p: &mut [[f64; D]]) -> Moved {
        let n = p.len();
        self.q.clear();
        for at in &mut *p {
            let q = at.map(quantise);
            self.q.push(q);
            // Whole Q8 units from here on, so the edge loops can read them in f64
            *at = q.map(to_f64);
        }
        std::mem::swap(&mut self.old, &mut self.force);
        let tree = Tree::new(&self.q, &self.by.mass, self.by.theta);
        self.pushes.resize(n, [0; D]);
        let pairs = if self.walk_moving {
            let mut pairs = 0;
            for v in 0..n {
                if !self.held(v) {
                    self.pushes[v] = tree.repulsion_of(self.q[v], v, &mut pairs);
                }
            }
            pairs
        } else {
            tree.repulsions(&mut self.pushes)
        };
        self.evaluations = pairs + (n + self.by.edges.len()) as u64;
        // Per node, the exact sum of its terms, saturated once at the end
        let mut total = vec![[0_i64; D]; n];
        for v in 0..n {
            if self.held(v) {
                continue;
            }
            // The tree's sum is in Q16 per bit of mass; times scaling * mass that is all three fractions
            let repel = i64::from(self.by.repel[v]);
            let by = self.by.point.mass + self.by.point.repel;
            let push = self.pushes[v].map(|x| {
                if x.unsigned_abs() < 1 << 40 && repel < 1 << 22 {
                    (x * repel) >> by
                } else {
                    // Past 64 bits: light weights' masses have more of them, a hub's factor too
                    let far = 1_i128 << 60;
                    #[allow(clippy::cast_possible_truncation, reason = "clamped first")]
                    let x = ((i128::from(x) * i128::from(repel)) >> by).clamp(-far, far) as i64;
                    x
                }
            });
            let at = self.q[v].map(i64::from);
            let g = i64::from(self.by.gravity[v]);
            let pull = if self.by.settings.gravity_grows {
                at.map(|x| (x * g) >> (self.by.point.gravity - 8))
            } else {
                let d = norm(at);
                if d == 0 {
                    [0; D]
                } else {
                    // A 64-bit division per node
                    #[allow(clippy::cast_possible_wrap, reason = "d is below 2^30")]
                    at.map(|x| ((x * g) >> (self.by.point.gravity - 8)) * 256 / d as i64)
                }
            };
            total[v] = less(push, pull);
        }
        // The bits of the largest pull times distance, and of a node's sum of them over 2^8
        let [pull, degree] = self.by.pull_bits;
        let term = reach(&self.q) + 1 + pull;
        if self.by.separation == 0 && term <= 50 && term + degree <= 53 + 8 {
            self.pull_exact(p, &mut total);
        } else {
            self.pull_wide(&mut total);
        }
        for v in 0..n {
            self.force[v] = total[v].map(cap);
        }
        let mut moved = match self.by.settings.motion {
            Motion::Smooth => self.move_smooth(),
            Motion::Fast => self.move_fast(),
        };
        for (to, from) in p.iter_mut().zip(&self.q) {
            *to = from.map(to_f64);
        }
        moved.length_q8 = mean_edge(&self.q, p, &self.by.edges);
        moved
    }

    /// Adds the edges' pulls to the moving nodes' `total`, in f64: for linear attraction, and only where every product
    /// is below 2^50 (so below the cap too) and every sum a whole number of at most 2^53, so the result is [`FixedClassic::pull_wide`]'s to the bit.
    fn pull_exact(&self, p: &[[f64; D]], total: &mut [[i64; D]]) {
        let mut sums = vec![[0.0_f64; D]; total.len()];
        for (&[a, b], pull) in self.by.edges.iter().zip(&self.by.pull_f64) {
            let (a, b) = (a as usize, b as usize);
            // `p` is the positions over 2^8, which is the wide loop's shift
            let along = crate::space::sub(&p[a], &p[b]);
            let term = |at: f64| along.map(|x| floor(x * at));
            let (at_a, at_b) = (term(pull[0]), term(pull[1]));
            for axis in 0..D {
                sums[a][axis] -= at_a[axis];
            }
            for axis in 0..D {
                sums[b][axis] += at_b[axis];
            }
        }
        for (v, sum) in sums.iter().enumerate() {
            if !self.held(v) {
                #[allow(clippy::cast_possible_truncation, reason = "whole numbers below 2^53")]
                let sum = sum.map(|x| x as i64);
                total[v] = plus(total[v], sum);
            }
        }
    }

    /// Adds the edges' pulls to the moving nodes' `total`, whatever the weights, positions and attraction.
    fn pull_wide(&self, total: &mut [[i64; D]]) {
        let end = 1 << (62 - self.by.pull_bits[1]).min(PULL_CAP_BITS);
        for (&[a, b], pull) in self.by.edges.iter().zip(&self.by.pull) {
            let (a, b) = (a as usize, b as usize);
            let along = less(self.q[a].map(i64::from), self.q[b].map(i64::from));
            // Force over distance: 1 for linear attraction, a blend towards ln(1 + d) / d for LinLog, in Q16
            let pull = if self.by.separation == 0 {
                pull.map(i64::from)
            } else {
                let length = norm(along).max(1);
                let apart = ((length * self.by.unscale) >> 8).max(1);
                let ln = u64::from(ln_1p_q16(apart));
                let ratio = (ln << 16) / apart;
                let blend = ((ONE - u64::from(self.by.separation)) * ONE
                    + u64::from(self.by.separation) * ratio)
                    >> 16;
                #[allow(clippy::cast_possible_wrap, reason = "pulls are below 2^33")]
                pull.map(|x| ((u64::from(x) * blend) >> 16) as i64)
            };
            let term =
                |at: i64| along.map(|x| ((x * at) >> (self.by.point.pull - 8)).clamp(-end, end));
            if !self.held(a) {
                total[a] = less(total[a], term(pull[0]));
            }
            if !self.held(b) {
                total[b] = plus(total[b], term(pull[1]));
            }
        }
    }

    /// Node `v`'s swinging, its mass times the change of its force, in Q16 and [`Pace::fine`] more bits, and the sum of
    /// its last two forces in Q16. With weights the change is at least the forces' own precision.
    fn swing(&self, v: usize) -> (u128, u64) {
        let (force, old) = (self.force[v], self.old[v]);
        let change = norm(less(old, force));
        let mass = u64::from(self.by.mass[v]);
        let swinging = if self.by.pace.fine == 0 {
            mul_wide(change, mass, self.by.point.mass)
        } else {
            // Below 2^91
            ((u128::from(change.max(1)) * u128::from(mass)) << self.by.pace.fine)
                >> self.by.point.mass
        };
        (swinging, norm(plus(old, force)))
    }

    /// Moves node `v` by `step` (Q32) along its force, of length `f`; returns the distance moved (Q16) and its squared
    /// force (Q32), both saturated.
    fn step(&mut self, v: usize, f: u64, step: u64) -> (u64, u64) {
        let force = self.force[v];
        // All 32 fraction bits for a step below 2^-6, the upper 16 for a longer one: 26 bits or less until 2^10
        let (step, shift) = if step < 1 << 26 {
            (step, 16)
        } else {
            ((step >> 16).min(1 << 40), 0)
        };
        // In 64 bits where every product fits them, which is all but extreme weights
        let small = f < 1 << 36 && step < 1 << 26;
        for axis in 0..D {
            let rest = self.rest[v][axis];
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_possible_wrap,
                reason = "the rest masked to 24 bits, the move clamped or below 2^38"
            )]
            let (by, rest) = if small {
                let by = ((force[axis] * step as i64) >> shift) + i64::from(rest);
                (by >> 24, (by & 0xFF_FFFF) as i32)
            } else {
                let by = ((i128::from(force[axis]) * i128::from(step)) >> shift) + i128::from(rest);
                let far = 1_i128 << 40;
                ((by >> 24).clamp(-far, far) as i64, (by & 0xFF_FFFF) as i32)
            };
            self.rest[v][axis] = rest;
            let end = i64::from(kosmeo_fixed::POS_MAX);
            #[allow(clippy::cast_possible_truncation, reason = "clamped first")]
            let x = (i64::from(self.q[v][axis]) + by).clamp(-end, end) as i32;
            self.q[v][axis] = x;
        }
        // From 2^32 up the square is past 64 bits
        let f2 = if f < 1 << 32 { f * f } else { u64::MAX };
        (mul_shift(f, step, 16 + shift), f2)
    }

    /// `classic`'s smooth moves: per node, speed = convergence ln(1 + traction) / (1 + sqrt(swinging)).
    fn move_smooth(&mut self) -> Moved {
        let mut out = Moved::default();
        for v in 0..self.q.len() {
            let (swinging, twice) = self.swing(v);
            let damp = self.by.pace.damp(swinging);
            let traction = self.by.pace.traction.times(twice >> 1);
            let speed =
                u64::from(self.convergence[v]) * u64::from(ln_1p_q16(traction)) * ONE / damp;
            let f = norm(self.force[v]);
            // sqrt(speed f^2 / damp) = |f| sqrt(speed / damp)
            let ratio = narrow(u128::from(speed) * u128::from(ONE) / u128::from(damp));
            #[allow(clippy::cast_possible_truncation, reason = "at most 2^16")]
            let convergence = self
                .by
                .pace
                .convergence
                .times(mul_shift(f, u64::from(isqrt(ratio)), 16))
                .min(ONE) as u32;
            // Never 0: the next speed is a multiple of it, so a node that settled would not move again
            self.convergence[v] = convergence.max(1);
            let step = self.by.pace.step(mul_shift(speed, self.by.slow, 16));
            let step = mul_shift(step, self.share_of(v), 16);
            let (moved, f2) = self.step(v, f, step);
            out.moved_q16 = out.moved_q16.saturating_add(moved);
            out.energy_q16 = out.energy_q16.saturating_add(f2 >> 16);
        }
        out
    }

    /// `classic`'s fast moves: one global speed from the total swinging against the total traction (jitter tolerance
    /// 1), per node speed / (1 + sqrt(speed swinging)). The global state is updated in 128 bits, once per iteration.
    fn move_fast(&mut self) -> Moved {
        let n = self.q.len() as u128;
        // Twice the traction, halved once at the end: halved per node, the floors take it below the swinging it equals
        // on a first iteration, and the efficiency below would drop by half
        let (mut swinging, mut twice) = (0_u128, 0_u128);
        let mut swings = Vec::with_capacity(self.q.len());
        for v in 0..self.q.len() {
            let (swing, pulls) = self.swing(v);
            swings.push(narrow(swing));
            swinging += swing;
            twice += mul_wide(pulls, u64::from(self.by.mass[v]), self.by.point.mass);
        }
        let swinging = swinging >> self.by.pace.fine;
        let traction = twice >> 1;
        let one = u128::from(ONE);
        // jitter = max(sqrt(optimal), min(optimal traction / n^2, 10)), in Q16
        let mut jitter = u128::from(self.by.optimal_root).max(
            ((u128::from(self.by.optimal).saturating_mul(traction) / (n * n).max(1)) >> 16)
                .min(10 * one),
        );
        let min_efficiency = u128::from(q16(0.05, 65_536.0));
        let mut efficiency = u128::from(self.efficiency);
        if swinging > twice {
            if efficiency > min_efficiency {
                efficiency /= 2;
            }
            jitter = jitter.max(one);
        }
        let speed = u128::from(self.speed);
        // Saturating: extreme weights take the products past 128 bits, where a wrapped one would be a random speed
        let target = (jitter * efficiency)
            .saturating_mul(traction)
            .checked_div(swinging);
        if swinging.saturating_mul(one) > jitter.saturating_mul(traction) {
            if efficiency > min_efficiency {
                efficiency = (efficiency * 45_875) >> 16;
            }
        } else if speed < (1000 * one) << 16 {
            efficiency = (efficiency * 85_197) >> 16;
        }
        let speed = match target {
            Some(target) if target < speed => target,
            Some(target) => speed + (target - speed).min(speed / 2),
            None => speed + speed / 2,
        };
        let cap = u128::from(u64::MAX >> 8);
        #[allow(clippy::cast_possible_truncation, reason = "clamped first")]
        {
            self.efficiency = efficiency.min(cap) as u64;
            self.speed = speed.min(cap) as u64;
        }
        let mut out = Moved::default();
        for (v, swing) in swings.into_iter().enumerate() {
            // speed / (1 + sqrt(speed swinging)), with sqrt of a Q16 value in Q8 scaled up to Q16
            let damp = self.by.pace.damp(mul_wide(self.speed, swing, 32));
            let step = if self.speed < 1 << 48 {
                (self.speed << 16) / damp
            } else {
                narrow((u128::from(self.speed) << 16) / u128::from(damp))
            };
            let step = mul_shift(self.by.pace.step(step), self.share_of(v), 16);
            let (moved, f2) = self.step(v, norm(self.force[v]), step);
            out.moved_q16 = out.moved_q16.saturating_add(moved);
            out.energy_q16 = out.energy_q16.saturating_add(f2 >> 16);
        }
        out
    }
}

/// The positions as a job and a run list them.
pub(super) fn listed<const D: usize>(p: &[[f64; D]]) -> Vec<i32> {
    p.as_flattened().iter().map(|&x| quantise(x)).collect()
}

/// A list of vectors, from their numbers in a row.
pub(super) fn vectors<T: Copy, const D: usize>(list: &[T]) -> Vec<[T; D]> {
    list.as_chunks().0.to_vec()
}

impl Constants {
    /// The level starting at `start`, `axes` numbers per node, as a job: every constant an iteration reads, then the
    /// stop rule. Not generic, as the module would carry it twice.
    fn job(&self, axes: u32, start: Vec<i32>, stop: &LevelStop) -> LevelJob {
        let n = self.mass.len();
        let (offsets, neighbours, entries) = adjacency(n, &self.edges);
        let plain = self.point.pull == 16 && self.pull.iter().flatten().all(|&x| x == 1 << 16);
        let mut pulls = vec![0; if plain { 0 } else { neighbours.len() }];
        if !plain {
            for (entry, &pull) in entries.iter().flatten().zip(self.pull.iter().flatten()) {
                pulls[*entry] = pull;
            }
        }
        let (point, pace) = (&self.point, &self.pace);
        let smooth = self.settings.motion == Motion::Smooth;
        let mut constants = vec![
            u32::from(self.settings.gravity_grows) | u32::from(smooth) << 1,
            self.theta,
            self.separation,
            self.pull_bits[0],
            self.pull_bits[1],
            point.pull,
            point.mass,
            point.repel,
            point.gravity,
            pace.lift.cast_unsigned(),
            pace.fine,
            pace.traction.by,
            pace.traction.shift.cast_unsigned(),
            pace.convergence.by,
            pace.convergence.shift.cast_unsigned(),
            stop.cap,
            stop.tolerance,
            stop.unit,
        ];
        for x in [
            self.slow,
            self.optimal,
            self.optimal_root,
            pace.one,
            pace.root,
            self.unscale,
            stop.allowance,
        ] {
            #[allow(clippy::cast_possible_truncation, reason = "its two halves")]
            constants.extend([x as u32, (x >> 32) as u32]);
        }
        LevelJob {
            axes,
            offsets,
            neighbours,
            pulls,
            node: (0..n)
                .map(|v| [self.mass[v], self.repel[v], self.gravity[v]])
                .collect(),
            start,
            constants,
        }
    }
}

impl<const D: usize> FixedClassic<D> {
    /// The level starting at `p`, as a job. A run that holds nodes, shares steps or walks only the moving ones has none.
    pub fn job(&self, p: &[[f64; D]], stop: &LevelStop) -> LevelJob {
        debug_assert!(!self.walk_moving && self.share.is_empty() && !self.fixed.contains(&true));
        self.by.job(if D == 3 { 3 } else { 2 }, listed(p), stop)
    }

    /// Goes on from `state`, a level's that ran elsewhere.
    pub fn resume(&mut self, state: &LevelState) {
        self.force = vectors(&state.force);
        self.rest = vectors(&state.rest);
        self.convergence.clone_from(&state.convergence);
        self.speed = state.speed;
        self.efficiency = state.efficiency;
    }
}

#[cfg(test)]
impl LevelStop {
    /// The stop rule among a job's constants.
    pub fn of(constants: &[u32]) -> Self {
        Self {
            cap: constants[15],
            tolerance: constants[16],
            unit: constants[17],
            allowance: u64::from(constants[30]) | u64::from(constants[31]) << 32,
        }
    }
}

#[cfg(test)]
impl<const D: usize> FixedClassic<D> {
    /// The run a job describes, built from the job alone, and its stop rule.
    ///
    /// # Panics
    ///
    /// If the job has other axes or its neighbours don't go both ways.
    pub fn from_job(job: &LevelJob) -> (Self, LevelStop) {
        assert_eq!(job.axes as usize, D);
        let n = job.node.len();
        let (mut edges, mut pull) = (Vec::new(), Vec::new());
        let at = |v: usize| job.offsets[v] as usize..job.offsets[v + 1] as usize;
        let pull_of = |entry: usize| job.pulls.get(entry).copied().unwrap_or(1 << 16);
        for v in 0..n {
            for entry in at(v) {
                let u = job.neighbours[entry] as usize;
                if u > v {
                    let back = at(u).find(|&e| job.neighbours[e] as usize == v);
                    edges.push([v, u].map(|v| u32::try_from(v).expect("a node")));
                    pull.push([pull_of(entry), pull_of(back.expect("both ways"))]);
                }
            }
        }
        let graph = Graph::new(&kosmeo_core::GraphInput::new(
            u32::try_from(n).expect("a node count"),
            edges,
        ));
        let words = |i: usize| job.constants[i];
        let wide = |i: usize| u64::from(words(18 + 2 * i)) | u64::from(words(19 + 2 * i)) << 32;
        let signed = |i: usize| words(i).cast_signed();
        let point = Point {
            pull: words(5),
            mass: words(6),
            repel: words(7),
            gravity: words(8),
        };
        let factor = |i: usize| Factor {
            by: words(i),
            shift: signed(i + 1),
        };
        let by = Constants {
            settings: Settings {
                gravity_grows: words(0) & 1 == 1,
                motion: if words(0) & 2 == 2 {
                    Motion::Smooth
                } else {
                    Motion::Fast
                },
                // Read from their own fields below, never from here
                theta: f64::NAN,
                scaling: f64::NAN,
                gravity: f64::NAN,
                slow_down: f64::NAN,
                ..Settings::inferred(n)
            },
            theta: words(1),
            separation: words(2),
            pull_bits: [words(3), words(4)],
            pull_f64: pull
                .iter()
                .map(|ends| ends.map(|x| f64::from(x) / f64::from(1_u32 << (point.pull - 16))))
                .collect(),
            pull,
            mass: job.node.iter().map(|x| x[0]).collect(),
            repel: job.node.iter().map(|x| x[1]).collect(),
            gravity: job.node.iter().map(|x| x[2]).collect(),
            point,
            pace: Pace {
                one: wide(3),
                root: wide(4),
                lift: signed(9),
                fine: words(10),
                traction: factor(11),
                convergence: factor(13),
            },
            slow: wide(0),
            optimal: wide(1),
            optimal_root: wide(2),
            unscale: wide(5),
            ..Constants::new(&graph, None, Settings::inferred(n))
        };
        let run = Self {
            by,
            ..Self::new(&graph, None, Settings::inferred(n))
        };
        (run, LevelStop::of(&job.constants))
    }

    /// What the next iteration needs, to hand a level back.
    pub fn state(&self) -> LevelState {
        LevelState {
            force: self.force.as_flattened().to_vec(),
            rest: self.rest.as_flattened().to_vec(),
            convergence: self.convergence.clone(),
            speed: self.speed,
            efficiency: self.efficiency,
        }
    }
}

/// The graph and start the browser package's GPU driver checks a GPU with: a grid of 16 by 16 nodes, spread over the
/// plane or over space.
#[cfg(test)]
pub fn self_check_grid<const D: usize>() -> (Graph, Vec<[f64; D]>) {
    let side = 16_u32;
    let n = side * side;
    let edges = (0..n)
        .flat_map(|v| {
            [(v % side + 1 < side, v + 1), (v + side < n, v + side)]
                .map(|(is, u)| is.then_some([v, u]))
        })
        .flatten()
        .collect();
    let spread = |v: u32, by: u32| (f64::from(v * by % 4_093) - 2_046.0) * 97.0 / 256.0;
    (
        Graph::new(&kosmeo_core::GraphInput::new(n, edges)),
        (0..n)
            .map(|v| std::array::from_fn(|axis| spread(v, [1_667, 2_741, 3_559][axis])))
            .collect(),
    )
}

/// The hash the driver takes of the positions a level ends at.
#[cfg(test)]
pub fn self_check_hash<const D: usize>(q: &[[i32; D]]) -> u32 {
    q.iter().flatten().fold(0x811c_9dc5_u32, |hash, &x| {
        (hash ^ x.cast_unsigned()).wrapping_mul(0x0100_0193)
    })
}

#[cfg(test)]
/// `classic`'s tests, and the helpers the spring model's share.
pub mod tests {
    use kosmeo_core::GraphInput;

    use super::*;

    fn settle(
        graph: &Graph,
        settings: Settings,
        weight: Option<&[f64]>,
        iterations: usize,
    ) -> Vec<[f64; 2]> {
        let mut run = FixedClassic::new(graph, weight, settings);
        let mut p = crate::spiral(graph.node_count());
        for _ in 0..iterations {
            run.iterate(&mut p);
        }
        p
    }

    #[test]
    fn a_dense_graph_s_forces_stay_below_the_cap() {
        // 25,000 edges on 1,000 nodes: masses near 51, so the summed repulsion runs far past 2^30 in Q16, where the
        // first cap clamped 9 nodes in 10 and froze the layout
        let input = GraphInput::new(1_000, kosmeo_test_graphs::gnm(1_000, 25_000));
        let graph = Graph::new(&input);
        let mut run = FixedClassic::new(&graph, None, Settings::inferred(1_000));
        let mut p = crate::spiral(1_000);
        for i in 0..60 {
            run.iterate(&mut p);
            let capped = run
                .force
                .iter()
                .filter(|f| f.iter().any(|x| x.abs() == FORCE_CAP))
                .count();
            assert_eq!(capped, 0, "iteration {i}");
        }
    }

    /// One node with force `f` (Q16) per axis, stepped once by 1: where it ends (from the origin) and the move reported.
    fn step_once(f: i64) -> ([i32; 2], u64) {
        let graph = Graph::new(&GraphInput::new(1, Vec::new()));
        let mut run = FixedClassic::new(&graph, None, Settings::inferred(1));
        run.q = vec![[0; 2]];
        run.force = vec![[f, f]];
        let (moved, _) = run.step(0, norm([f, f]), ONE << 16);
        (run.q[0], moved)
    }

    #[test]
    fn a_shift_saturates_but_nothing_stays_nothing() {
        assert_eq!(shifted(1, -127), 1 << 127);
        assert_eq!(shifted(1, -128), u128::MAX);
        assert_eq!(shifted(0, -200), 0);
    }

    #[test]
    fn a_step_rounds_to_the_nearest_position() {
        // 2.75, 0.75 and 0.25 of a Q8 unit, either way: a floor would pull every node towards minus infinity
        for (f, q) in [(704, 3), (192, 1), (64, 0)] {
            assert_eq!(step_once(f).0, [q, q], "{f}");
            assert_eq!(step_once(-f).0, [-q, -q], "-{f}");
        }
    }

    #[test]
    fn steps_below_a_position_unit_add_up() {
        let graph = Graph::new(&GraphInput::new(1, Vec::new()));
        let mut run = FixedClassic::new(&graph, None, Settings::inferred(1));
        run.q = vec![[0; 2]];
        // A quarter of a Q8 unit, one way on x and the other on y: rounded on its own, each step is nothing
        run.force = vec![[64, -64]];
        for _ in 0..40 {
            run.step(0, norm([64, -64]), ONE << 16);
        }
        assert_eq!(run.q[0], [10, -10]);
    }

    #[test]
    fn a_move_below_a_q8_unit_still_counts() {
        // 0.5 of a Q8 unit per axis is a move of 181 in Q16; floored to Q8 it was 0, and a level of such moves settled
        // too soon
        assert_eq!(step_once(128).1, 181);
    }

    #[test]
    fn exact_f64_pulls_are_the_wide_ones_to_the_bit() {
        let mut rng = kosmeo_core::rng::Rng::new(9);
        let graph = Graph::new(&GraphInput::new(
            1_000,
            kosmeo_test_graphs::clustered(1_000, 4_000).edges,
        ));
        let weight: Vec<f64> = graph.edges().iter().map(|_| 4.0 * rng.next_f64()).collect();
        for weight in [None, Some(weight.as_slice())] {
            let mut run = FixedClassic::new(&graph, weight, Settings::inferred(1_000));
            run.q = (0..1_000)
                .map(|_| [0; 2].map(|_: i32| quantise(8_000.0 * (rng.next_f64() - 0.5))))
                .collect();
            let (mut exact, mut wide) = (vec![[0; 2]; 1_000], vec![[0; 2]; 1_000]);
            let p: Vec<[f64; 2]> = run.q.iter().map(|q| q.map(to_f64)).collect();
            run.pull_exact(&p, &mut exact);
            run.pull_wide(&mut wide);
            assert_eq!(exact, wide);
        }
    }

    #[test]
    fn an_edge_settles_where_attraction_meets_repulsion() {
        let graph = Graph::new(&GraphInput::new(2, vec![[0, 1]]));
        let settings = Settings {
            gravity: 0.0,
            ..Settings::inferred(2)
        };
        for motion in [Motion::Smooth, Motion::Fast] {
            let mut run = FixedClassic::new(&graph, None, Settings { motion, ..settings });
            let mut p = vec![[0.0, 0.0], [1.0, 0.5]];
            for _ in 0..2000 {
                run.iterate(&mut p);
            }
            let d = math::hypot(p[0][0] - p[1][0], p[0][1] - p[1][1]);
            assert!((d - 40_f64.sqrt()).abs() < 0.1, "{motion:?}: {d}");
        }
    }

    /// The mean edge length over the layout's spread, after 600 iterations from the spiral. Free of the layout's scale,
    /// which heavy weights shrink.
    fn shape(graph: &Graph, weight: &[f64], settings: Settings) -> f64 {
        let n = graph.node_count();
        let p = settle(graph, settings, Some(weight), 600);
        let edge = |&[a, b]: &[u32; 2]| {
            let (a, b) = (p[a as usize], p[b as usize]);
            math::hypot(a[0] - b[0], a[1] - b[1])
        };
        let edges = graph.edges();
        let mean = edges.iter().map(edge).sum::<f64>() / edges.len() as f64;
        let spread = p.iter().map(|q| q[0] * q[0] + q[1] * q[1]).sum::<f64>();
        mean / (spread / n as f64).sqrt()
    }

    /// A weight between 1 and `most` per edge, each power of ten as often as the next.
    fn weights(graph: &Graph, most: f64, seed: u64) -> Vec<f64> {
        let mut rng = kosmeo_core::rng::Rng::new(seed);
        let each = |_: &[u32; 2]| math::powf(most, rng.next_f64());
        graph.edges().iter().map(each).collect()
    }

    /// `want` is the shape under the same formulas in f64, as 0.3.x ran them.
    #[test]
    fn powers_of_the_weights_lay_out_as_f64_had_them() {
        let mut off = Vec::new();
        for (name, edges, wants) in [
            (
                "clustered",
                kosmeo_test_graphs::clustered(300, 1_200).edges,
                [1.3977, 1.3785],
            ),
            ("tree", kosmeo_test_graphs::deep_tree(300), [1.3179, 1.3109]),
        ] {
            let graph = Graph::new(&GraphInput::new(300, edges));
            for ((power, most), want) in [(2.0, 3e3), (3.0, 100.0)].into_iter().zip(wants) {
                let settings = Settings {
                    edge_weight_power: power,
                    ..Settings::inferred(300)
                };
                let got = shape(&graph, &weights(&graph, most, 5), settings);
                // Chance alone moves a tree's by 9 %
                if (got / want - 1.0).abs() > 0.2 {
                    off.push(format!(
                        "{name}, power {power}, to {most:e}: {got:.3} against {want:.3}"
                    ));
                }
            }
        }
        assert!(off.is_empty(), "{off:#?}");
    }

    /// `want` as above.
    #[test]
    fn light_and_heavy_weights_lay_out_as_f64_had_them() {
        let graph = Graph::new(&GraphInput::new(
            300,
            kosmeo_test_graphs::clustered(300, 1_200).edges,
        ));
        let mut off = Vec::new();
        for (motion, wants) in [
            (
                Motion::Fast,
                [0.6897, 0.4668, 0.5464, 0.6605, 0.7553, 0.9494],
            ),
            (
                Motion::Smooth,
                [0.8116, 0.4681, 0.5461, 0.6756, 0.7860, 0.9830],
            ),
        ] {
            for (most, want) in [1e-4, 1.0, 100.0, 1e4, 1e6, 1e12].into_iter().zip(wants) {
                let settings = Settings {
                    motion,
                    ..Settings::inferred(300)
                };
                let got = shape(&graph, &weights(&graph, most, 3), settings);
                if (got / want - 1.0).abs() > 0.05 {
                    off.push(format!(
                        "{motion:?} to {most:e}: {got:.3} against {want:.3}"
                    ));
                }
            }
        }
        assert!(off.is_empty(), "{off:#?}");
    }

    #[test]
    fn a_settled_smooth_run_moves_again_when_a_node_is_pulled_away() {
        let graph = Graph::new(&GraphInput::new(
            300,
            kosmeo_test_graphs::clustered(300, 1_200).edges,
        ));
        let settings = Settings {
            motion: Motion::Smooth,
            ..Settings::inferred(300)
        };
        let mut forces = FixedClassic::new(&graph, None, settings);
        let mut p = crate::spiral(300);
        for _ in 0..1_500 {
            forces.iterate(&mut p);
        }
        let mut fixed = vec![false; 300];
        fixed[0] = true;
        forces.set_fixed(fixed);
        p[0][0] += 200.0;
        let before = p.clone();
        for _ in 0..100 {
            forces.iterate(&mut p);
        }
        let still = (1..300).filter(|&v| p[v] == before[v]).count();
        assert_eq!(still, 0, "nodes that never moved");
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
        let plain = settle(&graph, base, None, 300);
        let variants = [
            settle(
                &graph,
                Settings {
                    hubs: Hubs::Centre,
                    ..base
                },
                None,
                300,
            ),
            settle(
                &graph,
                Settings {
                    hubs: Hubs::Outside,
                    ..base
                },
                None,
                300,
            ),
            settle(
                &graph,
                Settings {
                    cluster_separation: 1.0,
                    ..base
                },
                None,
                300,
            ),
            settle(
                &graph,
                Settings {
                    motion: Motion::Fast,
                    ..base
                },
                None,
                300,
            ),
            settle(
                &graph,
                Settings {
                    gravity_grows: false,
                    ..base
                },
                None,
                300,
            ),
            settle(&graph, base, Some(&[2.0; 8]), 300),
        ];
        for (i, p) in variants.iter().enumerate() {
            assert!(p.iter().flatten().all(|x| x.is_finite()), "variant {i}");
            assert_ne!(*p, plain, "variant {i}");
        }
    }

    #[test]
    fn the_same_input_gives_the_same_bytes() {
        let graph = Graph::new(&GraphInput::new(
            1_000,
            kosmeo_test_graphs::clustered(1_000, 4_000).edges,
        ));
        let settings = Settings::inferred(1_000);
        let (a, b) = (
            settle(&graph, settings, None, 300),
            settle(&graph, settings, None, 300),
        );
        assert!(a.iter().flatten().all(|x| x.is_finite()));
        assert_eq!(a, b);
    }

    /// The level the browser package's GPU driver runs before it trusts a GPU: 8 iterations.
    fn self_check_level<const D: usize>() -> LevelJob {
        let (graph, p) = self_check_grid::<D>();
        let settings = Settings {
            motion: Motion::Fast,
            ..Settings::inferred(p.len())
        };
        let stop = LevelStop {
            cap: 8,
            tolerance: 0,
            unit: 0,
            allowance: u64::MAX,
        };
        FixedClassic::new(&graph, None, settings).job(&p, &stop)
    }

    /// The hash of the positions `job` ends at.
    fn hash_of<const D: usize>(job: &LevelJob) -> u32 {
        let (mut run, stop) = FixedClassic::<D>::from_job(job);
        let mut p: Vec<[f64; D]> = job
            .start
            .as_chunks()
            .0
            .iter()
            .map(|q| q.map(|x| f64::from(x) / 256.0))
            .collect();
        for _ in 0..stop.cap {
            run.iterate(&mut p);
        }
        self_check_hash(&run.q)
    }

    /// When this fails, the driver's constants and hash have to follow: `CHECKS.plain` in
    /// `crates/bindings/wasm/gpu/driver.ts` takes the ones printed here.
    #[test]
    fn the_gpu_self_check_s_level_is_the_one_its_driver_knows() {
        let (plane, space) = (self_check_level::<2>(), self_check_level::<3>());
        println!("constants {:?}", plane.constants);
        println!("nodes {:?}", [0, 1, 17].map(|v| plane.node[v]));
        assert_eq!(
            (&plane.constants, &plane.node),
            (&space.constants, &space.node)
        );
        assert_eq!(
            [hash_of::<2>(&plane), hash_of::<3>(&space)],
            [3_213_434_358, 1_184_814_635]
        );
    }

    /// As above for the kernels of the options, `CHECKS.options` in the driver: the weights, masses and constants are made
    /// up in the ranges a weighted graph has.
    #[test]
    fn the_gpu_self_check_s_options_are_the_ones_its_driver_knows() {
        let (plane, space) = (self_check_level::<2>(), self_check_level::<3>());
        let of = |level: &LevelJob, [flags, separation, gravity]: [u32; 3]| {
            let mut job = level.clone();
            job.constants[..18].copy_from_slice(&[
                flags,
                230,
                separation,
                25,
                3,
                23,
                16,
                24,
                30,
                u32::MAX,
                16,
                72_733,
                8,
                92_328,
                15,
                8,
                0,
                0,
            ]);
            // Each the lower half of a wide one
            for (i, x) in [(20, 596_022_476), (24, 650), (26, 69_298), (28, 369_314)] {
                job.constants[i] = x;
            }
            for (v, node) in (0_u32..).zip(&mut job.node) {
                let mass = 65_514 + v * 37 % 100 * 4_300;
                *node = [mass, 2_560 * mass, gravity * mass];
            }
            job.pulls = (0_u32..256)
                .flat_map(|v| {
                    let at = job.offsets[v as usize] as usize..job.offsets[v as usize + 1] as usize;
                    job.neighbours[at]
                        .iter()
                        .map(move |u| 150_000 + (31 * v + 17 * u) % 100 * 290_000)
                })
                .collect();
            println!("constants {:?}", job.constants);
            job
        };
        // Fast with part LinLog and gravity that grows, then smooth with constant gravity
        let options = [[1, 32_768, 650], [2, 0, 115]];
        assert_eq!(
            options.map(|by| [hash_of::<2>(&of(&plane, by)), hash_of::<3>(&of(&space, by))]),
            [[2_720_384_023, 1_361_841_267], [717_139_881, 2_424_769_973]]
        );
    }

    #[test]
    fn a_huge_hub_stays_finite() {
        let n = 20_001_u32;
        let graph = Graph::new(&GraphInput::new(n, (1..n).map(|v| [0, v]).collect()));
        let settings = Settings::inferred(n as usize);
        let (a, b) = (
            settle(&graph, settings, None, 200),
            settle(&graph, settings, None, 200),
        );
        let limit = kosmeo_fixed::to_f64(kosmeo_fixed::POS_MAX);
        assert!(
            a.iter()
                .flatten()
                .all(|x| x.is_finite() && x.abs() <= limit)
        );
        assert_eq!(a, b);
    }

    #[test]
    fn extreme_weights_stay_finite() {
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
        for motion in [Motion::Smooth, Motion::Fast] {
            let settings = Settings {
                motion,
                ..Settings::inferred(8)
            };
            let p = settle(&graph, settings, Some(&[1e6; 8]), 300);
            assert!(p.iter().flatten().all(|x| x.is_finite()), "{motion:?}");
        }
    }

    #[test]
    fn any_number_of_capped_pulls_fits_a_node_s_sum() {
        let graph = Graph::new(&GraphInput::new(2, vec![[0, 1]]));
        let mut run = FixedClassic::new(&graph, None, Settings::inferred(2));
        let end = kosmeo_fixed::POS_MAX;
        run.q = vec![[-end, -end], [end, end]];
        (run.by.edges, run.by.pull) = (vec![[0, 1]; 1 << 22], vec![[1 << 24; 2]; 1 << 22]);
        run.by.pull_bits = [25, 23];
        // One node held, by a mask shorter than the graph
        run.fixed = vec![true];
        let mut total = vec![[0; 2]; 2];
        run.pull_wide(&mut total);
        assert_eq!(total[0], [0, 0]);
        assert!(total[1].iter().all(|&x| x < -FORCE_CAP), "{total:?}");
    }

    #[test]
    fn a_first_fast_step_does_not_count_as_jitter() {
        // With no force before it, the swinging is exactly twice the traction, which is not more than twice: half the
        // odd forces floored, it was, and every level began at half the speed
        let graph = Graph::new(&GraphInput::new(3, vec![[0, 1]]));
        let mut run = FixedClassic::new(&graph, None, Settings::inferred(3));
        run.q = vec![[0; 2]; 3];
        run.force = vec![[65_537, 0], [0, -65_539], [3, 0]];
        run.move_fast();
        // The 0.7 of a swinging above the jitter's share, without the half
        assert_eq!(run.efficiency, 45_875);
    }

    #[test]
    fn the_fast_speed_counts_traction_past_64_bits() {
        // Forces and masses at their caps: either total saturated at 2^64 a node was as large as the other, where the
        // swinging is twice the traction
        let graph = Graph::new(&GraphInput::new(1, Vec::new()));
        let speed = |force: i64, mass: u32| {
            let mut run = FixedClassic::new(&graph, None, Settings::inferred(1));
            (run.q, run.force, run.by.mass) = (vec![[0; 2]], vec![[force, 0]], vec![mass]);
            // Above any target, so the new speed is the target
            run.speed = 1 << 40;
            run.move_fast();
            run.speed
        };
        let mass = (1 << 24) - 1;
        // Past the jitter's bound of 10 both ways, so the same target
        assert_eq!(speed(FORCE_CAP, mass), speed(1 << 36, mass));
    }

    #[test]
    fn a_fast_run_at_its_speed_cap_still_steps() {
        // A still graph speeds up by half each iteration; at the cap a step times a share ran past 64 bits
        let graph = Graph::new(&GraphInput::new(1, Vec::new()));
        let mut run = FixedClassic::new(&graph, None, Settings::inferred(1));
        run.q = vec![[0; 2]];
        (run.force, run.old) = (vec![[1 << 16, 0]], vec![[1 << 16, 0]]);
        run.speed = u64::MAX >> 8;
        run.move_fast();
        assert_eq!(run.q[0], [kosmeo_fixed::POS_MAX, 0]);
    }

    #[test]
    fn fixed_nodes_never_move() {
        let graph = Graph::new(&GraphInput::new(
            1_000,
            kosmeo_test_graphs::clustered(1_000, 4_000).edges,
        ));
        let fixed: Vec<bool> = (0..1_000).map(|v| v % 2 == 0).collect();
        for walk in [false, true] {
            let mut run =
                FixedClassic::new(&graph, None, Settings::inferred(1_000)).fixing(fixed.clone());
            if walk {
                run = run.walking_moving();
            }
            let start: Vec<[f64; 2]> = crate::spiral(1_000)
                .iter()
                .map(|q| q.map(|x| kosmeo_fixed::to_f64(kosmeo_fixed::quantise(x))))
                .collect();
            let mut p = start.clone();
            for _ in 0..50 {
                run.iterate(&mut p);
            }
            for v in (0..1_000).filter(|&v| fixed[v]) {
                assert_eq!(p[v], start[v], "node {v}");
            }
            assert!((0..1_000).any(|v| !fixed[v] && p[v] != start[v]));
        }
    }

    /// How far the nodes' moves between `start` and `end` turn off the way of their forces by the formulas in f64, summed
    /// over every pair: the root mean square of the difference between the two directions (0 the same, 2 opposite). Each
    /// force is given over the distance it acts along: `push` of two nodes, `pull` of an edge, `centre` towards the mean.
    pub fn off_course<const D: usize>(
        edges: &[[u32; 2]],
        [start, end]: [&[[f64; D]]; 2],
        push: impl Fn(usize, usize, f64) -> f64,
        pull: impl Fn(f64) -> f64,
        centre: impl Fn(usize) -> f64,
    ) -> f64 {
        use crate::space::{length, sub};
        let n = start.len();
        let mean: [f64; D] =
            std::array::from_fn(|axis| start.iter().map(|q| q[axis]).sum::<f64>() / n as f64);
        let mut force = vec![[0.0; D]; n];
        let mut add = |v: usize, along: &[f64; D], by: f64| {
            for axis in 0..D {
                force[v][axis] += along[axis] * by;
            }
        };
        for v in 0..n {
            for u in (0..n).filter(|&u| u != v) {
                let along = sub(&start[v], &start[u]);
                add(v, &along, push(v, u, length(&along)));
            }
            add(v, &sub(&start[v], &mean), -centre(v));
        }
        for &[a, b] in edges {
            let (a, b) = (a as usize, b as usize);
            let along = sub(&start[a], &start[b]);
            let by = pull(length(&along));
            add(a, &along, -by);
            add(b, &along, by);
        }
        let way = |v: &[f64; D]| v.map(|x| x / length(v));
        let off = (0..n).map(|v| {
            let turn = sub(&way(&sub(&end[v], &start[v])), &way(&force[v]));
            length(&turn) * length(&turn)
        });
        (off.sum::<f64>() / n as f64).sqrt()
    }

    #[test]
    fn the_first_move_follows_the_formulas() {
        fn off<const D: usize>(graph: &Graph, motion: Motion) -> f64 {
            let mut rng = kosmeo_core::rng::Rng::new(11);
            let mut start: Vec<[f64; D]> = (0..1_000)
                .map(|_| std::array::from_fn(|_| to_f64(quantise(400.0 * (rng.next_f64() - 0.5)))))
                .collect();
            // Gravity pulls towards the origin: the mean is there to a Q8 unit
            for axis in 0..D {
                let mean = start.iter().map(|q| q[axis]).sum::<f64>() / 1_000.0;
                for q in &mut start {
                    q[axis] = to_f64(quantise(q[axis] - mean));
                }
            }
            let settings = Settings {
                motion,
                theta: 0.0,
                ..Settings::inferred(1_000)
            };
            let mut end = start.clone();
            FixedClassic::new(graph, None, settings).iterate(&mut end);
            let mass = |v: usize| 1.0 + graph.neighbours(v).len() as f64;
            off_course(
                &graph.edges(),
                [&start, &end],
                |a, b, d| settings.scaling * mass(a) * mass(b) / (d * d),
                |_| 1.0,
                |v| settings.gravity * mass(v),
            )
        }
        let graph = Graph::new(&GraphInput::new(
            1_000,
            kosmeo_test_graphs::clustered(1_000, 4_000).edges,
        ));
        for motion in [Motion::Smooth, Motion::Fast] {
            let off = [off::<2>(&graph, motion), off::<3>(&graph, motion)];
            assert!(off.iter().all(|&off| off < 0.01), "{motion:?}: {off:?}");
        }
    }

    #[test]
    fn a_plane_in_space_is_the_plane() {
        let graph = Graph::new(&GraphInput::new(
            1_000,
            kosmeo_test_graphs::clustered(1_000, 4_000).edges,
        ));
        for motion in [Motion::Smooth, Motion::Fast] {
            let settings = Settings {
                motion,
                ..Settings::inferred(1_000)
            };
            let mut p = crate::spiral(1_000);
            let mut q: Vec<[f64; 3]> = p.iter().map(|&[x, y]| [x, y, 0.0]).collect();
            let mut plane = FixedClassic::new(&graph, None, settings);
            let mut space = FixedClassic::new(&graph, None, settings);
            for i in 0..50 {
                assert_eq!(plane.iterate(&mut p), space.iterate(&mut q), "{i}");
                assert_eq!(plane.evaluations(), space.evaluations());
            }
            let flat: Vec<[f64; 3]> = p.iter().map(|&[x, y]| [x, y, 0.0]).collect();
            assert_eq!(flat, q);
        }
    }

    #[test]
    fn a_huge_hub_in_space_stays_finite() {
        let leaves = 20_000;
        let graph = Graph::new(&GraphInput::new(
            leaves + 1,
            (1..=leaves).map(|v| [0, v]).collect(),
        ));
        let [a, b] = [(); 2].map(|()| {
            let mut rng = kosmeo_core::rng::Rng::new(2);
            let mut p: Vec<[f64; 3]> = (0..=leaves)
                .map(|_| crate::space::in_ball(&mut rng, 600.0))
                .collect();
            let mut run = FixedClassic::new(&graph, None, Settings::inferred(20_001));
            for _ in 0..200 {
                run.iterate(&mut p);
            }
            p
        });
        let end = to_f64(kosmeo_fixed::POS_MAX);
        assert!(a.iter().flatten().all(|x| x.abs() < end));
        assert_eq!(a, b);
    }
}
