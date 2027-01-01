//! # kosmeo-layered
//!
//! The layered engine (design section 6.4): cycles removed, nodes assigned to layers, the order within each layer
//! chosen for few crossings, then coordinates. It draws the planned layered layout and the three trees (tidy, radial
//! and balloon), and gives the circle its order around the rim; in 3D, their forms `ball`, `cone`, `stack`, `onion`
//! and `bubble`. You probably want the `kosmeo` crate.
//!
//! ## Modules
//!
//! - [`cycles`]: cycle removal
//! - [`layers`]: layer assignment
//! - [`order`]: crossing reduction within layers, and the cyclic order for the circle
//! - [`coords`]: coordinate assignment
//! - [`trees`]: tidy, radial and balloon trees

#![forbid(unsafe_code)]

mod bands;
pub mod coords;
pub mod cycles;
pub mod layers;
pub mod order;
pub mod ring;
mod space;
pub mod trees;

use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::clear::{Room, clear_overlaps};
use kosmeo_core::geometry::Point;
use kosmeo_core::measure::measure;
use kosmeo_core::measure3::{self, Point3};
use kosmeo_core::output::{LayoutResult, Measures};
use kosmeo_core::pairs::Pairs;
use kosmeo_core::project::missed;
use kosmeo_core::{
    Dimensions, Engine, Graph, GraphInput, Hide, Layering, LayoutError, LayoutOptions, Preset,
    Progress, Result, Shape, Step, Switch, Term, TreeStyle, math,
};

/// Between two nodes in a row, beyond their boxes, in edge lengths (half the row gap).
pub const NODE_GAP: f64 = 0.5;
/// Between two trees of a forest, in edge lengths.
pub const TREE_GAP: f64 = 1.0;
/// Beside a virtual node (a long edge passing through a layer), in edge lengths.
pub const EDGE_GAP: f64 = 0.25;

/// Starts a layout of `input` with the layered engine. With `dimensions: 3` it draws the 3D forms: `ball`
/// (`circle`), `cone` (`tree`), `stack` (`layered`), `onion` (`radial`) and `bubble` (`balloon`). `compactness` sets
/// the L it places with (from the largest node plus the edge gap at 1 to three times that at 0), and on `layered` the `cross` dial how long the crossing sweeps run.
///
/// # Errors
///
/// [`LayoutError::Unsupported`] for an option this engine doesn't honour yet (in 3D: a frame, `previous`, `pinned`,
/// `anchor`, `hide`, a numeric budget, the plane's leaf and subtree packing set on, `circle_lift` and
/// `tree_direction: Right`, named by the 3D name), and [`LayoutError::NotImplemented`] for the presets of another
/// engine.
pub fn create(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>> {
    if options.dimensions == Dimensions::Three {
        let layout = options.preset.name_in(options.dimensions);
        if let Some(option) = space::refused(options) {
            return Err(LayoutError::Unsupported { option, layout });
        }
        return match options.preset {
            Preset::Tree | Preset::Layered | Preset::Radial | Preset::Balloon | Preset::Circle => {
                Ok(Box::new(Placed::new(input, options)))
            }
            _ => Err(LayoutError::NotImplemented { layout }),
        };
    }
    let layout = options.preset.name();
    if let Some(option) = [
        ("previous", options.previous.is_some()),
        ("pinned", options.pinned.is_some()),
        ("anchor", options.anchor.is_some()),
        ("hide", options.hide != Hide::None),
        // Placed at create: no iterations for a budget to cap
        ("budget", options.budget != kosmeo_core::WorkBudget::Auto),
    ]
    .into_iter()
    .find_map(|(option, set)| set.then_some(option))
    {
        return Err(LayoutError::Unsupported { option, layout });
    }
    match options.preset {
        Preset::Tree | Preset::Layered | Preset::Radial | Preset::Balloon | Preset::Circle => {
            Ok(Box::new(Placed::new(input, options)))
        }
        _ => Err(LayoutError::NotImplemented { layout }),
    }
}

/// A layout placed at once (`tree`, `layered`, `circle`), so the first step is the last.
struct Placed {
    graph: Graph,
    boxes: Boxes,
    p: Vec<Point>,
    /// The positions of a 3D form; `p` is empty then.
    space: Option<Vec<Point3>>,
    flat: Vec<f32>,
    edge_length: f64,
    /// What `clear_overlaps` left for the measures.
    budget: Budget,
    measures: bool,
    chosen: kosmeo_core::Chosen,
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "positions are reported in f32; layouts stay far inside its range"
)]
fn narrow(value: f64) -> f32 {
    value as f32
}

impl Placed {
    fn new(input: &GraphInput, options: &LayoutOptions) -> Self {
        let graph = Graph::new(input);
        let boxes = Boxes::new(input, &options.tuning);
        let n = graph.node_count();
        let unit = f64::from(options.edge_length);
        let length = pitch(&boxes.radius, unit, options.compactness);
        let mut budget = Budget::new(options.result_budget);
        // Only grown: pushing would take nodes off their rows and rings, and rings keep their shape
        let flat_rows = options.dimensions == Dimensions::Two
            && matches!(options.preset, Preset::Tree | Preset::Layered);
        let room = if flat_rows {
            Room::Rows
        } else {
            Room::Share(0.0)
        };
        let fixed = vec![false; n];
        if options.dimensions == Dimensions::Three {
            let (mut p, start, breadth) =
                space::place(input, &graph, &boxes.radius, length, options);
            if options.clear_overlaps == Switch::On {
                clear_overlaps(&mut p, &boxes, &fixed, room, &mut budget);
            }
            let flat = p.iter().flatten().map(|&x| narrow(x)).collect();
            return Self {
                graph,
                boxes,
                p: Vec::new(),
                space: Some(p),
                flat,
                edge_length: unit,
                budget,
                measures: options.measures.unwrap_or(true),
                chosen: kosmeo_core::Chosen {
                    engine: "layered",
                    circle_start: start,
                    layering: breadth.map(layering_name),
                    ..kosmeo_core::Chosen::default()
                },
            };
        }
        let half: Vec<f64> = (0..n)
            .map(|v| boxes.radius[v].max(boxes.caption[v][0] / 2.0))
            .collect();
        let mut chosen = kosmeo_core::Chosen {
            engine: "layered",
            ..kosmeo_core::Chosen::default()
        };
        let stacking =
            (options.leaf_stacking != Switch::Off).then_some(trees::stack::Stacking::Fan);
        let mut p = match options.preset {
            Preset::Layered => {
                let (p, breadth) = layered(input, &graph, &half, length, options);
                chosen.layering = Some(layering_name(breadth));
                p
            }
            Preset::Circle => {
                let (p, start) = circle(input, &boxes.radius, &half, length, options);
                chosen.circle_start = Some(start);
                chosen.circle_lift = Some(options.circle_lift);
                p
            }
            Preset::Tree => {
                let (p, width, band, reason) =
                    tree_choose(input, &graph, &half, length, options, stacking);
                chosen.block_width = stacking.map(|_| width);
                chosen.band_width = reason.map(|_| band);
                chosen.band_reason = reason;
                let (p, direction) = directed(p, &half, &input.edges, options);
                chosen.tree_direction = Some(direction);
                p
            }
            Preset::Radial => {
                let (p, width) = radial_choose(input, &graph, &half, length, options, stacking);
                chosen.block_width = stacking.map(|_| width);
                p
            }
            _ => tree(input, &graph, &half, length, options),
        };
        centre(&mut p);
        if options.clear_overlaps == Switch::On {
            clear_overlaps(&mut p, &boxes, &fixed, room, &mut budget);
        }
        let flat = p
            .iter()
            .flat_map(|q| [narrow(q[0]), narrow(q[1])])
            .collect();
        Self {
            graph,
            boxes,
            p,
            space: None,
            flat,
            edge_length: unit,
            budget,
            measures: options.measures.unwrap_or(options.frame.is_none()),
            chosen,
        }
    }
}

