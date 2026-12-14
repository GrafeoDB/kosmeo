//! What `clear_overlaps` does to each preset, in 2D or 3D and with four kinds of node sizes: one table row per graph,
//! sizing and preset, with the option off and on.
//!
//! cargo run --release -p kosmeo-test-graphs --example overlaps -- <dir> [--3d] [--only NAME] [--presets a,b]
//! [--sizes dots,mixed,captions,probe]
//!
//! Each graph is a `.txt` file of `a b` per edge, then a line `captions` and one `width height` per node; only the
//! number of captions is read, as the node count.

use std::time::Instant;

use kosmeo::{Dimensions, Graph, GraphInput, LayoutOptions, Preset, Switch};
use kosmeo_core::boxes::Boxes;
use kosmeo_core::budget::Budget;
use kosmeo_core::math::powi;
use kosmeo_core::measure::{crossings, hard_overlaps};
use kosmeo_core::measure3::sphere_overlaps;
use kosmeo_core::rng::Rng;
use kosmeo_test_graphs::{KARATE, SAMPLE, clustered, dag, deep_tree, gnm};

/// The graph with sizes of a kind: `dots` the default circles, `mixed` radii from 4 to 24, most of them small,
/// `captions` default circles with captions 20 to 120 wide, `probe` the half diagonals of rectangles 40 to 160 by 24
/// to 48 (a caller that draws rectangles and passes circles around them).
fn sized(n: u32, edges: &[[u32; 2]], kind: &str) -> GraphInput {
    let mut rng = Rng::new(42);
    let mut input = GraphInput::new(n, edges.to_vec());
    #[allow(clippy::cast_possible_truncation, reason = "small sizes")]
    match kind {
        "dots" => {}
        "mixed" => {
            input.size = Some(
                (0..n)
                    .map(|_| (4.0 + 20.0 * powi(rng.next_f64(), 3)) as f32)
                    .collect(),
            );
        }
        "captions" => {
            input.caption = Some(
                (0..n)
                    .map(|_| [(20.0 + 100.0 * rng.next_f64()) as f32, 12.0])
                    .collect(),
            );
        }
        "probe" => {
            input.size = Some(
                (0..n)
                    .map(|_| {
                        let (w, h) = (40.0 + 120.0 * rng.next_f64(), 24.0 + 24.0 * rng.next_f64());
                        ((w * w + h * h).sqrt() / 2.0) as f32
                    })
                    .collect(),
            );
        }
        _ => panic!("no sizing {kind}"),
    }
    input
}

fn read(path: &std::path::Path) -> (u32, Vec<[u32; 2]>) {
    let text = std::fs::read_to_string(path).expect("a readable graph");
    let (edges, captions) = text.split_once("captions").expect("a captions line");
    let edges = edges
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace().map(|x| x.parse::<u32>().ok());
            Some([it.next()??, it.next()??])
        })
        .collect();
    let n = captions.lines().filter(|l| !l.trim().is_empty()).count();
    (u32::try_from(n).expect("a u32 of nodes"), edges)
}

/// One finished layout: overlaps and crossings (of the x, y view in 3D) counted to the end, the engine's stress, the
/// area (or volume) its box takes up and the seconds it took.
struct Finished {
    overlaps: usize,
    crossings: u32,
    stress: f32,
    room: f64,
    took: f64,
}

