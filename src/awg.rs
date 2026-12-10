//! Arbitrary waveforms for the DSO2D15's generator: 4096 points in -1..1, built from shapes or
//! a formula, imported from files or a captured trace, and encoded the way Hantek's WaveEditor
//! sends them.
//!
//! Upload format (WaveEditor `FUN_0040f570`, firmware `DDS:ARB:DAC16:BIN` at 0x8c668): 4096
//! unsigned 12-bit codes, little-endian, `code = 2048 - trunc(v * -4095 / 2 + 0.5)` (so -1 -> 0,
//! +1 -> 4095), sent as `DDS:ARB:DAC16:BIN #508192` followed by the 8192 bytes. The scope keeps
//! the slot in `home/wave/<n>.arb`: the magic `arb\0`, the word 0x1100, then the same 4096 codes.

use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const POINTS: usize = 4096;
pub const UPLOAD_HEADER: &[u8] = b"DDS:ARB:DAC16:BIN #508192";
const ARB_MAGIC: &[u8; 4] = b"arb\0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    Sine,
    Square,
    Triangle,
    RampUp,
    RampDown,
    ExpRise,
    ExpFall,
    Sinc,
    Gauss,
    DampedSine,
    Cardiac,
    Staircase,
    Pulse,
    Noise,
    HalfSine,
    FullRectified,
}

impl Shape {
    pub const ALL: [Shape; 16] = [
        Shape::Sine,
        Shape::Square,
        Shape::Triangle,
        Shape::RampUp,
        Shape::RampDown,
        Shape::ExpRise,
        Shape::ExpFall,
        Shape::Sinc,
        Shape::Gauss,
        Shape::DampedSine,
        Shape::Cardiac,
        Shape::Staircase,
        Shape::Pulse,
        Shape::Noise,
        Shape::HalfSine,
        Shape::FullRectified,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Shape::Sine => "Sine",
            Shape::Square => "Square",
            Shape::Triangle => "Triangle",
            Shape::RampUp => "Ramp up",
            Shape::RampDown => "Ramp down",
            Shape::ExpRise => "Exponential rise",
            Shape::ExpFall => "Exponential fall",
            Shape::Sinc => "Sinc",
            Shape::Gauss => "Gaussian pulse",
            Shape::DampedSine => "Damped sine",
            Shape::Cardiac => "Cardiac (ECG-like)",
            Shape::Staircase => "Staircase",
            Shape::Pulse => "Pulse",
            Shape::Noise => "Noise",
            Shape::HalfSine => "Half-wave rectified sine",
            Shape::FullRectified => "Full-wave rectified sine",
        }
    }

    /// Value at phase `x` in 0..1 of one cycle, `p` a shape parameter (duty, steps, width...).
    fn at(self, x: f64, p: f64, rnd: &mut impl FnMut() -> f64) -> f64 {
        use std::f64::consts::{PI, TAU};
        match self {
            Shape::Sine => (TAU * x).sin(),
            Shape::Square => {
                if x < p.clamp(0.01, 0.99) {
                    1.0
                } else {
                    -1.0
                }
            }
            Shape::Triangle => {
                let d = p.clamp(0.01, 0.99);
                if x < d { -1.0 + 2.0 * x / d } else { 1.0 - 2.0 * (x - d) / (1.0 - d) }
            }
            Shape::RampUp => 2.0 * x - 1.0,
            Shape::RampDown => 1.0 - 2.0 * x,
            Shape::ExpRise => {
                let k = p.max(0.5) * 5.0;
                2.0 * (1.0 - (-k * x).exp()) / (1.0 - (-k).exp()) - 1.0
            }
            Shape::ExpFall => {
                let k = p.max(0.5) * 5.0;
                2.0 * (-k * x).exp() - 1.0
            }
            Shape::Sinc => {
                let u = (x - 0.5) * 2.0 * PI * p.max(1.0) * 4.0;
                if u.abs() < 1e-9 { 1.0 } else { u.sin() / u }
            }
            Shape::Gauss => {
                let s = 0.02 + 0.2 * p.clamp(0.0, 1.0);
                2.0 * (-((x - 0.5) / s).powi(2) / 2.0).exp() - 1.0
            }
            Shape::DampedSine => (-x * 5.0 * p.max(0.1)).exp() * (TAU * 8.0 * x).sin(),
            Shape::Cardiac => cardiac(x),
            Shape::Staircase => {
                let n = p.round().clamp(2.0, 64.0);
                2.0 * (x * n).floor() / (n - 1.0) - 1.0
            }
            Shape::Pulse => {
                let w = p.clamp(0.001, 0.999);
                if x < w { 1.0 } else { -1.0 }
            }
            Shape::Noise => rnd(),
            Shape::HalfSine => 2.0 * (TAU * x).sin().max(0.0) - 1.0,
            Shape::FullRectified => 2.0 * (TAU * x).sin().abs() - 1.0,
        }
    }

    /// Default for the shape's parameter and what it means.
    pub fn parameter(self) -> Option<(&'static str, f64)> {
        match self {
            Shape::Square => Some(("Duty", 0.5)),
            Shape::Triangle => Some(("Symmetry", 0.5)),
            Shape::ExpRise | Shape::ExpFall => Some(("Steepness", 1.0)),
            Shape::Sinc => Some(("Lobes", 2.0)),
            Shape::Gauss => Some(("Width", 0.3)),
            Shape::DampedSine => Some(("Damping", 1.0)),
            Shape::Staircase => Some(("Steps", 8.0)),
            Shape::Pulse => Some(("Width", 0.1)),
            _ => None,
        }
    }
}

