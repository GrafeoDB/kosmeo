//! Crossing reduction within layers (after Gansner et al. 1993): long edges become chains of virtual nodes, one per layer
//! they cross. Two starting orders, breadth first from the sources and from the sinks, each get a few iterations; the
//! better one then gets up to [`ITERATIONS`], stopping after [`QUIT`] without real gain. An iteration sweeps down or
//! up, placing each layer's nodes at the weighted median of their neighbours in the layer before, then swaps
//! neighbours while that lowers crossings; every other pair of iterations reverses ties, so equal orders get tried
//! both ways. The order with the fewest crossings is kept (a tie moves to the newer). Crossings between two layers are
//! counted exactly in O(E log V) (Barth, Jünger and Mutzel 2004).

/// Iterations from each starting order.
pub const START_ITERATIONS: usize = 4;
/// Iterations from the better start at most.
pub const ITERATIONS: usize = 24;
/// Iterations without real gain before stopping.
pub const QUIT: usize = 8;
/// A gain counts as real below this share of the best so far (dot's `Convergence`).
const CONVERGENCE: f64 = 0.995;
/// Rounds of transposition per call at most, a bound the strict gains reach long before on these graphs.
const TRANSPOSE_ROUNDS: usize = 64;

/// A layered graph with its long edges split: nodes `0..real` are the input's, the rest virtual; every edge joins
/// two adjacent layers, top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct Layered {
    /// How many nodes are the input's.
    pub real: usize,
    /// Per node, its layer.
    pub layer: Vec<u32>,
    /// Edges `[upper, lower]` between adjacent layers.
    pub edges: Vec<[u32; 2]>,
    /// Per input edge, the chain of nodes it runs through, from its upper end to its lower end.
    pub chains: Vec<Vec<u32>>,
}

impl Layered {
    /// `edges` (each pointing down, `layer[b] > layer[a]`; self-loops and level edges dropped) with each one longer
    /// than a layer split into a chain of virtual nodes.
    ///
    /// # Panics
    ///
    /// If an edge points up, or the nodes outgrow `u32`.
    pub fn new(layer: &[u32], edges: &[[u32; 2]]) -> Self {
        let real = layer.len();
        let mut layer = layer.to_vec();
        let mut split = Vec::new();
        let mut chains = Vec::with_capacity(edges.len());
        for &[a, b] in edges {
            if layer[a as usize] >= layer[b as usize] {
                assert!(
                    a == b || layer[a as usize] == layer[b as usize],
                    "edges point down"
                );
                chains.push(Vec::new());
                continue;
            }
            let mut chain = vec![a];
            for l in layer[a as usize] + 1..layer[b as usize] {
                chain.push(u32::try_from(layer.len()).expect("nodes fit in u32"));
                layer.push(l);
            }
            chain.push(b);
            split.extend(chain.windows(2).map(|w| [w[0], w[1]]));
            chains.push(chain);
        }
        Self {
            real,
            layer,
            edges: split,
            chains,
        }
    }

    /// The nodes per layer, ordered for few crossings.
    pub fn order(&self) -> Vec<Vec<u32>> {
        self.order_with(crate::layers::SIMPLEX_UP_TO, 1.0)
    }

