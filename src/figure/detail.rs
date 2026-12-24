//! A detail of a figure's plot drawn larger in a window of its own over the plot: the part it
//! shows has a frame, and two lines lead from there to the window.

use super::*;

/// The window of a detail.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Detail {
    /// Its left, top, right and bottom edge as fractions of the plot, from the plot's top left.
    pub at: [f64; 4],
    /// Has numbers at its grid lines.
    pub numbers: bool,
    /// Lines lead to it from the part it shows.
    pub lines: bool,
}

impl Default for Detail {
    fn default() -> Self {
        Detail { at: [0.57, 0.04, 0.98, 0.48], numbers: true, lines: true }
    }
}

/// The least width and height of a window, as fractions of the plot.
const LEAST: f64 = 0.08;

impl Detail {
    pub fn on(&self, plot: Bx) -> Bx {
        let [x0, y0, x1, y1] = self.at.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) as f32 } else { 0.0 });
        Bx::new(plot.x0 + x0 * plot.w(), plot.y0 + y0 * plot.h(), plot.x0 + x1 * plot.w(), plot.y0 + y1 * plot.h())
    }

    /// Moves it by `d` canvas pixels, as far as the plot goes.
    pub fn shift(&mut self, d: [f32; 2], plot: Bx) {
        for (k, by) in [f64::from(d[0] / plot.w()), f64::from(d[1] / plot.h())].into_iter().enumerate() {
            let (lo, hi) = (self.at[k], self.at[k + 2]);
            let by = by.clamp(-lo, (1.0 - hi).max(-lo));
            (self.at[k], self.at[k + 2]) = (lo + by, hi + by);
        }
    }

    /// Puts the edges that meet in corner `i` (top left, bottom right, bottom left, top right) to
    /// canvas point `c`.
    pub fn set_corner(&mut self, i: usize, c: [f32; 2], plot: Bx) {
        let [x, y] = [f64::from((c[0] - plot.x0) / plot.w()), f64::from((c[1] - plot.y0) / plot.h())];
        let [x0, y0, x1, y1] = self.at;
        if matches!(i, 0 | 2) {
            self.at[0] = x.clamp(0.0, (x1 - LEAST).max(0.0))
        } else {
            self.at[2] = x.clamp((x0 + LEAST).min(1.0), 1.0)
        }
        if matches!(i, 0 | 3) { self.at[1] = y.clamp(0.0, (y1 - LEAST).max(0.0)) } else { self.at[3] = y.clamp((y0 + LEAST).min(1.0), 1.0) }
    }

    /// Its corners on the page, in the order of [`Detail::set_corner`].
    pub fn corners(&self, plot: Bx) -> [[f32; 2]; 4] {
        let b = self.on(plot);
        [[b.x0, b.y0], [b.x1, b.y1], [b.x0, b.y1], [b.x1, b.y0]]
    }
}

/// The part of the plot a detail shows.
fn source(n: &Note, f: &Frame) -> Bx {
    let (a, b) = (f.at(n.a), f.at(n.b));
    Bx::new(a[0], a[1], b[0], b[1])
}

/// Where note `i`, a detail, can be picked: the part it shows, then its window.
pub(super) fn hits(p: &mut Painter, f: &Frame, i: usize, n: &Note) {
    p.hits.push(Hit { item: Item::Note(i), bx: source(n, f).expand(4.0 * p.k), seg: None });
    if let Some(d) = &n.detail {
        p.hits.push(Hit { item: Item::Detail(i), bx: d.on(f.plot), seg: None });
    }
}