/// A rough PQRST complex, scaled to -1..1.
fn cardiac(x: f64) -> f64 {
    let g = |c: f64, w: f64, a: f64| a * (-((x - c) / w).powi(2)).exp();
    let v = g(0.18, 0.035, 0.12) + g(0.37, 0.008, -0.12) + g(0.40, 0.010, 1.0) + g(0.43, 0.010, -0.25) + g(0.65, 0.05, 0.3);
    2.0 * (v + 0.25) / 1.25 - 1.0
}

/// 4096 points of `cycles` periods of `shape`.
pub fn generate(shape: Shape, cycles: f64, param: f64, seed: u64) -> Vec<f64> {
    let mut s = seed | 1;
    let mut rnd = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s as f64 / u64::MAX as f64) * 2.0 - 1.0
    };
    let cycles = cycles.max(0.001);
    (0..POINTS).map(|i| shape.at((i as f64 / POINTS as f64 * cycles).fract(), param, &mut rnd).clamp(-1.0, 1.0)).collect()
}

/// Scales so the largest magnitude is 1 (and removes nothing else).
pub fn normalize(v: &mut [f64]) {
    let m = v.iter().fold(0.0f64, |a, x| a.max(x.abs()));
    if m > 0.0 {
        v.iter_mut().for_each(|x| *x /= m);
    }
}

/// Fits the waveform to -1..1: offset and scale so min -> -1 and max -> 1.
pub fn fit(v: &mut [f64]) {
    let (lo, hi) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &x| (a.min(x), b.max(x)));
    if hi > lo {
        v.iter_mut().for_each(|x| *x = 2.0 * (*x - lo) / (hi - lo) - 1.0);
    } else {
        v.iter_mut().for_each(|x| *x = 0.0);
    }
}

/// Linear resampling to exactly 4096 points.
pub fn resample(src: &[f64]) -> Vec<f64> {
    let n = src.len();
    if n == 0 {
        return vec![0.0; POINTS];
    }
    if n == POINTS {
        return src.to_vec();
    }
    (0..POINTS)
        .map(|i| {
            let t = i as f64 * (n - 1) as f64 / (POINTS - 1) as f64;
            let k = t.floor() as usize;
            let f = t - k as f64;
            if k + 1 < n { src[k] * (1.0 - f) + src[k + 1] * f } else { src[n - 1] }
        })
        .collect()
}

