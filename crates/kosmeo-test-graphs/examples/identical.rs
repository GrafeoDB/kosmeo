//! Writes the cases of the cross-platform check (design section 11): per case its graph and the FNV-1a 64 hash of the
//! result's positions (each f32 as its little-endian bytes), for `scripts/check-identical.ts` to compare against WASM.
//! Two warm cases follow on a 300-node graph: an expansion (20 new nodes off node 0, the old nodes pinned, anchor 0)
//! and a slider change (the same graph at edge length 70, nothing pinned). Their files add a `previous` section (each
//! f32 as its bits in hex, so both sides read the same values) and a `pinned` section; the index line adds
//! `key=value` options.
//!
//! Every hash must equal the one pinned in `examples/identical-hashes.txt` (`file hash` per case, in case order): a
//! case that differs, or is missing or new, fails the run after the cases are written. `--pin` writes the hashes of this
//! run as the pinned ones instead, for a change that moves a layout on purpose.
//!
//! ```text
//! cargo run --release -p kosmeo-test-graphs --example identical -- DIR [--pin]
//! ```

#[allow(
    dead_code,
    reason = "the cases load single recipes, not the whole folder"
)]
#[path = "common/recipe.rs"]
mod recipe;

use std::fmt::Write as _;

use kosmeo::{GraphInput, LayoutOptions};
use kosmeo_test_graphs::{SAMPLE, clustered, fnv1a, gnm};

/// Writes a case's file: edges, captions, and for a warm case `previous` (f32 bits in hex) and `pinned`.
fn write_case(
    path: &str,
    edges: &[[u32; 2]],
    captions: &[[f32; 2]],
    previous: Option<&[f32]>,
    pinned: Option<&[bool]>,
) {
    let mut text = String::new();
    for [a, b] in edges {
        _ = writeln!(text, "{a} {b}");
    }
    text.push_str("captions\n");
    for [w, h] in captions {
        _ = writeln!(text, "{w} {h}");
    }
    if let Some(previous) = previous {
        text.push_str("previous\n");
        for x in previous {
            _ = writeln!(text, "{:08x}", x.to_bits());
        }
    }
    if let Some(pinned) = pinned {
        text.push_str("pinned\n");
        for &pin in pinned {
            _ = writeln!(text, "{}", u8::from(pin));
        }
    }
    std::fs::write(path, text).expect("the directory exists");
}

/// grafeo-ui's home sample as its 2D view requests it (34 nodes, 67 edges, node sizes and captions in pixels): `classic`
/// in a 1380 by 796 frame, seed 7, edge length 55.
const HOME_SIZES: [f32; 34] = [
    9.5, 8.674234, 8.354102, 8.0, 7.5980763, 8.354102, 8.0, 8.354102, 8.968627, 7.5980763,
    7.5980763, 8.0, 8.354102, 8.354102, 8.0, 7.5980763, 7.5980763, 7.5980763, 8.968627, 8.354102,
    8.674234, 7.5980763, 7.5980763, 6.5, 9.2426405, 8.0, 8.354102, 7.1213202, 7.5980763, 7.1213202,
    6.5, 6.5, 6.5, 6.5,
];
const HOME_CAPTIONS: [[f32; 2]; 34] = [
    [43.0, 14.0],
    [49.0, 14.0],
    [37.0, 14.0],
    [31.0, 14.0],
    [31.0, 14.0],
    [37.0, 14.0],
    [55.0, 14.0],
    [49.0, 14.0],
    [31.0, 14.0],
    [37.0, 14.0],
    [37.0, 14.0],
    [25.0, 14.0],
    [37.0, 14.0],
    [37.0, 14.0],
    [31.0, 14.0],
    [13.0, 14.0],
    [25.0, 14.0],
    [19.0, 14.0],
    [61.0, 14.0],
    [31.0, 14.0],
    [37.0, 14.0],
    [37.0, 14.0],
    [61.0, 14.0],
    [49.0, 14.0],
    [55.0, 14.0],
    [79.0, 14.0],
    [61.0, 14.0],
    [55.0, 14.0],
    [79.0, 14.0],
    [55.0, 14.0],
    [31.0, 14.0],
    [73.0, 14.0],
    [31.0, 14.0],
    [109.0, 14.0],
];

/// A preset, or a recipe from `recipes/` by name: its options, the preset to name on the index line and the recipe's
/// options as `key=value` words for it.
fn options_of(word: &str) -> (LayoutOptions, String, String) {
    match LayoutOptions::named(word) {
        Ok(options) => (options, word.to_owned(), String::new()),
        Err(_) => {
            let recipe = recipe::load(word);
            let options = recipe::options_of(&recipe).expect("the recipe's options");
            (
                options,
                recipe.preset.name().to_owned(),
                recipe::words(&recipe),
            )
        }
    }
}

fn hash(positions: &[f32]) -> u64 {
    let bytes: Vec<u8> = positions.iter().flat_map(|x| x.to_le_bytes()).collect();
    fnv1a(&bytes)
}

#[allow(clippy::cast_precision_loss, reason = "short names")]
fn captions_of(nodes: u32) -> Vec<[f32; 2]> {
    (0..nodes)
        .map(|i| [6.0 * i.to_string().len() as f32, 12.0])
        .collect()
}

/// `options` in 3D at edge length 20, as the pins cases in space run.
/// The coarse cases' graph: a 40 by 25 grid.
fn coarse_grid() -> Vec<[u32; 2]> {
    let mut edges = Vec::new();
    for v in 0..1_000 {
        if v % 40 != 39 {
            edges.push([v, v + 1]);
        }
        if v + 40 < 1_000 {
            edges.push([v, v + 40]);
        }
    }
    edges
}

/// [`coarse_grid`] with 24 long chords across it, which the refinement leaves crossing the grid: the coarse path's
/// untangling moves their ends.
fn coarse_chords() -> Vec<[u32; 2]> {
    let mut edges = coarse_grid();
    for i in 0..24 {
        let a = i * 41 % 1_000;
        edges.push([a, (a + 500 + i * 7) % 1_000]);
    }
    edges
}

