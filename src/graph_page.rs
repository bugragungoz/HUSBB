//! Graphs on paper: the charts of the Graphs and Bode views drawn for export with the display
//! list, the fonts and the number rules of the figures, so that their PNG, SVG and PDF files look
//! like a figure's and stay sharp.

use crate::chart::{self, Axis, Chart, Rgb, Series, Style, Table};
use crate::figure::{Anchor, Bx, Look, Marker, Painter, Pen, Prim, Rgba};
use crate::fonts::{self, Font};

/// Sizes of the text, in units of a page about 700 across for a graph.
const TITLE: f32 = 15.0;
const AXIS: f32 = 11.5;
const TEXT: f32 = 11.0;
const TICK: f32 = 10.5;
/// From one line of a table to the next, and between two of its columns (half of it in a narrow
/// graph).
const ROW: f32 = 15.5;
const COLUMN: f32 = 20.0;
/// Left and right of the titles and the plots, and under a graph's time axis.
const SIDE: f32 = 18.0;
const UNDER: f32 = 46.0;

/// An axis with about `target` ticks, labelled as the look sets its numbers.
struct Scale {
    major: Vec<(f64, String)>,
    minor: Vec<f64>,
    title: String,
}

impl Scale {
    fn new(a: &Axis, target: f32, look: &Look) -> Scale {
        // the unit goes in the title, where there is one
        let mut t = chart::axis_ticks(a, target as f64, !a.label.is_empty());
        Scale { title: chart::axis_title(&a.label, &t.unit), minor: std::mem::take(&mut t.minor), major: t.labels(look).collect() }
    }

    fn widest(&self) -> f32 {
        self.major.iter().map(|(_, s)| fonts::width(s, TICK, Font::Mono)).fold(0.0, f32::max)
    }
}

/// The width to lay `charts` out at for a page `aspect` times as high as wide, bands and all:
/// one at which the labels of the axes print at `points` when the page prints `print_cm` wide,
/// for a graph across; half as wide again for two; and wider where the plots would have less
/// than half of the height.
pub fn width(charts: &[Chart], cols: usize, aspect: f32, print_cm: f32, points: f32) -> f32 {
    let around: f32 = charts.chunks(cols.max(1)).map(room).sum();
    (around * 2.0 / (aspect - BANDS).max(0.1)).clamp(least_width(cols, print_cm, points), 1600.0)
}

/// How large, in points, the labels of the axes print on a page laid out at a width of `w`.
pub fn points(w: f32, print_cm: f32) -> f32 {
    TICK * print_cm / 2.54 * 72.0 / w
}

/// The width at which the labels print at `points`; for graphs side by side, two thirds of that.
fn least_width(cols: usize, print_cm: f32, points: f32) -> f32 {
    let across = (TICK * print_cm / 2.54 * 72.0 / points.max(1.0)).clamp(560.0, 1000.0);
    if cols > 1 { across * 1.5 } else { across }
}

/// How high a page of `charts` is, in parts of its width, for its labels to print at `points` and
/// each plot to have a good shape: for a page as high as it needs to be.
pub fn fitting(charts: &[Chart], cols: usize, print_cm: f32, points: f32) -> f32 {
    let cols = cols.max(1);
    let w = least_width(cols, print_cm, points);
    // the plots of several rows are lower, so that the page stays one of a report
    let shape = if charts.len() > cols { 0.32 } else { 0.42 };
    // (and as high as all that is around them, as [`width`] has it)
    let h: f32 = charts.chunks(cols).map(room).map(|around| around + (w / cols as f32 * shape).max(around)).sum();
    (h / w + BANDS).clamp(0.4, 1.6)
}

/// What the title band and the signature take of a page's height, in parts of its width.
const BANDS: f32 = 0.064;

/// The room the graphs of a row need above and below their plots.
fn room(row: &[Chart]) -> f32 {
    most(row, above) + most(row, below)
}

fn most(row: &[Chart], f: fn(&Chart) -> f32) -> f32 {
    row.iter().map(f).fold(0.0, f32::max)
}

