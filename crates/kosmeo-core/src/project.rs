//! The hard projection after optimisation (design section 7), ported from the lab's `project.py`.
//!
//! Overlapping node boxes are moved apart, nodes are moved off edges they don't touch, and what is still missed is
//! reported. Pushing stray nodes onto the shape's outline is optional and off by default: in the lab it raised the
//! sample's crossings from 7 to 44.

use crate::boxes::Boxes;
use crate::budget::Budget;
use crate::geometry::{Point, cross, point_segment};
use crate::graph::Graph;
use crate::grid::{Grid, Rect, grow, segment_rect};
use crate::math;
use crate::measure::crossings;
use crate::options::Tuning;
use crate::output::{Goal, Measures, MissedGoal};
use crate::shape::Shape;

/// How far past touching the projection moves a node, so the measures' strict tests pass.
pub(crate) const GAP: f64 = 1.0;
/// From this pass on the projection is taken to be cycling: by then the nodes that still move are wedged between edges,
/// and come off one only to land on another. Each then goes to the nearest spot clear of all of them at once.
const CYCLE_FROM: u32 = 5;
/// The most passes over overlapping boxes before the projection gives up and reports what is left.
pub const MAX_PASSES: u32 = 200;
/// The same for passes that move nodes off edges too: what they haven't cleared by then they rarely clear.
const EDGE_PASSES: u32 = 40;

/// What the projection did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Projection {
    /// Nodes pushed onto the shape's outline.
    pub pushed: u32,
    /// Passes over the overlaps, up to [`MAX_PASSES`].
    pub passes: u32,
    /// Whether the work budget ran out before the overlaps were cleared.
    pub cut_short: bool,
}

/// Projects `p` in place (design section 7): with `push`, nodes outside the shape of that area are moved onto its
/// outline first; then overlapping boxes are moved apart and nodes moved off edges they don't touch, pass after pass,
/// until none is left, the passes are used up (200, or 40 with edges) or `budget` runs out (each candidate checked
/// spends one). Nodes marked
/// `fixed` never move.
pub fn project(
    p: &mut [Point],
    graph: &Graph,
    boxes: &Boxes,
    push: Option<(Shape, f64)>,
    fixed: &[bool],
    budget: &mut Budget,
) -> Projection {
    project_until(p, graph, boxes, push, fixed, budget, 1, &mut |_| false).0
}

/// [`project`], asking `stop` after every `every`-th pass: once it says stop, the projection ends there (its box-only
/// passes skipped) and the second value is `true`. The room check uses it to give up as soon as the projection has
/// tangled the layout past its line.
#[allow(
    clippy::too_many_arguments,
    reason = "project's arguments plus the stop check and its spacing"
)]
pub fn project_until(
    p: &mut [Point],
    graph: &Graph,
    boxes: &Boxes,
    push: Option<(Shape, f64)>,
    fixed: &[bool],
    budget: &mut Budget,
    every: u32,
    stop: &mut dyn FnMut(&[Point]) -> bool,
) -> (Projection, bool) {
    let edges = graph.edges();
    let mut done = Projection::default();
    if let Some((shape, area)) = push {
        done.pushed = into_shape(p, shape, area, fixed);
    }
    // Kept for box-only passes: a pass moves nodes off edges after it separates boxes, and those moves push nodes into
    // each other, so passes cut short by the budget (or still cycling at the last) can leave more overlaps than they
    // found (999 nodes: 6 became 44); the box-only passes end with none
    let mut finish = budget.split(FINISH_SHARE);
    let mut moved = 0;
    let passes = if edges.is_empty() {
        MAX_PASSES
    } else {
        EDGE_PASSES
    };
    for pass in 1..=passes {
        done.passes = pass;
        let escape = pass >= CYCLE_FROM;
        moved = separate_boxes(p, boxes, fixed, budget)
            + clear_edges(p, &edges, boxes, fixed, escape, budget);
        if moved == 0 || budget.ran_out() {
            break;
        }
        if pass.is_multiple_of(every.max(1)) && stop(p) {
            budget.reclaim(&finish);
            return (done, true);
        }
    }
    done.cut_short = budget.ran_out();
    // A pass the budget cut short may have found nothing yet: the finish still has its own share
    if moved > 0 || done.cut_short {
        // At most as many passes as the projection's: an unlimited budget must still end
        for _ in 0..MAX_PASSES {
            if separate_boxes(p, boxes, fixed, &mut finish) == 0 || finish.ran_out() {
                break;
            }
        }
        done.cut_short |= finish.ran_out();
    }
    budget.reclaim(&finish);
    (done, false)
}

/// The share of [`project`]'s budget kept for its box-only passes.
const FINISH_SHARE: f64 = 0.2;

/// How many times the frame projection fits and projects again at most: each projection widens the extent, so the
/// fit shrinks and the boxes grow in layout units.
const FRAME_ROUNDS: u32 = 8;
/// The frame projection's boxes are this much bigger than drawn, so a round makes room for the next fit's shrink.
const FRAME_SLACK: f64 = 1.1;

/// Drawn units per layout unit when the nodes' centres are fitted into `frame` (width, height), keeping the aspect: the
/// scale a renderer that fits the layout to its stage draws at. 1 for a layout without extent.
pub fn fit_scale(p: &[Point], frame: [f64; 2]) -> f64 {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in p {
        for axis in 0..2 {
            lo[axis] = lo[axis].min(q[axis]);
            hi[axis] = hi[axis].max(q[axis]);
        }
    }
    let scales = [0, 1].map(|axis| {
        let extent = hi[axis] - lo[axis];
        if extent > 0.0 {
            frame[axis] / extent
        } else {
            f64::INFINITY
        }
    });
    let scale = scales[0].min(scales[1]);
    if scale.is_finite() { scale } else { 1.0 }
}

