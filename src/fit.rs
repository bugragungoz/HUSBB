//! Curves fitted to measured points: a line, an exponential, a sine, the responses of filters.
//!
//! Every model is a sum of one to three terms whose weights follow from the points directly (least
//! squares), around one or two values that have to be searched for: a time constant, a frequency,
//! a quality factor. The search looks over their whole range before it closes in, so it needs no
//! first guess.

use crate::measure::{prefix_for, si_sig, typeset};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// Where a fitted rise or ringing begins.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Start {
    At(f64),
    /// At the corner it comes out of; one that runs already where its points begin, at this place
    /// shortly before them.
    Corner(Option<f64>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Model {
    Line,
    Parabola,
    /// One rise or fall towards a final value; over a voltage, a growth (a diode).
    Exponential,
    Sine,
    /// A ringing that dies away.
    Damped,
    LowPass,
    HighPass,
    LowPass2,
    BandPass,
    /// A straight line over decades: the roll-off of a filter.
    Slope,
}

impl Model {
    pub fn label(self) -> &'static str {
        match self {
            Model::Line => "Line",
            Model::Parabola => "Parabola",
            Model::Exponential => "Exponential",
            Model::Sine => "Sine",
            Model::Damped => "Damped sine",
            Model::LowPass => "Low-pass, first order",
            Model::HighPass => "High-pass, first order",
            Model::LowPass2 => "Low-pass, second order",
            Model::BandPass => "Band-pass, second order",
            Model::Slope => "Slope per decade",
        }
    }

    /// The word for it on a command line and in a script.
    pub fn key(self) -> &'static str {
        match self {
            Model::Line => "line",
            Model::Parabola => "parabola",
            Model::Exponential => "exponential",
            Model::Sine => "sine",
            Model::Damped => "damped",
            Model::LowPass => "lowpass",
            Model::HighPass => "highpass",
            Model::LowPass2 => "lowpass2",
            Model::BandPass => "bandpass",
            Model::Slope => "slope",
        }
    }

    pub const ALL: [Model; 10] =
        [Model::Line, Model::Parabola, Model::Exponential, Model::Sine, Model::Damped, Model::LowPass, Model::HighPass, Model::LowPass2, Model::BandPass, Model::Slope];

    /// The letters of its main values, for its line in a menu.
    pub fn letters(self) -> &'static str {
        match self {
            Model::Line => "a, b",
            Model::Parabola => "a, b, c",
            Model::Exponential => "\u{3c4}",
            Model::Sine => "A, f, \u{3c6}",
            Model::Damped => "f, \u{3c4}, \u{3b6}",
            Model::LowPass | Model::HighPass => "f_c",
            Model::LowPass2 => "f_0, Q",
            Model::BandPass => "f_0, Q, B",
            Model::Slope => "dB/decade",
        }
    }

    /// What it gives, in words.
    pub fn gives(self) -> &'static str {
        match self {
            Model::Line => "a\u{b7}x + b: slope and offset, and the resistance of a characteristic",
            Model::Parabola => "a\u{b7}x\u{b2} + b\u{b7}x + c",
            Model::Exponential => "The time constant \u{3c4} of one rise or fall, with its first and final value; over a voltage, the growth of a diode's current",
            Model::Sine => "Amplitude, frequency, phase and offset",
            Model::Damped => "A ringing: its frequency, the time constant it dies away with and the damping ratio \u{3b6}",
            Model::LowPass => "Corner frequency and gain, -20 dB per decade above it",
            Model::HighPass => "Corner frequency and gain, 20 dB per decade below it",
            Model::LowPass2 => "Natural frequency, Q and gain, -40 dB per decade above it",
            Model::BandPass => "Centre frequency, Q, bandwidth and gain",
            Model::Slope => "How steeply it falls or rises: dB per decade of frequency",
        }
    }

    /// Those that suit a trace over an axis in `x_unit`.
    pub fn suited(x_unit: &str) -> &'static [Model] {
        match x_unit {
            "s" => &[Model::Exponential, Model::Sine, Model::Damped, Model::Line, Model::Parabola],
            "Hz" => &[Model::LowPass, Model::HighPass, Model::LowPass2, Model::BandPass, Model::Slope],
            _ => &[Model::Line, Model::Parabola, Model::Exponential],
        }
    }

    /// A frequency response, with a phase that goes with it.
    pub fn is_filter(self) -> bool {
        matches!(self, Model::LowPass | Model::HighPass | Model::LowPass2 | Model::BandPass)
    }
}

/// A value of a fitted curve.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Value {
    /// Its name in the formula; empty for one that follows from the others.
    pub key: String,
    /// Its name as a report has it: "τ", "f_c".
    pub name: String,
    pub value: f64,
    pub unit: String,
    /// How far the scatter of the points leaves it open, its standard error; 0 where that cannot
    /// be told.
    pub error: f64,
    /// The last place worth writing.
    step: f64,
}

/// A curve fitted to points.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Fit {
    pub model: Model,
    /// The one it is fitted for comes first.
    pub values: Vec<Value>,
    /// How much of the points' spread the curve accounts for: 1 for all of it.
    pub r2: f64,
    /// The root mean square of what it leaves.
    pub rms: f64,
    /// Where it starts: times count from here in an exponential or a ringing. None in one that
    /// grows from nothing (a diode).
    start: Option<f64>,
    scale: Scale,
}

/// What the values of a frequency response are in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
enum Scale {
    Plain,
    Decibels,
    Degrees,
}

/// Points looked at in the search; the last steps take more of them.
const SEARCHED: usize = 2000;
const REFINED: usize = 20_000;

/// Fits `model` to the points (`x` ascending, unless it is a line or a parabola).
pub fn fit(model: Model, x: &[f64], y: &[f64], x_unit: &str, y_unit: &str) -> Result<Fit, String> {
    let scale = match y_unit {
        u if u.starts_with("dB") => Scale::Decibels,
        "\u{b0}" | "deg" => Scale::Degrees,
        _ => Scale::Plain,
    };
    let decades = model.is_filter() || model == Model::Slope;
    let keep = |x: f64, y: f64| x.is_finite() && y.is_finite() && (!decades || x > 0.0);
    let points: (Vec<f64>, Vec<f64>) = x.iter().zip(y).filter(|(x, y)| keep(**x, **y)).map(|(x, y)| (*x, *y)).unzip();
    let least = match model {
        Model::Line | Model::Slope => 2,
        Model::Parabola => 3,
        Model::Damped => 12,
        Model::Sine => 8,
        _ => 5,
    };
    if points.0.len() < least {
        return Err(format!("too few points there: it takes {least} or more"));
    }
    let all = Points::thin(&points.0, &points.1, REFINED);
    let few = Points::thin(&points.0, &points.1, SEARCHED);
    let wide = all.x1 > all.x0;
    if !wide {
        return Err("the points all lie on one place of the axis".into());
    }
    let of = Of { all: &all, few: &few, x_unit, y_unit, scale };
    let (values, start, sse) = match model {
        Model::Line => of.line(),
        Model::Parabola => of.parabola(),
        Model::Exponential => of.exponential(),
        Model::Sine => of.sine(),
        Model::Damped => of.damped(),
        Model::Slope => of.slope(),
        _ => of.filter(model),
    }?;
    // what is nothing beside the points is nothing: 0 V, not 0.4 pV
    let most = all.y.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let mut values = values;
    // (but the current of a diode at 0 V is some nA beside its mA)
    for v in values.iter_mut().filter(|v| v.unit == y_unit && v.key != "A" && v.value.abs() < 1e-7 * most) {
        v.value = 0.0;
    }
    let n = all.x.len() as f64;
    let mean = all.y.iter().sum::<f64>() / n;
    let spread: f64 = all.y.iter().map(|v| (v - mean).powi(2)).sum();
    let r2 = if spread > 0.0 { 1.0 - sse / spread } else { 1.0 };
    if !matches!(model, Model::Line | Model::Parabola | Model::Slope) && !(spread > 0.0 && r2 > 0.5) {
        return Err(format!("no {} shows there", model.label().split(',').next().unwrap_or("curve").to_lowercase()));
    }
    let mut fit = Fit { model, values, r2, rms: (sse / n).sqrt(), start, scale };
    fit.weigh(&all, y_unit);
    Ok(fit)
}

struct Points {
    x: Vec<f64>,
    y: Vec<f64>,
    x0: f64,
    x1: f64,
}

impl Points {
    /// At most `n` of the points, evenly picked.
    fn thin(x: &[f64], y: &[f64], n: usize) -> Points {
        let step = x.len().div_ceil(n).max(1);
        let pick = |v: &[f64]| v.iter().step_by(step).copied().collect::<Vec<f64>>();
        let (x0, x1) = x.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
        Points { x: pick(x), y: pick(y), x0, x1 }
    }

    /// The weights with which the `terms` add up closest to the points, and the sum of the
    /// squares they leave.
    fn weights<const N: usize>(&self, terms: impl Fn(f64) -> [f64; N]) -> Option<([f64; N], f64)> {
        let (mut a, mut b) = ([[0.0; N]; N], [0.0; N]);
        for (&x, &y) in self.x.iter().zip(&self.y) {
            let t = terms(x);
            for i in 0..N {
                b[i] += t[i] * y;
                for j in 0..N {
                    a[i][j] += t[i] * t[j];
                }
            }
        }
        let w = solve(a, b)?;
        let left = self.x.iter().zip(&self.y).map(|(&x, &y)| (y - terms(x).iter().zip(&w).map(|(t, w)| t * w).sum::<f64>()).powi(2)).sum::<f64>();
        left.is_finite().then_some((w, left))
    }

    /// What the best weights leave; infinite where there are none.
    fn left<const N: usize>(&self, terms: impl Fn(f64) -> [f64; N]) -> f64 {
        self.weights(terms).map_or(f64::INFINITY, |w| w.1)
    }
}

/// Solves `a` w = `b`; none where the terms cannot be told apart.
fn solve<const N: usize>(mut a: [[f64; N]; N], mut b: [f64; N]) -> Option<[f64; N]> {
    let size: [f64; N] = std::array::from_fn(|i| a[i][i].abs());
    for c in 0..N {
        let p = (c..N).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        let apart = a[p][c].abs() > 1e-13 * size[c];
        if !apart {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for r in c + 1..N {
            let above = a[c];
            let f = a[r][c] / above[c];
            for (v, above) in a[r].iter_mut().zip(above).skip(c) {
                *v -= f * above;
            }
            b[r] -= f * b[c];
        }
    }
    let mut w = [0.0; N];
    for r in (0..N).rev() {
        let s: f64 = (r + 1..N).map(|k| a[r][k] * w[k]).sum();
        w[r] = (b[r] - s) / a[r][r];
    }
    Some(w)
}

/// The lowest point of `cost` between `a` and `b`, where it has one.
fn lowest(mut a: f64, mut b: f64, cost: impl Fn(f64) -> f64) -> f64 {
    const G: f64 = 0.618_033_988_749_895;
    let (mut c, mut d) = (b - G * (b - a), a + G * (b - a));
    let (mut fc, mut fd) = (cost(c), cost(d));
    for _ in 0..48 {
        if fc <= fd {
            (b, d, fd) = (d, c, fc);
            c = b - G * (b - a);
            fc = cost(c);
        } else {
            (a, c, fc) = (c, d, fd);
            d = a + G * (b - a);
            fd = cost(d);
        }
    }
    (a + b) / 2.0
}

/// The lowest of `n` + 1 places from `a` to `b`, and how far apart they are.
fn scan(a: f64, b: f64, n: usize, cost: impl Fn(f64) -> f64) -> (f64, f64, f64) {
    let step = (b - a) / n as f64;
    let best = (0..=n).map(|k| a + step * k as f64).map(|q| (q, cost(q))).min_by(|p, q| p.1.total_cmp(&q.1)).unwrap_or((a, f64::INFINITY));
    (best.0, step, best.1)
}

/// The lowest point of `cost` near `at`, looked for in both directions by turns (Nelder and Mead's
/// simplex, which steps over a slanting valley where one direction at a time would creep).
fn lowest2(at: [f64; 2], step: [f64; 2], cost: impl Fn([f64; 2]) -> f64) -> [f64; 2] {
    let mut s: Vec<([f64; 2], f64)> = [at, [at[0] + step[0], at[1]], [at[0], at[1] + step[1]]].into_iter().map(|q| (q, cost(q))).collect();
    for _ in 0..160 {
        s.sort_by(|a, b| a.1.total_cmp(&b.1));
        if (0..2).all(|i| (s[2].0[i] - s[0].0[i]).abs() < 1e-11 * (1.0 + s[0].0[i].abs())) {
            break;
        }
        let mid = [(s[0].0[0] + s[1].0[0]) / 2.0, (s[0].0[1] + s[1].0[1]) / 2.0];
        let along = |f: f64| {
            let q = [mid[0] + f * (mid[0] - s[2].0[0]), mid[1] + f * (mid[1] - s[2].0[1])];
            (q, cost(q))
        };
        let over = along(1.0);
        s[2] = if over.1 < s[0].1 {
            let far = along(2.0);
            if far.1 < over.1 { far } else { over }
        } else if over.1 < s[1].1 {
            over
        } else {
            let near = if over.1 < s[2].1 { along(0.5) } else { along(-0.5) };
            if near.1 < s[2].1.min(over.1) {
                near
            } else {
                let best = s[0].0;
                for p in &mut s[1..] {
                    p.0 = [(p.0[0] + best[0]) / 2.0, (p.0[1] + best[1]) / 2.0];
                    p.1 = cost(p.0);
                }
                continue;
            }
        };
    }
    s.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).map_or(at, |p| p.0)
}