    /// [`Layered::order`] with equal swaps up to `equal_up_to` nodes (the option `equal_swaps_up_to`), and
    /// [`ITERATIONS`] and [`QUIT`] times `sweeps` (the `cross` dial), held to 0 to 10 (NaN is 0).
    pub fn order_with(&self, equal_up_to: usize, sweeps: f64) -> Vec<Vec<u32>> {
        let sweeps = if sweeps.is_nan() {
            0.0
        } else {
            sweeps.clamp(0.0, 10.0)
        };
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a dial of at most 10 times a small count"
        )]
        let scaled = |count: usize| (count as f64 * sweeps).round() as usize;
        let (iterations, quit) = (scaled(ITERATIONS), scaled(QUIT));
        let n = self.layer.len();
        let depth = self
            .layer
            .iter()
            .copied()
            .max()
            .map_or(0, |d| d as usize + 1);
        let (mut up, mut down) = (vec![Vec::new(); n], vec![Vec::new(); n]);
        for &[a, b] in &self.edges {
            down[a as usize].push(b);
            up[b as usize].push(a);
        }
        // Equal swaps up to `equal_up_to` nodes, by default network simplex's limit: on longest-path layers they
        // widened Brandes and Köpf by a fifth for 2 % fewer crossings (experiment 39; Steven, 2026-12-02)
        let plateau = self.real <= equal_up_to;
        let mut best: Vec<Vec<u32>> = Vec::new();
        let mut least = u64::MAX;
        // Each starting order, then the better one again for longer
        for pass in 0..3 {
            let (mut layers, rounds) = if pass < 2 {
                let mut layers = if pass == 0 {
                    self.initial(&up, &down, depth)
                } else {
                    self.initial(&down, &up, depth)
                };
                transpose(&mut layers, &up, &down, false);
                (layers, START_ITERATIONS)
            } else {
                (best.clone(), iterations)
            };
            let mut count = total_crossings(&layers, &down);
            if count <= least {
                least = count;
                best.clone_from(&layers);
            }
            let mut idle = 0;
            for iteration in 0..rounds {
                if count == 0 || idle >= quit {
                    break;
                }
                idle += 1;
                sweep(&mut layers, &up, &down, iteration, plateau);
                count = total_crossings(&layers, &down);
                if count <= least {
                    #[allow(clippy::cast_precision_loss, reason = "a ratio")]
                    if (count as f64) < CONVERGENCE * least as f64 {
                        idle = 0;
                    }
                    least = count;
                    best.clone_from(&layers);
                }
            }
            if least == 0 {
                break;
            }
        }
        if least > 0 {
            transpose(&mut best, &up, &down, false);
        }
        best
    }

    /// Breadth first from each node with no edge on the `from` side, in index order, along the `along` edges: each
    /// node's layer filled in the order it is reached (dot's `build_ranks`).
    fn initial(&self, from: &[Vec<u32>], along: &[Vec<u32>], depth: usize) -> Vec<Vec<u32>> {
        let n = self.layer.len();
        let mut layers = vec![Vec::new(); depth];
        let mut seen = vec![false; n];
        for start in (0..n).filter(|&v| from[v].is_empty()) {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut queue = std::collections::VecDeque::from([start]);
            while let Some(v) = queue.pop_front() {
                layers[self.layer[v] as usize].push(u32::try_from(v).expect("nodes fit in u32"));
                for &u in &along[v] {
                    if !seen[u as usize] {
                        seen[u as usize] = true;
                        queue.push_back(u as usize);
                    }
                }
            }
        }
        layers
    }
}

/// One iteration (dot's `mincross_step`): down on even iterations, up on odd ones, ties reversed on the first two of
/// every four; then transposition, with equal swaps on the other two when `plateau` allows them.
fn sweep(
    layers: &mut [Vec<u32>],
    up: &[Vec<u32>],
    down: &[Vec<u32>],
    iteration: usize,
    plateau: bool,
) {
    let n = up.len();
    let depth = layers.len();
    let reverse = iteration % 4 < 2;
    let downward = iteration.is_multiple_of(2);
    let range: Vec<usize> = if downward {
        (1..depth).collect()
    } else {
        (0..depth.saturating_sub(1)).rev().collect()
    };
    let mut place = vec![0_usize; n];
    for l in range {
        let (fixed, neighbours) = if downward { (l - 1, up) } else { (l + 1, down) };
        for (i, &v) in layers[fixed].iter().enumerate() {
            place[v as usize] = i;
        }
        reorder(&mut layers[l], neighbours, &place, reverse);
    }
    transpose(layers, up, down, plateau && !reverse);
}

/// Sorts `layer` by each node's weighted median position among its `neighbours` (positions `place`), dot's rule: a
/// node without neighbours keeps its place; ties keep the earlier order, or the reverse with `reverse`.
fn reorder(layer: &mut [u32], neighbours: &[Vec<u32>], place: &[usize], reverse: bool) {
    #[allow(clippy::cast_precision_loss, reason = "positions within a layer")]
    let medians: Vec<Option<f64>> = layer
        .iter()
        .map(|&v| {
            let mut at: Vec<f64> = neighbours[v as usize]
                .iter()
                .map(|&u| place[u as usize] as f64)
                .collect();
            at.sort_by(f64::total_cmp);
            let m = at.len();
            match m {
                0 => None,
                _ if m % 2 == 1 => Some(at[m / 2]),
                2 => Some(f64::midpoint(at[0], at[1])),
                _ => {
                    let (left, right) = (at[m / 2 - 1] - at[0], at[m - 1] - at[m / 2]);
                    Some(if left + right == 0.0 {
                        f64::midpoint(at[m / 2 - 1], at[m / 2])
                    } else {
                        (at[m / 2 - 1] * right + at[m / 2] * left) / (left + right)
                    })
                }
            }
        })
        .collect();
    // Nodes without a median keep their slot; the others are sorted into the remaining slots
    let at: Vec<f64> = medians.iter().map(|m| m.unwrap_or_default()).collect();
    let mut movable: Vec<usize> = (0..layer.len()).filter(|&i| medians[i].is_some()).collect();
    // The sort is stable, so ties keep their order
    if reverse {
        movable.reverse();
    }
    kosmeo_core::sort::nodes(&mut movable, &mut |a, b| at[a].total_cmp(&at[b]));
    let movable: Vec<u32> = movable.into_iter().map(|i| layer[i]).collect();
    let mut next = movable.into_iter();
    for (i, slot) in layer.iter_mut().enumerate() {
        if medians[i].is_some() {
            *slot = next.next().expect("one per movable slot");
        }
    }
}

