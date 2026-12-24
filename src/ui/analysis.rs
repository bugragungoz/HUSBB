//! What HUSBB computes from the records on the PC: averaging and envelope, the math channel,
//! measurements with statistics and trend, spectra, persistence, and the record history.
//!
//! Live records advance the accumulators; history records (when browsing on hold) are shown raw.

use std::collections::{HashMap, VecDeque};
use std::sync::{OnceLock, RwLock};
use std::time::Instant;

use eframe::egui::{Color32, ColorImage};
use serde::{Deserialize, Serialize};

use husbb::acquire::Frame;
use husbb::decode::{self, Annotation, CanCfg, SpiCfg, UartCfg};
use husbb::dsp::{self, MathOp, Stats};
use husbb::harmonics::{self, About, Harmonics};
use husbb::measure::{self, Cycles, Measurements, PairMeasurements, ceil_125};
use husbb::power::{self, OfOrder, Power};
use husbb::protocol::COUNTS_PER_DIV;
use husbb::spectrum::{Averager, Combine, Distortion, Spectrum, Window, db};
use husbb::standards::Standard;

use super::theme;

// --- configuration ----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Ch1,
    Ch2,
    Math,
}

/// The user's names for CH1, CH2 and MATH ("Vin"; empty for none). Set from the settings each
/// frame and read wherever a trace is named for people (screen, table, graphs, reports); commands,
/// file columns and the remote control keep CH1, CH2 and MATH.
static NAMES: RwLock<[String; 3]> = RwLock::new([String::new(), String::new(), String::new()]);

/// The longest name kept, in characters.
pub const NAME_MAX: usize = 16;

/// The name in `names` for `src`: trimmed and cut to `NAME_MAX`; none when blank.
fn name_in(names: &[String; 3], src: Source) -> Option<String> {
    let n = names[src.index()].trim();
    (!n.is_empty()).then(|| n.chars().take(NAME_MAX).collect())
}

pub fn set_names(names: &[String; 3]) {
    let differs = NAMES.read().map(|n| *n != *names).unwrap_or(true);
    if differs && let Ok(mut n) = NAMES.write() {
        n.clone_from(names);
    }
}

impl Source {
    pub const ALL: [Source; 3] = [Source::Ch1, Source::Ch2, Source::Math];

    /// The name the user gave the trace, if any.
    pub fn user_name(self) -> Option<String> {
        name_in(&*NAMES.read().ok()?, self)
    }

    /// The trace's name for people: the user's ("Vin") or its own (CH1).
    pub fn display(self) -> String {
        self.user_name().unwrap_or_else(|| self.label().to_string())
    }

