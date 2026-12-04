//! `kosmeo` in 3D, after the lab's `space3d`: the front view is the 2D drawing, and depth separates its crossings.
//! Two stages. Facing: the 2D drawing to face, the host's (`start: Given`, two floats per node), else `kosmeo`'s own
//! below [`FACE_BELOW`] nodes and `classic`'s from there up, stepped like any run. Depth: the nodes keep the drawing's
//! x and y (the lab's anchor at full weight: a free x and y gave the front view up to 7 times the drawing's
//! crossings) and take their depth from 3D Pivot MDS turned to face it, then epochs of stress SGD on depth alone
//! (Zheng, Pawar and Goodman's schedule) over the energy's pairs, each epoch ending with a push apart in depth at the
//! drawing's crossings, a pass of node clearance and a pull of the important nodes to the middle. Hop units
//! throughout, drawn at the edge length.

use std::cell::OnceCell;

use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::geometry::Point;
use kosmeo_core::measure3::{self, Point3};
use kosmeo_core::pairs::Pairs;
use kosmeo_core::project::missed;
use kosmeo_core::rng::Rng;
use kosmeo_core::{
    BudgetUse, Chosen, Dimensions, Engine, Graph, GraphInput, LayoutError, LayoutOptions,
    LayoutResult, Measures, Preset, Progress, Result, Start, Step, math,
};
use kosmeo_multilevel::run::{Space as Spheres, separate_spheres};

use crate::FACE_BELOW;
use crate::start::pivot_mds::pivot_mds3;

/// The epochs of stress SGD.
const EPOCHS: u32 = 30;
/// The SGD step at the first epoch and at the last, falling geometrically between: from a start that is already a
/// drawing, a full correction of neighbours, not of every pair.
const ETA: [f64; 2] = [1.0, 0.01];
/// How far apart in depth, in hops, the two edges of a front-view crossing are pushed at the crossing.
const DEPTH: f64 = 0.6;
/// The share of the missing depth one push closes.
const DEPTH_RATE: f64 = 0.5;
/// Node centres at least twice this apart in hops (the lab's 0.4), or their spheres' radii when larger.
const CLEARANCE: f64 = 0.2;
/// Per epoch, the share of its way to the middle a node goes, times its importance.
const CENTRE: f64 = 0.1;
/// The facing stage's share of the progress, by what draws it: `kosmeo`'s run takes over 95 % of the time at 100 to
/// 200 nodes, `classic`'s about half at 500 to 1,000.
const FACE_SHARE: [f64; 2] = [0.95, 0.5];

/// Starts `kosmeo` in 3D on `input`.
///
/// # Errors
///
/// [`LayoutError::LengthMismatch`] for a given start of other than two floats per node; as the facing run's create.
pub(crate) fn create(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>> {
    let graph = Graph::new(input);
    let n = graph.node_count();
    let (face, faced, reason, share) = match &options.start {
        Start::Given(flat) => {
            if flat.len() != 2 * n {
                return Err(LayoutError::LengthMismatch {
                    what: "start",
                    per: "coordinate, two per node, the 2D drawing to face",
                    expected: 2 * n,
                    got: flat.len(),
                });
            }
            (Face::Done(widen(flat)), "given", None, 0.0)
        }
        _ => {
            let plane = LayoutOptions {
                dimensions: Dimensions::Two,
                measures: Some(false),
                ..options.clone()
            };
            if input.node_count < FACE_BELOW {
                let run = crate::create(input, &plane)?;
                (Face::Run(run), "kosmeo", Some("size"), FACE_SHARE[0])
            } else {
                let classic = LayoutOptions {
                    seed: options.seed,
                    measures: Some(false),
                    ..LayoutOptions::preset(Preset::Classic)
                };
                let run = kosmeo_multilevel::create(input, &classic)?;
                (Face::Run(run), "classic", Some("size"), FACE_SHARE[1])
            }
        }
    };
    let pairs = Pairs::exact_below(&graph, options.exact_below as usize);
    let mut list = Vec::new();
    for v in 0..n {
        pairs.each(&graph, v, |u, hop| {
            if u < v {
                list.push((index(u), index(v), f64::from(hop)));
            }
        });
    }
    let length = f64::from(options.edge_length);
    let radius = Boxes::new(input).radius;
    let mut space = Spaced {
        clear: radius
            .iter()
            .map(|r| (r / length.max(1e-9)).max(CLEARANCE))
            .collect(),
        edges: graph.edges(),
        importance: crate::prepared::importance(&graph, input.edges.len()),
        block: list.len().div_ceil(n.max(1)).max(1),
        list,
        graph,
        pairs,
        radius,
        face,
        faced,
        reason,
        share,
        x: Vec::new(),
        front: Vec::new(),
        crossings: Vec::new(),
        at: 0,
        epoch: 0,
        units: 0,
        rng: Rng::new(options.seed),
        length,
        result_budget: options.result_budget,
        measures: options.measures.unwrap_or(true),
        stopped: None,
        flat: OnceCell::new(),
    };
    match &space.face {
        Face::Done(drawing) => {
            let drawing = drawing.clone();
            space.begin(&drawing);
        }
        // A trivial graph's drawing is done at create, and so is the run
        Face::Run(run) if run.progress().fraction >= 1.0 => space.faced_now(),
        Face::Run(_) => {}
    }
    Ok(Box::new(space))
}

fn index(v: usize) -> u32 {
    u32::try_from(v).expect("node indices come from a u32 node count")
}

fn widen(flat: &[f32]) -> Vec<Point> {
    flat.as_chunks::<2>()
        .0
        .iter()
        .map(|q| [f64::from(q[0]), f64::from(q[1])])
        .collect()
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "positions are reported in f32; layouts stay far inside its range"
)]
fn narrow(x: f64) -> f32 {
    x as f32
}

