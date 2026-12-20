//! The warm start (design section 11): nodes with a previous position start there, new nodes start next to their
//! placed neighbours or in rings around an anchor, pinned nodes never move, and the mean move of the others is capped by
//! [`MoveCap`]. Shared by the engines; positions here are the caller's, in its units.

use crate::geometry::Point;
use crate::graph::Graph;
use crate::math;
use crate::options::{LayoutOptions, MoveCap, MoveKind, Place, Tuning};
use crate::{LayoutError, Result};

/// How far apart seeded nodes start, in anchor radii: along a ring and from one ring to the next (grafeo-ui's
/// `SEED_GAP`).
pub const SEED_GAP: f64 = 2.5;
/// The first ring's radius, in anchor radii.
pub const FIRST_RING: f64 = 4.0;
/// How far from its placed neighbours' middle a new node starts, in edge lengths.
pub const BESIDE: f64 = 0.5;

/// A warm start read from the options.
#[derive(Debug, Clone, PartialEq)]
pub struct Warm {
    /// Per node, its previous position; NaN for a new node.
    pub previous: Vec<Point>,
    /// Per node, whether it keeps its previous position exactly.
    pub pinned: Vec<bool>,
    /// The node whose new neighbours are seeded around it.
    pub anchor: Option<usize>,
    /// The cap on the mean move of the placed nodes that aren't pinned, in edge lengths.
    pub cap: f64,
    /// Which nodes the run places; with [`Place::New`] every placed node is pinned.
    pub place: Place,
    /// The caller's own pins (`pinned`), which `place: "new"` widens to every placed node in [`Warm::pinned`].
    pub caller: Vec<bool>,
    /// The seed rings and the gap beside placed neighbours ([`Tuning::seed_gap`], `first_ring`, `beside`).
    pub tuning: Tuning,
}

/// `count` spots in rings around `centre`, as grafeo-ui's `seedAround` places them: rings from `first_ring` times
/// `size` outward, `seed_gap` times `size` apart, and on a ring as many as fit at least that far apart along it, at
/// equal steps that leave one step open (two rings hold 8 and 15 at [`FIRST_RING`] and [`SEED_GAP`]).
pub fn rings(centre: Point, size: f64, count: usize, tuning: &Tuning) -> Vec<Point> {
    let (first, gap) = (tuning.first_ring, tuning.seed_gap);
    let mut out = Vec::with_capacity(count);
    let mut ring = 0.0;
    while out.len() < count {
        let radius = size * (first + gap * ring);
        // The chord between neighbours on the ring is the gap: asin(gap / (2 radius)), the same on every scale
        let half = gap / (2.0 * (first + gap * ring));
        let arc = math::atan2(half, (1.0 - half * half).sqrt());
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a few dozen spots per ring"
        )]
        let steps = (std::f64::consts::PI / arc).floor() as usize;
        let batch = steps.saturating_sub(1).max(1).min(count - out.len());
        for k in 0..batch {
            let angle = std::f64::consts::TAU * (k + 1) as f64 / (batch + 1) as f64;
            out.push([
                centre[0] + radius * math::cos(angle),
                centre[1] + radius * math::sin(angle),
            ]);
        }
        ring += 1.0;
    }
    out
}

