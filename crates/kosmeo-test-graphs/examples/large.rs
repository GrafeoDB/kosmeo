//! One large graph under one preset: its time by phase and what an eye sees, counted here rather than read from the
//! result, whose crossings are an estimate at these sizes. One run per process, so its peak memory is the run's.
//!
//! ```text
//! cargo run --release -p kosmeo-test-graphs --example large -- GRAPH NODES PRESET [--3d] [--clear] [--lengths] [--time]
//! ```
//!
//! `GRAPH` is `gnm`, `clustered` (4 edges per node), `tree`, `grid`, `communities` or `path`;
//! `--clear` turns `clear_overlaps` on, `--lengths` gives the edges lengths of 1 to 4, and `--time` leaves the counts out.

use std::time::Instant;

use kosmeo::{Dimensions, Graph, GraphInput, LayoutOptions, Preset, Switch};
use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::geometry::cross;
use kosmeo_core::measure::{crossings, hard_overlaps};
use kosmeo_core::measure3::sphere_overlaps;
use kosmeo_core::rng::Rng;
use kosmeo_test_graphs::{clustered, communities, deep_tree, fnv1a, gnm};

/// Edge pairs drawn where counting every crossing would take too long, and the candidates tried first.
const DRAWN: u32 = 20_000_000;
const EXACT: u64 = 300_000_000;
/// Nodes whose distances to every other node the stress is taken over.
const SOURCES: usize = 20;

fn grid(n: u32) -> Vec<[u32; 2]> {
    let side = n.isqrt();
    (0..n)
        .flat_map(|v| {
            let right = ((v + 1) % side != 0 && v + 1 < n).then_some([v, v + 1]);
            let down = (v + side < n).then_some([v, v + side]);
            right.into_iter().chain(down)
        })
        .collect()
}

/// The crossings, and whether they are counted one by one rather than estimated from drawn pairs.
fn crossed(p: &[[f64; 2]], edges: &[[u32; 2]]) -> (f64, bool) {
    if let Some(count) = crossings(p, edges, &mut Budget::new(EXACT)) {
        return (f64::from(count), true);
    }
    let mut rng = Rng::new(11);
    let mut hits = 0_u32;
    for _ in 0..DRAWN {
        let [one, two] = [edges[rng.below(edges.len())], edges[rng.below(edges.len())]];
        if !one.iter().any(|end| two.contains(end)) {
            let [from, to, start, end] = [one[0], one[1], two[0], two[1]].map(|v| p[v as usize]);
            hits += u32::from(cross(from, to, start, end));
        }
    }
    let pairs = edges.len() as f64 * (edges.len() as f64 - 1.0) / 2.0;
    (f64::from(hits) / f64::from(DRAWN) * pairs, false)
}

/// The mean of `((distance - hops) / hops)^2` over [`SOURCES`] drawn nodes and all they reach, at the size where it is
/// least.
fn stress(p: &[[f64; 3]], graph: &Graph) -> f64 {
    let mut rng = Rng::new(5);
    let (mut sum, mut square, mut count) = (0.0, 0.0, 0.0);
    for _ in 0..SOURCES {
        let from = rng.below(p.len());
        let mut hops = vec![u32::MAX; p.len()];
        hops[from] = 0;
        let mut queue = std::collections::VecDeque::from([from]);
        while let Some(v) = queue.pop_front() {
            for &u in graph.neighbours(v) {
                let u = u as usize;
                if hops[u] == u32::MAX {
                    hops[u] = hops[v] + 1;
                    queue.push_back(u);
                }
            }
            if v != from {
                let d: [f64; 3] = std::array::from_fn(|k| p[v][k] - p[from][k]);
                let far = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                let ratio = far.sqrt() / f64::from(hops[v]);
                sum += ratio;
                square += ratio * ratio;
                count += 1.0;
            }
        }
    }
    // The least over a of the mean of (a * ratio - 1)^2
    1.0 - sum * sum / square / count
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [family, nodes, preset] = [0, 1, 2].map(|i| args.get(i).expect("GRAPH NODES PRESET"));
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let n: u32 = nodes.parse().expect("a node count");
    let edges = match family.as_str() {
        "gnm" => gnm(n, 4 * n),
        "clustered" => clustered(n, 4 * n).edges,
        "tree" => deep_tree(n),
        "grid" => grid(n),
        "communities" => communities(n, 4 * n).0,
        "path" => (1..n).map(|v| [v - 1, v]).collect(),
        _ => panic!("no graph {family}"),
    };
    let space = has("--3d");
    let mut input = GraphInput::new(n, edges);
    if has("--lengths") {
        let lengths = (0..input.edges.len()).map(|e| (1 + e % 4) as f32);
        input.edge_lengths = Some(lengths.collect());
    }
    let preset = Preset::ALL
        .iter()
        .copied()
        .find(|p| p.name() == preset)
        .expect("a preset");
    let options = LayoutOptions {
        dimensions: if space {
            Dimensions::Three
        } else {
            Dimensions::Two
        },
        clear_overlaps: if has("--clear") {
            Switch::On
        } else {
            Switch::Auto
        },
        ..LayoutOptions::preset(preset)
    };
    let clock = Instant::now();
    let mut run = match kosmeo::create_layout(&input, &options) {
        Ok(run) => run,
        Err(error) => {
            println!("| {family} | {n} | {} | {error} |", preset.name());
            return;
        }
    };
    let setup = clock.elapsed().as_secs_f64();
    let mut longest = 0.0_f64;
    loop {
        let step = Instant::now();
        let done = run.step(1).done;
        longest = longest.max(step.elapsed().as_secs_f64());
        if done {
            break;
        }
    }
    let result = run.result();
    let took = clock.elapsed().as_secs_f64();
    print!(
        "| {family} | {n} | {} as {} | {setup:.1} | {took:.1} | {longest:.2} |",
        preset.name(),
        result.drawn_as
    );
    if has("--time") {
        println!();
        return;
    }
    let m = &result.measures;
    let wide = if space { 3 } else { 2 };
    let p: Vec<[f64; 3]> = result
        .positions
        .chunks(wide)
        .map(|q| [q[0], q[1], if space { q[2] } else { 0.0 }].map(f64::from))
        .collect();
    let plane: Vec<[f64; 2]> = p.iter().map(|q| [q[0], q[1]]).collect();
    let boxes = Boxes::new(&input, &options.tuning);
    let mut all = Budget::unlimited();
    let overlaps = if space {
        sphere_overlaps(&p, &boxes.radius, &mut all).len()
    } else {
        let edgeless = Graph::new(&GraphInput::new(n, Vec::new()));
        hard_overlaps(&plane, &edgeless, &boxes, &mut all) as usize
    };
    let graph = Graph::new(&input);
    let bytes: Vec<u8> = result
        .positions
        .iter()
        .flat_map(|x| x.to_le_bytes())
        .collect();
    let hash = fnv1a(&bytes);
    let (count, counted) = crossed(&plane, &graph.edges());
    println!(
        " {}{count:.0} | {overlaps} | {:.4} | reported: {} crossings, {} overlaps, stress {:.4}, siblings {:.4}, area {:.2}, partial {} | {hash:016x} |",
        if counted { "" } else { "~" },
        stress(&p, &graph),
        m.crossings,
        m.node_overlaps,
        m.stress,
        m.sibling,
        m.area,
        m.partial
    );
}