/// The facing stage: a 2D run in progress, or the drawing faced once it is done (or given).
enum Face {
    Run(Box<dyn Engine>),
    Done(Vec<Point>),
}

/// A `kosmeo` 3D run.
struct Spaced {
    graph: Graph,
    edges: Vec<[u32; 2]>,
    pairs: Pairs,
    /// Every pair SGD compares, `(u, v, hops)`, shuffled each epoch.
    list: Vec<(u32, u32, f64)>,
    /// The pairs one step compares: about one node's worth, so an epoch is about a step per node.
    block: usize,
    radius: Vec<f64>,
    /// Per node, the clearance radius in hops.
    clear: Vec<f64>,
    /// Per node, PageRank over the top node's, to the fourth: the pull to the middle.
    importance: Vec<f64>,
    face: Face,
    faced: &'static str,
    reason: Option<&'static str>,
    /// The facing stage's share of the progress.
    share: f64,
    /// The positions in hops; empty while facing.
    x: Vec<Point3>,
    /// The faced drawing in hops, centred on the origin.
    front: Vec<Point>,
    /// The drawing's crossings: the four ends and where along each edge they cross.
    crossings: Vec<([usize; 4], [f64; 2])>,
    /// The next pair of this epoch.
    at: usize,
    epoch: u32,
    /// The spacing steps run.
    units: u32,
    rng: Rng,
    length: f64,
    result_budget: u64,
    measures: bool,
    stopped: Option<f32>,
    flat: OnceCell<Vec<f32>>,
}

/// The mean of `p`, the origin for none.
fn mean<const D: usize>(p: &[[f64; D]]) -> [f64; D] {
    let size = p.len().max(1) as f64;
    std::array::from_fn(|axis| p.iter().map(|q| q[axis]).sum::<f64>() / size)
}

/// `drawing` in hops: centred on its mean and divided by its mean edge length (1 without edges or length).
fn in_hops(drawing: &[Point], edges: &[[u32; 2]]) -> Vec<Point> {
    let total: f64 = edges
        .iter()
        .map(|&[a, b]| {
            let (p, q) = (drawing[a as usize], drawing[b as usize]);
            math::hypot(p[0] - q[0], p[1] - q[1])
        })
        .sum();
    let unit = if total > 0.0 {
        total / edges.len() as f64
    } else {
        1.0
    };
    let c = mean(drawing);
    drawing
        .iter()
        .map(|q| [(q[0] - c[0]) / unit, (q[1] - c[1]) / unit])
        .collect()
}

