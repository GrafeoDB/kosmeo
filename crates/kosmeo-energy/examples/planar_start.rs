//! The Rust planar start against the lab's (design section 5). On the seven lab graphs (`planar_lab.txt`, exported
//! from the lab with its starts and its results) it lays out `kosmeo` (at its own compactness and at 1) and the `compact` and `smooth` recipes from the
//! Rust start and, for reference, from the lab's own start, and prints crossings, overlaps, nodes on edges, stress and time
//! against the lab's. Then the start alone on generated graphs (gnm and clustered, four edges per node) at 100, 300
//! and 999 nodes: its crossings and time.
//!
//! ```text
//! cargo run --release -p kosmeo-energy --example planar_start [-- --no-layouts]
//! ```

use std::time::Instant;

use kosmeo_core::budget::Budget;
use kosmeo_core::geometry::Point;
use kosmeo_core::measure::crossings;
use kosmeo_core::{GraphInput, LayoutOptions, LayoutResult, Preset, Start, Term};
use kosmeo_energy::prepared::Prepared;
use kosmeo_energy::start::planar::planar;
use kosmeo_test_graphs::{clustered, gnm};

/// The lab's four layouts as options (the lab's `tight` is `kosmeo` at 1; `compact` and `smooth` are the recipes),
/// with whether the lab drew them from the centred start (the recipes start centred, the lab's from the plain one).
fn presets() -> [(&'static str, LayoutOptions, bool); 4] {
    let kosmeo = LayoutOptions::preset(Preset::Kosmeo);
    let picked = |extra: &[(Term, f32)], compactness| LayoutOptions {
        compactness: Some(compactness),
        term_weights: [
            (Term::Cross, 2680.0),
            (Term::CrossAngle, 670.0),
            (Term::Centre, 0.0),
        ]
        .iter()
        .chain(extra)
        .copied()
        .collect(),
        start: Start::Planar,
        ..kosmeo.clone()
    };
    [
        ("kosmeo", kosmeo.clone(), true),
        (
            "kosmeo at 1",
            LayoutOptions {
                compactness: Some(1.0),
                ..kosmeo.clone()
            },
            true,
        ),
        ("compact", picked(&[], 0.67), false),
        (
            "smooth",
            picked(&[(Term::Angle, 850.0), (Term::Sibling, 223.53)], 0.41),
            false,
        ),
    ]
}

/// One lab graph: the input, the lab's starts (centred, plain) with their crossings, and per preset the lab's
/// crossings, overlaps, nodes on edges and stress.
struct LabGraph {
    name: String,
    input: GraphInput,
    starts: Vec<(u32, Vec<Point>)>,
    results: Vec<(u32, u32, u32, f64)>,
}

#[allow(clippy::cast_possible_truncation, reason = "caption sizes are small")]
fn lab_graphs() -> Vec<LabGraph> {
    let text = include_str!("planar_lab.txt");
    let mut graphs: Vec<LabGraph> = Vec::new();
    let (mut captions, mut edges, mut types) = (Vec::new(), Vec::new(), Vec::new());
    let mut node_count = 0;
    let finish = |graph: &mut LabGraph,
                  captions: &mut Vec<[f32; 2]>,
                  edges: &mut Vec<[u32; 2]>,
                  types: &mut Vec<u32>| {
        graph.input = GraphInput {
            caption: Some(std::mem::take(captions)),
            edge_type: Some(std::mem::take(types)),
            ..GraphInput::new(graph.input.node_count, std::mem::take(edges))
        };
    };
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let words: Vec<&str> = line.split_whitespace().collect();
        let number = |k: usize| -> f64 { words[k].parse().expect("a number") };
        let whole = |k: usize| -> u32 { words[k].parse().expect("a whole number") };
        match words[0] {
            "graph" => {
                if let Some(last) = graphs.last_mut() {
                    finish(last, &mut captions, &mut edges, &mut types);
                }
                node_count = whole(2);
                graphs.push(LabGraph {
                    name: words[1].to_string(),
                    input: GraphInput::new(node_count, Vec::new()),
                    starts: Vec::new(),
                    results: Vec::new(),
                });
            }
            "caption" => captions.push([number(1) as f32, number(2) as f32]),
            "edge" => {
                edges.push([whole(1), whole(2)]);
                types.push(whole(3));
            }
            "labstart" => graphs
                .last_mut()
                .expect("a graph line first")
                .starts
                .push((whole(2), Vec::with_capacity(node_count as usize))),
            "at" => graphs
                .last_mut()
                .and_then(|graph| graph.starts.last_mut())
                .expect("a labstart line first")
                .1
                .push([number(1), number(2)]),
            "lab" => graphs
                .last_mut()
                .expect("a graph line first")
                .results
                .push((whole(2), whole(3), whole(4), number(5))),
            other => panic!("unknown line {other}"),
        }
    }
    if let Some(last) = graphs.last_mut() {
        finish(last, &mut captions, &mut edges, &mut types);
    }
    graphs
}

