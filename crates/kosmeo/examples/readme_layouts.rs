//! Scratch: lay out the lab's sample graph with the README presets and print positions as JSON.
use kosmeo::{GraphInput, LayoutOptions, Preset};

fn main() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/examples/sample_edges.txt"
    ))
    .expect("edges");
    let edges: Vec<[u32; 2]> = text
        .lines()
        .map(|l| {
            let mut it = l.split_whitespace().map(|w| w.parse::<u32>().unwrap());
            [it.next().unwrap(), it.next().unwrap()]
        })
        .collect();
    let n = edges.iter().flatten().max().map_or(0, |&m| m + 1);
    let graph = GraphInput::new(n, edges);
    for preset in [Preset::Kosmeo, Preset::Spectral, Preset::Classic] {
        let result = kosmeo::layout(&graph, &LayoutOptions::preset(preset)).expect("layout");
        println!("=== {preset:?} ===");
        let v: Vec<String> = result.positions.iter().map(|p| format!("{p:.4}")).collect();
        println!("[{}]", v.join(","));
    }
}
