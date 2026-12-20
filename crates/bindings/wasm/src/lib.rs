//! # kosmeo-wasm
//!
//! The WebAssembly face of kosmeo, published to npm as `kosmeo`. A consumer drives a [`Layout`]
//! from its own worker; the package never starts a worker of its own. Construction throws when the layout can't
//! start, which is also how a page that refuses WASM (a CSP without `'wasm-unsafe-eval'`) shows up; the caller then
//! loads the plain-JavaScript build of the same engine (planned, design section 13).
//!
//! The preset is named on every `Layout`; `"kosmeo"` is the library's default and `"classic"` has parameters
//! the classic force-directed look. A 3D name such as `"ball"` is an alias for its 2D preset in 3D.
//!
//! ```js
//! import init, { Layout } from "kosmeo";
//! await init();
//! const options = new Options();
//! options.preset = "kosmeo";
//! const run = new Layout(3, new Uint32Array([0, 1, 1, 2]), options);
//! while (!run.step(100)) postMessage(run.positions());
//! const { positions, missed } = run.result(); // projected: the positions to keep
//! ```
//!
//! Every throw is an `Error` named `"KosmeoError"` with a `code` (the Rust error's variant, or `"InvalidOption"` for
//! an option of the wrong shape) and a `detail` object holding its values; `step` and `result` never throw.

#![forbid(unsafe_code)]

use std::fmt::Write as _;

use kosmeo::{
    Chosen, DescentJob, Device, Dimensions, Engine, EngineKind, Field, GraphInput, HiddenType,
    Hide, Job, LayoutError, LayoutOptions, LevelJob, LevelRun, LevelState, Preset, Switch, TUNING,
    Term, Tuning, WorkBudget,
};
use wasm_bindgen::prelude::*;

// JSON.parse, Reflect and Uint32Array.from from the host, so plain objects and typed arrays cross without another
// crate
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = JSON, js_name = parse)]
    fn json_parse(text: &str) -> JsValue;
    #[wasm_bindgen(js_namespace = Reflect, js_name = get, catch)]
    fn reflect_get(target: &JsValue, key: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = Reflect, js_name = set)]
    fn reflect_set(target: &JsValue, key: &JsValue, value: &JsValue) -> bool;
    #[wasm_bindgen(js_namespace = Uint32Array, js_name = from)]
    fn uint32_array(values: &[u32]) -> JsValue;
    #[wasm_bindgen(js_namespace = Object, js_name = keys)]
    fn object_keys(target: &JsValue) -> Vec<String>;
}

/// What the constructor throws: a JavaScript `Error` named `"KosmeoError"`, its message the Rust error's, with `code`
/// and `detail` (the error's values, by their camelCase names).
pub struct KosmeoError(JsValue);

impl KosmeoError {
    fn new(code: &str, message: &str, fields: &[(&str, Field)]) -> Self {
        let error: JsValue = JsError::new(message).into();
        let detail = json_parse("{}");
        for (key, value) in fields {
            let value = match value {
                Field::Number(x) => JsValue::from_f64(*x),
                Field::Text(text) => JsValue::from_str(text),
            };
            reflect_set(&detail, &JsValue::from_str(&camel(key)), &value);
        }
        reflect_set(&error, &"name".into(), &"KosmeoError".into());
        reflect_set(&error, &"code".into(), &code.into());
        reflect_set(&error, &"detail".into(), &detail);
        Self(error)
    }

    /// An option of the wrong shape or type, named as JavaScript names it.
    fn invalid(option: &str, message: &str) -> Self {
        Self::new(
            "InvalidOption",
            message,
            &[("option", Field::Text(option.to_owned()))],
        )
    }
}

impl From<LayoutError> for KosmeoError {
    fn from(error: LayoutError) -> Self {
        let message = match error {
            LayoutError::EngineNotEnabled { layout, feature } => {
                format!(
                    "the {layout} layout is drawn by {}; this is {ENTRY}",
                    entries_with(feature)
                )
            }
            _ => error.to_string(),
        };
        Self::new(error.code(), &message, &error.fields())
    }
}

/// This build's entry in the npm package, from the engines it was built with (build-wasm builds each entry with its
/// own features: `kosmeo/energy` with energy and multilevel).
const ENTRY: &str = if cfg!(all(
    feature = "energy",
    feature = "multilevel",
    feature = "layered"
)) {
    "kosmeo"
} else if cfg!(feature = "energy") {
    "kosmeo/energy"
} else if cfg!(feature = "layered") {
    "kosmeo/layered"
} else {
    "kosmeo/force"
};

/// The package entries built with a feature of kosmeo.
fn entries_with(feature: &str) -> &'static str {
    match feature {
        "energy" => "kosmeo/energy (or kosmeo, every engine)",
        "multilevel" => "kosmeo/force, kosmeo/energy (or kosmeo, every engine)",
        _ => "kosmeo/layered (or kosmeo, every engine)",
    }
}

/// The feature of kosmeo whose engine draws `preset`, and whether this build has it.
fn engine_feature(preset: Preset) -> (&'static str, bool) {
    match preset.engine() {
        EngineKind::Energy => ("energy", cfg!(feature = "energy")),
        EngineKind::Multilevel => ("multilevel", cfg!(feature = "multilevel")),
        EngineKind::Layered | EngineKind::Composite => ("layered", cfg!(feature = "layered")),
    }
}

/// `EngineNotEnabled` for a preset this build doesn't draw.
fn drawn(preset: Preset) -> Result<(), KosmeoError> {
    match engine_feature(preset) {
        (_, true) => Ok(()),
        (feature, false) => Err(LayoutError::EngineNotEnabled {
            layout: preset.name(),
            feature,
        }
        .into()),
    }
}

impl From<KosmeoError> for JsValue {
    fn from(error: KosmeoError) -> Self {
        error.0
    }
}

