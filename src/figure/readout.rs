//! The cursor read-out of a figure: names and values in columns, in a box in a corner of the plot
//! or beside it, or as a flat strip under it.

use super::*;

/// The text of the read-out and the margin of its box, at k = 1.
const SIZE: f32 = 14.0;
const PAD: f32 = 9.0;
/// From line to line; on the scope each line has a box of its own, with a gap to the next.
const ROW: f32 = 21.0;
const HANTEK_ROW: f32 = 25.0;
const HANTEK_GAP: f32 = 4.0;
/// Between two columns, as a multiple of the text size.
const BETWEEN: f32 = 1.7;

/// A name and its value.
type Cell = [String; 2];

/// A line of the read-out: its texts, each with how far to the right it begins, and how wide the
/// line is, at a text size of 1.
#[derive(Clone, Default)]
pub(super) struct Line {
    parts: Vec<(f32, String)>,
    width: f32,
}

impl From<String> for Line {
    fn from(text: String) -> Line {
        Line { width: wide(&text), parts: vec![(0.0, text)] }
    }
}

impl Line {
    /// From `x` on, with `y` through its middle.
    fn draw(&self, p: &mut Painter, x: f32, y: f32) {
        let (size, ink) = (SIZE * p.k, p.look.ink);
        for (at, text) in &self.parts {
            p.text_mid(x + at * size, y, text.clone(), size, Font::Mono, ink, Anchor::Start);
        }
    }
}

fn wide(text: &str) -> f32 {
    fonts::width(text, 1.0, Font::Mono)
}

fn widest(lines: &[Line]) -> f32 {
    lines.iter().map(|l| l.width).fold(0.0, f32::max)
}

/// Rows of names and values in columns: the names of one begin at the same place and its values
/// end at the same place. The first column is of equations, lined up at their equals signs.
fn columns(rows: &[Vec<Cell>]) -> Vec<Line> {
    let mut lines = vec![Line::default(); rows.len()];
    let mut x = 0.0;
    for k in 0..rows.iter().map(Vec::len).max().unwrap_or(0) {
        let most = |of: usize| rows.iter().filter_map(|r| r.get(k)).map(|c| wide(&c[of])).fold(0.0, f32::max);
        let (names, values) = (most(0), most(1));
        // a trace that is at none of the cursors
        if names + values <= 0.0 {
            continue;
        }
        x += if x > 0.0 { BETWEEN } else { 0.0 };
        let end = x + names + values + if values > 0.0 { wide(" ") } else { 0.0 };
        for (line, row) in lines.iter_mut().zip(rows) {
            let Some([name, value]) = row.get(k) else { continue };
            let equation = k == 0 && values > 0.0;
            let (n, v) = if equation { (x + names - wide(name), x + names + wide(" ")) } else { (x, end - wide(value)) };
            for (at, text) in [(n, name), (v, value)] {
                if !text.is_empty() {
                    line.width = at + wide(text);
                    line.parts.push((at, text.clone()));
                }
            }
        }
        x = end;
    }
    lines
}

/// What a row says, cell by cell.
fn said(row: &[Cell]) -> Vec<String> {
    row.iter().map(|c| c.join(" ").trim().to_string()).filter(|c| !c.is_empty()).collect()
}

/// The letter for a quantity in `unit`; for one that has none, `other`.
pub(super) fn letter<'a>(unit: &str, other: &'a str) -> &'a str {
    match unit {
        "s" => "t",
        "Hz" => "f",
        "V" => "V",
        "A" => "I",
        "W" => "P",
        "\u{b0}" | "deg" => "\u{3c6}",
        _ => other,
    }
}