/// The projection at drawn scale (design section 7, option `frame`): `boxes` are in drawn units (pixels), and the
/// layout will be fitted into `frame` to be drawn. It fits once, separates the boxes (with `FRAME_SLACK` to spare)
/// in drawn units with the nodes kept inside the fitted box, up to `FRAME_ROUNDS` rounds within `budget`, and scales
/// back. It separates circles, not captions; without edges captions too, in the whole frame, unless that leaves more
/// of them overlapping. Nodes are not moved off edges here: at drawn density that drags their own edges onto other
/// nodes. No node moves more than `cap` times its radius (`f64::INFINITY` for no cap).
///
/// # Panics
///
/// Never in practice: node counts come from a `u32`.
pub fn project_in_frame(
    p: &mut [Point],
    boxes: &Boxes,
    frame: [f64; 2],
    fixed: &[bool],
    cap: f64,
    budget: &mut Budget,
) -> Projection {
    let mut done = Projection::default();
    // Node circles only, unless there are no edges: captions are wide, and separating them at drawn density moves nodes
    // far enough to more than double the crossings (clustered 1,000 / 4,000: 146,801 to 401,905)
    let kept = Boxes {
        radius: boxes.radius.clone(),
        caption: if boxes.edgeless {
            boxes.caption.clone()
        } else {
            vec![[0.0; 2]; boxes.caption.len()]
        },
        ..*boxes
    };
    let slack = kept.scaled(FRAME_SLACK);
    // One fit for every round, and the nodes kept inside the box it fills, so pushing nodes outward can't widen the
    // extent and shrink the drawing again
    let scale = fit_scale(p, frame);
    let mut drawn: Vec<Point> = p.iter().map(|q| [q[0] * scale, q[1] * scale]).collect();
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in &drawn {
        for axis in 0..2 {
            lo[axis] = lo[axis].min(q[axis]);
            hi[axis] = hi[axis].max(q[axis]);
        }
    }
    // Without edges the whole frame is theirs, not only the box the fit fills: nodes on a line have no height to move in
    if boxes.edgeless {
        for axis in 0..2 {
            let middle = f64::midpoint(lo[axis], hi[axis]);
            lo[axis] = middle - frame[axis] / 2.0;
            hi[axis] = middle + frame[axis] / 2.0;
        }
    }
    // Boxes only: at drawn density, moving nodes off edges drags their own edges onto others (measured: node-edge hits
    // up by a third on a 300-node clustered graph in a 640 by 400 frame), while box overlaps fall
    let edgeless = Graph::new(&crate::input::GraphInput::new(
        u32::try_from(p.len()).expect("node counts fit in u32"),
        Vec::new(),
    ));
    let start = drawn.clone();
    let mut first = None;
    for _ in 0..FRAME_ROUNDS {
        let clashes = crate::measure::hard_overlaps(&drawn, &edgeless, &kept, budget);
        first.get_or_insert(clashes);
        if clashes == 0 || budget.ran_out() {
            break;
        }
        done = project(&mut drawn, &edgeless, &slack, None, fixed, budget);
        for (v, q) in drawn.iter_mut().enumerate() {
            *q = [q[0].clamp(lo[0], hi[0]), q[1].clamp(lo[1], hi[1])];
            // No node moves further than `cap` radii from where the fill left it, so its edges don't sweep across
            let reach = cap * boxes.radius[v];
            let away = [q[0] - start[v][0], q[1] - start[v][1]];
            let distance = math::hypot(away[0], away[1]);
            if distance > reach {
                let keep = reach / distance;
                *q = [start[v][0] + away[0] * keep, start[v][1] + away[1] * keep];
            }
        }
    }
    // Captions in a frame with no room for them: pushed against its sides, more may overlap than did
    if boxes.edgeless
        && first.is_some_and(|first| {
            crate::measure::hard_overlaps(&drawn, &edgeless, &kept, budget) > first
        })
    {
        drawn = start;
    }
    for (q, d) in p.iter_mut().zip(&drawn) {
        *q = [d[0] / scale, d[1] / scale];
    }
    done.cut_short = budget.ran_out();
    done
}

/// The share of nodes that may lie beyond the circle a frame's fit is set by: the default of `Tuning::outlier_share`.
pub const OUTLIER_SHARE: f64 = 0.01;
/// How far past that circle, as a share of its radius, an outlier is pulled in to: the default of
/// `Tuning::outlier_margin`.
pub const OUTLIER_MARGIN: f64 = 0.1;

/// The circle around the per-axis median that holds all but `tuning.outlier_share` of the nodes, `tuning.outlier_margin`
/// wider ([`OUTLIER_SHARE`] and [`OUTLIER_MARGIN`] unless set): its centre and radius. `None` below 20 nodes, where a share of them is no tail.
fn outlier_circle(p: &[Point], tuning: &Tuning) -> Option<(Point, f64)> {
    let n = p.len();
    if n < 20 {
        return None;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small share of a node count"
    )]
    let cut = ((n as f64) * tuning.outlier_share).ceil() as usize;
    // Around the per-axis median, so the far nodes don't move the centre
    let mut centre = [0.0; 2];
    for (axis, c) in centre.iter_mut().enumerate() {
        let mut values: Vec<f64> = p.iter().map(|q| q[axis]).collect();
        values.sort_by(f64::total_cmp);
        *c = values[n / 2];
    }
    let mut reach: Vec<f64> = p
        .iter()
        .map(|q| math::hypot(q[0] - centre[0], q[1] - centre[1]))
        .collect();
    reach.sort_by(f64::total_cmp);
    Some((centre, reach[n - 1 - cut] * (1.0 + tuning.outlier_margin)))
}

/// Pulls the few far nodes in, so they don't set the fit and shrink everything else: nodes beyond the circle around the
/// median that holds all but `tuning.outlier_share` of them are moved straight towards its centre, to
/// `tuning.outlier_margin` of its radius past it (the defaults [`OUTLIER_SHARE`] and [`OUTLIER_MARGIN`]). Radial, not per axis, so the outline stays round instead of growing corners.
pub fn pull_outliers(p: &mut [Point], tuning: &Tuning) {
    let Some((centre, limit)) = outlier_circle(p, tuning) else {
        return;
    };
    for q in p.iter_mut() {
        let r = math::hypot(q[0] - centre[0], q[1] - centre[1]);
        if r > limit {
            let keep = limit / r;
            *q = [
                centre[0] + (q[0] - centre[0]) * keep,
                centre[1] + (q[1] - centre[1]) * keep,
            ];
        }
    }
}

/// How much the layout `p` (`axes` coordinates to a node) must grow so that its nodes leave the edges their lengths:
/// until all but a tenth of the edges, each drawn at the length it should have ([`Graph::relative_length`]), clear the
/// nodes at their ends. Boxes that meet along an edge are pushed apart after this, which would fold a long path up, and
/// draw short and long edges alike. 1 where the nodes have room, as they have on most graphs.
pub fn room_for_edges(p: &[f64], axes: usize, graph: &Graph, boxes: &Boxes) -> f64 {
    if graph.edge_count() == 0 {
        return 1.0;
    }
    let (mut drawn, mut meant) = (0.0, 0.0);
    let mut least = Vec::with_capacity(graph.edge_count());
    for [a, b] in graph.edges() {
        let [a, b] = [a as usize, b as usize];
        let away = |axis: usize| p[b * axes + axis] - p[a * axes + axis];
        let far = (0..axes).map(|axis| away(axis) * away(axis)).sum::<f64>();
        let (far, length) = (far.sqrt(), graph.relative_length(a, b));
        drawn += far;
        meant += length;
        let clear = if axes == 2 {
            // Boxes are apart once they are along one axis
            let [of_a, of_b] = [a, b].map(|v| boxes.extent(v, [0.0, 0.0]));
            let apart = |axis: usize| {
                let (from, to) = if away(axis) >= 0.0 {
                    (of_a, of_b)
                } else {
                    (of_b, of_a)
                };
                (from[2 * axis + 1] - to[2 * axis]) * far / away(axis).abs()
            };
            apart(0).min(apart(1))
        } else {
            boxes.radius[a] + boxes.radius[b]
        };
        least.push(clear / length);
    }
    let unit = drawn / meant;
    let mut grow = 1.0;
    // Two nodes on one spot have no direction, so a NaN here, which no scale helps
    while least.iter().filter(|l| **l > unit * grow).count() * 10 > least.len() && grow < MOST_ROOM
    {
        grow *= 1.1;
    }
    grow
}

