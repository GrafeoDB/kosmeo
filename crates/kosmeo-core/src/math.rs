//! The math functions the engines use, written out so every platform computes the same bits (design section 11):
//! native, WASM, the plain-JS build and Python give identical layouts. Each uses only `+ - * /`, `sqrt` (correctly
//! rounded by IEEE 754 on every target) and bit operations; the algorithms are those of fdlibm, as musl carries them.
//! Accuracy is within a few units in the last place, which is all a layout needs; sameness is the point.
//!
//! The standard library's versions call the platform's libm, which may differ in the last bit between targets, so the
//! workspace's clippy configuration forbids them.

#![allow(
    clippy::many_single_char_names,
    reason = "the algorithms' own names (x, k, r, s, z, w), kept so the code reads against fdlibm"
)]

/// The golden angle in radians: turned by it each time, no two of a run of directions ever line up.
pub const GOLDEN: f64 = 2.399_963_229_728_653;

/// e^x.
pub fn exp(x: f64) -> f64 {
    const LN2_HI: f64 = 6.931_471_803_691_238e-1;
    const LN2_LO: f64 = 1.908_214_929_270_587_7e-10;
    const INV_LN2: f64 = std::f64::consts::LOG2_E;
    const P: [f64; 5] = [
        1.666_666_666_666_660_2e-1,
        -2.777_777_777_701_559_3e-3,
        6.613_756_321_437_934e-5,
        -1.653_390_220_546_525_2e-6,
        4.138_136_797_057_238_5e-8,
    ];
    if x.is_nan() {
        return x;
    }
    if x > 709.782_712_893_384 {
        return f64::INFINITY;
    }
    if x < -745.133_219_101_941_1 {
        return 0.0;
    }
    // x = k ln 2 + r, |r| <= ln 2 / 2, with ln 2 in two parts so r keeps its precision
    let (hi, lo, k) = if x.abs() > 0.5 * std::f64::consts::LN_2 {
        let k = (INV_LN2 * x + 0.5_f64.copysign(x)).trunc();
        (x - k * LN2_HI, k * LN2_LO, k)
    } else if x.abs() < 3.725_290_298_461_914e-9 {
        return 1.0 + x;
    } else {
        (x, 0.0, 0.0)
    };
    let r = hi - lo;
    let t = r * r;
    let c = r - t * (P[0] + t * (P[1] + t * (P[2] + t * (P[3] + t * P[4]))));
    if k == 0.0 {
        return 1.0 - ((r * c) / (c - 2.0) - r);
    }
    let y = 1.0 - ((lo - (r * c) / (2.0 - c)) - hi);
    #[allow(
        clippy::cast_possible_truncation,
        reason = "k is a whole number within -1075..=1024 after the range checks above"
    )]
    scale(y, k as i32)
}

/// `y * 2^k`, exactly (a multiplication by a power of two), in two steps where 2^k alone isn't a normal number.
fn scale(y: f64, k: i32) -> f64 {
    let power = |e: i32| {
        #[allow(
            clippy::cast_sign_loss,
            reason = "e + 1023 is within 1..=2046 at every call"
        )]
        let bits = ((e + 1023) as u64) << 52;
        f64::from_bits(bits)
    };
    if k > 1023 {
        y * power(1023) * power(k - 1023)
    } else if k < -1022 {
        y * power(-1022) * power(k + 1022)
    } else {
        y * power(k)
    }
}

/// The natural logarithm.
pub fn ln(x: f64) -> f64 {
    const LN2_HI: f64 = 6.931_471_803_691_238e-1;
    const LN2_LO: f64 = 1.908_214_929_270_587_7e-10;
    const LG: [f64; 7] = [
        6.666_666_666_666_735e-1,
        3.999_999_999_940_942e-1,
        2.857_142_874_366_239e-1,
        2.222_219_843_214_978_4e-1,
        1.818_357_216_161_805e-1,
        1.531_383_769_920_937_3e-1,
        1.479_819_860_511_658_6e-1,
    ];
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x.is_infinite() {
        return x;
    }
    let mut bits = x.to_bits();
    let mut k: i64 = 0;
    if bits < 0x0010_0000_0000_0000 {
        // Subnormal: scale up by 2^54 first
        k -= 54;
        bits = (x * 18_014_398_509_481_984.0).to_bits();
    }
    // x = 2^k (1 + f) with 1 + f in [sqrt(2)/2, sqrt(2)]
    let high = (bits >> 32) + 0x3ff0_0000 - 0x3fe6_a09e;
    #[allow(clippy::cast_possible_wrap, reason = "the exponent field is 11 bits")]
    let exponent = (high >> 20) as i64 - 0x3ff;
    k += exponent;
    let high = (high & 0x000f_ffff) + 0x3fe6_a09e;
    let reduced = f64::from_bits((high << 32) | (bits & 0xffff_ffff));
    let f = reduced - 1.0;
    let half_square = 0.5 * f * f;
    let s = f / (2.0 + f);
    let z = s * s;
    let w = z * z;
    let odd = w * (LG[1] + w * (LG[3] + w * LG[5]));
    let even = z * (LG[0] + w * (LG[2] + w * (LG[4] + w * LG[6])));
    let k = k as f64;
    s * (half_square + odd + even) + k * LN2_LO - half_square + f + k * LN2_HI
}

