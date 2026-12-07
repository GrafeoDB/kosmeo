//! The pair terms as sums kept per node and per edge, so a move's old place reads its energy instead of querying
//! for it: `cross`, `cross_angle` and `edge_edge` per edge; `node`, `node_edge`, `label` and `stress` split into a node
//! side and an edge side. Each pair is rounded to fixed point on its own, so the sums stay exact under any order of
//! the additions and subtractions a kept move makes, and equal a recount from scratch at every step.

use kosmeo_core::geometry::{Point, cos2, cross, phi, point_segment, segment_segment};
use kosmeo_core::grid::{grow, segment_rect};
use kosmeo_core::math;

use kosmeo_core::Term;

use crate::scene::Scene;

/// The fixed point of the penalties and of cos², which lie in [0, 1].
pub const Q: f64 = 4_294_967_296.0;
/// The fixed point of stress, whose pairs are unbounded: 2^24 keeps a sum of 10^4 pairs of 10^4 well inside `i64`.
pub const QS: f64 = 16_777_216.0;

/// Per-node slots: `node`, `node_edge`'s node side, `label`'s caption side, `stress`.
pub const NODE: usize = 0;
/// See [`NODE`].
pub const NODE_EDGE: usize = 1;
/// See [`NODE`].
pub const LABEL: usize = 2;
/// See [`NODE`].
pub const STRESS: usize = 3;
/// Per-edge slots: crossings, their cos², the clearance penalty of pairs that come close, then `node_edge`'s and
/// `label`'s edge sides.
pub const CROSSED: usize = 0;
/// See [`CROSSED`].
pub const SHALLOW: usize = 1;
/// See [`CROSSED`].
pub const CLOSE: usize = 2;
/// See [`CROSSED`].
pub const EDGE_NODE_EDGE: usize = 3;
/// See [`CROSSED`].
pub const EDGE_LABEL: usize = 4;

#[allow(
    clippy::cast_possible_truncation,
    reason = "a penalty or cos² in [0, 1] times 2^32"
)]
fn q(x: f64) -> i64 {
    (x * Q).round() as i64
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "a stress pair times 2^24, far inside i64"
)]
fn qs(x: f64) -> i64 {
    (x * QS).round() as i64
}

/// Edge `e` against every edge it shares no node with, each pair handed to `each` as (other edge, [crossed, cos²,
/// penalty]); returns their sums. Two edges that cross or come within the clearance pass through cells within the
/// clearance of each other, so the edge index finds them all.
pub fn edge_pairs(scene: &Scene, e: u32, mut each: impl FnMut(u32, [i64; 3])) -> [i64; 3] {
    let prepared = &scene.prepared;
    let delta = scene.prepared.tuning.delta_edge_edge * scene.edge_length;
    let ends = prepared.edges[e as usize];
    let [pa, pb] = ends.map(|end| scene.p[end as usize]);
    let mut sums = [0_i64; 3];
    if let Some(dense) = &scene.dense {
        // Crossings over the sampled partners, clearance over every edge within reach on the close grid
        for &f in &dense.sample.partners[e as usize] {
            let [pc, pd] = prepared.edges[f as usize].map(|end| scene.p[end as usize]);
            if cross(pa, pb, pc, pd) {
                let c = [1, q(cos2(pa, pb, pc, pd)), 0];
                sums[0] += 1;
                sums[1] += c[1];
                each(f, c);
            }
        }
        dense.close.near_segment(
            pa,
            pb,
            delta,
            |f| scene.edge_rect(f as usize),
            |f| {
                let other = prepared.edges[f as usize];
                if ends.iter().any(|end| other.contains(end)) {
                    return;
                }
                let [pc, pd] = other.map(|end| scene.p[end as usize]);
                if !cross(pa, pb, pc, pd) {
                    let c = q(phi(segment_segment(pa, pb, pc, pd), delta));
                    if c != 0 {
                        sums[2] += c;
                        each(f, [0, 0, c]);
                    }
                }
            },
        );
        return sums;
    }
    scene.edge_grid.near_segment(
        pa,
        pb,
        delta,
        |f| scene.edge_rect(f as usize),
        |f| {
            let other = prepared.edges[f as usize];
            if ends.iter().any(|end| other.contains(end)) {
                return;
            }
            let [pc, pd] = other.map(|end| scene.p[end as usize]);
            let c = if cross(pa, pb, pc, pd) {
                [1, q(cos2(pa, pb, pc, pd)), 0]
            } else {
                [0, 0, q(phi(segment_segment(pa, pb, pc, pd), delta))]
            };
            if c != [0; 3] {
                for k in 0..3 {
                    sums[k] += c[k];
                }
                each(f, c);
            }
        },
    );
    sums
}

