//! egraph's native layouts as a process, timed as kosmeo's is: `egraph GRAPH OUT SOLVER DIMENSIONS SEED`. Each solver
//! runs with its defaults from a PivotMDS start, as egraph's documentation runs them.

use egraph::layout::OrtmannSparseStressConfig;
use egraph::prelude::*;
use kosmeo_bench::{GraphFile, read_graph, write_positions};

/// The run in one kind of layout, 2D or 3D: the solvers are generic over it, but its traits are egraph's own.
macro_rules! draw {
    ($layout:ty, $graph:expr, $solver:expr, $seed:expr) => {{
        let (graph, seed) = ($graph, $seed);
        let pivots = graph.num_nodes().min(50);
        let start = PivotMdsConfig::new()
            .with_num_pivots(pivots)
            .with_seed(seed);
        let mut layout: $layout = PivotMds::<$layout>::from_config(graph, start).generate()?;
        match $solver {
            "full-sgd" => {
                _ = SgdSolver::full(graph, SgdScheduleConfig::default(), seed)?.run(&mut layout)?
            }
            "sparse-sgd" => {
                let config = OrtmannSparseStressConfig::new().with_seed(seed);
                _ = SgdSolver::ortmann_sparse_stress(graph, config)?.run(&mut layout)?;
            }
            "forceatlas2" => {
                let config = ForceAtlas2Config::new().with_seed(seed);
                _ = ForceAtlas2Solver::<$layout>::new(graph, config)?.run(&mut layout)?;
            }
            other => panic!("no solver {other}"),
        }
        layout.to_interleaved()
    }};
}

fn main() -> Result<(), CoreError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [graph, out, solver, dimensions, seed] = args.as_slice() else {
        panic!("egraph GRAPH OUT SOLVER DIMENSIONS SEED");
    };
    let seed: u64 = seed.parse().expect("a seed");
    let GraphFile { nodes, edges, .. } = read_graph(graph);
    let edges: Vec<(u32, u32)> = edges.iter().map(|&[a, b]| (a, b)).collect();
    let graph = &Graph::<f64>::from_unweighted_edges(nodes as usize, &edges, false, false)?;
    let positions = if dimensions == "3" {
        draw!(Layout3d<f64>, graph, solver.as_str(), seed)
    } else {
        draw!(Layout2d<f64>, graph, solver.as_str(), seed)
    };
    #[allow(
        clippy::cast_possible_truncation,
        reason = "every library's positions are scored in f32"
    )]
    write_positions(out, positions.into_iter().map(|v| v as f32));
    Ok(())
}
