//! # kosmeo-wasm
//!
//! The WebAssembly face of kosmeo, published to npm as `kosmeo`. A consumer drives a [`Layout`]
//! from its own worker; the package never starts a worker of its own. Construction throws when the layout can't
//! start, which is also how a page that refuses WASM (a CSP without `'wasm-unsafe-eval'`) shows up; the caller then
//! loads the plain-JavaScript build of the same engine (planned, design section 13).
//!
//! The preset is named on every `Layout`; `"kosmeo"` is the library's default and `"classic"` has parameters
//! similar to forceatlas2. A 3D name such as `"ball"` is an alias for its 2D preset in 3D.
//!
//! ```js
//! import init, { Layout } from "kosmeo";
//! await init();
//! const options = new Options();
//! options.preset = "spectral";
//! const run = new Layout(3, new Uint32Array([0, 1, 1, 2]), options);
//! while (!run.step(100)) postMessage(run.positions());
//! const { positions, missed } = run.result(); // projected: the positions to keep
//! ```

#![forbid(unsafe_code)]

use std::fmt::Write as _;

use kosmeo::{Chosen, Dimensions, Engine, GraphInput, HiddenType, Hide, LayoutOptions, Switch};
use wasm_bindgen::prelude::*;

// JSON.parse and Reflect.get from the host, so plain objects cross without another crate
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = JSON, js_name = parse)]
    fn json_parse(text: &str) -> JsValue;
    #[wasm_bindgen(js_namespace = Reflect, js_name = get, catch)]
    fn reflect_get(target: &JsValue, key: &JsValue) -> Result<JsValue, JsValue>;
}

