//! Layer assignment: each node to a layer, every edge pointing at least one layer down. Network simplex (Gansner,
//! Koutsofios, North and Vo 1993; incremental) finds the layering with the shortest total edge
//! span; longest path, its start, is linear and serves above [`SIMPLEX_UP_TO`] nodes. Edges are those of an acyclic
//! graph (see [`crate::cycles`]); repeated edges weigh more, self-loops are ignored.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// The most nodes network simplex runs on; above, longest path. Set from measurement (experiments 29 and 32): the
/// largest size where it stays a small share of an interactive layout, 15 ms natively at 1,000 nodes (two edges per
/// node), against 163 ms at 2,000 and 3 s at 3,000, where degenerate exchanges (the entering edge already tight)
/// make up nearly all of the work.
// shortcut: no anti-cycling rule (Cunningham's strongly feasible trees) beyond the rotating search, which would let
// the limit rise past 1,000
pub const SIMPLEX_UP_TO: usize = 1_000;

/// Each node's layer, 0 at the top: network simplex up to [`SIMPLEX_UP_TO`] nodes, longest path above.
pub fn assign(n: usize, edges: &[[u32; 2]]) -> Vec<u32> {
    assign_up_to(n, edges, SIMPLEX_UP_TO)
}

/// [`assign`] with network simplex up to `up_to` nodes (the option `simplex_up_to`).
pub fn assign_up_to(n: usize, edges: &[[u32; 2]], up_to: usize) -> Vec<u32> {
    let graph = Dag::new(n, edges);
    let rank = if n <= up_to {
        graph.network_simplex()
    } else {
        graph.longest_path()
    };
    normalise(&rank)
}

/// Each node's layer by longest path alone (the measurement of `SIMPLEX_UP_TO`).
pub fn longest(n: usize, edges: &[[u32; 2]]) -> Vec<u32> {
    normalise(&Dag::new(n, edges).longest_path())
}

/// Each node's layer by network simplex at any size (the measurement of `SIMPLEX_UP_TO`).
pub fn simplex(n: usize, edges: &[[u32; 2]]) -> Vec<u32> {
    normalise(&Dag::new(n, edges).network_simplex())
}

/// Each node's layer by network simplex stopped after `exchanges` exchanges (the measurement of `SIMPLEX_UP_TO`):
/// every exchange keeps the layering feasible and never lengthens it, so stopping early is still a layering.
pub fn simplex_capped(n: usize, edges: &[[u32; 2]], exchanges: usize) -> Vec<u32> {
    let dag = Dag::new(n, edges);
    normalise(&dag.network_simplex_from(dag.longest_path(), false, exchanges))
}

/// Each node's layer by the reference network simplex, which recomputes every cut value at each exchange (the
/// measurement of `SIMPLEX_UP_TO`).
pub fn simplex_full(n: usize, edges: &[[u32; 2]]) -> Vec<u32> {
    normalise(&Dag::new(n, edges).network_simplex_full())
}

/// The ranks network simplex gives `n` nodes joined by `(tail, head, weight, minlen)` edges (acyclic): every head
/// at least `minlen` past its tail, the weighted sum of `rank(head) - rank(tail)` least, the lowest rank 0. Used for
/// coordinates too (`crate::coords::simplex`). It starts from the ranks `start`, which must keep every edge its
/// length, or from longest path: the nearer the start is to the least sum, the sooner it is done.
pub fn ranks(n: usize, edges: &[(u32, u32, i64, i64)], start: Option<Vec<i64>>) -> Vec<i64> {
    let dag = Dag::with_lengths(n, edges);
    let start = start.unwrap_or_else(|| dag.longest_path());
    let rank = dag.network_simplex_from(start, true, usize::MAX);
    let low = rank.iter().copied().min().unwrap_or(0);
    rank.iter().map(|&r| r - low).collect()
}

/// Tree edges with a negative cut value looked at before taking the most negative (dot's `searchsize`).
const SEARCH_SIZE: usize = 30;

