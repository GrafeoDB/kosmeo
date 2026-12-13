//! The last pass of `clear_overlaps`: no node box on another, whatever the finish before it left.
//!
//! Growing the layout about its origin keeps every crossing, angle and order, but a few tight spots alone would set the
//! scale (4 to 4,600 times the area on real graphs). Pushing boxes apart costs no room, but tangles a crowded layout. So
//! the layout first grows until few pairs of boxes meet, and those are then pushed apart: on 250 to
//! 20,000 nodes that moved the crossings by 2 % at most (4 % on one small graph), where pushing alone raised them by up to
//! six times.

use crate::boxes::Boxes;
use crate::budget::Budget;
use crate::grid::{Grid, Rect};
use crate::math::powf;
use crate::measure3::Point3;
use crate::project::{GAP, MAX_PASSES, apart, grid_over, id};
use crate::sort;

/// Pairs of boxes per node that may still meet when the pushing starts, for a layout of any shape: at this many it
/// clears them in under 200 passes as a rule and leaves the crossings as they were; at twice as many it may not end.
pub const SHARE: f64 = 0.5;
/// Times the boxes' own area (or volume) a layout may take up and still grow before a push: past it what meets is lumps
/// on a few spots, which growing doesn't part.
const SPARSE: f64 = 100.0;
/// The most one step grows the layout, and how many there are: an end for nodes on one spot, which no growth parts. In a
/// crowd the search stops early, and what its pairs need is then the least the layout grows by.
const STEP: f64 = 4.0;
const STEPS: u32 = 6;
/// Meeting pairs per node a search stops at.
const CROWD: usize = 8;
/// How often a push that hasn't ended gets a tenth more room and goes on.
const ROUNDS: u32 = 10;
/// How far out a node that can't be pushed free looks for a spot, in halves of its box.
const REACH: usize = 64;
const AROUND: [[f64; 2]; 8] = [
    [1.0, 0.0],
    [0.0, 1.0],
    [-1.0, 0.0],
    [0.0, -1.0],
    [1.0, 1.0],
    [-1.0, 1.0],
    [-1.0, -1.0],
    [1.0, -1.0],
];

/// Whether the layout may grow before its overlaps are pushed apart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Room {
    /// Not at all: it continues a drawing at that one's scale.
    Held,
    /// About its origin, until at most this many pairs of boxes per node meet; 0 to only grow.
    Share(f64),
    /// Until no boxes meet, across and down apart, for a drawing in rows: rows, order and crossings stay exact.
    Rows,
}

/// Clears the overlaps between the node boxes of `p`: circles with their captions in the plane, spheres in space.
/// Nodes marked `fixed` never move. With nothing fixed the layout first grows as `room` says; then the boxes that still
/// meet are pushed apart. A layout without overlaps comes back as it was. Each candidate spends one check of `budget`,
/// up to 60 % of it, so the measures keep theirs; past that the pass ends where it is.
pub fn clear_overlaps<const D: usize>(
    p: &mut [[f64; D]],
    boxes: &Boxes,
    fixed: &[bool],
    room: Room,
    budget: &mut Budget,
) {
    clear_flat(p.as_flattened_mut(), D, boxes, fixed, room, budget);
}

/// [`clear_overlaps`] over the coordinates in a row, `axes` to a node: one function for the plane and space, as compiled
/// for each it takes twice the room in the WASM module.
fn clear_flat(
    p: &mut [f64],
    axes: usize,
    boxes: &Boxes,
    fixed: &[bool],
    room: Room,
    budget: &mut Budget,
) {
    let mut own = budget.split(0.6);
    let at = p
        .chunks(axes)
        .map(|q| [q[0], q[1], q.get(2).copied().unwrap_or(0.0)]);
    let mut nodes = Nodes::new(at.collect(), axes == 2, boxes, fixed);
    nodes.clear(room, &mut own);
    for (q, at) in p.chunks_mut(axes).zip(&nodes.p) {
        q.copy_from_slice(&at[..axes]);
    }
    budget.reclaim(&own);
}

