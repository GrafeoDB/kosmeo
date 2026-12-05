//! # kosmeo-test-graphs
//!
//! The test graphs kosmeo and grafeo-ui measure on, defined in `docs/test-graphs.md`: two families on one
//! ladder of sizes. `gnm` is a uniform random graph on SplitMix64; `clustered` is grafeo-ui's `largeResult` demo
//! graph, generated exactly as grafeo-ui does it. For tests and benchmarks only; not published.

#![forbid(unsafe_code)]

use kosmeo_core::{GraphInput, math};
use std::fmt::Write;

use kosmeo_core::rng::Rng;

/// The shared ladder: `(nodes, edges)`, about 4 edges per node, plus the dense case.
pub const LADDER: [(u32, u32); 6] = [
    (1_000, 4_000),
    (3_000, 12_000),
    (5_000, 20_000),
    (9_001, 36_004),
    (20_000, 80_000),
    (1_000, 25_000),
];

/// The seed both families derive from the size: `nodes * 31 + edges`.
pub fn seed(nodes: u32, edges: u32) -> u32 {
    nodes.wrapping_mul(31).wrapping_add(edges)
}

/// A uniform random graph with `edges` distinct edges and no loops: pairs drawn from SplitMix64 seeded with
/// [`seed`], `a = below(nodes)` then `b = below(nodes)`, skipping loops and pairs already drawn in either direction,
/// kept in drawing order and orientation.
///
/// # Panics
///
/// If `edges` is more than `nodes * (nodes - 1) / 2`, which no graph without loops or repeats can hold.
pub fn gnm(nodes: u32, edges: u32) -> Vec<[u32; 2]> {
    let n = u64::from(nodes);
    assert!(
        u64::from(edges) <= n * n.saturating_sub(1) / 2,
        "{nodes} nodes hold at most {} distinct edges",
        n * n.saturating_sub(1) / 2
    );
    let mut rng = Rng::new(u64::from(seed(nodes, edges)));
    let mut seen = std::collections::HashSet::with_capacity(edges as usize);
    let mut out = Vec::with_capacity(edges as usize);
    let mut draw = || u32::try_from(rng.below(nodes as usize)).expect("below a u32 node count");
    while out.len() < edges as usize {
        let (a, b) = (draw(), draw());
        if a != b && seen.insert((a.min(b), a.max(b))) {
            out.push([a, b]);
        }
    }
    out
}

/// grafeo-ui's node labels, in the order its generator indexes them.
pub const LABELS: [&str; 10] = [
    "Person", "Company", "City", "Product", "Event", "Topic", "Team", "Paper", "Venue", "Tag",
];

/// An edge type of the clustered family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// To one of the 20 nodes after the source (wrapping): 80 % of edges.
    Links,
    /// To any node.
    Sees,
}

impl Kind {
    /// The type's name in grafeo-ui.
    pub fn name(self) -> &'static str {
        match self {
            Self::Links => "LINKS",
            Self::Sees => "SEES",
        }
    }
}

/// A clustered graph: each node's label (an index into [`LABELS`]) and the directed, typed edges, duplicates and
/// loops kept, in generation order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clustered {
    /// Per node, an index into [`LABELS`].
    pub labels: Vec<u8>,
    /// `[source, target]` per edge.
    pub edges: Vec<[u32; 2]>,
    /// Per edge, its type.
    pub kinds: Vec<Kind>,
}

/// grafeo-ui's mulberry32 generator, all arithmetic mod 2^32.
struct Mulberry32(u32);

impl Mulberry32 {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 0x3D));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }

    /// `floor(next() * n)`, exact in f64 for `n` below 2^21.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "next() is in [0, 1), so the floor is in 0..n"
    )]
    fn below(&mut self, n: u32) -> u32 {
        (self.next() * f64::from(n)).floor() as u32
    }
}

/// grafeo-ui's `largeResult` graph (its `demo/sample.ts`), drawn in its order from mulberry32 seeded with [`seed`]:
/// one draw per node for its label, then three per edge (source; near or not; the target, within the 20 nodes after
/// the source for `LINKS`, anywhere for `SEES`).
pub fn clustered(nodes: u32, edges: u32) -> Clustered {
    let mut rng = Mulberry32(seed(nodes, edges));
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the label index is clamped to 0..=9 first"
    )]
    let labels = (0..nodes)
        .map(|_| (-math::ln(1.0 - rng.next()) * 2.2).floor().min(9.0) as u8)
        .collect();
    let mut out = Clustered {
        labels,
        edges: Vec::with_capacity(edges as usize),
        kinds: Vec::with_capacity(edges as usize),
    };
    if nodes == 0 {
        return out;
    }
    for _ in 0..edges {
        let source = rng.below(nodes);
        let (target, kind) = if rng.next() < 0.8 {
            ((source + 1 + rng.below(20)) % nodes, Kind::Links)
        } else {
            (rng.below(nodes), Kind::Sees)
        };
        out.edges.push([source, target]);
        out.kinds.push(kind);
    }
    out
}