/// `tree`: each component's spanning tree from its root, each depth a row L apart, placed tidy or compact
/// (`tree_style`), the trees left to right, the largest first, each just clear of the one before.
fn tree(
    input: &GraphInput,
    graph: &Graph,
    half: &[f64],
    length: f64,
    options: &LayoutOptions,
) -> Vec<Point> {
    let n = graph.node_count();
    let forest = trees::forest(input, graph, options.main_node.map(|m| m as usize));
    let mut p = vec![[0.0; 2]; n];
    let mut right_edge = f64::NEG_INFINITY;
    for (part, root) in &forest.parts {
        let gap = NODE_GAP * length;
        // Each part on its own: rows for `tree`, rings for `radial`, nested circles for `balloon`
        let local: Vec<Point> = match options.preset {
            Preset::Radial => {
                trees::radial::place(&forest.children, &forest.depth, *root, half, length, gap)
            }
            Preset::Balloon => trees::balloon::place(&forest.children, *root, half, length, gap),
            _ => {
                let x = match options.tree_style {
                    TreeStyle::Tidy => trees::tidy::place(&forest.children, *root, half, gap),
                    TreeStyle::Compact => {
                        compact(&forest, *root, half, gap, options.x_simplex_up_to as usize)
                    }
                };
                (0..n)
                    .map(|v| [x[v], -f64::from(forest.depth[v]) * length])
                    .collect()
            }
        };
        let left = part
            .iter()
            .map(|&v| local[v][0] - half[v])
            .fold(f64::INFINITY, f64::min);
        let right = part
            .iter()
            .map(|&v| local[v][0] + half[v])
            .fold(f64::NEG_INFINITY, f64::max);
        let offset = if right_edge.is_finite() {
            right_edge + TREE_GAP * length - left
        } else {
            -left
        };
        for &v in part {
            p[v] = [local[v][0] + offset, local[v][1]];
        }
        right_edge = right + offset;
    }
    p
}

/// The aspect (width over height) a stacked tree aims for without a frame, and a wrapped `layered` drawing.
const ASPECT: f64 = 4.0 / 3.0;
/// Leaves to a block's top row the search for the aspect tries; past the widest block, no stacking.
const ACROSS: [usize; 14] = [2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192];

/// `tree` with leaf stacking (`stacking`, none for every leaf in its row): the blocks' width is searched on the tidy
/// placement for the drawing nearest the frame's aspect (or [`ASPECT`]), or taken from `block_width`; with
/// `leaf_stacking: Auto` the blocks are kept only when they beat the tree without, in its own style. Public for the
/// measurements, which compare the styles of stacking.
#[doc(hidden)]
pub fn tree_stacked(
    input: &GraphInput,
    graph: &Graph,
    half: &[f64],
    length: f64,
    options: &LayoutOptions,
    stacking: Option<trees::stack::Stacking>,
) -> Vec<Point> {
    tree_choose(input, graph, half, length, options, stacking).0
}

/// Band widths, in L, the search for subtree rows tries; past the widest drawing, no bands.
const BANDS: [u32; 14] = [4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384];

/// [`tree_stacked`] with subtree rows (`subtree_rows`): the drawing with the block width kept (0 for none), the
/// band width kept in L (0 for none) and why (`None` with `subtree_rows: Off`). The band width is searched for the
/// drawing nearest the frame's aspect (or [`ASPECT`]), or taken from `band_width`; with `subtree_rows: Auto` the bands
/// are kept only when they beat the drawing without by the same key as leaf blocks, except for a drawing more than
/// [`WRAP_ABOVE`] times that aspect, which is always banded, unscored (`layered`'s rule).
fn tree_choose(
    input: &GraphInput,
    graph: &Graph,
    half: &[f64],
    length: f64,
    options: &LayoutOptions,
    stacking: Option<trees::stack::Stacking>,
) -> (Vec<Point>, u32, u32, Option<&'static str>) {
    let (p, width, stack) = tree_blocks(input, graph, half, length, options, stacking);
    if options.subtree_rows == Switch::Off {
        return (p, width, 0, None);
    }
    let forest = trees::forest(input, graph, options.main_node.map(|m| m as usize));
    let target = options
        .frame
        .map_or(ASPECT, |[w, h]| f64::from(w) / f64::from(h).max(1.0));
    let extent = |p: &[Point]| -> [f64; 2] {
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for (q, &h) in p.iter().zip(half) {
            for k in 0..2 {
                low[k] = low[k].min(q[k] - h);
                high[k] = high[k].max(q[k] + h);
            }
        }
        [high[0] - low[0], (high[1] - low[1]).max(1e-9)]
    };
    let [w, h] = extent(&p);
    let widest = w / length;
    let reason = match options.subtree_rows {
        Switch::On => "on",
        _ if w / h > WRAP_ABOVE * target => "wide",
        _ => "auto",
    };
    let candidates: Vec<u32> = match options.band_width {
        Some(band) => vec![band.max(1)],
        None => BANDS
            .into_iter()
            .filter(|&b| f64::from(b) < widest)
            .collect(),
    };
    let past = |p: &[Point]| -> f64 {
        let [w, h] = extent(p);
        math::ln(w / h / target)
    };
    let walks = Walks::default();
    let best = nearest(&candidates, |band| {
        let banded = rows(
            &forest,
            half,
            length,
            options,
            stack,
            Some(f64::from(band) * length),
            &walks,
        );
        (past(&banded), banded)
    });
    match best {
        Some((band, banded))
            if reason != "auto"
                || quality(&banded, half, &input.edges, options.frame, false)
                    < quality(&p, half, &input.edges, options.frame, false) =>
        {
            (banded, width, band, Some(reason))
        }
        _ => (p, width, 0, Some(reason)),
    }
}

