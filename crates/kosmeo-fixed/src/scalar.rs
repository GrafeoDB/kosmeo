//! The scalar primitives.

/// One layout unit in Q8.
pub const Q8: i32 = 256;
/// One in Q16.
pub const Q16: i64 = 65_536;
/// The largest position magnitude in Q8: 2^28, about a million layout units. Two positions differ by less than 2^29.
pub const POS_MAX: i32 = 1 << 28;

/// `x` layout units in Q8: `x * 256` rounded half away from zero, clamped to plus or minus [`POS_MAX`]; NaN gives 0.
/// The only way f64 enters the integer core.
#[inline]
pub fn quantise(x: f64) -> i32 {
    let x = (x * f64::from(Q8)).clamp(-f64::from(POS_MAX), f64::from(POS_MAX));
    // `x.round()`, which is a call on WASM, in two steps that are one instruction each there
    let whole = x.trunc();
    let whole = whole + (2.0 * (x - whole)).trunc();
    // shortcut: NaN quantises to 0, which the casts give; a caller that can produce NaN checks before
    #[allow(
        clippy::cast_possible_truncation,
        reason = "clamped to the i32 range first"
    )]
    let q = whole as i32;
    q
}

/// A Q8 position in layout units, exactly.
pub fn to_f64(q: i32) -> f64 {
    f64::from(q) / f64::from(Q8)
}

/// The floor of the square root of `x`, exactly: the hardware's f64 root, corrected in integers where it can be off, so
/// it gives the bytes a bit-by-bit root gives (the GPU's, which has no f64).
#[inline]
pub fn isqrt(x: u64) -> u32 {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "each value fits where it is cast"
    )]
    if x < 1 << 52 {
        // `x` is exact in f64 and its root is below 2^26, so the rounded root never reaches the next whole number
        (x as i64 as f64).sqrt() as i32 as u32
    } else {
        isqrt_wide(x)
    }
}

/// [`isqrt`] from 2^52 up. Never inlined: its loops would be unrolled into every caller in the WASM module.
#[inline(never)]
fn isqrt_wide(x: u64) -> u32 {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "each value fits where it is cast"
    )]
    if x < 1 << 62 {
        // The root is below 2^31 and off by at most the rounding up to the next whole number: the root of a rounded
        // square is its whole root
        let root = (x as i64 as f64).sqrt() as i64 as u64;
        (root - u64::from(root * root > x)) as u32
    } else {
        let mut root = ((x as f64).sqrt() as u64).min(u64::from(u32::MAX));
        while root * root > x {
            root -= 1;
        }
        while root < u64::from(u32::MAX) && (root + 1) * (root + 1) <= x {
            root += 1;
        }
        root as u32
    }
}

/// The floor of `x`, for `|x| < 2^51`: rounded to a whole number by adding and taking off 1.5 * 2^52, then corrected.
/// `f64::floor` is one instruction on WASM and ARM, but a call per lane on x86-64's baseline, hence the sum there.
#[inline]
pub fn floor(x: f64) -> f64 {
    if cfg!(not(target_arch = "x86_64")) {
        return x.floor();
    }
    const WHOLE: f64 = 6_755_399_441_055_744.0;
    let near = (x + WHOLE) - WHOLE;
    if near > x { near - 1.0 } else { near }
}

/// `f64::trunc` for values below 2^51 either way, inline on x86-64 as [`floor`] is.
#[inline]
pub fn trunc(x: f64) -> f64 {
    if cfg!(not(target_arch = "x86_64")) {
        return x.trunc();
    }
    floor(x.abs()).copysign(x)
}

/// `d` shifted right by the least `s` that leaves every component with at most `bits` bits of magnitude (sign kept,
/// magnitude truncated): a mantissa and an exponent, so products of mantissas stay within 32 bits. `bits` is at most 31.
pub fn norm_shift<const D: usize>(d: [i32; D], bits: u32) -> ([i32; D], u32) {
    let m = d.iter().fold(0, |most: u32, c| most.max(c.unsigned_abs()));
    let s = m.bit_width().saturating_sub(bits);
    let shift = |c: i32| {
        #[allow(
            clippy::cast_possible_wrap,
            reason = "below 2^31 after any shift but 0, and below 2^bits then"
        )]
        let v = (c.unsigned_abs() >> s) as i32;
        if c < 0 { -v } else { v }
    };
    (d.map(shift), s)
}

