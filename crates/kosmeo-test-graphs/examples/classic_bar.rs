//! `classic`, or another preset, with default options on every graph of a folder: crossings (in 3D as seen from the
//! default camera), node overlaps (in 3D spheres), the work units spent, the iterations, stress and a hash of the
//! output, one table row per graph. Run it before and after a change to the engine to compare the two.
//!
//! cargo run --release -p kosmeo-test-graphs --example classic_bar -- <dir> [seed] [preset] [dimensions]
//!
//! Each graph is a `.txt` file of `a b` per edge, then a line `captions` and one `width height` per node (the files
//! `identical` writes); only the number of captions is read, as the node count.

use kosmeo::{Dimensions, GraphInput, LayoutOptions, Preset};
use kosmeo_test_graphs::fnv1a;

fn main() {
    let dir = std::env::args().nth(1).expect("the folder of graphs");
    // An optional seed after the folder, to see how far the seed alone moves each measure
    let seed = std::env::args()
        .nth(2)
        .map_or(LayoutOptions::default().seed, |s| {
            s.parse().expect("a whole-number seed")
        });
    let preset = std::env::args().nth(3).map_or(Preset::Classic, |name| {
        name.parse().expect("a preset's name")
    });
    let space = match std::env::args().nth(4).as_deref() {
        None | Some("2") => false,
        Some("3") => true,
        Some(other) => panic!("2 or 3 dimensions, not {other}"),
    };
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("a readable folder")
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    println!(
        "| graph | nodes | edges | crossings | overlaps | units | iterations | stress | hash |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---|");
    for path in files {
        let text = std::fs::read_to_string(&path).expect("a readable graph");
        // The captions are sizes, not edges: the same two-number lines, so the marker has to part them
        let (pairs, captions) = text
            .split_once("captions")
            .expect("a captions line after the edges");
        let edges: Vec<[u32; 2]> = pairs
            .lines()
            .map(|l| {
                let mut ends = l.split(' ').map(|x| x.trim().parse().expect("a node"));
                [(); 2].map(|()| ends.next().expect("two ends"))
            })
            .collect();
        // A caption is two numbers; a warm case's `previous` and `pinned` sections follow
        let captions = captions.trim().lines().take_while(|l| l.contains(' '));
        let nodes = u32::try_from(captions.count()).expect("a u32 node count");
        let edge_count = edges.len();
        let input = GraphInput::new(nodes, edges);
        let mut run = kosmeo::create_layout(
            &input,
            &LayoutOptions {
                seed,
                dimensions: if space {
                    Dimensions::Three
                } else {
                    Dimensions::Two
                },
                ..LayoutOptions::preset(preset)
            },
        )
        .expect("it lays out");
        while !run.step(1000).done {}
        let iterations = run.progress().iterations;
        let result = run.result();
        let bytes: Vec<u8> = result
            .positions
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect();
        println!(
            "| {} | {nodes} | {edge_count} | {} | {} | {} | {iterations} | {} | {:016x} |",
            path.file_stem()
                .map_or_else(Default::default, |s| s.to_string_lossy()),
            if space {
                result.measures.view_crossings
            } else {
                result.measures.crossings
            },
            result.measures.node_overlaps,
            result.chosen.budget.map_or(0, |b| b.units),
            result.measures.stress,
            fnv1a(&bytes),
        );
    }
}
