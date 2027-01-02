//! Every option of a layout (design section 2.2): the preset, the mode settings, size, dials and the warm start.

use std::str::FromStr;

use crate::error::{LayoutError, Result};
use crate::math;
use crate::shape::Shape;

/// The engine that draws a preset (design section 6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineKind {
    /// Weighted terms, annealing or SGD and Adam.
    Energy,
    /// Coarsening with Barnes-Hut forces.
    Multilevel,
    /// Layers and orderings.
    Layered,
    /// Two engines together: the layered ordering and the energy spread.
    Composite,
}

impl EngineKind {
    /// The engines the `engine` option names, in its order.
    pub const NAMED: [Self; 3] = [Self::Energy, Self::Multilevel, Self::Layered];

    /// Its name, as `chosen.engine` reports it and the `engine` option takes it: `"energy"`, `"force"` or
    /// `"layered"` (the composite `circle` counts as layered).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Energy => "energy",
            Self::Multilevel => "force",
            Self::Layered | Self::Composite => "layered",
        }
    }

    /// The engine `name` names, as the `engine` option takes it.
    ///
    /// # Errors
    ///
    /// [`LayoutError::UnknownName`] (option `engine`) for another name.
    pub fn parse(name: &str) -> Result<Self> {
        Self::NAMED
            .into_iter()
            .find(|kind| kind.name() == name)
            .ok_or_else(|| LayoutError::UnknownName {
                option: "engine",
                name: name.to_owned(),
            })
    }

    /// The preset the `engine` option picks when no preset is given: the engine with its neutral settings
    /// (`kosmeo`, the default weights; `classic`, every force option at its default; `layered`).
    #[must_use]
    pub fn neutral(self) -> Preset {
        match self {
            Self::Energy => Preset::Kosmeo,
            Self::Multilevel => Preset::Classic,
            Self::Layered | Self::Composite => Preset::Layered,
        }
    }

    /// Whether this engine draws `preset` (below `exact_below` nodes).
    #[must_use]
    pub fn owns(self, preset: Preset) -> bool {
        preset.engine().name() == self.name()
    }
}

macro_rules! named_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$vmeta])* $variant),+
        }

        impl $name {
            /// Every value, in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The name used in options, presets and the bindings.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            /// The value with this name, if any.
            fn from_name(text: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|value| value.name() == text)
            }
        }
    };
}

named_enum! {
    /// A named layout: the presets chosen on the lab page and the layouts built after them (design section 10).
    Preset {
        /// The classic force-directed look. Not the default preset: that is [`Preset::Kosmeo`].
        Classic = "classic",
        /// The two-phase energy at the default weights, compactness 0.5. The default preset.
        Kosmeo = "kosmeo",
        /// Stress only: drawn distances follow hop distances.
        Stress = "stress",
        /// Spring-electrical forces on a coarsened hierarchy.
        Multilevel = "multilevel",
        /// Spring forces (the `repel` term, no stress) with the energy's crossing and clearance terms, from the
        /// spectral start (Pivot MDS on large graphs): the lab's spectral+springs.
        Springs = "springs",
        /// A focus node in the middle (`main_node`, else the top node by PageRank), every other node on a ring by
        /// its hops or rank (`focus_rings`). Annealed below 1,000 nodes (slow from a few hundred), built as `orbit` is from there.
        Focus = "focus",
        /// Edges flowing one way in layers.
        Layered = "layered",
        /// A tree from a root, each depth a row.
        Tree = "tree",
        /// The same depths as rings around the root.
        Radial = "radial",
        /// Each subtree on a small circle around its parent.
        Balloon = "balloon",
        /// Nodes of one group in their own region: `group`, else `node_type`, else communities (Louvain). Energy
        /// engine, 2D, below 1,000 nodes; slow from a few hundred nodes.
        Grouped = "grouped",
        /// Every node on the rim; `ball` in 3D, every node on a sphere.
        Circle = "circle",
    }
}

impl Preset {
    /// The engine that draws this preset.
    pub fn engine(self) -> EngineKind {
        match self {
            Self::Kosmeo | Self::Stress | Self::Springs | Self::Focus | Self::Grouped => {
                EngineKind::Energy
            }
            Self::Classic | Self::Multilevel => EngineKind::Multilevel,
            Self::Layered | Self::Tree | Self::Radial | Self::Balloon => EngineKind::Layered,
            Self::Circle => EngineKind::Composite,
        }
    }

    /// The name this layout also answers to in 3D, for layouts with a 3D form of their own: an alias for the preset
    /// with `dimensions: 3` (`ball` is `circle` in 3D). The other presets keep their name in 3D.
    pub fn name_3d(self) -> Option<&'static str> {
        match self {
            Self::Focus => Some("orbit"),
            Self::Layered => Some("stack"),
            Self::Tree => Some("cone"),
            Self::Radial => Some("onion"),
            Self::Balloon => Some("bubble"),
            Self::Grouped => Some("islands"),
            Self::Circle => Some("ball"),
            _ => None,
        }
    }

    /// The name that fits these dimensions: the 3D name in 3D where there is one.
    pub fn name_in(self, dimensions: Dimensions) -> &'static str {
        match (dimensions, self.name_3d()) {
            (Dimensions::Three, Some(name)) => name,
            _ => self.name(),
        }
    }

    /// A preset by its name or its 3D name; a 3D name also gives `Some(Dimensions::Three)`.
    ///
    /// # Errors
    ///
    /// [`LayoutError::UnknownPreset`] for a name that is neither.
    pub fn parse(text: &str) -> Result<(Self, Option<Dimensions>)> {
        Self::from_name(text)
            .map(|preset| (preset, None))
            .or_else(|| {
                Self::ALL
                    .iter()
                    .find(|preset| preset.name_3d() == Some(text))
                    .map(|&preset| (preset, Some(Dimensions::Three)))
            })
            .ok_or_else(|| LayoutError::UnknownPreset(text.to_owned()))
    }
}

/// By name or 3D name; the 3D name's dimensions are dropped here (see [`Preset::parse`] and [`LayoutOptions::named`]).
impl FromStr for Preset {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::parse(text).map(|(preset, _)| preset)
    }
}

named_enum! {
    /// A term of the energy (design section 4.1); each has a dial and a raw weight.
    Term {
        /// Drawn distance against hop distance.
        Stress = "stress",
        /// Node boxes (node and caption) apart.
        Node = "node",
        /// Edges clear of the nodes they don't touch.
        NodeEdge = "node_edge",
        /// Edges that neither meet nor cross kept apart.
        EdgeEdge = "edge_edge",
        /// Edges clear of captions.
        Label = "label",
        /// Edge crossings.
        Cross = "cross",
        /// How shallow each crossing is.
        CrossAngle = "cross_angle",
        /// Edges at a node at least the minimum angle apart.
        Angle = "angle",
        /// Edges at a node spread evenly.
        Fan = "fan",
        /// Edge length.
        Length = "length",
        /// Nodes with the same neighbours by the same edge type kept near each other.
        Sibling = "sibling",
        /// Important nodes near the middle.
        Centre = "centre",
        /// Nodes inside the shape.
        Shape = "shape",
        /// Nodes near where they were.
        Stability = "stability",
        /// 3D: edges that cross from the default camera kept apart in depth.
        Depth = "depth",
        /// 3D: x and y near the 2D layout.
        Anchor = "anchor",
        /// All node pairs pushed apart, the electrical half of the spring-electrical model (off by default).
        Repel = "repel",
    }
}

impl FromStr for Term {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::from_name(text).ok_or_else(|| LayoutError::UnknownTerm(text.to_owned()))
    }
}

