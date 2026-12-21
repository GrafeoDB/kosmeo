//! # kosmeo-multilevel
//!
//! The multilevel force engine (design section 6.4): the graph is coarsened by matching until a handful of nodes are
//! left, laid out, then refined a level at a time with forces whose all-pairs part is approximated by Barnes-Hut, each
//! level until it stops moving. It draws `classic` (the classic force-directed look, from grafeo-ui's seed spiral) and
//! `multilevel` (spring-electrical forces after Hu 2005, from a seeded random start).
//! Small graphs are laid out a few times and the layout with the fewest crossings is kept. You probably want the
//! `kosmeo` crate.
//!
//! ## Modules
//!
//! - [`cluster`]: the levels for `kosmeo`'s coarse path: leaves folded, nodes without edges bundled, label propagation
//! - [`coarsen`]: the levels, by matching
//! - [`forces`]: `classic`'s and the spring-electrical forces, on integers
//! - [`run`]: the engine: levels, the convergence test and the result
//! - [`space`]: points in 2 or 3 dimensions

#![forbid(unsafe_code)]

pub mod cluster;
pub mod coarsen;
pub mod course;
pub mod forces;
pub mod run;
pub mod space;
mod untangle;

use kosmeo_core::project::PACK_GAP;
use kosmeo_core::warm::Warm;
use kosmeo_core::{
    Dimensions, Engine, GraphInput, LayoutError, LayoutOptions, Place, Preset, Result, Start,
};

use crate::forces::classic::{Motion, Settings};
use crate::forces::fixed_spring::SPRING;
use crate::run::{Begin, Finish, Held, Model, Plan, Run, Space, Stop};

/// `classic`: a level ends when nodes move less than this many edge lengths per iteration on average. At 1,000 nodes /
/// 4,000 edges (gnm), 0.005 left 4 % more crossings and 0.001 took 1.4 times as long for 0.5 % fewer.
pub const CLASSIC_TOLERANCE: f64 = 0.002;
/// `classic`: iterations per level at most, unless `max_iterations` says otherwise.
pub const CLASSIC_CAP: u32 = 3000;
/// `classic`: node updates per level at most, unless `max_iterations` is set: a level of n nodes ends after at most
/// max(`CLASSIC_FLOOR`, `CLASSIC_WORK` / n) iterations, 200 at 1,000 nodes and 50 at 5,000. The stand-in for
/// grafeo-ui's 3 s cap, in which grafeo-ui's layout runs about 150 iterations at 5,000 nodes.
pub const CLASSIC_WORK: u64 = 100_000;
/// See [`CLASSIC_WORK`].
pub const CLASSIC_FLOOR: u32 = 30;
/// Edges per node at which `classic`'s work cap starts to grow: the shared ladder's sparse graphs have 4.
pub const DENSE_FROM: f64 = 4.0;

/// `classic`'s work cap for `n` nodes and `m` edges: [`CLASSIC_WORK`], times the edges per node over [`DENSE_FROM`]
/// when that is above 1, so dense graphs get the iterations their extra edges need and sparse ones keep their speed
/// (decided 2026-11-30).
fn dense_work(n: usize, m: usize) -> u64 {
    let factor = (m as f64 / n.max(1) as f64 / DENSE_FROM).max(1.0);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a positive work count far inside u64"
    )]
    let work = (CLASSIC_WORK as f64 * factor) as u64;
    work
}
pub use kosmeo_core::options::AUTO_UNITS;

/// `place: "new"`: the new nodes relax for at most this many iterations (unless `max_iterations` says otherwise),
/// stopping sooner when their mean move falls below [`CLASSIC_TOLERANCE`]; a numeric `budget` caps it too.
pub const PLACE_CAP: u32 = 100;

/// `classic`'s typical edge length at scaling 10, in its own units (18 to 35 on the lab graphs): a given start's mean
/// edge length is read as this, and it is the unit of a graph without edges.
pub const CLASSIC_UNIT: f64 = 25.0;
/// Graphs up to this many nodes are laid out [`CANDIDATES`] times, from different coarsenings (and, for
/// `multilevel`, random starts), keeping the layout with the fewest crossings.
pub const SMALL: usize = 300;
/// See [`SMALL`].
pub const CANDIDATES: u32 = 4;
/// `multilevel`: a level ends when nodes move less than this many edge lengths per iteration on average.
pub const MULTILEVEL_TOLERANCE: f64 = 0.01;
/// `multilevel`: iterations per level at most, unless `max_iterations` says otherwise.
pub const MULTILEVEL_CAP: u32 = 500;
/// The spring-electrical typical edge length, in units of K (1.0 to 1.8 on the lab graphs).
pub const MULTILEVEL_UNIT: f64 = 1.3;
/// The first step on the coarsest level, in units of K.
pub const COARSEST_STEP: f64 = 1.0;
/// The first step on each finer level, in units of K.
pub const FINER_STEP: f64 = 0.2;
/// The first step from a given start, in units of K: small, so a layout that has settled stays where it is.
pub const GIVEN_STEP: f64 = 0.02;

