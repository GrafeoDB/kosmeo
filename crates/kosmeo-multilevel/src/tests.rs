//! The engine's tests: determinism, the corners of section 12, the options, and quality on the lab's seven graphs.

use kosmeo_core::boxes::Boxes;
use kosmeo_core::engine::{Job, LevelJob, LevelRun, LevelState};
use kosmeo_core::geometry::Point;
use kosmeo_core::math;
use kosmeo_core::measure::hard_overlaps;
use kosmeo_core::{Dimensions, Graph, Hide, Hubs, LayoutResult, WorkBudget};

use super::*;
use crate::forces::fixed::{FixedClassic, LevelStop, Moved};
use crate::forces::fixed_spring::{FixedSpring, SPRING_LEVEL};
use crate::run::{DRAG_CAP, DRAG_HOPS};

const PRESETS: [Preset; 2] = [Preset::Classic, Preset::Multilevel];

fn run(input: &GraphInput, options: &LayoutOptions) -> LayoutResult {
    let mut engine = create(input, options).expect("the force presets are built");
    while !engine.step(1000).done {}
    engine.result()
}

fn points(result: &LayoutResult) -> Vec<Point> {
    result
        .positions
        .as_chunks::<2>()
        .0
        .iter()
        .map(|xy| [f64::from(xy[0]), f64::from(xy[1])])
        .collect()
}

/// A ring of `n` nodes with a chord every fifth node, captions on.
fn ringed(n: u32) -> GraphInput {
    let mut edges: Vec<[u32; 2]> = (0..n).map(|v| [v, (v + 1) % n]).collect();
    edges.extend((0..n).step_by(5).map(|v| [v, (v + n / 2) % n]));
    GraphInput {
        caption: Some(vec![[36.0, 12.0]; n as usize]),
        ..GraphInput::new(n, edges)
    }
}

/// The lab's seven graphs with their captions, and the crossings of the lab's reference force layout (networkx, grafeo-ui's
/// settings) and of Graphviz sfdp.
fn lab_graphs() -> Vec<(String, GraphInput, u32, u32)> {
    kosmeo_test_graphs::lab()
        .into_iter()
        .map(|graph| (graph.name, graph.input, graph.reference, graph.sfdp))
        .collect()
}

#[test]
fn the_same_seed_gives_the_same_positions() {
    let input = ringed(120);
    for preset in PRESETS {
        let options = LayoutOptions::preset(preset);
        let bits = |r: LayoutResult| r.positions.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(run(&input, &options)), bits(run(&input, &options)));
    }
}

#[test]
fn stepping_in_pieces_equals_one_run() {
    let input = ringed(150);
    for preset in PRESETS {
        let options = LayoutOptions::preset(preset);
        let whole = run(&input, &options).positions;
        let mut engine = create(&input, &options).expect("built");
        while !engine.step(7).done {}
        assert_eq!(engine.result().positions, whole, "{preset:?}");
    }
}

#[test]
fn positions_are_finite_and_clear_of_each_other_after_the_projection() {
    let input = ringed(60);
    let (graph, boxes) = (
        Graph::new(&input),
        Boxes::new(&input, &kosmeo_core::options::Tuning::DEFAULT),
    );
    for preset in PRESETS {
        let result = run(&input, &LayoutOptions::preset(preset));
        assert!(result.positions.iter().all(|x| x.is_finite()), "{preset:?}");
        assert_eq!(
            hard_overlaps(
                &points(&result),
                &graph,
                &boxes,
                &mut kosmeo_core::budget::Budget::unlimited()
            ),
            0,
            "{preset:?}"
        );
    }
}

#[test]
fn mean_edge_length_is_the_edge_length() {
    let input = ringed(80);
    for preset in PRESETS {
        let options = LayoutOptions {
            project: false,
            ..LayoutOptions::preset(preset)
        };
        let m = run(&input, &options).measures;
        assert!(
            (m.length_mean - 1.0).abs() < 1e-4,
            "{preset:?}: {}",
            m.length_mean
        );
    }
}

#[test]
fn disconnected_graphs_and_isolated_nodes_lay_out() {
    // Two rings and five isolated nodes
    let mut edges: Vec<[u32; 2]> = (0..30).map(|v| [v, (v + 1) % 30]).collect();
    edges.extend((30..70).map(|v| [v, if v == 69 { 30 } else { v + 1 }]));
    let input = GraphInput::new(75, edges);
    let (graph, boxes) = (
        Graph::new(&input),
        Boxes::new(&input, &kosmeo_core::options::Tuning::DEFAULT),
    );
    for preset in PRESETS {
        let result = run(&input, &LayoutOptions::preset(preset));
        let p = points(&result);
        assert!(result.positions.iter().all(|x| x.is_finite()), "{preset:?}");
        assert_eq!(
            hard_overlaps(
                &p,
                &graph,
                &boxes,
                &mut kosmeo_core::budget::Budget::unlimited()
            ),
            0,
            "{preset:?}"
        );
        // The components stay within a few dozen edge lengths of each other; without gravity or packing,
        // spring-electrical pushes them further apart
        let reach = if preset == Preset::Classic {
            40.0
        } else {
            60.0
        };
        let span = p
            .iter()
            .map(|q| q[0].abs().max(q[1].abs()))
            .fold(0.0, f64::max);
        assert!(span < reach * 55.0, "{preset:?}: {span}");
    }
}

#[test]
fn a_graph_without_edges_lays_out() {
    for preset in PRESETS {
        let result = run(
            &GraphInput::new(100, Vec::new()),
            &LayoutOptions::preset(preset),
        );
        assert!(result.positions.iter().all(|x| x.is_finite()), "{preset:?}");
        assert!(result.missed.is_empty(), "{preset:?}");
    }
}

#[test]
fn tiny_graphs_lay_out() {
    for preset in PRESETS {
        let options = LayoutOptions::preset(preset);
        assert_eq!(
            run(&GraphInput::new(0, Vec::new()), &options).positions,
            Vec::<f32>::new()
        );
        let one = run(&GraphInput::new(1, Vec::new()), &options).positions;
        assert!(
            one.len() == 2 && one.iter().all(|x| x.is_finite()),
            "{preset:?}"
        );
        let two = points(&run(&GraphInput::new(2, vec![[0, 1]]), &options));
        let d = math::hypot(two[0][0] - two[1][0], two[0][1] - two[1][1]);
        assert!((d - 55.0).abs() < 1e-3, "{preset:?}: {d}");
    }
}

#[test]
fn a_run_done_at_create_expects_no_iterations() {
    for preset in PRESETS {
        for input in [
            GraphInput::new(1, Vec::new()),
            GraphInput::new(5, Vec::new()),
        ] {
            let engine = create(&input, &LayoutOptions::preset(preset)).expect("built");
            assert_eq!(engine.progress().expected_iterations, Some(0), "{preset:?}");
        }
    }
}

#[test]
fn a_given_start_is_honoured() {
    let input = ringed(90);
    for preset in PRESETS {
        let options = LayoutOptions::preset(preset);
        let first = run(&input, &options);
        // From its own result a run barely moves
        let again = LayoutOptions {
            start: Start::Given(first.positions.clone()),
            ..options.clone()
        };
        let (p, q) = (points(&first), points(&run(&input, &again)));
        let moved = p
            .iter()
            .zip(&q)
            .map(|(a, b)| math::hypot(a[0] - b[0], a[1] - b[1]))
            .sum::<f64>()
            / p.len() as f64;
        assert!(moved < 0.5 * 55.0, "{preset:?}: {moved}");
        // One iteration from a given start stays near it
        let capped = LayoutOptions {
            max_iterations: Some(1),
            start: Start::Given(vec![0.0; 180]),
            ..options.clone()
        };
        assert_eq!(run(&input, &capped).measures.steps, 90, "{preset:?}");
        let short = LayoutOptions {
            start: Start::Given(vec![0.0; 3]),
            ..options
        };
        assert!(matches!(
            create(&input, &short).err(),
            Some(LayoutError::LengthMismatch { expected: 180, .. })
        ));
    }
}

#[test]
fn max_iterations_caps_each_level() {
    let input = ringed(100);
    for preset in PRESETS {
        let free = run(&input, &LayoutOptions::preset(preset)).measures.steps;
        let capped = LayoutOptions {
            max_iterations: Some(3),
            ..LayoutOptions::preset(preset)
        };
        let steps = run(&input, &capped).measures.steps;
        // At most 3 iterations of each level of each candidate; the levels shrink, so under 3 n per candidate
        assert!(
            steps < 3 * 3 * 100 * CANDIDATES && steps < free,
            "{preset:?}: {steps} of {free}"
        );
    }
}

#[test]
fn options_this_engine_ignores_are_refused() {
    let input = GraphInput::new(2, vec![[0, 1]]);
    let base = || LayoutOptions::preset(Preset::Classic);
    let cases = [
        (
            LayoutOptions {
                dimensions: Dimensions::Three,
                frame: Some([800.0, 600.0]),
                ..base()
            },
            "frame",
        ),
        (
            LayoutOptions {
                dimensions: Dimensions::Three,
                previous: Some(vec![0.0; 6]),
                anchor: Some(0),
                ..base()
            },
            "anchor",
        ),
        (
            LayoutOptions {
                main_node: Some(0),
                ..base()
            },
            "main_node",
        ),
        (
            LayoutOptions {
                hide: Hide::Auto,
                ..base()
            },
            "hide",
        ),
        (
            LayoutOptions {
                hide: Hide::Types {
                    node: None,
                    edge: Some(0),
                },
                ..base()
            },
            "hide",
        ),
        (
            LayoutOptions {
                start: Start::Spectral,
                ..base()
            },
            "start",
        ),
    ];
    for (options, option) in cases {
        assert_eq!(
            create(&input, &options).err(),
            Some(LayoutError::Unsupported {
                option,
                layout: "classic"
            })
        );
    }
    let weighted = GraphInput {
        edge_weights: Some(vec![1.0]),
        ..input.clone()
    };
    assert_eq!(
        create(&weighted, &LayoutOptions::preset(Preset::Multilevel)).err(),
        Some(LayoutError::Unsupported {
            option: "edge_weights",
            layout: "multilevel"
        })
    );
}

#[test]
fn multilevel_takes_previous_in_the_plane_only_with_pinned() {
    let input = GraphInput::new(2, vec![[0, 1]]);
    let alone = LayoutOptions {
        previous: Some(vec![0.0; 4]),
        ..LayoutOptions::preset(Preset::Multilevel)
    };
    assert_eq!(
        create(&input, &alone).err(),
        Some(LayoutError::Unsupported {
            option: "previous",
            layout: "multilevel"
        })
    );
    let held = LayoutOptions {
        pinned: Some(vec![false; 2]),
        ..alone.clone()
    };
    assert!(create(&input, &held).is_ok());
    let space = LayoutOptions {
        dimensions: Dimensions::Three,
        previous: Some(vec![0.0; 6]),
        ..alone
    };
    assert!(create(&input, &space).is_ok(), "space takes previous alone");
}

#[test]
fn another_engines_preset_is_not_drawn_here() {
    let input = GraphInput::new(2, vec![[0, 1]]);
    assert_eq!(
        create(&input, &LayoutOptions::preset(Preset::Kosmeo)).err(),
        Some(LayoutError::NotImplemented { layout: "kosmeo" })
    );
}