/// Charts in `cols` columns on a page `w` x `h`, over the ranges their axes have. The plots of a
/// row are as high as those of the others, and those of a column start on one line.
pub fn page(charts: &[Chart], cols: usize, w: f32, h: f32, look: &Look) -> Vec<Prim> {
    let mut p = Painter::new(look, 1.0);
    p.rect(Bx::new(0.0, 0.0, w, h), Some(look.page), None, 0.0);
    let cols = cols.clamp(1, charts.len().max(1));
    let cw = w / cols as f32;
    let rows: Vec<&[Chart]> = charts.chunks(cols).collect();
    let plot_h = ((h - rows.iter().map(|r| room(r)).sum::<f32>()) / rows.len().max(1) as f32).max(20.0);
    let axes: Vec<Scale> = charts.iter().map(|c| Scale::new(&c.y, (plot_h / 34.0).clamp(2.0, 10.0), look)).collect();
    let mut y = 0.0;
    for (r, row) in rows.iter().enumerate() {
        let top = y + most(row, above);
        for (k, c) in row.iter().enumerate() {
            let left = SIDE + 1.4 * AXIS + 8.0 + axes.iter().skip(k).step_by(cols).map(Scale::widest).fold(0.0, f32::max) + 8.0;
            let x = k as f32 * cw;
            let plot = Bx::new(x + left, top, x + (cw - SIDE).max(left + 20.0), top + plot_h);
            graph(&mut p, c, [x, y], x + cw, plot, &axes[r * cols + k]);
        }
        y = top + plot_h + most(row, below);
    }
    p.out
}

/// The room a graph's titles and its legend take above its plot.
fn above(c: &Chart) -> f32 {
    match (c.title.is_empty(), c.subtitle.is_empty()) {
        (true, true) if c.legend => 34.0,
        (true, true) => 14.0,
        (false, false) => 56.0,
        _ => 40.0,
    }
}

/// The room its axis and its table take below.
fn below(c: &Chart) -> f32 {
    UNDER + c.table.as_ref().map_or(0.0, |t| 18.0 + ROW * lines(t) as f32)
}

/// Lines of a table: what it is about, its column titles and its rows.
fn lines(t: &Table) -> usize {
    usize::from(!t.header.is_empty()) + if t.cols.is_empty() { 0 } else { 1 + t.rows.len() }
}

/// A trace's colour on this page. The palette of the graphs is made for dark ones.
fn colour(look: &Look, c: Rgb) -> Rgba {
    let c = if look.dark { c } else { c.on_light() };
    Rgba(c.0, c.1, c.2, 255)
}

