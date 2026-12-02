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
        let mut grid = Self {
            origin: [span[0], span[2]],
            cell,
            columns,
            rows,
            cells: vec![Vec::new(); columns * rows],
        };
        for (id, r) in (0_u32..).zip(rects) {
            grid.insert(id, r);
        }
        grid
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to the grid before the cast; NaN maps to 0"
    )]
    fn index(&self, at: f64, origin: f64, last: usize) -> usize {
        ((at - origin) / self.cell).floor().clamp(0.0, last as f64) as usize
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
    pub fn visit(&self, query: &Rect, rect_of: impl Fn(u32) -> Rect, mut found: impl FnMut(u32)) {
        let [x0, x1, y0, y1] = self.cover(query);
        for y in y0..=y1 {
            for x in x0..=x1 {
                for &id in &self.cells[y * self.columns + x] {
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
                grid.visit(&query, |id| rects[id as usize], |id| seen[id as usize] += 1);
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
}
