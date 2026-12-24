//! Harmonic analysis of a record, as a power analyser does it: how much of each multiple of the
//! fundamental a signal is made of.
//!
//! The record is cut to a whole number of periods and compared with a sine of exactly k times the
//! fundamental for every order k. Over whole periods no harmonic reaches into another, so one
//! period on the screen is enough (the spectrum's window wants seven) and each level is that of
//! the line itself, not the top of a lobe. It takes the period to a fraction of a sample, and that
//! comes from the record itself: how far it has to be moved along to lie on itself again.

use std::f64::consts::{FRAC_PI_2, PI, SQRT_2, TAU};

use rustfft::num_complex::Complex64;

use crate::spectrum::Combine;

/// The highest order worked out, and the one THD goes up to.
pub const ORDERS: usize = 50;

/// One of the sines a periodic signal is made of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Harmonic {
    /// Its frequency in fundamentals.
    pub order: usize,
    pub freq: f64,
    /// RMS, in the unit of the signal.
    pub rms: f64,
    /// Degrees of its own period by which it is ahead where the fundamental rises through zero:
    /// sin(k·ω·t + phase) beside sin(ω·t). Above -180, up to 180.
    pub phase: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Harmonics {
    pub f0: f64,
    /// Whole periods it was worked out over.
    pub periods: usize,
    pub dc: f64,
    /// RMS of the signal over these periods, without its mean.
    pub rms: f64,
    /// A line lower than this may be noise, and its phase says nothing.
    pub floor: f64,
    /// The part of `floor` that is the same in every record: harmonics that come of the steps of
    /// the converter.
    steps: f64,
    /// Where the fundamental rises through zero for the first time, in seconds from the first
    /// sample.
    pub zero: f64,
    /// From the fundamental on, up to [`ORDERS`] or as far as the sample rate reaches.
    pub lines: Vec<Harmonic>,
}

/// Fewest samples to a period: the second harmonic has to be there at least.
const LEAST: f64 = 2.0 / 0.49;

/// What is known of the fundamental beforehand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum About {
    /// Measured, or the strongest line of the spectrum, which may be a harmonic of it.
    Guess(f64),
    /// Told: the mains, what the generator is set to. The signal may be off by up to 5 %.
    Told(f64),
}

