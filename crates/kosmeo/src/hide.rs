//! The 2.5D mode around the force presets (design section 8, Steven 2026-12-09): the hidden types given, or under
//! `auto` the one that costs the layout the most (its nodes plus edges, counted from the graph), taken out first; the
//! visible part laid out alone by the preset's own engine with `hide` off; the hidden nodes on layer -1.
//!
//! - **The underlay:** once the visible part is done, `classic` with `place: "new"` lays every hidden node without a
//!   previous position on the whole graph in 2D, the other nodes kept still, on the rest of a numeric budget; each
//!   then keeps its offset from its visible neighbours' centre, so it follows them when a drag moves them. Until done
//!   the hidden nodes wait at their neighbours' centre and move once, at done.
//! - **Fresh runs:** only the visible part is laid out, on its share of a numeric budget.
//! - **A `previous`:** the visible nodes stay exactly at `previous` whatever the engine (Steven, 2026-12-01), and so
//!   do the hidden nodes that have one (Steven, 2026-12-09). A visible node without a previous position is placed at
//!   its neighbours' centre.
//! - **`place: "new"`:** as an open view, but the visible part runs as `classic` with `place: "new"` (its new nodes
//!   relax, its kept ones stay), every hidden node with a previous position stays exactly there, and only the new
//!   hidden nodes are placed, at done as the new visible ones are.
//! - **Edge types:** their edges leave the layout and their nodes stay visible; derived edges are for hidden nodes
//!   only, so an edge type derives none.
//! - **3D:** the visible part is laid out in 3D (or, with a `previous` of three coordinates a node, kept there); the
//!   underlay runs on its front view, and a hidden node goes one band (2 L) behind the visible part in z.

use kosmeo_core::geometry::Point;
use kosmeo_core::hide::{self, HIDDEN_OPACITY};
use kosmeo_core::warm::Warm;
use kosmeo_core::{
    BudgetUse, Dimensions, Engine, Graph, GraphInput, HiddenType, Hide, LayoutError, LayoutOptions,
    LayoutResult, MoveKind, Place, Preset, Progress, Result, Start, Step, WorkBudget,
};

/// A layout with types on the hidden layer.
pub(crate) struct HideRun {
    /// The engine on the visible part.
    inner: Box<dyn Engine>,
    /// What drew the visible part, when a layout drew it (not when its nodes are kept still).
    drawn_by: Option<crate::Shown>,
    graph: Graph,
    /// Per node of `inner`, its index in the whole graph.
    keep: Vec<usize>,
    hidden_node: Vec<bool>,
    previous: Option<Vec<Point>>,
    /// With a `previous`, the caller's positions (NaN for a new node): the hidden nodes that have one stay exactly
    /// there.
    held: Option<Vec<Point>>,
    hidden: Vec<HiddenType>,
    candidates: Vec<HiddenType>,
    derived: Vec<[u32; 3]>,
    positions: Vec<f32>,
    /// What the result says about how the visible part was drawn.
    reason: &'static str,
    /// The share of the progress before this run, and this run's.
    base: f32,
    span: f32,
    /// The iterations of the runs before this one.
    earlier: u32,
    /// Whether the last step said done.
    finished: bool,
    /// Whether the call's budget was `auto`.
    auto: bool,
    /// The work of the runs before this one (a drag's relax replaces the run).
    earlier_work: Option<BudgetUse>,
    /// A run ended by [`Engine::finish`]: the share of its work it ran.
    stopped: Option<f32>,
    /// Floats per node, and the edge length (in 3D the hidden layer is 2 L behind the visible part).
    dims: usize,
    length: f64,
    /// Per node of the whole graph, where a drag holds it (empty until the first drag): a hidden node stays there
    /// with no forces, a visible one is drawn there and, from done, held there by the visible part's engine.
    pointer: Vec<Option<[f32; 2]>>,
    /// Drags (a target) and unpinning releases (none) before done, in order, by node of the whole graph: given to the
    /// visible part's engine at done, as if made then. `None` once a step has said done: from then a drag reopens the
    /// relax, at fraction 1.
    queued: Option<Vec<(usize, Option<[f32; 2]>)>>,
    /// The visible part and its options: a part kept still becomes a classic run on them when a drag reopens it.
    part: GraphInput,
    part_options: LayoutOptions,
    /// The underlay to start once the visible part is done: the whole graph and `classic`'s options for it.
    pending: Option<Box<(GraphInput, LayoutOptions)>>,
    /// The underlay while it runs: `classic` with `place: "new"` on the whole graph in 2D, every node but the hidden
    /// ones without a position kept still.
    under: Option<Box<dyn Engine>>,
    /// Per node, a hidden node's offset from where `hide::place` puts it, taken when the underlay ends, so the hidden
    /// layer follows its visible neighbours when a drag moves them.
    offset: Vec<Point>,
    /// The underlay's work and iterations once it has ended.
    under_work: Option<BudgetUse>,
    under_iterations: u32,
    /// The work and iterations of the sheets: hidden parts that barely touch the visible one, laid out on their own
    /// behind it.
    sheet_work: Option<BudgetUse>,
    sheet_iterations: u32,
    /// Per node, a sheet node's position in the sheets' own layout (`None` for the rest; empty without sheets),
    /// fitted into the visible part each frame by [`HideRun::fit_sheets`].
    sheet: Vec<Option<Point>>,
}

/// Starts a layout with `options.hide` set (2D).
/// Also returns what drew the visible part, when a layout drew it (not when the visible nodes are kept still).
pub(crate) fn create(
    input: &GraphInput,
    options: &LayoutOptions,
) -> Result<(Box<dyn Engine>, Option<crate::Shown>)> {
    let (run, drawn_by) = build(input, options)?;
    Ok((Box::new(run), drawn_by))
}

/// [`create`]'s run, unboxed.
fn build(input: &GraphInput, options: &LayoutOptions) -> Result<(HideRun, Option<crate::Shown>)> {
    let n = input.node_count as usize;
    let space = options.dimensions == Dimensions::Three;
    // In 3D an open view is checked, scored and placed on its front view (a z that isn't finite: NaN for a new node,
    // infinite refused as in 2D); the visible part keeps its three coordinates
    let front = match &options.previous {
        Some(flat) if space && flat.len() != 3 * n => {
            return Err(LayoutError::LengthMismatch {
                what: "previous",
                per: "coordinate, three per node",
                expected: 3 * n,
                got: flat.len(),
            });
        }
        Some(flat) if space => Some(LayoutOptions {
            previous: Some(front_of(flat)),
            ..options.clone()
        }),
        _ => None,
    };
    // The checks the remapping needs; the engine checks the rest on the visible part
    let mut previous =
        Warm::from_options(front.as_ref().unwrap_or(options), n)?.map(|warm| warm.previous);
    // Placing only the new nodes: the visible part relaxes them, so it is never kept still
    let new = options.place == Place::New;
    // Hidden nodes with a previous position stay there (Steven, 2026-12-09)
    let held = previous.clone();
    // An open view may leave its hidden nodes without a position (NaN): placed at their neighbours' centre, so `auto`
    // scores the whole graph as drawn, the hidden type included
    if let Some(p) = previous.as_mut() {
        let unplaced: Vec<bool> = p.iter().map(|q| q.iter().any(|x| !x.is_finite())).collect();
        if unplaced.iter().any(|&u| u) {
            hide::place(p, &Graph::new(input), &unplaced, None);
        }
    }
    if let Some(node) = options.main_node.filter(|&v| v as usize >= n) {
        return Err(LayoutError::OptionOutOfRange {
            option: "main_node",
            value: f64::from(node),
            range: "a node index below the node count",
        });
    }
    if let Start::Given(flat) = &options.start
        && flat.len() != options.dimensions.count() * n
    {
        return Err(LayoutError::LengthMismatch {
            what: "start",
            per: if space {
                "coordinate, three per node"
            } else {
                "coordinate, two per node"
            },
            expected: options.dimensions.count() * n,
            got: flat.len(),
        });
    }
    // The engine the whole graph would get, so hiding never changes the engine
    let (preset, _) = crate::route(options, n);
    let base = LayoutOptions {
        hide: Hide::None,
        preset,
        ..options.clone()
    };
    // `auto` takes out the type that costs the layout the most, counted from the graph (Steven, 2026-12-09)
    let (chosen, candidates) = match &options.hide {
        Hide::Auto => {
            let costed = hide::cost(
                input,
                &hide::candidates_within(
                    input,
                    f64::from(options.most_hidden_nodes),
                    f64::from(options.most_hidden_edges),
                ),
            );
            (hide::choose(&costed).into_iter().collect(), costed)
        }
        Hide::Types { node, edge } => (given(input, node.as_slice(), edge.as_slice()), Vec::new()),
        Hide::Several { node, edge } => (given(input, node, edge), Vec::new()),
        Hide::None => (Vec::new(), Vec::new()),
    };
    // A numeric budget is the whole call's: the visible part gets its share of the nodes plus edges, the underlay
    // the rest
    let (shown, units) = visible_share(input, &chosen, options.budget);
    let base = match units {
        Some(units) => LayoutOptions {
            budget: WorkBudget::Units(units),
            ..base
        },
        None => base,
    };
    // An open view keeps its visible nodes still, whatever the engine (Steven, 2026-12-01)
    let open = previous.is_some();
    let mut run = visible(input, &base, previous, chosen, candidates, open && !new)?;
    if open {
        run.reason = if new { PLACED_NEW } else { OPEN_VIEW };
    }
    let mut run = HideRun {
        auto: options.budget == WorkBudget::Auto,
        held,
        ..run
    };
    // Node types hidden: `classic` lays them under the visible part once that is done (Steven, 2026-12-09)
    if (0..n).any(|v| run.hidden_node[v] && run.held(v).is_none()) {
        if !cfg!(feature = "multilevel") {
            return Err(LayoutError::EngineNotEnabled {
                layout: options.preset.name_in(options.dimensions),
                feature: "multilevel",
            });
        }
        let budget = match (options.budget, units) {
            (WorkBudget::Units(all), Some(part)) => {
                WorkBudget::Units(all.saturating_sub(part).max(1))
            }
            (budget, _) => budget,
        };
        let mut under = LayoutOptions {
            preset: Preset::Classic,
            dimensions: Dimensions::Two,
            hide: Hide::None,
            previous: None,
            place: Place::New,
            pinned: None,
            anchor: None,
            main_node: None,
            frame: None,
            start: LayoutOptions::default().start,
            move_kind: LayoutOptions::default().move_kind,
            restarts: 1,
            measures: Some(false),
            // The hidden layer is drawn faint behind: overlaps there don't clutter the front, and moving its new nodes
            // apart cost more than the visible part's whole layout (Large, 789 hidden of 2,890: 265 ms of 488)
            project: false,
            budget,
            ..options.clone()
        };
        // `classic` takes no lengths: the visible part keeps its own, the faint layer behind goes without
        let mut whole = input.clone();
        whole.edge_lengths = None;
        // The sheets are laid out now, so they show from the first frame; they spend from the underlay's share
        run.lay_sheets(&whole, &under);
        if let (WorkBudget::Units(all), Some(used)) = (under.budget, run.sheet_work) {
            under.budget = WorkBudget::Units(all.saturating_sub(used.units).max(1));
        }
        run.pending = Some(Box::new((whole, under)));
        run.span = shown;
    }
    // The first frame too holds the hidden nodes that have a previous position, and shows the sheets
    if run.held.is_some() || !run.sheet.is_empty() {
        run.positions = run.whole(run.inner.positions());
    }
    let drawn_by = run.drawn_by.take();
    Ok((run, drawn_by))
}

