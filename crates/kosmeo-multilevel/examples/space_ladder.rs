//! The force presets in 3D against grafeo-ui's current 3D layout, on the shared ladder (docs/test-graphs.md, the dense
//! case aside), in grafeo-ui's units: edge length L = clamp(12 cbrt(n), 8, 60) and spheres of radius 0.15 L (the default
//! node size). grafeo-ui's layout is ported below as `reference`: d3-force style, mulberry32 seed 1, 300 ticks.
//!
//! Per size and family, each measure as mean and standard deviation over seeds (kosmeo's `seed` 0 to 4; the reference
//! from mulberry32 seeds 1 to 5, seed 1 the layout grafeo-ui draws), and kosmeo's verdict against the reference as in
//! design section 18.2: worse when its mean is past the reference's by more than sqrt(sd² + sd²), better when it is
//! that far on the good side, on par otherwise. Measured with the exact meters (no budget): stress (normalised to the
//! mean edge, as the project measures it), sphere overlaps (centres closer than the radii summed), crossings seen from
//! the default camera (down z), the share of those apart in depth by a node diameter, thickness (smallest principal
//! extent over the largest) and the spread of edge lengths. Time is native, to the result, without the measures.
//!
//! ```text
//! cargo run --release -p kosmeo-multilevel --example space_ladder [-- --only 1000] [--seeds 5]
//! cargo run --release -p kosmeo-multilevel --example space_ladder -- --one classic gnm 20000
//! ```
//!
//! `--one PRESET FAMILY NODES` lays out one graph once (seed 0, the result with its own budgeted measures; `reference`
//! for the port) and prints its time, for the memory check.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::time::Instant;

use kosmeo_core::budget::Budget;
use kosmeo_core::measure3::{self, Point3};
use kosmeo_core::pairs::Pairs;
use kosmeo_core::{Dimensions, Graph, GraphInput, LayoutOptions, Preset, math};
use kosmeo_test_graphs::{LADDER, clustered, gnm};

/// grafeo-ui's mulberry32 generator, all arithmetic mod 2^32.
struct Mulberry32(u32);

impl Mulberry32 {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 0x3D));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

fn cbrt(x: f64) -> f64 {
    math::powf(x, 1.0 / 3.0)
}

/// grafeo-ui's link length for `n` nodes.
fn unit(n: usize) -> f64 {
    (12.0 * cbrt(n as f64)).clamp(8.0, 60.0)
}

fn length(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "a cube index of a layout far inside i64"
)]
fn cube(q: Point3, side: f64) -> [i64; 3] {
    q.map(|x| (x / side).floor() as i64)
}

