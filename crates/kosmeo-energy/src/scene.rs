//! The energy's state for one layout: positions, the resolved weights, the centre, the layout's unit and the area the
//! shape term measures against; and the local energy, every term node `v`'s place changes, weighted and normalised
//! (design sections 4.1 and 4.2). Ported from `Scene` in `lab/energy.py`.

use kosmeo_core::geometry::Point;
use kosmeo_core::grid::{Grid, Rect, Segments, segment_rect};
use kosmeo_core::math;
use kosmeo_core::{Shape, Term};

use crate::prepared::Prepared;
use crate::terms;
use crate::terms::focus::RingTerm;
use crate::terms::group::GroupTerm;
use crate::terms::sample::PairSample;
use crate::terms::sums::{self, Sums};
use crate::weights::Weights;

/// The state the local energy reads.
#[derive(Debug, Clone)]
pub struct Scene {
    /// The graph.
    pub prepared: Prepared,
    /// Positions, one per node.
    pub p: Vec<Point>,
    /// The resolved weights.
    pub weights: Weights,
    /// The shape the `shape` term measures against.
    pub shape: Shape,
    /// The ideal edge length L, the unit of the clearances.
    pub edge_length: f64,
    /// The centre the `shape` and `centre` terms measure from.
    pub centre: Point,
    /// The layout's own unit (see [`Scene::regress`]).
    pub unit: f64,
    /// The area the `shape` term measures against.
    pub area: f64,
    /// Positions to stay near, for the `stability` term.
    pub previous: Option<Vec<Point>>,
    /// The node boxes, for the clearance terms.
    pub node_grid: Grid,
    /// The edges' bounding boxes, for the crossing and clearance terms.
    pub edge_grid: Segments,
    /// The largest node radius and the largest half caption height: how far a query must reach for any node.
    pub reach: [f64; 2],
    /// Whether any node has a caption; without one `label` is 0 and asks no query.
    pub captions: bool,
    /// The pair terms per node and per edge, kept current: a move's old place reads them.
    pub sums: Sums,
    /// `focus`: the rings each node is held on.
    pub rings: Option<RingTerm>,
    /// `grouped`: the groups each node is kept with.
    pub groups: Option<GroupTerm>,
    /// Whether a move's crossings are counted even with their terms off, for a run that keeps no move adding one.
    pub held: bool,
    /// A dense run's crossing terms (0.3.0 spec, E5 step 2b): set only over the threshold; `None` keeps every query as
    /// it was.
    pub dense: Option<Dense>,
}

/// The crossing terms of a dense run: crossings from a fixed pair sample, clearance exact on a grid of its own.
#[derive(Debug, Clone)]
pub struct Dense {
    /// The pairs whose crossings count, and the scale to every pair.
    pub sample: PairSample,
    /// The partners asked for per edge (`chosen.crossing_sample`).
    pub per_edge: usize,
    /// The edges again, in cells about the clearance reach wide, for `edge_edge` alone.
    pub close: Segments,
}

impl Scene {
    /// A scene at positions `p`: its centre, its unit and the area it fills by `shape`.
    pub fn new(
        prepared: Prepared,
        p: Vec<Point>,
        weights: Weights,
        shape: Shape,
        edge_length: f64,
    ) -> Self {
        let mut scene = Self::unbuilt(prepared, p, weights, shape, edge_length);
        scene.rebuild();
        scene
    }

