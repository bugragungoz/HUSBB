//! Frequency response (Bode plot) with the DSO2D15's own generator.
//!
//! The generator drives the circuit under test and the input channel; the circuit's output goes
//! to the other channel. At each frequency of a logarithmic sweep the generator is retuned, the
//! timebase is set for five to twelve periods per record and, optionally, both channels are ranged
//! so the sine fills the screen without clipping. Gain and phase are the ratio of the two
//! channels' tone phasors at exactly the generator frequency, which rejects noise, harmonics and
//! DC offsets.
//!
//! Every record carries its own sample rate and V/div, so a record taken before a change is still
//! converted correctly. A record that still shows the previous frequency is recognised because
//! the input channel's tone at the new frequency then holds only a small part of its AC power.

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use rustfft::num_complex::Complex64;
use serde::{Deserialize, Serialize};

use crate::acquire::{Command, Frame};
use crate::demo::RECORD_DIVS;
use crate::measure::{ceil_125, si, step_125};
use crate::props::{Prop, Value};
use crate::scope::{Slope, Sweep as TriggerSweep};
use crate::spectrum::{Window, tone_phasor};

/// Sweep limits: the generator's sine range, kept to what a record can resolve.
pub const MIN_FREQ: f64 = 1.0;
pub const MAX_FREQ: f64 = 25e6;
/// Input purity (tone RMS over AC RMS) below which a record is taken to show another frequency.
const MIN_PURITY: f64 = 0.8;
/// Range changes allowed at one frequency before it is measured as it is.
const MAX_RESCALES: u32 = 6;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub start: f64,
    pub stop: f64,
    pub per_decade: usize,
    /// Generator amplitude, volts peak-to-peak.
    pub amplitude: f64,
    /// The channel that sees the generator (the circuit's input); the other is the output.
    pub input: usize,
    /// Set V/div on both channels at each frequency.
    pub autoscale: bool,
    /// Records averaged at each frequency.
    pub averages: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self { start: 100.0, stop: 100e3, per_decade: 10, amplitude: 2.0, input: 1, autoscale: true, averages: 1 }
    }
}

impl Config {
    pub fn output(&self) -> usize {
        if self.input == 2 { 1 } else { 2 }
    }

    pub fn frequencies(&self) -> Vec<f64> {
        frequencies(self.start, self.stop, self.per_decade)
    }
}

/// Logarithmically spaced frequencies from `start` to `stop`, both included.
pub fn frequencies(start: f64, stop: f64, per_decade: usize) -> Vec<f64> {
    let (a, b) = (start.clamp(MIN_FREQ, MAX_FREQ), stop.clamp(MIN_FREQ, MAX_FREQ));
    let (a, b) = (a.min(b), a.max(b));
    let decades = (b / a).log10();
    if decades < 1e-9 {
        return vec![a];
    }
    let n = ((decades * per_decade.max(1) as f64).round() as usize).max(1);
    // millihertz steps: what the generator is set to and what the file shows
    (0..=n).map(|i| (a * 10f64.powf(decades * i as f64 / n as f64) * 1e3).round() / 1e3).collect()
}

/// Timebase (s/div) that puts five to about twelve periods of `freq` in a record.
pub fn timebase_for(freq: f64) -> f64 {
    ceil_125(5.0 / (freq.max(1e-3) * RECORD_DIVS)).clamp(5e-9, 50.0)
}

/// One frequency of a sweep.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub freq: f64,
    /// Output over input in dB; NaN when the frequency could not be measured.
    pub gain_db: f64,
    /// Output minus input in degrees, in (-180, 180].
    pub phase_deg: f64,
    /// Tone amplitudes, volts RMS.
    pub vin: f64,
    pub vout: f64,
}

impl Point {
    pub fn valid(&self) -> bool {
        self.gain_db.is_finite() && self.phase_deg.is_finite()
    }
}

/// The two channels at one frequency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Response {
    /// Output phasor over input phasor.
    pub ratio: Complex64,
    pub vin: f64,
    pub vout: f64,
    /// Input tone RMS over input AC RMS: near 1 for a clean sine at the frequency.
    pub purity: f64,
}

