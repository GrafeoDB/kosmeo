//! The FA2 gate for `classic`'s ForceAtlas2 options: each option at its default and at one or two other values, on
//! the shared ladder's 1,000 / 4,000 and 9,001 / 36,004 graphs (docs/test-graphs.md), both families, 5 seeds, drawn
//! as graph-ui draws them: radius min(14, 5 + 1.5 sqrt(degree)) px, no captions, fitted to a 1440 by 900 stage. Each
//! measure is the median over the seeds, defined as graph-ui's ladder (tests/e2e/ladder.spec.ts) defines it:
//! crossings (proper, edges sharing a node aside), overlaps (circles closer than their radii summed) and hits (an
//! edge closer to another node's centre than its radius) as drawn; stress from 32 pivots at its best scale; aspect,
//! the minor principal spread over the major. Time is native, create to `result()`.
//!
//! ```text
//! cargo run --release -p kosmeo-multilevel --example fa2_options [-- --fa2 FILE] [--seeds 5] [--only 1000]
//! ```
//!
//! `--fa2 FILE` adds graph-ui's ForceAtlas2 medians from its `ladder-fa2-reference.json` above each block; rows from
//! 5,000 nodes up ran to FA2's 3 s cap.

use std::time::Instant;

use kosmeo_core::budget::Budget;
use kosmeo_core::measure::{crossings, drawn_overlaps};
use kosmeo_core::project::fit_scale;
use kosmeo_core::{Graph, GraphInput, Hubs, LayoutOptions, Preset, math};
use kosmeo_test_graphs::{clustered, gnm};

const FRAME: [f32; 2] = [1440.0, 900.0];

/// graph-ui's stress: 32 pivots spread over the node order, each against every node it reaches, at the best scale.
fn stress(p: &[[f64; 2]], graph: &Graph) -> f64 {
    let count = p.len();
    // graph-ui's sums: A of d / h, B of d² / h², C of the pairs
    let (mut sum_a, mut sum_b, mut pairs) = (0.0, 0.0, 0.0);
    let pivots = count.min(32);
    for k in 0..pivots {
        let pivot = k * count / pivots;
        let mut hops = vec![u32::MAX; count];
        hops[pivot] = 0;
        let mut queue = vec![pivot];
        let mut next = 0;
        while next < queue.len() {
            let at = queue[next];
            next += 1;
            for &u in graph.neighbours(at) {
                if hops[u as usize] == u32::MAX {
                    hops[u as usize] = hops[at] + 1;
                    queue.push(u as usize);
                }
            }
        }
        for j in (0..count).filter(|&j| hops[j] > 0 && hops[j] < u32::MAX) {
            let apart = math::hypot(p[j][0] - p[pivot][0], p[j][1] - p[pivot][1]);
            let ratio = apart / f64::from(hops[j]);
            sum_a += ratio;
            sum_b += ratio * ratio;
            pairs += 1.0;
        }
    }
    if sum_b > 0.0 && pairs > 0.0 {
        1.0 - sum_a * sum_a / (sum_b * pairs)
    } else {
        0.0
    }
}

/// graph-ui's aspect: the square root of the covariance's smaller eigenvalue over its larger.
fn aspect(p: &[[f64; 2]]) -> f64 {
    let n = p.len() as f64;
    let mean = [
        p.iter().map(|q| q[0]).sum::<f64>() / n,
        p.iter().map(|q| q[1]).sum::<f64>() / n,
    ];
    let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
    for q in p {
        let (dx, dy) = (q[0] - mean[0], q[1] - mean[1]);
        xx += dx * dx;
        yy += dy * dy;
        xy += dx * dy;
    }
    let half = f64::midpoint(xx, yy);
    let root = math::hypot(f64::midpoint(xx, -yy), xy);
    ((half - root).max(0.0) / (half + root).max(f64::MIN_POSITIVE)).sqrt()
}

/// `n` with a comma between each group of three digits, as graph-ui's rows name the sizes.
fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let half = values.len() / 2;
    if values.len().is_multiple_of(2) {
        f64::midpoint(values[half - 1], values[half])
    } else {
        values[half]
    }
}

/// graph-ui's ForceAtlas2 medians for `family` at `size` ("1,000 / 4,000"): crossings, overlaps, hits, stress,
/// aspect and ms, read from its reference file without a JSON library (the file is flat and machine-written).
fn reference(text: &str, family: &str, size: &str) -> Option<[f64; 6]> {
    let row = text.split("\"family\"").skip(1).find(|row| {
        row.contains(&format!("\"{family}\"")) && row.contains(&format!("\"size\": \"{size}\""))
    })?;
    let read = |field: &str| -> Option<f64> {
        let at = row.find(&format!("\"{field}\""))?;
        let rest = &row[at..];
        let start = rest.find("\"median\":")? + "\"median\":".len();
        rest[start..]
            .trim_start()
            .split([',', '\n', '}'])
            .next()?
            .trim()
            .parse()
            .ok()
    };
    Some([
        read("crossings")?,
        read("overlaps")?,
        read("hits")?,
        read("stress")?,
        read("aspect")?,
        read("ms")?,
    ])
}