fn in_space(options: LayoutOptions) -> LayoutOptions {
    LayoutOptions {
        dimensions: kosmeo::Dimensions::Three,
        edge_length: 20.0,
        ..options
    }
}

/// A case of `preset` from `previous` with `pins`, one per node: its file, and its index line; `space` for 3D at edge
/// length 20 ([`in_space`]).
fn pinned_case(
    dir: &str,
    name: &str,
    preset: &str,
    edges: &[[u32; 2]],
    previous: Vec<f32>,
    pins: Vec<bool>,
    space: bool,
) -> String {
    let count = u32::try_from(pins.len()).expect("a few hundred nodes");
    let captions = captions_of(count);
    write_case(
        &format!("{dir}/{name}"),
        edges,
        &captions,
        Some(&previous),
        Some(&pins),
    );
    let base = LayoutOptions::named(preset).expect("a known preset");
    let options = LayoutOptions {
        previous: Some(previous),
        pinned: Some(pins),
        ..if space { in_space(base) } else { base }
    };
    let input = GraphInput {
        caption: Some(captions),
        ..GraphInput::new(count, edges.to_vec())
    };
    let result = kosmeo::layout(&input, &options).expect("the case lays out");
    let extras = if space {
        " dimensions=3 edgeLength=20"
    } else {
        ""
    };
    format!(
        "{name} {preset} {count} {:016x}{extras}\n",
        hash(&result.positions)
    )
}

fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("the directory to write the cases into");
    let pin = std::env::args().nth(2).as_deref() == Some("--pin");
    let cases: [(&str, &str, u32, Vec<[u32; 2]>); 6] = [
        ("spectral", "gnm", 60, gnm(60, 150)),
        ("springs", "gnm", 200, gnm(200, 500)),
        ("classic", "gnm", 1_000, gnm(1_000, 4_000)),
        ("classic", "clustered", 1_000, clustered(1_000, 4_000).edges),
        ("multilevel", "gnm", 1_000, gnm(1_000, 4_000)),
        // Past 20,000 nodes the last rounds of `stress` draw pivots of their own
        ("stress", "gnm", 20_100, gnm(20_100, 40_000)),
    ];
    let mut rng = kosmeo_core::rng::Rng::new(13);
    let tree: Vec<[u32; 2]> = (1..300_u32)
        .map(|v| [u32::try_from(rng.below(v as usize)).expect("below v"), v])
        .collect();
    let dag: Vec<[u32; 2]> = (0..450)
        .filter_map(|_| {
            let (a, b) = (rng.below(300), rng.below(300));
            (a != b).then(|| {
                [
                    u32::try_from(a.min(b)).expect("small"),
                    u32::try_from(a.max(b)).expect("small"),
                ]
            })
        })
        .collect();
    let mut rng = kosmeo_core::rng::Rng::new(17);
    let mut planned: Vec<[u32; 2]> = (1..200_u32)
        .map(|v| [u32::try_from(rng.below(v as usize)).expect("below v"), v])
        .collect();
    for _ in 0..40 {
        let (a, b) = (rng.below(200), rng.below(200));
        if a != b {
            planned.push([a, b].map(|x| u32::try_from(x).expect("small")));
        }
    }
    let dir = dir.as_str();
    let mut jobs: Vec<Box<dyn FnOnce() -> String + Send + '_>> = Vec::new();
    for (preset, family, nodes, edges) in cases {
        jobs.push(Box::new(move || {
            let mut index = String::new();
            let captions = captions_of(nodes);
            let name = format!("{preset}-{family}-{nodes}.txt");
            write_case(&format!("{dir}/{name}"), &edges, &captions, None, None);
            let input = GraphInput {
                caption: Some(captions),
                ..GraphInput::new(nodes, edges)
            };
            let (options, preset, extras) = options_of(preset);
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            _ = writeln!(
                index,
                "{name} {preset} {nodes} {:016x}{extras}",
                hash(&result.positions)
            );
            index
        }));
    }
    // The warm cases, from a cold classic layout of a 300-node graph
    let (nodes, extra) = (300_u32, 20_u32);
    let edges = gnm(nodes, 900);
    let cold = kosmeo::layout(
        &GraphInput {
            caption: Some(captions_of(nodes)),
            ..GraphInput::new(nodes, edges.clone())
        },
        &LayoutOptions::named("classic").expect("a known preset"),
    )
    .expect("the case lays out")
    .positions;
    let mut grown = edges.clone();
    grown.extend((nodes..nodes + extra).map(|v| [0, v]));
    let mut previous = cold.clone();
    previous.extend(std::iter::repeat_n(f32::NAN, 2 * extra as usize));
    let pinned: Vec<bool> = (0..nodes + extra).map(|v| v < nodes).collect();
    // The pins cases' copies, as the warm cases take theirs
    let (pins_edges, pins_grown) = (edges.clone(), grown.clone());
    let mut pins_previous = cold.clone();
    pins_previous.extend(std::iter::repeat_n(f32::NAN, 2 * extra as usize));
    let warm_cases = [
        (
            "classic-warm-expand-320.txt",
            nodes + extra,
            grown,
            previous,
            Some(pinned),
            Some(0),
            None,
        ),
        (
            "classic-warm-slider-300.txt",
            nodes,
            edges,
            cold,
            None,
            None,
            Some(70.0_f32),
        ),
    ];
    for (name, count, edges, previous, pinned, anchor, edge_length) in warm_cases {
        jobs.push(Box::new(move || {
            let mut index = String::new();
            let captions = captions_of(count);
            write_case(
                &format!("{dir}/{name}"),
                &edges,
                &captions,
                Some(&previous),
                pinned.as_deref(),
            );
            let defaults = LayoutOptions::named("classic").expect("a known preset");
            let options = LayoutOptions {
                previous: Some(previous),
                pinned,
                anchor,
                edge_length: edge_length.unwrap_or(defaults.edge_length),
                ..defaults
            };
            let input = GraphInput {
                caption: Some(captions),
                ..GraphInput::new(count, edges)
            };
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            let mut extras = String::new();
            if let Some(anchor) = anchor {
                _ = write!(extras, " anchor={anchor}");
            }
            if let Some(length) = edge_length {
                _ = write!(extras, " edgeLength={length}");
            }
            _ = writeln!(
                index,
                "{name} classic {count} {:016x}{extras}",
                hash(&result.positions)
            );
            index
        }));
    }
    // The layered engine: `tree` both ways, `radial`, `balloon` and `circle` on a random recursive tree, `layered`
    // and `circle` on a random DAG
    for (name, preset, edges) in [
        ("tree-tidy-300.txt", "tree-tidy", &tree),
        ("tree-compact-300.txt", "tree-compact", &tree),
        ("layered-dag-300.txt", "layered", &dag),
        ("radial-300.txt", "radial", &tree),
        ("balloon-300.txt", "balloon", &tree),
        ("circle-tree-300.txt", "circle", &tree),
        ("circle-dag-300.txt", "circle", &dag),
        // The 3D forms, on their 2D counterpart's graph
        ("ball-tree-300.txt", "ball", &tree),
        ("cone-300.txt", "cone", &tree),
        ("stack-dag-300.txt", "stack", &dag),
        ("onion-300.txt", "onion", &tree),
        ("bubble-300.txt", "bubble", &tree),
    ] {
        jobs.push(Box::new(move || {
            let mut index = String::new();
            let captions = captions_of(300);
            write_case(&format!("{dir}/{name}"), edges, &captions, None, None);
            let (options, preset, extras) = options_of(preset);
            let input = GraphInput {
                caption: Some(captions),
                ..GraphInput::new(300, edges.clone())
            };
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            _ = writeln!(
                index,
                "{name} {preset} 300 {:016x}{extras}",
                hash(&result.positions)
            );
            index
        }));
    }
    // `circle` with the lift on (`circleLift`): the nodes an edge skims moved off the ring
    let tree = &tree;
    jobs.push(Box::new(move || {
        let mut index = String::new();
        let name = "circle-lift-tree-300.txt";
        let captions = captions_of(300);
        write_case(&format!("{dir}/{name}"), tree, &captions, None, None);
        let options = LayoutOptions {
            circle_lift: true,
            ..LayoutOptions::named("circle").expect("a known preset")
        };
        let input = GraphInput {
            caption: Some(captions),
            ..GraphInput::new(300, tree.clone())
        };
        let result = kosmeo::layout(&input, &options).expect("the case lays out");
        _ = writeln!(
            index,
            "{name} circle 300 {:016x} circleLift=true",
            hash(&result.positions)
        );
        index
    }));
    // `kosmeo`'s coarse path, in 2D and 3D: a 40 by 25 grid is sparse, so it coarsens and is laid out on its coarse
    // graph, then refined by `classic`'s forces (a random graph coarsens dense and draws as `classic`)
    jobs.push(Box::new(move || {
        let mut index = String::new();
        let nodes = 1_000_u32;
        let edges = coarse_grid();
        let captions = captions_of(nodes);
        for (name, space) in [
            ("kosmeo-coarse-grid-1000.txt", false),
            ("kosmeo-3d-coarse-grid-1000.txt", true),
        ] {
            write_case(&format!("{dir}/{name}"), &edges, &captions, None, None);
            let base = LayoutOptions::named("kosmeo").expect("a known preset");
            let options = if space {
                LayoutOptions {
                    dimensions: kosmeo::Dimensions::Three,
                    edge_length: 20.0,
                    ..base
                }
            } else {
                base
            };
            let input = GraphInput {
                caption: Some(captions.clone()),
                ..GraphInput::new(nodes, edges.clone())
            };
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            assert!(
                result.drawn_reason.contains("on a coarse graph"),
                "{}",
                result.drawn_reason
            );
            let extra = if space {
                " dimensions=3 edgeLength=20"
            } else {
                ""
            };
            _ = writeln!(
                index,
                "{name} kosmeo {nodes} {:016x}{extra}",
                hash(&result.positions)
            );
        }
        index
    }));
    // `kosmeo`'s coarse path in 2D on a graph whose refined layout has crossings, so the untangling moves nodes
    jobs.push(Box::new(move || {
        let (name, nodes, edges) = ("kosmeo-coarse-chords-1000.txt", 1_000_u32, coarse_chords());
        let captions = captions_of(nodes);
        write_case(&format!("{dir}/{name}"), &edges, &captions, None, None);
        let input = GraphInput {
            caption: Some(captions),
            ..GraphInput::new(nodes, edges)
        };
        let options = LayoutOptions::named("kosmeo").expect("a known preset");
        let result = kosmeo::layout(&input, &options).expect("the case lays out");
        assert!(
            result.drawn_reason.contains("on a coarse graph"),
            "{}",
            result.drawn_reason
        );
        format!("{name} kosmeo {nodes} {:016x}\n", hash(&result.positions))
    }));
    // Leaf stacking: `tree` and `radial` on a folder-like tree (a root, 6 folders of 5 to 40 files, one subfolder)
    jobs.push(Box::new(move || {
        let mut index = String::new();
        let mut edges: Vec<[u32; 2]> = (1..=6).map(|f| [0, f]).collect();
        edges.push([1, 7]);
        let mut next = 8_u32;
        for (folder, files) in [(1, 40), (2, 5), (3, 12), (4, 25), (5, 8), (6, 30), (7, 18)] {
            for _ in 0..files {
                edges.push([folder, next]);
                next += 1;
            }
        }
        for preset in ["tree", "radial"] {
            let name = format!("{preset}-stacked-{next}.txt");
            write_case(
                &format!("{dir}/{name}"),
                &edges,
                &captions_of(next),
                None,
                None,
            );
            let options = LayoutOptions {
                leaf_stacking: kosmeo::Switch::Auto,
                ..LayoutOptions::named(preset).expect("a known preset")
            };
            let input = GraphInput {
                caption: Some(captions_of(next)),
                ..GraphInput::new(next, edges.clone())
            };
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            _ = writeln!(
                index,
                "{name} {preset} {next} {:016x} leafStacking=auto",
                hash(&result.positions)
            );
        }
        index
    }));
    // ---- 2.5D (track C): `hide` on a 300-node graph with node types A, B, C (node v has type v % 3) and edge types
    // X, Y (edge e has type 3 + e % 2), all names in `types`. A cold `auto` (the visible part alone, then the hidden
    // layer), node types B and C with edge type X hidden together, and node type B hidden over the cold classic layout
    // as `previous` (the warm start under the hide cap).
    jobs.push(Box::new(move || {
        let mut index = String::new();
        let (nodes, edges) = (300_u32, gnm(300, 900));
        let node_type: Vec<u32> = (0..nodes).map(|v| v % 3).collect();
        let edge_type: Vec<u32> = (0..900_u32).map(|e| 3 + e % 2).collect();
        let list = |values: &[u32]| {
            values
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        let typed = format!(
            " types=A,B,C,X,Y nodeType={} edgeType={}",
            list(&node_type),
            list(&edge_type)
        );
        let input = GraphInput {
            caption: Some(captions_of(nodes)),
            node_type: Some(node_type),
            edge_type: Some(edge_type),
            ..GraphInput::new(nodes, edges.clone())
        };
        let classic = LayoutOptions::named("classic").expect("a known preset");
        let cold = kosmeo::layout(&input, &classic)
            .expect("the case lays out")
            .positions;
        let cases = [
            (
                "classic-hide-auto-300.txt",
                "classic",
                None,
                kosmeo::Hide::Auto,
                " hide=auto",
            ),
            (
                "classic-hide-several-300.txt",
                "classic",
                None,
                kosmeo::Hide::Several {
                    node: vec![1, 2],
                    edge: vec![3],
                },
                r#" hide={"node":["B","C"],"edge":"X"}"#,
            ),
            (
                "classic-hide-warm-300.txt",
                "classic",
                Some(cold.clone()),
                kosmeo::Hide::Types {
                    node: Some(1),
                    edge: None,
                },
                r#" hide={"node":"B"} moveKind=hide"#,
            ),
            // An engine without a warm start: visible nodes stay at previous, hidden ones placed
            (
                "stress-hide-still-300.txt",
                "stress",
                Some(cold),
                kosmeo::Hide::Types {
                    node: Some(1),
                    edge: None,
                },
                r#" hide={"node":"B"} moveKind=hide"#,
            ),
        ];
        for (name, preset, previous, hide, extra) in cases {
            write_case(
                &format!("{dir}/{name}"),
                &edges,
                &captions_of(nodes),
                previous.as_deref(),
                None,
            );
            let options = LayoutOptions {
                hide,
                previous,
                move_kind: kosmeo::MoveKind::Hide,
                ..LayoutOptions::named(preset).expect("a known preset")
            };
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            _ = writeln!(
                index,
                "{name} {preset} {nodes} {:016x}{extra}{typed}",
                hash(&result.positions)
            );
        }
        // Drags with type B hidden, made before the first step (`drag=node,x,y`, replayed in order after create): node
        // 3 is visible, so the relax reopens around it at done; node 4 is hidden and stays where it is put
        let name = "classic-hide-drag-300.txt";
        write_case(
            &format!("{dir}/{name}"),
            &edges,
            &captions_of(nodes),
            None,
            None,
        );
        let options = LayoutOptions {
            hide: kosmeo::Hide::Types {
                node: Some(1),
                edge: None,
            },
            ..LayoutOptions::named("classic").expect("a known preset")
        };
        let mut run = kosmeo::create_layout(&input, &options).expect("the case lays out");
        let drags = [(3, 120.5_f32, -40.25_f32), (4, -60.0, 80.0)];
        for (node, x, y) in drags {
            run.drag(node, x, y).expect("classic drags");
        }
        while !run.step(1000).done {}
        let mut extra = String::new();
        for (node, x, y) in drags {
            _ = write!(extra, " drag={node},{x},{y}");
        }
        _ = writeln!(
            index,
            "{name} classic {nodes} {:016x} hide={{\"node\":\"B\"}}{extra}{typed}",
            hash(&run.result().positions)
        );
        index
    }));
    // ---- end of 2.5D (track C)
    // ---- planar start (track F): `kosmeo` and the `compact` and `smooth` recipes (`start: "planar"`) on a lab-size
    // graph with no start passed, so each platform computes the start itself.
    jobs.push(Box::new(move || {
        let mut index = String::new();
        let (nodes, edges) = (60_u32, gnm(60, 120));
        for preset in ["kosmeo", "compact", "smooth"] {
            let name = format!("{preset}-planar-gnm-{nodes}.txt");
            let captions = captions_of(nodes);
            write_case(&format!("{dir}/{name}"), &edges, &captions, None, None);
            let input = GraphInput {
                caption: Some(captions),
                ..GraphInput::new(nodes, edges.clone())
            };
            let (options, preset, extras) = options_of(preset);
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            _ = writeln!(
                index,
                "{name} {preset} {nodes} {:016x}{extras}",
                hash(&result.positions)
            );
        }
        index
    }));
    // ---- end of planar start (track F)
    // ---- Track D (3D on the force engine): `classic` with `dimensions: 3` on gnm 1,000 / 4,000, three floats a node;
    // edge length 20 against the default radius 7, so the room growth and the sphere projection both run ----
    jobs.push(Box::new(move || {
        let mut index = String::new();
        let (nodes, edges) = (1_000_u32, gnm(1_000, 4_000));
        let captions = captions_of(nodes);
        let name = "classic-3d-gnm-1000.txt";
        write_case(&format!("{dir}/{name}"), &edges, &captions, None, None);
        let options = LayoutOptions {
            dimensions: kosmeo::Dimensions::Three,
            edge_length: 20.0,
            ..LayoutOptions::named("classic").expect("a known preset")
        };
        let input = GraphInput {
            caption: Some(captions),
            ..GraphInput::new(nodes, edges)
        };
        let result = kosmeo::layout(&input, &options).expect("the case lays out");
        _ = writeln!(
            index,
            "{name} classic {nodes} {:016x} dimensions=3 edgeLength=20",
            hash(&result.positions)
        );
        index
    }));
    // 3D on clustered 1,000 / 4,000 too: `classic` (what grafeo-ui shows in 3D) and `multilevel`, whose spring forces
    // walk the Barnes-Hut tree per node, the path the containment guard changed
    for preset in ["classic", "multilevel"] {
        jobs.push(Box::new(move || {
            let mut index = String::new();
            let nodes = 1_000_u32;
            let edges = clustered(1_000, 4_000).edges;
            let captions = captions_of(nodes);
            let name = format!("{preset}-3d-clustered-1000.txt");
            write_case(&format!("{dir}/{name}"), &edges, &captions, None, None);
            let options = LayoutOptions {
                dimensions: kosmeo::Dimensions::Three,
                edge_length: 20.0,
                ..LayoutOptions::named(preset).expect("a known preset")
            };
            let input = GraphInput {
                caption: Some(captions),
                ..GraphInput::new(nodes, edges)
            };
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            _ = writeln!(
                index,
                "{name} {preset} {nodes} {:016x} dimensions=3 edgeLength=20",
                hash(&result.positions)
            );
            index
        }));
    }
    // `clear_overlaps` on the same graph: boxes with captions in the plane, and spheres the projection left meeting
    for (name, dimensions, extra) in [
        ("classic-clear-clustered-1000.txt", 2, ""),
        (
            "classic-3d-clear-clustered-1000.txt",
            3,
            " dimensions=3 edgeLength=20 project=false",
        ),
    ] {
        jobs.push(Box::new(move || {
            let mut index = String::new();
            let nodes = 1_000_u32;
            let edges = clustered(1_000, 4_000).edges;
            let captions = captions_of(nodes);
            write_case(&format!("{dir}/{name}"), &edges, &captions, None, None);
            let base = LayoutOptions {
                clear_overlaps: kosmeo::Switch::On,
                ..LayoutOptions::named("classic").expect("a known preset")
            };
            let options = if dimensions == 3 {
                LayoutOptions {
                    dimensions: kosmeo::Dimensions::Three,
                    edge_length: 20.0,
                    project: false,
                    ..base
                }
            } else {
                base
            };
            let input = GraphInput {
                caption: Some(captions),
                ..GraphInput::new(nodes, edges)
            };
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            assert_eq!(result.measures.node_overlaps, 0, "{name}");
            _ = writeln!(
                index,
                "{name} classic {nodes} {:016x} clearOverlaps=true{extra}",
                hash(&result.positions)
            );
            index
        }));
    }
    // `kosmeo`, `stress` and `springs` in 3D, their energy annealed in space: `kosmeo` below the band (3D Pivot MDS)
    // and above it (`classic`'s 3D result), `stress` and `springs` from 3D Pivot MDS
    for (name, preset, nodes, edges) in [
        ("kosmeo-3d-gnm-40.txt", "kosmeo", 40_u32, gnm(40, 80)),
        ("kosmeo-3d-gnm-200.txt", "kosmeo", 200, gnm(200, 500)),
        ("kosmeo-3d-gnm-1000.txt", "kosmeo", 1_000, gnm(1_000, 4_000)),
        ("stress-3d-gnm-100.txt", "stress", 100, gnm(100, 250)),
        ("springs-3d-gnm-100.txt", "springs", 100, gnm(100, 250)),
    ] {
        jobs.push(Box::new(move || {
            let mut index = String::new();
            let captions = captions_of(nodes);
            write_case(&format!("{dir}/{name}"), &edges, &captions, None, None);
            let options = LayoutOptions {
                dimensions: kosmeo::Dimensions::Three,
                edge_length: 20.0,
                ..LayoutOptions::named(preset).expect("a known preset")
            };
            let input = GraphInput {
                caption: Some(captions),
                ..GraphInput::new(nodes, edges)
            };
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            _ = writeln!(
                index,
                "{name} {preset} {nodes} {:016x} dimensions=3 edgeLength=20",
                hash(&result.positions)
            );
            index
        }));
    }
    // `kosmeo` on a graph whose coarse graph is dense: `classic`'s forces lay that out, and the overlaps are cleared
    jobs.push(Box::new(move || {
        let name = "kosmeo-dense-gnm-1000.txt";
        let (edges, captions) = (gnm(1_000, 4_000), captions_of(1_000));
        write_case(&format!("{dir}/{name}"), &edges, &captions, None, None);
        let input = GraphInput {
            caption: Some(captions),
            ..GraphInput::new(1_000, edges)
        };
        let options = LayoutOptions::named("kosmeo").expect("a known preset");
        let result = kosmeo::layout(&input, &options).expect("the case lays out");
        assert!(
            result.drawn_reason.contains("as it is dense"),
            "{}",
            result.drawn_reason
        );
        format!("{name} kosmeo 1000 {:016x}\n", hash(&result.positions))
    }));
    // ---- End of track D ----
    // `tree` in a wide frame turned to grow right (`treeDirection: auto`): a path of 120 with a leaf on each
    jobs.push(Box::new(move || {
        let mut index = String::new();
        let mut edges: Vec<[u32; 2]> = (0..119).map(|v| [v, v + 1]).collect();
        edges.extend((0..120).map(|v| [v, 120 + v]));
        let name = "tree-right-240.txt";
        write_case(
            &format!("{dir}/{name}"),
            &edges,
            &captions_of(240),
            None,
            None,
        );
        let input = GraphInput {
            caption: Some(captions_of(240)),
            ..GraphInput::new(240, edges.clone())
        };
        let options = LayoutOptions {
            frame: Some([1280.0, 800.0]),
            ..LayoutOptions::named("tree").expect("a known preset")
        };
        let result = kosmeo::layout(&input, &options).expect("the case lays out");
        assert_eq!(result.chosen.tree_direction, Some("right"));
        _ = writeln!(
            index,
            "{name} tree 240 {:016x} frameWidth=1280 frameHeight=800",
            hash(&result.positions)
        );
        index
    }));
    // ---- Track B: focus and grouped (energy engine) ----
    // One graph for both: a random recursive tree on 200 nodes plus 40 chords. `grouped` takes its communities (the
    // case file carries no groups); `focus` its top node by PageRank and rings by hops.
    let planned = &planned;
    // The 3D forms on the same graph: `islands` is `grouped` in 3D, `orbit` is `focus`
    for (name, preset) in [
        ("focus-200.txt", "focus"),
        ("grouped-200.txt", "grouped"),
        ("islands-200.txt", "islands"),
        ("orbit-200.txt", "orbit"),
    ] {
        jobs.push(Box::new(move || {
            let mut index = String::new();
            let captions = captions_of(200);
            write_case(&format!("{dir}/{name}"), planned, &captions, None, None);
            let input = GraphInput {
                caption: Some(captions),
                ..GraphInput::new(200, planned.clone())
            };
            let options = LayoutOptions::named(preset).expect("a known preset");
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            _ = writeln!(
                index,
                "{name} {preset} 200 {:016x}",
                hash(&result.positions)
            );
            index
        }));
    }
    // From 1,000 nodes `focus` and `grouped` are built in 2D as their 3D forms are (rings placed apart, groups laid out
    // with `classic` and placed apart)
    for (name, preset) in [("focus-1200.txt", "focus"), ("grouped-1200.txt", "grouped")] {
        jobs.push(Box::new(move || {
            let mut index = String::new();
            let edges = clustered(1_200, 3_000).edges;
            let captions = captions_of(1_200);
            write_case(&format!("{dir}/{name}"), &edges, &captions, None, None);
            let input = GraphInput {
                caption: Some(captions),
                ..GraphInput::new(1_200, edges)
            };
            let options = LayoutOptions::named(preset).expect("a known preset");
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            assert!(result.drawn_reason.contains("from 1,000 nodes"));
            _ = writeln!(
                index,
                "{name} {preset} 1200 {:016x}",
                hash(&result.positions)
            );
            index
        }));
    }
    // ---- end of track B ----
    // The work budget (T1): `budget: "auto"` named on a force preset, and a small number that cuts the run, so the
    // plan and the counted force evaluations match across platforms; the number in 3D and shared by built `grouped`
    for (name, preset, family, budget, dimensions) in [
        (
            "multilevel-budget-auto-1000.txt",
            "multilevel",
            clustered(1_000, 4_000).edges,
            kosmeo::WorkBudget::Auto,
            kosmeo::Dimensions::Two,
        ),
        (
            "classic-budget-cut-1000.txt",
            "classic",
            gnm(1_000, 4_000),
            kosmeo::WorkBudget::Units(2_000_000),
            kosmeo::Dimensions::Two,
        ),
        (
            "kosmeo-3d-budget-cut-1000.txt",
            "kosmeo",
            clustered(1_000, 4_000).edges,
            kosmeo::WorkBudget::Units(2_000_000),
            kosmeo::Dimensions::Three,
        ),
        (
            "grouped-budget-cut-1000.txt",
            "grouped",
            clustered(1_000, 4_000).edges,
            kosmeo::WorkBudget::Units(2_000_000),
            kosmeo::Dimensions::Two,
        ),
    ] {
        jobs.push(Box::new(move || {
            let mut index = String::new();
            let captions = captions_of(1_000);
            write_case(&format!("{dir}/{name}"), &family, &captions, None, None);
            let input = GraphInput {
                caption: Some(captions),
                ..GraphInput::new(1_000, family)
            };
            let options = LayoutOptions {
                budget,
                dimensions,
                ..LayoutOptions::named(preset).expect("a known preset")
            };
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            let used = result
                .chosen
                .budget
                .expect("a run that iterates reports its budget");
            assert_eq!(
                used.cut,
                budget != kosmeo::WorkBudget::Auto,
                "{name}: {used:?}"
            );
            let space = if dimensions == kosmeo::Dimensions::Three {
                "dimensions=3 "
            } else {
                ""
            };
            let extra = match budget {
                kosmeo::WorkBudget::Auto => "auto".to_owned(),
                kosmeo::WorkBudget::Units(units) => units.to_string(),
            };
            _ = writeln!(
                index,
                "{name} {preset} 1000 {:016x} {space}budget={extra}",
                hash(&result.positions)
            );
            index
        }));
    }
    // ---- `place: "new"`: 20 new nodes around node 0 of the 300-node graph above, every other node kept exactly, from
    // the cold classic layout; then the same with node type B hidden (types as in the 2.5D cases, the new nodes A and B
    // in turn), from the classic layout with B hidden ----
    jobs.push(Box::new(move || {
        let mut index = String::new();
        let (nodes, extra) = (300_u32, 20_u32);
        let edges = gnm(nodes, 900);
        let mut grown = edges.clone();
        grown.extend((nodes..nodes + extra).map(|v| [0, v]));
        let count = nodes + extra;
        let node_type: Vec<u32> = (0..count)
            .map(|v| if v < nodes { v % 3 } else { v % 2 })
            .collect();
        let edge_type: Vec<u32> = (0..900 + extra).map(|e| 3 + e % 2).collect();
        let list = |values: &[u32]| {
            values
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        let hide_b = kosmeo::Hide::Types {
            node: Some(1),
            edge: None,
        };
        let typed = format!(
            r#" hide={{"node":"B"}} types=A,B,C,X,Y nodeType={} edgeType={}"#,
            list(&node_type),
            list(&edge_type)
        );
        let base = |hide| {
            let input = GraphInput {
                caption: Some(captions_of(nodes)),
                node_type: Some(node_type[..nodes as usize].to_vec()),
                edge_type: Some(edge_type[..edges.len()].to_vec()),
                ..GraphInput::new(nodes, edges.clone())
            };
            let options = LayoutOptions {
                hide,
                ..LayoutOptions::named("classic").expect("a known preset")
            };
            let mut previous = kosmeo::layout(&input, &options)
                .expect("the case lays out")
                .positions;
            previous.resize(2 * count as usize, f32::NAN);
            previous
        };
        for (name, hide, extras) in [
            (
                "classic-place-new-320.txt",
                kosmeo::Hide::None,
                String::new(),
            ),
            ("classic-place-new-hide-320.txt", hide_b, typed),
        ] {
            let previous = base(hide.clone());
            write_case(
                &format!("{dir}/{name}"),
                &grown,
                &captions_of(count),
                Some(&previous),
                None,
            );
            let input = GraphInput {
                caption: Some(captions_of(count)),
                node_type: Some(node_type.clone()),
                edge_type: Some(edge_type.clone()),
                ..GraphInput::new(count, grown.clone())
            };
            let options = LayoutOptions {
                hide,
                previous: Some(previous),
                anchor: Some(0),
                place: kosmeo::Place::New,
                ..LayoutOptions::named("classic").expect("a known preset")
            };
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            assert_eq!(result.chosen.place, "new");
            _ = writeln!(
                index,
                "{name} classic {count} {:016x} anchor=0 place=new{extras}",
                hash(&result.positions)
            );
        }
        index
    }));
    // grafeo-ui's 2D view: framed, with pixel sizes and captions: `classic` (the frame turn of a force run) and the
    // default preset, so a moved default can't pass unnoticed
    for preset in ["classic", "kosmeo"] {
        jobs.push(Box::new(move || {
            let mut index = String::new();
            let name = format!("{preset}-home-framed-34.txt");
            write_case(
                &format!("{dir}/{name}"),
                &SAMPLE,
                &HOME_CAPTIONS,
                None,
                None,
            );
            let input = GraphInput {
                size: Some(HOME_SIZES.to_vec()),
                caption: Some(HOME_CAPTIONS.to_vec()),
                ..GraphInput::new(34, SAMPLE.to_vec())
            };
            let options = LayoutOptions {
                seed: 7,
                edge_length: 55.0,
                frame: Some([1380.0, 796.0]),
                ..LayoutOptions::named(preset).expect("a known preset")
            };
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            let sizes: Vec<String> = HOME_SIZES.iter().map(|x| format!("{x:?}")).collect();
            _ = writeln!(
                index,
                "{name} {preset} 34 {:016x} seed=7 edgeLength=55 frameWidth=1380 frameHeight=796 size={}",
                hash(&result.positions),
                sizes.join(",")
            );
            index
        }));
    }
    // grafeo-ui's 2.5D view of the home sample: the framed request above with `hide: "auto"` and its labels as types
    // (18 Person, 6 Company, 6 City, 4 AI; 21 KNOWS, 18 WORKS_AT, 18 LIVES_IN, 6 BASED_IN, 2 BUILT, 2 OWNS, in edge order)
    jobs.push(Box::new(move || {
        let mut index = String::new();
        let name = "classic-home-hide-auto-34.txt";
        write_case(&format!("{dir}/{name}"), &SAMPLE, &HOME_CAPTIONS, None, None);
        let runs = |counts: &[(u32, usize)]| -> Vec<u32> {
            counts
                .iter()
                .flat_map(|&(t, n)| std::iter::repeat_n(t, n))
                .collect()
        };
        let node_type = runs(&[(0, 18), (1, 6), (2, 6), (3, 4)]);
        let edge_type = runs(&[(4, 21), (5, 18), (6, 18), (7, 6), (8, 2), (9, 2)]);
        let list = |values: &[u32]| {
            values
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        let typed = format!(
            " types=Person,Company,City,AI,KNOWS,WORKS_AT,LIVES_IN,BASED_IN,BUILT,OWNS nodeType={} edgeType={}",
            list(&node_type),
            list(&edge_type)
        );
        let input = GraphInput {
            size: Some(HOME_SIZES.to_vec()),
            caption: Some(HOME_CAPTIONS.to_vec()),
            node_type: Some(node_type),
            edge_type: Some(edge_type),
            ..GraphInput::new(34, SAMPLE.to_vec())
        };
        let options = LayoutOptions {
            seed: 7,
            edge_length: 55.0,
            frame: Some([1380.0, 796.0]),
            hide: kosmeo::Hide::Auto,
            ..LayoutOptions::named("classic").expect("a known preset")
        };
        let result = kosmeo::layout(&input, &options).expect("the case lays out");
        let sizes: Vec<String> = HOME_SIZES.iter().map(|x| format!("{x:?}")).collect();
        _ = writeln!(
            index,
            "{name} classic 34 {:016x} seed=7 edgeLength=55 frameWidth=1380 frameHeight=796 size={} hide=auto{typed}",
            hash(&result.positions),
            sizes.join(",")
        );
        index
    }));
    // A length per edge (`edgeLengths`): `stress` over every pair and over pivots, and the annealing presets
    for (name, preset, space, nodes, edges) in [
        ("stress-lengths-200.txt", "stress", false, 200_u32, planned),
        (
            "stress-lengths-1200.txt",
            "stress",
            false,
            1_200,
            &clustered(1_200, 3_000).edges,
        ),
        ("stress-3d-lengths-200.txt", "stress", true, 200, planned),
        ("kosmeo-lengths-200.txt", "kosmeo", false, 200, planned),
        ("springs-3d-lengths-200.txt", "springs", true, 200, planned),
    ] {
        let edges = edges.clone();
        jobs.push(Box::new(move || {
            let captions = captions_of(nodes);
            write_case(&format!("{dir}/{name}"), &edges, &captions, None, None);
            let lengths: Vec<f32> = (0..edges.len())
                .map(|e| [1.0, 2.5, 0.3, 7.0][e % 4])
                .collect();
            let words: Vec<String> = lengths.iter().map(f32::to_string).collect();
            let input = GraphInput {
                caption: Some(captions),
                edge_lengths: Some(lengths),
                ..GraphInput::new(nodes, edges)
            };
            let mut options = LayoutOptions::named(preset).expect("a known preset");
            if space {
                options.dimensions = kosmeo::Dimensions::Three;
            }
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            format!(
                "{name} {preset} {nodes} {:016x}{} edgeLengths={}\n",
                hash(&result.positions),
                if space { " dimensions=3" } else { "" },
                words.join(",")
            )
        }));
    }
    // Pins on 2D `multilevel` and on `stress` in 2D and 3D: the warm cases' graph from a cold layout, every fourth
    // old node pinned and the new ones NaN; and `stress` over pivots on a clustered graph, its last 100 nodes new
    let pins: Vec<bool> = (0..nodes + extra)
        .map(|v| v < nodes && v % 4 == 0)
        .collect();
    for (name, preset) in [
        ("multilevel-pinned-320.txt", "multilevel"),
        ("stress-pinned-320.txt", "stress"),
    ] {
        let (edges, previous, pins) = (pins_grown.clone(), pins_previous.clone(), pins.clone());
        jobs.push(Box::new(move || {
            pinned_case(dir, name, preset, &edges, previous, pins, false)
        }));
    }
    jobs.push(Box::new(move || {
        let mut previous = kosmeo::layout(
            &GraphInput {
                caption: Some(captions_of(nodes)),
                ..GraphInput::new(nodes, pins_edges)
            },
            &in_space(LayoutOptions::named("stress").expect("a known preset")),
        )
        .expect("the case lays out")
        .positions;
        previous.extend(std::iter::repeat_n(f32::NAN, 3 * extra as usize));
        pinned_case(
            dir,
            "stress-3d-pinned-320.txt",
            "stress",
            &pins_grown,
            previous,
            pins,
            true,
        )
    }));
    jobs.push(Box::new(move || {
        let (count, kept) = (1_200_u32, 1_100_usize);
        let edges = clustered(count, 3_000).edges;
        let mut previous = kosmeo::layout(
            &GraphInput {
                caption: Some(captions_of(count)),
                ..GraphInput::new(count, edges.clone())
            },
            &LayoutOptions::named("stress").expect("a known preset"),
        )
        .expect("the case lays out")
        .positions;
        previous[2 * kept..].fill(f32::NAN);
        let pins = (0..count as usize)
            .map(|v| v < kept && v % 4 == 0)
            .collect();
        pinned_case(
            dir,
            "stress-pinned-1200.txt",
            "stress",
            &edges,
            previous,
            pins,
            false,
        )
    }));
    // A caller's gravity on `kosmeo`'s coarse path: at `classic`'s auto values, the coarse cases' bytes before 0.4.1
    jobs.push(Box::new(move || {
        let (nodes, edges) = (1_000_u32, coarse_grid());
        let captions = captions_of(nodes);
        let mut index = String::new();
        for (name, space, gravity) in [
            ("kosmeo-coarse-grid-1000-gravity.txt", false, 0.05),
            ("kosmeo-3d-coarse-grid-1000-gravity.txt", true, 0.2),
        ] {
            write_case(&format!("{dir}/{name}"), &edges, &captions, None, None);
            let base = LayoutOptions {
                gravity: Some(gravity),
                ..LayoutOptions::named("kosmeo").expect("a known preset")
            };
            let options = if space { in_space(base) } else { base };
            let input = GraphInput {
                caption: Some(captions.clone()),
                ..GraphInput::new(nodes, edges.clone())
            };
            let result = kosmeo::layout(&input, &options).expect("the case lays out");
            let extra = if space {
                " dimensions=3 edgeLength=20"
            } else {
                ""
            };
            _ = writeln!(
                index,
                "{name} kosmeo {nodes} {:016x}{extra} gravity={gravity}",
                hash(&result.positions)
            );
        }
        index
    }));
    let index: String = std::thread::scope(|scope| {
        let running: Vec<_> = jobs.into_iter().map(|job| scope.spawn(job)).collect();
        running
            .into_iter()
            .map(|run| run.join().expect("every case lays out"))
            .collect()
    });
    std::fs::write(format!("{dir}/expected.txt"), &index).expect("the directory exists");
    print!("{index}");
    let pinned_path = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/identical-hashes.txt");
    let hashes = index.lines().fold(String::new(), |mut out, line| {
        let words: Vec<&str> = line.split(' ').collect();
        _ = writeln!(out, "{} {}", words[0], words[3]);
        out
    });
    if pin {
        std::fs::write(pinned_path, &hashes).expect("the examples folder exists");
        eprintln!("pinned {} hashes in {pinned_path}", hashes.lines().count());
        return;
    }
    let pinned = std::fs::read_to_string(pinned_path).unwrap_or_default();
    let moved: Vec<String> = hashes
        .lines()
        .filter(|line| !pinned.lines().any(|p| p == *line))
        .map(|line| format!("now {line}"))
        .chain(
            pinned
                .lines()
                .filter(|p| !hashes.lines().any(|line| line == *p))
                .map(|p| format!("was {p}")),
        )
        .collect();
    if !moved.is_empty() {
        eprintln!("{}", moved.join("\n"));
        eprintln!(
            "FAIL: the hashes above differ from {pinned_path}; rerun with --pin if the move is meant"
        );
        std::process::exit(1);
    }
}