/// The most [`room_for_edges`] grows a layout: past the longest edge's share of the shortest, so a layout on one spot
/// still ends.
const MOST_ROOM: f64 = 10_000.0;

/// How far along the way to a spot a far node tries to go, nearest the spot first.
pub const TAIL_STEPS: [f64; 4] = [1.0, 0.75, 0.5, 0.25];

/// The tail fix: the far nodes [`pull_outliers`] would move are pulled in only as far as they go without a new
/// crossing, a box on another box or a node on an edge. Each tries spots on the way to the circle's edge (radially)
/// and to its neighbours' centre, and takes the one nearest the centre that passes; farthest first. The crossing
/// count never rises: only a moved node's own edges change, and a spot is kept only when they cross no more edges
/// than before. Each node's tries are paid from `budget` before they start; once it runs out the rest stay.
pub fn pull_tail(
    p: &mut [Point],
    edges: &[[u32; 2]],
    boxes: &Boxes,
    tuning: &Tuning,
    budget: &mut Budget,
) {
    let Some((centre, limit)) = outlier_circle(p, tuning) else {
        return;
    };
    let reach = |q: Point| math::hypot(q[0] - centre[0], q[1] - centre[1]);
    let mut far: Vec<usize> = (0..p.len()).filter(|&v| reach(p[v]) > limit).collect();
    let mut ends = vec![Vec::new(); p.len()];
    for &[a, b] in edges {
        ends[a as usize].push(b as usize);
        ends[b as usize].push(a as usize);
    }
    // Farthest first, the first of equals first; picked each round, as a sort would add a sort's code for a few nodes
    while let Some(next) =
        (0..far.len()).min_by(|&a, &b| reach(p[far[b]]).total_cmp(&reach(p[far[a]])))
    {
        let v = far.remove(next);
        let (at, own) = (p[v], &ends[v]);
        // Every spot checks each box and edge, and the node's own edges against every node and edge
        if !budget.spend(tail_checks(p.len(), edges.len(), own.len())) {
            return;
        }
        let before = tail_crossings(p, edges, own, v, at);
        let out = reach(at);
        let mut spots = vec![[
            centre[0] + (at[0] - centre[0]) * limit / out,
            centre[1] + (at[1] - centre[1]) * limit / out,
        ]];
        if !own.is_empty() {
            #[allow(clippy::cast_precision_loss, reason = "a node's degree")]
            let degree = own.len() as f64;
            spots.push([
                own.iter().map(|&u| p[u][0]).sum::<f64>() / degree,
                own.iter().map(|&u| p[u][1]).sum::<f64>() / degree,
            ]);
        }
        // The first spot nearest the centre that passes
        let mut best: Option<(Point, f64)> = None;
        for spot in spots {
            for t in TAIL_STEPS {
                let q = [at[0] + (spot[0] - at[0]) * t, at[1] + (spot[1] - at[1]) * t];
                let near = reach(q);
                if near < best.map_or(out, |(_, near)| near)
                    && tail_clear(p, edges, boxes, own, v, q)
                    && tail_crossings(p, edges, own, v, q) <= before
                {
                    best = Some((q, near));
                }
            }
        }
        if let Some((q, _)) = best {
            p[v] = q;
        }
    }
}

/// The checks one far node's tries in [`pull_tail`] take: two spots of [`TAIL_STEPS`] each, every node and edge
/// against the node and each of its `degree` edges.
pub fn tail_checks(nodes: usize, edges: usize, degree: usize) -> u64 {
    // In u64: the usize product overflows on wasm32 (20,000 nodes, 200,000 edges, a hub of degree 20,000)
    let wide = |x: usize| u64::try_from(x).unwrap_or(u64::MAX);
    wide(2 * TAIL_STEPS.len())
        .saturating_mul(wide(nodes).saturating_add(wide(edges)))
        .saturating_mul(wide(degree).saturating_add(1))
}

/// The crossings node `v`'s own edges (to `ends`) make with the others, with `v` at `q`.
fn tail_crossings(p: &[Point], edges: &[[u32; 2]], ends: &[usize], v: usize, q: Point) -> usize {
    let mut count = 0;
    for &u in ends {
        for &[from, to] in edges {
            let (from, to) = (from as usize, to as usize);
            if from != v && to != v && cross(q, p[u], p[from], p[to]) {
                count += 1;
            }
        }
    }
    count
}

/// Whether node `v` at `q` keeps its box off the others, off every edge not its own, and its own edges (to `ends`)
/// off every other node.
fn tail_clear(
    p: &[Point],
    edges: &[[u32; 2]],
    boxes: &Boxes,
    ends: &[usize],
    v: usize,
    q: Point,
) -> bool {
    let own = boxes.extent(v, q);
    for (u, &at) in p.iter().enumerate() {
        let other = boxes.extent(u, at);
        if u != v
            && own[0] < other[1]
            && other[0] < own[1]
            && own[2] < other[3]
            && other[2] < own[3]
        {
            return false;
        }
    }
    for &[from, to] in edges {
        let (from, to) = (from as usize, to as usize);
        if from != v
            && to != v
            && point_segment(q, p[from], p[to]) < boxes.radius[v] + boxes.clearance
        {
            return false;
        }
    }
    for &w in ends {
        for (u, &at) in p.iter().enumerate() {
            if u != v && u != w && point_segment(at, q, p[w]) < boxes.radius[u] + boxes.clearance {
                return false;
            }
        }
    }
    true
}

/// How far outside the main body's circle the other components are packed, in edge lengths.
pub const PACK_GAP: f64 = 1.0;

