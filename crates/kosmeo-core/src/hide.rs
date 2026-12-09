//! The pure parts of the 2.5D mode (design section 8): which nodes and edges a type hides, the auto score and choice,
//! where hidden nodes sit and the derived edges through them. The facade's wrapper engine runs them around any engine.

use std::collections::{BTreeMap, BTreeSet};

use crate::geometry::Point;
use crate::graph::Graph;
use crate::input::GraphInput;
use crate::output::HiddenType;

/// The most types `auto` scores, node and edge types together (one bit each in the scoring pass).
pub const MAX_CANDIDATES: usize = 32;
/// The opacity of a node on the hidden layer.
pub const HIDDEN_OPACITY: f32 = 0.25;
/// Each drawn segment once, as the measures count it: the input's edges as unordered pairs, loops left out, with the
/// input edges drawn on each.
struct Segments {
    pairs: Vec<[u32; 2]>,
    /// The input edges of pair `i` are `members[starts[i]..starts[i + 1]]`.
    starts: Vec<usize>,
    members: Vec<usize>,
}

impl Segments {
    fn new(input: &GraphInput) -> Self {
        let key = |e: usize| {
            let [a, b] = input.edges[e];
            [a.min(b), a.max(b)]
        };
        let mut members: Vec<usize> = (0..input.edges.len())
            .filter(|&e| input.edges[e][0] != input.edges[e][1])
            .collect();
        members.sort_by_key(|&e| (key(e), e));
        let (mut pairs, mut starts) = (Vec::new(), Vec::new());
        for (i, &e) in members.iter().enumerate() {
            if pairs.last() != Some(&key(e)) {
                pairs.push(key(e));
                starts.push(i);
            }
        }
        starts.push(members.len());
        Self {
            pairs,
            starts,
            members,
        }
    }

    fn members(&self, i: usize) -> &[usize] {
        &self.members[self.starts[i]..self.starts[i + 1]]
    }

    /// Whether hiding `kind` removes segment `i`: a node type at either end, or an edge type on every edge drawn there.
    fn hidden_by(&self, input: &GraphInput, kind: &HiddenType, i: usize) -> bool {
        if kind.node {
            let types = input.node_type.as_deref().unwrap_or_default();
            self.pairs[i]
                .iter()
                .any(|&v| types.get(v as usize) == Some(&kind.type_index))
        } else {
            let types = input.edge_type.as_deref().unwrap_or_default();
            self.members(i)
                .iter()
                .all(|&e| types.get(e) == Some(&kind.type_index))
        }
    }
}

/// The node and edge types `auto` scores, score 0, in their kind and index order: every type present, each marked
/// eligible when hiding it leaves at least half the nodes and half the edges visible and at least one edge (Steven,
/// 2026-12-01: a graph's only edge type is never hidden). Above [`MAX_CANDIDATES`] the types hiding the most segments
/// are kept (ties: node types first, then by index).
pub fn candidates(input: &GraphInput) -> Vec<HiddenType> {
    candidates_within(input, 0.5, 0.5)
}

/// The edges each type would hide, by type index: an edge type its own, a node type every edge at one of its nodes
/// (node types, edge types).
fn taken(input: &GraphInput) -> (BTreeMap<u32, usize>, BTreeMap<u32, usize>) {
    let node_types = input.node_type.as_deref();
    let edge_types = input.edge_type.as_deref();
    let mut by_node: BTreeMap<u32, usize> = BTreeMap::new();
    let mut by_edge: BTreeMap<u32, usize> = BTreeMap::new();
    for (e, &[a, b]) in input.edges.iter().enumerate() {
        if let Some(types) = edge_types {
            *by_edge.entry(types[e]).or_default() += 1;
        }
        if let Some(types) = node_types {
            let (ta, tb) = (types[a as usize], types[b as usize]);
            *by_node.entry(ta).or_default() += 1;
            if tb != ta {
                *by_node.entry(tb).or_default() += 1;
            }
        }
    }
    (by_node, by_edge)
}