/// Tone phasor and its amplitude in volts RMS.
fn tone(x: &[f64], rate: f64, freq: f64) -> (Complex64, f64) {
    let p = tone_phasor(x, rate, freq);
    let wsum: f64 = Window::Hann.coefficients(x.len()).iter().sum();
    (p, std::f64::consts::SQRT_2 * p.norm() / wsum.max(1e-12))
}

fn ac_rms(x: &[f64]) -> f64 {
    let n = x.len().max(1) as f64;
    let mean = x.iter().sum::<f64>() / n;
    (x.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n).sqrt()
}

/// Gain and phase of `output` relative to `input` at `freq`.
pub fn response(input: &[f64], output: &[f64], rate: f64, freq: f64) -> Option<Response> {
    if input.len() < 16 || input.len() != output.len() || rate.is_nan() || rate <= 0.0 {
        return None;
    }
    let (x, vin) = tone(input, rate, freq);
    let (y, vout) = tone(output, rate, freq);
    if vin <= 0.0 || x.norm() <= 0.0 {
        return None;
    }
    Some(Response { ratio: y / x, vin, vout, purity: vin / ac_rms(input).max(1e-15) })
}

/// A V/div that fits the trace better, if the present one does not: larger when the trace may
/// clip at the screen edge, smaller when the sine spans less than about a third of the screen.
fn rescale(v: &[f64], vdiv: f64, probe: f64) -> Option<f64> {
    if vdiv.is_nan() || vdiv <= 0.0 {
        return None;
    }
    let peak = v.iter().fold(0.0f64, |a, x| a.max(x.abs()));
    let peak_div = peak / vdiv;
    let (lo, hi) = (1e-3 * probe, 10.0 * probe);
    let new = if peak_div > 3.9 {
        // the screen ends at 4 divisions: the true peak may be higher, go up one step
        step_125(vdiv, 1)
    } else if peak_div < 1.4 {
        ceil_125(peak / 3.2)
    } else {
        return None;
    };
    let new = new.clamp(lo, hi);
    ((new / vdiv - 1.0).abs() > 0.01).then_some(new)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Running,
    Done,
    Stopped,
}

/// A sweep in progress. Feed it every new frame with [`Sweep::tick`] and send the commands it
/// returns to the acquisition thread.
#[derive(Debug, Clone)]
pub struct Sweep {
    pub cfg: Config,
    pub freqs: Vec<f64>,
    pub points: Vec<Point>,
    pub state: State,
    /// What the sweep is doing, for the status line.
    pub status: String,
    /// Frequencies that timed out.
    pub skipped: usize,
    pub started: Instant,
    index: usize,
    last_seq: u64,
    since: Instant,
    /// V/div of a channel before a new one was asked for, and records seen since.
    pending_scale: [Option<(f64, u32)>; 2],
    acc: Complex64,
    acc_in: f64,
    acc_out: f64,
    count: usize,
    rescales: u32,
}

impl Sweep {
    /// Starts a sweep after `last`, the newest frame so far. Send the returned commands.
    pub fn start(cfg: Config, last: Option<&Frame>, now: Instant) -> (Self, Vec<Command>) {
        let mut cfg = cfg;
        cfg.input = cfg.input.clamp(1, 2);
        cfg.averages = cfg.averages.clamp(1, 16);
        cfg.amplitude = cfg.amplitude.clamp(0.01, 20.0);
        let (input, output) = (cfg.input, cfg.output());
        let mut cmds = vec![
            Command::Set(Prop::DdsModOn, Value::On(false)),
            Command::Set(Prop::DdsBurstOn, Value::On(false)),
            Command::Set(Prop::DdsType, Value::Word("SINE".into())),
            Command::Set(Prop::DdsAmp, Value::Num(cfg.amplitude)),
            Command::Set(Prop::DdsOffset, Value::Num(0.0)),
            Command::Set(Prop::DdsOutput, Value::On(true)),
            Command::ChannelDisplay(input, true),
            Command::ChannelDisplay(output, true),
            Command::TriggerSource(input),
            Command::TriggerSlope(Slope::Rising),
            Command::TriggerLevel(0.0),
            Command::TriggerSweep(TriggerSweep::Auto),
            Command::Run,
        ];
        let mut pending_scale = [None; 2];
        if cfg.autoscale {
            let start = ceil_125(cfg.amplitude / 6.0);
            for ch in [input, output] {
                cmds.push(Command::ChannelOffset(ch, 0.0));
                cmds.push(Command::ChannelScale(ch, start));
                if let Some(old) = last.map(|f| f.acq.header.volts_per_div[ch - 1])
                    && (old / start - 1.0).abs() > 0.01
                {
                    pending_scale[ch - 1] = Some((old, 0));
                }
            }
        }
        let mut sweep = Sweep {
            freqs: cfg.frequencies(),
            cfg,
            points: Vec::new(),
            state: State::Running,
            status: String::new(),
            skipped: 0,
            started: now,
            index: 0,
            last_seq: last.map_or(0, |f| f.seq),
            since: now,
            pending_scale,
            acc: Complex64::new(0.0, 0.0),
            acc_in: 0.0,
            acc_out: 0.0,
            count: 0,
            rescales: 0,
        };
        cmds.extend(sweep.tune(now));
        (sweep, cmds)
    }

