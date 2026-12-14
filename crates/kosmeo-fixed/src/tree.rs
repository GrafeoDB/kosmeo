//! The adaptive integer quadtree, and in space the octree: Barnes and Hut's far field on Q8 positions, built the same
//! way on the CPU and the GPU.
//!
//! The root cell is the square (the cube) that fits the nodes, and a cell's children are its quarters (its eighths) with
//! nodes in them (axis 0 the highest bit of their number), down to [`LEAF`] nodes. A node's key says which one it is in at every depth.
//! What a cell holds is the sum of its children, so the GPU builds the same cells level by level, without a sort. Masses
//! and moments are exact integer sums, so neither the build nor the repulsion depends on the order nodes come in.
//!
//! Limits: node masses below 2^24 and at most 2^20 nodes, so a cell's moment fits a `u64` and a node's force sum an
//! `i64`.

use crate::scalar::{div_floor, floor, norm_shift, trunc};

/// Cells with at most this many nodes are leaves.
const LEAF: usize = 8;
/// A single body's term is capped at this, per axis, so a node's sum of up to 2^21 terms fits an `i64`.
const TERM_CAP: i64 = 1 << 40;
/// A square (or cube) cell. Cells are stored depth first, so a cell's first child follows it.
#[derive(Debug, Clone, Copy)]
struct Cell<const D: usize> {
    /// The centre of mass, in Q8.
    centre: [i32; D],
    /// The total mass inside.
    mass: u64,
    /// The squared distance past which it counts as one body (see [`threshold`]).
    far_from: u64,
    /// The index of the first cell after this one's subtree.
    skip: u32,
    /// For a leaf, its nodes as a range of the tree's; empty for a cell with children.
    nodes: [u32; 2],
}

/// A node as the tree holds it: its position in Q8, its mass and its index.
#[derive(Debug, Clone, Copy)]
struct Node<const D: usize> {
    at: [i32; D],
    /// Where it is in the root cell, per axis, as a 31-bit fraction of its side: bit `30 - d` is its half at depth `d`.
    key: [u32; D],
    mass: u32,
    index: u32,
}

/// What every cell of one tree shares: the root cell's corner, the depth where a cell's side is at most one unit of Q8,
/// and the shift that keeps every moment relative to that corner inside a `u64` (0 up to a total mass times side of
/// 2^64). One shift for the whole tree makes a cell's moment the sum of its children's.
#[derive(Debug)]
struct Root<const D: usize> {
    low: [i32; D],
    depth: u32,
    shift: u32,
}

/// What a cell holds: its total mass and its moment relative to the root's corner.
#[derive(Debug, Clone, Copy)]
struct Held<const D: usize> {
    mass: u64,
    moment: [u64; D],
}

impl<const D: usize> Held<D> {
    const NONE: Self = Self {
        mass: 0,
        moment: [0; D],
    };
}

/// The quadtree (the octree for three axes) over Q8 positions and integer masses.
#[derive(Debug, Clone)]
pub struct Tree<const D: usize = 2> {
    cells: Vec<Cell<D>>,
    /// The nodes, each leaf's together.
    nodes: Vec<Node<D>>,
    /// Per node, the leaf cell that holds it.
    leaf: Vec<u32>,
    /// Whether a term can reach [`TERM_CAP`]: one of mass `m` is at most `2^24 m`.
    capped: bool,
}

fn index(value: usize) -> u32 {
    u32::try_from(value).expect("node and cell counts fit in u32")
}

/// The squared distance a cell of `side` in Q8 must exceed to count as one body under `theta_q8` (theta in Q8):
/// `side^2 * 256^2 < theta^2 * d2`, that is `d2 > floor(side^2 * 2^16 / theta^2)`; never under theta 0. A quarter of
/// it, floored, is a child's whatever the axes, so each test is one comparison. The side is the square's, as f64's tree has it: by the
/// extent of the cell's nodes a test sums fewer pairs, but moves with every node, and runs took up to 30 % more
/// iterations.
fn threshold(side: u64, theta_q8: u32) -> u64 {
    let a = u64::from(theta_q8) * u64::from(theta_q8);
    if a == 0 {
        u64::MAX
    } else if side < 1 << 24 {
        ((side * side) << 16) / a
    } else {
        // WASM divides 128 bits in software
        u64::try_from((u128::from(side * side) << 16) / u128::from(a)).unwrap_or(u64::MAX)
    }
}