/// The band width whose drawing is nearest the aspect aimed for, with that drawing. `draw` gives how far a drawing is
/// past the aspect, below 0 when it is too tall, and the drawing. A wider band makes a wider drawing, so halving the
/// widths finds the two on either side of the aspect without drawing them all.
fn nearest<T>(widths: &[u32], draw: impl Fn(u32) -> (f64, T)) -> Option<(u32, T)> {
    let mut best: Option<(f64, u32, T)> = None;
    let (mut from, mut to) = (0, widths.len());
    while from < to {
        let middle = usize::midpoint(from, to);
        let (past, drawing) = draw(widths[middle]);
        if past < 0.0 {
            from = middle + 1;
        } else {
            to = middle;
        }
        if best
            .as_ref()
            .is_none_or(|(least, _, _)| past.abs() < *least)
        {
            best = Some((past.abs(), widths[middle], drawing));
        }
    }
    best.map(|(_, width, drawing)| (width, drawing))
}

/// The block widths to try: the one given, or the search's.
fn widths(options: &LayoutOptions, widest: usize) -> Vec<usize> {
    match options.block_width {
        Some(width) => vec![width.max(1) as usize],
        None => ACROSS.into_iter().filter(|&a| a < widest).collect(),
    }
}

/// The leaf blocks of [`tree_stacked`]: the drawing, the block width kept (0 for none) and the stacking it was drawn
/// with.
#[allow(clippy::type_complexity, reason = "the drawing and how it was drawn")]
fn tree_blocks(
    input: &GraphInput,
    graph: &Graph,
    half: &[f64],
    length: f64,
    options: &LayoutOptions,
    stacking: Option<trees::stack::Stacking>,
) -> (Vec<Point>, u32, Option<(usize, trees::stack::Stacking)>) {
    let Some(style) = stacking else {
        return (tree(input, graph, half, length, options), 0, None);
    };
    let forest = trees::forest(input, graph, options.main_node.map(|m| m as usize));
    let widest = forest
        .children
        .iter()
        .map(|kids| {
            kids.iter()
                .filter(|&&c| forest.children[c as usize].is_empty())
                .count()
        })
        .max()
        .unwrap_or(0);
    let target = options
        .frame
        .map_or(ASPECT, |[w, h]| f64::from(w) / f64::from(h).max(1.0));
    let miss = |p: &[Point]| -> f64 {
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for (q, &h) in p.iter().zip(half) {
            for k in 0..2 {
                low[k] = low[k].min(q[k] - h);
                high[k] = high[k].max(q[k] + h);
            }
        }
        let aspect = (high[0] - low[0]) / (high[1] - low[1]).max(1e-9);
        math::ln(aspect / target).abs()
    };
    // The block widths, nearest the aspect first; with blocks the rows are always the tidy walk (see `rows_once`),
    // so the search's placements are the final ones. The miss falls then rises with the width: stop after two
    // widths that don't improve
    let mut best: Option<(f64, usize, Vec<Point>)> = None;
    let mut worse = 0;
    for across in widths(options, widest) {
        let p = rows(
            &forest,
            half,
            length,
            options,
            Some((across, style)),
            None,
            &Walks::default(),
        );
        let score = miss(&p);
        if best.as_ref().is_none_or(|(b, _, _)| score < *b) {
            best = Some((score, across, p));
            worse = 0;
        } else {
            worse += 1;
            if worse == 2 {
                break;
            }
        }
    }
    let width = |across: usize| u32::try_from(across).unwrap_or(u32::MAX);
    if options.leaf_stacking == Switch::On
        && let Some((_, across, stacked)) = best
    {
        return (stacked, width(across), Some((across, style)));
    }
    // Never worse than no blocks in the tree's own style (Steven, 2026-12-01): kept only when it puts fewer nodes
    // on edges (with a frame: fewer overlaps plus nodes on edges as drawn), then when it is narrower
    let plain = rows(
        &forest,
        half,
        length,
        options,
        None,
        None,
        &Walks::default(),
    );
    match best {
        Some((_, across, stacked))
            if quality(&stacked, half, &input.edges, options.frame, false)
                < quality(&plain, half, &input.edges, options.frame, false) =>
        {
            (stacked, width(across), Some((across, style)))
        }
        _ => (plain, 0, None),
    }
}

/// `tree` turned to grow right (depth along x, the first child on top) when `tree_direction` asks, or with `Auto`
/// when a frame is given and draws the turned tree with fewer overlaps plus nodes on edges; otherwise as placed.
fn directed(
    p: Vec<Point>,
    half: &[f64],
    edges: &[[u32; 2]],
    options: &LayoutOptions,
) -> (Vec<Point>, &'static str) {
    let turned = |p: &[Point]| -> Vec<Point> { p.iter().map(|q| [-q[1], -q[0]]).collect() };
    match (options.tree_direction, options.frame) {
        (kosmeo_core::TreeDirection::Right, _) => (turned(&p), "right"),
        (kosmeo_core::TreeDirection::Auto, Some(frame)) => {
            let right = turned(&p);
            let drawn = |q: &[Point]| quality(q, half, edges, Some(frame), false).1;
            if drawn(&right) < drawn(&p) {
                (right, "right")
            } else {
                (p, "down")
            }
        }
        _ => (p, "down"),
    }
}