/// The 12-bit DAC codes, exactly as Hantek's WaveEditor computes them.
pub fn codes(v: &[f64]) -> Vec<u16> {
    v.iter()
        .take(POINTS)
        .map(|&x| {
            let x = if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 };
            let c = 0x800 - (x * -4095.0 * 0.5 + 0.5) as i32;
            (c.clamp(0, 4095) as u16) & 0x0fff
        })
        .collect()
}

/// The upload message: header and 8192 bytes, nothing more (the firmware's buffer is exactly
/// 8192 bytes long).
pub fn upload_message(v: &[f64]) -> Vec<u8> {
    let mut c = codes(v);
    c.resize(POINTS, 0x800);
    let mut msg = UPLOAD_HEADER.to_vec();
    for code in c {
        msg.extend_from_slice(&code.to_le_bytes());
    }
    debug_assert_eq!(msg.len(), UPLOAD_HEADER.len() + 2 * POINTS);
    msg
}

fn from_code(c: u16) -> f64 {
    ((c & 0x0fff) as f64 - 2048.0) / 2047.5
}

/// `.arb` as the scope stores it (and reads from a USB stick).
pub fn save_arb(path: &Path, v: &[f64]) -> io::Result<()> {
    let mut f = io::BufWriter::new(std::fs::File::create(path)?);
    f.write_all(ARB_MAGIC)?;
    f.write_all(&0x1100u32.to_le_bytes())?;
    let mut c = codes(v);
    c.resize(POINTS, 0x800);
    for code in c {
        f.write_all(&code.to_le_bytes())?;
    }
    f.flush()
}

/// Reads a scope `.arb` file, or a bare 8192-byte code dump.
pub fn load_arb(path: &Path) -> io::Result<Vec<f64>> {
    let b = std::fs::read(path)?;
    let data = if b.len() >= 8 && &b[..4] == ARB_MAGIC { &b[8..] } else { &b[..] };
    if data.len() < 2 * 16 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not an ARB file"));
    }
    let v: Vec<f64> = data.chunks_exact(2).take(POINTS).map(|c| from_code(u16::from_le_bytes([c[0], c[1]]))).collect();
    Ok(resample(&v))
}

/// One value per line, as WaveEditor's "Export as CSV" writes (`%.8lf`).
pub fn save_csv(path: &Path, v: &[f64]) -> io::Result<()> {
    let mut f = io::BufWriter::new(std::fs::File::create(path)?);
    for x in v {
        writeln!(f, "{x:.8}")?;
    }
    f.flush()
}

/// Reads numbers from a text/CSV file: the last numeric column of each line (so `value` and
/// `time,value` files both work). Values outside -1..1 are fitted into it.
pub fn load_text(path: &Path) -> io::Result<Vec<f64>> {
    let text = std::fs::read_to_string(path)?;
    let mut v = Vec::new();
    for line in text.lines() {
        let nums: Vec<f64> = line.split([',', ';', '\t', ' ']).filter_map(|s| s.trim().parse::<f64>().ok()).collect();
        if let Some(x) = nums.last() {
            v.push(*x);
        }
    }
    if v.len() < 2 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "no numbers found"));
    }
    if v.iter().any(|x| x.abs() > 1.0) {
        fit(&mut v);
    }
    Ok(resample(&v))
}