/// The repulsion term of one body of `mass` at `along = p[v] - p[body]` (Q8): `mass * along / d^2` in Q16 of one over a
/// layout unit, through an 8-bit mantissa of `along` and one 32-bit division; a body on the same spot adds nothing, and each axis is capped at plus or minus 2^40.
pub fn pair_term<const D: usize>(along: [i32; D], mass: u64) -> [i64; D] {
    if along == [0; D] || mass == 0 {
        return [0; D];
    }
    let (v, s) = norm_shift(along, 8);
    let r2 = v.iter().map(|c| c * c).sum::<i32>().unsigned_abs();
    // |v| < 2^8 and q = 2^24 / |v|^2, so |v * q| <= 2^24 / |v| <= 2^24
    let q = i64::from(div_floor(1 << 24, r2));
    let me = mass.bit_width().saturating_sub(24);
    #[allow(clippy::cast_possible_wrap, reason = "below 2^24 after the shift")]
    let mm = (mass >> me) as i64;
    let shift = i64::from(me) - i64::from(s);
    v.map(|c| {
        // A 32 by 32 to 64-bit product: below 2^48
        let t = i64::from(c) * q * mm;
        let t = if shift >= 0 {
            if shift >= 40 || t.unsigned_abs() > (TERM_CAP as u64) >> shift {
                TERM_CAP * t.signum()
            } else {
                t << shift
            }
        } else {
            t >> (-shift).min(63)
        };
        t.clamp(-TERM_CAP, TERM_CAP)
    })
}

/// Bodies summed at a time, so the compiler turns each step of [`Bodies::repulsion`] into SIMD.
const LANES: usize = 8;
/// Batches summed in f64 before the sums move to whole numbers: 2^13 terms of at most [`TERM_CAP`].
const FLUSH: usize = (1 << 13) / LANES;
/// From this many nodes threads share the leaves: below it starting them costs what they save.
#[cfg(not(target_arch = "wasm32"))]
const SHARED_FROM: usize = 2_000;
/// The ranges the leaves are shared in: more than there are threads, so one that started late does less.
#[cfg(not(target_arch = "wasm32"))]
const SHARES: usize = 16;

/// A leaf's bodies for [`Bodies::repulsion`]: positions and masses as f64, which holds each exactly.
#[derive(Debug, Clone)]
struct Bodies<const D: usize> {
    /// Per axis, every body's coordinate.
    at: [Vec<f64>; D],
    mass: Vec<f64>,
}

impl<const D: usize> Bodies<D> {
    #[allow(
        clippy::cast_precision_loss,
        reason = "24 significant bits are exact in f64"
    )]
    fn push(&mut self, at: [i32; D], mass: u64) {
        for (to, x) in self.at.iter_mut().zip(at) {
            to.push(f64::from(x));
        }
        // The 24 leading bits, as `pair_term` keeps
        let me = mass.bit_width().saturating_sub(24);
        self.mass.push(((mass >> me) << me) as f64);
    }

    fn with_capacity(n: usize) -> Self {
        Self {
            at: std::array::from_fn(|_| Vec::with_capacity(n)),
            mass: Vec::with_capacity(n),
        }
    }

    /// Room for `n` bodies and a copy past them, all without mass.
    fn room(n: usize) -> Self {
        let n = (n + LANES).next_multiple_of(LANES);
        Self {
            at: std::array::from_fn(|_| vec![0.0; n]),
            mass: vec![0.0; n],
        }
    }

    /// Copies `from`'s body `i` to `at`.
    fn put(&mut self, at: usize, from: &Self, i: usize) {
        for (to, from) in self.at.iter_mut().zip(&from.at) {
            to[at] = from[i];
        }
        self.mass[at] = from.mass[i];
    }

    /// Copies `from`'s bodies from `i` on to `at`, [`LANES`] of them whatever the number wanted: a copy of a fixed size
    /// is a few loads and stores, where WASM makes a call of any other. Both must have room for them.
    fn put_batch(&mut self, at: usize, from: &Self, i: usize) {
        let copy = |to: &mut [f64], from: &[f64]| {
            let batch: [f64; LANES] = *from[i..].first_chunk().expect("padded");
            *to[at..].first_chunk_mut().expect("room") = batch;
        };
        for (to, from) in self.at.iter_mut().zip(&from.at) {
            copy(to, from);
        }
        copy(&mut self.mass, &from.mass);
    }

    /// Fills the batch that holds the body before `n` with bodies of no mass; the length of the whole batches.
    fn pad(&mut self, n: usize) -> usize {
        let end = n.next_multiple_of(LANES);
        self.mass[n..end].fill(0.0);
        end
    }

    /// The sum of [`pair_term`] over the first `n` bodies (whole batches), to the bit. Every step is `pair_term`'s on
    /// whole numbers below 2^53 or a product with a power of two, so f64 gives the same integers, several bodies at a
    /// time. Without `CAPPED` no term may reach the cap.
    fn repulsion<const CAPPED: bool>(&self, n: usize, at: [i32; D]) -> [i64; D] {
        const CAP: f64 = TERM_CAP as f64;
        let at = at.map(f64::from);
        // Per axis and lane; a run of batches' terms sum to at most 2^53 over every lane, so exact in f64, and the whole
        // numbers move to `force` in time
        let (mut force, mut sums) = ([0_i64; D], [[0.0_f64; LANES]; D]);
        let flush = |sums: &mut [[f64; LANES]; D], force: &mut [i64; D]| {
            for axis in 0..D {
                #[allow(clippy::cast_possible_truncation, reason = "a whole number")]
                let whole = sums[axis].iter().sum::<f64>() as i64;
                force[axis] += whole;
                sums[axis] = [0.0; LANES];
            }
        };
        // Zipped, as a bounds check per axis and batch takes 7 % more time: the last axis is y again in the plane
        let runs: [&[f64]; 4] = [&self.at[0], &self.at[1], &self.at[D - 1], &self.mass];
        let [first, second, last, mass] = runs.map(|run| run[..n].as_chunks().0);
        let batches = first.iter().zip(second).zip(last).zip(mass);
        for (batch, (((first, second), last), mass)) in batches.enumerate() {
            if batch % FLUSH == FLUSH - 1 {
                flush(&mut sums, &mut force);
            }
            let from: [&[f64; LANES]; D] = std::array::from_fn(|axis| [first, second, last][axis]);
            for i in 0..LANES {
                let along: [f64; D] = std::array::from_fn(|axis| at[axis] - from[axis][i]);
                let size = along.map(f64::abs);
                let mut most = size[0];
                for &x in &size[1..] {
                    most = if most > x { most } else { x };
                }
                let most = if most > 128.0 { most } else { 128.0 };
                // 2^-s of the mantissa's shift: 128 over the power of two at or below the largest, by their exponents
                let scale =
                    f64::from_bits(((2 * 1023 + 7) << 52) - (f64::to_bits(most) & (0x7FF << 52)));
                // Cut towards 0, so the sign needs no putting back
                let v = along.map(|c| trunc(c * scale));
                let mut r2 = v[0] * v[0];
                for c in &v[1..] {
                    r2 += c * c;
                }
                let r2 = if r2 > 1.0 { r2 } else { 1.0 };
                let weight = floor(16_777_216.0 / r2) * mass[i] * scale;
                for axis in 0..D {
                    let t = v[axis] * weight;
                    let t = if !CAPPED || t < CAP { t } else { CAP };
                    let t = if !CAPPED || t > -CAP { t } else { -CAP };
                    sums[axis][i] += floor(t);
                }
            }
        }
        flush(&mut sums, &mut force);
        force
    }
}

