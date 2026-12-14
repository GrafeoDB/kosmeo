//! The measures of design section 9.1, filled into [`crate::output::Measures`], and the hard overlaps requirement 1
//! forbids. Ported from the lab's `measure` and `hard_overlaps` (`lab/energy.py`).

use crate::boxes::Boxes;
use crate::budget::Budget;
use crate::geometry::{Point, cos2, cross, point_segment, segment_segment};
use crate::graph::Graph;
use crate::grid::{Rect, Still, grow, segment_rect};
use crate::math;
use crate::output::Measures;
use crate::pairs::Pairs;
use crate::shape::Shape;
use std::f64::consts::TAU;

/// A node closer than its radius plus this to an edge it doesn't touch sits on that edge (the lab's `R + 3`).
pub const EDGE_CLEARANCE: f64 = 3.0;
/// Edges that neither meet nor cross and come closer than this are counted as too close.
pub const EDGE_EDGE_GAP: f64 = 4.0;
/// Edges at a node closer than this angle, in degrees, are counted as too close.
const MIN_ANGLE: f64 = 25.0;

/// The overlaps requirement 1 forbids: node boxes that clash, and nodes on an edge they don't touch. Spends
/// `budget`; once it runs out the count stops there, a lower bound.
pub fn hard_overlaps(p: &[Point], graph: &Graph, boxes: &Boxes, budget: &mut Budget) -> u32 {
    clashes(p, boxes, budget) + nodes_on_edges(p, &graph.edges(), boxes, budget)
}

/// Overlaps and nodes on edges as a renderer draws them, with nodes as circles of `radius`: two nodes overlap when
/// their centres are closer than the sum of their radii, and a node is on an edge it isn't an end of when the edge
/// passes closer to its centre than its radius; both strict, no margin, no captions. Returns `(overlaps, on edges)`.
/// This is the agreed as-drawn count (grafeo-ui's), unlike [`hard_overlaps`], which tests the projection's boxes.
pub fn drawn_overlaps(p: &[Point], radius: &[f64], edges: &[[u32; 2]]) -> (u32, u32) {
    // Each circle's bounding square, for the grid's candidates
    let rects: Vec<Rect> = p
        .iter()
        .zip(radius)
        .map(|(q, &r)| [q[0] - r, q[0] + r, q[1] - r, q[1] + r])
        .collect();
    let grid = grid_over(&rects);
    let mut overlaps = 0;
    for a in 0..p.len() {
        grid.visit(&rects[a], |b| {
            let b = b as usize;
            let apart = math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1]);
            overlaps += u32::from(b > a && apart < radius[a] + radius[b]);
        });
    }
    let reach = radius.iter().copied().fold(0.0, f64::max);
    let mut hits = 0;
    for &[a, b] in edges {
        let (a, b) = (a as usize, b as usize);
        grid.visit(&grow(segment_rect(p[a], p[b]), reach), |v| {
            let v = v as usize;
            hits += u32::from(v != a && v != b && point_segment(p[v], p[a], p[b]) < radius[v]);
        });
    }
    (overlaps, hits)
}

/// The number of crossing edge pairs, or `None` when `budget` runs out first.
pub fn crossings(p: &[Point], edges: &[[u32; 2]], budget: &mut Budget) -> Option<u32> {
    let mut count = 0;
    edge_pairs(edge_rects(p, edges), 0.0, budget, |one, others| {
        let first = edges[one];
        let [pa, pb] = [p[first[0] as usize], p[first[1] as usize]];
        for &other in others {
            let second = edges[other as usize];
            if !first.iter().any(|end| second.contains(end)) {
                let [pc, pd] = [p[second[0] as usize], p[second[1] as usize]];
                count += u32::from(cross(pa, pb, pc, pd));
            }
        }
    });
    (!budget.ran_out()).then_some(count)
}

/// Whether the boxes of nodes `a` and `b` overlap.
pub fn boxes_clash(p: &[Point], boxes: &Boxes, a: usize, b: usize) -> bool {
    let [left_a, right_a, top_a, bottom_a] = boxes.extent(a, p[a]);
    let [left_b, right_b, top_b, bottom_b] = boxes.extent(b, p[b]);
    left_a < right_b
        && left_b < right_a
        && (p[a][1] - p[b][1]).abs() < (bottom_a - top_a + bottom_b - top_b) / 2.0
}