    /// The trace's own name: CH1, CH2, MATH.
    pub fn label(self) -> &'static str {
        match self {
            Source::Ch1 => "CH1",
            Source::Ch2 => "CH2",
            Source::Math => "MATH",
        }
    }

    pub fn color(self) -> Color32 {
        match self {
            Source::Ch1 => theme::p().ch1,
            Source::Ch2 => theme::p().ch2,
            Source::Math => theme::p().math,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn channel(self) -> Option<usize> {
        match self {
            Source::Ch1 => Some(1),
            Source::Ch2 => Some(2),
            Source::Math => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AcqMode {
    Normal,
    Average,
    Envelope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Persist {
    Off,
    Short,
    Medium,
    Long,
    Infinite,
}

impl Persist {
    pub const ALL: [Persist; 5] = [Persist::Off, Persist::Short, Persist::Medium, Persist::Long, Persist::Infinite];

    pub fn label(self) -> &'static str {
        match self {
            Persist::Off => "Off",
            Persist::Short => "1 s",
            Persist::Medium => "5 s",
            Persist::Long => "30 s",
            Persist::Infinite => "Infinite",
        }
    }

    fn tau(self) -> Option<f64> {
        match self {
            Persist::Off => Some(0.0),
            Persist::Short => Some(1.0),
            Persist::Medium => Some(5.0),
            Persist::Long => Some(30.0),
            Persist::Infinite => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MathCfg {
    pub op: MathOp,
    /// Input of one-input functions (1 or 2).
    pub src: usize,
    /// Low-pass corner, Hz.
    pub cutoff: f64,
}

impl Default for MathCfg {
    fn default() -> Self {
        Self { op: MathOp::Off, src: 1, cutoff: 10e3 }
    }
}

/// The frequencies the spectrum shows while it is not zoomed by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FftSpan {
    /// The main source's fundamental and its harmonics up to the tenth.
    #[default]
    Harmonics,
    /// Up to half the sample rate.
    Whole,
}

/// What the height of a harmonic's bar stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Level {
    /// Its share of the fundamental.
    #[default]
    Percent,
    /// RMS volts.
    Rms,
    /// Decibels under the fundamental.
    Db,
    /// What it carries of the power, in watts: one channel measures a voltage, the other a current.
    Watts,
}

/// The harmonics as bars, as a power analyser shows them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HarmCfg {
    /// Shown in the place of the spectrum.
    pub on: bool,
    /// The last order shown.
    pub orders: usize,
    pub level: Level,
    /// The fundamental in Hz when it is told; looked for in the record otherwise.
    pub f0: Option<f64>,
    /// Where the scale ends: 1 at the fundamental's height, less to see small harmonics.
    pub top: f64,
    /// Where the scale in decibels starts, under the fundamental.
    pub depth: f64,
    /// Whose limits stand at the bars.
    pub limits: Standard,
}

impl Default for HarmCfg {
    fn default() -> Self {
        Self { on: false, orders: 25, level: Level::Percent, f0: None, top: 1.0, depth: 60.0, limits: Standard::Off }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FftCfg {
    pub window: Window,
    pub combine: Combine,
    /// Spectra shown, by source (CH1, CH2, MATH).
    pub show: [bool; 3],
    pub log_freq: bool,
    pub span: FftSpan,
    pub peaks: usize,
    /// Source of the peak table and distortion figures.
    pub main: Source,
    /// Top of the dB scale, dBV.
    pub ref_db: f64,
    /// Spectrogram of the main source under the spectrum.
    pub waterfall: bool,
    pub harmonics: HarmCfg,
}

impl FftCfg {
    /// Whether records combined with `other` go on as they are with these settings: the scales of
    /// the axes, say, change nothing about them.
    fn combines_like(&self, other: &FftCfg) -> bool {
        let of = |c: &FftCfg| (c.window, c.combine, c.show, c.main, c.waterfall, c.harmonics.f0);
        of(self) == of(other)
    }

    /// The sources whose harmonics are wanted: those shown as bars, and the main one always, for
    /// its fundamental and its THD.
    pub fn harmonics_of(&self) -> [bool; 3] {
        let both = |s: Source| self.harmonics.level == Level::Watts && s != Source::Math;
        Source::ALL.map(|s| s == self.main || self.harmonics.on && (self.show[s.index()] || both(s)))
    }

    /// What the view shows of what `there` is (spectra, or harmonics): of the sources switched
    /// on, or of the main one when that is nothing.
    pub fn shown<'a, T>(&self, there: &'a [(Source, T)]) -> Vec<&'a (Source, T)> {
        let of = |f: &dyn Fn(Source) -> bool| there.iter().filter(|(s, _)| f(*s)).collect::<Vec<_>>();
        let on = of(&|s| self.show[s.index()]);
        if on.is_empty() { of(&|s| s == self.main) } else { on }
    }
}

impl Default for FftCfg {
    fn default() -> Self {
        Self {
            window: Window::Hann,
            combine: Combine::Off,
            show: [true, true, false],
            log_freq: false,
            span: FftSpan::Harmonics,
            peaks: 5,
            main: Source::Ch1,
            ref_db: 20.0,
            waterfall: false,
            harmonics: HarmCfg::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Protocol {
    Off,
    Uart,
    I2c,
    Spi,
    Can,
    Lin,
    OneWire,
}

impl Protocol {
    pub const ALL: [Protocol; 7] = [Protocol::Off, Protocol::Uart, Protocol::I2c, Protocol::Spi, Protocol::Can, Protocol::Lin, Protocol::OneWire];

    pub fn label(self) -> &'static str {
        match self {
            Protocol::Off => "Off",
            Protocol::Uart => "UART",
            Protocol::I2c => "I2C",
            Protocol::Spi => "SPI",
            Protocol::Can => "CAN",
            Protocol::Lin => "LIN",
            Protocol::OneWire => "1-Wire",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DecodeCfg {
    pub protocol: Protocol,
    /// UART, CAN or LIN line, I2C SDA, or SPI clock (the other channel is SCL / data).
    pub channel: usize,
    pub uart: UartCfg,
    pub spi: SpiCfg,
    pub can: CanCfg,
}

impl Default for DecodeCfg {
    fn default() -> Self {
        Self { protocol: Protocol::Off, channel: 1, uart: UartCfg::default(), spi: SpiCfg::default(), can: CanCfg::default() }
    }
}

/// The part of the record the measurements are taken over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Gate {
    #[default]
    Record,
    /// What the screen shows: the zoomed part, or the whole record.
    Screen,
    /// Between the two time cursors.
    Cursors,
}

impl Gate {
    pub const ALL: [Gate; 3] = [Gate::Record, Gate::Screen, Gate::Cursors];

    pub fn label(self) -> &'static str {
        match self {
            Gate::Record => "Whole record",
            Gate::Screen => "Screen",
            Gate::Cursors => "Between the cursors",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Gate::Record => "Every sample of the record",
            Gate::Screen => "The part of the record on the screen: zoom in (drag a box, or the wheel) to measure a part of it",
            Gate::Cursors => "Between the time cursors A and B (turns them on); the rest of the screen is dimmed",
        }
    }
}

/// Sample range `a..b` of a record of `n` samples that lies in the time span `t`, if the span
/// holds at least three samples.
pub fn gate_range(t: (f64, f64), t0: f64, dt: f64, n: usize) -> Option<(usize, usize)> {
    let (lo, hi) = (t.0.min(t.1), t.0.max(t.1));
    if !(lo.is_finite() && hi.is_finite() && dt > 0.0) {
        return None;
    }
    let a = ((lo - t0) / dt - 1e-9).ceil().clamp(0.0, n as f64) as usize;
    let b = (((hi - t0) / dt + 1e-9).floor() + 1.0).clamp(0.0, n as f64) as usize;
    (b >= a + 3).then_some((a, b))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProcCfg {
    /// Volts at the probe for each ampere, of a channel that shows a current.
    pub ohms: [Option<f64>; 2],
    /// Measurements over this time span only (seconds on the screen's axis); `None`: the whole
    /// record.
    pub gate: Option<(f64, f64)>,
    /// Statistics of timing measurements count every cycle of a record, not the record's mean.
    pub per_cycle: bool,
    pub mode: AcqMode,
    pub avg_n: usize,
    pub math: MathCfg,
    /// The math formula (a hash of its text, so that a new formula is a new configuration; the
    /// parsed formula is in the pipeline) and its unit.
    pub formula: u64,
    pub formula_unit: &'static str,
    pub fft: FftCfg,
    pub need_fft: bool,
    /// Sources whose harmonics are worked out.
    pub harmonics: [bool; 3],
    pub decode: DecodeCfg,
}

/// `text`, cut to `n` characters with an ellipsis.
fn clip(text: &str, n: usize) -> String {
    if text.chars().count() > n { format!("{}...", text.chars().take(n.saturating_sub(3)).collect::<String>()) } else { text.to_string() }
}

/// Units a math formula can be given.
pub const MATH_UNITS: [&str; 10] = ["V", "A", "W", "Ω", "V²", "V/V", "dB", "°", "%", ""];

/// The unit of a formula as a static string; unknown names read as volts.
pub fn math_unit(name: &str) -> &'static str {
    MATH_UNITS.iter().copied().find(|u| *u == name).unwrap_or("V")
}

pub fn formula_hash(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.trim().hash(&mut h);
    h.finish()
}

/// What a channel is connected to.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sensor {
    /// A shunt or a current probe: the channel shows amperes.
    pub current: bool,
    /// Volts for each ampere: the shunt in ohms.
    pub ohms: f64,
}

impl Default for Sensor {
    fn default() -> Self {
        Self { current: false, ohms: 1.0 }
    }
}

impl Sensor {
    pub fn divisor(&self) -> Option<f64> {
        (self.current && self.ohms.is_finite() && self.ohms > 0.0).then_some(self.ohms)
    }

    /// The unit the channel shows.
    pub fn unit(&self) -> &'static str {
        if self.divisor().is_some() { "A" } else { "V" }
    }
}

/// The unit of a level in decibels of something in `unit`: over 1 V, or over 1 A or whatever it is.
pub fn level_unit(unit: &str) -> &'static str {
    if unit == "V" { "dBV" } else { "dB" }
}

// --- measurements ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MeasKind {
    Freq,
    Period,
    Vpp,
    Vmax,
    Vmin,
    Vtop,
    Vbase,
    Vamp,
    Vavg,
    Vrms,
    Vac,
    Duty,
    NegDuty,
    PosWidth,
    NegWidth,
    Rise,
    Fall,
    Overshoot,
    Preshoot,
    Delay,
    Phase,
    Middle,
    CycleMean,
    CycleRms,
    Dbv,
    Dbu,
    Dbm,
    TMax,
    TMin,
    SlewRise,
    SlewFall,
    Upper,
    Lower,
    Area,
    CycleArea,
    Crest,
    PosPulses,
    NegPulses,
    RisingEdges,
    FallingEdges,
    BurstWidth,
    Thd,
    RealPower,
    ApparentPower,
    ReactivePower,
    PowerFactor,
    CosPhi,
}

impl MeasKind {
    pub const VOLTAGE: [MeasKind; 23] = [
        MeasKind::Vpp,
        MeasKind::Vmax,
        MeasKind::Vmin,
        MeasKind::Vtop,
        MeasKind::Vbase,
        MeasKind::Vamp,
        MeasKind::Upper,
        MeasKind::Middle,
        MeasKind::Lower,
        MeasKind::Vavg,
        MeasKind::Vrms,
        MeasKind::Vac,
        MeasKind::CycleMean,
        MeasKind::CycleRms,
        MeasKind::Overshoot,
        MeasKind::Preshoot,
        MeasKind::Area,
        MeasKind::CycleArea,
        MeasKind::Crest,
        MeasKind::Thd,
        MeasKind::Dbv,
        MeasKind::Dbu,
        MeasKind::Dbm,
    ];
    pub const TIME: [MeasKind; 17] = [
        MeasKind::Freq,
        MeasKind::Period,
        MeasKind::Duty,
        MeasKind::NegDuty,
        MeasKind::PosWidth,
        MeasKind::NegWidth,
        MeasKind::Rise,
        MeasKind::Fall,
        MeasKind::SlewRise,
        MeasKind::SlewFall,
        MeasKind::TMax,
        MeasKind::TMin,
        MeasKind::BurstWidth,
        MeasKind::PosPulses,
        MeasKind::NegPulses,
        MeasKind::RisingEdges,
        MeasKind::FallingEdges,
    ];
    pub const PAIR: [MeasKind; 2] = [MeasKind::Delay, MeasKind::Phase];

    /// Of a voltage and a current.
    pub const POWER: [MeasKind; 5] = [MeasKind::RealPower, MeasKind::ApparentPower, MeasKind::ReactivePower, MeasKind::PowerFactor, MeasKind::CosPhi];

    /// Every kind, in the order of the lists above.
    pub fn all() -> impl Iterator<Item = MeasKind> {
        MeasKind::VOLTAGE.into_iter().chain(MeasKind::TIME).chain(MeasKind::PAIR).chain(MeasKind::POWER)
    }

    /// The name in remote commands, SCPI style: the short form in capitals (`FREQuency` takes
    /// `FREQ` and `FREQUENCY`).
    pub fn scpi(self) -> &'static str {
        match self {
            MeasKind::Freq => "FREQuency",
            MeasKind::Period => "PERiod",
            MeasKind::Vpp => "VPP",
            MeasKind::Vmax => "VMAX",
            MeasKind::Vmin => "VMIN",
            MeasKind::Vtop => "VTOP",
            MeasKind::Vbase => "VBASe",
            MeasKind::Vamp => "VAMPlitude",
            MeasKind::Vavg => "VAVerage",
            MeasKind::Vrms => "VRMS",
            MeasKind::Vac => "VACRms",
            MeasKind::Duty => "PDUTy",
            MeasKind::NegDuty => "NDUTy",
            MeasKind::PosWidth => "PWIDth",
            MeasKind::NegWidth => "NWIDth",
            MeasKind::Rise => "RTIMe",
            MeasKind::Fall => "FTIMe",
            MeasKind::Overshoot => "OVERshoot",
            MeasKind::Preshoot => "PREShoot",
            MeasKind::Delay => "DELay",
            MeasKind::Phase => "PHASe",
            MeasKind::Middle => "VMID",
            MeasKind::CycleMean => "CMEan",
            MeasKind::CycleRms => "CRMS",
            MeasKind::Dbv => "DBV",
            MeasKind::Dbu => "DBU",
            MeasKind::Dbm => "DBM",
            MeasKind::TMax => "TVMAX",
            MeasKind::TMin => "TVMIN",
            MeasKind::SlewRise => "PSLew",
            MeasKind::SlewFall => "NSLew",
            MeasKind::Upper => "VUPPer",
            MeasKind::Lower => "VLOWer",
            MeasKind::Area => "AREA",
            MeasKind::CycleArea => "CARea",
            MeasKind::Crest => "CRESt",
            MeasKind::PosPulses => "PPULses",
            MeasKind::NegPulses => "NPULses",
            MeasKind::RisingEdges => "REDGes",
            MeasKind::FallingEdges => "FEDGes",
            MeasKind::BurstWidth => "BWIDth",
            MeasKind::Thd => "THD",
            MeasKind::RealPower => "PACTive",
            MeasKind::ApparentPower => "PAPParent",
            MeasKind::ReactivePower => "PREactive",
            MeasKind::PowerFactor => "PFACtor",
            MeasKind::CosPhi => "COSPhi",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            MeasKind::Freq => "Frequency",
            MeasKind::Period => "Period",
            MeasKind::Vpp => "Peak-peak",
            MeasKind::Vmax => "Maximum",
            MeasKind::Vmin => "Minimum",
            MeasKind::Vtop => "Top",
            MeasKind::Vbase => "Base",
            MeasKind::Vamp => "Amplitude",
            MeasKind::Vavg => "Mean",
            MeasKind::Vrms => "RMS",
            MeasKind::Vac => "AC RMS",
            MeasKind::Duty => "+Duty",
            MeasKind::NegDuty => "-Duty",
            MeasKind::PosWidth => "+Width",
            MeasKind::NegWidth => "-Width",
            MeasKind::Rise => "Rise time",
            MeasKind::Fall => "Fall time",
            MeasKind::Overshoot => "Overshoot",
            MeasKind::Preshoot => "Preshoot",
            MeasKind::Delay => "Delay",
            MeasKind::Phase => "Phase",
            MeasKind::Middle => "Middle",
            MeasKind::CycleMean => "Cycle mean",
            MeasKind::CycleRms => "Cycle RMS",
            MeasKind::Dbv => "RMS in dBV",
            MeasKind::Dbu => "RMS in dBu",
            MeasKind::Dbm => "Power, dBm at 50 Ω",
            MeasKind::TMax => "Time of max",
            MeasKind::TMin => "Time of min",
            MeasKind::SlewRise => "+Slew rate",
            MeasKind::SlewFall => "-Slew rate",
            MeasKind::Upper => "Upper (90 %)",
            MeasKind::Lower => "Lower (10 %)",
            MeasKind::Area => "Area",
            MeasKind::CycleArea => "Cycle area",
            MeasKind::Crest => "Crest factor",
            MeasKind::PosPulses => "+Pulses",
            MeasKind::NegPulses => "-Pulses",
            MeasKind::RisingEdges => "Rising edges",
            MeasKind::FallingEdges => "Falling edges",
            MeasKind::BurstWidth => "Burst width",
            MeasKind::Thd => "THD",
            MeasKind::RealPower => "Real power",
            MeasKind::ApparentPower => "Apparent power",
            MeasKind::ReactivePower => "Reactive power",
            MeasKind::PowerFactor => "Power factor",
            MeasKind::CosPhi => "cos φ",
        }
    }

    /// What the measurement is, in a line.
    pub fn about(self) -> &'static str {
        match self {
            MeasKind::Freq => "1 / period: rising edge to rising edge at 50 % of base to top",
            MeasKind::Period => "From one rising edge to the next, at 50 % of base to top",
            MeasKind::Vpp => "Highest minus lowest sample",
            MeasKind::Vmax => "Highest sample",
            MeasKind::Vmin => "Lowest sample",
            MeasKind::Vtop => "Flat top of a pulse (the most common value of its upper half); the maximum for other shapes",
            MeasKind::Vbase => "Flat base of a pulse (the most common value of its lower half); the minimum for other shapes",
            MeasKind::Vamp => "Top minus base",
            MeasKind::Vavg => "Mean of every sample: the DC value",
            MeasKind::Vrms => "RMS of every sample, DC included",
            MeasKind::Vac => "RMS with the mean removed",
            MeasKind::Duty => "High time over the period, percent",
            MeasKind::NegDuty => "Low time over the period, percent",
            MeasKind::PosWidth => "High time: rising to falling edge at 50 %",
            MeasKind::NegWidth => "Low time: falling to rising edge at 50 %",
            MeasKind::Rise => "10 % to 90 % of base to top on the rising edges",
            MeasKind::Fall => "90 % to 10 % of base to top on the falling edges",
            MeasKind::Overshoot => "How far the trace goes above the top, percent of the amplitude",
            MeasKind::Preshoot => "How far the trace goes below the base, percent of the amplitude",
            MeasKind::Delay => "CH1 rising edge to the nearest CH2 rising edge (positive: CH2 later)",
            MeasKind::Phase => "How far CH2 lags CH1 at CH1's frequency, degrees",
            MeasKind::Middle => "50 % of the way from base to top",
            MeasKind::CycleMean => "Mean over the first whole period",
            MeasKind::CycleRms => "RMS over the first whole period",
            MeasKind::Dbv => "RMS in dB relative to 1 V",
            MeasKind::Dbu => "RMS in dB relative to 0.775 V (1 mW in 600 Ω)",
            MeasKind::Dbm => "Power into 50 Ω in dB relative to 1 mW",
            MeasKind::TMax => "Time of the first highest sample, from the trigger",
            MeasKind::TMin => "Time of the first lowest sample, from the trigger",
            MeasKind::SlewRise => "Slope of the rising edges: 80 % of the amplitude over the rise time",
            MeasKind::SlewFall => "Slope of the falling edges: 80 % of the amplitude over the fall time",
            MeasKind::Upper => "90 % of the way from base to top",
            MeasKind::Lower => "10 % of the way from base to top",
            MeasKind::Area => "Integral of the trace over the record: above 0 counts plus, below minus",
            MeasKind::CycleArea => "Integral of the trace over the first whole period",
            MeasKind::Crest => "Peak over RMS: 1.41 for a sine, 1 for a symmetric square",
            MeasKind::PosPulses => "Complete high pulses in the record",
            MeasKind::NegPulses => "Complete low pulses in the record",
            MeasKind::RisingEdges => "Rising edges at 50 % of base to top",
            MeasKind::FallingEdges => "Falling edges at 50 % of base to top",
            MeasKind::BurstWidth => "From the first to the last edge",
            MeasKind::Thd => "Total harmonic distortion: the 2nd to the 50th harmonic together, percent of the fundamental",
            MeasKind::RealPower => "P: the mean of voltage times current over whole periods. One channel has to measure a current",
            MeasKind::ApparentPower => "S: RMS voltage times RMS current. One channel has to measure a current",
            MeasKind::ReactivePower => "Q: root of S² - P², negative where the current leads (a capacitor). One channel has to measure a current",
            MeasKind::PowerFactor => "P / S, with all harmonics in it. One channel has to measure a current",
            MeasKind::CosPhi => "Cosine of the angle between the fundamentals of voltage and current. One channel has to measure a current",
        }
    }

    pub fn is_pair(self) -> bool {
        matches!(self, MeasKind::Delay | MeasKind::Phase) || self.is_power()
    }

    pub fn is_power(self) -> bool {
        MeasKind::POWER.contains(&self)
    }

    /// Unit for a source whose vertical unit is `vunit`.
    pub fn unit(self, vunit: &'static str) -> &'static str {
        match self {
            MeasKind::Freq => "Hz",
            MeasKind::Period
            | MeasKind::PosWidth
            | MeasKind::NegWidth
            | MeasKind::Rise
            | MeasKind::Fall
            | MeasKind::Delay
            | MeasKind::TMax
            | MeasKind::TMin
            | MeasKind::BurstWidth => "s",
            MeasKind::SlewRise | MeasKind::SlewFall => match vunit {
                "V" => "V/s",
                "V²" => "V²/s",
                "Vs" => "V",
                "V/s" => "V/s²",
                "A" => "A/s",
                "A²" => "A²/s",
                "As" => "A",
                "S" => "S/s",
                "W" => "W/s",
                "Ω" => "Ω/s",
                "dB" => "dB/s",
                "°" => "°/s",
                "%" => "%/s",
                _ => "/s",
            },
            MeasKind::Area | MeasKind::CycleArea => match vunit {
                "V" => "Vs",
                "V²" => "V²s",
                "V/s" => "V",
                "Vs" => "Vs²",
                "A²" => "A²s",
                "A/s" => "A",
                "S" => "Ss",
                "A" => "As",
                "W" => "J",
                "Ω" => "Ωs",
                _ => "s",
            },
            MeasKind::Crest | MeasKind::PowerFactor | MeasKind::CosPhi => "",
            MeasKind::RealPower => "W",
            MeasKind::ApparentPower => "VA",
            MeasKind::ReactivePower => "var",
            MeasKind::PosPulses | MeasKind::NegPulses | MeasKind::RisingEdges | MeasKind::FallingEdges => "#",
            MeasKind::Duty | MeasKind::NegDuty | MeasKind::Overshoot | MeasKind::Preshoot | MeasKind::Thd => "%",
            MeasKind::Phase => "°",
            MeasKind::Dbv => "dBV",
            MeasKind::Dbu => "dBu",
            MeasKind::Dbm => "dBm",
            _ => vunit,
        }
    }

    pub fn of(self, m: &Measurements) -> Option<f64> {
        match self {
            MeasKind::Freq => m.freq,
            MeasKind::Period => m.period,
            MeasKind::Vpp => Some(m.vpp),
            MeasKind::Vmax => Some(m.vmax),
            MeasKind::Vmin => Some(m.vmin),
            MeasKind::Vtop => Some(m.vtop),
            MeasKind::Vbase => Some(m.vbase),
            MeasKind::Vamp => Some(m.vamp),
            MeasKind::Vavg => Some(m.vavg),
            MeasKind::Vrms => Some(m.vrms),
            MeasKind::Vac => Some(m.vac),
            MeasKind::Duty => m.duty,
            MeasKind::NegDuty => m.neg_duty,
            MeasKind::PosWidth => m.pos_width,
            MeasKind::NegWidth => m.neg_width,
            MeasKind::Rise => m.rise,
            MeasKind::Fall => m.fall,
            MeasKind::Overshoot => m.overshoot,
            MeasKind::Preshoot => m.preshoot,
            MeasKind::Middle => Some(m.vmid),
            MeasKind::CycleMean => m.cycle_mean,
            MeasKind::CycleRms => m.cycle_rms,
            // 0 dBV = 1 V rms, 0 dBu = 0.7746 V rms (1 mW in 600 ohm), dBm into 50 ohm
            MeasKind::Dbv => (m.vrms > 0.0).then(|| 20.0 * m.vrms.log10()),
            MeasKind::Dbu => (m.vrms > 0.0).then(|| 20.0 * (m.vrms / 0.774_596_669).log10()),
            MeasKind::Dbm => (m.vrms > 0.0).then(|| 10.0 * (m.vrms * m.vrms / 50.0 / 1e-3).log10()),
            MeasKind::TMax => Some(m.t_max),
            MeasKind::TMin => Some(m.t_min),
            MeasKind::SlewRise => m.slew_rise(),
            MeasKind::SlewFall => m.slew_fall(),
            MeasKind::Upper => Some(m.upper()),
            MeasKind::Lower => Some(m.lower()),
            MeasKind::Area => Some(m.area),
            MeasKind::CycleArea => m.cycle_area,
            MeasKind::Crest => m.crest(),
            MeasKind::PosPulses => Some(m.pos_pulses as f64),
            MeasKind::NegPulses => Some(m.neg_pulses as f64),
            MeasKind::RisingEdges => Some(m.rising_edges as f64),
            MeasKind::FallingEdges => Some(m.falling_edges as f64),
            MeasKind::BurstWidth => m.burst_width,
            // (from more than one trace, or from its harmonics)
            MeasKind::Delay
            | MeasKind::Phase
            | MeasKind::Thd
            | MeasKind::RealPower
            | MeasKind::ApparentPower
            | MeasKind::ReactivePower
            | MeasKind::PowerFactor
            | MeasKind::CosPhi => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MeasItem {
    pub kind: MeasKind,
    /// Ignored for two-channel kinds (always CH1 -> CH2).
    pub source: Source,
}

impl MeasItem {
    pub fn new(kind: MeasKind, source: Source) -> Self {
        Self { kind, source: if kind.is_pair() { Source::Ch1 } else { source } }
    }

    /// The source as people read it: the user's names where there are some.
    pub fn source_label(&self) -> String {
        if self.kind.is_power() {
            return format!("{}, {}", Source::Ch1.display(), Source::Ch2.display());
        }
        if self.kind.is_pair() { format!("{}→{}", Source::Ch1.display(), Source::Ch2.display()) } else { self.source.display() }
    }

    pub fn label(&self) -> String {
        // (there is one power)
        if self.kind.is_power() {
            return self.kind.name().to_string();
        }
        format!("{} {}", self.kind.name(), self.source_label())
    }

    pub fn color(&self) -> Color32 {
        if self.kind.is_pair() { theme::p().info } else { self.source.color() }
    }

    pub fn defaults() -> Vec<MeasItem> {
        use MeasKind::*;
        vec![
            MeasItem::new(Freq, Source::Ch1),
            MeasItem::new(Vpp, Source::Ch1),
            MeasItem::new(Vrms, Source::Ch1),
            MeasItem::new(Rise, Source::Ch1),
            MeasItem::new(Freq, Source::Ch2),
            MeasItem::new(Vpp, Source::Ch2),
            MeasItem::new(Duty, Source::Ch2),
            MeasItem::new(Phase, Source::Ch1),
        ]
    }
}

/// Formats a measurement value with its unit, 4 significant digits.
pub fn format_value(v: Option<f64>, unit: &str) -> String {
    format_sig(v, unit, 4)
}

pub fn format_sig(v: Option<f64>, unit: &str, sig: usize) -> String {
    match v {
        None => "--".into(),
        Some(x) if !x.is_finite() => "--".into(),
        Some(x) => match unit {
            u if u.starts_with("dB") => format!("{x:.2} {u}"),
            "%" => format!("{x:.2}%"),
            "°" => format!("{x:.2}°"),
            "V/V" | "" => format!("{x:.4}"),
            "#" if x.fract() == 0.0 => format!("{x:.0}"),
            "#" => format!("{x:.2}"),
            u => measure::si_sig(x, u, sig, false),
        },
    }
}

// --- derived data for one record ---------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct TraceData {
    pub source: Source,
    pub volts: Vec<f64>,
    /// Vertical scale as drawn: volts (or the math unit) per division, and position in divisions.
    pub vdiv: f64,
    pub offset_div: f64,
    pub unit: &'static str,
    pub label: String,
    /// Volts per ADC count (resolution), for flat-trace detection.
    pub lsb: f64,
    /// Volts at the scope for each unit of `volts`: 1, or the shunt of a current. What is sent to
    /// the scope is in its volts.
    pub per_unit: f64,
    pub envelope: Option<(Vec<f64>, Vec<f64>)>,
}

impl TraceData {
    /// Vertical screen position (divisions) of a value.
    pub fn y_div(&self, v: f64) -> f64 {
        v / self.vdiv + self.offset_div
    }
}

#[derive(Debug, Clone)]
pub struct Derived {
    pub frame: Frame,
    /// Sample interval and time of sample 0 (relative to the trigger).
    pub dt: f64,
    pub t0: f64,
    pub traces: Vec<TraceData>,
    pub meas: HashMap<Source, Measurements>,
    /// The timing of each cycle, where `meas` has the mean.
    pub cycles: HashMap<Source, Cycles>,
    pub pair: PairMeasurements,
    pub spectra: Vec<(Source, Spectrum)>,
    /// What the lines of the main source's spectrum say of it: its noise against its harmonics.
    distortion: Option<Distortion>,
    /// The fundamental of the spectrum's main source, when it has a line clear of its noise.
    pub tone: Option<f64>,
    /// The harmonics of the sources asked for that repeat, combined over records like the
    /// spectra.
    pub harmonics: Vec<(Source, Harmonics)>,
    /// The THD of each source in this record alone; of one not asked for it is worked out when
    /// somebody wants to know.
    thd: [OnceLock<Option<f64>>; 3],
    /// The power of a voltage and a current, worked out when somebody wants to know.
    power: OnceLock<Option<Power>>,
    /// Records combined into the traces (averaging) or the spectra.
    pub averaged: usize,
    pub spectra_averaged: usize,
    /// True for a history record shown as captured.
    pub raw: bool,
    /// Serial decoding of this record, and a line about it (protocol, baud rate).
    pub decoded: Vec<Annotation>,
    pub decode_info: String,
    /// The samples measured: the whole record or the gate (none when the gate holds too few).
    pub measured: Option<(usize, usize)>,
    /// The settings all of this was worked out with.
    pub cfg: ProcCfg,
}

/// How far the main source of the spectrum is from a pure sine.
#[derive(Debug, Clone, PartialEq)]
pub struct Purity<'a> {
    pub f0: f64,
    /// RMS of the fundamental.
    pub rms: f64,
    /// Total harmonic distortion as a ratio.
    pub thd: f64,
    /// Noise alone would make as much: the THD is somewhere below that.
    pub hidden: bool,
    /// The second harmonic and those after it, in dB over the fundamental.
    pub dbc: Vec<f64>,
    /// The noise of a wave near a sine, with periods enough on the screen to tell the two apart.
    pub noise: Option<&'a Distortion>,
}

impl Purity<'_> {
    /// Close enough to a sine that its noise and its number of bits mean something.
    pub fn is_sine(&self) -> bool {
        self.thd < 0.1
    }
}

/// The fundamental behind the lines of `s`: the measured frequency when the strongest line is
/// one of its harmonics, else that line's own; none without a line clear of the noise.
fn fundamental(s: &Spectrum, measured: Option<f64>) -> Option<f64> {
    let top = s.tone()?.freq;
    let fits = |f: &f64| {
        let k = (top / f).round();
        (1.0..=30.0).contains(&k) && (top - k * f).abs() < (0.01 * top).max(0.7 * s.resolution())
    };
    Some(measured.filter(|f| *f > 0.0).filter(fits).unwrap_or(top))
}

impl Derived {
    pub fn trace(&self, s: Source) -> Option<&TraceData> {
        self.traces.iter().find(|t| t.source == s)
    }

    /// Reads the fundamental and its distortion off the spectrum of the main source, once its
    /// harmonics are known.
    fn read_main_spectrum(&mut self) {
        let main = self.spectra.iter().find(|(s, _)| *s == self.cfg.fft.main);
        let found = self.main_harmonics().map(|h| h.f0);
        self.tone = found.or_else(|| main.and_then(|(src, s)| fundamental(s, self.meas.get(src).and_then(|m| m.freq))));
        self.distortion = main.and_then(|(_, s)| s.distortion(Some(self.tone?)));
    }

    /// The harmonics of the main source, where they are those of its spectrum: of the whole
    /// record, with a fundamental that is there.
    fn main_harmonics(&self) -> Option<&Harmonics> {
        let (_, h) = self.harmonics.iter().find(|(s, _)| *s == self.cfg.fft.main)?;
        (self.cfg.gate.is_none() && h.base().order == 1).then_some(h)
    }

    /// The fundamental, the THD and the noise of the spectrum's main source. The first two are
    /// those of its harmonics, the numbers that their view and the measurements have; where the
    /// signal does not repeat they are read off the lines of the spectrum.
    pub fn purity(&self) -> Option<Purity<'_>> {
        let lines = self.distortion.as_ref();
        let (f0, rms, thd, hidden, levels): (f64, f64, f64, bool, Vec<f64>) = match (self.main_harmonics(), lines) {
            (Some(h), _) => (h.f0, h.lines[0].rms, h.thd()?, h.is_pure(), h.lines[1..].iter().map(|l| l.rms).collect()),
            (None, Some(d)) => (d.f0, d.fundamental, d.thd, false, d.harmonic_levels.clone()),
            (None, None) => return None,
        };
        let dbc = levels.iter().map(|v| db(*v) - db(rms)).collect();
        let p = Purity { f0, rms, thd, hidden, dbc, noise: None };
        Some(Purity { noise: lines.filter(|_| p.is_sine()), ..p })
    }

    /// The trigger level as its source shows it: "1.6V", or "160mA".
    pub fn trigger_level(&self) -> String {
        let s = &self.frame.settings;
        let (k, unit) = self.trace(if s.trigger_source == 2 { Source::Ch2 } else { Source::Ch1 }).map_or((1.0, "V"), |t| (t.per_unit, t.unit));
        measure::si(s.trigger_level / k, unit)
    }

    pub fn time(&self, i: f64) -> f64 {
        self.t0 + i * self.dt
    }

    /// Fractional sample index at time `t`.
    pub fn index_f(&self, t: f64) -> f64 {
        (t - self.t0) / self.dt
    }

    pub fn points(&self) -> usize {
        self.traces.first().map_or(0, |t| t.volts.len())
    }

    /// The samples of a trace that are measured (all of them or those in the gate), and the time
    /// of the first one from the record's first.
    fn gated(&self, t: &TraceData) -> Option<(Vec<f64>, f64)> {
        let (a, b) = self.measured?;
        let v = t.volts.get(a..b.min(t.volts.len()))?;
        Some((v.iter().map(|x| if x.is_finite() { *x } else { 0.0 }).collect(), a as f64 * self.dt))
    }

    /// The harmonics of a source in the samples measured. One that repeats a whole number of
    /// times faster than `main`, the fundamental of the main source, or not at all is taken apart
    /// at that fundamental.
    fn take_apart(&self, src: Source, main: Option<f64>) -> Option<Harmonics> {
        let t = self.trace(src)?;
        let (v, first) = self.gated(t)?;
        let rate = 1.0 / self.dt;
        let about = match self.cfg.fft.harmonics.f0 {
            Some(f) => About::Told(f),
            None => {
                let measured = self.meas.get(&src).and_then(|m| m.freq);
                let shown = self.spectra.iter().find(|(s, _)| self.cfg.gate.is_none() && *s == src);
                let guess = match shown {
                    Some((_, s)) => fundamental(s, measured),
                    None => Spectrum::compute(&v, rate, Window::Hann).and_then(|s| fundamental(&s, measured)),
                };
                let whole = |f0: f64, f: f64| (f / f0).round() >= 1.0 && (f / f0 - (f / f0).round()).abs() < 0.02 * (f / f0).round();
                match (guess.or(measured), main) {
                    (guess, Some(f0)) if guess.is_none_or(|g| whole(f0, g)) => About::Told(f0),
                    (guess, _) => About::Guess(guess?),
                }
            }
        };
        let mut h = Harmonics::of(&v, rate, t.lsb, about)?;
        h.zero += first;
        Some(h)
    }

    /// The fundamental of the main source, once its harmonics are known.
    fn main_fundamental(&self) -> Option<f64> {
        self.harmonics.iter().find(|(s, _)| *s == self.cfg.fft.main).map(|(_, h)| h.f0)
    }

    /// The channel that shows a voltage and the one that shows a current, where there are both.
    fn voltage_and_current(&self) -> Option<(&TraceData, &TraceData)> {
        let (a, b) = (self.trace(Source::Ch1)?, self.trace(Source::Ch2)?);
        match (a.unit, b.unit) {
            ("V", "A") => Some((a, b)),
            ("A", "V") => Some((b, a)),
            _ => None,
        }
    }

    /// The harmonics of the voltage and of the current with what each order carries of the power,
    /// where both have been taken apart.
    #[allow(clippy::type_complexity)]
    pub fn power_by_order(&self) -> Option<(&(Source, Harmonics), &(Source, Harmonics), Vec<OfOrder>)> {
        let (v, i) = self.voltage_and_current()?;
        let of = |t: &TraceData| self.harmonics.iter().find(|(s, _)| *s == t.source);
        let (v, i) = (of(v)?, of(i)?);
        Some((v, i, power::by_order(&v.1, &i.1)?))
    }

    /// The power, where one channel shows a voltage and the other a current.
    pub fn power(&self) -> Option<Power> {
        *self.power.get_or_init(|| {
            let (v, i) = self.voltage_and_current()?;
            let freq = |t: &TraceData| self.meas.get(&t.source).and_then(|m| m.freq);
            Power::of(&self.gated(v)?.0, &self.gated(i)?.0, 1.0 / self.dt, (v.lsb, i.lsb), freq(v).or(freq(i)))
        })
    }

    pub fn value(&self, item: &MeasItem) -> Option<f64> {
        match item.kind {
            MeasKind::RealPower => self.power().map(|p| p.real),
            MeasKind::ApparentPower => self.power().map(|p| p.apparent),
            MeasKind::ReactivePower => self.power().map(|p| p.reactive),
            MeasKind::PowerFactor => self.power()?.factor(),
            MeasKind::CosPhi => self.power()?.cos_phi,
            // (decibels of a voltage)
            MeasKind::Dbv | MeasKind::Dbu | MeasKind::Dbm if self.trace(item.source)?.unit != "V" => None,
            MeasKind::Delay => self.pair.delay,
            MeasKind::Phase => self.pair.phase,
            MeasKind::Thd => {
                let src = item.source;
                let thd = self.thd[src.index()].get_or_init(|| self.take_apart(src, self.main_fundamental()).and_then(|h| h.thd()));
                thd.map(|x| 100.0 * x)
            }
            // times from the first sample on the time axis of the screen (0 = trigger)
            MeasKind::TMax | MeasKind::TMin => Some(self.t0 + item.kind.of(self.meas.get(&item.source)?)?),
            k => k.of(self.meas.get(&item.source)?),
        }
    }

    /// The value of `item` for each cycle of the record, for the timing measurements that are a
    /// mean over cycles; `None` for the others.
    pub fn cycle_values(&self, item: &MeasItem) -> Option<Vec<f64>> {
        let c = self.cycles.get(&item.source)?;
        Some(match item.kind {
            MeasKind::Period => c.periods.clone(),
            MeasKind::Freq => c.periods.iter().filter(|p| **p > 0.0).map(|p| 1.0 / p).collect(),
            MeasKind::PosWidth => c.highs.clone(),
            MeasKind::NegWidth => c.lows.clone(),
            MeasKind::Duty => c.duty.clone(),
            MeasKind::NegDuty => c.neg_duty.clone(),
            MeasKind::Rise => c.rises.clone(),
            MeasKind::Fall => c.falls.clone(),
            _ => return None,
        })
    }

    pub fn unit_of(&self, item: &MeasItem) -> &'static str {
        let vunit = self.trace(item.source).map_or("V", |t| t.unit);
        item.kind.unit(vunit)
    }
}

