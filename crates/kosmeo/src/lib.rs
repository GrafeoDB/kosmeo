//! # kosmeo
//!
//! Graph layout for node-link views. One call lays out a graph given as flat arrays, with a named preset and options
//! that override it; the same layout can be run in steps, so a caller can draw progress and stop at its own time cap.
//! Three engines sit behind the presets (energy, multilevel force and layered), each a Cargo feature.
//!
//! ```
//! use kosmeo::{GraphInput, LayoutError, LayoutOptions, Preset};
//!
//! let graph = GraphInput::new(3, vec![[0, 1], [1, 2]]);
//! let result = kosmeo::layout(&graph, &LayoutOptions::preset(Preset::Kosmeo));
//! // A positions pair per node, or the feature the preset's engine needs
//! match result {
//!     Ok(layout) => assert_eq!(layout.positions.len(), 6),
//!     Err(error) => assert!(matches!(error, LayoutError::EngineNotEnabled { .. })),
//! }
//! ```
//!
//! ## Presets
//!
//! A layout with no preset named uses `kosmeo`; `classic` has parameters similar to forceatlas2. Layouts with a
//! 3D form of their own also answer to a 3D name, an alias for the 2D preset in 3D (`ball` is `circle` with
//! `dimensions: 3`); a caller may use either. The energy presets (`kosmeo`, `tight`, `spectral`, `compact`,
//! `smooth`) lay out in exact mode below `exact_below` nodes (1,000 by default); from there up the graph goes to the
//! force engine with `classic`'s forces, so above that size these presets give `classic`'s layout.
//!
//! A caller may use the preset name or the 3D name:
//!
//! ```
//! use kosmeo::{LayoutOptions, Preset};
//!
//! assert_eq!(LayoutOptions::default().preset, Preset::Kosmeo);
//! ```
//!
//! ## Modules
//!
//! The types come from `kosmeo-core` and are re-exported here; the engines are the `kosmeo-energy`,
//! `kosmeo-multilevel` and `kosmeo-layered` crates.

#![forbid(unsafe_code)]

mod hide;

pub use kosmeo_core::{
    Chosen, CircleStart, Detail, Dimensions, Engine, EngineKind, FocusRings, Goal, Graph,
    GraphInput, HiddenType, Hide, LayoutError, LayoutOptions, LayoutResult, Measures, MissedGoal,
    Motion, MoveCap, MoveKind, Preset, Result, Shape, Start, Step, Switch, Term, TreeDirection,
    TreeStyle,
};

/// Starts a layout: checks the input and options, then hands the graph to the preset's engine.
///
/// # Errors
///
/// The input's and options' check errors ([`LayoutError::EdgeOutOfRange`], [`LayoutError::LengthMismatch`],
/// [`LayoutError::DialOutOfRange`]), [`LayoutError::EngineNotEnabled`] when the preset's engine is compiled out, and
/// [`LayoutError::NotImplemented`] for layouts not built yet.
pub fn create_layout(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>> {
    input.check()?;
    options.check()?;
    let (drawn, kind) = route(options, input.node_count as usize);
    let reason = if drawn == options.preset { "" } else { ROUTED };
    // 2.5D wraps every engine; in 3D the engines still refuse `hide` until the depth bands exist
    let inner = if options.hide != Hide::None && options.dimensions == Dimensions::Two {
        hide::create(input, options)?
    } else {
        engine(input, options)?
    };
    Ok(Box::new(Drawn {
        inner,
        name: drawn.name_in(options.dimensions),
        engine: feature_of(kind),
        reason,
    }))
}

/// Why an energy preset was drawn as `classic`. The threshold is `LayoutOptions::exact_below`, not a fixed
/// number; interpolating the value would change `LayoutResult::drawn_reason` from `&'static str` to `String`.
const ROUTED: &str =
    "the energy presets lay out with classic's forces from exact_below nodes (1,000 unless set)";

/// A layout that names in its result the preset that drew it.
struct Drawn {
    inner: Box<dyn Engine>,
    name: &'static str,
    /// The engine that drew it (`chosen.engine`).
    engine: &'static str,
    reason: &'static str,
}

impl Engine for Drawn {
    fn step(&mut self, n: u32) -> Step {
        self.inner.step(n)
    }

    fn positions(&self) -> &[f32] {
        self.inner.positions()
    }

    fn result(&self) -> LayoutResult {
        let inner = self.inner.result();
        // The hidden layer's account of the drawing wins over the routing's: `drawnAs` already names the engine
        let reason = if inner.drawn_reason.is_empty() {
            self.reason
        } else {
            inner.drawn_reason
        };
        LayoutResult {
            drawn_as: self.name,
            drawn_reason: reason,
            chosen: kosmeo_core::Chosen {
                engine: self.engine,
                ..inner.chosen.clone()
            },
            ..inner
        }
    }
}

/// The routed preset's engine on `input`.
pub(crate) fn engine(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>> {
    let layout = options.preset.name();
    let routed = route(options, input.node_count as usize);
    match routed.1 {
        #[cfg(feature = "energy")]
        EngineKind::Energy => kosmeo_energy::create(input, options),
        #[cfg(feature = "multilevel")]
        EngineKind::Multilevel => kosmeo_multilevel::create(
            input,
            &LayoutOptions {
                preset: routed.0,
                ..options.clone()
            },
        ),
        #[cfg(feature = "layered")]
        EngineKind::Layered => kosmeo_layered::create(input, options),
        // The circle takes its order from the layered engine; its spread is even until the energy engine's lands
        #[cfg(feature = "layered")]
        EngineKind::Composite => kosmeo_layered::create(input, options),
        #[allow(
            unreachable_patterns,
            reason = "reached only when an engine's feature is off"
        )]
        kind => Err(LayoutError::EngineNotEnabled {
            layout,
            feature: feature_of(kind),
        }),
    }
}

