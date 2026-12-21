//! # kosmeo-python
//!
//! The Python face of kosmeo, published to PyPI as `kosmeo`: this native module is `kosmeo._kosmeo`, re-exported by
//! the `kosmeo` package (`python/kosmeo`), which adds the networkx and igraph adapters. The lab calls it to run the
//! engine on its test set (`lab/iterate.py --engine rust`).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use layout::{
    Device, Dimensions, EngineKind, Field, GraphInput, HiddenType, Hide, LayoutError,
    LayoutOptions, Measures, Preset, Start, Switch, TUNING, Term, Tuning, WorkBudget,
};
use pyo3::exceptions::{PyNotImplementedError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt};

/// `error` as Python raises it: `NotImplementedError` for what isn't built, enabled or supported, `ValueError` for the
/// rest, each with `code` (the Rust variant's name) and `detail` (its values, a dict).
fn to_py(error: LayoutError) -> PyErr {
    let raised = match error {
        LayoutError::NotImplemented { .. }
        | LayoutError::EngineNotEnabled { .. }
        | LayoutError::Unsupported { .. } => PyNotImplementedError::new_err(error.to_string()),
        _ => PyValueError::new_err(error.to_string()),
    };
    coded(raised, error.code(), &error.fields())
}

/// A `ValueError` for an option of the wrong shape or type, with code `InvalidOption` and the option in `detail`.
fn invalid(option: &str, message: String) -> PyErr {
    coded(
        PyValueError::new_err(message),
        "InvalidOption",
        &[("option", Field::Text(option.to_owned()))],
    )
}

/// `raised` with its `code` and `detail` attributes set.
fn coded(raised: PyErr, code: &str, fields: &[(&str, Field)]) -> PyErr {
    Python::attach(|py| {
        let set = {
            let value = raised.value(py);
            let detail = PyDict::new(py);
            fields
                .iter()
                .try_for_each(|(key, field)| match field {
                    Field::Number(x) => detail.set_item(key, x),
                    Field::Text(text) => detail.set_item(key, text),
                })
                .and_then(|()| value.setattr("code", code))
                .and_then(|()| value.setattr("detail", detail))
        };
        match set {
            Ok(()) => raised,
            Err(other) => other,
        }
    })
}

/// The steps between two `on_progress` calls, as many as `layout` takes per call.
const STEP_BATCH: u32 = 1000;

/// `{name: value}` as `(term, value)` pairs; an unknown name is a `ValueError`.
fn terms(by_name: Option<BTreeMap<String, f32>>) -> PyResult<Vec<(Term, f32)>> {
    by_name
        .unwrap_or_default()
        .into_iter()
        .map(|(name, value)| Ok((name.parse::<Term>().map_err(to_py)?, value)))
        .collect()
}

/// A tuning key's snake_case name (`drag_hops`) as the table spells it (`dragHops`), and back.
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

fn snake(name: &str) -> String {
    name.chars()
        .flat_map(|c| {
            let lower = c.to_ascii_lowercase();
            (c != lower).then_some('_').into_iter().chain([lower])
        })
        .collect()
}

/// The tuning from a dict of snake_case key names to numbers; `None` is today's values.
fn tuning_of(by_name: Option<BTreeMap<String, Bound<'_, PyAny>>>) -> PyResult<Tuning> {
    let mut tuning = Tuning::default();
    for (name, value) in by_name.unwrap_or_default() {
        // A bool would extract as 0 or 1
        let value = match value.extract::<f64>() {
            Ok(number) if !value.is_instance_of::<PyBool>() => number,
            _ => return Err(invalid(&name, format!("tuning {name:?} is a number"))),
        };
        // Only the exact snake_case of a key: `drag__hops` would camel to `dragHops` too, and `dragHops` is the
        // table's own name, so both stay unknown
        let exact = snake(&camel(&name)) == name;
        let key = if exact { camel(&name) } else { name.clone() };
        let set = if exact {
            tuning.set(&key, value)
        } else {
            Err(LayoutError::OptionOutOfRange {
                option: "tuning",
                value,
                range: "a key of the tuning table",
            })
        };
        // The table's names are camelCase; Python reports the snake_case name it was given, and names an unknown key
        // where the core reports only `tuning`
        set.map_err(|error| {
            let mut fields = error.fields();
            for (field, text) in &mut fields {
                if let ("option", Field::Text(option)) = (*field, text)
                    && (*option == key || *option == "tuning")
                {
                    option.clone_from(&name);
                }
            }
            let text = error
                .to_string()
                .replace(&key, &name)
                .replace("`tuning`", &format!("`{name}`"));
            coded(PyValueError::new_err(text), error.code(), &fields)
        })?;
    }
    Ok(tuning)
}

/// `None` (the preset's), `"preset"`, `"auto"`, `"spectral"`, `"planar"`, `"pivot"`, or a list of points of `width`
/// values.
fn start(given: Option<&Bound<'_, PyAny>>, width: usize) -> PyResult<Start> {
    let Some(given) = given else {
        return Ok(Start::Preset);
    };
    if let Ok(name) = given.extract::<String>() {
        return name.parse().map_err(to_py);
    }
    Ok(Start::Given(rows::<f32>(given, "start", width)?))
}

