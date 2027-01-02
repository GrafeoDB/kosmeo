//! Whole runs of `focus`, `grouped` and `springs`: what each promises, and that it is the same every run.

use kosmeo_core::geometry::Point;
use kosmeo_core::{
    FocusRings, Graph, GraphInput, LayoutError, LayoutOptions, LayoutResult, Preset, math,
};

use crate::create;
use crate::focus::{self, FocusSettings, Rings};
use crate::grouped::{self, GroupSettings};

fn run(input: &GraphInput, options: &LayoutOptions) -> LayoutResult {
    let mut engine = create(input, options).expect("built");
    while !engine.step(1_000).done {}
    engine.result()
}

fn options(preset: Preset) -> LayoutOptions {
    LayoutOptions {
        // `focus` runs on its default, which makes a quarter of these from 50 nodes; the others are shortened
        steps_per_node: match preset {
            Preset::Focus => 1_000,
            Preset::Springs => 300,
            _ => 150,
        },
        ..LayoutOptions::preset(preset)
    }
}

fn points(result: &LayoutResult) -> Vec<Point> {
    result
        .positions
        .as_chunks::<2>()
        .0
        .iter()
        .map(|q| [f64::from(q[0]), f64::from(q[1])])
        .collect()
}

/// A random tree on `n` nodes plus `extra` random chords.
fn tree_and_chords(n: u32, extra: usize, seed: u64) -> Vec<[u32; 2]> {
    let mut rng = kosmeo_core::rng::Rng::new(seed);
    let mut edges: Vec<[u32; 2]> = (1..n)
        .map(|v| [u32::try_from(rng.below(v as usize)).expect("below v"), v])
        .collect();
    for _ in 0..extra {
        let a = u32::try_from(rng.below(n as usize)).expect("below n");
        let b = u32::try_from(rng.below(n as usize)).expect("below n");
        edges.push([a, b]);
    }
    edges
}

/// Per ring, the mean radius around the focus node; and each node's distance from its ring's mean, over the ring gap.
fn ring_spread(p: &[Point], rings: &Rings) -> (Vec<f64>, f64) {
    let at = p[rings.focus];
    let r: Vec<f64> = p
        .iter()
        .map(|q| math::hypot(q[0] - at[0], q[1] - at[1]))
        .collect();
    let count = rings.radius.len();
    let (mut sum, mut many) = (vec![0.0; count], vec![0.0; count]);
    for (v, &k) in rings.ring.iter().enumerate() {
        sum[k as usize] += r[v];
        many[k as usize] += 1.0;
    }
    let mean: Vec<f64> = sum.iter().zip(&many).map(|(s, m)| s / m).collect();
    let gap = mean[1..]
        .iter()
        .zip(&mean)
        .map(|(b, a)| b - a)
        .fold(f64::INFINITY, f64::min);
    let worst = rings
        .ring
        .iter()
        .enumerate()
        .map(|(v, &k)| (r[v] - mean[k as usize]).abs())
        .fold(0.0, f64::max);
    (mean, worst / gap)
}

#[test]
fn focus_holds_every_node_near_its_ring() {
    let input = GraphInput::new(60, tree_and_chords(60, 10, 3));
    let graph = Graph::new(&input);
    let rings = focus::rings(
        &graph,
        focus::focus_node(&graph, None),
        FocusRings::Hops,
        FocusSettings::default().on_ring,
    );
    let result = run(&input, &options(Preset::Focus));
    // What auto chose is reported, so a caller can pin it
    assert_eq!(result.chosen.focus_node, u32::try_from(rings.focus).ok());
    assert_eq!(
        result.chosen.rings,
        u32::try_from(rings.radius.len() - 1).ok()
    );
    assert_eq!(result.chosen.group_source, None);
    let p = points(&result);
    let (mean, _) = ring_spread(&p, &rings);
    assert!(
        mean.windows(2).all(|w| w[1] > w[0]),
        "rings in order: {mean:?}"
    );
    // Over seeds: no node reaches the next ring, and in the typical run none strays halfway to it (a single seed's
    // worst node is luck: about one seed in five has one past halfway)
    let mut worst: Vec<f64> = (0..9)
        .map(|seed| {
            let seeded = LayoutOptions {
                seed,
                ..options(Preset::Focus)
            };
            let (mean, worst) = ring_spread(&points(&run(&input, &seeded)), &rings);
            assert!(
                mean.windows(2).all(|w| w[1] > w[0]),
                "seed {seed}: rings in order {mean:?}"
            );
            worst
        })
        .collect();
    worst.sort_by(f64::total_cmp);
    assert!(worst[8] < 1.0, "worst {worst:?}");
    assert!(worst[4] < 0.5, "median worst {worst:?}");
}

