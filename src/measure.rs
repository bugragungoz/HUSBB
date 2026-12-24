//! Automatic measurements on one channel record, computed on the PC.
//!
//! Definitions follow common scope practice: edges are mid-level crossings with hysteresis,
//! interpolated between samples; rise and fall are 10-90 % of the top-base amplitude; top and
//! base are the histogram modes of a pulse, or the extremes of any other shape.

use crate::spectrum;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measurements {
    pub vmax: f64,
    pub vmin: f64,
    pub vpp: f64,
    /// Flat top of a pulse (upper histogram mode), Vmax for other shapes.
    pub vtop: f64,
    /// Flat base of a pulse (lower histogram mode), Vmin for other shapes.
    pub vbase: f64,
    pub vamp: f64,
    /// 50 % level between base and top.
    pub vmid: f64,
    pub vavg: f64,
    pub vrms: f64,
    /// Mean and RMS over the first whole period.
    pub cycle_mean: Option<f64>,
    pub cycle_rms: Option<f64>,
    /// RMS with the mean removed.
    pub vac: f64,
    /// Percent of Vamp above Vtop; only for pulses.
    pub overshoot: Option<f64>,
    /// Percent of Vamp below Vbase; only for pulses.
    pub preshoot: Option<f64>,
    /// `None` when fewer than two rising edges are in the record, or the trace is flat.
    pub freq: Option<f64>,
    pub period: Option<f64>,
    /// Positive duty cycle in percent.
    pub duty: Option<f64>,
    pub neg_duty: Option<f64>,
    pub pos_width: Option<f64>,
    pub neg_width: Option<f64>,
    /// 10-90 % rise time.
    pub rise: Option<f64>,
    /// 90-10 % fall time.
    pub fall: Option<f64>,
    pub rising_edges: usize,
    pub falling_edges: usize,
    /// Complete high and low pulses (an edge followed by the opposite edge).
    pub pos_pulses: usize,
    pub neg_pulses: usize,
    /// Time of the first maximum and minimum, from the first sample.
    pub t_max: f64,
    pub t_min: f64,
    /// Integral over the record and over the first whole period (volt-seconds).
    pub area: f64,
    pub cycle_area: Option<f64>,
    /// From the first to the last edge in the record.
    pub burst_width: Option<f64>,
    /// Sample interval. Times shorter than about two samples are at the resolution limit.
    pub dt: f64,
}

impl Measurements {
    /// 90 % and 10 % of the way from base to top: the levels rise and fall times are taken at.
    pub fn upper(&self) -> f64 {
        self.vbase + 0.9 * self.vamp
    }

    pub fn lower(&self) -> f64 {
        self.vbase + 0.1 * self.vamp
    }

    /// Mean slope of the rising edges between the 10 % and 90 % levels.
    pub fn slew_rise(&self) -> Option<f64> {
        self.rise.filter(|r| *r > 0.0).map(|r| 0.8 * self.vamp / r)
    }

    /// Mean slope of the falling edges between the 90 % and 10 % levels (negative).
    pub fn slew_fall(&self) -> Option<f64> {
        self.fall.filter(|f| *f > 0.0).map(|f| -0.8 * self.vamp / f)
    }

    /// Peak over RMS: 1.414 for a sine, 1 for a symmetric square, larger for pulses and spikes.
    pub fn crest(&self) -> Option<f64> {
        (self.vrms > 0.0).then(|| self.vmax.abs().max(self.vmin.abs()) / self.vrms)
    }
}

/// Mid-level crossings, as fractional sample indices.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edges {
    pub rising: Vec<f64>,
    pub falling: Vec<f64>,
}

/// Crossings of `mid` with hysteresis `hyst`, so noise near the level is not counted. Only
/// complete transitions count: the first state reached in the record is not an edge.
pub fn edges(v: &[f64], mid: f64, hyst: f64) -> Edges {
    let mut out = Edges::default();
    let mut high: Option<bool> = None;
    for (i, &x) in v.iter().enumerate() {
        if x > mid + hyst && high != Some(true) {
            if high == Some(false) {
                out.rising.push(crossing_before(v, i, mid, true));
            }
            high = Some(true);
        } else if x < mid - hyst && high != Some(false) {
            if high == Some(true) {
                out.falling.push(crossing_before(v, i, mid, false));
            }
            high = Some(false);
        }
    }
    out
}

/// Last crossing of `level` at or before sample `i`, interpolated.
fn crossing_before(v: &[f64], i: usize, level: f64, rising: bool) -> f64 {
    let past = |x: f64| if rising { x > level } else { x < level };
    let mut j = i;
    while j > 0 && past(v[j - 1]) {
        j -= 1;
    }
    if j == 0 {
        return 0.0;
    }
    let (a, b) = (v[j - 1], v[j]);
    let frac = if b != a { ((level - a) / (b - a)).clamp(0.0, 1.0) } else { 0.5 };
    (j - 1) as f64 + frac
}

/// Interpolated crossing of `level` searching from `from` in `step` direction (+1 or -1), at most
/// `limit` samples. Returns the fractional index.
fn crossing_from(v: &[f64], from: f64, level: f64, rising: bool, step: isize, limit: usize) -> Option<f64> {
    let n = v.len() as isize;
    // Walking back on a rising edge we look for the last sample below the level; walking forward
    // for the first sample above it (and the mirror image for a falling edge).
    let reached = |x: f64| if (step > 0) == rising { x >= level } else { x <= level };
    let mut k = if step > 0 { from.ceil() as isize } else { from.floor() as isize };
    for _ in 0..limit {
        if k < 0 || k >= n {
            return None;
        }
        if reached(v[k as usize]) {
            let prev = k - step;
            if prev < 0 || prev >= n {
                return None;
            }
            let (a, b) = (v[prev as usize], v[k as usize]);
            let frac = if b != a { ((level - a) / (b - a)).clamp(0.0, 1.0) } else { 0.5 };
            return Some(prev as f64 + frac * step as f64);
        }
        k += step;
    }
    None
}

