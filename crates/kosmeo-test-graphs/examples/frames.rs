//! The force engine's frames mid-run (smooth frames): per case, the largest node move between consecutive frames, in
//! edge lengths L, and the frame pairs across a level change against the mean of every pair's largest move (a change
//! passes when its move is at most that mean). Two framings: A, a frame after every iteration; B, as `runLayout`
//! frames, after about 100 ms of work in WASM (native units per ms over [`WASM_SLOWER`]) and at every level change.
//! A candidate restart (graphs up to 300 nodes) is reported apart, against framing B's mean. Then the time of
//! `positions()` at 9,001 nodes, and of a step on a coarse level with `hide` on (the hidden layer reads the frame after
//! every step).
//!
//! ```text
//! cargo run --release -p kosmeo-test-graphs --example frames
//! ```
//!
//! The clock is the example's: the engine reads none.

use std::time::Instant;

use kosmeo::{Dimensions, Engine, GraphInput, Hide, LayoutOptions, Preset};
use kosmeo_core::math;
use kosmeo_test_graphs::{clustered, gnm};

/// How much slower WASM runs than native, for framing B's clock.
const WASM_SLOWER: f64 = 2.0;
/// `runLayout`'s default `frameMs`.
const FRAME_MS: f64 = 100.0;

/// A pair of consecutive frames: the level of the later one, whether the level changed between them (and whether
/// that was a restart, back to the coarsest), and the largest node move in L.
struct Pair {
    change: bool,
    restart: bool,
    largest: f64,
}

fn largest_move(a: &[f32], b: &[f32], d: usize, length: f64) -> f64 {
    a.chunks(d)
        .zip(b.chunks(d))
        .map(|(p, q)| {
            p.iter()
                .zip(q)
                .map(|(x, y)| math::powi(f64::from(*x) - f64::from(*y), 2))
                .sum::<f64>()
                .sqrt()
        })
        .fold(0.0, f64::max)
        / length
}

/// Steps `input` to done, one iteration at a time, taking a frame after each step when `every` is `None` (framing
/// A), else when `every` units have passed or the level changed (framing B).
fn frames(input: &GraphInput, options: &LayoutOptions, every: Option<u64>) -> Vec<Pair> {
    let d = if options.dimensions == Dimensions::Three {
        3
    } else {
        2
    };
    let length = f64::from(options.edge_length);
    let mut engine = kosmeo::create_layout(input, options).unwrap();
    let mut last = engine.positions().to_vec();
    let mut level = engine.progress().level;
    let mut since = 0;
    let mut pairs = Vec::new();
    loop {
        let units = engine.budget().map_or(0, |b| b.units);
        // The done step's frame counts too: on multilevel it can bring back the best candidate
        let done = engine.step(1).done;
        let now = engine.progress().level;
        let spent = engine.budget().map_or(0, |b| b.units) - units;
        since += spent;
        if !done && every.is_some_and(|u| since < u) && now == level {
            continue;
        }
        since = 0;
        let frame = engine.positions().to_vec();
        pairs.push(Pair {
            change: now != level,
            restart: now < level,
            largest: largest_move(&last, &frame, d, length),
        });
        last = frame;
        level = now;
        if done {
            break;
        }
    }
    pairs
}

/// Units per 100 ms of WASM for this case: native units per ms of a run without frames, over [`WASM_SLOWER`].
fn frame_units(input: &GraphInput, options: &LayoutOptions) -> u64 {
    let clock = Instant::now();
    let mut engine = kosmeo::create_layout(input, options).unwrap();
    while !engine.step(1).done {}
    let ms = clock.elapsed().as_secs_f64() * 1e3;
    let units = engine.budget().map_or(0, |b| b.units) as f64;
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a positive unit count"
    )]
    let every = (units / ms * FRAME_MS / WASM_SLOWER).max(1.0) as u64;
    every
}

/// The mean of the pairs' largest moves, the largest move at a level change (restarts apart), the largest restart,
/// and whether every change is within the mean.
fn summary(pairs: &[Pair]) -> (f64, f64, f64, bool) {
    let mean = pairs.iter().map(|p| p.largest).sum::<f64>() / pairs.len().max(1) as f64;
    let change = pairs
        .iter()
        .filter(|p| p.change && !p.restart)
        .map(|p| p.largest)
        .fold(0.0, f64::max);
    let restart = pairs
        .iter()
        .filter(|p| p.restart)
        .map(|p| p.largest)
        .fold(0.0, f64::max);
    (mean, change, restart, change <= mean)
}