/// [`rows`] of two values, as pairs.
fn pairs<T>(given: &Bound<'_, PyAny>, option: &str) -> PyResult<Vec<[T; 2]>>
where
    T: Copy + for<'a, 'py> FromPyObject<'a, 'py, Error = PyErr>,
{
    Ok(rows(given, option, 2)?.as_chunks::<2>().0.to_vec())
}

/// The values of any iterable of `width`-item iterables, flattened: tuples, lists (as JSON loads them and as a
/// result's `positions` come back) or numpy rows.
fn rows<T>(given: &Bound<'_, PyAny>, option: &str, width: usize) -> PyResult<Vec<T>>
where
    T: for<'a, 'py> FromPyObject<'a, 'py, Error = PyErr>,
{
    let mut flat = Vec::new();
    for item in given.try_iter()? {
        let wrong = || {
            invalid(
                option,
                format!("each item of {option} must hold {width} values"),
            )
        };
        let before = flat.len();
        for one in item?.try_iter().map_err(|_| wrong())?.take(width + 1) {
            flat.push(one?.extract().map_err(|error: PyErr| {
                invalid(
                    option,
                    format!("an item of {option} holds a value it can't take: {error}"),
                )
            })?);
        }
        if flat.len() - before != width {
            return Err(wrong());
        }
    }
    Ok(flat)
}

fn measures_dict<'py>(py: Python<'py>, m: &Measures) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    for (key, value) in [
        ("crossings", f64::from(m.crossings)),
        ("min_cross_angle", f64::from(m.min_cross_angle)),
        ("median_cross_angle", f64::from(m.median_cross_angle)),
        ("shallowness", f64::from(m.shallowness)),
        ("clash", f64::from(m.node_overlaps)),
        ("node_edge", f64::from(m.node_edge)),
        ("edge_edge", f64::from(m.edge_edge)),
        ("label", f64::from(m.caption)),
        ("angle", f64::from(m.angle)),
        ("angular_resolution", f64::from(m.angular_resolution)),
        ("stress", f64::from(m.stress)),
        ("spread", f64::from(m.spread)),
        ("area", f64::from(m.area)),
        ("box_area", f64::from(m.box_area)),
        ("g_max", f64::from(m.g_max)),
        ("outside", f64::from(m.outside)),
        ("length_sum", f64::from(m.length_sum)),
        ("length_mean", f64::from(m.length_mean)),
        ("length_sq", f64::from(m.length_sq)),
        ("centre", f64::from(m.centre)),
        ("sibling", f64::from(m.sibling)),
        ("steps", f64::from(m.steps)),
        ("partial", f64::from(u8::from(m.partial))),
    ] {
        dict.set_item(key, value)?;
    }
    Ok(dict)
}