/// Time axis of a frame: sample interval and time of sample 0.
pub fn time_base(f: &Frame) -> (f64, f64) {
    if f.settings.x_increment > 0.0 {
        (f.settings.x_increment, -f.settings.x_origin)
    } else {
        let dx = 1.0 / f.acq.header.sample_rate.max(1e-12);
        (dx, -(f.acq.points() as f64) / 2.0 * dx)
    }
}

/// Settings whose change invalidates averages, envelopes and persistence.
#[derive(Debug, Clone, PartialEq)]
struct Key {
    vdiv: [f64; 2],
    offsets: [i32; 2],
    enabled: [bool; 2],
    sample_rate: f64,
    points: usize,
    dt: f64,
}

impl Key {
    fn of(f: &Frame) -> Self {
        let h = &f.acq.header;
        Self {
            vdiv: [h.volts_per_div[0], h.volts_per_div[1]],
            offsets: [h.offsets[0], h.offsets[1]],
            enabled: [h.enabled[0], h.enabled[1]],
            sample_rate: h.sample_rate,
            points: f.acq.points(),
            dt: time_base(f).0,
        }
    }
}

// --- persistence ---------------------------------------------------------------------------------

pub const PERSIST_W: usize = 900;
pub const PERSIST_H: usize = 400;