named_enum! {
    /// How a force layout sets its steps (design section 18.1).
    Motion {
        /// One speed for the whole layout: settles in fewer iterations, with fewer crossings on the ladder. The default.
        Fast = "fast",
        /// A speed per node: steadier frames for animated settling.
        Smooth = "smooth",
    }
}

impl Default for Motion {
    fn default() -> Self {
        Self::Fast
    }
}

impl FromStr for Motion {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::from_name(text).ok_or_else(|| LayoutError::UnknownName {
            option: "motion",
            name: text.to_owned(),
        })
    }
}

named_enum! {
    /// Where `classic` puts hubs (design section 18.1): its attraction at each end of an edge scaled by that node's
    /// mass (1 plus its weighted degree).
    Hubs {
        /// Attraction times the node's mass over the mean mass, which draws hubs inwards.
        Centre = "centre",
        /// Plain attraction. The default.
        Neutral = "neutral",
        /// Attraction times the mean mass over the node's mass, which pushes hubs to the outside.
        Outside = "outside",
    }
}

impl Default for Hubs {
    fn default() -> Self {
        Self::Neutral
    }
}

impl FromStr for Hubs {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::from_name(text).ok_or_else(|| LayoutError::UnknownName {
            option: "hubs",
            name: text.to_owned(),
        })
    }
}

named_enum! {
    /// How `tree` places nodes in a row (design section 10, Steven 2026-12-02).
    TreeStyle {
        /// Parents centred over their children, mirrored subtrees mirrored (Buchheim, Jünger and Leipert).
        Tidy = "tidy",
        /// Each node aligned with a median neighbour and the rows packed (Brandes and Köpf); narrower on
        /// irregular trees.
        Compact = "compact",
    }
}

named_enum! {
    /// An automatic choice that can be made by hand (design section 2: automatic choices sit behind an auto setting).
    Switch {
        /// The library decides, and the result reports what it chose (`chosen`).
        Auto = "auto",
        /// Always.
        On = "on",
        /// Never.
        Off = "off",
    }
}

impl Switch {
    /// The switch named `text`, `true`/`false` read as on/off, for `option`.
    ///
    /// # Errors
    ///
    /// [`LayoutError::UnknownName`] for anything else.
    pub fn parse(option: &'static str, text: &str) -> Result<Self> {
        match text {
            "true" => Ok(Self::On),
            "false" => Ok(Self::Off),
            _ => Self::from_name(text).ok_or_else(|| LayoutError::UnknownName {
                option,
                name: text.to_owned(),
            }),
        }
    }
}

named_enum! {
    /// How much of the energy engine a large graph gets.
    Detail {
        /// The energy engine at any size, but for `springs`, drawn as `classic` from the lower of `exact_below` and
        /// 5,000 nodes (its repel term compares every pair).
        Auto = "auto",
        /// The energy engine at any size; `springs` refuses from the lower of `exact_below` and 5,000 nodes.
        Full = "full",
        /// The energy presets but `focus` and `grouped` are drawn as `classic` from the lower of `exact_below` and
        /// 5,000 nodes: seconds
        /// instead of minutes on large graphs, with more crossings.
        Fast = "fast",
    }
}

impl FromStr for Detail {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::from_name(text).ok_or_else(|| LayoutError::UnknownName {
            option: "detail",
            name: text.to_owned(),
        })
    }
}

named_enum! {
    /// What runs the layout. The bytes are the same either way.
    Device {
        /// The GPU where the host has one that is faster, else the CPU.
        Auto = "auto",
        /// The CPU.
        Cpu = "cpu",
        /// The GPU. Only the browser package's `runLayout` reaches one, so [`LayoutOptions`] with it are refused.
        Gpu = "gpu",
    }
}

impl FromStr for Device {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::from_name(text).ok_or_else(|| LayoutError::UnknownName {
            option: "device",
            name: text.to_owned(),
        })
    }
}

named_enum! {
    /// Which way `tree` grows.
    TreeDirection {
        /// Down, or to the right when the frame draws that with fewer overlaps and nodes on edges.
        Auto = "auto",
        /// The root at the top, each depth a row.
        Down = "down",
        /// The root at the left, each depth a column.
        Right = "right",
    }
}

impl FromStr for TreeDirection {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::from_name(text).ok_or_else(|| LayoutError::UnknownName {
            option: "tree_direction",
            name: text.to_owned(),
        })
    }
}

named_enum! {
    /// The order `circle` sifts from.
    CircleStart {
        /// The depth-first, greedy or input order, whichever crosses least.
        Auto = "auto",
        /// Depth first from the main node: a tree on the circle without crossings.
        DepthFirst = "depth-first",
        /// The most-placed-neighbours greedy order (Baur and Brandes).
        Greedy = "greedy",
        /// The nodes in index order: often already good when the caller's order follows the graph.
        Input = "input",
    }
}

impl FromStr for CircleStart {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::from_name(text).ok_or_else(|| LayoutError::UnknownName {
            option: "circle_start",
            name: text.to_owned(),
        })
    }
}

named_enum! {
    /// How `layered` and `stack` put nodes on layers.
    Layering {
        /// The longest path from a source, after reversing the edges that close cycles: edges point down.
        LongestPath = "longest-path",
        /// Hops from each component's root over the undirected graph: every edge within a layer or to the next.
        Breadth = "breadth",
        /// Breadth when more than a tenth of the edges close cycles (the input carries no real direction), else the
        /// longest path.
        Auto = "auto",
    }
}

impl Default for Layering {
    fn default() -> Self {
        Self::Auto
    }
}

impl FromStr for Layering {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::from_name(text).ok_or_else(|| LayoutError::UnknownName {
            option: "layering",
            name: text.to_owned(),
        })
    }
}

impl Default for TreeStyle {
    fn default() -> Self {
        Self::Compact
    }
}

impl FromStr for TreeStyle {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::from_name(text).ok_or_else(|| LayoutError::UnknownName {
            option: "tree_style",
            name: text.to_owned(),
        })
    }
}

named_enum! {
    /// Which move cap a warm start keeps to (design section 11).
    MoveKind {
        /// Sliders, edits, expanded nodes and mode switches: [`MoveCap::change`]. The default.
        Change = "change",
        /// A type hidden or shown: [`MoveCap::hide`].
        Hide = "hide",
    }
}

impl Default for MoveKind {
    fn default() -> Self {
        Self::Change
    }
}

impl FromStr for MoveKind {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::from_name(text).ok_or_else(|| LayoutError::UnknownName {
            option: "move_kind",
            name: text.to_owned(),
        })
    }
}

named_enum! {
    /// Which nodes a warm start places (design section 11).
    Place {
        /// Every node: the placed ones move within the move cap. The default.
        All = "all",
        /// Only the nodes without a `previous` position: the others stay exactly still.
        New = "new",
    }
}

impl Default for Place {
    fn default() -> Self {
        Self::All
    }
}

impl FromStr for Place {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::from_name(text).ok_or_else(|| LayoutError::UnknownName {
            option: "place",
            name: text.to_owned(),
        })
    }
}

/// 2D or 3D positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Dimensions {
    /// x, y.
    #[default]
    Two,
    /// x, y, z.
    Three,
}

impl Dimensions {
    /// The number of floats per node in the positions.
    pub fn count(self) -> usize {
        match self {
            Self::Two => 2,
            Self::Three => 3,
        }
    }
}

/// Which types to hide on a lower layer, the 2.5D mode (design section 8): one option for node and edge types, so
/// `Auto` chooses across both.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Hide {
    /// Nothing hidden.
    #[default]
    None,
    /// The node or edge type that takes out the most nodes plus edges, within `most_hidden_nodes` and
    /// `most_hidden_edges`.
    Auto,
    /// These types, by index into the caller's type names: a node type, an edge type, or both.
    Types {
        /// The node type to hide.
        node: Option<u32>,
        /// The edge type to hide.
        edge: Option<u32>,
    },
    /// Every type listed, by index into the caller's type names, hidden together on the one layer. A type listed
    /// twice is hidden once; two empty lists hide nothing.
    Several {
        /// The node types to hide.
        node: Vec<u32>,
        /// The edge types to hide.
        edge: Vec<u32>,
    },
}