/// What the leaves' walks share, and the next leaf due (see [`Tree::repulsions_part`]).
#[derive(Debug, Clone)]
pub struct Lists<const D: usize = 2> {
    /// Every cell and every node (in tree order) as a body, copied to each leaf's list, `bodies`.
    cells: Bodies<D>,
    nodes: Bodies<D>,
    bodies: Bodies<D>,
    next: usize,
}

impl<const D: usize> Lists<D> {
    /// Whether every leaf of `tree` had its walk.
    pub fn done(&self, tree: &Tree<D>) -> bool {
        self.next >= tree.cells.len()
    }
}

impl<const D: usize> Tree<D> {
    /// The tree over `p` (Q8), each node weighing `mass`, its cells opened under theta `theta_q8` (theta in Q8; 0
    /// sums every pair).
    ///
    /// # Panics
    ///
    /// If there are more than `u32::MAX` nodes or cells.
    pub fn new(p: &[[i32; D]], mass: &[u32], theta_q8: u32) -> Self {
        const { assert!(D == 2 || D == 3, "a plane or space") };
        let n = p.len();
        let mut tree = Self {
            cells: Vec::with_capacity(2 * n),
            nodes: p
                .iter()
                .zip(mass)
                .enumerate()
                .map(|(v, (&at, &mass))| Node {
                    at,
                    key: [0; D],
                    mass,
                    index: index(v),
                })
                .collect(),
            leaf: vec![0; n],
            capped: false,
        };
        if n == 0 {
            return tree;
        }
        let (low, high) = bounds(&tree.nodes);
        let extent = (0..D).fold(0, |most, axis| high[axis].abs_diff(low[axis]).max(most));
        let k = extent.bit_width();
        let total: u64 = mass.iter().map(|&m| u64::from(m)).sum();
        tree.capped = total >= 1 << 16;
        // The root's side, its leading bit moved to bit 31, and one over it: a node's key needs no division
        let side = extent + 1;
        let up = side.leading_zeros();
        let one_over = (u64::MAX >> 1) / u64::from(side << up);
        for node in &mut tree.nodes {
            node.key = std::array::from_fn(|axis| {
                let offset = u64::from(node.at[axis].abs_diff(low[axis]) << up);
                ((offset * one_over) >> 32) as u32
            });
        }
        let root = Root {
            low,
            depth: k,
            shift: (total.bit_width() + k).saturating_sub(u64::BITS),
        };
        let mut spare = tree.nodes.clone();
        tree.build(
            &root,
            &mut spare,
            [0, n],
            0,
            threshold(u64::from(side), theta_q8),
        );
        tree
    }

