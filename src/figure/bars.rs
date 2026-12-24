//! Bars: a trace whose samples are amounts - the harmonics of a signal, counts, the bands of a
//! third-octave survey - each drawn as a bar from zero up to its value. Where the bars stand, side
//! by side with those of other traces; the numbers under them; and their values over them.

use super::*;

/// The sizes the values over the bars are tried at, of that of the numbers along the axes.
const VALUE_SIZES: [f32; 3] = [0.86, 0.78, 0.7];
/// From the end of a bar to its value, more of it with a dot there, and what is kept free around
/// a value, at k = 1.
const VALUE_GAP: f32 = 5.0;
const DOT_ROOM: f32 = 5.0;
const VALUE_FREE: f32 = 2.5;
/// A bar lower than this part of the plot goes without its value.
const LEAST: f32 = 0.01;
/// Bars narrower than this, at k = 1, run into one another and are drawn as an area.
const NARROWEST: f32 = 1.2;
/// The samples of a trace with more of them than this are taken as evenly spaced.
const MANY: usize = 20_000;
/// As many bars can be read by their values.
const FEW: usize = 60;

/// A place along an axis as it is drawn: its logarithm on a log axis; and back.
fn along(x: f64, log: bool) -> f64 {
    if log { x.ln() } else { x }
}

fn back(u: f64, log: bool) -> f64 {
    if log { u.exp() } else { u }
}

/// `v` to three digits at most: 31.5, 63, 1000.
fn short(v: f64) -> String {
    let s = chart::plain(v, 3);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// `x` moved by `by` along an axis as it is drawn.
pub(super) fn moved(x: f64, by: f64, log: bool) -> f64 {
    back(along(x, log) + by, log)
}

impl Trace {
    /// The samples are drawn as bars.
    pub fn has_bars(&self) -> bool {
        self.curve == Curve::Bars && !self.path
    }

    /// The trace with its values at the places `at` alone.
    pub(super) fn only_at(&self, at: &[f64], log: bool) -> Trace {
        let y = at.iter().map(|x| self.value_on(*x, log).unwrap_or(f64::NAN)).collect();
        Trace { data: Arc::new(Samples { x: at.to_vec(), y }), ..self.clone() }
    }

    /// How far off `t` is at the bars of this one.
    pub(super) fn off_at_bars(&self, t: &Trace, log: bool) -> f64 {
        let off = self.data.x.iter().zip(&self.data.y).filter_map(|(x, y)| Some((t.value_on(*x, log)? - y).powi(2)).filter(|d| d.is_finite()));
        let (sum, n) = off.fold((0.0, 0), |(sum, n), d| (sum + d, n + 1));
        if n > 0 { sum / f64::from(n) } else { f64::INFINITY }
    }

    /// Its bars and its area start at zero; decibels have none, so theirs start at the bottom of
    /// the plot.
    pub(super) fn has_zero(&self) -> bool {
        !self.unit.starts_with("dB")
    }

    /// The least distance between two samples along the axis as it is drawn.
    fn least_step(&self, log: bool) -> Option<f64> {
        let x = &self.data.x[..self.len()];
        let far = |a: f64, b: f64| Some(along(b, log) - along(a, log)).filter(|d| d.is_finite() && *d > 0.0);
        if x.len() > MANY {
            let (a, b) = self.x_span(log)?;
            return far(a, b).map(|d| d / (x.len() - 1) as f64);
        }
        x.windows(2).filter_map(|w| far(w[0], w[1])).reduce(f64::min)
    }

    /// The sample whose bar is at `x`: the nearest one, no further than half-way to the next.
    pub(super) fn bar_at(&self, x: f64, log: bool) -> Option<usize> {
        let (at, n) = (&self.data.x, self.len());
        let far = |a: f64, b: f64| (along(a, log) - along(b, log)).abs();
        let mut i = self.lower(x).min(n.checked_sub(1)?);
        if i > 0 && far(at[i - 1], x) <= far(at[i], x) {
            i -= 1;
        }
        let beside = [i.checked_sub(1), Some(i + 1).filter(|j| *j < n)].into_iter().flatten().map(|j| far(at[i], at[j]));
        let reach = 0.5 * beside.reduce(f64::max).unwrap_or(1.0);
        (far(at[i], x) <= reach * (1.0 + 1e-9)).then_some(i)
    }
}

impl Figure {
    /// From one bar to the next along the axis as it is drawn, where they are closest together;
    /// none in a figure without bars.
    pub(super) fn bar_step(&self) -> Option<f64> {
        let log = self.log_x();
        let mut steps = self.visible().filter(|(_, t)| t.has_bars()).map(|(_, t)| t.least_step(log).unwrap_or(f64::INFINITY)).peekable();
        steps.peek()?;
        let least = steps.fold(f64::INFINITY, f64::min);
        Some(if least.is_finite() { least } else { 1.0 })
    }

    /// Everything measured in the figure is drawn as bars.
    pub fn is_of_bars(&self) -> bool {
        let mut own = self.visible().filter(|(_, t)| !t.is_calculated()).peekable();
        own.peek().is_some() && own.all(|(_, t)| t.has_bars())
    }

    /// The bars are counted along the axis: the harmonics of a signal, the runs of an experiment.
    pub fn counts(&self) -> bool {
        self.is_of_bars() && self.counted().is_some()
    }

    /// The places of the measured bars where those are counted, for what is worked out beside them;
    /// none in any other figure.
    pub(super) fn counted(&self) -> Option<Vec<f64>> {
        let bars = || self.traces.iter().filter(|t| !t.is_calculated() && t.has_bars());
        if !self.x_unit.trim().is_empty() || bars().map(Trace::len).sum::<usize>() > MANY {
            return None;
        }
        let at = places_of(bars());
        (!at.is_empty() && at.iter().all(|x| x.fract() == 0.0)).then_some(at)
    }

    /// Draws trace `i` as `curve`. Limits that are where the data end go on to be there: bars have
    /// some room beside them and stand on zero. Where they are few their values go over them.
    pub fn set_curve(&mut self, i: usize, curve: Curve) {
        let follows = self.follows();
        let Some(t) = self.traces.get_mut(i) else { return };
        let was = t.has_bars();
        t.curve = curve;
        if t.has_bars() == was {
            return;
        }
        if t.is_calculated() {
            // (what is worked out is so for each bar, not all along the axis)
            self.calculate();
        }
        let t = &mut self.traces[i];
        t.values = !was && t.len() <= FEW;
        if follows.x {
            self.fit_x();
        }
        if follows.y || follows.y_of_all {
            self.fit_y();
        }
    }

    /// Where along the axis a cursor asked for at `x` stands: in a figure of bars on one of them.
    pub fn on_a_bar(&self, x: f64) -> f64 {
        if !self.is_of_bars() {
            return x;
        }
        let log = self.log_x();
        let far = |v: f64| (along(v, log) - along(x, log)).abs();
        let nearest = |t: &Trace| {
            let (lo, hi) = t.x_range()?;
            t.bar_at(x.clamp(lo, hi), log).map(|i| t.data.x[i])
        };
        self.visible().filter(|(_, t)| t.has_bars()).filter_map(|(_, t)| nearest(t)).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(x)
    }

    /// The trace on whose bars calculated trace `i` is marked: the one that its levels are of.
    pub(super) fn level_of(&self, i: usize) -> Option<usize> {
        let t = self.traces.get(i)?;
        let levels = t.is_calculated() && t.marker.is_shape() && t.line == LineStyle::Off && !t.has_bars();
        // (a limit that is the same for all goes across the bars of all)
        let common = Figure::is_limit(t) && t.calc.as_deref().is_some_and(|c| c.of.is_none());
        let of = self.lies_over(i).filter(|_| levels && !common && self.counted().is_some())?;
        self.traces[of].has_bars().then_some(of)
    }

    /// Where on the page's axis trace `i` is marked for `x`: over the bar it belongs to, if any.
    pub(super) fn marked_at(&self, i: usize, x: f64) -> f64 {
        let of = if self.traces.get(i).is_some_and(Trace::has_bars) { Some(i) } else { self.level_of(i) };
        of.and_then(|of| Bars::of(self)?.middle(of, x)).unwrap_or(x)
    }

    /// The bar `by` places on from the one at `x`: of trace `of`, or of any that show.
    pub fn next_bar(&self, x: f64, by: i32, of: Option<usize>) -> f64 {
        let own = |i: usize| of.is_none_or(|of| of == i);
        let at = places_of(self.visible().filter(|(i, t)| t.has_bars() && own(*i)).map(|(_, t)| t));
        let Some(last) = at.len().checked_sub(1) else { return x };
        let i = at.partition_point(|v| *v < x).min(last) as i64 + i64::from(by);
        at[i.clamp(0, last as i64) as usize]
    }

    /// How far canvas point `c` is from the bar of trace `i` that it is over or nearest to: mostly
    /// across, as bars stand side by side.
    pub fn far_from_bar(&self, i: usize, f: &Frame, c: [f32; 2]) -> Option<f32> {
        let (bars, t) = (Bars::of(self)?, self.traces.get(i)?);
        let j = t.bar_at(f.x_at(c[0]), self.log_x())?;
        let b = bars.bar(self, f, i, j)?;
        let beside = (b.r.x0 - c[0]).max(c[0] - b.r.x1).max(0.0);
        let past = (b.r.y0 - c[1]).max(c[1] - b.r.y1).max(0.0);
        Some(4.0 * beside + 8.0 * f.k + past.min(40.0 * f.k))
    }
}

/// Where along the axis `traces` have samples, each place once.
fn places_of<'a>(traces: impl Iterator<Item = &'a Trace>) -> Vec<f64> {
    let mut at: Vec<f64> = traces.flat_map(|t| t.data.x[..t.len()].iter().copied()).collect();
    at.sort_by(f64::total_cmp);
    at.dedup();
    at
}

