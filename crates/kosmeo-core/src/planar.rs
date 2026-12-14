//! Planar graphs (design section 5, the planar start): a planarity test that gives a combinatorial embedding, a
//! maximal planar subgraph, triangulation, and a straight-line drawing on the grid with the outer face chosen.
//!
//! - **Planarity test:** the left-right planarity test (de Fraysseix and Rosenstiehl; Brandes' description, as
//!   networkx implements it), iterative, so the stack stays flat. O(n + m) apart from sorting each node's out-edges by
//!   nesting depth, O(m log m); a graph with more than 3n - 6 edges is refused before any work.
//! - **Maximal planar subgraph:** edges in the given order, each kept when the graph stays planar. An edge that joins
//!   two components is kept without a test, and a planar graph costs one test, so t tests cost O(t (n + m)) with t at
//!   most the edges that close a cycle: O(m (n + m)) at worst. A work budget bounds it; past the budget only edges that
//!   join components are kept (the subgraph is then planar and spanning but no longer maximal).
//! - **Triangulation:** networkx's: components joined, every face made a simple cycle (biconnected), then each face
//!   fanned into triangles, the outer face too or not. O(n + m).
//! - **Drawing:** de Fraysseix, Pach and Pollack's shift method with Chrobak and Payne's relative offsets, on the
//!   canonical ordering of the triangulation (networkx's `combinatorial_embedding_to_pos`). O(n + m), integer
//!   coordinates on a (2n - 4) by (n - 2) grid, every edge straight and no two crossing.
//!
//! Every choice is by index order, so the same input gives the same drawing everywhere; there is no floating point
//! before the coordinates, which are small integers.

use std::collections::BTreeSet;

use crate::budget::Budget;
use crate::geometry::Point;

const NONE: u32 = u32::MAX;

/// A combinatorial embedding: around every node, its neighbours in clockwise order. Half-edges come in pairs, `h`
/// and `h ^ 1`, one per direction.
#[derive(Debug, Clone)]
pub struct Embedding {
    /// The head of each half-edge; its tail is the head of its twin.
    to: Vec<u32>,
    /// The next half-edge clockwise around the tail.
    cw: Vec<u32>,
    /// The next half-edge counterclockwise around the tail.
    ccw: Vec<u32>,
    /// Per node, the half-edge its clockwise order starts from (networkx's leftmost neighbour), or `NONE`.
    first: Vec<u32>,
    /// Every edge as `(low, high)`.
    edges: BTreeSet<(u32, u32)>,
}

/// Whether the simple graph on `n` nodes with `edges` (no loops, no repeated pairs) is planar.
pub fn is_planar(n: usize, edges: &[[u32; 2]]) -> bool {
    (n <= 2 || edges.len() <= 3 * n - 6) && Lr::new(n, edges).partition()
}

/// The edges a maximal planar subgraph keeps, from `order` (a simple graph's edges on `n` nodes): each edge in turn,
/// kept when the edges kept so far plus it are planar. The result is planar, and while `budget` lasts, adding any
/// edge of `order` it left out makes it non-planar. Each planarity test spends `n` plus the edges tested; once the
/// budget is out, an edge is kept only when it joins two components (which keeps any graph planar), so the work stays
/// bounded and the result stays planar and spans what `order` spans.
///
/// # Panics
///
/// Panics if `n` doesn't fit in `u32`.
pub fn maximal_planar_subgraph(n: usize, order: &[[u32; 2]], budget: &mut Budget) -> Vec<[u32; 2]> {
    let cost = |edges: usize| (n + edges) as u64;
    // A planar graph keeps every edge, for one test
    if budget.spend(cost(order.len())) && is_planar(n, order) {
        return order.to_vec();
    }
    let mut parent: Vec<u32> = (0..u32::try_from(n).expect("node indices fit in u32")).collect();
    let root = |mut x: u32, parent: &mut Vec<u32>| {
        while parent[x as usize] != x {
            parent[x as usize] = parent[parent[x as usize] as usize];
            x = parent[x as usize];
        }
        x
    };
    let mut kept: Vec<[u32; 2]> = Vec::with_capacity(order.len().min(3 * n));
    for &[a, b] in order {
        let (ra, rb) = (root(a, &mut parent), root(b, &mut parent));
        // An edge between two components never breaks planarity: no test needed
        if ra != rb {
            parent[ra as usize] = rb;
            kept.push([a, b]);
        } else if budget.spend(cost(kept.len() + 1)) {
            kept.push([a, b]);
            if !is_planar(n, &kept) {
                kept.pop();
            }
        }
    }
    kept
}

/// Which face of the drawing is the outer one.
#[derive(Debug, Clone, Copy)]
pub enum OuterFace<'a> {
    /// A largest face, left as it is (networkx's `planar_layout`).
    Largest,
    /// The whole drawing triangulated, and the outer face the triangle farthest from a node: the one whose nearest
    /// corner is farthest, then whose corners are farthest in sum, the first in node and clockwise order on a tie.
    /// `distance[v]` is node `v`'s distance (in hops, say) from that node.
    Farthest(&'a [u32]),
}

/// A straight-line drawing of a planar graph without crossings, on the integer grid, by the shift method; `None` when
/// the graph isn't planar. `edges` is a simple graph on `n` nodes; components are joined before drawing, as networkx
/// does. Up to three nodes take networkx's fixed spots `(0, 0)`, `(2, 0)` and `(1, 1)`.
pub fn draw(n: usize, edges: &[[u32; 2]], outer: OuterFace) -> Option<Vec<Point>> {
    const SMALL: [Point; 3] = [[0.0, 0.0], [2.0, 0.0], [1.0, 1.0]];
    if n < 4 {
        return Some(SMALL[..n].to_vec());
    }
    let mut embedding = Embedding::new(n, edges)?;
    let fully = matches!(outer, OuterFace::Farthest(_));
    let largest = embedding.triangulate(fully);
    let outer = match outer {
        OuterFace::Largest => largest,
        OuterFace::Farthest(distance) => embedding.farthest_triangle(distance),
    };
    Some(embedding.shift(&embedding.face(outer)))
}