/// ln(1 + x), keeping its precision for small x.
pub fn ln_1p(x: f64) -> f64 {
    // Goldberg's correction: ln(u) x / (u - 1) with u = 1 + x makes up for the rounding of u
    let u = 1.0 + x;
    if u == 1.0 { x } else { ln(u) * x / (u - 1.0) }
}

/// x^y for real y: e^(y ln x), with the edge cases of `powf` that layouts meet (y = 0, x = 0, x = 1, and a negative x
/// with a whole y).
pub fn powf(x: f64, y: f64) -> f64 {
    if y == 0.0 || x == 1.0 {
        return 1.0;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 {
        return if y > 0.0 { 0.0 } else { f64::INFINITY };
    }
    // A whole power by repeated squaring: exact for small results, and the only way for a negative base
    if y.fract() == 0.0 && y.abs() <= 1024.0 {
        #[allow(
            clippy::cast_possible_truncation,
            reason = "a whole number within -1024..=1024"
        )]
        return powi(x, y as i32);
    }
    if x < 0.0 {
        return f64::NAN;
    }
    exp(y * ln(x))
}

/// x^n for a whole n, by repeated squaring.
#[inline]
pub fn powi(x: f64, n: i32) -> f64 {
    // The square on its own: exactly what the loop below computes for 2 (1 times x times x), without the loop
    if n == 2 {
        return x * x;
    }
    let mut base = if n < 0 { 1.0 / x } else { x };
    let mut left = n.unsigned_abs();
    let mut result = 1.0;
    while left > 0 {
        if left & 1 == 1 {
            result *= base;
        }
        base *= base;
        left >>= 1;
    }
    result
}

/// sqrt(x^2 + y^2). Layout coordinates are far from overflow, so the plain form serves.
#[inline]
pub fn hypot(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

/// x reduced by multiples of pi/2: `(n, hi, lo)` with x = n pi/2 + hi + lo, pi/2 taken in three parts (Cody and Waite),
/// accurate for |x| up to about 2^20 pi/2, which covers every angle a layout makes.
fn reduce(x: f64) -> (i64, f64, f64) {
    const INV_PIO2: f64 = std::f64::consts::FRAC_2_PI;
    const PIO2: [f64; 6] = [
        1.570_796_326_734_125_6,
        6.077_100_506_506_192e-11,
        6.077_100_506_303_966e-11,
        2.022_266_248_795_950_6e-21,
        2.022_266_248_711_166_5e-21,
        8.478_427_660_368_9e-32,
    ];
    let n = (x * INV_PIO2).round();
    let mut r = x - n * PIO2[0];
    let mut w = n * PIO2[1];
    let mut y = r - w;
    for (part, tail) in [(PIO2[2], PIO2[3]), (PIO2[4], PIO2[5])] {
        let t = r;
        w = n * part;
        r = t - w;
        w = n * tail - ((t - r) - w);
        y = r - w;
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "n is a whole number far inside i64 for layout angles"
    )]
    (n as i64, y, (r - y) - w)
}

fn kernel_sin(x: f64, y: f64) -> f64 {
    const S: [f64; 6] = [
        -1.666_666_666_666_663_2e-1,
        8.333_333_333_322_49e-3,
        -1.984_126_982_985_795e-4,
        2.755_731_370_707_006_8e-6,
        -2.505_076_025_340_686_3e-8,
        1.589_690_995_211_55e-10,
    ];
    let z = x * x;
    let w = z * z;
    let r = S[1] + z * (S[2] + z * S[3]) + z * w * (S[4] + z * S[5]);
    let v = z * x;
    x - ((z * (0.5 * y - v * r) - y) - v * S[0])
}

fn kernel_cos(x: f64, y: f64) -> f64 {
    const C: [f64; 6] = [
        4.166_666_666_666_66e-2,
        -1.388_888_888_887_411e-3,
        2.480_158_728_947_673e-5,
        -2.755_731_435_139_066_3e-7,
        2.087_572_321_298_175e-9,
        -1.135_964_755_778_819_5e-11,
    ];
    let z = x * x;
    let w = z * z;
    let r = z * (C[0] + z * (C[1] + z * C[2])) + w * w * (C[3] + z * (C[4] + z * C[5]));
    let half = 0.5 * z;
    let one = 1.0 - half;
    one + (((1.0 - one) - half) + (z * r - x * y))
}

