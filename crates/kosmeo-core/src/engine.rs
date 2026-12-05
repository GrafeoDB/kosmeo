//! The trait every engine implements (design section 2.4): a layout advanced in steps, so a caller can draw
//! progress frames and stop at its own time cap. No engine reads a clock.

use crate::output::{BudgetUse, LayoutResult};

/// One call's outcome.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    /// The energy after the steps, for progress and convergence.
    pub energy: f32,
    /// `true` once the layout has converged or reached its iteration cap.
    pub done: bool,
    /// How far the run is, from 0 to 1: [`Progress::fraction`] after the steps.
    pub fraction: f32,
}

/// How far a run is, for a progress bar. It counts work, never time, so the same run reports the same values on
/// every platform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// From 0 to 1, never falling, exactly 1 once the run is done: work units done over units planned, so it moves
    /// evenly. A run that converges before its plan jumps ahead.
    pub fraction: f32,
    /// The iterations run so far: annealing moves on the energy engine, force iterations on the multilevel one.
    pub iterations: u32,
    /// The iterations the run takes at most, its plan, when the engine knows it.
    pub expected_iterations: Option<u32>,
    /// The multilevel engine's current level, counted from the coarsest (0); 0 elsewhere.
    pub level: u32,
    /// The multilevel engine's level count; 1 elsewhere.
    pub levels: u32,
}

impl Progress {
    /// A run placed at once, done before its first step.
    pub const DONE: Self = Self {
        fraction: 1.0,
        iterations: 0,
        expected_iterations: Some(0),
        level: 0,
        levels: 1,
    };
}

/// A layout in progress.
pub trait Engine {
    /// Runs up to `n` optimiser steps.
    fn step(&mut self, n: u32) -> Step;

    /// The current positions, `dimensions` floats per node.
    fn positions(&self) -> &[f32];

    /// The full result, measures included.
    fn result(&self) -> LayoutResult;

    /// How far the run is.
    fn progress(&self) -> Progress;

    /// The work done against the budget so far; `None` for a layout placed at create. `result()` reports it as
    /// `chosen.budget`.
    fn budget(&self) -> Option<BudgetUse> {
        None
    }

    /// Ends the run where it stands, for a caller that stops it early (on its own clock, say): the run takes its
    /// last scale step, `step` reports done from here and `result()` is the finished, clean layout of the work done,
    /// with `chosen.stopped` the share of the planned work it ran. A done run, or a layout placed at create, has
    /// nothing to stop. A run nobody stops never calls it, so its bytes don't depend on it.
    fn finish(&mut self) {}
}
