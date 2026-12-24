//! New data in a finished figure: the words, the notes, the page and the looks of the traces stay,
//! and what was read from the data is read again.

use super::*;
use std::borrow::Cow;

/// Where the data of a figure are from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    /// Not noted (a figure put together from parts).
    #[default]
    Unknown,
    /// The record on the scope screen, its spectrum, its harmonics, one channel against the other.
    Screen,
    Spectrum,
    Harmonics,
    /// What each harmonic carries of the power.
    Power,
    /// The fundamentals as arrows.
    Phasors,
    Xy,
    /// A frequency response.
    Bode,
    /// A graph of the Graphs view, by its kind.
    Graph(String),
    File,
}

/// Where the data of a figure are from and what was written about them when it was made. What still
/// stands as it was written follows new data; what was typed over it stays.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Made {
    pub from: Origin,
    title: String,
    subtitle: String,
    pub source: String,
    x_unit: String,
    /// The view it was made with, in the units of that style, and whether its limits across and up
    /// were worked out for the data, not chosen.
    view: View,
    style: Style,
    auto: [bool; 2],
}

/// A trace's data as they came: what they are called there, and their scale on the scope (0 per
/// division: from a file, which has none).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Given {
    pub name: String,
    per_div: f64,
    offset: f64,
}

impl Given {
    fn of(t: &Trace) -> Given {
        Given { name: t.name.clone(), per_div: t.per_div, offset: t.offset }
    }
}

/// What the data of `t` are called where they are from.
fn called(t: &Trace) -> &str {
    t.given.as_ref().map_or(&t.name, |g| &g.name)
}

fn is_channel(r: Role) -> bool {
    matches!(r, Role::Ch1 | Role::Ch2 | Role::Math)
}

/// `a` and `b` are the same limits, but for the last digits.
fn alike(a: (f64, f64), b: (f64, f64)) -> bool {
    let near = 1e-3 * (b.1 - b.0).abs();
    (a.0 - b.0).abs() <= near && (a.1 - b.1).abs() <= near
}

/// Which of the places `free` is nearest to `at`; in decades on a log axis.
fn nearest(free: impl Iterator<Item = f64>, at: f64, log: bool) -> Option<usize> {
    let far = |x: f64| if log && x > 0.0 && at > 0.0 { (x / at).ln().abs() } else { (x - at).abs() };
    free.enumerate().min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map(|(k, _)| k)
}

/// Whether the limits of a view follow the data: across, up over what shows along the axis, and up
/// over the whole record (as when it was zoomed later).
pub(super) struct Follows {
    pub x: bool,
    pub y: bool,
    pub y_of_all: bool,
    /// Not as [`Figure::fit`] has them, but as the figure was made: across, up.
    made: [bool; 2],
}

/// The axis along, the left and the right one.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    X,
    Left,
    Right,
}

/// How much of the view some data take in a direction, and how much of them lies outside of it.
#[derive(Clone, Copy)]
struct Filled {
    of_view: f64,
    outside: f64,
}

impl Trace {
    /// Scope style: data without a scale of their own, in the place of some that went from `was.0`
    /// to `was.1`, are drawn at the scale those had, unless they leave the screen or are flat on
    /// it; then about as tall as those were, and where they were.
    fn stay_as_tall(&mut self, was: Option<(f64, f64)>) {
        let at = |v: f64| self.y_of(Style::Scope, v);
        let (Some(was), Some((x0, x1))) = (was.map(|(a, b)| (at(a), at(b))), self.x_range()) else { return };
        let Some((lo, hi)) = self.extent(x0, x1) else { return };
        let (a, b) = (at(lo), at(hi));
        let tall = was.1 - was.0;
        if a.min(b) >= was.0.min(-4.0) - 0.1 && a.max(b) <= was.1.max(4.0) + 0.1 && (b - a).abs() >= 0.25 * tall.abs() || hi <= lo {
            return;
        }
        let per_div = ceil_125((hi - lo) / tall.abs().max(0.5));
        (self.per_div, self.offset) = (per_div, (((was.0 + was.1) / 2.0 - (lo + hi) / 2.0 / per_div) * 5.0).round() / 5.0);
    }
}

impl Figure {
    /// Notes that the figure was made of data `from` there, for [`Figure::renew`].
    pub fn made_from(mut self, from: Origin) -> Figure {
        let scaled = from != Origin::File;
        let (fitted, view, style) = (self.follows(), self.view, self.style);
        let auto = [fitted.x, fitted.y];
        self.made =
            Made { from, title: self.title.clone(), subtitle: self.subtitle.clone(), source: self.source.clone(), x_unit: self.x_unit.clone(), view, style, auto };
        for t in self.traces.iter_mut().filter(|t| !t.is_calculated()) {
            let (per_div, offset) = if scaled { (t.per_div, t.offset) } else { (0.0, 0.0) };
            t.given = Some(Given { name: t.name.clone(), per_div, offset });
        }
        self
    }