/// One option row: its name, how it changes the options, and whether the graph carries weights.
type Row = (&'static str, fn(&mut LayoutOptions), bool);

fn rows() -> Vec<Row> {
    vec![
        ("default", |_| {}, false),
        ("weights (influence 1)", |_| {}, true),
        (
            "weights, edgeWeightInfluence 2",
            |o| o.atlas.edge_weight_influence = 2.0,
            true,
        ),
        ("hubs outside", |o| o.atlas.hubs = Hubs::Outside, false),
        ("hubs centre", |o| o.atlas.hubs = Hubs::Centre, false),
        (
            "clusterSeparation 0.5",
            |o| o.atlas.cluster_separation = 0.5,
            false,
        ),
        (
            "clusterSeparation 1",
            |o| o.atlas.cluster_separation = 1.0,
            false,
        ),
        ("gravity 1", |o| o.atlas.gravity = Some(1.0), false),
        ("gravity 0.005", |o| o.atlas.gravity = Some(0.005), false),
        (
            "strongGravity false",
            |o| o.atlas.strong_gravity = false,
            false,
        ),
        (
            "packComponents false",
            |o| o.atlas.pack_components = false,
            false,
        ),
        ("packGap 3", |o| o.atlas.pack_gap = 3.0, false),
        ("theta 0.5", |o| o.atlas.theta = 0.5, false),
        ("theta 1.2", |o| o.atlas.theta = 1.2, false),
        ("pushCap 0.5", |o| o.push_cap = Some(0.5), false),
    ]
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
    };
    let seeds: u64 = flag("--seeds").map_or(5, |s| {
        s.parse()
            .ok()
            .filter(|&s| s > 0)
            .expect("--seeds takes a count above 0")
    });
    let only: Option<u32> = flag("--only").map(|n| {
        n.parse()
            .ok()
            .filter(|n| [1_000, 9_001].contains(n))
            .expect("--only takes 1000 or 9001")
    });
    let fa2 = flag("--fa2").and_then(|path| std::fs::read_to_string(path).ok());
    println!(
        "| row | family | nodes / edges | crossings | overlaps | hits | stress | aspect | time s |"
    );
    println!("| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |");
    for (nodes, edges) in [(1_000_u32, 4_000_u32), (9_001, 36_004)] {
        if only.is_some_and(|n| n != nodes) {
            continue;
        }
        let graph = clustered(nodes, edges);
        let labels = graph.labels.clone();
        let families = [("gnm", gnm(nodes, edges)), ("clustered", graph.edges)];
        for (family, list) in families {
            // Weights: on clustered 3 inside a label and 1 across, on gnm 1, 2 or 3 by edge index
            let weight: Vec<f32> = list
                .iter()
                .enumerate()
                .map(|(e, &[a, b])| match family {
                    "clustered" if labels[a as usize] == labels[b as usize] => 3.0,
                    "clustered" => 1.0,
                    _ => 1.0 + (e % 3) as f32,
                })
                .collect();
            let plain = GraphInput::new(nodes, list);
            let adjacency = Graph::new(&plain);
            let radius: Vec<f64> = (0..nodes as usize)
                .map(|v| (5.0 + 1.5 * (adjacency.degree(v) as f64).sqrt()).min(14.0))
                .collect();
            #[allow(clippy::cast_possible_truncation, reason = "radii of a few pixels")]
            let size: Vec<f32> = radius.iter().map(|&r| r as f32).collect();
            let size_label = format!("{} / {}", thousands(nodes), thousands(edges));
            if let Some(m) = fa2
                .as_deref()
                .and_then(|text| reference(text, family, &size_label))
            {
                let note = if nodes >= 5_000 {
                    " (FA2 cap-bound)"
                } else {
                    ""
                };
                println!(
                    "| FA2 3 s{note} | {family} | {size_label} | {:.0} | {:.0} | {:.0} | {:.3} | {:.2} | {:.2} browser |",
                    m[0],
                    m[1],
                    m[2],
                    m[3],
                    m[4],
                    m[5] / 1000.0
                );
            }
            let edge_list = adjacency.edges();
            for (name, set, weighted) in rows() {
                let input = GraphInput {
                    size: Some(size.clone()),
                    weight: weighted.then(|| weight.clone()),
                    ..plain.clone()
                };
                let mut found: [Vec<f64>; 6] = Default::default();
                for seed in 0..seeds {
                    let mut options = LayoutOptions {
                        frame: Some(FRAME),
                        seed,
                        ..LayoutOptions::preset(Preset::Classic)
                    };
                    set(&mut options);
                    let clock = Instant::now();
                    let mut run =
                        kosmeo_multilevel::create(&input, &options).expect("the ladder lays out");
                    while !run.step(1).done {}
                    let result = run.result();
                    let seconds = clock.elapsed().as_secs_f64();
                    let raw: Vec<[f64; 2]> = result
                        .positions
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|xy| [f64::from(xy[0]), f64::from(xy[1])])
                        .collect();
                    let scale = fit_scale(&raw, FRAME.map(f64::from));
                    let drawn: Vec<[f64; 2]> =
                        raw.iter().map(|q| [q[0] * scale, q[1] * scale]).collect();
                    let (overlaps, hits) = drawn_overlaps(&drawn, &radius, &edge_list);
                    let crossed =
                        crossings(&drawn, &edge_list, &mut Budget::unlimited()).unwrap_or(0);
                    for (k, value) in [
                        f64::from(crossed),
                        f64::from(overlaps),
                        f64::from(hits),
                        stress(&raw, &adjacency),
                        aspect(&raw),
                        seconds,
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        found[k].push(value);
                    }
                }
                let [crossed, overlaps, hits, stress, aspect, seconds] = found.map(median);
                println!(
                    "| {name} | {family} | {size_label} | {crossed:.0} | {overlaps:.0} | {hits:.0} | {stress:.3} | {aspect:.2} | {seconds:.2} |"
                );
            }
        }
    }
}
