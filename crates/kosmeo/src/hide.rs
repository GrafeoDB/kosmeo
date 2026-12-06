//! The 2.5D mode around any engine (design section 8): the hidden type chosen or given, the visible part laid out by
//! the preset's own engine with `hide` off, and the hidden nodes placed at their visible neighbours' centre on layer
//! -1.
//!
//! - **Cold runs:** the whole graph is laid out first (and `auto` scores on it); the visible nodes then stay exactly
//!   where that layout put them and only the hidden ones are placed (Steven, 2026-12-01). When nothing eligible scores
//!   above 0 that layout is the result. Both runs go through `step`, so no call does more than
//!   one engine's step plus the scoring.
//! - **Given types, or a `previous`:** no scoring layout. With `previous`, `auto` scores on it, and the visible nodes
//!   stay exactly at `previous` whatever the engine; only the hidden ones are placed (Steven, 2026-12-01). A visible
//!   node without a previous position is placed as a hidden one is.
//! - **`place: "new"`:** as an open view, but the visible part runs as `classic` with `place: "new"` (its new nodes
//!   relax, its kept ones stay), every hidden node with a previous position stays exactly there, and only the new
//!   hidden nodes are placed, at done as the new visible ones are.
//! - **Edge types:** their edges leave the layout and their nodes stay visible; derived edges are for hidden nodes
//!   only, so an edge type derives none.
//! - **3D:** the whole graph is laid out in 3D (or, with a `previous` of three coordinates a node, kept there) and the
//!   visible nodes stay there; a hidden node goes to its visible neighbours' centre in x and y, one band (2 L) behind
//!   the visible part in z. `auto` picks the type 2.5D would, from a 2D layout of the whole graph first, or from the
//!   front view of `previous`; no relayout competes.

use kosmeo_core::geometry::Point;
use kosmeo_core::hide::{self, HIDDEN_OPACITY};
use kosmeo_core::warm::Warm;
use kosmeo_core::{
    BudgetUse, Dimensions, Engine, EngineKind, Graph, GraphInput, HiddenType, Hide, LayoutError,
    LayoutOptions, LayoutResult, MoveKind, Place, Preset, Progress, Result, Start, Step, Switch,
    WorkBudget,
};

/// A layout with a type on the hidden layer.
pub(crate) struct HideRun {
    /// The engine on the visible part; in a cold `auto`, first the scoring layout of the whole graph.
    inner: Box<dyn Engine>,
    /// A cold run: what to hide once the layout of the whole graph is done.
    scoring: Option<Pending>,
    graph: Graph,
    /// Per node of `inner`, its index in the whole graph.
    keep: Vec<usize>,
    hidden_node: Vec<bool>,
    previous: Option<Vec<Point>>,
    /// With `place: "new"`, the caller's previous positions (NaN for a new node): the hidden nodes that have one stay
    /// exactly there.
    held: Option<Vec<Point>>,
    hidden: Vec<HiddenType>,
    candidates: Vec<HiddenType>,
    derived: Vec<[u32; 3]>,
    positions: Vec<f32>,
    /// The visible edges, in the whole graph's numbering.
    shown: Vec<[u32; 2]>,
    /// Per node, its radius as drawn.
    radius: Vec<f64>,
    frame: Option<[f32; 2]>,
    /// A fresh run's contest between the visible nodes kept still and relayouts of the visible part.
    contest: Option<Box<Contest>>,
    /// What the result says about how the visible part was drawn.
    reason: &'static str,
    /// The share of the progress before this run, and this run's: the whole graph's layout takes the first half when
    /// a choice waits for it, the relayouts of the visible part share the second.
    base: f32,
    span: f32,
    /// The iterations of the runs before this one.
    earlier: u32,
    /// Whether the last step said done.
    finished: bool,
    /// The budget of the whole call in units, shared by its runs as candidates share it; `None` without a cap (the
    /// annealing schedule under `auto`, or a layout placed at create).
    total: Option<u64>,
    /// Whether the call's budget was `auto`.
    auto: bool,
    /// The work of the runs before this one, and whether this run's own is in it already (a relayout's winner
    /// brought back).
    earlier_work: Option<BudgetUse>,
    counted: bool,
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
}

/// The most nodes a fresh run tries a relayout of the visible part for (above, the visible nodes stay still): set
/// from measurement (experiment 52): the relayout never won on the lab graphs or the ladder, and above 1,000 nodes
/// it would double the time (9,001 clustered: 0.8 s to 2.0 s natively).
pub(crate) const RELAY_UP_TO: usize = 1_000;
/// How much shorter the relayout's median visible edge may be than the kept-still one's and still win: measured
/// (experiment 61), a folded relayout's median falls to about 0.2 of kept-still's (9,001 clustered: 35 px to 7 px),
/// while relayouts that only untangle keep 0.63 to 1.1 of it (karate 0.68, sparse 0.89, sample 1.1).
const SHORTER: f64 = 0.5;

/// A relayout of the visible part that competes with the nodes kept still.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Relayout {
    /// The visible part laid out cold by the engine (the relayout that halves crossings on small graphs).
    Cold,
    /// The visible part warm from the whole layout under the hide cap (`classic` only).
    Warm,
}

/// A fresh run's candidates: the best so far (first the visible nodes kept still), its score and kept-still's, and
/// the relayouts still to run.
struct Contest {
    input: GraphInput,
    options: LayoutOptions,
    drawn: Vec<f32>,
    chosen: Vec<HiddenType>,
    scored: Vec<HiddenType>,
    queue: Vec<Relayout>,
    best: Box<HideRun>,
    best_score: (u64, u64, u64, f64),
    kept_score: (u64, u64, u64, f64),
    /// Where the next relayout's share of the progress starts, and each one's share.
    next: f32,
    share: f32,
}

