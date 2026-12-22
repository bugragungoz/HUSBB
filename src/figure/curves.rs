//! The calculated traces of a figure: a theory from a formula, and curves fitted to its traces.

use super::*;
use crate::expr::Formula;
use crate::fit::{self, Fit, Model};
use std::hash::{Hash, Hasher};

/// What a trace is calculated from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Calc {
    /// As [`Formula`] reads it: `tau = 160u; 3.3*(1 - exp(-t/tau))`.
    pub formula: String,
    /// Where it begins and ends along the horizontal axis; none: with the other traces.
    pub from: Option<f64>,
    pub to: Option<f64>,
    /// The curve as it was fitted, until its formula is changed by hand.
    pub fit: Option<Fit>,
    /// The trace it was fitted to; of a filter's phase, the curve fitted to its gain.
    pub of: Option<Role>,
    /// What is wrong with the formula; the trace stays as it was.
    #[serde(skip)]
    pub error: Option<String>,
    /// What the samples were worked out from.
    #[serde(skip)]
    key: u64,
}

/// What a formula calls the place along an axis in `unit`.
pub fn axis_names(unit: &str) -> &'static [&'static str] {
    match unit {
        "s" => &["t", "x"],
        "Hz" => &["f", "x"],
        "V" => &["v", "x"],
        "A" => &["i", "x"],
        _ => &["x"],
    }
}

/// The name of a trace in a formula: that of its channel, or its number among the others.
fn formula_name(role: Role) -> String {
    match role {
        Role::Ch1 => "ch1".into(),
        Role::Ch2 => "ch2".into(),
        Role::Math => "math".into(),
        Role::Other(k) => format!("y{}", k as u32 + 1),
    }
}

/// Where a curve from `a` to `b` is worked out: evenly, and where that takes in decades evenly on
/// a log axis as well.
fn places(a: f64, b: f64) -> Vec<f64> {
    const N: usize = 20_000;
    let part = |k: usize, n: usize| k as f64 / n as f64;
    if !(a > 0.0 && b / a > 20.0) {
        return (0..=N).map(|k| a + (b - a) * part(k, N)).collect();
    }
    let n = N / 2;
    let mut x: Vec<f64> = (0..=n).map(|k| a + (b - a) * part(k, n)).chain((1..n).map(|k| a * (b / a).powf(part(k, n)))).collect();
    x.sort_by(f64::total_cmp);
    x
}

impl Trace {
    /// Not measured: worked out from a formula.
    pub fn is_calculated(&self) -> bool {
        self.calc.is_some()
    }
}