/// grafeo-ui's 3D layout (`layout3d.ts`) as its spec describes it, every node of default size (sphere radius 0.15 L):
/// the start uniformly in a ball of radius L cbrt(n) (by rejection from the cube), then up to 300 ticks with alpha
/// decaying by 0.02 per tick towards 0 (stopping below 0.001): an inverse-square repulsion `k alpha / d²` along the
/// unit separation with k = 0.8 L² (with `d3`, `k alpha / d` as d3's many-body force), between pairs closer than 6 L
/// found through a grid of 6 L cubes, a jiggle of 1e-6 for pairs on one spot; springs `(d - L) 0.08 alpha` along each
/// link (one per unordered pair, no loops), half to each end; gravity towards the centre of mass `0.03 alpha`;
/// velocities kept at 0.6 and added; then overlapping spheres pushed apart half each. The other points the spec leaves
/// open are read as d3 does: alpha scales the repulsion too, "velocity decay 0.6" keeps 0.6 of the velocity, and the
/// springs split evenly. No time cap: native code finishes the 300 ticks.
fn reference(count: usize, edges: &[[u32; 2]], seed: u32, d3: bool) -> Vec<Point3> {
    let link = unit(count);
    let radius = 0.15 * link;
    let mut links: Vec<[usize; 2]> = edges
        .iter()
        .filter(|[from, to]| from != to)
        .map(|&[from, to]| [from.min(to) as usize, from.max(to) as usize])
        .collect();
    links.sort_unstable();
    links.dedup();
    let mut rng = Mulberry32(seed);
    let start = link * cbrt(count as f64);
    let mut pos: Vec<Point3> = (0..count)
        .map(|_| {
            loop {
                let spot = [0; 3].map(|_| 2.0 * rng.next() - 1.0);
                if length(spot) <= 1.0 {
                    break spot.map(|x| x * start);
                }
            }
        })
        .collect();
    let mut vel = vec![[0.0; 3]; count];
    let (strength, reach) = (0.8 * link * link, 6.0 * link);
    let radii = vec![radius; count];
    let mut alpha = 1.0_f64;
    for _ in 0..300 {
        alpha += (0.0 - alpha) * 0.02;
        if alpha < 0.001 {
            break;
        }
        let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
        for (i, &at) in pos.iter().enumerate() {
            grid.entry(cube(at, reach)).or_default().push(i);
        }
        for i in 0..count {
            let home = cube(pos[i], reach);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(cell) = grid.get(&[home[0] + dx, home[1] + dy, home[2] + dz])
                        else {
                            continue;
                        };
                        for &j in cell.iter().filter(|&&j| j > i) {
                            let mut apart = [0, 1, 2].map(|axis| pos[i][axis] - pos[j][axis]);
                            let mut d2 = apart.iter().map(|x| x * x).sum::<f64>();
                            if d2 >= reach * reach {
                                continue;
                            }
                            if d2 == 0.0 {
                                apart = [0; 3].map(|_| (rng.next() - 0.5) * 1e-6);
                                d2 = apart.iter().map(|x| x * x).sum::<f64>();
                            }
                            let push = if d3 {
                                strength * alpha / d2
                            } else {
                                strength * alpha / (d2 * d2.sqrt())
                            };
                            for axis in 0..3 {
                                vel[i][axis] += apart[axis] * push;
                                vel[j][axis] -= apart[axis] * push;
                            }
                        }
                    }
                }
            }
        }
        for &[from, to] in &links {
            let along = [0, 1, 2].map(|axis| pos[to][axis] - pos[from][axis]);
            let span = length(along).max(1e-6);
            let pull = (span - link) / span * 0.08 * alpha * 0.5;
            for axis in 0..3 {
                vel[from][axis] += along[axis] * pull;
                vel[to][axis] -= along[axis] * pull;
            }
        }
        let mut centre = [0.0; 3];
        for at in &pos {
            for axis in 0..3 {
                centre[axis] += at[axis] / count as f64;
            }
        }
        for (at, speed) in pos.iter_mut().zip(&mut vel) {
            for axis in 0..3 {
                speed[axis] += (centre[axis] - at[axis]) * 0.03 * alpha;
                speed[axis] *= 0.6;
                at[axis] += speed[axis];
            }
        }
        for [from, to] in measure3::sphere_overlaps(&pos, &radii, &mut Budget::unlimited()) {
            let (from, to) = (from as usize, to as usize);
            let along = [0, 1, 2].map(|axis| pos[to][axis] - pos[from][axis]);
            let span = length(along);
            if span > 0.0 && span < 2.0 * radius {
                let push = (2.0 * radius - span) / span / 2.0;
                for axis in 0..3 {
                    pos[from][axis] -= along[axis] * push;
                    pos[to][axis] += along[axis] * push;
                }
            }
        }
    }
    pos
}

