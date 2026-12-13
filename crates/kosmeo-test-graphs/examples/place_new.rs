//! `place: "new"` on the shared ladder (docs/test-graphs.md) and a small graph: an expansion where `k` new nodes join
//! around an anchor (node 0), each a neighbour of it and every third also of one of its kept neighbours, the kept
//! nodes' previous positions from a finished `classic` run (or from `circle`). Three tables:
//!
//! - Per case: the largest move of a kept node over every frame and the result (exact, must be 0), the frames before
//!   the last in which a new node isn't at its origin (must be 0), the crossings and circle overlaps that involve a
//!   new node at the seeds (before the relax) and in the result, and the native time (create and steps to done) and
//!   units of the relax.
//! - With `hide` (node type B of A, B, C, node `v` of type `v % 3`, the new nodes A and B in turn; previous positions
//!   from `classic` with B hidden): `place: "new"` against today's warm start with `hide` (`previous`, the kept nodes
//!   `pinned`, `anchor`), each scored on the visible part: the largest move of a kept node (visible or hidden), and
//!   the crossings and overlaps that involve a new visible node.
//! - Given a directory, each case is written there (`case-I.txt`: edges, previous positions, the seeds and
//!   kosmeo's result) for graph-ui's `ref_expand.mjs` (its force layout job from the same previous positions and seeds),
//!   and once its `ref-I.txt` files are there, both are scored with the same counters.
//!
//! ```text
//! cargo run --release -p kosmeo-test-graphs --example place_new [-- DIR [seeds]]   # DIR: .claude/ref
//! ```
//!
//! With `PLACE_NEW_LEAVES` set, every new node is a leaf on the anchor only (grafeo-ui's expansion shape).
//!
//! The clock is the example's: the engine reads none.

use std::fmt::Write as _;
use std::time::Instant;

use kosmeo::{GraphInput, Hide, LayoutOptions, Place, Preset};
use kosmeo_core::boxes::Boxes;
use kosmeo_core::warm::Warm;
use kosmeo_core::{Graph, geometry::Point, math};
use kosmeo_test_graphs::{clustered, gnm};

#[allow(clippy::cast_precision_loss, reason = "caption widths are short names")]
fn captions(n: u32) -> Vec<[f32; 2]> {
    (0..n)
        .map(|i| [6.0 * i.to_string().len() as f32, 12.0])
        .collect()
}

/// Node `v`'s type: of the base graph `v % 3`, of the new nodes A and B in turn.
fn types(base: u32, n: u32) -> Vec<u32> {
    (0..n)
        .map(|v| if v < base { v % 3 } else { (v - base) % 2 })
        .collect()
}

/// The base graph's edges plus `k` new nodes: each joins node 0, every third also one of node 0's kept neighbours.
fn expand(base: u32, edges: &[[u32; 2]], k: u32, leaves: bool) -> GraphInput {
    let near: Vec<u32> = edges
        .iter()
        .filter_map(|&[a, b]| match (a, b) {
            (0, u) | (u, 0) => Some(u),
            _ => None,
        })
        .collect();
    let mut all = edges.to_vec();
    for i in 0..k {
        let v = base + i;
        all.push([0, v]);
        if i % 3 == 0 && !near.is_empty() && !leaves {
            all.push([v, near[(i / 3) as usize % near.len()]]);
        }
    }
    GraphInput {
        caption: Some(captions(base + k)),
        ..GraphInput::new(base + k, all)
    }
}

/// Whether segments `one` and `other` cross at a point inside both.
fn proper_cross(one: [Point; 2], other: [Point; 2]) -> bool {
    let side = |from: Point, to: Point, at: Point| {
        (to[0] - from[0]) * (at[1] - from[1]) - (to[1] - from[1]) * (at[0] - from[0])
    };
    let [start, end] = one;
    let [low, high] = other;
    side(start, end, low) * side(start, end, high) < 0.0
        && side(low, high, start) * side(low, high, end) < 0.0
}