fn run(input: &GraphInput, options: &LayoutOptions) -> (LayoutResult, f64) {
    let clock = Instant::now();
    let mut engine = kosmeo_energy::create(input, options).expect("the layout starts");
    while !engine.step(1000).done {}
    let result = engine.result();
    (result, clock.elapsed().as_secs_f64())
}

fn start_crossings(input: &GraphInput, centred: bool) -> (u32, f64) {
    let prepared = Prepared::new(input);
    let clock = Instant::now();
    let p = planar(&prepared.graph, &prepared.importance, centred, 7, 55.0);
    let seconds = clock.elapsed().as_secs_f64();
    let crossed = crossings(&p, &prepared.edges, &mut Budget::unlimited()).unwrap_or(u32::MAX);
    (crossed, seconds)
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "start positions are a few hundred units"
)]
fn main() {
    let layouts = !std::env::args().any(|a| a == "--no-layouts");
    println!("## The start alone on the lab graphs (seed 7)\n");
    println!(
        "| graph | nodes / edges | lab centred | Rust centred | s | lab plain | Rust plain | s |"
    );
    println!("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |");
    let graphs = lab_graphs();
    for graph in &graphs {
        let (centred, centred_s) = start_crossings(&graph.input, true);
        let (plain, plain_s) = start_crossings(&graph.input, false);
        println!(
            "| {} | {} / {} | {} | {} | {:.3} | {} | {} | {:.3} |",
            graph.name,
            graph.input.node_count,
            graph.input.edges.len(),
            graph.starts[0].0,
            centred,
            centred_s,
            graph.starts[1].0,
            plain,
            plain_s
        );
    }
    if layouts {
        println!(
            "\n## Layouts: crossings / overlaps / nodes on edges / stress (lab: Python engine, 1,000 steps per node)\n"
        );
        println!(
            "| graph | preset | lab | Rust from the lab's start | Rust from its own start | s | crossings at or below the lab's |"
        );
        println!("| --- | --- | --- | --- | --- | ---: | --- |");
        let mut misses = 0;
        for graph in &graphs {
            for (k, (label, options, centred)) in presets().into_iter().enumerate() {
                let (x, overlaps, on_edges, stress) = graph.results[k];
                let lab_start = &graph.starts[usize::from(!centred)].1;
                let given = LayoutOptions {
                    start: Start::Given(
                        lab_start
                            .iter()
                            .flat_map(|q| [q[0] as f32, q[1] as f32])
                            .collect(),
                    ),
                    ..options.clone()
                };
                let (from_lab, _) = run(&graph.input, &given);
                let (own, seconds) = run(&graph.input, &options);
                let cell = |m: &kosmeo_core::Measures| {
                    format!(
                        "{} / {} / {} / {:.3}",
                        m.crossings, m.node_overlaps, m.node_edge, m.stress
                    )
                };
                let ok = own.measures.crossings <= x;
                misses += usize::from(!ok);
                println!(
                    "| {} | {} | {x} / {overlaps} / {on_edges} / {stress:.3} | {} | {} | {seconds:.2} | {} |",
                    graph.name,
                    label,
                    cell(&from_lab.measures),
                    cell(&own.measures),
                    if ok { "yes" } else { "no" }
                );
            }
        }
        println!(
            "\n{misses} of {} above the lab's crossings",
            graphs.len() * presets().len()
        );
    }
    println!("\n## The start alone on generated graphs (four edges per node, seed 7)\n");
    println!("| family | nodes / edges | centred crossings | s | plain crossings | s |");
    println!("| --- | --- | ---: | ---: | ---: | ---: |");
    for nodes in [100_u32, 300, 999] {
        for (family, edges) in [
            ("gnm", gnm(nodes, 4 * nodes)),
            ("clustered", clustered(nodes, 4 * nodes).edges),
        ] {
            let input = GraphInput::new(nodes, edges);
            let (centred, centred_s) = start_crossings(&input, true);
            let (plain, plain_s) = start_crossings(&input, false);
            println!(
                "| {family} | {nodes} / {} | {centred} | {centred_s:.3} | {plain} | {plain_s:.3} |",
                input.edges.len()
            );
        }
    }
}
