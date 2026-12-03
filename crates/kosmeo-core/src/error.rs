//! The one error type of kosmeo: a closed set of what can go wrong, each with the values that explain it.

use thiserror::Error;

/// Everything a layout can fail on.
#[derive(Debug, Clone, PartialEq, Error)]
#[non_exhaustive]
pub enum LayoutError {
    /// An edge names a node index past the node count.
    #[error(
        "edge {edge} names node {node}, but the graph has {node_count} nodes; node indices run from 0"
    )]
    EdgeOutOfRange {
        /// The edge's index in the input.
        edge: usize,
        /// The node index it names.
        node: u32,
        /// The graph's node count.
        node_count: u32,
    },

    /// A per-node or per-edge array has the wrong length.
    #[error("`{what}` has {got} entries; it needs {expected}, one per {per}")]
    LengthMismatch {
        /// The array's name.
        what: &'static str,
        /// What each entry belongs to: "node" or "edge".
        per: &'static str,
        /// The length it needs.
        expected: usize,
        /// The length it has.
        got: usize,
    },

    /// A dial is outside 0..=1.
    #[error("dial `{term}` is {value}; dials run from 0 to 1 (0 switches the term off)")]
    DialOutOfRange {
        /// The term's name.
        term: &'static str,
        /// The value given.
        value: f32,
    },

    /// A numeric option is outside its range, or not a finite number.
    #[error("`{option}` is {value}; it must be {range}")]
    OptionOutOfRange {
        /// The option's name.
        option: &'static str,
        /// The value given.
        value: f64,
        /// The values it takes.
        range: &'static str,
    },

    /// An option the preset's engine doesn't support yet.
    #[error("`{option}` isn't supported by the {layout} layout yet")]
    Unsupported {
        /// The option's name.
        option: &'static str,
        /// The preset's name.
        layout: &'static str,
    },

    /// More nodes than the preset's engine holds.
    #[error("the {layout} layout takes at most {limit} nodes; this graph has {node_count}")]
    TooLarge {
        /// The preset's name.
        layout: &'static str,
        /// The graph's node count.
        node_count: u32,
        /// The most nodes the engine takes.
        limit: u32,
    },

    /// A name an option doesn't know.
    #[error("unknown {option} {name:?}")]
    UnknownName {
        /// The option.
        option: &'static str,
        /// The name given.
        name: String,
    },

    /// A pinned or anchor node without a finite `previous` position to keep or seed around.
    #[error(
        "`{option}` names node {node}, which has no `previous` position; give it one or leave it out"
    )]
    NoPrevious {
        /// `pinned` or `anchor`.
        option: &'static str,
        /// The node.
        node: u32,
    },

    /// A preset name nobody knows.
    #[error("unknown preset {0:?}; see `Preset::ALL` for the names")]
    UnknownPreset(String),

    /// A term name nobody knows.
    #[error("unknown term {0:?}; see `Term::ALL` for the names")]
    UnknownTerm(String),

    /// The layout exists in the design but isn't built yet.
    #[error("the {layout} layout isn't built yet")]
    NotImplemented {
        /// The preset's name.
        layout: &'static str,
    },

    /// The layout's engine is compiled out.
    #[error("the {layout} layout needs the `{feature}` feature of kosmeo")]
    EngineNotEnabled {
        /// The preset's name.
        layout: &'static str,
        /// The Cargo feature that enables its engine.
        feature: &'static str,
    },
}