fn cross(a: &Point3, b: &Point3) -> Point3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(v: &Point3) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// The rotation (or reflection) that turns the centred `shape` to face the centred `front` best, as `shape turn`
/// (orthogonal Procrustes on x and y): `U Vᵀ` from the SVD of `shapeᵀ [front, 0]`, through the eigenvectors of its
/// square.
fn facing(shape: &[Point3], front: &[Point]) -> [[f64; 3]; 3] {
    let mut product = [[0.0; 3]; 3];
    for (q, f) in shape.iter().zip(front) {
        for i in 0..3 {
            product[i][0] += q[i] * f[0];
            product[i][1] += q[i] * f[1];
        }
    }
    let square: [[f64; 3]; 3] = std::array::from_fn(|i| {
        std::array::from_fn(|j| (0..3).map(|k| product[k][i] * product[k][j]).sum())
    });
    let (values, vectors) = measure3::eigen(square);
    // Largest first, without a sort (a sort's code costs the WASM module more than these lines)
    let top = usize::from(values[0] < values[1]);
    let top = if values[2] > values[top] { 2 } else { top };
    let (second, third) = ((top + 1) % 3, (top + 2) % 3);
    let order = if values[second] >= values[third] {
        [top, second, third]
    } else {
        [top, third, second]
    };
    let right: [Point3; 3] = order.map(|k| std::array::from_fn(|i| vectors[i][k]));
    let image = |k: usize| -> Option<Point3> {
        let u: Point3 = std::array::from_fn(|i| (0..3).map(|j| product[i][j] * right[k][j]).sum());
        let size = norm(&u);
        (size > 1e-9 * (1.0 + values[order[0]].abs().sqrt())).then(|| u.map(|x| x / size))
    };
    let Some(u0) = image(0) else {
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    };
    let u1 = image(1).unwrap_or_else(|| {
        // A line faces a line: any direction square to it serves
        let axis = if u0[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let w = cross(&u0, &axis);
        w.map(|x| x / norm(&w))
    });
    let left = [u0, u1, cross(&u0, &u1)];
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| left[k][i] * right[k][j]).sum()))
}

impl Spaced {
    /// The spacing start from the faced `drawing`: per component, 3D Pivot MDS turned to face it, its depth kept
    /// under the drawing's x and y.
    fn begin(&mut self, drawing: &[Point]) {
        self.front = in_hops(drawing, &self.edges);
        let mds = pivot_mds3(&self.graph);
        let mut x = vec![[0.0; 3]; self.front.len()];
        for nodes in self.graph.components() {
            let part: Vec<Point3> = nodes.iter().map(|&v| mds[v]).collect();
            let front: Vec<Point> = nodes.iter().map(|&v| self.front[v]).collect();
            let c = mean(&front);
            let centred: Vec<Point> = front.iter().map(|f| [f[0] - c[0], f[1] - c[1]]).collect();
            let r = facing(&part, &centred);
            for (&v, q) in nodes.iter().zip(&part) {
                let depth = (0..3).map(|i| q[i] * r[i][2]).sum();
                x[v] = [self.front[v][0], self.front[v][1], depth];
            }
        }
        self.x = x;
        self.recount();
        if self.edges.is_empty() {
            // Nothing to give depth to: no pairs, no crossings
            self.epoch = EPOCHS;
        }
    }

    /// The drawing's crossings, found once: x and y don't move.
    fn recount(&mut self) {
        let mut found = Vec::new();
        measure3::view_crossings(
            &self.x,
            &self.edges,
            &mut Budget::new(self.result_budget),
            &mut |e, f, along, _| {
                found.push(([e[0], e[1], f[0], f[1]].map(|v| v as usize), along));
            },
        );
        self.crossings = found;
    }

    fn units_per_epoch(&self) -> u32 {
        u32::try_from(self.list.len().div_ceil(self.block).max(1)).unwrap_or(u32::MAX)
    }

    fn planned(&self) -> u32 {
        self.units_per_epoch().saturating_mul(EPOCHS)
    }

    fn spaced(&self) -> bool {
        self.epoch >= EPOCHS || self.stopped.is_some()
    }

