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
//! `dimensions: 3`); a caller may use either. The energy presets (`kosmeo`, `stress`,
//! `springs`) lay out in exact mode below `exact_below` nodes (1,000 by default); from there up the graph goes to the
//! force engine with `classic`'s forces, so above that size these presets give `classic`'s layout. `focus` and
//! `grouped` stay with the energy crate at every size: it anneals them below 1,000 nodes and builds them from there as
//! their 3D forms are, since `classic` would draw neither rings nor groups.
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

#[cfg(all(feature = "energy", feature = "multilevel"))]
mod coarse;
mod hide;

pub use kosmeo_core::engine::{DescentJob, Job, LevelJob, LevelRun, LevelState};
pub use kosmeo_core::options::AUTO_UNITS;
pub use kosmeo_core::options::{
    AUTO_GRAVITY, AUTO_GRAVITY_3D, COARSE_GRAVITY, COARSE_GRAVITY_3D, TUNING, Tuning,
};
pub use kosmeo_core::{
    BudgetUse, Chosen, CircleStart, Detail, Device, DialUse, Dimensions, Engine, EngineKind, Field,
    FocusRings, Goal, GoalUse, Goals, Graph, GraphInput, GravityUse, HiddenType, Hide, Hubs,
    Layering, LayoutError, LayoutOptions, LayoutResult, Measures, MissedGoal, Motion, MoveCap,
    MoveKind, Place, Preset, Progress, Result, Shape, Start, Step, Switch, Term, TreeDirection,
    TreeStyle, WorkBudget,
};

/// The most nodes a layout takes on a 32-bit target, which is what WebAssembly is: with 4 edges per node, `classic` on
/// this many nodes grows to nearly all of the 4 GiB it can address.
#[cfg(target_pointer_width = "32")]
pub const NODE_LIMIT: u32 = 3_000_000;
/// The most nodes a layout takes on a 64-bit target: at the same rate, over 140 GB of memory for `classic`.
#[cfg(not(target_pointer_width = "32"))]
pub const NODE_LIMIT: u32 = 100_000_000;

/// Starts a layout: checks the input and options, then hands the graph to the preset's engine.
///
/// # Errors
///
/// The input's and options' check errors ([`LayoutError::EdgeOutOfRange`], [`LayoutError::LengthMismatch`],
/// [`LayoutError::DialOutOfRange`], [`LayoutError::OptionOutOfRange`], including a `main_node` past the last node),
/// [`LayoutError::EngineNotEnabled`] when the preset's engine is compiled out, and [`LayoutError::NotImplemented`]
/// for layouts not built yet. [`LayoutError::TooLarge`] past [`NODE_LIMIT`] nodes, or past the energy engine's own
/// lower limits. `place: "new"` is refused with [`LayoutError::Unsupported`] on a preset not drawn by
/// `classic` in 2D, and with [`LayoutError::OptionOutOfRange`] without `previous`. Edge weights
/// (`GraphInput::edge_weights`) are refused with [`LayoutError::Unsupported`] on a preset not drawn by `classic`, and edge
/// lengths (`GraphInput::edge_lengths`) on one not drawn by `stress`, `kosmeo` or `springs`; the other
/// force options (`hubs`, `gravity` and the rest) are ignored there. [`Device::Gpu`] is always refused with
/// [`LayoutError::Unsupported`]: a host with a GPU runs the levels [`gives_levels`] tells of. Every refusal
/// happens here: `step` and `result` of a run that started never fail.
///
/// A graph of 0 or 1 node, and on the energy and force engines a graph without edges, is placed here: the run is done
/// before its first step.
pub fn create_layout(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>> {
    create_drawn(input, options).map(|run| Box::new(run) as Box<dyn Engine>)
}

/// [`create_layout`] before boxing, so `hide` can read what drew its visible part.
fn create_drawn(input: &GraphInput, options: &LayoutOptions) -> Result<Drawn> {
    input.check()?;
    options.check()?;
    let layout = options.preset.name_in(options.dimensions);
    if let Some(node) = options.main_node.filter(|&v| v >= input.node_count) {
        return Err(LayoutError::OptionOutOfRange {
            option: "main_node",
            value: f64::from(node),
            range: "a node index below the node count",
        });
    }
    // A GPU is reached through `Engine::take_level`, by a host that has one
    if options.device == Device::Gpu {
        return Err(LayoutError::Unsupported {
            option: "device",
            layout,
        });
    }
    // 2.5D lays its hidden layer with forces under the visible part: the presets that place by structure refuse it
    // (Steven, 2026-12-09)
    if options.hide != Hide::None
        && matches!(
            options.preset,
            Preset::Grouped
                | Preset::Radial
                | Preset::Focus
                | Preset::Tree
                | Preset::Balloon
                | Preset::Layered
                | Preset::Circle
        )
    {
        return Err(LayoutError::Unsupported {
            option: "hide",
            layout,
        });
    }
    // Without edges the push as drawn can tangle nothing, so it runs unasked: the captions stay apart as they do without
    // a frame
    let pushed;
    let options = if input.edges.is_empty() && options.frame.is_some() && options.push_cap.is_none()
    {
        pushed = LayoutOptions {
            push_cap: Some(f32::INFINITY),
            ..options.clone()
        };
        &pushed
    } else {
        options
    };
    let n = input.node_count as usize;
    let (drawn, kind) = routed(input, options);
    // Before anything is reserved per node. The energy engine refuses on its own, lower limits, but `hide` reads the
    // whole graph first
    if input.node_count > NODE_LIMIT && (kind != EngineKind::Energy || options.hide != Hide::None) {
        return Err(LayoutError::TooLarge {
            layout,
            node_count: input.node_count,
            limit: NODE_LIMIT,
        });
    }
    // Only `classic`'s warm start keeps nodes still and places the rest (with `hide`, on the visible part)
    if options.place == Place::New && drawn != Preset::Classic {
        return Err(LayoutError::Unsupported {
            option: "place",
            layout,
        });
    }
    // restarts compares the energy engine's own energy: annealing only (2D or 3D), without hide
    let annealed = kind == EngineKind::Energy
        && options.hide == Hide::None
        && !(matches!(drawn, Preset::Focus | Preset::Grouped) && built(options, n));
    if options.restarts > 1 && !annealed {
        return Err(LayoutError::Unsupported {
            option: "restarts",
            layout: drawn.name_in(options.dimensions),
        });
    }
    // Until track E gives the energy engine weighted stress lengths, only `classic` honours edge weights
    if input.edge_weights.is_some() && drawn != Preset::Classic {
        return Err(LayoutError::Unsupported {
            option: "edge_weights",
            layout,
        });
    }
    if input.edge_lengths.is_some()
        && !matches!(drawn, Preset::Stress | Preset::Kosmeo | Preset::Springs)
    {
        return Err(LayoutError::Unsupported {
            option: "edge_lengths",
            layout: drawn.name_in(options.dimensions),
        });
    }
    let coarse = (drawn, kind) == (Preset::Kosmeo, EngineKind::Multilevel);
    let (drawn, mut reason) = if drawn == options.preset {
        // The coarse path's size reached with an option it has no place for keeps the exact engine, and says so
        let kept = coarse_size(options, n) && !coarse;
        (drawn, if kept { KEPT_EXACT } else { "" })
    } else if options.preset == Preset::Kosmeo
        && options.detail == Detail::Fast
        && n > options.tuning.coarse_target as usize
    {
        (drawn, FAST_COARSE)
    } else {
        (drawn, ROUTED)
    };
    // The hidden-type mode wraps every engine, in 2D (2.5D) and in 3D
    let mut visible = None;
    let inner = if options.hide != Hide::None {
        let (mut run, shown) = hide::create(input, options)?;
        visible = shown;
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
    } else if coarse {
        let (run, why) = coarse_engine(input, options)?;
        reason = why;
        run
    } else {
        engine(input, options)?
    };
    // What draws the coarse path's result is `classic`'s forces: its goals are classic's, its gravity the coarse path's
    let forces = if coarse { Preset::Classic } else { drawn };
    let auto_gravity = if coarse {
        kosmeo_core::options::coarse_gravity(options.dimensions)
    } else {
        kosmeo_core::options::auto_gravity(options.dimensions)
    };
    let mut run = Drawn {
        inner,
        name: drawn.name_in(options.dimensions),
        engine: engine_for(input, options),
        place: options.place.name(),
        gravity: (forces == Preset::Classic).then(|| GravityUse {
            value: options.gravity.unwrap_or(auto_gravity),
            auto: options.gravity.is_none(),
        }),
        reason,
        goals: goals_of(options, forces, input),
        drag: drags(options, input.node_count),
    };
    // With `hide`, what drew the visible part (the coarse path, or `classic` past its gates) is what drew the layout
    if let Some(shown) = visible {
        run.name = shown.name;
        run.engine = shown.engine;
        run.gravity = shown.gravity;
        run.reason = shown.reason;
        run.goals = shown.goals;
        run.drag = shown.drag;
    }
    Ok(run)
}

/// What a [`Drawn`] run reports about the layout that drew it.
pub(crate) struct Shown {
    name: &'static str,
    engine: &'static str,
    gravity: Option<GravityUse>,
    reason: &'static str,
    goals: Goals,
    drag: bool,
}

/// Whether a run of `options` on `n` nodes takes [`Engine::drag`]: `classic` in 2D, an energy preset drawn by it
/// included, with or without `hide`.
pub fn drags(options: &LayoutOptions, n: u32) -> bool {
    route(options, n as usize).0 == Preset::Classic && options.dimensions == Dimensions::Two
}

/// Whether a run of `options` on `n` nodes hands out work ([`Engine::take_level`]), so a GPU can run it: the levels of
/// `classic`, `multilevel` and `kosmeo`'s coarse path, and from `exact_below` nodes the descent of `stress` without
/// `restarts`, in 2D and 3D, without `hide` and from no previous positions. Of a graph
/// placed at create (under 2 nodes, or without edges) the run is done and has none left to hand out.
pub fn gives_levels(options: &LayoutOptions, n: u32) -> bool {
    let force = matches!(
        route(options, n as usize).0,
        Preset::Classic | Preset::Multilevel
    );
    let descent = options.preset == Preset::Stress
        && options.restarts <= 1
        && n >= options.exact_below
        && route(options, n as usize).0 == Preset::Stress;
    (force || descent || coarse_fits(options, n as usize))
        && options.hide == Hide::None
        && options.previous.is_none()
}

/// The steps a trivial graph's 2.5D run takes at most to say done at create.
const HIDE_STAGES: usize = 4;

/// `kosmeo` laid out on a coarse graph and refined by `classic`'s forces.
#[cfg(all(feature = "energy", feature = "multilevel"))]
pub(crate) const COARSE: &str = "laid out on a coarse graph by the energy engine, then refined by classic's forces (detail: auto, above tuning.coarseTarget nodes)";
/// `kosmeo` laid out on a coarse graph by `classic`'s forces, as it is dense or stalled above the target (or at once).
#[cfg(all(feature = "energy", feature = "multilevel"))]
pub(crate) const DENSE_COARSE: &str = "laid out on a coarse graph by classic's forces, as it is dense or stalled, then refined by them (detail: auto, above tuning.coarseTarget nodes)";
/// The coarse path's size, with an option it has no place for.
pub(crate) const KEPT_EXACT: &str = "the exact energy engine: a given start, previous positions, pins, restarts, a frame or edge lengths have no place in the coarse path";

/// Whether `kosmeo` on `n` nodes is past the coarse path's size: under `detail: "auto"` only (Steven, 2026-12-10: no
/// hidden engine switches), above `tuning.coarse_target` or `exact_below`, whichever is lower.
fn coarse_size(options: &LayoutOptions, n: usize) -> bool {
    cfg!(all(feature = "energy", feature = "multilevel"))
        && options.preset == Preset::Kosmeo
        && options.detail == Detail::Auto
        && n > options.exact_below.min(options.tuning.coarse_target) as usize
}

/// Whether a run of `options` on `n` nodes takes the coarse path: its size, and no option it has no place for (those
/// keep the exact engine, Steven 2026-12-10).
fn coarse_fits(options: &LayoutOptions, n: usize) -> bool {
    coarse_size(options, n)
        && options.start == Start::Preset
        && options.previous.is_none()
        && options.pinned.is_none()
        && options.restarts <= 1
        && options.frame.is_none()
        && classic_takes(options)
}

#[cfg(all(feature = "energy", feature = "multilevel"))]
fn classic_takes(options: &LayoutOptions) -> bool {
    kosmeo_multilevel::coarse_refusal(options).is_none()
}

#[cfg(not(all(feature = "energy", feature = "multilevel")))]
fn classic_takes(_: &LayoutOptions) -> bool {
    false
}

#[cfg(all(feature = "energy", feature = "multilevel"))]
fn coarse_engine(
    input: &GraphInput,
    options: &LayoutOptions,
) -> Result<(Box<dyn Engine>, &'static str)> {
    coarse::create(input, options)
}

#[cfg(not(all(feature = "energy", feature = "multilevel")))]
fn coarse_engine(_: &GraphInput, _: &LayoutOptions) -> Result<(Box<dyn Engine>, &'static str)> {
    unreachable!("the coarse path needs the energy and multilevel engines")
}

/// Why an energy preset was drawn as `classic`. The threshold is `LayoutOptions::exact_below`, not a fixed
/// number; interpolating the value would change `LayoutResult::drawn_reason` from `&'static str` to `String`.
const ROUTED: &str =
    "the energy presets lay out with classic's forces from exact_below nodes (1,000 unless set)";
/// Why `detail: "fast"` drew `kosmeo` as `classic`: from the coarse path's size, so `fast` is never slower than `auto`.
pub(crate) const FAST_COARSE: &str = "detail: fast lays out kosmeo with classic's forces from tuning.coarse_target nodes (300 unless set)";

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
    /// Whether it drags (`chosen.drag`).
    drag: bool,
}