/// A Rust field name as JavaScript spells it: `node_count` to `nodeCount`.
fn camel(name: &str) -> String {
    let mut parts = name.split('_');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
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
    /// The preset or its 3D name; `"kosmeo"` when unset, or the `engine`'s neutral preset.
    pub preset: Option<String>,
    /// `"energy"`, `"force"` or `"layered"`: without `preset`, the engine with its neutral settings (`kosmeo`,
    /// `classic`, `layered`); with one, it must be the preset's engine (`InvalidOption` otherwise).
    pub engine: Option<String>,
    /// The seed; 7 when unset.
    pub seed: Option<u32>,
    /// Each node's caption `[width, height]`, flat.
    pub captions: Option<Vec<f32>>,
    /// Each node's radius.
    pub size: Option<Vec<f32>>,
    /// The ideal edge length, the unit of `size` and `captions`; 55 when unset.
    #[wasm_bindgen(js_name = edgeLength)]
    pub edge_length: Option<f32>,
    /// 0 to 1: 1 the tightest area with room, 0 about nine times it, on every engine.
    pub compactness: Option<f32>,
    /// `"fast"` or `"smooth"`; the preset's when unset.
    pub motion: Option<String>,
    /// A cap on the iterations, for a fixed step count (tests, reduced motion).
    #[wasm_bindgen(js_name = maxIterations)]
    pub max_iterations: Option<u32>,
    /// The work the layout may do: `"auto"` (the default) or a positive whole number of work units, the same on
    /// every machine. A unit is one force evaluation on `classic` and `multilevel` (`"auto"` is 92,000,000, about
    /// 9,001 nodes' run), one annealing move on the energy presets (`"auto"` keeps their schedule up to a cap on its work). Those placed
    /// at once (`tree`, `layered`, `radial`, `balloon`, `circle`) refuse a number. A force run checks it between
    /// iterations, so it may pass it by the one iteration that crossed it; `result().chosen.budget` reports the work.
    pub budget: JsValue,
    /// The stage width the layout will be fitted to, in pixels; with `frameHeight`, sizes and captions are pixels and
    /// the result is projected and measured as drawn.
    #[wasm_bindgen(js_name = frameWidth)]
    pub frame_width: Option<f32>,
    /// The stage height; see `frameWidth`.
    #[wasm_bindgen(js_name = frameHeight)]
    pub frame_height: Option<f32>,
    /// Whether `result()` runs the hard projection; `true` when unset. With a frame, it pushes only with `pushCap`
    /// or without edges.
    pub project: Option<bool>,
    /// With a frame: how far the push that separates node circles as drawn may move a node, in multiples of its
    /// radius (`Infinity` for no cap). Unset (the default): no push, the layout only shaped to fill the frame. 0.5 is
    /// recommended for callers who care most about overlaps; it costs some crossings on clustered graphs. A graph
    /// without edges is pushed without a cap when unset, and its captions are separated too.
    #[wasm_bindgen(js_name = pushCap)]
    pub push_cap: Option<f32>,
    /// Clear the node overlaps the finish leaves, on every preset: the layout grows and boxes are pushed apart; `false`
    /// reports them in `missed`. Unset, as `false`, except on `kosmeo`'s coarse path where the coarse graph is dense,
    /// which clears them. With a frame it is an uncapped push, unless `pushCap` is set.
    #[wasm_bindgen(js_name = clearOverlaps)]
    pub clear_overlaps: Option<bool>,
    /// Whether `result()` takes the full measures (`crossings`, `clash`, `angularResolution`, `spread`, `missed`): unset,
    /// without a frame yes and with one no, where `result()` has to be quick.
    pub measures: Option<bool>,
    /// The candidate checks `result()` may spend; 4,000,000 when unset.
    #[wasm_bindgen(js_name = resultBudget)]
    pub result_budget: Option<f64>,
    /// A warm start (`classic` and 2D `multilevel`): each node's current `[x, y]`, flat, NaN for a new node. The result
    /// stays in these coordinates; the nodes that had a position move at most `moveKind`'s cap on average. 2D
    /// `multilevel` takes it only with `pinned`, and so does `stress` (2D and 3D, with its own term weights), with no
    /// anchor and no move cap; 3D `multilevel` with or without `pinned`, with no move cap.
    pub previous: Option<Vec<f32>>,
    /// With `previous`: per node, 1 keeps its position exactly.
    pub pinned: Option<Vec<u8>>,
    /// With `previous`: the node being expanded; the new nodes start in rings around it.
    pub anchor: Option<u32>,
    /// With `previous`: `"change"` (the default, a mean move of at most 0.5 edge lengths) or `"hide"` (1.5).
    #[wasm_bindgen(js_name = moveKind)]
    pub move_kind: Option<String>,
    /// With `previous` (`classic` in 2D): `"all"` (the default) or `"new"`, which keeps every node that
    /// has a previous position exactly still and places only the others. Frames show the new nodes at their origin
    /// (the anchor, else their first kept neighbour, else their seed) until the relax is done.
    pub place: Option<String>,
    /// `tree` only: `"compact"` (the default: each node aligned with a median neighbour, rows packed, narrower on irregular trees) or `"tidy"` (parents
    /// centred, mirrored subtrees mirrored).
    #[wasm_bindgen(js_name = treeStyle)]
    pub tree_style: Option<String>,
    /// The energy presets' start: `"preset"` (the default: the preset's own), `"auto"` (`kosmeo`'s own: below 50 nodes
    /// the planar start, from 50 `classic`'s result, a forest the planar start keeping no move that adds a crossing;
    /// `result().chosen.start` reports it), `"spectral"`, `"planar"` or `"pivot"`.
    pub start: Option<String>,
    /// `layered` and `stack`: `"auto"` (the default: `"breadth"` when more than a tenth of the edges close cycles,
    /// else `"longest-path"`), `"longest-path"` or `"breadth"`; `result().chosen.layering` reports the one used.
    pub layering: Option<String>,
    /// `tree` and `radial`: a node's leaves in a block of short rows under it (no nodes on edges). `"auto"` (the
    /// default) sizes it for the frame's aspect and keeps it only when it beats the drawing without blocks; `true` or
    /// `"on"` always stacks; `false` or `"off"` keeps every leaf in its row or on its ring.
    #[wasm_bindgen(js_name = leafStacking)]
    pub leaf_stacking: JsValue,
    /// With leaf stacking: leaves to a block's top row; searched when unset.
    #[wasm_bindgen(js_name = blockWidth)]
    pub block_width: Option<u32>,
    /// `tree`: a root's child subtrees wrapped into bands under it. `"auto"` (the default) sizes the bands for the
    /// frame's aspect and keeps them only when they beat the drawing without, except past 4:1 (three times the frame's
    /// aspect), where the tree is always banded; `true` always bands; `false` keeps one row. `result().chosen.subtreeRows`
    /// reports the band width and why.
    #[wasm_bindgen(js_name = subtreeRows)]
    pub subtree_rows: JsValue,
    /// With subtree rows: the widest a band may be, in L; searched when unset.
    #[wasm_bindgen(js_name = bandWidth)]
    pub band_width: Option<u32>,
    /// `"auto"` (the default): the energy engine at any size, but `springs` is drawn as `"classic"` from `exactBelow`
    /// nodes; `"full"` keeps `springs` too (it refuses there); `"fast"` draws the energy presets but `focus` and
    /// `grouped` as `"classic"` from `exactBelow` nodes.
    pub detail: Option<String>,
    /// The node count from which `springs` (and with `detail: "fast"` the energy presets) are drawn as `"classic"`;
    /// 1,000 when unset.
    #[wasm_bindgen(js_name = exactBelow)]
    pub exact_below: Option<u32>,
    /// `hide: "auto"`: the largest share of the nodes a type may hide and still be chosen; 0.5 when unset.
    #[wasm_bindgen(js_name = mostHiddenNodes)]
    pub most_hidden_nodes: Option<f32>,
    /// `hide: "auto"`: the largest share of the edges a type may hide and still be chosen; 0.5 when unset.
    #[wasm_bindgen(js_name = mostHiddenEdges)]
    pub most_hidden_edges: Option<f32>,
    /// `layered`: the most nodes network simplex assigns layers for; 1,000 when unset.
    #[wasm_bindgen(js_name = simplexUpTo)]
    pub simplex_up_to: Option<u32>,
    /// `layered`: the most nodes the ordering swaps neighbours with equal crossings for; 1,000 when unset.
    #[wasm_bindgen(js_name = equalSwapsUpTo)]
    pub equal_swaps_up_to: Option<u32>,
    /// `tree` compact and `layered`: the most nodes plus edges network-simplex coordinates run on; 4,000 when unset.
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
    /// `classic` only: per edge, its weight (finite, at least 0); parallel edges are drawn as one with the mean of
    /// their weights. The other presets refuse it (`Unsupported`), so no weight is silently ignored.
    #[wasm_bindgen(js_name = edgeWeights)]
    pub edge_weights: Option<Vec<f32>>,
    /// `stress`, `kosmeo` and `springs` only: per edge, the length to draw it at beside the others (finite, above 0,
    /// the longest at most 1,000 times the shortest); only their ratios count, and parallel edges take the mean. The
    /// other presets refuse it (`Unsupported`), and `kosmeo` keeps its exact engine at every size.
    #[wasm_bindgen(js_name = edgeLengths)]
    pub edge_lengths: Option<Vec<f32>>,
    /// `classic`: each edge's attraction is scaled by its weight to this power, at least 0; 1 when unset.
    #[wasm_bindgen(js_name = edgeWeightPower)]
    pub edge_weight_power: Option<f64>,
    /// `classic`: `"neutral"` (the default, plain attraction), `"outside"` (hubs pushed outward) or
    /// `"centre"` (kosmeo's own: hubs drawn inwards).
    pub hubs: Option<String>,
    /// `classic`: 0 to 1, a blend from linear attraction (0, the default) towards logarithmic attraction (1).
    #[wasm_bindgen(js_name = clusterSeparation)]
    pub cluster_separation: Option<f64>,
    /// `classic`: the pull towards the centre: `"auto"` (the default, 0.05, and 0.01 on `kosmeo`'s coarse path, 0.04
    /// in 3D) or a number at least 0; `result().chosen.gravity` reports it.
    pub gravity: JsValue,
    /// `classic`: gravity growing with distance; `true` when unset.
    #[wasm_bindgen(js_name = gravityGrows)]
    pub gravity_grows: Option<bool>,
    /// Dials from 0 to 1 per term, by term name (`{ cross: 0.8, stress: 0 }`): 0 switches the term off, 0.5 keeps the
    /// preset's weight, 1 is ten times it. An unknown name is `UnknownTerm`, a value off 0 to 1 `DialOutOfRange`.
    /// `result().chosen.goals` reports what the layout did with each.
    pub dials: JsValue,
    /// Engine constants by name (`{ placeReach: 3, dragHops: 2 }`), each at today's value unless set; see the tuning
    /// table in the docs. An unknown name or a value off its range is `OptionOutOfRange`. `result().chosen.tuning`
    /// reports the keys set away from their default.
    pub tuning: JsValue,
    /// The annealed energy presets in 2D and 3D: runs from `seed` up, the one of lowest energy kept
    /// (`result().chosen.restarts`); 1 when unset. The other layouts, `hide` and an energy preset built or drawn as
    /// `classic` refuse more than 1 (`Unsupported`).
    pub restarts: Option<u32>,
    /// `classic`: the smaller components packed in near the main body, this far outside it in edge lengths (at
    /// least 0); `null` leaves them where gravity holds them. 1 when unset.
    pub pack: JsValue,
    /// `classic`: the Barnes-Hut accuracy, tested per leaf, at least 0 (0 sums every pair); 0.9 when unset.
    pub theta: Option<f64>,
    /// What runs the layout, to the same bytes: `"auto"` (the default) is the GPU where the page has one that is
    /// faster for this graph, else the CPU; `"cpu"`; or `"gpu"`, refused without a WebGPU adapter and on layouts the
    /// GPU doesn't run. Only `runLayout` reaches the GPU: a `Layout` runs on the CPU and refuses `"gpu"`.
    pub device: Option<String>,
    /// The types to put on a lower layer (2.5D): `null` or unset for none, `"auto"` for the one that costs the layout
    /// the most, or `{ node?: string | string[], edge?: string | string[] }` with type names from `types`, all hidden
    /// together. The graph is laid out without them, then `classic` places them underneath; `kosmeo`,
    /// `classic`, `multilevel`, `stress` and `springs` take it, the other presets refuse it.
    pub hide: JsValue,
    /// With `hide`: the most derived edges per hidden node; 10 when unset.
    #[wasm_bindgen(js_name = derivedCap)]
    pub derived_cap: Option<u32>,
    /// `focus` only: `"hops"` (the default), `"degree"` or `"pagerank"` sets each node's ring.
    #[wasm_bindgen(js_name = focusRings)]
    pub focus_rings: Option<String>,
    /// The node to start from: the middle of `focus`, the root of `tree`, `radial` and `balloon`, the start of
    /// `circle`'s order. Unset, the top node by PageRank. The other presets refuse it.
    #[wasm_bindgen(js_name = mainNode)]
    pub main_node: Option<u32>,
    /// `focus` only: the weight of the term that holds each node on its ring, per node; 50,000 when unset.
    #[wasm_bindgen(js_name = ringWeight)]
    pub ring_weight: Option<f32>,
    /// `grouped` only: the weight of the term that holds each group in its region, per node; 10,000,000 when unset.
    #[wasm_bindgen(js_name = groupWeight)]
    pub group_weight: Option<f32>,
}