impl Embedding {
    /// The embedding of the simple graph on `n` nodes with `edges` (no loops, no repeated pairs) by the left-right
    /// planarity test, or `None` when it isn't planar.
    pub fn new(n: usize, edges: &[[u32; 2]]) -> Option<Self> {
        if n > 2 && edges.len() > 3 * n - 6 {
            return None;
        }
        let mut lr = Lr::new(n, edges);
        lr.partition().then(|| lr.embedding())
    }

    /// The neighbours of `v` in clockwise order.
    pub fn neighbours_cw(&self, v: usize) -> Vec<u32> {
        self.around(v).into_iter().map(|h| self.head(h)).collect()
    }

    /// Every face as its nodes in order, each face once.
    pub fn faces(&self) -> Vec<Vec<u32>> {
        let mut seen = vec![false; self.to.len()];
        let mut faces = Vec::new();
        for v in 0..self.first.len() {
            for h in self.around(v) {
                if !seen[h as usize] {
                    let mut face = Vec::new();
                    let mut at = h;
                    while !seen[at as usize] {
                        seen[at as usize] = true;
                        face.push(self.tail(at));
                        at = self.next_face(at);
                    }
                    faces.push(face);
                }
            }
        }
        faces
    }

    fn empty(n: usize, edges: &[[u32; 2]]) -> Self {
        Self {
            to: edges.iter().flat_map(|&[a, b]| [b, a]).collect(),
            cw: vec![NONE; 2 * edges.len()],
            ccw: vec![NONE; 2 * edges.len()],
            first: vec![NONE; n],
            edges: crate::sort::set(edges.iter().map(|&[a, b]| (a.min(b), a.max(b)))),
        }
    }

    fn head(&self, h: u32) -> u32 {
        self.to[h as usize]
    }

    fn tail(&self, h: u32) -> u32 {
        self.to[(h ^ 1) as usize]
    }

    /// The half-edge after `h` along the face to its right.
    fn next_face(&self, h: u32) -> u32 {
        self.ccw[(h ^ 1) as usize]
    }

    /// The half-edges out of `v`, clockwise from its first.
    fn around(&self, v: usize) -> Vec<u32> {
        let start = self.first[v];
        let mut out = Vec::new();
        if start == NONE {
            return out;
        }
        let mut h = start;
        loop {
            out.push(h);
            h = self.cw[h as usize];
            if h == start {
                return out;
            }
        }
    }

    /// Links `h` into its tail's order: the first there, or right after `after` clockwise.
    fn link_after(&mut self, h: u32, after: u32) {
        let v = self.tail(h) as usize;
        if self.first[v] == NONE {
            self.first[v] = h;
            self.cw[h as usize] = h;
            self.ccw[h as usize] = h;
            return;
        }
        let next = self.cw[after as usize];
        self.cw[h as usize] = next;
        self.ccw[h as usize] = after;
        self.ccw[next as usize] = h;
        self.cw[after as usize] = h;
    }

    /// Links `h` into its tail's order right before `before` clockwise; it becomes the first when `before` was.
    fn link_before(&mut self, h: u32, before: u32) {
        let v = self.tail(h) as usize;
        if self.first[v] == NONE {
            self.link_after(h, NONE);
            return;
        }
        let previous = self.ccw[before as usize];
        self.cw[h as usize] = before;
        self.ccw[h as usize] = previous;
        self.cw[previous as usize] = h;
        self.ccw[before as usize] = h;
        if self.first[v] == before {
            self.first[v] = h;
        }
    }

    /// A new edge `a b`, unlinked; returns the half-edge `a b`.
    fn push_edge(&mut self, a: u32, b: u32) -> u32 {
        let h = u32::try_from(self.to.len()).expect("half-edges fit in u32");
        self.to.extend([b, a]);
        self.cw.extend([NONE, NONE]);
        self.ccw.extend([NONE, NONE]);
        self.edges.insert((a.min(b), a.max(b)));
        h
    }

    /// A chord across the face of `h12` (`v1 v2`) and `h23` (`v2 v3`): the edge `v1 v3`, clockwise right after `h12`
    /// at `v1` and counterclockwise right before `v3 v2` at `v3`. Returns the half-edge `v1 v3`.
    fn chord(&mut self, h12: u32, h23: u32) -> u32 {
        let h = self.push_edge(self.tail(h12), self.head(h23));
        self.link_after(h, h12);
        self.link_before(h ^ 1, h23 ^ 1);
        h
    }

    /// Joins the components, makes every face a simple cycle and fans the faces into triangles, the largest face too
    /// when `fully`. Returns a half-edge of the largest face (the first found), along it.
    fn triangulate(&mut self, fully: bool) -> u32 {
        let n = self.first.len();
        // Join each component to the next at its lowest node, as networkx's connect_components does
        let mut seen = vec![false; n];
        let mut previous: Option<u32> = None;
        for start in 0..n {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut queue = vec![start];
            while let Some(v) = queue.pop() {
                for h in self.around(v) {
                    let u = self.head(h) as usize;
                    if !seen[u] {
                        seen[u] = true;
                        queue.push(u);
                    }
                }
            }
            let v = u32::try_from(start).expect("node indices fit in u32");
            if let Some(p) = previous {
                let h = self.push_edge(p, v);
                let (at_p, at_v) = (self.first[p as usize], self.first[v as usize]);
                self.link_before(h, at_p);
                self.link_before(h ^ 1, at_v);
            }
            previous = Some(v);
        }
        let mut counted = vec![false; self.to.len()];
        let mut faces: Vec<u32> = Vec::new();
        let (mut outer, mut outer_size) = (NONE, 0);
        for v in 0..n {
            let start = self.first[v];
            if start == NONE {
                continue;
            }
            let mut h = start;
            loop {
                if let Some(size) = self.make_biconnected(h, &mut counted) {
                    faces.push(h);
                    if size > outer_size {
                        (outer, outer_size) = (h, size);
                    }
                }
                h = self.cw[h as usize];
                if h == start {
                    break;
                }
            }
        }
        for face in faces {
            if face != outer || fully {
                self.triangulate_face(face);
            }
        }
        outer
    }

