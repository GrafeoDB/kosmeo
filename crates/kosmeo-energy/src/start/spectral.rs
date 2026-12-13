//! The spectral start (design section 5): Hall's quadratic placement. The positions that minimise the sum of squared
//! edge lengths at a fixed spread (each axis centred, unit variance, the axes orthogonal) are the Laplacian's
//! eigenvectors 2 and 3.

use kosmeo_core::Graph;
use kosmeo_core::geometry::Point;
use kosmeo_core::math;
use kosmeo_core::rng::Rng;

/// Components this size or smaller use the exact dense solver; larger ones the sparse power iteration.
const EXACT_UP_TO: usize = 200;
/// Power iterations for a large component: fixed, so the result needs no clock and is the same every run. On trees and
/// other graphs with many small eigenvalues they end on a mix of the lowest eigenvectors, not on the 2nd and 3rd. That
/// mix is the better start: the converged pair puts whole branches on one line, and `springs` crossed more from it (a
/// binary tree of 511 nodes 22 to 59, 495 languages 6,354 to 6,846, means of 3 seeds).
const POWER_ITERATIONS: u32 = 3000;
/// Components within this share of the largest count as tied for it, so the last bits don't choose an axis's sign.
const TIED: f64 = 1e-6;

/// Spectral positions for every node: per component the Laplacian's eigenvectors 2 and 3, centred, unit variance
/// per axis, each sign fixed so its largest absolute component is positive, the spread grown by the square root of the
/// component's size (so every component has the same area per node), and the components packed left to right, the
/// largest first, one unit apart. Nodes with the same neighbours land on one spot; the energy or the projection
/// separates them.
pub fn spectral(graph: &Graph) -> Vec<Point> {
    let mut p = vec![[0.0; 2]; graph.node_count()];
    let mut x = 0.0;
    for nodes in graph.components() {
        let k = nodes.len();
        let mut placed: Vec<Point> = match k {
            1 => vec![[0.0, 0.0]],
            2 => vec![[-1.0, 0.0], [1.0, 0.0]],
            _ => {
                let mut axes = if k <= EXACT_UP_TO {
                    smallest_by_jacobi(graph, &nodes)
                } else {
                    smallest_by_power(graph, &nodes)
                };
                for axis in &mut axes {
                    standardise(axis);
                }
                (0..k).map(|i| [axes[0][i], axes[1][i]]).collect()
            }
        };
        let grow = (k as f64).sqrt();
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for q in &mut placed {
            for axis in 0..2 {
                q[axis] *= grow;
                lo[axis] = lo[axis].min(q[axis]);
                hi[axis] = hi[axis].max(q[axis]);
            }
        }
        for (&v, q) in nodes.iter().zip(&placed) {
            p[v] = [q[0] - lo[0] + x, q[1] - f64::midpoint(lo[1], hi[1])];
        }
        x += hi[0] - lo[0] + 1.0;
    }
    p
}

/// Fixes the sign (the largest absolute component positive, the first one of those [`TIED`]), then centres the axis and
/// gives it unit variance.
fn standardise(axis: &mut [f64]) {
    let most = axis
        .iter()
        .fold(0.0, |most: f64, value| most.max(value.abs()));
    let top = axis
        .iter()
        .position(|value| value.abs() >= most * (1.0 - TIED))
        .unwrap_or(0);
    if axis[top] < 0.0 {
        for value in axis.iter_mut() {
            *value = -*value;
        }
    }
    let n = axis.len() as f64;
    let mean = axis.iter().sum::<f64>() / n;
    let sd = (axis
        .iter()
        .map(|value| math::powi(value - mean, 2))
        .sum::<f64>()
        / n)
        .sqrt()
        .max(1e-12);
    for value in axis.iter_mut() {
        *value = (*value - mean) / sd;
    }
}

/// Position of each node of the component in `nodes`.
fn local_index(graph: &Graph, nodes: &[usize]) -> Vec<usize> {
    let mut index = vec![usize::MAX; graph.node_count()];
    for (i, &v) in nodes.iter().enumerate() {
        index[v] = i;
    }
    index
}

