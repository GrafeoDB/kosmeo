//! Network simplex against longest path on random DAGs, for the node limit of `layers::SIMPLEX_UP_TO`: per size, each
//! one's time and total edge span (layers crossed, summed over the edges), and network simplex stopped after 2, 5 and
//! 10 exchanges per node. Full network simplex runs up to 3,000 nodes.
//!
//! ```text
//! cargo run --release -p kosmeo-layered --example layer_limit
//! ```

use std::fmt::Write as _;
use std::time::Instant;

use kosmeo_core::rng::Rng;

fn main() {
    println!(
        "| nodes | edges | longest path ms | span | network simplex ms | span | 2n ms | span | 5n ms | span | 10n ms | span |"
    );
    println!(
        "| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    );
    for n in [250_usize, 500, 1_000, 2_000, 3_000, 5_000, 10_000] {
        let mut rng = Rng::new(11);
        // Two edges per node, from lower to higher index: acyclic
        let edges: Vec<[u32; 2]> = (0..2 * n)
            .filter_map(|_| {
                let (a, b) = (rng.below(n), rng.below(n));
                (a != b).then(|| {
                    [
                        u32::try_from(a.min(b)).expect("small"),
                        u32::try_from(a.max(b)).expect("small"),
                    ]
                })
            })
            .collect();
        let span = |layer: &[u32]| -> u64 {
            edges
                .iter()
                .map(|&[a, b]| u64::from(layer[b as usize] - layer[a as usize]))
                .sum()
        };
        let clock = Instant::now();
        let longest = kosmeo_layered::layers::longest(n, &edges);
        let longest_ms = clock.elapsed().as_secs_f64() * 1000.0;
        let full = if n <= 3_000 {
            let clock = Instant::now();
            let simplex = kosmeo_layered::layers::simplex(n, &edges);
            let ms = clock.elapsed().as_secs_f64() * 1000.0;
            format!("{ms:.1} | {}", span(&simplex))
        } else {
            "- | -".to_owned()
        };
        let mut capped = String::new();
        for per in [2, 5, 10] {
            let clock = Instant::now();
            let layer = kosmeo_layered::layers::simplex_capped(n, &edges, per * n);
            let ms = clock.elapsed().as_secs_f64() * 1000.0;
            _ = write!(capped, " {ms:.1} | {} |", span(&layer));
        }
        println!(
            "| {n} | {} | {longest_ms:.1} | {} | {full} |{capped}",
            edges.len(),
            span(&longest),
        );
    }
}