/// The height on the page at which a filled trace and bars start: that of zero, or the bottom of
/// the plot where there is none (decibels, a log axis).
pub(super) fn ground(fig: &Figure, t: &Trace, f: &Frame) -> f32 {
    let right = fig.on_right(t);
    let log = if right { f.r_log } else { f.y_log };
    let zero = (!log && t.has_zero()).then(|| t.y_of(fig.style, 0.0));
    zero.map_or(f.plot.y1, |z| if right { f.py_r(z) } else { f.py(z) }).clamp(f.plot.y0, f.plot.y1)
}

/// How the bars of a figure stand.
pub(super) struct Bars {
    /// The traces drawn as bars, from left to right at each place.
    traces: Vec<usize>,
    /// From one place to the next, along the axis as it is drawn.
    step: f64,
    /// How much of that the bars of a place take together.
    part: f64,
    log: bool,
}

/// One of them on the page.
pub(super) struct Bar {
    pub trace: usize,
    /// The place it is at along the axis as it is drawn, and how much it stands for.
    place: f64,
    value: f64,
    /// From where it starts to its value, or to the edge of the plot that it runs over.
    r: Bx,
    /// It hangs down from zero.
    down: bool,
    cut: bool,
}

/// What is to be written over a bar, or over some side by side.
struct Label {
    text: String,
    /// The bars, and the room they take together.
    of: Vec<usize>,
    r: Bx,
    /// From there to the value.
    gap: f32,
    down: bool,
    cut: bool,
}

/// A value over a bar and the room it takes.
pub(super) struct Value {
    pub r: Bx,
    size: f32,
    text: String,
}

impl Bars {
    pub fn of(fig: &Figure) -> Option<Bars> {
        let (step, log) = (fig.bar_step()?, fig.log_x());
        let traces: Vec<usize> = fig.visible().filter(|(_, t)| t.has_bars()).map(|(i, _)| i).collect();
        let v = fig.drawn_view();
        let places = (along(v.x1, log) - along(v.x0, log)) / step;
        // slim where there are few; closer together where there are many, or several side by side
        let one = (0.32 + 0.014 * places).clamp(0.4, 0.8);
        let part = 1.0 - (1.0 - one) * 0.8f64.powi(traces.len() as i32 - 1);
        Some(Bars { traces, step, part, log })
    }