/// Hit counts on a grid over the visible part of the screen, decaying with time.
pub struct Persistence {
    grid: [Vec<f32>; 3],
    /// Visible window it was drawn for: x from..to in divisions, and the settings key.
    view: Option<(f32, f32)>,
    key: Option<Key>,
    last: Option<Instant>,
    pub dirty: bool,
}

impl Default for Persistence {
    fn default() -> Self {
        Self { grid: std::array::from_fn(|_| vec![0.0; PERSIST_W * PERSIST_H]), view: None, key: None, last: None, dirty: true }
    }
}

impl Persistence {
    pub fn clear(&mut self) {
        for g in &mut self.grid {
            g.iter_mut().for_each(|v| *v = 0.0);
        }
        self.last = None;
        self.dirty = true;
    }

    /// Adds the traces of `d` for the visible window `x_from..x_to` (divisions of `timebase`).
    fn add(&mut self, d: &Derived, timebase: f64, view: (f32, f32), mode: Persist) {
        let key = Key::of(&d.frame);
        if self.view != Some(view) || self.key.as_ref() != Some(&key) {
            self.clear();
            self.view = Some(view);
            self.key = Some(key);
        }
        let now = Instant::now();
        if let (Some(last), Some(tau)) = (self.last, mode.tau()) {
            let k = if tau > 0.0 { (-(now - last).as_secs_f64() / tau).exp() as f32 } else { 0.0 };
            for g in &mut self.grid {
                g.iter_mut().for_each(|v| *v *= k);
            }
        }
        self.last = Some(now);
        let (x0, x1) = view;
        let span = (x1 - x0).max(1e-6) as f64;
        for t in &d.traces {
            let g = &mut self.grid[t.source.index()];
            let mut prev: Option<(f64, f64)> = None;
            for (i, &v) in t.volts.iter().enumerate() {
                if !v.is_finite() {
                    prev = None;
                    continue;
                }
                let xd = d.time(i as f64) / timebase;
                let cx = (xd - x0 as f64) / span * PERSIST_W as f64;
                let cy = (4.0 - t.y_div(v)) / 8.0 * PERSIST_H as f64;
                if let Some((px, py)) = prev {
                    stroke(g, px, py, cx, cy);
                }
                prev = Some((cx, cy));
            }
        }
        self.dirty = true;
    }