/// Packs the smaller components and isolated nodes in near the main body (design section 12), so a few far pieces
/// don't set a fit's scale: `parts` are the components, the main body first (as [`Graph::components`] gives them).
/// Each other part keeps its shape and its direction from the main body's centre, and comes in until its own circle
/// sits `gap` outside the circle that holds all but `tuning.outlier_share` of the main body; a part already closer stays.
pub fn pack_components(p: &mut [Point], parts: &[Vec<usize>], gap: f64, tuning: &Tuning) {
    let Some((main, rest)) = parts.split_first() else {
        return;
    };
    if rest.is_empty() || main.is_empty() {
        return;
    }
    let centre_of = |nodes: &[usize], p: &[Point]| {
        let count = nodes.len() as f64;
        nodes.iter().fold([0.0; 2], |sum, &v| {
            [sum[0] + p[v][0] / count, sum[1] + p[v][1] / count]
        })
    };
    let centre = centre_of(main, p);
    let mut reach: Vec<f64> = main
        .iter()
        .map(|&v| math::hypot(p[v][0] - centre[0], p[v][1] - centre[1]))
        .collect();
    reach.sort_by(f64::total_cmp);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small share of a node count"
    )]
    let cut = ((reach.len() as f64) * tuning.outlier_share).ceil() as usize;
    let radius = reach[reach.len() - 1 - cut.min(reach.len() - 1)];
    for part in rest {
        let at = centre_of(part, p);
        let own = part
            .iter()
            .map(|&v| math::hypot(p[v][0] - at[0], p[v][1] - at[1]))
            .fold(0.0, f64::max);
        let away = [at[0] - centre[0], at[1] - centre[1]];
        let distance = math::hypot(away[0], away[1]);
        let target = radius + gap + own;
        if distance <= target {
            continue;
        }
        // Past the target, so away from the centre: its direction is defined
        let keep = (target - distance) / distance;
        let shift = [away[0] * keep, away[1] * keep];
        for &v in part {
            p[v] = [p[v][0] + shift[0], p[v][1] + shift[1]];
        }
    }
}

/// The most a layout is stretched towards its frame's aspect, along one axis (and shrunk along the other): the default
/// of `Tuning::frame_stretch`.
pub const FRAME_STRETCH: f64 = 1.09;

/// Turns and stretches `p` to fill `frame` as drawn: its main axis (the principal component of the positions) along
/// the frame's long side, which changes no distance, angle or crossing; then a stretch towards the frame's aspect that
/// keeps the area, at most `tuning.frame_stretch` ([`FRAME_STRETCH`] unless set) along an axis, which keeps every
/// crossing.
pub fn fill_frame(p: &mut [Point], frame: [f64; 2], tuning: &Tuning) {
    let angle = frame_turn(p, frame);
    turn(p, angle, 1.0);
    stretch(p, frame, 1.0, tuning);
}

/// The centre (mean) of `p`, which holds at least one point.
fn centre_of(p: &[Point]) -> Point {
    let n = p.len() as f64;
    [
        p.iter().map(|q| q[0]).sum::<f64>() / n,
        p.iter().map(|q| q[1]).sum::<f64>() / n,
    ]
}

/// The angle [`fill_frame`] turns `p` by: its main axis onto the frame's long side (0 under two points). A run that
/// draws frames takes it once and keeps it, so its frames and its result turn alike: taken afresh, the axis of a
/// near-square layout swings by up to 90 degrees between frames.
pub fn frame_turn(p: &[Point], frame: [f64; 2]) -> f64 {
    if p.len() < 2 {
        return 0.0;
    }
    let centre = centre_of(p);
    let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
    for q in p {
        let (x, y) = (q[0] - centre[0], q[1] - centre[1]);
        xx += x * x;
        yy += y * y;
        xy += x * y;
    }
    // The main axis's angle, turned onto x (or y, for a frame taller than wide)
    let axis = 0.5 * math::atan2(2.0 * xy, xx - yy);
    if frame[0] >= frame[1] {
        -axis
    } else {
        std::f64::consts::FRAC_PI_2 - axis
    }
}

/// Turns `p` by `share` of `angle` about its centre, and moves the centre `share` of the way to the origin: at a share
/// of 1, the turn [`fill_frame`] makes, centred as it centres; below 1, a frame easing into it.
pub fn turn(p: &mut [Point], angle: f64, share: f64) {
    if p.len() < 2 {
        return;
    }
    let centre = centre_of(p);
    let (cos, sin) = (math::cos(angle * share), math::sin(angle * share));
    let keep = [centre[0] * (1.0 - share), centre[1] * (1.0 - share)];
    for q in p.iter_mut() {
        let (x, y) = (q[0] - centre[0], q[1] - centre[1]);
        *q = [x * cos - y * sin, x * sin + y * cos];
        // At a share of 1 nothing is added, so the result is the full turn's to the bit
        if share < 1.0 {
            *q = [q[0] + keep[0], q[1] + keep[1]];
        }
    }
}

/// Stretches `p` towards `frame`'s aspect about the origin, keeping the area, by `share` of [`fill_frame`]'s stretch
/// (at most `tuning.frame_stretch` along an axis). Returns the factor x was multiplied by (y was divided by it), 1 for none.
pub fn stretch(p: &mut [Point], frame: [f64; 2], share: f64, tuning: &Tuning) -> f64 {
    if p.len() < 2 {
        return 1.0;
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in p.iter() {
        for axis in 0..2 {
            lo[axis] = lo[axis].min(q[axis]);
            hi[axis] = hi[axis].max(q[axis]);
        }
    }
    let (width, height) = (hi[0] - lo[0], hi[1] - lo[1]);
    if !(width > 0.0 && height > 0.0) {
        return 1.0;
    }
    let full = ((frame[0] / frame[1]) / (width / height))
        .sqrt()
        .clamp(1.0 / tuning.frame_stretch, tuning.frame_stretch);
    let stretch = if share < 1.0 {
        1.0 + (full - 1.0) * share
    } else {
        full
    };
    for q in p.iter_mut() {
        *q = [q[0] * stretch, q[1] / stretch];
    }
    stretch
}

/// A grid over `rects` with cells their mean width or height, whichever is larger (at least 1).
pub(crate) fn grid_over(rects: &[Rect]) -> Grid {
    let n = rects.len().max(1) as f64;
    let cell = rects
        .iter()
        .map(|r| (r[1] - r[0]).max(r[3] - r[2]))
        .sum::<f64>()
        / n;
    Grid::new(rects, cell.max(1.0))
}

pub(crate) fn id(index: usize) -> u32 {
    u32::try_from(index).expect("indices come from a u32 node count")
}

/// One pass over the overlapping box pairs, in index order: a pair moves apart along the axis that needs the shorter
/// move, split between the two unless one is fixed. Returns the number of pairs moved. The grid finds the boxes that
/// meet `v`'s; after a move it is asked again, so the pairs are seen in the same order as checking every pair.
fn separate_boxes(p: &mut [Point], boxes: &Boxes, fixed: &[bool], budget: &mut Budget) -> u32 {
    let mut rects: Vec<Rect> = (0..p.len()).map(|v| boxes.extent(v, p[v])).collect();
    let mut grid = grid_over(&rects);
    let mut near = Vec::new();
    let mut moved = 0;
    for v in 0..p.len() {
        let mut from = v + 1;
        'scan: loop {
            if budget.ran_out() {
                return moved;
            }
            near.clear();
            let mut seen = 0;
            grid.visit(
                &rects[v],
                |u| rects[u as usize],
                |u| {
                    seen += 1;
                    if u as usize >= from {
                        near.push(u as usize);
                    }
                },
            );
            if !budget.spend(seen) {
                return moved;
            }
            near.sort_unstable();
            for &u in &near {
                if push_apart(p, boxes, fixed, v, u) {
                    moved += 1;
                    for w in [v, u] {
                        let rect = boxes.extent(w, p[w]);
                        grid.remove(id(w), &rects[w]);
                        grid.insert(id(w), &rect);
                        rects[w] = rect;
                    }
                    from = u + 1;
                    continue 'scan;
                }
            }
            break;
        }
    }
    moved
}

