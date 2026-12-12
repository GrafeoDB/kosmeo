//! The adaptive integer quadtree: Barnes and Hut's far field on Q8 positions, built the same way on the CPU and the
//! GPU.
//!
//! Positions become Morton keys relative to their bounding box (axis 0 the higher bit of each pair), sorted by a stable
//! LSD radix sort, so a cell is a run of keys sharing a prefix and its children are the runs of its next two bits. A
//! cell's side is a power of two in Q8. Masses and moments are exact integer sums, so neither the build nor the
//! repulsion depends on the order nodes come in.
//!
//! Limits: node masses below 2^24 and at most 2^20 nodes, so a cell's moment fits a `u64` and a node's force sum an
//! `i64`.

use crate::scalar::{div_floor, floor, norm_shift};

/// Cells with at most this many nodes are leaves.
const LEAF: usize = 8;
/// A single body's term is capped at this, per axis, so a node's sum of up to 2^21 terms fits an `i64`.
const TERM_CAP: i64 = 1 << 40;
/// A centre of mass is kept to this many bits inside its cell.
const MOMENT_BITS: u32 = 16;
/// A square cell of side `2^k` in Q8. Cells are stored depth first, so a cell's first child follows it.
#[derive(Debug, Clone, Copy)]
struct Cell {
    /// The centre of mass, in Q8.
    centre: [i32; 2],
    /// The total mass inside.
    mass: u64,
    /// The squared distance past which it counts as one body (see [`threshold`]).
    far_from: u64,
    /// The index of the first cell after this one's subtree.
    skip: u32,
    /// For a leaf, its nodes as a range of `order`; empty for a cell with children.
    nodes: [u32; 2],
}

/// The quadtree over Q8 positions and integer masses.
#[derive(Debug, Clone)]
pub struct Tree {
    cells: Vec<Cell>,
    order: Vec<u32>,
    /// Per node, the leaf cell that holds it.
    leaf: Vec<u32>,
    /// Theta in Q8.
    theta: u32,
}

fn index(value: usize) -> u32 {
    u32::try_from(value).expect("node and cell counts fit in u32")
}

/// The bits of `x` spread to the even positions of a `u64`.
fn spread(x: u32) -> u64 {
    let mut x = u64::from(x);
    x = (x | (x << 16)) & 0x0000_FFFF_0000_FFFF;
    x = (x | (x << 8)) & 0x00FF_00FF_00FF_00FF;
    x = (x | (x << 4)) & 0x0F0F_0F0F_0F0F_0F0F;
    x = (x | (x << 2)) & 0x3333_3333_3333_3333;
    (x | (x << 1)) & 0x5555_5555_5555_5555
}

/// The squared distance a cell must exceed to count as one body under `theta_q8` (theta in Q8):
/// `side^2 * 256^2 < theta^2 * d2`, that is `d2 > floor(side^2 * 2^16 / theta^2)`; never under theta 0. `side` is the
/// extent of the cell's own nodes in Q8 (tighter than the cell's square, so a clumped cell counts as one body sooner). A
/// constant of one walk, one division per cell (never per pair), so each test is one comparison.
fn threshold(side: u32, theta_q8: u32) -> u64 {
    let (side, theta) = (u64::from(side), u64::from(theta_q8));
    let a = theta * theta;
    if a == 0 {
        u64::MAX
    } else if side < 1 << 24 {
        ((side * side) << 16) / a
    } else {
        u64::try_from((u128::from(side * side) << 16) / u128::from(a)).unwrap_or(u64::MAX)
    }
}

