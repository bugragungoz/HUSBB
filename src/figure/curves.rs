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
    /// The part of its trace it was fitted to; none: all of it.
    pub over: Option<(f64, f64)>,
    /// The trace it was fitted to, by its place in the list; of a filter's phase, the curve fitted
    /// to its gain.
    pub of: Option<usize>,
    /// What that trace was called, once it is gone.
    pub after: String,
    /// The figure tells its values with their standard errors.
    pub errors: bool,
    /// What is wrong with the formula; the trace stays as it was.
    #[serde(skip)]
    pub error: Option<String>,
    /// What the samples were worked out from.
    #[serde(skip)]
    key: u64,
}

/// Which part of a trace a curve is fitted to.
#[derive(Clone, Copy, Debug, Default)]
struct Part {
    /// What two cursors mark.
    marked: Option<(f64, f64)>,
    /// Without them, what it was fitted to before.
    over: Option<(f64, f64)>,
    /// Else of what shows one rise or one ringing, the one nearest to here.
    near: Option<f64>,
}

/// A curve fitted to a part of a trace: to which, and from where to where it is drawn (none:
/// along everything).
struct Fitted {
    fit: Fit,
    over: Option<(f64, f64)>,
    drawn: Option<(f64, f64)>,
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
        Role::Ink => "ink".into(),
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

