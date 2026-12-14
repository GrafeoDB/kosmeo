//! The uniform spatial grid for the local terms, the projection and the counts (design section 6.2).
//!
//! Items are rectangles (node boxes, edges' bounding boxes), each listed in every cell it covers. A query visits each
//! item whose rectangle meets the query's exactly once: a pair is handled only in the cell that holds the corner of
//! their overlap, so no item is seen twice and nothing needs a seen-set. Every term the grid serves is zero beyond
//! its clearance, so a query grown by that clearance finds every pair that counts: the grid is exact.

/// `[left, right, top, bottom]`, as [`crate::boxes::Boxes::extent`].
pub type Rect = [f64; 4];

/// `rect` grown by `by` on every side.
pub fn grow(rect: Rect, by: f64) -> Rect {
    [rect[0] - by, rect[1] + by, rect[2] - by, rect[3] + by]
}

/// The bounding box of the segment `a`-`b`.
pub fn segment_rect(a: [f64; 2], b: [f64; 2]) -> Rect {
    [
        a[0].min(b[0]),
        a[0].max(b[0]),
        a[1].min(b[1]),
        a[1].max(b[1]),
    ]
}

fn meets(a: &Rect, b: &Rect) -> bool {
    a[0] <= b[1] && b[0] <= a[1] && a[2] <= b[3] && b[2] <= a[3]
}

/// Items in cells; positions outside the grid's span fall into its border cells, which keeps every query exact.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    origin: [f64; 2],
    cell: f64,
    columns: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
}

impl Grid {
    /// A grid over `rects` (item `i` is `rects[i]`) with cells about `cell` wide, grown when the span would need more
    /// than four cells per item.
    pub fn new(rects: &[Rect], cell: f64) -> Self {
        let mut grid = Self::sized(rects, cell);
        for (id, r) in (0_u32..).zip(rects) {
            grid.insert(id, r);
        }
        grid
    }

    /// An empty grid spanning `rects`, sized as [`Grid::new`] sizes it.
    fn sized(rects: &[Rect], cell: f64) -> Self {
        let mut grid = Self::frame(rects, cell);
        grid.cells = vec![Vec::new(); grid.columns * grid.rows];
        grid
    }

    /// The span and the cell counts of [`Grid::sized`], without its cells.
    fn frame(rects: &[Rect], cell: f64) -> Self {
        let mut span = [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        for r in rects {
            span = [
                span[0].min(r[0]),
                span[1].max(r[1]),
                span[2].min(r[2]),
                span[3].max(r[3]),
            ];
        }
        if rects.is_empty() {
            span = [0.0; 4];
        }
        let (width, height) = ((span[1] - span[0]).max(0.0), (span[3] - span[2]).max(0.0));
        let limit = (4 * rects.len()).max(16) as f64;
        let mut cell = cell.max(f64::MIN_POSITIVE);
        let need = (width / cell + 1.0) * (height / cell + 1.0);
        if need > limit {
            cell *= (need / limit).sqrt();
        }
        let count = |extent: f64| {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a small positive cell count, bounded by the limit above"
            )]
            let cells = (extent / cell).floor() as usize + 1;
            cells
        };
        let (columns, rows) = (count(width), count(height));
        Self {
            origin: [span[0], span[2]],
            cell,
            columns,
            rows,
            cells: Vec::new(),
        }
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to the grid first, so the cast rounds down; NaN maps to 0"
    )]
    fn index(&self, at: f64, origin: f64, last: usize) -> usize {
        ((at - origin) / self.cell).clamp(0.0, last as f64) as usize
    }

    /// The cells `rect` covers: columns and rows, inclusive.
    fn cover(&self, rect: &Rect) -> [usize; 4] {
        [
            self.index(rect[0], self.origin[0], self.columns - 1),
            self.index(rect[1], self.origin[0], self.columns - 1),
            self.index(rect[2], self.origin[1], self.rows - 1),
            self.index(rect[3], self.origin[1], self.rows - 1),
        ]
    }

    /// Lists item `id` in every cell `rect` covers.
    pub fn insert(&mut self, id: u32, rect: &Rect) {
        let [x0, x1, y0, y1] = self.cover(rect);
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.cells[y * self.columns + x].push(id);
            }
        }
    }

    /// Takes item `id` out of the cells `rect` covers; `rect` is the one it was inserted with.
    pub fn remove(&mut self, id: u32, rect: &Rect) {
        let [x0, x1, y0, y1] = self.cover(rect);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let cell = &mut self.cells[y * self.columns + x];
                if let Some(at) = cell.iter().position(|&i| i == id) {
                    cell.swap_remove(at);
                }
            }
        }
    }

    /// Calls `found` once for every item whose rectangle, `rect_of(id)`, meets `query`. An item whose rectangle
    /// changed since it was inserted may be missed or repeated; callers skip those items (the node being moved).
    /// Returns how many listings it looked at, the work of the query.
    pub fn visit(
        &self,
        query: &Rect,
        rect_of: impl Fn(u32) -> Rect,
        mut found: impl FnMut(u32),
    ) -> u64 {
        let [x0, x1, y0, y1] = self.cover(query);
        let mut looked = 0;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let cell = &self.cells[y * self.columns + x];
                looked += cell.len() as u64;
                for &id in cell {
                    let item = rect_of(id);
                    if !meets(query, &item) {
                        continue;
                    }
                    // The pair belongs to the cell holding the corner of their overlap
                    let corner = [query[0].max(item[0]), query[2].max(item[2])];
                    if self.index(corner[0], self.origin[0], self.columns - 1) == x
                        && self.index(corner[1], self.origin[1], self.rows - 1) == y
                    {
                        found(id);
                    }
                }
            }
        }
        looked
    }
}

