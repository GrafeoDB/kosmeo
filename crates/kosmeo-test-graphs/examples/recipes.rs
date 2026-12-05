//! Checks every recipe in `recipes/`: the file reads, its options are accepted, and it lays out each of its graphs.
//! Its crossings, overlaps and nodes on edges may each rise past the ones in its `measured` block by at most 5 % or 1,
//! whichever is larger; a moved hash is printed, not failed. A standard recipe (named after its preset) must hash
//! equal to the bare preset, and every preset has one. The table in `recipes/README.md` must match the files.
//! `--record` writes each recipe's `measured` block and the table instead of comparing them, after a check that
//! passes otherwise; the rest of each file is kept as it is, its keys in order.
//!
//! ```text
//! cargo run --release -p kosmeo-test-graphs --example recipes [-- --record]
//! ```

#[allow(dead_code, reason = "the identical cases use the loader's other half")]
#[path = "common/recipe.rs"]
mod recipe;

use std::fmt::Write as _;

use kosmeo::{LayoutOptions, Preset};
use kosmeo_test_graphs::fnv1a;
use recipe::{Measured, Recipe};
use serde_json::{Map, Value};

/// Recipes that say they lay out as another: each pair must give the same hash on every graph both run on.
const SAME: [(&str, &str); 1] = [("tree-compact", "tree")];

const TABLE_START: &str = "<!-- recipes table: written by the recipes check, do not edit -->";
const TABLE_END: &str = "<!-- end of the recipes table -->";

fn hash(positions: &[f32]) -> u64 {
    let bytes: Vec<u8> = positions.iter().flat_map(|x| x.to_le_bytes()).collect();
    fnv1a(&bytes)
}

/// Lays out one recipe on its graphs: per graph what it measures, or the problem.
fn run(recipe: &Recipe) -> Vec<(String, Result<Measured, String>)> {
    let options = recipe::options_of(recipe).expect("checked when read");
    let standard = recipe.name == recipe.preset.name();
    recipe
        .graphs
        .iter()
        .map(|name| {
            let measured = (|| {
                let input = recipe::graph(name)?;
                let result = kosmeo::layout(&input, &options).map_err(|e| e.to_string())?;
                let m = &result.measures;
                let measured = Measured {
                    hash: hash(&result.positions),
                    measures: [m.crossings, m.node_overlaps, m.node_edge],
                };
                if standard {
                    let bare = kosmeo::layout(&input, &LayoutOptions::preset(recipe.preset))
                        .map_err(|e| e.to_string())?;
                    if hash(&bare.positions) != measured.hash {
                        return Err(format!(
                            "a standard recipe must lay out as `{}` itself, and doesn't",
                            recipe.preset.name()
                        ));
                    }
                }
                Ok(measured)
            })();
            (name.clone(), measured)
        })
        .collect()
}

fn table(recipes: &[Recipe]) -> String {
    let mut text = format!(
        "{TABLE_START}\n\n| Recipe | Starts from | When to use it |\n| --- | --- | --- |\n"
    );
    for r in recipes {
        _ = writeln!(
            text,
            "| [{0}]({0}.json) | `{1}` | {2} |",
            r.name,
            r.preset.name(),
            r.about
        );
    }
    text + "\n" + TABLE_END
}

/// Worse than measured past the tolerance: more than 5 % or 1 above it, whichever is larger.
fn worse(now: u32, was: u32) -> bool {
    f64::from(now) > f64::from(was) + (0.05 * f64::from(was)).max(1.0)
}

/// Compares one recipe's run with its `measured` block: the problems, and a line per moved hash.
fn compare(recipe: &Recipe, runs: &[(String, Measured)], problems: &mut Vec<String>) {
    let file = format!("recipes/{}.json", recipe.name);
    let Some(block) = &recipe.measured else {
        problems.push(format!(
            "{file}: no `measured` block; run the check with --record"
        ));
        return;
    };
    for (graph, now) in runs {
        let Some(was) = block.get(graph) else {
            problems.push(format!(
                "{file} on {graph}: not measured; run the check with --record"
            ));
            continue;
        };
        for k in 0..3 {
            if worse(now.measures[k], was.measures[k]) {
                problems.push(format!(
                    "{file} on {graph}: {} {} where {} were measured (at most 5 % or 1 more)",
                    now.measures[k],
                    recipe::MEASURES[k],
                    was.measures[k]
                ));
            }
        }
        if was.hash != now.hash {
            println!(
                "  {} on {graph} moved: hash {:016x}, measured {:016x}",
                recipe.name, now.hash, was.hash
            );
        }
    }
    for graph in block.keys() {
        if !recipe.graphs.contains(graph) {
            problems.push(format!(
                "{file}: {graph} is measured but not in `graphs`; run the check with --record"
            ));
        }
    }
}