    pub fn image(&mut self) -> ColorImage {
        self.dirty = false;
        let colors = [theme::p().ch1, theme::p().ch2, theme::p().math];
        let mut px = vec![Color32::TRANSPARENT; PERSIST_W * PERSIST_H];
        for (i, p) in px.iter_mut().enumerate() {
            let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for (s, c) in colors.iter().enumerate() {
                let hits = self.grid[s][i];
                if hits > 0.0 {
                    let k = 1.0 - (-hits * 0.5).exp();
                    let k = 0.15 + 0.85 * k;
                    r += c.r() as f32 * k;
                    g += c.g() as f32 * k;
                    b += c.b() as f32 * k;
                    a = a.max(k);
                }
            }
            if a > 0.0 {
                let alpha = 0.75 * a;
                *p = Color32::from_rgba_premultiplied(
                    (r * 0.75).min(255.0 * alpha) as u8,
                    (g * 0.75).min(255.0 * alpha) as u8,
                    (b * 0.75).min(255.0 * alpha) as u8,
                    (alpha * 255.0) as u8,
                );
            }
        }
        ColorImage::new([PERSIST_W, PERSIST_H], px)
    }
}

/// Adds one hit per cell along a line (cells already hit by this segment are not counted twice).
fn stroke(g: &mut [f32], x0: f64, y0: f64, x1: f64, y1: f64) {
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).ceil().max(1.0) as usize;
    let mut last = usize::MAX;
    for s in 0..=steps {
        let t = s as f64 / steps as f64;
        let x = x0 + (x1 - x0) * t;
        let y = y0 + (y1 - y0) * t;
        if x < 0.0 || y < 0.0 || x >= PERSIST_W as f64 || y >= PERSIST_H as f64 {
            continue;
        }
        let idx = y as usize * PERSIST_W + x as usize;
        if idx != last {
            g[idx] += 1.0;
            last = idx;
        }
    }
}

// --- the pipeline --------------------------------------------------------------------------------

#[derive(Default)]
pub struct Trend {
    pub start: Option<Instant>,
    pub series: HashMap<MeasItem, Vec<[f64; 2]>>,
    /// Changes with the trend, and differs from that of every other trend, so that views built
    /// from it know when to build again.
    pub version: u64,
}

impl Trend {
    pub fn clear(&mut self) {
        self.start = None;
        self.series.clear();
        self.touch();
    }

    fn touch(&mut self) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.version = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// A record kept for browsing, with the wall-clock time it arrived.
pub struct Stored {
    pub frame: Frame,
    pub at: chrono::DateTime<chrono::Local>,
}

pub struct Pipeline {
    pub history: VecDeque<Stored>,
    pub history_cap: usize,
    last_change: Option<Instant>,
    key: Option<Key>,
    cfg: Option<ProcCfg>,
    avg: [Vec<f64>; 2],
    avg_count: usize,
    env: [Option<(Vec<f64>, Vec<f64>)>; 3],
    spec_avg: [Averager; 3],
    spec_last: [Option<Spectrum>; 3],
    harm_avg: [harmonics::Averager; 3],
    /// Math channel scale (per division, position) and whether it follows the signal.
    pub math_scale: Option<(f64, f64)>,
    pub math_auto: bool,
    pub persistence: Persistence,
    pub stats: HashMap<MeasItem, Stats>,
    pub trend: Trend,
    pub live: Option<Derived>,
    /// Live records ingested so far.
    pub records: u64,
    /// Spectrogram rows (dBV per bin, newest last) and the bin spacing they were made with.
    pub waterfall: VecDeque<Vec<f32>>,
    pub waterfall_df: f64,
    pub waterfall_dirty: bool,
    /// The math formula as typed, and what parsing it gave.
    formula_text: String,
    pub formula: Option<Result<husbb::expr::Expr, String>>,
}

impl Default for Pipeline {
    fn default() -> Self {
        Self {
            history: VecDeque::new(),
            history_cap: 500,
            last_change: None,
            key: None,
            cfg: None,
            avg: [Vec::new(), Vec::new()],
            avg_count: 0,
            env: [None, None, None],
            spec_avg: Default::default(),
            spec_last: Default::default(),
            harm_avg: Default::default(),
            math_scale: None,
            math_auto: true,
            persistence: Persistence::default(),
            stats: HashMap::new(),
            trend: Trend::default(),
            live: None,
            records: 0,
            waterfall: VecDeque::new(),
            waterfall_df: 0.0,
            waterfall_dirty: false,
            formula_text: String::new(),
            formula: None,
        }
    }
}

/// What a new live record brought, for the caller to record or log.
pub struct Ingest {
    pub derived: Derived,
}

impl Pipeline {
    pub fn reset_accumulators(&mut self) {
        self.avg = [Vec::new(), Vec::new()];
        self.avg_count = 0;
        self.env = [None, None, None];
        for a in &mut self.spec_avg {
            a.reset();
        }
        self.spec_last = Default::default();
        self.harm_avg = Default::default();
        self.persistence.clear();
    }

    pub fn reset_stats(&mut self) {
        self.stats.clear();
    }

    /// Feeds the latest frame. Returns the new derived record when it is a new acquisition.
    pub fn update(&mut self, frame: Option<&Frame>, cfg: &ProcCfg, items: &[MeasItem]) -> Option<Ingest> {
        let cfg_changed = self.cfg.as_ref() != Some(cfg);
        if cfg_changed {
            let math_changed = self.cfg.is_none_or(|c| c.math != cfg.math || c.formula != cfg.formula || c.formula_unit != cfg.formula_unit || c.ohms != cfg.ohms);
            let mode_changed = self.cfg.is_none_or(|c| c.mode != cfg.mode || c.avg_n != cfg.avg_n || !c.fft.combines_like(&cfg.fft) || c.ohms != cfg.ohms);
            if math_changed {
                self.math_scale = None;
                self.math_auto = true;
            }
            if mode_changed {
                self.reset_accumulators();
            }
            // statistics over another part of the record, or counted otherwise, would mix two
            // measurements
            if self.cfg.is_some_and(|c| c.gate != cfg.gate || c.per_cycle != cfg.per_cycle || c.ohms != cfg.ohms) {
                self.reset_stats();
            }
            // (volts and amperes on one curve)
            if self.cfg.is_some_and(|c| c.ohms != cfg.ohms) {
                self.trend.clear();
            }
            self.cfg = Some(*cfg);
        }
        let f = frame?;
        let key = Key::of(f);
        if self.key.as_ref() != Some(&key) {
            self.reset_accumulators();
            self.key = Some(key);
        }
        let fresh = self.last_change != Some(f.changed_at);
        if fresh {
            self.last_change = Some(f.changed_at);
            self.history.push_back(Stored { frame: f.clone(), at: chrono::Local::now() });
            while self.history.len() > self.history_cap.max(1) {
                self.history.pop_front();
            }
            self.records += 1;
            let d = self.process(f, cfg, true);
            // the first record is at 0 s
            let now = Instant::now();
            let t = now.duration_since(*self.trend.start.get_or_insert(now)).as_secs_f64();
            self.add_values(&d, t, items, cfg.per_cycle);
            self.live = Some(d.clone());
            return Some(Ingest { derived: d });
        }
        if cfg_changed || self.live.as_ref().is_none_or(|l| l.frame.seq != f.seq) {
            // same acquisition, new settings: recompute without counting it again
            let d = self.process(f, cfg, false);
            self.live = Some(d);
        }
        None
    }

    /// Parses the math formula when its text changed.
    pub fn set_formula(&mut self, text: &str) {
        if self.formula.is_none() || self.formula_text != text {
            self.formula_text = text.to_string();
            self.formula = Some(husbb::expr::Expr::parse(text, &dsp::FORMULA_VARS));
        }
    }

    /// Adds the measurements of `d` to the statistics, and to the trend at `t` seconds;
    /// `per_cycle`: the value of every cycle where there is one.
    pub fn add_values(&mut self, d: &Derived, t: f64, items: &[MeasItem], per_cycle: bool) {
        for item in items {
            let values = match per_cycle.then(|| d.cycle_values(item)).flatten().filter(|v| !v.is_empty()) {
                Some(v) => v,
                None => d.value(item).into_iter().collect(),
            };
            for v in values.into_iter().filter(|v| v.is_finite()) {
                self.stats.entry(*item).or_default().push(v);
                let s = self.trend.series.entry(*item).or_default();
                if s.len() >= 200_000 {
                    s.drain(..50_000);
                }
                s.push([t, v]);
            }
        }
        self.trend.touch();
    }

    /// Feeds the visible live traces into the persistence grid.
    pub fn persist(&mut self, timebase: f64, view: (f32, f32), mode: Persist) {
        if mode == Persist::Off {
            return;
        }
        if let Some(d) = self.live.clone() {
            self.persistence.add(&d, timebase, view, mode);
        }
    }

    /// A history record as captured (no averaging), for browsing on hold.
    pub fn derive_raw(&mut self, f: &Frame, cfg: &ProcCfg) -> Derived {
        let mut d = self.build(f, cfg, None);
        d.raw = true;
        d
    }

    /// A held record worked out for other settings - math, spectra, decoding, what is measured -
    /// from its traces as they were held, averages and all; `None` when it has all that is asked.
    pub fn derive_again(&mut self, d: &Derived, cfg: &ProcCfg) -> Option<Derived> {
        let had = &d.cfg;
        // how records are combined is past for one that is held, and what another view needed of it
        // stays for when that view comes back
        let mut cfg = ProcCfg { mode: had.mode, avg_n: had.avg_n, need_fft: cfg.need_fft || had.need_fft, ..*cfg };
        cfg.fft.show.iter_mut().zip(had.fft.show).for_each(|(s, h)| *s |= h);
        cfg.harmonics.iter_mut().zip(had.harmonics).for_each(|(s, h)| *s |= h);
        if cfg == *had {
            return None;
        }
        // (in volts, as they came)
        let volts = |v: &[f64], k: f64| v.iter().map(|x| x * k).collect::<Vec<f64>>();
        let of = |s: Source| d.trace(s).map(|t| volts(&t.volts, t.per_unit));
        let env = |s: Source| d.trace(s).and_then(|t| t.envelope.as_ref().map(|(lo, hi)| (volts(lo, t.per_unit), volts(hi, t.per_unit))));
        let held = ([of(Source::Ch1), of(Source::Ch2)], Some([env(Source::Ch1), env(Source::Ch2)]));
        let mut new = self.build(&d.frame, &cfg, Some(held));
        (new.averaged, new.raw) = (d.averaged, d.raw);
        // spectra combined of several records stay so
        if d.spectra_averaged > 1 && cfg.ohms == had.ohms && (cfg.fft.window, cfg.fft.combine) == (had.fft.window, had.fft.combine) {
            let math = (cfg.math, cfg.formula) == (had.math, had.formula);
            for (s, sp) in new.spectra.iter_mut().filter(|(s, _)| math || *s != Source::Math) {
                if let Some((_, old)) = d.spectra.iter().find(|(o, _)| o == s) {
                    *sp = old.clone();
                }
            }
            new.spectra_averaged = d.spectra_averaged;
            if cfg.fft.harmonics.f0 == had.fft.harmonics.f0 && cfg.gate == had.gate {
                for (s, h) in new.harmonics.iter_mut().filter(|(s, _)| math || *s != Source::Math) {
                    if let Some((_, old)) = d.harmonics.iter().find(|(o, _)| o == s) {
                        *h = old.clone();
                    }
                }
            }
            new.read_main_spectrum();
        }
        Some(new)
    }