/// An item of a [`Still`] grid in one of its cells.
#[derive(Debug, Clone, Copy)]
struct Listed {
    rect: Rect,
    /// The first column and row the item covers.
    first: [u32; 2],
    id: u32,
}

/// A [`Grid`] over items that stay where they are, for passes over all of them: the cells lie end to end, each item
/// in them with its rectangle.
#[derive(Debug, Clone)]
pub(crate) struct Still {
    /// The span and the cells' size; its own cells stay empty.
    frame: Grid,
    /// Per cell, where its items start in `items`, and the end.
    starts: Vec<usize>,
    items: Vec<Listed>,
}

impl Still {
    /// A grid over `rects`, in the cells [`Grid::new`] would file them in.
    pub fn new(rects: &[Rect], cell: f64) -> Self {
        let frame = Grid::frame(rects, cell);
        let covers: Vec<[usize; 4]> = rects.iter().map(|rect| frame.cover(rect)).collect();
        // Counted one place up, so the running sum leaves each cell's start in its own place
        let mut starts = vec![0; frame.columns * frame.rows + 1];
        for &[x0, x1, y0, y1] in &covers {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    starts[y * frame.columns + x + 1] += 1;
                }
            }
        }
        for at in 1..starts.len() {
            starts[at] += starts[at - 1];
        }
        let none = Listed {
            rect: [0.0; 4],
            first: [0; 2],
            id: 0,
        };
        let mut items = vec![none; starts[starts.len() - 1]];
        let mut next = starts.clone();
        for ((id, &rect), &[x0, x1, y0, y1]) in (0..).zip(rects).zip(&covers) {
            let first =
                [x0, y0].map(|at| u32::try_from(at).expect("a cell count that fits in memory"));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let to = &mut next[y * frame.columns + x];
                    items[*to] = Listed { rect, first, id };
                    *to += 1;
                }
            }
        }
        Self {
            frame,
            starts,
            items,
        }
    }

    /// Calls `each` for every item listed in a cell `query` covers, with whether its rectangle meets `query` and this
    /// is the cell that counts it: the one holding the corner of their overlap, the later of the two first cells along
    /// each axis.
    fn listed(&self, query: &Rect, mut each: impl FnMut(u32, bool)) {
        let [x0, x1, y0, y1] = self.frame.cover(query);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let at = y * self.frame.columns + x;
                for item in &self.items[self.starts[at]..self.starts[at + 1]] {
                    let [column, row] = item.first.map(|first| first as usize);
                    let [left, right, top, bottom] = item.rect;
                    // All tests, always: which of them fails is a coin toss, and a wrong guess costs more than the test
                    let tests = [
                        column.max(x0) == x,
                        row.max(y0) == y,
                        query[0] <= right,
                        left <= query[1],
                        query[2] <= bottom,
                        top <= query[3],
                    ];
                    let counted = tests.map(u8::from).iter().sum::<u8>() == 6;
                    each(item.id, counted);
                }
            }
        }
    }

    /// Calls `found` once for every item whose rectangle meets `query`, in the order of [`Grid::visit`].
    pub fn visit(&self, query: &Rect, mut found: impl FnMut(u32)) {
        self.listed(query, |id, counted| {
            if counted {
                found(id);
            }
        });
    }

    /// Puts the items after `after` whose rectangles meet `query` into `out`, in the order of [`Still::visit`], and
    /// returns how many meet it in all.
    pub fn later(&self, query: &Rect, after: u32, out: &mut Vec<u32>) -> u64 {
        out.clear();
        let mut all = 0;
        let mut len = 0;
        self.listed(query, |id, counted| {
            all += u64::from(counted);
            // Written always and kept by the count, for the same reason
            if len == out.len() {
                out.resize(2 * len + 64, 0);
            }
            out[len] = id;
            len += usize::from(counted) * usize::from(id > after);
        });
        out.truncate(len);
        all
    }
}

