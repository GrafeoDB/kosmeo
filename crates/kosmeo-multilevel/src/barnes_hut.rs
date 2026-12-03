//! The Barnes-Hut tree (Barnes and Hut 1986): a group of nodes far enough away acts as one body at its centre of
//! mass, so the repulsion on a node costs about log n bodies instead of n. Built afresh each iteration, in O(n log n).
//! A quadtree in 2D and an octree in 3D (`D` the dimension): the same cells, walk and guard, 2^D children a cell.

use crate::space::{distance2, squared, sub};

/// Cells with at most this many nodes are leaves: summing a few nodes directly is cheaper than more cells.
const LEAF: usize = 8;
/// Cells this deep are not split again, so nodes on the same spot end in one leaf instead of splitting forever.
const MAX_DEPTH: u32 = 32;

/// A square (cube in 3D) cell of the tree. Cells are stored in depth-first order, so a cell's first child follows it.
#[derive(Debug, Clone, Copy)]
struct Cell<const D: usize> {
    /// The centre of mass of the nodes inside.
    centre: [f64; D],
    /// Their total mass.
    mass: f64,
    /// The cell's side.
    side: f64,
    /// The index of the first cell after this one's subtree.
    skip: u32,
    /// For a leaf, its nodes as a range of `order`; empty for a cell with children.
    nodes: [u32; 2],
}

/// A quadtree (D = 2) or octree (D = 3) over the nodes' positions and masses.
#[derive(Debug, Clone)]
pub struct Tree<const D: usize> {
    cells: Vec<Cell<D>>,
    order: Vec<u32>,
    /// Per node, the leaf cell that holds it.
    leaf: Vec<u32>,
}

/// Moves the items `left` accepts to the front, keeping no order; returns how many there are.
fn split(items: &mut [u32], left: impl Fn(u32) -> bool) -> usize {
    let mut at = 0;
    for i in 0..items.len() {
        if left(items[i]) {
            items.swap(at, i);
            at += 1;
        }
    }
    at
}

fn index(value: usize) -> u32 {
    u32::try_from(value).expect("node and cell counts fit in u32")
}

impl<const D: usize> Tree<D> {
    /// The tree over `p`, each node weighing `mass`.
    ///
    /// # Panics
    ///
    /// If there are more than `u32::MAX` nodes or cells.
    pub fn new(p: &[[f64; D]], mass: &[f64]) -> Self {
        let (mut low, mut high) = ([f64::INFINITY; D], [f64::NEG_INFINITY; D]);
        for q in p {
            for axis in 0..D {
                low[axis] = low[axis].min(q[axis]);
                high[axis] = high[axis].max(q[axis]);
            }
        }
        let mut side = high[0] - low[0];
        for axis in 1..D {
            side = side.max(high[axis] - low[axis]);
        }
        let side = side.max(f64::MIN_POSITIVE);
        let mut tree = Self {
            cells: Vec::with_capacity(2 * p.len()),
            order: (0..index(p.len())).collect(),
            leaf: vec![0; p.len()],
        };
        if !p.is_empty() {
            tree.build(p, mass, 0, p.len(), low, side, 0);
        }
        tree
    }