#[test]
fn the_lab_graphs_cross_about_as_often_as_their_references() {
    for (name, input, reference_classic, sfdp) in lab_graphs() {
        for (preset, reference) in [
            (Preset::Classic, reference_classic),
            (Preset::Multilevel, sfdp),
        ] {
            let result = run(&input, &LayoutOptions::preset(preset));
            let m = &result.measures;
            println!(
                "{name} {preset:?}: crossings {} against {reference}, overlaps {} + {}, stress {}",
                m.crossings, m.node_overlaps, m.node_edge, m.stress
            );
            assert_eq!(m.node_overlaps + m.node_edge, 0, "{name} {preset:?}");
            // Design 14.2 holds multilevel to 1.1 times sfdp's crossings; classic is held to the same against its reference
            assert!(
                f64::from(m.crossings) <= 1.1 * f64::from(reference),
                "{name} {preset:?}: {} against {reference}",
                m.crossings
            );
        }
    }
}

#[test]
fn karate_with_fast_motion_ends_without_a_node_on_an_edge() {
    // The projection used to cycle on this layout, a node pushed from one edge onto another (requirement 1)
    let (_, input, _, _) = lab_graphs()
        .into_iter()
        .find(|(name, ..)| name == "karate")
        .expect("karate is a lab graph");
    let options = LayoutOptions {
        motion: Some(kosmeo_core::Motion::Fast),
        ..LayoutOptions::preset(Preset::Classic)
    };
    let m = run(&input, &options).measures;
    assert_eq!(m.node_overlaps + m.node_edge, 0);
}

/// A scale without room is given up at once, so the result's budget lasts to one where the boxes come apart.
#[test]
fn a_tangled_graph_grows_until_its_boxes_are_apart() {
    let input = GraphInput::new(300, kosmeo_test_graphs::gnm(300, 600));
    for preset in [Preset::Classic, Preset::Multilevel] {
        let m = run(&input, &LayoutOptions::preset(preset)).measures;
        assert_eq!(m.node_overlaps, 0, "{preset:?}");
    }
}

#[test]
fn a_graph_too_tangled_to_clear_still_gets_its_nodes_apart() {
    let input = GraphInput::new(500, kosmeo_test_graphs::clustered(500, 2_000).edges);
    for preset in PRESETS {
        let m = run(&input, &LayoutOptions::preset(preset)).measures;
        assert_eq!(m.node_overlaps, 0, "{preset:?}");
    }
}

#[test]
fn a_frame_clears_the_box_overlaps_as_drawn() {
    // grafeo-ui's case: sizes in pixels and a stage the layout is fitted to; the result is measured as drawn
    let input = GraphInput {
        size: Some(vec![7.0; 300]),
        ..GraphInput::new(300, kosmeo_test_graphs::clustered(300, 1_200).edges)
    };
    let (graph, pixels) = (
        Graph::new(&input),
        Boxes::new(&input, &kosmeo_core::options::Tuning::DEFAULT),
    );
    let frame = [640.0_f32, 400.0];
    let as_drawn = |options: &LayoutOptions| {
        let p = points(&run(&input, options));
        let scale = kosmeo_core::project::fit_scale(&p, frame.map(f64::from));
        let drawn: Vec<Point> = p.iter().map(|q| [q[0] * scale, q[1] * scale]).collect();
        let edgeless = Graph::new(&GraphInput::new(300, Vec::new()));
        let unlimited = || kosmeo_core::budget::Budget::unlimited();
        let clashes = hard_overlaps(&drawn, &edgeless, &pixels, &mut unlimited());
        (
            clashes,
            hard_overlaps(&drawn, &graph, &pixels, &mut unlimited()) - clashes,
        )
    };
    let plain = as_drawn(&LayoutOptions::preset(Preset::Classic));
    // The uncapped push (frame mode pushes only when asked)
    let framed = as_drawn(&LayoutOptions {
        frame: Some(frame),
        push_cap: Some(f32::INFINITY),
        ..LayoutOptions::preset(Preset::Classic)
    });
    eprintln!("as drawn (clashes, nodes on edges): {framed:?} with the frame, {plain:?} without");
    // Measured 196 clashes and 3,241 nodes on edges without the frame, 0 and 2,728 with it
    assert_eq!(framed.0, 0, "clashes with the frame (without: {})", plain.0);
    assert!(
        framed.1 <= plain.1,
        "nodes on edges: {} with the frame, {} without",
        framed.1,
        plain.1
    );
}

/// A classic layout of `input`, and the same graph with `extra` new nodes hanging off `anchor` (a node of the first
/// graph): its input, and its `previous` with NaN for the new nodes.
fn expansion(input: &GraphInput, anchor: u32, extra: u32) -> (Vec<f32>, GraphInput, Vec<f32>) {
    let first = run(input, &LayoutOptions::preset(Preset::Classic)).positions;
    let n = input.node_count;
    let mut edges = input.edges.clone();
    edges.extend((n..n + extra).map(|v| [anchor, v]));
    let grown = GraphInput::new(n + extra, edges);
    let mut previous = first.clone();
    previous.extend(std::iter::repeat_n(f32::NAN, 2 * extra as usize));
    (first, grown, previous)
}

fn mean_edge_of(input: &GraphInput, p: &[f32]) -> f64 {
    let at = |v: u32| {
        [
            f64::from(p[2 * v as usize]),
            f64::from(p[2 * v as usize + 1]),
        ]
    };
    input
        .edges
        .iter()
        .map(|&[a, b]| math::hypot(at(a)[0] - at(b)[0], at(a)[1] - at(b)[1]))
        .sum::<f64>()
        / input.edges.len() as f64
}

#[test]
fn a_warm_start_keeps_the_old_nodes_within_the_cap() {
    let input = ringed(120);
    let (first, grown, previous) = expansion(&input, 0, 20);
    let options = LayoutOptions {
        previous: Some(previous),
        ..LayoutOptions::preset(Preset::Classic)
    };
    let after = run(&grown, &options).positions;
    let length = mean_edge_of(&input, &first);
    let moved: f64 = (0..120)
        .map(|v| {
            math::hypot(
                f64::from(after[2 * v] - first[2 * v]),
                f64::from(after[2 * v + 1] - first[2 * v + 1]),
            )
        })
        .sum::<f64>()
        / 120.0;
    // The change cap, 0.5 edge lengths (f32 rounding aside)
    assert!(
        moved <= 0.5 * length * 1.0001,
        "mean move {moved}, length {length}"
    );
    assert!(after.iter().all(|x| x.is_finite()));
}

#[test]
fn pinned_nodes_do_not_move_and_new_nodes_end_near_their_anchor() {
    let input = ringed(120);
    let (first, grown, previous) = expansion(&input, 7, 30);
    let options = LayoutOptions {
        previous: Some(previous),
        pinned: Some((0..150).map(|v| v < 120).collect()),
        anchor: Some(7),
        ..LayoutOptions::preset(Preset::Classic)
    };
    let after = run(&grown, &options).positions;
    assert_eq!(
        &after[..240],
        &first[..],
        "pinned nodes keep their positions exactly"
    );
    let length = mean_edge_of(&input, &first);
    let anchor = [f64::from(first[14]), f64::from(first[15])];
    for v in 120..150 {
        let d = math::hypot(
            f64::from(after[2 * v]) - anchor[0],
            f64::from(after[2 * v + 1]) - anchor[1],
        );
        assert!(
            d < 4.0 * length,
            "new node {v} is {d} from its anchor (length {length})"
        );
    }
}

#[test]
fn pins_hold_in_the_plane_on_multilevel_and_the_rest_stays_in_the_callers_coordinates() {
    let input = ringed(120);
    // A classic layout with 30 new nodes off node 7, moved far off so the run must follow the caller's coordinates
    let (first, grown, mut previous) = expansion(&input, 7, 30);
    for (i, x) in previous.iter_mut().enumerate() {
        *x += [500.0_f32, -300.0][i % 2];
    }
    let pinned: Vec<bool> = (0..150).map(|v| v < 120 && v % 4 == 0).collect();
    let options = LayoutOptions {
        previous: Some(previous.clone()),
        pinned: Some(pinned.clone()),
        ..LayoutOptions::preset(Preset::Multilevel)
    };
    let after = run(&grown, &options).positions;
    assert_eq!(after, run(&grown, &options).positions, "deterministic");
    assert!(after.iter().all(|x| x.is_finite()));
    for v in (0..150).filter(|&v| pinned[v]) {
        assert_eq!(
            bits(&after[2 * v..2 * v + 2]),
            bits(&previous[2 * v..2 * v + 2]),
            "pinned node {v}"
        );
    }
    assert!(
        (0..120).any(|v| !pinned[v] && after[2 * v..2 * v + 2] != previous[2 * v..2 * v + 2]),
        "free nodes move"
    );
    // Every node within twice the first layout's reach of its shifted centre
    let mean = |k: usize| {
        first
            .iter()
            .skip(k)
            .step_by(2)
            .map(|&x| f64::from(x))
            .sum::<f64>()
            / 120.0
    };
    let centre = [mean(0) + 500.0, mean(1) - 300.0];
    let reach = first
        .chunks(2)
        .map(|q| math::hypot(f64::from(q[0]) - mean(0), f64::from(q[1]) - mean(1)))
        .fold(0.0, f64::max);
    for (v, q) in after.chunks(2).enumerate() {
        let d = math::hypot(f64::from(q[0]) - centre[0], f64::from(q[1]) - centre[1]);
        assert!(d < 2.0 * reach, "node {v} at {d}, reach {reach}");
    }
}

#[test]
fn a_warm_start_is_deterministic_and_takes_nan_for_new_nodes() {
    let input = ringed(60);
    let (_, grown, previous) = expansion(&input, 3, 10);
    let options = LayoutOptions {
        previous: Some(previous),
        ..LayoutOptions::preset(Preset::Classic)
    };
    let once = run(&grown, &options);
    assert_eq!(once.positions, run(&grown, &options).positions);
    assert!(once.positions.iter().all(|x| x.is_finite()));
    // A pinned new node has nothing to keep
    let pinned_new = LayoutOptions {
        pinned: Some((0..70).map(|v| v == 65).collect()),
        ..options
    };
    assert_eq!(
        create(&grown, &pinned_new).err(),
        Some(LayoutError::NoPrevious {
            option: "pinned",
            node: 65
        })
    );
}

/// Steps `options` one iteration at a time, handing `look` every frame (with whether the run is done) and the result.
fn frames(input: &GraphInput, options: &LayoutOptions, mut look: impl FnMut(&[f32], bool)) {
    let mut engine = create(input, options).expect("classic takes place: new");
    look(engine.positions(), false);
    loop {
        let done = engine.step(1).done;
        look(engine.positions(), done);
        if done {
            break;
        }
    }
    look(&engine.result().positions, true);
}

#[test]
fn a_level_change_moves_no_node_in_the_frames_further_than_a_frame_does_on_average() {
    // Above SMALL, so one candidate: no restart
    let input = ringed(400);
    for dimensions in [Dimensions::Two, Dimensions::Three] {
        let options = LayoutOptions {
            dimensions,
            ..LayoutOptions::preset(Preset::Classic)
        };
        let d = if dimensions == Dimensions::Two { 2 } else { 3 };
        crate::run::FRAME_JUMPS.with_borrow_mut(Vec::clear);
        let mut engine = create(&input, &options).expect("built");
        let mut last = engine.positions().to_vec();
        let mut moves = Vec::new();
        while !engine.step(1).done {
            let frame = engine.positions().to_vec();
            assert!(frame.iter().all(|x| x.is_finite()));
            let largest = frame
                .chunks(d)
                .zip(last.chunks(d))
                .map(|(p, q)| {
                    let away: Vec<f64> = p.iter().zip(q).map(|(a, b)| f64::from(a - b)).collect();
                    math::hypot(
                        math::hypot(away[0], away[1]),
                        away.get(2).copied().unwrap_or(0.0),
                    )
                })
                .fold(0.0, f64::max);
            moves.push(largest / f64::from(options.edge_length));
            last = frame;
        }
        let mean = moves.iter().sum::<f64>() / moves.len() as f64;
        // The frame of one state before and after prolongation: the jump the frames add, apart from the layout's moves
        let jumps = crate::run::FRAME_JUMPS.take();
        assert!(
            jumps.len() > 1,
            "{dimensions:?}: {} level changes",
            jumps.len()
        );
        for jump in jumps {
            assert!(
                jump <= mean,
                "{dimensions:?}: a level change moved a node {jump} L in the frames, the mean frame {mean} L"
            );
        }
    }
}