    /// Where the bar of trace `i` that stands for `x` is along the axis, `share` of its width from
    /// its left edge.
    fn across(&self, i: usize, x: f64, share: f64) -> Option<f64> {
        let nth = self.traces.iter().position(|t| *t == i)? as f64;
        Some(moved(x, ((nth + share) / self.traces.len() as f64 - 0.5) * self.step * self.part, self.log))
    }

    /// The middle of that bar.
    pub fn middle(&self, i: usize, x: f64) -> Option<f64> {
        self.across(i, x, 0.5)
    }

    /// From one place to the next on the page.
    fn pitch(&self, f: &Frame) -> f32 {
        let v = &f.view;
        (self.step / (along(v.x1, self.log) - along(v.x0, self.log))) as f32 * f.plot.w()
    }

    /// The bars are wide enough on the page to be seen one by one.
    pub fn are_apart(&self, f: &Frame) -> bool {
        self.pitch(f) * self.part as f32 / self.traces.len() as f32 >= NARROWEST * f.k
    }

    /// The width of a level laid across the bars of a place, or across `one` of them: a little more
    /// than theirs, and clear of the one at the next place.
    pub fn level_width(&self, f: &Frame, one: bool) -> f32 {
        let w = self.pitch(f) * self.part as f32 / if one { self.traces.len() as f32 } else { 1.0 };
        (w + (0.5 * w).min(8.0 * f.k)).min(0.92 * self.pitch(f))
    }

    /// The bar of sample `j` of trace `i` on the page; none without a value.
    fn bar(&self, fig: &Figure, f: &Frame, i: usize, j: usize) -> Option<Bar> {
        let t = &fig.traces[i];
        let (x, value) = (t.data.x[j], t.data.y[j]);
        let (right, y) = (fig.on_right(t), t.y_of(fig.style, value));
        if !y.is_finite() || y <= 0.0 && (if right { f.r_log } else { f.y_log }) {
            return None;
        }
        let end = if right { f.py_r(y) } else { f.py(y) };
        let start = ground(fig, t, f);
        let [a, b] = [0.0, 1.0].map(|s| self.across(i, x, s).map(|x| f.px(x)));
        let (a, b) = (a?, b?);
        // the ground of the plot shows between two side by side
        let gap = if self.traces.len() > 1 { (2.0 * f.k).min(0.2 * (b - a)) } else { 0.0 };
        let seen = end.clamp(f.plot.y0, f.plot.y1);
        let r = Bx::new(a + gap / 2.0, start.min(seen), b - gap / 2.0, start.max(seen));
        Some(Bar { trace: i, place: along(x, self.log), value, r, down: end > start, cut: (end - seen).abs() > 0.5 })
    }

    /// The bars on the page `f`: those of the first trace, then those of the next.
    pub fn on(&self, fig: &Figure, f: &Frame) -> Vec<Bar> {
        let (from, to) = (moved(f.view.x0, -self.step, self.log), moved(f.view.x1, self.step, self.log));
        let shown = |b: &Bar| b.r.x1 > f.plot.x0 && b.r.x0 < f.plot.x1;
        self.traces.iter().flat_map(|&i| fig.traces[i].between(from, to).filter_map(move |j| self.bar(fig, f, i, j))).filter(shown).collect()
    }

    /// The numbers under the bars, as many as there is room for: of the orders 1, 2, 3... each,
    /// every other one or every fourth, which are odd, as on power analysers; of other even places
    /// those at round numbers. `bare`: without the unit. None where the axis has the usual ticks.
    pub fn ticks(&self, fig: &Figure, f: &Frame, k: f32, bare: bool) -> Option<AxisTicks> {
        if !self.are_apart(f) {
            return None;
        }
        let v = &f.view;
        let of = |i: usize| &fig.traces[i];
        let mut at: Vec<f64> = self.traces.iter().flat_map(|&i| of(i).between(v.x0, v.x1).map(move |j| of(i).data.x[j])).collect();
        at.sort_by(f64::total_cmp);
        let far = |a: f64, b: f64| along(b, self.log) - along(a, self.log);
        at.dedup_by(|b, a| far(*a, *b) < 0.01 * self.step);
        let first = *at.first()?;
        let ticks = Ticks { major: at, minor: Vec::new(), step: self.step, magnitude: v.x0.abs().max(v.x1.abs()) };
        let mut t = label_ticks(ticks, &x_axis(fig, v), bare);
        if self.log {
            // (the numbers of a log axis have one digit; a bar may stand at 31.5)
            let unit = if t.plain { "" } else { fig.x_unit.as_str() };
            for (x, s) in &mut t.major {
                *s = t.scale.filter(|_| t.plain).map_or_else(|| si_sig(*x, unit, 3, true), |scale| short(*x / scale));
            }
        }
        let need = t.major.iter().map(|(_, s)| fonts::width(s, TICK_PX * k, Font::Mono)).fold(0.0, f32::max) + 10.0 * k;

        // which place of an even row each is, counted from zero if they are at multiples of the
        // step, else from the first
        let whole = |u: f64| (u - u.round()).abs() < 0.01;
        let from = if whole(first / self.step) { 0.0 } else { first };
        let place = |x: f64| (x - from) / self.step;
        if !self.log && t.major.iter().all(|(x, _)| whole(place(*x))) {
            let starts = self.traces.iter().filter_map(|&i| of(i).data.x.first()).copied().fold(f64::INFINITY, f64::min);
            let orders = from == 0.0 && (place(starts) - 1.0).abs() < 0.01;
            let (steps, off): (&[i64], i64) = if orders { (&[1, 2, 4, 8, 20, 40], 1) } else { (&[1, 2, 5, 10, 20, 50, 100, 200, 500], 0) };
            let every = steps.iter().copied().find(|e| self.pitch(f) * *e as f32 >= need).unwrap_or(1000);
            t.major.retain(|(x, _)| (place(*x).round() as i64 - off).rem_euclid(every) == 0);
        } else {
            let mut last = f32::NEG_INFINITY;
            t.major.retain(|(x, _)| {
                let px = f.px(*x);
                let fits = px - last >= need;
                last = if fits { px } else { last };
                fits
            });
        }
        Some(t)
    }