/// The types the caller named, the node types first, each once, with the nodes it hides; a type that hides nothing
/// (no node or edge carries it) is left out, so the layout is the plain one.
fn given(input: &GraphInput, node: &[u32], edge: &[u32]) -> Vec<HiddenType> {
    let mut all: Vec<HiddenType> = Vec::new();
    for (is_node, named, types) in [
        (true, node, input.node_type.as_deref()),
        (false, edge, input.edge_type.as_deref()),
    ] {
        for &t in named {
            let carried = types.unwrap_or_default().iter().filter(|&&x| x == t);
            let count = u32::try_from(carried.count()).unwrap_or(u32::MAX);
            let listed = all.iter().any(|k| k.node == is_node && k.type_index == t);
            if count > 0 && !listed {
                all.push(HiddenType {
                    node: is_node,
                    type_index: t,
                    score: 0.0,
                    hidden_nodes: if is_node { count } else { 0 },
                    // Named by the caller: honoured whatever it hides
                    eligible: true,
                });
            }
        }
    }
    all
}

/// The visible part's share of the graph's nodes plus edges, and with a numeric `budget` its units: that share of
/// them, at least 1 (none with nothing hidden: the whole budget is the visible part's).
fn visible_share(
    input: &GraphInput,
    hidden: &[HiddenType],
    budget: WorkBudget,
) -> (f32, Option<u64>) {
    let (hidden_node, hidden_edge) = hide::hides(input, hidden);
    // Edge types alone leave no node to lay under: the visible part's run is the whole call
    if !hidden_node.contains(&true) {
        return (1.0, None);
    }
    let shown = hidden_node
        .iter()
        .chain(&hidden_edge)
        .filter(|&&h| !h)
        .count() as u128;
    let whole = (hidden_node.len() + hidden_edge.len()).max(1) as u128;
    let units = match budget {
        WorkBudget::Units(units) if !hidden.is_empty() => Some(
            u64::try_from(u128::from(units) * shown / whole)
                .unwrap_or(u64::MAX)
                .max(1),
        ),
        _ => None,
    };
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "a share of counts, for the progress"
    )]
    let share = (shown as f64 / whole as f64) as f32;
    (share, units)
}

/// 3D positions seen from the front: each node's x and y, or its z in both when that isn't finite (a start is).
fn front_of(flat: &[f32]) -> Vec<f32> {
    flat.as_chunks::<3>()
        .0
        .iter()
        .flat_map(|q| {
            if q[2].is_finite() {
                [q[0], q[1]]
            } else {
                [q[2]; 2]
            }
        })
        .collect()
}

/// Flat positions of `dims` floats a node as points: x and y (in 3D the front view).
fn points_of(flat: &[f32], dims: usize) -> Vec<Point> {
    flat.chunks_exact(dims)
        .map(|q| [f64::from(q[0]), f64::from(q[1])])
        .collect()
}

/// Takes the entries of `values` at `keep`, in that order.
fn pick<T: Copy>(values: &[T], keep: &[usize]) -> Vec<T> {
    keep.iter().map(|&v| values[v]).collect()
}

/// The subgraph of `input` on the nodes `keep` and the edges `edges` (both ends kept), renumbered in `keep`'s order,
/// with everything they carry: types, sizes, captions, groups, weights and lengths.
fn subgraph(input: &GraphInput, keep: &[usize], edges: &[usize]) -> GraphInput {
    let mut index = vec![u32::MAX; input.node_count as usize];
    for (i, &v) in keep.iter().enumerate() {
        index[v] = u32::try_from(i).expect("node counts fit in u32");
    }
    GraphInput {
        node_count: u32::try_from(keep.len()).expect("node counts fit in u32"),
        edges: edges
            .iter()
            .map(|&e| input.edges[e].map(|v| index[v as usize]))
            .collect(),
        node_type: input.node_type.as_deref().map(|t| pick(t, keep)),
        edge_type: input.edge_type.as_deref().map(|t| pick(t, edges)),
        size: input.size.as_deref().map(|s| pick(s, keep)),
        caption: input.caption.as_deref().map(|c| pick(c, keep)),
        group: input.group.as_deref().map(|g| pick(g, keep)),
        edge_weights: input.edge_weights.as_deref().map(|w| pick(w, edges)),
        edge_lengths: input.edge_lengths.as_deref().map(|l| pick(l, edges)),
    }
}

/// The layout of what `hidden` leaves visible: the subgraph with its nodes renumbered in index order and its edges'
/// types carried over, laid out by `options`' engine, or with `still` kept at `options.previous` (an open view).
fn visible(
    input: &GraphInput,
    options: &LayoutOptions,
    previous: Option<Vec<Point>>,
    hidden: Vec<HiddenType>,
    candidates: Vec<HiddenType>,
    still: bool,
) -> Result<HideRun> {
    let n = input.node_count as usize;
    let (hidden_node, hidden_edge) = hide::hides(input, &hidden);
    let keep: Vec<usize> = (0..n).filter(|&v| !hidden_node[v]).collect();
    let mut index = vec![None; n];
    for (i, &v) in keep.iter().enumerate() {
        index[v] = Some(u32::try_from(i).expect("node counts fit in u32"));
    }
    let edges: Vec<usize> = (0..input.edges.len())
        .filter(|&e| !hidden_edge[e])
        .collect();
    let part = subgraph(input, &keep, &edges);
    let dims = options.dimensions.count();
    let flat = |q: &[f32]| -> Vec<f32> {
        keep.iter()
            .flat_map(|&v| q[dims * v..dims * (v + 1)].iter().copied())
            .collect()
    };
    let renumber = |v: Option<u32>| v.and_then(|v| index[v as usize]);
    let part_options = LayoutOptions {
        previous: options.previous.as_deref().map(flat),
        pinned: options.pinned.as_deref().map(|p| pick(p, &keep)),
        anchor: renumber(options.anchor),
        main_node: renumber(options.main_node),
        start: match &options.start {
            Start::Given(xy) => Start::Given(flat(xy)),
            other => other.clone(),
        },
        move_kind: if options.previous.is_some() {
            MoveKind::Hide
        } else {
            options.move_kind
        },
        ..options.clone()
    };
    let laid = if still {
        Err(LayoutError::Unsupported {
            option: "previous",
            layout: "kept still",
        })
    } else {
        crate::create_drawn(&part, &part_options)
    };
    let mut drawn_by = None;
    let inner = match laid {
        // An engine without a warm start: the visible nodes stay where they were
        Err(LayoutError::Unsupported {
            option: "previous", ..
        }) if part_options.previous.is_some() => {
            let still = part_options.previous.clone().unwrap_or_default();
            Box::new(Still::new(still, &part, &part_options)) as Box<dyn Engine>
        }
        other => {
            let run = other?;
            drawn_by = Some(run.shown());
            Box::new(run) as Box<dyn Engine>
        }
    };
    let graph = Graph::new(input);
    let derived = hide::derived(
        input,
        &graph,
        &hidden_node,
        &hidden_edge,
        options.derived_cap,
    );
    let mut run = HideRun {
        inner,
        drawn_by,
        graph,
        keep,
        hidden_node,
        previous,
        held: None,
        hidden,
        candidates,
        derived,
        positions: Vec::new(),
        reason: if still { KEPT } else { FRESH },
        base: 0.0,
        span: 1.0,
        earlier: 0,
        finished: false,
        auto: true,
        earlier_work: None,
        stopped: None,
        dims,
        length: f64::from(options.edge_length),
        pointer: Vec::new(),
        queued: Some(Vec::new()),
        part,
        part_options,
        pending: None,
        under: None,
        offset: vec![[0.0; 2]; n],
        under_work: None,
        under_iterations: 0,
        sheet_work: None,
        sheet_iterations: 0,
        sheet: Vec::new(),
    };
    run.positions = run.whole(run.inner.positions());
    Ok(run)
}

/// The visible part kept where it was (a warm start on an engine without one, or a cold run's whole layout), with
/// the measures the engines take of their result.
struct Still {
    positions: Vec<f32>,
    dims: usize,
    graph: Graph,
    boxes: kosmeo_core::boxes::Boxes,
    edge_length: f64,
    result_budget: u64,
    measures: bool,
}

impl Still {
    fn new(positions: Vec<f32>, part: &GraphInput, options: &LayoutOptions) -> Self {
        Self {
            positions,
            dims: options.dimensions.count(),
            graph: Graph::new(part),
            boxes: kosmeo_core::boxes::Boxes::new(part, &options.tuning),
            edge_length: f64::from(options.edge_length),
            result_budget: options.result_budget,
            measures: options.measures.unwrap_or(options.frame.is_none()),
        }
    }
}

impl Engine for Still {
    fn step(&mut self, _n: u32) -> Step {
        Step {
            energy: 0.0,
            done: true,
            fraction: 1.0,
        }
    }

    fn progress(&self) -> Progress {
        Progress::DONE
    }

    fn positions(&self) -> &[f32] {
        &self.positions
    }

    fn result(&self) -> LayoutResult {
        let n = self.positions.len() / self.dims;
        let pairs = kosmeo_core::pairs::Pairs::of(&self.graph);
        let mut budget = kosmeo_core::budget::Budget::new(self.result_budget);
        let measures = if !self.measures || n == 0 {
            kosmeo_core::Measures::default()
        } else if self.dims == 3 {
            let p: Vec<kosmeo_core::measure3::Point3> = self
                .positions
                .as_chunks::<3>()
                .0
                .iter()
                .map(|q| q.map(f64::from))
                .collect();
            kosmeo_core::measure3::measure(
                &p,
                &self.graph,
                &pairs,
                &self.boxes.radius,
                [self.boxes.clearance, self.boxes.edge_gap],
                self.edge_length,
                &mut budget,
            )
        } else {
            kosmeo_core::measure::measure(
                &points_of(&self.positions, 2),
                &self.graph,
                &pairs,
                &self.boxes,
                kosmeo_core::Shape::default(),
                self.edge_length,
                &mut budget,
            )
        };
        LayoutResult {
            positions: self.positions.clone(),
            layer: vec![0; n],
            opacity: vec![1.0; n],
            measures,
            ..LayoutResult::default()
        }
    }
}

/// What `drawnReason` says of the visible part.
const FRESH: &str = "hide: the visible part laid out alone";
const KEPT: &str = "hide: kept still";
const OPEN_VIEW: &str = "hide: kept still (an open view)";
pub(crate) const PLACED_NEW: &str = "hide: new nodes placed, the others kept (place: new)";
impl HideRun {
    /// Whether hidden node `v` has a previous position it stays at.
    fn held(&self, v: usize) -> Option<Point> {
        self.held
            .as_ref()
            .map(|q| q[v])
            .filter(|q| q.iter().all(|x| x.is_finite()))
    }

    /// Every node's x and y from the visible part's `part`, and its depth (0 in 2D, NaN for a visible node without
    /// one): visible nodes as laid out, held hidden nodes where they are held, the others at their neighbours'
    /// centre.
    fn placed(&self, part: &[f32]) -> (Vec<Point>, Vec<f32>) {
        let mut p = vec![[0.0; 2]; self.hidden_node.len()];
        let mut depth = vec![0.0_f32; p.len()];
        for (q, &v) in part.chunks_exact(self.dims).zip(&self.keep) {
            p[v] = [f64::from(q[0]), f64::from(q[1])];
            depth[v] = q.get(2).copied().unwrap_or(0.0);
        }
        // `place: "new"`: hidden nodes with a previous position stay exactly there
        for v in (0..p.len()).filter(|&v| self.hidden_node[v]) {
            if let Some(q) = self.held(v) {
                p[v] = q;
            }
        }
        // Hidden nodes, and visible ones kept still without a previous position, take their neighbours' centre
        let unplaced: Vec<bool> = (0..p.len())
            .map(|v| {
                (self.hidden_node[v] && self.held(v).is_none())
                    || p[v].iter().any(|x| !x.is_finite())
            })
            .collect();
        hide::place(&mut p, &self.graph, &unplaced, self.previous.as_deref());
        (p, depth)
    }