/// The layers shifted so the top one is 0.
fn normalise(rank: &[i64]) -> Vec<u32> {
    let low = rank.iter().copied().min().unwrap_or(0);
    rank.iter()
        .map(|&r| u32::try_from(r - low).expect("layers fit in u32"))
        .collect()
}

/// The acyclic graph with repeated edges merged into weights.
struct Dag {
    n: usize,
    /// `(tail, head, weight)`.
    edges: Vec<(usize, usize, i64)>,
    /// Per node, its edges' indices, in and out.
    incident: Vec<Vec<usize>>,
    /// Per edge, how far below its tail its head must be at least: 1 for layers, a separation for coordinates.
    minlen: Vec<i64>,
}

impl Dag {
    fn new(n: usize, list: &[[u32; 2]]) -> Self {
        let mut merged: std::collections::BTreeMap<(usize, usize), i64> =
            std::collections::BTreeMap::new();
        for &[a, b] in list {
            if a != b {
                *merged.entry((a as usize, b as usize)).or_default() += 1;
            }
        }
        let edges: Vec<(usize, usize, i64)> =
            merged.into_iter().map(|((a, b), w)| (a, b, w)).collect();
        let minlen = vec![1; edges.len()];
        Self::from_parts(n, edges, minlen)
    }

    /// The graph of `(tail, head, weight, minlen)` edges as given, none merged.
    fn with_lengths(n: usize, list: &[(u32, u32, i64, i64)]) -> Self {
        let edges = list
            .iter()
            .map(|&(a, b, w, _)| (a as usize, b as usize, w))
            .collect();
        let minlen = list.iter().map(|&(_, _, _, length)| length).collect();
        Self::from_parts(n, edges, minlen)
    }

    fn from_parts(n: usize, edges: Vec<(usize, usize, i64)>, minlen: Vec<i64>) -> Self {
        let mut incident = vec![Vec::new(); n];
        for (e, &(a, b, _)) in edges.iter().enumerate() {
            incident[a].push(e);
            incident[b].push(e);
        }
        Self {
            n,
            edges,
            incident,
            minlen,
        }
    }

    /// Sinks at 0, every other node one above its highest child (ranks grow downwards from negative).
    fn longest_path(&self) -> Vec<i64> {
        let mut out = vec![Vec::new(); self.n];
        let mut into = vec![0_usize; self.n];
        for (e, &(a, b, _)) in self.edges.iter().enumerate() {
            out[a].push((b, e));
            into[b] += 1;
        }
        // Topological order (Kahn, lowest index first), then ranks from the bottom up
        let mut ready = kosmeo_core::sort::set((0..self.n).filter(|&v| into[v] == 0));
        let mut order = Vec::with_capacity(self.n);
        while let Some(v) = ready.pop_first() {
            order.push(v);
            for &(u, _) in &out[v] {
                into[u] -= 1;
                if into[u] == 0 {
                    ready.insert(u);
                }
            }
        }
        let mut rank = vec![0_i64; self.n];
        for &v in order.iter().rev() {
            rank[v] = out[v]
                .iter()
                .map(|&(u, e)| rank[u] - self.minlen[e])
                .min()
                .unwrap_or(0);
        }
        rank
    }

    fn slack(&self, rank: &[i64], e: usize) -> i64 {
        let (a, b, _) = self.edges[e];
        rank[b] - rank[a] - self.minlen[e]
    }

    /// Network simplex recomputing every cut value at each exchange (dagre's structure): the reference the incremental
    /// version is checked against.
    fn network_simplex_full(&self) -> Vec<i64> {
        let mut rank = self.longest_path();
        let mut tree = Tree::new(self.n, self.edges.len());
        // One tree per component
        let mut done = vec![false; self.n];
        for start in 0..self.n {
            if done[start] {
                continue;
            }
            let members = self.feasible_tree(start, &mut rank, &mut tree);
            for &v in &members {
                done[v] = true;
            }
            tree.number(self, start);
            tree.cut_values(self, &members);
            // Bounded: each exchange lowers the total span, which is at most edges x nodes
            while let Some(leave) = tree.negative(&members) {
                let enter = self.enter(&tree, leave, &members, &rank);
                tree.exchange(leave, enter);
                tree.number(self, start);
                tree.cut_values(self, &members);
                tree.update_ranks(self, start, &mut rank);
            }
        }
        rank
    }

