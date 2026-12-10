//! Demo mode: a simulated DSO2D15 that answers the same commands and produces records in the
//! scope's own format, so HUSBB can be tried (and developed) without the hardware.
//!
//! CH2 is a 1 kHz, 0-3.3 V square wave with 1 µs edges; CH1 is the same signal after an RC
//! low-pass (τ = 120 µs) with a little mains hum, as if probing the input and output of a filter.
//! When the simulated generator's output is on, CH1 shows the generator instead.

use std::collections::BTreeMap;

use crate::acquire::Command;
use crate::props::{Kind, Prop};
use crate::protocol::{Acquisition, COUNTS_PER_DIV, Header, Trace};
use crate::scope::{Settings, Slope, Sweep};

pub const POINTS: usize = 3850;
/// Divisions covered by the 3850-point record (as measured on the DSO2D15: 0.8 µs × 3850 at
/// 200 µs/div).
pub const RECORD_DIVS: f64 = 15.4;
/// The circuit the demo generator drives (output on CH2 while it plays a sine): a second-order
/// low-pass with a resonance.
pub const DUT_F0: f64 = 5_000.0;
pub const DUT_Q: f64 = 1.5;

/// Complex gain of the demo circuit at `freq`.
pub fn dut_response(freq: f64) -> rustfft::num_complex::Complex64 {
    let s = rustfft::num_complex::Complex64::new(0.0, freq / DUT_F0);
    (s * s + s / DUT_Q + 1.0).inv()
}

const F: f64 = 1000.0;
const HIGH: f64 = 3.3;
const TAU: f64 = 120e-6;
const EDGE: f64 = 1e-6;

/// What a command produced besides new settings.
pub enum DemoEvent {
    Notice(String),
    Screenshot(Vec<u8>),
    Refused(String),
}

pub struct DemoScope {
    enabled: [bool; 2],
    vdiv: [f64; 2],
    offset: [i32; 2],
    timebase: f64,
    trigger_source: usize,
    trigger_level: f64,
    slope: Slope,
    sweep: Sweep,
    running: bool,
    single_armed: bool,
    last: Option<Acquisition>,
    rng: u64,
    clock: f64,
    props: BTreeMap<Prop, String>,
    arb: [Vec<f64>; 4],
}

fn default_props() -> BTreeMap<Prop, String> {
    use Prop::*;
    let mut m = BTreeMap::new();
    let mut put = |p: Prop, v: &str| {
        m.insert(p, v.to_string());
    };
    for ch in 1..=2 {
        put(Coupling(ch), "DC");
        put(BwLimit(ch), "OFF");
        put(Invert(ch), "OFF");
        put(Probe(ch), "10");
    }
    put(AcqType, "NORMal");
    put(AcqCount, "16");
    put(AcqPoints, "4000");
    put(TbMode, "MAIN");
    put(TbPosition, "0.000000e+00");
    put(TrigMode, "EDGE");
    put(Holdoff, "1.000000e-07");
    put(NReject, "OFF");
    for (p, v) in [
        (PulseSource, "CHANnel1"),
        (PulsePolarity, "POSItive"),
        (PulseWhen, "GREAt"),
        (PulseWidth, "1.000000e-04"),
        (PulseLevel, "1.600000e+00"),
        (SlopeSource, "CHANnel1"),
        (SlopePolarity, "POSItive"),
        (SlopeWhen, "GREAt"),
        (SlopeWidth, "1.000000e-05"),
        (SlopeHigh, "2.500000e+00"),
        (SlopeLow, "5.000000e-01"),
        (TimeoutSource, "CHANnel1"),
        (TimeoutPolarity, "POSItive"),
        (TimeoutWidth, "1.000000e-03"),
        (TimeoutLevel, "1.600000e+00"),
        (WindowSource, "CHANnel1"),
        (WindowHigh, "2.500000e+00"),
        (WindowLow, "5.000000e-01"),
        (IntervalSource, "CHANnel1"),
        (IntervalSlope, "RISIng"),
        (IntervalWhen, "GREAt"),
        (IntervalTime, "1.000000e-03"),
        (IntervalLevel, "1.600000e+00"),
        (RuntSource, "CHANnel1"),
        (RuntPolarity, "POSItive"),
        (RuntWhen, "GREAt"),
        (RuntTime, "1.000000e-06"),
        (RuntHigh, "2.500000e+00"),
        (RuntLow, "5.000000e-01"),
        (TvSource, "CHANnel1"),
        (TvStandard, "PAL"),
        (TvMode, "ALINes"),
        (TvPolarity, "POSItive"),
        (TvLine, "1"),
        (DdsOutput, "OFF"),
        (DdsType, "SINE"),
        (DdsFreq, "1000.000000"),
        (DdsAmp, "2.000000"),
        (DdsOffset, "0.000000"),
        (DdsDuty, "50.000000"),
        (DdsModOn, "OFF"),
        (DdsModType, "AM"),
        (DdsModWave, "SINE"),
        (DdsModFreq, "100.000000"),
        (DdsModDepth, "50.000000"),
        (DdsBurstOn, "OFF"),
        (DdsBurstType, "N_CYCLE"),
        (DdsBurstCount, "1"),
        (DdsBurstSource, "MANU"),
        (DdsBurstSlope, "RAISING"),
        (DdsBurstGate, "POSITIVE"),
    ] {
        put(p, v);
    }
    m
}