/// The sine.
pub fn sin(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let (n, hi, lo) = reduce(x);
    match n & 3 {
        0 => kernel_sin(hi, lo),
        1 => kernel_cos(hi, lo),
        2 => -kernel_sin(hi, lo),
        _ => -kernel_cos(hi, lo),
    }
}

/// The cosine.
pub fn cos(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let (n, hi, lo) = reduce(x);
    match n & 3 {
        0 => kernel_cos(hi, lo),
        1 => -kernel_sin(hi, lo),
        2 => -kernel_cos(hi, lo),
        _ => kernel_sin(hi, lo),
    }
}

/// The arctangent, in -pi/2..=pi/2.
pub fn atan(x: f64) -> f64 {
    const HI: [f64; 4] = [
        4.636_476_090_008_061e-1,
        std::f64::consts::FRAC_PI_4,
        9.827_937_232_473_29e-1,
        std::f64::consts::FRAC_PI_2,
    ];
    const LO: [f64; 4] = [
        2.269_877_745_296_168_7e-17,
        3.061_616_997_868_383e-17,
        1.390_331_103_123_099_8e-17,
        6.123_233_995_736_766e-17,
    ];
    const T: [f64; 11] = [
        3.333_333_333_333_293e-1,
        -1.999_999_999_987_648_3e-1,
        1.428_571_427_250_346_6e-1,
        -1.111_111_040_546_235_6e-1,
        9.090_887_133_436_507e-2,
        -7.691_876_205_044_83e-2,
        6.661_073_137_387_531e-2,
        -5.833_570_133_790_573_5e-2,
        4.976_877_994_615_932_4e-2,
        -3.653_157_274_421_691_6e-2,
        1.628_582_011_536_578_2e-2,
    ];
    if x.is_nan() {
        return x;
    }
    let a = x.abs();
    if a >= 7.378_697_629_483_821e19 {
        return (HI[3] + LO[3]).copysign(x);
    }
    let (id, t) = if a < 0.4375 {
        if a < 7.450_580_596_923_828e-9 {
            return x;
        }
        (None, x)
    } else if a < 0.6875 {
        (Some(0), (2.0 * a - 1.0) / (2.0 + a))
    } else if a < 1.1875 {
        (Some(1), (a - 1.0) / (a + 1.0))
    } else if a < 2.4375 {
        (Some(2), (a - 1.5) / (1.0 + 1.5 * a))
    } else {
        (Some(3), -1.0 / a)
    };
    let z = t * t;
    let w = z * z;
    let s1 = z * (T[0] + w * (T[2] + w * (T[4] + w * (T[6] + w * (T[8] + w * T[10])))));
    let s2 = w * (T[1] + w * (T[3] + w * (T[5] + w * (T[7] + w * T[9]))));
    match id {
        None => t - t * (s1 + s2),
        Some(i) => (HI[i] - ((t * (s1 + s2) - LO[i]) - t)).copysign(x),
    }
}

/// The angle of the point (x, y), in -pi..=pi.
pub fn atan2(y: f64, x: f64) -> f64 {
    use std::f64::consts::{FRAC_PI_2, PI};
    const PI_LO: f64 = 1.224_646_799_147_353_2e-16;
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if y == 0.0 {
        return if x.is_sign_positive() {
            y
        } else {
            PI.copysign(y)
        };
    }
    if x == 0.0 || y.is_infinite() {
        return FRAC_PI_2.copysign(y);
    }
    if x.is_infinite() {
        return if x > 0.0 {
            0.0_f64.copysign(y)
        } else {
            PI.copysign(y)
        };
    }
    let z = atan((y / x).abs());
    match (x > 0.0, y > 0.0) {
        (true, true) => z,
        (true, false) => -z,
        (false, true) => PI - (z - PI_LO),
        (false, false) => (z - PI_LO) - PI,
    }
}

/// The arccosine, in 0..=pi.
pub fn acos(x: f64) -> f64 {
    if !(-1.0..=1.0).contains(&x) {
        return f64::NAN;
    }
    atan2(((1.0 - x) * (1.0 + x)).sqrt(), x)
}