    /// Network simplex as dot runs it (Graphviz `ns.c`): the leaving edge from a bounded search of the tree edges,
    /// the entering edge from the smaller side only, and after each exchange only that side's ranks moved, only the
    /// cut values on the tree path between the entering edge's ends updated, and only the subtree under their lowest
    /// common ancestor renumbered.
    fn network_simplex(&self) -> Vec<i64> {
        self.network_simplex_from(self.longest_path(), false, usize::MAX)
    }

    /// [`Dag::network_simplex`] from the ranks given, stopped after `exchanges` exchanges over all components, with
    /// dot's left-right balance after each component when `balance` is set: a tree edge whose cut value is 0 can move
    /// its subtree without changing the cost, and the subtree moves to the middle of the room it has, so a parent sits
    /// over the middle of its children, not at one end.
    fn network_simplex_from(
        &self,
        mut rank: Vec<i64>,
        balance: bool,
        mut exchanges: usize,
    ) -> Vec<i64> {
        let mut tree = Tree::new(self.n, self.edges.len());
        let mut done = vec![false; self.n];
        for start in 0..self.n {
            if done[start] {
                continue;
            }
            let first = tree.list.len();
            let members = self.feasible_tree(start, &mut rank, &mut tree);
            for &v in &members {
                done[v] = true;
            }
            tree.number(self, start);
            tree.cut_values(self, &members);
            let mut from = first;
            while exchanges > 0
                && let Some(leave) = tree.leave(first, &mut from)
            {
                exchanges -= 1;
                let enter = self
                    .enter_below(&tree, leave, &rank)
                    .expect("a feasible layering always has an entering edge");
                tree.update(self, leave, enter, &mut rank);
            }
            if balance {
                for at in first..tree.list.len() {
                    let e = tree.list[at];
                    if tree.cut[e] != 0 {
                        continue;
                    }
                    let Some(enter) = self.enter_below(&tree, e, &rank) else {
                        continue;
                    };
                    let room = self.slack(&rank, enter);
                    if room > 1 {
                        let (a, b, _) = self.edges[e];
                        let (down, shift) = if tree.lim[a] < tree.lim[b] {
                            (a, -(room / 2))
                        } else {
                            (b, room / 2)
                        };
                        tree.shift_below(self, down, shift, &mut rank);
                    }
                }
            }
        }
        rank
    }

    /// The entering edge for `leave`: from the subtree below it (the side with the smaller numbering), the edge
    /// with the least slack between that subtree and the rest, pointing the way that keeps the layering feasible.
    fn enter_below(&self, tree: &Tree, leave: usize, rank: &[i64]) -> Option<usize> {
        let (a, b, _) = self.edges[leave];
        // The lower end: in-edges into its subtree when it is the tail, out-edges from it when it is the head
        let (down, inward) = if tree.lim[a] < tree.lim[b] {
            (a, true)
        } else {
            (b, false)
        };
        let (low, lim) = (tree.low[down], tree.lim[down]);
        let below = |v: usize| low <= tree.lim[v] && tree.lim[v] <= lim;
        let mut best: Option<(i64, usize)> = None;
        let mut stack = vec![down];
        while let Some(v) = stack.pop() {
            for &e in &self.incident[v] {
                let (tail, head, _) = self.edges[e];
                if tree.in_tree[e] {
                    let other = if tail == v { head } else { tail };
                    if tree.parent_edge[other] == e {
                        stack.push(other);
                    }
                    continue;
                }
                let crosses = if inward {
                    head == v && !below(tail)
                } else {
                    tail == v && !below(head)
                };
                if crosses {
                    let s = self.slack(rank, e);
                    if best.is_none_or(|(least, at)| (s, e) < (least, at)) {
                        best = Some((s, e));
                    }
                }
            }
        }
        best.map(|(_, e)| e)
    }