/// Crossings and circle overlaps that involve a node from `base` up, among the nodes `shown` marks and the edges
/// between them.
fn involving_new(
    at: &[Point],
    edges: &[[u32; 2]],
    radius: &[f64],
    base: usize,
    shown: &[bool],
) -> (u32, u32) {
    let edges: Vec<[u32; 2]> = edges
        .iter()
        .copied()
        .filter(|e| e.iter().all(|&v| shown[v as usize]))
        .collect();
    let new_edge = |e: &[u32; 2]| e.iter().any(|&v| v as usize >= base);
    let mut crossings = 0;
    for (i, e) in edges.iter().enumerate().filter(|(_, e)| new_edge(e)) {
        for (j, f) in edges.iter().enumerate() {
            // A pair of new edges once
            if j == i || (new_edge(f) && j < i) || e.iter().any(|v| f.contains(v)) {
                continue;
            }
            crossings += u32::from(proper_cross(
                e.map(|v| at[v as usize]),
                f.map(|v| at[v as usize]),
            ));
        }
    }
    let mut overlaps = 0;
    for v in (base..at.len()).filter(|&v| shown[v]) {
        for u in (0..at.len()).filter(|&u| shown[u] && (u < base || u > v)) {
            let d = math::hypot(at[v][0] - at[u][0], at[v][1] - at[u][1]);
            overlaps += u32::from(d < radius[v] + radius[u]);
        }
    }
    (crossings, overlaps)
}

fn points(flat: &[f32]) -> Vec<Point> {
    flat.chunks(2)
        .map(|q| [f64::from(q[0]), f64::from(q[1])])
        .collect()
}

struct Run {
    /// The largest move of a kept node over every frame and the result (0 when bit-identical).
    kept_move: f64,
    /// Frames before the last in which some new node isn't exactly at its origin.
    off_origin: u32,
    iterations: u32,
    units: u64,
    millis: f64,
    result: Vec<f32>,
}

/// Runs `options` a step at a time, every frame checked against `previous` (the kept nodes) and, given `origin`, the
/// new nodes' origins (each the anchor's previous position here, an f32 exactly).
fn run(
    input: &GraphInput,
    options: &LayoutOptions,
    previous: &[f32],
    origin: Option<&[Point]>,
) -> Run {
    let base = previous.iter().position(|x| x.is_nan()).unwrap() / 2;
    let n = input.node_count as usize;
    let clock = Instant::now();
    let mut engine = kosmeo::create_layout(input, options).unwrap();
    let mut native = clock.elapsed();
    let mut kept_move = 0.0_f64;
    let mut kept = |frame: &[f32]| {
        for v in 0..base {
            let bits = frame[2 * v].to_bits() == previous[2 * v].to_bits()
                && frame[2 * v + 1].to_bits() == previous[2 * v + 1].to_bits();
            let d = [
                f64::from(frame[2 * v]) - f64::from(previous[2 * v]),
                f64::from(frame[2 * v + 1]) - f64::from(previous[2 * v + 1]),
            ];
            kept_move = kept_move.max(if bits {
                0.0
            } else {
                math::hypot(d[0], d[1]).max(f64::MIN_POSITIVE)
            });
        }
    };
    let mut off_origin = 0;
    loop {
        let frame = engine.positions();
        kept(frame);
        if let Some(origin) = origin {
            let off = (base..n)
                .any(|v| [f64::from(frame[2 * v]), f64::from(frame[2 * v + 1])] != origin[v]);
            off_origin += u32::from(off);
        }
        let clock = Instant::now();
        let done = engine.step(1).done;
        native += clock.elapsed();
        if done {
            break;
        }
    }
    kept(engine.positions());
    let millis = native.as_secs_f64() * 1e3;
    let result = engine.result();
    kept(&result.positions);
    Run {
        kept_move,
        off_origin,
        iterations: engine.progress().iterations,
        units: result.chosen.budget.map_or(0, |b| b.units),
        millis,
        result: result.positions,
    }
}

/// One expansion: its graph, previous positions, seeds and radii.
struct Case {
    label: String,
    base: u32,
    input: GraphInput,
    previous: Vec<f32>,
    seeds: Vec<Point>,
    origin: Vec<Point>,
    radius: Vec<f64>,
}

fn case(label: &str, base: u32, edges: &[[u32; 2]], from: Preset, k: u32, leaves: bool) -> Case {
    let base_input = GraphInput {
        caption: Some(captions(base)),
        ..GraphInput::new(base, edges.to_vec())
    };
    let drawn = kosmeo::layout(&base_input, &LayoutOptions::preset(from)).unwrap();
    let input = expand(base, edges, k, leaves);
    let n = (base + k) as usize;
    let mut previous = drawn.positions;
    previous.resize(2 * n, f32::NAN);
    finish(format!("{label}, {} +{k}", from.name()), input, previous)
}