    /// Every node's position from the visible part's `part`: [`HideRun::placed`], each hidden node moved by its
    /// offset from the underlay (in 3D one band, 2 L, behind the visible part).
    fn whole(&self, part: &[f32]) -> Vec<f32> {
        let (mut p, depth) = self.placed(part);
        for v in (0..p.len()).filter(|&v| self.hidden_node[v] && self.held(v).is_none()) {
            p[v] = [p[v][0] + self.offset[v][0], p[v][1] + self.offset[v][1]];
        }
        // A dragged node counts at its pointer, so the sheets centre on the box as drawn
        for (v, at) in self.pointer.iter().enumerate() {
            if let Some([x, y]) = at {
                p[v] = [f64::from(*x), f64::from(*y)];
            }
        }
        self.fit_sheets(&mut p);
        // The back of the visible part; at 0 when no visible node has a depth (an open view of new nodes only)
        let far = self
            .keep
            .iter()
            .map(|&v| depth[v])
            .fold(f32::INFINITY, f32::min);
        let far = if far.is_finite() { far } else { 0.0 };
        #[allow(
            clippy::cast_possible_truncation,
            reason = "positions are f32; visible ones came from f32 and go back unchanged"
        )]
        let band = far - (2.0 * self.length) as f32;
        #[allow(
            clippy::cast_possible_truncation,
            reason = "positions are f32; visible ones came from f32 and go back unchanged"
        )]
        p.iter()
            .enumerate()
            .flat_map(|(v, q)| {
                // In 3D a visible node without a previous position goes to the back of the visible part
                let z = match depth[v] {
                    _ if self.hidden_node[v] => band,
                    z if z.is_nan() => far,
                    z => z,
                };
                [q[0] as f32, q[1] as f32, z].into_iter().take(self.dims)
            })
            .collect()
    }

    /// The positions as drawn from the visible part's `part`: [`HideRun::whole`], with each dragged node at its
    /// pointer.
    fn shown(&self, part: &[f32]) -> Vec<f32> {
        let mut p = self.whole(part);
        for (v, at) in self.pointer.iter().enumerate() {
            if let Some(at) = at {
                p[2 * v..2 * v + 2].copy_from_slice(at);
            }
        }
        p
    }

    /// Starts the underlay from where the visible part put its nodes: `classic` with `place: "new"` on the whole graph
    /// in 2D (the front view in 3D), each hidden node without a previous position new. `None` when every hidden node
    /// is held, or when `classic` cannot run (each then stays at its neighbours' centre).
    fn start_under(
        &mut self,
        input: &GraphInput,
        options: &LayoutOptions,
    ) -> Option<Box<dyn Engine>> {
        let (mut p, _) = self.placed(self.inner.positions());
        self.fit_sheets(&mut p);
        let mut new = false;
        #[allow(
            clippy::cast_possible_truncation,
            reason = "positions are f32; visible ones came from f32 and go back unchanged"
        )]
        let previous: Vec<f32> = p
            .iter()
            .enumerate()
            .flat_map(|(v, q)| {
                if self.hidden_node[v] && self.held(v).is_none() && !self.in_sheet(v) {
                    new = true;
                    [f32::NAN; 2]
                } else {
                    [q[0] as f32, q[1] as f32]
                }
            })
            .collect();
        if !new {
            return None;
        }
        let options = LayoutOptions {
            previous: Some(previous),
            ..options.clone()
        };
        let under = crate::create_layout(input, &options);
        debug_assert!(
            under.is_ok(),
            "the underlay starts: {:?}",
            under.as_ref().err()
        );
        under.ok()
    }

    /// Lays out each hidden part that barely touches the visible one (fewer than half its nodes with a visible or kept
    /// neighbour, as Large's Disease: 1 of 789) as its own sheet: `classic` on those parts alone, into
    /// [`HideRun::sheet`], which [`HideRun::fit_sheets`] centres behind the visible part each frame, so the hidden
    /// layer reads as a second layer behind and not a ball on the one node it hangs from.
    fn lay_sheets(&mut self, input: &GraphInput, options: &LayoutOptions) {
        let n = self.hidden_node.len();
        let new: Vec<bool> = (0..n)
            .map(|v| self.hidden_node[v] && self.held(v).is_none())
            .collect();
        // The new hidden nodes' parts, joined through edges between two of them
        let mut part: Vec<usize> = (0..n).collect();
        fn root(part: &mut [usize], mut v: usize) -> usize {
            while part[v] != v {
                part[v] = part[part[v]];
                v = part[v];
            }
            v
        }
        let mut anchored = vec![false; n];
        for &[a, b] in &input.edges {
            let (a, b) = (a as usize, b as usize);
            match (new[a], new[b]) {
                (true, true) => {
                    let (ra, rb) = (root(&mut part, a), root(&mut part, b));
                    part[ra] = rb;
                }
                (true, false) => anchored[a] = true,
                (false, true) => anchored[b] = true,
                (false, false) => {}
            }
        }
        let mut size = vec![0_usize; n];
        let mut held = vec![0_usize; n];
        for v in (0..n).filter(|&v| new[v]) {
            let r = root(&mut part, v);
            size[r] += 1;
            held[r] += usize::from(anchored[v]);
        }
        let loose: Vec<usize> = (0..n)
            .filter(|&v| {
                new[v] && {
                    let r = root(&mut part, v);
                    2 * held[r] < size[r]
                }
            })
            .collect();
        if loose.is_empty() {
            return;
        }
        let mut on = vec![false; n];
        for &v in &loose {
            on[v] = true;
        }
        let edges: Vec<usize> = (0..input.edges.len())
            .filter(|&e| input.edges[e].iter().all(|&v| on[v as usize]))
            .collect();
        // Sizes, captions and weights too: the sheet keeps its nodes apart as the front does
        let sheet_input = subgraph(input, &loose, &edges);
        let mut run = match crate::create_layout(
            &sheet_input,
            &LayoutOptions {
                place: Place::default(),
                ..options.clone()
            },
        ) {
            Ok(run) => run,
            Err(error) => {
                debug_assert!(false, "a sheet lays out: {error:?}");
                return;
            }
        };
        while !run.step(1_000).done {}
        self.sheet_iterations = run.progress().iterations;
        let laid = run.result();
        self.sheet_work = laid.chosen.budget;
        self.sheet = vec![None; n];
        for (q, &v) in laid.positions.as_chunks::<2>().0.iter().zip(&loose) {
            self.sheet[v] = Some([f64::from(q[0]), f64::from(q[1])]);
        }
    }

    /// Whether node `v` is on a sheet.
    fn in_sheet(&self, v: usize) -> bool {
        self.sheet.get(v).is_some_and(Option::is_some)
    }

    /// Puts each sheet node into `p`: the sheets centred on the visible nodes' box and shrunk to fit inside it on each
    /// axis both span, never grown (a small loose part keeps its own size; a visible part of one node or one line
    /// leaves the sheets as laid out), so they stay centred behind when a drag moves the visible part.
    fn fit_sheets(&self, p: &mut [Point]) {
        if self.sheet.is_empty() {
            return;
        }
        let box_of = |points: &mut dyn Iterator<Item = Point>| {
            let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for q in points.filter(|q| q.iter().all(|x| x.is_finite())) {
                for k in 0..2 {
                    low[k] = low[k].min(q[k]);
                    high[k] = high[k].max(q[k]);
                }
            }
            (low, high)
        };
        let (front_low, front_high) = box_of(&mut self.keep.iter().map(|&v| p[v]));
        let (back_low, back_high) = box_of(&mut self.sheet.iter().flatten().copied());
        let scale = (0..2)
            .filter(|&k| back_high[k] > back_low[k] && front_high[k] > front_low[k])
            .map(|k| (front_high[k] - front_low[k]) / (back_high[k] - back_low[k]))
            .fold(1.0, f64::min);
        let centre = |low: [f64; 2], high: [f64; 2], k: usize| {
            if low[k] <= high[k] {
                f64::midpoint(low[k], high[k])
            } else {
                0.0
            }
        };
        for (v, q) in self.sheet.iter().enumerate() {
            if let Some(q) = q {
                p[v] = std::array::from_fn(|k| {
                    centre(front_low, front_high, k)
                        + (q[k] - centre(back_low, back_high, k)) * scale
                });
            }
        }
    }

    /// Ends the underlay: each hidden node it placed keeps its offset from its neighbours' centre.
    fn end_under(&mut self) {
        let Some(under) = self.under.take() else {
            return;
        };
        let (p, _) = self.placed(self.inner.positions());
        let laid = under.positions();
        let moved: Vec<usize> = (0..p.len())
            .filter(|&v| self.hidden_node[v] && self.held(v).is_none() && !self.in_sheet(v))
            .collect();
        for v in moved {
            self.offset[v] = [
                f64::from(laid[2 * v]) - p[v][0],
                f64::from(laid[2 * v + 1]) - p[v][1],
            ];
        }
        self.under_work = under.budget();
        self.under_iterations = under.progress().iterations;
    }

    /// Node `node` of the whole graph, checked.
    fn node(&self, node: u32) -> Result<usize> {
        let v = node as usize;
        if v >= self.hidden_node.len() {
            return Err(LayoutError::OptionOutOfRange {
                option: "node",
                value: f64::from(node),
                range: "a node index below the node count",
            });
        }
        Ok(v)
    }

    /// Gives a drag to `target`, or an unpinning release (none), of node `v` to the visible part's engine; a hidden
    /// node has nothing to give. A part kept still becomes a classic run on it, done where it is drawn (every node
    /// placed, so none moves), which the drag reopens around `v`.
    fn hand(&mut self, v: usize, target: Option<[f32; 2]>) -> Result<()> {
        let Ok(part) = self.keep.binary_search(&v) else {
            return Ok(());
        };
        let call = |inner: &mut dyn Engine| {
            let part = u32::try_from(part).expect("node counts fit in u32");
            match target {
                Some([x, y]) => inner.drag(part, x, y),
                None => inner.release(part, true),
            }
        };
        match call(self.inner.as_mut()) {
            Err(LayoutError::Unsupported { option: "drag", .. }) => {
                // Releasing a node neither dragged nor pinned by the caller changes nothing
                let pinned = self.part_options.pinned.as_ref().is_some_and(|p| p[part]);
                if target.is_none() && !pinned {
                    return Ok(());
                }
                let options = LayoutOptions {
                    previous: Some(self.inner.positions().to_vec()),
                    place: Place::New,
                    ..self.part_options.clone()
                };
                let mut relax = crate::create_layout(&self.part, &options)?;
                while !relax.step(u32::MAX).done {}
                // The run it replaces, its own work only: the underlay and sheets are counted on their own
                self.earlier = self
                    .earlier
                    .saturating_add(self.inner.progress().iterations);
                self.earlier_work = [self.earlier_work, self.inner.budget()]
                    .into_iter()
                    .flatten()
                    .reduce(BudgetUse::and);
                self.inner = relax;
                call(self.inner.as_mut())
            }
            other => other,
        }
    }
}