    /// Adds the cell over `order[from..to]`, its corner at `corner`, and its subtree.
    #[allow(
        clippy::too_many_arguments,
        reason = "the recursion carries the cell's range and square"
    )]
    fn build(
        &mut self,
        p: &[[f64; D]],
        mass: &[f64],
        from: usize,
        to: usize,
        corner: [f64; D],
        side: f64,
        depth: u32,
    ) {
        let (mut total, mut sum) = (0.0, [0.0; D]);
        for &v in &self.order[from..to] {
            let v = v as usize;
            total += mass[v];
            for axis in 0..D {
                sum[axis] += mass[v] * p[v][axis];
            }
        }
        let centre = if total > 0.0 {
            sum.map(|s| s / total)
        } else {
            p[self.order[from] as usize]
        };
        let at = self.cells.len();
        let leaf = to - from <= LEAF || depth == MAX_DEPTH;
        if leaf {
            for &v in &self.order[from..to] {
                self.leaf[v as usize] = index(at);
            }
        }
        self.cells.push(Cell {
            centre,
            mass: total,
            side,
            skip: 0,
            nodes: if leaf {
                [index(from), index(to)]
            } else {
                [0, 0]
            },
        });
        if !leaf {
            let half = side / 2.0;
            let middle = corner.map(|c| c + half);
            // Children in the order of their bits, axis 0 the highest: in 2D south-west, north-west, south-east and
            // north-east, the quadtree's order
            let mut ranges = [[0_usize; 2]; 8];
            self.partition(p, &middle, [from, to], 0, 0, &mut ranges);
            for (bits, &[start, end]) in ranges.iter().enumerate().take(1 << D) {
                if start < end {
                    let child = std::array::from_fn(|axis| {
                        if (bits >> (D - 1 - axis)) & 1 == 0 {
                            corner[axis]
                        } else {
                            middle[axis]
                        }
                    });
                    self.build(p, mass, start, end, child, half, depth + 1);
                }
            }
        }
        self.cells[at].skip = index(self.cells.len());
    }

    /// Splits `order[from..to]` at `middle` along `axis`, then each part along the next axes, writing each child's
    /// range at its bits.
    fn partition(
        &mut self,
        p: &[[f64; D]],
        middle: &[f64; D],
        [from, to]: [usize; 2],
        axis: usize,
        bits: usize,
        ranges: &mut [[usize; 2]; 8],
    ) {
        if axis == D {
            ranges[bits] = [from, to];
            return;
        }
        let low = from
            + split(&mut self.order[from..to], |v| {
                p[v as usize][axis] < middle[axis]
            });
        self.partition(p, middle, [from, low], axis + 1, bits << 1, ranges);
        self.partition(p, middle, [low, to], axis + 1, (bits << 1) | 1, ranges);
    }

    /// The sum over the other nodes `u` of `mass[u] (p[v] - p[u]) / d²`, d their distance: a repulsion falling off as
    /// 1 / d, before its coefficient. A cell of side s at distance d from `p[v]` counts as one body when s / d <
    /// `theta` (Barnes and Hut's test; graphology's 2 s / d < theta makes its 0.5 a 0.25 here); `theta` 0 is
    /// exact. A cell holding `v` never counts as one body for it, whatever `theta` (from 1 / √D, 0.71 in 2D and 0.58
    /// in 3D, its centre can be far enough from `v` to pass the test). Nodes on `v`'s own spot are skipped.
    pub fn repulsion(&self, p: &[[f64; D]], mass: &[f64], v: usize, theta: f64) -> [f64; D] {
        self.repulsion_counted(p, mass, v, theta, &mut 0)
    }

    /// [`Tree::repulsion`], adding to `count` the bodies (cells and nodes) it summed: the work units of the force
    /// budget.
    pub fn repulsion_counted(
        &self,
        p: &[[f64; D]],
        mass: &[f64],
        v: usize,
        theta: f64,
        count: &mut u64,
    ) -> [f64; D] {
        let at = p[v];
        let own = self.leaf[v] as usize;
        let mut force = [0.0; D];
        let mut push = |from: &[f64; D], weight: f64, d2: f64| {
            *count += 1;
            for axis in 0..D {
                force[axis] += weight * (at[axis] - from[axis]) / d2;
            }
        };
        let mut i = 0;
        while i < self.cells.len() {
            let cell = &self.cells[i];
            let d2 = distance2(&at, &cell.centre);
            let holds = i <= own && own < cell.skip as usize;
            if !holds && cell.side * cell.side < theta * theta * d2 {
                push(&cell.centre, cell.mass, d2);
                i = cell.skip as usize;
                continue;
            }
            let [from, to] = cell.nodes;
            if from < to {
                for &u in &self.order[from as usize..to as usize] {
                    let u = u as usize;
                    let d2 = distance2(&at, &p[u]);
                    if u != v && d2 > 0.0 {
                        push(&p[u], mass[u], d2);
                    }
                }
                i = cell.skip as usize;
            } else {
                i += 1;
            }
        }
        force
    }

    /// Every node's [`Tree::repulsion`], with one tree walk per leaf instead of one per node (Barnes 1990): a cell
    /// counts as one body for all of a leaf's nodes when its side over its distance to the leaf's bounding box is
    /// below `theta`, so the test is at least as strict as each node's own; each node then sums the leaf's list, the
    /// far cells first, then the near nodes one by one. A cell holding the leaf never counts as one body for it,
    /// whatever `theta` (above 1 / sqrt(2) in 2D its centre can be far enough from the leaf's box to pass the test).
    /// Returns the node-body pairs on its leaf's lists (each node against each body there, the node itself and nodes on
    /// its spot included, though they add no force): the work units of the force budget, the same count on every
    /// platform.
    pub fn repulsions(
        &self,
        p: &[[f64; D]],
        mass: &[f64],
        theta: f64,
        out: &mut [[f64; D]],
    ) -> u64 {
        let (mut far, mut near) = (Vec::new(), Vec::new());
        let mut pairs = 0_u64;
        for (at, leaf) in self
            .cells
            .iter()
            .enumerate()
            .filter(|(_, cell)| cell.nodes[0] < cell.nodes[1])
        {
            let own = &self.order[leaf.nodes[0] as usize..leaf.nodes[1] as usize];
            let (mut low, mut high) = ([f64::INFINITY; D], [f64::NEG_INFINITY; D]);
            for &v in own {
                for axis in 0..D {
                    low[axis] = low[axis].min(p[v as usize][axis]);
                    high[axis] = high[axis].max(p[v as usize][axis]);
                }
            }
            far.clear();
            near.clear();
            let mut i = 0;
            while i < self.cells.len() {
                let cell = &self.cells[i];
                let outside: [f64; D] = std::array::from_fn(|axis| {
                    (low[axis] - cell.centre[axis])
                        .max(cell.centre[axis] - high[axis])
                        .max(0.0)
                });
                let d2 = squared(&outside);
                // Cells are stored depth first: this one holds the leaf when the leaf falls inside its subtree
                let holds = i <= at && at < cell.skip as usize;
                if !holds && cell.side * cell.side < theta * theta * d2 {
                    far.push((cell.centre, cell.mass));
                    i = cell.skip as usize;
                } else if cell.nodes[0] < cell.nodes[1] {
                    near.extend_from_slice(
                        &self.order[cell.nodes[0] as usize..cell.nodes[1] as usize],
                    );
                    i = cell.skip as usize;
                } else {
                    i += 1;
                }
            }
            pairs += (own.len() * (far.len() + near.len())) as u64;
            for &v in own {
                let v = v as usize;
                let at = p[v];
                let mut force = [0.0; D];
                for &(from, weight) in &far {
                    let along = sub(&at, &from);
                    let d2 = squared(&along);
                    for axis in 0..D {
                        force[axis] += weight * along[axis] / d2;
                    }
                }
                for &u in &near {
                    let u = u as usize;
                    let along = sub(&at, &p[u]);
                    let d2 = squared(&along);
                    if u != v && d2 > 0.0 {
                        for axis in 0..D {
                            force[axis] += mass[u] * along[axis] / d2;
                        }
                    }
                }
                out[v] = force;
            }
        }
        pairs
    }
}