impl Figure {
    /// The names a formula of this figure can use for its traces, and which ones they are.
    pub fn formula_traces(&self) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for (i, t) in self.traces.iter().enumerate().filter(|(_, t)| !t.is_calculated() && !t.path && t.len() > 1) {
            let name = formula_name(t.role);
            if out.iter().all(|(n, _)| *n != name) {
                out.push((name, i));
            }
        }
        out
    }

    /// From where to where the measured traces go; without any, the view.
    fn measured_x(&self) -> (f64, f64) {
        let spans = self.traces.iter().filter(|t| !t.is_calculated()).filter_map(|t| t.x_span(false));
        spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).filter(|(a, b)| b > a).unwrap_or((self.view.x0, self.view.x1))
    }

    /// Works out the calculated traces again where something they depend on has changed: the
    /// formula, how far the others go, a trace that is in it. One whose formula has a mistake
    /// stays as it was.
    pub fn calculate(&mut self) {
        if self.traces.iter().all(|t| !t.is_calculated()) {
            return;
        }
        let span = self.measured_x();
        let of = self.formula_traces();
        for i in 0..self.traces.len() {
            let t = &self.traces[i];
            let Some(calc) = &t.calc else { continue };
            let mut h = std::hash::DefaultHasher::new();
            (&calc.formula, &self.x_unit, t.shift.to_bits(), span.0.to_bits(), span.1.to_bits()).hash(&mut h);
            (calc.from.map(f64::to_bits), calc.to.map(f64::to_bits)).hash(&mut h);
            for (name, j) in &of {
                let d = &self.traces[*j].data;
                let ends = [d.x.first(), d.x.last(), d.y.first(), d.y.last()].map(|v| v.map(|v| v.to_bits()));
                (name, Arc::as_ptr(d) as usize, d.x.len(), ends).hash(&mut h);
            }
            let key = h.finish().max(1);
            if calc.key == key {
                continue;
            }
            let made = self.worked_out(calc, t.shift, span, &of);
            let first = t.is_empty() && made.is_ok();
            let t = &mut self.traces[i];
            let error = match made {
                Ok(data) => {
                    t.data = Arc::new(data);
                    None
                }
                Err(e) => Some(e),
            };
            if let Some(calc) = &mut t.calc {
                (calc.key, calc.error) = (key, error);
            }
            if first {
                // over the trace it is like, now that there is something to compare
                match_scales(self, i..i + 1);
            }
        }
    }

    fn worked_out(&self, calc: &Calc, shift: f64, span: (f64, f64), of: &[(String, usize)]) -> Result<Samples, String> {
        let along = axis_names(&self.x_unit);
        let names: Vec<&str> = along.iter().copied().chain(of.iter().map(|(n, _)| n.as_str())).collect();
        let f = Formula::parse(&calc.formula, &names)?;
        // (its own time goes along when it is shifted)
        let (a, b) = (calc.from.map_or(span.0, |v| v + shift), calc.to.map_or(span.1, |v| v + shift));
        let ahead = b > a;
        if !ahead {
            return Err("it ends before it begins".into());
        }
        let used: Vec<usize> = (0..of.len()).filter(|k| f.uses(along.len() + k)).collect();
        // at the samples of the first trace that is in it
        let x = match used.first() {
            Some(&k) => self.traces[of[k].1].data.x.iter().copied().filter(|x| (a..=b).contains(x)).collect(),
            None => places(a, b),
        };
        let log = self.log_x();
        let mut vars = vec![0.0; names.len()];
        let mut room = Vec::new();
        let mut at = |x: f64| {
            vars[..along.len()].fill(x - shift);
            for &k in &used {
                vars[along.len() + k] = self.traces[of[k].1].value_on(x, log).unwrap_or(f64::NAN);
            }
            f.eval(&vars, &mut room)
        };
        let y: Vec<f64> = x.iter().map(|x| at(*x)).collect();
        if y.iter().all(|v| !v.is_finite()) {
            return Err("it has no value there".into());
        }
        Ok(Samples { x, y })
    }

    /// Takes a trace out, with the dots on it; a cursor that read it reads the first one.
    pub fn remove_trace(&mut self, i: usize) {
        if i >= self.traces.len() {
            return;
        }
        self.traces.remove(i);
        self.dots.retain(|d| d.trace != i);
        for k in self.dots.iter_mut().map(|d| &mut d.trace).chain(self.cursors.iter_mut().map(|c| &mut c.trace)) {
            match (*k).cmp(&i) {
                std::cmp::Ordering::Less => {}
                std::cmp::Ordering::Equal => *k = 0,
                std::cmp::Ordering::Greater => *k -= 1,
            }
        }
        self.calculate();
    }

    /// The first number that no trace has, for a colour and a name of its own.
    pub(super) fn next_other(&self) -> u8 {
        (0..=u8::MAX).find(|k| self.traces.iter().all(|t| t.role != Role::Other(*k))).unwrap_or(0)
    }

    /// The role for a curve that lies over trace `i`: of the colours no trace but `own` has yet, the
    /// one that shows best on that trace's in `look`.
    fn role_over(&self, i: usize, own: Option<usize>, look: &Look) -> Role {
        let under = self.traces.get(i).map_or(look.ink, |t| look.trace(t));
        let free = |r: &Role| self.traces.iter().enumerate().all(|(k, t)| t.role != *r || Some(k) == own);
        // (of equals the first)
        let shows = |r: &Role| -look.stands_out(look.role(*r), under);
        let own = || own.and_then(|k| self.traces.get(k)).map_or_else(|| Role::Other(self.next_other()), |t| t.role);
        (0..look.extra.len() as u8).map(Role::Other).filter(free).min_by(|a, b| shows(a).total_cmp(&shows(b))).unwrap_or_else(own)
    }

    // --- fits ---------------------------------------------------------------------------------

    /// The part between the outermost two time cursors.
    pub fn marked_span(&self) -> Option<(f64, f64)> {
        let at = self.cursors.iter().filter(|c| c.axis == CursorAxis::X && c.at.is_finite()).map(|c| (c.at, c.at));
        at.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).filter(|(a, b)| b > a)
    }

    /// Fits `model` to trace `i`: to what two time cursors mark, else to `over`, else to what shows
    /// of it - of that to one rise or one ringing, the one nearest to `near`. The curve, and from
    /// where to where it is drawn.
    fn fitted(&self, i: usize, model: Model, near: Option<f64>, over: Option<(f64, f64)>) -> Result<(Fit, Option<(f64, f64)>), String> {
        let t = self.traces.get(i).ok_or("no such trace")?;
        let marked = self.marked_span();
        let v = self.drawn_view();
        let (x0, x1) = marked.or(over).unwrap_or((v.x0, v.x1));
        let d = &t.data;
        let there = |k: &usize| (x0..=x1).contains(&d.x[*k]);
        let (x, y): (Vec<f64>, Vec<f64>) = (0..t.len()).filter(there).map(|k| (d.x[k], d.y[k])).unzip();
        let single = matches!(model, Model::Exponential | Model::Damped) && !t.path && self.x_unit == "s";
        // the span it had is one rise already
        let whole = !single || marked.is_none() && over.is_some();
        let (a, b) = if whole { (0, x.len().saturating_sub(1)) } else { fit::part(model, &x, &y, near.unwrap_or((x0 + x1) / 2.0)) };
        let end = (b + 1).min(x.len());
        let mut fit = fit::fit(model, &x[a.min(end)..end], &y[a.min(end)..end], &self.x_unit, &t.unit)?;
        let drawn = match model {
            // it begins at the corner it comes out of, or stays where it began
            _ if single => Some((fit.begins(&x, &y, (a, b), if whole { over.map(|o| o.0) } else { None }, &t.unit), x[b])),
            // a straight line goes on a little, to show where it leads
            Model::Line if marked.is_some() => {
                let more = 0.15 * (x1 - x0);
                Some((x0 - more, x1 + more))
            }
            Model::Slope if marked.is_some() && x0 > 0.0 => {
                let more = (x1 / x0).powf(0.15);
                Some((x0 / more, x1 * more))
            }
            _ => marked,
        };
        Ok((fit, drawn))
    }

    /// Fits a curve to trace `i` and adds it, dashed, in the colour of `look` that stands out most
    /// from the trace's; to a filter's gain also its phase, where the figure has one. Returns where
    /// in the list the curve is.
    pub fn add_fit(&mut self, i: usize, model: Model, near: Option<f64>, look: &Look) -> Result<usize, String> {
        let (fit, drawn) = self.fitted(i, model, near, None)?;
        let along = axis_names(&self.x_unit)[0];
        let of = &self.traces[i];
        let role = self.role_over(i, None, look);
        let calc = Calc { formula: fit.formula(along), from: drawn.map(|d| d.0), to: drawn.map(|d| d.1), of: Some(of.role), ..Calc::default() };
        let curve = Trace {
            name: fit.title(),
            role,
            line: LineStyle::Dashed,
            marker: Marker::None,
            // over the noise of what it is fitted to
            width: of.width + 0.5,
            data: Arc::default(),
            calc: Some(Box::new(Calc { fit: Some(fit.clone()), ..calc.clone() })),
            shift: 0.0,
            area: false,
            path: false,
            color: None,
            visible: true,
            curve: Curve::Lines,
            ..of.clone()
        };
        let phase = self.phase_like(&fit, i).map(|(p, formula)| {
            let t = &self.traces[p];
            let calc = Some(Box::new(Calc { formula, of: Some(role), ..calc }));
            let name = format!("{}, phase", fit.kind());
            (p, Trace { name, unit: t.unit.clone(), per_div: t.per_div, offset: t.offset, right: t.right, calc, ..curve.clone() })
        });
        let at = self.traces.len();
        self.traces.push(curve);
        if let Some((p, t)) = phase {
            let role = self.role_over(p, None, look);
            self.traces.push(Trace { role, ..t });
        }
        self.calculate();
        Ok(at)
    }

    /// Which trace is the measured phase that goes with a filter fitted to trace `i`, a gain, and
    /// the formula of the filter's.
    fn phase_like(&self, fit: &Fit, i: usize) -> Option<(usize, String)> {
        let degrees = |t: &Trace| matches!(t.unit.as_str(), "\u{b0}" | "deg");
        if !fit.model.is_filter() || degrees(&self.traces[i]) {
            return None;
        }
        let at = self.traces.iter().position(|t| t.visible && !t.is_calculated() && !t.path && degrees(t))?;
        let p = &self.traces[at];
        // turned by half turns (an inverting stage), as most of the points have it
        let mut off: Vec<f64> = p.data.x.iter().zip(&p.data.y).filter(|(x, y)| **x > 0.0 && y.is_finite()).filter_map(|(x, y)| Some(y - fit.phase_at(*x)?)).collect();
        off.sort_by(f64::total_cmp);
        let turn = (off.get(off.len() / 2)? / 180.0).round() * 180.0;
        Some((at, fit.phase_formula(axis_names(&self.x_unit)[0], turn)))
    }

    /// Fits curve `i` once more, to where the cursors are now or to where it was; its phase, and
    /// its values in a note, follow.
    pub fn fit_again(&mut self, i: usize) -> Result<(), String> {
        let t = self.traces.get(i).ok_or("no such trace")?;
        let calc = t.calc.as_deref().ok_or("not a fitted curve")?;
        let (Some(old), Some(of)) = (&calc.fit, calc.of) else { return Err("not a fitted curve".into()) };
        let source = self.traces.iter().position(|t| t.role == of && !t.is_calculated()).ok_or("the trace it was fitted to is gone")?;
        let whole = self.measured_x();
        let over = (calc.from.unwrap_or(whole.0), calc.to.unwrap_or(whole.1));
        let (fit, drawn) = self.fitted(source, old.model, None, Some(over))?;
        let (named, before) = (t.name == old.title(), self.fit_text(i));
        let along = axis_names(&self.x_unit)[0];
        let phase = self.phase_like(&fit, source).map(|(_, f)| f);
        let role = t.role;
        let t = &mut self.traces[i];
        if named {
            t.name = fit.title();
        }
        if let Some(c) = &mut t.calc {
            (c.formula, c.from, c.to) = (fit.formula(along), drawn.map(|d| d.0), drawn.map(|d| d.1));
            c.fit = Some(fit);
        }
        for c in self.traces.iter_mut().filter_map(|t| t.calc.as_mut()).filter(|c| c.of == Some(role)) {
            if let Some(f) = &phase {
                (c.formula, c.from, c.to) = (f.clone(), drawn.map(|d| d.0), drawn.map(|d| d.1));
            }
        }
        self.calculate();
        if let (Some(old), Some(new)) = (before, self.fit_text(i)) {
            for n in self.notes.iter_mut().filter(|n| n.text == old) {
                n.text = new.clone();
            }
        }
        Ok(())
    }

    /// The equation of fitted curve `i` and its values, for a note on the figure.
    pub fn fit_text(&self, i: usize) -> Option<String> {
        let calc = self.traces.get(i)?.calc.as_deref()?;
        let fit = calc.fit.as_ref()?;
        let name = self.traces.iter().find(|t| Some(t.role) == calc.of).map_or("y", |t| t.name.as_str());
        let told: Vec<String> = fit.told().iter().map(|(n, v)| format!("{n} = {v}")).collect();
        // two on a line where there are many
        let per_line = if told.len() > 5 { 2 } else { 1 };
        let values = told.chunks(per_line).map(|c| c.join(",  "));
        Some([fit.equation(name, axis_names(&self.x_unit)[0])].into_iter().chain(values).collect::<Vec<_>>().join("\n"))
    }

    /// Puts the equation and the values of fitted curve `i` on the figure, drawn as `scene`, where
    /// they hide the least and near the curve. Returns the note.
    pub fn add_fit_note(&mut self, i: usize, scene: &Scene) -> Option<usize> {
        let text = self.fit_text(i)?;
        let mut n = Note { text, size: 16.0, ..Note::default() };
        n.a = free_place(self, scene, &n, i);
        n.b = n.a;
        self.notes.push(n);
        Some(self.notes.len() - 1)
    }

    // --- theory -------------------------------------------------------------------------------

    /// Adds the curves of a theory, or one with a formula still to be typed, in colours of `look`
    /// that stand out from the measured traces. Returns where in the list the first of them is.
    pub fn add_theory(&mut self, theory: Option<&Theory>, look: &Look) -> usize {
        let at = self.traces.len();
        let empty = || vec![("Theory", self.y_unit.clone(), String::new())];
        let curves = theory.map_or_else(empty, |t| t.curves(self));
        let span = self.measured_x();
        let of = self.formula_traces();
        // what begins with the trigger
        let from = theory.filter(|t| t.from_zero && span.0 < 0.0 && span.1 > 0.0).map(|_| 0.0);
        let mut other = Figure { x_unit: self.x_unit.clone(), ..Figure::default() };
        for (name, unit, formula) in curves {
            let calc = Calc { formula, from, ..Calc::default() };
            let data = self.worked_out(&calc, 0.0, span, &of).unwrap_or_default();
            other.traces.push(Trace { name: name.into(), unit, marker: Marker::None, width: 2.5, data: Arc::new(data), calc: Some(Box::new(calc)), ..Trace::default() });
        }
        // the axes are in the same unit: it cannot fail
        let _ = add_traces(self, other, "", true);
        for i in at..self.traces.len() {
            let unit = &self.traces[i].unit;
            if let Some(over) = self.traces[..at].iter().position(|t| t.visible && !t.is_calculated() && t.unit == *unit) {
                self.traces[i].role = self.role_over(over, Some(i), look);
            }
        }
        self.calculate();
        at
    }
}

