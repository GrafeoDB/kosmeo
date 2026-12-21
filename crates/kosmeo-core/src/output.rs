//! What a layout returns (design section 3).

/// The result of a layout.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutResult {
    /// `dimensions` floats per node: x, y (and z).
    pub positions: Vec<f32>,
    /// Per node: 0 visible, -1 the first hidden layer, -2 the second.
    pub layer: Vec<i8>,
    /// Per node: 1 visible, 0.25 hidden by default.
    pub opacity: Vec<f32>,
    /// `[a, b, via]`: a dashed a-b edge through hidden node `via`.
    pub derived: Vec<[u32; 3]>,
    /// With `hide`: the types hidden, all on the one layer below the visible one: the node types, then the edge types,
    /// each in the order given.
    pub hidden: Vec<HiddenType>,
    /// With `hide: Auto`: every type scored, the chosen one among them, best first.
    pub hide_candidates: Vec<HiddenType>,
    /// `grouped`: per group (in increasing group number), its box: `dimensions` floats of the low corner, then
    /// `dimensions` of the high corner.
    pub group_bounds: Vec<f32>,
    /// `grouped`: per node, its group number, the index of its box in `group_bounds`; `None` for the other presets.
    pub group: Option<Vec<u32>>,
    /// The preset that drew the layout (set by the facade): the one asked for, or the one it was routed to.
    pub drawn_as: &'static str,
    /// Why the layout was drawn as another preset than the one asked for; empty when it wasn't.
    pub drawn_reason: &'static str,
    /// What the automatic settings chose, to read or to pin for a reproducible run (design section 2).
    pub chosen: Chosen,
    /// The measures of section 9.1.
    pub measures: Measures,
    /// The goals the layout could not meet.
    pub missed: Vec<MissedGoal>,
}

/// The measures reported with every layout (design section 9.1).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Measures {
    /// Crossing edge pairs.
    pub crossings: u32,
    /// The sharpest crossing, in degrees.
    pub min_cross_angle: f32,
    /// The median crossing angle, in degrees.
    pub median_cross_angle: f32,
    /// The sum over crossings of cos² of their angle.
    pub shallowness: f32,
    /// Overlapping node boxes.
    pub node_overlaps: u32,
    /// Nodes on an edge they don't touch.
    pub node_edge: u32,
    /// Edges through captions.
    pub caption: u32,
    /// Stress, normalised to the mean edge length.
    pub stress: f32,
    /// The area the nodes fill by their shape, per node, in L².
    pub area: f32,
    /// The bounding box per node, in L².
    pub box_area: f32,
    /// The farthest node's gauge against the layout's own shape.
    pub g_max: f32,
    /// The share of nodes beyond gauge 1.
    pub outside: f32,
    /// Total edge length, in L.
    pub length_sum: f32,
    /// Edge pairs that neither meet nor cross but come too close.
    pub edge_edge: u32,
    /// Edge pairs at a node closer than the minimum angle.
    pub angle: u32,
    /// 2D: the smallest angle between two edges of a node over the even share of its degree (360 degrees over its
    /// neighbours), the mean over the nodes with two neighbours or more: from 0 (edges on top of each other) to 1
    /// (every node's edges spread evenly, or no such node). 0 in 3D, where it isn't measured.
    pub angular_resolution: f32,
    /// Mean edge length, in L.
    pub length_mean: f32,
    /// Sum of squared edge lengths, in L².
    pub length_sq: f32,
    /// How uneven edge lengths are: their standard deviation over their mean.
    pub spread: f32,
    /// The main node's distance from the centre, in mean edge lengths.
    pub centre: f32,
    /// The mean distance between siblings, in mean edge lengths, weighted by how alike they are.
    pub sibling: f32,
    /// The target area per node the size was set to, in L².
    pub target: f32,
    /// The size floor per node (compactness 1), in L².
    pub floor: f32,
    /// Optimiser steps run.
    pub steps: u32,
    /// Whether the work budget ran out while measuring: crossings are then an estimate and the other counts lower
    /// bounds.
    pub partial: bool,
    /// 3D: crossings as seen from the default camera (looking down z).
    pub view_crossings: u32,
    /// 3D: of those, the ones whose edges are apart in depth by at least a node's diameter.
    pub depth_separated: u32,
    /// 3D: the shortest extent along the three principal axes over the longest, from 0 (flat) to 1.
    pub thickness: f32,
}

