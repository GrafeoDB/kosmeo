//! # kosmeo-energy
//!
//! The energy engine (design sections 4 to 6): every criterion of a good drawing is a weighted term of one energy,
//! started from a planar drawing or Pivot MDS and minimised by annealing (the lab's reference) or by SGD and Adam
//! (the interactive path). It draws the two-phase presets, `stress`, `springs`, `focus` and `grouped` (annealed below
//! 1,000 nodes, built from there), and the 2.5D and 3D modes. You probably want the `kosmeo` crate, which picks the engine for a preset.
//!
//! ## Modules
//!
//! - [`terms`]: one module per term of section 4.1
//! - [`start`]: the starts of section 5
//! - [`optimise`]: annealing and SGD with Adam (section 6.2)
//! - [`modes`]: hidden types (2.5D) and depth (3D)
//! - [`focus`], [`grouped`]: the rings and the groups of those two layouts (section 10)

#![forbid(unsafe_code)]

#[cfg(test)]
mod fixture;
pub mod focus;
pub mod grouped;
mod islands;
pub mod modes;
pub mod optimise;
mod orbit;
#[cfg(test)]
mod planned_tests;
pub mod prepared;
pub mod presets;
mod restarts;
pub mod scene;
mod space;
pub mod start;
#[cfg(test)]
mod stress_tests;
pub mod terms;
pub mod weights;

use kosmeo_core::geometry::Point;
use kosmeo_core::math;
use kosmeo_core::warm::Warm;
use kosmeo_core::{
    BudgetUse, Engine, GraphInput, LayoutError, LayoutOptions, Preset, Result, Start, Term,
    WorkBudget,
};

use crate::optimise::anneal::{Annealing, Area, Crossings, Finish, min_area};
use crate::optimise::sgd::Sgd;
use crate::prepared::Prepared;
use crate::presets::PresetStart;
use crate::scene::Scene;
use crate::terms::focus::RingTerm;
use crate::terms::group::GroupTerm;
use crate::weights::Weights;

