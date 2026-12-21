//! The run's promises across every preset: refusals come at create, trivial graphs are done at create, progress
//! climbs to exactly 1, and the chunks a caller steps in don't change the layout.

#![cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]

use kosmeo::{
    Device, Dimensions, Engine, FocusRings, GraphInput, Hide, LayoutError, LayoutOptions, Preset,
    Shape, Switch,
};

/// A ring of 19 with a chord from every third node: crossings to remove, degree to rank, a tree to grow.
fn ring() -> GraphInput {
    let n = 19;
    let mut edges: Vec<[u32; 2]> = (0..n).map(|v| [v, (v + 1) % n]).collect();
    edges.extend((0..n).step_by(3).map(|v| [v, (v + 8) % n]));
    GraphInput {
        node_type: Some((0..n).map(|v| u32::from(v % 3 == 0)).collect()),
        edge_type: Some((0..edges.len()).map(|e| u32::from(e >= 19)).collect()),
        ..GraphInput::new(n, edges)
    }
}

/// Every preset's options with a short schedule, so the sweep stays quick.
fn quick(preset: Preset) -> LayoutOptions {
    LayoutOptions {
        steps_per_node: 19,
        ..LayoutOptions::preset(preset)
    }
}

/// A run to the end in steps of `chunk`, with its progress checked on the way: never falling, below 1 until done,
/// exactly 1 then.
fn finish(run: &mut Box<dyn Engine>, chunk: u32, what: &str) -> Vec<f32> {
    let mut last = run.progress().fraction;
    assert!((0.0..=1.0).contains(&last), "{what}: {last}");
    for _ in 0..1_000_000 {
        let step = run.step(chunk);
        let now = run.progress();
        assert_eq!(step.fraction, now.fraction, "{what}");
        assert!(
            now.fraction >= last,
            "{what}: {} after {last}",
            now.fraction
        );
        assert_eq!(step.done, now.fraction == 1.0, "{what}: {now:?}");
        assert!(now.level < now.levels, "{what}: {now:?}");
        last = now.fraction;
        if step.done {
            return run.result().positions;
        }
    }
    panic!("{what} never finished");
}

#[test]
fn trivial_graphs_are_done_at_create_on_every_preset() {
    let graphs = [
        ("no nodes", GraphInput::new(0, Vec::new())),
        ("one node", GraphInput::new(1, Vec::new())),
        ("one node with a loop", GraphInput::new(1, vec![[0, 0]])),
        ("no edges", GraphInput::new(19, Vec::new())),
    ];
    for &preset in Preset::ALL {
        for (what, input) in &graphs {
            for hide in [Hide::None, Hide::Auto] {
                let options = LayoutOptions {
                    hide: hide.clone(),
                    ..LayoutOptions::preset(preset)
                };
                let typed = GraphInput {
                    node_type: Some(vec![0; input.node_count as usize]),
                    ..input.clone()
                };
                let label = format!("{preset:?} {what} {hide:?}");
                let mut run = match kosmeo::create_layout(&typed, &options) {
                    Ok(run) => run,
                    Err(LayoutError::NotImplemented { .. }) => continue,
                    // The presets that place by structure refuse hide
                    Err(LayoutError::Unsupported { option: "hide", .. }) if hide != Hide::None => {
                        continue;
                    }
                    Err(error) => panic!("{label}: {error}"),
                };
                assert_eq!(run.progress().fraction, 1.0, "{label}");
                let step = run.step(1);
                assert!(step.done, "{label}");
                assert_eq!(step.fraction, 1.0, "{label}");
                let result = run.result();
                assert_eq!(result.positions.len(), 2 * input.node_count as usize);
                assert!(result.positions.iter().all(|x| x.is_finite()), "{label}");
                if input.node_count == 1 {
                    assert_eq!(result.positions, [0.0, 0.0], "{label}");
                }
                assert_eq!(result.drawn_as, preset.name(), "{label}");
                if input.node_count > 0 {
                    match preset {
                        Preset::Focus => assert_eq!(result.chosen.focus_node, Some(0), "{label}"),
                        Preset::Grouped => assert!(result.chosen.groups.is_some(), "{label}"),
                        _ => {}
                    }
                }
            }
        }
    }
}

