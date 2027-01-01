//! One native layout as a process: `layout GRAPH OUT PRESET DIMENSIONS SEED`, kosmeo's defaults without the measures
//! (no other library takes them). The harness times the whole process, as it does Graphviz's.

use kosmeo::{GraphInput, LayoutOptions, Preset};
use kosmeo_bench::{GraphFile, read_graph, write_positions};
use kosmeo_core::options::Dimensions;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [graph, out, preset, dimensions, seed] = args.as_slice() else {
        panic!("layout GRAPH OUT PRESET DIMENSIONS SEED");
    };
    let GraphFile {
        nodes,
        edges,
        groups,
    } = read_graph(graph);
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
    let mut input = GraphInput::new(nodes, edges);
    // The other presets take no groups
    if preset == "grouped" {
        input.group = groups;
    }
    let result = kosmeo::layout(&input, &options).expect("it lays out");
    write_positions(out, result.positions);
}