    /// The curve as it was fitted, with how its values are told; none for any other trace.
    fn fitted(&self) -> Option<(&Fit, &Calc)> {
        self.calc.as_deref().and_then(|c| Some((c.fit.as_ref()?, c)))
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
    /// stays as it was. What the figure says of the fitted ones follows.
    pub fn calculate(&mut self) {
        self.tell_fits();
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

    /// Takes a trace out, with the dots on it and what the figure says of it; a cursor that read
    /// it reads the first one.
    pub fn remove_trace(&mut self, i: usize) {
        if i >= self.traces.len() {
            return;
        }
        self.untell_fit(i);
        let gone = self.traces.remove(i);
        for c in self.traces.iter_mut().filter_map(|t| t.calc.as_mut()) {
            if c.of == Some(i) {
                c.after.clone_from(&gone.name);
            }
            c.of = c.of.filter(|k| *k != i).map(|k| k - usize::from(k > i));
        }
        let told = self.notes.iter_mut().filter_map(|n| n.fit.as_mut()).map(|f| &mut f.curve);
        let rows = self.table.iter_mut().filter_map(|r| if let RowSource::Fit { curve, .. } = &mut r.source { Some(curve) } else { None });
        told.chain(rows).for_each(|k| *k -= usize::from(*k > i));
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

    /// The colour and the line of a curve over trace `over`, `own` being its place when it is in
    /// the list already: the ink of the texts, as books draw a theory; where that is too much like
    /// the trace (white on yellow), of the colours that no other trace looks like the one that
    /// shows best. Those in ink are told by their lines.
    fn dress(&self, over: usize, own: Option<usize>, look: &Look) -> (Role, LineStyle) {
        let under = self.traces.get(over).map_or(look.plot, |t| look.trace(t));
        let others = || self.traces.iter().enumerate().filter(|(k, _)| Some(*k) != own).map(|(_, t)| t);
        let line = [LineStyle::Dashed, LineStyle::DashDot, LineStyle::Dotted].into_iter().find(|l| others().all(|t| t.role != Role::Ink || t.line != *l));
        if let Some(line) = line.filter(|_| unlike_colours(look.ink, under) > 0.21) {
            return (Role::Ink, line);
        }
        let free = |r: &Role| others().all(|t| t.role != *r && unlike_colours(look.trace(t), look.role(*r)) > 0.05);
        let shows = |r: &Role| look.stands_out(look.role(*r), under);
        let best = (0..look.extra.len() as u8).map(Role::Other).filter(free).max_by(|a, b| shows(a).total_cmp(&shows(b)));
        (best.unwrap_or_else(|| Role::Other(self.next_other())), LineStyle::Dashed)
    }

    /// The measured trace that calculated trace `i` lies over: the one it was fitted to, or else
    /// the one in its unit that it is most like.
    pub(super) fn lies_over(&self, i: usize) -> Option<usize> {
        let t = self.traces.get(i)?;
        let of = t.calc.as_deref()?.of.filter(|k| self.traces.get(*k).is_some_and(|o| !o.is_calculated()));
        of.or_else(|| {
            let like = |(_, o): &(usize, &Trace)| !o.is_calculated() && !o.path && o.unit == t.unit;
            self.visible().filter(like).map(|(k, o)| (k, unlike(o, t, t.shift))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k)
        })
    }

    // --- fits ---------------------------------------------------------------------------------

    /// The part between the outermost two time cursors (those that show where the data have
    /// something, as a sweep's −3 dB points, mark nothing).
    pub fn marked_span(&self) -> Option<(f64, f64)> {
        let mark = |c: &&Cursor| c.axis == CursorAxis::X && c.at.is_finite() && c.found != Some(c.at);
        let at = self.cursors.iter().filter(mark).map(|c| (c.at, c.at));
        at.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).filter(|(a, b)| b > a)
    }

    /// A curve of `model` is fitted to one rise or one ringing of trace `i`, not to several.
    fn fits_one(&self, i: usize, model: Model) -> bool {
        matches!(model, Model::Exponential | Model::Damped) && self.x_unit == "s" && self.traces.get(i).is_some_and(|t| !t.path)
    }

    /// Fits `model` to `part` of trace `i`.
    fn fitted(&self, i: usize, model: Model, part: Part) -> Result<Fitted, String> {
        let t = self.traces.get(i).ok_or("no such trace")?;
        let Part { marked, over, near } = part;
        let (x0, x1) = marked.or(over).unwrap_or_else(|| {
            let v = self.view_on_page();
            (v.x0, v.x1)
        });
        let d = &t.data;
        let there = |k: &usize| (x0..=x1).contains(&d.x[*k]);
        let (x, y): (Vec<f64>, Vec<f64>) = (0..t.len()).filter(there).map(|k| (d.x[k], d.y[k])).unzip();
        let single = self.fits_one(i, model);
        // the span it had is one rise already
        let whole = !single || marked.is_none() && over.is_some();
        let (a, b) = if whole { (0, x.len().saturating_sub(1)) } else { fit::part(model, &x, &y, near.unwrap_or((x0 + x1) / 2.0)) };
        let end = (b + 1).min(x.len());
        let mut fit = fit::fit(model, &x[a.min(end)..end], &y[a.min(end)..end], &self.x_unit, &t.unit)?;
        let others = self.traces.iter().enumerate().filter(|(k, o)| *k != i && !o.path && !o.is_calculated());
        let others: Vec<(&[f64], &[f64])> = others.map(|(_, o)| (&o.data.x[..], &o.data.y[..])).collect();
        let drawn = match model {
            // it begins at the corner it comes out of, or stays where it began; and goes on to the
            // end of its span, which is seldom right at a sample
            _ if single => {
                let start = over.filter(|_| whole).map_or(fit::Start::Corner(marked.map(|m| m.0)), |o| fit::Start::At(o.0));
                let from = fit.begins(&x, &y, (a, b), start, &others, &t.unit);
                Some((from, if marked.or(over).is_some() && b + 1 == x.len() { x1 } else { x[b] }))
            }
            // a straight line goes on a little, to show where it leads
            Model::Line if marked.or(over).is_some() => {
                let more = 0.15 * (x1 - x0);
                Some((x0 - more, x1 + more))
            }
            Model::Slope if marked.or(over).is_some() && x0 > 0.0 => {
                let more = (x1 / x0).powf(0.15);
                Some((x0 / more, x1 * more))
            }
            _ => marked.or(over),
        };
        let all = t.x_span(self.log_x()).is_none_or(|(lo, hi)| x0 <= lo && x1 >= hi);
        let over = if single { drawn } else { (!all).then_some((x0, x1)) };
        // (fitted to everything, it goes on wherever the axis does)
        let drawn = drawn.filter(|_| single || marked.is_some() || !all);
        Ok(Fitted { fit, over, drawn })
    }

    /// Fits a curve to trace `i` and adds it, dressed to show on that trace in `look`; to a
    /// filter's gain also its phase, where the figure has one. Returns where in the list the curve
    /// is.
    pub fn add_fit(&mut self, i: usize, model: Model, near: Option<f64>, look: &Look) -> Result<usize, String> {
        let Fitted { fit, over, drawn } = self.fitted(i, model, Part { marked: self.marked_span(), over: None, near })?;
        let along = axis_names(&self.x_unit)[0];
        let of = &self.traces[i];
        let (role, line) = self.dress(i, None, look);
        let at = self.traces.len();
        let calc = Calc { formula: fit.formula(along), from: drawn.map(|d| d.0), to: drawn.map(|d| d.1), over, of: Some(i), ..Calc::default() };
        let curve = Trace {
            name: fit.title(),
            role,
            line,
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
            let calc = Some(Box::new(Calc { formula, of: Some(at), ..calc }));
            let name = format!("{}, phase", fit.kind());
            (p, Trace { name, unit: t.unit.clone(), per_div: t.per_div, offset: t.offset, right: t.right, calc, ..curve.clone() })
        });
        self.traces.push(curve);
        if let Some((p, t)) = phase {
            let (role, line) = self.dress(p, None, look);
            self.traces.push(Trace { role, line, ..t });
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
    /// what the figure says of it, follow.
    pub fn fit_again(&mut self, i: usize) -> Result<(), String> {
        self.refit(i, false)
    }

    /// [`Figure::fit_again`]; with `anew`, to other data than before: cursors count only where they
    /// mark what it was fitted to, and one rise or one ringing is looked for again near the one it
    /// was fitted to, as it may be longer now.
    pub(super) fn refit(&mut self, i: usize, anew: bool) -> Result<(), String> {
        let t = self.traces.get(i).ok_or("no such trace")?;
        let calc = t.calc.as_deref().ok_or("not a fitted curve")?;
        let old = calc.fit.as_ref().ok_or("not a fitted curve")?;
        let source = calc.of.filter(|k| self.traces.get(*k).is_some_and(|t| !t.is_calculated())).ok_or("the trace it was fitted to is gone")?;
        // (a figure from before the part was noted has where the curve goes)
        let had = calc.over.or(calc.from.zip(calc.to));
        let same = |m: &(f64, f64)| had.is_some_and(|h| (m.0 - h.0).abs().max((m.1 - h.1).abs()) < 0.05 * (h.1 - h.0));
        let marked = self.marked_span().filter(|m| !anew || same(m));
        let part = match had.filter(|_| anew && marked.is_none() && self.fits_one(source, old.model)) {
            Some((a, b)) => Part { near: Some((a + b) / 2.0), ..Part::default() },
            None => Part { marked, over: had.or(Some(self.measured_x())), near: None },
        };
        let everywhere = marked.is_none() && calc.from.is_none() && calc.to.is_none();
        let Fitted { fit, over, drawn } = self.fitted(source, old.model, part)?;
        let drawn = drawn.filter(|_| !everywhere);
        let named = t.name == old.title();
        let along = axis_names(&self.x_unit)[0];
        let phase = self.phase_like(&fit, source).map(|(_, f)| f);
        let t = &mut self.traces[i];
        if named {
            t.name = fit.title();
        }
        if let Some(c) = &mut t.calc {
            (c.formula, c.from, c.to, c.over) = (fit.formula(along), drawn.map(|d| d.0), drawn.map(|d| d.1), over);
            c.fit = Some(fit);
        }
        for c in self.traces.iter_mut().filter_map(|t| t.calc.as_mut()).filter(|c| c.of == Some(i)) {
            if let Some(f) = &phase {
                (c.formula, c.from, c.to, c.over) = (f.clone(), drawn.map(|d| d.0), drawn.map(|d| d.1), over);
            }
        }
        self.calculate();
        Ok(())
    }

    /// What the trace is called that `calc` was fitted to; nothing where it has no name.
    fn fitted_to<'a>(&'a self, calc: &'a Calc) -> &'a str {
        calc.of.and_then(|k| self.traces.get(k)).map_or(calc.after.as_str(), |t| t.name.as_str()).trim()
    }

    /// The equation of fitted curve `i` and below it its values, `columns` of them on a line, for a
    /// note on the figure.
    pub fn fit_text(&self, i: usize, columns: usize) -> Option<String> {
        let (fit, calc) = self.traces.get(i)?.fitted()?;
        let name = Some(self.fitted_to(calc)).filter(|n| !n.is_empty()).unwrap_or("y");
        let told: Vec<String> = fit.told(calc.errors).iter().map(|(n, v)| format!("{n} = {v}")).collect();
        let values = told.chunks(columns.max(1)).map(|c| c.join(",  "));
        Some([fit.equation(name, axis_names(&self.x_unit)[0])].into_iter().chain(values).collect::<Vec<_>>().join("\n"))
    }

    /// Whether a note tells the values of curve `i`, and whether the table does.
    pub fn fit_told(&self, i: usize) -> [bool; 2] {
        let row = |r: &Row| matches!(r.source, RowSource::Fit { curve, .. } if curve == i);
        [self.notes.iter().any(|n| n.fit.is_some_and(|f| f.curve == i)), self.table.iter().any(row)]
    }

    /// Takes what the figure says of fitted curve `i` off it.
    fn untell_fit(&mut self, i: usize) {
        self.remove_fit_note(i);
        self.remove_fit_rows(i);
    }

    pub fn remove_fit_note(&mut self, i: usize) {
        self.notes.retain(|n| n.fit.is_none_or(|f| f.curve != i));
    }

    pub fn remove_fit_rows(&mut self, i: usize) {
        self.table.retain(|r| !matches!(r.source, RowSource::Fit { curve, .. } if curve == i));
    }

    /// Writes what the notes and the table say of the fitted curves as it is now. Of a curve
    /// whose formula was changed by hand nothing holds any more: it goes.
    fn tell_fits(&mut self) {
        let others: Vec<usize> = (0..self.traces.len()).filter(|i| self.traces[*i].fitted().is_none()).collect();
        others.into_iter().for_each(|i| self.untell_fit(i));
        // (of a curve that was never there, in a file changed by hand, the words stay as they are)
        let there = self.traces.len();
        self.notes.iter_mut().filter(|n| n.fit.is_some_and(|f| f.curve >= there)).for_each(|n| n.fit = None);
        let lost = |r: &&mut Row| matches!(r.source, RowSource::Fit { curve, .. } if curve >= there);
        self.table.iter_mut().filter(lost).for_each(|r| r.source = RowSource::Own);
        for n in 0..self.notes.len() {
            if let Some(text) = self.notes[n].fit.and_then(|f| self.fit_text(f.curve, f.columns)) {
                self.notes[n].text = text;
            }
        }
        for n in 0..self.table.len() {
            let RowSource::Fit { curve, value } = &self.table[n].source else { continue };
            let Some((fit, calc)) = self.traces.get(*curve).and_then(Trace::fitted) else { continue };
            let of = [self.fitted_to(calc), "fit"].join(" ");
            let (name, told) = (format!("{value} ({})", of.trim()), fit.value_called(value, calc.errors).unwrap_or_default());
            let row = &mut self.table[n];
            row.value = told;
            *if row.was.is_some() { row.was.get_or_insert_default() } else { &mut row.name } = name;
        }
    }

    /// Puts the values of fitted curve `i` into the table, each in a row of its own.
    pub fn add_fit_rows(&mut self, i: usize) {
        let Some((fit, _)) = self.traces.get(i).and_then(Trace::fitted) else { return };
        // (where it starts says nothing without the equation)
        let told: Vec<String> = fit.told(false).into_iter().map(|(n, _)| n).filter(|n| n != "t_0").collect();
        self.open_table();
        self.table.extend(told.into_iter().map(|value| Row { source: RowSource::Fit { curve: i, value }, ..Row::default() }));
        self.tell_fits();
    }

    /// Shows the table for a row that is asked for. In a figure without one that is no wish for
    /// what was measured: those rows wait in the list.
    pub fn open_table(&mut self) {
        if self.table_place == Place::Off {
            self.table_place = Place::Right;
            self.table.iter_mut().for_each(|r| r.hidden = true);
        }
    }

    /// Puts the equation and the values of fitted curve `i` on the figure drawn in `look`, where
    /// and in as many columns as they hide the least, and near the curve. Returns the note.
    pub fn add_fit_note(&mut self, i: usize, look: &Look) -> Option<usize> {
        let (fit, calc) = self.traces.get(i)?.fitted()?;
        let usual = if fit.told(calc.errors).len() > 5 { 2 } else { 1 };
        let own = self.notes.len();
        // the other boxes make room for the note, and the plot may change with them: once more,
        // until it stays
        let mut plot = None;
        for _ in 0..4 {
            let scene = render(self, look);
            if plot.replace(scene.frame.plot) == Some(scene.frame.plot) {
                break;
            }
            self.notes.truncate(own);
            let note = |columns: usize| {
                let mut n = Note { text: self.fit_text(i, columns)?, size: 16.0, plain_edge: true, fit: Some(FitNote { curve: i, columns }), ..Note::default() };
                // (as wide as in the figure's own typeface)
                let (cost, at) = fonts::with_face(self.face, || free_place(self, &scene, &n, i));
                (n.a, n.b) = (at, at);
                Some((cost + if columns == usual { 0.0 } else { 0.3 }, n))
            };
            let best = COLUMNS.into_iter().filter_map(note).min_by(|a, b| a.0.total_cmp(&b.0))?;
            self.notes.push(best.1);
        }
        Some(own)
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
                (self.traces[i].role, self.traces[i].line) = self.dress(over, Some(i), look);
            }
        }
        self.calculate();
        at
    }
}

/// In how many columns the values of a fit can stand in a note.
const COLUMNS: [usize; 3] = [1, 2, 3];

/// Where note `n`, not in `fig` yet, hides the least of the figure, and there the nearest to the
/// middle of trace `by`: what it costs, and its corner in the units of the view.
fn free_place(fig: &Figure, scene: &Scene, n: &Note, by: usize) -> (f32, [f64; 2]) {
    let f = &scene.frame;
    let size = note_text_box(n, f);
    let (w, h) = (size.w(), size.h());
    let ink = Occupancy::new(fig, f);
    let others: Vec<Bx> = scene.hits.iter().filter(|hit| hit.item != Item::Note(fig.notes.len())).map(|hit| hit.bx).collect();
    let area = f.plot.expand(-10.0 * f.k);
    // a place that hides nothing is better than any that hides something, however near
    let over = |share: f32, weight: f32| if share > 0.001 { 1.0 + weight * share } else { 0.0 };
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
            let boxes: f32 = others.iter().map(|o| overlap(b.expand(4.0 * f.k), *o)).sum::<f32>() / (w * h).max(1.0);
            let away = (b.center()[0] - near[0]).hypot(b.center()[1] - near[1]) / f.plot.w().hypot(f.plot.h());
            let cost = over(ink.hidden(b.expand(4.0 * f.k), f.plot), 40.0) + over(boxes, 8.0) + away;
            if cost < best.0 {
                best = (cost, [x, y]);
            }
        }
    }
    (best.0, [f.x_at(best.1[0]), f.y_at(best.1[1])])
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
        // in ink, as a book draws it
        assert_eq!((t.role, Look::light().trace(t)), (Role::Ink, Look::light().ink));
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
        // told from the first by its line, and the fourth by a colour that no trace looks like
        assert_eq!((fig.traces[j].role, fig.traces[j].line), (Role::Ink, LineStyle::DashDot));
        let more: Vec<usize> = (0..2).map(|_| fig.add_theory(None, &Look::light())).collect();
        assert_eq!((fig.traces[more[0]].role, fig.traces[more[0]].line), (Role::Ink, LineStyle::Dotted));
        let (last, before) = fig.traces.split_last().unwrap();
        let look = Look::light();
        assert!(last.line == LineStyle::Dashed && before.iter().all(|t| unlike_colours(look.trace(t), look.trace(last)) > 0.05), "{:?}", last.role);
        assert_eq!((fig.lies_over(i), fig.lies_over(0)), (Some(0), None));
        // where ink would not show on the trace, in the colour that does
        let mut white = filtered_square();
        white.traces[0].color = Some(look.ink);
        let k = white.add_theory(Some(named("RC charge")), &look);
        assert!(matches!(white.traces[k].role, Role::Other(_)), "{:?}", white.traces[k].role);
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
        assert_eq!(back.fit_text(i, 1), fig.fit_text(i, 1));
        assert!(back.fit_text(i, 1).unwrap().starts_with("Gain = "));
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
        // a fall begins with the edge of the input that sets it off, not a sample beside it
        let mut before = filtered_square();
        let j = before.add_fit(0, Model::Exponential, Some(-0.3e-3), &Look::light()).unwrap();
        assert!((calc(&before, j).from.unwrap() + 0.5e-3).abs() < 1e-12 && (tau(&before, j) / TAU - 1.0).abs() < 0.03, "{:?}", calc(&before, j).from);
        // between two cursors, and once more after they moved; its values on the figure follow
        fig.cursors = vec![Cursor { at: -0.48e-3, ..Cursor::default() }, Cursor { at: -0.1e-3, ..Cursor::default() }];
        let n = fig.add_fit_note(i, &Look::light()).unwrap();
        let first = fig.notes[n].text.clone();
        assert!(first.starts_with("CH1 = V_{\u{221e}} + ") && first.contains("\n\u{3c4} = ") && first.contains("\nR^2 = 0.99"), "{first}");
        fig.fit_again(i).unwrap();
        // (from the one cursor to the other, though neither is at a sample)
        assert_eq!((calc(&fig, i).from, calc(&fig, i).to), (Some(-0.48e-3), Some(-0.1e-3)));
        assert!((tau(&fig, i) / TAU - 1.0).abs() < 0.04, "{}", tau(&fig, i));
        assert!(fig.notes[n].text != first && COLUMNS.iter().any(|c| fig.fit_text(i, *c).as_ref() == Some(&fig.notes[n].text)));
        assert_eq!(fig.traces[i].name, calc(&fig, i).fit.as_ref().unwrap().title());
        // without them, over the span it had
        let (from, to) = (calc(&fig, i).from, calc(&fig, i).to);
        fig.cursors.clear();
        fig.fit_again(i).unwrap();
        assert_eq!(calc(&fig, i).to, to);
        assert!((calc(&fig, i).from.unwrap() - from.unwrap()).abs() < 1e-9);
        // the wave itself is no exponential, and says so
        assert!(fig.add_fit(9, Model::Sine, None, &Look::light()).is_err());
        assert_eq!(fig.traces.len(), 3);
    }

    #[test]
    fn what_the_figure_says_of_a_fit_stays_with_it() {
        let rows = |fig: &Figure| fig.table.iter().filter(|r| !r.hidden).map(|r| format!("{}: {}", r.name, r.value)).collect::<Vec<_>>();
        let mut fig = filtered_square();
        fig.table = vec![Row { name: "Frequency CH1".into(), value: "1.000kHz".into(), role: Some(Role::Ch1), ..Row::default() }];
        // (two curves, so that one has another number after the first is gone)
        let first = fig.add_fit(1, Model::Line, None, &Look::light()).unwrap();
        let i = fig.add_fit(0, Model::Exponential, Some(0.2e-3), &Look::light()).unwrap();
        assert_eq!(fig.fit_told(i), [false, false]);
        let n = fig.add_fit_note(i, &Look::light()).unwrap();
        fig.add_fit_rows(i);
        assert_eq!((fig.fit_told(i), fig.fit_told(first)), ([true, true], [false, false]));
        let named: Vec<&str> = fig.table.iter().map(|r| r.name.as_str()).collect();
        // not where it starts, which means nothing without the equation
        assert_eq!(named, ["Frequency CH1", "\u{3c4} (CH1 fit)", "V_0 (CH1 fit)", "V_{\u{221e}} (CH1 fit)", "R^2 (CH1 fit)"]);
        assert_eq!(fig.table[1].value, calc(&fig, i).fit.as_ref().unwrap().value_called("\u{3c4}", false).unwrap());
        // a row with a name of one's own keeps it, a trace with a new name is called by it, and the
        // errors come with all of them
        (fig.table[3].name, fig.table[3].was) = ("End".into(), Some(fig.table[3].name.clone()));
        fig.traces[0].name = "V_out".into();
        fig.traces[i].calc.as_mut().unwrap().errors = true;
        fig.calculate();
        let told = rows(&fig);
        assert!(told[1].starts_with("\u{3c4} (V_out fit): (1") && told[1].contains(" \u{b1} ") && told[1].ends_with(") \u{b5}s"), "{told:?}");
        assert!(told[3].starts_with("End: (3.") && fig.table[3].was.as_deref() == Some("V_{\u{221e}} (V_out fit)"), "{told:?}");
        assert!(fig.notes[n].text.starts_with("V_out = ") && fig.notes[n].text.contains("\n\u{3c4} = (1"), "{}", fig.notes[n].text);
        // fitted again to another part, the other curve gone before it, and through a file
        fig.cursors = vec![Cursor { at: -0.48e-3, ..Cursor::default() }, Cursor { at: -0.1e-3, ..Cursor::default() }];
        fig.fit_again(i).unwrap();
        assert!(rows(&fig)[1] != told[1]);
        fig.remove_trace(first);
        let i = i - 1;
        assert_eq!((fig.fit_told(i), fig.table[1].source.clone()), ([true, true], RowSource::Fit { curve: i, value: "\u{3c4}".into() }));
        let mut back = read(&write(&fig).unwrap()).unwrap();
        back.calculate();
        assert_eq!((rows(&back), &back.notes[n].text), (rows(&fig), &fig.notes[n].text));
        // what it was fitted to is gone: it is still called by that name
        let mut alone = fig.clone();
        alone.remove_trace(0);
        assert!(alone.notes[n].text.starts_with("V_out = ") && rows(&alone)[1] == rows(&fig)[1], "{:?}", rows(&alone));
        // a file that tells of a curve it does not have keeps the words, and no more than those
        let lost = write(&fig).unwrap().replace(&format!("curve: {i}"), "curve: 7");
        let lost = read(&lost).unwrap();
        assert_eq!((rows(&lost), &lost.notes[n].text, lost.notes[n].fit), (rows(&fig), &fig.notes[n].text, None));
        assert!(lost.table[1..].iter().all(|r| r.source == RowSource::Own));
        // with the formula changed by hand nothing of it holds, and it goes, as with the curve
        let mut by_hand = fig.clone();
        by_hand.traces[i].calc.as_mut().unwrap().fit = None;
        by_hand.calculate();
        fig.remove_trace(i);
        for f in [&by_hand, &fig] {
            assert_eq!((rows(f), f.notes.len()), (vec!["Frequency CH1: 1.000kHz".to_string()], 0));
        }
    }

    #[test]
    fn a_figure_without_a_table_gets_one_for_what_is_asked_for() {
        let mut fig = filtered_square();
        fig.table = vec![Row { name: "Frequency CH1".into(), value: "1.000kHz".into(), ..Row::default() }];
        fig.table_place = Place::Off;
        let i = fig.add_fit(0, Model::Exponential, Some(0.2e-3), &Look::light()).unwrap();
        fig.add_fit_rows(i);
        // (what was measured had been left out, and stays so)
        assert_eq!((fig.table_place, fig.table.iter().filter(|r| !r.hidden).count()), (Place::Right, 4));
        fig.remove_fit_rows(i);
        fig.table[0].hidden = false;
        fig.add_fit_rows(i);
        assert_eq!(fig.table.iter().filter(|r| !r.hidden).count(), 5);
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
            assert_eq!([(gain.role, gain.line), (phase.role, phase.line)], [(Role::Ink, LineStyle::Dashed), (Role::Ink, LineStyle::DashDot)]);
            for (x, y) in fig.traces[1].data.x.iter().zip(&fig.traces[1].data.y) {
                let v = phase.value_on(*x, true).unwrap();
                assert!((v - y).abs() < 2.5, "{x} Hz: {v}, not {y}");
            }
            // of one decade alone, marked with cursors: the slope, a straight line on a log axis
            fig.cursors = vec![Cursor { at: 1e4, ..Cursor::default() }, Cursor { at: 1e6, ..Cursor::default() }];
            let s = fig.add_fit(0, Model::Slope, None, &Look::light()).unwrap();
            assert!(["Slope \u{2212}19.9", "Slope \u{2212}20.0"].iter().any(|n| fig.traces[s].name.starts_with(n)), "{}", fig.traces[s].name);
            assert_eq!(fig.traces.len(), 5);
            // a second filter has a phase of its own
            fig.cursors.clear();
            let j = fig.add_fit(0, Model::LowPass, None, &Look::light()).unwrap();
            let second = calc(&fig, j + 1).clone();
            assert_eq!((calc(&fig, i).of, calc(&fig, i + 1).of, calc(&fig, j).of, second.of), (Some(0), Some(i), Some(0), Some(j)));
            // the phase follows the gain
            fig.cursors = vec![Cursor { at: 100.0, ..Cursor::default() }, Cursor { at: 1e5, ..Cursor::default() }];
            fig.fit_again(i).unwrap();
            assert_eq!((calc(&fig, i + 1).from, calc(&fig, i + 1).to), (Some(100.0), Some(1e5)));
            assert_eq!(calc(&fig, j + 1).formula, second.formula);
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
        // curves fitted to both: one loses its trace, the other keeps it
        let look = Look::light();
        let i = fig.add_fit(0, Model::Exponential, Some(0.2e-3), &look).unwrap();
        fig.add_fit(1, Model::Line, None, &look).unwrap();
        fig.remove_trace(0);
        assert_eq!((fig.traces.len(), fig.traces[0].role), (3, Role::Ch2));
        assert_eq!((fig.dots.len(), fig.dots[0].trace, fig.cursors[0].trace, fig.cursors[1].trace), (1, 0, 0, 0));
        assert_eq!((calc(&fig, i - 1).of, calc(&fig, i).of), (None, Some(0)));
        assert_eq!((fig.fit_again(i - 1), fig.fit_again(i)), (Err("the trace it was fitted to is gone".into()), Ok(())));
        fig.remove_trace(5);
        (0..3).for_each(|_| fig.remove_trace(0));
        assert!(fig.traces.is_empty() && fig.dots.is_empty() && !render(&fig, &Look::light()).prims.is_empty());
    }

    #[test]
    fn the_values_find_a_free_place() {
        let cursors = |at: [f64; 2]| at.map(|at| Cursor { at, ..Cursor::default() }).to_vec();
        // on a page with less room, in another typeface, there is no free place but one that is
        // nearly free
        let marked = Figure { style: Style::Plot, cursors: cursors([-0.5e-3, -0.35e-3]), text: 1.65, face: Face::Serif, ..filtered_square() };
        for (mut fig, most) in [(filtered_square(), 0.0), (bode(995.0, false), 0.0), (marked, 0.01)] {
            fig.fit();
            let model = if fig.x_unit == "s" { Model::Exponential } else { Model::LowPass };
            let look = Look::light();
            let i = fig.add_fit(0, model, None, &look).unwrap();
            let n = fig.add_fit_note(i, &look).unwrap();
            assert_eq!((n, fig.notes.len()), (0, 1));
            let scene = render(&fig, &look);
            let b = fonts::with_face(fig.face, || note_text_box(&fig.notes[n], &scene.frame));
            let plot = scene.frame.plot;
            assert!(b.x0 >= plot.x0 && b.x1 <= plot.x1 && b.y0 >= plot.y0 && b.y1 <= plot.y1);
            for h in scene.hits.iter().filter(|h| matches!(h.item, Item::Legend | Item::Readout | Item::Table)) {
                assert!(overlap(b, h.bx) < 1.0, "over the {:?}", h.item);
            }
            let ink = Occupancy::new(&Figure { notes: Vec::new(), ..fig.clone() }, &scene.frame);
            assert!(ink.hidden(b, plot) <= most, "{} of the traces under the note", ink.hidden(b, plot));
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
        other.add_fit(1, Model::Line, None, &Look::light()).unwrap();
        let mut fig = filtered_square();
        assert_eq!(add_traces(&mut fig, other, "before", false), Ok(5));
        fig.calculate();
        assert!(fig.traces[4].calc.is_none() && fig.traces[4].data.y == drop);
        assert!(fig.traces[5].is_calculated() && fig.traces[5].len() > 4000);
        // and a fit knows its trace here
        assert_eq!((calc(&fig, 6).of, fig.fit_again(6)), (Some(3), Ok(())));
    }

    #[test]
    fn black_ink_shows_a_curve_on_its_trace() {
        let mut fig = filtered_square();
        let i = fig.add_fit(0, Model::Exponential, Some(0.2e-3), &Look::light()).unwrap();
        let (black, _) = in_black(&fig, &Look::black());
        let line = |k: usize| (black.traces[k].line, black.traces[k].color.unwrap());
        // black dashes on a grey trace, and the other trace black as ever
        assert_eq!([line(0), line(1), line(i)], [(LineStyle::Solid, INKS[1]), (LineStyle::Solid, INKS[0]), (LineStyle::Dashed, INKS[0])]);
        // the measured phase below the phase of a filter as well
        let mut fig = bode(995.0, false);
        fig.add_fit(0, Model::LowPass, None, &Look::light()).unwrap();
        let (black, _) = in_black(&fig, &Look::black());
        let inks: Vec<(LineStyle, Rgba)> = black.traces.iter().map(|t| (t.line, t.color.unwrap())).collect();
        assert!(inks[..2].iter().all(|(_, c)| *c != INKS[0]) && inks[2..].iter().all(|(_, c)| *c == INKS[0]), "{inks:?}");
        assert!((0..4).all(|a| (0..a).all(|b| inks[a] != inks[b])), "{inks:?}");
    }
}
