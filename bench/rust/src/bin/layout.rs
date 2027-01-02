//! One native layout as a process: `layout GRAPH OUT PRESET DIMENSIONS SEED`, kosmeo's defaults without the measures
//! (no other library takes them). `plain tree` is the preset `tree` as other tidy trees draw it. The harness times the
//! whole process, as it does Graphviz's.

use kosmeo::{GraphInput, LayoutOptions, Preset};
use kosmeo_bench::{GraphFile, read_graph, write_positions};
use kosmeo_core::options::{Dimensions, Switch, TreeStyle};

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
    let plain = preset == "plain tree";
    let name = if plain { "tree" } else { preset };
    let mut options = LayoutOptions {
        dimensions: if dimensions == "3" {
            Dimensions::Three
        } else {
            Dimensions::Two
        },
        seed: seed.parse().expect("a seed"),
        measures: Some(false),
        ..LayoutOptions::preset(name.parse::<Preset>().expect("a preset"))
    };
    // One row per level, without rows of subtrees or stacked leaves
    if plain {
        options.tree_style = TreeStyle::Tidy;
        options.subtree_rows = Switch::Off;
        options.leaf_stacking = Switch::Off;
    }
    let mut input = GraphInput::new(nodes, edges);
    // The other presets take no groups
    if preset == "grouped" {
        input.group = groups;
    }
    let result = kosmeo::layout(&input, &options).expect("it lays out");
    write_positions(out, result.positions);
}
