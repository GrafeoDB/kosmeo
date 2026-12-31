//! What the harness's programs share: the graph files and the raw position files.

use serde_json::{Value, json};
use std::fs;

/// The nodes and edges of a graph file: `{"nodes": n, "edges": [a, b, a, b, ...]}`.
///
/// # Panics
///
/// If the file isn't one `graphs` wrote.
#[must_use]
pub fn read_graph(path: &str) -> (u32, Vec<[u32; 2]>) {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let graph: Value = serde_json::from_str(&text).expect("a graph file is JSON");
    let number = |v: &Value| u32::try_from(v.as_u64().expect("an index")).expect("fits in u32");
    let ends: Vec<u32> = graph["edges"]
        .as_array()
        .expect("edges")
        .iter()
        .map(number)
        .collect();
    (number(&graph["nodes"]), ends.as_chunks().0.to_vec())
}

/// Reads the group of each node from a graph file: its `groups`, `None` where the graph has none.
///
/// # Panics
///
/// If the file isn't one `graphs` wrote.
#[must_use]
pub fn read_groups(path: &str) -> Option<Vec<u32>> {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut graph: Value = serde_json::from_str(&text).expect("a graph file is JSON");
    serde_json::from_value(graph["groups"].take()).expect("a group per node, or none")
}

/// Writes a graph file, with the group of each node where the graph has groups.
///
/// # Panics
///
/// If the folder doesn't exist.
pub fn write_graph(path: &str, nodes: u32, edges: &[[u32; 2]], groups: Option<&[u32]>) {
    let mut graph = json!({ "nodes": nodes, "edges": edges.as_flattened() });
    if let Some(groups) = groups {
        graph["groups"] = json!(groups);
    }
    fs::write(path, graph.to_string()).unwrap_or_else(|e| panic!("{path}: {e}"));
}

/// The positions of a raw file: little-endian `f32`, `dims` a node.
///
/// # Panics
///
/// If the file can't be read.
#[must_use]
pub fn read_positions(path: &str) -> Vec<f64> {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f64::from(f32::from_le_bytes(*b)))
        .collect()
}

/// Writes a raw position file.
///
/// # Panics
///
/// If the folder doesn't exist.
pub fn write_positions(path: &str, positions: impl IntoIterator<Item = f32>) {
    let bytes: Vec<u8> = positions.into_iter().flat_map(f32::to_le_bytes).collect();
    fs::write(path, bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
}