/// Every node's box and every edge's bounding box, for the grids.
fn node_rects(p: &[Point], boxes: &Boxes) -> Vec<Rect> {
    (0..p.len()).map(|v| boxes.extent(v, p[v])).collect()
}

fn edge_rects(p: &[Point], edges: &[[u32; 2]]) -> Vec<Rect> {
    edges
        .iter()
        .map(|&[a, b]| segment_rect(p[a as usize], p[b as usize]))
        .collect()
}

/// A grid over `rects` with cells their mean width or height, whichever is larger (at least 1).
fn grid_over(rects: &[Rect]) -> Still {
    let n = rects.len().max(1) as f64;
    let cell = rects
        .iter()
        .map(|r| (r[1] - r[0]).max(r[3] - r[2]))
        .sum::<f64>()
        / n;
    Still::new(rects, cell.max(1.0))
}

fn clashes(p: &[Point], boxes: &Boxes, budget: &mut Budget) -> u32 {
    let rects = node_rects(p, boxes);
    let grid = grid_over(&rects);
    let mut count = 0;
    for a in 0..p.len() {
        if budget.ran_out() {
            break;
        }
        grid.visit(&rects[a], |b| {
            let b = b as usize;
            count += u32::from(budget.spend(1) && b > a && boxes_clash(p, boxes, a, b));
        });
    }
    count
}

fn nodes_on_edges(p: &[Point], edges: &[[u32; 2]], boxes: &Boxes, budget: &mut Budget) -> u32 {
    let rects = node_rects(p, boxes);
    let grid = grid_over(&rects);
    let reach = boxes.radius.iter().copied().fold(0.0, f64::max) + boxes.clearance;
    let mut count = 0;
    for &[a, b] in edges {
        if budget.ran_out() {
            break;
        }
        let (a, b) = (a as usize, b as usize);
        let query = grow(segment_rect(p[a], p[b]), reach);
        grid.visit(&query, |v| {
            let v = v as usize;
            count += u32::from(
                budget.spend(1)
                    && v != a
                    && v != b
                    && point_segment(p[v], p[a], p[b]) < boxes.radius[v] + boxes.clearance,
            );
        });
    }
    count
}

/// Calls `pairs(i, js)` for every edge `i`, in order, with the later edges `j > i`, in no particular order, whose
/// bounding boxes `rects` meet once `i`'s is grown by `by`. Each candidate (the earlier edges and `i` itself too)
/// spends one check of `budget`; once it runs out, no further edge starts. The first edge is done whatever it costs: on
/// a large graph its candidates alone can pass the budget, and nothing done would be reported as nothing found. Returns
/// how many edges `i` were done in full.
pub(crate) fn edge_pairs(
    rects: Vec<Rect>,
    by: f64,
    budget: &mut Budget,
    mut pairs: impl FnMut(usize, &[u32]),
) -> usize {
    let grid = grid_over(&rects);
    let mut near = Vec::new();
    for (i, &rect) in (0..).zip(&rects) {
        let seen = grid.later(&grow(rect, by), i, &mut near);
        if !budget.spend(seen) && i > 0 {
            return i as usize;
        }
        pairs(i as usize, &near);
    }
    rects.len()
}

/// Edges through each node's caption, its own edges included.
fn captions(p: &[Point], edges: &[[u32; 2]], boxes: &Boxes, budget: &mut Budget) -> u32 {
    let rects = edge_rects(p, edges);
    let grid = grid_over(&rects);
    let mut count = 0;
    for v in 0..p.len() {
        let [width, height] = boxes.caption[v];
        if width > 0.0 && !budget.ran_out() {
            let start = [p[v][0] + boxes.caption_gap, p[v][1]];
            let end = [start[0] + width, start[1]];
            grid.visit(&grow(segment_rect(start, end), height / 2.0), |e| {
                let [a, b] = edges[e as usize];
                count += u32::from(
                    budget.spend(1)
                        && segment_segment(start, end, p[a as usize], p[b as usize]) < height / 2.0,
                );
            });
        }
    }
    count
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "measures are reported in f32; every value is a count, an angle, a ratio or an area far inside its range"
)]
fn narrow(value: f64) -> f32 {
    value as f32
}

