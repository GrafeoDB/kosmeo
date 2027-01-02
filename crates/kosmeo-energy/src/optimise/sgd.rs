//! Stochastic gradient descent on stress (Zheng, Pawar and Goodman 2018) on integer positions: node pairs moved towards
//! their hop distance, in batches that move no node twice, so a batch's pairs may run in any order, or all at once.
//! Where the edges have lengths a distance is the length of the shortest path, in [`Pairs::unit`]s, and "hops" here
//! are those.

use kosmeo_core::engine::DescentJob;
use kosmeo_core::geometry::Point;
use kosmeo_core::measure3::Point3;
use kosmeo_core::{Graph, math, pairs::Pairs, rng::Rng};
use kosmeo_fixed::{POS_MAX, part, quantise};

use crate::start::parts::{around, around_in_space};

/// The rounds over every pair (Zheng et al. use 15 to 30; stress barely falls further with 60).
pub const ROUNDS: u32 = 30;
/// The share of what it is off that the pair of greatest weight still moves in the last round.
const LAST: f64 = 0.1;
/// The last rounds, whose pivots are drawn anew each round. The fixed ones lie far out and are few for the graph: nodes as
/// far as each other from all of them fall on one spot. Measured on 100,000 nodes (2026-12-14), five such rounds take a
/// tree's overlaps from 114,000 to 33,000 and the stress over every pair of a random graph from 0.24 to 0.19, as 10 and
/// 30 do, with the fewest crossings added; on nine graphs of 1,000 to 8,000 nodes the nodes on edges fall by 39 %.
const DRAWN: u32 = 5;
/// The places in a round, between the pivots, where the edges run.
const PLACES: usize = 5;
/// The farthest pair and the start's extent, in units: a quarter of [`POS_MAX`], so the moves have room.
const REACH: f64 = (POS_MAX / 4) as f64;
/// The most shares a job holds: every round has one per pivot and hop, and a path of 20,000 nodes as many hops.
const JOB_SHARES: usize = 1 << 22;

/// From this distance on, where the edges have lengths, shares are kept for this many distances per doubling
/// ([`bin`]), not for each: a table counts in tens of thousands there.
const FINE: u32 = 32;

/// Where the share of distance `hop` is kept: each distance has its own, or with lengths the long ones share one with
/// those a thirty-second longer.
#[inline]
fn bin(hop: u32, lengths: bool) -> usize {
    if !lengths || hop < 2 * FINE {
        return hop as usize;
    }
    let by = hop.ilog2() - FINE.ilog2();
    (by * FINE + (hop >> by)) as usize
}

/// The least distance a [`bin`] holds.
#[inline(never)]
fn least(bin: usize, lengths: bool) -> usize {
    let fine = FINE as usize;
    if !lengths || bin < 2 * fine {
        return bin;
    }
    let by = bin / fine - 1;
    (bin - by * fine) << by
}

/// One run. Distances are in hops outside and in `1 / unit` of a hop inside.
#[derive(Debug, Clone)]
pub struct Sgd<const D: usize> {
    q: Vec<[i32; D]>,
    unit: u32,
    /// A hop in mean edges, and whether the edges have lengths.
    hop: f64,
    lengths: bool,
    work: Work,
    rng: Rng,
    rounds: u32,
    round: u32,
    /// The next batch of the round.
    at: usize,
    /// The share of what it is off that a pair moves this round, in Q16: see [`Work::each`].
    shares: Vec<u32>,
    /// The step sizes of the first round and the last.
    steps: [f64; 2],
    /// Pair steps: of the whole schedule, those this run may take, and those taken.
    full: u64,
    planned: u64,
    spent: u64,
    /// With pivots the graph, to draw the pivots of the last rounds from, and the pairs of such a round.
    graph: Option<Graph>,
    drawn: Option<Pairs>,
    /// The batches of the job handed out that are back, and all it has; `None` without one, or when the run went on here.
    landed: Option<[usize; 2]>,
    /// A held run's map back to the caller's coordinates, and its fixed nodes; `None` for [`Sgd::new`].
    frame: Option<Frame<D>>,
    /// The components [`Sgd::drawn`] brings together, the largest first.
    parts: Vec<Vec<usize>>,
}

/// A held run's map back to the caller's coordinates (caller = centre + position * length), and its fixed nodes.
#[derive(Debug, Clone)]
struct Frame<const D: usize> {
    centre: [f64; D],
    length: f64,
    /// The start, which a fixed node keeps to the bit.
    start: Vec<[f64; D]>,
    fixed: Vec<bool>,
}

/// How a round's pairs fall into batches.
#[derive(Debug, Clone)]
enum Work {
    /// Every pair: the circle method over the nodes in an order shuffled each round.
    Every {
        order: Vec<u32>,
        /// One past the greatest distance's [`bin`].
        row: usize,
    },
    /// The edges, every node against a few pivots, and a hub's leaves among themselves: every pivot has them at one
    /// distance, so without meeting each other they would stay on one spot.
    Pivots {
        /// One past the greatest distance's [`bin`], the length of a pivot's row.
        row: usize,
        /// Per pivot and distance (by its [`bin`]), the nodes the pivot stands for there (Ortmann, Klimenta and Brandes 2016): those
        /// nearer to it than to the others, within half the distance, at least 1.
        stands_for: Vec<u32>,
        /// The edges by colour (no two of a colour share a node), and where each colour starts.
        edges: Vec<[u32; 2]>,
        colours: Vec<usize>,
        /// The leaves by hub, each hub's shuffled each round and then met two by two, and where each hub's start.
        leaves: Vec<u32>,
        hubs: Vec<usize>,
        /// Each edge's own length beside it, and per node that of a leaf's edge, in Q16 hops.
        own: Vec<u32>,
        stem: Vec<u32>,
        /// The round's batches, shuffled each round: a pivot by its number, a colour by its number past the pivots,
        /// the leaves by the number past the colours.
        order: Vec<u32>,
        pivots: usize,
    },
}

fn shuffle(list: &mut [u32], rng: &mut Rng) {
    for i in (1..list.len()).rev() {
        list.swap(i, rng.below(i + 1));
    }
}

fn index(v: usize) -> u32 {
    u32::try_from(v).expect("node and edge counts fit a u32")
}

/// The edges in order of their keys, equal ones as they were, and where each key's start (and the end). Two sorts'
/// code would be five times the size of this in the WASM module.
fn by_key(edges: &[[u32; 2]], keys: &[usize]) -> (Vec<[u32; 2]>, Vec<usize>) {
    let mut starts = vec![0; keys.iter().max().map_or(0, |most| most + 1) + 1];
    for &key in keys {
        starts[key + 1] += 1;
    }
    for key in 1..starts.len() {
        starts[key] += starts[key - 1];
    }
    let mut next = starts.clone();
    let mut all = vec![[0; 2]; edges.len()];
    for (&edge, &key) in edges.iter().zip(keys) {
        all[next[key]] = edge;
        next[key] += 1;
    }
    (all, starts)
}

