//! `focus` against Graphviz twopi, and `grouped` against fdp with clusters and against `classic`, on the lab graphs
//! and generated graphs up to 999 nodes, over seeds (design section 18.2). Every row is scored by the same functions:
//! node circles of radius 7 as drawn (`drawn_overlaps`), exact crossings, stress at its best scale over every joined
//! pair, and each layout's own measure.
//!
//! - focus: ring adherence, the mean distance of a node from its ring (the mean radius of the nodes on that ring,
//!   around the focus node), over the drawing's mean edge length. twopi runs rooted at the focus node with kosmeo's
//!   units: `ranksep` L / 72 inches, nodes fixed circles of radius 7. twopi has no seed: one run, spread 0.
//! - grouped: separation, the share of nodes nearer another group's centre than their own, and the pairs of group
//!   boxes (around the node circles) that overlap. fdp runs with each group a `cluster` subgraph, `K` = L / 72, its
//!   seed `start`; `classic` with the same seeds, its nodes taken in the same groups.
//! - springs: against fdp without clusters (`K` = L / 72, seed `start`), with `spectral` and `multilevel` beside it;
//!   plus shallowness and mean edge over node spacing (the root of the area per node), as the engine measures them.
//!   `springs-lab` runs the lab graphs with their captions at seed 7 against `lab/lab2.json` (its `spectral+springs`,
//!   and neato's and sfdp's numbers for design 14.2's bar); `springs-large` runs `detail: "full"` on gnm, one size
//!   per call, for its time.
//!
//! Each row is the mean and standard deviation over the seeds; a measure is better or worse only when the means
//! differ by more than `sqrt(sd_a^2 + sd_b^2)`, as design 18.2 judges.
//!
//! ```text
//! cargo run --release -p kosmeo-energy --example focus_grouped_ladder -- focus|grouped|springs [SIZES...] [--seeds N] [--no-lab]
//! cargo run --release -p kosmeo-energy --example focus_grouped_ladder -- springs-lab
//! cargo run --release -p kosmeo-energy --example focus_grouped_ladder -- springs-large SIZE
//! cargo run --release -p kosmeo-energy --example focus_grouped_ladder -- scaling
//! ```

use std::fmt::Write as _;
use std::process::Command;
use std::time::Instant;

use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::geometry::Point;
use kosmeo_core::measure::{crossings, drawn_overlaps, measure};
use kosmeo_core::pairs::Pairs;
use kosmeo_core::{Detail, EngineKind, Graph, GraphInput, LayoutOptions, Preset, Shape, math};
use kosmeo_energy::focus::{self, FocusSettings};
use kosmeo_energy::grouped::{self, GroupSettings, Groups};

const LENGTH: f64 = 55.0;
const RADIUS: f64 = 7.0;

/// The lab graphs, as the multilevel tests read them; captions dropped, as the references draw none.
fn lab_graphs() -> Vec<(String, GraphInput)> {
    let text = include_str!("../../kosmeo-multilevel/tests/fixtures/lab.txt");
    let mut graphs = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(head) = lines.next() {
        let words: Vec<&str> = head.split(' ').collect();
        lines.next();
        let mut edges = Vec::new();
        while let Some(line) = lines.next_if(|line| !line.starts_with("graph")) {
            let (a, b) = line.split_once(' ').expect("an edge");
            edges.push([a.parse().expect("a node"), b.parse().expect("a node")]);
        }
        let n = words[2].parse().expect("a count");
        graphs.push((format!("lab {}", words[1]), GraphInput::new(n, edges)));
    }
    graphs
}

fn random_tree(n: u32) -> Vec<[u32; 2]> {
    let mut rng = kosmeo_core::rng::Rng::new(7);
    (1..n)
        .map(|v| [u32::try_from(rng.below(v as usize)).expect("below v"), v])
        .collect()
}

fn points(flat: &[f32]) -> Vec<Point> {
    flat.as_chunks::<2>()
        .0
        .iter()
        .map(|q| [f64::from(q[0]), f64::from(q[1])])
        .collect()
}