/// Top and base levels from the histogram: the modes of the upper and lower half when they stand
/// out (a pulse with flat levels), otherwise the extremes.
pub(crate) fn top_base(v: &[f64], vmin: f64, vmax: f64, lsb: f64) -> (f64, f64, bool) {
    let vpp = vmax - vmin;
    let bin = if lsb > 0.0 { lsb } else { vpp / 256.0 };
    if vpp <= 0.0 || bin <= 0.0 {
        return (vmax, vmin, false);
    }
    let nbins = ((vpp / bin).round() as usize + 1).min(4096);
    let scale = (nbins - 1) as f64 / vpp;
    let mut hist = vec![0u32; nbins];
    for &x in v {
        hist[(((x - vmin) * scale).round() as usize).min(nbins - 1)] += 1;
    }
    let half = nbins / 2;
    // A flat level holds a large share of its half within a couple of counts of the mode; the
    // crests of a sine or triangle do not.
    let mode = |range: std::ops::Range<usize>| -> Option<usize> {
        let total: u32 = hist[range.clone()].iter().sum();
        let (i, _) = hist[range.clone()].iter().enumerate().max_by_key(|(_, c)| **c)?;
        let i = range.start + i;
        let near: u32 = hist[i.saturating_sub(2).max(range.start)..(i + 3).min(range.end)].iter().sum();
        (total >= 10 && near as f64 >= 0.3 * total as f64).then_some(i)
    };
    match (mode(half..nbins), mode(0..half.max(1))) {
        (Some(t), Some(b)) if t > b => (vmin + t as f64 / scale, vmin + b as f64 / scale, true),
        _ => (vmax, vmin, false),
    }
}

/// The timing of each cycle of a record, where `Measurements` has their mean: seconds, duty in
/// percent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cycles {
    /// From each rising edge to the next (falling edges when there is only one rising edge).
    pub periods: Vec<f64>,
    /// Widths of the high and the low pulses.
    pub highs: Vec<f64>,
    pub lows: Vec<f64>,
    /// High (low) part of each period from a rising (falling) edge to the next.
    pub duty: Vec<f64>,
    pub neg_duty: Vec<f64>,
    /// 10-90 % rise and 90-10 % fall time of each edge.
    pub rises: Vec<f64>,
    pub falls: Vec<f64>,
}

/// `lsb` is the voltage of one ADC count: a trace swinging less than 5 counts is treated as flat,
/// since ADC noise alone spans 2-3 counts.
pub fn measure(volts: &[f64], sample_rate: f64, lsb: f64) -> Option<Measurements> {
    measure_cycles(volts, sample_rate, lsb).map(|(m, _)| m)
}

/// Part of each period from an edge of `starts` to the next that lasts until the first edge of
/// `ends` after it, percent.
fn part_of_periods(starts: &[f64], ends: &[f64]) -> Vec<f64> {
    starts.windows(2).filter_map(|w| ends.iter().find(|&&e| e > w[0] && e < w[1]).map(|&e| 100.0 * (e - w[0]) / (w[1] - w[0]))).collect()
}

/// The measurements of `measure` and the values of each cycle they are the mean of.
pub fn measure_cycles(volts: &[f64], sample_rate: f64, lsb: f64) -> Option<(Measurements, Cycles)> {
    analyse(volts, sample_rate, lsb).map(|(m, c, _)| (m, c))
}

/// Where the measurements of a record are taken, to show them over the trace: sample positions
/// (fractional indices from the first sample measured).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Landmarks {
    /// Mid-level crossings, the edges timing measurements are taken between.
    pub rising: Vec<f64>,
    pub falling: Vec<f64>,
    /// The 10 % and 90 % crossings of each rising edge, the 90 % and 10 % crossings of each
    /// falling edge (the edges where both were found).
    pub rises: Vec<(f64, f64)>,
    pub falls: Vec<(f64, f64)>,
    /// First maximum and minimum.
    pub imax: usize,
    pub imin: usize,
}

impl Landmarks {
    /// The edges periods are measured between: rising, or falling when there is only one rising
    /// edge.
    pub fn period_edges(&self) -> &[f64] {
        if self.rising.len() >= 2 { &self.rising } else { &self.falling }
    }
}

/// The measurements of `measure` with the places they are taken at.
pub fn landmarks(volts: &[f64], sample_rate: f64, lsb: f64) -> Option<(Measurements, Landmarks)> {
    analyse(volts, sample_rate, lsb).map(|(m, _, l)| (m, l))
}

/// The edge of `others` nearest to `at`, when it is less than `within` away.
pub fn nearest_edge(at: f64, others: &[f64], within: f64) -> Option<f64> {
    let b = others.iter().copied().min_by(|x, y| (x - at).abs().total_cmp(&(y - at).abs()))?;
    ((b - at).abs() <= within).then_some(b)
}

