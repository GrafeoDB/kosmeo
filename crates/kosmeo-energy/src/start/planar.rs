//! The planar start (design section 5), as the lab's `planar_start`: per component, a maximal planar subgraph from a
//! shuffled edge order, drawn crossing-free by the shift method ([`kosmeo_core::planar`]) with the left-out edges
//! added back, fitted to the lab's frame; the best of several tries by crossings, then, centred, by how near the
//! middle the main node is. Centred, the drawing is fully triangulated and its outer face is the triangle farthest in
//! hops from the main node, so the main node lands inside; plain, the outer face is a largest face, as networkx's
//! `planar_layout` (the start `compact` and `smooth` were picked with).

use std::collections::VecDeque;

use kosmeo_core::Graph;
use kosmeo_core::budget::Budget;
use kosmeo_core::geometry::Point;
use kosmeo_core::math;
use kosmeo_core::measure::crossings;
use kosmeo_core::planar::{OuterFace, draw, maximal_planar_subgraph};
use kosmeo_core::rng::Rng;

/// The lab's frame for its 34-node sample, 480 by 328 at edge length 55, in edge lengths; a component of k nodes gets
/// the same area per node.
const FRAME: [f64; 2] = [480.0 / 55.0, 328.0 / 55.0];
const FRAME_NODES: f64 = 34.0;
/// The lab's tries: `max(20, min(600, 30000 / m))` for m edges.
const TRIES: [usize; 3] = [20, 600, 30_000];
/// The planarity tests' work one component may spend over all its tries (nodes plus edges per test), so the start
/// stays bounded on large or dense components: past it, the try under way keeps only edges that join components and
/// no further try starts. Lab-size graphs never reach it.
const TEST_WORK: u64 = 10_000_000;
/// The crossing count's work per try (candidate pairs); a count that runs out ends the tries.
const COUNT_WORK: u64 = 10_000_000;

/// Planar start positions for every node, in units of `edge_length`. `importance` picks each component's main node
/// (its most important, the lowest index on a tie); `centred` chooses the outer face away from it. `seed` shuffles the
/// edge orders. Components are drawn on their own and packed left to right, the largest first, one edge length apart.
pub fn planar(
    graph: &Graph,
    importance: &[f64],
    centred: bool,
    seed: u64,
    edge_length: f64,
) -> Vec<Point> {
    let n = graph.node_count();
    let mut p = vec![[0.0; 2]; n];
    let mut local = vec![usize::MAX; n];
    let mut rng = Rng::new(seed);
    let mut x = 0.0;
    for nodes in graph.components() {
        for (i, &v) in nodes.iter().enumerate() {
            local[v] = i;
        }
        let placed = component(graph, &nodes, &local, importance, centred, &mut rng);
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for q in &placed {
            for axis in 0..2 {
                lo[axis] = lo[axis].min(q[axis]);
                hi[axis] = hi[axis].max(q[axis]);
            }
        }
        for (&v, q) in nodes.iter().zip(&placed) {
            p[v] = [
                (q[0] - lo[0] + x) * edge_length,
                (q[1] - f64::midpoint(lo[1], hi[1])) * edge_length,
            ];
            local[v] = usize::MAX;
        }
        x += hi[0] - lo[0] + 1.0;
    }
    p
}

/// The best of the tries on one component, fitted to its frame, in edge lengths.
fn component(
    graph: &Graph,
    nodes: &[usize],
    local: &[usize],
    importance: &[f64],
    centred: bool,
    rng: &mut Rng,
) -> Vec<Point> {
    let k = nodes.len();
    let edges: Vec<[u32; 2]> = nodes
        .iter()
        .flat_map(|&v| {
            graph
                .neighbours(v)
                .iter()
                .filter(move |&&u| u as usize > v)
                .map(move |&u| [index(local[v]), index(local[u as usize])])
        })
        .collect();
    let main = (0..k).fold(0, |best, i| {
        if importance[nodes[i]] > importance[nodes[best]] {
            i
        } else {
            best
        }
    });
    let distance = hops_from(graph, nodes, local, main);
    let outer = if centred {
        OuterFace::Farthest(&distance)
    } else {
        OuterFace::Largest
    };
    let m = edges.len();
    let tries = TRIES[0].max(TRIES[1].min(TRIES[2] / m.max(1)));
    let mut work = Budget::new(TEST_WORK);
    let mut order = edges.clone();
    let mut best: Option<((u32, f64), Vec<Point>)> = None;
    for _ in 0..tries {
        for i in (1..order.len()).rev() {
            order.swap(i, rng.below(i + 1));
        }
        let kept = maximal_planar_subgraph(k, &order, &mut work);
        let drawn = draw(k, &kept, outer).expect("a maximal planar subgraph is planar");
        let p = fit(&drawn, k);
        let counted = crossings(&p, &edges, &mut Budget::new(COUNT_WORK));
        let crossed = counted.unwrap_or(u32::MAX);
        let off = if centred { off_centre(&p, main) } else { 0.0 };
        let key = (crossed, off);
        if best.as_ref().is_none_or(|(old, _)| key < *old) {
            best = Some((key, p));
        }
        // Nothing beats no crossings with the main node in the middle; past a budget, no try can be judged fairly
        if key == (0, 0.0) || work.ran_out() || counted.is_none() {
            break;
        }
    }
    best.map_or_else(|| vec![[0.0; 2]; k], |(_, p)| p)
}