fn count_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// Measures a layout drawn at `p` (design section 9.1). Lengths and areas are in units of `edge_length` (L); the
/// shape decides how the area is measured. `centre` and `sibling` are left at 0: they need the energy's importance
/// and edge types. `pairs` are the pairs stress compares (see [`Pairs`]), passed in so a caller that keeps them doesn't
/// build them twice. The counts spend `budget`; once it runs out, crossings are extrapolated from the share of edge pairs
/// counted, the other counts stop where they are, and [`Measures::partial`] is set.
pub fn measure(
    p: &[Point],
    graph: &Graph,
    pairs: &Pairs,
    boxes: &Boxes,
    shape: Shape,
    edge_length: f64,
    budget: &mut Budget,
) -> Measures {
    let n = p.len();
    let edges = graph.edges();
    let mut m = Measures {
        min_cross_angle: 90.0,
        median_cross_angle: 90.0,
        ..Measures::default()
    };
    if n == 0 {
        return m;
    }
    let unit2 = edge_length * edge_length;
    measure_areas(&mut m, p, shape, unit2);
    // Half the budget for the hard overlaps, which decide the missed goals; crossings, which can be extrapolated, get
    // the other half and whatever the overlaps leave
    let mut overlaps = budget.split(0.5);
    m.node_overlaps = clashes(p, boxes, &mut overlaps);
    m.node_edge = nodes_on_edges(p, &edges, boxes, &mut overlaps);
    m.caption = captions(p, &edges, boxes, &mut overlaps);
    budget.reclaim(&overlaps);
    measure_crossings(&mut m, p, &edges, boxes.edge_gap, budget);
    m.partial = overlaps.ran_out() || budget.ran_out();
    measure_angles(&mut m, p, graph);
    measure_lengths(&mut m, p, graph, pairs, &edges, edge_length);
    m
}

/// The angles between neighbouring edges of each node: how many are below [`MIN_ANGLE`], and the angular resolution.
fn measure_angles(m: &mut Measures, p: &[Point], graph: &Graph) {
    let (mut shares, mut counted) = (0.0, 0_u32);
    let mut turns: Vec<f64> = Vec::new();
    for v in 0..p.len() {
        let around = graph.neighbours(v);
        if around.len() < 2 {
            continue;
        }
        turns.clear();
        turns.extend(
            around
                .iter()
                .map(|&u| math::atan2(p[u as usize][1] - p[v][1], p[u as usize][0] - p[v][0])),
        );
        turns.sort_by(f64::total_cmp);
        let wrap = turns[0] + TAU - turns[turns.len() - 1];
        let mut least = wrap;
        for gap in turns.windows(2).map(|w| w[1] - w[0]).chain([wrap]) {
            m.angle += u32::from(gap.to_degrees() < MIN_ANGLE);
            least = least.min(gap);
        }
        shares += least * around.len() as f64 / TAU;
        counted += 1;
    }
    m.angular_resolution = if counted > 0 {
        narrow(shares / f64::from(counted))
    } else {
        1.0
    };
}