#[test]
fn edgeless_graphs_keep_their_nodes_apart() {
    for preset in [Preset::Kosmeo, Preset::Classic, Preset::Multilevel] {
        let result = kosmeo::layout(&GraphInput::new(19, Vec::new()), &quick(preset)).unwrap();
        assert_eq!(result.measures.node_overlaps, 0, "{preset:?}");
        assert_eq!(result.measures.steps, 0, "{preset:?}");
    }
}

#[test]
fn progress_climbs_to_exactly_one_on_every_preset() {
    let input = ring();
    for &preset in Preset::ALL {
        for hide in [Hide::None, Hide::Auto] {
            let options = LayoutOptions {
                hide: hide.clone(),
                ..quick(preset)
            };
            let mut run = match kosmeo::create_layout(&input, &options) {
                Ok(run) => run,
                Err(LayoutError::NotImplemented { .. }) => continue,
                // The presets that place by structure refuse hide
                Err(LayoutError::Unsupported { option: "hide", .. }) if hide != Hide::None => {
                    continue;
                }
                Err(error) => panic!("{preset:?}: {error}"),
            };
            let before = run.progress();
            finish(&mut run, 7, &format!("{preset:?} {hide:?}"));
            let after = run.progress();
            assert!(after.iterations >= before.iterations, "{preset:?}");
        }
    }
}

#[test]
fn the_multilevel_engine_reports_its_levels_from_the_coarsest() {
    let n = 319;
    let edges: Vec<[u32; 2]> = (0..n)
        .flat_map(|v| [[v, (v + 1) % n], [v, (v * 19 + 3) % n]])
        .collect();
    let input = GraphInput::new(n, edges);
    let mut run =
        kosmeo::create_layout(&input, &LayoutOptions::preset(Preset::Multilevel)).unwrap();
    let first = run.progress();
    assert!(first.levels > 1, "{first:?}");
    assert_eq!(first.level, 0);
    assert!(first.expected_iterations.is_some_and(|e| e > 0));
    let mut seen = 0;
    while !run.step(1).done {
        let now = run.progress();
        seen = seen.max(now.level);
    }
    assert_eq!(seen + 1, first.levels);
}

/// The options a caller may set on each engine, each accepted at create on the presets it applies to.
fn accepted() -> Vec<(&'static str, LayoutOptions)> {
    let base = LayoutOptions::default;
    vec![
        ("defaults", base()),
        (
            "frame and push",
            LayoutOptions {
                frame: Some([319.0, 188.0]),
                push_cap: Some(0.5),
                ..base()
            },
        ),
        (
            "no projection, no measures",
            LayoutOptions {
                project: false,
                measures: Some(false),
                ..base()
            },
        ),
        (
            "tiny result budget",
            LayoutOptions {
                result_budget: 3,
                ..base()
            },
        ),
        (
            "compactness and shape",
            LayoutOptions {
                compactness: Some(1.0),
                shape: Shape::Rectangle { aspect: 1.9 },
                ..base()
            },
        ),
        (
            "main node and rings by rank",
            LayoutOptions {
                main_node: Some(3),
                focus_rings: FocusRings::PageRank,
                ring_weight: Some(0.0),
                group_weight: Some(88.0),
                ..base()
            },
        ),
        (
            "hide auto",
            LayoutOptions {
                hide: Hide::Auto,
                ..base()
            },
        ),
        (
            "hide an edge type",
            LayoutOptions {
                hide: Hide::Types {
                    node: None,
                    edge: Some(1),
                },
                ..base()
            },
        ),
        (
            "3D",
            LayoutOptions {
                dimensions: Dimensions::Three,
                ..base()
            },
        ),
        (
            "warm start, pinned",
            LayoutOptions {
                previous: Some((0..38).map(|i| (i * 19 % 88) as f32).collect()),
                pinned: Some((0..19).map(|v| v % 3 == 0).collect()),
                anchor: Some(0),
                ..base()
            },
        ),
        (
            "warm start, pinned, no anchor",
            LayoutOptions {
                previous: Some((0..38).map(|i| (i * 19 % 88) as f32).collect()),
                pinned: Some((0..19).map(|v| v % 3 == 0).collect()),
                ..base()
            },
        ),
        (
            "leaf stacking and bands",
            LayoutOptions {
                leaf_stacking: Switch::On,
                subtree_rows: Switch::On,
                circle_lift: true,
                ..base()
            },
        ),
        (
            "one iteration",
            LayoutOptions {
                max_iterations: Some(1),
                ..base()
            },
        ),
    ]
}