/// Moves the boxes of `v` and `u` apart if they overlap; returns whether they moved.
fn push_apart(p: &mut [Point], boxes: &Boxes, fixed: &[bool], v: usize, u: usize) -> bool {
    if fixed[v] && fixed[u] {
        return false;
    }
    let Some((axis, push)) = apart(boxes, [v, u], [p[v], p[u]]) else {
        return false;
    };
    let share_u = if fixed[v] {
        1.0
    } else if fixed[u] {
        0.0
    } else {
        0.5
    };
    p[u][axis] += push * share_u;
    p[v][axis] -= push * (1.0 - share_u);
    true
}

/// The shorter move, as an axis and how far along it, that takes the box of `u` at `pu` off the box of `v` at `pv`
/// with [`GAP`] to spare; `None` when they don't overlap.
pub(crate) fn apart(
    boxes: &Boxes,
    [v, u]: [usize; 2],
    [pv, pu]: [Point; 2],
) -> Option<(usize, f64)> {
    let [left_v, right_v, top_v, bottom_v] = boxes.extent(v, pv);
    let [left_u, right_u, top_u, bottom_u] = boxes.extent(u, pu);
    let across = right_v.min(right_u) - left_v.max(left_u);
    let down = (bottom_v - top_v + bottom_u - top_u) / 2.0 - (pu[1] - pv[1]).abs();
    if across <= 0.0 || down <= 0.0 {
        return None;
    }
    // Ties send u right or down, the same way every time
    let (axis, need, ahead) = if across <= down {
        (0, across, left_u + right_u >= left_v + right_v)
    } else {
        (1, down, pu[1] >= pv[1])
    };
    let need = need + GAP;
    Some((axis, if ahead { need } else { -need }))
}

/// One pass: every free node closer than its radius plus the edge clearance to an edge it doesn't touch is moved
/// straight away from the edge's nearest point to just past that distance. Returns the number of moves. The grid
/// finds the edges near the node, asked again after each move, in the order of checking every edge.
fn clear_edges(
    p: &mut [Point],
    edges: &[[u32; 2]],
    boxes: &Boxes,
    fixed: &[bool],
    escape: bool,
    budget: &mut Budget,
) -> u32 {
    let mut rects: Vec<Rect> = edges
        .iter()
        .map(|&[a, b]| segment_rect(p[a as usize], p[b as usize]))
        .collect();
    let mut grid = grid_over(&rects);
    let mut incident = vec![Vec::new(); p.len()];
    for (e, &[a, b]) in edges.iter().enumerate() {
        incident[a as usize].push(e);
        if a != b {
            incident[b as usize].push(e);
        }
    }
    let mut near = Vec::new();
    let mut moved = 0;
    for v in 0..p.len() {
        if fixed[v] {
            continue;
        }
        let clear = boxes.radius[v] + boxes.clearance;
        let mut from = 0;
        'scan: loop {
            if budget.ran_out() {
                return moved;
            }
            near.clear();
            let at = p[v];
            let mut seen = 0;
            grid.visit(
                &grow([at[0], at[0], at[1], at[1]], clear),
                |e| rects[e as usize],
                |e| {
                    seen += 1;
                    if e as usize >= from {
                        near.push(e as usize);
                    }
                },
            );
            if !budget.spend(seen) {
                return moved;
            }
            near.sort_unstable();
            if escape {
                // A node stuck between edges moves to the nearest spot clear of all of them, then on to the next node
                let stuck = near
                    .iter()
                    .any(|&e| off_target(p, edges[e], v, clear).is_some());
                if let Some(spot) = stuck
                    .then(|| escape_spot(p, edges, &grid, &rects, v, clear, budget))
                    .flatten()
                {
                    p[v] = spot;
                    moved += 1;
                    for &f in &incident[v] {
                        let [a, b] = edges[f];
                        let rect = segment_rect(p[a as usize], p[b as usize]);
                        grid.remove(id(f), &rects[f]);
                        grid.insert(id(f), &rect);
                        rects[f] = rect;
                    }
                }
                break;
            }
            for &e in &near {
                if off_edge(p, edges[e], v, clear) {
                    moved += 1;
                    for &f in &incident[v] {
                        let [a, b] = edges[f];
                        let rect = segment_rect(p[a as usize], p[b as usize]);
                        grid.remove(id(f), &rects[f]);
                        grid.insert(id(f), &rect);
                        rects[f] = rect;
                    }
                    from = e + 1;
                    continue 'scan;
                }
            }
            break;
        }
    }
    moved
}

/// Crossings per edge past which the nodes are left on the edges they lie on: at no scale is there room between so many
/// edges, and pushing nodes about only adds crossings. Of the test graphs up to 2,000 edges, those that could be
/// cleared have up to 4.3 an edge.
const TANGLED: u64 = 6;

/// Whether the edges cross too often for [`project`] to take the nodes off them; also where counting the crossings
/// takes more than `budget`.
pub fn tangled(p: &[Point], edges: &[[u32; 2]], budget: &mut Budget) -> bool {
    crossings(p, edges, budget).is_none_or(|count| u64::from(count) > TANGLED * edges.len() as u64)
}

/// Where node `v` goes to be just past `clear` from edge `a`-`b`, or `None` if it is clear already or touches it.
fn off_target(p: &[Point], [a, b]: [u32; 2], v: usize, clear: f64) -> Option<Point> {
    let (a, b) = (a as usize, b as usize);
    if a == v || b == v {
        return None;
    }
    let along = [p[b][0] - p[a][0], p[b][1] - p[a][1]];
    let length2 = along[0] * along[0] + along[1] * along[1];
    let share = if length2 == 0.0 {
        0.0
    } else {
        (((p[v][0] - p[a][0]) * along[0] + (p[v][1] - p[a][1]) * along[1]) / length2)
            .clamp(0.0, 1.0)
    };
    let near = [p[a][0] + share * along[0], p[a][1] + share * along[1]];
    let mut off = [p[v][0] - near[0], p[v][1] - near[1]];
    let mut distance = math::hypot(off[0], off[1]);
    if distance >= clear {
        return None;
    }
    if distance == 0.0 {
        // On the segment: off along its normal (straight down for a zero-length edge)
        off = if length2 == 0.0 {
            [0.0, 1.0]
        } else {
            [-along[1], along[0]]
        };
        distance = math::hypot(off[0], off[1]);
    }
    let reach = (clear + GAP) / distance;
    Some([near[0] + off[0] * reach, near[1] + off[1] * reach])
}

