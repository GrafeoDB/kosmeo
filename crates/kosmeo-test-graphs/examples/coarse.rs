//! Multilevel `kosmeo` on the shared ladder (docs/test-graphs.md): per size and family, the coarse path's time and
//! measures at a coarse target, against `classic` on the same graph, natively. Used to set `tuning.coarse_target`
//! and to check the release bar: no more overlaps than `classic` (crossings are reported, not barred). A row that
//! passes `classic`'s overlaps is marked, and the run then fails.
//!
//! ```text
//! cargo run --release -p kosmeo-test-graphs --example coarse [-- --target 500] [--only 9001] [--3d] [--exact]
//! ```
//!
//! `--exact` also runs the exact energy engine (`detail: "full"`) where the graph has at most 3,000 nodes.

use std::time::Instant;

use kosmeo::{Detail, Dimensions, GraphInput, LayoutOptions, Preset, Tuning};
use kosmeo_test_graphs::{LABELS, LADDER, clustered, gnm};

#[allow(clippy::cast_precision_loss, reason = "caption widths are short names")]
fn width(name: &str) -> f32 {
    6.0 * name.len() as f32
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // A flag given with a value that isn't a whole number stops the run, so no table runs at a default by mistake
    let value = |flag: &str| {
        let i = args.iter().position(|a| a == flag)?;
        let given = args.get(i + 1).map_or("", String::as_str);
        Some(
            given
                .parse::<u32>()
                .unwrap_or_else(|_| panic!("{flag} takes a whole number, not {given:?}")),
        )
    };
    let target = value("--target").unwrap_or(Tuning::DEFAULT.coarse_target);
    let only = value("--only");
    let space = args.iter().any(|a| a == "--3d");
    let exact = args.iter().any(|a| a == "--exact");
    let dimensions = if space {
        Dimensions::Three
    } else {
        Dimensions::Two
    };
    println!("coarse target {target}\n");
    println!(
        "| graph | drawn as | coarse s | crossings | overlaps | classic s | crossings | overlaps | exact s | crossings |"
    );
    println!("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|");
    // `--file F`: a graph as its node count, then `a b` per edge, in place of the ladder
    if let Some(file) = args
        .iter()
        .position(|a| a == "--file")
        .and_then(|i| args.get(i + 1))
    {
        let text = std::fs::read_to_string(file).expect("a readable graph");
        let mut lines = text.lines();
        let nodes: u32 = lines
            .next()
            .and_then(|l| l.trim().parse().ok())
            .expect("the node count");
        let edges: Vec<[u32; 2]> = lines
            .filter_map(|l| {
                let mut it = l.split_whitespace().map(|x| x.parse::<u32>().ok());
                Some([it.next()??, it.next()??])
            })
            .collect();
        let edge_count = edges.len();
        let input = GraphInput {
            caption: Some((0..nodes).map(|_| [48.0, 12.0]).collect()),
            ..GraphInput::new(nodes, edges)
        };
        let base = LayoutOptions {
            dimensions,
            tuning: Tuning {
                coarse_target: target,
                ..Tuning::DEFAULT
            },
            ..LayoutOptions::preset(Preset::Kosmeo)
        };
        let time = |options: &LayoutOptions| {
            let start = Instant::now();
            let result = kosmeo::layout(&input, options).expect("lays out");
            (start.elapsed().as_secs_f64(), result.measures)
        };
        let start = Instant::now();
        let drawn = kosmeo::layout(&input, &base).expect("lays out");
        let (coarse_secs, coarse) = (start.elapsed().as_secs_f64(), drawn.measures);
        let (classic_secs, classic) = time(&LayoutOptions {
            preset: Preset::Classic,
            ..base.clone()
        });
        let exact_cell = if exact && nodes <= 3_000 {
            let (exact_secs, exact) = time(&LayoutOptions {
                detail: Detail::Full,
                ..base.clone()
            });
            format!("{exact_secs:.1} | {}", exact.crossings)
        } else {
            "| ".to_owned()
        };
        println!(
            "| {file} {nodes}/{edge_count} | {} | {coarse_secs:.2} | {} | {} | {classic_secs:.2} | {} | {} | {exact_cell} |",
            drawn.drawn_as,
            coarse.crossings,
            over(coarse.node_overlaps, classic.node_overlaps),
            classic.crossings,
            classic.node_overlaps
        );
        if coarse.node_overlaps > classic.node_overlaps {
            std::process::exit(1);
        }
        return;
    }
    // `--per K`: K edges per node in place of the ladder's own counts
    let per = value("--per");
    let mut passed = 0;
    for (nodes, m) in LADDER {
        if only.is_some_and(|n| n != nodes) {
            continue;
        }
        let m = per.map_or(m, |k| k * nodes);
        let graph = clustered(nodes, m);
        let families = [
            (
                "gnm",
                gnm(nodes, m),
                (0..nodes)
                    .map(|i| width(&i.to_string()))
                    .collect::<Vec<_>>(),
            ),
            (
                "clustered",
                graph.edges,
                graph
                    .labels
                    .iter()
                    .zip(0..)
                    .map(|(&label, i)| width(&format!("{} {i}", LABELS[usize::from(label)])))
                    .collect(),
            ),
        ];
        for (family, edges, widths) in families {
            let input = GraphInput {
                caption: Some(widths.iter().map(|&w| [w, 12.0]).collect()),
                ..GraphInput::new(nodes, edges)
            };
            let run = |options: &LayoutOptions| {
                let start = Instant::now();
                let result = kosmeo::layout(&input, options).expect("lays out");
                (start.elapsed().as_secs_f64(), result)
            };
            let base = LayoutOptions {
                dimensions,
                tuning: Tuning {
                    coarse_target: target,
                    ..Tuning::DEFAULT
                },
                ..LayoutOptions::preset(Preset::Kosmeo)
            };
            let (coarse_s, coarse) = run(&base);
            let (classic_s, classic) = run(&LayoutOptions {
                preset: Preset::Classic,
                ..base.clone()
            });
            let exact_cell = if exact && nodes <= 3_000 {
                let (s, r) = run(&LayoutOptions {
                    detail: Detail::Full,
                    ..base.clone()
                });
                format!("{s:.1} | {}", r.measures.crossings)
            } else {
                "| ".to_owned()
            };
            let (c, k) = (&coarse.measures, &classic.measures);
            println!(
                "| {family} {nodes}/{m} | {} | {coarse_s:.2} | {} | {} | {classic_s:.2} | {} | {} | {exact_cell} |",
                coarse.drawn_as,
                c.crossings,
                over(c.node_overlaps, k.node_overlaps),
                k.crossings,
                k.node_overlaps
            );
            passed += usize::from(c.node_overlaps > k.node_overlaps);
        }
    }
    if passed > 0 {
        eprintln!("{passed} rows with more overlaps than classic");
        std::process::exit(1);
    }
}

/// The coarse path's overlaps, marked where they pass `classic`'s.
fn over(coarse: u32, classic: u32) -> String {
    if coarse > classic {
        format!("**{coarse}** (over)")
    } else {
        coarse.to_string()
    }
}
