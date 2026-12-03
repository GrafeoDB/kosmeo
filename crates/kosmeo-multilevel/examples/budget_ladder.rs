//! The work budget on the shared ladder (docs/test-graphs.md), `classic` on both families. Four tables:
//!
//! - `--spend`: what the schedule without a budget spends (units and plan), the base of `AUTO_UNITS`.
//! - `--time` (the default): the native time per size at `budget: auto`, create and steps to done, then `result()`
//!   without measures (as grafeo-ui calls it, with a frame); the units spent, the plan and whether the budget cut.
//! - `--anytime`: at 9,001 nodes, stress and crossings of the unprojected layout (exact measures) at 25, 50, 100 and
//!   200 % of `AUTO_UNITS`.
//! - `--evenness`: at 9,001 nodes, `progress().fraction` at each quarter of the run's wall time.
//! - `--chunk`: the native time of one `step(1)`, one force iteration, the chunk of the JavaScript runner
//!   (`runLayout`), for `classic` and `multilevel`: the median and the longest over a run at `budget: auto`. The longest
//!   is the floor on a runner's longest slice.
//!
//! ```text
//! cargo run --release -p kosmeo-multilevel --example budget_ladder [-- --spend|--time|--anytime|--evenness|--chunk]
//! ```
//!
//! The clock is the example's: the engine reads none.

use std::time::Instant;

use kosmeo_core::{Engine, GraphInput, LayoutOptions, Preset, WorkBudget};
use kosmeo_multilevel::AUTO_UNITS;
use kosmeo_test_graphs::{LABELS, LADDER, clustered, gnm};

#[allow(clippy::cast_precision_loss, reason = "caption widths are short names")]
fn width(name: &str) -> f32 {
    6.0 * name.len() as f32
}

/// Both families at `nodes` and `edges`, with the lab's captions.
fn families(nodes: u32, edges: u32) -> [(&'static str, GraphInput); 2] {
    let graph = clustered(nodes, edges);
    let named: Vec<[f32; 2]> = graph
        .labels
        .iter()
        .zip(0..)
        .map(|(&label, i)| [width(&format!("{} {i}", LABELS[usize::from(label)])), 12.0])
        .collect();
    let plain: Vec<[f32; 2]> = (0..nodes).map(|i| [width(&i.to_string()), 12.0]).collect();
    [
        (
            "gnm",
            GraphInput {
                caption: Some(plain),
                ..GraphInput::new(nodes, gnm(nodes, edges))
            },
        ),
        (
            "clustered",
            GraphInput {
                caption: Some(named),
                ..GraphInput::new(nodes, graph.edges)
            },
        ),
    ]
}

fn classic(budget: WorkBudget) -> LayoutOptions {
    LayoutOptions {
        budget,
        measures: Some(false),
        ..LayoutOptions::preset(Preset::Classic)
    }
}

fn run_to_done(input: &GraphInput, options: &LayoutOptions) -> Box<dyn Engine> {
    let mut run = kosmeo_multilevel::create(input, options).expect("the ladder lays out");
    while !run.step(1000).done {}
    run
}

fn spend() {
    println!("| family | nodes / edges | units | planned | s |");
    println!("| --- | --- | ---: | ---: | ---: |");
    for (nodes, edges) in LADDER {
        for (family, input) in families(nodes, edges) {
            let clock = Instant::now();
            let run = run_to_done(&input, &classic(WorkBudget::Units(u64::MAX)));
            let used = run.budget().expect("a force run has a budget");
            println!(
                "| {family} | {nodes} / {edges} | {} | {} | {:.3} |",
                used.units,
                used.planned,
                clock.elapsed().as_secs_f64()
            );
        }
    }
}

fn time() {
    println!("| family | nodes / edges | layout s | result s | total s | units | planned | cut |");
    println!("| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |");
    for (nodes, edges) in LADDER {
        for (family, input) in families(nodes, edges) {
            let clock = Instant::now();
            let run = run_to_done(&input, &classic(WorkBudget::Auto));
            let layout = clock.elapsed().as_secs_f64();
            let result = run.result();
            let total = clock.elapsed().as_secs_f64();
            let used = result.chosen.budget.expect("a force run has a budget");
            println!(
                "| {family} | {nodes} / {edges} | {layout:.3} | {:.3} | {total:.3} | {} | {} | {} |",
                total - layout,
                used.units,
                used.planned,
                used.cut
            );
        }
    }
}

fn anytime() {
    println!("| family | budget | units | cut | stress | crossings |");
    println!("| --- | ---: | ---: | --- | ---: | ---: |");
    for (family, input) in families(9_001, 36_004) {
        for percent in [25, 50, 100, 200] {
            let options = LayoutOptions {
                project: false,
                measures: Some(true),
                result_budget: u64::MAX,
                ..classic(WorkBudget::Units(AUTO_UNITS / 100 * percent))
            };
            let result = run_to_done(&input, &options).result();
            let used = result.chosen.budget.expect("a force run has a budget");
            assert!(!result.measures.partial, "exact measures");
            println!(
                "| {family} | {percent} % | {} | {} | {:.4} | {} |",
                used.units, used.cut, result.measures.stress, result.measures.crossings
            );
        }
    }
}

fn evenness() {
    println!("| family | share of time | fraction | off by |");
    println!("| --- | ---: | ---: | ---: |");
    for (family, input) in families(9_001, 36_004) {
        let options = classic(WorkBudget::Auto);
        let mut run = kosmeo_multilevel::create(&input, &options).expect("the ladder lays out");
        let clock = Instant::now();
        let mut samples = vec![(0.0, run.progress().fraction)];
        // Small steps, so the samples are close in time
        while !run.step(500).done {
            samples.push((clock.elapsed().as_secs_f64(), run.progress().fraction));
        }
        let total = clock.elapsed().as_secs_f64();
        for quarter in [0.25, 0.5, 0.75] {
            let at = samples
                .iter()
                .rfind(|(t, _)| *t <= quarter * total)
                .map_or(0.0, |&(_, f)| f64::from(f));
            println!("| {family} | {quarter} | {at:.3} | {:+.3} |", at - quarter);
        }
    }
}

fn chunk() {
    println!("| preset | family | nodes / edges | chunks | median ms | longest ms |");
    println!("| --- | --- | --- | ---: | ---: | ---: |");
    for preset in [Preset::Classic, Preset::Multilevel] {
        for (nodes, edges) in LADDER {
            for (family, input) in families(nodes, edges) {
                let options = LayoutOptions {
                    preset,
                    ..classic(WorkBudget::Auto)
                };
                let mut run =
                    kosmeo_multilevel::create(&input, &options).expect("the ladder lays out");
                let mut times = Vec::new();
                loop {
                    let clock = Instant::now();
                    let done = run.step(1).done;
                    times.push(clock.elapsed().as_secs_f64() * 1000.0);
                    if done {
                        break;
                    }
                }
                times.sort_by(f64::total_cmp);
                println!(
                    "| {} | {family} | {nodes} / {edges} | {} | {:.2} | {:.2} |",
                    preset.name(),
                    times.len(),
                    times[times.len() / 2],
                    times[times.len() - 1]
                );
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has("--spend") {
        spend();
    } else if has("--anytime") {
        anytime();
    } else if has("--evenness") {
        evenness();
    } else if has("--chunk") {
        chunk();
    } else {
        time();
    }
}