    /// [`Scene::new`] without its grids and sums: the caller builds them once, with [`Scene::rebuild`] or
    /// [`Scene::densify`], so a dense run doesn't build the exact sums first only to replace them.
    pub(crate) fn unbuilt(
        prepared: Prepared,
        p: Vec<Point>,
        weights: Weights,
        shape: Shape,
        edge_length: f64,
    ) -> Self {
        let n = p.len().max(1) as f64;
        let centre = [
            p.iter().map(|q| q[0]).sum::<f64>() / n,
            p.iter().map(|q| q[1]).sum::<f64>() / n,
        ];
        let area = shape.area(&p).max(1e-9);
        let boxes = &prepared.boxes;
        let reach = [
            boxes.radius.iter().copied().fold(0.0, f64::max),
            boxes.caption.iter().map(|c| c[1] / 2.0).fold(0.0, f64::max),
        ];
        let captions = boxes.caption.iter().any(|c| c[0] > 0.0);
        let mut scene = Self {
            prepared,
            p,
            weights,
            shape,
            edge_length,
            centre,
            unit: edge_length,
            area,
            previous: None,
            node_grid: Grid::new(&[], edge_length),
            edge_grid: Segments::new(&[], edge_length),
            reach,
            captions,
            sums: Sums::default(),
            rings: None,
            groups: None,
            held: false,
            dense: None,
        };
        scene.unit = scene.regress();
        scene
    }

    /// Node `u`'s box where it is now.
    pub fn node_rect(&self, u: usize) -> Rect {
        self.prepared.boxes.extent(u, self.p[u])
    }

    /// Edge `e`'s bounding box where it is now.
    pub fn edge_rect(&self, e: usize) -> Rect {
        let [a, b] = self.edge_ends(e);
        segment_rect(a, b)
    }

    /// Where edge `e` runs, from its first end to its second.
    pub fn edge_ends(&self, e: usize) -> [Point; 2] {
        self.prepared.edges[e].map(|end| self.p[end as usize])
    }

    /// Whether a move's crossings count: a crossing term is on, or the crossings are held.
    pub(crate) fn counts_crossings(&self) -> bool {
        let on = |term: Term| self.weights.get(term) != 0.0;
        self.held || on(Term::Cross) || on(Term::CrossAngle) || on(Term::EdgeEdge)
    }

    /// Turns the dense crossing terms on: about `per_edge` sampled partners per edge, drawn from `seed`.
    pub fn densify(&mut self, per_edge: usize, seed: u64) {
        let sample = PairSample::draw(&self.prepared.edges, per_edge, seed);
        self.dense = Some(Dense {
            sample,
            per_edge,
            close: Segments::new(&[], self.close_cell()),
        });
        self.rebuild();
    }

    /// The crossing candidates every edge's query gathers, summed (each pair counted from both edges), with the
    /// layout grown or shrunk about its centre to `area`: what the cap on work per move reads (0.3.0 spec, E5 step 3).
    /// As the scene counts its crossings, or, given `partners` (a sample's entries, summed over the edges), as a
    /// dense run would: the sample, then the clearance on the close grid. Counts only; the scene is unchanged.
    pub(crate) fn gathered_at(&self, area: f64, partners: Option<u64>) -> u64 {
        if !self.counts_crossings() {
            return 0;
        }
        let n = self.p.len().max(1) as f64;
        let centre = [
            self.p.iter().map(|q| q[0]).sum::<f64>() / n,
            self.p.iter().map(|q| q[1]).sum::<f64>() / n,
        ];
        let scale = (area / self.shape.area(&self.p).max(1e-9)).sqrt();
        let at = |q: Point| {
            [
                centre[0] + (q[0] - centre[0]) * scale,
                centre[1] + (q[1] - centre[1]) * scale,
            ]
        };
        let ends: Vec<[Point; 2]> = (0..self.prepared.edges.len())
            .map(|e| self.edge_ends(e).map(at))
            .collect();
        let partners = partners.or_else(|| {
            self.dense
                .as_ref()
                .map(|dense| dense.sample.partners.iter().map(|p| p.len() as u64).sum())
        });
        let cell = if partners.is_some() {
            self.close_cell()
        } else {
            self.edge_length
        };
        let delta = self.prepared.tuning.delta_edge_edge * self.edge_length;
        let grid = Segments::new(&ends, cell);
        let mut total = partners.unwrap_or(0);
        for &[a, b] in &ends {
            grid.near_segment(
                a,
                b,
                delta,
                |f| segment_rect(ends[f as usize][0], ends[f as usize][1]),
                |_| total += 1,
            );
        }
        total
    }

