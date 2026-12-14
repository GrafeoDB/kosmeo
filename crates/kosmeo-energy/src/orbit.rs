//! `orbit`: `focus` in 3D (spec 3b, section 2.7). The focus node at the origin and every other node on a shell around
//! it by `focusRings` (hops, degree or PageRank); directions from the equal-area treemap ([`kosmeo_core::sphere`])
//! over the breadth-first tree from the focus node, so each subtree keeps to its parent's patch. Constructive, placed
//! at create: no annealing. `focus` in 2D from 1,000 nodes is built the same way in the plane (see [`plane`]).

use std::f64::consts::TAU;

use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::geometry::Point;
use kosmeo_core::measure3::{self, Point3};
use kosmeo_core::pairs::Pairs;
use kosmeo_core::project::missed;
use kosmeo_core::sphere::{self, Cell};
use kosmeo_core::{
    Chosen, Dimensions, Engine, FocusRings, Graph, GraphInput, LayoutError, LayoutOptions,
    LayoutResult, Measures, Progress, Result, Step, math, measure,
};

use crate::focus::{self, FocusSettings};

/// The gap between two spheres on a shell, in edge lengths: `kosmeo-layered`'s `NODE_GAP`, the gap the 3D forms keep.
const NODE_GAP: f64 = 0.5;