/// The case of `input` grown from `previous` (the new nodes last, without a position).
fn finish(label: String, input: GraphInput, previous: Vec<f32>) -> Case {
    let n = input.node_count as usize;
    let base = u32::try_from(previous.iter().position(|x| x.is_nan()).unwrap() / 2).unwrap();
    let options = new_options(&previous);
    let graph = Graph::new(&input);
    let warm = Warm::from_options(&options, n).unwrap().unwrap();
    let radius = Boxes::new(&input, &kosmeo_core::options::Tuning::DEFAULT).radius;
    let length = warm.length(&graph).unwrap();
    let seeds = warm.start(&graph, &radius, length);
    let origin = warm.origins(&graph, &seeds);
    Case {
        label,
        base,
        input,
        previous,
        seeds,
        origin,
        radius,
    }
}

fn new_options(previous: &[f32]) -> LayoutOptions {
    LayoutOptions {
        previous: Some(previous.to_vec()),
        anchor: Some(0),
        place: Place::New,
        measures: Some(false),
        ..LayoutOptions::preset(Preset::Classic)
    }
}

/// The expansion with node type B hidden: the typed input, its previous positions from `classic` with B hidden, and
/// per node whether it is drawn.
fn hidden_case(c: &Case, edges: &[[u32; 2]]) -> (GraphInput, Vec<f32>, Vec<bool>) {
    let n = c.input.node_count;
    let node_type = types(c.base, n);
    let hide = Hide::Types {
        node: Some(1),
        edge: None,
    };
    let base_input = GraphInput {
        caption: Some(captions(c.base)),
        node_type: Some(node_type[..c.base as usize].to_vec()),
        ..GraphInput::new(c.base, edges.to_vec())
    };
    let options = LayoutOptions {
        hide,
        ..LayoutOptions::preset(Preset::Classic)
    };
    let mut previous = kosmeo::layout(&base_input, &options).unwrap().positions;
    previous.resize(2 * n as usize, f32::NAN);
    let shown = node_type.iter().map(|&t| t != 1).collect();
    let input = GraphInput {
        node_type: Some(node_type),
        ..c.input.clone()
    };
    (input, previous, shown)
}

/// Writes `c` and kosmeo's `result` for the reference script: a header, then sections of one entry per line.
fn export(dir: &str, i: usize, c: &Case, result: &[f32]) {
    let mut text = format!("{} {} 0\nedges\n", c.input.node_count, c.base);
    for [a, b] in &c.input.edges {
        _ = writeln!(text, "{a} {b}");
    }
    text.push_str("previous\n");
    for q in c.previous.chunks(2) {
        _ = writeln!(text, "{:?} {:?}", f64::from(q[0]), f64::from(q[1]));
    }
    text.push_str("seeds\n");
    for q in &c.seeds {
        _ = writeln!(text, "{:?} {:?}", q[0], q[1]);
    }
    text.push_str("kosmeo\n");
    for q in result.chunks(2) {
        _ = writeln!(text, "{:?} {:?}", f64::from(q[0]), f64::from(q[1]));
    }
    std::fs::write(format!("{dir}/case-{i}.txt"), text).expect("the directory exists");
}

/// The reference positions for case `i`, if the script has written them: a line of iterations, then `x y` per node.
fn read_reference(path: &str) -> Option<(String, Vec<Point>)> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    let head = lines.next()?.to_owned();
    let p = lines
        .map(|line| {
            let mut xy = line.split(' ').map(|x| x.parse::<f64>().unwrap());
            [xy.next().unwrap(), xy.next().unwrap()]
        })
        .collect();
    Some((head, p))
}

/// The new nodes' distances from node 0 in edge lengths (55), least, median and most, with the kept nodes checked
/// bit for bit.
fn off_anchor(input: &GraphInput, previous: &[f32], frame: bool) -> String {
    let options = LayoutOptions {
        frame: frame.then_some([1380.0, 796.0]),
        pinned: Some(vec![false; input.node_count as usize]),
        ..new_options(previous)
    };
    let p = kosmeo::layout(input, &options).unwrap().positions;
    let base = previous.iter().position(|x| x.is_nan()).unwrap() / 2;
    assert!(
        (0..2 * base).all(|i| p[i].to_bits() == previous[i].to_bits()),
        "kept nodes moved"
    );
    let mut d: Vec<f64> = (base..input.node_count as usize)
        .map(|v| math::hypot(f64::from(p[2 * v] - p[0]), f64::from(p[2 * v + 1] - p[1])) / 55.0)
        .collect();
    d.sort_by(f64::total_cmp);
    format!(
        "{:.2} / {:.2} / {:.2}",
        d[0],
        d[d.len() / 2],
        d[d.len() - 1]
    )
}