/// Each of `kinds` with its cost as `score`: the nodes and edges it takes out of the layout, as a share of the
/// graph's nodes plus edges (Steven, 2026-12-09: 2.5D hides the type that costs the layout the most). Counted from
/// the graph, so no layout is needed. Returned best first: the highest score, then the fewest hidden nodes, then
/// node types first, then by index.
pub fn cost(input: &GraphInput, kinds: &[HiddenType]) -> Vec<HiddenType> {
    let (by_node, by_edge) = taken(input);
    let whole = (input.node_count as usize + input.edges.len()).max(1);
    let mut costed: Vec<HiddenType> = kinds
        .iter()
        .map(|kind| {
            let edges = if kind.node { &by_node } else { &by_edge };
            let out =
                kind.hidden_nodes as usize + edges.get(&kind.type_index).copied().unwrap_or(0);
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_precision_loss,
                reason = "a ratio of counts, reported in f32"
            )]
            let score = (out as f64 / whole as f64) as f32;
            HiddenType { score, ..*kind }
        })
        .collect();
    costed.sort_by(|x, y| {
        y.score
            .total_cmp(&x.score)
            .then(x.hidden_nodes.cmp(&y.hidden_nodes))
            .then(y.node.cmp(&x.node))
            .then(x.type_index.cmp(&y.type_index))
    });
    costed
}

/// [`candidates`] with the shares of nodes and edges a type may hide and still be eligible (the options
/// `most_hidden_nodes` and `most_hidden_edges`).
pub fn candidates_within(input: &GraphInput, most_nodes: f64, most_edges: f64) -> Vec<HiddenType> {
    let n = input.node_count as usize;
    let m = input.edges.len();
    let (by_node, by_edge) = taken(input);
    #[allow(clippy::cast_precision_loss, reason = "counts compared with shares")]
    let eligible = |nodes: usize, edges: usize| {
        nodes as f64 <= most_nodes * n as f64 && edges as f64 <= most_edges * m as f64 && edges < m
    };
    let mut nodes: BTreeMap<u32, u32> = BTreeMap::new();
    for &t in input.node_type.as_deref().unwrap_or_default() {
        *nodes.entry(t).or_default() += 1;
    }
    let edges: BTreeSet<u32> = input
        .edge_type
        .as_deref()
        .unwrap_or_default()
        .iter()
        .copied()
        .collect();
    let mut all: Vec<HiddenType> = nodes
        .into_iter()
        .map(|(type_index, hidden_nodes)| HiddenType {
            node: true,
            type_index,
            score: 0.0,
            hidden_nodes,
            eligible: eligible(
                hidden_nodes as usize,
                by_node.get(&type_index).copied().unwrap_or(0),
            ),
        })
        .chain(edges.into_iter().map(|type_index| HiddenType {
            node: false,
            type_index,
            score: 0.0,
            hidden_nodes: 0,
            eligible: eligible(0, by_edge.get(&type_index).copied().unwrap_or(0)),
        }))
        .collect();
    if all.len() > MAX_CANDIDATES {
        let segments = Segments::new(input);
        let hides = |kind: &HiddenType| {
            (0..segments.pairs.len())
                .filter(|&i| segments.hidden_by(input, kind, i))
                .count()
        };
        // shortcut: one pass per type to rank them; a single pass over the segments if types run into the hundreds
        let mut ranked: Vec<(usize, HiddenType)> = all.iter().map(|k| (hides(k), *k)).collect();
        ranked.sort_by_key(|&(hidden, k)| (std::cmp::Reverse(hidden), !k.node, k.type_index));
        all = ranked
            .into_iter()
            .take(MAX_CANDIDATES)
            .map(|(_, k)| k)
            .collect();
        all.sort_by_key(|k| (!k.node, k.type_index));
    }
    all
}

/// The type `auto` hides from a list [`cost`] ordered: the best eligible one with a score above 0; `None` hides
/// nothing.
pub fn choose(scored: &[HiddenType]) -> Option<HiddenType> {
    scored
        .iter()
        .find(|kind| kind.eligible && kind.score > 0.0)
        .copied()
}

/// Per node and per edge, whether hiding node type `node` and edge type `edge` hides it: a node of the type, an edge
/// of the type, and every edge at a hidden node.
pub fn hides(input: &GraphInput, node: Option<u32>, edge: Option<u32>) -> (Vec<bool>, Vec<bool>) {
    let n = input.node_count as usize;
    let hidden_node: Vec<bool> = match (node, input.node_type.as_deref()) {
        (Some(t), Some(types)) => types.iter().map(|&x| x == t).collect(),
        _ => vec![false; n],
    };
    let edge_types = input.edge_type.as_deref();
    let hidden_edge = input
        .edges
        .iter()
        .enumerate()
        .map(|(e, &[a, b])| {
            hidden_node[a as usize]
                || hidden_node[b as usize]
                || edge.is_some_and(|t| edge_types.is_some_and(|types| types[e] == t))
        })
        .collect();
    (hidden_node, hidden_edge)
}