/// The arcsine, in -pi/2..=pi/2.
pub fn asin(x: f64) -> f64 {
    if !(-1.0..=1.0).contains(&x) {
        return f64::NAN;
    }
    atan2(x, ((1.0 - x) * (1.0 + x)).sqrt())
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "the platform's functions are the reference the tests compare against"
)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    /// Within `ulps` units in the last place of the platform's value (or both tiny).
    fn close(ours: f64, theirs: f64, ulps: f64) -> bool {
        if ours == theirs || (ours.is_nan() && theirs.is_nan()) {
            return true;
        }
        let unit = (theirs.abs() * f64::EPSILON).max(f64::MIN_POSITIVE);
        (ours - theirs).abs() <= ulps * unit || (ours - theirs).abs() < 1e-300
    }

    fn sweep(mut f: impl FnMut(f64), low: f64, high: f64) {
        let mut rng = Rng::new(17);
        for _ in 0..20_000 {
            f(low + (high - low) * rng.next_f64());
        }
    }

    #[test]
    fn exp_and_ln_match_the_platform_within_a_few_ulps() {
        sweep(
            |x| {
                assert!(
                    close(exp(x), x.exp(), 2.0),
                    "exp({x}): {} against {}",
                    exp(x),
                    x.exp()
                );
            },
            -700.0,
            700.0,
        );
        sweep(
            |x| assert!(close(exp(x), x.exp(), 2.0), "exp({x})"),
            -2.0,
            2.0,
        );
        sweep(
            |x| {
                assert!(
                    close(ln(x), x.ln(), 2.0),
                    "ln({x}): {} against {}",
                    ln(x),
                    x.ln()
                );
            },
            1e-300,
            1e300,
        );
        sweep(|x| assert!(close(ln(x), x.ln(), 2.0), "ln({x})"), 0.5, 2.0);
        assert_eq!(exp(0.0), 1.0);
        assert_eq!(ln(1.0), 0.0);
        assert_eq!(ln(0.0), f64::NEG_INFINITY);
        assert!(ln(-1.0).is_nan());
        assert!(close(ln(5e-324), 5e-324_f64.ln(), 2.0));
        sweep(
            |x| assert!(close(ln_1p(x), x.ln_1p(), 4.0), "ln_1p({x})"),
            -0.5,
            10.0,
        );
        sweep(
            |x| assert!(close(ln_1p(x), x.ln_1p(), 4.0), "ln_1p({x})"),
            -1e-4,
            1e-4,
        );
    }

    #[test]
    fn powers_match_the_platform() {
        sweep(
            |y| assert!(close(powf(0.005, y), 0.005_f64.powf(y), 64.0), "0.005^{y}"),
            0.0,
            1.25,
        );
        sweep(
            |y| assert!(close(powf(10.0, y), 10_f64.powf(y), 64.0), "10^{y}"),
            -1.0,
            1.0,
        );
        sweep(
            |x| assert!(close(powf(x, 0.25), x.powf(0.25), 8.0), "{x}^0.25"),
            0.0,
            1e6,
        );
        assert_eq!(powf(0.0, 2.0), 0.0);
        assert_eq!(powf(-2.0, 3.0), -8.0);
        assert!(powf(-2.0, 0.5).is_nan());
        for n in -6..=6 {
            sweep(
                |x| assert!(close(powi(x, n), x.powi(n), 8.0), "{x}^{n}"),
                -10.0,
                10.0,
            );
        }
    }

    #[test]
    fn trigonometry_matches_the_platform() {
        for (low, high) in [(-4.0, 4.0), (-1e5, 1e5)] {
            sweep(
                |x| {
                    assert!(
                        close(sin(x), x.sin(), 4.0) || (sin(x) - x.sin()).abs() < 1e-15,
                        "sin({x})"
                    );
                },
                low,
                high,
            );
            sweep(
                |x| {
                    assert!(
                        close(cos(x), x.cos(), 4.0) || (cos(x) - x.cos()).abs() < 1e-15,
                        "cos({x})"
                    );
                },
                low,
                high,
            );
        }
        sweep(
            |x| assert!(close(atan(x), x.atan(), 2.0), "atan({x})"),
            -50.0,
            50.0,
        );
        let mut rng = Rng::new(5);
        for _ in 0..20_000 {
            let (y, x) = (
                rng.next_f64() * 200.0 - 100.0,
                rng.next_f64() * 200.0 - 100.0,
            );
            assert!(close(atan2(y, x), y.atan2(x), 2.0), "atan2({y}, {x})");
        }
        for (y, x) in [
            (0.0, 1.0),
            (0.0, -1.0),
            (1.0, 0.0),
            (-1.0, 0.0),
            (-0.0, -1.0),
            (3.0, 3.0),
        ] {
            assert!(close(atan2(y, x), f64::atan2(y, x), 2.0), "atan2({y}, {x})");
        }
        sweep(
            |x| assert!((acos(x) - x.acos()).abs() < 1e-8, "acos({x})"),
            -1.0,
            1.0,
        );
        sweep(
            |x| assert!((asin(x) - x.asin()).abs() < 1e-8, "asin({x})"),
            -1.0,
            1.0,
        );
        assert_eq!(hypot(3.0, 4.0), 5.0);
    }
}