/// The recipe's file with `runs` as its `measured` block, the other keys as they were: 2-space indent, a final newline.
fn recorded(recipe: &Recipe, runs: &[(String, Measured)]) -> String {
    let mut file = recipe.file.clone();
    let block: Map<String, Value> = runs
        .iter()
        .map(|(graph, m)| (graph.clone(), m.to_json()))
        .collect();
    file.insert("measured".into(), Value::Object(block));
    serde_json::to_string_pretty(&file).expect("JSON values serialise") + "\n"
}

fn main() {
    let record = std::env::args().any(|a| a == "--record");
    let (recipes, mut problems) = recipe::load_all();
    for preset in Preset::ALL {
        if !recipes
            .iter()
            .any(|r| r.name == preset.name() && r.preset == *preset)
        {
            problems.push(format!(
                "recipes/{}.json: every preset has a standard recipe of that preset",
                preset.name()
            ));
        }
    }
    let runs: Vec<Vec<(String, Result<Measured, String>)>> = std::thread::scope(|scope| {
        let handles: Vec<_> = recipes.iter().map(|r| scope.spawn(|| run(r))).collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a recipe run"))
            .collect()
    });
    let mut done = Vec::new();
    let mut layouts = 0;
    for (r, graphs) in recipes.iter().zip(runs) {
        let mut ok = Vec::new();
        for (graph, measured) in graphs {
            match measured {
                Err(problem) => {
                    problems.push(format!("recipes/{}.json on {graph}: {problem}", r.name));
                }
                Ok(m) => {
                    let [crossings, overlaps, on_edges] = m.measures;
                    println!(
                        "{} on {graph}: {crossings} crossings, {overlaps} overlaps, {on_edges} nodes on edges",
                        r.name
                    );
                    ok.push((graph, m));
                }
            }
        }
        layouts += ok.len();
        if !record {
            compare(r, &ok, &mut problems);
        }
        done.push((r, ok));
    }
    for (a, b) in SAME {
        let hashes = |name: &str| {
            done.iter().find(|(r, _)| r.name == name).map(|(_, ok)| {
                ok.iter()
                    .map(|(g, m)| (g.clone(), m.hash))
                    .collect::<Vec<_>>()
            })
        };
        if let (Some(left), Some(right)) = (hashes(a), hashes(b)) {
            for (graph, hash) in &left {
                if right.iter().any(|(g, h)| g == graph && h != hash) {
                    problems.push(format!(
                        "recipes/{a}.json on {graph}: it says it lays out as {b}, and doesn't"
                    ));
                }
            }
        }
    }
    let readme_path = recipe::dir().join("README.md");
    let readme = std::fs::read_to_string(&readme_path).expect("recipes/README.md");
    let (Some(start), Some(end)) = (readme.find(TABLE_START), readme.find(TABLE_END)) else {
        panic!("recipes/README.md: the table markers are missing");
    };
    let fresh = format!(
        "{}{}{}",
        &readme[..start],
        table(&recipes),
        &readme[end + TABLE_END.len()..]
    );
    if !record && fresh != readme {
        problems.push(
            "recipes/README.md: the table doesn't match the recipes; run the check with --record"
                .into(),
        );
    }
    if !problems.is_empty() {
        eprintln!("\n{} problem(s):", problems.len());
        for p in &problems {
            eprintln!("- {p}");
        }
        std::process::exit(1);
    }
    if record {
        for (r, ok) in &done {
            let path = recipe::dir().join(format!("{}.json", r.name));
            std::fs::write(path, recorded(r, ok)).expect("the recipe file");
        }
        std::fs::write(&readme_path, fresh).expect("recipes/README.md");
        println!(
            "\nrecorded {layouts} layouts in {} recipes, and the README table",
            recipes.len()
        );
    } else {
        println!("\n{} recipes, {layouts} layouts: ok", recipes.len());
    }
}
