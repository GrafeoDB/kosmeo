//! Points in 2 or 3 dimensions, `[f64; D]`. The helpers keep the 2D arithmetic exactly as the plane code wrote it
//! (axis 0 first, then axis 1), so a 2D run gives the same bytes as before the engine took a dimension.

use kosmeo_core::rng::Rng;

/// The squared distance between `a` and `b`, `dx² + dy² (+ dz²)` (`math::powi` squares as `x * x`).
#[inline]
pub fn distance2<const D: usize>(a: &[f64; D], b: &[f64; D]) -> f64 {
    squared(&sub(a, b))
}

/// The length of `v`: in 2D exactly `math::hypot`, `sqrt(x² + y²)`; in 3D `sqrt(x² + y² + z²)`. `sqrt` is correctly
/// rounded under IEEE 754, so it gives the same bytes on every platform.
#[inline]
pub fn length<const D: usize>(v: &[f64; D]) -> f64 {
    squared(v).sqrt()
}

/// `x² + y² (+ z²)`, as `x * x + y * y`.
#[inline]
pub fn squared<const D: usize>(v: &[f64; D]) -> f64 {
    let mut sum = v[0] * v[0];
    for x in &v[1..] {
        sum += x * x;
    }
    sum
}

/// `a - b`.
#[inline]
pub fn sub<const D: usize>(a: &[f64; D], b: &[f64; D]) -> [f64; D] {
    std::array::from_fn(|k| a[k] - b[k])
}

/// A point uniformly in the ball of `radius` around the origin, by rejection from its cube (on average 1.9 tries in
/// 3D), so it needs no transcendental function.
pub fn in_ball<const D: usize>(rng: &mut Rng, radius: f64) -> [f64; D] {
    loop {
        let q: [f64; D] = std::array::from_fn(|_| 2.0 * rng.next_f64() - 1.0);
        if squared(&q) <= 1.0 {
            return q.map(|x| x * radius);
        }
    }
}

/// The first `B` axes of `q`, for the core's plane functions (B = 2) and the 3D measures (B = 3): a copy when `A` is
/// `B`.
///
/// # Panics
///
/// If `B` is more than `A`.
#[inline]
pub fn cast<const A: usize, const B: usize>(q: &[f64; A]) -> [f64; B] {
    std::array::from_fn(|k| q[k])
}

#[cfg(test)]
mod tests {
    use kosmeo_core::math;

    use super::*;

    #[test]
    fn the_plane_forms_are_the_core_ones() {
        let (a, b) = ([1.5, -2.25], [0.125, 7.0]);
        assert_eq!(
            length(&sub(&a, &b)).to_bits(),
            math::hypot(a[0] - b[0], a[1] - b[1]).to_bits()
        );
        assert_eq!(
            distance2(&a, &b).to_bits(),
            (math::powi(a[0] - b[0], 2) + math::powi(a[1] - b[1], 2)).to_bits()
        );
    }

    #[test]
    fn ball_points_stay_inside() {
        let mut rng = Rng::new(5);
        for _ in 0..1000 {
            let q: [f64; 3] = in_ball(&mut rng, 4.0);
            assert!(length(&q) <= 4.0);
        }
    }
}