#[test]
fn focus_and_grouped_give_the_same_bytes_every_run() {
    let input = GraphInput::new(40, tree_and_chords(40, 12, 5));
    for preset in [Preset::Focus, Preset::Grouped] {
        let bits = |r: LayoutResult| r.positions.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert_eq!(
            bits(run(&input, &options(preset))),
            bits(run(&input, &options(preset))),
            "{preset:?}"
        );
    }
}

#[test]
fn focus_honours_the_main_node_and_refuses_one_past_the_end() {
    let input = GraphInput::new(30, tree_and_chords(30, 0, 8));
    let main = LayoutOptions {
        main_node: Some(17),
        ..options(Preset::Focus)
    };
    let graph = Graph::new(&input);
    let rings = focus::rings(
        &graph,
        17,
        FocusRings::Hops,
        FocusSettings::default().on_ring,
    );
    let (_, worst) = ring_spread(&points(&run(&input, &main)), &rings);
    assert!(worst < 0.5, "worst {worst}");
    let past = LayoutOptions {
        main_node: Some(30),
        ..options(Preset::Focus)
    };
    assert!(matches!(
        create(&input, &past).err(),
        Some(LayoutError::OptionOutOfRange {
            option: "main_node",
            ..
        })
    ));
}

#[test]
fn focus_rings_by_degree_and_pagerank_lay_out_on_their_rings() {
    let input = GraphInput::new(50, tree_and_chords(50, 20, 9));
    let graph = Graph::new(&input);
    let focus = focus::focus_node(&graph, None);
    for by in [FocusRings::Degree, FocusRings::PageRank] {
        let rings = focus::rings(&graph, focus, by, FocusSettings::default().on_ring);
        let ranked = LayoutOptions {
            focus_rings: by,
            ..options(Preset::Focus)
        };
        let (mean, worst) = ring_spread(&points(&run(&input, &ranked)), &rings);
        assert!(mean.windows(2).all(|w| w[1] > w[0]), "{by:?}: {mean:?}");
        assert!(worst < 0.5, "{by:?}: worst {worst}");
    }
}

#[test]
fn focus_puts_other_components_on_the_outer_ring() {
    // A star and, apart from it, a path and an isolated node
    let mut edges: Vec<[u32; 2]> = (1..12).map(|v| [0, v]).collect();
    edges.extend([[12, 13], [13, 14]]);
    let input = GraphInput::new(16, edges);
    let p = points(&run(&input, &options(Preset::Focus)));
    let r = |v: usize| math::hypot(p[v][0] - p[0][0], p[v][1] - p[0][1]);
    let inner = (1..12).map(r).fold(0.0, f64::max);
    for v in 12..16 {
        assert!(r(v) > inner, "node {v} at {} inside {inner}", r(v));
    }
}

/// The share of nodes nearer another group's centre than their own.
fn astray(p: &[Point], groups: &grouped::Groups) -> f64 {
    let mut centre = vec![[0.0; 2]; groups.count()];
    for (v, &g) in groups.of.iter().enumerate() {
        let size = f64::from(groups.size[g as usize]);
        centre[g as usize][0] += p[v][0] / size;
        centre[g as usize][1] += p[v][1] / size;
    }
    let d = |v: usize, c: Point| math::hypot(p[v][0] - c[0], p[v][1] - c[1]);
    let off = (0..p.len())
        .filter(|&v| {
            centre
                .iter()
                .any(|&c| d(v, c) < d(v, centre[groups.of[v] as usize]))
        })
        .count();
    off as f64 / p.len() as f64
}