impl Warm {
    /// The warm start of `options` for `n` nodes: `None` without `previous`, or when no node has a previous position
    /// (then it is a cold start).
    ///
    /// # Errors
    ///
    /// [`LayoutError::LengthMismatch`] for a `previous` or `pinned` of the wrong length,
    /// [`LayoutError::OptionOutOfRange`] for an infinite previous coordinate or an `anchor` past the node count, and
    /// [`LayoutError::NoPrevious`] for a pinned or anchor node without a previous position, and
    /// [`LayoutError::OptionOutOfRange`] for `place: "new"` without a node that has a previous position (nothing to
    /// keep still).
    pub fn from_options(options: &LayoutOptions, n: usize) -> Result<Option<Self>> {
        let refuse = |option, value: f64, range| {
            Err(LayoutError::OptionOutOfRange {
                option,
                value,
                range,
            })
        };
        if let Some(anchor) = options.anchor
            && anchor as usize >= n
        {
            return refuse(
                "anchor",
                f64::from(anchor),
                "a node index below the node count",
            );
        }
        let previous: Vec<Point> = match &options.previous {
            Some(flat) if flat.len() != 2 * n => {
                return Err(LayoutError::LengthMismatch {
                    what: "previous",
                    per: "coordinate, two per node",
                    expected: 2 * n,
                    got: flat.len(),
                });
            }
            Some(flat) => {
                if let Some(&x) = flat.iter().find(|x| x.is_infinite()) {
                    return refuse("previous", f64::from(x), "finite, or NaN for a new node");
                }
                flat.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|q| {
                        if q[0].is_nan() || q[1].is_nan() {
                            [f64::NAN; 2]
                        } else {
                            [f64::from(q[0]), f64::from(q[1])]
                        }
                    })
                    .collect()
            }
            None => vec![[f64::NAN; 2]; n],
        };
        let pinned = match &options.pinned {
            Some(pins) if pins.len() != n => {
                return Err(LayoutError::LengthMismatch {
                    what: "pinned",
                    per: "node",
                    expected: n,
                    got: pins.len(),
                });
            }
            Some(pins) => pins.clone(),
            None => vec![false; n],
        };
        let lacks = |v: usize| previous[v][0].is_nan();
        if let Some(v) = (0..n).find(|&v| pinned[v] && lacks(v)) {
            return Err(LayoutError::NoPrevious {
                option: "pinned",
                node: index(v),
            });
        }
        if let Some(anchor) = options.anchor.filter(|&a| lacks(a as usize)) {
            return Err(LayoutError::NoPrevious {
                option: "anchor",
                node: anchor,
            });
        }
        if (0..n).all(lacks) {
            if options.place == Place::New {
                return refuse(
                    "place",
                    f64::NAN,
                    "\"all\", or \"new\" with a `previous` position for some node",
                );
            }
            return Ok(None);
        }
        // Placing only the new nodes: every placed node is held exactly, as a pinned one
        let caller = pinned.clone();
        let pinned = match options.place {
            Place::All => pinned,
            Place::New => (0..n).map(|v| !lacks(v)).collect(),
        };
        let MoveCap { change, hide } = options.move_cap;
        Ok(Some(Self {
            previous,
            pinned,
            anchor: options.anchor.map(|a| a as usize),
            cap: f64::from(match options.move_kind {
                MoveKind::Change => change,
                MoveKind::Hide => hide,
            }),
            place: options.place,
            tuning: options.tuning,
            caller,
        }))
    }

    /// Where each node is shown while `place: "new"` relaxes, given where the run starts (`start`, from
    /// [`Warm::start`]): a placed node at its previous position; a new node at the anchor, else at its first placed
    /// neighbour, else at its seed.
    pub fn origins(&self, graph: &Graph, start: &[Point]) -> Vec<Point> {
        (0..self.previous.len())
            .map(|v| {
                if self.placed(v) {
                    return self.previous[v];
                }
                let from = self.anchor.or_else(|| {
                    graph
                        .neighbours(v)
                        .iter()
                        .map(|&u| u as usize)
                        .find(|&u| self.placed(u))
                });
                from.map_or(start[v], |u| self.previous[u])
            })
            .collect()
    }

    /// Whether node `v` has a previous position.
    pub fn placed(&self, v: usize) -> bool {
        !self.previous[v][0].is_nan()
    }

    /// The mean length of the edges with both ends placed, if any has a length.
    pub fn length(&self, graph: &Graph) -> Option<f64> {
        let (mut sum, mut count) = (0.0, 0_u32);
        for [a, b] in graph.edges() {
            let (a, b) = (a as usize, b as usize);
            if self.placed(a) && self.placed(b) {
                let (p, q) = (self.previous[a], self.previous[b]);
                sum += math::hypot(p[0] - q[0], p[1] - q[1]);
                count += 1;
            }
        }
        (sum > 0.0).then(|| sum / f64::from(count))
    }

    /// Where every node starts: a placed node at its previous position; with an anchor, the new nodes in [`rings`]
    /// around it (`radius` its size), in index order; without one, each new node `beside` `length` from the middle
    /// of its placed neighbours, in index order and repeated while that places more, and the rest in rings around
    /// the middle of the placed nodes.
    pub fn start(&self, graph: &Graph, radius: &[f64], length: f64) -> Vec<Point> {
        let n = self.previous.len();
        let mut p = self.previous.clone();
        let mut fresh: Vec<usize> = (0..n).filter(|&v| !self.placed(v)).collect();
        let size_of = |v: usize| {
            if radius[v] > 0.0 {
                radius[v]
            } else {
                length / 4.0
            }
        };
        if let Some(anchor) = self.anchor {
            for (&v, spot) in
                fresh
                    .iter()
                    .zip(rings(p[anchor], size_of(anchor), fresh.len(), &self.tuning))
            {
                p[v] = spot;
            }
            return p;
        }
        // Each new node's pass, as passes over the new nodes in index order, repeated while they place more, would
        // place it: a placed neighbour gives the first, a new one earlier in the same pass (a lower index) its own
        // pass, a later one the pass after. A 0-1 breadth-first search finds them in O(n + m), and placing by pass,
        // then by index, adds the same floats in the same order as the passes did
        let mut pass = vec![usize::MAX; n];
        let mut queue = std::collections::VecDeque::new();
        for &v in &fresh {
            if graph.neighbours(v).iter().any(|&u| self.placed(u as usize)) {
                pass[v] = 1;
                queue.push_back(v);
            }
        }
        while let Some(u) = queue.pop_front() {
            for &w in graph.neighbours(u) {
                let w = w as usize;
                if self.placed(w) {
                    continue;
                }
                let next = if u < w { pass[u] } else { pass[u] + 1 };
                if next < pass[w] {
                    pass[w] = next;
                    if u < w {
                        queue.push_front(w);
                    } else {
                        queue.push_back(w);
                    }
                }
            }
        }
        let last = fresh
            .iter()
            .map(|&v| pass[v])
            .filter(|&k| k != usize::MAX)
            .max()
            .unwrap_or(0);
        let mut by_pass = vec![Vec::new(); last + 1];
        for &v in fresh.iter().filter(|&&v| pass[v] != usize::MAX) {
            by_pass[pass[v]].push(v);
        }
        for v in by_pass.into_iter().flatten() {
            let (mut sum, mut count) = ([0.0; 2], 0.0);
            for &u in graph.neighbours(v) {
                let q = p[u as usize];
                if !q[0].is_nan() {
                    sum = [sum[0] + q[0], sum[1] + q[1]];
                    count += 1.0;
                }
            }
            let turn = math::GOLDEN * v as f64;
            p[v] = [
                sum[0] / count + self.tuning.beside * length * math::cos(turn),
                sum[1] / count + self.tuning.beside * length * math::sin(turn),
            ];
        }
        fresh.retain(|&v| pass[v] == usize::MAX);
        if let Some(&first) = fresh.first() {
            let placed: Vec<Point> = (0..n).filter(|&v| self.placed(v)).map(|v| p[v]).collect();
            let count = placed.len() as f64;
            let middle = placed.iter().fold([0.0; 2], |sum, q| {
                [sum[0] + q[0] / count, sum[1] + q[1] / count]
            });
            for (&v, spot) in
                fresh
                    .iter()
                    .zip(rings(middle, size_of(first), fresh.len(), &self.tuning))
            {
                p[v] = spot;
            }
        }
        p
    }

    /// Without pinned nodes, takes out the run's drift as a whole: the linear map and shift that bring the placed nodes
    /// closest to their previous positions (least squares) are applied to every node, so a layout that only grew,
    /// slid, turned or lost the frame's stretch counts as unmoved. With pinned nodes those hold the frame, and nothing
    /// is aligned.
    fn align(&self, p: &mut [Point]) {
        if self.pinned.iter().any(|&pin| pin) {
            return;
        }
        let placed: Vec<usize> = (0..p.len()).filter(|&v| self.placed(v)).collect();
        let count = placed.len() as f64;
        let mean = |of: &dyn Fn(usize) -> Point| {
            placed.iter().fold([0.0; 2], |sum, &v| {
                let q = of(v);
                [sum[0] + q[0] / count, sum[1] + q[1] / count]
            })
        };
        let (now, was) = (mean(&|v| p[v]), mean(&|v| self.previous[v]));
        // A = (sum r d^T) (sum d d^T)^-1, d the centred positions now and r the centred previous ones
        let (mut dd, mut rd) = ([[0.0; 2]; 2], [[0.0; 2]; 2]);
        for &v in &placed {
            let d = [p[v][0] - now[0], p[v][1] - now[1]];
            let r = [self.previous[v][0] - was[0], self.previous[v][1] - was[1]];
            for i in 0..2 {
                for j in 0..2 {
                    dd[i][j] += d[i] * d[j];
                    rd[i][j] += r[i] * d[j];
                }
            }
        }
        let det = dd[0][0] * dd[1][1] - dd[0][1] * dd[1][0];
        // All placed nodes on one line (or NaN): no map to fit
        let flat = det.abs() <= 1e-12 * (dd[0][0] * dd[1][1]).abs().max(f64::MIN_POSITIVE);
        if flat || det.is_nan() {
            return;
        }
        let inverse = [
            [dd[1][1] / det, -dd[0][1] / det],
            [-dd[1][0] / det, dd[0][0] / det],
        ];
        let mut map = [[0.0; 2]; 2];
        for i in 0..2 {
            for j in 0..2 {
                map[i][j] = rd[i][0] * inverse[0][j] + rd[i][1] * inverse[1][j];
            }
        }
        // A mirror image would flip the picture: keep the run as it is then
        if map[0][0] * map[1][1] - map[0][1] * map[1][0] <= 0.0 {
            return;
        }
        for q in p.iter_mut() {
            let d = [q[0] - now[0], q[1] - now[1]];
            *q = [
                was[0] + map[0][0] * d[0] + map[0][1] * d[1],
                was[1] + map[1][0] * d[0] + map[1][1] * d[1],
            ];
        }
    }

    /// Holds `p` to the warm start: pinned nodes back at their previous position exactly, and if the placed nodes
    /// that aren't pinned moved more than the cap times `length` on average, every one of their moves scaled back
    /// towards its previous position until the mean is at the cap. New nodes are left where they are.
    pub fn hold(&self, p: &mut [Point], length: f64) {
        self.align(p);
        let (mut total, mut count) = (0.0, 0.0);
        for (v, q) in p.iter_mut().enumerate() {
            if self.pinned[v] {
                *q = self.previous[v];
            } else if self.placed(v) {
                let was = self.previous[v];
                total += math::hypot(q[0] - was[0], q[1] - was[1]);
                count += 1.0;
            }
        }
        let limit = self.cap * length;
        if count == 0.0 || total / count <= limit {
            return;
        }
        let keep = limit / (total / count);
        for (v, q) in p.iter_mut().enumerate() {
            if self.placed(v) && !self.pinned[v] {
                let was = self.previous[v];
                *q = [
                    was[0] + (q[0] - was[0]) * keep,
                    was[1] + (q[1] - was[1]) * keep,
                ];
            }
        }
    }
}

