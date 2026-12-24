//! Charts for the graph workspace: the data model, axis ticks, statistics over a region, and
//! CSV export.
//!
//! The window draws the model with `ui::plot`, an exported graph is drawn by
//! [`crate::graph_page`]: both with the same ticks and labels, so a saved graph matches what is
//! on screen.

use std::io::{self, Write as _};
use std::path::Path;

use crate::card::Card;
use crate::measure::{si_prefix, si_sig, si_step, step_digits};

// --- data model ------------------------------------------------------------------------------

/// An sRGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// Approximate luminance, 0..1.
    fn luma(self) -> f64 {
        (0.2126 * self.0 as f64 + 0.7152 * self.1 as f64 + 0.0722 * self.2 as f64) / 255.0
    }

    /// The same hue, dark enough to read on white paper (CH1 yellow becomes olive); the colours the
    /// light themes have for traces stay as they are.
    pub fn on_light(self) -> Rgb {
        const MOST: f64 = 0.56;
        let l = self.luma();
        if l <= MOST {
            return self;
        }
        let k = MOST / l;
        Rgb((self.0 as f64 * k) as u8, (self.1 as f64 * k) as u8, (self.2 as f64 * k) as u8)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Line,
    /// Held until the next point (sample-and-hold view).
    Step,
    Points,
    /// Histogram bins, centred on x.
    Bars,
}

#[derive(Debug, Clone)]
pub struct Series {
    pub name: String,
    /// Unit of the y values.
    pub unit: String,
    pub color: Rgb,
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    pub style: Style,
    /// Drawn dashed (stored snapshots and imported data).
    pub dashed: bool,
    /// x never decreases (waveforms, spectra, trends); false for XY plots.
    pub sorted: bool,
}

impl Series {
    pub fn new(name: impl Into<String>, unit: impl Into<String>, color: Rgb, xs: Vec<f64>, ys: Vec<f64>) -> Self {
        let sorted = xs.windows(2).all(|w| w[1] >= w[0] || w[1].is_nan() || w[0].is_nan());
        Self { name: name.into(), unit: unit.into(), color, xs, ys, style: Style::Line, dashed: false, sorted }
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn dashed(mut self, dashed: bool) -> Self {
        self.dashed = dashed;
        self
    }

    pub fn len(&self) -> usize {
        self.xs.len().min(self.ys.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Indices of the points with x in `[x0, x1]`, plus one on either side so that lines reach
    /// the edges. All points for unsorted series.
    pub fn span(&self, x0: f64, x1: f64) -> std::ops::Range<usize> {
        let n = self.len();
        if !self.sorted {
            return 0..n;
        }
        let xs = &self.xs[..n];
        let a = xs.partition_point(|&x| x < x0).saturating_sub(1);
        let b = (xs.partition_point(|&x| x <= x1) + 1).min(n);
        a..b.max(a)
    }

    /// Width of one histogram bin (spacing of the first two points).
    pub fn bin_width(&self) -> f64 {
        if self.len() >= 2 { (self.xs[1] - self.xs[0]).abs() } else { 0.0 }
    }

    /// Value at `x`: interpolated on lines, held on steps, the bin's count on bars. None outside
    /// the data and for unsorted series.
    pub fn value_at(&self, x: f64) -> Option<f64> {
        let n = self.len();
        if n == 0 || !self.sorted || !x.is_finite() {
            return None;
        }
        let xs = &self.xs[..n];
        if self.style == Style::Bars {
            let half = self.bin_width() / 2.0;
            let i = xs.partition_point(|&v| v < x - half);
            return (i < n && (xs[i] - x).abs() <= half + 1e-12 * half.abs()).then(|| self.ys[i]);
        }
        if x < xs[0] || x > xs[n - 1] {
            return None;
        }
        let i = xs.partition_point(|&v| v <= x);
        if i == 0 {
            return Some(self.ys[0]);
        }
        if i >= n {
            return Some(self.ys[n - 1]);
        }
        let (x0, x1, y0, y1) = (xs[i - 1], xs[i], self.ys[i - 1], self.ys[i]);
        if self.style == Style::Step || x1 <= x0 { Some(y0) } else { Some(y0 + (y1 - y0) * (x - x0) / (x1 - x0)) }
    }

    /// Index of the point closest to `(x, y)`, distances scaled by `sx` and `sy` (pixels per
    /// data unit), with its distance in pixels.
    pub fn nearest(&self, x: f64, y: f64, sx: f64, sy: f64) -> Option<(usize, f64)> {
        let mut best: Option<(usize, f64)> = None;
        for i in 0..self.len() {
            let (px, py) = (self.xs[i], self.ys[i]);
            if !px.is_finite() || !py.is_finite() {
                continue;
            }
            let d = ((px - x) * sx).hypot((py - y) * sy);
            if best.is_none_or(|(_, b)| d < b) {
                best = Some((i, d));
            }
        }
        best
    }
}

#[derive(Debug, Clone, Default)]
pub struct Axis {
    pub label: String,
    pub unit: String,
    pub log: bool,
    pub min: f64,
    pub max: f64,
    /// Counts: no ticks between the whole numbers.
    pub whole: bool,
}

impl Axis {
    pub fn new(label: impl Into<String>, unit: impl Into<String>) -> Self {
        Self { label: label.into(), unit: unit.into(), log: false, min: 0.0, max: 1.0, whole: false }
    }

    pub fn log(mut self, log: bool) -> Self {
        self.log = log;
        self
    }

    pub fn range(&self) -> (f64, f64) {
        (self.min, self.max)
    }

    pub fn set(&mut self, r: (f64, f64)) {
        self.min = r.0;
        self.max = r.1;
    }

    fn logs(&self) -> bool {
        self.log && self.min > 0.0 && self.max > 0.0
    }

    /// Position of `v` along the axis: 0 at `min`, 1 at `max`.
    pub fn frac(&self, v: f64) -> f64 {
        if self.logs() { (v.max(f64::MIN_POSITIVE).log10() - self.min.log10()) / (self.max.log10() - self.min.log10()) } else { (v - self.min) / (self.max - self.min) }
    }

    /// The value at position `f` (inverse of [`Axis::frac`]).
    pub fn value(&self, f: f64) -> f64 {
        if self.logs() { 10f64.powf(self.min.log10() + f * (self.max.log10() - self.min.log10())) } else { self.min + f * (self.max - self.min) }
    }

    /// Title under or beside the axis; units that the tick labels do not carry go here.
    pub fn title(&self) -> String {
        if self.unit.is_empty() || uses_si(&self.unit) { self.label.clone() } else { format!("{} ({})", self.label, self.unit) }
    }
}

/// A vertical line: a marker, a mean, a threshold.
#[derive(Debug, Clone)]
pub struct VLine {
    pub x: f64,
    pub label: String,
    pub color: Rgb,
    pub dashed: bool,
}

/// An arrow with two heads between two heights at `x`, its length beside it (a phase margin).
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub x: f64,
    pub from: f64,
    pub to: f64,
    pub label: String,
    pub color: Rgb,
}

/// Where the labels of vertical lines go: the left edge and the row of each. A label stands beside
/// its line, right of it or left, in the first row where it lies on no other label; those that find
/// room across no other line go first, the rest take what is left. `lines`: the place of each line
/// and the width of its label (0 without one); `gap`: between the two.
pub fn line_labels(lines: &[(f64, f64)], (left, right): (f64, f64), gap: f64) -> Vec<(f64, usize)> {
    let mut spots: Vec<Option<(f64, usize)>> = vec![None; lines.len()];
    for only_clear in [true, false] {
        for (i, &(x, w)) in lines.iter().enumerate() {
            if spots[i].is_some() {
                continue;
            }
            let clear = |a: f64| lines.iter().enumerate().all(|(j, l)| j == i || l.0 < a - 1.0 || l.0 > a + w + 1.0);
            let free = |a: f64, row: usize| {
                let on_label =
                    |(j, s): (usize, &Option<(f64, usize)>)| s.is_some_and(|(b, r)| r == row && lines[j].1 > 0.0 && b < a + w + gap && a < b + lines[j].1 + gap);
                a >= left && a + w <= right && !spots.iter().enumerate().any(on_label)
            };
            let sides = [x + gap, x - gap - w];
            spots[i] = (0..6).flat_map(|row| sides.map(|a| (a, row))).find(|&(a, row)| (!only_clear || clear(a)) && free(a, row));
        }
    }
    spots.into_iter().zip(lines).map(|(s, l)| s.unwrap_or((l.0 + gap, 0))).collect()
}

/// A text note pinned to a point of the graph.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub x: f64,
    pub y: f64,
    pub text: String,
}

/// Values in columns under a graph: at its markers, and of the region between them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    /// What the values are taken over.
    pub header: String,
    /// How to get more of them, for the screen only.
    pub hint: String,
    /// Column titles; the first column has the names. Without any, the header stands alone.
    pub cols: Vec<String>,
    /// Rows, each with the colour of its trace. `--` stands for no value.
    pub rows: Vec<(Rgb, Vec<String>)>,
}