/// The repulsion term of one body of `mass` at `along = p[v] - p[body]` (Q8): `mass * along / d^2` in Q16 of one over a
/// layout unit, through an 8-bit mantissa of `along` and one 32-bit division; a body on the same spot adds nothing, and each axis is capped at plus or minus 2^40.
pub fn pair_term(along: [i32; 2], mass: u64) -> [i64; 2] {
    if along == [0, 0] || mass == 0 {
        return [0, 0];
    }
    let (v, s) = norm_shift(along, 8);
    let r2 = (v[0] * v[0] + v[1] * v[1]).unsigned_abs();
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

/// Bodies for [`Bodies::repulsion`]: positions in Q8, and masses as f32, which holds their 24 leading bits exactly.
#[derive(Debug, Default)]
struct Bodies {
    x: Vec<i32>,
    y: Vec<i32>,
    mass: Vec<f32>,
}

impl Bodies {
    #[allow(
        clippy::cast_precision_loss,
        reason = "24 significant bits are exact in f32"
    )]
    fn push(&mut self, at: [i32; 2], mass: u64) {
        self.x.push(at[0]);
        self.y.push(at[1]);
        // The 24 leading bits, as `pair_term` keeps
        let me = mass.bit_width().saturating_sub(24);
        self.mass.push(((mass >> me) << me) as f32);
    }

    /// Room for `n` bodies and a copy past them, all without mass.
    fn room(n: usize) -> Self {
        let n = (n + LANES).next_multiple_of(LANES);
        Self {
            x: vec![0; n],
            y: vec![0; n],
            mass: vec![0.0; n],
        }
    }

    /// Copies `from`'s body `i` to `at`.
    fn put(&mut self, at: usize, from: &Self, i: usize) {
        self.x[at] = from.x[i];
        self.y[at] = from.y[i];
        self.mass[at] = from.mass[i];
    }

    /// Copies `from`'s bodies from `i` on to `at`, [`LANES`] of them whatever the number wanted: a copy of a fixed size
    /// is a few loads and stores, where WASM makes a call of any other. Both must have room for them.
    fn put_batch(&mut self, at: usize, from: &Self, i: usize) {
        fn copy<T: Copy>(to: &mut [T], at: usize, from: &[T], i: usize) {
            let batch: [T; LANES] = *from[i..].first_chunk().expect("padded");
            *to[at..].first_chunk_mut().expect("room") = batch;
        }
        copy(&mut self.x, at, &from.x, i);
        copy(&mut self.y, at, &from.y, i);
        copy(&mut self.mass, at, &from.mass, i);
    }

    /// Fills the batch that holds the body before `n` with bodies of no mass; the length of the whole batches.
    fn pad(&mut self, n: usize) -> usize {
        let end = n.next_multiple_of(LANES);
        self.mass[n..end].fill(0.0);
        end
    }

    /// The sum of [`pair_term`] over the first `n` bodies (whole batches), to the bit. Each step is `pair_term`'s, on
    /// values its float type holds exactly (f32 up to 24 significant bits, f64 for the products and sums), so a batch
    /// gives the same integers in SIMD.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "whole numbers the type holds, and a sign bit"
    )]
    fn repulsion(&self, n: usize, at: [i32; 2]) -> [i64; 2] {
        const CAP: f64 = TERM_CAP as f64;
        // Per axis and lane; a lane's sum of up to 2^13 terms is exact in f64, so the whole numbers move to `force` in
        // time
        let (mut force, mut sums) = ([0_i64; 2], [[0.0_f64; LANES]; 2]);
        let flush = |sums: &mut [[f64; LANES]; 2], force: &mut [i64; 2]| {
            for axis in 0..2 {
                #[allow(clippy::cast_possible_truncation, reason = "whole numbers")]
                let whole = sums[axis].iter().map(|&s| s as i64).sum::<i64>();
                force[axis] += whole;
                sums[axis] = [0.0; LANES];
            }
        };
        let batches = self.x[..n]
            .as_chunks::<LANES>()
            .0
            .iter()
            .zip(self.y[..n].as_chunks::<LANES>().0)
            .zip(self.mass[..n].as_chunks::<LANES>().0);
        for (batch, ((x, y), mass)) in batches.enumerate() {
            if batch % 4096 == 4095 {
                flush(&mut sums, &mut force);
            }
            // Per axis and lane, the mantissa times the quotient, signed; per lane, the mass over the mantissa's shift
            let (mut push, mut weight) = ([[0.0_f32; LANES]; 2], [0.0_f32; LANES]);
            for i in 0..LANES {
                let along = [at[0] - x[i], at[1] - y[i]];
                // Without the bit 8 below the leading one, so f32 can't round a value up into its 8 leading bits, the
                // only ones the mantissa keeps
                let size = along.map(|c| {
                    let c = c.abs();
                    (c & !(c >> 8)) as f32
                });
                let m = if size[0] > size[1] { size[0] } else { size[1] };
                let m = if m > 128.0 { m } else { 128.0 };
                // 2^-s of the mantissa's shift: 128 over the power of two at or below m, by their exponents
                let scale = f32::from_bits(((2 * 127 + 7) << 23) - (m.to_bits() & (0xFF << 23)));
                let v = size.map(|c| floor_f32(c * scale));
                let r2 = v[0] * v[0] + v[1] * v[1];
                let r2 = if r2 > 1.0 { r2 } else { 1.0 };
                let q = floor_f32(16_777_216.0 / r2);
                for axis in 0..2 {
                    let sign = along[axis] as u32 & (1 << 31);
                    push[axis][i] = f32::from_bits((v[axis] * q).to_bits() | sign);
                }
                weight[i] = mass[i] * scale;
            }
            for axis in 0..2 {
                for i in 0..LANES {
                    let t = f64::from(push[axis][i]) * f64::from(weight[i]);
                    let t = if t < CAP { t } else { CAP };
                    let t = if t > -CAP { t } else { -CAP };
                    sums[axis][i] += floor(t);
                }
            }
        }
        flush(&mut sums, &mut force);
        force
    }
}