/// Where note `n` hides the least of the figure, and there the nearest to the middle of trace
/// `by`: its corner, in the units of the view.
fn free_place(fig: &Figure, scene: &Scene, n: &Note, by: usize) -> [f64; 2] {
    let f = &scene.frame;
    let size = note_text_box(n, f);
    let (w, h) = (size.w(), size.h());
    let ink = Occupancy::new(fig, f.view, [f.x_log, f.y_log, f.r_log]);
    let area = f.plot.expand(-10.0 * f.k);
    let middle = fig.traces.get(by).and_then(|t| {
        let (a, b) = t.x_span(f.x_log)?;
        let (a, b) = (f.px(a.max(f.view.x0)), f.px(b.min(f.view.x1)));
        let x = f.x_at((a + b) / 2.0);
        Some([(a + b) / 2.0, f.py(fig.height_of(t, t.value_on(x, f.x_log)?))])
    });
    let near = middle.filter(|m| m[1].is_finite()).unwrap_or(area.center());
    let mut best = (f32::INFINITY, [area.x0, area.y0]);
    const ACROSS: usize = 32;
    const DOWN: usize = 20;
    for row in 0..=DOWN {
        for col in 0..=ACROSS {
            let x = area.x0 + (area.w() - w).max(0.0) * col as f32 / ACROSS as f32;
            let y = area.y0 + (area.h() - h).max(0.0) * row as f32 / DOWN as f32;
            let b = Bx::new(x, y, x + w, y + h);
            let boxes: f32 = scene.hits.iter().map(|hit| overlap(b.expand(4.0 * f.k), hit.bx)).sum::<f32>() / (w * h).max(1.0);
            let away = (b.center()[0] - near[0]).hypot(b.center()[1] - near[1]) / f.plot.w().hypot(f.plot.h());
            let cost = 40.0 * ink.hidden(b.expand(4.0 * f.k), f.plot) + 8.0 * boxes + away;
            if cost < best.0 {
                best = (cost, [x, y]);
            }
        }
    }
    [f.x_at(best.1[0]), f.y_at(best.1[1])]
}