/// The boxes at their positions, in a grid. Space is cut into slices along the third axis, each as deep as the widest
/// sphere, and the slices are laid out below each other in the plane: a sphere meets only those in its own slice and the
/// two beside it.
struct Nodes<'a> {
    p: Vec<Point3>,
    /// Whether they are boxes in the plane (the third coordinate 0), not spheres.
    flat: bool,
    boxes: &'a Boxes,
    fixed: &'a [bool],
    /// How deep a slice is, and how far down the next one lies.
    slices: [f64; 2],
    rects: Vec<Rect>,
    grid: Grid,
}

impl<'a> Nodes<'a> {
    fn new(p: Vec<Point3>, flat: bool, boxes: &'a Boxes, fixed: &'a [bool]) -> Self {
        let mut nodes = Self {
            p,
            flat,
            boxes,
            fixed,
            slices: [f64::INFINITY, 0.0],
            rects: Vec::new(),
            grid: Grid::new(&[], 1.0),
        };
        nodes.list();
        nodes
    }

    /// Lists every node in a grid sized anew.
    #[inline(never)]
    fn list(&mut self) {
        if !self.flat {
            let deep = 2.0 * self.boxes.radius.iter().copied().fold(0.5, f64::max);
            let far = self.p.iter().fold(0.0_f64, |far, q| far.max(q[1].abs()));
            self.slices = [deep, 2.0 * (far + deep)];
        }
        self.rects = (0..self.p.len()).map(|v| self.rect(v)).collect();
        self.grid = grid_over(&self.rects);
    }

    /// Node `v`'s box where it is; a sphere's as seen along the third axis, in its slice.
    #[inline(never)]
    fn rect(&self, v: usize) -> Rect {
        let [x, y, along] = self.p[v];
        if self.flat {
            return self.boxes.extent(v, [x, y]);
        }
        let [deep, down] = self.slices;
        let (r, y) = (self.boxes.radius[v], y + (along / deep).floor() * down);
        [x - r, x + r, y - r, y + r]
    }

    /// Lists node `v` where it is now.
    #[inline(never)]
    fn put(&mut self, v: usize) {
        self.grid.remove(id(v), &self.rects[v]);
        self.rects[v] = self.rect(v);
        self.grid.insert(id(v), &self.rects[v]);
    }

    #[inline(never)]
    fn shift(&mut self, v: usize, by: Point3, share: f64) {
        let q = &mut self.p[v];
        *q = [
            q[0] + by[0] * share,
            q[1] + by[1] * share,
            q[2] + by[2] * share,
        ];
    }

    fn grow(&mut self, by: [f64; 2]) {
        for q in &mut self.p {
            *q = [q[0] * by[0], q[1] * by[1], q[2] * by[0]];
        }
        self.list();
    }

    fn clear(&mut self, room: Room, budget: &mut Budget) {
        if self.pairs(None, 0, budget).is_empty() {
            return;
        }
        let held = room == Room::Held || self.fixed.contains(&true);
        if !held {
            self.make_room(room, budget);
        }
        for _ in 0..ROUNDS {
            if self.part(budget) || budget.ran_out() {
                return;
            }
            if held {
                self.seat(budget);
                return;
            }
            self.grow([1.1; 2]);
        }
    }

    /// The boxes listed where `v`'s is now that meet it, in no order; spends what that takes.
    #[inline(never)]
    fn near(&self, v: usize, budget: &mut Budget) -> Vec<usize> {
        let mut near = Vec::new();
        let mut seen = 1;
        let [left, right, top, bottom] = self.rect(v);
        let beside: &[f64] = if self.flat { &[0.0] } else { &[-1.0, 0.0, 1.0] };
        for slice in beside {
            let down = slice * self.slices[1];
            self.grid.visit(
                &[left, right, top + down, bottom + down],
                |u| self.rects[u as usize],
                |u| {
                    seen += 1;
                    let u = u as usize;
                    if u != v && self.push(v, u).is_some() {
                        near.push(u);
                    }
                },
            );
        }
        budget.spend(seen);
        near
    }

