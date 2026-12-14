//! `islands`: `grouped` in 3D (spec 3b, section 2.8), and `grouped` in 2D from 1,000 nodes, where the energy engine
//! would take hours. Each group's induced subgraph is laid out on its own with `classic` in the run's dimensions, then
//! the group graph (one node per group, an edge where groups link) for the centres. The centres are
//! scaled uniformly to the least scale at which every two group balls (discs in 2D) are at least L apart, and each
//! group is placed
//! at its centre, so groups sit next to the groups they link to. The runs are stepped in turn, the group graph first
//! (every frame then has the groups' real centres, not its coarse level's) and then the groups in group order, and
//! progress counts them all.

use std::cell::OnceCell;
use std::collections::BTreeSet;

use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::measure3;
use kosmeo_core::pairs::Pairs;
use kosmeo_core::project::missed;
use kosmeo_core::{
    BudgetUse, Chosen, Dimensions, Engine, Graph, GraphInput, LayoutOptions, LayoutResult, Preset,
    Progress, Result, Shape, Step, WorkBudget, measure,
};

#[cfg(not(target_arch = "wasm32"))]
use kosmeo_fixed::side_by_side;

use crate::grouped::{self, GroupSettings, Groups};

/// Starts `islands` on `input`: the groups from `settings.source`, one `classic` run per group and one for the group
/// graph, all made here so a refusal comes before the first step.
///
/// # Errors
///
/// As [`grouped::groups`].
pub(crate) fn create(
    input: &GraphInput,
    options: &LayoutOptions,
    settings: &GroupSettings,
) -> Result<Box<dyn Engine>> {
    let graph = Graph::new(input);
    let groups = grouped::groups(input, &graph, settings)?;
    let count = groups.count();
    let mut members = vec![Vec::new(); count];
    let mut local = vec![0_u32; groups.of.len()];
    for (v, &g) in groups.of.iter().enumerate() {
        let nodes: &mut Vec<usize> = &mut members[g as usize];
        local[v] = u32::try_from(nodes.len()).expect("a group holds at most the nodes");
        nodes.push(v);
    }
    let mut inner = vec![Vec::new(); count];
    let mut links = BTreeSet::new();
    for &[a, b] in &input.edges {
        let (ga, gb) = (groups.of[a as usize], groups.of[b as usize]);
        if ga == gb {
            inner[ga as usize].push([local[a as usize], local[b as usize]]);
        } else {
            links.insert([ga.min(gb), ga.max(gb)]);
        }
    }
    let classic = LayoutOptions {
        preset: Preset::Classic,
        measures: Some(false),
        ..options.clone()
    };
    let mut runs = Vec::with_capacity(count + 1);
    // A numeric budget is split over the runs by their nodes and edges
    let all = groups.of.len() + count + links.len() + inner.iter().map(Vec::len).sum::<usize>();
    let share = |size: usize| LayoutOptions {
        budget: match options.budget {
            WorkBudget::Units(units) => WorkBudget::Units(
                // In u128: a budget near u64::MAX times a size overflows u64
                u64::try_from(u128::from(units) * size as u128 / all.max(1) as u128)
                    .unwrap_or(units)
                    .max(1),
            ),
            WorkBudget::Auto => WorkBudget::Auto,
        },
        ..classic.clone()
    };
    for (nodes, edges) in members.iter().zip(inner) {
        let options_of = share(nodes.len() + edges.len());
        let part = GraphInput {
            size: input
                .size
                .as_ref()
                .map(|size| nodes.iter().map(|&v| size[v]).collect()),
            // 3D ignores captions; in 2D each group's run clears them
            caption: input
                .caption
                .as_ref()
                .filter(|_| options.dimensions == Dimensions::Two)
                .map(|caption| nodes.iter().map(|&v| caption[v]).collect()),
            ..GraphInput::new(index(nodes.len()), edges)
        };
        runs.push(kosmeo_multilevel::create(&part, &options_of)?);
    }
    let options_of = share(count + links.len());
    let group_graph = GraphInput::new(index(count), links.into_iter().collect());
    runs.push(kosmeo_multilevel::create(&group_graph, &options_of)?);
    let weight: Vec<f64> = members
        .iter()
        .map(|nodes| nodes.len() as f64)
        .chain([count as f64])
        .collect();
    let ran = runs.iter().zip(&weight);
    let ran = ran.map(|(run, w)| f64::from(run.progress().fraction) * w);
    let ran = ran.sum();
    let mut islands = Islands {
        dims: if options.dimensions == Dimensions::Three {
            3
        } else {
            2
        },
        shape: options.shape,
        boxes: Boxes::new(input, &options.tuning),
        graph,
        groups,
        members,
        runs,
        all: weight.iter().sum(),
        weight,
        ran,
        at: 0,
        flat: OnceCell::new(),
        cleared: OnceCell::new(),
        edge_length: f64::from(options.edge_length),
        result_budget: options.result_budget,
        measures: options.measures.unwrap_or(true),
        stopped: None,
    };
    islands.skip_done();
    Ok(Box::new(islands))
}

