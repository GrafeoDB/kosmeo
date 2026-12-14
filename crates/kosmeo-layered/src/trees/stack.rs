//! Leaf stacking for `tree`: a node's leaf children leave the row and go into a block under it, so a folder of many
//! files doesn't stretch the drawing into a strip. In the block each leaf sits on a short row, rows closer than L,
//! and fan rows (the default) put each leaf where the straight edge from its parent passes clear of every leaf above
//! it, so stacking adds no nodes on edges. A plain grid (`Stacking::Grid`) is kept as the measured reference.
//!
//! The tree is laid out with each block as one node of the block's width, plus a column of such nodes down through
//! every layer the block reaches, so nothing else is placed there; the leaves are then set into the block from their
//! parent's final position.

use kosmeo_core::geometry::Point;
use kosmeo_core::math;

/// How a block holds its leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stacking {
    /// Rows under the parent, each leaf where its edge passes clear of the leaves above: no nodes on edges.
    Fan,
    /// Rows of equal width, edges straight through the rows above (the reference).
    Grid,
}

/// Steps of the search for a free spot along a row, per spacing between two leaves.
const STEPS: f64 = 16.0;

/// A forest with its leaf blocks: real nodes first, then per block its node and the column under it.
#[derive(Debug, Clone)]
pub struct Stacked {
    /// Per node (real and block), its children.
    pub children: Vec<Vec<u32>>,
    /// Per node, its depth.
    pub depth: Vec<u32>,
    /// Per node, its half width.
    pub half: Vec<f64>,
    /// Per node, whether it sits over its first child (its block) rather than in the middle of its children.
    pub over_first: Vec<bool>,
    blocks: Vec<Block>,
}

#[derive(Debug, Clone)]
struct Block {
    parent: usize,
    /// The block's own node, in the child row.
    node: usize,
    leaves: Vec<u32>,
    /// Per layer the block reaches, from the child row down, the node that holds its room there.
    column: Vec<usize>,
    /// Leaves per row at the top of the block.
    across: usize,
    /// Per layer the block reaches, from the child row down, the half width it holds there.
    reach: Vec<f64>,
}

/// The spacing of a block: between leaves in a row (`apart`), between rows (`drop`), how close an edge may pass a
/// leaf's centre (`clear`), the row distance `length` and the widest leaf's half width.
#[derive(Debug, Clone, Copy)]
struct Spacing {
    apart: f64,
    drop: f64,
    clear: f64,
    length: f64,
    half: f64,
}

impl Spacing {
    fn new(half: f64, length: f64, gap: f64, row_gap: f64) -> Self {
        Self {
            apart: 2.0 * half + gap,
            drop: 2.0 * half + row_gap,
            clear: half + 1.0,
            length,
            half,
        }
    }
}

