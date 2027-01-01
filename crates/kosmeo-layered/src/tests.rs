//! The tree layout's tests: the root rule (design 6.4), the tidy tree's properties, forests, non-trees and size.

use kosmeo_core::{GraphInput, LayoutOptions, Preset};

use super::*;

fn tree(input: &GraphInput, options: &LayoutOptions) -> Vec<[f64; 2]> {
    let mut run = create(input, options).expect("tree is built");
    while !run.step(1_000).done {}
    run.result()
        .positions
        .as_chunks::<2>()
        .0
        .iter()
        .map(|q| [f64::from(q[0]), f64::from(q[1])])
        .collect()
}

/// `tree` with the tidy style and every leaf in its row, which the geometry tests below assume; [`compact`] for the
/// default style.
/// `tree`, tidy, one row per depth: no leaf blocks and no subtree bands (each has its own tests).
fn preset() -> LayoutOptions {
    LayoutOptions {
        tree_style: kosmeo_core::TreeStyle::Tidy,
        leaf_stacking: kosmeo_core::Switch::Off,
        subtree_rows: kosmeo_core::Switch::Off,
        ..LayoutOptions::preset(Preset::Tree)
    }
}

#[test]
fn compact_is_the_default_tree_style() {
    assert_eq!(
        LayoutOptions::preset(Preset::Tree).tree_style,
        kosmeo_core::TreeStyle::Compact
    );
}

/// The node drawn highest (largest y): the root.
fn top(p: &[[f64; 2]]) -> usize {
    (0..p.len())
        .max_by(|&a, &b| p[a][1].total_cmp(&p[b][1]).then(b.cmp(&a)))
        .expect("nodes")
}

/// An org chart, edges manager to report: 0 the CEO with two managers (1, 2); manager 1 has five reports, so
/// PageRank alone would pick manager 1.
fn org_chart() -> GraphInput {
    GraphInput::new(
        10,
        vec![
            [0, 1],
            [0, 2],
            [1, 3],
            [1, 4],
            [1, 5],
            [1, 6],
            [1, 7],
            [2, 8],
            [2, 9],
        ],
    )
}

#[test]
fn the_one_source_reaching_everything_is_the_root() {
    let p = tree(&org_chart(), &preset());
    assert_eq!(top(&p), 0, "the CEO is the root, not the busiest manager");
    // A star with edges from its centre: the centre is the one source
    let star = GraphInput::new(6, (1..6).map(|v| [0, v]).collect());
    assert_eq!(top(&tree(&star, &preset())), 0);
}

#[test]
fn several_sources_fall_back_to_pagerank_and_main_node_wins() {
    // Two sources (0 and 6) into a chain 1 - 2 - 3 - 4 - 5 whose middle, 3, has the top PageRank... with a hub on 3
    let mut edges = vec![[0, 1], [1, 2], [2, 3], [3, 4], [4, 5], [6, 5]];
    edges.extend((7..12).map(|v| [3, v]));
    let input = GraphInput::new(12, edges);
    assert_eq!(
        top(&tree(&input, &preset())),
        3,
        "no single source: the top node by PageRank"
    );
    let main = LayoutOptions {
        main_node: Some(6),
        ..preset()
    };
    assert_eq!(top(&tree(&input, &main)), 6, "an explicit main node wins");
    // A star with edges into its centre has five sources: PageRank puts the centre on top
    let star = GraphInput::new(6, (1..6).map(|v| [v, 0]).collect());
    assert_eq!(top(&tree(&star, &preset())), 0);
}

#[test]
fn each_depth_is_a_row_and_parents_sit_over_their_children() {
    let input = org_chart();
    let p = tree(&input, &preset());
    let length = f64::from(preset().edge_length);
    let row = |v: usize| ((p[0][1] - p[v][1]) / length).round();
    assert_eq!(
        (0..10).map(row).collect::<Vec<_>>(),
        [0.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0]
    );
    for v in 1..10 {
        assert!(
            ((p[0][1] - p[v][1]) - row(v) * length).abs() < 1e-3,
            "rows are exact"
        );
    }
    // Manager 1 over the middle of its first and last report, the CEO over its two managers
    assert!((p[1][0] - f64::midpoint(p[3][0], p[7][0])).abs() < 1e-3);
    assert!((p[0][0] - f64::midpoint(p[1][0], p[2][0])).abs() < 1e-3);
}

