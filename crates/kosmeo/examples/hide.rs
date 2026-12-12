//! Measures the 2.5D mode (design section 8) against the same engine without it: on the lab graphs and the shared
//! ladder, per graph the visible crossings before and after `hide: auto`, the type chosen and its cost, the types
//! counted, and the time of both runs.
//!
//! Types: the sample graph carries its own (node labels and relationship types); the clustered ladder its labels and
//! `LINKS`/`SEES`. The other lab graphs and gnm get generated ones: per node one of 3 types, then per edge one of 2,
//! drawn in that order from the library's SplitMix64 seeded with `nodes * 31 + edges`.
//!
//! ```text
//! cargo run --release -p kosmeo --example hide [-- --only 9001] [--no-lab]
//! ```

// The generators of kosmeo-test-graphs, which kosmeo has no dependency on

use std::time::Instant;

use kosmeo::{GraphInput, Hide, LayoutOptions, LayoutResult, Preset};
use kosmeo_core::rng::Rng;
use kosmeo_test_graphs::{LABELS, LADDER, clustered, clustered_hash, gnm, gnm_hash, seed};

/// Generated types: 3 node types, then 2 edge types, from SplitMix64 seeded with `nodes * 31 + edges`.
fn generated(mut input: GraphInput) -> GraphInput {
    let edges = u32::try_from(input.edges.len()).expect("small");
    let mut rng = Rng::new(u64::from(seed(input.node_count, edges)));
    let mut draw = |n: usize| u32::try_from(rng.below(n)).expect("below 3");
    input.node_type = Some((0..input.node_count).map(|_| draw(3)).collect());
    input.edge_type = Some((0..edges).map(|_| draw(2)).collect());
    input
}

/// The lab's seven graphs, the sample with its own types.
fn lab() -> Vec<(String, GraphInput)> {
    let mut graphs: Vec<(String, GraphInput)> = kosmeo_test_graphs::lab()
        .into_iter()
        .filter(|graph| graph.name != "sample")
        .map(|graph| (graph.name, generated(graph.input)))
        .collect();
    graphs.insert(
        0,
        ("sample".to_owned(), kosmeo_test_graphs::lab_sample_typed()),
    );
    graphs
}

fn run(input: &GraphInput, options: &LayoutOptions) -> (LayoutResult, f64) {
    let clock = Instant::now();
    let mut engine = kosmeo::create_layout(input, options).expect("the graph lays out");
    while !engine.step(1000).done {}
    (engine.result(), clock.elapsed().as_secs_f64())
}

/// The visible crossings, marked `~` when the result's budget ran out and they are an estimate.
fn crossings(result: &LayoutResult) -> String {
    let m = &result.measures;
    format!("{}{}", if m.partial { "~" } else { "" }, m.crossings)
}

/// The name of a hidden type: `node 2` or `edge 1`.
fn named(kind: Option<&kosmeo::HiddenType>) -> String {
    kind.map_or("none".to_owned(), |k| {
        format!(
            "{} {} ({:.3})",
            if k.node { "node" } else { "edge" },
            k.type_index,
            k.score
        )
    })
}

fn measure(name: &str, input: &GraphInput, preset: Preset) {
    let plain_options = LayoutOptions::preset(preset);
    let (plain, plain_time) = run(input, &plain_options);
    let (auto, auto_time) = run(
        input,
        &LayoutOptions {
            hide: Hide::Auto,
            ..plain_options
        },
    );
    let hidden_nodes = auto.hidden.first().map_or(0, |k| k.hidden_nodes);
    println!(
        "| {name} | {} | {} / {} | {} | {} | {} ({hidden_nodes} nodes) | {} | {:.2} | {:.2} | {} |",
        preset.name(),
        input.node_count,
        input.edges.len(),
        crossings(&plain),
        crossings(&auto),
        named(auto.hidden.first()),
        auto.hide_candidates.len(),
        plain_time,
        auto_time,
        auto.drawn_reason,
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let only: Option<u32> = args
        .iter()
        .position(|a| a == "--only")
        .map(|i| args.get(i + 1).expect("--only takes a node count"))
        .map(|n| {
            let nodes: u32 = n.parse().expect("--only takes a node count");
            assert!(
                LADDER.iter().any(|&(m, _)| m == nodes),
                "--only takes a ladder node count"
            );
            nodes
        });
    println!(
        "| graph | preset | nodes / edges | crossings plain | crossings auto | hidden (cost) | counted | plain s | auto s | reason |"
    );
    println!("| --- | --- | --- | ---: | ---: | --- | ---: | ---: | ---: | --- |");
    if !args.iter().any(|a| a == "--no-lab") && only.is_none() {
        for (name, input) in lab() {
            for preset in [Preset::Classic, Preset::Kosmeo] {
                measure(&name, &input, preset);
            }
        }
    }
    eprintln!(
        "clustered node types: {}; edge types: 0 LINKS, 1 SEES",
        LABELS.join(", ")
    );
    for (nodes, edges) in LADDER {
        if only.is_some_and(|n| n != nodes) || (nodes, edges) == (1_000, 25_000) {
            continue;
        }
        let graph = clustered(nodes, edges);
        let typed = GraphInput {
            node_type: Some(graph.labels.iter().map(|&l| u32::from(l)).collect()),
            edge_type: Some(
                graph
                    .kinds
                    .iter()
                    .map(|&k| u32::from(k == kosmeo_test_graphs::Kind::Sees))
                    .collect(),
            ),
            ..GraphInput::new(nodes, graph.edges.clone())
        };
        let list = gnm(nodes, edges);
        eprintln!(
            "gnm {nodes} {:016x}, clustered {nodes} {:016x}",
            gnm_hash(&list),
            clustered_hash(&graph)
        );
        measure(
            "gnm",
            &generated(GraphInput::new(nodes, list)),
            Preset::Classic,
        );
        measure("clustered", &typed, Preset::Classic);
    }
}