    /// A spanning tree of `start`'s component made of tight edges (slack 0), shifting the tree's ranks towards the
    /// nearest non-tree node when none is tight. Returns the component's nodes.
    ///
    /// The shift is kept apart and added at the end, so a step costs the edges it brings in, not the whole tree.
    fn feasible_tree(&self, start: usize, rank: &mut [i64], tree: &mut Tree) -> Vec<usize> {
        let mut members = vec![start];
        tree.inside[start] = true;
        // How far the tree has moved, and had moved when each member joined
        let mut moved = 0;
        let mut joined = vec![0];
        // The edges that left the tree when their inner end joined, as `(slack at no move, edge)`: those out of it,
        // whose heads a move brings nearer, and those into it, whose tails a move leaves farther
        let mut waiting = [BinaryHeap::new(), BinaryHeap::new()];
        let signs = [1, -1];
        let mut next = 0;
        // The edges a move made tight
        let mut tight: Vec<usize> = Vec::new();
        loop {
            for edge in tight.drain(..) {
                self.join(edge, moved, tree, &mut members, &mut joined);
            }
            // Grow along tight edges
            while next < members.len() {
                let node = members[next];
                let own = rank[node] + moved - joined[next];
                for &edge in &self.incident[node] {
                    let (tail, head, _) = self.edges[edge];
                    let (side, other) = if tail == node { (0, head) } else { (1, tail) };
                    if tree.inside[other] {
                        continue;
                    }
                    let slack = signs[side] * (rank[other] - own) - self.minlen[edge];
                    if slack == 0 {
                        self.join(edge, moved, tree, &mut members, &mut joined);
                    } else {
                        waiting[side].push(Reverse((slack + signs[side] * moved, edge)));
                    }
                }
                next += 1;
            }
            // Move by the least slack of an edge leaving the tree, until no edge does
            let mut least: Option<(i64, usize, i64)> = None;
            for (heap, sign) in waiting.iter_mut().zip(signs) {
                while let Some(&Reverse((slack, edge))) = heap.peek() {
                    let (tail, head, _) = self.edges[edge];
                    if tree.inside[tail] != tree.inside[head] {
                        let now = slack - sign * moved;
                        if least.is_none_or(|(s, e, _)| (now, edge) < (s, e)) {
                            least = Some((now, edge, sign));
                        }
                        break;
                    }
                    heap.pop();
                }
            }
            let Some((slack, _, sign)) = least else {
                break;
            };
            moved += sign * slack;
            // Every edge now tight, in the order of the members they leave
            for (heap, sign) in waiting.iter_mut().zip(signs) {
                while let Some(&Reverse((slack, edge))) = heap.peek()
                    && slack == sign * moved
                {
                    heap.pop();
                    tight.push(edge);
                }
            }
            let member = |edge: usize| {
                let (tail, head, _) = self.edges[edge];
                tree.place[if tree.inside[tail] { tail } else { head }]
            };
            kosmeo_core::sort::nodes(&mut tight, &mut |a, b| (member(a), a).cmp(&(member(b), b)));
        }
        for (&v, &at) in members.iter().zip(&joined) {
            rank[v] += moved - at;
        }
        members
    }

    /// Brings the outer end of the tight edge `edge` into the tree, unless another edge already did.
    fn join(
        &self,
        edge: usize,
        moved: i64,
        tree: &mut Tree,
        members: &mut Vec<usize>,
        joined: &mut Vec<i64>,
    ) {
        let (tail, head, _) = self.edges[edge];
        let other = match (tree.inside[tail], tree.inside[head]) {
            (true, false) => head,
            (false, true) => tail,
            _ => return,
        };
        tree.inside[other] = true;
        tree.add(edge, self);
        tree.place[other] = members.len();
        members.push(other);
        joined.push(moved);
    }