/// Crossings, overlaps, nodes on edges, stress at its best scale.
fn common(p: &[Point], graph: &Graph, edges: &[[u32; 2]]) -> [f64; 4] {
    let (overlaps, hits) = drawn_overlaps(p, &vec![RADIUS; p.len()], edges);
    let crossed = crossings(p, edges, &mut Budget::unlimited()).unwrap_or(0);
    // Stress: (d / h) against its mean, over every joined pair
    let hops = graph.hops();
    let n = p.len();
    let mut ratios = Vec::new();
    for a in 0..n {
        for b in a + 1..n {
            let h = hops[a * n + b];
            if h != u16::MAX && h > 0 {
                let d = math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1]);
                ratios.push(d / f64::from(h));
            }
        }
    }
    let scale = ratios.iter().sum::<f64>() / ratios.len().max(1) as f64;
    let stress = if scale > 0.0 {
        ratios
            .iter()
            .map(|r| math::powi(r / scale - 1.0, 2))
            .sum::<f64>()
            / ratios.len() as f64
    } else {
        0.0
    };
    [
        f64::from(crossed),
        f64::from(overlaps),
        f64::from(hits),
        stress,
    ]
}

fn mean_edge(p: &[Point], edges: &[[u32; 2]]) -> f64 {
    let total: f64 = edges
        .iter()
        .map(|&[a, b]| {
            let (a, b) = (a as usize, b as usize);
            math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1])
        })
        .sum();
    total / edges.len().max(1) as f64
}

/// Mean |r - ring radius| over the mean edge length, each ring's radius the mean of its nodes' radii.
fn adherence(p: &[Point], rings: &focus::Rings, edges: &[[u32; 2]]) -> f64 {
    let at = p[rings.focus];
    let r: Vec<f64> = p
        .iter()
        .map(|q| math::hypot(q[0] - at[0], q[1] - at[1]))
        .collect();
    let count = rings.radius.len();
    let (mut sum, mut many) = (vec![0.0; count], vec![0.0; count]);
    for (v, &k) in rings.ring.iter().enumerate() {
        sum[k as usize] += r[v];
        many[k as usize] += 1.0;
    }
    let off: f64 = rings
        .ring
        .iter()
        .enumerate()
        .map(|(v, &k)| (r[v] - sum[k as usize] / many[k as usize]).abs())
        .sum();
    off / p.len() as f64 / mean_edge(p, edges)
}

/// The share of nodes nearer another group's centre than their own, and the overlapping pairs of group boxes.
fn separation(p: &[Point], groups: &Groups) -> [f64; 2] {
    let count = groups.count();
    let mut centre = vec![[0.0; 2]; count];
    for (v, &g) in groups.of.iter().enumerate() {
        let size = f64::from(groups.size[g as usize]);
        centre[g as usize][0] += p[v][0] / size;
        centre[g as usize][1] += p[v][1] / size;
    }
    let distance = |v: usize, c: [f64; 2]| math::hypot(p[v][0] - c[0], p[v][1] - c[1]);
    let astray = (0..p.len())
        .filter(|&v| {
            let own = distance(v, centre[groups.of[v] as usize]);
            centre.iter().any(|&c| distance(v, c) < own)
        })
        .count();
    let boxes = grouped::bounds(groups, p, &vec![RADIUS; p.len()]);
    let boxes = boxes.as_chunks::<4>().0;
    let mut clash = 0;
    for a in 0..count {
        for b in a + 1..count {
            let (x, y) = (boxes[a], boxes[b]);
            if x[0] < y[2] && y[0] < x[2] && x[1] < y[3] && y[1] < x[3] {
                clash += 1;
            }
        }
    }
    [astray as f64 / p.len() as f64, f64::from(clash)]
}

/// Runs Graphviz `program` on `dot` and reads the node positions back, in points; with the wall time.
fn graphviz(program: &str, n: u32, dot: &str, tag: &str) -> Option<(Vec<Point>, f64)> {
    let path = std::env::temp_dir().join(format!("kosmeo-{tag}-{n}.dot"));
    std::fs::write(&path, dot).ok()?;
    let clock = Instant::now();
    // A missing or failing reference is said out loud, so a run without its rows isn't read as a full comparison
    let out = match Command::new(program).arg("-Tplain").arg(&path).output() {
        Ok(out) if out.status.success() => out,
        Ok(out) => {
            eprintln!(
                "{program} failed ({}): {}",
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            );
            return None;
        }
        Err(error) => {
            eprintln!("{program} did not run: {error}");
            return None;
        }
    };
    let seconds = clock.elapsed().as_secs_f64();
    let mut p = vec![[0.0; 2]; n as usize];
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.first() == Some(&"node") {
            let v: usize = words[1].parse().ok()?;
            p[v] = [
                words[2].parse::<f64>().ok()? * 72.0,
                words[3].parse::<f64>().ok()? * 72.0,
            ];
        }
    }
    Some((p, seconds))
}

