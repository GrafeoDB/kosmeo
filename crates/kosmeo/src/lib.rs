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
//! A layout with no preset named uses `kosmeo`; `classic` is the classic force-directed look. Layouts with a
//! 3D form of their own also answer to a 3D name, an alias for the 2D preset in 3D (`ball` is `circle` with
//! `dimensions: 3`); a caller may use either. The energy presets (`kosmeo`, `tight`, `spectral`, `compact`,
//! `smooth`, `springs`) lay out in exact mode below `exact_below` nodes (1,000 by default); from there up the graph goes to the
//! force engine with `classic`'s forces, so above that size these presets give `classic`'s layout. `focus` and
//! `grouped` stay on the energy engine at every size: it draws them below 1,000 nodes and refuses them from there
//! (`TooLarge`), since `classic` would draw neither rings nor groups.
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

pub use kosmeo_core::options::AUTO_GRAVITY;
pub use kosmeo_core::options::AUTO_UNITS;
pub use kosmeo_core::{
    BudgetUse, Chosen, CircleStart, Detail, DialUse, Dimensions, Engine, EngineKind, Field,
    FocusRings, Goal, GoalUse, Goals, Graph, GraphInput, GravityUse, HiddenType, Hide, Hubs,
    LayoutError, LayoutOptions, LayoutResult, Measures, MissedGoal, Motion, MoveCap, MoveKind,
    Place, Preset, Progress, Result, Shape, Start, Step, Switch, Term, TreeDirection, TreeStyle,
    WorkBudget,
};

/// Starts a layout: checks the input and options, then hands the graph to the preset's engine.
///
/// # Errors
///
/// The input's and options' check errors ([`LayoutError::EdgeOutOfRange`], [`LayoutError::LengthMismatch`],
/// [`LayoutError::DialOutOfRange`], [`LayoutError::OptionOutOfRange`], including a `main_node` past the last node),
/// [`LayoutError::EngineNotEnabled`] when the preset's engine is compiled out, and [`LayoutError::NotImplemented`]
/// for layouts not built yet. `place: "new"` is refused with [`LayoutError::Unsupported`] on a preset not drawn by
/// `classic` in 2D, and with [`LayoutError::OptionOutOfRange`] without `previous`. Edge weights
/// (`GraphInput::edge_weights`) are refused with [`LayoutError::Unsupported`] on a preset not drawn by `classic`; the other
/// force options (`hubs`, `gravity` and the rest) are ignored there. Every refusal
/// happens here: `step` and `result` of a run that started never fail.
///
/// A graph of 0 or 1 node, and on the energy and force engines a graph without edges, is placed here: the run is done
/// before its first step.
pub fn create_layout(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>> {
    input.check()?;
    options.check()?;
    if let Some(node) = options.main_node.filter(|&v| v >= input.node_count) {
        return Err(LayoutError::OptionOutOfRange {
            option: "main_node",
            value: f64::from(node),
            range: "a node index below the node count",
        });
    }
    let (drawn, _) = route(options, input.node_count as usize);
    // Only `classic`'s warm start keeps nodes still and places the rest (with `hide`, on the visible part)
    if options.place == Place::New && drawn != Preset::Classic {
        return Err(LayoutError::Unsupported {
            option: "place",
            layout: options.preset.name_in(options.dimensions),
        });
    }
    // Until track E gives the energy engine weighted stress lengths, only `classic` honours edge weights
    if input.edge_weights.is_some() && drawn != Preset::Classic {
        return Err(LayoutError::Unsupported {
            option: "edge_weights",
            layout: options.preset.name_in(options.dimensions),
        });
    }
    let reason = if drawn == options.preset { "" } else { ROUTED };
    // 2.5D wraps every engine; in 3D the engines still refuse `hide` until the depth bands exist
    let inner = if options.hide != Hide::None && options.dimensions == Dimensions::Two {
        let mut run = hide::create(input, options)?;
        // On a trivial graph every run of the 2.5D mode is placed at create, so its choices can be made here too:
        // the whole graph's layout, the choice of type and the visible part's runs, a handful of `step(0)`s
        if input.node_count < 2 || input.edges.is_empty() {
            for _ in 0..HIDE_STAGES {
                if run.step(0).done {
                    break;
                }
            }
        }
        run
    } else {
        engine(input, options)?
    };
    Ok(Box::new(Drawn {
        inner,
        name: drawn.name_in(options.dimensions),
        engine: engine_of(options, input.node_count),
        place: options.place.name(),
        gravity: (drawn == Preset::Classic).then(|| GravityUse {
            value: options.gravity.unwrap_or(AUTO_GRAVITY),
            auto: options.gravity.is_none(),
        }),
        reason,
        goals: goals_of(options, drawn),
    }))
}

/// The runs of the 2.5D mode at most: the whole graph's layout, the visible part kept still, and two relayouts.
const HIDE_STAGES: usize = 4;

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
    /// Which nodes it placed (`chosen.place`).
    place: &'static str,
    /// The gravity of a `classic` run (`chosen.gravity`).
    gravity: Option<GravityUse>,
    reason: &'static str,
    /// The goals the caller set, by what the drawing layout does with them (`chosen.goals`).
    goals: Goals,
}

