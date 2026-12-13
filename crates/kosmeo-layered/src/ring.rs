//! The order of nodes around one circle, for few crossings (Baur and Brandes 2004). A greedy start: the next node is
//! the one with the most neighbours already placed, ties to the fewest still open, then the lowest index, so a part
//! of the graph is finished before the next begins. Then circular sifting: each node in turn, the busiest first, is
//! carried once around the circle by swaps with its neighbour, the change in crossings of each swap counted from the
//! two nodes' edges alone, and left where the count was lowest. Rounds repeat while they gain, up to [`ROUNDS`]. A
//! depth-first order from the main node and the input order are the other starts, kept when they cross less: depth
//! first puts any tree (and a plain cycle) on the circle without crossings, and sifting never adds one.

use std::cmp::Reverse;
use std::collections::BTreeSet;

/// Rounds of sifting at most.
pub const ROUNDS: usize = 4;
/// The most nodes sifted; above, the greedy order alone. A round costs O(n m log d) plus O(n^2) for the moves:
/// random graphs with 1.5 edges per node take 0.08 s at 1,000 nodes, 0.37 s at 2,000, 0.77 s at 3,000 and 2.8 s at
/// 5,000 (natively, experiment 41).
pub const SIFT_UP_TO: usize = 2_000;

/// The nodes in their order around the circle.
pub fn order(n: usize, edges: &[[u32; 2]], main: Option<usize>) -> Vec<u32> {
    order_with(n, edges, main, SIFT_UP_TO, kosmeo_core::CircleStart::Auto).0
}

/// [`order`] sifted up to `sift_up_to` nodes from the start `start` asks for, with the start kept (`"depth-first"`,
/// `"greedy"` or `"input"`).
pub fn order_with(
    n: usize,
    edges: &[[u32; 2]],
    main: Option<usize>,
    sift_up_to: usize,
    start: kosmeo_core::CircleStart,
) -> (Vec<u32>, &'static str) {
    let mut near = vec![Vec::new(); n];
    for &[a, b] in edges {
        if a != b {
            near[a as usize].push(b);
            near[b as usize].push(a);
        }
    }
    // The start `start` asks for; `Auto` keeps the one with the fewest crossings of the greedy order, depth first from
    // the main node (which puts a tree or a cycle on the circle with none) and the input order
    let (mut ring, kept) = match start {
        kosmeo_core::CircleStart::DepthFirst => (depth_first(&near, main), "depth-first"),
        kosmeo_core::CircleStart::Greedy => (greedy(&near), "greedy"),
        kosmeo_core::CircleStart::Input => (input_order(n), "input"),
        kosmeo_core::CircleStart::Auto => {
            // The fewest crossings; ties keep the earlier of greedy, depth first, input
            let first = greedy(&near);
            let mut best = (count(&first, edges), first, "greedy");
            for (ring, name) in [
                (depth_first(&near, main), "depth-first"),
                (input_order(n), "input"),
            ] {
                let crossed = count(&ring, edges);
                if crossed < best.0 {
                    best = (crossed, ring, name);
                }
            }
            (best.1, best.2)
        }
    };
    if (4..=sift_up_to).contains(&n) {
        let mut busiest: Vec<usize> = (0..n).collect();
        // In index order already, so equal degrees stay so
        kosmeo_core::sort::nodes(&mut busiest, &mut |a, b| near[b].len().cmp(&near[a].len()));
        for _ in 0..ROUNDS {
            let mut gained = false;
            for &v in &busiest {
                gained |= sift(&mut ring, &near, v);
            }
            if !gained {
                break;
            }
        }
    }
    (ring, kept)
}