/// The bounding box per node, and the shape's area per node with the farthest gauge and the share beyond 1.
fn measure_areas(m: &mut Measures, p: &[Point], shape: Shape, unit2: f64) {
    let n = p.len() as f64;
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in p {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    m.box_area = narrow((hi[0] - lo[0]) * (hi[1] - lo[1]) / n / unit2);
    let centre = [
        p.iter().map(|q| q[0]).sum::<f64>() / n,
        p.iter().map(|q| q[1]).sum::<f64>() / n,
    ];
    let gauges: Vec<f64> = p
        .iter()
        .map(|q| shape.gauge(q[0] - centre[0], q[1] - centre[1]))
        .collect();
    let area = 2.0 * gauges.iter().map(|g| g * g).sum::<f64>() / n;
    if p.len() > 1 && area > 0.0 {
        m.area = narrow(area / n / unit2);
        let scale = area.sqrt();
        m.g_max = narrow(gauges.iter().fold(0.0_f64, |top, g| top.max(g / scale)));
        m.outside = narrow(gauges.iter().filter(|&&g| g / scale > 1.0).count() as f64 / n);
    }
}

/// Crossings, their angles and shallowness, and edge pairs that come too close without crossing or meeting. When the
/// budget runs out after `k` of `m` edges, the counts are divided by the share of pairs covered, `1 - ((m - k) / m)^2`.
fn measure_crossings(
    m: &mut Measures,
    p: &[Point],
    edges: &[[u32; 2]],
    gap: f64,
    budget: &mut Budget,
) {
    let mut angles = Vec::new();
    let mut shallowness = 0.0;
    let mut crossed = Vec::new();
    let done = edge_pairs(edge_rects(p, edges), gap, budget, |one, others| {
        let first = edges[one];
        let [pa, pb] = [p[first[0] as usize], p[first[1] as usize]];
        crossed.clear();
        for &other in others {
            let second = edges[other as usize];
            if first.iter().any(|end| second.contains(end)) {
                continue;
            }
            let [pc, pd] = [p[second[0] as usize], p[second[1] as usize]];
            if cross(pa, pb, pc, pd) {
                crossed.push(other);
            } else if segment_segment(pa, pb, pc, pd) < gap {
                m.edge_edge = m.edge_edge.saturating_add(1);
            }
        }
        // A caller's larger budget may count past a u32 on a large graph
        m.crossings = m.crossings.saturating_add(count_u32(crossed.len()));
        // In the order of the all-pairs loop, so the sum comes out the same
        crossed.sort_unstable();
        for &other in &crossed {
            let [pc, pd] = edges[other as usize].map(|end| p[end as usize]);
            let shallow = cos2(pa, pb, pc, pd).clamp(0.0, 1.0);
            angles.push(math::acos(shallow.sqrt()).to_degrees());
            shallowness += shallow;
        }
    });
    if done < edges.len() {
        let left = (edges.len() - done) as f64 / edges.len() as f64;
        let covered = (1.0 - left * left).max(1e-9);
        let scale = |count: u32| -> u32 {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a count estimate, rounded, far inside u32"
            )]
            let scaled = (f64::from(count) / covered).round() as u32;
            scaled
        };
        m.crossings = scale(m.crossings);
        m.edge_edge = scale(m.edge_edge);
        shallowness /= covered;
    }
    m.shallowness = narrow(shallowness);
    if !angles.is_empty() {
        m.min_cross_angle = narrow(angles.iter().copied().fold(f64::INFINITY, f64::min));
        let mid = angles.len() / 2;
        let odd = angles.len() % 2 == 1;
        let (below, &mut upper, _) = angles.select_nth_unstable_by(mid, f64::total_cmp);
        let median = if odd {
            upper
        } else {
            f64::midpoint(below.iter().copied().fold(0.0, f64::max), upper)
        };
        m.median_cross_angle = narrow(median);
    }
}