/// grafeo-ui's `deepTreeResult` (its `demo/sample.ts`), the edges `[parent, child]` in its order: from the root, each
/// node of the frontier gets 2 to 4 children and each child joins the next frontier with chance 0.4, all drawn from
/// mulberry32 seeded with `nodes * 31 + 13`; a level where none joins goes on from its last node. Deep rather than wide
/// (29 levels at 1,000 nodes).
pub fn deep_tree(nodes: u32) -> Vec<[u32; 2]> {
    let mut rng = Mulberry32(nodes.wrapping_mul(31).wrapping_add(13));
    let mut edges = Vec::new();
    let mut frontier = vec![0];
    let mut count = 1;
    while count < nodes {
        let mut next = Vec::new();
        for &parent in &frontier {
            let children = 2 + rng.below(3);
            for _ in 0..children {
                if count >= nodes {
                    break;
                }
                edges.push([parent, count]);
                count += 1;
                if rng.next() < 0.4 {
                    next.push(count - 1);
                }
            }
        }
        frontier = if next.is_empty() {
            vec![count - 1]
        } else {
            next
        };
    }
    edges
}

/// grafeo-ui's `dagResult` (its `demo/sample.ts`): about 1.5 edges per node, each from the lower node to the higher, no
/// pair twice, drawn from mulberry32 seeded with `nodes * 37 + 11`.
pub fn dag(nodes: u32) -> Vec<[u32; 2]> {
    let mut rng = Mulberry32(nodes.wrapping_mul(37).wrapping_add(11));
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "1.5 times a node count, rounded"
    )]
    // Below 4 nodes 1.5 a node is more pairs than exist
    let wanted = ((f64::from(nodes) * 1.5).round() as usize)
        .min(nodes as usize * nodes.saturating_sub(1) as usize / 2);
    let mut seen = std::collections::HashSet::new();
    let mut edges = Vec::with_capacity(wanted);
    while edges.len() < wanted {
        let (a, b) = (rng.below(nodes), rng.below(nodes));
        if a != b && seen.insert(u64::from(a.min(b)) * u64::from(nodes) + u64::from(a.max(b))) {
            edges.push([a.min(b), a.max(b)]);
        }
    }
    edges
}

/// grafeo-ui's `communitiesResult` (its `demo/sample.ts`): a planted partition of round(sqrt(nodes)) groups of uneven
/// size, `edges` distinct edges, 90% inside a group and 10% between, drawn from mulberry32 seeded with
/// `nodes * 31 + edges + 5`. Returns the edges and each node's group.
pub fn communities(nodes: u32, edges: u32) -> (Vec<[u32; 2]>, Vec<u32>) {
    let mut rng = Mulberry32(seed(nodes, edges).wrapping_add(5));
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the square root of a node count, and shares of it"
    )]
    let (k, mut sizes) = {
        let k = (f64::from(nodes).sqrt().round() as u32).max(2);
        let weights: Vec<f64> = (0..k)
            .map(|_| {
                let r = rng.next();
                1.0 + 5.0 * r * r
            })
            .collect();
        let total: f64 = weights.iter().sum();
        let sizes: Vec<u32> = weights
            .iter()
            .map(|w| ((w / total * f64::from(nodes)).floor() as u32).max(2))
            .collect();
        (k, sizes)
    };
    // Tiny graphs: the floor of 2 a group can sum past the nodes; the largest groups give way, the first of equals
    let mut over = sizes.iter().sum::<u32>().saturating_sub(nodes);
    while over > 0 {
        let Some(big) = (0..sizes.len()).rev().max_by_key(|&g| sizes[g]) else {
            break;
        };
        sizes[big] -= 1;
        over -= 1;
    }
    // What the rounding left over goes round the groups, one node each
    let mut left = nodes.saturating_sub(sizes.iter().sum());
    let mut g = 0;
    while left > 0 {
        sizes[g] += 1;
        g = (g + 1) % k as usize;
        left -= 1;
    }
    let start: Vec<u32> = sizes
        .iter()
        .scan(0, |at, &size| {
            let here = *at;
            *at += size;
            Some(here)
        })
        .collect();
    let mut group = vec![0; nodes as usize];
    for ((&from, &size), g) in start.iter().zip(&sizes).zip(0_u32..) {
        group[from as usize..(from + size) as usize].fill(g);
    }
    let wanted = u64::from(edges).min(u64::from(nodes) * u64::from(nodes.saturating_sub(1)) / 2);
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    while (out.len() as u64) < wanted {
        let a = rng.below(nodes);
        let g = group[a as usize] as usize;
        let inside = rng.next() < 0.9;
        let b = if inside {
            start[g] + rng.below(sizes[g])
        } else {
            rng.below(nodes)
        };
        if a == b || (!inside && group[b as usize] as usize == g) {
            continue;
        }
        if seen.insert(u64::from(a.min(b)) * u64::from(nodes) + u64::from(a.max(b))) {
            out.push([a, b]);
        }
    }
    (out, group)
}