/// The budget from `"auto"` or a positive whole number of work units; unset is `"auto"`.
fn budget_of(value: &JsValue) -> Result<WorkBudget, KosmeoError> {
    if value.is_undefined() || value.is_null() {
        return Ok(WorkBudget::Auto);
    }
    if value.as_string().as_deref() == Some("auto") {
        return Ok(WorkBudget::Auto);
    }
    let Some(units) = value.as_f64() else {
        return Err(KosmeoError::invalid(
            "budget",
            "budget is \"auto\" or a positive whole number of work units",
        ));
    };
    if units >= 1.0 && units.fract() == 0.0 && units <= 9.0e15 {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a positive whole number below 2^53, checked just above"
        )]
        let units = units as u64;
        return Ok(WorkBudget::Units(units));
    }
    Err(LayoutError::OptionOutOfRange {
        option: "budget",
        value: units,
        range: "a whole number of work units above 0, or auto",
    }
    .into())
}

/// `classic`'s gravity from `"auto"` or a number; unset is `"auto"` (`None`).
fn gravity_of(value: &JsValue) -> Result<Option<f64>, KosmeoError> {
    if value.is_undefined() || value.is_null() || value.as_string().as_deref() == Some("auto") {
        return Ok(None);
    }
    value.as_f64().map(Some).ok_or_else(|| {
        KosmeoError::invalid("gravity", "gravity is \"auto\" or a number at least 0")
    })
}

/// `classic`'s packing gap from a number or `null` (no packing); unset is the default, 1.
fn pack_of(value: &JsValue) -> Result<Option<f64>, KosmeoError> {
    if value.is_undefined() {
        return Ok(Some(1.0));
    }
    if value.is_null() {
        return Ok(None);
    }
    value.as_f64().map(Some).ok_or_else(|| {
        KosmeoError::invalid(
            "pack",
            "pack is a number at least 0, or null for no packing",
        )
    })
}

/// The options of `preset`, or of `engine`'s neutral preset without one; a preset another engine draws is refused.
fn named(preset: Option<&str>, engine: Option<&str>) -> Result<LayoutOptions, KosmeoError> {
    let Some(engine) = engine else {
        return Ok(LayoutOptions::named(preset.unwrap_or("kosmeo"))?);
    };
    let kind = EngineKind::parse(engine)?;
    let options = LayoutOptions::named(preset.unwrap_or(kind.neutral().name()))?;
    if !kind.owns(options.preset) {
        return Err(KosmeoError::invalid(
            "engine",
            "the preset is drawn by another engine; give one of them",
        ));
    }
    Ok(options)
}

/// The dials from an object of term names to numbers; unset or `null` is none.
fn dials_of(value: &JsValue) -> Result<Vec<(Term, f32)>, KosmeoError> {
    if value.is_undefined() || value.is_null() {
        return Ok(Vec::new());
    }
    let wrong = || {
        KosmeoError::invalid(
            "dials",
            "dials is an object of term names to numbers from 0 to 1",
        )
    };
    if !value.is_object() {
        return Err(wrong());
    }
    object_keys(value)
        .iter()
        .map(|name| {
            let term: Term = name.parse()?;
            let dial = reflect_get(value, &JsValue::from_str(name))
                .ok()
                .and_then(|v| v.as_f64())
                .ok_or_else(wrong)?;
            // Checked before narrowing, so a dial just past 1 is not rounded into range
            if !(0.0..=1.0).contains(&dial) {
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "reported only; the value is refused"
                )]
                return Err(LayoutError::DialOutOfRange {
                    term: term.name(),
                    value: dial as f32,
                }
                .into());
            }
            #[allow(clippy::cast_possible_truncation, reason = "a dial is 0 to 1")]
            Ok((term, dial as f32))
        })
        .collect()
}

