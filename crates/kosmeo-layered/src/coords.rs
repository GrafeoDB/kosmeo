//! Coordinate assignment (Brandes and Köpf 2001, structured as dagre's port): each node aligned with a median
//! neighbour in the layer before, four times (from above and below, from the left and the right), each alignment's
//! blocks packed as far left as their nodes' boxes allow; then all four shifted onto the narrowest and each node
//! placed at the mean of its two middle values. Chains of virtual nodes stay straight where no other segment
//! crosses them (type-1 conflicts). Linear in nodes and edges.

use std::collections::BTreeSet;

/// Per node, its x: `layers` the nodes per layer in order, `edges` `[upper, lower]` between adjacent layers, `real`
/// how many nodes are real (the rest virtual), `half` each node's half width, `gap` between two real nodes beyond
/// their halves and `edge_gap` when a virtual node is involved.
pub fn place(
    layers: &[Vec<u32>],
    edges: &[[u32; 2]],
    real: usize,
    half: &[f64],
    gap: f64,
    edge_gap: f64,
) -> Vec<f64> {
    let n = half.len();
    let (mut up, mut down) = (vec![Vec::new(); n], vec![Vec::new(); n]);
    for &[a, b] in edges {
        down[a as usize].push(b);
        up[b as usize].push(a);
    }
    let conflicts = type_one(layers, &up, real);
    let separation =
        |a: usize, b: usize| half[a] + half[b] + if a < real && b < real { gap } else { edge_gap };
    let mut all = Vec::with_capacity(4);
    for from_above in [true, false] {
        for from_left in [true, false] {
            let mut ordered: Vec<Vec<u32>> = if from_above {
                layers.to_vec()
            } else {
                layers.iter().rev().cloned().collect()
            };
            if !from_left {
                for layer in &mut ordered {
                    layer.reverse();
                }
            }
            let neighbours = if from_above { &up } else { &down };
            let root = vertical(&ordered, neighbours, &conflicts, n);
            let mut x = horizontal(&ordered, &root, &separation);
            if !from_left {
                for value in &mut x {
                    *value = -*value;
                }
            }
            all.push(x);
        }
    }
    balance(&mut all, half)
}

/// Per node, its x: network simplex on an auxiliary graph whose ranks are the x coordinates (Gansner
/// et al. 1993, section 4). Neighbours in a row are kept their separation apart; each edge gets a node of its own,
/// joined to both ends, whose weight pulls them into line: 1 between real nodes, 2 with one virtual end, 8 between
/// two virtual nodes, so long edges run straightest. Arguments as [`place`]; separations are rounded up to whole
/// units. `start` is a placement in the same order to begin from, if there is one: a good one saves most of the work.
///
/// # Panics
///
/// Never in practice: node and edge counts come from `u32` indices.
pub fn simplex(
    layers: &[Vec<u32>],
    edges: &[[u32; 2]],
    real: usize,
    half: &[f64],
    gap: f64,
    edge_gap: f64,
    start: Option<&[f64]>,
) -> Vec<f64> {
    let n = half.len();
    let id = |v: usize| u32::try_from(v).expect("nodes fit in u32");
    let mut aux: Vec<(u32, u32, i64, i64)> = Vec::new();
    for layer in layers {
        for pair in layer.windows(2) {
            let (a, b) = (pair[0] as usize, pair[1] as usize);
            let sep = half[a] + half[b] + if a < real && b < real { gap } else { edge_gap };
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a separation in layout units, far inside i64"
            )]
            let length = sep.ceil() as i64;
            aux.push((pair[0], pair[1], 0, length));
        }
    }
    let start = start.map(|x| {
        #[allow(
            clippy::cast_possible_truncation,
            reason = "coordinates in layout units, far inside i64"
        )]
        let mut from: Vec<i64> = x.iter().map(|x| x.round() as i64).collect();
        // Rounded, two neighbours may have come too close; so far `aux` holds the rows, each from its left end
        for &(a, b, _, length) in &aux {
            from[b as usize] = from[b as usize].max(from[a as usize] + length);
        }
        // An edge's own node at its left end
        from.resize(n + edges.len(), 0);
        for (e, &[a, b]) in edges.iter().enumerate() {
            from[n + e] = from[a as usize].min(from[b as usize]);
        }
        from
    });
    for (e, &[a, b]) in edges.iter().enumerate() {
        let k = id(n + e);
        let weight = match (a as usize >= real, b as usize >= real) {
            (false, false) => 1,
            (true, true) => 8,
            _ => 2,
        };
        aux.push((k, a, weight, 0));
        aux.push((k, b, weight, 0));
    }
    let rank = crate::layers::ranks(n + edges.len(), &aux, start);
    #[allow(clippy::cast_precision_loss, reason = "coordinates in layout units")]
    let x = rank[..n].iter().map(|&r| r as f64).collect();
    x
}