#[test]
fn no_level_ends_at_its_second_iteration() {
    // LinLog's finer levels start far from their balance: the first iteration throws the merged pairs apart, and the
    // second is all damping
    let input = GraphInput::new(1_000, kosmeo_test_graphs::clustered(1_000, 4_000).edges);
    let options = LayoutOptions {
        cluster_separation: 1.0,
        ..LayoutOptions::preset(Preset::Classic)
    };
    let mut engine = create(&input, &options).expect("built");
    let mut ran = vec![0_u32; engine.progress().levels as usize];
    loop {
        let level = engine.progress().level as usize;
        let done = engine.step(1).done;
        ran[level] += 1;
        if done {
            break;
        }
    }
    assert!(ran.iter().all(|&count| count > 2), "{ran:?}");
}

#[test]
fn the_level_below_an_edgeless_one_starts_at_its_frame() {
    // Pairs and paths of 8 coarsen to a node each, so every edge of the next level starts jitter-short
    for path in [2, 8] {
        let n = 400;
        let edges = (0..n)
            .filter(|v| v % path != path - 1)
            .map(|v| [v, v + 1])
            .collect();
        let input = GraphInput::new(n, edges);
        for preset in PRESETS {
            for dimensions in [Dimensions::Two, Dimensions::Three] {
                let options = LayoutOptions {
                    dimensions,
                    ..LayoutOptions::preset(preset)
                };
                crate::run::FRAME_JUMPS.with_borrow_mut(Vec::clear);
                run(&input, &options);
                let jump = crate::run::FRAME_JUMPS.take()[0];
                assert!(
                    jump < 1.0,
                    "{preset:?} {dimensions:?}, paths of {path}: the first level change moved a node {jump} L"
                );
            }
        }
    }
}

#[test]
fn place_new_keeps_every_kept_node_bit_identical_in_every_frame_and_the_result() {
    let input = ringed(120);
    let (first, grown, previous) = expansion(&input, 7, 30);
    let kept: Vec<u32> = first.iter().map(|x| x.to_bits()).collect();
    // With a frame and the push, and without (the projection): neither moves a kept node
    for (frame, push_cap) in [(Some([640.0, 400.0]), Some(0.5)), (None, None)] {
        let options = LayoutOptions {
            previous: Some(previous.clone()),
            anchor: Some(7),
            place: Place::New,
            frame,
            push_cap,
            ..LayoutOptions::preset(Preset::Classic)
        };
        let mut count = 0;
        frames(&grown, &options, |p, _| {
            let bits: Vec<u32> = p[..240].iter().map(|x| x.to_bits()).collect();
            assert_eq!(bits, kept, "frame {count} with frame {frame:?}");
            count += 1;
        });
        assert!(count > 3, "{count} frames");
    }
}

#[test]
fn place_new_shows_the_new_nodes_at_their_origin_until_the_relax_is_done() {
    let input = ringed(120);
    let (first, grown, previous) = expansion(&input, 7, 30);
    let at = |p: &[f32], v: usize| [p[2 * v], p[2 * v + 1]];
    // With the anchor, and without: every new node hangs off node 7, its first kept neighbour
    for anchor in [Some(7), None] {
        let options = LayoutOptions {
            previous: Some(previous.clone()),
            anchor,
            place: Place::New,
            ..LayoutOptions::preset(Preset::Classic)
        };
        let mut last = Vec::new();
        frames(&grown, &options, |p, done| {
            let shown = (120..150).filter(|&v| at(p, v) == at(&first, 7)).count();
            assert_eq!(
                shown == 30,
                !done,
                "{anchor:?}: {shown} new nodes at node 7"
            );
            last = p.to_vec();
        });
        // The relaxed places are spread out, as `place: "all"` with every kept node pinned spreads them
        assert!((120..150).all(|v| at(&last, v) != at(&first, 7)));
    }
}

#[test]
fn place_new_separates_the_new_nodes_without_spending_on_the_kept_ones_overlaps() {
    // 500 kept nodes on one spot overlap each other, which the kept nodes never resolve; 10 new ones stacked far off
    let (kept, n) = (500, 510);
    let mut p: Vec<Point> = vec![[0.0, 0.0]; kept];
    p.extend(std::iter::repeat_n([1_000.0, 0.0], 10));
    let old: Vec<bool> = (0..p.len()).map(|v| v < kept).collect();
    let boxes = Boxes::new(
        &GraphInput::new(n, Vec::new()),
        &kosmeo_core::options::Tuning::DEFAULT,
    );
    let clashes = |p: &[Point]| {
        let mut count = 0;
        for v in kept..p.len() {
            for u in 0..v {
                let [left, right, top, bottom] = boxes.extent(v, p[v]);
                let [other_left, other_right, other_top, other_bottom] = boxes.extent(u, p[u]);
                count += u32::from(
                    left < other_right
                        && other_left < right
                        && top < other_bottom
                        && other_top < bottom,
                );
            }
        }
        count
    };
    // The projection over every node runs out on the kept nodes' overlaps first
    let mut all = p.clone();
    let edgeless = Graph::new(&GraphInput::new(n, Vec::new()));
    let budget = || kosmeo_core::budget::Budget::new(200_000);
    kosmeo_core::project::project(&mut all, &edgeless, &boxes, None, &old, &mut budget());
    assert!(clashes(&all) > 0);
    let mut only = p.clone();
    crate::run::separate_new(&mut only, &boxes, &old, &mut budget());
    assert_eq!(clashes(&only), 0);
    assert_eq!(only[..kept], p[..kept], "kept nodes never move");
}

/// The median distance of the new nodes (from `base` on) from node 0, the anchor, in edge lengths, after
/// `place: "new"` as grafeo-ui asks for it: a frame, nothing pinned.
fn new_off_anchor(input: &GraphInput, previous: Vec<f32>, base: usize) -> f64 {
    let options = LayoutOptions {
        previous: Some(previous),
        anchor: Some(0),
        place: Place::New,
        frame: Some([1380.0, 796.0]),
        pinned: Some(vec![false; input.node_count as usize]),
        ..LayoutOptions::preset(Preset::Classic)
    };
    let p = points(&run(input, &options));
    let length = f64::from(options.edge_length);
    let mut off: Vec<f64> = (base..p.len())
        .map(|v| math::hypot(p[v][0] - p[0][0], p[v][1] - p[0][1]) / length)
        .collect();
    off.sort_by(f64::total_cmp);
    off[off.len() / 2]
}

#[test]
fn place_new_keeps_leaves_near_the_anchor_of_a_kept_graph_drawn_on_a_circle() {
    // grafeo-ui's repro: 34 nodes drawn by `circle`, whose chords make the mean kept edge 5 edge lengths, and 6
    // leaves on node 0 (n, edges, sizes, captions, previous)
    let text = include_str!("../tests/fixtures/place-new-circle.txt");
    let lines: Vec<&str> = text.lines().collect();
    let numbers = |line: &str| -> Vec<f32> {
        line.split(' ')
            .map(|x| x.parse().expect("a number"))
            .collect()
    };
    let ends: Vec<u32> = lines[1]
        .split(' ')
        .map(|x| x.parse().expect("a node"))
        .collect();
    let input = GraphInput {
        size: Some(numbers(lines[2])),
        caption: Some(numbers(lines[3]).as_chunks::<2>().0.to_vec()),
        ..GraphInput::new(
            lines[0].parse().expect("a count"),
            ends.as_chunks::<2>().0.to_vec(),
        )
    };
    let previous = numbers(lines[4]);
    let base = previous.iter().position(|x| x.is_nan()).expect("new nodes") / 2;
    let median = new_off_anchor(&input, previous, base);
    // PLACE_REACH, f32 rounding aside
    assert!(median <= 2.0 * 1.0001, "median {median} edge lengths");
}

#[test]
fn place_new_keeps_leaves_near_the_anchor_of_a_thousand_nodes() {
    // Leaves only: before the reach, the kept graph's whole repulsion against one edge put them 14 edge lengths out
    let input = GraphInput::new(1_000, kosmeo_test_graphs::gnm(1_000, 4_000));
    let (_, grown, previous) = expansion(&input, 0, 6);
    let median = new_off_anchor(&grown, previous, 1_000);
    assert!(median <= 2.0 * 1.0001, "median {median} edge lengths");
}

#[test]
fn place_new_is_refused_off_classic_in_the_plane_and_without_previous() {
    let input = ringed(30);
    let (_, grown, previous) = expansion(&input, 0, 5);
    let new = |preset| LayoutOptions {
        previous: Some(previous.clone()),
        place: Place::New,
        ..LayoutOptions::preset(preset)
    };
    assert!(matches!(
        create(&grown, &new(Preset::Multilevel)).err(),
        Some(LayoutError::Unsupported {
            option: "previous" | "place",
            ..
        })
    ));
    let in_space = LayoutOptions {
        dimensions: Dimensions::Three,
        previous: None,
        ..new(Preset::Classic)
    };
    assert_eq!(
        create(&grown, &in_space).err(),
        Some(LayoutError::Unsupported {
            option: "place",
            layout: "classic"
        })
    );
    for previous in [None, Some(vec![f32::NAN; 70])] {
        let without = LayoutOptions {
            previous,
            ..new(Preset::Classic)
        };
        assert!(matches!(
            create(&grown, &without).err(),
            Some(LayoutError::OptionOutOfRange {
                option: "place",
                ..
            })
        ));
    }
}

#[test]
fn isolated_nodes_and_small_parts_stay_next_to_the_main_body() {
    // A ring of 60, a pair and two isolated nodes: spring forces alone push the strays far out
    let mut edges = ringed(60).edges;
    edges.push([60, 61]);
    let input = GraphInput::new(64, edges);
    for preset in PRESETS {
        let p = points(&run(&input, &LayoutOptions::preset(preset)));
        let count = 60.0;
        let centre = p[..60]
            .iter()
            .fold([0.0; 2], |s, q| [s[0] + q[0] / count, s[1] + q[1] / count]);
        let reach = |q: Point| math::hypot(q[0] - centre[0], q[1] - centre[1]);
        let body = p[..60].iter().map(|&q| reach(q)).fold(0.0, f64::max);
        let length = 55.0;
        for v in 60..64 {
            assert!(
                reach(p[v]) <= body + 2.0 * length,
                "{}: node {v} at {} from the body's centre, body radius {body}",
                preset.name(),
                reach(p[v])
            );
        }
    }
}

fn space(preset: Preset) -> LayoutOptions {
    LayoutOptions {
        dimensions: Dimensions::Three,
        ..LayoutOptions::preset(preset)
    }
}

fn points3(result: &LayoutResult) -> Vec<[f64; 3]> {
    result
        .positions
        .as_chunks::<3>()
        .0
        .iter()
        .map(|q| q.map(f64::from))
        .collect()
}