/// `v`'s edges against the others where they are now, asking `stop` with the sums so far after each edge; `None`
/// once it says stop.
pub fn crossings_until(
    scene: &Scene,
    v: usize,
    stop: impl Fn([i64; 3]) -> bool,
) -> Option<[i64; 3]> {
    let mut sums = [0_i64; 3];
    for &e in &scene.prepared.incident[v] {
        let s = edge_pairs(scene, e, |_, _| {});
        for k in 0..3 {
            sums[k] += s[k];
        }
        if stop(sums) {
            return None;
        }
    }
    Some(sums)
}

/// `node`: `v`'s box against every other box within reach, the gap across and down.
pub fn node(scene: &Scene, v: usize, mut each: impl FnMut(usize, i64)) -> i64 {
    let boxes = &scene.prepared.boxes;
    let delta = scene.prepared.tuning.delta_node * scene.edge_length;
    let [left_v, right_v, top_v, bottom_v] = boxes.extent(v, scene.p[v]);
    let mut sum = 0;
    scene.node_grid.visit(
        &grow([left_v, right_v, top_v, bottom_v], delta),
        |u| scene.node_rect(u as usize),
        |u| {
            let u = u as usize;
            if u == v {
                return;
            }
            let [left_u, right_u, top_u, bottom_u] = boxes.extent(u, scene.p[u]);
            let across = (left_u - right_v).max(left_v - right_u).max(0.0);
            let reach = (bottom_v - top_v + bottom_u - top_u) / 2.0;
            let down = ((scene.p[u][1] - scene.p[v][1]).abs() - reach).max(0.0);
            let c = q(phi(math::hypot(across, down), delta));
            if c != 0 {
                sum += c;
                each(u, c);
            }
        },
    );
    sum
}

/// Node `u` against the edge from `a` to `b`, the gap measured from its rim.
fn rim(scene: &Scene, u: usize, a: Point, b: Point) -> i64 {
    let delta = scene.prepared.tuning.delta_node_edge * scene.edge_length;
    q(phi(
        (point_segment(scene.p[u], a, b) - scene.prepared.boxes.radius[u]).max(0.0),
        delta,
    ))
}

/// `node_edge`, node side: `v` against every edge it doesn't touch.
pub fn node_edge_node(scene: &Scene, v: usize, mut each: impl FnMut(u32, i64)) -> i64 {
    let prepared = &scene.prepared;
    let delta = scene.prepared.tuning.delta_node_edge * scene.edge_length;
    let at = scene.p[v];
    let mut sum = 0;
    scene.edge_grid.near_rect(
        &grow(
            [at[0], at[0], at[1], at[1]],
            prepared.boxes.radius[v] + delta,
        ),
        |e| scene.edge_rect(e as usize),
        |e| {
            let [a, b] = prepared.edges[e as usize].map(|x| x as usize);
            if a != v && b != v {
                let c = rim(scene, v, scene.p[a], scene.p[b]);
                if c != 0 {
                    sum += c;
                    each(e, c);
                }
            }
        },
    );
    sum
}

/// `node_edge`, edge side: every node but its ends against edge `e`.
pub fn node_edge_edge(scene: &Scene, e: u32, mut each: impl FnMut(usize, i64)) -> i64 {
    let delta = scene.prepared.tuning.delta_node_edge * scene.edge_length;
    let [a, b] = scene.prepared.edges[e as usize].map(|x| x as usize);
    let mut sum = 0;
    scene.node_grid.visit(
        &grow(segment_rect(scene.p[a], scene.p[b]), scene.reach[0] + delta),
        |u| scene.node_rect(u as usize),
        |u| {
            let u = u as usize;
            if u != a && u != b {
                let share = rim(scene, u, scene.p[a], scene.p[b]);
                if share != 0 {
                    sum += share;
                    each(u, share);
                }
            }
        },
    );
    sum
}