/// Segments that cross a segment between two virtual nodes (an inner segment), as unordered node pairs: those are
/// not aligned, so chains of virtual nodes stay straight.
fn type_one(layers: &[Vec<u32>], up: &[Vec<u32>], real: usize) -> BTreeSet<(u32, u32)> {
    let mut conflicts = BTreeSet::new();
    let n = up.len();
    let mut order = vec![0_usize; n];
    for layer in layers {
        for (i, &v) in layer.iter().enumerate() {
            order[v as usize] = i;
        }
    }
    let virtual_node = |v: u32| v as usize >= real;
    for pair in layers.windows(2) {
        let (previous, layer) = (&pair[0], &pair[1]);
        let (mut k0, mut scan) = (0, 0);
        for (i, &v) in layer.iter().enumerate() {
            // The upper end of v's inner segment, if v and its upper neighbour are both virtual
            let inner = if virtual_node(v) {
                up[v as usize].iter().copied().find(|&u| virtual_node(u))
            } else {
                None
            };
            let k1 = inner.map_or(previous.len(), |u| order[u as usize]);
            if inner.is_some() || i + 1 == layer.len() {
                for &scanned in &layer[scan..=i] {
                    for &u in &up[scanned as usize] {
                        let at = order[u as usize];
                        if (at < k0 || k1 < at) && !(virtual_node(u) && virtual_node(scanned)) {
                            conflicts.insert((u.min(scanned), u.max(scanned)));
                        }
                    }
                }
                scan = i + 1;
                k0 = k1;
            }
        }
    }
    conflicts
}

/// Blocks: each node aligned with a median neighbour in the layer before, left to right, never crossing an earlier
/// alignment or a conflict. Returns each node's block root.
fn vertical(
    layers: &[Vec<u32>],
    neighbours: &[Vec<u32>],
    conflicts: &BTreeSet<(u32, u32)>,
    n: usize,
) -> Vec<usize> {
    let mut root: Vec<usize> = (0..n).collect();
    let mut align: Vec<usize> = (0..n).collect();
    let mut position = vec![0_usize; n];
    for layer in layers {
        for (i, &v) in layer.iter().enumerate() {
            position[v as usize] = i;
        }
    }
    for layer in layers {
        let mut previous: isize = -1;
        for &v in layer {
            let v = v as usize;
            let mut ws: Vec<usize> = neighbours[v].iter().map(|&w| w as usize).collect();
            if ws.is_empty() {
                continue;
            }
            kosmeo_core::sort::nodes(&mut ws, &mut |a, b| position[a].cmp(&position[b]));
            let middle = ws.len() - 1;
            for i in middle / 2..=middle.div_ceil(2) {
                let w = ws[i];
                let at = isize::try_from(position[w]).expect("positions fit");
                let id = |x: usize| u32::try_from(x).expect("nodes fit in u32");
                let pair = (id(v.min(w)), id(v.max(w)));
                if align[v] == v && previous < at && !conflicts.contains(&pair) {
                    align[w] = v;
                    root[v] = root[w];
                    align[v] = root[v];
                    previous = at;
                }
            }
        }
    }
    root
}

/// Each block packed as far left as the blocks to its left allow, then pulled right towards the blocks to its right
/// where that is free; every node takes its block root's x.
fn horizontal(
    layers: &[Vec<u32>],
    root: &[usize],
    separation: &dyn Fn(usize, usize) -> f64,
) -> Vec<f64> {
    let n = root.len();
    // The block graph: an edge from the block of each node to the block of its right neighbour, the widest separation
    let mut right: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    let mut left: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    for layer in layers {
        for pair in layer.windows(2) {
            let (u, v) = (pair[0] as usize, pair[1] as usize);
            let (from, to, sep) = (root[u], root[v], separation(u, v));
            match right[from].iter_mut().find(|(t, _)| *t == to) {
                Some(edge) => edge.1 = edge.1.max(sep),
                None => right[from].push((to, sep)),
            }
        }
    }
    for from in 0..n {
        for &(to, sep) in &right[from] {
            left[to].push((from, sep));
        }
    }
    // Blocks in a topological order of the block graph (left to right), lowest root first among the ready ones
    let blocks: Vec<usize> = (0..n).filter(|&v| root[v] == v).collect();
    let mut into = vec![0_usize; n];
    for &b in &blocks {
        for &(to, _) in &right[b] {
            into[to] += 1;
        }
    }
    let mut ready = kosmeo_core::sort::set(blocks.iter().copied().filter(|&b| into[b] == 0));
    let mut order = Vec::with_capacity(blocks.len());
    while let Some(b) = ready.pop_first() {
        order.push(b);
        for &(to, _) in &right[b] {
            into[to] -= 1;
            if into[to] == 0 {
                ready.insert(to);
            }
        }
    }
    let mut x = vec![0.0; n];
    for &b in &order {
        x[b] = left[b]
            .iter()
            .map(|&(from, sep)| x[from] + sep)
            .fold(0.0, f64::max);
    }
    for &b in order.iter().rev() {
        let limit = right[b]
            .iter()
            .map(|&(to, sep)| x[to] - sep)
            .fold(f64::INFINITY, f64::min);
        if limit.is_finite() {
            x[b] = x[b].max(limit);
        }
    }
    (0..n).map(|v| x[root[v]]).collect()
}

