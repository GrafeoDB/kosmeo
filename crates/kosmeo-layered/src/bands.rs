//! Subtree rows for `tree`: a root's child subtrees wrapped into bands under it, so a root of many wide subtrees (the
//! crates of a repository) doesn't stretch the drawing into a strip. Each subtree keeps the shape the tree layout gave
//! it; the bands are filled from the deepest up, as fan rows are: the deepest band is packed side by side under the
//! root, and each band above takes the room between the straight edges from the root to the bands below it, every
//! subtree pushed right until those edges pass clear of its nodes and edges.

use kosmeo_core::geometry::Point;
use kosmeo_core::math;

/// A child subtree as the tree layout placed it: its nodes (node, x from the subtree's root, layer below it) and per
/// layer the extent of its nodes' boxes.
struct Shape {
    nodes: Vec<(usize, f64, usize)>,
    rows: Vec<[f64; 2]>,
}

impl Shape {
    fn new(children: &[Vec<u32>], wide: &[f64], top: usize, x: &[f64]) -> Self {
        let mut shape = Self {
            nodes: Vec::new(),
            rows: Vec::new(),
        };
        let mut stack = vec![(top, 0_usize)];
        while let Some((v, layer)) = stack.pop() {
            let dx = x[v] - x[top];
            shape.nodes.push((v, dx, layer));
            if shape.rows.len() <= layer {
                shape
                    .rows
                    .resize(layer + 1, [f64::INFINITY, f64::NEG_INFINITY]);
            }
            let row = &mut shape.rows[layer];
            row[0] = row[0].min(dx - wide[v]);
            row[1] = row[1].max(dx + wide[v]);
            stack.extend(children[v].iter().map(|&c| (c as usize, layer + 1)));
        }
        shape
    }

    /// The subtree under `top` from placed positions `p` (y up, layers `length` apart).
    fn placed(children: &[Vec<u32>], wide: &[f64], top: usize, p: &[Point], length: f64) -> Self {
        let mut shape = Self {
            nodes: Vec::new(),
            rows: Vec::new(),
        };
        let mut stack = vec![top];
        while let Some(v) = stack.pop() {
            let dx = p[v][0] - p[top][0];
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a layer index"
            )]
            let layer = ((p[top][1] - p[v][1]) / length + 0.5).floor().max(0.0) as usize;
            shape.nodes.push((v, dx, layer));
            if shape.rows.len() <= layer {
                shape
                    .rows
                    .resize(layer + 1, [f64::INFINITY, f64::NEG_INFINITY]);
            }
            let row = &mut shape.rows[layer];
            row[0] = row[0].min(dx - wide[v]);
            row[1] = row[1].max(dx + wide[v]);
            stack.extend(children[v].iter().map(|&c| c as usize));
        }
        // A banded node's edges to its lower bands pass the layers between: they hold room there too
        for &(v, dx, layer) in &shape.nodes.clone() {
            for &c in &children[v] {
                let c = c as usize;
                let to = [p[c][0] - p[top][0], p[top][1] - p[c][1]];
                #[allow(clippy::cast_precision_loss, reason = "a layer index")]
                let from = [dx, layer as f64 * length];
                let mut i = layer + 1;
                #[allow(clippy::cast_precision_loss, reason = "a layer index")]
                while (i as f64) * length < to[1] - length / 2.0 {
                    #[allow(clippy::cast_precision_loss, reason = "a layer index")]
                    let at = from[0]
                        + (to[0] - from[0]) * (i as f64 * length - from[1]) / (to[1] - from[1]);
                    let row = &mut shape.rows[i];
                    row[0] = row[0].min(at - 1.0);
                    row[1] = row[1].max(at + 1.0);
                    i += 1;
                }
            }
        }
        shape
    }

    fn width(&self) -> f64 {
        let low = self.rows.iter().map(|r| r[0]).fold(f64::INFINITY, f64::min);
        let high = self
            .rows
            .iter()
            .map(|r| r[1])
            .fold(f64::NEG_INFINITY, f64::max);
        high - low
    }

    /// Per layer, the depths (from the subtree's root) half a layer either side of it and the extent of the layers
    /// next to it: an edge between two layers lies inside both layers' extents, so a line clear of these boxes is
    /// clear of the subtree's nodes and edges.
    fn slabs(&self, length: f64) -> Vec<[f64; 4]> {
        (0..self.rows.len())
            .map(|i| {
                let near = &self.rows[i.saturating_sub(1)..(i + 2).min(self.rows.len())];
                let low = near.iter().map(|r| r[0]).fold(f64::INFINITY, f64::min);
                let high = near.iter().map(|r| r[1]).fold(f64::NEG_INFINITY, f64::max);
                #[allow(clippy::cast_precision_loss, reason = "a layer index")]
                let at = i as f64 * length;
                [at - length / 2.0, at + length / 2.0, low, high]
            })
            .collect()
    }
}