named_enum! {
    /// What sets the ring of each node in `focus` (design section 10): hops from the focus node, or a score, the
    /// highest nearest the middle.
    FocusRings {
        /// Hops from the focus node.
        Hops = "hops",
        /// Degree.
        Degree = "degree",
        /// PageRank.
        PageRank = "pagerank",
    }
}

impl Default for FocusRings {
    fn default() -> Self {
        Self::Hops
    }
}

impl FromStr for FocusRings {
    type Err = LayoutError;

    fn from_str(text: &str) -> Result<Self> {
        Self::from_name(text).ok_or_else(|| LayoutError::UnknownName {
            option: "focus_rings",
            name: text.to_owned(),
        })
    }
}

/// The work units of `budget: auto` on the force engine, for one call (every candidate and every run of the 2.5D mode
/// together). What the schedule without a budget spent at 9,001 nodes / 36,004 edges on 2026-12-03
/// (`kosmeo-multilevel/examples/budget_ladder.rs --spend`): 91,960,825 force evaluations on gnm and 90,737,723 on
/// clustered, rounded up. That schedule fits grafeo-ui's interactive target, so 9,001 nodes keeps its time and larger
/// graphs stop at it. A placeholder: grafeo-ui's Chrome calibration against the 900 ms target sets the final number.
pub const AUTO_UNITS: u64 = 92_000_000;

/// `classic`'s gravity with `gravity: None` ("auto") in 2D, the same at every size.
pub const AUTO_GRAVITY: f64 = 0.05;

/// `classic`'s gravity with `gravity: None` ("auto") in 3D: at [`AUTO_GRAVITY`] its forces settle flat on small or
/// sparse graphs (karate's smallest principal spread a quarter of its largest), at 0.2 they hold a round form.
pub const AUTO_GRAVITY_3D: f64 = 0.2;

/// `classic`'s gravity with `gravity: None` ("auto") in `dimensions`.
pub fn auto_gravity(dimensions: Dimensions) -> f64 {
    match dimensions {
        Dimensions::Two => AUTO_GRAVITY,
        Dimensions::Three => AUTO_GRAVITY_3D,
    }
}

/// `kosmeo`'s coarse path refines with `classic`'s forces at this gravity in 2D when `gravity` is `None`: their
/// pull at [`AUTO_GRAVITY`] draws `classic`'s round disc of blobs, this weaker one keeps the energy engine's coarse
/// layout of types and branches (Steven, 2026-12-19, from a spike at 0, 0.01 and 0.03).
pub const COARSE_GRAVITY: f64 = 0.01;

/// The coarse path's gravity with `gravity: None` in 3D: a fifth of [`AUTO_GRAVITY_3D`], as 2D's is of
/// [`AUTO_GRAVITY`]. On the 13 sparse example graphs above 300 nodes it leaves no overlaps, as 0.2 and `classic` do,
/// and keeps each graph's smallest principal spread at 0.61 or more of its largest (0.02 lets two fall to 0.51;
/// measured 2026-12-20).
pub const COARSE_GRAVITY_3D: f64 = 0.04;

/// The coarse path's gravity with `gravity: None` in `dimensions`.
pub fn coarse_gravity(dimensions: Dimensions) -> f64 {
    match dimensions {
        Dimensions::Two => COARSE_GRAVITY,
        Dimensions::Three => COARSE_GRAVITY_3D,
    }
}

/// How much work an iterative layout may do (design section 2.4): a count of work units, the same on every machine,
/// never a time. A force run counts its force evaluations, each iteration: the Barnes-Hut node-body pairs, plus one
/// per node and one per edge of the level it iterates on; an annealing run counts one unit per move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkBudget {
    /// The library's budget: on the force engine [`AUTO_UNITS`], set so a 9,001-node graph takes the time it took
    /// before the budget. The annealing engine keeps its own schedule (`steps_per_node`) up to a cap on the work of its
    /// moves, counted as the grid entries looked at and the node pairs compared, its setup included: a run past it
    /// skips moves, cooling by its work, and ends by the cap. Graphs that converge sooner stop sooner. The default.
    #[default]
    Auto,
    /// At most this many units, planned across the run so a cut run is the best layout for that work. Above 0. The
    /// force engine checks it between iterations, so a run may overshoot it by the one iteration that crossed it; the
    /// annealing engine stops on it exactly; `kosmeo`'s `classic` start (from 50 nodes) takes a quarter of it, the
    /// annealing the rest. `grouped` built of `classic` runs shares it between them by nodes and edges; `focus` built
    /// at create takes it and spends none. The layouts placed at create at every size (`layered`, `tree`, `radial`,
    /// `balloon`, `circle`) refuse it.
    Units(u64),
}

/// Where a layout starts (design section 5).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Start {
    /// The preset's own start.
    #[default]
    Preset,
    /// These positions, `dimensions` floats per node.
    Given(Vec<f32>),
    /// The energy engine picks start and area by the graph (`kosmeo`'s own start). With edges: below 50 nodes the
    /// planar start and one phase; from 50 `classic`'s result as the start and the floor phase alone; a forest at any
    /// size the planar start and the floor phase, keeping no move that adds a crossing. Without edges the spiral start
    /// and the schedule; one node at the origin. `chosen.start` reports the pick and why.
    Auto,
    /// The spectral start (Hall's quadratic placement).
    Spectral,
    /// The planar start (design section 5): a maximal planar subgraph drawn without crossings. Chosen, it stays at
    /// every size; its work caps keep it near a second up to the energy engine's node limit.
    Planar,
    /// The pivot start: Pivot MDS refined by stress SGD, O(k (n + m)); what a preset's start becomes from the lower
    /// of `exact_below` and 5,000 nodes up.
    Pivot,
}

/// A named start, as the bindings take it: `"preset"`, `"spectral"`, `"planar"` or `"pivot"`.
impl FromStr for Start {
    type Err = LayoutError;

    fn from_str(name: &str) -> Result<Self> {
        match name {
            "preset" => Ok(Self::Preset),
            "auto" => Ok(Self::Auto),
            "spectral" => Ok(Self::Spectral),
            "planar" => Ok(Self::Planar),
            "pivot" => Ok(Self::Pivot),
            other => Err(LayoutError::UnknownName {
                option: "start",
                name: other.to_owned(),
            }),
        }
    }
}

/// The largest mean move of a warm start, in edge lengths (design section 11).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveCap {
    /// Sliders, edits, expanded nodes and mode switches.
    pub change: f32,
    /// A type hidden or shown.
    pub hide: f32,
}

impl Default for MoveCap {
    fn default() -> Self {
        Self {
            change: 0.5,
            hide: 1.5,
        }
    }
}