    /// The non-tree edge to bring in for `leave`: of the edges crossing the two parts `leave` splits the tree into,
    /// in the direction that keeps the layering feasible, the one with the least slack. Only edges of `members` count:
    /// each component is numbered from 1, so another one's nodes would seem to be below `leave` too.
    fn enter(&self, tree: &Tree, leave: usize, members: &[usize], rank: &[i64]) -> usize {
        let (a, b, _) = self.edges[leave];
        // The part below `leave` in the tree's numbering is the tail side when `a` is the deeper end
        let (tail, flip) = if tree.lim[a] > tree.lim[b] {
            (b, true)
        } else {
            (a, false)
        };
        let below = |v: usize| tree.low[tail] <= tree.lim[v] && tree.lim[v] <= tree.lim[tail];
        let mut best: Option<(i64, usize)> = None;
        for &edge in members.iter().flat_map(|&v| &self.incident[v]) {
            let (from, to, _) = self.edges[edge];
            if edge != leave && flip == below(from) && flip != below(to) {
                let s = self.slack(rank, edge);
                if best.is_none_or(|(least, at)| (s, edge) < (least, at)) {
                    best = Some((s, edge));
                }
            }
        }
        best.expect("a feasible layering always has an entering edge")
            .1
    }
}

/// The spanning tree of network simplex: its edges, a numbering for "is below", and each tree edge's cut value.
struct Tree {
    inside: Vec<bool>,
    /// Per node inside, its index among its component's members.
    place: Vec<usize>,
    in_tree: Vec<bool>,
    /// Per node, its tree edges.
    adjacent: Vec<Vec<usize>>,
    parent_edge: Vec<usize>,
    low: Vec<usize>,
    lim: Vec<usize>,
    cut: Vec<i64>,
    /// An edge just brought in, added to `adjacent` at the next numbering.
    pending: Option<usize>,
    /// The tree edges in the order they came in (an exchange takes the leaving edge's slot), and each one's slot.
    list: Vec<usize>,
    slot: Vec<usize>,
}

const NONE: usize = usize::MAX;

impl Tree {
    fn new(n: usize, m: usize) -> Self {
        Self {
            inside: vec![false; n],
            place: vec![0; n],
            in_tree: vec![false; m],
            adjacent: vec![Vec::new(); n],
            parent_edge: vec![NONE; n],
            low: vec![0; n],
            lim: vec![0; n],
            cut: vec![0; m],
            pending: None,
            list: Vec::new(),
            slot: vec![NONE; m],
        }
    }

    fn add(&mut self, e: usize, dag: &Dag) {
        let (a, b, _) = dag.edges[e];
        self.slot[e] = self.list.len();
        self.list.push(e);
        self.in_tree[e] = true;
        self.adjacent[a].push(e);
        self.adjacent[b].push(e);
    }

    fn exchange(&mut self, leave: usize, enter: usize) {
        self.in_tree[leave] = false;
        for list in &mut self.adjacent {
            list.retain(|&e| e != leave);
        }
        self.in_tree[enter] = true;
        // Added to `adjacent` at the next numbering, which has the edges' ends
        self.pending = Some(enter);
    }

    /// Post-order numbers from `root`: `lim` a node's number, `low` the least number in its subtree; parents set.
    fn number(&mut self, dag: &Dag, root: usize) {
        if let Some(e) = self.pending.take() {
            let (a, b, _) = dag.edges[e];
            self.adjacent[a].push(e);
            self.adjacent[b].push(e);
        }
        let mut next = 1;
        let mut stack = vec![(root, NONE, 0_usize, 1_usize)];
        self.parent_edge[root] = NONE;
        while let Some(&mut (v, via, ref mut i, low)) = stack.last_mut() {
            if *i < self.adjacent[v].len() {
                let e = self.adjacent[v][*i];
                *i += 1;
                if e == via {
                    continue;
                }
                let (a, b, _) = dag.edges[e];
                let w = if a == v { b } else { a };
                self.parent_edge[w] = e;
                stack.push((w, e, 0, next));
                continue;
            }
            self.low[v] = low;
            self.lim[v] = next;
            next += 1;
            stack.pop();
        }
    }