/// Moves node `v` off edge `a`-`b` if it is closer than `clear` and doesn't touch it; returns whether it moved.
fn off_edge(p: &mut [Point], edge: [u32; 2], v: usize, clear: f64) -> bool {
    match off_target(p, edge, v, clear) {
        Some(target) => {
            p[v] = target;
            true
        }
        None => false,
    }
}

/// For a cycling projection: the first spot for node `v`, on rings of 16 directions widening by half its clearance,
/// that is at least `clear` from every edge it doesn't touch, or `None` within eight rings or past the budget.
fn escape_spot(
    p: &[Point],
    edges: &[[u32; 2]],
    grid: &Grid,
    rects: &[Rect],
    v: usize,
    clear: f64,
    budget: &mut Budget,
) -> Option<Point> {
    let step = f64::midpoint(clear, GAP);
    let turns: [Point; 16] = std::array::from_fn(|turn| {
        let angle = turn as f64 * std::f64::consts::PI / 8.0;
        [math::cos(angle), math::sin(angle)]
    });
    for ring in 1..=8_u32 {
        let radius = step * f64::from(ring);
        for [cos, sin] in turns {
            let spot = [p[v][0] + radius * cos, p[v][1] + radius * sin];
            let (mut free, mut seen) = (true, 0);
            grid.visit(
                &grow([spot[0], spot[0], spot[1], spot[1]], clear),
                |e| rects[e as usize],
                |e| {
                    seen += 1;
                    let [a, b] = edges[e as usize].map(|x| x as usize);
                    if free && a != v && b != v && point_segment(spot, p[a], p[b]) < clear {
                        free = false;
                    }
                },
            );
            if !budget.spend(seen) {
                return None;
            }
            if free {
                return Some(spot);
            }
        }
    }
    None
}

