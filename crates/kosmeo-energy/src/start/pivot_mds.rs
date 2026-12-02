//! The pivot start (design section 5): Pivot MDS (Brandes and Pich 2006) on each component's hop distances to a few
//! pivots, refined by stress SGD (Zheng, Pawar and Goodman 2019) over each node's edges and pivots. O(k (n + m)) time
//! and O(k n) memory, so it serves the large graphs the spectral start crowds into one spot.

use kosmeo_core::math;
use std::collections::VecDeque;

use kosmeo_core::Graph;
use kosmeo_core::geometry::Point;
use kosmeo_core::pairs::PIVOTS;
use kosmeo_core::rng::Rng;

/// Rounds of stress SGD (Zheng et al. use 15 to 30).
const EPOCHS: u32 = 30;
/// The smallest step of the SGD schedule, against the largest at 1 / the smallest weight.
const LAST_STEP: f64 = 0.1;
/// Block power iterations for the two leading eigenvectors of the pivots' k x k matrix.
const POWER_ITERATIONS: u32 = 300;

/// Positions in hop units for every node: per component Pivot MDS from up to [`PIVOTS`] max-min pivots, then stress
/// SGD over the component's edges and pivot distances, the components packed left to right, the largest first, one
/// unit apart. `seed` orders the SGD's pairs.
pub fn pivot_mds(graph: &Graph, seed: u64) -> Vec<Point> {
    let n = graph.node_count();
    let mut p = vec![[0.0; 2]; n];
    // One index from graph nodes to component positions, reset after each component, so the work stays O(n) overall
    let mut local = vec![usize::MAX; n];
    let mut rng = Rng::new(seed);
    let mut x = 0.0;
    for nodes in graph.components() {
        for (i, &v) in nodes.iter().enumerate() {
            local[v] = i;
        }
        let placed = match nodes.len() {
            1 => vec![[0.0, 0.0]],
            2 => vec![[-0.5, 0.0], [0.5, 0.0]],
            _ => {
                let (pivots, distances) = pivot_distances(graph, &nodes, &local);
                let mut q = classical(&distances, pivots.len(), nodes.len());
                refine(graph, &nodes, &local, &pivots, &distances, &mut q, &mut rng);
                q
            }
        };
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for q in &placed {
            for axis in 0..2 {
                lo[axis] = lo[axis].min(q[axis]);
                hi[axis] = hi[axis].max(q[axis]);
            }
        }
        for (&v, q) in nodes.iter().zip(&placed) {
            p[v] = [q[0] - lo[0] + x, q[1] - f64::midpoint(lo[1], hi[1])];
            local[v] = usize::MAX;
        }
        x += hi[0] - lo[0] + 1.0;
    }
    p
}

/// Up to [`PIVOTS`] pivots chosen max-min inside the component (first its node of highest degree, lowest index on a
/// tie), as component positions, and their hop distances: `distances[j * size + i]`.
fn pivot_distances(graph: &Graph, nodes: &[usize], local: &[usize]) -> (Vec<usize>, Vec<f64>) {
    let size = nodes.len();
    let k = PIVOTS.min(size);
    let mut distances = vec![0.0; k * size];
    let mut nearest = vec![f64::INFINITY; size];
    let mut chosen = vec![false; size];
    let mut pivots = Vec::with_capacity(k);
    let mut next = (0..size).fold(0, |best, i| {
        if graph.degree(nodes[i]) > graph.degree(nodes[best]) {
            i
        } else {
            best
        }
    });
    let mut queue = VecDeque::new();
    for j in 0..k {
        pivots.push(next);
        chosen[next] = true;
        let row = &mut distances[j * size..(j + 1) * size];
        row.fill(f64::INFINITY);
        row[next] = 0.0;
        queue.push_back(next);
        while let Some(i) = queue.pop_front() {
            for &u in graph.neighbours(nodes[i]) {
                let u = local[u as usize];
                if row[u].is_infinite() {
                    row[u] = row[i] + 1.0;
                    queue.push_back(u);
                }
            }
        }
        for (near, &d) in nearest.iter_mut().zip(row.iter()) {
            *near = near.min(d);
        }
        next = (0..size)
            .filter(|&i| !chosen[i])
            .fold(usize::MAX, |best, i| {
                if best == usize::MAX || nearest[i] > nearest[best] {
                    i
                } else {
                    best
                }
            });
        if next == usize::MAX {
            break;
        }
    }
    (pivots, distances)
}

