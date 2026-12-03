//! Prints the published vectors of docs/test-graphs.md for one size: the first ten edges of both families, their
//! hashes, the clustered family's loops and repeated pairs, its first ten labels and its label counts.
//!
//! ```text
//! cargo run --release -p kosmeo-test-graphs --example vectors -- 20000 80000
//! ```

use kosmeo_test_graphs::{clustered, clustered_hash, gnm, gnm_hash};

fn main() {
    let args: Vec<u32> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("nodes and edges"))
        .collect();
    let (nodes, edges) = (args[0], args[1]);
    let g = gnm(nodes, edges);
    let ten: Vec<String> = g[..10].iter().map(|[a, b]| format!("{a}-{b}")).collect();
    println!("gnm first ten: {}", ten.join(" | "));
    println!("gnm hash: {:016x}", gnm_hash(&g));
    let c = clustered(nodes, edges);
    let ten: Vec<String> = c.edges[..10]
        .iter()
        .zip(&c.kinds)
        .map(|([a, b], kind)| format!("{a}>{b} {}", &kind.name()[..1]))
        .collect();
    println!("clustered first ten: {}", ten.join(" | "));
    println!("clustered hash: {:016x}", clustered_hash(&c));
    let loops = c.edges.iter().filter(|[a, b]| a == b).count();
    let distinct: std::collections::HashSet<_> = c.edges.iter().collect();
    let repeats = c.edges.len() - distinct.len();
    println!("clustered loops {loops} repeats {repeats}");
    println!("clustered first ten labels: {:?}", &c.labels[..10]);
    let mut counts = [0_u32; 10];
    for &l in &c.labels {
        counts[usize::from(l)] += 1;
    }
    println!("clustered label counts: {counts:?}");
}