impl Contest {
    /// The next relayout that starts, if any, with an equal share of what is left of `total` after `spent`; none when
    /// nothing is left.
    fn next_run(&mut self, total: Option<u64>, spent: u64) -> Option<HideRun> {
        if let Some(total) = total {
            let left = total.saturating_sub(spent);
            if left == 0 {
                self.queue.clear();
            } else {
                let runs = self.queue.len().max(1) as u64;
                self.options.budget = WorkBudget::Units((left / runs).max(1));
            }
        }
        while let Some(kind) = self.queue.pop() {
            let options = match kind {
                Relayout::Cold => self.options.clone(),
                Relayout::Warm => LayoutOptions {
                    previous: Some(self.drawn.clone()),
                    move_kind: MoveKind::Hide,
                    ..self.options.clone()
                },
            };
            let p = Some(points_of(&self.drawn, 2));
            if let Ok(mut run) = visible(
                &self.input,
                &options,
                p,
                self.chosen.clone(),
                self.scored.clone(),
                false,
            ) {
                run.reason = match kind {
                    Relayout::Cold => RELAID_COLD,
                    Relayout::Warm => RELAID_WARM,
                };
                (run.base, run.span) = (self.next, self.share);
                self.next += self.share;
                return Some(run);
            }
        }
        None
    }
}

/// A cold run's choice, made once the whole graph is laid out.
struct Pending {
    input: GraphInput,
    options: LayoutOptions,
    /// `auto`: the candidates to score on that layout.
    kinds: Vec<HiddenType>,
    /// Types named by the caller: hidden whatever they score.
    given: Option<Vec<HiddenType>>,
    /// With `given`: the candidates scored before (`auto` in 3D, on the 2D layout).
    scored: Vec<HiddenType>,
    /// `auto` in 3D: this run is the 2D layout the choice is made on, and the 3D layout of the whole graph follows.
    space: Option<Box<HideRun>>,
    /// In 3D: what `drawnReason` says of the visible part.
    reason: &'static str,
}

/// The share of the progress the whole graph's layout takes when a choice waits for it.
const SCORING_SHARE: f32 = 0.5;

/// Candidate checks the comparison of a relayout with the kept-still part may spend on each one's crossings.
const COMPARE_CHECKS: u64 = 20_000_000;