fn twopi(n: u32, edges: &[[u32; 2]], root: usize) -> Option<(Vec<Point>, f64)> {
    let mut dot = format!(
        "graph {{ root={root}; ranksep={}; node [shape=circle, fixedsize=true, width={}, label=\"\"];\n",
        LENGTH / 72.0,
        2.0 * RADIUS / 72.0
    );
    for v in 0..n {
        _ = writeln!(dot, "{v};");
    }
    for [a, b] in edges {
        _ = writeln!(dot, "{a} -- {b};");
    }
    dot.push('}');
    graphviz("twopi", n, &dot, "focus")
}

/// fdp with each group a cluster, or without clusters.
fn fdp(
    n: u32,
    edges: &[[u32; 2]],
    groups: Option<&Groups>,
    seed: u64,
) -> Option<(Vec<Point>, f64)> {
    let mut dot = format!(
        "graph {{ K={}; start={seed}; node [shape=circle, fixedsize=true, width={}, label=\"\"];\n",
        LENGTH / 72.0,
        2.0 * RADIUS / 72.0
    );
    for g in 0..groups.map_or(0, Groups::count) {
        _ = write!(dot, "subgraph cluster_{g} {{");
        for (v, &of) in groups
            .iter()
            .flat_map(|groups| groups.of.iter())
            .enumerate()
        {
            if of as usize == g {
                _ = write!(dot, " {v};");
            }
        }
        dot.push_str(" }\n");
    }
    // Without clusters every node is named, so isolated nodes are placed too
    if groups.is_none() {
        for v in 0..n {
            _ = writeln!(dot, "{v};");
        }
    }
    for [a, b] in edges {
        _ = writeln!(dot, "{a} -- {b};");
    }
    dot.push('}');
    graphviz("fdp", n, &dot, "fdp")
}

fn kosmeo(input: &GraphInput, preset: Preset, seed: u64) -> (Vec<Point>, f64) {
    let options = LayoutOptions {
        seed,
        measures: Some(false),
        ..LayoutOptions::preset(preset)
    };
    let clock = Instant::now();
    let mut run = if preset.engine() == EngineKind::Multilevel {
        kosmeo_multilevel::create(input, &options)
    } else {
        kosmeo_energy::create(input, &options)
    }
    .expect("built");
    while !run.step(1_000).done {}
    let positions = run.result().positions;
    (points(&positions), clock.elapsed().as_secs_f64())
}

/// Mean and standard deviation per measure over the runs.
fn spread(runs: &[Vec<f64>]) -> Vec<(f64, f64)> {
    let k = runs.len() as f64;
    (0..runs[0].len())
        .map(|i| {
            let mean = runs.iter().map(|r| r[i]).sum::<f64>() / k;
            let var = runs.iter().map(|r| math::powi(r[i] - mean, 2)).sum::<f64>() / k;
            (mean, var.sqrt())
        })
        .collect()
}

/// `mean ± sd`, compactly.
fn cell((mean, sd): (f64, f64)) -> String {
    let digits = if mean.abs() >= 100.0 {
        0
    } else if mean.abs() >= 1.0 {
        1
    } else {
        3
    };
    if sd == 0.0 {
        format!("{mean:.digits$}")
    } else {
        format!("{mean:.digits$} ± {sd:.digits$}")
    }
}

/// better, on par or worse for kosmeo's `a` against the reference `b`, lower being better.
fn verdict(a: (f64, f64), b: (f64, f64)) -> &'static str {
    let band = math::hypot(a.1, b.1);
    if a.0 < b.0 - band {
        "better"
    } else if a.0 > b.0 + band {
        "worse"
    } else {
        "on par"
    }
}

