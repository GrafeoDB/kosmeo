//! The input as the engines read it: an undirected adjacency in compressed sparse row form.
//!
//! Layout ignores direction, draws one segment for parallel edges and leaves self-loops to the renderer (design
//! section 12), so each pair of neighbours appears once and loops not at all.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::input::GraphInput;

/// One mean edge length as [`Graph::lengths`] counts it.
pub const LENGTH: u32 = 1 << 16;

/// Undirected adjacency: the neighbours of node `v` are `neighbours[offsets[v]..offsets[v + 1]]`, sorted.
#[derive(Debug, Clone, PartialEq)]
pub struct Graph {
    offsets: Vec<u32>,
    neighbours: Vec<u32>,
    /// Beside each neighbour, the length its edge should have, with a mean of [`LENGTH`]; empty when they are equal.
    lengths: Vec<u32>,
}

impl Graph {
    /// Builds the adjacency from a checked input (see [`GraphInput::check`]).
    ///
    /// # Panics
    ///
    /// Panics if an edge names a node past the node count, which [`GraphInput::check`] refuses first.
    pub fn new(input: &GraphInput) -> Self {
        let n = input.node_count as usize;
        let mut pairs: Vec<[u32; 2]> = input
            .edges
            .iter()
            .filter(|[a, b]| a != b)
            .flat_map(|&[a, b]| [[a, b], [b, a]])
            .collect();
        crate::sort::pairs(&mut pairs);
        pairs.dedup();
        let mut offsets = vec![0_u32; n + 1];
        for &[a, _] in &pairs {
            offsets[a as usize + 1] += 1;
        }
        for v in 0..n {
            offsets[v + 1] += offsets[v];
        }
        let mut graph = Self {
            offsets,
            neighbours: pairs.into_iter().map(|[_, b]| b).collect(),
            lengths: Vec::new(),
        };
        if let Some(given) = &input.edge_lengths {
            graph.lengths = graph.relative(&input.edges, given);
        }
        graph
    }