/// How a drawing with leaf blocks compares with one without, lower better: crossings, then nodes on edges (with a
/// frame, overlaps plus nodes on edges as drawn, fitted to it), then its width (`round`: its longer side).
fn quality(
    p: &[Point],
    half: &[f64],
    edges: &[[u32; 2]],
    frame: Option<[f32; 2]>,
    round: bool,
) -> (u64, u64, u64) {
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for (q, &h) in p.iter().zip(half) {
        for k in 0..2 {
            low[k] = low[k].min(q[k] - h);
            high[k] = high[k].max(q[k] + h);
        }
    }
    let (width, height) = (high[0] - low[0], high[1] - low[1]);
    let count = match frame {
        Some([w, h]) => {
            let scale = (f64::from(w) / width.max(1e-9)).min(f64::from(h) / height.max(1e-9));
            let drawn: Vec<Point> = p.iter().map(|q| [q[0] * scale, q[1] * scale]).collect();
            let (overlaps, hits) = kosmeo_core::measure::drawn_overlaps(&drawn, half, edges);
            u64::from(overlaps) + u64::from(hits)
        }
        None => u64::from(kosmeo_core::measure::drawn_overlaps(p, half, edges).1),
    };
    let side = if round { width.max(height) } else { width };
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a width in layout units"
    )]
    let wide = side.max(0.0) as u64;
    let crossed = kosmeo_core::measure::crossings(p, edges, &mut Budget::new(QUALITY_CHECKS))
        .map_or(u64::MAX, u64::from);
    (crossed, count, wide)
}

/// Candidate checks the never-worse comparison may spend on crossings; past it a drawing counts as crossing most.
const QUALITY_CHECKS: u64 = 20_000_000;

/// `radial` with leaf stacking (`stacking`, none for every leaf on its ring): each node's leaves beyond the block
/// width in a fan block inside its wedge (see [`trees::stack::Stacked::place_radial`]), the width searched for the
/// smallest drawing or taken from `block_width`; with `leaf_stacking: Auto` kept only when it beats radial without.
/// Public for the measurements.
#[doc(hidden)]
pub fn radial_stacked(
    input: &GraphInput,
    graph: &Graph,
    half: &[f64],
    length: f64,
    options: &LayoutOptions,
    stacking: Option<trees::stack::Stacking>,
) -> Vec<Point> {
    radial_choose(input, graph, half, length, options, stacking).0
}

/// [`radial_stacked`], with the block width kept (0 for none).
fn radial_choose(
    input: &GraphInput,
    graph: &Graph,
    half: &[f64],
    length: f64,
    options: &LayoutOptions,
    stacking: Option<trees::stack::Stacking>,
) -> (Vec<Point>, u32) {
    let forest = trees::forest(input, graph, options.main_node.map(|m| m as usize));
    let Some(style) = stacking else {
        return (radial_rows(&forest, half, length, None), 0);
    };
    let widest = forest
        .children
        .iter()
        .map(|kids| {
            kids.iter()
                .filter(|&&c| forest.children[c as usize].is_empty())
                .count()
        })
        .max()
        .unwrap_or(0);
    // The drawing's extent: the longer side of its box
    let extent = |p: &[Point]| {
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for q in p {
            for k in 0..2 {
                low[k] = low[k].min(q[k]);
                high[k] = high[k].max(q[k]);
            }
        }
        (high[0] - low[0]).max(high[1] - low[1])
    };
    let plain = radial_rows(&forest, half, length, None);
    let always = options.leaf_stacking == Switch::On;
    let mut best: (f64, Option<usize>) = (
        if always {
            f64::INFINITY
        } else {
            extent(&plain)
        },
        None,
    );
    let mut worse = 0;
    for across in widths(options, widest) {
        let size = extent(&radial_rows(&forest, half, length, Some((across, style))));
        if size < best.0 {
            best = (size, Some(across));
            worse = 0;
        } else {
            worse += 1;
            if worse == 2 {
                break;
            }
        }
    }
    let Some(across) = best.1 else {
        return (plain, 0);
    };
    let stacked = radial_rows(&forest, half, length, Some((across, style)));
    let width = u32::try_from(across).unwrap_or(u32::MAX);
    // Never worse than no blocks (as for `tree`), unless stacking is asked for outright
    if always
        || quality(&stacked, half, &input.edges, options.frame, true)
            < quality(&plain, half, &input.edges, options.frame, true)
    {
        (stacked, width)
    } else {
        (plain, 0)
    }
}

/// The rings of `radial` for every part of `forest`, with leaf blocks when `stack` is set, the parts side by side. A
/// parent whose leaves don't fit its block keeps them on the ring, and the rings are laid out again, up to
/// [`RESTACK`] times.
fn radial_rows(
    forest: &trees::Forest,
    half: &[f64],
    length: f64,
    stack: Option<(usize, trees::stack::Stacking)>,
) -> Vec<Point> {
    let mut skip = vec![false; half.len()];
    for _ in 0..RESTACK {
        let (p, misfits) = radial_once(forest, half, length, stack, &skip);
        if misfits.is_empty() {
            return p;
        }
        for v in misfits {
            skip[v] = true;
        }
    }
    radial_once(forest, half, length, None, &skip).0
}