#[cfg(test)]
mod tests {
    use kosmeo_core::geometry::Point;
    use kosmeo_core::math;
    use kosmeo_core::rng::Rng;

    use super::*;

    fn exact(p: &[Point], mass: &[f64], v: usize) -> Point {
        let mut force = [0.0; 2];
        for u in (0..p.len()).filter(|&u| u != v) {
            let d2 = math::powi(p[v][0] - p[u][0], 2) + math::powi(p[v][1] - p[u][1], 2);
            force[0] += mass[u] * (p[v][0] - p[u][0]) / d2;
            force[1] += mass[u] * (p[v][1] - p[u][1]) / d2;
        }
        force
    }

    fn scatter(n: usize) -> (Vec<Point>, Vec<f64>) {
        let mut rng = Rng::new(3);
        let p = (0..n)
            .map(|_| [rng.next_f64() * 100.0, rng.next_f64() * 60.0])
            .collect();
        let mass = (0..n).map(|v| 1.0 + (v % 4) as f64).collect();
        (p, mass)
    }

    #[test]
    fn theta_zero_is_the_exact_sum() {
        let (p, mass) = scatter(200);
        let tree = Tree::new(&p, &mass);
        for v in [0, 17, 199] {
            let (got, want) = (tree.repulsion(&p, &mass, v, 0.0), exact(&p, &mass, v));
            assert!((got[0] - want[0]).abs() < 1e-9 && (got[1] - want[1]).abs() < 1e-9);
        }
    }

    #[test]
    fn the_approximation_stays_close() {
        let (p, mass) = scatter(500);
        let tree = Tree::new(&p, &mass);
        for v in [3, 250] {
            let (got, want) = (tree.repulsion(&p, &mass, v, 0.5), exact(&p, &mass, v));
            let error = math::hypot(got[0] - want[0], got[1] - want[1]);
            assert!(error < 0.05 * math::hypot(want[0], want[1]), "{error}");
        }
    }