    /// Each tree edge's cut value in the component of `members`, children before parents (dagre's `calcCutValue`).
    fn cut_values(&mut self, dag: &Dag, members: &[usize]) {
        // Nodes by `lim`: post-order, so a child's edge is valued before its parent's
        let mut order: Vec<usize> = members
            .iter()
            .copied()
            .filter(|&v| self.parent_edge[v] != NONE)
            .collect();
        kosmeo_core::sort::nodes(&mut order, &mut |a, b| self.lim[a].cmp(&self.lim[b]));
        for child in order {
            let up = self.parent_edge[child];
            let (up_tail, up_head, weight) = dag.edges[up];
            let parent = if up_tail == child { up_head } else { up_tail };
            let child_is_tail = up_tail == child;
            let mut value = weight;
            for &edge in &dag.incident[child] {
                let (tail, head, edge_weight) = dag.edges[edge];
                let out = tail == child;
                let other = if out { head } else { tail };
                if other == parent {
                    continue;
                }
                let to_head = out == child_is_tail;
                value += if to_head { edge_weight } else { -edge_weight };
                if self.in_tree[edge] {
                    value += if to_head {
                        -self.cut[edge]
                    } else {
                        self.cut[edge]
                    };
                }
            }
            self.cut[up] = value;
        }
    }

    /// A tree edge of `members` with a negative cut value, the lowest index first.
    fn negative(&self, members: &[usize]) -> Option<usize> {
        members
            .iter()
            .map(|&v| self.parent_edge[v])
            .filter(|&e| e != NONE && self.cut[e] < 0)
            .min()
    }

    /// A tree edge with a negative cut value, from the tree edges of the component starting at `first`: from `from`
    /// on (wrapping round), the most negative of the first [`SEARCH_SIZE`] found. `from` moves on past the edge
    /// taken, so the search rotates through the tree: starting in one place each time picks the same few edges again
    /// and again, and the exchanges cycle through degenerate trees (69,007 of 69,197 at 3,000 nodes, experiment 32).
    fn leave(&self, first: usize, from: &mut usize) -> Option<usize> {
        let count = self.list.len() - first;
        let mut best: Option<(usize, usize)> = None;
        let mut found = 0;
        for step in 0..count {
            let at = first + (*from - first + step) % count;
            let e = self.list[at];
            if self.cut[e] < 0 {
                if best.is_none_or(|(b, _)| self.cut[e] < self.cut[b]) {
                    best = Some((e, at));
                }
                found += 1;
                if found >= SEARCH_SIZE {
                    break;
                }
            }
        }
        let (e, at) = best?;
        *from = first + (at + 1 - first) % count;
        Some(e)
    }

    /// Exchanges `leave` for `enter` (dot's `update`): the side below `leave` shifted so `enter` is tight, the cut
    /// values on the path between `enter`'s ends adjusted, then the subtree under their common ancestor renumbered.
    fn update(&mut self, dag: &Dag, leave: usize, enter: usize, rank: &mut [i64]) {
        let delta = dag.slack(rank, enter);
        let (a, b, _) = dag.edges[leave];
        if delta > 0 {
            // The lower end's subtree: up (ranks less) when it holds the tail, down when it holds the head
            let (down, shift) = if self.lim[a] < self.lim[b] {
                (a, -delta)
            } else {
                (b, delta)
            };
            self.shift_below(dag, down, shift, rank);
        }
        let value = self.cut[leave];
        let (tail, head, _) = dag.edges[enter];
        let lca = self.climb(dag, tail, head, value, true);
        let other = self.climb(dag, head, tail, value, false);
        debug_assert_eq!(lca, other, "both paths meet at the common ancestor");
        self.cut[enter] = -value;
        self.cut[leave] = 0;
        self.in_tree[leave] = false;
        self.adjacent[a].retain(|&e| e != leave);
        self.adjacent[b].retain(|&e| e != leave);
        self.in_tree[enter] = true;
        self.adjacent[tail].push(enter);
        self.adjacent[head].push(enter);
        let at = self.slot[leave];
        self.list[at] = enter;
        self.slot[enter] = at;
        self.slot[leave] = NONE;
        self.renumber(dag, lca);
    }

    /// Adds `shift` to the rank of `down` and of every node below it in the tree.
    fn shift_below(&self, dag: &Dag, down: usize, shift: i64, rank: &mut [i64]) {
        let mut stack = vec![down];
        while let Some(v) = stack.pop() {
            rank[v] += shift;
            for &e in &self.adjacent[v] {
                let (from, to, _) = dag.edges[e];
                let other = if from == v { to } else { from };
                if self.parent_edge[other] == e {
                    stack.push(other);
                }
            }
        }
    }