/// [`radial_rows`] once, with the parents `skip` marks unstacked: the positions and the parents whose leaves didn't
/// fit their block.
fn radial_once(
    forest: &trees::Forest,
    half: &[f64],
    length: f64,
    stack: Option<(usize, trees::stack::Stacking)>,
    skip: &[bool],
) -> (Vec<Point>, Vec<usize>) {
    let n = half.len();
    let gap = NODE_GAP * length;
    let row_gap = EDGE_GAP * length;
    let plan = stack.map(|(across, style)| {
        let mut plan = trees::stack::plan(
            &forest.children,
            &forest.depth,
            half,
            length,
            gap,
            row_gap,
            across,
            style,
            skip,
        );
        let roots: Vec<usize> = forest.parts.iter().map(|&(_, root)| root).collect();
        plan.centre_blocks(&roots);
        plan
    });
    let (children, depth, wide) = match &plan {
        Some(plan) => (&plan.children, &plan.depth, &plan.half),
        None => (&forest.children, &forest.depth, &half.to_vec()),
    };
    let mut p = vec![[0.0; 2]; n];
    let mut misfits = Vec::new();
    let mut right_edge = f64::NEG_INFINITY;
    for (part, root) in &forest.parts {
        let (mut local, wedge) =
            trees::radial::place_wedges(children, depth, *root, wide, length, gap);
        if let Some(plan) = &plan {
            misfits.extend(plan.place_radial(&mut local, &wedge, half, gap, row_gap));
        }
        let left = part
            .iter()
            .map(|&v| local[v][0] - half[v])
            .fold(f64::INFINITY, f64::min);
        let right = part
            .iter()
            .map(|&v| local[v][0] + half[v])
            .fold(f64::NEG_INFINITY, f64::max);
        let offset = if right_edge.is_finite() {
            right_edge + TREE_GAP * length - left
        } else {
            -left
        };
        for &v in part {
            p[v] = [local[v][0] + offset, local[v][1]];
        }
        right_edge = right + offset;
    }
    (p, misfits)
}

/// Times a stacked tree is laid out again with the parents whose leaves found no room in their block left unstacked.
const RESTACK: usize = 4;

/// The rows of `tree` for every part of `forest`, with leaf blocks of `across` leaves to a top row when `stack` is
/// set, and each part's root's subtrees in bands at most `band` wide when set ([`bands::banded`]), the parts side by
/// side. A parent whose leaves found no room in its block (the layout left it far off the block) keeps its leaves in
/// the row, and the tree is laid out again, up to [`RESTACK`] times.
/// The compact walks of subtrees by their root, kept across the band widths [`tree_choose`] tries (a subtree's walk
/// doesn't depend on the band): each as `(node, x)` for the subtree's own nodes.
type Walks = std::cell::RefCell<std::collections::HashMap<usize, Vec<(u32, f64)>>>;

#[allow(
    clippy::too_many_arguments,
    reason = "the forest, its spacing, how it is stacked and the walks kept"
)]
fn rows(
    forest: &trees::Forest,
    half: &[f64],
    length: f64,
    options: &LayoutOptions,
    stack: Option<(usize, trees::stack::Stacking)>,
    band: Option<f64>,
    walks: &Walks,
) -> Vec<Point> {
    let mut skip = vec![false; half.len()];
    for _ in 0..RESTACK {
        let (p, overflow) = rows_once(forest, half, length, options, stack, band, &skip, walks);
        if overflow.is_empty() {
            return p;
        }
        for v in overflow {
            skip[v] = true;
        }
    }
    rows_once(forest, half, length, options, stack, band, &skip, walks).0
}

/// [`rows`] once, with the parents `skip` marks unstacked: the positions and the parents whose leaves found no room.
#[allow(
    clippy::too_many_arguments,
    reason = "the forest, its spacing, how it is stacked and the walks kept"
)]
fn rows_once(
    forest: &trees::Forest,
    half: &[f64],
    length: f64,
    options: &LayoutOptions,
    stack: Option<(usize, trees::stack::Stacking)>,
    band: Option<f64>,
    skip: &[bool],
    walks: &Walks,
) -> (Vec<Point>, Vec<usize>) {
    let n = half.len();
    let gap = NODE_GAP * length;
    let row_gap = EDGE_GAP * length;
    let (children, depth, wide, over, plan) = match stack {
        Some((across, style)) => {
            let plan = trees::stack::plan(
                &forest.children,
                &forest.depth,
                half,
                length,
                gap,
                row_gap,
                across,
                style,
                skip,
            );
            (
                plan.children.clone(),
                plan.depth.clone(),
                plan.half.clone(),
                plan.over_first.clone(),
                Some((plan, style)),
            )
        }
        None => (
            forest.children.clone(),
            forest.depth.clone(),
            half.to_vec(),
            Vec::new(),
            None,
        ),
    };
    let laid = trees::Forest {
        parts: Vec::new(),
        children,
        depth,
    };
    let mut p = vec![[0.0; 2]; n];
    let mut overflow = Vec::new();
    let mut right_edge = f64::NEG_INFINITY;
    for (part, root) in &forest.parts {
        // With blocks, the tidy walk with each stacking parent over its block (dot-style coordinates can't promise
        // that, and a parent off its block sends its edges across its neighbours'); without, the tree's own style
        let walk = |root: usize| match (options.tree_style, &plan) {
            (_, Some(_)) => trees::tidy::place_over(&laid.children, root, &wide, gap, &over),
            (TreeStyle::Tidy, None) => trees::tidy::place(&laid.children, root, &wide, gap),
            (TreeStyle::Compact, None) => {
                compact(&laid, root, &wide, gap, options.x_simplex_up_to as usize)
            }
        };
        let block_of = |v: usize| plan.as_ref().and_then(|(plan, _)| plan.block_of(v));
        // The tidy walk places a subtree the same alone or in the whole tree, so its walk of the part serves every
        // subtree; dot-style coordinates don't, so compact without blocks walks each subtree on its own
        let separable = plan.is_some() || options.tree_style == TreeStyle::Tidy;
        let x = if separable {
            walk(*root)
        } else if band.is_some() {
            trees::tidy::place(&laid.children, *root, &wide, gap)
        } else {
            Vec::new()
        };
        // One buffer serves every subtree, as only the subtree's own nodes are read from it
        let shared = std::cell::RefCell::new(Vec::new());
        let sub = |top: usize, read: &mut dyn FnMut(&[f64])| {
            if separable {
                return read(&x);
            }
            let mut walks = walks.borrow_mut();
            let kept = walks.entry(top).or_insert_with(|| {
                compact_own(&laid, top, &wide, gap, options.x_simplex_up_to as usize)
            });
            let mut full = shared.borrow_mut();
            full.resize(n, 0.0);
            for &(v, at) in kept.iter() {
                full[v as usize] = at;
            }
            read(&full);
        };
        // Leaf blocks are nodes of their own, past the graph's
        let mut local = vec![[0.0; 2]; laid.children.len()];
        let in_bands = band.is_some_and(|band| {
            let banding = bands::Banding {
                children: &laid.children,
                wide: &wide,
                width: &bands::widths(&laid.children, &wide, *root, &x),
                walk: &sub,
                block_of: &block_of,
                length,
                gap,
                band,
            };
            banding.place(*root, &mut local)
        });
        if !in_bands {
            sub(*root, &mut |x| {
                for (v, q) in local.iter_mut().enumerate() {
                    *q = [x[v], -f64::from(laid.depth[v]) * length];
                }
            });
        }
        if let Some((plan, style)) = &plan {
            let mut mine = vec![false; n];
            for &v in part {
                mine[v] = true;
            }
            overflow.extend(plan.place(&mut local, &mine, half, length, gap, row_gap, *style));
        }
        let left = part
            .iter()
            .map(|&v| local[v][0] - half[v])
            .fold(f64::INFINITY, f64::min);
        let right = part
            .iter()
            .map(|&v| local[v][0] + half[v])
            .fold(f64::NEG_INFINITY, f64::max);
        let offset = if right_edge.is_finite() {
            right_edge + TREE_GAP * length - left
        } else {
            -left
        };
        for &v in part {
            p[v] = [local[v][0] + offset, local[v][1]];
        }
        right_edge = right + offset;
    }
    (p, overflow)
}

