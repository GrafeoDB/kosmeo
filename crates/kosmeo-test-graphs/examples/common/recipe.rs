//! The recipes in `recipes/`: each `<name>.json` read, checked and turned into layout options, with the JS option names.

use std::collections::BTreeMap;
use std::path::PathBuf;

use kosmeo::{GraphInput, LayoutOptions, Preset, Term};
use kosmeo_test_graphs::{KARATE, SAMPLE, clustered, communities, dag, deep_tree, gnm};
use serde_json::{Map, Value};

/// The option keys a recipe may set, by their JS names (Python takes them in snake case).
pub const KEYS: [&str; 13] = [
    "dials",
    "compactness",
    "start",
    "treeStyle",
    "treeDirection",
    "layering",
    "circleStart",
    "circleLift",
    "focusRings",
    "hubs",
    "clusterSeparation",
    "edgeLength",
    "seed",
];

/// The graphs a recipe runs on when it names none.
pub const GRAPHS: [&str; 2] = ["sample", "karate"];

/// The largest `n` of a generated graph (`gnm-<n>` and the rest).
pub const MOST_NODES: u32 = 1_000;

/// One recipe file.
pub struct Recipe {
    pub name: String,
    pub about: String,
    pub preset: Preset,
    pub options: Map<String, Value>,
    pub graphs: Vec<String>,
    /// Per graph, what `--record` measured: `None` before the first record.
    pub measured: Option<BTreeMap<String, Measured>>,
    /// The whole file as read, its keys in order, for `--record` to write back.
    pub file: Map<String, Value>,
}

/// One graph's recorded layout: its hash and its crossings, overlaps and nodes on edges.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Measured {
    pub hash: u64,
    pub measures: [u32; 3],
}

/// The names of [`Measured::measures`] in a recipe file.
pub const MEASURES: [&str; 3] = ["crossings", "overlaps", "nodeEdge"];

impl Measured {
    /// As the `measured` block holds it.
    pub fn to_json(self) -> Value {
        let mut block = Map::new();
        for (name, value) in MEASURES.iter().zip(self.measures) {
            block.insert((*name).to_owned(), value.into());
        }
        block.insert("hash".into(), format!("{:016x}", self.hash).into());
        Value::Object(block)
    }

    fn from_json(value: &Value) -> Option<Self> {
        let count = |name: &str| u32::try_from(value.get(name)?.as_u64()?).ok();
        Some(Self {
            hash: u64::from_str_radix(value.get("hash")?.as_str()?, 16).ok()?,
            measures: [
                count(MEASURES[0])?,
                count(MEASURES[1])?,
                count(MEASURES[2])?,
            ],
        })
    }
}

/// The `recipes/` folder at the repository root.
pub fn dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../recipes"))
}

/// Every recipe, by name; the first problem of each file that has one.
pub fn load_all() -> (Vec<Recipe>, Vec<String>) {
    let paths: Vec<PathBuf> = std::fs::read_dir(dir())
        .expect("the recipes folder")
        .map(|entry| entry.expect("a folder entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .collect();
    let (mut recipes, mut problems) = (Vec::new(), Vec::new());
    for path in paths {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_owned();
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| parse(&stem, &text))
        {
            Ok(recipe) => recipes.push(recipe),
            Err(problem) => problems.push(format!("recipes/{stem}.json: {problem}")),
        }
    }
    // The standard recipes in the presets' order, then the others by name
    let rank = |r: &Recipe| {
        Preset::ALL
            .iter()
            .position(|p| p.name() == r.name)
            .unwrap_or(Preset::ALL.len())
    };
    recipes.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name)));
    (recipes, problems)
}

/// One recipe by name; panics on a problem (for the cases that build on a recipe).
pub fn load(name: &str) -> Recipe {
    let text =
        std::fs::read_to_string(dir().join(format!("{name}.json"))).expect("the recipe file");
    parse(name, &text).unwrap_or_else(|problem| panic!("recipes/{name}.json: {problem}"))
}

