//! The performance checkpoint on the shared ladder (docs/test-graphs.md): for each size and family, the energy
//! engine's setup time, its cost per move (the median of sweeps of n moves) and one room check (the fourth sweep
//! holds the first), then with `--full` the whole run to done: its time and its measures. Captions are the lab's: 6 units per character, 12 high; clustered nodes are named
//! "{label} {i}", gnm nodes "{i}".
//!
//! ```text
//! cargo run --release -p kosmeo-test-graphs --example ladder [-- --write DIR] [--only 1000]
//! ```
//!
//! `--write DIR` also writes each graph as `{family}-{nodes}-{edges}.txt` (`source target` per line, then the
//! captions as `w h` per node after a `captions` line), for the WASM run of `scripts/ladder-wasm.ts`.

use std::fmt::Write as _;
use std::time::Instant;

use kosmeo::{GraphInput, LayoutOptions, Preset};
use kosmeo_test_graphs::{LABELS, LADDER, clustered, gnm};

const SWEEPS: usize = 4;

#[allow(clippy::cast_precision_loss, reason = "caption widths are short names")]
fn width(name: &str) -> f32 {
    6.0 * name.len() as f32
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
    };
    let write = flag("--write");
    let only: Option<u32> = flag("--only").and_then(|n| n.parse().ok());
    let full = args.iter().any(|a| a == "--full");
    println!(
        "| family | nodes / edges | setup s | per move µs | room check s | run s | crossings | overlaps | node on edge |"
    );
    println!("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    for (nodes, edges) in LADDER {
        if only.is_some_and(|n| n != nodes) {
            continue;
        }
        let graph = clustered(nodes, edges);
        let families = [
            (
                "gnm",
                gnm(nodes, edges),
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
        for (family, list, widths) in families {
            if let Some(dir) = write {
                let mut text = String::new();
                for [a, b] in &list {
                    _ = writeln!(text, "{a} {b}");
                }
                text.push_str("captions\n");
                for w in &widths {
                    _ = writeln!(text, "{w} 12");
                }
                std::fs::write(format!("{dir}/{family}-{nodes}-{edges}.txt"), text)
                    .expect("the --write directory exists");
            }
            let input = GraphInput {
                caption: Some(widths.iter().map(|&w| [w, 12.0]).collect()),
                ..GraphInput::new(nodes, list)
            };
            let options = LayoutOptions {
                steps_per_node: 300,
                ..LayoutOptions::preset(Preset::Kosmeo)
            };
            let clock = Instant::now();
            let mut run = kosmeo::create_layout(&input, &options).expect("the ladder lays out");
            let setup = clock.elapsed().as_secs_f64();
            let sweeps: Vec<f64> = (0..SWEEPS)
                .map(|_| {
                    let clock = Instant::now();
                    run.step(nodes);
                    clock.elapsed().as_secs_f64()
                })
                .collect();
            let mut plain = sweeps[..SWEEPS - 1].to_vec();
            plain.sort_by(f64::total_cmp);
            let sweep = plain[plain.len() / 2];
            let per_move = sweep / f64::from(nodes);
            let check = (sweeps[SWEEPS - 1] - sweep).max(0.0);
            let (mut run_time, mut tail) = (String::from("-"), String::from("- | - | -"));
            if full {
                let clock = Instant::now();
                while !run.step(nodes).done {}
                let result = run.result();
                run_time = format!(
                    "{:.1}",
                    setup + sweeps.iter().sum::<f64>() + clock.elapsed().as_secs_f64()
                );
                let m = result.measures;
                tail = format!("{} | {} | {}", m.crossings, m.node_overlaps, m.node_edge);
            }
            println!(
                "| {family} | {nodes} / {edges} | {setup:.2} | {:.1} | {check:.2} | {run_time} | {tail} |",
                per_move * 1e6
            );
        }
    }
}