    /// Adds the cell at `depth` over `nodes[from..to]`, which counts as one body past `far_from`, and its subtree,
    /// putting each child's nodes together by way of `spare`. What it holds is summed from its children, and from its
    /// nodes for a leaf.
    fn build(
        &mut self,
        root: &Root<D>,
        spare: &mut [Node<D>],
        [from, to]: [usize; 2],
        depth: u32,
        far_from: u64,
    ) -> Held<D> {
        let at = self.cells.len();
        let leaf = to - from <= LEAF || depth == root.depth;
        self.cells.push(Cell {
            centre: [0; D],
            mass: 0,
            far_from,
            skip: 0,
            nodes: if leaf {
                [index(from), index(to)]
            } else {
                [0, 0]
            },
        });
        let nodes = &mut self.nodes[from..to];
        let held = if leaf {
            let mut held = Held::NONE;
            for node in nodes {
                self.leaf[node.index as usize] = index(at);
                let m = u64::from(node.mass);
                held.mass += m;
                for axis in 0..D {
                    let offset = node.at[axis].abs_diff(root.low[axis]) >> root.shift;
                    held.moment[axis] += m * u64::from(offset);
                }
            }
            held
        } else {
            let child = |node: &Node<D>| {
                let bit = |axis: usize| (node.key[axis] >> (30 - depth)) as usize & 1;
                (0..D).fold(0, |c, axis| 2 * c + bit(axis))
            };
            // Where each child's nodes end, then where its next one goes
            let mut ends = [0; 8];
            let ends = &mut ends[..1 << D];
            for node in &*nodes {
                ends[child(node)] += 1;
            }
            let (mut next, mut sum) = ([0; 8], 0);
            for (end, next) in ends.iter_mut().zip(&mut next) {
                *next = sum;
                sum += *end;
                *end = sum;
            }
            let spared = &mut spare[from..to];
            spared.copy_from_slice(nodes);
            for node in &*spared {
                let c = child(node);
                nodes[next[c]] = *node;
                next[c] += 1;
            }
            let mut start = 0;
            let mut held = Held::NONE;
            for &mut end in ends {
                if start < end {
                    // Never under theta 0, whatever the depth
                    let far = if far_from == u64::MAX {
                        far_from
                    } else {
                        far_from >> 2
                    };
                    let child = self.build(root, spare, [from + start, from + end], depth + 1, far);
                    held.mass += child.mass;
                    for axis in 0..D {
                        held.moment[axis] += child.moment[axis];
                    }
                }
                start = end;
            }
            held
        };
        let skip = index(self.cells.len());
        let cell = &mut self.cells[at];
        cell.skip = skip;
        cell.mass = held.mass;
        cell.centre = std::array::from_fn(|axis| {
            // A 64-bit division per cell, never per pair; a cell without mass adds nothing wherever it is
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_possible_wrap,
                reason = "inside the cell"
            )]
            let offset = ((held.moment[axis] / held.mass.max(1)) << root.shift) as i32;
            root.low[axis] + offset
        });
        held
    }

    /// Every node's repulsion, `sum over bodies of mass * (p[v] - body) / d^2` in Q16 (see [`pair_term`]), with one
    /// walk per leaf: a cell counts as one body for all of a leaf's nodes when its side over its distance to the leaf's
    /// bounding box is below theta, and a cell holding the leaf never does. Returns the node-body pairs on the leaves' lists (the force budget's units).
    pub fn repulsions(&self, out: &mut [[i64; D]]) -> u64 {
        let mut lists = self.lists();
        #[cfg(not(target_arch = "wasm32"))]
        if self.nodes.len() >= SHARED_FROM {
            return self.shared_repulsions(&lists, out);
        }
        self.repulsions_part(&mut lists, usize::MAX, out).1
    }

    /// [`Tree::repulsions`], the leaves shared between threads.
    #[cfg(not(target_arch = "wasm32"))]
    fn shared_repulsions(&self, lists: &Lists<D>, out: &mut [[i64; D]]) -> u64 {
        let share = self.nodes.len().div_ceil(SHARES);
        // The cells' nodes follow each other in the leaves' order, so a range of cells has a range of nodes
        let mut ranges = Vec::with_capacity(SHARES);
        let (mut from, mut nodes) = (0, 0);
        for (at, cell) in self.cells.iter().enumerate() {
            nodes += (cell.nodes[1] - cell.nodes[0]) as usize;
            if nodes >= share || at + 1 == self.cells.len() {
                ranges.push(from..at + 1);
                (from, nodes) = (at + 1, 0);
            }
        }
        let sums = crate::side_by_side(ranges, |range| {
            let mut bodies = Bodies::room(self.cells.len() + self.nodes.len());
            let (mut forces, mut pairs) = (Vec::with_capacity(2 * share), 0);
            for at in range {
                pairs += self.leaf(at, [&lists.cells, &lists.nodes], &mut bodies, |v, force| {
                    forces.push((v, force));
                });
            }
            (forces, pairs)
        });
        let mut pairs = 0;
        for (forces, count) in sums {
            for (v, force) in forces {
                out[v as usize] = force;
            }
            pairs += count;
        }
        pairs
    }

    /// The start of a sum in parts.
    pub fn lists(&self) -> Lists<D> {
        let mut cells = Bodies::with_capacity(self.cells.len());
        let mut nodes = Bodies::with_capacity(self.nodes.len() + LANES);
        for cell in &self.cells {
            cells.push(cell.centre, cell.mass);
        }
        for node in &self.nodes {
            nodes.push(node.at, u64::from(node.mass));
        }
        for _ in 0..LANES {
            nodes.push([0; D], 0);
        }
        Lists {
            cells,
            nodes,
            bodies: Bodies::room(self.cells.len() + self.nodes.len()),
            next: 0,
        }
    }

    /// [`Tree::repulsions`] for the leaves due, until at least `most` nodes have theirs: in parts, the same sums.
    /// Returns how many nodes got theirs, 0 once all have, and the pairs.
    pub fn repulsions_part(
        &self,
        lists: &mut Lists<D>,
        most: usize,
        out: &mut [[i64; D]],
    ) -> (usize, u64) {
        let Lists {
            cells,
            nodes,
            bodies,
            next,
        } = lists;
        let (mut summed, mut pairs) = (0, 0);
        while summed < most && *next < self.cells.len() {
            let at = *next;
            *next += 1;
            let [from, to] = self.cells[at].nodes;
            summed += (to - from) as usize;
            pairs += self.leaf(at, [cells, nodes], bodies, |v, force| {
                out[v as usize] = force;
            });
        }
        (summed, pairs)
    }

    /// The walk for cell `at`, if it is a leaf: each of its nodes' index and repulsion to `put`. Returns the pairs.
    fn leaf(
        &self,
        at: usize,
        [cells, nodes]: [&Bodies<D>; 2],
        bodies: &mut Bodies<D>,
        mut put: impl FnMut(u32, [i64; D]),
    ) -> u64 {
        let leaf = &self.cells[at];
        let own = &self.nodes[leaf.nodes[0] as usize..leaf.nodes[1] as usize];
        if own.is_empty() {
            return 0;
        }
        let (low, high) = bounds(own);
        let mut count = 0;
        let mut i = 0;
        while i < self.cells.len() {
            let cell = &self.cells[i];
            // How far the centre lies outside the box, per axis: below 2^29, so the squares fit
            let mut d2 = 0;
            for axis in 0..D {
                let c = cell.centre[axis];
                let x = i64::from((low[axis] - c).max(c - high[axis]).max(0));
                d2 += x * x;
            }
            #[allow(clippy::cast_sign_loss, reason = "a sum of squares")]
            let d2 = d2 as u64;
            let holds = i <= at && at < cell.skip as usize;
            if !holds && d2 > cell.far_from {
                bodies.put(count, cells, i);
                count += 1;
                i = cell.skip as usize;
            } else if cell.nodes[0] < cell.nodes[1] {
                let [from, to] = cell.nodes.map(|v| v as usize);
                for batch in (from..to).step_by(LANES) {
                    bodies.put_batch(count + batch - from, nodes, batch);
                }
                count += to - from;
                i = cell.skip as usize;
            } else {
                i += 1;
            }
        }
        let whole = bodies.pad(count);
        for node in own {
            let force = if self.capped {
                bodies.repulsion::<true>(whole, node.at)
            } else {
                bodies.repulsion::<false>(whole, node.at)
            };
            put(node.index, force);
        }
        // Widened first: 65,536 nodes on one spot are past 32 bits, and a budget goes by this in WASM too
        own.len() as u64 * count as u64
    }

    /// Node `v`'s repulsion by its own walk from `at` (a cell counts as one body when its side over its distance to it is
    /// below theta), adding the bodies it summed to `pairs`: for runs where few nodes move.
    pub fn repulsion_of(&self, at: [i32; D], node: usize, pairs: &mut u64) -> [i64; D] {
        let away =
            |from: [i32; D]| -> [i32; D] { std::array::from_fn(|axis| at[axis] - from[axis]) };
        let own = self.leaf[node] as usize;
        let mut force = [0_i64; D];
        let add = |force: &mut [i64; D], term: [i64; D]| {
            for (sum, x) in force.iter_mut().zip(term) {
                *sum += x;
            }
        };
        let mut i = 0;
        while i < self.cells.len() {
            let cell = &self.cells[i];
            let along = away(cell.centre);
            let d2 = along
                .iter()
                .map(|&a| u64::from(a.unsigned_abs()).pow(2))
                .sum::<u64>();
            let holds = i <= own && own < cell.skip as usize;
            if !holds && d2 > cell.far_from {
                *pairs += 1;
                add(&mut force, pair_term(along, cell.mass));
                i = cell.skip as usize;
                continue;
            }
            let [from, to] = cell.nodes;
            if from < to {
                for other in &self.nodes[from as usize..to as usize] {
                    let along = away(other.at);
                    if other.index as usize != node && along != [0; D] {
                        *pairs += 1;
                        add(&mut force, pair_term(along, u64::from(other.mass)));
                    }
                }
                i = cell.skip as usize;
            } else {
                i += 1;
            }
        }
        force
    }
}