impl Engine for HideRun {
    fn step(&mut self, n: u32) -> Step {
        let mut step = match self.under.as_mut() {
            Some(under) => {
                let step = under.step(n);
                if step.done {
                    self.end_under();
                }
                step
            }
            None => self.inner.step(n),
        };
        // The visible part done: the underlay lays the hidden nodes under it
        if step.done
            && self.under.is_none()
            && let Some(pending) = self.pending.take()
            && let Some(under) = self.start_under(&pending.0, &pending.1)
        {
            self.under = Some(under);
            step.done = false;
        }
        // Done for the first time: the drags made before go to the visible part's engine, which reopens the relax
        if step.done
            && let Some(queued) = self.queued.take()
        {
            for &(v, target) in &queued {
                // Each was checked when it was made
                let _ = self.hand(v, target);
            }
            step.done = !queued.iter().any(|&(v, _)| !self.hidden_node[v]);
        }
        let shown = self.shown(self.inner.positions());
        // While the underlay runs, the hidden nodes it places wait where they were: they move once, at done, as new
        // nodes do with `place: "new"`
        if self.under.is_some() {
            let mut shown = shown;
            let d = self.dims;
            for v in (0..self.hidden_node.len()).filter(|&v| {
                self.hidden_node[v]
                    && self.held(v).is_none()
                    && self.pointer.get(v).is_none_or(Option::is_none)
            }) {
                shown[d * v..d * (v + 1)].copy_from_slice(&self.positions[d * v..d * (v + 1)]);
            }
            self.positions = shown;
        } else {
            self.positions = shown;
        }
        self.finished = step.done;
        step.fraction = self.progress().fraction;
        step
    }

    fn progress(&self) -> Progress {
        let inner = self.inner.progress();
        Progress {
            // Below 1 until a step says done, and 1 from then, while a drag reopens the relax too
            // The visible part over its share, the underlay over the rest
            fraction: if self.finished || self.queued.is_none() {
                1.0
            } else if let Some(under) = &self.under {
                let end = self.base + self.span;
                (end + (1.0 - end) * under.progress().fraction).min(0.999_999)
            } else {
                (self.base + self.span * inner.fraction).min(0.999_999)
            },
            iterations: self
                .earlier
                .saturating_add(inner.iterations)
                .saturating_add(self.under_iterations)
                .saturating_add(self.sheet_iterations)
                .saturating_add(self.under.as_ref().map_or(0, |u| u.progress().iterations)),
            expected_iterations: None,
            ..inner
        }
    }

    fn positions(&self) -> &[f32] {
        &self.positions
    }

    /// Ends on the layout the run has; drags queued before done reopen the relax at done, and end too.
    fn finish(&mut self) {
        if self.finished {
            return;
        }
        let fraction = self.progress().fraction;
        // Nothing left to cut: an inner run placed at create, with no underlay to come
        let complete =
            self.inner.progress().fraction >= 1.0 && self.pending.is_none() && self.under.is_none();
        loop {
            match self.under.as_mut() {
                Some(under) => under.finish(),
                None => self.inner.finish(),
            }
            if self.step(0).done {
                break;
            }
        }
        if !complete {
            self.stopped = Some(fraction);
        }
    }

    /// Before done the node is drawn at the pointer and the forces don't see it; at done the drag goes to the visible
    /// part's engine, which reopens the relax around it. A hidden node is held at the pointer with no forces.
    fn drag(&mut self, node: u32, x: f32, y: f32) -> Result<()> {
        let v = self.node(node)?;
        if let Some(bad) = [x, y].into_iter().find(|c| !c.is_finite()) {
            return Err(LayoutError::OptionOutOfRange {
                option: "drag",
                value: f64::from(bad),
                range: "a finite position",
            });
        }
        if self.pointer.is_empty() {
            self.pointer = vec![None; self.hidden_node.len()];
        }
        self.pointer[v] = Some([x, y]);
        let given = if let Some(queued) = self.queued.as_mut() {
            queued.push((v, Some([x, y])));
            Ok(())
        } else {
            self.hand(v, Some([x, y]))
        };
        self.positions = self.shown(self.inner.positions());
        given
    }

    fn release(&mut self, node: u32, unpin: bool) -> Result<()> {
        let v = self.node(node)?;
        if !unpin {
            return Ok(());
        }
        let dragged = self.pointer.get_mut(v).and_then(Option::take).is_some();
        // Released after a drag, a held hidden node goes back to its spot from `previous`; unpinned without one (a
        // node placed with `place: "new"`), it is no longer held there
        if !dragged && let Some(q) = self.held.as_mut() {
            q[v] = [f64::NAN; 2];
        }
        // Pinned by the caller, or placed with `place: "new"`, which pins every node with a previous position
        let options = &self.part_options;
        let pinned = self.keep.binary_search(&v).is_ok_and(|part| {
            options.pinned.as_ref().is_some_and(|p| p[part])
                || (options.place == Place::New
                    && options
                        .previous
                        .as_ref()
                        .is_some_and(|q| !q[self.dims * part].is_nan()))
        });
        let given = if let Some(queued) = self.queued.as_mut() {
            // A release that changes nothing isn't queued, so it doesn't reopen the run at done
            if dragged || pinned {
                queued.push((v, None));
            }
            Ok(())
        } else {
            self.hand(v, None)
        };
        self.positions = self.shown(self.inner.positions());
        given
    }

    /// The work of every run summed: the visible part, the underlay and a drag's relax after done.
    fn budget(&self) -> Option<BudgetUse> {
        let own = self.inner.budget();
        let under = self.under.as_ref().and_then(|u| u.budget());
        let sum = [
            self.earlier_work,
            own,
            self.sheet_work,
            self.under_work,
            under,
        ]
        .into_iter()
        .flatten()
        .reduce(BudgetUse::and);
        sum.map(|used| BudgetUse {
            auto: self.auto,
            ..used
        })
    }

    fn result(&self) -> LayoutResult {
        let result = self.inner.result();
        LayoutResult {
            positions: self.shown(&result.positions),
            layer: self.hidden_node.iter().map(|&h| -i8::from(h)).collect(),
            opacity: self
                .hidden_node
                .iter()
                .map(|&h| if h { HIDDEN_OPACITY } else { 1.0 })
                .collect(),
            derived: self.derived.clone(),
            hidden: self.hidden.clone(),
            hide_candidates: self.candidates.clone(),
            drawn_reason: if self.hidden.is_empty() {
                ""
            } else {
                self.reason
            },
            chosen: kosmeo_core::Chosen {
                budget: self.budget(),
                stopped: self.stopped,
                ..result.chosen.clone()
            },
            ..result
        }
    }
}

#[cfg(test)]
mod tests {
    use kosmeo_core::Preset;

    use super::*;