/// The options of a layout (design section 2.2), every one optional: set the fields, then pass the object to
/// [`Layout::new`], which reads it; the caller keeps it, to reuse for another layout or to `free()`.
///
/// ```js
/// const options = new Options();
/// options.preset = "classic";
/// options.size = new Float32Array(radii);   // per node, in the same units as edgeLength
/// const run = new Layout(nodeCount, edges, options);
/// ```
#[wasm_bindgen(getter_with_clone)]
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The preset or its 3D name; `"kosmeo"` when unset.
    pub preset: Option<String>,
    /// The seed; 7 when unset.
    pub seed: Option<u32>,
    /// Each node's caption `[width, height]`, flat.
    pub captions: Option<Vec<f32>>,
    /// Each node's radius.
    pub size: Option<Vec<f32>>,
    /// The ideal edge length, the unit of `size` and `captions`; 55 when unset.
    #[wasm_bindgen(js_name = edgeLength)]
    pub edge_length: Option<f32>,
    /// 0 to 1: 1 the tightest area with room, 0 the loosest.
    pub compactness: Option<f32>,
    /// `"fast"` or `"smooth"`; the preset's when unset.
    pub motion: Option<String>,
    /// A cap on the iterations, for a fixed step count (tests, reduced motion).
    #[wasm_bindgen(js_name = maxIterations)]
    pub max_iterations: Option<u32>,
    /// The stage width the layout will be fitted to, in pixels; with `frameHeight`, sizes and captions are pixels and
    /// the result is projected and measured as drawn.
    #[wasm_bindgen(js_name = frameWidth)]
    pub frame_width: Option<f32>,
    /// The stage height; see `frameWidth`.
    #[wasm_bindgen(js_name = frameHeight)]
    pub frame_height: Option<f32>,
    /// Whether `result()` runs the hard projection; `true` when unset. With a frame, it pushes only with `pushCap`.
    pub project: Option<bool>,
    /// With a frame: how far the push that separates node circles as drawn may move a node, in multiples of its
    /// radius (`Infinity` for no cap). Unset (the default): no push, the layout only shaped to fill the frame. 0.5 is
    /// recommended for callers who care most about overlaps; it costs some crossings on clustered graphs.
    #[wasm_bindgen(js_name = pushCap)]
    pub push_cap: Option<f32>,
    /// Whether `result()` takes the full measures (`crossings`, `clash`, `missed`): unset, without a frame yes and with
    /// one no, where `result()` has to be quick.
    pub measures: Option<bool>,
    /// The candidate checks `result()` may spend; 4,000,000 when unset.
    #[wasm_bindgen(js_name = resultBudget)]
    pub result_budget: Option<f64>,
    /// A warm start (`classic`): each node's current `[x, y]`, flat, NaN for a new node. The result stays in these
    /// coordinates; the nodes that had a position move at most `moveKind`'s cap on average.
    pub previous: Option<Vec<f32>>,
    /// With `previous`: per node, 1 keeps its position exactly.
    pub pinned: Option<Vec<u8>>,
    /// With `previous`: the node being expanded; the new nodes start in rings around it.
    pub anchor: Option<u32>,
    /// With `previous`: `"change"` (the default, a mean move of at most 0.5 edge lengths) or `"hide"` (1.5).
    #[wasm_bindgen(js_name = moveKind)]
    pub move_kind: Option<String>,
    /// `tree` only: `"compact"` (the default: as dot packs it, narrower on irregular trees) or `"tidy"` (parents
    /// centred, mirrored subtrees mirrored).
    #[wasm_bindgen(js_name = treeStyle)]
    pub tree_style: Option<String>,
    /// `tree` and `radial`: a node's leaves in a block of short rows under it (no nodes on edges). `"auto"` (the
    /// default) sizes it for the frame's aspect and keeps it only when it beats the drawing without blocks; `true` or
    /// `"on"` always stacks; `false` or `"off"` keeps every leaf in its row or on its ring.
    #[wasm_bindgen(js_name = leafStacking)]
    pub leaf_stacking: JsValue,
    /// With leaf stacking: leaves to a block's top row; searched when unset.
    #[wasm_bindgen(js_name = blockWidth)]
    pub block_width: Option<u32>,
    /// `tree`: a root's child subtrees wrapped into bands under it. `false` (the default for now) keeps one row;
    /// `"auto"` sizes the bands for the frame's aspect and keeps them only when they beat the drawing without; `true`
    /// always bands.
    #[wasm_bindgen(js_name = subtreeRows)]
    pub subtree_rows: JsValue,
    /// With subtree rows: the widest a band may be, in L; searched when unset.
    #[wasm_bindgen(js_name = bandWidth)]
    pub band_width: Option<u32>,
    /// `"auto"` (the default): the energy presets are drawn as `"classic"` from `exactBelow` nodes; `"full"` keeps
    /// the energy engine at any size.
    pub detail: Option<String>,
    /// With `detail: "auto"`: the node count from which the energy presets are drawn as `"classic"`; 1,000 when unset.
    #[wasm_bindgen(js_name = exactBelow)]
    pub exact_below: Option<u32>,
    /// `hide: "auto"`: the largest share of the nodes a type may hide and still be chosen; 0.5 when unset.
    #[wasm_bindgen(js_name = mostHiddenNodes)]
    pub most_hidden_nodes: Option<f32>,
    /// `hide: "auto"`: the largest share of the edges a type may hide and still be chosen; 0.5 when unset.
    #[wasm_bindgen(js_name = mostHiddenEdges)]
    pub most_hidden_edges: Option<f32>,
    /// `hide` in a fresh run: `"auto"` (the default) also tries relayouts of the visible part up to 1,000 nodes and
    /// keeps one only when it is better; `true`/`"on"` at any size; `false`/`"off"` keeps the visible nodes still.
    #[wasm_bindgen(js_name = hideRelayout)]
    pub hide_relayout: JsValue,
    /// `hide: "auto"`: the candidate checks the score may spend; 3,000,000 when unset.
    #[wasm_bindgen(js_name = hideScoreBudget)]
    pub hide_score_budget: Option<f64>,
    /// `layered`: the most nodes network simplex assigns layers for; 1,000 when unset.
    #[wasm_bindgen(js_name = simplexUpTo)]
    pub simplex_up_to: Option<u32>,
    /// `layered`: the most nodes the ordering swaps neighbours with equal crossings for; 1,000 when unset.
    #[wasm_bindgen(js_name = equalSwapsUpTo)]
    pub equal_swaps_up_to: Option<u32>,
    /// `tree` compact and `layered`: the most nodes plus edges dot-style coordinates run on; 4,000 when unset.
    #[wasm_bindgen(js_name = xSimplexUpTo)]
    pub x_simplex_up_to: Option<u32>,
    /// `circle`: the most nodes the ring order is sifted for; 2,000 when unset.
    #[wasm_bindgen(js_name = siftUpTo)]
    pub sift_up_to: Option<u32>,
    /// `circle`: `"auto"` (the default), `"depth-first"`, `"greedy"` or `"input"`: the order sifting starts from.
    #[wasm_bindgen(js_name = circleStart)]
    pub circle_start: Option<String>,
    /// `circle`: lift the nodes an edge skims off the ring; `false` (the default) keeps every node on it.
    #[wasm_bindgen(js_name = circleLift)]
    pub circle_lift: Option<bool>,
    /// `tree`: `"auto"` (the default: right only when the frame draws it better), `"down"` or `"right"`.
    #[wasm_bindgen(js_name = treeDirection)]
    pub tree_direction: Option<String>,
    /// 2 or 3; a 3D preset name (`"ball"`) sets 3 on its own.
    pub dimensions: Option<u32>,
    /// The type names that `nodeType`, `edgeType` and `hide` refer to.
    pub types: Option<Vec<String>>,
    /// Per node, its type: an index into `types`.
    #[wasm_bindgen(js_name = nodeType)]
    pub node_type: Option<Vec<u32>>,
    /// Per edge, its type: an index into `types`.
    #[wasm_bindgen(js_name = edgeType)]
    pub edge_type: Option<Vec<u32>>,
    /// Per node, its group for `grouped` (any numbering); without it `grouped` groups by `nodeType`, and without
    /// that by communities it finds.
    pub group: Option<Vec<u32>>,
    /// The type to put on a lower layer (2.5D): `null` or unset for none, `"auto"`, or `{ node?, edge? }` with type
    /// names from `types`.
    pub hide: JsValue,
    /// With `hide`: the most derived (dashed) edges per hidden node; 10 when unset.
    #[wasm_bindgen(js_name = derivedCap)]
    pub derived_cap: Option<u32>,
    /// `focus` only: `"hops"` (the default), `"degree"` or `"pagerank"` sets each node's ring.
    #[wasm_bindgen(js_name = focusRings)]
    pub focus_rings: Option<String>,
}