    /// [`Graph::lengths`] from the lengths `given` per input edge: parallel edges get their mean.
    fn relative(&self, edges: &[[u32; 2]], given: &[f32]) -> Vec<u32> {
        let mut sums = vec![(0.0, 0.0); self.neighbours.len()];
        for (&[a, b], &length) in edges.iter().zip(given).filter(|([a, b], _)| a != b) {
            let [a, b] = [a as usize, b as usize];
            for slot in [self.slot(a, b), self.slot(b, a)] {
                let (sum, count) = sums[slot];
                sums[slot] = (sum + f64::from(length), count + 1.0);
            }
        }
        let mut total = 0.0;
        for (sum, count) in &mut sums {
            *sum /= *count;
            total += *sum;
        }
        let unit = total / sums.len() as f64 / f64::from(LENGTH);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "from a LENGTH_SPREADth of the mean to LENGTH_SPREAD times it"
        )]
        let lengths: Vec<u32> = sums.iter().map(|x| (x.0 / unit + 0.5) as u32).collect();
        if lengths.iter().all(|l| *l == lengths[0]) {
            return Vec::new();
        }
        lengths
    }

    /// The number of nodes.
    pub fn node_count(&self) -> usize {
        self.offsets.len() - 1
    }

    /// The number of distinct undirected edges, loops and parallels left out.
    pub fn edge_count(&self) -> usize {
        self.neighbours.len() / 2
    }

    /// Whether the graph has no cycle: its distinct edges number its nodes less its components.
    #[must_use]
    pub fn is_forest(&self) -> bool {
        self.edge_count() + self.components().len() == self.node_count()
    }

    /// The neighbours of `v`, sorted by index.
    pub fn neighbours(&self, v: usize) -> &[u32] {
        &self.neighbours[self.offsets[v] as usize..self.offsets[v + 1] as usize]
    }

    /// Beside each of [`Graph::neighbours`] of `v`, the length its edge should have, in `1 / LENGTH` of the mean edge;
    /// empty when every edge has one length.
    pub fn lengths(&self, v: usize) -> &[u32] {
        self.lengths
            .get(self.offsets[v] as usize..self.offsets[v + 1] as usize)
            .unwrap_or_default()
    }

    /// The length the edge between neighbours `v` and `u` should have, in mean edges: 1 when every edge has one length.
    pub fn relative_length(&self, v: usize, u: usize) -> f64 {
        if self.lengths.is_empty() {
            return 1.0;
        }
        f64::from(self.lengths[self.slot(v, u)]) / f64::from(LENGTH)
    }

    /// Where the edge from `v` to its neighbour `u` is in `neighbours`.
    #[inline(never)]
    fn slot(&self, v: usize, u: usize) -> usize {
        let own = self.neighbours(v);
        self.offsets[v] as usize + own.partition_point(|&w| (w as usize) < u)
    }

    /// The longest of [`Graph::lengths`], 0 when there are none.
    pub fn longest(&self) -> u32 {
        self.lengths.iter().fold(0, |far, &l| far.max(l))
    }

    /// Whether the edges have different lengths ([`GraphInput::edge_lengths`]).
    pub fn has_lengths(&self) -> bool {
        !self.lengths.is_empty()
    }

    /// The shortest path from `source` to every node it reaches, by [`Graph::lengths`], written into `row`; the other
    /// entries stay as they are. Returns the farthest's.
    ///
    /// # Panics
    ///
    /// Never in practice: node indices come from a `u32` node count.
    pub fn shortest(&self, source: usize, row: &mut [u32]) -> u32 {
        let source = u32::try_from(source).expect("node indices come from a u32 node count");
        // Distance and node in one number, the distance first
        let mut heap = BinaryHeap::from([Reverse(u64::from(source))]);
        row[source as usize] = 0;
        let mut farthest = 0;
        while let Some(Reverse(next)) = heap.pop() {
            #[allow(clippy::cast_possible_truncation, reason = "the node, in the low half")]
            let (far, v) = ((next >> 32) as u32, next as u32 as usize);
            if far > row[v] {
                continue;
            }
            farthest = far;
            for (&u, &length) in self.neighbours(v).iter().zip(self.lengths(v)) {
                let next = far.saturating_add(length).min(u32::MAX - 1);
                if next < row[u as usize] {
                    row[u as usize] = next;
                    heap.push(Reverse(u64::from(next) << 32 | u64::from(u)));
                }
            }
        }
        farthest
    }

    /// PageRank as networkx computes it on the undirected graph: damping 0.85, a uniform start, the rank of nodes
    /// without edges spread evenly, at most 100 iterations, stopping once the summed change is below `n * 1e-6`.
    pub fn pagerank(&self) -> Vec<f64> {
        const DAMPING: f64 = 0.85;
        let n = self.node_count();
        let share = 1.0 / n.max(1) as f64;
        let mut rank = vec![share; n];
        for _ in 0..100 {
            let dangling: f64 = (0..n)
                .filter(|&v| self.degree(v) == 0)
                .map(|v| rank[v])
                .sum();
            let mut next = vec![DAMPING * dangling * share + (1.0 - DAMPING) * share; n];
            for v in 0..n {
                let out = self.degree(v);
                for &u in self.neighbours(v) {
                    next[u as usize] += DAMPING * rank[v] / out as f64;
                }
            }
            let change: f64 = next.iter().zip(&rank).map(|(a, b)| (a - b).abs()).sum();
            rank = next;
            if change < n as f64 * 1e-6 {
                break;
            }
        }
        rank
    }

    /// The connected components, each sorted, the largest first and ties by lowest node.
    pub fn components(&self) -> Vec<Vec<usize>> {
        let n = self.node_count();
        let mut seen = vec![false; n];
        let mut found = Vec::new();
        for start in 0..n {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut nodes = vec![start];
            let mut next = 0;
            while next < nodes.len() {
                for &u in self.neighbours(nodes[next]) {
                    let u = u as usize;
                    if !seen[u] {
                        seen[u] = true;
                        nodes.push(u);
                    }
                }
                next += 1;
            }
            nodes.sort_unstable();
            found.push(nodes);
        }
        // Found by lowest index, so equal sizes stay so
        let mut order: Vec<usize> = (0..found.len()).collect();
        crate::sort::nodes(&mut order, &mut |a, b| found[b].len().cmp(&found[a].len()));
        order
            .into_iter()
            .map(|i| std::mem::take(&mut found[i]))
            .collect()
    }

    /// Every distinct undirected edge once, as `[low, high]`, in index order.
    ///
    /// # Panics
    ///
    /// Never in practice: node indices come from a `u32` node count.
    pub fn edges(&self) -> Vec<[u32; 2]> {
        (0..self.node_count())
            .flat_map(|v| {
                let low = u32::try_from(v).expect("node indices come from a u32 node count");
                self.neighbours(v)
                    .iter()
                    .filter(move |&&u| u > low)
                    .map(move |&u| [low, u])
            })
            .collect()
    }

    /// Hop distances between every pair, `node_count * node_count` entries in row order: `hops[a * n + b]`. Pairs in
    /// different components get `u16::MAX`.
    pub fn hops(&self) -> Vec<u16> {
        let n = self.node_count();
        let mut hops = vec![u16::MAX; n * n];
        let mut queue = std::collections::VecDeque::new();
        for source in 0..n {
            let row = &mut hops[source * n..(source + 1) * n];
            row[source] = 0;
            queue.push_back(source);
            while let Some(v) = queue.pop_front() {
                for &u in self.neighbours(v) {
                    let u = u as usize;
                    if row[u] == u16::MAX {
                        row[u] = (row[v] + 1).min(u16::MAX - 1);
                        queue.push_back(u);
                    }
                }
            }
        }
        hops
    }

    /// The number of distinct neighbours of `v`.
    pub fn degree(&self, v: usize) -> usize {
        self.neighbours(v).len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_parallels_and_loops_collapse() {
        let graph = Graph::new(&GraphInput::new(
            3,
            vec![[0, 1], [1, 0], [0, 1], [2, 2], [2, 1]],
        ));
        assert_eq!(graph.node_count(), 3);
        assert_eq!(graph.edge_count(), 2);
        assert_eq!(graph.neighbours(0), &[1]);
        assert_eq!(graph.neighbours(1), &[0, 2]);
        assert_eq!(graph.degree(2), 1);
    }

    #[test]
    fn edges_are_listed_once_lowest_index_first() {
        let graph = Graph::new(&GraphInput::new(3, vec![[1, 0], [0, 1], [2, 1], [2, 2]]));
        assert_eq!(graph.edges(), vec![[0, 1], [1, 2]]);
    }

    #[test]
    fn hops_on_a_path_are_index_differences_and_unreachable_across_components() {
        let graph = Graph::new(&GraphInput::new(4, vec![[0, 1], [1, 2]]));
        let hops = graph.hops();
        assert_eq!(hops[2], 2);
        assert_eq!(hops[2 * 4 + 1], 1);
        assert_eq!(hops[3], u16::MAX);
    }

    fn long(nodes: u32, edges: Vec<[u32; 2]>, lengths: Vec<f32>) -> Graph {
        Graph::new(&GraphInput {
            edge_lengths: Some(lengths),
            ..GraphInput::new(nodes, edges)
        })
    }

    #[test]
    fn lengths_are_relative_to_their_mean_and_parallels_take_theirs() {
        // 1 and 3 between 0 and 1 make 2, beside a 6: their mean is 4. The loop counts for nothing
        let edges = vec![[0, 1], [1, 2], [1, 0], [2, 2]];
        let graph = long(3, edges.clone(), vec![1.0, 6.0, 3.0, 88.0]);
        let [near, far] = [LENGTH / 2, LENGTH * 3 / 2];
        assert_eq!(graph.lengths(0), &[near]);
        assert_eq!(graph.lengths(1), &[near, far]);
        assert_eq!(graph.lengths(2), &[far]);
        let own = [0, 2].map(|u| graph.relative_length(1, u));
        assert_eq!(own, [0.5, 1.5]);
        // One length for every edge says nothing, whatever it is
        let plain = Graph::new(&GraphInput::new(3, edges.clone()));
        assert_eq!(long(3, edges, vec![0.3; 4]), plain);
        assert_eq!(plain.relative_length(1, 2), 1.0);
        assert!(plain.lengths(1).is_empty() && !plain.has_lengths() && graph.has_lengths());
        assert_eq!(long(2, vec![[1, 1]], vec![2.0]).edge_count(), 0);
    }

    #[test]
    fn the_shortest_path_takes_a_detour_and_leaves_other_components_alone() {
        let graph = long(
            5,
            vec![[0, 1], [1, 2], [0, 2], [3, 4]],
            vec![1.0, 1.0, 5.0, 1.0],
        );
        let mut row = vec![u32::MAX; 5];
        assert_eq!(graph.shortest(0, &mut row), LENGTH);
        assert_eq!(row, [0, LENGTH / 2, LENGTH, u32::MAX, u32::MAX]);
    }

    #[test]
    fn isolated_nodes_have_no_neighbours() {
        let graph = Graph::new(&GraphInput::new(4, vec![[1, 2]]));
        assert!(graph.neighbours(0).is_empty() && graph.neighbours(3).is_empty());
    }
}