    /// What the table calls `r`: a measurement of a channel that has another name in this figure
    /// goes by that name too, unless the row has got one of its own.
    pub fn row_name<'a>(&self, r: &'a Row) -> Cow<'a, str> {
        let own = r.source != RowSource::Measured || r.was.is_some();
        let renamed = |t: &'_ &Trace| is_channel(t.role) && !called(t).trim().is_empty() && !t.name.trim().is_empty() && called(t) != t.name;
        let renamed: Vec<&Trace> = if own { Vec::new() } else { self.traces.iter().filter(renamed).collect() };
        if renamed.is_empty() {
            return Cow::Borrowed(&r.name);
        }
        // whole words, and all of them at once: two channels may have changed names
        let in_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let (mut out, mut rest) = (String::with_capacity(r.name.len()), r.name.as_str());
        while let Some(c) = rest.chars().next() {
            let starts = !in_word(out.chars().next_back());
            let here = |t: &&&Trace| rest.strip_prefix(called(t).trim()).is_some_and(|after| !in_word(after.chars().next()));
            match renamed.iter().filter(|_| starts).filter(here).max_by_key(|t| called(t).len()) {
                Some(t) => {
                    out.push_str(t.name.trim());
                    rest = &rest[called(t).trim().len()..];
                }
                None => {
                    out.push(c);
                    rest = &rest[c.len_utf8()..];
                }
            }
        }
        Cow::Owned(out)
    }

    /// Notes of a figure made just now ([`Figure::made_from`]) whether its limits across and up are
    /// for these data only, and others for new ones.
    pub fn following(mut self, across: bool, up: bool) -> Figure {
        self.made.auto = [across, up];
        self
    }

    /// Works out for a figure from before it was noted where its data are from, by its axes and
    /// the names HUSBB gives.
    pub(super) fn guess_origin(&mut self) {
        let has = |name: &str| self.traces.iter().any(|t| t.name == name && !is_channel(t.role));
        let channels = self.traces.iter().any(|t| is_channel(t.role) && !t.is_calculated());
        let from = match self.x_unit.as_str() {
            "s" if channels => Origin::Screen,
            "Hz" if channels => Origin::Spectrum,
            "Hz" if has("Gain") && has("Phase") => Origin::Bode,
            "V" if self.traces.iter().any(|t| t.path) && !self.info.is_empty() => Origin::Xy,
            _ => Origin::File,
        };
        // the words that only a program writes; a title may be anybody's
        let written = |text: &str, signs: &[&str]| if signs.iter().any(|s| text.contains(s)) { text.to_string() } else { String::new() };
        let all = matches!(from, Origin::File | Origin::Xy);
        let own = |t: &&mut Trace| !t.is_calculated() && (all || is_channel(t.role) || from == Origin::Bode && matches!(t.name.as_str(), "Gain" | "Phase"));
        self.traces.iter_mut().filter(own).for_each(|t| t.given = Some(Given::of(t)));
        self.made = Made {
            title: String::new(),
            subtitle: written(&self.subtitle, &[" window  \u{b7}  RBW ", " points"]),
            source: written(&self.source, &["  \u{b7}  20", ".csv", ".txt", ".tsv"]),
            x_unit: self.x_unit.clone(),
            from,
            ..Made::default()
        };
    }

    /// Which trace of `new` has the new data of trace `i`: the one called as its data were, or of
    /// the same channel; in the same unit.
    fn counterpart(&self, i: usize, new: &Figure) -> Option<usize> {
        let t = self.traces.get(i)?;
        let given = t.given.as_ref().filter(|_| !t.is_calculated())?;
        let fits = |n: &Trace| n.unit == t.unit && !n.is_calculated() && !n.is_empty();
        let other = |n: &Trace| n.role != t.role && is_channel(n.role) && is_channel(t.role);
        let named = new.traces.iter().position(|n| called(n) == given.name && fits(n) && !other(n));
        named.or_else(|| {
            // a channel with another name now: the first, the second trace of that channel
            let own = |f: &Figure| (0..f.traces.len()).filter(|k| f.traces[*k].role == t.role && f.traces[*k].given.is_some()).collect::<Vec<_>>();
            let at = own(self).iter().position(|k| *k == i).filter(|_| is_channel(t.role))?;
            own(new).get(at).copied().filter(|k| fits(&new.traces[*k]))
        })
    }

    fn runs_to_and_fro(&self) -> bool {
        self.visible().any(|(_, t)| t.path)
    }

    pub(super) fn follows(&self) -> Follows {
        let v = self.view;
        let across = |w: &View| alike((v.x0, v.x1), (w.x0, w.x1));
        let up = |w: &View| alike((v.y0, v.y1), (w.y0, w.y1)) && (!self.has_right() || alike((v.r0, v.r1), (w.r0, w.r1)));
        let made = [self.made.auto[0] && across(&self.made.view), self.made.auto[1] && self.made.style == self.style && up(&self.made.view)];
        let mut all = self.clone();
        all.fit();
        let (x, y_of_all) = (across(&all.view), up(&all.view));
        if !self.runs_to_and_fro() {
            all.view = v;
            all.fit_y();
        }
        Follows { x, y: up(&all.view), y_of_all, made }
    }

    fn filled(&self, side: Side) -> Option<Filled> {
        let v = self.drawn_view();
        let ((from, to), log, data) = match side {
            Side::X => ((v.x0, v.x1), self.log_x(), self.data_x()),
            Side::Left => ((v.y0, v.y1), self.log_y(), self.data_y(false)),
            Side::Right => ((v.r0, v.r1), self.log_right(), self.data_y(true)),
        };
        let (a, b) = (axis_frac(data?.0, from, to, log), axis_frac(data?.1, from, to, log));
        let of_view = (b.min(1.0) - a.max(0.0)).max(0.0);
        let outside = if b - a > 1e-9 { 1.0 - of_view / (b - a) } else { f64::from(!(0.0..=1.0).contains(&a)) };
        Some(Filled { of_view, outside })
    }

    /// The view suits the data on the sides `sides` as well as it did those before, `was`.
    fn suits(&self, sides: &[Side], was: &[Option<Filled>]) -> bool {
        sides.iter().zip(was).all(|(side, was)| {
            let (Some(is), Some(was)) = (self.filled(*side), was) else { return true };
            is.outside <= was.outside + 0.02 && is.of_view >= (was.of_view / 2.0).min(1.0 / 3.0)
        })
    }

    /// Puts the data of `new` in the place of this figure's: another record, measured or read in
    /// the same way. What was done to the figure stays - the words, the notes, the cursors, the
    /// names and the looks of the traces, and the scales as long as the new data suit them. What
    /// was read from the data is read again: the measurements, the scope's settings, what was found
    /// in them (a −3 dB point, a peak) and the fitted curves. Returns what the new data do not
    /// have, which goes.
    pub fn renew(&mut self, mut new: Figure) -> Result<Vec<String>, String> {
        if new.style != self.style {
            // (its view and its notes in the units of this one)
            new.set_style(self.style);
            let from = std::mem::take(&mut new.made.from);
            new = new.made_from(from);
        }
        let unit = if self.made.from == Origin::Unknown { &self.x_unit } else { &self.made.x_unit };
        if *unit != new.x_unit {
            let say = |u: &str| if u.is_empty() { "no unit".to_string() } else { u.to_string() };
            return Err(format!("its horizontal axis is in {}, the figure's in {}", say(&new.x_unit), say(unit)));
        }
        let own: Vec<(usize, Option<usize>)> =
            (0..self.traces.len()).filter(|i| self.traces[*i].given.is_some() && !self.traces[*i].is_calculated()).map(|i| (i, self.counterpart(i, &new))).collect();
        if own.iter().all(|(_, k)| k.is_none()) {
            let with_unit = |t: &Trace| if t.unit.is_empty() { called(t).to_string() } else { format!("{} ({})", called(t), t.unit) };
            let all = |names: Vec<String>| names.join(", ");
            let (ours, theirs) = (all(own.iter().map(|(i, _)| with_unit(&self.traces[*i])).collect()), all(new.traces.iter().map(with_unit).collect()));
            return Err(if ours.is_empty() { "the figure has no data of its own".into() } else { format!("its data are {theirs}, the figure's {ours}") });
        }
        let follows = self.follows();
        let was = [Side::Left, Side::Right, Side::X].map(|side| self.filled(side));
        let old_view = self.view_on_page();
        let mut gone = self.renew_rows(&new);

        // the samples, on the scale of the scope where that is another one now
        for (i, k) in own.iter().filter_map(|(i, k)| Some((*i, (*k)?))) {
            self.renew_trace(i, &new.traces[k]);
        }
        self.renew_marks(&new, &own);

        // what has no data any more, with the curves fitted to it
        let mut out: Vec<usize> = own.iter().filter(|(_, k)| k.is_none()).map(|(i, _)| *i).collect();
        gone.splice(0..0, out.iter().map(|i| self.traces[*i].name.clone()));
        self.with_curves(&mut out);
        self.take_out(out);

        // along: as before where the new data go that far
        let (log, x) = (self.log_x(), (self.view.x0, self.view.x1));
        let theirs = new.view;
        let covers = |f: &Figure, x: (f64, f64)| {
            let ends = f.data_x().map(|(a, b)| (axis_frac(a, x.0, x.1, log), axis_frac(b, x.0, x.1, log)));
            ends.is_some_and(|(a, b)| b.min(1.0) - a.max(0.0) >= 0.5)
        };
        let mut measured = self.clone();
        measured.traces.retain(|t| !t.is_calculated());
        let xy = self.runs_to_and_fro();
        if !xy && (follows.x || follows.made[0] || !covers(&measured, x)) {
            let theirs = (theirs.x0, theirs.x1);
            if !follows.x && covers(&measured, theirs) {
                (self.view.x0, self.view.x1) = theirs;
            } else {
                measured.fit_x();
                (self.view.x0, self.view.x1) = (measured.view.x0, measured.view.x1);
            }
        }
        self.renew_limits();
        self.calculate();

        // the curves, fitted to the new data
        let renewed = |f: &Figure, i: usize| f.traces[i].calc.as_deref().is_some_and(|c| c.fit.is_some() && c.of.is_some_and(|k| f.traces[k].given.is_some()));
        let mut lost: Vec<usize> = (0..self.traces.len()).filter(|i| renewed(self, *i) && self.refit(*i, true).is_err()).collect();
        gone.extend(lost.iter().filter_map(|i| self.traces[*i].calc.as_ref()?.fit.as_ref()).map(|f| format!("{} (fit)", f.kind())));
        self.with_curves(&mut lost);
        self.take_out(lost);
        if follows.x && !xy {
            self.fit_x();
        }

        // up: as before where the new data are about as large
        let x = (self.view.x0, self.view.x1);
        let up: &[Side] = if self.has_right() { &[Side::Left, Side::Right] } else { &[Side::Left] };
        if xy {
            // (one channel against another: both ways at once)
            let as_was = !(follows.x && follows.y || follows.made == [true; 2]) && self.suits(&[Side::Left, Side::X], &[was[0], was[2]]);
            if !as_was {
                self.fit();
            }
        } else if follows.y {
            self.fit_y();
        } else if follows.y_of_all {
            self.fit();
            (self.view.x0, self.view.x1) = x;
        } else if follows.made[1] || !self.suits(up, &was) {
            (self.view.y0, self.view.y1, self.view.r0, self.view.r1) = (theirs.y0, theirs.y1, theirs.r0, theirs.r1);
            if !self.suits(up, &was) {
                self.fit_y();
            }
        }
        self.keep_in_sight(&old_view);

        // what was written about the data
        let (old, made) = (std::mem::take(&mut self.made), new.made);
        for (now, was, is) in [(&mut self.title, &old.title, new.title), (&mut self.subtitle, &old.subtitle, new.subtitle), (&mut self.source, &old.source, new.source)] {
            if now == was {
                *now = is;
            }
        }
        self.made = made;
        self.info = new.info;
        if new.x_per_div > 0.0 {
            self.x_per_div = new.x_per_div;
        }
        Ok(gone)
    }

    /// Trace `i` with the data of `n`. Its name and its scale follow as long as they were not
    /// changed in the figure; what lay over it still does.
    fn renew_trace(&mut self, i: usize, n: &Trace) {
        let from = n.given.clone().unwrap_or_else(|| Given::of(n));
        let (scope, x) = (self.style == Style::Scope, (self.view.x0, self.view.x1));
        let t = &mut self.traces[i];
        let had = t.given.replace(from.clone()).unwrap_or_default();
        if t.name == had.name {
            t.name.clone_from(&from.name);
        }
        let seen = t.extent(x.0, x.1);
        (t.data, t.path) = (n.data.clone(), n.path);
        let shift = std::mem::take(&mut t.shift);
        t.shift_to(shift);
        let before = (t.per_div, t.offset);
        if from.per_div > 0.0 {
            // (moved in the figure, it stays there while the scope's scale is the same)
            if (from.per_div, from.offset) != (had.per_div, had.offset) {
                (t.per_div, t.offset) = (from.per_div, from.offset);
            }
        } else if scope {
            t.given = Some(Given { per_div: had.per_div, offset: had.offset, ..from });
            t.stay_as_tall(seen);
        }
        let (scale, unit) = ((t.per_div, t.offset), t.unit.clone());
        let over = |o: &&mut Trace| o.given.is_none() && o.unit == unit && (o.per_div, o.offset) == before;
        self.traces.iter_mut().filter(over).for_each(|o| (o.per_div, o.offset) = scale);
    }

    /// The measured rows of the table with the values of `new`; its other rows wait hidden, to be
    /// shown. Returns the names of those that `new` does not have, which are gone.
    fn renew_rows(&mut self, new: &Figure) -> Vec<String> {
        let measured = |r: &Row| r.source == RowSource::Measured;
        let mut gone = Vec::new();
        let mut used = vec![false; new.table.len()];
        let mut names = self.table.iter().map(|r| self.row_name(r).into_owned()).collect::<Vec<_>>().into_iter();
        self.table.retain_mut(|r| {
            let shown = names.next().unwrap_or_default();
            if !measured(r) {
                return true;
            }
            let called = r.was.as_ref().unwrap_or(&r.name);
            let same = |n: &Row| if r.item.is_empty() || n.item.is_empty() { n.name == *called } else { n.item == r.item };
            let Some(k) = new.table.iter().zip(&used).position(|(n, used)| !used && measured(n) && same(n)) else {
                if r.shows() {
                    gone.push(shown);
                }
                return false;
            };
            used[k] = true;
            let n = &new.table[k];
            // (its channel may be called something else now)
            match &mut r.was {
                Some(was) => was.clone_from(&n.name),
                None => r.name.clone_from(&n.name),
            }
            (r.value, r.stats, r.role, r.item) = (n.value.clone(), n.stats.clone(), n.role, n.item.clone());
            true
        });
        let end = self.table.iter().rposition(measured).map_or(0, |k| k + 1);
        let more = new.table.iter().zip(used).filter(|(n, used)| measured(n) && !used).map(|(n, _)| Row { hidden: true, ..n.clone() });
        self.table.splice(end..end, more.collect::<Vec<_>>());
        gone
    }

    /// The cursors, dots and lines on something found in the data go to where `new` has it; `own`
    /// says which trace has the data of which there.
    fn renew_marks(&mut self, new: &Figure, own: &[(usize, Option<usize>)]) {
        let log = self.log_x();
        let mut free: Vec<f64> = new.cursors.iter().filter_map(|c| c.found).collect();
        self.cursors.retain_mut(|c| {
            if c.found != Some(c.at) {
                return true;
            }
            let Some(k) = nearest(free.iter().copied(), c.at, log) else { return false };
            c.at = free.swap_remove(k);
            c.found = Some(c.at);
            true
        });
        let mut free: Vec<(usize, &(f64, String))> = new.dots.iter().filter_map(|d| Some((d.trace, d.found.as_ref()?))).collect();
        let theirs = |i: usize| own.iter().find(|(k, _)| *k == i).and_then(|(_, k)| *k);
        self.dots.retain_mut(|d| {
            let Some((_, called)) = d.found.clone().filter(|(x, _)| *x == d.x) else { return true };
            let like = |(t, (_, name)): &(usize, &(f64, String))| Some(*t) == theirs(d.trace) && *name == called;
            let some: Vec<usize> = (0..free.len()).filter(|k| like(&free[*k])).collect();
            let Some(k) = nearest(some.iter().map(|k| free[*k].1.0), d.x, log) else { return false };
            let (x, _) = free.swap_remove(some[k]).1;
            (d.x, d.found) = (*x, Some((*x, called)));
            true
        });
        self.notes.retain_mut(|n| {
            let Some(called) = n.stands_on() else { return true };
            let Some(is) = new.notes.iter().filter_map(|n| n.found.as_ref()).find(|(_, name)| name == called) else { return false };
            (n.a[0], n.b[0], n.found) = (is.0, is.0, Some(is.clone()));
            true
        });
        // a place along a path is a number of samples
        for d in &mut self.dots {
            if let Some(t) = self.traces.get(d.trace).filter(|t| t.path) {
                d.x = d.x.min(t.len().saturating_sub(1) as f64);
            }
        }
    }

    /// Adds to `out` the curves fitted to the traces in it, and their phases.
    fn with_curves(&self, out: &mut Vec<usize>) {
        for _ in 0..2 {
            let on = |i: &usize| self.traces[*i].calc.as_ref().and_then(|c| c.of).is_some_and(|k| out.contains(&k));
            let more: Vec<usize> = (0..self.traces.len()).filter(|i| !out.contains(i)).filter(on).collect();
            out.extend(more);
        }
    }

    fn take_out(&mut self, mut out: Vec<usize>) {
        out.sort_unstable();
        out.into_iter().rev().for_each(|i| self.remove_trace(i));
    }

    /// What was in sight in the view `was` and is not in this one keeps its place on the page: a
    /// remark in a corner, a cursor to be moved.
    fn keep_in_sight(&mut self, was: &View) {
        let (is, log) = (self.view_on_page(), [self.log_x(), self.log_y()]);
        let limits = |v: &View| [(v.x0, v.x1), (v.y0, v.y1)];
        let (was, is) = (limits(was), limits(&is));
        let there = |f: f64| (0.0..=1.0).contains(&f);
        let lost = |v: f64, k: usize| there(axis_frac(v, was[k].0, was[k].1, log[k])) && !there(axis_frac(v, is[k].0, is[k].1, log[k]));
        let same_place = |v: f64, k: usize| axis_value(axis_frac(v, was[k].0, was[k].1, log[k]), is[k].0, is[k].1, log[k]);
        for n in &mut self.notes {
            let out = |k: usize| lost(n.a[k], k) || n.kind != NoteKind::Text && lost(n.b[k], k);
            // a remark moves as a whole; both ends of an arrow go along, so that it stays as long
            // as it is, and a line across the plot stays where it crosses the axis
            let out = if n.kind == NoteKind::Text { [out(0) || out(1); 2] } else { [out(0), out(1)] };
            // (what is on something found in the data stays on it, as high as the plot)
            let moves = if n.stands_on().is_some() { [false, true] } else { out };
            for k in (0..2).filter(|k| moves[*k]) {
                (n.a[k], n.b[k]) = (same_place(n.a[k], k), same_place(n.b[k], k));
            }
            if let Some(s) = &mut n.span {
                let k = usize::from(s.axis == CursorAxis::X);
                if lost(s.line, k) {
                    s.line = same_place(s.line, k);
                }
            }
        }
        for c in self.cursors.iter_mut().filter(|c| c.found != Some(c.at)) {
            let k = usize::from(c.axis == CursorAxis::Y);
            if lost(c.at, k) {
                c.at = same_place(c.at, k);
            }
        }
        for d in self.dots.iter_mut().filter(|d| d.found.as_ref().is_none_or(|f| f.0 != d.x)) {
            if self.traces.get(d.trace).is_some_and(|t| !t.path) && lost(d.x, 0) {
                d.x = same_place(d.x, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = 2000;

    fn samples(x0: f64, dx: f64, f: impl Fn(f64) -> f64) -> Arc<Samples> {
        let x: Vec<f64> = (0..N).map(|k| x0 + k as f64 * dx).collect();
        Arc::new(Samples { y: x.iter().map(|t| f(*t)).collect(), x })
    }

    fn channel(role: Role, per_div: f64, offset: f64, data: Arc<Samples>) -> Trace {
        let name = if role == Role::Ch1 { "CH1" } else { "CH2" };
        Trace { name: name.into(), role, per_div, offset, data, ..Trace::default() }
    }

    fn row(item: &str, name: &str, value: &str) -> Row {
        Row { name: name.into(), value: value.into(), item: item.into(), role: Some(Role::Ch1), ..Row::default() }
    }

    /// A record from -1 ms to 1 ms: CH1 rises from 0 to `swing` volts with a time constant of `tau`,
    /// CH2 is the step it answers.
    fn record(swing: f64, tau: f64) -> Figure {
        let mut fig = Figure { x_per_div: 200e-6, source: format!("DSO2D15 at {tau}"), ..Figure::default() };
        fig.traces.push(channel(Role::Ch1, 1.0, -3.0, samples(-1e-3, 1e-6, |t| if t < 0.0 { 0.0 } else { swing * (1.0 - (-t / tau).exp()) })));
        fig.traces.push(channel(Role::Ch2, 2.0, 0.0, samples(-1e-3, 1e-6, |t| if t < 0.0 { 0.0 } else { swing })));
        fig.table = vec![row("RISE CH1", "Rise time CH1", &format!("{tau}")), row("PTPeak CH1", "Peak-peak CH1", &format!("{swing}"))];
        fig.info = vec![Info { tag: "1".into(), text: format!("{swing} V"), role: Some(Role::Ch1) }];
        fig.fit();
        fig.made_from(Origin::Screen)
    }

    fn at(t: &Trace, x: f64) -> f64 {
        t.value_at(x).unwrap()
    }

    #[test]
    fn rows_go_by_the_names_of_their_channels() {
        let mut fig = record(3.0, 100e-6);
        fig.table.push(row("PHASe CH1 CH2", "Phase CH1\u{2192}CH2", "-36\u{b0}"));
        fig.table.push(Row { source: RowSource::Own, ..row("", "R at CH1", "1.6 k\u{3a9}") });
        let names = |fig: &Figure| fig.table.iter().map(|r| fig.row_name(r).into_owned()).collect::<Vec<_>>().join(", ");
        assert_eq!(names(&fig), "Rise time CH1, Peak-peak CH1, Phase CH1\u{2192}CH2, R at CH1");
        fig.traces[0].name = "V_out".into();
        assert_eq!(names(&fig), "Rise time V_out, Peak-peak V_out, Phase V_out\u{2192}CH2, R at CH1");
        // on the page too
        let words: Vec<String> = render(&fig, &Look::light()).prims.iter().filter_map(|p| if let Prim::Text(t) = p { Some(t.text.clone()) } else { None }).collect();
        assert!(words.iter().any(|w| w == "Rise time V_out") && !words.iter().any(|w| w == "Rise time CH1"), "{words:?}");
        // names that changed places, one that is part of a longer word, a row with a name of its own
        (fig.traces[0].name, fig.traces[1].name) = ("CH2".into(), "CH1".into());
        fig.table[1] = Row { was: Some("Peak-peak CH1".into()), name: "Swing of CH1".into(), ..fig.table[1].clone() };
        fig.table[0].name = "Rise time CH1 to CH11".into();
        assert_eq!(names(&fig), "Rise time CH2 to CH11, Swing of CH1, Phase CH2\u{2192}CH1, R at CH1");
        // a new record brings the rows with the names of the scope: they are called as before
        fig.table[0].name = "Rise time CH1".into();
        fig.renew(record(2.0, 50e-6)).unwrap();
        assert_eq!(names(&fig), "Rise time CH2, Swing of CH1, R at CH1");
        // nothing to go by: the scope's own names
        fig.traces[0].name.clear();
        assert_eq!(fig.row_name(&fig.table[0]), "Rise time CH1");
    }

    #[test]
    fn a_new_record_goes_into_a_finished_figure() {
        let mut fig = record(3.0, 100e-6);
        (fig.title, fig.width, fig.x_label) = ("Step response".into(), 1417, "Time after the step".into());
        (fig.traces[0].name, fig.traces[0].color, fig.traces[0].width) = ("V_out".into(), Some(Rgba(1, 2, 3, 255)), 3.5);
        fig.notes.push(Note { a: [0.2e-3, 1.0], b: [0.2e-3, 1.0], text: "here".into(), ..Note::default() });
        fig.cursors.push(Cursor { at: 0.1e-3, ..Cursor::default() });
        fig.dots.push(Dot { trace: 0, x: 0.1e-3, name: "tau".into(), ..Dot::default() });
        (fig.table[0].name, fig.table[0].was) = ("t_r".into(), Some("Rise time CH1".into()));
        fig.table[1].hidden = true;
        fig.table.push(Row { name: "R".into(), value: "1 k\u{3a9}".into(), source: RowSource::Own, ..Row::default() });

        // the channel has a name by now, and there is one more measurement in the list
        let mut new = record(3.2, 200e-6);
        new.traces[0].name = "Vc".into();
        (new.traces[1].name, new.table[1].name) = ("Vin".into(), "Peak-peak Vc".into());
        new.table.push(row("FREQuency CH1", "Frequency CH1", "1 kHz"));
        let new = new.made_from(Origin::Screen);
        assert_eq!(fig.renew(new), Ok(Vec::new()));

        assert_eq!((fig.title.as_str(), fig.x_label.as_str(), fig.width), ("Step response", "Time after the step", 1417));
        let names: Vec<&str> = fig.traces.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["V_out", "Vin"], "a name typed in stays, one that was not follows");
        assert_eq!((fig.traces[0].color, fig.traces[0].width), (Some(Rgba(1, 2, 3, 255)), 3.5));
        assert!((at(&fig.traces[0], 0.2e-3) - 3.2 * (1.0 - (-1f64).exp())).abs() < 0.01);
        assert_eq!((fig.notes[0].a, fig.cursors[0].at, fig.dots[0].x), ([0.2e-3, 1.0], 0.1e-3, 0.1e-3));
        assert_eq!((fig.source.as_str(), fig.info[0].text.as_str()), ("DSO2D15 at 0.0002", "3.2 V"));
        let rows: Vec<(&str, &str, bool)> = fig.table.iter().map(|r| (r.name.as_str(), r.value.as_str(), r.hidden)).collect();
        assert_eq!(rows, [("t_r", "0.0002", false), ("Peak-peak Vc", "3.2", true), ("Frequency CH1", "1 kHz", true), ("R", "1 k\u{3a9}", false)]);
        // once more, with a source typed in: what was hidden goes without a word
        fig.source = "Lab 3".into();
        assert_eq!(fig.renew(record(1.0, 50e-6)), Ok(Vec::new()));
        assert_eq!((fig.source.as_str(), fig.table[0].value.as_str(), fig.table.len()), ("Lab 3", "0.00005", 3));
    }

    #[test]
    fn scales_follow_the_scope_and_not_the_record() {
        let scale = |t: &Trace| (t.per_div, t.offset);
        // moved and scaled in the figure, the scope as it was
        let mut fig = record(3.0, 100e-6);
        let i = fig.add_theory(None, &Look::light());
        fig.traces[i].calc.as_mut().unwrap().formula = "3*t/1m".into();
        for t in [0, i] {
            (fig.traces[t].per_div, fig.traces[t].offset) = (0.5, 1.0);
        }
        fig.renew(record(3.1, 100e-6)).unwrap();
        assert_eq!([scale(&fig.traces[0]), scale(&fig.traces[1]), scale(&fig.traces[2])], [(0.5, 1.0), (2.0, 0.0), (0.5, 1.0)]);
        // another scale on the scope: the trace has it, and the theory over it
        let mut new = record(12.0, 100e-6);
        (new.traces[0].per_div, new.traces[0].offset) = (5.0, -2.0);
        fig.renew(new.made_from(Origin::Screen)).unwrap();
        assert_eq!([scale(&fig.traces[0]), scale(&fig.traces[1]), scale(&fig.traces[2])], [(5.0, -2.0), (2.0, 0.0), (5.0, -2.0)]);
        assert!(fig.traces[2].is_calculated() && !fig.traces[2].is_empty());

        // a file has no scale: the figure keeps its own as long as the data suit it
        let file = |swing: f64| {
            let mut f = record(swing, 100e-6);
            f.traces.iter_mut().for_each(|t| (t.per_div, t.offset) = (1.0, 0.0));
            f.table.clear();
            f.made_from(Origin::File)
        };
        let mut fig = record(3.0, 100e-6);
        (fig.traces[0].per_div, fig.traces[0].offset) = (0.5, -3.4);
        assert_eq!(fig.renew(file(2.6)), Ok(vec!["Rise time CH1".to_string(), "Peak-peak CH1".to_string()]));
        assert_eq!([scale(&fig.traces[0]), scale(&fig.traces[1])], [(0.5, -3.4), (2.0, 0.0)]);
        fig.renew(file(26.0)).unwrap();
        let tall = |t: &Trace| (t.y_of(Style::Scope, 0.0), t.y_of(Style::Scope, 26.0));
        assert_eq!(scale(&fig.traces[0]).0, 5.0);
        for (a, b) in fig.traces.iter().map(tall) {
            assert!(a >= -4.0 && b <= 4.0 && b - a > 1.0, "{a} to {b}");
        }
        // back on the scope, which has not changed since, it stays as it is in the figure
        let before = scale(&fig.traces[0]);
        fig.renew(record(20.0, 100e-6)).unwrap();
        assert_eq!(scale(&fig.traces[0]), before);
    }

    #[test]
    fn the_view_stays_where_the_new_record_suits_it() {
        let later = |mut f: Figure, by: f64| {
            for t in &mut f.traces {
                t.data = Arc::new(Samples { x: t.data.x.iter().map(|x| x + by).collect(), y: t.data.y.clone() });
            }
            f.fit();
            f.made_from(Origin::Screen)
        };
        let x = |f: &Figure| (f.view.x0, f.view.x1);
        // all of the record stays all of the record
        let mut fig = record(3.0, 100e-6);
        let new = later(record(3.0, 100e-6), 5e-3);
        let whole = x(&new);
        fig.renew(new).unwrap();
        assert_eq!(x(&fig), whole);
        // a part of it stays that part, unless the new record has nothing there
        let mut fig = record(3.0, 100e-6);
        (fig.view.x0, fig.view.x1) = (-0.1e-3, 0.4e-3);
        fig.renew(later(record(3.0, 100e-6), 0.2e-3)).unwrap();
        assert_eq!(x(&fig), (-0.1e-3, 0.4e-3));
        fig.renew(later(record(3.0, 100e-6), 5e-3)).unwrap();
        assert_eq!(x(&fig), whole);

        // up, in a plot: limits that follow the data go on to, those that were set stay for data of
        // about that size
        let plot = |swing: f64| {
            let mut f = record(swing, 100e-6);
            f.style = Style::Plot;
            f.fit();
            f.made_from(Origin::Screen)
        };
        let y = |f: &Figure| (f.view.y0, f.view.y1);
        let mut fig = plot(3.0);
        fig.renew(plot(30.0)).unwrap();
        assert_eq!(y(&fig), y(&plot(30.0)));
        for (swing, stays) in [(3.4, true), (0.2, false), (30.0, false)] {
            let mut fig = plot(3.0);
            (fig.view.y0, fig.view.y1) = (-1.0, 4.5);
            fig.renew(plot(swing)).unwrap();
            assert_eq!(y(&fig) == (-1.0, 4.5), stays, "{swing} V: {:?}", fig.view);
        }
        // a remark and a cursor in the corner of a view that is elsewhere now keep their place
        let mut fig = plot(3.0);
        let v = fig.view;
        let corner = [v.x0 + 0.1 * (v.x1 - v.x0), v.y0 + 0.9 * (v.y1 - v.y0)];
        fig.notes.push(Note { a: corner, b: corner, text: "T = 25 \u{b0}C".into(), ..Note::default() });
        fig.cursors.push(Cursor { at: corner[0], ..Cursor::default() });
        let mut new = later(plot(30.0), 5e-3);
        new.fit();
        fig.renew(new.made_from(Origin::Screen)).unwrap();
        let v = fig.view;
        let place = |p: [f64; 2]| [(p[0] - v.x0) / (v.x1 - v.x0), (p[1] - v.y0) / (v.y1 - v.y0)];
        let [fx, fy] = place(fig.notes[0].a);
        assert!((fx - 0.1).abs() < 1e-3 && (fy - 0.9).abs() < 1e-3, "{fx} {fy}");
        assert!((fig.cursors[0].at - fig.notes[0].a[0]).abs() < 1e-9);
    }

    #[test]
    fn a_record_drawn_the_other_way_is_drawn_as_the_figure_is() {
        let plot = |swing: f64| {
            let mut f = record(swing, 100e-6);
            f.set_style(Style::Plot);
            f.made_from(Origin::Screen)
        };
        let y = |f: &Figure| (f.view.y0, f.view.y1);
        // onto the scope's screen: its divisions, all of them
        let mut fig = record(3.0, 100e-6);
        let screen = y(&fig);
        fig.renew(plot(3.3)).unwrap();
        assert_eq!((fig.style, y(&fig)), (Style::Scope, screen));
        assert!((at(&fig.traces[0], 0.9e-3) - 3.3).abs() < 0.01);
        // onto axes in volts: as a plot of that record has them
        let mut fig = plot(3.0);
        fig.renew(record(30.0, 100e-6)).unwrap();
        assert_eq!((fig.style, y(&fig)), (Style::Plot, y(&plot(30.0))));
        // a scale of -4 V to 4 V set by hand is not the screen the record came from
        let mut fig = record(3.0, 100e-6);
        fig.set_style(Style::Plot);
        (fig.view.y0, fig.view.y1) = screen;
        fig.renew(record(3.0, 150e-6)).unwrap();
        fig.renew(record(3.2, 150e-6)).unwrap();
        assert_eq!(y(&fig), screen);
    }

    /// The gain and the phase of a low-pass with its corner at `fc`, a cursor on that.
    fn sweep(fc: f64) -> Figure {
        let x: Vec<f64> = (0..=60).map(|k| 10f64.powf(1.0 + k as f64 / 12.0)).collect();
        let trace = |name: &str, unit: &str, k: u8, f: &dyn Fn(f64) -> f64| Trace {
            name: name.into(),
            unit: unit.into(),
            role: Role::Other(k),
            right: k == 1,
            data: Arc::new(Samples { y: x.iter().map(|x| f(*x)).collect(), x: x.clone() }),
            ..Trace::default()
        };
        let mut fig =
            Figure { title: "Frequency response".into(), subtitle: "CH2 / CH1  \u{b7}  61 points".into(), style: Style::Plot, x_log: true, ..Figure::default() };
        (fig.x_unit, fig.y_unit, fig.right_unit) = ("Hz".into(), "dB".into(), "\u{b0}".into());
        fig.traces.push(trace("Gain", "dB", 0, &|f| -10.0 * (1.0 + (f / fc).powi(2)).log10()));
        fig.traces.push(trace("Phase", "\u{b0}", 1, &|f| -(f / fc).atan().to_degrees()));
        fig.cursors.push(Cursor::on(fc));
        fig.fit();
        fig.made_from(Origin::Bode)
    }

    #[test]
    fn what_was_found_in_the_data_is_found_again() {
        let mut fig = sweep(1000.0);
        fig.cursors.push(Cursor { at: 100.0, ..Cursor::default() });
        fig.renew(sweep(1300.0)).unwrap();
        assert_eq!([fig.cursors[0].at, fig.cursors[1].at], [1300.0, 100.0]);
        // moved by hand it marks a place of its own, and a sweep without a corner has none
        fig.cursors[0].at = 1500.0;
        fig.cursors.push(Cursor::on(1300.0));
        let mut new = sweep(900.0);
        new.cursors.clear();
        fig.renew(new).unwrap();
        let at: Vec<f64> = fig.cursors.iter().map(|c| c.at).collect();
        assert_eq!(at, [1500.0, 100.0]);
        // the cursors on what was found do not mark a part to fit a curve to
        let mut fig = sweep(1000.0);
        fig.cursors.push(Cursor::on(5000.0));
        assert_eq!(fig.marked_span(), None);
        fig.cursors[1].at = 6000.0;
        fig.cursors[0].at = 20.0;
        assert_eq!(fig.marked_span(), Some((20.0, 6000.0)));

        // the peaks of a spectrum: each by its name, the nearest of those without one
        let spectrum = |f0: f64, harmonics: &[usize]| {
            let mut fig = Figure { style: Style::Plot, x_unit: "Hz".into(), y_unit: "dBV".into(), ..Figure::default() };
            fig.traces.push(Trace { unit: "dBV".into(), ..channel(Role::Ch1, 1.0, 0.0, samples(0.0, 10.0, |f| -f / 1000.0)) });
            fig.dots.extend(harmonics.iter().map(|n| Dot::on(0, *n as f64 * f0, format!("H{n}"))));
            fig.dots.push(Dot::on(0, 7.7 * f0, String::new()));
            fig.fit();
            fig.made_from(Origin::Spectrum)
        };
        let mut fig = spectrum(1000.0, &[1, 3, 5]);
        fig.dots[1].name = "third".into();
        fig.dots.push(Dot { trace: 0, x: 4321.0, ..Dot::default() });
        fig.renew(spectrum(1100.0, &[1, 2, 3])).unwrap();
        let dots: Vec<(&str, f64)> = fig.dots.iter().map(|d| (d.name.as_str(), d.x)).collect();
        assert_eq!(dots, [("H1", 1100.0), ("third", 3300.0), ("", 7.7 * 1100.0), ("", 4321.0)]);

        // the mean of a distribution, a line as high as the plot, and one that was put elsewhere
        let spread = |mean: f64, high: f64| {
            let mut fig = Figure { style: Style::Plot, x_unit: "Hz".into(), ..Figure::default() };
            let bars = Samples { x: (0..=10).map(|k| mean - 5.0 + k as f64).collect(), y: (0..=10).map(|k| high - (k as f64 - 5.0).abs()).collect() };
            fig.traces.push(Trace { area: true, unit: String::new(), ..channel(Role::Ch1, 1.0, 0.0, Arc::new(bars)) });
            fig.fit();
            for (name, x) in [("\u{3bc}", mean), ("+\u{3c3}", mean + 2.0)] {
                let (a, b) = ([x, fig.view.y1], [x, fig.view.y0]);
                fig.notes.push(Note { kind: NoteKind::Line, a, b, text: name.into(), found: Some((x, name.into())), ..Note::default() });
            }
            fig.made_from(Origin::Graph("Distribution".into()))
        };
        let mut fig = spread(1000.0, 12.0);
        fig.notes[0].text = "mean".into();
        (fig.notes[1].a[0], fig.notes[1].b[0]) = (1003.0, 1003.0);
        fig.renew(spread(1001.0, 40.0)).unwrap();
        let v = fig.view;
        assert_eq!((fig.notes[0].text.as_str(), fig.notes[0].a, fig.notes[0].b), ("mean", [1001.0, v.y1], [1001.0, v.y0]));
        assert_eq!(fig.notes[1].a[0], 1003.0);
    }

    #[test]
    fn fitted_curves_are_fitted_to_the_new_record() {
        let tau = |f: &Figure, i: usize| f.traces[i].calc.as_ref().and_then(|c| c.fit.as_ref()).unwrap().values.iter().find(|v| v.name == "\u{3c4}").unwrap().value;
        let mut fig = record(3.0, 100e-6);
        let i = fig.add_fit(0, crate::fit::Model::Exponential, None, &Look::light()).unwrap();
        fig.add_fit_note(i, &Look::light());
        fig.add_fit_rows(i);
        fig.calculate();
        let said =
            |f: &Figure| (f.notes.last().unwrap().text.clone(), f.table.iter().filter(|r| r.source != RowSource::Measured).map(|r| r.value.clone()).collect::<Vec<_>>());
        let before = said(&fig);
        assert!((tau(&fig, i) - 100e-6).abs() < 2e-6 && !before.1.is_empty());
        fig.renew(record(3.0, 180e-6)).unwrap();
        fig.calculate();
        assert!((tau(&fig, i) - 180e-6).abs() < 4e-6, "{}", tau(&fig, i));
        let after = said(&fig);
        assert!(before.0 != after.0 && before.1 != after.1 && before.1.len() == after.1.len(), "{after:?}");
        // a record with nothing to fit in it: the curve goes, and with it what was said of it
        let mut flat = record(3.0, 180e-6);
        flat.traces[0].data = samples(-1e-3, 1e-6, |_| 1.0);
        let gone = fig.renew(flat.made_from(Origin::Screen)).unwrap();
        fig.calculate();
        assert!(gone.len() == 1 && gone[0].ends_with(" (fit)"), "{gone:?}");
        assert!(fig.traces.len() == 2 && fig.notes.is_empty() && fig.table.iter().all(|r| r.source == RowSource::Measured));
    }

    #[test]
    fn what_the_new_record_does_not_have_goes_and_is_named() {
        let mut fig = record(3.0, 100e-6);
        let i = fig.add_fit(1, crate::fit::Model::Line, None, &Look::light()).unwrap();
        let sim = Trace { name: "Simulated".into(), given: None, role: Role::Other(0), ..fig.traces[0].clone() };
        fig.traces.push(sim);
        fig.dots = vec![Dot { trace: 1, ..Dot::default() }, Dot { trace: i + 1, x: 0.1e-3, ..Dot::default() }];
        let mut new = record(2.0, 100e-6);
        new.traces.remove(1);
        new.table.remove(0);
        let gone = fig.renew(new.made_from(Origin::Screen)).unwrap();
        assert_eq!(gone, ["CH2", "Rise time CH1"]);
        let names: Vec<&str> = fig.traces.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["CH1", "Simulated"]);
        assert!(fig.dots.len() == 1 && fig.dots[0].trace == 1, "the dot on what was simulated is still on it");
        assert!((at(&fig.traces[1], 0.5e-3) - 3.0).abs() < 0.05 && (at(&fig.traces[0], 0.5e-3) - 2.0).abs() < 0.05);
    }

    #[test]
    fn data_of_another_kind_are_not_for_the_figure() {
        let mut fig = record(3.0, 100e-6);
        let before = write(&fig).unwrap();
        assert!(fig.renew(sweep(1000.0)).unwrap_err().contains("in Hz"));
        let mut other = record(3.0, 100e-6);
        for (t, name) in other.traces.iter_mut().zip(["V(out)", "V(in)"]) {
            (t.name, t.role) = (name.into(), Role::Other(0));
        }
        assert_eq!(fig.renew(other.made_from(Origin::File)).unwrap_err(), "its data are V(out) (V), V(in) (V), the figure's CH1 (V), CH2 (V)");
        // the same channels, measured with a current probe
        let mut amps = record(3.0, 100e-6);
        amps.traces.iter_mut().for_each(|t| t.unit = "A".into());
        assert_eq!(fig.renew(amps.made_from(Origin::Screen)).unwrap_err(), "its data are CH1 (A), CH2 (A), the figure's CH1 (V), CH2 (V)");
        assert_eq!(write(&fig).unwrap(), before);
    }

    #[test]
    fn a_figure_from_before_knows_its_data_by_their_names() {
        // as it was saved before it was noted where the data are from
        let mut old = record(3.0, 100e-6);
        old.source = "DSO2D15  \u{b7}  2026-12-01 10:00".into();
        old.made = Made::default();
        old.traces.iter_mut().for_each(|t| t.given = None);
        old.table.iter_mut().for_each(|r| r.item.clear());
        let sim = Trace { name: "V(out) sim".into(), role: Role::Other(0), ..old.traces[0].clone() };
        old.traces.push(sim);
        let mut fig = read(&write(&old).unwrap()).unwrap();
        assert_eq!(fig.made.from, Origin::Screen);
        assert_eq!(fig.renew(record(2.0, 150e-6)), Ok(Vec::new()));
        assert_eq!((fig.source.as_str(), fig.table[0].value.as_str(), fig.traces.len()), ("DSO2D15 at 0.00015", "0.00015", 3));
        assert!((at(&fig.traces[0], 0.9e-3) - 2.0).abs() < 0.05 && (at(&fig.traces[2], 0.9e-3) - 3.0).abs() < 0.05);
        // saved and opened again it is still known
        assert_eq!(read(&write(&fig).unwrap()).unwrap().made, fig.made);
    }

    /// CH2 against CH1: a circle of the radius `r`.
    fn ring(r: f64) -> Figure {
        let at = |k: usize| k as f64 / (N - 1) as f64 * std::f64::consts::TAU;
        let data = Samples { x: (0..N).map(|k| r * at(k).cos()).collect(), y: (0..N).map(|k| r * at(k).sin()).collect() };
        let mut fig = Figure { style: Style::Plot, x_label: "CH1".into(), x_unit: "V".into(), y_label: "CH2".into(), equal: true, ..Figure::default() };
        fig.traces.push(Trace { name: "CH2 vs CH1".into(), role: Role::Other(0), path: true, data: Arc::new(data), ..Trace::default() });
        fig.info = vec![Info { tag: "CH1".into(), text: "1 V/div".into(), role: Some(Role::Ch1) }];
        fig.fit();
        fig.made_from(Origin::Xy)
    }

    #[test]
    fn a_circle_is_round_with_the_new_record_too() {
        let round = |f: &Figure| Figure { equal: false, view: f.view_on_page(), ..f.clone() }.is_even();
        let mut fig = ring(2.0);
        fig.title = "Two sines a quarter of a period apart".into();
        // a remark in the corner of what shows, outside of what the circle takes
        let v = fig.view_on_page();
        assert!(v.x1 > 1.5 * fig.view.x1);
        fig.notes.push(Note { kind: NoteKind::Text, a: [0.95 * v.x1, 0.0], text: "90\u{b0}".into(), ..Note::default() });
        fig.renew(ring(0.5)).unwrap();
        assert!(fig.equal && round(&fig) && fig.view == ring(0.5).view, "{:?}", fig.view);
        let v = fig.view_on_page();
        assert!((fig.notes[0].a[0] / v.x1 - 0.95).abs() < 0.01, "{:?} in {v:?}", fig.notes[0].a);

        // one from before, when only the limits said so
        let mut old = Figure { equal: false, view: fig.view_on_page(), made: Made::default(), ..fig };
        old.traces[0].given = None;
        let reopened = |f: &Figure| read(&write(f).unwrap()).unwrap();
        let mut fig = reopened(&old);
        assert!(fig.equal && fig.made.from == Origin::Xy);
        fig.subtitle = "A line more on the page".into();
        assert!(round(&fig));
        // and one that is stretched stays so
        old.view.x1 *= 1.5;
        assert!(!reopened(&old).equal);
    }
}