    /// One step of spacing: a block of pairs, and the epoch's end when the block ends it.
    fn unit(&mut self) {
        let eta = ETA[0]
            * math::powf(
                ETA[1] / ETA[0],
                f64::from(self.epoch) / f64::from(EPOCHS - 1),
            );
        let end = (self.at + self.block).min(self.list.len());
        for k in self.at..end {
            let (i, j, d) = self.list[k];
            let (i, j) = (i as usize, j as usize);
            let mu = (eta / (d * d)).min(1.0);
            let mut delta: Point3 = std::array::from_fn(|axis| self.x[i][axis] - self.x[j][axis]);
            let size = norm(&delta);
            let shift = if size < 1e-9 {
                // On one spot: apart in depth
                delta = [0.0, 0.0, 1.0];
                -mu * d / 2.0
            } else {
                mu * (size - d) / 2.0 / size
            };
            self.x[i][2] -= shift * delta[2];
            self.x[j][2] += shift * delta[2];
        }
        self.at = end;
        self.units += 1;
        if self.at >= self.list.len() {
            self.end_epoch();
        }
    }

    /// The epoch's end: depth at the drawing's crossings, clearance, the pull to the middle, the next order.
    fn end_epoch(&mut self) {
        for &(ends, [s, t]) in &self.crossings {
            let coef = [1.0 - s, s, t - 1.0, -t];
            let dz: f64 = (0..4).map(|k| coef[k] * self.x[ends[k]][2]).sum();
            if dz.abs() >= DEPTH {
                continue;
            }
            let want = if dz >= 0.0 { DEPTH } else { -DEPTH };
            let square: f64 = coef.iter().map(|c| c * c).sum();
            let push = DEPTH_RATE * (want - dz) / square;
            for k in 0..4 {
                self.x[ends[k]][2] += push * coef[k];
            }
        }
        let fixed = vec![false; self.x.len()];
        separate_spheres(
            &mut self.x,
            &self.clear,
            &fixed,
            Spheres {
                sphere_passes: 1,
                ..Spheres::default()
            },
            &mut Budget::new(self.result_budget),
        );
        // The clearance moves x and y too; they go back to the drawing's
        let middle = mean(&self.x)[2];
        for ((q, f), &weight) in self.x.iter_mut().zip(&self.front).zip(&self.importance) {
            *q = [f[0], f[1], q[2] - CENTRE * weight * (q[2] - middle)];
        }
        self.epoch += 1;
        self.at = 0;
        for k in (1..self.list.len()).rev() {
            self.list.swap(k, self.rng.below(k + 1));
        }
    }

    /// The positions drawn: in hops times the edge length, centred on the origin, the spheres pushed apart once the
    /// run is done (so its last frame is its result). While facing, the 2D run's frame in the plane z = 0, in the
    /// same units.
    fn drawn(&self) -> Vec<Point3> {
        if let Face::Run(run) = &self.face
            && self.x.is_empty()
        {
            return in_hops(&widen(run.positions()), &self.edges)
                .iter()
                .map(|q| [q[0] * self.length, q[1] * self.length, 0.0])
                .collect();
        }
        let c = mean(&self.x);
        let mut p: Vec<Point3> = self
            .x
            .iter()
            .map(|q| std::array::from_fn(|axis| (q[axis] - c[axis]) * self.length))
            .collect();
        if self.spaced() {
            separate_spheres(
                &mut p,
                &self.radius,
                &vec![false; self.x.len()],
                Spheres::default(),
                &mut Budget::new(self.result_budget),
            );
        }
        p
    }

    /// Ends the facing stage: the 2D run's result is the drawing faced.
    fn faced_now(&mut self) {
        if let Face::Run(run) = &self.face {
            let drawing = widen(&run.result().positions);
            self.begin(&drawing);
        }
    }
}

impl Engine for Spaced {
    fn step(&mut self, n: u32) -> Step {
        let mut energy = 0.0;
        if self.x.is_empty() && self.graph.node_count() > 0 {
            // A call ends where facing does, so the steps after it count from the same place whatever the chunks
            if let Face::Run(run) = &mut self.face {
                let step = run.step(n);
                energy = step.energy;
                if step.done {
                    self.faced_now();
                }
            }
        } else {
            for _ in 0..n {
                if self.spaced() {
                    break;
                }
                self.unit();
            }
        }
        self.flat = OnceCell::new();
        let progress = self.progress();
        Step {
            energy,
            done: progress.fraction >= 1.0,
            fraction: progress.fraction,
        }
    }