/// Lays out `node_count` nodes and `edges` as `(source, target)` pairs. Without `preset`, the layout is
/// `kosmeo`, or with `engine` (`"energy"`, `"force"` or `"layered"`) that engine's neutral preset (`kosmeo`, `classic`,
/// `layered`); a preset with an `engine` must be that engine's. `classic` is the classic force-directed look, and a 3D name
/// (`ball`) is an alias in 3D. Options set here win over the
/// preset's: `dials` and `term_weights` by term name, `compactness`, and `start` (`"preset"`, `"auto"`, `"spectral"`, `"planar"`, `"pivot"` or a
/// list of points, `(x, y)` or in 3D `(x, y, z)`; `chosen["start"]` is `{"name", "area", "reason"}` on the energy presets, `reason` `None` unless
/// `"auto"`). Returns a dict: `positions`
/// (a list of `(x, y)`), `measures`, `target` and `floor` (L² per node) and `missed` (a list of `(goal, count)`).
/// Also: `size` (each node's radius), `edge_length`, `motion` (`"fast"` or `"smooth"`), `max_iterations` and
/// `result_budget` (candidate checks for the result's projection and measures). `budget`: `"auto"` (the default) or a
/// positive int of work units, the same on every machine: force evaluations on `classic` and `multilevel` (`"auto"` is
/// 92,000,000, about a 9,001-node run; a force run may pass a number by the one iteration that crossed it), annealing
/// moves on the energy presets (`"auto"` keeps their schedule up to a cap on its counted work); `tree`, `layered`,
/// `radial`, `balloon` and `circle`, placed at once, refuse a number. The
/// result's `chosen["budget"]` is `{"units", "planned", "auto", "cut"}`, or `None` for those layouts; an energy
/// run that counts crossings, in 2D under `"auto"`, adds `chosen["crossing_work"]`, the work a move did on average.
/// `clear_overlaps`: the node overlaps the finish leaves are cleared on every preset, the layout growing and boxes
/// pushed apart; with a `frame` it is an uncapped push, unless `push_cap` is set. Unset, as `False`, except on
/// `kosmeo`'s coarse path, which clears them.
/// A warm start (`classic` and `multilevel`): `previous`
/// (each node's `(x, y)`, or `(x, y, z)` in 3D, NaN for a new node; a result's `positions` pass back as they are), `pinned` (per node, `True` keeps its position), `anchor` (the node
/// being expanded; new nodes start in rings around it) and `move_kind` (`"change"`, a mean move of at most 0.5 edge
/// lengths, or `"hide"`, 1.5); `multilevel` takes `previous` only with `pinned`. `stress` takes `previous` with
/// `pinned` too, with its own term weights, no anchor and no move cap. `place` (`classic` in 2D): `"all"` (the default) or `"new"`, which keeps every node with
/// a previous position exactly still and places only the others; `chosen["place"]` reports it. `tree_style` (`tree` only): `"compact"` (the default: each node aligned with a median neighbour, rows packed) or `"tidy"`.
/// `layering` (`layered` and `stack`): `"auto"` (the default: `"breadth"` when more than a tenth of the edges close
/// cycles, else `"longest-path"`), `"longest-path"` or `"breadth"`, reported in `chosen["layering"]`.
/// `dimensions` (2 or 3; positions are then triples). Types: `types` (names), `node_types` and `edge_types` (indices
/// into them), `group` (per node, for `grouped`). `hide` (2.5D, on `kosmeo`, `classic`, `multilevel`, `stress` and `springs`: the graph laid out without the types, then `classic` places them underneath; in 3D one band behind, with `previous` too, of three coordinates a node): `None`, `"auto"` (one type) or `{"node": name, "edge": name}`, each a name or a list of names; `most_hidden_nodes` and `most_hidden_edges` (shares from 0 to 1, 0.5 by default: the most of the nodes and edges a type `"auto"` picks may hide);
/// `derived_cap`. Automatic choices, each `"auto"` by default and reported in the result's `chosen`: `leaf_stacking`
/// (`tree` and `radial`: leaves in blocks of short rows; `True`, `False` or `"auto"`) with `block_width`, `subtree_rows` (`tree`: a root's subtrees in bands; `"auto"` by default, always banded past 4:1; `chosen["subtree_rows"]["reason"]` is `"wide"`, `"auto"` or `"on"`) with `band_width`, `detail`
/// (`"auto"`, `"full"` or `"fast"`) with `exact_below`, `simplex_up_to`, `equal_swaps_up_to`, `x_simplex_up_to`, `sift_up_to`, `circle_start` and `tree_direction`; `circle_lift` (`circle`: lift skimmed nodes off the ring, `False` by default). `focus_rings` (`focus` only): `"hops"`, `"degree"` or `"pagerank"`; `chosen` reports `focus` (`{"node", "rings"}`) and `grouped` (`{"source": "group", "node_type" or "communities", "groups"}`), or `None`. The dict also holds `layer`,
/// `opacity`, `derived` (a list of `(a, b, via)`), `hidden` (the first hidden type and the candidates, or `None`) and
/// `group_bounds`, `hide_candidates` and `hidden_types` (lists of the same dicts; `hidden_types` has every hidden type), and `drawn_as` with `drawn_reason`
/// (the preset that drew the layout, and why when it isn't the one asked for). `main_node`: the middle of `focus`, the
/// root of the tree layouts. `ring_weight` (`focus`) and `group_weight` (`grouped`): the weights of the terms that hold
/// nodes on their ring and groups in their region. `group` in the dict: `grouped`'s group number per node (its box's
/// index in `group_bounds`), else `None`. `on_progress`: called with the run's fraction done (0 to 1, exactly 1 at the
/// end) after every batch of steps. `classic`'s force options (ignored by the other presets):
/// `edge_weights` (per edge, finite and at least 0; the other
/// presets refuse it) with `edge_weight_power` (1), `hubs` (`"neutral"`, `"outside"` for hubs pushed outward, or
/// `"centre"`, kosmeo's own), `cluster_separation` (0 to 1, towards logarithmic attraction), `gravity` (`"auto"`, 0.05, or a number;
/// 0.01 on `kosmeo`'s coarse path, 0.04 in 3D; `chosen["gravity"]` is `{"value", "auto"}`, `None` off `classic`), `gravity_grows` (`True`), `pack` (1: the other
/// components packed this many edge lengths outside the main body; `None` leaves them unpacked) and `theta` (0.9).
/// `edge_lengths` (`stress`, `kosmeo` and `springs`; the other presets refuse it): per edge, the length to draw it at
/// beside the others, finite, above 0 and the longest at most 1,000 times the shortest; only their ratios count, and
/// `kosmeo` keeps its exact engine at every size. `device`: `"auto"` (the default) or `"cpu"`, both the CPU here (`chosen["device"]`, with `chosen["device_reason"]` `"unsupported"` or `"asked"`); `"gpu"`, which only the browser package reaches, is refused. Errors raise `ValueError` or `NotImplementedError` with `code` and `detail`.
#[pyfunction(name = "layout")]
#[pyo3(signature = (
    node_count, edges, preset = None, seed = 7, *, engine = None, captions = None, edge_types = None, start = None,
    dials = None, term_weights = None, compactness = None, steps_per_node = 1000, project = true, size = None,
    edge_length = None, motion = None, max_iterations = None, budget = None, result_budget = None, frame = None, push_cap = None, clear_overlaps = None, measures = None,
    previous = None, pinned = None, anchor = None, move_kind = None, place = None, tree_style = None, layering = None, dimensions = None,
    types = None, node_types = None, group = None, hide = None, derived_cap = None, focus_rings = None,
    leaf_stacking = None, block_width = None, subtree_rows = None, band_width = None, detail = None, exact_below = None, most_hidden_nodes = None,
    most_hidden_edges = None, simplex_up_to = None,
    equal_swaps_up_to = None, x_simplex_up_to = None, sift_up_to = None, circle_start = None,
    tree_direction = None, circle_lift = None, main_node = None, ring_weight = None, group_weight = None,
    edge_weights = None, edge_lengths = None, edge_weight_power = None, hubs = None, cluster_separation = None, gravity = None,
    gravity_grows = None, pack = Some(1.0), theta = None, tuning = None, restarts = None,
    device = None, on_progress = None
))]
#[allow(
    clippy::too_many_arguments,
    reason = "a Python call with keyword options"
)]
fn layout_graph<'py>(
    py: Python<'py>,
    node_count: u32,
    edges: &Bound<'py, PyAny>,
    preset: Option<&str>,
    seed: u64,
    engine: Option<&str>,
    captions: Option<&Bound<'py, PyAny>>,
    edge_types: Option<Vec<u32>>,
    start: Option<&Bound<'py, PyAny>>,
    dials: Option<BTreeMap<String, f32>>,
    term_weights: Option<BTreeMap<String, f32>>,
    compactness: Option<f32>,
    steps_per_node: u32,
    project: bool,
    size: Option<Vec<f32>>,
    edge_length: Option<f32>,
    motion: Option<&str>,
    max_iterations: Option<u32>,
    budget: Option<&Bound<'py, PyAny>>,
    result_budget: Option<u64>,
    frame: Option<[f32; 2]>,
    push_cap: Option<f32>,
    clear_overlaps: Option<bool>,
    measures: Option<bool>,
    previous: Option<&Bound<'py, PyAny>>,
    pinned: Option<Vec<bool>>,
    anchor: Option<u32>,
    move_kind: Option<&str>,
    place: Option<&str>,
    tree_style: Option<&str>,
    layering: Option<&str>,
    dimensions: Option<u32>,
    types: Option<Vec<String>>,
    node_types: Option<Vec<u32>>,
    group: Option<Vec<u32>>,
    hide: Option<&Bound<'py, PyAny>>,
    derived_cap: Option<u32>,
    focus_rings: Option<&str>,
    leaf_stacking: Option<&Bound<'py, PyAny>>,
    block_width: Option<u32>,
    subtree_rows: Option<&Bound<'py, PyAny>>,
    band_width: Option<u32>,
    detail: Option<&str>,
    exact_below: Option<u32>,
    most_hidden_nodes: Option<f32>,
    most_hidden_edges: Option<f32>,
    simplex_up_to: Option<u32>,
    equal_swaps_up_to: Option<u32>,
    x_simplex_up_to: Option<u32>,
    sift_up_to: Option<u32>,
    circle_start: Option<&str>,
    tree_direction: Option<&str>,
    circle_lift: Option<bool>,
    main_node: Option<u32>,
    ring_weight: Option<f32>,
    group_weight: Option<f32>,
    edge_weights: Option<Vec<f32>>,
    edge_lengths: Option<Vec<f32>>,
    edge_weight_power: Option<f64>,
    hubs: Option<&str>,
    cluster_separation: Option<f64>,
    gravity: Option<&Bound<'py, PyAny>>,
    gravity_grows: Option<bool>,
    pack: Option<f64>,
    theta: Option<f64>,
    tuning: Option<BTreeMap<String, Bound<'py, PyAny>>>,
    restarts: Option<i64>,
    device: Option<&str>,
    on_progress: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyDict>> {
    // A negative count would fail as an uncoded conversion before the core's range check
    let restarts = restarts
        .map(|r| {
            u32::try_from(r).map_err(|_| {
                #[allow(clippy::cast_precision_loss, reason = "a refused count, reported")]
                to_py(LayoutError::OptionOutOfRange {
                    option: "restarts",
                    value: r as f64,
                    range: "a whole number from 1 to 100",
                })
            })
        })
        .transpose()?;
    // With names, even none, every type index names one of them
    let listed = types.is_some();
    let types = types.unwrap_or_default();
    if listed {
        for (option, given) in [("node_types", &node_types), ("edge_types", &edge_types)] {
            if let Some(&t) = given.iter().flatten().find(|&&t| t as usize >= types.len()) {
                return Err(to_py(LayoutError::OptionOutOfRange {
                    option,
                    value: f64::from(t),
                    range: "an index into types",
                }));
            }
        }
    }
    let hide = hide_of(hide, &types, [node_types.as_deref(), edge_types.as_deref()])?;
    let input = GraphInput {
        caption: captions.map(|c| pairs::<f32>(c, "captions")).transpose()?,
        edge_type: edge_types,
        node_type: node_types,
        group,
        size,
        edge_weights,
        edge_lengths,
        ..GraphInput::new(node_count, pairs::<u32>(edges, "edges")?)
    };
    let defaults = named(preset, engine)?;
    let dimensions = match dimensions {
        None => defaults.dimensions,
        // A 3D name is a 3D layout: `dimensions=2` contradicts it
        Some(2) if defaults.dimensions == Dimensions::Three => {
            return Err(to_py(LayoutError::Unsupported {
                option: "dimensions",
                layout: defaults.preset.name_in(Dimensions::Three),
            }));
        }
        Some(2) => Dimensions::Two,
        Some(3) => Dimensions::Three,
        Some(_) => return Err(invalid("dimensions", "dimensions is 2 or 3".to_owned())),
    };
    let options = LayoutOptions {
        edge_length: edge_length.unwrap_or(defaults.edge_length),
        motion: motion
            .map(str::parse)
            .transpose()
            .map_err(to_py)?
            .or(defaults.motion),
        max_iterations,
        budget: budget_of(budget)?,
        result_budget: result_budget.unwrap_or(defaults.result_budget),
        frame,
        push_cap,
        clear_overlaps: match clear_overlaps {
            Some(true) => Switch::On,
            Some(false) => Switch::Off,
            None => Switch::Auto,
        },
        measures,
        hubs: hubs
            .map(str::parse)
            .transpose()
            .map_err(to_py)?
            .unwrap_or(defaults.hubs),
        cluster_separation: cluster_separation.unwrap_or(defaults.cluster_separation),
        gravity: gravity_of(gravity)?,
        gravity_grows: gravity_grows.unwrap_or(defaults.gravity_grows),
        edge_weight_power: edge_weight_power.unwrap_or(defaults.edge_weight_power),
        pack,
        theta: theta.unwrap_or(defaults.theta),
        tuning: tuning_of(tuning)?,
        restarts: restarts.unwrap_or(defaults.restarts),
        device: device
            .map(str::parse)
            .transpose()
            .map_err(to_py)?
            .unwrap_or(defaults.device),
        previous: previous
            .map(|p| rows(p, "previous", dimensions.count()))
            .transpose()?,
        pinned,
        anchor,
        move_kind: move_kind
            .map(str::parse)
            .transpose()
            .map_err(to_py)?
            .unwrap_or(defaults.move_kind),
        place: place
            .map(str::parse)
            .transpose()
            .map_err(to_py)?
            .unwrap_or(defaults.place),
        tree_style: tree_style
            .map(str::parse)
            .transpose()
            .map_err(to_py)?
            .unwrap_or(defaults.tree_style),
        layering: layering
            .map(str::parse)
            .transpose()
            .map_err(to_py)?
            .unwrap_or(defaults.layering),
        dimensions,
        hide,
        leaf_stacking: switch_of(leaf_stacking, "leaf_stacking")?,
        block_width: block_width.or(defaults.block_width),
        subtree_rows: if subtree_rows.is_none_or(|v| v.is_none()) {
            defaults.subtree_rows
        } else {
            switch_of(subtree_rows, "subtree_rows")?
        },
        band_width: band_width.or(defaults.band_width),
        detail: detail
            .map(str::parse)
            .transpose()
            .map_err(to_py)?
            .unwrap_or(defaults.detail),
        exact_below: exact_below.unwrap_or(defaults.exact_below),
        most_hidden_nodes: most_hidden_nodes.unwrap_or(defaults.most_hidden_nodes),
        most_hidden_edges: most_hidden_edges.unwrap_or(defaults.most_hidden_edges),
        simplex_up_to: simplex_up_to.unwrap_or(defaults.simplex_up_to),
        equal_swaps_up_to: equal_swaps_up_to.unwrap_or(defaults.equal_swaps_up_to),
        x_simplex_up_to: x_simplex_up_to.unwrap_or(defaults.x_simplex_up_to),
        sift_up_to: sift_up_to.unwrap_or(defaults.sift_up_to),
        circle_start: circle_start
            .map(str::parse)
            .transpose()
            .map_err(to_py)?
            .unwrap_or(defaults.circle_start),
        circle_lift: circle_lift.unwrap_or(defaults.circle_lift),
        tree_direction: tree_direction
            .map(str::parse)
            .transpose()
            .map_err(to_py)?
            .unwrap_or(defaults.tree_direction),
        derived_cap: derived_cap.unwrap_or(defaults.derived_cap),
        main_node: main_node.or(defaults.main_node),
        ring_weight: ring_weight.or(defaults.ring_weight),
        group_weight: group_weight.or(defaults.group_weight),
        focus_rings: focus_rings
            .map(str::parse)
            .transpose()
            .map_err(to_py)?
            .unwrap_or(defaults.focus_rings),
        seed,
        start: self::start(start, dimensions.count())?,
        dials: terms(dials)?,
        term_weights: terms(term_weights)?,
        compactness,
        steps_per_node,
        project,
        ..defaults
    };
    let result = match on_progress {
        None => layout::layout(&input, &options).map_err(to_py)?,
        Some(report) => {
            let mut run = layout::create_layout(&input, &options).map_err(to_py)?;
            loop {
                let step = run.step(STEP_BATCH);
                report.call1((step.fraction,))?;
                if step.done {
                    break run.result();
                }
            }
        }
    };
    let out = PyDict::new(py);
    let dims = options.dimensions.count();
    let positions: Vec<Vec<f32>> = result.positions.chunks(dims).map(<[f32]>::to_vec).collect();
    out.set_item("positions", positions)?;
    out.set_item("layer", result.layer.clone())?;
    out.set_item("opacity", result.opacity.clone())?;
    let derived: Vec<(u32, u32, u32)> = result.derived.iter().map(|d| (d[0], d[1], d[2])).collect();
    out.set_item("derived", derived)?;
    out.set_item("group_bounds", result.group_bounds.clone())?;
    out.set_item("group", result.group.clone())?;
    let hidden = match result.hidden.first() {
        None => py.None().into_bound(py),
        Some(chosen) => {
            let one = hidden_dict(py, chosen, &types)?;
            let candidates = result
                .hide_candidates
                .iter()
                .map(|c| hidden_dict(py, c, &types))
                .collect::<PyResult<Vec<_>>>()?;
            one.set_item("candidates", candidates)?;
            one.into_any()
        }
    };
    out.set_item("hidden", hidden)?;
    let listed = |list: &[HiddenType]| -> PyResult<Vec<Bound<'py, PyDict>>> {
        list.iter().map(|h| hidden_dict(py, h, &types)).collect()
    };
    out.set_item("hide_candidates", listed(&result.hide_candidates)?)?;
    out.set_item("hidden_types", listed(&result.hidden)?)?;
    out.set_item("drawn_as", result.drawn_as)?;
    let chosen = PyDict::new(py);
    chosen.set_item("engine", result.chosen.engine)?;
    chosen.set_item("place", result.chosen.place)?;
    match result.chosen.block_width {
        Some(width) => {
            let leaf = PyDict::new(py);
            leaf.set_item("block_width", width)?;
            chosen.set_item("leaf_stacking", leaf)?;
        }
        None => chosen.set_item("leaf_stacking", py.None())?,
    }
    match result.chosen.band_width {
        Some(width) => {
            let bands = PyDict::new(py);
            bands.set_item("band_width", width)?;
            bands.set_item("reason", result.chosen.band_reason.unwrap_or("auto"))?;
            chosen.set_item("subtree_rows", bands)?;
        }
        None => chosen.set_item("subtree_rows", py.None())?,
    }
    if result.hidden.is_empty() {
        chosen.set_item("hide", py.None())?;
    } else {
        let hide = PyDict::new(py);
        hide.set_item("reason", result.drawn_reason)?;
        chosen.set_item("hide", hide)?;
    }
    match result.chosen.circle_start {
        Some(start) => {
            let circle = PyDict::new(py);
            circle.set_item("start", start)?;
            circle.set_item("lift", result.chosen.circle_lift.unwrap_or(false))?;
            chosen.set_item("circle", circle)?;
        }
        None => chosen.set_item("circle", py.None())?,
    }
    chosen.set_item("layering", result.chosen.layering)?;
    match result.chosen.tree_direction {
        Some(direction) => {
            let tree = PyDict::new(py);
            tree.set_item("direction", direction)?;
            chosen.set_item("tree", tree)?;
        }
        None => chosen.set_item("tree", py.None())?,
    }
    match result.chosen.focus_node {
        Some(node) => {
            let focus = PyDict::new(py);
            focus.set_item("node", node)?;
            focus.set_item("rings", result.chosen.rings.unwrap_or(0))?;
            chosen.set_item("focus", focus)?;
        }
        None => chosen.set_item("focus", py.None())?,
    }
    match result.chosen.group_source {
        Some(source) => {
            let grouped = PyDict::new(py);
            grouped.set_item("source", source)?;
            grouped.set_item("groups", result.chosen.groups.unwrap_or(0))?;
            chosen.set_item("grouped", grouped)?;
        }
        None => chosen.set_item("grouped", py.None())?,
    }
    match result.chosen.budget {
        Some(used) => {
            let budget = PyDict::new(py);
            budget.set_item("units", used.units)?;
            budget.set_item("planned", used.planned)?;
            budget.set_item("auto", used.auto)?;
            budget.set_item("cut", used.cut)?;
            chosen.set_item("budget", budget)?;
        }
        None => chosen.set_item("budget", py.None())?,
    }
    match result.chosen.gravity {
        Some(used) => {
            let gravity = PyDict::new(py);
            gravity.set_item("value", used.value)?;
            gravity.set_item("auto", used.auto)?;
            chosen.set_item("gravity", gravity)?;
        }
        None => chosen.set_item("gravity", py.None())?,
    }
    match result.chosen.start {
        Some(name) => {
            let start = PyDict::new(py);
            start.set_item("name", name)?;
            start.set_item("area", result.chosen.area)?;
            start.set_item("reason", result.chosen.start_reason)?;
            chosen.set_item("start", start)?;
        }
        None => chosen.set_item("start", py.None())?,
    }
    chosen.set_item("device", "cpu")?;
    let asked = options.device == Device::Cpu;
    chosen.set_item("device_reason", if asked { "asked" } else { "unsupported" })?;
    // `layout()` runs to the end, so a run is never stopped here; the key keeps the shape of the other bindings
    chosen.set_item("stopped", py.None())?;
    let goals = PyDict::new(py);
    goals.set_item("honoured", &result.chosen.goals.honoured)?;
    goals.set_item("fixed", &result.chosen.goals.fixed)?;
    goals.set_item("ignored", &result.chosen.goals.ignored)?;
    chosen.set_item("goals", goals)?;
    // Only on runs that set them, as in the WASM build
    let default = Tuning::default();
    let tuned = PyDict::new(py);
    for (i, key) in TUNING.iter().enumerate() {
        if options.tuning.get(i) != default.get(i) {
            tuned.set_item(snake(key.0), options.tuning.get(i))?;
        }
    }
    if !tuned.is_empty() {
        chosen.set_item("tuning", tuned)?;
    }
    if let Some([runs, kept]) = result.chosen.restarts {
        let restarts = PyDict::new(py);
        restarts.set_item("runs", runs)?;
        restarts.set_item("kept", kept)?;
        chosen.set_item("restarts", restarts)?;
    }
    if let Some(work) = result.chosen.crossing_work {
        chosen.set_item("crossing_work", work)?;
    }
    out.set_item("chosen", chosen)?;
    out.set_item("drawn_reason", result.drawn_reason)?;
    out.set_item("measures", measures_dict(py, &result.measures)?)?;
    out.set_item("target", result.measures.target)?;
    out.set_item("floor", result.measures.floor)?;
    let missed: Vec<(String, u32)> = result
        .missed
        .iter()
        .map(|m| (format!("{:?}", m.goal), m.count))
        .collect();
    out.set_item("missed", missed)?;
    Ok(out)
}

