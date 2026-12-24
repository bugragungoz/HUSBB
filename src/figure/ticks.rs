//! Marks of one's own on the axes: the value of a cursor in a tag at the axis, and the lines from
//! a dot down to the time and across to the level it marks, as a textbook draws a point of a curve.
//! And a part of the traces in a colour of its own.

use super::*;

/// A tag on an axis: where along it, what it says, and in what colour.
struct Tag {
    at: f32,
    text: String,
    colour: Rgba,
    item: Item,
}

const TAG_TEXT: f32 = 14.0;

/// "τ = 160 µs", or the value alone.
fn said(name: &str, value: String) -> String {
    if name.trim().is_empty() { value } else { format!("{} = {value}", name.trim()) }
}

/// The lines from the dots to the axes, under what is written over the plot.
pub(super) fn drops(p: &mut Painter, fig: &Figure, f: &Frame) {
    let k = p.k;
    for d in fig.dots.iter().filter(|d| d.drops) {
        let (Some((x, y, _)), Some(t)) = (fig.dot_point(d), fig.traces.get(d.trace)) else { continue };
        let at = f.at([x, y]);
        if !f.plot.expand(0.5).contains(at) {
            continue;
        }
        let pen = Pen::new((1.3 * k).max(0.8), d.color.unwrap_or_else(|| p.look.trace(t))).dashed(5.0 * k, 4.0 * k);
        let side = if fig.on_right(t) { f.plot.x1 } else { f.plot.x0 };
        p.seg(at, [at[0], f.plot.y1], pen);
        p.seg(at, [side, at[1]], pen);
    }
}

/// The traces between the ends of each highlight that colours them, over the traces.
pub(super) fn coloured_parts(p: &mut Painter, fig: &Figure, f: &Frame) {
    for n in fig.notes.iter().filter(|n| n.kind == NoteKind::Band && n.paint) {
        let col = n.color.unwrap_or(p.look.highlight);
        let (a, b) = (f.px(n.a[0].min(n.b[0])), f.px(n.a[0].max(n.b[0])));
        for (_, t) in fig.visible().filter(|(_, t)| !t.path && !t.has_bars() && t.line != LineStyle::Off) {
            let pen = t.line.pen((t.width.max(0.3) + 0.8) * p.k, col);
            for run in detail::runs(fig, t, f) {
                for part in within(&run, a, b) {
                    p.line(part, pen);
                }
            }
        }
    }
}

/// The parts of a line that lie between two places across, cut exactly there.
fn within(run: &[[f32; 2]], a: f32, b: f32) -> Vec<Vec<[f32; 2]>> {
    let mut out: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut open = false;
    for w in run.windows(2) {
        let [p, q] = [w[0], w[1]];
        let (lo, hi) = (p[0].min(q[0]), p[0].max(q[0]));
        if hi < a || lo > b {
            open = false;
            continue;
        }
        let cut = |x: f32| if q[0] == p[0] { p } else { [x, p[1] + (q[1] - p[1]) * (x - p[0]) / (q[0] - p[0])] };
        let [s, e] = [p, q].map(|c| {
            if c[0] < a {
                cut(a)
            } else if c[0] > b {
                cut(b)
            } else {
                c
            }
        });
        match out.last_mut().filter(|_| open) {
            Some(l) => l.push(e),
            None => out.push(vec![s, e]),
        }
        open = e == q;
    }
    out
}

