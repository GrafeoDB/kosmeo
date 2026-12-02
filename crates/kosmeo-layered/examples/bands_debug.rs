//! Scratch: which edges pass over which nodes with subtree rows on.
// Throwaway debug dump, so short names are kept and the row-index cast is allowed:
// reason: positions come from a 1280 x 800 frame, so (dy / 55).round() fits an i64
#![allow(clippy::many_single_char_names, clippy::cast_possible_truncation)]
use kosmeo_core::{GraphInput, LayoutOptions, Preset, Switch, math};

fn main() {
    let name = std::env::args()
        .nth(1)
        .unwrap_or("folders-grafeo-crates".into());
    let path = format!(
        "{}/../../lab/data/{name}.edges.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).expect("data");
    let edges: Vec<[u32; 2]> = text
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace().map(|w| w.parse::<u32>().ok());
            Some([it.next()??, it.next()??])
        })
        .collect();
    let n = edges.iter().flatten().max().map_or(0, |&m| m + 1);
    let input = GraphInput::new(n, edges.clone());
    let leaf = std::env::args()
        .nth(2)
        .map_or(Switch::Auto, |_| Switch::Off);
    let mut run = kosmeo_layered::create(
        &input,
        &LayoutOptions {
            measures: Some(false),
            frame: Some([1280.0, 800.0]),
            subtree_rows: Switch::On,
            leaf_stacking: leaf,
            ..LayoutOptions::preset(Preset::Tree)
        },
    )
    .expect("built");
    while !run.step(1_000).done {}
    let r = run.result();
    let p: Vec<[f64; 2]> = r
        .positions
        .as_chunks::<2>()
        .0
        .iter()
        .map(|q| [f64::from(q[0]), f64::from(q[1])])
        .collect();
    let mut kids = vec![0usize; n as usize];
    for &[a, _] in &edges {
        kids[a as usize] += 1;
    }
    let mut shown = 0;
    let mut by_kind = std::collections::BTreeMap::new();
    for &[a, b] in &edges {
        let (pa, pb) = (p[a as usize], p[b as usize]);
        for v in 0..n as usize {
            if v == a as usize || v == b as usize {
                continue;
            }
            let q = p[v];
            let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
            let t =
                (((q[0] - pa[0]) * dx + (q[1] - pa[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            let d = math::hypot(q[0] - pa[0] - t * dx, q[1] - pa[1] - t * dy);
            if d < 7.0 {
                let kind = (
                    kids[b as usize] == 0,
                    kids[v] == 0,
                    ((pa[1] - pb[1]) / 55.0).round() as i64,
                );
                *by_kind.entry(kind).or_insert(0) += 1;
                if shown < 8 {
                    shown += 1;
                    println!(
                        "edge {a}->{b} ({:?} -> {:?}) over {v} {:?}, kids a {} b {} v {}",
                        pa, pb, q, kids[a as usize], kids[b as usize], kids[v]
                    );
                }
            }
        }
    }
    println!("(b leaf, v leaf, rows spanned) -> count: {by_kind:?}");
}
