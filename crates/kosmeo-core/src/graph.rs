//! The input as the engines read it: an undirected adjacency in compressed sparse row form.
//!
//! Layout ignores direction, draws one segment for parallel edges and leaves self-loops to the renderer (design
//! section 12), so each pair of neighbours appears once and loops not at all.

use crate::input::GraphInput;

/// Undirected adjacency: the neighbours of node `v` are `neighbours[offsets[v]..offsets[v + 1]]`, sorted.
#[derive(Debug, Clone, PartialEq)]
pub struct Graph {
    offsets: Vec<u32>,
    neighbours: Vec<u32>,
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
        Self {
            offsets,
            neighbours: pairs.into_iter().map(|[_, b]| b).collect(),
        }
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
                        row[u] = row[v].saturating_add(1);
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

    #[test]
    fn isolated_nodes_have_no_neighbours() {
        let graph = Graph::new(&GraphInput::new(4, vec![[1, 2]]));
        assert!(graph.neighbours(0).is_empty() && graph.neighbours(3).is_empty());
    }
}