/// An auto switch from `true`, `false`, `"auto"`, `"on"` or `"off"`; unset is `"auto"`.
fn switch_of(value: &JsValue, option: &'static str) -> Result<Switch, JsError> {
    if value.is_undefined() || value.is_null() {
        return Ok(Switch::Auto);
    }
    if let Some(on) = value.as_bool() {
        return Ok(if on { Switch::On } else { Switch::Off });
    }
    let text = value.as_string().ok_or_else(|| {
        JsError::new(&format!(
            "{option} is true, false, \"auto\", \"on\" or \"off\""
        ))
    })?;
    Ok(Switch::parse(option, &text)?)
}

/// What auto chose, as JSON: `{ engine, leafStacking: { blockWidth } | null, subtreeRows: { bandWidth } | null, hide: { relayout, reason } | null,
/// circle: { start, lift } | null, tree: { direction } | null }`.
fn chosen_json(chosen: &Chosen, reason: &str) -> String {
    let leaf = chosen
        .block_width
        .map_or("null".to_owned(), |w| format!("{{\"blockWidth\":{w}}}"));
    let bands = chosen
        .band_width
        .map_or("null".to_owned(), |w| format!("{{\"bandWidth\":{w}}}"));
    let hide = chosen.hide_relayout.map_or("null".to_owned(), |relayout| {
        format!("{{\"relayout\":{relayout},\"reason\":{}}}", quoted(reason))
    });
    let circle = chosen.circle_start.map_or("null".to_owned(), |start| {
        format!(
            "{{\"start\":{},\"lift\":{}}}",
            quoted(start),
            chosen.circle_lift.unwrap_or(false)
        )
    });
    let tree = chosen
        .tree_direction
        .map_or("null".to_owned(), |direction| {
            format!("{{\"direction\":{}}}", quoted(direction))
        });
    format!(
        "{{\"engine\":{},\"leafStacking\":{leaf},\"subtreeRows\":{bands},\"hide\":{hide},\"circle\":{circle},\"tree\":{tree}}}",
        quoted(chosen.engine)
    )
}