    /// The meeting pairs with an `active` end (all when `None`) that aren't both fixed, in index order. The search
    /// stops at the first node past `limit` pairs, or when `budget` runs out.
    #[inline(never)]
    fn pairs(&self, active: Option<&[bool]>, limit: usize, budget: &mut Budget) -> Vec<[u32; 2]> {
        let on = |v: usize| active.is_none_or(|marks| marks[v]);
        let mut found = Vec::new();
        for a in (0..self.p.len()).filter(|&a| on(a)) {
            for b in self.near(a, budget) {
                // Each pair once: from its lower end when both are searched, else from the searched one
                if (b > a || !on(b)) && !(self.fixed[a] && self.fixed[b]) {
                    found.push([id(a.min(b)), id(a.max(b))]);
                }
            }
            if budget.ran_out() || found.len() > limit {
                break;
            }
        }
        sort::pairs(&mut found);
        found
    }

    /// The least move of `b` that parts its box from `a`'s with the gap to spare; `None` when they don't meet.
    #[inline(never)]
    fn push(&self, a: usize, b: usize) -> Option<Point3> {
        let (pa, pb) = (self.p[a], self.p[b]);
        let mut push = [0.0; 3];
        if self.flat {
            let (axis, by) = apart(self.boxes, [a, b], [[pa[0], pa[1]], [pb[0], pb[1]]])?;
            push[axis] = by;
            return Some(push);
        }
        let (near, reach) = (
            distance(&pa, &pb),
            self.boxes.radius[a] + self.boxes.radius[b],
        );
        if near >= reach {
            return None;
        }
        if near == 0.0 {
            // On one spot: along an axis the pair picks
            push[(a + b) % 3] = reach + GAP;
        } else {
            for k in 0..3 {
                push[k] = (pb[k] - pa[k]) / near * (reach + GAP - near);
            }
        }
        Some(push)
    }

    /// Pushes meeting boxes apart, half each (all of it the free one's beside a fixed one), pass after pass over the
    /// pairs in index order; whether none is left after at most [`MAX_PASSES`].
    fn part(&mut self, budget: &mut Budget) -> bool {
        let crowd = CROWD * self.p.len();
        // After a pass only the boxes it moved can meet anew
        let mut active: Option<Vec<bool>> = None;
        for _ in 0..MAX_PASSES {
            let found = self.pairs(active.as_deref(), crowd, budget);
            if found.is_empty() || budget.ran_out() {
                return !budget.ran_out();
            }
            let mut moved = vec![false; self.p.len()];
            for &[a, b] in &found {
                let (a, b) = (a as usize, b as usize);
                let Some(push) = self.push(a, b) else {
                    continue;
                };
                // Both ways by half, or all of it the free one's
                for (v, other, way) in [(a, b, -1.0), (b, a, 1.0)] {
                    if !self.fixed[v] {
                        self.shift(v, push, if self.fixed[other] { way } else { way / 2.0 });
                        moved[v] = true;
                    }
                }
            }
            for v in (0..moved.len()).filter(|&v| moved[v]) {
                self.put(v);
            }
            // A search that stopped early hasn't seen every pair yet
            active = (found.len() <= crowd).then_some(moved);
        }
        false
    }

    /// Moves what pushing leaves wedged between fixed nodes, where the layout can't grow: a free node of each pair
    /// still meeting goes to the nearest free spot straight or diagonally out from it, by halves of its box.
    fn seat(&mut self, budget: &mut Budget) {
        for [a, b] in self.pairs(None, usize::MAX, budget) {
            let (a, b) = (a as usize, b as usize);
            if self.push(a, b).is_none() {
                continue;
            }
            let v = if self.fixed[b] { a } else { b };
            let ([left, right, top, bottom], from) = (self.rects[v], self.p[v]);
            let half = [(right - left) / 2.0, (bottom - top) / 2.0];
            let free = (8..8 * REACH).any(|k| {
                // The eight spots around it, then those twice as far out, and so on
                let side = AROUND[k % 8];
                let out = (k / 8) as f64;
                self.p[v][0] = from[0] + side[0] * out * half[0];
                self.p[v][1] = from[1] + side[1] * out * half[1];
                self.near(v, budget).is_empty() && !budget.ran_out()
            });
            if !free {
                self.p[v] = from;
            }
            self.put(v);
        }
    }