impl Figure {
    /// What the read-out calls trace `i`: by its name, but a curve of a formula without the values
    /// after a comma, which the legend has, and one that was fitted "Fit" - of several, each with
    /// the trace it was fitted to.
    fn read_as(&self, i: usize) -> String {
        // named here: the fit itself, or the phase that goes with it
        let named_here = |t: &Trace| {
            let calc = t.calc.as_deref();
            let gain = calc.and_then(|c| c.of).and_then(|k| self.traces.get(k)).and_then(|g| g.calc.as_deref());
            let [own, of_gain] = [calc, gain].map(|c| c.and_then(|c| c.fit.as_ref()));
            own.is_some_and(|f| t.name == f.title()) || of_gain.is_some_and(|f| t.name == format!("{}, phase", f.kind()))
        };
        let t = &self.traces[i];
        if !t.is_calculated() {
            return t.name.clone();
        }
        if !named_here(t) {
            return t.name.split(", ").next().unwrap_or_default().to_string();
        }
        let more = self.visible().any(|(k, o)| k != i && o.unit == t.unit && named_here(o));
        match self.lies_over(i).map(|k| self.traces[k].name.trim()).filter(|n| more && !n.is_empty()) {
            Some(name) => format!("{name} fit"),
            None => "Fit".into(),
        }
    }

    /// The cursor read-out in blocks, for the time cursors and for the levels: each cursor's
    /// position (and the traces' values at time cursors), then the difference of each pair (A-B,
    /// C-D...). In the symbols of a textbook; on the scope's own screen as the scope has them.
    fn readout_blocks(&self, look: &Look) -> [Vec<Vec<Vec<Cell>>>; 2] {
        let fmt = |v: f64, unit: &str| look.number(chart::fmt_value(v, unit, 4));
        // (a line of the scope is in one piece)
        let equation = |name: String, value: String| if look.hantek { [format!("{name} = {value}"), String::new()] } else { [format!("{name} ="), value] };
        // one channel against another: volts on both axes
        let levels = self.cursors.iter().filter(|c| c.axis == CursorAxis::Y).map(|c| self.cursor_value(c).1);
        let mixed = levels.into_iter().any(|unit| unit == self.x_unit);
        // on the scope's screen each trace has a scale of its own
        let scales: Vec<_> = self.visible().filter(|(_, t)| !t.is_calculated()).map(|(_, t)| (&t.unit, t.per_div.to_bits(), t.offset.to_bits())).collect();
        let many_scales = self.style == Style::Scope && scales.windows(2).any(|w| w[0] != w[1]);
        [CursorAxis::X, CursorAxis::Y].map(|axis| {
            let list: Vec<(usize, &Cursor)> = self.cursors.iter().enumerate().filter(|(_, c)| c.axis == axis).collect();
            let (on_scope, other) = match axis {
                CursorAxis::X if self.counts() => ("n", "n"),
                CursorAxis::X => ("X", "x"),
                CursorAxis::Y => ("Y", "y"),
            };
            let symbol = |unit: &str| if mixed { other } else { letter(unit, other) };
            let at = |i: usize, value: f64, unit: &str| {
                let name = self.cursor_name(i);
                // (one named at the axis has that name here too)
                let own = self.cursors.get(i).filter(|c| c.tag && !look.hantek).map_or("", |c| c.name.trim());
                if !own.is_empty() {
                    return equation(own.to_string(), fmt(value, unit));
                }
                equation(if look.hantek { format!("{name}{on_scope}") } else { format!("{}_{name}", symbol(unit)) }, fmt(value, unit))
            };
            let place = |&(i, c): &(usize, &Cursor)| -> Vec<Cell> {
                match axis {
                    CursorAxis::X => {
                        let value = |(k, t): (usize, &Trace)| t.value_on(c.at, self.log_x()).map_or_else(Cell::default, |v| [self.read_as(k), fmt(v, &t.unit)]);
                        std::iter::once(at(i, c.at, &self.x_unit)).chain(self.visible().map(value)).collect()
                    }
                    CursorAxis::Y => {
                        let (v, unit) = self.cursor_value(c);
                        let mut cell = at(i, v, &unit);
                        if let Some(t) = self.traces.get(c.trace).filter(|t| many_scales && !look.hantek && !t.name.is_empty()) {
                            cell[1] += &format!(" ({})", t.name);
                        }
                        vec![cell]
                    }
                }
            };
            let mut between: Vec<Vec<Cell>> = Vec::new();
            for pair in list.chunks(2) {
                let [(i, c), (j, d)] = pair else { continue };
                let ((v1, unit), (v2, unit2)) = match axis {
                    CursorAxis::X => ((c.at, self.x_unit.clone()), (d.at, self.x_unit.clone())),
                    CursorAxis::Y => (self.cursor_value(c), self.cursor_value(d)),
                };
                // (nothing lies between a voltage and a current)
                if unit != unit2 {
                    continue;
                }
                let (n1, n2, delta) = (self.cursor_name(*i), self.cursor_name(*j), v2 - v1);
                let pair = if list.len() > 3 { format!("_{n1}{n2}") } else { String::new() };
                let name = if look.hantek { format!("{n2}{on_scope}-{n1}{on_scope}") } else { format!("\u{394}{}{pair}", symbol(&unit)) };
                between.push(vec![equation(name, fmt(delta, &unit))]);
                if axis == CursorAxis::X && delta != 0.0 && unit == "s" {
                    let name = if look.hantek { "1/|dX|".to_string() } else { format!("1/\u{394}t{pair}") };
                    between.push(vec![equation(name, fmt(1.0 / delta.abs(), "Hz"))]);
                }
                // how many decades apart, for a slope
                if axis == CursorAxis::X && self.log_x() && v1 > 0.0 && v2 > 0.0 {
                    let [a, b] = [n1, n2].map(|n| if look.hantek { format!("{n}{on_scope}") } else { format!("{}_{n}", symbol(&unit)) });
                    between.push(vec![equation(format!("{b}/{a}"), fmt(v2 / v1, ""))]);
                }
            }
            [list.iter().map(place).collect(), between].into_iter().filter(|b: &Vec<_>| !b.is_empty()).collect()
        })
    }

