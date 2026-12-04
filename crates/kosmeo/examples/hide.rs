//! Measures the 2.5D mode (design section 8) against the same engine without it: on the lab graphs and the shared
//! ladder, per graph the visible crossings before and after `hide: auto`, the type chosen and its score, the types
//! scored, the time of the scoring and of the whole run, and for the warm path (`auto` with the plain layout as
//! `previous`) the mean move of the visible nodes in edge lengths, against the 1.5 L hide cap.
//!
//! Types: the sample graph carries its own (node labels and relationship types); the clustered ladder its labels and
//! `LINKS`/`SEES`. The other lab graphs and gnm get generated ones: per node one of 3 types, then per edge one of 2,
//! drawn in that order from the library's SplitMix64 seeded with `nodes * 31 + edges`.
//!
//! ```text
//! cargo run --release -p kosmeo --example hide [-- --only 9001] [--no-lab]
//! ```

// The generators of kosmeo-test-graphs, which kosmeo has no dependency on
#[path = "../../kosmeo-test-graphs/src/lib.rs"]
#[allow(
    dead_code,
    reason = "the example uses the ladder generators, not the deep tree"
)]
mod test_graphs;

use std::time::Instant;

use kosmeo::{GraphInput, Hide, LayoutOptions, LayoutResult, Preset};
use kosmeo_core::geometry::Point;
use kosmeo_core::hide;
use kosmeo_core::math;
use kosmeo_core::rng::Rng;
use test_graphs::{LABELS, LADDER, clustered, clustered_hash, gnm, gnm_hash, seed};

fn points(flat: &[f32]) -> Vec<Point> {
    flat.as_chunks::<2>()
        .0
        .iter()
        .map(|xy| [f64::from(xy[0]), f64::from(xy[1])])
        .collect()
}

/// Generated types: 3 node types, then 2 edge types, from SplitMix64 seeded with `nodes * 31 + edges`.
fn generated(mut input: GraphInput) -> GraphInput {
    let edges = u32::try_from(input.edges.len()).expect("small");
    let mut rng = Rng::new(u64::from(seed(input.node_count, edges)));
    let mut draw = |n: usize| u32::try_from(rng.below(n)).expect("below 3");
    input.node_type = Some((0..input.node_count).map(|_| draw(3)).collect());
    input.edge_type = Some((0..edges).map(|_| draw(2)).collect());
    input
}

/// The lab's seven graphs (the force engine's fixture), the sample with its own types.
fn lab() -> Vec<(String, GraphInput)> {
    let text = include_str!("../../kosmeo-multilevel/tests/fixtures/lab.txt");
    let mut graphs = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(head) = lines.next() {
        let words: Vec<&str> = head.split(' ').collect();
        let widths: Vec<[f32; 2]> = lines
            .next()
            .expect("captions follow the head")
            .split(' ')
            .map(|w| [w.parse().expect("a width"), 12.0])
            .collect();
        let mut edges = Vec::new();
        while let Some(line) = lines.next_if(|line| !line.starts_with("graph")) {
            let (a, b) = line.split_once(' ').expect("an edge");
            edges.push([a.parse().expect("a node"), b.parse().expect("a node")]);
        }
        let input = GraphInput {
            caption: Some(widths),
            ..GraphInput::new(words[2].parse().expect("a count"), edges)
        };
        if words[1] != "sample" {
            graphs.push((words[1].to_owned(), generated(input)));
        }
    }
    // The sample with its labels and relationship types
    let text = include_str!("sample-typed.txt");
    let rows: Vec<Vec<u32>> = text
        .lines()
        .skip(1)
        .map(|line| {
            line.split(' ')
                .map(|x| x.parse().expect("a number"))
                .collect()
        })
        .collect();
    let (node_type, widths, rows) = (rows[0].clone(), &rows[1], &rows[2..]);
    let sample = GraphInput {
        node_type: Some(node_type),
        edge_type: Some(rows.iter().map(|r| r[2]).collect()),
        caption: Some(widths.iter().map(|&w| [w as f32, 12.0]).collect()),
        ..GraphInput::new(
            u32::try_from(widths.len()).expect("small"),
            rows.iter().map(|r| [r[0], r[1]]).collect(),
        )
    };
    graphs.insert(0, ("sample".to_owned(), sample));
    graphs
}