    /// The close grid's cell: the clearance reach, so a query gathers about the edges within it.
    fn close_cell(&self) -> f64 {
        self.prepared.tuning.delta_edge_edge * self.edge_length
    }

    /// Both grids from the current positions, cells one edge length wide.
    pub(crate) fn rebuild(&mut self) {
        let nodes: Vec<Rect> = (0..self.p.len()).map(|u| self.node_rect(u)).collect();
        let edges: Vec<[Point; 2]> = (0..self.prepared.edges.len())
            .map(|e| self.edge_ends(e))
            .collect();
        self.node_grid = Grid::new(&nodes, self.edge_length);
        self.edge_grid = Segments::new(&edges, self.edge_length);
        let cell = self.close_cell();
        if let Some(dense) = &mut self.dense {
            dense.close = Segments::new(&edges, cell);
        }
        self.sums = Sums::build(self);
    }

    /// Node `v` moved from `old` to where it is now, and the move is kept: the sums follow, and its box and its edges
    /// move in the grids.
    ///
    /// # Panics
    ///
    /// Never in practice: node indices come from a `u32` node count.
    pub fn moved(&mut self, v: usize, old: Point) {
        let new = self.p[v];
        self.p[v] = old;
        let before = (
            self.node_rect(v),
            self.prepared.incident[v]
                .iter()
                .map(|&e| self.edge_ends(e as usize))
                .collect::<Vec<_>>(),
        );
        self.p[v] = new;
        let mut kept = std::mem::take(&mut self.sums);
        kept.moved(self, v, old);
        self.sums = kept;
        let id = u32::try_from(v).expect("node indices come from a u32 node count");
        self.node_grid.remove(id, &before.0);
        self.node_grid.insert(id, &self.node_rect(v));
        for (&e, &[a, b]) in self.prepared.incident[v].iter().zip(&before.1) {
            let now = self.edge_ends(e as usize);
            self.edge_grid.remove(e, a, b);
            self.edge_grid.insert(e, now[0], now[1]);
            if let Some(dense) = &mut self.dense {
                dense.close.remove(e, a, b);
                dense.close.insert(e, now[0], now[1]);
            }
        }
    }

    /// Moves the scene to positions `p`: the centre, the unit and the area follow.
    pub fn reset(&mut self, p: Vec<Point>) {
        let n = p.len().max(1) as f64;
        self.centre = [
            p.iter().map(|q| q[0]).sum::<f64>() / n,
            p.iter().map(|q| q[1]).sum::<f64>() / n,
        ];
        self.area = self.shape.area(&p).max(1e-9);
        self.p = p;
        self.unit = self.regress();
        self.rebuild();
        self.refit();
    }

    /// The ring spacing and the group centres fitted to the positions, after a reset or a scale step.
    pub fn refit(&mut self) {
        if let Some(rings) = &mut self.rings {
            rings.fit(&self.p, self.edge_length);
        }
        if let Some(groups) = &mut self.groups {
            groups.fit(&self.p, self.shape);
        }
    }

    /// The scale step: the uniform scale about the centre that brings the area the nodes fill to `target`, held between
    /// `low` and `high`. A uniform scale adds no crossing and changes no angle. Returns the scale.
    pub fn rescale(&mut self, target: f64, low: f64, high: f64) -> f64 {
        let n = self.p.len().max(1) as f64;
        let centre = [
            self.p.iter().map(|q| q[0]).sum::<f64>() / n,
            self.p.iter().map(|q| q[1]).sum::<f64>() / n,
        ];
        let scale = (target / self.shape.area(&self.p).max(1e-9))
            .sqrt()
            .clamp(low, high);
        for q in &mut self.p {
            *q = [
                centre[0] + (q[0] - centre[0]) * scale,
                centre[1] + (q[1] - centre[1]) * scale,
            ];
        }
        self.centre = centre;
        self.area = target;
        self.unit = self.regress();
        self.rebuild();
        self.refit();
        scale
    }