/// Swaps neighbours in a layer while that lowers the crossings with both adjacent layers, until no layer gains
/// (dot's `transpose`): only layers next to a change are looked at again. With `equal`, a swap that keeps a non-zero
/// count also goes, to move off a plateau.
fn transpose(layers: &mut [Vec<u32>], up: &[Vec<u32>], down: &[Vec<u32>], equal: bool) {
    let n = up.len();
    let mut place = vec![0_usize; n];
    for layer in layers.iter() {
        for (i, &v) in layer.iter().enumerate() {
            place[v as usize] = i;
        }
    }
    // Crossings between the edges of `v` and `w` (v left of w) towards one adjacent layer
    let pair = |v: u32, w: u32, side: &[Vec<u32>], place: &[usize]| -> u64 {
        let mut count = 0;
        for &a in &side[v as usize] {
            for &b in &side[w as usize] {
                count += u64::from(place[a as usize] > place[b as usize]);
            }
        }
        count
    };
    let depth = layers.len();
    let mut candidate = vec![true; depth];
    for _ in 0..TRANSPOSE_ROUNDS {
        let mut gain = 0;
        for r in 0..depth {
            if !candidate[r] {
                continue;
            }
            candidate[r] = false;
            let layer = &mut layers[r];
            for i in 1..layer.len() {
                let (v, w) = (layer[i - 1], layer[i]);
                let now = pair(v, w, up, &place) + pair(v, w, down, &place);
                let swapped = pair(w, v, up, &place) + pair(w, v, down, &place);
                if swapped < now || (equal && now > 0 && swapped == now) {
                    layer.swap(i - 1, i);
                    place[v as usize] = i;
                    place[w as usize] = i - 1;
                    gain += now - swapped;
                    if r > 0 {
                        candidate[r - 1] = true;
                    }
                    if r + 1 < depth {
                        candidate[r + 1] = true;
                    }
                }
            }
        }
        if gain == 0 {
            break;
        }
    }
}

/// Crossings over every pair of adjacent layers.
pub fn total_crossings(layers: &[Vec<u32>], down: &[Vec<u32>]) -> u64 {
    layers
        .windows(2)
        .map(|pair| bilayer(&pair[0], &pair[1], down))
        .sum()
}

