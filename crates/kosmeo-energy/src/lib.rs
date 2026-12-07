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
pub mod terms;
pub mod weights;

use kosmeo_core::geometry::Point;
use kosmeo_core::math;
use kosmeo_core::{
    BudgetUse, CrossingSample, Engine, GraphInput, LayoutError, LayoutOptions, Preset, Result,
    Start, WorkBudget,
};

use crate::optimise::anneal::{Annealing, Area, Crossings, Finish, WorkCap, min_area};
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
/// # Errors
///
/// [`LayoutError::Unsupported`] for an option the 3D or built form ignores (a `crossing_sample` count among them);
/// [`LayoutError::LengthMismatch`] for given start positions of the wrong length; [`LayoutError::OptionOutOfRange`]
/// for a `main_node` past the node count, and for a `grouped` region that isn't a finite number above 0 or a gap that
/// isn't a finite number of 0 or more;
/// [`LayoutError::TooLarge`] for any other preset with `settings.focus` or `settings.grouped` in 2D from
/// [`PLANNED_LIMIT`] up (`focus` and `grouped` are built there), for `springs` from the lower of `exact_below` and
/// `tuning.exact_cap` ([`EXACT_CAP`] unless set, at most 20,000) up (its repel term compares every pair), and for any preset past [`NODE_LIMIT`]; as [`grouped::groups`] for a group
/// source the input lacks.
pub fn create_with(
    input: &GraphInput,
    options: &LayoutOptions,
    mut settings: presets::Settings,
) -> Result<Box<dyn Engine>> {
    let layout = options.preset.name_in(options.dimensions);
    let space = options.dimensions == kosmeo_core::Dimensions::Three;
    // focus and grouped count every crossing exactly, so from 1,000 nodes they are built as their 3D forms are
    let built = matches!(options.preset, Preset::Focus | Preset::Grouped)
        && input.node_count > PLANNED_LIMIT;
    if let Some(option) = unsupported(options, space || built) {
        return Err(LayoutError::Unsupported { option, layout });
    }
    // Focus or group settings on another preset have no built form: a run would take minutes to hours
    let planned = settings.focus.is_some() || settings.grouped.is_some();
    if planned && !space && !built && input.node_count > PLANNED_LIMIT {
        return Err(LayoutError::TooLarge {
            layout,
            node_count: input.node_count,
            limit: PLANNED_LIMIT,
        });
    }
    if input.node_count > NODE_LIMIT {
        return Err(LayoutError::TooLarge {
            layout,
            node_count: input.node_count,
            limit: NODE_LIMIT,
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
    let prepared = Prepared::exact_below(input, exact_below, &options.tuning);
    let n = prepared.n();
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
    let pick = (auto && n >= 2 && !edgeless).then(|| {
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
    // The classic start's use of a numeric budget, which the annealing then gets less of
    let mut bootstrap = None;
    let (start, started): (Vec<Point>, &'static str) = match (
        &options.start,
        settings.start,
        &rings,
        &groups,
    ) {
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
                // A numeric budget bounds the whole call: classic takes a fixed share, the annealing the rest
                budget: match options.budget {
                    WorkBudget::Units(units) => WorkBudget::Units((units / BOOTSTRAP_SHARE).max(1)),
                    WorkBudget::Auto => WorkBudget::Auto,
                },
                ..LayoutOptions::preset(Preset::Classic)
            };
            let mut run = kosmeo_multilevel::create(input, &classic)?;
            while !run.step(1000).done {}
            bootstrap = run.budget().filter(|_| classic.budget != WorkBudget::Auto);
            let p = run
                .result()
                .positions
                .as_chunks::<2>()
                .0
                .iter()
                .map(|xy| [f64::from(xy[0]), f64::from(xy[1])])
                .collect();
            (p, "classic")
        }
        _ if pick.is_some() => (planar(), "planar"),
        // Both are O(n + m) plus the pivot start, so they stay at any size
        (Start::Preset, PresetStart::Rings, Some((rings, _)), _) => {
            (scaled(focus::start(&prepared.graph, rings)), "rings")
        }
        (Start::Preset, PresetStart::Groups, _, Some((groups, chosen))) => {
            let pivot = start::pivot_mds::pivot_mds(&prepared.graph, options.seed);
            (scaled(grouped::start(groups, pivot, chosen)), "groups")
        }
        // The seed spiral, grown to the target area by the run's last scale step
        _ if edgeless => (scaled(kosmeo_core::geometry::spiral(n)), "spiral"),
        // The ring and group starts need their settings; without them, the pivot start
        (Start::Pivot, ..)
        | (Start::Preset, PresetStart::Pivot | PresetStart::Rings | PresetStart::Groups, ..) => (
            scaled(start::pivot_mds::pivot_mds(&prepared.graph, options.seed)),
            "pivot",
        ),
        // From the exact limit up a preset's own start gives way to the pivot start (17.1); a chosen planar one stays
        (Start::Preset, ..) if n >= exact_below => (
            scaled(start::pivot_mds::pivot_mds(&prepared.graph, options.seed)),
            "pivot",
        ),
        (Start::Spectral, ..) | (Start::Preset, PresetStart::Spectral, ..) => (
            scaled(start::spectral::spectral(&prepared.graph)),
            "spectral",
        ),
        // In the lab's frame, not grown to the target: the scale steps take it there, as in the lab
        (Start::Planar | Start::Auto, ..)
        | (Start::Preset, PresetStart::Auto | PresetStart::Planar | PresetStart::PlainPlanar, ..) => {
            (planar(), "planar")
        }
    };
    // Built once below: dense when it samples, exact otherwise
    let mut scene = Scene::unbuilt(prepared, start, weights, options.shape, edge_length);
    scene.rings =
        rings.map(|(rings, chosen)| RingTerm::new(rings, chosen.weight, &scene.p, edge_length));
    scene.groups =
        groups.map(|(groups, chosen)| GroupTerm::new(groups, &chosen, &scene.p, scene.shape));
    // From the exact limit up, the pivot start's runs (stress) take kosmeo's area plan there: the floor phase alone
    let large = settings.start == PresetStart::Pivot && n >= exact_below;
    let (area, crossings, reason) = pick.map_or(
        (
            if large { Area::Floor } else { Area::Schedule },
            Crossings::Free,
            None,
        ),
        |(area, crossings, reason)| (area, crossings, Some(reason)),
    );
    // Held crossings need every pair counted: a forest keeps its sum exact. A count of half the edges or more would
    // sample about every pair, in a list per edge: the edge grid counts them all for less
    if let CrossingSample::Pairs(per_edge) = options.crossing_sample
        && crossings == Crossings::Free
        && scene.counts_crossings()
        && (per_edge as usize).saturating_mul(2) < input.edges.len()
    {
        scene.densify(per_edge as usize, options.seed);
    } else {
        scene.rebuild();
    }
    Ok(Box::new(
        Annealing::new(
            scene,
            area,
            crossings,
            compactness,
            if edgeless { 0 } else { options.steps_per_node },
            f64::from(options.floor_cap),
            options.seed,
            Finish {
                project: options.project,
                result_budget: options.result_budget,
                frame: options.frame.map(|frame| frame.map(f64::from)),
                push_cap: options.push_cap.map(f64::from),
                measures: options.measures.unwrap_or(options.frame.is_none()),
            },
            match options.budget {
                WorkBudget::Auto => None,
                WorkBudget::Units(moves) => {
                    Some(moves.saturating_sub(bootstrap.map_or(0, |b: BudgetUse| b.units)))
                }
            },
            // The cap bounds `auto` alone: a numeric budget is the caller's bound
            settings
                .work_cap
                .filter(|_| options.budget == WorkBudget::Auto)
                .map(|work| WorkCap {
                    work,
                    sample: options.crossing_sample == CrossingSample::Auto,
                }),
        )
        .started(started, reason)
        .after(bootstrap),
    ))
}

/// Under a numeric budget, the classic start of `start: Auto` from the band's edge takes one unit in this many.
const BOOTSTRAP_SHARE: u64 = 4;

/// `start: Auto`'s band edge: below this many nodes the planar start and one phase, from it `classic`'s result and the
/// floor phase alone (forests apart).
pub const AUTO_BAND: u32 = kosmeo_core::options::Tuning::DEFAULT.auto_band;

pub use kosmeo_core::pairs::PLANNED_LIMIT;

/// The most nodes this engine takes (the top of the shared test ladder). Every pair's hop distance is kept only below
/// `LayoutOptions::exact_below` (1,000 unless set, at most `tuning.exact_cap`, [`EXACT_CAP`] unless set); from there up, edges plus pivots (design
/// 17.1), so memory stays linear up to the limit.
pub const NODE_LIMIT: u32 = 20_000;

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

/// The first option set that this engine doesn't honour yet. The 3D forms and the built 2D `focus` and `grouped`
/// (`formed`) also refuse what has no meaning there (spec 3b, 2.1): a frame, a given start, a numeric budget (several
/// runs share it, or none steps), the term weights and the plane's packing options.
fn unsupported(options: &LayoutOptions, formed: bool) -> Option<&'static str> {
    use kosmeo_core::{Hide, Place, Switch, WorkBudget};
    let space = formed;
    [
        ("previous", options.previous.is_some()),
        ("pinned", options.pinned.is_some()),
        ("anchor", options.anchor.is_some()),
        // Only focus has a main node of its own; the others take the top node by PageRank
        (
            "main_node",
            options.main_node.is_some() && options.preset != Preset::Focus,
        ),
        ("hide", options.hide != Hide::None),
        ("max_iterations", options.max_iterations.is_some()),
        ("frame", space && options.frame.is_some()),
        ("place", space && options.place == Place::New),
        ("start", space && options.start != Start::Preset),
        ("budget", space && options.budget != WorkBudget::Auto),
        ("ring_weight", space && options.ring_weight.is_some()),
        ("group_weight", space && options.group_weight.is_some()),
        (
            "leaf_stacking",
            space && options.leaf_stacking == Switch::On,
        ),
        ("block_width", space && options.block_width.is_some()),
        ("subtree_rows", space && options.subtree_rows == Switch::On),
        ("band_width", space && options.band_width.is_some()),
        (
            "crossing_sample",
            space && matches!(options.crossing_sample, CrossingSample::Pairs(_)),
        ),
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
    fn stress_runs_the_floor_phase_alone_from_exact_below() {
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
        assert_eq!(area(61), Some("schedule"));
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

    /// `kosmeo` on gnm(`n`, `m`) for 40 moves per node, with `work_cap` and the options given, run to the end.
    fn capped(
        [n, m]: [u32; 2],
        work_cap: Option<u64>,
        options: LayoutOptions,
    ) -> kosmeo_core::LayoutResult {
        let input = GraphInput::new(n, kosmeo_test_graphs::gnm(n, m));
        let settings = presets::Settings {
            work_cap,
            ..presets::settings(Preset::Kosmeo).unwrap()
        };
        let options = LayoutOptions {
            steps_per_node: 40,
            ..options
        };
        let mut run = create_with(&input, &options, settings).unwrap();
        while !run.step(1_000).done {}
        run.result()
    }

    #[test]
    fn a_run_past_the_work_cap_keeps_the_total_of_w_per_move() {
        let kosmeo = || LayoutOptions::preset(Preset::Kosmeo);
        let free = capped(SMALL, None, kosmeo());
        // Never cut, the count is still read: work per move from the start's build
        let wide = capped(SMALL, Some(u64::MAX), kosmeo());
        let work = wide.chosen.crossing_work.unwrap();
        assert!(work > 0);
        assert_eq!(wide.positions, free.positions);
        let full = free.chosen.budget.unwrap().planned;
        let exact = || LayoutOptions {
            crossing_sample: CrossingSample::Off,
            ..kosmeo()
        };
        // At 3/2 W exactly or under: nothing changes, sampled or not
        let under = (2 * work).div_ceil(3);
        assert_eq!(capped(SMALL, Some(under), kosmeo()), wide);
        assert_eq!(
            capped(SMALL, Some(under), exact()).positions,
            free.positions
        );
        // Just past it, exact: the plan keeps W per move's total, still `auto`, and says it was cut
        let past = capped(SMALL, Some(under - 1), exact());
        let used = past.chosen.budget.unwrap();
        assert!(used.auto && used.cut, "{used:?}");
        assert!(
            used.planned <= full * (under - 1) / work,
            "{used:?} against {full}"
        );
        assert!(
            used.planned * 2 >= full * (under - 1) / work,
            "{used:?} against {full}"
        );
        assert_eq!(past.chosen.crossing_sample, Some(0));
        assert_eq!(past.chosen.crossing_work, Some(work));
        // Under `auto` a sample that gathers more than the exact count isn't kept: here 64 partners per edge (the
        // floor) and the exact clearance cost more than every pair, so the run is the exact one, cut
        assert_eq!(capped(SMALL, Some(under - 1), kosmeo()), past);
        // A numeric budget is the caller's bound: never cut by the cap
        let numeric = LayoutOptions {
            budget: WorkBudget::Units(full),
            ..kosmeo()
        };
        let bound = capped(SMALL, Some(1), numeric.clone());
        assert_eq!(bound.positions, capped(SMALL, None, numeric).positions);
        assert_eq!(bound.chosen.crossing_work, None);
    }

    /// The small graph of the cap's tests, and a dense one where a sample is cheaper than every pair.
    const SMALL: [u32; 2] = [60, 240];
    const DENSE: [u32; 2] = [100, 2_000];

    #[test]
    fn a_dense_run_past_the_work_cap_samples_its_crossings_first() {
        let kosmeo = || LayoutOptions::preset(Preset::Kosmeo);
        let work = capped(DENSE, Some(u64::MAX), kosmeo())
            .chosen
            .crossing_work
            .unwrap();
        // W a tenth of the exact work: the sample is sized for about W per move from it, 64 partners at least
        let w = work / 10;
        let sampled = capped(DENSE, Some(w), kosmeo());
        let size = (w * 100 / 4_000).max(64);
        assert_eq!(
            sampled.chosen.crossing_sample,
            Some(u32::try_from(size).unwrap())
        );
        // The cap counts the sampled run's own work: the sample's crossings and the exact clearance
        let after = sampled.chosen.crossing_work.unwrap();
        assert!(after < work, "{after} against {work}");
        let used = sampled.chosen.budget.unwrap();
        assert_eq!(used.cut, after * 2 > w * 3, "{used:?}");
        // `off` takes the cap alone, on the exact count, so it is cut at least as hard
        let exact = capped(
            DENSE,
            Some(w),
            LayoutOptions {
                crossing_sample: CrossingSample::Off,
                ..kosmeo()
            },
        );
        assert_eq!(exact.chosen.crossing_work, Some(work));
        assert!(exact.chosen.budget.unwrap().planned <= used.planned);
        // Counts, never times: the same graph and options decide the same every time
        assert_eq!(capped(DENSE, Some(w), kosmeo()), sampled);
    }

    #[test]
    fn crossing_sample_counts_crossings_on_the_sample_and_says_so() {
        let input = GraphInput::new(60, kosmeo_test_graphs::gnm(60, 240));
        let run = |crossing_sample| {
            let options = LayoutOptions {
                crossing_sample,
                steps_per_node: 40,
                ..LayoutOptions::preset(Preset::Kosmeo)
            };
            let mut run = create(&input, &options).unwrap();
            while !run.step(1_000).done {}
            run.result()
        };
        let (off, auto, on) = (
            run(CrossingSample::Off),
            run(CrossingSample::Auto),
            run(CrossingSample::Pairs(8)),
        );
        assert_eq!(off.chosen.crossing_sample, Some(0));
        assert_eq!(on.chosen.crossing_sample, Some(8));
        // Auto stays exact until its threshold is measured
        assert_eq!(auto, off);
        assert_ne!(on.positions, off.positions);
        // A count of half the edges or more samples about every pair: the run counts them all, without a list per edge
        let all = run(CrossingSample::Pairs(120));
        assert_eq!(all.chosen.crossing_sample, Some(0));
        assert_eq!(all.positions, off.positions);
        // The 3D forms count no crossings on a sample: asked for there, it is refused, not ignored
        let space = LayoutOptions {
            crossing_sample: CrossingSample::Pairs(8),
            dimensions: kosmeo_core::Dimensions::Three,
            ..LayoutOptions::preset(Preset::Kosmeo)
        };
        assert!(matches!(
            create(&input, &space).err(),
            Some(LayoutError::Unsupported {
                option: "crossing_sample",
                ..
            })
        ));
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