/// Why a 2D `grouped` was built as `islands` rather than annealed.
const BUILT: &str = "grouped from 1,000 nodes: each group laid out with classic, the groups placed apart by how they link (islands in 2D)";

fn index(count: usize) -> u32 {
    u32::try_from(count).expect("node and group counts fit in u32")
}

/// An `islands` run: the group runs and the group graph's, stepped in turn.
struct Islands {
    /// 2 or 3: the coordinates per node.
    dims: usize,
    shape: Shape,
    graph: Graph,
    groups: Groups,
    /// Per group, its nodes in node order (a run's node i is `members[g][i]`).
    members: Vec<Vec<usize>>,
    /// Per node, its box; its radius is the node's disc or sphere.
    boxes: Boxes,
    /// The group runs in group order, then the group graph's.
    runs: Vec<Box<dyn Engine>>,
    /// Per run, its share of the progress: its node count.
    weight: Vec<f64>,
    /// All the runs' shares, and what has run of them: kept, since a step of one run among tens of thousands would
    /// otherwise add them all up.
    all: f64,
    ran: f64,
    /// The run being stepped, in stepping order (see [`Islands::run_at`]); `runs.len()` once all are done.
    at: usize,
    flat: OnceCell<Vec<f32>>,
    /// A finished 2D run's groups as their results have them, their overlaps cleared.
    cleared: OnceCell<Vec<Vec<f32>>>,
    edge_length: f64,
    result_budget: u64,
    measures: bool,
    /// A run ended by [`Engine::finish`]: the share of its work it ran.
    stopped: Option<f32>,
}

impl Islands {
    /// The index into `runs` of the `k`th run stepped: the group graph's, then the groups'.
    fn run_at(&self, k: usize) -> usize {
        let groups = self.members.len();
        if k == 0 { groups } else { k - 1 }
    }

    /// The share of the runs' work that has run: below 1 until the last run is done, whatever the rounding.
    fn fraction(&self) -> f32 {
        if self.at == self.runs.len() {
            1.0
        } else {
            narrow(self.ran / self.all.max(1.0)).min(1.0 - f32::EPSILON)
        }
    }

    /// Moves past the runs that are done (a group without edges is placed at its create), so the whole run is done
    /// exactly when its progress reaches 1.
    fn skip_done(&mut self) {
        while self
            .runs
            .get(self.run_at(self.at))
            .filter(|_| self.at < self.runs.len())
            .is_some_and(|run| run.progress().fraction >= 1.0)
        {
            self.at += 1;
        }
    }