/// The options of one layout. Options set here win over the preset's.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutOptions {
    /// The named layout; [`Preset::Kosmeo`] unless set.
    pub preset: Preset,
    /// 2D or 3D.
    pub dimensions: Dimensions,
    /// The types to hide on a lower layer (2.5D; in 3D one band behind the visible part).
    pub hide: Hide,
    /// With `hide`: the most derived edges (A-X-B through a hidden X) per hidden node; the rest are dropped.
    pub derived_cap: u32,
    /// `focus` only: what sets each node's ring.
    pub focus_rings: FocusRings,
    /// The outline to fill.
    pub shape: Shape,
    /// 0 to 1: 1 is the tightest area the node boxes fit into, 0 nine times it; `None` takes the preset's.
    pub compactness: Option<f32>,
    /// Dials from 0 to 1 per term (0 switches it off, 0.5 keeps the default, 1 is ten times it).
    pub dials: Vec<(Term, f32)>,
    /// Raw weights per term; they win over the dials.
    pub term_weights: Vec<(Term, f32)>,
    /// The node to put in the middle; `None` takes the top node by PageRank.
    pub main_node: Option<u32>,
    /// `focus` only: the weight of the `ring` term, per node; `None` keeps the preset's (50,000).
    pub ring_weight: Option<f32>,
    /// `grouped` only: the weight of the `group` term, per node; `None` keeps the preset's (10,000,000).
    pub group_weight: Option<f32>,
    /// Warm start: `dimensions` floats per node, NaN for nodes without one.
    pub previous: Option<Vec<f32>>,
    /// Per node, `true` keeps its `previous` position exactly.
    pub pinned: Option<Vec<bool>>,
    /// The cap on the mean move of a warm start.
    pub move_cap: MoveCap,
    /// Which of the two caps applies.
    pub move_kind: MoveKind,
    /// With `previous`: [`Place::New`] keeps every node that has a previous position exactly still and places only
    /// the others (incremental placement, `classic` in 2D).
    pub place: Place,
    /// How `tree` places nodes in a row: compact unless tidy is asked for (design section 10).
    pub tree_style: TreeStyle,
    /// `layered` and `stack`: how nodes are put on layers.
    pub layering: Layering,
    /// `tree` and `radial`: a node's leaf children in a block of short rows under it (fan rows, no nodes on edges).
    /// `Auto` (the default) searches the block width for the frame's aspect (4:3 without a frame; `radial`: the
    /// smallest drawing) and keeps the blocks only when they beat the drawing without; `On` always stacks; `Off`
    /// keeps every leaf in its row or on its ring.
    pub leaf_stacking: Switch,
    /// With leaf stacking: leaves to a block's top row; `None` searches it.
    pub block_width: Option<u32>,
    /// `tree`: subtree rows, a component root's child subtrees wrapped into bands under it, each band's edges passing
    /// clear of the bands above. `Auto` (the default) searches the band width for the frame's aspect (4:3 without a
    /// frame) and keeps the bands only when they beat the drawing without, except past three times that aspect (4:1
    /// without a frame), where a tree is always banded, as `layered` wraps; `On` always bands; `Off` keeps one row.
    pub subtree_rows: Switch,
    /// With subtree rows: the widest a band may be, in L; `None` searches it.
    pub band_width: Option<u32>,
    /// `Auto` (the default): the energy engine at any size (up to the node limit), but `springs` is drawn by the force
    /// engine with `classic`'s forces from the lower of `exact_below` and 5,000 nodes; `Full` keeps `springs` too (it
    /// refuses there); `Fast` draws the energy presets but `focus` and `grouped` with `classic`'s forces from there.
    pub detail: Detail,
    /// The energy engine's exact mode ends at the lower of this and 5,000 nodes (its hop table grows with the square
    /// of the nodes): from there up it compares edge and pivot pairs instead of every pair, and a preset's own
    /// start gives way to the pivot start (`focus` and `grouped` keep their ring and group starts; `start: Auto` keeps its
    /// pick). With `detail: Fast` the energy presets are drawn as `classic` from there up.
    pub exact_below: u32,
    /// `hide: Auto`: the largest share of the nodes a type may hide and still be chosen.
    pub most_hidden_nodes: f32,
    /// `hide: Auto`: the largest share of the edges a type may hide and still be chosen.
    pub most_hidden_edges: f32,
    /// `layered`: the most nodes network simplex assigns layers for; longest path above.
    pub simplex_up_to: u32,
    /// `layered`: the most nodes the ordering swaps neighbours with equal crossings for.
    pub equal_swaps_up_to: u32,
    /// `tree` compact and `layered`: the most nodes plus edges network-simplex coordinates run on; Brandes and Kopf above.
    pub x_simplex_up_to: u32,
    /// `circle`: the most nodes the ring order is sifted for; the start order alone above.
    pub sift_up_to: u32,
    /// `tree`: which way it grows; `Auto` (the default) turns it to the right only with a frame it fits better.
    pub tree_direction: TreeDirection,
    /// `circle`: the start order: `Auto` (the default) keeps the depth-first, greedy or input order with the fewest
    /// crossings.
    pub circle_start: CircleStart,
    /// `circle`: lift the nodes an edge skims off the ring, out past the circle. Off by default: every node on the
    /// ring at equal angles.
    pub circle_lift: bool,
    /// With `previous`: the node whose new neighbours are being shown (an expansion). The nodes without a previous
    /// position start in rings around it, as grafeo-ui seeds them; without it, each starts next to its placed
    /// neighbours.
    pub anchor: Option<u32>,
    /// The ideal edge length L, the unit of every distance-like option.
    pub edge_length: f32,
    /// The seed of the generator.
    pub seed: u64,
    /// A cap on the optimiser's iterations; the caller enforces any time cap.
    pub max_iterations: Option<u32>,
    /// The work the optimiser may do, in units; whichever of it and `max_iterations` comes first applies.
    pub budget: WorkBudget,
    /// Where the layout starts.
    pub start: Start,
    /// Annealing moves per node. Where they anneal in 2D, `focus` makes a quarter of them and `springs` half from 50 to
    /// 999 nodes, unless `budget` is a number or `detail` is `Full`.
    pub steps_per_node: u32,
    /// How far the size floor may grow, in multiples of the node boxes' area (design section 4.4).
    pub floor_cap: f32,
    /// Whether the hard projection (design section 7) runs on the result.
    pub project: bool,
    /// `On`: a last pass clears the overlaps between node boxes the finish leaves, on every preset
    /// ([`crate::clear::clear_overlaps`]). The layout grows as far as that takes, past `floor_cap` and `compactness`
    /// too; with pinned nodes it doesn't grow. With a frame it is [`LayoutOptions::frame_push`] instead. `Auto` (the
    /// default) leaves them, as `Off` does, except on `kosmeo`'s coarse path, which clears them.
    pub clear_overlaps: Switch,
    /// How a force layout sets its steps; `None` is `fast`.
    pub motion: Option<Motion>,
    /// `classic`: where hubs go ([`Hubs::Outside`] pushes them outward); the other presets ignore it.
    pub hubs: Hubs,
    /// `classic`: 0 to 1, a blend from linear attraction (0, the default) towards logarithmic attraction, `ln(1 + d)` (1).
    pub cluster_separation: f64,
    /// `classic`: the pull towards the centre, at least 0; `None` ("auto") is [`AUTO_GRAVITY`] in 2D and
    /// [`AUTO_GRAVITY_3D`] in 3D, and [`coarse_gravity`] on `kosmeo`'s coarse path.
    pub gravity: Option<f64>,
    /// `classic`: gravity growing with distance rather than constant; on by default.
    pub gravity_grows: bool,
    /// `classic`: each edge's attraction is scaled by its weight (`GraphInput::edge_weights`) to this power, at least 0;
    /// 1 by default, 0 ignores the weights in the attraction.
    pub edge_weight_power: f64,
    /// `classic`: the smaller components and isolated nodes packed in near the main body, this far outside its circle,
    /// in L, at least 0; `None` leaves them where gravity holds them. 1 by default.
    pub pack: Option<f64>,
    /// `classic`: the Barnes-Hut accuracy, tested per leaf: a cell counts as one body when its side over its
    /// distance is below it; 0 sums every pair. 0.9 by default.
    pub theta: f64,
    /// The stage the layout will be fitted to, `[width, height]` in drawn units (pixels), when the renderer fits it:
    /// node sizes and captions are then in those units, and the result is projected and measured as drawn.
    pub frame: Option<[f32; 2]>,
    /// With a frame, how far the push that separates node circles as drawn may move a node, in multiples of its
    /// radius: `None` (the default) is no push, the layout only shaped to fill the frame; `f32::INFINITY` an
    /// uncapped push. Without edges an unset cap is an uncapped push, and the push separates the captions too.
    pub push_cap: Option<f32>,
    /// Whether `result()` takes the full measures (crossings, overlaps, stress and the rest); `None` takes them
    /// without a frame and skips them with one, where `result()` has to be quick (design section 2.4).
    pub measures: Option<bool>,
    /// The most candidate checks `result()` spends on the projection and the measures, so it returns quickly after
    /// any `step(n)` (no clock; the same work every run). When it runs out, the projection stops where it is and the
    /// measures are marked partial.
    pub result_budget: u64,
    /// The engine constants that shape the output, each at today's value unless set (`tuning` in the bindings, an object
    /// of [`TUNING`] names to numbers).
    pub tuning: Tuning,
    /// The energy presets: runs from `seed` to `seed + restarts - 1`, the one of lowest energy kept and reported in
    /// `chosen.restarts`; 1 (the default) is one run. A whole number from 1 to 100.
    pub restarts: u32,
    /// What runs the layout: `Auto` (the default) and `Cpu` are the CPU here; `Gpu` is refused.
    pub device: Device,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            preset: Preset::Kosmeo,
            dimensions: Dimensions::Two,
            hide: Hide::None,
            derived_cap: 10,
            focus_rings: FocusRings::Hops,
            shape: Shape::default(),
            compactness: None,
            dials: Vec::new(),
            term_weights: Vec::new(),
            main_node: None,
            ring_weight: None,
            group_weight: None,
            previous: None,
            pinned: None,
            move_cap: MoveCap::default(),
            move_kind: MoveKind::Change,
            place: Place::All,
            tree_style: TreeStyle::Compact,
            layering: Layering::Auto,
            leaf_stacking: Switch::Auto,
            block_width: None,
            subtree_rows: Switch::Auto,
            band_width: None,
            detail: Detail::Auto,
            exact_below: 1_000,
            most_hidden_nodes: 0.5,
            most_hidden_edges: 0.5,
            simplex_up_to: 1_000,
            equal_swaps_up_to: 1_000,
            x_simplex_up_to: 4_000,
            sift_up_to: 2_000,
            circle_start: CircleStart::Auto,
            circle_lift: false,
            tree_direction: TreeDirection::Auto,
            anchor: None,
            edge_length: 55.0,
            seed: 7,
            max_iterations: None,
            budget: WorkBudget::Auto,
            start: Start::Preset,
            steps_per_node: 1000,
            floor_cap: 8.0,
            project: true,
            clear_overlaps: Switch::Auto,
            motion: None,
            hubs: Hubs::Neutral,
            cluster_separation: 0.0,
            gravity: None,
            gravity_grows: true,
            edge_weight_power: 1.0,
            pack: Some(1.0),
            theta: 0.9,
            frame: None,
            push_cap: None,
            measures: None,
            result_budget: crate::budget::RESULT_BUDGET,
            tuning: Tuning::DEFAULT,
            restarts: 1,
            device: Device::Auto,
        }
    }
}

