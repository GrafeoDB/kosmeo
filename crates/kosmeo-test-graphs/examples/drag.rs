//! A live drag on the shared ladder (docs/test-graphs.md), 1,000 and 9,001 nodes, both families, 5 seeds, `classic`
//! with the auto budget. The dragged node is the lowest-index node of median degree (`median`), and in a second row the
//! highest degree (`top`). The path is 30 `drag()` calls 0.1 L apart along x (3 L in all, L the drawn mean edge
//! length), one `step(1)` after each, then `release` and steps to done. Each table cell is the median over the seeds
//! (the largest for the "must be 0" columns).
//!
//! - After done (S1): the nodes within 3 and 2 hops, the largest move of a node past 3 hops in any frame and the result
//!   (exact, must be 0), the median move in L of the nodes 1 to 3 hops away, the held node's largest error in a frame
//!   (must be 0), `step(1)` while dragging over a plain finest step, the first drag (the re-base) in ms, and the
//!   iterations to settle after release.
//! - While running (S2), from the first finest iteration (and on 9,001 nodes also from the middle level): the median
//!   move over the drag of the nodes past 3 hops, against the same run without the drag, the median move of the nodes
//!   1 to 3 hops away, the held node's largest error, the step ratio over the run without the drag at the same
//!   iterations, and the crossings at done against no drag.
//!
//! ```text
//! cargo run --release -p kosmeo-test-graphs --example drag
//! ```
//!
//! The clock is the example's: the engine reads none.

use std::collections::VecDeque;
use std::time::Instant;

use kosmeo::{Engine, GraphInput, LayoutOptions, Preset};
use kosmeo_core::math;
use kosmeo_test_graphs::{LABELS, clustered, gnm};

const SEEDS: u64 = 5;
const PATH: u32 = 30;
const HOPS: u32 = 3;

#[allow(clippy::cast_precision_loss, reason = "caption widths are short names")]
fn width(name: &str) -> f32 {
    6.0 * name.len() as f32
}

fn hops_from(n: usize, edges: &[[u32; 2]], source: u32) -> Vec<u32> {
    let mut near = vec![Vec::new(); n];
    for &[a, b] in edges {
        near[a as usize].push(b);
        near[b as usize].push(a);
    }
    let mut hops = vec![u32::MAX; n];
    hops[source as usize] = 0;
    let mut queue = VecDeque::from([source]);
    while let Some(v) = queue.pop_front() {
        for &u in &near[v as usize] {
            if hops[u as usize] == u32::MAX {
                hops[u as usize] = hops[v as usize] + 1;
                queue.push_back(u);
            }
        }
    }
    hops
}

fn moved(a: &[f32], b: &[f32], v: usize) -> f64 {
    let d = |i: usize| f64::from(a[i]) - f64::from(b[i]);
    math::hypot(d(2 * v), d(2 * v + 1))
}

fn mean_edge(p: &[f32], edges: &[[u32; 2]]) -> f64 {
    let total: f64 = edges
        .iter()
        .map(|&[a, b]| {
            let d = |i: usize| f64::from(p[2 * a as usize + i]) - f64::from(p[2 * b as usize + i]);
            math::hypot(d(0), d(1))
        })
        .sum();
    #[allow(clippy::cast_precision_loss, reason = "edge counts are small")]
    let count = edges.len() as f64;
    total / count
}

fn median(mut values: Vec<f64>) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn largest(values: &[f64]) -> f64 {
    values.iter().copied().fold(0.0, f64::max)
}

/// The largest move of a node in `nodes` from `base`, exact: 0 only when every bit matches.
fn far_move(frame: &[f32], base: &[f32], nodes: &[usize]) -> f64 {
    nodes
        .iter()
        .map(|&v| {
            let same = frame[2 * v].to_bits() == base[2 * v].to_bits()
                && frame[2 * v + 1].to_bits() == base[2 * v + 1].to_bits();
            if same {
                0.0
            } else {
                moved(frame, base, v).max(f64::MIN_POSITIVE)
            }
        })
        .fold(0.0, f64::max)
}

fn held_error(frame: &[f32], node: usize, target: [f32; 2]) -> f64 {
    let d = |i: usize| f64::from(frame[2 * node + i]) - f64::from(target[i]);
    math::hypot(d(0), d(1))
}