    /// The groups placed from the runs' positions, `dims` floats per node. Each ball (a disc in 2D) is centred on its
    /// group's mean, its radius the farthest node's distance plus that node's radius (in 2D its box's reach, caption
    /// included); the group graph's centres are
    /// scaled by the least factor that keeps every two balls L apart (O(G^2) for G groups). Centred on the bounding
    /// box. A finished 2D run places each group's result, which clears its overlaps, so the whole is clean too.
    fn place(&self) -> Vec<f64> {
        let d = self.dims;
        let clean = d == 2 && self.at == self.runs.len();
        let count = self.members.len();
        let cleared: &[Vec<f32>] = if clean {
            self.cleared.get_or_init(|| {
                let groups = &self.runs[..count];
                groups.iter().map(|run| run.result().positions).collect()
            })
        } else {
            &[]
        };
        let radius = &self.boxes.radius;
        let mut p = vec![0.0; radius.len() * d];
        let mut balls = Vec::with_capacity(count);
        for (g, nodes) in self.members.iter().enumerate() {
            let at = if clean {
                cleared[g].as_slice()
            } else {
                self.runs[g].positions()
            };
            let size = nodes.len() as f64;
            let mut centre = [0.0; 3];
            for q in at.chunks_exact(d) {
                for axis in 0..d {
                    centre[axis] += f64::from(q[axis]) / size;
                }
            }
            let mut reach = 0.0_f64;
            for (q, &v) in at.chunks_exact(d).zip(nodes) {
                let mut square = 0.0;
                for axis in 0..d {
                    let x = f64::from(q[axis]) - centre[axis];
                    p[v * d + axis] = x;
                    square += x * x;
                }
                // In the plane a caption reaches past the circle; in space captions are ignored
                let own = if d == 2 {
                    self.boxes.reach(v)
                } else {
                    radius[v]
                };
                reach = reach.max(square.sqrt() + own);
            }
            balls.push(reach);
        }
        let centres: Vec<f64> = self.runs[count]
            .positions()
            .iter()
            .map(|&x| f64::from(x))
            .collect();
        let scale = room(&centres, d, &balls, self.edge_length);
        for (v, &g) in self.groups.of.iter().enumerate() {
            for axis in 0..d {
                p[v * d + axis] += centres[g as usize * d + axis] * scale;
            }
        }
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for q in p.chunks_exact(d) {
            for axis in 0..d {
                low[axis] = low[axis].min(q[axis]);
                high[axis] = high[axis].max(q[axis]);
            }
        }
        if !p.is_empty() {
            for q in p.chunks_exact_mut(d) {
                for axis in 0..d {
                    q[axis] -= f64::midpoint(low[axis], high[axis]);
                }
            }
        }
        p
    }
}

/// The least scale of the groups' `centres`, `d` numbers each, that keeps every two `balls` `length` apart; 1 for one
/// group.
fn room(centres: &[f64], d: usize, balls: &[f64], length: f64) -> f64 {
    let mut order: Vec<usize> = (0..balls.len()).collect();
    kosmeo_core::sort::nodes(&mut order, &mut |a, b| {
        centres[a * d].total_cmp(&centres[b * d])
    });
    let widest = balls.iter().copied().fold(0.0, f64::max);
    let mut scale = 0.0_f64;
    for (i, &a) in order.iter().enumerate() {
        // Groups farther along need no more than the scale there is; with the margin, rounding can't hide one that does
        let far = (balls[a] + widest + length) * (1.0 + 1e-9);
        for &b in &order[i + 1..] {
            if (centres[b * d] - centres[a * d]) * scale > far {
                break;
            }
            let apart = (0..d)
                .map(|axis| {
                    let x = centres[a * d + axis] - centres[b * d + axis];
                    x * x
                })
                .sum::<f64>()
                .sqrt();
            // Centres that coincide give no direction to part them along; they would only blow the scale up
            if apart >= 1e-6 * length {
                scale = scale.max((balls[a] + balls[b] + length) / apart);
            }
        }
    }
    if scale > 0.0 { scale } else { 1.0 }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "positions are reported in f32; layouts stay far inside its range"
)]
fn narrow(x: f64) -> f32 {
    x as f32
}