/// Lays out `orbit` on `input`, done at once: a numeric budget has no moves to bound, so it is accepted and none is
/// reported.
///
/// # Errors
///
/// [`LayoutError::OptionOutOfRange`] for a `main_node` past the node count.
pub(crate) fn create(
    input: &GraphInput,
    options: &LayoutOptions,
    settings: &FocusSettings,
) -> Result<Box<dyn Engine>> {
    let graph = Graph::new(input);
    let n = graph.node_count();
    if let Some(main) = options.main_node
        && main as usize >= n
    {
        return Err(LayoutError::OptionOutOfRange {
            option: "main_node",
            value: f64::from(main),
            range: "a node index below the node count",
        });
    }
    let boxes = Boxes::new(input, &options.tuning);
    let radius = &boxes.radius;
    let length = f64::from(options.edge_length);
    let measured = options.measures.unwrap_or(true);
    let mut budget = Budget::new(options.result_budget);
    let (flat, rings, m, built): (Vec<f64>, usize, Measures, &'static str) =
        if options.dimensions == Dimensions::Three {
            let Placed { p, at } = place(&graph, options, settings.on_ring, radius, length);
            let m = if measured {
                measure3::measure(
                    &p,
                    &graph,
                    &Pairs::of(&graph),
                    radius,
                    [boxes.clearance, boxes.edge_gap],
                    length,
                    &mut budget,
                )
            } else {
                Measures::default()
            };
            (p.into_iter().flatten().collect(), at.len(), m, "")
        } else {
            let reach: Vec<f64> = (0..n).map(|v| boxes.reach(v)).collect();
            let (p, rings) = plane(&graph, options, settings.on_ring, &reach, length);
            let m = if measured {
                let pairs = Pairs::of(&graph);
                measure::measure(
                    &p,
                    &graph,
                    &pairs,
                    &boxes,
                    options.shape,
                    length,
                    &mut budget,
                )
            } else {
                Measures::default()
            };
            (p.into_iter().flatten().collect(), rings, m, BUILT)
        };
    let focus = (n > 0).then(|| focus::focus_node(&graph, options.main_node));
    Ok(Box::new(Orbit(LayoutResult {
        positions: flat.iter().map(|&x| narrow(x)).collect(),
        drawn_reason: built,
        layer: vec![0; n],
        opacity: vec![1.0; n],
        missed: missed(&m, 0),
        measures: m,
        chosen: Chosen {
            engine: "energy",
            focus_node: focus.and_then(|v| u32::try_from(v).ok()),
            rings: focus.and_then(|_| u32::try_from(rings - 1).ok()),
            ..Chosen::default()
        },
        ..LayoutResult::default()
    })))
}

/// How often the built rings are put in order: up to 32 sweeps cut a few crossings more, at twice the time.
const SWEEPS: usize = 16;

/// Why a 2D `focus` was built as `orbit` in the plane rather than annealed.
const BUILT: &str = "focus from 1,000 nodes: rings around the focus node, each node near its neighbours, placed apart (orbit in 2D)";

/// `focus` in the plane, built: the rings of the 2D `focus` (by hops, or by rank `on_ring` apart), each node near
/// its neighbours ([`by_neighbours`], from each subtree of the breadth-first tree in its parent's wedge). Neighbours on a ring keep a node's width (twice the widest `reach`, a
/// node's box with its caption) plus the gap; the ring's radius is one spacing past ring k - 1 and at least its nodes'
/// widths over pi, so they take at most half of it. No two nodes or captions overlap. Returns the positions and the
/// ring count.
fn plane(
    graph: &Graph,
    options: &LayoutOptions,
    on_ring: f64,
    reach: &[f64],
    length: f64,
) -> (Vec<Point>, usize) {
    let n = graph.node_count();
    if n == 0 {
        return (Vec::new(), 1);
    }
    let focus = focus::focus_node(graph, options.main_node);
    let ring = focus::rings(graph, focus, options.focus_rings, on_ring).ring;
    let angle = focus::turns(graph, focus);
    let rings = ring.iter().max().map_or(1, |&k| k as usize + 1);
    let mut on = vec![Vec::new(); rings];
    for v in 0..n {
        on[ring[v] as usize].push(v);
    }
    let width = 2.0 * reach.iter().copied().fold(0.0, f64::max) + NODE_GAP * length;
    let spacing = length.max(width);
    let mut at = vec![0.0_f64; rings];
    // The angle at which two nodes on a ring are a width apart (the chord, not the arc)
    let mut least = vec![0.0_f64; rings];
    for k in 1..rings {
        at[k] = (at[k - 1] + spacing).max(on[k].len() as f64 * width / std::f64::consts::PI);
        least[k] = 2.0 * math::asin((width / (2.0 * at[k])).min(1.0));
    }
    let towards = by_neighbours(graph, &mut on, angle, &least);
    let p = (0..n)
        .map(|v| towards[v].map(|x| x * at[ring[v] as usize]))
        .collect();
    (p, rings)
}

/// The directions of the nodes of rings 1 and up (`on`, per ring), each at the mean angle of its neighbours as far as
/// `least`, per ring the angle two of its nodes keep, has room ([`spread`]). It starts from `angle` and goes over the
/// rings [`SWEEPS`] times, outwards and inwards in turn, as a layered layout orders its rows. O(m + n log n) a sweep.
pub(crate) fn by_neighbours(
    graph: &Graph,
    on: &mut [Vec<usize>],
    mut angle: Vec<f64>,
    least: &[f64],
) -> Vec<Point> {
    let rings = on.len();
    let mut towards = vec![[0.0; 2]; angle.len()];
    let set = |nodes: &mut [usize], angle: &mut [f64], towards: &mut [Point], least| {
        spread(nodes, angle, least);
        for &v in &*nodes {
            towards[v] = [math::cos(angle[v]), math::sin(angle[v])];
        }
    };
    for k in 1..rings {
        set(&mut on[k], &mut angle, &mut towards, least[k]);
    }
    for sweep in 0..SWEEPS {
        fill(&on[1..], &mut angle, &mut towards);
        for step in 1..rings {
            let k = if sweep % 2 == 0 { step } else { rings - step };
            for &v in &on[k] {
                let mut sum = [0.0; 2];
                for &u in graph.neighbours(v) {
                    sum[0] += towards[u as usize][0];
                    sum[1] += towards[u as usize][1];
                }
                // Neighbours all around it, or only the focus node: it stays
                if sum[0] * sum[0] + sum[1] * sum[1] > 1e-12 {
                    angle[v] = math::atan2(sum[1], sum[0]);
                }
            }
            set(&mut on[k], &mut angle, &mut towards, least[k]);
        }
    }
    towards
}

/// Turns the angles of all rings by one rule, so that their nodes together fill the turn evenly: the sweeps pull them
/// to one side. Edges between rings keep their slant, as both ends turn alike.
fn fill(on: &[Vec<usize>], angle: &mut [f64], towards: &mut [Point]) {
    const BINS: usize = 1_024;
    let place = |angle: f64| {
        let turns = angle / TAU;
        let x = (turns - turns.floor()) * BINS as f64;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "from 0 to BINS"
        )]
        let bin = (x as usize).min(BINS - 1);
        (bin, x - bin as f64)
    };
    // The share of the nodes before each bin, in turn
    let mut before = [0.0_f64; BINS + 1];
    for &v in on.iter().flatten() {
        before[place(angle[v]).0 + 1] += 1.0;
    }
    for bin in 0..BINS {
        before[bin + 1] += before[bin];
    }
    let scale = TAU / before[BINS].max(1.0);
    for &v in on.iter().flatten() {
        let (bin, along) = place(angle[v]);
        angle[v] = scale * (before[bin] + along * (before[bin + 1] - before[bin]));
        towards[v] = [math::cos(angle[v]), math::sin(angle[v])];
    }
}

