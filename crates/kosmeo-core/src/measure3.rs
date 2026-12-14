//! The 3D measures (design section 9.1): crossings as seen from the default camera, how many of them are apart in
//! depth, the thickness, and the measures that keep their meaning in space (stress, edge lengths, sphere overlaps).
//! The default camera looks down z, so the view is the x, y plane.

use crate::budget::Budget;
use crate::geometry::{Point, cross};
use crate::graph::Graph;
use crate::grid::segment_rect;
use crate::grid3::{Still3, point_segment, segment_segment};
use crate::math;
use crate::measure::edge_pairs;
use crate::output::Measures;
use crate::pairs::Pairs;

/// A point in space.
pub type Point3 = [f64; 3];

fn plane(q: &Point3) -> Point {
    [q[0], q[1]]
}

fn distance(a: &Point3, b: &Point3) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "measures are reported in f32; every value is a count, a ratio or a length far inside its range"
)]
fn narrow(value: f64) -> f32 {
    value as f32
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a count estimate, rounded, far inside u32"
)]
fn round_count(value: f64) -> u32 {
    value.round() as u32
}

/// Crossings seen from the default camera, `(crossings, separated, edges done)`: edge pairs that cross in x, y without
/// sharing an end (the plane test of [`crate::measure::crossings`], over the same kind of grid), and of those the ones
/// whose edges are apart in z at the crossing by at least a node diameter (twice the largest radius of the four ends).
/// Each candidate pair spends one check of `budget`; once it runs out, no further edge starts after the first, and
/// fewer than all edges are done.
pub fn view(
    p: &[Point3],
    edges: &[[u32; 2]],
    radius: &[f64],
    budget: &mut Budget,
) -> (u32, u32, usize) {
    let rects = edges
        .iter()
        .map(|&[a, b]| segment_rect(plane(&p[a as usize]), plane(&p[b as usize])))
        .collect();
    let (mut crossings, mut separated) = (0, 0);
    let done = edge_pairs(rects, 0.0, budget, |i, others| {
        let first = edges[i];
        for &j in others {
            let second = edges[j as usize];
            if first.iter().any(|end| second.contains(end)) {
                continue;
            }
            let ends = [first[0], first[1], second[0], second[1]];
            let [pa, pb, pc, pd] = ends.map(|v| p[v as usize]);
            if !cross(plane(&pa), plane(&pb), plane(&pc), plane(&pd)) {
                continue;
            }
            crossings += 1;
            // Where they cross: pa + on_first (pb - pa) = pc + on_second (pd - pc) in x, y; a proper crossing has a
            // nonzero denominator
            let (ab, cd, ac) = (
                [pb[0] - pa[0], pb[1] - pa[1]],
                [pd[0] - pc[0], pd[1] - pc[1]],
                [pc[0] - pa[0], pc[1] - pa[1]],
            );
            let det = ab[0] * cd[1] - ab[1] * cd[0];
            let on_first = (ac[0] * cd[1] - ac[1] * cd[0]) / det;
            let on_second = (ac[0] * ab[1] - ac[1] * ab[0]) / det;
            let depth =
                (pa[2] + on_first * (pb[2] - pa[2]) - (pc[2] + on_second * (pd[2] - pc[2]))).abs();
            let diameter = 2.0
                * ends
                    .map(|v| radius[v as usize])
                    .into_iter()
                    .fold(0.0, f64::max);
            separated += u32::from(depth >= diameter);
        }
    });
    (crossings, separated, done)
}

/// The eigenvalues and eigenvectors (the columns) of the symmetric 3 by 3 matrix `m`, by Jacobi rotations, largest
/// off-diagonal entry first; the eigenvalues unordered. Square roots only, so the same bytes on every platform.
fn eigen(mut m: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut vectors = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        let (mut row, mut col, mut top) = (0, 1, m[0][1].abs());
        for (i, j) in [(0, 2), (1, 2)] {
            if m[i][j].abs() > top {
                (row, col, top) = (i, j, m[i][j].abs());
            }
        }
        let scale = m[0][0].abs() + m[1][1].abs() + m[2][2].abs();
        if top <= 1e-15 * scale || top == 0.0 {
            break;
        }
        // The rotation that zeroes m[row][col] (Numerical Recipes' form)
        let theta = (m[col][col] - m[row][row]) / (2.0 * m[row][col]);
        let tan = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
        let cos = 1.0 / (tan * tan + 1.0).sqrt();
        let sin = tan * cos;
        let turn = |pair: (f64, f64)| (cos * pair.0 - sin * pair.1, sin * pair.0 + cos * pair.1);
        for k in 0..3 {
            (m[k][row], m[k][col]) = turn((m[k][row], m[k][col]));
        }
        for k in 0..3 {
            (m[row][k], m[col][k]) = turn((m[row][k], m[col][k]));
        }
        for axis in &mut vectors {
            (axis[row], axis[col]) = turn((axis[row], axis[col]));
        }
    }
    ([m[0][0], m[1][1], m[2][2]], vectors)
}

