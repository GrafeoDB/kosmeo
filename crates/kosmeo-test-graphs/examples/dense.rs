//! `kosmeo` against `classic` where `kosmeo`'s coarse graph is dense, natively: the example graphs
//! (`examples/<name>/graph.json`, laid out as the gallery lays them out: node types, `detail: "auto"`) or the shared
//! ladder's rows (`--ladder`, with the coarse example's captions). Per graph: drawn as, time, and crossings and
//! overlaps counted here from the positions, not read from the result, whose measures may run out of budget.
//!
//! ```text
//! cargo run --release -p kosmeo-test-graphs --example dense [-- --3d] [--graphs usair,polblogs] [--ladder] [--seed 7]
//! ```
//!
//! A crossing count marked `~` is an estimate from drawn edge pairs.

use std::time::Instant;

use kosmeo::{Dimensions, GraphInput, LayoutOptions, LayoutResult, Preset};
use kosmeo_core::Graph;
use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::geometry::cross;
use kosmeo_core::measure::{crossings, hard_overlaps};
use kosmeo_core::measure3::sphere_overlaps;
use kosmeo_core::options::Tuning;
use kosmeo_core::rng::Rng;
use kosmeo_test_graphs::{LABELS, LADDER, clustered, gnm};

/// The example graphs whose coarse graph is dense.
const DENSE: &str =
    "usair,flavor-bi,erdos,languages,roget,clustered-1000,bible-chapters,polblogs,grid2000";
/// Edge-pair checks before the crossings are estimated from drawn pairs instead, and the pairs drawn.
const EXACT: u64 = 300_000_000;
const DRAWN: u32 = 20_000_000;

/// The crossings, marked `~` when estimated.
fn crossed(p: &[[f64; 2]], edges: &[[u32; 2]]) -> String {
    if let Some(count) = crossings(p, edges, &mut Budget::new(EXACT)) {
        return count.to_string();
    }
    let mut rng = Rng::new(11);
    let mut hits = 0_u64;
    for _ in 0..DRAWN {
        let [one, two] = [edges[rng.below(edges.len())], edges[rng.below(edges.len())]];
        if !one.iter().any(|end| two.contains(end)) {
            let [from, to, start, end] = [one[0], one[1], two[0], two[1]].map(|v| p[v as usize]);
            hits += u64::from(cross(from, to, start, end));
        }
    }
    let pairs = edges.len() as f64 * (edges.len() as f64 - 1.0) / 2.0;
    format!("~{:.0}", hits as f64 / f64::from(DRAWN) * pairs)
}

/// Crossings (2D only) and overlapping node boxes of a result.
fn counts(input: &GraphInput, result: &LayoutResult, space: bool) -> (String, usize) {
    let boxes = Boxes::new(input, &Tuning::DEFAULT);
    let mut all = Budget::unlimited();
    if space {
        let p: Vec<[f64; 3]> = result
            .positions
            .chunks(3)
            .map(|q| [q[0], q[1], q[2]].map(f64::from))
            .collect();
        return (
            "n/m".into(),
            sphere_overlaps(&p, &boxes.radius, &mut all).len(),
        );
    }
    let p: Vec<[f64; 2]> = result
        .positions
        .chunks(2)
        .map(|q| [q[0], q[1]].map(f64::from))
        .collect();
    let edgeless = Graph::new(&GraphInput::new(input.node_count, Vec::new()));
    let overlaps = hard_overlaps(&p, &edgeless, &boxes, &mut all) as usize;
    (crossed(&p, &Graph::new(input).edges()), overlaps)
}

fn number(text: &str) -> f64 {
    text.trim_start_matches('~').parse().unwrap_or(f64::NAN)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
    };
    let space = args.iter().any(|a| a == "--3d");
    let seed: u64 = value("--seed").map_or(7, |s| s.parse().expect("a seed"));
    let dump = value("--dump");
    let mut graphs: Vec<(String, GraphInput)> = Vec::new();
    if args.iter().any(|a| a == "--ladder") {
        for (nodes, m) in LADDER {
            let graph = clustered(nodes, m);
            let width = |name: String| [6.0 * name.len() as f32, 12.0];
            let families = [
                (
                    "gnm",
                    gnm(nodes, m),
                    (0..nodes).map(|i| width(i.to_string())).collect::<Vec<_>>(),
                ),
                (
                    "clustered",
                    graph.edges,
                    graph
                        .labels
                        .iter()
                        .zip(0..)
                        .map(|(&label, i)| width(format!("{} {i}", LABELS[usize::from(label)])))
                        .collect(),
                ),
            ];
            for (family, edges, captions) in families {
                let input = GraphInput {
                    caption: Some(captions),
                    ..GraphInput::new(nodes, edges)
                };
                graphs.push((format!("{family} {nodes}/{m}"), input));
            }
        }
    } else {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
        for name in value("--graphs").map_or(DENSE, String::as_str).split(',') {
            let text =
                std::fs::read_to_string(format!("{root}/{name}/graph.json")).expect("a graph");
            let json: serde_json::Value = serde_json::from_str(&text).expect("json");
            let ids = |key: &str| -> Vec<u32> {
                json[key]
                    .as_array()
                    .expect("an array")
                    .iter()
                    .map(|v| u32::try_from(v.as_u64().expect("a number")).expect("a u32"))
                    .collect()
            };
            let (types, flat) = (ids("nodeType"), ids("edges"));
            let n = u32::try_from(types.len()).expect("a u32");
            let input = GraphInput {
                node_type: Some(types),
                ..GraphInput::new(n, flat.chunks(2).map(|e| [e[0], e[1]]).collect())
            };
            graphs.push((name.to_owned(), input));
        }
    }
    println!("| graph | kosmeo as | s | crossings | overlaps | classic s | crossings | overlaps |");
    println!("|---|---|---:|---:|---:|---:|---:|---:|");
    for (name, input) in &graphs {
        let base = LayoutOptions {
            seed,
            dimensions: if space {
                Dimensions::Three
            } else {
                Dimensions::Two
            },
            ..LayoutOptions::preset(Preset::Kosmeo)
        };
        let run = |options: &LayoutOptions| {
            let start = Instant::now();
            let result = kosmeo::layout(input, options).expect("lays out");
            (start.elapsed().as_secs_f64(), result)
        };
        let (s, k) = run(&base);
        let (cs, c) = run(&LayoutOptions {
            preset: Preset::Classic,
            ..base.clone()
        });
        if let Some(dir) = dump {
            for (preset, result) in [("kosmeo", &k), ("classic", &c)] {
                let path = format!("{dir}/{name}-{preset}.json");
                std::fs::write(
                    path,
                    serde_json::to_string(&result.positions).expect("json"),
                )
                .expect("writes");
            }
        }
        let ((kx, ko), (cx, co)) = (counts(input, &k, space), counts(input, &c, space));
        let bold = |a: String, over: bool| if over { format!("**{a}**") } else { a };
        println!(
            "| {name} | {} | {s:.2} | {} | {} | {cs:.2} | {cx} | {co} |",
            k.drawn_as,
            bold(kx.clone(), number(&kx) > number(&cx)),
            bold(ko.to_string(), ko > co),
        );
    }
}
