//! Where `stress` draws the components of a graph: its descent pairs no nodes of two components, so nothing else
//! holds them near each other.

use std::f64::consts::TAU;

use kosmeo_core::geometry::Point;
use kosmeo_core::math;

/// Moves the components of `p` around the first one, in rings as near as their circles allow and `gap` apart, the
/// widest first. One after another in a row, many small ones would take a fit's whole width.
pub fn around(p: &mut [Point], parts: &[Vec<usize>], gap: f64) {
    let Some((main, rest)) = parts.split_first() else {
        return;
    };
    // A graph in one piece keeps its positions to the bit
    if rest.is_empty() {
        return;
    }
    let mut inner = centre(p, main);
    let radius: Vec<f64> = rest.iter().map(|part| centre(p, part)).collect();
    let mut order: Vec<usize> = (0..rest.len()).collect();
    // Stable, so equal ones keep their order
    kosmeo_core::sort::nodes(&mut order, &mut |a, b| radius[b].total_cmp(&radius[a]));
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
            let to = [ring * math::cos(middle), ring * math::sin(middle)];
            for &v in &rest[part] {
                p[v] = [p[v][0] + to[0], p[v][1] + to[1]];
            }
            at += angle(part) + spare;
        }
        inner = ring + widest;
        waiting = outside;
    }
}

/// Moves `part` so the middle of its box is the origin, and returns the radius of its circle there.
fn centre(p: &mut [Point], part: &[usize]) -> f64 {
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for &v in part {
        for axis in 0..2 {
            low[axis] = low[axis].min(p[v][axis]);
            high[axis] = high[axis].max(p[v][axis]);
        }
    }
    let middle = [0, 1].map(|axis| f64::midpoint(low[axis], high[axis]));
    part.iter().fold(0.0, |radius: f64, &v| {
        p[v] = [p[v][0] - middle[0], p[v][1] - middle[1]];
        radius.max(math::hypot(p[v][0], p[v][1]))
    })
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
}