/// Edge lengths, their spread, and stress: drawn distance at the mean edge length against hop distance.
fn measure_lengths(
    m: &mut Measures,
    p: &[Point],
    graph: &Graph,
    pairs: &Pairs,
    edges: &[[u32; 2]],
    edge_length: f64,
) {
    if edges.is_empty() {
        return;
    }
    let distance = |a: usize, b: usize| math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1]);
    let lengths: Vec<f64> = edges
        .iter()
        .map(|&[a, b]| distance(a as usize, b as usize))
        .collect();
    let count = lengths.len() as f64;
    let total: f64 = lengths.iter().sum();
    let mean = total / count;
    m.length_sum = narrow(total / edge_length);
    m.length_mean = narrow(mean / edge_length);
    m.length_sq = narrow(
        lengths
            .iter()
            .map(|l| math::powi(l / edge_length, 2))
            .sum::<f64>(),
    );
    if mean <= 0.0 {
        return;
    }
    let variance = lengths.iter().map(|l| math::powi(l - mean, 2)).sum::<f64>() / count;
    m.spread = narrow(variance.sqrt() / mean);
    let n = p.len();
    let (mut sum, mut counted) = (0.0, 0_u32);
    for a in 0..n {
        pairs.each(graph, a, |b, hop| {
            if b > a {
                let hop = f64::from(hop);
                sum += math::powi((distance(a, b) / mean - hop) / hop, 2);
                counted += 1;
            }
        });
    }
    if counted > 0 {
        m.stress = narrow(sum / f64::from(counted));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::GraphInput;
    use crate::shape::Shape;

    #[test]
    fn drawn_overlaps_test_circles_strictly() {
        // 0 and 1 overlap (centres 9 apart, radii 5 + 5); 1 and 2 only touch (10 apart); 3 and 4 overlap as squares
        // but not as circles (8 apart per axis, 11.3 on the diagonal)
        let p = [
            [0.0, 0.0],
            [9.0, 0.0],
            [19.0, 0.0],
            [100.0, 100.0],
            [108.0, 108.0],
        ];
        let radius = [5.0; 5];
        assert_eq!(drawn_overlaps(&p, &radius, &[]), (1, 0));
        // An edge from (0, 50) to (40, 50): node 5 at 4.9 below it is on it, node 6 at 5.0 isn't, and the edge's
        // own ends never are
        let p = [
            [0.0, 50.0],
            [40.0, 50.0],
            [200.0, 0.0],
            [300.0, 0.0],
            [400.0, 0.0],
            [20.0, 45.1],
            [30.0, 55.0],
        ];
        let radius = [5.0; 7];
        assert_eq!(drawn_overlaps(&p, &radius, &[[0, 1]]), (0, 1));
    }

    fn setup(n: u32, edges: Vec<[u32; 2]>) -> (Graph, Boxes) {
        let input = GraphInput::new(n, edges);
        (
            Graph::new(&input),
            Boxes::new(&input, &crate::options::Tuning::DEFAULT),
        )
    }

    /// The counts as they were before the grid: every pair checked. The reference the grid must equal.
    mod reference {
        use super::super::*;

        pub fn clashes(p: &[Point], boxes: &Boxes) -> u32 {
            let mut count = 0;
            for a in 0..p.len() {
                for b in a + 1..p.len() {
                    count += u32::from(boxes_clash(p, boxes, a, b));
                }
            }
            count
        }

        pub fn nodes_on_edges(p: &[Point], edges: &[[u32; 2]], boxes: &Boxes) -> u32 {
            let mut count = 0;
            for &[a, b] in edges {
                let (a, b) = (a as usize, b as usize);
                for v in (0..p.len()).filter(|&v| v != a && v != b) {
                    count += u32::from(
                        point_segment(p[v], p[a], p[b]) < boxes.radius[v] + EDGE_CLEARANCE,
                    );
                }
            }
            count
        }

        pub fn captions(p: &[Point], edges: &[[u32; 2]], boxes: &Boxes) -> u32 {
            let mut count = 0;
            for v in 0..p.len() {
                let [width, height] = boxes.caption[v];
                if width > 0.0 {
                    let start = [p[v][0] + crate::boxes::CAPTION_GAP, p[v][1]];
                    let end = [start[0] + width, start[1]];
                    count += count_u32(
                        edges
                            .iter()
                            .filter(|&&[a, b]| {
                                segment_segment(start, end, p[a as usize], p[b as usize])
                                    < height / 2.0
                            })
                            .count(),
                    );
                }
            }
            count
        }

        /// Crossings, edge_edge, shallowness and the sorted angles.
        pub fn crossings(p: &[Point], edges: &[[u32; 2]]) -> (u32, u32, f64, Vec<f64>) {
            let (mut crossings, mut close, mut shallowness, mut angles) = (0, 0, 0.0, Vec::new());
            for (i, &[a, b]) in edges.iter().enumerate() {
                let (pa, pb) = (p[a as usize], p[b as usize]);
                for &[c, d] in &edges[i + 1..] {
                    if a == c || a == d || b == c || b == d {
                        continue;
                    }
                    let (pc, pd) = (p[c as usize], p[d as usize]);
                    if cross(pa, pb, pc, pd) {
                        let shallow = cos2(pa, pb, pc, pd).clamp(0.0, 1.0);
                        crossings += 1;
                        angles.push(math::acos(shallow.sqrt()).to_degrees());
                        shallowness += shallow;
                    } else if segment_segment(pa, pb, pc, pd) < EDGE_EDGE_GAP {
                        close += 1;
                    }
                }
            }
            angles.sort_by(f64::total_cmp);
            (crossings, close, shallowness, angles)
        }
    }

    /// A random graph with captions on most nodes, crowded so many pairs overlap or cross.
    fn crowded(seed: u64, n: u32, m: usize, side: f64) -> (Vec<Point>, Graph, Boxes) {
        let mut rng = crate::rng::Rng::new(seed);
        let edges = (0..m)
            .map(|_| {
                [rng.below(n as usize), rng.below(n as usize)]
                    .map(|x| u32::try_from(x).expect("below n"))
            })
            .collect();
        #[allow(
            clippy::cast_possible_truncation,
            reason = "test captions are small widths"
        )]
        let caption = (0..n)
            .map(|_| {
                let w = rng.next_f64();
                [if w < 0.3 { 0.0 } else { (w * 120.0) as f32 }, 12.0]
            })
            .collect();
        let input = GraphInput {
            caption: Some(caption),
            ..GraphInput::new(n, edges)
        };
        let p = (0..n)
            .map(|_| [rng.next_f64() * side, rng.next_f64() * side])
            .collect();
        (
            p,
            Graph::new(&input),
            Boxes::new(&input, &crate::options::Tuning::DEFAULT),
        )
    }

    #[test]
    fn a_spent_budget_marks_the_measures_partial_and_estimates_crossings() {
        let (p, graph, boxes) = crowded(6, 400, 1_600, 2_000.0);
        let pairs = Pairs::all(&graph);
        let exact = measure(
            &p,
            &graph,
            &pairs,
            &boxes,
            Shape::Circle,
            55.0,
            &mut Budget::unlimited(),
        );
        assert!(!exact.partial);
        assert!(exact.crossings > 10_000, "{}", exact.crossings);
        let mut budget = Budget::new(40_000);
        let cut = measure(&p, &graph, &pairs, &boxes, Shape::Circle, 55.0, &mut budget);
        assert!(budget.ran_out() && cut.partial);
        let error = (f64::from(cut.crossings) / f64::from(exact.crossings) - 1.0).abs();
        assert!(error < 0.3, "{} against {}", cut.crossings, exact.crossings);
        // Less than the first edge takes: an estimate still, not 0
        let mut budget = Budget::new(100);
        let cut = measure(&p, &graph, &pairs, &boxes, Shape::Circle, 55.0, &mut budget);
        assert!(cut.partial && cut.crossings > 0);
    }

    #[test]
    fn the_counts_equal_checking_every_pair() {
        for (seed, side) in [(1, 300.0), (2, 1500.0), (3, 50.0)] {
            let (p, graph, boxes) = crowded(seed, 150, 260, side);
            let edges = graph.edges();
            let m = measure(
                &p,
                &graph,
                &Pairs::all(&graph),
                &boxes,
                Shape::Circle,
                55.0,
                &mut Budget::unlimited(),
            );
            let (crossings, close, shallowness, angles) = reference::crossings(&p, &edges);
            assert_eq!(m.node_overlaps, reference::clashes(&p, &boxes));
            assert_eq!(m.node_edge, reference::nodes_on_edges(&p, &edges, &boxes));
            assert_eq!(m.caption, reference::captions(&p, &edges, &boxes));
            assert_eq!((m.crossings, m.edge_edge), (crossings, close));
            assert_eq!(m.shallowness, narrow(shallowness));
            if let Some(&least) = angles.first() {
                assert_eq!(m.min_cross_angle, narrow(least));
            }
            assert!(
                m.crossings > 0 && m.node_overlaps > 0,
                "the layout must be crowded"
            );
        }
    }

    fn resolution(n: u32, edges: Vec<[u32; 2]>, p: &[Point]) -> f32 {
        let (graph, boxes) = setup(n, edges);
        let pairs = Pairs::all(&graph);
        // Not a count, so a spent budget doesn't touch it
        let m = measure(
            p,
            &graph,
            &pairs,
            &boxes,
            Shape::Circle,
            55.0,
            &mut Budget::new(0),
        );
        m.angular_resolution
    }

    #[test]
    fn angular_resolution_is_the_smallest_angle_over_the_even_one() {
        let close = |got: f32, want: f32| assert!((got - want).abs() < 1e-6, "{got}, not {want}");
        // A cross: four edges at 90 degrees, the even share of four; its leaves have one neighbour and don't count
        let star = || vec![[0, 1], [0, 2], [0, 3], [0, 4]];
        let cross = [
            [0.0, 0.0],
            [50.0, 0.0],
            [0.0, 80.0],
            [-50.0, 0.0],
            [0.0, -20.0],
        ];
        close(resolution(5, star(), &cross), 1.0);
        // One arm turned to 45 degrees from the next: half the even share
        let mut bent = cross;
        bent[2] = [30.0, 30.0];
        close(resolution(5, star(), &bent), 0.5);
        // Either side of the turn from 180 to -180 degrees: 90 degrees between two edges, whose even share is 180
        let wrap = [[0.0, 0.0], [-10.0, 10.0], [-10.0, -10.0]];
        close(resolution(3, vec![[0, 1], [0, 2]], &wrap), 0.5);
        // A right triangle with equal legs: 90, 45 and 45 degrees of 180
        let triangle = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        close(
            resolution(3, vec![[0, 1], [1, 2], [2, 0]], &triangle),
            1.0 / 3.0,
        );
        // Two edges on top of each other, and no node with two neighbours
        let folded = [[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]];
        close(resolution(3, vec![[0, 1], [0, 2]], &folded), 0.0);
        close(resolution(2, vec![[0, 1]], &folded[..2]), 1.0);
    }

    #[test]
    fn two_boxes_on_top_of_each_other_clash() {
        let (graph, boxes) = setup(2, vec![]);
        assert_eq!(
            hard_overlaps(
                &[[0.0, 0.0], [3.0, 1.0]],
                &graph,
                &boxes,
                &mut Budget::unlimited()
            ),
            1
        );
        assert_eq!(
            hard_overlaps(
                &[[0.0, 0.0], [30.0, 0.0]],
                &graph,
                &boxes,
                &mut Budget::unlimited()
            ),
            0
        );
    }

    #[test]
    fn a_node_on_a_foreign_edge_counts_once() {
        let (graph, boxes) = setup(3, vec![[0, 1]]);
        let p = [[0.0, 0.0], [200.0, 0.0], [100.0, 5.0]];
        assert_eq!(
            hard_overlaps(&p, &graph, &boxes, &mut Budget::unlimited()),
            1
        );
    }

    #[test]
    fn a_square_crossing_has_shallowness_zero_and_angle_90() {
        let (graph, boxes) = setup(4, vec![[0, 1], [2, 3]]);
        let p = [[0.0, 0.0], [200.0, 0.0], [100.0, -100.0], [100.0, 100.0]];
        let m = measure(
            &p,
            &graph,
            &Pairs::all(&graph),
            &boxes,
            Shape::Circle,
            55.0,
            &mut Budget::unlimited(),
        );
        assert_eq!(m.crossings, 1);
        assert!(m.shallowness.abs() < 1e-6);
        assert!((m.min_cross_angle - 90.0).abs() < 1e-3);
    }

    #[test]
    fn stress_is_zero_for_a_path_drawn_straight() {
        let (graph, boxes) = setup(4, vec![[0, 1], [1, 2], [2, 3]]);
        let p = [[0.0, 0.0], [55.0, 0.0], [110.0, 0.0], [165.0, 0.0]];
        let m = measure(
            &p,
            &graph,
            &Pairs::all(&graph),
            &boxes,
            Shape::Circle,
            55.0,
            &mut Budget::unlimited(),
        );
        assert!(m.stress.abs() < 1e-9);
        assert!((m.length_sum - 3.0).abs() < 1e-6);
        assert!(m.spread.abs() < 1e-9);
        // Edges of 10 and 30: a deviation of 10 on a mean of 20
        let (graph, boxes) = setup(3, vec![[0, 1], [1, 2]]);
        let m = measure(
            &[[0.0, 0.0], [10.0, 0.0], [10.0, 30.0]],
            &graph,
            &Pairs::all(&graph),
            &boxes,
            Shape::Circle,
            55.0,
            &mut Budget::unlimited(),
        );
        assert!((m.spread - 0.5).abs() < 1e-6, "{}", m.spread);
    }

    #[test]
    fn area_of_an_even_grid_matches_its_shape() {
        // 40 x 40 points evenly over a square of side 40 * 55: area per node 1 L^2
        let mut p = Vec::new();
        for i in 0..40 {
            for j in 0..40 {
                p.push([55.0 * (f64::from(i) + 0.5), 55.0 * (f64::from(j) + 0.5)]);
            }
        }
        let (graph, boxes) = setup(1600, vec![]);
        let m = measure(
            &p,
            &graph,
            &Pairs::all(&graph),
            &boxes,
            Shape::Square,
            55.0,
            &mut Budget::unlimited(),
        );
        assert!((m.area - 1.0).abs() < 0.02, "{}", m.area);
    }

    #[test]
    fn coincident_nodes_give_finite_measures() {
        let (graph, boxes) = setup(3, vec![[0, 1], [1, 2]]);
        let m = measure(
            &[[5.0, 5.0]; 3],
            &graph,
            &Pairs::all(&graph),
            &boxes,
            Shape::Circle,
            55.0,
            &mut Budget::unlimited(),
        );
        for value in [m.stress, m.area, m.g_max, m.outside, m.spread, m.length_sum] {
            assert!(value.is_finite());
        }
    }
}