    /// The distance between nodes `a` and `b`.
    pub fn distance(&self, a: usize, b: usize) -> f64 {
        math::hypot(self.p[a][0] - self.p[b][0], self.p[a][1] - self.p[b][1])
    }

    /// The layout's own unit: the slope of drawn distance on hop distance, least squares through the origin, near
    /// pairs weighing most. Stress judges the shape against it, so stress leaves the size to the other terms. Without
    /// joined pairs, or with every node on one spot, it is the edge length.
    pub fn regress(&self) -> f64 {
        let n = self.prepared.n();
        let (mut above, mut below) = (0.0, 0.0);
        for a in 0..n {
            self.prepared.pairs.each(&self.prepared.graph, a, |b, hop| {
                if b > a {
                    let hop = f64::from(hop);
                    above += self.distance(a, b) * hop / (hop * hop);
                    below += 1.0;
                }
            });
        }
        let unit = above / below;
        if below > 0.0 && unit > 0.0 {
            unit
        } else {
            self.edge_length
        }
    }

    /// Every term node `v`'s place changes, weighted and divided by its natural count, where it is now.
    pub fn local(&self, v: usize) -> f64 {
        self.score(v, false, |_| false)
            .map_or(0.0, |score| score.energy)
    }

    /// Node `v`'s local energy and its edges' crossings. `kept`: `v` is where the sums were last kept, so the pair
    /// terms read them; otherwise they are queried. The terms come cheapest first, the crossings last, and `stop` is
    /// asked with the running sum after each: once it says stop the score is `None`. Every term is at least 0 with a
    /// weight at least 0, so the sum never falls below a partial one, and a move that can't be kept stops early.
    pub fn score(&self, v: usize, kept: bool, stop: impl Fn(f64) -> bool) -> Option<Score> {
        let (w, norm) = (&self.weights, &self.prepared.norm);
        let on = |term: Term| w.get(term) != 0.0;
        let mut energy = 0.0;
        macro_rules! add {
            ($value:expr) => {{
                energy += $value;
                if stop(energy) {
                    return None;
                }
            }};
        }
        let sums = kept.then(|| self.sums.local(self, v));
        let pairs = |slot: usize| -> i64 {
            if let Some((node, _)) = sums {
                return node[slot];
            }
            match slot {
                sums::NODE => sums::node(self, v, |_, _| {}),
                sums::NODE_EDGE => sums::node_edge_at(self, v),
                sums::LABEL => sums::label_at(self, v),
                _ => sums::stress(self, v, |_, _| {}),
            }
        };
        if on(Term::Length) {
            add!(w.get(Term::Length) * terms::stress::length(self, v) / norm.edges);
        }
        if on(Term::Shape) {
            add!(w.get(Term::Shape) * terms::shape::shape(self, v) / norm.nodes);
        }
        if on(Term::Centre) {
            add!(w.get(Term::Centre) * terms::centre::centre(self, v) / norm.importance);
        }
        if on(Term::Stability) {
            add!(w.get(Term::Stability) * terms::stability::stability(self, v) / norm.nodes);
        }
        if on(Term::Sibling) {
            add!(w.get(Term::Sibling) * terms::sibling::sibling(self, v) / norm.sibling);
        }
        if let Some(rings) = &self.rings
            && rings.weight != 0.0
        {
            add!(rings.weight * terms::focus::ring(self, rings, v) / norm.nodes);
        }
        if let Some(groups) = &self.groups
            && groups.weight != 0.0
        {
            add!(groups.weight * terms::group::group(self, groups, v) / norm.nodes);
        }
        if on(Term::Stress) {
            add!(w.get(Term::Stress) * (pairs(sums::STRESS) as f64 / sums::QS) / norm.pairs);
        }
        if on(Term::Angle) || on(Term::Fan) {
            let [angle, fan] = terms::angle::around(self, v);
            add!((w.get(Term::Angle) * angle + w.get(Term::Fan) * fan) / norm.nodes);
        }
        if on(Term::Node) {
            add!(w.get(Term::Node) * (pairs(sums::NODE) as f64 / sums::Q) / norm.nodes);
        }
        if on(Term::Label) && self.captions {
            add!(w.get(Term::Label) * (pairs(sums::LABEL) as f64 / sums::Q) / norm.nodes);
        }
        if on(Term::NodeEdge) {
            add!(w.get(Term::NodeEdge) * (pairs(sums::NODE_EDGE) as f64 / sums::Q) / norm.nodes);
        }
        if on(Term::Repel) {
            add!(w.get(Term::Repel) * terms::stress::repel(self, v) / norm.all_pairs);
        }
        let mut crossings = 0;
        if self.counts_crossings() {
            #[allow(
                clippy::cast_precision_loss,
                reason = "fixed-point sums far below 2^53 in practice"
            )]
            // A dense run's crossing sums count its sampled pairs: scaled to every pair here
            let scale = self.dense.as_ref().map_or(1.0, |dense| dense.sample.scale);
            let weigh = |[crossed, shallow, close]: [i64; 3]| {
                (scale * w.get(Term::Cross) * crossed as f64
                    + scale * w.get(Term::CrossAngle) * (shallow as f64 / sums::Q)
                    + w.get(Term::EdgeEdge) * (close as f64 / sums::Q))
                    / norm.edges
            };
            let edges = match sums {
                Some((_, edges)) => edges,
                // Inside the query: the weighted sums so far, on top of the terms before, only grow
                None => sums::crossings_until(self, v, |s| stop(energy + weigh(s)))?,
            };
            crossings = edges[sums::CROSSED];
            add!(weigh(edges));
        }
        Some(Score { energy, crossings })
    }
}