/// The budget from `None` or `"auto"`, or a positive whole number of work units (an int, or a whole float).
fn budget_of(value: Option<&Bound<'_, PyAny>>) -> PyResult<WorkBudget> {
    let Some(value) = value.filter(|v| !v.is_none()) else {
        return Ok(WorkBudget::Auto);
    };
    let out_of_range = |value: f64| {
        to_py(LayoutError::OptionOutOfRange {
            option: "budget",
            value,
            range: "a whole number of work units above 0, or auto",
        })
    };
    if value.is_instance_of::<PyInt>() && !value.is_instance_of::<PyBool>() {
        return match value.extract::<u64>() {
            Ok(0) => Err(out_of_range(0.0)),
            Ok(units) => Ok(WorkBudget::Units(units)),
            // Negative, or past u64
            Err(_) => Err(out_of_range(value.extract::<f64>().unwrap_or(f64::NAN))),
        };
    }
    if value.is_instance_of::<PyFloat>() {
        let units: f64 = value.extract()?;
        if units >= 1.0 && units.fract() == 0.0 && units <= 9.0e15 {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a positive whole number below 2^53, checked just above"
            )]
            let units = units as u64;
            return Ok(WorkBudget::Units(units));
        }
        return Err(out_of_range(units));
    }
    if value.extract::<String>().is_ok_and(|text| text == "auto") {
        return Ok(WorkBudget::Auto);
    }
    Err(invalid(
        "budget",
        "budget is \"auto\" or a positive int of work units".to_owned(),
    ))
}