/// The two lines that hold both boxes between them, from the one to the other: those edges of the
/// hull of all their corners that go from box to box.
fn leads(a: Bx, b: Bx) -> Vec<[[f32; 2]; 2]> {
    if overlap(a, b) > 0.0 {
        return Vec::new();
    }
    let corners = |r: Bx, of: usize| [[r.x0, r.y0], [r.x1, r.y0], [r.x1, r.y1], [r.x0, r.y1]].map(|q| (q, of));
    let mut pts: Vec<([f32; 2], usize)> = corners(a, 0).into_iter().chain(corners(b, 1)).collect();
    pts.sort_by(|p, q| p.0[0].total_cmp(&q.0[0]).then(p.0[1].total_cmp(&q.0[1])));
    let half = |pts: &mut dyn Iterator<Item = ([f32; 2], usize)>| {
        let mut h: Vec<([f32; 2], usize)> = Vec::new();
        for q in pts {
            while let [.., o, m] = h[..]
                && (m.0[0] - o.0[0]) * (q.0[1] - o.0[1]) - (m.0[1] - o.0[1]) * (q.0[0] - o.0[0]) < -1e-2
            {
                h.pop();
            }
            h.push(q);
        }
        h
    };
    let halves = [half(&mut pts.iter().copied()), half(&mut pts.iter().rev().copied())];
    halves.iter().flat_map(|h| h.windows(2)).filter(|w| w[0].1 != w[1].1).map(|w| [w[0].0, w[1].0]).collect()
}

/// The line of a trace on the plot of `f`, in pieces: it breaks where there is no value (a gap, or
/// at or below zero on a log axis).
pub(super) fn runs(fig: &Figure, t: &Trace, f: &Frame) -> Vec<Vec<[f32; 2]>> {
    let columns = (f.plot.w() as usize).max(16);
    let mut runs: Vec<Vec<[f32; 2]>> = vec![Vec::new()];
    for (x, v) in trace_points(t, f.view.x0, f.view.x1, columns, f.x_log) {
        match (place(fig, t, f, x, v), runs.last_mut()) {
            (Some(q), Some(r)) => r.push(q),
            (None, Some(r)) if !r.is_empty() => runs.push(Vec::new()),
            _ => {}
        }
    }
    runs
}

/// Where value `v` of trace `t` at `x` is on the page.
pub(super) fn place(fig: &Figure, t: &Trace, f: &Frame, x: f64, v: f64) -> Option<[f32; 2]> {
    let right = fig.on_right(t);
    let y = t.y_of(fig.style, v);
    (y.is_finite() && !(f.x_log && x <= 0.0 || if right { f.r_log } else { f.y_log } && y <= 0.0)).then(|| [f.px(x), if right { f.py_r(y) } else { f.py(y) }])
}

/// Draws note `i`, a detail, in its colour.
pub(super) fn draw(p: &mut Painter, fig: &Figure, f: &Frame, i: usize, n: &Note, col: Rgba, pen: Pen) {
    let (k, look) = (p.k, p.look);
    let thin = Pen::new((1.0 * k).max(0.6), col.alpha(0.75));
    let from = source(n, f);
    if ![from.x0, from.y0, from.x1, from.y1].iter().all(|v| v.is_finite()) {
        return;
    }
    let whole = n.detail.map(|d| (d, d.on(f.plot)));
    if let Some((_, to)) = whole.filter(|(d, _)| d.lines) {
        for [a, b] in leads(from, to) {
            p.seg(a, b, thin);
        }
    }
    p.rect(from, n.fill.then(|| col.alpha(0.12)), Some(Pen { width: 0.75 * pen.width, ..pen }), 0.0);
    let Some((d, to)) = whole else {
        hits(p, f, i, n);
        return;
    };
    p.rect(to, Some(look.plot), None, 0.0);
    window(p, fig, f, n, &d, to);
    // (its own clipping took the place of the plot's)
    p.out.push(Prim::Clip(None));
    p.out.push(Prim::Clip(Some(f.plot)));
    p.rect(to, None, Some(Pen { dash: None, ..pen }), 0.0);
    hits(p, f, i, n);
}