/// The greedy start: most neighbours placed first, then fewest open, then the lowest index; each node joins the end
/// of the sequence nearer its placed neighbours (the back on a tie), so a cycle grows from both ends and closes.
fn greedy(near: &[Vec<u32>]) -> Vec<u32> {
    let n = near.len();
    let mut placed = vec![0_usize; n];
    let mut done = vec![false; n];
    let mut queue: BTreeSet<(Reverse<usize>, usize, usize)> =
        (0..n).map(|v| (Reverse(0), near[v].len(), v)).collect();
    let mut ring = std::collections::VecDeque::with_capacity(n);
    let mut at = vec![0_i64; n];
    let (mut front, mut back) = (0_i64, -1_i64);
    while let Some((_, _, v)) = queue.pop_first() {
        done[v] = true;
        let (mut to_front, mut to_back) = (0, 0);
        for &w in &near[v] {
            if done[w as usize] && w as usize != v {
                to_front += at[w as usize] - front;
                to_back += back - at[w as usize];
            }
        }
        if to_front < to_back {
            front -= 1;
            at[v] = front;
            ring.push_front(u32::try_from(v).expect("nodes fit in u32"));
        } else {
            back += 1;
            at[v] = back;
            ring.push_back(u32::try_from(v).expect("nodes fit in u32"));
        }
        for &w in &near[v] {
            let w = w as usize;
            if done[w] {
                continue;
            }
            let open = near[w].len() - placed[w];
            queue.remove(&(Reverse(placed[w]), open, w));
            placed[w] += 1;
            queue.insert((Reverse(placed[w]), open - 1, w));
        }
    }
    ring.into()
}

/// Carries `v` once around `ring` and leaves it where its edges cross the fewest others; whether that gained.
fn sift(ring: &mut Vec<u32>, near: &[Vec<u32>], v: usize) -> bool {
    let from = ring
        .iter()
        .position(|&w| w as usize == v)
        .expect("every node is on the ring");
    ring.remove(from);
    let m = ring.len();
    let mut index = vec![0_usize; near.len()];
    for (i, &w) in ring.iter().enumerate() {
        index[w as usize] = i;
    }
    // Where v's neighbours are, sorted, for counts by binary search
    let mut mine: Vec<usize> = near[v].iter().map(|&x| index[x as usize]).collect();
    mine.sort_unstable();
    let below = |at: usize| mine.partition_point(|&i| i < at);
    let upto = |at: usize| mine.partition_point(|&i| i <= at);
    // v sits just before `ring[slot % m]`; a swap with that node moves it one slot on
    let (mut change, mut best, mut best_slot) = (0_i64, 0_i64, from);
    for step in 0..m - 1 {
        let slot = (from + step) % m;
        let u = ring[slot] as usize;
        let at_u = upto(slot) - below(slot);
        let others = mine.len() - at_u;
        for &y in &near[u] {
            if y as usize == v {
                continue;
            }
            let to = index[y as usize];
            // v's neighbours strictly between u and y going round: their edges cross y's before the swap
            let less = if slot < to {
                below(to) - upto(slot)
            } else {
                mine.len() - upto(slot) + below(to)
            };
            let equal = upto(to) - below(to);
            let greater = others - less - equal;
            change += i64::try_from(greater).expect("small") - i64::try_from(less).expect("small");
        }
        if change < best {
            best = change;
            best_slot = slot + 1;
        }
    }
    ring.insert(best_slot % m, u32::try_from(v).expect("nodes fit in u32"));
    best < 0
}