impl Engine for Drawn {
    fn step(&mut self, n: u32) -> Step {
        self.inner.step(n)
    }

    fn positions(&self) -> &[f32] {
        self.inner.positions()
    }

    fn progress(&self) -> Progress {
        self.inner.progress()
    }

    fn budget(&self) -> Option<BudgetUse> {
        self.inner.budget()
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
                place: self.place,
                gravity: self.gravity,
                goals: self.goals.clone(),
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
/// stay on the energy engine below `exact_below` nodes, until their multilevel annealing exists (design section 6.3).
/// From `exact_below` up a graph goes to the force engine with `classic`'s forces, so it lays out in seconds instead of running for
/// minutes. `detail: Full` keeps the energy engine at any size, but for `springs`, which it refuses from `exact_below`
/// up (`TooLarge`: its repel term compares every pair). `focus` and `grouped` stay on the energy engine at
/// every size, which refuses them from 1,000 nodes up (`TooLarge`): `classic` would silently draw neither rings nor
/// groups.
pub(crate) fn route(options: &LayoutOptions, n: usize) -> (Preset, EngineKind) {
    let preset = options.preset;
    match preset.engine() {
        EngineKind::Energy if matches!(preset, Preset::Focus | Preset::Grouped) => {
            (preset, EngineKind::Energy)
        }
        EngineKind::Energy
            if options.detail == Detail::Auto && n >= options.exact_below as usize =>
        {
            (Preset::Classic, EngineKind::Multilevel)
        }
        engine => (preset, engine),
    }
}

/// The engine [`create_layout`] runs for `options` on `node_count` nodes, named as the result's `chosen.engine`:
/// `"energy"`, `"multilevel"` or `"layered"`. Known before the run, for a caller that sizes its steps by engine (an
/// iteration on the force engine, an annealing move on the energy engine).
pub fn engine_of(options: &LayoutOptions, node_count: u32) -> &'static str {
    // `islands` is built by the energy crate but steps `classic` 3D runs, so it reports the force engine
    if options.preset == Preset::Grouped && options.dimensions == Dimensions::Three {
        return "multilevel";
    }
    feature_of(route(options, node_count as usize).1)
}

/// What `drawn` (the preset that draws the layout, after routing) does with a goal: a term, or `compactness` for
/// `None`. `project` is the `project` option: the hard projection is what clears overlaps on the force engine.
/// Each claim of `Fixed` is checked against the measures by a test.
fn goal_use(drawn: Preset, dimensions: Dimensions, project: bool, goal: Option<Term>) -> GoalUse {
    use GoalUse::{Fixed, Honoured, Ignored};
    let space = dimensions == Dimensions::Three;
    let fixed = |met: bool| if met { Fixed } else { Ignored };
    let Some(term) = goal else {
        return if drawn.engine() == EngineKind::Energy && !space {
            Honoured
        } else {
            Ignored
        };
    };
    match (drawn.engine(), space) {
        (EngineKind::Energy, false) if matches!(term, Term::Depth | Term::Anchor) => Ignored,
        (EngineKind::Energy, false) => Honoured,
        (EngineKind::Multilevel, _) => match term {
            Term::Node => fixed(project),
            // Captions are pushed clear of nodes but not of edges: an edge through a caption is left
            Term::NodeEdge => fixed(project && !space),
            Term::Length | Term::Repel => Fixed,
            _ => Ignored,
        },
        // The 3D forms: the layered engine's, `orbit` (focus) and `islands` (grouped)
        (_, true) => match term {
            Term::Node | Term::Length => Fixed,
            Term::Sibling => fixed(matches!(
                drawn,
                Preset::Tree | Preset::Radial | Preset::Balloon
            )),
            Term::Centre => fixed(drawn == Preset::Focus),
            _ => Ignored,
        },
        // The layered engine in 2D, `circle` included
        (_, false) => match term {
            Term::Node | Term::Cross => Fixed,
            Term::Length => fixed(drawn != Preset::Circle),
            // Long edges of `layered` and the spokes of `radial` and `balloon` can pass a node or a caption
            Term::NodeEdge | Term::Label => fixed(drawn == Preset::Tree),
            Term::CrossAngle | Term::Angle | Term::Fan => {
                fixed(matches!(drawn, Preset::Radial | Preset::Balloon))
            }
            Term::Sibling | Term::Centre => fixed(matches!(
                drawn,
                Preset::Tree | Preset::Radial | Preset::Balloon
            )),
            _ => Ignored,
        },
    }
}

/// The goals `options` set, by what `drawn` does with them: each term with a dial or weight (`shape` also by the
/// `shape` option), then `compactness`. A goal switched off (its raw weight 0, else its last dial 0) is honoured
/// everywhere.
fn goals_of(options: &LayoutOptions, drawn: Preset) -> Goals {
    let last = |list: &[(Term, f32)], term: Term| {
        list.iter().rev().find(|(t, _)| *t == term).map(|&(_, v)| v)
    };
    let mut goals = Goals::default();
    let mut put = |name: &'static str, status: GoalUse| match status {
        GoalUse::Honoured => goals.honoured.push(name),
        GoalUse::Fixed => goals.fixed.push(name),
        GoalUse::Ignored => goals.ignored.push(name),
    };
    for &term in Term::ALL {
        let set = last(&options.term_weights, term).or_else(|| last(&options.dials, term));
        let shaped = term == Term::Shape && options.shape != Shape::default();
        if set.is_none() && !shaped {
            continue;
        }
        let status = if set == Some(0.0) {
            GoalUse::Honoured
        } else {
            goal_use(drawn, options.dimensions, options.project, Some(term))
        };
        put(term.name(), status);
    }
    if options.compactness.is_some() {
        put(
            "compactness",
            goal_use(drawn, options.dimensions, options.project, None),
        );
    }
    goals
}

