//! Writes the benchmark's graphs: `graphs EXAMPLES OUT NAME...`. A name is `{family}-{nodes}` for a generated graph
//! (`gnm`, `clustered`, `communities`, `mesh`, `dense`, `bipartite`, `disconnected`, `tree`, `dag`) or an example's
//! folder name. Every library gets the same simple graph: no loops, no edge twice. A graph with groups (`communities`,
//! and an example's node types) keeps them. The random families are cut to their largest component, so a library
//! without a rule for loose components isn't judged on how far they drift; `disconnected` is there to judge that.

use kosmeo_bench::write_graph;
use kosmeo_core::rng::Rng;
use kosmeo_core::{Graph, GraphInput};
use kosmeo_test_graphs::{clustered, communities, dag, deep_tree, gnm, seed};
use std::collections::HashSet;

/// Edges per node of the random families, as in docs/test-graphs.md.
const DEGREE: u32 = 4;
/// Edges per node of `dense`, as in the dense case of docs/test-graphs.md.
const DENSE_DEGREE: u32 = 25;
/// Edges per node of `disconnected`: one large part, and many small ones and single nodes beside it.
const LOOSE_DEGREE: u32 = 1;

fn mesh(nodes: u32) -> (u32, Vec<[u32; 2]>) {
    let side = nodes.isqrt();
    let mut edges = Vec::new();
    for v in 0..side * side {
        if v % side + 1 < side {
            edges.push([v, v + 1]);
        }
        if v + side < side * side {
            edges.push([v, v + side]);
        }
    }
    (side * side, edges)
}

/// Draws a bipartite graph of distinct edges: a quarter of the nodes on one side, the rest on the other.
fn bipartite(nodes: u32, edges: u32) -> Vec<[u32; 2]> {
    let side = nodes / 4;
    let pairs = u64::from(side) * u64::from(nodes - side);
    assert!(
        u64::from(edges) <= pairs,
        "{nodes} nodes hold at most {pairs} edges between the sides"
    );
    let mut rng = Rng::new(u64::from(seed(nodes, edges)));
    let mut below = |n: u32| u32::try_from(rng.below(n as usize)).expect("below a u32 node count");
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    while out.len() < edges as usize {
        let edge = [below(side), side + below(nodes - side)];
        if seen.insert(edge) {
            out.push(edge);
        }
    }
    out
}

fn simple(edges: Vec<[u32; 2]>) -> Vec<[u32; 2]> {
    let mut seen = HashSet::new();
    edges
        .into_iter()
        .filter(|&[a, b]| a != b && seen.insert([a.min(b), a.max(b)]))
        .collect()
}

/// Cuts a graph to its largest component: how many nodes it keeps, its edges, and which nodes those are.
fn largest_component(nodes: u32, edges: &[[u32; 2]]) -> (u32, Vec<[u32; 2]>, Vec<usize>) {
    let graph = Graph::new(&GraphInput::new(nodes, edges.to_vec()));
    // The largest comes first
    let kept = graph.components().swap_remove(0);
    let mut index = vec![None; nodes as usize];
    for (v, i) in kept.iter().zip(0_u32..) {
        index[*v] = Some(i);
    }
    let edges = edges
        .iter()
        .filter_map(|&[a, b]| Some([index[a as usize]?, index[b as usize]?]))
        .collect();
    let count = u32::try_from(kept.len()).expect("fits in u32");
    (count, edges, kept)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [examples, out, names @ ..] = args.as_slice() else {
        panic!("graphs EXAMPLES OUT NAME...");
    };
    for name in names {
        let generated = name
            .rsplit_once('-')
            .and_then(|(family, n)| Some((family, n.parse::<u32>().ok()?)));
        let whole = |(nodes, edges): (u32, Vec<[u32; 2]>)| (nodes, simple(edges), None);
        let connected = |nodes, edges| {
            let (nodes, edges, _) = largest_component(nodes, &simple(edges));
            (nodes, edges, None)
        };
        let (nodes, edges, groups) = match generated {
            Some(("gnm", n)) => connected(n, gnm(n, n * DEGREE)),
            Some(("clustered", n)) => connected(n, clustered(n, n * DEGREE).edges),
            Some(("dense", n)) => connected(n, gnm(n, n * DENSE_DEGREE)),
            Some(("bipartite", n)) => connected(n, bipartite(n, n * DEGREE)),
            Some(("disconnected", n)) => whole((n, gnm(n, n * LOOSE_DEGREE))),
            Some(("communities", n)) => {
                let (edges, groups) = communities(n, n * DEGREE);
                let (nodes, edges, kept) = largest_component(n, &simple(edges));
                (
                    nodes,
                    edges,
                    Some(kept.iter().map(|&v| groups[v]).collect()),
                )
            }
            Some(("mesh", n)) => whole(mesh(n)),
            Some(("tree", n)) => whole((n, deep_tree(n))),
            Some(("dag", n)) => whole((n, dag(n))),
            _ => {
                let path = format!("{examples}/{name}/graph.json");
                let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
                let graph: serde_json::Value =
                    serde_json::from_str(&text).expect("an example is JSON");
                let types: Vec<u32> =
                    serde_json::from_value(graph["nodeType"].clone()).expect("nodeType");
                let ends: Vec<u32> = serde_json::from_value(graph["edges"].clone()).expect("edges");
                let nodes = u32::try_from(types.len()).expect("fits in u32");
                (nodes, simple(ends.as_chunks().0.to_vec()), Some(types))
            }
        };
        write_graph(
            &format!("{out}/{name}.json"),
            nodes,
            &edges,
            groups.as_deref(),
        );
        println!("{name} {nodes} {}", edges.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bipartite_graph_has_no_edge_within_a_side() {
        let edges = bipartite(100, 400);

        assert_eq!(edges.len(), 400);
        assert!(edges.iter().all(|&[a, b]| a < 25 && (25..100).contains(&b)));
    }
}