/// Pivot MDS: the double-centred squared distances C (size x k), the two leading eigenvectors of C^T C by block power
/// iteration from a fixed start, and each node at C v scaled by the eigenvalue's fourth root (so the axes keep their
/// proportions).
fn classical(distances: &[f64], k: usize, size: usize) -> Vec<Point> {
    let mut c: Vec<f64> = distances.iter().map(|d| d * d).collect();
    let row_mean: Vec<f64> = (0..size)
        .map(|i| (0..k).map(|j| c[j * size + i]).sum::<f64>() / k as f64)
        .collect();
    let column_mean: Vec<f64> = (0..k)
        .map(|j| c[j * size..(j + 1) * size].iter().sum::<f64>() / size as f64)
        .collect();
    let grand = column_mean.iter().sum::<f64>() / k as f64;
    for j in 0..k {
        for i in 0..size {
            c[j * size + i] = -0.5 * (c[j * size + i] - row_mean[i] - column_mean[j] + grand);
        }
    }
    let mut m = vec![0.0; k * k];
    for a in 0..k {
        for b in a..k {
            let dot: f64 = (0..size).map(|i| c[a * size + i] * c[b * size + i]).sum();
            m[a * k + b] = dot;
            m[b * k + a] = dot;
        }
    }
    let times = |v: &[f64]| -> Vec<f64> {
        (0..k)
            .map(|a| (0..k).map(|b| m[a * k + b] * v[b]).sum())
            .collect()
    };
    // A fixed start, the all-ones vector and a ramp, so the result is the same every run
    let mut block = [vec![1.0; k], (0..k).map(|j| j as f64).collect::<Vec<_>>()];
    orthonormalise(&mut block);
    for _ in 0..POWER_ITERATIONS {
        block = [times(&block[0]), times(&block[1])];
        orthonormalise(&mut block);
    }
    let rayleigh = |v: &[f64]| v.iter().zip(times(v)).map(|(a, b)| a * b).sum::<f64>();
    if rayleigh(&block[1]) > rayleigh(&block[0]) {
        block.swap(0, 1);
    }
    let axes: Vec<Vec<f64>> = block
        .iter()
        .map(|v| {
            let scale = rayleigh(v).max(1e-12).sqrt().sqrt();
            (0..size)
                .map(|i| (0..k).map(|j| c[j * size + i] * v[j]).sum::<f64>() / scale)
                .collect()
        })
        .collect();
    (0..size).map(|i| [axes[0][i], axes[1][i]]).collect()
}

/// Gram-Schmidt on the two vectors, each normalised; a second vector that vanishes is replaced by a fixed one.
fn orthonormalise(block: &mut [Vec<f64>; 2]) {
    let norm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let first = norm(&block[0]).max(1e-300);
    for x in &mut block[0] {
        *x /= first;
    }
    let dot: f64 = block[0].iter().zip(&block[1]).map(|(a, b)| a * b).sum();
    let [head, tail] = block;
    for (x, a) in tail.iter_mut().zip(head.iter()) {
        *x -= dot * a;
    }
    let second = norm(tail);
    if second < 1e-12 {
        // An alternating vector, made orthogonal to the first
        *tail = (0..tail.len())
            .map(|j| if j % 2 == 0 { 1.0 } else { -1.0 })
            .collect();
        let dot: f64 = head.iter().zip(tail.iter()).map(|(a, b)| a * b).sum();
        for (x, a) in tail.iter_mut().zip(head.iter()) {
            *x -= dot * a;
        }
    }
    let second = norm(tail).max(1e-300);
    for x in tail.iter_mut() {
        *x /= second;
    }
}

/// Stress SGD (Zheng et al.) over the component's edges (target 1) and each node's pivot distances: the nodes taken in a
/// seeded order each round, the step falling from 1 / the smallest weight to [`LAST_STEP`] over [`EPOCHS`] rounds. An
/// edge moves both its ends half way; a pivot pair moves only the node, so the pivots stay a stable frame.
fn refine(
    graph: &Graph,
    nodes: &[usize],
    local: &[usize],
    pivots: &[usize],
    distances: &[f64],
    q: &mut [Point],
    rng: &mut Rng,
) {
    let size = nodes.len();
    let longest = distances
        .iter()
        .copied()
        .filter(|d| d.is_finite())
        .fold(1.0, f64::max);
    let first = longest * longest;
    let decay = math::ln(first / LAST_STEP) / f64::from(EPOCHS - 1);
    let mut order: Vec<usize> = (0..size).collect();
    for epoch in 0..EPOCHS {
        let step = first * math::exp(-decay * f64::from(epoch));
        for i in (1..size).rev() {
            order.swap(i, rng.below(i + 1));
        }
        for &i in &order {
            for &u in graph.neighbours(nodes[i]) {
                let j = local[u as usize];
                if j > i {
                    pull(q, i, j, 1.0, step, true);
                }
            }
            for (row, &pivot) in pivots.iter().enumerate() {
                let target = distances[row * size + i];
                if pivot != i && target >= 2.0 && target.is_finite() {
                    pull(q, i, pivot, target, step, false);
                }
            }
        }
    }
}