impl Default for DemoScope {
    fn default() -> Self {
        Self {
            enabled: [true, true],
            vdiv: [1.0, 1.0],
            offset: [-85, 10],
            timebase: 200e-6,
            trigger_source: 2,
            trigger_level: 1.6,
            slope: Slope::Rising,
            sweep: Sweep::Auto,
            running: true,
            single_armed: false,
            last: None,
            rng: 0x9E37_79B9_7F4A_7C15,
            clock: 0.0,
            props: default_props(),
            arb: std::array::from_fn(|k| crate::awg::generate(crate::awg::Shape::ALL[k + 1], 1.0, 0.5, 1)),
        }
    }
}

/// The two demo signals at time `t` (seconds, any origin).
fn signals(t: f64) -> [f64; 2] {
    let period = 1.0 / F;
    let h = period / 2.0;
    let ph = t.rem_euclid(period);
    // square with linear edges of EDGE seconds
    let sq = if ph < EDGE {
        HIGH * ph / EDGE
    } else if ph < h {
        HIGH
    } else if ph < h + EDGE {
        HIGH * (1.0 - (ph - h) / EDGE)
    } else {
        0.0
    };
    // steady-state RC response to the square
    let e = (-h / TAU).exp();
    let lo = HIGH * e / (1.0 + e);
    let hi = HIGH / (1.0 + e);
    let rc = if ph < h { HIGH + (lo - HIGH) * (-ph / TAU).exp() } else { hi * (-(ph - h) / TAU).exp() };
    let hum = 0.04 * (std::f64::consts::TAU * 50.0 * t).sin();
    [rc + hum, sq]
}

impl DemoScope {
    pub fn props(&self) -> &BTreeMap<Prop, String> {
        &self.props
    }

    fn num(&self, p: Prop) -> f64 {
        self.props.get(&p).and_then(|v| v.trim().parse().ok()).unwrap_or(0.0)
    }

    fn on(&self, p: Prop) -> bool {
        self.props.get(&p).is_some_and(|v| v.eq_ignore_ascii_case("ON") || v == "1")
    }

    fn noise(&mut self) -> f64 {
        // xorshift, summed for a rough bell shape in ±1
        let mut s = 0.0;
        for _ in 0..3 {
            self.rng ^= self.rng << 13;
            self.rng ^= self.rng >> 7;
            self.rng ^= self.rng << 17;
            s += (self.rng as f64 / u64::MAX as f64) * 2.0 - 1.0;
        }
        s / 3.0
    }

    /// True while the generator plays a plain sine: the demo circuit's output is then on CH2.
    fn dut_on(&self) -> bool {
        self.on(Prop::DdsOutput)
            && !self.on(Prop::DdsModOn)
            && self.props.get(&Prop::DdsType).is_some_and(|t| t.eq_ignore_ascii_case("SINE"))
    }

    /// The demo circuit's output at time `t`: the generator's sine through [`dut_response`].
    fn dut(&self, t: f64) -> Option<f64> {
        if !self.dut_on() {
            return None;
        }
        let f = self.num(Prop::DdsFreq).max(1e-3);
        let h = dut_response(f);
        let amp = self.num(Prop::DdsAmp) / 2.0;
        Some(self.num(Prop::DdsOffset) + amp * h.norm() * (std::f64::consts::TAU * f * t + h.arg()).sin())
    }

    /// Period of what a channel shows, for the trigger search.
    fn source_period(&self, src: usize) -> f64 {
        let generator = self.on(Prop::DdsOutput) && (src == 1 || self.dut_on());
        if generator { 1.0 / self.num(Prop::DdsFreq).max(1e-3) } else { 1.0 / F }
    }

