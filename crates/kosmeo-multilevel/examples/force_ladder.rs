//! The force presets on the shared ladder (docs/test-graphs.md): for each size, family and preset, the time to done,
//! the time of the result (room, projection and measures), the iterations, and the crossings and overlaps after the
//! projection, as a markdown table. Captions are the lab's: 6 units per character, 12 high; clustered nodes are named
//! "{label} {i}", gnm nodes "{i}".
//!
//! ```text
//! cargo run --release -p kosmeo-multilevel --example force_ladder [-- --only 1000] [--write DIR]
//! ```
//!
//! `--seed S` sets the layouts' seed. `--write DIR` also writes each layout's positions as `{preset}-{family}-{nodes}-{edges}.txt`, `x y` per node.

use std::fmt::Write as _;
use std::time::Instant;

use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::math;
use kosmeo_core::measure::drawn_overlaps;
use kosmeo_core::pairs::Pairs;
use kosmeo_core::project::fit_scale;
use kosmeo_core::{Graph, GraphInput, LayoutOptions, Preset};
use kosmeo_test_graphs::{LABELS, LADDER, clustered, gnm};

#[allow(clippy::cast_precision_loss, reason = "caption widths are short names")]
fn width(name: &str) -> f32 {
    6.0 * name.len() as f32
}

/// The outline as drawn: stress at its best scale (so neither a fit nor an edge length decides it), the aspect (the
/// minor principal axis over the major, 1 for round or square), and the hull fill (the convex hull's area over its box
/// in the principal axes: about 0.79 for a disc, 1 for a filled square).
#[allow(clippy::cast_precision_loss, reason = "node counts are far below 2^52")]
fn outline(p: &[[f64; 2]], graph: &Graph, pairs: &Pairs) -> (f64, f64, f64, f64) {
    // Stress: the sum over pairs of (s d / h - 1)^2, least at s = sum(d / h) / sum(d^2 / h^2)
    let (mut ratio, mut square, mut counted) = (0.0, 0.0, 0.0_f64);
    let mut kept = Vec::new();
    for a in 0..p.len() {
        pairs.each(graph, a, |b, hop| {
            if b > a && hop > 0 && hop < u16::MAX {
                let r = math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1]) / f64::from(hop);
                ratio += r;
                square += r * r;
                counted += 1.0;
                kept.push(r);
            }
        });
    }
    let best = if square > 0.0 { ratio / square } else { 1.0 };
    let stress = kept
        .iter()
        .map(|r| (best * r - 1.0) * (best * r - 1.0))
        .sum::<f64>()
        / counted.max(1.0);
    // Principal axes from the covariance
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
    let aspect = ((half - root).max(0.0) / (half + root).max(f64::MIN_POSITIVE)).sqrt();
    let turn = 0.5 * math::atan2(2.0 * xy, xx - yy);
    let (c, s) = (math::cos(turn), math::sin(turn));
    let mut turned: Vec<[f64; 2]> = p
        .iter()
        .map(|q| {
            let (dx, dy) = (q[0] - mean[0], q[1] - mean[1]);
            [c * dx + s * dy, -s * dx + c * dy]
        })
        .collect();
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in &turned {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    // The convex hull by the monotone chain, then its area by the shoelace
    turned.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let turn_of = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut hull: Vec<[f64; 2]> = Vec::new();
    for pass in [turned.clone(), turned.into_iter().rev().collect()] {
        let start = hull.len();
        for q in pass {
            while hull.len() >= start + 2
                && turn_of(hull[hull.len() - 2], hull[hull.len() - 1], q) <= 0.0
            {
                hull.pop();
            }
            hull.push(q);
        }
        hull.pop();
    }
    let area = hull
        .iter()
        .zip(hull.iter().cycle().skip(1))
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum::<f64>()
        .abs()
        / 2.0;
    let box_area = (hi[0] - lo[0]) * (hi[1] - lo[1]);
    let fill = if box_area > 0.0 { area / box_area } else { 0.0 };
    // Lopsided: how far the box's middle lies from the centroid along the main axis, as a share of the box's length
    // there (0 for a drawing as full at one end as at the other)
    let lopsided = if hi[0] > lo[0] {
        (f64::midpoint(lo[0], hi[0]) / (hi[0] - lo[0])).abs()
    } else {
        0.0
    };
    (stress, aspect, fill, lopsided)
}