/// Puts the nodes of one ring in the order of their angles, then moves them at least `least` apart, each as near to
/// its angle as that allows (least squares: nodes too close share the mean of where they'd start). Room for all of
/// them in the turn is the caller's.
fn spread(nodes: &mut [usize], angle: &mut [f64], least: f64) {
    let count = nodes.len();
    for &v in &*nodes {
        let turns = angle[v] / TAU;
        angle[v] = TAU * (turns - turns.floor());
    }
    // Stable: nodes of one angle, a parent's leaves, keep their order
    kosmeo_core::sort::nodes(nodes, &mut |a, b| angle[a].total_cmp(&angle[b]));
    // The row starts after the widest gap
    let gap = |i: usize| match i {
        0 => angle[nodes[0]] + TAU - angle[nodes[count - 1]],
        _ => angle[nodes[i]] - angle[nodes[i - 1]],
    };
    let start = (1..count).fold(0, |best, i| if gap(i) > gap(best) { i } else { best });
    for &v in &nodes[..start] {
        angle[v] += TAU;
    }
    nodes.rotate_left(start);
    // Runs of nodes at `least`: the sum of where each would have its first node, and how many
    let mut runs: Vec<(f64, usize)> = Vec::with_capacity(count);
    for (i, &v) in nodes.iter().enumerate() {
        let mut run = (angle[v] - i as f64 * least, 1);
        while let Some(&(sum, size)) = runs.last()
            && sum / size as f64 >= run.0 / run.1 as f64
        {
            runs.pop();
            run = (sum + run.0, size + run.1);
        }
        runs.push(run);
    }
    let mut i = 0;
    for &(sum, size) in &runs {
        for &v in &nodes[i..i + size] {
            // Up to `least` before the first node, a turn on
            let end = runs[0].0 / runs[0].1 as f64 + TAU - (count - i) as f64 * least;
            angle[v] = (sum / size as f64 + i as f64 * least).min(end);
            i += 1;
        }
    }
}

/// A placed `orbit`: per node its position, per shell its radius.
struct Placed {
    p: Vec<Point3>,
    at: Vec<f64>,
}

/// The shells, the directions and the radii. By hops a node's descendants are on farther shells, so it takes its
/// cell's centre and its children split the cell, as `onion` does. By rank, and among the unreached nodes (one shell
/// past the last, each component a patch of it), a node and its descendants can share a shell, so each node keeps a
/// cell of its own in the middle of its children's. Each subtree's cell is in proportion to its nodes. Shell k is at
/// least one spacing (L, or a sphere's width plus the gap when that is more) past shell k - 1, and widened until its
/// closest two nodes are a sphere's width plus the gap apart. O(n + m) with the treemap.
fn place(
    graph: &Graph,
    options: &LayoutOptions,
    on_shell: f64,
    radius: &[f64],
    length: f64,
) -> Placed {
    let n = graph.node_count();
    if n == 0 {
        return Placed {
            p: Vec::new(),
            at: vec![0.0],
        };
    }
    let focus = focus::focus_node(graph, options.main_node);
    let shell = focus::shells(graph, focus, options.focus_rings, on_shell);
    let (roots, children) = focus::forest(graph, focus);
    let mut order = Vec::with_capacity(n);
    for &root in &roots {
        let mut stack = vec![root];
        while let Some(v) = stack.pop() {
            order.push(v);
            stack.extend(children[v].iter().rev());
        }
    }
    let mut size = vec![1.0_f64; n];
    for &v in order.iter().rev() {
        size[v] += children[v].iter().map(|&c| size[c]).sum::<f64>();
    }
    let hops = options.focus_rings == FocusRings::Hops;
    let patches: Vec<&[usize]> = if hops {
        vec![&roots[..1], &roots[1..]]
    } else {
        vec![&roots[..]]
    };
    let mut stack: Vec<(usize, Cell, bool)> = Vec::new();
    for patch in patches {
        let weights: Vec<f64> = patch.iter().map(|&r| size[r]).collect();
        for (&root, cell) in patch.iter().zip(Cell::WHOLE.split(&weights)) {
            stack.push((root, cell, !(hops && root == focus)));
        }
    }
    let mut towards = vec![[0.0; 3]; n];
    while let Some((v, cell, own)) = stack.pop() {
        let mut weights: Vec<f64> = children[v].iter().map(|&c| size[c]).collect();
        let middle = weights.len() / 2;
        if own {
            weights.insert(middle, 1.0);
        }
        let mut cells = cell.split(&weights);
        towards[v] = if own {
            cells.remove(middle).centre()
        } else {
            cell.centre()
        };
        stack.extend(
            children[v]
                .iter()
                .zip(cells)
                .map(|(&c, cell)| (c, cell, own)),
        );
    }
    let shells = shell.iter().max().map_or(1, |&k| k as usize + 1);
    let mut on = vec![Vec::new(); shells];
    for v in 0..n {
        on[shell[v] as usize].push(towards[v]);
    }
    let width = 2.0 * radius.iter().copied().fold(0.0, f64::max) + NODE_GAP * length;
    let spacing = length.max(width);
    let mut at = vec![0.0_f64; shells];
    for k in 1..shells {
        // `closest` is infinite for fewer than two nodes: one spacing is then enough
        at[k] = (at[k - 1] + spacing).max(width / sphere::closest(&on[k]));
    }
    let p = (0..n)
        .map(|v| towards[v].map(|x| x * at[shell[v] as usize]))
        .collect();
    Placed { p, at }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "positions are reported in f32; layouts stay far inside its range"
)]
fn narrow(x: f64) -> f32 {
    x as f32
}