impl Table {
    /// Without the columns that have no value in any row.
    pub fn filled(self) -> Table {
        let used: Vec<bool> =
            (0..self.cols.len()).map(|k| k == 0 || self.rows.is_empty() || self.rows.iter().any(|(_, row)| row.get(k).is_some_and(|s| s != "--"))).collect();
        let keep = |cells: Vec<String>| cells.into_iter().zip(&used).filter(|(_, u)| **u).map(|(c, _)| c).collect();
        Table { cols: keep(self.cols), rows: self.rows.into_iter().map(|(c, row)| (c, keep(row))).collect(), ..self }
    }

    /// The table for a file: [`Table::filled`], and without the hint.
    pub fn for_file(self) -> Table {
        Table { hint: String::new(), ..self }.filled()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Chart {
    pub title: String,
    pub subtitle: String,
    pub x: Axis,
    pub y: Axis,
    pub series: Vec<Series>,
    pub vlines: Vec<VLine>,
    pub spans: Vec<Span>,
    /// Shaded x region (between the markers).
    pub band: Option<(f64, f64)>,
    pub notes: Vec<Note>,
    pub legend: bool,
    pub grid: bool,
    /// Statistics under an exported graph.
    pub table: Option<Table>,
    /// The y range includes zero and bars stand on it (histograms).
    pub zero_y: bool,
    /// The automatic y range shows at most this much below the top (spectra in dB).
    pub y_span_max: Option<f64>,
    /// Shown instead of the graph when there is nothing to draw.
    pub empty: String,
    /// The x range always shown while following the data (a sweep's range, which the data
    /// then fills from one side), and the y range used before there is any data.
    pub x_home: Option<(f64, f64)>,
    pub y_home: Option<(f64, f64)>,
}

impl Chart {
    /// Range covering all x values (with a margin for XY plots).
    pub fn auto_x(&self) -> Option<(f64, f64)> {
        let r = self.series.iter().filter_map(|s| x_extent(s, self.x.log)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
        let unsorted = self.series.iter().any(|s| !s.sorted);
        let bars = self.series.iter().filter(|s| s.style == Style::Bars).map(|s| s.bin_width()).fold(0.0, f64::max);
        let r = (r.0 - bars / 2.0, r.1 + bars / 2.0);
        let margin = if unsorted {
            0.05
        } else if bars > 0.0 {
            0.015
        } else {
            0.0
        };
        Some(pad(r, margin, self.x.log))
    }

    /// Range covering the y values of the points with x in `x`, with a margin.
    pub fn auto_y(&self, x: (f64, f64)) -> Option<(f64, f64)> {
        let mut r = y_extent(&self.series, x, self.y.log)?;
        for s in self.spans.iter().filter(|s| s.x >= x.0 && s.x <= x.1) {
            r = (r.0.min(s.from).min(s.to), r.1.max(s.from).max(s.to));
        }
        if self.zero_y && !self.y.log {
            r = (r.0.min(0.0), r.1.max(0.0));
            let span = r.1 - r.0;
            return Some((r.0, r.1 + 0.08 * if span > 0.0 { span } else { 1.0 }));
        }
        if let Some(max_span) = self.y_span_max {
            r.0 = r.0.max(r.1 - max_span);
        }
        Some(pad(r, 0.06, self.y.log))
    }

    /// How much of the traces is in the box `x` by `y`, each from the lower value to the upper one:
    /// the places, of 24 along `x`, where a trace is in it or has just passed through it.
    pub fn hits(&self, x: (f64, f64), y: (f64, f64)) -> usize {
        const N: usize = 24;
        let log = self.x.log && x.0 > 0.0;
        let at = |i: usize| {
            let f = i as f64 / N as f64;
            if log { x.0 * (x.1 / x.0).powf(f) } else { x.0 + (x.1 - x.0) * f }
        };
        let of = |s: &Series| {
            if !s.sorted {
                let inside = s.xs.iter().zip(&s.ys).filter(|(a, b)| (x.0..=x.1).contains(a) && (y.0..=y.1).contains(b)).count();
                return (4 * N * inside).div_ceil(s.len().max(1));
            }
            let mut last = None;
            (0..=N)
                .filter(|&i| {
                    let v = s.value_at(at(i)).filter(|v| v.is_finite());
                    let side = v.map(|v| i32::from(v > y.1) - i32::from(v < y.0));
                    let hit = side == Some(0) || matches!((last, side), (Some(a), Some(b)) if a != b);
                    last = side.or(last);
                    hit
                })
                .count()
        };
        self.series.iter().map(of).sum()
    }

    /// True when some series has points to draw.
    pub fn has_data(&self) -> bool {
        self.series.iter().any(|s| !s.is_empty())
    }
}

/// min and max of the finite values (positive only on a log axis).
fn extent(values: impl Iterator<Item = f64>, log: bool) -> Option<(f64, f64)> {
    let (lo, hi) = values.filter(|v| v.is_finite() && (!log || *v > 0.0)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    (lo <= hi).then_some((lo, hi))
}

/// x range of a series; a sorted one is bounded by its first and last values.
fn x_extent(s: &Series, log: bool) -> Option<(f64, f64)> {
    let xs = &s.xs[..s.len()];
    let usable = |v: &&f64| v.is_finite() && (!log || **v > 0.0);
    if s.sorted
        && let (Some(&a), Some(&b)) = (xs.iter().find(usable), xs.iter().rfind(usable))
        && a <= b
    {
        return Some((a, b));
    }
    extent(xs.iter().copied(), log)
}

/// y range of the points with x in `x`.
pub fn y_extent(series: &[Series], x: (f64, f64), log: bool) -> Option<(f64, f64)> {
    let (x0, x1) = (x.0.min(x.1), x.0.max(x.1));
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for s in series {
        for i in s.span(x0, x1) {
            let (px, y) = (s.xs[i], s.ys[i]);
            if px >= x0 && px <= x1 && y.is_finite() && (!log || y > 0.0) {
                lo = if y < lo { y } else { lo };
                hi = if y > hi { y } else { hi };
            }
        }
    }
    (lo <= hi).then_some((lo, hi))
}

/// Widens `r` by `frac` of its span on both ends (in decades on a log axis); an empty span
/// becomes a small range around the value.
pub fn pad(r: (f64, f64), frac: f64, log: bool) -> (f64, f64) {
    if log && r.0 > 0.0 && r.1 > 0.0 {
        let (a, b) = (r.0.log10(), r.1.log10());
        let span = if b > a { b - a } else { 1.0 };
        let m = if b > a { frac * span } else { 0.5 };
        return (10f64.powf(a - m), 10f64.powf(b + m));
    }
    let span = r.1 - r.0;
    if span > 0.0 {
        (r.0 - frac * span, r.1 + frac * span)
    } else {
        let m = if r.0 != 0.0 { r.0.abs() * 0.1 } else { 1.0 };
        (r.0 - m, r.1 + m)
    }
}

// --- ticks and labels ------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct Ticks {
    pub major: Vec<f64>,
    pub minor: Vec<f64>,
    /// Spacing of the major ticks (linear axes), sets the digits of the labels.
    pub step: f64,
    /// Largest magnitude on the axis, sets the SI prefix.
    pub magnitude: f64,
}

/// A 1-2-5 step giving about `target` intervals over `span`, and how many minor intervals
/// divide it.
pub fn nice_step(span: f64, target: f64) -> (f64, u32) {
    let raw = span / target.max(1.0);
    let mag = 10f64.powf(raw.log10().floor());
    let n = raw / mag;
    let (m, sub) = if n < 1.5 {
        (1.0, 5)
    } else if n < 3.0 {
        (2.0, 4)
    } else if n < 7.0 {
        (5.0, 5)
    } else {
        (10.0, 5)
    };
    (m * mag, sub)
}

/// The step of an angle in degrees: one that meets 90° and 180°, as a phase is read (15,
/// 30, 45, 90), or the usual one below them.
fn angle_step(span: f64, target: f64) -> (f64, u32) {
    let raw = span / target.max(1.0);
    if raw < 8.0 {
        return nice_step(span, target);
    }
    // the nearest by ratio
    let off = |step: f64| (step / raw).ln().abs();
    [(10.0, 5), (15.0, 3), (30.0, 3), (45.0, 3), (90.0, 3), (180.0, 4), (360.0, 4)]
        .into_iter()
        .min_by(|a, b| off(a.0).total_cmp(&off(b.0)))
        .filter(|_| raw < 500.0)
        .unwrap_or_else(|| {
            let (turns, sub) = nice_step(span / 360.0, target);
            (360.0 * turns.max(1.0), sub)
        })
}

pub fn ticks(axis: &Axis, target: f64) -> Ticks {
    let (lo, hi) = (axis.min.min(axis.max), axis.min.max(axis.max));
    if !lo.is_finite() || !hi.is_finite() || hi <= lo {
        return Ticks::default();
    }
    if axis.logs() {
        return log_ticks(lo, hi);
    }
    linear_ticks(
        lo,
        hi,
        match nice_step(hi - lo, target) {
            _ if axis.unit == "°" => angle_step(hi - lo, target),
            (step, _) if axis.whole && step < 1.0 => (1.0, 1),
            step => step,
        },
    )
}

/// The ticks of a linear axis at every multiple of `step`.
pub fn ticks_every(axis: &Axis, step: f64) -> Ticks {
    linear_ticks(axis.min.min(axis.max), axis.min.max(axis.max), (step, 1))
}

/// Steps that read well on an axis, how well next to the usual ones (1), and whether [`ticks`]
/// takes them: by their first digits, and in degrees.
const STEPS: [(f64, f64, bool); 9] = [
    (1.0, 1.0, true),
    (1.5, 0.9, false),
    (2.0, 1.0, true),
    (2.5, 0.97, false),
    (3.0, 0.9, false),
    (4.0, 0.93, false),
    (5.0, 1.0, true),
    (6.0, 0.85, false),
    (8.0, 0.8, false),
];
const ANGLES: [(f64, f64, bool); 9] = [
    (10.0, 0.95, true),
    (15.0, 1.0, true),
    (20.0, 0.85, false),
    (30.0, 1.0, true),
    (45.0, 1.0, true),
    (60.0, 0.85, false),
    (90.0, 1.0, true),
    (180.0, 1.0, true),
    (360.0, 1.0, true),
];

/// The round steps from `least` to `most` of an axis in `unit`: each with how well its labels read
/// (1 at best) and whether [`ticks`] takes it.
fn steps_between(least: f64, most: f64, unit: &str) -> impl Iterator<Item = (f64, f64, bool)> {
    let degrees = unit == "°";
    let sound = least > 0.0 && most.is_finite();
    let decades = if sound { (least.log10().floor() as i32 - 1)..=(most.log10().ceil() as i32) } else { 0..=0 };
    let plain = decades.flat_map(|e| STEPS.into_iter().map(move |(m, reads, usual)| (m * 10f64.powi(e), reads, usual))).filter(move |s| !degrees || s.0 < 8.0);
    plain.chain(ANGLES.into_iter().filter(move |_| degrees)).filter(move |s| sound && s.0 >= least && s.0 <= most)
}

/// The steps [`ticks`] takes that cut `span` of an axis in `unit` into `count` (from, to)
/// intervals; with `rare` the other round ones too, each with how well its labels read.
pub fn round_steps(span: f64, unit: &str, count: (f64, f64), rare: bool) -> impl Iterator<Item = (f64, f64)> {
    steps_between(span / count.1, span / count.0, unit).filter(move |s| rare || s.2).map(|s| (s.0, s.1))
}

/// `step` without its rounding errors when it is a round one for an axis in `unit`, and how well
/// its labels read (1 at best).
pub fn round_step(step: f64, unit: &str) -> Option<(f64, f64)> {
    steps_between(step * (1.0 - 1e-6), step * (1.0 + 1e-6), unit).next().map(|s| (s.0, s.1))
}

/// The ticks every `step`, with `sub` minor intervals between them.
fn linear_ticks(lo: f64, hi: f64, (step, sub): (f64, u32)) -> Ticks {
    let magnitude = lo.abs().max(hi.abs());
    let first = (lo / step).ceil() as i64;
    let last = (hi / step).floor() as i64;
    if last.saturating_sub(first) > 2000 {
        return Ticks::default();
    }
    let snap = |v: f64| if v.abs() < step * 1e-9 { 0.0 } else { v };
    let major: Vec<f64> = (first..=last).map(|k| snap(k as f64 * step)).collect();
    let ms = step / sub as f64;
    let mf = (lo / ms).ceil() as i64;
    let ml = (hi / ms).floor() as i64;
    let minor = (mf..=ml).filter(|k| k.rem_euclid(sub as i64) != 0).map(|k| k as f64 * ms).collect();
    // a narrow range far from zero reads better with a smaller prefix: 999.3Hz, not 0.9993kHz
    let widest = major.iter().copied().fold(0.0f64, |m, v| if v.abs() > m.abs() { v } else { m });
    let alt = (step * 999.0).min(magnitude);
    let len = |mag: f64| si_step(widest, step, mag, "").chars().count();
    let magnitude = if len(alt) < len(magnitude) { alt } else { magnitude };
    Ticks { major, minor, step, magnitude }
}

fn log_ticks(lo: f64, hi: f64) -> Ticks {
    let d0 = lo.log10().floor() as i32;
    let d1 = hi.log10().ceil() as i32;
    let decades = d1 - d0;
    let mut major = Vec::new();
    let mut minor = Vec::new();
    let every = (decades / 8).max(1);
    for d in d0..=d1 {
        let base = 10f64.powi(d);
        for m in 1..=9 {
            let v = base * m as f64;
            if v < lo * (1.0 - 1e-9) || v > hi * (1.0 + 1e-9) {
                continue;
            }
            let is_major = if decades <= 1 { matches!(m, 1 | 2 | 5) } else { m == 1 && (d - d0) % every == 0 };
            if is_major {
                major.push(v);
            } else if decades <= 6 {
                minor.push(v);
            }
        }
    }
    Ticks { major, minor, step: 0.0, magnitude: hi }
}

/// Units that take an SI prefix (V, s, Hz, V/s, V/√Hz). dB, %, °, their rates, ratios (V/V) and
/// counts are plain numbers with the unit in the axis title.
pub fn uses_si(unit: &str) -> bool {
    let (top, bottom) = unit.split_once('/').unwrap_or((unit, ""));
    !(top.is_empty() || top.starts_with("dB") || matches!(top, "%" | "°" | "#") || top == bottom)
}

/// A label of a log axis whose unit takes no prefix (a ratio, per cent): plain numbers where all
/// of them stay short (0.01, 1, 2000), else powers of ten (1e-9).
fn decade_label(v: f64, t: &Ticks) -> String {
    if t.major.iter().all(|&v| (-4..=4).contains(&decade(v))) {
        return decimal(v);
    }
    let e = decade(v);
    format!("{:.0}e{e}", v / 10f64.powi(e))
}

fn decade(v: f64) -> i32 {
    (v.log10() + 1e-9).floor() as i32
}

/// A label of a log axis (one digit and its zeros) written out: 0.001, 20, 1000.
pub fn decimal(v: f64) -> String {
    format!("{v:.*}", (-decade(v)).max(0) as usize)
}

pub fn tick_label(v: f64, t: &Ticks, axis: &Axis) -> String {
    let unit = axis.unit.as_str();
    if axis.logs() {
        return if uses_si(unit) { si_sig(v, unit, 3, true) } else { decade_label(v, t) };
    }
    if !uses_si(unit) || (unit == "s" && t.magnitude >= 1000.0) {
        let d = step_digits(t.step);
        let v = if v.abs() < 0.5 * 10f64.powi(-(d as i32)) { 0.0 } else { v };
        return if unit == "s" { format!("{v:.d$}s") } else { format!("{v:.d$}") };
    }
    si_step(v, t.step, t.magnitude, unit)
}

// --- axis labels as reports have them ------------------------------------------------------------

/// The ticks of a plot axis: the labelled ones and the minor ones between them (the 2 to 9 of
/// each decade on a log axis). A log axis narrower than a 1-2-5 step has linear ticks.
pub struct AxisTicks {
    pub major: Vec<(f64, String)>,
    pub minor: Vec<f64>,
    /// The labels are numbers alone, not each with its unit.
    pub plain: bool,
    /// What the title has to say of the unit: all of it, with the prefix of the numbers ("ms"),
    /// or nothing where every label carries it.
    pub unit: String,
    /// What the labels are divided by, for the prefix they share; none where each has its own.
    pub scale: Option<f64>,
}

/// About `target` ticks of an axis; `bare`, as plain numbers under a title with the unit.
pub fn axis_ticks(axis: &Axis, target: f64, bare: bool) -> AxisTicks {
    let t = ticks(axis, target);
    // less than two decades have the numbers of a linear axis
    let mut ticks = if axis.log && t.major.len() < 2 {
        let axis = Axis { log: false, ..axis.clone() };
        label_ticks(Ticks { minor: Vec::new(), ..self::ticks(&axis, target.min(5.0)) }, &axis, bare)
    } else {
        label_ticks(t, axis, bare)
    };
    if !axis.log {
        ticks.minor.clear();
    }
    ticks
}

/// The ticks `t` of `axis` with their labels.
pub fn label_ticks(t: Ticks, axis: &Axis, bare: bool) -> AxisTicks {
    let unit = axis.unit.as_str();
    let with_prefix = uses_si(unit);
    // what the numbers are divided by and the letter for it, or none where one does not suit all
    // the decades of a log axis: then each has its own ("10k")
    let common = if !bare || !with_prefix || unit == "s" && t.magnitude >= 1000.0 {
        // seconds stay seconds: no kiloseconds
        Some((1.0, ""))
    } else if axis.log {
        let (first, last) = (t.major.first().copied().unwrap_or(1.0), t.major.last().copied().unwrap_or(1.0));
        // a frequency reads 1, 10, 100 "kHz" or 100, 1k, 10k "Hz"; the others 1 to 1000 "nV", or
        // 0.001 to 10 "V"
        let (least, most) = if unit == "Hz" { (0.9, 999.0) } else { (0.0009, 1001.0) };
        (0..3).map(|n| si_prefix(first * 1000f64.powi(n), unit)).find(|p| first / p.0 > least && last / p.0 < most)
    } else {
        Some(si_prefix(t.magnitude.max(t.step), unit))
    };
    let label = |v: f64| {
        if v == 0.0 {
            // a plain 0, not "0kHz"
            "0".to_string()
        } else if !bare || !with_prefix {
            tick_label(v, &t, axis)
        } else {
            match common {
                Some((scale, _)) if axis.log => decimal(v / scale),
                Some((scale, _)) => format!("{:.*}", step_digits(t.step / scale), v / scale),
                None => si_sig(v, "", 3, true),
            }
        }
    };
    let prefix = common.map_or("", |c| c.1);
    let major = t.major.iter().map(|&v| (v, label(v))).collect();
    let plain = bare || !with_prefix;
    let scale = match (plain, axis.log) {
        (true, _) => common.map(|c| c.0),
        (false, true) => None,
        (false, false) if unit == "s" && t.magnitude >= 1000.0 => Some(1.0),
        (false, false) => Some(si_prefix(t.magnitude.max(t.step), unit).0),
    };
    AxisTicks { major, minor: t.minor, plain, unit: if plain { format!("{prefix}{unit}") } else { String::new() }, scale }
}

/// "Time (ms)": the unit once, unless the title was typed with one.
pub fn axis_title(label: &str, unit: &str) -> String {
    let label = label.trim();
    if label.is_empty() || unit.is_empty() || names_unit(label) { label.to_string() } else { format!("{label} ({unit})") }
}

/// A title that ends in a unit of its own, in brackets after a space ("Time (s)", "Output [V]");
/// not "V(out)", which is a name.
pub fn names_unit(title: &str) -> bool {
    let t = title.trim_end();
    [(')', '('), (']', '[')].iter().any(|(close, open)| t.strip_suffix(*close).and_then(|t| t.rfind(*open)).is_some_and(|i| t[..i].ends_with(char::is_whitespace)))
}

/// A value for readouts, `sig` significant digits.
pub fn fmt_value(v: f64, unit: &str, sig: usize) -> String {
    if !v.is_finite() {
        return "--".into();
    }
    match unit {
        u if u.starts_with("dB") => format!("{v:.2}{u}"),
        "%" => format!("{v:.2}%"),
        "°" => format!("{v:.2}°"),
        "" => {
            if v.fract() == 0.0 && v.abs() < 1e9 {
                format!("{v:.0}")
            } else {
                si_sig(v, "", sig, false)
            }
        }
        u if !uses_si(u) => format!("{} {u}", plain(v, sig)),
        u => si_sig(v, u, sig, false),
    }
}

/// `v` to `sig` digits without a prefix: a ratio of 0.01234, a count of 128.
pub fn plain(v: f64, sig: usize) -> String {
    if v.fract() == 0.0 && v.abs() < 1e9 {
        return format!("{v:.0}");
    }
    let decade = v.abs().log10().floor() as i32;
    format!("{v:.*}", (sig as i32 - 1 - decade).clamp(0, 12) as usize)
}

// --- drawing helpers -------------------------------------------------------------------------

/// The points to draw for the visible part of `s`: all of them when few, otherwise the first,
/// lowest, highest and last point of every pixel column, so narrow peaks survive.
pub fn decimate(s: &Series, x: &Axis, columns: usize) -> Vec<(f64, f64)> {
    let range = s.span(x.min.min(x.max), x.min.max(x.max));
    let n = range.len();
    let all = || range.clone().map(|i| (s.xs[i], s.ys[i])).collect();
    if !s.sorted || matches!(s.style, Style::Bars | Style::Points) || n <= columns.max(1) * 4 {
        return all();
    }
    let mut out = Vec::with_capacity(columns * 4);
    let mut cur: Option<(i64, [(usize, f64); 4])> = None; // column: first, min, max, last
    let flush = |out: &mut Vec<(f64, f64)>, b: [(usize, f64); 4]| {
        let mut idx = [b[0].0, b[1].0, b[2].0, b[3].0];
        idx.sort_unstable();
        let mut last = usize::MAX;
        for i in idx {
            if i != last {
                out.push((s.xs[i], s.ys[i]));
                last = i;
            }
        }
    };
    // the column of a value, as x.frac(v) * columns, and the value where a column starts
    let logs = x.logs();
    let (a, k) = if logs { (x.min.log10(), columns as f64 / (x.max.log10() - x.min.log10())) } else { (x.min, columns as f64 / (x.max - x.min)) };
    let column = |v: f64| ((if logs { v.max(f64::MIN_POSITIVE).log10() } else { v } - a) * k).floor() as i64;
    let column_start = |c: i64| {
        let f = a + c as f64 / k;
        if logs { 10f64.powf(f) } else { f }
    };
    let mut i = range.start;
    while i < range.end {
        let (px, py) = (s.xs[i], s.ys[i]);
        i += 1;
        if !py.is_finite() || !px.is_finite() {
            if let Some((_, b)) = cur.take() {
                flush(&mut out, b);
            }
            out.push((px, f64::NAN));
            continue;
        }
        let col = column(px);
        let b = match &mut cur {
            Some((c, b)) if *c == col => {
                if py < b[1].1 {
                    b[1] = (i - 1, py);
                }
                if py > b[2].1 {
                    b[2] = (i - 1, py);
                }
                b[3] = (i - 1, py);
                b
            }
            _ => {
                if let Some((_, b)) = cur.take() {
                    flush(&mut out, b);
                }
                &mut cur.insert((col, [(i - 1, py); 4])).1
            }
        };
        // the next points short of the next column join this one without working out theirs
        let next = column_start(col + 1);
        while i < range.end && s.xs[i] < next && s.xs[i].is_finite() && s.ys[i].is_finite() {
            let py = s.ys[i];
            if py < b[1].1 {
                b[1] = (i, py);
            }
            if py > b[2].1 {
                b[2] = (i, py);
            }
            b[3] = (i, py);
            i += 1;
        }
    }
    if let Some((_, b)) = cur {
        flush(&mut out, b);
    }
    out
}

// --- statistics ------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub n: usize,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub rms: f64,
    pub std: f64,
    /// x of the highest and lowest point (the peak frequency of a spectrum).
    pub x_at_max: f64,
    pub x_at_min: f64,
}

impl Region {
    pub fn pp(&self) -> f64 {
        self.max - self.min
    }
}

/// Statistics of the y values with x in `[x0, x1]`.
pub fn region(s: &Series, x0: f64, x1: f64) -> Option<Region> {
    let (a, b) = (x0.min(x1), x0.max(x1));
    let mut r = Region { n: 0, min: f64::INFINITY, max: f64::NEG_INFINITY, mean: 0.0, rms: 0.0, std: 0.0, x_at_max: f64::NAN, x_at_min: f64::NAN };
    let (mut sum, mut sq) = (0.0, 0.0);
    for i in s.span(a, b) {
        let (x, y) = (s.xs[i], s.ys[i]);
        if x < a || x > b || !y.is_finite() {
            continue;
        }
        r.n += 1;
        sum += y;
        sq += y * y;
        if y < r.min {
            r.min = y;
            r.x_at_min = x;
        }
        if y > r.max {
            r.max = y;
            r.x_at_max = x;
        }
    }
    if r.n == 0 {
        return None;
    }
    let n = r.n as f64;
    r.mean = sum / n;
    r.rms = (sq / n).sqrt();
    r.std = (sq / n - r.mean * r.mean).max(0.0).sqrt();
    Some(r)
}

/// Statistics of a list of values (x fields are the indices of the extremes).
pub fn summary(values: &[f64]) -> Option<Region> {
    let xs: Vec<f64> = (0..values.len()).map(|i| i as f64).collect();
    region(&Series::new("", "", Rgb(0, 0, 0), xs, values.to_vec()), 0.0, values.len() as f64)
}

/// Histogram of the finite `values` in `bins` equal bins: bin centres, counts and bin width.
pub fn histogram(values: &[f64], bins: usize) -> Option<(Vec<f64>, Vec<f64>, f64)> {
    let (lo, hi) = extent(values.iter().copied(), false)?;
    let bins = bins.clamp(1, 4096);
    let (lo, hi) = if hi > lo { (lo, hi) } else { (lo - 0.5, hi + 0.5) };
    let w = (hi - lo) / bins as f64;
    let mut counts = vec![0.0; bins];
    for v in values.iter().filter(|v| v.is_finite()) {
        let k = (((v - lo) / w) as usize).min(bins - 1);
        counts[k] += 1.0;
    }
    let centres = (0..bins).map(|k| lo + (k as f64 + 0.5) * w).collect();
    Some((centres, counts, w))
}

// --- files -------------------------------------------------------------------------------------

/// Saves rendered pixels as PNG, with the details of `card` in the file.
pub fn save_png(path: &Path, rgba: &[u8], w: u32, h: u32, card: Option<&Card>) -> io::Result<()> {
    std::fs::write(path, with_card(png_bytes(rgba, w, h)?, card))
}

/// Rendered pixels as a PNG file: greys alone (a figure in black and white) as a greyscale image,
/// a third of the size and accepted where colour is not.
fn png_bytes(rgba: &[u8], w: u32, h: u32) -> io::Result<Vec<u8>> {
    use image::ImageEncoder as _;
    let grey: Option<Vec<u8>> = rgba.as_chunks::<4>().0.iter().map(|p| (p[0] == p[1] && p[1] == p[2] && p[3] == 255).then_some(p[0])).collect();
    let mut png = Vec::new();
    let to = image::codecs::png::PngEncoder::new(&mut png);
    match grey {
        Some(g) => to.write_image(&g, w, h, image::ExtendedColorType::L8),
        None => to.write_image(rgba, w, h, image::ExtendedColorType::Rgba8),
    }
    .map_err(io::Error::other)?;
    Ok(png)
}

/// Saves rendered pixels as PNG that prints `width_cm` wide: the file carries the resolution,
/// so a program that reads it places the image at that size.
pub fn save_png_printed(path: &Path, rgba: &[u8], w: u32, h: u32, width_cm: f32, card: Option<&Card>) -> io::Result<()> {
    let png = with_card(png_bytes(rgba, w, h)?, card);
    std::fs::write(path, with_resolution(png, (w as f32 / width_cm.max(0.1) * 100.0).round() as u32))
}

fn with_card(png: Vec<u8>, card: Option<&Card>) -> Vec<u8> {
    match card {
        Some(c) => c.in_png(png),
        None => png,
    }
}

/// A PNG file with its resolution in pixels per metre, in a `pHYs` chunk after the header's.
fn with_resolution(mut png: Vec<u8>, per_metre: u32) -> Vec<u8> {
    // the signature (8 bytes) and the header chunk (4 length, 4 name, 13 data, 4 checksum)
    const AFTER_HEADER: usize = 33;
    if png.len() < AFTER_HEADER || &png[12..16] != b"IHDR" {
        return png;
    }
    let [a, b] = [per_metre.to_be_bytes(); 2];
    let size = [&a[..], &b, &[1]].concat();
    png.splice(AFTER_HEADER..AFTER_HEADER, crate::card::chunk(b"pHYs", &size));
    png
}

fn column_title(label: &str, unit: &str) -> String {
    if unit.is_empty() { label.to_string() } else { format!("{label} ({unit})") }
}

/// The visible data (x within the axis range) as CSV in `fmt`: one x column when all series
/// share it, otherwise an x and a y column per series. Time goes in the format's unit.
pub fn write_csv(c: &Chart, path: &Path, fmt: &crate::formats::CsvFormat) -> io::Result<()> {
    let mut f = io::BufWriter::new(std::fs::File::create(path)?);
    let sep = fmt.sep_char();
    let field = |s: &str| if s.contains([sep, '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let (kx, x_unit) = if c.x.unit == "s" { (fmt.time_scale(), fmt.time_unit().to_string()) } else { (1.0, c.x.unit.clone()) };
    let (xd, yd) = (fmt.digits.max(9), fmt.digits);
    let (x0, x1) = (c.x.min.min(c.x.max), c.x.min.max(c.x.max));
    let inside = |s: &Series| -> Vec<usize> { s.span(x0, x1).filter(|&i| s.xs[i] >= x0 && s.xs[i] <= x1).collect() };
    let shared = c.series.windows(2).all(|w| w[0].len() == w[1].len() && w[0].xs[..w[0].len()] == w[1].xs[..w[1].len()]);
    let mut put = |cells: Vec<String>| writeln!(f, "{}", cells.join(&sep.to_string()));
    if shared && let Some(first) = c.series.first() {
        let mut head = vec![field(&column_title(&c.x.label, &x_unit))];
        head.extend(c.series.iter().map(|s| field(&column_title(&s.name, &s.unit))));
        put(head)?;
        for i in inside(first) {
            let mut cells = vec![fmt.num(first.xs[i] * kx, xd)];
            cells.extend(c.series.iter().map(|s| fmt.num(s.ys[i], yd)));
            put(cells)?;
        }
    } else {
        let cols: Vec<Vec<usize>> = c.series.iter().map(inside).collect();
        let mut head = Vec::new();
        for s in &c.series {
            head.push(field(&column_title(&format!("{} {}", s.name, c.x.label), &x_unit)));
            head.push(field(&column_title(&s.name, &s.unit)));
        }
        put(head)?;
        let rows = cols.iter().map(|c| c.len()).max().unwrap_or(0);
        for r in 0..rows {
            let mut cells = Vec::new();
            for (s, idx) in c.series.iter().zip(&cols) {
                match idx.get(r) {
                    Some(&i) => cells.extend([fmt.num(s.xs[i] * kx, xd), fmt.num(s.ys[i], yd)]),
                    None => cells.extend([String::new(), String::new()]),
                }
            }
            put(cells)?;
        }
    }
    f.flush()
}

/// Reads numeric columns from a CSV or text file: the first column is x, every other column a
/// series. Header lines are used for names; separators `,` `;` tab or spaces. Columns of text
/// (the time of day in a measurement log) are left out.
pub fn read_columns(text: &str) -> Result<(Vec<String>, Vec<Vec<f64>>), String> {
    let mut names: Vec<String> = Vec::new();
    let mut cols: Vec<Vec<f64>> = Vec::new();
    // the columns kept, as the first row of numbers shows them
    let mut keep: Vec<bool> = Vec::new();
    let split = |line: &str| -> Vec<String> {
        // tabs and semicolons first: with them a comma is a decimal comma
        let sep = if line.contains('\t') {
            '\t'
        } else if line.contains(';') {
            ';'
        } else if line.contains(',') {
            ','
        } else {
            ' '
        };
        line.split(sep).map(|c| c.trim().trim_matches('"').to_string()).filter(|c| sep != ' ' || !c.is_empty()).collect()
    };
    let number = |c: &str| c.replace(',', ".").parse::<f64>().ok();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cells = split(line);
        let nums: Vec<Option<f64>> = cells.iter().map(|c| number(c)).collect();
        if nums.iter().all(|n| n.is_none()) {
            if cols.is_empty() {
                names = cells;
            }
            continue;
        }
        if keep.is_empty() {
            // an empty cell is a missing value; a cell of text marks a column of text
            keep = cells.iter().zip(&nums).map(|(c, n)| n.is_some() || c.is_empty()).collect();
            if keep.iter().filter(|&&k| k).count() < 2 {
                keep.clear();
                continue;
            }
            cols = vec![Vec::new(); keep.iter().filter(|&&k| k).count()];
        }
        if nums.len() != keep.len() {
            continue;
        }
        let row: Vec<f64> = nums.iter().zip(&keep).filter(|(_, k)| **k).map(|(n, _)| n.unwrap_or(f64::NAN)).collect();
        if row[0].is_nan() {
            continue;
        }
        for (c, v) in cols.iter_mut().zip(row) {
            c.push(v);
        }
    }
    if cols.len() < 2 || cols[0].len() < 2 {
        return Err("no numeric columns found (expected x, y1, y2...)".into());
    }
    if names.len() == keep.len() {
        names = names.into_iter().zip(&keep).filter(|(_, k)| **k).map(|(n, _)| n).collect();
    }
    while names.len() < cols.len() {
        names.push(format!("column {}", names.len() + 1));
    }
    names.truncate(cols.len());
    Ok((names, cols))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(xs: Vec<f64>, ys: Vec<f64>) -> Series {
        Series::new("s", "V", Rgb(255, 255, 0), xs, ys)
    }

    #[test]
    fn nice_ticks() {
        let mut a = Axis::new("Time", "s");
        a.set((-1.5e-3, 1.5e-3));
        let t = ticks(&a, 6.0);
        assert_eq!(t.step, 5e-4);
        assert_eq!(t.major.len(), 7);
        assert!(t.major.contains(&0.0));
        assert_eq!(tick_label(-1e-3, &t, &a), "-1.0ms");
        assert_eq!(tick_label(5e-4, &t, &a), "0.5ms");
        let mut n = Axis::new("Frequency", "Hz");
        n.set((999.25, 1000.75));
        let t = ticks(&n, 6.0);
        assert_eq!(tick_label(999.4, &t, &n), "999.4Hz");
        let mut f = Axis::new("Frequency", "Hz").log(true);
        f.set((10.0, 1e6));
        let t = ticks(&f, 6.0);
        assert_eq!(t.major, vec![10.0, 100.0, 1e3, 1e4, 1e5, 1e6]);
        assert_eq!(tick_label(1e3, &t, &f), "1kHz");
        let mut d = Axis::new("Level", "dBV");
        d.set((-100.0, 0.0));
        let t = ticks(&d, 5.0);
        assert_eq!(tick_label(-40.0, &t, &d), "-40");
        assert_eq!(d.title(), "Level (dBV)");
        assert_eq!(a.title(), "Time");
    }

    #[test]
    fn labels_of_lines_keep_clear() {
        // alone: right of the line; at the right edge: left of it; no label: where the next may go
        assert_eq!(line_labels(&[(50.0, 30.0)], (0.0, 200.0), 2.0), [(52.0, 0)]);
        assert_eq!(line_labels(&[(190.0, 30.0)], (0.0, 200.0), 2.0), [(158.0, 0)]);
        // a line close at the right: the label goes to the left, and the other's to the right
        assert_eq!(line_labels(&[(100.0, 40.0), (120.0, 40.0)], (0.0, 200.0), 2.0), [(58.0, 0), (122.0, 0)]);
        // between two lines there is no room: the next row, on whichever side is free
        let spots = line_labels(&[(80.0, 40.0), (100.0, 40.0), (120.0, 40.0)], (0.0, 200.0), 2.0);
        assert_eq!((spots[0], spots[2]), ((38.0, 0), (122.0, 0)));
        let clash = |a: (f64, usize), b: (f64, usize)| a.1 == b.1 && a.0 < b.0 + 40.0 && b.0 < a.0 + 40.0;
        assert!(!clash(spots[0], spots[1]) && !clash(spots[1], spots[2]), "{spots:?}");
        // lines without labels are kept clear too
        assert_eq!(line_labels(&[(110.0, 0.0), (100.0, 40.0)], (0.0, 200.0), 2.0)[1], (58.0, 0));
    }

    #[test]
    fn round_steps_cut_a_span() {
        let of = |span: f64, unit: &str, count, rare| -> Vec<f64> { round_steps(span, unit, count, rare).map(|s| (s.0 * 1e6).round() / 1e6).collect() };
        assert_eq!(of(10.0, "V", (4.0, 10.0), false), [1.0, 2.0]);
        assert_eq!(of(10.0, "V", (4.0, 10.0), true), [1.0, 1.5, 2.0, 2.5]);
        assert_eq!(of(180.0, "°", (4.0, 12.0), false), [15.0, 30.0, 45.0]);
        assert_eq!(of(24.0, "°", (3.0, 12.0), true), [2.0, 2.5, 3.0, 4.0, 5.0, 6.0]);
        for none in [0.0, f64::NAN, f64::INFINITY] {
            assert_eq!(round_steps(none, "V", (4.0, 10.0), true).count(), 0);
        }
        // every step that ticks take is one of them
        for (span, unit) in [(3.7, "V"), (0.02, "A"), (95.0, "°"), (370.0, "°"), (31.0, "°"), (8e6, "Hz")] {
            for target in [3.0, 5.0, 8.0, 12.0] {
                let step = ticks(&Axis { unit: unit.into(), min: 0.0, max: span, ..Axis::default() }, target).step;
                assert_eq!(round_step(step * (1.0 + 1e-9), unit).map(|s| (s.0 / step * 1e9).round()), Some(1e9), "{span}{unit} {target}: {step}");
            }
        }
        assert_eq!((round_step(7.0, "V"), round_step(75.0, "°"), round_step(14.999999999, "°")), (None, None, Some((15.0, 1.0))));
    }

    #[test]
    fn a_phase_axis_meets_the_right_angles() {
        let of = |lo: f64, hi: f64, target: f64| {
            let axis = Axis { unit: "°".into(), min: lo, max: hi, ..Axis::default() };
            ticks(&axis, target)
        };
        assert_eq!(of(-194.0, 14.0, 5.2).major, [-180.0, -135.0, -90.0, -45.0, 0.0]);
        assert_eq!(of(-95.0, 5.0, 6.0).major, [-90.0, -75.0, -60.0, -45.0, -30.0, -15.0, 0.0]);
        assert_eq!(of(-190.0, 190.0, 4.0).major, [-180.0, -90.0, 0.0, 90.0, 180.0]);
        assert_eq!(of(-800.0, 10.0, 5.0).major, [-720.0, -540.0, -360.0, -180.0, 0.0]);
        // finer than ten degrees and coarser than a turn: round numbers of them
        assert_eq!(of(-9.0, 1.0, 5.0).step, 2.0);
        assert_eq!(of(0.0, 9000.0, 5.0).step, 1800.0);
        // the minor ones divide the steps evenly
        assert_eq!(of(0.0, 91.0, 2.0).minor, [15.0, 30.0, 60.0, 75.0]);
        // other units as before
        let axis = Axis { unit: "dB".into(), min: -194.0, max: 14.0, ..Axis::default() };
        assert_eq!(ticks(&axis, 5.2).step, 50.0);
    }

    #[test]
    fn values_and_regions() {
        let s = line(vec![0.0, 1.0, 2.0, 3.0], vec![0.0, 2.0, 4.0, -2.0]);
        assert_eq!(s.value_at(0.5), Some(1.0));
        assert_eq!(s.value_at(2.5), Some(1.0));
        assert_eq!(s.value_at(4.0), None);
        assert_eq!(s.clone().style(Style::Step).value_at(1.5), Some(2.0));
        let r = region(&s, 0.5, 3.0).unwrap();
        assert_eq!((r.n, r.min, r.max, r.x_at_max), (3, -2.0, 4.0, 2.0));
        assert!((r.mean - 4.0 / 3.0).abs() < 1e-12);
        assert!((r.rms - (24.0f64 / 3.0).sqrt()).abs() < 1e-12);
        let (c, n, w) = histogram(&[0.0, 0.1, 0.9, 1.0], 2).unwrap();
        assert_eq!((c, n, w), (vec![0.25, 0.75], vec![2.0, 2.0], 0.5));
        let b = Series::new("h", "", Rgb(0, 0, 0), vec![0.25, 0.75], vec![2.0, 3.0]).style(Style::Bars);
        assert_eq!(b.value_at(0.6), Some(3.0));
    }

    #[test]
    fn decimation_keeps_peaks() {
        let n = 100_000;
        let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
        let mut ys = vec![0.0; n];
        ys[54_321] = 5.0;
        ys[77_777] = -3.0;
        let s = line(xs, ys);
        let mut a = Axis::new("x", "");
        a.set((0.0, n as f64));
        let pts = decimate(&s, &a, 500);
        assert!(pts.len() <= 500 * 4 + 4);
        assert!(pts.iter().any(|p| p.1 == 5.0) && pts.iter().any(|p| p.1 == -3.0));
        assert!(pts.windows(2).all(|w| w[1].0 >= w[0].0));
    }

    #[test]
    fn decimation_on_a_log_axis_keeps_peaks_and_gaps() {
        let n = 100_000;
        let xs: Vec<f64> = (0..n).map(|i| 10f64.powf(1.0 + 4.0 * i as f64 / n as f64)).collect();
        let mut ys = vec![0.0; n];
        ys[54_321] = 5.0;
        ys[99_000] = -2.0;
        ys[20] = f64::NAN;
        let s = line(xs, ys);
        let mut a = Axis::new("f", "Hz").log(true);
        a.set((10.0, 1e5));
        let pts = decimate(&s, &a, 500);
        assert!(pts.len() <= 500 * 4 + 8, "{} points", pts.len());
        assert!(pts.iter().any(|p| p.1 == 5.0) && pts.iter().any(|p| p.1 == -2.0));
        assert!(pts.iter().any(|p| p.1.is_nan()), "the gap stays");
        assert!(pts.windows(2).all(|w| w[1].0 >= w[0].0));
    }

    #[test]
    fn x_range_of_sorted_and_unsorted_series() {
        let mut c = Chart::default();
        c.series.push(line(vec![f64::NAN, -1.0, 0.0, 2.0, 5.0, f64::NAN], vec![1.0; 6]));
        assert_eq!(c.auto_x(), Some((-1.0, 5.0)));
        c.x.log = true;
        let (lo, hi) = c.auto_x().unwrap();
        assert!((lo - 2.0).abs() < 1e-9 && (hi - 5.0).abs() < 1e-9, "{lo} {hi}");
        c.x.log = false;
        c.series = vec![line(vec![3.0, -4.0, 1.0], vec![1.0; 3])];
        let (lo, hi) = c.auto_x().unwrap();
        assert!(lo < -4.0 && hi > 3.0, "an unsorted series gets a margin: {lo} {hi}");
    }

    #[test]
    fn auto_ranges() {
        let mut c = Chart::default();
        c.series.push(line(vec![0.0, 1.0, 2.0], vec![1.0, 3.0, 2.0]));
        assert_eq!(c.auto_x(), Some((0.0, 2.0)));
        let (lo, hi) = c.auto_y((0.0, 1.0)).unwrap();
        assert!(lo < 1.0 && hi > 3.0 && hi < 3.2);
        c.zero_y = true;
        assert_eq!(c.auto_y((0.0, 2.0)).unwrap().0, 0.0);
    }

    #[test]
    fn a_png_carries_how_wide_it_prints() {
        let dir = std::env::temp_dir().join(format!("husbb-png-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("printed.png");
        let px: Vec<u8> = (0..320 * 180).flat_map(|i| [(i % 256) as u8, 40, 200, 255]).collect();
        save_png_printed(&path, &px, 320, 180, 16.0, None).unwrap();
        let png = std::fs::read(&path).unwrap();
        // 320 px across 16 cm: 2000 px per metre both ways, right after the header
        assert_eq!(&png[33..41], b"\x00\x00\x00\x09pHYs");
        assert_eq!(&png[41..50], [0, 0, 7, 208, 0, 0, 7, 208, 1]);
        // the reader takes the file, checksums and all, and gets the pixels back
        let back = image::open(&path).unwrap().to_rgba8();
        assert_eq!((back.width(), back.height()), (320, 180));
        assert_eq!(back.into_raw(), px);
        // greys alone are a greyscale image, unless something shows through
        let grey: Vec<u8> = (0..320 * 180).flat_map(|i| [(i % 256) as u8, (i % 256) as u8, (i % 256) as u8, 255]).collect();
        save_png_printed(&path, &grey, 320, 180, 16.0, Some(&Card::new("a", ""))).unwrap();
        let back = image::open(&path).unwrap();
        assert_eq!((back.color(), back.to_rgba8().into_raw()), (image::ColorType::L8, grey.clone()));
        let clear: Vec<u8> = grey.iter().enumerate().map(|(i, v)| if i % 4 == 3 { 128 } else { *v }).collect();
        save_png(&path, &clear, 320, 180, None).unwrap();
        assert_eq!(image::open(&path).unwrap().to_rgba8().into_raw(), clear);
        std::fs::remove_dir_all(&dir).unwrap();
        // the checksum of a known chunk: 2835 px per metre (72 dpi)
        let mut plain = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        plain.resize(33, 0);
        assert_eq!(&with_resolution(plain, 2835)[50..54], [0x00, 0x9a, 0x9c, 0x18]);
        assert_eq!(with_resolution(vec![1, 2, 3], 2835), [1, 2, 3]);
    }

    #[test]
    fn csv_reads_back() {
        let series = vec![line(vec![0.0, 1e-3, 2e-3], vec![0.0, 1.0, 0.5]), line(vec![0.0, 1e-3, 2e-3], vec![1.0, 0.0, 0.25]).dashed(true)];
        let mut c = Chart { x: Axis::new("Time", "s"), y: Axis::new("Voltage", "V"), series, ..Default::default() };
        c.x.set((0.0, 2e-3));
        c.y.set((-0.1, 1.1));
        let dir = std::env::temp_dir().join(format!("husbb_chart_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.csv");
        write_csv(&c, &p, &crate::formats::CsvFormat::default()).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.starts_with("Time (s),s (V),s (V)"));
        let (names, cols) = read_columns(&text).unwrap();
        assert_eq!(names.len(), 3);
        assert_eq!(cols[1], vec![0.0, 1.0, 0.5]);
        // in the format of Settings: time in ms, semicolons and decimal commas
        let fmt = crate::formats::CsvFormat { decimal_comma: true, time_exp: -3, plain: true, ..Default::default() };
        write_csv(&c, &p, &fmt).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.starts_with("Time (ms);s (V);s (V)\n0,00000000;0,000000;1,000000\n1,00000000;1,000000;0,000000\n"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
        let (_, cols) = read_columns("t;v\n0;1,5\n1;2,5\n").unwrap();
        assert_eq!(cols[1], vec![1.5, 2.5]);
    }
}