/// The edges coloured greedily, the busiest nodes' first, sorted by colour, with each colour's start (and the end).
fn coloured(graph: &Graph) -> (Vec<[u32; 2]>, Vec<usize>) {
    let edges = graph.edges();
    let busy: Vec<usize> = edges
        .iter()
        .map(|&[a, b]| graph.node_count() - graph.degree(a as usize).max(graph.degree(b as usize)))
        .collect();
    let (edges, _) = by_key(&edges, &busy);
    // Per node its colours, sorted, and the first it lacks
    let mut used = vec![(Vec::new(), 0); graph.node_count()];
    let colours: Vec<usize> = edges
        .iter()
        .map(|&e| {
            let ends = e.map(|v| v as usize);
            let mut colour = used[ends[0]].1.max(used[ends[1]].1);
            while ends
                .iter()
                .any(|&v| used[v].0.binary_search(&colour).is_ok())
            {
                colour += 1;
            }
            for v in ends {
                let (colours, lacks) = &mut used[v];
                let at = colours.partition_point(|&c| c < colour);
                colours.insert(at, colour);
                while colours.get(*lacks) == Some(lacks) {
                    *lacks += 1;
                }
            }
            colour
        })
        .collect();
    by_key(&edges, &colours)
}

/// The leaves by the hub they hang off, and where each hub's start (and the end).
fn leaves_of(graph: &Graph) -> (Vec<u32>, Vec<usize>) {
    let (mut leaves, mut hubs) = (Vec::new(), vec![0]);
    for hub in 0..graph.node_count() {
        let own = graph.neighbours(hub).iter().copied();
        leaves.extend(own.filter(|&v| graph.degree(v as usize) == 1));
        if leaves.len() > hubs[hubs.len() - 1] {
            hubs.push(leaves.len());
        }
    }
    (leaves, hubs)
}

/// [`Work::Pivots`]' `row` and `stands_for` for pivots at these `distances`, the longest edge `own` hops long.
fn regions(n: usize, distances: &[u16], own: u32, lengths: bool) -> (usize, Vec<u32>) {
    let pivots = distances.len() / n.max(1);
    let joined = distances.iter().copied().filter(|&h| h != u16::MAX).max();
    let row = bin(own.max(joined.unwrap_or(0).into()), lengths) + 1;
    let mut stands_for = vec![0; pivots * row];
    for v in 0..n {
        let nearest = (0..pivots)
            .min_by_key(|j| distances[j * n + v])
            .map(|j| (j, distances[j * n + v]));
        if let Some((j, hop)) = nearest.filter(|&(_, hop)| hop != u16::MAX) {
            stands_for[j * row + bin(hop.into(), lengths)] += 1;
        }
    }
    for counts in stands_for.chunks_mut(row) {
        // Up to each distance, then read at half: from the far end, so the near half is still whole
        for h in 1..row {
            counts[h] += counts[h - 1];
        }
        for h in (0..row).rev() {
            let half = u32::try_from(least(h, lengths) / 2).expect("a distance");
            counts[h] = counts[bin(half, lengths)].max(1);
        }
    }
    (row, stands_for)
}

impl Work {
    /// The batches, the weights of the farthest and the heaviest pair, and the pairs of a round.
    fn new(graph: &Graph, pairs: &Pairs) -> (Self, [f64; 2], u64) {
        let lengths = graph.has_lengths();
        let weight = |hop: f64| 1.0 / math::powi(hop, 2);
        let joined = |row: &[u16]| row.iter().copied().filter(|&h| h != u16::MAX).max();
        match pairs {
            Pairs::All { n, hops, .. } => {
                let far = joined(hops).unwrap_or(0);
                let near = hops.iter().copied().filter(|&h| h != 0).min().unwrap_or(1);
                let work = Self::Every {
                    order: (0..*n).map(index).collect(),
                    row: bin(far.into(), lengths) + 1,
                };
                // The table holds each pair twice, and each node with itself
                let count = hops.iter().filter(|&&h| h != u16::MAX).count() - n;
                let weights = [far, near].map(|hop| weight(f64::from(hop.max(1))));
                (work, weights, count as u64 / 2)
            }
            Pairs::Pivots {
                n,
                pivots,
                distances,
                ..
            } => {
                let (edges, colours) = coloured(graph);
                // A hop in Q16
                let part = f64::from(pairs.unit()) / 65_536.0;
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "the pairs' unit keeps every length below 2^16 hops"
                )]
                let hops = |a: usize, b: u32| (graph.relative_length(a, b as usize) / part) as u32;
                let own: Vec<u32> = edges.iter().map(|&[a, b]| hops(a as usize, b)).collect();
                let mut stem = vec![0; *n];
                let [mut near, mut far] = [u32::MAX, 0];
                for (&[a, b], &own) in edges.iter().zip(&own) {
                    (stem[a as usize], stem[b as usize]) = (own, own);
                    (near, far) = (near.min(own), far.max(own));
                }
                let mut weights = [far, near].map(|own| weight(f64::from(own) / 65_536.0));
                let (row, stands_for) = regions(*n, distances, far >> 16, lengths);
                let (leaves, hubs) = leaves_of(graph);
                let met: usize = hubs.windows(2).map(|w| (w[1] - w[0]) / 2).sum();
                let mut count = (edges.len() + met) as u64;
                for (j, hops) in distances.chunks(*n).enumerate() {
                    for &hop in hops.iter().filter(|&&h| h >= 2 && h != u16::MAX) {
                        let weight = f64::from(stands_for[j * row + bin(hop.into(), lengths)])
                            / math::powi(f64::from(hop), 2);
                        weights = [weights[0].min(weight), weights[1].max(weight)];
                        count += 1;
                    }
                }
                let work = Self::Pivots {
                    row,
                    stands_for,
                    edges,
                    order: Vec::with_capacity(pivots.len() + colours.len()),
                    colours,
                    leaves,
                    hubs,
                    own,
                    stem,
                    pivots: pivots.len(),
                };
                (work, weights, count)
            }
        }
    }

    /// Draws as many pivots as it has anew, and gives their pairs.
    fn draw(&mut self, graph: &Graph, rng: &mut Rng) -> Pairs {
        let Self::Pivots {
            row,
            stands_for,
            own,
            pivots,
            ..
        } = self
        else {
            unreachable!("a large graph keeps no table of every pair");
        };
        let pairs = Pairs::drawn(graph, *pivots, rng);
        if let Pairs::Pivots { n, distances, .. } = &pairs {
            let longest = own.iter().fold(0, |far, &own| own.max(far));
            (*row, *stands_for) = regions(*n, distances, longest >> 16, graph.has_lengths());
        }
        pairs
    }

    /// Draws a round's order, and gives each distance's share for the step size `eta`.
    fn begin(&mut self, lengths: bool, rng: &mut Rng, eta: f64, shares: &mut Vec<u32>) {
        // Of 2^16 for a node that moves alone, of half that for each end of a pair
        let share = |weight: f64, of: f64| {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "from 0 to 2^16"
            )]
            let share = ((weight * eta).min(1.0) * of) as u32;
            share
        };
        shares.clear();
        let row = match self {
            Self::Every { order, row } => {
                shuffle(order, rng);
                *row
            }
            Self::Pivots {
                row,
                stands_for,
                colours,
                leaves,
                hubs,
                order,
                pivots,
                stem,
                ..
            } => {
                for hub in hubs.windows(2) {
                    shuffle(&mut leaves[hub[0]..hub[1]], rng);
                }
                let mut turns: Vec<u32> = (0..*pivots).map(index).collect();
                // The colours and the leaves
                let mut edges: Vec<u32> = (*pivots..*pivots + colours.len()).map(index).collect();
                shuffle(&mut turns, rng);
                shuffle(&mut edges, rng);
                order.clear();
                for place in 0..PLACES {
                    for list in [&turns, &edges] {
                        let cut = |place: usize| place * list.len() / PLACES;
                        order.extend(&list[cut(place)..cut(place + 1)]);
                    }
                }
                shares.extend(stands_for.iter().enumerate().map(|(at, &nodes)| {
                    let hop = least(at % *row, lengths).max(1) as f64;
                    share(f64::from(nodes) / (hop * hop), 65_536.0)
                }));
                // One per hub: a leaf stands for the others of its hub, two edges away
                shares.extend(hubs.windows(2).map(|hub| {
                    let own = &leaves[hub[0]..hub[1]];
                    let count = own.len() as f64;
                    let sum: u64 = own.iter().map(|&v| u64::from(stem[v as usize])).sum();
                    let apart = 2.0 * (sum as f64 / count / 65_536.0);
                    share(count / (apart * apart), 32_768.0)
                }));
                *row
            }
        };
        // Last those of the pairs moved at both ends, by their distance's bin
        shares.extend((0..row).map(|h| {
            let hop = least(h, lengths).max(1) as f64;
            share(1.0 / math::powi(hop, 2), 32_768.0)
        }));
    }

    /// The batches of a round.
    fn batches(&self) -> usize {
        match self {
            // One less than the nodes made even: the odd one out rests
            Self::Every { order, .. } => (order.len() + order.len() % 2).saturating_sub(1),
            Self::Pivots { order, .. } => order.len(),
        }
    }

    /// Calls `pair(a, b, distance, share, both)` for each pair of batch `at`, its distance in Q16 hops: `a` moves
    /// `share` of what they are off, and `b` as much the other way if `both`, else it stays.
    #[inline]
    fn each(
        &self,
        lengths: bool,
        pairs: &Pairs,
        shares: &[u32],
        at: usize,
        mut pair: impl FnMut(usize, usize, u32, u32, bool),
    ) {
        match (self, pairs) {
            (Self::Every { order, .. }, Pairs::All { n, hops, .. }) => {
                // The last of an even number of seats stays and the others turn around it: each two meet once
                let turning = n + n % 2 - 1;
                for k in 0..=turning / 2 {
                    let a = if k == 0 { turning } else { (at + k) % turning };
                    let b = (at + turning - k) % turning;
                    if a < *n && b < *n {
                        let (a, b) = (order[a] as usize, order[b] as usize);
                        let hop = hops[a * n + b];
                        if hop != u16::MAX {
                            let hop = u32::from(hop);
                            pair(a, b, hop << 16, shares[bin(hop, lengths)], true);
                        }
                    }
                }
            }
            (
                Self::Pivots {
                    row,
                    stands_for,
                    edges,
                    colours,
                    leaves,
                    hubs,
                    order,
                    own,
                    stem,
                    pivots: count,
                },
                Pairs::Pivots {
                    n,
                    pivots,
                    distances,
                    ..
                },
            ) => {
                let batch = order[at] as usize;
                if let Some(colour) = batch.checked_sub(*count) {
                    let (hub, edge) = shares[stands_for.len()..].split_at(hubs.len() - 1);
                    if colour + 1 == colours.len() {
                        for (hub, &share) in hubs.windows(2).zip(hub) {
                            for two in leaves[hub[0]..hub[1]].as_chunks::<2>().0 {
                                let [a, b] = two.map(|v| v as usize);
                                pair(a, b, stem[a] + stem[b], share, true);
                            }
                        }
                        return;
                    }
                    let batch = colours[colour]..colours[colour + 1];
                    for (&[a, b], &far) in edges[batch.clone()].iter().zip(&own[batch]) {
                        let share = edge[bin((far >> 16).max(1), lengths)];
                        pair(a as usize, b as usize, far, share, true);
                    }
                    return;
                }
                let pivot = pivots[batch] as usize;
                let shares = &shares[batch * row..(batch + 1) * row];
                for (v, &hop) in distances[batch * n..(batch + 1) * n].iter().enumerate() {
                    // The neighbours are met as edges
                    if hop >= 2 && hop != u16::MAX {
                        let hop = u32::from(hop);
                        pair(v, pivot, hop << 16, shares[bin(hop, lengths)], false);
                    }
                }
            }
            _ => unreachable!("a run keeps the pairs it was made for"),
        }
    }
}

