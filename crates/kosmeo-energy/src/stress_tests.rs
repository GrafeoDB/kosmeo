//! `stress`: the descent as the engine's first phase, in the plane and in space.

use kosmeo_core::engine::{Job, LevelRun};
use kosmeo_core::{
    Dimensions, Engine, GraphInput, LayoutOptions, LayoutResult, Preset, Term, WorkBudget,
};
use kosmeo_test_graphs::clustered;

use crate::create;
use crate::optimise::sgd::tests::replay;

fn options(dimensions: Dimensions) -> LayoutOptions {
    LayoutOptions {
        dimensions,
        ..LayoutOptions::preset(Preset::Stress)
    }
}

const BOTH: [Dimensions; 2] = [Dimensions::Two, Dimensions::Three];

fn input() -> GraphInput {
    GraphInput::new(300, clustered(300, 1_200).edges)
}

fn start(input: &GraphInput, options: &LayoutOptions) -> Box<dyn Engine> {
    create(input, options).expect("stress is built")
}

fn run(input: &GraphInput, options: &LayoutOptions) -> LayoutResult {
    let mut run = start(input, options);
    while !run.step(1_000).done {}
    run.result()
}

/// The greatest distance from the origin along an axis.
fn extent(positions: &[f32]) -> f32 {
    positions.iter().fold(0.0, |most, x| most.max(x.abs()))
}

#[test]
fn the_descent_beats_the_annealing_it_replaces() {
    let flat = run(&input(), &options(Dimensions::Two)).measures;
    assert_eq!(flat.node_overlaps, 0);
    // Annealed: stress 0.284 and 43,658 crossings
    assert!(flat.stress < 0.18, "stress {}", flat.stress);
    assert!(flat.crossings < 25_000, "{} crossings", flat.crossings);
    let space = run(&input(), &options(Dimensions::Three)).measures;
    assert_eq!(space.node_overlaps, 0);
    assert!(space.stress < 0.18, "stress in space {}", space.stress);
}

#[test]
fn stepping_in_pieces_equals_one_run_and_progress_never_falls() {
    for dimensions in BOTH {
        let (input, options) = (input(), options(dimensions));
        let whole = run(&input, &options);
        let mut pieces = start(&input, &options);
        let mut last = 0.0;
        loop {
            let step = pieces.step(7);
            assert!(step.fraction >= last && pieces.progress().fraction == step.fraction);
            assert_eq!(step.done, step.fraction >= 1.0);
            last = step.fraction;
            if step.done {
                break;
            }
        }
        assert_eq!(pieces.result().positions, whole.positions);
        assert_eq!(pieces.positions(), whole.positions);
    }
}

#[test]
fn frames_grow_into_the_results_size() {
    let input = input();
    for options in [
        options(Dimensions::Two),
        options(Dimensions::Three),
        LayoutOptions {
            frame: Some([1_280.0, 800.0]),
            ..options(Dimensions::Two)
        },
    ] {
        let mut run = start(&input, &options);
        let mut last = run.positions().to_vec();
        // A frame a round or so
        while !run.step(300).done {
            last = run.positions().to_vec();
        }
        let end = run.result().positions;
        let grown = extent(&end) / extent(&last);
        assert!(
            (0.9..1.1).contains(&grown),
            "the last frame jumps by {grown}"
        );
        // Nor turns: the nodes are where they were, to a tenth of the layout
        let moved: f32 = end
            .iter()
            .zip(&last)
            .map(|(a, b)| (a - b).abs())
            .sum::<f32>()
            / end.len() as f32;
        assert!(moved < 0.1 * extent(&end), "nodes jump by {moved}");
    }
}

#[test]
fn a_stopped_run_ends_clean() {
    for dimensions in BOTH {
        for steps in [0, 1, 1_000, 6_000] {
            let mut run = start(&input(), &options(dimensions));
            run.step(steps);
            let share = run.progress().fraction;
            run.finish();
            let result = run.result();
            assert!(share < 1.0);
            assert_eq!(
                result.measures.node_overlaps, 0,
                "{dimensions:?} after {steps}"
            );
            assert_eq!(result.chosen.stopped, Some(share));
            assert_eq!(run.progress().fraction, 1.0);
            assert_eq!(run.positions(), result.positions);
        }
    }
}

#[test]
fn small_and_edgeless_graphs_lay_out() {
    for dimensions in BOTH {
        for (nodes, edges) in [
            (0, vec![]),
            (1, vec![]),
            (2, vec![[0, 1]]),
            (3, vec![[0, 1]]),
            (9, vec![]),
        ] {
            let result = run(&GraphInput::new(nodes, edges), &options(dimensions));
            assert!(result.positions.iter().all(|x| x.is_finite()));
            assert_eq!(result.measures.node_overlaps, 0);
        }
    }
}

