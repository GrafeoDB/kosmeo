//! The node pairs that stress compares (design sections 4.1 and 17.1). Below [`EXACT_BELOW`] nodes, every pair joined
//! by a path, from the full hop table. From there up, each node's edges plus a fixed set of pivots: a node is paired
//! with its neighbours and with every pivot, and a pivot with every node it reaches. The set is symmetric, so moving a
//! node changes exactly the pairs [`Pairs::each`] lists for it, and it takes O(k n) memory instead of O(n²).

use crate::graph::Graph;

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

/// The pairs stress measures, and their hop distances.
#[derive(Debug, Clone, PartialEq)]
pub enum Pairs {
    /// Every pair: `hops[a * n + b]`, `u16::MAX` between components.
    All {
        /// The node count.
        n: usize,
        /// The hop table.
        hops: Vec<u16>,
    },
    /// Edges plus pivots.
    Pivots {
        /// The node count.
        n: usize,
        /// The pivot nodes, in the order they were chosen.
        pivots: Vec<u32>,
        /// Per node, its pivot's position in `pivots`, or `u32::MAX`.
        rank: Vec<u32>,
        /// `distances[j * n + v]`: hops from pivot `j` to node `v`, `u16::MAX` when it can't be reached.
        distances: Vec<u16>,
    },
}

/// Hops from `source` to every node, `u16::MAX` where it can't be reached, written into `row`.
fn breadth_first(graph: &Graph, source: usize, row: &mut [u16]) {
    row.fill(u16::MAX);
    row[source] = 0;
    let mut queue = std::collections::VecDeque::from([source]);
    while let Some(v) = queue.pop_front() {
        for &u in graph.neighbours(v) {
            let u = u as usize;
            if row[u] == u16::MAX {
                row[u] = row[v].saturating_add(1);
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
        Self::All {
            n: graph.node_count(),
            hops: graph.hops(),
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
            breadth_first(graph, next, row);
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
        }
    }

    /// Calls `pair(u, hops)` for every pair of node `v`: each `u != v` it is compared with, joined by a path. In
    /// exact mode `u` runs in index order.
    pub fn each(&self, graph: &Graph, v: usize, mut pair: impl FnMut(usize, u16)) {
        match self {
            Self::All { n, hops } => {
                for (u, &hop) in hops[v * n..(v + 1) * n].iter().enumerate() {
                    if u != v && hop != u16::MAX {
                        pair(u, hop);
                    }
                }
            }
            Self::Pivots {
                n,
                pivots,
                rank,
                distances,
            } => {
                if rank[v] != u32::MAX {
                    // A pivot is paired with every node it reaches
                    let j = rank[v] as usize;
                    for (u, &hop) in distances[j * n..(j + 1) * n].iter().enumerate() {
                        if u != v && hop != u16::MAX {
                            pair(u, hop);
                        }
                    }
                    return;
                }
                for &u in graph.neighbours(v) {
                    pair(u as usize, 1);
                }
                // Pivots that are neighbours were listed above
                for (j, &p) in pivots.iter().enumerate() {
                    let hop = distances[j * n + v];
                    if hop >= 2 && hop != u16::MAX {
                        pair(p as usize, hop);
                    }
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

    fn listed(pairs: &Pairs, graph: &Graph, v: usize) -> Vec<(usize, u16)> {
        let mut found = Vec::new();
        pairs.each(graph, v, |u, hop| found.push((u, hop)));
        found
    }

    #[test]
    fn every_pair_lists_the_hop_table_in_index_order() {
        let graph = random_graph(1, 40, 50);
        let hops = graph.hops();
        let pairs = Pairs::all(&graph);
        for v in 0..40 {
            let want: Vec<(usize, u16)> = (0..40)
                .filter(|&u| u != v && hops[v * 40 + u] != u16::MAX)
                .map(|u| (u, hops[v * 40 + u]))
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
                assert_eq!(hop, hops[v * n + u], "{v} to {u}");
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