#[test]
fn every_accepted_option_set_runs_to_the_end_without_failing() {
    let graphs = [
        ("ring", ring()),
        ("no edges", GraphInput::new(19, Vec::new())),
        ("one node", GraphInput::new(1, Vec::new())),
    ];
    let mut ran = 0;
    for &preset in Preset::ALL {
        for (what, options) in accepted() {
            for (graph, input) in &graphs {
                let options = LayoutOptions {
                    preset,
                    steps_per_node: 19,
                    previous: options
                        .previous
                        .as_ref()
                        .map(|p| p[..2 * input.node_count as usize].to_vec()),
                    pinned: options
                        .pinned
                        .as_ref()
                        .map(|p| p[..input.node_count as usize].to_vec()),
                    anchor: options.anchor.filter(|_| input.node_count > 0),
                    main_node: options.main_node.filter(|&v| v < input.node_count),
                    ..options.clone()
                };
                // Refusals are allowed, at create only
                let Ok(mut run) = kosmeo::create_layout(input, &options) else {
                    continue;
                };
                let positions = finish(&mut run, 88, &format!("{preset:?} {what} {graph}"));
                assert!(
                    positions.iter().all(|x| x.is_finite()),
                    "{preset:?} {what} {graph}"
                );
                ran += 1;
            }
        }
    }
    assert!(ran > 100, "{ran}");
}

#[test]
fn a_main_node_past_the_last_node_is_refused_at_create_on_every_preset() {
    for &preset in Preset::ALL {
        let options = LayoutOptions {
            main_node: Some(19),
            ..LayoutOptions::preset(preset)
        };
        assert_eq!(
            kosmeo::create_layout(&ring(), &options).err(),
            Some(LayoutError::OptionOutOfRange {
                option: "main_node",
                value: 19.0,
                range: "a node index below the node count"
            }),
            "{preset:?}"
        );
    }
}

/// The layout after `calls` calls of `step(chunk)`, or at the end if it comes first.
fn after(preset: Preset, hide: Hide, chunk: u32, calls: u32) -> Vec<f32> {
    let options = LayoutOptions {
        hide,
        ..quick(preset)
    };
    let mut run = kosmeo::create_layout(&ring(), &options).unwrap();
    for _ in 0..calls {
        if run.step(chunk).done {
            break;
        }
    }
    run.positions().to_vec()
}

/// 60 nodes with captions, in a frame: from 50 nodes `kosmeo` starts from `classic`'s result, and a frame turns the
/// drawing partway through the run.
fn framed() -> (GraphInput, Option<[f32; 2]>) {
    let n = 60;
    let mut edges: Vec<[u32; 2]> = (0..n).map(|v| [v, (v + 1) % n]).collect();
    edges.extend((0..n).step_by(3).map(|v| [v, (v + 17) % n]));
    edges.extend((0..n).step_by(5).map(|v| [v, (v + 29) % n]));
    #[allow(clippy::cast_precision_loss, reason = "a small node index")]
    let caption = (0..n).map(|v| [(v % 7) as f32 * 12.0, 12.0]).collect();
    let input = GraphInput {
        caption: Some(caption),
        ..GraphInput::new(n, edges)
    };
    (input, Some([330.0, 740.0]))
}

#[test]
fn the_chunks_a_run_is_stepped_in_never_change_its_result() {
    // The ring and a separate hexagon: islands, a run per component
    let mut apart = ring();
    apart.node_count = 25;
    apart
        .edges
        .extend((0..6).map(|v| [19 + v, 19 + (v + 1) % 6]));
    apart.node_type = None;
    apart.edge_type = None;
    let graphs = [(ring(), None), framed(), (apart, Some([400.0, 300.0]))];
    for (input, frame) in &graphs {
        for (&preset, dimensions) in Preset::ALL
            .iter()
            .flat_map(|p| [(p, Dimensions::Two), (p, Dimensions::Three)])
        {
            for hide in [Hide::None, Hide::Auto] {
                // In 3D the frame is refused; the run goes without it
                let options = LayoutOptions {
                    hide: hide.clone(),
                    dimensions,
                    frame: frame.filter(|_| dimensions == Dimensions::Two),
                    ..quick(preset)
                };
                let Ok(mut one) = kosmeo::create_layout(input, &options) else {
                    continue;
                };
                let by_one = finish(&mut one, 1, "by one");
                for chunk in [7, 16, 64, 500, 512, 1024, 4096, u32::MAX] {
                    let mut run = kosmeo::create_layout(input, &options).unwrap();
                    let by_chunk = finish(&mut run, chunk, "by chunk");
                    assert_eq!(
                        by_one, by_chunk,
                        "{preset:?} {dimensions:?} {hide:?} {} nodes, step({chunk})",
                        input.node_count
                    );
                }
            }
        }
    }
}

