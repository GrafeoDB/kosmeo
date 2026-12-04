//! The presets on the energy engine (design section 10) as settings: weights, compactness, start, and the settings
//! of `focus` and `grouped`. You can change any of them and pass them to [`crate::create_with`].

use kosmeo_core::{LayoutError, Preset, Result, Term};

use crate::focus::FocusSettings;
use crate::grouped::GroupSettings;

/// The start a preset uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetStart {
    /// The planar start, outer face away from the main node.
    Planar,
    /// The plain planar start, as `compact` and `smooth` were picked with.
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
        start: PresetStart::Planar,
        focus: None,
        grouped: None,
    };
    // compact and smooth: picked at cross 40 and cross_angle 10 before the centre term existed (design section 10)
    let picked = |extra: &[(Term, f32)], compactness| Settings {
        dials: Vec::new(),
        weights: [
            (Term::Cross, 2680.0),
            (Term::CrossAngle, 670.0),
            (Term::Centre, 0.0),
        ]
        .iter()
        .chain(extra)
        .copied()
        .collect(),
        compactness,
        start: PresetStart::PlainPlanar,
        focus: None,
        grouped: None,
    };
    Ok(match preset {
        Preset::Kosmeo => two_phase(0.5),
        Preset::Tight => two_phase(1.0),
        Preset::Spectral => Settings {
            dials: vec![(Term::Length, 1.0), (Term::Cross, 0.35)],
            weights: Vec::new(),
            compactness: 0.3,
            start: PresetStart::Spectral,
            focus: None,
            grouped: None,
        },
        Preset::Compact => picked(&[], 0.67),
        Preset::Smooth => picked(&[(Term::Angle, 850.0), (Term::Sibling, 223.53)], 0.41),
        // Spring-electrical: repel all pairs, pull edges short, no stress; from the spectral start (the lab's
        // spectral+springs)
        Preset::Springs => Settings {
            dials: vec![(Term::Stress, 0.0), (Term::Length, 1.0)],
            weights: vec![(Term::Repel, 2380.0)],
            compactness: 0.3,
            start: PresetStart::Spectral,
            focus: None,
            grouped: None,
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
        },
        // The rings, the clearances, crossings and angles; no centre or shape pull, which the rings replace
        Preset::Focus => Settings {
            dials: Vec::new(),
            weights: vec![(Term::Centre, 0.0), (Term::Shape, 0.0)],
            compactness: 0.5,
            start: PresetStart::Rings,
            focus: Some(FocusSettings::default()),
            grouped: None,
        },
        // The two-phase energy with the group term, from the grouped start
        Preset::Grouped => Settings {
            dials: Vec::new(),
            weights: Vec::new(),
            compactness: 0.5,
            start: PresetStart::Groups,
            focus: None,
            grouped: Some(GroupSettings::default()),
        },
        other => {
            return Err(LayoutError::NotImplemented {
                layout: other.name(),
            });
        }
    })
}