fn cases(sizes: &[u32], grouped: bool, lab: bool) -> Vec<(String, GraphInput)> {
    let mut cases = if lab { lab_graphs() } else { Vec::new() };
    for &n in sizes {
        if !grouped {
            cases.push((format!("tree {n}"), GraphInput::new(n, random_tree(n))));
        }
        cases.push((
            format!("gnm {n}"),
            GraphInput::new(n, kosmeo_test_graphs::gnm(n, 2 * n)),
        ));
        let clustered = kosmeo_test_graphs::clustered(n, 2 * n);
        cases.push((
            format!("clustered {n}"),
            GraphInput {
                node_type: Some(clustered.labels.iter().map(|&l| u32::from(l)).collect()),
                ..GraphInput::new(n, clustered.edges)
            },
        ));
    }
    cases
}

/// Seconds per call of `work`, repeated until it has run for a while.
fn per_call(mut work: impl FnMut()) -> f64 {
    let clock = Instant::now();
    let mut calls = 0;
    while calls < 3 || clock.elapsed().as_secs_f64() < 0.2 {
        work();
        calls += 1;
    }
    clock.elapsed().as_secs_f64() / f64::from(calls)
}

/// The new code's own cost by size, on gnm with two edges per node: the rings and their start, the communities and
/// the grouped start, one evaluation of each term per node (the focus node's on its own: it sums every node), and the
/// memory the new structures hold. The last row per size puts every node in a group of its own, the worst case of
/// the group term (O(G) per node) and of the grouped start (O(G^2) per pass).
fn scaling() {
    use kosmeo_core::Shape;
    use kosmeo_energy::prepared::Prepared;
    use kosmeo_energy::scene::Scene;
    use kosmeo_energy::terms::focus::{RingTerm, ring};
    use kosmeo_energy::terms::group::{GroupTerm, group};
    use kosmeo_energy::weights::Weights;
    println!(
        "| n | groups | rings + start ms | communities ms | grouped start ms | ring term us per node | focus node us | group term us per node | new memory KB |"
    );
    println!("| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    for n in [100_u32, 300, 999] {
        for own in [false, true] {
            let mut input = GraphInput::new(n, kosmeo_test_graphs::gnm(n, 2 * n));
            if own {
                input.group = Some((0..n).collect());
            }
            let graph = Graph::new(&input);
            let focus_node = focus::focus_node(&graph, None);
            let rings_ms = 1e3
                * per_call(|| {
                    let rings = focus::rings(
                        &graph,
                        focus_node,
                        kosmeo_core::FocusRings::Hops,
                        FocusSettings::default().on_ring,
                    );
                    std::hint::black_box(focus::start(&graph, &rings));
                });
            let communities_ms = 1e3
                * per_call(|| {
                    let s = GroupSettings::default();
                    std::hint::black_box(grouped::communities(
                        &graph,
                        s.levels,
                        s.passes_per_level,
                    ));
                });
            let groups = grouped::groups(&input, &graph, &GroupSettings::default())
                .expect("auto always finds groups");
            let pivot = kosmeo_energy::start::pivot_mds::pivot_mds(&graph, 1);
            let start_ms = 1e3
                * per_call(|| {
                    std::hint::black_box(grouped::start(
                        &groups,
                        pivot.clone(),
                        &GroupSettings::default(),
                    ));
                });
            let rings = focus::rings(
                &graph,
                focus_node,
                kosmeo_core::FocusRings::Hops,
                FocusSettings::default().on_ring,
            );
            let p: Vec<Point> = grouped::start(&groups, pivot.clone(), &GroupSettings::default())
                .iter()
                .map(|q| [q[0] * LENGTH, q[1] * LENGTH])
                .collect();
            let scene = Scene::new(
                Prepared::new(&input),
                p.clone(),
                Weights::default(),
                Shape::default(),
                LENGTH,
            );
            let ring_term = RingTerm::new(rings.clone(), 1.0, &p, LENGTH);
            let group_term = GroupTerm::new(
                groups.clone(),
                &GroupSettings::default(),
                &p,
                Shape::default(),
            );
            let others: Vec<usize> = (0..n as usize).filter(|&v| v != focus_node).collect();
            let ring_us =
                1e6 * per_call(|| {
                    for &v in &others {
                        std::hint::black_box(ring(&scene, &ring_term, v));
                    }
                }) / others.len() as f64;
            let focus_us = 1e6
                * per_call(|| {
                    std::hint::black_box(ring(&scene, &ring_term, focus_node));
                });
            let group_us =
                1e6 * per_call(|| {
                    for v in 0..n as usize {
                        std::hint::black_box(group(&scene, &group_term, v));
                    }
                }) / f64::from(n);
            // Per node: ring (4) and group (4) numbers; per ring a radius (8); per group a size (4) and a centre (16)
            let bytes = 8 * n as usize + 8 * rings.radius.len() + 20 * groups.count();
            println!(
                "| {n} | {} | {rings_ms:.3} | {communities_ms:.3} | {start_ms:.3} | {ring_us:.3} | {focus_us:.2} | {group_us:.3} | {:.1} |",
                groups.count(),
                bytes as f64 / 1024.0
            );
        }
    }
}

