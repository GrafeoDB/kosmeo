//! Geometry on the sphere the 3D forms share: a spiral of nearly even points (Saff and Kuijlaars), the closest two of
//! a set of points, and an equal-area treemap of directions. Directions are unit vectors with y up: height is y, and
//! azimuth turns from +x towards +z.

use crate::math;
use crate::measure3::Point3;

/// The unit direction at `azimuth` (radians from +x towards +z) and `height` (y, from -1 to 1).
pub fn direction(azimuth: f64, height: f64) -> Point3 {
    let across = ((1.0 - height) * (1.0 + height)).max(0.0).sqrt();
    [
        across * math::cos(azimuth),
        height,
        across * math::sin(azimuth),
    ]
}

/// `n` nearly evenly spread unit directions along a spiral (Saff and Kuijlaars), from the top (+y) down to height
/// `low`: -1 for the whole sphere, 0 for the upper hemisphere. Point i sits at height 1 - (1 - low)(2i + 1) / 2n, its
/// azimuth stepped from the last by 3.6 / sqrt(m (1 - h²)), with m the points the whole sphere would hold at this
/// density. Points next in the order stay next on the curve, and turns sit about one spacing apart.
pub fn spiral(n: usize, low: f64) -> Vec<Point3> {
    #[allow(clippy::cast_precision_loss, reason = "a point count")]
    let count = n as f64;
    let whole = 2.0 * count / (1.0 - low).max(f64::MIN_POSITIVE);
    let mut azimuth = 0.0;
    (0..n)
        .map(|i| {
            #[allow(clippy::cast_precision_loss, reason = "a point index")]
            let at = i as f64;
            let height = 1.0 - (1.0 - low) * (2.0 * at + 1.0) / (2.0 * count);
            if i > 0 {
                azimuth += 3.6 / (whole * (1.0 - height) * (1.0 + height)).sqrt();
            }
            direction(azimuth, height)
        })
        .collect()
}

fn distance(a: &Point3, b: &Point3) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// The least distance between two of `points`, which lie on a sphere around the origin (infinity for fewer than two).
/// Over a grid of cubes 4 rho / sqrt(n) on a side, with rho the farthest point's distance from the origin: n points on
/// a sphere of radius rho have two at most that close (n disjoint caps of area pi (d / 2)² fit in 4 pi rho²), so
/// the closest two always lie in neighbouring cubes.
///
/// # Panics
///
/// If there are more than `u32::MAX` points.
pub fn closest(points: &[Point3]) -> f64 {
    let n = points.len();
    if n < 2 {
        return f64::INFINITY;
    }
    let rho = points
        .iter()
        .map(|q| distance(q, &[0.0; 3]))
        .fold(0.0, f64::max);
    #[allow(clippy::cast_precision_loss, reason = "a point count")]
    let cell = 4.0 * rho / (n as f64).sqrt();
    if cell <= 0.0 {
        return 0.0;
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a cube index of a bounded point set; NaN maps to 0"
    )]
    let key = |q: &Point3| q.map(|x| (x / cell).floor() as i64);
    let keys: Vec<[i64; 3]> = points.iter().map(key).collect();
    let mut order: Vec<u32> = (0..u32::try_from(n).expect("point counts fit in u32")).collect();
    order.sort_unstable_by_key(|&v| (keys[v as usize], v));
    let mut best = f64::INFINITY;
    for a in 0..n {
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let target = [keys[a][0] + dx, keys[a][1] + dy, keys[a][2] + dz];
                    let start = order.partition_point(|&v| keys[v as usize] < target);
                    for &b in order[start..]
                        .iter()
                        .take_while(|&&v| keys[v as usize] == target)
                    {
                        let b = b as usize;
                        if b > a {
                            best = best.min(distance(&points[a], &points[b]));
                        }
                    }
                }
            }
        }
    }
    best
}

/// A cell of the equal-area treemap: a box in Lambert's cylindrical equal-area map (azimuth by height), whose area in
/// the map is its solid angle on the unit sphere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    /// Its azimuths, `[from, to]`, within 0 to 2 pi.
    pub azimuth: [f64; 2],
    /// Its heights, `[from, to]`, within -1 to 1.
    pub height: [f64; 2],
}

