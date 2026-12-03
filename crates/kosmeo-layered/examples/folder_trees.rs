//! Trees with many leaves per node: the folder trees of `lab/data` and random recursive trees, laid out by `tree`
//! (tidy, compact, compact with fan-row leaf stacking, compact with a plain grid of leaves as the reference), dot,
//! `radial` and `balloon`. Each is measured in layout units (node circles of radius 7, L = 55) and as drawn: fitted
//! into a 1280 by 800 frame, nodes as circles of radius 5 px. Columns: crossings, overlaps and nodes on edges in
//! layout units, then the same two as drawn, width, height and aspect in layout units, and time.
//!
//! ```text
//! cargo run --release -p kosmeo-layered --example folder_trees
//! ```

use std::fmt::Write as _;
use std::process::Command;
use std::time::Instant;

use kosmeo_core::budget::Budget;
use kosmeo_core::measure::{crossings, drawn_overlaps};
use kosmeo_core::rng::Rng;
use kosmeo_core::{Graph, GraphInput, LayoutOptions, Preset, TreeStyle};
use kosmeo_layered::trees::stack::Stacking;

const LENGTH: f64 = 55.0;
const RADIUS: f64 = 7.0;
const FRAME: [f64; 2] = [1280.0, 800.0];
const DRAWN_RADIUS: f64 = 5.0;

fn random_tree(n: u32, seed: u64) -> Vec<[u32; 2]> {
    let mut rng = Rng::new(seed);
    (1..n)
        .map(|v| [u32::try_from(rng.below(v as usize)).expect("below v"), v])
        .collect()
}

/// A folder tree from `lab/data`: its node count and edges.
fn folders(name: &str) -> (u32, Vec<[u32; 2]>) {
    let path = format!(
        "{}/../../lab/data/{name}.edges.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).expect("the folder trees are in lab/data");
    let edges: Vec<[u32; 2]> = text
        .lines()
        .filter_map(|line| {
            let mut it = line.split_whitespace().map(|w| w.parse::<u32>().ok());
            Some([it.next()??, it.next()??])
        })
        .collect();
    let n = edges.iter().flatten().max().map_or(0, |&m| m + 1);
    (n, edges)
}

/// dot's positions, in points, with kosmeo's units.
fn dot(n: u32, edges: &[[u32; 2]]) -> Option<(Vec<[f64; 2]>, f64)> {
    let mut text = format!(
        "digraph {{ ranksep={}; nodesep={}; node [shape=circle, fixedsize=true, width={}, label=\"\"]; edge [arrowhead=none];\n",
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
    let path = std::env::temp_dir().join(format!("kosmeo-folders-{n}.dot"));
    std::fs::write(&path, text).ok()?;
    let clock = Instant::now();
    let out = Command::new("dot")
        .arg("-Tplain")
        .arg(&path)
        .output()
        .ok()?;
    if !out.status.success() {
        eprintln!("dot failed: {}", String::from_utf8_lossy(&out.stderr));
        return None;
    }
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
    let crossed = crossings(p, edges, &mut Budget::unlimited()).unwrap_or(0);
    let (overlaps, hits) = drawn_overlaps(p, &vec![RADIUS; p.len()], edges);
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in p {
        for k in 0..2 {
            low[k] = low[k].min(q[k]);
            high[k] = high[k].max(q[k]);
        }
    }
    let (width, height) = (high[0] - low[0], high[1] - low[1]);
    // As drawn: fitted into the frame, the margin a node's radius
    let scale = ((FRAME[0] - 2.0 * DRAWN_RADIUS) / width.max(1e-9))
        .min((FRAME[1] - 2.0 * DRAWN_RADIUS) / height.max(1e-9));
    let drawn: Vec<[f64; 2]> = p
        .iter()
        .map(|q| [(q[0] - low[0]) * scale, (q[1] - low[1]) * scale])
        .collect();
    let (drawn_overlaps_count, drawn_hits) =
        drawn_overlaps(&drawn, &vec![DRAWN_RADIUS; p.len()], edges);
    let mut lengths: Vec<f64> = edges
        .iter()
        .map(|&[a, b]| {
            let (a, b) = (a as usize, b as usize);
            kosmeo_core::math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1]) / LENGTH
        })
        .collect();
    lengths.sort_by(f64::total_cmp);
    let median = lengths.get(lengths.len() / 2).copied().unwrap_or(0.0);
    let longest = lengths.last().copied().unwrap_or(0.0);
    println!(
        "| {name} | {layout} | {crossed} | {overlaps} | {hits} | {drawn_overlaps_count} | {drawn_hits} | {width:.0} | {height:.0} | {:.2} | {median:.2} | {longest:.1} | {seconds:.3} |",
        width / height.max(1e-9)
    );
}