#[test]
fn a_layout_in_space_is_deterministic_with_three_floats_a_node() {
    let input = GraphInput::new(400, kosmeo_test_graphs::gnm(400, 1_200));
    for preset in PRESETS {
        let once = run(&input, &space(preset));
        assert_eq!(once.positions.len(), 3 * 400);
        assert_eq!(
            once.positions,
            run(&input, &space(preset)).positions,
            "{preset:?}"
        );
        // Stepping in pieces gives the same bytes as one run
        let mut engine = create(&input, &space(preset)).expect("3D is built");
        while !engine.step(37).done {}
        assert_eq!(engine.result().positions, once.positions, "{preset:?}");
        let p = points3(&once);
        assert!(p.iter().flatten().all(|x| x.is_finite()));
        let m = &once.measures;
        eprintln!("{preset:?} in space: {m:?}");
        // A ball, not a pancake; edges at the edge length grown for room (at most sqrt(8) by default); spheres apart;
        // seen from the camera, crossings
        assert!(m.thickness > 0.5, "{preset:?}: thickness {}", m.thickness);
        assert!(
            m.length_mean > 0.95 && m.length_mean < 2.9,
            "{preset:?}: mean edge {} L",
            m.length_mean
        );
        assert_eq!(m.node_overlaps, 0, "{preset:?}");
        assert!(m.view_crossings > 0 && m.depth_separated <= m.view_crossings);
        assert!(
            m.stress > 0.0 && m.stress < 1.0,
            "{preset:?}: stress {}",
            m.stress
        );
        assert_eq!(m.crossings, 0, "no crossings in space");
    }
}

#[test]
fn pins_hold_in_space_and_the_rest_stays_in_the_callers_coordinates() {
    let input = ringed(150);
    for preset in PRESETS {
        let first = run(&input, &space(preset)).positions;
        // Every fourth node pinned where it was, moved far off so the run must follow the caller's coordinates; every
        // fifth one new
        let shift = [500.0_f32, -300.0, 200.0];
        let previous: Vec<f32> = first
            .iter()
            .enumerate()
            .map(|(i, &x)| {
                if (i / 3) % 5 == 4 {
                    f32::NAN
                } else {
                    x + shift[i % 3]
                }
            })
            .collect();
        let pinned: Vec<bool> = (0..150).map(|v| v % 4 == 0 && v % 5 != 4).collect();
        let options = LayoutOptions {
            previous: Some(previous.clone()),
            pinned: Some(pinned.clone()),
            ..space(preset)
        };
        let after = run(&input, &options).positions;
        assert_eq!(after, run(&input, &options).positions, "deterministic");
        for v in (0..150).filter(|&v| pinned[v]) {
            assert_eq!(
                &after[3 * v..3 * v + 3],
                &previous[3 * v..3 * v + 3],
                "{preset:?}: pinned node {v}"
            );
        }
        // The free nodes end near the pinned ones: within the first layout's reach of the shifted centre
        let p: Vec<[f64; 3]> = after
            .as_chunks::<3>()
            .0
            .iter()
            .map(|q| q.map(f64::from))
            .collect();
        let reach = first
            .as_chunks::<3>()
            .0
            .iter()
            .map(|q| crate::space::length(&q.map(f64::from)))
            .fold(0.0, f64::max);
        let centre = shift.map(f64::from);
        for (v, q) in p.iter().enumerate() {
            let d = crate::space::length(&crate::space::sub(q, &centre));
            assert!(
                d < 2.0 * reach,
                "{preset:?}: node {v} at {d}, reach {reach}"
            );
        }
    }
}

#[test]
fn space_runs_are_the_same_in_parts() {
    let graph = kosmeo_test_graphs::clustered(1_000, 3_000);
    let input = GraphInput::new(1_000, graph.edges);
    for preset in PRESETS {
        let options = space(preset);
        let whole = run(&input, &options).positions;
        let mut parts = create(&input, &options).expect("3D is built");
        while !parts.step(1).done {}
        assert_eq!(whole, parts.result().positions, "{preset:?}");
        assert!(whole.iter().all(|x| x.is_finite()));
    }
}

#[test]
fn far_positions_in_space_stay_finite() {
    let input = ringed(150);
    for preset in PRESETS {
        let first = run(&input, &space(preset)).positions;
        // As wide apart as the whole range, and a small layout far away
        let wide: Vec<f32> = (0..450)
            .map(|i| ((i * 7919) % 1_000) as f32 * 1e4 - 5e6)
            .collect();
        let away: Vec<f32> = first.iter().map(|x| x + 5e6).collect();
        for (previous, pins) in [(&wide, false), (&away, false), (&away, true), (&wide, true)] {
            let options = LayoutOptions {
                previous: Some(previous.clone()),
                pinned: pins.then(|| (0..150).map(|v| v % 3 == 0).collect()),
                ..space(preset)
            };
            let after = run(&input, &options).positions;
            assert!(after.iter().all(|x| x.is_finite()), "{preset:?}");
            assert_eq!(after, run(&input, &options).positions);
            for v in (0..150).step_by(3).filter(|_| pins) {
                assert_eq!(
                    after[3 * v..3 * v + 3],
                    previous[3 * v..3 * v + 3],
                    "{preset:?}: {v}"
                );
            }
        }
    }
}

#[test]
fn pins_alone_start_the_others_in_the_ball() {
    // grafeo-ui's 3D pins: two nodes pinned, nothing else placed
    let input = ringed(40);
    let n = 40;
    let mut previous = vec![f32::NAN; 3 * n];
    previous[..3].copy_from_slice(&[-100.0, 0.0, 0.0]);
    previous[60..63].copy_from_slice(&[100.0, 0.0, 0.0]);
    let pinned: Vec<bool> = (0..n).map(|v| v == 0 || v == 20).collect();
    for preset in PRESETS {
        let result = run(
            &input,
            &LayoutOptions {
                previous: Some(previous.clone()),
                pinned: Some(pinned.clone()),
                ..space(preset)
            },
        );
        let p = &result.positions;
        assert_eq!(&p[..3], &[-100.0, 0.0, 0.0]);
        assert_eq!(&p[60..63], &[100.0, 0.0, 0.0]);
        assert!(p.iter().all(|x| x.is_finite()));
    }
}

#[test]
fn bad_previous_positions_in_space_are_refused() {
    let input = GraphInput::new(2, vec![[0, 1]]);
    assert_eq!(
        create(
            &input,
            &LayoutOptions {
                previous: Some(vec![0.0; 4]),
                ..space(Preset::Classic)
            }
        )
        .err(),
        Some(LayoutError::LengthMismatch {
            what: "previous",
            per: "coordinate, three per node",
            expected: 6,
            got: 4
        })
    );
    assert_eq!(
        create(
            &input,
            &LayoutOptions {
                pinned: Some(vec![false, true]),
                previous: Some(vec![0.0, 0.0, 0.0, f32::NAN, f32::NAN, f32::NAN]),
                ..space(Preset::Multilevel)
            }
        )
        .err(),
        Some(LayoutError::NoPrevious {
            option: "pinned",
            node: 1
        })
    );
}

#[test]
fn small_parts_stay_next_to_the_main_body_in_space() {
    let mut edges = ringed(60).edges;
    edges.push([60, 61]);
    let input = GraphInput::new(64, edges);
    for preset in PRESETS {
        let p = points3(&run(&input, &space(preset)));
        let mut centre = [0.0; 3];
        for q in &p[..60] {
            for axis in 0..3 {
                centre[axis] += q[axis] / 60.0;
            }
        }
        let reach = |q: &[f64; 3]| crate::space::length(&crate::space::sub(q, &centre));
        let body = p[..60].iter().map(reach).fold(0.0, f64::max);
        for v in 60..64 {
            assert!(
                reach(&p[v]) <= body + 2.0 * 55.0,
                "{preset:?}: node {v} at {}, body {body}",
                reach(&p[v])
            );
        }
    }
}

#[test]
fn tiny_graphs_and_given_starts_lay_out_in_space() {
    for preset in PRESETS {
        assert_eq!(
            run(&GraphInput::new(0, Vec::new()), &space(preset)).positions,
            Vec::<f32>::new()
        );
        let one = run(&GraphInput::new(1, Vec::new()), &space(preset)).positions;
        assert!(one.len() == 3 && one.iter().all(|x| x.is_finite()));
        let two = points3(&run(&GraphInput::new(2, vec![[0, 1]]), &space(preset)));
        let d = crate::space::length(&crate::space::sub(&two[0], &two[1]));
        assert!((d - 55.0).abs() < 1e-3, "{preset:?}: {d}");
        // A given start, three floats a node, read up to scale
        let input = ringed(30);
        let start: Vec<f32> = (0..30_u8)
            .flat_map(|v| {
                let turn = f64::from(v) * std::f64::consts::TAU / 30.0;
                #[allow(clippy::cast_possible_truncation, reason = "small test coordinates")]
                [
                    math::cos(turn) as f32,
                    math::sin(turn) as f32,
                    f32::from(v % 3),
                ]
            })
            .collect();
        let given = run(
            &input,
            &LayoutOptions {
                start: Start::Given(start),
                ..space(preset)
            },
        );
        assert_eq!(given.positions.len(), 90);
        assert!(given.positions.iter().all(|x| x.is_finite()));
    }
}

#[test]
fn the_plan_fits_the_units_coarse_levels_first() {
    use crate::course::fit;
    // Two levels, the coarsest first: 100 iterations at 10 units, 30 at 1,000
    let (full, cost) = ([100, 30], [10, 1_000]);
    assert_eq!(fit(&full, &cost, 31_000), vec![100, 30]);
    let half = fit(&full, &cost, 15_500);
    assert!(
        half.iter()
            .zip(&cost)
            .map(|(&i, &c)| u64::from(i) * c)
            .sum::<u64>()
            <= 15_500
    );
    assert!(half[0] >= 49 && half[1] >= 14, "{half:?}");
    // Not even one iteration each: one for each level in order while the units last
    assert_eq!(fit(&full, &cost, 500), vec![1, 0]);
    assert_eq!(fit(&full, &cost, 0), vec![0, 0]);
}

#[test]
fn a_numeric_budget_overshoots_by_at_most_the_iteration_that_crossed_it() {
    let input = GraphInput::new(2_000, kosmeo_test_graphs::gnm(2_000, 8_000));
    for preset in PRESETS {
        for budget in [1, 50_000, 3_000_000] {
            let options = LayoutOptions {
                budget: kosmeo_core::WorkBudget::Units(budget),
                measures: Some(false),
                ..LayoutOptions::preset(preset)
            };
            let mut engine = create(&input, &options).expect("the force presets are built");
            let (mut spent, mut last, mut fraction) = (0, 0, 0.0);
            loop {
                // step(0) runs one iteration (or ends a level the budget leaves none for)
                let step = engine.step(0);
                let now = engine.budget().expect("a force run has a budget").units;
                if now > spent {
                    last = now - spent;
                }
                spent = now;
                assert!(step.fraction >= fraction, "{preset:?} {budget}");
                fraction = step.fraction;
                if step.done {
                    break;
                }
            }
            let used = engine.result().chosen.budget.expect("reported");
            assert_eq!(used.units, spent);
            assert!(used.units <= budget + last, "{preset:?} {budget}: {used:?}");
            assert!(used.cut && !used.auto, "{preset:?} {budget}");
            assert_eq!(fraction, 1.0);
        }
    }
    // Under auto the same graph converges: the budget doesn't cut it
    let auto = run(&input, &LayoutOptions::preset(Preset::Classic));
    let used = auto.chosen.budget.expect("reported");
    assert!(
        used.auto && !used.cut && used.units < used.planned,
        "{used:?}"
    );
}