/// How far past its own path a segment is listed, in cells, so rounding in the walk can't drop a cell it touches.
const SLACK: f64 = 1e-9;

/// Segments (edges) in cells: each listed in every cell its path comes through, not every cell its bounding box
/// covers, so a long diagonal edge fills a strip instead of a square. A query hands over every segment that may come
/// within reach of it, each once and in id order; a caller that sums over them sums in id order, which no cell layout
/// changes. Positions outside the span fall into the border cells, which stay open to the outside.
#[derive(Debug, Clone, PartialEq)]
pub struct Segments {
    grid: Grid,
}

impl Segments {
    /// Segments `ends` (item `i` runs from `ends[i][0]` to `ends[i][1]`) in cells sized as [`Grid::new`] sizes them.
    pub fn new(ends: &[[[f64; 2]; 2]], cell: f64) -> Self {
        let rects: Vec<Rect> = ends.iter().map(|&[a, b]| segment_rect(a, b)).collect();
        let mut segments = Self {
            grid: Grid::sized(&rects, cell),
        };
        for (id, &[a, b]) in (0_u32..).zip(ends) {
            segments.insert(id, a, b);
        }
        segments
    }

    /// Calls `cell` once for every cell within `reach` of the segment `a`-`b`, column by column: in each column, the
    /// rows the segment spans across the column grown by `reach`, grown by `reach` again.
    fn strip(&self, a: [f64; 2], b: [f64; 2], reach: f64, mut cell: impl FnMut(usize)) {
        let g = &self.grid;
        let reach = reach + SLACK * g.cell;
        let (lo, hi) = if a[0] <= b[0] { (a, b) } else { (b, a) };
        let y_at = |x: f64| {
            if hi[0] > lo[0] {
                lo[1] + (hi[1] - lo[1]) * ((x - lo[0]) / (hi[0] - lo[0]))
            } else if x <= lo[0] {
                lo[1]
            } else {
                hi[1]
            }
        };
        let last = g.columns - 1;
        for x in
            g.index(lo[0] - reach, g.origin[0], last)..=g.index(hi[0] + reach, g.origin[0], last)
        {
            #[allow(clippy::cast_precision_loss, reason = "a cell count, far below 2^52")]
            let (left, right) = (
                if x == 0 {
                    f64::NEG_INFINITY
                } else {
                    g.origin[0] + x as f64 * g.cell
                },
                if x == last {
                    f64::INFINITY
                } else {
                    g.origin[0] + (x + 1) as f64 * g.cell
                },
            );
            let from = (left - reach).clamp(lo[0], hi[0]);
            let to = (right + reach).clamp(lo[0], hi[0]);
            // A vertical segment spans its whole height in its one column
            let (y0, y1) = if hi[0] > lo[0] {
                (y_at(from), y_at(to))
            } else {
                (lo[1], hi[1])
            };
            let rows = [
                g.index(y0.min(y1) - reach, g.origin[1], g.rows - 1),
                g.index(y0.max(y1) + reach, g.origin[1], g.rows - 1),
            ];
            for y in rows[0]..=rows[1] {
                cell(y * g.columns + x);
            }
        }
    }