fn main() {
    println!(
        "| tree | layout | crossings | overlaps | nodes on edges | overlaps drawn | nodes on edges drawn | width | height | aspect | median edge L | longest edge L | time s |"
    );
    println!(
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    );
    let mut cases = vec![
        ("folders-grafeo".to_owned(), folders("folders-grafeo")),
        (
            "folders-grafeo-crates".to_owned(),
            folders("folders-grafeo-crates"),
        ),
    ];
    let sizes: Vec<u32> = std::env::var("SIZES").map_or(vec![100, 1_000], |s| {
        s.split(',').filter_map(|w| w.parse().ok()).collect()
    });
    let seeds: u64 = std::env::var("SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    for n in sizes {
        for seed in 7..7 + seeds {
            cases.push((format!("random {n} s{seed}"), (n, random_tree(n, seed))));
        }
    }
    for (name, (n, edges)) in cases {
        let input = GraphInput::new(n, edges.clone());
        let graph = Graph::new(&input);
        let half = vec![RADIUS; n as usize];
        let styled = |style: TreeStyle| LayoutOptions {
            tree_style: style,
            ..LayoutOptions::preset(Preset::Tree)
        };
        for (label, style, stacking) in [
            ("tidy", TreeStyle::Tidy, None),
            ("compact", TreeStyle::Compact, None),
            (
                "compact + fan rows",
                TreeStyle::Compact,
                Some(Stacking::Fan),
            ),
            ("compact + grid", TreeStyle::Compact, Some(Stacking::Grid)),
            ("tidy + fan rows", TreeStyle::Tidy, Some(Stacking::Fan)),
        ] {
            let clock = Instant::now();
            let p = kosmeo_layered::tree_stacked(
                &input,
                &graph,
                &half,
                LENGTH,
                &styled(style),
                stacking,
            );
            row(&name, label, clock.elapsed().as_secs_f64(), &p, &edges);
        }
        // As grafeo-ui draws it: the default `tree` with the 1280 by 800 frame, then with subtree rows
        for (label, rows) in [
            ("tree, frame", kosmeo_core::Switch::Off),
            ("tree, frame + bands auto", kosmeo_core::Switch::Auto),
            ("tree, frame + bands on", kosmeo_core::Switch::On),
        ] {
            let clock = Instant::now();
            #[allow(clippy::cast_possible_truncation, reason = "the frame's size")]
            let frame = [FRAME[0] as f32, FRAME[1] as f32];
            let mut run = kosmeo_layered::create(
                &input,
                &LayoutOptions {
                    measures: Some(false),
                    frame: Some(frame),
                    subtree_rows: rows,
                    ..LayoutOptions::preset(Preset::Tree)
                },
            )
            .expect("built");
            while !run.step(1_000).done {}
            let result = run.result();
            let p: Vec<[f64; 2]> = result
                .positions
                .as_chunks::<2>()
                .0
                .iter()
                .map(|q| [f64::from(q[0]), f64::from(q[1])])
                .collect();
            let label = format!("{label} ({:?})", result.chosen.band_width);
            row(&name, &label, clock.elapsed().as_secs_f64(), &p, &edges);
        }
        let clock = Instant::now();
        let p = kosmeo_layered::radial_stacked(
            &input,
            &graph,
            &half,
            LENGTH,
            &LayoutOptions::preset(Preset::Radial),
            Some(Stacking::Fan),
        );
        row(
            &name,
            "radial + fan rows",
            clock.elapsed().as_secs_f64(),
            &p,
            &edges,
        );
        for preset in [Preset::Radial, Preset::Balloon] {
            let clock = Instant::now();
            let mut run = kosmeo_layered::create(
                &input,
                &LayoutOptions {
                    measures: Some(false),
                    ..LayoutOptions::preset(preset)
                },
            )
            .expect("built");
            while !run.step(1_000).done {}
            let p: Vec<[f64; 2]> = run
                .result()
                .positions
                .as_chunks::<2>()
                .0
                .iter()
                .map(|q| [f64::from(q[0]), f64::from(q[1])])
                .collect();
            row(
                &name,
                preset.name(),
                clock.elapsed().as_secs_f64(),
                &p,
                &edges,
            );
        }
        if let Some((p, seconds)) = dot(n, &edges) {
            row(&name, "dot", seconds, &p, &edges);
        }
    }
}