fn run(input: &GraphInput, options: &LayoutOptions) -> (LayoutResult, Vec<f32>, f64) {
    let clock = Instant::now();
    let mut engine = kosmeo::create_layout(input, options).expect("the graph lays out");
    while !engine.step(1000).done {}
    let result = engine.result();
    (
        result,
        engine.positions().to_vec(),
        clock.elapsed().as_secs_f64(),
    )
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
    let (plain, _, plain_time) = run(input, &plain_options);
    // The score alone, on the positions the cold auto scores on (the plain run's result, as drawn)
    let kinds = hide::candidates(input);
    let clock = Instant::now();
    let scored = hide::score(input, &points(&plain.positions), &kinds);
    let score_time = clock.elapsed().as_secs_f64();
    let (auto, _, auto_time) = run(
        input,
        &LayoutOptions {
            hide: Hide::Auto,
            ..plain_options.clone()
        },
    );
    assert_eq!(auto.hide_candidates, scored, "{name}");
    // Warm: hide switched on over the plain layout
    let warm_options = LayoutOptions {
        hide: Hide::Auto,
        previous: Some(plain.positions.clone()),
        ..plain_options.clone()
    };
    let warm = kosmeo::create_layout(input, &warm_options).map(|_| run(input, &warm_options));
    let (warm_cell, move_cell) = match warm {
        Ok((result, _, time)) => {
            let (was, now) = (points(&plain.positions), points(&result.positions));
            let visible: Vec<usize> = (0..was.len()).filter(|&v| result.layer[v] == 0).collect();
            let total: f64 = visible
                .iter()
                .map(|&v| math::hypot(now[v][0] - was[v][0], now[v][1] - was[v][1]))
                .sum();
            // L as the warm start reads it: the previous mean length of the edges the visible part keeps
            let node = result.hidden.iter().find(|k| k.node).map(|k| k.type_index);
            let edge = result.hidden.iter().find(|k| !k.node).map(|k| k.type_index);
            let (_, hidden_edge) = hide::hides(input, node, edge);
            let kept: std::collections::BTreeSet<[u32; 2]> = input
                .edges
                .iter()
                .zip(&hidden_edge)
                .filter(|&(&[a, b], &h)| !h && a != b)
                .map(|(&[a, b], _)| [a.min(b), a.max(b)])
                .collect();
            let length = kept
                .iter()
                .map(|&[a, b]| {
                    let (a, b) = (was[a as usize], was[b as usize]);
                    math::hypot(a[0] - b[0], a[1] - b[1])
                })
                .sum::<f64>()
                / kept.len().max(1) as f64;
            let mean = total / visible.len().max(1) as f64 / length;
            (
                format!("{} / {:.2}", crossings(&result), time),
                format!("{mean:.2}"),
            )
        }
        Err(error) => (format!("refused ({error})"), "-".to_owned()),
    };
    let hidden_nodes = auto.hidden.first().map_or(0, |k| k.hidden_nodes);
    println!(
        "| {name} | {} | {} / {} | {} | {} | {} | {} ({hidden_nodes} nodes) | {:.3} | {:.2} | {:.2} | {warm_cell} | {move_cell} | {} |",
        preset.name(),
        input.node_count,
        input.edges.len(),
        crossings(&plain),
        crossings(&auto),
        named(auto.hidden.first()),
        scored.len(),
        score_time,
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
        "| graph | preset | nodes / edges | crossings plain | crossings auto | hidden (score) | scored (hidden nodes) | score s | plain s | auto s | warm crossings / s | warm move L |"
    );
    println!("| --- | --- | --- | ---: | ---: | --- | --- | ---: | ---: | ---: | ---: | ---: |");
    if !args.iter().any(|a| a == "--no-lab") && only.is_none() {
        for (name, input) in lab() {
            for preset in [Preset::Classic, Preset::Spectral] {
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
                    .map(|&k| u32::from(k == test_graphs::Kind::Sees))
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