/// First channel of a 16-bit PCM or 32-bit float WAV file.
pub fn load_wav(path: &Path) -> io::Result<Vec<f64>> {
    let b = std::fs::read(path)?;
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "unsupported WAV file");
    if b.len() < 44 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err(bad());
    }
    let (mut fmt, mut ch, mut bits, mut data) = (0u16, 1u16, 16u16, None);
    let mut o = 12;
    while o + 8 <= b.len() {
        let id = &b[o..o + 4];
        let len = u32::from_le_bytes(b[o + 4..o + 8].try_into().expect("4 bytes")) as usize;
        let body = &b[o + 8..(o + 8 + len).min(b.len())];
        if id == b"fmt " && body.len() >= 16 {
            fmt = u16::from_le_bytes([body[0], body[1]]);
            ch = u16::from_le_bytes([body[2], body[3]]).max(1);
            bits = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            data = Some(body);
        }
        o += 8 + len + (len & 1);
    }
    let data = data.ok_or_else(bad)?;
    let frame = (bits as usize / 8) * ch as usize;
    if frame == 0 {
        return Err(bad());
    }
    let v: Vec<f64> = match (fmt, bits) {
        (1, 16) => data.chunks_exact(frame).map(|f| i16::from_le_bytes([f[0], f[1]]) as f64 / 32768.0).collect(),
        (3, 32) => data.chunks_exact(frame).map(|f| f32::from_le_bytes([f[0], f[1], f[2], f[3]]) as f64).collect(),
        (1, 8) => data.chunks_exact(frame).map(|f| (f[0] as f64 - 128.0) / 128.0).collect(),
        _ => return Err(bad()),
    };
    if v.len() < 2 {
        return Err(bad());
    }
    let mut v = resample(&v);
    if v.iter().any(|x| x.abs() > 1.0) {
        fit(&mut v);
    }
    Ok(v)
}

// --- formula ---------------------------------------------------------------------------------

/// Evaluates `expr` at 4096 points; `x` runs over 0..1 (one period), `t` is `x` too. The
/// operators, constants and functions are those of [`crate::expr`], among them sq (square wave),
/// tri (triangle) and saw with period 1.
pub fn formula(expr: &str) -> Result<Vec<f64>, String> {
    let e = crate::expr::Expr::parse(expr, &["x", "t"])?;
    let mut v: Vec<f64> = (0..POINTS)
        .map(|i| {
            let x = i as f64 / POINTS as f64;
            e.eval(&[x, x])
        })
        .collect();
    if v.iter().any(|x| !x.is_finite()) {
        return Err("the formula is not finite everywhere".into());
    }
    if v.iter().any(|x| x.abs() > 1.0) {
        fit(&mut v);
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_waveeditor() {
        assert_eq!(codes(&[-1.0, 0.0, 1.0]), vec![0, 2048, 4095]);
        let msg = upload_message(&vec![0.0; POINTS]);
        assert_eq!(msg.len(), 25 + 8192);
        assert_eq!(&msg[..25], UPLOAD_HEADER);
        assert_eq!(&msg[25..27], &[0x00, 0x08]);
    }

    #[test]
    fn arb_round_trip() {
        let dir = std::env::temp_dir().join(format!("husbb_awg_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let v = generate(Shape::Sine, 2.0, 0.0, 1);
        let p = dir.join("w.arb");
        save_arb(&p, &v).unwrap();
        let b = std::fs::read(&p).unwrap();
        assert_eq!(b.len(), 8 + 8192);
        assert_eq!(&b[..4], b"arb\0");
        let back = load_arb(&p).unwrap();
        assert!(v.iter().zip(&back).all(|(a, b)| (a - b).abs() < 1e-3));
        let c = dir.join("w.csv");
        save_csv(&c, &v).unwrap();
        let back = load_text(&c).unwrap();
        assert!(v.iter().zip(&back).all(|(a, b)| (a - b).abs() < 1e-6));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn formulas() {
        let v = formula("sin(2*pi*x) + 0.3*sin(6*pi*x)").unwrap();
        assert_eq!(v.len(), POINTS);
        assert!(v.iter().all(|x| x.abs() <= 1.0 + 1e-12));
        assert!(formula("sin(").is_err());
        assert!(formula("foo(x)").is_err());
        let s = formula("sq(3*x)").unwrap();
        assert_eq!(s[0], 1.0);
        assert!((formula("2^3/8 - 1 + x*0").unwrap()[10]).abs() < 1e-12);
    }

    #[test]
    fn shapes_stay_in_range() {
        for s in Shape::ALL {
            let v = generate(s, 3.0, s.parameter().map_or(0.5, |p| p.1), 7);
            assert_eq!(v.len(), POINTS);
            assert!(v.iter().all(|x| (-1.0..=1.0).contains(x)), "{s:?}");
        }
    }
}
