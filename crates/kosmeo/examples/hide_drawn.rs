//! `hide: auto` against no hide as grafeo-ui draws them: `classic` with a 1280 by 800 frame, nodes of radius 5 px, on
//! the clustered and gnm ladders. Per graph and mode: the hidden type, overlaps and nodes on edges as drawn (visible
//! nodes and edges), the median drawn edge (visible edges), visible crossings and the time. The clustered ladder
//! carries its labels and `LINKS`/`SEES`; gnm gets generated types (3 node types, then 2 edge types, from SplitMix64
//! seeded with `nodes * 31 + edges`).
//!
//! ```text
//! cargo run --release -p kosmeo --example hide_drawn [-- SIZES...]
//! ```

// The generators of kosmeo-test-graphs, which kosmeo has no dependency on
#[path = "../../kosmeo-test-graphs/src/lib.rs"]
#[allow(dead_code, reason = "the example uses only the ladder generators")]
mod test_graphs;

use std::time::Instant;

use kosmeo::{GraphInput, Hide, LayoutOptions, Preset};
use kosmeo_core::budget::Budget;
use kosmeo_core::math;
use kosmeo_core::measure::{crossings, drawn_overlaps};
use kosmeo_core::rng::Rng;
use test_graphs::{LADDER, clustered, gnm, seed};

const FRAME: [f32; 2] = [1280.0, 800.0];
const RADIUS: f32 = 5.0;

fn generated(mut input: GraphInput) -> GraphInput {
    let edges = u32::try_from(input.edges.len()).expect("small");
    let mut rng = Rng::new(u64::from(seed(input.node_count, edges)));
    let mut draw = |n: usize| u32::try_from(rng.below(n)).expect("below 3");
    input.node_type = Some((0..input.node_count).map(|_| draw(3)).collect());
    input.edge_type = Some((0..edges).map(|_| draw(2)).collect());
    input
}

fn row(name: &str, mode: &str, input: &GraphInput, hide: Hide) {
    let options = LayoutOptions {
        hide,
        frame: std::env::var("NO_FRAME").is_err().then_some(FRAME),
        measures: Some(false),
        ..LayoutOptions::preset(Preset::Classic)
    };
    let clock = Instant::now();
    let result = kosmeo::layout(input, &options).expect("lays out");
    let seconds = clock.elapsed().as_secs_f64();
    let p: Vec<[f64; 2]> = result
        .positions
        .as_chunks::<2>()
        .0
        .iter()
        .map(|q| [f64::from(q[0]), f64::from(q[1])])
        .collect();
    // The visible part: nodes on layer 0, edges of a hidden edge type or at a hidden node left out
    let visible: Vec<bool> = result.layer.iter().map(|&l| l == 0).collect();
    // Off rows can be measured on the edges auto keeps (`SAME_EDGES=type`), to compare like with like
    let hidden_edge = result
        .hidden
        .iter()
        .find(|h| !h.node)
        .map(|h| h.type_index)
        .or_else(|| {
            std::env::var("SAME_EDGES")
                .ok()
                .and_then(|t| t.parse().ok())
        });
    let edges: Vec<[u32; 2]> = input
        .edges
        .iter()
        .enumerate()
        .filter(|&(e, &[a, b])| {
            visible[a as usize]
                && visible[b as usize]
                && hidden_edge
                    .is_none_or(|t| input.edge_type.as_deref().is_none_or(|types| types[e] != t))
        })
        .map(|(_, &e)| e)
        .collect();
    let radius: Vec<f64> = visible
        .iter()
        .map(|&v| if v { f64::from(RADIUS) } else { 0.0 })
        .collect();
    // As the view draws it: the visible nodes fitted to the frame (a warm start keeps its previous coordinates)
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for (q, _) in p.iter().zip(&visible).filter(|(_, v)| **v) {
        for k in 0..2 {
            low[k] = low[k].min(q[k]);
            high[k] = high[k].max(q[k]);
        }
    }
    let scale = if std::env::var("NO_FRAME").is_ok() {
        1.0
    } else {
        (f64::from(FRAME[0]) / (high[0] - low[0]).max(1e-9))
            .min(f64::from(FRAME[1]) / (high[1] - low[1]).max(1e-9))
    };
    let p: Vec<[f64; 2]> = p.iter().map(|q| [q[0] * scale, q[1] * scale]).collect();
    let (overlaps, hits) = drawn_overlaps(&p, &radius, &edges);
    let crossed = crossings(&p, &edges, &mut Budget::new(200_000_000))
        .map_or("~".to_owned(), |c| c.to_string());
    let mut lengths: Vec<f64> = edges
        .iter()
        .map(|&[a, b]| {
            math::hypot(
                p[a as usize][0] - p[b as usize][0],
                p[a as usize][1] - p[b as usize][1],
            )
        })
        .collect();
    lengths.sort_by(f64::total_cmp);
    let median = lengths.get(lengths.len() / 2).copied().unwrap_or(0.0);
    let chosen = result.hidden.first().map_or("-".to_owned(), |h| {
        format!("{} {}", if h.node { "node" } else { "edge" }, h.type_index)
    });
    println!(
        "| {name} | {mode} | {chosen} | {overlaps} | {hits} | {median:.1} | {crossed} | {seconds:.2} | {} |",
        result.drawn_reason
    );
}

fn main() {
    println!(
        "| graph | mode | hidden | overlaps drawn | nodes on edges drawn | median edge px | crossings | time s | drawn |"
    );
    println!("| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |");
    let sizes: Vec<u32> = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse().ok())
        .collect();
    for (nodes, edges) in LADDER.into_iter().take(5) {
        if !sizes.is_empty() && !sizes.contains(&nodes) {
            continue;
        }
        let graph = clustered(nodes, edges);
        let clustered_input = GraphInput {
            node_type: Some(graph.labels.iter().map(|&l| u32::from(l)).collect()),
            edge_type: Some(graph.kinds.iter().map(|&k| 10 + k as u32).collect()),
            size: Some(vec![RADIUS; nodes as usize]),
            ..GraphInput::new(nodes, graph.edges.clone())
        };
        let gnm_input = generated(GraphInput {
            size: Some(vec![RADIUS; nodes as usize]),
            ..GraphInput::new(nodes, gnm(nodes, edges))
        });
        for (name, input) in [
            (format!("clustered {nodes}"), clustered_input),
            (format!("gnm {nodes}"), gnm_input),
        ] {
            row(&name, "off", &input, Hide::None);
            row(&name, "auto", &input, Hide::Auto);
        }
    }
}