/// `place: "new"`: how far a new node may end from its origin, in edge lengths.
pub const PLACE_REACH: f64 = 2.0;
/// A drag after done: the hops around the dragged node that relax.
pub const DRAG_HOPS: u32 = 3;
/// A drag after done: the most nodes that relax, in whole rings past the first.
pub const DRAG_REGION: u32 = 1_000;
/// A drag after done: the most iterations a drag or an unpin reopens.
pub const DRAG_CAP: u32 = 100;

/// The engine constants that shape the output, each at today's value unless set (`tuning` in the bindings, an object
/// of [`TUNING`] names to numbers).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    /// `place: "new"`: how far a new node may end from its origin, in edge lengths.
    pub place_reach: f64,
    /// A drag after done: the hops around the dragged node that relax.
    pub drag_hops: u32,
    /// A drag after done: the most nodes that relax, in whole rings past the first.
    pub drag_region: u32,
    /// A drag after done: the most iterations a drag or an unpin reopens.
    pub drag_cap: u32,
    /// The energy engine from `exact_below` nodes: the pivots the stress pairs are measured from. `stress` without other
    /// goals takes more below 10,000 nodes: as many times this as the graph is smaller.
    pub pivots: u32,
    /// `place: "new"`: the gap between the rings new nodes are seeded on around a node, in its sizes.
    pub seed_gap: f64,
    /// `place: "new"`: the first seed ring's radius, in the node's sizes.
    pub first_ring: f64,
    /// `place: "new"`: how far apart new nodes with no placed neighbour are seeded, in edge lengths.
    pub beside: f64,
    /// The force engine: coarsening stops at a level that keeps more than this share of the nodes.
    pub shrink: f64,
    /// The force engine: the factor the room grows by while its nodes overlap.
    pub room_step: f64,
    /// The share of nodes that may lie beyond the circle a frame's fit is set by.
    pub outlier_share: f64,
    /// How far past that circle, as a share of its radius, an outlier is pulled in to.
    pub outlier_margin: f64,
    /// With a frame: the most a layout is stretched along an axis towards the frame's aspect.
    pub frame_stretch: f64,
    /// The energy engine: the area at compactness 0 over the area at 1.
    pub area_range: f64,
    /// The energy engine: the floor phase's share of the moves.
    pub floor_phase: f64,
    /// The energy engine: the moves of a run in one phase, as a share of the schedule.
    pub one_phase: f64,
    /// The energy engine: the factor the size floor grows by while nodes overlap.
    pub floor_step: f64,
    /// The energy engine: the start drawn in about its centre by this factor before the run.
    pub start_scale: f64,
    /// The energy engine: a move's reach at the start, in the layout's units, falling to 0.07 at the end.
    pub move_reach: f64,
    /// The energy engine: the rounds a phase checks its area in.
    pub rounds: u32,
    /// The energy engine: the clearance the node term keeps between node boxes, in edge lengths.
    pub delta_node: f64,
    /// The energy engine: the clearance between a node and an edge, in edge lengths.
    pub delta_node_edge: f64,
    /// The energy engine: the clearance between two edges, in edge lengths.
    pub delta_edge_edge: f64,
    /// The energy engine: the clearance between a caption and an edge, in edge lengths.
    pub delta_label: f64,
    /// The energy engine: the most nodes `exact_below` keeps every pair for.
    pub exact_cap: u32,
    /// `start: "auto"`: from this many nodes the energy engine starts from `classic`'s result.
    pub auto_band: u32,
    /// 3D energy layouts: the ball term's weight.
    pub ball_weight: f64,
    /// The energy engine's `angle` term: the smallest angle between edges at a node, in degrees.
    pub min_angle: f64,
    /// How far an edge passes clear of a node's circle, in drawn units, measured and projected.
    pub edge_clearance: f64,
    /// How close two edges may come before the measure counts them, in drawn units.
    pub edge_edge_gap: f64,
    /// The radius of a node without a size, in drawn units.
    pub default_radius: f64,
    /// How far right of a node's centre its caption starts, in drawn units.
    pub caption_gap: f64,
    /// `kosmeo` under `detail: "auto"`: above this many nodes (or `exact_below`, whichever is lower) the graph is
    /// coarsened to at most this many, the energy engine lays that out and `classic`'s forces refine it.
    pub coarse_target: u32,
}

