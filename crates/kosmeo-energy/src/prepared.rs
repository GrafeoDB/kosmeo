//! The graph prepared for the energy: distinct edges, hop distances, importance, siblings and the natural count of
//! every term (design section 4.2), all computed once per layout.

use kosmeo_core::boxes::Boxes;
use kosmeo_core::math;
use kosmeo_core::options::Tuning;
use kosmeo_core::pairs::{EXACT_BELOW, Pairs};
use kosmeo_core::{Graph, GraphInput};

/// The natural count of each term group (design section 4.2), each at least 1 so an empty term stays 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Norm {
    /// Nodes: `node`, `node_edge`, `label`, `angle`, `fan`, `stability`, `shape`.
    pub nodes: f64,
    /// Distinct edges: `cross`, `cross_angle`, `edge_edge`, `length`.
    pub edges: f64,
    /// Pairs joined by a path: `stress`.
    pub pairs: f64,
    /// All node pairs: `repel`.
    pub all_pairs: f64,
    /// The sum of the sibling similarities: `sibling`.
    pub sibling: f64,
    /// The sum of importance: `centre`.
    pub importance: f64,
}

/// The graph as the energy reads it.
#[derive(Debug, Clone)]
pub struct Prepared {
    /// The adjacency.
    pub graph: Graph,
    /// Every distinct undirected edge once, `[low, high]`.
    pub edges: Vec<[u32; 2]>,
    /// Per node, the indices into `edges` of the edges it touches.
    pub incident: Vec<Vec<u32>>,
    /// The pairs stress compares: every pair below the exact limit, edges and pivots above it.
    pub pairs: Pairs,
    /// PageRank over the top node's, to the fourth power: 1 for the main node, falling off fast.
    pub importance: Vec<f64>,
    /// Per node, `(other, similarity)` for every node sharing a (neighbour, edge type) pair, in index order.
    pub siblings: Vec<Vec<(u32, f64)>>,
    /// The natural counts.
    pub norm: Norm,
    /// Node and caption boxes.
    pub boxes: Boxes,
    /// The engine constants the run reads (`LayoutOptions::tuning`).
    pub tuning: Tuning,
}

impl Prepared {
    /// Prepares a checked input (see `GraphInput::check`).
    pub fn new(input: &GraphInput) -> Self {
        Self::exact_below(input, EXACT_BELOW, &Tuning::DEFAULT)
    }

    /// [`Prepared::new`] keeping every pair below `exact_below` nodes, edges and `tuning.pivots` pivots from there up,
    /// with `tuning`'s constants.
    pub fn exact_below(input: &GraphInput, exact_below: usize, tuning: &Tuning) -> Self {
        let graph = Graph::new(input);
        let n = graph.node_count();
        let edges = graph.edges();
        let mut incident = vec![Vec::new(); n];
        for (e, &[a, b]) in (0_u32..).zip(&edges) {
            incident[a as usize].push(e);
            incident[b as usize].push(e);
        }
        let pairs = Pairs::exact_below(&graph, exact_below, tuning.pivots as usize);
        let importance = importance(&graph, edges.len());
        let siblings = siblings(&graph, input);
        let joined = pairs.count(&graph);
        let count = |value: f64| value.max(1.0);
        let norm = Norm {
            nodes: count(n as f64),
            edges: count(edges.len() as f64),
            pairs: count(joined as f64),
            all_pairs: count(n as f64 * n.saturating_sub(1) as f64 / 2.0),
            sibling: count(siblings.iter().flatten().map(|&(_, j)| j).sum::<f64>() / 2.0),
            importance: count(importance.iter().sum()),
        };
        Self {
            boxes: Boxes::new(input, tuning),
            tuning: *tuning,
            graph,
            edges,
            incident,
            pairs,
            importance,
            siblings,
            norm,
        }
    }

    /// The number of nodes.
    pub fn n(&self) -> usize {
        self.graph.node_count()
    }
}

/// PageRank as networkx computes it (damping 0.85, uniform start, dangling mass spread evenly, at most 100 iterations,
/// stopping once the summed change is below `n * 1e-6`), divided by its maximum and raised to the fourth power. A graph
/// without edges gets 1 everywhere, as the lab.
fn importance(graph: &Graph, edge_count: usize) -> Vec<f64> {
    if edge_count == 0 {
        return vec![1.0; graph.node_count()];
    }
    let rank = graph.pagerank();
    let top = rank.iter().copied().fold(0.0, f64::max);
    rank.iter().map(|r| math::powi(r / top, 4)).collect()
}

/// Groups of up to this many nodes sharing a neighbour keep every pair as siblings.
pub const SIBLING_GROUP: usize = 64;
/// In a larger group, each node is a sibling of this many members either side of it, in index order.
pub const SIBLING_WINDOW: usize = 16;