    /// The simulated generator output at time `t`, if it is on.
    fn generator(&self, t: f64, noise: f64) -> Option<f64> {
        if !self.on(Prop::DdsOutput) {
            return None;
        }
        let f = self.num(Prop::DdsFreq).max(1e-3);
        let amp = self.num(Prop::DdsAmp);
        let off = self.num(Prop::DdsOffset);
        let duty = (self.num(Prop::DdsDuty) / 100.0).clamp(0.01, 0.99);
        let ph = (t * f).rem_euclid(1.0);
        let ty = self.props.get(&Prop::DdsType).map(|s| s.to_ascii_uppercase()).unwrap_or_default();
        let unit = match ty.as_str() {
            "SINE" => (std::f64::consts::TAU * ph).sin(),
            "SQUARE" | "SQUA" => {
                if ph < duty {
                    1.0
                } else {
                    -1.0
                }
            }
            "RAMP" => {
                if ph < duty {
                    -1.0 + 2.0 * ph / duty
                } else {
                    1.0 - 2.0 * (ph - duty) / (1.0 - duty)
                }
            }
            "EXP" => 2.0 * (-5.0 * ph).exp() - 1.0,
            "NOISE" | "NOIS" => noise,
            "DC" => 0.0,
            arb if arb.starts_with("ARB") => {
                let k = arb[3..].parse::<usize>().unwrap_or(1).clamp(1, 4) - 1;
                let w = &self.arb[k];
                w[((ph * w.len() as f64) as usize).min(w.len() - 1)]
            }
            _ => 0.0,
        };
        let mut v = unit * amp / 2.0 + off;
        if self.on(Prop::DdsModOn) && ty != "DC" {
            let m = (std::f64::consts::TAU * self.num(Prop::DdsModFreq) * t).sin();
            let depth = self.num(Prop::DdsModDepth) / 100.0;
            v = off + (v - off) * (1.0 + depth * m) / (1.0 + depth);
        }
        Some(v)
    }

    pub fn apply(&mut self, cmd: &Command) -> Option<DemoEvent> {
        match cmd {
            Command::Run => {
                self.running = true;
                self.single_armed = false;
            }
            Command::Stop => self.running = false,
            Command::Single => {
                self.sweep = Sweep::Single;
                self.running = true;
                self.single_armed = true;
            }
            Command::AutoSetup => {
                let fresh = DemoScope::default();
                self.enabled = fresh.enabled;
                self.vdiv = fresh.vdiv;
                self.offset = fresh.offset;
                self.timebase = fresh.timebase;
                self.trigger_source = fresh.trigger_source;
                self.trigger_level = fresh.trigger_level;
                self.running = true;
            }
            Command::ChannelDisplay(ch, on) => self.enabled[ch - 1] = *on,
            Command::ChannelScale(ch, v) => self.vdiv[ch - 1] = v.clamp(1e-3, 100.0),
            Command::ChannelOffset(ch, v) => {
                self.offset[ch - 1] = (v / self.vdiv[ch - 1] * COUNTS_PER_DIV).round().clamp(-250.0, 250.0) as i32
            }
            Command::Timebase(s) => self.timebase = s.clamp(5e-9, 50.0),
            Command::TriggerSource(ch) => self.trigger_source = *ch,
            Command::TriggerLevel(v) => self.trigger_level = *v,
            Command::TriggerSlope(s) => self.slope = *s,
            Command::TriggerSweep(s) => {
                self.sweep = *s;
                if *s == Sweep::Single {
                    self.single_armed = true;
                }
            }
            Command::Set(p, v) => {
                let Some(cmd) = p.command(v) else {
                    return Some(DemoEvent::Refused(format!("{} does not take {v:?}", p.scpi())));
                };
                let arg = cmd.split_once(' ').map_or(String::new(), |(_, a)| a.to_string());
                let printed = match p.kind() {
                    Kind::Number(_) => arg.parse::<f64>().map_or(arg.clone(), |x| format!("{x:.6e}")),
                    _ => arg,
                };
                self.props.insert(*p, printed);
            }
            Command::UploadArb(slot, points) => {
                let k = (*slot).clamp(1, 4) as usize;
                self.arb[k - 1] = crate::awg::resample(points);
                self.props.insert(Prop::DdsType, format!("ARB{k}"));
                return Some(DemoEvent::Notice(format!("Loaded the waveform into ARB{k} (demo)")));
            }
            Command::Screenshot => {
                if self.last.is_none() {
                    self.acquire();
                }
                return Some(DemoEvent::Screenshot(self.screen_bmp()));
            }
            Command::Refresh(_) | Command::RefreshGenerator | Command::ForceTrigger => {}
        }
        None
    }