impl Tuning {
    /// Every key at today's value.
    pub const DEFAULT: Self = Self {
        place_reach: PLACE_REACH,
        drag_hops: DRAG_HOPS,
        drag_region: DRAG_REGION,
        drag_cap: DRAG_CAP,
        pivots: crate::pairs::PIVOTS_KEY,
        seed_gap: crate::warm::SEED_GAP,
        first_ring: crate::warm::FIRST_RING,
        beside: crate::warm::BESIDE,
        shrink: 0.75,
        room_step: 1.1,
        outlier_share: crate::project::OUTLIER_SHARE,
        outlier_margin: crate::project::OUTLIER_MARGIN,
        frame_stretch: crate::project::FRAME_STRETCH,
        area_range: 3.6,
        floor_phase: 0.3,
        one_phase: 0.6,
        floor_step: 1.1,
        start_scale: 0.6,
        move_reach: 1.6,
        rounds: 8,
        delta_node: 0.4,
        delta_node_edge: 0.3,
        delta_edge_edge: 0.15,
        delta_label: 0.12,
        exact_cap: crate::pairs::EXACT_CAP,
        auto_band: 50,
        ball_weight: 1_000.0,
        min_angle: 25.0,
        edge_clearance: crate::measure::EDGE_CLEARANCE,
        edge_edge_gap: crate::measure::EDGE_EDGE_GAP,
        default_radius: crate::boxes::DEFAULT_RADIUS,
        caption_gap: crate::boxes::CAPTION_GAP,
        coarse_target: 300,
    };
}

impl Default for Tuning {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The tuning keys, in [`Tuning`]'s order: name, lowest and highest value. The counts take whole numbers only.
pub const TUNING: [(&str, f64, f64); 33] = [
    ("placeReach", 0.0, 100.0),
    ("dragHops", 1.0, 10.0),
    ("dragRegion", 1.0, 1e6),
    ("dragCap", 1.0, 1e5),
    ("pivots", 1.0, 1000.0),
    ("seedGap", 0.01, 100.0),
    ("firstRing", 0.0, 100.0),
    ("beside", 0.0, 100.0),
    ("shrink", 0.1, 0.99),
    ("roomStep", 1.01, 10.0),
    ("outlierShare", 0.0, 0.5),
    ("outlierMargin", 0.0, 10.0),
    ("frameStretch", 1.0, 10.0),
    ("areaRange", 1.0, 100.0),
    ("floorPhase", 0.01, 1.0),
    ("onePhase", 0.01, 1.0),
    ("floorStep", 1.01, 10.0),
    ("startScale", 0.01, 10.0),
    ("moveReach", 0.0, 100.0),
    ("rounds", 1.0, 1000.0),
    ("deltaNode", 0.0, 10.0),
    ("deltaNodeEdge", 0.0, 10.0),
    ("deltaEdgeEdge", 0.0, 10.0),
    ("deltaLabel", 0.0, 10.0),
    ("exactCap", 1.0, 20000.0),
    ("autoBand", 0.0, 20000.0),
    ("ballWeight", 0.0, 1e9),
    ("minAngle", 1.0, 90.0),
    ("edgeClearance", 0.0, 100.0),
    ("edgeEdgeGap", 0.0, 100.0),
    ("defaultRadius", 0.1, 1000.0),
    ("captionGap", 0.0, 1000.0),
    ("coarseTarget", 50.0, 20000.0),
];

/// Each [`TUNING`] key's range as a refusal names it, static so a refused value allocates nothing; a test holds it to
/// the table.
const RANGES: [&str; 33] = [
    "a number from 0 to 100",
    "a whole number from 1 to 10",
    "a whole number from 1 to 1000000",
    "a whole number from 1 to 100000",
    "a whole number from 1 to 1000",
    "a number from 0.01 to 100",
    "a number from 0 to 100",
    "a number from 0 to 100",
    "a number from 0.1 to 0.99",
    "a number from 1.01 to 10",
    "a number from 0 to 0.5",
    "a number from 0 to 10",
    "a number from 1 to 10",
    "a number from 1 to 100",
    "a number from 0.01 to 1",
    "a number from 0.01 to 1",
    "a number from 1.01 to 10",
    "a number from 0.01 to 10",
    "a number from 0 to 100",
    "a whole number from 1 to 1000",
    "a number from 0 to 10",
    "a number from 0 to 10",
    "a number from 0 to 10",
    "a number from 0 to 10",
    "a whole number from 1 to 20000",
    "a whole number from 0 to 20000",
    "a number from 0 to 1000000000",
    "a number from 1 to 90",
    "a number from 0 to 100",
    "a number from 0 to 100",
    "a number from 0.1 to 1000",
    "a number from 0 to 1000",
    "a whole number from 50 to 20000",
];

/// A key's field, a number or a count.
enum Slot<'a> {
    Number(&'a mut f64),
    Whole(&'a mut u32),
}

impl Tuning {
    fn slot(&mut self, i: usize) -> Slot<'_> {
        match i {
            0 => Slot::Number(&mut self.place_reach),
            1 => Slot::Whole(&mut self.drag_hops),
            2 => Slot::Whole(&mut self.drag_region),
            3 => Slot::Whole(&mut self.drag_cap),
            4 => Slot::Whole(&mut self.pivots),
            5 => Slot::Number(&mut self.seed_gap),
            6 => Slot::Number(&mut self.first_ring),
            7 => Slot::Number(&mut self.beside),
            8 => Slot::Number(&mut self.shrink),
            9 => Slot::Number(&mut self.room_step),
            10 => Slot::Number(&mut self.outlier_share),
            11 => Slot::Number(&mut self.outlier_margin),
            12 => Slot::Number(&mut self.frame_stretch),
            13 => Slot::Number(&mut self.area_range),
            14 => Slot::Number(&mut self.floor_phase),
            15 => Slot::Number(&mut self.one_phase),
            16 => Slot::Number(&mut self.floor_step),
            17 => Slot::Number(&mut self.start_scale),
            18 => Slot::Number(&mut self.move_reach),
            19 => Slot::Whole(&mut self.rounds),
            20 => Slot::Number(&mut self.delta_node),
            21 => Slot::Number(&mut self.delta_node_edge),
            22 => Slot::Number(&mut self.delta_edge_edge),
            23 => Slot::Number(&mut self.delta_label),
            24 => Slot::Whole(&mut self.exact_cap),
            25 => Slot::Whole(&mut self.auto_band),
            26 => Slot::Number(&mut self.ball_weight),
            27 => Slot::Number(&mut self.min_angle),
            28 => Slot::Number(&mut self.edge_clearance),
            29 => Slot::Number(&mut self.edge_edge_gap),
            30 => Slot::Number(&mut self.default_radius),
            31 => Slot::Number(&mut self.caption_gap),
            32 => Slot::Whole(&mut self.coarse_target),
            // Every key of TUNING has its own arm above
            _ => unreachable!("no tuning key {i}"),
        }
    }

    /// Key `i`'s value.
    pub fn get(&self, i: usize) -> f64 {
        let mut copy = *self;
        match copy.slot(i) {
            Slot::Number(value) => *value,
            Slot::Whole(value) => f64::from(*value),
        }
    }

    /// Sets the key named `name` (a [`TUNING`] name) to `value`.
    ///
    /// # Errors
    ///
    /// [`LayoutError::OptionOutOfRange`]: `tuning` for a name not in [`TUNING`], the key's name for a value outside
    /// its range.
    pub fn set(&mut self, name: &str, value: f64) -> Result<()> {
        let i =
            TUNING
                .iter()
                .position(|key| key.0 == name)
                .ok_or(LayoutError::OptionOutOfRange {
                    option: "tuning",
                    value,
                    range: "a key of the tuning table",
                })?;
        self.check_key(i, value)?;
        match self.slot(i) {
            Slot::Number(field) => *field = value,
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a whole number in range, checked above"
            )]
            Slot::Whole(field) => *field = value as u32,
        }
        Ok(())
    }

    /// Checks every key against its range (for values set on the struct).
    ///
    /// # Errors
    ///
    /// [`LayoutError::OptionOutOfRange`] with the key's name for the first value outside its range.
    pub fn check(&self) -> Result<()> {
        (0..TUNING.len()).try_for_each(|i| self.check_key(i, self.get(i)))
    }

    fn check_key(&self, i: usize, value: f64) -> Result<()> {
        let (option, low, high) = TUNING[i];
        let mut copy = *self;
        let whole = matches!(copy.slot(i), Slot::Whole(_));
        if (low..=high).contains(&value) && (!whole || value.fract() == 0.0) {
            Ok(())
        } else {
            Err(LayoutError::OptionOutOfRange {
                option,
                value,
                range: RANGES[i],
            })
        }
    }
}