/// `chosen.tuning` as a JSON member (`,"tuning":{...}`), the keys set away from their default; empty when none is, so
/// a default run's result keeps its bytes.
fn tuned(tuning: &Tuning) -> String {
    let default = Tuning::default();
    let keys: Vec<String> = (0..TUNING.len())
        .filter(|&i| tuning.get(i) != default.get(i))
        .map(|i| format!("{}:{}", quoted(TUNING[i].0), tuning.get(i)))
        .collect();
    if keys.is_empty() {
        String::new()
    } else {
        format!(",\"tuning\":{{{}}}", keys.join(","))
    }
}

/// The tuning from an object of key names to numbers; unset or `null` is today's values.
fn tuning_of(value: &JsValue) -> Result<Tuning, KosmeoError> {
    let mut tuning = Tuning::default();
    if value.is_undefined() || value.is_null() {
        return Ok(tuning);
    }
    if !value.is_object() {
        return Err(KosmeoError::invalid(
            "tuning",
            "tuning is an object of key names to numbers",
        ));
    }
    for name in object_keys(value) {
        let number = reflect_get(value, &JsValue::from_str(&name))
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(f64::NAN);
        tuning.set(&name, number)?;
    }
    Ok(tuning)
}

/// An auto switch from `true`, `false`, `"auto"`, `"on"` or `"off"`; unset is `"auto"`.
fn switch_of(value: &JsValue, option: &'static str) -> Result<Switch, KosmeoError> {
    if value.is_undefined() || value.is_null() {
        return Ok(Switch::Auto);
    }
    if let Some(on) = value.as_bool() {
        return Ok(if on { Switch::On } else { Switch::Off });
    }
    let text = value.as_string().ok_or_else(|| {
        KosmeoError::invalid(
            option,
            &format!("{option} is true, false, \"auto\", \"on\" or \"off\""),
        )
    })?;
    Ok(Switch::parse(option, &text)?)
}

/// What auto chose, as JSON: `{ engine, place, leafStacking: { blockWidth } | null, subtreeRows: { bandWidth, reason } | null, hide: { reason } | null,
/// circle: { start, lift } | null, tree: { direction } | null, focus, grouped, budget: { units, planned, auto, cut } | null,
/// gravity: { value, auto } | null, start: { name, area, reason } | null, stopped: { early, fraction } | null }`. `hide` is `null` without hidden types.
fn chosen_json(
    chosen: &Chosen,
    reason: &str,
    hidden: bool,
    tuning: &str,
    (device, why): (&str, &str),
) -> String {
    let leaf = chosen
        .block_width
        .map_or("null".to_owned(), |w| format!("{{\"blockWidth\":{w}}}"));
    let bands = chosen.band_width.map_or("null".to_owned(), |w| {
        format!(
            "{{\"bandWidth\":{w},\"reason\":{}}}",
            quoted(chosen.band_reason.unwrap_or("auto"))
        )
    });
    let hide = if hidden {
        format!("{{\"reason\":{}}}", quoted(reason))
    } else {
        "null".to_owned()
    };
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
    let layering = chosen.layering.map_or("null".to_owned(), quoted);
    let focus = chosen.focus_node.map_or("null".to_owned(), |node| {
        format!(
            "{{\"node\":{node},\"rings\":{}}}",
            chosen.rings.unwrap_or(0)
        )
    });
    // The source names the input field it came from, so `node_type` reads as the option's JS name
    let grouped = chosen.group_source.map_or("null".to_owned(), |source| {
        let source = if source == "node_type" {
            "nodeType"
        } else {
            source
        };
        format!(
            "{{\"source\":{},\"groups\":{}}}",
            quoted(source),
            chosen.groups.unwrap_or(0)
        )
    });
    let budget = chosen.budget.map_or("null".to_owned(), |used| {
        format!(
            "{{\"units\":{},\"planned\":{},\"auto\":{},\"cut\":{}}}",
            used.units, used.planned, used.auto, used.cut
        )
    });
    let gravity = chosen.gravity.map_or("null".to_owned(), |used| {
        format!("{{\"value\":{},\"auto\":{}}}", used.value, used.auto)
    });
    let stopped = chosen.stopped.map_or("null".to_owned(), |fraction| {
        format!("{{\"early\":true,\"fraction\":{fraction}}}")
    });
    let start = chosen.start.map_or("null".to_owned(), |name| {
        format!(
            "{{\"name\":{},\"area\":{},\"reason\":{}}}",
            quoted(name),
            chosen.area.map_or("null".to_owned(), quoted),
            chosen.start_reason.map_or("null".to_owned(), quoted)
        )
    });
    let names = |list: &[&str]| list.iter().map(|g| quoted(g)).collect::<Vec<_>>().join(",");
    let goals = format!(
        "{{\"honoured\":[{}],\"fixed\":[{}],\"ignored\":[{}]}}",
        names(&chosen.goals.honoured),
        names(&chosen.goals.fixed),
        names(&chosen.goals.ignored)
    );
    // Only on runs that set them, so a default run's result keeps its bytes
    let restarts = chosen.restarts.map_or(String::new(), |[runs, kept]| {
        format!(",\"restarts\":{{\"runs\":{runs},\"kept\":{kept}}}")
    });
    let work = chosen
        .crossing_work
        .map_or(String::new(), |work| format!(",\"crossingWork\":{work}"));
    format!(
        "{{\"engine\":{},\"place\":{},\"leafStacking\":{leaf},\"subtreeRows\":{bands},\"hide\":{hide},\"circle\":{circle},\"tree\":{tree},\"layering\":{layering},\"focus\":{focus},\"grouped\":{grouped},\"budget\":{budget},\"gravity\":{gravity},\"start\":{start},\"stopped\":{stopped},\"goals\":{goals},\"drag\":{},\"device\":{},\"deviceReason\":{}{tuning}{restarts}{work}}}",
        quoted(chosen.engine),
        quoted(chosen.place),
        chosen.drag,
        quoted(device),
        quoted(why)
    )
}

/// A preset's goals, every term then `compactness`: `{ goal, value, status }`, `value` the preset's own weight or
/// compactness (weights `null` off the energy presets), `status` `"honoured"`, `"fixed"` or `"ignored"`. The name may be a 3D
/// name (`ball`), which implies `dimensions` 3; `dimensions` defaults to the name's.
///
/// # Errors
///
/// `UnknownPreset` for an unknown name, `InvalidOption` for `dimensions` other than 2 or 3, `Unsupported` for a preset
/// that refuses the dimensions, `EngineNotEnabled` for a preset of an engine this entry doesn't hold.
#[wasm_bindgen(js_name = presetDials)]
pub fn preset_dials(name: &str, dimensions: Option<u32>) -> Result<JsValue, KosmeoError> {
    let defaults = LayoutOptions::named(name)?;
    drawn(defaults.preset)?;
    let dimensions = match dimensions {
        None => defaults.dimensions,
        Some(2) => Dimensions::Two,
        Some(3) => Dimensions::Three,
        Some(_) => return Err(KosmeoError::invalid("dimensions", "dimensions is 2 or 3")),
    };
    let dials = kosmeo::preset_dials(defaults.preset, dimensions)?;
    let items: Vec<String> = dials
        .iter()
        .map(|d| {
            let value = d.value.map_or("null".to_owned(), |v| v.to_string());
            format!(
                "{{\"goal\":{},\"value\":{value},\"status\":{}}}",
                quoted(d.goal),
                quoted(d.status.name())
            )
        })
        .collect();
    Ok(json_parse(&format!("[{}]", items.join(","))))
}