/// The numbers of an axis, each with where it begins, between `from` and `to`: all of them where
/// they fit `gap` apart, else every second one, every third...
fn side_by_side(ticks: Vec<(f32, String)>, size: f32, [from, to]: [f32; 2], gap: f32) -> Vec<(f32, String)> {
    let placed: Vec<(f32, f32, String)> =
        ticks.into_iter().map(|(x, s)| (x, fonts::width(&s, size, Font::Mono), s)).map(|(x, w, s)| ((x - w / 2.0).min(to - w).max(from), w, s)).collect();
    for step in 1..placed.len().max(1) {
        for first in 0..step {
            let some: Vec<&(f32, f32, String)> = placed.iter().skip(first).step_by(step).collect();
            if some.len() > 1 && some.windows(2).all(|w| w[1].0 >= w[0].0 + w[0].1 + gap) {
                return some.into_iter().map(|(x, _, s)| (*x, s.clone())).collect();
            }
        }
    }
    placed.into_iter().take(1).map(|(x, _, s)| (x, s)).collect()
}

/// What is in the window `to`: its title, the numbers and the plot.
fn window(p: &mut Painter, fig: &Figure, f: &Frame, n: &Note, d: &Detail, to: Bx) {
    let (k, look) = (p.k, p.look);
    let view = View {
        x0: n.a[0].min(n.b[0]),
        x1: n.a[0].max(n.b[0]),
        y0: n.a[1].min(n.b[1]),
        y1: n.a[1].max(n.b[1]),
        r0: f.r_at(f.py(n.a[1].min(n.b[1]))),
        r1: f.r_at(f.py(n.a[1].max(n.b[1]))),
    };
    let mut r = to;
    let title = n.text.trim();
    if !title.is_empty() {
        let size = n.size * f.note_k;
        for line in title.lines() {
            p.text_mid(to.center()[0], r.y0 + 0.75 * size, line, size, Font::Medium, look.ink, Anchor::Middle);
            r.y0 += 1.4 * size;
        }
    }
    if !(view.x1 > view.x0 && view.y1 > view.y0) {
        return;
    }
    // (the axes' ranges are those of what it shows)
    let mut own = fig.clone();
    own.view = view;
    let size = 0.86 * TICK_PX * k;
    let framed = |plot: Bx, view: View| Frame { plot, view, ..*f };
    let y_ticks = |plot: Bx, view: View| {
        let v = framed(plot, view).view;
        let axes = y_axes(&own, &v, grid_lines(plot.h(), 0.8 * k).min(5.0));
        if own.has_left() { axes.0 } else { axes.1 }
    };
    // the levels of the scope style are those of each trace
    let levels = fig.style == Style::Plot;
    if d.numbers {
        r.y1 -= 1.9 * size;
        if levels {
            let widest = y_ticks(r, view).labels(look).map(|(_, s)| fonts::width(&s, size, Font::Mono)).fold(0.0, f32::max);
            r.x0 += widest + 10.0 * k;
            r.x1 -= 6.0 * k;
        }
        r.y0 += if title.is_empty() { 6.0 * k } else { 0.0 };
    }
    if r.x1 - r.x0 < 12.0 * k || r.y1 - r.y0 < 12.0 * k {
        return;
    }
    let inner = framed(r, view);
    // what is round on the page stays round in the window
    let inner = if fig.has_equal_scales() { framed(r, inner.even(view, None)) } else { inner };
    let line = Pen::new((1.0 * k).max(0.6), look.grid);
    let line = if fig.grid == Grid::Dotted { line.dashed(1.5 * k, 3.5 * k) } else { line };
    let shows = fig.grid != Grid::Off;
    let xt: Vec<(f32, String)> =
        x_ticks(&own, &inner, k, false).labels(look).map(|(x, s)| (inner.px(x), s)).filter(|(px, _)| (r.x0 - 0.5..=r.x1 + 0.5).contains(px)).collect();
    if shows {
        for (px, _) in &xt {
            p.seg([*px, r.y0], [*px, r.y1], line);
        }
    }
    if d.numbers {
        for (x0, s) in side_by_side(xt, size, [to.x0 + 5.0 * k, to.x1 - 5.0 * k], 8.0 * k) {
            p.text_mid(x0, r.y1 + size, s, size, Font::Mono, look.muted, Anchor::Start);
        }
    }
    if levels {
        let up = |y: f64| if own.has_left() { inner.py(y) } else { inner.py_r(y) };
        let yt: Vec<(f32, String)> = y_ticks(r, inner.view).labels(look).map(|(y, s)| (up(y), s)).filter(|(py, _)| (r.y0 - 0.5..=r.y1 + 0.5).contains(py)).collect();
        // (in a low window every second number, or every third...)
        let apart = yt.windows(2).map(|w| (w[1].0 - w[0].0).abs()).fold(f32::INFINITY, f32::min).max(1.0);
        let every = (1.35 * size / apart).ceil().max(1.0) as usize;
        for (i, (py, s)) in yt.into_iter().enumerate() {
            if shows {
                p.seg([r.x0, py], [r.x1, py], line);
            }
            if d.numbers && i % every == 0 {
                p.text_mid(r.x0 - 5.0 * k, py, s, size, Font::Mono, look.muted, Anchor::End);
            }
        }
    }
    p.out.push(Prim::Clip(None));
    p.out.push(Prim::Clip(Some(r)));
    traces(p, &own, &inner);
    p.out.push(Prim::Clip(None));
    p.out.push(Prim::Clip(Some(f.plot)));
    if d.numbers {
        p.rect(r, None, Some(Pen::new((1.0 * k).max(0.6), look.axis)), 0.0);
    }
}

