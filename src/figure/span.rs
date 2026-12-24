//! The measuring arrow of a figure: a line with a head at each end between two points, as on a
//! drawing, that says how far they are apart - a time or a difference of levels. An end put on a
//! trace stays on it, so the value follows the data.

use super::*;

/// What a measuring arrow measures.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Span {
    /// What lies between its ends: a time (X) or a difference of levels (Y).
    pub axis: CursorAxis,
    /// Where the arrow runs: at this height (X), or at this place along the axis (Y).
    pub line: f64,
    /// The trace each end stays on.
    pub on: [Option<usize>; 2],
    /// The trace an end that is on none reads its level from (scope style).
    pub trace: usize,
    /// Tells 1/Δt too.
    pub inverse: bool,
}

impl Default for Span {
    fn default() -> Self {
        Span { axis: CursorAxis::X, line: 0.0, on: [None; 2], trace: 0, inverse: false }
    }
}

/// How far a head reaches along the line, at line width `width` and k = 1.
fn head(width: f32) -> f32 {
    8.0 + 2.0 * width
}

/// The ends of the arrow itself: those of what it measures, brought onto its line.
pub(super) fn on_line(n: &Note, f: &Frame) -> [[f32; 2]; 2] {
    let s = n.span.unwrap_or_default();
    [n.a, n.b].map(|q| match s.axis {
        CursorAxis::X => [f.px(q[0]), f.py(s.line)],
        CursorAxis::Y => [f.px(s.line), f.py(q[1])],
    })
}

/// Where the text of a size of `w` by `h` goes: on the middle of the line where it is long enough,
/// else above it, or beside one that stands upright.
pub(super) fn text_place(n: &Note, f: &Frame, [w, h]: [f32; 2]) -> Bx {
    let [a, b] = on_line(n, f);
    let room = 2.0 * (head(n.width) + 8.0) * f.k;
    let gap = 8.0 * f.k;
    if n.span.unwrap_or_default().axis == CursorAxis::X {
        // the middle of what shows of it
        let [x0, x1] = [a[0].min(b[0]).max(f.plot.x0), a[0].max(b[0]).min(f.plot.x1)];
        let c = [(x0 + x1) / 2.0, a[1]];
        let y0 = if x1 - x0 >= w + room { c[1] - h / 2.0 } else { c[1] - gap - h };
        return Bx { x0: c[0] - w / 2.0, y0, x1: c[0] + w / 2.0, y1: y0 + h };
    }
    let [y0, y1] = [a[1].min(b[1]).max(f.plot.y0), a[1].max(b[1]).min(f.plot.y1)];
    let c = [a[0], (y0 + y1) / 2.0];
    let x0 = if y1 - y0 >= h + room {
        c[0] - w / 2.0
    } else if c[0] + gap + w > f.plot.x1 {
        c[0] - gap - w
    } else {
        c[0] + gap
    };
    Bx { x0, y0: c[1] - h / 2.0, x1: x0 + w, y1: c[1] + h / 2.0 }
}

/// Draws note `i`, a measuring arrow whose ends and words are worked out.
pub(super) fn draw(p: &mut Painter, f: &Frame, i: usize, n: &Note, col: Rgba, pen: Pen) {
    let k = p.k;
    let s = n.span.unwrap_or_default();
    let ends = on_line(n, f);
    let points = [f.at(n.a), f.at(n.b)];
    let [a, b] = ends;
    if ![a, b].iter().chain(&points).flatten().all(|v| v.is_finite()) {
        return;
    }
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    let dir = if len > 1e-3 { [(b[0] - a[0]) / len, (b[1] - a[1]) / len] } else { [1.0, 0.0] };
    let dir = if len > 1e-3 || s.axis == CursorAxis::X { dir } else { [0.0, 1.0] };
    let side = [-dir[1], dir[0]];
    let past = |q: [f32; 2], d: [f32; 2], by: f32| [q[0] + d[0] * by, q[1] + d[1] * by];
    // from what is measured to the line and a little past it
    let thin = Pen::new((1.0 * k).max(0.6), col.alpha(0.85));
    for (at, end) in points.into_iter().zip(ends) {
        let off = (end[0] - at[0]) * side[0] + (end[1] - at[1]) * side[1];
        p.seg(past(end, side, -6.0 * k), past(end, side, 6.0 * k), thin);
        if off.abs() > 6.0 * k {
            p.seg(at, end, thin);
        }
    }
    // the heads inside, or outside where there is no room for them
    let hl = head(n.width) * k;
    let inside = len > 2.6 * hl;
    let text = note_text_place(n, f);
    let back = if inside { 0.8 * hl } else { -0.8 * hl };
    let tail = if inside { [past(a, dir, back), past(b, dir, -back)] } else { [past(a, dir, 2.0 * back), past(b, dir, -2.0 * back)] };
    if inside {
        // open where the text stands on it
        match text.map(|t| cut(tail, t.expand(if n.boxed { 0.0 } else { 3.0 * k }))) {
            Some(Some([q0, q1])) => {
                p.seg(tail[0], q0, pen);
                p.seg(q1, tail[1], pen);
            }
            _ => p.seg(tail[0], tail[1], pen),
        }
    } else {
        p.seg(tail[0], past(a, dir, back), pen);
        p.seg(past(b, dir, -back), tail[1], pen);
        p.seg(a, b, Pen { dash: None, ..pen });
    }
    for (tip, way) in [(a, if inside { 1.0 } else { -1.0 }), (b, if inside { -1.0 } else { 1.0 })] {
        let base = past(tip, dir, way * hl);
        p.out.push(Prim::Poly { pts: vec![tip, past(base, side, 0.36 * hl), past(base, side, -0.36 * hl)], fill: col });
    }
    for (at, on) in points.into_iter().zip(s.on) {
        if on.is_some() {
            let look = p.look;
            p.out.push(Prim::Ellipse { c: at, r: [3.4 * k; 2], fill: Some(col), stroke: Some(Pen::new(1.0 * k, look.plot)) });
        }
    }
    p.hits.push(Hit { item: Item::Note(i), bx: Bx::new(tail[0][0], tail[0][1], tail[1][0], tail[1][1]).expand(6.0 * k), seg: Some(if inside { [a, b] } else { tail }) });
    if let Some(bx) = note_text(p, n, f, col) {
        p.hits.push(Hit { item: Item::Note(i), bx, seg: None });
    }
}