/// The floor of `x`, for `x` from 0 to 2^24, without the call [`f32::floor`] is on x86-64's baseline (see [`floor`]).
#[inline]
fn floor_f32(x: f32) -> f32 {
    if cfg!(not(target_arch = "x86_64")) {
        return x.floor();
    }
    // From 2^23 up every f32 is whole, and the sum would round it
    const WHOLE: f32 = 8_388_608.0;
    let near = (x + WHOLE) - WHOLE;
    let near = if near > x { near - 1.0 } else { near };
    if x < WHOLE { near } else { x }
}

impl Tree {
    /// The tree over `p` (Q8), each node weighing `mass`, its cells opened under theta `theta_q8` (theta in Q8; 0
    /// sums every pair).
    ///
    /// # Panics
    ///
    /// If there are more than `u32::MAX` nodes or cells.
    pub fn new(p: &[[i32; 2]], mass: &[u32], theta_q8: u32) -> Self {
        let n = p.len();
        let mut tree = Self {
            cells: Vec::with_capacity(2 * n),
            order: Vec::with_capacity(n),
            leaf: vec![0; n],
            theta: theta_q8,
        };
        if n == 0 {
            return tree;
        }
        let (mut low, mut high) = ([i32::MAX; 2], [i32::MIN; 2]);
        for q in p {
            for axis in 0..2 {
                low[axis] = low[axis].min(q[axis]);
                high[axis] = high[axis].max(q[axis]);
            }
        }
        let extent = (high[0].abs_diff(low[0])).max(high[1].abs_diff(low[1]));
        let k = extent.bit_width();
        let keys: Vec<u64> = p
            .iter()
            .map(|q| (spread(q[0].abs_diff(low[0])) << 1) | spread(q[1].abs_diff(low[1])))
            .collect();
        tree.order = radix_sort(&keys, 2 * k);
        let sorted: Vec<u64> = tree.order.iter().map(|&v| keys[v as usize]).collect();
        tree.build(p, mass, &sorted, [0, n], low, k);
        tree
    }