fn analyse(volts: &[f64], sample_rate: f64, lsb: f64) -> Option<(Measurements, Cycles, Landmarks)> {
    if volts.is_empty() || sample_rate.is_nan() || sample_rate <= 0.0 {
        return None;
    }
    let (mut vmax, mut vmin, mut sum, mut sq) = (f64::MIN, f64::MAX, 0.0, 0.0);
    let (mut imax, mut imin) = (0usize, 0usize);
    for (i, &v) in volts.iter().enumerate() {
        if v > vmax {
            vmax = v;
            imax = i;
        }
        if v < vmin {
            vmin = v;
            imin = i;
        }
        sum += v;
        sq += v * v;
    }
    let n = volts.len() as f64;
    let vavg = sum / n;
    let vrms = (sq / n).sqrt();
    let vac = (sq / n - vavg * vavg).max(0.0).sqrt();
    let vpp = vmax - vmin;
    let dt = 1.0 / sample_rate;
    let (vtop, vbase, pulse) = top_base(volts, vmin, vmax, lsb);
    let vamp = vtop - vbase;
    let mut m = Measurements {
        vmax,
        vmin,
        vpp,
        vtop,
        vbase,
        vamp,
        vmid: (vtop + vbase) / 2.0,
        vavg,
        vrms,
        cycle_mean: None,
        cycle_rms: None,
        vac,
        overshoot: (pulse && vamp > 0.0).then_some(100.0 * (vmax - vtop) / vamp),
        preshoot: (pulse && vamp > 0.0).then_some(100.0 * (vbase - vmin) / vamp),
        freq: None,
        period: None,
        duty: None,
        neg_duty: None,
        pos_width: None,
        neg_width: None,
        rise: None,
        fall: None,
        rising_edges: 0,
        falling_edges: 0,
        pos_pulses: 0,
        neg_pulses: 0,
        t_max: imax as f64 * dt,
        t_min: imin as f64 * dt,
        area: sum * dt,
        cycle_area: None,
        burst_width: None,
        dt,
    };
    let mut marks = Landmarks { imax, imin, ..Landmarks::default() };
    if !(vpp > 0.0 && vpp >= 5.0 * lsb) {
        return Some((m, Cycles::default(), marks));
    }
    let mid = (vtop + vbase) / 2.0;
    let hyst = (0.1 * vpp).max(1.5 * lsb);
    let e = edges(volts, mid, hyst);
    m.rising_edges = e.rising.len();
    m.falling_edges = e.falling.len();
    let first = e.rising.first().into_iter().chain(e.falling.first()).fold(f64::INFINITY, |a, &b| a.min(b));
    let last = e.rising.last().into_iter().chain(e.falling.last()).fold(f64::NEG_INFINITY, |a, &b| a.max(b));
    if last > first {
        m.burst_width = Some((last - first) * dt);
    }
    let mean = |xs: &[f64]| (!xs.is_empty()).then(|| xs.iter().sum::<f64>() / xs.len() as f64);

    let period_samples = if e.rising.len() >= 2 {
        Some((e.rising[e.rising.len() - 1] - e.rising[0]) / (e.rising.len() - 1) as f64)
    } else if e.falling.len() >= 2 {
        Some((e.falling[e.falling.len() - 1] - e.falling[0]) / (e.falling.len() - 1) as f64)
    } else {
        None
    };
    if let Some(p) = period_samples.filter(|p| *p > 0.0) {
        m.period = Some(p * dt);
        m.freq = Some(1.0 / (p * dt));
    }
    // first whole period, between the first two rising (or falling) edges
    let span = if e.rising.len() >= 2 {
        Some((e.rising[0], e.rising[1]))
    } else if e.falling.len() >= 2 {
        Some((e.falling[0], e.falling[1]))
    } else {
        None
    };
    if let Some((a, b)) = span {
        let length = (b - a) * dt;
        let (a, b) = (a.ceil() as usize, (b.floor() as usize).min(volts.len()));
        if b > a + 1 {
            let c = &volts[a..b];
            let k = c.len() as f64;
            let cycle_mean = c.iter().sum::<f64>() / k;
            m.cycle_mean = Some(cycle_mean);
            m.cycle_rms = Some((c.iter().map(|v| v * v).sum::<f64>() / k).sqrt());
            m.cycle_area = Some(cycle_mean * length);
        }
    }
    let highs: Vec<f64> = e.rising.iter().filter_map(|&r| e.falling.iter().find(|&&f| f > r).map(|&f| f - r)).collect();
    let lows: Vec<f64> = e.falling.iter().filter_map(|&f| e.rising.iter().find(|&&r| r > f).map(|&r| r - f)).collect();
    m.pos_pulses = highs.len();
    m.neg_pulses = lows.len();
    m.pos_width = mean(&highs).map(|w| w * dt);
    m.neg_width = mean(&lows).map(|w| w * dt);
    if let Some(p) = m.period {
        m.duty = m.pos_width.map(|w| 100.0 * w / p);
        m.neg_duty = m.neg_width.map(|w| 100.0 * w / p);
    }

    // 10-90 % transition times, searching at most half a period around each mid crossing
    let limit = period_samples.map_or(volts.len(), |p| (p / 2.0).ceil() as usize + 2);
    let (lo, hi) = (vbase + 0.1 * vamp, vbase + 0.9 * vamp);
    let rise_at: Vec<(f64, f64)> =
        e.rising.iter().filter_map(|&t| Some((crossing_from(volts, t, lo, true, -1, limit)?, crossing_from(volts, t, hi, true, 1, limit)?))).collect();
    let fall_at: Vec<(f64, f64)> =
        e.falling.iter().filter_map(|&t| Some((crossing_from(volts, t, hi, false, -1, limit)?, crossing_from(volts, t, lo, false, 1, limit)?))).collect();
    let rises: Vec<f64> = rise_at.iter().map(|(a, b)| b - a).collect();
    let falls: Vec<f64> = fall_at.iter().map(|(a, b)| b - a).collect();
    m.rise = mean(&rises).map(|r| r.max(0.0) * dt);
    m.fall = mean(&falls).map(|f| f.max(0.0) * dt);
    let times = |xs: &[f64]| xs.iter().map(|x| x.max(0.0) * dt).collect::<Vec<f64>>();
    let starts = if e.rising.len() >= 2 { &e.rising } else { &e.falling };
    let cycles = Cycles {
        periods: starts.windows(2).map(|w| (w[1] - w[0]) * dt).collect(),
        highs: times(&highs),
        lows: times(&lows),
        duty: part_of_periods(&e.rising, &e.falling),
        neg_duty: part_of_periods(&e.falling, &e.rising),
        rises: times(&rises),
        falls: times(&falls),
    };
    marks.rises = rise_at;
    marks.falls = fall_at;
    marks.rising = e.rising;
    marks.falling = e.falling;
    Some((m, cycles, marks))
}

