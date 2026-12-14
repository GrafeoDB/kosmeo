//! The node pairs that stress compares (design sections 4.1 and 17.1). Below [`EXACT_BELOW`] nodes, every pair joined
//! by a path, from the full hop table. From there up, each node's edges plus a fixed set of pivots: a node is paired
//! with its neighbours and with every pivot, and a pivot with every node it reaches. The set is symmetric, so moving a
//! node changes exactly the pairs [`Pairs::each`] lists for it, and it takes O(k n) memory instead of O(n²).
//!
//! A distance is a number of hops, or where the edges have lengths ([`Graph::lengths`]) the length of the shortest path
//! in mean edges. An edge keeps its own length there, also when a detour is shorter.

use crate::graph::{Graph, LENGTH};
use crate::rng::Rng;

/// Graphs with fewer nodes than this keep every pair (the exact mode, design section 6.3).
pub const EXACT_BELOW: usize = 1_000;

/// The most nodes the exact mode (every pair, the preset's own start) runs on, whatever `exact_below` says: its hop
/// table grows with the square of the nodes, about 50 MB at the cap.
pub const EXACT_CAP: u32 = 5_000;

/// The most nodes `focus` and `grouped` anneal in 2D: below [`EXACT_BELOW`]. They count every crossing exactly, so a
/// larger run would take minutes to hours; from 1,000 nodes they are built as their 3D forms are (rings placed apart,
/// groups laid out with `classic` and placed apart), in the plane.
pub const PLANNED_LIMIT: u32 = 999;
/// Pivots above the exact limit (Brandes and Pich's Pivot MDS uses 50 to 100); `tuning`'s `pivots` by default.
pub const PIVOTS: usize = 50;
/// [`PIVOTS`] as the tuning key holds it.
pub const PIVOTS_KEY: u32 = 50;
const _: () = assert!(PIVOTS == PIVOTS_KEY as usize);

/// The pairs stress measures, and their distances. The tables count hops, or [`Pairs::unit`]s where the edges have
/// lengths.
#[derive(Debug, Clone, PartialEq)]
pub enum Pairs {
    /// Every pair: `hops[a * n + b]`, `u16::MAX` between components.
    All {
        /// The node count.
        n: usize,
        /// The hop table.
        hops: Vec<u16>,
        /// As [`Pairs::unit`].
        unit: f32,
    },
    /// Edges plus pivots.
    Pivots {
        /// The node count.
        n: usize,
        /// The pivot nodes, in the order they were chosen.
        pivots: Vec<u32>,
        /// Per node, its pivot's position in `pivots`, or `u32::MAX`.
        rank: Vec<u32>,
        /// `distances[j * n + v]`: hops from pivot `j` to node `v`, `u16::MAX` when it can't be reached. Where the
        /// edges have lengths, 0 for the pivot's neighbours, which have their own, and at least 2 for the others.
        distances: Vec<u16>,
        /// As [`Pairs::unit`].
        unit: f32,
    },
}

/// How many of [`LENGTH`]'s parts a table counts as one: a hop, or where the edges have lengths so few that no path is
/// past a `u16`.
/// Twice the farthest node from any one is at least the longest path of its component.
fn grain(graph: &Graph) -> u32 {
    if !graph.has_lengths() {
        return LENGTH;
    }
    let mut row = vec![u32::MAX; graph.node_count()];
    let mut far = graph.longest() / 2;
    for v in 0..row.len() {
        if row[v] == u32::MAX {
            far = far.max(graph.shortest(v, &mut row));
        }
    }
    far / u32::from(u16::MAX / 2) + 1
}

