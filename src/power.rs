//! Power of a voltage and a current recorded together: what a power meter shows.

use std::f64::consts::TAU;

use crate::harmonics::{About, Harmonic, Harmonics};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Power {
    /// The mean of voltage times current, in watts; negative where the power flows back.
    pub real: f64,
    /// RMS voltage times RMS current, in volt-amperes.
    pub apparent: f64,
    /// The root of apparent² - real², in vars; negative where the current is ahead of the voltage
    /// (a capacitor). With distortion in it, that of the harmonics counts as well.
    pub reactive: f64,
    /// Cosine of the angle between the fundamentals of the two; none without such.
    pub cos_phi: Option<f64>,
}

impl Power {
    /// Of the samples `v` in volts and `i` in amperes, taken `rate` times a second in steps of
    /// `lsb`: over the whole periods in them where they repeat, about `freq` times a second as far
    /// as known, else over all of them.
    pub fn of(v: &[f64], i: &[f64], rate: f64, lsb: (f64, f64), freq: Option<f64>) -> Option<Power> {
        let n = v.len();
        if n < 2 || i.len() != n || rate.is_nan() || rate <= 0.0 {
            return None;
        }
        let about = freq.map(About::Guess);
        let volts = about.and_then(|a| Harmonics::of(v, rate, lsb.0, a));
        let told = volts.as_ref().map(|h| About::Told(h.f0));
        // (a direct voltage with a current that swings, as at the input of a converter)
        let amps = told.or(about).and_then(|a| Harmonics::of(i, rate, lsb.1, a));
        let found = volts.as_ref().or(amps.as_ref()).map(|h| (h.f0, h.periods));

        // whole periods end between two samples: trapezoids, the last one narrower
        let len = found.map_or(n as f64, |(f0, periods)| (periods as f64 * rate / f0).min(n as f64));
        let last = len.floor() as usize;
        let ends = if last == n { 1.0 } else { (1.0 + len.fract()) / 2.0 };
        let weight = |k: usize| if k == 0 || k == last { ends } else { 1.0 };
        let mean = |f: &dyn Fn(usize) -> f64| (0..(last + 1).min(n)).map(|k| weight(k) * f(k)).sum::<f64>() / len;
        let real = mean(&|k| v[k] * i[k]);
        let apparent = (mean(&|k| v[k] * v[k]) * mean(&|k| i[k] * i[k])).sqrt();
        if !apparent.is_finite() {
            return None;
        }

        // the angle between the fundamentals, where both have one clear of the noise
        let clear = |h: &Option<Harmonics>| h.as_ref().is_some_and(|h| h.is_clear(&h.lines[0]));
        let angle = found.filter(|_| clear(&volts) && clear(&amps)).map(|(f0, _)| {
            let turn = TAU * f0 / rate;
            let phase = |x: &[f64]| mean(&|k| x[k] * (turn * k as f64).cos()).atan2(mean(&|k| x[k] * (turn * k as f64).sin()));
            phase(v) - phase(i)
        });
        let sign = if angle.is_some_and(|a| a.sin() < 0.0) { -1.0 } else { 1.0 };
        let reactive = sign * (apparent * apparent - real * real).max(0.0).sqrt();
        Some(Power { real, apparent, reactive, cos_phi: angle.map(f64::cos) })
    }

    /// Real over apparent power.
    pub fn factor(&self) -> Option<f64> {
        (self.apparent > 0.0).then(|| (self.real / self.apparent).clamp(-1.0, 1.0))
    }
}

/// The power that one harmonic of the voltage carries with that of the current.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OfOrder {
    pub order: usize,
    /// Watts; negative where this harmonic flows back.
    pub watts: f64,
    /// Degrees by which the current is behind the voltage. Above -180, up to 180.
    pub angle: f64,
    /// Both stand clear of the noise: else the angle, and with it the power, says little.
    pub clear: bool,
}