    /// Lists segment `id`, from `a` to `b`, in every cell its path comes through.
    pub fn insert(&mut self, id: u32, a: [f64; 2], b: [f64; 2]) {
        let mut cells = Vec::new();
        self.strip(a, b, 0.0, |c| cells.push(c));
        for c in cells {
            self.grid.cells[c].push(id);
        }
    }

    /// Takes segment `id` out; `a` and `b` are the ends it was inserted with.
    pub fn remove(&mut self, id: u32, a: [f64; 2], b: [f64; 2]) {
        let mut cells = Vec::new();
        self.strip(a, b, 0.0, |c| cells.push(c));
        for c in cells {
            let cell = &mut self.grid.cells[c];
            if let Some(at) = cell.iter().position(|&i| i == id) {
                cell.swap_remove(at);
            }
        }
    }

    /// Calls `found`, in id order and once each, for every segment that may come within `reach` of the segment
    /// `a`-`b`: every one that does, and others whose bounding box, `rect_of(id)`, meets the query's grown by `reach`.
    /// Returns the listings it looked at, as [`Grid::visit`].
    pub fn near_segment(
        &self,
        a: [f64; 2],
        b: [f64; 2],
        reach: f64,
        rect_of: impl Fn(u32) -> Rect,
        found: impl FnMut(u32),
    ) -> u64 {
        let mut ids = Vec::new();
        self.strip(a, b, reach, |c| ids.extend_from_slice(&self.grid.cells[c]));
        Self::hand_over(ids, &grow(segment_rect(a, b), reach), rect_of, found)
    }

    /// Calls `found`, in id order and once each, for every segment whose path meets `query`, and others whose
    /// bounding box, `rect_of(id)`, meets it.
    /// Returns the listings it looked at, as [`Grid::visit`].
    pub fn near_rect(
        &self,
        query: &Rect,
        rect_of: impl Fn(u32) -> Rect,
        found: impl FnMut(u32),
    ) -> u64 {
        let [x0, x1, y0, y1] = self.grid.cover(query);
        let mut ids = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                ids.extend_from_slice(&self.grid.cells[y * self.grid.columns + x]);
            }
        }
        Self::hand_over(ids, query, rect_of, found)
    }

    fn hand_over(
        ids: Vec<u32>,
        query: &Rect,
        rect_of: impl Fn(u32) -> Rect,
        mut found: impl FnMut(u32),
    ) -> u64 {
        let looked = ids.len() as u64;
        in_order_once(ids, |id| {
            if meets(query, &rect_of(id)) {
                found(id);
            }
        });
        looked
    }
}