/// `start` centred on the origin, with a mean edge of one hop of `hop` mean edges.
fn in_hops<const D: usize>(graph: &Graph, start: &[[f64; D]], hop: f64) -> Vec<[f64; D]> {
    let n = start.len().max(1) as f64;
    let centre: [f64; D] = std::array::from_fn(|k| start.iter().map(|p| p[k]).sum::<f64>() / n);
    let edges = graph.edges();
    let length = |[a, b]: [u32; 2]| {
        let (a, b) = (&start[a as usize], &start[b as usize]);
        (0..D)
            .map(|k| (a[k] - b[k]) * (a[k] - b[k]))
            .sum::<f64>()
            .sqrt()
    };
    let mean = edges.iter().map(|&e| length(e)).sum::<f64>() / edges.len().max(1) as f64;
    let by = if mean > 0.0 { 1.0 / (mean * hop) } else { 1.0 };
    start
        .iter()
        .map(|p| std::array::from_fn(|k| (p[k] - centre[k]) * by))
        .collect()
}

impl<const D: usize> Sgd<D> {
    /// A run over `pairs` from `start`, whose place and size don't matter. `budget` is in pair steps: it buys whole
    /// rounds, down to one, and the run never passes it.
    pub fn new(
        graph: &Graph,
        pairs: &Pairs,
        start: &[[f64; D]],
        seed: u64,
        budget: Option<u64>,
    ) -> Self {
        let start = in_hops(graph, start, f64::from(pairs.unit()));
        Self::from_hops(graph, pairs, &start, None, seed, budget)
    }

    /// The run with its components, for [`Sgd::drawn`].
    pub fn with_parts(self, parts: Vec<Vec<usize>>) -> Self {
        Self { parts, ..self }
    }

    /// A run from `start` in the caller's coordinates, which it keeps: `length` (the caller's edge length) is one mean
    /// edge, and the result is centred where the start is. Nodes marked in `fixed` (one per node) take no step and come
    /// back as they went in; the free end of a pair whose other end is fixed takes the whole step. Stays on the CPU.
    pub fn held(
        graph: &Graph,
        pairs: &Pairs,
        start: &[[f64; D]],
        fixed: Vec<bool>,
        length: f64,
        seed: u64,
        budget: Option<u64>,
    ) -> Self {
        let n = start.len().max(1) as f64;
        let centre: [f64; D] = std::array::from_fn(|k| start.iter().map(|p| p[k]).sum::<f64>() / n);
        let by = length * f64::from(pairs.unit());
        let inside: Vec<[f64; D]> = start
            .iter()
            .map(|p| std::array::from_fn(|k| (p[k] - centre[k]) / by))
            .collect();
        let frame = Frame {
            centre,
            length,
            start: start.to_vec(),
            fixed,
        };
        Self::from_hops(graph, pairs, &inside, Some(frame), seed, budget)
    }