/// Places each hidden node at the centre of its visible neighbours. One without visible neighbours keeps its
/// `previous` position; failing that, it goes to the centre of its neighbours placed in an earlier round (rounds
/// outward from the placed nodes, as a breadth-first search, so the cost stays linear), and the rest to the centre of
/// the visible nodes (the origin when none is visible). Visible nodes' positions in `p` are read, never written.
pub fn place(p: &mut [Point], graph: &Graph, hidden: &[bool], previous: Option<&[Point]>) {
    let centre = |p: &[Point], nodes: &mut dyn Iterator<Item = usize>| {
        let (mut sum, mut count) = ([0.0; 2], 0.0);
        for v in nodes {
            sum = [sum[0] + p[v][0], sum[1] + p[v][1]];
            count += 1.0;
        }
        (count > 0.0).then(|| [sum[0] / count, sum[1] / count])
    };
    let mut done = vec![true; p.len()];
    for v in (0..p.len()).filter(|&v| hidden[v]) {
        let near = graph
            .neighbours(v)
            .iter()
            .map(|&u| u as usize)
            .filter(|&u| !hidden[u]);
        let kept = previous
            .map(|q| q[v])
            .filter(|q| q.iter().all(|x| x.is_finite()));
        match centre(p, &mut { near }).or(kept) {
            Some(q) => p[v] = q,
            None => done[v] = false,
        }
    }
    let next_to_done =
        |done: &[bool], v: usize| graph.neighbours(v).iter().any(|&u| done[u as usize]);
    let mut round: Vec<usize> = (0..p.len())
        .filter(|&v| !done[v] && next_to_done(&done, v))
        .collect();
    while !round.is_empty() {
        let spots: Vec<(usize, Point)> = round
            .iter()
            .filter_map(|&v| {
                let mut near = graph
                    .neighbours(v)
                    .iter()
                    .map(|&u| u as usize)
                    .filter(|&u| done[u]);
                centre(p, &mut near).map(|q| (v, q))
            })
            .collect();
        for (v, q) in spots {
            p[v] = q;
            done[v] = true;
        }
        let mut next: Vec<usize> = round
            .iter()
            .flat_map(|&v| graph.neighbours(v))
            .map(|&u| u as usize)
            .filter(|&u| !done[u])
            .collect();
        next.sort_unstable();
        next.dedup();
        round = next;
    }
    let middle = centre(p, &mut (0..p.len()).filter(|&v| !hidden[v])).unwrap_or([0.0; 2]);
    for v in (0..p.len()).filter(|&v| !done[v]) {
        p[v] = middle;
    }
}

