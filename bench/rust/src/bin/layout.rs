//! One native layout as a process: `layout GRAPH OUT PRESET DIMENSIONS SEED`, kosmeo's defaults without the measures
//! (no other library takes them). The harness times the whole process, as it does Graphviz's.

use kosmeo::{GraphInput, LayoutOptions, Preset};
use kosmeo_bench::{read_graph, write_positions};
use kosmeo_core::options::Dimensions;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [graph, out, preset, dimensions, seed] = args.as_slice() else {
        panic!("layout GRAPH OUT PRESET DIMENSIONS SEED");
    };
    let (nodes, edges) = read_graph(graph);
    let options = LayoutOptions {
        dimensions: if dimensions == "3" {
            Dimensions::Three
        } else {
            Dimensions::Two
        },
        seed: seed.parse().expect("a seed"),
        measures: Some(false),
        ..LayoutOptions::preset(preset.parse::<Preset>().expect("a preset"))
    };
    let result = kosmeo::layout(&GraphInput::new(nodes, edges), &options).expect("it lays out");
    write_positions(out, result.positions);
}
