//! Coarsening that shrinks any graph by a steady factor, for multilevel `kosmeo` (`classic` keeps its matching in
//! [`crate::coarsen`]). Each level folds leaves into their neighbour (the first level only), bundles the nodes without
//! neighbours, and groups the rest by size-constrained label propagation (Meyerhenke, Noellenburg and Schulz, KaDraw).

use crate::coarsen::Level;
use kosmeo_core::rng::Rng;
use kosmeo_core::{Graph, GraphInput};

/// Nodes without neighbours at a level are bundled this many to a node, in index order; `classic`'s component
/// packing places them in the end, so their grouping doesn't shape the layout.
const BUNDLE: u32 = 16;
/// Label propagation rounds per level (KaDraw's few rounds; each is O(n + m)).
const LP_ROUNDS: u32 = 4;
/// A group may weigh at most this many times the level's mean node weight.
const GROUP_CAP: u64 = 4;

/// The most edges a coarse level may keep per target node: coarsening keeps most edges, and the energy engine's
/// crossing work grows with their square (measured 2026-12-10: a 100-node coarse graph of a 1,000-node gnm with
/// 4,000 edges took 35 s, 50 nodes with at most 1,225 edges 2.8 s).
pub const EDGES_PER_TARGET: usize = 3;

/// The levels above `graph`, finest first, until a level has at most `target` nodes and at most
/// [`EDGES_PER_TARGET`] times as many edges, or a level keeps more than `shrink` of the nodes below it (a stall: the
/// last level is then still above the target).
pub fn cluster(graph: &Graph, target: usize, shrink: f64, rng: &mut Rng) -> Vec<Level> {
    let mut levels: Vec<Level> = Vec::new();
    let mut weight = vec![1_u32; graph.node_count()];
    let mut scratch = Scratch::default();
    loop {
        let finer = levels.last().map_or(graph, |level| &level.graph);
        let n = finer.node_count();
        if small_enough(finer, target) {
            break;
        }
        let (parent, count) = group(finer, &weight, levels.is_empty(), rng, &mut scratch);
        if count as f64 > shrink * n as f64 {
            break;
        }
        let mut heavier = vec![0_u32; count];
        for (&up, &w) in parent.iter().zip(&weight) {
            heavier[up as usize] += w;
        }
        let edges = finer
            .edges()
            .into_iter()
            .map(|[a, b]| [parent[a as usize], parent[b as usize]])
            .collect();
        weight = heavier;
        levels.push(Level {
            graph: Graph::new(&GraphInput::new(id(count), edges)),
            parent,
        });
    }
    levels
}

/// Whether `graph` is small enough to stop coarsening at: at most `target` nodes and
/// [`EDGES_PER_TARGET`] edges per target node.
pub fn small_enough(graph: &Graph, target: usize) -> bool {
    graph.node_count() <= target && graph.edge_count() <= EDGES_PER_TARGET * target
}

/// The members of `graph` per node of the coarsest of `levels` (each node of `graph` when there are none).
pub fn weights(graph: &Graph, levels: &[Level]) -> Vec<u32> {
    let mut weight = vec![1_u32; graph.node_count()];
    for level in levels {
        let mut heavier = vec![0_u32; level.graph.node_count()];
        for (&up, &w) in level.parent.iter().zip(&weight) {
            heavier[up as usize] += w;
        }
        weight = heavier;
    }
    weight
}

/// Buffers reused across levels.
#[derive(Default)]
struct Scratch {
    label: Vec<u32>,
    load: Vec<u32>,
    own: Vec<u32>,
    score: Vec<u32>,
    touched: Vec<u32>,
    order: Vec<u32>,
}

/// Where no label is set yet.
const NONE: u32 = u32::MAX;

fn id(v: usize) -> u32 {
    u32::try_from(v).expect("node indices come from a u32 node count")
}