    /// Walks up from `v` until `w` lies below, adding `value` to each tree edge's cut value or taking it off by the
    /// edge's direction against `forward` (dot's `treeupdate`). Returns where it stopped.
    fn climb(&mut self, dag: &Dag, mut v: usize, w: usize, value: i64, forward: bool) -> usize {
        while !(self.low[v] <= self.lim[w] && self.lim[w] <= self.lim[v]) {
            let e = self.parent_edge[v];
            let (from, to, _) = dag.edges[e];
            let along = if v == from { forward } else { !forward };
            self.cut[e] += if along { value } else { -value };
            v = if self.lim[from] > self.lim[to] {
                from
            } else {
                to
            };
        }
        v
    }

    /// The subtree under `top` renumbered post-order from its own `low`, its parents reset; `top` keeps its parent.
    fn renumber(&mut self, dag: &Dag, top: usize) {
        let mut next = self.low[top];
        let mut stack = vec![(top, self.parent_edge[top], 0_usize, next)];
        while let Some(&mut (v, via, ref mut i, low)) = stack.last_mut() {
            if *i < self.adjacent[v].len() {
                let e = self.adjacent[v][*i];
                *i += 1;
                if e == via {
                    continue;
                }
                let (from, to, _) = dag.edges[e];
                let w = if from == v { to } else { from };
                self.parent_edge[w] = e;
                stack.push((w, e, 0, next));
                continue;
            }
            self.low[v] = low;
            self.lim[v] = next;
            next += 1;
            stack.pop();
        }
    }