    #[test]
    fn one_walk_per_leaf_is_exact_at_theta_zero_and_at_least_as_close_as_one_per_node() {
        let (p, mass) = scatter(500);
        let tree = Tree::new(&p, &mass);
        let mut all = vec![[0.0; 2]; p.len()];
        tree.repulsions(&p, &mass, 0.0, &mut all);
        for v in [0, 17, 499] {
            let want = exact(&p, &mass, v);
            assert!((all[v][0] - want[0]).abs() < 1e-9 && (all[v][1] - want[1]).abs() < 1e-9);
        }
        tree.repulsions(&p, &mass, 0.7, &mut all);
        let (mut leaf_error, mut node_error) = (0.0, 0.0);
        for v in 0..p.len() {
            let want = exact(&p, &mass, v);
            let per_node = tree.repulsion(&p, &mass, v, 0.7);
            let size = math::hypot(want[0], want[1]);
            leaf_error += math::hypot(all[v][0] - want[0], all[v][1] - want[1]) / size;
            node_error += math::hypot(per_node[0] - want[0], per_node[1] - want[1]) / size;
        }
        assert!(
            leaf_error / 500.0 < 0.05,
            "mean relative error {}",
            leaf_error / 500.0
        );
        assert!(
            leaf_error <= node_error,
            "per leaf {leaf_error} against per node {node_error}"
        );
        // Above 1 / sqrt(2) no cell holding a leaf counts as one body for it: still close to the exact sum
        tree.repulsions(&p, &mass, 1.0, &mut all);
        let mean_error = (0..p.len())
            .map(|v| {
                let want = exact(&p, &mass, v);
                math::hypot(all[v][0] - want[0], all[v][1] - want[1])
                    / math::hypot(want[0], want[1])
            })
            .sum::<f64>()
            / 500.0;
        assert!(
            mean_error < 0.1,
            "mean relative error at theta 1: {mean_error}"
        );
    }