/// The mean length of the edges `pick` selects, at `p`.
fn mean_length(input: &GraphInput, p: &[Point], pick: impl Fn(usize) -> bool) -> f64 {
    let (mut sum, mut count) = (0.0, 0.0);
    for (_, &[a, b]) in input.edges.iter().enumerate().filter(|&(e, _)| pick(e)) {
        let (a, b) = (a as usize, b as usize);
        sum += math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1]);
        count += 1.0;
    }
    sum / count
}

#[test]
fn weights_of_one_are_the_unweighted_layout_and_heavier_edges_are_shorter() {
    // Large enough to coarsen; the chords are the last n / 5 edges
    let input = ringed(400);
    let ring_edges = 400;
    let classic = LayoutOptions::preset(Preset::Classic);
    let plain = run(&input, &classic);
    let ones = GraphInput {
        edge_weights: Some(vec![1.0; input.edges.len()]),
        ..input.clone()
    };
    assert_eq!(run(&ones, &classic).positions, plain.positions);
    // Merged edges take the mean: a pair given twice, at 0.5 and 1.5, weighs 1
    let mut doubled = input.clone();
    doubled.edges.push([1, 0]);
    let mut weight = vec![1.0; input.edges.len()];
    weight[0] = 0.5;
    weight.push(1.5);
    let doubled = GraphInput {
        edge_weights: Some(weight),
        ..doubled
    };
    assert_eq!(run(&doubled, &classic).positions, plain.positions);
    let heavy = GraphInput {
        edge_weights: Some(
            (0..input.edges.len())
                .map(|e| if e < ring_edges { 1.0 } else { 5.0 })
                .collect(),
        ),
        ..input.clone()
    };
    let chords = |p: &[Point]| {
        mean_length(&input, p, |e| e >= ring_edges) / mean_length(&input, p, |e| e < ring_edges)
    };
    let (before, after) = (
        chords(&points(&plain)),
        chords(&points(&run(&heavy, &classic))),
    );
    assert!(
        after < before,
        "chords over ring edges: {after} against {before}"
    );
}

#[test]
fn the_classic_force_options_at_their_defaults_change_nothing_and_each_other_value_does() {
    let input = ringed(120);
    let base = LayoutOptions::preset(Preset::Classic);
    let plain = run(&input, &base);
    let explicit = LayoutOptions {
        hubs: Hubs::Neutral,
        cluster_separation: 0.0,
        gravity: Some(kosmeo_core::options::AUTO_GRAVITY),
        gravity_grows: true,
        edge_weight_power: 1.0,
        pack: Some(1.0),
        theta: 0.9,
        ..base.clone()
    };
    assert_eq!(run(&input, &explicit).positions, plain.positions);
    let weighted = GraphInput {
        edge_weights: Some(
            (0..input.edges.len())
                .map(|e| 1.0 + (e % 3) as f32)
                .collect(),
        ),
        ..input.clone()
    };
    let with = |set: fn(&mut LayoutOptions)| {
        let mut options = base.clone();
        set(&mut options);
        options
    };
    let variants = [
        with(|a| a.hubs = Hubs::Outside),
        with(|a| a.hubs = Hubs::Centre),
        with(|a| a.cluster_separation = 1.0),
        with(|a| a.gravity = Some(1.0)),
        with(|a| a.gravity_grows = false),
        with(|a| a.theta = 0.3),
    ];
    for (i, options) in variants.iter().enumerate() {
        let out = run(&input, options);
        assert!(out.positions.iter().all(|x| x.is_finite()), "variant {i}");
        assert_ne!(out.positions, plain.positions, "variant {i}");
    }
    let power = |edge_weight_power| {
        run(
            &weighted,
            &LayoutOptions {
                edge_weight_power,
                ..base.clone()
            },
        )
        .positions
    };
    assert_ne!(power(2.0), power(1.0));
    // Influence 0: weight^0 is 1 for the attraction, but the masses still count the weights
    assert_ne!(power(0.0), plain.positions);
}

#[test]
fn packing_brings_the_components_in_by_the_gap() {
    // Two rings and five isolated nodes, without gravity, so only packing holds the components together
    let mut edges: Vec<[u32; 2]> = (0..30).map(|v| [v, (v + 1) % 30]).collect();
    edges.extend((30..70).map(|v| [v, if v == 69 { 30 } else { v + 1 }]));
    let input = GraphInput::new(75, edges);
    let span = |pack| {
        let options = LayoutOptions {
            gravity: Some(0.0),
            pack,
            project: false,
            ..LayoutOptions::preset(Preset::Classic)
        };
        // How far the small ring's centre lies from the large ring's (the main body)
        let p = points(&run(&input, &options));
        let centre = |nodes: std::ops::Range<usize>| {
            let count = nodes.len() as f64;
            nodes.fold([0.0, 0.0], |sum, v| {
                [sum[0] + p[v][0] / count, sum[1] + p[v][1] / count]
            })
        };
        let (small, large) = (centre(0..30), centre(30..70));
        math::hypot(small[0] - large[0], small[1] - large[1])
    };
    let (packed, wide, loose) = (span(Some(1.0)), span(Some(4.0)), span(None));
    assert!(packed < wide, "gap 1: {packed}, gap 4: {wide}");
    assert!(wide < loose, "gap 4: {wide}, unpacked: {loose}");
}

#[test]
fn the_classic_force_options_work_in_space() {
    let input = ringed(60);
    let options = LayoutOptions {
        dimensions: Dimensions::Three,
        hubs: Hubs::Outside,
        cluster_separation: 0.5,
        theta: 0.5,
        ..LayoutOptions::preset(Preset::Classic)
    };
    let weighted = GraphInput {
        edge_weights: Some(vec![2.0; input.edges.len()]),
        ..input
    };
    let out = run(&weighted, &options);
    assert_eq!(out.positions.len(), 180);
    assert!(out.positions.iter().all(|x| x.is_finite()));
}

/// The turn that best carries `a` onto `b` about their centres, in degrees (2D frames of the same nodes).
fn turn_between(a: &[f32], b: &[f32]) -> f64 {
    let centre = |p: &[f32]| {
        let n = (p.len() / 2) as f64;
        p.as_chunks::<2>().0.iter().fold([0.0, 0.0], |sum, q| {
            [sum[0] + f64::from(q[0]) / n, sum[1] + f64::from(q[1]) / n]
        })
    };
    let (ca, cb) = (centre(a), centre(b));
    let (mut cross, mut dot) = (0.0, 0.0);
    for (p, q) in a.as_chunks::<2>().0.iter().zip(b.as_chunks::<2>().0) {
        let from = [f64::from(p[0]) - ca[0], f64::from(p[1]) - ca[1]];
        let to = [f64::from(q[0]) - cb[0], f64::from(q[1]) - cb[1]];
        cross += from[0] * to[1] - from[1] * to[0];
        dot += from[0] * to[0] + from[1] * to[1];
    }
    math::atan2(cross, dot).abs().to_degrees()
}

#[test]
fn a_framed_runs_last_frame_is_turned_as_its_result_and_the_done_frame_is_the_result() {
    let clustered = kosmeo_test_graphs::clustered(1_000, 2_000);
    let cases = [
        // Coarser levels, one candidate
        ("clustered 1000", GraphInput::new(1_000, clustered.edges)),
        (
            "gnm 1000",
            GraphInput::new(1_000, kosmeo_test_graphs::gnm(1_000, 2_000)),
        ),
        // One level and several candidates: the best is kept at done, so only the done frame is checked
        (
            "path 8",
            GraphInput::new(8, (0..7).map(|v| [v, v + 1]).collect()),
        ),
    ];
    for (name, input) in &cases {
        for preset in [Preset::Classic, Preset::Multilevel] {
            let options = LayoutOptions {
                frame: Some([1280.0, 800.0]),
                ..LayoutOptions::preset(preset)
            };
            let mut engine = create(input, &options).expect("built");
            let mut before = engine.positions().to_vec();
            while !engine.step(1).done {
                before = engine.positions().to_vec();
            }
            let done = engine.positions().to_vec();
            let result = engine.result().positions;
            assert_eq!(
                done, result,
                "{name} {preset:?}: the done frame is the result"
            );
            if input.node_count as usize > crate::SMALL {
                let angle = turn_between(&before, &result);
                assert!(
                    angle < 1.0,
                    "{name} {preset:?}: the last frame is {angle} degrees off the result"
                );
            }
        }
    }
}

#[test]
fn a_framed_ring_does_not_flip_between_frames_once_turned() {
    // A ring's main axis is near undefined: taken afresh it would swing between frames
    let n = 400;
    let input = GraphInput::new(n, (0..n).map(|v| [v, (v + 1) % n]).collect());
    let options = LayoutOptions {
        frame: Some([1280.0, 800.0]),
        ..LayoutOptions::preset(Preset::Classic)
    };
    let mut engine = create(&input, &options).expect("built");
    let mut last = engine.positions().to_vec();
    let mut largest: f64 = 0.0;
    loop {
        let done = engine.step(1).done;
        let frame = engine.positions().to_vec();
        let progress = engine.progress();
        // The finest level's frames, where the turn is fixed and eased into, and the done frame
        if done || progress.level + 1 == progress.levels {
            largest = largest.max(turn_between(&last, &frame));
        }
        if done {
            break;
        }
        last = frame;
    }
    eprintln!("the largest turn between finest-level frames: {largest} degrees");
    assert!(
        largest < 10.0,
        "a frame turned {largest} degrees from the one before"
    );
}

/// The live drag (T4): positions as f32 bits, a node's spot in them, and the hops from `from` on `input`.
fn bits(p: &[f32]) -> Vec<u32> {
    p.iter().map(|x| x.to_bits()).collect()
}

fn spot(p: &[f32], v: usize) -> [f32; 2] {
    [p[2 * v], p[2 * v + 1]]
}

