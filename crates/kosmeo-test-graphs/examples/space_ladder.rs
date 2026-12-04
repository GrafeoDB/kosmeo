//! The 3D gate: layouts in 3D against grafeo-ui's 3D layout, in grafeo-ui's units: edge length L = clamp(12 cbrt(n), 8,
//! 60) and spheres of radius 0.15 L (the default node size). Every layout runs through `kosmeo::layout`, so a 3D name
//! (`ball`, `cone`, ...) reaches its engine. grafeo-ui's layout is ported below as `reference`: d3-force style,
//! mulberry32 seed 1, 300 ticks.
//!
//! Without the gate's flags: `classic` and `multilevel` on the shared ladder (docs/test-graphs.md, the dense case
//! aside) against the port. Per size and family, each measure as mean and standard deviation over seeds (kosmeo's
//! `seed` 0 to 4; the reference from mulberry32 seeds 1 to 5, seed 1 the layout grafeo-ui draws), and kosmeo's verdict
//! against the reference as in design section 18.2: worse when its mean is past the reference's by more than
//! sqrt(sd² + sd²), better when it is that far on the good side, on par otherwise. Measured with the exact meters (no
//! budget): stress (normalised to the mean edge, as the project measures it), sphere overlaps (centres closer than the
//! radii summed), crossings seen from the default camera (down z), the share of those apart in depth by a node
//! diameter, thickness (smallest principal extent over the largest) and the spread of edge lengths. Time is native, to
//! the result, without the measures.
//!
//! ```text
//! cargo run --release -p kosmeo-test-graphs --example space_ladder [-- --only 1000] [--seeds 5]
//! cargo run --release -p kosmeo-test-graphs --example space_ladder -- --one classic gnm 20000
//! cargo run --release -p kosmeo-test-graphs --example space_ladder -- --against DIR [--set capped|natural]
//!     [--configs classic,multilevel,ball,...] [--family gnm|clustered] [--graphs ladder|trees|dags|lab]
//! ```
//!
//! `--one PRESET FAMILY NODES` lays out one graph once (seed 0, the result with its own budgeted measures; `reference`
//! for the port) and prints its time, for the memory check.
//!
//! The gate (any of `--against`, `--set`, `--configs`, `--family`, `--graphs`; the 3b spec, section 1):
//!
//! - `--configs`: presets or 3D names, comma-separated, each laid out with `dimensions: 3` (default `classic,multilevel`).
//! - `--graphs`: `ladder` (the default; `--family` keeps one family, `--only` one size), `trees` (random recursive trees
//!   of 100, 1,000 and 10,000 nodes, the org chart and the two folder trees of `lab/data`), `dags` (random DAGs of
//!   100, 1,000 and 3,000 nodes) or `lab` (the lab graphs).
//! - `--against DIR`: the ladder's reference is grafeo-ui's real output, `DIR/layout3d-capped-{family}-{nodes}-{edges}-
//!   s{seed}.txt` (`x y z r` per node, in node order; `--set natural`: `DIR/layout3d-{family}-...`), with its times in
//!   ms from `DIR/layout3d-capped-times.txt`. The capped set must be complete (50 files, one line per node, r = 0.15 L)
//!   or the run stops; missing natural files are listed and skipped, and their time is `-`. Graphs without files
//!   (trees, DAGs, lab) and every graph without `--against` are judged against the port.
//!
//! Its table adds the median edge in L, and a row of sphere overlaps with each reference layout rescaled to the
//! config's median edge: there a config's cell holds the rescaled reference's overlaps, and its verdict judges the
//! config's own overlaps (the row above) against them. A form's invariant (nodes that break it) gets a row once a form
//! has one. Time is shown, not judged. A config is judged only on its own graph set (3b spec, 1.2), and a 3D form's
//! view crossings, thickness and edge spread are shown, not judged; a table of verdicts per graph and config follows.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

use kosmeo_core::budget::Budget;
use kosmeo_core::measure3::{self, Point3};
use kosmeo_core::pairs::Pairs;
use kosmeo_core::rng::Rng;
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