/// The lab graphs with their captions and edge types, from `planar_lab.txt` (the lab's `graphs()`).
#[allow(clippy::cast_possible_truncation, reason = "caption sizes are small")]
fn lab_graphs_with_captions() -> Vec<(String, GraphInput)> {
    let mut graphs: Vec<(String, GraphInput)> = Vec::new();
    for line in include_str!("planar_lab.txt").lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let number = |k: usize| -> f64 { words[k].parse().expect("a number") };
        let whole = |k: usize| -> u32 { words[k].parse().expect("a whole number") };
        if words.first() == Some(&"graph") {
            graphs.push((words[1].to_owned(), GraphInput::new(whole(2), Vec::new())));
            continue;
        }
        let Some((_, input)) = graphs.last_mut() else {
            continue;
        };
        match words.first().copied() {
            Some("caption") => input
                .caption
                .get_or_insert_default()
                .push([number(1) as f32, number(2) as f32]),
            Some("edge") => {
                input.edges.push([whole(1), whole(2)]);
                input.edge_type.get_or_insert_default().push(whole(3));
            }
            _ => {}
        }
    }
    graphs
}

/// From `lab/lab2.json`, seed 7, 1,000 steps per node: `spectral+springs` (crossings, stress, mean edge over node
/// spacing, shallowness), neato (the lab's `stress`: crossings, shallowness) and sfdp (the lab's `multilevel`:
/// crossings).
const LAB: [(&str, [f64; 4], [f64; 2], f64); 7] = [
    ("sample", [21.0, 0.114, 1.02, 2.1], [29.0, 4.36], 32.0),
    ("grid", [0.0, 0.069, 1.04, 0.0], [0.0, 0.0], 2.0),
    ("tree", [0.0, 0.082, 0.56, 0.0], [0.0, 0.0], 0.0),
    ("clustered", [0.0, 0.131, 0.77, 0.0], [5.0, 0.09], 3.0),
    ("sparse", [24.0, 0.173, 1.34, 3.41], [41.0, 7.76], 52.0),
    ("florentine", [0.0, 0.071, 0.89, 0.0], [0.0, 0.0], 0.0),
    ("karate", [35.0, 0.182, 1.76, 6.59], [87.0, 23.96], 76.0),
];

