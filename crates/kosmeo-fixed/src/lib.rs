//! Fixed-point math for kosmeo: the integer primitives a layout's per-iteration work runs on, written so the same
//! code can run in WGSL on a GPU and give the same bytes.
//!
//! # Formats and limits
//!
//! - Positions are `i32` in Q8 (1/256 of a layout unit), clamped to plus or minus [`POS_MAX`] (2^28, about a million
//!   units), so a difference of two positions always fits an `i32`.
//! - Forces are Q16 (1/65,536).
//! - Every intermediate fits 32 bits, except accumulators (`i64`) and products written as an explicit 32 by 32 to
//!   64-bit step. Sums are exact, so the order of their terms never changes a result.
//! - f64 enters only through [`quantise`], for constants computed once per run or level.

mod pair;
mod scalar;
mod tree;

pub use pair::part;
pub use scalar::*;
pub use tree::{Lists, Tree, pair_term};
