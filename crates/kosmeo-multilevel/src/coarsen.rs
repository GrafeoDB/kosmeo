//! Coarsening by matching (Hu 2005): each round pairs nodes along edges, visited in a seeded random
//! order, each with its lightest free neighbour, and merges every pair into one node of the next level. It stops at
//! a handful of nodes, or when a round barely shrinks the graph (a star, or nodes without edges).

use kosmeo_core::rng::Rng;
use kosmeo_core::{Graph, GraphInput};

/// Coarsening stops once a level has at most this many nodes. Fewer than Hu's few dozen: on the lab's seven graphs
/// 8 gave fewer crossings than 50 for both presets (for `classic`, sparse 36 against 43 and tree stress 0.070
/// against 0.100, mean of 7 seeds).
pub const COARSEST: usize = 8;
/// A round that keeps more than this share of the nodes is the last.
#[cfg(test)]
const SHRINK: f64 = kosmeo_core::options::Tuning::DEFAULT.shrink;

/// A coarser level: its graph, and per node of the level below, the node it merged into.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    /// The coarser graph.
    pub graph: Graph,
    /// Per node of the finer level, its node here.
    pub parent: Vec<u32>,
}

/// The levels above `graph`, finest first, down to `coarsest` nodes; empty when `graph` is already that small.
pub fn coarsen(graph: &Graph, coarsest: usize, shrink: f64, rng: &mut Rng) -> Vec<Level> {
    let mut levels: Vec<Level> = Vec::new();
    let mut weight = vec![1_u32; graph.node_count()];
    loop {
        let finer = levels.last().map_or(graph, |level| &level.graph);
        let n = finer.node_count();
        if n <= coarsest {
            break;
        }
        let level = merge(finer, &weight, rng);
        let count = level.graph.node_count();
        if count as f64 > shrink * n as f64 {
            break;
        }
        let mut heavier = vec![0; count];
        for (v, &up) in level.parent.iter().enumerate() {
            heavier[up as usize] += weight[v];
        }
        weight = heavier;
        levels.push(level);
    }
    levels
}

/// One round: a matching in random order, each node with its free neighbour of least weight.
fn merge(graph: &Graph, weight: &[u32], rng: &mut Rng) -> Level {
    let n = graph.node_count();
    let mut order: Vec<usize> = (0..n).collect();
    for i in (1..n).rev() {
        order.swap(i, rng.below(i + 1));
    }
    let mut parent = vec![u32::MAX; n];
    let mut count = 0;
    for v in order {
        if parent[v] != u32::MAX {
            continue;
        }
        parent[v] = count;
        let free = graph
            .neighbours(v)
            .iter()
            .map(|&u| u as usize)
            .filter(|&u| parent[u] == u32::MAX)
            .min_by_key(|&u| weight[u]);
        if let Some(u) = free {
            parent[u] = count;
        }
        count += 1;
    }
    let edges = graph
        .edges()
        .into_iter()
        .map(|[a, b]| [parent[a as usize], parent[b as usize]])
        .collect();
    Level {
        graph: Graph::new(&GraphInput::new(count, edges)),
        parent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(n: u32) -> Graph {
        Graph::new(&GraphInput::new(
            n,
            (0..n).map(|v| [v, (v + 1) % n]).collect(),
        ))
    }

    #[test]
    fn a_ring_halves_until_a_handful_of_nodes() {
        let levels = coarsen(&ring(1000), COARSEST, SHRINK, &mut Rng::new(1));
        let counts: Vec<usize> = levels.iter().map(|l| l.graph.node_count()).collect();
        assert!(counts.windows(2).all(|w| w[1] < w[0]), "{counts:?}");
        assert!(*counts.last().unwrap() <= COARSEST, "{counts:?}");
        // Each level's parents name its own nodes
        for level in &levels {
            assert!(
                level
                    .parent
                    .iter()
                    .all(|&up| (up as usize) < level.graph.node_count())
            );
        }
    }

    #[test]
    fn nodes_without_edges_are_not_coarsened() {
        let graph = Graph::new(&GraphInput::new(200, Vec::new()));
        assert_eq!(
            coarsen(&graph, COARSEST, SHRINK, &mut Rng::new(1)),
            Vec::new()
        );
    }

    #[test]
    fn a_small_graph_has_no_levels() {
        assert_eq!(
            coarsen(&ring(8), COARSEST, SHRINK, &mut Rng::new(1)),
            Vec::new()
        );
    }
}