/// The forest with every node of more than `across` leaf children given a block (`across` leaves to a row at the
/// block's top), except the nodes `skip` marks; `children`, `depth` and `half` as the forest has them; `gap` between
/// leaves in a row, `row_gap` between rows of a block.
///
/// # Panics
///
/// If the nodes and blocks outgrow `u32`.
#[allow(
    clippy::too_many_arguments,
    reason = "the forest's three arrays and the spacing"
)]
pub fn plan(
    children: &[Vec<u32>],
    depth: &[u32],
    half: &[f64],
    length: f64,
    gap: f64,
    row_gap: f64,
    across: usize,
    style: Stacking,
    skip: &[bool],
) -> Stacked {
    let mut out = Stacked {
        children: children.to_vec(),
        depth: depth.to_vec(),
        half: half.to_vec(),
        over_first: vec![false; children.len()],
        blocks: Vec::new(),
    };
    for v in 0..children.len() {
        let (leaves, inner): (Vec<u32>, Vec<u32>) = children[v]
            .iter()
            .partition(|&&c| children[c as usize].is_empty());
        if leaves.len() <= across || skip[v] {
            continue;
        }
        let widest = leaves.iter().map(|&c| half[c as usize]).fold(0.0, f64::max);
        let spacing = Spacing::new(widest, length, gap, row_gap);
        // A block whose leaves don't fit its rows at this width gets wider, by half again, until they do; one as wide
        // as a row isn't stacked
        let mut across = across;
        let rows = match style {
            Stacking::Fan => {
                let mut widened = 0;
                let fitted = loop {
                    if across >= leaves.len() || widened > WIDEN {
                        break None;
                    }
                    widened += 1;
                    let tried = fit(leaves.len(), spacing, 0.0, &|y| {
                        let w = wedge(across, spacing, y);
                        (-w, w)
                    });
                    if tried.is_some() {
                        break tried;
                    }
                    across = (across * 3 / 2).max(across + 1);
                };
                let Some(rows) = fitted else {
                    continue;
                };
                rows
            }
            Stacking::Grid => grid(leaves.len(), across, spacing, 0.0),
        };
        let deepest = rows.iter().map(|q| q[1]).fold(length, f64::max);
        // Layers the block reaches below the child row, and the half width it needs down to the next layer
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a small count of layers"
        )]
        let below = ((deepest - length) / length).ceil().max(0.0) as usize;
        let reach: Vec<f64> = (0..=below)
            .map(|i| {
                #[allow(clippy::cast_precision_loss, reason = "a small count of layers")]
                let to = deepest.min(length * (i as f64 + 2.0));
                match style {
                    Stacking::Fan => wedge(across, spacing, to) + widest,
                    Stacking::Grid => grid_half(across, spacing) + widest,
                }
            })
            .collect();
        // The block first, the inner children to its right, the parent over the block (Steven, 2026-12-01): its edges
        // to the leaves then fan straight down inside the block's column
        let node = out.children.len();
        let mut column: Vec<usize> = Vec::with_capacity(reach.len());
        for (i, &r) in reach.iter().enumerate() {
            let at = out.children.len();
            out.children.push(Vec::new());
            out.depth
                .push(depth[v] + 1 + u32::try_from(i).expect("few layers"));
            out.half.push(r);
            if let Some(&above) = column.last() {
                out.children[above].push(u32::try_from(at).expect("nodes fit in u32"));
            }
            column.push(at);
        }
        let mut kids = inner;
        kids.insert(0, u32::try_from(node).expect("nodes fit in u32"));
        out.children[v] = kids;
        out.over_first[v] = true;
        out.blocks.push(Block {
            parent: v,
            node,
            leaves,
            column,
            across,
            reach,
        });
    }
    out
}

impl Stacked {
    /// The block node of `parent`'s leaves, if it has one.
    #[must_use]
    pub fn block_of(&self, parent: usize) -> Option<usize> {
        self.blocks
            .iter()
            .find(|b| b.parent == parent)
            .map(|b| b.node)
    }

    /// Moves each block to the middle of its parent's children, the parent no longer over its first child: for
    /// `radial`, where a parent sits in the middle of its wedge and so faces into a block in the middle of it. Roots'
    /// blocks are dropped (a root has no outward direction to fan along), their leaves back among the children.
    ///
    /// # Panics
    ///
    /// If the nodes and blocks outgrow `u32`.
    pub fn centre_blocks(&mut self, roots: &[usize]) {
        let mut dropped = Vec::new();
        for (b, block) in self.blocks.iter().enumerate() {
            let v = block.parent;
            let node = u32::try_from(block.node).expect("nodes fit in u32");
            self.children[v].retain(|&c| c != node);
            self.over_first[v] = false;
            if roots.contains(&v) {
                self.children[v].extend(&block.leaves);
                dropped.push(b);
            } else {
                let middle = self.children[v].len() / 2;
                self.children[v].insert(middle, node);
            }
        }
        for b in dropped.into_iter().rev() {
            self.blocks.remove(b);
        }
    }