/// Starts a layout of `input` with the force engine. It honours `dimensions` (3 lays out in space with an octree,
/// from grafeo-ui's ball start), `edge_length` (the mean edge length of the result before the room growth), `seed`,
/// `start` (given positions are read up to scale and run once, without coarsening), `max_iterations` (per level and
/// candidate), `project` and `floor_cap` (how far the layout may grow for room before the projection, in area;
/// `compactness` sets it instead, at 9^(1 - compactness)). On
/// `classic` it also honours the edge weights of the input and its force options (`hubs`, `gravity` and the rest); `multilevel` ignores those options and refuses edge weights. It ignores the input's edge lengths (`kosmeo` refuses them where it draws), `shape`,
/// `dials`, `term_weights`, `steps_per_node` and `move_cap`.
///
/// `previous` and `pinned` are a start in both dimensions, read as `classic` reads them: nodes with a previous position
/// start there, pinned ones stay there exactly, and the result stays in the caller's coordinates. In the plane it is
/// `classic`'s warm start, with `anchor` and the move cap, and `multilevel` takes `previous` only with `pinned`; in
/// space the others start in the ball, without the move cap, and a frame and an anchor are refused.
///
/// # Errors
///
/// [`LayoutError::Unsupported`] for an option this engine doesn't honour yet (and for a spectral or planar start),
/// [`LayoutError::LengthMismatch`] for given start positions of the wrong length, and
/// [`LayoutError::NotImplemented`] for a preset of another engine.
// Called from several places (the facade, the coarse path): one copy in the WASM module, not one per caller
#[inline(never)]
pub fn create(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>> {
    let layout = options.preset.name();
    if let Some(option) = unsupported(options) {
        return Err(LayoutError::Unsupported { option, layout });
    }
    if input.edge_weights.is_some() && options.preset != Preset::Classic {
        return Err(LayoutError::Unsupported {
            option: "edge_weights",
            layout,
        });
    }
    let n = input.node_count as usize;
    // A given start or a warm start is run once, without coarsening
    match options.dimensions {
        Dimensions::Two => {
            let warm = Warm::from_options(options, n)?;
            let begin = match (warm.clone(), given(options, n, warm.is_some())?) {
                (Some(warm), _) => Some(Begin::Warm(warm)),
                (None, Some(p)) => Some(Begin::Given(p)),
                (None, None) => None,
            };
            let cold = match options.preset {
                Preset::Classic => Begin::Spiral,
                _ => Begin::Random,
            };
            start::<2>(input, options, begin.unwrap_or(cold))
        }
        Dimensions::Three => {
            let held = held(options, n)?;
            let begin = match (held.clone(), given(options, n, held.is_some())?) {
                (Some(held), _) => Some(Begin::Held(held)),
                (None, Some(p)) => Some(Begin::Given(p)),
                (None, None) => None,
            };
            start::<3>(input, options, begin.unwrap_or(Begin::Ball))
        }
    }
}

/// `classic`'s run from a given hierarchy (`levels`, finest first, as [`cluster::cluster`] builds it) and positions of
/// its coarsest level's nodes (`p`, any unit): refined down level by level without coarsening, for multilevel
/// `kosmeo`. `crowded`: the coarsest level is dense, so the plane's untangling runs after the room growth.
///
/// # Errors
///
/// As [`create`] for `classic`.
pub fn create_coarse<const D: usize>(
    input: &GraphInput,
    options: &LayoutOptions,
    levels: Vec<coarsen::Level>,
    p: Vec<[f64; D]>,
    crowded: bool,
) -> Result<Box<dyn Engine>> {
    let options = LayoutOptions {
        preset: Preset::Classic,
        ..options.clone()
    };
    if let Some(option) = coarse_refusal(&options) {
        return Err(LayoutError::Unsupported {
            option,
            layout: options.preset.name(),
        });
    }
    start::<D>(input, &options, Begin::Coarse { levels, p, crowded })
}

/// The option [`create_coarse`] refuses in `options`: what `classic` refuses, and the starts it would ignore (the
/// coarse layout is the start); `None` when it takes them all.
pub fn coarse_refusal(options: &LayoutOptions) -> Option<&'static str> {
    if options.previous.is_some() {
        return Some("previous");
    }
    if options.pinned.is_some() {
        return Some("pinned");
    }
    if options.start != Start::Preset {
        return Some("start");
    }
    unsupported(&LayoutOptions {
        preset: Preset::Classic,
        ..options.clone()
    })
}

