//! Shapes and their gauges (design section 4.4).
//!
//! A gauge measures a point against a shape of area 1 centred on the origin, so the shape's boundary is at gauge 1.
//! Every gauge grows linearly with distance, so nodes spread evenly over a shape of area `A` have a mean squared gauge
//! of `A / 2`: the area a layout fills is `2 * mean(gauge^2)`, whatever its shape.

use std::f64::consts::PI;

use crate::geometry::Point;
use crate::math;

/// The outline a layout fills.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// A disc (a ball in 3D).
    Circle,
    /// A square (a cube in 3D).
    Square,
    /// An equilateral triangle, apex up (y grows up, as in every position kosmeo gives).
    Triangle,
    /// A rectangle of this width over height.
    Rectangle {
        /// Width divided by height.
        aspect: f64,
    },
}

impl Default for Shape {
    /// The home frame, 620 by 400.
    fn default() -> Self {
        Self::Rectangle { aspect: 1.55 }
    }
}

impl Shape {
    /// The area `points` fill by this shape: twice their mean squared gauge about their centre (design section 4.4).
    /// Evenly spread points give exactly the area they cover; one far point barely moves it.
    pub fn area(self, points: &[Point]) -> f64 {
        if points.is_empty() {
            return 0.0;
        }
        let n = points.len() as f64;
        let cx = points.iter().map(|q| q[0]).sum::<f64>() / n;
        let cy = points.iter().map(|q| q[1]).sum::<f64>() / n;
        2.0 * points
            .iter()
            .map(|q| math::powi(self.gauge(q[0] - cx, q[1] - cy), 2))
            .sum::<f64>()
            / n
    }

    /// The gauge of the point `(x, y)` against this shape at area 1, centred on the origin.
    pub fn gauge(self, x: f64, y: f64) -> f64 {
        match self {
            Self::Circle => math::hypot(x, y) * PI.sqrt(),
            Self::Square => 2.0 * x.abs().max(y.abs()),
            Self::Triangle => {
                let half = 3.0_f64.sqrt() / 2.0;
                let inradius = 1.0 / (3.0 * 3.0_f64.sqrt()).sqrt();
                (-y).max(half * x + 0.5 * y).max(-half * x + 0.5 * y) / inradius
            }
            Self::Rectangle { aspect } => {
                let r = aspect.sqrt();
                2.0 * (x.abs() / r).max(y.abs() * r)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_boundary_sits_at_gauge_one() {
        let close = |a: f64| (a - 1.0).abs() < 1e-9;
        assert!(close(Shape::Circle.gauge(1.0 / PI.sqrt(), 0.0)));
        assert!(close(Shape::Square.gauge(0.5, 0.2)));
        assert!(close(Shape::Rectangle { aspect: 4.0 }.gauge(1.0, 0.0)));
        assert!(close(Shape::Rectangle { aspect: 4.0 }.gauge(0.0, 0.25)));
        // Apex up in y-up positions: the flat bottom edge lies its inradius below the centroid, the apex twice that above
        let inradius = 1.0 / (3.0 * 3.0_f64.sqrt()).sqrt();
        assert!(close(Shape::Triangle.gauge(0.0, -inradius)));
        assert!(close(Shape::Triangle.gauge(0.0, 2.0 * inradius)));
        assert!(Shape::Triangle.gauge(0.0, inradius) < 1.0);
    }

    #[test]
    fn an_even_fill_has_its_own_area() {
        // Points evenly spread over each unit-area shape: twice their mean squared gauge is 1
        for shape in [
            Shape::Circle,
            Shape::Square,
            Shape::Triangle,
            Shape::default(),
        ] {
            let (mut sum, mut count) = (0.0_f64, 0_u32);
            for i in 0..600 {
                for j in 0..600 {
                    let x = -1.5 + 3.0 * (f64::from(i) + 0.5) / 600.0;
                    let y = -1.5 + 3.0 * (f64::from(j) + 0.5) / 600.0;
                    let g = shape.gauge(x, y);
                    if g <= 1.0 {
                        sum += g * g;
                        count += 1;
                    }
                }
            }
            let area = 2.0 * sum / f64::from(count);
            assert!((area - 1.0).abs() < 0.02, "{shape:?}: {area}");
        }
    }
}