/// A kosmeo layout in 3D in grafeo-ui's units, and its time to the result (with its own budgeted measures when
/// `measures`, else without).
fn kosmeo(
    preset: Preset,
    n: usize,
    edges: &[[u32; 2]],
    seed: u64,
    measures: bool,
) -> (Vec<Point3>, f64) {
    let l = unit(n);
    #[allow(clippy::cast_possible_truncation, reason = "a radius of a few units")]
    let radius = (0.15 * l) as f32;
    let input = GraphInput {
        size: Some(vec![radius; n]),
        ..GraphInput::new(u32::try_from(n).expect("ladder sizes fit"), edges.to_vec())
    };
    #[allow(
        clippy::cast_possible_truncation,
        reason = "an edge length of a few units"
    )]
    let options = LayoutOptions {
        dimensions: Dimensions::Three,
        edge_length: l as f32,
        seed,
        measures: Some(measures),
        ..LayoutOptions::preset(preset)
    };
    let clock = Instant::now();
    let mut run = kosmeo_multilevel::create(&input, &options).expect("the ladder lays out");
    while !run.step(1000).done {}
    let result = run.result();
    let seconds = clock.elapsed().as_secs_f64();
    let p = result
        .positions
        .as_chunks::<3>()
        .0
        .iter()
        .map(|q| q.map(f64::from))
        .collect();
    (p, seconds)
}

/// The measures of one layout, in the table's order; `seconds` last.
fn score(p: &[Point3], graph: &Graph, pairs: &Pairs, seconds: f64) -> [f64; 8] {
    let l = unit(p.len());
    let radius = vec![0.15 * l; p.len()];
    let m = measure3::measure(p, graph, pairs, &radius, l, &mut Budget::unlimited());
    let share = if m.view_crossings > 0 {
        f64::from(m.depth_separated) / f64::from(m.view_crossings)
    } else {
        1.0
    };
    [
        f64::from(m.stress),
        f64::from(m.node_overlaps),
        f64::from(m.view_crossings),
        share,
        f64::from(m.thickness),
        f64::from(m.spread),
        f64::from(m.length_mean),
        seconds,
    ]
}

/// The measures' names, and whether more is better (`None`: shown, not judged).
const MEASURES: [(&str, Option<bool>); 8] = [
    ("stress", Some(false)),
    ("sphere overlaps", Some(false)),
    ("view crossings", Some(false)),
    ("depth separated share", Some(true)),
    ("thickness", Some(true)),
    ("edge length spread", Some(false)),
    ("mean edge in L", None),
    ("time s", Some(false)),
];

fn mean_sd(values: &[f64]) -> (f64, f64) {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let var = values.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / n;
    (mean, var.sqrt())
}

fn verdict(ours: (f64, f64), theirs: (f64, f64), more_is_better: bool) -> &'static str {
    let margin = (ours.1 * ours.1 + theirs.1 * theirs.1).sqrt();
    let ahead = if more_is_better {
        ours.0 - theirs.0
    } else {
        theirs.0 - ours.0
    };
    if ahead > margin {
        "better"
    } else if -ahead > margin {
        "worse"
    } else {
        "on par"
    }
}