/// Crossings of the chords with the nodes in `order`, in O(m log n): with the chords as `(low, high)` positions,
/// two cross when one starts strictly inside the other and ends strictly outside it. Going up the positions, each
/// chord counts the chords already open whose end lies strictly inside it; chords starting at the same position are
/// counted before any of them opens, so chords sharing an end never count.
pub fn count(order: &[u32], edges: &[[u32; 2]]) -> u64 {
    let n = order.len();
    let mut at = vec![0_usize; n];
    for (i, &v) in order.iter().enumerate() {
        at[v as usize] = i;
    }
    let mut starting: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &[a, b] in edges {
        let (a, b) = (at[a as usize], at[b as usize]);
        if a != b {
            starting[a.min(b)].push(a.max(b));
        }
    }
    // Ends of open chords in a Fenwick tree over positions
    let mut tree = vec![0_u64; n + 1];
    let below = |tree: &[u64], mut i: usize| {
        let mut sum = 0;
        while i > 0 {
            sum += tree[i];
            i &= i - 1;
        }
        sum
    };
    let mut total = 0;
    for (low, highs) in starting.iter().enumerate() {
        for &high in highs {
            // ends in (low, high): positions low + 1 ..= high - 1
            total += below(&tree, high) - below(&tree, low + 1);
        }
        for &high in highs {
            let mut i = high + 1;
            while i <= n {
                tree[i] += 1;
                i += i.isolate_lowest_one();
            }
        }
    }
    total
}

/// The nodes in index order.
fn input_order(n: usize) -> Vec<u32> {
    (0..u32::try_from(n).expect("nodes fit in u32")).collect()
}

/// Depth first from `main` (the busiest node when none, the lowest index on a tie), each node's neighbours in index
/// order, then each other part from its lowest node: the preorder.
fn depth_first(near: &[Vec<u32>], main: Option<usize>) -> Vec<u32> {
    let n = near.len();
    let start = main
        .filter(|&m| m < n)
        .or_else(|| (0..n).max_by_key(|&v| (near[v].len(), Reverse(v))));
    let mut seen = vec![false; n];
    let mut ring = Vec::with_capacity(n);
    for root in start.into_iter().chain(0..n) {
        if seen[root] {
            continue;
        }
        let mut stack = vec![root];
        while let Some(v) = stack.pop() {
            if seen[v] {
                continue;
            }
            seen[v] = true;
            ring.push(u32::try_from(v).expect("nodes fit in u32"));
            let mut next: Vec<u32> = near[v]
                .iter()
                .copied()
                .filter(|&w| !seen[w as usize])
                .collect();
            kosmeo_core::sort::ids(&mut next, &mut |a, b| b.cmp(&a));
            stack.extend(next.into_iter().map(|w| w as usize));
        }
    }
    ring
}

