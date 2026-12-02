//! `radial` and `balloon` against Graphviz twopi on the tree ladder, all measured the same way: crossings, node circles
//! that overlap, nodes on edges they aren't an end of, the drawing's width and height, the total edge length and the
//! time. twopi runs with kosmeo's units: rings L (55) apart, the root named, every node a fixed circle of kosmeo's
//! default radius (7), edges straight.
//!
//! ```text
//! cargo run --release -p kosmeo-layered --example radial_ladder [-- SIZES...]
//! ```

use std::fmt::Write as _;
use std::process::Command;
use std::time::Instant;

use kosmeo_core::budget::Budget;
use kosmeo_core::measure::{crossings, drawn_overlaps};
use kosmeo_core::rng::Rng;
use kosmeo_core::{GraphInput, LayoutOptions, Preset, math};

const LENGTH: f64 = 55.0;
const RADIUS: f64 = 7.0;

fn random_tree(n: u32, seed: u64) -> Vec<[u32; 2]> {
    let mut rng = Rng::new(seed);
    (1..n)
        .map(|v| [u32::try_from(rng.below(v as usize)).expect("below v"), v])
        .collect()
}

fn org_chart() -> (u32, Vec<[u32; 2]>) {
    let mut edges = Vec::new();
    let mut level = vec![0_u32];
    let mut next = 1;
    for fan in [4, 6, 8] {
        let mut below = Vec::new();
        for &boss in &level {
            for _ in 0..fan {
                edges.push([boss, next]);
                below.push(next);
                next += 1;
            }
        }
        level = below;
    }
    (next, edges)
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

/// twopi's positions, in points, with kosmeo's units: rings L apart, the root named.
fn twopi(n: u32, edges: &[[u32; 2]], prism: bool) -> Option<(Vec<[f64; 2]>, f64)> {
    let mut text = format!(
        "digraph {{ root=0; ranksep={}; node [shape=circle, fixedsize=true, width={}, label=\"\"]; edge [arrowhead=none];\n",
        LENGTH / 72.0,
        2.0 * RADIUS / 72.0
    );
    for v in 0..n {
        _ = writeln!(text, "{v};");
    }
    for [a, b] in edges {
        _ = writeln!(text, "{a} -> {b};");
    }
    text.push('}');
    let path = std::env::temp_dir().join(format!("kosmeo-radial-{n}.dot"));
    std::fs::write(&path, text).ok()?;
    let clock = Instant::now();
    let mut command = Command::new("twopi");
    if prism {
        // Overlaps removed afterwards (Graphviz's prism), as kosmeo never draws any
        command.arg("-Goverlap=prism");
    }
    let out = command.arg("-Tplain").arg(&path).output().ok()?;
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
        "| tree | layout | time s | crossings | overlaps | nodes on edges | width | height | edge length |"
    );
    println!("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    let sizes: Vec<u32> = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse().ok())
        .collect();
    let sizes = if sizes.is_empty() {
        vec![100, 1_000, 10_000]
    } else {
        sizes
    };
    let mut cases: Vec<(String, u32, Vec<[u32; 2]>)> = sizes
        .into_iter()
        .map(|n| (format!("random {n}"), n, random_tree(n, 7)))
        .collect();
    let (n, edges) = org_chart();
    cases.push((format!("org chart {n}"), n, edges));
    for (name, n, edges) in cases {
        for preset in [Preset::Radial, Preset::Balloon] {
            let clock = Instant::now();
            let mut run = kosmeo_layered::create(
                &GraphInput::new(n, edges.clone()),
                &LayoutOptions {
                    measures: Some(false),
                    ..LayoutOptions::preset(preset)
                },
            )
            .expect("built");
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
                "| {name} | {} | {seconds:.3} | {crossed} | {overlaps} | {hits} | {width:.0} | {height:.0} | {length:.0} |",
                preset.name()
            );
        }
        for (prism, label) in [(false, "twopi"), (true, "twopi prism")] {
            match twopi(n, &edges, prism) {
                Some((p, seconds)) => {
                    let (crossed, overlaps, hits, width, height, length) = score(&p, &edges);
                    println!(
                        "| {name} | {label} | {seconds:.3} | {crossed} | {overlaps} | {hits} | {width:.0} | {height:.0} | {length:.0} |"
                    );
                }
                None => println!("| {name} | {label} | - | - | - | - | - | - | - |"),
            }
        }
    }
}