fn family(name: &str, nodes: u32) -> GraphInput {
    let edges = 4 * nodes;
    let edges = if name == "gnm" {
        gnm(nodes, edges)
    } else {
        clustered(nodes, edges).edges
    };
    GraphInput::new(nodes, edges)
}

fn options(preset: Preset, dimensions: Dimensions) -> LayoutOptions {
    LayoutOptions {
        dimensions,
        measures: Some(false),
        ..LayoutOptions::preset(preset)
    }
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// The median time of `positions()` per frame on the coarse levels and on the finest, in µs, at framing A.
fn positions_time(input: &GraphInput, options: &LayoutOptions) -> (f64, f64) {
    let mut engine = kosmeo::create_layout(input, options).unwrap();
    let (mut coarse, mut finest) = (Vec::new(), Vec::new());
    while !engine.step(1).done {
        let progress = engine.progress();
        let clock = Instant::now();
        std::hint::black_box(engine.positions());
        let us = clock.elapsed().as_secs_f64() * 1e6;
        if progress.level + 1 < progress.levels {
            coarse.push(us);
        } else {
            finest.push(us);
        }
    }
    (median(coarse), median(finest))
}

/// With `hide` on (node type 1 of 0, 1, 2 hidden): the median time of a step on a coarse level, in µs.
fn hide_step_time(input: &GraphInput) -> f64 {
    let typed = GraphInput {
        node_type: Some((0..input.node_count).map(|v| v % 3).collect()),
        ..input.clone()
    };
    let options = LayoutOptions {
        hide: Hide::Types {
            node: Some(1),
            edge: None,
        },
        ..options(Preset::Classic, Dimensions::Two)
    };
    let mut engine: Box<dyn Engine> = kosmeo::create_layout(&typed, &options).unwrap();
    let mut coarse = Vec::new();
    loop {
        let before = engine.progress();
        let clock = Instant::now();
        let done = engine.step(1).done;
        let us = clock.elapsed().as_secs_f64() * 1e6;
        let after = engine.progress();
        if done {
            break;
        }
        // Only steps within one coarse level of the first run: a level change or a new run costs more
        if before.level == after.level && after.level + 1 < after.levels && after.iterations > 0 {
            coarse.push(us);
        }
    }
    median(coarse)
}

fn main() {
    println!(
        "| case | A pairs | A mean L | A change L | A pass | B pairs | B mean L | B change L | B pass |"
    );
    println!("| --- | ---: | ---: | ---: | --- | ---: | ---: | ---: | --- |");
    let cases = [
        (Preset::Classic, Dimensions::Two),
        (Preset::Classic, Dimensions::Three),
        (Preset::Multilevel, Dimensions::Two),
    ];
    for (preset, dimensions) in cases {
        for nodes in [1_000, 9_001] {
            for name in ["gnm", "clustered"] {
                let input = family(name, nodes);
                let options = options(preset, dimensions);
                let a = frames(&input, &options, None);
                let b = frames(&input, &options, Some(frame_units(&input, &options)));
                let (am, ac, _, ap) = summary(&a);
                let (bm, bc, _, bp) = summary(&b);
                let d = if dimensions == Dimensions::Three {
                    "3D"
                } else {
                    "2D"
                };
                println!(
                    "| {} {d} {name} {nodes} | {} | {am:.3} | {ac:.3} | {ap} | {} | {bm:.3} | {bc:.3} | {bp} |",
                    preset.name(),
                    a.len(),
                    b.len()
                );
            }
        }
    }
    println!("\nRestarts (classic 2D), framing B:\n");
    println!("| case | B mean L | largest restart L | inside |");
    println!("| --- | ---: | ---: | --- |");
    for nodes in [50, 100, 150, 200, 250, 300] {
        for name in ["gnm", "clustered"] {
            let input = family(name, nodes);
            let options = options(Preset::Classic, Dimensions::Two);
            let b = frames(&input, &options, Some(frame_units(&input, &options)));
            let (mean, _, restart, _) = summary(&b);
            println!(
                "| {name} {nodes} | {mean:.3} | {restart:.3} | {} |",
                restart <= mean
            );
        }
    }
    println!("\nTime at 9,001 nodes (median µs):\n");
    println!("| case | positions() coarse | positions() finest | hide: coarse step |");
    println!("| --- | ---: | ---: | ---: |");
    for name in ["gnm", "clustered"] {
        let input = family(name, 9_001);
        let (coarse, finest) = positions_time(&input, &options(Preset::Classic, Dimensions::Two));
        let hide = hide_step_time(&input);
        println!("| {name} | {coarse:.1} | {finest:.1} | {hide:.1} |");
    }
}