/// grafeo-ui's real output for one graph: `x y z r` per node, checked for one line per node and r = 0.15 L.
fn reference_file(path: &Path, nodes: usize) -> Vec<Point3> {
    let shown = path.display();
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{shown}: {e}"));
    let radius = 0.15 * unit(nodes);
    let p: Vec<Point3> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let v: Vec<f64> = line
                .split_whitespace()
                .map(|x| x.parse().unwrap_or_else(|e| panic!("{shown}: {e}")))
                .collect();
            assert!(
                v.len() == 4 && (v[3] - radius).abs() < 1e-6,
                "{shown}: `x y z r` with r = 0.15 L"
            );
            [v[0], v[1], v[2]]
        })
        .collect();
    assert_eq!(p.len(), nodes, "{shown}: one line per node");
    p
}

/// The reference's times in seconds by file stem, from `layout3d-capped-times.txt` (`stem.txt ms` per line).
fn reference_times(dir: &str) -> HashMap<String, f64> {
    let path = format!("{dir}/layout3d-capped-times.txt");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .lines()
        .filter_map(|line| {
            let (stem, ms) = line.split_once(char::is_whitespace)?;
            let stem = stem.trim().trim_end_matches(".txt").to_owned();
            Some((stem, ms.trim().parse::<f64>().ok()? / 1000.0))
        })
        .collect()
}

/// A layout in 3D through `kosmeo::layout` in grafeo-ui's units, and its time to the result (with its own budgeted
/// measures when `measures`, else without).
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
        ..GraphInput::new(u32::try_from(n).expect("gate sizes fit"), edges.to_vec())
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
    let result = kosmeo::layout(&input, &options)
        .unwrap_or_else(|e| panic!("{}: {e}", preset.name_in(Dimensions::Three)));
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

/// The measures of one layout, in the table's order.
fn score(p: &[Point3], graph: &Graph, pairs: &Pairs, seconds: f64) -> [f64; 9] {
    let l = unit(p.len());
    let radius = vec![0.15 * l; p.len()];
    let m = measure3::measure(p, graph, pairs, &radius, l, &mut Budget::unlimited());
    let share = if m.view_crossings > 0 {
        f64::from(m.depth_separated) / f64::from(m.view_crossings)
    } else {
        1.0
    };
    let mut lengths: Vec<f64> = graph
        .edges()
        .iter()
        .map(|&[from, to]| {
            let (from, to) = (p[from as usize], p[to as usize]);
            length([0, 1, 2].map(|axis| from[axis] - to[axis])) / l
        })
        .collect();
    lengths.sort_by(f64::total_cmp);
    [
        f64::from(m.stress),
        f64::from(m.node_overlaps),
        f64::from(m.view_crossings),
        share,
        f64::from(m.thickness),
        f64::from(m.spread),
        f64::from(m.length_mean),
        seconds,
        lengths.get(lengths.len() / 2).copied().unwrap_or(0.0),
    ]
}

/// The measures' names, and whether more is better (`None`: shown, not judged). Without the gate's flags the table
/// keeps the first 8.
const MEASURES: [(&str, Option<bool>); 9] = [
    ("stress", Some(false)),
    ("sphere overlaps", Some(false)),
    ("view crossings", Some(false)),
    ("depth separated share", Some(true)),
    ("thickness", Some(true)),
    ("edge length spread", Some(false)),
    ("mean edge in L", None),
    ("time s", Some(false)),
    ("median edge in L", None),
];

/// The count of nodes that break a 3D form's invariant (3b spec, section 2), `None` for a layout without one: each form
/// adds its check here as it lands, and the row shows once one has.
fn invariant(_preset: Preset, _p: &[Point3], _graph: &Graph) -> Option<f64> {
    None
}

/// Whether a config is judged on a graph set (3b spec, 1.2 and choice 3A); elsewhere it is shown, not judged.
fn judged_on(preset: Preset, graphs: &str, family: &str) -> bool {
    match preset {
        Preset::Classic | Preset::Multilevel => graphs == "ladder",
        Preset::Circle => matches!(graphs, "ladder" | "trees"),
        Preset::Tree | Preset::Radial | Preset::Balloon => graphs == "trees",
        Preset::Layered => graphs == "dags",
        Preset::Focus => matches!(graphs, "lab" | "ladder"),
        Preset::Grouped => graphs == "lab" || (graphs == "ladder" && family == "clustered"),
        _ => false,
    }
}

/// Whether a measure is judged for a config: a 3D form's view crossings, thickness and edge spread are there by design.
fn judged_measure(preset: Preset, measure: &str) -> bool {
    matches!(preset, Preset::Classic | Preset::Multilevel)
        || !matches!(
            measure,
            "view crossings" | "thickness" | "edge length spread"
        )
}