/// The least and greatest coordinates of `nodes`.
fn bounds<const D: usize>(nodes: &[Node<D>]) -> ([i32; D], [i32; D]) {
    let (mut low, mut high) = ([i32::MAX; D], [i32::MIN; D]);
    for node in nodes {
        for axis in 0..D {
            low[axis] = low[axis].min(node.at[axis]);
            high[axis] = high[axis].max(node.at[axis]);
        }
    }
    (low, high)
}

#[cfg(test)]
mod tests {
    use kosmeo_core::rng::Rng;

    use super::*;

    fn scatter(n: usize, seed: u64) -> (Vec<[i32; 2]>, Vec<u32>) {
        let mut rng = Rng::new(seed);
        let p = (0..n)
            .map(|_| [0, 1].map(|_| crate::quantise(rng.next_f64() * 400.0 - 200.0)))
            .collect();
        let mass = (0..n)
            .map(|_| 1 + u32::try_from(rng.below(6)).expect("small"))
            .collect();
        (p, mass)
    }

    #[test]
    #[allow(clippy::cast_possible_truncation, reason = "random bits")]
    fn summed_bodies_are_pair_terms_to_the_bit() {
        let mut rng = Rng::new(5);
        for round in 0..20_000 {
            let mut point = || {
                [0; 2].map(|_: i32| {
                    let x = (rng.next_u64() as i32) >> (3 + rng.below(28));
                    x.clamp(-crate::POS_MAX, crate::POS_MAX)
                })
            };
            let (at, mut from) = (point(), vec![point(), point(), point()]);
            from.push(at);
            let (mut bodies, mut room) = (Bodies::with_capacity(0), Bodies::room(4));
            let mut want = [0_i64; 2];
            for from in from {
                // Up to 2^44, a cell of 2^20 nodes of 2^24
                let mass = rng.next_u64() >> (20 + rng.below(44));
                bodies.push(from, mass);
                let t = pair_term([at[0] - from[0], at[1] - from[1]], mass);
                want = [want[0] + t[0], want[1] + t[1]];
            }
            // Over an older, longer list
            room.mass.fill(9.0);
            for i in 0..4 {
                room.put(i, &bodies, i);
            }
            let whole = room.pad(4);
            assert_eq!(
                room.repulsion::<true>(whole, at),
                want,
                "round {round}: {bodies:?} {at:?}"
            );
            // Under a total mass of 2^16 no term reaches the cap, however near the body
            if room.mass.iter().sum::<f64>() < 65_536.0 {
                assert_eq!(room.repulsion::<false>(whole, at), want, "round {round}");
            }
        }
    }