/// The traces, the cursors' lines and the dots in the frame `f`.
fn traces(p: &mut Painter, fig: &Figure, f: &Frame) {
    let (k, look) = (p.k, p.look);
    let bars = Bars::of(fig).filter(|b| b.are_apart(f));
    for b in bars.iter().flat_map(|b| b.on(fig, f)) {
        let t = &fig.traces[b.trace];
        b.draw(&mut p.out, t.shade, look.trace(t), look, k);
    }
    let mut lines = Vec::new();
    let mut marks = Vec::new();
    for (nth, (_, t)) in fig.visible().enumerate() {
        if bars.is_some() && t.has_bars() {
            continue;
        }
        let c = look.trace(t);
        let runs = runs(fig, t, f);
        marks.extend(trace_marks(t, nth, c, look, f, &runs, |x, v| place(fig, t, f, x, v)));
        if t.area && !t.path || t.has_bars() {
            let base = ground(fig, t, f);
            p.out.extend(runs.iter().filter(|r| r.len() > 1).map(|r| area_under(r, base, t.shade, c, k)));
        }
        if t.line != LineStyle::Off && !t.has_bars() {
            let pen = t.line.pen(t.width.max(0.3) * k, c);
            lines.extend(runs.into_iter().filter(|r| r.len() > 1).map(|pts| Prim::Line { pts, pen }));
        }
    }
    p.out.append(&mut lines);
    p.out.append(&mut marks);
    for c in &fig.cursors {
        let pen = Pen::new((1.3 * k).max(0.8), c.color.unwrap_or(look.cursor)).dashed(7.0 * k, 4.0 * k);
        let (r, [x, y]) = (f.plot, [f.px(c.at), f.py(c.at)]);
        match c.axis {
            CursorAxis::X if (r.x0..=r.x1).contains(&x) => p.seg([x, r.y0], [x, r.y1], pen),
            CursorAxis::Y if (r.y0..=r.y1).contains(&y) => p.seg([r.x0, y], [r.x1, y], pen),
            _ => {}
        }
    }
    for d in &fig.dots {
        let (Some((x, _, v)), Some(t)) = (fig.dot_point(d), fig.traces.get(d.trace)) else { continue };
        if let Some(c) = place(fig, t, f, x, v).filter(|q| f.plot.contains(*q)) {
            let edge = Pen::new(1.5 * k, look.plot);
            p.out.push(Prim::Ellipse { c, r: [5.0 * k; 2], fill: Some(d.color.unwrap_or_else(|| look.trace(t))), stroke: Some(edge) });
        }
    }
}