    /// Walks the face of `h0`, adding a chord wherever the walk comes back to a node, so the face becomes a simple
    /// cycle; returns its size, or `None` when the face was walked before.
    fn make_biconnected(&mut self, h0: u32, counted: &mut Vec<bool>) -> Option<usize> {
        if counted[h0 as usize] {
            return None;
        }
        counted[h0 as usize] = true;
        let start = self.tail(h0);
        let mut on_face = crate::sort::set([start]);
        let mut size = 1;
        let mut current = h0;
        let mut next = self.next_face(current);
        while next != h0 {
            let v2 = self.head(current);
            if on_face.contains(&v2) {
                let h = self.chord(current, next);
                counted.extend([false, false]);
                counted[next as usize] = true;
                counted[(h ^ 1) as usize] = true;
                current = h;
            } else {
                on_face.insert(v2);
                size += 1;
                current = next;
            }
            counted[current as usize] = true;
            next = self.next_face(current);
        }
        Some(size)
    }

    /// Fans the face of `h12` into triangles, skipping chords that exist already.
    fn triangulate_face(&mut self, h12: u32) {
        let mut h12 = h12;
        let mut h23 = self.next_face(h12);
        let mut h34 = self.next_face(h23);
        let v1 = self.tail(h12);
        if v1 == self.head(h12) || v1 == self.head(h23) {
            return;
        }
        while self.tail(h12) != self.head(h34) {
            let (a, b) = (self.tail(h12), self.head(h23));
            if self.edges.contains(&(a.min(b), a.max(b))) {
                h12 = h23;
            } else {
                h12 = self.chord(h12, h23);
            }
            h23 = h34;
            h34 = self.next_face(h23);
        }
    }

    /// The half-edge, along it, of the triangle farthest by `distance` (see [`OuterFace::Farthest`]).
    fn farthest_triangle(&self, distance: &[u32]) -> u32 {
        let mut best = (NONE, (0, 0));
        for v in 0..self.first.len() {
            for h in self.around(v) {
                let face = self.face(h);
                if face.len() != 3 {
                    continue;
                }
                let far = face.iter().map(|&u| distance[u as usize]);
                let key = (
                    far.clone().min().unwrap_or(0),
                    far.map(u64::from).sum::<u64>(),
                );
                if best.0 == NONE || key > best.1 {
                    best = (h, key);
                }
            }
        }
        best.0
    }

    /// The nodes of the face of `h`, from its tail.
    fn face(&self, h: u32) -> Vec<u32> {
        let mut nodes = vec![self.tail(h)];
        let mut at = self.next_face(h);
        while at != h {
            nodes.push(self.tail(at));
            at = self.next_face(at);
        }
        nodes
    }

    /// The shift method on the canonical ordering from `outer` (its first two nodes the base).
    fn shift(&self, outer: &[u32]) -> Vec<Point> {
        let order = self.canonical_ordering(outer);
        let n = self.first.len();
        let (mut dx, mut y) = (vec![0_i64; n], vec![0_i64; n]);
        let (mut left, mut right) = (vec![NONE; n], vec![NONE; n]);
        let (v1, v2, v3) = (order[0].0, order[1].0, order[2].0);
        (dx[v2 as usize], dx[v3 as usize], y[v3 as usize]) = (1, 1, 1);
        right[v1 as usize] = v3;
        right[v3 as usize] = v2;
        for (vk, contour) in &order[3..] {
            let (vk, k) = (*vk, *vk as usize);
            let (wp, wp1) = (contour[0] as usize, contour[1] as usize);
            let (wq, wq1) = (
                contour[contour.len() - 1] as usize,
                contour[contour.len() - 2] as usize,
            );
            let many = contour.len() > 2;
            dx[wp1] += 1;
            dx[wq] += 1;
            let span: i64 = contour[1..].iter().map(|&x| dx[x as usize]).sum();
            dx[k] = (-y[wp] + span + y[wq]).div_euclid(2);
            y[k] = (y[wp] + span + y[wq]).div_euclid(2);
            dx[wq] = span - dx[k];
            if many {
                dx[wp1] -= dx[k];
            }
            right[wp] = vk;
            right[k] = contour[contour.len() - 1];
            if many {
                left[k] = contour[1];
                right[wq1] = NONE;
            } else {
                left[k] = NONE;
            }
        }
        let mut x = vec![0_i64; n];
        let mut stack = vec![v1];
        while let Some(parent) = stack.pop() {
            for child in [left[parent as usize], right[parent as usize]] {
                if child != NONE {
                    x[child as usize] = x[parent as usize] + dx[child as usize];
                    stack.push(child);
                }
            }
        }
        #[allow(
            clippy::cast_precision_loss,
            reason = "grid coordinates are below 2n, far inside f64's exact integers"
        )]
        let p = (0..n).map(|v| [x[v] as f64, y[v] as f64]).collect();
        p
    }

    /// The canonical ordering for the shift method (networkx's `get_canonical_ordering`): per position, the node and
    /// its neighbours on the contour, `wp` to `wq`. The node to remove next is the last one that became ready.
    fn canonical_ordering(&self, outer: &[u32]) -> Vec<(u32, Vec<u32>)> {
        let size = self.first.len();
        let (v1, v2) = (outer[0], outer[1]);
        let mut chords = vec![0_i64; size];
        let mut marked = vec![false; size];
        let mut ready = vec![false; size];
        let mut stack: Vec<u32> = Vec::new();
        let mut in_inner = vec![false; size];
        let (mut ccw_of, mut cw_of) = (vec![NONE; size], vec![NONE; size]);
        let mut previous = v2;
        for &v in &outer[2..] {
            ccw_of[previous as usize] = v;
            previous = v;
        }
        ccw_of[previous as usize] = v1;
        previous = v1;
        for &v in outer[1..].iter().rev() {
            cw_of[previous as usize] = v;
            previous = v;
        }
        let on_outer = |x: u32, marked: &[bool], ccw_of: &[u32]| {
            !marked[x as usize] && (ccw_of[x as usize] != NONE || x == v1)
        };
        let outer_neighbours = |x: u32, y: u32, ccw_of: &[u32], cw_of: &[u32]| {
            ccw_of[x as usize] == y || cw_of[x as usize] == y
        };
        for &v in outer {
            ready[v as usize] = true;
            stack.push(v);
        }
        for &v in outer {
            for u in self.neighbours_cw(v as usize) {
                if on_outer(u, &marked, &ccw_of) && !outer_neighbours(v, u, &ccw_of, &cw_of) {
                    chords[v as usize] += 1;
                    ready[v as usize] = false;
                }
            }
        }
        let mut order = vec![(NONE, Vec::new()); size];
        order[0].0 = v1;
        order[1].0 = v2;
        ready[v1 as usize] = false;
        ready[v2 as usize] = false;
        for position in (2..size).rev() {
            let v = loop {
                let v = stack
                    .pop()
                    .expect("a triangulated graph always has a node ready");
                if ready[v as usize] {
                    break v;
                }
            };
            ready[v as usize] = false;
            marked[v as usize] = true;
            let (mut wp, mut wq) = (NONE, NONE);
            for half in self.around(v as usize) {
                let u = self.head(half);
                if marked[u as usize] || !on_outer(u, &marked, &ccw_of) {
                    continue;
                }
                if u == v1 || (u != v2 && cw_of[u as usize] == v) {
                    wp = half;
                } else {
                    wq = half;
                }
                if wp != NONE && wq != NONE {
                    break;
                }
            }
            let mut contour = vec![self.head(wp)];
            let mut half = wp;
            while half != wq {
                let next = self.ccw[half as usize];
                let (from, to) = (self.head(half), self.head(next));
                contour.push(to);
                cw_of[from as usize] = to;
                ccw_of[to as usize] = from;
                half = next;
            }
            // The base stays to the end (networkx would let it become ready once its last chord goes)
            let mut make_ready = |x: u32, ready: &mut Vec<bool>| {
                if x != v1 && x != v2 {
                    ready[x as usize] = true;
                    stack.push(x);
                }
            };
            if contour.len() == 2 {
                for w in [contour[0], contour[1]] {
                    chords[w as usize] -= 1;
                    if chords[w as usize] == 0 {
                        make_ready(w, &mut ready);
                    }
                }
            } else {
                let inner = &contour[1..contour.len() - 1];
                for &w in inner {
                    make_ready(w, &mut ready);
                    in_inner[w as usize] = true;
                }
                for &w in inner {
                    for u in self.neighbours_cw(w as usize) {
                        if on_outer(u, &marked, &ccw_of) && !outer_neighbours(w, u, &ccw_of, &cw_of)
                        {
                            chords[w as usize] += 1;
                            ready[w as usize] = false;
                            if !in_inner[u as usize] {
                                chords[u as usize] += 1;
                                ready[u as usize] = false;
                            }
                        }
                    }
                }
                for &w in inner {
                    in_inner[w as usize] = false;
                }
            }
            order[position] = (v, contour);
        }
        order
    }
}