    fn positions(&self) -> &[f32] {
        self.flat
            .get_or_init(|| self.drawn().iter().flatten().map(|&x| narrow(x)).collect())
    }

    fn progress(&self) -> Progress {
        let inner = match &self.face {
            Face::Run(run) => run.progress(),
            Face::Done(_) => Progress::DONE,
        };
        let share = self.share;
        let fraction = if self.graph.node_count() == 0 || (!self.x.is_empty() && self.spaced()) {
            1.0
        } else if self.x.is_empty() {
            share * f64::from(inner.fraction)
        } else {
            share + (1.0 - share) * f64::from(self.units) / f64::from(self.planned().max(1))
        };
        let iterations = inner.iterations.saturating_add(self.units);
        Progress {
            fraction: if fraction >= 1.0 {
                1.0
            } else {
                narrow(fraction).min(1.0 - f32::EPSILON)
            },
            iterations,
            expected_iterations: inner
                .expected_iterations
                .map(|e| e.saturating_add(self.planned())),
            level: 0,
            levels: 1,
        }
    }

    fn budget(&self) -> Option<BudgetUse> {
        match &self.face {
            Face::Run(run) => run.budget(),
            Face::Done(_) => None,
        }
    }

    fn finish(&mut self) {
        if self.progress().fraction >= 1.0 {
            return;
        }
        let fraction = self.progress().fraction;
        if self.x.is_empty() {
            if let Face::Run(run) = &mut self.face {
                run.finish();
            }
            self.faced_now();
        }
        self.stopped = Some(fraction);
        self.flat = OnceCell::new();
    }

