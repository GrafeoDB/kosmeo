//! Quality against work: each energy preset at a few caps on its work, the table its default cap
//! (`presets::WORK_CAP`) is read off.
//!
//! cargo run --release -p kosmeo-energy --example work_probe -- GRAPHS PRESETS CAPS [3d]
//!
//! `GRAPHS` is a comma-separated list of `gnm-NODES-EDGES`, `clustered-NODES-EDGES`, `tree-NODES` and the names in
//! `docs/assets/graphs`; `PRESETS` the presets; `CAPS` the caps in millions of units, `auto` for the preset's own. Every
//! run is annealed, whatever its size (`detail: "full"`), and ends by its cap, so none runs away.
//!
//! Per run: the moves made of those planned, the work done, the time of create, of the dearest `step(1)` and of the
//! run (rough: they follow the machine), and the result measured in full: crossings, node overlaps and stress, in 3D
//! the near node-edge and edge-edge pairs for the crossings.
use std::time::Instant;

use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::options::{Detail, Tuning};
use kosmeo_core::pairs::{EXACT_CAP, Pairs};
use kosmeo_core::{Dimensions, Graph, GraphInput, LayoutOptions, Preset, measure, measure3};

/// The graph named `name`.
fn graph(name: &str) -> GraphInput {
    let number = |at: usize| -> u32 {
        let part = name.split('-').nth(at).expect("a count in the name");
        part.parse().expect("a whole number")
    };
    match name.split('-').next() {
        Some("gnm") => GraphInput::new(number(1), kosmeo_test_graphs::gnm(number(1), number(2))),
        Some("clustered") => {
            let edges = kosmeo_test_graphs::clustered(number(1), number(2)).edges;
            GraphInput::new(number(1), edges)
        }
        Some("tree") => GraphInput::new(number(1), kosmeo_test_graphs::deep_tree(number(1))),
        _ => {
            let path = format!("docs/assets/graphs/{name}.json");
            let text = std::fs::read_to_string(&path).expect("a graph of docs/assets/graphs");
            let numbers = |key: &str| -> Vec<u32> {
                let at = text.find(&format!("\"{key}\":[")).expect("the key") + key.len() + 4;
                let end = at + text[at..].find(']').expect("a closed list");
                let items = text[at..end].split(',').filter(|s| !s.trim().is_empty());
                items.map(|s| s.trim().parse().expect("a number")).collect()
            };
            let nodes = u32::try_from(numbers("nodeType").len()).expect("small");
            let edges = numbers("edges").chunks(2).map(|c| [c[0], c[1]]).collect();
            GraphInput::new(nodes, edges)
        }
    }
}

/// The result's positions measured without a budget: crossings (or the near pairs in 3D), overlaps and stress.
fn measured(input: &GraphInput, flat: &[f32], space: bool) -> String {
    let graph = Graph::new(input);
    let boxes = Boxes::new(input, &Tuning::DEFAULT);
    let (pairs, mut budget) = (Pairs::of(&graph), Budget::unlimited());
    if space {
        let p: Vec<_> = flat
            .as_chunks::<3>()
            .0
            .iter()
            .map(|q| q.map(f64::from))
            .collect();
        let gaps = [boxes.clearance, boxes.edge_gap];
        let m = measure3::measure(&p, &graph, &pairs, &boxes.radius, gaps, 55.0, &mut budget);
        return format!(
            "{}+{}\t{}\t{:.4}",
            m.node_edge, m.edge_edge, m.node_overlaps, m.stress
        );
    }
    let p: Vec<_> = flat
        .as_chunks::<2>()
        .0
        .iter()
        .map(|q| q.map(f64::from))
        .collect();
    let shape = kosmeo_core::Shape::default();
    let m = measure::measure(&p, &graph, &pairs, &boxes, shape, 55.0, &mut budget);
    format!("{}\t{}\t{:.4}", m.crossings, m.node_overlaps, m.stress)
}

#[allow(clippy::cast_precision_loss, reason = "counts for reading")]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [graphs, presets, caps, rest @ ..] = &args[..] else {
        eprintln!("usage: work_probe GRAPHS PRESETS CAPS [3d]");
        std::process::exit(2)
    };
    let space = rest.iter().any(|word| word == "3d");
    println!(
        "graph\tpreset\tnodes\tedges\tcap_M\tmoves\tplanned\twork_M\tcreate_s\tstep_s\trun_s\tcrossings\toverlaps\tstress"
    );
    for name in graphs.split(',') {
        let input = graph(name);
        for preset in presets.split(',') {
            let preset: Preset = preset.parse().expect("a preset");
            for cap in caps.split(',') {
                let options = LayoutOptions {
                    preset,
                    dimensions: if space {
                        Dimensions::Three
                    } else {
                        Dimensions::Two
                    },
                    detail: Detail::Full,
                    // springs compares every pair, so it ends with the exact mode
                    exact_below: if preset == Preset::Springs {
                        EXACT_CAP
                    } else {
                        LayoutOptions::default().exact_below
                    },
                    measures: Some(false),
                    ..LayoutOptions::default()
                };
                let mut settings =
                    kosmeo_energy::presets::settings(preset).expect("an energy preset");
                if cap != "auto" {
                    let millions: u64 = cap.parse().expect("a cap in millions of units");
                    settings.work_cap = Some(millions * 1_000_000);
                }
                let start = Instant::now();
                let mut run = match kosmeo_energy::create_with(&input, &options, settings) {
                    Ok(run) => run,
                    Err(refused) => {
                        println!("{name}\t{}\trefused: {refused}", preset.name());
                        continue;
                    }
                };
                let create = start.elapsed().as_secs_f64();
                let (start, mut longest) = (Instant::now(), 0.0_f64);
                loop {
                    let step = Instant::now();
                    let done = run.step(1).done;
                    longest = longest.max(step.elapsed().as_secs_f64());
                    if done {
                        break;
                    }
                }
                let took = start.elapsed().as_secs_f64();
                let result = run.result();
                let used = result.chosen.budget.expect("an energy run has a budget");
                let work = result.chosen.crossing_work.unwrap_or(0) * used.units;
                println!(
                    "{name}\t{}\t{}\t{}\t{cap}\t{}\t{}\t{:.0}\t{create:.2}\t{longest:.3}\t{took:.1}\t{}",
                    preset.name(),
                    input.node_count,
                    input.edges.len(),
                    used.units,
                    used.planned,
                    work as f64 / 1e6,
                    measured(&input, &result.positions, space),
                );
            }
        }
    }
}