fn hops_from(input: &GraphInput, from: usize) -> Vec<u32> {
    let graph = Graph::new(input);
    let mut hops = vec![u32::MAX; graph.node_count()];
    hops[from] = 0;
    let mut ring = vec![from];
    for h in 1.. {
        let mut next = Vec::new();
        for &u in &ring {
            for &w in graph.neighbours(u) {
                if hops[w as usize] == u32::MAX {
                    hops[w as usize] = h;
                    next.push(w as usize);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        ring = next;
    }
    hops
}

#[test]
fn a_held_node_is_at_its_target_in_every_frame_on_coarse_levels_and_the_finest() {
    // Above SMALL, so the run has coarse levels; framed and not, so the turn's map is held too
    let input = ringed(400);
    for frame in [None, Some([640.0, 400.0])] {
        let options = LayoutOptions {
            frame,
            push_cap: frame.map(|_| 0.5),
            ..LayoutOptions::preset(Preset::Classic)
        };
        let mut engine = create(&input, &options).unwrap();
        let mut levels = std::collections::BTreeSet::new();
        let at = spot(engine.positions(), 3);
        let mut target = [at[0] + 5.0, at[1] - 3.0];
        loop {
            levels.insert(engine.progress().level);
            // A pointer that keeps moving a little, back and forth
            target[0] += if levels.len() % 2 == 0 { 0.5 } else { -0.5 };
            engine.drag(3, target[0], target[1]).unwrap();
            assert_eq!(spot(engine.positions(), 3), target, "{frame:?}");
            let done = engine.step(1).done;
            assert_eq!(spot(engine.positions(), 3), target, "{frame:?}");
            if done {
                break;
            }
        }
        assert!(levels.len() > 2, "{levels:?}");
        assert_eq!(spot(&engine.result().positions, 3), target, "{frame:?}");
        // The neighbours followed: node 4 ends nearer the held node than in the same run without the drag
        let p = engine.result().positions;
        let plain = run(&input, &options).positions;
        let gap = |p: &[f32]| {
            math::hypot(
                f64::from(spot(p, 4)[0] - target[0]),
                f64::from(spot(p, 4)[1] - target[1]),
            )
        };
        assert!(
            gap(&p) < gap(&plain) / 2.0,
            "{frame:?}: {} {}",
            gap(&p),
            gap(&plain)
        );
    }
}

#[test]
fn a_drag_after_done_moves_only_the_region_and_ends_within_its_cap() {
    let input = ringed(120);
    let options = LayoutOptions::preset(Preset::Classic);
    let mut engine = create(&input, &options).unwrap();
    while !engine.step(1000).done {}
    let before = engine.result();
    let units = before.chosen.budget.unwrap().units;
    let hops = hops_from(&input, 10);
    let far = |p: &[f32]| -> Vec<u32> {
        (0..120)
            .filter(|&v| hops[v] > DRAG_HOPS)
            .flat_map(|v| bits(&p[2 * v..2 * v + 2]))
            .collect()
    };
    let kept = far(&before.positions);
    let at = spot(&before.positions, 10);
    let mut iterations = 0;
    for k in 1..=30 {
        let target = [at[0] + 0.1 * 55.0 * k as f32, at[1]];
        engine.drag(10, target[0], target[1]).unwrap();
        let step = engine.step(1);
        let progress = engine.progress();
        assert_eq!(progress.fraction, 1.0);
        assert!(!step.done, "a drag reopens");
        assert_eq!(spot(engine.positions(), 10), target);
        assert_eq!(far(engine.positions()), kept, "drag {k}");
        iterations = progress.iterations;
    }
    engine.release(10, false).unwrap();
    let mut steps = 0;
    while !engine.step(1).done {
        steps += 1;
        assert_eq!(far(engine.positions()), kept);
    }
    assert!(steps < DRAG_CAP as usize, "{steps}");
    let after = engine.result();
    assert_eq!(far(&after.positions), kept);
    assert_eq!(
        spot(&after.positions, 10),
        [at[0] + 0.1 * 55.0 * 30.0, at[1]]
    );
    // The region moved, its units counted, and the node stays pinned after more steps
    assert!(
        (0..120).any(|v| hops[v] == 1 && spot(&after.positions, v) != spot(&before.positions, v))
    );
    let used = after.chosen.budget.unwrap();
    assert!(used.units > units && used.planned >= used.units, "{used:?}");
    assert!(engine.progress().iterations > iterations);
    assert!(engine.step(1000).done);
    assert_eq!(
        spot(&engine.result().positions, 10),
        spot(&after.positions, 10)
    );
}

#[test]
fn a_second_drag_after_the_relax_is_done_starts_from_the_drawn_layout() {
    let input = ringed(120);
    let mut engine = create(&input, &LayoutOptions::preset(Preset::Classic)).unwrap();
    while !engine.step(1000).done {}
    let at = spot(&engine.result().positions, 10);
    engine.drag(10, at[0] + 100.0, at[1]).unwrap();
    while !engine.step(1).done {}
    let drawn = engine.positions().to_vec();
    // The same node again, once its relax is over: every other node starts where it was drawn
    engine.drag(10, at[0] + 110.0, at[1]).unwrap();
    let moved = (0..120)
        .filter(|&v| v != 10)
        .map(|v| {
            let (a, b) = (spot(&drawn, v), spot(engine.positions(), v));
            math::hypot(f64::from(a[0] - b[0]), f64::from(a[1] - b[1]))
        })
        .fold(0.0, f64::max);
    assert_eq!(moved, 0.0);
    // And the dragged node lands on its new target once the relax is done
    while !engine.step(1).done {}
    assert_eq!(spot(&engine.result().positions, 10), [at[0] + 110.0, at[1]]);
}

#[test]
fn the_same_drags_give_the_same_bytes() {
    let input = ringed(400);
    let once = || {
        let mut engine = create(&input, &LayoutOptions::preset(Preset::Classic)).unwrap();
        let mut frames = Vec::new();
        for k in 0..400 {
            if k % 7 == 0 {
                engine.drag(5, 10.0 * k as f32, -3.0).unwrap();
            }
            let done = engine.step(1).done;
            frames.push(bits(engine.positions()));
            if done && k > 300 {
                break;
            }
        }
        engine.release(5, true).unwrap();
        while !engine.step(1).done {}
        frames.push(bits(&engine.result().positions));
        frames
    };
    assert_eq!(once(), once());
}

#[test]
fn a_drag_is_the_same_however_often_the_frame_is_read() {
    let ring = ringed(400);
    let coarse = GraphInput::new(3_000, kosmeo_test_graphs::gnm(3_000, 9_000));
    for (input, aspect, budget) in [
        (&ring, None, WorkBudget::Auto),
        (&ring, Some([16.0, 9.0]), WorkBudget::Auto),
        // Levels cut short by the budget
        (&coarse, None, WorkBudget::Units(3_000)),
    ] {
        let run = |read: bool| {
            let options = LayoutOptions {
                frame: aspect,
                budget,
                ..LayoutOptions::preset(Preset::Classic)
            };
            let mut engine = create(input, &options).unwrap();
            for k in 0..1_000 {
                let at = 5.0 * k as f32;
                engine.drag(5, at, -3.0).unwrap();
                match k % 10 {
                    // Far out, let go and held again: an outlier the frame pulls in until it is held
                    3 => engine.drag(9, -9_000.0, at).unwrap(),
                    6 => engine.release(9, true).unwrap(),
                    8 => engine.drag(9, -at, at).unwrap(),
                    _ => {}
                }
                if read {
                    engine.positions();
                }
                // Two iterations in some steps, so a level ends and the next goes on within one
                let n = if k % 4 == 0 { input.node_count + 1 } else { 1 };
                if engine.step(n).done {
                    break;
                }
                if read {
                    engine.positions();
                }
            }
            bits(&engine.result().positions)
        };
        assert!(run(false) == run(true), "{aspect:?} {budget:?}");
    }
}

#[test]
fn unpin_frees_a_node_and_reopens_the_relax() {
    let input = ringed(120);
    let mut engine = create(&input, &LayoutOptions::preset(Preset::Classic)).unwrap();
    while !engine.step(1000).done {}
    let at = spot(&engine.result().positions, 20);
    let target = [at[0] + 200.0, at[1] + 200.0];
    engine.drag(20, target[0], target[1]).unwrap();
    while !engine.step(1000).done {}
    assert_eq!(spot(&engine.result().positions, 20), target);
    // Unpinned, it is pulled back towards its neighbours
    engine.release(20, true).unwrap();
    assert!(!engine.step(0).done);
    while !engine.step(1000).done {}
    let freed = spot(&engine.result().positions, 20);
    let back = |q: [f32; 2]| math::hypot(f64::from(q[0] - at[0]), f64::from(q[1] - at[1]));
    assert!(back(freed) < back(target), "{freed:?}");
    // A node neither dragged nor pinned: nothing happens
    engine.release(50, true).unwrap();
    assert!(engine.step(0).done);
}

#[test]
fn a_dragged_pin_moves_and_the_other_pins_stay() {
    let input = ringed(120);
    let (first, grown, previous) = expansion(&input, 7, 30);
    // place: "new" keeps every placed node; a caller pin with place: "all" is held the same way
    for place in [Place::New, Place::All] {
        let mut pinned = vec![false; 150];
        pinned[..120].fill(place == Place::New);
        pinned[40] = true;
        pinned[41] = true;
        let options = LayoutOptions {
            previous: Some(previous.clone()),
            pinned: Some(pinned),
            place,
            ..LayoutOptions::preset(Preset::Classic)
        };
        let mut engine = create(&grown, &options).unwrap();
        engine.step(1);
        let target = [spot(&first, 40)[0] + 30.0, spot(&first, 40)[1]];
        engine.drag(40, target[0], target[1]).unwrap();
        while !engine.step(1).done {
            assert_eq!(spot(engine.positions(), 40), target);
            assert_eq!(spot(engine.positions(), 41), spot(&first, 41), "{place:?}");
        }
        let p = engine.result().positions;
        assert_eq!(spot(&p, 40), target);
        assert_eq!(spot(&p, 41), spot(&first, 41));
        if place == Place::New {
            let others: Vec<usize> = (0..120).filter(|&v| v != 40).collect();
            assert!(others.iter().all(|&v| spot(&p, v) == spot(&first, v)));
        }
    }
}

#[test]
fn drag_refuses_where_it_isnt_built_and_bad_input() {
    let input = ringed(60);
    let refused = |options: LayoutOptions| {
        let mut engine = create(&input, &options).unwrap();
        (engine.drag(0, 1.0, 1.0), engine.release(0, true))
    };
    for options in [
        LayoutOptions::preset(Preset::Multilevel),
        LayoutOptions {
            dimensions: Dimensions::Three,
            ..LayoutOptions::preset(Preset::Classic)
        },
    ] {
        let (drag, release) = refused(options);
        assert_eq!(drag, Err(kosmeo_core::engine::DRAG_UNSUPPORTED));
        assert_eq!(release, Err(kosmeo_core::engine::DRAG_UNSUPPORTED));
    }
    let mut engine = create(&input, &LayoutOptions::preset(Preset::Classic)).unwrap();
    assert!(matches!(
        engine.drag(60, 0.0, 0.0),
        Err(LayoutError::OptionOutOfRange { option: "node", .. })
    ));
    assert!(matches!(
        engine.drag(0, f32::NAN, 0.0),
        Err(LayoutError::OptionOutOfRange { option: "drag", .. })
    ));
    assert!(matches!(
        engine.release(60, true),
        Err(LayoutError::OptionOutOfRange { option: "node", .. })
    ));
}

#[test]
fn multilevel_splits_a_large_iteration_across_steps_and_keeps_its_bytes() {
    let n = u32::try_from(crate::run::PART).expect("PART fits in u32") + 1_000;
    let input = GraphInput::new(n, kosmeo_test_graphs::gnm(n, 4 * n));
    let options = LayoutOptions {
        measures: Some(false),
        ..LayoutOptions::preset(Preset::Multilevel)
    };
    let whole = run(&input, &options);
    let mut engine = create(&input, &options).expect("multilevel is built");
    // A call that runs part of an iteration ends with the iteration count, the level and done all unchanged
    let mut partial = 0;
    loop {
        let before = engine.progress();
        let step = engine.step(1);
        let after = engine.progress();
        if step.done {
            break;
        }
        if after.iterations == before.iterations && after.level == before.level {
            partial += 1;
        }
    }
    assert!(partial > 0, "no step ran part of an iteration");
    let parts = engine.result();
    assert_eq!(whole.positions, parts.positions);
}

/// A 2,000-node grid, its cluster levels down to 200 nodes, and the coarsest placed on a circle.
fn coarse_case() -> (GraphInput, Vec<crate::coarsen::Level>, Vec<[f64; 2]>) {
    // A 40 by 50 grid: sparse and structured, so it coarsens to a sparse coarse graph as real graphs do (a random
    // graph coarsens to a near-complete one)
    let mut edges = Vec::new();
    for v in 0..2_000_u32 {
        if v % 40 != 39 {
            edges.push([v, v + 1]);
        }
        if v + 40 < 2_000 {
            edges.push([v, v + 40]);
        }
    }
    let input = GraphInput::new(2_000, edges);
    let graph = Graph::new(&input);
    let levels = crate::cluster::cluster(&graph, 200, 0.75, &mut kosmeo_core::rng::Rng::new(3));
    let count = levels.last().expect("it coarsens").graph.node_count();
    let p = (0..count)
        .map(|v| {
            let a = std::f64::consts::TAU * v as f64 / count as f64;
            [50.0 * math::cos(a), 50.0 * math::sin(a)]
        })
        .collect();
    (input, levels, p)
}

#[test]
fn a_coarse_start_refines_down_to_every_node() {
    let (input, levels, p) = coarse_case();
    let mut engine = crate::create_coarse::<2>(&input, &LayoutOptions::default(), levels, p, false)
        .expect("a coarse start");
    while !engine.step(1_000).done {}
    let result = engine.result();
    assert_eq!(result.positions.len(), 2 * 2_000);
    assert!(result.positions.iter().all(|x| x.is_finite()));
    // Read up to scale: edges at a cold `classic` run's length
    let classic = run(&input, &LayoutOptions::preset(Preset::Classic)).measures;
    let mean = result.measures.length_mean;
    let cold = classic.length_mean;
    assert!(
        (mean / cold - 1.0).abs() < 0.1,
        "mean edge {mean} against {cold}"
    );
    // And the release bar's overlaps: within 10 % of a cold `classic` run's
    let (overlaps, cold) = (result.measures.node_overlaps, classic.node_overlaps);
    assert!(
        overlaps as f64 <= 1.1 * cold as f64,
        "{overlaps} overlaps against {cold}"
    );
}

#[test]
fn a_crowded_coarse_start_untangles_after_the_room_growth() {
    // A random graph clusters into a dense coarse graph: before the growth its boxes leave no room to move into
    let input = GraphInput::new(1_000, kosmeo_test_graphs::gnm(1_000, 4_000));
    let graph = Graph::new(&input);
    let levels = crate::cluster::cluster(&graph, 300, 0.75, &mut kosmeo_core::rng::Rng::new(7));
    let count = levels.last().expect("it coarsens").graph.node_count();
    let p: Vec<[f64; 2]> = (0..count)
        .map(|v| {
            let a = std::f64::consts::TAU * v as f64 / count as f64;
            [50.0 * math::cos(a), 50.0 * math::sin(a)]
        })
        .collect();
    let options = LayoutOptions {
        gravity: Some(kosmeo_core::options::COARSE_GRAVITY),
        measures: Some(true),
        ..LayoutOptions::default()
    };
    let crossings = |crowded: bool| {
        let mut engine =
            crate::create_coarse::<2>(&input, &options, levels.clone(), p.clone(), crowded)
                .expect("a coarse start");
        while !engine.step(1_000).done {}
        engine.result().measures.crossings
    };
    let (late, early) = (crossings(true), crossings(false));
    assert!(late < early, "{late} crossings against {early}");
}

#[test]
fn a_coarse_start_refuses_what_it_would_ignore() {
    let (input, levels, p) = coarse_case();
    let ignored = [
        (
            "previous",
            LayoutOptions {
                previous: Some(vec![0.0; 2 * 2_000]),
                ..LayoutOptions::default()
            },
        ),
        (
            "pinned",
            LayoutOptions {
                pinned: Some(vec![false; 2_000]),
                ..LayoutOptions::default()
            },
        ),
        (
            "start",
            LayoutOptions {
                start: kosmeo_core::Start::Given(vec![0.0; 2 * 2_000]),
                ..LayoutOptions::default()
            },
        ),
    ];
    for (option, options) in ignored {
        assert_eq!(crate::coarse_refusal(&options), Some(option));
        let refused = crate::create_coarse::<2>(&input, &options, levels.clone(), p.clone(), false);
        assert!(
            matches!(refused, Err(LayoutError::Unsupported { option: o, .. }) if o == option),
            "{option}"
        );
    }
}

#[test]
fn a_coarse_start_keeps_its_shape() {
    let (input, levels, _) = coarse_case();
    let count = levels.last().expect("it coarsens").graph.node_count();
    // The coarsest nodes split in two halves, placed far apart on x: their members stay on their side
    let half = count / 2;
    let p: Vec<[f64; 2]> = (0..count)
        .map(|v| [if v < half { -100.0 } else { 100.0 }, (v % half) as f64])
        .collect();
    let mut up: Vec<u32> = (0..2_000).collect();
    for level in &levels {
        for v in &mut up {
            *v = level.parent[*v as usize];
        }
    }
    let mut engine = crate::create_coarse::<2>(&input, &LayoutOptions::default(), levels, p, false)
        .expect("a coarse start");
    while !engine.step(1_000).done {}
    let x = engine.result().positions;
    let mean = |left: bool| {
        let xs: Vec<f64> = (0..2_000)
            .filter(|&v| ((up[v] as usize) < half) == left)
            .map(|v| f64::from(x[2 * v]))
            .collect();
        xs.iter().sum::<f64>() / xs.len() as f64
    };
    assert!(mean(true) < mean(false), "{} {}", mean(true), mean(false));
}

#[test]
fn the_quadtree_at_classic_s_theta_is_near_the_sum_over_pairs() {
    let n = 2_000;
    let graph = Graph::new(&GraphInput::new(
        n,
        kosmeo_test_graphs::clustered(n, 4 * n).edges,
    ));
    let settings = crate::forces::classic::Settings::inferred(n as usize);
    let mut run = FixedClassic::new(&graph, None, settings);
    let mut p = crate::spiral(n as usize);
    for _ in 0..30 {
        run.iterate(&mut p);
    }
    let q: Vec<[i32; 2]> = p.iter().map(|x| x.map(kosmeo_fixed::quantise)).collect();
    let mass: Vec<u32> = (0..n as usize)
        .map(|v| 1 + u32::try_from(graph.neighbours(v).len()).expect("small"))
        .collect();
    let [(want, all), (got, pairs)] = [0, 230].map(|theta| {
        let mut out = vec![[0_i64; 2]; p.len()];
        let pairs = kosmeo_fixed::Tree::new(&q, &mass, theta).repulsions(&mut out);
        (out, pairs)
    });
    // About 200 a node of 2,000
    assert!(pairs * 5 < all, "{pairs} pairs of {all}");
    let largest = want
        .iter()
        .map(|f| math::hypot(f[0] as f64, f[1] as f64))
        .fold(0.0, f64::max);
    for (v, (got, want)) in got.iter().zip(&want).enumerate() {
        let miss = math::hypot((got[0] - want[0]) as f64, (got[1] - want[1]) as f64);
        assert!(miss <= 0.03 * largest, "node {v}: {miss} against {largest}");
    }
}

mod fixed_spring {
    use super::*;

    #[test]
    fn integer_multilevel_is_the_same_twice() {
        let input = GraphInput::new(9_001, kosmeo_test_graphs::clustered(9_001, 36_004).edges);
        let options = LayoutOptions::preset(Preset::Multilevel);
        let (a, b) = (run(&input, &options), run(&input, &options));
        assert!(a.positions.iter().all(|x| x.is_finite()));
        assert_eq!(a.positions, b.positions);
    }

    #[test]
    fn integer_multilevel_prolongs_in_q8() {
        crate::run::OFF_GRID.with_borrow_mut(Vec::clear);
        let input = GraphInput::new(2_000, kosmeo_test_graphs::clustered(2_000, 8_000).edges);
        run(&input, &LayoutOptions::preset(Preset::Multilevel));
        let off = crate::run::OFF_GRID.take();
        assert!(!off.is_empty(), "no level change recorded");
        assert!(off.iter().all(|&count| count == 0), "{off:?}");
    }
}

mod fixed_classic {
    use super::*;

    fn clustered(n: u32) -> GraphInput {
        GraphInput::new(n, kosmeo_test_graphs::clustered(n, 4 * n).edges)
    }

    #[test]
    fn integer_classic_is_the_same_twice() {
        let input = clustered(9_001);
        let options = LayoutOptions::preset(Preset::Classic);
        let (a, b) = (run(&input, &options), run(&input, &options));
        assert!(a.positions.iter().all(|x| x.is_finite()));
        assert_eq!(a.positions, b.positions);
    }

    #[test]
    fn integer_classic_prolongs_in_q8() {
        crate::run::OFF_GRID.with_borrow_mut(Vec::clear);
        run(&clustered(2_000), &LayoutOptions::preset(Preset::Classic));
        let off = crate::run::OFF_GRID.take();
        assert!(!off.is_empty(), "no level change recorded");
        assert!(off.iter().all(|&count| count == 0), "{off:?}");
    }

    #[test]
    fn pinned_nodes_keep_positions_off_the_q8_grid() {
        let input = clustered(300);
        let mut previous = run(&input, &LayoutOptions::preset(Preset::Classic)).positions;
        // A 1,000th of a unit is no whole 256th
        for x in &mut previous {
            *x += 0.001;
        }
        let options = LayoutOptions {
            previous: Some(previous.clone()),
            pinned: Some((0..300).map(|v| v < 200).collect()),
            ..LayoutOptions::preset(Preset::Classic)
        };
        let mut engine = create(&input, &options).expect("classic warm starts");
        let mut done = false;
        while !done {
            done = engine.step(1).done;
            assert_eq!(engine.positions()[..400], previous[..400]);
        }
        assert_eq!(engine.result().positions[..400], previous[..400]);
    }

    #[test]
    fn given_positions_beyond_the_clamp_stay_finite() {
        let input = clustered(300);
        let options = LayoutOptions {
            start: Start::Given(
                (0..600)
                    .map(|i| if i % 2 == 0 { 5.0e6 } else { -5.0e6 + i as f32 })
                    .collect(),
            ),
            ..LayoutOptions::preset(Preset::Classic)
        };
        let (a, b) = (run(&input, &options), run(&input, &options));
        assert!(a.positions.iter().all(|x| x.is_finite()));
        assert_eq!(a.positions, b.positions);
    }

    #[test]
    fn a_given_start_far_from_the_origin_is_the_same_start_near_it() {
        // A 30 x 30 street grid, its blocks 128 wide
        let (k, at) = (30_u32, |v: u32| [v % 30, v / 30].map(|x| 128.0 * x as f32));
        let edges = (0..k * k)
            .flat_map(|v| {
                let right = (v % k + 1 < k).then_some([v, v + 1]);
                let down = (v / k + 1 < k).then_some([v, v + k]);
                [right, down]
            })
            .flatten()
            .collect();
        let input = GraphInput::new(k * k, edges);
        let from = |far: f32| {
            let start = (0..k * k).flat_map(|v| at(v).map(|x| x + far)).collect();
            let options = LayoutOptions {
                start: Start::Given(start),
                ..LayoutOptions::preset(Preset::Classic)
            };
            run(&input, &options).positions
        };
        // 2^23: every position is exact in f32
        let (near, far) = (from(0.0), from(8_388_608.0));
        let mut spots: Vec<[u32; 2]> = far
            .as_chunks::<2>()
            .0
            .iter()
            .map(|q| q.map(f32::to_bits))
            .collect();
        spots.sort_unstable();
        spots.dedup();
        assert_eq!(spots.len(), 900);
        assert_eq!(near, far);
    }
}

/// What [`elsewhere`] does with each level it takes.
#[derive(Clone, Copy)]
enum Away {
    /// Runs it to its end.
    Whole,
    /// Hands it back after this many iterations.
    Back(usize),
    /// Shows a frame after this many iterations, then gives up on it.
    Dropped(usize),
}

/// Forces built from a job alone, as a GPU's are.
enum Far<const D: usize> {
    Classic(Box<FixedClassic<D>>),
    Spring(FixedSpring<D>),
}

impl<const D: usize> Far<D> {
    fn of(job: &LevelJob) -> (Self, LevelStop) {
        if job.constants[0] & SPRING_LEVEL != 0 {
            let (forces, stop) = FixedSpring::from_job(job);
            (Self::Spring(forces), stop)
        } else {
            let (forces, stop) = FixedClassic::from_job(job);
            (Self::Classic(Box::new(forces)), stop)
        }
    }

    /// One iteration: what it did and the units it took.
    fn iterate(&mut self, p: &mut [[f64; D]]) -> (Moved, u64) {
        match self {
            Self::Classic(forces) => (forces.iterate(p), forces.evaluations()),
            Self::Spring(forces) => (forces.iterate(p), forces.evaluations()),
        }
    }

    fn state(&self) -> LevelState {
        match self {
            Self::Classic(forces) => forces.state(),
            Self::Spring(forces) => forces.state(),
        }
    }
}

/// A job's start in layout units.
fn started<const D: usize>(job: &LevelJob) -> Vec<[f64; D]> {
    let places = job.start.as_chunks().0.iter();
    places.map(|q| q.map(kosmeo_fixed::to_f64)).collect()
}

/// Positions as a level's run lists them.
fn listed<const D: usize>(p: &[[f64; D]]) -> Vec<i32> {
    let list = p.as_flattened().iter();
    list.map(|&x| kosmeo_fixed::quantise(x)).collect()
}

/// Runs `engine` to the end, with every level it hands out run by forces built from the job alone, as a GPU's are;
/// returns the levels it handed out.
fn elsewhere<const D: usize>(engine: &mut dyn Engine, away: Away) -> u32 {
    let mut levels = 0;
    loop {
        while let Some(Job::Level(job)) = engine.take_level(0) {
            levels += 1;
            let (mut forces, stop) = Far::<D>::of(&job);
            let mut p = started(&job);
            let mut costs = Vec::new();
            loop {
                let (moved, cost) = forces.iterate(&mut p);
                costs.push(cost);
                let settled = stop.settled(&moved, p.len(), u32::try_from(costs.len()).unwrap());
                let ended = settled
                    || costs.len() >= stop.cap as usize
                    || costs.iter().sum::<u64>() >= stop.allowance;
                let positions = listed(&p);
                let back = match away {
                    Away::Whole => false,
                    Away::Back(after) => costs.len() == after,
                    Away::Dropped(after) => costs.len() == after,
                };
                if matches!(away, Away::Dropped(_)) && (back || ended) {
                    engine.level_frame(&positions, &costs);
                    break;
                }
                if back || ended {
                    let taken = engine.give_level(&LevelRun {
                        positions,
                        energy_q16: moved.energy_q16,
                        settled,
                        state: (!ended).then(|| forces.state()),
                        costs,
                    });
                    assert!(taken);
                    break;
                }
            }
            if matches!(away, Away::Dropped(_)) {
                break;
            }
        }
        if engine.step(1).done {
            return levels;
        }
    }
}

/// The runs whose levels can go elsewhere, by name.
fn takeable() -> Vec<(&'static str, GraphInput, LayoutOptions)> {
    let classic = LayoutOptions::preset(Preset::Classic);
    let clustered = kosmeo_test_graphs::clustered(1_000, 4_000).edges;
    let weighted = GraphInput {
        edge_weights: Some(
            (0..clustered.len())
                .map(|e| 0.01 * (1 + e % 700) as f32)
                .collect(),
        ),
        ..GraphInput::new(1_000, clustered.clone())
    };
    let clustered = GraphInput::new(1_000, clustered);
    let gnm = GraphInput::new(1_000, kosmeo_test_graphs::gnm(1_000, 4_000));
    let spring = [
        ("multilevel gnm", gnm.clone(), WorkBudget::Auto),
        ("multilevel clustered", clustered.clone(), WorkBudget::Auto),
        (
            "multilevel under a budget that cuts levels",
            gnm.clone(),
            WorkBudget::Units(2_000_000),
        ),
    ]
    .map(|(name, input, budget)| {
        let options = LayoutOptions {
            budget,
            ..LayoutOptions::preset(Preset::Multilevel)
        };
        (name, input, options)
    });
    let mut runs = vec![
        ("gnm", gnm.clone(), classic.clone()),
        ("clustered", clustered, classic.clone()),
        ("weighted", weighted.clone(), classic.clone()),
        (
            "every option",
            weighted,
            LayoutOptions {
                motion: Some(kosmeo_core::Motion::Smooth),
                hubs: Hubs::Outside,
                cluster_separation: 0.5,
                gravity: Some(3.0),
                gravity_grows: false,
                edge_weight_power: 2.0,
                theta: 0.7,
                max_iterations: Some(60),
                ..classic.clone()
            },
        ),
        (
            "a budget that cuts levels",
            gnm.clone(),
            LayoutOptions {
                budget: WorkBudget::Units(2_000_000),
                ..classic.clone()
            },
        ),
        (
            "framed",
            gnm,
            LayoutOptions {
                frame: Some([1_200.0, 500.0]),
                ..classic
            },
        ),
    ];
    runs.extend(spring);
    runs
}

/// Each of [`takeable`] with its levels run as `away` says ends exactly as it does here.
fn same_elsewhere(away: Away) {
    for (name, input, options) in takeable() {
        same_on::<2>(away, name, &input, &options);
    }
}

fn same_on<const D: usize>(away: Away, name: &str, input: &GraphInput, options: &LayoutOptions) {
    let mut here = create(input, options).expect("built");
    while !here.step(1).done {}
    let mut there = create(input, options).expect("built");
    let levels = elsewhere::<D>(&mut *there, away);
    assert!(levels > 1, "{name}: {levels} levels handed out");
    assert_eq!(there.budget(), here.budget(), "{name}");
    assert_eq!(there.progress(), here.progress(), "{name}");
    assert_eq!(there.result(), here.result(), "{name}");
}

#[test]
fn a_level_in_space_run_elsewhere_gives_the_same_bytes() {
    let names = ["gnm", "every option", "multilevel gnm"];
    let runs = takeable()
        .into_iter()
        .filter(|(name, ..)| names.contains(name));
    for (name, input, options) in runs {
        let options = LayoutOptions {
            dimensions: Dimensions::Three,
            ..options
        };
        for away in [Away::Whole, Away::Back(7), Away::Dropped(7)] {
            same_on::<3>(away, name, &input, &options);
        }
    }
}

#[test]
fn a_level_run_elsewhere_gives_the_same_bytes() {
    same_elsewhere(Away::Whole);
}

#[test]
fn a_level_run_elsewhere_and_handed_back_half_way_goes_on_alike() {
    for after in [1, 7, 50] {
        same_elsewhere(Away::Back(after));
    }
}

#[test]
fn a_level_dropped_elsewhere_is_done_again_alike() {
    for after in [1, 7] {
        same_elsewhere(Away::Dropped(after));
    }
}

#[test]
fn a_settled_start_s_level_run_elsewhere_gives_the_same_bytes() {
    let input = GraphInput::new(1_000, kosmeo_test_graphs::clustered(1_000, 4_000).edges);
    let multilevel = LayoutOptions::preset(Preset::Multilevel);
    let options = LayoutOptions {
        start: Start::Given(run(&input, &multilevel).positions),
        ..multilevel
    };
    for away in [Away::Whole, Away::Back(3)] {
        let mut there = create(&input, &options).expect("built");
        assert_eq!(elsewhere::<2>(&mut *there, away), 1);
        assert_eq!(there.result(), run(&input, &options));
    }
}

#[test]
fn no_multilevel_level_is_handed_out_between_parts() {
    let input = GraphInput::new(5_000, kosmeo_test_graphs::clustered(5_000, 15_000).edges);
    let options = LayoutOptions::preset(Preset::Multilevel);
    let mut engine = create(&input, &options).expect("built");
    let (mut before, mut parts) = ((0, 0), 0);
    while parts < 10 && !engine.step(1).done {
        let at = engine.progress();
        let now = (at.iterations, at.level);
        // A level without iterations would have moved on to the next
        if now == before {
            assert!(engine.take_level(0).is_none(), "an iteration under way");
            parts += 1;
        }
        before = now;
    }
    assert_eq!(parts, 10);
}

#[test]
fn a_run_that_is_not_the_level_s_is_refused() {
    let (_, input, options) = takeable().swap_remove(0);
    let mut engine = create(&input, &options).expect("built");
    let run = |nodes: usize| LevelRun {
        positions: vec![0; 2 * nodes],
        costs: vec![1],
        energy_q16: 0,
        settled: true,
        state: None,
    };
    assert!(!engine.give_level(&run(1)), "no level is out");
    let Some(Job::Level(job)) = engine.take_level(0) else {
        panic!("a level")
    };
    let nodes = job.node.len();
    assert!(!engine.give_level(&run(nodes + 1)), "another level's");
    let unfinished = LevelRun {
        settled: false,
        ..run(nodes)
    };
    assert!(
        !engine.give_level(&unfinished),
        "cut short, without a state"
    );
    assert!(engine.take_level(0).is_some(), "it starts again here");
    for (force, rest, convergence) in [(1, 0, 0), (0, 1, 0), (0, 0, 1)] {
        let short = LevelRun {
            state: Some(LevelState {
                force: vec![0; 2 * nodes - force],
                rest: vec![0; 2 * nodes - rest],
                convergence: vec![65_536; nodes - convergence],
                speed: 65_536,
                efficiency: 65_536,
            }),
            ..unfinished.clone()
        };
        assert!(!engine.give_level(&short), "a state of other nodes");
    }
    assert!(engine.give_level(&run(nodes)));
}

#[test]
fn frames_of_a_level_elsewhere_show_its_positions() {
    let (_, input, options) = takeable().swap_remove(0);
    let mut here = create(&input, &options).expect("built");
    let mut there = create(&input, &options).expect("built");
    let Some(Job::Level(job)) = there.take_level(0) else {
        panic!("hands out its coarsest level")
    };
    let (mut forces, _) = Far::<2>::of(&job);
    let mut p = started(&job);
    let mut costs = Vec::new();
    for _ in 0..5 {
        costs.push(forces.iterate(&mut p).1);
        here.step(1);
        there.level_frame(&listed(&p), &costs);
        assert_eq!(there.positions(), here.positions());
        assert_eq!(there.progress(), here.progress());
    }
    // A stop takes the last frame as it stands
    here.finish();
    there.finish();
    assert_eq!(there.result(), here.result());
}

#[test]
fn a_run_finished_with_a_level_out_still_drags() {
    let (_, input, options) = takeable().swap_remove(0);
    let mut engine = create(&input, &options).expect("built");
    engine.take_level(0).expect("its coarsest level");
    engine.finish();
    let before = engine.result().positions;
    engine.drag(3, 10.0, 10.0).expect("drags");
    while !engine.step(1).done {}
    let after = engine.result().positions;
    assert_eq!(after.len(), before.len());
    assert_eq!(after[6..8], [10.0, 10.0]);
}

#[test]
fn runs_that_stay_here_hand_out_no_level() {
    let (_, input, options) = takeable().swap_remove(0);
    let none = |name: &str, options: &LayoutOptions| {
        let mut engine = create(&input, options).expect("built");
        assert!(engine.take_level(0).is_none(), "{name}");
    };
    let start: Vec<f32> = run(&input, &options).positions;
    none(
        "warm",
        &LayoutOptions {
            previous: Some(start),
            ..options.clone()
        },
    );
    let mut engine = create(&input, &options).expect("built");
    assert!(
        engine.take_level(1_000).is_none(),
        "the coarsest level has fewer nodes"
    );
    engine.step(1);
    assert!(engine.take_level(0).is_none(), "a level under way");
    let mut engine = create(&input, &options).expect("built");
    engine.drag(3, 10.0, 10.0).expect("drags");
    assert!(engine.take_level(0).is_none(), "a held node");
}
