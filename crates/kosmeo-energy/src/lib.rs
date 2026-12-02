//! # kosmeo-energy
//!
//! The energy engine (design sections 4 to 6): every criterion of a good drawing is a weighted term of one energy,
//! started from a planar drawing or Pivot MDS and minimised by annealing (the lab's reference) or by SGD and Adam
//! (the interactive path). It draws the two-phase presets, `stress`, and the planned focus and grouped layouts, and
//! the 2.5D and 3D modes. You probably want the `kosmeo` crate, which picks the engine for a preset.
//!
//! ## Modules
//!
//! - [`terms`]: one module per term of section 4.1
//! - [`start`]: the starts of section 5
//! - [`optimise`]: annealing and SGD with Adam (section 6.2)
//! - [`modes`]: hidden types (2.5D) and depth (3D)
//! - [`focus`], [`grouped`]: the planned layouts on this engine (section 10)

#![forbid(unsafe_code)]

#[cfg(test)]
mod fixture;
pub mod focus;
pub mod grouped;
pub mod modes;
pub mod optimise;
pub mod prepared;
pub mod presets;
pub mod scene;
pub mod start;
pub mod terms;
pub mod weights;

use kosmeo_core::geometry::Point;
use kosmeo_core::math;
use kosmeo_core::pairs::EXACT_BELOW;
use kosmeo_core::{Engine, GraphInput, LayoutError, LayoutOptions, Result, Start};

use crate::optimise::anneal::{Annealing, Finish, RANGE, min_area};
use crate::prepared::Prepared;
use crate::presets::PresetStart;
use crate::scene::Scene;
use crate::weights::Weights;

/// Starts a layout of `input` with the energy engine: the preset's weights, compactness and start, overridden by the
/// options (dials, then raw weights; compactness; start).
///
/// # Errors
///
/// [`LayoutError::NotImplemented`] for the planned layouts on this engine; [`LayoutError::LengthMismatch`] for given
/// start positions of the wrong length.
pub fn create(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>> {
    let settings = presets::settings(options.preset)?;
    let layout = options.preset.name();
    if let Some(option) = unsupported(options) {
        return Err(LayoutError::Unsupported { option, layout });
    }
    if input.node_count > NODE_LIMIT {
        return Err(LayoutError::TooLarge {
            layout,
            node_count: input.node_count,
            limit: NODE_LIMIT,
        });
    }
    let prepared = Prepared::new(input);
    let n = prepared.n();
    let weights = weights(&settings, options);
    let compactness = f64::from(options.compactness.unwrap_or(settings.compactness));
    let edge_length = f64::from(options.edge_length);
    // A computed start, grown to the target area so the run starts at its size
    let scaled = |mut p: Vec<Point>| {
        let target = min_area(&prepared, edge_length) * math::powf(RANGE, 1.0 - compactness);
        let grow = (target / options.shape.area(&p).max(1e-9)).sqrt();
        for q in &mut p {
            *q = [q[0] * grow, q[1] * grow];
        }
        p
    };
    let start: Vec<Point> = match (&options.start, settings.start) {
        (Start::Given(flat), _) => {
            if flat.len() != 2 * n {
                return Err(LayoutError::LengthMismatch {
                    what: "start",
                    per: "coordinate, two per node",
                    expected: 2 * n,
                    got: flat.len(),
                });
            }
            flat.as_chunks::<2>()
                .0
                .iter()
                .map(|xy| [f64::from(xy[0]), f64::from(xy[1])])
                .collect()
        }
        (Start::Pivot, _) | (Start::Preset, PresetStart::Pivot) => {
            scaled(start::pivot_mds::pivot_mds(&prepared.graph, options.seed))
        }
        // From the exact limit up, a preset's own start gives way to the pivot start (design section 17.1)
        (Start::Preset | Start::Planar, _) if n >= EXACT_BELOW => {
            scaled(start::pivot_mds::pivot_mds(&prepared.graph, options.seed))
        }
        (Start::Spectral, _) | (Start::Preset, PresetStart::Spectral) => {
            scaled(start::spectral::spectral(&prepared.graph))
        }
        // In the lab's frame, not grown to the target: the scale steps take it there, as in the lab
        (Start::Planar, _) | (Start::Preset, PresetStart::Planar | PresetStart::PlainPlanar) => {
            let centred = !matches!(
                (&options.start, settings.start),
                (Start::Preset, PresetStart::PlainPlanar)
            );
            start::planar::planar(
                &prepared.graph,
                &prepared.importance,
                centred,
                options.seed,
                edge_length,
            )
        }
    };
    let scene = Scene::new(prepared, start, weights, options.shape, edge_length);
    Ok(Box::new(Annealing::new(
        scene,
        compactness,
        options.steps_per_node,
        f64::from(options.floor_cap),
        options.seed,
        Finish {
            project: options.project,
            result_budget: options.result_budget,
            frame: options.frame.map(|frame| frame.map(f64::from)),
            push_cap: options.push_cap.map(f64::from),
            measures: options.measures.unwrap_or(options.frame.is_none()),
        },
    )))
}

/// The most nodes this engine takes (the top of the shared test ladder). Every pair's hop distance is kept only below
/// `pairs::EXACT_BELOW`; above it, edges plus pivots (design 17.1), so memory stays linear up to the limit.
pub const NODE_LIMIT: u32 = 20_000;

/// The weights of a layout: the defaults, the preset's dials and raw weights, then the caller's dials (relative to
/// the preset's weight) and raw weights.
fn weights(settings: &presets::Settings, options: &LayoutOptions) -> Weights {
    Weights::default()
        .dials(&settings.dials)
        .raw(&settings.weights)
        .dials(&options.dials)
        .raw(&options.weights)
}

/// The first option set that this engine doesn't honour yet.
fn unsupported(options: &LayoutOptions) -> Option<&'static str> {
    use kosmeo_core::{Dimensions, Hide};
    [
        ("dimensions", options.dimensions != Dimensions::Two),
        ("previous", options.previous.is_some()),
        ("pinned", options.pinned.is_some()),
        ("anchor", options.anchor.is_some()),
        ("main_node", options.main_node.is_some()),
        ("hide", options.hide != Hide::None),
        ("max_iterations", options.max_iterations.is_some()),
    ]
    .into_iter()
    .find_map(|(option, set)| set.then_some(option))
}