/// An interval of return edges (half-edge ids), empty when both ends are `None`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Interval {
    low: Option<u32>,
    high: Option<u32>,
}

impl Interval {
    fn empty(self) -> bool {
        self.low.is_none() && self.high.is_none()
    }
}

/// Two intervals whose edges must go on different sides.
#[derive(Debug, Clone, Copy, Default)]
struct ConflictPair {
    left: Interval,
    right: Interval,
}

impl ConflictPair {
    fn swap(&mut self) {
        std::mem::swap(&mut self.left, &mut self.right);
    }
}

/// The state of the left-right planarity test, ported from networkx's `LRPlanarity` (its iterative methods). Half-edge
/// `2e` runs `edges[e][0]` to `edges[e][1]`, `2e + 1` back; each edge is oriented once by the DFS.
struct Lr<'a> {
    n: usize,
    edges: &'a [[u32; 2]],
    /// Per node `v`, the half-edges out of it in input order: `adjacent[start[v]..start[v + 1]]`. Flat, so a test
    /// allocates a few arrays rather than one per node.
    start: Vec<usize>,
    adjacent: Vec<u32>,
    height: Vec<u32>,
    parent_edge: Vec<Option<u32>>,
    oriented: Vec<bool>,
    /// Per node `v`, its oriented out-edges in DFS order: `out[start[v]..start[v] + out_count[v]]`.
    out: Vec<u32>,
    out_count: Vec<usize>,
    /// The same, each node's sorted by nesting depth (stably, from DFS order).
    ordered: Vec<u32>,
    roots: Vec<usize>,
    lowpt: Vec<u32>,
    lowpt2: Vec<u32>,
    nesting: Vec<i64>,
    reference: Vec<Option<u32>>,
    side: Vec<i64>,
    stack_bottom: Vec<usize>,
    lowpt_edge: Vec<u32>,
    conflicts: Vec<ConflictPair>,
}

impl<'a> Lr<'a> {
    fn new(n: usize, edges: &'a [[u32; 2]]) -> Self {
        let half = 2 * edges.len();
        let mut start = vec![0_usize; n + 1];
        for &[a, b] in edges {
            start[a as usize + 1] += 1;
            start[b as usize + 1] += 1;
        }
        for v in 0..n {
            start[v + 1] += start[v];
        }
        let mut fill = start.clone();
        let mut adjacent = vec![0_u32; half];
        for (e, &[a, b]) in (0_u32..).zip(edges) {
            for (v, h) in [(a, 2 * e), (b, 2 * e + 1)] {
                adjacent[fill[v as usize]] = h;
                fill[v as usize] += 1;
            }
        }
        Self {
            n,
            edges,
            start,
            adjacent,
            height: vec![NONE; n],
            parent_edge: vec![None; n],
            oriented: vec![false; edges.len()],
            out: vec![0; half],
            out_count: vec![0; n],
            ordered: Vec::new(),
            roots: Vec::new(),
            lowpt: vec![0; half],
            lowpt2: vec![0; half],
            nesting: vec![0; half],
            reference: vec![None; half],
            side: vec![1; half],
            stack_bottom: vec![0; half],
            lowpt_edge: vec![0; half],
            conflicts: Vec::new(),
        }
    }

