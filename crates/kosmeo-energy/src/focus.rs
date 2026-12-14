//! The focus layout (`focus`, `orbit` in 3D; once called "bloom"), design section 10: a focus node in the middle and
//! every other node on a ring around it, by its hops from the focus node or by its rank on a score (degree,
//! PageRank), the highest nearest the middle. This module sets the rings and the start; the term that holds each node
//! on its ring is [`crate::terms::focus`].
//!
//! Nodes the focus node doesn't reach (other components, isolated nodes) share one ring past the last, each
//! component an arc of it in a row, so they stay in the picture without a ring of their own.

use std::collections::VecDeque;

use kosmeo_core::budget::Budget;
use kosmeo_core::geometry::Point;
use kosmeo_core::measure::crossings;
use kosmeo_core::{FocusRings, Graph, math};

/// How `focus` is drawn. The preset sets these; a caller of [`crate::create_with`] may set any of them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FocusSettings {
    /// The weight of the `ring` term, per node: how hard a node is held on its ring (by hops from the main node, or
    /// by rank on degree or PageRank).
    pub weight: f64,
    /// The gap between two nodes on a ring, in ring spacings: a ring is widened until its nodes fit this far apart,
    /// and a ring filled by rank takes `floor(2 pi k / on_ring)` nodes.
    pub on_ring: f64,
}

impl Default for FocusSettings {
    fn default() -> Self {
        Self {
            weight: 50_000.0,
            on_ring: 0.7,
        }
    }
}

/// Each node's ring and the rings' radii.
#[derive(Debug, Clone, PartialEq)]
pub struct Rings {
    /// The node in the middle.
    pub focus: usize,
    /// Per node, its ring; the focus node's is 0.
    pub ring: Vec<u32>,
    /// Per ring, its radius in ring spacings: ring k at least one past ring k - 1, and wide enough for its nodes
    /// `on_ring` apart.
    pub radius: Vec<f64>,
}

impl Rings {
    /// Node `v`'s ring radius, in ring spacings.
    pub fn of(&self, v: usize) -> f64 {
        self.radius[self.ring[v] as usize]
    }
}

/// The focus node: `main_node` when given, otherwise the top node by PageRank, the lowest index on a tie.
pub fn focus_node(graph: &Graph, main_node: Option<u32>) -> usize {
    if let Some(main) = main_node {
        return main as usize;
    }
    let rank = graph.pagerank();
    (0..rank.len()).fold(0, |best, v| if rank[v] > rank[best] { v } else { best })
}

/// The rings around `focus`. By hops: each node's hop distance, the unreached on one ring past the last. By a score:
/// the other nodes ranked highest first (ties by lowest index) and dealt out in that order, ring k taking as many as
/// fit on it, `floor(2 pi k / on_ring)`.
pub fn rings(graph: &Graph, focus: usize, by: FocusRings, on_ring: f64) -> Rings {
    let ring = assign(graph, focus, by, |k| capacity(k, on_ring));
    let rings = ring.iter().max().map_or(1, |&k| k as usize + 1);
    let mut count = vec![0_usize; rings];
    for &k in &ring {
        count[k as usize] += 1;
    }
    let mut radius = vec![0.0_f64; rings];
    for k in 1..rings {
        radius[k] = (radius[k - 1] + 1.0).max(count[k] as f64 * on_ring / std::f64::consts::TAU);
    }
    Rings {
        focus,
        ring,
        radius,
    }
}

/// Each node's shell around `focus` in 3D (`orbit`): as [`rings`], but a shell filled by rank holds as many as fit on
/// its sphere, `floor(4 pi k^2 / on_shell^2)`.
pub fn shells(graph: &Graph, focus: usize, by: FocusRings, on_shell: f64) -> Vec<u32> {
    assign(graph, focus, by, |k| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a positive count far inside usize"
        )]
        let fits =
            (2.0 * std::f64::consts::TAU * math::powi(f64::from(k) / on_shell, 2)).floor() as usize;
        fits.max(1)
    })
}

/// Per node, its ring by `by`: hops, or the rank on a score dealt out to rings of `capacity(k)` nodes.
fn assign(
    graph: &Graph,
    focus: usize,
    by: FocusRings,
    capacity: impl Fn(u32) -> usize,
) -> Vec<u32> {
    let n = graph.node_count();
    let mut ring = vec![0_u32; n];
    match by {
        FocusRings::Hops => {
            let hops = bfs(graph, focus);
            let outer = hops
                .iter()
                .filter(|&&h| h != u32::MAX)
                .max()
                .map_or(0, |&h| h + 1);
            for (r, h) in ring.iter_mut().zip(hops) {
                *r = if h == u32::MAX { outer } else { h };
            }
        }
        FocusRings::Degree | FocusRings::PageRank => {
            let score: Vec<f64> = if by == FocusRings::Degree {
                (0..n).map(|v| graph.degree(v) as f64).collect()
            } else {
                graph.pagerank()
            };
            let mut order: Vec<usize> = (0..n).filter(|&v| v != focus).collect();
            kosmeo_core::sort::nodes(&mut order, &mut |a, b| {
                score[b].total_cmp(&score[a]).then(a.cmp(&b))
            });
            let (mut k, mut room) = (0_u32, 0_usize);
            for v in order {
                if room == 0 {
                    k += 1;
                    room = capacity(k);
                }
                ring[v] = k;
                room -= 1;
            }
        }
    }
    ring
}