/// Starts a layout with `options.hide` set (2D).
pub(crate) fn create(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>> {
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
    let held = previous.clone().filter(|_| new);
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
    let (preset, kind) = crate::route(options, n);
    let base = LayoutOptions {
        hide: Hide::None,
        preset,
        ..options.clone()
    };
    // The budget is the whole call's: a cold run's scoring layout and its relayouts share it as candidates do
    let total = match options.budget {
        WorkBudget::Units(units) => Some(units),
        WorkBudget::Auto => {
            (kind == EngineKind::Multilevel).then_some(kosmeo_core::options::AUTO_UNITS)
        }
    };
    let cold = previous.is_none()
        && match options.hide {
            Hide::Auto => !hide::candidates_within(
                input,
                f64::from(options.most_hidden_nodes),
                f64::from(options.most_hidden_edges),
            )
            .is_empty(),
            // No type hidden: no relayout follows
            Hide::Types { node, edge } => node.is_some() || edge.is_some(),
            Hide::None => false,
        };
    // `auto` in 3D lays the whole graph out twice: in 2D to choose, in 3D to draw
    let runs = 1 + if cold {
        relayouts(&base, n) + usize::from(space && options.hide == Hide::Auto)
    } else {
        0
    };
    let base = LayoutOptions {
        budget: total.map_or(base.budget, |units| {
            WorkBudget::Units((units / runs as u64).max(1))
        }),
        ..base
    };
    let run = match options.hide {
        Hide::Auto => {
            let kinds = hide::candidates_within(
                input,
                f64::from(options.most_hidden_nodes),
                f64::from(options.most_hidden_edges),
            );
            match previous {
                None if !kinds.is_empty() => {
                    // In 3D the choice is made on a 2D layout of the whole graph, as 2.5D makes it; where the preset
                    // refuses the graph in 2D, on the 3D layout's front view
                    let plane = LayoutOptions {
                        dimensions: Dimensions::Two,
                        // A start given in 3D, seen from the front: its x and y
                        start: match &base.start {
                            Start::Given(flat) => Start::Given(front_of(flat)),
                            other => other.clone(),
                        },
                        ..base.clone()
                    };
                    let first = space
                        .then(|| visible(input, &plane, None, Vec::new(), Vec::new(), false).ok())
                        .flatten();
                    let (mut run, space, reason) = match first {
                        Some(run) => (
                            run,
                            Some(Box::new(visible(
                                input,
                                &base,
                                None,
                                Vec::new(),
                                Vec::new(),
                                false,
                            )?)),
                            CHOSEN_IN_2D,
                        ),
                        None => (
                            visible(input, &base, None, Vec::new(), Vec::new(), false)?,
                            None,
                            CHOSEN_FRONT,
                        ),
                    };
                    run.span = SCORING_SHARE;
                    run.scoring = Some(Pending {
                        input: input.clone(),
                        options: base,
                        kinds,
                        given: None,
                        scored: Vec::new(),
                        space,
                        reason,
                    });
                    run
                }
                _ => {
                    let scored = match previous.as_deref() {
                        Some(p) => hide::score_within(input, p, &kinds, options.hide_score_budget),
                        None => kinds,
                    };
                    let chosen = hide::choose(&scored).into_iter().collect();
                    // An open view keeps its visible nodes still, whatever the engine (Steven, 2026-12-01)
                    let open = previous.is_some();
                    let mut run = visible(input, &base, previous, chosen, scored, open && !new)?;
                    if open {
                        run.reason = if new { PLACED_NEW } else { OPEN_VIEW };
                    }
                    run
                }
            }
        }
        Hide::Types { node, edge } => {
            let count = |t: u32| {
                let types = input.node_type.as_deref().unwrap_or_default();
                u32::try_from(types.iter().filter(|&&x| x == t).count()).unwrap_or(u32::MAX)
            };
            let kind = |node: bool, type_index: u32| HiddenType {
                node,
                type_index,
                score: 0.0,
                hidden_nodes: if node { count(type_index) } else { 0 },
                // Named by the caller: honoured whatever it hides
                eligible: true,
            };
            let mut given: Vec<HiddenType> = node
                .map(|t| kind(true, t))
                .into_iter()
                .chain(edge.map(|t| kind(false, t)))
                .collect();
            // Scored only on a layout the caller already has; a cold run lays the whole graph out first and keeps it
            match previous.as_deref() {
                Some(p) => {
                    // The score only reports: `place: "new"` skips it (score 0, as on a cold run), most of its time
                    if !new {
                        given = hide::score_within(input, p, &given, options.hide_score_budget);
                    }
                    // The node type first: at most one of each, so a sort is a swap
                    if given.first().is_some_and(|k| !k.node) {
                        given.reverse();
                    }
                    let mut run = visible(input, &base, previous, given, Vec::new(), !new)?;
                    run.reason = if new { PLACED_NEW } else { OPEN_VIEW };
                    run
                }
                None => {
                    let mut run = visible(input, &base, None, Vec::new(), Vec::new(), false)?;
                    run.span = SCORING_SHARE;
                    run.scoring = Some(Pending {
                        input: input.clone(),
                        options: base,
                        kinds: Vec::new(),
                        given: Some(given),
                        scored: Vec::new(),
                        space: None,
                        reason: KEPT,
                    });
                    run
                }
            }
        }
        Hide::None => visible(input, &base, previous, Vec::new(), Vec::new(), false)?,
    };
    let mut run = HideRun {
        total,
        auto: options.budget == WorkBudget::Auto,
        held,
        ..run
    };
    // The first frame too holds the hidden nodes that have a previous position
    if run.held.is_some() {
        run.positions = run.whole(run.inner.positions());
    }
    Ok(Box::new(run))
}

/// The relayouts of the visible part a fresh run tries after its scoring layout: wanted when asked or, by default, up
/// to [`RELAY_UP_TO`] nodes; cold, and for `classic` also warm from the whole layout.
fn relayouts(options: &LayoutOptions, n: usize) -> usize {
    // They compete on 2D crossings: none in 3D
    let wanted = options.dimensions == Dimensions::Two
        && match options.hide_relayout {
            Switch::Auto => n <= RELAY_UP_TO,
            Switch::On => true,
            Switch::Off => false,
        };
    match (wanted, options.preset) {
        (false, _) => 0,
        (true, Preset::Classic) => 2,
        (true, _) => 1,
    }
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

/// The layout of what `hidden` leaves visible: the subgraph with its nodes renumbered in index order and its edges'
/// types carried over, laid out by `options`' engine, or with `still` kept at `options.previous`. The caller says
/// which: `create` keeps a caller's `previous` still, the warm relayout lays out from its own.
fn visible(
    input: &GraphInput,
    options: &LayoutOptions,
    previous: Option<Vec<Point>>,
    hidden: Vec<HiddenType>,
    candidates: Vec<HiddenType>,
    still: bool,
) -> Result<HideRun> {
    let n = input.node_count as usize;
    let node = hidden.iter().find(|k| k.node).map(|k| k.type_index);
    let edge = hidden.iter().find(|k| !k.node).map(|k| k.type_index);
    let (hidden_node, hidden_edge) = hide::hides(input, node, edge);
    let keep: Vec<usize> = (0..n).filter(|&v| !hidden_node[v]).collect();
    let mut index = vec![None; n];
    for (i, &v) in keep.iter().enumerate() {
        index[v] = Some(u32::try_from(i).expect("node counts fit in u32"));
    }
    let edges: Vec<usize> = (0..input.edges.len())
        .filter(|&e| !hidden_edge[e])
        .collect();
    let part = GraphInput {
        node_count: u32::try_from(keep.len()).expect("node counts fit in u32"),
        edges: edges
            .iter()
            .map(|&e| input.edges[e].map(|v| index[v as usize].expect("a visible end")))
            .collect(),
        node_type: input.node_type.as_deref().map(|t| pick(t, &keep)),
        edge_type: input.edge_type.as_deref().map(|t| pick(t, &edges)),
        size: input.size.as_deref().map(|s| pick(s, &keep)),
        caption: input.caption.as_deref().map(|c| pick(c, &keep)),
        group: input.group.as_deref().map(|g| pick(g, &keep)),
        edge_weights: input.edge_weights.as_deref().map(|w| pick(w, &edges)),
    };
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
        crate::create_layout(&part, &part_options)
    };
    let inner = match laid {
        // An engine without a warm start: the visible nodes stay where they were
        Err(LayoutError::Unsupported {
            option: "previous", ..
        }) if part_options.previous.is_some() => {
            let still = part_options.previous.clone().unwrap_or_default();
            Box::new(Still::new(still, &part, &part_options)) as Box<dyn Engine>
        }
        other => other?,
    };
    let graph = Graph::new(input);
    let derived = hide::derived(
        input,
        &graph,
        &hidden_node,
        &hidden_edge,
        options.derived_cap,
    );
    let boxes = kosmeo_core::boxes::Boxes::new(input, &options.tuning);
    let mut run = HideRun {
        inner,
        scoring: None,
        graph,
        keep,
        hidden_node,
        previous,
        held: None,
        hidden,
        candidates,
        derived,
        positions: Vec::new(),
        shown: edges.iter().map(|&e| input.edges[e]).collect(),
        radius: boxes.radius.clone(),
        frame: options.frame,
        contest: None,
        reason: if still { KEPT } else { RELAID },
        base: 0.0,
        span: 1.0,
        earlier: 0,
        finished: false,
        total: None,
        auto: true,
        earlier_work: None,
        counted: false,
        stopped: None,
        dims,
        length: f64::from(options.edge_length),
        pointer: Vec::new(),
        queued: Some(Vec::new()),
        part,
        part_options,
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
const RELAID: &str = "hide: relaid out";
const RELAID_COLD: &str = "hide: relaid out (cold)";
const RELAID_WARM: &str = "hide: relaid out (warm from the whole layout)";
const KEPT: &str = "hide: kept still";
const OPEN_VIEW: &str = "hide: kept still (an open view)";
/// `place: "new"`: no relayout contest runs, so `chosen.hide_relayout` is `None` there.
pub(crate) const PLACED_NEW: &str = "hide: new nodes placed, the others kept (place: new)";
const NOT_BETTER: &str = "hide: kept still (no relayout crossed less without drawing worse)";
const TOO_BIG: &str = "hide: kept still (no relayout above 1,000 nodes)";
const NOT_ASKED: &str = "hide: kept still (hideRelayout off)";
/// `auto` in 3D: where the type was chosen.
const CHOSEN_IN_2D: &str = "hide: type chosen from a 2D layout, kept still";
const CHOSEN_FRONT: &str = "hide: type chosen from the front view, kept still";

impl HideRun {
    /// The visible part as drawn, for comparing a relayout with the nodes kept still: visible crossings, overlaps,
    /// nodes on edges (fitted to the frame when there is one, else in layout units) and the median visible edge at
    /// that scale.
    fn drawn(&self) -> (u64, u64, u64, f64) {
        let p = points_of(&self.whole(&self.inner.result().positions), 2);
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for (q, _) in p.iter().zip(&self.hidden_node).filter(|(_, h)| !**h) {
            for k in 0..2 {
                low[k] = low[k].min(q[k]);
                high[k] = high[k].max(q[k]);
            }
        }
        let scale = self.frame.map_or(1.0, |[w, h]| {
            (f64::from(w) / (high[0] - low[0]).max(1e-9))
                .min(f64::from(h) / (high[1] - low[1]).max(1e-9))
        });
        let drawn: Vec<Point> = p.iter().map(|q| [q[0] * scale, q[1] * scale]).collect();
        let radius: Vec<f64> = self
            .radius
            .iter()
            .zip(&self.hidden_node)
            .map(|(&r, &h)| if h { 0.0 } else { r })
            .collect();
        let (overlaps, hits) = kosmeo_core::measure::drawn_overlaps(&drawn, &radius, &self.shown);
        let crossed = kosmeo_core::measure::crossings(
            &drawn,
            &self.shown,
            &mut kosmeo_core::budget::Budget::new(COMPARE_CHECKS),
        )
        .map_or(u64::MAX, u64::from);
        let mut lengths: Vec<f64> = self
            .shown
            .iter()
            .map(|&[a, b]| {
                let (a, b) = (a as usize, b as usize);
                kosmeo_core::math::hypot(drawn[a][0] - drawn[b][0], drawn[a][1] - drawn[b][1])
            })
            .collect();
        lengths.sort_by(f64::total_cmp);
        let median = lengths.get(lengths.len() / 2).copied().unwrap_or(0.0);
        (crossed, u64::from(overlaps), u64::from(hits), median)
    }

    /// `next`, installed after this run: it carries the iterations so far and starts its progress where this run's
    /// share ends at the latest.
    fn follow(&self, mut next: HideRun) -> HideRun {
        next.earlier = self
            .earlier
            .saturating_add(self.inner.progress().iterations);
        next.earlier_work = self.budget();
        next.counted = false;
        next.total = self.total;
        next.auto = self.auto;
        next.pointer.clone_from(&self.pointer);
        next.queued.clone_from(&self.queued);
        next.base = next.base.max(self.base + self.span);
        next.span = next.span.min(1.0 - next.base);
        next
    }

    /// The units every run so far has spent.
    fn spent(&self) -> u64 {
        self.budget().map_or(0, |used| used.units)
    }

    /// Every node's position from the visible part's `part`: visible nodes as laid out, hidden ones placed (in 3D
    /// one band, 2 L, behind the visible part).
    fn whole(&self, part: &[f32]) -> Vec<f32> {
        let mut p = vec![[0.0; 2]; self.hidden_node.len()];
        let mut depth = vec![0.0_f32; p.len()];
        for (q, &v) in part.chunks_exact(self.dims).zip(&self.keep) {
            p[v] = [f64::from(q[0]), f64::from(q[1])];
            depth[v] = q.get(2).copied().unwrap_or(0.0);
        }
        // `place: "new"`: hidden nodes with a previous position stay exactly there
        let held = |v: usize| {
            self.held
                .as_ref()
                .map(|q| q[v])
                .filter(|q| q.iter().all(|x| x.is_finite()))
        };
        for v in (0..p.len()).filter(|&v| self.hidden_node[v]) {
            if let Some(q) = held(v) {
                p[v] = q;
            }
        }
        // Hidden nodes, and visible ones kept still without a previous position, take their neighbours' centre
        let unplaced: Vec<bool> = (0..p.len())
            .map(|v| {
                (self.hidden_node[v] && held(v).is_none()) || p[v].iter().any(|x| !x.is_finite())
            })
            .collect();
        hide::place(&mut p, &self.graph, &unplaced, self.previous.as_deref());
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
                self.earlier = self.progress().iterations;
                self.earlier_work = self.budget();
                self.counted = false;
                self.inner = relax;
                call(self.inner.as_mut())
            }
            other => other,
        }
    }
}

impl Engine for HideRun {
    fn step(&mut self, n: u32) -> Step {
        let mut step = self.inner.step(n);
        if step.done
            && let Some(pending) = self.scoring.take()
        {
            // The whole graph as drawn (fitted to the frame when there is one). The visible nodes stay exactly there
            // and only the hidden ones are placed (Steven, 2026-12-01): a relaid visible part, cold or warm, folded
            // band-like graphs into strips (9,001 clustered: median drawn edge 35 px to 7 px) while this keeps the
            // plain layout's overlaps, nodes on edges and edge lengths
            let drawn = self.inner.result().positions;
            let p = points_of(&drawn, self.dims);
            let (chosen, scored) = match pending.given {
                Some(given) => (given, pending.scored),
                None => {
                    let scored = hide::score_within(
                        &pending.input,
                        &p,
                        &pending.kinds,
                        pending.options.hide_score_budget,
                    );
                    (hide::choose(&scored).into_iter().collect(), scored)
                }
            };
            // `auto` in 3D, chosen on the 2D layout: the 3D layout of the whole graph follows, with the choice given
            if let Some(mut space) = pending.space {
                if !chosen.is_empty() {
                    space.span = SCORING_SHARE;
                    space.scoring = Some(Pending {
                        given: Some(chosen),
                        scored: scored.clone(),
                        space: None,
                        ..pending
                    });
                }
                space.candidates = scored;
                *self = self.follow(*space);
                step.done = false;
                self.positions = self.shown(self.inner.positions());
                step.fraction = self.progress().fraction;
                return step;
            }
            let still = LayoutOptions {
                previous: Some(drawn.clone()),
                ..pending.options.clone()
            };
            if chosen.is_empty() {
                self.candidates = scored;
            } else {
                match visible(
                    &pending.input,
                    &still,
                    Some(p),
                    chosen.clone(),
                    scored.clone(),
                    true,
                ) {
                    Err(_) => self.candidates = scored,
                    Ok(mut kept) => {
                        // Relayouts of the visible part compete with it when asked or, by default, on graphs small
                        // enough to afford them: cold first, then warm from the whole layout (`classic` only)
                        let n = pending.input.node_count as usize;
                        let wanted = relayouts(&pending.options, n) > 0;
                        let mut queue = Vec::new();
                        if wanted {
                            if pending.options.preset == Preset::Classic {
                                queue.push(Relayout::Warm);
                            }
                            queue.push(Relayout::Cold);
                        }
                        kept.reason = match pending.options.hide_relayout {
                            _ if self.dims == 3 => pending.reason,
                            kosmeo_core::Switch::Off => NOT_ASKED,
                            _ if wanted => NOT_BETTER,
                            _ => TOO_BIG,
                        };
                        if queue.is_empty() {
                            *self = self.follow(kept);
                            step.done = false;
                            self.positions = self.shown(self.inner.positions());
                            step.fraction = self.progress().fraction;
                            return step;
                        }
                        // Scored only when a relayout will compete: it counts crossings and overlaps
                        let score = kept.drawn();
                        let share = (1.0 - SCORING_SHARE) / queue.len() as f32;
                        let mut contest = Contest {
                            input: pending.input,
                            options: pending.options,
                            drawn,
                            chosen,
                            scored,
                            queue,
                            best: Box::new(kept),
                            best_score: score,
                            kept_score: score,
                            next: SCORING_SHARE,
                            share,
                        };
                        match contest.next_run(self.total, self.spent()) {
                            Some(run) => {
                                let mut run = self.follow(run);
                                run.contest = Some(Box::new(contest));
                                *self = run;
                            }
                            None => *self = self.follow(*contest.best),
                        }
                        step.done = false;
                    }
                }
            }
        }
        // A relayout done: it becomes the best when it crosses less than the best so far and draws no worse than the
        // visible nodes kept still (no more overlaps, no more nodes on edges, a median visible edge at least half as
        // long)
        if step.done
            && let Some(mut contest) = self.contest.take()
        {
            let score = self.drawn();
            let better = score.0 < contest.best_score.0
                && score.1 <= contest.kept_score.1
                && score.2 <= contest.kept_score.2
                && score.3 >= SHORTER * contest.kept_score.3;
            match (better, contest.next_run(self.total, self.spent())) {
                (true, Some(run)) => {
                    let run = self.follow(run);
                    let winner = std::mem::replace(self, run);
                    contest.best = Box::new(winner);
                    contest.best_score = score;
                    self.contest = Some(contest);
                    step.done = false;
                }
                (true, None) => {}
                (false, Some(run)) => {
                    *self = self.follow(run);
                    self.contest = Some(contest);
                    step.done = false;
                }
                (false, None) => {
                    // The winner ran before: its work is counted already
                    *self = self.follow(*contest.best);
                    self.counted = true;
                }
            }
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
        self.positions = self.shown(self.inner.positions());
        self.finished = step.done;
        step.fraction = self.progress().fraction;
        step
    }

    fn progress(&self) -> Progress {
        let inner = self.inner.progress();
        Progress {
            // Below 1 until a step says done (a run that has finished may still have a choice or a relayout to make),
            // and 1 from then, while a drag reopens the relax too
            fraction: if self.finished || self.queued.is_none() {
                1.0
            } else {
                (self.base + self.span * inner.fraction).min(0.999_999)
            },
            // A winner brought back ran before: its iterations are in `earlier` already
            iterations: if self.counted {
                self.earlier
            } else {
                self.earlier.saturating_add(inner.iterations)
            },
            // The relayouts that follow depend on what the first run scores
            expected_iterations: None,
            ..inner
        }
    }

    fn positions(&self) -> &[f32] {
        &self.positions
    }

    /// Ends on the layout the run has: the scoring run finished and its choice made, or a relayout contest ended on
    /// the best so far; no further relayout starts.
    fn finish(&mut self) {
        if self.finished {
            return;
        }
        let fraction = self.progress().fraction;
        // Nothing left to cut: an inner run placed at create, with no choice or relayout to come
        let complete = self.scoring.is_none()
            && self.contest.is_none()
            && self.inner.progress().fraction >= 1.0;
        loop {
            if let Some(contest) = self.contest.take() {
                // The best ran before: its work is counted already
                *self = self.follow(*contest.best);
                self.counted = true;
            }
            self.inner.finish();
            if self.step(0).done && self.contest.is_none() {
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
        // A hidden node placed with `place: "new"` is no longer held there
        if let Some(q) = self.held.as_mut() {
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

    /// Every run's work summed: the scoring layout, the relayouts and the one kept.
    fn budget(&self) -> Option<BudgetUse> {
        let own = if self.counted {
            None
        } else {
            self.inner.budget()
        };
        let sum = match (self.earlier_work, own) {
            (Some(before), Some(own)) => Some(before.and(own)),
            (before, own) => before.or(own),
        };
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
                hide_relayout: (!self.hidden.is_empty()
                    && self.reason != PLACED_NEW
                    && self.dims == 2)
                    .then_some(self.reason.starts_with(RELAID)),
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

    #[cfg(feature = "multilevel")]
    fn split(kind: HiddenType) -> (Option<u32>, Option<u32>) {
        if kind.node {
            (Some(kind.type_index), None)
        } else {
            (None, Some(kind.type_index))
        }
    }

    /// The input without what `node` and `edge` hide, built independently of the wrapper, and per kept node its
    /// index in `input`.
    #[cfg(feature = "multilevel")]
    fn part(input: &GraphInput, node: Option<u32>, edge: Option<u32>) -> (GraphInput, Vec<usize>) {
        let (nodes, edges) = hide::hides(input, node, edge);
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
    fn a_queued_release_that_changes_nothing_ends_the_run_on_time() {
        let options = LayoutOptions {
            hide_relayout: Switch::Off,
            ..classic(Hide::Types {
                node: Some(1),
                edge: None,
            })
        };
        let steps = |release: bool| {
            let mut run = create(&typed(), &options).unwrap();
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
            let mut run = create(&input, &placed).unwrap();
            if release {
                run.release(7, true).unwrap();
            }
            while !run.step(7).done {}
            run.result().positions
        };
        assert_ne!(finished(true)[14..16], finished(false)[14..16]);
        // A hidden placed node is held at its previous position until released, then placed as any hidden node is
        let mut run = create(&input, &placed).unwrap();
        run.release(5, true).unwrap();
        while !run.step(7).done {}
        let free = run.result().positions;
        assert_ne!(free[10..12], finished(false)[10..12]);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_queued_drag_reopens_at_done_as_a_drag_after_done_does() {
        let input = typed();
        // No relayout: the visible part is kept still, so the drag turns it into a classic run
        let options = LayoutOptions {
            hide_relayout: Switch::Off,
            ..classic(Hide::Types {
                node: Some(1),
                edge: None,
            })
        };
        let plain = crate::layout(&input, &options).unwrap().positions;
        let at = [plain[14] + 40.0, plain[15] - 25.0];
        // Before done the node is drawn at the pointer in every frame, and the forces don't see it
        let mut queued = create(&input, &options).unwrap();
        queued.drag(7, at[0], at[1]).unwrap();
        assert_eq!(queued.positions()[14..16], at);
        let mut frames = 0;
        while !queued.step(7).done {
            assert_eq!(queued.positions()[14..16], at);
            frames += 1;
        }
        assert!(frames > 1);
        // After done the drag reopens the relax: not done, at fraction 1, until it settles
        let mut after = create(&input, &options).unwrap();
        settle(after.as_mut());
        after.drag(7, at[0], at[1]).unwrap();
        assert_eq!(after.progress().fraction, 1.0);
        assert!(!after.step(1).done);
        assert_eq!(after.progress().fraction, 1.0);
        settle(after.as_mut());
        let (queued, after) = (queued.result(), after.result());
        assert_eq!(queued.drawn_reason, NOT_ASKED);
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
        let mut run = create(&input, &options).unwrap();
        run.drag(5, at[0], at[1]).unwrap();
        settle(run.as_mut());
        let held = run.result().positions;
        assert_eq!(held[10..12], at);
        for v in (0..60).filter(|&v| v != 5) {
            assert_eq!(held[2 * v..2 * v + 2], plain[2 * v..2 * v + 2], "node {v}");
        }
        // Released and unpinned, it goes back to its neighbours' centre at once: no forces move it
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
        let mut run = create(&input, &options).unwrap();
        run.finish();
        assert_eq!(run.result().chosen.stopped, None);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_node_type_is_laid_out_apart_and_placed_back() {
        let input = typed();
        let types = Hide::Types {
            node: Some(1),
            edge: None,
        };
        let result = crate::layout(&input, &classic(types)).unwrap();
        // The visible nodes stay exactly where the whole graph's layout put them, unless a relayout won
        let whole = crate::layout(&input, &classic(Hide::None)).unwrap();
        for v in (0..60).filter(|v| v % 5 != 0 && !result.drawn_reason.starts_with(RELAID)) {
            assert_eq!(
                result.positions[2 * v..2 * v + 2],
                whole.positions[2 * v..2 * v + 2],
                "node {v}"
            );
        }
        // Each hidden node at the centre of its visible neighbours, on layer -1 at opacity 0.25
        let p = points(&result.positions);
        let graph = Graph::new(&input);
        for v in (0..60).filter(|v| v % 5 == 0) {
            let near: Vec<usize> = graph.neighbours(v).iter().map(|&u| u as usize).collect();
            let count = near.len() as f64;
            let x = near.iter().map(|&u| p[u][0]).sum::<f64>() / count;
            let y = near.iter().map(|&u| p[u][1]).sum::<f64>() / count;
            assert!(
                (p[v][0] - x).abs() < 1e-3 && (p[v][1] - y).abs() < 1e-3,
                "node {v}"
            );
            assert_eq!((result.layer[v], result.opacity[v]), (-1, 0.25));
        }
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
        let whole = crate::layout(&input, &classic(Hide::None)).unwrap();
        if !result.drawn_reason.starts_with(RELAID) {
            assert_eq!(result.positions, whole.positions);
        }
        // Kept still with the relayouts off
        let still = crate::layout(
            &input,
            &LayoutOptions {
                hide_relayout: kosmeo_core::Switch::Off,
                ..classic(types)
            },
        )
        .unwrap();
        assert_eq!(still.positions, whole.positions);
        assert_eq!(still.chosen.hide_relayout, Some(false));
        assert!(result.layer.iter().all(|&l| l == 0));
        assert!(result.opacity.iter().all(|&o| o == 1.0));
        assert_eq!(result.derived, Vec::<[u32; 3]>::new());
        assert_eq!(result.hidden.len(), 1);
        assert!(!result.hidden[0].node);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn cold_auto_scores_on_the_whole_layout_and_keeps_the_visible_nodes_there() {
        let input = typed();
        let whole = crate::layout(&input, &classic(Hide::None)).unwrap();
        let mut run = crate::create_layout(&input, &classic(Hide::Auto)).unwrap();
        // The scoring layout has its share of the call's budget: the same layout, on that share's plan
        let runs = 1 + relayouts(&classic(Hide::Auto), input.node_count as usize) as u64;
        let share = LayoutOptions {
            budget: WorkBudget::Units(kosmeo_core::options::AUTO_UNITS / runs),
            ..classic(Hide::None)
        };
        let mut whole_run = crate::create_layout(&input, &share).unwrap();
        // While the scoring layout runs, every step shows the whole graph, in the first half of the progress
        let (step, whole_step) = (run.step(5), whole_run.step(5));
        assert_eq!(
            (step.energy, step.done, step.fraction),
            (
                whole_step.energy,
                whole_step.done,
                whole_step.fraction / 2.0
            )
        );
        assert_eq!(run.positions(), whole_run.positions());
        while !run.step(1000).done {}
        let result = run.result();
        let scored = hide::score(&input, &points(&whole.positions), &hide::candidates(&input));
        assert_eq!(result.hide_candidates, scored);
        let chosen = hide::choose(&scored).expect("the chords cross");
        assert_eq!(result.hidden, [chosen]);
        let (node, edge) = split(chosen);
        let (_, keep) = part(&input, node, edge);
        for &v in keep
            .iter()
            .filter(|_| !result.drawn_reason.starts_with(RELAID))
        {
            assert_eq!(
                result.positions[2 * v..2 * v + 2],
                whole.positions[2 * v..2 * v + 2],
                "node {v}"
            );
        }
        assert!(result.measures.crossings < whole.measures.crossings);
        assert_eq!(run.positions().len(), 120);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn auto_without_crossings_keeps_the_plain_layout() {
        // A path crosses nothing: every score is 0
        let input = GraphInput {
            node_type: Some(vec![0, 1, 0, 1, 2]),
            ..GraphInput::new(5, vec![[0, 1], [1, 2], [2, 3], [3, 4]])
        };
        let plain = crate::layout(&input, &classic(Hide::None)).unwrap();
        let result = crate::layout(&input, &classic(Hide::Auto)).unwrap();
        assert_eq!(result.positions, plain.positions);
        assert_eq!(result.hidden, []);
        assert_eq!(result.hide_candidates.len(), 3);
        assert!(result.layer.iter().all(|&l| l == 0));
        // Without types there is nothing to score and no scoring layout
        let bare = GraphInput::new(5, input.edges.clone());
        let result = crate::layout(&bare, &classic(Hide::Auto)).unwrap();
        assert_eq!(result.hide_candidates, []);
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
        assert_eq!(result.chosen.hide_relayout, None, "no relayout contest ran");
        assert_eq!(result.chosen.place, "new");
        assert_eq!(result.hidden.len(), 1);
        assert_eq!(result.hidden[0].score, 0.0, "given types are not scored");
        assert!(
            result.hide_candidates.is_empty(),
            "given types are not scored against others"
        );
        let types = grown.node_type.as_deref().unwrap();
        assert!((0..70).all(|v| result.layer[v] == -i8::from(types[v] == 1)));
        // `auto` re-scores on previous, and still keeps every placed node
        let auto = LayoutOptions {
            hide: Hide::Auto,
            ..options
        };
        let result = crate::layout(&grown, &auto).unwrap();
        assert_eq!(bits(&result.positions[..120]), kept);
        assert!(!result.hide_candidates.is_empty(), "auto scores the types");
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn an_open_view_scores_on_previous_and_keeps_the_visible_nodes_still() {
        let input = typed();
        let before = crate::layout(&input, &classic(Hide::None)).unwrap();
        let options = LayoutOptions {
            previous: Some(before.positions.clone()),
            ..classic(Hide::Auto)
        };
        let result = crate::layout(&input, &options).unwrap();
        let scored = hide::score(
            &input,
            &points(&before.positions),
            &hide::candidates(&input),
        );
        assert_eq!(result.hide_candidates, scored);
        let chosen = hide::choose(&scored).unwrap();
        let (node, edge) = split(chosen);
        let (_, keep) = part(&input, node, edge);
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
    fn an_open_view_without_positions_for_its_hidden_nodes_still_scores_them() {
        // Node type 1 hidden, its nodes sent back without positions (NaN): auto still scores the whole graph and
        // finds the type worth hiding again, as it does with their placed positions
        let input = typed();
        let first = crate::layout(
            &input,
            &classic(Hide::Types {
                node: Some(1),
                edge: None,
            }),
        )
        .unwrap();
        let mut previous = first.positions.clone();
        for v in (0..60).filter(|v| v % 5 == 0) {
            previous[2 * v] = f32::NAN;
            previous[2 * v + 1] = f32::NAN;
        }
        let open = |previous: Vec<f32>| {
            crate::layout(
                &input,
                &LayoutOptions {
                    previous: Some(previous),
                    ..classic(Hide::Auto)
                },
            )
            .unwrap()
        };
        let (blank, placed) = (open(previous), open(first.positions.clone()));
        assert!(blank.hidden.first().is_some_and(|h| h.score > 0.0));
        assert_eq!(blank.hidden, placed.hidden);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_fresh_run_keeps_a_relayout_only_when_it_is_better() {
        let input = typed();
        let whole = crate::layout(&input, &classic(Hide::None)).unwrap();
        let result = crate::layout(&input, &classic(Hide::Auto)).unwrap();
        let chosen = result.hidden[0];
        let (node, edge) = split(chosen);
        let (_, keep) = part(&input, node, edge);
        let still = keep
            .iter()
            .all(|&v| result.positions[2 * v..2 * v + 2] == whole.positions[2 * v..2 * v + 2]);
        // Either the visible nodes stayed and the result says why, or the relayout won and says so
        if result.drawn_reason.starts_with(RELAID) {
            assert!(!still);
            assert_eq!(result.chosen.hide_relayout, Some(true));
        } else {
            assert!(still, "{}", result.drawn_reason);
            assert_eq!(result.drawn_reason, NOT_BETTER);
        }
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn hiding_no_type_keeps_the_whole_budget() {
        // No type hidden means no relayout follows, so the one run spends the call's budget as without hide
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

    #[cfg(feature = "multilevel")]
    #[test]
    fn a_winner_brought_back_counts_its_iterations_once() {
        // On `typed()` the cold relayout wins and the warm one after it loses, so the cold one is brought back
        let mut run = crate::create_layout(&typed(), &classic(Hide::Auto)).unwrap();
        let mut last = run.progress().iterations;
        loop {
            let done = run.step(1).done;
            let iterations = run.progress().iterations;
            assert!(iterations <= last + 1, "{last} to {iterations}");
            last = iterations;
            if done {
                break;
            }
        }
        assert_eq!(run.result().drawn_reason, RELAID_COLD);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn warm_given_types_are_scored_on_previous() {
        let input = typed();
        let before = crate::layout(&input, &classic(Hide::None)).unwrap();
        let both = Hide::Types {
            node: Some(1),
            edge: Some(1),
        };
        let options = LayoutOptions {
            previous: Some(before.positions.clone()),
            ..classic(both)
        };
        let result = crate::layout(&input, &options).unwrap();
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
        let scored = hide::score(&input, &points(&before.positions), &given);
        let score_of = |node: bool| scored.iter().find(|k| k.node == node).unwrap().score;
        assert_eq!(result.hidden.len(), 2);
        assert!(result.hidden[0].node && !result.hidden[1].node);
        assert_eq!(result.hidden[0].score, score_of(true));
        assert_eq!(result.hidden[1].score, score_of(false));
        assert_eq!(result.hide_candidates, []);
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
        for preset in [Preset::Multilevel, Preset::Kosmeo, Preset::Tree] {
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

    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    #[test]
    fn every_engine_takes_hide_in_2d() {
        let input = typed();
        for preset in [
            Preset::Kosmeo,
            Preset::Stress,
            Preset::Multilevel,
            Preset::Tree,
        ] {
            let options = LayoutOptions {
                steps_per_node: 20,
                hide: Hide::Auto,
                ..LayoutOptions::preset(preset)
            };
            let result = crate::layout(&input, &options).unwrap();
            assert_eq!(result.positions.len(), 120, "{preset:?}");
            assert_eq!(result.layer.len(), 60, "{preset:?}");
        }
    }

    #[cfg(all(feature = "energy", feature = "multilevel", feature = "layered"))]
    #[test]
    fn in_3d_the_hidden_nodes_sit_one_band_behind_their_visible_neighbours() {
        let input = typed();
        let graph = Graph::new(&input);
        for preset in [
            Preset::Kosmeo,
            Preset::Stress,
            Preset::Classic,
            Preset::Tree,
            Preset::Focus,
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
            for v in (0..60).filter(|&v| hidden(v)) {
                assert_eq!(result.layer[v], -1, "{preset:?} {v}");
                assert_eq!(p[v][2], far - 2.0 * options.edge_length, "{preset:?} {v}");
                let near: Vec<usize> = graph
                    .neighbours(v)
                    .iter()
                    .map(|&u| u as usize)
                    .filter(|&u| !hidden(u))
                    .collect();
                for axis in 0..2 {
                    let centre = near.iter().map(|&u| f64::from(p[u][axis])).sum::<f64>()
                        / near.len() as f64;
                    assert!(
                        (f64::from(p[v][axis]) - centre).abs() < 1e-3,
                        "{preset:?} {v}"
                    );
                }
            }
            assert_eq!(result.drawn_reason, KEPT, "{preset:?}");
            assert_eq!(result.chosen.hide_relayout, None, "{preset:?}");
            assert_eq!(result.measures.node_overlaps, 0, "{preset:?}");
        }
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn auto_in_3d_picks_the_type_2_5d_would() {
        let input = typed();
        let flat = crate::layout(&input, &classic(Hide::Auto)).unwrap();
        let options = LayoutOptions {
            dimensions: Dimensions::Three,
            ..classic(Hide::Auto)
        };
        let mut run = crate::create_layout(&input, &options).unwrap();
        let mut last = 0.0;
        while !run.step(50).done {
            let fraction = run.progress().fraction;
            assert!(fraction >= last, "progress only grows");
            last = fraction;
        }
        let space = run.result();
        assert_ne!(flat.hidden.len(), 0);
        assert_eq!(space.hidden.len(), flat.hidden.len());
        for (a, b) in space.hidden.iter().zip(&flat.hidden) {
            assert_eq!((a.node, a.type_index), (b.node, b.type_index));
        }
        assert_eq!(space.drawn_reason, CHOSEN_IN_2D);
        assert_eq!(space.positions.len(), 180);
        // A start given in 3D: the choice is still made in 2D, from its x and y
        let given = crate::layout(
            &input,
            &LayoutOptions {
                start: Start::Given(space.positions.clone()),
                ..options.clone()
            },
        )
        .unwrap();
        assert_eq!(given.drawn_reason, CHOSEN_IN_2D);
        // An open view scores on its front view, as a 2D open view at those x and y does
        let open = crate::layout(
            &input,
            &LayoutOptions {
                previous: Some(space.positions.clone()),
                ..options
            },
        )
        .unwrap();
        let front: Vec<f32> = space
            .positions
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|q| [q[0], q[1]])
            .collect();
        let plane = crate::layout(
            &input,
            &LayoutOptions {
                previous: Some(front),
                ..classic(Hide::Auto)
            },
        )
        .unwrap();
        assert_eq!(open.hidden, plane.hidden);
        assert_eq!(open.hide_candidates, plane.hide_candidates);
        assert_eq!(open.drawn_reason, OPEN_VIEW);
    }

    #[cfg(feature = "multilevel")]
    #[test]
    fn an_open_view_in_3d_keeps_its_visible_nodes_and_puts_the_hidden_ones_behind() {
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
        let options = space(types, Some(cold.clone()));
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
        let graph = Graph::new(&input);
        for v in (0..60).filter(|&v| hidden(v)) {
            assert_eq!(result.layer[v], -1);
            assert_eq!(p[v][2], far - 2.0 * options.edge_length, "node {v}");
            let near: Vec<usize> = graph
                .neighbours(v)
                .iter()
                .map(|&u| u as usize)
                .filter(|&u| !hidden(u))
                .collect();
            for axis in 0..2 {
                let centre =
                    near.iter().map(|&u| f64::from(p[u][axis])).sum::<f64>() / near.len() as f64;
                assert!((f64::from(p[v][axis]) - centre).abs() < 1e-3, "node {v}");
            }
        }
        assert_eq!(result.drawn_reason, OPEN_VIEW);
        assert_eq!(result.chosen.hide_relayout, None);
        // A visible node without a previous position: at its neighbours' centre, at the back of the visible part
        let mut new = cold.clone();
        new[3..6].fill(f32::NAN);
        let placed = crate::layout(&input, &space(types, Some(new))).unwrap();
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
        let placed = crate::layout(&input, &space(types, Some(only_hidden))).unwrap();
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
        assert_eq!(bits(both), bits(both));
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
        // Auto: the scoring layout and the two relayouts, summed; the whole graph alone spends less
        let plain = crate::layout(&input, &classic(Hide::None)).unwrap();
        let hidden = crate::layout(&input, &classic(Hide::Auto)).unwrap();
        let (one, all) = (plain.chosen.budget.unwrap(), hidden.chosen.budget.unwrap());
        assert!(
            all.auto && !all.cut && all.units > one.units,
            "{one:?} {all:?}"
        );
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
        let tree = LayoutOptions {
            hide: Hide::Auto,
            ..LayoutOptions::preset(Preset::Tree)
        };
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