impl Drawn {
    fn shown(&self) -> Shown {
        Shown {
            name: self.name,
            engine: self.engine,
            gravity: self.gravity,
            reason: self.reason,
            goals: self.goals.clone(),
            drag: self.drag,
        }
    }

    /// A drag's refusal, naming the layout, where it doesn't drag.
    fn refused(&self) -> Result<()> {
        if self.drag {
            return Ok(());
        }
        Err(LayoutError::Unsupported {
            option: "drag",
            layout: self.name,
        })
    }
}

impl Engine for Drawn {
    fn step(&mut self, n: u32) -> Step {
        self.inner.step(n)
    }

    fn to_end(&mut self) {
        self.inner.to_end();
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

    fn finish(&mut self) {
        self.inner.finish();
    }

    // Only a run that reports `drag` reaches its engine, which drags
    fn drag(&mut self, node: u32, x: f32, y: f32) -> Result<()> {
        self.refused()?;
        self.inner.drag(node, x, y)
    }

    fn release(&mut self, node: u32, unpin: bool) -> Result<()> {
        self.refused()?;
        self.inner.release(node, unpin)
    }

    fn take_level(&mut self, at_least: u32) -> Option<Job> {
        self.inner.take_level(at_least)
    }

    fn level_frame(&mut self, positions: &[i32], costs: &[u64]) {
        self.inner.level_frame(positions, costs);
    }

    fn give_level(&mut self, run: &LevelRun) -> bool {
        self.inner.give_level(run)
    }

    fn energy(&self) -> Option<f64> {
        self.inner.energy()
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
                drag: self.drag,
                ..inner.chosen.clone()
            },
            ..inner
        }
    }
}