/// `floor(n / d)`, for `d > 0`: the CPU reference for the GPU's reciprocal (an f32 guess with an exact integer fix-up).
///
/// # Panics
///
/// If `d` is 0.
pub fn div_floor(n: u32, d: u32) -> u32 {
    n / d
}

/// `(a * f) >> 16` (an arithmetic shift, so it rounds down), through a 32 by 32 to 64-bit product, saturated to `i32`.
pub fn mul_q16(a: i32, f: u32) -> i32 {
    let p = (i64::from(a) * i64::from(f)) >> 16;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "clamped to the i32 range first"
    )]
    let p = p.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    p
}

/// `log2(1 + i / 128)` in Q20, for `i` from 0 to 128.
const LOG2: [u32; 129] = [
    0, 11773, 23454, 35047, 46551, 57968, 69300, 80547, 91711, 102794, 113796, 124719, 135563,
    146330, 157021, 167637, 178179, 188648, 199045, 209372, 219628, 229815, 239934, 249985, 259971,
    269891, 279746, 289537, 299266, 308932, 318537, 328082, 337566, 346991, 356359, 365668, 374920,
    384117, 393257, 402343, 411375, 420353, 429278, 438150, 446971, 455741, 464460, 473129, 481749,
    490320, 498843, 507318, 515745, 524126, 532461, 540750, 548995, 557194, 565349, 573460, 581529,
    589554, 597537, 605478, 613378, 621236, 629054, 636832, 644570, 652269, 659928, 667549, 675132,
    682677, 690185, 697655, 705089, 712487, 719848, 727174, 734464, 741720, 748941, 756127, 763280,
    770399, 777484, 784537, 791557, 798544, 805500, 812423, 819315, 826176, 833005, 839804, 846573,
    853311, 860020, 866699, 873348, 879969, 886561, 893124, 899658, 906165, 912644, 919095, 925518,
    931915, 938284, 944627, 950944, 957234, 963498, 969736, 975949, 982136, 988298, 994435,
    1000547, 1006635, 1012698, 1018737, 1024752, 1030743, 1036711, 1042655, 1048576,
];
/// `ln 2` in Q32.
const LN2: u64 = 2977044472;

/// `ln(1 + x / 2^16)` in Q16, for `x` in Q16: the leading bit of `1 + x` gives the whole part of its `log2`, the next 7
/// bits pick a [`LOG2`] entry and the 16 after them interpolate linearly (in Q20); times `ln 2`. Within 2 units of Q16.
pub fn ln_1p_q16(x: u64) -> u32 {
    let y = x.saturating_add(1 << 16);
    let top = y.ilog2();
    // The bits below the leading one, left-aligned in 64 bits
    let fraction = (y << (63 - top)) << 1;
    let i = (fraction >> 57) as usize;
    let r = (fraction >> 41) & 0xFFFF;
    let (low, high) = (u64::from(LOG2[i]), u64::from(LOG2[i + 1]));
    // log2(1 + x) in Q20, below 48 * 2^20; times ln 2 in Q32 stays below 2^58
    let log2 = (u64::from(top) - 16) * (1 << 20) + low + (((high - low) * r + (1 << 15)) >> 16);
    #[allow(clippy::cast_possible_truncation, reason = "the result is below 2^22")]
    let ln = ((log2 * LN2 + (1 << 35)) >> 36) as u32;
    ln
}

#[cfg(test)]
mod tests {
    use kosmeo_core::math;
    use kosmeo_core::rng::Rng;

    use super::*;