/// The distances from `source` to every node, `u16::MAX` where it can't be reached, written into `row`: hops, or
/// `grain`s of the shortest path, at least 2, and for a neighbour of its own length, or 0 unless `own`.
fn from(graph: &Graph, source: usize, grain: u32, own: bool, row: &mut [u16]) {
    if !graph.has_lengths() {
        return breadth_first(graph, source, row);
    }
    let mut far = vec![u32::MAX; row.len()];
    graph.shortest(source, &mut far);
    for (short, far) in row.iter_mut().zip(far) {
        *short = if far == u32::MAX {
            u16::MAX
        } else {
            grains(far, grain).max(2)
        };
    }
    row[source] = 0;
    for (&u, &length) in graph.neighbours(source).iter().zip(graph.lengths(source)) {
        row[u as usize] = if own { grains(length, grain) } else { 0 };
    }
}

/// `length` in mean edges.
fn in_means(length: u32) -> f32 {
    #[allow(clippy::cast_precision_loss, reason = "rounded to a part in 2^24")]
    let length = length as f32;
    length / LENGTH as f32
}

/// `length` in `grain`s, at least 1.
fn grains(length: u32, grain: u32) -> u16 {
    #[allow(clippy::cast_possible_truncation, reason = "as `grain` is chosen")]
    let count = (length / grain).max(1) as u16;
    count
}

/// Hops from `source` to every node, at most `u16::MAX - 1`, `u16::MAX` where it can't be reached, written into `row`.
fn breadth_first(graph: &Graph, source: usize, row: &mut [u16]) {
    row.fill(u16::MAX);
    row[source] = 0;
    let mut queue = std::collections::VecDeque::from([source]);
    while let Some(v) = queue.pop_front() {
        for &u in graph.neighbours(v) {
            let u = u as usize;
            if row[u] == u16::MAX {
                row[u] = (row[v] + 1).min(u16::MAX - 1);
                queue.push_back(u);
            }
        }
    }
}

impl Pairs {
    /// The pairs for this graph: every pair below [`EXACT_BELOW`] nodes, edges and [`PIVOTS`] pivots from there up.
    pub fn of(graph: &Graph) -> Self {
        Self::exact_below(graph, EXACT_BELOW, PIVOTS)
    }

    /// [`Pairs::of`] with `exact_below` and `pivots` in place of [`EXACT_BELOW`] and [`PIVOTS`].
    pub fn exact_below(graph: &Graph, exact_below: usize, pivots: usize) -> Self {
        if graph.node_count() < exact_below {
            Self::all(graph)
        } else {
            Self::pivots(graph, pivots)
        }
    }

    /// Every pair, from the full hop table.
    pub fn all(graph: &Graph) -> Self {
        let n = graph.node_count();
        let grain = grain(graph);
        let mut hops = vec![0; n * n];
        for (v, row) in hops.chunks_mut(n.max(1)).enumerate() {
            from(graph, v, grain, true, row);
        }
        Self::All {
            n,
            hops,
            unit: in_means(grain),
        }
    }

    /// Edges plus `k` pivots chosen max-min: first the node of highest degree (the lowest index on a tie), then each
    /// time the node farthest from the pivots so far (unreachable counts as farthest, so every component gets one
    /// while pivots last).
    ///
    /// # Panics
    ///
    /// Never in practice: node indices come from a `u32` node count.
    pub fn pivots(graph: &Graph, k: usize) -> Self {
        let n = graph.node_count();
        let k = k.min(n);
        let grain = grain(graph);
        let mut distances = vec![u16::MAX; k * n];
        let mut nearest = vec![u16::MAX; n];
        let mut rank = vec![u32::MAX; n];
        let mut pivots = Vec::with_capacity(k);
        let first = (0..n).fold(0, |best, v| {
            if graph.degree(v) > graph.degree(best) {
                v
            } else {
                best
            }
        });
        let mut next = first;
        for j in 0..k {
            let id = u32::try_from(next).expect("node indices come from a u32 node count");
            rank[next] = u32::try_from(j).expect("at most PIVOTS pivots");
            pivots.push(id);
            let row = &mut distances[j * n..(j + 1) * n];
            from(graph, next, grain, false, row);
            for (near, &d) in nearest.iter_mut().zip(row.iter()) {
                *near = (*near).min(d);
            }
            // Farthest from every pivot so far; unreachable (u16::MAX) wins, then the lowest index
            next = (0..n)
                .filter(|&v| rank[v] == u32::MAX)
                .fold(usize::MAX, |best, v| {
                    if best == usize::MAX || nearest[v] > nearest[best] {
                        v
                    } else {
                        best
                    }
                });
            if next == usize::MAX {
                break;
            }
        }
        Self::Pivots {
            n,
            pivots,
            rank,
            distances,
            unit: in_means(grain),
        }
    }