/// A node's local energy and the crossings on its edges, from [`Scene::score`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Score {
    /// The weighted, normalised sum of its terms.
    pub energy: f64,
    /// The crossings on its edges (0 when no crossing term is on and the crossings are not held).
    pub crossings: i64,
}

#[cfg(test)]
mod tests {
    use kosmeo_core::GraphInput;

    use super::*;
    use crate::fixture;
    use crate::prepared::Prepared;

    #[test]
    fn unit_and_area_match_the_lab_on_the_sample() {
        let sample = fixture::sample();
        let prepared = Prepared::new(&sample.input);
        let scene = Scene::new(
            prepared.clone(),
            sample.start.clone(),
            Weights::default(),
            Shape::default(),
            55.0,
        );
        assert!((scene.unit - sample.scene[0]).abs() < 1e-9 * sample.scene[0]);
        assert!((scene.area - sample.scene[1]).abs() < 1e-9 * sample.scene[1]);
    }

    #[test]
    fn local_energy_matches_the_lab_on_the_sample() {
        let sample = fixture::sample();
        let prepared = Prepared::new(&sample.input);
        let scene = Scene::new(
            prepared.clone(),
            sample.start.clone(),
            Weights::default(),
            Shape::default(),
            55.0,
        );
        for (v, want) in sample.local.iter().enumerate() {
            let got = scene.local(v);
            assert!(
                (got - want).abs() <= 1e-6 * want.abs().max(1.0),
                "node {v}: {got} against {want}"
            );
        }
    }