/// The points and what they are in.
struct Of<'a> {
    all: &'a Points,
    few: &'a Points,
    x_unit: &'a str,
    y_unit: &'a str,
    scale: Scale,
}

/// The values of a curve, where it starts and what it leaves.
type Found = Result<(Vec<Value>, Option<f64>, f64), String>;

impl Of<'_> {
    fn value(&self, key: &str, name: &str, value: f64, unit: &str) -> Value {
        Value { key: key.into(), name: name.into(), value, unit: unit.into(), error: 0.0, step: 0.0 }
    }

    /// The letter of the quantity: V for volts.
    fn letter(&self) -> &'static str {
        letter(self.y_unit)
    }

    fn line(&self) -> Found {
        let p = self.all;
        let mid = (p.x0 + p.x1) / 2.0;
        let half = (p.x1 - p.x0) / 2.0;
        let ([m, a], left) = p.weights(|x| [1.0, (x - mid) / half]).ok_or("no line shows there")?;
        let slope = a / half;
        let mut out = vec![self.value("a", "a", slope, &per(self.y_unit, self.x_unit)), self.value("b", "b", m - slope * mid, self.y_unit)];
        // the resistance of a characteristic, whichever way it is plotted
        match (self.x_unit, self.y_unit) {
            ("V", "A") if slope != 0.0 => out.insert(0, self.value("", "R", 1.0 / slope, "\u{3a9}")),
            ("A", "V") => out.insert(0, self.value("", "R", slope, "\u{3a9}")),
            _ => {}
        }
        Ok((out, Some(0.0), left))
    }

    fn slope(&self) -> Found {
        let mid = (self.all.x0.log10() + self.all.x1.log10()) / 2.0;
        let ([m, a], left) = self.all.weights(|x| [1.0, x.log10() - mid]).ok_or("no slope shows there")?;
        let values = vec![self.value("a", "a", a, &per(self.y_unit, "decade")), self.value("b", "b", m - a * mid, self.y_unit)];
        Ok((values, Some(0.0), left))
    }

    fn parabola(&self) -> Found {
        let p = self.all;
        let (mid, half) = ((p.x0 + p.x1) / 2.0, (p.x1 - p.x0) / 2.0);
        let u = |x: f64| (x - mid) / half;
        let ([c, b, a], left) = p.weights(|x| [1.0, u(x), u(x) * u(x)]).ok_or("no parabola shows there")?;
        let (a, b) = (a / (half * half), b / half);
        let unit = per(self.y_unit, &if self.x_unit.is_empty() { String::new() } else { format!("{}\u{b2}", self.x_unit) });
        let values = vec![
            self.value("a", "a", a, &unit),
            self.value("b", "b", b - 2.0 * a * mid, &per(self.y_unit, self.x_unit)),
            self.value("c", "c", c - b * mid + a * mid * mid, self.y_unit),
        ];
        Ok((values, Some(0.0), left))
    }

    fn exponential(&self) -> Found {
        let p = self.all;
        let span = p.x1 - p.x0;
        // towards a final value at the right, or away from one at the left
        let falls = |q: f64| move |x: f64| [1.0, (-(x - p.x0) / (span * q.exp())).exp()];
        let grows = |q: f64| move |x: f64| [1.0, ((x - p.x1) / (span * q.exp())).exp()];
        let (short, long) = ((1.5 / self.few.x.len() as f64).ln(), 10f64.ln());
        let right = scan(short, long, 70, |q| self.few.left(falls(q)));
        let left = scan(short, long, 70, |q| self.few.left(grows(q)));
        // of a flat one either would do: the everyday one
        let up = left.2 < right.2 * 0.999;
        let (q, step, _) = if up { left } else { right };
        let near = (q - step, q + step);
        let q = if up { lowest(near.0, near.1, |q| p.left(grows(q))) } else { lowest(near.0, near.1, |q| p.left(falls(q))) };
        if q > 5f64.ln() {
            return Err("it bends too little there to tell a time constant: take in more of it, or fit a line".into());
        }
        let found = if up { p.weights(grows(q)) } else { p.weights(falls(q)) };
        let ([end, a], sse) = found.ok_or("no exponential shows there")?;
        let tau = span * q.exp();
        let v = self.letter();
        if up {
            let name = if self.x_unit == "s" { "\u{3c4}".to_string() } else { format!("{}_0", letter(self.x_unit)) };
            let at_zero = a * (-p.x1 / tau).exp();
            let values = vec![self.value("k", &name, tau, self.x_unit), self.value("A", "A", at_zero, self.y_unit), self.value("C", "C", end, self.y_unit)];
            return Ok((values, None, sse));
        }
        // one that starts at 0 but for a few samples starts at 0
        let start = if p.x0.abs() < 0.02 * tau.min(span) { 0.0 } else { p.x0 };
        let first = end + a * (-(start - p.x0) / tau).exp();
        let values = vec![
            self.value("tau", "\u{3c4}", tau, self.x_unit),
            self.value("V0", &format!("{v}_0"), first, self.y_unit),
            self.value("V1", &format!("{v}_{{\u{221e}}}"), end, self.y_unit),
        ];
        Ok((values, Some(start), sse))
    }

    /// The frequency the points repeat at, from how often they pass their middle: of a clean
    /// record of any length.
    fn passes(&self) -> Option<f64> {
        let p = self.all;
        let (lo, hi) = p.y.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
        let (mid, h) = ((lo + hi) / 2.0, 0.2 * (hi - lo));
        let (mut below, mut ups) = (None, Vec::new());
        for (x, y) in p.x.iter().zip(&p.y) {
            if *y < mid - h {
                below = Some(true);
            } else if *y > mid + h {
                if below == Some(true) {
                    ups.push(*x);
                }
                below = Some(false);
            }
        }
        (ups.len() >= 2).then(|| (ups.len() - 1) as f64 / (ups[ups.len() - 1] - ups[0]))
    }

    fn sine(&self) -> Found {
        let p = self.all;
        let (span, mid) = (p.x1 - p.x0, (p.x0 + p.x1) / 2.0);
        let wave = |f: f64| {
            move |x: f64| {
                let (s, c) = (TAU * f * (x - mid)).sin_cos();
                [1.0, s, c]
            }
        };
        // a quarter of a period apart over the span: none is missed; and by its passes
        let coarse = Points::thin(&self.few.x, &self.few.y, 600);
        let most = (coarse.x.len() as f64 / 4.0).min(150.0);
        let (f, step, _) = scan(0.4 / span, most / span, (4.0 * most) as usize, |f| coarse.left(wave(f)));
        let near = |f: f64, step: f64| {
            let f = lowest((f - step).max(0.2 / span), f + step, |f| self.few.left(wave(f)));
            lowest(f - 0.05 * step, f + 0.05 * step, |f| p.left(wave(f)))
        };
        let f = [Some((f, step)), self.passes().map(|f| (f, 0.3 / span))]
            .into_iter()
            .flatten()
            .map(|(f, step)| near(f, step))
            .min_by(|a, b| p.left(wave(*a)).total_cmp(&p.left(wave(*b))))
            .ok_or("no sine shows there")?;
        let ([v0, s, c], sse) = p.weights(wave(f)).ok_or("no sine shows there")?;
        let phase = c.atan2(s) - TAU * f * mid;
        let values = vec![
            self.value("f", "f", f, "Hz"),
            self.value("A", "A", s.hypot(c), self.y_unit),
            self.value("phi", "\u{3c6}", degrees(phase), "\u{b0}"),
            self.value("V0", &format!("{}_0", self.letter()), v0, self.y_unit),
        ];
        Ok((values, Some(0.0), sse))
    }

    fn damped(&self) -> Found {
        let p = self.all;
        let span = p.x1 - p.x0;
        let wave = |[f, q]: [f64; 2]| {
            move |x: f64| {
                let t = x - p.x0;
                let e = (-t / (span * q.exp())).exp();
                let (s, c) = (TAU * f * t).sin_cos();
                [1.0, e * c, e * s]
            }
        };
        let coarse = Points::thin(&self.few.x, &self.few.y, 500);
        let most = (coarse.x.len() as f64 / 5.0).min(80.0);
        let (n, step) = ((3.0 * most) as usize, 1.0 / 3.0 / span);
        let decays = [0.04, 0.1, 0.25, 0.6, 1.5f64].map(f64::ln);
        let all = (0..n).flat_map(|k| decays.map(|q| [0.5 / span + step * k as f64, q]));
        let from = all.map(|q| (q, coarse.left(wave(q)))).min_by(|a, b| a.1.total_cmp(&b.1)).ok_or("no ringing shows there")?.0;
        // in parts of the frequency's step, so both directions count alike
        let scaled = |[a, q]: [f64; 2]| [a * step, q];
        let at = lowest2([from[0] / step, from[1]], [0.4, 0.4], |q| self.few.left(wave(scaled(q))));
        let at = scaled(lowest2(at, [0.01, 0.01], |q| p.left(wave(scaled(q)))));
        let ([end, c, s], sse) = p.weights(wave(at)).ok_or("no ringing shows there")?;
        let (f, tau) = (at[0].abs(), span * at[1].exp());
        let turns = f > 0.3 / span;
        if !turns || tau > 20.0 * span {
            return Err("no ringing that dies away shows there".into());
        }
        let start = if p.x0.abs() < 0.02 * (1.0 / f).min(span) { 0.0 } else { p.x0 };
        let back = p.x0 - start;
        let w = TAU * f * tau;
        let zeta = 1.0 / w.hypot(1.0);
        let sign = at[0].signum();
        let values = vec![
            self.value("f", "f_d", f, "Hz"),
            self.value("tau", "\u{3c4}", tau, self.x_unit),
            self.value("", "\u{3b6}", zeta, ""),
            self.value("", "f_0", f / (1.0 - zeta * zeta).sqrt(), "Hz"),
            self.value("A", "A", c.hypot(s) * (back / tau).exp(), self.y_unit),
            self.value("phi", "\u{3c6}", degrees((-s * sign).atan2(c) - TAU * f * back), "\u{b0}"),
            self.value("V1", &format!("{}_{{\u{221e}}}", self.letter()), end, self.y_unit),
        ];
        Ok((values, Some(start), sse))
    }

    fn filter(&self, model: Model) -> Found {
        let p = self.all;
        let scale = self.scale;
        // the response less the gain, and the terms the gain is fitted with
        let left = |on: &Points, f0: f64, q: f64| -> (f64, f64) {
            let r = |x: f64| response(model, scale, x / f0, q);
            match scale {
                Scale::Plain => on.weights(|x| [r(x)]).map_or((0.0, f64::INFINITY), |(w, e)| (w[0], e)),
                _ => {
                    let n = on.x.len() as f64;
                    let mean = on.x.iter().zip(&on.y).map(|(x, y)| y - r(*x)).sum::<f64>() / n;
                    // a phase may be turned by half a turn (an inverting stage), by no other angle
                    let mean = if scale == Scale::Degrees { (mean / 180.0).round() * 180.0 } else { mean };
                    (mean, on.x.iter().zip(&on.y).map(|(x, y)| (y - r(*x) - mean).powi(2)).sum())
                }
            }
        };
        let (lo, hi) = (p.x0.ln(), p.x1.ln());
        let (from, to) = (lo - 1.5, hi + 1.5);
        let two = matches!(model, Model::LowPass2 | Model::BandPass);
        let qs: Vec<f64> = if two { (0..=24).map(|k| 0.1f64.ln() + k as f64 * (100f64.ln() - 0.1f64.ln()) / 24.0).collect() } else { vec![0.0] };
        let step = (to - from) / 90.0;
        let best =
            qs.iter().map(|&q| (scan(from, to, 90, |f| left(self.few, f.exp(), q.exp()).1), q)).min_by(|a, b| a.0.2.total_cmp(&b.0.2)).ok_or("no filter shows there")?;
        let [f, q] = if two {
            let at = lowest2([best.0.0, best.1], [step, 0.2], |[f, q]| left(self.few, f.exp(), q.exp()).1);
            lowest2(at, [0.02 * step, 0.01], |[f, q]| left(p, f.exp(), q.exp()).1)
        } else {
            [lowest(best.0.0 - step, best.0.0 + step, |f| left(p, f.exp(), 1.0).1), 0.0]
        };
        if f < from + 0.5 * step || f > to - 0.5 * step {
            return Err("its corner lies outside what was measured".into());
        }
        let (f, q) = (f.exp(), q.exp());
        let (gain, sse) = left(p, f, q);
        let mut values = vec![self.value(if two { "f0" } else { "fc" }, if two { "f_0" } else { "f_c" }, f, "Hz")];
        if two {
            values.push(self.value("Q", "Q", q, ""));
            values.push(if model == Model::BandPass { self.value("", "B", f / q, "Hz") } else { self.value("", "\u{3b6}", 0.5 / q, "") });
        }
        if scale == Scale::Degrees {
            // what it is turned by goes into the formula, but is no result
            if gain != 0.0 {
                values.push(self.value("turn", "\u{3c6}_0", gain, "\u{b0}"));
            }
        } else {
            values.push(self.value("G0", if scale == Scale::Plain && !self.y_unit.is_empty() { "A" } else { "G_0" }, gain, self.y_unit));
        }
        Ok((values, Some(0.0), sse))
    }
}