    /// Adds the cell over `order[from..to]` (their keys `sorted[from..to]`), its corner at `corner`, side `2^k`, and
    /// its subtree.
    fn build(
        &mut self,
        p: &[[i32; 2]],
        mass: &[u32],
        sorted: &[u64],
        [from, to]: [usize; 2],
        corner: [i32; 2],
        k: u32,
    ) {
        let sh = k.saturating_sub(MOMENT_BITS);
        let (mut total, mut moment) = (0_u64, [0_u64; 2]);
        let (mut low, mut high) = ([i32::MAX; 2], [i32::MIN; 2]);
        for &v in &self.order[from..to] {
            let v = v as usize;
            for axis in 0..2 {
                low[axis] = low[axis].min(p[v][axis]);
                high[axis] = high[axis].max(p[v][axis]);
            }
            let m = u64::from(mass[v]);
            total += m;
            for axis in 0..2 {
                moment[axis] += m * u64::from(p[v][axis].abs_diff(corner[axis]) >> sh);
            }
        }
        let centre = if total > 0 {
            // A 64-bit division per cell, never per pair
            std::array::from_fn(|axis| {
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_possible_wrap,
                    reason = "inside the cell"
                )]
                let offset = ((moment[axis] / total) << sh) as i32;
                corner[axis] + offset
            })
        } else {
            p[self.order[from] as usize]
        };
        let at = self.cells.len();
        let leaf = to - from <= LEAF || k == 0;
        if leaf {
            for &v in &self.order[from..to] {
                self.leaf[v as usize] = index(at);
            }
        }
        self.cells.push(Cell {
            centre,
            mass: total,
            far_from: threshold(
                high[0].abs_diff(low[0]).max(high[1].abs_diff(low[1])),
                self.theta,
            ),
            skip: 0,
            nodes: if leaf {
                [index(from), index(to)]
            } else {
                [0, 0]
            },
        });
        if !leaf {
            let child = |key: u64| (key >> (2 * (k - 1))) & 3;
            let mut start = from;
            for bits in 0..4_u64 {
                let end = from + sorted[from..to].partition_point(|&key| child(key) <= bits);
                if start < end {
                    let half = 1_i32 << (k - 1);
                    let corner = [
                        corner[0] + if bits & 2 == 0 { 0 } else { half },
                        corner[1] + if bits & 1 == 0 { 0 } else { half },
                    ];
                    self.build(p, mass, sorted, [start, end], corner, k - 1);
                }
                start = end;
            }
        }
        self.cells[at].skip = index(self.cells.len());
    }

    /// Every node's repulsion, `sum over bodies of mass * (p[v] - body) / d^2` in Q16 (see [`pair_term`]), with one
    /// walk per leaf as [`Tree`]'s f64 counterpart does: a cell counts as one body for all of a leaf's nodes when its
    /// side over its distance to the leaf's bounding box is below theta , and a
    /// cell holding the leaf never does. Returns the node-body pairs on the leaves' lists (the force budget's units).
    pub fn repulsions(&self, p: &[[i32; 2]], mass: &[u32], out: &mut [[i64; 2]]) -> u64 {
        // Every cell and every node (in tree order) as a body once, copied to each leaf's list
        let (mut cells, mut nodes) = (Bodies::default(), Bodies::default());
        for cell in &self.cells {
            cells.push(cell.centre, cell.mass);
        }
        for &v in &self.order {
            nodes.push(p[v as usize], u64::from(mass[v as usize]));
        }
        for _ in 0..LANES {
            nodes.push([0, 0], 0);
        }
        let mut bodies = Bodies::room(self.cells.len() + self.order.len());
        let mut pairs = 0_u64;
        for (at, leaf) in self
            .cells
            .iter()
            .enumerate()
            .filter(|(_, c)| c.nodes[0] < c.nodes[1])
        {
            let own = &self.order[leaf.nodes[0] as usize..leaf.nodes[1] as usize];
            let (mut low, mut high) = ([i32::MAX; 2], [i32::MIN; 2]);
            for &v in own {
                for axis in 0..2 {
                    low[axis] = low[axis].min(p[v as usize][axis]);
                    high[axis] = high[axis].max(p[v as usize][axis]);
                }
            }
            let mut count = 0;
            let mut i = 0;
            while i < self.cells.len() {
                let cell = &self.cells[i];
                // How far the centre lies outside the box, per axis: below 2^29, so the squares fit
                let [x, y] = [0, 1].map(|axis| {
                    let c = cell.centre[axis];
                    i64::from((low[axis] - c).max(c - high[axis]).max(0))
                });
                #[allow(clippy::cast_sign_loss, reason = "a sum of squares")]
                let d2 = (x * x + y * y) as u64;
                let holds = i <= at && at < cell.skip as usize;
                if !holds && d2 > cell.far_from {
                    bodies.put(count, &cells, i);
                    count += 1;
                    i = cell.skip as usize;
                } else if cell.nodes[0] < cell.nodes[1] {
                    let [from, to] = cell.nodes.map(|v| v as usize);
                    for batch in (from..to).step_by(LANES) {
                        bodies.put_batch(count + batch - from, &nodes, batch);
                    }
                    count += to - from;
                    i = cell.skip as usize;
                } else {
                    i += 1;
                }
            }
            pairs += (own.len() * count) as u64;
            let whole = bodies.pad(count);
            for &v in own {
                out[v as usize] = bodies.repulsion(whole, p[v as usize]);
            }
        }
        pairs
    }

    /// Node `v`'s repulsion by its own walk (a cell counts as one body when its side over its distance to `p[v]` is
    /// below theta), adding the bodies it summed to `pairs`: for runs where few nodes move.
    pub fn repulsion_of(
        &self,
        p: &[[i32; 2]],
        mass: &[u32],
        node: usize,
        pairs: &mut u64,
    ) -> [i64; 2] {
        let at = p[node];
        let own = self.leaf[node] as usize;
        let mut force = [0_i64; 2];
        let mut i = 0;
        while i < self.cells.len() {
            let cell = &self.cells[i];
            let along = [at[0] - cell.centre[0], at[1] - cell.centre[1]];
            let d2 = along
                .iter()
                .map(|&a| u64::from(a.unsigned_abs()).pow(2))
                .sum::<u64>();
            let holds = i <= own && own < cell.skip as usize;
            if !holds && d2 > cell.far_from {
                *pairs += 1;
                let t = pair_term(along, cell.mass);
                force = [force[0] + t[0], force[1] + t[1]];
                i = cell.skip as usize;
                continue;
            }
            let [from, to] = cell.nodes;
            if from < to {
                for &u in &self.order[from as usize..to as usize] {
                    let u = u as usize;
                    let along = [at[0] - p[u][0], at[1] - p[u][1]];
                    if u != node && along != [0, 0] {
                        *pairs += 1;
                        let t = pair_term(along, u64::from(mass[u]));
                        force = [force[0] + t[0], force[1] + t[1]];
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

/// The node indices ordered by `keys` (ties in index order), by a stable LSD radix sort of 8 bits a pass over the low
/// `bits` bits: counting sorts with a prefix sum each, the same on the CPU and the GPU.
fn radix_sort(keys: &[u64], bits: u32) -> Vec<u32> {
    let mut order: Vec<u32> = (0..index(keys.len())).collect();
    let mut next = vec![0_u32; keys.len()];
    for pass in 0..bits.div_ceil(8) {
        let digit = |v: u32| ((keys[v as usize] >> (8 * pass)) & 0xFF) as usize;
        let mut count = [0_usize; 257];
        for &v in &order {
            count[digit(v) + 1] += 1;
        }
        for d in 0..256 {
            count[d + 1] += count[d];
        }
        for &v in &order {
            let d = digit(v);
            next[count[d]] = v;
            count[d] += 1;
        }
        std::mem::swap(&mut order, &mut next);
    }
    order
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
            let (mut bodies, mut room) = (Bodies::default(), Bodies::room(4));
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
                room.repulsion(whole, at),
                want,
                "round {round}: {bodies:?} {at:?}"
            );
        }
    }

    #[test]
    #[allow(clippy::cast_precision_loss, reason = "below 2^24")]
    fn f32_quotients_are_the_whole_ones() {
        // Every squared length two 8-bit mantissas can have
        for r2 in 1..=2 * 255 * 255_u32 {
            let want = div_floor(1 << 24, r2) as f32;
            assert_eq!(floor_f32(16_777_216.0 / r2 as f32), want, "{r2}");
        }
    }

    #[test]
    fn theta_zero_sums_every_pair() {
        let (p, mass) = scatter(200, 5);
        let tree = Tree::new(&p, &mass, 0);
        let mut out = vec![[0_i64; 2]; p.len()];
        tree.repulsions(&p, &mass, &mut out);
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
        let pairs_a = Tree::new(&p, &mass, 230).repulsions(&p, &mass, &mut first);
        let pairs_b = Tree::new(&moved, &weights, 230).repulsions(&moved, &weights, &mut second);
        assert_eq!(pairs_a, pairs_b);
        for (i, &v) in order.iter().enumerate() {
            assert_eq!(second[i], first[v], "node {v}");
        }
        // One node's own walk the same way
        let tree = Tree::new(&moved, &weights, 230);
        let (mut count, mut again) = (0, 0);
        assert_eq!(
            tree.repulsion_of(&moved, &weights, 7, &mut count),
            Tree::new(&p, &mass, 230).repulsion_of(&p, &mass, order[7], &mut again)
        );
        assert_eq!(count, again);
    }

    #[test]
    fn one_spot_stays_finite() {
        let p = vec![[0, 0]; 1_000];
        let mass = vec![1; 1_000];
        let tree = Tree::new(&p, &mass, 230);
        let mut out = vec![[1_i64; 2]; p.len()];
        tree.repulsions(&p, &mass, &mut out);
        assert!(out.iter().all(|f| *f == [0, 0]));
    }
}
