//! The pure parts of the 2.5D mode (design section 8): which nodes and edges a type hides, the auto score and choice,
//! where hidden nodes sit and the derived edges through them. The facade's wrapper engine runs them around any engine.

use std::collections::{BTreeMap, BTreeSet};

use crate::budget::Budget;
use crate::geometry::{Point, cross};
use crate::graph::Graph;
use crate::grid::{Grid, Rect, segment_rect};
use crate::input::GraphInput;
use crate::output::HiddenType;
use crate::rng::Rng;

/// The most types `auto` scores, node and edge types together (one bit each in the scoring pass).
pub const MAX_CANDIDATES: usize = 32;
/// The opacity of a node on the hidden layer.
pub const HIDDEN_OPACITY: f32 = 0.25;
/// Candidate checks the score may spend: the grid's candidate segment pairs, as the measures count them (3M keeps
/// scoring near 0.15 s natively from 3,000 nodes up, so `auto` costs about 1.5 times the plain layout). Past it
/// the score is estimated from the segments done.
pub const SCORE_BUDGET: u64 = 3_000_000;
/// The seed of the order the score visits segments in.
const SAMPLE_SEED: u64 = 0x2D5;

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

/// [`candidates`] with the shares of nodes and edges a type may hide and still be eligible (the options
/// `most_hidden_nodes` and `most_hidden_edges`).
pub fn candidates_within(input: &GraphInput, most_nodes: f64, most_edges: f64) -> Vec<HiddenType> {
    let n = input.node_count as usize;
    let m = input.edges.len();
    // Edges each type would hide: an edge type its own, a node type every edge at one of its nodes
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

/// Scores each of `kinds` on the layout `p` with positions fixed: crossings removed per segment hidden,
/// `(C(G) - C(G without the type)) / segments hidden`, within [`SCORE_BUDGET`] (see [`score_within`]). Returned best
/// first: the highest score, then the fewest hidden nodes, then node types first, then by index.
pub fn score(input: &GraphInput, p: &[Point], kinds: &[HiddenType]) -> Vec<HiddenType> {
    score_within(input, p, kinds, SCORE_BUDGET)
}

/// [`score`] with a budget of `checks` candidate checks. A crossing is removed by a type when it hides either
/// segment, so one pass over the crossings scores every type: each segment, in a fixed shuffled order, is tested
/// against the segments the grid finds near it, as [`crate::measure::crossings`] does, and each crossing counts for
/// the types that hide either end. Every crossing is then seen twice; when the budget stops the pass early, the
/// counts are scaled up by the share of segments done, an estimate from a uniform sample. Segments with an end
/// without a position (NaN) are left out.
///
/// # Panics
///
/// With more than [`MAX_CANDIDATES`] kinds.
pub fn score_within(
    input: &GraphInput,
    p: &[Point],
    kinds: &[HiddenType],
    checks: u64,
) -> Vec<HiddenType> {
    assert!(
        kinds.len() <= MAX_CANDIDATES,
        "at most {MAX_CANDIDATES} types"
    );
    let segments = Segments::new(input);
    let drawn: Vec<usize> = (0..segments.pairs.len())
        .filter(|&i| {
            segments.pairs[i]
                .iter()
                .all(|&v| p[v as usize].iter().all(|x| x.is_finite()))
        })
        .collect();
    let ends: Vec<[Point; 2]> = drawn
        .iter()
        .map(|&i| segments.pairs[i].map(|v| p[v as usize]))
        .collect();
    // Per segment, the types that hide it, one bit each
    let masks: Vec<u32> = drawn
        .iter()
        .map(|&i| {
            (0..kinds.len())
                .filter(|&k| segments.hidden_by(input, &kinds[k], i))
                .fold(0, |mask, k| mask | (1 << k))
        })
        .collect();
    let rects: Vec<Rect> = ends.iter().map(|&[a, b]| segment_rect(a, b)).collect();
    let cell = rects
        .iter()
        .map(|r| (r[1] - r[0]).max(r[3] - r[2]))
        .sum::<f64>()
        / rects.len().max(1) as f64;
    let grid = Grid::new(&rects, cell.max(1.0));
    let mut order: Vec<usize> = (0..drawn.len()).collect();
    let mut rng = Rng::new(SAMPLE_SEED);
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i + 1));
    }
    let mut budget = Budget::new(checks);
    let (mut removed, mut done, mut near) = (vec![0_u64; kinds.len()], 0_usize, Vec::new());
    for &s in &order {
        near.clear();
        grid.visit(&rects[s], |t| rects[t as usize], |t| near.push(t as usize));
        if !budget.spend(near.len() as u64) {
            break;
        }
        let [a, b] = segments.pairs[drawn[s]];
        for &t in &near {
            let other = segments.pairs[drawn[t]];
            if !other.contains(&a)
                && !other.contains(&b)
                && cross(ends[s][0], ends[s][1], ends[t][0], ends[t][1])
            {
                let mut mask = masks[s] | masks[t];
                while mask != 0 {
                    removed[mask.trailing_zeros() as usize] += 1;
                    mask &= mask - 1;
                }
            }
        }
        done += 1;
    }
    let mut scored: Vec<(f64, HiddenType)> = kinds
        .iter()
        .enumerate()
        .map(|(k, kind)| {
            let hidden = masks.iter().filter(|&&m| m & (1 << k) != 0).count();
            // Exact when every segment was done: the share is 1 and each crossing was counted twice
            let value = if done == 0 || hidden == 0 {
                0.0
            } else {
                removed[k] as f64 * (drawn.len() as f64 / done as f64) / 2.0 / hidden as f64
            };
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a ratio of counts, reported in f32"
            )]
            let score = value as f32;
            (value, HiddenType { score, ..*kind })
        })
        .collect();
    scored.sort_by(|(a, x), (b, y)| {
        b.total_cmp(a)
            .then(x.hidden_nodes.cmp(&y.hidden_nodes))
            .then(y.node.cmp(&x.node))
            .then(x.type_index.cmp(&y.type_index))
    });
    scored.into_iter().map(|(_, kind)| kind).collect()
}