impl Cell {
    /// The whole sphere.
    pub const WHOLE: Self = Self {
        azimuth: [0.0, std::f64::consts::TAU],
        height: [-1.0, 1.0],
    };

    /// Its solid angle.
    pub fn area(&self) -> f64 {
        (self.azimuth[1] - self.azimuth[0]) * (self.height[1] - self.height[0])
    }

    /// The direction of its centre in the map.
    pub fn centre(&self) -> Point3 {
        direction(
            f64::midpoint(self.azimuth[0], self.azimuth[1]),
            f64::midpoint(self.height[0], self.height[1]),
        )
    }

    /// Its two sides as arcs on the unit sphere, `[around, up]`: the azimuth side at the centre's height and the
    /// height side along a meridian. Times a shell's radius, the cell's extent both ways on that shell.
    pub fn sides(&self) -> [f64; 2] {
        let middle = f64::midpoint(self.height[0], self.height[1]);
        let around =
            ((1.0 - middle) * (1.0 + middle)).max(0.0).sqrt() * (self.azimuth[1] - self.azimuth[0]);
        let up = math::asin(self.height[1].clamp(-1.0, 1.0))
            - math::asin(self.height[0].clamp(-1.0, 1.0));
        [around, up]
    }

    /// The shorter of its [`sides`](Self::sides).
    pub fn across(&self) -> f64 {
        let [around, up] = self.sides();
        around.min(up)
    }

    /// Whether the unit direction `towards` lies in the cell, `tolerance` wide on every side (in azimuth and height).
    pub fn contains(&self, towards: Point3, tolerance: f64) -> bool {
        let mut azimuth = math::atan2(towards[2], towards[0]);
        if azimuth < 0.0 {
            azimuth += std::f64::consts::TAU;
        }
        // A cell that starts at 0 holds the azimuths just below 2 pi too, and one that ends at 2 pi just above 0
        let near = |a: f64| a >= self.azimuth[0] - tolerance && a <= self.azimuth[1] + tolerance;
        let height = towards[1];
        // At a pole the azimuth means nothing: every cell that reaches its height holds it
        let pole = towards[0] == 0.0 && towards[2] == 0.0;
        (pole
            || near(azimuth)
            || near(azimuth - std::f64::consts::TAU)
            || near(azimuth + std::f64::consts::TAU))
            && height >= self.height[0] - tolerance
            && height <= self.height[1] + tolerance
    }

    /// The cell split among children in order, each's area in proportion to its weight: the children are cut in two
    /// groups of near equal weight across the cell's longer side (as arcs, see [`sides`](Self::sides)), and each group
    /// again, so cells stay near square. Weights that sum to 0 count as equal.
    pub fn split(&self, weights: &[f64]) -> Vec<Self> {
        let mut out = vec![*self; weights.len()];
        let total: f64 = weights.iter().sum();
        if total > 0.0 {
            fill(*self, weights, &mut out);
        } else {
            fill(*self, &vec![1.0; weights.len()], &mut out);
        }
        out
    }

    /// The cell cut across its longer side at `share` of its area: the part before, the part after.
    fn cut(&self, share: f64) -> (Self, Self) {
        let [around, up] = self.sides();
        let (mut first, mut second) = (*self, *self);
        if around >= up {
            let at = self.azimuth[0] + share * (self.azimuth[1] - self.azimuth[0]);
            first.azimuth[1] = at;
            second.azimuth[0] = at;
        } else {
            let at = self.height[0] + share * (self.height[1] - self.height[0]);
            first.height[1] = at;
            second.height[0] = at;
        }
        (first, second)
    }
}