/// `hide` as the engine takes it: the names resolved through `types`.
fn hide_of(value: &JsValue, types: Option<&[String]>) -> Result<Hide, JsError> {
    if value.is_undefined() || value.is_null() {
        return Ok(Hide::None);
    }
    if let Some(text) = value.as_string() {
        return match text.as_str() {
            "auto" => Ok(Hide::Auto),
            _ => Err(JsError::new(
                "hide is null, \"auto\" or { node?, edge? } with type names",
            )),
        };
    }
    let index = |key: &str| -> Result<Option<u32>, JsError> {
        let named = reflect_get(value, &JsValue::from_str(key)).map_err(|_| {
            JsError::new("hide is null, \"auto\" or { node?, edge? } with type names")
        })?;
        if named.is_undefined() || named.is_null() {
            return Ok(None);
        }
        let name = named
            .as_string()
            .ok_or_else(|| JsError::new(&format!("hide.{key} is a type name")))?;
        let at = types
            .and_then(|all| all.iter().position(|t| *t == name))
            .ok_or_else(|| JsError::new(&format!("hide.{key}: no type named {name:?} in types")))?;
        Ok(Some(
            u32::try_from(at).map_err(|_| JsError::new("too many types"))?,
        ))
    };
    match (index("node")?, index("edge")?) {
        (None, None) => Ok(Hide::None),
        (node, edge) => Ok(Hide::Types { node, edge }),
    }
}

/// A string as a JSON string literal.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => {
                _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One hidden type or candidate as JSON: `kind`, `type` (its name, or its index when `types` has none), `score`,
/// `hiddenNodes` and `eligible`.
fn hidden_json(h: &HiddenType, types: &[String]) -> String {
    let name = types
        .get(h.type_index as usize)
        .map_or_else(|| h.type_index.to_string(), |t| quoted(t));
    let score = if h.score.is_finite() { h.score } else { 0.0 };
    format!(
        "{{\"kind\":\"{}\",\"type\":{name},\"score\":{score},\"hiddenNodes\":{},\"eligible\":{}}}",
        if h.node { "node" } else { "edge" },
        h.hidden_nodes,
        h.eligible
    )
}

#[wasm_bindgen]
impl Options {
    /// Options with nothing set: every field takes its default.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Options {
        Self::default()
    }
}

fn pairs(values: Option<Vec<f32>>, what: &str) -> Result<Option<Vec<[f32; 2]>>, JsError> {
    match values {
        Some(flat) if !flat.len().is_multiple_of(2) => Err(JsError::new(&format!(
            "{what} are pairs: an even number of values"
        ))),
        Some(flat) => Ok(Some(flat.as_chunks::<2>().0.to_vec())),
        None => Ok(None),
    }
}

/// A layout in progress.
#[wasm_bindgen]
pub struct Layout {
    run: Box<dyn Engine>,
    done: bool,
    types: Vec<String>,
}