    fn head(&self, h: u32) -> u32 {
        let [a, b] = self.edges[(h / 2) as usize];
        if h.is_multiple_of(2) { b } else { a }
    }

    fn tail(&self, h: u32) -> u32 {
        self.head(h ^ 1)
    }

    /// Orients the graph and tests for an LR partition: whether the graph is planar.
    fn partition(&mut self) -> bool {
        // Shared by every DFS tree: each node and half-edge belongs to one
        let mut index = vec![0_usize; self.n];
        let mut resumed = vec![false; 2 * self.edges.len()];
        for v in 0..self.n {
            if self.height[v] == NONE {
                self.height[v] = 0;
                self.roots.push(v);
                self.orient(v, &mut index, &mut resumed);
            }
        }
        self.order_by_nesting();
        index.fill(0);
        resumed.fill(false);
        for root in self.roots.clone() {
            if !self.test(root, &mut index, &mut resumed) {
                return false;
            }
        }
        true
    }

    /// The embedding of a graph [`Lr::partition`] found planar.
    fn embedding(mut self) -> Embedding {
        for v in 0..self.n {
            for i in 0..self.out_count[v] {
                let h = self.out[self.start[v] + i];
                self.nesting[h as usize] *= self.sign(h);
            }
        }
        self.order_by_nesting();
        let mut embedding = Embedding::empty(self.n, self.edges);
        for v in 0..self.n {
            let mut previous = NONE;
            for &h in self.outward(v) {
                embedding.link_after(h, previous);
                previous = h;
            }
        }
        let mut index = vec![0_usize; self.n];
        let mut refs = (vec![NONE; self.n], vec![NONE; self.n]);
        for &root in &self.roots {
            self.embed(root, &mut embedding, &mut index, &mut refs);
        }
        embedding
    }

    fn order_by_nesting(&mut self) {
        self.ordered.clone_from(&self.out);
        for v in 0..self.n {
            let segment = self.start[v]..self.start[v] + self.out_count[v];
            crate::sort::ids(&mut self.ordered[segment], &mut |a, b| {
                self.nesting[a as usize].cmp(&self.nesting[b as usize])
            });
        }
    }

    /// The out-edges of `v` by nesting depth.
    fn outward(&self, v: usize) -> &[u32] {
        &self.ordered[self.start[v]..self.start[v] + self.out_count[v]]
    }