/// A tree to band: its spacing, the band width, and how its subtrees are placed.
pub struct Banding<'a> {
    pub children: &'a [Vec<u32>],
    /// Each node's half width.
    pub wide: &'a [f64],
    /// Each subtree's width ([`widths`]) in the tidy walk of the whole tree: a subtree wider than the band there is
    /// banded without a walk of its own, which can cost a whole solve at every level.
    pub width: &'a [f64],
    /// Reads x per node for the subtree under a node. Only the subtree's own nodes are read, relative to its root, so
    /// one walk of the whole tree can serve.
    pub walk: &'a dyn Fn(usize, &mut dyn FnMut(&[f64])),
    /// A node with a leaf block isn't banded.
    pub block_of: &'a dyn Fn(usize) -> Option<usize>,
    /// How far apart the layers are.
    pub length: f64,
    pub gap: f64,
    /// How wide a band may be, where the subtrees allow.
    pub band: f64,
}

/// The width of each subtree under `root` at the positions `x`, its nodes' boxes included.
pub fn widths(children: &[Vec<u32>], wide: &[f64], root: usize, x: &[f64]) -> Vec<f64> {
    let mut order = vec![root];
    let mut next = 0;
    while let Some(&v) = order.get(next) {
        order.extend(children[v].iter().map(|&c| c as usize));
        next += 1;
    }
    let mut low: Vec<f64> = x.iter().zip(wide).map(|(x, w)| x - w).collect();
    let mut high: Vec<f64> = x.iter().zip(wide).map(|(x, w)| x + w).collect();
    for &v in order.iter().rev() {
        for &c in &children[v] {
            low[v] = low[v].min(low[c as usize]);
            high[v] = high[v].max(high[c as usize]);
        }
    }
    high.iter()
        .zip(&low)
        .map(|(high, low)| high - low)
        .collect()
}