    /// Grows the layout by the least `room` asks for; up to [`SPARSE`] when a push follows.
    fn make_room(&mut self, room: Room, budget: &mut Budget) {
        let n = self.p.len();
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a share of a node count"
        )]
        let most = match room {
            Room::Share(share) => (n as f64 * share) as usize,
            _ => 0,
        };
        for _ in 0..STEPS {
            let found = self.pairs(None, CROWD * n, budget);
            let spare = if most > 0 { self.spare() } else { STEP };
            if budget.ran_out() || found.len() <= most || spare <= 1.0 {
                return;
            }
            let scales: Vec<[f64; 2]> = found.iter().map(|&pair| self.parts_at(pair)).collect();
            // The pair that needs the most room first: down only in rows, else whichever way parts it sooner
            let rows = room == Room::Rows;
            let need = |i: usize| {
                let [across, down] = scales[i];
                if rows { down } else { down.min(across) }
            };
            let mut order: Vec<usize> = (0..scales.len()).collect();
            sort::nodes(&mut order, &mut |i, j| need(j).total_cmp(&need(i)));
            let by = if rows {
                cheapest(&scales, &order)
            } else {
                // Past this one, at most `most` pairs still meet
                [need(order[most]); 2]
            };
            self.grow(by.map(|x| x.min(STEP).min(spare)));
        }
    }

    /// The growth that takes the layout to [`SPARSE`] times its boxes' own area, or volume.
    fn spare(&self) -> f64 {
        let axes = if self.flat { 2 } else { 3 };
        let mut filled = 0.0;
        let (mut low, mut high) = (self.p[0], self.p[0]);
        for (q, [left, right, top, bottom]) in self.p.iter().zip(&self.rects) {
            let deep = if self.flat { 1.0 } else { right - left };
            filled += (right - left) * (bottom - top) * deep;
            for k in 0..axes {
                low[k] = low[k].min(q[k]);
                high[k] = high[k].max(q[k]);
            }
        }
        let taken: f64 = (0..axes).map(|k| high[k] - low[k]).product();
        powf(SPARSE * filled / taken, 1.0 / axes as f64)
    }

    /// The scales about the origin at which the boxes of a pair are the gap apart, across and down; the same for both
    /// in space.
    fn parts_at(&self, [a, b]: [u32; 2]) -> [f64; 2] {
        let (a, b) = (a as usize, b as usize);
        let (pa, pb) = (&self.p[a], &self.p[b]);
        if !self.flat {
            return [(self.boxes.radius[a] + self.boxes.radius[b] + GAP) / distance(pa, pb); 2];
        }
        let (ra, rb) = (&self.rects[a], &self.rects[b]);
        [0, 1].map(|k| {
            let off = pb[k] - pa[k];
            // From the centre of the one on the left (or on top) to its far side, and back from the other's
            let need = if off >= 0.0 {
                ra[2 * k + 1] - pa[k] + pb[k] - rb[2 * k]
            } else {
                rb[2 * k + 1] - pb[k] + pa[k] - ra[2 * k]
            };
            (need + GAP) / off.abs()
        })
    }
}

/// The growth across and down, at least 1 each, that takes the least area and parts every pair one way or the other;
/// `order` has the pairs by the growth they need down, the most first.
fn cheapest(scales: &[[f64; 2]], order: &[usize]) -> [f64; 2] {
    // The pairs before the next are parted across, it and the rest down
    let (mut across, mut best) = (1.0_f64, [f64::INFINITY; 2]);
    for &i in order {
        let next = [across, scales[i][1].max(1.0)];
        if next[0] * next[1] < best[0] * best[1] {
            best = next;
        }
        across = across.max(scales[i][0]);
    }
    if across < best[0] * best[1] {
        best = [across, 1.0];
    }
    best
}