/// The tree under `root` placed after dot's layout: its depths as layers, each in depth-first order (so no edges cross),
/// then Brandes and Köpf.
fn compact(
    forest: &trees::Forest,
    root: usize,
    half: &[f64],
    gap: f64,
    x_up_to: usize,
) -> Vec<f64> {
    let mut out = vec![0.0; half.len()];
    for (v, x) in compact_own(forest, root, half, gap, x_up_to) {
        out[v as usize] = x;
    }
    out
}

/// [`compact`], for the nodes of the tree under `root` alone, as `(node, x)`.
fn compact_own(
    forest: &trees::Forest,
    root: usize,
    half: &[f64],
    gap: f64,
    x_up_to: usize,
) -> Vec<(u32, f64)> {
    // The tree's own nodes numbered 0.. in depth-first order, so its coordinates cost only its own size
    let mut local = Vec::new();
    let mut layers: Vec<Vec<u32>> = Vec::new();
    let mut edges = Vec::new();
    let mut stack = vec![(root, None::<u32>)];
    while let Some((v, parent)) = stack.pop() {
        let at = u32::try_from(local.len()).expect("nodes fit in u32");
        local.push(v);
        let depth = forest.depth[v] as usize;
        if layers.len() <= depth {
            layers.resize(depth + 1, Vec::new());
        }
        layers[depth].push(at);
        if let Some(parent) = parent {
            edges.push([parent, at]);
        }
        for &c in forest.children[v].iter().rev() {
            stack.push((c as usize, Some(at)));
        }
    }
    let widths: Vec<f64> = local.iter().map(|&v| half[v]).collect();
    let mut x = if exact(&widths, &edges, x_up_to) {
        let mut children = vec![Vec::new(); local.len()];
        for &[parent, child] in &edges {
            children[parent as usize].push(child);
        }
        let tidy = trees::tidy::place(&children, 0, &widths, gap);
        coords::simplex(&layers, &edges, local.len(), &widths, gap, gap, Some(&tidy))
    } else {
        coords::place(&layers, &edges, local.len(), &widths, gap, gap)
    };
    centre_parents(&layers, &edges, &widths, gap, &mut x);
    local
        .iter()
        .zip(x)
        .map(|(&v, x)| (u32::try_from(v).expect("nodes fit in u32"), x))
        .collect()
}

/// Each parent moved to the median of its children where its row leaves room, from the bottom row up: dot's placement
/// leaves many anywhere in a range of equal cost, often at one end. The median keeps the edges to the children
/// shortest and, for two children, is their midpoint. A parent never comes closer to its neighbours in the row than
/// their separation, and never past the drawing's extent, so the width stays.
fn centre_parents(layers: &[Vec<u32>], edges: &[[u32; 2]], half: &[f64], gap: f64, x: &mut [f64]) {
    let n = x.len();
    let mut children = vec![Vec::new(); n];
    for &[parent, child] in edges {
        children[parent as usize].push(child as usize);
    }
    let low = (0..n).map(|v| x[v] - half[v]).fold(f64::INFINITY, f64::min);
    let high = (0..n)
        .map(|v| x[v] + half[v])
        .fold(f64::NEG_INFINITY, f64::max);
    for layer in layers.iter().rev() {
        for i in 0..layer.len() {
            let v = layer[i] as usize;
            if children[v].is_empty() {
                continue;
            }
            let mut below: Vec<f64> = children[v].iter().map(|&c| x[c]).collect();
            below.sort_by(f64::total_cmp);
            let m = below.len();
            let median = if m % 2 == 1 {
                below[m / 2]
            } else {
                f64::midpoint(below[m / 2 - 1], below[m / 2])
            };
            let from = i.checked_sub(1).map_or(low + half[v], |l| {
                x[layer[l] as usize] + half[layer[l] as usize] + gap + half[v]
            });
            let to = layer.get(i + 1).map_or(high - half[v], |&r| {
                x[r as usize] - half[r as usize] - gap - half[v]
            });
            if from <= to {
                x[v] = median.clamp(from, to);
            }
        }
    }
}

/// The most nodes of the auxiliary graph (nodes, virtual ones included, plus edges) that network-simplex coordinates run on;
/// above, Brandes and Köpf. Set from measurement (experiment 33): a tree of 2,000 nodes takes 54 ms natively, 3,000
/// 119 ms, 10,000 1.8 s.
pub const X_SIMPLEX_UP_TO: usize = 4_000;

/// Whether the auxiliary graph is small enough for network-simplex coordinates.
fn exact(half: &[f64], edges: &[[u32; 2]], x_up_to: usize) -> bool {
    half.len() + edges.len() <= x_up_to
}

/// Coordinates as dot sets them ([`coords::simplex`]) up to [`X_SIMPLEX_UP_TO`], Brandes and Köpf above.
fn coordinates(
    layers: &[Vec<u32>],
    edges: &[[u32; 2]],
    real: usize,
    half: &[f64],
    gap: f64,
    edge_gap: f64,
    x_up_to: usize,
) -> Vec<f64> {
    if exact(half, edges, x_up_to) {
        coords::simplex(layers, edges, real, half, gap, edge_gap, None)
    } else {
        coords::place(layers, edges, real, half, gap, edge_gap)
    }
}