    /// Edges plus `k` pivots drawn by `rng`, any node as likely as another; one may come twice.
    ///
    /// # Panics
    ///
    /// On a graph without nodes.
    pub fn drawn(graph: &Graph, k: usize, rng: &mut Rng) -> Self {
        let n = graph.node_count();
        let grain = grain(graph);
        let mut distances = vec![u16::MAX; k * n];
        let mut rank = vec![u32::MAX; n];
        let pivots = distances
            .chunks_mut(n)
            .zip(0..)
            .map(|(row, j)| {
                let v = rng.below(n);
                rank[v] = j;
                from(graph, v, grain, false, row);
                u32::try_from(v).expect("node indices come from a u32 node count")
            })
            .collect();
        Self::Pivots {
            n,
            pivots,
            rank,
            distances,
            unit: in_means(grain),
        }
    }

    /// What one in the tables stands for: a hop, or where the edges have lengths this many mean edges.
    pub fn unit(&self) -> f32 {
        match self {
            Self::All { unit, .. } | Self::Pivots { unit, .. } => *unit,
        }
    }

    /// Calls `pair(u, distance)` for every pair of node `v`: each `u != v` it is compared with, joined by a path, and
    /// the distance in hops, or in mean edges where the edges have lengths. In exact mode `u` runs in index order.
    pub fn each(&self, graph: &Graph, v: usize, mut pair: impl FnMut(usize, f32)) {
        let unit = self.unit();
        // Every other node it reaches: in exact mode, and for a pivot
        let row = match self {
            Self::All { n, hops, .. } => Some(&hops[v * n..(v + 1) * n]),
            Self::Pivots { rank, .. } if rank[v] == u32::MAX => None,
            Self::Pivots {
                n, rank, distances, ..
            } => {
                let j = rank[v] as usize;
                Some(&distances[j * n..(j + 1) * n])
            }
        };
        for (u, &hop) in row.into_iter().flatten().enumerate() {
            // Itself is at 0, and with lengths a pivot's neighbours, which have their own
            if hop != 0 && hop != u16::MAX {
                pair(u, f32::from(hop) * unit);
            }
        }
        let Self::Pivots {
            n,
            pivots,
            distances,
            ..
        } = self
        else {
            return;
        };
        if row.is_none() || graph.has_lengths() {
            let lengths = graph.lengths(v);
            for (i, &u) in graph.neighbours(v).iter().enumerate() {
                pair(u as usize, lengths.get(i).map_or(1.0, |&l| in_means(l)));
            }
        }
        if row.is_none() {
            // Pivots that are neighbours were listed above
            for (j, &p) in pivots.iter().enumerate() {
                let hop = distances[j * n + v];
                if hop >= 2 && hop != u16::MAX {
                    pair(p as usize, f32::from(hop) * unit);
                }
            }
        }
    }