// --- theories to start from ---------------------------------------------------------------------

/// A curve of a theory.
enum Curves {
    /// A value over time or over another quantity.
    Value(&'static str),
    /// A response over frequency by the square of its denominator, 1 + (f/fc)^2, and its phase.
    Response(&'static str, &'static str),
}

/// A formula to start from: the circuits of a laboratory as the books have them, their values to
/// be changed.
pub struct Theory {
    pub label: &'static str,
    /// The unit of the axis it goes over, and the unit it is in where that matters.
    x: &'static str,
    y: Option<&'static str>,
    /// `{V}` stands for the swing of the measured trace, `{A}` for half of it and `{f}` for its
    /// frequency.
    given: &'static str,
    curves: Curves,
    from_zero: bool,
}

const fn over_time(label: &'static str, given: &'static str, value: &'static str, from_zero: bool) -> Theory {
    Theory { label, x: "s", y: None, given, curves: Curves::Value(value), from_zero }
}

const fn over_frequency(label: &'static str, given: &'static str, under: &'static str, phase: &'static str) -> Theory {
    Theory { label, x: "Hz", y: None, given, curves: Curves::Response(under, phase), from_zero: false }
}

const fn over(x: &'static str, y: Option<&'static str>, label: &'static str, given: &'static str, value: &'static str) -> Theory {
    Theory { label, x, y, given, curves: Curves::Value(value), from_zero: false }
}

const RC: &str = "R = 1.6k; C = 100n\nfc = 1/(2*pi*R*C)";
const RLC: &str = "R = 100; L = 10m; C = 100n\nf0 = 1/(2*pi*sqrt(L*C)); Q = sqrt(L/C)/R";

const THEORIES: [Theory; 17] = [
    over_time("RC charge", "R = 1.6k; C = 100n; V = {V}", "V*(1 - exp(-t/(R*C)))", true),
    over_time("RC discharge", "R = 1.6k; C = 100n; V = {V}", "V*exp(-t/(R*C))", true),
    over_time(
        "RC low-pass, square wave in",
        "R = 1.6k; C = 100n; V = {V}; f = {f}\ntau = R*C; h = 0.5/f; u = t - floor(t*f)/f\ns = step(u - h); k = 1 + exp(-h/tau)",
        "V/k*((1 - s)*(k - exp(-u/tau)) + s*exp(-(u - h)/tau))",
        false,
    ),
    over_time("RL step, voltage on R", "R = 100; L = 10m; V = {V}", "V*(1 - exp(-t*R/L))", true),
    over_time("RLC step, voltage on C", "R = 100; L = 10m; C = 100n; V = {V}\na = R/(2*L); w = sqrt(1/(L*C) - a^2)", "V*(1 - exp(-a*t)*(cos(w*t) + a/w*sin(w*t)))", true),
    over_time("Sine", "A = {A}; f = {f}; phi = 0", "A*sin(2*pi*f*t + phi*pi/180)", false),
    over_time("Rectified sine, half wave", "A = {V}; f = {f}; Vd = 0.7", "max(A*sin(2*pi*f*t) - Vd, 0)", false),
    over_time("Rectified sine, full wave", "A = {V}; f = {f}; Vd = 1.4", "max(abs(A*sin(2*pi*f*t)) - Vd, 0)", false),
    over_frequency("RC low-pass", RC, "1 + (f/fc)^2", "-atan(f/fc)*180/pi"),
    over_frequency("RC high-pass", RC, "1 + (fc/f)^2", "atan(fc/f)*180/pi"),
    over_frequency("RLC low-pass, voltage on C", RLC, "(1 - (f/f0)^2)^2 + (f/(Q*f0))^2", "-atan2(f/(Q*f0), 1 - (f/f0)^2)*180/pi"),
    over_frequency("RLC band-pass, voltage on R", RLC, "1 + (Q*(f/f0 - f0/f))^2", "-atan(Q*(f/f0 - f0/f))*180/pi"),
    over_frequency("Op-amp stage with a gain of G", "G = 10; GBW = 1M; fc = GBW/G", "(1 + (f/fc)^2)/G^2", "-atan(f/fc)*180/pi"),
    over("V", Some("A"), "Resistor", "R = 1k", "v/R"),
    over("V", Some("A"), "Diode", "Is = 2.5n; n = 1.8; VT = 25.85m", "Is*(exp(v/(n*VT)) - 1)"),
    over("A", Some("V"), "Resistor", "R = 1k", "i*R"),
    over("", None, "Straight line", "a = 1; b = 0", "a*x + b"),
];

impl Theory {
    /// Those that suit the figure's axes.
    pub fn suited(fig: &Figure) -> Vec<&'static Theory> {
        let on = |t: &&Theory| t.x == fig.x_unit && t.y.is_none_or(|y| y == fig.y_unit);
        let own: Vec<&'static Theory> = THEORIES.iter().filter(on).collect();
        if own.is_empty() { THEORIES.iter().filter(|t| t.x.is_empty()).collect() } else { own }
    }