/// One graph: its titles from `at` on, its plot in `r`, its axes, legend and table. `right` is
/// where the next graph starts.
fn graph(p: &mut Painter, c: &Chart, at: [f32; 2], right: f32, r: Bx, yt: &Scale) {
    let look = p.look;
    let mut y = at[1] + 26.0;
    let mut titles = 0.0;
    if !c.title.is_empty() {
        titles = p.text([at[0] + SIDE, y], c.title.as_str(), TITLE, Font::Bold, look.ink, Anchor::Start).x1;
        y += 17.0;
    }
    if !c.subtitle.is_empty() {
        titles = p.text([at[0] + SIDE, y], look.number(c.subtitle.clone()), TEXT, Font::Regular, look.muted, Anchor::Start).x1;
    }
    let sx = |v: f64| r.x0 + c.x.frac(v) as f32 * r.w();
    // far outside is far enough: a line there keeps its slope
    let sy = |v: f64| r.y1 - c.y.frac(v).clamp(-50.0, 50.0) as f32 * r.h();
    let xt = Scale::new(&c.x, (r.w() / 80.0).clamp(2.0, 12.0), look);
    if look.plot != look.page {
        p.rect(r, Some(look.plot), None, 0.0);
    }
    if c.grid {
        let (major, minor) = (Pen::new(0.8, look.grid), Pen::new(0.5, look.grid.alpha(0.6)));
        let across = xt.minor.iter().map(|x| (*x, minor)).chain(xt.major.iter().map(|(x, _)| (*x, major)));
        across.for_each(|(x, pen)| p.seg([sx(x), r.y0], [sx(x), r.y1], pen));
        let up = yt.minor.iter().map(|y| (*y, minor)).chain(yt.major.iter().map(|(y, _)| (*y, major)));
        up.for_each(|(y, pen)| p.seg([r.x0, sy(y)], [r.x1, sy(y)], pen));
        if !c.y.log && c.y.min < 0.0 && c.y.max > 0.0 {
            p.seg([r.x0, sy(0.0)], [r.x1, sy(0.0)], Pen::new(0.8, look.axis));
        }
    }

    p.out.push(Prim::Clip(Some(r)));
    if let Some((a, b)) = c.band {
        p.rect(Bx::new(sx(a), r.y0, sx(b), r.y1), Some(look.ink.alpha(0.07)), None, 0.0);
    }
    for s in &c.series {
        series(p, s, c, r, &sx, &sy);
    }
    marks(p, c, r, &sx, &sy);
    p.out.push(Prim::Clip(None));
    p.rect(r, None, Some(Pen::new(1.0, look.axis)), 0.0);
    if !c.has_data() {
        let [x, y] = r.center();
        p.text_mid(x, y, c.empty.as_str(), 13.0, Font::Regular, look.muted, Anchor::Middle);
    }

    // the axes: one label at each end moves in where it would leave the graph
    for (v, s) in &yt.major {
        p.text_mid(r.x0 - 8.0, sy(*v), s.as_str(), TICK, Font::Mono, look.muted, Anchor::End);
    }
    let mut last = f32::NEG_INFINITY;
    for (v, s) in &xt.major {
        let w = fonts::width(s, TICK, Font::Mono);
        let x = (sx(*v) - w / 2.0).clamp(at[0] + 4.0, (right - 4.0 - w).max(at[0] + 4.0));
        if x > last + 6.0 {
            last = x + w;
            p.text([x, r.y1 + 16.0], s.as_str(), TICK, Font::Mono, look.muted, Anchor::Start);
        }
    }
    p.text([(r.x0 + r.x1) / 2.0, r.y1 + 36.0], xt.title, AXIS, Font::Medium, look.ink, Anchor::Middle);
    p.text([at[0] + SIDE + AXIS, (r.y0 + r.y1) / 2.0], yt.title.as_str(), AXIS, Font::Medium, look.ink, Anchor::Middle);
    if let Some(t) = p.last_text() {
        t.vertical = true;
    }
    if c.legend {
        legend(p, c, r, titles);
    }
    if let Some(t) = &c.table {
        table(p, t, [r.x0, r.y1 + UNDER + 8.0], right - SIDE);
    }
}

fn series(p: &mut Painter, s: &Series, c: &Chart, r: Bx, sx: &dyn Fn(f64) -> f32, sy: &dyn Fn(f64) -> f32) {
    let col = colour(p.look, s.color);
    let pen = Pen::new(1.4, col);
    let pen = if s.dashed { pen.dashed(6.0, 4.0) } else { pen };
    match s.style {
        Style::Bars => {
            let half = s.bin_width() * 0.45;
            let base = sy(if c.y.log { c.y.min } else { 0f64.clamp(c.y.min.min(c.y.max), c.y.min.max(c.y.max)) });
            for i in s.span(c.x.min, c.x.max) {
                let (x, y) = (s.xs[i], s.ys[i]);
                if y.is_finite() && y != 0.0 {
                    p.rect(Bx::new(sx(x - half), base, sx(x + half), sy(y)), Some(col.alpha(0.5)), Some(Pen::new(0.6, col)), 0.0);
                }
            }
        }
        Style::Points => {
            let at = s.span(c.x.min, c.x.max).take(40_000).map(|i| (s.xs[i], s.ys[i])).filter(|(x, y)| x.is_finite() && y.is_finite());
            p.out.push(Prim::Marks { at: at.map(|(x, y)| [sx(x), sy(y)]).collect(), shape: Marker::Circle, r: 1.6, fill: Some(col), stroke: None });
        }
        Style::Line | Style::Step => {
            // as fine as the page is printed: about 600 dots per inch
            let points = chart::decimate(s, &c.x, (r.w() * 4.0).max(1.0) as usize);
            for run in points.split(|(x, y)| !(x.is_finite() && y.is_finite())) {
                let mut pts: Vec<[f32; 2]> = Vec::with_capacity(run.len());
                for &(x, y) in run {
                    let q = [sx(x), sy(y)];
                    if s.style == Style::Step
                        && let Some(last) = pts.last().copied()
                    {
                        pts.push([q[0], last[1]]);
                    }
                    pts.push(q);
                }
                p.line(pts, pen);
            }
        }
    }
}