/// S1 and S2: `springs` at seed 7 on the lab graphs with captions, by the engine's own measures, against the lab's
/// `spectral+springs`, then against design 14.2's bar (crossings at or below the lower of neato and sfdp, shallowness
/// at or below neato's, stress at most 0.5, no overlaps or nodes on edges).
fn springs_lab() {
    println!(
        "| graph | lab: crossings / stress / edge over spacing / shallowness | Rust | overlaps / nodes on edges | s |"
    );
    println!("| --- | --- | --- | --- | ---: |");
    let mut bar = Vec::new();
    for ((name, input), (lab_name, lab, neato, sfdp)) in lab_graphs_with_captions().iter().zip(LAB)
    {
        assert_eq!(name, lab_name);
        let clock = Instant::now();
        let mut run =
            kosmeo_energy::create(input, &LayoutOptions::preset(Preset::Springs)).expect("built");
        while !run.step(1_000).done {}
        let m = run.result().measures;
        let seconds = clock.elapsed().as_secs_f64();
        let edge = f64::from(m.length_mean) / f64::from(m.area).sqrt();
        println!(
            "| {name} | {} / {:.3} / {:.2} / {:.2} | {} / {:.3} / {edge:.2} / {:.2} | {} / {} | {seconds:.2} |",
            lab[0],
            lab[1],
            lab[2],
            lab[3],
            m.crossings,
            m.stress,
            m.shallowness,
            m.node_overlaps,
            m.node_edge
        );
        let passes = f64::from(m.crossings) <= neato[0].min(sfdp)
            && f64::from(m.shallowness) <= neato[1]
            && m.stress <= 0.5
            && m.node_overlaps == 0
            && m.node_edge == 0;
        bar.push(format!(
            "| {name} | {} / {:.2} / {:.3} | {} / {:.2} | {sfdp} | {} |",
            m.crossings,
            m.shallowness,
            m.stress,
            neato[0],
            neato[1],
            if passes { "pass" } else { "FAIL" }
        ));
    }
    println!(
        "\n| graph | springs: crossings / shallowness / stress | neato: crossings / shallowness | sfdp crossings | 14.2 |"
    );
    println!("| --- | --- | --- | ---: | --- |");
    for row in bar {
        println!("{row}");
    }
}