/// Mean square of the difference between the record and itself moved along by `lag` samples, over
/// `count` pairs. These lie in the middle of the record whatever the lag, so that a little more is
/// the same as a little less.
fn apart(v: &[f64], lag: usize, count: usize) -> f64 {
    let from = (v.len() - lag - count) / 2;
    let (a, b) = (&v[from + lag..from + lag + count], &v[from..from + count]);
    let square = |(x, y): (&f64, &f64)| (x - y) * (x - y);
    // in eight sums side by side, which the compiler turns into vectors
    let ((whole_a, rest_a), (whole_b, rest_b)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let mut sums = [0.0; 8];
    for (x, y) in whole_a.iter().zip(whole_b) {
        for (s, pair) in sums.iter_mut().zip(x.iter().zip(y)) {
            *s += square(pair);
        }
    }
    let rest: f64 = rest_a.iter().zip(rest_b).map(square).sum();
    (sums.iter().sum::<f64>() + rest) / a.len() as f64
}

/// The lag within `reach` of `about` at which the record lies best on itself, to a fraction of a
/// sample, and how far apart the two are there. At least `overlap` samples have to lie on each
/// other. `spread` is what [`apart`] comes to for samples that have nothing to do with each other.
fn dip(v: &[f64], about: f64, reach: f64, overlap: f64, spread: f64) -> Option<(f64, f64)> {
    let most = v.len().checked_sub(overlap.ceil().max(8.0) as usize)?;
    let (lo, hi) = ((about - reach).floor().max(1.0) as usize, ((about + reach).ceil() as usize).min(most));
    if hi < lo + 2 {
        return None;
    }
    // (in steps only when it would take long: a record of the scope has 4000 samples)
    let step = ((hi - lo) * v.len() / 20_000_000).max(1);
    let d: Vec<f64> = (lo..=hi).step_by(step).map(|lag| apart(v, lag, v.len() - hi)).collect();
    let (at, least) = d.iter().copied().enumerate().min_by(|a, b| a.1.total_cmp(&b.1))?;
    // a parabola through the dip, as wide as it is down to half way, so that noise evens out
    let half = least + 0.5 * (spread - least).max(0.0);
    let left = d[..at].iter().rev().take_while(|x| **x < half).count();
    let right = d[at + 1..].iter().take_while(|x| **x < half).count();
    let wide = left.min(right).min((about / 16.0) as usize / step).max(1);
    let mut centre = at;
    let mut top = 0.0;
    for _ in 0..3 {
        let r = wide.min(centre).min(d.len() - 1 - centre);
        if r == 0 {
            // still falling at the end of the range: not a dip
            return None;
        }
        let (mut s0, mut s2, mut s4, mut y0, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for (k, y) in d[centre - r..=centre + r].iter().enumerate() {
            let x = k as f64 - r as f64;
            (s0, s2, s4) = (s0 + 1.0, s2 + x * x, s4 + x * x * x * x);
            (y0, y1, y2) = (y0 + y, y1 + x * y, y2 + x * x * y);
        }
        let bend = (s0 * y2 - s2 * y0) / (s0 * s4 - s2 * s2);
        top = if bend > 0.0 { (-0.5 * y1 / s2 / bend).clamp(-(r as f64), r as f64) } else { 0.0 };
        let to = (centre as f64 + top).round() as usize;
        if to == centre {
            break;
        }
        (centre, top) = (to, 0.0);
    }
    Some((lo as f64 + (centre as f64 + top) * step as f64, least))
}

/// The period of `v` in samples, and the mean square of the difference between periods where it
/// could be found out; `None` for a signal that does not repeat.
fn period(v: &[f64], about: f64, told: bool) -> Option<(f64, Option<f64>)> {
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let spread = 2.0 * v.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / n;
    if about.is_nan() || about < LEAST || spread.is_nan() || spread <= 0.0 {
        return None;
    }
    // A guess may be the period of a harmonic, or the time between crossings of which there are
    // several in a period: the whole signal repeats after a multiple of that. The shortest one
    // after which it is about as much itself as it gets, for a lag of whole samples: that may be
    // up to half a sample from where it should be.
    let (times, reach) = if told { (1, 0.05) } else { (12, 0.08) };
    let tries: Vec<(f64, f64)> = (1..=times)
        .map(|m| (m as f64 * about, (reach * m as f64 * about).min(0.4 * about)))
        .take_while(|(lag, _)| 1.3 * lag <= n)
        .filter_map(|(lag, reach)| dip(v, lag, reach.max(1.5), 0.3 * lag, spread))
        .collect();
    let best = tries.iter().map(|t| t.1).fold(f64::INFINITY, f64::min);
    let enough = (1.5 * best).max(0.02 * spread + 0.5 * apart(v, 1, v.len() - 1));
    let Some(&(mut t, mut off)) = tries.iter().find(|t| t.1 <= enough) else {
        // too short to see it repeat
        return Some((about, None));
    };
    if off > 0.5 * spread {
        return told.then_some((about, None));
    }
    // over more and more periods, up to two thirds of the record, which leaves noise the least say
    let most = (n * 2.0 / 3.0 / t).floor();
    let mut m = 1.0;
    while m < most {
        m = (2.0 * m).min(most);
        match dip(v, m * t, (t / 8.0).max(1.5), n / 4.0, spread) {
            Some((lag, d)) if d <= 0.5 * spread => (t, off) = (lag / m, d),
            _ => break,
        }
    }
    Some((t, Some(off)))
}

/// An angle in degrees, above -180 and up to 180.
fn wrapped(degrees: f64) -> f64 {
    let a = degrees.rem_euclid(360.0);
    if a > 180.0 { a - 360.0 } else { a }
}

/// The highest harmonic that rounding to steps of `lsb` gives a pure sine of this `amplitude`
/// (99 of 100 are lower): a quarter of a step at an amplitude of one, and less by the root of it.
/// `noise`, a variance with that of the rounding in it, blurs the steps.
fn steps_line(amplitude: f64, lsb: f64, noise: f64) -> f64 {
    if !(lsb > 0.0 && amplitude > 0.0) {
        return 0.0;
    }
    let own = (noise / (lsb * lsb) - 1.0 / 12.0).max(0.0);
    0.25 * lsb * (lsb / amplitude).sqrt().min(1.0) * (-2.0 * PI * PI * own).exp()
}

impl Harmonics {
    /// The harmonics of `volts`, sampled at `rate` in steps of `lsb` (0 when these are not known).
    /// `None` when the record does not hold a whole period, or does not repeat at all.
    pub fn of(volts: &[f64], rate: f64, lsb: f64, about: About) -> Option<Harmonics> {
        let n = volts.len();
        let (f, told) = match about {
            About::Guess(f) => (f, false),
            About::Told(f) => (f, true),
        };
        if n < 16 || !(rate > 0.0 && f > 0.0) {
            return None;
        }
        let (t, off) = period(volts, rate / f, told)?;
        let periods = ((n as f64 + 0.5) / t).floor();
        let orders = ((0.49 * t).floor() as usize).min(ORDERS);
        if periods < 1.0 || t < LEAST {
            return None;
        }
        // the whole periods end between two samples: the trapezoids of an integral, the last one
        // narrower, up to the first sample come round again
        let len = (periods * t).min(n as f64);
        let last = len.floor() as usize;
        let ends = if last == n { 1.0 } else { (1.0 + len.fract()) / 2.0 };
        let v = &volts[..(last + 1).min(n)];
        let weight = |i: usize| if i == 0 || i == last { ends } else { 1.0 };
        let mean_of = |f: &dyn Fn(f64) -> f64| v.iter().enumerate().map(|(i, x)| weight(i) * f(*x)).sum::<f64>() / len;
        let dc = mean_of(&|x| x);
        let rms = mean_of(&|x| (x - dc) * (x - dc)).sqrt();

        let turn = -TAU / t;
        let once: Vec<Complex64> = (0..v.len()).map(|i| Complex64::from_polar(1.0, turn * i as f64)).collect();
        let mut turned: Vec<Complex64> = v.iter().enumerate().map(|(i, x)| Complex64::from(weight(i) * (x - dc))).collect();
        let sums: Vec<Complex64> = (0..orders)
            .map(|_| {
                let mut sum = Complex64::default();
                for (z, o) in turned.iter_mut().zip(&once) {
                    *z *= o;
                    sum += *z;
                }
                sum * (SQRT_2 / len)
            })
            .collect();
        // sin(k·ω·t + angle), with t from the first sample
        let angle = |z: &Complex64| z.arg() + FRAC_PI_2;
        let first = angle(&sums[0]);
        let lines: Vec<Harmonic> = sums
            .iter()
            .enumerate()
            .map(|(i, z)| {
                let k = (i + 1) as f64;
                let phase = if i == 0 { 0.0 } else { wrapped((angle(z) - k * first).to_degrees()) };
                Harmonic { order: i + 1, freq: k * rate / t, rms: z.norm(), phase }
            })
            .collect();
        // what is left is noise, and harmonics beyond the last one; how much one period differs
        // from the next is noise alone
        let left = (rms * rms - lines.iter().map(|l| l.rms * l.rms).sum::<f64>()).max(0.0);
        let noise = off.map_or(left, |d| left.min(d / 2.0));
        let steps = steps_line(SQRT_2 * lines[0].rms, lsb.max(0.0), noise);
        let floor = 3.0 * (2.0 * noise / len).sqrt() + steps.max(0.05 * lsb);
        let h = Harmonics { f0: rate / t, periods: periods as usize, dc, rms, floor, steps, zero: (-first).rem_euclid(TAU) / TAU * t / rate, lines };
        // (told a fundamental, noise is taken apart as well)
        h.is_clear(h.base()).then_some(h)
    }

    pub fn line(&self, order: usize) -> Option<&Harmonic> {
        self.lines.get(order.checked_sub(1)?)
    }

    /// What the levels are shares of: the fundamental, or the strongest line where there is as
    /// good as no fundamental (a rectified mains voltage has none at 50 Hz).
    pub fn base(&self) -> &Harmonic {
        let top = self.lines.iter().max_by(|a, b| a.rms.total_cmp(&b.rms)).unwrap_or(&self.lines[0]);
        if self.lines[0].rms >= 0.01 * top.rms { &self.lines[0] } else { top }
    }

    /// The level of `line` as a share of [`Harmonics::base`].
    pub fn share(&self, line: &Harmonic) -> f64 {
        line.rms / self.base().rms
    }

    /// Stands clear of the noise.
    pub fn is_clear(&self, line: &Harmonic) -> bool {
        line.rms > self.floor
    }

    /// All harmonics from the second on together.
    fn distorting(&self) -> f64 {
        self.lines[1..].iter().map(|l| l.rms * l.rms).sum::<f64>().sqrt()
    }

    /// Total harmonic distortion over the fundamental; none without one.
    pub fn thd(&self) -> Option<f64> {
        (self.base().order == 1).then(|| self.distorting() / self.lines[0].rms)
    }

    /// The same with the harmonics up to `last` alone.
    pub fn thd_to(&self, last: usize) -> Option<f64> {
        let sum: f64 = self.lines.iter().take(last).skip(1).map(|l| l.rms * l.rms).sum();
        (self.base().order == 1).then(|| sum.sqrt() / self.lines[0].rms)
    }

    /// No harmonic stands clear of the noise: the distortion is somewhere below what
    /// [`Harmonics::thd`] makes of it.
    pub fn is_pure(&self) -> bool {
        !self.lines[1..].iter().any(|l| self.is_clear(l))
    }

    /// The same over the RMS of all harmonics with the fundamental, which never exceeds 1.
    pub fn thd_r(&self) -> f64 {
        let d = self.distorting();
        d / self.lines[0].rms.hypot(d)
    }

    /// The signal put together again from its mean and the harmonics up to `orders`, at `t`
    /// seconds from the first sample.
    pub fn at(&self, t: f64, orders: usize) -> f64 {
        let turn = TAU * self.f0 * (t - self.zero);
        self.dc + self.lines.iter().take(orders).map(|l| SQRT_2 * l.rms * (l.order as f64 * turn + l.phase * PI / 180.0).sin()).sum::<f64>()
    }
}

/// Running combination of the harmonics of several records: the mean of the last ones, or the
/// most there was of each. Phases count from the fundamental, wherever a record starts, so the
/// lines are averaged with them: what is noise goes, what belongs to the signal stays.
#[derive(Debug, Clone, Default)]
pub struct Averager {
    held: Option<Harmonics>,
    count: usize,
}

impl Averager {
    pub fn reset(&mut self) {
        *self = Averager::default();
    }

    /// The combination as it stands.
    pub fn last(&self) -> Option<&Harmonics> {
        self.held.as_ref()
    }

    /// Adds `h` and returns the combined harmonics.
    pub fn push(&mut self, h: &Harmonics, mode: Combine) -> Harmonics {
        // another signal starts anew
        let was = self.held.take().filter(|w| (w.f0 / h.f0 - 1.0).abs() < 0.03);
        self.count = if was.is_some() { self.count + 1 } else { 1 };
        let mut out = h.clone();
        if let Some(was) = was {
            let pairs = out.lines.iter_mut().zip(&was.lines);
            match mode {
                Combine::Off => {}
                Combine::Average(n) => {
                    let k = 1.0 / self.count.min(n.max(1)) as f64;
                    let between = |new: f64, old: f64| old + (new - old) * k;
                    let point = |l: &Harmonic| Complex64::from_polar(l.rms, l.phase.to_radians());
                    for (l, old) in pairs {
                        let z = point(old) * (1.0 - k) + point(l) * k;
                        (l.rms, l.phase) = (z.norm(), wrapped(z.arg().to_degrees()));
                    }
                    (out.f0, out.dc) = (between(h.f0, was.f0), between(h.dc, was.dc));
                    out.rms = between(h.rms * h.rms, was.rms * was.rms).sqrt();
                    out.floor = h.steps + (h.floor - h.steps) * k.sqrt();
                    out.lines.iter_mut().for_each(|l| l.freq = l.order as f64 * out.f0);
                }
                Combine::PeakHold => {
                    for (l, old) in pairs.filter(|(l, old)| old.rms > l.rms) {
                        *l = Harmonic { freq: l.freq, ..*old };
                    }
                    out.rms = h.rms.max(was.rms);
                }
            }
        }
        self.held = Some(out.clone());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = 3850;
    const RATE: f64 = 1e6;

    /// A record of `f` (of the time in periods) with `period` samples to a period, from `start`
    /// periods on.
    fn record(n: usize, period: f64, start: f64, f: impl Fn(f64) -> f64) -> Vec<f64> {
        (0..n).map(|i| f(i as f64 / period + start)).collect()
    }

    fn sine(p: f64) -> f64 {
        (TAU * p).sin()
    }

    fn square(p: f64) -> f64 {
        if p.rem_euclid(1.0) < 0.5 { 1.0 } else { -1.0 }
    }

    fn triangle(p: f64) -> f64 {
        let p = (p + 0.25).rem_euclid(1.0);
        if p < 0.5 { 4.0 * p - 1.0 } else { 3.0 - 4.0 * p }
    }

    /// In the steps of the scope: 25 to a division, the signal 6 divisions high at ±1.
    fn in_steps(v: Vec<f64>) -> Vec<f64> {
        v.into_iter().map(|x| (x * 75.0).round() / 75.0).collect()
    }

    /// Noise of the given RMS, the same every time.
    fn noise(n: usize, rms: f64) -> Vec<f64> {
        let mut s = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) as f64 / (1u64 << 53) as f64
        };
        (0..n).map(|_| rms * (-2.0 * next().max(1e-300).ln()).sqrt() * (TAU * next()).cos()).collect()
    }

    /// The harmonics of a record with `period` samples to a period, the guess `off` by some percent.
    fn guessed(v: &[f64], period: f64, off: f64) -> Harmonics {
        Harmonics::of(v, RATE, 0.0, About::Guess(RATE / period * (1.0 + off / 100.0))).unwrap()
    }

    #[test]
    fn a_square_wave_has_its_odd_harmonics() {
        // three periods and a bit on the screen, in the scope's steps
        let v = in_steps(record(N, 1250.0, 0.13, square));
        let h = guessed(&v, 1250.0, 1.0);
        assert_eq!((h.periods, h.lines.len()), (3, 50));
        assert!((h.f0 - 800.0).abs() < 0.2, "{}", h.f0);
        assert!((h.lines[0].rms - 4.0 / PI / SQRT_2).abs() < 1e-3, "{:?}", h.lines[0]);
        for l in &h.lines {
            let share = if l.order % 2 == 1 { 1.0 / l.order as f64 } else { 0.0 };
            assert!((h.share(l) - share).abs() < 1.5e-3, "{l:?}: {} not {share}", h.share(l));
            // they all rise with the fundamental (the edges lie up to half a sample off)
            assert!(l.order % 2 == 0 || l.phase.abs() < 1.0 + 0.2 * l.order as f64, "{l:?}");
        }
        let want = (1..25).map(|k| 1.0 / (2 * k + 1) as f64).map(|x: f64| x * x).sum::<f64>().sqrt();
        assert!((h.thd().unwrap() - want).abs() < 2e-3 && (want - 0.473).abs() < 1e-3, "{:?} {want}", h.thd());
        assert!((h.thd_r() - want / (1.0 + want * want).sqrt()).abs() < 2e-3);
        assert!((h.rms - 1.0).abs() < 1e-3 && h.dc.abs() < 2e-3, "{} {}", h.rms, h.dc);
    }

    #[test]
    fn a_sine_has_none_whatever_part_of_a_period_the_record_ends_at() {
        for periods in [1.45, 1.9, 2.0, 2.31, 3.5, 6.77, 20.1, 77.7, 190.3, 400.9] {
            for start in [0.0, 0.3, 0.71] {
                let p = N as f64 / periods;
                let h = guessed(&record(N, p, start, sine), p, 2.0);
                assert!((h.f0 * p / RATE - 1.0).abs() < 2e-5, "{periods} periods: {} of the frequency", h.f0 * p / RATE);
                assert!((h.lines[0].rms * SQRT_2 - 1.0).abs() < 1e-4, "{periods} periods: {:?}", h.lines[0]);
                let most = h.lines[1..].iter().map(|l| h.share(l)).fold(0.0, f64::max);
                assert!(most < 2e-4, "{periods} periods from {start}: {most}");
                assert_eq!(h.periods, periods as usize);
                // the fundamental rises through zero where it is said to: a hundredth of a sample
                assert!((sine(h.zero * RATE / p + start)).abs() < 0.01 * TAU / p, "{}", h.zero);
            }
        }
    }

    #[test]
    fn phases_count_from_the_fundamental() {
        // a triangle: 1/k², every other one upside down
        for start in [0.0, 0.2, 0.55, 0.9] {
            let h = guessed(&record(N, 1111.3, start, triangle), 1111.3, -1.0);
            for l in h.lines.iter().filter(|l| l.order % 2 == 1 && l.order < 20) {
                assert!((h.share(l) * (l.order * l.order) as f64 - 1.0).abs() < 0.02, "{l:?}");
                let turned = l.order % 4 == 3;
                assert!((wrapped(l.phase - if turned { 180.0 } else { 0.0 })).abs() < 2.0, "from {start}: {l:?}");
            }
        }
        // a third harmonic 40° ahead, wherever the record starts
        for start in [0.0, 0.37, 0.81] {
            let v = record(N, 700.0, start, |p| sine(p) + 0.2 * sine(3.0 * p + 40.0 / 360.0) + 0.1 * sine(5.0 * p - 0.25));
            let h = guessed(&v, 700.0, 0.0);
            let of = |k: usize| (h.share(&h.lines[k - 1]), h.lines[k - 1].phase);
            assert!((of(3).0 - 0.2).abs() < 1e-3 && (of(3).1 - 40.0).abs() < 0.2, "{:?}", of(3));
            assert!((of(5).0 - 0.1).abs() < 1e-3 && (of(5).1 + 90.0).abs() < 0.3, "{:?}", of(5));
        }
        assert_eq!([wrapped(180.0), wrapped(-180.0), wrapped(540.0), wrapped(-190.0), wrapped(0.0)], [180.0, 180.0, 180.0, 170.0, 0.0]);
    }

    #[test]
    fn a_guess_at_a_harmonic_finds_the_fundamental() {
        // the third is the strongest; the zero crossings and the spectrum both tell its frequency
        let v = record(N, 900.0, 0.1, |p| 0.4 * sine(p) + sine(3.0 * p) + 0.3 * sine(5.0 * p + 0.2));
        for guess in [3.0, 1.0] {
            let h = Harmonics::of(&v, RATE, 0.0, About::Guess(guess * RATE / 900.0)).unwrap();
            assert!((h.f0 * 900.0 / RATE - 1.0).abs() < 1e-4, "{guess}: {}", h.f0);
            assert!((h.share(&h.lines[2]) - 2.5).abs() < 1e-2, "{:?}", h.lines[2]);
        }
        // a small difference between one period and the next is not another fundamental
        let v = record(N, 400.0, 0.1, |p| sine(p) + 0.03 * sine(p / 2.0));
        assert!((guessed(&v, 400.0, 0.5).f0 * 400.0 / RATE - 1.0).abs() < 1e-4);
        // rectified mains told to be of 50 Hz: nothing there, so the second stands in for it
        let v = record(N, 1500.0, 0.1, |p| sine(p).abs());
        let h = Harmonics::of(&v, RATE, 0.0, About::Told(RATE / 1500.0)).unwrap();
        assert!((h.f0 * 1500.0 / RATE - 1.0).abs() < 1e-3, "{}", h.f0);
        assert_eq!((h.base().order, h.thd()), (2, None));
        assert!((h.dc - 2.0 / PI).abs() < 1e-3 && (h.share(&h.lines[3]) - 0.2).abs() < 2e-3, "{} {:?}", h.dc, h.lines[3]);
        // left to find it, the program takes the rate at which it repeats
        let h = guessed(&v, 750.0, 0.0);
        assert_eq!(h.base().order, 1);
        assert!((h.f0 * 750.0 / RATE - 1.0).abs() < 1e-4 && (h.thd().unwrap() - 0.226).abs() < 0.005, "{} {:?}", h.f0, h.thd());
    }

    #[test]
    fn one_period_is_enough_when_the_fundamental_is_told() {
        let whole = record(N, 3500.0, 0.2, square);
        let h = Harmonics::of(&whole, RATE, 0.0, About::Told(RATE / 3500.0)).unwrap();
        assert_eq!(h.periods, 1);
        assert!((h.share(&h.lines[2]) - 1.0 / 3.0).abs() < 2e-3 && h.share(&h.lines[1]) < 1e-3, "{:?}", &h.lines[..3]);
        // less than one: nothing to tell
        assert_eq!(Harmonics::of(&whole, RATE, 0.0, About::Told(RATE / 4000.0)), None);
        // told a little wrong, the signal has the last word where it repeats...
        let v = record(N, 1000.0, 0.2, square);
        assert!((Harmonics::of(&v, RATE, 0.0, About::Told(1030.0)).unwrap().f0 - 1000.0).abs() < 0.3);
        // ...but one that does not at anything like it is taken apart as told
        assert_eq!(Harmonics::of(&v, RATE, 0.0, About::Told(1400.0)).unwrap().f0, 1400.0);
        // where there is nothing but noise there are no harmonics, told or not
        assert_eq!(Harmonics::of(&noise(N, 1.0), RATE, 0.0, About::Told(1000.0)), None);
        // a record that ends with the last sample of its period
        let v = record(4000, 1000.0, 0.0, |p| sine(p) + 0.1 * sine(2.0 * p));
        let h = guessed(&v, 1000.0, 0.0);
        assert!(h.periods == 4 && (h.share(&h.lines[1]) - 0.1).abs() < 1e-4, "{} {:?}", h.periods, h.lines[1]);
    }

    #[test]
    fn noise_and_steps_stay_below_the_floor() {
        // a clean sine in the scope's steps, and with noise of 2 % of its height
        for (rms, most) in [(0.0, 1.5e-3), (0.02, 3e-3)] {
            let v: Vec<f64> = record(N, 1234.5, 0.4, sine).iter().zip(noise(N, rms)).map(|(a, b)| a + b).collect();
            let h = Harmonics::of(&in_steps(v), RATE, 1.0 / 75.0, About::Guess(1.015 * RATE / 1234.5)).unwrap();
            assert!((h.f0 * 1234.5 / RATE - 1.0).abs() < 5e-4, "{}", h.f0 * 1234.5 / RATE);
            let high = h.lines[1..].iter().map(|l| h.share(l)).fold(0.0, f64::max);
            assert!(high < most, "noise {rms}: {high}");
            assert!(h.lines[1..].iter().filter(|l| h.is_clear(l)).count() <= 1, "{:?}", h.lines);
            assert!(h.is_clear(&h.lines[0]) && h.share(&Harmonic { rms: h.floor, ..h.lines[1] }) < 4e-3, "{}", h.floor);
        }
        // a second harmonic that goes under in it leaves the sine a pure one
        for (second, pure) in [(0.0, true), (0.0005, true), (0.01, false), (0.1, false)] {
            let f = |p: f64| sine(p) + second * sine(2.0 * p);
            let v: Vec<f64> = record(N, 1234.5, 0.4, f).iter().zip(noise(N, 0.02)).map(|(a, b)| a + b).collect();
            let h = guessed(&v, 1234.5, 5.0);
            assert_eq!(h.is_pure(), pure, "{second}: {:?}, floor {}", h.lines[1], h.floor);
            // (the noise of a line is 6e-4 of the fundamental)
            assert!(h.thd().unwrap() > second - 2e-3, "{second}: {:?}", h.thd());
        }
        // as strong as the signal: the period still comes out
        let v: Vec<f64> = record(N, 240.0, 0.4, square).iter().zip(noise(N, 0.7)).map(|(a, b)| a + b).collect();
        let h = guessed(&v, 240.0, 2.0);
        assert!(!h.is_pure());
        assert!((h.f0 * 240.0 / RATE - 1.0).abs() < 3e-3, "{}", h.f0 * 240.0 / RATE);
        assert!((h.share(&h.lines[2]) - 1.0 / 3.0).abs() < 0.06, "{:?}", h.lines[2]);
        // noise alone has no harmonics, nor has a flat line
        for guess in [500.0, 5e3, 50e3] {
            assert_eq!(Harmonics::of(&noise(N, 1.0), RATE, 0.0, About::Guess(guess)), None, "{guess}");
        }
        assert_eq!(Harmonics::of(&[1.0; N], RATE, 0.0, About::Guess(1e3)), None);
        assert_eq!(Harmonics::of(&[1.0; N], RATE, 0.0, About::Told(1e3)), None);
        // nor a record of a handful of samples to a period
        assert_eq!(Harmonics::of(&record(N, 3.7, 0.0, sine), RATE, 0.0, About::Guess(RATE / 3.7)), None);
    }

    #[test]
    fn the_steps_of_the_converter_are_not_taken_for_harmonics() {
        // sines of 2 to 50 steps, with little noise and with none
        for amplitude in [2.0, 5.0, 12.0, 50.0] {
            for rms in [0.0, 0.15] {
                let mut wrong = 0;
                let mut mean = Averager::default();
                let noise = noise(N, rms);
                for i in 0..6 {
                    let x = i as f64 * 0.618_034;
                    let period = 1100.0 + 180.0 * (3.0 * x).fract();
                    let v = record(N, period, x, |p| amplitude * sine(p) + 0.37);
                    let v: Vec<f64> = v.iter().zip(noise.iter().cycle().skip(131 * i)).map(|(a, b)| (a + b).round()).collect();
                    let h = Harmonics::of(&v, RATE, 1.0, About::Guess(RATE / period)).unwrap();
                    wrong += usize::from(!h.is_pure());
                    let h = Harmonics { f0: 1000.0, ..h };
                    wrong += usize::from(!mean.push(&h, Combine::Average(16)).is_pure());
                }
                assert!(wrong <= 1, "{amplitude} steps, noise of {rms}: {wrong} of 12");
            }
        }
        // where the steps are not known there is nothing to say about them
        assert_eq!(steps_line(1.0, 0.0, 0.1), 0.0);
    }

    #[test]
    fn as_many_as_the_sample_rate_holds() {
        let v = record(N, 40.0, 0.0, square);
        let h = guessed(&v, 40.0, 0.4);
        assert_eq!(h.lines.len(), 19);
        assert!(h.lines.iter().all(|l| l.freq < RATE / 2.0));
        assert!((h.lines[18].freq - 19.0 * h.f0).abs() < 1e-6);
        // where a period is a few samples long it is still that, and not several of them that
        // happen to be a whole number of samples
        for period in [4.3, 5.4, 7.3, 9.6, 12.7, 25.2] {
            for f in [sine, square, triangle] {
                let h = guessed(&record(N, period, 0.3, f), period, 1.0);
                assert!((h.f0 * period / RATE - 1.0).abs() < 1e-3, "{period} samples: {} of the frequency", h.f0 * period / RATE);
                assert_eq!(h.lines.len(), (0.49 * period) as usize);
            }
        }
    }

    #[test]
    fn put_together_again_they_are_the_signal() {
        let f = |p: f64| 0.7 + sine(p) + 0.4 * sine(3.0 * p + 0.3) + 0.2 * sine(6.0 * p + 0.8);
        let h = guessed(&record(N, 800.0, 0.35, f), 800.0, 1.0);
        for i in (0..N).step_by(97) {
            let (got, want) = (h.at(i as f64 / RATE, 50), f(i as f64 / 800.0 + 0.35));
            assert!((got - want).abs() < 5e-3, "{i}: {got} not {want}");
        }
        // the fundamental and the mean alone
        assert!((h.at(h.zero, 1) - h.dc).abs() < 1e-9 && (h.dc - 0.7).abs() < 1e-3);
    }

    #[test]
    fn averaged_the_noise_goes_and_the_signal_stays() {
        let of = |k: usize, period: f64| {
            // each record starts elsewhere
            let v = record(N, period, 0.17 * k as f64, |p| sine(p) + 0.05 * sine(3.0 * p + 0.2));
            let noise = noise(N * (k + 1), 0.1);
            guessed(&v.iter().zip(&noise[N * k..]).map(|(a, b)| a + b).collect::<Vec<_>>(), period, 0.0)
        };
        let mut a = Averager::default();
        let mut h = of(0, 600.0);
        let alone = h.lines[3..].iter().map(|l| h.share(l)).fold(0.0, f64::max);
        for k in 0..16 {
            h = a.push(&of(k, 600.0), Combine::Average(16));
        }
        let left = h.lines[3..].iter().map(|l| h.share(l)).fold(0.0, f64::max);
        assert!(left < 0.5 * alone, "{left} of {alone}");
        assert!((h.share(&h.lines[2]) - 0.05).abs() < 3e-3 && (h.lines[2].phase - 72.0).abs() < 5.0, "{:?}", h.lines[2]);
        // another signal starts anew
        assert_eq!(a.push(&of(3, 700.0), Combine::Average(16)), of(3, 700.0));
        assert_eq!(a.last(), Some(&of(3, 700.0)));
        // the most there was of each
        let mut a = Averager::default();
        let (one, two) = (of(1, 600.0), of(2, 600.0));
        a.push(&one, Combine::PeakHold);
        let both = a.push(&two, Combine::PeakHold);
        for ((l, x), y) in both.lines.iter().zip(&one.lines).zip(&two.lines) {
            assert_eq!(l.rms, x.rms.max(y.rms));
        }
        a.reset();
        assert_eq!(a.last(), None);
    }
}