/// What the automatic settings chose for a layout (design section 2): each field set by the layouts it applies to,
/// `None` elsewhere. Every choice has an option that pins it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chosen {
    /// The engine that drew it: `"energy"`, `"force"` or `"layered"` (pinned by `detail` and the preset).
    pub engine: &'static str,
    /// Which nodes were placed, `"all"` or `"new"` (set by the facade from `place`).
    pub place: &'static str,
    /// `tree` and `radial` with leaf stacking: the block width kept, `Some(0)` for no blocks (`block_width`).
    pub block_width: Option<u32>,
    /// `tree` with subtree rows: the band width kept in L, `Some(0)` for no bands (`band_width`).
    pub band_width: Option<u32>,
    /// `tree` with subtree rows: why it is banded or not: `"wide"` (wider than 4:1, or three times the frame's aspect:
    /// always banded), `"auto"` (auto's pick) or `"on"` (asked for).
    pub band_reason: Option<&'static str>,
    /// `circle`: the start order kept, `"depth-first"`, `"greedy"` or `"input"` (`circle_start`).
    pub circle_start: Option<&'static str>,
    /// `circle`: whether nodes an edge skims were lifted off the ring (`circle_lift`).
    pub circle_lift: Option<bool>,
    /// `layered` and `stack`: how nodes were put on layers, `"longest-path"` or `"breadth"` (`layering`).
    pub layering: Option<&'static str>,
    /// `tree`: the way it grows, `"down"` or `"right"` (`tree_direction`).
    pub tree_direction: Option<&'static str>,
    /// `focus`: the node in the middle, the top node by PageRank unless given (`main_node`).
    pub focus_node: Option<u32>,
    /// `focus`: the rings around the focus node (set by `focus_rings`).
    pub rings: Option<u32>,
    /// `grouped`: where the groups came from, `"group"`, `"node_type"` or `"communities"` (the first the input
    /// carries; pinned by passing `group` or `node_type`).
    pub group_source: Option<&'static str>,
    /// `grouped`: the number of groups.
    pub groups: Option<u32>,
    /// The energy presets in 2D: the start the run began from, `"planar"`, `"classic"`, `"spectral"`, `"pivot"`,
    /// `"rings"`, `"groups"`, `"spiral"` (no edges), `"given"`, `"previous"` (`stress` from previous positions) or
    /// `"origin"` (one node).
    pub start: Option<&'static str>,
    /// The energy presets in 2D: how the run reached its area, `"schedule"` (a floor phase, then the main phase;
    /// the main phase alone at compactness 1),
    /// `"one"` (one phase) or `"floor"` (the floor phase, then one scale step).
    pub area: Option<&'static str>,
    /// `start: Auto`: why it picked its start and area, `"size"` or `"forest"`.
    pub start_reason: Option<&'static str>,
    /// The energy presets that count crossings, in 2D under `budget: "auto"`: the work a move did on average, in grid
    /// entries looked at and node pairs compared, the setup's share included. The run's cap counts in the same units.
    pub crossing_work: Option<u64>,
    /// The iterative engines: the work the run did against its budget (`budget`); `None` for the layouts placed at
    /// create.
    pub budget: Option<BudgetUse>,
    /// `classic`: the gravity it ran with (`gravity`); `None` for the other layouts.
    pub gravity: Option<GravityUse>,
    /// A run ended early by [`crate::Engine::finish`]: the share of its planned work it ran (0 to 1); `None` for a
    /// run that ran to its end. A stopped run's bytes depend on when it was stopped, so it isn't reproducible.
    pub stopped: Option<f32>,
    /// The goals the caller set (a dial, a weight, `compactness` or `shape`), by what the layout that drew it did with
    /// them; empty lists when none was set.
    pub goals: Goals,
    /// Whether the run takes [`crate::Engine::drag`] and [`crate::Engine::release`] (`classic` in 2D, an energy preset
    /// drawn by it included); known at create.
    pub drag: bool,
    /// `restarts` above 1: the runs and the one kept (counted from 0, seed `seed + kept`); `None` for one run.
    pub restarts: Option<[u32; 2]>,
}