/// Calls `each` once per distinct id, in id order. A long segment's strip gathers each id from many cells: when the
/// gathered list outnumbers the words of a bitset over the ids, the bitset replaces the sort (the same calls, cheaper).
fn in_order_once(mut ids: Vec<u32>, mut each: impl FnMut(u32)) {
    let words = ids.iter().max().map_or(0, |&top| top as usize / 64 + 1);
    if words <= ids.len() {
        let mut bits = vec![0_u64; words];
        for &id in &ids {
            bits[id as usize / 64] |= 1 << (id % 64);
        }
        for (word, mut set) in (0_u32..).zip(bits) {
            while set != 0 {
                each(word * 64 + set.trailing_zeros());
                set &= set - 1;
            }
        }
    } else {
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter().for_each(each);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn random_rects(rng: &mut Rng, count: usize, spread: f64) -> Vec<Rect> {
        (0..count)
            .map(|_| {
                let (x, y) = (rng.next_f64() * spread, rng.next_f64() * spread);
                let (w, h) = (rng.next_f64() * 80.0, rng.next_f64() * 30.0);
                [x, x + w, y, y + h]
            })
            .collect()
    }

    #[test]
    fn a_query_finds_every_meeting_item_exactly_once() {
        let mut rng = Rng::new(3);
        for (count, spread, cell) in [(200, 1000.0, 55.0), (50, 100.0, 55.0), (300, 5000.0, 10.0)] {
            let rects = random_rects(&mut rng, count, spread);
            let grid = Grid::new(&rects, cell);
            let still = Still::new(&rects, cell);
            let mut hits = 0;
            // Queries inside, across and far outside the span, which land in the border cells
            for query in random_rects(&mut rng, 40, spread * 1.6)
                .into_iter()
                .map(|q| {
                    let shift = -0.3 * spread;
                    grow(
                        [q[0] + shift, q[1] + shift, q[2] + shift, q[3] + shift],
                        0.05 * spread,
                    )
                })
            {
                let mut seen = vec![0; count];
                hits += rects.iter().filter(|r| meets(&query, r)).count();
                let mut order = Vec::new();
                grid.visit(
                    &query,
                    |id| rects[id as usize],
                    |id| {
                        seen[id as usize] += 1;
                        order.push(id);
                    },
                );
                let mut listed = Vec::new();
                still.visit(&query, |id| listed.push(id));
                assert_eq!(listed, order, "the still grid's order for {query:?}");
                let all = still.later(&query, 20, &mut listed);
                assert_eq!(all, order.len() as u64, "{query:?}");
                order.retain(|&id| id > 20);
                assert_eq!(listed, order, "the items after 20 for {query:?}");
                for (id, r) in rects.iter().enumerate() {
                    assert_eq!(
                        seen[id],
                        u32::from(meets(&query, r)),
                        "item {id} against {query:?}"
                    );
                }
            }
            assert!(hits > 0, "the queries must meet some items");
        }
    }

    #[test]
    fn a_moved_item_is_found_at_its_new_place_only() {
        let mut rects = vec![[0.0, 10.0, 0.0, 10.0], [500.0, 510.0, 500.0, 510.0]];
        let mut grid = Grid::new(&rects, 55.0);
        let moved = [300.0, 310.0, 300.0, 310.0];
        grid.remove(0, &rects[0]);
        grid.insert(0, &moved);
        rects[0] = moved;
        let found = |query: Rect| {
            let mut ids = Vec::new();
            grid.visit(&query, |id| rects[id as usize], |id| ids.push(id));
            ids
        };
        assert_eq!(found([0.0, 20.0, 0.0, 20.0]), Vec::<u32>::new());
        assert_eq!(found([290.0, 305.0, 290.0, 305.0]), vec![0]);
    }

    #[test]
    fn an_empty_grid_and_a_point_grid_answer() {
        let grid = Grid::new(&[], 55.0);
        grid.visit(&[0.0, 1.0, 0.0, 1.0], |_| [0.0; 4], |_| panic!("empty"));
        let points = vec![[5.0, 5.0, 5.0, 5.0]; 3];
        let grid = Grid::new(&points, 55.0);
        let mut count = 0;
        grid.visit(
            &[0.0, 10.0, 0.0, 10.0],
            |id| points[id as usize],
            |_| count += 1,
        );
        assert_eq!(count, 3);
    }

    /// Every segment within reach of the query is handed over, each once and in id order.
    fn check_segments(
        segments: &Segments,
        ends: &[[[f64; 2]; 2]],
        query: [[f64; 2]; 2],
        reach: f64,
    ) -> usize {
        use crate::geometry::segment_segment;
        let rect_of = |id: u32| {
            let [a, b] = ends[id as usize];
            segment_rect(a, b)
        };
        let mut ids = Vec::new();
        segments.near_segment(query[0], query[1], reach, rect_of, |id| ids.push(id));
        assert!(
            ids.windows(2).all(|w| w[0] < w[1]),
            "in id order, once each"
        );
        let mut near = 0;
        for (id, &[a, b]) in (0_u32..).zip(ends) {
            if segment_segment(a, b, query[0], query[1]) <= reach {
                near += 1;
                assert!(
                    ids.contains(&id),
                    "segment {id} is within {reach} of {query:?}"
                );
            }
        }
        near
    }

    fn random_segments(
        rng: &mut Rng,
        count: usize,
        spread: f64,
        longest: f64,
    ) -> Vec<[[f64; 2]; 2]> {
        (0..count)
            .map(|_| {
                let a = [rng.next_f64() * spread, rng.next_f64() * spread];
                let turn = rng.next_f64() * std::f64::consts::TAU;
                let length = rng.next_f64() * longest;
                [
                    a,
                    [
                        a[0] + length * crate::math::cos(turn),
                        a[1] + length * crate::math::sin(turn),
                    ],
                ]
            })
            .collect()
    }

    #[test]
    fn ids_come_in_order_once_each_on_both_paths() {
        let mut rng = Rng::new(9);
        // Few ids over a wide range take the sort; many repeats over a narrow one take the bitset
        for (count, range) in [(40, 1_000_000), (5_000, 300), (64, 64), (0, 1)] {
            let ids: Vec<u32> = (0..count)
                .map(|_| u32::try_from(rng.below(range)).unwrap())
                .collect();
            let mut expected = ids.clone();
            expected.sort_unstable();
            expected.dedup();
            let mut got = Vec::new();
            in_order_once(ids, |id| got.push(id));
            assert_eq!(got, expected, "{count} ids below {range}");
        }
    }

    #[test]
    fn a_segment_query_finds_every_segment_within_reach() {
        let mut rng = Rng::new(5);
        let mut near = 0;
        for (count, spread, longest, cell) in [
            (300, 1000.0, 900.0, 55.0),
            (80, 200.0, 50.0, 55.0),
            (200, 3000.0, 3000.0, 10.0),
        ] {
            let ends = random_segments(&mut rng, count, spread, longest);
            let segments = Segments::new(&ends, cell);
            // Queries inside, across and far outside the span, some vertical or horizontal
            for (i, mut query) in random_segments(&mut rng, 60, spread * 1.6, longest)
                .into_iter()
                .enumerate()
            {
                for end in &mut query {
                    end[0] -= 0.3 * spread;
                    end[1] -= 0.3 * spread;
                }
                match i % 6 {
                    0 => query[1][0] = query[0][0],
                    1 => query[1][1] = query[0][1],
                    2 => query[1] = query[0],
                    _ => {}
                }
                near += check_segments(&segments, &ends, query, 8.0);
            }
        }
        assert!(
            near > 100,
            "the queries must come near some segments: {near}"
        );
    }

    #[test]
    fn a_moved_segment_is_found_at_its_new_place_only() {
        let mut rng = Rng::new(6);
        let mut ends = random_segments(&mut rng, 120, 800.0, 400.0);
        let mut segments = Segments::new(&ends, 55.0);
        for i in 0..400 {
            let id = rng.below(ends.len());
            let [a, b] = ends[id];
            // Some moves leave the span the cells were sized for
            let far = if i % 10 == 0 { 3000.0 } else { 100.0 };
            let moved = [[a[0] + far * (rng.next_f64() - 0.5), a[1]], b];
            segments.remove(u32::try_from(id).expect("small"), a, b);
            segments.insert(u32::try_from(id).expect("small"), moved[0], moved[1]);
            ends[id] = moved;
        }
        for query in random_segments(&mut rng, 80, 1200.0, 500.0) {
            check_segments(&segments, &ends, query, 12.0);
        }
        // A point query: every segment within reach of the point, including from far outside the span
        for point in random_segments(&mut rng, 80, 3000.0, 0.0)
            .into_iter()
            .map(|[p, _]| [p[0] - 1000.0, p[1] - 1000.0])
        {
            let mut found = Vec::new();
            segments.near_rect(
                &grow([point[0], point[0], point[1], point[1]], 30.0),
                |id| {
                    let [a, b] = ends[id as usize];
                    segment_rect(a, b)
                },
                |id| found.push(id),
            );
            assert!(
                found.windows(2).all(|w| w[0] < w[1]),
                "in id order, once each"
            );
            for (id, &[a, b]) in (0_u32..).zip(&ends) {
                if crate::geometry::point_segment(point, a, b) <= 30.0 {
                    assert!(
                        found.contains(&id),
                        "segment {id} is within reach of {point:?}"
                    );
                }
            }
        }
    }
}
