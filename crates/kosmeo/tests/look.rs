//! The look rule (Steven, 2026-12-19): under `detail: "auto"` no preset reports being drawn as another, on the
//! test-graph families at 400 and 1,200 nodes and a grid, in 2D and 3D, with one named exception.

#![cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]

use kosmeo::{Detail, Dimensions, GraphInput, LayoutError, LayoutOptions, Preset};
use kosmeo_test_graphs::{clustered, communities, dag, deep_tree, gnm};

/// A 40 by 30 grid.
fn grid() -> GraphInput {
    let mut edges = Vec::new();
    for v in 0..1_200 {
        if v % 40 != 39 {
            edges.push([v, v + 1]);
        }
        if v + 40 < 1_200 {
            edges.push([v, v + 40]);
        }
    }
    GraphInput::new(1_200, edges)
}

fn graphs() -> Vec<(String, GraphInput)> {
    let mut out = Vec::new();
    for n in [400, 1_200] {
        let (edges, types) = communities(n, 3 * n);
        out.extend([
            (format!("gnm {n}"), GraphInput::new(n, gnm(n, 4 * n))),
            (
                format!("clustered {n}"),
                GraphInput::new(n, clustered(n, 4 * n).edges),
            ),
            (format!("deep tree {n}"), GraphInput::new(n, deep_tree(n))),
            (format!("dag {n}"), GraphInput::new(n, dag(n))),
            (
                format!("communities {n}"),
                GraphInput {
                    node_type: Some(types),
                    ..GraphInput::new(n, edges)
                },
            ),
        ]);
    }
    out.push(("grid 40 by 30".to_owned(), grid()));
    out
}

#[test]
fn no_preset_under_auto_is_drawn_as_another() {
    let mut another = Vec::new();
    for (graph, input) in graphs() {
        for &preset in Preset::ALL {
            for dimensions in [Dimensions::Two, Dimensions::Three] {
                let options = LayoutOptions {
                    detail: Detail::Auto,
                    dimensions,
                    ..LayoutOptions::preset(preset)
                };
                let name = preset.name_in(dimensions);
                // `drawn_as` is set at create; a preset refusing a graph is not a look change
                let run = match kosmeo::create_layout(&input, &options) {
                    Ok(run) => run,
                    Err(LayoutError::Unsupported { .. } | LayoutError::NotImplemented { .. }) => {
                        continue;
                    }
                    Err(error) => panic!("{name} on {graph}: {error}"),
                };
                let drawn = run.result().drawn_as;
                // `springs` is drawn as `classic` from exact_below (1,000) nodes until it gets a path of its own
                let excepted = preset == Preset::Springs && input.node_count >= options.exact_below;
                if drawn != name && !excepted {
                    another.push(format!("{name} on {graph} is drawn as {drawn}"));
                }
            }
        }
    }
    assert!(another.is_empty(), "{another:#?}");
}