/// The lines, arrows and notes over the traces.
fn marks(p: &mut Painter, c: &Chart, r: Bx, sx: &dyn Fn(f64) -> f32, sy: &dyn Fn(f64) -> f32) {
    let look = p.look;
    let within = |x: f64| (0.0..=1.0).contains(&c.x.frac(x));
    let wide = |s: &str| if s.is_empty() { 0.0 } else { fonts::width(s, TICK, Font::Medium) + 12.0 };
    let tag = |p: &mut Painter, x: f32, y: f32, text: String, col: Rgba| {
        // on paper in an outline: print reads best in black on white
        let (fill, line) = if look.dark { (col, None) } else { (look.panel, Some(Pen::new(1.0, col))) };
        p.rect(Bx::new(x, y, x + wide(&text), y + 16.0), Some(fill), line, 2.0);
        p.text_mid(x + 6.0, y + 8.0, text, TICK, Font::Medium, look.ink_on(fill), Anchor::Start);
    };
    let set = |s: &str| look.number(s.to_string());
    let shown: Vec<_> = c.vlines.iter().filter(|v| within(v.x)).map(|v| (sx(v.x), set(&v.label), colour(look, v.color), v.dashed)).collect();
    for (x, _, col, dashed) in &shown {
        let pen = Pen::new(1.2, *col);
        p.seg([*x, r.y0], [*x, r.y1], if *dashed { pen.dashed(5.0, 4.0) } else { pen });
    }
    let places: Vec<(f64, f64)> = shown.iter().map(|(x, s, ..)| (*x as f64, wide(s) as f64)).collect();
    let spots = chart::line_labels(&places, (r.x0 as f64, r.x1 as f64), 2.0);
    for ((_, text, col, _), (x, row)) in shown.into_iter().zip(spots) {
        if !text.is_empty() {
            tag(p, x as f32, r.y0 + 2.0 + 18.0 * row as f32, text, col);
        }
    }
    for a in c.spans.iter().filter(|a| within(a.x)) {
        let (x, col) = (sx(a.x), colour(look, a.color));
        let (y0, y1) = (sy(a.from).min(sy(a.to)), sy(a.from).max(sy(a.to)));
        p.seg([x, y0], [x, y1], Pen::new(2.0, col));
        if y1 - y0 > 16.0 {
            for (y, d) in [(y0, 8.0), (y1, -8.0)] {
                p.out.push(Prim::Poly { pts: vec![[x, y], [x - 3.6, y + d], [x + 3.6, y + d]], fill: col });
            }
        }
        let (text, y) = (set(&a.label), ((y0 + y1) / 2.0 - 8.0).clamp(r.y0 + 2.0, (r.y1 - 18.0).max(r.y0 + 2.0)));
        // beside the arrow, where no trace is
        let sides = [x + 8.0, x - 8.0 - wide(&text)];
        let value = |px: f32| c.x.value(((px - r.x0) / r.w()) as f64);
        let level = |py: f32| c.y.value(((r.y1 - py) / r.h()) as f64);
        let fits = |l: f32| l >= r.x0 && l + wide(&text) <= r.x1;
        let free = |l: f32| fits(l) && c.hits((value(l - 3.0), value(l + wide(&text) + 3.0)), (level(y + 19.0), level(y - 3.0))) == 0;
        let side = sides.into_iter().find(|l| free(*l)).or(sides.into_iter().find(|l| fits(*l))).unwrap_or(sides[0]);
        tag(p, side, y, text, col);
    }
    for n in &c.notes {
        let (x, y) = (sx(n.x), sy(n.y));
        let w = fonts::width(&n.text, TEXT, Font::Regular) + 12.0;
        // up and to the right of its point, or the other way at an edge
        let bx = if x + 10.0 + w <= r.x1 { x + 10.0 } else { x - 10.0 - w };
        let by = if y - 28.0 >= r.y0 { y - 28.0 } else { y + 10.0 };
        p.seg([x, y], [if bx > x { bx } else { bx + w }, if by < y { by + 18.0 } else { by }], Pen::new(0.8, look.muted));
        p.out.push(Prim::Ellipse { c: [x, y], r: [3.0; 2], fill: Some(look.ink), stroke: None });
        p.rect(Bx::new(bx, by, bx + w, by + 18.0), Some(look.panel), Some(Pen::new(0.8, look.panel_line)), 2.0);
        p.text_mid(bx + 6.0, by + 9.0, n.text.as_str(), TEXT, Font::Regular, look.ink, Anchor::Start);
    }
}