/// `layered`: edges reversed where a cycle needs it, layers (network simplex or longest path), long edges split into
/// virtual nodes, the layers ordered for few crossings, then Brandes and Köpf; each layer a row L apart, top down.
/// `circle`: every node on one circle in the ring order ([`ring::order`]), at equal angles, the circle just large
/// enough that neighbours hold the largest node circle (`radius`, captions left to the renderer) plus the gap of a
/// row. With `circle_lift`, nodes an edge skims move out past the circle by their half width (`half`).
fn circle(
    input: &GraphInput,
    node_radius: &[f64],
    half: &[f64],
    length: f64,
    options: &LayoutOptions,
) -> (Vec<Point>, &'static str) {
    let n = half.len();
    let main = options.main_node.map(|m| m as usize);
    let (ring, start) = ring::order_with(
        n,
        &input.edges,
        main,
        options.sift_up_to as usize,
        options.circle_start,
    );
    let gap = NODE_GAP * length;
    let mut p = vec![[0.0; 2]; n];
    if n < 2 {
        return (p, start);
    }
    #[allow(clippy::cast_precision_loss, reason = "positions on a ring")]
    let step = std::f64::consts::TAU / n as f64;
    let widest = node_radius.iter().copied().fold(0.0, f64::max);
    let radius = (2.0 * widest + gap) / (2.0 * math::sin(step / 2.0));
    let mut angle = vec![0.0; n];
    for (i, &v) in ring.iter().enumerate() {
        #[allow(clippy::cast_precision_loss, reason = "positions on a ring")]
        let at = (i as f64 + 0.5) * step;
        angle[v as usize] = at;
    }
    // A node an edge skims (an edge between two nodes near it on the circle) moves out past the circle, where no
    // edge reaches: by its own radius plus the clearance, a round at a time while that frees nodes
    let mut lift = vec![0.0; n];
    let place = |lift: &[f64], p: &mut [Point]| {
        for v in 0..n {
            let r = radius + lift[v];
            p[v] = [r * math::cos(angle[v]), r * math::sin(angle[v])];
        }
    };
    place(&lift, &mut p);
    if !options.circle_lift {
        return (p, start);
    }
    let shortest = radius * step;
    for _ in 0..LIFT_ROUNDS {
        let skimmed = skimmed(&ring, &p, half, &lift, &input.edges, shortest);
        if skimmed.is_empty() {
            break;
        }
        for v in skimmed {
            lift[v] += half[v] + CLEAR;
        }
        place(&lift, &mut p);
    }
    (p, start)
}

/// Rounds of lifting nodes off the edges that skim them.
const LIFT_ROUNDS: usize = 16;
/// How far past its radius an edge must pass a node, in layout units.
const CLEAR: f64 = 1.0;

/// The nodes an edge passes closer than their radius plus [`CLEAR`], with the nodes around a circle in `ring` order,
/// each `lift` past it (`shortest` the least arc between neighbours). An edge can come that close only to nodes
/// inside its shorter arc near its ends, so only those are checked: per end, as many steps as the edge's angle
/// leaves room for, more when its ends are lifted (which carries the edge outward over the nodes between).
fn skimmed(
    ring: &[u32],
    placed: &[Point],
    half: &[f64],
    lift: &[f64],
    edges: &[[u32; 2]],
    shortest: f64,
) -> Vec<usize> {
    let size = ring.len();
    let mut at = vec![0_usize; size];
    for (i, &v) in ring.iter().enumerate() {
        at[v as usize] = i;
    }
    let widest = half.iter().copied().fold(0.0, f64::max) + CLEAR;
    let mut hit = vec![false; size];
    for &[a, b] in edges {
        let (a, b) = (a as usize, b as usize);
        if a == b {
            continue;
        }
        // The shorter arc from `from` forward to its other end
        let ahead = (at[b] + size - at[a]) % size;
        let (from, span) = if ahead <= size / 2 {
            (at[a], ahead)
        } else {
            (at[b], size - ahead)
        };
        #[allow(clippy::cast_precision_loss, reason = "positions on a ring")]
        let theta = std::f64::consts::TAU * span as f64 / size as f64;
        let room = shortest * math::sin(theta / 2.0);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a small step count"
        )]
        let steps = if room > 0.0 {
            ((widest + lift[a].max(lift[b])) / room)
                .ceil()
                .min(size as f64) as usize
        } else {
            size
        };
        let inside = span.saturating_sub(1);
        let check = |k: usize, hit: &mut [bool]| {
            let v = ring[(from + k) % size] as usize;
            if !hit[v] && point_segment(placed[v], placed[a], placed[b]) < half[v] + CLEAR {
                hit[v] = true;
            }
        };
        for k in 1..=inside.min(steps) {
            check(k, &mut hit);
        }
        for k in (inside.saturating_sub(steps).max(steps) + 1)..=inside {
            check(k, &mut hit);
        }
    }
    (0..size).filter(|&v| hit[v]).collect()
}

/// The distance from `q` to the segment `a`-`b`.
fn point_segment(q: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    math::hypot(q[0] - a[0] - t * dx, q[1] - a[1] - t * dy)
}

/// More virtual nodes than this per real node (long edges split one per layer they cross) and the ordering leaves
/// the long edges out, so its work follows the graph, not the square of its depth; they are drawn straight.
pub const VIRTUAL_CAP: usize = 20;