/// The name a layout goes by in these dimensions, from its 2D or its 3D name: `layoutName("tree", 3)` is `"cone"`,
/// `layoutName("cone", 2)` is `"tree"`; a layout without a 3D name keeps its name.
///
/// # Errors
///
/// `UnknownPreset` for an unknown name, `InvalidOption` for `dimensions` other than 2 or 3, `EngineNotEnabled` for a
/// preset of an engine this entry doesn't hold.
#[wasm_bindgen(js_name = layoutName)]
pub fn layout_name(name: &str, dimensions: u32) -> Result<String, KosmeoError> {
    let dimensions = match dimensions {
        2 => Dimensions::Two,
        3 => Dimensions::Three,
        _ => return Err(KosmeoError::invalid("dimensions", "dimensions is 2 or 3")),
    };
    let preset = Preset::parse(name)?.0;
    drawn(preset)?;
    Ok(preset.name_in(dimensions).to_owned())
}

/// Every preset this entry draws as `{ name, name3d }`, `name3d` its 3D name or `null` where it keeps its name in 3D.
#[wasm_bindgen(js_name = presetNames)]
pub fn preset_names() -> JsValue {
    let items: Vec<String> = Preset::ALL
        .iter()
        .filter(|&&p| engine_feature(p).1)
        .map(|p| {
            let name3d = p.name_3d().map_or("null".to_owned(), quoted);
            format!("{{\"name\":{},\"name3d\":{name3d}}}", quoted(p.name()))
        })
        .collect();
    json_parse(&format!("[{}]", items.join(",")))
}

/// The refusal of a hidden type that no node or edge carries; `build_js.py` matches it to name the type.
const UNCARRIED: &str = "hide names a type that no node or edge carries";