fn finish(input: &GraphInput, options: &LayoutOptions) -> kosmeo::Result<Finished> {
    let clock = Instant::now();
    let result = kosmeo::layout(input, options)?;
    let took = clock.elapsed().as_secs_f64();
    let boxes = Boxes::new(input, &options.tuning);
    let mut all = Budget::unlimited();
    let flat = options.dimensions == Dimensions::Two;
    let p: Vec<[f64; 3]> = result
        .positions
        .chunks(if flat { 2 } else { 3 })
        .map(|q| [q[0], q[1], if flat { 0.0 } else { q[2] }].map(f64::from))
        .collect();
    let plane: Vec<[f64; 2]> = p.iter().map(|q| [q[0], q[1]]).collect();
    let overlaps = if flat {
        let edgeless = Graph::new(&GraphInput::new(input.node_count, Vec::new()));
        hard_overlaps(&plane, &edgeless, &boxes, &mut all) as usize
    } else {
        sphere_overlaps(&p, &boxes.radius, &mut all).len()
    };
    let room = (0..if flat { 2 } else { 3 })
        .map(|k| {
            let along = || p.iter().map(|q| q[k]);
            along().fold(f64::MIN, f64::max) - along().fold(f64::MAX, f64::min)
        })
        .product();
    Ok(Finished {
        overlaps,
        crossings: crossings(&plane, &Graph::new(input).edges(), &mut all).expect("no limit"),
        stress: result.measures.stress,
        room,
        took,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| {
        let i = args.iter().position(|a| a == flag)?;
        args.get(i + 1).cloned()
    };
    let dir = args.get(1).expect("the folder with the graphs");
    let space = args.iter().any(|a| a == "--3d");
    let only = value("--only");
    let list = |flag: &str, all: &str| -> Vec<String> {
        let given = value(flag).unwrap_or_else(|| all.to_owned());
        given.split(',').map(str::to_owned).collect()
    };
    let presets = list(
        "--presets",
        "classic,multilevel,springs,stress,kosmeo,focus,grouped,radial,layered,tree,balloon,circle",
    );
    let sizes = list("--sizes", "dots,mixed,captions,probe");
    let mut graphs = vec![
        ("sample".to_owned(), 42, SAMPLE.to_vec()),
        ("karate".to_owned(), 34, KARATE.to_vec()),
        ("tree-40".to_owned(), 40, deep_tree(40)),
        ("dag-40".to_owned(), 40, dag(40)),
        ("gnm-40-60".to_owned(), 40, gnm(40, 60)),
        ("tree-300".to_owned(), 300, deep_tree(300)),
        (
            "clustered-300-1200".to_owned(),
            300,
            clustered(300, 1_200).edges,
        ),
    ];
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .expect("a readable folder")
        .map(|f| f.expect("an entry").path())
        .collect();
    files.sort();
    for path in files {
        let name = path.file_stem().expect("a name").to_string_lossy();
        let (n, edges) = read(&path);
        graphs.push((name.into_owned(), n, edges));
    }
    println!(
        "| graph | nodes / edges | sizes | preset | overlaps off | on | crossings off | on | stress off | on | area on / off | s off | on |"
    );
    println!("|---|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    for (name, n, edges) in graphs {
        if only
            .as_ref()
            .is_some_and(|o| !o.split(',').any(|o| name.contains(o)))
        {
            continue;
        }
        for kind in &sizes {
            let input = sized(n, &edges, kind);
            for preset in &presets {
                let preset = Preset::ALL
                    .iter()
                    .copied()
                    .find(|p| p.name() == preset)
                    .expect("a preset");
                // The annealed presets take minutes past a few hundred nodes
                let anneals = matches!(preset, Preset::Springs | Preset::Focus | Preset::Grouped);
                if n > 300 && n < 1_000 && anneals {
                    continue;
                }
                let run = |clear_overlaps| {
                    let options = LayoutOptions {
                        dimensions: if space {
                            Dimensions::Three
                        } else {
                            Dimensions::Two
                        },
                        clear_overlaps,
                        ..LayoutOptions::preset(preset)
                    };
                    finish(&input, &options)
                };
                let (off, on) = match (run(Switch::Off), run(Switch::On)) {
                    (Ok(off), Ok(on)) => (off, on),
                    (Err(error), _) | (_, Err(error)) => {
                        println!("| {name} | {n} | {kind} | {} | {error} |", preset.name());
                        continue;
                    }
                };
                println!(
                    "| {name} | {n} / {} | {kind} | {} | {} | {} | {} | {} | {:.4} | {:.4} | {:.2} | {:.3} | {:.3} |",
                    edges.len(),
                    preset.name(),
                    off.overlaps,
                    on.overlaps,
                    off.crossings,
                    on.crossings,
                    off.stress,
                    on.stress,
                    on.room / off.room,
                    off.took,
                    on.took
                );
            }
        }
    }
}