/// The names of the traces in a line over the plot at its right end, where they hide nothing; in
/// a box in its corner where the titles, which end at `titles`, leave no room for that.
fn legend(p: &mut Painter, c: &Chart, r: Bx, titles: f32) {
    let look = p.look;
    let named: Vec<&Series> = c.series.iter().filter(|s| !s.name.is_empty()).collect();
    if named.is_empty() {
        return;
    }
    let entry = |p: &mut Painter, s: &Series, x: f32, y: f32| {
        let col = colour(look, s.color);
        if s.style == Style::Bars && !s.dashed {
            p.rect(Bx::new(x, y - 4.0, x + 18.0, y + 4.0), Some(col.alpha(0.6)), None, 0.0);
        } else {
            let pen = Pen::new(2.0, col);
            p.seg([x, y], [x + 18.0, y], if s.dashed { pen.dashed(4.0, 3.0) } else { pen });
        }
        p.text_mid(x + 24.0, y, s.name.as_str(), TEXT, Font::Regular, look.ink, Anchor::Start);
    };
    let widths: Vec<f32> = named.iter().map(|s| 24.0 + fonts::width(&s.name, TEXT, Font::Regular)).collect();
    let line = widths.iter().sum::<f32>() + 18.0 * (named.len() - 1) as f32;
    if r.x1 - line > titles.max(r.x0) + 18.0 {
        let mut x = r.x1 - line;
        for (s, w) in named.into_iter().zip(widths) {
            entry(p, s, x, r.y0 - 17.0);
            x += w + 18.0;
        }
        return;
    }
    let w = widths.into_iter().fold(0.0, f32::max) + 16.0;
    p.rect(
        Bx::new(r.x1 - w - 8.0, r.y0 + 8.0, r.x1 - 8.0, r.y0 + 16.0 + 16.0 * named.len() as f32),
        Some(look.panel.alpha(0.94)),
        Some(Pen::new(0.8, look.panel_line)),
        2.0,
    );
    for (k, s) in named.into_iter().enumerate() {
        entry(p, s, r.x1 - w, r.y0 + 20.0 + 16.0 * k as f32);
    }
}