/// Crossings between two adjacent layers (Barth, Jünger and Mutzel 2004): the edges sorted by their upper end then
/// lower end, the lower ends' positions inserted into an accumulator tree, each counting those already inserted to
/// its right.
fn bilayer(upper: &[u32], lower: &[u32], down: &[Vec<u32>]) -> u64 {
    let mut place = std::collections::HashMap::with_capacity(lower.len());
    for (i, &v) in lower.iter().enumerate() {
        place.insert(v, i);
    }
    let mut ends: Vec<usize> = Vec::new();
    for &v in upper {
        let mut mine: Vec<usize> = down[v as usize]
            .iter()
            .filter_map(|u| place.get(u).copied())
            .collect();
        mine.sort_unstable();
        ends.extend(mine);
    }
    let mut first = 1;
    while first < lower.len() {
        first *= 2;
    }
    let size = 2 * first - 1;
    first -= 1;
    let mut tree = vec![0_u64; size.max(1)];
    let mut crossings = 0;
    for end in ends {
        let mut index = end + first;
        tree[index] += 1;
        while index > 0 {
            if index % 2 == 1 {
                crossings += tree[index + 1];
            }
            index = (index - 1) / 2;
            tree[index] += 1;
        }
    }
    crossings
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Crossings between two layers by checking every pair of edges.
    fn brute(upper: &[u32], lower: &[u32], down: &[Vec<u32>]) -> u64 {
        let at = |list: &[u32], v: u32| list.iter().position(|&x| x == v).expect("in layer");
        let mut edges = Vec::new();
        for &v in upper {
            for &u in &down[v as usize] {
                if lower.contains(&u) {
                    edges.push((at(upper, v), at(lower, u)));
                }
            }
        }
        let mut count = 0;
        for i in 0..edges.len() {
            for j in i + 1..edges.len() {
                let (a, b) = (edges[i], edges[j]);
                count += u64::from((a.0 < b.0 && a.1 > b.1) || (a.0 > b.0 && a.1 < b.1));
            }
        }
        count
    }

    #[test]
    fn the_accumulator_tree_counts_every_crossing() {
        let mut rng = kosmeo_core::rng::Rng::new(4);
        for _ in 0..50 {
            let (top, bottom) = (1 + rng.below(12), 1 + rng.below(12));
            let mut down = vec![Vec::new(); top + bottom];
            for _ in 0..rng.below(40) {
                let (a, b) = (rng.below(top), top + rng.below(bottom));
                down[a].push(u32::try_from(b).expect("small"));
            }
            let upper: Vec<u32> = (0..u32::try_from(top).expect("small")).collect();
            let mut lower: Vec<u32> = (top..top + bottom)
                .map(|v| u32::try_from(v).expect("small"))
                .collect();
            lower.reverse();
            assert_eq!(bilayer(&upper, &lower, &down), brute(&upper, &lower, &down));
        }
    }

    #[test]
    fn long_edges_become_chains_of_virtual_nodes() {
        let layered = Layered::new(&[0, 1, 3], &[[0, 1], [0, 2], [1, 2]]);
        assert_eq!(layered.layer, [0, 1, 3, 1, 2, 2]);
        assert_eq!(layered.chains[1], [0, 3, 4, 2]);
        assert!(
            layered
                .edges
                .iter()
                .all(|&[a, b]| layered.layer[b as usize] == layered.layer[a as usize] + 1)
        );
    }

    #[test]
    fn a_crossing_that_can_go_does_go() {
        // Layer 0: 0, 1; layer 1: 2, 3, reached as 3 then 2 from the top, edges 0-3 and 1-2 cross until reordered
        let layered = Layered::new(&[0, 0, 1, 1], &[[0, 3], [1, 2]]);
        let layers = layered.order();
        let mut down = vec![Vec::new(); 4];
        for &[a, b] in &layered.edges {
            down[a as usize].push(b);
        }
        assert_eq!(total_crossings(&layers, &down), 0);
    }

    #[test]
    fn sweeps_past_the_dials_range_end() {
        let layered = Layered::new(&[0, 0, 1, 1], &[[0, 3], [1, 2]]);
        let capped = layered.order_with(0, 10.0);
        assert_eq!(layered.order_with(0, f64::INFINITY), capped);
        assert_eq!(layered.order_with(0, f64::NAN), layered.order_with(0, 0.0));
    }

    #[test]
    fn sweeps_never_end_worse_than_they_start_and_are_deterministic() {
        let mut rng = kosmeo_core::rng::Rng::new(8);
        for _ in 0..10 {
            let n = 60;
            let layer: Vec<u32> = (0..n)
                .map(|v| u32::try_from(v / 10).expect("small"))
                .collect();
            let edges: Vec<[u32; 2]> = (0..150)
                .filter_map(|_| {
                    let (a, b) = (rng.below(n), rng.below(n));
                    (layer[a] < layer[b]).then(|| {
                        [
                            u32::try_from(a).expect("small"),
                            u32::try_from(b).expect("small"),
                        ]
                    })
                })
                .collect();
            let layered = Layered::new(&layer, &edges);
            let mut down = vec![Vec::new(); layered.layer.len()];
            for &[a, b] in &layered.edges {
                down[a as usize].push(b);
            }
            let depth = 6;
            let mut up = vec![Vec::new(); layered.layer.len()];
            for &[a, b] in &layered.edges {
                up[b as usize].push(a);
            }
            let start = total_crossings(&layered.initial(&up, &down, depth), &down);
            let layers = layered.order();
            assert!(total_crossings(&layers, &down) <= start);
            assert_eq!(layers, layered.order());
            // Every node once, in its own layer
            let mut all: Vec<u32> = layers.concat();
            all.sort_unstable();
            assert_eq!(
                all,
                (0..u32::try_from(layered.layer.len()).expect("small")).collect::<Vec<_>>()
            );
        }
    }
}