    /// Ranks re-derived down the tree from `root`, every tree edge tight.
    fn update_ranks(&self, dag: &Dag, root: usize, rank: &mut [i64]) {
        let mut stack = vec![root];
        while let Some(v) = stack.pop() {
            for &e in &self.adjacent[v] {
                let (a, b, _) = dag.edges[e];
                let w = if a == v { b } else { a };
                if self.parent_edge[w] == e {
                    rank[w] = if a == v {
                        rank[v] + dag.minlen[e]
                    } else {
                        rank[v] - dag.minlen[e]
                    };
                    stack.push(w);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(layer: &[u32], edges: &[[u32; 2]]) -> u32 {
        edges
            .iter()
            .filter(|[a, b]| a != b)
            .map(|&[a, b]| layer[b as usize] - layer[a as usize])
            .sum()
    }

    fn feasible(layer: &[u32], edges: &[[u32; 2]]) -> bool {
        edges
            .iter()
            .filter(|[a, b]| a != b)
            .all(|&[a, b]| layer[b as usize] > layer[a as usize])
    }

    #[test]
    fn a_chain_takes_one_layer_per_node() {
        let edges = [[0, 1], [1, 2], [2, 3]];
        assert_eq!(assign(4, &edges), [0, 1, 2, 3]);
    }

    #[test]
    fn network_simplex_lifts_a_lone_sink_up_to_its_parent() {
        // 0 -> 1 -> 2 -> 3 and 0 -> 4: longest path (sinks at the bottom) puts 4 on the bottom row, three layers below
        // 0; network simplex just below 0
        let edges = [[0, 1], [1, 2], [2, 3], [0, 4]];
        let dag = Dag::new(5, &edges);
        let longest = normalise(&dag.longest_path());
        let simplex = normalise(&dag.network_simplex());
        assert!(feasible(&simplex, &edges));
        assert_eq!(span(&longest, &edges), 6);
        assert_eq!(span(&simplex, &edges), 4);
        assert_eq!(simplex[0] + 1, simplex[4]);
    }

    #[test]
    fn on_random_dags_network_simplex_is_feasible_and_never_spans_more() {
        let mut rng = kosmeo_core::rng::Rng::new(9);
        for round in 0..30 {
            let n = 40 + round;
            // Edges from lower to higher index: acyclic
            let edges: Vec<[u32; 2]> = (0..3 * n)
                .filter_map(|_| {
                    let (a, b) = (rng.below(n), rng.below(n));
                    (a != b).then(|| {
                        let (a, b) = (a.min(b), a.max(b));
                        [
                            u32::try_from(a).expect("small"),
                            u32::try_from(b).expect("small"),
                        ]
                    })
                })
                .collect();
            let dag = Dag::new(n, &edges);
            let longest = normalise(&dag.longest_path());
            let simplex = normalise(&dag.network_simplex());
            assert!(
                feasible(&longest, &edges) && feasible(&simplex, &edges),
                "round {round}"
            );
            assert!(
                span(&simplex, &edges) <= span(&longest, &edges),
                "round {round}"
            );
            assert_eq!(
                simplex,
                normalise(&Dag::new(n, &edges).network_simplex()),
                "deterministic"
            );
        }
    }

    #[test]
    fn the_incremental_simplex_reaches_the_reference_optimum() {
        let mut rng = kosmeo_core::rng::Rng::new(21);
        for round in 0..40 {
            let n = 30 + 7 * round;
            let edges: Vec<[u32; 2]> = (0..2 * n)
                .filter_map(|_| {
                    let (a, b) = (rng.below(n), rng.below(n));
                    (a != b).then(|| {
                        [
                            u32::try_from(a.min(b)).expect("small"),
                            u32::try_from(a.max(b)).expect("small"),
                        ]
                    })
                })
                .collect();
            let dag = Dag::new(n, &edges);
            let fast = normalise(&dag.network_simplex());
            let full = normalise(&dag.network_simplex_full());
            assert!(feasible(&fast, &edges), "round {round}");
            assert_eq!(
                span(&fast, &edges),
                span(&full, &edges),
                "round {round}: both optimal"
            );
        }
    }

    #[test]
    fn the_reference_ends_on_a_graph_in_parts() {
        let edges = [
            [0, 7],
            [0, 8],
            [1, 3],
            [1, 4],
            [1, 6],
            [2, 4],
            [2, 5],
            [2, 6],
            [3, 6],
            [4, 6],
        ];

        let (fast, full) = (simplex(9, &edges), simplex_full(9, &edges));

        assert!(feasible(&full, &edges));
        assert_eq!(span(&fast, &edges), span(&full, &edges));
    }

    #[test]
    fn a_given_start_reaches_the_same_least_sum_as_longest_path() {
        // Three rows of a tree: a root, its three children and their six, each pair of neighbours 10 apart
        let (rows, parents) = ([0..1, 1..4, 4..10], [0, 0, 0, 1, 1, 1, 1, 3, 3]);
        let mut edges: Vec<(u32, u32, i64, i64)> = rows
            .iter()
            .flat_map(|row| row.clone().skip(1).map(|v| (v - 1, v, 0, 10)))
            .collect();
        for (child, parent) in (1..).zip(parents) {
            edges.push((9 + child, parent, 1, 0));
            edges.push((9 + child, child, 1, 0));
        }
        // Each row from the left, 15 apart
        let mut start: Vec<i64> = rows
            .iter()
            .flat_map(|row| (0..).take(row.len()).map(|i| i * 15))
            .collect();
        for (child, parent) in (1..).zip(parents) {
            start.push(start[child].min(start[parent as usize]));
        }
        let sum = |rank: &[i64]| -> i64 {
            edges
                .iter()
                .map(|&(a, b, weight, _)| weight * (rank[b as usize] - rank[a as usize]))
                .sum()
        };

        let (given, cold) = (ranks(19, &edges, Some(start)), ranks(19, &edges, None));

        assert_eq!(sum(&given), sum(&cold));
        for &(a, b, _, length) in &edges {
            assert!(given[b as usize] - given[a as usize] >= length);
        }
    }

    #[test]
    fn components_and_lone_nodes_get_layers_too() {
        let edges = [[0, 1], [2, 3], [3, 4]];
        let layer = assign(6, &edges);
        assert!(feasible(&layer, &edges));
        assert_eq!(layer.len(), 6);
    }
}
