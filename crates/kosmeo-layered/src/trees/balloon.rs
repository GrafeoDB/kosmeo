//! The balloon tree (after Carrière and Kazman 1995; Lin and Yen 2005): each node's children on a circle around it,
//! each child's subtree inside its own balloon, the balloons on the circle just far enough out not to overlap. A
//! balloon is the circle enclosing the node and its children's balloons; the node sits off its centre, on the side
//! facing its parent, so an edge reaches the node without crossing the balloon and a chain stays a line. The root's
//! children go all round it; any other node's take an arc facing away from its parent. Balloons from the bottom up,
//! positions from the top down.

use kosmeo_core::geometry::Point;
use kosmeo_core::math;

/// The angle a non-root node's children may take, facing away from its parent.
const ARC: f64 = std::f64::consts::PI;

/// Per node of the tree under `root`, its position, the root at the origin: `children` the spanning tree (left to
/// right), `half` each node's half width, `length` the least edge length and `gap` the least space between two
/// balloons. Nodes outside the tree stay at the origin.
pub fn place(
    children: &[Vec<u32>],
    root: usize,
    half: &[f64],
    length: f64,
    gap: f64,
) -> Vec<Point> {
    let n = children.len();
    let mut order = Vec::new();
    let mut stack = vec![root];
    while let Some(v) = stack.pop() {
        order.push(v);
        for &c in children[v].iter().rev() {
            stack.push(c as usize);
        }
    }
    // Bottom up, per node: the least distance for its children's balloon centres (`ring`), its balloon's radius
    // (`radius`) and how far the balloon's centre lies from the node (`offset`)
    let mut ring = vec![0.0; n];
    let mut radius = half.to_vec();
    let mut offset = vec![0.0; n];
    // and the centre's direction from the node, against the node's facing
    let mut tilt = vec![0.0; n];
    for &v in order.iter().rev() {
        if children[v].is_empty() {
            continue;
        }
        let kids: Vec<usize> = children[v].iter().map(|&c| c as usize).collect();
        let room = if v == root {
            std::f64::consts::TAU
        } else {
            ARC
        };
        let nearest = |c: usize| nearest(c, v, &radius, &offset, half, length, gap);
        let fits = |r: f64| -> bool {
            kids.iter()
                .map(|&c| 2.0 * asin(((radius[c] + gap / 2.0) / nearest(c).max(r)).min(1.0)))
                .sum::<f64>()
                <= room
        };
        // Each child as near as it may be (clear of the node, an edge length out); where they don't fit side by side,
        // the least `r` that pushes the nearer ones out far enough, by bisection. A small child beside a big one so
        // sits close in, not out on the big one's circle
        let mut low = 0.0;
        if !fits(low) {
            let mut high = kids.iter().map(|&c| nearest(c)).fold(0.0, f64::max) * 2.0;
            while !fits(high) && high < 1e15 {
                high *= 2.0;
            }
            for _ in 0..60 {
                let middle = f64::midpoint(low, high);
                if fits(middle) {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            low = high;
        }
        ring[v] = low;
        // The balloon: the least circle that holds the node and the children's balloons. Each distance is convex in
        // the centre, so their maximum is, and so is its least over y for each x: ternary search in x over one in y.
        // The root stays the centre of its own
        let far: Vec<f64> = kids.iter().map(|&c| nearest(c).max(low)).collect();
        let centres: Vec<Point> = arrange(&kids, &radius, &far, room, gap)
            .into_iter()
            .zip(&far)
            .map(|(angle, &d)| [d * math::cos(angle), d * math::sin(angle)])
            .collect();
        let reach = |x: f64, y: f64| -> f64 {
            kids.iter()
                .zip(&centres)
                .map(|(&c, q)| math::hypot(q[0] - x, q[1] - y) + radius[c])
                .fold(half[v] + math::hypot(x, y), f64::max)
        };
        let bound = far.iter().copied().fold(0.0, f64::max);
        let (x, y) = if v == root {
            (0.0, 0.0)
        } else {
            let best_y = |x: f64| least(-bound, bound, |y| reach(x, y));
            let x = least(-bound, bound, |x| reach(x, best_y(x)));
            (x, best_y(x))
        };
        offset[v] = math::hypot(x, y);
        tilt[v] = math::atan2(y, x);
        radius[v] = reach(x, y);
    }
    // Top down: each node faces away from its parent (`away`); its children's balloon centres around it, each balloon
    // turned so its node sits on the side facing back
    let mut p = vec![[0.0; 2]; n];
    let mut away = vec![0.0; n];
    for &v in &order {
        if children[v].is_empty() {
            continue;
        }
        let kids: Vec<usize> = children[v].iter().map(|&c| c as usize).collect();
        let room = if v == root {
            std::f64::consts::TAU
        } else {
            ARC
        };
        let far: Vec<f64> = kids
            .iter()
            .map(|&c| nearest(c, v, &radius, &offset, half, length, gap).max(ring[v]))
            .collect();
        for ((&c, angle), &d) in kids
            .iter()
            .zip(arrange(&kids, &radius, &far, room, gap))
            .zip(&far)
        {
            let theta = away[v] + angle;
            let out = d - offset[c];
            p[c] = [
                p[v][0] + out * math::cos(theta),
                p[v][1] + out * math::sin(theta),
            ];
            away[c] = theta - tilt[c];
        }
    }
    p
}

/// The least distance from node `v` to its child `c`'s balloon centre: the balloon clear of the node, the child an
/// edge length out.
fn nearest(
    c: usize,
    v: usize,
    radius: &[f64],
    offset: &[f64],
    half: &[f64],
    length: f64,
    gap: f64,
) -> f64 {
    (radius[c] + half[v] + gap).max(offset[c] + length)
}

/// The children's directions around a node, relative to its own facing: each child the angle its balloon takes at
/// its distance `far`, in order across `room` (centred on the facing), the spare angle shared evenly. Each balloon
/// stays inside its own angle, so balloons at different distances can't overlap either.
fn arrange(kids: &[usize], radius: &[f64], far: &[f64], room: f64, gap: f64) -> Vec<f64> {
    let sizes: Vec<f64> = kids
        .iter()
        .zip(far)
        .map(|(&c, &d)| 2.0 * asin(((radius[c] + gap / 2.0) / d).min(1.0)))
        .collect();
    let used: f64 = sizes.iter().sum();
    #[allow(clippy::cast_precision_loss, reason = "child counts are small")]
    let spare = (room - used).max(0.0) / sizes.len() as f64;
    let mut at = -room / 2.0 + spare / 2.0;
    sizes
        .into_iter()
        .map(|size| {
            let angle = at + size / 2.0;
            at += size + spare;
            angle
        })
        .collect()
}

/// The x in [low, high] where the convex `f` is least, by ternary search.
fn least(mut low: f64, mut high: f64, f: impl Fn(f64) -> f64) -> f64 {
    for _ in 0..32 {
        let a = low + (high - low) / 3.0;
        let b = high - (high - low) / 3.0;
        if f(a) <= f(b) {
            high = b;
        } else {
            low = a;
        }
    }
    f64::midpoint(low, high)
}

/// asin through the core's atan2 (no platform asin: identical bytes everywhere).
fn asin(x: f64) -> f64 {
    math::atan2(x, (1.0 - x * x).max(0.0).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn children_sit_on_a_circle_and_no_two_nodes_overlap() {
        // A root with five children; child 1 has six leaves, child 2 three, the rest none
        let mut children: Vec<Vec<u32>> = vec![vec![1, 2, 3, 4, 5]];
        children.push((6..12).collect());
        children.push((12..15).collect());
        children.extend((3..15).map(|_| Vec::new()));
        let half = vec![7.0; 15];
        let p = place(&children, 0, &half, 55.0, 14.0);
        let far = |a: usize, b: usize| math::hypot(p[a][0] - p[b][0], p[a][1] - p[b][1]);
        // Leaves equally far from their parent
        for c in 7..12 {
            assert!((far(1, c) - far(1, 6)).abs() < 1e-6);
        }
        for a in 0..15 {
            for b in a + 1..15 {
                assert!(far(a, b) >= 14.0 - 1e-6, "{a} and {b}: {}", far(a, b));
            }
        }
    }

    #[test]
    fn a_chain_stays_a_line_and_a_deep_tree_finite() {
        // A path of 2,000 nodes with a leaf on each: the balloons grow by a step per level, not a factor
        let mut children: Vec<Vec<u32>> = (0..2_000_u32)
            .map(|v| {
                if v < 1_999 {
                    vec![v + 1, 2_000 + v]
                } else {
                    Vec::new()
                }
            })
            .collect();
        children.extend((0..1_999).map(|_| Vec::new()));
        let half = vec![7.0; children.len()];
        let p = place(&children, 0, &half, 55.0, 14.0);
        assert!(p.iter().all(|q| q[0].is_finite() && q[1].is_finite()));
        let span = p
            .iter()
            .map(|q| math::hypot(q[0], q[1]))
            .fold(0.0, f64::max);
        assert!(span < 2_000.0 * 200.0, "{span}");
    }
}