/// Starts a layout of `input` with the energy engine: the preset's weights, compactness and start, overridden by the
/// options (dials, then raw weights; compactness; start). [`create_with`] with the preset's own settings.
///
/// # Errors
///
/// As [`create_with`], and [`LayoutError::NotImplemented`] for presets of other engines.
// Called from several places (the facade, the coarse path): one copy in the WASM module, not one per caller
#[inline(never)]
pub fn create(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>> {
    let settings = presets::settings(options.preset)?;
    if options.restarts > 1 {
        return Ok(Box::new(restarts::Restarts::new(input, options, settings)?));
    }
    create_with(input, options, settings)
}

/// [`create`] with `settings` in place of the preset's own: you can set every weight, start and constant the preset
/// would choose (`presets::settings` gives the preset's, to change). `settings.focus` and `settings.grouped` turn the
/// `ring` and `group` terms on with their rings and groups, whatever the preset.
///
/// `previous` with `pinned` is honoured where the descent alone draws the run (`stress` with its own term weights), in
/// 2D and 3D, read as `classic` reads them: the run starts from `previous` in the caller's coordinates, new nodes
/// placed as `classic` places them, pinned nodes keep their positions to the bit, and nothing grows, turns or centres
/// the layout.
///
/// # Errors
///
/// [`LayoutError::Unsupported`] for an option the 3D or built form ignores, for `previous` and `pinned` where another
/// term anneals after the descent, and for `previous` without `pinned`; as [`Warm::from_options`] for `previous` and `pinned`, and
/// [`LayoutError::OptionOutOfRange`] for a `start` beside `previous`;
/// [`LayoutError::LengthMismatch`] for given start positions of the wrong length; [`LayoutError::OptionOutOfRange`]
/// for a `main_node` past the node count, and for a `grouped` region that isn't a finite number above 0 or a gap that
/// isn't a finite number of 0 or more;
/// [`LayoutError::TooLarge`] for any other preset with `settings.focus` or `settings.grouped` in 2D from
/// [`PLANNED_LIMIT`] up (`focus` and `grouped` are built there), except under `detail: "full"`, which anneals them, for `springs` from the lower of `exact_below` and
/// `tuning.exact_cap` ([`EXACT_CAP`] unless set, at most 20,000) up (its repel term compares every pair), and for any preset past [`NODE_LIMIT`]
/// ([`DESCENT_LIMIT`] for `stress` under `detail: "auto"` with its own weights, and for `focus` and `grouped` in 3D or
/// built); as [`grouped::groups`] for a group
/// source the input lacks.
pub fn create_with(
    input: &GraphInput,
    options: &LayoutOptions,
    mut settings: presets::Settings,
) -> Result<Box<dyn Engine>> {
    let layout = options.preset.name_in(options.dimensions);
    let space = options.dimensions == kosmeo_core::Dimensions::Three;
    // focus and grouped count every crossing exactly, so from 1,000 nodes they are built as their 3D forms are, under
    // `auto` only: `full` anneals them at any size (Steven, 2026-12-10: no hidden engine switches)
    let full = options.detail == kosmeo_core::options::Detail::Full;
    let built = matches!(options.preset, Preset::Focus | Preset::Grouped)
        && !full
        && input.node_count > PLANNED_LIMIT;
    if let Some(option) = unsupported(options, space || built, holds(&settings, options, built)) {
        return Err(LayoutError::Unsupported { option, layout });
    }
    // Their rings and regions place the nodes, whatever the edges ask for
    if input.edge_lengths.is_some() && matches!(options.preset, Preset::Focus | Preset::Grouped) {
        return Err(LayoutError::Unsupported {
            option: "edge_lengths",
            layout,
        });
    }
    // Focus or group settings on another preset have no built form: a run would take minutes to hours
    let planned = settings.focus.is_some() || settings.grouped.is_some();
    if planned && !space && !built && !full && input.node_count > PLANNED_LIMIT {
        return Err(LayoutError::TooLarge {
            layout,
            node_count: input.node_count,
            limit: PLANNED_LIMIT,
        });
    }
    let placed = built || space && matches!(options.preset, Preset::Focus | Preset::Grouped);
    let limit = if placed {
        DESCENT_LIMIT
    } else {
        node_limit(options, &settings)
    };
    if input.node_count > limit {
        return Err(LayoutError::TooLarge {
            layout,
            node_count: input.node_count,
            limit,
        });
    }
    // springs repels every pair at every size, so it ends with the exact mode (a full run near 5,000 nodes takes hours)
    let exact = options.exact_below.min(options.tuning.exact_cap);
    if options.preset == Preset::Springs && input.node_count >= exact {
        return Err(LayoutError::TooLarge {
            layout,
            node_count: input.node_count,
            limit: exact.saturating_sub(1),
        });
    }
    if let Some(grouped) = &settings.grouped {
        // The group term divides by the region (a region of 0 makes its energy infinite or NaN), and a gap must be a
        // distance; checked before the built forms too
        let out = |option, value, range| LayoutError::OptionOutOfRange {
            option,
            value,
            range,
        };
        if !(grouped.region.is_finite() && grouped.region > 0.0) {
            return Err(out("region", grouped.region, "a finite number above 0"));
        }
        if !(grouped.gap.is_finite() && grouped.gap >= 0.0) {
            return Err(out("gap", grouped.gap, "a finite number, 0 or more"));
        }
    }
    // `orbit` is placed at create and `islands` steps `classic` runs (spec 3b, 2.7, 2.8), in 3D and as the built 2D
    // forms; `kosmeo`, `stress` and `springs` anneal their own energy in space
    if space || built {
        return match options.preset {
            Preset::Focus => orbit::create(input, options, &settings.focus.unwrap_or_default()),
            Preset::Grouped => {
                islands::create(input, options, &settings.grouped.unwrap_or_default())
            }
            _ => space::create(input, options, &settings),
        };
    }
    let exact_below = options.exact_below.min(options.tuning.exact_cap) as usize;
    let alone = descends(&settings, &weights(&settings, options));
    let tuning = tuning(options, input.node_count, alone);
    let prepared = Prepared::exact_below(input, exact_below, &tuning);
    let n = prepared.n();
    // `previous` and `pinned`, read as `classic` reads them; refused above where the descent doesn't draw alone
    let warm = Warm::from_options(options, n)?;
    if let Some(main) = options.main_node
        && main as usize >= n
    {
        return Err(LayoutError::OptionOutOfRange {
            option: "main_node",
            value: f64::from(main),
            range: "a node index below the node count",
        });
    }
    if let (Some(focus), Some(weight)) = (&mut settings.focus, options.ring_weight) {
        focus.weight = f64::from(weight);
    }
    if let (Some(grouped), Some(weight)) = (&mut settings.grouped, options.group_weight) {
        grouped.weight = f64::from(weight);
    }
    // Without edges there is nothing to untangle: the nodes start where they end, and the run is done at once
    let edgeless = input.edges.is_empty();
    // No nodes, no focus node to ring around
    let rings = settings.focus.filter(|_| n > 0).map(|chosen| {
        let focus = focus::focus_node(&prepared.graph, options.main_node);
        let rings = focus::rings(&prepared.graph, focus, options.focus_rings, chosen.on_ring);
        (rings, chosen)
    });
    let groups = settings
        .grouped
        .map(|chosen| {
            grouped::groups(input, &prepared.graph, &chosen).map(|groups| (groups, chosen))
        })
        .transpose()?;
    let weights = weights(&settings, options);
    let compactness = f64::from(options.compactness.unwrap_or(settings.compactness));
    let edge_length = f64::from(options.edge_length);
    // A computed start, grown to the target area so the run starts at its size
    let scaled = |mut p: Vec<Point>| {
        let target = min_area(&prepared, edge_length)
            * math::powf(options.tuning.area_range, 1.0 - compactness);
        let grow = (target / options.shape.area(&p).max(1e-9)).sqrt();
        for q in &mut p {
            *q = [q[0] * grow, q[1] * grow];
        }
        p
    };
    // `start: Auto`: the start and the area by the graph's size, and forests apart
    let auto = matches!(
        (&options.start, settings.start),
        (Start::Auto, _) | (Start::Preset, PresetStart::Auto)
    );
    let pick = (auto && n >= 2 && !edgeless && warm.is_none()).then(|| {
        if prepared.graph.is_forest() {
            (Area::Floor, Crossings::Held, "forest")
        } else if n < options.tuning.auto_band as usize {
            (Area::One, Crossings::Free, "size")
        } else {
            (Area::Floor, Crossings::Free, "size")
        }
    });
    let planar = || {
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
    };
    // The components a descent keeps together. A start of the caller's keeps its own arrangement
    let parts = if settings.descent && warm.is_none() && !matches!(options.start, Start::Given(_)) {
        prepared.graph.components()
    } else {
        Vec::new()
    };
    let pivot = || {
        let mut p = start::pivot_mds::pivot_mds(&prepared.graph, options.seed);
        start::parts::around(&mut p, &parts, 1.0);
        scaled(p)
    };
    // The classic start's use of a numeric budget, which the annealing then gets less of
    let mut bootstrap = None;
    let (start, started): (Vec<Point>, &'static str) = if let Some(warm) = &warm {
        // The run starts from `previous` in the caller's coordinates, new nodes placed as `classic` places them, at the
        // edge length the descent draws
        if options.start != Start::Preset {
            return Err(LayoutError::OptionOutOfRange {
                option: "start",
                value: f64::NAN,
                range: "unset with `previous`, which is the start",
            });
        }
        (
            warm.start(&prepared.graph, &prepared.boxes.radius, edge_length),
            "previous",
        )
    } else {
        match (&options.start, settings.start, &rings, &groups) {
            (Start::Given(flat), ..) => {
                if flat.len() != 2 * n {
                    return Err(LayoutError::LengthMismatch {
                        what: "start",
                        per: "coordinate, two per node",
                        expected: 2 * n,
                        got: flat.len(),
                    });
                }
                let given = flat
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|xy| [f64::from(xy[0]), f64::from(xy[1])])
                    .collect();
                (given, "given")
            }
            // A single node has nowhere to go but the origin
            _ if n < 2 => (vec![[0.0; 2]; n], "origin"),
            // From the band's edge up, classic's result: the force engine untangles at any size in seconds, and the floor
            // phase refines it
            _ if pick.is_some_and(|(area, crossings, _)| {
                area == Area::Floor && crossings == Crossings::Free
            }) =>
            {
                let classic = LayoutOptions {
                    seed: options.seed,
                    ..LayoutOptions::preset(Preset::Classic)
                };
                let (flat, spent) = classic_start(input, options.budget, classic)?;
                bootstrap = spent;
                let flat = flat.as_chunks::<2>().0;
                (flat.iter().map(|q| q.map(f64::from)).collect(), "classic")
            }
            _ if pick.is_some() => (planar(), "planar"),
            // Both are O(n + m) plus the pivot start, so they stay at any size
            (Start::Preset, PresetStart::Rings, Some((rings, chosen)), _) => (
                scaled(focus::start(&prepared.graph, rings, chosen.on_ring)),
                "rings",
            ),
            (Start::Preset, PresetStart::Groups, _, Some((groups, chosen))) => {
                // Without edges the pivot start is one line, and no run would spread a region's part of it
                let start = if edgeless {
                    kosmeo_core::geometry::spiral(n)
                        .iter()
                        .map(|q| q.map(|x| x / 10.0))
                        .collect()
                } else {
                    start::pivot_mds::pivot_mds(&prepared.graph, options.seed)
                };
                (scaled(grouped::start(groups, start, chosen)), "groups")
            }
            // The seed spiral, grown to the target area by the run's last scale step
            _ if edgeless => (scaled(kosmeo_core::geometry::spiral(n)), "spiral"),
            // The ring and group starts need their settings; without them, the pivot start
            (Start::Pivot, ..)
            | (Start::Preset, PresetStart::Pivot | PresetStart::Rings | PresetStart::Groups, ..) => {
                (pivot(), "pivot")
            }
            // From the exact limit up a preset's own start gives way to the pivot start (17.1); a chosen planar one stays
            (Start::Preset, ..) if n >= exact_below => (pivot(), "pivot"),
            (Start::Spectral, ..) | (Start::Preset, PresetStart::Spectral, ..) => (
                scaled(start::spectral::spectral(&prepared.graph)),
                "spectral",
            ),
            // In the lab's frame, not grown to the target: the scale steps take it there, as in the lab
            (Start::Planar | Start::Auto, ..)
            | (
                Start::Preset,
                PresetStart::Auto | PresetStart::Planar | PresetStart::PlainPlanar,
                ..,
            ) => (planar(), "planar"),
        }
    };
    // Nothing to descend without a pair, or with stress switched off
    let descent = (settings.descent && n >= 2 && !edgeless && weights.get(Term::Stress) > 0.0)
        .then(|| match &warm {
            // Pinned nodes take no step, and the result stays in the caller's coordinates
            Some(warm) => Sgd::held(
                &prepared.graph,
                &prepared.pairs,
                &start,
                warm.pinned.clone(),
                edge_length,
                options.seed,
                numeric(options.budget),
            ),
            None => Sgd::new(
                &prepared.graph,
                &prepared.pairs,
                &start,
                options.seed,
                numeric(options.budget),
            )
            .with_parts(parts),
        });
    let moves = if edgeless || descent.is_some() && plain(&settings, &weights) {
        0
    } else if options.budget == WorkBudget::Auto && !full && n >= presets::FEWER_MOVES_FROM {
        share_of(options.steps_per_node, settings.moves_share)
    } else {
        options.steps_per_node
    };
    // Built once, by the run's first start
    let mut scene = Scene::unbuilt(prepared, start, weights, options.shape, edge_length);
    scene.rings =
        rings.map(|(rings, chosen)| RingTerm::new(rings, chosen.weight, &scene.p, edge_length));
    scene.groups =
        groups.map(|(groups, chosen)| GroupTerm::new(groups, &chosen, &scene.p, scene.shape));
    scene.pinned = warm.map(|warm| warm.pinned);
    // From the exact limit up, the pivot start's runs (stress) take kosmeo's area plan there: the floor phase alone
    let large = settings.start == PresetStart::Pivot && n >= exact_below;
    let (area, crossings, reason) = pick.map_or(
        (
            if large || descent.is_some() {
                Area::Floor
            } else {
                Area::Schedule
            },
            Crossings::Free,
            None,
        ),
        |(area, crossings, reason)| (area, crossings, Some(reason)),
    );
    Ok(Box::new(
        Annealing::new(
            scene,
            descent,
            area,
            crossings,
            compactness,
            moves,
            f64::from(options.floor_cap),
            options.seed,
            Finish {
                project: options.project,
                clear: options.clear_overlaps,
                result_budget: options.result_budget,
                frame: options.frame.map(|frame| frame.map(f64::from)),
                push_cap: options.frame_push().map(f64::from),
                measures: options.measures.unwrap_or(options.frame.is_none()),
            },
            left(options.budget, bootstrap),
            // The cap bounds `auto` alone: a numeric budget is the caller's bound
            settings
                .work_cap
                .filter(|_| options.budget == WorkBudget::Auto),
        )
        .started(started, reason)
        .after(bootstrap),
    ))
}