#[test]
fn a_budget_is_in_pair_steps_and_never_passed() {
    let input = input();
    let full = run(&input, &options(Dimensions::Two))
        .chosen
        .budget
        .expect("a budget");
    // 300 nodes in one piece: every pair, 30 times
    assert_eq!(
        (full.units, full.planned, full.auto, full.cut),
        (30 * 44_850, 30 * 44_850, true, false)
    );
    for (budget, units) in [(200_000, Some(4 * 44_850)), (1_000, None)] {
        let cut = LayoutOptions {
            budget: WorkBudget::Units(budget),
            ..options(Dimensions::Two)
        };
        let result = run(&input, &cut);
        let used = result.chosen.budget.expect("a budget");
        assert!(used.units <= budget && used.cut && !used.auto, "{used:?}");
        assert!(units.is_none_or(|units| units == used.units), "{used:?}");
        assert_eq!(result.measures.node_overlaps, 0);
    }
}

#[test]
fn another_terms_weight_anneals_from_the_descent() {
    let input = input();
    for dimensions in BOTH {
        let plain = run(&input, &options(dimensions));
        let length = LayoutOptions {
            term_weights: vec![(Term::Length, 2_000.0)],
            ..options(dimensions)
        };
        let annealed = run(&input, &length);
        assert!(
            annealed.measures.length_mean < plain.measures.length_mean,
            "{dimensions:?}"
        );
        assert!(
            annealed.chosen.budget.map(|b| b.units) > plain.chosen.budget.map(|b| b.units),
            "{dimensions:?}"
        );
        // The stress weight alone changes nothing: there is nothing to weigh it against
        let heavier = LayoutOptions {
            term_weights: vec![(Term::Stress, 5_000.0)],
            ..options(dimensions)
        };
        assert_eq!(run(&input, &heavier).positions, plain.positions);
    }
}

#[test]
fn one_length_for_every_edge_is_the_layout_without_lengths() {
    // Over every pair, and from 1,000 nodes over edges and pivots
    for (nodes, count) in [(300, 1_200), (1_000, 2_000)] {
        for dimensions in BOTH {
            let plain = GraphInput::new(nodes, clustered(nodes, count).edges);
            let even = GraphInput {
                edge_lengths: Some(vec![1.0; plain.edges.len()]),
                ..plain.clone()
            };
            let options = options(dimensions);
            assert_eq!(
                run(&even, &options),
                run(&plain, &options),
                "{dimensions:?}"
            );
        }
    }
}

#[test]
fn lengths_are_met_where_the_graph_allows_and_measured_against_them() {
    // A tree of 1,200 nodes, over edges and pivots, and its first 200 nodes over every pair
    for nodes in [200, 1_200] {
        let lengths: Vec<f32> = (1..nodes)
            .map(|v| [1.0, 2.0, 5.0][v as usize % 3])
            .collect();
        let tree = GraphInput {
            edge_lengths: Some(lengths.clone()),
            ..GraphInput::new(nodes, (1..nodes).map(|v| [(v - 1) / 3, v]).collect())
        };
        for dimensions in BOTH {
            let result = run(&tree, &options(dimensions));
            let d = dimensions.count();
            let drawn = |&[a, b]: &[u32; 2]| {
                let at = |v: u32, k: usize| f64::from(result.positions[d * v as usize + k]);
                (0..d)
                    .map(|k| kosmeo_core::math::powi(at(a, k) - at(b, k), 2))
                    .sum::<f64>()
                    .sqrt()
            };
            let mean = |length: f32| {
                let own = tree
                    .edges
                    .iter()
                    .zip(&lengths)
                    .filter(|(_, l)| **l == length);
                let (sum, count) = own.fold((0.0, 0.0), |(s, c), (e, _)| (s + drawn(e), c + 1.0));
                sum / count
            };
            let ratios = [mean(2.0) / mean(1.0), mean(5.0) / mean(2.0)];
            assert!(
                ratios.iter().all(|r| *r > 1.2),
                "{nodes}, {dimensions:?}: {ratios:?}"
            );
        }
    }
}