impl Banding<'_> {
    /// The subtree under `top`: as its walk places it, or banded when that is wider than the band.
    fn shape(&self, top: usize, p: &mut [Point]) -> Shape {
        let too_wide = self.width[top] > self.band;
        if too_wide && self.place(top, p) {
            return Shape::placed(self.children, self.wide, top, p, self.length);
        }
        let mut walked = None;
        (self.walk)(top, &mut |x| {
            walked = Some(Shape::new(self.children, self.wide, top, x));
        });
        let shape = walked.expect("a walk is always read");
        if !too_wide && shape.width() > self.band && self.place(top, p) {
            return Shape::placed(self.children, self.wide, top, p, self.length);
        }
        shape
    }

    /// Places the tree under `root` with its children's subtrees in bands under it, the children in order: writes the
    /// positions of its nodes to `p` (the root at the origin, y up), or returns false when one band holds every child.
    /// Subtrees are placed in `p` too on the way, each in its own nodes' places.
    pub fn place(&self, root: usize, p: &mut [Point]) -> bool {
        let &Self {
            children,
            length,
            gap,
            band,
            ..
        } = self;
        let kids = &children[root];
        // A node with a leaf block keeps its row: its leaves fan from it, so the block must stay under it
        if kids.len() < 2 || (self.block_of)(root).is_some() {
            return false;
        }
        let shapes: Vec<Shape> = kids.iter().map(|&c| self.shape(c as usize, p)).collect();
        // In order, a new band when the next subtree would make this one wider than `band`
        let mut bands: Vec<Vec<usize>> = vec![Vec::new()];
        let mut across = 0.0;
        for (i, shape) in shapes.iter().enumerate() {
            let w = shape.width();
            let last = bands.last_mut().expect("a band");
            if !last.is_empty() && across + gap + w > band {
                bands.push(vec![i]);
                across = w;
            } else {
                across += if last.is_empty() { w } else { gap + w };
                last.push(i);
            }
        }
        if bands.len() < 2 {
            return false;
        }
        // Each band's top, a layer below the deepest layer of the band above
        let mut tops = Vec::with_capacity(bands.len());
        let mut top = length;
        for members in &bands {
            tops.push(top);
            let layers = members
                .iter()
                .map(|&i| shapes[i].rows.len())
                .max()
                .unwrap_or(1);
            #[allow(clippy::cast_precision_loss, reason = "a layer count")]
            let down = layers as f64 * length;
            top += down;
        }
        let clear = gap / 2.0;
        let slabs: Vec<Vec<[f64; 4]>> = shapes.iter().map(|s| s.slabs(length)).collect();
        let mut offset = vec![0.0; shapes.len()];
        // The edges from the root (at the origin, depth down) to the roots of the bands placed so far
        // and how far to stay from each
        let mut rays: Vec<[f64; 3]> = Vec::new();
        for (k, members) in bands.iter().enumerate().rev() {
            let top = tops[k];
            let place = |start: f64| -> (Vec<f64>, f64, f64) {
                let mut right: Vec<f64> = Vec::new();
                let mut offsets = Vec::with_capacity(members.len());
                let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
                for (j, &i) in members.iter().enumerate() {
                    let rows = &shapes[i].rows;
                    let packed = if j == 0 {
                        f64::NEG_INFINITY
                    } else {
                        rows.iter()
                            .zip(&right)
                            .map(|(r, &edge)| edge + gap - r[0])
                            .fold(f64::NEG_INFINITY, f64::max)
                    };
                    let wanted = if j == 0 { start } else { packed };
                    // Past every edge to a deeper band that would pass too close, to the right or (when its neighbour
                    // leaves room) to the left, whichever is nearer: a scan's position only moves one way, so a gap once
                    // passed stays passed
                    let scan = |mut at: f64, rightwards: bool| -> f64 {
                        loop {
                            let mut moved = false;
                            for &[from, to, lo, hi] in &slabs[i] {
                                let (a, b) = (top + from, top + to);
                                for &[rx, ry, need] in &rays {
                                    let (x1, x2) = (rx * a / ry, rx * b / ry);
                                    let (enter, leave) =
                                        (x1.min(x2) - need - hi, x1.max(x2) + need - lo);
                                    if at > enter && at < leave {
                                        at = if rightwards { leave } else { enter };
                                        moved = true;
                                    }
                                }
                            }
                            if !moved {
                                return at;
                            }
                        }
                    };
                    let (right_at, left_at) = (scan(wanted, true), scan(wanted, false));
                    let at = if left_at >= packed && wanted - left_at < right_at - wanted {
                        left_at
                    } else {
                        right_at
                    };
                    if right.len() < rows.len() {
                        right.resize(rows.len(), f64::NEG_INFINITY);
                    }
                    for (edge, r) in right.iter_mut().zip(rows) {
                        *edge = edge.max(at + r[1]);
                        low = low.min(at + r[0]);
                        high = high.max(at + r[1]);
                    }
                    offsets.push(at);
                }
                (offsets, low, high)
            };
            // Placed once, then again shifted to centre the band under the root
            let (_, low, high) = place(0.0);
            let (offsets, _, _) = place(-f64::midpoint(low, high));
            for (&i, &at) in members.iter().zip(&offsets) {
                offset[i] = at;
            }
            rays.extend(
                members
                    .iter()
                    .map(|&i| [offset[i], top, clear * math::hypot(offset[i], top) / top]),
            );
        }
        p[root] = [0.0, 0.0];
        for (k, members) in bands.iter().enumerate() {
            for &i in members {
                for &(v, dx, layer) in &shapes[i].nodes {
                    #[allow(clippy::cast_precision_loss, reason = "a layer index")]
                    let down = tops[k] + layer as f64 * length;
                    p[v] = [offset[i] + dx, -down];
                }
            }
        }
        true
    }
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

    /// The tree under node 0 in bands of `band`, its walks read through `walk`.
    fn banded(
        children: &[Vec<u32>],
        tidy: &[f64],
        walk: &dyn Fn(usize, &mut dyn FnMut(&[f64])),
        gap: f64,
        band: f64,
    ) -> Vec<Point> {
        let wide = vec![7.0; children.len()];
        let mut p = vec![[0.0; 2]; children.len()];
        let banding = Banding {
            children,
            wide: &wide,
            width: &widths(children, &wide, 0, tidy),
            walk,
            block_of: &|_| None,
            length: 55.0,
            gap,
            band,
        };
        assert!(banding.place(0, &mut p), "bands");
        p
    }

    #[test]
    fn a_subtree_surely_wider_than_the_band_gets_no_walk() {
        // A root over one wide node (12 leaves) and one narrow one (2 leaves)
        let mut children: Vec<Vec<u32>> = vec![vec![1, 2], (3..15).collect(), vec![15, 16]];
        children.resize(17, Vec::new());
        let wide = vec![7.0; children.len()];
        let (gap, band) = (27.5, 200.0);
        let tidy = crate::trees::tidy::place(&children, 0, &wide, gap);
        let asked = std::cell::RefCell::new(Vec::new());
        let walk = |top: usize, read: &mut dyn FnMut(&[f64])| {
            asked.borrow_mut().push(top);
            read(&tidy);
        };
        banded(&children, &tidy, &walk, gap, band);
        let asked = asked.into_inner();
        assert!(asked.contains(&2) && !asked.contains(&1), "{asked:?}");
    }

    #[test]
    fn a_tree_that_steps_aside_at_every_level_is_walked_once() {
        // Twelve nodes in a chain, each with three leaves left of the next: no row wider than four nodes, the whole
        // tree far wider than the band
        let mut children: Vec<Vec<u32>> = Vec::new();
        for v in 0..12 {
            children.push(vec![12 + 3 * v, 13 + 3 * v, 14 + 3 * v]);
            if v < 11 {
                children[v as usize].push(v + 1);
            }
        }
        children.resize(48, Vec::new());
        let wide = vec![7.0; children.len()];
        let (gap, band) = (27.5, 200.0);
        let tidy = crate::trees::tidy::place(&children, 0, &wide, gap);
        let walked = std::cell::Cell::new(0);
        let walk = |top: usize, read: &mut dyn FnMut(&[f64])| {
            walked.set(walked.get() + Shape::new(&children, &wide, top, &tidy).nodes.len());
            read(&tidy);
        };
        banded(&children, &tidy, &walk, gap, band);
        assert!(walked.get() <= 48, "{} nodes walked", walked.get());
    }

    #[test]
    fn bands_keep_the_roots_edges_clear_and_make_a_wide_root_narrower() {
        // A root with 12 children, each with 6 leaves in a row under it
        let mut children: Vec<Vec<u32>> = vec![(1..=12).collect()];
        children.extend((1..=12).map(|c| (0..6).map(|j| 13 + (c - 1) * 6 + j).collect()));
        children.resize(13 + 72, Vec::new());
        let wide = vec![7.0; children.len()];
        let gap = 27.5;
        let tidy = crate::trees::tidy::place(&children, 0, &wide, gap);
        let p = banded(&children, &tidy, &|_, read| read(&tidy), gap, 1_200.0);
        let span = |p: &[Point]| {
            let xs = p.iter().map(|q| q[0]);
            xs.clone().fold(f64::NEG_INFINITY, f64::max) - xs.fold(f64::INFINITY, f64::min)
        };
        let flat: Vec<Point> = tidy.iter().map(|&x| [x, 0.0]).collect();
        // The edges from the root fan out, so each band above must clear the edges to the bands below and
        // comes out wider than its packed width: the top band, not the packing, sets the span. At band 1,200
        // the span lands at about 0.81 of flat (2,373 against 2,946.5), so the bound is 0.85, not a half
        assert!(
            span(&p) < span(&flat) * 0.85,
            "{} against {}",
            span(&p),
            span(&flat)
        );
        // No node closer to an edge from the root than its radius, other than the edge's own end
        for &c in &children[0] {
            let end = p[c as usize];
            for (v, &q) in p.iter().enumerate() {
                if v == 0 || v == c as usize {
                    continue;
                }
                assert!(to_segment(q, p[0], end) >= 7.0, "{v} on the edge to {c}");
            }
        }
    }
}
