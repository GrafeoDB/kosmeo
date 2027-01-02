//! Where `stress` draws the components of a graph: its descent pairs no nodes of two components, so nothing else
//! holds them near each other.

use std::f64::consts::TAU;

use kosmeo_core::geometry::Point;
use kosmeo_core::math;
use kosmeo_core::measure3::Point3;
use kosmeo_core::sphere;

/// The closest two of n points of [`sphere::spiral`] on a whole unit sphere are this over sqrt(n) apart or more.
const SPIRAL_SPACING: f64 = 2.7;

/// Moves the components of `p` around the first one, in rings as near as their circles allow and `gap` apart, the
/// widest first. One after another in a row, many small ones would take a fit's whole width.
pub fn around(p: &mut [Point], parts: &[Vec<usize>], gap: f64) {
    let Some(Gathered {
        mut inner,
        radius,
        order,
    }) = gather(p, parts)
    else {
        return;
    };
    let mut waiting = &order[..];
    while let Some(&first) = waiting.first() {
        let widest = radius[first];
        let ring = inner + gap + widest;
        // The angle a part takes, with half the gap on either side
        let angle = |part: usize| 2.0 * math::asin((radius[part] + gap / 2.0) / ring);
        let mut taken = angle(first);
        let mut count = 1;
        while let Some(&part) = waiting.get(count)
            && taken + angle(part) <= TAU
        {
            taken += angle(part);
            count += 1;
        }
        let (here, outside) = waiting.split_at(count);
        let spare = (TAU - taken) / count as f64;
        let mut at = -angle(first) / 2.0;
        for &part in here {
            let middle = at + angle(part) / 2.0;
            shift(
                p,
                &parts[part],
                [ring * math::cos(middle), ring * math::sin(middle)],
            );
            at += angle(part) + spare;
        }
        inner = ring + widest;
        waiting = outside;
    }
}

/// As [`around`] in space: in shells around the first component, each filled along a spiral from its top.
pub fn around_in_space(p: &mut [Point3], parts: &[Vec<usize>], gap: f64) {
    let Some(Gathered {
        mut inner,
        radius,
        order,
    }) = gather(p, parts)
    else {
        return;
    };
    let mut waiting = &order[..];
    while let Some(&first) = waiting.first() {
        let widest = radius[first];
        let shell = inner + gap + widest;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a positive count, and a large one saturates"
        )]
        let room = math::powi(SPIRAL_SPACING * shell / (2.0 * widest + gap), 2) as usize;
        let (here, outside) = waiting.split_at(room.clamp(1, waiting.len()));
        for (&part, towards) in here.iter().zip(sphere::spiral(here.len(), -1.0)) {
            shift(p, &parts[part], towards.map(|x| x * shell));
        }
        inner = shell + widest;
        waiting = outside;
    }
}

/// The components of a graph, each centred on the origin.
struct Gathered {
    /// The first one's radius.
    inner: f64,
    /// The radius of each.
    radius: Vec<f64>,
    /// The others, the widest first.
    order: Vec<usize>,
}

/// Centres each of `parts` on the origin. None for a graph in one piece, which keeps its positions to the bit.
fn gather<const D: usize>(p: &mut [[f64; D]], parts: &[Vec<usize>]) -> Option<Gathered> {
    if parts.len() < 2 {
        return None;
    }
    let radius: Vec<f64> = parts.iter().map(|part| centre(p, part)).collect();
    let mut order: Vec<usize> = (1..parts.len()).collect();
    // Stable, so equal ones keep their order
    kosmeo_core::sort::nodes(&mut order, &mut |a, b| radius[b].total_cmp(&radius[a]));
    Some(Gathered {
        inner: radius[0],
        radius,
        order,
    })
}

fn shift<const D: usize>(p: &mut [[f64; D]], part: &[usize], by: [f64; D]) {
    for &v in part {
        p[v] = std::array::from_fn(|axis| p[v][axis] + by[axis]);
    }
}

/// Moves `part` so the middle of its box is the origin, and returns the radius of its circle or ball there.
fn centre<const D: usize>(p: &mut [[f64; D]], part: &[usize]) -> f64 {
    let (mut low, mut high) = ([f64::INFINITY; D], [f64::NEG_INFINITY; D]);
    for &v in part {
        for axis in 0..D {
            low[axis] = low[axis].min(p[v][axis]);
            high[axis] = high[axis].max(p[v][axis]);
        }
    }
    let back = std::array::from_fn(|axis| -f64::midpoint(low[axis], high[axis]));
    shift(p, part, back);
    part.iter()
        .map(|&v| p[v].iter().map(|x| x * x).sum::<f64>().sqrt())
        .fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_graph_in_one_piece_stays_where_it_is() {
        let start = vec![[0.1, 0.2], [3.7, 1.3]];
        let mut p = start.clone();

        around(&mut p, &[vec![0, 1]], 1.0);

        assert_eq!(p, start);
    }

    #[test]
    fn no_two_parts_come_nearer_than_the_gap() {
        // A main part of radius 5, then pairs of several widths and lone nodes, all on one spot
        let mut p = vec![[-5.0, 0.0], [5.0, 0.0]];
        let mut parts = vec![vec![0, 1]];
        for half in [0.0, 2.0, 0.5, 1.0].into_iter().cycle().take(40) {
            let first = p.len();
            p.extend([[-half, 0.0], [half, 0.0]]);
            parts.push(vec![first, first + 1]);
        }

        around(&mut p, &parts, 1.0);

        for (i, a) in parts.iter().enumerate() {
            for b in &parts[i + 1..] {
                for (&v, &u) in a.iter().flat_map(|v| b.iter().map(move |u| (v, u))) {
                    let apart = math::hypot(p[v][0] - p[u][0], p[v][1] - p[u][1]);
                    assert!(apart >= 1.0 - 1e-9, "{v} and {u} are {apart} apart");
                }
            }
        }
    }

    #[test]
    fn no_two_parts_come_nearer_than_the_gap_in_space() {
        // As in the plane, with enough lone nodes for several shells
        let mut p = vec![[-2.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        let mut parts = vec![vec![0, 1]];
        let pairs = [2.0, 0.5, 1.0].into_iter().cycle().take(40);
        for half in pairs.chain(std::iter::repeat_n(0.0, 400)) {
            let first = p.len();
            p.extend([[0.0, -half, 0.0], [0.0, half, 0.0]]);
            parts.push(vec![first, first + 1]);
        }

        around_in_space(&mut p, &parts, 1.0);

        for (i, a) in parts.iter().enumerate() {
            for b in &parts[i + 1..] {
                for (&v, &u) in a.iter().flat_map(|v| b.iter().map(move |u| (v, u))) {
                    let squares = (0..3).map(|axis| math::powi(p[v][axis] - p[u][axis], 2));
                    let apart = squares.sum::<f64>().sqrt();
                    assert!(apart >= 1.0 - 1e-9, "{v} and {u} are {apart} apart");
                }
            }
        }
    }
}