/// This share of `moves`, rounded, at least one unless there are none.
fn share_of(moves: u32, share: f64) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a share of at most 1 of a u32"
    )]
    let shared = (f64::from(moves) * share).round() as u32;
    shared.max(1).min(moves)
}

/// The units of a numeric budget.
fn numeric(budget: WorkBudget) -> Option<u64> {
    match budget {
        WorkBudget::Auto => None,
        WorkBudget::Units(units) => Some(units),
    }
}

/// The units of a numeric budget left once the classic start spent its share.
fn left(budget: WorkBudget, spent: Option<BudgetUse>) -> Option<u64> {
    numeric(budget).map(|units| units.saturating_sub(spent.map_or(0, |spent| spent.units)))
}

/// `classic`'s layout of `input` as the start of a run on `budget`, and what it spent of a numeric one: that bounds
/// the whole call, so `classic` takes a fixed share of it and the annealing the rest.
fn classic_start(
    input: &GraphInput,
    budget: WorkBudget,
    mut classic: LayoutOptions,
) -> Result<(Vec<f32>, Option<BudgetUse>)> {
    if let Some(units) = numeric(budget) {
        classic.budget = WorkBudget::Units((units / BOOTSTRAP_SHARE).max(1));
    }
    let mut run = kosmeo_multilevel::create(input, &classic)?;
    while !run.step(1000).done {}
    let spent = run.budget().filter(|_| budget != WorkBudget::Auto);
    Ok((run.result().positions, spent))
}

/// Under a numeric budget, the classic start of `start: Auto` from the band's edge takes one unit in this many.
const BOOTSTRAP_SHARE: u64 = 4;