/// `-- DIR scale REPRO`: where `place: "new"` puts leaves off the anchor whatever drew the kept nodes: grafeo-ui's
/// circular repro (REPRO, written from its request: node count, edges, sizes, captions, previous), and 34 nodes / 80
/// edges plus 6 leaves on node 0 drawn by `classic`, `circle`, at random, and as `classic` times 10 and 0.1.
fn scale_table(repro: &str) {
    let (input, previous) = load_repro(repro);
    println!("| kept drawn by | new leaves off the anchor in L, least / median / most |");
    println!("|---|---|");
    println!(
        "| grafeo-ui's circular repro (frame 1380 x 796) | {} |",
        off_anchor(&input, &previous, true)
    );
    small_scales();
}

/// A grafeo-ui request written as lines: node count, edges, sizes, captions (or `none`), previous positions.
fn load_repro(repro: &str) -> (GraphInput, Vec<f32>) {
    let text = std::fs::read_to_string(repro).expect("the repro file");
    let lines: Vec<&str> = text.lines().collect();
    let numbers =
        |line: &str| -> Vec<f32> { line.split(' ').map(|x| x.parse().unwrap()).collect() };
    let edges = lines[1]
        .split(' ')
        .map(|x| x.parse::<u32>().unwrap())
        .collect::<Vec<u32>>()
        .chunks(2)
        .map(|e| [e[0], e[1]])
        .collect();
    let input = GraphInput {
        size: Some(numbers(lines[2])),
        caption: (lines[3] != "none")
            .then(|| numbers(lines[3]).chunks(2).map(|c| [c[0], c[1]]).collect()),
        ..GraphInput::new(lines[0].parse().unwrap(), edges)
    };
    (input, numbers(lines[4]))
}

/// 34 nodes / 80 edges plus 6 leaves on node 0, the kept nodes drawn several ways.
fn small_scales() {
    let edges = gnm(34, 80);
    let base = GraphInput {
        caption: Some(captions(34)),
        ..GraphInput::new(34, edges.clone())
    };
    let input = expand(34, &edges, 6, true);
    let drawn = |preset: Preset| {
        kosmeo::layout(&base, &LayoutOptions::preset(preset))
            .unwrap()
            .positions
    };
    let mut rng = kosmeo_core::rng::Rng::new(7);
    let random: Vec<f32> = (0..68)
        .map(|_| f32::from(u16::try_from(rng.below(600)).unwrap()) - 300.0)
        .collect();
    let classic = drawn(Preset::Classic);
    for (label, mut kept) in [
        ("classic", classic.clone()),
        ("circle", drawn(Preset::Circle)),
        ("random in 600 x 600", random),
        (
            "classic times 10",
            classic.iter().map(|x| x * 10.0).collect(),
        ),
        (
            "classic times 0.1",
            classic.iter().map(|x| x * 0.1).collect(),
        ),
    ] {
        kept.resize(80, f32::NAN);
        println!("| {label} | {} |", off_anchor(&input, &kept, false));
    }
}

/// The 14 expansions, each with its base graph's edges: leaves only on the anchor, or every third also on a kept
/// neighbour of it.
fn fourteen(leaves: bool) -> Vec<(Case, Vec<[u32; 2]>)> {
    let mut cases = vec![(
        case("gnm 100", 100, &gnm(100, 250), Preset::Classic, 20, leaves),
        gnm(100, 250),
    )];
    for (nodes, edges) in [(1_000, 4_000), (3_000, 12_000), (9_001, 36_004)] {
        for k in [20, 50] {
            let plain = gnm(nodes, edges);
            cases.push((
                case(
                    &format!("gnm {nodes}"),
                    nodes,
                    &plain,
                    Preset::Classic,
                    k,
                    leaves,
                ),
                plain,
            ));
            let grouped = clustered(nodes, edges).edges;
            cases.push((
                case(
                    &format!("clustered {nodes}"),
                    nodes,
                    &grouped,
                    Preset::Classic,
                    k,
                    leaves,
                ),
                grouped,
            ));
        }
    }
    let ring = gnm(1_000, 4_000);
    cases.push((
        case("gnm 1000", 1_000, &ring, Preset::Circle, 50, leaves),
        ring,
    ));
    cases
}