/// Free nodes whose gauge against the shape of this area is above 1 moved onto the outline, towards the centre.
fn into_shape(p: &mut [Point], shape: Shape, area: f64, fixed: &[bool]) -> u32 {
    let n = p.len() as f64;
    let centre = [
        p.iter().map(|q| q[0]).sum::<f64>() / n,
        p.iter().map(|q| q[1]).sum::<f64>() / n,
    ];
    let scale = area.sqrt();
    let mut pushed = 0;
    for (q, &stay) in p.iter_mut().zip(fixed) {
        let gauge = shape.gauge(q[0] - centre[0], q[1] - centre[1]) / scale;
        if gauge > 1.0 && !stay {
            *q = [
                centre[0] + (q[0] - centre[0]) / gauge,
                centre[1] + (q[1] - centre[1]) / gauge,
            ];
            pushed += 1;
        }
    }
    pushed
}
/// The goals a measured layout still misses: overlaps and nodes on edges (requirement 1), edges through captions, and
/// `outside` nodes beyond the shape.
pub fn missed(m: &Measures, outside: u32) -> Vec<MissedGoal> {
    [
        (Goal::NodeOverlap, m.node_overlaps),
        (Goal::NodeEdge, m.node_edge),
        (Goal::Caption, m.caption),
        (Goal::Shape, outside),
    ]
    .into_iter()
    .filter(|&(_, count)| count > 0)
    .map(|(goal, count)| MissedGoal { goal, count })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::GraphInput;
    use crate::measure::{crossings, hard_overlaps};

    #[test]
    fn tail_checks_saturate_instead_of_overflowing() {
        assert_eq!(tail_checks(1, 2, 3), 8 * 3 * 4);
        // 8 * 220,000 * 20,001 is past u32, the usize of wasm32
        assert_eq!(tail_checks(20_000, 200_000, 20_000), 8 * 220_000 * 20_001);
        assert_eq!(tail_checks(usize::MAX, usize::MAX, usize::MAX), u64::MAX);
    }

    /// The passes as they were before the grid: every pair checked. The reference the grid must equal.
    mod reference {
        use super::super::*;

        /// One pass over the overlapping box pairs, in index order: a pair moves apart along the axis that needs the shorter
        /// move, split between the two unless one is fixed. Returns the number of pairs moved.
        pub fn separate_boxes(p: &mut [Point], boxes: &Boxes, fixed: &[bool]) -> u32 {
            let mut moved = 0;
            for v in 0..p.len() {
                for u in v + 1..p.len() {
                    if fixed[v] && fixed[u] {
                        continue;
                    }
                    let [left_v, right_v, top_v, bottom_v] = boxes.extent(v, p[v]);
                    let [left_u, right_u, top_u, bottom_u] = boxes.extent(u, p[u]);
                    let across = right_v.min(right_u) - left_v.max(left_u);
                    let down =
                        (bottom_v - top_v + bottom_u - top_u) / 2.0 - (p[u][1] - p[v][1]).abs();
                    if across <= 0.0 || down <= 0.0 {
                        continue;
                    }
                    // Ties send u right or down, the same way every time
                    let (axis, need, side) = if across <= down {
                        (
                            0,
                            across + GAP,
                            if left_u + right_u >= left_v + right_v {
                                1.0
                            } else {
                                -1.0
                            },
                        )
                    } else {
                        (1, down + GAP, if p[u][1] >= p[v][1] { 1.0 } else { -1.0 })
                    };
                    let share_u = if fixed[v] {
                        1.0
                    } else if fixed[u] {
                        0.0
                    } else {
                        0.5
                    };
                    p[u][axis] += side * need * share_u;
                    p[v][axis] -= side * need * (1.0 - share_u);
                    moved += 1;
                }
            }
            moved
        }

        /// One pass: every free node closer than its radius plus the edge clearance to an edge it doesn't touch is moved
        /// straight away from the edge's nearest point to just past that distance. Returns the number of moves.
        pub fn clear_edges(
            p: &mut [Point],
            edges: &[[u32; 2]],
            boxes: &Boxes,
            fixed: &[bool],
        ) -> u32 {
            let mut moved = 0;
            for v in 0..p.len() {
                if fixed[v] {
                    continue;
                }
                let clear = boxes.radius[v] + crate::measure::EDGE_CLEARANCE;
                for &[a, b] in edges {
                    let (a, b) = (a as usize, b as usize);
                    if a == v || b == v {
                        continue;
                    }
                    let along = [p[b][0] - p[a][0], p[b][1] - p[a][1]];
                    let length2 = along[0] * along[0] + along[1] * along[1];
                    let t = if length2 == 0.0 {
                        0.0
                    } else {
                        (((p[v][0] - p[a][0]) * along[0] + (p[v][1] - p[a][1]) * along[1])
                            / length2)
                            .clamp(0.0, 1.0)
                    };
                    let near = [p[a][0] + t * along[0], p[a][1] + t * along[1]];
                    let mut off = [p[v][0] - near[0], p[v][1] - near[1]];
                    let mut distance = math::hypot(off[0], off[1]);
                    if distance >= clear {
                        continue;
                    }
                    if distance == 0.0 {
                        // On the segment: off along its normal (straight down for a zero-length edge)
                        off = if length2 == 0.0 {
                            [0.0, 1.0]
                        } else {
                            [-along[1], along[0]]
                        };
                        distance = math::hypot(off[0], off[1]);
                    }
                    let reach = (clear + GAP) / distance;
                    p[v] = [near[0] + off[0] * reach, near[1] + off[1] * reach];
                    moved += 1;
                }
            }
            moved
        }
    }

    fn crowded(seed: u64, n: u32, m: usize, side: f64) -> (Vec<Point>, Graph, Boxes, Vec<bool>) {
        let mut rng = crate::rng::Rng::new(seed);
        let edges = (0..m)
            .map(|_| {
                [rng.below(n as usize), rng.below(n as usize)]
                    .map(|x| u32::try_from(x).expect("below n"))
            })
            .collect();
        #[allow(
            clippy::cast_possible_truncation,
            reason = "test captions are small widths"
        )]
        let caption = (0..n)
            .map(|_| {
                let w = rng.next_f64();
                [if w < 0.3 { 0.0 } else { (w * 120.0) as f32 }, 12.0]
            })
            .collect();
        let input = GraphInput {
            caption: Some(caption),
            ..GraphInput::new(n, edges)
        };
        let p = (0..n)
            .map(|_| [rng.next_f64() * side, rng.next_f64() * side])
            .collect();
        let fixed = (0..n).map(|_| rng.next_f64() < 0.1).collect();
        (
            p,
            Graph::new(&input),
            Boxes::new(&input, &crate::options::Tuning::DEFAULT),
            fixed,
        )
    }

    #[test]
    fn far_components_are_packed_just_outside_the_main_body() {
        // A main body of 40 nodes on a circle of radius 10 around (100, 0), an isolated node far out on the diagonal,
        // and a pair already close to the body
        let mut p: Vec<Point> = (0..40)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 40.0;
                [100.0 + 10.0 * math::cos(a), 10.0 * math::sin(a)]
            })
            .collect();
        // The pair's centre is 12 out, inside its target of 10 + 2 + 0.5
        p.extend([[1100.0, 1000.0], [100.0, 11.5], [100.0, 12.5]]);
        let parts = vec![(0..40).collect::<Vec<_>>(), vec![40], vec![41, 42]];
        let body = p[..40].to_vec();
        let pair = [p[41], p[42]];
        pack_components(&mut p, &parts, 2.0, &crate::options::Tuning::DEFAULT);
        assert_eq!(&p[..40], &body[..], "the main body stays");
        assert_eq!([p[41], p[42]], pair, "a part already close stays");
        // The isolated node keeps its direction and ends 10 + 2 from the body's centre
        let [x, y] = [p[40][0] - 100.0, p[40][1]];
        assert!((x - y).abs() < 1e-9, "direction kept: {x}, {y}");
        assert!(
            (math::hypot(x, y) - 12.0).abs() < 1e-9,
            "{}",
            math::hypot(x, y)
        );
    }

    #[test]
    fn the_outlier_pull_moves_a_far_node_straight_in() {
        // 96 nodes on a unit circle, symmetric on both axes, two at its centre (so the medians are exactly 0), and one
        // far out on the diagonal, where a clamp per axis would put it on a corner
        let mut p: Vec<Point> = (0..96)
            .map(|i| {
                let a = std::f64::consts::TAU * (f64::from(i) + 0.5) / 96.0;
                [math::cos(a), math::sin(a)]
            })
            .collect();
        p.extend([[0.0, 0.0], [0.0, 0.0], [30.0, 30.0]]);
        let inside = p[..98].to_vec();
        pull_outliers(&mut p, &crate::options::Tuning::DEFAULT);
        assert_eq!(&p[..98], &inside[..], "nodes inside the circle stay");
        let [x, y] = p[98];
        assert!((x - y).abs() < 1e-12, "the direction is kept: {x}, {y}");
        assert!(math::hypot(x, y) <= 1.0 + OUTLIER_MARGIN + 1e-9, "{x}, {y}");
    }

    #[test]
    fn the_tail_pull_stops_short_of_a_new_crossing() {
        // 34 nodes on the left half of a ring, an edge across x = 60, and a far node whose one edge goes to the ring's
        // bottom: pulled straight in, that edge would cross the one at x = 60, so it stops on the way to its neighbour
        let mut p: Vec<Point> = (0..34)
            .map(|i| {
                let a = (100.0 + 160.0 * f64::from(i) / 33.0).to_radians();
                [100.0 * math::cos(a), 100.0 * math::sin(a)]
            })
            .collect();
        p.extend([[60.0, -70.0], [60.0, -20.0], [0.0, -100.0], [1000.0, 0.0]]);
        let edges = [[34, 35], [36, 37]];
        let boxes = Boxes::new(
            &GraphInput::new(38, edges.to_vec()),
            &crate::options::Tuning::DEFAULT,
        );
        let count = |p: &[Point]| crossings(p, &edges, &mut Budget::new(u64::MAX)).unwrap();
        assert_eq!(count(&p), 0);
        let before = p.clone();
        let mut held = p.clone();
        pull_tail(
            &mut held,
            &edges,
            &boxes,
            &crate::options::Tuning::DEFAULT,
            &mut Budget::new(0),
        );
        assert_eq!(held, before, "no budget, no move");
        pull_tail(
            &mut p,
            &edges,
            &boxes,
            &crate::options::Tuning::DEFAULT,
            &mut Budget::unlimited(),
        );
        assert_eq!(&p[..37], &before[..37], "only the far node moves");
        assert!(p[37][0] < 500.0, "pulled in: {:?}", p[37]);
        assert_eq!(count(&p), 0, "no new crossing: {:?}", p[37]);
    }

    #[test]
    fn a_projection_stops_when_its_budget_runs_out_the_same_way_every_time() {
        let (start, graph, boxes, _) = crowded(5, 150, 260, 120.0);
        let free = vec![false; start.len()];
        let mut budget = Budget::new(10_000);
        let mut p = start.clone();
        let done = project(&mut p, &graph, &boxes, None, &free, &mut budget);
        assert!(budget.ran_out());
        assert!(done.passes < MAX_PASSES, "{}", done.passes);
        let mut again = start;
        project(
            &mut again,
            &graph,
            &boxes,
            None,
            &free,
            &mut Budget::new(10_000),
        );
        assert_eq!(p, again);
    }

    #[test]
    fn a_projection_that_goes_round_in_circles_gets_out_soon() {
        // Nodes wedged between edges: moving them off one edge at a time puts them back on another
        for seed in [1, 2, 4, 5, 6, 8] {
            let (mut p, graph, boxes, _) = crowded(seed, 30, 40, 500.0);
            let free = vec![false; p.len()];
            let mut budget = Budget::unlimited();
            let done = project(&mut p, &graph, &boxes, None, &free, &mut budget);
            let left = hard_overlaps(&p, &graph, &boxes, &mut Budget::unlimited());
            assert!(done.passes <= 15, "seed {seed}: {} passes", done.passes);
            assert_eq!(left, 0, "seed {seed}");
        }
    }

    #[test]
    fn the_search_for_a_free_spot_is_paid_for() {
        // So many edges that most nodes are wedged and few spots are free
        let (start, graph, boxes, _) = crowded(5, 60, 200, 200.0);
        let spent = |escape: bool| {
            let mut budget = Budget::new(u64::MAX);
            let free = vec![false; start.len()];
            let mut p = start.clone();
            clear_edges(&mut p, &graph.edges(), &boxes, &free, escape, &mut budget);
            u64::MAX - budget.left()
        };
        // Without the search a pass asks for the edges near each node once, so checks at most every edge for each
        assert!(spent(true) > 60 * 200, "{}", spent(true));
    }

    #[test]
    fn only_a_drawing_full_of_crossings_is_tangled() {
        let ask = |n: u32| {
            let all: Vec<[u32; 2]> = (0..n).flat_map(|a| (0..a).map(move |b| [b, a])).collect();
            let p: Vec<Point> = (0..n)
                .map(|v| {
                    let turn = std::f64::consts::TAU * f64::from(v) / f64::from(n);
                    [500.0 * math::cos(turn), 500.0 * math::sin(turn)]
                })
                .collect();
            tangled(&p, &all, &mut Budget::unlimited())
        };
        // Every node joined to every other, on a circle: 210 crossings on 45 edges, 1,001 on 91
        assert!(!ask(10));
        assert!(ask(14));
    }

    #[test]
    fn the_passes_equal_checking_every_pair() {
        for (seed, side) in [(1, 300.0), (2, 1200.0), (3, 80.0)] {
            let (start, graph, boxes, fixed) = crowded(seed, 120, 200, side);
            let edges = graph.edges();
            let (mut grid, mut all) = (start.clone(), start);
            for pass in 0..30 {
                let moved = (
                    separate_boxes(&mut grid, &boxes, &fixed, &mut Budget::unlimited()),
                    reference::separate_boxes(&mut all, &boxes, &fixed),
                );
                assert_eq!(moved.0, moved.1, "boxes moved, pass {pass}");
                assert_eq!(grid, all, "positions after the boxes, pass {pass}");
                let moved = (
                    clear_edges(
                        &mut grid,
                        &edges,
                        &boxes,
                        &fixed,
                        false,
                        &mut Budget::unlimited(),
                    ),
                    reference::clear_edges(&mut all, &edges, &boxes, &fixed),
                );
                assert_eq!(moved.0, moved.1, "nodes moved off edges, pass {pass}");
                assert_eq!(grid, all, "positions after the edges, pass {pass}");
            }
        }
    }

    #[test]
    fn projection_clears_an_overlap_and_a_node_on_an_edge() {
        let input = GraphInput::new(4, vec![[0, 1]]);
        let (graph, boxes) = (
            Graph::new(&input),
            Boxes::new(&input, &crate::options::Tuning::DEFAULT),
        );
        // node 2 on edge 0-1, node 3 on top of node 2
        let mut p = [[0.0, 0.0], [200.0, 0.0], [100.0, 0.0], [102.0, 1.0]];
        project(
            &mut p,
            &graph,
            &boxes,
            None,
            &[false; 4],
            &mut Budget::unlimited(),
        );
        assert_eq!(
            hard_overlaps(&p, &graph, &boxes, &mut Budget::unlimited()),
            0
        );
    }

    /// The positions as drawn after a fit to `frame`, so they can be measured with boxes in pixels.
    fn drawn(p: &[Point], frame: [f64; 2]) -> Vec<Point> {
        let scale = fit_scale(p, frame);
        p.iter().map(|q| [q[0] * scale, q[1] * scale]).collect()
    }

    #[test]
    fn a_frame_projection_clears_the_box_overlaps_as_drawn() {
        // Crowded once fitted to a 400 by 300 frame; few edges, as a layout has (random long edges cut through everything)
        let (start, graph, _, _) = crowded(8, 60, 15, 1_000.0);
        let input = GraphInput {
            size: Some(vec![9.0; 60]),
            ..GraphInput::new(60, graph.edges())
        };
        let (graph, pixels) = (
            Graph::new(&input),
            Boxes::new(&input, &crate::options::Tuning::DEFAULT),
        );
        let frame = [400.0, 300.0];
        let free = vec![false; 60];
        let before = hard_overlaps(
            &drawn(&start, frame),
            &graph,
            &pixels,
            &mut Budget::unlimited(),
        );
        assert!(before > 0, "the start must overlap as drawn");
        let mut p = start;
        project_in_frame(
            &mut p,
            &pixels,
            frame,
            &free,
            f64::INFINITY,
            &mut Budget::unlimited(),
        );
        let edgeless = Graph::new(&GraphInput::new(60, Vec::new()));
        assert_eq!(
            hard_overlaps(
                &drawn(&p, frame),
                &edgeless,
                &pixels,
                &mut Budget::unlimited()
            ),
            0
        );
    }

    #[test]
    fn fixed_nodes_never_move() {
        let input = GraphInput::new(3, vec![]);
        let (graph, boxes) = (
            Graph::new(&input),
            Boxes::new(&input, &crate::options::Tuning::DEFAULT),
        );
        let mut p = [[0.0, 0.0], [2.0, 0.0], [5000.0, 0.0]];
        project(
            &mut p,
            &graph,
            &boxes,
            Some((Shape::Circle, 1e6)),
            &[true, true, false],
            &mut Budget::unlimited(),
        );
        assert_eq!(&p[..2], &[[0.0, 0.0], [2.0, 0.0]]);
    }

    #[test]
    fn parallel_edges_and_loops_are_not_crossings() {
        let input = GraphInput::new(3, vec![[0, 1], [1, 0], [2, 2], [1, 2]]);
        let (graph, boxes) = (
            Graph::new(&input),
            Boxes::new(&input, &crate::options::Tuning::DEFAULT),
        );
        let p = [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]];
        let _ = boxes;
        assert_eq!(
            crossings(&p, &graph.edges(), &mut Budget::unlimited()),
            Some(0)
        );
    }

    #[test]
    fn missed_lists_only_goals_with_violations() {
        let m = Measures {
            node_overlaps: 2,
            caption: 5,
            ..Measures::default()
        };
        let goals: Vec<Goal> = missed(&m, 0).iter().map(|g| g.goal).collect();
        assert_eq!(goals, vec![Goal::NodeOverlap, Goal::Caption]);
    }
}