fn index(v: usize) -> u32 {
    u32::try_from(v).expect("node counts fit in u32")
}

#[cfg(test)]
mod tests {
    use crate::GraphInput;

    use super::*;

    fn options(previous: Vec<f32>) -> LayoutOptions {
        LayoutOptions {
            previous: Some(previous),
            ..LayoutOptions::default()
        }
    }

    /// [`Warm::start`] as it was before its passes became one search: the reference the search must equal.
    fn start_by_passes(warm: &Warm, graph: &Graph, radius: &[f64], length: f64) -> Vec<Point> {
        let n = warm.previous.len();
        let mut p = warm.previous.clone();
        let mut fresh: Vec<usize> = (0..n).filter(|&v| !warm.placed(v)).collect();
        let size_of = |v: usize| {
            if radius[v] > 0.0 {
                radius[v]
            } else {
                length / 4.0
            }
        };
        loop {
            let before = fresh.len();
            fresh.retain(|&v| {
                let (mut sum, mut count) = ([0.0; 2], 0.0);
                for &u in graph.neighbours(v) {
                    let q = p[u as usize];
                    if !q[0].is_nan() {
                        sum = [sum[0] + q[0], sum[1] + q[1]];
                        count += 1.0;
                    }
                }
                if count == 0.0 {
                    return true;
                }
                let turn = math::GOLDEN * v as f64;
                p[v] = [
                    sum[0] / count + warm.tuning.beside * length * math::cos(turn),
                    sum[1] / count + warm.tuning.beside * length * math::sin(turn),
                ];
                false
            });
            if fresh.is_empty() || fresh.len() == before {
                break;
            }
        }
        if let Some(&first) = fresh.first() {
            let placed: Vec<Point> = (0..n).filter(|&v| warm.placed(v)).map(|v| p[v]).collect();
            let count = placed.len() as f64;
            let middle = placed.iter().fold([0.0; 2], |sum, q| {
                [sum[0] + q[0] / count, sum[1] + q[1] / count]
            });
            for (&v, spot) in
                fresh
                    .iter()
                    .zip(rings(middle, size_of(first), fresh.len(), &warm.tuning))
            {
                p[v] = spot;
            }
        }
        p
    }