impl Figure {
    /// A window for note `i`, on the plot of `f` where it hides the least: not the part it shows,
    /// nor one of the boxes at `hits`.
    pub fn place_detail(&self, i: usize, f: &Frame, hits: &[Hit]) -> Detail {
        let Some(n) = self.notes.get(i) else { return Detail::default() };
        let from = source(n, f).expand(10.0 * f.k);
        let there = Occupancy::new(self, f);
        let (mx, my) = (f64::from(CORNER_GAP * f.k / f.plot.w()), f64::from(CORNER_GAP * f.k / f.plot.h()));
        let mut best: Option<(f32, Detail)> = None;
        for (w, h, less) in [(0.44, 0.54, 0.0), (0.38, 0.48, 0.03), (0.31, 0.42, 0.08)] {
            for (y, x) in [my, 0.5 - h / 2.0, 1.0 - my - h].into_iter().flat_map(|y| [1.0 - mx - w, mx, 0.5 - w / 2.0].map(|x| (y, x))) {
                let d = Detail { at: [x, y, x + w, y + h], ..Detail::default() };
                let b = d.on(f.plot);
                let others = hits.iter().filter(|h| matches!(h.item, Item::Table | Item::Legend | Item::Readout | Item::Detail(_)));
                let covered = overlap(b, from) / (from.w() * from.h()).max(1.0) + others.map(|h| overlap(b, h.bx) / (b.w() * b.h()).max(1.0)).sum::<f32>();
                let cost = there.hidden(b, f.plot) + 2.0 * covered + less;
                if best.is_none_or(|(c, _)| cost < c - 1e-4) {
                    best = Some((cost, d));
                }
            }
        }
        best.map_or_else(Detail::default, |b| b.1)
    }

    /// Makes detail `i` as high as the traces are over what it shows, with a little room.
    pub fn fit_detail(&mut self, i: usize) {
        let Some(n) = self.notes.get(i) else { return };
        let (x0, x1) = (n.a[0].min(n.b[0]), n.a[0].max(n.b[0]));
        let heights = self.visible().filter(|(_, t)| !t.path).filter_map(|(_, t)| t.extent(x0, x1).map(|(lo, hi)| [self.height_of(t, lo), self.height_of(t, hi)]));
        let (lo, hi) = heights.flatten().filter(|y| y.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| (lo.min(y), hi.max(y)));
        if hi > lo {
            let (lo, hi) = axis_zoom(lo, hi, axis_value(0.5, lo, hi, self.log_y()), 1.16, self.log_y());
            let n = &mut self.notes[i];
            (n.a[1], n.b[1]) = (hi, lo);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_lines_lead_from_box_to_box() {
        let a = Bx::new(0.0, 0.0, 10.0, 10.0);
        // up and to the right: from the corners that hold both between them
        let l = leads(a, Bx::new(50.0, -60.0, 90.0, -20.0));
        assert_eq!(l.len(), 2);
        for [p, q] in [[[0.0, 0.0], [50.0, -60.0]], [[10.0, 10.0], [90.0, -20.0]]] {
            assert!(l.contains(&[p, q]) || l.contains(&[q, p]), "{l:?}");
        }
        // side by side with their tops in line: along the tops, and not through either
        let l = leads(a, Bx::new(50.0, 0.0, 90.0, 40.0));
        assert!(l.len() == 2 && (l.contains(&[[10.0, 0.0], [50.0, 0.0]]) || l.contains(&[[50.0, 0.0], [10.0, 0.0]])), "{l:?}");
        assert!(leads(a, Bx::new(5.0, 5.0, 20.0, 20.0)).is_empty());
    }

    #[test]
    fn numbers_keep_even_steps() {
        let ticks = |n: usize, d: f32| (0..n).map(|i| (i as f32 * d, format!("{}00", i + 1))).collect::<Vec<_>>();
        let w = fonts::width("100", 10.0, Font::Mono);
        let shown = |d: f32| side_by_side(ticks(5, d), 10.0, [-100.0, 1000.0], 2.0).into_iter().map(|t| t.1).collect::<Vec<_>>();
        assert_eq!(shown(w + 3.0).len(), 5);
        assert_eq!(shown(0.6 * w + 2.0), ["100", "300", "500"]);
        assert_eq!(shown(0.01).len(), 1);
    }
}