    pub fn settings(&self) -> Settings {
        let dx = self.timebase * RECORD_DIVS / POINTS as f64;
        Settings {
            timebase: self.timebase,
            x_increment: dx,
            x_origin: POINTS as f64 / 2.0 * dx - self.num(Prop::TbPosition),
            trigger_source: self.trigger_source,
            trigger_level: self.trigger_level,
            trigger_slope: self.slope,
            trigger_sweep: self.sweep,
            probe: [self.num(Prop::Probe(1)).max(1.0), self.num(Prop::Probe(2)).max(1.0)],
            coupling: [
                self.props.get(&Prop::Coupling(1)).cloned().unwrap_or_default(),
                self.props.get(&Prop::Coupling(2)).cloned().unwrap_or_default(),
            ],
        }
    }

    /// One channel's value at `t`, after coupling and invert.
    fn channel(&self, ch: usize, t: f64, noise: f64) -> f64 {
        let raw = if ch == 1 { self.generator(t, noise).unwrap_or_else(|| signals(t)[0]) } else { self.dut(t).unwrap_or_else(|| signals(t)[1]) };
        let coupling = self.props.get(&Prop::Coupling(ch as u8)).map(|s| s.to_ascii_uppercase()).unwrap_or_default();
        let v = match coupling.as_str() {
            "GND" => 0.0,
            // the demo signals average about half their high level
            "AC" => {
                let generator = if ch == 2 { self.dut_on() } else { self.on(Prop::DdsOutput) };
                raw - if generator { self.num(Prop::DdsOffset) } else { HIGH / 2.0 }
            }
            _ => raw,
        };
        if self.on(Prop::Invert(ch as u8)) { -v } else { v }
    }

    /// Time (within one period) where the trigger source crosses the level, if it does.
    fn trigger_time(&self) -> Option<f64> {
        let src = self.trigger_source.clamp(1, 2);
        let period = self.source_period(src);
        let steps = 4000;
        let dt = period / steps as f64;
        let wanted = |a: f64, b: f64| match self.slope {
            Slope::Rising => a < self.trigger_level && b >= self.trigger_level,
            Slope::Falling => a > self.trigger_level && b <= self.trigger_level,
            Slope::Either => (a < self.trigger_level) != (b < self.trigger_level),
        };
        // hum makes the CH1 waveform drift a little, so look at the clean part of the signal
        let at = |t: f64| self.channel(src, t, 0.0) - if src == 1 && !self.on(Prop::DdsOutput) { 0.04 * (std::f64::consts::TAU * 50.0 * t).sin() } else { 0.0 };
        (0..steps).map(|i| i as f64 * dt).find(|&t| wanted(at(t), at(t + dt))).map(|t| t + dt / 2.0)
    }

    /// The next record, or the last one again while stopped.
    pub fn acquire(&mut self) -> (Acquisition, Settings) {
        let settings = self.settings();
        if !self.running
            && let Some(last) = &self.last
        {
            let mut acq = last.clone();
            acq.header.running = false;
            return (acq, settings);
        }
        let dx = settings.x_increment;
        let trig = self.trigger_time();
        self.clock += 0.5 + 0.1 * self.noise().abs();
        let src_period = self.source_period(self.trigger_source.clamp(1, 2));
        let (t0, triggered) = match trig {
            Some(t) => (t + (self.clock / src_period).floor() * src_period, true),
            None if self.sweep == Sweep::Auto => (self.clock, false),
            None => {
                // Normal/Single without a trigger: nothing new
                if let Some(last) = &self.last {
                    return (last.clone(), settings);
                }
                (self.clock, false)
            }
        };
        let jitter = 2e-9 * self.noise();
        let mut traces = Vec::new();
        for ch in 1..=2usize {
            if !self.enabled[ch - 1] {
                continue;
            }
            let k = COUNTS_PER_DIV / self.vdiv[ch - 1];
            let off = self.offset[ch - 1] as f64;
            let samples = (0..POINTS)
                .map(|i| {
                    let t = t0 + jitter + i as f64 * dx - settings.x_origin;
                    let n = self.noise();
                    let v = self.channel(ch, t, n);
                    (v * k + off + 0.45 * self.noise()).round().clamp(-128.0, 127.0) as i8
                })
                .collect();
            traces.push(Trace { channel: ch, samples });
        }
        let mut vdiv = [0.0; 4];
        vdiv[..2].copy_from_slice(&self.vdiv);
        let mut enabled = [false; 4];
        enabled[..2].copy_from_slice(&self.enabled);
        let header = Header {
            running: self.running,
            triggered,
            total: 99 + traces.iter().map(|t| t.samples.len()).sum::<usize>(),
            offsets: [self.offset[0], self.offset[1], 0, 0],
            volts_per_div: vdiv,
            enabled,
            sample_rate: 1.0 / dx,
        };
        let acq = Acquisition { header, traces };
        if self.sweep == Sweep::Single && self.single_armed && triggered {
            self.single_armed = false;
            self.running = false;
        }
        self.last = Some(acq.clone());
        (acq, settings)
    }