/// An energy run's frames are drawn at the area it ends at, not its scene's: a frame taken mid-run, handed back as
/// `previous`, still starts a warm run.
#[test]
fn a_mid_run_kosmeo_frame_starts_a_warm_run() {
    let (input, _) = framed();
    let (mut warm, mut cold) = (0, 0);
    for seed in 1..=12 {
        let start = LayoutOptions {
            seed,
            ..quick(Preset::Kosmeo)
        };
        let mut run = kosmeo::create_layout(&input, &start).unwrap();
        while run.progress().fraction < 0.4 {
            run.step(16);
        }
        let scratch = LayoutOptions {
            seed,
            ..LayoutOptions::preset(Preset::Classic)
        };
        let options = LayoutOptions {
            previous: Some(run.positions().to_vec()),
            ..scratch.clone()
        };
        let result = kosmeo::layout(&input, &options).unwrap();
        assert!(result.positions.iter().all(|x| x.is_finite()));
        warm += result.measures.crossings;
        cold += kosmeo::layout(&input, &scratch).unwrap().measures.crossings;
    }
    // The work done so far carries over: classic from the frames crosses no more than classic from scratch, over the
    // seeds together (either may win on one)
    assert!(warm <= cold, "{warm} > {cold}");
}

/// Where `step(1)` n times is `step(n)`: on the energy engine a step is one annealing move, and the layered engine and
/// the circle are done at create. Not on the force engine, whose `step(n)` runs whole iterations until it has updated
/// n nodes (one iteration at least), nor across the 2.5D mode's runs, where a call ends at the run that finishes in it.
#[test]
fn where_a_step_is_one_move_n_steps_of_one_are_one_step_of_n() {
    for preset in [
        Preset::Kosmeo,
        Preset::Stress,
        Preset::Focus,
        Preset::Grouped,
        Preset::Tree,
        Preset::Layered,
        Preset::Radial,
        Preset::Balloon,
        Preset::Circle,
    ] {
        assert_eq!(
            after(preset, Hide::None, 1, 88),
            after(preset, Hide::None, 88, 1),
            "{preset:?}"
        );
    }
}

#[test]
fn a_run_here_is_always_on_the_cpu() {
    for device in [Device::Auto, Device::Cpu] {
        let options = LayoutOptions {
            device,
            ..quick(Preset::Classic)
        };
        assert!(kosmeo::create_layout(&ring(), &options).is_ok());
    }
    for &preset in Preset::ALL {
        let options = LayoutOptions {
            device: Device::Gpu,
            ..quick(preset)
        };
        assert_eq!(
            kosmeo::create_layout(&ring(), &options).err(),
            Some(LayoutError::Unsupported {
                option: "device",
                layout: preset.name_in(options.dimensions),
            })
        );
    }
    assert_eq!(
        "tpu".parse::<Device>(),
        Err(LayoutError::UnknownName {
            option: "device",
            name: "tpu".into(),
        })
    );
}