/// Node `u`'s caption as a segment along its middle, and half its height, or `None` without a caption.
fn caption(scene: &Scene, u: usize) -> Option<(Point, Point, f64)> {
    let [width, height] = scene.prepared.boxes.caption[u];
    (width > 0.0).then(|| {
        let start = [
            scene.p[u][0] + scene.prepared.boxes.caption_gap,
            scene.p[u][1],
        ];
        (start, [start[0] + width, start[1]], height / 2.0)
    })
}

/// The segment from `a` to `b` against a caption, the gap measured from the caption's middle line less half its height.
fn gap(scene: &Scene, a: Point, b: Point, (start, end, half): (Point, Point, f64)) -> i64 {
    let delta = scene.prepared.tuning.delta_label * scene.edge_length;
    q(phi(
        (segment_segment(a, b, start, end) - half).max(0.0),
        delta,
    ))
}

/// `label`, caption side: `v`'s caption against every edge it doesn't touch.
pub fn label_caption(scene: &Scene, v: usize, mut each: impl FnMut(u32, i64)) -> i64 {
    let prepared = &scene.prepared;
    let delta = scene.prepared.tuning.delta_label * scene.edge_length;
    let mut sum = 0;
    if let Some(own) = caption(scene, v) {
        scene.edge_grid.near_rect(
            &grow(segment_rect(own.0, own.1), own.2 + delta),
            |e| scene.edge_rect(e as usize),
            |e| {
                let [a, b] = prepared.edges[e as usize].map(|x| x as usize);
                if a != v && b != v {
                    let c = gap(scene, scene.p[a], scene.p[b], own);
                    if c != 0 {
                        sum += c;
                        each(e, c);
                    }
                }
            },
        );
    }
    sum
}

/// `label`, edge side: edge `e` against other nodes' captions (handed to `each`), and each end's own caption against
/// the part of the edge past the caption's start (only in the sum: it moves with the edge alone). Without any caption
/// in the graph, 0 at once.
pub fn label_edge(scene: &Scene, e: u32, mut each: impl FnMut(usize, i64)) -> i64 {
    if !scene.captions {
        return 0;
    }
    let delta = scene.prepared.tuning.delta_label * scene.edge_length;
    let [a, b] = scene.prepared.edges[e as usize].map(|x| x as usize);
    let mut sum = 0;
    scene.node_grid.visit(
        &grow(segment_rect(scene.p[a], scene.p[b]), scene.reach[1] + delta),
        |u| scene.node_rect(u as usize),
        |u| {
            let u = u as usize;
            if u != a
                && u != b
                && let Some(other) = caption(scene, u)
            {
                let share = gap(scene, scene.p[a], scene.p[b], other);
                if share != 0 {
                    sum += share;
                    each(u, share);
                }
            }
        },
    );
    for (end, far) in [(a, b), (b, a)] {
        let (near, far) = (scene.p[end], scene.p[far]);
        let length = math::hypot(far[0] - near[0], far[1] - near[1]);
        if length <= scene.prepared.boxes.caption_gap {
            continue;
        }
        if let Some(own) = caption(scene, end) {
            let t = scene.prepared.boxes.caption_gap / length;
            let cut = [
                near[0] + (far[0] - near[0]) * t,
                near[1] + (far[1] - near[1]) * t,
            ];
            sum += gap(scene, cut, far, own);
        }
    }
    sum
}

/// `stress`: `v` against the nodes it is paired with. The pairs are symmetric (every pair, or edges and pivots), so a
/// kept move updates its partners by the same amounts.
pub fn stress(scene: &Scene, v: usize, mut each: impl FnMut(usize, i64)) -> i64 {
    let prepared = &scene.prepared;
    let mut sum = 0;
    prepared.pairs.each(&prepared.graph, v, |u, hop| {
        let want = scene.unit * f64::from(hop);
        let c = qs(math::powi((scene.distance(v, u) - want) / want, 2));
        sum += c;
        each(u, c);
    });
    sum
}