    pub fn running(&self) -> bool {
        self.state == State::Running
    }

    /// Share of the frequencies done, 0..1.
    pub fn progress(&self) -> f64 {
        self.points.len() as f64 / self.freqs.len().max(1) as f64
    }

    /// The frequency being measured.
    pub fn current(&self) -> Option<f64> {
        self.running().then(|| self.freqs[self.index])
    }

    pub fn stop(&mut self) {
        if self.running() {
            self.state = State::Stopped;
            self.status = format!("Stopped after {} of {} frequencies", self.points.len(), self.freqs.len());
        }
    }

    /// Generator and timebase for the current frequency.
    fn tune(&mut self, now: Instant) -> Vec<Command> {
        let f = self.freqs[self.index];
        self.since = now;
        self.acc = Complex64::new(0.0, 0.0);
        self.acc_in = 0.0;
        self.acc_out = 0.0;
        self.count = 0;
        self.rescales = 0;
        self.status = format!("Measuring {}", si(f, "Hz"));
        vec![Command::Set(Prop::DdsFreq, Value::Num(f)), Command::Timebase(timebase_for(f))]
    }

    fn next(&mut self, now: Instant) -> Vec<Command> {
        self.index += 1;
        if self.index >= self.freqs.len() {
            self.state = State::Done;
            let secs = now.duration_since(self.started).as_secs_f64();
            self.status = match self.skipped {
                0 => format!("Done: {} frequencies in {secs:.0} s", self.points.len()),
                k => format!("Done in {secs:.0} s; {k} frequencies could not be measured"),
            };
            return Vec::new();
        }
        self.tune(now)
    }

    /// Records take longer at low frequencies: allow a few of them, plus a margin for USB.
    fn timeout(&self) -> Duration {
        let record = RECORD_DIVS * timebase_for(self.freqs[self.index]);
        Duration::from_secs_f64(12.0 + 6.0 * record * self.cfg.averages as f64)
    }

    fn check_timeout(&mut self, now: Instant) -> Vec<Command> {
        if now.duration_since(self.since) < self.timeout() {
            return Vec::new();
        }
        let freq = self.freqs[self.index];
        self.points.push(Point { freq, gain_db: f64::NAN, phase_deg: f64::NAN, vin: f64::NAN, vout: f64::NAN });
        self.skipped += 1;
        self.next(now)
    }