/// The routed preset's engine on `input`.
pub(crate) fn engine(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>> {
    let layout = options.preset.name();
    let routed = routed(input, options);
    match routed.1 {
        #[cfg(feature = "energy")]
        EngineKind::Energy => kosmeo_energy::create(input, options),
        // The coarse path, as the hidden-type mode's parts reach it
        EngineKind::Multilevel if routed.0 == Preset::Kosmeo => {
            coarse_engine(input, options).map(|(run, _)| run)
        }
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

/// Lays out a graph to the end: [`create_layout`], then [`Engine::to_end`].
///
/// # Errors
///
/// As [`create_layout`].
pub fn layout(input: &GraphInput, options: &LayoutOptions) -> Result<LayoutResult> {
    let mut run = create_layout(input, options)?;
    run.to_end();
    Ok(run.result())
}

/// The preset and engine that draw `options.preset` on a graph of `n` nodes. With `detail: Auto` the energy presets
/// stay on the energy engine at every size, but for `springs`, which goes to the force engine with `classic`'s forces
/// from the lower of `exact_below` and 5,000 nodes, where the energy engine's exact mode ends (its repel term compares
/// every pair). `detail: Full` keeps `springs` too, which then refuses (`TooLarge`). `detail: Fast` sends the energy
/// presets to the force engine from there, so a
/// large graph lays out in seconds instead of minutes, with more crossings. `focus` and `grouped` stay with the energy
/// crate at every size, which builds them from 1,000 nodes up: `classic` would silently draw neither rings nor groups.
pub(crate) fn route(options: &LayoutOptions, n: usize) -> (Preset, EngineKind) {
    let preset = options.preset;
    let large = n >= options.exact_below.min(options.tuning.exact_cap) as usize;
    match preset.engine() {
        EngineKind::Energy if matches!(preset, Preset::Focus | Preset::Grouped) => {
            (preset, EngineKind::Energy)
        }
        EngineKind::Energy if coarse_fits(options, n) => (preset, EngineKind::Multilevel),
        // `fast` is never slower than `auto`: `kosmeo` draws as `classic` from the coarse path's size too
        EngineKind::Energy
            if preset == Preset::Kosmeo
                && options.detail == Detail::Fast
                && n > options.tuning.coarse_target as usize =>
        {
            (Preset::Classic, EngineKind::Multilevel)
        }
        EngineKind::Energy
            if large
                && (options.detail == Detail::Fast
                    || (options.detail == Detail::Auto && preset == Preset::Springs)) =>
        {
            (Preset::Classic, EngineKind::Multilevel)
        }
        engine => (preset, engine),
    }
}

/// [`route`] on `input`: with edge lengths `kosmeo` keeps the exact engine at every size, for the forces that refine its
/// coarse path have no lengths.
fn routed(input: &GraphInput, options: &LayoutOptions) -> (Preset, EngineKind) {
    match route(options, input.node_count as usize) {
        (Preset::Kosmeo, _) if input.edge_lengths.is_some() => (Preset::Kosmeo, EngineKind::Energy),
        routed => routed,
    }
}

/// [`engine_of`] on `input`, whose edge lengths keep `kosmeo` on the energy engine at every size.
pub fn engine_for(input: &GraphInput, options: &LayoutOptions) -> &'static str {
    if routed(input, options).1 == EngineKind::Energy && options.preset == Preset::Kosmeo {
        return EngineKind::Energy.name();
    }
    engine_of(options, input.node_count)
}

/// The engine [`create_layout`] runs for `options` on `node_count` nodes without edge lengths, named as the result's `chosen.engine`:
/// `"energy"`, `"force"` or `"layered"`. Known before the run, for a caller that sizes its steps by engine (an
/// iteration on the force engine, an annealing move on the energy engine).
pub fn engine_of(options: &LayoutOptions, node_count: u32) -> &'static str {
    // `islands` (grouped in 3D, and in 2D from 1,000 nodes) is built by the energy crate but steps `classic` runs, so
    // it reports the force engine
    if options.preset == Preset::Grouped && built(options, node_count as usize) {
        return EngineKind::Multilevel.name();
    }
    route(options, node_count as usize).1.name()
}

/// What `drawn` (the preset that draws the layout, after routing) does with a goal: a term, or `compactness` for
/// `None`. `project` is the `project` option: the hard projection is what clears overlaps on the force engine.
/// `forest` is whether the input has no cycle. Each claim of `Fixed` is checked against the measures by a test.
fn goal_use(
    drawn: Preset,
    dimensions: Dimensions,
    project: bool,
    forest: bool,
    goal: Option<Term>,
) -> GoalUse {
    use GoalUse::{Fixed, Honoured, Ignored};
    let space = dimensions == Dimensions::Three;
    let fixed = |met: bool| if met { Fixed } else { Ignored };
    let Some(term) = goal else {
        // `compactness`: the energy's size target, the force engine's room cap, the layered engine's L
        return match drawn.engine() {
            EngineKind::Energy if !space || !matches!(drawn, Preset::Focus | Preset::Grouped) => {
                Honoured
            }
            EngineKind::Multilevel if project => Honoured,
            EngineKind::Layered | EngineKind::Composite => Honoured,
            _ => Ignored,
        };
    };
    match (drawn.engine(), space) {
        (EngineKind::Energy, false) if matches!(term, Term::Depth | Term::Anchor) => Ignored,
        (EngineKind::Energy, false) => Honoured,
        // `kosmeo`, `stress` and `springs` in 3D anneal the terms that have a 3D form (shape as the ball term)
        (EngineKind::Energy, true) if !matches!(drawn, Preset::Focus | Preset::Grouped) => {
            match term {
                Term::Shape
                | Term::Length
                | Term::Centre
                | Term::Sibling
                | Term::Stress
                | Term::Node
                | Term::NodeEdge
                | Term::EdgeEdge
                | Term::Repel => Honoured,
                _ => Ignored,
            }
        }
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
            // The `cross` dial scales `layered`'s sweeps: fewer crossings on most graphs, not on every one
            Term::Cross if drawn == Preset::Layered => Honoured,
            // A forest's own edges never cross; any other edge is drawn across the tree
            Term::Cross => {
                fixed(forest && matches!(drawn, Preset::Tree | Preset::Radial | Preset::Balloon))
            }
            Term::Node => Fixed,
            Term::Length => fixed(drawn != Preset::Circle),
            // A wide fan's shallow edge can pass the next node in its child's row; the long edges of `layered` and
            // the spokes of `radial` and `balloon` can pass a node or a caption
            Term::Label => fixed(forest && drawn == Preset::Tree),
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

/// Whether `focus` or `grouped` is built rather than annealed: in 3D, and in 2D from 1,000 nodes, where the energy
/// engine would take hours.
fn built(options: &LayoutOptions, n: usize) -> bool {
    // As the energy crate decides: `full` anneals at any size (Steven, 2026-12-10: no hidden engine switches)
    options.dimensions == Dimensions::Three
        || (options.detail != Detail::Full && n > kosmeo_core::pairs::PLANNED_LIMIT as usize)
}

/// The goals `options` set, by what `drawn` does with them: each term with a dial or weight (`shape` also by the
/// `shape` option), then `compactness`. A goal switched off (its raw weight 0, else its last dial 0) is honoured
/// everywhere.
fn goals_of(options: &LayoutOptions, drawn: Preset, input: &GraphInput) -> Goals {
    // Some goals are met on a forest only; checked once, when a goal is set
    let forest = std::cell::LazyCell::new(|| kosmeo_core::Graph::new(input).is_forest());
    let last = |list: &[(Term, f32)], term: Term| {
        list.iter().rev().find(|(t, _)| *t == term).map(|&(_, v)| v)
    };
    // A framed force run projects only with a push cap, and then pushes boxes apart but moves no node off an edge
    let framed = options.frame.is_some();
    let project = options.project && (!framed || options.frame_push().is_some());
    // The built 2D `focus` and `grouped` treat the goals as their 3D forms do
    let dimensions = if matches!(drawn, Preset::Focus | Preset::Grouped)
        && built(options, input.node_count as usize)
    {
        Dimensions::Three
    } else {
        options.dimensions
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
        let raw_only = last(&options.term_weights, term).is_some()
            && last(&options.dials, term).is_none()
            && drawn.engine() != EngineKind::Energy;
        let status = match goal_use(drawn, dimensions, project, *forest, Some(term)) {
            _ if set == Some(0.0) => GoalUse::Honoured,
            GoalUse::Fixed
                if framed && term == Term::NodeEdge && drawn.engine() == EngineKind::Multilevel =>
            {
                GoalUse::Ignored
            }
            // Elsewhere a raw weight isn't read; only its dial is
            GoalUse::Honoured if raw_only => GoalUse::Ignored,
            status => status,
        };
        put(term.name(), status);
    }
    if options.compactness.is_some() {
        put(
            "compactness",
            goal_use(drawn, dimensions, project, false, None),
        );
    }
    goals
}

/// The goals of `preset` in `dimensions`, every term then `compactness`, as the preset draws below `exact_below`
/// nodes with the default options: its own value (an energy preset's weight and compactness) and what it does with
/// each, for any graph (`chosen.goals` adds what holds on a forest). The source of `chosen.goals` and of the docs'
/// goals table.
///
/// # Errors
///
/// None today: every preset lays out in 2D and 3D. Kept for a preset that refuses a dimension, as [`create_layout`]
/// would.
pub fn preset_dials(preset: Preset, dimensions: Dimensions) -> Result<Vec<DialUse>> {
    let space = dimensions == Dimensions::Three;
    let project = LayoutOptions::default().project;
    let values = own_values(preset, space);
    let goals = Term::ALL.iter().map(|&term| Some(term)).chain([None]);
    Ok(goals
        .enumerate()
        .map(|(i, goal)| DialUse {
            goal: goal.map_or("compactness", Term::name),
            value: values
                .as_ref()
                .map(|v| v[i])
                .or_else(|| goal.is_none().then(|| unset_compactness(preset)).flatten()),
            status: goal_use(preset, dimensions, project, false, goal),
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

/// The compactness the default size equals with `compactness` unset, on the scale every engine shares: the force
/// engine's room cap (`floor_cap`), the layered engine's L for nodes without a size; `None` for the energy engine,
/// whose presets carry their own.
fn unset_compactness(preset: Preset) -> Option<f64> {
    let defaults = LayoutOptions::default();
    match preset.engine() {
        EngineKind::Multilevel => Some(
            1.0 - kosmeo_core::math::ln(f64::from(defaults.floor_cap)) / kosmeo_core::math::ln(9.0),
        ),
        #[cfg(feature = "layered")]
        EngineKind::Layered | EngineKind::Composite => {
            let length = f64::from(defaults.edge_length);
            let floor =
                2.0 * kosmeo_core::boxes::DEFAULT_RADIUS + kosmeo_layered::EDGE_GAP * length;
            Some(1.0 - kosmeo_core::math::ln(length / floor) / kosmeo_core::math::ln(3.0))
        }
        _ => None,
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
    fn full_keeps_focus_and_grouped_annealed_above_the_limit() {
        for preset in [Preset::Focus, Preset::Grouped] {
            let full = LayoutOptions {
                detail: Detail::Full,
                ..LayoutOptions::preset(preset)
            };
            let auto = LayoutOptions {
                detail: Detail::Auto,
                ..full.clone()
            };
            assert!(!built(&full, 1_200), "{preset:?}");
            assert!(built(&auto, 1_200), "{preset:?}");
            // `fast` is built too, as the energy crate builds it
            let fast = LayoutOptions {
                detail: Detail::Fast,
                ..full.clone()
            };
            assert!(built(&fast, 1_200), "{preset:?}");
            // 3D has one form only, so it is not a size switch
            let space = LayoutOptions {
                dimensions: Dimensions::Three,
                ..full.clone()
            };
            assert!(built(&space, 200), "{preset:?}");
        }
    }

    #[cfg(feature = "energy")]
    #[test]
    fn full_anneals_a_large_focus_and_grouped() {
        let n = 1_200_u32;
        let edges: Vec<[u32; 2]> = (0..n).map(|v| [v, (v * 7 + 1) % n]).collect();
        let input = GraphInput::new(n, edges);
        for preset in [Preset::Focus, Preset::Grouped] {
            let options = LayoutOptions {
                detail: Detail::Full,
                budget: WorkBudget::Units(2_000),
                ..LayoutOptions::preset(preset)
            };
            let mut run = create_layout(&input, &options).expect("full anneals at any size");
            while !run.step(1_000).done {}
            let result = run.result();
            assert_eq!(result.chosen.engine, "energy", "{preset:?}");
            assert!(result.positions.iter().all(|x| x.is_finite()), "{preset:?}");
        }
    }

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

    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    #[test]
    fn drag_is_reported_at_create_and_refused_where_it_isnt_built() {
        let ring = |n: u32| GraphInput::new(n, (0..n).map(|v| [v, (v + 1) % n]).collect());
        let check = |options: LayoutOptions, n: u32, drags_too: bool| {
            let input = ring(n);
            assert_eq!(drags(&options, n), drags_too, "{:?}", options.preset);
            let mut run = create_layout(&input, &options).unwrap();
            let held = run.drag(0, 10.0, 10.0);
            if drags_too {
                assert_eq!(held, Ok(()));
            } else {
                let layout = route(&options, n as usize).0.name_in(options.dimensions);
                let refused = Err(LayoutError::Unsupported {
                    option: "drag",
                    layout,
                });
                assert_eq!(held, refused, "{layout}");
                assert_eq!(run.release(0, true), refused, "{layout}");
            }
            while !run.step(1000).done {}
            let result = run.result();
            assert_eq!(result.chosen.drag, drags_too, "{:?}", options.preset);
            if drags_too {
                assert_eq!(result.positions[..2], [10.0, 10.0]);
            }
        };
        let quick = |preset| LayoutOptions {
            steps_per_node: 5,
            ..LayoutOptions::preset(preset)
        };
        check(quick(Preset::Classic), 60, true);
        // An energy preset drawn by classic from exact_below nodes drags; below it, it doesn't
        let routed = LayoutOptions {
            detail: Detail::Fast,
            ..quick(Preset::Kosmeo)
        };
        check(routed, 1_000, true);
        for preset in [
            Preset::Kosmeo,
            Preset::Tree,
            Preset::Circle,
            Preset::Multilevel,
        ] {
            check(quick(preset), 60, false);
        }
        let space = LayoutOptions {
            dimensions: Dimensions::Three,
            ..quick(Preset::Classic)
        };
        check(space, 60, false);
        let hidden = LayoutOptions {
            hide: Hide::Auto,
            ..quick(Preset::Classic)
        };
        check(hidden, 60, true);
    }

    #[cfg(feature = "energy")]
    #[test]
    fn restarts_keep_the_run_of_lowest_energy_and_refuse_off_the_annealing() {
        let input = GraphInput::new(30, kosmeo_test_graphs::gnm(30, 60));
        let quick = |preset, dimensions, restarts| LayoutOptions {
            steps_per_node: 20,
            restarts,
            seed: 5,
            dimensions,
            ..LayoutOptions::preset(preset)
        };
        let finished = |options: &LayoutOptions| {
            let mut run = create_layout(&input, options).unwrap();
            while !run.step(1000).done {}
            assert_eq!(run.progress().fraction, 1.0);
            (run.result(), run.energy())
        };
        // From seed 5 the middle run is the lowest in 2D and the last in 3D, so keeping the first would fail
        for (dimensions, kept) in [(Dimensions::Two, 1_u32), (Dimensions::Three, 2)] {
            // Each run alone, from seed + i
            let alone: Vec<_> = (0..3)
                .map(|i| {
                    finished(&LayoutOptions {
                        seed: 5 + i,
                        ..quick(Preset::Kosmeo, dimensions, 1)
                    })
                })
                .collect();
            let (result, energy) = finished(&quick(Preset::Kosmeo, dimensions, 3));
            let lowest = (0..3)
                .min_by(|&a, &b| alone[a].1.unwrap().total_cmp(&alone[b].1.unwrap()))
                .unwrap();
            assert_eq!(lowest, kept as usize, "{dimensions:?}");
            assert_eq!(result.chosen.restarts, Some([3, kept]));
            assert_eq!(result.positions, alone[lowest].0.positions);
            assert_eq!(energy, alone[lowest].1);
            // One run is a plain run
            assert_eq!(alone[0].0.chosen.restarts, None);
        }
        for options in [
            quick(Preset::Classic, Dimensions::Two, 2),
            quick(Preset::Tree, Dimensions::Two, 2),
            quick(Preset::Focus, Dimensions::Three, 2),
            LayoutOptions {
                hide: Hide::Auto,
                ..quick(Preset::Kosmeo, Dimensions::Two, 2)
            },
        ] {
            assert!(
                matches!(
                    create_layout(&input, &options).err(),
                    Some(LayoutError::Unsupported {
                        option: "restarts",
                        ..
                    })
                ),
                "{:?}",
                options.preset
            );
        }
        assert!(matches!(
            create_layout(&input, &quick(Preset::Kosmeo, Dimensions::Two, 0)).err(),
            Some(LayoutError::OptionOutOfRange {
                option: "restarts",
                ..
            })
        ));
    }

    #[cfg(feature = "energy")]
    #[test]
    fn restarts_report_every_run_and_a_stop() {
        let input = GraphInput::new(30, kosmeo_test_graphs::gnm(30, 60));
        let options = |seed, restarts| LayoutOptions {
            steps_per_node: 20,
            restarts,
            seed,
            ..LayoutOptions::preset(Preset::Kosmeo)
        };
        // Each run alone: its work and the energy its last step reports
        let alone: Vec<_> = (0..3)
            .map(|i| {
                let mut run = create_layout(&input, &options(5 + i, 1)).unwrap();
                let mut last = run.step(1000);
                while !last.done {
                    last = run.step(1000);
                }
                (run.result().chosen.budget.unwrap(), last.energy)
            })
            .collect();
        let mut run = create_layout(&input, &options(5, 3)).unwrap();
        let mut last = run.step(1);
        // While a run is under way the energy is the one where it stands, as positions() shows it
        assert!(run.energy().is_some());
        while !last.done {
            last = run.step(1000);
        }
        let result = run.result();
        // From seed 5 the middle run is kept; the work is every run's
        assert_eq!(result.chosen.restarts, Some([3, 1]));
        assert_eq!(
            result.chosen.budget,
            Some(alone[0].0.and(alone[1].0).and(alone[2].0))
        );
        // The last step reports the kept run's step energy, as that run alone ends with
        assert_eq!(last.energy.to_bits(), alone[1].1.to_bits());
        // A stop in a later run keeps the earlier, lower run and still says the run was stopped
        let mut run = create_layout(&input, &options(5, 3)).unwrap();
        while run.progress().fraction < 0.8 {
            run.step(100);
        }
        run.finish();
        let stopped = run.result();
        assert_eq!(stopped.chosen.restarts, Some([3, 1]));
        assert!(
            stopped
                .chosen
                .stopped
                .is_some_and(|f| (0.8..1.0).contains(&f))
        );
        // A stop in the first run is one run: no restarts to report
        let mut run = create_layout(&input, &options(5, 3)).unwrap();
        run.step(100);
        run.finish();
        let first = run.result();
        assert_eq!(first.chosen.restarts, None);
        assert!(first.chosen.stopped.is_some());
    }

    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    #[test]
    fn every_tuning_key_changes_the_layout_where_it_acts() {
        let edges = kosmeo_test_graphs::gnm(60, 120);
        let captioned = |n: u32, edges: Vec<[u32; 2]>| GraphInput {
            caption: Some(vec![[30.0, 10.0]; n as usize]),
            ..GraphInput::new(n, edges)
        };
        let small = captioned(40, kosmeo_test_graphs::gnm(40, 70));
        let large = captioned(60, edges);
        let done = |input: &GraphInput, options: &LayoutOptions| {
            let mut run = create_layout(input, options).unwrap();
            while !run.step(1000).done {}
            run
        };
        // A classic layout with nodes 50 to 59 new, to warm-start from
        let previous: Vec<f32> = done(&large, &LayoutOptions::preset(Preset::Classic))
            .result()
            .positions
            .iter()
            .enumerate()
            .map(|(i, &x)| if i >= 100 { f32::NAN } else { x })
            .collect();
        let quick = |preset| LayoutOptions {
            steps_per_node: 30,
            ..LayoutOptions::preset(preset)
        };
        let warm = LayoutOptions {
            previous: Some(previous.clone()),
            ..LayoutOptions::preset(Preset::Classic)
        };
        let framed = LayoutOptions {
            frame: Some([1000.0, 150.0]),
            ..LayoutOptions::preset(Preset::Classic)
        };
        // Where each key acts, and a value away from its default
        let cases: Vec<(&str, f64, LayoutOptions)> = vec![
            (
                "placeReach",
                0.2,
                LayoutOptions {
                    place: Place::New,
                    ..warm.clone()
                },
            ),
            ("dragHops", 1.0, LayoutOptions::preset(Preset::Classic)),
            ("dragRegion", 2.0, LayoutOptions::preset(Preset::Classic)),
            ("dragCap", 1.0, LayoutOptions::preset(Preset::Classic)),
            (
                "pivots",
                5.0,
                // With a second goal: alone, `stress` takes every node of a graph this small
                LayoutOptions {
                    exact_below: 10,
                    term_weights: vec![(kosmeo_core::Term::Length, 2_000.0)],
                    ..quick(Preset::Stress)
                },
            ),
            (
                "seedGap",
                6.0,
                LayoutOptions {
                    anchor: Some(0),
                    ..warm.clone()
                },
            ),
            (
                "firstRing",
                9.0,
                LayoutOptions {
                    anchor: Some(0),
                    ..warm.clone()
                },
            ),
            ("beside", 3.0, warm.clone()),
            ("shrink", 0.4, LayoutOptions::preset(Preset::Multilevel)),
            ("roomStep", 1.5, LayoutOptions::preset(Preset::Classic)),
            ("outlierShare", 0.3, framed.clone()),
            ("outlierMargin", 2.0, framed.clone()),
            ("frameStretch", 3.0, framed.clone()),
            ("areaRange", 8.0, quick(Preset::Kosmeo)),
            ("floorPhase", 0.8, quick(Preset::Kosmeo)),
            ("onePhase", 0.2, quick(Preset::Kosmeo)),
            ("floorStep", 2.0, quick(Preset::Kosmeo)),
            ("startScale", 2.0, quick(Preset::Kosmeo)),
            ("moveReach", 5.0, quick(Preset::Kosmeo)),
            ("rounds", 2.0, quick(Preset::Kosmeo)),
            ("deltaNode", 2.0, quick(Preset::Kosmeo)),
            ("deltaNodeEdge", 2.0, quick(Preset::Kosmeo)),
            ("deltaEdgeEdge", 2.0, quick(Preset::Kosmeo)),
            ("deltaLabel", 2.0, quick(Preset::Kosmeo)),
            ("exactCap", 10.0, quick(Preset::Stress)),
            ("autoBand", 100.0, quick(Preset::Kosmeo)),
            (
                "ballWeight",
                0.0,
                LayoutOptions {
                    dimensions: Dimensions::Three,
                    ..quick(Preset::Kosmeo)
                },
            ),
            ("minAngle", 80.0, quick(Preset::Kosmeo)),
            (
                "edgeClearance",
                40.0,
                LayoutOptions::preset(Preset::Classic),
            ),
            ("edgeEdgeGap", 40.0, LayoutOptions::preset(Preset::Classic)),
            (
                "defaultRadius",
                20.0,
                LayoutOptions::preset(Preset::Classic),
            ),
            ("captionGap", 60.0, LayoutOptions::preset(Preset::Classic)),
            ("coarseTarget", 50.0, quick(Preset::Kosmeo)),
        ];
        assert!(
            cases
                .iter()
                .map(|case| case.0)
                .eq(TUNING.iter().map(|key| key.0))
        );
        for (key, value, options) in cases {
            let mut tuning = Tuning::default();
            tuning.set(key, value).unwrap();
            let tuned = LayoutOptions {
                tuning,
                ..options.clone()
            };
            // Either size will do: some keys act only below or from the start band (the warm start is the large one's)
            let inputs = if options.previous.is_some() {
                vec![&large]
            } else {
                vec![&small, &large]
            };
            let changed = inputs.iter().any(|input| {
                let result = |options: &LayoutOptions| {
                    let mut run = done(input, options);
                    if key.starts_with("drag") {
                        run.drag(0, 5_000.0, 5_000.0).unwrap();
                        while !run.step(1000).done {}
                    }
                    run.result()
                };
                result(&options) != result(&tuned)
            });
            assert!(changed, "{key} at {value} changes nothing");
        }
    }

    #[test]
    fn tuning_keys_are_set_by_name_and_checked_against_their_range() {
        let mut tuning = Tuning::default();
        tuning.set("dragHops", 2.0).unwrap();
        tuning.set("placeReach", 3.5).unwrap();
        assert_eq!((tuning.drag_hops, tuning.place_reach), (2, 3.5));
        let out = |option| move |error| matches!(error, LayoutError::OptionOutOfRange { option: o, .. } if o == option);
        assert!(tuning.set("dragHops", 2.5).is_err_and(out("dragHops")));
        assert!(tuning.set("dragHops", 0.0).is_err_and(out("dragHops")));
        assert!(tuning.set("pivots", f64::NAN).is_err_and(out("pivots")));
        assert!(tuning.set("nope", 1.0).is_err_and(out("tuning")));
        // A value set on the struct is checked at create
        let options = LayoutOptions {
            tuning: Tuning {
                drag_cap: 0,
                ..Tuning::default()
            },
            ..LayoutOptions::preset(Preset::Classic)
        };
        let input = GraphInput::new(3, vec![[0, 1], [1, 2]]);
        assert!(create_layout(&input, &options).is_err_and(out("dragCap")));
        // Every key's default is in its range
        assert_eq!(Tuning::default().check(), Ok(()));
    }

    #[test]
    fn energy_presets_route_by_size_detail_and_preset() {
        let fast = |preset| LayoutOptions {
            detail: Detail::Fast,
            ..LayoutOptions::preset(preset)
        };
        // `kosmeo` takes the coarse path above `tuning.coarse_target` (300) under `auto`, on the force engine; a build
        // with one of the two engines has no coarse path
        let coarse = if cfg!(all(feature = "energy", feature = "multilevel")) {
            EngineKind::Multilevel
        } else {
            EngineKind::Energy
        };
        assert_eq!(
            route(&LayoutOptions::preset(Preset::Kosmeo), 9_001),
            (Preset::Kosmeo, coarse)
        );
        assert_eq!(
            route(&LayoutOptions::preset(Preset::Kosmeo), 300),
            (Preset::Kosmeo, EngineKind::Energy)
        );
        assert_eq!(
            route(&LayoutOptions::preset(Preset::Stress), 9_001),
            (Preset::Stress, EngineKind::Energy)
        );
        // `fast` draws `kosmeo` as `classic` from the coarse path's size, never slower than `auto`
        assert_eq!(
            route(&fast(Preset::Kosmeo), 300),
            (Preset::Kosmeo, EngineKind::Energy)
        );
        assert_eq!(
            route(&fast(Preset::Kosmeo), 301),
            (Preset::Classic, EngineKind::Multilevel)
        );
        assert_eq!(
            route(&fast(Preset::Kosmeo), 1_000),
            (Preset::Classic, EngineKind::Multilevel)
        );
        assert_eq!(
            route(&fast(Preset::Stress), 9_001),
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
        // Past the exact mode's cap whatever exact_below says
        let raised = LayoutOptions {
            exact_below: 8_000,
            ..LayoutOptions::preset(Preset::Springs)
        };
        assert_eq!(route(&raised, 4_999), (Preset::Springs, EngineKind::Energy));
        assert_eq!(
            route(&raised, 6_000),
            (Preset::Classic, EngineKind::Multilevel)
        );
        // The force and layered presets, focus and grouped keep their own engine at any size, `detail: Fast` too
        assert_eq!(
            route(&fast(Preset::Focus), 9_001),
            (Preset::Focus, EngineKind::Energy)
        );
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
    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    fn a_node_count_no_memory_holds_is_refused_on_every_preset() {
        let graph = GraphInput::new(u32::MAX, vec![[0, 1], [1, 2]]);
        for &preset in Preset::ALL {
            for dimensions in [Dimensions::Two, Dimensions::Three] {
                for hide in [Hide::None, Hide::Auto] {
                    let options = LayoutOptions {
                        dimensions,
                        hide,
                        ..LayoutOptions::preset(preset)
                    };
                    let refused = create_layout(&graph, &options).err();
                    // The presets that place by structure refuse `hide` before they look at the graph
                    let hidden = matches!(
                        refused,
                        Some(LayoutError::Unsupported { option: "hide", .. })
                    );
                    assert!(
                        matches!(
                            refused,
                            Some(LayoutError::TooLarge {
                                node_count: u32::MAX,
                                ..
                            })
                        ) || hidden && options.hide != Hide::None,
                        "{preset:?} {dimensions:?} {:?}: {refused:?}",
                        options.hide
                    );
                }
            }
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
    fn a_large_graph_on_an_energy_preset_with_detail_fast_lays_out_quickly() {
        let mut edges = Vec::new();
        for v in 0..1_200_u32 {
            edges.push([v, (v + 1) % 1_200]);
            edges.push([v, (v * 7 + 3) % 1_200]);
        }
        let graph = GraphInput::new(1_200, edges);
        let fast = LayoutOptions {
            detail: Detail::Fast,
            ..LayoutOptions::preset(Preset::Kosmeo)
        };
        let result = layout(&graph, &fast).unwrap();
        assert_eq!(result.chosen.engine, "force");
        assert_eq!(result.positions.len(), 2_400);
    }

    #[test]
    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    fn engine_of_names_the_engine_the_result_reports() {
        let ring = |n: u32| GraphInput::new(n, (0..n).map(|v| [v, (v + 1) % n]).collect());
        for (preset, n, engine) in [
            (Preset::Kosmeo, 30, "energy"),
            (Preset::Kosmeo, 1_000, "force"),
            (Preset::Springs, 30, "energy"),
            (Preset::Springs, 1_000, "force"),
            (Preset::Classic, 30, "force"),
            (Preset::Multilevel, 30, "force"),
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
            ..new(Preset::Kosmeo)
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
        // With `detail: Fast`, from `exact_below` nodes the energy presets are drawn by classic, which takes the weights
        let fast = LayoutOptions {
            detail: Detail::Fast,
            ..quick(Preset::Kosmeo)
        };
        let routed = layout(&ring(1_000), &fast).unwrap();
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
        // Auto in 3D is the 3D default, so classic holds a round form
        let space = LayoutOptions {
            dimensions: Dimensions::Three,
            ..quick(Preset::Classic)
        };
        assert_eq!(
            layout(&ring(30), &space).unwrap().chosen.gravity,
            Some(GravityUse {
                value: AUTO_GRAVITY_3D,
                auto: true
            })
        );
        let tree = GraphInput::new(4, vec![[0, 1], [1, 2], [1, 3]]);
        assert_eq!(
            layout(&tree, &quick(Preset::Tree)).unwrap().chosen.gravity,
            None
        );
    }

    /// A ring of `n` whose every other edge should be three times as long as the rest.
    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    fn long_ring(n: u32) -> GraphInput {
        GraphInput {
            edge_lengths: Some((0..n).map(|e| [1.0, 3.0][e as usize % 2]).collect()),
            // Small enough to leave the short edges their length
            size: Some(vec![2.0; n as usize]),
            ..GraphInput::new(n, (0..n).map(|v| [v, (v + 1) % n]).collect())
        }
    }

    #[test]
    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    fn edge_lengths_are_met_by_three_presets_and_refused_by_the_rest() {
        let refused = |n, options: &LayoutOptions| match create_layout(&long_ring(n), options).err()
        {
            Some(LayoutError::Unsupported {
                option: "edge_lengths",
                layout,
            }) => layout,
            other => panic!("{options:?}: {other:?}"),
        };
        for dimensions in [Dimensions::Two, Dimensions::Three] {
            let space = dimensions == Dimensions::Three;
            for &preset in Preset::ALL {
                let options = LayoutOptions {
                    dimensions,
                    ..LayoutOptions::preset(preset)
                };
                if !matches!(preset, Preset::Stress | Preset::Kosmeo | Preset::Springs) {
                    assert_eq!(refused(30, &options), preset.name_in(dimensions));
                    continue;
                }
                let p = layout(&long_ring(30), &options).unwrap().positions;
                let d = dimensions.count();
                let drawn = |v: usize| {
                    let u = (v + 1) % 30;
                    let apart = (0..d).map(|k| {
                        kosmeo_core::math::powi(f64::from(p[d * v + k] - p[d * u + k]), 2)
                    });
                    apart.sum::<f64>().sqrt()
                };
                let mean = |from: usize| (from..30).step_by(2).map(drawn).sum::<f64>() / 15.0;
                let ratio = mean(1) / mean(0);
                assert!(
                    (1.8..3.6).contains(&ratio),
                    "{preset:?} in space {space}: {ratio}"
                );
            }
        }
        // `classic` draws these, and doesn't take lengths
        assert_eq!(
            refused(1_000, &LayoutOptions::preset(Preset::Springs)),
            "classic"
        );
        let fast = LayoutOptions {
            detail: Detail::Fast,
            ..LayoutOptions::preset(Preset::Kosmeo)
        };
        assert_eq!(refused(1_000, &fast), "classic");
    }

    #[test]
    #[cfg(all(feature = "energy", feature = "multilevel"))]
    fn edge_lengths_show_on_a_long_path_of_default_nodes() {
        let n = 50;
        let path = GraphInput {
            edge_lengths: Some((1..n).map(|e| [3.0, 1.0][e as usize % 2]).collect()),
            ..GraphInput::new(n, (1..n).map(|v| [v - 1, v]).collect())
        };
        for dimensions in [Dimensions::Two, Dimensions::Three] {
            for (preset, least) in [
                (Preset::Stress, 2.5),
                (Preset::Kosmeo, 1.8),
                (Preset::Springs, 1.8),
            ] {
                let options = LayoutOptions {
                    dimensions,
                    ..LayoutOptions::preset(preset)
                };
                let p = layout(&path, &options).unwrap().positions;
                let d = dimensions.count();
                let drawn = |v: usize| {
                    let apart = (0..d).map(|k| {
                        kosmeo_core::math::powi(f64::from(p[d * v + k] - p[d * v + d + k]), 2)
                    });
                    apart.sum::<f64>().sqrt()
                };
                let mean = |from: usize| {
                    let drawn: Vec<f64> = (from..49).step_by(2).map(drawn).collect();
                    drawn.iter().sum::<f64>() / drawn.len() as f64
                };
                let ratio = mean(1) / mean(0);
                println!("{preset:?} {dimensions:?}: {ratio} short {}", mean(0));
                assert!(
                    (least..3.6).contains(&ratio),
                    "{preset:?} {dimensions:?}: {ratio}"
                );
            }
        }
    }

    #[test]
    #[cfg(feature = "energy")]
    fn stress_keeps_a_long_path_and_a_long_ring_open() {
        let n = 900;
        for close in [false, true] {
            let edges = (u32::from(!close)..n).map(|v| [(v + n - 1) % n, v]);
            let graph = GraphInput::new(n, edges.collect());
            for dimensions in [Dimensions::Two, Dimensions::Three] {
                let options = LayoutOptions {
                    dimensions,
                    ..LayoutOptions::preset(Preset::Stress)
                };
                let drawn = layout(&graph, &options).unwrap().measures;
                assert!(
                    drawn.stress < 0.05 && drawn.node_overlaps == 0,
                    "{dimensions:?}, closed {close}: stress {}, {} overlaps",
                    drawn.stress,
                    drawn.node_overlaps
                );
            }
        }
    }

    #[test]
    #[cfg(all(feature = "energy", feature = "multilevel"))]
    fn edge_lengths_keep_kosmeo_exact_past_the_coarse_size() {
        let (input, options) = (long_ring(400), LayoutOptions::preset(Preset::Kosmeo));
        assert_eq!(engine_of(&options, 400), "force");
        assert_eq!(engine_for(&input, &options), "energy");
        let mut run = create_layout(&input, &options).unwrap();
        run.finish();
        let result = run.result();
        assert_eq!(result.drawn_reason, KEPT_EXACT);
        assert_eq!(
            (result.drawn_as, result.chosen.engine),
            ("kosmeo", "energy")
        );
        // Without lengths it is the coarse path's
        let plain = GraphInput::new(400, input.edges);
        assert_eq!(engine_for(&plain, &options), "force");
    }

    #[test]
    #[cfg(all(feature = "energy", feature = "multilevel"))]
    fn hide_keeps_the_visible_parts_lengths() {
        // Every fifth node hangs off the ring on an edge of its own and is hidden
        let mut input = long_ring(40);
        input.node_count = 48;
        input.size = Some(vec![2.0; 48]);
        input.edges.extend((40..48).map(|v| [5 * (v - 40), v]));
        input.node_type = Some((0..48).map(|v| u32::from(v >= 40)).collect());
        if let Some(lengths) = &mut input.edge_lengths {
            lengths.extend([2.0; 8]);
        }
        let options = LayoutOptions {
            hide: Hide::Types {
                node: Some(1),
                edge: None,
            },
            ..LayoutOptions::preset(Preset::Stress)
        };
        let hidden = layout(&input, &options).unwrap();
        let alone = layout(&long_ring(40), &LayoutOptions::preset(Preset::Stress)).unwrap();
        assert_eq!(hidden.positions[..80], alone.positions);
        assert!(hidden.positions.iter().all(|x| x.is_finite()));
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

    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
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
        // Routed to `classic`, the same options: the projection clears overlaps, compactness caps the room, crossings
        // go unapplied, and the switched-off stress counts as honoured
        let routed = goals(LayoutOptions {
            exact_below: 10,
            detail: Detail::Fast,
            ..set(Preset::Kosmeo)
        });
        assert_eq!(routed.honoured, ["stress", "compactness"]);
        assert_eq!(routed.fixed, ["node"]);
        assert_eq!(routed.ignored, ["cross"]);
        // A raw weight wins over the dial, and `shape` counts when the option is set
        let tree = goals(LayoutOptions {
            term_weights: vec![(Term::Stress, 2.0)],
            shape: Shape::Circle,
            ..set(Preset::Tree)
        });
        assert_eq!(tree.honoured, ["compactness"]);
        // The ring has a cycle, drawn across the tree; on a forest no edge crosses
        assert_eq!(tree.fixed, ["node"]);
        assert_eq!(tree.ignored, ["stress", "cross", "shape"]);
        let path = GraphInput::new(n, (1..n).map(|v| [v - 1, v]).collect());
        let forest = layout(&path, &set(Preset::Tree)).unwrap().chosen.goals;
        assert_eq!(forest.fixed, ["node", "cross"]);
        // `layered` reads the `cross` dial, not a raw weight
        let layered = goals(set(Preset::Layered));
        assert_eq!(layered.honoured, ["stress", "cross", "compactness"]);
        let raw = goals(LayoutOptions {
            term_weights: vec![(Term::Cross, 3.0)],
            dials: Vec::new(),
            ..set(Preset::Layered)
        });
        assert!(raw.ignored.contains(&"cross"));
        // With a dial beside the raw weight, the dial is applied
        let both = goals(LayoutOptions {
            term_weights: vec![(Term::Cross, 3.0)],
            ..set(Preset::Layered)
        });
        assert!(both.honoured.contains(&"cross"));
        // A framed force run projects only with a push cap, and never moves a node off an edge
        let framed = |push_cap| {
            goals(LayoutOptions {
                frame: Some([640.0, 400.0]),
                push_cap,
                dials: vec![(Term::Node, 0.5), (Term::NodeEdge, 0.5)],
                compactness: None,
                ..LayoutOptions::preset(Preset::Classic)
            })
        };
        assert_eq!(framed(None).ignored, ["node", "node_edge"]);
        let capped = framed(Some(2.0));
        assert_eq!(
            (capped.fixed, capped.ignored),
            (vec!["node"], vec!["node_edge"])
        );
        assert_eq!(goals(LayoutOptions::preset(Preset::Tree)), Goals::default());
    }

    #[cfg(all(feature = "energy", feature = "multilevel"))]
    #[test]
    fn captions_stay_apart_on_a_graph_without_edges() {
        for preset in [
            Preset::Classic,
            Preset::Multilevel,
            Preset::Kosmeo,
            Preset::Stress,
            Preset::Springs,
            Preset::Focus,
            Preset::Grouped,
        ] {
            for frame in [None, Some([1380.0, 796.0]), Some([390.0, 700.0])] {
                for n in [5, 20] {
                    let input = GraphInput {
                        caption: Some(vec![[80.0, 14.0]; n as usize]),
                        node_type: Some((0..n).map(|v| v % 5).collect()),
                        ..GraphInput::new(n, Vec::new())
                    };
                    let mut run = create_layout(
                        &input,
                        &LayoutOptions {
                            frame,
                            ..LayoutOptions::preset(preset)
                        },
                    )
                    .unwrap();
                    assert!(run.step(0).done);
                    let p: Vec<[f64; 2]> = run
                        .result()
                        .positions
                        .as_chunks()
                        .0
                        .iter()
                        .map(|q: &[f32; 2]| q.map(f64::from))
                        .collect();
                    // As drawn: fitted to the frame, the boxes in its units
                    let scale = frame.map_or(1.0, |frame| {
                        kosmeo_core::project::fit_scale(&p, frame.map(f64::from))
                    });
                    let drawn: Vec<[f64; 2]> = p.iter().map(|q| q.map(|x| x * scale)).collect();
                    let overlaps = kosmeo_core::measure::hard_overlaps(
                        &drawn,
                        &kosmeo_core::Graph::new(&input),
                        &kosmeo_core::boxes::Boxes::new(
                            &input,
                            &kosmeo_core::options::Tuning::DEFAULT,
                        ),
                        &mut kosmeo_core::budget::Budget::unlimited(),
                    );
                    assert_eq!(overlaps, 0, "{preset:?}, {n} nodes in {frame:?}");
                }
            }
        }
    }

    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    #[test]
    fn a_fixed_goal_is_met_where_it_can_be_measured() {
        // The random graphs have cycles; the random trees are forests, where more is claimed
        let graphs: Vec<(bool, GraphInput)> = fifteen_graphs()
            .map(|g| (false, g))
            .chain(fifteen_trees().map(|g| (true, g)))
            .map(|(forest, g)| {
                let n = g.node_count as usize;
                assert_eq!(kosmeo_core::Graph::new(&g).is_forest(), forest);
                (
                    forest,
                    GraphInput {
                        caption: Some(vec![[1.5, 0.4]; n]),
                        ..g
                    },
                )
            })
            .collect();
        let mut unmet = Vec::new();
        for dimensions in [Dimensions::Two, Dimensions::Three] {
            for &preset in Preset::ALL {
                // The energy presets claim nothing fixed; their runs are the slow ones
                let claims = |forest| {
                    Term::ALL.iter().any(|&t| {
                        goal_use(preset, dimensions, true, forest, Some(t)) == GoalUse::Fixed
                    })
                };
                if preset_dials(preset, dimensions).is_err() || !(claims(false) || claims(true)) {
                    continue;
                }
                let options = LayoutOptions {
                    dimensions,
                    measures: Some(true),
                    steps_per_node: 5,
                    ..LayoutOptions::preset(preset)
                };
                for (forest, input) in &graphs {
                    let m = layout(input, &options).unwrap().measures;
                    for &term in Term::ALL {
                        if goal_use(preset, dimensions, options.project, *forest, Some(term))
                            != GoalUse::Fixed
                        {
                            continue;
                        }
                        let left = match term {
                            Term::Node => m.node_overlaps,
                            Term::NodeEdge => m.node_edge,
                            Term::Label => m.caption,
                            Term::Cross if dimensions == Dimensions::Two => m.crossings,
                            _ => 0,
                        };
                        if left > 0 {
                            unmet.push(format!(
                                "{} {dimensions:?} forest {forest} n {}: {} {left}",
                                preset.name(),
                                input.node_count,
                                term.name()
                            ));
                        }
                    }
                }
            }
        }
        assert!(unmet.is_empty(), "fixed but measured unmet: {unmet:?}");
    }

    /// Random trees, the sizes of [`fifteen_graphs`]: each node after the first joined to an earlier one.
    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    fn fifteen_trees() -> impl Iterator<Item = GraphInput> {
        [30, 40, 60, 80, 120].into_iter().flat_map(|n| {
            (1..=3_u64).map(move |seed| {
                let mut x = seed;
                let edges = (1..n)
                    .map(|v| {
                        x = x
                            .wrapping_mul(6_364_136_223_846_793_005)
                            .wrapping_add(1_442_695_040_888_963_407);
                        [u32::try_from((x >> 33) % u64::from(v)).unwrap(), v]
                    })
                    .collect();
                GraphInput::new(n, edges)
            })
        })
    }

    /// Random graphs (an LCG), `n` nodes and `m` edges, no loops.
    #[cfg(feature = "layered")]
    fn scrambled(n: u32, m: u32, seed: u64) -> GraphInput {
        let mut x = seed;
        let mut next = |bound: u32| {
            x = x
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            u32::try_from((x >> 33) % u64::from(bound)).unwrap()
        };
        let edges = (0..m)
            .map(|_| {
                let a = next(n);
                [a, (a + 1 + next(n - 1)) % n]
            })
            .collect();
        GraphInput::new(n, edges)
    }

    /// The bounding box's area (2D) or volume (3D) per node.
    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    fn spread(p: &[f32], dimensions: Dimensions) -> f64 {
        let d = if dimensions == Dimensions::Three {
            3
        } else {
            2
        };
        let size: f64 = (0..d)
            .map(|k| {
                let axis = p.iter().skip(k).step_by(d).map(|&x| f64::from(x));
                axis.clone().fold(f64::MIN, f64::max) - axis.fold(f64::MAX, f64::min)
            })
            .product();
        size / (p.len() / d) as f64
    }

    /// Five sizes from 30 to 120 nodes, three seeds each.
    #[cfg(feature = "layered")]
    fn fifteen_graphs() -> impl Iterator<Item = GraphInput> {
        [(30, 45), (40, 70), (60, 90), (80, 160), (120, 200)]
            .into_iter()
            .flat_map(|(n, m)| (1..=3).map(move |seed| scrambled(n, m, seed)))
    }

    #[cfg(feature = "layered")]
    #[test]
    fn the_cross_dial_lowers_layered_crossings_on_most_graphs() {
        let crossings: Vec<[u32; 3]> = fifteen_graphs()
            .map(|input| {
                [0.0, 0.2, 1.0].map(|dial| {
                    let options = LayoutOptions {
                        dials: vec![(Term::Cross, dial)],
                        ..LayoutOptions::preset(Preset::Layered)
                    };
                    layout(&input, &options).unwrap().measures.crossings
                })
            })
            .collect();
        let sum = |k: usize| crossings.iter().map(|c| c[k]).sum::<u32>();
        assert!(sum(2) < sum(1) && sum(1) < sum(0), "{crossings:?}");
        // The sweeps count crossings through virtual nodes; the drawing's straight long edges can disagree
        let fewer = crossings.iter().filter(|c| c[2] < c[1]).count();
        assert!(fewer >= 12, "{fewer} of 15: {crossings:?}");
    }

    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    #[test]
    fn compactness_shrinks_every_layout_that_honours_it() {
        let presets = [
            Preset::Classic,
            Preset::Multilevel,
            Preset::Layered,
            Preset::Tree,
            Preset::Radial,
            Preset::Balloon,
            Preset::Circle,
        ];
        let mut wrong = Vec::new();
        for dimensions in [Dimensions::Two, Dimensions::Three] {
            for preset in presets {
                assert_eq!(
                    goal_use(preset, dimensions, true, false, None),
                    GoalUse::Honoured,
                    "{preset:?}"
                );
                let mut smaller = 0;
                for input in fifteen_graphs().step_by(2) {
                    let [loose, tight] = [0.2, 1.0].map(|c| {
                        let options = LayoutOptions {
                            compactness: Some(c),
                            dimensions,
                            measures: Some(true),
                            ..LayoutOptions::preset(preset)
                        };
                        let result = layout(&input, &options).unwrap();
                        (
                            spread(&result.positions, dimensions),
                            result.measures.node_overlaps,
                        )
                    });
                    smaller += usize::from(tight.0 < loose.0);
                    if tight.0 > loose.0 || tight.1 > 0 {
                        wrong.push(format!("{preset:?} {dimensions:?}: {loose:?} -> {tight:?}"));
                    }
                }
                if smaller == 0 {
                    wrong.push(format!("{preset:?} {dimensions:?}: never smaller"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    #[test]
    fn own_values_are_energy_weights_and_the_default_size_as_compactness() {
        let kosmeo = preset_dials(Preset::Kosmeo, Dimensions::Two).unwrap();
        assert_eq!(kosmeo.len(), Term::ALL.len() + 1);
        assert_eq!(kosmeo.last().unwrap().goal, "compactness");
        assert!(kosmeo.iter().all(|d| d.value.is_some()));
        // Elsewhere no weights; compactness is what the default size equals: L for unsized nodes, `floor_cap` 8
        let compactness = |preset| {
            let dials = preset_dials(preset, Dimensions::Two).unwrap();
            assert!(dials[..Term::ALL.len()].iter().all(|d| d.value.is_none()));
            dials.last().unwrap().value.unwrap()
        };
        assert!((compactness(Preset::Tree) - 0.377).abs() < 1e-3);
        assert!((compactness(Preset::Circle) - 0.377).abs() < 1e-3);
        assert!((compactness(Preset::Classic) - 0.054).abs() < 1e-3);
        assert!(preset_dials(Preset::Stress, Dimensions::Three).is_ok());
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