    #[test]
    fn the_parts_sum_to_the_whole() {
        let (p, mass) = scatter(5_000, 9);
        let tree = Tree::new(&p, &mass, 154);
        let mut whole = vec![[0; 2]; p.len()];
        let pairs = tree.repulsions(&mut whole);
        for most in [1, 7, 2_048] {
            let mut lists = tree.lists();
            let (mut out, mut sum) = (vec![[0; 2]; p.len()], (0, 0));
            loop {
                let (nodes, pairs) = tree.repulsions_part(&mut lists, most, &mut out);
                if nodes == 0 {
                    break;
                }
                // Whole leaves
                assert!(nodes < most + LEAF);
                sum = (sum.0 + nodes, sum.1 + pairs);
            }
            assert_eq!((sum, &out), ((p.len(), pairs), &whole), "parts of {most}");
        }
    }

    #[test]
    fn a_long_run_of_capped_terms_sums_exactly() {
        // Odd bodies at the cap, past two flushes, with one small one on top: a sum past 2^53 would lose it
        let n = 2 * FLUSH * LANES + LANES + 3;
        let mut bodies = Bodies::with_capacity(0);
        let mut want = [0_i64; 2];
        for i in 0..n {
            let (from, mass) = if i % LANES == 1 {
                ([-300, 7], 1)
            } else {
                ([-1, 0], 1 << 44)
            };
            bodies.push(from, mass);
            let t = pair_term([-from[0], -from[1]], mass);
            want = [want[0] + t[0], want[1] + t[1]];
        }
        assert!(want[0] > 1 << 53);
        for _ in 0..LANES {
            bodies.push([0, 0], 0);
        }
        let whole = bodies.pad(n);
        assert_eq!(bodies.repulsion::<true>(whole, [0, 0]), want);
    }

    #[test]
    fn theta_zero_sums_every_pair() {
        let (p, mass) = scatter(200, 5);
        let tree = Tree::new(&p, &mass, 0);
        let mut out = vec![[0_i64; 2]; p.len()];
        tree.repulsions(&mut out);
        for v in 0..p.len() {
            let mut want = [0_i64; 2];
            for u in (0..p.len()).filter(|&u| u != v) {
                let t = pair_term([p[v][0] - p[u][0], p[v][1] - p[u][1]], u64::from(mass[u]));
                want = [want[0] + t[0], want[1] + t[1]];
            }
            assert_eq!(out[v], want, "node {v}");
        }
    }

