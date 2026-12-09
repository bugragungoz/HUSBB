//! Signal processing on the PC: the math channel, a zero-phase low-pass filter, sin(x)/x
//! reconstruction for zoomed views, and running statistics.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MathOp {
    Off,
    Add,
    Sub,
    SubRev,
    Mul,
    Div,
    Invert,
    Abs,
    Derivative,
    Integral,
    LowPass,
    AcPart,
}

impl MathOp {
    pub const ALL: [MathOp; 12] = [
        MathOp::Off,
        MathOp::Add,
        MathOp::Sub,
        MathOp::SubRev,
        MathOp::Mul,
        MathOp::Div,
        MathOp::Invert,
        MathOp::Abs,
        MathOp::Derivative,
        MathOp::Integral,
        MathOp::LowPass,
        MathOp::AcPart,
    ];

    pub fn is_unary(self) -> bool {
        matches!(self, MathOp::Invert | MathOp::Abs | MathOp::Derivative | MathOp::Integral | MathOp::LowPass | MathOp::AcPart)
    }

    /// Menu name, independent of the source.
    pub fn name(self) -> &'static str {
        match self {
            MathOp::Off => "Off",
            MathOp::Add => "CH1 + CH2",
            MathOp::Sub => "CH1 - CH2",
            MathOp::SubRev => "CH2 - CH1",
            MathOp::Mul => "CH1 x CH2",
            MathOp::Div => "CH1 / CH2",
            MathOp::Invert => "Invert",
            MathOp::Abs => "Absolute value",
            MathOp::Derivative => "Derivative d/dt",
            MathOp::Integral => "Integral",
            MathOp::LowPass => "Low-pass filter",
            MathOp::AcPart => "AC part (mean removed)",
        }
    }

    /// Short label for the trace, e.g. `d/dt CH1`.
    pub fn label(self, src: usize) -> String {
        match self {
            MathOp::Invert => format!("-CH{src}"),
            MathOp::Abs => format!("|CH{src}|"),
            MathOp::Derivative => format!("d/dt CH{src}"),
            MathOp::Integral => format!("∫CH{src}"),
            MathOp::LowPass => format!("LPF CH{src}"),
            MathOp::AcPart => format!("AC CH{src}"),
            other => other.name().to_string(),
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            MathOp::Mul => "V²",
            MathOp::Div => "V/V",
            MathOp::Derivative => "V/s",
            MathOp::Integral => "Vs",
            _ => "V",
        }
    }
}

/// The math channel. `a` and `b` are CH1 and CH2 in volts (same length), `src` picks the input
/// of a one-input function, `dt` is the sample interval and `cutoff` the low-pass corner in Hz.
pub fn math(op: MathOp, a: Option<&[f64]>, b: Option<&[f64]>, src: usize, dt: f64, cutoff: f64) -> Option<Vec<f64>> {
    let both = || -> Option<(&[f64], &[f64])> {
        let (a, b) = (a?, b?);
        (a.len() == b.len()).then_some((a, b))
    };
    let one = if src == 2 { b } else { a };
    let zip = |f: fn(f64, f64) -> f64| -> Option<Vec<f64>> {
        let (a, b) = both()?;
        Some(a.iter().zip(b).map(|(&x, &y)| f(x, y)).collect())
    };
    match op {
        MathOp::Off => None,
        MathOp::Add => zip(|x, y| x + y),
        MathOp::Sub => zip(|x, y| x - y),
        MathOp::SubRev => zip(|x, y| y - x),
        MathOp::Mul => zip(|x, y| x * y),
        MathOp::Div => {
            let (a, b) = both()?;
            // near-zero divisors (relative to the divisor's own swing) give gaps, not spikes
            let floor = 0.02 * b.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            Some(a.iter().zip(b).map(|(&x, &y)| if y.abs() > floor && floor > 0.0 { x / y } else { f64::NAN }).collect())
        }
        MathOp::Invert => Some(one?.iter().map(|v| -v).collect()),
        MathOp::Abs => Some(one?.iter().map(|v| v.abs()).collect()),
        MathOp::AcPart => {
            let x = one?;
            let mean = x.iter().sum::<f64>() / x.len().max(1) as f64;
            Some(x.iter().map(|v| v - mean).collect())
        }
        MathOp::Derivative => Some(derivative(one?, dt)),
        MathOp::Integral => {
            let x = one?;
            let mut acc = 0.0;
            let mut out = Vec::with_capacity(x.len());
            for i in 0..x.len() {
                if i > 0 {
                    acc += 0.5 * (x[i] + x[i - 1]) * dt;
                }
                out.push(acc);
            }
            Some(out)
        }
        MathOp::LowPass => Some(lowpass(one?, dt, cutoff)),
    }
}

/// Five-point derivative (smooths the 8-bit steps a little).
pub fn derivative(x: &[f64], dt: f64) -> Vec<f64> {
    let n = x.len();
    (0..n)
        .map(|i| {
            if i >= 2 && i + 2 < n {
                (-x[i + 2] + 8.0 * x[i + 1] - 8.0 * x[i - 1] + x[i - 2]) / (12.0 * dt)
            } else if i >= 1 && i + 1 < n {
                (x[i + 1] - x[i - 1]) / (2.0 * dt)
            } else if n >= 2 {
                if i == 0 { (x[1] - x[0]) / dt } else { (x[n - 1] - x[n - 2]) / dt }
            } else {
                0.0
            }
        })
        .collect()
}

