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
    /// The most work a run does under `budget: "auto"`, in the units of [`WORK_CAP`]: a run that would pass it skips
    /// moves, cooling by its work. `None` never cuts.
    pub work_cap: Option<u64>,
    /// The share of `steps_per_node` a run in 2D makes under `budget: "auto"` from [`FEWER_MOVES_FROM`] nodes, above 0
    /// and at most 1. A number budget and `detail: "full"` make them all.
    pub moves_share: f64,
    /// Whether stochastic gradient descent on stress draws the layout, and annealing only follows it when another
    /// term than `stress` has another weight than the preset's.
    pub descent: bool,
}

/// The cap on a run's work ([`Settings::work_cap`]), in units: the listings its grid queries look at (in 3D the cubes
/// too) and the node pairs it compares, its setup and scale steps included. Where more work stopped paying on sparse,
/// clustered and dense graphs up to 999 nodes (the `work_probe` example, 2026-12-14): from here to twice the work,
/// crossings fall by 7% at most.
pub const WORK_CAP: u64 = 4_000_000_000;

/// `focus`' cap: its rings leave it the most crossings, and the second 4,000,000,000 units still clear 11 to 19%.
pub const FOCUS_WORK_CAP: u64 = 8_000_000_000;

/// The node count from which [`Settings::moves_share`] applies: below it every move takes about a second at most in
/// WASM, and fewer cost the most crossings there (a tenth on karate, 34 nodes, under `focus`).
pub const FEWER_MOVES_FROM: usize = 50;

/// `springs`' share of the moves ([`Settings::moves_share`]): half the time, for up to 15% more crossings on
/// six example graphs of 62 to 379 nodes. A quarter costs up to 20%.
pub const SPRINGS_MOVES_SHARE: f64 = 0.5;

/// `focus`' share: its rings fix most of the drawing, so a quarter of the moves keeps its crossings within 5% there,
/// and its nodes as near their rings.
pub const FOCUS_MOVES_SHARE: f64 = 0.25;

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
        work_cap: Some(WORK_CAP),
        moves_share: 1.0,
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
            work_cap: Some(WORK_CAP),
            moves_share: SPRINGS_MOVES_SHARE,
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
            work_cap: Some(WORK_CAP),
            moves_share: 1.0,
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
            work_cap: Some(FOCUS_WORK_CAP),
            moves_share: FOCUS_MOVES_SHARE,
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
            work_cap: Some(WORK_CAP),
            moves_share: 1.0,
            descent: false,
        },
        other => {
            return Err(LayoutError::NotImplemented {
                layout: other.name(),
            });
        }
    })
}