    /// A run from `start` in hops, centred on the origin.
    fn from_hops(
        graph: &Graph,
        pairs: &Pairs,
        start: &[[f64; D]],
        frame: Option<Frame<D>>,
        seed: u64,
        budget: Option<u64>,
    ) -> Self {
        let (work, [least, most], mut per_round) = Work::new(graph, pairs);
        if let Work::Pivots { edges, pivots, .. } = &work {
            // The drawn pivots may reach more nodes than the fixed ones: no round takes more than this
            per_round = (edges.len() + (pivots + 1) * graph.node_count()) as u64;
        }
        let hop = f64::from(pairs.unit());
        let far = 1.0 / least.sqrt();
        let extent = start
            .iter()
            .flatten()
            .fold(far, |most, x| most.max(x.abs()));
        let mut unit = 1_u32 << 16;
        while unit > 1 && extent * f64::from(unit) > REACH {
            unit /= 2;
        }
        let budget = budget.unwrap_or(u64::MAX);
        let rounds = (budget / per_round.max(1)).clamp(1, u64::from(ROUNDS));
        #[allow(clippy::cast_possible_truncation, reason = "at most ROUNDS")]
        let rounds = if per_round == 0 { 0 } else { rounds as u32 };
        let mut run = Self {
            // `quantise` counts 256 to one
            q: start
                .iter()
                .map(|p| p.map(|x| quantise(x * f64::from(unit) / 256.0)))
                .collect(),
            unit,
            hop,
            lengths: graph.has_lengths(),
            work,
            rng: Rng::new(seed),
            rounds,
            round: 0,
            at: 0,
            shares: Vec::new(),
            steps: [1.0 / least, LAST / most],
            full: per_round * u64::from(ROUNDS),
            planned: budget.min(per_round * u64::from(rounds)),
            spent: 0,
            graph: matches!(pairs, Pairs::Pivots { .. }).then(|| graph.clone()),
            drawn: None,
            landed: None,
            frame,
            parts: Vec::new(),
        };
        run.begin();
        run
    }

    /// Whether the round at hand is one of the last [`DRAWN`], whose pivots are drawn.
    fn draws(&self) -> bool {
        self.round + DRAWN >= self.rounds
    }

    /// Sets up the round, unless every one has run.
    fn begin(&mut self) {
        self.at = 0;
        if self.round < self.rounds {
            if let Some(graph) = self.graph.as_ref().filter(|_| self.draws()) {
                self.drawn = Some(self.work.draw(graph, &mut self.rng));
            }
            let [first, last] = self.steps;
            let share = f64::from(self.round) / f64::from((self.rounds - 1).max(1));
            let eta = first * math::exp(math::ln(last / first) * share);
            self.work
                .begin(self.lengths, &mut self.rng, eta, &mut self.shares);
        }
    }

    /// Runs the next batch; true once none is left, or the budget won't hold the next.
    pub fn batch(&mut self, pairs: &Pairs) -> bool {
        self.landed = None;
        if self.over(pairs) {
            return true;
        }
        let mut count = 0;
        let (q, unit, round) = (&mut self.q, self.unit, self.round);
        let fixed = self.frame.as_ref().map(|frame| &frame.fixed[..]);
        let pairs = self.drawn.as_ref().unwrap_or(pairs);
        self.work.each(
            self.lengths,
            pairs,
            &self.shares,
            self.at,
            |a, b, far, share, both| {
                let seed = index(a)
                    .wrapping_mul(31)
                    .wrapping_add(index(b))
                    .wrapping_add(round);
                #[allow(clippy::cast_possible_truncation, reason = "below REACH")]
                let target = ((u64::from(far) * u64::from(unit)) >> 16) as u32;
                // A fixed end takes no step; the free end of a pair moved at both ends then takes both halves (its
                // share is at most half of 1 in Q16)
                let [moves_a, moves_b] =
                    fixed.map_or([true, both], |fixed| [!fixed[a], both && !fixed[b]]);
                if fixed.is_none() || (moves_a && moves_b) {
                    let change = part(q[a], q[b], target, share, seed);
                    for k in 0..D {
                        // Moves end between where the pair is and its target, so this never binds in practice
                        q[a][k] = (q[a][k] + change[k]).clamp(-POS_MAX, POS_MAX);
                        if both {
                            q[b][k] = (q[b][k] - change[k]).clamp(-POS_MAX, POS_MAX);
                        }
                    }
                } else if moves_a || moves_b {
                    let (v, u) = if moves_a { (a, b) } else { (b, a) };
                    let whole = if both { 2 * share } else { share };
                    let change = part(q[v], q[u], target, whole, seed);
                    for k in 0..D {
                        q[v][k] = (q[v][k] + change[k]).clamp(-POS_MAX, POS_MAX);
                    }
                }
                count += 1;
            },
        );
        self.next(count);
        self.done()
    }

    /// Whether the run has no batch left, or its budget won't hold the next.
    fn over(&mut self, pairs: &Pairs) -> bool {
        // Less than one round to spend: only as many batches as fit
        if self.round < self.rounds && self.planned < self.full / u64::from(ROUNDS) {
            let mut count = 0;
            self.work.each(
                self.lengths,
                self.drawn.as_ref().unwrap_or(pairs),
                &self.shares,
                self.at,
                |_, _, _, _, _| count += 1,
            );
            if self.spent + count > self.planned {
                self.round = self.rounds;
            }
        }
        self.done()
    }

    /// Past the batch at hand, which took `count` pair steps.
    fn next(&mut self, count: u64) {
        self.spent += count;
        self.at += 1;
        if self.at >= self.work.batches() {
            self.round += 1;
            self.begin();
        }
    }

    /// Hands out the next batches, at most `most`, to run elsewhere: they come back by [`Sgd::land`], and a
    /// [`Sgd::batch`] before that goes on here. `None` for a run over every pair, whose batches are small, or with lengths,
    /// for a held run, when none is left, or when the job is too large. A round with pivots of its own is a job of its own.
    pub fn job(&mut self, pairs: &Pairs, most: usize) -> Option<DescentJob> {
        // A job carries no fixed nodes: a held run stays here
        if self.frame.is_some() {
            return None;
        }
        let drawn = self.drawn.take();
        let job = self.job_over(drawn.as_ref().unwrap_or(pairs), most);
        self.drawn = drawn;
        job
    }