    #[test]
    fn a_cell_holding_the_leaf_never_counts_as_one_body() {
        // 24 light nodes within 0.1 of the origin (several leaves) and 40 heavy ones far off: at theta 1 the root's
        // centre, pulled out by the heavy nodes, is far enough from an origin leaf's box to pass the test
        let mut p: Vec<Point> = (0..24)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 24.0;
                let r = 0.02 + 0.003 * f64::from(i);
                [r * math::cos(a), r * math::sin(a)]
            })
            .collect();
        p.extend((0..40).map(|i| [100.0 + 0.1 * f64::from(i), 100.0]));
        let mass: Vec<f64> = (0..64).map(|v| if v < 24 { 1.0 } else { 1000.0 }).collect();
        let tree = Tree::new(&p, &mass);
        let mut all = vec![[0.0; 2]; p.len()];
        tree.repulsions(&p, &mass, 1.0, &mut all);
        for v in 0..24 {
            let want = exact(&p, &mass, v);
            let error = math::hypot(all[v][0] - want[0], all[v][1] - want[1]);
            // Theta 1 is coarse here (up to 10 %); without the guard the near nodes vanish into the root (600 %)
            assert!(
                error < 0.25 * math::hypot(want[0], want[1]),
                "node {v}: {error} of {}",
                math::hypot(want[0], want[1])
            );
        }
    }

    #[test]
    fn nodes_on_one_spot_end_in_one_leaf() {
        let p = vec![[1.0, 1.0]; 5];
        let tree = Tree::new(&p, &[1.0; 5]);
        assert_eq!(tree.repulsion(&p, &[1.0; 5], 2, 0.5), [0.0, 0.0]);
    }

    fn exact3(p: &[[f64; 3]], mass: &[f64], v: usize) -> [f64; 3] {
        let mut force = [0.0; 3];
        for u in (0..p.len()).filter(|&u| u != v) {
            let along = sub(&p[v], &p[u]);
            let d2 = squared(&along);
            for axis in 0..3 {
                force[axis] += mass[u] * along[axis] / d2;
            }
        }
        force
    }

    fn scatter3(n: usize) -> (Vec<[f64; 3]>, Vec<f64>) {
        let mut rng = Rng::new(3);
        let p = (0..n)
            .map(|_| {
                [
                    rng.next_f64() * 100.0,
                    rng.next_f64() * 60.0,
                    rng.next_f64() * 80.0,
                ]
            })
            .collect();
        let mass = (0..n).map(|v| 1.0 + (v % 4) as f64).collect();
        (p, mass)
    }

    fn relative3(got: [f64; 3], want: [f64; 3]) -> f64 {
        crate::space::length(&sub(&got, &want)) / crate::space::length(&want)
    }

    #[test]
    fn the_octree_is_exact_at_theta_zero_and_close_at_the_engine_theta() {
        let (p, mass) = scatter3(600);
        let tree = Tree::new(&p, &mass);
        let mut all = vec![[0.0; 3]; p.len()];
        tree.repulsions(&p, &mass, 0.0, &mut all);
        for v in [0, 17, 599] {
            assert!(relative3(all[v], exact3(&p, &mass, v)) < 1e-12);
            assert!(relative3(tree.repulsion(&p, &mass, v, 0.0), exact3(&p, &mass, v)) < 1e-12);
        }
        // Per leaf at 0.9 (classic's theta) and per node at 0.6 (multilevel's): close on average and in the worst case
        tree.repulsions(&p, &mass, 0.9, &mut all);
        let errors: Vec<f64> = (0..p.len())
            .map(|v| relative3(all[v], exact3(&p, &mass, v)))
            .collect();
        let mean = errors.iter().sum::<f64>() / errors.len() as f64;
        assert!(mean < 0.05, "mean relative error per leaf {mean}");
        let per_node = (0..p.len())
            .map(|v| relative3(tree.repulsion(&p, &mass, v, 0.6), exact3(&p, &mass, v)))
            .sum::<f64>()
            / p.len() as f64;
        assert!(per_node < 0.05, "mean relative error per node {per_node}");
    }

    #[test]
    fn an_octree_cell_holding_the_leaf_never_counts_as_one_body() {
        // The quadtree case in 3D: light nodes near the origin, heavy ones far off pulling the root's centre out
        let mut p: Vec<[f64; 3]> = (0..24)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 24.0;
                let r = 0.02 + 0.003 * f64::from(i);
                [r * math::cos(a), r * math::sin(a), 0.001 * f64::from(i % 5)]
            })
            .collect();
        p.extend((0..40).map(|i| [100.0 + 0.1 * f64::from(i), 100.0, 100.0]));
        let mass: Vec<f64> = (0..64).map(|v| if v < 24 { 1.0 } else { 1000.0 }).collect();
        let tree = Tree::new(&p, &mass);
        let mut all = vec![[0.0; 3]; p.len()];
        tree.repulsions(&p, &mass, 1.0, &mut all);
        for v in 0..24 {
            let error = relative3(all[v], exact3(&p, &mass, v));
            assert!(error < 0.25, "node {v}: {error}");
        }
    }

    #[test]
    fn a_cell_holding_the_node_never_counts_as_one_body_for_it() {
        // `v` at a corner with a light node beside it, heavy nodes at the far corner: the root's centre is far enough
        // from `v` to pass the test, above 1 / sqrt(3) in 3D (Spring's 0.6) and 1 / sqrt(2) in 2D (classic's 0.9)
        let mut p3 = vec![[0.0; 3], [0.001, 0.0, 0.0]];
        p3.extend([[1.0; 3]; 20]);
        let mass: Vec<f64> = (0..22).map(|v| if v < 2 { 1.0 } else { 5.0 }).collect();
        let error = relative3(
            Tree::new(&p3, &mass).repulsion(&p3, &mass, 0, 0.6),
            exact3(&p3, &mass, 0),
        );
        assert!(error < 0.01, "3D: {error}");
        let p2: Vec<Point> = p3.iter().map(|q| [q[0], q[1]]).collect();
        let (got, want) = (
            Tree::new(&p2, &mass).repulsion(&p2, &mass, 0, 0.9),
            exact(&p2, &mass, 0),
        );
        let error = math::hypot(got[0] - want[0], got[1] - want[1]) / math::hypot(want[0], want[1]);
        assert!(error < 0.01, "2D: {error}");
    }

    #[test]
    fn octree_nodes_on_one_spot_end_in_one_leaf() {
        let p = vec![[1.0, 1.0, 1.0]; 12];
        let tree = Tree::new(&p, &[1.0; 12]);
        let mut all = vec![[9.0; 3]; 12];
        tree.repulsions(&p, &[1.0; 12], 0.9, &mut all);
        assert!(all.iter().all(|f| *f == [0.0; 3]));
    }
}