/// Beside each of a node's neighbours the type of the edge there, the last one's of parallel edges; empty without edge
/// types.
fn edge_types(graph: &Graph, input: &GraphInput) -> Vec<Vec<u32>> {
    let Some(given) = &input.edge_type else {
        return Vec::new();
    };
    let mut types: Vec<Vec<u32>> = (0..graph.node_count())
        .map(|v| vec![0; graph.degree(v)])
        .collect();
    for (&[a, b], &kind) in input.edges.iter().zip(given).filter(|([a, b], _)| a != b) {
        for [a, b] in [[a, b], [b, a]] {
            let slot = graph.neighbours(a as usize).partition_point(|&u| u < b);
            types[a as usize][slot] = kind;
        }
    }
    types
}

/// How many neighbours `a` and `b` both have by the same edge type: the fewer looked up among the more, so a hub costs
/// its siblings little.
fn shared(graph: &Graph, types: &[Vec<u32>], a: usize, b: usize) -> usize {
    let (a, b) = if graph.degree(a) < graph.degree(b) {
        (a, b)
    } else {
        (b, a)
    };
    let more = graph.neighbours(b);
    let both = |&(i, u): &(usize, &u32)| {
        let at = more.partition_point(|v| v < u);
        more.get(at) == Some(u) && (types.is_empty() || types[a][i] == types[b][at])
    };
    graph.neighbours(a).iter().enumerate().filter(both).count()
}

/// A list per node with room for each of its `pairs`: grown as they come, the lists would take up to twice as much.
fn room_for(n: usize, pairs: &[[u32; 2]]) -> Vec<Vec<(u32, f64)>> {
    let mut counts = vec![0; n];
    for &end in pairs.iter().flatten() {
        counts[end as usize] += 1;
    }
    counts.into_iter().map(Vec::with_capacity).collect()
}