/// The median edge length of `p` times `scale`: with a frame, the edges as drawn, in pixels.
fn median_edge(p: &[[f64; 2]], edges: &[[u32; 2]], scale: f64) -> f64 {
    let mut lengths: Vec<f64> = edges
        .iter()
        .map(|&[a, b]| {
            let (a, b) = (a as usize, b as usize);
            scale * math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1])
        })
        .collect();
    if lengths.is_empty() {
        return 0.0;
    }
    lengths.sort_by(f64::total_cmp);
    lengths[lengths.len() / 2]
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
    // `--seed S`: the layouts' seed, to see how much a result moves with it
    let seed: Option<u64> = flag("--seed").and_then(|s| s.parse().ok());
    // `--frame`: as grafeo-ui draws: radius 5 to 14 px by degree, captions up to 1,000 nodes, a 1280 by 800 stage, and
    // the overlaps counted as drawn (exactly, with no budget)
    let frame =
        args.iter()
            .any(|a| a == "--frame")
            .then_some(if args.iter().any(|a| a == "--square") {
                [800.0_f32, 800.0]
            } else {
                [1280.0, 800.0]
            });
    // `--reference DIR` (`.claude/ref`, written by its `ref_ladder.sh`): also measure graph-ui's reference positions
    // (`ref-{family}-{nodes}-{edges}.txt`, `x y` per node) the
    // same way, as drawn
    let reference = flag("--reference");
    // `--reference-seed S`: read the reference run from seed S instead (`ref-{family}-{nodes}-{edges}-s{S}.txt`)
    let reference_seed = flag("--reference-seed").map_or(String::new(), |s| format!("-s{s}"));
    // `--fit-only`: measured as drawn in the frame, but the layout isn't told the frame (a caller that fits it itself)
    let fit_only = args.iter().any(|a| a == "--fit-only");
    // `--no-project`: no projection in the result, to measure the spread alone
    let project = !args.iter().any(|a| a == "--no-project");
    // `--push X`: the frame push capped at X radii (`full` for no cap); without it, no push
    let push_cap: Option<f32> = flag("--push").map(|x| {
        if x == "full" {
            f32::INFINITY
        } else {
            x.parse().unwrap_or(1.0)
        }
    });
    println!(
        "| preset | family | nodes / edges | time to done s | result s | iterations | crossings | overlaps | node-edge | stress | aspect | hull fill | lopsided | median edge |"
    );
    println!(
        "| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    );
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
            let plain = GraphInput::new(nodes, list);
            let degree = Graph::new(&plain);
            let pairs = Pairs::of(&degree);
            #[allow(clippy::cast_precision_loss, reason = "degrees are small")]
            let size = (0..nodes as usize)
                .map(|v| 5.0 + degree.degree(v).min(9) as f32)
                .collect();
            let input = match frame {
                Some(_) => GraphInput {
                    caption: (nodes <= 1_000).then(|| widths.iter().map(|&w| [w, 14.0]).collect()),
                    size: Some(size),
                    ..plain
                },
                None => GraphInput {
                    caption: Some(widths.iter().map(|&w| [w, 12.0]).collect()),
                    ..plain
                },
            };
            // Overlaps counted between node circles, as grafeo-ui counts them
            let graph = Graph::new(&input);
            let boxes = Boxes {
                caption: vec![[0.0; 2]; nodes as usize],
                ..Boxes::new(&input, &kosmeo_core::options::Tuning::DEFAULT)
            };
            if let (Some(dir), Some(frame)) = (reference, frame)
                && let Ok(text) = std::fs::read_to_string(format!(
                    "{dir}/ref-{family}-{nodes}-{edges}{reference_seed}.txt"
                ))
            {
                let p: Vec<[f64; 2]> = text
                    .lines()
                    .map(|line| {
                        let mut xy = line
                            .split_whitespace()
                            .map(|v| v.parse::<f64>().unwrap_or(0.0));
                        [xy.next().unwrap_or(0.0), xy.next().unwrap_or(0.0)]
                    })
                    .collect();
                let scale = fit_scale(&p, frame.map(f64::from));
                let drawn: Vec<[f64; 2]> = p.iter().map(|q| [q[0] * scale, q[1] * scale]).collect();
                // As drawn: node circles, strict, as grafeo-ui counts them
                let (clashes, hits) = drawn_overlaps(&drawn, &boxes.radius, &graph.edges());
                let crossings = kosmeo_core::measure::crossings(
                    &drawn,
                    &graph.edges(),
                    &mut Budget::unlimited(),
                )
                .unwrap_or(0);
                let (stress, aspect, fill, lopsided) = outline(&drawn, &degree, &pairs);
                println!(
                    "| reference | {family} | {nodes} / {edges} | 3.00 cap | - | - | {crossings} | {clashes} | {hits} | {stress:.3} | {aspect:.2} | {fill:.2} | {lopsided:.3} | {:.1} |",
                    median_edge(&drawn, &graph.edges(), 1.0)
                );
            }
            for preset in [Preset::Classic, Preset::Multilevel] {
                let clock = Instant::now();
                let options = LayoutOptions {
                    frame: frame.filter(|_| !fit_only),
                    project,
                    push_cap,
                    ..LayoutOptions::preset(preset)
                };
                let options = LayoutOptions {
                    seed: seed.unwrap_or(options.seed),
                    ..options
                };
                let mut run =
                    kosmeo_multilevel::create(&input, &options).expect("the ladder lays out");
                let mut iterations = 0;
                // One node update per call runs exactly one iteration
                while !run.step(1).done {
                    iterations += 1;
                }
                let seconds = clock.elapsed().as_secs_f64();
                let clock = Instant::now();
                let result = run.result();
                let finish = clock.elapsed().as_secs_f64();
                let m = &result.measures;
                let raw: Vec<[f64; 2]> = result
                    .positions
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|xy| [f64::from(xy[0]), f64::from(xy[1])])
                    .collect();
                let (stress, aspect, fill, lopsided) = outline(&raw, &degree, &pairs);
                let median = median_edge(
                    &raw,
                    &graph.edges(),
                    frame.map_or(1.0, |frame| fit_scale(&raw, frame.map(f64::from))),
                );
                let (crossings, overlaps, node_edge) = match frame {
                    Some(frame) => {
                        let p = &raw;
                        let scale = fit_scale(p, frame.map(f64::from));
                        let drawn: Vec<[f64; 2]> =
                            p.iter().map(|q| [q[0] * scale, q[1] * scale]).collect();
                        let (clashes, hits) = drawn_overlaps(&drawn, &boxes.radius, &graph.edges());
                        // Counted here, exactly: with a frame, result() skips its measures
                        let crossings = kosmeo_core::measure::crossings(
                            &drawn,
                            &graph.edges(),
                            &mut Budget::unlimited(),
                        )
                        .unwrap_or(0);
                        (crossings, clashes, hits)
                    }
                    None => (m.crossings, m.node_overlaps, m.node_edge),
                };
                println!(
                    "| {} | {family} | {nodes} / {edges} | {seconds:.2} | {finish:.2} | {} | {} | {} | {} | {stress:.3} | {aspect:.2} | {fill:.2} | {lopsided:.3} | {median:.1} |",
                    preset.name(),
                    iterations + 1,
                    crossings,
                    overlaps,
                    node_edge
                );
                if let Some(dir) = write {
                    let mut text = String::new();
                    for xy in result.positions.as_chunks::<2>().0 {
                        _ = writeln!(text, "{} {}", xy[0], xy[1]);
                    }
                    std::fs::write(
                        format!("{dir}/{}-{family}-{nodes}-{edges}.txt", preset.name()),
                        text,
                    )
                    .expect("the --write directory exists");
                }
            }
        }
    }
}
