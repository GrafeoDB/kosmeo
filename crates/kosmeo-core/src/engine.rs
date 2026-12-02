//! The trait every engine implements (design section 2.4): a layout advanced in steps, so a caller can draw
//! progress frames and stop at its own time cap. No engine reads a clock.

use crate::output::LayoutResult;

/// One call's outcome.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    /// The energy after the steps, for progress and convergence.
    pub energy: f32,
    /// `true` once the layout has converged or reached its iteration cap.
    pub done: bool,
}

/// A layout in progress.
pub trait Engine {
    /// Runs up to `n` optimiser steps.
    fn step(&mut self, n: u32) -> Step;

    /// The current positions, `dimensions` floats per node.
    fn positions(&self) -> &[f32];

    /// The full result, measures included.
    fn result(&self) -> LayoutResult;
}