/// `start: Auto`'s band edge: below this many nodes the planar start and one phase, from it `classic`'s result and the
/// floor phase alone (forests apart).
pub const AUTO_BAND: u32 = kosmeo_core::options::Tuning::DEFAULT.auto_band;

pub use kosmeo_core::pairs::PLANNED_LIMIT;

/// The most nodes an annealed run takes (the top of the shared test ladder). Every pair's hop distance is kept only below
/// `LayoutOptions::exact_below` (1,000 unless set, at most `tuning.exact_cap`, [`EXACT_CAP`] unless set); from there up, edges plus pivots (design
/// 17.1), so memory stays linear up to the limit.
pub const NODE_LIMIT: u32 = 20_000;

/// The most nodes `stress` takes under `detail: "auto"`, where the descent is the whole run and grows with the nodes and
/// edges alone, and the built `focus` and `grouped`: the largest graph they were run on.
pub const DESCENT_LIMIT: u32 = 1_000_000;

/// The most nodes a run takes: [`DESCENT_LIMIT`] for one the descent alone draws under `detail: "auto"`, else
/// [`NODE_LIMIT`]. A term with another weight than the preset's is annealed after the descent, which takes too long there.
fn node_limit(options: &LayoutOptions, settings: &presets::Settings) -> u32 {
    let auto = options.detail == kosmeo_core::options::Detail::Auto;
    if auto && descends(settings, &weights(settings, options)) {
        DESCENT_LIMIT
    } else {
        NODE_LIMIT
    }
}

/// Whether the descent alone draws the run.
fn descends(settings: &presets::Settings, weights: &Weights) -> bool {
    settings.descent && weights.get(Term::Stress) > 0.0 && plain(settings, weights)
}

/// Below this many nodes a run the descent alone draws has more pivots: as many times `tuning.pivots` as the graph is
/// smaller, so a round goes over as many pairs. On nine graphs of 1,000 to 8,000 nodes (2026-12-14) that gives 17 %
/// fewer crossings and 32 % fewer nodes on edges for half again the time; every pair gives 15 % and 36 % for four times.
const MORE_PIVOTS_BELOW: u32 = 10_000;

/// The constants of a run on `nodes`, `alone` when the descent draws it: with the pivots for that many.
pub(crate) fn tuning(
    options: &LayoutOptions,
    nodes: u32,
    alone: bool,
) -> kosmeo_core::options::Tuning {
    let mut tuning = options.tuning;
    if alone && nodes > 0 {
        tuning.pivots =
            (tuning.pivots.saturating_mul(MORE_PIVOTS_BELOW) / nodes).max(tuning.pivots);
    }
    tuning
}

pub use kosmeo_core::pairs::EXACT_CAP;

/// The weights of a layout: the defaults, the preset's dials and raw weights, then the caller's dials (relative to
/// the preset's weight) and raw weights.
fn weights(settings: &presets::Settings, options: &LayoutOptions) -> Weights {
    Weights::default()
        .dials(&settings.dials)
        .raw(&settings.weights)
        .dials(&options.dials)
        .raw(&options.term_weights)
}

/// Whether `previous` and `pinned` are honoured: where the descent alone draws the run (another term's weight anneals
/// after it, which keeps no caller's frame), in the plane and in space, never on the built forms or with rings or
/// groups.
fn holds(settings: &presets::Settings, options: &LayoutOptions, built: bool) -> bool {
    let weights = weights(settings, options);
    let own = !built && settings.focus.is_none() && settings.grouped.is_none();
    own && match options.dimensions {
        kosmeo_core::Dimensions::Two => descends(settings, &weights),
        kosmeo_core::Dimensions::Three => {
            settings.descent && weights.get(Term::Stress) > 0.0 && space::plain(settings, options)
        }
    }
}

/// Whether every term but `stress` has the preset's own weight: the descent then leaves the annealing nothing to do.
fn plain(settings: &presets::Settings, weights: &Weights) -> bool {
    let own = crate::weights(settings, &LayoutOptions::default());
    Term::ALL
        .iter()
        .all(|&term| term == Term::Stress || weights.get(term) == own.get(term))
}

/// The first option set that this engine doesn't honour yet: `previous` and `pinned` where the run doesn't hold them
/// (`holds`), and `previous` without `pinned`. The 3D forms and the built 2D `focus` and `grouped` (`formed`) also refuse what has no meaning there
/// (spec 3b, 2.1): a frame, a given start, the term weights and the plane's packing options.
fn unsupported(options: &LayoutOptions, formed: bool, holds: bool) -> Option<&'static str> {
    use kosmeo_core::{Hide, Place, Switch};
    let space = formed;
    [
        // `previous` with `pinned` only: without pins the runs stay as they were (an open view under `hide` stays still)
        (
            "previous",
            options.previous.is_some() && !(holds && options.pinned.is_some()),
        ),
        ("pinned", options.pinned.is_some() && !holds),
        ("anchor", options.anchor.is_some()),
        // Only focus has a main node of its own; the others take the top node by PageRank
        (
            "main_node",
            options.main_node.is_some() && options.preset != Preset::Focus,
        ),
        ("hide", options.hide != Hide::None),
        ("max_iterations", options.max_iterations.is_some()),
        ("frame", space && options.frame.is_some()),
        // Placing only the new nodes is `classic`'s
        ("place", options.place == Place::New),
        ("start", space && options.start != Start::Preset),
        ("ring_weight", space && options.ring_weight.is_some()),
        ("group_weight", space && options.group_weight.is_some()),
        (
            "leaf_stacking",
            space && options.leaf_stacking == Switch::On,
        ),
        ("block_width", space && options.block_width.is_some()),
        ("subtree_rows", space && options.subtree_rows == Switch::On),
        ("band_width", space && options.band_width.is_some()),
    ]
    .into_iter()
    .find_map(|(option, set)| set.then_some(option))
}