/// The eigenvectors of the component's Laplacian for its 2nd and 3rd smallest eigenvalues, exactly, by cyclic Jacobi
/// rotations on the dense matrix. Fine up to a few hundred nodes; the test reference for [`smallest_by_power`].
pub(crate) fn smallest_by_jacobi(graph: &Graph, nodes: &[usize]) -> [Vec<f64>; 2] {
    let size = nodes.len();
    let index = local_index(graph, nodes);
    let mut matrix = vec![vec![0.0; size]; size];
    for (row, &v) in nodes.iter().enumerate() {
        matrix[row][row] = graph.degree(v) as f64;
        for &u in graph.neighbours(v) {
            matrix[row][index[u as usize]] = -1.0;
        }
    }
    let mut vectors: Vec<Vec<f64>> = (0..size)
        .map(|row| {
            (0..size)
                .map(|column| f64::from(u8::from(row == column)))
                .collect()
        })
        .collect();
    let scale: f64 = (0..size)
        .map(|row| math::powi(matrix[row][row], 2))
        .sum::<f64>()
        .max(1.0);
    for _sweep in 0..100 {
        let off: f64 = (0..size)
            .flat_map(|row| {
                (0..size)
                    .filter(move |&column| column != row)
                    .map(move |column| (row, column))
            })
            .map(|(row, column)| math::powi(matrix[row][column], 2))
            .sum();
        if off < 1e-26 * scale {
            break;
        }
        for first in 0..size {
            for second in first + 1..size {
                if matrix[first][second] == 0.0 {
                    continue;
                }
                // The rotation that zeroes matrix[first][second]
                let theta =
                    (matrix[second][second] - matrix[first][first]) / (2.0 * matrix[first][second]);
                let tangent = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let cosine = 1.0 / (tangent * tangent + 1.0).sqrt();
                let sine = tangent * cosine;
                let rotate = |pair: (f64, f64)| {
                    (
                        cosine * pair.0 - sine * pair.1,
                        sine * pair.0 + cosine * pair.1,
                    )
                };
                for row in &mut matrix {
                    (row[first], row[second]) = rotate((row[first], row[second]));
                }
                for column in 0..size {
                    (matrix[first][column], matrix[second][column]) =
                        rotate((matrix[first][column], matrix[second][column]));
                }
                for row in &mut vectors {
                    (row[first], row[second]) = rotate((row[first], row[second]));
                }
            }
        }
    }
    let mut order: Vec<usize> = (0..size).collect();
    kosmeo_core::sort::nodes(&mut order, &mut |left, right| {
        matrix[left][left]
            .total_cmp(&matrix[right][right])
            .then(left.cmp(&right))
    });
    [order[1], order[2]].map(|column| vectors.iter().map(|row| row[column]).collect())
}

/// The same two eigenvectors by a shifted, deflated block power iteration on the sparse Laplacian: `c I - L` with `c`
/// its Gershgorin bound turns the smallest eigenvalues into the largest; the constant vector (eigenvalue 0) is projected
/// out every round; the two vectors are orthonormalised by Gram-Schmidt; a fixed number of rounds; and a final 2 by 2
/// Rayleigh-Ritz step orders the pair.
pub(crate) fn smallest_by_power(graph: &Graph, nodes: &[usize]) -> [Vec<f64>; 2] {
    let k = nodes.len();
    let index = local_index(graph, nodes);
    let shift = 2.0 * nodes.iter().map(|&v| graph.degree(v)).max().unwrap_or(0) as f64;
    let laplacian = |x: &[f64]| -> Vec<f64> {
        nodes
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                graph.degree(v) as f64 * x[i]
                    - graph
                        .neighbours(v)
                        .iter()
                        .map(|&u| x[index[u as usize]])
                        .sum::<f64>()
            })
            .collect()
    };
    let mut rng = Rng::new(1);
    let mut block: [Vec<f64>; 2] =
        std::array::from_fn(|_| (0..k).map(|_| rng.next_f64() - 0.5).collect());
    orthonormalise(&mut block);
    for _round in 0..POWER_ITERATIONS {
        for x in &mut block {
            let lx = laplacian(x);
            for (value, l) in x.iter_mut().zip(lx) {
                *value = shift * *value - l;
            }
        }
        orthonormalise(&mut block);
    }
    // Rayleigh-Ritz: the 2 by 2 Laplacian on the block, diagonalised, orders the two vectors
    let lx = [laplacian(&block[0]), laplacian(&block[1])];
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let (b00, b01, b11) = (
        dot(&block[0], &lx[0]),
        dot(&block[0], &lx[1]),
        dot(&block[1], &lx[1]),
    );
    let angle = 0.5 * math::atan2(2.0 * b01, b00 - b11);
    let (c, s) = (math::cos(angle), math::sin(angle));
    let first: Vec<f64> = block[0]
        .iter()
        .zip(&block[1])
        .map(|(x, y)| c * x + s * y)
        .collect();
    let second: Vec<f64> = block[0]
        .iter()
        .zip(&block[1])
        .map(|(x, y)| -s * x + c * y)
        .collect();
    let rayleigh = |x: &[f64]| dot(x, &laplacian(x));
    if rayleigh(&first) <= rayleigh(&second) {
        [first, second]
    } else {
        [second, first]
    }
}

