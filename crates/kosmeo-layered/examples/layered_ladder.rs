//! `layered` against Graphviz dot on random DAGs (edges from a lower to a higher index, 1.5 per node), both measured
//! the same way: crossings, node circles that overlap, nodes on edges they aren't an end of, width, height, total edge
//! length and time. dot runs with kosmeo's units: rows L (55) apart centre to centre, half L between circles in a row,
//! circles of radius 7, straight edges (`splines=line`), so a long edge is drawn as kosmeo draws it.
//!
//! ```text
//! cargo run --release -p kosmeo-layered --example layered_ladder [-- [--seeds K] SIZES...]
//! ```
//!
//! With `--seeds K`, K DAGs per size (seeds 5 to 4 + K), a row each.

use std::fmt::Write as _;
use std::process::Command;
use std::time::Instant;

use kosmeo_core::budget::Budget;
use kosmeo_core::measure::{crossings, drawn_overlaps};
use kosmeo_core::rng::Rng;
use kosmeo_core::{GraphInput, LayoutOptions, Preset, math};

const LENGTH: f64 = 55.0;
const RADIUS: f64 = 7.0;

fn random_dag(n: u32, seed: u64) -> Vec<[u32; 2]> {
    let mut rng = Rng::new(seed);
    let m = n as usize * 3 / 2;
    let mut edges = Vec::with_capacity(m);
    while edges.len() < m {
        let (a, b) = (rng.below(n as usize), rng.below(n as usize));
        if a != b {
            edges.push([
                u32::try_from(a.min(b)).expect("small"),
                u32::try_from(a.max(b)).expect("small"),
            ]);
        }
    }
    edges
}

/// Crossings, overlaps, nodes on edges, width, height, total edge length.
fn score(p: &[[f64; 2]], edges: &[[u32; 2]]) -> (u32, u32, u32, f64, f64, f64) {
    let radius = vec![RADIUS; p.len()];
    let (overlaps, hits) = drawn_overlaps(p, &radius, edges);
    let crossed = crossings(p, edges, &mut Budget::unlimited()).unwrap_or(0);
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in p {
        for k in 0..2 {
            low[k] = low[k].min(q[k]);
            high[k] = high[k].max(q[k]);
        }
    }
    let total = edges
        .iter()
        .map(|&[a, b]| {
            let (a, b) = (a as usize, b as usize);
            math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1])
        })
        .sum();
    (
        crossed,
        overlaps,
        hits,
        high[0] - low[0],
        high[1] - low[1],
        total,
    )
}

/// dot's positions, in points, with kosmeo's units.
fn dot(n: u32, edges: &[[u32; 2]]) -> Option<(Vec<[f64; 2]>, f64)> {
    let mut text = format!(
        "digraph {{ splines=line; ranksep={}; nodesep={}; node [shape=circle, fixedsize=true, width={}, label=\"\"]; edge [arrowhead=none];\n",
        (LENGTH - 2.0 * RADIUS) / 72.0,
        0.5 * LENGTH / 72.0,
        2.0 * RADIUS / 72.0
    );
    for v in 0..n {
        _ = writeln!(text, "{v};");
    }
    for [a, b] in edges {
        _ = writeln!(text, "{a} -> {b};");
    }
    text.push('}');
    let path = std::env::temp_dir().join(format!("kosmeo-layered-{n}.dot"));
    std::fs::write(&path, text).ok()?;
    let clock = Instant::now();
    let out = Command::new("dot")
        .arg("-Tplain")
        .arg(&path)
        .output()
        .ok()?;
    let seconds = clock.elapsed().as_secs_f64();
    let mut p = vec![[0.0; 2]; n as usize];
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.first() == Some(&"node") {
            let v: usize = words[1].parse().ok()?;
            p[v] = [
                words[2].parse::<f64>().ok()? * 72.0,
                words[3].parse::<f64>().ok()? * 72.0,
            ];
        }
    }
    Some((p, seconds))
}

fn main() {
    println!(
        "| graph | layout | time s | crossings | overlaps | nodes on edges | width | height | edge length |"
    );
    println!("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seeds = args
        .iter()
        .position(|a| a == "--seeds")
        .and_then(|i| args.get(i + 1))
        .and_then(|k| k.parse::<u64>().ok())
        .unwrap_or(1);
    let sizes: Vec<u32> = args
        .iter()
        .enumerate()
        .filter(|&(i, _)| i == 0 || args[i - 1] != "--seeds")
        .filter_map(|(_, a)| a.parse().ok())
        .collect();
    let sizes = if sizes.is_empty() {
        vec![100, 500, 1_000, 3_000]
    } else {
        sizes
    };
    for (n, seed) in sizes
        .into_iter()
        .flat_map(|n| (5..5 + seeds).map(move |s| (n, s)))
    {
        let edges = random_dag(n, seed);
        let name = if seeds == 1 {
            format!("dag {n}")
        } else {
            format!("dag {n} s{seed}")
        };
        let clock = Instant::now();
        let mut run = kosmeo_layered::create(
            &GraphInput::new(n, edges.clone()),
            &LayoutOptions {
                measures: Some(false),
                ..LayoutOptions::preset(Preset::Layered)
            },
        )
        .expect("layered is built");
        while !run.step(1_000).done {}
        let positions = run.result().positions;
        let seconds = clock.elapsed().as_secs_f64();
        let p: Vec<[f64; 2]> = positions
            .as_chunks::<2>()
            .0
            .iter()
            .map(|q| [f64::from(q[0]), f64::from(q[1])])
            .collect();
        let (crossed, overlaps, hits, width, height, length) = score(&p, &edges);
        println!(
            "| {name} | layered | {seconds:.3} | {crossed} | {overlaps} | {hits} | {width:.0} | {height:.0} | {length:.0} |"
        );
        match dot(n, &edges) {
            Some((p, seconds)) => {
                let (crossed, overlaps, hits, width, height, length) = score(&p, &edges);
                println!(
                    "| {name} | dot | {seconds:.3} | {crossed} | {overlaps} | {hits} | {width:.0} | {height:.0} | {length:.0} |"
                );
            }
            None => println!("| {name} | dot | - | - | - | - | - | - | - |"),
        }
    }
}