fn main() {
    let dir = std::env::args().nth(1);
    if std::env::args().nth(2).as_deref() == Some("scale") {
        scale_table(&std::env::args().nth(3).expect("-- DIR scale REPRO"));
        return;
    }
    let leaves = std::env::var("PLACE_NEW_LEAVES").is_ok();
    let mut cases = Vec::new();
    // `-- DIR seeds`: gnm 1000 +20 and +50 on five graph seeds (4,000 to 4,004 edges), for the spread
    if std::env::args().nth(2).as_deref() == Some("seeds") {
        for k in [20, 50] {
            for edges in 4_000..4_005 {
                let plain = gnm(1_000, edges);
                let label = format!("gnm 1000 / {edges}");
                cases.push((
                    case(&label, 1_000, &plain, Preset::Classic, k, leaves),
                    plain,
                ));
            }
        }
    } else {
        cases = fourteen(leaves);
    }

    println!(
        "| case | kept move | mid-run frames off origin | crossings / overlaps at seeds | after the relax | new nodes off the anchor, median L | iterations | units | ms |"
    );
    println!("|---|---|---|---|---|---|---|---|---|");
    let mut results = Vec::new();
    for (i, (c, _)) in cases.iter().enumerate() {
        let n = c.input.node_count as usize;
        let all = vec![true; n];
        let placed = run(
            &c.input,
            &new_options(&c.previous),
            &c.previous,
            Some(&c.origin),
        );
        let at = |p: &[Point]| involving_new(p, &c.input.edges, &c.radius, c.base as usize, &all);
        let (before, after) = (at(&c.seeds), at(&points(&placed.result)));
        let p = &placed.result;
        let mut off: Vec<f64> = (c.base as usize..n)
            .map(|v| math::hypot(f64::from(p[2 * v] - p[0]), f64::from(p[2 * v + 1] - p[1])) / 55.0)
            .collect();
        off.sort_by(f64::total_cmp);
        println!(
            "| {} | {} | {} | {} / {} | {} / {} | {:.1} | {} | {} | {:.1} |",
            c.label,
            placed.kept_move,
            placed.off_origin,
            before.0,
            before.1,
            after.0,
            after.1,
            off[off.len() / 2],
            placed.iterations,
            placed.units,
            placed.millis,
        );
        if let Some(dir) = &dir {
            export(dir, i, c, &placed.result);
        }
        results.push((after, placed.kept_move));
    }

    println!(
        "\n| case, type B hidden | kept move, new / today | crossings / overlaps of new visible nodes, new | today | iterations | ms |"
    );
    println!("|---|---|---|---|---|---|");
    for (c, edges) in &cases {
        let (input, previous, shown) = hidden_case(c, edges);
        let n = input.node_count as usize;
        let hide = Hide::Types {
            node: Some(1),
            edge: None,
        };
        let placed = run(
            &input,
            &LayoutOptions {
                hide: hide.clone(),
                ..new_options(&previous)
            },
            &previous,
            None,
        );
        // Today's warm start with hide, as grafeo-ui sends an expansion: the kept nodes pinned, around the anchor
        let today = run(
            &input,
            &LayoutOptions {
                hide,
                place: Place::All,
                pinned: Some((0..n).map(|v| v < c.base as usize).collect()),
                ..new_options(&previous)
            },
            &previous,
            None,
        );
        let at =
            |p: &[f32]| involving_new(&points(p), &input.edges, &c.radius, c.base as usize, &shown);
        let (new, old) = (at(&placed.result), at(&today.result));
        println!(
            "| {} | {} / {:.2} | {} / {} | {} / {} | {} | {:.1} |",
            c.label,
            placed.kept_move,
            today.kept_move,
            new.0,
            new.1,
            old.0,
            old.1,
            placed.iterations,
            placed.millis,
        );
    }

    let Some(dir) = dir else { return };
    let mut rows = String::new();
    for (i, (c, _)) in cases.iter().enumerate() {
        let Some((head, reference)) = read_reference(&format!("{dir}/ref-{i}.txt")) else {
            continue;
        };
        let all = vec![true; c.input.node_count as usize];
        let theirs = involving_new(&reference, &c.input.edges, &c.radius, c.base as usize, &all);
        let (ours, kept) = results[i];
        _ = writeln!(
            rows,
            "| {} | {} / {} | {} / {} | {kept} | {head} |",
            c.label, ours.0, ours.1, theirs.0, theirs.1,
        );
    }
    if !rows.is_empty() {
        println!(
            "\n| case | crossings / overlaps of new nodes, kosmeo | reference | kept move, kosmeo | reference: iterations, kept move |"
        );
        println!("|---|---|---|---|---|");
        print!("{rows}");
    }
}