/// The goals of `preset` in `dimensions`, every term then `compactness`, as the preset draws below `exact_below`
/// nodes with the default options: its own value (an energy preset's weight and compactness) and what it does with
/// each. The source of `chosen.goals` and of the docs' goals table.
///
/// # Errors
///
/// [`LayoutError::Unsupported`] for a preset that refuses these dimensions, as [`create_layout`] does.
pub fn preset_dials(preset: Preset, dimensions: Dimensions) -> Result<Vec<DialUse>> {
    let space = dimensions == Dimensions::Three;
    if space
        && preset.engine() == EngineKind::Energy
        && !matches!(preset, Preset::Focus | Preset::Grouped)
    {
        return Err(LayoutError::Unsupported {
            option: "dimensions",
            layout: preset.name(),
        });
    }
    let project = LayoutOptions::default().project;
    let values = own_values(preset, space);
    let goals = Term::ALL.iter().map(|&term| Some(term)).chain([None]);
    Ok(goals
        .enumerate()
        .map(|(i, goal)| DialUse {
            goal: goal.map_or("compactness", Term::name),
            value: values.as_ref().map(|v| v[i]),
            status: goal_use(preset, dimensions, project, goal),
        })
        .collect())
}

/// An energy preset's weights in [`Term::ALL`] order, then its compactness; `None` for the other layouts and in 3D.
#[cfg(feature = "energy")]
fn own_values(preset: Preset, space: bool) -> Option<Vec<f64>> {
    if space || preset.engine() != EngineKind::Energy {
        return None;
    }
    let settings = kosmeo_energy::presets::settings(preset).ok()?;
    let weights = kosmeo_energy::weights::Weights::default()
        .dials(&settings.dials)
        .raw(&settings.weights);
    let compactness = f64::from(settings.compactness);
    Some(
        Term::ALL
            .iter()
            .map(|&t| weights.get(t))
            .chain([compactness])
            .collect(),
    )
}