    #[allow(clippy::needless_range_loop)]
    fn process(&mut self, f: &Frame, cfg: &ProcCfg, advance: bool) -> Derived {
        // averaging and envelope on the channel volts
        let mut chans: [Option<Vec<f64>>; 2] = [f.acq.volts(1), f.acq.volts(2)];
        let mut averaged = 0;
        if advance {
            for c in 0..2 {
                let Some(v) = &chans[c] else { continue };
                if let Some((lo, hi)) = &mut self.env[c]
                    && lo.len() == v.len()
                {
                    for (i, &x) in v.iter().enumerate() {
                        lo[i] = lo[i].min(x);
                        hi[i] = hi[i].max(x);
                    }
                } else {
                    self.env[c] = Some((v.clone(), v.clone()));
                }
            }
        }
        if cfg.mode == AcqMode::Average {
            if advance {
                self.avg_count += 1;
            }
            let k = 1.0 / self.avg_count.clamp(1, cfg.avg_n.max(1)) as f64;
            for c in 0..2 {
                let Some(v) = &chans[c] else { continue };
                if self.avg[c].len() != v.len() {
                    self.avg[c] = v.clone();
                } else if advance {
                    for (a, &x) in self.avg[c].iter_mut().zip(v) {
                        *a += (x - *a) * k;
                    }
                }
                chans[c] = Some(self.avg[c].clone());
            }
            averaged = self.avg_count.min(cfg.avg_n);
        }
        let env = if cfg.mode == AcqMode::Envelope { Some([self.env[0].clone(), self.env[1].clone()]) } else { None };
        let mut d = self.build(f, cfg, Some((chans, env)));
        d.averaged = averaged;
        // spectra, combined over records
        if cfg.need_fft && cfg.fft.combine != Combine::Off {
            let mut count = 0;
            for (s, spec) in &mut d.spectra {
                let i = s.index();
                if advance {
                    *spec = self.spec_avg[i].push(spec, cfg.fft.combine);
                    self.spec_last[i] = Some(spec.clone());
                } else if let Some(last) = self.spec_last[i].as_ref().filter(|l| l.len() == spec.len()) {
                    // same record again: show the combination as it stands, add nothing
                    *spec = last.clone();
                }
                count = count.max(self.spec_avg[i].count());
            }
            d.spectra_averaged = count;
            for (s, h) in &mut d.harmonics {
                let a = &mut self.harm_avg[s.index()];
                if advance {
                    *h = a.push(h, cfg.fft.combine);
                } else if let Some(last) = a.last() {
                    *h = last.clone();
                }
            }
            d.read_main_spectrum();
        }
        if advance
            && cfg.need_fft
            && cfg.fft.waterfall
            && let Some((_, s)) = d.spectra.iter().find(|(s, _)| *s == cfg.fft.main)
        {
            if (self.waterfall_df - s.df).abs() > 1e-9 * s.df.max(1.0) || self.waterfall.front().is_some_and(|r| r.len() != s.len()) {
                self.waterfall.clear();
                self.waterfall_df = s.df;
            }
            self.waterfall.push_back(s.vrms.iter().map(|v| husbb::spectrum::db(*v) as f32).collect());
            while self.waterfall.len() > 240 {
                self.waterfall.pop_front();
            }
            self.waterfall_dirty = true;
        }
        d
    }

    /// Builds the derived record. `processed` carries averaged channel volts and envelopes;
    /// `None` means the raw record.
    #[allow(clippy::type_complexity)]
    fn build(&mut self, f: &Frame, cfg: &ProcCfg, processed: Option<([Option<Vec<f64>>; 2], Option<[Option<(Vec<f64>, Vec<f64>)>; 2]>)>) -> Derived {
        let h = &f.acq.header;
        let (dt, t0) = time_base(f);
        let rate = 1.0 / dt;
        let (chans, env) = match processed {
            Some((c, e)) => (c, e),
            None => ([f.acq.volts(1), f.acq.volts(2)], None),
        };
        // the lines of a bus are read in volts
        let (decoded, decode_info) = decode_record(&cfg.decode, chans[0].as_deref(), chans[1].as_deref(), rate);
        let units = cfg.ohms.map(|r| if r.is_some() { "A" } else { "V" });
        let mut chans = chans;
        for (v, r) in chans.iter_mut().zip(cfg.ohms) {
            if let (Some(v), Some(r)) = (v, r) {
                v.iter_mut().for_each(|x| *x /= r);
            }
        }
        let mut traces = Vec::new();
        for (c, v) in chans.iter().enumerate() {
            let Some(v) = v else { continue };
            let ch = c + 1;
            let per_unit = cfg.ohms[c].unwrap_or(1.0);
            let scaled = |(lo, hi): (Vec<f64>, Vec<f64>)| {
                let k = |v: Vec<f64>| if per_unit == 1.0 { v } else { v.into_iter().map(|x| x / per_unit).collect() };
                (k(lo), k(hi))
            };
            traces.push(TraceData {
                source: if ch == 1 { Source::Ch1 } else { Source::Ch2 },
                volts: v.clone(),
                vdiv: h.volts_per_div[c] / per_unit,
                offset_div: h.offsets[c] as f64 / COUNTS_PER_DIV,
                unit: units[c],
                label: format!("CH{ch}"),
                lsb: f.acq.volts_per_count(ch) / per_unit,
                per_unit,
                envelope: env.as_ref().and_then(|e| e[c].clone()).map(scaled),
            });
        }
        let m = cfg.math;
        let math = match m.op {
            MathOp::Off => None,
            MathOp::Formula => match &self.formula {
                Some(Ok(e)) => dsp::formula(e, chans[0].as_deref(), chans[1].as_deref(), t0, dt).map(|v| (v, cfg.formula_unit, clip(self.formula_text.trim(), 28))),
                _ => None,
            },
            op => dsp::math(op, chans[0].as_deref(), chans[1].as_deref(), m.src, dt, m.cutoff).map(|v| (v, op.unit(units, m.src), op.label(m.src))),
        };
        if let Some((v, unit, label)) = math {
            let (vdiv, off) = self.math_scale_for(&v);
            traces.push(TraceData { source: Source::Math, volts: v, vdiv, offset_div: off, unit, label, lsb: vdiv / COUNTS_PER_DIV, per_unit: 1.0, envelope: None });
        }
        // the gate: the samples measured (none when the span holds too few)
        let n = traces.iter().map(|t| t.volts.len()).max().unwrap_or(0);
        let span = match cfg.gate {
            Some(g) => gate_range(g, t0, dt, n),
            None => Some((0, n)),
        };
        let gated = |v: &[f64]| -> Option<Vec<f64>> {
            let (a, b) = span?;
            let v = v.get(a..b.min(v.len()))?;
            Some(v.iter().map(|x| if x.is_finite() { *x } else { 0.0 }).collect())
        };
        let first = span.map_or(0, |(a, _)| a) as f64 * dt;
        let (mut meas, mut cycles) = (HashMap::new(), HashMap::new());
        for t in &traces {
            if let Some((mut mm, cy)) = gated(&t.volts).and_then(|v| measure::measure_cycles(&v, rate, t.lsb)) {
                // times of the extremes from the first sample of the record
                mm.t_max += first;
                mm.t_min += first;
                meas.insert(t.source, mm);
                cycles.insert(t.source, cy);
            }
        }
        let pair = match (traces.iter().find(|t| t.source == Source::Ch1), traces.iter().find(|t| t.source == Source::Ch2)) {
            (Some(a), Some(b)) => match (gated(&a.volts), gated(&b.volts)) {
                (Some(va), Some(vb)) => measure::pair(&va, &vb, rate, a.lsb, b.lsb),
                _ => PairMeasurements::default(),
            },
            _ => PairMeasurements::default(),
        };
        let mut spectra = Vec::new();
        if cfg.need_fft {
            for t in &traces {
                if cfg.fft.show[t.source.index()] || t.source == cfg.fft.main {
                    let clean: Vec<f64> = t.volts.iter().map(|v| if v.is_finite() { *v } else { 0.0 }).collect();
                    if let Some(s) = Spectrum::compute(&clean, rate, cfg.fft.window) {
                        spectra.push((t.source, s));
                    }
                }
            }
        }

        let mut d = Derived {
            frame: f.clone(),
            dt,
            t0,
            traces,
            meas,
            cycles,
            pair,
            spectra,
            distortion: None,
            tone: None,
            harmonics: Vec::new(),
            thd: Default::default(),
            power: OnceLock::new(),
            averaged: 0,
            spectra_averaged: 0,
            raw: false,
            decoded,
            decode_info,
            measured: span,
            cfg: *cfg,
        };
        // the harmonics, those of the main source first
        let mut order = Source::ALL;
        order.sort_by_key(|s| *s != cfg.fft.main);
        for s in order.into_iter().filter(|s| cfg.harmonics[s.index()]) {
            let found = d.take_apart(s, d.main_fundamental());
            let _ = d.thd[s.index()].set(found.as_ref().and_then(Harmonics::thd));
            d.harmonics.extend(found.map(|h| (s, h)));
        }
        d.harmonics.sort_by_key(|(s, _)| s.index());
        d.read_main_spectrum();
        d
    }

    /// The math trace's scale: kept while the trace fits, refitted when it leaves the screen or
    /// shrinks to under a division.
    fn math_scale_for(&mut self, v: &[f64]) -> (f64, f64) {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for &x in v.iter().filter(|x| x.is_finite()) {
            lo = lo.min(x);
            hi = hi.max(x);
        }
        if !lo.is_finite() {
            return self.math_scale.unwrap_or((1.0, 0.0));
        }
        let fits = |(vdiv, off): (f64, f64)| {
            let (a, b) = (lo / vdiv + off, hi / vdiv + off);
            a >= -4.2 && b <= 4.2 && (hi - lo) / vdiv >= 1.0
        };
        match self.math_scale {
            Some(s) if !self.math_auto || fits(s) => s,
            _ => {
                let vdiv = ceil_125(((hi - lo) / 6.0).max(1e-9));
                let off = (-(hi + lo) / 2.0 / vdiv * 5.0).round() / 5.0;
                self.math_scale = Some((vdiv, off));
                (vdiv, off)
            }
        }
    }
}

/// Runs the configured serial decoder on CH1/CH2 volts.
fn decode_record(cfg: &DecodeCfg, ch1: Option<&[f64]>, ch2: Option<&[f64]>, rate: f64) -> (Vec<Annotation>, String) {
    let (a, b) = if cfg.channel == 2 { (ch2, ch1) } else { (ch1, ch2) };
    let other = if cfg.channel == 2 { 1 } else { 2 };
    let ch = cfg.channel;
    match cfg.protocol {
        Protocol::Off => (Vec::new(), String::new()),
        Protocol::Uart => {
            let Some(line) = a else { return (Vec::new(), format!("UART: CH{ch} is off")) };
            let (items, baud) = decode::uart(line, rate, &cfg.uart);
            let info = match baud {
                Some(b) => format!("UART on CH{ch}, {} baud{}", b.round(), if cfg.uart.baud.is_none() { " (detected)" } else { "" }),
                None => format!("UART on CH{ch}: no data"),
            };
            (items, info)
        }
        Protocol::I2c => match (a, b) {
            (Some(sda), Some(scl)) => (decode::i2c(sda, scl), format!("I2C: SDA CH{ch}, SCL CH{other}")),
            _ => (Vec::new(), "I2C needs both channels on".into()),
        },
        Protocol::Spi => match (a, b) {
            (Some(clk), Some(data)) => (decode::spi(clk, data, &cfg.spi), format!("SPI: clock CH{ch}, data CH{other}")),
            _ => (Vec::new(), "SPI needs both channels on".into()),
        },
        Protocol::Can => {
            let Some(line) = a else { return (Vec::new(), format!("CAN: CH{ch} is off")) };
            let (items, bitrate) = decode::can(line, rate, &cfg.can);
            let info = match bitrate {
                Some(b) => {
                    let how = if cfg.can.bitrate.is_none() { " (detected)" } else { "" };
                    format!("CAN on CH{ch}, {}{how}{}", measure::si(b, "bit/s"), too_coarse(rate / b))
                }
                None => format!("CAN on CH{ch}: no data"),
            };
            (items, info)
        }
        Protocol::Lin => {
            let Some(line) = a else { return (Vec::new(), format!("LIN: CH{ch} is off")) };
            let (items, baud) = decode::lin(line, rate);
            let info = match baud {
                Some(b) => format!("LIN on CH{ch}, {} baud", b.round()),
                None => format!("LIN on CH{ch}: no frame with a break and a sync byte"),
            };
            (items, info)
        }
        Protocol::OneWire => {
            let Some(line) = a else { return (Vec::new(), format!("1-Wire: CH{ch} is off")) };
            let items = decode::onewire(line, rate);
            // a written 1 is a low of a few microseconds: it needs a sample every 3 µs or so
            let coarse = if rate < 2.4e5 { format!(": {} per sample, set a faster time base", measure::si(1.0 / rate, "s")) } else { String::new() };
            // decoding starts at a reset: the slots before it are of a transaction that began earlier
            let started = items.iter().any(|a| matches!(a.kind, decode::Kind::Ack | decode::Kind::Nack));
            let info = if started {
                format!("1-Wire on CH{ch}{coarse}")
            } else {
                format!("1-Wire on CH{ch}: no reset with its presence pulse in the record; trigger on the reset (a low of 480 µs){coarse}")
            };
            (items, info)
        }
    }
}

/// A note when a record has too few samples per bit to decode.
fn too_coarse(samples_per_bit: f64) -> String {
    if samples_per_bit < decode::MIN_SAMPLES_PER_BIT { format!(": {samples_per_bit:.1} samples per bit, set a faster time base") } else { String::new() }
}

#[cfg(test)]
pub(super) mod tests {
    #[test]
    fn trace_names_are_trimmed_cut_and_optional() {
        let names = ["  Vin ".to_string(), String::new(), "A very long name for the math trace".to_string()];
        assert_eq!(super::name_in(&names, Source::Ch1).as_deref(), Some("Vin"));
        assert_eq!(super::name_in(&names, Source::Ch2), None);
        assert_eq!(super::name_in(&names, Source::Math).map(|n| n.chars().count()), Some(super::NAME_MAX));
    }