#[test]
fn nodes_in_a_row_keep_their_boxes_apart() {
    let input = GraphInput {
        size: Some((0..10).map(|v| 4.0 + v as f32).collect()),
        caption: Some((0..10).map(|v| [20.0 + 3.0 * v as f32, 12.0]).collect()),
        ..org_chart()
    };
    let p = tree(&input, &preset());
    let boxes = kosmeo_core::boxes::Boxes::new(&input, &kosmeo_core::options::Tuning::DEFAULT);
    let half = |v: usize| boxes.radius[v].max(boxes.caption[v][0] / 2.0);
    for a in 0..10 {
        for b in a + 1..10 {
            if (p[a][1] - p[b][1]).abs() < 1e-6 {
                let apart = (p[a][0] - p[b][0]).abs();
                assert!(apart >= half(a) + half(b) - 1e-6, "{a} and {b}: {apart}");
            }
        }
    }
}

#[test]
fn a_symmetric_tree_is_drawn_symmetric() {
    // A root with three children, each with two leaves
    let mut edges = vec![[0, 1], [0, 2], [0, 3]];
    for (c, first) in [(1, 4), (2, 6), (3, 8)] {
        edges.push([c, first]);
        edges.push([c, first + 1]);
    }
    let p = tree(&GraphInput::new(10, edges), &preset());
    let centre = p[0][0];
    for (left, right) in [(1, 3), (4, 9), (5, 8), (6, 7)] {
        assert!(
            ((p[left][0] - centre) + (p[right][0] - centre)).abs() < 1e-3,
            "{left} and {right} mirror each other"
        );
    }
}

#[test]
fn forests_lie_side_by_side_and_non_trees_are_placed_whole() {
    // Two trees and a lone node
    let forest = GraphInput::new(8, vec![[0, 1], [0, 2], [3, 4], [3, 5], [4, 6]]);
    let p = tree(&forest, &preset());
    let span = |nodes: &[usize]| {
        let xs: Vec<f64> = nodes.iter().map(|&v| p[v][0]).collect();
        (
            xs.iter().copied().fold(f64::INFINITY, f64::min),
            xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    let (first, second) = (span(&[3, 4, 5, 6]), span(&[0, 1, 2]));
    assert!(
        first.1 < second.0 || second.1 < first.0,
        "the two trees don't overlap: {first:?} {second:?}"
    );
    // A cycle with a chord: a spanning tree from the root, every node placed and finite
    let cyclic = GraphInput::new(
        6,
        vec![[0, 1], [1, 2], [2, 3], [3, 4], [4, 5], [5, 0], [0, 3]],
    );
    let p = tree(&cyclic, &preset());
    assert!(p.iter().all(|q| q[0].is_finite() && q[1].is_finite()));
}

#[test]
fn a_long_path_and_a_large_tree_lay_out_without_recursion() {
    // A path of 10,000 nodes is 10,000 rows deep
    let path = GraphInput::new(10_000, (0..9_999).map(|v| [v, v + 1]).collect());
    let p = tree(&path, &preset());
    assert!(p.iter().all(|q| q[0].is_finite() && q[1].is_finite()));
    // A random recursive tree of 20,000 nodes (each node's parent drawn among the earlier ones)
    let mut rng = kosmeo_core::rng::Rng::new(5);
    let edges = (1..20_000_u32)
        .map(|v| [u32::try_from(rng.below(v as usize)).expect("below v"), v])
        .collect();
    let p = tree(&GraphInput::new(20_000, edges), &preset());
    assert!(p.iter().all(|q| q[0].is_finite() && q[1].is_finite()));
}

#[test]
fn the_same_input_gives_the_same_positions() {
    let input = org_chart();
    assert_eq!(tree(&input, &preset()), tree(&input, &preset()));
}

#[test]
fn a_compact_parent_sits_over_the_middle_of_its_children() {
    // A full binary tree of depth 3: every parent over the midpoint of its two children
    let edges: Vec<[u32; 2]> = (1..15_u32).map(|v| [(v - 1) / 2, v]).collect();
    let p = tree(&GraphInput::new(15, edges), &compact());
    for parent in 0..7 {
        let (left, right) = (2 * parent + 1, 2 * parent + 2);
        assert!(
            (p[parent][0] - f64::midpoint(p[left][0], p[right][0])).abs() <= 1.0,
            "{parent}: {} over {} and {}",
            p[parent][0],
            p[left][0],
            p[right][0]
        );
    }
}

#[test]
fn radial_and_balloon_place_every_node_apart_and_finite() {
    let mut rng = kosmeo_core::rng::Rng::new(17);
    let edges: Vec<[u32; 2]> = (1..300_u32)
        .map(|v| [u32::try_from(rng.below(v as usize)).expect("below v"), v])
        .collect();
    // A tree plus a second, small one: a forest
    let mut forest = edges.clone();
    forest.extend([[300, 301], [300, 302]]);
    let input = GraphInput::new(303, forest);
    for preset in [Preset::Radial, Preset::Balloon] {
        let p = tree(&input, &LayoutOptions::preset(preset));
        assert!(
            p.iter().all(|q| q[0].is_finite() && q[1].is_finite()),
            "{}",
            preset.name()
        );
        for a in 0..303 {
            for b in a + 1..303 {
                let apart = kosmeo_core::math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1]);
                assert!(
                    apart >= 14.0 - 1e-6,
                    "{}: {a} and {b} at {apart}",
                    preset.name()
                );
            }
        }
        assert_eq!(
            p,
            tree(&input, &LayoutOptions::preset(preset)),
            "deterministic"
        );
    }
}