    fn result(&self) -> LayoutResult {
        let n = self.graph.node_count();
        let p = self.drawn();
        let mut m = if self.measures {
            measure3::measure(
                &p,
                &self.graph,
                &self.pairs,
                &self.radius,
                self.length,
                &mut Budget::new(self.result_budget),
            )
        } else {
            Measures::default()
        };
        m.steps = self.progress().iterations;
        LayoutResult {
            positions: p.iter().flatten().map(|&x| narrow(x)).collect(),
            layer: vec![0; n],
            opacity: vec![1.0; n],
            missed: missed(&m, 0),
            measures: m,
            chosen: Chosen {
                engine: "energy",
                start: Some(self.faced),
                start_reason: self.reason,
                budget: self.budget(),
                stopped: self.stopped,
                ..Chosen::default()
            },
            ..LayoutResult::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn space(start: Start) -> LayoutOptions {
        LayoutOptions {
            dimensions: Dimensions::Three,
            start,
            ..LayoutOptions::preset(Preset::Kosmeo)
        }
    }

    fn input() -> GraphInput {
        GraphInput::new(60, kosmeo_test_graphs::gnm(60, 150))
    }

    fn to_end(run: &mut Box<dyn Engine>) -> LayoutResult {
        while !run.step(1_000).done {}
        run.result()
    }

    #[test]
    fn the_front_view_is_the_drawing_and_depth_separates_its_crossings() {
        let input = input();
        let drawing =
            to_end(&mut crate::create(&input, &LayoutOptions::preset(Preset::Kosmeo)).unwrap());
        let given = to_end(
            &mut crate::create(&input, &space(Start::Given(drawing.positions.clone()))).unwrap(),
        );
        let own = to_end(&mut crate::create(&input, &space(Start::Preset)).unwrap());
        // Facing kosmeo's own drawing is facing it given
        assert_eq!(own.positions, given.positions);
        assert_eq!(own.chosen.start, Some("kosmeo"));
        assert_eq!(given.chosen.start, Some("given"));
        let m = &own.measures;
        assert_eq!(m.view_crossings, drawing.measures.crossings);
        assert!(m.depth_separated * 10 >= m.view_crossings * 9, "{m:?}");
        assert_eq!(m.node_overlaps, 0);
        assert!(m.thickness > 0.2, "{m:?}");
        // x and y are the drawing's, scaled and moved
        let flat = |p: &[f32], d: usize| -> Vec<Point> {
            p.chunks(d)
                .map(|q| [f64::from(q[0]), f64::from(q[1])])
                .collect()
        };
        let edges = Graph::new(&input).edges();
        let (a, b) = (
            in_hops(&flat(&drawing.positions, 2), &edges),
            in_hops(&flat(&own.positions, 3), &edges),
        );
        for (p, q) in a.iter().zip(&b) {
            assert!(math::hypot(p[0] - q[0], p[1] - q[1]) < 1e-3, "{p:?} {q:?}");
        }
    }

    #[test]
    fn the_drawing_faced_is_classics_from_the_face_limit() {
        let n = FACE_BELOW;
        let input = GraphInput::new(n, kosmeo_test_graphs::gnm(n, 2 * n));
        let result = to_end(&mut crate::create(&input, &space(Start::Preset)).unwrap());
        assert_eq!(result.chosen.start, Some("classic"));
        assert_eq!(result.chosen.start_reason, Some("size"));
        assert_eq!(result.measures.node_overlaps, 0);
    }

    #[test]
    fn a_given_start_of_other_than_two_floats_per_node_is_refused() {
        assert!(matches!(
            crate::create(&input(), &space(Start::Given(vec![0.0; 180]))),
            Err(LayoutError::LengthMismatch {
                expected: 120,
                got: 180,
                ..
            })
        ));
    }

    #[test]
    fn a_run_stopped_while_facing_or_in_depth_ends_clean() {
        let input = input();
        for at in [0.3_f32, 0.97] {
            let mut run = crate::create(&input, &space(Start::Preset)).unwrap();
            while run.progress().fraction < at {
                run.step(50);
            }
            run.finish();
            assert!(run.step(1).done, "at {at}");
            let result = run.result();
            assert_eq!(result.measures.node_overlaps, 0, "at {at}");
            assert!(result.chosen.stopped.is_some_and(|f| f >= at), "at {at}");
            assert_eq!(
                run.positions(),
                &result.positions[..],
                "at {at}: the last frame is the result"
            );
        }
    }

    #[test]
    fn trivial_graphs_are_done_at_create() {
        for input in [
            GraphInput::new(0, Vec::new()),
            GraphInput::new(1, Vec::new()),
            GraphInput::new(19, Vec::new()),
        ] {
            let mut run = crate::create(&input, &space(Start::Preset)).unwrap();
            assert_eq!(run.progress().fraction, 1.0);
            assert!(run.step(1).done);
            let result = run.result();
            assert_eq!(result.positions.len(), 3 * input.node_count as usize);
            assert!(result.positions.iter().all(|x| x.is_finite()));
            assert_eq!(result.measures.node_overlaps, 0);
        }
    }

    #[test]
    fn the_turn_faces_a_flat_shape_turned_in_space() {
        // A flat shape tilted out of the plane: the turn found lays it back onto the plane, onto its own x and y
        let front: Vec<Point> = (0..12)
            .map(|i| {
                let t = f64::from(i);
                [math::cos(t) * 3.0 + t / 5.0, math::sin(t) * 2.0]
            })
            .collect();
        let centre = mean(&front);
        let front: Vec<Point> = front
            .iter()
            .map(|f| [f[0] - centre[0], f[1] - centre[1]])
            .collect();
        let (sine, cosine) = (math::sin(0.7), math::cos(0.7));
        let (sine2, cosine2) = (math::sin(-1.1), math::cos(-1.1));
        let shape: Vec<Point3> = front
            .iter()
            .map(|f| {
                let tilted = [cosine * f[0], f[1], sine * f[0]];
                [
                    cosine2 * tilted[0] - sine2 * tilted[1],
                    sine2 * tilted[0] + cosine2 * tilted[1],
                    tilted[2],
                ]
            })
            .collect();
        let turn = facing(&shape, &front);
        for (q, f) in shape.iter().zip(&front) {
            let turned: Point3 = std::array::from_fn(|j| (0..3).map(|i| q[i] * turn[i][j]).sum());
            assert!(
                math::hypot(turned[0] - f[0], turned[1] - f[1]) < 1e-9,
                "{turned:?} {f:?}"
            );
            assert!(turned[2].abs() < 1e-9, "{turned:?}");
        }
    }
}