fn note_text_place(n: &Note, f: &Frame) -> Option<Bx> {
    (!n.text.trim().is_empty()).then(|| note_text_box(n, f))
}

/// Where a level or upright line runs into the box `t` and out of it again.
fn cut([a, b]: [[f32; 2]; 2], t: Bx) -> Option<[[f32; 2]; 2]> {
    let level = (b[0] - a[0]).abs() >= (b[1] - a[1]).abs();
    let (k, lo, hi, over) = if level { (0, t.x0, t.x1, a[1] > t.y0 && a[1] < t.y1) } else { (1, t.y0, t.y1, a[0] > t.x0 && a[0] < t.x1) };
    if !over || lo <= a[k].min(b[k]) || hi >= a[k].max(b[k]) {
        return None;
    }
    let at = |v: f32| if level { [v, a[1]] } else { [a[0], v] };
    Some(if a[k] < b[k] { [at(lo), at(hi)] } else { [at(hi), at(lo)] })
}

impl Figure {
    /// The ends of a measuring arrow, in the view's units: one that is on a trace as high as the
    /// trace is there.
    pub fn ends_of(&self, n: &Note) -> [[f64; 2]; 2] {
        let s = n.span.unwrap_or_default();
        let end = |q: [f64; 2], on: Option<usize>| {
            let y = on.and_then(|i| self.traces.get(i)).and_then(|t| Some(self.height_of(t, t.value_on(q[0], self.log_x())?)));
            [q[0], y.filter(|y| y.is_finite()).unwrap_or(q[1])]
        };
        [end(n.a, s.on[0]), end(n.b, s.on[1])]
    }

    /// How far apart the ends of a measuring arrow are, and in what unit; nothing between levels
    /// in different units.
    pub fn span_value(&self, n: &Note) -> Option<(f64, String)> {
        let s = n.span.unwrap_or_default();
        let ends = self.ends_of(n);
        let (v, unit) = match s.axis {
            CursorAxis::X => (ends[1][0] - ends[0][0], self.x_unit.clone()),
            CursorAxis::Y => {
                let other = s.on[0].or(s.on[1]).unwrap_or(s.trace);
                let value = |at: f64, trace: usize| self.cursor_value(&Cursor { axis: CursorAxis::Y, at, trace, ..Cursor::default() });
                let [(v0, u0), (v1, u1)] = [0, 1].map(|e| value(ends[e][1], s.on[e].unwrap_or(other)));
                // (what is left of a place on the page brought back to a value is none)
                let all = value(self.view.y1, other).0 - value(self.view.y0, other).0;
                let v = if (v1 - v0).abs() < 2e-5 * all.abs() { 0.0 } else { v1 - v0 };
                (v, (u0 == u1).then_some(u0)?)
            }
        };
        v.is_finite().then_some((v.abs(), unit))
    }

    /// What a measuring arrow is called without a name of its own: Δt, ΔV.
    pub fn span_symbol(&self, axis: CursorAxis, unit: &str) -> String {
        let other = if axis == CursorAxis::X { if self.counts() { "n" } else { "x" } } else { "y" };
        // one channel against another: volts on both axes
        let mixed = if axis == CursorAxis::X { unit == self.y_unit && self.style == Style::Plot } else { unit == self.x_unit };
        format!("\u{394}{}", if mixed { other } else { readout::letter(unit, other) })
    }

    /// The words of a measuring arrow: its name and the value, and under it the frequency.
    pub fn span_text(&self, n: &Note, look: &Look) -> String {
        let Some((v, unit)) = self.span_value(n) else { return n.text.trim().to_string() };
        let s = n.span.unwrap_or_default();
        let name = match n.text.trim() {
            "" => self.span_symbol(s.axis, &unit),
            own => own.to_string(),
        };
        let mut text = format!("{name} = {}", look.number(chart::fmt_value(v, &unit, 4)));
        if s.inverse && s.axis == CursorAxis::X && unit == "s" && v > 0.0 {
            text += &format!("\n1/{name} = {}", look.number(chart::fmt_value(1.0 / v, "Hz", 4)));
        }
        text
    }