/// Two-channel timing, B relative to A.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PairMeasurements {
    /// Mean time from each rising edge of A to the nearest rising edge of B (positive: B later).
    pub delay: Option<f64>,
    /// Phase of B behind A at A's frequency, degrees in (-180, 180] (positive: B lags).
    pub phase: Option<f64>,
}

pub fn pair(a: &[f64], b: &[f64], sample_rate: f64, lsb_a: f64, lsb_b: f64) -> PairMeasurements {
    let mut out = PairMeasurements::default();
    let (Some(ma), Some(mb)) = (measure(a, sample_rate, lsb_a), measure(b, sample_rate, lsb_b)) else { return out };
    let (Some(fa), Some(period)) = (ma.freq, ma.period) else { return out };
    if mb.vpp < 5.0 * lsb_b {
        return out;
    }
    if let Some(fb) = mb.freq
        && (fb / fa - 1.0).abs() > 0.02
    {
        return out; // different frequencies: no fixed phase relation
    }
    let ea = edges(a, (ma.vtop + ma.vbase) / 2.0, (0.1 * ma.vpp).max(1.5 * lsb_a));
    let eb = edges(b, (mb.vtop + mb.vbase) / 2.0, (0.1 * mb.vpp).max(1.5 * lsb_b));
    let half = period * sample_rate / 2.0;
    let delays: Vec<f64> = ea.rising.iter().filter_map(|&ta| Some(nearest_edge(ta, &eb.rising, half)? - ta)).collect();
    if !delays.is_empty() {
        out.delay = Some(delays.iter().sum::<f64>() / delays.len() as f64 / sample_rate);
    }
    let pa = spectrum::tone_phasor(a, sample_rate, fa);
    let pb = spectrum::tone_phasor(b, sample_rate, fa);
    if pa.norm() > 0.0 && pb.norm() > 0.0 {
        let mut d = (pa.arg() - pb.arg()).to_degrees();
        while d > 180.0 {
            d -= 360.0;
        }
        while d <= -180.0 {
            d += 360.0;
        }
        out.phase = Some(d);
    }
    out
}

const PREFIXES: [(f64, &str); 7] = [(1e9, "G"), (1e6, "M"), (1e3, "k"), (1.0, ""), (1e-3, "m"), (1e-6, "µ"), (1e-9, "n")];

/// A unit whose first symbol is squared (V², V²/s): a prefix is squared with it, so 1 mV² is
/// 1e-6 V².
fn squared(unit: &str) -> bool {
    unit.chars().nth(1) == Some('²')
}

/// Prefix for a magnitude of `unit`; `round` (just under 1) moves values that would round up to
/// 1000 into the next prefix.
pub(crate) fn prefix_for(magnitude: f64, round: f64, unit: &str) -> (f64, &'static str) {
    let last = PREFIXES[PREFIXES.len() - 1];
    if squared(unit) {
        // six decades to a prefix: 0.01 to 9999
        return PREFIXES.iter().map(|(s, p)| (s * s, *p)).find(|(s, _)| magnitude >= 0.01 * s * round).unwrap_or((last.0 * last.0, last.1));
    }
    PREFIXES.iter().copied().find(|(s, _)| magnitude >= s * round).unwrap_or(last)
}

/// Format with an SI prefix and 3 significant digits, e.g. `si(0.0002, "V") == "200mV"`.
pub fn si(value: f64, unit: &str) -> String {
    si_sig(value, unit, 3, true)
}

/// Format with an SI prefix and `sig` significant digits; `trim` drops trailing zeros.
pub fn si_sig(value: f64, unit: &str, sig: usize, trim: bool) -> String {
    if value == 0.0 {
        return format!("0{unit}");
    }
    if !value.is_finite() {
        return format!("--{unit}");
    }
    let round = 1.0 - 0.5 * 10f64.powi(-(sig as i32));
    let (scale, prefix) = prefix_for(value.abs(), round, unit);
    let x = value / scale;
    // digits after the point so that `sig` digits show (x is in 1..1000, of a squared unit in
    // 0.01..10000)
    let least = if squared(unit) { -2 } else { 0 };
    let decade = (least..=3).rev().find(|&d| x.abs() >= 10f64.powi(d) * round).unwrap_or(least);
    let digits = (sig as i32 - 1 - decade).max(0) as usize;
    // below the smallest prefix's last digit (an interpolated zero, 1e-16): plain zero, not "-0.000n"
    if x.abs() < 0.5 * 10f64.powi(-(digits as i32)) {
        return format!("0{unit}");
    }
    let s = format!("{x:.digits$}");
    let s = if trim && s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    format!("{s}{prefix}{unit}")
}