/// `node_edge` of node `v` where it is now: its node side and its edges' sides.
pub fn node_edge_at(scene: &Scene, v: usize) -> i64 {
    node_edge_node(scene, v, |_, _| {})
        + scene.prepared.incident[v]
            .iter()
            .map(|&e| node_edge_edge(scene, e, |_, _| {}))
            .sum::<i64>()
}

/// `label` of node `v` where it is now: its caption side and its edges' sides.
pub fn label_at(scene: &Scene, v: usize) -> i64 {
    label_caption(scene, v, |_, _| {})
        + scene.prepared.incident[v]
            .iter()
            .map(|&e| label_edge(scene, e, |_, _| {}))
            .sum::<i64>()
}

/// The sums per node and per edge.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sums {
    /// Per node, by the node slots.
    pub nodes: Vec<[i64; 4]>,
    /// Per edge, by the edge slots.
    pub edges: Vec<[i64; 5]>,
}

/// The pairs node `v` and its edges take part in, where they are now: the partners' shares, and `v`'s and its edges'
/// own sums.
struct Touch {
    to_nodes: Vec<(usize, usize, i64)>,
    to_edges: Vec<(usize, u32, i64)>,
    own: [i64; 4],
    own_edges: Vec<[i64; 5]>,
}

/// Which sums a scene reads, as [`Scene::score`] reads them: per node slot ([`NODE`] to [`STRESS`]) whether its term
/// is on, and whether crossings count. A sum nothing reads stays 0, so a run without the crossing terms never scans
/// its edges' crossings when a move is kept.
#[derive(Debug, Clone, Copy)]
struct Counted {
    slots: [bool; 4],
    crossings: bool,
}

impl Counted {
    fn of(scene: &Scene) -> Self {
        let on = |term: Term| scene.weights.get(term) != 0.0;
        Self {
            slots: [
                on(Term::Node),
                on(Term::NodeEdge),
                on(Term::Label) && scene.captions,
                on(Term::Stress),
            ],
            crossings: scene.counts_crossings(),
        }
    }
}

/// Node `v`'s own sums (by the node slots), each partner's share handed to `to_nodes` or `to_edges`.
fn node_own(
    scene: &Scene,
    v: usize,
    on: Counted,
    mut to_nodes: impl FnMut(usize, usize, i64),
    mut to_edges: impl FnMut(usize, u32, i64),
) -> [i64; 4] {
    [
        on.slots[NODE].then(|| node(scene, v, |u, c| to_nodes(NODE, u, c))),
        on.slots[NODE_EDGE]
            .then(|| node_edge_node(scene, v, |e, c| to_edges(EDGE_NODE_EDGE, e, c))),
        on.slots[LABEL].then(|| label_caption(scene, v, |e, c| to_edges(EDGE_LABEL, e, c))),
        on.slots[STRESS].then(|| stress(scene, v, |u, c| to_nodes(STRESS, u, c))),
    ]
    .map(Option::unwrap_or_default)
}

/// Edge `e`'s own sums ([crossings, cos², penalty, `node_edge`, label]): they depend on the edge alone, so either of
/// its nodes gets the same. Each partner's share goes to `to_nodes` or `to_edges`.
fn edge_own(
    scene: &Scene,
    e: u32,
    on: Counted,
    mut to_nodes: impl FnMut(usize, usize, i64),
    mut to_edges: impl FnMut(usize, u32, i64),
) -> [i64; 5] {
    let [crossed, shallow, close] = if on.crossings {
        edge_pairs(scene, e, |f, c| {
            for (k, &share) in c.iter().enumerate() {
                if share != 0 {
                    to_edges(k, f, share);
                }
            }
        })
    } else {
        [0; 3]
    };
    [
        crossed,
        shallow,
        close,
        if on.slots[NODE_EDGE] {
            node_edge_edge(scene, e, |w, c| to_nodes(NODE_EDGE, w, c))
        } else {
            0
        },
        if on.slots[LABEL] {
            label_edge(scene, e, |u, c| to_nodes(LABEL, u, c))
        } else {
            0
        },
    ]
}