/// `hide` as the engine takes it: the names resolved through `types`, each carried by some node or edge of `typed`
/// (the node types, the edge types).
fn hide_of(
    value: &JsValue,
    types: Option<&[String]>,
    typed: [Option<&[u32]>; 2],
) -> Result<Hide, KosmeoError> {
    let wrong = || {
        KosmeoError::invalid(
            "hide",
            "hide is null, \"auto\" or { node?, edge? } with type names or lists of them",
        )
    };
    if value.is_undefined() || value.is_null() {
        return Ok(Hide::None);
    }
    if let Some(text) = value.as_string() {
        return match text.as_str() {
            "auto" => Ok(Hide::Auto),
            _ => Err(wrong()),
        };
    }
    let index = |key: &str, name: &JsValue| -> Result<u32, KosmeoError> {
        let name = name.as_string().ok_or_else(|| {
            KosmeoError::invalid(
                "hide",
                &format!("hide.{key} is a type name or a list of them"),
            )
        })?;
        let at = types
            .and_then(|all| all.iter().position(|t| *t == name))
            .ok_or_else(|| {
                KosmeoError::invalid(
                    "hide",
                    &format!("hide.{key}: no type named {name:?} in types"),
                )
            })?;
        let at = u32::try_from(at).map_err(|_| KosmeoError::invalid("types", "too many types"))?;
        // A type nothing carries would hide nothing: most likely a typo. A static text, which the JS entries rethrow
        // naming the type (no format! here, for the module's size)
        if !typed[usize::from(key == "edge")].is_some_and(|all| all.contains(&at)) {
            return Err(KosmeoError::invalid("hide", UNCARRIED));
        }
        Ok(at)
    };
    // One name, or a list of them
    let indices = |key: &str| -> Result<Vec<u32>, KosmeoError> {
        let named = reflect_get(value, &JsValue::from_str(key)).map_err(|_| wrong())?;
        if named.is_undefined() || named.is_null() {
            Ok(Vec::new())
        } else if named.is_array() {
            object_keys(&named)
                .iter()
                .map(|at| {
                    let name = reflect_get(&named, &JsValue::from_str(at)).map_err(|_| wrong())?;
                    index(key, &name)
                })
                .collect()
        } else {
            Ok(vec![index(key, &named)?])
        }
    };
    let (node, edge) = (indices("node")?, indices("edge")?);
    Ok(if node.is_empty() && edge.is_empty() {
        Hide::None
    } else {
        Hide::Several { node, edge }
    })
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

fn pairs(values: Option<Vec<f32>>, what: &str) -> Result<Option<Vec<[f32; 2]>>, KosmeoError> {
    match values {
        Some(flat) if !flat.len().is_multiple_of(2) => Err(KosmeoError::invalid(
            what,
            &format!("{what} are pairs: an even number of values"),
        )),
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
    engine: &'static str,
    drags: bool,
    /// `chosen.tuning`'s JSON member, empty when no key is set away from its default.
    tuned: String,
    gives_levels: bool,
    /// `chosen.device`: `"gpu"` once a level ran there.
    device: &'static str,
    /// Why it ran where it did (`chosen.deviceReason`).
    device_reason: String,
}

#[wasm_bindgen]
impl Layout {
    /// Starts a layout of `node_count` nodes and `edges` as `[source, target]` pairs, flat, with `options` (pass
    /// `new Options()` for every default). The options are read, not taken over: reuse or `free()` them after.
    ///
    /// # Errors
    ///
    /// Throws a `KosmeoError` for an odd-length edge or caption array, an unknown preset, motion or hubs, a
    /// `resultBudget` that isn't a positive whole number, a `budget` that is neither `"auto"` nor a positive whole
    /// number (`OptionOutOfRange` for a number, `InvalidOption` for another type), bad input, or a layout not built yet. This is the only
    /// call that throws: once a layout starts, `step`, `progress` and `result` don't.
    #[wasm_bindgen(constructor)]
    pub fn new(node_count: u32, edges: &[u32], options: &Options) -> Result<Layout, KosmeoError> {
        let given = options.clone();
        if !edges.len().is_multiple_of(2) {
            return Err(KosmeoError::invalid(
                "edges",
                "edges are pairs: an even number of values",
            ));
        }
        // With names, every type index names one of them
        if let Some(types) = &given.types {
            for (option, typed) in [
                ("nodeType", &given.node_type),
                ("edgeType", &given.edge_type),
            ] {
                if let Some(&t) = typed.iter().flatten().find(|&&t| t as usize >= types.len()) {
                    return Err(LayoutError::OptionOutOfRange {
                        option,
                        value: f64::from(t),
                        range: "an index into types",
                    }
                    .into());
                }
            }
        }
        let hide = hide_of(
            &given.hide,
            given.types.as_deref(),
            [given.node_type.as_deref(), given.edge_type.as_deref()],
        )?;
        let input = GraphInput {
            caption: pairs(given.captions, "captions")?,
            size: given.size,
            node_type: given.node_type,
            edge_type: given.edge_type,
            group: given.group,
            edge_weights: given.edge_weights,
            edge_lengths: given.edge_lengths,
            ..GraphInput::new(node_count, edges.as_chunks::<2>().0.to_vec())
        };
        let defaults = named(given.preset.as_deref(), given.engine.as_deref())?;
        let dimensions = match given.dimensions {
            None => defaults.dimensions,
            // A 3D name is a 3D layout: `dimensions: 2` contradicts it
            Some(2) if defaults.dimensions == Dimensions::Three => {
                return Err(LayoutError::Unsupported {
                    option: "dimensions",
                    layout: defaults.preset.name_in(Dimensions::Three),
                }
                .into());
            }
            Some(2) => Dimensions::Two,
            Some(3) => Dimensions::Three,
            Some(_) => return Err(KosmeoError::invalid("dimensions", "dimensions is 2 or 3")),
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
            Some(_) => {
                return Err(KosmeoError::invalid(
                    "resultBudget",
                    "resultBudget is a positive whole number",
                ));
            }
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
            budget: budget_of(&given.budget)?,
            result_budget,
            project: given.project.unwrap_or(defaults.project),
            push_cap: given.push_cap,
            clear_overlaps: match given.clear_overlaps {
                Some(true) => Switch::On,
                Some(false) => Switch::Off,
                None => Switch::Auto,
            },
            measures: given.measures,
            hubs: given
                .hubs
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.hubs),
            cluster_separation: given
                .cluster_separation
                .unwrap_or(defaults.cluster_separation),
            gravity: gravity_of(&given.gravity)?,
            gravity_grows: given.gravity_grows.unwrap_or(defaults.gravity_grows),
            edge_weight_power: given
                .edge_weight_power
                .unwrap_or(defaults.edge_weight_power),
            pack: pack_of(&given.pack)?,
            dials: dials_of(&given.dials)?,
            tuning: tuning_of(&given.tuning)?,
            restarts: given.restarts.unwrap_or(defaults.restarts),
            theta: given.theta.unwrap_or(defaults.theta),
            device: given
                .device
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.device),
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
            place: given
                .place
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.place),
            tree_style: given
                .tree_style
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.tree_style),
            start: match given.start.as_deref() {
                Some(name) => name.parse()?,
                None => defaults.start,
            },
            layering: given
                .layering
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.layering),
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
            main_node: given.main_node.or(defaults.main_node),
            ring_weight: given.ring_weight.or(defaults.ring_weight),
            group_weight: given.group_weight.or(defaults.group_weight),
            focus_rings: given
                .focus_rings
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.focus_rings),
            frame: match (given.frame_width, given.frame_height) {
                (Some(width), Some(height)) => Some([width, height]),
                (None, None) => None,
                _ => {
                    return Err(KosmeoError::invalid(
                        "frameWidth",
                        "frameWidth and frameHeight go together",
                    ));
                }
            },
            ..defaults
        };
        let run = kosmeo::create_layout(&input, &options)?;
        let engine = kosmeo::engine_for(&input, &options);
        Ok(Self {
            run,
            done: false,
            types: given.types.unwrap_or_default(),
            engine,
            drags: kosmeo::drags(&options, node_count),
            tuned: tuned(&options.tuning),
            // With edge lengths `kosmeo` keeps the exact engine, and `stress` its descent
            gives_levels: input.edge_lengths.is_none()
                && kosmeo::gives_levels(&options, node_count),
            device: "cpu",
            device_reason: match options.device {
                Device::Cpu => "asked",
                Device::Auto | Device::Gpu => "unsupported",
            }
            .to_owned(),
        })
    }

    /// Whether the layout takes `drag` and `release` (`classic` in 2D, an energy preset drawn by it included, with or
    /// without `hide`), as `result().chosen.drag` reports it: known before the first pointer move.
    #[wasm_bindgen(getter, js_name = canDrag)]
    pub fn can_drag(&self) -> bool {
        self.drags
    }

    /// Holds `node` at `x`, `y` in the coordinates being drawn (`positions()` before done, `result()` after) and
    /// lets the graph follow: every later frame and the result show it there, and it stays pinned there until
    /// `release(node, true)`. On a done layout the nodes near it relax again, so `step` returns `false` until they
    /// settle; `progress().fraction` stays 1.
    ///
    /// # Errors
    ///
    /// Throws a `KosmeoError`: `Unsupported` where the layout doesn't drag (see `canDrag`), `OptionOutOfRange` for a
    /// node past the last or a coordinate that isn't finite.
    #[wasm_bindgen(js_name = drag)]
    pub fn drag_node(&mut self, node: u32, x: f32, y: f32) -> Result<(), KosmeoError> {
        self.run.drag(node, x, y)?;
        self.done = false;
        Ok(())
    }

    /// Ends a drag of `node`: it stays pinned where it was dragged, or with `unpin` is free again (a pin from
    /// `pinned` too), and the nodes near it relax again. A node neither dragged nor pinned is left as it is.
    ///
    /// # Errors
    ///
    /// As `drag`.
    pub fn release(&mut self, node: u32, unpin: Option<bool>) -> Result<(), KosmeoError> {
        self.run.release(node, unpin.unwrap_or(false))?;
        self.done = false;
        Ok(())
    }

    /// The engine that runs the layout, as `result().chosen.engine` names it: `"energy"` (`step(1)` is one annealing
    /// move), `"force"` (`step(1)` is one force iteration) or `"layered"` (placed at create).
    #[wasm_bindgen(getter, unchecked_return_type = "\"energy\" | \"force\" | \"layered\"")]
    pub fn engine(&self) -> String {
        self.engine.to_owned()
    }

    /// Runs up to `n` steps; returns `true` once the layout is done.
    pub fn step(&mut self, n: u32) -> bool {
        self.done = self.run.step(n).done;
        self.done
    }

    /// Ends the run where it stands, for a caller that stops it early (on its own clock, say): the run takes its last
    /// scale step and is done, `positions()` and `result()` give the finished, clean layout of the work done, and
    /// `result().chosen.stopped` reports `{ early: true, fraction }`. From 50 nodes `kosmeo` returns its `classic`
    /// start instead when that crosses less. A run nobody stops gives the same bytes on every machine; a stopped one
    /// depends on when it was stopped. On a done run it does nothing.
    pub fn finish(&mut self) {
        self.run.finish();
        self.done = self.run.step(0).done;
    }

    /// Whether the run hands out levels, so a GPU can run them.
    #[wasm_bindgen(getter, js_name = givesLevels, skip_typescript)]
    pub fn gives_levels(&self) -> bool {
        self.gives_levels
    }

    /// Why the run is where it is, for `chosen.deviceReason`.
    #[wasm_bindgen(js_name = setDeviceReason, skip_typescript)]
    pub fn set_device_reason(&mut self, reason: String) {
        self.device_reason = reason;
    }

    /// The level the run is about to start, or the next batches of a descent, for the GPU driver, in the words of
    /// [`job_words`] or [`descent_words`]; `undefined` when it stays here. A `step` before `giveLevel` starts a level
    /// again here.
    #[wasm_bindgen(js_name = takeLevel, skip_typescript)]
    pub fn take_level(&mut self, at_least: u32) -> Option<Vec<u32>> {
        let job = self.run.take_level(at_least)?;
        Some(match &job {
            Job::Level(job) => job_words(job),
            Job::Descent(job) => descent_words(job),
        })
    }

    /// Shows a taken level as it stands: a number per axis and node, and the units of each iteration so far (two words each).
    #[wasm_bindgen(js_name = levelFrame, skip_typescript)]
    pub fn level_frame(&mut self, positions: &[i32], costs: &[u32]) {
        self.run.level_frame(positions, &wides(costs));
    }

    /// Takes a level back, in the words of [`run_of`]; false for words that aren't a run of it, and the next `step`
    /// starts the level again here. Ask for the next level before the next `step`, which would start it here.
    #[wasm_bindgen(js_name = giveLevel, skip_typescript)]
    pub fn give_level(&mut self, words: &[u32]) -> bool {
        let taken = run_of(words).is_some_and(|run| self.run.give_level(&run));
        if taken {
            self.device = "gpu";
        }
        taken
    }

    /// How far the run is: `{ fraction, iterations, expectedIterations, level, levels }`. `fraction` climbs from 0 to
    /// exactly 1 once `step` returns `true`: work units done over units planned, never time. `expectedIterations`
    /// follows the plan when the engine knows it, else `null`; `level` and `levels` are the force engine's (the
    /// coarsest is 0).
    #[wasm_bindgen(
        unchecked_return_type = "{ fraction: number; iterations: number; expectedIterations: number | null; level: number; levels: number }"
    )]
    pub fn progress(&self) -> JsValue {
        let progress = self.run.progress();
        let object = json_parse("{}");
        let expected = progress
            .expected_iterations
            .map_or(JsValue::NULL, |e| JsValue::from_f64(f64::from(e)));
        for (key, value) in [
            ("fraction", JsValue::from_f64(f64::from(progress.fraction))),
            (
                "iterations",
                JsValue::from_f64(f64::from(progress.iterations)),
            ),
            ("expectedIterations", expected),
            ("level", JsValue::from_f64(f64::from(progress.level))),
            ("levels", JsValue::from_f64(f64::from(progress.levels))),
        ] {
            reflect_set(&object, &JsValue::from_str(key), &value);
        }
        object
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
            angular_resolution: result.measures.angular_resolution,
            spread: result.measures.spread,
            partial: result.measures.partial,
            missed: result
                .missed
                .iter()
                .map(|m| format!("{:?}: {}", m.goal, m.count))
                .collect(),
            layer: result.layer,
            opacity: result.opacity,
            derived: result.derived.into_iter().flatten().collect(),
            group_bounds: result.group_bounds,
            group: result.group,
            chosen_json: chosen_json(
                &result.chosen,
                result.drawn_reason,
                !result.hidden.is_empty(),
                &self.tuned,
                (self.device, &self.device_reason),
            ),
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

/// 64-bit values from two words each, the low one first.
fn wides(words: &[u32]) -> Vec<u64> {
    let pairs = words.as_chunks::<2>().0.iter();
    pairs
        .map(|w| u64::from(w[0]) | u64::from(w[1]) << 32)
        .collect()
}

/// A level as one array, which the GPU driver cuts into its buffers: the node count, the lengths of `neighbours`,
/// `pulls` and `constants`, the axes, then `constants`, `offsets`, `neighbours`, `pulls`, `node` and `start`.
fn job_words(job: &LevelJob) -> Vec<u32> {
    #[allow(clippy::cast_possible_truncation, reason = "indexed by u32")]
    let mut words = vec![
        job.node.len() as u32,
        job.neighbours.len() as u32,
        job.pulls.len() as u32,
        job.constants.len() as u32,
        job.axes,
    ];
    words.extend(&job.constants);
    words.extend(&job.offsets);
    words.extend(&job.neighbours);
    words.extend(&job.pulls);
    words.extend(job.node.as_flattened());
    words.extend(job.start.iter().map(|x| x.cast_unsigned()));
    words
}

/// Batches of a descent as one array: the node count, the lengths of `batches`, `pairs` and `shares`, the axes plus 8,
/// the unit and the pivots' number, then `batches`, `pivots`, `distances`, `pairs`, `shares` and `start`.
fn descent_words(job: &DescentJob) -> Vec<u32> {
    #[allow(clippy::cast_possible_truncation, reason = "indexed by u32")]
    let mut words = vec![
        job.start.len() as u32 / job.axes,
        job.batches.len() as u32,
        job.pairs.len() as u32,
        job.shares.len() as u32,
        job.axes + 8,
        job.unit,
        job.pivots.len() as u32,
    ];
    words.extend(job.batches.as_flattened());
    words.extend(&job.pivots);
    words.extend(&job.distances);
    words.extend(job.pairs.as_flattened());
    words.extend(&job.shares);
    words.extend(job.start.iter().map(|x| x.cast_unsigned()));
    words
}

/// A level or batches of a descent that ran elsewhere, from one array: the node count, the iterations, 1 if it settled plus 2 if its state
/// follows plus 4 times its axes, then as two words each the energy, speed and efficiency and every iteration's units, then per node its
/// position, and with the state its force (two words per axis), rest and convergence. `None` when the length is wrong.
fn run_of(words: &[u32]) -> Option<LevelRun> {
    fn signed(words: &[u32]) -> Vec<i32> {
        words.iter().map(|w| w.cast_signed()).collect()
    }
    let (head, rest) = words.split_at_checked(9)?;
    let (nodes, iterations) = (head[0] as usize, head[1] as usize);
    let (state, axes) = (head[2] & 2 == 2, (head[2] >> 2) as usize);
    if !(2..=3).contains(&axes) {
        return None;
    }
    let per_node = if state { 4 * axes + 1 } else { axes };
    let costs = iterations.checked_mul(2)?;
    if rest.len() != nodes.checked_mul(per_node)?.checked_add(costs)? {
        return None;
    }
    let (costs, rest) = rest.split_at(costs);
    let (positions, rest) = rest.split_at(axes * nodes);
    let totals = wides(&head[3..]);
    Some(LevelRun {
        positions: signed(positions),
        costs: wides(costs),
        energy_q16: totals[0],
        settled: head[2] & 1 == 1,
        state: state.then(|| {
            let (force, rest) = rest.split_at(2 * axes * nodes);
            let (left, convergence) = rest.split_at(axes * nodes);
            LevelState {
                force: wides(force).iter().map(|f| f.cast_signed()).collect(),
                rest: signed(left),
                convergence: convergence.to_vec(),
                speed: totals[1],
                efficiency: totals[2],
            }
        }),
    })
}

/// A projected layout.
#[wasm_bindgen(js_name = "LayoutResult", getter_with_clone)]
pub struct Finished {
    /// `dimensions` floats per node.
    pub positions: Vec<f32>,
    /// Edge crossings; an estimate where `partial` is true.
    pub crossings: u32,
    /// Node boxes that overlap; those found so far where `partial` is true.
    pub clash: u32,
    /// 2D: the smallest angle between two edges of a node over the even share of its degree (360 degrees over its
    /// neighbours), the mean over the nodes with two neighbours or more: 0 to 1, higher is better. 0 in 3D.
    #[wasm_bindgen(js_name = angularResolution)]
    pub angular_resolution: f32,
    /// How uneven edge lengths are: their standard deviation over their mean, 0 when all are equally long.
    pub spread: f32,
    /// Whether `resultBudget` ran out while measuring, as on large graphs: `crossings` is then an estimate and `clash` a
    /// lower bound.
    pub partial: bool,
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
    /// The preset that drew the layout: the one asked for, or the one it was routed to (`springs` from `exactBelow`
    /// nodes, and with `detail: "fast"` the other energy presets but `focus` and `grouped`, are drawn as `"classic"`).
    #[wasm_bindgen(js_name = drawnAs)]
    pub drawn_as: String,
    /// Why it was drawn as another preset; empty when it wasn't.
    #[wasm_bindgen(js_name = drawnReason)]
    pub drawn_reason: String,
    group: Option<Vec<u32>>,
    hidden_json: Option<String>,
    candidates_json: String,
    hidden_types_json: String,
    chosen_json: String,
}

#[wasm_bindgen(js_class = "LayoutResult")]
impl Finished {
    /// With `hide`, the hidden type, the first of `hiddenTypes` when there are several: `{ kind: "node" | "edge", type,
    /// score, hiddenNodes, eligible, candidates: [{ kind, type, score, hiddenNodes, eligible }] }`, `type` the name from `types`; `null` when nothing is hidden. A plain object, so it posts
    /// from a worker as is.
    #[wasm_bindgen(getter)]
    pub fn hidden(&self) -> JsValue {
        self.hidden_json
            .as_deref()
            .map_or(JsValue::NULL, json_parse)
    }

    /// `grouped`: per node, its group number, the index of its box in `groupBounds`; `null` for the other presets.
    #[wasm_bindgen(getter, unchecked_return_type = "Uint32Array | null")]
    pub fn group(&self) -> JsValue {
        self.group.as_deref().map_or(JsValue::NULL, uint32_array)
    }

    /// With `hide: "auto"`: every type scored, best first, each `{ kind, type, score, hiddenNodes, eligible }`; also when
    /// nothing was hidden. Empty otherwise.
    #[wasm_bindgen(getter, js_name = hideCandidates)]
    pub fn hide_candidates(&self) -> JsValue {
        json_parse(&self.candidates_json)
    }

    /// Every hidden type, each `{ kind, type, score, hiddenNodes, eligible }`: the node types, then the edge types, each
    /// in the order given. Empty when nothing is hidden.
    #[wasm_bindgen(getter, js_name = hiddenTypes)]
    pub fn hidden_types(&self) -> JsValue {
        json_parse(&self.hidden_types_json)
    }

    /// What the automatic settings chose, to read or to pin for a reproducible run: `{ engine: "energy" |
    /// "force" | "layered", leafStacking: { blockWidth } | null (0: no blocks), subtreeRows: { bandWidth, reason: "wide" | "auto" | "on" } |
    /// null, hide: { reason } | null, circle: { start, lift } | null, tree: { direction } | null, focus:
    /// { node, rings } | null, grouped: { source: "group" | "nodeType" | "communities", groups } | null, budget: {
    /// units, planned, auto, cut } | null, gravity: { value, auto } | null, start: { name, area, reason } | null,
    /// layering: "longest-path" | "breadth" | null, stopped: { early, fraction } | null, goals: { honoured, fixed,
    /// ignored }, device: "cpu" | "gpu", deviceReason: "asked" | "size" | "speed" | "unavailable" | "unsupported",
    /// crossingWork? }`.
    /// Each part is set by the layouts it applies to; `budget` by the iterative ones: the units spent (exact), the
    /// units planned, whether the budget was `"auto"`, and whether the budget, not convergence, ended the run;
    /// `gravity` by `classic`: the gravity it ran with and whether it was `"auto"`; `start` by the energy presets: the
    /// start (`"planar"`, `"classic"`, `"pivot"`, ...), the area mode (`"schedule"`, `"one"` or `"floor"`) and, with
    /// `start: "auto"`, why (`"size"` or `"forest"`; else `null`); `stopped` by a run ended early with `finish()`: the
    /// share of its planned work it ran; `layering` by `layered` and `stack`: how nodes were put on layers; `goals`
    /// always: the goals the options set (terms with a dial or weight, then `compactness`), by what the drawing layout
    /// does with each; `crossingWork` only by an energy run that counts crossings, in 2D under `budget: "auto"`: the
    /// work a move did on average, in grid entries looked at and node pairs compared, the units of the cap that cuts it.
    #[wasm_bindgen(getter)]
    pub fn chosen(&self) -> JsValue {
        json_parse(&self.chosen_json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_crosses_as_words() {
        let job = LevelJob {
            axes: 2,
            offsets: vec![0, 1, 2],
            neighbours: vec![1, 0],
            pulls: Vec::new(),
            node: vec![[1, 2, 3], [4, 5, 6]],
            start: vec![-1, 7, 8, 9],
            constants: vec![20, 21],
        };
        #[rustfmt::skip]
        let want = [2, 2, 0, 2, 2, 20, 21, 0, 1, 2, 1, 0, 1, 2, 3, 4, 5, 6, u32::MAX, 7, 8, 9];
        assert_eq!(job_words(&job), want);
        let job = DescentJob {
            axes: 2,
            unit: 64,
            batches: vec![[0, 0, 1, 2, 3], [1, 4, 5, 6, 7]],
            pivots: vec![1],
            distances: vec![1 << 16],
            pairs: vec![[0, 1, 0]],
            shares: vec![9, 10, 11],
            start: vec![-1, 7, 8, 9],
        };
        #[rustfmt::skip]
        let want = [
            2, 2, 1, 3, 10, 64, 1, 0, 0, 1, 2, 3, 1, 4, 5, 6, 7, 1, 1 << 16, 0, 1, 0, 9, 10, 11, u32::MAX, 7, 8, 9,
        ];
        assert_eq!(descent_words(&job), want);
        // One node after two iterations, with its state
        #[rustfmt::skip]
        let words = [
            1, 2, 11, 5, 1, 6, 0, 7, 0, 10, 0, 11, 2, u32::MAX, 4, 12, 0, u32::MAX, u32::MAX, 13, 14, 15,
        ];
        let run = LevelRun {
            positions: vec![-1, 4],
            costs: vec![10, 11 + (2 << 32)],
            energy_q16: 5 + (1 << 32),
            settled: true,
            state: Some(LevelState {
                force: vec![12, -1],
                rest: vec![13, 14],
                convergence: vec![15],
                speed: 6,
                efficiency: 7,
            }),
        };
        assert_eq!(run_of(&words), Some(run));
        for cut in 0..words.len() {
            assert_eq!(run_of(&words[..cut]), None, "{cut} words");
        }
        assert_eq!(run_of(&[u32::MAX; 40]), None);
        // The same in space, at its end and with a state; the words of a plane's run are none of one
        let mut words = words.to_vec();
        words[2] = 1 | 3 << 2;
        assert_eq!(run_of(&words), None);
        let ended = run_of(&words[..16]).expect("three numbers for its node");
        assert_eq!((ended.positions, ended.state), (vec![-1, 4, 12], None));
        words[2] |= 2;
        words.extend([16, 17, 18, 19]);
        let run = run_of(&words).expect("13 words for its node");
        let state = run.state.expect("with its state");
        assert_eq!(run.positions, [-1, 4, 12]);
        assert_eq!(
            state.force,
            [
                i64::from(u32::MAX) << 32,
                (13 << 32) + i64::from(u32::MAX),
                (15 << 32) + 14
            ]
        );
        assert_eq!(
            (state.rest, state.convergence),
            (vec![16, 17, 18], vec![19])
        );
    }

    /// `kosmeo/entries` (entries.ts, shipped as entries.js) names the engine entry of every preset and 3D name as
    /// `Preset::engine` does: `islands` runs classic 3D, but the energy crate builds it, so `kosmeo/energy` draws it.
    #[test]
    fn entry_of_follows_the_presets_engines() {
        let listed: Vec<(&str, &str)> = include_str!("../entries.ts")
            .lines()
            .filter_map(|line| {
                let (name, entry) = line.trim().strip_suffix("\",")?.split_once(": \"")?;
                Some((name, entry))
            })
            .collect();
        let mut expected: Vec<(&str, &str)> = Preset::ALL
            .iter()
            .flat_map(|&p| {
                [Some(p.name()), p.name_3d()]
                    .into_iter()
                    .flatten()
                    .map(move |name| (name, p.engine().name()))
            })
            .collect();
        assert_eq!(Preset::ALL.len(), 12);
        let mut sorted = listed.clone();
        sorted.sort_unstable();
        expected.sort_unstable();
        assert_eq!(sorted, expected);
    }

    /// entries.d.ts's `PresetName` lists every preset and 3D name, so a typed `preset` takes no other.
    #[test]
    fn preset_name_lists_every_name() {
        let declared = include_str!("../entries.d.ts");
        let union = declared
            .split_once("export type PresetName =")
            .and_then(|(_, rest)| rest.split_once(';'))
            .map(|(union, _)| union)
            .expect("entries.d.ts declares PresetName");
        let mut typed: Vec<&str> = union
            .split('|')
            .map(|name| name.trim().trim_matches('"'))
            .filter(|name| !name.is_empty())
            .collect();
        let mut expected: Vec<&str> = Preset::ALL
            .iter()
            .flat_map(|&p| [Some(p.name()), p.name_3d()].into_iter().flatten())
            .collect();
        typed.sort_unstable();
        expected.sort_unstable();
        assert_eq!(typed, expected);
    }
}