#[test]
fn the_energy_presets_are_not_this_engines() {
    let input = GraphInput::new(2, vec![[0, 1]]);
    assert_eq!(
        create(&input, &LayoutOptions::preset(Preset::Kosmeo)).err(),
        Some(LayoutError::NotImplemented { layout: "kosmeo" })
    );
}

#[test]
fn circle_puts_every_node_on_one_ring_apart_and_untangles_a_cycle() {
    // A cycle of 40 under scrambled labels, plus an isolated node
    let mut rng = kosmeo_core::rng::Rng::new(9);
    let mut label: Vec<u32> = (0..40).collect();
    for i in (1..40).rev() {
        label.swap(i, rng.below(i + 1));
    }
    let edges: Vec<[u32; 2]> = (0..40).map(|i| [label[i], label[(i + 1) % 40]]).collect();
    let input = GraphInput::new(41, edges.clone());
    let p = tree(&input, &LayoutOptions::preset(Preset::Circle));
    // The circle through three of them holds every node
    let ([ax, ay], [bx, by], [cx, cy]) = (p[0], p[1], p[2]);
    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    let (a2, b2, c2) = (ax * ax + ay * ay, bx * bx + by * by, cx * cx + cy * cy);
    let centre = [
        (a2 * (by - cy) + b2 * (cy - ay) + c2 * (ay - by)) / d,
        (a2 * (cx - bx) + b2 * (ax - cx) + c2 * (bx - ax)) / d,
    ];
    let r = |v: usize| kosmeo_core::math::hypot(p[v][0] - centre[0], p[v][1] - centre[1]);
    // Every node on the circle, the isolated one too, and neighbours on it equally far apart
    for v in 3..41 {
        assert!((r(v) - r(0)).abs() < 1e-2, "{v}: {} against {}", r(v), r(0));
    }
    let mut angles: Vec<f64> = (0..41)
        .map(|v| kosmeo_core::math::atan2(p[v][1] - centre[1], p[v][0] - centre[0]))
        .collect();
    angles.sort_by(f64::total_cmp);
    let step = std::f64::consts::TAU / 41.0;
    for pair in angles.windows(2) {
        assert!((pair[1] - pair[0] - step).abs() < 1e-6, "{pair:?}");
    }
    for a in 0..41 {
        for b in a + 1..41 {
            let apart = kosmeo_core::math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1]);
            assert!(apart >= 14.0, "{a} and {b}: {apart}");
        }
    }
    assert_eq!(crossings(&p, &edges), 0);
    assert_eq!(
        p,
        tree(&input, &LayoutOptions::preset(Preset::Circle)),
        "deterministic"
    );
}

