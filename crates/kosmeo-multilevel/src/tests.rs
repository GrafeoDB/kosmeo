//! The engine's tests: determinism, the corners of section 12, the options, and quality on the lab's seven graphs.

use kosmeo_core::boxes::Boxes;
use kosmeo_core::geometry::Point;
use kosmeo_core::math;
use kosmeo_core::measure::hard_overlaps;
use kosmeo_core::{Dimensions, Graph, Hide, LayoutResult};

use super::*;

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

/// The lab's seven graphs with their captions, and the crossings of the lab's ForceAtlas2 (networkx, grafeo-ui's
/// settings) and of Graphviz sfdp.
fn lab_graphs() -> Vec<(String, GraphInput, u32, u32)> {
    let text = include_str!("../tests/fixtures/lab.txt");
    let mut graphs = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(head) = lines.next() {
        let words: Vec<&str> = head.split(' ').collect();
        let number = |i: usize| words[i].parse::<u32>().expect("a count");
        let widths: Vec<[f32; 2]> = lines
            .next()
            .expect("captions follow the head")
            .split(' ')
            .map(|w| [w.parse().expect("a width"), 12.0])
            .collect();
        let mut edges = Vec::new();
        while let Some(line) = lines.next_if(|line| !line.starts_with("graph")) {
            let (a, b) = line.split_once(' ').expect("an edge");
            edges.push([a.parse().expect("a node"), b.parse().expect("a node")]);
        }
        let input = GraphInput {
            caption: Some(widths),
            ..GraphInput::new(number(2), edges)
        };
        graphs.push((words[1].to_owned(), input, number(3), number(4)));
    }
    graphs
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
    let (graph, boxes) = (Graph::new(&input), Boxes::new(&input));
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
    let (graph, boxes) = (Graph::new(&input), Boxes::new(&input));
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
    // The spring forces of `multilevel` take no warm start yet
    let spring = || LayoutOptions::preset(Preset::Multilevel);
    for (options, option) in [
        (
            LayoutOptions {
                previous: Some(vec![0.0; 4]),
                ..spring()
            },
            "previous",
        ),
        (
            LayoutOptions {
                pinned: Some(vec![false; 2]),
                ..spring()
            },
            "pinned",
        ),
    ] {
        assert_eq!(
            create(&input, &options).err(),
            Some(LayoutError::Unsupported {
                option,
                layout: "multilevel"
            })
        );
    }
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
fn the_lab_graphs_cross_about_as_often_as_forceatlas2_and_sfdp() {
    for (name, input, atlas, sfdp) in lab_graphs() {
        for (preset, reference) in [(Preset::Classic, atlas), (Preset::Multilevel, sfdp)] {
            let result = run(&input, &LayoutOptions::preset(preset));
            let m = &result.measures;
            println!(
                "{name} {preset:?}: crossings {} against {reference}, overlaps {} + {}, stress {}",
                m.crossings, m.node_overlaps, m.node_edge, m.stress
            );
            assert_eq!(m.node_overlaps + m.node_edge, 0, "{name} {preset:?}");
            // Design 14.2 holds multilevel to 1.1 times sfdp's crossings; classic is held to the same against FA2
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

#[test]
fn a_frame_clears_the_box_overlaps_as_drawn() {
    // grafeo-ui's case: sizes in pixels and a stage the layout is fitted to; the result is measured as drawn
    let input = GraphInput {
        size: Some(vec![7.0; 300]),
        ..GraphInput::new(300, kosmeo_test_graphs::clustered(300, 1_200).edges)
    };
    let (graph, pixels) = (Graph::new(&input), Boxes::new(&input));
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