#[cfg(test)]
mod tests {
    use kosmeo_core::{Dimensions, Hide, Preset, Term};

    use super::*;

    #[test]
    fn a_dial_is_relative_to_the_presets_weight() {
        let dial = |preset, term| {
            let options = LayoutOptions {
                dials: vec![(term, 0.5)],
                ..LayoutOptions::preset(preset)
            };
            weights(&presets::settings(preset).unwrap(), &options).get(term)
        };
        assert_eq!(dial(Preset::Compact, Term::Cross), 2680.0);
        // A term the preset switched off stays off; a raw weight turns it on
        assert_eq!(dial(Preset::Stress, Term::Cross), 0.0);
        let spectral = presets::settings(Preset::Spectral).unwrap();
        let own = weights(&spectral, &LayoutOptions::preset(Preset::Spectral));
        assert!((dial(Preset::Spectral, Term::Cross) - own.get(Term::Cross)).abs() < 1e-6);
    }

    #[test]
    fn options_this_engine_ignores_are_refused() {
        let input = GraphInput::new(2, vec![[0, 1]]);
        let base = || LayoutOptions::preset(Preset::Spectral);
        let cases = [
            (
                LayoutOptions {
                    dimensions: Dimensions::Three,
                    ..base()
                },
                "dimensions",
            ),
            (
                LayoutOptions {
                    previous: Some(vec![0.0; 4]),
                    ..base()
                },
                "previous",
            ),
            (
                LayoutOptions {
                    pinned: Some(vec![false; 2]),
                    ..base()
                },
                "pinned",
            ),
            (
                LayoutOptions {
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
                    max_iterations: Some(10),
                    ..base()
                },
                "max_iterations",
            ),
        ];
        for (options, option) in cases {
            assert_eq!(
                create(&input, &options).err(),
                Some(LayoutError::Unsupported {
                    option,
                    layout: "spectral"
                })
            );
        }
    }

    #[test]
    fn a_graph_past_the_node_limit_is_refused_before_any_allocation() {
        let input = GraphInput::new(NODE_LIMIT + 1, Vec::new());
        assert_eq!(
            create(&input, &LayoutOptions::preset(Preset::Spectral)).err(),
            Some(LayoutError::TooLarge {
                layout: "spectral",
                node_count: NODE_LIMIT + 1,
                limit: NODE_LIMIT
            })
        );
    }

    #[test]
    fn a_large_graph_without_a_given_start_takes_the_pivot_start() {
        // From the exact limit up, the pivot start stands in for kosmeo's planar start
        let input = GraphInput::new(1_000, kosmeo_test_graphs::gnm(1_000, 4_000));
        let options = LayoutOptions {
            steps_per_node: 1,
            ..LayoutOptions::preset(Preset::Kosmeo)
        };
        assert!(create(&input, &options).is_ok());
        let small = GraphInput::new(3, vec![[0, 1], [1, 2]]);
        let pivot = LayoutOptions {
            start: Start::Pivot,
            ..LayoutOptions::preset(Preset::Kosmeo)
        };
        let run = create(&small, &pivot).unwrap();
        assert!(run.positions().iter().all(|x| x.is_finite()));
    }

    #[test]
    fn a_planned_layout_says_it_is_not_built_yet() {
        let input = GraphInput::new(2, vec![[0, 1]]);
        let result = create(&input, &LayoutOptions::preset(Preset::Focus));
        assert_eq!(
            result.err(),
            Some(LayoutError::NotImplemented { layout: "focus" })
        );
    }
}