#[test]
fn circle_captions_neither_widen_gaps_nor_move_nodes_off_the_ring() {
    let edges: Vec<[u32; 2]> = (0..12).map(|i| [i, (i + 1) % 12]).collect();
    let plain = GraphInput::new(12, edges.clone());
    let captioned = GraphInput {
        caption: Some(
            (0..12)
                .map(|v| [if v % 3 == 0 { 400.0 } else { 20.0 }, 12.0])
                .collect(),
        ),
        ..GraphInput::new(12, edges)
    };
    let options = LayoutOptions::preset(Preset::Circle);
    assert_eq!(tree(&plain, &options), tree(&captioned, &options));
}

/// Without `circle_lift`, every node of `input` sits at one radius from the ring's centre and every angular gap is
/// the same: the radius to 1e-6 relative, the gaps to 1e-6 rad (the f32 positions alone move an angle by about
/// 1e-8 at 1,000 nodes, 1e-6 of the gap there), on the positions as returned.
fn assert_true_circle(input: &GraphInput, what: &str) {
    let options = LayoutOptions::preset(Preset::Circle);
    assert!(!options.circle_lift, "lift is opt-in");
    let p = tree(input, &options);
    #[allow(clippy::cast_precision_loss, reason = "a node count")]
    let n = p.len() as f64;
    // Equal angles round a full circle sum to the centre
    let centre = [
        p.iter().map(|q| q[0]).sum::<f64>() / n,
        p.iter().map(|q| q[1]).sum::<f64>() / n,
    ];
    let radius: Vec<f64> = p
        .iter()
        .map(|q| kosmeo_core::math::hypot(q[0] - centre[0], q[1] - centre[1]))
        .collect();
    for (v, r) in radius.iter().enumerate() {
        assert!(
            (r / radius[0] - 1.0).abs() < 1e-6,
            "{what}: node {v} at {r}, node 0 at {}",
            radius[0]
        );
    }
    let mut angles: Vec<f64> = p
        .iter()
        .map(|q| kosmeo_core::math::atan2(q[1] - centre[1], q[0] - centre[0]))
        .collect();
    angles.sort_by(f64::total_cmp);
    let step = std::f64::consts::TAU / n;
    let wrap = angles[0] + std::f64::consts::TAU - angles[angles.len() - 1];
    for gap in angles.windows(2).map(|w| w[1] - w[0]).chain([wrap]) {
        assert!(
            (gap - step).abs() < 1e-6,
            "{what}: gap {gap} against {step}"
        );
    }
}