/// The four alignments shifted onto the narrowest (the left ones by their left edge, the right ones by their right),
/// then each node at the mean of its two middle values.
fn balance(all: &mut [Vec<f64>], half: &[f64]) -> Vec<f64> {
    let extent = |x: &[f64]| {
        let low = (0..x.len())
            .map(|v| x[v] - half[v])
            .fold(f64::INFINITY, f64::min);
        let high = (0..x.len())
            .map(|v| x[v] + half[v])
            .fold(f64::NEG_INFINITY, f64::max);
        (low, high)
    };
    let narrowest = (0..all.len())
        .min_by(|&a, &b| {
            let (la, ha) = extent(&all[a]);
            let (lb, hb) = extent(&all[b]);
            (ha - la).total_cmp(&(hb - lb)).then(a.cmp(&b))
        })
        .expect("four alignments");
    let (low, high) = {
        let target = &all[narrowest];
        (
            target.iter().copied().fold(f64::INFINITY, f64::min),
            target.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    for (i, x) in all.iter_mut().enumerate() {
        if i == narrowest {
            continue;
        }
        // Alignments 0 and 2 are from the left, 1 and 3 from the right
        let delta = if i % 2 == 0 {
            low - x.iter().copied().fold(f64::INFINITY, f64::min)
        } else {
            high - x.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        };
        for value in x.iter_mut() {
            *value += delta;
        }
    }
    let n = all[0].len();
    (0..n)
        .map(|v| {
            let mut values = [all[0][v], all[1][v], all[2][v], all[3][v]];
            values.sort_by(f64::total_cmp);
            f64::midpoint(values[1], values[2])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(layers: &[Vec<u32>], edges: &[[u32; 2]], real: usize) -> Vec<f64> {
        let n = layers.iter().map(Vec::len).sum();
        place(layers, edges, real, &vec![5.0; n], 20.0, 5.0)
    }

    #[test]
    fn a_path_is_drawn_straight() {
        let x = placed(
            &[vec![0], vec![1], vec![2], vec![3]],
            &[[0, 1], [1, 2], [2, 3]],
            4,
        );
        assert!(x.iter().all(|&v| (v - x[0]).abs() < 1e-9), "{x:?}");
    }

    #[test]
    fn nodes_keep_their_order_and_their_room() {
        // Two layers: 0, 1, 2 over 3, 4, 5, 6, edges fanning out
        let layers = [vec![0, 1, 2], vec![3, 4, 5, 6]];
        let edges = [[0, 3], [0, 4], [1, 5], [2, 5], [2, 6]];
        let x = placed(&layers, &edges, 7);
        for layer in &layers {
            for pair in layer.windows(2) {
                let (a, b) = (pair[0] as usize, pair[1] as usize);
                assert!(x[b] - x[a] >= 5.0 + 5.0 + 20.0 - 1e-9, "{a} {b}: {x:?}");
            }
        }
    }

    #[test]
    fn a_parent_sits_between_its_two_children() {
        let x = placed(&[vec![0], vec![1, 2]], &[[0, 1], [0, 2]], 3);
        assert!(x[1] < x[0] && x[0] < x[2], "{x:?}");
        assert!(
            (x[0] - f64::midpoint(x[1], x[2])).abs() < 1e-9,
            "balanced: {x:?}"
        );
    }

    #[test]
    fn a_chain_of_virtual_nodes_stays_straight() {
        // Real 0 over virtual 3 over virtual 4 over real 2; real 1 beside, linked to 2
        let layers = [vec![0, 1], vec![3], vec![4], vec![2]];
        let edges = [[0, 3], [3, 4], [4, 2], [1, 3]];
        let x = placed(&layers, &edges, 3);
        assert!((x[3] - x[4]).abs() < 1e-9, "{x:?}");
    }
}
