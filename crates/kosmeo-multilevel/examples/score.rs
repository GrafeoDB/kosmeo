//! Scores drawn positions exported by another tool (grafeo-ui's ladder) with kosmeo's exact meters, so both sides count
//! the same: per file, crossings, node overlaps, nodes on edges and the median edge, as drawn. The graph is rebuilt
//! from the shared ladder's generators (docs/test-graphs.md), so the file holds positions only.
//!
//! ```text
//! cargo run --release -p kosmeo-multilevel --example score -- FILE...
//! ```
//!
//! Each file is named `{label}-{family}-{nodes}-{edges}.txt` (family `gnm` or `clustered`) and holds one line per node,
//! in the generator's node order: `x y r`, the node's centre and drawn radius in stage pixels after the caller's fit.
//!
//! - **Crossings:** pairs of edges that cross, not sharing an end.
//! - **Overlaps:** pairs of node circles that intersect.
//! - **Nodes on edges:** a node's circle cut by an edge it isn't an end of.

use kosmeo_core::budget::Budget;
use kosmeo_core::measure::{crossings, drawn_overlaps};
use kosmeo_core::{Graph, GraphInput, math};
use kosmeo_test_graphs::{clustered, gnm};

fn main() {
    println!(
        "| label | family | nodes / edges | crossings | overlaps | nodes on edges | median edge px |"
    );
    println!("| --- | --- | --- | ---: | ---: | ---: | ---: |");
    for path in std::env::args().skip(1) {
        let name = std::path::Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("a file name");
        // {label}-{family}-{nodes}-{edges}, the label free to hold dashes itself
        let parts: Vec<&str> = name.rsplitn(4, '-').collect();
        let [edges, nodes, family, label] = parts[..] else {
            panic!("{name}: expected {{label}}-{{family}}-{{nodes}}-{{edges}}");
        };
        let (nodes, edges): (u32, u32) = (
            nodes.parse().expect("a node count"),
            edges.parse().expect("an edge count"),
        );
        let list = match family {
            "gnm" => gnm(nodes, edges),
            "clustered" => clustered(nodes, edges).edges,
            other => panic!("{name}: unknown family {other}"),
        };
        let text = std::fs::read_to_string(&path).expect("a readable file");
        let rows: Vec<[f64; 3]> = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                let mut values = line
                    .split_whitespace()
                    .map(|v| v.parse::<f64>().expect("a number"));
                let mut next = || values.next().expect("x y r");
                [next(), next(), next()]
            })
            .collect();
        assert_eq!(rows.len(), nodes as usize, "{name}: one line per node");
        let p: Vec<[f64; 2]> = rows.iter().map(|r| [r[0], r[1]]).collect();
        let graph = Graph::new(&GraphInput::new(nodes, list));
        let mut budget = Budget::unlimited();
        let radius: Vec<f64> = rows.iter().map(|r| r[2]).collect();
        let (clashes, hits) = drawn_overlaps(&p, &radius, &graph.edges());
        let edge_list = graph.edges();
        let crossed = crossings(&p, &edge_list, &mut budget).unwrap_or(0);
        let mut lengths: Vec<f64> = edge_list
            .iter()
            .map(|&[a, b]| {
                let (a, b) = (a as usize, b as usize);
                math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1])
            })
            .collect();
        lengths.sort_by(f64::total_cmp);
        let median = lengths.get(lengths.len() / 2).copied().unwrap_or(0.0);
        println!(
            "| {label} | {family} | {nodes} / {edges} | {crossed} | {clashes} | {hits} | {median:.1} |"
        );
    }
}
