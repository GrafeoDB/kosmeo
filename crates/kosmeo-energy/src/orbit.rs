//! `orbit`: `focus` in 3D (spec 3b, section 2.7). The focus node at the origin and every other node on a shell around
//! it by `focusRings` (hops, degree or PageRank); directions from the equal-area treemap ([`kosmeo_core::sphere`])
//! over the breadth-first tree from the focus node, so each subtree keeps to its parent's patch. Constructive, placed
//! at create: no annealing. `focus` in 2D from 1,000 nodes is built the same way in the plane (see [`plane`]).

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

/// Why a 2D `focus` was built as `orbit` in the plane rather than annealed.
const BUILT: &str = "focus from 1,000 nodes: rings around the focus node in the ring start's order, placed apart (orbit in 2D)";

/// `focus` in the plane, built: the rings of the 2D `focus` (by hops, or by rank `on_ring` apart), each ring in the
/// angular order of the ring start (each subtree of the breadth-first tree in its parent's wedge). On ring k every
/// gap between neighbours keeps the start's angle where it has room and is widened to a node's width (twice the widest
/// `reach`, a node's box with its caption) plus the gap where it hasn't, the wider gaps taking what that costs; the
/// ring's radius is one spacing past ring k - 1 and at least its nodes' widths over pi, so the widened gaps fit in a
/// turn. No two nodes or captions overlap. Returns the positions and the ring count. O(n log n).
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
    let turn = focus::turns(graph, focus);
    let rings = ring.iter().max().map_or(1, |&k| k as usize + 1);
    let mut on = vec![Vec::new(); rings];
    for v in 0..n {
        on[ring[v] as usize].push(v);
    }
    let width = 2.0 * reach.iter().copied().fold(0.0, f64::max) + NODE_GAP * length;
    let spacing = length.max(width);
    let tau = std::f64::consts::TAU;
    let mut p = vec![[0.0; 2]; n];
    let mut at = 0.0_f64;
    for nodes in on.iter_mut().skip(1) {
        let count = nodes.len() as f64;
        at = (at + spacing).max(count * width / std::f64::consts::PI);
        kosmeo_core::sort::nodes(nodes, &mut |a, b| {
            turn[a].total_cmp(&turn[b]).then(a.cmp(&b))
        });
        // The angle at which two nodes on this ring are a width apart (the chord, not the arc)
        let least = 2.0 * math::asin((width / (2.0 * at)).min(1.0));
        let gap: Vec<f64> = (0..nodes.len())
            .map(|i| {
                let next = nodes.get(i + 1).map_or(turn[nodes[0]] + tau, |&u| turn[u]);
                (next - turn[nodes[i]]).max(least)
            })
            .collect();
        let total: f64 = gap.iter().sum();
        // The room above `least` shrunk so the gaps make one turn; `count * least` fits by the radius
        let keep = (tau - count * least) / (total - count * least).max(f64::MIN_POSITIVE);
        let mut angle = turn[nodes[0]];
        for (&v, &g) in nodes.iter().zip(&gap) {
            p[v] = [at * math::cos(angle), at * math::sin(angle)];
            angle += least + (g - least) * keep.min(1.0);
        }
    }
    (p, rings)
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
}