    /// Uses `frame` if it is new and returns the commands to send. Call it regularly, also when no
    /// new frame came: it moves on from a frequency that cannot be measured.
    pub fn tick(&mut self, frame: Option<&Frame>, now: Instant) -> Vec<Command> {
        if !self.running() {
            return Vec::new();
        }
        let Some(frame) = frame.filter(|f| f.seq > self.last_seq) else {
            return self.check_timeout(now);
        };
        self.last_seq = frame.seq;
        let acq = &frame.acq;
        let (input, output) = (self.cfg.input, self.cfg.output());
        // a new V/div shows in the record header once the scope has applied it
        for ch in [input, output] {
            if let Some((old, seen)) = self.pending_scale[ch - 1] {
                let now_vdiv = acq.header.volts_per_div[ch - 1];
                self.pending_scale[ch - 1] = if (now_vdiv / old - 1.0).abs() > 1e-6 || seen >= 3 { None } else { Some((old, seen + 1)) };
            }
        }
        if self.pending_scale.iter().any(Option::is_some) {
            self.status = "Waiting for the new vertical scale".into();
            return self.check_timeout(now);
        }
        let (Some(vi), Some(vo)) = (acq.volts(input), acq.volts(output)) else {
            self.status = format!("CH{input} and CH{output} must both be on");
            return self.check_timeout(now);
        };
        let freq = self.freqs[self.index];
        let rate = acq.header.sample_rate;
        let periods = freq * vi.len() as f64 / rate;
        if !(periods >= 2.0 && rate / freq >= 4.0) {
            self.status = format!("Waiting for the timebase at {}", si(freq, "Hz"));
            return self.check_timeout(now);
        }
        if self.cfg.autoscale && self.rescales < MAX_RESCALES {
            let mut cmds = Vec::new();
            for (ch, v) in [(input, &vi), (output, &vo)] {
                let vdiv = acq.header.volts_per_div[ch - 1];
                let probe = frame.settings.probe[ch - 1].max(1.0);
                if let Some(new) = rescale(v, vdiv, probe) {
                    cmds.push(Command::ChannelScale(ch, new));
                    self.pending_scale[ch - 1] = Some((vdiv, 0));
                }
            }
            if !cmds.is_empty() {
                self.rescales += 1;
                self.status = format!("Ranging at {}", si(freq, "Hz"));
                return cmds;
            }
        }
        let Some(r) = response(&vi, &vo, rate, freq).filter(|r| r.purity >= MIN_PURITY) else {
            self.status = format!("Waiting for {} on CH{input}", si(freq, "Hz"));
            return self.check_timeout(now);
        };
        self.acc += r.ratio;
        self.acc_in += r.vin;
        self.acc_out += r.vout;
        self.count += 1;
        if self.count < self.cfg.averages {
            return Vec::new();
        }
        let k = self.count as f64;
        let ratio = self.acc / k;
        self.points.push(Point {
            freq,
            gain_db: 20.0 * ratio.norm().max(1e-12).log10(),
            phase_deg: ratio.arg().to_degrees(),
            vin: self.acc_in / k,
            vout: self.acc_out / k,
        });
        self.next(now)
    }
}

/// Phase of each point, unwrapped so it runs on without 360° jumps (NaN where not measured).
pub fn unwrapped_phase(points: &[Point]) -> Vec<f64> {
    let mut out = Vec::with_capacity(points.len());
    let mut prev: Option<f64> = None;
    for p in points {
        if !p.valid() {
            out.push(f64::NAN);
            continue;
        }
        let mut ph = p.phase_deg;
        if let Some(q) = prev {
            ph -= 360.0 * ((ph - q) / 360.0).round();
        }
        prev = Some(ph);
        out.push(ph);
    }
    out
}

/// What the response looks like, which decides the gain the -3 dB points are taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Falls towards high frequencies: from the gain at the lowest frequency.
    LowPass,
    /// Rises towards high frequencies: from the gain at the highest frequency.
    HighPass,
    /// A peak at least 6 dB above both ends: from the peak.
    BandPass,
}

impl Shape {
    pub fn reference_name(self) -> &'static str {
        match self {
            Shape::LowPass => "low-frequency gain",
            Shape::HighPass => "high-frequency gain",
            Shape::BandPass => "peak",
        }
    }
}

/// Figures read off a sweep.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Summary {
    /// Frequency and gain of the largest gain.
    pub peak: Option<(f64, f64)>,
    pub shape: Option<Shape>,
    /// The gain the -3 dB points are taken from.
    pub reference: Option<f64>,
    /// Where the gain falls 3 dB below the reference, below and above the passband.
    pub low_3db: Option<f64>,
    pub high_3db: Option<f64>,
    /// Gain crossover (gain falling through 0 dB) and the phase margin there.
    pub phase_margin: Option<(f64, f64)>,
    /// Phase crossover (phase through -180°) and the gain margin there.
    pub gain_margin: Option<(f64, f64)>,
}

