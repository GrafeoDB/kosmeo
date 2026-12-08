//! The work probe: per graph and energy preset in 2D, the crossing work a move does at the start positions and
//! the time a run takes today, so the binding list of the cap on work per move can be read off before calibrating.
//!
//! cargo run --release -p kosmeo-energy --example work_probe -- docs/assets/graphs [presets] [count]
//!
//! `presets` is a comma-separated list (the four that count crossings when left out). With `count`, only the counts:
//! no run is timed.
//!
//! Graphs: the references (999 nodes at 4 edges per node, gnm and clustered), the lab's seven, the generated graphs
//! the pinned hashes use, a 5,000-node gnm and clustered graph, and every graph in the folder. Runs whose moves count
//! no crossings (`stress`, and `focus` and `grouped` built at create) are skipped: they never bind.
//!
//! Per row: nodes, edges; `work`, the exact crossing candidates per move the cap reads (`chosen.crossing_work` of an
//! uncut run), and that over the references' most for the preset (W is that most); then the run as the preset ships
//! it: create time, its own `crossing_work`, planned moves, whether the cap cut them, the
//! mean time of the first moves and the run time that extrapolates to (an upper estimate: early moves are the
//! dearest).
use std::time::Instant;

use kosmeo_core::{GraphInput, LayoutOptions, Preset};
use kosmeo_test_graphs::{SAMPLE, clustered, gnm};

/// Moves timed per run; the run's time is extrapolated from them.
const TIMED: u32 = 300;
/// Timing stops early past this many seconds.
const SAMPLE_LIMIT: f64 = 20.0;
/// The presets whose 2D moves count crossings.
const COUNTING: [Preset; 4] = [
    Preset::Kosmeo,
    Preset::Focus,
    Preset::Grouped,
    Preset::Springs,
];

/// A run of `preset` on `input` with the preset's settings, never cut when `uncut` (the count is still read); no
/// projection or measures, so `result()` at create is cheap.
fn run(
    input: &GraphInput,
    preset: Preset,
    uncut: bool,
) -> kosmeo_core::Result<Box<dyn kosmeo_core::Engine>> {
    let options = LayoutOptions {
        preset,
        seed: 7,
        project: false,
        measures: Some(false),
        ..LayoutOptions::default()
    };
    let mut settings = kosmeo_energy::presets::settings(preset)?;
    if uncut {
        settings.work_cap = settings
            .work_cap
            .map(|cap| kosmeo_energy::presets::WorkCap {
                per_move: u64::MAX,
                ..cap
            });
    }
    kosmeo_energy::create_with(input, &options, settings)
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

/// Stops with the usage line and why.
fn usage(why: &str) -> ! {
    eprintln!(
        "{why}
usage: work_probe [graphs folder] [preset,preset,...] [count]"
    );
    std::process::exit(2)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let count = args.iter().any(|a| a == "count");
    let rest: Vec<&String> = args.iter().filter(|a| *a != "count").collect();
    if rest.len() > 2 {
        usage("too many arguments");
    }
    let presets: Vec<Preset> = rest.get(1).map_or(COUNTING.to_vec(), |list| {
        list.split(',')
            .map(|name| {
                name.parse()
                    .unwrap_or_else(|_| usage(&format!("unknown preset {name}")))
            })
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
    if let Some(folder) = rest.first() {
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .unwrap_or_else(|e| usage(&format!("{folder}: {e}")))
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
    // The references' most work per move, per preset: the first two graphs, measured before any row is printed
    let reference: Vec<u64> = presets
        .iter()
        .map(|&preset| {
            graphs[..2]
                .iter()
                .filter_map(|(_, input)| run(input, preset, true).ok())
                .filter_map(|uncut| uncut.result().chosen.crossing_work)
                .max()
                .unwrap_or(0)
        })
        .collect();
    println!(
        "graph	preset	nodes	edges	work	over_ref	create_s	run_work	planned	cut	ms_per_move	run_s"
    );
    for (name, input) in &graphs {
        let n = input.node_count;
        for (p, &preset) in presets.iter().enumerate() {
            let built = matches!(preset, Preset::Focus | Preset::Grouped)
                && n > kosmeo_core::pairs::PLANNED_LIMIT;
            if !COUNTING.contains(&preset) || built {
                continue;
            }
            let row = format!("{name}	{}	{n}	{}", preset.name(), input.edges.len());
            let work = match run(input, preset, true) {
                Ok(uncut) => uncut.result().chosen.crossing_work.unwrap_or(0),
                Err(e) => {
                    // The message in the last column
                    println!("{row}	-	-	-	-	-	-	-	refused: {e}");
                    continue;
                }
            };
            #[allow(clippy::cast_precision_loss, reason = "a ratio for reading")]
            let over = work as f64 / reference[p].max(1) as f64;
            if count {
                println!("{row}	{work}	{over:.2}");
                continue;
            }
            let t = Instant::now();
            let mut engine = run(input, preset, false).expect("created above");
            let create = t.elapsed().as_secs_f64();
            let chosen = engine.result().chosen;
            let used = chosen.budget.expect("an energy run reports its budget");
            let t = Instant::now();
            let mut timed = 0;
            while timed < TIMED && t.elapsed().as_secs_f64() < SAMPLE_LIMIT {
                timed += 1;
                if engine.step(1).done {
                    break;
                }
            }
            let per_move = t.elapsed().as_secs_f64() / f64::from(timed.max(1));
            #[allow(clippy::cast_precision_loss, reason = "a time for reading")]
            let run_s = create + per_move * used.planned as f64;
            println!(
                "{row}	{work}	{over:.2}	{create:.2}	{}	{}	{}	{:.3}	{run_s:.0}",
                chosen.crossing_work.map_or("-".into(), |w| w.to_string()),
                used.planned,
                used.cut,
                per_move * 1e3,
            );
        }
    }
}