    /// [`Sgd::job`] over the pairs of the round at hand.
    fn job_over(&mut self, pairs: &Pairs, most: usize) -> Option<DescentJob> {
        let Pairs::Pivots {
            n,
            pivots,
            distances,
            ..
        } = pairs
        else {
            return None;
        };
        let rounds = (self.rounds - self.round) as usize;
        if most == 0 || self.lengths || rounds * self.shares.len() > JOB_SHARES {
            return None;
        }
        let mut job = DescentJob {
            axes: index(D),
            unit: self.unit,
            batches: Vec::new(),
            pivots: pivots.clone(),
            distances: distances
                .chunks(2)
                .map(|two| u32::from(two[0]) | two.get(1).map_or(0, |&h| u32::from(h) << 16))
                .collect(),
            pairs: Vec::new(),
            shares: Vec::new(),
            start: self.q.as_flattened().to_vec(),
        };
        let reached: Vec<u32> = distances
            .chunks(*n)
            .map(|hops| index(hops.iter().filter(|&&h| h >= 2 && h != u16::MAX).count()))
            .collect();
        // The run itself draws the orders, on a copy that stops short of drawing pivots
        let large = self.graph.take();
        let mut ahead = Self {
            q: Vec::new(),
            ..self.clone()
        };
        self.graph = large;
        // The round whose shares and leaves the job has
        let (mut round, mut base, mut met) = (None, 0, 0);
        while job.batches.len() < most && !ahead.over(pairs) {
            if self.graph.is_some() && ahead.round != self.round && ahead.draws() {
                break;
            }
            let Work::Pivots {
                stands_for,
                edges,
                colours,
                leaves,
                hubs,
                order,
                pivots,
                ..
            } = &ahead.work
            else {
                return None;
            };
            if job.pairs.is_empty() {
                job.pairs.extend(edges.iter().map(|&[a, b]| [a, b, 0]));
            }
            if round != Some(ahead.round) {
                round = Some(ahead.round);
                base = index(job.shares.len());
                // A pivot's by distance, the edges' one (they are one hop), then the hubs'
                let (by_pivot, rest) = ahead.shares.split_at(stands_for.len());
                let (by_hub, one) = rest.split_at(hubs.len() - 1);
                job.shares.extend(by_pivot);
                job.shares.push(one[1]);
                job.shares.extend(by_hub);
                met = job.pairs.len();
                for (place, hub) in (1..).zip(hubs.windows(2)) {
                    let twos = leaves[hub[0]..hub[1]].as_chunks::<2>().0;
                    job.pairs.extend(twos.iter().map(|&[a, b]| [a, b, place]));
                }
            }
            let batch = order[ahead.at] as usize;
            let of_pairs = base + index(stands_for.len());
            let [kind, first, count, shares] = match batch.checked_sub(*pivots) {
                None => [0, index(batch), reached[batch], {
                    base + index(batch * (stands_for.len() / pivots))
                }],
                Some(colour) if colour + 1 == colours.len() => {
                    [1, index(met), index(job.pairs.len() - met), of_pairs]
                }
                Some(colour) => {
                    let [from, to] = [colours[colour], colours[colour + 1]].map(index);
                    [1, from, to - from, of_pairs]
                }
            };
            job.batches.push([kind, first, count, shares, ahead.round]);
            ahead.next(u64::from(count));
        }
        if job.batches.is_empty() {
            return None;
        }
        self.landed = Some([0, job.batches.len()]);
        Some(job)
    }

    /// Takes the job handed out last as far as it ran: the positions, and the pair steps of each of its batches so far.
    /// Gives how many batches that is further; `None` when no job is out, when the run went on here since, or when the
    /// numbers don't match.
    pub fn land(&mut self, positions: &[i32], costs: &[u64]) -> Option<usize> {
        let [landed, all] = self.landed.filter(|&[landed, all]| {
            (landed..=all).contains(&costs.len()) && positions.len() == D * self.q.len()
        })?;
        self.q = positions.as_chunks().0.to_vec();
        for &count in &costs[landed..] {
            self.next(count);
        }
        self.landed = Some([costs.len(), all]);
        Some(costs.len() - landed)
    }

    /// The batches of a round, and of the run when its budget holds a round.
    pub fn batches(&self) -> [usize; 2] {
        let round = self.work.batches();
        [round, round * self.rounds as usize]
    }

    /// Whether every batch has run.
    pub fn done(&self) -> bool {
        self.round >= self.rounds
    }

    /// The pair steps taken.
    pub fn spent(&self) -> u64 {
        self.spent
    }

    /// The pair steps the run takes, or fewer.
    pub fn planned(&self) -> u64 {
        self.planned
    }

    /// The pair steps of the whole schedule, without a budget.
    pub fn full(&self) -> u64 {
        self.full
    }

    /// The positions, in hops or mean edges; a held run's in the caller's coordinates, its fixed nodes as they came.
    pub fn positions(&self) -> Vec<[f64; D]> {
        let unit = f64::from(self.unit);
        let inside = self
            .q
            .iter()
            .map(|p| p.map(|x| f64::from(x) / unit * self.hop));
        match &self.frame {
            None => inside.collect(),
            Some(frame) => inside
                .enumerate()
                .map(|(v, p)| {
                    if frame.fixed[v] {
                        frame.start[v]
                    } else {
                        std::array::from_fn(|k| frame.centre[k] + p[k] * frame.length)
                    }
                })
                .collect(),
        }
    }
}

impl Sgd<2> {
    /// The positions with the components beside each other: no pair holds two of them together, and with pivots, which
    /// take no step for the nodes they pull, a component drifts.
    pub fn drawn(&self) -> Vec<Point> {
        let mut p = self.positions();
        around(&mut p, &self.parts, 1.0);
        p
    }
}