    /// The cursor read-out line by line: the time cursors with what lies between them, then the
    /// levels.
    pub fn readout_lines(&self, look: &Look) -> Vec<String> {
        self.readout_blocks(look).concat().concat().iter().map(|r| said(r).join("   ")).collect()
    }

    /// The lines for a box: closed up, and in columns. Where that is `too_wide` a value has a line
    /// of its own.
    pub(super) fn readout_boxes(&self, look: &Look, too_wide: impl Fn(&[Line]) -> bool) -> [Vec<Line>; 2] {
        let rows = self.readout_blocks(look).concat().concat();
        let closed_up: Vec<Line> = rows.iter().map(|r| said(r).join("   ").into()).collect();
        let lined_up = columns(&rows);
        if too_wide(&closed_up) {
            let own = |r: &Vec<Cell>| said(r).into_iter().enumerate().map(|(k, c)| if k == 0 { c.into() } else { format!("  {c}").into() }).collect::<Vec<Line>>();
            let each: Vec<Line> = rows.iter().flat_map(own).collect();
            return [each.clone(), each];
        }
        // (columns that take next to no more room than none)
        if !too_wide(&lined_up) || widest(&lined_up) < 1.08 * widest(&closed_up) { [closed_up, lined_up] } else { [closed_up.clone(), closed_up] }
    }
}

/// Where the cursor read-out is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ReadoutAt {
    /// In a corner of the plot.
    Corner,
    Beside,
    /// Under the plot, as a [`Strip`].
    Below,
}

/// The size of the read-out as a box; `titled` beside the plot, under a "Cursors" head.
pub(super) fn readout_size(lines: &[Line], k: f32, hantek: bool, titled: bool) -> [f32; 2] {
    if lines.is_empty() {
        return [0.0; 2];
    }
    let (size, pad) = (SIZE * k, PAD * k);
    let text_w = widest(lines) * size;
    let n = lines.len() as f32;
    if hantek {
        return [text_w + 2.0 * pad, HANTEK_ROW * k * n + HANTEK_GAP * k * (n - 1.0)];
    }
    let row = ROW * k;
    let body = row * n + 2.0 * pad - (row - size);
    if titled { [text_w + 29.0 * k, HEAD_H * k + body - pad * 0.4] } else { [text_w + 2.0 * pad, body] }
}