/// The shortest extent along the three principal axes over the longest, from 0 to 1: 1 for a ball or cube, 0 for a
/// flat layout, and 0 for a single spot. With tied principal variances (a cube) the axes are the coordinate axes, so
/// a turned cube reads thinner than one along them.
pub fn thickness(p: &[Point3]) -> f64 {
    let n = p.len() as f64;
    if p.is_empty() {
        return 0.0;
    }
    let mut mean = [0.0; 3];
    for q in p {
        for k in 0..3 {
            mean[k] += q[k] / n;
        }
    }
    let mut covariance = [[0.0; 3]; 3];
    for q in p {
        let d = [q[0] - mean[0], q[1] - mean[1], q[2] - mean[2]];
        for i in 0..3 {
            for j in 0..3 {
                covariance[i][j] += d[i] * d[j];
            }
        }
    }
    let (_, vectors) = eigen(covariance);
    let extent = |axis: usize| {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for q in p {
            let along = (0..3).map(|k| q[k] * vectors[k][axis]).sum::<f64>();
            lo = lo.min(along);
            hi = hi.max(along);
        }
        hi - lo
    };
    // The extents are compared, not the variances: the axis of least variance can reach further end to end than the
    // axis of most (1.047 on the 3D gate)
    let extents = [extent(0), extent(1), extent(2)];
    let widest = extents.iter().copied().fold(0.0, f64::max);
    if widest > 0.0 {
        extents.iter().copied().fold(f64::INFINITY, f64::min) / widest
    } else {
        0.0
    }
}

/// The cube of side `cell` each point lies in, and the points sorted by cube, then by index.
pub(crate) fn cubes(p: &[Point3], cell: f64) -> (Vec<[i64; 3]>, Vec<u32>) {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "clamped first, with room for a neighbour's index; NaN maps to 0"
    )]
    let key = |q: &Point3| q.map(|x| (x / cell).floor().clamp(-1e18, 1e18) as i64);
    let keys: Vec<[i64; 3]> = p.iter().map(key).collect();
    let mut order: Vec<u32> =
        (0..u32::try_from(p.len()).expect("point counts fit in u32")).collect();
    // In index order already, so equal cubes stay so
    crate::sort::ids(&mut order, &mut |a, b| {
        keys[a as usize].cmp(&keys[b as usize])
    });
    (keys, order)
}

/// The pairs of spheres that overlap, centres closer than the sum of their radii, in index order. Over a grid of cubes
/// twice the largest radius, so only neighbouring cubes are searched; each candidate spends one check of `budget`, and
/// once it runs out the list stops there.
///
/// # Panics
///
/// If there are more than `u32::MAX` nodes.
pub fn sphere_overlaps(p: &[Point3], radius: &[f64], budget: &mut Budget) -> Vec<[u32; 2]> {
    sphere_overlaps_of(p, radius, None, budget)
}