/// Lays out a graph to the end: [`create_layout`], then steps until the engine is done.
///
/// # Errors
///
/// As [`create_layout`].
pub fn layout(input: &GraphInput, options: &LayoutOptions) -> Result<LayoutResult> {
    let mut run = create_layout(input, options)?;
    while !run.step(1000).done {}
    Ok(run.result())
}

/// The preset and engine that draw `options.preset` on a graph of `n` nodes. With `detail: Auto` the energy presets
/// stay on the energy engine below `exact_below` nodes, until their multilevel annealing exists (design section 6.3);
/// the energy engine itself switches to pivot pairs and the pivot start at 1,000 nodes whatever `exact_below` says.
/// From `exact_below` up a graph goes to the force engine with `classic`'s forces, so it lays out in seconds instead of running for
/// minutes. `detail: Full` keeps the energy engine at any size.
pub(crate) fn route(options: &LayoutOptions, n: usize) -> (Preset, EngineKind) {
    let preset = options.preset;
    match preset.engine() {
        EngineKind::Energy
            if options.detail == Detail::Auto && n >= options.exact_below as usize =>
        {
            (Preset::Classic, EngineKind::Multilevel)
        }
        engine => (preset, engine),
    }
}

fn feature_of(kind: EngineKind) -> &'static str {
    match kind {
        EngineKind::Energy => "energy",
        EngineKind::Multilevel => "multilevel",
        EngineKind::Layered | EngineKind::Composite => "layered",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(feature = "layered"))]
    fn a_compiled_out_engine_names_its_feature() {
        let graph = GraphInput::new(2, vec![[0, 1]]);
        let result = layout(&graph, &LayoutOptions::preset(Preset::Tree));
        assert_eq!(
            result,
            Err(LayoutError::EngineNotEnabled {
                layout: "tree",
                feature: "layered"
            })
        );
    }

    #[test]
    fn energy_presets_hand_large_graphs_to_the_force_engine() {
        assert_eq!(
            route(&LayoutOptions::preset(Preset::Kosmeo), 999),
            (Preset::Kosmeo, EngineKind::Energy)
        );
        assert_eq!(
            route(&LayoutOptions::preset(Preset::Kosmeo), 1_000),
            (Preset::Classic, EngineKind::Multilevel)
        );
        assert_eq!(
            route(&LayoutOptions::preset(Preset::Spectral), 9_001),
            (Preset::Classic, EngineKind::Multilevel)
        );
        // The force presets and the planned layouts keep their own engine at any size
        assert_eq!(
            route(&LayoutOptions::preset(Preset::Multilevel), 9_001),
            (Preset::Multilevel, EngineKind::Multilevel)
        );
        assert_eq!(
            route(&LayoutOptions::preset(Preset::Tree), 9_001),
            (Preset::Tree, EngineKind::Layered)
        );
    }

    #[test]
    #[cfg(all(feature = "energy", feature = "multilevel"))]
    fn a_large_graph_on_an_energy_preset_lays_out_quickly() {
        let mut edges = Vec::new();
        for v in 0..1_200_u32 {
            edges.push([v, (v + 1) % 1_200]);
            edges.push([v, (v * 7 + 3) % 1_200]);
        }
        let graph = GraphInput::new(1_200, edges);
        let result = layout(&graph, &LayoutOptions::preset(Preset::Kosmeo)).unwrap();
        assert_eq!(result.positions.len(), 2_400);
    }

    #[test]
    fn bad_input_is_refused_before_any_engine() {
        let graph = GraphInput::new(2, vec![[0, 2]]);
        let result = layout(&graph, &LayoutOptions::default());
        assert_eq!(
            result,
            Err(LayoutError::EdgeOutOfRange {
                edge: 0,
                node: 2,
                node_count: 2
            })
        );
    }

    #[test]
    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    fn every_preset_lays_out_or_says_what_it_still_needs() {
        let graph = GraphInput::new(3, vec![[0, 1], [1, 2]]);
        for &preset in Preset::ALL {
            let options = LayoutOptions {
                steps_per_node: 5,
                ..LayoutOptions::preset(preset)
            };
            match layout(&graph, &options) {
                Ok(result) => assert_eq!(result.positions.len(), 6, "{preset:?}"),
                Err(LayoutError::NotImplemented { layout }) => {
                    assert_eq!(layout, preset.name(), "{preset:?}");
                }
                Err(other) => panic!("{preset:?}: {other}"),
            }
        }
    }
}