    /// Sets each block's leaves for `radial` (`p` real and block nodes around the root at the origin, `wedge` each
    /// node's `[start, span]` of angle): in the parent's own frame, rows square to its direction from the root, the
    /// first at the block's ring, each row's room where it crosses the block's wedge. Returns the parents whose leaves
    /// don't fit their block that way (a block off to one side of its parent's direction), to lay out unstacked.
    pub fn place_radial(
        &self,
        p: &mut [Point],
        wedge: &[[f64; 2]],
        half: &[f64],
        gap: f64,
        row_gap: f64,
    ) -> Vec<usize> {
        let mut misfits = Vec::new();
        for block in &self.blocks {
            let widest = block
                .leaves
                .iter()
                .map(|&c| half[c as usize])
                .fold(0.0, f64::max);
            let apex = p[block.parent];
            let out = math::hypot(apex[0], apex[1]);
            let top = p[block.node];
            let ring = math::hypot(top[0], top[1]);
            if out <= 0.0 || ring <= out {
                misfits.push(block.parent);
                continue;
            }
            let facing = math::atan2(apex[1], apex[0]);
            let spacing = Spacing::new(widest, ring - out, gap, row_gap);
            let [from, span] = wedge[block.node];
            // The block's wedge against the parent's direction, wrapped to a half turn either side: rows square to
            // that direction meet only the part within a quarter turn of it, so a wedge reaching past that (a block
            // off to one side) is laid out unstacked
            let turn = std::f64::consts::TAU;
            let low =
                (from - facing + std::f64::consts::PI).rem_euclid(turn) - std::f64::consts::PI;
            let high = low + span;
            let quarter = std::f64::consts::FRAC_PI_2;
            if low <= -quarter || high >= quarter {
                misfits.push(block.parent);
                continue;
            }
            let band = |y: f64| {
                let at = out + y;
                let tan = |a: f64| math::sin(a) / math::cos(a);
                (at * tan(low) + widest, at * tan(high) - widest)
            };
            let Some(rows) = fit(block.leaves.len(), spacing, 0.0, &band) else {
                misfits.push(block.parent);
                continue;
            };
            let (cos, sin) = (math::cos(facing), math::sin(facing));
            for (&leaf, q) in block.leaves.iter().zip(&rows) {
                let (along, across) = (out + q[1], q[0]);
                p[leaf as usize] = [along * cos - across * sin, along * sin + across * cos];
            }
        }
        misfits
    }

    /// Sets each block's leaves into `p` (real nodes and blocks, y up, rows `length` apart) from the final positions
    /// of their parent and block, for the blocks whose parent is `mine`. Returns the parents whose leaves found no
    /// room in their block (some placed below it): a parent the layout left far off its block, whose edges couldn't
    /// reach the lower rows without crossing its neighbours' edges.
    #[allow(
        clippy::too_many_arguments,
        reason = "the positions, the spacing and the part"
    )]
    pub fn place(
        &self,
        p: &mut [Point],
        mine: &[bool],
        half: &[f64],
        length: f64,
        gap: f64,
        row_gap: f64,
        style: Stacking,
    ) -> Vec<usize> {
        let mut overflow = Vec::new();
        for block in self.blocks.iter().filter(|b| mine[b.parent]) {
            let widest = block
                .leaves
                .iter()
                .map(|&c| half[c as usize])
                .fold(0.0, f64::max);
            let spacing = Spacing::new(widest, length, gap, row_gap);
            let apex = p[block.parent];
            let centre = p[block.node][0];
            let offset = apex[0] - centre;
            let reach = &block.reach;
            // The room at a depth between two of the block's layers: inside both layers' nodes, so inside the
            // space between them wherever the layout put each (relative to the top node, less a leaf's half width)
            let room_of = |i: usize| {
                let x = p[block.column[i]][0] - centre;
                (x - reach[i], x + reach[i])
            };
            let band = |y: f64| {
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a layer index"
                )]
                let i = (((y - length) / length).floor().max(0.0) as usize).min(reach.len() - 1);
                let (mut lo, mut hi) = room_of(i);
                #[allow(clippy::cast_precision_loss, reason = "a layer index")]
                let at_layer = length * (i as f64 + 1.0);
                if i + 1 < reach.len() && y > at_layer + 1e-9 {
                    let (next_lo, next_hi) = room_of(i + 1);
                    lo = lo.max(next_lo);
                    hi = hi.min(next_hi);
                }
                (lo + widest, hi - widest)
            };
            let rows = match style {
                Stacking::Fan => fan(block.leaves.len(), spacing, offset, &band),
                Stacking::Grid => grid(block.leaves.len(), block.across, spacing, 0.0)
                    .into_iter()
                    .map(|q| {
                        let (lo, hi) = band(q[1]);
                        [q[0] + f64::midpoint(lo, hi), q[1]]
                    })
                    .collect(),
            };
            #[allow(clippy::cast_precision_loss, reason = "a small count of layers")]
            let room = length * reach.len() as f64;
            if rows.iter().any(|q| q[1] > room + 1e-9) {
                overflow.push(block.parent);
            }
            for (&leaf, q) in block.leaves.iter().zip(&rows) {
                p[leaf as usize] = [centre + q[0], apex[1] - q[1]];
            }
        }
        overflow
    }
}

/// The half width of a fan block's wedge `y` below its parent, `across` leaves to its top row.
fn wedge(across: usize, s: Spacing, y: f64) -> f64 {
    #[allow(clippy::cast_precision_loss, reason = "a leaf count")]
    let top = across as f64 * s.apart / 2.0;
    top * y / s.length
}