fn parse(stem: &str, text: &str) -> Result<Recipe, String> {
    let Value::Object(mut fields) = serde_json::from_str(text).map_err(|e| e.to_string())? else {
        return Err("not a JSON object".into());
    };
    let file = fields.clone();
    let mut text_of = |key: &str| match fields.remove(key) {
        Some(Value::String(text)) if !text.is_empty() => Ok(text),
        _ => Err(format!("`{key}` must be a non-empty string")),
    };
    let (name, about, preset) = (text_of("name")?, text_of("about")?, text_of("preset")?);
    if name != stem {
        return Err(format!("`name` is {name:?}, the file is {stem}.json"));
    }
    let preset = preset.parse::<Preset>().map_err(|e| e.to_string())?;
    let Some(Value::Object(options)) = fields.remove("options") else {
        return Err("`options` must be an object (`{}` for none)".into());
    };
    let graphs = match fields.remove("graphs") {
        None => GRAPHS.map(String::from).to_vec(),
        Some(Value::Array(graphs)) if !graphs.is_empty() => graphs
            .into_iter()
            .map(|g| match g {
                Value::String(g) => graph(&g).map(|_| g),
                _ => Err("`graphs` holds names".into()),
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err("`graphs` must be a non-empty list of names".into()),
    };
    let measured = match fields.remove("measured") {
        None => None,
        Some(Value::Object(block)) => Some(
            block
                .iter()
                .map(|(graph, value)| {
                    Measured::from_json(value).map(|m| (graph.clone(), m)).ok_or_else(|| {
                        format!("`measured` on {graph}: crossings, overlaps, nodeEdge and a hex hash")
                    })
                })
                .collect::<Result<_, _>>()?,
        ),
        Some(_) => return Err("`measured` must be an object, as `--record` writes it".into()),
    };
    if let Some(key) = fields.keys().next() {
        return Err(format!(
            "unknown field `{key}`; a recipe has name, about, preset, options, graphs and measured"
        ));
    }
    let recipe = Recipe {
        name,
        about,
        preset,
        options,
        graphs,
        measured,
        file,
    };
    options_of(&recipe)?;
    Ok(recipe)
}

/// The recipe's layout options: its preset, then its options over it.
pub fn options_of(recipe: &Recipe) -> Result<LayoutOptions, String> {
    let mut options = LayoutOptions::preset(recipe.preset);
    for (key, value) in &recipe.options {
        let bad = || format!("`{key}`: {value} is not a valid value");
        let text = || value.as_str().ok_or_else(bad);
        let number = || value.as_f64().ok_or_else(bad);
        let named = |e: kosmeo::LayoutError| format!("`{key}`: {e}");
        #[allow(
            clippy::cast_possible_truncation,
            reason = "option values are small; f32 is their type"
        )]
        match key.as_str() {
            "dials" => {
                let Value::Object(dials) = value else {
                    return Err(bad());
                };
                for (term, dial) in dials {
                    let term = term.parse::<Term>().map_err(named)?;
                    let dial = dial.as_f64().ok_or_else(bad)?;
                    options.dials.push((term, dial as f32));
                }
            }
            "compactness" => options.compactness = Some(number()? as f32),
            "start" => options.start = text()?.parse().map_err(named)?,
            "treeStyle" => options.tree_style = text()?.parse().map_err(named)?,
            "treeDirection" => options.tree_direction = text()?.parse().map_err(named)?,
            "layering" => options.layering = text()?.parse().map_err(named)?,
            "circleStart" => options.circle_start = text()?.parse().map_err(named)?,
            "circleLift" => options.circle_lift = value.as_bool().ok_or_else(bad)?,
            "focusRings" => options.focus_rings = text()?.parse().map_err(named)?,
            "hubs" => options.hubs = text()?.parse().map_err(named)?,
            "clusterSeparation" => options.cluster_separation = number()?,
            "edgeLength" => options.edge_length = number()? as f32,
            "seed" => options.seed = value.as_u64().ok_or_else(bad)?,
            _ => {
                return Err(format!(
                    "`{key}` is not a recipe option; a recipe may set {}",
                    KEYS.join(", ")
                ));
            }
        }
    }
    Ok(options)
}

/// The options as `key=value` words, the JSON values without spaces (for the cross-platform cases' index).
pub fn words(recipe: &Recipe) -> String {
    recipe
        .options
        .iter()
        .map(|(key, value)| match value {
            Value::String(text) => format!(" {key}={text}"),
            other => format!(" {key}={other}"),
        })
        .collect()
}

/// A named graph: `sample`, `karate`, or `<family>-<n>` for `tree`, `dag`, `gnm`, `clustered` and `communities`
/// (four edges per node for the last three, fewer where the graph can't hold them) with `n` from 2 to [`MOST_NODES`].
pub fn graph(name: &str) -> Result<GraphInput, String> {
    match name {
        "sample" => return Ok(GraphInput::new(34, SAMPLE.to_vec())),
        "karate" => return Ok(GraphInput::new(34, KARATE.to_vec())),
        _ => {}
    }
    let unknown = || {
        format!(
            "unknown graph {name:?}: sample, karate, or tree, dag, gnm, clustered or communities with -<n>, n from 2 to {MOST_NODES}"
        )
    };
    let (family, n) = name.rsplit_once('-').ok_or_else(unknown)?;
    let n: u32 = n.parse().map_err(|_| unknown())?;
    if !(2..=MOST_NODES).contains(&n) {
        return Err(unknown());
    }
    let m = (4 * n).min(n * (n - 1) / 2);
    let edges = match family {
        "tree" => deep_tree(n),
        "dag" => dag(n),
        "gnm" => gnm(n, m),
        "clustered" => clustered(n, m).edges,
        "communities" => communities(n, m).0,
        _ => return Err(unknown()),
    };
    Ok(GraphInput::new(n, edges))
}