    use std::sync::Arc;

    use husbb::protocol::{Acquisition, Header, Trace};
    use husbb::scope::{Settings, Slope, Sweep};

    use super::*;

    fn frame() -> Frame {
        let traces = vec![
            Trace { channel: 1, samples: (0..1000i32).map(|k| (k % 50 - 25) as i8).collect() },
            Trace { channel: 2, samples: (0..1000i32).map(|k| (k % 20 - 10) as i8).collect() },
        ];
        let header = Header {
            running: true,
            triggered: true,
            total: 2099,
            offsets: [0, 0, 0, 0],
            volts_per_div: [1.0, 0.5, 1.0, 1.0],
            enabled: [true, true, false, false],
            sample_rate: 1e6,
        };
        let settings = Settings {
            timebase: 100e-6,
            x_increment: 1e-6,
            x_origin: -500e-6,
            trigger_source: 1,
            trigger_level: 0.0,
            trigger_slope: Slope::Rising,
            trigger_sweep: Sweep::Auto,
            probe: [1.0, 1.0],
            coupling: ["DC".into(), "DC".into()],
        };
        Frame { acq: Arc::new(Acquisition { header, traces }), settings, changed_at: Instant::now(), seq: 1 }
    }

    #[test]
    fn gate_range_holds_the_samples_inside_the_span() {
        // samples at -1, -0.9, ... 1 ms (21 of them)
        let (t0, dt, n) = (-1e-3, 1e-4, 21);
        assert_eq!(gate_range((-0.5e-3, 0.5e-3), t0, dt, n), Some((5, 16)));
        // reversed span, and the record's own ends
        assert_eq!(gate_range((0.5e-3, -0.5e-3), t0, dt, n), Some((5, 16)));
        assert_eq!(gate_range((-5e-3, 5e-3), t0, dt, n), Some((0, 21)));
        // between two samples, or off the record: nothing to measure
        assert_eq!(gate_range((0.01e-3, 0.02e-3), t0, dt, n), None);
        assert_eq!(gate_range((2e-3, 3e-3), t0, dt, n), None);
        assert_eq!(gate_range((f64::NAN, 1e-3), t0, dt, n), None);
    }

    fn cfg(op: MathOp, formula: &str, unit: &str) -> ProcCfg {
        ProcCfg {
            ohms: [None; 2],
            gate: None,
            per_cycle: false,
            mode: AcqMode::Normal,
            avg_n: 1,
            math: MathCfg { op, ..MathCfg::default() },
            formula: formula_hash(formula),
            formula_unit: math_unit(unit),
            fft: FftCfg::default(),
            need_fft: false,
            harmonics: [false; 3],
            decode: DecodeCfg::default(),
        }
    }

    #[test]
    fn a_channel_across_a_shunt_shows_amperes_and_gives_the_power() {
        let f = frame();
        let mut pipe = Pipeline::default();
        let volts = pipe.derive_raw(&f, &cfg(MathOp::Mul, "", "V"));
        assert_eq!((volts.trace(Source::Math).unwrap().unit, volts.power()), ("V²", None));
        let amps = ProcCfg { ohms: [None, Some(0.1)], ..cfg(MathOp::Mul, "", "V") };
        // a record that is held follows the setting, there and back
        let d = pipe.derive_again(&volts, &amps).unwrap();
        let (was, is) = (volts.trace(Source::Ch2).unwrap(), d.trace(Source::Ch2).unwrap());
        assert_eq!((is.unit, d.trace(Source::Ch1).unwrap().unit, d.trace(Source::Math).unwrap().unit), ("A", "V", "W"));
        assert!((is.volts[3] - 10.0 * was.volts[3]).abs() < 1e-9 && (is.vdiv - 10.0 * was.vdiv).abs() < 1e-9);
        assert!((is.y_div(is.volts[3]) - was.y_div(was.volts[3])).abs() < 1e-9);
        let back = pipe.derive_again(&d, &volts.cfg).unwrap();
        assert!(back.trace(Source::Ch2).unwrap().volts.iter().zip(&was.volts).all(|(a, b)| (a - b).abs() < 1e-12));
        // the power is the mean of the math trace, and its measurements have units of their own
        let of = |k: MeasKind| d.value(&MeasItem::new(k, Source::Ch2));
        let mean = d.value(&MeasItem::new(MeasKind::Vavg, Source::Math)).unwrap();
        assert!((of(MeasKind::RealPower).unwrap() - mean).abs() < 0.05 * of(MeasKind::ApparentPower).unwrap());
        assert_eq!(d.unit_of(&MeasItem::new(MeasKind::ReactivePower, Source::Ch1)), "var");
        assert_eq!((of(MeasKind::Dbv), of(MeasKind::Vrms).is_some()), (None, true));
        assert_eq!(volts.value(&MeasItem::new(MeasKind::PowerFactor, Source::Ch1)), None);
        // the trigger level is in what its source shows
        let mut f = f;
        (f.settings.trigger_source, f.settings.trigger_level) = (2, 0.05);
        assert_eq!(pipe.derive_raw(&f, &amps).trigger_level(), "500mA");
    }

    #[test]
    fn formula_math_trace() {
        let f = frame();
        let mut pipe = Pipeline::default();
        pipe.set_formula("ch1 * ch2 + 0 * t");
        let d = pipe.derive_raw(&f, &cfg(MathOp::Formula, "ch1 * ch2 + 0 * t", "W"));
        let volts = |s: Source| d.traces.iter().find(|t| t.source == s).map(|t| t.volts.clone()).unwrap();
        let (a, b, m) = (volts(Source::Ch1), volts(Source::Ch2), volts(Source::Math));
        assert_eq!(m.len(), a.len());
        assert!(m.iter().zip(a.iter().zip(&b)).all(|(m, (a, b))| (m - a * b).abs() < 1e-12));
        let math = d.traces.iter().find(|t| t.source == Source::Math).unwrap();
        assert_eq!((math.unit, math.label.as_str()), ("W", "ch1 * ch2 + 0 * t"));
        // the same as the built-in product
        let p = pipe.derive_raw(&f, &cfg(MathOp::Mul, "", "V"));
        assert_eq!(p.traces.iter().find(|t| t.source == Source::Math).unwrap().volts, m);

        // a formula that does not parse gives no trace, and says why
        pipe.set_formula("ch3 + 1");
        let d = pipe.derive_raw(&f, &cfg(MathOp::Formula, "ch3 + 1", "V"));
        assert!(d.traces.iter().all(|t| t.source != Source::Math));
        assert!(matches!(&pipe.formula, Some(Err(e)) if e.contains("ch3")));

        // every remote name has a short and a long form of its own
        let mut forms = Vec::new();
        for k in MeasKind::all() {
            let long = k.scpi().to_ascii_uppercase();
            let short: String = k.scpi().chars().take_while(|c| !c.is_ascii_lowercase()).collect();
            if short != long {
                forms.push(short);
            }
            forms.push(long);
        }
        let distinct: std::collections::HashSet<&String> = forms.iter().collect();
        assert_eq!(distinct.len(), forms.len());
        assert_eq!(MeasKind::all().count(), 47);

        assert_eq!(math_unit("Ω"), "Ω");
        assert_eq!(math_unit("parsecs"), "V");
        assert_eq!(clip("abcdefghij", 6), "abc...");
    }

    #[test]
    fn a_held_record_follows_the_settings_and_stays_what_it_was() {
        let time_view = ProcCfg { mode: AcqMode::Average, avg_n: 16, ..cfg(MathOp::Off, "", "V") };
        let mut pipe = Pipeline::default();
        let mut f = frame();
        for (k, shift) in [0i8, 4, 8].into_iter().enumerate() {
            let traces = frame().acq.traces.iter().map(|t| Trace { channel: t.channel, samples: t.samples.iter().map(|s| s + shift).collect() }).collect();
            f = Frame {
                acq: Arc::new(Acquisition { header: f.acq.header.clone(), traces }),
                changed_at: f.changed_at + std::time::Duration::from_millis(1),
                seq: k as u64 + 1,
                ..frame()
            };
            assert!(pipe.update(Some(&f), &time_view, &[]).is_some());
        }
        let held = pipe.live.clone().unwrap();
        let volts = |d: &Derived| d.trace(Source::Ch1).unwrap().volts.clone();
        assert!(held.spectra.is_empty() && held.averaged == 3 && volts(&held) != f.acq.volts(1).unwrap());
        assert!(pipe.derive_again(&held, &time_view).is_none());
        // the spectrum is asked for, then the math: both of the average that was held
        let fft_view = ProcCfg { need_fft: true, ..time_view };
        let with_fft = pipe.derive_again(&held, &fft_view).unwrap();
        assert!(!with_fft.spectra.is_empty() && volts(&with_fft) == volts(&held) && with_fft.averaged == 3);
        let math = MathCfg { op: MathOp::Sub, ..fft_view.math };
        let with_math = pipe.derive_again(&with_fft, &ProcCfg { math, ..fft_view }).unwrap();
        let (a, b, m) = (volts(&with_math), &with_math.trace(Source::Ch2).unwrap().volts, &with_math.trace(Source::Math).unwrap().volts);
        assert!(a == volts(&held) && m.iter().zip(a.iter().zip(b)).all(|(m, (a, b))| (m - (a - b)).abs() < 1e-12));
        // back in the first view nothing is worked out again, nor when it stops being averaged
        assert!(pipe.derive_again(&with_math, &ProcCfg { math, mode: AcqMode::Normal, ..time_view }).is_none());
        // spectra combined of several records stay so while they are for the same window
        let mut combined = with_fft.clone();
        combined.spectra_averaged = 8;
        combined.spectra[0].1.vrms[1] = 7.0;
        let again = pipe.derive_again(&combined, &ProcCfg { math, ..fft_view }).unwrap();
        assert!(again.spectra_averaged == 8 && again.spectra[0].1.vrms[1] == 7.0 && again.trace(Source::Math).is_some());
        let mut other = fft_view;
        other.fft.window = husbb::spectrum::Window::Rectangular;
        assert_ne!(other.fft.window, fft_view.fft.window);
        let again = pipe.derive_again(&combined, &other).unwrap();
        assert!(again.spectra_averaged == 0 && again.spectra[0].1.vrms[1] != 7.0);
    }

    /// A record of 4 ms with these two waves on the channels, volts over seconds.
    fn waves(a: impl Fn(f64) -> f64, b: impl Fn(f64) -> f64) -> Frame {
        let of = |f: &dyn Fn(f64) -> f64, vdiv: f64| (0..4000).map(|k| (f(k as f64 * 1e-6) / vdiv * COUNTS_PER_DIV).round() as i8).collect();
        let f = frame();
        let traces = vec![Trace { channel: 1, samples: of(&a, 1.0) }, Trace { channel: 2, samples: of(&b, 0.5) }];
        Frame { acq: Arc::new(Acquisition { header: f.acq.header.clone(), traces }), ..f }
    }