/// Whether two group boxes `[min x, min y, max x, max y]` overlap.
fn clash(a: &[f32], b: &[f32]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

#[test]
fn grouped_keeps_each_type_in_its_own_region() {
    // Types that cut across the graph's structure: the hardest case for regions. Regions are kept apart as boxes, so
    // their bounding boxes rarely overlap; the odd straggler still can (3 graphs, 6 seeds, 54 pairs)
    let mut clashes = 0;
    for (n, m) in [(60, 120), (90, 180), (120, 240)] {
        let clustered = kosmeo_test_graphs::clustered(n, m);
        let input = GraphInput {
            node_type: Some(clustered.labels.iter().map(|&l| u32::from(l % 3)).collect()),
            ..GraphInput::new(n, clustered.edges)
        };
        let groups = grouped::groups(&input, &Graph::new(&input), &GroupSettings::default())
            .expect("auto always finds groups");
        assert_eq!(groups.count(), 3);
        for seed in 1..=6 {
            let result = run(
                &input,
                &LayoutOptions {
                    seed,
                    ..options(Preset::Grouped)
                },
            );
            assert!(astray(&points(&result), &groups) < 0.1, "{n} seed {seed}");
            let boxes = result.group_bounds.as_chunks::<4>().0;
            assert_eq!(boxes.len(), 3);
            for (a, b) in [(0, 1), (0, 2), (1, 2)] {
                clashes += usize::from(clash(&boxes[a], &boxes[b]));
            }
        }
    }
    // 12 of 54 when regions were kept apart as discs
    assert!(clashes <= 3, "{clashes} of 54 pairs");
}

#[test]
fn grouped_bounds_follow_the_callers_group_numbers() {
    // Groups numbered 40 and 7: the box of 7 comes first, and holds nodes 2 and 3
    let input = GraphInput {
        group: Some(vec![40, 40, 7, 7]),
        node_type: Some(vec![0, 1, 0, 1]),
        ..GraphInput::new(4, vec![[0, 1], [2, 3], [1, 2]])
    };
    let result = run(&input, &options(Preset::Grouped));
    let p = points(&result);
    let boxes = result.group_bounds.as_chunks::<4>().0;
    assert_eq!(boxes.len(), 2);
    for v in [2, 3] {
        assert!(f64::from(boxes[0][0]) < p[v][0] && p[v][0] < f64::from(boxes[0][2]));
        assert!(f64::from(boxes[0][1]) < p[v][1] && p[v][1] < f64::from(boxes[0][3]));
    }
}

#[test]
fn grouped_falls_back_to_communities_without_groups_or_types() {
    // Two 6-cliques joined by one edge: two communities, each its own region
    let mut edges = Vec::new();
    for base in [0, 6] {
        for a in 0..6 {
            for b in a + 1..6 {
                edges.push([base + a, base + b]);
            }
        }
    }
    edges.push([5, 6]);
    let input = GraphInput::new(12, edges);
    let result = run(&input, &options(Preset::Grouped));
    let groups = grouped::groups(&input, &Graph::new(&input), &GroupSettings::default())
        .expect("auto always finds groups");
    assert_eq!(groups.size, vec![6, 6]);
    assert_eq!(result.chosen.group_source, Some("communities"));
    assert_eq!(result.chosen.groups, Some(2));
    assert_eq!(result.chosen.focus_node, None);
    assert_eq!(astray(&points(&result), &groups), 0.0);
    let boxes = result.group_bounds.as_chunks::<4>().0;
    assert!(!clash(&boxes[0], &boxes[1]));
}

#[test]
fn focus_and_grouped_are_built_from_1_000_nodes_in_2d() {
    let clustered = kosmeo_test_graphs::clustered(1_200, 3_000);
    let n = 1_200;
    let input = GraphInput {
        group: Some(clustered.labels.iter().map(|&l| u32::from(l)).collect()),
        caption: Some(vec![[1.5, 0.4]; n]),
        ..GraphInput::new(1_200, clustered.edges)
    };
    for preset in [Preset::Focus, Preset::Grouped] {
        let result = run(&input, &LayoutOptions::preset(preset));
        assert_eq!(result.positions.len(), 2 * n, "{preset:?}");
        assert!(result.positions.iter().all(|x| x.is_finite()));
        assert!(
            result.drawn_reason.contains("from 1,000 nodes"),
            "{preset:?}"
        );
        assert_eq!(result.measures.node_overlaps, 0, "{preset:?}");
        // What only an annealing run can honour is refused, as on the 3D forms
        let framed = LayoutOptions {
            frame: Some([800.0, 600.0]),
            ..LayoutOptions::preset(preset)
        };
        assert_eq!(
            create(&input, &framed).err(),
            Some(LayoutError::Unsupported {
                option: "frame",
                layout: preset.name()
            })
        );
    }
    // focus: rings by hops, each farther out than the last, the focus node in the middle
    let result = run(&input, &LayoutOptions::preset(Preset::Focus));
    let p = points(&result);
    let graph = Graph::new(&input);
    let centre = focus::focus_node(&graph, None);
    let ring = focus::rings(&graph, centre, FocusRings::Hops, 1.0).ring;
    let rings = ring.iter().max().map_or(0, |&k| k as usize) + 1;
    let (mut near, mut far) = (vec![f64::INFINITY; rings], vec![0.0_f64; rings]);
    for (v, q) in p.iter().enumerate() {
        let d = math::hypot(q[0] - p[centre][0], q[1] - p[centre][1]);
        near[ring[v] as usize] = near[ring[v] as usize].min(d);
        far[ring[v] as usize] = far[ring[v] as usize].max(d);
    }
    for k in 1..rings {
        assert!(
            far[k - 1] < near[k],
            "ring {k}: {} to {}",
            near[k],
            far[k - 1]
        );
    }
    // grouped: every node in its group's box, the result the same every run
    let result = run(&input, &LayoutOptions::preset(Preset::Grouped));
    let boxes = result.group_bounds.as_chunks::<4>().0;
    let of = result.group.as_ref().unwrap();
    for (v, q) in result.positions.as_chunks::<2>().0.iter().enumerate() {
        let b = boxes[of[v] as usize];
        assert!(b[0] <= q[0] && q[0] <= b[2] && b[1] <= q[1] && q[1] <= b[3]);
    }
    assert_eq!(result, run(&input, &LayoutOptions::preset(Preset::Grouped)));
}

#[test]
fn focus_or_group_settings_on_another_preset_refuse_large_graphs_in_2d() {
    let large = GraphInput::new(1_000, (0..1_000).map(|v| [v, (v + 1) % 1_000]).collect());
    let mut settings = crate::presets::settings(Preset::Kosmeo).unwrap();
    settings.grouped = Some(GroupSettings::default());
    assert_eq!(
        crate::create_with(&large, &LayoutOptions::preset(Preset::Kosmeo), settings).err(),
        Some(LayoutError::TooLarge {
            layout: "kosmeo",
            node_count: 1_000,
            limit: 999
        })
    );
}

#[test]
fn grouped_refuses_a_region_not_above_zero_and_a_negative_gap() {
    let input = GraphInput::new(2, vec![[0, 1]]);
    for (region, gap, option) in [
        (0.0, 1.0, "region"),
        (f64::NAN, 1.0, "region"),
        (0.6, -1.0, "gap"),
    ] {
        let mut settings = crate::presets::settings(Preset::Grouped).unwrap();
        settings.grouped = Some(GroupSettings {
            region,
            gap,
            ..GroupSettings::default()
        });
        let refused = crate::create_with(&input, &options(Preset::Grouped), settings).err();
        assert!(
            matches!(
                refused,
                Some(LayoutError::OptionOutOfRange { option: o, .. }) if o == option
            ),
            "{option}: {refused:?}"
        );
    }
}

#[test]
fn grouped_refuses_a_main_node() {
    let input = GraphInput::new(2, vec![[0, 1]]);
    let options = LayoutOptions {
        main_node: Some(0),
        ..LayoutOptions::preset(Preset::Grouped)
    };
    assert_eq!(
        create(&input, &options).err(),
        Some(LayoutError::Unsupported {
            option: "main_node",
            layout: "grouped"
        })
    );
}

#[test]
fn the_presets_settings_through_create_with_give_the_presets_bytes_and_each_knob_is_open() {
    let input = GraphInput {
        node_type: Some((0..40).map(|v| v % 2).collect()),
        ..GraphInput::new(40, tree_and_chords(40, 8, 4))
    };
    let finish = |mut engine: Box<dyn kosmeo_core::Engine>| {
        while !engine.step(1_000).done {}
        engine.result().positions
    };
    for preset in [Preset::Focus, Preset::Grouped] {
        let settings = crate::presets::settings(preset).unwrap();
        let options = options(preset);
        assert_eq!(
            finish(create(&input, &options).unwrap()),
            finish(crate::create_with(&input, &options, settings).unwrap()),
            "{preset:?}"
        );
    }
    // grouped by communities although the input has types: the groups follow the graph, not the types
    let mut settings = crate::presets::settings(Preset::Grouped).unwrap();
    settings.grouped = Some(GroupSettings {
        source: grouped::GroupSource::Communities,
        ..GroupSettings::default()
    });
    let options = options(Preset::Grouped);
    let by_communities = run_with(&input, &options, settings);
    assert_eq!(by_communities.chosen.group_source, Some("communities"));
    let communities = grouped::groups(
        &GraphInput {
            node_type: None,
            ..input.clone()
        },
        &Graph::new(&input),
        &GroupSettings::default(),
    )
    .unwrap();
    assert_eq!(by_communities.group_bounds.len(), 4 * communities.count());
}

fn run_with(
    input: &GraphInput,
    options: &LayoutOptions,
    settings: crate::presets::Settings,
) -> LayoutResult {
    let mut engine = crate::create_with(input, options, settings).expect("built");
    while !engine.step(1_000).done {}
    engine.result()
}

#[test]
fn springs_gives_the_same_bytes_every_run_and_no_overlaps() {
    let input = GraphInput::new(40, tree_and_chords(40, 12, 5));
    let options = options(Preset::Springs);
    let (a, b) = (run(&input, &options), run(&input, &options));
    let bits = |r: &LayoutResult| r.positions.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&a), bits(&b));
    assert_eq!(a.measures.node_overlaps, 0);
    assert_eq!(a.measures.node_edge, 0);
}