impl Touch {
    fn of(scene: &Scene, v: usize) -> Self {
        let mut to_nodes = Vec::new();
        let mut to_edges = Vec::new();
        let on = Counted::of(scene);
        let own = node_own(
            scene,
            v,
            on,
            |k, u, c| to_nodes.push((k, u, c)),
            |k, e, c| to_edges.push((k, e, c)),
        );
        let own_edges = scene.prepared.incident[v]
            .iter()
            .map(|&e| {
                edge_own(
                    scene,
                    e,
                    on,
                    |k, u, c| to_nodes.push((k, u, c)),
                    |k, f, c| to_edges.push((k, f, c)),
                )
            })
            .collect();
        Self {
            to_nodes,
            to_edges,
            own,
            own_edges,
        }
    }
}

impl Sums {
    /// Every sum from scratch, each node's as a kept move would give it.
    pub fn build(scene: &Scene) -> Self {
        let mut sums = Self {
            nodes: vec![[0; 4]; scene.p.len()],
            edges: vec![[0; 5]; scene.prepared.edges.len()],
        };
        // Each node's sums and each edge's once: a node's touch would compute every edge at both its ends
        let on = Counted::of(scene);
        for (v, own) in sums.nodes.iter_mut().enumerate() {
            *own = node_own(scene, v, on, |_, _, _| {}, |_, _, _| {});
        }
        for (e, own) in (0_u32..).zip(&mut sums.edges) {
            *own = edge_own(scene, e, on, |_, _, _| {}, |_, _, _| {});
        }
        sums
    }

    /// Every sum from scratch, a node's touch at a time: the slow form [`Sums::build`] must match.
    #[cfg(test)]
    pub fn build_by_touch(scene: &Scene) -> Self {
        let mut sums = Self {
            nodes: vec![[0; 4]; scene.p.len()],
            edges: vec![[0; 5]; scene.prepared.edges.len()],
        };
        for v in 0..scene.p.len() {
            sums.take(scene, v, Touch::of(scene, v));
        }
        sums
    }

    /// Node `v` and its edges take their sums from `touch`.
    fn take(&mut self, scene: &Scene, v: usize, touch: Touch) {
        self.nodes[v] = touch.own;
        for (&e, &sums) in scene.prepared.incident[v].iter().zip(&touch.own_edges) {
            self.edges[e as usize] = sums;
        }
    }

    /// Node `v`'s terms from the sums: by the node slots, `node_edge` and `label` with its edges' sides added, then
    /// its edges' [crossings, cos², penalty].
    pub fn local(&self, scene: &Scene, v: usize) -> ([i64; 4], [i64; 3]) {
        let mut node = self.nodes[v];
        let mut edges = [0; 3];
        for &e in &scene.prepared.incident[v] {
            let sums = self.edges[e as usize];
            node[NODE_EDGE] += sums[EDGE_NODE_EDGE];
            node[LABEL] += sums[EDGE_LABEL];
            for k in 0..3 {
                edges[k] += sums[k];
            }
        }
        (node, edges)
    }

    /// Node `v` moved from `old` to where it is now (the grids not yet told): the partners lose its pairs at `old`
    /// and gain them where it is; `v` and its edges take their new sums.
    pub fn moved(&mut self, scene: &mut Scene, v: usize, old: Point) {
        let new = scene.p[v];
        scene.p[v] = old;
        let lost = Touch::of(scene, v);
        scene.p[v] = new;
        let gained = Touch::of(scene, v);
        for (sign, touch) in [(-1, &lost), (1, &gained)] {
            for &(k, u, c) in &touch.to_nodes {
                self.nodes[u][k] += sign * c;
            }
            for &(k, e, c) in &touch.to_edges {
                self.edges[e as usize][k] += sign * c;
            }
        }
        self.take(scene, v, gained);
    }
}