/// What each harmonic carries of the power of a voltage with the harmonics `v` and a current with
/// those of `i`, taken from the same samples; none where they do not repeat together.
pub fn by_order(v: &Harmonics, i: &Harmonics) -> Option<Vec<OfOrder>> {
    if (v.f0 / i.f0 - 1.0).abs() > 0.01 {
        return None;
    }
    // compared in the middle of what they were taken over, where a small difference between the
    // two frequencies found does the least
    let middle = 0.5 * (v.periods as f64 / v.f0).min(i.periods as f64 / i.f0);
    let phase = |h: &Harmonics, k: usize| k as f64 * TAU * (h.f0 * (middle - h.zero)).fract() + h.lines[k - 1].phase.to_radians();
    let of = |(a, b): (&Harmonic, &Harmonic)| {
        let angle = phase(v, a.order) - phase(i, b.order);
        let turned = angle.to_degrees().rem_euclid(360.0);
        OfOrder { order: a.order, watts: a.rms * b.rms * angle.cos(), angle: if turned > 180.0 { turned - 360.0 } else { turned }, clear: v.is_clear(a) && i.is_clear(b) }
    };
    Some(v.lines.iter().zip(&i.lines).map(of).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3.4 periods of 50 Hz.
    fn wave(f: impl Fn(f64) -> f64) -> Vec<f64> {
        (0..4000).map(|k| f(TAU * 3.4 * k as f64 / 4000.0)).collect()
    }

    const RATE: f64 = 50.0 * 4000.0 / 3.4;

    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by, "{a} is not {b}");
    }

    #[test]
    fn sines_have_the_power_of_the_angle_between_them() {
        let v = wave(|a| 325.0 * a.sin());
        for degrees in [0.0_f64, 30.0, 60.0, -45.0, 90.0, 180.0] {
            let phi = degrees.to_radians();
            let i = wave(|a| 2.0 * (a - phi).sin());
            let p = Power::of(&v, &i, RATE, (0.0, 0.0), Some(50.0)).unwrap();
            near(p.apparent, 325.0, 0.1);
            near(p.real, 325.0 * phi.cos(), 0.1);
            near(p.cos_phi.unwrap(), phi.cos(), 1e-3);
            near(p.factor().unwrap(), phi.cos(), 1e-3);
            if degrees.abs() > 1.0 && degrees < 179.0 {
                near(p.reactive, 325.0 * phi.sin(), 0.1);
            }
        }
    }

    #[test]
    fn a_distorted_current_lowers_the_factor_but_not_the_cosine() {
        let v = wave(|a| 325.0 * a.sin());
        let i = wave(|a| 2.0 * a.sin() + 1.5 * (3.0 * a).sin());
        let p = Power::of(&v, &i, RATE, (0.0, 0.0), Some(50.0)).unwrap();
        near(p.real, 325.0, 0.1);
        near(p.cos_phi.unwrap(), 1.0, 1e-3);
        near(p.factor().unwrap(), 0.8, 1e-3);
    }

    #[test]
    fn direct_voltage_and_current() {
        let (v, i) = (vec![12.0; 1000], vec![-0.5; 1000]);
        let p = Power::of(&v, &i, 1e6, (0.1, 0.01), None).unwrap();
        assert_eq!((p.real, p.apparent, p.cos_phi), (-6.0, 6.0, None));
        assert_eq!(p.factor(), Some(-1.0));
        // a current that comes in pulses: the mean of it counts, over whole periods
        let i = wave(|a| if a.rem_euclid(TAU) < 0.25 * TAU { 4.0 } else { 0.0 });
        let p = Power::of(&vec![12.0; 4000], &i, RATE, (0.1, 0.0), Some(50.0)).unwrap();
        near(p.real, 12.0, 0.05);
        assert_eq!(p.cos_phi, None);
        assert!(Power::of(&[1.0], &[1.0], 1.0, (0.0, 0.0), None).is_none());
        assert_eq!(Power::of(&[0.0; 50], &[0.0; 50], 1.0, (0.0, 0.0), None).unwrap().factor(), None);
    }

    #[test]
    fn the_harmonics_carry_the_power_together() {
        // 11 % of a third harmonic that flows back, a fifth of the current alone
        let v = wave(|a| 325.0 * (a + 0.7).sin() + 30.0 * (3.0 * a + 0.4).sin());
        let i = wave(|a| 2.0 * (a + 0.7 - 0.5).sin() - 1.0 * (3.0 * a + 0.4).sin() + 0.5 * (5.0 * a).sin());
        let of = |x: &[f64], about| Harmonics::of(x, RATE, 0.0, about).unwrap();
        let (hv, hi) = (of(&v, About::Guess(50.0)), of(&i, About::Told(50.0)));
        let p = by_order(&hv, &hi).unwrap();
        near(p[0].watts, 325.0 * 0.5_f64.cos(), 0.2);
        near(p[0].angle, 0.5_f64.to_degrees(), 0.1);
        near(p[2].watts, -15.0, 0.05);
        near(p[2].angle.abs(), 180.0, 0.5);
        near(p[4].watts, 0.0, 0.05);
        assert!(p[0].clear && p[2].clear);
        let all = Power::of(&v, &i, RATE, (0.0, 0.0), Some(50.0)).unwrap();
        near(p.iter().map(|o| o.watts).sum(), all.real, 0.3);
        // a current of another frequency has no power with it
        let other = of(&wave(|a| (2.0 * a).sin()), About::Guess(100.0));
        assert!(by_order(&hv, &other).is_none());
    }
}