/// First-order low-pass run forwards and backwards: no phase shift, second-order roll-off.
pub fn lowpass(x: &[f64], dt: f64, cutoff: f64) -> Vec<f64> {
    if x.is_empty() || cutoff.is_nan() || cutoff <= 0.0 || dt.is_nan() || dt <= 0.0 {
        return x.to_vec();
    }
    let rc = 1.0 / (std::f64::consts::TAU * cutoff);
    let alpha = dt / (rc + dt);
    let mut y = x.to_vec();
    let mut acc = y[0];
    for v in y.iter_mut() {
        acc += alpha * (*v - acc);
        *v = acc;
    }
    let mut acc = *y.last().expect("not empty");
    for v in y.iter_mut().rev() {
        acc += alpha * (*v - acc);
        *v = acc;
    }
    y
}

/// Value at fractional sample index `t` by windowed sin(x)/x (Lanczos, 8 lobes) reconstruction.
pub fn sinc_at(x: &[f64], t: f64) -> f64 {
    const A: isize = 8;
    let n = x.len() as isize;
    if n == 0 {
        return f64::NAN;
    }
    let i0 = t.floor() as isize;
    let (mut sum, mut wsum) = (0.0, 0.0);
    for k in (i0 - A + 1)..=(i0 + A) {
        if k < 0 || k >= n {
            continue;
        }
        let d = t - k as f64;
        let w = if d.abs() < 1e-12 {
            1.0
        } else {
            let pd = std::f64::consts::PI * d;
            A as f64 * pd.sin() * (pd / A as f64).sin() / (pd * pd)
        };
        sum += w * x[k as usize];
        wsum += w;
    }
    if wsum.abs() > 1e-12 { sum / wsum } else { f64::NAN }
}

/// Running statistics (Welford), as scopes show them per measurement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub count: u64,
    pub last: f64,
    pub mean: f64,
    m2: f64,
    pub min: f64,
    pub max: f64,
}

impl Default for Stats {
    fn default() -> Self {
        Self { count: 0, last: f64::NAN, mean: 0.0, m2: 0.0, min: f64::INFINITY, max: f64::NEG_INFINITY }
    }
}

impl Stats {
    pub fn push(&mut self, x: f64) {
        if !x.is_finite() {
            return;
        }
        self.count += 1;
        self.last = x;
        let d = x - self.mean;
        self.mean += d / self.count as f64;
        self.m2 += d * (x - self.mean);
        self.min = self.min.min(x);
        self.max = self.max.max(x);
    }

    pub fn std_dev(&self) -> f64 {
        if self.count > 1 { (self.m2 / (self.count - 1) as f64).sqrt() } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic_and_functions() {
        let a = [1.0, 2.0, 3.0];
        let b = [1.0, 1.0, 2.0];
        assert_eq!(math(MathOp::Add, Some(&a), Some(&b), 1, 1.0, 0.0).unwrap(), vec![2.0, 3.0, 5.0]);
        assert_eq!(math(MathOp::SubRev, Some(&a), Some(&b), 1, 1.0, 0.0).unwrap(), vec![0.0, -1.0, -1.0]);
        assert_eq!(math(MathOp::Invert, Some(&a), Some(&b), 2, 1.0, 0.0).unwrap(), vec![-1.0, -1.0, -2.0]);
        assert_eq!(math(MathOp::Integral, Some(&a), None, 1, 0.5, 0.0).unwrap(), vec![0.0, 0.75, 2.0]);
        assert!(math(MathOp::Add, Some(&a), None, 1, 1.0, 0.0).is_none());
    }

    #[test]
    fn derivative_of_a_ramp() {
        let x: Vec<f64> = (0..10).map(|i| 3.0 * i as f64 * 1e-3).collect();
        for d in derivative(&x, 1e-3) {
            assert!((d - 3.0).abs() < 1e-9);
        }
    }

    #[test]
    fn lowpass_passes_dc_and_cuts_noise() {
        let x: Vec<f64> = (0..2000).map(|i| 1.0 + if i % 2 == 0 { 0.5 } else { -0.5 }).collect();
        let y = lowpass(&x, 1e-6, 1e3);
        assert!(y[1000..1010].iter().all(|v| (v - 1.0).abs() < 0.01));
    }

    #[test]
    fn sinc_reconstructs_a_sine() {
        let x: Vec<f64> = (0..200).map(|i| (i as f64 * 0.3).sin()).collect();
        let v = sinc_at(&x, 100.5);
        assert!((v - (100.5f64 * 0.3).sin()).abs() < 0.01, "{v}");
        assert_eq!(sinc_at(&x, 50.0), x[50]);
    }

    #[test]
    fn statistics() {
        let mut s = Stats::default();
        for x in [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0] {
            s.push(x);
        }
        assert_eq!(s.count, 8);
        assert!((s.mean - 5.0).abs() < 1e-12);
        assert!((s.std_dev() - 2.138).abs() < 1e-3);
        assert_eq!((s.min, s.max, s.last), (2.0, 9.0, 9.0));
    }
}