#[wasm_bindgen]
impl Layout {
    /// Starts a layout of `node_count` nodes and `edges` as `[source, target]` pairs, flat, with `options` (pass
    /// `new Options()` for every default). The options are read, not taken over: reuse or `free()` them after.
    ///
    /// # Errors
    ///
    /// Throws for an odd-length edge or caption array, an unknown preset or motion, a `resultBudget` that isn't a
    /// positive whole number, bad input, or a layout not built yet.
    #[wasm_bindgen(constructor)]
    pub fn new(node_count: u32, edges: &[u32], options: &Options) -> Result<Layout, JsError> {
        let given = options.clone();
        if !edges.len().is_multiple_of(2) {
            return Err(JsError::new("edges are pairs: an even number of values"));
        }
        let hide = hide_of(&given.hide, given.types.as_deref())?;
        let input = GraphInput {
            caption: pairs(given.captions, "captions")?,
            size: given.size,
            node_type: given.node_type,
            edge_type: given.edge_type,
            group: given.group,
            ..GraphInput::new(node_count, edges.as_chunks::<2>().0.to_vec())
        };
        let defaults = LayoutOptions::named(given.preset.as_deref().unwrap_or("kosmeo"))?;
        let dimensions = match given.dimensions {
            None => defaults.dimensions,
            Some(2) => Dimensions::Two,
            Some(3) => Dimensions::Three,
            Some(_) => return Err(JsError::new("dimensions is 2 or 3")),
        };
        let result_budget = match given.result_budget {
            Some(budget) if budget >= 1.0 && budget.fract() == 0.0 && budget <= 9.0e15 => {
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a positive whole number below 2^53, checked just above"
                )]
                let checks = budget as u64;
                checks
            }
            Some(_) => return Err(JsError::new("resultBudget is a positive whole number")),
            None => defaults.result_budget,
        };
        let options = LayoutOptions {
            seed: given.seed.map_or(defaults.seed, u64::from),
            compactness: given.compactness.or(defaults.compactness),
            edge_length: given.edge_length.unwrap_or(defaults.edge_length),
            motion: given
                .motion
                .as_deref()
                .map(str::parse)
                .transpose()?
                .or(defaults.motion),
            max_iterations: given.max_iterations.or(defaults.max_iterations),
            result_budget,
            project: given.project.unwrap_or(defaults.project),
            push_cap: given.push_cap,
            measures: given.measures,
            previous: given.previous,
            pinned: given
                .pinned
                .map(|pins| pins.iter().map(|&pin| pin != 0).collect()),
            anchor: given.anchor,
            move_kind: given
                .move_kind
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.move_kind),
            tree_style: given
                .tree_style
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.tree_style),
            dimensions,
            hide,
            leaf_stacking: if given.leaf_stacking.is_undefined() || given.leaf_stacking.is_null() {
                defaults.leaf_stacking
            } else {
                switch_of(&given.leaf_stacking, "leafStacking")?
            },
            block_width: given.block_width.or(defaults.block_width),
            subtree_rows: if given.subtree_rows.is_undefined() || given.subtree_rows.is_null() {
                defaults.subtree_rows
            } else {
                switch_of(&given.subtree_rows, "subtreeRows")?
            },
            band_width: given.band_width.or(defaults.band_width),
            detail: given
                .detail
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.detail),
            exact_below: given.exact_below.unwrap_or(defaults.exact_below),
            most_hidden_nodes: given
                .most_hidden_nodes
                .unwrap_or(defaults.most_hidden_nodes),
            most_hidden_edges: given
                .most_hidden_edges
                .unwrap_or(defaults.most_hidden_edges),
            hide_relayout: switch_of(&given.hide_relayout, "hideRelayout")?,
            hide_score_budget: match given.hide_score_budget {
                Some(checks) if checks >= 0.0 && checks.fract() == 0.0 && checks <= 9.0e15 => {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a whole number below 2^53, checked just above"
                    )]
                    let checks = checks as u64;
                    checks
                }
                Some(_) => return Err(JsError::new("hideScoreBudget is a whole number")),
                None => defaults.hide_score_budget,
            },
            simplex_up_to: given.simplex_up_to.unwrap_or(defaults.simplex_up_to),
            equal_swaps_up_to: given
                .equal_swaps_up_to
                .unwrap_or(defaults.equal_swaps_up_to),
            x_simplex_up_to: given.x_simplex_up_to.unwrap_or(defaults.x_simplex_up_to),
            sift_up_to: given.sift_up_to.unwrap_or(defaults.sift_up_to),
            circle_start: given
                .circle_start
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.circle_start),
            circle_lift: given.circle_lift.unwrap_or(defaults.circle_lift),
            tree_direction: given
                .tree_direction
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.tree_direction),
            derived_cap: given.derived_cap.unwrap_or(defaults.derived_cap),
            focus_rings: given
                .focus_rings
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.focus_rings),
            frame: match (given.frame_width, given.frame_height) {
                (Some(width), Some(height)) => Some([width, height]),
                (None, None) => None,
                _ => return Err(JsError::new("frameWidth and frameHeight go together")),
            },
            ..defaults
        };
        let run = kosmeo::create_layout(&input, &options)?;
        Ok(Self {
            run,
            done: false,
            types: given.types.unwrap_or_default(),
        })
    }

    /// Runs up to `n` steps; returns `true` once the layout is done.
    pub fn step(&mut self, n: u32) -> bool {
        self.done = self.run.step(n).done;
        self.done
    }

    /// The current positions, `dimensions` floats per node, as a copy the worker can transfer. These are the
    /// optimiser's positions for drawing progress; [`Layout::result`] gives the projected ones to keep.
    pub fn positions(&self) -> Vec<f32> {
        self.run.positions().to_vec()
    }

    /// The layout as it stands, after the hard projection (design section 7): positions, two measures, the goals it
    /// missed, and the 2.5D and group outputs. Call it once the layout is done; earlier, it projects the current
    /// positions.
    pub fn result(&self) -> Finished {
        let result = self.run.result();
        let hidden = result.hidden.first().map(|chosen| {
            let candidates: Vec<String> = result
                .hide_candidates
                .iter()
                .map(|c| hidden_json(c, &self.types))
                .collect();
            let mut one = hidden_json(chosen, &self.types);
            one.pop();
            format!("{one},\"candidates\":[{}]}}", candidates.join(","))
        });
        Finished {
            positions: result.positions,
            crossings: result.measures.crossings,
            clash: result.measures.node_overlaps,
            missed: result
                .missed
                .iter()
                .map(|m| format!("{:?}: {}", m.goal, m.count))
                .collect(),
            layer: result.layer,
            opacity: result.opacity,
            derived: result.derived.into_iter().flatten().collect(),
            group_bounds: result.group_bounds,
            chosen_json: chosen_json(&result.chosen, result.drawn_reason),
            drawn_as: result.drawn_as.to_owned(),
            drawn_reason: result.drawn_reason.to_owned(),
            hidden_json: hidden,
            candidates_json: format!(
                "[{}]",
                result
                    .hide_candidates
                    .iter()
                    .map(|c| hidden_json(c, &self.types))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            hidden_types_json: format!(
                "[{}]",
                result
                    .hidden
                    .iter()
                    .map(|h| hidden_json(h, &self.types))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }
}

/// A projected layout.
#[wasm_bindgen(js_name = "LayoutResult", getter_with_clone)]
pub struct Finished {
    /// `dimensions` floats per node.
    pub positions: Vec<f32>,
    /// Edge crossings.
    pub crossings: u32,
    /// Node boxes that overlap.
    pub clash: u32,
    /// The goals the layout missed, as `"Goal: count"`.
    pub missed: Vec<String>,
    /// Per node: 0 visible, -1 the first hidden layer.
    pub layer: Vec<i8>,
    /// Per node: 1 visible, 0.25 on a hidden layer.
    pub opacity: Vec<f32>,
    /// Dashed edges through a hidden node, `[a, b, via]` triples, flat.
    pub derived: Vec<u32>,
    /// `grouped`: per group (in increasing group number), its box, `dimensions` floats of the low corner then of
    /// the high corner.
    #[wasm_bindgen(js_name = groupBounds)]
    pub group_bounds: Vec<f32>,
    /// The preset that drew the layout: the one asked for, or the one it was routed to (an energy preset from
    /// 1,000 nodes is drawn as `"classic"`).
    #[wasm_bindgen(js_name = drawnAs)]
    pub drawn_as: String,
    /// Why it was drawn as another preset; empty when it wasn't.
    #[wasm_bindgen(js_name = drawnReason)]
    pub drawn_reason: String,
    hidden_json: Option<String>,
    candidates_json: String,
    hidden_types_json: String,
    chosen_json: String,
}

#[wasm_bindgen(js_class = "LayoutResult")]
impl Finished {
    /// With `hide`: `{ kind: "node" | "edge", type, score, hiddenNodes, eligible, candidates: [{ kind,
    /// type, score, hiddenNodes, eligible }] }`, `type` the name from `types`; `null` when nothing is hidden. A plain object, so it posts
    /// from a worker as is.
    #[wasm_bindgen(getter)]
    pub fn hidden(&self) -> JsValue {
        self.hidden_json
            .as_deref()
            .map_or(JsValue::NULL, json_parse)
    }

    /// With `hide: "auto"`: every type scored, best first, each `{ kind, type, score, hiddenNodes, eligible }`; also when
    /// nothing was hidden. Empty otherwise.
    #[wasm_bindgen(getter, js_name = hideCandidates)]
    pub fn hide_candidates(&self) -> JsValue {
        json_parse(&self.candidates_json)
    }

    /// Every hidden type, each `{ kind, type, score, hiddenNodes, eligible }`: the node type and the edge type when both are
    /// given. Empty when nothing is hidden.
    #[wasm_bindgen(getter, js_name = hiddenTypes)]
    pub fn hidden_types(&self) -> JsValue {
        json_parse(&self.hidden_types_json)
    }

    /// What the automatic settings chose, to read or to pin for a reproducible run: `{ engine: "energy" |
    /// "multilevel" | "layered", leafStacking: { blockWidth } | null (0: no blocks), subtreeRows: { bandWidth } |
    /// null, hide: { relayout, reason } | null, circle: { start, lift } | null, tree: { direction } | null }`. Each part is set by the layouts it applies to.
    #[wasm_bindgen(getter)]
    pub fn chosen(&self) -> JsValue {
        json_parse(&self.chosen_json)
    }
}