    /// The number of distinct pairs.
    pub fn count(&self, graph: &Graph) -> usize {
        let n = match self {
            Self::All { n, .. } | Self::Pivots { n, .. } => *n,
        };
        (0..n)
            .map(|v| {
                let mut count = 0;
                self.each(graph, v, |_, _| count += 1);
                count
            })
            .sum::<usize>()
            / 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::GraphInput;
    use crate::rng::Rng;

    fn random_graph(seed: u64, n: u32, m: usize) -> Graph {
        let mut rng = Rng::new(seed);
        let edges = (0..m)
            .map(|_| {
                [rng.below(n as usize), rng.below(n as usize)].map(|x| u32::try_from(x).unwrap())
            })
            .collect();
        Graph::new(&GraphInput::new(n, edges))
    }

    fn listed(pairs: &Pairs, graph: &Graph, v: usize) -> Vec<(usize, f32)> {
        let mut found = Vec::new();
        pairs.each(graph, v, |u, hop| found.push((u, hop)));
        found
    }

    #[test]
    fn a_path_longer_than_the_hop_table_counts_ends() {
        let n = 65_600;
        let graph = Graph::new(&GraphInput::new(n, (1..n).map(|v| [v - 1, v]).collect()));
        let mut row = vec![0; n as usize];
        breadth_first(&graph, 0, &mut row);
        assert_eq!(row[65_534], 65_534);
        // Farther than the table counts, but reached
        assert_eq!(row[65_599], 65_534);
    }

    #[test]
    fn every_pair_lists_the_hop_table_in_index_order() {
        let graph = random_graph(1, 40, 50);
        let hops = graph.hops();
        let pairs = Pairs::all(&graph);
        for v in 0..40 {
            let want: Vec<(usize, f32)> = (0..40)
                .filter(|&u| u != v && hops[v * 40 + u] != u16::MAX)
                .map(|u| (u, f32::from(hops[v * 40 + u])))
                .collect();
            assert_eq!(listed(&pairs, &graph, v), want, "node {v}");
        }
    }

    #[test]
    fn pivot_pairs_are_symmetric_true_and_without_repeats() {
        // Sparse enough to have several components and isolated nodes
        let graph = random_graph(2, 300, 200);
        let hops = graph.hops();
        let pairs = Pairs::pivots(&graph, 12);
        let n = 300;
        let mut total = 0;
        for v in 0..n {
            let found = listed(&pairs, &graph, v);
            total += found.len();
            let mut seen = std::collections::HashSet::new();
            for &(u, hop) in &found {
                assert!(seen.insert(u), "{v} lists {u} twice");
                assert_eq!(hop, f32::from(hops[v * n + u]), "{v} to {u}");
                assert!(listed(&pairs, &graph, u).contains(&(v, hop)), "{v} and {u}");
            }
        }
        assert_eq!(pairs.count(&graph), total / 2);
    }

    #[test]
    fn pivots_take_memory_in_k_times_n_and_reach_every_component_while_they_last() {
        let graph = random_graph(3, 2_000, 1_500);
        let Pairs::Pivots {
            pivots, distances, ..
        } = Pairs::pivots(&graph, PIVOTS)
        else {
            panic!("pivots asked for");
        };
        assert_eq!(pivots.len(), PIVOTS);
        assert_eq!(distances.len(), PIVOTS * 2_000);
        let unique: std::collections::HashSet<_> = pivots.iter().collect();
        assert_eq!(unique.len(), PIVOTS);
        // The second pivot can't be reached from the first in a graph this sparse: max-min goes to another component
        assert_eq!(distances[2_000 + pivots[0] as usize], u16::MAX);
    }

    /// [`random_graph`] with lengths from 0.1 to 10, and its shortest paths by Floyd and Warshall.
    fn with_lengths(seed: u64, n: u32, m: usize) -> (Graph, Vec<f64>) {
        let mut rng = Rng::new(seed);
        let edges = random_graph(seed, n, m).edges();
        let lengths = edges
            .iter()
            .map(|_| f32::from(u16::try_from(1 + rng.below(100)).unwrap()) / 10.0);
        let graph = Graph::new(&GraphInput {
            edge_lengths: Some(lengths.collect()),
            ..GraphInput::new(n, edges)
        });
        let n = n as usize;
        let mut far = vec![f64::INFINITY; n * n];
        for v in 0..n {
            far[v * n + v] = 0.0;
            for (&u, &l) in graph.neighbours(v).iter().zip(graph.lengths(v)) {
                far[v * n + u as usize] = f64::from(l) / f64::from(LENGTH);
            }
        }
        for via in 0..n {
            for a in 0..n {
                for b in 0..n {
                    far[a * n + b] = far[a * n + b].min(far[a * n + via] + far[via * n + b]);
                }
            }
        }
        (graph, far)
    }

    #[test]
    fn with_lengths_a_pair_has_its_shortest_path_and_an_edge_its_own_length() {
        let (graph, far) = with_lengths(5, 150, 220);
        let n = 150;
        for pairs in [Pairs::all(&graph), Pairs::pivots(&graph, 12)] {
            let mut detours = 0;
            for v in 0..n {
                let found = listed(&pairs, &graph, v);
                for &(u, distance) in &found {
                    // The same from both ends, to the bit: the sums a kept move updates rest on it
                    assert!(
                        listed(&pairs, &graph, u).contains(&(v, distance)),
                        "{v}, {u}"
                    );
                    let slot = graph.neighbours(v).iter().position(|&w| w as usize == u);
                    let want = slot.map_or(far[v * n + u], |slot| {
                        f64::from(graph.lengths(v)[slot]) / f64::from(LENGTH)
                    });
                    detours += usize::from(want > far[v * n + u] * 1.01);
                    assert!(
                        (f64::from(distance) - want).abs() < 2e-3,
                        "{v} to {u}: {distance}, {want}"
                    );
                }
                let mut seen: Vec<usize> = found.iter().map(|&(u, _)| u).collect();
                seen.sort_unstable();
                seen.dedup();
                assert_eq!(seen.len(), found.len(), "{v} lists a node twice");
            }
            assert!(detours > 0, "an edge longer than its detour");
        }
    }

    #[test]
    fn with_lengths_the_same_pairs_are_compared() {
        let (graph, far) = with_lengths(6, 150, 220);
        let joined = far.iter().filter(|d| d.is_finite()).count() - 150;
        assert_eq!(Pairs::all(&graph).count(&graph), joined / 2);
        assert_eq!(Pairs::pivots(&graph, 150).count(&graph), joined / 2);
    }

    #[test]
    fn the_longest_path_fits_the_table() {
        // 3,000 nodes in a row, every other edge 1,000 times as long as the rest
        let edges: Vec<[u32; 2]> = (1..3_000).map(|v| [v - 1, v]).collect();
        let lengths = (1..3_000)
            .map(|v| if v % 2 == 0 { 1.0 } else { 1_000.0 })
            .collect();
        let graph = Graph::new(&GraphInput {
            edge_lengths: Some(lengths),
            ..GraphInput::new(3_000, edges)
        });
        let pairs = Pairs::pivots(&graph, 20);
        let Pairs::Pivots { distances, .. } = &pairs else {
            panic!("pivots asked for");
        };
        assert!(!distances.contains(&u16::MAX));
        let far = listed(&pairs, &graph, 0)
            .iter()
            .fold(0.0, |far: f32, &(_, d)| far.max(d));
        assert!((far - 2_999.0).abs() < 2.0, "{far} mean edges end to end");
    }

    #[test]
    fn drawn_pivots_have_the_hops_of_the_graph() {
        let graph = random_graph(2, 300, 400);
        let hops = graph.hops();
        let Pairs::Pivots {
            pivots, distances, ..
        } = Pairs::drawn(&graph, 12, &mut Rng::new(9))
        else {
            panic!("pivots asked for");
        };
        assert_eq!(pivots.len(), 12);
        for (&pivot, row) in pivots.iter().zip(distances.chunks(300)) {
            assert_eq!(row, &hops[pivot as usize * 300..][..300]);
        }
    }

    #[test]
    fn the_exact_limit_picks_the_mode() {
        assert!(matches!(
            Pairs::of(&random_graph(4, 999, 900)),
            Pairs::All { .. }
        ));
        assert!(matches!(
            Pairs::of(&random_graph(4, 1_000, 900)),
            Pairs::Pivots { .. }
        ));
    }
}