/// An `orbit` run: placed at create, so done before its first step.
struct Orbit(LayoutResult);

impl Engine for Orbit {
    fn step(&mut self, _: u32) -> Step {
        Step {
            energy: 0.0,
            done: true,
            fraction: 1.0,
        }
    }

    fn positions(&self) -> &[f32] {
        &self.0.positions
    }

    fn result(&self) -> LayoutResult {
        self.0.clone()
    }

    fn progress(&self) -> Progress {
        Progress::DONE
    }
}

#[cfg(test)]
mod tests {
    use kosmeo_core::{Dimensions, Preset};

    use super::*;

    fn orbit(by: FocusRings) -> LayoutOptions {
        LayoutOptions {
            dimensions: Dimensions::Three,
            focus_rings: by,
            ..LayoutOptions::preset(Preset::Focus)
        }
    }

    /// The clustered graph of 120 nodes, plus a separate path of 3 and an isolated node: two patches unreached.
    fn graph() -> GraphInput {
        let mut edges = kosmeo_test_graphs::clustered(120, 300).edges;
        edges.extend([[120, 121], [121, 122]]);
        GraphInput::new(124, edges)
    }

    fn norm(q: &Point3) -> f64 {
        (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt()
    }

    #[test]
    fn every_node_is_on_its_shell_and_the_focus_at_the_origin() {
        let input = graph();
        let g = Graph::new(&input);
        let radius = Boxes::new(&input, &kosmeo_core::options::Tuning::DEFAULT).radius;
        for by in [FocusRings::Hops, FocusRings::Degree, FocusRings::PageRank] {
            let options = orbit(by);
            let length = f64::from(options.edge_length);
            let placed = place(&g, &options, 0.7, &radius, length);
            let focus = focus::focus_node(&g, None);
            let shell = focus::shells(&g, focus, by, 0.7);
            assert_eq!(placed.p[focus], [0.0; 3], "{by:?}");
            for (v, q) in placed.p.iter().enumerate() {
                let want = placed.at[shell[v] as usize];
                assert!((norm(q) - want).abs() < 1e-9, "{by:?} node {v}");
            }
            assert!(
                placed.at.windows(2).all(|w| w[1] - w[0] >= length - 1e-9),
                "{by:?}: {:?}",
                placed.at
            );
            let result = crate::create(&input, &options).unwrap().result();
            assert_eq!(result.positions.len(), 3 * 124);
            assert!(result.positions.iter().all(|x| x.is_finite()));
            assert_eq!(result.measures.node_overlaps, 0, "{by:?}");
            assert_eq!(result.chosen.focus_node, u32::try_from(focus).ok());
            assert_eq!(result.chosen.rings, u32::try_from(placed.at.len() - 1).ok());
        }
    }

    #[test]
    fn orbit_is_the_same_every_run() {
        let input = graph();
        let run = || {
            crate::create(&input, &orbit(FocusRings::Hops))
                .unwrap()
                .result()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn trivial_graphs_are_placed() {
        for input in [
            GraphInput::new(0, Vec::new()),
            GraphInput::new(1, Vec::new()),
            GraphInput::new(19, Vec::new()),
        ] {
            let mut run = crate::create(&input, &orbit(FocusRings::Hops)).unwrap();
            assert_eq!(run.progress().fraction, 1.0);
            assert!(run.step(1).done);
            let result = run.result();
            assert_eq!(result.positions.len(), 3 * input.node_count as usize);
            assert!(result.positions.iter().all(|x| x.is_finite()));
            assert_eq!(result.measures.node_overlaps, 0);
        }
    }

    #[test]
    fn orbit_takes_a_number_budget_it_spends_none_of() {
        let input = GraphInput::new(3, vec![[0, 1], [1, 2]]);
        let on = |budget| {
            let options = LayoutOptions {
                budget,
                ..orbit(FocusRings::Hops)
            };
            crate::create(&input, &options).unwrap().result()
        };
        let plain = on(kosmeo_core::WorkBudget::Auto);
        let bounded = on(kosmeo_core::WorkBudget::Units(319));
        assert_eq!(plain.positions, bounded.positions);
        assert_eq!(bounded.chosen.budget, None);
    }

    #[test]
    fn orbit_refuses_a_ring_weight() {
        let input = GraphInput::new(2, vec![[0, 1]]);
        for (options, option) in [
            (
                LayoutOptions {
                    ring_weight: Some(3.0),
                    ..orbit(FocusRings::Hops)
                },
                "ring_weight",
            ),
            (
                LayoutOptions {
                    hide: kosmeo_core::Hide::Auto,
                    ..orbit(FocusRings::Hops)
                },
                "hide",
            ),
        ] {
            assert_eq!(
                crate::create(&input, &options).err(),
                Some(LayoutError::Unsupported {
                    option,
                    layout: "orbit"
                }),
                "{option}"
            );
        }
        assert!(matches!(
            crate::create(
                &input,
                &LayoutOptions {
                    main_node: Some(19),
                    ..orbit(FocusRings::Hops)
                }
            ),
            Err(LayoutError::OptionOutOfRange {
                option: "main_node",
                ..
            })
        ));
    }

    /// `focus` built in the plane: its points and its result.
    fn flat(input: &GraphInput) -> (Vec<[f64; 2]>, LayoutResult) {
        let options = LayoutOptions::preset(Preset::Focus);
        let result = crate::create(input, &options).unwrap().result();
        assert!(result.drawn_reason.starts_with("focus from 1,000 nodes"));
        let (points, _) = result.positions.as_chunks::<2>();
        (points.iter().map(|q| q.map(f64::from)).collect(), result)
    }

    #[test]
    fn built_rings_put_nodes_by_their_neighbours() {
        // Without the sweeps: 2,424,384, 2,046,339 and 928 crossings
        let tree = (1..1_200).map(|v| [(v - 1) / 3, v]).collect();
        for (what, edges, most) in [
            (
                "clustered",
                kosmeo_test_graphs::clustered(1_200, 6_000).edges,
                800_000,
            ),
            (
                "communities",
                kosmeo_test_graphs::communities(1_200, 6_000).0,
                450_000,
            ),
            ("tree", tree, 400),
        ] {
            let (_, result) = flat(&GraphInput::new(1_200, edges));
            let m = &result.measures;
            assert_eq!(m.node_overlaps, 0, "{what}");
            assert!(m.crossings <= most, "{what}: {} crossings", m.crossings);
        }
    }

    #[test]
    fn built_rings_fill_the_turn() {
        // Every node pulled to its neighbours ends on one side of the rings unless the sweeps make up for it
        let input = GraphInput::new(1_000, kosmeo_test_graphs::gnm(1_000, 4_000));
        let (p, _) = flat(&input);
        let mean = [0, 1].map(|axis| p.iter().map(|q| q[axis]).sum::<f64>() / 1_000.0);
        let size = p.iter().map(|q| math::hypot(q[0], q[1])).sum::<f64>() / 1_000.0;
        let off = math::hypot(mean[0], mean[1]) / size;
        assert!(off < 0.1, "{off}");
    }
}