impl Engine for Islands {
    fn step(&mut self, n: u32) -> Step {
        let mut energy = 0.0;
        let (current, stepping) = (self.run_at(self.at), self.at < self.runs.len());
        if let Some(run) = self.runs.get_mut(current).filter(|_| stepping) {
            let before = run.progress().fraction;
            energy = run.step(n).energy;
            let on = f64::from(run.progress().fraction) - f64::from(before);
            self.ran += on * self.weight[current];
        }
        self.skip_done();
        self.flat = OnceCell::new();
        Step {
            energy,
            done: self.at == self.runs.len(),
            fraction: self.fraction(),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn to_end(&mut self) {
        if self.at == self.runs.len() {
            return;
        }
        let groups = self.members.len();
        self.runs[groups].to_end();
        let plane = self.dims == 2;
        let ended = side_by_side(self.runs[..groups].iter_mut().collect(), |run| {
            run.to_end();
            if plane {
                run.result().positions
            } else {
                Vec::new()
            }
        });
        if plane {
            self.cleared = OnceCell::from(ended);
        }
        self.at = self.runs.len();
        self.flat = OnceCell::new();
    }

    fn positions(&self) -> &[f32] {
        self.flat
            .get_or_init(|| self.place().iter().map(|&x| narrow(x)).collect())
    }

    /// The runs' fractions weighted by their node counts; iterations and plans summed.
    fn progress(&self) -> Progress {
        let iterations = self.runs.iter().fold(0_u32, |sum, run| {
            sum.saturating_add(run.progress().iterations)
        });
        let expected_iterations = self.runs.iter().try_fold(0_u32, |sum, run| {
            Some(sum.saturating_add(run.progress().expected_iterations?))
        });
        Progress {
            fraction: self.fraction(),
            iterations,
            expected_iterations,
            level: 0,
            levels: 1,
        }
    }

    fn budget(&self) -> Option<BudgetUse> {
        self.runs
            .iter()
            .filter_map(|run| run.budget())
            .reduce(BudgetUse::and)
    }

    fn result(&self) -> LayoutResult {
        let n = self.boxes.radius.len();
        let flat = self.place();
        let mut budget = Budget::new(self.result_budget);
        let (m, group_bounds) = if self.dims == 3 {
            let p: Vec<[f64; 3]> = flat.as_chunks::<3>().0.to_vec();
            let m = self.measures.then(|| {
                let pairs = Pairs::of(&self.graph);
                measure3::measure(
                    &p,
                    &self.graph,
                    &pairs,
                    &self.boxes.radius,
                    [self.boxes.clearance, self.boxes.edge_gap],
                    self.edge_length,
                    &mut budget,
                )
            });
            (m, grouped::bounds(&self.groups, &p, &self.boxes.radius))
        } else {
            let p: Vec<[f64; 2]> = flat.as_chunks::<2>().0.to_vec();
            let m = self.measures.then(|| {
                let pairs = Pairs::of(&self.graph);
                measure::measure(
                    &p,
                    &self.graph,
                    &pairs,
                    &self.boxes,
                    self.shape,
                    self.edge_length,
                    &mut budget,
                )
            });
            (m, grouped::bounds(&self.groups, &p, &self.boxes.radius))
        };
        let mut m = m.unwrap_or_default();
        m.steps = self.progress().iterations;
        LayoutResult {
            positions: flat.iter().map(|&x| narrow(x)).collect(),
            layer: vec![0; n],
            opacity: vec![1.0; n],
            group_bounds,
            group: Some(self.groups.of.clone()),
            missed: missed(&m, 0),
            measures: m,
            drawn_reason: if self.dims == 2 { BUILT } else { "" },
            chosen: Chosen {
                engine: "force",
                group_source: Some(self.groups.source.name()),
                groups: u32::try_from(self.groups.count()).ok(),
                budget: self.budget(),
                stopped: self.stopped,
                ..Chosen::default()
            },
            ..LayoutResult::default()
        }
    }

    /// Ends every run not yet done, so the balls and the placement are those of the work done.
    fn finish(&mut self) {
        if self.at == self.runs.len() {
            return;
        }
        self.stopped = Some(self.progress().fraction);
        for run in &mut self.runs {
            run.finish();
        }
        self.at = self.runs.len();
        self.flat = OnceCell::new();
    }
}

#[cfg(test)]
mod tests {
    use kosmeo_core::measure3::Point3;
    use kosmeo_core::{LayoutError, Place, Start, WorkBudget};

    use super::*;

    #[test]
    fn the_room_between_groups_is_what_every_pair_asks_for() {
        let mut rng = kosmeo_core::rng::Rng::new(5);
        for (count, d) in [(1, 2), (2, 3), (40, 2), (300, 2), (300, 3)] {
            let mut any = |most: usize| rng.below(most) as f64 / 10.0;
            let mut centres: Vec<f64> = (0..count * d).map(|_| any(10_000)).collect();
            if count > 2 {
                let first = centres[..d].to_vec();
                centres[d..2 * d].copy_from_slice(&first);
            }
            let balls: Vec<f64> = (0..count)
                .map(|g| any(if g % 9 == 0 { 900 } else { 90 }))
                .collect();
            let mut want: Option<f64> = None;
            for a in 0..count {
                for b in 0..a {
                    let apart = (0..d).map(|k| centres[a * d + k] - centres[b * d + k]);
                    let apart = apart.map(|x| x * x).sum::<f64>().sqrt();
                    if apart > 0.0 {
                        let need = (balls[a] + balls[b] + 55.0) / apart;
                        want = Some(want.map_or(need, |most| most.max(need)));
                    }
                }
            }
            assert_eq!(
                room(&centres, d, &balls, 55.0),
                want.unwrap_or(1.0),
                "{count} groups, {d} axes"
            );
        }
    }

    fn sub(a: &Point3, b: &Point3) -> Point3 {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }

    fn norm(v: &Point3) -> f64 {
        (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
    }

    fn islands() -> LayoutOptions {
        LayoutOptions {
            dimensions: Dimensions::Three,
            ..LayoutOptions::preset(Preset::Grouped)
        }
    }

    /// The clustered graph of 120 nodes with its labels as groups.
    fn clustered() -> GraphInput {
        let graph = kosmeo_test_graphs::clustered(120, 300);
        GraphInput {
            group: Some(graph.labels.iter().map(|&l| u32::from(l)).collect()),
            ..GraphInput::new(120, graph.edges)
        }
    }

    fn run(input: &GraphInput, options: &LayoutOptions) -> (LayoutResult, Vec<(Point3, f64)>) {
        let mut engine = create(input, options, &GroupSettings::default()).expect("built");
        let mut last = 0.0;
        while !engine.step(319).done {
            let fraction = engine.progress().fraction;
            assert!(fraction >= last, "progress fell from {last} to {fraction}");
            last = fraction;
        }
        assert_eq!(engine.progress().fraction, 1.0);
        let result = engine.result();
        assert_eq!(engine.positions(), result.positions.as_slice());
        let balls = balls_of(&result, input);
        (result, balls)
    }

    /// Per group, the ball around its nodes' spheres as `place` builds it, from the result.
    fn balls_of(result: &LayoutResult, input: &GraphInput) -> Vec<(Point3, f64)> {
        let p: Vec<Point3> = result
            .positions
            .as_chunks::<3>()
            .0
            .iter()
            .map(|q| q.map(f64::from))
            .collect();
        let of = result.group.as_ref().expect("islands reports groups");
        let count = result.chosen.groups.expect("islands reports a count") as usize;
        let radius = Boxes::new(input, &kosmeo_core::options::Tuning::DEFAULT).radius;
        let mut centre = vec![[0.0; 3]; count];
        let mut size = vec![0.0; count];
        for (v, &g) in of.iter().enumerate() {
            size[g as usize] += 1.0;
            for axis in 0..3 {
                centre[g as usize][axis] += p[v][axis];
            }
        }
        let centre: Vec<Point3> = centre
            .iter()
            .zip(&size)
            .map(|(c, s)| c.map(|x| x / s))
            .collect();
        let mut reach = vec![0.0_f64; count];
        for (v, &g) in of.iter().enumerate() {
            let g = g as usize;
            reach[g] = reach[g].max(norm(&sub(&p[v], &centre[g])) + radius[v]);
        }
        centre.into_iter().zip(reach).collect()
    }

    #[test]
    fn groups_sit_in_balls_at_least_one_edge_length_apart() {
        let input = clustered();
        let (result, balls) = run(&input, &islands());
        assert_eq!(result.positions.len(), 3 * 120);
        assert!(result.positions.iter().all(|x| x.is_finite()));
        assert_eq!(result.chosen.engine, "force");
        assert_eq!(result.chosen.group_source, Some("group"));
        assert_eq!(result.group_bounds.len(), 6 * balls.len());
        assert_eq!(result.measures.node_overlaps, 0);
        let length = f64::from(islands().edge_length);
        for a in 0..balls.len() {
            for b in a + 1..balls.len() {
                let apart = norm(&sub(&balls[a].0, &balls[b].0));
                // f32 positions: a hair under the exact L
                assert!(
                    apart >= balls[a].1 + balls[b].1 + length - 1e-3,
                    "groups {a} and {b}: {apart} for {} + {} + {length}",
                    balls[a].1,
                    balls[b].1
                );
            }
        }
        // Every node inside its group's box (the ball holds it by construction)
        let boxes = result.group_bounds.as_chunks::<6>().0;
        let of = result.group.as_ref().unwrap();
        for (v, q) in result.positions.as_chunks::<3>().0.iter().enumerate() {
            let b = boxes[of[v] as usize];
            assert!((0..3).all(|axis| b[axis] <= q[axis] && q[axis] <= b[axis + 3]));
        }
    }

    /// The bounding box's extent of flat 3D positions, and how many distinct positions there are (to 0.1).
    fn spread(p: &[f32]) -> (f32, usize) {
        let mut seen = BTreeSet::new();
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        for q in p.as_chunks::<3>().0 {
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a key to 0.1, far inside i64"
            )]
            seen.insert(q.map(|x| (x * 10.0).round() as i64));
            for k in 0..3 {
                low[k] = low[k].min(q[k]);
                high[k] = high[k].max(q[k]);
            }
        }
        let extent = (0..3).map(|k| high[k] - low[k]).fold(0.0, f32::max);
        (extent, seen.len())
    }

    #[test]
    fn every_frame_keeps_the_groups_apart_at_a_sane_scale() {
        // Stepped one iteration at a time, as a page under a time cap does: before the group graph had run, its coarse
        // level put groups on one centre, the scale blew up and every group showed as a point (5 for 17 groups)
        let input = GraphInput::new(1000, kosmeo_test_graphs::gnm(1000, 4000));
        let mut run = create(&input, &islands(), &GroupSettings::default()).unwrap();
        let groups = 17;
        let mut early = Vec::new();
        for _ in 0..3 {
            run.step(1);
            early.push(spread(run.positions()));
        }
        while !run.step(1000).done {}
        let (finished, _) = spread(run.positions());
        for (extent, distinct) in early {
            assert!(
                distinct > groups,
                "{distinct} positions for {groups} groups"
            );
            assert!(
                extent < 4.0 * finished,
                "extent {extent} against {finished} when done"
            );
        }
    }

    #[test]
    fn islands_is_the_same_every_run() {
        let input = clustered();
        assert_eq!(run(&input, &islands()).0, run(&input, &islands()).0);
    }

    #[test]
    fn trivial_graphs_are_placed() {
        for input in [
            GraphInput::new(0, Vec::new()),
            GraphInput::new(1, Vec::new()),
            GraphInput::new(19, Vec::new()),
        ] {
            let (result, _) = run(&input, &islands());
            assert_eq!(result.positions.len(), 3 * input.node_count as usize);
            assert!(result.positions.iter().all(|x| x.is_finite()));
            assert_eq!(result.measures.node_overlaps, 0);
        }
    }

    #[test]
    fn a_number_budget_is_shared_by_the_runs_and_reported() {
        let input = clustered();
        let on = |budget| {
            let options = LayoutOptions {
                budget,
                ..islands()
            };
            let mut run = crate::create(&input, &options).expect("creates");
            while !run.step(100).done {}
            run.result().chosen.budget.expect("the runs spend")
        };
        let auto = on(WorkBudget::Auto);
        let half = on(WorkBudget::Units(auto.units / 2));
        assert!(half.cut && !half.auto, "{half:?}");
        assert!(half.units < auto.units, "{half:?} against {auto:?}");
        // The largest splits without overflow and cuts nothing
        let most = on(WorkBudget::Units(u64::MAX));
        assert!(!most.cut, "{most:?}");
    }

    #[test]
    fn islands_refuses_what_it_has_no_use_for() {
        let input = GraphInput::new(2, vec![[0, 1]]);
        for (options, option) in [
            (
                LayoutOptions {
                    group_weight: Some(3.0),
                    ..islands()
                },
                "group_weight",
            ),
            (
                LayoutOptions {
                    frame: Some([319.0, 88.0]),
                    ..islands()
                },
                "frame",
            ),
            (
                LayoutOptions {
                    previous: Some(vec![0.0; 6]),
                    ..islands()
                },
                "previous",
            ),
            (
                LayoutOptions {
                    hide: kosmeo_core::Hide::Auto,
                    ..islands()
                },
                "hide",
            ),
            (
                LayoutOptions {
                    place: Place::New,
                    ..islands()
                },
                "place",
            ),
            (
                LayoutOptions {
                    start: Start::Given(vec![0.0; 6]),
                    ..islands()
                },
                "start",
            ),
            (
                LayoutOptions {
                    block_width: Some(3),
                    ..islands()
                },
                "block_width",
            ),
        ] {
            assert_eq!(
                crate::create(&input, &options).err(),
                Some(LayoutError::Unsupported {
                    option,
                    layout: "islands"
                }),
                "{option}"
            );
        }
    }
}