/// Removes the constant vector from both, then Gram-Schmidt: unit length, the second orthogonal to the first.
fn orthonormalise(block: &mut [Vec<f64>; 2]) {
    for i in 0..2 {
        let n = block[i].len() as f64;
        let mean = block[i].iter().sum::<f64>() / n;
        block[i].iter_mut().for_each(|x| *x -= mean);
        if i == 1 {
            let along: f64 = block[0].iter().zip(&block[1]).map(|(a, b)| a * b).sum();
            let (first, second) = block.split_at_mut(1);
            second[0]
                .iter_mut()
                .zip(&first[0])
                .for_each(|(x, a)| *x -= along * a);
        }
        let length = block[i]
            .iter()
            .map(|x| x * x)
            .sum::<f64>()
            .sqrt()
            .max(1e-300);
        block[i].iter_mut().for_each(|x| *x /= length);
    }
}

#[cfg(test)]
mod tests {
    use kosmeo_core::GraphInput;
    use kosmeo_core::rng::Rng;

    use super::*;

    fn grid(width: u32, height: u32) -> Graph {
        let mut edges = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let v = y * width + x;
                if x + 1 < width {
                    edges.push([v, v + 1]);
                }
                if y + 1 < height {
                    edges.push([v, v + width]);
                }
            }
        }
        Graph::new(&GraphInput::new(width * height, edges))
    }

    fn karate() -> Graph {
        let edges = vec![
            [0, 1],
            [0, 2],
            [0, 3],
            [0, 4],
            [0, 5],
            [0, 6],
            [0, 7],
            [0, 8],
            [0, 10],
            [0, 11],
            [0, 12],
            [0, 13],
            [0, 17],
            [0, 19],
            [0, 21],
            [0, 31],
            [1, 2],
            [1, 3],
            [1, 7],
            [1, 13],
            [1, 17],
            [1, 19],
            [1, 21],
            [1, 30],
            [2, 3],
            [2, 7],
            [2, 8],
            [2, 9],
            [2, 13],
            [2, 27],
            [2, 28],
            [2, 32],
            [3, 7],
            [3, 12],
            [3, 13],
            [4, 6],
            [4, 10],
            [5, 6],
            [5, 10],
            [5, 16],
            [6, 16],
            [8, 30],
            [8, 32],
            [8, 33],
            [9, 33],
            [13, 33],
            [14, 32],
            [14, 33],
            [15, 32],
            [15, 33],
            [18, 32],
            [18, 33],
            [19, 33],
            [20, 32],
            [20, 33],
            [22, 32],
            [22, 33],
            [23, 25],
            [23, 27],
            [23, 29],
            [23, 32],
            [23, 33],
            [24, 25],
            [24, 27],
            [24, 31],
            [25, 31],
            [26, 29],
            [26, 33],
            [27, 33],
            [28, 31],
            [28, 33],
            [29, 32],
            [29, 33],
            [30, 32],
            [30, 33],
            [31, 32],
            [31, 33],
            [32, 33],
        ];
        Graph::new(&GraphInput::new(34, edges))
    }

    fn squared_length(graph: &Graph, p: &[Point]) -> f64 {
        graph
            .edges()
            .iter()
            .map(|&[a, b]| {
                math::powi(p[a as usize][0] - p[b as usize][0], 2)
                    + math::powi(p[a as usize][1] - p[b as usize][1], 2)
            })
            .sum()
    }

    /// Centred, unit variance per axis: the spread spectral fixes, for a fair comparison.
    fn standardise(p: &mut [Point]) {
        let n = p.len() as f64;
        for k in 0..2 {
            let mean = p.iter().map(|q| q[k]).sum::<f64>() / n;
            let sd = (p.iter().map(|q| math::powi(q[k] - mean, 2)).sum::<f64>() / n).sqrt();
            for q in p.iter_mut() {
                q[k] = (q[k] - mean) / sd;
            }
        }
    }

    #[test]
    fn a_path_lies_along_one_axis_in_order() {
        let path = Graph::new(&GraphInput::new(10, (0..9).map(|v| [v, v + 1]).collect()));
        let p = spectral(&path);
        let steps: Vec<f64> = p.windows(2).map(|w| w[1][0] - w[0][0]).collect();
        assert!(
            steps.iter().all(|&s| s > 0.0) || steps.iter().all(|&s| s < 0.0),
            "{steps:?}"
        );
    }

    #[test]
    fn spectral_beats_a_random_layout_on_squared_length() {
        let graph = grid(5, 6);
        let mut p = spectral(&graph);
        standardise(&mut p);
        let mut rng = Rng::new(3);
        let mut random: Vec<Point> = (0..30).map(|_| [rng.next_f64(), rng.next_f64()]).collect();
        standardise(&mut random);
        assert!(squared_length(&graph, &p) < squared_length(&graph, &random));
    }

    #[test]
    fn components_do_not_overlap() {
        let graph = Graph::new(&GraphInput::new(
            7,
            vec![[0, 1], [1, 2], [2, 3], [4, 5], [5, 6]],
        ));
        let p = spectral(&graph);
        let right_of_first = (0..4).map(|v| p[v][0]).fold(f64::NEG_INFINITY, f64::max);
        let left_of_second = (4..7).map(|v| p[v][0]).fold(f64::INFINITY, f64::min);
        assert!(right_of_first < left_of_second);
    }

    #[test]
    fn the_same_graph_gives_the_same_positions() {
        assert_eq!(spectral(&karate()), spectral(&karate()));
    }

    #[test]
    fn a_tie_for_the_largest_component_makes_the_first_one_positive() {
        // The last bits decide which of the grid's four corners is largest; the first one is in the corner all agree on
        for mut axis in [[-1.0, 0.3, 1.0 + 1e-12], [-1.0 - 1e-12, 0.3, 1.0]] {
            super::standardise(&mut axis);
            assert!(axis[0] > 0.0, "{axis:?}");
        }
        let p = spectral(&grid(5, 6));
        let middle = p.iter().map(|q| q[0]).sum::<f64>() / 30.0;
        assert!(p[0][0] > middle && p[0][1] > 0.0, "{:?}", p[0]);
    }

    #[test]
    fn sparse_solver_agrees_with_jacobi() {
        for graph in [grid(5, 6), karate()] {
            let nodes: Vec<usize> = (0..graph.node_count()).collect();
            let exact = smallest_by_jacobi(&graph, &nodes);
            let power = smallest_by_power(&graph, &nodes);
            // The two spans agree when the 2 by 2 overlap of their orthonormal bases has both singular values 1, so
            // its squared Frobenius norm is 2; sign and rotation inside a degenerate eigenspace don't matter
            let overlap: f64 = (0..2)
                .flat_map(|i| (0..2).map(move |j| (i, j)))
                .map(|(i, j)| {
                    let dot = exact[i]
                        .iter()
                        .zip(&power[j])
                        .map(|(a, b)| a * b)
                        .sum::<f64>();
                    math::powi(dot, 2)
                })
                .sum();
            assert!(overlap > 2.0 - 1e-6, "{overlap}");
        }
    }
}