/// grafeo-ui's home sample: 34 nodes, 67 edges (18 people, 6 companies, 6 cities, 4 AI systems).
pub const SAMPLE: [[u32; 2]; 67] = [
    [0, 7],
    [0, 3],
    [0, 12],
    [0, 1],
    [1, 2],
    [2, 4],
    [3, 2],
    [6, 5],
    [5, 7],
    [5, 0],
    [7, 8],
    [8, 9],
    [8, 10],
    [8, 11],
    [11, 13],
    [12, 13],
    [12, 14],
    [13, 15],
    [14, 8],
    [16, 0],
    [17, 0],
    [0, 18],
    [1, 18],
    [2, 18],
    [3, 18],
    [4, 18],
    [5, 21],
    [6, 21],
    [7, 22],
    [8, 19],
    [9, 19],
    [10, 19],
    [11, 19],
    [12, 20],
    [13, 20],
    [14, 20],
    [15, 20],
    [16, 22],
    [17, 23],
    [0, 24],
    [1, 24],
    [2, 24],
    [3, 26],
    [4, 28],
    [5, 24],
    [6, 24],
    [7, 24],
    [8, 25],
    [9, 25],
    [10, 25],
    [11, 28],
    [12, 26],
    [13, 26],
    [14, 26],
    [15, 29],
    [16, 29],
    [17, 27],
    [18, 24],
    [19, 25],
    [20, 26],
    [21, 24],
    [22, 28],
    [23, 27],
    [1, 30],
    [1, 31],
    [20, 32],
    [6, 33],
];

/// Zachary's karate club: 34 nodes, 78 edges.
pub const KARATE: [[u32; 2]; 78] = [
    [0, 1],
    [0, 2],
    [0, 3],
    [0, 4],
    [0, 5],
    [0, 6],
    [0, 7],
    [0, 8],
    [0, 10],
    [0, 11],
    [0, 12],
    [0, 13],
    [0, 17],
    [0, 19],
    [0, 21],
    [0, 31],
    [1, 2],
    [1, 3],
    [1, 7],
    [1, 13],
    [1, 17],
    [1, 19],
    [1, 21],
    [1, 30],
    [2, 3],
    [2, 7],
    [2, 8],
    [2, 9],
    [2, 13],
    [2, 27],
    [2, 28],
    [2, 32],
    [3, 7],
    [3, 12],
    [3, 13],
    [4, 6],
    [4, 10],
    [5, 6],
    [5, 10],
    [5, 16],
    [6, 16],
    [8, 30],
    [8, 32],
    [8, 33],
    [9, 33],
    [13, 33],
    [14, 32],
    [14, 33],
    [15, 32],
    [15, 33],
    [18, 32],
    [18, 33],
    [19, 33],
    [20, 32],
    [20, 33],
    [22, 32],
    [22, 33],
    [23, 25],
    [23, 27],
    [23, 29],
    [23, 32],
    [23, 33],
    [24, 25],
    [24, 27],
    [24, 31],
    [25, 31],
    [26, 29],
    [26, 33],
    [27, 33],
    [28, 31],
    [28, 33],
    [29, 32],
    [29, 33],
    [30, 32],
    [30, 33],
    [31, 32],
    [31, 33],
    [32, 33],
];

