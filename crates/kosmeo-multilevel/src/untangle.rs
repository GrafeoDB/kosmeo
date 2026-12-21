//! The coarse path's untangling in the plane (`kosmeo`): a node whose edges cross others moves to a spot near the centre
//! of its neighbours where they cross fewer, if its box fits there. It runs on the refined layout before the room
//! growth and the projection, which then clear what it leaves close; the weak pull spreads the islands apart, and their
//! long edges cross more than `classic`'s. Basic f64 operations only, so every platform moves the same nodes.

use kosmeo_core::Graph;
use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::geometry::{Point, cross};
use kosmeo_core::grid::{Grid, Rect, grow, segment_rect};

/// How far apart a moved node's box stays from the others, in mean edge lengths.
pub const GAP: f64 = 0.05;
/// The shares of the way from a node to its neighbours' centre it tries, the whole way first.
pub const SHARES: [f64; 2] = [1.0, 0.5];
/// How far around each of those spots it also tries, in mean edge lengths, in [`SPOTS`]' eight directions.
pub const RING: f64 = 0.75;
/// Passes over the nodes at most; a pass that moves none ends it sooner.
pub const PASSES: u32 = 2;
/// The untangling of a crowded layout (a dense coarse graph) spends this many times the result's budget: its long
/// edges list many grid cells, and its crossings fall with the budget (usair over seeds 1 to 12: 1.9 % below
/// `classic`'s at 2 times, 3.1 % at 6, 3.8 % at 8). 6 times keeps each of the 9 dense example graphs at or below
/// `classic`'s crossings at seed 7, at about 4 times `classic`'s time on usair (0.31 s against 0.08 s natively, measured 2026-12-20).
pub const CROWDED_BUDGET: u64 = 6;

const DIAGONAL: f64 = std::f64::consts::FRAC_1_SQRT_2;
/// The spot itself, then the ring's directions.
const SPOTS: [[f64; 2]; 9] = [
    [0.0, 0.0],
    [1.0, 0.0],
    [DIAGONAL, DIAGONAL],
    [0.0, 1.0],
    [-DIAGONAL, DIAGONAL],
    [-1.0, 0.0],
    [-DIAGONAL, -DIAGONAL],
    [0.0, -1.0],
    [DIAGONAL, -DIAGONAL],
];

/// Moves nodes of `graph` at `p` (with their `boxes`, in the same units) so their edges cross fewer others, spending
/// `budget` on the grid listings it looks at; once it runs out, the rest stay where they are.
pub fn untangle(p: &mut [Point], graph: &Graph, boxes: &Boxes, budget: &mut Budget) {
    let edges = graph.edges();
    let n = p.len();
    if edges.is_empty() {
        return;
    }
    let mut incident = vec![Vec::new(); n];
    for (e, &[a, b]) in (0_u32..).zip(&edges) {
        incident[a as usize].push(e);
        incident[b as usize].push(e);
    }
    let mean = edges
        .iter()
        .map(|&[a, b]| {
            let (a, b) = (p[a as usize], p[b as usize]);
            ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
        })
        .sum::<f64>()
        / edges.len() as f64;
    if mean <= 0.0 {
        return;
    }
    let spans: Vec<Rect> = edges
        .iter()
        .map(|&[a, b]| segment_rect(p[a as usize], p[b as usize]))
        .collect();
    let rects: Vec<Rect> = (0..n).map(|v| boxes.extent(v, p[v])).collect();
    let ring = RING * mean;
    let mut run = Untangle {
        segments: Grid::new(&spans, mean),
        nodes: Grid::new(&rects, mean),
        spans,
        rects,
        p,
        edges,
        incident,
        boxes,
        gap: GAP * mean,
        budget,
    };
    for _ in 0..PASSES {
        let mut moved = false;
        for (id, v) in (0_u32..).zip(0..n) {
            if run.budget.ran_out() {
                return;
            }
            let here = run.crossings(v, run.p[v], u32::MAX);
            if here == 0 {
                continue;
            }
            let degree = graph.neighbours(v).len() as f64;
            let centre = graph.neighbours(v).iter().fold([0.0, 0.0], |sum, &u| {
                [
                    sum[0] + run.p[u as usize][0] / degree,
                    sum[1] + run.p[u as usize][1] / degree,
                ]
            });
            let from = run.p[v];
            let mut best = (here, from);
            // One loop over every spot, so the shares don't each get a copy of it
            for i in 0..SHARES.len() * SPOTS.len() {
                let (share, step) = (SHARES[i / SPOTS.len()], SPOTS[i % SPOTS.len()]);
                let at = [
                    from[0] + (centre[0] - from[0]) * share + step[0] * ring,
                    from[1] + (centre[1] - from[1]) * share + step[1] * ring,
                ];
                if !run.crowded(v, at) {
                    let count = run.crossings(v, at, best.0);
                    if count < best.0 {
                        best = (count, at);
                    }
                }
            }
            if best.0 < here {
                run.shift(id, best.1);
                moved = true;
            }
        }
        if !moved {
            return;
        }
    }
}