/// Given start positions, `D` floats per node; refused beside a `warm` start and for the starts this engine lacks.
fn given<const D: usize>(
    options: &LayoutOptions,
    n: usize,
    warm: bool,
) -> Result<Option<Vec<[f64; D]>>> {
    if warm && options.start != Start::Preset {
        return Err(LayoutError::OptionOutOfRange {
            option: "start",
            value: f64::NAN,
            range: "unset with `previous`, which is the start",
        });
    }
    match &options.start {
        Start::Preset => Ok(None),
        Start::Given(flat) if flat.len() == D * n => Ok(Some(
            flat.as_chunks::<D>()
                .0
                .iter()
                .map(|q| q.map(f64::from))
                .collect(),
        )),
        Start::Given(flat) => Err(LayoutError::LengthMismatch {
            what: "start",
            per: per_node(D),
            expected: D * n,
            got: flat.len(),
        }),
        Start::Spectral | Start::Planar | Start::Pivot | Start::Auto => {
            Err(LayoutError::Unsupported {
                option: "start",
                layout: options.preset.name(),
            })
        }
    }
}

fn per_node(dimensions: usize) -> &'static str {
    if dimensions == 2 {
        "coordinate, two per node"
    } else {
        "coordinate, three per node"
    }
}

/// The previous positions and pins of a layout in space, as [`Warm::from_options`] reads them in the plane: `None`
/// without `previous`, or when no node has a previous position (a cold start). Read by the energy engine's 3D `stress`
/// too.
///
/// # Errors
///
/// As [`Warm::from_options`]: a `previous` or `pinned` of the wrong length, an infinite coordinate, and a pinned node
/// without a previous position.
///
/// # Panics
///
/// Never: the input's node count, and so every node index, fits in a `u32`.
pub fn held(options: &LayoutOptions, n: usize) -> Result<Option<Held<3>>> {
    let pinned = match &options.pinned {
        Some(pins) if pins.len() != n => {
            return Err(LayoutError::LengthMismatch {
                what: "pinned",
                per: "node",
                expected: n,
                got: pins.len(),
            });
        }
        Some(pins) => pins.clone(),
        None => vec![false; n],
    };
    let previous: Vec<[f64; 3]> = match &options.previous {
        Some(flat) if flat.len() != 3 * n => {
            return Err(LayoutError::LengthMismatch {
                what: "previous",
                per: per_node(3),
                expected: 3 * n,
                got: flat.len(),
            });
        }
        Some(flat) => {
            if let Some(&x) = flat.iter().find(|x| x.is_infinite()) {
                return Err(LayoutError::OptionOutOfRange {
                    option: "previous",
                    value: f64::from(x),
                    range: "finite, or NaN for a new node",
                });
            }
            flat.as_chunks::<3>()
                .0
                .iter()
                .map(|q| {
                    if q.iter().any(|x| x.is_nan()) {
                        [f64::NAN; 3]
                    } else {
                        q.map(f64::from)
                    }
                })
                .collect()
        }
        None => vec![[f64::NAN; 3]; n],
    };
    let held = Held { previous, pinned };
    if let Some(v) = (0..n).find(|&v| held.pinned[v] && !held.placed(v)) {
        return Err(LayoutError::NoPrevious {
            option: "pinned",
            node: u32::try_from(v).expect("node counts fit in u32"),
        });
    }
    Ok((0..n).any(|v| held.placed(v)).then_some(held))
}

