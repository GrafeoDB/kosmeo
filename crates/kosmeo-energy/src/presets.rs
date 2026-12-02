//! The presets on the energy engine (design section 10) as settings: weights, compactness and start.

use kosmeo_core::{LayoutError, Preset, Result, Term};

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
}

/// The settings of an energy preset.
///
/// # Errors
///
/// [`LayoutError::NotImplemented`] for the planned layouts on this engine (focus, grouped) and for presets of other
/// engines.
pub fn settings(preset: Preset) -> Result<Settings> {
    let two_phase = |compactness| Settings {
        dials: Vec::new(),
        weights: Vec::new(),
        compactness,
        start: PresetStart::Planar,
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
    };
    Ok(match preset {
        Preset::Kosmeo => two_phase(0.5),
        Preset::Tight => two_phase(1.0),
        Preset::Spectral => Settings {
            dials: vec![(Term::Length, 1.0), (Term::Cross, 0.35)],
            weights: Vec::new(),
            compactness: 0.3,
            start: PresetStart::Spectral,
        },
        Preset::Compact => picked(&[], 0.67),
        Preset::Smooth => picked(&[(Term::Angle, 850.0), (Term::Sibling, 223.53)], 0.41),
        // Stress with light node clearance, from Pivot MDS, as neato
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
        },
        other => {
            return Err(LayoutError::NotImplemented {
                layout: other.name(),
            });
        }
    })
}