/// The derived edges `[a, b, via]`: two visible nodes `a < b` that both neighbour hidden node `via` and share no
/// visible edge. Each pair once, through its lowest hidden node; at most `cap` per hidden node, the pairs taken in
/// order of `a`, then `b`. Sorted by `via`, then `a`, then `b`.
pub fn derived(
    input: &GraphInput,
    graph: &Graph,
    hidden_node: &[bool],
    hidden_edge: &[bool],
    cap: u32,
) -> Vec<[u32; 3]> {
    let visible: BTreeSet<[u32; 2]> = input
        .edges
        .iter()
        .zip(hidden_edge)
        .filter(|&(_, &hidden)| !hidden)
        .map(|(&[a, b], _)| [a.min(b), a.max(b)])
        .collect();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for via in (0..input.node_count).filter(|&v| hidden_node[v as usize]) {
        let near: Vec<u32> = graph
            .neighbours(via as usize)
            .iter()
            .copied()
            .filter(|&u| !hidden_node[u as usize])
            .collect();
        let mut made = 0;
        'pairs: for (i, &a) in near.iter().enumerate() {
            for &b in &near[i + 1..] {
                if made == cap {
                    break 'pairs;
                }
                if !visible.contains(&[a, b]) && seen.insert([a, b]) {
                    out.push([a, b, via]);
                    made += 1;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(node: bool, type_index: u32, hidden_nodes: u32) -> HiddenType {
        HiddenType {
            node,
            type_index,
            score: 0.0,
            hidden_nodes,
            eligible: true,
        }
    }

    /// 10 nodes, 12 edges: node type 1 on nodes 0, 1, 2 (touching 5 edges), type 0 on the rest; edge type 1 on four
    /// edges away from them, type 0 on the other eight.
    fn costed() -> GraphInput {
        GraphInput {
            node_type: Some(vec![1, 1, 1, 0, 0, 0, 0, 0, 0, 0]),
            edge_type: Some(vec![1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1]),
            ..GraphInput::new(
                10,
                vec![
                    [3, 4],
                    [4, 5],
                    [5, 6],
                    [6, 7],
                    [7, 8],
                    [8, 9],
                    [0, 3],
                    [1, 4],
                    [2, 5],
                    [0, 1],
                    [1, 2],
                    [3, 9],
                ],
            )
        }
    }

    fn at(costed: &[HiddenType], node: bool, type_index: u32) -> usize {
        costed
            .iter()
            .position(|k| k.node == node && k.type_index == type_index)
            .expect("listed")
    }

    #[test]
    fn cost_counts_what_a_type_takes_out() {
        let input = costed();
        let costed = cost(&input, &candidates(&input));
        let (a, e) = (at(&costed, true, 1), at(&costed, false, 1));
        assert_eq!(costed[a].score, 8.0 / 22.0);
        assert_eq!(costed[e].score, 4.0 / 22.0);
        assert!(a < e, "{costed:?}");
    }

    #[test]
    fn cost_breaks_ties_by_fewest_nodes_then_node_types() {
        // Edge type 0 takes 8 edges, node type 1 its 3 nodes and 5 edges: equal, the edge type (no nodes) first
        let input = costed();
        let costed = cost(&input, &candidates(&input));
        assert!(at(&costed, false, 0) < at(&costed, true, 1), "{costed:?}");
        // Two node types of one node and one edge each: the lower index first
        let input = GraphInput {
            node_type: Some(vec![1, 2, 0, 0, 0, 0]),
            ..GraphInput::new(6, vec![[0, 2], [1, 3], [2, 3], [3, 4], [4, 5], [2, 5]])
        };
        let costed = cost(&input, &candidates(&input));
        assert!(at(&costed, true, 1) < at(&costed, true, 2), "{costed:?}");
    }

    #[test]
    fn auto_skips_a_type_over_the_half() {
        // Edge type 0 takes 8 of the 12 edges and node type 0 7 of the 10 nodes: neither may be chosen
        let input = costed();
        let costed = cost(&input, &candidates(&input));
        assert!(!costed[at(&costed, false, 0)].eligible);
        assert!(!costed[at(&costed, true, 0)].eligible);
        let chosen = choose(&costed).expect("a type");
        assert!(chosen.node && chosen.type_index == 1, "{chosen:?}");
    }

    #[test]
    fn a_type_hiding_more_than_half_the_nodes_or_edges_is_listed_but_not_eligible() {
        let input = GraphInput {
            node_type: Some(vec![0, 0, 1, 1, 0]),
            ..GraphInput::new(5, vec![[0, 1], [1, 4], [0, 4], [2, 3]])
        };
        let not = |k: HiddenType| HiddenType {
            eligible: false,
            ..k
        };
        // Node type 0 is on three of five nodes; node type 1 hides one edge of four
        assert_eq!(
            candidates(&input),
            [not(kind(true, 0, 3)), kind(true, 1, 2)]
        );
        // Exactly half the nodes and half the edges is allowed
        let even = GraphInput {
            node_type: Some(vec![0, 0, 1, 1]),
            ..GraphInput::new(4, vec![[0, 1], [2, 3]])
        };
        assert_eq!(candidates(&even), [kind(true, 0, 2), kind(true, 1, 2)]);
    }

    #[test]
    fn a_graphs_only_edge_type_is_never_chosen() {
        // One edge type: hiding it would leave no edge
        let input = GraphInput {
            edge_type: Some(vec![0, 0]),
            ..GraphInput::new(4, vec![[0, 1], [2, 3]])
        };
        let costed = cost(&input, &candidates(&input));
        assert_eq!(costed.len(), 1);
        assert!(!costed[0].eligible && costed[0].score > 0.0);
        assert_eq!(choose(&costed), None);
    }

    #[test]
    fn candidates_are_bounded_by_the_edges_they_hide() {
        // 36 edge types; type t on t + 1 edges of a long path
        let mut edges = Vec::new();
        let mut types = Vec::new();
        for t in 0..36_u32 {
            for _ in 0..=t {
                let v = u32::try_from(edges.len()).expect("small");
                edges.push([v, v + 1]);
                types.push(t);
            }
        }
        let n = u32::try_from(edges.len() + 1).expect("small");
        let input = GraphInput {
            edge_type: Some(types),
            ..GraphInput::new(n, edges)
        };
        let kept: Vec<u32> = candidates(&input).iter().map(|k| k.type_index).collect();
        assert_eq!(kept, (4..36).collect::<Vec<_>>());
    }

    #[test]
    fn an_edge_type_hides_a_segment_only_with_every_edge_drawn_on_it() {
        let input = GraphInput {
            edge_type: Some(vec![1, 2, 1]),
            ..GraphInput::new(3, vec![[0, 1], [1, 0], [1, 2]])
        };
        let segments = Segments::new(&input);
        assert_eq!(segments.pairs, [[0, 1], [1, 2]]);
        let one = kind(false, 1, 0);
        assert!(!segments.hidden_by(&input, &one, 0));
        assert!(segments.hidden_by(&input, &one, 1));
    }

    #[test]
    fn hidden_nodes_hide_their_edges() {
        let input = GraphInput {
            node_type: Some(vec![0, 1, 0]),
            edge_type: Some(vec![0, 0, 3]),
            ..GraphInput::new(3, vec![[0, 1], [1, 2], [0, 2]])
        };
        assert_eq!(
            hides(&input, Some(1), None),
            (vec![false, true, false], vec![true, true, false])
        );
        assert_eq!(
            hides(&input, None, Some(3)),
            (vec![false; 3], vec![false, false, true])
        );
    }

    #[test]
    fn hidden_nodes_sit_at_the_centre_of_their_visible_neighbours() {
        // 0, 1 and 6 visible; 2 hidden between 0 and 1; 3 hidden off 2 only, 5 off 3 only; 4 hidden alone with a
        // previous position; 7 hidden alone without one
        let input = GraphInput::new(8, vec![[0, 2], [1, 2], [2, 3], [3, 5]]);
        let graph = Graph::new(&input);
        let hidden = [false, false, true, true, true, true, false, true];
        let mut p = vec![[9.0; 2]; 8];
        p[0] = [0.0, 0.0];
        p[1] = [4.0, 2.0];
        p[6] = [8.0, 10.0];
        let nan = [f64::NAN; 2];
        let mut previous = [nan; 8];
        previous[4] = [7.0, 7.0];
        place(&mut p, &graph, &hidden, Some(&previous));
        assert_eq!(p[2], [2.0, 1.0]);
        assert_eq!(p[3], [2.0, 1.0]);
        assert_eq!(p[5], [2.0, 1.0]);
        assert_eq!(p[4], [7.0, 7.0]);
        assert_eq!(p[7], [4.0, 4.0]);
        assert_eq!([p[0], p[1], p[6]], [[0.0, 0.0], [4.0, 2.0], [8.0, 10.0]]);
    }

    #[test]
    fn derived_edges_are_capped_per_hidden_node_in_order() {
        // Hidden 0 joins visible 1..=5; 1-2 is a visible edge. Hidden 6 joins 1 and 3 again
        let mut edges: Vec<[u32; 2]> = (1..=5).map(|v| [0, v]).collect();
        edges.extend([[1, 2], [6, 1], [6, 3], [6, 4]]);
        let input = GraphInput {
            node_type: Some(vec![1, 0, 0, 0, 0, 0, 1]),
            ..GraphInput::new(7, edges)
        };
        let graph = Graph::new(&input);
        let (nodes, edges) = hides(&input, Some(1), None);
        let all = derived(&input, &graph, &nodes, &edges, 10);
        assert_eq!(
            all,
            [
                [1, 3, 0],
                [1, 4, 0],
                [1, 5, 0],
                [2, 3, 0],
                [2, 4, 0],
                [2, 5, 0],
                [3, 4, 0],
                [3, 5, 0],
                [4, 5, 0],
            ]
        );
        let capped = derived(&input, &graph, &nodes, &edges, 2);
        // 6's pairs 1-3 and 1-4 went to 0 already within the whole list, but 0 is capped at two here
        assert_eq!(capped, [[1, 3, 0], [1, 4, 0], [3, 4, 6]]);
        // An edge type hides no node, so nothing is derived
        let (nodes, edges) = hides(&input, None, Some(0));
        assert_eq!(
            derived(&input, &graph, &nodes, &edges, 10),
            Vec::<[u32; 3]>::new()
        );
    }
}