    /// A random graph with captions on most nodes, crowded into a small square so many pairs are within reach.
    fn crowded(seed: u64, n: u32, m: usize, side: f64) -> Scene {
        let mut rng = kosmeo_core::rng::Rng::new(seed);
        let edges = (0..m)
            .map(|_| {
                let a = rng.below(n as usize);
                let b = rng.below(n as usize);
                [a, b].map(|x| u32::try_from(x).expect("below n"))
            })
            .collect();
        #[allow(
            clippy::cast_possible_truncation,
            reason = "test captions are small widths"
        )]
        let caption = (0..n)
            .map(|_| {
                let w = rng.next_f64();
                [if w < 0.3 { 0.0 } else { (w * 120.0) as f32 }, 12.0]
            })
            .collect();
        let input = GraphInput {
            caption: Some(caption),
            ..GraphInput::new(n, edges)
        };
        let p = (0..n)
            .map(|_| [rng.next_f64() * side, rng.next_f64() * side])
            .collect();
        Scene::new(
            Prepared::new(&input),
            p,
            Weights::default(),
            Shape::default(),
            55.0,
        )
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
    }

    fn assert_terms_match_the_reference(scene: &Scene) {
        use crate::terms::{brute, clearance, crossing};
        for v in 0..scene.p.len() {
            let pairs = [
                (clearance::node(scene, v), brute::node(scene, v), "node"),
                (
                    clearance::node_edge(scene, v),
                    brute::node_edge(scene, v),
                    "node_edge",
                ),
                (clearance::label(scene, v), brute::label(scene, v), "label"),
            ];
            for (grid, all, term) in pairs {
                assert!(close(grid, all), "{term} at node {v}: {grid} against {all}");
            }
            let (grid, all) = (crossing::edges(scene, v), brute::edges(scene, v));
            for i in 0..3 {
                assert!(
                    close(grid[i], all[i]),
                    "edges[{i}] at node {v}: {grid:?} against {all:?}"
                );
            }
        }
    }

    #[test]
    fn the_local_terms_equal_checking_every_pair() {
        for (seed, side) in [(1, 300.0), (2, 900.0), (3, 60.0)] {
            assert_terms_match_the_reference(&crowded(seed, 120, 200, side));
        }
    }

    #[test]
    fn the_local_terms_stay_exact_after_moves_and_a_rescale() {
        let mut scene = crowded(4, 80, 140, 400.0);
        let mut rng = kosmeo_core::rng::Rng::new(9);
        for _ in 0..300 {
            let v = rng.below(scene.p.len());
            let old = scene.p[v];
            scene.p[v] = [
                old[0] + 80.0 * rng.next_f64() - 40.0,
                old[1] + 80.0 * rng.next_f64() - 40.0,
            ];
            // Kept or put back, as annealing does
            if rng.next_f64() < 0.5 {
                scene.moved(v, old);
            } else {
                scene.p[v] = old;
            }
        }
        assert_terms_match_the_reference(&scene);
        scene.rescale(scene.area * 2.0, 0.0, f64::INFINITY);
        assert_terms_match_the_reference(&scene);
    }

    /// Random moves, kept or put back as annealing does.
    fn shuffle(scene: &mut Scene, seed: u64, moves: usize) {
        let mut rng = kosmeo_core::rng::Rng::new(seed);
        for _ in 0..moves {
            let v = rng.below(scene.p.len());
            let old = scene.p[v];
            scene.p[v] = [
                old[0] + 80.0 * rng.next_f64() - 40.0,
                old[1] + 80.0 * rng.next_f64() - 40.0,
            ];
            if rng.next_f64() < 0.5 {
                scene.moved(v, old);
            } else {
                scene.p[v] = old;
            }
        }
    }

    #[test]
    fn building_each_edge_once_gives_the_sums_a_touch_per_node_gives() {
        // Captions on, so the label slots count too; exact and dense, after moves
        let exact = crowded(5, 80, 400, 300.0);
        let mut dense = exact.clone();
        dense.densify(6, 3);
        for mut scene in [exact, dense] {
            assert_eq!(Sums::build(&scene), Sums::build_by_touch(&scene));
            shuffle(&mut scene, 4, 200);
            assert_eq!(Sums::build(&scene), Sums::build_by_touch(&scene));
        }
    }

    #[test]
    fn a_build_counts_the_candidates_the_edge_queries_gather() {
        let exact = crowded(5, 80, 400, 300.0);
        let mut dense = exact.clone();
        dense.densify(6, 3);
        for scene in [exact, dense] {
            let delta = scene.prepared.tuning.delta_edge_edge * scene.edge_length;
            let mut want = 0_u64;
            for e in 0..scene.prepared.edges.len() {
                let [a, b] = scene.edge_ends(e);
                let grid = match &scene.dense {
                    Some(dense) => {
                        want += dense.sample.partners[e].len() as u64;
                        &dense.close
                    }
                    None => &scene.edge_grid,
                };
                grid.near_segment(a, b, delta, |f| scene.edge_rect(f as usize), |_| want += 1);
            }
            assert!(want > 0);
            let area = scene.shape.area(&scene.p);
            assert_eq!(scene.gathered_at(area, None), want);
            // Counted on a copy: the scene is unchanged, and shrunk to a quarter its edges gather more of each other
            let before = scene.p.clone();
            assert!(scene.gathered_at(area / 4.0, None) > want);
            assert_eq!(scene.p, before);
        }
        // As a dense run would gather: the sample's entries, then the clearance on the close grid
        let mut exact = crowded(5, 80, 400, 300.0);
        let area = exact.shape.area(&exact.p);
        let partners: u64 = PairSample::draw(&exact.prepared.edges, 6, 3)
            .partners
            .iter()
            .map(|p| p.len() as u64)
            .sum();
        let predicted = exact.gathered_at(area, Some(partners));
        exact.densify(6, 3);
        assert_eq!(exact.gathered_at(area, None), predicted);
    }

    #[test]
    fn dense_sums_stay_exact_after_moves_and_a_rescale() {
        let mut scene = crowded(6, 80, 400, 300.0);
        scene.densify(6, 3);
        assert!(scene.dense.is_some());
        shuffle(&mut scene, 9, 300);
        assert_eq!(scene.sums, Sums::build(&scene));
        for v in 0..scene.p.len() {
            let kept = scene.sums.local(&scene, v).1;
            let queried = sums::crossings_until(&scene, v, |_| false).unwrap();
            assert_eq!(kept, queried, "node {v}");
        }
        scene.rescale(scene.area * 2.0, 0.0, f64::INFINITY);
        assert_eq!(scene.sums, Sums::build(&scene));
    }

    #[test]
    fn dense_clearance_is_exact_and_crossings_count_the_sampled_pairs() {
        use kosmeo_core::geometry::cross;
        let exact = crowded(7, 80, 400, 300.0);
        let mut dense = exact.clone();
        dense.densify(6, 3);
        let sample = &dense.dense.as_ref().unwrap().sample;
        for e in 0..exact.prepared.edges.len() {
            let [was, now] = [&exact, &dense].map(|scene| scene.sums.edges[e]);
            assert_eq!(was[sums::CLOSE], now[sums::CLOSE], "edge {e}'s clearance");
            let [pa, pb] = dense.edge_ends(e);
            let crossed = sample.partners[e]
                .iter()
                .filter(|&&f| {
                    let [pc, pd] = dense.edge_ends(f as usize);
                    cross(pa, pb, pc, pd)
                })
                .count();
            assert_eq!(
                now[sums::CROSSED],
                i64::try_from(crossed).unwrap(),
                "edge {e}"
            );
        }
    }

    #[test]
    fn the_rings_and_groups_are_refitted_after_moves_and_a_rescale() {
        use crate::grouped::{GroupSettings, GroupSource, Groups};
        let mut scene = crowded(5, 80, 140, 400.0);
        let rings =
            crate::focus::rings(&scene.prepared.graph, 0, kosmeo_core::FocusRings::Hops, 0.7);
        let of: Vec<u32> = (0..80).map(|v| v % 5).collect();
        let groups = Groups {
            source: GroupSource::Given,
            of,
            size: vec![16; 5],
        };
        let settings = GroupSettings::default();
        scene.rings = Some(RingTerm::new(rings.clone(), 1.0, &scene.p, 55.0));
        scene.groups = Some(GroupTerm::new(
            groups.clone(),
            &settings,
            &scene.p,
            scene.shape,
        ));
        let mut rng = kosmeo_core::rng::Rng::new(9);
        for _ in 0..300 {
            let v = rng.below(scene.p.len());
            let old = scene.p[v];
            scene.p[v] = [
                old[0] + 80.0 * rng.next_f64() - 40.0,
                old[1] + 80.0 * rng.next_f64() - 40.0,
            ];
            scene.moved(v, old);
        }
        scene.rescale(scene.area * 2.0, 0.0, f64::INFINITY);
        // Fitted to the rescaled positions, as fresh terms would be
        assert_eq!(scene.rings, Some(RingTerm::new(rings, 1.0, &scene.p, 55.0)));
        assert_eq!(
            scene.groups,
            Some(GroupTerm::new(groups, &settings, &scene.p, scene.shape))
        );
    }

    #[test]
    fn a_zero_weight_term_contributes_nothing() {
        let input = GraphInput::new(3, vec![[0, 1], [1, 2]]);
        let prepared = Prepared::new(&input);
        let p = vec![[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]];
        let off = Weights::default()
            .with(Term::Node, 0.0)
            .with(Term::NodeEdge, 0.0);
        let on = Scene::new(
            prepared.clone(),
            p.clone(),
            Weights::default(),
            Shape::Circle,
            55.0,
        )
        .local(1);
        let without = Scene::new(prepared, p, off, Shape::Circle, 55.0).local(1);
        assert!(without < on);
    }

    #[test]
    fn the_sums_count_only_what_the_weights_read() {
        // Two edges crossing in an X
        let prepared = Prepared::new(&GraphInput::new(4, vec![[0, 1], [2, 3]]));
        let p = vec![[0.0, 0.0], [100.0, 100.0], [0.0, 100.0], [100.0, 0.0]];
        let crossed = |weights: Weights| {
            let mut scene = Scene::new(prepared.clone(), p.clone(), weights, Shape::Circle, 55.0);
            let before = scene.sums.edges[0][sums::CROSSED];
            let old = scene.p[1];
            scene.p[1] = [100.0, 90.0];
            scene.moved(1, old);
            (before, scene.sums.edges[0][sums::CROSSED])
        };
        let (before, after) = crossed(Weights::default());
        assert!(before > 0 && after > 0, "{before} and {after}");
        let off = Weights::default()
            .with(Term::Cross, 0.0)
            .with(Term::CrossAngle, 0.0)
            .with(Term::EdgeEdge, 0.0);
        assert_eq!(crossed(off), (0, 0));
    }

    #[test]
    fn one_isolated_node_has_finite_energy() {
        let prepared = Prepared::new(&GraphInput::new(1, vec![]));
        let scene = Scene::new(
            prepared.clone(),
            vec![[0.0, 0.0]],
            Weights::default(),
            Shape::default(),
            55.0,
        );
        assert!(scene.local(0).is_finite());
    }

    #[test]
    fn coincident_nodes_have_finite_energy() {
        let prepared = Prepared::new(&GraphInput::new(3, vec![[0, 1], [1, 2]]));
        let weights = Weights::default().with(Term::Repel, 2380.0);
        let scene = Scene::new(
            prepared.clone(),
            vec![[5.0, 5.0]; 3],
            weights,
            Shape::default(),
            55.0,
        );
        for v in 0..3 {
            assert!(scene.local(v).is_finite(), "node {v}");
        }
    }
}