#[test]
fn circle_without_lift_is_a_true_circle_with_even_gaps() {
    // grafeo-ui's home sample (34 nodes, 67 edges, its `sampleGraph` in order), with uneven node sizes and captions
    #[rustfmt::skip]
    let edges: Vec<[u32; 2]> = vec![
        [0, 7], [0, 3], [0, 12], [0, 1], [1, 2], [2, 4], [3, 2], [6, 5], [5, 7], [5, 0], [7, 8], [8, 9], [8, 10],
        [8, 11], [11, 13], [12, 13], [12, 14], [13, 15], [14, 8], [16, 0], [17, 0], [0, 18], [1, 18], [2, 18],
        [3, 18], [4, 18], [5, 21], [6, 21], [7, 22], [8, 19], [9, 19], [10, 19], [11, 19], [12, 20], [13, 20],
        [14, 20], [15, 20], [16, 22], [17, 18], [0, 24], [1, 24], [2, 24], [3, 26], [4, 28], [5, 24], [6, 24],
        [7, 24], [8, 25], [9, 25], [10, 25], [11, 28], [12, 26], [13, 26], [14, 26], [15, 29], [16, 29], [17, 27],
        [18, 24], [19, 25], [20, 26], [21, 24], [22, 28], [23, 27], [1, 30], [1, 31], [20, 32], [6, 33],
    ];
    let mut degree = [0_u8; 34];
    for &[a, b] in &edges {
        degree[a as usize] += 1;
        degree[b as usize] += 1;
    }
    let sample = GraphInput {
        size: Some(degree.iter().map(|&d| 4.0 + f32::from(d)).collect()),
        caption: Some(
            (0..34_u8)
                .map(|v| [30.0 + f32::from(v % 7) * 12.0, 12.0])
                .collect(),
        ),
        ..GraphInput::new(34, edges)
    };
    assert_true_circle(&sample, "home sample");
    assert_true_circle(
        &GraphInput::new(1_000, kosmeo_test_graphs::gnm(1_000, 4_000)),
        "gnm 1,000",
    );
}

fn compact() -> LayoutOptions {
    LayoutOptions {
        tree_style: kosmeo_core::TreeStyle::Compact,
        ..preset()
    }
}

/// Crossings between edges that share no end, from positions.
fn crossings(p: &[[f64; 2]], edges: &[[u32; 2]]) -> u32 {
    kosmeo_core::measure::crossings(p, edges, &mut kosmeo_core::budget::Budget::unlimited())
        .unwrap_or(0)
}

#[test]
fn a_compact_tree_keeps_its_rows_never_crosses_and_shortens_the_edges() {
    let mut rng = kosmeo_core::rng::Rng::new(3);
    let edges: Vec<[u32; 2]> = (1..400_u32)
        .map(|v| [u32::try_from(rng.below(v as usize)).expect("below v"), v])
        .collect();
    let input = GraphInput::new(400, edges.clone());
    let (tidy, compact) = (tree(&input, &preset()), tree(&input, &compact()));
    let length = f64::from(preset().edge_length);
    // The same rows: each child one row below its parent
    for &[a, b] in &edges {
        assert!(((compact[a as usize][1] - compact[b as usize][1]) - length).abs() < 1e-3);
    }
    assert_eq!(crossings(&compact, &edges), 0);
    let total = |p: &[[f64; 2]]| {
        edges
            .iter()
            .map(|&[a, b]| {
                let (a, b) = (a as usize, b as usize);
                kosmeo_core::math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1])
            })
            .sum::<f64>()
    };
    assert!(
        total(&compact) < total(&tidy),
        "compact {} against tidy {}",
        total(&compact),
        total(&tidy)
    );
    // Up to the size dot's x-positioning runs at, as narrow as dot packs it: narrower than tidy on irregular trees
    let width = |p: &[[f64; 2]]| {
        let xs = p.iter().map(|q| q[0]);
        xs.clone().fold(f64::NEG_INFINITY, f64::max) - xs.fold(f64::INFINITY, f64::min)
    };
    assert!(
        width(&compact) < width(&tidy),
        "compact {} against tidy {}",
        width(&compact),
        width(&tidy)
    );
}

fn layered() -> LayoutOptions {
    LayoutOptions::preset(Preset::Layered)
}

#[test]
fn layered_puts_every_edge_of_a_dag_at_least_a_row_down() {
    let mut rng = kosmeo_core::rng::Rng::new(6);
    let edges: Vec<[u32; 2]> = (0..300)
        .filter_map(|_| {
            let (a, b) = (rng.below(120), rng.below(120));
            (a < b).then(|| {
                [
                    u32::try_from(a).expect("small"),
                    u32::try_from(b).expect("small"),
                ]
            })
        })
        .collect();
    let p = tree(&GraphInput::new(120, edges.clone()), &layered());
    let length = f64::from(layered().edge_length);
    for &[a, b] in &edges {
        assert!(
            p[a as usize][1] - p[b as usize][1] >= length - 1e-3,
            "{a} -> {b}"
        );
    }
    // Nodes in a row keep their room
    for a in 0..120 {
        for b in a + 1..120 {
            if (p[a][1] - p[b][1]).abs() < 1e-6 {
                assert!(
                    (p[a][0] - p[b][0]).abs() >= 14.0 - 1e-6,
                    "{a} and {b} overlap"
                );
            }
        }
    }
}

