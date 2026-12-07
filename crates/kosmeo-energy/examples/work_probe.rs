//! E5's probe (0.3.0): per graph and energy preset in 2D, the crossing work a move does at the start positions and
//! the time a run takes today, so the binding list of the cap on work per move can be read off before calibrating.
//!
//! cargo run --release -p kosmeo-energy --example work_probe -- docs/assets/graphs [presets]
//!
//! Graphs: the references (999 nodes at 4 edges per node, gnm and clustered), the lab's seven, the generated graphs
//! the pinned hashes use, a 5,000-node gnm and clustered graph, and every graph in the folder. Runs whose moves count
//! no crossings (`stress`, and `focus` and `grouped` built at create) are skipped: they never bind.
//!
//! Per row: nodes, edges, create time, crossing candidates per move (each incident edge against the edges whose path
//! comes through its cells, on a grid one median edge long, at the start positions; a uniform pick of the moved node,
//! as the annealing picks it), that over the references' most for the preset, planned moves, the mean time of the
//! first moves and the run time that extrapolates to (an upper estimate: early moves are the dearest).
use std::time::Instant;

use kosmeo_core::grid::{Segments, segment_rect};
use kosmeo_core::math::hypot;
use kosmeo_core::{GraphInput, LayoutOptions, Preset};
use kosmeo_test_graphs::{SAMPLE, clustered, gnm};

/// Moves timed per run; the run's time is extrapolated from them.
const TIMED: u32 = 300;
/// A sample stops early past this many seconds.
const SAMPLE_LIMIT: f64 = 20.0;
/// The presets whose 2D moves count crossings.
const COUNTING: [Preset; 4] = [
    Preset::Kosmeo,
    Preset::Focus,
    Preset::Grouped,
    Preset::Springs,
];

fn candidates_per_move(n: usize, edges: &[[u32; 2]], p: &[f32]) -> f64 {
    let at = |v: u32| {
        [
            f64::from(p[2 * v as usize]),
            f64::from(p[2 * v as usize + 1]),
        ]
    };
    let ends: Vec<[[f64; 2]; 2]> = edges.iter().map(|&[a, b]| [at(a), at(b)]).collect();
    let mut lengths: Vec<f64> = ends
        .iter()
        .map(|[a, b]| hypot(a[0] - b[0], a[1] - b[1]))
        .filter(|l| *l > 0.0)
        .collect();
    if lengths.is_empty() {
        return 0.0;
    }
    lengths.sort_by(f64::total_cmp);
    let grid = Segments::new(&ends, lengths[lengths.len() / 2]);
    let mut total = 0_u64;
    for [a, b] in &ends {
        grid.near_segment(
            *a,
            *b,
            0.0,
            |f| segment_rect(ends[f as usize][0], ends[f as usize][1]),
            |_| total += 1,
        );
    }
    // A move of v queries each of v's edges: summed over nodes, every edge counts at both ends
    #[allow(clippy::cast_precision_loss, reason = "a probe's mean")]
    let mean = 2.0 * total as f64 / n as f64;
    mean
}

/// A graph file of docs/assets/graphs: its node count and edges.
fn read_graph(text: &str) -> (u32, Vec<[u32; 2]>) {
    let nums = |key: &str| -> Vec<u32> {
        let at = text.find(&format!("\"{key}\":[")).expect("the key") + key.len() + 4;
        let end = at + text[at..].find(']').expect("a closed list");
        text[at..end]
            .split(',')
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().parse().expect("a number"))
            .collect()
    };
    let n = u32::try_from(nums("nodeType").len()).expect("small");
    (n, nums("edges").chunks(2).map(|c| [c[0], c[1]]).collect())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let presets: Vec<Preset> = args.get(2).map_or(COUNTING.to_vec(), |list| {
        list.split(',')
            .map(|name| name.parse().expect("a preset"))
            .collect()
    });
    let plain = |n: u32, edges: Vec<[u32; 2]>| GraphInput::new(n, edges);
    let mut graphs: Vec<(String, GraphInput)> = vec![
        ("gnm-999".into(), plain(999, gnm(999, 3996))),
        (
            "clustered-999".into(),
            plain(999, clustered(999, 3996).edges),
        ),
    ];
    graphs.extend(
        kosmeo_test_graphs::lab()
            .into_iter()
            .map(|g| (format!("lab-{}", g.name), g.input)),
    );
    graphs.push(("sample".into(), plain(34, SAMPLE.to_vec())));
    for (n, m) in [
        (40, 80),
        (60, 120),
        (60, 150),
        (200, 500),
        (300, 900),
        (1_000, 4_000),
    ] {
        graphs.push((format!("gnm-{n}-{m}"), plain(n, gnm(n, m))));
    }
    graphs.push((
        "clustered-1000-4000".into(),
        plain(1_000, clustered(1_000, 4_000).edges),
    ));
    graphs.push(("gnm-5000".into(), plain(5_000, gnm(5_000, 20_000))));
    graphs.push((
        "clustered-5000".into(),
        plain(5_000, clustered(5_000, 20_000).edges),
    ));
    if let Some(folder) = args.get(1) {
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .expect("the graphs folder")
            .map(|e| e.expect("an entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        for path in files {
            let (n, edges) = read_graph(&std::fs::read_to_string(&path).expect("a graph file"));
            let name = path
                .file_stem()
                .expect("a name")
                .to_string_lossy()
                .into_owned();
            graphs.push((name, plain(n, edges)));
        }
    }
    // The references' most candidates per move, per preset: the first two graphs
    let mut reference = vec![0.0_f64; presets.len()];
    println!(
        "graph\tpreset\tnodes\tedges\tcreate_s\tcand_per_move\tover_ref\tplanned\tms_per_move\trun_s"
    );
    for (index, (name, input)) in graphs.iter().enumerate() {
        let n = input.node_count;
        for (p, &preset) in presets.iter().enumerate() {
            let built = matches!(preset, Preset::Focus | Preset::Grouped)
                && n > kosmeo_core::pairs::PLANNED_LIMIT;
            if !COUNTING.contains(&preset) || built {
                continue;
            }
            let options = LayoutOptions {
                preset,
                seed: 7,
                ..LayoutOptions::default()
            };
            let t = Instant::now();
            let mut engine = match kosmeo_energy::create(input, &options) {
                Ok(engine) => engine,
                Err(e) => {
                    println!(
                        "{name}\t{}\t{n}\t{}\trefused: {e}",
                        preset.name(),
                        input.edges.len()
                    );
                    continue;
                }
            };
            let create = t.elapsed().as_secs_f64();
            let candidates = candidates_per_move(n as usize, &input.edges, engine.positions());
            if index < 2 {
                reference[p] = reference[p].max(candidates);
            }
            let planned = engine.progress().expected_iterations.unwrap_or(0);
            let t = Instant::now();
            let mut timed = 0;
            while timed < TIMED && t.elapsed().as_secs_f64() < SAMPLE_LIMIT {
                timed += 1;
                if engine.step(1).done {
                    break;
                }
            }
            let per_move = t.elapsed().as_secs_f64() / f64::from(timed.max(1));
            println!(
                "{name}\t{}\t{n}\t{}\t{create:.2}\t{candidates:.0}\t{:.2}\t{planned}\t{:.3}\t{:.0}",
                preset.name(),
                input.edges.len(),
                candidates / reference[p],
                per_move * 1e3,
                create + per_move * f64::from(planned)
            );
        }
    }
}