    /// Where an end of a measuring arrow dropped at canvas point `c` goes, and the trace it is on
    /// then: where a trace crosses the height of the `other` end, a peak or a trough, or the trace
    /// itself, whichever is within `reach`; else to `c`.
    pub fn snap_end(&self, f: &Frame, c: [f32; 2], other: Option<[f64; 2]>, reach: f32) -> ([f64; 2], Option<usize>) {
        let (x0, x1) = (f.x_at(c[0] - reach), f.x_at(c[0] + reach));
        let far = |q: [f32; 2]| (q[0] - c[0]).hypot(q[1] - c[1]);
        // the rank of a place, how far it is, where it is and on which trace
        let mut best: Option<(u8, f32, [f32; 2], usize)> = None;
        let mut offer = |rank: u8, q: [f32; 2], i: usize| {
            let d = far(q);
            if d <= reach && best.is_none_or(|b| (rank, d) < (b.0, b.1)) {
                best = Some((rank, d, q, i));
            }
        };
        for (i, t) in self.visible().filter(|(_, t)| !t.path && !t.has_bars()) {
            let height = |v: f64| f.py(self.height_of(t, v));
            // the ends of the stretch, and the samples in between
            let inner = t.between(x0, x1);
            let edge = |x: f64| t.value_on(x, self.log_x()).map(|v| [f.px(x), height(v)]);
            let mut pts: Vec<[f32; 2]> = edge(x0).into_iter().collect();
            pts.extend(inner.filter(|&j| t.data.x[j] > x0 && t.data.x[j] < x1).map(|j| [f.px(t.data.x[j]), height(t.data.y[j])]));
            pts.extend(edge(x1));
            pts.retain(|q| q[0].is_finite() && q[1].is_finite());
            let level = other.map(|o| f.py(o[1]));
            for (rank, y) in [(0, level), (2, Some(c[1]))] {
                let Some(y) = y else { continue };
                for w in pts.windows(2) {
                    let ([xa, ya], [xb, yb]) = (w[0], w[1]);
                    if (ya - y) * (yb - y) <= 0.0 && ya != yb {
                        offer(rank, [xa + (xb - xa) * (y - ya) / (yb - ya), y], i);
                    }
                }
            }
            for top in [true, false] {
                let pick = |a: &(usize, &[f32; 2]), b: &(usize, &[f32; 2])| if top { b.1[1].total_cmp(&a.1[1]) } else { a.1[1].total_cmp(&b.1[1]) };
                if let Some((j, q)) = pts.iter().enumerate().max_by(pick)
                    && j > 0
                    && j + 1 < pts.len()
                {
                    offer(1, *q, i);
                }
            }
            if let Some(v) = t.value_on(f.x_at(c[0]), self.log_x()) {
                offer(2, [c[0], height(v)], i);
            }
        }
        match best {
            Some((_, _, q, i)) => ([f.x_at(q[0]), f.y_at(q[1])], Some(i)),
            None => ([f.x_at(c[0]), f.y_at(c[1])], None),
        }
    }

    /// Where trace `i` comes back to the value it has at `x`, going the same way: a period later.
    /// None where it does not go far enough up and down from there.
    pub fn next_like(&self, i: usize, x: f64) -> Option<f64> {
        let t = self.traces.get(i).filter(|t| !t.path && !t.has_bars())?;
        let v = t.value_on(x, self.log_x())?;
        let (lo, hi) = t.extent(self.view.x0, self.view.x1)?;
        // (noise is not a way up or down)
        let far = 0.15 * (hi - lo);
        let d = &t.data;
        let from = d.x.partition_point(|q| *q <= x);
        let mut later = from..d.x.len().min(d.y.len());
        let up = later.clone().find(|&j| (d.y[j] - v).abs() > far).map(|j| d.y[j] > v)?;
        let on = |j: usize| if up { d.y[j] - v } else { v - d.y[j] };
        later.find(|&j| on(j) > far)?;
        later.find(|&j| on(j) < -far)?;
        let j = later.find(|&j| on(j) >= 0.0)?;
        let (y0, y1) = (on(j - 1), on(j));
        Some(if y1 > y0 { d.x[j - 1] + (d.x[j] - d.x[j - 1]) * (-y0 / (y1 - y0)).clamp(0.0, 1.0) } else { d.x[j] })
    }

    /// The traces the measuring arrows are on, for one that is taken out of the list.
    pub(super) fn spans_without(&mut self, i: usize) {
        for n in self.notes.iter_mut().filter(|n| n.span.is_some()) {
            let ends = n.span.unwrap_or_default().on;
            let Some(s) = &mut n.span else { continue };
            s.on = ends.map(|k| k.filter(|k| *k != i).map(|k| k - usize::from(k > i)));
            s.trace = if s.trace == i { 0 } else { s.trace - usize::from(s.trace > i) };
        }
    }
}