fn family(name: &str, nodes: u32, edges: u32) -> Vec<[u32; 2]> {
    if name == "gnm" {
        gnm(nodes, edges)
    } else {
        clustered(nodes, edges).edges
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| {
        args.iter().position(|a| a == name).map(|i| {
            args.get(i + 1)
                .unwrap_or_else(|| panic!("{name} takes a value"))
        })
    };
    if let Some(at) = args.iter().position(|a| a == "--one") {
        let [preset, name, nodes] = [1, 2, 3].map(|k| args[at + k].as_str());
        let nodes: u32 = nodes.parse().expect("a ladder size");
        let edges = LADDER
            .iter()
            .find(|(n, _)| *n == nodes)
            .expect("a ladder size")
            .1;
        let list = family(name, nodes, edges);
        let clock = Instant::now();
        let p = if preset == "reference" {
            reference(nodes as usize, &list, 1, false)
        } else {
            let preset = Preset::parse(preset).expect("a preset").0;
            kosmeo(preset, nodes as usize, &list, 0, true).0
        };
        println!(
            "{preset} {name} {nodes}: {:.2} s, {} nodes",
            clock.elapsed().as_secs_f64(),
            p.len()
        );
        return;
    }
    let only: Option<u32> = flag("--only").map(|n| {
        let nodes: u32 = n.parse().expect("--only takes a node count");
        assert!(
            LADDER.iter().any(|&(m, e)| m == nodes && e < 10 * m),
            "--only takes a sparse ladder node count"
        );
        nodes
    });
    let seeds: u32 = flag("--seeds").map_or(5, |n| {
        n.parse()
            .ok()
            .filter(|&s| s > 0)
            .expect("--seeds takes a positive whole number")
    });
    // `--d3`: the reference's repulsion as d3's many-body force (1 / d) instead of inverse-square
    let d3 = args.iter().any(|a| a == "--d3");
    let mut tally = [[0_u32; 3]; 2];
    println!(
        "| graph | measure | reference | reference at edge L | classic | verdict | multilevel | verdict |"
    );
    println!("| --- | --- | ---: | ---: | ---: | --- | ---: | --- |");
    for (nodes, edges) in LADDER.into_iter().filter(|&(n, e)| e < 10 * n) {
        if only.is_some_and(|n| n != nodes) {
            continue;
        }
        for name in ["gnm", "clustered"] {
            let list = family(name, nodes, edges);
            let graph = Graph::new(&GraphInput::new(nodes, list.clone()));
            let pairs = Pairs::of(&graph);
            let n = nodes as usize;
            // Also at kosmeo's scale, its mean edge L: the measures of scale against the spheres compare there too
            let (reference_runs, scaled_runs): (Vec<[f64; 8]>, Vec<[f64; 8]>) = (1..=seeds)
                .map(|seed| {
                    let clock = Instant::now();
                    let p = reference(n, &list, seed, d3);
                    let seconds = clock.elapsed().as_secs_f64();
                    let as_run = score(&p, &graph, &pairs, seconds);
                    let shrink = 1.0 / as_run[6];
                    let scaled: Vec<Point3> = p.iter().map(|q| q.map(|x| x * shrink)).collect();
                    (as_run, score(&scaled, &graph, &pairs, seconds))
                })
                .unzip();
            let ours: Vec<Vec<[f64; 8]>> = [Preset::Classic, Preset::Multilevel]
                .into_iter()
                .map(|preset| {
                    (0..u64::from(seeds))
                        .map(|seed| {
                            let (p, seconds) = kosmeo(preset, n, &list, seed, false);
                            score(&p, &graph, &pairs, seconds)
                        })
                        .collect()
                })
                .collect();
            for (k, &(measure, more_is_better)) in MEASURES.iter().enumerate() {
                let column =
                    |runs: &[[f64; 8]]| mean_sd(&runs.iter().map(|r| r[k]).collect::<Vec<_>>());
                let theirs = column(&reference_runs);
                let scaled = column(&scaled_runs);
                let mut row = format!(
                    "| {name} {nodes} / {edges} | {measure} | {:.3} ± {:.3} | {:.3} ± {:.3} |",
                    theirs.0, theirs.1, scaled.0, scaled.1
                );
                for (which, runs) in ours.iter().enumerate() {
                    let mine = column(runs);
                    let said = more_is_better.map_or("-", |more| verdict(mine, theirs, more));
                    if more_is_better.is_some() && k < MEASURES.len() - 1 {
                        tally[which][["better", "on par", "worse"]
                            .iter()
                            .position(|&v| v == said)
                            .expect("a verdict")] += 1;
                    }
                    _ = write!(row, " {:.3} ± {:.3} | {said} |", mine.0, mine.1);
                }
                println!("{row}");
            }
        }
    }
    for (which, [better, par, worse]) in tally.iter().enumerate() {
        println!(
            "{}: better {better}, on par {par}, worse {worse} (time not counted)",
            ["classic", "multilevel"][which]
        );
    }
}