/// `classic`'s gravity from `None` or `"auto"` (`None`), or a number.
fn gravity_of(value: Option<&Bound<'_, PyAny>>) -> PyResult<Option<f64>> {
    let Some(value) = value.filter(|v| !v.is_none()) else {
        return Ok(None);
    };
    if value.extract::<String>().is_ok_and(|text| text == "auto") {
        return Ok(None);
    }
    // A bool would extract as 0 or 1
    if !value.is_instance_of::<PyBool>()
        && let Ok(gravity) = value.extract::<f64>()
    {
        return Ok(Some(gravity));
    }
    Err(invalid(
        "gravity",
        "gravity is \"auto\" or a number at least 0".to_owned(),
    ))
}

/// An auto switch from `None` ("auto"), `True`, `False`, `"auto"`, `"on"` or `"off"`.
fn switch_of(value: Option<&Bound<'_, PyAny>>, option: &'static str) -> PyResult<Switch> {
    let Some(value) = value.filter(|v| !v.is_none()) else {
        return Ok(Switch::Auto);
    };
    if let Ok(on) = value.extract::<bool>() {
        return Ok(if on { Switch::On } else { Switch::Off });
    }
    let text: String = value.extract().map_err(|_| {
        invalid(
            option,
            format!("{option} is True, False, \"auto\", \"on\" or \"off\""),
        )
    })?;
    Switch::parse(option, &text).map_err(to_py)
}