/// The statistics from `at` on, no further than `right`: names on the left, numbers in columns
/// that end on one line.
fn table(p: &mut Painter, t: &Table, at: [f32; 2], right: f32) {
    let look = p.look;
    let set = |s: &str| look.number(s.to_string());
    let [x0, mut y] = at;
    if !t.header.is_empty() {
        p.text_mid(x0, y + ROW / 2.0, set(&t.header), TICK, Font::Regular, look.muted, Anchor::Start);
        y += ROW;
    }
    if t.cols.is_empty() {
        return;
    }
    // names keep to their column; "--" stands for no value
    let cell = |k: usize, s: &str| {
        if k == 0 {
            s.to_string()
        } else if s == "--" {
            "\u{2013}".to_string()
        } else {
            set(s)
        }
    };
    let width = |k: usize, size: f32| -> f32 {
        let head = fonts::width(&t.cols[k], size, Font::Medium);
        t.rows.iter().filter_map(|(_, row)| row.get(k)).map(|s| fonts::width(&cell(k, s), size, if k == 0 { Font::Regular } else { Font::Mono })).fold(head, f32::max)
    };
    // closer together, then smaller, where the columns would not fit
    let all: f32 = (0..t.cols.len()).map(|k| width(k, TICK)).sum();
    let (gaps, room) = ((t.cols.len() - 1).max(1) as f32, right - x0 - 10.0);
    let gap = ((room - all) / gaps).clamp(COLUMN * 0.5, COLUMN);
    let size = TICK * ((room - gaps * gap) / all.max(1.0)).clamp(0.6, 1.0);
    let mut ends = Vec::with_capacity(t.cols.len());
    let mut x = x0 + 10.0;
    for k in 0..t.cols.len() {
        x += width(k, size);
        ends.push(x);
        x += gap;
    }
    for (k, name) in t.cols.iter().enumerate().skip(1) {
        p.text_mid(ends[k], y + ROW / 2.0, name.as_str(), size, Font::Medium, look.muted, Anchor::End);
    }
    y += ROW;
    p.seg([x0, y], [ends[ends.len() - 1], y], Pen::new(0.6, look.axis));
    for (color, row) in &t.rows {
        p.rect(Bx::new(x0, y + 3.0, x0 + 3.0, y + ROW - 3.0), Some(colour(look, *color)), None, 0.0);
        for (k, s) in row.iter().enumerate().take(t.cols.len()) {
            let (x, font, anchor) = if k == 0 { (x0 + 10.0, Font::Regular, Anchor::Start) } else { (ends[k], Font::Mono, Anchor::End) };
            p.text_mid(x, y + ROW / 2.0, cell(k, s), size, font, look.ink, anchor);
        }
        y += ROW;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::{Note, Span, VLine};
    use crate::figure::{Bands, svg};

    fn line(name: &str, unit: &str, xs: &[f64], ys: &[f64]) -> Series {
        Series::new(name, unit, Rgb(0xff, 0xd8, 0x4a), xs.to_vec(), ys.to_vec())
    }

    fn chart(y: (f64, f64), unit: &str) -> Chart {
        let mut c = Chart { title: "Test".into(), legend: true, grid: true, x: Axis::new("Time", "s"), y: Axis::new("Level", unit), ..Default::default() };
        c.series.push(line("CH1", unit, &[0.0, 1e-3, 2e-3], &[y.0, y.1, (y.0 + y.1) / 2.0]));
        c.x.set((0.0, 2e-3));
        c.y.set(y);
        c
    }

    fn texts(prims: &[Prim]) -> Vec<&crate::figure::Text> {
        prims.iter().filter_map(|p| if let Prim::Text(t) = p { Some(t) } else { None }).collect()
    }

    /// The frames of the plots on a page.
    fn plots(prims: &[Prim]) -> Vec<Bx> {
        let frame = |p: &Prim| if let Prim::Rect { r, fill: None, stroke: Some(_), .. } = p { Some(*r) } else { None };
        prims.iter().filter_map(frame).collect()
    }

    #[test]
    fn plots_line_up() {
        let mut low = chart((-1e5, 1e5), "%");
        low.table = Some(Table { header: "Peak".into(), ..Default::default() });
        low.subtitle = "CH2".into();
        let charts = [chart((0.0, 1.0), "V"), low, chart((0.0, 1.0), "V")];
        let look = Look::light();
        // one above the other: one left edge, though the labels of one are far wider
        let r = plots(&page(&charts, 1, 800.0, 900.0, &look));
        assert_eq!(r.len(), 3);
        assert!(r.iter().all(|b| b.x0 == r[0].x0 && b.x1 == 800.0 - SIDE && (b.h() - r[0].h()).abs() < 0.01), "{r:?}");
        // side by side: the plots of a row on one level
        let r = plots(&page(&charts, 2, 1200.0, 900.0, &look));
        assert!(r[0].y0 == r[1].y0 && r[0].y1 == r[1].y1 && r[0].x0 == r[2].x0 && r[1].x0 > r[0].x1 && r[2].y0 > r[0].y1, "{r:?}");
        assert!(plots(&page(&[], 1, 800.0, 450.0, &look)).is_empty());
    }

    #[test]
    fn plots_have_their_part_of_the_page() {
        let mut c = chart((0.0, 1.0), "V");
        c.subtitle = "1.25MSa/s".into();
        c.table = Some(Table {
            header: "h".into(),
            cols: vec![String::new(), "Mean".into()],
            rows: vec![(Rgb(0, 0, 0), vec!["CH1".into(), "1V".into()]); 2],
            ..Default::default()
        });
        for (n, cols, aspect) in [(1, 1, 0.5625), (2, 1, 0.5625), (2, 2, 0.5625), (4, 2, 0.75), (2, 1, 0.7)] {
            let charts = vec![c.clone(); n];
            let w = width(&charts, cols, aspect, 16.0, 7.0);
            assert!((680.0..=1600.0).contains(&w));
            let h = w * (aspect - BANDS);
            let plots: f32 = plots(&page(&charts, cols, w, h, &Look::light())).iter().step_by(cols).map(Bx::h).sum();
            assert!(plots > 0.45 * h, "{n} graphs in {cols}: {plots} of {h}");
        }
        // a graph alone has the labels of a report's figure: 10.5 units print at 7 pt, or at 6
        let one = [c];
        for points in [7.0, 6.0] {
            let w = width(&one, 1, 0.75, 16.0, points);
            assert!((TICK / w * 16.0 / 2.54 * 72.0 - points).abs() < 1e-3, "{w}");
        }
        // a column of a paper is too narrow for that
        assert_eq!(width(&one, 1, 0.75, 8.5, 7.0), 560.0);
        // on a page as high as they need, the labels of several graphs print at that size too
        for (n, cols, points) in [(1, 1, 7.0), (2, 1, 7.0), (2, 2, 7.0 / 1.5), (4, 2, 7.0 / 1.5)] {
            let charts = vec![one[0].clone(); n];
            let aspect = fitting(&charts, cols, 16.0, 7.0);
            let w = width(&charts, cols, aspect, 16.0, 7.0);
            assert!((TICK / w * 16.0 / 2.54 * 72.0 - points).abs() < 1e-3 && aspect < 1.5, "{n} in {cols}: {w}, {aspect}");
        }
    }

    #[test]
    fn a_page_as_files() {
        let mut c = chart((-0.1, 1.1), "V");
        c.series.push(line("CH2", "V", &[0.0, 1e-3, 2e-3], &[1.0, f64::NAN, 0.25]).dashed(true));
        c.vlines.push(VLine { x: 1e-3, label: "-3 dB at 7.12kHz".into(), color: Rgb(138, 184, 232), dashed: true });
        c.notes.push(Note { x: 1.9e-3, y: 1.0, text: "peak <1>".into() });
        c.table = Some(Table { cols: vec![String::new(), "Min".into()], rows: vec![(Rgb(1, 2, 3), vec!["CH1".into(), "-40.0mV".into()])], ..Default::default() });
        let look = Look::light();
        let prims = page(std::slice::from_ref(&c), 1, 800.0, 400.0, &look);
        let all = texts(&prims);
        let has = |s: &str| all.iter().any(|t| t.text == s);
        // the unit once, in the title; signs and gaps as in a figure
        assert!(has("Time (ms)") && has("Level (V)") && has("0.4") && !has("0.4V"), "{:?}", all.iter().map(|t| &t.text).collect::<Vec<_>>());
        assert!(has("\u{2212}3 dB at 7.12\u{202f}kHz") || has("\u{2212}3\u{202f}dB at 7.12\u{202f}kHz"));
        assert!(has("\u{2212}40.0\u{202f}mV") && has("peak <1>"));
        // nothing leaves the page
        for t in &all {
            let w = fonts::width(&t.text, t.size, t.font);
            let (x0, x1) = match t.anchor {
                Anchor::Start => (t.at[0], t.at[0] + w),
                Anchor::Middle => (t.at[0] - w / 2.0, t.at[0] + w / 2.0),
                Anchor::End => (t.at[0] - w, t.at[0]),
            };
            assert!(t.vertical || x0 >= 0.0 && x1 <= 800.0, "{} from {x0} to {x1}", t.text);
            assert!((0.0..=400.0).contains(&t.at[1]));
        }
        let scene = Bands::new(&look, 800.0, 0.5, "DSO2D15", true, true).around(prims, 800.0, 400.0);
        let s = svg(&scene);
        assert!(s.contains("peak &lt;1&gt;") && s.contains("stroke-dasharray"));
        let (px, w, h) = crate::figure::png(&scene, 1.5).unwrap();
        assert_eq!((w, h, px.len()), (1200, 677, 1200 * 677 * 4));
        // no pixel of it shows what is behind, where the bands meet the page neither
        assert!(px.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        let px = crate::figure::png_sized(&scene, 1111, 627).unwrap();
        assert!(px.len() == 1111 * 627 * 4 && px.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert!(crate::pdf::write(&scene, "Test", 16.0).starts_with(b"%PDF"));
    }

    #[test]
    fn the_legend_hides_nothing_where_it_has_room() {
        let look = Look::light();
        let place = |title: &str, name: &str| {
            let mut c = chart((0.0, 1.0), "V");
            (c.title, c.series[0].name) = (title.into(), name.into());
            let prims = page(&[c], 1, 800.0, 400.0, &look);
            let y = texts(&prims).iter().find(|t| t.text == name).unwrap().at[1];
            y < plots(&prims)[0].y0
        };
        assert!(place("Waveform", "CH1") && place("", "CH1"));
        assert!(!place(&"A long title ".repeat(8), "The output of the circuit"));
    }

    #[test]
    fn a_label_keeps_off_the_trace() {
        // a phase that falls steeply where an arrow from -180° reaches it: right of the arrow it
        // runs past the arrow's middle
        let mut c = chart((-180.0, 0.0), "°");
        c.series[0] = line("Phase", "°", &[0.0, 0.9e-3, 1.1e-3, 2e-3], &[0.0, -60.0, -150.0, -180.0]);
        c.spans.push(Span { x: 1e-3, from: -180.0, to: -105.0, label: "PM 75°".into(), color: Rgb(200, 100, 0) });
        let left_of = |c: &Chart| {
            let prims = page(std::slice::from_ref(c), 1, 800.0, 400.0, &Look::light());
            let r = plots(&prims)[0];
            texts(&prims).iter().find(|t| t.text == "PM 75°").unwrap().at[0] < r.center()[0]
        };
        assert!(left_of(&c));
        // one that rises leaves the right side free
        c.series[0].ys.reverse();
        assert!(!left_of(&c));
    }

    #[test]
    fn a_table_for_a_file() {
        let row = |cells: [&str; 4]| (Rgb(0, 0, 0), cells.map(String::from).to_vec());
        let t = Table {
            header: "Visible range".into(),
            hint: "(place markers)".into(),
            cols: ["", "At A", "Min", "Max"].map(String::from).to_vec(),
            rows: vec![row(["CH1", "--", "0V", "--"]), row(["CH2", "--", "1V", "2V"])],
        };
        let f = t.clone().for_file();
        assert_eq!((f.hint.as_str(), f.cols.join("|")), ("", "|Min|Max".to_string()));
        assert_eq!(f.rows[0].1, ["CH1", "0V", "--"]);
        // no rows yet: the columns stay
        assert_eq!(Table { rows: Vec::new(), ..t }.for_file().cols.len(), 4);
    }
}
