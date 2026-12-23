//! Spectrum of a record: windowed FFT scaled to RMS volts per bin, peaks, harmonic distortion and
//! noise figures, and the phase of a single tone.
//!
//! Scaling is amplitude-correct: a sine of amplitude A reads A/sqrt(2) Vrms at its peak bin for
//! every window, wherever it falls between the record's own bins: the record is padded with zeros,
//! which puts bins close enough together to hit the top of each peak. Power sums over several bins
//! are divided by the window's noise bandwidth, so tone and noise powers are both right.

use std::sync::Arc;

use rustfft::FftPlanner;
use rustfft::num_complex::Complex64;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Window {
    Rectangular,
    Hann,
    Hamming,
    BlackmanHarris,
    FlatTop,
}

impl Window {
    pub const ALL: [Window; 5] = [Window::Rectangular, Window::Hann, Window::Hamming, Window::BlackmanHarris, Window::FlatTop];

    pub fn label(self) -> &'static str {
        match self {
            Window::Rectangular => "Rectangular",
            Window::Hann => "Hann",
            Window::Hamming => "Hamming",
            Window::BlackmanHarris => "Blackman-Harris",
            Window::FlatTop => "Flat top",
        }
    }

    /// All of them are a mean and a few cosines, with every other sign turned.
    fn terms(self) -> &'static [f64] {
        match self {
            Window::Rectangular => &[1.0],
            Window::Hann => &[0.5, -0.5],
            Window::Hamming => &[0.54, -0.46],
            Window::BlackmanHarris => &[0.35875, -0.48829, 0.14128, -0.01168],
            // HFT-style 5-term flat top (as in common instrument software)
            Window::FlatTop => &[0.21557895, -0.41663158, 0.277263158, -0.083578947, 0.006947368],
        }
    }

    pub fn coefficients(self, n: usize) -> Vec<f64> {
        let turn = std::f64::consts::TAU / n as f64;
        (0..n).map(|i| self.terms().iter().enumerate().map(|(k, a)| a * (k as f64 * turn * i as f64).cos()).sum()).collect()
    }

    /// How high the side lobes of a line may stand `d` bins of the unpadded record away from it,
    /// beyond its main lobe, as a share of the line.
    fn side_lobe(self, d: f64) -> f64 {
        let a = self.terms();
        let sum: f64 = a.iter().enumerate().map(|(k, a)| a * d / (d * d - (k * k) as f64)).sum();
        (sum / (std::f64::consts::PI * a[0])).abs()
    }

    /// Half width of the main lobe in bins of the unpadded record.
    pub fn lobe(self) -> f64 {
        match self {
            Window::Rectangular => 1.0,
            Window::Hann | Window::Hamming => 2.0,
            Window::BlackmanHarris => 4.0,
            Window::FlatTop => 5.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spectrum {
    /// Bin spacing in Hz (of the zero-padded transform; `resolution` is the record's own).
    pub df: f64,
    /// RMS volts per bin, bins 0..=N/2.
    pub vrms: Vec<f64>,
    pub window: Window,
    /// Resolution bandwidth: the window's equivalent noise bandwidth in Hz.
    pub rbw: f64,
    /// Padded bins per record bin.
    oversample: f64,
    /// Equivalent noise bandwidth in padded bins.
    enbw_bins: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Peak {
    pub freq: f64,
    pub vrms: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Distortion {
    pub f0: f64,
    /// Fundamental, RMS volts.
    pub fundamental: f64,
    /// Harmonics 2..=n found below Nyquist.
    pub harmonics: usize,
    /// Total harmonic distortion as a ratio (multiply by 100 for percent).
    pub thd: f64,
    pub snr_db: f64,
    pub sinad_db: f64,
    pub enob: f64,
    /// Harmonics plus noise over the fundamental, as a ratio.
    pub thd_n: f64,
    /// Fundamental over the strongest other component (harmonic or not), in dB.
    pub sfdr_db: f64,
    /// RMS volts of harmonics 2, 3, ... in order.
    pub harmonic_levels: Vec<f64>,
}

pub fn db(vrms: f64) -> f64 {
    20.0 * vrms.max(1e-12).log10()
}

thread_local! {
    static PLANNER: std::cell::RefCell<FftPlanner<f64>> = std::cell::RefCell::new(FftPlanner::new());
}

fn fft(buf: &mut [Complex64]) {
    let plan: Arc<dyn rustfft::Fft<f64>> = PLANNER.with(|p| p.borrow_mut().plan_fft_forward(buf.len()));
    plan.process(buf);
}

/// Records are padded with zeros to this many times their length. Without, a tone half way
/// between two bins reads 1.4 dB low with the Hann window and 3.9 dB with the rectangular one, and
/// a close look at a few peaks shows corners instead of lobes. The narrowest lobes, between the
/// peaks, get 16 points.
const PADDED: usize = 16;
/// Padding stops at this length: long records have bins enough.
const PADDED_MAX: usize = 1 << 16;

impl Spectrum {
    /// Spectrum of `volts` sampled at `sample_rate`, mean removed, zero-padded to a power of two.
    pub fn compute(volts: &[f64], sample_rate: f64, window: Window) -> Option<Spectrum> {
        let n = volts.len();
        if n < 16 || sample_rate.is_nan() || sample_rate <= 0.0 {
            return None;
        }
        let w = window.coefficients(n);
        let wsum: f64 = w.iter().sum();
        let w2sum: f64 = w.iter().map(|x| x * x).sum();
        // the mean as the window weighs it: the plain mean of a sine that ends part-way through a
        // period is not zero, and taking it off would put a line at DC that is not in the signal
        let mean = volts.iter().zip(&w).map(|(v, w)| v * w).sum::<f64>() / wsum;
        let base = n.next_power_of_two();
        let nfft = base.max((base * PADDED).min(PADDED_MAX));
        let mut buf = vec![Complex64::new(0.0, 0.0); nfft];
        for (i, (&v, &wi)) in volts.iter().zip(&w).enumerate() {
            buf[i] = Complex64::new((v - mean) * wi, 0.0);
        }
        fft(&mut buf);
        let half = nfft / 2;
        let mut vrms: Vec<f64> = buf[..=half].iter().map(|c| std::f64::consts::SQRT_2 * c.norm() / wsum).collect();
        vrms[0] = mean.abs();
        let oversample = nfft as f64 / n as f64;
        let enbw = n as f64 * w2sum / (wsum * wsum);
        Some(Spectrum { df: sample_rate / nfft as f64, vrms, window, rbw: enbw * sample_rate / n as f64, oversample, enbw_bins: enbw * oversample })
    }

    pub fn len(&self) -> usize {
        self.vrms.len()
    }

    pub fn is_empty(&self) -> bool {
        self.vrms.is_empty()
    }

    pub fn nyquist(&self) -> f64 {
        self.df * (self.vrms.len() - 1) as f64
    }

    /// How far apart two of the record's own bins are, in Hz: one over its length.
    pub fn resolution(&self) -> f64 {
        self.df * self.oversample
    }

    fn lobe_bins(&self) -> usize {
        ((self.window.lobe() + 1.0) * self.oversample).ceil() as usize
    }

    /// Bins skipped at the bottom when looking for tones. The mean is removed before the
    /// transform, so only the record's first two bins carry leftover DC.
    fn dc_bins(&self) -> usize {
        (2.0 * self.oversample).ceil() as usize
    }

    /// Power (V²) in bins `range`, corrected for the window's noise bandwidth.
    fn power(&self, range: std::ops::Range<usize>) -> f64 {
        let r = range.start.min(self.vrms.len())..range.end.min(self.vrms.len());
        self.vrms[r].iter().map(|v| v * v).sum::<f64>() / self.enbw_bins
    }

    /// Frequency and level of the local maximum at bin `i`: the top of the parabola through it
    /// and its neighbours (in dB). A flat-top lobe has no top to speak of: its frequency is
    /// half way between the points 3 dB down on either side.
    fn refine(&self, i: usize) -> Peak {
        let level = self.vrms[i];
        if i == 0 || i + 1 >= self.vrms.len() {
            return Peak { freq: i as f64 * self.df, vrms: level };
        }
        let (a, b, c) = (db(self.vrms[i - 1]), db(level), db(self.vrms[i + 1]));
        let den = a - 2.0 * b + c;
        let p = if den.abs() > 1e-12 { (0.5 * (a - c) / den).clamp(-0.5, 0.5) } else { 0.0 };
        let mut at = i as f64 + p;
        if self.window == Window::FlatTop {
            let half = level * std::f64::consts::FRAC_1_SQRT_2;
            let reach = self.lobe_bins();
            // where the level falls through `half`, between two bins
            let cross = |inner: usize, outer: usize| {
                let (hi, lo) = (self.vrms[inner], self.vrms[outer]);
                inner as f64 + (outer as f64 - inner as f64) * (hi - half) / (hi - lo).max(1e-30)
            };
            let below = (i.saturating_sub(reach)..i).rev().find(|&j| self.vrms[j] < half).map(|j| cross(j + 1, j));
            let above = (i + 1..(i + reach).min(self.vrms.len())).find(|&j| self.vrms[j] < half).map(|j| cross(j - 1, j));
            if let (Some(l), Some(r)) = (below, above) {
                at = (l + r) / 2.0;
            }
        }
        Peak { freq: at * self.df, vrms: level * 10f64.powf(-0.25 * (a - c) * p / 20.0) }
    }

    /// Up to `max` peaks, strongest first, at least `min_db` dBV and one main lobe apart. What may
    /// be a side lobe of stronger ones is not among them.
    pub fn peaks(&self, max: usize, min_db: f64) -> Vec<Peak> {
        let lobe = self.lobe_bins();
        let least = 10f64.powf(min_db / 20.0);
        let mut cands: Vec<usize> = (self.dc_bins().max(1)..self.vrms.len().saturating_sub(1))
            .filter(|&i| self.vrms[i] >= least && self.vrms[i] >= self.vrms[i - 1] && self.vrms[i] > self.vrms[i + 1])
            .collect();
        cands.sort_by(|&a, &b| self.vrms[b].total_cmp(&self.vrms[a]));
        let mut out: Vec<(usize, Peak)> = Vec::new();
        for i in cands {
            if out.len() >= max {
                break;
            }
            // (each line has another one mirrored at 0 Hz)
            let side = |p: &Peak| {
                let (x, at) = (i as f64, p.freq / self.df);
                p.vrms * (self.window.side_lobe((x - at).abs() / self.oversample) + self.window.side_lobe((x + at) / self.oversample))
            };
            let apart = out.iter().all(|&(j, _)| i.abs_diff(j) > lobe);
            if apart && self.vrms[i] > 1.25 * out.iter().map(|(_, p)| side(p)).sum::<f64>() {
                out.push((i, self.refine(i)));
            }
        }
        out.into_iter().map(|(_, p)| p).collect()
    }

    /// The strongest peak, when it stands clear of the noise: 20 dB over the spectrum's median
    /// level (the strongest bin of white noise reaches 10 to 13 dB).
    pub fn tone(&self) -> Option<Peak> {
        let top = self.peaks(1, -200.0).pop()?;
        let mut levels = self.vrms.clone();
        let middle = levels.len() / 2;
        let (_, median, _) = levels.select_nth_unstable_by(middle, f64::total_cmp);
        (top.vrms > 10.0 * *median).then_some(top)
    }

    /// Periods of the fundamental the record must hold for `distortion`: fewer, and the window's
    /// lobes of neighbouring harmonics run into each other.
    pub fn min_periods(&self) -> usize {
        ((2 * self.lobe_bins() + 1) as f64 / self.oversample).ceil() as usize
    }

    /// THD over harmonics 2..=10, SNR, SINAD and ENOB of the fundamental near `f0`, or of the
    /// strongest peak when nothing says which line that is (a harmonic can be stronger than its
    /// fundamental). `None` without a tone, or when it is too close to DC to separate its
    /// harmonics (`min_periods`).
    pub fn distortion(&self, f0: Option<f64>) -> Option<Distortion> {
        let lobe = self.lobe_bins();
        let n = self.vrms.len();
        if n < 4 * lobe {
            return None;
        }
        let dc = self.dc_bins();
        let around = |k: usize| k.saturating_sub(lobe)..(k + lobe + 1);
        let near = f0.map_or(dc..n, |f| {
            let r = around((f / self.df).round() as usize);
            r.start.max(dc)..r.end.min(n)
        });
        let k0 = near.max_by(|&a, &b| self.vrms[a].total_cmp(&self.vrms[b]))?;
        let f0 = self.refine(k0).freq;
        if f0 < (2 * lobe + 1) as f64 * self.df {
            return None;
        }
        let p1 = self.power(around(k0));
        if p1 <= 0.0 {
            return None;
        }
        let mut used: Vec<std::ops::Range<usize>> = vec![0..dc, around(k0)];
        let mut ph = 0.0;
        let mut harmonics = 0;
        let mut harmonic_levels = Vec::new();
        for m in 2..=10 {
            let center = m as f64 * f0 / self.df;
            if center + lobe as f64 >= n as f64 {
                break;
            }
            let c = center.round() as usize;
            // the harmonic's own maximum near where it should be, outside the lobes already counted
            let k =
                (c.saturating_sub(lobe)..(c + lobe + 1).min(n)).filter(|i| !used.iter().any(|r| r.contains(i))).max_by(|&a, &b| self.vrms[a].total_cmp(&self.vrms[b]))?;
            let p = self.power(around(k));
            ph += p;
            harmonic_levels.push(p.sqrt());
            used.push(around(k));
            harmonics += 1;
        }
        let total = self.power(dc..n);
        let in_used = |i: usize| used.iter().any(|r| r.contains(&i));
        let noise: f64 = (dc..n).filter(|&i| !in_used(i)).map(|i| self.vrms[i] * self.vrms[i]).sum::<f64>() / self.enbw_bins;
        let noise = noise.max(1e-30).min(total);
        let sinad_db = 10.0 * (p1 / (noise + ph).max(1e-30)).log10();
        let fundamental_lobe = around(k0);
        // band powers, not bin peaks: the result does not depend on where the tones fall between bins
        let spur = (dc..n).filter(|i| !fundamental_lobe.contains(i)).max_by(|&a, &b| self.vrms[a].total_cmp(&self.vrms[b])).map_or(0.0, |k| self.power(around(k)));
        Some(Distortion {
            f0,
            fundamental: p1.sqrt(),
            harmonics,
            thd: (ph / p1).sqrt(),
            snr_db: 10.0 * (p1 / noise).log10(),
            sinad_db,
            enob: (sinad_db - 1.76) / 6.02,
            thd_n: ((noise + ph) / p1).sqrt(),
            sfdr_db: 10.0 * (p1 / spur.max(1e-30)).log10(),
            harmonic_levels,
        })
    }
}

/// Complex amplitude of the tone at `freq` (Hann-windowed single-bin DFT, not limited to bin
/// centres). Only the phase and relative size are meaningful.
pub fn tone_phasor(x: &[f64], sample_rate: f64, freq: f64) -> Complex64 {
    let n = x.len();
    if n == 0 {
        return Complex64::new(0.0, 0.0);
    }
    let mean = x.iter().sum::<f64>() / n as f64;
    let w = Window::Hann.coefficients(n);
    let step = -std::f64::consts::TAU * freq / sample_rate;
    x.iter().zip(&w).enumerate().map(|(i, (&v, &wi))| Complex64::from_polar((v - mean) * wi, step * i as f64)).sum()
}

/// Running combination of spectra: power average over the last `n`, or the maximum per bin.
#[derive(Debug, Clone, Default)]
pub struct Averager {
    power: Vec<f64>,
    count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Combine {
    Off,
    Average(usize),
    PeakHold,
}

impl Averager {
    pub fn reset(&mut self) {
        self.power.clear();
        self.count = 0;
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// Adds `s` and returns the combined spectrum.
    pub fn push(&mut self, s: &Spectrum, mode: Combine) -> Spectrum {
        if self.power.len() != s.vrms.len() || mode == Combine::Off {
            self.reset();
        }
        let p: Vec<f64> = s.vrms.iter().map(|v| v * v).collect();
        match mode {
            Combine::Off => return s.clone(),
            Combine::Average(n) => {
                if self.power.is_empty() {
                    self.power = p;
                } else {
                    // exponential average that starts as a plain mean
                    let k = 1.0 / (self.count + 1).min(n.max(1)) as f64;
                    for (acc, x) in self.power.iter_mut().zip(p) {
                        *acc += (x - *acc) * k;
                    }
                }
            }
            Combine::PeakHold => {
                if self.power.is_empty() {
                    self.power = p;
                } else {
                    for (acc, x) in self.power.iter_mut().zip(p) {
                        *acc = acc.max(x);
                    }
                }
            }
        }
        self.count += 1;
        Spectrum { vrms: self.power.iter().map(|p| p.sqrt()).collect(), ..s.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(f: f64, a: f64, rate: f64, n: usize) -> Vec<f64> {
        (0..n).map(|i| a * (std::f64::consts::TAU * f * i as f64 / rate).sin()).collect()
    }

    #[test]
    fn flat_top_reads_the_amplitude() {
        // 1 V amplitude -> 0.7071 Vrms, between bins
        let s = Spectrum::compute(&tone(12_345.0, 1.0, 1e6, 3850), 1e6, Window::FlatTop).unwrap();
        let p = s.peaks(1, -100.0)[0];
        assert!((p.vrms - std::f64::consts::FRAC_1_SQRT_2).abs() < 0.005, "{p:?}");
        assert!((p.freq - 12_345.0).abs() < s.df, "{p:?}");
    }

    #[test]
    fn a_peak_between_two_bins_reads_its_level() {
        // tones all over the space between two bins of the record: 1 V amplitude is -3.01 dBV
        let (rate, n) = (1.25e6, 3850);
        let bin = rate / n as f64;
        for w in Window::ALL {
            let mut worst = (0.0f64, 0.0f64);
            for k in 0..20 {
                let f = (40.0 + k as f64 / 20.0) * bin;
                let p = Spectrum::compute(&tone(f, 1.0, rate, n), rate, w).unwrap().peaks(1, -100.0)[0];
                worst = (worst.0.max((db(p.vrms) + 3.0103).abs()), worst.1.max((p.freq - f).abs() / bin));
            }
            println!("{}: {:.3} dB, {:.3} bins", w.label(), worst.0, worst.1);
            assert!(worst.0 < 0.05 && worst.1 < 0.03, "{}: {:.3} dB, {:.3} bins off", w.label(), worst.0, worst.1);
        }
    }

    #[test]
    fn side_lobes_are_not_taken_for_lines() {
        let (rate, n) = (1e6, 3850);
        for w in Window::ALL {
            // a sine has one line, however few periods of it there are
            for periods in [2.6, 3.08, 5.5, 11.3, 40.7] {
                let f = periods * rate / n as f64;
                let s = Spectrum::compute(&tone(f, 1.0, rate, n), rate, w).unwrap();
                let p = s.peaks(10, -90.0);
                assert_eq!(p.len(), 1, "{w:?}, {periods} periods: {p:?}");
                // (closer to 0 Hz it runs into its own mirror image)
                assert!(periods < 1.2 * w.lobe() || (p[0].freq / f - 1.0).abs() < 0.03, "{w:?}, {periods} periods: {p:?}");
            }
            // a square wave has all of its own
            let f = 8.3 * rate / n as f64;
            let v: Vec<f64> = (0..n).map(|i| if (f * i as f64 / rate).fract() < 0.5 { 1.0 } else { -1.0 }).collect();
            let orders: Vec<f64> = Spectrum::compute(&v, rate, w).unwrap().peaks(6, -90.0).iter().map(|p| (p.freq / f).round()).collect();
            assert_eq!(orders, [1.0, 3.0, 5.0, 7.0, 9.0, 11.0], "{w:?}");
        }
        // a weak line beside a strong one, where the window lets it show
        let (a, b) = (tone(12.2 * rate / n as f64, 1.0, rate, n), tone(24.4 * rate / n as f64, 0.001, rate, n));
        let v: Vec<f64> = a.iter().zip(&b).map(|(a, b)| a + b).collect();
        assert_eq!(Spectrum::compute(&v, rate, Window::BlackmanHarris).unwrap().peaks(10, -90.0).len(), 2);
    }

    #[test]
    fn a_mean_of_part_periods_leaves_no_line_at_dc() {
        // 6.3 periods on 2 V of DC: the plain mean is off the DC by the odd part of a period
        let (rate, n) = (1e6, 6300);
        let v: Vec<f64> = tone(1000.0, 1.0, rate, n).iter().map(|v| v + 2.0).collect();
        let plain = v.iter().sum::<f64>() / n as f64;
        assert!((plain - 2.0).abs() > 0.01, "{plain}");
        for w in [Window::Hann, Window::BlackmanHarris, Window::FlatTop] {
            let s = Spectrum::compute(&v, rate, w).unwrap();
            // the mean in the first bin, and next to it nothing above the window's own skirts
            assert!((s.vrms[0] - 2.0).abs() < 2e-3, "{}: {} V", w.label(), s.vrms[0]);
            assert!(db(s.vrms[1]) < -60.0, "{}: {:.1} dBV next to DC", w.label(), db(s.vrms[1]));
        }
    }

    #[test]
    fn a_tone_stands_clear_of_the_noise() {
        // the same noise with and without a tone in it, at several levels of DC
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut noise = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        };
        for round in 0..20 {
            let dc = round as f64 * 0.2 - 2.0;
            let quiet: Vec<f64> = (0..3850).map(|_| dc + noise()).collect();
            let s = Spectrum::compute(&quiet, 1.25e6, Window::Hann).unwrap();
            assert!(s.tone().is_none(), "round {round}: {:?}", s.tone());
            let sine: Vec<f64> = quiet.iter().zip(tone(1000.0, 0.5, 1.25e6, 3850)).map(|(q, t)| q + t).collect();
            let t = Spectrum::compute(&sine, 1.25e6, Window::Hann).unwrap().tone().expect("the tone");
            assert!((t.freq - 1000.0).abs() < 40.0, "round {round}: {t:?}");
        }
    }

    #[test]
    fn thd_of_a_known_mix() {
        // fundamental 1 V, 2nd 0.1 V, 3rd 0.05 V -> THD = sqrt(0.01 + 0.0025) = 11.18 %
        let rate = 1e6;
        let n = 3850;
        let x: Vec<f64> = (0..n)
            .map(|i| {
                let t = i as f64 / rate;
                let w = std::f64::consts::TAU * 5_000.0 * t;
                w.sin() + 0.1 * (2.0 * w).sin() + 0.05 * (3.0 * w).sin()
            })
            .collect();
        let s = Spectrum::compute(&x, rate, Window::BlackmanHarris).unwrap();
        let d = s.distortion(None).unwrap();
        assert_eq!(s.distortion(Some(5_010.0)), Some(d.clone()));
        assert!((d.f0 - 5000.0).abs() < 50.0, "{d:?}");
        assert!((d.thd - 0.1118).abs() < 0.01, "{d:?}");
        assert!((d.fundamental - std::f64::consts::FRAC_1_SQRT_2).abs() < 0.03, "{d:?}");
        assert!(d.snr_db > 60.0, "{d:?}");
        // the 2nd harmonic is the largest spur: 20 dB below the fundamental
        assert!((d.sfdr_db - 20.0).abs() < 0.5, "{d:?}");
        assert!((20.0 * (d.harmonic_levels[0] / d.fundamental).log10() + 20.0).abs() < 0.5, "{d:?}");
        assert!((20.0 * (d.harmonic_levels[1] / d.fundamental).log10() + 26.02).abs() < 0.5, "{d:?}");
        // without noise THD+N is the THD
        assert!((d.thd_n - d.thd).abs() < 0.002, "{d:?}");
    }

    #[test]
    fn square_wave_thd_and_too_few_periods() {
        // harmonics 3, 5, 7, 9 of 1/k: THD = sqrt(1/9 + 1/25 + 1/49 + 1/81) = 42.9 %
        let rate = 1e6;
        let square = |f: f64| (0..3850).map(|i| if (f * i as f64 / rate).fract() < 0.5 { 1.0 } else { -1.0 }).collect::<Vec<f64>>();
        let s = Spectrum::compute(&square(5_000.0), rate, Window::Hann).unwrap();
        let d = s.distortion(None).unwrap();
        assert!((d.thd - 0.4288).abs() < 0.01, "{d:?}");
        // even harmonics are absent: at least 25 dB below the fundamental
        assert!(20.0 * (d.harmonic_levels[0] / d.fundamental).log10() < -25.0, "{d:?}");
        // three periods on screen: the 2nd harmonic would fall in the fundamental's lobe
        let s = Spectrum::compute(&square(800.0), rate, Window::Hann).unwrap();
        assert!(s.distortion(None).is_none());
        assert!((6..=12).contains(&s.min_periods()), "{}", s.min_periods());
    }

    #[test]
    fn a_harmonic_stronger_than_its_fundamental_is_not_taken_for_it() {
        // 0.5 V at 5 kHz with 1 V at its 4th harmonic: THD = 200 % when the fundamental is known
        let rate = 1e6;
        let x: Vec<f64> = tone(5_000.0, 0.5, rate, 3850).into_iter().zip(tone(20_000.0, 1.0, rate, 3850)).map(|(a, b)| a + b).collect();
        let s = Spectrum::compute(&x, rate, Window::Hann).unwrap();
        assert!((s.distortion(None).unwrap().f0 - 20_000.0).abs() < 50.0);
        let d = s.distortion(Some(5_020.0)).unwrap();
        assert!((d.f0 - 5_000.0).abs() < 50.0, "{d:?}");
        assert!((d.thd - 2.0).abs() < 0.02, "{d:?}");
        assert!((20.0 * (d.harmonic_levels[2] / d.fundamental).log10() - 6.02).abs() < 0.2, "{d:?}");
        // the strongest other line is above it
        assert!((d.sfdr_db + 6.02).abs() < 0.2, "{d:?}");
        // near DC there is nothing to tell apart
        assert!(s.distortion(Some(300.0)).is_none());
    }

    #[test]
    fn noise_power_is_bandwidth_corrected() {
        // a tone plus white noise of known RMS: SNR within a dB of the truth
        let rate = 1e6;
        let n = 4096;
        let mut seed = 12345u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed as f64 / u64::MAX as f64) * 2.0 - 1.0
        };
        let sigma = 0.01; // uniform noise in ±a has RMS a/sqrt(3)
        let a = sigma * 3f64.sqrt();
        let x: Vec<f64> = tone(10_000.0, 1.0, rate, n).into_iter().map(|v| v + a * rnd()).collect();
        let d = Spectrum::compute(&x, rate, Window::Hann).unwrap().distortion(None).unwrap();
        let truth = 10.0 * (0.5 / (sigma * sigma)).log10();
        assert!((d.snr_db - truth).abs() < 1.5, "snr {} vs {truth}", d.snr_db);
    }

    #[test]
    fn phasor_phase() {
        let rate = 1e6;
        let a = tone(1000.0, 1.0, rate, 3000);
        let b: Vec<f64> = (0..3000).map(|i| (std::f64::consts::TAU * 1000.0 * i as f64 / rate - 0.5).sin()).collect();
        let d = tone_phasor(&a, rate, 1000.0).arg() - tone_phasor(&b, rate, 1000.0).arg();
        assert!((d - 0.5).abs() < 0.01, "{d}");
    }

    #[test]
    fn averaging_and_peak_hold() {
        let s1 = Spectrum::compute(&tone(1000.0, 1.0, 1e5, 1024), 1e5, Window::Hann).unwrap();
        let s2 = Spectrum::compute(&tone(1000.0, 3.0, 1e5, 1024), 1e5, Window::Hann).unwrap();
        let mut avg = Averager::default();
        avg.push(&s1, Combine::Average(4));
        let a = avg.push(&s2, Combine::Average(4));
        let k = s1.peaks(1, -100.0)[0].freq / s1.df;
        let k = k.round() as usize;
        // mean power of 1 and 9 is 5
        assert!((a.vrms[k] / s1.vrms[k] - 5f64.sqrt()).abs() < 0.01);
        let mut hold = Averager::default();
        hold.push(&s2, Combine::PeakHold);
        let h = hold.push(&s1, Combine::PeakHold);
        assert!((h.vrms[k] - s2.vrms[k]).abs() < 1e-12);
    }
}