pub(super) fn readout(p: &mut Painter, b: Bx, lines: &[Line], titled: bool) {
    let (k, look) = (p.k, p.look);
    let pad = PAD * k;
    p.hits.push(Hit { item: Item::Readout, bx: b, seg: None });
    if look.hantek {
        return hantek_lines(p, [b.x0, b.y0], b.w(), lines);
    }
    p.rect(b, Some(look.panel), Some(Pen::new(1.0 * k, look.panel_line)), look.radius * k);
    let (x, top) = if titled {
        // as the table's head
        p.text_mid(b.x0 + 17.0 * k, b.y0 + 6.0 * k + 27.0 * k / 2.0, "Cursors", 12.5 * k, Font::Medium, look.muted, Anchor::Start);
        p.seg([b.x0 + 8.0 * k, b.y0 + HEAD_H * k], [b.x1 - 8.0 * k, b.y0 + HEAD_H * k], Pen::new(1.0 * k, look.panel_line));
        (b.x0 + 17.0 * k, b.y0 + HEAD_H * k + pad * 0.6)
    } else {
        (b.x0 + pad, b.y0 + pad)
    };
    for (i, l) in lines.iter().enumerate() {
        l.draw(p, x, top + (SIZE / 2.0 + ROW * i as f32) * k);
    }
}

/// As on the scope: each line in a box of its own, `w` wide.
fn hantek_lines(p: &mut Painter, at: [f32; 2], w: f32, lines: &[Line]) {
    let (k, look) = (p.k, p.look);
    for (i, l) in lines.iter().enumerate() {
        let y = at[1] + (HANTEK_ROW + HANTEK_GAP) * k * i as f32;
        let r = Bx::new(at[0], y, at[0] + w, y + HANTEK_ROW * k);
        p.rect(r, Some(look.panel), None, 5.0 * k);
        l.draw(p, r.x0 + PAD * k, r.center()[1]);
    }
}

/// The read-out as flat as it gets, to go under the plot: its blocks side by side (where the
/// cursors are, what lies between them), on one row or more.
pub(super) struct Strip {
    rows: Vec<Vec<Vec<Line>>>,
    /// The width of each column of blocks, at k = 1 like all sizes here.
    cols: Vec<f32>,
    /// The height of each row.
    heights: Vec<f32>,
    pub size: [f32; 2],
}

/// Between two columns of blocks, with a line down the middle, and between two rows of them.
const COLUMN_GAP: f32 = 30.0;
const ROW_GAP: f32 = 9.0;
/// Beside the texts in the strip's box.
const SIDE: f32 = 14.0;

impl Strip {
    /// The ways to lay the read-out of `fig` out, the flattest first: all of it on one row, the
    /// time cursors' over the levels', and what lies between the time cursors under them.
    pub fn ways(fig: &Figure, look: &Look) -> Vec<Strip> {
        let [times, levels] = fig.readout_blocks(look);
        // the equations of a block on one line; on the scope each has a box of its own
        let on_one_line = |rows: Vec<Vec<Cell>>| if look.hantek { rows.into_iter().map(|r| vec![r]).collect() } else { vec![vec![rows.concat()]] };
        let level_line = || on_one_line(levels.concat());
        let all: Vec<Vec<Vec<Vec<Vec<Cell>>>>> = match (times.is_empty(), levels.is_empty()) {
            (true, true) => Vec::new(),
            (true, false) => vec![vec![level_line()], vec![levels.clone()]],
            (false, none) => {
                let mut under = times.clone();
                let mut stacked: Vec<_> = vec![vec![under.remove(0)]];
                stacked.extend((!under.is_empty()).then(|| on_one_line(under.concat())));
                let own = |mut rows: Vec<Vec<Vec<Vec<Cell>>>>| {
                    rows.extend((!none).then(level_line));
                    rows
                };
                let one_row = (!none).then(|| vec![[times.clone(), levels.clone()].concat()]);
                one_row.into_iter().chain([own(vec![times.clone()]), own(stacked)]).collect()
            }
        };
        all.into_iter().map(|rows| Strip::new(rows, look.hantek)).collect()
    }