/// Crossings of the edges drawn as chords with the nodes around a circle in `order`: two edges with no end in common
/// cross when exactly one end of one lies between the ends of the other.
pub fn crossings(order: &[u32], edges: &[[u32; 2]]) -> u64 {
    let mut at = vec![0_usize; order.len()];
    for (i, &v) in order.iter().enumerate() {
        at[v as usize] = i;
    }
    let chords: Vec<(usize, usize)> = edges
        .iter()
        .filter(|&&[a, b]| a != b)
        .map(|&[a, b]| {
            let (a, b) = (at[a as usize], at[b as usize]);
            (a.min(b), a.max(b))
        })
        .collect();
    let mut count = 0;
    for (i, &(a, b)) in chords.iter().enumerate() {
        for &(c, d) in &chords[i + 1..] {
            if a == c || a == d || b == c || b == d {
                continue;
            }
            count += u64::from((a < c && c < b) != (a < d && d < b));
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use kosmeo_core::rng::Rng;

    fn shuffled(n: usize, seed: u64) -> Vec<u32> {
        let mut rng = Rng::new(seed);
        let mut label: Vec<u32> = (0..u32::try_from(n).expect("small")).collect();
        for i in (1..n).rev() {
            label.swap(i, rng.below(i + 1));
        }
        label
    }

    #[test]
    fn sifting_leaves_a_node_where_its_crossings_are_fewest() {
        let mut rng = Rng::new(5);
        for _ in 0..30 {
            let n = 3 + rng.below(12);
            let edges: Vec<[u32; 2]> = (0..rng.below(3 * n))
                .map(|_| {
                    [
                        u32::try_from(rng.below(n)).expect("small"),
                        u32::try_from(rng.below(n)).expect("small"),
                    ]
                })
                .collect();
            let mut near = vec![Vec::new(); n];
            for &[a, b] in &edges {
                if a != b {
                    near[a as usize].push(b);
                    near[b as usize].push(a);
                }
            }
            let start = shuffled(n, rng.below(1000) as u64);
            let v = rng.below(n);
            // Every place for v, counted whole
            let rest: Vec<u32> = start.iter().copied().filter(|&w| w as usize != v).collect();
            let fewest = (0..rest.len())
                .map(|slot| {
                    let mut ring = rest.clone();
                    ring.insert(slot, u32::try_from(v).expect("small"));
                    crossings(&ring, &edges)
                })
                .min()
                .expect("a slot");
            let mut ring = start.clone();
            sift(&mut ring, &near, v);
            assert_eq!(crossings(&ring, &edges), fewest, "n {n} v {v} {start:?}");
        }
    }

    #[test]
    fn the_fast_count_matches_every_pair() {
        let mut rng = Rng::new(6);
        for _ in 0..40 {
            let n = 2 + rng.below(30);
            let edges: Vec<[u32; 2]> = (0..rng.below(4 * n))
                .map(|_| {
                    [
                        u32::try_from(rng.below(n)).expect("small"),
                        u32::try_from(rng.below(n)).expect("small"),
                    ]
                })
                .collect();
            let ring = shuffled(n, rng.below(1000) as u64);
            assert_eq!(count(&ring, &edges), crossings(&ring, &edges));
        }
    }

    #[test]
    fn a_scrambled_tree_comes_out_without_crossings() {
        for (n, seed) in [(300, 11), (1_000, 12)] {
            let label = shuffled(n, seed);
            let mut rng = Rng::new(seed);
            let edges: Vec<[u32; 2]> = (1..n).map(|v| [label[rng.below(v)], label[v]]).collect();
            assert_eq!(count(&order(n, &edges, None), &edges), 0, "{n}");
        }
    }

    #[test]
    fn a_scrambled_cycle_comes_out_without_crossings() {
        let label = shuffled(30, 1);
        let edges: Vec<[u32; 2]> = (0..30).map(|i| [label[i], label[(i + 1) % 30]]).collect();
        assert!(crossings(&(0..30).collect::<Vec<u32>>(), &edges) > 0);
        assert_eq!(crossings(&order(30, &edges, None), &edges), 0);
    }

    #[test]
    fn an_outerplanar_graph_and_separate_parts_come_out_without_crossings() {
        // Two scrambled cycles of 12, each with chords from one node that don't cross on its own circle
        let label = shuffled(24, 2);
        let mut edges = Vec::new();
        for part in 0..2 {
            let at = |i: usize| label[part * 12 + i % 12];
            edges.extend((0..12).map(|i| [at(i), at(i + 1)]));
            edges.extend((2..11).map(|i| [at(0), at(i)]));
        }
        assert_eq!(crossings(&order(24, &edges, None), &edges), 0);
    }

    #[test]
    fn the_order_holds_every_node_once_and_is_deterministic() {
        let mut rng = Rng::new(3);
        for _ in 0..10 {
            let n = 40;
            let edges: Vec<[u32; 2]> = (0..80)
                .map(|_| {
                    [
                        u32::try_from(rng.below(n)).expect("small"),
                        u32::try_from(rng.below(n)).expect("small"),
                    ]
                })
                .collect();
            let ring = order(n, &edges, None);
            let mut all = ring.clone();
            all.sort_unstable();
            assert_eq!(all, (0..40).collect::<Vec<u32>>());
            assert_eq!(ring, order(n, &edges, None));
            // Far below the input order's crossings on a random graph
            let plain = crossings(&(0..40).collect::<Vec<u32>>(), &edges);
            assert!(
                crossings(&ring, &edges) * 2 < plain,
                "{} against {plain}",
                crossings(&ring, &edges)
            );
        }
    }
}