/// One SGD step on the pair `i`, `j` towards distance `target`, weight `1 / target^2`: both ends move half the
/// correction, or with `both` false only `i` moves all of it.
fn pull(q: &mut [Point], i: usize, j: usize, target: f64, step: f64, both: bool) {
    let mu = (step / (target * target)).min(1.0);
    let mut delta = [q[i][0] - q[j][0], q[i][1] - q[j][1]];
    let mut length = math::hypot(delta[0], delta[1]);
    if length == 0.0 {
        // Two nodes on one spot part along a direction fixed by their indices
        let turn = (i * 7 + j * 13) as f64;
        delta = [math::cos(turn), math::sin(turn)];
        length = 1.0;
    }
    let r = mu * (length - target) / length;
    let share = if both { 0.5 } else { 1.0 };
    q[i] = [
        q[i][0] - share * r * delta[0],
        q[i][1] - share * r * delta[1],
    ];
    if both {
        q[j] = [
            q[j][0] + share * r * delta[0],
            q[j][1] + share * r * delta[1],
        ];
    }
}

#[cfg(test)]
mod tests {
    use kosmeo_core::{Graph, GraphInput};
    use kosmeo_test_graphs::{clustered, gnm};

    use super::*;

    /// The most nodes in one unit cell once the layout fills 4 cells per node (by the default shape's area, as the
    /// engine sizes it): how evenly a start fills its area, which is what the grid needs.
    fn fullest_cell(p: &[[f64; 2]]) -> usize {
        let scale = (4.0 * p.len() as f64 / kosmeo_core::Shape::default().area(p)).sqrt();
        let mut cells = std::collections::HashMap::new();
        for q in p {
            #[allow(
                clippy::cast_possible_truncation,
                reason = "test cell indices are small"
            )]
            let cell = ((q[0] * scale).floor() as i64, (q[1] * scale).floor() as i64);
            *cells.entry(cell).or_insert(0) += 1;
        }
        cells.into_values().max().unwrap_or(0)
    }

    #[test]
    fn the_pivot_start_spreads_the_ladders_random_graph() {
        // The spectral start puts 615 of these 1,000 nodes in one cell (49 on the clustered graph)
        let graph = Graph::new(&GraphInput::new(1_000, gnm(1_000, 4_000)));
        let p = pivot_mds(&graph, 7);
        assert!(p.iter().all(|q| q[0].is_finite() && q[1].is_finite()));
        assert!(fullest_cell(&p) <= 10, "{}", fullest_cell(&p));
    }

    #[test]
    fn the_pivot_start_spreads_the_clustered_graph_and_handles_loops_and_repeats() {
        let graph = Graph::new(&GraphInput::new(1_000, clustered(1_000, 4_000).edges));
        let p = pivot_mds(&graph, 7);
        assert!(fullest_cell(&p) <= 10, "{}", fullest_cell(&p));
    }

    #[test]
    fn the_pivot_start_is_deterministic_and_handles_small_and_split_graphs() {
        let input = GraphInput::new(7, vec![[0, 1], [1, 2], [2, 0], [3, 4]]);
        let graph = Graph::new(&input);
        let p = pivot_mds(&graph, 3);
        assert_eq!(p, pivot_mds(&graph, 3));
        assert_eq!(p.len(), 7);
        assert!(p.iter().all(|q| q[0].is_finite() && q[1].is_finite()));
        // Distinct nodes land on distinct spots
        for a in 0..7 {
            for b in a + 1..7 {
                assert_ne!(p[a], p[b], "{a} and {b}");
            }
        }
        assert_eq!(
            pivot_mds(&Graph::new(&GraphInput::new(0, vec![])), 3),
            Vec::<Point>::new()
        );
    }
}