    #[test]
    fn the_sums_follow_the_nodes_not_their_order() {
        let (p, mass) = scatter(3_000, 9);
        let mut order: Vec<usize> = (0..p.len()).collect();
        let mut rng = Rng::new(1);
        for i in (1..order.len()).rev() {
            order.swap(i, rng.below(i + 1));
        }
        let moved: Vec<[i32; 2]> = order.iter().map(|&v| p[v]).collect();
        let weights: Vec<u32> = order.iter().map(|&v| mass[v]).collect();
        let (mut first, mut second) = (vec![[0; 2]; p.len()], vec![[0; 2]; p.len()]);
        let pairs_a = Tree::new(&p, &mass, 230).repulsions(&mut first);
        let pairs_b = Tree::new(&moved, &weights, 230).repulsions(&mut second);
        assert_eq!(pairs_a, pairs_b);
        for (i, &v) in order.iter().enumerate() {
            assert_eq!(second[i], first[v], "node {v}");
        }
        // One node's own walk the same way
        let tree = Tree::new(&moved, &weights, 230);
        let (mut count, mut again) = (0, 0);
        assert_eq!(
            tree.repulsion_of(moved[7], 7, &mut count),
            Tree::new(&p, &mass, 230).repulsion_of(p[order[7]], order[7], &mut again)
        );
        assert_eq!(count, again);
    }

    #[test]
    fn the_heaviest_widest_tree_keeps_its_centres() {
        // Two groups in opposite corners of the range, every mass at its limit: without the shift the root's moment is
        // past 2^64
        let (end, heavy) = (crate::POS_MAX, (1 << 24) - 1);
        let p: Vec<[i32; 2]> = (0..6_000)
            .map(|v| if v % 2 == 0 { [-end; 2] } else { [end; 2] })
            .collect();
        let tree = Tree::new(&p, &vec![heavy; 6_000], 230);
        let near = |centre: [i32; 2], want: i32| centre.iter().all(|c| c.abs_diff(want) <= 8);
        assert!(near(tree.cells[0].centre, 0), "{:?}", tree.cells[0]);
        for cell in &tree.cells[1..] {
            let want = if cell.centre[0] < 0 { -end } else { end };
            assert!(near(cell.centre, want), "{cell:?}");
        }
    }

    #[test]
    fn one_spot_stays_finite() {
        let p = vec![[0, 0]; 1_000];
        let mass = vec![1; 1_000];
        let tree = Tree::new(&p, &mass, 230);
        let mut out = vec![[1_i64; 2]; p.len()];
        tree.repulsions(&mut out);
        assert!(out.iter().all(|f| *f == [0, 0]));
    }

    /// `n` nodes over a cube, with masses of 1 to 6.
    fn scatter3(n: usize, seed: u64) -> (Vec<[i32; 3]>, Vec<u32>) {
        let mut rng = Rng::new(seed);
        let p = (0..n)
            .map(|_| [0; 3].map(|_: i32| crate::quantise(rng.next_f64() * 400.0 - 200.0)))
            .collect();
        let mass = (0..n)
            .map(|_| 1 + u32::try_from(rng.below(6)).expect("small"))
            .collect();
        (p, mass)
    }

    /// Every node's sum over every other one.
    fn over_pairs(p: &[[i32; 3]], mass: &[u32]) -> Vec<[i64; 3]> {
        p.iter()
            .map(|at| {
                let mut sum = [0; 3];
                for (from, &mass) in p.iter().zip(mass) {
                    let along: [i32; 3] = std::array::from_fn(|axis| at[axis] - from[axis]);
                    let term = pair_term(along, u64::from(mass));
                    sum = std::array::from_fn(|axis| sum[axis] + term[axis]);
                }
                sum
            })
            .collect()
    }

    #[test]
    fn the_octree_under_theta_0_is_the_sum_over_pairs() {
        let (p, mass) = scatter3(500, 5);
        let want = over_pairs(&p, &mass);
        let tree = Tree::new(&p, &mass, 0);
        let mut out = vec![[0; 3]; p.len()];
        tree.repulsions(&mut out);
        assert_eq!(out, want);
        let mut pairs = 0;
        for v in 0..p.len() {
            assert_eq!(tree.repulsion_of(p[v], v, &mut pairs), want[v], "node {v}");
        }
        assert_eq!(pairs, 500 * 499);
    }