    /// A ring of 60 with a chord every third node; every fifth node of type 1, the rest type 0; chords of edge type 1,
    /// ring edges type 0.
    #[test]
    fn a_subgraph_keeps_what_its_nodes_and_edges_carry() {
        let input = GraphInput {
            size: Some(vec![1.0, 2.0, 3.0, 4.0]),
            caption: Some(vec![[1.0, 1.0], [2.0, 2.0], [3.0, 3.0], [4.0, 4.0]]),
            group: Some(vec![0, 1, 2, 3]),
            edge_weights: Some(vec![0.5, 1.5, 2.5]),
            edge_lengths: Some(vec![1.0, 2.0, 3.0]),
            ..GraphInput::new(4, vec![[0, 1], [1, 2], [2, 3]])
        };
        // Nodes 1, 2 and 3 with the edges between them, renumbered from 0
        let part = subgraph(&input, &[1, 2, 3], &[1, 2]);
        assert_eq!(part.node_count, 3);
        assert_eq!(part.edges, vec![[0, 1], [1, 2]]);
        assert_eq!(part.size, Some(vec![2.0, 3.0, 4.0]));
        assert_eq!(part.caption, Some(vec![[2.0, 2.0], [3.0, 3.0], [4.0, 4.0]]));
        assert_eq!(part.group, Some(vec![1, 2, 3]));
        assert_eq!(part.edge_weights, Some(vec![1.5, 2.5]));
        assert_eq!(part.edge_lengths, Some(vec![2.0, 3.0]));
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_hidden_edge_type_leaves_the_whole_budget_to_the_visible_part() {
        // No underlay to lay out: nothing of the budget is set aside for one
        let options = LayoutOptions {
            hide: Hide::Types {
                node: None,
                edge: Some(1),
            },
            budget: WorkBudget::Units(500),
            ..LayoutOptions::preset(Preset::Classic)
        };
        let input = typed();
        let result = crate::layout(&input, &options).expect("lays out");
        let planned =
            |result: &LayoutResult| result.chosen.budget.expect("a numeric budget").planned;
        // As the visible part laid out alone on the same budget
        let ring: Vec<usize> = (0..input.edges.len()).filter(|&e| e < 60).collect();
        let keep: Vec<usize> = (0..60).collect();
        let alone = LayoutOptions {
            hide: Hide::None,
            ..options
        };
        let alone = crate::layout(&subgraph(&input, &keep, &ring), &alone).expect("lays out");
        assert_eq!(planned(&result), planned(&alone));
    }

    #[cfg(feature = "multilevel")]
    /// A ring of 60 (type 0) and a ring of 40 (type 1) hanging from it by one edge: a loose hidden part, a sheet.
    fn loose() -> GraphInput {
        let mut edges: Vec<[u32; 2]> = (0..60).map(|v| [v, (v + 1) % 60]).collect();
        edges.extend((0..40).map(|v| [60 + v, 60 + (v + 1) % 40]));
        edges.push([0, 60]);
        GraphInput {
            node_type: Some((0..100).map(|v| u32::from(v >= 60)).collect()),
            ..GraphInput::new(100, edges)
        }
    }

    #[cfg(feature = "multilevel")]
    /// The iterations a whole run of `options` on `input` reports.
    fn iterations(input: &GraphInput, options: &LayoutOptions) -> u32 {
        let mut run = crate::create_layout(input, options).expect("creates");
        while !run.step(1_000).done {}
        run.progress().iterations
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn progress_counts_the_sheets_iterations() {
        let input = loose();
        let hidden = LayoutOptions {
            hide: Hide::Types {
                node: Some(1),
                edge: None,
            },
            ..LayoutOptions::preset(Preset::Classic)
        };
        // At least the visible ring's and the hidden ring's own runs, the sheet's
        let ring = |n: u32| GraphInput::new(n, (0..n).map(|v| [v, (v + 1) % n]).collect());
        let classic = LayoutOptions::preset(Preset::Classic);
        let parts = iterations(&ring(60), &classic) + iterations(&ring(40), &classic);
        let total = iterations(&input, &hidden);
        assert!(
            total >= parts,
            "{total} iterations, the parts alone {parts}"
        );
    }

    fn typed() -> GraphInput {
        let n = 60;
        let mut edges: Vec<[u32; 2]> = (0..n).map(|v| [v, (v + 1) % n]).collect();
        edges.extend((0..n).step_by(3).map(|v| [v, (v + n / 2 + 7) % n]));
        GraphInput {
            node_type: Some((0..n).map(|v| u32::from(v % 5 == 0)).collect()),
            edge_type: Some((0..edges.len()).map(|e| u32::from(e >= 60)).collect()),
            caption: Some(vec![[24.0, 12.0]; n as usize]),
            ..GraphInput::new(n, edges)
        }
    }

    fn classic(hide: Hide) -> LayoutOptions {
        LayoutOptions {
            hide,
            ..LayoutOptions::preset(Preset::Classic)
        }
    }

    #[cfg(feature = "multilevel")]
    fn points(flat: &[f32]) -> Vec<Point> {
        flat.as_chunks::<2>()
            .0
            .iter()
            .map(|xy| [f64::from(xy[0]), f64::from(xy[1])])
            .collect()
    }

    /// The input without what `hidden` hides, built independently of the wrapper, and per kept node its
    /// index in `input`.
    #[cfg(feature = "multilevel")]
    fn part(input: &GraphInput, hidden: HiddenType) -> (GraphInput, Vec<usize>) {
        let (nodes, edges) = hide::hides(input, &[hidden]);
        let keep: Vec<usize> = (0..nodes.len()).filter(|&v| !nodes[v]).collect();
        let at =
            |v: u32| u32::try_from(keep.iter().position(|&k| k == v as usize).unwrap()).unwrap();
        let kept: Vec<usize> = (0..edges.len()).filter(|&e| !edges[e]).collect();
        let part = GraphInput {
            node_type: Some(pick(input.node_type.as_ref().unwrap(), &keep)),
            edge_type: Some(pick(input.edge_type.as_ref().unwrap(), &kept)),
            caption: Some(pick(input.caption.as_ref().unwrap(), &keep)),
            ..GraphInput::new(
                u32::try_from(keep.len()).unwrap(),
                kept.iter().map(|&e| input.edges[e].map(at)).collect(),
            )
        };
        (part, keep)
    }

    /// Steps `run` to done.
    #[cfg(feature = "multilevel")]
    fn settle(run: &mut dyn Engine) {
        while !run.step(1000).done {}
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_relax_after_done_counts_the_underlay_once() {
        // An open view keeps its visible part still, which doesn't drag: a drag after done relaxes it into a new run;
        // its hidden nodes are new, so the underlay lays them out
        let input = typed();
        let hide = Hide::Types {
            node: Some(1),
            edge: None,
        };
        let plain = crate::layout(&input, &classic(hide.clone()))
            .unwrap()
            .positions;
        let previous = (0..60)
            .flat_map(|v| {
                if v % 5 == 0 {
                    [f32::NAN; 2]
                } else {
                    [plain[2 * v], plain[2 * v + 1]]
                }
            })
            .collect();
        let options = LayoutOptions {
            previous: Some(previous),
            ..classic(hide)
        };
        let (mut run, _) = build(&input, &options).unwrap();
        settle(&mut run);
        assert!(run.under_iterations > 0);
        let before = run.progress().iterations;
        let work = run.budget().map(|b| b.units);
        run.drag(7, 0.0, 0.0).unwrap();
        let relax = run.inner.progress().iterations;
        assert!(relax > 0);
        assert_eq!(run.progress().iterations, before + relax);
        let relax_work = run.inner.budget().map_or(0, |b| b.units);
        assert_eq!(run.budget().map(|b| b.units), work.map(|w| w + relax_work));
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_queued_release_that_changes_nothing_ends_the_run_on_time() {
        let options = classic(Hide::Types {
            node: Some(1),
            edge: None,
        });
        let steps = |release: bool| {
            let mut run = create(&typed(), &options).unwrap().0;
            if release {
                // Node 7 is visible, never dragged and not pinned
                run.release(7, true).unwrap();
            }
            let mut steps = 1;
            while !run.step(7).done {
                steps += 1;
            }
            steps
        };
        assert_eq!(steps(true), steps(false));
        // With `place: "new"` every placed node is pinned, so releasing one before done frees it
        let input = typed();
        let previous = crate::layout(&input, &classic(Hide::None))
            .unwrap()
            .positions;
        let placed = LayoutOptions {
            previous: Some(previous),
            place: Place::New,
            ..options.clone()
        };
        let finished = |release: bool| {
            let mut run = create(&input, &placed).unwrap().0;
            if release {
                run.release(7, true).unwrap();
            }
            while !run.step(7).done {}
            run.result().positions
        };
        assert_ne!(finished(true)[14..16], finished(false)[14..16]);
        // A hidden placed node is held at its previous position until released, then placed as any hidden node is
        let mut run = create(&input, &placed).unwrap().0;
        run.release(5, true).unwrap();
        while !run.step(7).done {}
        let free = run.result().positions;
        assert_ne!(free[10..12], finished(false)[10..12]);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_queued_drag_reopens_at_done_as_a_drag_after_done_does() {
        let input = typed();
        // The visible part is classic's own run, which the drag reopens
        let options = classic(Hide::Types {
            node: Some(1),
            edge: None,
        });
        let plain = crate::layout(&input, &options).unwrap().positions;
        let at = [plain[14] + 40.0, plain[15] - 25.0];
        // Before done the node is drawn at the pointer in every frame, and the forces don't see it
        let mut queued = create(&input, &options).unwrap().0;
        queued.drag(7, at[0], at[1]).unwrap();
        assert_eq!(queued.positions()[14..16], at);
        let mut frames = 0;
        while !queued.step(7).done {
            assert_eq!(queued.positions()[14..16], at);
            frames += 1;
        }
        assert!(frames > 1);
        // After done the drag reopens the relax: not done, at fraction 1, until it settles
        let mut after = create(&input, &options).unwrap().0;
        settle(after.as_mut());
        after.drag(7, at[0], at[1]).unwrap();
        assert_eq!(after.progress().fraction, 1.0);
        assert!(!after.step(1).done);
        assert_eq!(after.progress().fraction, 1.0);
        settle(after.as_mut());
        let (queued, after) = (queued.result(), after.result());
        assert_eq!(queued.drawn_reason, FRESH);
        assert_eq!(queued.positions, after.positions);
        assert_eq!(queued.positions[14..16], at);
        assert_eq!(queued.layer, after.layer);
        // Its neighbours followed; beyond the reopened ball (DRAG_HOPS on the visible part) and the hidden nodes
        // placed from it, nothing moved: the part kept still reopens exactly where it was drawn
        assert_ne!(queued.positions[16..18], plain[16..18]);
        let graph = Graph::new(&input);
        let mut hops = vec![u32::MAX; 60];
        let mut ring = vec![7];
        hops[7] = 0;
        for h in 1..=kosmeo_core::options::DRAG_HOPS + 1 {
            ring = ring
                .iter()
                .flat_map(|&u| graph.neighbours(u).to_vec())
                .map(|w| w as usize)
                .filter(|&w| hops[w] == u32::MAX)
                .collect();
            for &w in &ring {
                hops[w] = h;
            }
        }
        let far: Vec<usize> = (0..60).filter(|&v| hops[v] == u32::MAX).collect();
        assert!(far.len() > 10, "{}", far.len());
        for v in far {
            assert_eq!(
                queued.positions[2 * v..2 * v + 2],
                plain[2 * v..2 * v + 2],
                "node {v}"
            );
        }
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_dragged_hidden_node_is_held_and_nothing_else_moves() {
        let input = typed();
        let options = classic(Hide::Types {
            node: Some(1),
            edge: None,
        });
        let plain = crate::layout(&input, &options).unwrap().positions;
        let at = [plain[10] - 30.0, plain[11] + 20.0];
        let mut run = create(&input, &options).unwrap().0;
        run.drag(5, at[0], at[1]).unwrap();
        settle(run.as_mut());
        let held = run.result().positions;
        assert_eq!(held[10..12], at);
        for v in (0..60).filter(|&v| v != 5) {
            assert_eq!(held[2 * v..2 * v + 2], plain[2 * v..2 * v + 2], "node {v}");
        }
        // Released and unpinned, it goes back to its spot under its neighbours at once: no forces move it
        run.release(5, true).unwrap();
        assert!(run.step(1).done);
        assert_eq!(run.result().positions, plain);
        assert_eq!(
            run.drag(60, 0.0, 0.0),
            Err(LayoutError::OptionOutOfRange {
                option: "node",
                value: 60.0,
                range: "a node index below the node count",
            })
        );
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_released_held_hidden_node_goes_back_to_its_old_spot() {
        // An open view: node 5 (hidden) has a spot of its own, off its neighbours' centre
        let input = typed();
        let mut previous = crate::layout(&input, &classic(Hide::None))
            .unwrap()
            .positions;
        previous[10] += 40.0;
        let options = LayoutOptions {
            previous: Some(previous.clone()),
            ..classic(Hide::Types {
                node: Some(1),
                edge: None,
            })
        };
        let mut run = create(&input, &options).unwrap().0;
        settle(run.as_mut());
        assert_eq!(run.result().positions[10..12], previous[10..12]);
        run.drag(5, 0.0, 0.0).unwrap();
        settle(run.as_mut());
        run.release(5, true).unwrap();
        settle(run.as_mut());
        assert_eq!(run.result().positions[10..12], previous[10..12]);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn finishing_a_run_placed_at_create_does_not_report_it_stopped() {
        let input = typed();
        let previous = crate::layout(&input, &classic(Hide::None))
            .unwrap()
            .positions;
        let options = LayoutOptions {
            previous: Some(previous),
            ..classic(Hide::Types {
                node: Some(1),
                edge: None,
            })
        };
        let mut run = create(&input, &options).unwrap().0;
        run.finish();
        assert_eq!(run.result().chosen.stopped, None);
    }

    /// The visible part of `typed()` without node type 1, and per kept node its index.
    #[cfg(feature = "multilevel")]
    fn without_type_1() -> (GraphInput, Vec<usize>) {
        part(&typed(), given(&typed(), &[1], &[])[0])
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_fresh_run_lays_out_only_the_visible_part() {
        let input = typed();
        let types = Hide::Types {
            node: Some(1),
            edge: None,
        };
        let result = crate::layout(&input, &classic(types)).unwrap();
        let (part, keep) = without_type_1();
        let alone = crate::layout(&part, &classic(Hide::None)).unwrap();
        for (i, &v) in keep.iter().enumerate() {
            assert_eq!(
                result.positions[2 * v..2 * v + 2],
                alone.positions[2 * i..2 * i + 2],
                "node {v}"
            );
        }
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn auto_hides_the_costliest_type() {
        let input = typed();
        let costed = hide::cost(&input, &hide::candidates(&input));
        let best = hide::choose(&costed).expect("a type");
        let result = crate::layout(&input, &classic(Hide::Auto)).unwrap();
        assert_eq!(result.hidden, [best]);
        assert_eq!(result.hide_candidates, costed);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_numeric_budget_is_split_by_the_visible_share() {
        let input = typed();
        let (part, _) = without_type_1();
        let units = 1_000_u64;
        let whole = u64::from(input.node_count) + input.edges.len() as u64;
        let shown = u64::from(part.node_count) + part.edges.len() as u64;
        let with = |hide: Hide, units: u64| LayoutOptions {
            budget: WorkBudget::Units(units),
            ..classic(hide)
        };
        let types = Hide::Types {
            node: Some(1),
            edge: None,
        };
        let result = crate::layout(&input, &with(types, units)).unwrap();
        let alone = crate::layout(&part, &with(Hide::None, units * shown / whole)).unwrap();
        let (_, keep) = without_type_1();
        for (i, &v) in keep.iter().enumerate() {
            assert_eq!(
                result.positions[2 * v..2 * v + 2],
                alone.positions[2 * i..2 * i + 2],
                "node {v}"
            );
        }
        let used = result.chosen.budget.expect("a budget");
        assert!(
            used.units >= alone.chosen.budget.expect("a budget").units,
            "{used:?}"
        );
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_budget_of_one_unit_still_runs() {
        let options = LayoutOptions {
            budget: WorkBudget::Units(1),
            ..classic(Hide::Types {
                node: Some(1),
                edge: None,
            })
        };
        let result = crate::layout(&typed(), &options).unwrap();
        assert_eq!(result.positions.len(), 120);
        assert!(result.positions.iter().all(|x| x.is_finite()));
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_type_nobody_has_hides_nothing() {
        let input = typed();
        let plain = crate::layout(&input, &classic(Hide::None)).unwrap();
        let untyped = GraphInput {
            edge_type: None,
            ..typed()
        };
        let plain_untyped = crate::layout(&untyped, &classic(Hide::None)).unwrap();
        for (input, hide, plain) in [
            (
                &input,
                Hide::Types {
                    node: Some(7),
                    edge: None,
                },
                &plain,
            ),
            (
                &untyped,
                Hide::Types {
                    node: None,
                    edge: Some(0),
                },
                &plain_untyped,
            ),
        ] {
            let result = crate::layout(input, &classic(hide.clone())).unwrap();
            assert_eq!(result.positions, plain.positions, "{hide:?}");
            assert!(result.layer.iter().all(|&l| l == 0), "{hide:?}");
            assert_eq!(result.hidden, [], "{hide:?}");
        }
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn the_underlay_moves_the_hidden_nodes_and_keeps_the_visible_ones() {
        let input = typed();
        let types = Hide::Types {
            node: Some(1),
            edge: None,
        };
        let result = crate::layout(&input, &classic(types)).unwrap();
        // The hidden nodes are laid by classic under the visible part, not left at their neighbours' centre; on
        // layer -1 at opacity 0.25
        let p = points(&result.positions);
        let graph = Graph::new(&input);
        let off_centre = (0..60).filter(|v| v % 5 == 0).filter(|&v| {
            let near: Vec<usize> = graph.neighbours(v).iter().map(|&u| u as usize).collect();
            let count = near.len() as f64;
            let x = near.iter().map(|&u| p[u][0]).sum::<f64>() / count;
            let y = near.iter().map(|&u| p[u][1]).sum::<f64>() / count;
            (p[v][0] - x).abs() > 1e-3 || (p[v][1] - y).abs() > 1e-3
        });
        assert!(off_centre.count() > 0);
        for v in (0..60).filter(|v| v % 5 == 0) {
            assert_eq!((result.layer[v], result.opacity[v]), (-1, 0.25));
        }
        assert!(result.positions.iter().all(|x| x.is_finite()));
        assert_eq!(result.layer.iter().filter(|&&l| l == 0).count(), 48);
        assert_eq!(
            result.hidden,
            [HiddenType {
                node: true,
                type_index: 1,
                score: 0.0,
                hidden_nodes: 12,
                eligible: true,
            }]
        );
        assert_eq!(result.hide_candidates, []);
        // Ring neighbours of a hidden node become derived edges through it
        assert!(result.derived.contains(&[4, 6, 5]));
        assert!(
            result
                .derived
                .iter()
                .all(|&[a, b, via]| a < b && via % 5 == 0)
        );
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn an_edge_type_leaves_the_layout_and_its_nodes_stay() {
        let input = typed();
        let types = Hide::Types {
            node: None,
            edge: Some(1),
        };
        let result = crate::layout(&input, &classic(types)).unwrap();
        // Every node is in the visible part, laid out without the type's edges
        let (part, _) = part(&input, given(&input, &[], &[1])[0]);
        let alone = crate::layout(&part, &classic(Hide::None)).unwrap();
        assert_eq!(result.positions, alone.positions);
        assert!(result.layer.iter().all(|&l| l == 0));
        assert!(result.opacity.iter().all(|&o| o == 1.0));
        assert_eq!(result.derived, Vec::<[u32; 3]>::new());
        assert_eq!(result.hidden.len(), 1);
        assert!(!result.hidden[0].node);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn auto_without_types_keeps_the_plain_layout() {
        let input = GraphInput::new(5, vec![[0, 1], [1, 2], [2, 3], [3, 4]]);
        let plain = crate::layout(&input, &classic(Hide::None)).unwrap();
        let result = crate::layout(&input, &classic(Hide::Auto)).unwrap();
        assert_eq!(result.positions, plain.positions);
        assert_eq!(result.hidden, []);
        assert_eq!(result.hide_candidates, []);
        assert!(result.layer.iter().all(|&l| l == 0));
    }

    /// `typed()` laid out with node type 1 hidden, and grown by 6 new visible nodes off node 1 (the first also off
    /// hidden node 0) and 4 new hidden ones, each off one new visible node: the grown input and its `previous`.
    #[cfg(feature = "multilevel")]
    fn grown_open_view() -> (Vec<f32>, GraphInput, Vec<f32>) {
        let input = typed();
        let hidden = Hide::Types {
            node: Some(1),
            edge: None,
        };
        let first = crate::layout(&input, &classic(hidden)).unwrap().positions;
        let mut edges = input.edges.clone();
        edges.extend((60..66).map(|v| [1, v]));
        edges.push([0, 60]);
        edges.extend((0..4).map(|i| [60 + i, 66 + i]));
        let mut node_type = input.node_type.clone().unwrap();
        node_type.extend([0, 0, 0, 0, 0, 0, 1, 1, 1, 1]);
        let mut edge_type = input.edge_type.clone().unwrap();
        edge_type.resize(edges.len(), 0);
        let grown = GraphInput {
            node_type: Some(node_type),
            edge_type: Some(edge_type),
            caption: Some(vec![[24.0, 12.0]; 70]),
            ..GraphInput::new(70, edges)
        };
        let mut previous = first.clone();
        previous.resize(140, f32::NAN);
        (first, grown, previous)
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn place_new_with_hide_keeps_visible_and_hidden_nodes_and_places_the_new_ones_at_done() {
        let (first, grown, previous) = grown_open_view();
        let options = LayoutOptions {
            previous: Some(previous),
            anchor: Some(1),
            place: Place::New,
            ..classic(Hide::Types {
                node: Some(1),
                edge: None,
            })
        };
        let mut run = crate::create_layout(&grown, &options).unwrap();
        let bits = |p: &[f32]| p.iter().map(|x| x.to_bits()).collect::<Vec<u32>>();
        let kept = bits(&first);
        let mid = run.positions()[132..].to_vec();
        assert_eq!(bits(&run.positions()[..120]), kept, "the first frame");
        let mut frames = 0;
        loop {
            let done = run.step(1).done;
            let p = run.positions();
            // Hidden node 0 too, though its new visible neighbour 60 moves
            assert_eq!(bits(&p[..120]), kept, "frame {frames}");
            if done {
                assert_ne!(p[132..], mid[..], "the new hidden nodes are placed at done");
                break;
            }
            assert_eq!(
                p[132..],
                mid[..],
                "frame {frames}: new hidden nodes wait for done"
            );
            frames += 1;
        }
        assert!(frames > 2, "{frames}");
        let result = run.result();
        assert_eq!(bits(&result.positions[..120]), kept);
        assert_eq!(result.drawn_reason, PLACED_NEW);
        assert_eq!(result.chosen.place, "new");
        assert_eq!(result.hidden.len(), 1);
        assert_eq!(result.hidden[0].score, 0.0, "given types are not scored");
        assert!(
            result.hide_candidates.is_empty(),
            "given types are not scored against others"
        );
        let types = grown.node_type.as_deref().unwrap();
        assert!((0..70).all(|v| result.layer[v] == -i8::from(types[v] == 1)));
        // `auto` counts the types, and still keeps every placed node
        let auto = LayoutOptions {
            hide: Hide::Auto,
            ..options
        };
        let result = crate::layout(&grown, &auto).unwrap();
        assert_eq!(bits(&result.positions[..120]), kept);
        assert!(!result.hide_candidates.is_empty(), "auto counts the types");
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn an_open_view_counts_the_types_and_keeps_the_visible_nodes_still() {
        let input = typed();
        let before = crate::layout(&input, &classic(Hide::None)).unwrap();
        let options = LayoutOptions {
            previous: Some(before.positions.clone()),
            ..classic(Hide::Auto)
        };
        let result = crate::layout(&input, &options).unwrap();
        let costed = hide::cost(&input, &hide::candidates(&input));
        assert_eq!(result.hide_candidates, costed);
        let chosen = hide::choose(&costed).unwrap();
        let (_, keep) = part(&input, chosen);
        for &v in &keep {
            assert_eq!(
                result.positions[2 * v..2 * v + 2],
                before.positions[2 * v..2 * v + 2],
                "node {v}"
            );
        }
        assert_eq!(result.drawn_reason, OPEN_VIEW);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn hiding_no_type_keeps_the_whole_budget() {
        // No type hidden: the one run spends the call's budget as without hide
        let input = typed();
        let budget = |hide| LayoutOptions {
            budget: kosmeo_core::WorkBudget::Units(20_000),
            ..classic(hide)
        };
        let none = crate::layout(&input, &budget(Hide::None)).unwrap();
        let empty = Hide::Types {
            node: None,
            edge: None,
        };
        let typed_none = crate::layout(&input, &budget(empty)).unwrap();
        assert_eq!(typed_none.positions, none.positions);
        assert_eq!(typed_none.chosen.budget, none.chosen.budget);
    }

    /// [`typed`] with its hidden types told apart: node type 1 on every tenth node and type 2 on the other fifths, the
    /// chords alternately edge types 1 and 2.
    #[cfg(feature = "multilevel")]
    fn typed_apart() -> GraphInput {
        let one = typed();
        let apart = |t: &Vec<u32>, by: usize| {
            let apart = t.iter().enumerate();
            apart
                .map(|(i, &t)| if t == 1 && i % (2 * by) != 0 { 2 } else { t })
                .collect()
        };
        GraphInput {
            node_type: one.node_type.as_ref().map(|t| apart(t, 5)),
            edge_type: one.edge_type.as_ref().map(|t| apart(t, 1)),
            ..one
        }
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn several_types_hide_as_one_type_on_all_their_nodes_and_edges() {
        // A loose hidden part of two types is one sheet
        let sheet = GraphInput {
            node_type: Some(
                (0..100)
                    .map(|v| if v < 60 { 0 } else { 1 + v % 2 })
                    .collect(),
            ),
            ..loose()
        };
        let whole = GraphInput {
            node_type: Some(vec![1; 100]),
            ..loose()
        };
        let open = crate::layout(&typed(), &classic(Hide::None))
            .unwrap()
            .positions;
        let flat = LayoutOptions::preset;
        let space = |preset| LayoutOptions {
            dimensions: Dimensions::Three,
            ..flat(preset)
        };
        let budget = LayoutOptions {
            budget: WorkBudget::Units(5_000),
            ..flat(Preset::Classic)
        };
        let previous = LayoutOptions {
            previous: Some(open),
            ..flat(Preset::Classic)
        };
        let (apart, typed) = (typed_apart(), typed());
        // The graph, what to hide of it (a type twice is hidden once), and the same graph with those as type 1
        for (several, node, edge, one, options) in [
            (&apart, vec![2, 1, 2], vec![], &typed, flat(Preset::Classic)),
            (
                &apart,
                vec![1, 2],
                vec![1, 2],
                &typed,
                flat(Preset::Classic),
            ),
            (&apart, vec![], vec![2, 1, 1], &typed, flat(Preset::Classic)),
            (&apart, vec![1, 2], vec![], &typed, flat(Preset::Multilevel)),
            (&apart, vec![1, 2], vec![], &typed, space(Preset::Classic)),
            (&apart, vec![1, 2], vec![1, 2], &typed, budget),
            (&apart, vec![1, 2], vec![], &typed, previous),
            (&sheet, vec![1, 2], vec![], &loose(), flat(Preset::Classic)),
            // Every node hidden
            (&sheet, vec![0, 1, 2], vec![], &whole, flat(Preset::Classic)),
        ] {
            let label = format!("{node:?} {edge:?} {:?}", options.preset);
            let one_type = Hide::Types {
                node: (!node.is_empty()).then_some(1),
                edge: (!edge.is_empty()).then_some(1),
            };
            let several_types = Hide::Several { node, edge };
            let run = |input: &GraphInput, hide: Hide| {
                let options = LayoutOptions {
                    hide,
                    ..options.clone()
                };
                let mut run = crate::create_layout(input, &options).unwrap();
                settle(run.as_mut());
                let laid = run.result();
                // A hidden node dragged, then a visible one, whose hidden neighbours follow it
                if laid.chosen.drag {
                    run.drag(5, 40.0, -30.0).unwrap();
                    run.drag(7, 25.0, 90.0).unwrap();
                    settle(run.as_mut());
                }
                (laid, run.result().positions)
            };
            let (a, a_dragged) = run(several, several_types);
            let (b, b_dragged) = run(one, one_type);
            assert_eq!(a.positions, b.positions, "{label}");
            assert_eq!(a_dragged, b_dragged, "{label}: dragged");
            assert_eq!(a.layer, b.layer, "{label}");
            assert_eq!(a.opacity, b.opacity, "{label}");
            assert_eq!(a.derived, b.derived, "{label}");
            assert_eq!(a.drawn_reason, b.drawn_reason, "{label}");
            assert_eq!(a.chosen.budget, b.chosen.budget, "{label}");
        }
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn several_types_are_reported_once_each_in_the_order_given() {
        let hidden = |node: Vec<u32>, edge: Vec<u32>| {
            let options = classic(Hide::Several { node, edge });
            let result = crate::layout(&typed_apart(), &options).unwrap();
            assert_eq!(result.hide_candidates, []);
            let of = |k: &HiddenType| (k.node, k.type_index, k.hidden_nodes);
            result.hidden.iter().map(of).collect::<Vec<_>>()
        };
        // Type 7 is on nothing, so it hides nothing
        assert_eq!(
            hidden(vec![2, 7, 1, 2], vec![2, 1, 2]),
            [(true, 2, 6), (true, 1, 6), (false, 2, 0), (false, 1, 0)]
        );
        assert_eq!(hidden(vec![1], vec![]), [(true, 1, 6)]);
        assert_eq!(hidden(vec![], vec![]), []);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn given_types_are_not_scored() {
        let input = typed();
        let before = crate::layout(&input, &classic(Hide::None)).unwrap();
        let both = Hide::Types {
            node: Some(1),
            edge: Some(1),
        };
        let given = [
            HiddenType {
                node: true,
                type_index: 1,
                score: 0.0,
                hidden_nodes: 12,
                eligible: true,
            },
            HiddenType {
                node: false,
                type_index: 1,
                score: 0.0,
                hidden_nodes: 0,
                eligible: true,
            },
        ];
        for previous in [None, Some(before.positions.clone())] {
            let options = LayoutOptions {
                previous,
                ..classic(both.clone())
            };
            let result = crate::layout(&input, &options).unwrap();
            assert_eq!(result.hidden, given);
            assert_eq!(result.hide_candidates, []);
        }
    }

    #[test]
    fn engines_without_a_warm_start_keep_the_visible_nodes_still() {
        let input = typed();
        // A previous drawing: the ring on a circle, one node without a position
        let mut previous: Vec<f32> = (0..60)
            .flat_map(|v| {
                let angle = std::f64::consts::TAU * f64::from(v) / 60.0;
                #[allow(clippy::cast_possible_truncation, reason = "test positions")]
                let at = [
                    (100.0 * kosmeo_core::math::cos(angle)) as f32,
                    (100.0 * kosmeo_core::math::sin(angle)) as f32,
                ];
                at
            })
            .collect();
        previous[2 * 7] = f32::NAN;
        previous[2 * 7 + 1] = f32::NAN;
        for preset in [Preset::Multilevel, Preset::Kosmeo, Preset::Stress] {
            let options = LayoutOptions {
                previous: Some(previous.clone()),
                hide: Hide::Types {
                    node: Some(1),
                    edge: None,
                },
                ..LayoutOptions::preset(preset)
            };
            let mut run = crate::create_layout(&input, &options).expect("kept still");
            while !run.step(100).done {}
            let result = run.result();
            let types = input.node_type.as_deref().expect("typed");
            for v in 0..60 {
                let at = [result.positions[2 * v], result.positions[2 * v + 1]];
                assert!(at.iter().all(|x| x.is_finite()), "{preset:?} {v}");
                if types[v] == 1 {
                    assert_eq!(result.layer[v], -1, "{preset:?} {v}");
                } else {
                    assert_eq!(result.layer[v], 0, "{preset:?} {v}");
                    if v != 7 {
                        assert_eq!(
                            at,
                            [previous[2 * v], previous[2 * v + 1]],
                            "{preset:?} {v} moved"
                        );
                    }
                }
            }
            let whole = crate::create_layout(&input, &options).expect("kept still");
            let mut whole = whole;
            while !whole.step(100).done {}
            assert_eq!(result.derived, whole.result().derived, "{preset:?}");
            assert!(!result.derived.is_empty(), "{preset:?}");
        }
    }

    #[cfg(all(feature = "energy", feature = "multilevel"))]
    #[test]
    fn hide_works_on_the_force_presets() {
        let input = typed();
        for preset in [
            Preset::Kosmeo,
            Preset::Classic,
            Preset::Multilevel,
            Preset::Stress,
            Preset::Springs,
        ] {
            for dimensions in [Dimensions::Two, Dimensions::Three] {
                let options = LayoutOptions {
                    steps_per_node: 20,
                    hide: Hide::Types {
                        node: Some(1),
                        edge: None,
                    },
                    dimensions,
                    ..LayoutOptions::preset(preset)
                };
                let result = crate::layout(&input, &options).unwrap();
                assert_eq!(result.layer.len(), 60, "{preset:?} {dimensions:?}");
                assert!(result.layer.contains(&-1), "{preset:?} {dimensions:?}");
            }
        }
    }

    #[cfg(all(feature = "energy", not(feature = "multilevel")))]
    #[test]
    fn without_classic_a_hidden_node_type_is_not_enabled() {
        let options = LayoutOptions {
            hide: Hide::Types {
                node: Some(1),
                edge: None,
            },
            ..LayoutOptions::preset(Preset::Kosmeo)
        };
        assert!(matches!(
            crate::create_layout(&typed(), &options).err(),
            Some(LayoutError::EngineNotEnabled {
                feature: "multilevel",
                ..
            })
        ));
    }

    #[test]
    fn hide_is_refused_where_it_makes_no_sense() {
        let input = typed();
        for preset in [
            Preset::Grouped,
            Preset::Radial,
            Preset::Focus,
            Preset::Tree,
            Preset::Balloon,
            Preset::Layered,
            Preset::Circle,
        ] {
            for dimensions in [Dimensions::Two, Dimensions::Three] {
                let options = LayoutOptions {
                    hide: Hide::Auto,
                    dimensions,
                    ..LayoutOptions::preset(preset)
                };
                let refused = crate::create_layout(&input, &options).err();
                let name = preset.name_in(dimensions);
                assert!(
                    matches!(refused, Some(LayoutError::Unsupported { option: "hide", layout }) if layout == name),
                    "{preset:?} {dimensions:?}: {refused:?}"
                );
            }
        }
    }

    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    #[test]
    fn in_3d_the_underlay_sits_one_band_behind() {
        let input = typed();
        let graph = Graph::new(&input);
        for preset in [
            Preset::Kosmeo,
            Preset::Stress,
            Preset::Classic,
            Preset::Multilevel,
            Preset::Springs,
        ] {
            let options = LayoutOptions {
                dimensions: Dimensions::Three,
                steps_per_node: 20,
                hide: Hide::Types {
                    node: Some(1),
                    edge: None,
                },
                ..LayoutOptions::preset(preset)
            };
            let result = crate::layout(&input, &options).unwrap();
            let p: Vec<[f32; 3]> = result.positions.as_chunks::<3>().0.to_vec();
            assert_eq!(p.len(), 60, "{preset:?}");
            let hidden = |v: usize| v.is_multiple_of(5);
            let far = (0..60)
                .filter(|&v| !hidden(v))
                .map(|v| p[v][2])
                .fold(f32::INFINITY, f32::min);
            let mut off_centre = 0;
            for v in (0..60).filter(|&v| hidden(v)) {
                assert_eq!(result.layer[v], -1, "{preset:?} {v}");
                assert_eq!(p[v][2], far - 2.0 * options.edge_length, "{preset:?} {v}");
                // x and y from the underlay, laid by classic on the front view
                let near: Vec<usize> = graph
                    .neighbours(v)
                    .iter()
                    .map(|&u| u as usize)
                    .filter(|&u| !hidden(u))
                    .collect();
                off_centre += usize::from((0..2).any(|axis| {
                    let centre = near.iter().map(|&u| f64::from(p[u][axis])).sum::<f64>()
                        / near.len() as f64;
                    (f64::from(p[v][axis]) - centre).abs() > 1e-3
                }));
            }
            assert!(off_centre > 0, "{preset:?}");
            assert_eq!(result.drawn_reason, FRESH, "{preset:?}");
            assert_eq!(result.measures.node_overlaps, 0, "{preset:?}");
        }
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn auto_in_3d_hides_the_type_2d_would() {
        let input = typed();
        let flat = crate::layout(&input, &classic(Hide::Auto)).unwrap();
        let options = LayoutOptions {
            dimensions: Dimensions::Three,
            ..classic(Hide::Auto)
        };
        let space = crate::layout(&input, &options).unwrap();
        assert_ne!(flat.hidden, []);
        assert_eq!(space.hidden, flat.hidden);
        assert_eq!(space.hide_candidates, flat.hide_candidates);
        assert_eq!(space.positions.len(), 180);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn an_open_view_in_3d_keeps_its_nodes_and_puts_the_hidden_ones_behind() {
        let input = typed();
        let space = |hide, previous| LayoutOptions {
            dimensions: Dimensions::Three,
            previous,
            ..classic(hide)
        };
        let cold = crate::layout(&input, &space(Hide::None, None))
            .unwrap()
            .positions;
        let types = Hide::Types {
            node: Some(1),
            edge: None,
        };
        let options = space(types.clone(), Some(cold.clone()));
        let result = crate::layout(&input, &options).unwrap();
        let (p, q) = (result.positions.as_chunks::<3>().0, cold.as_chunks::<3>().0);
        let hidden = |v: usize| v.is_multiple_of(5);
        for v in (0..60).filter(|&v| !hidden(v)) {
            assert_eq!(p[v], q[v], "node {v}");
        }
        let far = (0..60)
            .filter(|&v| !hidden(v))
            .map(|v| p[v][2])
            .fold(f32::INFINITY, f32::min);
        for v in (0..60).filter(|&v| hidden(v)) {
            assert_eq!(result.layer[v], -1);
            assert_eq!(p[v][2], far - 2.0 * options.edge_length, "node {v}");
            // A hidden node with a previous position stays at its x and y
            assert_eq!(p[v][..2], q[v][..2], "node {v}");
        }
        assert_eq!(result.drawn_reason, OPEN_VIEW);
        // A visible node without a previous position: at its neighbours' centre, at the back of the visible part
        let mut new = cold.clone();
        new[3..6].fill(f32::NAN);
        let placed = crate::layout(&input, &space(types.clone(), Some(new))).unwrap();
        assert!(placed.positions.iter().all(|x| x.is_finite()));
        let back = (0..60)
            .filter(|&v| !hidden(v) && v != 1)
            .map(|v| p[v][2])
            .fold(f32::INFINITY, f32::min);
        assert_eq!(placed.positions[5], back);
        // No visible node with a previous position: no part to stand behind, and still finite
        let mut only_hidden = cold.clone();
        for v in (0..60).filter(|&v| !hidden(v)) {
            only_hidden[3 * v..3 * v + 3].fill(f32::NAN);
        }
        let placed = crate::layout(&input, &space(types.clone(), Some(only_hidden))).unwrap();
        assert!(placed.positions.iter().all(|x| x.is_finite()));
        // Three coordinates a node, as the run is drawn
        assert_eq!(
            crate::create_layout(&input, &space(types, Some(vec![0.0; 120]))).err(),
            Some(LayoutError::LengthMismatch {
                what: "previous",
                per: "coordinate, three per node",
                expected: 180,
                got: 120,
            })
        );
    }

    /// Per hidden node of `typed()` with node type 1 hidden, its offset from its visible neighbours' centre.
    #[cfg(feature = "multilevel")]
    fn offsets(input: &GraphInput, p: &[Point]) -> Vec<[f64; 2]> {
        let graph = Graph::new(input);
        (0..60)
            .filter(|v| v % 5 == 0)
            .map(|v| {
                let near: Vec<usize> = graph
                    .neighbours(v)
                    .iter()
                    .map(|&u| u as usize)
                    .filter(|u| u % 5 != 0)
                    .collect();
                let count = near.len() as f64;
                let x = near.iter().map(|&u| p[u][0]).sum::<f64>() / count;
                let y = near.iter().map(|&u| p[u][1]).sum::<f64>() / count;
                [p[v][0] - x, p[v][1] - y]
            })
            .collect()
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn hidden_nodes_follow_a_drag() {
        let input = typed();
        let options = classic(Hide::Types {
            node: Some(1),
            edge: None,
        });
        let mut run = create(&input, &options).unwrap().0;
        settle(run.as_mut());
        let before = run.result().positions;
        // Node 4's neighbour 5 is hidden: drag 4 far off and let the relax settle
        run.drag(4, before[8] + 200.0, before[9] - 150.0).unwrap();
        settle(run.as_mut());
        run.release(4, true).unwrap();
        settle(run.as_mut());
        let after = run.result().positions;
        assert_ne!(after[8..10], before[8..10]);
        for (a, b) in offsets(&input, &points(&before))
            .iter()
            .zip(offsets(&input, &points(&after)))
        {
            assert!(
                (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3,
                "{a:?} {b:?}"
            );
        }
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_hidden_component_lands_near_the_visible_part() {
        // A visible ring of 20; hidden: a path of 4 and a pair on their own, and a hidden node with a hidden child
        // off ring node 0
        let mut edges: Vec<[u32; 2]> = (0..20).map(|v| [v, (v + 1) % 20]).collect();
        edges.extend([[20, 21], [21, 22], [22, 23], [24, 25], [0, 26], [26, 27]]);
        let input = GraphInput {
            node_type: Some((0..28).map(|v| u32::from(v >= 20)).collect()),
            ..GraphInput::new(28, edges)
        };
        let result = crate::layout(
            &input,
            &classic(Hide::Types {
                node: Some(1),
                edge: None,
            }),
        )
        .unwrap();
        let p = points(&result.positions);
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for q in &p[..20] {
            for k in 0..2 {
                low[k] = low[k].min(q[k]);
                high[k] = high[k].max(q[k]);
            }
        }
        let reach = 4.0 * f64::from(classic(Hide::None).edge_length);
        for (v, q) in p.iter().enumerate().skip(20) {
            for k in 0..2 {
                assert!(
                    q[k] >= low[k] - reach && q[k] <= high[k] + reach,
                    "node {v} at {q:?}, the ring within {low:?} {high:?}"
                );
            }
        }
    }

    #[cfg(feature = "multilevel")]
    /// The centre of `q`'s box and its larger side.
    fn spread(q: &[Point]) -> (Point, f64) {
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for r in q {
            for k in 0..2 {
                low[k] = low[k].min(r[k]);
                high[k] = high[k].max(r[k]);
            }
        }
        (
            [
                f64::midpoint(low[0], high[0]),
                f64::midpoint(low[1], high[1]),
            ],
            (high[0] - low[0]).max(high[1] - low[1]),
        )
    }

    #[cfg(feature = "multilevel")]
    /// A visible ring of `ring` nodes (type 0; one node without edges) and a hidden ring of `loose` (type 1; a pair
    /// when 2), joined to visible node 0 by one edge when `joined`.
    fn ring_and_loose(ring: u32, loose: u32, joined: bool) -> GraphInput {
        let mut edges: Vec<[u32; 2]> = if ring > 1 {
            (0..ring).map(|v| [v, (v + 1) % ring]).collect()
        } else {
            Vec::new()
        };
        let back = if loose == 2 { 1 } else { loose };
        edges.extend((0..back).map(|i| [ring + i, ring + (i + 1) % loose]));
        if joined {
            edges.push([0, ring]);
        }
        GraphInput {
            node_type: Some((0..ring + loose).map(|v| u32::from(v >= ring)).collect()),
            ..GraphInput::new(ring + loose, edges)
        }
    }

    #[cfg(feature = "multilevel")]
    fn hide_one() -> LayoutOptions {
        classic(Hide::Types {
            node: Some(1),
            edge: None,
        })
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_sheet_stays_centred_when_its_anchor_is_dragged() {
        let input = ring_and_loose(20, 8, true);
        let mut run = create(&input, &hide_one()).unwrap().0;
        settle(run.as_mut());
        let before = run.result().positions;
        run.drag(0, before[0] + 300.0, before[1]).unwrap();
        settle(run.as_mut());
        let p = points(&run.result().positions);
        let (ring, size) = spread(&p[..20]);
        let (sheet, _) = spread(&p[20..]);
        let off = kosmeo_core::math::hypot(sheet[0] - ring[0], sheet[1] - ring[1]);
        assert!(
            off < 0.25 * size,
            "the sheet {off} off the ring's centre, ring size {size}"
        );
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_sheet_follows_a_drag_made_before_done() {
        let input = ring_and_loose(20, 8, true);
        let mut run = create(&input, &hide_one()).unwrap().0;
        run.step(1);
        let before = run.positions().to_vec();
        run.drag(0, before[0] + 300.0, before[1]).unwrap();
        // The frame drawn now: the sheet centred on the ring as drawn, its dragged node at the pointer
        let p = points(run.positions());
        let (ring, _) = spread(&p[..20]);
        let (sheet, _) = spread(&p[20..]);
        let off = kosmeo_core::math::hypot(sheet[0] - ring[0], sheet[1] - ring[1]);
        assert!(off < 1e-3, "the sheet {off} off the ring's centre");
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_small_loose_part_keeps_its_own_size() {
        // A hidden pair joined only to each other, beside a visible ring of 60
        let input = ring_and_loose(60, 2, false);
        let p = points(&crate::layout(&input, &hide_one()).unwrap().positions);
        let gap = kosmeo_core::math::hypot(p[60][0] - p[61][0], p[60][1] - p[61][1]);
        assert!(
            gap < 3.0 * f64::from(hide_one().edge_length),
            "the pair {gap} apart"
        );
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_sheet_behind_a_single_visible_node_keeps_its_size() {
        let input = ring_and_loose(1, 8, true);
        let p = points(&crate::layout(&input, &hide_one()).unwrap().positions);
        let (_, size) = spread(&p[1..]);
        assert!(
            size > f64::from(hide_one().edge_length),
            "the hidden ring {size} across"
        );
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_sheet_shows_from_the_first_frame() {
        // Not piled on the node it hangs from while the visible part runs
        let run = create(&ring_and_loose(20, 8, true), &hide_one()).unwrap().0;
        let (_, size) = spread(&points(run.positions())[20..]);
        assert!(
            size > f64::from(hide_one().edge_length),
            "the hidden ring {size} across in the first frame"
        );
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_loose_hidden_part_is_laid_out_as_its_own_sheet_behind() {
        // A visible ring of 30; hidden: a binary tree of 31 that touches the ring at one node only (Large's Disease)
        let mut edges: Vec<[u32; 2]> = (0..30).map(|v| [v, (v + 1) % 30]).collect();
        edges.extend((1..31).map(|i| [30 + (i - 1) / 2, 30 + i]));
        edges.push([0, 30]);
        let input = GraphInput {
            node_type: Some((0..61).map(|v| u32::from(v >= 30)).collect()),
            ..GraphInput::new(61, edges)
        };
        let result = crate::layout(
            &input,
            &classic(Hide::Types {
                node: Some(1),
                edge: None,
            }),
        )
        .unwrap();
        let p = points(&result.positions);
        let (ring, ring_size) = spread(&p[..30]);
        let (sheet, sheet_size) = spread(&p[30..]);
        // Centred behind the ring and spread across it, not a ball hanging off node 0
        let off = kosmeo_core::math::hypot(sheet[0] - ring[0], sheet[1] - ring[1]);
        assert!(
            off < 0.25 * ring_size,
            "the sheet's centre {off} from the ring's, ring size {ring_size}"
        );
        assert!(
            sheet_size > 2.0 * f64::from(classic(Hide::None).edge_length)
                && sheet_size <= ring_size * 1.0001,
            "the sheet {sheet_size} across, the ring {ring_size}"
        );
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn frames_show_the_underlay_without_a_jump() {
        let options = classic(Hide::Types {
            node: Some(1),
            edge: None,
        });
        let mut run = create(&typed(), &options).unwrap().0;
        let mut last = run.positions().to_vec();
        while !run.step(1).done {
            last = run.positions().to_vec();
        }
        let result = run.result();
        assert_eq!(run.positions(), &result.positions[..]);
        assert_ne!(
            last, result.positions,
            "the underlay moved the hidden nodes at done"
        );
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn an_open_view_keeps_the_hidden_nodes_it_has() {
        let input = typed();
        let types = Hide::Types {
            node: Some(1),
            edge: None,
        };
        let first = crate::layout(&input, &classic(types.clone()))
            .unwrap()
            .positions;
        // Every other hidden node comes back without a position
        let mut previous = first.clone();
        for v in (0..60).filter(|v| v % 10 == 0) {
            previous[2 * v..2 * v + 2].fill(f32::NAN);
        }
        let options = LayoutOptions {
            previous: Some(previous),
            ..classic(types)
        };
        let result = crate::layout(&input, &options).unwrap();
        for v in (0..60).filter(|v| v % 5 == 0 && v % 10 != 0) {
            assert_eq!(
                result.positions[2 * v..2 * v + 2],
                first[2 * v..2 * v + 2],
                "node {v}"
            );
        }
        assert!(result.positions.iter().all(|x| x.is_finite()));
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn the_same_input_gives_the_same_bytes() {
        let input = typed();
        let bits = |hide| {
            let r = crate::layout(&input, &classic(hide)).unwrap();
            let bits: Vec<u32> = r.positions.iter().map(|x| x.to_bits()).collect();
            (bits, r.derived)
        };
        assert_eq!(bits(Hide::Auto), bits(Hide::Auto));
        let both = Hide::Types {
            node: Some(1),
            edge: Some(1),
        };
        assert_eq!(bits(both.clone()), bits(both));
    }

    #[test]
    fn bad_warm_options_are_refused_before_remapping() {
        let input = typed();
        let short = LayoutOptions {
            previous: Some(vec![0.0; 4]),
            ..classic(Hide::Auto)
        };
        assert!(matches!(
            crate::create_layout(&input, &short),
            Err(LayoutError::LengthMismatch {
                what: "previous",
                ..
            })
        ));
        let main = LayoutOptions {
            main_node: Some(60),
            ..classic(Hide::Auto)
        };
        assert!(matches!(
            crate::create_layout(&input, &main),
            Err(LayoutError::OptionOutOfRange {
                option: "main_node",
                ..
            })
        ));
    }

    #[cfg(all(feature = "multilevel", feature = "layered"))]
    #[test]
    fn the_runs_of_one_call_share_its_budget_and_report_their_sum() {
        let input = typed();
        // Auto: the visible part's own automatic budget
        let hidden = crate::layout(&input, &classic(Hide::Auto)).unwrap();
        let all = hidden.chosen.budget.unwrap();
        assert!(all.auto && !all.cut, "{all:?}");
        // A numeric budget is the call's: every run together passes it by at most one iteration (n^2 + n + m bounds
        // an iteration's force evaluations)
        let budget = 20_000;
        let options = LayoutOptions {
            budget: kosmeo_core::WorkBudget::Units(budget),
            ..classic(Hide::Auto)
        };
        let used = crate::layout(&input, &options)
            .unwrap()
            .chosen
            .budget
            .unwrap();
        let iteration = (60 * 60 + 60 + input.edges.len()) as u64;
        assert!(
            used.cut && !used.auto && used.units <= budget + iteration,
            "{used:?}"
        );
        // The layouts placed at create report none, and refuse a number
        let tree = LayoutOptions::preset(Preset::Tree);
        assert_eq!(crate::layout(&input, &tree).unwrap().chosen.budget, None);
        assert!(matches!(
            crate::create_layout(
                &input,
                &LayoutOptions {
                    budget: kosmeo_core::WorkBudget::Units(5),
                    ..tree
                }
            )
            .err(),
            Some(LayoutError::Unsupported {
                option: "budget",
                ..
            })
        ));
    }
}
