//! The trait every engine implements (design section 2.4): a layout advanced in steps, so a caller can draw
//! progress frames and stop at its own time cap. No engine reads a clock.

use crate::error::{LayoutError, Result};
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

/// A part of a run to lay out elsewhere, on a GPU say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    /// A level of a force run.
    Level(LevelJob),
    /// Batches of a gradient descent on stress.
    Descent(DescentJob),
}

/// Batches of a gradient descent on stress: pairs of nodes moved towards a distance, in an order drawn ahead. No pair of
/// a batch touches a node another one of it moves, so a batch's pairs run in any order; its iterations are the batches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DescentJob {
    /// 2 in the plane, 3 in space.
    pub axes: u32,
    /// The length of a hop.
    pub unit: u32,
    /// In the order they run: the kind, the first, the pair steps, the place of its shares in `shares`, and the round.
    /// Kind 0 moves every node at least 2 hops from pivot number `first` by it, with the share at that many hops past
    /// the place; kind 1 moves both ends of the pairs from `first` on.
    pub batches: Vec<[u32; 5]>,
    /// The pivots' nodes.
    pub pivots: Vec<u32>,
    /// Each pivot's distance to every node in hops, 0xFFFF for none, two to a word with the first one low.
    pub distances: Vec<u32>,
    /// Two nodes and the place of their share past the batch's: at place 0 an edge, a hop apart, at the others 2 hops.
    pub pairs: Vec<[u32; 3]>,
    /// The part of what they are off that a pair moves, in Q16.
    pub shares: Vec<u32>,
    /// The positions it starts from, `axes` numbers per node.
    pub start: Vec<i32>,
}

/// A level of a force run to lay out elsewhere, on a GPU say: everything its iterations read, as whole numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelJob {
    /// 2 in the plane, 3 in space.
    pub axes: u32,
    /// Node `v`'s neighbours are `neighbours[offsets[v]..offsets[v + 1]]`: one entry per node, then their total.
    pub offsets: Vec<u32>,
    /// Each node's neighbours.
    pub neighbours: Vec<u32>,
    /// Per entry of `neighbours`, how hard that edge pulls the node whose entry it is, in the fraction bits
    /// `constants` gives; empty when every pull is 1 in Q16.
    pub pulls: Vec<u32>,
    /// Per node, its mass, and its repulsion and gravity times that mass.
    pub node: Vec<[u32; 3]>,
    /// The positions the level starts from, `axes` numbers per node.
    pub start: Vec<i32>,
    /// The level's settings and stop rule, in the order the kernels' uniform block has them; a 64-bit value is two
    /// words, the low one first.
    pub constants: Vec<u32>,
}

/// What a level did elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelRun {
    /// Where it left each node, as many numbers per node as the job has axes.
    pub positions: Vec<i32>,
    /// The units each iteration took, first to last.
    pub costs: Vec<u64>,
    /// The energy after the last iteration, in Q16.
    pub energy_q16: u64,
    /// Whether the last iteration met the convergence test.
    pub settled: bool,
    /// What the next iteration needs, for a level handed back before its end.
    pub state: Option<LevelState>,
}

/// A level's state between two iterations, beside its positions. A vector is one number per axis, node after node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelState {
    /// Per node, its last force.
    pub force: Vec<i64>,
    /// Per node, what its steps left below a unit of position.
    pub rest: Vec<i32>,
    /// Per node, its convergence factor (smooth motion).
    pub convergence: Vec<u32>,
    /// The global speed and efficiency (fast motion); a spring level's next step and its better iterations in a row.
    pub speed: u64,
    /// See `speed`.
    pub efficiency: u64,
}

/// A layout in progress.
pub trait Engine: Send {
    /// Runs up to `n` optimiser steps.
    fn step(&mut self, n: u32) -> Step;

    /// Steps until the run is done. Outside a browser the parts of a run that don't need each other (the groups of
    /// `grouped`, the `restarts`) go side by side, to the same result.
    fn to_end(&mut self) {
        while !self.step(1_000).done {}
    }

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

    /// Holds `node` at `[x, y]`, in the coordinates the caller draws (`positions()` before done, `result()` after),
    /// and lets the graph follow (a live drag): every later frame and the result show it there, and it stays pinned
    /// there until [`Engine::release`] unpins it. On a done run the nodes near it relax again: `step` reports not done
    /// until they settle. Only `classic` in 2D drags; the others refuse with [`LayoutError::Unsupported`] (the layout
    /// named by the facade).
    ///
    /// # Errors
    ///
    /// [`LayoutError::Unsupported`] where dragging isn't built, [`LayoutError::OptionOutOfRange`] for a node past
    /// the last or a coordinate that isn't finite.
    fn drag(&mut self, _node: u32, _x: f32, _y: f32) -> Result<()> {
        Err(DRAG_UNSUPPORTED)
    }

    /// Ends a drag of `node`: it stays pinned where it was dragged, or with `unpin` is free again (a pin the caller
    /// gave too), and the nodes near it relax again. A node neither dragged nor pinned is left as it is.
    ///
    /// # Errors
    ///
    /// As [`Engine::drag`].
    fn release(&mut self, _node: u32, _unpin: bool) -> Result<()> {
        Err(DRAG_UNSUPPORTED)
    }

    /// Hands out the level the run is about to start, or the next batches of a descent, to be run elsewhere with the same
    /// bytes; `None` when this run, or this level, stays here, when it has fewer than `at_least` nodes, or when the level
    /// is under way. The job comes back by [`Engine::give_level`]; a `step` before that starts a level again here, and
    /// goes on with a descent from the last [`Engine::level_frame`].
    fn take_level(&mut self, _at_least: u32) -> Option<Job> {
        None
    }

    /// Shows a handed-out level as it stands: its positions and the units of each of its iterations so far.
    fn level_frame(&mut self, _positions: &[i32], _costs: &[u64]) {}

    /// Takes a handed-out level back, at its end or before it, and the run goes on from there. False when no level
    /// is out, when the nodes don't match, or when it was cut short without a state: the next `step` starts it here.
    fn give_level(&mut self, _run: &LevelRun) -> bool {
        false
    }

    /// The energy engine: the total of every node's local energy where the run stands, which `restarts` compares;
    /// `None` on the other engines, while the descent of `stress` runs, and until the first move has its sums.
    fn energy(&self) -> Option<f64> {
        None
    }
}

/// The refusal of an engine that doesn't drag; the facade names the layout.
pub const DRAG_UNSUPPORTED: LayoutError = LayoutError::Unsupported {
    option: "drag",
    layout: "",
};