impl Sgd<3> {
    /// As the plane's, in space.
    pub fn drawn(&self) -> Vec<Point3> {
        let mut p = self.positions();
        around_in_space(&mut p, &self.parts, 1.0);
        p
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use kosmeo_core::GraphInput;
    use kosmeo_core::engine::DescentJob;
    use kosmeo_test_graphs::{clustered, fnv1a, gnm};

    use super::*;

    fn graph(nodes: u32, edges: Vec<[u32; 2]>) -> Graph {
        Graph::new(&GraphInput::new(nodes, edges))
    }

    fn star(leaves: u32) -> Graph {
        graph(leaves + 1, (1..=leaves).map(|v| [0, v]).collect())
    }

    fn path(nodes: u32) -> Graph {
        graph(nodes, (1..nodes).map(|v| [v - 1, v]).collect())
    }

    /// Points over the unit square (cube), as many hops wide as the root of their number.
    fn scattered<const D: usize>(n: usize) -> Vec<[f64; D]> {
        let mut rng = Rng::new(3);
        let side = (n as f64).sqrt();
        (0..n)
            .map(|_| std::array::from_fn(|_| rng.next_f64() * side))
            .collect()
    }

    fn run<const D: usize>(graph: &Graph, pairs: &Pairs, budget: Option<u64>) -> Sgd<D> {
        let start = scattered::<D>(graph.node_count());
        let mut sgd = Sgd::new(graph, pairs, &start, 42, budget);
        while !sgd.batch(pairs) {}
        sgd
    }

    fn apart<const D: usize>(a: &[f64; D], b: &[f64; D]) -> f64 {
        (0..D)
            .map(|k| (a[k] - b[k]) * (a[k] - b[k]))
            .sum::<f64>()
            .sqrt()
    }

    /// Stress over every pair joined by a path, per pair, at the scale that makes it least.
    fn stress<const D: usize>(graph: &Graph, p: &[[f64; D]]) -> f64 {
        let (n, hops) = (p.len(), graph.hops());
        let (mut squares, mut sum, mut count) = (0.0, 0.0, 0.0);
        for a in 0..n {
            for b in a + 1..n {
                if hops[a * n + b] != u16::MAX {
                    let x = apart(&p[a], &p[b]) / f64::from(hops[a * n + b]);
                    squares += x * x;
                    sum += x;
                    count += 1.0;
                }
            }
        }
        1.0 - sum * sum / squares / count
    }

    /// Every pair of a round, and that no batch moves a node twice (a pivot batch's pivot stays).
    fn round(graph: &Graph, pairs: &Pairs) -> Vec<[usize; 2]> {
        let start = scattered::<2>(graph.node_count());
        let sgd = Sgd::new(graph, pairs, &start, 42, None);
        let mut all = Vec::new();
        for at in 0..sgd.work.batches() {
            let mut moved = vec![0; graph.node_count()];
            let mut still = None;
            sgd.work.each(
                graph.has_lengths(),
                pairs,
                &sgd.shares,
                at,
                |a, b, _, _, both| {
                    moved[a] += 1;
                    if both {
                        moved[b] += 1;
                    } else {
                        still = Some(b);
                    }
                    all.push([a.min(b), a.max(b)]);
                },
            );
            assert!(moved.iter().all(|&m| m <= 1), "batch {at}");
            assert!(still.is_none_or(|b| moved[b] == 0), "batch {at}");
        }
        all.sort_unstable();
        all
    }

    #[test]
    fn a_round_meets_every_pair_once() {
        for n in [2, 3, 8, 9] {
            let graph = path(n);
            let want: Vec<[usize; 2]> = (0..n as usize)
                .flat_map(|a| (a + 1..n as usize).map(move |b| [a, b]))
                .collect();
            assert_eq!(round(&graph, &Pairs::all(&graph)), want, "{n} nodes");
        }
    }

    #[test]
    fn a_round_over_pivots_meets_every_edge_and_pivot_and_the_leaves_in_twos() {
        for (graph, twos) in [
            (graph(1_000, gnm(1_000, 4_000)), 0),
            (star(1_999), 999),
            (path(1_000), 0),
        ] {
            let pairs = Pairs::pivots(&graph, 50);
            let Pairs::Pivots { pivots, .. } = &pairs else {
                unreachable!()
            };
            let mut want: Vec<[usize; 2]> = graph
                .edges()
                .iter()
                .map(|&[a, b]| [a as usize, b as usize])
                .collect();
            let n = graph.node_count();
            let hops = graph.hops();
            for &p in pivots {
                let p = p as usize;
                want.extend(
                    (0..n)
                        .filter(|&v| hops[p * n + v] >= 2 && hops[p * n + v] != u16::MAX)
                        .map(|v| [v.min(p), v.max(p)]),
                );
            }
            want.sort_unstable();
            // A pair of two pivots is met from both sides, as it is listed here
            let mut want = want.into_iter().peekable();
            let met = round(&graph, &pairs).into_iter();
            let leaves: Vec<[usize; 2]> =
                met.filter(|two| want.next_if_eq(two).is_none()).collect();
            assert_eq!((want.next(), leaves.len()), (None, twos));
            for &leaf in leaves.iter().flatten() {
                assert_eq!(graph.degree(leaf), 1);
            }
        }
    }

    #[test]
    fn a_path_is_drawn_straight() {
        let graph = path(50);
        for (ends, left) in [
            {
                let p = run::<2>(&graph, &Pairs::all(&graph), None).positions();
                (apart(&p[0], &p[49]), stress(&graph, &p))
            },
            {
                let p = run::<3>(&graph, &Pairs::pivots(&graph, 10), None).positions();
                (apart(&p[0], &p[49]), stress(&graph, &p))
            },
        ] {
            assert!((ends - 49.0).abs() < 0.5, "{ends} hops end to end");
            assert!(left < 1e-3, "stress {left}");
        }
    }

    #[test]
    fn a_bin_holds_distances_within_a_thirty_second() {
        for hop in 0..=65_534_u32 {
            assert_eq!(least(bin(hop, false), false), hop as usize);
            let at = least(bin(hop, true), true);
            assert!(at <= hop as usize && hop as usize - at <= at / 32, "{hop}");
            assert!(bin(hop, true) <= bin(hop + 1, true), "{hop}");
        }
    }

    /// `graph` with a length per edge.
    fn long(nodes: u32, edges: Vec<[u32; 2]>, lengths: Vec<f32>) -> Graph {
        Graph::new(&GraphInput {
            edge_lengths: Some(lengths),
            ..GraphInput::new(nodes, edges)
        })
    }

    /// The edges' mean relative error, drawn against wanted, at the scale the run gives them.
    fn missed<const D: usize>(graph: &Graph, p: &[[f64; D]]) -> f64 {
        let edges = graph.edges();
        let off = |&[a, b]: &[u32; 2]| {
            let want = graph.relative_length(a as usize, b as usize);
            (apart(&p[a as usize], &p[b as usize]) / want - 1.0).abs()
        };
        edges.iter().map(off).sum::<f64>() / edges.len() as f64
    }

    #[test]
    fn edges_that_can_be_their_length_are() {
        // A path with lengths of 1, 4 and 20, and a star with leaves 1 to 5 long, which push each other outwards:
        // over every pair and over a few pivots
        let (mut edges, mut lengths) = (Vec::new(), Vec::new());
        for v in 1..50_u32 {
            edges.push([v - 1, v]);
            lengths.push([1.0, 4.0, 20.0][v as usize % 3]);
        }
        let path = long(50, edges, lengths);
        let star = (1..=60).map(|v| [0, v]).collect();
        let star = long(61, star, (1..=60).map(|v| (v % 5 + 1) as f32).collect());
        for (graph, name) in [(path, "path"), (star, "star")] {
            for pairs in [Pairs::all(&graph), Pairs::pivots(&graph, 10)] {
                let left = [
                    missed(&graph, &run::<2>(&graph, &pairs, None).positions()),
                    missed(&graph, &run::<3>(&graph, &pairs, None).positions()),
                ];
                let most = if name == "path" { 0.01 } else { 0.35 };
                assert!(left.iter().all(|&left| left < most), "{name}: {left:?}");
            }
        }
    }

    #[test]
    fn a_length_past_its_detour_pulls_its_edge_longer() {
        // A triangle of 1, 1 and 5 can't be drawn: the long edge is still the longest, and everything is finite
        let graph = long(3, vec![[0, 1], [1, 2], [0, 2]], vec![1.0, 1.0, 5.0]);
        for pairs in [Pairs::all(&graph), Pairs::pivots(&graph, 50)] {
            let p = run::<2>(&graph, &pairs, None).positions();
            assert!(p.iter().flatten().all(|x| x.is_finite()));
            assert!(apart(&p[0], &p[2]) > 1.8 * apart(&p[0], &p[1]), "{p:?}");
        }
    }

    #[test]
    fn the_leaves_of_a_hub_fan_out() {
        // A path of 50 hubs with 20 leaves each; the leaves start stacked on their hub, as a start from pivots has them
        let mut edges: Vec<[u32; 2]> = (1..50).map(|v| [v - 1, v]).collect();
        edges.extend((0..1_000).map(|leaf| [leaf / 20, 50 + leaf]));
        let graph = graph(1_050, edges);
        let start: Vec<[f64; 2]> = (0..1_050_u32)
            .map(|v| [f64::from(if v < 50 { v } else { (v - 50) / 20 }), 0.0])
            .collect();
        let pairs = Pairs::pivots(&graph, 50);
        let mut sgd = Sgd::new(&graph, &pairs, &start, 42, None);
        while !sgd.batch(&pairs) {}
        let p = sgd.positions();
        let mut between = Vec::new();
        for leaves in p[50..].chunks(20) {
            for (k, a) in leaves.iter().enumerate() {
                between.extend(leaves[..k].iter().map(|b| apart(a, b)));
            }
        }
        let mean = between.iter().sum::<f64>() / between.len() as f64;
        // Spread evenly on a circle of one hop they are 1.34 apart on average
        assert!(mean > 1.0, "{mean} hops between leaves");
        let every = run::<2>(&graph, &Pairs::all(&graph), None).positions();
        let [left, exact] = [p, every].map(|p| stress(&graph, &p));
        assert!(left < exact * 1.1, "stress {left}, {exact} over every pair");
    }

    #[test]
    fn components_keep_their_centres() {
        // Two paths side by side, no pair between them
        let edges = (1..40).filter(|&v| v != 20).map(|v| [v - 1, v]).collect();
        let graph = graph(40, edges);
        let start: Vec<[f64; 2]> = (0..40)
            .map(|v| [f64::from(v / 20) * 30.0, f64::from(v % 20)])
            .collect();
        let pairs = Pairs::all(&graph);
        let mut sgd = Sgd::new(&graph, &pairs, &start, 42, None);
        let centre = |p: &[[f64; 2]], k: usize| {
            [0, 1].map(|axis| p[20 * k..20 * k + 20].iter().map(|q| q[axis]).sum::<f64>() / 20.0)
        };
        let before = sgd.positions();
        while !sgd.batch(&pairs) {}
        let after = sgd.positions();
        for k in 0..2 {
            let moved = apart(&centre(&before, k), &centre(&after, k));
            assert!(moved < 0.01, "component {k} moved {moved} hops");
        }
    }

    #[test]
    fn the_stress_is_as_low_as_in_f64() {
        // The numbers of the f64 trial this came from (one seed, 30 rounds), all-pairs stress
        let dense = graph(1_000, gnm(1_000, 4_000));
        let small = graph(300, clustered(300, 1_200).edges);
        let over_pivots = stress(
            &dense,
            &run::<2>(&dense, &Pairs::of(&dense), None).positions(),
        );
        let exact = stress(
            &small,
            &run::<2>(&small, &Pairs::of(&small), None).positions(),
        );
        assert!(over_pivots < 0.2261 * 1.05, "gnm {over_pivots}");
        assert!(exact < 0.1443 * 1.05, "clustered {exact}");
    }

    /// A job run from its words alone, as the GPU runs it: the positions and each batch's units after `batches` of it.
    pub(crate) fn replay<const D: usize>(job: &DescentJob, batches: usize) -> (Vec<i32>, Vec<u64>) {
        let n = job.start.len() / D;
        let mut q: Vec<[i32; D]> = job.start.as_chunks::<D>().0.to_vec();
        for &[kind, first, count, shares, round] in &job.batches[..batches] {
            let mut pair = |a: usize, b: usize, hop: u32, share: u32, both: bool| {
                let seed = index(a).wrapping_mul(31).wrapping_add(index(b));
                let change = part(q[a], q[b], hop * job.unit, share, seed.wrapping_add(round));
                for k in 0..D {
                    q[a][k] = (q[a][k] + change[k]).clamp(-POS_MAX, POS_MAX);
                    if both {
                        q[b][k] = (q[b][k] - change[k]).clamp(-POS_MAX, POS_MAX);
                    }
                }
            };
            let (first, shares) = (first as usize, shares as usize);
            if kind == 0 {
                for v in 0..n {
                    let at = first * n + v;
                    let hop = job.distances[at / 2] >> (16 * (at % 2)) & 0xFFFF;
                    if hop >= 2 && hop != 0xFFFF {
                        let share = job.shares[shares + hop as usize];
                        pair(v, job.pivots[first] as usize, hop, share, false);
                    }
                }
            } else {
                for &[a, b, place] in &job.pairs[first..first + count as usize] {
                    let share = job.shares[shares + place as usize];
                    pair(a as usize, b as usize, 1 + place.min(1), share, true);
                }
            }
        }
        let costs = job.batches[..batches].iter().map(|b| u64::from(b[2]));
        (q.as_flattened().to_vec(), costs.collect())
    }

    /// The descent the GPU driver's check runs (`descent` in gpu/driver.ts), and the hash it has to end with.
    fn check<const D: usize>() -> u32 {
        let pivots = [0_u32, 101, 255];
        let hops: Vec<u32> = pivots
            .iter()
            .flat_map(|&p| {
                (0..256_u32).map(move |v| match v % 50 {
                    49 => 0xFFFF,
                    _ => (v % 16).abs_diff(p % 16) + (v >> 4).abs_diff(p >> 4),
                })
            })
            .collect();
        let pairs = |by: u32, keep: &dyn Fn(u32) -> bool, place: &dyn Fn(u32) -> u32| {
            let nodes = (0..256).filter(|&v| keep(v));
            nodes.map(|v| [v, v + by, place(v)]).collect::<Vec<_>>()
        };
        let lists = [
            pairs(1, &|v| v % 16 < 15 && v % 2 == 0, &|_| 0),
            pairs(1, &|v| v % 16 < 15 && v % 2 == 1, &|_| 0),
            pairs(16, &|v| v < 240 && (v >> 4) % 2 == 0, &|_| 0),
            pairs(16, &|v| v < 240 && (v >> 4) % 2 == 1, &|_| 0),
            pairs(32, &|v| (v >> 4) % 4 < 2, &|v| 1 + v % 2),
        ];
        let (mut batches, mut shares) = (Vec::new(), Vec::new());
        for round in 0..3 {
            let base = index(shares.len());
            for p in 1..=3_u32 {
                shares.extend((0..31).map(|h| (p * 65_536 / (h * h).max(p)) >> round));
            }
            shares.extend([32_768, 9_000, 30_000].map(|share: u32| share >> round));
            let mut first = 0;
            for (i, list) in (0..).zip(&lists) {
                if i < 3 {
                    batches.push([0, i, 256, base + i * 31, round]);
                }
                batches.push([1, first, index(list.len()), base + 93, round]);
                first += index(list.len());
            }
        }
        let spot = |v: i32, by: i32| ((if v == 5 { 4 } else { v } * by) % 4_093 - 2_046) * 97;
        let job = DescentJob {
            axes: index(D),
            unit: 60_000,
            batches,
            pivots: pivots.to_vec(),
            distances: hops.chunks(2).map(|h| h[0] | h[1] << 16).collect(),
            pairs: lists.concat(),
            shares,
            start: (0..256)
                .flat_map(|v| {
                    [1_667, 2_741, 3_559][..D]
                        .iter()
                        .map(move |&by| spot(v, by))
                })
                .collect(),
        };
        let (q, _) = replay::<D>(&job, job.batches.len());
        q.iter().fold(0x811C_9DC5, |hash, x| {
            (hash ^ x.cast_unsigned()).wrapping_mul(0x0100_0193)
        })
    }

    #[test]
    fn the_gpus_check_ends_with_these_bytes() {
        assert_eq!([check::<2>(), check::<3>()], [3_902_947_235, 3_408_947_129]);
    }

    fn handed_out<const D: usize>() {
        // Leaves, hubs, colours and two parts, so every kind of batch is there
        let mut edges = gnm(1_000, 1_500);
        edges.extend((1_000..1_200).map(|leaf| [leaf % 7, leaf]));
        let graph = graph(1_203, edges);
        let pairs = Pairs::pivots(&graph, 20);
        let start = scattered::<D>(1_203);
        let round = Sgd::new(&graph, &pairs, &start, 42, None).full() / u64::from(ROUNDS);
        for budget in [None, Some(3 * round), Some(round / 2)] {
            let mut here = Sgd::new(&graph, &pairs, &start, 42, budget);
            let mut away = Sgd::new(&graph, &pairs, &start, 42, budget);
            // Begun here, on from the middle of a round, cut short there, a frame shown, then to its end
            for _ in 0..7 {
                away.batch(&pairs);
            }
            let job = away.job(&pairs, 40).expect("a job");
            assert!(job.batches.len() <= 40);
            let half = job.batches.len() / 2;
            for batches in [half / 2, half] {
                let (q, costs) = replay::<D>(&job, batches);
                assert!(away.land(&q, &costs).is_some());
            }
            let (q, mut costs) = replay::<D>(&job, job.batches.len());
            costs.push(0);
            assert_eq!(away.land(&q, &costs), None, "more than the job has");
            assert!(!away.batch(&pairs));
            let (q, costs) = replay::<D>(&job, half + 2);
            assert_eq!(away.land(&q, &costs), None, "a job the run went past");
            while let Some(job) = away.job(&pairs, usize::MAX) {
                let (q, costs) = replay::<D>(&job, job.batches.len());
                assert_eq!(away.land(&q[1..], &costs), None);
                assert_eq!(away.land(&q, &costs), Some(costs.len()));
            }
            assert!(away.batch(&pairs), "the jobs are the whole run");
            while !here.batch(&pairs) {}
            assert_eq!(away.q, here.q, "budget {budget:?}");
            assert_eq!(away.spent(), here.spent(), "budget {budget:?}");
        }
    }

    #[test]
    fn a_run_handed_out_ends_with_the_same_bytes() {
        handed_out::<2>();
        handed_out::<3>();
    }

    #[test]
    fn a_run_draws_its_last_pivots_and_hands_out_each_such_round() {
        let nodes = 1_200;
        let graph = graph(nodes, kosmeo_test_graphs::deep_tree(nodes));
        let pairs = Pairs::pivots(&graph, 10);
        let start = scattered::<2>(nodes as usize);
        let round = Sgd::new(&graph, &pairs, &start, 42, None).full() / u64::from(ROUNDS);
        // Two rounds over the fixed pivots, then the drawn ones'
        let budget = Some(round * u64::from(DRAWN + 2));
        let mut here = Sgd::new(&graph, &pairs, &start, 42, budget);
        let mut away = Sgd::new(&graph, &pairs, &start, 42, budget);
        while !here.batch(&pairs) {}
        let mut pivots = Vec::new();
        while let Some(job) = away.job(&pairs, usize::MAX) {
            let (q, costs) = replay::<2>(&job, job.batches.len());
            assert_eq!(away.land(&q, &costs), Some(costs.len()));
            pivots.push(job.pivots);
        }
        assert_eq!(away.q, here.q);
        assert_eq!(away.spent(), here.spent());
        assert!(here.spent() <= here.planned());
        assert_eq!(pivots.len(), 1 + DRAWN as usize);
        for two in pivots.windows(2) {
            assert_ne!(two[0], two[1]);
        }
    }

    #[test]
    fn every_pair_stays_here() {
        let graph = path(50);
        let pairs = Pairs::all(&graph);
        let mut sgd = Sgd::new(&graph, &pairs, &scattered::<2>(50), 42, None);
        assert_eq!(sgd.job(&pairs, usize::MAX), None);
    }

    #[test]
    fn the_longest_path_stays_in_range() {
        let graph = path(20_000);
        let p = run::<2>(&graph, &Pairs::pivots(&graph, 50), None).positions();
        let ends = apart(&p[0], &p[19_999]);
        assert!((ends - 19_999.0).abs() < 400.0, "{ends} hops end to end");
    }

    #[test]
    fn a_budget_shortens_the_run_and_is_never_passed() {
        let graph = graph(1_000, gnm(1_000, 4_000));
        let pairs = Pairs::of(&graph);
        let full = run::<2>(&graph, &pairs, None);
        // Drawn pivots may reach more nodes than the fixed ones, so a run plans for the most they can
        let close = |run: &Sgd<2>, planned: u64| {
            run.spent() <= planned && run.spent() * 20 > planned * 19 && run.planned() == planned
        };
        assert!(close(&full, full.full()), "{} spent", full.spent());
        let one = full.full() / u64::from(ROUNDS);
        for (budget, rounds) in [(3 * one + 5, 3), (one, 1)] {
            let run = run::<2>(&graph, &pairs, Some(budget));
            assert!(
                close(&run, rounds * one),
                "budget {budget}: {}",
                run.spent()
            );
        }
        for budget in [one / 2, 10, 0] {
            let run = run::<2>(&graph, &pairs, Some(budget));
            assert!(run.spent() <= budget && run.planned() <= budget, "{budget}");
            assert!(run.positions().iter().flatten().all(|x| x.is_finite()));
        }
    }

    #[test]
    fn graphs_without_pairs_are_done_at_once() {
        for n in [0, 1, 5] {
            let graph = graph(n, vec![]);
            let sgd = run::<2>(&graph, &Pairs::all(&graph), None);
            assert_eq!((sgd.spent(), sgd.positions().len()), (0, n as usize));
        }
    }

    #[test]
    fn a_held_run_keeps_its_fixed_nodes_and_the_callers_frame() {
        for (g, pivots) in [(path(40), false), (graph(1_000, gnm(1_000, 4_000)), true)] {
            let pairs = if pivots {
                Pairs::pivots(&g, 50)
            } else {
                Pairs::all(&g)
            };
            let n = g.node_count();
            // Far from the origin, at 20 units an edge
            let start: Vec<[f64; 2]> = scattered::<2>(n)
                .iter()
                .map(|q| [q[0] * 20.0 + 1e4, q[1] * 20.0 - 1e4])
                .collect();
            let fixed: Vec<bool> = (0..n).map(|v| v % 3 == 0).collect();
            let mut sgd = Sgd::held(&g, &pairs, &start, fixed.clone(), 20.0, 42, None);
            assert!(sgd.job(&pairs, 8).is_none(), "a held run stays on the CPU");
            while !sgd.batch(&pairs) {}
            let p = sgd.positions();
            let centre: [f64; 2] =
                std::array::from_fn(|k| start.iter().map(|q| q[k]).sum::<f64>() / n as f64);
            let reach = start.iter().map(|q| apart(q, &centre)).fold(0.0, f64::max);
            for v in 0..n {
                if fixed[v] {
                    assert_eq!(p[v], start[v], "fixed node {v}");
                }
                assert!(
                    apart(&p[v], &centre) < 2.0 * reach,
                    "node {v} left the caller's frame"
                );
            }
            assert!(
                (0..n).any(|v| !fixed[v] && p[v] != start[v]),
                "free nodes move"
            );
        }
    }

    #[test]
    fn the_free_end_of_a_pinned_pair_takes_the_whole_step() {
        let g = path(2);
        let pairs = Pairs::all(&g);
        // An edge three lengths long, its first end fixed: the first batch moves at full share, so the other end lands
        // at one length (half the share would leave it at two)
        let mut sgd = Sgd::held(
            &g,
            &pairs,
            &[[0.0, 0.0], [60.0, 0.0]],
            vec![true, false],
            20.0,
            42,
            None,
        );
        sgd.batch(&pairs);
        let p = sgd.positions();
        assert_eq!(p[0], [0.0, 0.0]);
        assert!(
            (apart(&p[0], &p[1]) - 20.0).abs() < 0.01,
            "{}",
            apart(&p[0], &p[1])
        );
    }

    fn hash<const D: usize>() -> [u64; 2] {
        let graph = graph(300, clustered(300, 1_200).edges);
        [Pairs::all(&graph), Pairs::pivots(&graph, 50)].map(|pairs| {
            let p = run::<D>(&graph, &pairs, None).positions();
            let bytes: Vec<u8> = p.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
            fnv1a(&bytes)
        })
    }

    #[test]
    fn the_same_seed_gives_the_same_bytes_everywhere() {
        assert_eq!(
            [hash::<2>(), hash::<3>()],
            [
                [15_948_932_160_450_011_019, 3_646_964_201_247_970_872],
                [15_736_978_403_427_198_887, 9_932_638_135_655_905_866]
            ]
        );
    }
}