/// `hide` as the engine takes it: `None`, `"auto"`, or a dict of type names resolved through `types`, each carried by
/// some node or edge of `typed` (the node types, the edge types).
fn hide_of(
    value: Option<&Bound<'_, PyAny>>,
    types: &[String],
    typed: [Option<&[u32]>; 2],
) -> PyResult<Hide> {
    let Some(value) = value.filter(|v| !v.is_none()) else {
        return Ok(Hide::None);
    };
    let wrong = || {
        invalid(
            "hide",
            "hide is None, \"auto\" or {\"node\": name, \"edge\": name}, each a name or a list of names"
                .to_owned(),
        )
    };
    if let Ok(text) = value.extract::<String>() {
        return if text == "auto" {
            Ok(Hide::Auto)
        } else {
            Err(wrong())
        };
    }
    let named: BTreeMap<String, Bound<'_, PyAny>> = value.extract().map_err(|_| wrong())?;
    let indices = |key: &str| -> PyResult<Vec<u32>> {
        let Some(given) = named.get(key) else {
            return Ok(Vec::new());
        };
        // One name, or a list of them
        let names = match given.extract::<String>() {
            Ok(name) => vec![name],
            Err(_) => given.extract::<Vec<String>>().map_err(|_| wrong())?,
        };
        names
            .iter()
            .map(|name| {
                types
                    .iter()
                    .position(|t| t == name)
                    .and_then(|at| u32::try_from(at).ok())
                    .ok_or_else(|| {
                        invalid(
                            "hide",
                            format!("hide.{key}: no type named {name:?} in types"),
                        )
                    })
                    .and_then(|at| {
                        // A type nothing carries would hide nothing: most likely a typo
                        let carried = typed[usize::from(key == "edge")];
                        if carried.is_some_and(|all| all.contains(&at)) {
                            Ok(at)
                        } else {
                            Err(invalid(
                                "hide",
                                format!("hide.{key}: no {key} has type {name:?}"),
                            ))
                        }
                    })
            })
            .collect()
    };
    if named.keys().any(|k| k != "node" && k != "edge") {
        return Err(wrong());
    }
    let (node, edge) = (indices("node")?, indices("edge")?);
    Ok(if node.is_empty() && edge.is_empty() {
        Hide::None
    } else {
        Hide::Several { node, edge }
    })
}