#[test]
fn layered_takes_cycles_and_a_simple_dag_without_crossings() {
    let cyclic = GraphInput::new(5, vec![[0, 1], [1, 2], [2, 0], [2, 3], [3, 4], [4, 2]]);
    assert!(
        tree(&cyclic, &layered())
            .iter()
            .all(|q| q[0].is_finite() && q[1].is_finite())
    );
    // A diamond with a tail: no crossings needed, none drawn
    let edges = vec![[0, 1], [0, 2], [1, 3], [2, 3], [3, 4]];
    let p = tree(&GraphInput::new(5, edges.clone()), &layered());
    assert_eq!(crossings(&p, &edges), 0);
}

#[test]
fn circle_lifts_nodes_off_the_edges_that_skim_them() {
    let mut rng = kosmeo_core::rng::Rng::new(21);
    let tree: Vec<[u32; 2]> = (1..1_000_u32)
        .map(|v| [u32::try_from(rng.below(v as usize)).expect("below v"), v])
        .collect();
    let random: Vec<[u32; 2]> = (0..450)
        .filter_map(|_| {
            let (a, b) = (rng.below(300), rng.below(300));
            (a != b).then(|| {
                [
                    u32::try_from(a).expect("small"),
                    u32::try_from(b).expect("small"),
                ]
            })
        })
        .collect();
    // On a tree nearly every skimmed node comes free; on a random graph the short edges between neighbours on the
    // circle lift together, so most stay (the trade of fewest crossings)
    for (n, edges, most) in [(1_000, tree, 1), (300, random, 300)] {
        let p = tree_of(
            &GraphInput::new(n, edges.clone()),
            &LayoutOptions {
                circle_lift: true,
                ..LayoutOptions::preset(Preset::Circle)
            },
        );
        let (overlaps, hits) =
            kosmeo_core::measure::drawn_overlaps(&p, &vec![7.0; p.len()], &edges);
        assert_eq!(overlaps, 0, "{n}");
        assert!(hits <= most, "{n}: {hits} nodes on edges");
    }
}

fn tree_of(input: &GraphInput, options: &LayoutOptions) -> Vec<[f64; 2]> {
    tree(input, options)
}

#[test]
fn leaf_stacking_brings_a_folder_tree_near_the_aspect_with_nothing_on_an_edge() {
    // A root with 40 files and 3 folders of 30 files each: one row is a strip
    let mut edges: Vec<[u32; 2]> = (1..=40).map(|f| [0, f]).collect();
    let mut next = 41;
    for _ in 0..3 {
        let folder = next;
        edges.push([0, folder]);
        next += 1;
        for _ in 0..30 {
            edges.push([folder, next]);
            next += 1;
        }
    }
    let input = GraphInput::new(next, edges.clone());
    let aspect = |p: &[[f64; 2]]| {
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for q in p {
            for k in 0..2 {
                low[k] = low[k].min(q[k]);
                high[k] = high[k].max(q[k]);
            }
        }
        (high[0] - low[0]) / (high[1] - low[1])
    };
    // Leaf blocks alone: no subtree bands on either side
    let flat = tree(
        &input,
        &LayoutOptions {
            leaf_stacking: kosmeo_core::Switch::Off,
            subtree_rows: kosmeo_core::Switch::Off,
            ..LayoutOptions::preset(Preset::Tree)
        },
    );
    let stacking = LayoutOptions {
        leaf_stacking: kosmeo_core::Switch::Auto,
        subtree_rows: kosmeo_core::Switch::Off,
        ..LayoutOptions::preset(Preset::Tree)
    };
    let stacked = tree(&input, &stacking);
    let off = |a: f64| kosmeo_core::math::ln(a / (4.0 / 3.0)).abs();
    assert!(
        off(aspect(&stacked)) < off(aspect(&flat)) / 2.0,
        "{} against {}",
        aspect(&stacked),
        aspect(&flat)
    );
    let (overlaps, hits) =
        kosmeo_core::measure::drawn_overlaps(&stacked, &vec![7.0; stacked.len()], &edges);
    assert_eq!((overlaps, hits), (0, 0));
    assert_eq!(crossings(&stacked, &edges), 0);
    assert_eq!(stacked, tree(&input, &stacking), "deterministic");
}