/// What a layout does with a goal (a term's dial or weight, `compactness` or `shape`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoalUse {
    /// Applied as an input: the dial or weight changes the layout. A goal set to 0 (off) counts as honoured
    /// everywhere.
    Honoured,
    /// Met by the layout's construction whatever the value; the dial changes nothing.
    Fixed,
    /// Not applied, even where the result happens to meet it (`missed` reports what is measured as unmet).
    Ignored,
}

impl GoalUse {
    /// `"honoured"`, `"fixed"` or `"ignored"`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Honoured => "honoured",
            Self::Fixed => "fixed",
            Self::Ignored => "ignored",
        }
    }
}

/// The goals a caller set, by goal name (a term's name, `"compactness"` or `"shape"`), in [`crate::Term::ALL`] order
/// with `compactness` last.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Goals {
    /// Applied as inputs.
    pub honoured: Vec<&'static str>,
    /// Met by construction; the value changes nothing.
    pub fixed: Vec<&'static str>,
    /// Not applied.
    pub ignored: Vec<&'static str>,
}

/// One goal of a preset, as `preset_dials` lists it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DialUse {
    /// A term's name, or `"compactness"`.
    pub goal: &'static str,
    /// The preset's own value: a term's weight, or the compactness; `None` where the layout has no such value.
    pub value: Option<f64>,
    /// What the layout does with the goal.
    pub status: GoalUse,
}

/// The gravity a `classic` run used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GravityUse {
    /// The pull towards the centre: [`crate::options::AUTO_GRAVITY`] when auto, else the option's.
    pub value: f64,
    /// Whether `gravity` was auto.
    pub auto: bool,
}

/// The work a run did against its budget, in work units (see [`crate::WorkBudget`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BudgetUse {
    /// Units spent.
    pub units: u64,
    /// Units the plan allotted at create: the budget, or less when the preset's own caps need less. An annealing run
    /// cut by its cap under `auto` keeps its whole schedule here, and `units` says how much of it ran.
    pub planned: u64,
    /// Whether the budget was `auto`.
    pub auto: bool,
    /// Whether the budget, not convergence or an iteration cap, shortened the run or a level of it.
    pub cut: bool,
}

impl BudgetUse {
    /// Two runs' use together: units and plans added, cut when either was.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        Self {
            units: self.units.saturating_add(other.units),
            planned: self.planned.saturating_add(other.planned),
            auto: self.auto && other.auto,
            cut: self.cut || other.cut,
        }
    }
}

/// A node or edge type hidden on a lower layer, or a candidate for it (design section 8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HiddenType {
    /// A node type (`true`) or an edge type.
    pub node: bool,
    /// The type's index into the caller's type names.
    pub type_index: u32,
    /// What hiding it takes out of the layout: its nodes plus the edges it hides, as a share of the graph's nodes plus
    /// edges (0 for a type not scored).
    pub score: f32,
    /// Nodes it hides (0 for an edge type).
    pub hidden_nodes: u32,
    /// Whether `auto` may choose it: it hides at most `most_hidden_nodes` of the nodes and `most_hidden_edges` of the
    /// edges (half each by default), and at least one edge stays visible.
    pub eligible: bool,
}

/// A goal the layout could not meet, and by how much (design section 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissedGoal {
    /// The goal.
    pub goal: Goal,
    /// Violations left.
    pub count: u32,
}

/// The goals a layout reports on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    /// Node boxes overlap.
    NodeOverlap,
    /// A node sits on an edge it doesn't touch.
    NodeEdge,
    /// An edge runs through a caption.
    Caption,
    /// More crossings than the preset's target.
    Crossings,
    /// Nodes outside the shape.
    Shape,
    /// Pinned nodes overlap.
    Pinned,
}