/// One of the lab's seven graphs.
pub struct LabGraph {
    /// Its name in the lab.
    pub name: String,
    /// The graph, with its caption widths (12 high).
    pub input: GraphInput,
    /// The crossings of the lab's reference force layout (networkx with grafeo-ui's settings).
    pub reference: u32,
    /// The crossings of Graphviz sfdp.
    pub sfdp: u32,
}

/// The lab's seven graphs (`data/lab.txt`), in its order: sample, grid, tree, clustered, sparse, florentine, karate.
/// The lab's sample differs from [`SAMPLE`] in one edge (17-23 for 17-18).
///
/// # Panics
///
/// If the file is malformed; it is checked in, and the tests read it.
#[must_use]
pub fn lab() -> Vec<LabGraph> {
    let mut graphs = Vec::new();
    let mut lines = include_str!("../data/lab.txt").lines().peekable();
    while let Some(head) = lines.next() {
        let words: Vec<&str> = head.split(' ').collect();
        let number = |i: usize| words[i].parse::<u32>().expect("a count");
        let widths = lines
            .next()
            .expect("captions follow the head")
            .split(' ')
            .map(|w| [w.parse().expect("a width"), 12.0])
            .collect();
        let mut edges = Vec::new();
        while let Some(line) = lines.next_if(|line| !line.starts_with("graph")) {
            let (a, b) = line.split_once(' ').expect("an edge");
            edges.push([a.parse().expect("a node"), b.parse().expect("a node")]);
        }
        graphs.push(LabGraph {
            name: words[1].to_owned(),
            input: GraphInput {
                caption: Some(widths),
                ..GraphInput::new(number(2), edges)
            },
            reference: number(3),
            sfdp: number(4),
        });
    }
    graphs
}

/// The lab's sample with its types (`data/lab-sample-typed.txt`): four kinds of node and six relationship types,
/// with its caption widths; the edges of [`lab`]'s sample, in another order.
///
/// # Panics
///
/// If the file is malformed; it is checked in, and the tests read it.
#[must_use]
pub fn lab_sample_typed() -> GraphInput {
    let rows: Vec<Vec<u32>> = include_str!("../data/lab-sample-typed.txt")
        .lines()
        .skip(1)
        .map(|line| {
            line.split(' ')
                .map(|x| x.parse().expect("a number"))
                .collect()
        })
        .collect();
    let (node_type, widths, rows) = (rows[0].clone(), &rows[1], &rows[2..]);
    GraphInput {
        node_type: Some(node_type),
        edge_type: Some(rows.iter().map(|r| r[2]).collect()),
        #[allow(clippy::cast_precision_loss, reason = "caption widths are small")]
        caption: Some(widths.iter().map(|&w| [w as f32, 12.0]).collect()),
        ..GraphInput::new(
            u32::try_from(widths.len()).expect("small"),
            rows.iter().map(|r| [r[0], r[1]]).collect(),
        )
    }
}

/// FNV-1a, 64 bits, over `bytes`.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

/// The hash of a gnm edge list: FNV-1a 64 over one `source,target\n` line per edge.
pub fn gnm_hash(edges: &[[u32; 2]]) -> u64 {
    let mut text = String::new();
    for [a, b] in edges {
        _ = writeln!(text, "{a},{b}");
    }
    fnv1a(text.as_bytes())
}

