//! Plane geometry the engines and the measures share: crossings, distances, crossing angles and the clearance penalty.

use crate::math;

/// A point in the plane.
pub type Point = [f64; 2];

/// grafeo-ui's seed spiral: node i at radius 10 sqrt(i), turned by the golden angle (2.39996 radians) each node. The
/// force engine's `classic` start, and where the engines put the nodes of a graph without edges.
pub fn spiral(n: usize) -> Vec<Point> {
    (0..n)
        .map(|i| {
            let (radius, turn) = (10.0 * (i as f64).sqrt(), i as f64 * 2.39996);
            [radius * math::cos(turn), radius * math::sin(turn)]
        })
        .collect()
}

fn sub(from: Point, to: Point) -> Point {
    [from[0] - to[0], from[1] - to[1]]
}

fn dot(left: Point, right: Point) -> f64 {
    left[0] * right[0] + left[1] * right[1]
}

/// Twice the signed area of triangle `p0 p1 p2`: positive when `p2` lies left of `p0 p1`, 0 on the line.
fn orient(p0: Point, p1: Point, p2: Point) -> f64 {
    let (along, to) = (sub(p1, p0), sub(p2, p0));
    along[0] * to[1] - along[1] * to[0]
}

/// Whether segments `a0 a1` and `b0 b1` cross properly: each one's ends strictly on both sides of the other. Segments
/// that share an end or touch at a point don't.
pub fn cross(a0: Point, a1: Point, b0: Point, b1: Point) -> bool {
    orient(a0, a1, b0) * orient(a0, a1, b1) < 0.0 && orient(b0, b1, a0) * orient(b0, b1, a1) < 0.0
}

/// The distance from `point` to segment `s0 s1`.
pub fn point_segment(point: Point, s0: Point, s1: Point) -> f64 {
    let along = sub(s1, s0);
    let length2 = dot(along, along);
    let t = if length2 == 0.0 {
        0.0
    } else {
        (dot(sub(point, s0), along) / length2).clamp(0.0, 1.0)
    };
    let near = [s0[0] + t * along[0], s0[1] + t * along[1]];
    math::hypot(point[0] - near[0], point[1] - near[1])
}

/// The distance between segments `a0 a1` and `b0 b1`: 0 when they cross, else the nearest end to the other segment.
pub fn segment_segment(a0: Point, a1: Point, b0: Point, b1: Point) -> f64 {
    if cross(a0, a1, b0, b1) {
        return 0.0;
    }
    point_segment(a0, b0, b1)
        .min(point_segment(a1, b0, b1))
        .min(point_segment(b0, a0, a1))
        .min(point_segment(b1, a0, a1))
}

/// cos² of the angle between segments `a0 a1` and `b0 b1`: 0 when square, 1 when parallel. A zero-length segment
/// gives 0.
pub fn cos2(a0: Point, a1: Point, b0: Point, b1: Point) -> f64 {
    let (first, second) = (sub(a1, a0), sub(b1, b0));
    math::powi(dot(first, second), 2) / (dot(first, first) * dot(second, second)).max(1e-9)
}

/// The clearance penalty `max(0, 1 - gap / delta)²`: 1 when touching, 0 at `delta` or more.
pub fn phi(gap: f64, delta: f64) -> f64 {
    math::powi((1.0 - gap / delta).max(0.0), 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_needs_a_proper_intersection() {
        assert!(cross([0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]));
        // A shared end, and one segment ending on the other, are not crossings
        assert!(!cross([0.0, 0.0], [2.0, 2.0], [2.0, 2.0], [3.0, 0.0]));
        assert!(!cross([0.0, 0.0], [2.0, 0.0], [1.0, 0.0], [1.0, 3.0]));
    }

    #[test]
    fn point_to_segment_clamps_to_the_ends() {
        let d = point_segment([2.0, 1.0], [0.0, 0.0], [1.0, 0.0]);
        assert!((d - 2.0_f64.sqrt()).abs() < 1e-12);
        assert!((point_segment([0.5, 3.0], [0.0, 0.0], [1.0, 0.0]) - 3.0).abs() < 1e-12);
    }

    #[test]
    fn crossing_segments_are_at_distance_zero() {
        assert_eq!(
            segment_segment([0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]),
            0.0
        );
        assert!(
            (segment_segment([0.0, 0.0], [1.0, 0.0], [0.0, 2.0], [1.0, 2.0]) - 2.0).abs() < 1e-12
        );
    }

    #[test]
    fn square_crossing_has_cos2_zero() {
        assert!(cos2([0.0, 0.0], [1.0, 0.0], [0.5, -1.0], [0.5, 1.0]).abs() < 1e-12);
        assert!((cos2([0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [3.0, 1.0]) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn cos2_of_a_zero_length_segment_is_finite() {
        assert!(cos2([1.0, 1.0], [1.0, 1.0], [0.0, 0.0], [1.0, 0.0]).is_finite());
    }

    #[test]
    fn phi_is_one_at_zero_and_zero_past_delta() {
        assert_eq!(phi(0.0, 2.0), 1.0);
        assert_eq!(phi(2.0, 2.0), 0.0);
        assert_eq!(phi(5.0, 2.0), 0.0);
        assert!((phi(1.0, 2.0) - 0.25).abs() < 1e-12);
    }
}