    #[test]
    fn the_start_places_new_nodes_as_the_passes_did() {
        let mut rng = crate::rng::Rng::new(7);
        let mut cases: Vec<(Graph, Vec<f32>)> = Vec::new();
        // A path placed at its last node only: the passes placed one node each
        let path = Graph::new(&GraphInput::new(
            200,
            (1..200).map(|v| [v - 1, v]).collect(),
        ));
        let mut at_end = vec![f32::NAN; 400];
        at_end[398..].copy_from_slice(&[3.0, 4.0]);
        cases.push((path, at_end));
        // Random graphs, about half their nodes new, some new parts with no placed node
        for _ in 0..20 {
            let edges: Vec<[u32; 2]> = (0..90)
                .map(|_| [rng.below(60), rng.below(60)].map(index))
                .collect();
            let previous: Vec<f32> = (0..60_u16)
                .flat_map(|v| {
                    if rng.next_f64() < 0.5 {
                        [f32::NAN; 2]
                    } else {
                        [f32::from(v), f32::from(v * 7 % 11)]
                    }
                })
                .collect();
            cases.push((Graph::new(&GraphInput::new(60, edges)), previous));
        }
        let bits = |p: Vec<Point>| {
            p.iter()
                .flat_map(|q| q.map(f64::to_bits))
                .collect::<Vec<_>>()
        };
        for (graph, previous) in cases {
            let n = graph.node_count();
            let Some(warm) = Warm::from_options(&options(previous), n).unwrap() else {
                continue;
            };
            let radius = vec![1.5; n];
            assert_eq!(
                bits(warm.start(&graph, &radius, 20.0)),
                bits(start_by_passes(&warm, &graph, &radius, 20.0))
            );
        }
    }