fn mean_sd(values: &[f64]) -> (f64, f64) {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let var = values.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / n;
    (mean, var.sqrt())
}

fn column(runs: &[[f64; 9]], k: usize) -> (f64, f64) {
    mean_sd(&runs.iter().map(|r| r[k]).collect::<Vec<_>>())
}

/// A mean and sd, `-` for a measure without values (the natural set's time).
fn cell((mean, sd): (f64, f64)) -> String {
    if mean.is_nan() {
        "-".to_owned()
    } else {
        format!("{mean:.3} ± {sd:.3}")
    }
}

const VERDICTS: [&str; 3] = ["better", "on par", "worse"];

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

/// Counts a verdict in `tally` and both totals.
fn count(said: &str, tallies: [&mut [u32; 3]; 2]) {
    let k = VERDICTS.iter().position(|&v| v == said).expect("a verdict");
    for tally in tallies {
        tally[k] += 1;
    }
}

fn family(name: &str, nodes: u32, edges: u32) -> Vec<[u32; 2]> {
    if name == "gnm" {
        gnm(nodes, edges)
    } else {
        clustered(nodes, edges).edges
    }
}

/// A random recursive tree (`tree_ladder`'s): each node's parent drawn uniformly among the earlier ones.
fn random_tree(n: u32, seed: u64) -> Vec<[u32; 2]> {
    let mut rng = Rng::new(seed);
    (1..n)
        .map(|v| [u32::try_from(rng.below(v as usize)).expect("below v"), v])
        .collect()
}

/// `tree_ladder`'s org chart: fan-outs 4, then 6, then 8.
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

/// `layered_ladder`'s random DAG: 1.5 edges per node, each from a lower to a higher index.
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

/// The lab graphs, as the multilevel tests read them.
fn lab_graphs() -> Vec<(String, u32, Vec<[u32; 2]>)> {
    let text = include_str!("../../kosmeo-multilevel/tests/fixtures/lab.txt");
    let mut graphs = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(head) = lines.next() {
        let words: Vec<&str> = head.split(' ').collect();
        lines.next();
        let mut edges = Vec::new();
        while let Some(line) = lines.next_if(|line| !line.starts_with("graph")) {
            let (a, b) = line.split_once(' ').expect("an edge");
            edges.push([a.parse().expect("a node"), b.parse().expect("a node")]);
        }
        let n = words[2].parse().expect("a count");
        graphs.push((format!("lab {}", words[1]), n, edges));
    }
    graphs
}

/// One graph of the gate: its row name, family (ladder only), size and edges, and its reference files' stem.
struct Case {
    name: String,
    family: &'static str,
    nodes: u32,
    edges: Vec<[u32; 2]>,
    stem: Option<String>,
}