/// An untangling under way: the layout, its edges' and its node boxes' rectangles, and grids of them.
struct Untangle<'a> {
    p: &'a mut [Point],
    edges: Vec<[u32; 2]>,
    /// Per node, its edges.
    incident: Vec<Vec<u32>>,
    spans: Vec<Rect>,
    rects: Vec<Rect>,
    segments: Grid,
    nodes: Grid,
    boxes: &'a Boxes,
    /// How far apart a moved node's box stays from the others.
    gap: f64,
    budget: &'a mut Budget,
}

impl Untangle<'_> {
    /// The crossings of `v`'s edges with `v` at `at`, counted until they reach `limit`.
    #[inline(never)]
    fn crossings(&mut self, v: usize, at: Point, limit: u32) -> u32 {
        let (p, edges, spans) = (&*self.p, &self.edges, &self.spans);
        let mut count = 0;
        for &e in &self.incident[v] {
            if count >= limit {
                break;
            }
            let ends = edges[e as usize];
            let other = (ends[0] ^ ends[1]) as usize ^ v;
            // One instance of the grid's query for both grids
            let rect_of: &dyn Fn(u32) -> Rect = &|id| spans[id as usize];
            // Skips `v`'s own edges, listed where `v` is now; `cross` leaves out the other end's, which share that end
            let found: &mut dyn FnMut(u32) = &mut |id| {
                let [a, b] = edges[id as usize].map(|x| x as usize);
                if a != v && b != v {
                    count += u32::from(cross(at, p[other], p[a], p[b]));
                }
            };
            let looked = self
                .segments
                .visit(&segment_rect(at, p[other]), rect_of, found);
            self.budget.spend(looked);
        }
        count
    }

    /// Whether `v`'s box at `at`, grown by the gap, meets another node's.
    #[inline(never)]
    fn crowded(&mut self, v: usize, at: Point) -> bool {
        let rects = &self.rects;
        let mut crowded = false;
        let rect_of: &dyn Fn(u32) -> Rect = &|w| rects[w as usize];
        let found: &mut dyn FnMut(u32) = &mut |w| crowded |= w as usize != v;
        let looked = self
            .nodes
            .visit(&grow(self.boxes.extent(v, at), self.gap), rect_of, found);
        self.budget.spend(looked);
        crowded
    }

    /// Moves node `id` to `to`, in both grids.
    fn shift(&mut self, id: u32, to: Point) {
        let v = id as usize;
        self.nodes.remove(id, &self.rects[v]);
        self.p[v] = to;
        self.rects[v] = self.boxes.extent(v, to);
        self.nodes.insert(id, &self.rects[v]);
        for &e in &self.incident[v] {
            let [a, b] = self.edges[e as usize];
            let span = &mut self.spans[e as usize];
            self.segments.remove(e, span);
            *span = segment_rect(self.p[a as usize], self.p[b as usize]);
            self.segments.insert(e, span);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kosmeo_core::GraphInput;
    use kosmeo_core::measure::{boxes_clash, crossings};
    use kosmeo_core::options::Tuning;
    use kosmeo_core::rng::Rng;

    fn count(p: &[Point], graph: &Graph) -> u32 {
        crossings(p, &graph.edges(), &mut Budget::unlimited()).expect("unlimited")
    }

    #[test]
    fn a_crossing_edge_comes_off_the_other() {
        // Edge 0-1 crosses edge 2-3 at its middle
        let input = GraphInput::new(4, vec![[0, 1], [2, 3]]);
        let (graph, boxes) = (Graph::new(&input), Boxes::new(&input, &Tuning::DEFAULT));
        let mut p = vec![[0.0, 0.0], [100.0, 0.0], [50.0, -50.0], [50.0, 50.0]];
        untangle(&mut p, &graph, &boxes, &mut Budget::unlimited());
        assert_eq!(count(&p, &graph), 0, "{p:?}");
    }

    #[test]
    fn moves_only_cut_crossings_and_keep_boxes_apart() {
        // A random layout of a random graph: tangled, with room between the nodes
        let (n, m) = (80_u32, 160);
        let mut rng = Rng::new(7);
        let edges: Vec<[u32; 2]> = kosmeo_test_graphs::gnm(n, m);
        let input = GraphInput::new(n, edges);
        let (graph, boxes) = (Graph::new(&input), Boxes::new(&input, &Tuning::DEFAULT));
        let start: Vec<Point> = (0..n)
            .map(|_| [1_000.0 * rng.next_f64(), 1_000.0 * rng.next_f64()])
            .collect();
        let mut p = start.clone();
        untangle(&mut p, &graph, &boxes, &mut Budget::unlimited());
        assert!(count(&p, &graph) < count(&start, &graph));
        for v in (0..n as usize).filter(|&v| p[v] != start[v]) {
            for w in (0..n as usize).filter(|&w| w != v) {
                assert!(!boxes_clash(&p, &boxes, v, w), "moved {v} onto {w}");
            }
        }
    }

    #[test]
    fn an_empty_budget_moves_nothing() {
        let input = GraphInput::new(4, vec![[0, 1], [2, 3]]);
        let (graph, boxes) = (Graph::new(&input), Boxes::new(&input, &Tuning::DEFAULT));
        let start = vec![[0.0, 0.0], [100.0, 0.0], [50.0, -50.0], [50.0, 50.0]];
        let mut p = start.clone();
        let mut budget = Budget::new(0);
        budget.spend(1);
        untangle(&mut p, &graph, &boxes, &mut budget);
        assert_eq!(p, start);
    }
}