#[test]
fn radial_blocks_put_nothing_on_an_edge_and_never_grow_the_drawing() {
    // A root with 4 folders; folder 1 holds `files`, the others 3 each
    let folders = |files: u32| {
        let mut edges: Vec<[u32; 2]> = (1..=4).map(|f| [0, f]).collect();
        let mut next = 5;
        for (folder, count) in [(1, files), (2, 3), (3, 3), (4, 3)] {
            for _ in 0..count {
                edges.push([folder, next]);
                next += 1;
            }
        }
        (GraphInput::new(next, edges.clone()), edges)
    };
    let fan = trees::stack::Stacking::Fan;
    // At a fixed block width: nothing crosses, overlaps or sits on an edge
    let (input, edges) = folders(60);
    let graph = Graph::new(&input);
    let half = vec![7.0; input.node_count as usize];
    let forest = trees::forest(&input, &graph, None);
    let blocked = radial_rows(&forest, &half, 55.0, Some((4, fan)));
    let (overlaps, hits) = kosmeo_core::measure::drawn_overlaps(&blocked, &half, &edges);
    assert_eq!((overlaps, hits), (0, 0));
    assert_eq!(crossings(&blocked, &edges), 0);
    // A folder of 300 files: the search never gives a larger drawing than one ring (here none smaller either: one
    // big folder next to the root; the crates folder tree shrinks by 40 %, the measurement's case)
    let (input, _) = folders(300);
    let graph = Graph::new(&input);
    let half = vec![7.0; input.node_count as usize];
    let options = LayoutOptions::preset(Preset::Radial);
    let extent = |p: &[[f64; 2]]| {
        p.iter()
            .map(|q| kosmeo_core::math::hypot(q[0] - p[0][0], q[1] - p[0][1]))
            .fold(0.0, f64::max)
    };
    let plain = radial_stacked(&input, &graph, &half, 55.0, &options, None);
    let stacked = radial_stacked(&input, &graph, &half, 55.0, &options, Some(fan));
    assert!(
        extent(&stacked) <= extent(&plain),
        "{} against {}",
        extent(&stacked),
        extent(&plain)
    );
    assert_eq!(
        stacked,
        radial_stacked(&input, &graph, &half, 55.0, &options, Some(fan))
    );
}

#[test]
fn a_deep_tree_in_a_wide_frame_grows_right_and_nothing_else_moves() {
    // A path of 120 nodes, each with one leaf: 120 rows deep, two wide
    let mut edges: Vec<[u32; 2]> = (0..119).map(|v| [v, v + 1]).collect();
    edges.extend((0..120).map(|v| [v, 120 + v]));
    let input = GraphInput::new(240, edges);
    let framed = LayoutOptions {
        frame: Some([1280.0, 800.0]),
        ..LayoutOptions::preset(Preset::Tree)
    };
    let run = |options: &LayoutOptions| {
        let mut engine = create(&input, options).expect("tree");
        while !engine.step(1000).done {}
        engine.result()
    };
    let auto = run(&framed);
    assert_eq!(auto.chosen.tree_direction, Some("right"));
    // The same drawing as asking for right outright, and down is the plain tree turned back
    let right = run(&LayoutOptions {
        tree_direction: kosmeo_core::TreeDirection::Right,
        ..framed.clone()
    });
    assert_eq!(auto.positions, right.positions);
    let down = run(&LayoutOptions {
        tree_direction: kosmeo_core::TreeDirection::Down,
        ..framed.clone()
    });
    assert_eq!(down.chosen.tree_direction, Some("down"));
    // Without a frame auto stays down: the default output is the plain tree's
    let plain = run(&LayoutOptions::preset(Preset::Tree));
    let pinned = run(&LayoutOptions {
        tree_direction: kosmeo_core::TreeDirection::Down,
        ..LayoutOptions::preset(Preset::Tree)
    });
    assert_eq!(plain.positions, pinned.positions);
    assert_eq!(plain.chosen.tree_direction, Some("down"));
}

