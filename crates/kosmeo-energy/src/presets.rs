//! The presets on the energy engine (design section 10) as settings: weights, compactness, start, and the settings
//! of `focus` and `grouped`. You can change any of them and pass them to [`crate::create_with`].

use kosmeo_core::{LayoutError, Preset, Result, Term};

use crate::focus::FocusSettings;
use crate::grouped::GroupSettings;

/// The start a preset uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetStart {
    /// The start and area picked by the graph (see [`kosmeo_core::Start::Auto`]).
    Auto,
    /// The planar start, outer face away from the main node.
    Planar,
    /// The plain planar start (not centred); kept for the triangle work, no preset uses it.
    PlainPlanar,
    /// The spectral start.
    Spectral,
    /// The pivot start (Pivot MDS and stress SGD).
    Pivot,
    /// `focus`: every node on its ring (see [`crate::focus::start`]).
    Rings,
    /// `grouped`: the pivot start with each group drawn in its own region (see [`crate::grouped::start`]).
    Groups,
}

/// What a preset sets; the caller's options override it.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Dials, applied before `weights`.
    pub dials: Vec<(Term, f32)>,
    /// Raw weights.
    pub weights: Vec<(Term, f32)>,
    /// Compactness, 0 to 1.
    pub compactness: f32,
    /// The start.
    pub start: PresetStart,
    /// `focus`: its ring settings and the `ring` term's weight (the rings come from the graph at creation); `None`
    /// elsewhere.
    pub focus: Option<FocusSettings>,
    /// `grouped`: its groups, start and `group` term; `None` elsewhere.
    pub grouped: Option<GroupSettings>,
    /// The cap on work per move in 2D, read under `budget: "auto"`. `None` never cuts.
    pub work_cap: Option<WorkCap>,
    /// Whether stochastic gradient descent on stress draws the layout, and annealing only follows it when another
    /// term than `stress` has another weight than the preset's.
    pub descent: bool,
}

/// The cap on work per move: a run past 1.5 W keeps the larger total of W per move over its own plan and over its
/// preset's plan on `floor_nodes` nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkCap {
    /// W: the crossing candidates a move may gather on average.
    pub per_move: u64,
    /// The node count whose plan a cut run keeps at least: the references' 999, or fewer for a preset whose dense
    /// moves cost more per counted candidate than the references' do.
    pub floor_nodes: u64,
}

impl WorkCap {
    /// W over the references' floor.
    const fn at(per_move: u64) -> Self {
        Self {
            per_move,
            floor_nodes: crate::optimise::anneal::REFERENCE_NODES,
        }
    }
}

/// W per preset in 2D, the cap on work per move ([`Settings::work_cap`]): the most crossing candidates a move gathers on
/// average on the references (999 nodes and 3,996 edges, gnm and clustered; the `work_probe` example, 2026-12-07).
/// `stress` counts no crossings and has none.
pub mod work_cap {
    /// `kosmeo` (gnm; clustered gathers 1,200).
    pub const KOSMEO: u64 = 3_276;
    /// `focus` (gnm; clustered 5,545).
    pub const FOCUS: u64 = 8_428;
    /// `grouped` (gnm; clustered 2,009).
    pub const GROUPED: u64 = 7_041;
    /// `springs` (gnm; clustered 4,541).
    pub const SPRINGS: u64 = 23_394;
    /// `springs`' floor: seven tenths of the references' 999 nodes. Its dense moves cost more per counted candidate
    /// (flavor-bi, 2026-12-08, in Node: 14 times gnm-999's time per move for 10.9 times its count), so its cut runs
    /// keep less to finish within the reference run's time.
    pub const SPRINGS_FLOOR: u64 = 699;
    /// `grouped`'s floor: 0.85 of the references' 999 nodes, for the same reason (flavor-bi, 2026-12-08, in Node: 102%
    /// of gnm-999's time on the whole floor).
    pub const GROUPED_FLOOR: u64 = 849;
}

/// The settings of an energy preset.
///
/// # Errors
///
/// [`LayoutError::NotImplemented`] for presets of other engines.
pub fn settings(preset: Preset) -> Result<Settings> {
    let two_phase = |compactness| Settings {
        dials: Vec::new(),
        weights: Vec::new(),
        compactness,
        start: PresetStart::Auto,
        focus: None,
        grouped: None,
        work_cap: Some(WorkCap::at(work_cap::KOSMEO)),
        descent: false,
    };
    Ok(match preset {
        Preset::Kosmeo => two_phase(0.5),
        // Spring-electrical: repel all pairs, pull edges short, no stress; from the spectral start (the lab's
        // spectral+springs)
        Preset::Springs => Settings {
            dials: vec![(Term::Stress, 0.0), (Term::Length, 1.0)],
            weights: vec![(Term::Repel, 2380.0)],
            compactness: 0.3,
            start: PresetStart::Spectral,
            focus: None,
            grouped: None,
            work_cap: Some(WorkCap {
                per_move: work_cap::SPRINGS,
                floor_nodes: work_cap::SPRINGS_FLOOR,
            }),
            descent: false,
        },
        // Stress with light node clearance, from Pivot MDS (after neato)
        Preset::Stress => Settings {
            dials: Vec::new(),
            weights: Term::ALL
                .iter()
                .map(|&term| match term {
                    Term::Stress => (term, 561.0),
                    Term::Node => (term, 102.0),
                    _ => (term, 0.0),
                })
                .collect(),
            compactness: 0.3,
            start: PresetStart::Pivot,
            focus: None,
            grouped: None,
            work_cap: None,
            descent: true,
        },
        // The rings, the clearances, crossings and angles; no centre or shape pull, which the rings replace
        Preset::Focus => Settings {
            dials: Vec::new(),
            weights: vec![(Term::Centre, 0.0), (Term::Shape, 0.0)],
            compactness: 0.5,
            start: PresetStart::Rings,
            focus: Some(FocusSettings::default()),
            grouped: None,
            work_cap: Some(WorkCap::at(work_cap::FOCUS)),
            descent: false,
        },
        // The two-phase energy with the group term, from the grouped start
        Preset::Grouped => Settings {
            dials: Vec::new(),
            weights: Vec::new(),
            compactness: 0.5,
            start: PresetStart::Groups,
            focus: None,
            grouped: Some(GroupSettings::default()),
            work_cap: Some(WorkCap {
                per_move: work_cap::GROUPED,
                floor_nodes: work_cap::GROUPED_FLOOR,
            }),
            descent: false,
        },
        other => {
            return Err(LayoutError::NotImplemented {
                layout: other.name(),
            });
        }
    })
}