#[cfg(test)]
mod tests {
    use kosmeo_core::pairs::EXACT_BELOW;
    use kosmeo_core::{Hide, Term};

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
        assert_eq!(dial(Preset::Springs, Term::Repel), 2380.0);
        // A term the preset switched off stays off; a raw weight turns it on
        assert_eq!(dial(Preset::Stress, Term::Cross), 0.0);
        let springs = presets::settings(Preset::Springs).unwrap();
        let own = weights(&springs, &LayoutOptions::preset(Preset::Springs));
        assert!((dial(Preset::Springs, Term::Length) - own.get(Term::Length)).abs() < 1e-6);
    }

    #[test]
    fn springs_resolves_to_the_labs_spectral_springs_weights() {
        let settings = presets::settings(Preset::Springs).unwrap();
        assert_eq!(settings.start, presets::PresetStart::Spectral);
        assert_eq!(settings.compactness, 0.3);
        let w = weights(&settings, &LayoutOptions::preset(Preset::Springs));
        assert_eq!(w.get(Term::Stress), 0.0);
        assert!((w.get(Term::Length) - 335.0).abs() < 1e-6);
        assert_eq!(w.get(Term::Repel), 2380.0);
        assert_eq!(w.get(Term::Cross), 10720.0);
        // A stress dial leaves it off; a raw stress weight turns it on
        let dialled = LayoutOptions {
            dials: vec![(Term::Stress, 0.5)],
            ..LayoutOptions::preset(Preset::Springs)
        };
        assert_eq!(weights(&settings, &dialled).get(Term::Stress), 0.0);
    }

    #[test]
    fn options_this_engine_ignores_are_refused() {
        let input = GraphInput::new(2, vec![[0, 1]]);
        let base = || LayoutOptions::preset(Preset::Kosmeo);
        let cases = [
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
                    layout: "kosmeo"
                })
            );
        }
    }

    #[test]
    fn pins_are_honoured_where_the_descent_alone_draws() {
        use kosmeo_core::{Dimensions, Place};
        let input = GraphInput::new(3, vec![[0, 1], [1, 2]]);
        let stress = || LayoutOptions {
            previous: Some(vec![0.0, 0.0, 1.0, 0.0, 2.0, 0.0]),
            pinned: Some(vec![true, false, false]),
            ..LayoutOptions::preset(Preset::Stress)
        };
        assert!(create(&input, &stress()).is_ok());
        // A stress weight of its own still leaves the descent alone
        assert!(
            create(
                &input,
                &LayoutOptions {
                    term_weights: vec![(Term::Stress, 2.0)],
                    ..stress()
                }
            )
            .is_ok()
        );
        for (options, option, layout) in [
            (
                LayoutOptions {
                    term_weights: vec![(Term::Node, 50.0)],
                    ..stress()
                },
                "previous",
                "stress",
            ),
            (
                LayoutOptions {
                    previous: None,
                    pinned: Some(vec![false; 3]),
                    term_weights: vec![(Term::Node, 50.0)],
                    ..stress()
                },
                "pinned",
                "stress",
            ),
            (
                LayoutOptions {
                    pinned: None,
                    ..stress()
                },
                "previous",
                "stress",
            ),
            (
                LayoutOptions {
                    place: Place::New,
                    ..stress()
                },
                "place",
                "stress",
            ),
            (
                LayoutOptions {
                    anchor: Some(0),
                    ..stress()
                },
                "anchor",
                "stress",
            ),
            (
                LayoutOptions {
                    preset: Preset::Springs,
                    ..stress()
                },
                "previous",
                "springs",
            ),
            (
                LayoutOptions {
                    dimensions: Dimensions::Three,
                    previous: Some(vec![0.0; 9]),
                    term_weights: vec![(Term::Node, 50.0)],
                    ..stress()
                },
                "previous",
                "stress",
            ),
        ] {
            assert_eq!(
                create(&input, &options).err(),
                Some(LayoutError::Unsupported { option, layout })
            );
        }
        assert!(matches!(
            create(
                &input,
                &LayoutOptions {
                    start: Start::Given(vec![0.0; 6]),
                    ..stress()
                }
            )
            .err(),
            Some(LayoutError::OptionOutOfRange {
                option: "start",
                ..
            })
        ));
        let pinned_new = LayoutOptions {
            previous: Some(vec![0.0, 0.0, f32::NAN, f32::NAN, 2.0, 0.0]),
            pinned: Some(vec![false, true, false]),
            ..stress()
        };
        assert_eq!(
            create(&input, &pinned_new).err(),
            Some(LayoutError::NoPrevious {
                option: "pinned",
                node: 1
            })
        );
    }

    #[test]
    fn springs_is_refused_from_the_exact_limit_up() {
        let options = |exact_below| LayoutOptions {
            exact_below,
            ..LayoutOptions::preset(Preset::Springs)
        };
        let too_large = |node_count, limit| {
            Some(LayoutError::TooLarge {
                layout: "springs",
                node_count,
                limit,
            })
        };
        let at = |n| GraphInput::new(n, Vec::new());
        assert_eq!(
            create(&at(1_000), &options(1_000)).err(),
            too_large(1_000, 999)
        );
        // The exact mode's cap holds whatever exact_below says
        assert_eq!(
            create(&at(EXACT_CAP), &options(20_000)).err(),
            too_large(EXACT_CAP, EXACT_CAP - 1)
        );
        assert!(create(&at(20), &options(21)).is_ok());
        assert_eq!(create(&at(21), &options(21)).err(), too_large(21, 20));
    }

    #[test]
    fn a_graph_past_the_node_limit_is_refused_before_any_allocation() {
        let input = GraphInput::new(NODE_LIMIT + 1, Vec::new());
        assert_eq!(
            create(&input, &LayoutOptions::preset(Preset::Kosmeo)).err(),
            Some(LayoutError::TooLarge {
                layout: "kosmeo",
                node_count: NODE_LIMIT + 1,
                limit: NODE_LIMIT
            })
        );
    }

    #[test]
    fn only_the_descent_alone_goes_past_the_node_limit_and_only_under_auto() {
        use kosmeo_core::options::Detail;
        let limit = |options: LayoutOptions, nodes| {
            let input = GraphInput::new(nodes, Vec::new());
            match create(&input, &options).err() {
                Some(LayoutError::TooLarge { limit, .. }) => Some(limit),
                None => None,
                Some(other) => panic!("{other}"),
            }
        };
        let stress = || LayoutOptions::preset(Preset::Stress);
        for dimensions in [kosmeo_core::Dimensions::Two, kosmeo_core::Dimensions::Three] {
            let auto = LayoutOptions {
                dimensions,
                ..stress()
            };
            assert_eq!(limit(auto.clone(), NODE_LIMIT + 1), None);
            assert_eq!(limit(auto, DESCENT_LIMIT + 1), Some(DESCENT_LIMIT));
        }
        let full = LayoutOptions {
            detail: Detail::Full,
            ..stress()
        };
        // Another term's weight brings the annealing back, and without stress nothing descends
        let crossing = LayoutOptions {
            term_weights: vec![(Term::Cross, 100.0)],
            ..stress()
        };
        let unstressed = LayoutOptions {
            term_weights: vec![(Term::Stress, 0.0)],
            ..stress()
        };
        for options in [full, crossing, unstressed] {
            assert_eq!(limit(options, NODE_LIMIT + 1), Some(NODE_LIMIT));
        }
        // Built, `focus` and `grouped` anneal nothing either
        for preset in [Preset::Focus, Preset::Grouped] {
            let built = || LayoutOptions::preset(preset);
            let space = LayoutOptions {
                dimensions: kosmeo_core::Dimensions::Three,
                ..built()
            };
            for options in [built(), space] {
                assert_eq!(limit(options.clone(), NODE_LIMIT + 1), None);
                assert_eq!(limit(options, DESCENT_LIMIT + 1), Some(DESCENT_LIMIT));
            }
            let annealed = LayoutOptions {
                detail: Detail::Full,
                ..built()
            };
            assert_eq!(limit(annealed, NODE_LIMIT + 1), Some(NODE_LIMIT));
        }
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

    /// The start positions of `kosmeo`, its own start set to `own`, on a 30-node graph with this `exact_below` and
    /// start.
    fn start_at(own: PresetStart, exact_below: u32, start: Start) -> Vec<f32> {
        let input = GraphInput::new(30, kosmeo_test_graphs::gnm(30, 60));
        let options = LayoutOptions {
            exact_below,
            start,
            ..LayoutOptions::preset(Preset::Kosmeo)
        };
        let settings = presets::Settings {
            start: own,
            ..presets::settings(Preset::Kosmeo).unwrap()
        };
        create_with(&input, &options, settings)
            .unwrap()
            .positions()
            .to_vec()
    }

    #[test]
    fn the_preset_start_gives_way_to_the_pivot_start_from_exact_below() {
        let at = |exact_below, start| start_at(PresetStart::Planar, exact_below, start);
        assert_eq!(at(10, Start::Preset), at(10, Start::Pivot));
        assert_ne!(at(1_000, Start::Preset), at(1_000, Start::Pivot));
    }

    #[test]
    fn kosmeos_auto_start_follows_the_band_not_exact_below() {
        // 30 nodes sit below the band, so the start is the planar one whatever exact_below says
        let at = |exact_below, start| start_at(PresetStart::Auto, exact_below, start);
        assert_eq!(at(10, Start::Preset), at(10, Start::Planar));
        assert_ne!(at(10, Start::Preset), at(10, Start::Pivot));
    }

    #[test]
    fn stress_keeps_one_area_on_both_sides_of_exact_below() {
        let input = GraphInput::new(60, kosmeo_test_graphs::gnm(60, 120));
        let area = |exact_below| {
            let options = LayoutOptions {
                exact_below,
                steps_per_node: 2,
                ..LayoutOptions::preset(Preset::Stress)
            };
            let mut run = create(&input, &options).unwrap();
            while !run.step(1_000).done {}
            run.result().chosen.area
        };
        assert_eq!(area(60), Some("floor"));
        assert_eq!(area(61), Some("floor"));
    }

    #[test]
    fn the_exact_mode_ends_at_its_cap_whatever_exact_below_says() {
        // Above EXACT_CAP nodes the start is the pivot one, so the pairs are the approximate ones too
        let n = EXACT_CAP + 1;
        let input = GraphInput::new(n, kosmeo_test_graphs::gnm(n, 2 * n));
        let start = |start| {
            let options = LayoutOptions {
                exact_below: 20_000,
                start,
                ..LayoutOptions::preset(Preset::Kosmeo)
            };
            let settings = presets::Settings {
                start: PresetStart::Planar,
                ..presets::settings(Preset::Kosmeo).unwrap()
            };
            create_with(&input, &options, settings)
                .unwrap()
                .positions()
                .to_vec()
        };
        assert_eq!(start(Start::Preset), start(Start::Pivot));
    }

    #[test]
    fn an_explicit_planar_start_stays_planar_from_exact_below() {
        let at = |exact_below| start_at(PresetStart::Auto, exact_below, Start::Planar);
        assert_eq!(at(10), at(1_000));
    }

    #[test]
    fn a_run_stopped_early_comes_back_clean_and_says_so() {
        let n = 1_000;
        let input = GraphInput::new(n, kosmeo_test_graphs::gnm(n, n * 5 / 2));
        let mut classic =
            kosmeo_multilevel::create(&input, &LayoutOptions::preset(Preset::Classic)).unwrap();
        while !classic.step(1_000).done {}
        let classic = classic.result().measures.crossings;
        // At 1 % the guard is what keeps it at classic's; at 10 % the run has moved on
        for at in [0.01_f32, 0.1] {
            let mut run = create(&input, &LayoutOptions::preset(Preset::Kosmeo)).unwrap();
            while run.progress().fraction < at {
                run.step(100);
            }
            run.finish();
            assert!(run.step(1).done, "a finished run is done");
            let stopped = run.result();
            assert_eq!(stopped.measures.node_overlaps, 0, "at {at}");
            assert!(
                stopped.measures.crossings <= classic,
                "at {at}: {} against classic's {classic}",
                stopped.measures.crossings
            );
            let fraction = stopped.chosen.stopped.expect("reported");
            assert!((at..at + 0.05).contains(&fraction), "at {at}: {fraction}");
            assert_eq!(
                run.positions(),
                &stopped.positions[..],
                "the last frame is the result"
            );
        }
    }

    #[test]
    fn a_run_stopped_with_more_crossings_than_its_classic_start_returns_the_start() {
        // A 20 x 20 grid: classic draws it without crossings, and 200 moves into the hot start one has appeared
        let w = 20_u32;
        let mut edges = Vec::new();
        for v in 0..w * w {
            if v % w + 1 < w {
                edges.push([v, v + 1]);
            }
            if v + w < w * w {
                edges.push([v, v + w]);
            }
        }
        let input = GraphInput::new(w * w, edges.clone());
        let count = |flat: &[f32]| {
            let p: Vec<Point> = flat
                .as_chunks::<2>()
                .0
                .iter()
                .map(|q| [f64::from(q[0]), f64::from(q[1])])
                .collect();
            kosmeo_core::measure::crossings(
                &p,
                &edges,
                &mut kosmeo_core::budget::Budget::unlimited(),
            )
            .unwrap()
        };
        let mut classic =
            kosmeo_multilevel::create(&input, &LayoutOptions::preset(Preset::Classic)).unwrap();
        while !classic.step(1_000).done {}
        let start = classic.result().measures.crossings;
        let mut run = create(&input, &LayoutOptions::preset(Preset::Kosmeo)).unwrap();
        run.step(200);
        assert!(
            count(run.positions()) > start,
            "the stopped layout crosses more than the start"
        );
        run.finish();
        let result = run.result();
        assert_eq!(result.chosen.start, Some("classic"));
        assert_eq!(result.measures.crossings, start);
        assert_eq!(count(&result.positions), start);
    }

    /// `preset` on gnm(60, 240) for 40 moves per node with this cap on its work, run to the end.
    fn capped(work_cap: Option<u64>, options: LayoutOptions) -> kosmeo_core::LayoutResult {
        let input = GraphInput::new(60, kosmeo_test_graphs::gnm(60, 240));
        let settings = presets::Settings {
            work_cap,
            ..presets::settings(options.preset).unwrap()
        };
        let options = LayoutOptions {
            steps_per_node: 40,
            ..options
        };
        let mut run = create_with(&input, &options, settings).unwrap();
        let mut last = 0.0;
        loop {
            let step = run.step(10);
            assert!(step.fraction >= last, "{} after {last}", step.fraction);
            last = step.fraction;
            if step.done {
                return run.result();
            }
        }
    }

    #[test]
    fn a_run_past_its_cap_skips_moves_and_ends_by_it() {
        for preset in [
            Preset::Kosmeo,
            Preset::Springs,
            Preset::Focus,
            Preset::Grouped,
        ] {
            let auto = || LayoutOptions::preset(preset);
            let free = capped(None, auto());
            let full = free.chosen.budget.unwrap();
            assert!(full.auto && !full.cut && full.units == full.planned);
            assert_eq!(free.chosen.crossing_work, None);
            // Within its cap a run is the one without a cap, and reports what its moves took
            let wide = capped(Some(u64::MAX), auto());
            assert_eq!(wide.positions, free.positions, "{preset:?}");
            let work = wide.chosen.crossing_work.unwrap() * full.units;
            let fits = capped(Some(2 * work), auto());
            assert_eq!(fits.positions, free.positions, "{preset:?}");
            // Past it, fewer moves of the same plan, and it says so
            let cap = work / 2;
            let cut = capped(Some(cap), auto());
            let used = cut.chosen.budget.unwrap();
            assert!(used.auto && used.cut, "{preset:?}: {used:?}");
            assert_eq!(used.planned, full.planned);
            assert!(used.units < full.units * 3 / 4, "{preset:?}: {used:?}");
            // What it did stays under the cap, but for the last move and the room checks at the end
            let did = cut.chosen.crossing_work.unwrap() * used.units;
            assert!(
                did > cap / 2 && did < cap * 5 / 4,
                "{preset:?}: {did} of {cap}"
            );
            // Counted, never timed: the same every run
            assert_eq!(capped(Some(cap), auto()), cut);
        }
    }

    #[test]
    fn the_cap_and_a_number_budget_bound_a_run_in_space() {
        for preset in [Preset::Kosmeo, Preset::Springs, Preset::Stress] {
            let on = |cap, budget| {
                let options = LayoutOptions {
                    dimensions: kosmeo_core::Dimensions::Three,
                    budget,
                    // `stress` anneals only when a term it doesn't descend on weighs other than the preset's
                    term_weights: vec![(Term::Length, 3.0)],
                    ..LayoutOptions::preset(preset)
                };
                capped(cap, options)
            };
            let free = on(None, WorkBudget::Auto);
            let full = free.chosen.budget.unwrap();
            assert!(full.auto && !full.cut, "{preset:?}: {full:?}");
            let wide = on(Some(u64::MAX), WorkBudget::Auto);
            assert_eq!(wide.positions, free.positions, "{preset:?}");
            let cut = on(Some(1), WorkBudget::Auto).chosen.budget.unwrap();
            assert!(cut.auto && cut.cut, "{preset:?}: {cut:?}");
            assert!(cut.units < full.units, "{preset:?}: {cut:?} of {full:?}");
            // A number is the caller's bound: kept to, whatever the cap
            let units = full.units / 2;
            let numeric = on(Some(1), WorkBudget::Units(units));
            let used = numeric.chosen.budget.unwrap();
            assert!(used.cut && !used.auto, "{preset:?}: {used:?}");
            // One iteration of the force engine, or one batch of the descent, may pass it
            assert!(
                used.units <= units + 60 * 60 && used.units * 4 > units,
                "{preset:?}: {used:?} of {units}"
            );
            assert_eq!(
                numeric.positions,
                on(None, WorkBudget::Units(units)).positions,
                "{preset:?}"
            );
        }
    }

    #[test]
    fn a_number_budget_is_never_cut_by_the_cap() {
        let numeric = || LayoutOptions {
            budget: WorkBudget::Units(1_000),
            ..LayoutOptions::preset(Preset::Springs)
        };
        let bound = capped(Some(1), numeric());
        assert_eq!(bound.positions, capped(None, numeric()).positions);
        assert_eq!(bound.chosen.crossing_work, None);
    }

    /// What `preset` plans and draws on gnm(60, 120) with these options.
    fn drawn(preset: Preset, options: LayoutOptions) -> kosmeo_core::LayoutResult {
        let input = GraphInput::new(60, kosmeo_test_graphs::gnm(60, 120));
        let options = LayoutOptions { preset, ..options };
        let mut run = create(&input, &options).unwrap();
        while !run.step(10_000).done {}
        run.result()
    }

    #[test]
    fn focus_makes_a_quarter_and_springs_half_of_the_moves_under_auto() {
        for (preset, share) in [
            (Preset::Kosmeo, 1),
            (Preset::Grouped, 1),
            (Preset::Springs, 2),
            (Preset::Focus, 4),
        ] {
            let full = LayoutOptions {
                detail: kosmeo_core::options::Detail::Full,
                ..LayoutOptions::default()
            };

            let all = drawn(preset, full).chosen.budget.unwrap();
            let auto = drawn(preset, LayoutOptions::default())
                .chosen
                .budget
                .unwrap();

            assert_eq!(auto.planned * share, all.planned, "{preset:?}");
            assert!(auto.auto && !auto.cut, "{preset:?}: {auto:?}");
        }
    }

    #[test]
    fn focus_and_springs_make_every_move_below_50_nodes() {
        for preset in [Preset::Springs, Preset::Focus] {
            for (nodes, share) in [
                (49, 1.0),
                (50, presets::settings(preset).unwrap().moves_share),
            ] {
                let input = GraphInput::new(nodes, kosmeo_test_graphs::gnm(nodes, 60));

                let run = create(&input, &LayoutOptions::preset(preset)).unwrap();

                let planned = run.budget().unwrap().planned as f64;
                assert_eq!(
                    planned,
                    1_300.0 * f64::from(nodes) * share,
                    "{preset:?} on {nodes}"
                );
            }
        }
    }

    #[test]
    fn a_number_budget_for_every_move_draws_as_full_detail_does() {
        for preset in [Preset::Springs, Preset::Focus] {
            let full = drawn(
                preset,
                LayoutOptions {
                    detail: kosmeo_core::options::Detail::Full,
                    ..LayoutOptions::default()
                },
            );

            let units = full.chosen.budget.unwrap().planned;
            let number = drawn(
                preset,
                LayoutOptions {
                    budget: WorkBudget::Units(units),
                    ..LayoutOptions::default()
                },
            );

            assert_eq!(number.positions, full.positions, "{preset:?}");
        }
    }

    #[test]
    fn every_energy_preset_has_a_cap() {
        for preset in [
            Preset::Kosmeo,
            Preset::Springs,
            Preset::Stress,
            Preset::Focus,
            Preset::Grouped,
        ] {
            let settings = presets::settings(preset).unwrap();
            assert!(settings.work_cap.is_some(), "{preset:?}");
        }
    }

    #[test]
    fn a_run_nobody_stops_is_not_reported_stopped_and_finish_after_done_changes_nothing() {
        let input = GraphInput::new(30, kosmeo_test_graphs::gnm(30, 60));
        let mut run = create(&input, &LayoutOptions::preset(Preset::Kosmeo)).unwrap();
        while !run.step(1_000).done {}
        let done = run.result();
        assert_eq!(done.chosen.stopped, None);
        run.finish();
        assert_eq!(run.result(), done);
    }

    #[test]
    fn a_budget_of_units_bounds_the_classic_start_too() {
        let (n, m) = (60, 120);
        let input = GraphInput::new(n, kosmeo_test_graphs::gnm(n, m));
        let units = 4_000;
        let options = LayoutOptions {
            budget: kosmeo_core::WorkBudget::Units(units),
            ..LayoutOptions::preset(Preset::Kosmeo)
        };
        let mut run = create(&input, &options).unwrap();
        while !run.step(1000).done {}
        let chosen = run.result().chosen;
        assert_eq!(chosen.start, Some("classic"));
        let spent = chosen.budget.unwrap();
        // The force engine may pass its share by the one iteration that crossed it: at most a unit per node and edge
        assert!(
            spent.cut && spent.units <= units + u64::from(n) + m as u64,
            "{spent:?}"
        );
    }

    #[test]
    fn a_forest_keeps_no_move_that_adds_a_crossing_with_the_crossing_terms_off() {
        // A tree with parents spread over the earlier nodes, so moves have crossings to make
        let edges: Vec<[u32; 2]> = (1..60_u32).map(|v| [(v * 7 + 3) % v, v]).collect();
        let input = GraphInput::new(60, edges);
        let options = LayoutOptions {
            term_weights: vec![
                (Term::Cross, 0.0),
                (Term::CrossAngle, 0.0),
                (Term::EdgeEdge, 0.0),
            ],
            ..LayoutOptions::preset(Preset::Kosmeo)
        };
        let mut run = create(&input, &options).unwrap();
        while !run.step(1_000).done {}
        assert_eq!(run.result().measures.crossings, 0);
    }

    #[test]
    fn stress_draws_a_path_longer_than_the_hop_tables_count() {
        let n = 70_000;
        let input = GraphInput::new(n, (1..n).map(|v| [v - 1, v]).collect());
        let mut options = LayoutOptions::preset(Preset::Stress);
        options.tuning.pivots = 8;
        let mut run = create(&input, &options).unwrap();
        while !run.step(1_000).done {}
        let p = run.result().positions;
        // Farther along the path is farther apart drawn, past 65,534 hops too
        let far = [10_000, 30_000, 50_000, 69_999].map(|v: usize| {
            let [x, y] = [p[2 * v] - p[0], p[2 * v + 1] - p[1]];
            x * x + y * y
        });
        assert!(far.is_sorted(), "{far:?}");
    }

    #[test]
    fn stress_is_measured_from_more_pivots_on_a_smaller_graph() {
        use kosmeo_core::engine::Job;
        let pivots = |nodes: u32, change: &dyn Fn(&mut LayoutOptions)| {
            let input = GraphInput::new(nodes, (1..nodes).map(|v| [v / 2, v]).collect());
            let mut options = LayoutOptions::preset(Preset::Stress);
            change(&mut options);
            match create(&input, &options).unwrap().take_level(0) {
                Some(Job::Descent(job)) => job.pivots.len(),
                other => panic!("{other:?}"),
            }
        };
        for (nodes, want) in [(1_000, 500), (4_000, 125), (10_000, 50), (12_000, 50)] {
            assert_eq!(pivots(nodes, &|_| ()), want, "{nodes} nodes");
        }
        assert_eq!(
            pivots(4_000, &|o| o.dimensions = kosmeo_core::Dimensions::Three),
            125
        );
        assert_eq!(pivots(4_000, &|o| o.tuning.pivots = 10), 25);
        // The annealing goes over a node's pairs at every move
        let lengths = |o: &mut LayoutOptions| o.term_weights = vec![(Term::Length, 2_000.0)];
        assert_eq!(pivots(4_000, &lengths), 50);
    }

    #[test]
    fn the_planned_limit_sits_just_below_the_exact_limit() {
        assert_eq!(PLANNED_LIMIT as usize + 1, EXACT_BELOW);
    }

    #[test]
    fn another_engines_preset_is_not_drawn_here() {
        let input = GraphInput::new(2, vec![[0, 1]]);
        let result = create(&input, &LayoutOptions::preset(Preset::Tree));
        assert_eq!(
            result.err(),
            Some(LayoutError::NotImplemented { layout: "tree" })
        );
    }
}