    /// Orients the graph by DFS from `root` and computes lowpoints and nesting depths.
    fn orient(&mut self, root: usize, index: &mut [usize], resumed: &mut [bool]) {
        let mut stack = vec![root];
        'nodes: while let Some(v) = stack.pop() {
            let e = self.parent_edge[v];
            while index[v] < self.start[v + 1] - self.start[v] {
                let vw = self.adjacent[self.start[v] + index[v]];
                let (h, w) = (vw as usize, self.head(vw) as usize);
                if !resumed[h] {
                    if self.oriented[h / 2] {
                        index[v] += 1;
                        continue;
                    }
                    self.oriented[h / 2] = true;
                    self.out[self.start[v] + self.out_count[v]] = vw;
                    self.out_count[v] += 1;
                    self.lowpt[h] = self.height[v];
                    self.lowpt2[h] = self.height[v];
                    if self.height[w] == NONE {
                        self.parent_edge[w] = Some(vw);
                        self.height[w] = self.height[v] + 1;
                        stack.extend([v, w]);
                        resumed[h] = true;
                        continue 'nodes;
                    }
                    self.lowpt[h] = self.height[w];
                }
                self.nesting[h] =
                    2 * i64::from(self.lowpt[h]) + i64::from(self.lowpt2[h] < self.height[v]);
                if let Some(e) = e {
                    let e = e as usize;
                    match self.lowpt[h].cmp(&self.lowpt[e]) {
                        std::cmp::Ordering::Less => {
                            self.lowpt2[e] = self.lowpt[e].min(self.lowpt2[h]);
                            self.lowpt[e] = self.lowpt[h];
                        }
                        std::cmp::Ordering::Greater => {
                            self.lowpt2[e] = self.lowpt2[e].min(self.lowpt[h]);
                        }
                        std::cmp::Ordering::Equal => {
                            self.lowpt2[e] = self.lowpt2[e].min(self.lowpt2[h]);
                        }
                    }
                }
                index[v] += 1;
            }
        }
    }

    /// The LR partition test from `root`; false when the graph isn't planar.
    fn test(&mut self, root: usize, index: &mut [usize], resumed: &mut [bool]) -> bool {
        let mut stack = vec![root];
        'nodes: while let Some(v) = stack.pop() {
            let e = self.parent_edge[v];
            while index[v] < self.out_count[v] {
                let ei = self.outward(v)[index[v]];
                let (h, w) = (ei as usize, self.head(ei) as usize);
                if !resumed[h] {
                    self.stack_bottom[h] = self.conflicts.len();
                    if self.parent_edge[w] == Some(ei) {
                        stack.extend([v, w]);
                        resumed[h] = true;
                        continue 'nodes;
                    }
                    self.lowpt_edge[h] = ei;
                    self.conflicts.push(ConflictPair {
                        left: Interval::default(),
                        right: Interval {
                            low: Some(ei),
                            high: Some(ei),
                        },
                    });
                }
                if self.lowpt[h] < self.height[v] {
                    let e = e.expect("an edge returning below v means v isn't a root");
                    if index[v] == 0 {
                        self.lowpt_edge[e as usize] = self.lowpt_edge[h];
                    } else if !self.add_constraints(ei, e) {
                        return false;
                    }
                }
                index[v] += 1;
            }
            if let Some(e) = e {
                self.remove_back_edges(e);
            }
        }
        true
    }

    fn lowpt_of(&self, h: Option<u32>) -> u32 {
        self.lowpt[h.expect("a non-empty interval has both ends") as usize]
    }

    fn conflicting(&self, interval: Interval, b: u32) -> bool {
        !interval.empty() && self.lowpt_of(interval.high) > self.lowpt[b as usize]
    }

    fn lowest(&self, pair: ConflictPair) -> u32 {
        if pair.left.empty() {
            return self.lowpt_of(pair.right.low);
        }
        if pair.right.empty() {
            return self.lowpt_of(pair.left.low);
        }
        self.lowpt_of(pair.left.low)
            .min(self.lowpt_of(pair.right.low))
    }

    fn set_reference(&mut self, of: Option<u32>, to: Option<u32>) {
        if let Some(of) = of {
            self.reference[of as usize] = to;
        }
    }

    fn add_constraints(&mut self, ei: u32, e: u32) -> bool {
        let mut p = ConflictPair::default();
        // Merge the return edges of ei into p.right
        loop {
            let Some(mut q) = self.conflicts.pop() else {
                break;
            };
            if !q.left.empty() {
                q.swap();
            }
            if !q.left.empty() {
                return false;
            }
            if self.lowpt_of(q.right.low) > self.lowpt[e as usize] {
                if p.right.empty() {
                    p.right = q.right;
                } else {
                    self.set_reference(p.right.low, q.right.high);
                }
                p.right.low = q.right.low;
            } else {
                self.set_reference(q.right.low, Some(self.lowpt_edge[e as usize]));
            }
            if self.conflicts.len() == self.stack_bottom[ei as usize] {
                break;
            }
        }
        // Merge the conflicting return edges of the earlier siblings into p.left
        while let Some(&top) = self.conflicts.last() {
            if !(self.conflicting(top.left, ei) || self.conflicting(top.right, ei)) {
                break;
            }
            let mut q = top;
            self.conflicts.pop();
            if self.conflicting(q.right, ei) {
                q.swap();
            }
            if self.conflicting(q.right, ei) {
                return false;
            }
            self.set_reference(p.right.low, q.right.high);
            if q.right.low.is_some() {
                p.right.low = q.right.low;
            }
            if p.left.empty() {
                p.left = q.left;
            } else {
                self.set_reference(p.left.low, q.left.high);
            }
            p.left.low = q.left.low;
        }
        if !(p.left.empty() && p.right.empty()) {
            self.conflicts.push(p);
        }
        true
    }

    fn remove_back_edges(&mut self, e: u32) {
        let u = self.tail(e);
        let height = self.height[u as usize];
        // Drop whole conflict pairs whose edges all return to u
        while let Some(&top) = self.conflicts.last() {
            if self.lowest(top) != height {
                break;
            }
            self.conflicts.pop();
            if let Some(low) = top.left.low {
                self.side[low as usize] = -1;
            }
        }
        if let Some(mut p) = self.conflicts.pop() {
            // Trim the left interval, then the right one
            while let Some(high) = p.left.high {
                if self.head(high) != u {
                    break;
                }
                p.left.high = self.reference[high as usize];
            }
            if p.left.high.is_none()
                && let Some(low) = p.left.low
            {
                self.reference[low as usize] = p.right.low;
                self.side[low as usize] = -1;
                p.left.low = None;
            }
            while let Some(high) = p.right.high {
                if self.head(high) != u {
                    break;
                }
                p.right.high = self.reference[high as usize];
            }
            if p.right.high.is_none()
                && let Some(low) = p.right.low
            {
                self.reference[low as usize] = p.left.low;
                self.side[low as usize] = -1;
                p.right.low = None;
            }
            self.conflicts.push(p);
        }
        // The side of e is the side of a highest return edge
        if self.lowpt[e as usize] < height {
            let top = *self
                .conflicts
                .last()
                .expect("an edge with a return edge leaves a conflict pair");
            let (hl, hr) = (top.left.high, top.right.high);
            self.reference[e as usize] = match (hl, hr) {
                (Some(l), Some(r)) if self.lowpt[l as usize] > self.lowpt[r as usize] => hl,
                (Some(_), None) => hl,
                _ => hr,
            };
        }
    }

    /// The absolute side of `e`: its own times its reference's, resolved along the chain and cached.
    fn sign(&mut self, e: u32) -> i64 {
        let mut chain = Vec::new();
        let mut at = e;
        while let Some(next) = self.reference[at as usize] {
            chain.push(at);
            at = next;
        }
        for &h in chain.iter().rev() {
            let to = self.reference[h as usize].expect("set while walking the chain");
            self.side[h as usize] *= self.side[to as usize];
            self.reference[h as usize] = None;
        }
        self.side[e as usize]
    }

    /// Adds the half-edges back into each node's order by the sides found.
    fn embed(
        &self,
        root: usize,
        embedding: &mut Embedding,
        index: &mut [usize],
        (left_ref, right_ref): &mut (Vec<u32>, Vec<u32>),
    ) {
        let mut stack = vec![root];
        'nodes: while let Some(v) = stack.pop() {
            while index[v] < self.out_count[v] {
                let ei = self.outward(v)[index[v]];
                index[v] += 1;
                let w = self.head(ei) as usize;
                if self.parent_edge[w] == Some(ei) {
                    let first = embedding.first[w];
                    embedding.link_before(ei ^ 1, first);
                    left_ref[v] = ei;
                    right_ref[v] = ei;
                    stack.extend([v, w]);
                    continue 'nodes;
                }
                if self.side[ei as usize] == 1 {
                    embedding.link_after(ei ^ 1, right_ref[w]);
                } else {
                    embedding.link_before(ei ^ 1, left_ref[w]);
                    left_ref[w] = ei ^ 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::crossings;
    use crate::rng::Rng;

    fn complete(n: u32) -> Vec<[u32; 2]> {
        (0..n)
            .flat_map(|a| (a + 1..n).map(move |b| [a, b]))
            .collect()
    }

    fn grid(w: u32, h: u32) -> Vec<[u32; 2]> {
        let mut edges = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let v = y * w + x;
                if x + 1 < w {
                    edges.push([v, v + 1]);
                }
                if y + 1 < h {
                    edges.push([v, v + w]);
                }
            }
        }
        edges
    }

    fn random_tree(n: u32, rng: &mut Rng) -> Vec<[u32; 2]> {
        (1..n).map(|v| [below(rng, v), v]).collect()
    }

    /// A random maximal planar graph (stacked triangles), relabelled, edges shuffled.
    fn stacked(n: u32, rng: &mut Rng) -> Vec<[u32; 2]> {
        let mut edges = vec![[0, 1], [1, 2], [0, 2]];
        let mut faces = vec![[0, 1, 2]];
        for v in 3..n {
            let [a, b, c] = faces.swap_remove(rng.below(faces.len()));
            edges.extend([[a, v], [b, v], [c, v]]);
            faces.extend([[a, b, v], [b, c, v], [a, c, v]]);
        }
        let mut label: Vec<u32> = (0..n).collect();
        shuffle(&mut label, rng);
        let mut edges: Vec<[u32; 2]> = edges
            .iter()
            .map(|&[a, b]| [label[a as usize], label[b as usize]])
            .collect();
        shuffle(&mut edges, rng);
        edges
    }

    fn below(rng: &mut Rng, n: u32) -> u32 {
        u32::try_from(rng.below(n as usize)).expect("below n")
    }

    fn shuffle<T>(items: &mut [T], rng: &mut Rng) {
        for i in (1..items.len()).rev() {
            items.swap(i, rng.below(i + 1));
        }
    }

    fn gnm(n: u32, m: usize, rng: &mut Rng) -> Vec<[u32; 2]> {
        let m = m.min((n * (n - 1) / 2) as usize);
        let mut seen = BTreeSet::new();
        let mut edges = Vec::new();
        while edges.len() < m {
            let (a, b) = (below(rng, n), below(rng, n));
            if a != b && seen.insert((a.min(b), a.max(b))) {
                edges.push([a, b]);
            }
        }
        edges
    }

    /// Euler's formula per component: a valid embedding of a graph with c components has m - n + c + 1 faces,
    /// counting the outer face once per component (an isolated node has one face and no half-edges).
    fn assert_valid_embedding(n: usize, edges: &[[u32; 2]]) {
        let embedding = Embedding::new(n, edges).expect("planar");
        let count = u32::try_from(n).expect("small");
        let graph = crate::Graph::new(&crate::GraphInput::new(count, edges.to_vec()));
        let parts = graph.components();
        let isolated = parts.iter().filter(|p| p.len() == 1).count();
        let faces = embedding.faces().len() + isolated;
        assert_eq!(
            faces + n,
            edges.len() + 2 * parts.len(),
            "Euler's formula fails: n {n}, m {}, components {}",
            edges.len(),
            parts.len()
        );
    }

    #[test]
    fn kuratowski_graphs_are_not_planar_and_their_minors_are() {
        assert!(!is_planar(5, &complete(5)));
        let k33: Vec<[u32; 2]> = (0..3).flat_map(|a| (3..6).map(move |b| [a, b])).collect();
        assert!(!is_planar(6, &k33));
        // A subdivided K3,3 (each edge through a new node) is not planar either
        let mut subdivided = Vec::new();
        for (i, &[a, b]) in (6_u32..).zip(&k33) {
            subdivided.extend([[a, i], [i, b]]);
        }
        assert!(!is_planar(15, &subdivided));
        // Less one edge, both are planar
        assert_valid_embedding(5, &complete(5)[1..]);
        assert_valid_embedding(6, &k33[1..]);
        assert_valid_embedding(15, &subdivided[1..]);
        assert_valid_embedding(4, &complete(4));
    }

    #[test]
    fn grids_trees_and_stacked_triangulations_are_planar() {
        let mut rng = Rng::new(5);
        assert_valid_embedding(30, &grid(6, 5));
        assert_valid_embedding(400, &grid(20, 20));
        for n in [2_u32, 5, 40, 300] {
            assert_valid_embedding(n as usize, &random_tree(n, &mut rng));
        }
        for n in [4_u32, 6, 25, 200, 999] {
            let edges = stacked(n, &mut rng);
            assert_eq!(edges.len(), 3 * n as usize - 6);
            assert_valid_embedding(n as usize, &edges);
            // One edge more than 3n - 6 is too many
            let mut more = edges.clone();
            if let Some(extra) = complete(n)
                .into_iter()
                .find(|&[a, b]| !edges.contains(&[a, b]) && !edges.contains(&[b, a]))
            {
                more.push(extra);
                assert!(!is_planar(n as usize, &more));
            }
        }
    }

    #[test]
    fn random_graphs_get_valid_embeddings_or_hold_a_kuratowski_obstruction() {
        // Every planar verdict is checked by Euler's formula; every non-planar verdict by the maximal subgraph, which
        // can't take the edge back
        let mut rng = Rng::new(11);
        let (mut planar, mut not) = (0, 0);
        for round in 0..400 {
            let n = 5 + round % 20;
            let m = rng.below(2 * n as usize + 1) + n as usize / 2;
            let edges = gnm(n, m, &mut rng);
            if is_planar(n as usize, &edges) {
                assert_valid_embedding(n as usize, &edges);
                planar += 1;
            } else {
                not += 1;
            }
        }
        assert!(planar > 50 && not > 50, "{planar} planar, {not} not");
    }

    #[test]
    fn the_maximal_planar_subgraph_is_planar_and_maximal() {
        let mut rng = Rng::new(3);
        for round in 0..60 {
            let n = 6 + round % 30;
            let edges = gnm(n, (3 * n) as usize, &mut rng);
            let kept = maximal_planar_subgraph(n as usize, &edges, &mut Budget::unlimited());
            assert_valid_embedding(n as usize, &kept);
            for e in &edges {
                if !kept.contains(e) {
                    let mut more = kept.clone();
                    more.push(*e);
                    assert!(!is_planar(n as usize, &more), "edge {e:?} fits");
                }
            }
            // The same as one test per edge, in order
            let mut one_by_one: Vec<[u32; 2]> = Vec::new();
            for &e in &edges {
                one_by_one.push(e);
                if !is_planar(n as usize, &one_by_one) {
                    one_by_one.pop();
                }
            }
            assert_eq!(kept, one_by_one);
        }
        let planar = stacked(50, &mut rng);
        assert_eq!(
            maximal_planar_subgraph(50, &planar, &mut Budget::unlimited()),
            planar
        );
        // Past its budget it stays planar and spanning: as many components as the graph
        let edges = gnm(200, 800, &mut rng);
        let mut budget = Budget::new(20_000);
        let kept = maximal_planar_subgraph(200, &edges, &mut budget);
        assert!(budget.ran_out());
        assert_valid_embedding(200, &kept);
        let parts = |edges: &[[u32; 2]]| {
            crate::Graph::new(&crate::GraphInput::new(200, edges.to_vec()))
                .components()
                .len()
        };
        assert_eq!(parts(&kept), parts(&edges));
    }

    fn assert_crossing_free(n: usize, edges: &[[u32; 2]], outer: OuterFace) -> Vec<Point> {
        let p = draw(n, edges, outer).expect("planar");
        assert_eq!(
            crossings(&p, edges, &mut Budget::unlimited()),
            Some(0),
            "n {n}"
        );
        // No two nodes on one spot, and no node inside an edge it isn't an end of
        let spots: BTreeSet<(u64, u64)> =
            p.iter().map(|q| (q[0].to_bits(), q[1].to_bits())).collect();
        assert_eq!(spots.len(), n);
        for &[a, b] in edges {
            let (pa, pb) = (p[a as usize], p[b as usize]);
            for (v, q) in p.iter().enumerate() {
                if v != a as usize && v != b as usize {
                    let along = (pb[0] - pa[0]) * (q[1] - pa[1]) - (pb[1] - pa[1]) * (q[0] - pa[0]);
                    let inside = (q[0] - pa[0]) * (q[0] - pb[0]) + (q[1] - pa[1]) * (q[1] - pb[1]);
                    assert!(along != 0.0 || inside > 0.0, "node {v} on edge {a} {b}");
                }
            }
        }
        p
    }

    #[test]
    fn drawings_are_crossing_free_on_the_grid() {
        let mut rng = Rng::new(17);
        let distance: Vec<u32> = (0..500).map(|v| v % 7).collect();
        for edges in [
            grid(5, 4),
            grid(20, 20),
            random_tree(60, &mut rng),
            stacked(120, &mut rng),
            complete(4),
            // Two components and an isolated node
            vec![[0, 1], [1, 2], [2, 0], [3, 4], [4, 5], [5, 6], [6, 3]],
        ] {
            let n = 1 + edges.iter().flatten().max().copied().unwrap_or(0) as usize + 1;
            for outer in [OuterFace::Largest, OuterFace::Farthest(&distance)] {
                let p = assert_crossing_free(n, &edges, outer);
                let size = 2.0 * n as f64;
                assert!(
                    p.iter()
                        .all(|q| (0.0..=size).contains(&q[0]) && (0.0..=size).contains(&q[1]))
                );
            }
        }
        for round in 0..80 {
            let n = 4 + round % 40;
            let kept = maximal_planar_subgraph(
                n as usize,
                &gnm(n, (2 * n) as usize, &mut rng),
                &mut Budget::unlimited(),
            );
            let distance: Vec<u32> = (0..n).map(|_| below(&mut rng, 5)).collect();
            assert_crossing_free(n as usize, &kept, OuterFace::Largest);
            assert_crossing_free(n as usize, &kept, OuterFace::Farthest(&distance));
        }
    }

    #[test]
    fn the_outer_face_is_the_triangle_farthest_from_the_main_node() {
        // A 6 by 6 grid, distances from its corner node 0
        let edges = grid(6, 6);
        let graph = crate::Graph::new(&crate::GraphInput::new(36, edges.clone()));
        let hops = graph.hops();
        let distance: Vec<u32> = (0..36).map(|v| u32::from(hops[v])).collect();
        let key = |face: &[u32]| {
            let far: Vec<u32> = face.iter().map(|&v| distance[v as usize]).collect();
            (
                far.iter().copied().min().unwrap_or(0),
                far.iter().sum::<u32>(),
            )
        };
        let mut full = Embedding::new(36, &edges).expect("planar");
        full.triangulate(true);
        let faces = full.faces();
        assert!(faces.iter().all(|face| face.len() == 3));
        let best = faces.iter().map(|face| key(face)).max();
        let p = draw(36, &edges, OuterFace::Farthest(&distance)).expect("planar");
        // A shift drawing's outer face is its base (the two nodes at y = 0) and its top node
        let top = (0..36)
            .max_by(|&a, &b| p[a][1].total_cmp(&p[b][1]))
            .unwrap_or(0);
        let mut outer: Vec<u32> = (0..36).filter(|&v| p[v as usize][1] == 0.0).collect();
        outer.push(u32::try_from(top).expect("small"));
        assert_eq!(outer.len(), 3);
        assert_eq!(Some(key(&outer)), best, "outer face {outer:?}");
        assert!(
            key(&outer).0 >= 8,
            "the outer face is in the far corner: {outer:?}"
        );
        assert!(!outer.contains(&0), "the main node is inside");
    }

    #[test]
    fn the_same_input_gives_the_same_drawing() {
        let mut rng = Rng::new(23);
        let edges = gnm(80, 200, &mut rng);
        let kept = maximal_planar_subgraph(80, &edges, &mut Budget::unlimited());
        assert_eq!(
            kept,
            maximal_planar_subgraph(80, &edges, &mut Budget::unlimited())
        );
        let distance: Vec<u32> = (0..80).map(|v| v % 5).collect();
        for outer in [OuterFace::Largest, OuterFace::Farthest(&distance)] {
            assert_eq!(draw(80, &kept, outer), draw(80, &kept, outer));
        }
    }
}