    #[test]
    fn rings_hold_8_then_15_as_grafeo_ui_seeds_them() {
        let spots = rings([10.0, 20.0], 2.0, 23, &Tuning::DEFAULT);
        let distance = |q: Point| math::hypot(q[0] - 10.0, q[1] - 20.0);
        assert!(spots[..8].iter().all(|&q| (distance(q) - 8.0).abs() < 1e-9));
        assert!(
            spots[8..]
                .iter()
                .all(|&q| (distance(q) - 13.0).abs() < 1e-9)
        );
        // The first spot one ninth of the way round, as bloomSeeds leaves count + 1 steps
        let first = math::atan2(spots[0][1] - 20.0, spots[0][0] - 10.0);
        assert!((first - std::f64::consts::TAU / 9.0).abs() < 1e-12);
    }

    #[test]
    fn bad_warm_starts_are_refused_with_the_reason() {
        let nan = f32::NAN;
        assert!(matches!(
            Warm::from_options(&options(vec![0.0; 3]), 2),
            Err(LayoutError::LengthMismatch {
                what: "previous",
                ..
            })
        ));
        assert!(matches!(
            Warm::from_options(&options(vec![0.0, f32::INFINITY, 1.0, 1.0]), 2),
            Err(LayoutError::OptionOutOfRange {
                option: "previous",
                ..
            })
        ));
        let pinned_new = LayoutOptions {
            pinned: Some(vec![false, true]),
            ..options(vec![0.0, 0.0, nan, nan])
        };
        assert_eq!(
            Warm::from_options(&pinned_new, 2),
            Err(LayoutError::NoPrevious {
                option: "pinned",
                node: 1
            })
        );
        let pinned_cold = LayoutOptions {
            pinned: Some(vec![true, false]),
            ..LayoutOptions::default()
        };
        assert_eq!(
            Warm::from_options(&pinned_cold, 2),
            Err(LayoutError::NoPrevious {
                option: "pinned",
                node: 0
            })
        );
        let anchor_new = LayoutOptions {
            anchor: Some(1),
            ..options(vec![0.0, 0.0, nan, nan])
        };
        assert_eq!(
            Warm::from_options(&anchor_new, 2),
            Err(LayoutError::NoPrevious {
                option: "anchor",
                node: 1
            })
        );
        let anchor_past = LayoutOptions {
            anchor: Some(2),
            ..options(vec![0.0; 4])
        };
        assert!(matches!(
            Warm::from_options(&anchor_past, 2),
            Err(LayoutError::OptionOutOfRange {
                option: "anchor",
                ..
            })
        ));
        // Nothing placed: a cold start
        assert_eq!(Warm::from_options(&options(vec![nan; 4]), 2), Ok(None));
    }