impl LayoutOptions {
    /// With a frame, how far the push may move a node, in radii, if it pushes: `push_cap`, or with `clear_overlaps`
    /// alone as far as it must.
    #[must_use]
    pub fn frame_push(&self) -> Option<f32> {
        self.push_cap
            .or((self.clear_overlaps == Switch::On).then_some(f32::INFINITY))
    }

    /// The default options with this preset.
    pub fn preset(preset: Preset) -> Self {
        Self {
            preset,
            ..Self::default()
        }
    }

    /// The default options for a preset named by its name or its 3D name; a 3D name also sets `dimensions` to 3.
    ///
    /// # Errors
    ///
    /// [`LayoutError::UnknownPreset`] for a name that is neither.
    pub fn named(name: &str) -> Result<Self> {
        let (preset, dimensions) = Preset::parse(name)?;
        Ok(Self {
            dimensions: dimensions.unwrap_or_default(),
            ..Self::preset(preset)
        })
    }

    /// The last dial set for `term`, if any.
    #[must_use]
    pub fn dial(&self, term: Term) -> Option<f64> {
        self.dials
            .iter()
            .rev()
            .find(|(t, _)| *t == term)
            .map(|&(_, dial)| f64::from(dial))
    }

    /// Checks the dials and the numeric options.
    ///
    /// # Errors
    ///
    /// [`LayoutError::DialOutOfRange`] for the first dial outside 0..=1, and [`LayoutError::OptionOutOfRange`] for
    /// the first numeric option outside its range or not finite.
    pub fn check(&self) -> Result<()> {
        if let Some(&(term, value)) = self
            .dials
            .iter()
            .find(|(_, value)| !(0.0..=1.0).contains(value))
        {
            return Err(LayoutError::DialOutOfRange {
                term: term.name(),
                value,
            });
        }
        let refuse = |option, value: f64, range| {
            Err(LayoutError::OptionOutOfRange {
                option,
                value,
                range,
            })
        };
        self.tuning.check()?;
        if !(1..=100).contains(&self.restarts) {
            return refuse(
                "restarts",
                f64::from(self.restarts),
                "a whole number from 1 to 100",
            );
        }
        if self.budget == WorkBudget::Units(0) {
            return refuse(
                "budget",
                0.0,
                "a whole number of work units above 0, or auto",
            );
        }
        if let Some(c) = self.compactness.filter(|c| !(0.0..=1.0).contains(c)) {
            return refuse("compactness", f64::from(c), "from 0 to 1");
        }
        if !(self.floor_cap >= 1.0 && self.floor_cap.is_finite()) {
            return refuse("floor_cap", f64::from(self.floor_cap), "finite, at least 1");
        }
        if !(self.edge_length > 0.0 && self.edge_length.is_finite()) {
            return refuse(
                "edge_length",
                f64::from(self.edge_length),
                "finite, above 0",
            );
        }
        if let Shape::Rectangle { aspect } = self.shape
            && !(aspect > 0.0 && aspect.is_finite())
        {
            return refuse("aspect", aspect, "finite, above 0");
        }
        if let Start::Given(flat) = &self.start
            && let Some(&x) = flat.iter().find(|x| !x.is_finite())
        {
            return refuse("start", f64::from(x), "finite");
        }
        if let Some([w, h]) = self.frame
            && !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite())
        {
            // The side that fails, as `min` would drop a NaN
            let bad = if w > 0.0 && w.is_finite() { h } else { w };
            return refuse("frame", f64::from(bad), "finite, above 0, both sides");
        }
        if !(0.0..=1.0).contains(&self.cluster_separation) {
            return refuse("cluster_separation", self.cluster_separation, "from 0 to 1");
        }
        for (option, value) in [
            ("gravity", self.gravity.unwrap_or(AUTO_GRAVITY)),
            ("edge_weight_power", self.edge_weight_power),
            ("pack", self.pack.unwrap_or(0.0)),
            ("theta", self.theta),
        ] {
            if !(value >= 0.0 && value.is_finite()) {
                return refuse(option, value, "finite, at least 0");
            }
        }
        if let Some(cap) = self.push_cap.filter(|c| c.is_nan() || *c < 0.0) {
            return refuse("push_cap", f64::from(cap), "at least 0");
        }
        for cap in [self.move_cap.change, self.move_cap.hide] {
            if !(cap >= 0.0 && cap.is_finite()) {
                return refuse("move_cap", f64::from(cap), "finite, at least 0");
            }
        }
        for (option, share) in [
            ("most_hidden_nodes", self.most_hidden_nodes),
            ("most_hidden_edges", self.most_hidden_edges),
        ] {
            if !(0.0..=1.0).contains(&share) {
                return refuse(option, f64::from(share), "from 0 to 1");
            }
        }
        for (option, weight) in [
            ("ring_weight", self.ring_weight),
            ("group_weight", self.group_weight),
        ] {
            if let Some(w) = weight.filter(|w| !(*w >= 0.0 && w.is_finite())) {
                return refuse(option, f64::from(w), "finite, at least 0");
            }
        }
        if let Some(&(_, w)) = self
            .term_weights
            .iter()
            .find(|(_, w)| !(*w >= 0.0 && w.is_finite()))
        {
            return refuse("term_weights", f64::from(w), "finite, at least 0");
        }
        Ok(())
    }
}