/// The layers of `layered` and `stack` and the edges their ordering sees, each pointing down one layer or more:
/// [`Layering`] picks hops from the roots or the longest path (cycles broken first), and past [`VIRTUAL_CAP`] only
/// the edges to the next layer are kept. Also whether the layers are hops (breadth).
pub(crate) fn layering(
    input: &GraphInput,
    graph: &Graph,
    options: &LayoutOptions,
) -> (Vec<u32>, Vec<[u32; 2]>, bool) {
    let n = graph.node_count();
    let flip = cycles::reversed(n, &input.edges);
    let edges = input.edges.iter().zip(&flip).filter(|([a, b], _)| a != b);
    let reversed = edges.clone().filter(|(_, f)| **f).count();
    let breadth = match options.layering {
        Layering::Breadth => true,
        Layering::LongestPath => false,
        Layering::Auto => reversed * 10 > edges.clone().count(),
    };
    let (layer, oriented): (Vec<u32>, Vec<[u32; 2]>) = if breadth {
        let depth = trees::forest(input, graph, options.main_node.map(|m| m as usize)).depth;
        let oriented = edges
            .filter(|([a, b], _)| depth[*a as usize] != depth[*b as usize])
            .map(|(&[a, b], _)| {
                if depth[a as usize] < depth[b as usize] {
                    [a, b]
                } else {
                    [b, a]
                }
            })
            .collect();
        (depth, oriented)
    } else {
        let oriented: Vec<[u32; 2]> = edges
            .map(|(&[a, b], &f)| if f { [b, a] } else { [a, b] })
            .collect();
        (
            layers::assign_up_to(n, &oriented, options.simplex_up_to as usize),
            oriented,
        )
    };
    let virtual_nodes: usize = oriented
        .iter()
        .map(|&[a, b]| (layer[b as usize] - layer[a as usize]) as usize - 1)
        .sum();
    let oriented = if virtual_nodes > VIRTUAL_CAP * n {
        oriented
            .into_iter()
            .filter(|&[a, b]| layer[b as usize] == layer[a as usize] + 1)
            .collect()
    } else {
        oriented
    };
    (layer, oriented, breadth)
}

/// How far past [`ASPECT`] (or the frame's aspect, for `tree`) a `layered` drawing or a tree may run before it wraps.
const WRAP_ABOVE: f64 = 3.0;

/// `layered`'s positions, and whether its layers are hops (breadth). A drawing more than [`WRAP_ABOVE`] times
/// [`ASPECT`] wide wraps as text does: cut along x into equal panels, stacked top to bottom two edge lengths apart,
/// as many as bring it nearest [`ASPECT`]. Each node keeps its place within its panel, so only the edges across a
/// cut grow.
fn layered(
    input: &GraphInput,
    graph: &Graph,
    half: &[f64],
    length: f64,
    options: &LayoutOptions,
) -> (Vec<Point>, bool) {
    let n = half.len();
    let (layer, oriented, breadth) = layering(input, graph, options);
    let split = order::Layered::new(&layer, &oriented);
    let sweeps = options
        .dial(Term::Cross)
        .map_or(1.0, |dial| kosmeo_core::options::dialled(1.0, dial));
    let rows = split.order_with(options.equal_swaps_up_to as usize, sweeps);
    let mut widths = half.to_vec();
    widths.resize(split.layer.len(), 0.0);
    let x = coordinates(
        &rows,
        &split.edges,
        n,
        &widths,
        NODE_GAP * length,
        EDGE_GAP * length,
        options.x_simplex_up_to as usize,
    );
    let (low, high) = x[..n]
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &x| {
            (l.min(x), h.max(x))
        });
    let deepest = layer.iter().copied().max().unwrap_or(0);
    let height = (f64::from(deepest) * length).max(length);
    let band = height + 2.0 * length;
    let panels = if n > 0 && high - low > WRAP_ABOVE * ASPECT * height {
        ((high - low) / (ASPECT * band)).sqrt().ceil()
    } else {
        1.0
    };
    let wide = (high - low) / panels;
    let p = (0..n)
        .map(|v| {
            let s = if panels > 1.0 {
                ((x[v] - low) / wide).floor().min(panels - 1.0)
            } else {
                0.0
            };
            [x[v] - s * wide, -f64::from(layer[v]) * length - s * band]
        })
        .collect();
    (p, breadth)
}

/// `chosen.layering`'s name for breadth layers or not.
fn layering_name(breadth: bool) -> &'static str {
    if breadth { "breadth" } else { "longest-path" }
}

/// The L the layout is placed with: `edge_length`, or with `compactness` set, from its floor (the largest node's
/// diameter plus the edge gap) at 1 to three times it at 0, about nine times the area, as on the other engines.
fn pitch(radius: &[f64], edge_length: f64, compactness: Option<f32>) -> f64 {
    compactness.map_or(edge_length, |c| {
        let largest = radius.iter().fold(0.0_f64, |most, &r| most.max(2.0 * r));
        (largest + EDGE_GAP * edge_length) * math::powf(3.0, 1.0 - f64::from(c))
    })
}

/// Centred on the origin, as the other engines' output.
fn centre(p: &mut [Point]) {
    if p.is_empty() {
        return;
    }
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in p.iter() {
        for k in 0..2 {
            low[k] = low[k].min(q[k]);
            high[k] = high[k].max(q[k]);
        }
    }
    let middle = [
        f64::midpoint(low[0], high[0]),
        f64::midpoint(low[1], high[1]),
    ];
    for q in p.iter_mut() {
        *q = [q[0] - middle[0], q[1] - middle[1]];
    }
}

impl Engine for Placed {
    fn step(&mut self, _n: u32) -> Step {
        Step {
            energy: 0.0,
            done: true,
            fraction: 1.0,
        }
    }

    /// Every phase (layers, order, coordinates) runs at create, so the run is done before its first step.
    fn progress(&self) -> Progress {
        Progress::DONE
    }

    fn positions(&self) -> &[f32] {
        &self.flat
    }

    fn result(&self) -> LayoutResult {
        let n = self.graph.node_count();
        let m = if let Some(p) = self.space.as_ref().filter(|_| self.measures && n > 0) {
            measure3::measure(
                p,
                &self.graph,
                &Pairs::of(&self.graph),
                &self.boxes.radius,
                [self.boxes.clearance, self.boxes.edge_gap],
                self.edge_length,
                &mut self.budget.clone(),
            )
        } else if self.measures && n > 0 && self.space.is_none() {
            measure(
                &self.p,
                &self.graph,
                &Pairs::of(&self.graph),
                &self.boxes,
                Shape::default(),
                self.edge_length,
                &mut self.budget.clone(),
            )
        } else {
            Measures::default()
        };
        LayoutResult {
            positions: self.flat.clone(),
            layer: vec![0; n],
            opacity: vec![1.0; n],
            derived: Vec::new(),
            hidden: Vec::new(),
            hide_candidates: Vec::new(),
            group_bounds: Vec::new(),
            group: None,
            drawn_as: "",
            drawn_reason: "",
            chosen: self.chosen.clone(),
            missed: missed(&m, 0),
            measures: m,
        }
    }
}

#[cfg(test)]
mod tests;
