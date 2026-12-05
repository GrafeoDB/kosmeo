//! Scratch: lay out the lab's sample graph with the README presets and print positions as JSON.
use kosmeo::{GraphInput, LayoutOptions, Preset};

fn main() {
    let sample = kosmeo_test_graphs::lab().swap_remove(0).input;
    let graph = GraphInput::new(sample.node_count, sample.edges);
    for preset in [Preset::Kosmeo, Preset::Classic] {
        let result = kosmeo::layout(&graph, &LayoutOptions::preset(preset)).expect("layout");
        println!("=== {preset:?} ===");
        let v: Vec<String> = result.positions.iter().map(|p| format!("{p:.4}")).collect();
        println!("[{}]", v.join(","));
    }
}