/// Frequency where `y` crosses `level` between two points, interpolated on a log frequency axis.
fn cross(f0: f64, y0: f64, f1: f64, y1: f64, level: f64) -> Option<f64> {
    if !(y0.is_finite() && y1.is_finite()) || (y0 - level) * (y1 - level) > 0.0 || y0 == y1 {
        return None;
    }
    let t = ((level - y0) / (y1 - y0)).clamp(0.0, 1.0);
    Some(f0 * (f1 / f0).powf(t))
}

/// The value of a sweep's curve at `f`, between two of its frequencies on a log frequency axis.
pub fn at(freqs: &[f64], values: &[f64], f: f64) -> Option<f64> {
    let i = freqs.windows(2).position(|w| w[0] <= f && f <= w[1])?;
    let (f0, f1) = (freqs[i], freqs[i + 1]);
    let t = if f1 > f0 { (f / f0).ln() / (f1 / f0).ln() } else { 0.0 };
    Some(values[i] + t * (values[i + 1] - values[i]))
}

pub fn summary(points: &[Point]) -> Summary {
    let mut s = Summary::default();
    let valid: Vec<(f64, f64, f64)> = points.iter().zip(unwrapped_phase(points)).filter(|(p, _)| p.valid()).map(|(p, ph)| (p.freq, p.gain_db, ph)).collect();
    let Some(&(fp, gp, _)) = valid.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else { return s };
    s.peak = Some((fp, gp));
    let ip = valid.iter().position(|v| v.0 == fp).unwrap_or(0);
    let (first, last) = (valid[0].1, valid[valid.len() - 1].1);
    let crossing = |w: &[(f64, f64, f64)], level: f64| cross(w[0].0, w[0].1, w[1].0, w[1].1, level);
    let shape = if gp - first >= 6.0 && gp - last >= 6.0 {
        Shape::BandPass
    } else if first >= last {
        Shape::LowPass
    } else {
        Shape::HighPass
    };
    let reference = match shape {
        Shape::BandPass => gp,
        Shape::LowPass => first,
        Shape::HighPass => last,
    };
    let level = reference - 3.0;
    match shape {
        Shape::BandPass => {
            // nearest crossings on each side of the peak
            s.low_3db = valid[..=ip].windows(2).rev().find_map(|w| crossing(w, level));
            s.high_3db = valid[ip..].windows(2).find_map(|w| crossing(w, level));
        }
        Shape::LowPass => s.high_3db = valid.windows(2).find_map(|w| crossing(w, level)),
        Shape::HighPass => s.low_3db = valid.windows(2).rev().find_map(|w| crossing(w, level)),
    }
    s.shape = Some(shape);
    s.reference = Some(reference);
    // margins are read off a gain that falls through 0 dB: a filter that passes its band at 0 dB
    // only wavers about it
    if gp < 0.5 {
        return s;
    }
    for w in valid.windows(2) {
        let ((f0, g0, p0), (f1, g1, p1)) = (w[0], w[1]);
        if s.phase_margin.is_none()
            && g0 >= 0.0
            && g1 < 0.0
            && let Some(f) = cross(f0, g0, f1, g1, 0.0)
        {
            let t = (f / f0).ln() / (f1 / f0).ln();
            s.phase_margin = Some((f, 180.0 + p0 + t * (p1 - p0)));
        }
        if s.gain_margin.is_none()
            && let Some(f) = cross(f0, p0, f1, p1, -180.0)
        {
            let t = (f / f0).ln() / (f1 / f0).ln();
            s.gain_margin = Some((f, -(g0 + t * (g1 - g0))));
        }
    }
    s
}