/// The response of a filter at `r` times its frequency, with a gain of 1.
fn response(model: Model, scale: Scale, r: f64, q: f64) -> f64 {
    if scale == Scale::Degrees {
        return 180.0 / PI
            * match model {
                Model::LowPass => -r.atan(),
                Model::HighPass => (1.0 / r).atan(),
                Model::LowPass2 => -(r / q).atan2(1.0 - r * r),
                _ => -(q * (r - 1.0 / r)).atan(),
            };
    }
    // the gain's square, upside down
    let under = match model {
        Model::LowPass => 1.0 + r * r,
        Model::HighPass => 1.0 + 1.0 / (r * r),
        Model::LowPass2 => (1.0 - r * r).powi(2) + (r / q).powi(2),
        _ => 1.0 + (q * (r - 1.0 / r)).powi(2),
    };
    if scale == Scale::Decibels { -10.0 * under.log10() } else { 1.0 / under.sqrt() }
}

/// `y` over `x`: V/s, with an axis without a unit just V.
fn per(y: &str, x: &str) -> String {
    if x.is_empty() { y.to_string() } else { format!("{y}/{x}") }
}

/// The letter a quantity goes by, from its unit.
fn letter(unit: &str) -> &'static str {
    match unit {
        "V" => "V",
        "A" => "I",
        "W" => "P",
        "\u{b0}C" | "K" => "T",
        "s" => "t",
        _ => "y",
    }
}