/// One level's grouping: per node its group, numbered in first-seen order, and the number of groups.
fn group(
    graph: &Graph,
    weight: &[u32],
    first: bool,
    rng: &mut Rng,
    scratch: &mut Scratch,
) -> (Vec<u32>, usize) {
    let n = graph.node_count();
    for buffer in [
        &mut scratch.label,
        &mut scratch.load,
        &mut scratch.own,
        &mut scratch.score,
    ] {
        buffer.clear();
        buffer.resize(n, 0);
    }
    scratch.own.copy_from_slice(weight);
    // Leaves fold into their neighbour (a two-node component into its lower node); they leave the propagation
    let mut folded = vec![NONE; if first { n } else { 0 }];
    if first {
        for v in 0..n {
            if let &[u] = graph.neighbours(v) {
                let u = u as usize;
                if graph.degree(u) > 1 || u < v {
                    folded[v] = id(u);
                    scratch.own[u] += weight[v];
                }
            }
        }
    }
    let active = |v: usize| (folded.is_empty() || folded[v] == NONE) && graph.degree(v) > 0;
    // Each active node starts as its own group; the rest are labelled after
    scratch.order.clear();
    for v in 0..n {
        scratch.label[v] = id(v);
        if active(v) {
            scratch.load[v] = scratch.own[v];
            scratch.order.push(id(v));
        }
    }
    let total: u64 = weight.iter().map(|&w| u64::from(w)).sum();
    let cap = u32::try_from((GROUP_CAP * total / n as u64).max(2)).unwrap_or(u32::MAX);
    let order = &mut scratch.order;
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i + 1));
    }
    for _ in 0..LP_ROUNDS {
        let mut moved = false;
        for &v in order.iter() {
            let v = v as usize;
            let here = scratch.label[v];
            for &u in graph.neighbours(v) {
                let u = u as usize;
                if !active(u) {
                    continue;
                }
                let l = scratch.label[u];
                if scratch.score[l as usize] == 0 {
                    scratch.touched.push(l);
                }
                scratch.score[l as usize] += 1;
            }
            let mut best = (scratch.score[here as usize], here);
            for &l in &scratch.touched {
                let score = scratch.score[l as usize];
                let fits = l == here || scratch.load[l as usize] + scratch.own[v] <= cap;
                if fits && (score > best.0 || (score == best.0 && l < best.1)) {
                    best = (score, l);
                }
            }
            for &l in &scratch.touched {
                scratch.score[l as usize] = 0;
            }
            scratch.touched.clear();
            if best.1 != here {
                scratch.load[here as usize] -= scratch.own[v];
                scratch.load[best.1 as usize] += scratch.own[v];
                scratch.label[v] = best.1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    // Leaves take their neighbour's group; nodes without neighbours are bundled in index order
    let mut bundle = (NONE, 0_u32);
    for v in 0..n {
        if !folded.is_empty() && folded[v] != NONE {
            scratch.label[v] = scratch.label[folded[v] as usize];
        } else if graph.degree(v) == 0 {
            if bundle.1 == BUNDLE || bundle.0 == NONE {
                bundle = (id(v), 0);
            }
            scratch.label[v] = bundle.0;
            bundle.1 += 1;
        }
    }
    // Renumber in first-seen order
    let mut number = vec![NONE; n];
    let mut count = 0_u32;
    let parent = scratch
        .label
        .iter()
        .map(|&l| {
            if number[l as usize] == NONE {
                number[l as usize] = count;
                count += 1;
            }
            number[l as usize]
        })
        .collect();
    (parent, count as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TARGET: usize = 300;
    const SHRINK: f64 = 0.75;

    fn graph(n: u32, edges: Vec<[u32; 2]>) -> Graph {
        Graph::new(&GraphInput::new(n, edges))
    }

    fn levels_of(graph: &Graph) -> Vec<Level> {
        cluster(graph, TARGET, SHRINK, &mut Rng::new(7))
    }

    fn last(graph: &Graph, levels: &[Level]) -> usize {
        levels
            .last()
            .map_or(graph.node_count(), |l| l.graph.node_count())
    }

    /// Every level keeps at most `SHRINK` of the one below, and its parents name its own nodes, each with a member.
    fn well_formed(graph: &Graph, levels: &[Level]) {
        let mut finer = graph.node_count();
        for level in levels {
            let n = level.graph.node_count();
            assert_eq!(level.parent.len(), finer);
            assert!(n as f64 <= SHRINK * finer as f64, "{n} of {finer}");
            let mut has = vec![false; n];
            for &up in &level.parent {
                has[up as usize] = true;
            }
            assert!(has.iter().all(|&h| h));
            finer = n;
        }
    }

    #[test]
    fn a_star_folds_into_one_node() {
        let star = graph(20_001, (1..20_001).map(|v| [0, v]).collect());
        let levels = levels_of(&star);
        assert_eq!(last(&star, &levels), 1);
        assert!(levels.len() <= 2, "{}", levels.len());
        well_formed(&star, &levels);
    }

    #[test]
    fn isolated_nodes_are_bundled() {
        let none = graph(20_000, Vec::new());
        let levels = levels_of(&none);
        assert!(last(&none, &levels) <= TARGET);
        assert!(levels.len() <= 4, "{}", levels.len());
        well_formed(&none, &levels);
    }

    #[test]
    fn a_path_reaches_the_target() {
        let path = graph(9_001, (0..9_000).map(|v| [v, v + 1]).collect());
        let levels = levels_of(&path);
        assert!(last(&path, &levels) <= TARGET);
        well_formed(&path, &levels);
    }

    #[test]
    fn small_components_reach_the_target() {
        let triangles = graph(
            6_000,
            (0..2_000)
                .flat_map(|t| {
                    let v = 3 * t;
                    [[v, v + 1], [v + 1, v + 2], [v + 2, v]]
                })
                .collect(),
        );
        let levels = levels_of(&triangles);
        assert!(last(&triangles, &levels) <= TARGET);
        well_formed(&triangles, &levels);
    }

    #[test]
    fn the_ladder_graphs_reach_the_target() {
        let random = graph(9_001, kosmeo_test_graphs::gnm(9_001, 36_000));
        let clustered = graph(9_001, kosmeo_test_graphs::clustered(9_001, 36_000).edges);
        for g in [random, clustered] {
            let levels = levels_of(&g);
            assert!(last(&g, &levels) <= TARGET, "{}", last(&g, &levels));
            well_formed(&g, &levels);
        }
    }

    #[test]
    fn a_dense_graph_coarsens_until_its_edges_fit() {
        // 300 nodes, 6,000 edges: at the node target already, far past its edges
        let g = graph(300, kosmeo_test_graphs::gnm(300, 6_000));
        let levels = levels_of(&g);
        let top = levels.last().map_or(&g, |l| &l.graph);
        assert!(
            top.edge_count() <= EDGES_PER_TARGET * TARGET,
            "{} edges",
            top.edge_count()
        );
    }

    #[test]
    fn a_small_graph_has_no_levels() {
        let ring = graph(200, (0..200).map(|v| [v, (v + 1) % 200]).collect());
        assert_eq!(levels_of(&ring), Vec::new());
    }

    #[test]
    fn the_same_seed_gives_the_same_levels() {
        let g = graph(3_000, kosmeo_test_graphs::gnm(3_000, 9_000));
        assert_eq!(levels_of(&g), levels_of(&g));
    }

    #[test]
    fn weights_count_every_node() {
        let g = graph(3_000, kosmeo_test_graphs::gnm(3_000, 9_000));
        let levels = levels_of(&g);
        let members = weights(&g, &levels);
        assert_eq!(members.len(), last(&g, &levels));
        assert_eq!(members.iter().sum::<u32>(), 3_000);
    }
}