/// The half width of a grid block, `across` leaves to a row.
fn grid_half(across: usize, s: Spacing) -> f64 {
    #[allow(clippy::cast_precision_loss, reason = "a leaf count")]
    let half = (across as f64 - 1.0) * s.apart / 2.0;
    half
}

/// `count` leaves in rows of `across`, centred, rows `drop` apart from `length` below the parent: per leaf, its
/// offset across from the block's centre and its depth below the parent.
fn grid(count: usize, across: usize, s: Spacing, _offset: f64) -> Vec<Point> {
    (0..count)
        .map(|i| {
            let (row, at) = (i / across, i % across);
            let in_row = across.min(count - row * across);
            #[allow(clippy::cast_precision_loss, reason = "leaf counts")]
            let x = (at as f64 - (in_row as f64 - 1.0) / 2.0) * s.apart;
            #[allow(clippy::cast_precision_loss, reason = "a row count")]
            let y = s.length + row as f64 * s.drop;
            [x, y]
        })
        .collect()
}

/// Times a block is widened (by half again) to fit its leaves before it is left unstacked: with [`MOST_ROWS`] and
/// the row search's fills it bounds a placement's work per leaf.
const WIDEN: usize = 8;

/// Rows a fan block may take at most before the rest of its leaves go in a plain row (never reached on the measured
/// trees; it bounds the search).
const MOST_ROWS: usize = 64;

/// `count` leaves in fan rows, `drop` apart from `length` below the parent, each inside `band(y)` of the block's
/// centre, with the parent at `offset` across from the centre: as few rows as hold them all. The rows fill from the
/// deepest up: a deep leaf's shadow (the angle in which nothing may stand in front of it) is narrow, so the deepest
/// row is full and each row above takes the gaps between the edges to the rows below, every leaf at least `apart`
/// from the one before and `clear` from every edge it isn't an end of. Per leaf, in order around the parent, its
/// offset across from the block's centre and its depth below the parent.
fn fan(count: usize, s: Spacing, offset: f64, band: &dyn Fn(f64) -> (f64, f64)) -> Vec<Point> {
    fit(count, s, offset, band).unwrap_or_else(|| {
        // shortcut: past MOST_ROWS rows the rest go in a plain row under the block; `plan` widens a block until its
        // leaves fit, so only a final placement off its plan gets here
        let mut last = fill(count, MOST_ROWS, s, offset, band);
        #[allow(clippy::cast_precision_loss, reason = "a row count")]
        let y = s.length + MOST_ROWS as f64 * s.drop;
        let rest = count - last.len();
        last.extend(grid(rest, rest, s, 0.0).into_iter().map(|q| [q[0], y]));
        last
    })
}

/// [`fan`] when the leaves fit in [`MOST_ROWS`] rows: the fewest rows that hold them, found by doubling from one row
/// (the few-row fills are cheap) and then bisection (more rows hold more), in order around the parent.
fn fit(
    count: usize,
    s: Spacing,
    offset: f64,
    band: &dyn Fn(f64) -> (f64, f64),
) -> Option<Vec<Point>> {
    let mut high = 1;
    let mut found = loop {
        let tried = fill(count, high, s, offset, band);
        if tried.len() == count {
            break tried;
        }
        if high == MOST_ROWS {
            return None;
        }
        high = (high * 2).min(MOST_ROWS);
    };
    let mut low = high / 2 + 1;
    while low < high {
        let middle = usize::midpoint(low, high);
        let tried = fill(count, middle, s, offset, band);
        if tried.len() == count {
            high = middle;
            found = tried;
        } else {
            low = middle + 1;
        }
    }
    let slope: Vec<f64> = found.iter().map(|q| (q[0] - offset) / q[1]).collect();
    let mut order: Vec<usize> = (0..count).collect();
    kosmeo_core::sort::nodes(&mut order, &mut |a, b| slope[a].total_cmp(&slope[b]));
    Some(order.into_iter().map(|i| found[i]).collect())
}