/// [`sphere_overlaps`] for the pairs with at least one end `active` marks (all when `None`): after a pass of a
/// projection only the spheres it moved can overlap anew, so the next pass searches only around them.
///
/// # Panics
///
/// If there are more than `u32::MAX` nodes.
pub fn sphere_overlaps_of(
    p: &[Point3],
    radius: &[f64],
    active: Option<&[bool]>,
    budget: &mut Budget,
) -> Vec<[u32; 2]> {
    let cell = 2.0 * radius.iter().copied().fold(0.0, f64::max);
    if p.len() < 2 || cell <= 0.0 {
        return Vec::new();
    }
    let (keys, order) = cubes(p, cell);
    // The spheres in cube order, so a cube's neighbours lie side by side
    let near: Vec<(Point3, f64, u32)> = order
        .iter()
        .map(|&v| (p[v as usize], radius[v as usize], v))
        .collect();
    // Where each cube's spheres start, and the end; and each sphere's cube
    let mut starts = Vec::new();
    let mut cube = vec![0; p.len()];
    let mut last = None;
    for (at, &v) in order.iter().enumerate() {
        if last != Some(keys[v as usize]) {
            last = Some(keys[v as usize]);
            starts.push(at);
        }
        cube[v as usize] = starts.len() - 1;
    }
    let count = starts.len();
    starts.push(p.len());
    // Per cube, the spheres of the three cubes along z in each of the nine columns around it: one stretch of the
    // order, whose ends only move forward from a cube to the next
    let mut stretches = vec![[(0, 0); 9]; count];
    for (column, (dx, dy)) in (-1..=1)
        .flat_map(|x| (-1..=1).map(move |y| (x, y)))
        .enumerate()
    {
        let (mut from, mut to) = (0, 0);
        for at in 0..count {
            let [x, y, z] = keys[order[starts[at]] as usize];
            let key = |at: usize| keys[order[starts[at]] as usize];
            while from < count && key(from) < [x + dx, y + dy, z - 1] {
                from += 1;
            }
            while to < count && key(to) <= [x + dx, y + dy, z + 1] {
                to += 1;
            }
            stretches[at][column] = (starts[from], starts[to]);
        }
    }
    let mut pairs = Vec::new();
    let on = |v: usize| active.is_none_or(|marks| marks[v]);
    for a in (0..p.len()).filter(|&a| on(a)) {
        let around = &stretches[cube[a]];
        let wanted = around.iter().map(|(from, to)| to - from).sum();
        let mut paid = budget.spend_each(wanted);
        for &(from, to) in around {
            let here = &near[from..to.min(from + paid)];
            paid -= here.len();
            for &(q, size, b) in here {
                if distance(&p[a], &q) < radius[a] + size {
                    let b = b as usize;
                    // Each pair once: from its lower end when both are searched, else from the searched one
                    let once = if on(b) { b > a } else { b != a };
                    if once {
                        pairs.push([
                            u32::try_from(a.min(b)).expect("fits"),
                            u32::try_from(a.max(b)).expect("fits"),
                        ]);
                    }
                }
            }
        }
        if budget.ran_out() {
            break;
        }
    }
    crate::sort::pairs(&mut pairs);
    pairs
}

/// The clutter of a layout in space, `[nodes near edges, near edge pairs]`: node and edge pairs, the node not an end
/// of the edge, where the node's sphere comes within `node_gap` of the edge; and edge pairs without a shared end that
/// come within `edge_gap` of each other. Each candidate spends one check of `budget`; once it runs out, no further
/// edge starts.
pub fn clutter(
    p: &[Point3],
    edges: &[[u32; 2]],
    radius: &[f64],
    [node_gap, edge_gap]: [f64; 2],
    budget: &mut Budget,
) -> [u32; 2] {
    let reach = radius.iter().copied().fold(0.0, f64::max) + node_gap;
    let total: f64 = edges
        .iter()
        .map(|&[a, b]| distance(&p[a as usize], &p[b as usize]))
        .sum();
    // Cells at least this wide, so a mean edge takes at most 512 samples however many gaps it spans (a warm start's
    // nodes may lie millions of units apart); wider cells only offer more pairs to the exact tests below. On a large
    // graph at most 64, as they are kept for every edge: 512 take 1.5 GB at 400,000 edges
    let samples = if p.len() > 20_000 { 32 } else { 256 };
    let widest = total / (samples * edges.len().max(1)) as f64;
    let mut nodes = Still3::new(reach.max(widest), p.iter().map(|q| [q, q]));
    let mut lines = Still3::new(
        edge_gap.max(widest),
        edges.iter().map(|&[a, b]| [&p[a as usize], &p[b as usize]]),
    );
    let mut count = [0, 0];
    let mut near = Vec::new();
    for (i, &[a, b]) in (1..).zip(edges) {
        if budget.ran_out() {
            break;
        }
        let (pa, pb) = (&p[a as usize], &p[b as usize]);
        nodes.near(pa, pb, reach, 0, &mut near);
        pay(&mut near, budget);
        for &v in &near {
            count[0] += u32::from(
                v != a
                    && v != b
                    && point_segment(&p[v as usize], pa, pb) < radius[v as usize] + node_gap,
            );
        }
        lines.near(pa, pb, edge_gap, i, &mut near);
        pay(&mut near, budget);
        for &j in &near {
            let [c, d] = edges[j as usize];
            count[1] += u32::from(
                a != c
                    && a != d
                    && b != c
                    && b != d
                    && segment_segment(pa, pb, &p[c as usize], &p[d as usize]) < edge_gap,
            );
        }
    }
    count
}

