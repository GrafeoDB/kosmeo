//! The three trees (design section 10): a tree's layers are its depths. This module finds each component's root and
//! its spanning tree; [`tidy`] places it.

pub mod balloon;
pub mod radial;
pub mod stack;
pub mod tidy;

use std::collections::VecDeque;

use kosmeo_core::{Graph, GraphInput};

/// A forest over the input: per component its root, and per node its children in the spanning tree and its depth.
#[derive(Debug, Clone, PartialEq)]
pub struct Forest {
    /// The components, the largest first, ties by lowest node, each with its root.
    pub parts: Vec<(Vec<usize>, usize)>,
    /// Per node, its children, in the order they were reached.
    pub children: Vec<Vec<u32>>,
    /// Per node, its depth below its component's root.
    pub depth: Vec<u32>,
}

/// The root of one component (design 6.4): `main` if it lies in the component; otherwise the one source (no edge
/// pointing into it) when exactly one reaches the whole component along the edges' direction; otherwise the node of
/// highest `rank`, the lowest index on a tie.
pub fn root_of(
    part: &[usize],
    out: &[Vec<u32>],
    into: &[u32],
    rank: &[f64],
    main: Option<usize>,
) -> usize {
    if let Some(main) = main.filter(|m| part.binary_search(m).is_ok()) {
        return main;
    }
    let mut sources = part.iter().copied().filter(|&v| into[v] == 0);
    if let (Some(source), None) = (sources.next(), sources.next()) {
        // Does it reach the whole component along the edges?
        let mut seen = vec![false; out.len()];
        seen[source] = true;
        let mut queue = VecDeque::from([source]);
        let mut reached = 1;
        while let Some(v) = queue.pop_front() {
            for &u in &out[v] {
                let u = u as usize;
                if !seen[u] {
                    seen[u] = true;
                    reached += 1;
                    queue.push_back(u);
                }
            }
        }
        if reached == part.len() {
            return source;
        }
    }
    part.iter().copied().fold(
        part[0],
        |best, v| if rank[v] > rank[best] { v } else { best },
    )
}

/// The spanning forest: per component its root ([`root_of`]), then a breadth-first tree from it over the undirected
/// graph (fewest hops, the lowest index first), so a node's children come in index order.
///
/// # Panics
///
/// Never in practice: node indices come from a `u32` node count.
pub fn forest(input: &GraphInput, graph: &Graph, main: Option<usize>) -> Forest {
    let n = graph.node_count();
    // The edges' direction, for the sources: self-loops ignored
    let mut out = vec![Vec::new(); n];
    let mut into = vec![0_u32; n];
    for &[a, b] in &input.edges {
        if a != b {
            out[a as usize].push(b);
            into[b as usize] += 1;
        }
    }
    let rank = graph.pagerank();
    let mut parts = Vec::new();
    let mut children = vec![Vec::new(); n];
    let mut depth = vec![0_u32; n];
    let mut seen = vec![false; n];
    for part in graph.components() {
        let root = root_of(&part, &out, &into, &rank, main);
        seen[root] = true;
        let mut queue = VecDeque::from([root]);
        while let Some(v) = queue.pop_front() {
            for &u in graph.neighbours(v) {
                let u = u as usize;
                if !seen[u] {
                    seen[u] = true;
                    depth[u] = depth[v] + 1;
                    children[v].push(u32::try_from(u).expect("node counts fit in u32"));
                    queue.push_back(u);
                }
            }
        }
        parts.push((part, root));
    }
    Forest {
        parts,
        children,
        depth,
    }
}
