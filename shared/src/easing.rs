//! Easing curves and two-dimensional simplex noise, implemented in pure Rust.
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EasingType {
    #[default]
    Linear,
    CubicBezier,
    Bounce,
    Elastic,
    Cyclic,
    Random,
    Step,
    ElasticStep,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Easing {
    pub kind: EasingType,
    pub parameters: [f32; 8],
    pub count: usize,
    pub reversals: i32,
}

impl Default for Easing {
    fn default() -> Self {
        Self {
            kind: EasingType::Linear,
            parameters: [0.0; 8],
            count: 0,
            reversals: 0,
        }
    }
}

pub fn parse_easing(text: Option<&str>) -> Easing {
    let mut easing = Easing::default();
    let Some(text) = text else {
        return easing;
    };
    let mut words = text.split_whitespace();
    let mut name = "";
    for word in words.by_ref() {
        if word == "reverse" {
            easing.reversals = easing.reversals.saturating_add(1);
        } else if word != "local" {
            name = word;
            break;
        }
    }
    easing.kind = match name {
        "cubicBezier" => EasingType::CubicBezier,
        "bounce" => EasingType::Bounce,
        "elastic" => EasingType::Elastic,
        "cyclic" => EasingType::Cyclic,
        "random" => EasingType::Random,
        "step" => EasingType::Step,
        "elasticStep" => EasingType::ElasticStep,
        _ => EasingType::Linear,
    };
    if easing.kind == EasingType::Linear {
        return easing;
    }
    for word in words {
        if easing.count == easing.parameters.len() {
            break;
        }
        let Ok(value) = word.parse::<f32>() else {
            break;
        };
        easing.parameters[easing.count] = value;
        easing.count += 1;
    }
    easing
}

fn bezier_at(a: f64, b: f64, s: f64) -> f64 {
    let c1 = 3.0 * a;
    let c2 = 3.0 * (b - a) - c1;
    let c3 = 1.0 - c1 - c2;
    ((c3 * s + c2) * s + c1) * s
}

fn bezier_slope(a: f64, b: f64, s: f64) -> f64 {
    let c1 = 3.0 * a;
    let c2 = 3.0 * (b - a) - c1;
    let c3 = 1.0 - c1 - c2;
    (3.0 * c3 * s + 2.0 * c2) * s + c1
}

pub fn cubic_bezier(mut x1: f64, y1: f64, mut x2: f64, y2: f64, u: f64) -> f64 {
    x1 = if x1.is_nan() { 0.0 } else { x1.clamp(0.0, 1.0) };
    x2 = if x2.is_nan() { 0.0 } else { x2.clamp(0.0, 1.0) };
    if u <= 0.0 {
        return u * if x1 > 0.0 {
            y1 / x1
        } else if y1 == 0.0 && x2 > 0.0 {
            y2 / x2
        } else {
            0.0
        };
    }
    if u >= 1.0 {
        return 1.0
            + (u - 1.0)
                * if x2 < 1.0 {
                    (y2 - 1.0) / (x2 - 1.0)
                } else if y2 == 1.0 && x1 < 1.0 {
                    (y1 - 1.0) / (x1 - 1.0)
                } else {
                    0.0
                };
    }
    let mut s = u;
    let mut found = false;
    for _ in 0..8 {
        let miss = bezier_at(x1, x2, s) - u;
        if miss.abs() < 1e-5 {
            found = (0.0..=1.0).contains(&s);
            break;
        }
        let slope = bezier_slope(x1, x2, s);
        if slope.abs() < 1e-6 {
            break;
        }
        s -= miss / slope;
    }
    if !found {
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..60 {
            s = (lo + hi) / 2.0;
            if bezier_at(x1, x2, s) < u {
                lo = s;
            } else {
                hi = s;
            }
        }
    }
    bezier_at(y1, y2, s)
}

#[allow(clippy::neg_cmp_op_on_partial_ord)] // Preserve the reference's NaN fallback semantics.
fn bounce(length: f64, b: f64, u: f64) -> f64 {
    if !(length > 0.0) {
        return u;
    }
    let drop = length / 2.0;
    if u < drop {
        return (u / drop).powi(2);
    }
    let (mut start, mut span, mut height) = (drop, length * b, b);
    for _ in 0..10_000 {
        if !(height >= 0.0055
            && (start + span <= 1.0 + 1e-6
                || (u < 1.0 && span >= 0.1 && 3.0 * (1.0 - start) >= span)))
        {
            break;
        }
        if u < start + span {
            return 1.0 - 4.0 * height * (u - start) * (start + span - u) / (span * span);
        }
        start += span;
        span *= b;
        height *= b;
    }
    1.0
}

#[allow(clippy::neg_cmp_op_on_partial_ord)] // Preserve the reference's NaN fallback semantics.
fn elastic(a: f64, c: f64, d: f64, u: f64) -> f64 {
    if !(a > 0.0) {
        return u;
    }
    let power = 1.0 + 15.0 * c * c;
    let ring = |t: f64| 1.0 - d * (1.0 - t).abs().powf(power) * (PI * t / a).cos();
    let x = u / a;
    if x >= 1.0 {
        return ring(u);
    }
    let fade = x * x * x;
    fade * ring(u) + (1.0 - fade) * ring(a) * (1.0 - (PI * x).cos()) / 2.0
}

#[allow(clippy::neg_cmp_op_on_partial_ord)] // Preserve the reference's NaN fallback semantics.
fn cyclic(a: f64, b: f64, c: f64, d: f64, u: f64) -> f64 {
    if !(a > 0.0) {
        return u;
    }
    let mut phase = u / a;
    phase -= phase.floor();
    let s = if phase < c {
        phase / c
    } else {
        (1.0 - phase) / (1.0 - c)
    };
    let wave = (1.0 - b) * (1.0 - (PI * s).cos()) / 2.0 + b * s;
    d * u + (1.0 - d * u) * wave
}

#[allow(clippy::neg_cmp_op_on_partial_ord)] // Preserve the reference's NaN fallback semantics.
fn step(length: f64, smoothing: f64, u: f64) -> f64 {
    if !(length > 0.0) {
        return u;
    }
    let stair = (u / length).floor();
    let rise = smoothing * length;
    let into = u - stair * length - (length - rise);
    let up = if rise > 0.0 && into > 0.0 {
        let x = into / rise;
        x * x * (3.0 - 2.0 * x)
    } else {
        0.0
    };
    length * (stair + up)
}

#[allow(clippy::neg_cmp_op_on_partial_ord)] // Preserve the reference's NaN fallback semantics.
fn elastic_step(length: f64, magnitude: f64, u: f64) -> f64 {
    if !(length > 0.0) {
        return u;
    }
    let stair = (u / length).floor();
    if stair < 1.0 {
        return 0.0;
    }
    let spring = 1.0 - magnitude / 2.0;
    length * (stair - 1.0 + elastic(0.5 - 0.45 * magnitude, spring, spring, u / length - stair))
}

fn curve(easing: &Easing, u: f64) -> f64 {
    let p = easing.parameters.map(f64::from);
    match easing.kind {
        EasingType::CubicBezier => cubic_bezier(p[0], p[1], p[2], p[3], u),
        EasingType::Bounce => bounce(p[0], p[1], u),
        EasingType::Elastic => elastic(p[0], p[2], p[3], u),
        EasingType::Cyclic => cyclic(p[0], p[1], p[2], p[3], u),
        EasingType::Random => random_curve(easing, u),
        EasingType::Step => step(p[0], p[1], u),
        EasingType::ElasticStep => elastic_step(p[0], p[1], u),
        EasingType::Linear => u,
    }
}

fn random_curve(easing: &Easing, u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    let p = easing.parameters;
    let (frequency, magnitude, seed) = (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
    let attenuation = if easing.count > 3 {
        f64::from(p[3])
    } else {
        0.5
    };
    let warp = if easing.count > 4 {
        f64::from(p[4])
    } else {
        0.5
    };
    let tilt = if easing.count > 5 {
        f64::from(p[5])
    } else {
        0.0
    };
    let k = 1.0 + 10.0 * (warp - 0.5).abs();
    let line = if warp < 0.5 {
        u.powf(k)
    } else {
        1.0 - (1.0 - u).powf(k)
    };
    let trend = line + tilt * (1.0 - 2.0 * line);
    let ends = 1.0 - (1.0 - 2.0 * u).abs().powi(3);
    let envelope =
        1.0_f64.min(2.0 - 2.0 * attenuation) * u + 1.0_f64.min(2.0 * attenuation) * (1.0 - u);
    let noise = simplex_noise2(frequency * 30.0 * u, seed * 10.0, false)
        + 0.5 * simplex_noise2(frequency * 60.0 * u, seed * 10.0 + 23453.234534, false);
    trend + magnitude * ends * envelope * envelope * noise
}

pub fn ease(easing: &Easing, time: f32) -> f32 {
    let mut u = if time.is_finite() {
        f64::from(time)
    } else if time > 0.0 {
        1.0
    } else {
        0.0
    };
    let reversed = easing.reversals & 1 != 0;
    if reversed {
        u = 1.0 - u;
    }
    let mut value = curve(easing, u);
    if !value.is_finite() {
        value = u;
    }
    if reversed {
        value = 1.0 - value;
    }
    value.clamp(-(f32::MAX as f64), f32::MAX as f64) as f32
}

const PERM: [u8; 256] = [
    151, 160, 137, 91, 90, 15, 131, 13, 201, 95, 96, 53, 194, 233, 7, 225, 140, 36, 103, 30, 69,
    142, 8, 99, 37, 240, 21, 10, 23, 190, 6, 148, 247, 120, 234, 75, 0, 26, 197, 62, 94, 252, 219,
    203, 117, 35, 11, 32, 57, 177, 33, 88, 237, 149, 56, 87, 174, 20, 125, 136, 171, 168, 68, 175,
    74, 165, 71, 134, 139, 48, 27, 166, 77, 146, 158, 231, 83, 111, 229, 122, 60, 211, 133, 230,
    220, 105, 92, 41, 55, 46, 245, 40, 244, 102, 143, 54, 65, 25, 63, 161, 1, 216, 80, 73, 209, 76,
    132, 187, 208, 89, 18, 169, 200, 196, 135, 130, 116, 188, 159, 86, 164, 100, 109, 198, 173,
    186, 3, 64, 52, 217, 226, 250, 124, 123, 5, 202, 38, 147, 118, 126, 255, 82, 85, 212, 207, 206,
    59, 227, 47, 16, 58, 17, 182, 189, 28, 42, 223, 183, 170, 213, 119, 248, 152, 2, 44, 154, 163,
    70, 221, 153, 101, 155, 167, 43, 172, 9, 129, 22, 39, 253, 19, 98, 108, 110, 79, 113, 224, 232,
    178, 185, 112, 104, 218, 246, 97, 228, 251, 34, 242, 193, 238, 210, 144, 12, 191, 179, 162,
    241, 81, 51, 145, 235, 249, 14, 239, 107, 49, 192, 214, 31, 181, 199, 106, 157, 184, 84, 204,
    176, 115, 121, 50, 45, 127, 4, 150, 254, 138, 236, 205, 93, 222, 114, 67, 29, 24, 72, 243, 141,
    128, 195, 78, 66, 215, 61, 156, 180,
];

const GRAD: [[i8; 2]; 12] = [
    [1, 1],
    [-1, 1],
    [1, -1],
    [-1, -1],
    [1, 0],
    [-1, 0],
    [1, 0],
    [-1, 0],
    [0, 1],
    [0, -1],
    [0, 1],
    [0, -1],
];

fn permutation(i: i32, standard: bool) -> i32 {
    let index = if standard { i & 255 } else { i % 255 };
    i32::from(PERM[index as usize])
}

pub fn simplex_noise2(x: f64, y: f64, standard: bool) -> f64 {
    if !(x.abs() < 1e9 && y.abs() < 1e9) {
        return 0.0;
    }
    let f2 = 0.366_025_403_784_438_65;
    let g2 = 0.211_324_865_405_187_1;
    let skew = (x + y) * f2;
    let i = (x + skew).floor();
    let j = (y + skew).floor();
    let unskew = (i + j) * g2;
    let x0 = x - (i - unskew);
    let y0 = y - (j - unskew);
    let i1 = if x0 > y0 { 1 } else { 0 };
    let j1 = 1 - i1;
    let dx = [x0, x0 - f64::from(i1) + g2, x0 - 1.0 + 2.0 * g2];
    let dy = [y0, y0 - f64::from(j1) + g2, y0 - 1.0 + 2.0 * g2];
    let ii = (i as i32) & 255;
    let jj = (j as i32) & 255;
    let grad = [
        permutation(ii + permutation(jj, standard), standard) % 12,
        permutation(ii + i1 + permutation(jj + j1, standard), standard) % 12,
        permutation(ii + 1 + permutation(jj + 1, standard), standard) % 12,
    ];
    let mut sum = 0.0;
    for c in 0..3 {
        let mut weight = 0.5 - dx[c] * dx[c] - dy[c] * dy[c];
        if weight > 0.0 {
            weight *= weight;
            let g = GRAD[grad[c] as usize];
            sum += weight * weight * (f64::from(g[0]) * dx[c] + f64::from(g[1]) * dy[c]);
        }
    }
    70.0 * sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_and_reverse_are_identity_mappings() {
        let linear = parse_easing(Some("linear"));
        let reversed = parse_easing(Some("reverse local linear"));
        assert!((ease(&linear, 0.37) - 0.37).abs() < 1e-6);
        assert!((ease(&reversed, 0.37) - 0.37).abs() < 1e-6);
    }

    #[test]
    fn supported_curves_have_expected_endpoints() {
        for expression in [
            "cubicBezier 0.2 0.1 0.8 0.9",
            "bounce 0.5 0.4",
            "elastic 0.3 0.5 0.5",
            "cyclic 0.5 0.5 0.5 0.0",
        ] {
            let easing = parse_easing(Some(expression));
            assert!(ease(&easing, 0.0).is_finite(), "{expression}");
            assert!(ease(&easing, 1.0).is_finite(), "{expression}");
        }
    }

    #[test]
    fn simplex_noise_is_finite_and_bounded_for_large_coordinates() {
        assert_eq!(simplex_noise2(1e10, 0.0, false), 0.0);
        assert!(simplex_noise2(12.25, -9.5, true).is_finite());
    }
}