    /// What the values over the bars say, for those whose trace shows them: without the unit where
    /// it is along the axis, and in the axis's own prefix.
    fn said(&self, fig: &Figure, f: &Frame, look: &Look, bars: &[Bar]) -> Vec<Option<String>> {
        let (left, right) = y_axes(fig, &f.view, grid_lines(f.plot.h(), f.k));
        // (a dot's label says it already)
        let labelled = |b: &Bar| b.dot(fig, self.log).is_some_and(|d| d.label);
        let said = |b: &Bar| fig.traces[b.trace].values && b.r.h() >= LEAST * f.plot.h() && !labelled(b);
        let text = |b: &Bar| {
            let t = &fig.traces[b.trace];
            if fig.style == Style::Scope {
                return look.number(chart::fmt_value(b.value, &t.unit, 3));
            }
            let on_right = fig.on_right(t);
            let (axis, unit, top) = if on_right { (&right, &fig.right_unit, f.view.r1) } else { (&left, &fig.y_unit, f.view.y1) };
            let Some(scale) = axis.scale else { return look.plain_number(si_sig(b.value, "", 3, true)) };
            let peers = || bars.iter().filter(|o| said(o) && fig.on_right(&fig.traces[o.trace]) == on_right).map(|o| o.value / scale);
            let digits = match unit.as_str() {
                // (the whole that the others are a part of)
                "%" if (b.value - 100.0).abs() < 0.05 => 0,
                "%" => 1 + usize::from(top < 5.0),
                u if u.starts_with("dB") => 1,
                _ if peers().all(|v| v.fract() == 0.0) => 0,
                // the largest one to three digits
                _ => (2.0 - peers().fold(0.0, |m: f64, v| m.max(v.abs())).log10().floor()).clamp(0.0, 4.0) as usize,
            };
            let v = b.value / scale;
            let v = if v.abs() < 0.5 * 10f64.powi(-(digits as i32)) { 0.0 } else { v };
            look.plain_number(if v == 0.0 { "0".into() } else { format!("{v:.digits$}") })
        };
        bars.iter().map(|b| said(b).then(|| text(b))).collect()
    }

    /// The values over the bars: as large as lets every one be written. Where even small ones do not
    /// all have room, as large as lets the most traces have all of theirs, and of the others those of
    /// the highest bars: from the first on that has none, the lower ones of its trace go without, so
    /// that what is there is no chance selection.
    /// They keep clear of `marks`, what else is marked in the plot.
    pub fn values(&self, fig: &Figure, f: &Frame, look: &Look, bars: &[Bar], marks: &[Bx]) -> Vec<Value> {
        let labels = self.labels(self.said(fig, f, look, bars), fig, bars, f.k);
        let all: usize = labels.iter().map(Vec::len).sum();
        let mut best: Option<(usize, bool, Vec<Value>)> = None;
        for size in VALUE_SIZES {
            let (v, cut_short) = placed(f, bars, marks, &labels, size * TICK_PX * f.k);
            let some_missing = v.len() < all;
            if best.as_ref().is_none_or(|b| (cut_short, some_missing) < (b.0, b.1)) {
                best = Some((cut_short, some_missing, v));
            }
            if !some_missing {
                break;
            }
        }
        best.map(|b| b.2).unwrap_or_default()
    }

    /// What is written, by the place it is at: those with the longest bars first. Bars side by side
    /// that are worth the same - the fundamentals of two signals, each 100 % - share one value.
    fn labels(&self, mut said: Vec<Option<String>>, fig: &Figure, bars: &[Bar], k: f32) -> Vec<Vec<Label>> {
        let mut row: Vec<usize> = (0..bars.len()).filter(|i| said[*i].is_some()).collect();
        row.sort_by(|a, b| bars[*a].r.x0.total_cmp(&bars[*b].r.x0));
        let mut places: Vec<Vec<Label>> = Vec::new();
        for i in row {
            let (b, text) = (&bars[i], said[i].take().unwrap_or_default());
            let at = places.last_mut().filter(|l| (b.place - bars[l[0].of[0]].place).abs() < 0.01 * self.step);
            let alike = |l: &Label| l.text == text && (l.down, l.cut) == (b.down, b.cut) && (l.r.h() - b.r.h()).abs() < k && b.r.x0 - l.r.x1 < b.r.w();
            let gap = VALUE_GAP + if b.dot(fig, self.log).is_some() { DOT_ROOM } else { 0.0 };
            let new = |text| Label { text, of: vec![i], r: b.r, gap: gap * k, down: b.down, cut: b.cut };
            match at {
                Some(l) => match l.last_mut().filter(|l| alike(l)) {
                    Some(l) => {
                        l.of.push(i);
                        l.r.x1 = b.r.x1;
                        l.gap = l.gap.max(gap * k);
                    }
                    None => l.push(new(text)),
                },
                None => places.push(vec![new(text)]),
            }
        }
        let longest = |l: &[Label]| l.iter().map(|l| l.r.h()).fold(0.0, f32::max);
        places.sort_by(|a, b| longest(b).total_cmp(&longest(a)));
        places
    }
}