/// The tags, over the labels of the axes, between `x_span` across.
pub(super) fn tags(p: &mut Painter, fig: &Figure, f: &Frame, x_span: [f32; 2]) {
    let look = p.look;
    let number = |v: f64, unit: &str| look.number(chart::fmt_value(v, unit, 4));
    let (mut below, mut left, mut right) = (Vec::new(), Vec::new(), Vec::new());
    for (i, c) in fig.cursors.iter().enumerate().filter(|(_, c)| c.tag) {
        let (colour, item) = (c.color.unwrap_or(look.cursor), Item::Cursor(i));
        match c.axis {
            CursorAxis::X => below.push(Tag { at: f.px(c.at), text: said(&c.name, number(c.at, &fig.x_unit)), colour, item }),
            CursorAxis::Y => {
                let (v, unit) = fig.cursor_value(c);
                let on_right = fig.traces.get(c.trace).is_some_and(|t| fig.on_right(t));
                let side = if on_right { &mut right } else { &mut left };
                side.push(Tag { at: f.py(c.at), text: said(&c.name, number(v, &unit)), colour, item });
            }
        }
    }
    for (i, d) in fig.dots.iter().enumerate().filter(|(_, d)| d.drops) {
        let (Some((x, y, v)), Some(t)) = (fig.dot_point(d), fig.traces.get(d.trace)) else { continue };
        let at = f.at([x, y]);
        if !f.plot.expand(0.5).contains(at) {
            continue;
        }
        let (colour, item) = (d.color.unwrap_or_else(|| look.trace(t)), Item::Dot(i));
        let across = fig.dot_reads(d).map_or(x, |r| r.0);
        below.push(Tag { at: at[0], text: number(across, &fig.x_unit), colour, item });
        let side = if fig.on_right(t) { &mut right } else { &mut left };
        side.push(Tag { at: at[1], text: number(v, &t.unit), colour, item });
    }
    let (k, plot) = (p.k, f.plot);
    let h = TAG_TEXT * 1.6 * k;
    let width = |t: &Tag| fonts::width(&t.text, TAG_TEXT * k, Font::Mono) + 10.0 * k;
    // under the plot, side by side where they would lie on one another
    below.retain(|t| t.at >= plot.x0 - 1.0 && t.at <= plot.x1 + 1.0);
    let sizes: Vec<f32> = below.iter().map(width).collect();
    for (t, (c, w)) in below.iter().zip(apart(&below, &sizes, 3.0 * k, x_span).into_iter().zip(&sizes)) {
        p.seg([t.at, plot.y1 - 5.0 * k], [t.at, plot.y1 + 4.0 * k], Pen::new((1.6 * k).max(0.8), t.colour));
        tag(p, t, Bx::new(c - w / 2.0, plot.y1 + 4.0 * k, c + w / 2.0, plot.y1 + 4.0 * k + h), plot);
    }
    for (side, on_right) in [(&mut left, false), (&mut right, true)] {
        side.retain(|t| t.at >= plot.y0 - 1.0 && t.at <= plot.y1 + 1.0);
        let sizes = vec![h; side.len()];
        // the flags of the channels stand at their zeros
        let flags: Vec<f32> = match fig.style {
            Style::Scope => fig.visible().map(|(_, t)| f.py(t.y_of(Style::Scope, 0.0))).collect(),
            Style::Plot => Vec::new(),
        };
        for (t, c) in side.iter().zip(apart(side, &sizes, 2.0 * k, [plot.y0, plot.y1])) {
            let w = width(t);
            let (y0, y1) = (c - h / 2.0, c + h / 2.0);
            let b = match on_right {
                true if plot.x1 + 5.0 * k + w <= x_span[1] => Bx::new(plot.x1 + 5.0 * k, y0, plot.x1 + 5.0 * k + w, y1),
                true => Bx::new(plot.x1 - 5.0 * k - w, y0, plot.x1 - 5.0 * k, y1),
                // where a flag is, or no room beside the axis: inside, along it
                false if plot.x0 - 5.0 * k - w >= x_span[0] && !flags.iter().any(|y| (y - c).abs() < h / 2.0 + 11.0 * k) => {
                    Bx::new(plot.x0 - 5.0 * k - w, y0, plot.x0 - 5.0 * k, y1)
                }
                false => Bx::new(plot.x0 + 5.0 * k, y0, plot.x0 + 5.0 * k + w, y1),
            };
            let x = if on_right { plot.x1 } else { plot.x0 };
            p.seg([x - 4.0 * k, t.at], [x + 4.0 * k, t.at], Pen::new((1.6 * k).max(0.8), t.colour));
            tag(p, t, b, plot);
        }
    }
}

fn tag(p: &mut Painter, t: &Tag, b: Bx, plot: Bx) {
    let (k, look) = (p.k, p.look);
    // a label of the axis half under it would only be a scrap
    let near = b.expand(2.0 * k);
    p.out.retain(|prim| {
        let Prim::Text(l) = prim else { return true };
        let w = fonts::width(&l.text, l.size, l.font);
        let x0 = match l.anchor {
            Anchor::Start => l.at[0],
            Anchor::Middle => l.at[0] - w / 2.0,
            Anchor::End => l.at[0] - w,
        };
        let l = Bx::new(x0, l.at[1] - l.size * 0.75, x0 + w, l.at[1]);
        let outside = l.y0 > plot.y1 || l.x1 < plot.x0 || l.x0 > plot.x1;
        !(outside && l.x0 < near.x1 && l.x1 > near.x0 && l.y0 < near.y1 && l.y1 > near.y0)
    });
    p.rect(b, Some(look.panel), Some(Pen::new(1.2 * k, t.colour)), 3.0 * k);
    p.text_mid(b.center()[0], b.center()[1], t.text.as_str(), TAG_TEXT * k, Font::Mono, look.ink, Anchor::Middle);
    // (a dot is picked by itself: its tags would spread what is marked over the whole plot)
    if matches!(t.item, Item::Cursor(_)) {
        p.hits.push(Hit { item: t.item, bx: b, seg: None });
    }
}