/// The sweep as CSV in `fmt`: frequency, gain, unwrapped phase and both RMS levels; `comments`
/// go above the columns when the format has them.
pub fn write_csv(path: &Path, points: &[Point], fmt: &crate::formats::CsvFormat, comments: &[String]) -> io::Result<()> {
    let col = |f: fn(&Point) -> f64| -> Vec<f64> { points.iter().map(f).collect() };
    let (freq, gain, vin, vout) = (col(|p| p.freq), col(|p| p.gain_db), col(|p| p.vin), col(|p| p.vout));
    let phase = unwrapped_phase(points);
    let names = ["frequency_hz", "gain_db", "phase_deg", "input_vrms", "output_vrms"].map(String::from).to_vec();
    crate::formats::Table { names, columns: vec![&freq, &gain, &phase, &vin, &vout] }.write_csv(path, fmt, comments)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::{DemoScope, dut_response};
    use std::sync::Arc;

    #[test]
    fn log_frequencies() {
        let f = frequencies(100.0, 100e3, 10);
        assert_eq!(f.len(), 31);
        assert_eq!((f[0], f[30]), (100.0, 100e3));
        assert!((f[10] - 1000.0).abs() < 1e-6, "{}", f[10]);
        assert_eq!(frequencies(1e3, 1e3, 10), vec![1e3]);
        // reversed and out-of-range limits are put in order and clamped
        let g = frequencies(1e9, 0.01, 1);
        assert_eq!((g[0], *g.last().unwrap()), (MIN_FREQ, MAX_FREQ));
    }

    #[test]
    fn gain_and_phase_of_two_sines() {
        let rate = 1e6;
        let w = std::f64::consts::TAU * 1234.0 / rate;
        let a: Vec<f64> = (0..3850).map(|i| 0.3 + (w * i as f64).sin()).collect();
        let b: Vec<f64> = (0..3850).map(|i| 0.5 * (w * i as f64 - std::f64::consts::FRAC_PI_4).sin() - 1.0).collect();
        let r = response(&a, &b, rate, 1234.0).unwrap();
        assert!((20.0 * r.ratio.norm().log10() + 6.0206).abs() < 0.01, "{r:?}");
        assert!((r.ratio.arg().to_degrees() + 45.0).abs() < 0.2, "{r:?}");
        assert!((r.vin - std::f64::consts::FRAC_1_SQRT_2).abs() < 0.01 && r.purity > 0.98, "{r:?}");
        // a record still at another frequency is recognised
        assert!(response(&a, &b, rate, 2000.0).unwrap().purity < 0.3);
    }

    #[test]
    fn margins_of_a_known_response() {
        // integrator-like loop: gain 20 dB at 10 Hz falling 20 dB/decade, phase -90 then -180
        let pts: Vec<Point> = frequencies(10.0, 10e3, 20)
            .into_iter()
            .map(|f| {
                let h = Complex64::new(0.0, f / 100.0).inv() * 10.0 / Complex64::new(1.0, f / 1000.0) * 10.0;
                Point { freq: f, gain_db: 20.0 * h.norm().log10(), phase_deg: h.arg().to_degrees(), vin: 1.0, vout: h.norm() }
            })
            .collect();
        let s = summary(&pts);
        let (fc, pm) = s.phase_margin.unwrap();
        // |H| = 1 where (f/100)·sqrt(1+(f/1000)²) = 100: f = 3084 Hz, phase -90-atan(3.084) = -162.0°
        assert!((fc - 3_084.0).abs() < 40.0 && (pm - 18.0).abs() < 1.0, "{s:?}");
        assert_eq!(s.gain_margin, None);
        let lp: Vec<Point> = frequencies(10.0, 1e5, 20)
            .into_iter()
            .map(|f| {
                let h = Complex64::new(1.0, f / 1000.0).inv();
                Point { freq: f, gain_db: 20.0 * h.norm().log10(), phase_deg: h.arg().to_degrees(), vin: 1.0, vout: h.norm() }
            })
            .collect();
        let s = summary(&lp);
        assert!((s.high_3db.unwrap() - 1000.0).abs() < 30.0, "{s:?}");
        assert_eq!((s.low_3db, s.shape), (None, Some(Shape::LowPass)));
        // band-pass, f0 1 kHz, Q 10: -3 dB at 951 Hz and 1051 Hz
        let bp: Vec<Point> = frequencies(100.0, 10e3, 400)
            .into_iter()
            .map(|f| {
                let s = Complex64::new(0.0, f / 1000.0);
                let h = s / 10.0 / (s * s + s / 10.0 + 1.0);
                Point { freq: f, gain_db: 20.0 * h.norm().log10(), phase_deg: h.arg().to_degrees(), vin: 1.0, vout: h.norm() }
            })
            .collect();
        let s = summary(&bp);
        assert_eq!(s.shape, Some(Shape::BandPass));
        assert!((s.low_3db.unwrap() - 951.2).abs() < 2.0 && (s.high_3db.unwrap() - 1051.2).abs() < 2.0, "{s:?}");
        // a resonant low-pass keeps its low-frequency reference: -3 dB at 7.15 kHz for f0 5 kHz, Q 1.5
        let rlp: Vec<Point> = frequencies(100.0, 100e3, 100)
            .into_iter()
            .map(|f| {
                let h = crate::demo::dut_response(f);
                Point { freq: f, gain_db: 20.0 * h.norm().log10(), phase_deg: h.arg().to_degrees(), vin: 1.0, vout: h.norm() }
            })
            .collect();
        let s = summary(&rlp);
        assert_eq!((s.shape, s.low_3db), (Some(Shape::LowPass), None));
        assert!((s.high_3db.unwrap() - 7150.0).abs() < 30.0, "{s:?}");
    }

    #[test]
    fn a_passive_filter_has_no_margins() {
        // an RC low-pass whose pass band wavers about 0 dB by the noise of the measurement
        let pts: Vec<Point> = frequencies(10.0, 1e5, 10)
            .into_iter()
            .enumerate()
            .map(|(i, f)| {
                let h = Complex64::new(1.0, f / 1000.0).inv();
                let noise = if i % 2 == 0 { 0.03 } else { -0.03 };
                Point { freq: f, gain_db: 20.0 * h.norm().log10() + noise, phase_deg: h.arg().to_degrees(), vin: 1.0, vout: h.norm() }
            })
            .collect();
        let s = summary(&pts);
        assert!(s.peak.unwrap().1 > 0.0, "{s:?}");
        assert_eq!((s.phase_margin, s.gain_margin), (None, None));
        assert!((s.high_3db.unwrap() - 1000.0).abs() < 40.0, "{s:?}");
    }

    #[test]
    fn values_between_two_frequencies() {
        let (f, v) = ([10.0, 1000.0, 2000.0], [0.0, -90.0, -100.0]);
        assert_eq!(at(&f, &v, 10.0), Some(0.0));
        assert!((at(&f, &v, 100.0).unwrap() + 45.0).abs() < 1e-9);
        assert_eq!(at(&f, &v, 2000.0), Some(-100.0));
        assert_eq!((at(&f, &v, 5.0), at(&f, &v, 3000.0), at(&[], &[], 1.0)), (None, None, None));
    }

    #[test]
    fn unwrapping() {
        let p = |ph: f64| Point { freq: 1.0, gain_db: 0.0, phase_deg: ph, vin: 1.0, vout: 1.0 };
        let u = unwrapped_phase(&[p(-170.0), p(175.0), p(160.0), p(-10.0)]);
        assert_eq!(u, vec![-170.0, -185.0, -200.0, -370.0]);
    }

    /// The whole loop against the simulated scope, whose generator drives a known filter.
    #[test]
    fn sweep_of_the_demo_filter() {
        let mut scope = DemoScope::default();
        let cfg = Config { start: 500.0, stop: 50e3, per_decade: 5, ..Config::default() };
        let t0 = Instant::now();
        let (mut sweep, cmds) = Sweep::start(cfg, None, t0);
        for c in &cmds {
            scope.apply(c);
        }
        for seq in 1..400u64 {
            if !sweep.running() {
                break;
            }
            let (acq, settings) = scope.acquire();
            let frame = Frame { acq: Arc::new(acq), settings, changed_at: t0, seq };
            for c in sweep.tick(Some(&frame), t0 + Duration::from_millis(550 * seq)) {
                scope.apply(&c);
            }
        }
        assert_eq!(sweep.state, State::Done, "{}", sweep.status);
        assert_eq!(sweep.skipped, 0);
        assert_eq!(sweep.points.len(), 11);
        for p in &sweep.points {
            let h = dut_response(p.freq);
            let (g, ph) = (20.0 * h.norm().log10(), h.arg().to_degrees());
            assert!((p.gain_db - g).abs() < 0.5, "gain at {}: {} vs {g}", p.freq, p.gain_db);
            assert!((p.phase_deg - ph).abs() < 3.0, "phase at {}: {} vs {ph}", p.freq, p.phase_deg);
        }
    }
}