/// Digits after the point that write the multiples of `step` out in full: 0 for 1 and 20, 1 for
/// 0.1 and 0.5, 2 for 0.25.
pub fn step_digits(step: f64) -> usize {
    if !(step > 0.0 && step.is_finite()) {
        return 0;
    }
    // the margin takes a logarithm of -0.9999999 or -1.0000001 for the -1 that it is
    let d = (-step.log10() - 1e-9).ceil().clamp(0.0, 12.0);
    let first = step * 10f64.powf(d);
    (if (first - first.round()).abs() > 0.02 * first { d + 1.0 } else { d }) as usize
}

/// Axis label: the prefix follows `magnitude`, and the digits resolve `step`.
pub fn si_step(value: f64, step: f64, magnitude: f64, unit: &str) -> String {
    if !value.is_finite() {
        return format!("--{unit}");
    }
    let (scale, prefix) = prefix_for(magnitude.abs().max(step.abs()), 1.0, unit);
    let digits = step_digits(step / scale);
    let x = value / scale;
    let x = if x.abs() < 0.5 * 10f64.powi(-(digits as i32)) { 0.0 } else { x };
    format!("{x:.digits$}{prefix}{unit}")
}

/// The SI prefix of an axis in `unit` whose numbers go up to `magnitude`: what they are divided
/// by, and its letter.
pub fn si_prefix(magnitude: f64, unit: &str) -> (f64, &'static str) {
    prefix_for(magnitude, 1.0, unit)
}

/// Numbers as reports set them: a space between a number and its unit (`1.5 kHz`, `1 V/div`,
/// `50 %`; none before a degree sign) and a true minus sign. For the text HUSBB writes; words
/// with digits in them (CH1, DSO2D15, 10x) stay as they are.
pub fn typeset(text: &str) -> String {
    typeset_with(text, ' ')
}

/// [`typeset`] with `gap` between the numbers and their units.
pub fn typeset_with(text: &str, gap: char) -> String {
    let c: Vec<char> = text.chars().collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0;
    while i < c.len() {
        let first = if matches!(c[i], '-' | '+') { i + 1 } else { i };
        let word = i > 0 && (c[i - 1].is_alphanumeric() || matches!(c[i - 1], '_' | '-' | '.' | ','));
        if word || !digit(first) {
            out.push(c[i]);
            i += 1;
            continue;
        }
        if first > i {
            out.push(if c[i] == '-' { '\u{2212}' } else { c[i] });
        }
        let mut end = first;
        while digit(end) || matches!(c.get(end), Some('.' | ',')) && digit(end + 1) {
            out.push(c[end]);
            end += 1;
        }
        let unit: usize = c[end..].iter().take_while(|c| c.is_alphabetic()).count();
        // not a factor (10x), an exponent (1e-5) or a name (1N4148)
        let name = digit(end + unit) || unit == 1 && matches!(c[end], 'x' | 'e' | 'E');
        if unit > 0 && !name || c.get(end) == Some(&'%') {
            out.push(gap);
        }
        i = end;
        // "-3.01 dB", "0.40 div", "0.5 V/V" come with their space
        let word: String = if c.get(end) == Some(&' ') { c[end + 1..].iter().take_while(|c| !c.is_whitespace()).collect() } else { String::new() };
        if word.starts_with("dB") || word == "div" || word.contains('/') && word.starts_with(char::is_alphabetic) {
            out.push(gap);
            i = end + 1;
        }
    }
    out
}

/// Parses a number with an optional SI prefix and unit, e.g. `1.5k`, `250 mV`, `2e-3`, `10µs`,
/// also as [`typeset`] writes it.
pub fn parse_si(text: &str, unit: &str) -> Option<f64> {
    let mut s = text.trim().replace(',', ".").replace('\u{2212}', "-");
    s.retain(|c| !c.is_whitespace());
    if !unit.is_empty() && s.to_lowercase().ends_with(&unit.to_lowercase()) {
        s.truncate(s.len() - unit.len());
    }
    if let Ok(v) = s.parse::<f64>() {
        return v.is_finite().then_some(v);
    }
    let last = s.chars().last()?;
    let exp = match last {
        'p' => -12,
        'n' => -9,
        'u' | 'µ' | 'μ' => -6,
        'm' => -3,
        'k' | 'K' => 3,
        'M' => 6,
        'G' => 9,
        _ => return None,
    };
    let exp = if squared(unit) { 2 * exp } else { exp };
    let mantissa = &s[..s.len() - last.len_utf8()];
    mantissa.parse::<f64>().ok()?;
    // parse "10e-6" rather than multiply, so 10µ is exactly 1e-5
    let v: f64 = format!("{mantissa}e{exp}").parse().ok()?;
    v.is_finite().then_some(v)
}

pub fn si_opt(value: Option<f64>, unit: &str) -> String {
    value.map_or_else(|| "--".to_string(), |v| si(v, unit))
}

/// Next value up (+1) or down (-1) in the 1-2-5 sequence the scope's knobs use.
pub fn step_125(value: f64, direction: i32) -> f64 {
    let ladder = ladder_125();
    let nearest = ladder
        .iter()
        .enumerate()
        .min_by(|a, b| {
            let da = (a.1 / value.max(1e-12)).ln().abs();
            let db = (b.1 / value.max(1e-12)).ln().abs();
            da.total_cmp(&db)
        })
        .map(|(i, _)| i)
        .unwrap_or(0) as i32;
    ladder[(nearest + direction).clamp(0, ladder.len() as i32 - 1) as usize]
}

/// 1-2-5 values from 1 p to 5 G.
pub fn ladder_125() -> Vec<f64> {
    (-12..10).flat_map(|e| [1.0, 2.0, 5.0].map(|m| m * 10f64.powi(e))).collect()
}