/// How many nodes ring `k` holds when rings are filled by rank: its circumference at radius `k` over `on_ring`.
fn capacity(k: u32, on_ring: f64) -> usize {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small positive count"
    )]
    let fits = (std::f64::consts::TAU * f64::from(k) / on_ring).floor() as usize;
    fits.max(1)
}

/// Hops from `from` to every node, `u32::MAX` for the unreached.
fn bfs(graph: &Graph, from: usize) -> Vec<u32> {
    let mut hops = vec![u32::MAX; graph.node_count()];
    hops[from] = 0;
    let mut queue = VecDeque::from([from]);
    while let Some(v) = queue.pop_front() {
        for &u in graph.neighbours(v) {
            let u = u as usize;
            if hops[u] == u32::MAX {
                hops[u] = hops[v] + 1;
                queue.push_back(u);
            }
        }
    }
    hops
}

/// The crossing counts' work per start (candidate pairs); one that runs out leaves the choice to the sweeps.
const COUNT_WORK: u64 = 10_000_000;

/// The ring start, in ring spacings: every node on its ring at the middle of its wedge ([`turns`]), or near its
/// neighbours ([`crate::orbit::by_neighbours`]) and at least `on_ring` from the next one along the ring when that
/// crosses fewer edges. Trees and graphs close to one are best left in their wedges.
pub fn start(graph: &Graph, rings: &Rings, on_ring: f64) -> Vec<Point> {
    let turn = turns(graph, rings.focus);
    let wedges: Vec<Point> = (0..turn.len())
        .map(|v| [math::cos(turn[v]), math::sin(turn[v])].map(|x| x * rings.of(v)))
        .collect();
    let edges = graph.edges();
    let count = |p: &[Point]| crossings(p, &edges, &mut Budget::new(COUNT_WORK));
    let crossed = count(&wedges);
    if crossed == Some(0) {
        return wedges;
    }
    let mut on = vec![Vec::new(); rings.radius.len()];
    for (v, &k) in rings.ring.iter().enumerate() {
        on[k as usize].push(v);
    }
    // The focus node's own ring has no turn
    let least: Vec<f64> = rings.radius.iter().map(|&r| on_ring / r.max(1.0)).collect();
    let towards = crate::orbit::by_neighbours(graph, &mut on, turn, &least);
    let near: Vec<Point> = (0..towards.len())
        .map(|v| towards[v].map(|x| x * rings.of(v)))
        .collect();
    match (crossed, count(&near)) {
        (Some(wedged), Some(swept)) if wedged <= swept => wedges,
        _ => near,
    }
}

/// Per node, its angle in a radial tree: the middle of its wedge in a breadth-first tree from the focus node (children
/// by lowest index; the unreached after, a tree from each in index order), each wedge in proportion to the leaves below
/// it, so no two tree edges cross. O(n + m).
pub(crate) fn turns(graph: &Graph, focus: usize) -> Vec<f64> {
    let n = graph.node_count();
    let (roots, children) = forest(graph, focus);
    // Depth-first preorder, children in index order (pushed in reverse onto the stack)
    let mut order = Vec::with_capacity(n);
    for &root in &roots {
        let mut stack = vec![root];
        while let Some(v) = stack.pop() {
            order.push(v);
            stack.extend(children[v].iter().rev());
        }
    }
    // Each node's wedge in proportion to the leaves below it, children in order, so tree edges never cross
    let mut leaves = vec![0.0_f64; n];
    for &v in order.iter().rev() {
        leaves[v] = if children[v].is_empty() {
            1.0
        } else {
            children[v].iter().map(|&c| leaves[c]).sum()
        };
    }
    let mut turn = vec![0.0; n];
    let mut stack: Vec<(usize, f64, f64)> = Vec::new();
    let total: f64 = roots.iter().map(|&r| leaves[r]).sum();
    let mut from = 0.0;
    for &root in &roots {
        let span = std::f64::consts::TAU * leaves[root] / total;
        stack.push((root, from, span));
        from += span;
    }
    while let Some((v, from, span)) = stack.pop() {
        turn[v] = from + span / 2.0;
        let mut at = from;
        for &c in &children[v] {
            let share = span * leaves[c] / leaves[v];
            stack.push((c, at, share));
            at += share;
        }
    }
    turn
}