/// Up to `count` leaves in `rows` fan rows, filled from the deepest up (see [`fan`]).
fn fill(
    count: usize,
    rows: usize,
    s: Spacing,
    offset: f64,
    band: &dyn Fn(f64) -> (f64, f64),
) -> Vec<Point> {
    #[allow(clippy::cast_precision_loss, reason = "a row count")]
    let depth = |j: usize| s.length + j as f64 * s.drop;
    let step = s.apart / STEPS;
    // Per row placed (deepest first): its depth and, per leaf, where the edge to it crosses a depth `y` and how
    // much a horizontal gap there counts as distance (the cosine of the edge's slant)
    let mut placed: Vec<(f64, Vec<f64>)> = Vec::new();
    let mut out = Vec::with_capacity(count);
    for j in (0..rows).rev() {
        if out.len() == count {
            break;
        }
        let y = depth(j);
        let (lo, hi) = band(y);
        let mut mine: Vec<f64> = Vec::new();
        let entry = s.length - s.half - s.clear;
        let within =
            |at: f64, (lo, hi): (f64, f64), slack: f64| at >= lo - slack && at <= hi + slack;
        // (`to`, y) is clear of the edge to (`from`, y) unless it lies between the parent and `from`, too close
        let level = |from: f64, to: f64| {
            let between = (to - offset) * (from - offset) > 0.0
                && (to - offset).abs() < (from - offset).abs();
            !between || (from - to).abs() * y / math::hypot(from - offset, y) >= s.clear
        };
        // Left to right, jumping: past the last leaf by a spacing, past a deeper leaf's edge to where it is clear
        let mut x = lo;
        while x <= hi + 1e-9 && out.len() + mine.len() < count {
            if let Some(&last) = mine.last()
                && x < last + s.apart - 1e-9
            {
                x = last + s.apart;
                continue;
            }
            // The edge to (x, y) enters the block's column above its top row (clear of the parent's other children
            // in that row) and stays inside it at every row above its own
            let inside = within(offset + (x - offset) * entry / y, band(s.length), 0.0)
                && (0..j).all(|k| {
                    let above = depth(k);
                    within(offset + (x - offset) * above / y, band(above), s.half)
                });
            // A flat edge passes close over the leaves of its own row between it and the parent; the nearest leaf
            // placed is the one that binds
            let flat = mine.last().is_none_or(|&l| level(x, l) && level(l, x));
            if !(inside && flat) {
                x += step;
                continue;
            }
            // Clear of the edges to every deeper leaf, which cross this row: the first spot past any too close
            let mut next = x;
            for (deep, leaves) in &placed {
                let cross = |b: f64| offset + (b - offset) * y / deep;
                let i = leaves.partition_point(|&b| cross(b) < x);
                for b in [i.checked_sub(1), Some(i), Some(i + 1)]
                    .into_iter()
                    .flatten()
                    .filter_map(|k| leaves.get(k))
                {
                    let need = s.clear * math::hypot(b - offset, *deep) / deep;
                    let at = cross(*b);
                    if (x - at).abs() < need {
                        next = next.max(at + need);
                    }
                }
            }
            if next > x {
                x = next + 1e-9;
            } else {
                mine.push(x);
            }
        }
        out.extend(mine.iter().map(|&x| [x, y]));
        placed.push((y, mine));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Distance from `q` to the segment `a`-`b`.
    fn to_segment(q: Point, a: Point, b: Point) -> f64 {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let t = (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        math::hypot(q[0] - a[0] - t * dx, q[1] - a[1] - t * dy)
    }

    #[test]
    fn fan_rows_keep_every_edge_clear_of_the_other_leaves_and_the_leaves_apart() {
        let s = Spacing::new(7.0, 55.0, 27.5, 13.75);
        for (count, across, offset) in [(40, 6, 0.0), (200, 10, 0.0), (60, 5, 30.0), (12, 3, -20.0)]
        {
            let leaves = fan(count, s, offset, &|y| {
                let w = wedge(across, s, y);
                (-w, w)
            });
            assert_eq!(leaves.len(), count);
            let parent = [offset, 0.0];
            for (i, &q) in leaves.iter().enumerate() {
                for (j, &other) in leaves.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    assert!(
                        math::hypot(q[0] - other[0], q[1] - other[1]) >= 14.0,
                        "{count}: {q:?} {other:?}"
                    );
                    assert!(
                        to_segment(other, parent, q) >= 7.0,
                        "{count}: the edge to {q:?} passes {other:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_wide_fan_of_leaves_is_far_narrower_than_one_row() {
        let s = Spacing::new(7.0, 55.0, 27.5, 13.75);
        let leaves = fan(200, s, 0.0, &|y| {
            let w = wedge(2, s, y);
            (-w, w)
        });
        let width = leaves.iter().map(|q| q[0].abs()).fold(0.0, f64::max) * 2.0;
        // One row of 200 is 200 x 41.5 = 8,300 wide
        assert!(width < 8_300.0 / 3.0, "{width}");
    }
}