#[test]
fn gives_levels_says_whether_a_run_hands_any_out() {
    let hands_out = |input: &GraphInput, options: &LayoutOptions| {
        let mut run = kosmeo::create_layout(input, options).expect("a layout");
        loop {
            if run.take_level(0).is_some() {
                return true;
            }
            if run.step(1).done {
                return false;
            }
        }
    };
    let mut cases: Vec<(GraphInput, LayoutOptions)> = Preset::ALL
        .iter()
        .flat_map(|&preset| {
            [Dimensions::Two, Dimensions::Three].map(|dimensions| {
                let options = LayoutOptions {
                    dimensions,
                    ..quick(preset)
                };
                (ring(), options)
            })
        })
        .collect();
    let classic = quick(Preset::Classic);
    cases.extend(
        [
            LayoutOptions {
                hide: Hide::Auto,
                ..classic.clone()
            },
            LayoutOptions {
                previous: Some(vec![1.0; 38]),
                ..classic.clone()
            },
            LayoutOptions {
                pinned: Some(vec![true; 19]),
                previous: Some(vec![1.0; 38]),
                ..classic.clone()
            },
            LayoutOptions {
                dimensions: Dimensions::Three,
                hide: Hide::Auto,
                ..classic.clone()
            },
            LayoutOptions {
                dimensions: Dimensions::Three,
                previous: Some(vec![1.0; 57]),
                ..classic
            },
        ]
        .map(|options| (ring(), options)),
    );
    // `kosmeo`'s coarse path: an energy phase, then classic's levels
    let grid: Vec<[u32; 2]> = (0..400)
        .flat_map(|v| [[v, v + 1], [v, v + 20]])
        .filter(|&[v, u]| u < 400 && (u != v + 1 || u % 20 != 0))
        .collect();
    for dimensions in [Dimensions::Two, Dimensions::Three] {
        let options = LayoutOptions {
            dimensions,
            ..quick(Preset::Kosmeo)
        };
        cases.push((GraphInput::new(400, grid.clone()), options));
    }
    // `stress` descends over every pair below `exact_below`, and its restarts are whole runs here
    for (nodes, restarts) in [(400, 1), (400, 3), (40, 1)] {
        let options = LayoutOptions {
            exact_below: 100,
            restarts,
            ..quick(Preset::Stress)
        };
        let edges = (1..nodes).map(|v| [v / 2, v]).collect();
        cases.push((GraphInput::new(nodes, edges), options));
    }
    let mut given = 0;
    for (input, options) in &cases {
        // A layout that doesn't take the dimensions
        if let Err(error) = kosmeo::create_layout(input, options) {
            assert!(
                matches!(error, LayoutError::Unsupported { .. }),
                "{error:?}"
            );
            continue;
        }
        let says = kosmeo::gives_levels(options, input.node_count);
        assert_eq!(says, hands_out(input, options), "{options:?}");
        given += u32::from(says);
    }
    assert_eq!(
        given, 7,
        "classic, multilevel and the coarse path, in 2D and 3D, and stress"
    );
}

/// All a finished run says.
fn said(run: &dyn Engine) -> String {
    let (progress, budget) = (run.progress(), run.budget());
    let (energy, result) = (run.energy(), run.result());
    format!("{progress:?} {budget:?} {energy:?} {result:?}")
}

#[test]
fn run_to_the_end_at_once_is_the_stepped_run() {
    let groups = GraphInput {
        node_type: Some((0..1_200).map(|v| v % 7).collect()),
        ..GraphInput::new(1_200, (0..1_199).map(|v| [v / 3, v + 1]).collect())
    };
    let mut seen = Vec::new();
    for (input, presets) in [(&ring(), Preset::ALL), (&groups, &[Preset::Grouped][..])] {
        for &preset in presets {
            for (dimensions, restarts) in [
                (Dimensions::Two, 1),
                (Dimensions::Two, 5),
                (Dimensions::Three, 1),
                (Dimensions::Three, 5),
            ] {
                let options = LayoutOptions {
                    dimensions,
                    restarts,
                    ..quick(preset)
                };
                let Ok(mut stepped) = kosmeo::create_layout(input, &options) else {
                    continue;
                };
                let what = format!(
                    "{preset:?} {dimensions:?} {restarts} of {}",
                    input.node_count
                );
                while !stepped.step(7).done {}
                let want = said(&*stepped);
                // From the start, from a run under way and from one already done
                for before in [0, 1, 90, u32::MAX] {
                    let mut run = kosmeo::create_layout(input, &options).unwrap();
                    for _ in 0..before {
                        if run.step(7).done {
                            break;
                        }
                    }
                    run.to_end();
                    assert_eq!(said(&*run), want, "{what}, {before} steps in");
                    assert!(run.step(1).done, "{what}");
                }
                seen.push(what);
            }
        }
    }
    for what in [
        "Kosmeo Two 5 of 19",
        "Grouped Two 1 of 1200",
        "Grouped Three 1 of 19",
    ] {
        assert!(seen.iter().any(|s| s == what), "{what} is not in {seen:?}");
    }
}