/// An angle in degrees, from -180 (not included) to 180.
fn degrees(a: f64) -> f64 {
    let d = a.to_degrees().rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// The frequency at which `y` repeats over `x`, from how often it passes its middle.
pub fn frequency(x: &[f64], y: &[f64]) -> Option<f64> {
    let p = Points::thin(x, y, REFINED);
    Of { all: &p, few: &p, x_unit: "s", y_unit: "", scale: Scale::Plain }.passes()
}

/// A number for a formula: `159.812u`, `-3.28412`, `1.2e-14`. Of one whose last place worth
/// writing is `step`, a digit more than that.
fn plain(v: f64, step: f64) -> String {
    let a = v.abs();
    if v == 0.0 || !v.is_finite() || a < 0.5 * step {
        return "0".into();
    }
    let digits = if step > 0.0 { (decade(v) - decade(step) + 2).clamp(1, 6) as usize } else { 6 };
    if (1e-12..1e12).contains(&a) { si_sig(v, "", digits, true).replace('\u{b5}', "u") } else { format!("{v:.*e}", digits - 1) }
}

/// The decade a number is in: -3 for 0.0047.
fn decade(v: f64) -> i32 {
    (v.abs().log10() + 1e-9).floor().clamp(-300.0, 300.0) as i32
}

impl Fit {
    pub fn get(&self, key: &str) -> Option<f64> {
        self.values.iter().find(|v| v.key == key).map(|v| v.value)
    }

    fn numbers(&self) -> Vec<f64> {
        self.values.iter().map(|v| v.value).collect()
    }

    /// The curve at `x`, were its values `p`.
    fn height(&self, x: f64, p: &[f64]) -> f64 {
        let p = |key: &str| self.values.iter().position(|v| v.key == key).map_or(0.0, |i| p[i]);
        let t = x - self.start.unwrap_or(0.0);
        match self.model {
            Model::Line => p("a") * x + p("b"),
            Model::Slope => p("a") * x.log10() + p("b"),
            Model::Parabola => (p("a") * x + p("b")) * x + p("c"),
            Model::Exponential if self.start.is_none() => p("A") * (x / p("k")).exp() + p("C"),
            Model::Exponential => p("V1") + (p("V0") - p("V1")) * (-t / p("tau")).exp(),
            Model::Sine => p("V0") + p("A") * (TAU * p("f") * x + p("phi").to_radians()).sin(),
            Model::Damped => p("V1") + p("A") * (-t / p("tau")).exp() * (TAU * p("f") * t + p("phi").to_radians()).cos(),
            m => {
                let two = matches!(m, Model::LowPass2 | Model::BandPass);
                let h = response(m, self.scale, x / p(if two { "f0" } else { "fc" }), p("Q"));
                match self.scale {
                    Scale::Plain => p("G0") * h,
                    Scale::Decibels => p("G0") + h,
                    Scale::Degrees => p("turn") + h,
                }
            }
        }
    }

    /// The value called `name`, which follows from the others, were those `p`.
    fn follows(&self, name: &str, p: &[f64]) -> f64 {
        let p = |key: &str| self.values.iter().position(|v| v.key == key).map_or(0.0, |i| p[i]);
        let zeta = || 1.0 / (TAU * p("f") * p("tau")).hypot(1.0);
        match (self.model, name) {
            // amperes over volts, or volts over amperes
            (Model::Line, _) if self.values.iter().any(|v| v.unit == "A/V") => 1.0 / p("a"),
            (Model::Line, _) => p("a"),
            (Model::Damped, "f_0") => p("f") / (1.0 - zeta() * zeta()).sqrt(),
            (Model::Damped, _) => zeta(),
            (Model::BandPass, _) => p("f0") / p("Q"),
            _ => 0.5 / p("Q"),
        }
    }

    /// Works out how far the scatter of the points leaves the values open, from how far the curve
    /// moves with each of them, and which of their digits are worth writing.
    fn weigh(&mut self, on: &Points, y_unit: &str) {
        // the most values a curve has
        const N: usize = 5;
        let own: Vec<usize> = (0..self.values.len()).filter(|&i| !self.values[i].key.is_empty() && self.values[i].key != "turn").collect();
        let now = self.numbers();
        let most = on.y.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let left: Vec<f64> = on.x.iter().zip(&on.y).map(|(x, y)| y - self.height(*x, &now)).collect();
        let sse: f64 = left.iter().map(|v| v * v).sum();
        let n = left.len();
        let step: Vec<f64> = own
            .iter()
            .map(|&i| match self.values[i].key.as_str() {
                "phi" => 1e-3,
                _ if now[i] == 0.0 => 1e-6 * most,
                _ => 1e-6 * now[i].abs(),
            })
            .collect();
        // the change of `of` with each value
        let change = |of: &dyn Fn(&[f64]) -> f64| -> [f64; N] {
            std::array::from_fn(|j| {
                let Some(&i) = own.get(j) else { return 0.0 };
                let mut p = now.clone();
                p[i] = now[i] + step[j];
                let up = of(&p);
                p[i] = now[i] - step[j];
                (up - of(&p)) / (2.0 * step[j])
            })
        };
        let mut errors = vec![0.0; self.values.len()];
        if own.len() <= N && n > own.len() && sse > 0.0 && sse.is_finite() {
            // noise that lasts from one sample to the next, or a curve that is not quite the
            // right one, tells less than as many independent points would
            let lasts = (left.windows(2).map(|w| w[0] * w[1]).sum::<f64>() / sse).clamp(0.0, 0.99);
            let var = sse / (n - own.len()) as f64 * (1.0 + lasts) / (1.0 - lasts);
            let few = Points::thin(&on.x, &on.y, 1000);
            let rows: Vec<[f64; N]> = few.x.iter().map(|&x| change(&|p| self.height(x, p))).collect();
            let size: [f64; N] = std::array::from_fn(|j| rows.iter().map(|r| r[j] * r[j]).sum::<f64>().sqrt());
            let share = n as f64 / rows.len() as f64;
            let a: [[f64; N]; N] = std::array::from_fn(|j| {
                std::array::from_fn(|k| match (j < own.len(), k < own.len()) {
                    (true, true) => share * rows.iter().map(|r| r[j] * r[k]).sum::<f64>() / (size[j] * size[k]),
                    _ => f64::from(u8::from(j == k)),
                })
            });
            let inverse: Vec<Option<[f64; N]>> = (0..N).map(|k| solve(a, std::array::from_fn(|j| f64::from(u8::from(j == k))))).collect();
            let varies = |j: usize, k: usize| inverse[k].map_or(f64::NAN, |c| c[j]) * var / (size[j] * size[k]);
            for (i, v) in self.values.iter().enumerate() {
                let e2: f64 = if let Some(j) = own.iter().position(|o| *o == i) {
                    varies(j, j)
                } else if v.key.is_empty() {
                    let g = change(&|p| self.follows(&v.name, p));
                    (0..own.len()).flat_map(|j| (0..own.len()).map(move |k| (j, k))).map(|(j, k)| g[j] * g[k] * varies(j, k)).sum()
                } else {
                    0.0
                };
                errors[i] = if e2.is_finite() && e2 > 0.0 { e2.sqrt() } else { 0.0 };
            }
        }
        let grows = self.model == Model::Exponential && self.start.is_none();
        for (v, error) in self.values.iter_mut().zip(errors) {
            v.error = error;
            // four digits, of volts beside the largest of them, and none the scatter hides
            let beside = v.unit == y_unit && most > 0.0 && !(grows && v.key == "A");
            let of = if beside { most } else { v.value };
            let four = if of == 0.0 { 0.0 } else { 10f64.powi(decade(of) - 3) };
            v.step = if error > 0.0 { four.max(10f64.powi(decade(error))) } else { four };
        }
    }

    /// Counts the time from `t0` on: the same curve with another first value.
    fn begin(&mut self, t0: f64) {
        let Some(old) = self.start else { return };
        let first = self.height(t0, &self.numbers());
        let (tau, f, later) = (self.get("tau").unwrap_or(f64::INFINITY), self.get("f").unwrap_or(0.0), t0 - old);
        for v in &mut self.values {
            match (self.model, v.key.as_str()) {
                (Model::Exponential, "V0") => v.value = first,
                (Model::Damped, "A") => v.value *= (-later / tau).exp(),
                (Model::Damped, "phi") => v.value = degrees((v.value + 360.0 * f * later).to_radians()),
                _ => {}
            }
        }
        self.start = Some(t0);
    }

    /// Lets a rise or a ringing fitted to the points from `a` to `b` begin at `start`. Returns
    /// where that is.
    pub fn begins(&mut self, x: &[f64], y: &[f64], (a, b): (usize, usize), start: Start, others: &[(&[f64], &[f64])], y_unit: &str) -> f64 {
        if self.start.is_none() || !matches!(self.model, Model::Exponential | Model::Damped) || a > b || b >= x.len() {
            return x.get(a).copied().unwrap_or(0.0);
        }
        let t0 = match start {
            Start::At(t0) => t0,
            Start::Corner(marked) => self.corner(x, y, (a, b), marked, others),
        };
        self.begin(t0);
        self.weigh(&Points::thin(&x[a..=b], &y[a..=b], REFINED), y_unit);
        t0
    }

    /// Where the curve leaves what was there before it, to a hundredth of its time constant: the
    /// fit keeps clear of the corner, but the points before `a` belong to the curve as far back as
    /// they lie on it. One of `others`, traces over the same time, that jumps there has set it off.
    /// A curve that runs already at the first point begins at `marked`.
    fn corner(&self, x: &[f64], y: &[f64], (a, b): (usize, usize), marked: Option<f64>, others: &[(&[f64], &[f64])]) -> f64 {
        let now = self.numbers();
        let at = |t: f64| self.height(t, &now);
        let (lo, hi) = y[a..=b].iter().filter(|v| v.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
        let far = (4.0 * self.rms).max(0.005 * (hi - lo));
        // back along the curve; a few points in a row off it end it, one alone is noise
        let (mut first, mut gone) = (a, 0);
        for k in (0..a).rev().filter(|k| y[*k].is_finite()) {
            if (y[k] - at(x[k])).abs() <= far {
                (first, gone) = (k, 0);
            } else {
                gone += 1;
                if gone == 3 {
                    break;
                }
            }
        }
        let quick = self.get("tau").unwrap_or(f64::INFINITY).min(self.get("f").map_or(f64::INFINITY, |f| 1.0 / f)).min(x[b] - x[a]);
        // what was there before goes on straight up to the corner: where it meets the curve, or
        // comes nearest to it
        let n = (0..first).rev().take_while(|k| x[first] - x[*k] <= 0.2 * quick).count().max(4).min(first);
        let line = (n >= 3).then(|| Points::thin(&x[first - n..first], &y[first - n..first], SEARCHED)).and_then(|p| p.weights(|t| [1.0, (t - x[first]) / quick]));
        let mut t0 = x[first];
        if let Some(([m, s], _)) = line {
            let gap = |t: f64| at(t) - m - s * (t - x[first]) / quick;
            let place = |k: usize| x[first] + (x[a] - x[first]) * k as f64 / 200.0;
            let nearest = (0..=200).map(place).min_by(|p, q| gap(*p).abs().total_cmp(&gap(*q).abs())).unwrap_or(t0);
            if let Some(k) = (0..200).find(|&k| gap(place(k)) * gap(place(k + 1)) <= 0.0) {
                let (mut p, mut q) = (place(k), place(k + 1));
                for _ in 0..40 {
                    let mid = (p + q) / 2.0;
                    if gap(p) * gap(mid) <= 0.0 { q = mid } else { p = mid }
                }
                t0 = (p + q) / 2.0;
            } else if gap(nearest).abs() <= far {
                t0 = nearest;
            }
        }
        // no finer than it can be told; beside the trigger, at the trigger
        let sample = (x[b] - x[a]) / (b - a).max(1) as f64;
        let near = (0.03 * quick).max(3.0 * sample);
        match (others.iter().find_map(|(x, y)| jump(x, y, t0, near)), marked) {
            (Some(edge), _) => t0 = edge,
            (None, Some(marked)) if line.is_none() => return marked,
            _ => {}
        }
        if t0.abs() < (0.02 * quick).max(1.01 * sample) {
            return 0.0;
        }
        let step = 10f64.powi(decade(0.02 * quick));
        (t0 / step).round() * step
    }

    /// The curve as a formula of `x`, the axis's name in it: its values first, to be changed by
    /// hand.
    pub fn formula(&self, x: &str) -> String {
        let since = self.since(x, "t0", " - ");
        let turn = if self.get("turn").is_some() { " + turn" } else { "" };
        let gain = |h: String| match self.scale {
            Scale::Plain => format!("G0/sqrt({h})"),
            _ => format!("G0 - 10*log10({h})"),
        };
        let phase = self.scale == Scale::Degrees;
        let body = match self.model {
            Model::Line => format!("a*{x} + b"),
            Model::Slope => format!("a*log10({x}) + b"),
            Model::Parabola => format!("a*{x}^2 + b*{x} + c"),
            Model::Exponential if self.start.is_none() => format!("A*exp({x}/k) + C"),
            Model::Exponential => format!("V1 + (V0 - V1)*exp(-{since}/tau)"),
            Model::Sine => format!("V0 + A*sin(2*pi*f*{x} + phi*pi/180)"),
            Model::Damped => format!("V1 + A*exp(-{since}/tau)*cos(2*pi*f*{since} + phi*pi/180)"),
            m if phase => format!("{}{turn}", phase_of(m, x)),
            Model::LowPass => gain(format!("1 + ({x}/fc)^2")),
            Model::HighPass => gain(format!("1 + (fc/{x})^2")),
            Model::LowPass2 => gain(format!("(1 - ({x}/f0)^2)^2 + ({x}/(Q*f0))^2")),
            Model::BandPass => gain(format!("1 + (Q*({x}/f0 - f0/{x}))^2")),
        };
        format!("{}\n{body}", self.given(|_| true))
    }

    /// The phase of a filter fitted to its gain, turned by `turn` degrees.
    pub fn phase_formula(&self, x: &str, turn: f64) -> String {
        let turned = if turn == 0.0 { String::new() } else { format!(" {} {}", if turn < 0.0 { '-' } else { '+' }, plain(turn.abs(), 0.0)) };
        format!("{}\n{}{turned}", self.given(|k| k != "G0"), phase_of(self.model, x))
    }

    /// The phase at `f` of a filter fitted to its gain.
    pub fn phase_at(&self, f: f64) -> Option<f64> {
        let f0 = self.get("fc").or(self.get("f0"))?;
        Some(response(self.model, Scale::Degrees, f / f0, self.get("Q").unwrap_or(1.0)))
    }

    /// Its values as the formula has them, each in one piece for a narrow field: `tau=160u; V0=0`.
    fn given(&self, which: impl Fn(&str) -> bool) -> String {
        // without noise to say how many digits they have, six
        let step = |v: &Value| if v.error > 0.0 { v.step } else { 0.0 };
        let mut out: Vec<String> = self.values.iter().filter(|v| !v.key.is_empty() && which(&v.key)).map(|v| format!("{}={}", v.key, plain(v.value, step(v)))).collect();
        out.extend(self.late().map(|t0| format!("t0={}", plain(t0, 0.0))));
        out.join("; ")
    }

    /// Where it starts, if not at 0.
    fn late(&self) -> Option<f64> {
        self.start.filter(|t0| *t0 != 0.0)
    }

    /// The time since the start: `t`, or `(t - t0)`.
    fn since(&self, x: &str, start: &str, minus: &str) -> String {
        if self.late().is_none() { x.to_string() } else { format!("({x}{minus}{start})") }
    }

    /// What kind of curve it is: "Low-pass fit".
    pub fn kind(&self) -> &'static str {
        match self.model {
            Model::Line => "Linear fit",
            Model::Slope => "Slope",
            Model::Parabola => "Quadratic fit",
            Model::Exponential => "Exponential fit",
            Model::Sine => "Sine fit",
            Model::Damped => "Damped sine fit",
            Model::LowPass | Model::LowPass2 => "Low-pass fit",
            Model::HighPass => "High-pass fit",
            Model::BandPass => "Band-pass fit",
        }
    }

    /// Whether the equation does without the value `key`: one that is added to the curve and comes
    /// to nothing, by its digits or by its standard error.
    fn leaves_out(&self, key: &str) -> bool {
        let added = match self.model {
            Model::Line | Model::Parabola => matches!(key, "b" | "c"),
            Model::Exponential => matches!(key, "V0" | "V1" | "C"),
            Model::Sine => matches!(key, "V0" | "phi"),
            Model::Damped => matches!(key, "V1" | "phi"),
            Model::Slope => false,
            _ => key == "G0" && self.scale == Scale::Decibels,
        };
        added && self.values.iter().any(|v| v.key == key && (v.is_nothing() || v.value.abs() <= v.error))
    }

    /// What a legend calls it: "Exponential fit, τ = 159.8 µs".
    pub fn title(&self) -> String {
        let kind = self.kind();
        match self.model {
            Model::Slope => return format!("{kind} {}", self.values.first().map(Value::number).unwrap_or_default()),
            Model::Parabola => return kind.into(),
            _ => {}
        }
        let told = if matches!(self.model, Model::LowPass2 | Model::BandPass) { 2 } else { 1 };
        let values: Vec<String> = self.values.iter().take(told).map(Value::text).collect();
        format!("{kind}, {}", values.join(", "))
    }

    /// The curve as a report has it, for the quantity `y` over `x`: without what comes to nothing,
    /// a charge from 0 V as V_∞·(1 − e^(−t/τ)).
    pub fn equation(&self, y: &str, x: &str) -> String {
        let name = |key: &str| self.values.iter().find(|v| v.key == key).map_or("", |v| v.name.as_str());
        let since = self.since(x, "t_0", " \u{2212} ");
        let (minus, dot) = ('\u{2212}', '\u{b7}');
        let none = |key: &str| self.leaves_out(key);
        // "V_0 + " before a term, " + b" after one
        let first = |key: &str| if none(key) { String::new() } else { format!("{} + ", name(key)) };
        let then = |key: &str, term: &str| if none(key) { String::new() } else { format!(" + {term}") };
        let gain = |h: String| match self.scale {
            Scale::Plain => format!("{} / \u{221a}({h})", name("G0")),
            _ if none("G0") => format!("{minus}10{dot}log_{{10}}({h})"),
            _ => format!("{} {minus} 10{dot}log_{{10}}({h})", name("G0")),
        };
        let phase = |h: &str| format!("{h}{}", if self.get("turn").is_some() { " + \u{3c6}_0" } else { "" });
        let degrees = self.scale == Scale::Degrees;
        let body = match self.model {
            Model::Line => format!("a{dot}{x}{}", then("b", "b")),
            Model::Slope => format!("a{dot}log_{{10}}({x}) + b"),
            Model::Parabola => format!("a{dot}{x}^2{}{}", then("b", &format!("b{dot}{x}")), then("c", "c")),
            Model::Exponential if self.start.is_none() => format!("A{dot}e^{{{x}/{}}}{}", name("k"), then("C", "C")),
            Model::Exponential => {
                let (a, b) = (name("V0"), name("V1"));
                let e = format!("e^{{{minus}{since}/\u{3c4}}}");
                match (none("V0"), none("V1")) {
                    (true, _) => format!("{b}{dot}(1 {minus} {e})"),
                    (_, true) => format!("{a}{dot}{e}"),
                    _ => format!("{b} + ({a} {minus} {b}){dot}{e}"),
                }
            }
            Model::Sine => format!("{}A{dot}sin(2\u{3c0}f{dot}{x}{})", first("V0"), then("phi", "\u{3c6}")),
            Model::Damped => format!("{}A{dot}e^{{{minus}{since}/\u{3c4}}}{dot}cos(2\u{3c0}f_d{dot}{since}{})", first("V1"), then("phi", "\u{3c6}")),
            Model::LowPass if degrees => phase(&format!("{minus}arctan(f/f_c)")),
            Model::HighPass if degrees => phase("arctan(f_c/f)"),
            Model::LowPass2 if degrees => phase(&format!("{minus}arctan(f/(Q{dot}f_0) / (1 {minus} (f/f_0)^2))")),
            Model::BandPass if degrees => phase(&format!("{minus}arctan(Q{dot}(f/f_0 {minus} f_0/f))")),
            Model::LowPass => gain("1 + (f/f_c)^2".into()),
            Model::HighPass => gain("1 + (f_c/f)^2".into()),
            Model::LowPass2 => gain(format!("(1 {minus} (f/f_0)^2)^2 + (f/(Q{dot}f_0))^2")),
            Model::BandPass => gain(format!("1 + Q^2{dot}(f/f_0 {minus} f_0/f)^2")),
        };
        format!("{y} = {body}")
    }

    /// The values its equation has, where it starts and how well it fits, each as a name and a
    /// number - with `errors`, and how far the points leave it open.
    pub fn told(&self, errors: bool) -> Vec<(String, String)> {
        self.values.iter().filter(|v| !self.leaves_out(&v.key)).map(|v| (v.name.clone(), v.told(errors))).chain(self.about()).collect()
    }

    /// The one of its values that is called `name`, in the equation or not.
    pub fn value_called(&self, name: &str, errors: bool) -> Option<String> {
        let value = self.values.iter().find(|v| v.name == name).map(|v| v.told(errors));
        value.or_else(|| self.about().into_iter().find(|(n, _)| n == name).map(|(_, v)| v))
    }

    /// Where it starts and how well it fits.
    pub fn about(&self) -> Vec<(String, String)> {
        let start = self.late().map(|t0| ("t_0".to_string(), typeset(&si_sig(t0, "s", 4, true))));
        start.into_iter().chain([("R^2".to_string(), self.quality())]).collect()
    }

    /// What else follows from it, for a line or two below its values.
    pub fn aside(&self) -> Option<String> {
        let of = |key: &str| self.values.iter().find(|v| v.key == key);
        // as many digits as the value it follows from has
        let like = |v: &Value, value: f64, unit: &str| {
            let digits = if v.step > 0.0 { (decade(v.value) - decade(v.step) + 1).clamp(1, 4) as usize } else { 4 };
            typeset(&si_sig(value, unit, digits, false))
        };
        match self.model {
            Model::Exponential => {
                let (tau, v0, v1) = (of("tau")?, of("V0")?, of("V1")?);
                let edge = if v1.value > v0.value { "Rise time (10-90 %)" } else { "Fall time (90-10 %)" };
                (tau.unit == "s")
                    .then(|| format!("f_c = 1/(2\u{3c0}\u{3c4}) = {}\n{edge} {}", like(tau, 1.0 / (TAU * tau.value), "Hz"), like(tau, 9f64.ln() * tau.value, "s")))
            }
            Model::Sine => of("f").map(|f| format!("Period {}", like(f, 1.0 / f.value, "s"))),
            Model::LowPass | Model::HighPass => of("fc").map(|f| format!("\u{3c4} = 1/(2\u{3c0}f_c) = {}", like(f, 1.0 / (TAU * f.value), "s"))),
            Model::Damped => self.values.iter().find(|v| v.name == "\u{3b6}").map(|z| format!("Q = 1/(2\u{3b6}) = {:.2}", 0.5 / z.value)),
            _ => None,
        }
    }

    /// R², with as many nines as it has.
    pub fn quality(&self) -> String {
        let left = 1.0 - self.r2;
        if left < 1e-9 {
            return "1".into();
        }
        let digits = if left > 1e-3 { 3 } else { (-left.max(1e-6).log10()).ceil() as usize + 1 };
        // never rounded up to 1
        let k = 10f64.powi(digits as i32);
        format!("{:.digits$}", (self.r2 * k).floor() / k)
    }
}

/// The phase of a filter over `x`.
fn phase_of(model: Model, x: &str) -> String {
    match model {
        Model::LowPass => format!("-atan({x}/fc)*180/pi"),
        Model::HighPass => format!("atan(fc/{x})*180/pi"),
        Model::LowPass2 => format!("-atan2({x}/(Q*f0), 1 - ({x}/f0)^2)*180/pi"),
        _ => format!("-atan(Q*({x}/f0 - f0/{x}))*180/pi"),
    }
}

impl Value {
    /// "τ = 159.8 µs", "Q = 1.60", "φ = 12.3°".
    pub fn text(&self) -> String {
        format!("{} = {}", self.name, self.number())
    }

    /// The value with the digits the points tell, four at most, as reports set it.
    pub fn number(&self) -> String {
        let places = |most: i32| {
            let n = if self.step > 0.0 { (-decade(self.step)).clamp(0, most) } else { most } as usize;
            fixed(self.value, n)
        };
        // three digits of one below 1, but no fewer places than `least`
        let small = |least: i32| (2 - decade(self.value)).clamp(least, 6);
        typeset(&match self.unit.as_str() {
            "\u{b0}" => format!("{}\u{b0}", places(1)),
            "dB" => format!("{}dB", places(2)),
            // (per hertz it is far below 1)
            u if u.starts_with("dB") => format!("{}{u}", places(small(2))),
            // a ratio takes no prefix, and so many per second neither
            "" if (1e-3..1e4).contains(&self.value.abs()) => places(small(0)),
            u if u.starts_with('/') => format!("{} {u}", places(small(0))),
            u if self.step > 0.0 => {
                let v = (self.value / self.step).round() * self.step;
                let digits = if v == 0.0 { 1 } else { (decade(v) - decade(self.step) + 1).clamp(1, 4) };
                si_sig(v, u, digits as usize, false)
            }
            u => si_sig(self.value, u, 4, false),
        })
    }

    /// 0 as it is written: "0 V", "0.0°".
    fn is_nothing(&self) -> bool {
        self.number().chars().filter(char::is_ascii_digit).all(|c| c == '0')
    }

    fn told(&self, error: bool) -> String {
        if error { self.with_error() } else { self.number() }
    }

    /// The value and its standard error, both to the error's first digit: "(160.2 ± 0.3) µs". To
    /// its second where the first is a 1.
    pub fn with_error(&self) -> String {
        if !(self.error > 1e-7 * self.value.abs() && self.error.is_finite()) {
            return self.number();
        }
        let bare = self.unit.is_empty() || self.unit == "\u{b0}" || self.unit.starts_with("dB") || self.unit.starts_with('/');
        let (scale, prefix) = if bare { (1.0, "") } else { prefix_for(self.value.abs().max(self.error), 1.0, &self.unit) };
        let e = self.error / scale;
        let first = decade(e);
        let n = (if e / 10f64.powi(first) < 1.95 { 1 - first } else { -first }).clamp(0, 7) as usize;
        let both = format!("{} \u{b1} {}", fixed(self.value / scale, n), fixed(e, n));
        // the unit is that of both
        typeset(&match self.unit.as_str() {
            "" => both,
            "\u{b0}" => format!("({both})\u{b0}"),
            u => format!("({both}) {prefix}{u}"),
        })
    }
}

/// Where `y` goes from one of its levels to the other, if it does within `near` of `at`.
fn jump(x: &[f64], y: &[f64], at: f64, near: f64) -> Option<f64> {
    let n = x.len().min(y.len());
    let (lo, hi) = y[..n].iter().filter(|v| v.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
    // a sample more on both sides
    let from = x[..n].partition_point(|v| *v < at - near).saturating_sub(1);
    let to = (x[..n].partition_point(|v| *v <= at + near) + 1).min(n);
    let (a, b) = (*y.get(from)?, *y[..to].last()?);
    if to < from + 2 || (b - a).abs().is_nan() || (b - a).abs() < 0.6 * (hi - lo) {
        return None;
    }
    let mid = (a + b) / 2.0;
    let k = (from + 1..to).find(|&k| (y[k - 1] - mid) * (y[k] - mid) <= 0.0 && y[k] != y[k - 1])?;
    Some(x[k - 1] + (x[k] - x[k - 1]) * (mid - y[k - 1]) / (y[k] - y[k - 1]))
}

/// `v` with `n` digits after the point, and no "-0.0".
fn fixed(v: f64, n: usize) -> String {
    let v = if v.abs() < 0.5 * 10f64.powi(-(n as i32)) { 0.0 } else { v };
    format!("{v:.n$}")
}

// --- the part to fit ---------------------------------------------------------------------------

/// A place where values turn round: the last of their highest (or lowest), and the last near it
/// before they go the other way.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    at: usize,
    leaves: usize,
}

/// Where `y` turns by more than `by`.
fn turns(y: &[f64], by: f64) -> Vec<Turn> {
    let mut out: Vec<Turn> = Vec::new();
    let Some(first) = y.iter().position(|v| v.is_finite()) else { return out };
    let (mut hi, mut lo) = (first, first);
    // rising, falling, or not known yet
    let mut up: Option<bool> = None;
    let turn = |at: usize, now: usize| {
        let near = 0.12 * by;
        let leaves = (at..=now).rev().find(|&i| (y[i] - y[at]).abs() <= near).unwrap_or(at);
        Turn { at, leaves }
    };
    for (i, v) in y.iter().enumerate().skip(first) {
        if !v.is_finite() {
            continue;
        }
        if up != Some(false) && *v >= y[hi] {
            hi = i;
        }
        if up != Some(true) && *v <= y[lo] {
            lo = i;
        }
        if up != Some(false) && *v < y[hi] - by {
            out.push(turn(hi, i));
            (up, lo) = (Some(false), i);
        } else if up != Some(true) && *v > y[lo] + by {
            out.push(turn(lo, i));
            (up, hi) = (Some(true), i);
        }
    }
    out
}

/// The part of a record to fit `model` to where none was marked: for an exponential one rise or
/// fall, for a ringing what follows its first peak - those nearest to `near` - and all of it for
/// the others. As places in `x` and `y`, both included.
pub fn part(model: Model, x: &[f64], y: &[f64], near: f64) -> (usize, usize) {
    let n = x.len().min(y.len());
    let all = (0, n.saturating_sub(1));
    let (lo, hi) = y[..n].iter().filter(|v| v.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
    let swing = hi - lo;
    let moves = swing > 0.0;
    if n < 16 || !moves {
        return all;
    }
    let far = |&(a, b): &(usize, usize)| ((x[a] + x[b]) / 2.0 - near).abs();
    match model {
        Model::Exponential => {
            let t = turns(&y[..n], 0.5 * swing);
            // from where one turn leaves to the next turn; the last one goes on to the end
            let whole: Vec<(usize, usize)> = t.windows(2).map(|w| (w[0].leaves, w[1].at)).filter(|(a, b)| b - a >= 8).collect();
            let last = t.last().map(|t| (t.leaves, n - 1)).filter(|(a, b)| b - a >= 8);
            whole.into_iter().min_by(|a, b| far(a).total_cmp(&far(b))).or(last).unwrap_or(all)
        }
        Model::Damped => {
            let mut t: Vec<usize> = turns(&y[..n], 0.06 * swing).iter().map(|t| t.at).collect();
            // where the values go after the last turn counts as one more
            if let Some(&last) = t.last() {
                let from = y[last];
                t.extend((last + 1..n).filter(|&i| y[i].is_finite()).max_by(|&i, &j| (y[i] - from).abs().total_cmp(&(y[j] - from).abs())));
            }
            let size = |k: usize| (y[t[k + 1]] - y[t[k]]).abs();
            // swings that get smaller, up to the next large one
            let mut runs: Vec<(usize, usize)> = Vec::new();
            let mut k = 0;
            while k + 1 < t.len() {
                let mut end = k;
                while end + 2 < t.len() && size(end + 1) < size(end) {
                    end += 1;
                }
                if end >= k + 2 {
                    let stop = if end + 2 < t.len() {
                        // a new edge ends it: the last place within its last swing before that
                        let (a, b) = (y[t[end]].min(y[t[end + 1]]), y[t[end]].max(y[t[end + 1]]));
                        (t[end + 1]..=t[end + 2]).rev().find(|&i| y[i] >= a && y[i] <= b).unwrap_or(t[end + 1])
                    } else {
                        n - 1
                    };
                    runs.push((t[k + 1], stop));
                }
                k = end + 1;
            }
            runs.into_iter().filter(|(a, b)| b - a >= 12).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(all)
        }
        _ => all,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::Formula;

    /// A repeatable noise of about `size`.
    fn noise(k: usize, size: f64) -> f64 {
        let r = (k as f64 * 12.9898).sin() * 43_758.545_3;
        (r - r.floor() - 0.5) * 2.0 * size
    }

    fn over(x0: f64, x1: f64, n: usize) -> Vec<f64> {
        (0..n).map(|k| x0 + (x1 - x0) * k as f64 / (n - 1) as f64).collect()
    }

    fn decades(x0: f64, x1: f64, n: usize) -> Vec<f64> {
        (0..n).map(|k| x0 * (x1 / x0).powf(k as f64 / (n - 1) as f64)).collect()
    }

    fn near(a: f64, b: f64, part: f64) -> bool {
        (a - b).abs() <= part * b.abs()
    }

    /// The formula says what the points are.
    fn agrees(fit: &Fit, var: &str, x: &[f64], y: &[f64], within: f64) {
        let text = fit.formula(var);
        let f = Formula::parse(&text, &[var]).unwrap_or_else(|e| panic!("{text}: {e}"));
        for (x, y) in x.iter().zip(y) {
            let v = f.eval(&[*x], &mut Vec::new());
            assert!((v - y).abs() <= within, "{text} at {x}: {v}, not {y}");
        }
    }

    #[test]
    fn a_line_and_a_parabola() {
        let x = over(-2e-3, 5e-3, 200);
        let y: Vec<f64> = x.iter().map(|t| 1200.0 * t - 0.4).collect();
        let f = fit(Model::Line, &x, &y, "s", "V").unwrap();
        assert!(near(f.get("a").unwrap(), 1200.0, 1e-9) && near(f.get("b").unwrap(), -0.4, 1e-9) && f.r2 > 0.999_999);
        assert_eq!(f.values[0].unit, "V/s");
        agrees(&f, "t", &x, &y, 1e-5);
        let y: Vec<f64> = x.iter().map(|t| 3e5 * t * t - 200.0 * t + 1.0).collect();
        let f = fit(Model::Parabola, &x, &y, "s", "V").unwrap();
        assert!(near(f.get("a").unwrap(), 3e5, 1e-6) && near(f.get("b").unwrap(), -200.0, 1e-6) && near(f.get("c").unwrap(), 1.0, 1e-6));
        agrees(&f, "t", &x, &y, 1e-4);
        // a resistor's characteristic gives its resistance, either way round
        let v = over(-5.0, 5.0, 40);
        let i: Vec<f64> = v.iter().enumerate().map(|(k, v)| v / 1500.0 + noise(k, 2e-5)).collect();
        let r = |f: Fit| f.values[0].clone();
        let a = r(fit(Model::Line, &v, &i, "V", "A").unwrap());
        assert!(a.name == "R" && near(a.value, 1500.0, 0.01), "{a:?}");
        let mut order: Vec<usize> = (0..i.len()).collect();
        order.sort_by(|a, b| i[*a].total_cmp(&i[*b]));
        let (is, vs): (Vec<f64>, Vec<f64>) = order.iter().map(|&k| (i[k], v[k])).unzip();
        let b = r(fit(Model::Line, &is, &vs, "A", "V").unwrap());
        assert!(b.name == "R" && near(b.value, 1500.0, 0.01), "{b:?}");
        // a level is a line too
        assert!(fit(Model::Line, &x, &vec![2.0; x.len()], "s", "V").is_ok());
        assert!(fit(Model::Line, &[1.0], &[1.0], "s", "V").is_err() && fit(Model::Line, &[1.0, 1.0], &[1.0, 2.0], "s", "V").is_err());
    }

    #[test]
    fn a_time_constant_from_eight_bits() {
        // a charge as the scope records it: 25 levels a division, a little noise
        for (tau, v0, v1, start) in [(160e-6, 0.04, 3.28, 0.0), (2.2e-3, 3.3, 0.0, 1.5e-3), (47e-9, -1.0, 1.0, -30e-9)] {
            let x = over(start, start + 3.0 * tau, 500);
            let clean: Vec<f64> = x.iter().map(|t| v1 + (v0 - v1) * (-(t - start) / tau).exp()).collect();
            let y: Vec<f64> = clean.iter().enumerate().map(|(k, v)| ((v + noise(k, 0.02)) / 0.04).round() * 0.04).collect();
            let f = fit(Model::Exponential, &x, &y, "s", "V").unwrap();
            assert!(near(f.get("tau").unwrap(), tau, 0.02), "{:?}", f.values);
            assert!((f.get("V0").unwrap() - v0).abs() < 0.03 && (f.get("V1").unwrap() - v1).abs() < 0.03, "{:?}", f.values);
            assert!(f.r2 > 0.998 && f.rms < 0.03);
            agrees(&f, "t", &x, &clean, 0.04);
        }
        // a straight piece has no time constant to tell
        let x = over(0.0, 1.0, 100);
        assert!(fit(Model::Exponential, &x, &x, "s", "V").unwrap_err().contains("line"));
        assert!(fit(Model::Exponential, &x, &vec![1.0; 100], "s", "V").is_err());
    }

    #[test]
    fn a_diode_grows() {
        // 1N4148: a few nA, n Vt = 48 mV
        let x = over(0.3, 0.75, 60);
        let y: Vec<f64> = x.iter().map(|v| 2.5e-9 * ((v / 0.048).exp() - 1.0)).collect();
        let f = fit(Model::Exponential, &x, &y, "V", "A").unwrap();
        assert!(near(f.get("k").unwrap(), 0.048, 1e-3) && near(f.get("A").unwrap(), 2.5e-9, 0.02), "{:?}", f.values);
        assert_eq!(f.values[0].name, "V_0");
        agrees(&f, "x", &x, &y, 1e-5);
        // its current at 0 V is nothing beside the others, but not nothing: also with noise on it
        // and with more current than that
        let x = over(0.3, 0.85, 60);
        let y: Vec<f64> = x.iter().enumerate().map(|(k, v)| 2.5e-9 * ((v / 0.048).exp() - 1.0) * (1.0 + noise(k, 0.01))).collect();
        let f = fit(Model::Exponential, &x, &y, "V", "A").unwrap();
        let a = f.values.iter().find(|v| v.key == "A").unwrap();
        assert!(near(a.value, 2.5e-9, 0.2) && a.error > 1e-12 && a.error < 1e-9 && a.number().ends_with("nA"), "{a:?} {}", a.number());
        agrees(&f, "x", &x, &y, 0.015 * y[59]);
    }

    #[test]
    fn a_sine_of_few_periods_and_of_many() {
        for (freq, periods, phase) in [(1e3, 0.7, 20.0), (1e3, 3.3, -75.0), (50.0, 42.0, 160.0), (1e6, 900.0, 5.0)] {
            let x = over(-0.3 * periods / freq, 0.7 * periods / freq, 8000);
            let clean: Vec<f64> = x.iter().map(|t| 0.5 + 1.6 * (TAU * freq * t + f64::to_radians(phase)).sin()).collect();
            let y: Vec<f64> = clean.iter().enumerate().map(|(k, v)| ((v + noise(k, 0.03)) / 0.04).round() * 0.04).collect();
            let f = fit(Model::Sine, &x, &y, "s", "V").unwrap();
            assert!(near(f.get("f").unwrap(), freq, 0.004), "{periods}: {:?}", f.values);
            assert!(
                near(f.get("A").unwrap(), 1.6, 0.02) && (f.get("V0").unwrap() - 0.5).abs() < 0.02 && (f.get("phi").unwrap() - phase).abs() < 1.5,
                "{periods}: {:?}",
                f.values
            );
            agrees(&f, "t", &x, &clean, 0.05);
        }
        // a square wave is no sine, but close to its first harmonic; over five periods the best
        // one is at 993.5 Hz (checked by trying every frequency)
        let x = over(0.0, 5e-3, 2000);
        let y: Vec<f64> = x.iter().map(|t| if (t * 1e3).fract() < 0.5 { 1.0 } else { -1.0 }).collect();
        let f = fit(Model::Sine, &x, &y, "s", "V").unwrap();
        assert!((f.get("f").unwrap() - 993.5).abs() < 0.5 && near(f.get("A").unwrap(), 4.0 / PI, 0.01), "{:?}", f.values);
        let n: Vec<f64> = (0..2000).map(|k| noise(k, 1.0)).collect();
        assert!(fit(Model::Sine, &x, &n, "s", "V").unwrap_err().contains("no sine"));
    }

    #[test]
    fn a_ringing_gives_its_damping() {
        let (freq, tau) = (10e3, 180e-6);
        let x = over(20e-6, 1e-3, 1500);
        let clean: Vec<f64> = x.iter().map(|t| 3.3 - 2.0 * (-(t - 20e-6) / tau).exp() * (TAU * freq * (t - 20e-6) + 0.6).cos()).collect();
        let y: Vec<f64> = clean.iter().enumerate().map(|(k, v)| ((v + noise(k, 0.03)) / 0.08).round() * 0.08).collect();
        let f = fit(Model::Damped, &x, &y, "s", "V").unwrap();
        assert!(near(f.get("f").unwrap(), freq, 0.005) && near(f.get("tau").unwrap(), tau, 0.03) && near(f.get("V1").unwrap(), 3.3, 0.01), "{:?}", f.values);
        let zeta = f.values.iter().find(|v| v.name == "\u{3b6}").unwrap().value;
        assert!(near(zeta, 1.0 / (TAU * freq * tau).hypot(1.0), 0.03));
        agrees(&f, "t", &x, &clean, 0.05);
    }

    #[test]
    fn filters_from_their_gain_and_phase() {
        let x = decades(20.0, 200e3, 41);
        for (model, f0, q, gain) in [
            (Model::LowPass, 995.0, 1.0, -0.4),
            (Model::HighPass, 3200.0, 1.0, 6.0),
            (Model::LowPass2, 5030.0, 1.6, 0.0),
            (Model::LowPass2, 2000.0, 0.45, 12.0),
            (Model::BandPass, 1500.0, 4.2, -3.0),
        ] {
            let key = if matches!(model, Model::LowPass | Model::HighPass) { "fc" } else { "f0" };
            let ideal = |scale, x: f64| response(model, scale, x / f0, q);
            let noisy: Vec<f64> = x.iter().enumerate().map(|(k, x)| gain + ideal(Scale::Decibels, *x) + noise(k, 0.15)).collect();
            let f = fit(model, &x, &noisy, "Hz", "dB").unwrap();
            assert!(near(f.get(key).unwrap(), f0, 0.03) && (f.get("G0").unwrap() - gain).abs() < 0.2, "{model:?}: {:?}", f.values);
            if key == "f0" {
                assert!(near(f.get("Q").unwrap(), q, 0.05), "{model:?}: {:?}", f.values);
            }
            let clean: Vec<f64> = x.iter().map(|x| gain + ideal(Scale::Decibels, *x)).collect();
            agrees(&f, "f", &x, &clean, 0.6);
            // its phase goes with it
            let g = Formula::parse(&f.phase_formula("f", 0.0), &["f"]).unwrap();
            for x in &x {
                let (told, is) = (g.eval(&[*x], &mut Vec::new()), ideal(Scale::Degrees, *x));
                // the formula has six digits of each value
                assert!((told - is).abs() < 3.0 && (told - f.phase_at(*x).unwrap()).abs() < 0.01, "{model:?} at {x}: {told}, not {is}");
            }
            // from the phase alone, also of an inverting stage
            for turn in [0.0, 180.0] {
                let phase: Vec<f64> = x.iter().enumerate().map(|(k, x)| turn + ideal(Scale::Degrees, *x) + noise(k, 0.8)).collect();
                let f = fit(model, &x, &phase, "Hz", "\u{b0}").unwrap();
                assert!(near(f.get(key).unwrap(), f0, 0.04), "{model:?} turned {turn}: {:?}", f.values);
                agrees(&f, "f", &x, &phase, 3.0);
            }
            // and as a plain ratio
            let ratio: Vec<f64> = x.iter().map(|x| 2.0 * ideal(Scale::Plain, *x)).collect();
            let f = fit(model, &x, &ratio, "Hz", "").unwrap();
            assert!(near(f.get(key).unwrap(), f0, 1e-3) && near(f.get("G0").unwrap(), 2.0, 1e-3), "{model:?}: {:?}", f.values);
            agrees(&f, "f", &x, &ratio, 1e-3);
        }
        // a corner far beyond the last point is not told
        let flat: Vec<f64> = x.iter().map(|x| -10.0 * (1.0 + (x / 1e9).powi(2)).log10()).collect();
        assert!(fit(Model::LowPass, &x, &flat, "Hz", "dB").is_err());
    }

    #[test]
    fn the_roll_off_of_a_filter() {
        // of the second order, two decades above its corner
        let x = decades(1e5, 1e6, 12);
        let y: Vec<f64> = x.iter().enumerate().map(|(k, x)| response(Model::LowPass2, Scale::Decibels, x / 1e3, 0.7) + noise(k, 0.1)).collect();
        let f = fit(Model::Slope, &x, &y, "Hz", "dB").unwrap();
        assert!((f.get("a").unwrap() + 40.0).abs() < 0.3, "{:?}", f.values);
        assert!(f.title().starts_with("Slope \u{2212}") && f.title().ends_with(" dB/decade"), "{}", f.title());
        agrees(&f, "f", &x, &y, 0.3);
    }

    #[test]
    fn equations_are_in_the_fonts() {
        use crate::fonts::{Font, covers};
        let lines = |f: &Fit| [f.equation("CH1", "t")].into_iter().chain(f.told(false).into_iter().map(|(n, v)| format!("{n} = {v}"))).collect::<Vec<_>>();
        let t = over(1e-3, 3e-3, 400);
        let ring: Vec<f64> = t.iter().map(|t| 1.0 + (-(t - 1e-3) / 5e-4).exp() * (TAU * 4e3 * t).cos()).collect();
        let rise: Vec<f64> = t.iter().map(|t| 1.0 - (-(t - 1e-3) / 5e-4).exp()).collect();
        let hz = decades(10.0, 1e5, 60);
        let gain: Vec<f64> = hz.iter().map(|x| response(Model::BandPass, Scale::Decibels, x / 1e3, 2.0)).collect();
        let mut all = lines(&fit(Model::Damped, &t, &ring, "s", "V").unwrap());
        all.extend(lines(&fit(Model::Exponential, &t, &rise, "s", "V").unwrap()));
        for m in [Model::BandPass, Model::Slope] {
            all.extend(lines(&fit(m, &hz, &gain, "Hz", "dB").unwrap()));
        }
        for c in all.join("").chars() {
            for f in [Font::Regular, Font::Medium] {
                assert!(covers(f, c) || covers(f.fallback(), c), "{c} ({:x}) in {f:?}", c as u32);
            }
        }
    }

    #[test]
    fn one_rise_of_a_square_wave_through_a_filter() {
        // 1 kHz through 160 µs, as the demo has it
        let (tau, half) = (160e-6, 0.5e-3);
        let x = over(-1.5e-3, 1.6e-3, 3850);
        let mut v = 1.6;
        let mut y = Vec::new();
        for (k, t) in x.iter().enumerate() {
            let target = if (t / (2.0 * half)).rem_euclid(1.0) < 0.5 { 3.3 } else { 0.0 };
            v += (target - v) * (1.0 - (-(x[1] - x[0]) / tau).exp());
            y.push(((v + noise(k, 0.02)) / 0.04).round() * 0.04);
        }
        for near_to in [0.25e-3, -0.2e-3] {
            let (a, b) = part(Model::Exponential, &x, &y, near_to);
            assert!((x[b] - x[a] - half).abs() < 0.12 * half, "{} to {}", x[a], x[b]);
            assert!(x[a] <= near_to && near_to <= x[b]);
            let f = fit(Model::Exponential, &x[a..=b], &y[a..=b], "s", "V").unwrap();
            assert!(near(f.get("tau").unwrap(), tau, 0.03), "{:?}", f.values);
        }
        // a single charge after a level: from where it starts to the end
        let y: Vec<f64> = x.iter().enumerate().map(|(k, t)| noise(k, 0.02) + if *t < 0.0 { 0.0 } else { 3.3 * (1.0 - (-t / tau).exp()) }).collect();
        let (a, b) = part(Model::Exponential, &x, &y, 0.0);
        assert!(x[a].abs() < 0.12 * tau && b == x.len() - 1, "{} to {}", x[a], x[b]);
        let f = fit(Model::Exponential, &x[a..=b], &y[a..=b], "s", "V").unwrap();
        assert!(near(f.get("tau").unwrap(), tau, 0.03), "{:?}", f.values);
        // the others take in all
        assert_eq!(part(Model::Sine, &x, &y, 0.0), (0, x.len() - 1));
    }

    #[test]
    fn the_ringing_after_a_step() {
        let (freq, tau) = (8e3, 150e-6);
        let x = over(-0.4e-3, 1.0e-3, 2800);
        let y: Vec<f64> = x
            .iter()
            .enumerate()
            .map(|(k, t)| {
                noise(k, 0.02) + if *t < 0.0 { 0.0 } else { 3.3 * (1.0 - (-t / tau).exp() * ((TAU * freq * t).cos() + (TAU * freq * t).sin() / (TAU * freq * tau))) }
            })
            .collect();
        let (a, b) = part(Model::Damped, &x, &y, 0.2e-3);
        assert!((x[a] - 0.5 / freq).abs() < 0.1 / freq && b == x.len() - 1, "{} to {}", x[a], x[b]);
        let f = fit(Model::Damped, &x[a..=b], &y[a..=b], "s", "V").unwrap();
        assert!(near(f.get("f").unwrap(), freq, 0.01) && near(f.get("tau").unwrap(), tau, 0.04), "{:?}", f.values);
        // an edge that comes back ends it
        let twice: Vec<f64> = y.iter().enumerate().map(|(k, v)| if x[k] > 0.7e-3 { 0.0 } else { *v }).collect();
        let (_, b) = part(Model::Damped, &x, &twice, 0.2e-3);
        assert!((x[b] - 0.7e-3).abs() < 0.05e-3, "{}", x[b]);
    }

    /// How far values scatter: their standard deviation.
    fn scatter(v: &[f64]) -> f64 {
        let m = v.iter().sum::<f64>() / v.len() as f64;
        (v.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt()
    }

    #[test]
    fn the_standard_error_is_how_far_repeated_measurements_scatter() {
        // the same curve under 30 different noises, some of it lasting from sample to sample
        const RUNS: usize = 30;
        let t = over(0.0, 600e-6, 200);
        let hz = decades(20.0, 200e3, 50);
        // the model, where it is measured and in what, the noise, how much of that lasts, and what
        // is measured
        type Case<'a> = (Model, &'a [f64], &'a str, f64, f64, Box<dyn Fn(f64) -> f64>);
        let cases: [Case; 6] = [
            (Model::Exponential, &t, "V", 0.03, 0.0, Box::new(|t: f64| 3.3 * (1.0 - (-t / 160e-6).exp()))),
            (Model::Exponential, &t, "V", 0.03, 0.7, Box::new(|t: f64| 3.3 * (1.0 - (-t / 160e-6).exp()))),
            (Model::Sine, &t, "V", 0.05, 0.0, Box::new(|t: f64| 0.4 + 1.5 * (TAU * 4e3 * t + 0.5).sin())),
            (Model::Damped, &t, "V", 0.03, 0.0, Box::new(|t: f64| 2.0 + 1.5 * (-t / 200e-6).exp() * (TAU * 9e3 * t + 0.5).cos())),
            (Model::LowPass2, &hz, "dB", 0.2, 0.0, Box::new(|f: f64| -1.0 + response(Model::LowPass2, Scale::Decibels, f / 5e3, 1.6))),
            (Model::Line, &t, "V", 0.03, 0.0, Box::new(|t: f64| 900.0 * t - 0.2)),
        ];
        for (n, (model, x, unit, size, lasts, clean)) in cases.iter().enumerate() {
            let x_unit = if *unit == "dB" { "Hz" } else { "s" };
            let fits: Vec<Fit> = (0..RUNS)
                .map(|run| {
                    let mut e = 0.0;
                    let y: Vec<f64> = x
                        .iter()
                        .enumerate()
                        .map(|(k, x)| {
                            e = lasts * e + noise(7919 * run + k + 31 * n, *size);
                            clean(*x) + e
                        })
                        .collect();
                    fit(*model, x, &y, x_unit, unit).unwrap()
                })
                .collect();
            for i in 0..fits[0].values.len() {
                let is = scatter(&fits.iter().map(|f| f.values[i].value).collect::<Vec<_>>());
                let told = fits.iter().map(|f| f.values[i].error).sum::<f64>() / RUNS as f64;
                assert!(told / is > 0.6 && told / is < 1.65, "{model:?} {} ({lasts}): {told:.3e} told, {is:.3e} seen", fits[0].values[i].name);
            }
        }
    }

    #[test]
    fn what_follows_from_the_values_agrees_with_them() {
        let t = over(0.0, 1e-3, 500);
        let ring: Vec<f64> = t.iter().map(|t| 1.0 + (-t / 2e-4).exp() * (TAU * 4e3 * t).cos()).collect();
        let hz = decades(10.0, 1e5, 60);
        let band: Vec<f64> = hz.iter().map(|x| response(Model::BandPass, Scale::Decibels, x / 1e3, 2.0)).collect();
        let low: Vec<f64> = hz.iter().map(|x| response(Model::LowPass2, Scale::Decibels, x / 1e3, 2.0)).collect();
        let v = over(-5.0, 5.0, 40);
        let i: Vec<f64> = v.iter().map(|v| v / 1500.0).collect();
        for f in [
            fit(Model::Damped, &t, &ring, "s", "V").unwrap(),
            fit(Model::BandPass, &hz, &band, "Hz", "dB").unwrap(),
            fit(Model::LowPass2, &hz, &low, "Hz", "dB").unwrap(),
            fit(Model::Line, &v, &i, "V", "A").unwrap(),
            fit(Model::Line, &i, &v, "A", "V").unwrap(),
        ] {
            assert!(f.values.iter().any(|v| v.key.is_empty()));
            for v in f.values.iter().filter(|v| v.key.is_empty()) {
                assert!(near(f.follows(&v.name, &f.numbers()), v.value, 1e-9), "{:?} {}", f.model, v.name);
            }
        }
    }

    #[test]
    fn a_curve_begins_at_the_corner() {
        let (tau, dt) = (160e-6, 0.5e-6);
        let x: Vec<f64> = (0..4000).map(|k| -1e-3 + k as f64 * dt).collect();
        let bits = |k: usize, v: f64| ((v + noise(k, 0.02)) / 0.04).round() * 0.04;
        let begins = |model: Model, y: &[f64], near: f64| {
            let (a, b) = part(model, &x, y, near);
            let mut f = fit(model, &x[a..=b], &y[a..=b], "s", "V").unwrap();
            let t0 = f.begins(&x, y, (a, b), Start::Corner(None), &[], "V");
            (t0, f)
        };
        // a square wave behind a filter: out of the rise before it, and at the trigger
        let mut v = 0.14;
        let mut square = Vec::new();
        for (k, t) in x.iter().enumerate() {
            v += ((if (t * 1e3).rem_euclid(1.0) < 0.5 { 3.3 } else { 0.0 }) - v) * (1.0 - (-dt / tau).exp());
            square.push(bits(k, v));
        }
        let (t0, f) = begins(Model::Exponential, &square, -0.3e-3);
        assert!((t0 + 0.5e-3).abs() < 2.1e-6, "{t0}");
        // (where the other exponential has got to by then)
        assert!((f.get("V0").unwrap() - 3.3 / (1.0 + (-0.5e-3 / tau).exp())).abs() < 0.03, "{:?}", f.values);
        assert_eq!(begins(Model::Exponential, &square, 0.2e-3).0, 0.0);
        // a step after a level, some time after the trigger
        let step: Vec<f64> = x.iter().enumerate().map(|(k, t)| bits(k, if *t < 0.2e-3 { 1.0 } else { 1.0 + 2.0 * (1.0 - (-(t - 0.2e-3) / tau).exp()) })).collect();
        let (t0, f) = begins(Model::Exponential, &step, 0.4e-3);
        assert!((t0 - 0.2e-3).abs() < 4.1e-6 && (f.get("V0").unwrap() - 1.0).abs() < 0.05, "{t0} {:?}", f.values);
        // the output of a high-pass: a jump, then the decay
        let jump: Vec<f64> = x.iter().enumerate().map(|(k, t)| bits(k, if *t < 0.2e-3 { 0.0 } else { 3.3 * (-(t - 0.2e-3) / tau).exp() })).collect();
        let (t0, f) = begins(Model::Exponential, &jump, 0.4e-3);
        assert!((t0 - 0.2e-3).abs() < 2.1e-6 && (f.get("V0").unwrap() - 3.3).abs() < 0.06, "{t0} {:?}", f.values);
        // the whole answer of an RLC circuit to a step is the ringing, not what follows its first peak
        let (w, a) = (TAU * 5e3, 1.0 / 200e-6);
        let rlc: Vec<f64> =
            x.iter().enumerate().map(|(k, t)| bits(k, if *t < 0.0 { 0.0 } else { 3.3 * (1.0 - (-a * t).exp() * ((w * t).cos() + a / w * (w * t).sin())) })).collect();
        let (t0, f) = begins(Model::Damped, &rlc, 0.3e-3);
        assert_eq!(t0, 0.0);
        let phase = f.get("phi").unwrap();
        assert!(
            (phase.abs() - (180.0 - (a / w).atan().to_degrees())).abs() < 2.0 && near(f.get("A").unwrap(), 3.3 * (1.0 + (a / w).powi(2)).sqrt(), 0.03),
            "{:?}",
            f.values
        );
        // the same curve still
        let f2 = Formula::parse(&f.formula("t"), &["t"]).unwrap();
        for k in (2000..4000).step_by(13) {
            assert!((f2.eval(&[x[k]], &mut Vec::new()) - rlc[k]).abs() < 0.1, "at {}", x[k]);
        }
    }

    #[test]
    fn values_have_the_digits_the_points_tell() {
        let v = |value: f64, error: f64, unit: &str| {
            let four = 10f64.powi(decade(value) - 3);
            Value { key: "a".into(), name: "a".into(), value, unit: unit.into(), error, step: if error > 0.0 { four.max(10f64.powi(decade(error))) } else { four } }
        };
        for (value, error, unit, short, long) in [
            (160.21e-6, 0.31e-6, "s", "160.2 \u{b5}s", "(160.2 \u{b1} 0.3) \u{b5}s"),
            (160.21e-6, 0.012e-6, "s", "160.2 \u{b5}s", "(160.210 \u{b1} 0.012) \u{b5}s"),
            (160.21e-6, 4.2e-6, "s", "160 \u{b5}s", "(160 \u{b1} 4) \u{b5}s"),
            (4970.6, 3.4, "Hz", "4.971 kHz", "(4.971 \u{b1} 0.003) kHz"),
            (-0.013, 0.02, "dB", "\u{2212}0.01 dB", "(\u{2212}0.01 \u{b1} 0.02) dB"),
            (-20.03, 0.4, "dB", "\u{2212}20.0 dB", "(\u{2212}20.0 \u{b1} 0.4) dB"),
            (-39.914, 0.03, "dB/decade", "\u{2212}39.91 dB/decade", "(\u{2212}39.91 \u{b1} 0.03) dB/decade"),
            (-0.004_21, 2e-5, "dB/Hz", "\u{2212}0.00421 dB/Hz", "(\u{2212}0.00421 \u{b1} 0.00002) dB/Hz"),
            (12.34, 0.3, "\u{b0}", "12.3\u{b0}", "(12.3 \u{b1} 0.3)\u{b0}"),
            (1.5812, 0.004, "", "1.58", "1.581 \u{b1} 0.004"),
            (0.5, 0.004, "/s", "0.500 /s", "(0.500 \u{b1} 0.004) /s"),
            (-206.27, 0.3, "V/s", "\u{2212}206.3 V/s", "(\u{2212}206.3 \u{b1} 0.3) V/s"),
            (3.28, 0.0, "V", "3.280 V", "3.280 V"),
        ] {
            let v = v(value, error, unit);
            assert_eq!((v.number().as_str(), v.with_error().as_str()), (short, long));
        }
        // a level of nothing beside volts is nothing, whatever the noise made of it
        let x = over(0.0, 1e-3, 2000);
        let y: Vec<f64> = x.iter().enumerate().map(|(k, t)| 3.3 * (-t / 160e-6).exp() + noise(k, 0.02) + 2e-4).collect();
        let f = fit(Model::Exponential, &x, &y, "s", "V").unwrap();
        let end = &f.values[2];
        assert!(end.name == "V_{\u{221e}}" && ["0 V", "1 mV", "\u{2212}1 mV"].contains(&end.number().as_str()), "{end:?}");
        assert!(f.aside().unwrap().starts_with("f_c = 1/(2\u{3c0}\u{3c4}) = 99") && f.aside().unwrap().contains("\nFall time (90-10 %) 35"), "{:?}", f.aside());
    }

    #[test]
    fn results_read_as_a_report_has_them() {
        let x = over(0.0, 480e-6, 300);
        let y: Vec<f64> = x.iter().map(|t| 3.28 * (1.0 - (-t / 160e-6).exp())).collect();
        let f = fit(Model::Exponential, &x, &y, "s", "V").unwrap();
        assert_eq!(f.title(), "Exponential fit, \u{3c4} = 160.0 \u{b5}s");
        // from 0 V as the books have it, and its values without that; the formula has them all
        let told = |f: &Fit| f.told(false).iter().map(|(n, v)| format!("{n} = {v}")).collect::<Vec<_>>();
        assert_eq!(f.equation("CH1", "t"), "CH1 = V_{\u{221e}}\u{b7}(1 \u{2212} e^{\u{2212}t/\u{3c4}})");
        // one by one, also what the equation does without
        let called = |n: &str| f.value_called(n, false);
        assert_eq!(
            [called("\u{3c4}"), called("V_0"), called("R^2"), called("t_0"), called("f")],
            ["160.0 \u{b5}s", "0 V", "1", "", ""].map(|v| Some(v.to_string()).filter(|v| !v.is_empty()))
        );
        assert_eq!(told(&f), ["\u{3c4} = 160.0 \u{b5}s", "V_{\u{221e}} = 3.280 V", "R^2 = 1"]);
        assert_eq!(f.formula("t"), "tau=160u; V0=0; V1=3.28\nV1 + (V0 - V1)*exp(-t/tau)");
        let late: Vec<f64> = x.iter().map(|t| t + 2e-3).collect();
        let f = fit(Model::Exponential, &late, &y, "s", "V").unwrap();
        assert_eq!(f.equation("CH1", "t"), "CH1 = V_{\u{221e}}\u{b7}(1 \u{2212} e^{\u{2212}(t \u{2212} t_0)/\u{3c4}})");
        assert_eq!(f.formula("t"), "tau=160u; V0=0; V1=3.28; t0=2m\nV1 + (V0 - V1)*exp(-(t - t0)/tau)");
        // down to 0 V, and between two voltages
        let down = fit(Model::Exponential, &x, &y.iter().map(|v| 3.28 - v).collect::<Vec<_>>(), "s", "V").unwrap();
        assert_eq!(down.equation("V_C", "t"), "V_C = V_0\u{b7}e^{\u{2212}t/\u{3c4}}");
        assert_eq!(told(&down), ["\u{3c4} = 160.0 \u{b5}s", "V_0 = 3.280 V", "R^2 = 1"]);
        let raised = fit(Model::Exponential, &x, &y.iter().map(|v| v - 1.0).collect::<Vec<_>>(), "s", "V").unwrap();
        assert_eq!(raised.equation("CH1", "t"), "CH1 = V_{\u{221e}} + (V_0 \u{2212} V_{\u{221e}})\u{b7}e^{\u{2212}t/\u{3c4}}");
        assert_eq!(told(&raised), ["\u{3c4} = 160.0 \u{b5}s", "V_0 = \u{2212}1.000 V", "V_{\u{221e}} = 2.280 V", "R^2 = 1"]);
        // a sine about 0 V from the trigger on, and a line through the origin
        let wave = |a: f64, b: f64| fit(Model::Sine, &x, &x.iter().map(|t| b + 1.5 * (TAU * 5e3 * t + a).sin()).collect::<Vec<_>>(), "s", "V").unwrap();
        assert_eq!(wave(0.0, 0.0).equation("V", "t"), "V = A\u{b7}sin(2\u{3c0}f\u{b7}t)");
        assert_eq!(wave(0.7, 0.4).equation("V", "t"), "V = V_0 + A\u{b7}sin(2\u{3c0}f\u{b7}t + \u{3c6})");
        let line = |b: f64| fit(Model::Line, &x, &x.iter().map(|t| b + 900.0 * t).collect::<Vec<_>>(), "s", "V").unwrap();
        assert_eq!((line(0.0).equation("V", "t"), line(-0.2).equation("V", "t")), ("V = a\u{b7}t".into(), "V = a\u{b7}t + b".into()));
        let f = fit(Model::Exponential, &late, &y, "s", "V").unwrap();
        // with noise, no more digits than it leaves, and one for good measure
        assert_eq!(
            (plain(160.192e-6, 1e-7), plain(3.168_95, 1e-3), plain(187e-6, 1e-3), plain(4971.01, 1.0)),
            ("160.19u".into(), "3.169".into(), "0".into(), "4.971k".into())
        );
        assert_eq!(Fit { r2: 0.999_87, ..f.clone() }.quality(), "0.99987");
        assert_eq!(Fit { r2: 0.9912, ..f.clone() }.quality(), "0.991");
        assert_eq!(Fit { r2: 0.999_999_99, ..f }.quality(), "0.9999999");
    }
}
