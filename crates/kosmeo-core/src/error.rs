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

/// The result type of kosmeo.
pub type Result<T> = std::result::Result<T, LayoutError>;