/// [`Cell::split`] of `cell` into `out`, one cell per weight.
fn fill(cell: Cell, weights: &[f64], out: &mut [Cell]) {
    if weights.len() < 2 {
        if let Some(first) = out.first_mut() {
            *first = cell;
        }
        return;
    }
    let total: f64 = weights.iter().sum();
    // The cut nearest half the weight, with a child on each side
    let (mut at, mut before, mut best) = (1, 0.0, f64::INFINITY);
    let mut sum = 0.0;
    for (k, w) in weights[..weights.len() - 1].iter().enumerate() {
        sum += w;
        let miss = (sum - total / 2.0).abs();
        if miss < best {
            (at, before, best) = (k + 1, sum, miss);
        }
    }
    let share = if total > 0.0 { before / total } else { 0.5 };
    let (first, second) = cell.cut(share);
    let (low, high) = out.split_at_mut(at);
    fill(first, &weights[..at], low);
    fill(second, &weights[at..], high);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norm(q: &Point3) -> f64 {
        distance(q, &[0.0; 3])
    }

    #[test]
    fn the_spiral_runs_top_down_on_the_unit_sphere() {
        let p = spiral(319, -1.0);
        assert!(p.iter().all(|q| (norm(q) - 1.0).abs() < 1e-12));
        assert!(p.windows(2).all(|w| w[1][1] < w[0][1]));
        assert!(p[0][1] > 0.99 && p[318][1] < -0.99);
        // The upper hemisphere only
        let half = spiral(88, 0.0);
        assert!(
            half.iter()
                .all(|q| q[1] > 0.0 && (norm(q) - 1.0).abs() < 1e-12)
        );
        assert_eq!(spiral(19, -1.0), spiral(19, -1.0));
    }

    #[test]
    fn the_closest_pair_matches_every_pair() {
        for n in [2, 3, 19, 88, 319] {
            let p: Vec<Point3> = spiral(n, -1.0)
                .into_iter()
                .map(|q| q.map(|x| x * 19.88))
                .collect();
            let mut brute = f64::INFINITY;
            for a in 0..n {
                for b in a + 1..n {
                    brute = brute.min(distance(&p[a], &p[b]));
                }
            }
            assert_eq!(closest(&p), brute, "{n}");
        }
        assert_eq!(closest(&[[1.0, 0.0, 0.0]]), f64::INFINITY);
        // A spiral's points keep about the even spacing, sqrt(4 pi / n), apart
        let gap = closest(&spiral(1988, -1.0));
        assert!(
            gap > 0.5 * (4.0 * std::f64::consts::PI / 1988.0).sqrt(),
            "{gap}"
        );
    }

    #[test]
    fn a_split_shares_the_area_by_weight_inside_the_cell() {
        let weights = [3.0, 19.0, 88.0, 1.0, 1.0, 19.88];
        let total: f64 = weights.iter().sum();
        let cells = Cell::WHOLE.split(&weights);
        let whole = Cell::WHOLE.area();
        assert!((whole - 4.0 * std::f64::consts::PI).abs() < 1e-12);
        let mut sum = 0.0;
        for (cell, w) in cells.iter().zip(weights) {
            assert!((cell.area() / whole - w / total).abs() < 1e-12, "{cell:?}");
            assert!(Cell::WHOLE.contains(cell.centre(), 1e-12));
            assert!(cell.contains(cell.centre(), 1e-12));
            sum += cell.area();
        }
        assert!((sum - whole).abs() < 1e-9);
        // Nested: a child's cells inside it
        let inner = cells[2].split(&[1.0, 3.0, 19.0]);
        for cell in &inner {
            assert!(cells[2].contains(cell.centre(), 1e-12));
            assert!(cell.across() > 0.0);
        }
        // No two cells share a centre
        for a in 0..cells.len() {
            for b in a + 1..cells.len() {
                assert!(!cells[b].contains(cells[a].centre(), 0.0) || cells[a] == cells[b]);
            }
        }
        // Weights that sum to 0 count as equal
        let even = Cell::WHOLE.split(&[0.0, 0.0]);
        assert!((even[0].area() - even[1].area()).abs() < 1e-12);
        assert_eq!(Cell::WHOLE.split(&[]), Vec::new());
    }

    #[test]
    fn a_direction_has_its_height_as_y() {
        let q = direction(std::f64::consts::FRAC_PI_2, 0.5);
        assert!((norm(&q) - 1.0).abs() < 1e-12);
        assert!((q[1] - 0.5).abs() < 1e-15 && q[0].abs() < 1e-12 && q[2] > 0.0);
    }
}