    pub fn sine(f: f64, amplitude: f64) -> impl Fn(f64) -> f64 {
        move |t| amplitude * (std::f64::consts::TAU * f * t).sin()
    }

    pub fn square(f: f64, amplitude: f64) -> impl Fn(f64) -> f64 {
        // (its edges between two samples)
        move |t| if (f * (t + 0.5e-6)).fract() < 0.5 { amplitude } else { -amplitude }
    }

    /// A record of these two waves with the harmonics of its traces, for what shows them.
    pub fn taken_apart(a: impl Fn(f64) -> f64, b: impl Fn(f64) -> f64, math: MathOp) -> Derived {
        Pipeline::default().derive_raw(&waves(a, b), &ProcCfg { harmonics: [true; 3], ..cfg(math, "", "V") })
    }

    #[test]
    fn channels_are_taken_apart_at_the_same_fundamental() {
        let thd = |d: &Derived, s: Source| d.value(&MeasItem::new(MeasKind::Thd, s));
        let f = waves(square(1000.0, 2.0), sine(3000.0, 1.0));
        let mut asked = ProcCfg { harmonics: [true, true, false], ..cfg(MathOp::Off, "", "V") };
        let mut pipe = Pipeline::default();
        let d = pipe.derive_raw(&f, &asked);
        let [(Source::Ch1, a), (Source::Ch2, b)] = &d.harmonics[..] else { panic!("{:?}", d.harmonics) };
        assert!((a.f0 - 1000.0).abs() < 0.2 && (b.f0 - 1000.0).abs() < 0.2, "{} {}", a.f0, b.f0);
        assert!((100.0 * a.share(&a.lines[2]) - 33.3).abs() < 0.3 && b.base().order == 3);
        assert!((thd(&d, Source::Ch1).unwrap() - 47.0).abs() < 1.0 && thd(&d, Source::Ch2).is_none());
        // with the faster one in charge each has its own
        asked.fft.main = Source::Ch2;
        let d = pipe.derive_raw(&f, &asked);
        assert!((d.harmonics[1].1.f0 - 3000.0).abs() < 1.0 && (d.harmonics[0].1.f0 - 1000.0).abs() < 0.2);
        assert!(thd(&d, Source::Ch2).unwrap() < 1.5);
        // one nobody asked for is found when its THD is wanted
        let d = pipe.derive_raw(&f, &cfg(MathOp::Off, "", "V"));
        assert!(d.harmonics.is_empty() && (thd(&d, Source::Ch1).unwrap() - 47.0).abs() < 1.0);
        assert!(thd(&d, Source::Math).is_none());
        // a fundamental that is told counts for all of them
        asked.fft.harmonics.f0 = Some(500.0);
        let d = pipe.derive_raw(&f, &asked);
        assert_eq!(d.harmonics.iter().map(|(_, h)| h.base().order).collect::<Vec<_>>(), [2, 6]);
    }

    #[test]
    fn there_is_one_fundamental_and_one_thd() {
        // four periods, the 3rd harmonic of which is stronger than the fundamental
        let f = waves(|t| 0.5 * sine(1000.0, 1.0)(t) + sine(3000.0, 1.0)(t), square(1000.0, 2.0));
        let mut asked = ProcCfg { need_fft: true, ..cfg(MathOp::Off, "", "V") };
        asked.harmonics = asked.fft.harmonics_of();
        assert_eq!(asked.harmonics, [true, false, false]);
        let of = |asked: &ProcCfg| {
            let d = Pipeline::default().derive_raw(&f, asked);
            let measured = d.value(&MeasItem::new(MeasKind::Thd, asked.fft.main));
            let x = d.purity().unwrap();
            assert!((100.0 * x.thd - measured.unwrap()).abs() < 1e-9, "{x:?} and {measured:?} measured");
            assert!((x.f0 - 1000.0).abs() < 0.2 && (d.tone.unwrap() - x.f0).abs() < 1e-9 && x.noise.is_none() && !x.is_sine(), "{x:?}");
            (x.thd, x.dbc.clone())
        };
        let (thd, dbc) = of(&asked);
        assert!((thd - 2.0).abs() < 0.01 && (dbc[1] - 6.02).abs() < 0.05 && dbc[0] < -30.0, "{thd} {dbc:?}");
        asked.fft.main = Source::Ch2;
        asked.harmonics = asked.fft.harmonics_of();
        assert!((of(&asked).0 - 0.47).abs() < 0.01);
        // a sine: its noise too, once there are periods enough to tell it from its harmonics
        for (freq, noise) in [(1000.0, false), (5000.0, true)] {
            let f = waves(sine(freq, 2.0), |_| 0.0);
            asked.fft.main = Source::Ch1;
            asked.harmonics = asked.fft.harmonics_of();
            let d = Pipeline::default().derive_raw(&f, &asked);
            let x = d.purity().unwrap();
            assert!(x.is_sine() && x.thd < 0.01 && x.noise.is_some() == noise, "{x:?}");
            assert!(x.noise.is_none_or(|n| n.thd_n > x.thd && n.enob > 6.0), "{x:?}");
        }
        // with nothing but steps of the converter there is nothing to say
        let d = Pipeline::default().derive_raw(&waves(|_| 0.0, |_| 0.0), &asked);
        assert!(d.tone.is_none() && d.purity().is_none());
    }

    #[test]
    fn harmonics_are_of_the_samples_in_the_gate() {
        // a sine that turns into a square in the middle of the record
        let f = waves(|t| if t < 2e-3 { sine(1000.0, 2.0)(t) } else { square(1000.0, 2.0)(t) }, |_| 0.0);
        let mut asked = ProcCfg { harmonics: [true, false, false], ..cfg(MathOp::Off, "", "V") };
        // (the time axis starts at 0.5 ms)
        for (gate, least, most) in [((0.6e-3, 2.4e-3), 0.0, 1.5), ((2.7e-3, 4.4e-3), 45.0, 49.0)] {
            asked.gate = Some(gate);
            let d = Pipeline::default().derive_raw(&f, &asked);
            let (_, h) = &d.harmonics[0];
            let thd = 100.0 * h.thd().unwrap();
            assert!((least..most).contains(&thd), "{gate:?}: {thd}");
            // its times count from the first sample of the record, not of the gate
            let volts = &d.trace(Source::Ch1).unwrap().volts;
            for i in [700, 1300, 2700, 3300] {
                let (t, v) = (i as f64 * d.dt, volts[i]);
                let (a, b) = d.measured.unwrap();
                if (a..b).contains(&i) {
                    assert!((h.at(t, 50) - v).abs() < 0.2, "{gate:?}: {} at {t}, {v} sampled", h.at(t, 50));
                }
            }
        }
        // a gate shorter than a period and a half has nothing to tell the period from
        asked.gate = Some((1e-3, 2.1e-3));
        assert!(Pipeline::default().derive_raw(&f, &asked).harmonics.is_empty());
    }

    #[test]
    fn harmonics_of_several_records_are_averaged_and_a_new_scale_does_not_start_them_anew() {
        let mut asked = ProcCfg { harmonics: [true, false, false], need_fft: true, ..cfg(MathOp::Off, "", "V") };
        asked.fft.combine = Combine::Average(4);
        let mut pipe = Pipeline::default();
        let level = |pipe: &mut Pipeline, asked: &ProcCfg, k: u64, amplitude: f64| {
            let f = waves(sine(1000.0, amplitude), |_| 0.0);
            let f = Frame { seq: k, changed_at: f.changed_at + std::time::Duration::from_millis(k), ..f };
            let d = pipe.update(Some(&f), asked, &[]).unwrap().derived;
            (d.spectra_averaged, d.harmonics[0].1.lines[0].rms * std::f64::consts::SQRT_2)
        };
        assert_eq!(level(&mut pipe, &asked, 1, 1.0).0, 1);
        let (n, v) = level(&mut pipe, &asked, 2, 2.0);
        assert!(n == 2 && (v - 1.5).abs() < 0.02, "{n} {v}");
        // looking closer at small harmonics, or on a logarithmic axis, changes nothing about them
        (asked.fft.harmonics.top, asked.fft.log_freq, asked.fft.ref_db) = (0.1, true, 0.0);
        let (n, v) = level(&mut pipe, &asked, 3, 3.0);
        assert!(n == 3 && (v - 2.0).abs() < 0.02, "{n} {v}");
        // the record held: the same while the fundamental is looked for in the same way
        let held = pipe.live.clone().unwrap();
        let more = ProcCfg { harmonics: [true, true, false], ..asked };
        let again = pipe.derive_again(&held, &more).unwrap();
        assert!((again.harmonics[0].1.lines[0].rms * std::f64::consts::SQRT_2 - 2.0).abs() < 0.02);
        asked.fft.harmonics.f0 = Some(1000.0);
        let again = pipe.derive_again(&held, &asked).unwrap();
        assert!((again.harmonics[0].1.lines[0].rms * std::f64::consts::SQRT_2 - 3.0).abs() < 0.02);
        // told another fundamental, the average starts anew
        let (n, v) = level(&mut pipe, &asked, 4, 1.0);
        assert!(n == 1 && (v - 1.0).abs() < 0.02, "{n} {v}");
    }
}

/// Time per record of the analysis, with demo records: `cargo test --release --bin HUSBB --
/// --ignored --nocapture pipeline_speed`.
#[cfg(test)]
mod speed {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::*;

    fn frames(n: usize) -> Vec<Frame> {
        let mut scope = husbb::demo::DemoScope::default();
        (0..n)
            .map(|k| {
                let (acq, settings) = scope.acquire();
                Frame { acq: Arc::new(acq), settings, changed_at: Instant::now() + Duration::from_millis(k as u64), seq: k as u64 }
            })
            .collect()
    }

    fn cfg() -> ProcCfg {
        ProcCfg {
            ohms: [None; 2],
            gate: None,
            per_cycle: false,
            mode: AcqMode::Normal,
            avg_n: 16,
            math: MathCfg::default(),
            formula: 0,
            formula_unit: "",
            fft: FftCfg::default(),
            need_fft: false,
            harmonics: [false; 3],
            decode: DecodeCfg::default(),
        }
    }

    fn run(name: &str, frames: &[Frame], cfg: &ProcCfg) {
        let items = MeasItem::defaults();
        let mut pipe = Pipeline::default();
        let mut worst = Duration::ZERO;
        let start = Instant::now();
        for f in frames {
            let t = Instant::now();
            assert!(pipe.update(Some(f), cfg, &items).is_some());
            worst = worst.max(t.elapsed());
        }
        let per = start.elapsed() / frames.len() as u32;
        println!("{name:<34} {:>8.3} ms per record, worst {:>7.3} ms", per.as_secs_f64() * 1e3, worst.as_secs_f64() * 1e3);
    }

    #[test]
    #[ignore]
    fn pipeline_speed() {
        let frames = frames(60);
        println!("{} points per trace", frames[0].acq.points());
        run("time view", &frames, &cfg());
        run("with the spectrum", &frames, &ProcCfg { need_fft: true, ..cfg() });
        run("with the harmonics", &frames, &ProcCfg { need_fft: true, harmonics: [true, true, false], ..cfg() });
        run("statistics per cycle", &frames, &ProcCfg { per_cycle: true, ..cfg() });
        run("average of 16", &frames, &ProcCfg { mode: AcqMode::Average, ..cfg() });
        run("envelope", &frames, &ProcCfg { mode: AcqMode::Envelope, ..cfg() });
        let mut uart = cfg();
        uart.decode.protocol = Protocol::Uart;
        run("UART decoding", &frames, &uart);
        let mut math = cfg();
        math.math.op = husbb::dsp::MathOp::Sub;
        run("math CH1 - CH2", &frames, &math);
    }
}