fn seconds(clock: Instant) -> f64 {
    clock.elapsed().as_secs_f64()
}

fn create(input: &GraphInput, seed: u64) -> Box<dyn Engine> {
    let options = LayoutOptions {
        seed,
        ..LayoutOptions::preset(Preset::Classic)
    };
    kosmeo::create_layout(input, &options).expect("the ladder lays out")
}

/// S1 for one seed: [within 3, within 2, far max, follow median, held max, step ratio, re-base ms, settle].
fn after_done(input: &GraphInput, seed: u64, node: u32, hops: &[u32]) -> [f64; 8] {
    let edges = &input.edges;
    let v = node as usize;
    let mut engine = create(input, seed);
    let mut plain = Vec::new();
    loop {
        let clock = Instant::now();
        let done = engine.step(1).done;
        plain.push(seconds(clock));
        if done {
            break;
        }
    }
    let base = engine.result().positions;
    let unit = mean_edge(&base, edges);
    let far: Vec<usize> = (0..hops.len()).filter(|&u| hops[u] > HOPS).collect();
    let ring: Vec<usize> = (0..hops.len())
        .filter(|&u| (1..=HOPS).contains(&hops[u]))
        .collect();
    let (mut far_max, mut held_max, mut rebase) =
        (far_move(engine.positions(), &base, &far), 0.0_f64, 0.0);
    let mut dragging = Vec::new();
    for i in 1..=PATH {
        #[allow(clippy::cast_possible_truncation, reason = "graph coordinates are f32")]
        let target = [
            (f64::from(base[2 * v]) + 0.1 * unit * f64::from(i)) as f32,
            base[2 * v + 1],
        ];
        let clock = Instant::now();
        engine
            .drag(node, target[0], target[1])
            .expect("classic drags");
        if i == 1 {
            rebase = seconds(clock) * 1e3;
        }
        let clock = Instant::now();
        engine.step(1);
        dragging.push(seconds(clock));
        far_max = far_max.max(far_move(engine.positions(), &base, &far));
        held_max = held_max.max(held_error(engine.positions(), v, target));
    }
    engine.release(node, false).expect("classic releases");
    let mut settle = 0_u32;
    while !engine.step(1).done {
        settle += 1;
        far_max = far_max.max(far_move(engine.positions(), &base, &far));
    }
    let result = engine.result().positions;
    far_max = far_max.max(far_move(&result, &base, &far));
    let follow = median(
        ring.iter()
            .map(|&u| moved(&result, &base, u) / unit)
            .collect(),
    );
    let plain_step = median(plain[plain.len().saturating_sub(PATH as usize)..].to_vec());
    let within = |k: u32| {
        f64::from(u32::try_from(hops.iter().filter(|&&h| h <= k).count()).unwrap_or(u32::MAX))
    };
    [
        within(HOPS),
        within(2),
        far_max,
        follow,
        held_max,
        median(dragging) / plain_step,
        rebase,
        f64::from(settle),
    ]
}