    #[test]
    fn isqrt_is_the_floor_square_root() {
        let check = |x: u64| {
            let r = u128::from(isqrt(x));
            assert!(
                r * r <= u128::from(x) && u128::from(x) < (r + 1) * (r + 1),
                "{x}"
            );
        };
        (0..1_u64 << 20).for_each(check);
        let mut rng = Rng::new(7);
        for _ in 0..10_000 {
            check(rng.next_u64());
            // Where an f64 root rounds over the edge: a square, and one under it
            let k = rng.next_u64() >> 32;
            check(k * k);
            check((k * k).saturating_sub(1));
            let k = k >> 1;
            check(k * k);
            check((k * k).saturating_sub(1));
        }
        // Either side of where the f64 root stops being exact, and of where its one correction does
        for k in [1_u64 << 26, 1 << 31] {
            (k * k - 1..=k * k + 1).for_each(check);
        }
        check(u64::MAX);
    }

    #[test]
    fn quantise_rounds_and_clamps() {
        assert_eq!(quantise(0.5 / 256.0), 1);
        assert_eq!(quantise(-0.5 / 256.0), -1);
        assert_eq!(quantise(1e7), POS_MAX);
        assert_eq!(quantise(-1e7), -POS_MAX);
        assert_eq!(quantise(f64::INFINITY), POS_MAX);
        assert_eq!(quantise(f64::NAN), 0);
        let mut rng = Rng::new(13);
        for _ in 0..10_000 {
            let x = (rng.next_f64() - 0.5) * f64::from(1_u32 << rng.below(22));
            assert_eq!(f64::from(quantise(x)), (x * 256.0).round(), "{x}");
        }
        // The largest value under a half
        assert_eq!(quantise(0.499_999_999_999_999_94 / 256.0), 0);
        for k in [-1000_i32, -1, 0, 1, 255, 77_777] {
            let x = f64::from(k) / 256.0;
            assert_eq!(to_f64(quantise(x)), x);
        }
    }

    #[test]
    #[allow(clippy::cast_possible_truncation, reason = "random bits")]
    fn norm_shift_keeps_the_bits_asked() {
        let mut rng = Rng::new(3);
        for _ in 0..10_000 {
            let d = [
                rng.next_u64() as i32 >> (rng.below(31)),
                rng.next_u64() as i32 >> (rng.below(31)),
            ];
            for bits in [8, 12, 15] {
                let (v, s) = norm_shift(d, bits);
                assert!(
                    v.iter().all(|c| c.unsigned_abs() < 1 << bits),
                    "{d:?} {bits}"
                );
                // Minimal: one shift less would not fit
                if s > 0 {
                    let m = d[0].unsigned_abs().max(d[1].unsigned_abs());
                    assert!(m >> (s - 1) >= 1 << bits, "{d:?} {bits}");
                }
            }
        }
        assert_eq!(norm_shift([i32::MIN, 0], 8).0[0], -128);
    }

    #[test]
    fn ln_1p_is_within_two_units_q16() {
        let check = |x: u64| {
            let want = math::ln_1p(x as f64 / 65_536.0) * 65_536.0;
            let got = f64::from(ln_1p_q16(x));
            assert!((got - want).abs() <= 2.0, "{x}: {got} against {want}");
        };
        (0..1_u64 << 18).step_by(7).for_each(check);
        let mut rng = Rng::new(11);
        for _ in 0..10_000 {
            check(rng.next_u64() >> rng.below(64));
        }
    }

    #[test]
    fn mul_q16_saturates() {
        assert_eq!(mul_q16(i32::MAX, u32::MAX), i32::MAX);
        assert_eq!(mul_q16(i32::MIN, u32::MAX), i32::MIN);
        assert_eq!(mul_q16(256, 65_536), 256);
        assert_eq!(mul_q16(-3, 1 << 15), -2);
    }

    #[test]
    fn floor_and_trunc_are_the_standard_library_s() {
        let mut rng = Rng::new(5);
        for bits in 0..51 {
            let most = math::powi(2.0, bits);
            for x in [most, most - 0.5, (rng.next_f64() - 0.5) * most] {
                for x in [x, -x] {
                    assert_eq!(floor(x).to_bits(), x.floor().to_bits(), "{x}");
                    assert_eq!(trunc(x).to_bits(), x.trunc().to_bits(), "{x}");
                }
            }
        }
    }

    #[test]
    fn div_floor_is_the_floor() {
        assert_eq!(div_floor(7, 2), 3);
        assert_eq!(div_floor(u32::MAX, 1), u32::MAX);
    }
}