fn distance(a: &Point3, b: &Point3) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Graph;
    use crate::input::GraphInput;
    use crate::measure::hard_overlaps;
    use crate::measure3::sphere_overlaps;
    use crate::options::Tuning;
    use crate::rng::Rng;

    /// `n` nodes of mixed sizes, every third with a caption, spread at random over a square or cube of that side.
    fn crowd<const D: usize>(n: u32, side: f64) -> (Vec<[f64; D]>, Boxes) {
        let mut rng = Rng::new(5);
        let mut boxes = Boxes::new(&GraphInput::new(n, vec![]), &Tuning::DEFAULT);
        for v in 0..n as usize {
            boxes.radius[v] = 4.0 + 20.0 * rng.next_f64();
            if v.is_multiple_of(3) {
                boxes.caption[v] = [20.0 + 80.0 * rng.next_f64(), 12.0];
            }
        }
        let p = (0..n)
            .map(|_| std::array::from_fn(|_| (rng.next_f64() - 0.5) * side))
            .collect();
        (p, boxes)
    }

    fn overlaps(p: &[[f64; 2]], boxes: &Boxes) -> u32 {
        let none = Graph::new(&GraphInput::new(
            u32::try_from(p.len()).expect("small"),
            vec![],
        ));
        hard_overlaps(p, &none, boxes, &mut Budget::unlimited())
    }

    #[test]
    fn a_crowd_in_the_plane_ends_without_an_overlap() {
        // From a little crowded to everything on a few spots
        for side in [1500.0, 300.0, 5.0] {
            let (mut p, boxes) = crowd::<2>(300, side);
            assert!(overlaps(&p, &boxes) > 100);
            let mut budget = Budget::new(4_000_000);
            clear_overlaps(
                &mut p,
                &boxes,
                &[false; 300],
                Room::Share(SHARE),
                &mut budget,
            );
            assert_eq!(overlaps(&p, &boxes), 0, "side {side}");
        }
    }

    #[test]
    fn a_large_crowd_ends_within_the_budget() {
        let (mut p, boxes) = crowd::<2>(20_000, 1_000.0);
        let mut budget = Budget::new(4_000_000);
        clear_overlaps(
            &mut p,
            &boxes,
            &vec![false; 20_000],
            Room::Share(SHARE),
            &mut budget,
        );
        assert_eq!(overlaps(&p, &boxes), 0);
    }

    #[test]
    fn a_crowd_in_space_ends_without_an_overlap() {
        for side in [300.0, 60.0] {
            let (mut p, boxes) = crowd::<3>(300, side);
            let left =
                |p: &[[f64; 3]]| sphere_overlaps(p, &boxes.radius, &mut Budget::unlimited()).len();
            assert!(left(&p) > 100);
            let mut budget = Budget::new(4_000_000);
            clear_overlaps(
                &mut p,
                &boxes,
                &[false; 300],
                Room::Share(SHARE),
                &mut budget,
            );
            assert_eq!(left(&p), 0, "side {side}");
        }
    }

    #[test]
    fn a_large_crowd_in_space_ends_within_the_budget() {
        // About two meeting pairs a node, through a ball 20 nodes deep, on what a spent projection leaves
        let (mut p, boxes) = crowd::<3>(9_000, 900.0);
        let left =
            |p: &[[f64; 3]]| sphere_overlaps(p, &boxes.radius, &mut Budget::unlimited()).len();
        assert!(left(&p) > 2_000);
        let mut budget = Budget::new(1_600_000);
        clear_overlaps(
            &mut p,
            &boxes,
            &vec![false; 9_000],
            Room::Share(SHARE),
            &mut budget,
        );
        assert_eq!(left(&p), 0);
    }

    #[test]
    fn nodes_on_one_spot_are_parted() {
        let (_, boxes) = crowd::<2>(40, 1.0);
        let mut p = vec![[3.0, 4.0]; 40];
        let mut budget = Budget::new(4_000_000);
        clear_overlaps(
            &mut p,
            &boxes,
            &[false; 40],
            Room::Share(SHARE),
            &mut budget,
        );
        assert_eq!(overlaps(&p, &boxes), 0);
    }

    #[test]
    fn a_layout_without_overlaps_comes_back_as_it_was() {
        let (mut p, boxes) = crowd::<2>(40, 4000.0);
        clear_overlaps(
            &mut p,
            &boxes,
            &[false; 40],
            Room::Share(SHARE),
            &mut Budget::unlimited(),
        );
        let before = p.clone();
        clear_overlaps(
            &mut p,
            &boxes,
            &[false; 40],
            Room::Share(0.0),
            &mut Budget::unlimited(),
        );
        assert_eq!(p, before);
    }

    #[test]
    fn a_share_of_none_only_grows_the_layout_and_no_more_than_it_must() {
        // Rows 40 apart, as a layered drawing with nodes larger than its row gap
        let (_, boxes) = crowd::<2>(60, 1.0);
        let start: Vec<[f64; 2]> = (0..60_u32)
            .map(|v| {
                [
                    f64::from(v % 8) * 50.0 - 175.0,
                    f64::from(v / 8) * 40.0 - 140.0,
                ]
            })
            .collect();
        let mut p = start.clone();
        clear_overlaps(
            &mut p,
            &boxes,
            &[false; 60],
            Room::Share(0.0),
            &mut Budget::unlimited(),
        );
        assert_eq!(overlaps(&p, &boxes), 0);
        let grown = p[0][0] / start[0][0];
        assert!(grown > 1.0);
        for (q, s) in p.iter().zip(&start) {
            assert!((q[0] - s[0] * grown).abs() < 1e-6 && (q[1] - s[1] * grown).abs() < 1e-6);
        }
        // A tenth less growth leaves an overlap
        let less: Vec<[f64; 2]> = start.iter().map(|q| q.map(|x| x * grown * 0.9)).collect();
        assert!(overlaps(&less, &boxes) > 0);
    }

    #[test]
    fn rows_grow_along_the_axis_that_needs_it() {
        // Rows 20 apart of nodes 24 wide, clear of each other within their row: only the rows have to part
        let mut boxes = Boxes::new(&GraphInput::new(40, vec![]), &Tuning::DEFAULT);
        boxes.radius.fill(12.0);
        let start: Vec<[f64; 2]> = (0..40_u32)
            .map(|v| {
                [
                    f64::from(v % 8) * 30.0 + f64::from(v / 8) * 4.0,
                    f64::from(v / 8) * 20.0,
                ]
            })
            .collect();
        let mut p = start.clone();
        clear_overlaps(
            &mut p,
            &boxes,
            &[false; 40],
            Room::Rows,
            &mut Budget::unlimited(),
        );
        assert_eq!(overlaps(&p, &boxes), 0);
        for (q, s) in p.iter().zip(&start) {
            assert!(
                (q[0] - s[0]).abs() < 1e-9 && (q[1] - s[1] * 1.25).abs() < 1e-9,
                "{q:?}"
            );
        }
    }

    #[test]
    fn fixed_nodes_stay_and_nothing_grows_around_them() {
        let (start, boxes) = crowd::<2>(60, 2500.0);
        // The first and every node it doesn't overlap: the free ones have room
        let mut fixed = vec![false; 60];
        fixed[0] = true;
        let mut p = start.clone();
        p[1] = start[0];
        clear_overlaps(
            &mut p,
            &boxes,
            &fixed,
            Room::Share(SHARE),
            &mut Budget::unlimited(),
        );
        assert_eq!(p[0], start[0]);
        assert_eq!(overlaps(&p, &boxes), 0);
        // Nodes that overlapped nothing are where they were: nothing grew
        assert!(p.iter().zip(&start).filter(|(a, b)| a == b).count() > 20);
    }

    #[test]
    fn a_node_wedged_between_fixed_ones_finds_the_nearest_free_spot() {
        // A block of fixed nodes with gaps too small for the last one, which starts in its middle
        let boxes = Boxes::new(&GraphInput::new(26, vec![]), &Tuning::DEFAULT);
        let mut p: Vec<[f64; 2]> = (0..25_u32)
            .map(|v| [f64::from(v % 5) * 20.0, f64::from(v / 5) * 20.0])
            .collect();
        p.push([41.0, 47.0]);
        let mut fixed = [true; 26];
        fixed[25] = false;
        let block = p[..25].to_vec();
        clear_overlaps(&mut p, &boxes, &fixed, Room::Held, &mut Budget::unlimited());
        assert_eq!(p[..25], block);
        assert_eq!(overlaps(&p, &boxes), 0);
        assert!(
            p[25].iter().all(|x| (-30.0..110.0).contains(x)),
            "{:?}",
            p[25]
        );
    }

    #[test]
    fn a_budget_that_runs_out_ends_it_the_same_way_every_time() {
        let run = || {
            let (mut p, boxes) = crowd::<2>(300, 200.0);
            clear_overlaps(
                &mut p,
                &boxes,
                &[false; 300],
                Room::Share(SHARE),
                &mut Budget::new(5_000),
            );
            assert!(overlaps(&p, &boxes) > 0);
            p
        };
        assert_eq!(run(), run());
    }
}