fn case(name: String, nodes: u32, edges: Vec<[u32; 2]>) -> Case {
    Case {
        name,
        family: "",
        nodes,
        edges,
        stem: None,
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
    // Without the gate's flags the table is the one before the gate, byte for byte but for the times
    let gate = ["--against", "--set", "--configs", "--family", "--graphs"]
        .iter()
        .any(|f| args.iter().any(|a| a == f));
    let against = flag("--against");
    // grafeo-ui's files hold seeds 1 to 5
    assert!(
        against.is_none() || seeds <= 5,
        "--seeds with --against takes at most 5, the seeds grafeo-ui's files hold"
    );
    let natural = match flag("--set").map(String::as_str) {
        None | Some("capped") => false,
        Some("natural") => true,
        Some(other) => panic!("--set takes capped or natural, not {other}"),
    };
    let families: Vec<&'static str> = match flag("--family").map(String::as_str) {
        None => vec!["gnm", "clustered"],
        Some("gnm") => vec!["gnm"],
        Some("clustered") => vec!["clustered"],
        Some(other) => panic!("--family takes gnm or clustered, not {other}"),
    };
    let graphs = flag("--graphs").map_or("ladder", String::as_str);
    let configs: Vec<(String, Preset)> = flag("--configs")
        .map_or("classic,multilevel", String::as_str)
        .split(',')
        .map(|name| {
            let preset = Preset::parse(name).unwrap_or_else(|e| panic!("--configs: {e}"));
            (name.to_owned(), preset.0)
        })
        .collect();
    let ladder = || LADDER.into_iter().filter(|&(n, e)| e < 10 * n);
    let cases: Vec<Case> = match graphs {
        "ladder" => ladder()
            .filter(|&(nodes, _)| only.is_none_or(|n| n == nodes))
            .flat_map(|(nodes, edges)| {
                families.iter().map(move |&name| Case {
                    name: format!("{name} {nodes} / {edges}"),
                    family: name,
                    nodes,
                    edges: family(name, nodes, edges),
                    stem: Some(format!("{name}-{nodes}-{edges}")),
                })
            })
            .collect(),
        "trees" => {
            let mut cases: Vec<Case> = [100, 1_000, 10_000]
                .into_iter()
                .map(|n| case(format!("random {n}"), n, random_tree(n, 7)))
                .collect();
            let (n, edges) = org_chart();
            cases.push(case(format!("org chart {n}"), n, edges));
            for name in ["folders-grafeo", "folders-grafeo-crates"] {
                let (n, edges) = folders(name);
                cases.push(case(name.to_owned(), n, edges));
            }
            cases
        }
        "dags" => [100, 1_000, 3_000]
            .into_iter()
            .map(|n| case(format!("dag {n}"), n, random_dag(n, 5)))
            .collect(),
        "lab" => lab_graphs()
            .into_iter()
            .map(|(name, n, edges)| case(name, n, edges))
            .collect(),
        other => panic!("--graphs takes ladder, trees, dags or lab, not {other}"),
    };
    let prefix = if natural {
        "layout3d"
    } else {
        "layout3d-capped"
    };
    let times = match against {
        Some(dir) if !natural => {
            let missing: Vec<String> = ladder()
                .flat_map(|(nodes, edges)| {
                    ["gnm", "clustered"].map(|name| format!("{name}-{nodes}-{edges}"))
                })
                .flat_map(|stem| (1..=5).map(move |s| format!("{dir}/{prefix}-{stem}-s{s}.txt")))
                .filter(|path| !Path::new(path).exists())
                .collect();
            assert!(
                missing.is_empty(),
                "the capped set is incomplete, missing {missing:?}"
            );
            reference_times(dir)
        }
        _ => HashMap::new(),
    };
    let mut tally = vec![[0_u32; 3]; configs.len()];
    let mut per_graph: Vec<(String, usize, [u32; 3])> = Vec::new();
    if gate {
        let mut head = "| graph | measure | reference |".to_owned();
        for (name, _) in &configs {
            _ = write!(head, " {name} | verdict |");
        }
        println!("{head}");
        println!(
            "| --- | --- | ---: |{}",
            " ---: | --- |".repeat(configs.len())
        );
    } else {
        println!(
            "| graph | measure | reference | reference at edge L | classic | verdict | multilevel | verdict |"
        );
        println!("| --- | --- | ---: | ---: | ---: | --- | ---: | --- |");
    }
    for case in &cases {
        let graph = Graph::new(&GraphInput::new(case.nodes, case.edges.clone()));
        let pairs = Pairs::of(&graph);
        let n = case.nodes as usize;
        // The reference layouts and their times: grafeo-ui's files, else the port
        let references: Vec<(Vec<Point3>, f64)> = match (against, &case.stem) {
            (Some(dir), Some(stem)) => (1..=seeds)
                .filter_map(|seed| {
                    let file = format!("{prefix}-{stem}-s{seed}");
                    let path = format!("{dir}/{file}.txt");
                    if natural && !Path::new(&path).exists() {
                        eprintln!("missing {path}: skipped");
                        return None;
                    }
                    let seconds = if natural {
                        f64::NAN
                    } else {
                        *times
                            .get(&file)
                            .unwrap_or_else(|| panic!("{file}: no time in the times file"))
                    };
                    Some((reference_file(Path::new(&path), n), seconds))
                })
                .collect(),
            _ => (1..=seeds)
                .map(|seed| {
                    let clock = Instant::now();
                    let p = reference(n, &case.edges, seed, d3);
                    (p, clock.elapsed().as_secs_f64())
                })
                .collect(),
        };
        if references.is_empty() {
            eprintln!("{}: no reference files, skipped", case.name);
            continue;
        }
        let reference_runs: Vec<[f64; 9]> = references
            .iter()
            .map(|(p, seconds)| score(p, &graph, &pairs, *seconds))
            .collect();
        // Before the gate, also at kosmeo's scale, its mean edge L: the measures of scale against the spheres
        // compare there too
        let scaled_runs: Vec<[f64; 9]> = if gate {
            Vec::new()
        } else {
            references
                .iter()
                .zip(&reference_runs)
                .map(|((p, _), as_run)| {
                    let shrink = 1.0 / as_run[6];
                    let scaled: Vec<Point3> = p.iter().map(|q| q.map(|x| x * shrink)).collect();
                    score(&scaled, &graph, &pairs, as_run[7])
                })
                .collect()
        };
        let mut ours: Vec<Vec<[f64; 9]>> = Vec::new();
        let mut broken: Vec<Vec<Option<f64>>> = Vec::new();
        for &(_, preset) in &configs {
            let (runs, counts) = (0..u64::from(seeds))
                .map(|seed| {
                    let (p, seconds) = kosmeo(preset, n, &case.edges, seed, false);
                    (
                        score(&p, &graph, &pairs, seconds),
                        invariant(preset, &p, &graph),
                    )
                })
                .unzip();
            ours.push(runs);
            broken.push(counts);
        }
        let judged: Vec<bool> = configs
            .iter()
            .map(|&(_, preset)| !gate || judged_on(preset, graphs, case.family))
            .collect();
        let mut graph_tally = vec![[0_u32; 3]; configs.len()];
        let shown = if gate { MEASURES.len() } else { 8 };
        for (k, &(measure, more_is_better)) in MEASURES.iter().enumerate().take(shown) {
            let theirs = column(&reference_runs, k);
            let mut row = format!("| {} | {measure} | {} |", case.name, cell(theirs));
            if !gate {
                _ = write!(row, " {} |", cell(column(&scaled_runs, k)));
            }
            for (c, runs) in ours.iter().enumerate() {
                let mine = column(runs, k);
                // Time is shown with a verdict before the gate, never counted; the gate shows it without
                let rule = more_is_better.filter(|_| {
                    judged[c]
                        && judged_measure(configs[c].1, measure)
                        && (!gate || measure != "time s")
                });
                let said = rule.map_or("-", |more| verdict(mine, theirs, more));
                if rule.is_some() && measure != "time s" {
                    count(said, [&mut tally[c], &mut graph_tally[c]]);
                }
                _ = write!(row, " {} | {said} |", cell(mine));
            }
            println!("{row}");
        }
        if !gate {
            continue;
        }
        // Sphere overlaps with each reference layout rescaled to the config's median edge
        let radii = vec![0.15 * unit(n); n];
        let mut row = format!(
            "| {} | sphere overlaps, reference at the config's median edge | - |",
            case.name
        );
        for (c, runs) in ours.iter().enumerate() {
            let median = column(runs, 8).0;
            let rescaled: Vec<f64> = references
                .iter()
                .zip(&reference_runs)
                .map(|((p, _), as_run)| {
                    let grow = median / as_run[8];
                    let q: Vec<Point3> = p.iter().map(|q| q.map(|x| x * grow)).collect();
                    measure3::sphere_overlaps(&q, &radii, &mut Budget::unlimited()).len() as f64
                })
                .collect();
            let theirs = mean_sd(&rescaled);
            let said = if judged[c] {
                verdict(column(runs, 1), theirs, false)
            } else {
                "-"
            };
            if judged[c] {
                count(said, [&mut tally[c], &mut graph_tally[c]]);
            }
            _ = write!(row, " {} | {said} |", cell(theirs));
        }
        println!("{row}");
        if broken.iter().flatten().any(Option::is_some) {
            let mut row = format!("| {} | invariant broken (nodes) | - |", case.name);
            for counts in &broken {
                let values: Vec<f64> = counts.iter().map(|b| b.unwrap_or(f64::NAN)).collect();
                _ = write!(row, " {} | - |", cell(mean_sd(&values)));
            }
            println!("{row}");
        }
        for (c, counts) in graph_tally.into_iter().enumerate() {
            per_graph.push((case.name.clone(), c, counts));
        }
    }
    for (c, [better, par, worse]) in tally.iter().enumerate() {
        println!(
            "{}: better {better}, on par {par}, worse {worse} (time not counted)",
            configs[c].0
        );
    }
    if gate {
        println!();
        println!("| graph | config | better | on par | worse |");
        println!("| --- | --- | ---: | ---: | ---: |");
        for (name, c, [better, par, worse]) in per_graph {
            println!("| {name} | {} | {better} | {par} | {worse} |", configs[c].0);
        }
    }
}