impl LayoutError {
    /// The variant's name, a stable code for the bindings to match on (`"TooLarge"`, `"Unsupported"`, ...); the
    /// message may change wording, the code doesn't.
    pub fn code(&self) -> &'static str {
        match self {
            Self::EdgeOutOfRange { .. } => "EdgeOutOfRange",
            Self::LengthMismatch { .. } => "LengthMismatch",
            Self::DialOutOfRange { .. } => "DialOutOfRange",
            Self::OptionOutOfRange { .. } => "OptionOutOfRange",
            Self::Unsupported { .. } => "Unsupported",
            Self::TooLarge { .. } => "TooLarge",
            Self::UnknownName { .. } => "UnknownName",
            Self::NoPrevious { .. } => "NoPrevious",
            Self::UnknownPreset(_) => "UnknownPreset",
            Self::UnknownTerm(_) => "UnknownTerm",
            Self::NotImplemented { .. } => "NotImplemented",
            Self::EngineNotEnabled { .. } => "EngineNotEnabled",
        }
    }

    /// The variant's fields by their Rust names (`node_count`), for the bindings to hand over as the error's detail;
    /// `UnknownPreset` and `UnknownTerm` name theirs `name`.
    pub fn fields(&self) -> Vec<(&'static str, Field)> {
        let text = |value: &str| Field::Text(value.to_owned());
        let count = |value: u32| Field::Number(f64::from(value));
        #[allow(
            clippy::cast_precision_loss,
            reason = "edge indices and array lengths stay far below 2^53"
        )]
        let size = |value: usize| Field::Number(value as f64);
        match self {
            Self::EdgeOutOfRange {
                edge,
                node,
                node_count,
            } => vec![
                ("edge", size(*edge)),
                ("node", count(*node)),
                ("node_count", count(*node_count)),
            ],
            Self::LengthMismatch {
                what,
                per,
                expected,
                got,
            } => vec![
                ("what", text(what)),
                ("per", text(per)),
                ("expected", size(*expected)),
                ("got", size(*got)),
            ],
            Self::DialOutOfRange { term, value } => vec![
                ("term", text(term)),
                ("value", Field::Number(f64::from(*value))),
            ],
            Self::OptionOutOfRange {
                option,
                value,
                range,
            } => vec![
                ("option", text(option)),
                ("value", Field::Number(*value)),
                ("range", text(range)),
            ],
            Self::Unsupported { option, layout } => {
                vec![("option", text(option)), ("layout", text(layout))]
            }
            Self::TooLarge {
                layout,
                node_count,
                limit,
            } => vec![
                ("layout", text(layout)),
                ("limit", count(*limit)),
                ("node_count", count(*node_count)),
            ],
            Self::UnknownName { option, name } => {
                vec![("option", text(option)), ("name", text(name))]
            }
            Self::NoPrevious { option, node } => {
                vec![("option", text(option)), ("node", count(*node))]
            }
            Self::UnknownPreset(name) | Self::UnknownTerm(name) => vec![("name", text(name))],
            Self::NotImplemented { layout } => vec![("layout", text(layout))],
            Self::EngineNotEnabled { layout, feature } => {
                vec![("layout", text(layout)), ("feature", text(feature))]
            }
        }
    }
}

/// One field of an error, as [`LayoutError::fields`] gives it.
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    /// A count, an index or an option's value (possibly NaN, for a value that isn't a number).
    Number(f64),
    /// A name.
    Text(String),
}

/// The result type of kosmeo.
pub type Result<T> = std::result::Result<T, LayoutError>;

#[cfg(test)]
mod tests {
    use super::*;

    /// One of each variant, matched without a wildcard: a new variant fails to compile here until it has its code.
    fn every_variant() -> Vec<LayoutError> {
        let all = vec![
            LayoutError::EdgeOutOfRange {
                edge: 3,
                node: 19,
                node_count: 3,
            },
            LayoutError::LengthMismatch {
                what: "size",
                per: "node",
                expected: 3,
                got: 19,
            },
            LayoutError::DialOutOfRange {
                term: "cross",
                value: 1.9,
            },
            LayoutError::OptionOutOfRange {
                option: "compactness",
                value: 3.0,
                range: "from 0 to 1",
            },
            LayoutError::Unsupported {
                option: "hide",
                layout: "spectral",
            },
            LayoutError::TooLarge {
                layout: "focus",
                node_count: 1988,
                limit: 999,
            },
            LayoutError::UnknownName {
                option: "motion",
                name: "slow".into(),
            },
            LayoutError::NoPrevious {
                option: "pinned",
                node: 3,
            },
            LayoutError::UnknownPreset("bloom".into()),
            LayoutError::UnknownTerm("glow".into()),
            LayoutError::NotImplemented { layout: "springs" },
            LayoutError::EngineNotEnabled {
                layout: "tree",
                feature: "layered",
            },
        ];
        for error in &all {
            match error {
                LayoutError::EdgeOutOfRange { .. }
                | LayoutError::LengthMismatch { .. }
                | LayoutError::DialOutOfRange { .. }
                | LayoutError::OptionOutOfRange { .. }
                | LayoutError::Unsupported { .. }
                | LayoutError::TooLarge { .. }
                | LayoutError::UnknownName { .. }
                | LayoutError::NoPrevious { .. }
                | LayoutError::UnknownPreset(_)
                | LayoutError::UnknownTerm(_)
                | LayoutError::NotImplemented { .. }
                | LayoutError::EngineNotEnabled { .. } => {}
            }
        }
        all
    }

    #[test]
    fn every_variant_has_its_own_code_and_its_fields() {
        let all = every_variant();
        let mut codes: Vec<&str> = all.iter().map(LayoutError::code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), all.len(), "{codes:?}");
        for error in &all {
            // The code is the variant's name, as Debug spells it
            let name = format!("{error:?}");
            assert!(name.starts_with(error.code()), "{name}");
            assert!(!error.fields().is_empty(), "{error:?}");
        }
        assert_eq!(
            all[5].fields(),
            [
                ("layout", Field::Text("focus".into())),
                ("limit", Field::Number(999.0)),
                ("node_count", Field::Number(1988.0)),
            ]
        );
    }
}