    /// A stand-in for the scope's LCD capture: the last record drawn on an 800×480 screen.
    fn screen_bmp(&self) -> Vec<u8> {
        let (w, h) = (800u32, 480u32);
        let mut img = image::RgbImage::from_pixel(w, h, image::Rgb([0, 0, 0]));
        for gx in 0..=14 {
            for y in (40..440).step_by(4) {
                img.put_pixel(50 + gx * 50, y, image::Rgb([60, 60, 60]));
            }
        }
        for gy in 0..=8 {
            for x in (50..750).step_by(4) {
                img.put_pixel(x, 40 + gy * 50, image::Rgb([60, 60, 60]));
            }
        }
        if let Some(acq) = &self.last {
            for t in &acq.traces {
                let color = if t.channel == 1 { image::Rgb([255, 255, 0]) } else { image::Rgb([0, 255, 0]) };
                let n = t.samples.len().max(1);
                for (i, &s) in t.samples.iter().enumerate() {
                    let x = 50 + (i as u32 * 700 / n as u32).min(699);
                    let y = (240.0 - s as f64 * 2.0).clamp(40.0, 439.0) as u32;
                    img.put_pixel(x, y, color);
                }
            }
        }
        let mut out = std::io::Cursor::new(Vec::new());
        let _ = img.write_to(&mut out, image::ImageFormat::Bmp);
        out.into_inner()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::measure;
    use crate::props::Value;

    #[test]
    fn demo_record_reads_like_the_scope() {
        let mut d = DemoScope::default();
        let (acq, s) = d.acquire();
        assert_eq!(acq.points(), POINTS);
        assert!((s.x_increment - 0.8e-6).abs() < 1e-12);
        let ch2 = acq.volts(2).unwrap();
        let m = measure(&ch2, acq.header.sample_rate, acq.volts_per_count(2)).unwrap();
        assert!((m.freq.unwrap() - 1000.0).abs() < 5.0, "{m:?}");
        assert!((m.vamp - HIGH).abs() < 0.1, "{m:?}");
        assert!(acq.header.triggered);
        // trigger at t = 0: CH2 rises through the level in the middle of the record
        let mid = POINTS / 2;
        assert!(ch2[mid - 5] < 1.6 && ch2[mid + 5] > 1.6, "{:?}", &ch2[mid - 5..mid + 5]);
    }

    #[test]
    fn commands_change_the_record() {
        let mut d = DemoScope::default();
        d.apply(&Command::ChannelDisplay(1, false));
        d.apply(&Command::Timebase(1e-3));
        let (acq, s) = d.acquire();
        assert_eq!(acq.traces.len(), 1);
        assert_eq!(s.timebase, 1e-3);
        d.apply(&Command::Stop);
        let (a2, _) = d.acquire();
        assert_eq!(a2.traces, acq.traces);
        assert!(!a2.header.running);
    }

    #[test]
    fn generator_drives_ch1() {
        let mut d = DemoScope::default();
        d.apply(&Command::Set(Prop::DdsFreq, Value::Num(2000.0)));
        d.apply(&Command::Set(Prop::DdsAmp, Value::Num(2.0)));
        d.apply(&Command::Set(Prop::DdsOutput, Value::On(true)));
        let (acq, _) = d.acquire();
        let v = acq.volts(1).unwrap();
        let m = measure(&v, acq.header.sample_rate, acq.volts_per_count(1)).unwrap();
        assert!((m.freq.unwrap() - 2000.0).abs() < 20.0, "{m:?}");
        assert!((m.vpp - 2.0).abs() < 0.15, "{m:?}");
        assert!(matches!(d.apply(&Command::Set(Prop::Coupling(1), Value::Word("bogus".into()))), Some(DemoEvent::Refused(_))));
        assert!(matches!(d.apply(&Command::Screenshot), Some(DemoEvent::Screenshot(b)) if b.starts_with(b"BM")));
    }
}