/// Finds room for `labels` at `size`, each over the middle of what it is the value of, or as little
/// aside as clears the bars and the values beside it, and above a mark that is there. With how many
/// traces have some without room.
fn placed(f: &Frame, bars: &[Bar], marks: &[Bx], labels: &[Vec<Label>], size: f32) -> (Vec<Value>, usize) {
    let (k, plot) = (f.k, f.plot);
    let (cap, free) = (fonts::cap_height(size, Font::Mono), VALUE_FREE * k);
    let tall = cap + 2.0 * free;
    let half = |l: &Label| fonts::width(&l.text, size, Font::Mono) / 2.0 + free;
    let height = |l: &Label| {
        let mut y = if l.down { l.r.y1 + l.gap - free } else { l.r.y0 - l.gap - cap - free };
        // past the marks on its way, one after the other
        for _ in 0..4 {
            let r = Bx::new(l.r.x0, y, l.r.x1, y + tall);
            let Some(m) = marks.iter().find(|m| overlap(**m, r) > 0.0) else { break };
            y = if l.down { m.y1 + 0.01 * k } else { m.y0 - tall - 0.01 * k };
        }
        y
    };
    // from left to right, for those near one to be found
    let mut row: Vec<usize> = (0..bars.len()).filter(|i| bars[*i].r.h() > 0.5).collect();
    row.sort_by(|a, b| bars[*a].r.x0.total_cmp(&bars[*b].r.x0));
    let widest = bars.iter().map(|b| b.r.w()).fold(0.0, f32::max);
    let hits_a_bar = |r: &Bx, own: &[usize]| {
        let from = row.partition_point(|i| bars[*i].r.x0 < r.x0 - widest);
        row[from..].iter().take_while(|i| bars[**i].r.x0 < r.x1).any(|i| !own.contains(i) && overlap(*r, bars[*i].r) > 0.0)
    };

    let mut out: Vec<Value> = Vec::new();
    let mut silent: Vec<usize> = Vec::new();
    for place in labels {
        let mut own: Vec<&Label> = place.iter().filter(|l| !l.of.iter().all(|i| silent.contains(&bars[*i].trace))).collect();
        while !own.is_empty() {
            // two that would touch give way to each other
            let mut mid: Vec<f32> = own.iter().map(|l| l.r.center()[0]).collect();
            for _ in 0..4 {
                for n in 1..own.len() {
                    let (a, b) = (own[n - 1], own[n]);
                    let over = mid[n - 1] + half(a) - (mid[n] - half(b));
                    if over > 0.0 && (height(a) - height(b)).abs() < tall {
                        mid[n - 1] -= over / 2.0;
                        mid[n] += over / 2.0;
                    }
                }
            }
            let mut order: Vec<usize> = (0..own.len()).collect();
            order.sort_by(|a, b| own[*b].r.h().total_cmp(&own[*a].r.h()));
            let mut found: Vec<Value> = Vec::new();
            let without = order.into_iter().find(|&n| {
                let (l, w) = (own[n], half(own[n]));
                let clear = |x: f32, y: f32| {
                    let r = Bx::new(x - w, y, x + w, y + tall);
                    let inside = r.x0 >= plot.x0 && r.x1 <= plot.x1 && r.y0 >= plot.y0 && r.y1 <= plot.y1;
                    let free = |o: &Bx| overlap(*o, r) <= 0.0;
                    (inside && !hits_a_bar(&r, &l.of) && out.iter().chain(&found).all(|o| free(&o.r)) && marks.iter().all(free)).then_some(r)
                };
                let (c, y) = (l.r.center()[0], height(l));
                let r = if l.cut || y < plot.y0 || y + tall > plot.y1 {
                    // beside a bar that runs off the plot, or up to its edge
                    let y = if l.down { plot.y1 - tall - 2.0 * k } else { plot.y0 + 2.0 * k };
                    [l.r.x1 + w + k, l.r.x0 - w - k].into_iter().find_map(|x| clear(x, y))
                } else {
                    // (the first and the last one within the plot,) never so far aside that it is
                    // over another bar than its own
                    let mid = mid[n].min(plot.x1 - w).max(plot.x0 + w);
                    let aside = (0..=(w / k) as i32).flat_map(|n| [n as f32 * k, -(n as f32) * k]);
                    aside.map(|d| mid + d).filter(|x| (x - c).abs() < w).find_map(|x| clear(x, y))
                };
                found.extend(r.map(|r| Value { r, size, text: l.text.clone() }));
                r.is_none()
            });
            let Some(n) = without else {
                out.extend(found);
                break;
            };
            let l = own.remove(n);
            if !l.cut {
                silent.extend(l.of.iter().map(|i| bars[*i].trace));
            }
        }
    }
    silent.sort_unstable();
    silent.dedup();
    (out, silent.len())
}

impl Value {
    pub fn draw(&self, p: &mut Painter) {
        let (at, ink) = ([self.r.center()[0], self.r.y1 - VALUE_FREE * p.k], p.look.ink);
        p.text(at, self.text.clone(), self.size, Font::Mono, ink, Anchor::Middle);
    }
}