    #[test]
    #[allow(clippy::cast_precision_loss, reason = "a share")]
    fn a_cell_holding_the_node_never_counts_as_one_body() {
        // Light nodes near the origin and heavy ones far off, which pull the root's centre far enough out to pass the
        // test for a light node's leaf: as one body, the root would hide that node's neighbours
        let mut rng = Rng::new(3);
        let mut near = |at: f64, reach: f64| {
            [0; 3].map(|_: i32| crate::quantise(at + reach * (rng.next_f64() - 0.5)))
        };
        let mut p: Vec<[i32; 3]> = (0..24).map(|_| near(0.0, 0.5)).collect();
        p.extend((0..40).map(|_| near(100.0, 4.0)));
        let mass: Vec<u32> = (0..64).map(|v| if v < 24 { 1 } else { 1_000 }).collect();
        let want = over_pairs(&p, &mass);
        let length = |v: [i64; 3]| {
            v.iter()
                .map(|&x| (x as f64) * (x as f64))
                .sum::<f64>()
                .sqrt()
        };
        for theta in [179, 230] {
            let tree = Tree::new(&p, &mass, theta);
            let mut out = vec![[0; 3]; p.len()];
            tree.repulsions(&mut out);
            for v in 0..24 {
                for got in [out[v], tree.repulsion_of(p[v], v, &mut 0)] {
                    let off = length([0, 1, 2].map(|axis| got[axis] - want[v][axis]));
                    let share = off / length(want[v]);
                    assert!(share < 0.1, "node {v} at theta {theta}: off by {share}");
                }
            }
        }
    }

    #[test]
    #[allow(clippy::cast_precision_loss, reason = "a share")]
    fn the_octree_at_theta_0_9_is_near_it() {
        let (p, mass) = scatter3(5_000, 6);
        let want = over_pairs(&p, &mass);
        let mut out = vec![[0; 3]; p.len()];
        let pairs = Tree::new(&p, &mass, 230).repulsions(&mut out);
        let square = |x: i64| (x as f64) * (x as f64);
        let (mut off, mut all) = (0.0, 0.0);
        for (got, want) in out.iter().flatten().zip(want.iter().flatten()) {
            off += square(got - want);
            all += square(*want);
        }
        let error = (off / all).sqrt();
        // f64 cells are off by 3.4 to 3.7 % here
        assert!(error < 0.04, "{error}");
        assert!(pairs < 5_000 * 1_000, "{pairs}");
    }

    #[test]
    fn the_octree_doesn_t_read_the_order_of_nodes() {
        let (p, mass) = scatter3(3_000, 9);
        // 7 shares no factor with 3,000, so this is a permutation
        let order: Vec<usize> = (0..p.len()).map(|v| v * 7 % p.len()).collect();
        let moved: Vec<[i32; 3]> = order.iter().map(|&v| p[v]).collect();
        let weights: Vec<u32> = order.iter().map(|&v| mass[v]).collect();
        let (mut first, mut second) = (vec![[0; 3]; p.len()], vec![[0; 3]; p.len()]);
        assert_eq!(
            Tree::new(&p, &mass, 230).repulsions(&mut first),
            Tree::new(&moved, &weights, 230).repulsions(&mut second)
        );
        for (i, &v) in order.iter().enumerate() {
            assert_eq!(second[i], first[v], "node {v}");
        }
    }

    #[test]
    fn the_octree_s_parts_sum_to_the_whole() {
        let (p, mass) = scatter3(5_000, 9);
        let tree = Tree::new(&p, &mass, 154);
        let mut whole = vec![[0; 3]; p.len()];
        let pairs = tree.repulsions(&mut whole);
        for most in [1, 7, 2_048] {
            let mut lists = tree.lists();
            let (mut out, mut sum) = (vec![[0; 3]; p.len()], (0, 0));
            while !lists.done(&tree) {
                let (nodes, pairs) = tree.repulsions_part(&mut lists, most, &mut out);
                sum = (sum.0 + nodes, sum.1 + pairs);
            }
            assert_eq!((sum, &out), ((p.len(), pairs), &whole), "parts of {most}");
        }
    }

    #[test]
    fn a_line_a_plane_and_a_spot_in_space_stay_finite() {
        let mut rng = Rng::new(3);
        let mass = vec![1; 1_000];
        for axes in 0..3 {
            let p: Vec<[i32; 3]> = (0..1_000)
                .map(|_| {
                    let far = [0; 3].map(|_: i32| crate::quantise(rng.next_f64() * 400.0));
                    std::array::from_fn(|axis| if axis < axes { far[axis] } else { 9 })
                })
                .collect();
            let mut out = vec![[1; 3]; p.len()];
            Tree::new(&p, &mass, 230).repulsions(&mut out);
            for force in &out {
                // Nothing pushes out of the line or the plane
                assert!(force[axes..].iter().all(|&x| x == 0), "{axes}: {force:?}");
            }
            assert_eq!(out.iter().flatten().any(|&x| x != 0), axes > 0);
        }
    }

    #[test]
    fn a_plane_in_space_has_the_quadtree_s_sums() {
        let (p, mass) = scatter(3_000, 4);
        let flat: Vec<[i32; 3]> = p.iter().map(|&[x, y]| [x, y, 0]).collect();
        let (mut plane, mut space) = (vec![[0; 2]; p.len()], vec![[0; 3]; p.len()]);
        assert_eq!(
            Tree::new(&p, &mass, 230).repulsions(&mut plane),
            Tree::new(&flat, &mass, 230).repulsions(&mut space)
        );
        for (want, got) in plane.iter().zip(&space) {
            assert_eq!([want[0], want[1], 0], *got);
        }
    }
}