#[test]
fn restarts_keep_the_run_of_lowest_energy() {
    for dimensions in [Dimensions::Two, Dimensions::Three] {
        let options = LayoutOptions {
            restarts: 3,
            ..options(dimensions)
        };
        let mut run = crate::create(&input(), &options).unwrap();
        while !run.step(1_000).done {}
        assert!(run.energy().is_some_and(f64::is_finite), "{dimensions:?}");
        let result = run.result();
        assert_eq!(result.chosen.restarts.map(|[runs, _]| runs), Some(3));
        assert_eq!(result.measures.node_overlaps, 0);
    }
}

/// 30 hubs in a ring with 20 leaves each, and a path of 30 nodes hanging off the first.
fn hubs() -> GraphInput {
    let mut edges = Vec::new();
    for hub in 0..30 {
        edges.push([hub, (hub + 1) % 30]);
        edges.extend((0..20).map(|leaf| [hub, 30 + 20 * hub + leaf]));
    }
    edges.push([0, 630]);
    edges.extend((630..659).map(|v| [v, v + 1]));
    GraphInput::new(660, edges)
}

#[test]
fn the_tail_fix_leaves_the_projection_a_budget() {
    // One far node's tries cost more than the whole budget, a pass over the nodes a small part of it
    for dimensions in BOTH {
        let options = LayoutOptions {
            result_budget: 100_000,
            ..options(dimensions)
        };
        let result = run(&hubs(), &options);
        assert_eq!(result.measures.node_overlaps, 0, "in {dimensions:?}");
    }
}

/// Every job of a run taken and given back, a slice shown midway; gives how many there were.
fn elsewhere(input: &GraphInput, options: &LayoutOptions) -> (LayoutResult, usize) {
    let mut run = start(input, options);
    let mut jobs = 0;
    run.step(5);
    while let Some(job) = run.take_level(1_000) {
        let Job::Descent(job) = job else {
            panic!("not a descent");
        };
        let ran = |batches| match job.axes {
            2 => replay::<2>(&job, batches),
            _ => replay::<3>(&job, batches),
        };
        let (positions, costs) = ran(job.batches.len() / 2);
        run.level_frame(&positions, &costs);
        let (positions, costs) = ran(job.batches.len());
        let back = LevelRun {
            positions,
            costs,
            energy_q16: 0,
            settled: false,
            state: None,
        };
        assert!(run.give_level(&back));
        jobs += 1;
    }
    while !run.step(1_000).done {}
    (run.result(), jobs)
}

#[test]
fn a_descent_run_elsewhere_gives_the_same_layout() {
    let input = GraphInput::new(1_100, clustered(1_100, 2_000).edges);
    let framed = LayoutOptions {
        frame: Some([1_380.0, 796.0]),
        ..options(Dimensions::Two)
    };
    let annealed = LayoutOptions {
        term_weights: vec![(Term::Length, 2_000.0)],
        budget: WorkBudget::Units(3_000_000),
        ..options(Dimensions::Two)
    };
    // The size is learned at three quarters, a framed run's turn at half; each of the last five rounds has its own pivots
    for (options, parts) in [
        (options(Dimensions::Two), 7),
        (options(Dimensions::Three), 7),
        (framed, 8),
        (annealed, 7),
    ] {
        let (away, jobs) = elsewhere(&input, &options);
        assert_eq!(jobs, parts);
        assert_eq!(away, run(&input, &options));
    }
}

#[test]
fn a_descent_over_every_pair_stays_here() {
    let mut run = start(&input(), &options(Dimensions::Two));
    assert_eq!(run.take_level(0), None);
}

fn bits(p: &[f32]) -> Vec<u32> {
    p.iter().map(|x| x.to_bits()).collect()
}

/// `first` moved by `shift`, every fifth node new (NaN) and every fourth of the others pinned.
fn located(first: &[f32], dims: usize, shift: &[f32]) -> (Vec<f32>, Vec<bool>) {
    let previous = first
        .iter()
        .enumerate()
        .map(|(i, &x)| {
            if (i / dims) % 5 == 4 {
                f32::NAN
            } else {
                x + shift[i % dims]
            }
        })
        .collect();
    let pinned = (0..first.len() / dims)
        .map(|v| v % 4 == 0 && v % 5 != 4)
        .collect();
    (previous, pinned)
}

fn assert_held(after: &[f32], previous: &[f32], pinned: &[bool], dims: usize, what: &str) {
    assert!(after.iter().all(|x| x.is_finite()), "{what}: finite");
    for v in (0..pinned.len()).filter(|&v| pinned[v]) {
        let at = dims * v..dims * (v + 1);
        assert_eq!(
            bits(&after[at.clone()]),
            bits(&previous[at]),
            "{what}: pinned node {v}"
        );
    }
}