/// The weight a dial gives a term whose default weight is `default`: off at 0, a tenth of it near 0, the default at
/// 0.5 and ten times it at 1 (design section 2.3).
pub fn dialled(default: f64, dial: f64) -> f64 {
    if dial == 0.0 {
        0.0
    } else {
        default * math::powf(10_f64, 2.0 * dial - 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_3d_name_is_an_alias_for_the_2d_preset_in_3d() {
        assert_eq!(
            Preset::parse("ball"),
            Ok((Preset::Circle, Some(Dimensions::Three)))
        );
        assert_eq!(Preset::parse("circle"), Ok((Preset::Circle, None)));
        assert_eq!("ball".parse::<Preset>(), Ok(Preset::Circle));
        assert_eq!(Preset::Circle.name_3d(), Some("ball"));
        assert_eq!(Preset::Kosmeo.name_3d(), None);
        assert_eq!(Preset::Tree.name_in(Dimensions::Three), "cone");
        assert_eq!(Preset::Kosmeo.name_in(Dimensions::Three), "kosmeo");
        let options = LayoutOptions::named("onion").unwrap();
        assert_eq!(
            (options.preset, options.dimensions),
            (Preset::Radial, Dimensions::Three)
        );
        // Either way to ask for it gives the same options
        let plain = LayoutOptions {
            dimensions: Dimensions::Three,
            ..LayoutOptions::preset(Preset::Radial)
        };
        assert_eq!(options, plain);
        assert_eq!(
            LayoutOptions::named("bloom"),
            Err(LayoutError::UnknownPreset("bloom".into()))
        );
        // A removed preset names what replaces it
        let gone = LayoutOptions::named("tight").unwrap_err();
        assert_eq!(gone, LayoutError::UnknownPreset("tight".into()));
        assert!(
            gone.to_string()
                .contains("removed: use kosmeo with compactness 1")
        );
    }

    #[test]
    #[should_panic(expected = "no tuning key")]
    fn a_key_past_the_list_has_no_slot() {
        let _ = Tuning::DEFAULT.get(TUNING.len());
    }

    #[test]
    fn each_tuning_range_names_its_key_s_bounds_and_kind() {
        let mut tuning = Tuning::default();
        for (i, &(_, low, high)) in TUNING.iter().enumerate() {
            let kind = match tuning.slot(i) {
                Slot::Whole(_) => "a whole number",
                Slot::Number(_) => "a number",
            };
            assert_eq!(
                RANGES[i],
                format!("{kind} from {low} to {high}"),
                "{}",
                TUNING[i].0
            );
        }
    }

    #[test]
    fn an_unknown_name_lists_the_names_a_binding_user_can_type() {
        let names = |list: Vec<&str>| list.join(", ");
        let presets = names(Preset::ALL.iter().map(|p| p.name()).collect());
        let in_3d = names(Preset::ALL.iter().filter_map(|p| p.name_3d()).collect());
        assert_eq!(
            LayoutOptions::named("nosuch").unwrap_err().to_string(),
            format!("unknown preset \"nosuch\"; the names are {presets}, and in 3D {in_3d}")
        );
        let terms = names(Term::ALL.iter().map(|t| t.name()).collect());
        assert_eq!(
            "glow".parse::<Term>().unwrap_err().to_string(),
            format!("unknown term \"glow\"; the names are {terms}")
        );
    }

    #[test]
    fn no_3d_name_is_also_a_2d_name() {
        let aliases: Vec<&str> = Preset::ALL.iter().filter_map(|p| p.name_3d()).collect();
        assert_eq!(
            aliases,
            [
                "orbit", "stack", "cone", "onion", "bubble", "islands", "ball"
            ]
        );
        for alias in aliases {
            assert!(Preset::ALL.iter().all(|p| p.name() != alias), "{alias}");
        }
    }

    #[test]
    fn names_round_trip() {
        for &preset in Preset::ALL {
            assert_eq!(preset.name().parse::<Preset>(), Ok(preset));
        }
        for &term in Term::ALL {
            assert_eq!(term.name().parse::<Term>(), Ok(term));
        }
        assert_eq!(Term::ALL.len(), 17);
        assert_eq!(
            "bloom".parse::<Preset>(),
            Err(LayoutError::UnknownPreset("bloom".into()))
        );
    }

    #[test]
    fn kosmeo_is_the_default_preset() {
        assert_eq!(LayoutOptions::default().preset, Preset::Kosmeo);
    }

    #[test]
    fn the_engine_option_names_three_engines_and_their_neutral_presets() {
        let kinds: Vec<_> = ["energy", "force", "layered"]
            .iter()
            .map(|name| EngineKind::parse(name).unwrap())
            .collect();
        assert_eq!(kinds, EngineKind::NAMED);
        assert_eq!(
            kinds.iter().map(|k| k.neutral()).collect::<Vec<_>>(),
            [Preset::Kosmeo, Preset::Classic, Preset::Layered]
        );
        assert!(
            EngineKind::Layered.owns(Preset::Circle)
                && !EngineKind::Multilevel.owns(Preset::Kosmeo)
        );
        assert!(matches!(
            EngineKind::parse("multilevel"),
            Err(LayoutError::UnknownName {
                option: "engine",
                ..
            })
        ));
    }

    #[test]
    fn dials_map_onto_a_log_scale() {
        assert_eq!(dialled(100.0, 0.0), 0.0);
        assert!((dialled(100.0, 0.5) - 100.0).abs() < 1e-3);
        assert!((dialled(100.0, 1.0) - 1000.0).abs() < 1e-2);
    }

    fn refused_option(options: &LayoutOptions) -> Option<&'static str> {
        match options.check() {
            Err(LayoutError::OptionOutOfRange { option, .. }) => Some(option),
            _ => None,
        }
    }

    #[test]
    fn a_refused_frame_reports_the_side_that_fails() {
        for (frame, bad) in [
            ([f32::NAN, 100.0], f64::NAN),
            ([100.0, f32::INFINITY], f64::INFINITY),
            ([-5.0, 100.0], -5.0),
        ] {
            let options = LayoutOptions {
                frame: Some(frame),
                ..LayoutOptions::default()
            };
            match options.check() {
                Err(LayoutError::OptionOutOfRange {
                    option: "frame",
                    value,
                    ..
                }) => {
                    assert!(
                        value.to_bits() == bad.to_bits(),
                        "{frame:?} reported {value}"
                    );
                }
                other => panic!("{frame:?}: {other:?}"),
            }
        }
    }

    #[test]
    fn numeric_options_out_of_range_are_refused() {
        let base = LayoutOptions::default;
        let cases = [
            (
                LayoutOptions {
                    compactness: Some(f32::NAN),
                    ..base()
                },
                "compactness",
            ),
            (
                LayoutOptions {
                    compactness: Some(5.0),
                    ..base()
                },
                "compactness",
            ),
            (
                LayoutOptions {
                    floor_cap: 0.5,
                    ..base()
                },
                "floor_cap",
            ),
            (
                LayoutOptions {
                    edge_length: 0.0,
                    ..base()
                },
                "edge_length",
            ),
            (
                LayoutOptions {
                    shape: Shape::Rectangle { aspect: 0.0 },
                    ..base()
                },
                "aspect",
            ),
            (
                LayoutOptions {
                    start: Start::Given(vec![0.0, f32::NAN]),
                    ..base()
                },
                "start",
            ),
            (
                LayoutOptions {
                    term_weights: vec![(Term::Cross, f32::INFINITY)],
                    ..base()
                },
                "term_weights",
            ),
            (
                LayoutOptions {
                    term_weights: vec![(Term::Cross, -1.0)],
                    ..base()
                },
                "term_weights",
            ),
            (
                LayoutOptions {
                    ring_weight: Some(-3.0),
                    ..base()
                },
                "ring_weight",
            ),
            (
                LayoutOptions {
                    group_weight: Some(f32::NAN),
                    ..base()
                },
                "group_weight",
            ),
            (
                LayoutOptions {
                    most_hidden_nodes: f32::NAN,
                    ..base()
                },
                "most_hidden_nodes",
            ),
            (
                LayoutOptions {
                    most_hidden_edges: 1.5,
                    ..base()
                },
                "most_hidden_edges",
            ),
            (
                LayoutOptions {
                    budget: WorkBudget::Units(0),
                    ..base()
                },
                "budget",
            ),
            (
                LayoutOptions {
                    cluster_separation: 1.5,
                    ..base()
                },
                "cluster_separation",
            ),
            (
                LayoutOptions {
                    gravity: Some(-0.1),
                    ..base()
                },
                "gravity",
            ),
            (
                LayoutOptions {
                    edge_weight_power: f64::NAN,
                    ..base()
                },
                "edge_weight_power",
            ),
            (
                LayoutOptions {
                    pack: Some(f64::INFINITY),
                    ..base()
                },
                "pack",
            ),
            (
                LayoutOptions {
                    theta: -1.0,
                    ..base()
                },
                "theta",
            ),
        ];
        for (options, option) in &cases {
            assert_eq!(refused_option(options), Some(*option), "{option}");
        }
        assert_eq!(base().check(), Ok(()));
    }

    #[test]
    fn a_dial_out_of_range_is_refused() {
        let options = LayoutOptions {
            dials: vec![(Term::Cross, 1.5)],
            ..LayoutOptions::default()
        };
        assert_eq!(
            options.check(),
            Err(LayoutError::DialOutOfRange {
                term: "cross",
                value: 1.5
            })
        );
    }
}