    fn new(rows: Vec<Vec<Vec<Vec<Cell>>>>, hantek: bool) -> Strip {
        let rows: Vec<Vec<Vec<Line>>> = rows.iter().map(|r| r.iter().map(|b| columns(b)).collect()).collect();
        let wide = |b: &Vec<Line>| widest(b) * SIZE + if hantek { 2.0 * PAD } else { 0.0 };
        let n = rows.iter().map(Vec::len).max().unwrap_or(0);
        let cols: Vec<f32> = (0..n).map(|c| rows.iter().filter_map(|r| r.get(c)).map(wide).fold(0.0, f32::max)).collect();
        let high = |r: &Vec<Vec<Line>>| {
            let lines = r.iter().map(Vec::len).max().unwrap_or(0) as f32;
            if hantek { (HANTEK_ROW + HANTEK_GAP) * lines - HANTEK_GAP } else { ROW * lines - (ROW - SIZE) }
        };
        let heights: Vec<f32> = rows.iter().map(high).collect();
        let (gaps, row_gaps) = (n.saturating_sub(1) as f32, rows.len().saturating_sub(1) as f32);
        let (w, h) = (cols.iter().sum::<f32>(), heights.iter().sum::<f32>());
        let size = if hantek { [w + HANTEK_GAP * gaps, h + HANTEK_GAP * row_gaps] } else { [w + COLUMN_GAP * gaps + 2.0 * SIDE, h + ROW_GAP * row_gaps + 2.0 * PAD] };
        Strip { rows, cols, heights, size }
    }