/// `springs` with `detail: "full"` on gnm with two edges per node, seed 1: time, steps and whether the budget cut it.
/// Peak memory is read from outside (the process's peak working set).
fn springs_large(n: u32) {
    let input = GraphInput::new(n, kosmeo_test_graphs::gnm(n, 2 * n));
    let options = LayoutOptions {
        detail: Detail::Full,
        seed: 1,
        ..LayoutOptions::preset(Preset::Springs)
    };
    let clock = Instant::now();
    let mut run = kosmeo_energy::create(&input, &options).expect("built");
    let created = clock.elapsed().as_secs_f64();
    let mut last = 0.0;
    loop {
        let step = run.step(10_000);
        let seconds = clock.elapsed().as_secs_f64();
        if seconds - last > 30.0 {
            eprintln!("{seconds:.0} s: {:.3} done", step.fraction);
            last = seconds;
        }
        if step.done {
            break;
        }
    }
    let stepped = clock.elapsed().as_secs_f64();
    let result = run.result();
    let m = &result.measures;
    println!(
        "| gnm {n} | create {created:.2} s | steps {:.2} s | result {:.2} s | steps {} | budget {:?} | crossings {} | overlaps {} / nodes on edges {} | partial {} |",
        stepped - created,
        clock.elapsed().as_secs_f64() - stepped,
        m.steps,
        result.chosen.budget,
        m.crossings,
        m.node_overlaps,
        m.node_edge,
        m.partial
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("scaling") => return scaling(),
        Some("springs-lab") => return springs_lab(),
        Some("springs-large") => {
            return springs_large(args.get(1).and_then(|a| a.parse().ok()).unwrap_or(5_001));
        }
        _ => {}
    }
    let grouped = args.first().is_some_and(|a| a == "grouped");
    let springs = args.first().is_some_and(|a| a == "springs");
    let seeds: u64 = args
        .iter()
        .position(|a| a == "--seeds")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(5)
        .max(1);
    let sizes: Vec<u32> = args
        .iter()
        .skip(1)
        .take_while(|a| !a.starts_with("--"))
        .filter_map(|a| a.parse().ok())
        .collect();
    let sizes = if sizes.is_empty() {
        vec![100, 300, 999]
    } else {
        sizes
    };
    let names = if springs {
        [
            "crossings",
            "overlaps",
            "nodes on edges",
            "stress",
            "shallowness",
            "edge / spacing",
            "time s",
        ]
    } else if grouped {
        [
            "crossings",
            "overlaps",
            "nodes on edges",
            "stress",
            "astray",
            "box clashes",
            "time s",
        ]
    } else {
        [
            "crossings",
            "overlaps",
            "nodes on edges",
            "stress",
            "ring off / L",
            "time s",
            "",
        ]
    };
    let names: Vec<&str> = names.into_iter().filter(|n| !n.is_empty()).collect();
    println!("| graph | layout | {} |", names.join(" | "));
    println!("| --- | --- |{}", " ---: |".repeat(names.len()));
    let mut tally = std::collections::BTreeMap::<String, [u32; 3]>::new();
    for (name, input) in cases(
        &sizes,
        grouped || springs,
        !args.iter().any(|a| a == "--no-lab"),
    ) {
        let graph = Graph::new(&input);
        let edges = graph.edges();
        let mut rows: Vec<(String, Vec<(f64, f64)>)> = Vec::new();
        if springs {
            let (boxes, pairs) = (Boxes::new(&input), Pairs::of(&graph));
            for (label, preset) in [
                ("springs", Some(Preset::Springs)),
                ("fdp", None),
                ("spectral", Some(Preset::Spectral)),
                ("multilevel", Some(Preset::Multilevel)),
            ] {
                let runs: Vec<Vec<f64>> = (1..=seeds)
                    .filter_map(|seed| {
                        let (p, seconds) = match preset {
                            Some(preset) => kosmeo(&input, preset, seed),
                            None => fdp(input.node_count, &edges, None, seed)?,
                        };
                        let m = measure(
                            &p,
                            &graph,
                            &pairs,
                            &boxes,
                            Shape::default(),
                            LENGTH,
                            &mut Budget::unlimited(),
                        );
                        let mut row = common(&p, &graph, &edges).to_vec();
                        row.push(f64::from(m.shallowness));
                        row.push(f64::from(m.length_mean) / f64::from(m.area).sqrt());
                        row.push(seconds);
                        Some(row)
                    })
                    .collect();
                if !runs.is_empty() {
                    rows.push((label.to_owned(), spread(&runs)));
                }
            }
        } else if grouped {
            let groups = grouped::groups(&input, &graph, &GroupSettings::default())
                .expect("auto always finds groups");
            for (label, which) in [("grouped", 0), ("fdp clusters", 1), ("classic", 2)] {
                let runs: Vec<Vec<f64>> = (1..=seeds)
                    .filter_map(|seed| {
                        let (p, seconds) = match which {
                            0 => kosmeo(&input, Preset::Grouped, seed),
                            1 => fdp(input.node_count, &edges, Some(&groups), seed)?,
                            _ => kosmeo(&input, Preset::Classic, seed),
                        };
                        let mut row = common(&p, &graph, &edges).to_vec();
                        row.extend(separation(&p, &groups));
                        row.push(seconds);
                        Some(row)
                    })
                    .collect();
                if !runs.is_empty() {
                    rows.push((
                        format!("{label} ({} groups)", groups.count()),
                        spread(&runs),
                    ));
                }
            }
        } else {
            let root = focus::focus_node(&graph, None);
            let rings = focus::rings(
                &graph,
                root,
                kosmeo_core::FocusRings::Hops,
                FocusSettings::default().on_ring,
            );
            let ours: Vec<Vec<f64>> = (1..=seeds)
                .map(|seed| {
                    let (p, seconds) = kosmeo(&input, Preset::Focus, seed);
                    let mut row = common(&p, &graph, &edges).to_vec();
                    row.push(adherence(&p, &rings, &edges));
                    row.push(seconds);
                    row
                })
                .collect();
            rows.push(("focus".to_owned(), spread(&ours)));
            if let Some((p, seconds)) = twopi(input.node_count, &edges, root) {
                let mut row = common(&p, &graph, &edges).to_vec();
                row.push(adherence(&p, &rings, &edges));
                row.push(seconds);
                rows.push(("twopi".to_owned(), spread(&[row])));
            }
        }
        for (label, values) in &rows {
            let cells: Vec<String> = values.iter().map(|&v| cell(v)).collect();
            println!("| {name} | {label} | {} |", cells.join(" | "));
        }
        // kosmeo's row against each reference, every measure but time
        let (ours, references) = rows.split_first().expect("kosmeo's row");
        for (label, theirs) in references {
            let key = label.split(" (").next().unwrap_or(label);
            for i in 0..names.len() - 1 {
                let entry = tally.entry(format!("{key}: {}", names[i])).or_default();
                match verdict(ours.1[i], theirs[i]) {
                    "better" => entry[0] += 1,
                    "worse" => entry[2] += 1,
                    _ => entry[1] += 1,
                }
            }
        }
    }
    println!();
    for (reference, [better, par, worse]) in tally {
        println!("against {reference}: better {better}, on par {par}, worse {worse}");
    }
}