fn index(i: usize) -> u32 {
    u32::try_from(i).expect("node indices fit in u32")
}

/// Hop distances inside the component from its node `from` (component positions).
fn hops_from(graph: &Graph, nodes: &[usize], local: &[usize], from: usize) -> Vec<u32> {
    let mut distance = vec![u32::MAX; nodes.len()];
    distance[from] = 0;
    let mut queue = VecDeque::from([from]);
    while let Some(i) = queue.pop_front() {
        for &u in graph.neighbours(nodes[i]) {
            let j = local[u as usize];
            if distance[j] == u32::MAX {
                distance[j] = distance[i] + 1;
                queue.push_back(j);
            }
        }
    }
    distance
}

/// Stretches a drawing of `k` nodes onto the lab's frame for `k` nodes, each axis on its own (`fit` in the lab).
fn fit(p: &[Point], k: usize) -> Vec<Point> {
    let grow = (k as f64 / FRAME_NODES).sqrt();
    let size = [FRAME[0] * grow, FRAME[1] * grow];
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in p {
        for axis in 0..2 {
            lo[axis] = lo[axis].min(q[axis]);
            hi[axis] = hi[axis].max(q[axis]);
        }
    }
    let span = |axis: usize| {
        let span = hi[axis] - lo[axis];
        if span == 0.0 { 1.0 } else { span }
    };
    let (sx, sy) = (span(0), span(1));
    p.iter()
        .map(|q| [(q[0] - lo[0]) / sx * size[0], (q[1] - lo[1]) / sy * size[1]])
        .collect()
}

/// The main node's distance from the drawing's mean over the drawing's diagonal.
fn off_centre(p: &[Point], main: usize) -> f64 {
    let count = p.len() as f64;
    let mean = p.iter().fold([0.0; 2], |sum, q| {
        [sum[0] + q[0] / count, sum[1] + q[1] / count]
    });
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in p {
        for axis in 0..2 {
            lo[axis] = lo[axis].min(q[axis]);
            hi[axis] = hi[axis].max(q[axis]);
        }
    }
    let diagonal = math::hypot(hi[0] - lo[0], hi[1] - lo[1]);
    if diagonal == 0.0 {
        return 0.0;
    }
    math::hypot(p[main][0] - mean[0], p[main][1] - mean[1]) / diagonal
}

#[cfg(test)]
mod tests {
    use kosmeo_core::GraphInput;

    use super::*;

    #[test]
    fn a_planar_graph_starts_without_crossings_and_the_same_every_time() {
        let input = GraphInput::new(
            9,
            vec![
                [0, 1],
                [1, 2],
                [3, 4],
                [4, 5],
                [6, 7],
                [7, 8],
                [0, 3],
                [3, 6],
                [1, 4],
                [4, 7],
                [2, 5],
                [5, 8],
            ],
        );
        let graph = Graph::new(&input);
        let importance: Vec<f64> = (0..9).map(|v| if v == 4 { 1.0 } else { 0.5 }).collect();
        for centred in [true, false] {
            let p = planar(&graph, &importance, centred, 7, 55.0);
            assert_eq!(
                crossings(&p, &graph.edges(), &mut Budget::unlimited()),
                Some(0)
            );
            assert_eq!(p, planar(&graph, &importance, centred, 7, 55.0));
        }
    }

    #[test]
    fn components_are_packed_apart_and_isolated_nodes_placed() {
        // K5 (not planar), a triangle and an isolated node
        let mut edges: Vec<[u32; 2]> = (0..5)
            .flat_map(|a| (a + 1..5).map(move |b| [a, b]))
            .collect();
        edges.extend([[5, 6], [6, 7], [7, 5]]);
        let graph = Graph::new(&GraphInput::new(9, edges));
        let p = planar(&graph, &[1.0; 9], true, 1, 10.0);
        assert!(p.iter().flatten().all(|x| x.is_finite()));
        let right_of = |a: &[usize], b: &[usize]| {
            let low = a.iter().map(|&v| p[v][0]).fold(f64::INFINITY, f64::min);
            let high = b.iter().map(|&v| p[v][0]).fold(f64::NEG_INFINITY, f64::max);
            low >= high + 10.0
        };
        assert!(right_of(&[5, 6, 7], &[0, 1, 2, 3, 4]));
        assert!(right_of(&[8], &[5, 6, 7]));
        // K5 less one edge is drawn: one crossing at most
        assert!(crossings(&p, &graph.edges(), &mut Budget::unlimited()).unwrap() <= 1);
    }
}