/// One hidden type or candidate: `kind`, `type` (its name, or its index without names), `score`, `hidden_nodes`.
fn hidden_dict<'py>(
    py: Python<'py>,
    h: &HiddenType,
    types: &[String],
) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    dict.set_item("kind", if h.node { "node" } else { "edge" })?;
    match types.get(h.type_index as usize) {
        Some(name) => dict.set_item("type", name)?,
        None => dict.set_item("type", h.type_index)?,
    }
    dict.set_item("score", h.score)?;
    dict.set_item("hidden_nodes", h.hidden_nodes)?;
    dict.set_item("eligible", h.eligible)?;
    Ok(dict)
}

/// A preset's goals, every term then `compactness`: a list of dicts `{"goal", "value", "status"}`, `value` the preset's
/// own weight or compactness (weights `None` off the energy presets), `status` `"honoured"`, `"fixed"` or `"ignored"`. A 3D
/// name (`ball`) implies `dimensions` 3. Raises `ValueError` for an unknown name or `dimensions` other than 2 or 3, and
/// `NotImplementedError` for a preset that refuses the dimensions, each with `code` and `detail`.
#[pyfunction(name = "preset_dials", signature = (name, dimensions = None))]
fn preset_dials<'py>(
    py: Python<'py>,
    name: &str,
    dimensions: Option<u32>,
) -> PyResult<Vec<Bound<'py, PyDict>>> {
    let defaults = LayoutOptions::named(name).map_err(to_py)?;
    let dimensions = match dimensions {
        None => defaults.dimensions,
        Some(2) => Dimensions::Two,
        Some(3) => Dimensions::Three,
        Some(_) => return Err(invalid("dimensions", "dimensions is 2 or 3".to_owned())),
    };
    layout::preset_dials(defaults.preset, dimensions)
        .map_err(to_py)?
        .iter()
        .map(|d| {
            let dict = PyDict::new(py);
            dict.set_item("goal", d.goal)?;
            dict.set_item("value", d.value)?;
            dict.set_item("status", d.status.name())?;
            Ok(dict)
        })
        .collect()
}