/// Per node, the nodes it shares (neighbour, edge type) pairs with, and how much: the Jaccard similarity of their
/// sets. Without edge types every edge has type 0; with parallel edges of different types, the last one counts, as
/// in the lab.
fn siblings(graph: &Graph, input: &GraphInput) -> Vec<Vec<(u32, f64)>> {
    let n = graph.node_count();
    let types = edge_types(graph, input);
    // Nodes that reach one neighbour by one edge type form a group; only pairs inside a group can share anything
    let mut pairs = Vec::new();
    let mut members: Vec<[u32; 2]> = Vec::new();
    for hub in 0..n {
        members.clear();
        members.extend(
            graph
                .neighbours(hub)
                .iter()
                .enumerate()
                .map(|(i, &v)| [types.get(hub).map_or(0, |types| types[i]), v]),
        );
        kosmeo_core::sort::pairs(&mut members);
        for members in members.chunk_by(|a, b| a[0] == b[0]) {
            let k = members.len();
            if k <= SIBLING_GROUP {
                for (i, a) in members.iter().enumerate() {
                    pairs.extend(members[i + 1..].iter().map(|b| [a[1], b[1]]));
                }
            } else {
                // shortcut: a large group pairs each member with its window of neighbours in index order, so siblings
                // stay linear in the edges; a group-centroid term would be exact at any size (the scale work)
                for (i, a) in members.iter().enumerate() {
                    for step in 1..=SIBLING_WINDOW {
                        let b = members[(i + step) % k];
                        pairs.push([a[1].min(b[1]), a[1].max(b[1])]);
                    }
                }
            }
        }
    }
    kosmeo_core::sort::pairs(&mut pairs);
    pairs.dedup();
    let mut siblings = room_for(n, &pairs);
    for [a, b] in pairs {
        let shared = shared(graph, &types, a as usize, b as usize);
        let all = graph.degree(a as usize) + graph.degree(b as usize) - shared;
        let alike = shared as f64 / all as f64;
        siblings[a as usize].push((b, alike));
        siblings[b as usize].push((a, alike));
    }
    // The pairs come in order, lower end first, so each list is in order too
    debug_assert!(
        siblings
            .iter()
            .all(|list| list.is_sorted_by_key(|&(u, _)| u))
    );
    siblings
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use kosmeo_core::GraphInput;

    use super::*;
    use crate::fixture;

    #[test]
    fn hops_across_components_are_unreachable() {
        let prepared = Prepared::new(&GraphInput::new(4, vec![[0, 1], [2, 3]]));
        let mut found = Vec::new();
        prepared
            .pairs
            .each(&prepared.graph, 0, |u, hop| found.push((u, hop)));
        assert_eq!(found, vec![(1, 1.0)]);
    }

    #[test]
    fn every_pair_is_kept_below_exact_below_only() {
        let input = GraphInput::new(4, vec![[0, 1], [1, 2], [2, 3]]);
        assert!(matches!(Prepared::new(&input).pairs, Pairs::All { .. }));
        assert!(matches!(
            Prepared::exact_below(&input, 4, &Tuning::DEFAULT).pairs,
            Pairs::Pivots { .. }
        ));
        assert!(matches!(
            Prepared::exact_below(&input, 5, &Tuning::DEFAULT).pairs,
            Pairs::All { .. }
        ));
    }

    #[test]
    fn importance_of_a_star_peaks_at_the_centre() {
        let prepared = Prepared::new(&GraphInput::new(4, vec![[0, 1], [0, 2], [0, 3]]));
        assert!((prepared.importance[0] - 1.0).abs() < 1e-12);
        assert!(prepared.importance[1] < 1.0);
        assert!((prepared.importance[1] - prepared.importance[3]).abs() < 1e-12);
    }

    #[test]
    fn siblings_share_neighbours_by_edge_type() {
        let input = GraphInput {
            edge_type: Some(vec![0, 0, 1]),
            ..GraphInput::new(4, vec![[0, 1], [0, 2], [0, 3]])
        };
        let prepared = Prepared::new(&input);
        // 1 and 2 reach 0 by type 0: alike; 3 reaches 0 by type 1: not their sibling
        assert_eq!(prepared.siblings[1], vec![(2, 1.0)]);
        assert_eq!(prepared.siblings[3], Vec::new());
    }

    /// Siblings as they were first built: every node pair compared. The reference for groups up to the limit.
    fn every_pair(graph: &Graph, input: &GraphInput) -> Vec<Vec<(u32, f64)>> {
        let mut kind = BTreeMap::new();
        for (e, &[a, b]) in input.edges.iter().enumerate() {
            kind.insert(
                (a.min(b), a.max(b)),
                input.edge_type.as_ref().map_or(0, |t| t[e]),
            );
        }
        let n = graph.node_count();
        let signature: Vec<BTreeSet<(u32, u32)>> = (0..n)
            .map(|v| {
                let low = u32::try_from(v).unwrap();
                graph
                    .neighbours(v)
                    .iter()
                    .map(|&u| (u, kind[&(low.min(u), low.max(u))]))
                    .collect()
            })
            .collect();
        (0..n)
            .map(|v| {
                (0..n)
                    .filter(|&u| u != v)
                    .filter_map(|u| {
                        let shared = signature[v].intersection(&signature[u]).count();
                        (shared > 0).then(|| {
                            let union = signature[v].union(&signature[u]).count();
                            (u32::try_from(u).unwrap(), shared as f64 / union as f64)
                        })
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn siblings_equal_comparing_every_pair_below_the_group_limit() {
        let mut rng = kosmeo_core::rng::Rng::new(11);
        for (n, m) in [(60, 90), (120, 400), (40, 300)] {
            let edges = (0..m)
                .map(|_| [rng.below(n), rng.below(n)].map(|x| u32::try_from(x).unwrap()))
                .collect();
            let input = GraphInput {
                edge_type: Some((0..m).map(|_| u32::from(rng.next_f64() < 0.3)).collect()),
                ..GraphInput::new(u32::try_from(n).unwrap(), edges)
            };
            let graph = Graph::new(&input);
            assert_eq!(
                siblings(&graph, &input),
                every_pair(&graph, &input),
                "n {n}, m {m}"
            );
        }
    }

    #[test]
    fn a_large_star_keeps_siblings_per_node_bounded_and_symmetric() {
        let leaves = 1000;
        let input = GraphInput::new(leaves + 1, (1..=leaves).map(|v| [0, v]).collect());
        let graph = Graph::new(&input);
        let found = siblings(&graph, &input);
        for (v, list) in found.iter().enumerate().skip(1) {
            assert!(
                list.len() <= 2 * SIBLING_WINDOW,
                "leaf {v} has {}",
                list.len()
            );
            for &(u, _) in list {
                assert!(
                    found[u as usize].iter().any(|&(w, _)| w as usize == v),
                    "{v} and {u}"
                );
            }
        }
    }

    #[test]
    fn norm_counts_and_importance_match_the_lab_on_the_sample() {
        let sample = fixture::sample();
        let prepared = Prepared::new(&sample.input);
        let norm = &prepared.norm;
        let got = [
            norm.nodes,
            norm.edges,
            norm.pairs,
            norm.all_pairs,
            norm.sibling,
            norm.importance,
        ];
        for (got, want) in got.iter().zip(sample.norm) {
            assert!(
                (got - want).abs() < 1e-6 * want.max(1.0),
                "{got} against {want}"
            );
        }
        for (got, want) in prepared.importance.iter().zip(&sample.importance) {
            assert!((got - want).abs() < 1e-6, "{got} against {want}");
        }
    }

    #[test]
    fn a_graph_without_edges_has_importance_one_everywhere() {
        let prepared = Prepared::new(&GraphInput::new(3, vec![]));
        assert_eq!(prepared.importance, vec![1.0; 3]);
        assert_eq!(prepared.norm.edges, 1.0);
    }
}