/// The run of `options`' preset in `D` dimensions from `begin`.
// Called from several places (the facade, the coarse path): one copy in the WASM module, not one per caller
#[inline(never)]
fn start<const D: usize>(
    input: &GraphInput,
    options: &LayoutOptions,
    begin: Begin<D>,
) -> Result<Box<dyn Engine>> {
    let n = input.node_count as usize;
    // Candidates are compared by their crossings, which exist in the plane only, and only from a cold start
    let candidates = if D == 2 && n <= SMALL && matches!(begin, Begin::Spiral | Begin::Random) {
        CANDIDATES
    } else {
        1
    };
    let plan = match options.preset {
        Preset::Classic => Plan {
            model: Model::Classic(Settings {
                motion: match options.motion {
                    Some(kosmeo_core::Motion::Fast) => Motion::Fast,
                    Some(kosmeo_core::Motion::Smooth) => Motion::Smooth,
                    None => Motion::Fast,
                },
                hubs: options.hubs,
                cluster_separation: options.cluster_separation,
                gravity: options
                    .gravity
                    .unwrap_or(kosmeo_core::options::auto_gravity(options.dimensions)),
                gravity_grows: options.gravity_grows,
                edge_weight_power: options.edge_weight_power,
                theta: options.theta,
                ..Settings::inferred(n)
            }),
            begin,
            coarsest: coarsen::COARSEST,
            candidates,
            // Placing only the new nodes: one short relax, no work cap by node count
            stop: if options.place == Place::New {
                Stop {
                    tolerance: CLASSIC_TOLERANCE,
                    cap: options.max_iterations.unwrap_or(PLACE_CAP),
                    work: None,
                }
            } else {
                Stop {
                    tolerance: CLASSIC_TOLERANCE,
                    cap: options.max_iterations.unwrap_or(CLASSIC_CAP),
                    work: options
                        .max_iterations
                        .is_none()
                        .then_some((dense_work(n, input.edges.len()), CLASSIC_FLOOR)),
                }
            },
            unit: CLASSIC_UNIT,
            space: Space {
                room_step: options.tuning.room_step,
                ..Space::default()
            },
            budget: options.budget,
        },
        Preset::Multilevel => Plan {
            model: Model::Spring,
            begin,
            coarsest: coarsen::COARSEST,
            candidates,
            stop: Stop {
                tolerance: MULTILEVEL_TOLERANCE,
                cap: options.max_iterations.unwrap_or(MULTILEVEL_CAP),
                work: None,
            },
            unit: MULTILEVEL_UNIT * SPRING,
            space: Space {
                room_step: options.tuning.room_step,
                ..Space::default()
            },
            budget: options.budget,
        },
        _ => {
            return Err(LayoutError::NotImplemented {
                layout: options.preset.name(),
            });
        }
    };
    Ok(Box::new(Run::new(
        input,
        plan,
        f64::from(options.edge_length),
        Finish {
            // `compactness` on the energy's scale (1 no growth, 0 nine times the area) wins over `floor_cap`
            project: options.project.then(|| {
                options
                    .compactness
                    .map_or(f64::from(options.floor_cap), |c| {
                        kosmeo_core::math::powf(9.0, 1.0 - f64::from(c))
                    })
                    .sqrt()
            }),
            clear: options.clear_overlaps,
            result_budget: options.result_budget,
            tuning: options.tuning,
            frame: options.frame.map(|frame| frame.map(f64::from)),
            push_cap: options.frame_push().map(f64::from),
            measures: options.measures.unwrap_or(options.frame.is_none()),
            // The force options are `classic`'s; `multilevel` always packs at the default gap
            pack: match options.preset {
                Preset::Classic => options.pack,
                _ => Some(PACK_GAP),
            },
        },
        options.seed,
    )))
}

pub use kosmeo_core::geometry::spiral;

/// The first option set that this engine doesn't honour yet.
fn unsupported(options: &LayoutOptions) -> Option<&'static str> {
    use kosmeo_core::Hide;
    let space = options.dimensions == Dimensions::Three;
    [
        // In the plane `multilevel` takes `previous` with `pinned` only: without pins it keeps the runs it had (an
        // open view under `hide` stays still)
        (
            "previous",
            !space
                && options.previous.is_some()
                && options.pinned.is_none()
                && options.preset == Preset::Multilevel,
        ),
        // In space: no frame to fill (the camera fits a ball), and no rings to seed around an anchor yet
        ("frame", space && options.frame.is_some()),
        ("anchor", space && options.anchor.is_some()),
        // Placing only the new nodes needs the plane's rings and the `classic` forces' held nodes
        (
            "place",
            options.place == Place::New && (space || options.preset == Preset::Multilevel),
        ),
        ("main_node", options.main_node.is_some()),
        ("hide", options.hide != Hide::None),
    ]
    .into_iter()
    .find_map(|(option, set)| set.then_some(option))
}

#[cfg(test)]
mod tests;