    /// Its curves for `fig`: the name, the unit and the formula of each.
    fn curves(&self, fig: &Figure) -> Vec<(&'static str, String, String)> {
        // the height of the largest trace that shows (the step a circuit was given is larger than
        // what comes out), between the levels it rests at if it does, and the frequency of the first
        let v = fig.drawn_view();
        let measured = || fig.visible().map(|(_, t)| t).filter(|t| !t.is_calculated() && !t.path && t.unit == fig.y_unit);
        let height = |t: &Trace| {
            let (lo, hi) = t.extent(v.x0, v.x1)?;
            let there = t.data.x.iter().zip(&t.data.y).filter(|(x, y)| (v.x0..=v.x1).contains(x) && y.is_finite()).map(|(_, y)| *y);
            let (top, base, _) = crate::measure::top_base(&there.collect::<Vec<_>>(), lo, hi, 0.0);
            Some(top - base)
        };
        let swing = measured().filter_map(height).fold(0.0, f64::max);
        let swing = if swing > 0.0 { swing } else { 1.0 };
        let freq = measured().next().filter(|_| self.x == "s").and_then(|t| fit::frequency(&t.data.x, &t.data.y)).unwrap_or(1e3);
        let round = |v: f64, digits: usize| crate::measure::si_sig(v, "", digits, true).replace('\u{b5}', "u");
        let given = self.given.replace("{V}", &round(swing, 2)).replace("{A}", &round(swing / 2.0, 2)).replace("{f}", &round(freq, 3));
        let with = |body: String| format!("{given}\n{body}");
        match self.curves {
            Curves::Value(f) => vec![("Theory", self.y.map_or_else(|| fig.y_unit.clone(), str::to_string), with(f.to_string()))],
            Curves::Response(under, phase) => {
                let db = fig.y_unit.starts_with("dB");
                let gain = if db { format!("-10*log10({under})") } else { format!("A/sqrt({under})") };
                let gain = if db { with(gain) } else { format!("A = {}; {given}\n{gain}", round(swing, 2)) };
                let has_phase = fig.traces.iter().any(|t| t.visible && t.unit == "\u{b0}");
                let mut out = vec![("Theory, gain", fig.y_unit.clone(), gain)];
                if has_phase {
                    out.push(("Theory, phase", "\u{b0}".to_string(), with(phase.to_string())));
                } else {
                    out[0].0 = "Theory";
                }
                out
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAU: f64 = 160e-6;

    fn noise(k: usize, size: f64) -> f64 {
        let r = (k as f64 * 12.9898).sin() * 43_758.545_3;
        (r - r.floor() - 0.5) * 2.0 * size
    }

    fn figure(x: Vec<f64>, traces: &[(&str, Role, &str, Vec<f64>)]) -> Figure {
        let mut fig = Figure { x_per_div: 100e-6, ..Figure::default() };
        for (name, role, unit, y) in traces {
            fig.traces.push(Trace {
                name: name.to_string(),
                role: *role,
                unit: unit.to_string(),
                per_div: 1.0,
                offset: -2.0,
                data: Arc::new(Samples { x: x.clone(), y: y.clone() }),
                ..Trace::default()
            });
        }
        fig.fit();
        fig
    }

    /// CH1 is a 1 kHz square wave behind an RC filter of 160 µs, CH2 the wave itself.
    fn filtered_square() -> Figure {
        let x: Vec<f64> = (0..4000).map(|k| -0.9e-3 + k as f64 * 0.5e-6).collect();
        let high = |t: f64| (t * 1e3).rem_euclid(1.0) < 0.5;
        let mut v = 0.0;
        // settled before the record begins
        for k in 0..8000 {
            v += (if high(x[0] - (8000 - k) as f64 * 0.5e-6) { 3.3 } else { 0.0 } - v) * (1.0 - (-0.5e-6 / TAU).exp());
        }
        let mut y = Vec::new();
        for (k, t) in x.iter().enumerate() {
            v += (if high(*t) { 3.3 } else { 0.0 } - v) * (1.0 - (-0.5e-6 / TAU).exp());
            y.push(v + noise(k, 0.02));
        }
        let square = x.iter().map(|t| if high(*t) { 3.3 } else { 0.0 }).collect();
        figure(x, &[("CH1", Role::Ch1, "V", y), ("CH2", Role::Ch2, "V", square)])
    }

    /// A first-order low-pass measured at 31 frequencies: gain on the left axis, phase on the right.
    fn bode(fc: f64, inverting: bool) -> Figure {
        let x: Vec<f64> = (0..31).map(|k| 10f64.powf(1.0 + k as f64 / 6.0)).collect();
        let gain = x.iter().enumerate().map(|(k, f)| -10.0 * (1.0 + (f / fc).powi(2)).log10() + noise(k, 0.05)).collect();
        let phase = x.iter().enumerate().map(|(k, f)| if inverting { 180.0 } else { 0.0 } - (f / fc).atan().to_degrees() + noise(k, 0.5)).collect();
        let mut fig = figure(x, &[("Gain", Role::Other(0), "dB", gain), ("Phase", Role::Other(1), "\u{b0}", phase)]);
        (fig.style, fig.x_unit, fig.y_unit, fig.right_unit) = (Style::Plot, "Hz".into(), "dB".into(), "\u{b0}".into());
        fig.x_log = true;
        fig.traces[1].right = true;
        fig.fit();
        fig
    }

    fn calc(fig: &Figure, i: usize) -> &Calc {
        fig.traces[i].calc.as_deref().unwrap()
    }

    #[test]
    fn a_theory_lies_over_the_measurement() {
        let mut fig = filtered_square();
        let all = Theory::suited(&fig);
        let named = |label: &str| *all.iter().find(|t| t.label == label).unwrap();
        let i = fig.add_theory(Some(named("RC low-pass, square wave in")), &Look::light());
        assert_eq!((i, fig.traces.len()), (2, 3));
        let t = &fig.traces[i];
        assert_eq!((t.name.as_str(), t.line, calc(&fig, i).error.as_deref()), ("Theory", LineStyle::Dashed, None));
        // in a colour of its own, dark on white paper
        assert!(matches!(t.role, Role::Other(_)) && Look::light().trace(t).luma() < 0.5);
        // on the scale of the trace it is like, and there from end to end
        assert_eq!((t.per_div, t.offset), (1.0, -2.0));
        assert_eq!(t.x_range(), fig.traces[0].x_range());
        // with the height of the wave and the frequency from the traces it is the measured curve
        assert!(calc(&fig, i).formula.contains("f = 1k\n") && calc(&fig, i).formula.contains("V = 3.3;"), "{}", calc(&fig, i).formula);
        for k in (0..4000).step_by(37) {
            let (x, y) = (fig.traces[0].data.x[k], fig.traces[0].data.y[k]);
            let v = fig.traces[i].value_at(x).unwrap();
            assert!((v - y).abs() < 0.05, "at {x}: {v}, not {y}");
        }
        // of a ringing the level it comes to rest at, not its peak
        let x: Vec<f64> = (0..3000).map(|k| -0.2e-3 + k as f64 * 0.5e-6).collect();
        let y = x.iter().enumerate().map(|(k, t)| noise(k, 0.05) + if *t < 0.0 { 0.0 } else { 5.0 * (1.0 - (-t / 2e-4).exp() * (t * 3.1e4).cos()) }).collect();
        let mut ring = figure(x, &[("CH1", Role::Ch1, "V", y)]);
        let j = ring.add_theory(Some(named("RLC step, voltage on C")), &Look::light());
        assert!(calc(&ring, j).formula.contains("V = 5\n"), "{}", calc(&ring, j).formula);
        // a charge begins with the trigger, or where it is moved to
        let j = fig.add_theory(Some(named("RC charge")), &Look::light());
        assert_eq!((fig.traces[j].name.as_str(), calc(&fig, j).from, fig.traces[j].x_range().unwrap().0), ("Theory 2", Some(0.0), 0.0));
        fig.traces[j].shift_to(0.2e-3);
        fig.calculate();
        let (x, y) = (fig.traces[j].data.x[0], fig.traces[j].data.y[0]);
        assert!((x - 0.2e-3).abs() < 1e-12 && y.abs() < 1e-9 && fig.traces[j].x_range().unwrap().1 > 1e-3, "{x} {y}");
    }

    #[test]
    fn every_theory_has_values() {
        let of = |x: &str, y: &str| {
            let mut fig = figure((1..200).map(|k| k as f64 * 0.01).collect(), &[("A", Role::Other(0), y, (1..200).map(|k| (k as f64 / 7.0).sin()).collect())]);
            (fig.x_unit, fig.y_unit, fig.style) = (x.into(), y.into(), Style::Plot);
            fig
        };
        let mut seen = 0;
        for (x, y) in [("s", "V"), ("Hz", "dB"), ("Hz", "V"), ("V", "A"), ("A", "V"), ("V", "V"), ("", ""), ("m", "N")] {
            for t in Theory::suited(&of(x, y)) {
                let mut fig = of(x, y);
                let i = fig.add_theory(Some(t), &Look::light());
                assert_eq!(calc(&fig, i).error, None, "{} over {x}: {}", t.label, calc(&fig, i).formula);
                assert!(fig.traces[i].len() > 1000 && fig.traces[i].visible && fig.traces[i].unit == y, "{}", t.label);
                seen += 1;
            }
        }
        assert!(seen >= THEORIES.len(), "{seen}");
        // gain and phase together, where there is a phase
        let mut fig = bode(1e3, false);
        let i = fig.add_theory(Some(Theory::suited(&fig)[0]), &Look::light());
        assert_eq!((fig.traces[i].name.as_str(), fig.traces[i + 1].name.as_str(), fig.traces[i + 1].right), ("Theory, gain", "Theory, phase", true));
        assert!((fig.traces[i].value_on(994.7, true).unwrap() + 3.01).abs() < 0.02 && (fig.traces[i + 1].value_on(994.7, true).unwrap() + 45.0).abs() < 0.1);
    }

    #[test]
    fn a_formula_may_be_made_of_the_traces() {
        let mut fig = filtered_square();
        let i = fig.add_theory(None, &Look::light());
        assert!(fig.traces[i].is_empty() && calc(&fig, i).error.is_some());
        let set = |fig: &mut Figure, text: &str| {
            fig.traces[i].calc.as_mut().unwrap().formula = text.into();
            fig.calculate();
            calc(fig, i).error.clone()
        };
        assert_eq!(set(&mut fig, "R = 1.6k; (ch2 - ch1)/R"), None);
        let (a, b, c) = (&fig.traces[0].data, &fig.traces[1].data, &fig.traces[i].data);
        assert_eq!(c.x, a.x);
        assert!((0..4000).all(|k| (c.y[k] - (b.y[k] - a.y[k]) / 1600.0).abs() < 1e-12));
        // a mistake leaves the curve as it was
        let before = fig.traces[i].data.clone();
        assert_eq!(set(&mut fig, "R = 1.6k; (ch2 - ch3)/R").as_deref(), Some("unknown name 'ch3' (use t, x, ch1, ch2, R)"));
        assert!(Arc::ptr_eq(&before, &fig.traces[i].data));
        // so does a trace that is taken away, and it moves with one that is shifted
        assert_eq!(set(&mut fig, "2*ch1"), None);
        fig.traces[0].shift_to(1e-3);
        fig.calculate();
        assert_eq!(fig.traces[i].data.x[0], fig.traces[0].data.x[0]);
        fig.remove_trace(0);
        assert!(fig.traces[1].calc.as_ref().unwrap().error.as_deref().unwrap().contains("ch1") && fig.traces[1].len() == 4000);
    }

    #[test]
    fn a_file_keeps_the_formula_and_not_the_samples() {
        let mut fig = bode(1e3, false);
        let i = fig.add_fit(0, Model::LowPass, None, &Look::light()).unwrap();
        fig.traces[i].shift = 0.0;
        let text = write(&fig).unwrap();
        assert!(text.len() < 12_000, "{} bytes", text.len());
        let back = read(&text).unwrap();
        assert_eq!(back.traces.len(), 4);
        for k in [i, i + 1] {
            assert_eq!((back.traces[k].data.x.len(), &back.traces[k].data.y), (fig.traces[k].data.x.len(), &fig.traces[k].data.y));
        }
        assert_eq!(back.fit_text(i), fig.fit_text(i));
        // a figure from before has none
        assert!(read("(traces: [(name: \"CH1\")])").unwrap().traces[0].calc.is_none());
        // a file with a formula of a later version still opens
        let odd = text.replacen("10*log10", "10*log11", 1);
        let odd = read(&odd).unwrap();
        assert!(calc(&odd, i).error.as_deref().unwrap().contains("log11") && odd.traces[i].is_empty());
        assert!(!render(&odd, &Look::light()).prims.is_empty());
    }

    #[test]
    fn a_fit_takes_the_rise_that_is_near_or_marked() {
        let mut fig = filtered_square();
        let tau = |fig: &Figure, i: usize| calc(fig, i).fit.as_ref().unwrap().get("tau").unwrap();
        // one rise of the wave, where the mouse is
        let i = fig.add_fit(0, Model::Exponential, Some(0.2e-3), &Look::light()).unwrap();
        assert!((tau(&fig, i) / TAU - 1.0).abs() < 0.03, "{}", tau(&fig, i));
        let (a, b) = (calc(&fig, i).from.unwrap(), calc(&fig, i).to.unwrap());
        assert!(a.abs() < 30e-6 && (b - 0.5e-3).abs() < 30e-6, "{a} to {b}");
        let t = &fig.traces[i];
        assert_eq!((t.line, t.per_div, t.offset, t.unit.as_str()), (LineStyle::Dashed, 1.0, -2.0, "V"));
        assert!(t.name.starts_with("Exponential fit, \u{3c4} = 1") && t.name.ends_with("\u{b5}s"), "{}", t.name);
        assert_eq!(t.x_range(), Some((a, b)));
        // the view is not changed for it
        assert_eq!(fig.view, filtered_square().view);
        // between two cursors, and once more after they moved; its values on the figure follow
        fig.cursors = vec![Cursor { at: -0.48e-3, ..Cursor::default() }, Cursor { at: -0.1e-3, ..Cursor::default() }];
        let scene = render(&fig, &Look::light());
        let n = fig.add_fit_note(i, &scene).unwrap();
        let first = fig.notes[n].text.clone();
        assert!(first.starts_with("CH1 = V_{\u{221e}} + ") && first.contains("\n\u{3c4} = ") && first.contains("\nR^2 = 0.99"), "{first}");
        fig.fit_again(i).unwrap();
        assert!((calc(&fig, i).from.unwrap() + 0.48e-3).abs() < 15e-6 && (tau(&fig, i) / TAU - 1.0).abs() < 0.04, "{:?} {}", calc(&fig, i).from, tau(&fig, i));
        assert!(fig.notes[n].text != first && fig.notes[n].text == fig.fit_text(i).unwrap() && fig.traces[i].name == calc(&fig, i).fit.as_ref().unwrap().title());
        // without them, over the span it had
        let from = calc(&fig, i).from;
        fig.cursors.clear();
        fig.fit_again(i).unwrap();
        assert!((calc(&fig, i).from.unwrap() - from.unwrap()).abs() < 1e-9);
        // the wave itself is no exponential, and says so
        assert!(fig.add_fit(9, Model::Sine, None, &Look::light()).is_err());
        assert_eq!(fig.traces.len(), 3);
    }

    #[test]
    fn a_filter_fitted_to_a_gain_brings_its_phase() {
        for inverting in [false, true] {
            let mut fig = bode(995.0, inverting);
            let i = fig.add_fit(0, Model::LowPass, None, &Look::light()).unwrap();
            assert_eq!(fig.traces.len(), 4);
            let fc = calc(&fig, i).fit.as_ref().unwrap().get("fc").unwrap();
            assert!((fc / 995.0 - 1.0).abs() < 0.02, "{fc}");
            let (gain, phase) = (&fig.traces[i], &fig.traces[i + 1]);
            assert!(!gain.right && phase.right && phase.unit == "\u{b0}" && phase.name == "Low-pass fit, phase");
            assert_ne!(gain.role, phase.role);
            for (x, y) in fig.traces[1].data.x.iter().zip(&fig.traces[1].data.y) {
                let v = phase.value_on(*x, true).unwrap();
                assert!((v - y).abs() < 2.5, "{x} Hz: {v}, not {y}");
            }
            // of one decade alone, marked with cursors: the slope, a straight line on a log axis
            fig.cursors = vec![Cursor { at: 1e4, ..Cursor::default() }, Cursor { at: 1e6, ..Cursor::default() }];
            let s = fig.add_fit(0, Model::Slope, None, &Look::light()).unwrap();
            assert!(fig.traces[s].name.starts_with("Slope -19.9") || fig.traces[s].name.starts_with("Slope -20.0"), "{}", fig.traces[s].name);
            assert_eq!(fig.traces.len(), 5);
            // the phase follows the gain
            fig.cursors = vec![Cursor { at: 100.0, ..Cursor::default() }, Cursor { at: 1e5, ..Cursor::default() }];
            fig.fit_again(i).unwrap();
            assert_eq!((calc(&fig, i + 1).from, calc(&fig, i + 1).to), (Some(100.0), Some(1e5)));
        }
        // from the phase itself there is one curve
        let mut fig = bode(995.0, false);
        let i = fig.add_fit(1, Model::LowPass, None, &Look::light()).unwrap();
        assert!(fig.traces.len() == 3 && fig.traces[i].right && fig.traces[i].name.starts_with("Low-pass fit, f_c = "), "{}", fig.traces[i].name);
    }

    #[test]
    fn a_trace_is_taken_out_with_its_dots() {
        let mut fig = filtered_square();
        fig.dots = vec![Dot { trace: 0, x: 0.0, ..Dot::default() }, Dot { trace: 1, x: 1e-4, ..Dot::default() }];
        fig.cursors = vec![Cursor { axis: CursorAxis::Y, trace: 1, ..Cursor::default() }, Cursor { axis: CursorAxis::Y, trace: 0, ..Cursor::default() }];
        fig.remove_trace(0);
        assert_eq!((fig.traces.len(), fig.traces[0].role), (1, Role::Ch2));
        assert_eq!((fig.dots.len(), fig.dots[0].trace, fig.cursors[0].trace, fig.cursors[1].trace), (1, 0, 0, 0));
        fig.remove_trace(5);
        fig.remove_trace(0);
        assert!(fig.traces.is_empty() && fig.dots.is_empty() && !render(&fig, &Look::light()).prims.is_empty());
    }

    #[test]
    fn the_values_find_a_free_place() {
        for mut fig in [filtered_square(), bode(995.0, false)] {
            let model = if fig.x_unit == "s" { Model::Exponential } else { Model::LowPass };
            let i = fig.add_fit(0, model, None, &Look::light()).unwrap();
            let look = Look::light();
            let n = fig.add_fit_note(i, &render(&fig, &look)).unwrap();
            let scene = render(&fig, &look);
            let b = note_text_box(&fig.notes[n], &scene.frame);
            let plot = scene.frame.plot;
            assert!(b.x0 >= plot.x0 && b.x1 <= plot.x1 && b.y0 >= plot.y0 && b.y1 <= plot.y1);
            for h in scene.hits.iter().filter(|h| matches!(h.item, Item::Legend | Item::Readout | Item::Table)) {
                assert!(overlap(b, h.bx) < 1.0, "over the {:?}", h.item);
            }
            let ink = Occupancy::new(&fig, scene.frame.view, [scene.frame.x_log, scene.frame.y_log, scene.frame.r_log]);
            // (the note's own corner counts as content: 25 marks)
            assert!(ink.hidden(b, plot) * ink.total < 25.0 + 0.04 * ink.total, "{} of {}", ink.hidden(b, plot) * ink.total, ink.total);
        }
    }

    #[test]
    fn a_curve_of_another_figure_keeps_its_shape() {
        // calculated there from traces that have other names here
        let mut other = filtered_square();
        let i = other.add_theory(None, &Look::light());
        other.traces[i].calc.as_mut().unwrap().formula = "ch2 - ch1".into();
        let j = other.add_theory(None, &Look::light());
        other.traces[j].calc.as_mut().unwrap().formula = "sin(2*pi*1k*t)".into();
        other.calculate();
        let drop = other.traces[i].data.y.clone();
        let mut fig = filtered_square();
        assert_eq!(add_traces(&mut fig, other, "before", false), Ok(4));
        fig.calculate();
        assert!(fig.traces[4].calc.is_none() && fig.traces[4].data.y == drop);
        assert!(fig.traces[5].is_calculated() && fig.traces[5].len() > 4000);
    }
}