/// The name a layout goes by in these dimensions, from its 2D or its 3D name: `layout_name("tree", 3)` is `"cone"`,
/// `layout_name("cone", 2)` is `"tree"`; a layout without a 3D name keeps its name. Raises `ValueError` for an unknown
/// name or `dimensions` other than 2 or 3, with `code` and `detail`.
#[pyfunction(name = "layout_name")]
fn layout_name(name: &str, dimensions: u32) -> PyResult<&'static str> {
    let dimensions = match dimensions {
        2 => Dimensions::Two,
        3 => Dimensions::Three,
        _ => return Err(invalid("dimensions", "dimensions is 2 or 3".to_owned())),
    };
    Ok(Preset::parse(name).map_err(to_py)?.0.name_in(dimensions))
}

/// The options of `preset`, or of `engine`'s neutral preset without one; a preset another engine draws is refused.
fn named(preset: Option<&str>, engine: Option<&str>) -> PyResult<LayoutOptions> {
    let Some(engine) = engine else {
        return LayoutOptions::named(preset.unwrap_or("kosmeo")).map_err(to_py);
    };
    let kind = EngineKind::parse(engine).map_err(to_py)?;
    let options = LayoutOptions::named(preset.unwrap_or(kind.neutral().name())).map_err(to_py)?;
    if !kind.owns(options.preset) {
        return Err(invalid(
            "engine",
            "the preset is drawn by another engine; give one of them".to_owned(),
        ));
    }
    Ok(options)
}

/// kosmeo's native module; `import kosmeo` re-exports it.
#[pymodule]
#[pyo3(name = "_kosmeo")]
fn native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(layout_graph, module)?)?;
    module.add_function(wrap_pyfunction!(preset_dials, module)?)?;
    module.add_function(wrap_pyfunction!(layout_name, module)?)?;
    module.add(
        "PRESETS",
        Preset::ALL.iter().map(|p| p.name()).collect::<Vec<_>>(),
    )?;
    module.add(
        "ALIASES_3D",
        Preset::ALL
            .iter()
            .filter_map(|p| p.name_3d().map(|alias| (alias, p.name())))
            .collect::<BTreeMap<_, _>>(),
    )?;
    Ok(())
}