#[test]
fn a_numeric_budget_is_refused_and_auto_reports_none() {
    let input = GraphInput::new(3, vec![[0, 1], [1, 2]]);
    for preset in [
        Preset::Tree,
        Preset::Layered,
        Preset::Radial,
        Preset::Balloon,
        Preset::Circle,
    ] {
        let numeric = LayoutOptions {
            budget: kosmeo_core::WorkBudget::Units(100),
            ..LayoutOptions::preset(preset)
        };
        assert_eq!(
            create(&input, &numeric).err(),
            Some(LayoutError::Unsupported {
                option: "budget",
                layout: preset.name()
            }),
            "{preset:?}"
        );
        let mut run = create(&input, &LayoutOptions::preset(preset)).expect("auto is accepted");
        while !run.step(100).done {}
        assert_eq!(run.result().chosen.budget, None, "{preset:?}");
    }
}

#[test]
fn layered_wraps_a_drawing_too_wide_for_the_frame() {
    // grafeo-ui's dag-500 lays out 13 times as wide as tall; wrapped, it comes near the aspect
    let input = GraphInput::new(500, kosmeo_test_graphs::dag(500));
    let p = tree(&input, &layered());
    let span = |k: usize| {
        let (low, high) = p
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| {
                (l.min(q[k]), h.max(q[k]))
            });
        high - low
    };
    let aspect = span(0) / span(1);
    assert!((0.5..2.0).contains(&aspect), "{aspect}");
}

#[test]
fn a_tree_wider_than_four_to_one_is_banded_and_says_why() {
    // dag-500's spanning tree is 18 times as wide as tall in one row; banded, it comes near the aspect
    let input = GraphInput::new(500, kosmeo_test_graphs::dag(500));
    let run = |rows| {
        let options = LayoutOptions {
            subtree_rows: rows,
            ..LayoutOptions::preset(Preset::Tree)
        };
        let mut run = create(&input, &options).expect("tree is built");
        while !run.step(1_000).done {}
        run.result()
    };
    let aspect = |p: &[f32]| {
        let span = |k: usize| {
            let (low, high) = p
                .iter()
                .skip(k)
                .step_by(2)
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), &x| {
                    (l.min(x), h.max(x))
                });
            high - low
        };
        span(0) / span(1)
    };
    let banded = run(kosmeo_core::Switch::Auto);
    assert!(
        (0.5..2.0).contains(&aspect(&banded.positions)),
        "{}",
        aspect(&banded.positions)
    );
    assert_eq!(banded.chosen.band_reason, Some("wide"));
    assert!(banded.chosen.band_width.is_some_and(|w| w > 0));
    let one_row = run(kosmeo_core::Switch::Off);
    assert!(aspect(&one_row.positions) > 4.0);
    assert_eq!(
        (one_row.chosen.band_width, one_row.chosen.band_reason),
        (None, None)
    );
}

#[test]
fn the_nearest_band_is_found_without_drawing_every_width() {
    let drawn = std::cell::RefCell::new(Vec::new());
    let draw = |width: u32| {
        drawn.borrow_mut().push(width);
        (f64::from(width) - 50.0, width * 2)
    };

    let best = crate::nearest(&crate::BANDS, draw);

    // 48 and 64 lie on either side
    assert_eq!(best, Some((48, 96)));
    assert!(drawn.borrow().len() <= 4, "{drawn:?}");
}

#[test]
fn no_band_widths_give_no_band() {
    assert_eq!(crate::nearest(&[], |width| (0.0, width)), None);
}