    #[test]
    fn new_nodes_start_beside_their_placed_neighbours_and_the_rest_near_the_middle() {
        // 0 - 1 placed, 2 hangs off 1, 3 hangs off 2 (placed in a second round), 4 has no placed path
        let graph = Graph::new(&GraphInput::new(5, vec![[0, 1], [1, 2], [2, 3]]));
        let nan = f32::NAN;
        let warm = Warm::from_options(
            &options(vec![0.0, 0.0, 10.0, 0.0, nan, nan, nan, nan, nan, nan]),
            5,
        )
        .unwrap()
        .unwrap();
        let length = warm.length(&graph).unwrap();
        assert!((length - 10.0).abs() < 1e-12);
        let p = warm.start(&graph, &[1.0; 5], length);
        assert_eq!(
            (p[0], p[1]),
            ([0.0, 0.0], [10.0, 0.0]),
            "placed nodes start where they were"
        );
        let near = |a: Point, b: Point| math::hypot(a[0] - b[0], a[1] - b[1]);
        assert!((near(p[2], p[1]) - BESIDE * length).abs() < 1e-9);
        assert!((near(p[3], p[2]) - BESIDE * length).abs() < 1e-9);
        // The middle of the placed nodes is (5, 0); the first ring is 4 radii out
        assert!((near(p[4], [5.0, 0.0]) - FIRST_RING).abs() < 1e-9);
        assert!(p.iter().all(|q| q[0].is_finite() && q[1].is_finite()));
    }

    #[test]
    fn with_an_anchor_the_new_nodes_start_in_rings_around_it() {
        let graph = Graph::new(&GraphInput::new(4, vec![[0, 1], [1, 2], [1, 3]]));
        let nan = f32::NAN;
        let warm = Warm::from_options(
            &LayoutOptions {
                anchor: Some(1),
                ..options(vec![0.0, 0.0, 30.0, 0.0, nan, nan, nan, nan])
            },
            4,
        )
        .unwrap()
        .unwrap();
        let p = warm.start(&graph, &[5.0, 3.0, 5.0, 5.0], 30.0);
        assert_eq!(&p[2..], &rings([30.0, 0.0], 3.0, 2, &Tuning::DEFAULT)[..]);
    }

