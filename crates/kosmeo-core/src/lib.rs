//! # kosmeo-core
//!
//! The parts every kosmeo engine shares: the input graph and its checks, the options, the output, the
//! [`Engine`] trait the engines implement, and the building blocks they have in common. You probably want the
//! `kosmeo` crate instead, which picks the engine for a preset.
//!
//! ## Modules
//!
//! - [`input`]: the graph as given, as flat arrays, and its checks
//! - [`options`]: presets, terms, dials and every other option
//! - [`output`]: positions, layers, derived edges, measures and missed goals
//! - [`engine`]: the [`Engine`] trait: step, positions, result
//! - [`graph`]: the input as a compressed sparse row adjacency
//! - [`rng`]: the seeded generator every engine draws from
//! - [`shape`]: the shape gauges and the target area
//! - [`grid`], [`project`], [`measure`], [`warm`]: the spatial grid, the hard projection, the measures and the warm
//!   start (planned)
//! - [`sphere`]: the spiral and the equal-area treemap of the 3D forms
//! - [`error`]: [`LayoutError`] and [`Result`]

#![forbid(unsafe_code)]

pub mod boxes;
pub mod budget;
pub mod clear;
pub mod engine;
pub mod error;
pub mod geometry;
pub mod graph;
pub mod grid;
pub mod grid3;
pub mod hide;
pub mod input;
pub mod math;
pub mod measure;
pub mod measure3;
pub mod options;
pub mod output;
pub mod pairs;
pub mod planar;
pub mod project;
pub mod rng;
pub mod shape;
pub mod sort;
pub mod sphere;
pub mod warm;

pub use engine::{Engine, Progress, Step};
pub use error::{Field, LayoutError, Result};
pub use graph::Graph;
pub use input::GraphInput;
pub use options::{
    CircleStart, Detail, Device, Dimensions, EngineKind, FocusRings, Hide, Hubs, Layering,
    LayoutOptions, Motion, MoveCap, MoveKind, Place, Preset, Start, Switch, Term, TreeDirection,
    TreeStyle, WorkBudget,
};
pub use output::{
    BudgetUse, Chosen, DialUse, Goal, GoalUse, Goals, GravityUse, HiddenType, LayoutResult,
    Measures, MissedGoal,
};
pub use shape::Shape;