/// S2 for one seed from the first iteration on `level`: [far median with drag, without, follow median, held max,
/// step ratio, crossings with drag, without].
fn running(input: &GraphInput, seed: u64, node: u32, hops: &[u32], middle: bool) -> [f64; 7] {
    let edges = &input.edges;
    let v = node as usize;
    let (mut held, mut free) = (create(input, seed), create(input, seed));
    let at = |p: kosmeo::Progress| if middle { p.levels / 2 } else { p.levels - 1 };
    while held.progress().level < at(held.progress()) {
        held.step(1);
        free.step(1);
    }
    let start = held.positions().to_vec();
    let unit = mean_edge(&start, edges);
    let (mut held_max, mut steps, mut plain) = (0.0_f64, Vec::new(), Vec::new());
    for i in 1..=PATH {
        #[allow(clippy::cast_possible_truncation, reason = "graph coordinates are f32")]
        let target = [
            (f64::from(start[2 * v]) + 0.1 * unit * f64::from(i)) as f32,
            start[2 * v + 1],
        ];
        held.drag(node, target[0], target[1])
            .expect("classic drags");
        let clock = Instant::now();
        held.step(1);
        steps.push(seconds(clock));
        let clock = Instant::now();
        free.step(1);
        plain.push(seconds(clock));
        held_max = held_max.max(held_error(held.positions(), v, target));
    }
    let far = |frame: &[f32], from: &[f32]| {
        median(
            (0..hops.len())
                .filter(|&u| hops[u] > HOPS)
                .map(|u| moved(frame, from, u) / unit)
                .collect(),
        )
    };
    // the free run's frame at the drag's start is the held run's: the same seed and steps
    let far_held = far(held.positions(), &start);
    let far_free = far(free.positions(), &start);
    let follow = median(
        (0..hops.len())
            .filter(|&u| (1..=HOPS).contains(&hops[u]))
            .map(|u| moved(held.positions(), &start, u) / unit)
            .collect(),
    );
    held.release(node, false).expect("classic releases");
    while !held.step(64).done {}
    while !free.step(64).done {}
    let crossings = |e: &dyn Engine| f64::from(e.result().measures.crossings);
    [
        far_held,
        far_free,
        follow,
        held_max,
        median(steps) / median(plain),
        crossings(held.as_ref()),
        crossings(free.as_ref()),
    ]
}

fn column<const K: usize>(rows: &[[f64; K]], k: usize) -> Vec<f64> {
    rows.iter().map(|r| r[k]).collect()
}

fn main() {
    println!("S1, after done (median over seeds; far and held are the largest):\n");
    println!(
        "| graph | node | within 3 / 2 | far max | follow L | held max | step ratio | re-base ms | settle |"
    );
    println!("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    let mut s2 = Vec::new();
    for (nodes, edges) in [(1_000, 4_000), (9_001, 36_004)] {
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
            let input = GraphInput {
                caption: Some(widths.iter().map(|&w| [w, 12.0]).collect()),
                ..GraphInput::new(nodes, list)
            };
            let n = nodes as usize;
            let mut degree = vec![0_u32; n];
            for &[a, b] in &input.edges {
                degree[a as usize] += 1;
                degree[b as usize] += 1;
            }
            let mut sorted = degree.clone();
            sorted.sort_unstable();
            let mid = sorted[n / 2];
            let top = *sorted.last().expect("the graph has nodes");
            let pick = |d: u32| {
                (0..nodes)
                    .find(|&v| degree[v as usize] == d)
                    .expect("a node has it")
            };
            for (name, node) in [("median", pick(mid)), ("top", pick(top))] {
                let hops = hops_from(n, &input.edges, node);
                let rows: Vec<[f64; 8]> = (1..=SEEDS)
                    .map(|seed| after_done(&input, seed, node, &hops))
                    .collect();
                let m = |k: usize| median(column(&rows, k));
                println!(
                    "| {family} {nodes} | {name} {node} (degree {}) | {:.0} / {:.0} | {:.3} | {:.2} | {:.3} | {:.2} | {:.1} | {:.0} |",
                    degree[node as usize],
                    m(0),
                    m(1),
                    largest(&column(&rows, 2)),
                    m(3),
                    largest(&column(&rows, 4)),
                    m(5),
                    m(6),
                    m(7)
                );
                let levels: &[bool] = if nodes > 1_000 {
                    &[false, true]
                } else {
                    &[false]
                };
                for &middle in levels {
                    let rows: Vec<[f64; 7]> = (1..=SEEDS)
                        .map(|seed| running(&input, seed, node, &hops, middle))
                        .collect();
                    let m = |k: usize| median(column(&rows, k));
                    s2.push(format!(
                        "| {family} {nodes} | {name} {node} | {} | {:.3} / {:.3} | {:.2} | {:.3} | {:.2} | {:.0} / {:.0} |",
                        if middle { "middle" } else { "finest" },
                        m(0),
                        m(1),
                        m(2),
                        largest(&column(&rows, 3)),
                        m(4),
                        m(5),
                        m(6)
                    ));
                }
            }
        }
    }
    println!("\nS2, running (median over seeds; held is the largest):\n");
    println!(
        "| graph | node | from | far move L, drag / none | follow L | held max | step ratio | crossings, drag / none |"
    );
    println!("| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |");
    for row in s2 {
        println!("{row}");
    }
}
