//! `clear_overlaps`: no node on another on any preset, in the plane and in space, and nothing moved without need.

#![cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]

use kosmeo::{
    Dimensions, EngineKind, Goal, GraphInput, LayoutOptions, LayoutResult, Place, Preset, Switch,
};
use kosmeo_test_graphs::clustered;

/// A clustered graph with node radii from 4 to 60 and, on every third node, a caption up to 120 wide.
fn sized(nodes: u32, edges: u32) -> GraphInput {
    GraphInput {
        size: Some(
            (0..nodes)
                .map(|v| 4.0 + f32::from(u8::try_from(v * 19 % 57).expect("below 57")))
                .collect(),
        ),
        caption: Some(
            (0..nodes)
                .map(|v| match v % 3 {
                    0 => [
                        20.0 * f32::from(u8::try_from(v % 7).expect("below 7")),
                        12.0,
                    ],
                    _ => [0.0; 2],
                })
                .collect(),
        ),
        ..GraphInput::new(nodes, clustered(nodes, edges).edges)
    }
}

/// A short run, on a graph past the edge count up to which the force engines always project.
fn run(preset: Preset, dimensions: Dimensions, clear_overlaps: Switch) -> LayoutResult {
    let input = match preset.engine() {
        EngineKind::Energy => sized(40, 80),
        EngineKind::Layered => sized(100, 150),
        EngineKind::Multilevel | EngineKind::Composite => sized(300, 2_400),
    };
    let options = LayoutOptions {
        dimensions,
        clear_overlaps,
        steps_per_node: 19,
        // The projection in space clears a graph this small; without it there is something left to do
        project: dimensions == Dimensions::Two,
        ..LayoutOptions::preset(preset)
    };
    kosmeo::layout(&input, &options).expect("every preset lays it out")
}

#[test]
fn no_preset_ends_with_a_node_on_another() {
    for dimensions in [Dimensions::Two, Dimensions::Three] {
        let mut before = 0;
        for &preset in Preset::ALL {
            let [off, on] = [Switch::Off, Switch::On].map(|clear| run(preset, dimensions, clear));
            assert_eq!(on.measures.node_overlaps, 0, "{preset:?} {dimensions:?}");
            assert!(
                !on.missed.iter().any(|goal| goal.goal == Goal::NodeOverlap),
                "{preset:?}"
            );
            // Without an overlap to clear, the layout is the one without the option, byte for byte
            if off.measures.node_overlaps == 0 {
                assert_eq!(on.positions, off.positions, "{preset:?} {dimensions:?}");
            }
            before += off.measures.node_overlaps;
        }
        assert!(before > 0, "{dimensions:?}: the option has something to do");
    }
}

#[test]
fn the_layered_drawings_only_grow() {
    for preset in [Preset::Tree, Preset::Layered, Preset::Radial] {
        let [off, on] = [Switch::Off, Switch::On].map(|clear| run(preset, Dimensions::Two, clear));
        assert!(off.measures.node_overlaps > 0, "{preset:?}");
        assert_eq!(on.measures.node_overlaps, 0, "{preset:?}");
        assert_eq!(on.measures.crossings, off.measures.crossings, "{preset:?}");
        // Every coordinate by the same factor, across and down apart for the drawings in rows
        let far = |p: &[f32], axis| {
            let along = p.iter().skip(axis).step_by(2);
            along.fold(0.0_f32, |far, x| far.max(x.abs()))
        };
        let grown = [0, 1].map(|axis| far(&on.positions, axis) / far(&off.positions, axis));
        assert_eq!(grown[0] == grown[1], preset == Preset::Radial, "{grown:?}");
        for (i, (a, b)) in on.positions.iter().zip(&off.positions).enumerate() {
            assert!(
                (a - b * grown[i % 2]).abs() < 1.0,
                "{preset:?}: {a} from {b}"
            );
        }
    }
}

#[test]
fn pinned_and_kept_nodes_stay_where_they_are() {
    let input = sized(300, 2_400);
    let first = run(Preset::Classic, Dimensions::Two, Switch::On);
    let options = |pinned: Option<Vec<bool>>, place, previous| LayoutOptions {
        previous: Some(previous),
        pinned,
        place,
        clear_overlaps: Switch::On,
        ..LayoutOptions::preset(Preset::Classic)
    };
    let pinned: Vec<bool> = (0..300).map(|v| v % 5 == 0).collect();
    let held = options(Some(pinned.clone()), Place::All, first.positions.clone());
    let again = kosmeo::layout(&input, &held).expect("a warm start");
    for v in (0..300).filter(|&v| pinned[v]) {
        assert_eq!(
            again.positions[2 * v..2 * v + 2],
            first.positions[2 * v..2 * v + 2]
        );
    }
    assert_eq!(again.measures.node_overlaps, 0);
    // New nodes only: the last thirty
    let mut known = first.positions.clone();
    known[540..].fill(f32::NAN);
    let placed = kosmeo::layout(&input, &options(None, Place::New, known)).expect("new nodes");
    assert_eq!(placed.positions[..540], first.positions[..540]);
    assert_eq!(placed.measures.node_overlaps, 0);
}

#[test]
fn a_frame_is_pushed_apart_as_drawn() {
    let layout = |clear_overlaps| {
        let options = LayoutOptions {
            frame: Some([640.0, 400.0]),
            measures: Some(true),
            clear_overlaps,
            ..LayoutOptions::preset(Preset::Classic)
        };
        let input = GraphInput::new(300, clustered(300, 1_200).edges);
        kosmeo::layout(&input, &options)
            .expect("a framed layout")
            .measures
    };
    let (off, on) = (layout(Switch::Auto), layout(Switch::On));
    assert!(off.node_overlaps > 0);
    assert_eq!(on.node_overlaps, 0);
}