/// The middles of tags of these sizes along an axis, each as near its place as the others let it
/// be, within `span`.
fn apart(tags: &[Tag], sizes: &[f32], gap: f32, span: [f32; 2]) -> Vec<f32> {
    let mut order: Vec<usize> = (0..tags.len()).collect();
    order.sort_by(|a, b| tags[*a].at.total_cmp(&tags[*b].at));
    let mut at: Vec<f32> = tags.iter().zip(sizes).map(|(t, s)| t.at.min(span[1] - s / 2.0).max(span[0] + s / 2.0)).collect();
    // half of what two of them overlap to each side, a few times over
    for _ in 0..40 {
        for w in order.windows(2) {
            let (a, b) = (w[0], w[1]);
            let over = (sizes[a] + sizes[b]) / 2.0 + gap - (at[b] - at[a]);
            if over > 0.0 {
                at[a] = (at[a] - over / 2.0).max(span[0] + sizes[a] / 2.0);
                at[b] = (at[b] + over / 2.0).min(span[1] - sizes[b] / 2.0);
            }
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn figure() -> Figure {
        let x: Vec<f64> = (0..=1000).map(|i| f64::from(i) * 1e-6).collect();
        let y = x.iter().map(|t| 3.0 * (1.0 - (-t / 160e-6).exp())).collect();
        let mut fig = Figure { style: Style::Plot, x_unit: "s".into(), y_unit: "V".into(), ..Figure::default() };
        fig.traces.push(Trace { name: "V_out".into(), unit: "V".into(), role: Role::Ch1, data: Arc::new(Samples { x, y }), ..Trace::default() });
        fig.fit();
        fig
    }

    fn texts(s: &Scene) -> Vec<(String, [f32; 2])> {
        s.prims.iter().filter_map(|p| if let Prim::Text(t) = p { Some((t.text.clone(), t.at)) } else { None }).collect()
    }

    #[test]
    fn a_dot_has_its_time_and_its_level_at_the_axes() {
        let mut fig = figure();
        fig.dots.push(Dot { x: 160e-6, drops: true, ..Dot::default() });
        fig.cursors.push(Cursor { at: 700e-6, tag: true, name: "t_s".into(), ..Cursor::default() });
        let s = render(&fig, &Look::light());
        let plot = s.frame.plot;
        let all = texts(&s);
        let at = |t: &str| all.iter().find(|(s, _)| s.starts_with(t)).unwrap_or_else(|| panic!("{t} in {all:?}")).1;
        assert!(at("160")[1] > plot.y1 && at("t_s = 700")[1] > plot.y1);
        // the read-out has it by the same name
        assert!(fig.readout_lines(&Look::light())[0].starts_with("t_s = 700"), "{:?}", fig.readout_lines(&Look::light()));
        // 63.2 % of 3 V, beside the axis
        let v = at("1.896");
        assert!(v[0] < plot.x0 && (v[1] - s.frame.py(1.896)).abs() < 10.0 * s.frame.k);
        // without them nothing is there
        fig.dots[0].drops = false;
        fig.cursors[0].tag = false;
        assert!(!texts(&render(&fig, &Look::light())).iter().any(|(t, _)| t.starts_with("t_s") || t.starts_with("1.896")));
    }

    #[test]
    fn a_part_of_a_trace_is_cut_exactly() {
        let run = [[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [30.0, 10.0]];
        assert_eq!(within(&run, 5.0, 15.0), vec![vec![[5.0, 5.0], [10.0, 10.0], [15.0, 5.0]]]);
        assert_eq!(within(&run, -5.0, 50.0), vec![run.to_vec()]);
        assert!(within(&run, 40.0, 50.0).is_empty());
        let mut fig = figure();
        let red = Rgba::rgb(0xff0000);
        fig.notes.push(Note { kind: NoteKind::Band, a: [200e-6, 0.0], b: [400e-6, 0.0], color: Some(red), paint: true, bare: true, ..Note::default() });
        let s = render(&fig, &Look::light());
        let part = s.prims.iter().find_map(|p| if let Prim::Line { pts, pen } = p { (pen.color == red).then_some(pts) } else { None }).unwrap();
        assert!((s.frame.x_at(part[0][0]) - 200e-6).abs() < 1e-8 && (s.frame.x_at(part.last().unwrap()[0]) - 400e-6).abs() < 1e-8);
    }

    #[test]
    fn tags_do_not_lie_on_one_another() {
        let tag = |at| Tag { at, text: String::new(), colour: Rgba::rgb(0), item: Item::Title };
        let at = apart(&[tag(100.0), tag(104.0), tag(5.0)], &[40.0; 3], 3.0, [0.0, 500.0]);
        assert!(at[1] - at[0] >= 42.9 && at[2] >= 20.0 && at[0] - at[2] >= 42.9, "{at:?}");
    }
}