impl Bar {
    /// The dot on its end.
    fn dot<'a>(&self, fig: &'a Figure, log: bool) -> Option<&'a Dot> {
        fig.dots.iter().find(|d| d.trace == self.trace && fig.dot_reads(d).is_some_and(|(x, _)| along(x, log) == self.place))
    }

    pub fn draw(&self, out: &mut Vec<Prim>, shade: Shade, c: Rgba, look: &Look, k: f32) {
        let r = self.r;
        if r.h() < 0.05 {
            return;
        }
        if shade == Shade::Tint {
            out.push(Prim::Rect { r, fill: Some(c), stroke: None, radius: 0.0 });
        } else {
            // (the outline within the bar, which is as wide as a solid one)
            let pen = Pen::new(1.5 * k, c);
            let inner = r.expand(-(pen.width / 2.0).min(r.w() / 4.0).min(r.h() / 2.0));
            out.push(area_under(&[[inner.x0, inner.y0], [inner.x1, inner.y0]], inner.y1, shade, c, k));
            out.push(Prim::Rect { r: inner, fill: None, stroke: Some(pen), radius: 0.0 });
        }
        if self.cut && r.h() > 30.0 * k {
            // it goes on: broken by a slanted gap near the edge
            let (y, gap, slant) = (if self.down { r.y1 - 20.0 * k } else { r.y0 + 16.0 * k }, 4.0 * k, (0.25 * r.w()).min(6.0 * k));
            let (x0, x1) = (r.x0 - k, r.x1 + k);
            out.push(Prim::Poly { pts: vec![[x0, y + slant], [x1, y - slant], [x1, y - slant + gap], [x0, y + slant + gap]], fill: look.plot });
        }
    }

    /// Points all over it, at most `step` apart: what a box laid over it would hide.
    pub fn cover(&self, step: [f32; 2], out: &mut Vec<[f32; 2]>) {
        let n = |len: f32, step: f32| (len / step).ceil().clamp(1.0, 2000.0) as usize;
        let (nx, ny) = (n(self.r.w(), step[0]), n(self.r.h(), step[1]));
        let at = |lo: f32, len: f32, i: usize, n: usize| lo + len * (i as f32 + 0.5) / n as f32;
        out.extend((0..ny).flat_map(|j| (0..nx).map(move |i| [at(self.r.x0, self.r.w(), i, nx), at(self.r.y0, self.r.h(), j, ny)])));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A figure of the harmonics up to `orders`, each trace by the level at an order.
    fn harmonics(orders: usize, traces: &[&dyn Fn(f64) -> f64]) -> Figure {
        let mut fig =
            Figure { style: Style::Plot, x_label: "Harmonic order".into(), x_unit: String::new(), y_label: "Share".into(), y_unit: "%".into(), ..Figure::default() };
        for (i, level) in traces.iter().enumerate() {
            let x: Vec<f64> = (1..=orders).map(|n| n as f64).collect();
            let y = x.iter().map(|n| level(*n)).collect();
            fig.traces.push(Trace {
                name: format!("CH{}", i + 1),
                role: [Role::Ch1, Role::Ch2, Role::Math][i],
                unit: "%".into(),
                curve: Curve::Bars,
                values: true,
                data: Arc::new(Samples { x, y }),
                ..Trace::default()
            });
        }
        fig.fit();
        fig
    }

    fn square(n: f64) -> f64 {
        if n % 2.0 == 1.0 { 100.0 / n } else { 0.0 }
    }

    fn triangle(n: f64) -> f64 {
        square(n) / n
    }

    /// The frame, the bars and the values of a figure as it is drawn.
    fn drawn(fig: &Figure) -> (Frame, Vec<Bar>, Vec<Value>) {
        let look = Look::light();
        let scene = render(fig, &look);
        let bars = Bars::of(fig).unwrap();
        let on = bars.on(fig, &scene.frame);
        let values = bars.values(fig, &scene.frame, &look, &on, &[]);
        (scene.frame, on, values)
    }

    fn said(values: &[Value]) -> Vec<&str> {
        let mut v: Vec<&Value> = values.iter().collect();
        v.sort_by(|a, b| a.r.x0.total_cmp(&b.r.x0));
        v.into_iter().map(|v| v.text.as_str()).collect()
    }

    /// The numbers along the horizontal axis.
    fn numbers(fig: &Figure) -> Vec<String> {
        let f = render(fig, &Look::light()).frame;
        Bars::of(fig).and_then(|b| b.ticks(fig, &f, f.k, false)).unwrap().major.into_iter().map(|(_, s)| s).collect()
    }

    #[test]
    fn bars_stand_on_zero_side_by_side_at_their_place() {
        for traces in 1..=3 {
            let fig = harmonics(10, &[&square as &dyn Fn(f64) -> f64, &triangle, &square][..traces]);
            let (f, bars, _) = drawn(&fig);
            assert_eq!(bars.len(), 10 * traces);
            for n in 1..=10 {
                let at: Vec<&Bar> = bars.iter().filter(|b| b.place == n as f64).collect();
                let (x, step) = (f.px(n as f64), f.px(2.0) - f.px(1.0));
                // together in the middle of their place, with a gap between them and to the next
                assert!(((at[0].r.x0 + at[traces - 1].r.x1) / 2.0 - x).abs() < 0.1, "{traces} {n}");
                assert!(at[0].r.x0 > x - 0.45 * step && at.windows(2).all(|w| w[1].r.x0 - w[0].r.x1 > 0.5));
                for b in at {
                    let v = fig.traces[b.trace].value_at(n as f64).unwrap();
                    assert!((b.r.y1 - f.py(0.0)).abs() < 0.01 && (b.r.y0 - f.py(v)).abs() < 0.01 && !b.down && !b.cut);
                }
            }
            // the axis starts at zero, and the first and the last bar are whole
            assert!(fig.view.y0 == 0.0 && fig.view.y1 > 105.0);
            assert!(bars.iter().all(|b| b.r.x0 > f.plot.x0 + 2.0 && b.r.x1 < f.plot.x1 - 2.0));
        }
        // below zero they hang down, and there is room for them
        let fig = harmonics(6, &[&|n| if n % 2.0 == 0.0 { -40.0 } else { 60.0 }]);
        let (f, bars, values) = drawn(&fig);
        assert!(fig.view.y0 < -40.0 && bars.iter().filter(|b| b.down).count() == 3);
        assert!(bars.iter().filter(|b| b.down).all(|b| (b.r.y0 - f.py(0.0)).abs() < 0.01 && (b.r.y1 - f.py(-40.0)).abs() < 0.01));
        assert!(values.iter().filter(|v| v.text == "-40.0").all(|v| v.r.y0 > f.py(-40.0)) && values.len() == 6, "{:?}", said(&values));
    }

    #[test]
    fn decibels_start_at_the_bottom_and_a_log_axis_too() {
        let mut fig = harmonics(9, &[&|n| -10.0 * n]);
        (fig.y_unit, fig.traces[0].unit) = ("dB".into(), "dB".into());
        fig.fit_y();
        (fig.view.y0, fig.view.y1) = (-60.0, 5.0);
        let (f, bars, values) = drawn(&fig);
        assert!(bars.iter().take(6).all(|b| b.r.y1 == f.plot.y1 && !b.down && !b.cut));
        // one below the bottom has no height, and no value
        assert!(bars[7].r.h() < 0.01 && values.len() == 5, "{:?}", said(&values));
        let mut fig = harmonics(5, &[&|n| 10f64.powf(n)]);
        fig.set_log(false, true, false);
        let (f, bars, _) = drawn(&fig);
        assert!(bars.iter().all(|b| b.r.y1 == f.plot.y1) && bars[4].r.h() > 3.0 * bars[1].r.h());
    }

    #[test]
    fn the_numbers_are_those_of_the_orders() {
        // each, or the odd ones, or every other of those: what there is room for
        let of = |n: usize, pt: f32| {
            let mut fig = harmonics(n, &[&square]);
            fig.text = fig.page().with_points(pt).text;
            numbers(&fig)
        };
        let every = |n: usize, by: usize| (1..=n).step_by(by).map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!([of(10, 7.0), of(25, 7.0), of(25, 10.0), of(50, 7.0), of(50, 10.0)], [every(10, 1), every(25, 1), every(25, 2), every(50, 2), every(50, 4)]);
        // counts from zero have round ones, and so do steps of ten
        let shifted = |by: f64, step: f64, n: usize| {
            let mut fig = harmonics(n, &[&square]);
            fig.text = fig.page().with_points(14.0).text;
            fig.traces[0].data = Arc::new(Samples { x: (0..n).map(|i| by + step * i as f64).collect(), y: vec![5.0; n] });
            fig.fit();
            numbers(&fig)
        };
        assert_eq!(shifted(0.0, 1.0, 41), ["0", "5", "10", "15", "20", "25", "30", "35", "40"]);
        assert_eq!(shifted(10.0, 10.0, 5), ["10", "20", "30", "40", "50"]);
        // bars of any place have theirs, as many as fit: the bands of an octave filter
        let mut fig = harmonics(10, &[&square]);
        let bands = vec![31.5, 63.0, 125.0, 250.0, 500.0, 1e3, 2e3, 4e3, 8e3, 16e3];
        fig.traces[0].data = Arc::new(Samples { x: bands, y: vec![5.0; 10] });
        fig.x_unit = "Hz".into();
        fig.set_log(true, false, false);
        let n = numbers(&fig);
        assert!(n.len() == 10 && n[0].starts_with("31.5") && n[9].starts_with("16"), "{n:?}");
    }

    #[test]
    fn values_have_room_of_their_own() {
        for (orders, size, cm, pt) in [
            (10, [1600, 900], 16.0, 7.0),
            (25, [1600, 900], 16.0, 7.0),
            (25, [1600, 900], 16.0, 10.0),
            (50, [1600, 900], 16.0, 7.0),
            (25, [1000, 750], 8.5, 7.0),
            (50, [2400, 1000], 25.0, 6.0),
        ] {
            for n in 1..=3 {
                let mut fig = harmonics(orders, &[&square as &dyn Fn(f64) -> f64, &triangle, &|n| 80.0 / n][..n]);
                (fig.width, fig.height, fig.print_cm) = (size[0], size[1], cm);
                fig.text = fig.page().with_points(pt).text;
                let (f, bars, values) = drawn(&fig);
                let what = format!("{orders} orders, {size:?}, {pt} pt, {n} traces: {:?}", said(&values));
                for (i, v) in values.iter().enumerate() {
                    assert!(v.r.x0 >= f.plot.x0 - 0.01 && v.r.x1 <= f.plot.x1 + 0.01 && v.r.y0 >= f.plot.y0 - 0.01, "{what}");
                    assert!(values[..i].iter().all(|o| overlap(o.r, v.r) <= 0.0), "{what}");
                    // over no bar at all, its own included
                    assert!(bars.iter().all(|b| b.r.h() <= 0.5 || overlap(b.r, v.r) <= 0.0), "{what}");
                }
                // the highest one always has its value
                assert!(values.iter().any(|v| v.text == "100"), "{what}");
            }
        }
    }

    #[test]
    fn one_trace_with_all_its_values_is_better_than_larger_ones() {
        // in decibels to -60: the numbers of the two are too wide to stand side by side
        let mut sizes = Vec::new();
        for pt in [6.0, 8.0, 9.0, 10.0] {
            let mut fig = harmonics(25, &[&triangle, &square]);
            for t in &mut fig.traces {
                let db = t.data.y.iter().map(|v| if *v > 0.0 { 20.0 * (v / 100.0).log10() } else { f64::NAN }).collect();
                (t.unit, t.data) = ("dB".into(), Arc::new(Samples { x: t.data.x.clone(), y: db }));
            }
            fig.y_unit = "dB".into();
            fig.fit();
            (fig.view.y0, fig.view.y1) = (-60.0, 4.8);
            fig.text = fig.page().with_points(pt).text;
            let (_, _, values) = drawn(&fig);
            let there = |n: &u32| said(&values).contains(&format!("{:.1}", -20.0 * f64::from(*n).log10()).replace('-', "\u{2212}").as_str());
            // the square's to the last one, whatever has to become smaller for them
            assert_eq!((3..=25).step_by(2).filter(there).count(), 12, "{pt}: {:?}", said(&values));
            sizes.push((100.0 * values[0].size / (TICK_PX * fig.text)).round());
        }
        assert_eq!(sizes, [86.0, 86.0, 78.0, 70.0]);
    }

    #[test]
    fn values_are_all_there_or_those_of_the_highest_bars() {
        let (_, _, values) = drawn(&harmonics(25, &[&square]));
        let all = ["100", "33.3", "20.0", "14.3", "11.1", "9.1", "7.7", "6.7", "5.9", "5.3", "4.8", "4.3", "4.0"];
        assert_eq!(said(&values), all);
        // the same value side by side is written once
        let (f, bars, values) = drawn(&harmonics(10, &[&square, &triangle]));
        assert_eq!(said(&values)[..3], ["100", "33.3", "11.1"]);
        let one = values.iter().find(|v| v.text == "100").unwrap();
        assert!((one.r.center()[0] - f.px(1.0)).abs() < 0.1 && bars[0].r.x1 < one.r.center()[0]);
        // where there is no room for all, no lower one has what a higher one of its trace has not
        for (orders, pt) in [(25, 11.0), (25, 14.0), (50, 7.0), (50, 10.0)] {
            let mut fig = harmonics(orders, &[&|n| 100.0 / n.sqrt()]);
            fig.text = fig.page().with_points(pt).text;
            let (_, _, values) = drawn(&fig);
            let expected: Vec<String> = (1..=values.len()).map(|n| if n == 1 { "100".into() } else { format!("{:.1}", 100.0 / (n as f64).sqrt()) }).collect();
            let mut said = said(&values);
            said.sort_by_key(|v| std::cmp::Reverse((v.parse::<f64>().unwrap() * 10.0) as i64));
            assert!(!said.is_empty() && said == expected, "{orders} {pt}: {said:?}");
        }
        // switched off there are none
        let mut fig = harmonics(10, &[&square]);
        fig.traces[0].values = false;
        assert!(drawn(&fig).2.is_empty());
    }

    #[test]
    fn a_bar_that_runs_off_the_plot_is_broken_and_has_its_value_beside_it() {
        let mut fig = harmonics(10, &[&square]);
        fig.view.y1 = 21.6;
        let (f, bars, values) = drawn(&fig);
        assert!(bars[0].cut && bars[2].cut && !bars[4].cut && bars[0].r.y0 == f.plot.y0);
        let of = |text: &str| values.iter().find(|v| v.text == text).unwrap_or_else(|| panic!("no {text}: {:?}", said(&values)));
        assert!(of("100").r.x0 >= bars[0].r.x1 && of("33.3").r.x0 >= bars[2].r.x1 && of("100").r.y0 < f.plot.y0 + 5.0);
        // with a finer scale the small ones have a digit more
        fig.view.y1 = 4.0;
        fig.traces[0].data = Arc::new(Samples { x: vec![1.0, 2.0, 3.0], y: vec![100.0, 0.127, 2.5] });
        let (_, _, values) = drawn(&fig);
        assert_eq!(said(&values), ["100", "0.13", "2.50"]);
    }

    #[test]
    fn many_bars_are_an_area() {
        let fig = harmonics(4000, &[&|n| 50.0 + 40.0 * (n / 300.0).sin()]);
        let scene = render(&fig, &Look::light());
        assert!(!Bars::of(&fig).unwrap().are_apart(&scene.frame));
        let areas = scene.prims.iter().filter(|p| matches!(p, Prim::Area { .. })).count();
        assert!(areas == 1 && scene.prims.len() < 200, "{areas} {}", scene.prims.len());
        // its axis has the numbers of any other
        assert!(Bars::of(&fig).unwrap().ticks(&fig, &scene.frame, 1.0, false).is_none());
    }

    #[test]
    fn a_trace_becomes_bars_and_a_line_again() {
        let mut fig = harmonics(12, &[&square]);
        (fig.traces[0].curve, fig.traces[0].values) = (Curve::Lines, false);
        fig.fit();
        let line = fig.view;
        assert_eq!((line.x0, line.x1), (1.0, 12.0));
        fig.set_curve(0, Curve::Bars);
        assert!(fig.traces[0].has_bars() && fig.traces[0].values);
        assert_eq!((fig.view.x0, fig.view.x1, fig.view.y0), (0.25, 12.75, 0.0));
        fig.set_curve(0, Curve::Lines);
        assert_eq!(fig.view, line);
        // a view that was chosen stays
        (fig.view.x0, fig.view.x1, fig.view.y1) = (2.0, 9.0, 40.0);
        let chosen = fig.view;
        fig.set_curve(0, Curve::Bars);
        assert_eq!(fig.view, chosen);
        // neither a path nor a curve of a formula has any
        fig.traces[0].path = true;
        assert!(!fig.traces[0].has_bars() && !fig.is_of_bars());
    }

    #[test]
    fn cursors_and_dots_keep_to_the_bars() {
        let mut fig = harmonics(10, &[&square, &triangle]);
        assert_eq!([3.4, 0.2, 99.0].map(|x| fig.on_a_bar(x)), [3.0, 1.0, 10.0]);
        assert_eq!([fig.next_bar(3.0, 1, None), fig.next_bar(3.0, -10, Some(1)), fig.next_bar(9.0, 5, None)], [4.0, 1.0, 10.0]);
        for x in [3.0, 5.0] {
            fig.cursors.push(Cursor { axis: CursorAxis::X, at: x, ..Cursor::default() });
        }
        let lines: Vec<String> = fig.readout_lines(&Look::light()).iter().map(|l| l.replace(fonts::NARROW, " ")).collect();
        assert_eq!(lines, ["n_A = 3   CH1 33.33 %   CH2 11.11 %", "n_B = 5   CH1 20.00 %   CH2 4.00 %", "\u{394}n = 2"]);
        fig.cursors.clear();
        // a dot sits on the end of its trace's bar and reads it
        let f = render(&fig, &Look::light()).frame;
        let c = [f.px(7.0) + 3.0, f.py(60.0)];
        fig.dots.push(Dot { trace: 1, x: fig.place_on(1, &f, c), label: true, ..Dot::default() });
        assert_eq!(fig.dot_reads(&fig.dots[0]).map(|(x, v)| (x, (v * 100.0).round())), Some((7.0, 204.0)));
        let (_, bars, values) = drawn(&fig);
        let own = bars.iter().find(|b| b.trace == 1 && b.place == 7.0).unwrap();
        let (x, y, _) = fig.dot_point(&fig.dots[0]).unwrap();
        assert!((f.px(x) - own.r.center()[0]).abs() < 0.1 && (f.py(y) - own.r.y0).abs() < 0.1);
        // its label has the value: there is not another one over the bar
        assert!(!said(&values).contains(&"2.0") && said(&values).contains(&"14.3"));
        let texts: Vec<String> =
            render(&fig, &Look::light()).prims.iter().filter_map(|p| if let Prim::Text(t) = p { Some(t.text.replace(fonts::NARROW, " ")) } else { None }).collect();
        assert!(texts.contains(&"n = 7".to_string()), "{texts:?}");
        // without its label the dot has room under the value
        fig.dots[0].label = false;
        let (_, _, values) = drawn(&fig);
        let v = values.iter().find(|v| v.text == "2.0").unwrap();
        assert!(own.r.y0 - v.r.y1 > DOT_ROOM * f.k);
        // bars of anything else are not counted
        fig.x_unit = "Hz".into();
        assert!(!fig.counts());
    }

    #[test]
    fn the_bar_under_the_pointer_is_found() {
        let fig = harmonics(10, &[&square, &triangle]);
        let (f, bars, _) = drawn(&fig);
        let near = |c: [f32; 2]| (0..2).min_by(|a, b| fig.far_from_bar(*a, &f, c).unwrap().total_cmp(&fig.far_from_bar(*b, &f, c).unwrap())).unwrap();
        for b in &bars {
            // on it, a little above it, and at the foot of a flat one
            assert_eq!(near(b.r.center()), b.trace);
            assert_eq!(near([b.r.center()[0], b.r.y0 - 12.0]), b.trace);
        }
    }

    #[test]
    fn black_and_white_bars_are_told_apart() {
        let mut fig = harmonics(10, &[&square, &triangle, &|n| 60.0 / n]);
        fig.mono = true;
        let inked = render(&fig, &Look::black()).inked.unwrap().0;
        let shades: Vec<Shade> = inked.traces.iter().map(|t| t.shade).collect();
        assert!(shades[0] == Shade::Tint && shades[1] != shades[0] && shades[2] != shades[1] && shades[2] != shades[0], "{shades:?}");
    }
}