/// Spends a check on each of the candidates `near`; when they don't all fit, the first by id are kept.
fn pay(near: &mut Vec<u32>, budget: &mut Budget) {
    let paid = budget.spend_each(near.len());
    if paid < near.len() {
        near.sort_unstable();
        near.truncate(paid);
    }
}

/// Measures a 3D layout at `p`: the view crossings, their separation in depth and the thickness, sphere overlaps (in
/// `node_overlaps`), the clutter in space at `gaps`, the plane measures' edge clearance and edge gap (`node_edge`,
/// `edge_edge`, see [`clutter`]), stress and the edge lengths as the plane measures take them (lengths in units of
/// `edge_length`). The plane-only measures (crossings, angles, areas, captions) stay at their empty values: no edges
/// cross in space. Spends `budget` on the overlaps, the clutter and the view; once it runs out the clutter counts are
/// lower bounds, the view's counts are extrapolated from the share of edge pairs covered, and [`Measures::partial`] is
/// set.
pub fn measure(
    p: &[Point3],
    graph: &Graph,
    pairs: &Pairs,
    radius: &[f64],
    gaps: [f64; 2],
    edge_length: f64,
    budget: &mut Budget,
) -> Measures {
    let mut m = Measures {
        min_cross_angle: 90.0,
        median_cross_angle: 90.0,
        ..Measures::default()
    };
    if p.is_empty() {
        return m;
    }
    let edges = graph.edges();
    let mut overlaps = budget.split(0.5);
    m.node_overlaps =
        u32::try_from(sphere_overlaps(p, radius, &mut overlaps).len()).unwrap_or(u32::MAX);
    budget.reclaim(&overlaps);
    let mut near = budget.split(0.5);
    [m.node_edge, m.edge_edge] = clutter(p, &edges, radius, gaps, &mut near);
    budget.reclaim(&near);
    let (crossings, separated, done) = view(p, &edges, radius, budget);
    let covered = if done < edges.len() {
        let left = (edges.len() - done) as f64 / edges.len() as f64;
        (1.0 - left * left).max(1e-9)
    } else {
        1.0
    };
    m.view_crossings = round_count(f64::from(crossings) / covered);
    m.depth_separated = round_count(f64::from(separated) / covered);
    m.partial = overlaps.ran_out() || near.ran_out() || budget.ran_out();
    m.thickness = narrow(thickness(p));
    if edges.is_empty() {
        return m;
    }
    let lengths: Vec<f64> = edges
        .iter()
        .map(|&[a, b]| distance(&p[a as usize], &p[b as usize]))
        .collect();
    let count = lengths.len() as f64;
    let total: f64 = lengths.iter().sum();
    let mean = total / count;
    m.length_sum = narrow(total / edge_length);
    m.length_mean = narrow(mean / edge_length);
    m.length_sq = narrow(
        lengths
            .iter()
            .map(|l| math::powi(l / edge_length, 2))
            .sum::<f64>(),
    );
    if mean <= 0.0 {
        return m;
    }
    let variance = lengths.iter().map(|l| math::powi(l - mean, 2)).sum::<f64>() / count;
    m.spread = narrow(variance.sqrt() / mean);
    // Stress as the plane measure takes it: drawn distance at the mean edge length against hop distance
    let (mut sum, mut counted) = (0.0, 0_u32);
    for a in 0..p.len() {
        pairs.each(graph, a, |b, hop| {
            if b > a {
                let hop = f64::from(hop);
                sum += math::powi((distance(&p[a], &p[b]) / mean - hop) / hop, 2);
                counted += 1;
            }
        });
    }
    if counted > 0 {
        m.stress = narrow(sum / f64::from(counted));
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::GraphInput;
    use crate::measure::crossings;

    /// The counts as they were taken first, a candidate at a time: what the faster ones must equal, the checks they
    /// spend included.
    mod reference {
        use super::super::*;
        use crate::grid::{Grid, Rect};
        use crate::grid3::Grid3;

        pub fn clutter(
            p: &[Point3],
            edges: &[[u32; 2]],
            radius: &[f64],
            [node_gap, edge_gap]: [f64; 2],
            budget: &mut Budget,
        ) -> [u32; 2] {
            let reach = radius.iter().copied().fold(0.0, f64::max) + node_gap;
            let total: f64 = edges
                .iter()
                .map(|&[a, b]| distance(&p[a as usize], &p[b as usize]))
                .sum();
            // Cells at least this wide, so a mean edge takes at most 512 samples however many gaps it spans (a warm start's
            // nodes may lie millions of units apart); wider cells only offer more pairs to the exact tests below
            let widest = total / (256 * edges.len().max(1)) as f64;
            let (mut nodes, mut lines) = (
                Grid3::new(reach.max(widest), p.len()),
                Grid3::new(edge_gap.max(widest), edges.len()),
            );
            for (v, q) in (0..).zip(p) {
                nodes.insert(v, q, q);
            }
            for (e, &[a, b]) in (0..).zip(edges) {
                lines.insert(e, &p[a as usize], &p[b as usize]);
            }
            let mut count = [0, 0];
            let mut near = Vec::new();
            for (i, &[a, b]) in edges.iter().enumerate() {
                if budget.ran_out() {
                    break;
                }
                let (pa, pb) = (&p[a as usize], &p[b as usize]);
                nodes.near(pa, pb, reach, &mut near);
                for &v in &near {
                    count[0] += u32::from(
                        budget.spend(1)
                            && v != a
                            && v != b
                            && point_segment(&p[v as usize], pa, pb)
                                < radius[v as usize] + node_gap,
                    );
                }
                lines.near(pa, pb, edge_gap, &mut near);
                for &j in near.iter().filter(|&&j| j as usize > i) {
                    let [c, d] = edges[j as usize];
                    count[1] += u32::from(
                        budget.spend(1)
                            && a != c
                            && a != d
                            && b != c
                            && b != d
                            && segment_segment(pa, pb, &p[c as usize], &p[d as usize]) < edge_gap,
                    );
                }
            }
            count
        }

        pub fn sphere_overlaps_of(
            p: &[Point3],
            radius: &[f64],
            active: Option<&[bool]>,
            budget: &mut Budget,
        ) -> Vec<[u32; 2]> {
            let cell = 2.0 * radius.iter().copied().fold(0.0, f64::max);
            if p.len() < 2 || cell <= 0.0 {
                return Vec::new();
            }
            let (keys, order) = cubes(p, cell);
            let mut pairs = Vec::new();
            let on = |v: usize| active.is_none_or(|marks| marks[v]);
            for a in (0..p.len()).filter(|&a| on(a)) {
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            let target = [keys[a][0] + dx, keys[a][1] + dy, keys[a][2] + dz];
                            let start = order.partition_point(|&v| keys[v as usize] < target);
                            for &b in order[start..]
                                .iter()
                                .take_while(|&&v| keys[v as usize] == target)
                            {
                                if !budget.spend(1) {
                                    pairs.sort_unstable();
                                    return pairs;
                                }
                                let b = b as usize;
                                // Each pair once: from its lower end when both are searched, else from the searched one
                                let once = if on(b) { b > a } else { b != a };
                                if once && distance(&p[a], &p[b]) < radius[a] + radius[b] {
                                    pairs.push([
                                        u32::try_from(a.min(b)).expect("fits"),
                                        u32::try_from(a.max(b)).expect("fits"),
                                    ]);
                                }
                            }
                        }
                    }
                }
            }
            pairs.sort_unstable();
            pairs
        }

        pub fn view(
            p: &[Point3],
            edges: &[[u32; 2]],
            radius: &[f64],
            budget: &mut Budget,
        ) -> (u32, u32, usize) {
            let rects: Vec<Rect> = edges
                .iter()
                .map(|&[a, b]| segment_rect(plane(&p[a as usize]), plane(&p[b as usize])))
                .collect();
            // Cells the mean extent of an edge's box, as the plane counts use
            let cell = rects
                .iter()
                .map(|r| (r[1] - r[0]).max(r[3] - r[2]))
                .sum::<f64>()
                / rects.len().max(1) as f64;
            let grid = Grid::new(&rects, cell.max(1.0));
            let (mut crossings, mut separated) = (0, 0);
            let mut near = Vec::new();
            for (i, &rect) in rects.iter().enumerate() {
                near.clear();
                let mut seen = 0;
                grid.visit(
                    &rect,
                    |j| rects[j as usize],
                    |j| {
                        seen += 1;
                        if j as usize > i {
                            near.push(j as usize);
                        }
                    },
                );
                if !budget.spend(seen) && i > 0 {
                    return (crossings, separated, i);
                }
                near.sort_unstable();
                let first = edges[i];
                for &j in &near {
                    let second = edges[j];
                    if first.iter().any(|end| second.contains(end)) {
                        continue;
                    }
                    let ends = [first[0], first[1], second[0], second[1]];
                    let [pa, pb, pc, pd] = ends.map(|v| p[v as usize]);
                    if !cross(plane(&pa), plane(&pb), plane(&pc), plane(&pd)) {
                        continue;
                    }
                    crossings += 1;
                    // Where they cross: pa + on_first (pb - pa) = pc + on_second (pd - pc) in x, y; a proper crossing has a
                    // nonzero denominator
                    let (ab, cd, ac) = (
                        [pb[0] - pa[0], pb[1] - pa[1]],
                        [pd[0] - pc[0], pd[1] - pc[1]],
                        [pc[0] - pa[0], pc[1] - pa[1]],
                    );
                    let det = ab[0] * cd[1] - ab[1] * cd[0];
                    let on_first = (ac[0] * cd[1] - ac[1] * cd[0]) / det;
                    let on_second = (ac[0] * ab[1] - ac[1] * ab[0]) / det;
                    let depth = (pa[2] + on_first * (pb[2] - pa[2])
                        - (pc[2] + on_second * (pd[2] - pc[2])))
                        .abs();
                    let diameter = 2.0
                        * ends
                            .map(|v| radius[v as usize])
                            .into_iter()
                            .fold(0.0, f64::max);
                    separated += u32::from(depth >= diameter);
                }
            }
            (crossings, separated, rects.len())
        }
    }

    /// Nodes in a cube of `side`, every seventh on another's spot, with edges between any two of them and radii from
    /// 2 to 12.
    fn scattered(
        seed: u64,
        n: usize,
        m: usize,
        side: f64,
    ) -> (Vec<Point3>, Vec<[u32; 2]>, Vec<f64>) {
        let mut rng = crate::rng::Rng::new(seed);
        let mut p: Vec<Point3> = (0..n)
            .map(|_| std::array::from_fn(|_| (rng.next_f64() - 0.5) * side))
            .collect();
        for v in (7..n).step_by(7) {
            p[v] = p[v - 7];
        }
        let edges = (0..m)
            .map(|_| [(); 2].map(|()| u32::try_from(rng.below(n)).expect("small")))
            .collect();
        let radius = (0..n).map(|_| 2.0 + 10.0 * rng.next_f64()).collect();
        (p, edges, radius)
    }

    /// Budgets that cut a count short in many places, and one that doesn't.
    const BUDGETS: [u64; 8] = [0, 1, 57, 400, 1_111, 6_000, 20_011, u64::MAX];

    #[test]
    fn the_overlaps_and_their_checks_are_those_of_a_candidate_at_a_time() {
        for (seed, side) in [(1, 0.0), (2, 40.0), (3, 150.0), (4, 1_500.0), (5, 1e200)] {
            let (p, _, radius) = scattered(seed, 120, 0, side);
            let some: Vec<bool> = (0..p.len()).map(|v| v % 5 < 2).collect();
            for active in [None, Some(&some[..])] {
                for checks in BUDGETS {
                    let (mut one, mut other) = (Budget::new(checks), Budget::new(checks));
                    assert_eq!(
                        sphere_overlaps_of(&p, &radius, active, &mut one),
                        reference::sphere_overlaps_of(&p, &radius, active, &mut other),
                        "seed {seed}, {checks} checks"
                    );
                    assert_eq!(one, other, "seed {seed}, {checks} checks");
                }
            }
        }
    }

    #[test]
    fn the_view_and_its_checks_are_those_of_a_candidate_at_a_time() {
        for (seed, side) in [(1, 0.0), (2, 40.0), (3, 1_500.0)] {
            let (p, edges, radius) = scattered(seed, 90, 160, side);
            for checks in BUDGETS {
                let (mut one, mut other) = (Budget::new(checks), Budget::new(checks));
                assert_eq!(
                    view(&p, &edges, &radius, &mut one),
                    reference::view(&p, &edges, &radius, &mut other),
                    "seed {seed}, {checks} checks"
                );
                assert_eq!(one, other, "seed {seed}, {checks} checks");
            }
        }
    }

    #[test]
    fn the_clutter_and_its_checks_are_those_of_a_candidate_at_a_time() {
        for (seed, side) in [(1, 0.0), (2, 40.0), (3, 300.0), (4, 1_500.0), (5, 4e7)] {
            let (p, edges, radius) = scattered(seed, 90, 160, side);
            for gaps in [[3.0, 4.0], [0.0, 0.0], [25.0, 1.0], [1.0, 60.0]] {
                for checks in BUDGETS {
                    let (mut one, mut other) = (Budget::new(checks), Budget::new(checks));
                    assert_eq!(
                        clutter(&p, &edges, &radius, gaps, &mut one),
                        reference::clutter(&p, &edges, &radius, gaps, &mut other),
                        "seed {seed}, gaps {gaps:?}, {checks} checks"
                    );
                    assert_eq!(one, other, "seed {seed}, gaps {gaps:?}, {checks} checks");
                }
            }
        }
    }

    #[test]
    fn spheres_past_any_cube_index_still_overlap() {
        let p = [[1e300, 0.0, 0.0], [1e300, 0.5, 0.0], [0.0; 3]];
        let pairs = sphere_overlaps(&p, &[1.0; 3], &mut Budget::unlimited());
        assert_eq!(pairs, [[0, 1]]);
    }

    #[test]
    fn edges_a_hundred_million_long_are_still_near_each_other_and_a_node() {
        // Two edges half a unit apart at one spot far from both ends, and a node half a unit from the first
        let p = [
            [-5e7, 0.0, 0.0],
            [5e7, 0.0, 0.0],
            [-5e7 + 37.0, -3e7, 0.5],
            [5e7 + 37.0, 3e7, 0.5],
            [51.0, 0.5, 0.0],
        ];
        let edges = [[0, 1], [2, 3]];
        let found = clutter(&p, &edges, &[0.1; 5], [1.0; 2], &mut Budget::unlimited());
        assert_eq!(found, [1, 1]);
    }

    #[test]
    fn a_crossing_in_view_counts_and_is_separated_only_when_apart_in_depth() {
        // Two edges crossing at (1, 1) seen from above: at z 0 and 0.5 (radius 0.2: 0.4 apart is a diameter), then
        // at 0 and 0.3
        let edges = [[0, 1], [2, 3]];
        let radius = [0.2; 4];
        let apart = [
            [0.0, 0.0, 0.0],
            [2.0, 2.0, 0.0],
            [0.0, 2.0, 0.5],
            [2.0, 0.0, 0.5],
        ];
        assert_eq!(
            view(&apart, &edges, &radius, &mut Budget::unlimited()),
            (1, 1, 2)
        );
        let close = [
            [0.0, 0.0, 0.0],
            [2.0, 2.0, 0.0],
            [0.0, 2.0, 0.3],
            [2.0, 0.0, 0.3],
        ];
        assert_eq!(
            view(&close, &edges, &radius, &mut Budget::unlimited()),
            (1, 0, 2)
        );
        // Sloped edges: the first rises from z 0 to 2 (1 at the crossing), the second sits at z 0.5: 0.5 apart
        let sloped = [
            [0.0, 0.0, 0.0],
            [2.0, 2.0, 2.0],
            [0.0, 2.0, 0.5],
            [2.0, 0.0, 0.5],
        ];
        assert_eq!(
            view(&sloped, &edges, &radius, &mut Budget::unlimited()),
            (1, 1, 2)
        );
        // Edges sharing an end never cross, and edges apart in x, y don't either
        let shared = [[0.0, 0.0, 0.0], [2.0, 2.0, 0.0], [0.0, 2.0, 0.0]];
        assert_eq!(
            view(
                &shared,
                &[[0, 1], [0, 2]],
                &[0.2; 3],
                &mut Budget::unlimited()
            )
            .0,
            0
        );
    }

    #[test]
    fn the_view_counts_what_the_plane_count_counts() {
        let mut rng = crate::rng::Rng::new(9);
        let p: Vec<Point3> = (0..300)
            .map(|_| {
                [
                    rng.next_f64() * 50.0,
                    rng.next_f64() * 50.0,
                    rng.next_f64() * 50.0,
                ]
            })
            .collect();
        let edges: Vec<[u32; 2]> = (0..600)
            .map(|_| {
                let a = u32::try_from(rng.below(300)).expect("small");
                [
                    a,
                    (a + 1 + u32::try_from(rng.below(299)).expect("small")) % 300,
                ]
            })
            .collect();
        let flat: Vec<Point> = p.iter().map(plane).collect();
        let want = crossings(&flat, &edges, &mut Budget::unlimited()).expect("unlimited");
        let (got, separated, done) = view(&p, &edges, &[1.0; 300], &mut Budget::unlimited());
        assert_eq!((got, done), (want, 600));
        assert!(
            want > 100 && separated < got && separated > 0,
            "{want} {separated}"
        );
    }

    #[test]
    fn thickness_is_one_for_a_cube_and_small_for_a_slab() {
        let corners: Vec<Point3> = (0..8)
            .map(|i| {
                [
                    f64::from(i & 1),
                    f64::from((i >> 1) & 1),
                    f64::from((i >> 2) & 1),
                ]
            })
            .collect();
        assert!(
            (thickness(&corners) - 1.0).abs() < 1e-9,
            "{}",
            thickness(&corners)
        );
        // A 10 by 4 by 0.5 slab, turned off the axes: its thin side over its long one
        let (c, s) = (0.6, 0.8);
        let slab: Vec<Point3> = (0..8)
            .map(|i| {
                let q = [
                    10.0 * f64::from(i & 1),
                    4.0 * f64::from((i >> 1) & 1),
                    0.5 * f64::from((i >> 2) & 1),
                ];
                [c * q[0] - s * q[2], q[1], s * q[0] + c * q[2]]
            })
            .collect();
        assert!(
            (thickness(&slab) - 0.05).abs() < 1e-9,
            "{}",
            thickness(&slab)
        );
        assert_eq!(thickness(&[[1.0, 2.0, 3.0]; 4]), 0.0);
        // Two outliers along y: y has the least variance but the longest reach (3 against x's 2), which read 1.5
        let mut reach: Vec<Point3> = (0..20)
            .map(|i| {
                [
                    f64::from(i & 1) * 2.0 - 1.0,
                    0.0,
                    f64::from((i >> 1) & 1) - 0.5,
                ]
            })
            .collect();
        reach.extend([[0.0, 1.5, 0.0], [0.0, -1.5, 0.0]]);
        assert!(
            (thickness(&reach) - 1.0 / 3.0).abs() < 1e-9,
            "{}",
            thickness(&reach)
        );
    }

    #[test]
    fn spheres_overlap_when_their_centres_are_closer_than_their_radii() {
        // 0 and 1 overlap (1.9 apart, radii 1 + 1); 1 and 2 touch (2 apart); 3 is large and reaches 0 diagonally
        let p = [
            [0.0, 0.0, 0.0],
            [1.9, 0.0, 0.0],
            [3.9, 0.0, 0.0],
            [-2.0, -2.0, -2.0],
        ];
        let radius = [1.0, 1.0, 1.0, 2.5];
        assert_eq!(
            sphere_overlaps(&p, &radius, &mut Budget::unlimited()),
            vec![[0, 1], [0, 3]]
        );
    }

    #[test]
    fn a_path_in_space_measures_like_a_path_in_the_plane() {
        // A straight path of 4 edges of length 2 along a diagonal: stress 0, spread 0, mean length 2 L at L = 1
        let input = GraphInput::new(5, vec![[0, 1], [1, 2], [2, 3], [3, 4]]);
        let graph = Graph::new(&input);
        let step = 2.0 / 3_f64.sqrt();
        let p: Vec<Point3> = (0..5).map(|i| [f64::from(i) * step; 3]).collect();
        let m = measure(
            &p,
            &graph,
            &Pairs::of(&graph),
            &[0.1; 5],
            [
                crate::measure::EDGE_CLEARANCE,
                crate::measure::EDGE_EDGE_GAP,
            ],
            1.0,
            &mut Budget::unlimited(),
        );
        assert!(m.stress.abs() < 1e-6 && m.spread.abs() < 1e-6, "{m:?}");
        assert!((m.length_mean - 2.0).abs() < 1e-6);
        assert_eq!((m.view_crossings, m.node_overlaps), (0, 0));
        assert!(m.thickness.abs() < 1e-6);
    }
}