#[cfg(not(feature = "energy"))]
fn own_values(_: Preset, _: bool) -> Option<Vec<f64>> {
    None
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
        assert_eq!(
            route(&LayoutOptions::preset(Preset::Springs), 999),
            (Preset::Springs, EngineKind::Energy)
        );
        assert_eq!(
            route(&LayoutOptions::preset(Preset::Springs), 1_000),
            (Preset::Classic, EngineKind::Multilevel)
        );
        // The force and layered presets, focus and grouped keep their own engine at any size
        assert_eq!(
            route(&LayoutOptions::preset(Preset::Multilevel), 9_001),
            (Preset::Multilevel, EngineKind::Multilevel)
        );
        assert_eq!(
            route(&LayoutOptions::preset(Preset::Tree), 9_001),
            (Preset::Tree, EngineKind::Layered)
        );
        for preset in [Preset::Focus, Preset::Grouped] {
            assert_eq!(
                route(&LayoutOptions::preset(preset), 9_001),
                (preset, EngineKind::Energy)
            );
        }
    }

    #[test]
    #[cfg(feature = "energy")]
    fn springs_with_detail_full_is_refused_from_exact_below_up() {
        let options = LayoutOptions {
            detail: Detail::Full,
            ..LayoutOptions::preset(Preset::Springs)
        };
        assert_eq!(
            create_layout(&GraphInput::new(1_000, Vec::new()), &options).err(),
            Some(LayoutError::TooLarge {
                layout: "springs",
                node_count: 1_000,
                limit: 999,
            })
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
    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    fn engine_of_names_the_engine_the_result_reports() {
        let ring = |n: u32| GraphInput::new(n, (0..n).map(|v| [v, (v + 1) % n]).collect());
        for (preset, n, engine) in [
            (Preset::Kosmeo, 30, "energy"),
            (Preset::Kosmeo, 1_000, "multilevel"),
            (Preset::Springs, 30, "energy"),
            (Preset::Springs, 1_000, "multilevel"),
            (Preset::Classic, 30, "multilevel"),
            (Preset::Multilevel, 30, "multilevel"),
            (Preset::Tree, 30, "layered"),
            (Preset::Circle, 30, "layered"),
        ] {
            let options = LayoutOptions {
                steps_per_node: 5,
                ..LayoutOptions::preset(preset)
            };
            assert_eq!(engine_of(&options, n), engine, "{preset:?} on {n}");
            let result = layout(&ring(n), &options).unwrap();
            assert_eq!(result.chosen.engine, engine, "{preset:?} on {n}");
        }
    }

    #[test]
    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    fn place_new_is_classic_in_the_plane_only_and_reported_in_chosen() {
        let ring = GraphInput::new(12, (0..12).map(|v| [v, (v + 1) % 12]).collect());
        let mut previous: Vec<f32> = (0..20).map(|x| x as f32 * 10.0).collect();
        previous.extend([f32::NAN; 4]);
        let new = |preset| LayoutOptions {
            previous: Some(previous.clone()),
            place: Place::New,
            steps_per_node: 5,
            ..LayoutOptions::preset(preset)
        };
        for preset in [
            Preset::Tree,
            Preset::Kosmeo,
            Preset::Circle,
            Preset::Multilevel,
        ] {
            assert_eq!(
                create_layout(&ring, &new(preset)).err(),
                Some(LayoutError::Unsupported {
                    option: "place",
                    layout: preset.name()
                }),
                "{preset:?}"
            );
        }
        let hidden = LayoutOptions {
            hide: Hide::Auto,
            ..new(Preset::Tree)
        };
        assert!(matches!(
            create_layout(&ring, &hidden).err(),
            Some(LayoutError::Unsupported {
                option: "place",
                ..
            })
        ));
        assert_eq!(
            "every".parse::<Place>(),
            Err(LayoutError::UnknownName {
                option: "place",
                name: "every".into()
            })
        );
        assert_eq!(
            layout(&ring, &new(Preset::Classic)).unwrap().chosen.place,
            "new"
        );
        // `all` is the default, and what every other run reports
        let plain = LayoutOptions::preset(Preset::Classic);
        assert_eq!(plain.place, Place::All);
        let all = layout(&ring, &plain).unwrap();
        assert_eq!(all.chosen.place, "all");
        assert_eq!(
            layout(&ring, &LayoutOptions::preset(Preset::Tree))
                .unwrap()
                .chosen
                .place,
            "all"
        );
    }

    #[test]
    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    fn edge_weights_are_classics_and_gravity_is_reported_by_classic_only() {
        let ring = |n: u32| GraphInput {
            edge_weights: Some(vec![2.0; n as usize]),
            ..GraphInput::new(n, (0..n).map(|v| [v, (v + 1) % n]).collect())
        };
        let quick = |preset| LayoutOptions {
            steps_per_node: 5,
            ..LayoutOptions::preset(preset)
        };
        for preset in [Preset::Kosmeo, Preset::Tree, Preset::Multilevel] {
            assert_eq!(
                create_layout(&ring(30), &quick(preset)).err(),
                Some(LayoutError::Unsupported {
                    option: "edge_weights",
                    layout: preset.name()
                }),
                "{preset:?}"
            );
        }
        // From `exact_below` nodes the energy presets are drawn by classic, which takes the weights
        let routed = layout(&ring(1_000), &quick(Preset::Kosmeo)).unwrap();
        assert_eq!(
            routed.chosen.gravity,
            Some(GravityUse {
                value: AUTO_GRAVITY,
                auto: true
            })
        );
        let pinned = LayoutOptions {
            gravity: Some(0.2),
            ..quick(Preset::Classic)
        };
        assert_eq!(
            layout(&ring(30), &pinned).unwrap().chosen.gravity,
            Some(GravityUse {
                value: 0.2,
                auto: false
            })
        );
        let tree = GraphInput::new(4, vec![[0, 1], [1, 2], [1, 3]]);
        assert_eq!(
            layout(&tree, &quick(Preset::Tree)).unwrap().chosen.gravity,
            None
        );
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
    fn every_preset_lays_out() {
        let graph = GraphInput::new(3, vec![[0, 1], [1, 2]]);
        for &preset in Preset::ALL {
            let options = LayoutOptions {
                steps_per_node: 5,
                ..LayoutOptions::preset(preset)
            };
            match layout(&graph, &options) {
                Ok(result) => assert_eq!(result.positions.len(), 6, "{preset:?}"),
                Err(error) => panic!("{preset:?}: {error}"),
            }
        }
    }

    #[test]
    fn chosen_goals_report_what_the_drawing_layout_does_with_them() {
        let n = 30;
        let ring = GraphInput::new(n, (0..n).map(|v| [v, (v + 1) % n]).collect());
        let goals = |options: LayoutOptions| layout(&ring, &options).unwrap().chosen.goals;
        let set = |preset| LayoutOptions {
            dials: vec![(Term::Cross, 0.8), (Term::Node, 0.7), (Term::Stress, 0.0)],
            compactness: Some(0.6),
            steps_per_node: 5,
            ..LayoutOptions::preset(preset)
        };
        // Below exact_below the energy engine applies every one
        let energy = goals(set(Preset::Kosmeo));
        assert_eq!(energy.honoured, ["stress", "node", "cross", "compactness"]);
        assert!(energy.fixed.is_empty() && energy.ignored.is_empty());
        // Routed to `classic`, the same options: the projection clears overlaps, crossings go unapplied, and the
        // switched-off stress counts as honoured
        let routed = goals(LayoutOptions {
            exact_below: 10,
            ..set(Preset::Kosmeo)
        });
        assert_eq!(routed.honoured, ["stress"]);
        assert_eq!(routed.fixed, ["node"]);
        assert_eq!(routed.ignored, ["cross", "compactness"]);
        // A raw weight wins over the dial, and `shape` counts when the option is set
        let tree = goals(LayoutOptions {
            term_weights: vec![(Term::Stress, 2.0)],
            shape: Shape::Circle,
            ..set(Preset::Tree)
        });
        assert_eq!(tree.fixed, ["node", "cross"]);
        assert_eq!(tree.ignored, ["stress", "shape", "compactness"]);
        assert_eq!(goals(LayoutOptions::preset(Preset::Tree)), Goals::default());
    }

    /// Every layout and its 3D form, with the graph it is made for: a tree, a DAG or a ring with chords, each node
    /// with a caption.
    fn every_layout() -> Vec<(Preset, Dimensions, GraphInput)> {
        let n = 40_u32;
        let tree: Vec<[u32; 2]> = (1..n).map(|v| [(v - 1) / 3, v]).collect();
        let dag: Vec<[u32; 2]> = (0..n - 1)
            .flat_map(|v| [[v, v + 1], [v, (v + 4).min(n - 1)]])
            .filter(|[a, b]| a != b)
            .collect();
        let chords: Vec<[u32; 2]> = (0..n)
            .map(|v| [v, (v + 1) % n])
            .chain((0..n).step_by(4).map(|v| [v, (v + 9) % n]))
            .collect();
        let captioned = |edges: &Vec<[u32; 2]>| GraphInput {
            caption: Some(vec![[1.5, 0.4]; n as usize]),
            ..GraphInput::new(n, edges.clone())
        };
        let mut out = Vec::new();
        for dimensions in [Dimensions::Two, Dimensions::Three] {
            for &preset in Preset::ALL {
                if preset_dials(preset, dimensions).is_err() {
                    continue;
                }
                let edges = match preset {
                    Preset::Tree | Preset::Radial | Preset::Balloon => &tree,
                    Preset::Layered => &dag,
                    _ => &chords,
                };
                out.push((preset, dimensions, captioned(edges)));
            }
        }
        out
    }

    #[test]
    fn a_fixed_goal_is_met_where_it_can_be_measured() {
        let mut unmet = Vec::new();
        for (preset, dimensions, input) in every_layout() {
            let options = LayoutOptions {
                dimensions,
                measures: Some(true),
                steps_per_node: 5,
                ..LayoutOptions::preset(preset)
            };
            let m = layout(&input, &options).unwrap().measures;
            let tree = matches!(preset, Preset::Tree | Preset::Radial | Preset::Balloon);
            for dial in preset_dials(preset, dimensions).unwrap() {
                if dial.status != GoalUse::Fixed {
                    continue;
                }
                // Crossings are only zero on trees; elsewhere the layout lowers them and the measure can't say more
                let left = match dial.goal {
                    "node" => m.node_overlaps,
                    "node_edge" => m.node_edge,
                    "label" => m.caption,
                    "cross" if tree && dimensions == Dimensions::Two => m.crossings,
                    _ => 0,
                };
                if left > 0 {
                    unmet.push(format!(
                        "{} {dimensions:?}: {} {left}",
                        preset.name(),
                        dial.goal
                    ));
                }
            }
        }
        assert!(unmet.is_empty(), "fixed but measured unmet: {unmet:?}");
    }

    #[test]
    fn only_energy_presets_have_their_own_values() {
        let kosmeo = preset_dials(Preset::Kosmeo, Dimensions::Two).unwrap();
        assert_eq!(kosmeo.len(), Term::ALL.len() + 1);
        assert_eq!(kosmeo.last().unwrap().goal, "compactness");
        assert!(kosmeo.iter().all(|d| d.value.is_some()));
        let tree = preset_dials(Preset::Tree, Dimensions::Two).unwrap();
        assert!(tree.iter().all(|d| d.value.is_none()));
        assert!(matches!(
            preset_dials(Preset::Kosmeo, Dimensions::Three),
            Err(LayoutError::Unsupported {
                option: "dimensions",
                ..
            })
        ));
    }

    /// The goals table of `docs/api.md`, built from [`preset_dials`]: a column per set of layouts that treat every
    /// goal alike.
    fn goals_table() -> String {
        let mut columns: Vec<(Vec<String>, Vec<GoalUse>)> = Vec::new();
        for dimensions in [Dimensions::Two, Dimensions::Three] {
            for &preset in Preset::ALL {
                let Ok(dials) = preset_dials(preset, dimensions) else {
                    continue;
                };
                let statuses: Vec<GoalUse> = dials.iter().map(|d| d.status).collect();
                let name = match dimensions {
                    Dimensions::Two => preset.name().to_owned(),
                    Dimensions::Three => preset
                        .name_3d()
                        .map_or_else(|| format!("{} 3D", preset.name()), str::to_owned),
                };
                match columns.iter_mut().find(|(_, s)| *s == statuses) {
                    Some((names, _)) => names.push(name),
                    None => columns.push((vec![name], statuses)),
                }
            }
        }
        use std::fmt::Write as _;
        let goals = preset_dials(Preset::Kosmeo, Dimensions::Two).unwrap();
        let header: Vec<String> = columns
            .iter()
            .map(|(names, _)| {
                names
                    .iter()
                    .map(|n| format!("`{n}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .collect();
        let mut table = format!(
            "| Goal | {} |\n|{}\n",
            header.join(" | "),
            " --- |".repeat(header.len() + 1)
        );
        for (i, goal) in goals.iter().enumerate() {
            let cells: Vec<&str> = columns
                .iter()
                .map(|(_, s)| match s[i] {
                    GoalUse::Ignored => "-",
                    used => used.name(),
                })
                .collect();
            writeln!(table, "| `{}` | {} |", goal.goal, cells.join(" | "))
                .expect("a String takes any text");
        }
        table
    }

    #[test]
    fn the_docs_goals_table_is_preset_dials() {
        let docs = include_str!("../../../docs/api.md").replace("\r\n", "\n");
        let table = goals_table();
        assert!(
            docs.contains(&table),
            "docs/api.md's goals table differs from preset_dials; the table is:\n{table}"
        );
    }
}