/// Smallest 1-2-5 value that is at least `x`.
pub fn ceil_125(x: f64) -> f64 {
    if x.is_nan() || x <= 0.0 || x.is_infinite() {
        return 1.0;
    }
    let base = 10f64.powf(x.log10().floor());
    [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * base).find(|&v| v >= x * 0.999).unwrap_or(10.0 * base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(freq: f64, rate: f64, n: usize, hi: f64, lo: f64, duty: f64) -> Vec<f64> {
        (0..n).map(|i| if (i as f64 / rate * freq).fract() < duty { hi } else { lo }).collect()
    }

    #[test]
    fn square_wave() {
        let m = measure(&square(1000.0, 1e6, 5000, 2.5, -0.5, 0.5), 1e6, 0.01).unwrap();
        assert!((m.freq.unwrap() - 1000.0).abs() < 1.0);
        assert!((m.vpp - 3.0).abs() < 1e-9);
        assert!((m.duty.unwrap() - 50.0).abs() < 0.5);
        assert!((m.vtop - 2.5).abs() < 0.02 && (m.vbase + 0.5).abs() < 0.02, "{m:?}");
        assert!(m.overshoot.unwrap().abs() < 1.0);
        assert!((m.vmid - 1.0).abs() < 0.02);
        assert!((m.cycle_mean.unwrap() - 1.0).abs() < 0.02, "{:?}", m.cycle_mean);
    }

    #[test]
    fn extended_measurements() {
        // 1 kHz, 0..1 V, 25 % duty, 5 ms at 1 MSa/s: 5 periods
        let v = square(1000.0, 1e6, 5000, 1.0, 0.0, 0.25);
        let m = measure(&v, 1e6, 0.01).unwrap();
        assert!((m.area - 5e-3 * 0.25).abs() < 2e-5, "area {}", m.area);
        assert!((m.cycle_area.unwrap() - 1e-3 * 0.25).abs() < 5e-6, "{:?}", m.cycle_area);
        assert_eq!((m.pos_pulses, m.neg_pulses), (4, 4));
        assert!((m.upper() - 0.9).abs() < 0.02 && (m.lower() - 0.1).abs() < 0.02);
        assert!((m.crest().unwrap() - 2.0).abs() < 0.02, "{:?}", m.crest());
        // edges from the first fall (250 µs) to the last fall (4.25 ms)
        assert!((m.burst_width.unwrap() - 4e-3).abs() < 2e-6, "{:?}", m.burst_width);
        let ramp: Vec<f64> = (0..1000).map(|i| (i as f64 * 0.01).sin()).collect();
        let r = measure(&ramp, 1e6, 0.001).unwrap();
        // sin(x) peaks at x = pi/2 (sample 157) and is lowest at 3 pi/2 (sample 471)
        assert!((r.t_max - 157e-6).abs() < 1.5e-6 && (r.t_min - 471e-6).abs() < 1.5e-6, "{} {}", r.t_max, r.t_min);
    }

    #[test]
    fn slew_rate_of_a_ramp() {
        // 0 -> 1 V in 100 µs: 10 kV/s
        let v: Vec<f64> = (0..6000)
            .map(|i| match i % 2000 {
                ph @ 0..=99 => ph as f64 / 100.0,
                100..=999 => 1.0,
                ph @ 1000..=1099 => 1.0 - (ph - 1000) as f64 / 100.0,
                _ => 0.0,
            })
            .collect();
        let m = measure(&v, 1e6, 0.004).unwrap();
        assert!((m.slew_rise().unwrap() - 1e4).abs() < 300.0, "{:?}", m.slew_rise());
        assert!((m.slew_fall().unwrap() + 1e4).abs() < 300.0, "{:?}", m.slew_fall());
    }

    #[test]
    fn duty_cycle() {
        let m = measure(&square(1000.0, 1e6, 5000, 1.0, 0.0, 0.25), 1e6, 0.01).unwrap();
        assert!((m.duty.unwrap() - 25.0).abs() < 0.5, "{:?}", m.duty);
        assert!((m.pos_width.unwrap() - 250e-6).abs() < 2e-6);
        assert!((m.neg_width.unwrap() - 750e-6).abs() < 2e-6);
    }

    #[test]
    fn cycles_show_the_jitter_the_mean_hides() {
        // periods of 1000 and 1200 samples in turn, high for 300 samples each time
        let mut v = vec![0.0; 100];
        for k in 0..8 {
            let period = if k % 2 == 0 { 1000 } else { 1200 };
            v.extend(std::iter::repeat_n(1.0, 300));
            v.extend(std::iter::repeat_n(0.0, period - 300));
        }
        let (m, c) = measure_cycles(&v, 1e6, 0.01).unwrap();
        assert_eq!(c.periods.len(), 7);
        let (lo, hi) = c.periods.iter().fold((f64::MAX, f64::MIN), |(a, b), &p| (a.min(p), b.max(p)));
        assert!((lo - 1000e-6).abs() < 2e-6 && (hi - 1200e-6).abs() < 2e-6, "{lo} {hi}");
        // the record's period is their mean
        let mean = c.periods.iter().sum::<f64>() / c.periods.len() as f64;
        assert!((m.period.unwrap() - mean).abs() < 1e-9);
        assert!(c.highs.iter().all(|w| (w - 300e-6).abs() < 2e-6), "{:?}", c.highs);
        assert_eq!(c.duty.len(), 7);
        assert!(c.duty.iter().all(|d| (d - 30.0).abs() < 0.3 || (d - 25.0).abs() < 0.3), "{:?}", c.duty);
        assert!(c.neg_duty.iter().all(|d| (d - 70.0).abs() < 0.3 || (d - 75.0).abs() < 0.3), "{:?}", c.neg_duty);
        // a flat trace has no cycles
        assert_eq!(measure_cycles(&[0.5; 100], 1e6, 0.01).unwrap().1, Cycles::default());
    }

    #[test]
    fn landmarks_are_where_the_values_are_taken() {
        // 0 -> 1 V ramps of 100 samples every 2000 samples, high for 1000
        let v: Vec<f64> = (0..6000)
            .map(|i| match i % 2000 {
                ph @ 0..=99 => ph as f64 / 100.0,
                100..=999 => 1.0,
                ph @ 1000..=1099 => 1.0 - (ph - 1000) as f64 / 100.0,
                _ => 0.0,
            })
            .collect();
        let (m, l) = landmarks(&v, 1e6, 0.001).unwrap();
        assert_eq!(l.rising.len(), 3, "{:?}", l.rising);
        assert_eq!(l.period_edges(), &l.rising[..]);
        // the 50 % crossing of each ramp, its 10 % and 90 % crossings around it
        assert!((l.rising[1] - 2050.0).abs() < 1.0, "{:?}", l.rising);
        let (a, b) = l.rises[1];
        assert!((a - 2010.0).abs() < 1.0 && (b - 2090.0).abs() < 1.0, "{a} {b}");
        // the mean of the spans is the rise time
        let mean = l.rises.iter().map(|(a, b)| b - a).sum::<f64>() / l.rises.len() as f64;
        assert!((m.rise.unwrap() - mean * 1e-6).abs() < 1e-12);
        assert_eq!(l.falls.len(), 3);
        assert!(l.falls.iter().all(|(a, b)| b > a));
        assert_eq!((l.imax, v[l.imin]), (100, 0.0));
        // the nearest edge within reach
        assert_eq!(nearest_edge(2100.0, &l.rising, 60.0), Some(l.rising[1]));
        assert_eq!(nearest_edge(3000.0, &l.rising, 60.0), None);
    }

    #[test]
    fn rise_time_of_a_ramp() {
        // 0 -> 1 V edges that take 100 samples (10-90 %: 80 samples = 80 µs at 1 MSa/s)
        let v: Vec<f64> = (0..6000)
            .map(|i| {
                let ph = i % 2000;
                match ph {
                    0..=99 => ph as f64 / 100.0,
                    100..=999 => 1.0,
                    1000..=1099 => 1.0 - (ph - 1000) as f64 / 100.0,
                    _ => 0.0,
                }
            })
            .collect();
        let m = measure(&v, 1e6, 0.004).unwrap();
        assert!((m.rise.unwrap() - 80e-6).abs() < 2e-6, "{:?}", m.rise);
        assert!((m.fall.unwrap() - 80e-6).abs() < 2e-6, "{:?}", m.fall);
        assert!((m.freq.unwrap() - 500.0).abs() < 1.0);
    }

    #[test]
    fn sine_levels_and_ac() {
        let v: Vec<f64> = (0..10000).map(|i| 1.0 + 2.0 * (i as f64 * 0.01).sin()).collect();
        let m = measure(&v, 1e6, 0.001).unwrap();
        assert!((m.vac - 2.0 / 2f64.sqrt()).abs() < 0.02, "{}", m.vac);
        assert!((m.vavg - 1.0).abs() < 0.05);
        assert_eq!(m.overshoot, None);
    }

    #[test]
    fn noise_has_no_frequency() {
        let noise: Vec<f64> = (0..4000).map(|i| [0.0, 0.02, -0.02, 0.0][i % 4]).collect();
        assert_eq!(measure(&noise, 1e6, 0.02).unwrap().freq, None);
    }

    #[test]
    fn delay_and_phase() {
        let rate = 1e6;
        let f = 1000.0;
        // B lags A by 100 µs = 36 degrees
        let a: Vec<f64> = (0..4000).map(|i| (std::f64::consts::TAU * f * i as f64 / rate).sin()).collect();
        let b: Vec<f64> = (0..4000).map(|i| (std::f64::consts::TAU * f * (i as f64 / rate - 100e-6)).sin()).collect();
        let p = pair(&a, &b, rate, 0.01, 0.01);
        assert!((p.delay.unwrap() - 100e-6).abs() < 2e-6, "{:?}", p.delay);
        assert!((p.phase.unwrap() - 36.0).abs() < 1.0, "{:?}", p.phase);
    }

    #[test]
    fn si_format() {
        assert_eq!(si(0.2, "V"), "200mV");
        assert_eq!(si(2.0, "V"), "2V");
        assert_eq!(si(2e-5, "s"), "20µs");
        assert_eq!(si(12.5e6, "Sa/s"), "12.5MSa/s");
        assert_eq!(si(0.0, "V"), "0V");
        assert_eq!(si(-0.0125, "V"), "-12.5mV");
        assert_eq!(si_opt(None, "Hz"), "--");
        assert_eq!(si_sig(999.62, "Hz", 4, false), "999.6Hz");
        assert_eq!(si_sig(1000.4, "Hz", 4, false), "1.000kHz");
        assert_eq!(si_sig(-2.4e-16, "V", 4, false), "0V");
        assert_eq!(si_sig(-2.4e-12, "V", 4, false), "-0.002nV");
        assert_eq!(si_step(999.5, 0.5, 1000.0, "Hz"), "0.9995kHz");
        assert_eq!(si_step(999.5, 0.5, 999.9, "Hz"), "999.5Hz");
        assert_eq!(si_step(1200.0, 200.0, 1200.0, "Hz"), "1.2kHz");
    }

    #[test]
    fn axis_labels_carry_no_needless_digit() {
        for (step, digits) in [(1.0, 0), (2.0, 0), (5.0, 0), (10.0, 0), (125.0, 0), (0.5, 1), (0.2, 1), (0.1, 1), (0.25, 2), (0.05, 2), (0.01, 2), (2.5, 1), (12.5, 1)] {
            assert_eq!(step_digits(step), digits, "{step}");
            // the same however the step was worked out
            assert_eq!(step_digits(step * (1.0 + 1e-13)), digits, "{step} and a little");
            assert_eq!(step_digits(step * (1.0 - 1e-13)), digits, "{step} less a little");
        }
        assert_eq!(step_digits(0.0), 0);
        assert_eq!(step_digits(f64::NAN), 0);
        assert_eq!(si_step(12e3, 1e3, 12e3, "Hz"), "12kHz");
        assert_eq!(si_step(-1e-3, 100e-6, 1e-3, "s"), "-1.0ms");
        assert_eq!(si_step(300e-6, 100e-6, 500e-6, "s"), "300µs");
        assert_eq!(si_step(0.75, 0.25, 1.5, "V"), "0.75V");
    }

    #[test]
    fn numbers_set_for_reports() {
        for (raw, set) in [
            ("1.000kHz", "1.000 kHz"),
            ("-880.8µs", "\u{2212}880.8 µs"),
            ("1V/div  DC  10x", "1 V/div  DC  10x"),
            ("200µs/div  1.25MSa/s  3.9Kpt", "200 µs/div  1.25 MSa/s  3.9 Kpt"),
            ("CH2 ↑ 1.6V  Auto", "CH2 ↑ 1.6 V  Auto"),
            ("50.00%", "50.00 %"),
            ("-36.84°", "\u{2212}36.84°"),
            ("1.47 dBV", "1.47 dBV"),
            ("-14.02 dBV", "\u{2212}14.02 dBV"),
            ("+0.40 div", "+0.40 div"),
            ("12.0dB at 1.5kHz", "12.0 dB at 1.5 kHz"),
            ("BX-AX = 118.4µs", "BX-AX = 118.4 µs"),
            ("1/|dX| = 8.446kHz", "1/|dX| = 8.446 kHz"),
            ("2,5kΩ", "2,5 kΩ"),
            // words, dates, factors and exponents
            ("DSO2D15  ·  2026-12-21 20:38", "DSO2D15  ·  2026-12-21 20:38"),
            ("1N4148", "1N4148"),
            ("1e-5", "1e-5"),
            ("0", "0"),
            ("--", "--"),
            ("", ""),
        ] {
            assert_eq!(typeset(raw), set);
            // and once set, it stays
            assert_eq!(typeset(set), set);
        }
        // the gap of the figures goes between a number and its unit, not between words
        for (raw, set) in
            [("1.5kHz", "1.5|kHz"), ("-3.01 dB", "\u{2212}3.01|dB"), ("12.0 dB at 1.5kHz", "12.0|dB at 1.5|kHz"), ("0.5 V/V", "0.5|V/V"), ("16 points", "16 points")]
        {
            assert_eq!(typeset_with(raw, '|'), set);
        }
    }

    #[test]
    fn a_prefix_is_squared_with_its_unit() {
        // 1 mV² is (1 mV)²: 1e-6 V²
        for (v, text) in [
            (4.0, "4V²"),
            (0.25, "0.25V²"),
            (0.0123, "0.0123V²"),
            (0.004, "4000mV²"),
            (1e-4, "100mV²"),
            (-1e-4, "-100mV²"),
            (2.5e-8, "0.025mV²"),
            (3e-9, "3000µV²"),
            (2500.0, "2500V²"),
            (4e4, "0.04kV²"),
        ] {
            assert_eq!(si(v, "V²"), text);
            // and it reads back
            let back = parse_si(text, "V²").unwrap();
            assert!((back / v - 1.0).abs() < 1e-9, "{text}: {back}");
        }
        assert_eq!(si(1e-4, "V²/s"), "100mV²/s");
        assert_eq!(si_step(2e-4, 1e-4, 3e-4, "V²"), "200mV²");
        // only the first symbol takes the prefix
        assert_eq!(si(1e-4, "V/s²"), "100µV/s²");
    }

    #[test]
    fn parsing() {
        assert_eq!(parse_si("1.5k", "Hz"), Some(1500.0));
        assert_eq!(parse_si("250 mV", "V"), Some(0.25));
        assert_eq!(parse_si("10µs", "s"), Some(1e-5));
        assert_eq!(parse_si("2e-3", ""), Some(2e-3));
        assert_eq!(parse_si("3M", "Hz"), Some(3e6));
        assert_eq!(parse_si("abc", "V"), None);
        // as reports set it
        assert_eq!(parse_si("\u{2212}1.5 mV", "V"), Some(-1.5e-3));
        assert_eq!(parse_si("-36.84\u{a0}°", "°"), Some(-36.84));
    }

    #[test]
    fn steps() {
        assert_eq!(step_125(2.0, 1), 5.0);
        assert_eq!(step_125(2.0, -1), 1.0);
        assert!((step_125(200e-6, -1) - 100e-6).abs() < 1e-15);
        assert!((step_125(199.9e-6, 1) - 500e-6).abs() < 1e-15);
        assert_eq!(ceil_125(0.3), 0.5);
        assert_eq!(ceil_125(2.0), 2.0);
        assert_eq!(ceil_125(62_500.0), 100_000.0);
        assert!((ceil_125(1.9e-7) - 2e-7).abs() < 1e-20);
    }
}
