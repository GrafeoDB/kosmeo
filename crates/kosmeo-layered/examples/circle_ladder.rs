//! `circle` against Graphviz circo and against a ring in input order (networkx's `circular_layout`), all measured the
//! same way: crossings, node circles that overlap, nodes on edges they aren't an end of, width, height, total edge
//! length and time. circo puts each biconnected block on a circle of its own and joins the circles as a tree; it runs
//! with kosmeo's units (`mindist` the width of a node plus the gap between neighbours, circles of radius 7). The input
//! order ring uses kosmeo's spacing. circo runs up to 1,000 nodes.
//!
//! ```text
//! cargo run --release -p kosmeo-layered --example circle_ladder [-- [--seeds K] SIZES...]
//! ```
//!
//! With `--seeds K`, K graphs per family and size (seeds 5 to 4 + K for gnm, 7 to 6 + K for trees), a row each;
//! then grafeo-ui's clustered graph at 1,000 nodes and 4,000 edges (`largeResult`). `--no-circo` skips circo.

use std::fmt::Write as _;
use std::process::Command;
use std::time::Instant;

use kosmeo_core::budget::Budget;
use kosmeo_core::measure::{crossings, drawn_overlaps};
use kosmeo_core::rng::Rng;
use kosmeo_core::{GraphInput, LayoutOptions, Preset, math};

const LENGTH: f64 = 55.0;
const RADIUS: f64 = 7.0;
/// Between neighbours on the ring, beyond their circles (kosmeo's `NODE_GAP` of L).
const GAP: f64 = 0.5 * LENGTH;
/// The most nodes circo runs on.
const CIRCO_UP_TO: u32 = 1_000;

/// `m` distinct edges between random pairs of `n` nodes.
fn gnm(n: u32, m: usize, seed: u64) -> Vec<[u32; 2]> {
    let mut rng = Rng::new(seed);
    let mut seen = std::collections::HashSet::new();
    let mut edges = Vec::with_capacity(m);
    while edges.len() < m {
        let (a, b) = (rng.below(n as usize), rng.below(n as usize));
        if a != b && seen.insert((a.min(b), a.max(b))) {
            edges.push([
                u32::try_from(a.min(b)).expect("small"),
                u32::try_from(a.max(b)).expect("small"),
            ]);
        }
    }
    edges
}

/// A random recursive tree: node v's parent uniform among 0..v.
fn random_tree(n: u32, seed: u64) -> Vec<[u32; 2]> {
    let mut rng = Rng::new(seed);
    (1..n)
        .map(|v| [u32::try_from(rng.below(v as usize)).expect("below v"), v])
        .collect()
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

/// The nodes around one circle in index order, kosmeo's spacing.
fn input_order(n: u32) -> Vec<[f64; 2]> {
    let arc = 2.0 * RADIUS + GAP;
    let radius = arc * f64::from(n) / std::f64::consts::TAU;
    (0..n)
        .map(|v| {
            let angle = (f64::from(v) + 0.5) * arc / radius;
            [radius * math::cos(angle), radius * math::sin(angle)]
        })
        .collect()
}

/// circo's positions, in points, with kosmeo's units.
fn circo(n: u32, edges: &[[u32; 2]]) -> Option<(Vec<[f64; 2]>, f64)> {
    let mut text = format!(
        "graph {{ mindist={}; node [shape=circle, fixedsize=true, width={}, label=\"\"];\n",
        (2.0 * RADIUS + GAP) / 72.0,
        2.0 * RADIUS / 72.0
    );
    for v in 0..n {
        _ = writeln!(text, "{v};");
    }
    for [a, b] in edges {
        _ = writeln!(text, "{a} -- {b};");
    }
    text.push('}');
    let path = std::env::temp_dir().join(format!("kosmeo-circle-{n}-{}.dot", edges.len()));
    std::fs::write(&path, text).ok()?;
    let clock = Instant::now();
    let out = Command::new("circo")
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

fn row(name: &str, layout: &str, seconds: f64, p: &[[f64; 2]], edges: &[[u32; 2]]) {
    let (crossed, overlaps, hits, width, height, length) = score(p, edges);
    println!(
        "| {name} | {layout} | {seconds:.3} | {crossed} | {overlaps} | {hits} | {width:.0} | {height:.0} | {length:.0} |"
    );
}

fn main() {
    println!(
        "| graph | layout | time s | crossings | overlaps | nodes on edges | width | height | edge length |"
    );
    println!("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let no_circo = args.iter().any(|a| a == "--no-circo");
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
        vec![100, 500, 1_000, 3_000, 10_000]
    } else {
        sizes
    };
    let mut cases: Vec<(String, u32, Vec<[u32; 2]>)> = Vec::new();
    for &n in &sizes {
        for k in 0..seeds {
            let tag = if seeds == 1 {
                String::new()
            } else {
                format!(" s{k}")
            };
            cases.push((
                format!("gnm {n}{tag}"),
                n,
                gnm(n, n as usize * 3 / 2, 5 + k),
            ));
            cases.push((format!("tree {n}{tag}"), n, random_tree(n, 7 + k)));
        }
    }
    if seeds > 1 {
        let clustered = kosmeo_test_graphs::clustered(1_000, 4_000);
        cases.push(("clustered 1000".to_owned(), 1_000, clustered.edges));
    }
    for (name, n, edges) in cases {
        let clock = Instant::now();
        let mut run = kosmeo_layered::create(
            &GraphInput::new(n, edges.clone()),
            &LayoutOptions {
                measures: Some(false),
                ..LayoutOptions::preset(Preset::Circle)
            },
        )
        .expect("circle is built");
        while !run.step(1_000).done {}
        let positions = run.result().positions;
        let seconds = clock.elapsed().as_secs_f64();
        let p: Vec<[f64; 2]> = positions
            .as_chunks::<2>()
            .0
            .iter()
            .map(|q| [f64::from(q[0]), f64::from(q[1])])
            .collect();
        row(&name, "circle", seconds, &p, &edges);
        row(&name, "input order", 0.0, &input_order(n), &edges);
        // circo took about 10 minutes at 1,000 nodes and over 13 at 3,000
        if n > CIRCO_UP_TO || no_circo {
            continue;
        }
        match circo(n, &edges) {
            Some((p, seconds)) => row(&name, "circo", seconds, &p, &edges),
            None => println!("| {name} | circo | - | - | - | - | - | - | - |"),
        }
    }
}