    #[test]
    fn place_new_pins_every_placed_node_and_shows_new_ones_at_their_origin() {
        // 0 - 1 placed, 2 hangs off 1, 3 off 2 only (no placed neighbour)
        let graph = Graph::new(&GraphInput::new(4, vec![[0, 1], [1, 2], [2, 3]]));
        let nan = f32::NAN;
        let options = LayoutOptions {
            place: Place::New,
            ..options(vec![0.0, 0.0, 10.0, 0.0, nan, nan, nan, nan])
        };
        let warm = Warm::from_options(&options, 4).unwrap().unwrap();
        assert_eq!(warm.pinned, [true, true, false, false]);
        let start = warm.start(&graph, &[1.0; 4], 10.0);
        let o = warm.origins(&graph, &start);
        assert_eq!(&o[..3], &[[0.0, 0.0], [10.0, 0.0], [10.0, 0.0]]);
        assert_eq!(o[3], start[3], "no placed neighbour: its seed");
        let anchored = Warm::from_options(
            &LayoutOptions {
                anchor: Some(0),
                ..options.clone()
            },
            4,
        )
        .unwrap()
        .unwrap();
        assert_eq!(&anchored.origins(&graph, &start)[2..], &[[0.0, 0.0]; 2]);
        // Nothing placed: nothing to keep still
        assert!(matches!(
            Warm::from_options(
                &LayoutOptions {
                    previous: Some(vec![nan; 8]),
                    ..options
                },
                4
            ),
            Err(LayoutError::OptionOutOfRange {
                option: "place",
                ..
            })
        ));
    }

    #[test]
    fn hold_puts_pins_back_and_caps_the_mean_move() {
        let nan = f32::NAN;
        let warm = Warm::from_options(
            &LayoutOptions {
                pinned: Some(vec![true, false, false, false]),
                ..options(vec![0.0, 0.0, 10.0, 0.0, 20.0, 0.0, nan, nan])
            },
            4,
        )
        .unwrap()
        .unwrap();
        assert!((warm.cap - 0.5).abs() < 1e-12, "the change cap by default");
        // Node 1 moved 10, node 2 moved 20: mean 15 against a cap of 0.5 * 10
        let mut p = vec![[3.0, 3.0], [10.0, 10.0], [20.0, -20.0], [99.0, 99.0]];
        warm.hold(&mut p, 10.0);
        assert_eq!(p[0], [0.0, 0.0], "pinned exactly");
        assert_eq!(p[3], [99.0, 99.0], "new nodes untouched");
        let moved = |v: usize, was: Point| math::hypot(p[v][0] - was[0], p[v][1] - was[1]);
        let mean = f64::midpoint(moved(1, [10.0, 0.0]), moved(2, [20.0, 0.0]));
        assert!((mean - 5.0).abs() < 1e-9, "{mean}");
        // Each move keeps its direction
        assert!((p[1][0] - 10.0).abs() < 1e-12 && p[1][1] > 0.0);
        assert!((p[2][0] - 20.0).abs() < 1e-12 && p[2][1] < 0.0);
    }

    #[test]
    fn without_pins_a_run_that_only_grew_slid_and_turned_counts_as_unmoved() {
        let warm = Warm::from_options(&options(vec![0.0, 0.0, 10.0, 0.0, 0.0, 10.0]), 3)
            .unwrap()
            .unwrap();
        // Three times the size, turned a quarter and moved by (5, 5)
        let mut p = vec![[5.0, 5.0], [5.0, 35.0], [-25.0, 5.0]];
        warm.hold(&mut p, 10.0);
        for (q, r) in p.iter().zip(&warm.previous) {
            assert!(
                math::hypot(q[0] - r[0], q[1] - r[1]) < 1e-9,
                "{q:?} against {r:?}"
            );
        }
    }

    #[test]
    fn hide_takes_the_hide_cap() {
        let warm = Warm::from_options(
            &LayoutOptions {
                move_kind: MoveKind::Hide,
                ..options(vec![0.0; 4])
            },
            2,
        )
        .unwrap()
        .unwrap();
        assert!((warm.cap - 1.5).abs() < 1e-12);
    }
}