/// The hash of a clustered edge list: FNV-1a 64 over one `source,target,TYPE\n` line per edge.
pub fn clustered_hash(graph: &Clustered) -> u64 {
    let mut text = String::new();
    for ([a, b], kind) in graph.edges.iter().zip(&graph.kinds) {
        _ = writeln!(text, "{a},{b},{}", kind.name());
    }
    fnv1a(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `source>target L|S` lines, as grafeo-ui's vectors write them.
    fn first_ten(graph: &Clustered) -> String {
        graph.edges[..10]
            .iter()
            .zip(&graph.kinds)
            .map(|([a, b], kind)| format!("{a}>{b} {}", &kind.name()[..1]))
            .collect::<Vec<_>>()
            .join(" | ")
    }

    fn label_counts(graph: &Clustered) -> [u32; 10] {
        let mut counts = [0; 10];
        for &label in &graph.labels {
            counts[usize::from(label)] += 1;
        }
        counts
    }

    fn loops_and_repeats(edges: &[[u32; 2]]) -> (usize, usize) {
        let loops = edges.iter().filter(|[a, b]| a == b).count();
        let distinct: std::collections::HashSet<_> = edges.iter().collect();
        (loops, edges.len() - distinct.len())
    }

    /// grafeo-ui's reference vectors (its node 22.20 run of `largeResult`, 2026-11-30).
    #[test]
    fn clustered_matches_grafeo_uis_vectors() {
        let vectors: [(u32, u32, &str, [u8; 10], [u32; 10], (usize, usize)); 5] = [
            (
                1_000,
                4_000,
                "848>799 S | 860>863 L | 624>636 L | 105>440 S | 450>452 L | 286>292 L | 752>754 L | 371>264 S | 216>701 S | 88>107 L",
                [0, 1, 0, 1, 1, 0, 2, 3, 2, 1],
                [346, 237, 165, 87, 60, 35, 25, 13, 9, 23],
                (1, 248),
            ),
            (
                3_000,
                12_000,
                "2245>2264 L | 2558>2560 L | 1984>1990 L | 410>430 L | 2856>2865 L | 2446>2450 L | 2056>2071 L | 2852>2860 L | 439>2146 S | 2349>2621 S",
                [4, 4, 8, 0, 2, 2, 1, 0, 1, 4],
                [1106, 710, 405, 311, 169, 106, 58, 48, 27, 60],
                (1, 732),
            ),
            (
                5_000,
                20_000,
                "1365>2864 S | 864>872 L | 2569>2574 L | 1075>1088 L | 3475>3476 L | 3036>3053 L | 3995>2503 S | 70>2917 S | 1890>1906 L | 3355>3363 L",
                [2, 3, 0, 4, 0, 2, 1, 1, 6, 1],
                [1785, 1136, 767, 479, 290, 190, 123, 68, 59, 103],
                (0, 1190),
            ),
            (
                9_001,
                36_004,
                "2454>7701 S | 943>948 L | 3589>3605 L | 4140>4145 L | 7728>7748 L | 4523>4525 L | 5964>1297 S | 5424>3707 S | 5683>5701 L | 2530>474 S",
                [1, 0, 1, 0, 3, 2, 2, 1, 0, 2],
                [3239, 2112, 1308, 827, 517, 372, 233, 135, 93, 165],
                (1, 2206),
            ),
            (
                1_000,
                25_000,
                "278>295 L | 593>600 L | 729>748 L | 54>74 L | 371>384 L | 224>241 L | 165>222 S | 590>602 L | 467>486 L | 356>358 L",
                [1, 0, 0, 0, 2, 2, 0, 0, 0, 0],
                [386, 184, 166, 94, 55, 41, 17, 20, 17, 20],
                (6, 7398),
            ),
        ];
        for (nodes, edges, ten, labels, counts, extra) in vectors {
            let graph = clustered(nodes, edges);
            assert_eq!(first_ten(&graph), ten, "{nodes}/{edges}");
            assert_eq!(graph.labels[..10], labels, "{nodes}/{edges}");
            assert_eq!(label_counts(&graph), counts, "{nodes}/{edges}");
            assert_eq!(loops_and_repeats(&graph.edges), extra, "{nodes}/{edges}");
        }
    }

    /// The 20,000-node clustered vectors (computed here and by the lab's Python, 2026-12-01; grafeo-ui's to confirm):
    /// the first ten edges, labels and label counts, loops and repeated pairs.
    #[test]
    fn clustered_20k_matches_its_published_vectors() {
        let graph = clustered(20_000, 80_000);
        assert_eq!(
            first_ten(&graph),
            "12737>12741 L | 239>9173 S | 16211>3694 S | 15774>15780 L | 7168>559 S | 8464>8483 L | 16356>14880 S | 15907>8873 S | 13309>13326 L | 16396>16399 L"
        );
        assert_eq!(graph.labels[..10], [0, 0, 0, 1, 9, 7, 2, 2, 4, 6]);
        assert_eq!(
            label_counts(&graph),
            [7387, 4619, 2937, 1830, 1181, 732, 489, 266, 220, 339]
        );
        assert_eq!(loops_and_repeats(&graph.edges), (0, 4811));
    }

    /// The published vectors of docs/test-graphs.md: the first ten gnm edges and both families' hashes, as the lab's
    /// independent Python implementation computes them.
    #[test]
    fn both_families_match_the_published_vectors() {
        let vectors: [(u32, u32, &str, u64, u64); 6] = [
            (
                1_000,
                4_000,
                "435-668 | 552-276 | 107-639 | 376-985 | 445-703 | 315-671 | 170-39 | 875-154 | 609-633 | 672-38",
                0x7a7f_965f_bf68_d05b,
                0xf88a_d827_966d_51da,
            ),
            (
                3_000,
                12_000,
                "780-19 | 2756-2187 | 631-509 | 1181-751 | 148-506 | 1255-2991 | 1526-2002 | 59-2148 | 9-2225 | 1254-1172",
                0x4ec6_cd0e_7751_0208,
                0x7d69_5617_992c_fba8,
            ),
            (
                5_000,
                20_000,
                "708-4695 | 2325-2083 | 4844-1807 | 1314-1059 | 116-1903 | 3193-2142 | 3157-2119 | 198-1598 | 3705-1267 | 1392-1912",
                0x9740_dea2_2845_15a7,
                0x705f_d575_8b97_af51,
            ),
            (
                9_001,
                36_004,
                "5793-3699 | 3546-7891 | 8599-2725 | 3727-5768 | 7329-4927 | 6743-1612 | 8895-3263 | 1864-1953 | 1343-7249 | 1623-1251",
                0x8925_3b3d_f025_b685,
                0xdb46_c7ee_0fc8_45d5,
            ),
            (
                20_000,
                80_000,
                "14835-15867 | 7884-16094 | 12895-19351 | 13662-412 | 19402-4037 | 6426-12045 | 10686-449 | 16709-5987 | 344-18855 | 3748-18601",
                0xc6e1_d521_741b_df01,
                0x0213_0cec_8026_be49,
            ),
            (
                1_000,
                25_000,
                "471-30 | 750-949 | 334-323 | 908-950 | 372-379 | 452-903 | 0-922 | 191-413 | 8-53 | 459-654",
                0x1a01_77b0_6faa_e555,
                0x8f1f_6247_1975_379d,
            ),
        ];
        for (nodes, edges, ten, gnm_want, clustered_want) in vectors {
            let graph = gnm(nodes, edges);
            let first: Vec<String> = graph[..10]
                .iter()
                .map(|[a, b]| format!("{a}-{b}"))
                .collect();
            assert_eq!(first.join(" | "), ten, "{nodes}/{edges}");
            assert_eq!(gnm_hash(&graph), gnm_want, "gnm {nodes}/{edges}");
            assert_eq!(
                clustered_hash(&clustered(nodes, edges)),
                clustered_want,
                "clustered {nodes}/{edges}"
            );
        }
    }

    #[test]
    fn deep_tree_matches_grafeo_uis() {
        // grafeo-ui's deepTreeResult(1000), hashed as gnm's edges are
        let edges = deep_tree(1_000);
        assert_eq!(gnm_hash(&edges), 0xcb06_a6dd_a783_7119);
        let mut depth = vec![0; 1_000];
        for [parent, child] in edges {
            depth[child as usize] = depth[parent as usize] + 1;
        }
        assert_eq!(depth.iter().max(), Some(&29));
    }

    #[test]
    fn dag_and_communities_match_grafeo_uis() {
        assert_eq!(gnm_hash(&dag(500)), 0xa2fe_29b8_5b7e_6907);
        let (edges, group) = communities(9_001, 36_004);
        assert_eq!(gnm_hash(&edges), 0x8c60_e633_73ce_4465);
        assert_eq!(group.iter().max(), Some(&94));
        assert_eq!(
            gnm_hash(&communities(1_000, 4_000).0),
            0x9a83_ce3a_bb83_ed5f
        );
    }

    #[test]
    fn tiny_dags_and_communities_end() {
        assert_eq!(dag(1).len(), 0);
        assert_eq!(dag(2), [[0, 1]]);
        assert_eq!(dag(3).len(), 3);
        for n in 0..=10 {
            assert_eq!(communities(n, 2 * n).1.len(), n as usize, "{n}");
        }
    }

    #[test]
    fn gnm_has_distinct_edges_and_no_loops() {
        for (nodes, edges) in LADDER {
            let graph = gnm(nodes, edges);
            assert_eq!(graph.len(), edges as usize);
            assert!(graph.iter().all(|&[a, b]| a != b && a < nodes && b < nodes));
            let pairs: std::collections::HashSet<_> =
                graph.iter().map(|&[a, b]| (a.min(b), a.max(b))).collect();
            assert_eq!(pairs.len(), graph.len(), "{nodes}/{edges}");
        }
    }

    #[test]
    fn fnv1a_matches_its_published_vectors() {
        assert_eq!(fnv1a(b""), 0xCBF2_9CE4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xAF63_DC4C_8601_EC8C);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_F739_67E8);
    }
}
