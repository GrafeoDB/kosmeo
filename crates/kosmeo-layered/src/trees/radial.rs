//! The radial tree: each depth a ring around the root (as Graphviz twopi). Each node needs the angle its own circle
//! and a gap take on its ring, and a subtree the larger of that and its children's needs together; the rings start
//! the edge length apart and all grow by one factor until the root's need fits the full circle. Each subtree then gets
//! a wedge in proportion to its need, a child's inside its parent's, each node in the middle of its own. So
//! neighbours on a ring keep their separation without an equal angle per leaf, which would push every ring out to
//! the outermost one's size.

use kosmeo_core::geometry::Point;
use kosmeo_core::math;

/// Per node of the tree under `root`, its position around the root at the origin: `children` the spanning tree (left
/// to right), `depth` each node's ring, `half` each node's half width, `length` the least gap between rings and `gap`
/// the least space between neighbours on a ring. Nodes outside the tree stay at the origin.
pub fn place(
    children: &[Vec<u32>],
    depth: &[u32],
    root: usize,
    half: &[f64],
    length: f64,
    gap: f64,
) -> Vec<Point> {
    place_wedges(children, depth, root, half, length, gap).0
}

/// [`place`], with each node's wedge `[start, span]` (its angles, from the root) beside the positions.
pub fn place_wedges(
    children: &[Vec<u32>],
    depth: &[u32],
    root: usize,
    half: &[f64],
    length: f64,
    gap: f64,
) -> (Vec<Point>, Vec<[f64; 2]>) {
    let n = children.len();
    // Pre-order from the root, so a parent comes before its children
    let mut order = Vec::new();
    let mut stack = vec![root];
    while let Some(v) = stack.pop() {
        order.push(v);
        for &c in children[v].iter().rev() {
            stack.push(c as usize);
        }
    }
    // Each ring first wide enough for its own nodes side by side and `length` past the one inside it; then all grown
    // by one factor until the root's need (the wedges nested) fits the circle
    let deepest = order.iter().map(|&v| depth[v] as usize).max().unwrap_or(0);
    let mut base = vec![0.0; deepest + 1];
    let mut around = vec![0.0; deepest + 1];
    for &v in &order {
        around[depth[v] as usize] += 2.0 * half[v] + gap;
    }
    for d in 1..=deepest {
        base[d] = (base[d - 1] + length).max(around[d] / std::f64::consts::TAU);
    }
    // and the rings inside a wide one spread out in proportion, so edges into it aren't one long jump
    for d in (1..deepest).rev() {
        #[allow(clippy::cast_precision_loss, reason = "depths are small")]
        let share = d as f64 / (d + 1) as f64;
        base[d] = base[d].max(base[d + 1] * share);
    }
    let mut scale = 1.0;
    let mut need = vec![0.0; n];
    for _ in 0..64 {
        for &v in order.iter().rev() {
            let own = if depth[v] == 0 {
                0.0
            } else {
                let radius = base[depth[v] as usize] * scale;
                // The angle the node's circle and half a gap either side take: 2 asin(size / (2 r))
                2.0 * asin(((half[v] + gap / 2.0) / radius).min(1.0))
            };
            let below: f64 = children[v].iter().map(|&c| need[c as usize]).sum();
            need[v] = own.max(below);
        }
        if need[root] <= std::f64::consts::TAU {
            break;
        }
        scale *= need[root] / std::f64::consts::TAU;
    }
    // Wedges top down: [start, start + span), each child's share of its parent's by need
    let mut start = vec![0.0; n];
    let mut span = vec![0.0; n];
    span[root] = std::f64::consts::TAU;
    let mut p = vec![[0.0; 2]; n];
    for &v in &order {
        let angle = start[v] + span[v] / 2.0;
        let radius = base[depth[v] as usize] * scale;
        p[v] = [radius * math::cos(angle), radius * math::sin(angle)];
        let total: f64 = children[v].iter().map(|&c| need[c as usize]).sum();
        let mut at = start[v];
        for &c in &children[v] {
            let c = c as usize;
            start[c] = at;
            span[c] = if total > 0.0 {
                span[v] * need[c] / total
            } else {
                0.0
            };
            at += span[c];
        }
    }
    let wedges = start.iter().zip(&span).map(|(&a, &b)| [a, b]).collect();
    (p, wedges)
}

/// asin through the core's atan2 (no platform asin: identical bytes everywhere).
fn asin(x: f64) -> f64 {
    math::atan2(x, (1.0 - x * x).max(0.0).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_depth_is_a_ring_and_neighbours_on_a_ring_keep_apart() {
        // A root with four children, each with three leaves
        let mut children = vec![vec![1, 2, 3, 4]];
        children.extend((0..4).map(|i| (0..3).map(|j| 5 + 3 * i + j).collect::<Vec<u32>>()));
        children.extend((0..12).map(|_| Vec::new()));
        let depth: Vec<u32> = (0..17)
            .map(|v| match v {
                0 => 0,
                1..=4 => 1,
                _ => 2,
            })
            .collect();
        let half = vec![7.0; 17];
        let p = place(&children, &depth, 0, &half, 55.0, 27.5);
        assert_eq!(p[0], [0.0, 0.0]);
        let r = |v: usize| math::hypot(p[v][0], p[v][1]);
        for v in 2..=4 {
            assert!((r(v) - r(1)).abs() < 1e-9);
        }
        for v in 6..17 {
            assert!((r(v) - r(5)).abs() < 1e-9);
        }
        assert!(r(5) >= r(1) + 55.0 - 1e-9);
        for a in 1..17 {
            for b in a + 1..17 {
                if (r(a) - r(b)).abs() < 1e-9 {
                    let apart = math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1]);
                    assert!(apart >= 14.0 + 27.5 - 1e-6, "{a} and {b}: {apart}");
                }
            }
        }
    }

    #[test]
    fn a_leaf_on_an_inner_ring_takes_only_the_angle_it_needs() {
        // A root with one leaf and one child that has 40 leaves: the inner leaf needs little angle, so the outer ring
        // isn't pushed out to fit 41 equal shares
        let mut children = vec![vec![1, 2], Vec::new(), (3..43).collect()];
        children.extend((3..43).map(|_| Vec::new()));
        let depth: Vec<u32> = (0..43)
            .map(|v| match v {
                0 => 0,
                1 | 2 => 1,
                _ => 2,
            })
            .collect();
        let p = place(&children, &depth, 0, &vec![7.0; 43], 55.0, 27.5);
        let r = |v: usize| math::hypot(p[v][0], p[v][1]);
        // 40 leaves of 41.5 each fit on a ring of circumference about 1,700: radius about 270, not 41 x 41.5 / 2 pi
        assert!(r(3) < 300.0, "{}", r(3));
    }
}