    /// Draws it with its top left corner at `at`, at the painter's scale.
    pub fn draw(&self, p: &mut Painter, at: [f32; 2]) {
        let (k, look) = (p.k, p.look);
        let b = Bx::new(at[0], at[1], at[0] + self.size[0] * k, at[1] + self.size[1] * k);
        p.hits.push(Hit { item: Item::Readout, bx: b, seg: None });
        let line = Pen::new(1.0 * k, look.panel_line);
        let (gap, row_gap, [mut y, left]) = if look.hantek {
            (HANTEK_GAP, HANTEK_GAP, [b.y0, b.x0])
        } else {
            p.rect(b, Some(look.panel), Some(line), look.radius * k);
            (COLUMN_GAP, ROW_GAP, [b.y0 + PAD * k, b.x0 + SIDE * k])
        };
        for (row, high) in self.rows.iter().zip(&self.heights) {
            let mut x = left;
            for (c, (block, w)) in row.iter().zip(&self.cols).enumerate() {
                if look.hantek {
                    hantek_lines(p, [x, y], w * k, block);
                } else {
                    if c > 0 {
                        let at = x - COLUMN_GAP * k / 2.0;
                        p.seg([at, y - 1.0 * k], [at, y + (high + 1.0) * k], line);
                    }
                    for (i, l) in block.iter().enumerate() {
                        l.draw(p, x, y + (SIZE / 2.0 + ROW * i as f32) * k);
                    }
                }
                x += (w + gap) * k;
            }
            y += (high + row_gap) * k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(name: &str, value: &str) -> Cell {
        [name.into(), value.into()]
    }

    #[test]
    fn names_and_values_stand_in_columns() {
        let rows = [
            vec![cell("t_A =", "0 s"), cell("CH1", "80.00 mV"), cell("", ""), cell("V_out", "1 V")],
            vec![cell("t_B =", "500.0 \u{b5}s"), cell("CH1", "2.120 V"), cell("R1", "5 V"), cell("V_out", "12 V")],
            vec![cell("1/\u{394}t =", "2.000 kHz")],
        ];
        let lines = columns(&rows);
        let begins = |line: usize, text: &str| lines[line].parts.iter().find(|p| p.1 == text).unwrap().0;
        let ends = |line: usize, text: &str| begins(line, text) + wide(text);
        let same = |a: f32, b: f32| assert!((a - b).abs() < 1e-4, "{a} and {b}");
        // the equations at their equals signs
        same(ends(0, "t_A ="), ends(1, "t_B ="));
        same(ends(1, "t_B ="), ends(2, "1/\u{394}t ="));
        same(begins(0, "0 s"), begins(1, "500.0 \u{b5}s"));
        same(begins(1, "500.0 \u{b5}s"), begins(2, "2.000 kHz"));
        // the values of a trace under each other; one that ends before a cursor leaves its place empty
        same(begins(0, "CH1"), begins(1, "CH1"));
        same(ends(0, "80.00 mV"), ends(1, "2.120 V"));
        same(begins(0, "V_out"), begins(1, "V_out"));
        same(ends(0, "1 V"), ends(1, "12 V"));
        same(begins(1, "R1"), ends(1, "2.120 V") + BETWEEN);
        assert!(lines[0].parts.len() == 6 && lines[2].parts.len() == 2);
        same(lines[1].width, ends(1, "12 V"));
        // no trace at any of the cursors, no column
        let lines = columns(&[vec![cell("A", "1"), cell("", ""), cell("B", "2")]]);
        assert!((lines[0].parts[2].0 - lines[0].parts[1].0 - wide("1") - BETWEEN).abs() < 1e-4);
        // the scope's lines, in one piece, begin at the same place
        let lines = columns(&[vec![cell("AX = 0s", "")], vec![cell("BX-AX = 500.0\u{b5}s", "")]]);
        assert!(lines.iter().all(|l| l.parts.len() == 1 && l.parts[0].0 == 0.0));
        // cell by cell, for a box with less room
        assert_eq!(said(&rows[0]), ["t_A = 0 s", "CH1 80.00 mV", "V_out 1 V"]);
    }

    #[test]
    fn curves_have_short_names_in_the_readout() {
        let x: Vec<f64> = (0..1000).map(|i| i as f64 * 1e-6).collect();
        let decay = |tau: f64| x.iter().map(|t| 3.0 * (-t / tau).exp()).collect::<Vec<f64>>();
        let mut fig = Figure { style: Style::Plot, ..Figure::default() };
        for (name, tau) in [("V_out", 160e-6), ("V_2", 220e-6)] {
            fig.traces.push(Trace { name: name.into(), data: Arc::new(Samples { x: x.clone(), y: decay(tau) }), ..Trace::default() });
        }
        fig.fit();
        fig.cursors = [1e-4, 3e-4].map(|at| Cursor { at, ..Cursor::default() }).to_vec();
        let names = |fig: &Figure| {
            let lines = fig.readout_lines(&Look::light());
            lines[0].split("   ").skip(1).map(|c| c.rsplit_once(' ').unwrap().0.to_string()).collect::<Vec<_>>()
        };
        // (a fit between two cursors has its value at both of them)
        let i = fig.add_fit(0, crate::fit::Model::Exponential, None, &Look::light()).unwrap();
        assert_eq!(names(&fig), ["V_out", "V_2", "Fit"], "{}", fig.traces[i].name);
        // two of them: which is which
        fig.add_fit(1, crate::fit::Model::Exponential, None, &Look::light()).unwrap();
        assert_eq!(names(&fig), ["V_out", "V_2", "V_out fit", "V_2 fit"]);
        // by a name of the user's, but without the values in it
        fig.traces[i].name = "Model, \u{3c4} = 160 \u{b5}s".into();
        assert_eq!(names(&fig), ["V_out", "V_2", "Model", "Fit"]);
    }
}