/// The mean of the finite coordinates on axis `k` of `dims`.
fn mean(p: &[f32], dims: usize, k: usize) -> f64 {
    let xs: Vec<f64> = p
        .iter()
        .skip(k)
        .step_by(dims)
        .filter(|x| !x.is_nan())
        .map(|&x| f64::from(x))
        .collect();
    xs.iter().sum::<f64>() / xs.len() as f64
}

#[test]
fn pins_hold_and_free_nodes_move_in_the_plane() {
    let (input, options) = (input(), options(Dimensions::Two));
    let first = run(&input, &options).positions;
    let (previous, pinned) = located(&first, 2, &[500.0, -300.0]);
    let held = LayoutOptions {
        previous: Some(previous.clone()),
        pinned: Some(pinned.clone()),
        ..options.clone()
    };
    let after = run(&input, &held);
    assert_eq!(
        after.positions,
        run(&input, &held).positions,
        "deterministic"
    );
    assert_held(&after.positions, &previous, &pinned, 2, "plane");
    assert!(
        (0..300).any(|v| !pinned[v]
            && v % 5 != 4
            && after.positions[2 * v..2 * v + 2] != previous[2 * v..2 * v + 2]),
        "free nodes move"
    );
    assert_eq!(after.chosen.start, Some("previous"));
    // Nothing pinned is a start in the caller's coordinates: the mean within two edge lengths of the placed nodes'
    let alone = run(
        &input,
        &LayoutOptions {
            previous: Some(previous.clone()),
            pinned: Some(vec![false; 300]),
            ..options.clone()
        },
    )
    .positions;
    for k in 0..2 {
        let off = (mean(&alone, 2, k) - mean(&previous, 2, k)).abs();
        assert!(
            off < 2.0 * f64::from(options.edge_length),
            "axis {k}: {off}"
        );
    }
}

#[test]
fn pins_hold_cut_short_far_off_framed_and_without_edges() {
    let (input, plain) = (input(), options(Dimensions::Two));
    let first = run(&input, &plain).positions;
    let (near, pinned) = located(&first, 2, &[500.0, -300.0]);
    let (far, _) = located(&first, 2, &[5e6, -5e6]);
    for (what, previous, options) in [
        (
            "cut short",
            near.clone(),
            LayoutOptions {
                budget: WorkBudget::Units(5_000),
                ..plain.clone()
            },
        ),
        ("far off", far, plain.clone()),
        (
            "framed",
            near.clone(),
            LayoutOptions {
                frame: Some([1_280.0, 800.0]),
                ..plain.clone()
            },
        ),
    ] {
        let held = LayoutOptions {
            previous: Some(previous.clone()),
            pinned: Some(pinned.clone()),
            ..options
        };
        let after = run(&input, &held).positions;
        assert_eq!(after, run(&input, &held).positions, "{what}: deterministic");
        assert_held(&after, &previous, &pinned, 2, what);
    }
    // A run stopped half way settles as a whole one does
    let held = LayoutOptions {
        previous: Some(near.clone()),
        pinned: Some(pinned.clone()),
        ..plain.clone()
    };
    let mut stopped = start(&input, &held);
    stopped.step(5);
    stopped.finish();
    assert_held(&stopped.result().positions, &near, &pinned, 2, "stopped");
    // No edges, and one node: no descent, and nothing grows
    for n in [19_u16, 1] {
        let previous: Vec<f32> = (0..2 * n).map(|i| f32::from(i * 19 % 88) + 0.5).collect();
        let pinned: Vec<bool> = (0..n).map(|v| v % 3 == 0).collect();
        let held = LayoutOptions {
            previous: Some(previous.clone()),
            pinned: Some(pinned.clone()),
            ..plain.clone()
        };
        let after = run(&GraphInput::new(u32::from(n), Vec::new()), &held).positions;
        assert_held(&after, &previous, &pinned, 2, "no edges");
    }
}

#[test]
fn pins_hold_over_pivots() {
    let input = GraphInput::new(1_200, clustered(1_200, 3_000).edges);
    let options = options(Dimensions::Two);
    let first = run(&input, &options).positions;
    let (previous, pinned) = located(&first, 2, &[500.0, -300.0]);
    let held = LayoutOptions {
        previous: Some(previous.clone()),
        pinned: Some(pinned.clone()),
        ..options
    };
    assert_held(
        &run(&input, &held).positions,
        &previous,
        &pinned,
        2,
        "pivots",
    );
}