/// The breadth-first forest from `focus`, then from each node it doesn't reach in index order: the roots in that
/// order, and per node its children in index order.
pub(crate) fn forest(graph: &Graph, focus: usize) -> (Vec<usize>, Vec<Vec<usize>>) {
    let n = graph.node_count();
    // Parents by hops from the focus node first, then from each unreached node
    let mut parent = vec![usize::MAX; n];
    let mut seen = vec![false; n];
    let mut roots = Vec::new();
    for root in std::iter::once(focus).chain(0..n) {
        if seen[root] {
            continue;
        }
        seen[root] = true;
        roots.push(root);
        let mut queue = VecDeque::from([root]);
        while let Some(v) = queue.pop_front() {
            for &u in graph.neighbours(v) {
                let u = u as usize;
                if !seen[u] {
                    seen[u] = true;
                    parent[u] = v;
                    queue.push_back(u);
                }
            }
        }
    }
    let mut children = vec![Vec::new(); n];
    for v in 0..n {
        if parent[v] != usize::MAX {
            children[parent[v]].push(v);
        }
    }
    (roots, children)
}

#[cfg(test)]
mod tests {
    use kosmeo_core::GraphInput;

    use super::*;

    const ON_RING: f64 = 0.7;

    fn graph(n: u32, edges: Vec<[u32; 2]>) -> Graph {
        Graph::new(&GraphInput::new(n, edges))
    }

    #[test]
    fn hop_rings_follow_the_breadth_first_distance() {
        // A path 0-1-2-3 and a separate edge 4-5: the unreached share the ring past the last
        let g = graph(6, vec![[0, 1], [1, 2], [2, 3], [4, 5]]);
        let rings = rings(&g, 1, FocusRings::Hops, ON_RING);
        assert_eq!(rings.ring, vec![1, 0, 1, 2, 3, 3]);
        assert_eq!(rings.radius, vec![0.0, 1.0, 2.0, 3.0]);
    }

    #[test]
    fn a_tree_starts_without_crossings() {
        // Uneven branches, whose neighbour means pull nodes past the wedge next to theirs
        let edges: Vec<[u32; 2]> = (1..200).map(|v| [v * v % 7 * (v - 1) / 7, v]).collect();
        let g = graph(200, edges);
        let rings = rings(&g, 0, FocusRings::Hops, ON_RING);
        let crossed = crossings(
            &start(&g, &rings, ON_RING),
            &g.edges(),
            &mut Budget::new(u64::MAX),
        );
        assert_eq!(crossed, Some(0));
    }

    #[test]
    fn a_crowded_ring_is_widened_for_its_nodes() {
        let star = graph(41, (1..41).map(|v| [0, v]).collect());
        let rings = rings(&star, 0, FocusRings::Hops, ON_RING);
        let need = 40.0 * ON_RING / std::f64::consts::TAU;
        assert!((rings.radius[1] - need).abs() < 1e-12);
    }

    #[test]
    fn score_rings_put_the_highest_nearest_the_middle() {
        // Node 0 the hub; node 1 has the next highest degree
        let mut edges: Vec<[u32; 2]> = (1..30).map(|v| [0, v]).collect();
        edges.extend((2..12).map(|v| [1, v]));
        let g = graph(30, edges);
        for by in [FocusRings::Degree, FocusRings::PageRank] {
            let rings = rings(&g, 0, by, ON_RING);
            assert_eq!(rings.ring[0], 0);
            assert_eq!(rings.ring[1], 1, "{by:?}");
            assert_eq!(
                (1..30).filter(|&v| rings.ring[v] == 1).count(),
                capacity(1, ON_RING),
                "{by:?}"
            );
            // Ranks never fall back towards the middle
            let degree = |v: usize| g.degree(v);
            if by == FocusRings::Degree {
                for a in 1..30 {
                    for b in 1..30 {
                        if rings.ring[a] < rings.ring[b] {
                            assert!(degree(a) >= degree(b));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_focus_is_the_main_node_or_the_top_by_pagerank() {
        let star = graph(5, (1..5).map(|v| [0, v]).collect());
        assert_eq!(focus_node(&star, None), 0);
        assert_eq!(focus_node(&star, Some(3)), 3);
    }

    #[test]
    fn the_start_puts_nodes_near_their_neighbours() {
        let edges = kosmeo_test_graphs::communities(300, 1_200).0;
        let g = graph(300, edges.clone());
        let rings = rings(&g, focus_node(&g, None), FocusRings::Hops, ON_RING);
        let count = |p: &[Point]| {
            let mut budget = kosmeo_core::budget::Budget::new(u64::MAX);
            kosmeo_core::measure::crossings(p, &edges, &mut budget).unwrap()
        };
        let wedges: Vec<Point> = turns(&g, rings.focus)
            .iter()
            .enumerate()
            .map(|(v, &t)| [rings.of(v) * math::cos(t), rings.of(v) * math::sin(t)])
            .collect();
        let (before, after) = (count(&wedges), count(&start(&g, &rings, ON_RING)));
        assert!(after < before / 3, "{after} crossings, {before} in wedges");
    }

    #[test]
    fn the_start_puts_every_node_on_its_ring() {
        let g = graph(8, vec![[0, 1], [0, 2], [1, 3], [1, 4], [2, 5], [6, 7]]);
        let rings = rings(&g, 0, FocusRings::Hops, ON_RING);
        let p = start(&g, &rings, ON_RING);
        for (v, q) in p.iter().enumerate() {
            let r = math::hypot(q[0], q[1]);
            assert!((r - rings.of(v)).abs() < 1e-9, "node {v}");
        }
    }
}