/// The type `auto` hides from a list [`score`] ordered: the best eligible one with a score above 0; `None` hides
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

    /// A square 0-1-2-3 with both diagonals (one crossing), the 0-2 diagonal of edge type 1, the rest type 0; node
    /// types 0, 0, 0, 1.
    fn square() -> (GraphInput, Vec<Point>) {
        let input = GraphInput {
            node_type: Some(vec![0, 0, 0, 1]),
            edge_type: Some(vec![0, 0, 0, 0, 1, 0]),
            ..GraphInput::new(4, vec![[0, 1], [1, 2], [2, 3], [3, 0], [0, 2], [1, 3]])
        };
        let p = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        (input, p)
    }

    #[test]
    fn the_score_is_crossings_removed_per_hidden_edge() {
        let (input, p) = square();
        let scored = score(&input, &p, &candidates(&input));
        // Edge type 1 hides the 0-2 diagonal and its one crossing: 1 per edge. Node type 1 hides node 3's three edges,
        // the 1-3 diagonal among them: 1/3. Node type 0 is on three of four nodes and edge type 0 hides five of the
        // six edges: both scored and listed, neither eligible
        let got: Vec<(bool, u32, f32, u32)> = scored
            .iter()
            .filter(|k| k.eligible)
            .map(|k| (k.node, k.type_index, k.score, k.hidden_nodes))
            .collect();
        assert_eq!(got, [(false, 1, 1.0, 0), (true, 1, 1.0 / 3.0, 1)]);
        let mut out: Vec<(bool, u32)> = scored
            .iter()
            .filter(|k| !k.eligible)
            .map(|k| (k.node, k.type_index))
            .collect();
        out.sort_unstable();
        assert_eq!(out, [(false, 0), (true, 0)]);
        assert_eq!(choose(&scored), Some(scored[0]));
    }

    /// 300 nodes at random spots, 900 random edges, 4 node types and 3 edge types.
    fn random() -> (GraphInput, Vec<Point>) {
        let mut rng = Rng::new(11);
        let mut below = |n: usize| u32::try_from(rng.below(n)).expect("small");
        let edges: Vec<[u32; 2]> = (0..900).map(|_| [below(300), below(300)]).collect();
        let input = GraphInput {
            node_type: Some((0..300).map(|_| below(4)).collect()),
            edge_type: Some((0..900).map(|_| below(3)).collect()),
            ..GraphInput::new(300, edges)
        };
        let p = (0..300)
            .map(|_| [f64::from(below(1000)), f64::from(below(1000))])
            .collect();
        (input, p)
    }

    #[test]
    fn one_pass_gives_the_crossing_counts_difference() {
        let (input, p) = random();
        let segments = Segments::new(&input);
        let count = |kind: Option<&HiddenType>| {
            let kept: Vec<[u32; 2]> = (0..segments.pairs.len())
                .filter(|&i| !kind.is_some_and(|k| segments.hidden_by(&input, k, i)))
                .map(|i| segments.pairs[i])
                .collect();
            (
                crate::measure::crossings(&p, &kept, &mut Budget::unlimited()).unwrap(),
                segments.pairs.len() - kept.len(),
            )
        };
        let (all, _) = count(None);
        for kind in score(&input, &p, &candidates(&input)) {
            let (left, hidden) = count(Some(&kind));
            let expected = f64::from(all - left) / hidden as f64;
            #[allow(clippy::cast_possible_truncation, reason = "as the score narrows it")]
            let expected = expected as f32;
            assert_eq!(kind.score, expected, "{kind:?}");
        }
    }

    #[test]
    fn past_the_budget_the_score_is_estimated_from_a_sample() {
        let (input, p) = random();
        let kinds = candidates(&input);
        let exact = score(&input, &p, &kinds);
        let sampled = score_within(&input, &p, &kinds, 100_000);
        for kind in &exact {
            let estimate = sampled
                .iter()
                .find(|k| (k.node, k.type_index) == (kind.node, kind.type_index))
                .unwrap();
            let error = (estimate.score - kind.score).abs() / kind.score;
            assert!(error < 0.2, "{kind:?} {estimate:?}");
        }
        assert_ne!(exact, sampled);
        assert!(
            score_within(&input, &p, &kinds, 0)
                .iter()
                .all(|k| k.score == 0.0)
        );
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
        // A crossing pair under one edge type: hiding it would leave no edge
        let input = GraphInput {
            edge_type: Some(vec![0, 0]),
            ..GraphInput::new(4, vec![[0, 1], [2, 3]])
        };
        let p = [[0.0, 0.0], [1.0, 1.0], [0.0, 1.0], [1.0, 0.0]];
        let scored = score(&input, &p, &candidates(&input));
        assert_eq!(scored.len(), 1);
        assert!(!scored[0].eligible && scored[0].score > 0.0);
        assert_eq!(choose(&scored), None);
    }

    #[test]
    fn ties_go_to_the_type_hiding_fewer_nodes() {
        // Two crossing pairs: 0-1 x 2-3 and 4-5 x 6-7. Node type 1 (nodes 0 and 1) and node type 2 (node 4) each
        // remove one crossing per hidden edge
        let input = GraphInput {
            node_type: Some(vec![1, 1, 0, 0, 2, 0, 0, 0, 0, 0]),
            ..GraphInput::new(10, vec![[0, 1], [2, 3], [4, 5], [6, 7]])
        };
        let x = |i: f64| [[i, 0.0], [i + 1.0, 1.0], [i, 1.0], [i + 1.0, 0.0]];
        let mut p: Vec<Point> = x(0.0).into_iter().chain(x(5.0)).collect();
        p.extend([[20.0, 0.0], [21.0, 0.0]]);
        let scored = score(&input, &p, &candidates(&input));
        assert_eq!((scored[0].type_index, scored[0].score), (2, 1.0));
        assert_eq!((scored[1].type_index, scored[1].score), (1, 1.0));
        assert_eq!(choose(&scored).map(|k| k.type_index), Some(2));
    }

    #[test]
    fn a_score_of_zero_hides_nothing_but_is_reported() {
        let input = GraphInput {
            node_type: Some(vec![0, 1, 1]),
            edge_type: Some(vec![0, 1]),
            ..GraphInput::new(3, vec![[0, 1], [1, 2]])
        };
        let p = [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]];
        let scored = score(&input, &p, &candidates(&input));
        // Both node types (type 1 on two of three nodes, listed but not eligible) and both edge types
        assert_eq!(scored.len(), 4);
        assert!(scored.iter().all(|k| k.score == 0.0));
        assert_eq!(choose(&scored), None);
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