#[test]
fn pins_hold_and_free_nodes_move_in_space() {
    let (input, options) = (input(), options(Dimensions::Three));
    let first = run(&input, &options).positions;
    let (previous, pinned) = located(&first, 3, &[500.0, -300.0, 200.0]);
    let held = LayoutOptions {
        previous: Some(previous.clone()),
        pinned: Some(pinned.clone()),
        ..options.clone()
    };
    let after = run(&input, &held);
    assert_eq!(
        after.positions,
        run(&input, &held).positions,
        "deterministic"
    );
    assert_held(&after.positions, &previous, &pinned, 3, "space");
    assert!(
        (0..300).any(|v| !pinned[v]
            && v % 5 != 4
            && after.positions[3 * v..3 * v + 3] != previous[3 * v..3 * v + 3]),
        "free nodes move"
    );
    assert_eq!(after.chosen.start, Some("previous"));
    for k in 0..3 {
        let off = (mean(&after.positions, 3, k) - mean(&previous, 3, k)).abs();
        assert!(
            off < 2.0 * f64::from(options.edge_length),
            "axis {k}: {off}"
        );
    }
    let (far, _) = located(&first, 3, &[5e6, -5e6, 5e6]);
    let far_held = LayoutOptions {
        previous: Some(far.clone()),
        pinned: Some(pinned.clone()),
        ..options.clone()
    };
    assert_held(
        &run(&input, &far_held).positions,
        &far,
        &pinned,
        3,
        "far off",
    );
    // Two nodes pinned and nothing else placed: the others start in the ball around them
    let mut lone = vec![f32::NAN; 900];
    lone[..3].copy_from_slice(&[-100.0, 0.0, 0.0]);
    lone[60..63].copy_from_slice(&[100.0, 0.0, 0.0]);
    let two: Vec<bool> = (0..300).map(|v| v == 0 || v == 20).collect();
    let alone = LayoutOptions {
        previous: Some(lone.clone()),
        pinned: Some(two.clone()),
        ..options.clone()
    };
    assert_held(&run(&input, &alone).positions, &lone, &two, 3, "two pins");
    // Another term weight: the annealing runs, so previous is refused
    let weighted = LayoutOptions {
        term_weights: vec![(Term::Node, 50.0)],
        ..held
    };
    assert!(matches!(
        create(&input, &weighted).err(),
        Some(kosmeo_core::LayoutError::Unsupported {
            option: "previous",
            ..
        })
    ));
}

/// A grid of 10 by 10, then 100 nodes on their own.
fn grid_and_lone_nodes() -> GraphInput {
    let edges = (0..100_u32)
        .flat_map(|v| {
            [
                (v % 10 < 9).then_some([v, v + 1]),
                (v < 90).then_some([v, v + 10]),
            ]
        })
        .flatten()
        .collect();
    GraphInput::new(200, edges)
}

#[test]
fn many_small_parts_stay_near_the_main_one() {
    let input = grid_and_lone_nodes();

    let result = run(&input, &options(Dimensions::Two));

    // The longer side of the box around the first `count` nodes
    let side = |count: usize| {
        let p = result.positions[..2 * count].as_chunks::<2>().0;
        [0, 1]
            .map(|axis| {
                let (low, high) = p
                    .iter()
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), q| {
                        (l.min(q[axis]), h.max(q[axis]))
                    });
                high - low
            })
            .into_iter()
            .fold(0.0, f32::max)
    };
    assert_eq!(result.measures.node_overlaps, 0);
    let (main, all) = (side(100), side(200));
    assert!(
        all < 2.0 * main,
        "the whole is {all} long, its main part {main}"
    );
}

#[test]
fn small_parts_stay_around_the_main_one_in_space() {
    let input = grid_and_lone_nodes();

    let result = run(&input, &options(Dimensions::Three));

    let p = result.positions.as_chunks::<3>().0;
    let (grid, lone) = p.split_at(100);
    let middle: [f32; 3] =
        std::array::from_fn(|axis| grid.iter().map(|q| q[axis]).sum::<f32>() / 100.0);
    let out = |q: &[f32; 3]| {
        (0..3)
            .map(|axis| (q[axis] - middle[axis]).powi(2))
            .sum::<f32>()
            .sqrt()
    };
    let main = grid.iter().map(out).fold(0.0, f32::max);
    let nearest = lone.iter().map(out).fold(f32::INFINITY, f32::min);
    let farthest = lone.iter().map(out).fold(0.0, f32::max);
    assert_eq!(result.measures.node_overlaps, 0);
    assert!(
        nearest > main,
        "a lone node is {nearest} out, the grid reaches {main}"
    );
    assert!(
        farthest < 2.0 * main,
        "a lone node is {farthest} out, the grid reaches {main}"
    );
}
