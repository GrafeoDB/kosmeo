//! One step of stochastic gradient descent on a pair of nodes: towards a target distance.

use crate::isqrt;

/// The change that brings `a` towards `target` from `b` by the share `mu_q16` (at most 1 in Q16) of what they are off:
/// added to `a` and taken off `b` with half the share, or added to `a` alone. It is odd (swapping the two flips it), so
/// a pair moved at both ends keeps its centre. Two nodes on one spot part along a direction `seed` gives.
///
/// For positions within [`POS_MAX`](crate::POS_MAX) and a `target` up to it.
#[inline]
pub fn part<const D: usize>(
    a: [i32; D],
    b: [i32; D],
    target: u32,
    mu_q16: u32,
    seed: u32,
) -> [i32; D] {
    let mut along: [i64; D] = std::array::from_fn(|k| i64::from(a[k]) - i64::from(b[k]));
    let mut apart = length(along);
    let by = i64::from(target) - i64::from(apart);
    if apart == 0 {
        let turn = seed.wrapping_mul(0x9E37_79B9);
        // A byte of the hash per axis, odd so it is never 0
        along = std::array::from_fn(|k| i64::from((turn >> (8 * k)) & 0xFF) * 2 - 255);
        apart = length(along);
    }
    // In Q30: `by` is below 2^30 and the share at most 2^16, so the product is below 2^60, and stays there times an
    // axis, which is at most the length
    let share = ((by.unsigned_abs() * u64::from(mu_q16)) << 14) / u64::from(apart);
    along.map(|x| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_possible_wrap,
            reason = "at most what the pair is off, below 2^30"
        )]
        let size = ((x.unsigned_abs() * share) >> 30) as i32;
        if (x < 0) == (by < 0) { size } else { -size }
    })
}

#[inline]
fn length<const D: usize>(along: [i64; D]) -> u32 {
    isqrt(along.iter().map(|x| x.unsigned_abs().pow(2)).sum())
}

#[cfg(test)]
mod tests {
    use kosmeo_core::rng::Rng;

    use super::*;
    use crate::POS_MAX;

    fn minus<const D: usize>(a: [i32; D], b: [i32; D]) -> [i32; D] {
        std::array::from_fn(|k| a[k] - b[k])
    }

    fn apart<const D: usize>(d: [i32; D]) -> u32 {
        length(d.map(i64::from))
    }

    /// From 0 up to `below`, exclusive.
    fn pick(rng: &mut Rng, below: i32) -> i32 {
        i32::try_from(rng.below(below.unsigned_abs() as usize)).expect("below an i32")
    }

    #[test]
    fn a_pair_meets_its_target_at_full_step() {
        let (a, b) = ([100, 900], [700, 100]);
        let change = part(a, b, 400, 32_768, 1);
        let (a, b) = ([a[0] + change[0], a[1] + change[1]], minus(b, change));
        assert!(apart(minus(a, b)).abs_diff(400) <= 2, "{a:?} {b:?}");
    }

    fn checks<const D: usize>() {
        let mut rng = Rng::new(7);
        for i in 0..10_000 {
            // From a few units apart to the whole range
            let reach = 1 << (2 + i % 27);
            let mut spot = || std::array::from_fn::<_, D, _>(|_| pick(&mut rng, 2 * reach) - reach);
            let (a, b) = (spot(), spot());
            if a == b {
                continue;
            }
            let target = 1 + pick(&mut rng, reach).unsigned_abs();
            let mu = 1 + pick(&mut rng, 65_536).unsigned_abs();
            let change = part(a, b, target, mu, 3);
            // Odd, so a pair's centre never drifts
            assert_eq!(part(b, a, target, mu, 3), change.map(|x| -x));
            // As in f64, to the whole units the length is cut to
            let along = minus(a, b).map(f64::from);
            let apart = along.iter().map(|x| x * x).sum::<f64>().sqrt();
            let by = (f64::from(target) - apart) / apart * f64::from(mu) / 65_536.0;
            for k in 0..D {
                let want = along[k] * by;
                let slack = 2.0 + want.abs() * (1.0 / 4_096.0 + 2.0 / apart);
                assert!(
                    (f64::from(change[k]) - want).abs() <= slack,
                    "{a:?} {b:?} {target} {mu}: {change:?}, axis {k} wants {want}"
                );
            }
        }
        // The corners of the range, the least and the greatest target
        for target in [1, POS_MAX.unsigned_abs()] {
            let change = part([POS_MAX; D], [-POS_MAX; D], target, 65_536, 0);
            let root = (D as f64).sqrt();
            let want = f64::from(target) / root - 2.0 * f64::from(POS_MAX);
            assert!((f64::from(change[0]) - want).abs() <= 2.0 + want.abs() / 4_096.0);
        }
    }

    #[test]
    fn the_step_is_odd_and_as_in_f64() {
        checks::<2>();
        checks::<3>();
    }

    #[test]
    fn one_spot_parts_by_the_seed() {
        let at = |seed| part([5, 5, 5], [5, 5, 5], 1_000, 65_536, seed);
        assert_eq!(at(1), at(1));
        assert!((0..1_000).all(|seed| apart(at(seed)).abs_diff(1_000) <= 30));
        let mut ways: Vec<_> = (0..1_000).map(at).collect();
        ways.sort_unstable();
        ways.dedup();
        assert!(ways.len() > 900, "{} directions", ways.len());
    }
}
