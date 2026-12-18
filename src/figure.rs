//! Report figures: a record (or imported data) laid out for a report - a title, the traces on a
//! scope graticule or on plain axes, cursors, tracking dots, notes and arrows, a measurement
//! table, and a branded band along the top and the bottom - drawn the same way in the editor and
//! in the exported PNG, SVG and PDF.
//!
//! A [`Figure`] is the document. [`render`] lays it out on a canvas of its size in the colours of
//! a [`Look`] and returns [`Prim`]itives in canvas pixels: the editor paints them with egui,
//! [`svg`] writes them as SVG and [`png`] rasterises that with the bundled fonts, so a file looks
//! as the figure did on screen.

use std::fmt::Write as _;
use std::sync::{Arc, LazyLock};

use serde::{Deserialize, Serialize};

use crate::chart::{self, Axis};
use crate::fonts::{self, Font};
use crate::measure::{ceil_125, si};

pub const BRAND: &str = "HUSBB";
pub const BRAND_LONG: &str = "HantekUSBBridge";
pub const AUTHOR: &str = "bugra";
pub const LINK: &str = "github.com/bugragungoz";
pub const URL: &str = "https://github.com/bugragungoz";
/// File extension of a saved figure.
pub const EXT: &str = "husbbfig";

// --- colours ---------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const fn rgb(hex: u32) -> Self {
        Rgba((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255)
    }

    /// The colour with its opacity multiplied by `a`.
    pub fn alpha(self, a: f32) -> Self {
        Rgba(self.0, self.1, self.2, (self.3 as f32 * a.clamp(0.0, 1.0)).round() as u8)
    }

    /// `self` moved towards `o` by `t`.
    pub fn mix(self, o: Rgba, t: f32) -> Self {
        let l = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)).round() as u8;
        Rgba(l(self.0, o.0), l(self.1, o.1), l(self.2, o.2), l(self.3, o.3))
    }

    /// `#rrggbb`.
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    pub fn from_hex(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        if s.len() != 6 {
            return None;
        }
        u32::from_str_radix(s, 16).ok().map(Rgba::rgb)
    }

    fn opacity(self) -> f32 {
        self.3 as f32 / 255.0
    }

    /// Relative luminance, 0 (black) to 1 (white).
    pub fn luma(self) -> f32 {
        (0.2126 * self.0 as f32 + 0.7152 * self.1 as f32 + 0.0722 * self.2 as f32) / 255.0
    }
}

/// How the bands along the top and the bottom are drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BandStyle {
    /// A filled band.
    Solid,
    /// No fill: a rule in the accent colour.
    Rule,
    /// As the DSO2D15's top bar: black, the name as its logo, cyan letter boxes.
    Hantek,
}

/// The colours and shapes of a figure, from one of the app's themes.
#[derive(Clone, Debug)]
pub struct Look {
    pub dark: bool,
    pub page: Rgba,
    pub plot: Rgba,
    pub grid: Rgba,
    pub axis: Rgba,
    pub ink: Rgba,
    pub muted: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    pub band: Rgba,
    pub band_ink: Rgba,
    pub band_muted: Rgba,
    /// The name "HUSBB" in the band.
    pub brand: Rgba,
    pub band_style: BandStyle,
    /// Legend, table and read-out boxes.
    pub panel: Rgba,
    pub panel_line: Rgba,
    /// CH1, CH2 and math.
    pub traces: [Rgba; 3],
    /// Other traces: references, imported columns.
    pub extra: [Rgba; 6],
    pub cursor: Rgba,
    pub note: Rgba,
    pub highlight: Rgba,
    /// The DSO2D15's graticule (rulers, single dots) and solid boxes.
    pub hantek: bool,
    /// Corner radius of boxes.
    pub radius: f32,
}

impl Look {
    /// A plain light look for print.
    pub fn light() -> Self {
        Look {
            dark: false,
            page: Rgba::rgb(0xffffff),
            plot: Rgba::rgb(0xffffff),
            grid: Rgba::rgb(0x111317).alpha(0.12),
            axis: Rgba::rgb(0x111317).alpha(0.45),
            ink: Rgba::rgb(0x111317),
            muted: Rgba::rgb(0x5f6670),
            accent: Rgba::rgb(0x1f5fd1),
            on_accent: Rgba::rgb(0xffffff),
            band: Rgba::rgb(0xf4f5f7),
            band_ink: Rgba::rgb(0x111317),
            band_muted: Rgba::rgb(0x5f6670),
            brand: Rgba::rgb(0x1f5fd1),
            band_style: BandStyle::Rule,
            panel: Rgba::rgb(0xffffff).alpha(0.92),
            panel_line: Rgba::rgb(0x111317).alpha(0.18),
            traces: [Rgba::rgb(0xc88a00), Rgba::rgb(0x0f7b3e), Rgba::rgb(0xa3207f)],
            extra: [Rgba::rgb(0x1f5fd1), Rgba::rgb(0xd35400), Rgba::rgb(0x5f6670), Rgba::rgb(0x6b3fb0), Rgba::rgb(0x0e7490), Rgba::rgb(0xb91c1c)],
            cursor: Rgba::rgb(0x1f5fd1),
            note: Rgba::rgb(0xc0392b),
            highlight: Rgba::rgb(0x1f5fd1),
            hantek: false,
            radius: 6.0,
        }
    }

    pub fn trace(&self, t: &Trace) -> Rgba {
        t.color.unwrap_or_else(|| self.role(t.role))
    }

    pub fn role(&self, r: Role) -> Rgba {
        match r {
            Role::Ch1 => self.traces[0],
            Role::Ch2 => self.traces[1],
            Role::Math => self.traces[2],
            Role::Other(k) => self.extra[k as usize % self.extra.len()],
        }
    }

    /// Text on a fill of colour `c`.
    pub fn ink_on(&self, c: Rgba) -> Rgba {
        if c.luma() > 0.55 { Rgba::rgb(0x000000) } else { Rgba::rgb(0xffffff) }
    }
}

// --- the document ----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Style {
    /// The scope's screen: eight divisions, each trace on its own scale and position.
    #[default]
    Scope,
    /// Plain axes in the traces' units.
    Plot,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Grid {
    /// Dotted division lines and a centre cross (the scope's graticule in the Hantek look).
    #[default]
    Dotted,
    /// Light solid lines.
    Lines,
    Off,
}

impl Grid {
    pub const ALL: [Grid; 3] = [Grid::Dotted, Grid::Lines, Grid::Off];
    pub fn label(self) -> &'static str {
        match self {
            Grid::Dotted => "Dotted",
            Grid::Lines => "Lines",
            Grid::Off => "Off",
        }
    }
}

/// Where a box goes: inside a corner of the plot, beside it or under it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Place {
    Off,
    /// The emptiest corner of the plot (the read-out: beside the table when it is there).
    Auto,
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
    Right,
    Below,
}

impl Place {
    pub const ALL: [Place; 8] = [Place::Off, Place::Auto, Place::TopLeft, Place::TopRight, Place::BottomLeft, Place::BottomRight, Place::Right, Place::Below];
    /// Where the legend can go.
    pub const LEGEND: [Place; 8] = Place::ALL;
    /// Where the cursor read-out can go.
    pub const READOUT: [Place; 7] = [Place::Off, Place::Auto, Place::TopLeft, Place::TopRight, Place::BottomLeft, Place::BottomRight, Place::Right];
    /// Where the measurement table can go.
    pub const TABLE: [Place; 7] = [Place::Off, Place::TopLeft, Place::TopRight, Place::BottomLeft, Place::BottomRight, Place::Right, Place::Below];
    pub fn label(self) -> &'static str {
        match self {
            Place::Off => "Off",
            Place::Auto => "Best place",
            Place::TopLeft => "Top left",
            Place::TopRight => "Top right",
            Place::BottomLeft => "Bottom left",
            Place::BottomRight => "Bottom right",
            Place::Right => "Right of the plot",
            Place::Below => "Below the plot",
        }
    }
    pub fn inside(self) -> bool {
        matches!(self, Place::TopLeft | Place::TopRight | Place::BottomLeft | Place::BottomRight)
    }
}

/// What a trace is, for its default colour.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Role {
    Ch1,
    Ch2,
    Math,
    Other(u8),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Samples {
    /// Ascending.
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

/// How a trace is drawn between its samples.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Curve {
    /// Straight lines from sample to sample.
    #[default]
    Lines,
    /// The band-limited curve through the samples (sin(x)/x), as a scope draws a fast record:
    /// smooth where there are few samples to the pixel.
    Sinc,
    /// Smoothed for the eye (a Gaussian `smooth` samples wide): no 8-bit steps, less noise.
    Smooth,
}

impl Curve {
    pub const ALL: [Curve; 3] = [Curve::Lines, Curve::Sinc, Curve::Smooth];

    pub fn label(self) -> &'static str {
        match self {
            Curve::Lines => "As sampled",
            Curve::Sinc => "Sin(x)/x",
            Curve::Smooth => "Smoothed",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Trace {
    pub name: String,
    pub unit: String,
    pub role: Role,
    /// None: the look's colour for the role.
    pub color: Option<Rgba>,
    /// Line width in canvas pixels.
    pub width: f32,
    pub dashed: bool,
    pub visible: bool,
    /// Scope style: units per division, and where zero is, in divisions from the centre.
    pub per_div: f64,
    pub offset: f64,
    /// Between the samples; values, cursors and dots always read the samples themselves.
    pub curve: Curve,
    /// Width of the smoothing, in samples (the Gaussian's sigma).
    pub smooth: f32,
    pub data: Arc<Samples>,
}

impl Default for Trace {
    fn default() -> Self {
        Trace {
            name: String::new(),
            unit: "V".into(),
            role: Role::Other(0),
            color: None,
            width: 2.0,
            dashed: false,
            visible: true,
            per_div: 1.0,
            offset: 0.0,
            curve: Curve::Lines,
            smooth: 6.0,
            data: Arc::default(),
        }
    }
}

impl Trace {
    /// The vertical position of value `v`: divisions (scope style) or the value itself.
    pub fn y_of(&self, style: Style, v: f64) -> f64 {
        match style {
            Style::Scope => v / self.per_div + self.offset,
            Style::Plot => v,
        }
    }

    /// The value at vertical position `y` (inverse of [`Trace::y_of`]).
    pub fn value_of(&self, style: Style, y: f64) -> f64 {
        match style {
            Style::Scope => (y - self.offset) * self.per_div,
            Style::Plot => y,
        }
    }

    pub fn x_range(&self) -> Option<(f64, f64)> {
        Some((*self.data.x.first()?, *self.data.x.last()?))
    }

    /// Index of the first sample at or after `x`.
    fn lower(&self, x: f64) -> usize {
        self.data.x.partition_point(|&v| v < x)
    }

    /// The value at `x`, interpolated between the samples around it.
    pub fn value_at(&self, x: f64) -> Option<f64> {
        let d = &self.data;
        let (x0, x1) = self.x_range()?;
        if !(x >= x0 && x <= x1) {
            return None;
        }
        let i = self.lower(x).min(d.x.len() - 1);
        if i == 0 || d.x[i] == x {
            return d.y.get(i).copied().filter(|v| v.is_finite());
        }
        let (xa, xb, ya, yb) = (d.x[i - 1], d.x[i], d.y[i - 1], d.y[i]);
        let f = if xb > xa { (x - xa) / (xb - xa) } else { 0.0 };
        let v = ya + (yb - ya) * f;
        v.is_finite().then_some(v)
    }

    /// The sample with the highest (or lowest) value between `x0` and `x1`.
    pub fn extreme(&self, x0: f64, x1: f64, max: bool) -> Option<(f64, f64)> {
        let d = &self.data;
        let (a, b) = (self.lower(x0.min(x1)), self.lower(x0.max(x1)).min(d.x.len()));
        (a..b).filter(|&i| d.y[i].is_finite()).map(|i| (d.x[i], d.y[i])).reduce(|best, p| if (p.1 > best.1) == max && p.1 != best.1 { p } else { best })
    }

    /// Lowest and highest value between `x0` and `x1`.
    pub fn extent(&self, x0: f64, x1: f64) -> Option<(f64, f64)> {
        let d = &self.data;
        let (a, b) = (self.lower(x0.min(x1)), self.lower(x0.max(x1)).min(d.x.len()));
        d.y[a..b].iter().filter(|v| v.is_finite()).fold(None, |acc, &v| match acc {
            None => Some((v, v)),
            Some((lo, hi)) => Some((lo.min(v), hi.max(v))),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct View {
    pub x0: f64,
    pub x1: f64,
    /// Vertical, in divisions (scope style) or units (plot style).
    pub y0: f64,
    pub y1: f64,
}

impl Default for View {
    fn default() -> Self {
        View { x0: 0.0, x1: 1.0, y0: -4.0, y1: 4.0 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum CursorAxis {
    /// A vertical line at a time.
    X,
    /// A horizontal line at a level.
    Y,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Cursor {
    pub axis: CursorAxis,
    /// Time (X), or vertical position (Y) as the view's.
    pub at: f64,
    pub color: Option<Rgba>,
    /// The trace a Y cursor reads its value from (scope style).
    pub trace: usize,
}

impl Default for Cursor {
    fn default() -> Self {
        Cursor { axis: CursorAxis::X, at: 0.0, color: None, trace: 0 }
    }
}

/// A point that stays on a trace: dragged, it follows the waveform.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Dot {
    pub trace: usize,
    pub x: f64,
    pub color: Option<Rgba>,
    /// Shows the time and the value beside the dot.
    pub label: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum NoteKind {
    #[default]
    Text,
    Arrow,
    Line,
    Rect,
    Ellipse,
    /// A highlighted span of time, the whole height of the plot.
    Band,
}

impl NoteKind {
    pub fn label(self) -> &'static str {
        match self {
            NoteKind::Text => "Text",
            NoteKind::Arrow => "Arrow",
            NoteKind::Line => "Line",
            NoteKind::Rect => "Box",
            NoteKind::Ellipse => "Ellipse",
            NoteKind::Band => "Highlight",
        }
    }
}

/// An annotation, placed in data coordinates so it stays with the waveform when zooming.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub kind: NoteKind,
    /// Text: its top left corner. Arrow: the tail (where its text goes). Others: one corner.
    pub a: [f64; 2],
    /// Arrow: the head. Others: the opposite corner.
    pub b: [f64; 2],
    pub text: String,
    pub color: Option<Rgba>,
    /// Text size in canvas pixels.
    pub size: f32,
    /// Line width in canvas pixels.
    pub width: f32,
    /// Boxes and ellipses: filled lightly.
    pub fill: bool,
    /// Text: on a box.
    pub boxed: bool,
    pub dashed: bool,
}

impl Default for Note {
    fn default() -> Self {
        Note { kind: NoteKind::Text, a: [0.0; 2], b: [0.0; 2], text: String::new(), color: None, size: 18.0, width: 2.0, fill: false, boxed: true, dashed: false }
    }
}

/// A measurement in the figure's table, already formatted.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub name: String,
    pub value: String,
    /// Mean, minimum, maximum (when the record had statistics).
    pub stats: Vec<String>,
    pub role: Option<Role>,
}

/// One item of the settings line under the plot: "1  1 V/div DC 10x", "H  200 µs/div".
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Info {
    pub tag: String,
    pub text: String,
    pub role: Option<Role>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Figure {
    pub title: String,
    pub subtitle: String,
    /// The theme's key ("hantek", "paper"...); empty follows the app.
    pub theme: String,
    pub style: Style,
    /// Canvas size in pixels (the size of a PNG at 1x).
    pub width: u32,
    pub height: u32,
    /// Text size, 1 = normal.
    pub text: f32,
    pub x_label: String,
    pub x_unit: String,
    pub y_label: String,
    pub y_unit: String,
    /// Scope style: the record's time per division (the grid's step when the whole record shows).
    pub x_per_div: f64,
    pub traces: Vec<Trace>,
    pub view: View,
    pub grid: Grid,
    pub cursors: Vec<Cursor>,
    pub dots: Vec<Dot>,
    pub notes: Vec<Note>,
    pub legend: Place,
    pub readout: Place,
    pub table: Vec<Row>,
    pub table_place: Place,
    pub table_stats: bool,
    pub info: Vec<Info>,
    pub show_info: bool,
    pub header: bool,
    pub footer: bool,
    /// Where the data came from, on the right of the header: "DSO2D15 · 2026-12-18 14:03".
    pub source: String,
}

impl Default for Figure {
    fn default() -> Self {
        Figure {
            title: String::new(),
            subtitle: String::new(),
            theme: String::new(),
            style: Style::Scope,
            width: 1600,
            height: 900,
            text: 1.0,
            x_label: "Time".into(),
            x_unit: "s".into(),
            y_label: "Voltage".into(),
            y_unit: "V".into(),
            x_per_div: 0.0,
            traces: Vec::new(),
            view: View::default(),
            grid: Grid::Dotted,
            cursors: Vec::new(),
            dots: Vec::new(),
            notes: Vec::new(),
            legend: Place::Auto,
            readout: Place::Auto,
            table: Vec::new(),
            table_place: Place::Right,
            table_stats: true,
            info: Vec::new(),
            show_info: true,
            header: true,
            footer: true,
            source: String::new(),
        }
    }
}

impl Figure {
    /// Time span of all the traces.
    pub fn data_x(&self) -> Option<(f64, f64)> {
        self.traces.iter().filter_map(Trace::x_range).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// Vertical extent of the visible traces over the view's time span, in view units.
    fn data_y(&self) -> Option<(f64, f64)> {
        self.traces
            .iter()
            .filter(|t| t.visible)
            .filter_map(|t| {
                let (lo, hi) = t.extent(self.view.x0, self.view.x1)?;
                let (a, b) = (t.y_of(self.style, lo), t.y_of(self.style, hi));
                Some((a.min(b), a.max(b)))
            })
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// The whole record: all of its time and eight divisions (scope style) or the traces' extent
    /// with a margin (plot style).
    pub fn fit(&mut self) {
        if let Some((x0, x1)) = self.data_x() {
            self.view.x0 = x0;
            self.view.x1 = if x1 > x0 { x1 } else { x0 + 1.0 };
        }
        self.fit_y();
    }

    pub fn fit_y(&mut self) {
        match self.style {
            Style::Scope => (self.view.y0, self.view.y1) = (-4.0, 4.0),
            Style::Plot => {
                let (lo, hi) = self.data_y().unwrap_or((-1.0, 1.0));
                let (lo, hi) = if hi - lo > 0.0 { (lo, hi) } else { (lo - 1.0, hi + 1.0) };
                let m = (hi - lo) * 0.08;
                (self.view.y0, self.view.y1) = (lo - m, hi + m);
            }
        }
    }

    /// Switches between scope and plot style, keeping the cursors and notes where they were on
    /// the waveform (their heights read through the first visible trace).
    pub fn set_style(&mut self, style: Style) {
        if style == self.style {
            return;
        }
        let Some(t) = self.traces.iter().find(|t| t.visible).or(self.traces.first()).cloned() else {
            self.style = style;
            self.fit_y();
            return;
        };
        let old = self.style;
        let conv = |y: f64| t.y_of(style, t.value_of(old, y));
        for c in self.cursors.iter_mut().filter(|c| c.axis == CursorAxis::Y) {
            let tr = self.traces.get(c.trace).unwrap_or(&t);
            c.at = tr.y_of(style, tr.value_of(old, c.at));
        }
        for n in &mut self.notes {
            n.a[1] = conv(n.a[1]);
            n.b[1] = conv(n.b[1]);
        }
        self.style = style;
        self.fit_y();
    }

    pub fn visible(&self) -> impl Iterator<Item = (usize, &Trace)> {
        self.traces.iter().enumerate().filter(|(_, t)| t.visible && !t.data.x.is_empty())
    }

    /// Name of cursor `i`: A, B, C... counted among the cursors of its axis.
    pub fn cursor_name(&self, i: usize) -> String {
        let Some(c) = self.cursors.get(i) else { return String::new() };
        let k = self.cursors[..i].iter().filter(|o| o.axis == c.axis).count();
        char::from(b'A' + (k % 26) as u8).to_string()
    }

    /// The cursor read-out: each cursor's position (and the traces' values at time cursors),
    /// then the difference of each pair (A-B, C-D...).
    pub fn readout_lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        let fmt = |v: f64, unit: &str| chart::fmt_value(v, unit, 4);
        for axis in [CursorAxis::X, CursorAxis::Y] {
            let list: Vec<(usize, &Cursor)> = self.cursors.iter().enumerate().filter(|(_, c)| c.axis == axis).collect();
            let a = if axis == CursorAxis::X { "X" } else { "Y" };
            for (i, c) in &list {
                let name = self.cursor_name(*i);
                match axis {
                    CursorAxis::X => {
                        let mut line = format!("{name}{a} = {}", fmt(c.at, &self.x_unit));
                        for (_, t) in self.visible() {
                            if let Some(v) = t.value_at(c.at) {
                                let _ = write!(line, "   {} {}", t.name, fmt(v, &t.unit));
                            }
                        }
                        out.push(line);
                    }
                    CursorAxis::Y => {
                        let (v, unit) = self.cursor_value(c);
                        out.push(format!("{name}{a} = {}", fmt(v, &unit)));
                    }
                }
            }
            for pair in list.chunks(2) {
                let [(i, c), (j, d)] = pair else { continue };
                let (n1, n2) = (self.cursor_name(*i), self.cursor_name(*j));
                match axis {
                    CursorAxis::X => {
                        let dx = d.at - c.at;
                        out.push(format!("{n2}{a}-{n1}{a} = {}", fmt(dx, &self.x_unit)));
                        if dx != 0.0 && self.x_unit == "s" {
                            out.push(format!("1/|d{a}| = {}", fmt(1.0 / dx.abs(), "Hz")));
                        }
                    }
                    CursorAxis::Y => {
                        let ((v1, unit), (v2, _)) = (self.cursor_value(c), self.cursor_value(d));
                        out.push(format!("{n2}{a}-{n1}{a} = {}", fmt(v2 - v1, &unit)));
                    }
                }
            }
        }
        out
    }

    /// The value at a level cursor and its unit.
    pub fn cursor_value(&self, c: &Cursor) -> (f64, String) {
        match (self.style, self.traces.get(c.trace)) {
            (Style::Scope, Some(t)) => (t.value_of(Style::Scope, c.at), t.unit.clone()),
            (Style::Scope, None) => (c.at, "div".into()),
            (Style::Plot, _) => (c.at, self.y_unit.clone()),
        }
    }

    /// The point a dot marks, in view coordinates, and the value there.
    pub fn dot_point(&self, d: &Dot) -> Option<(f64, f64, f64)> {
        let t = self.traces.get(d.trace)?;
        let v = t.value_at(d.x)?;
        Some((d.x, t.y_of(self.style, v), v))
    }
}

// --- primitives --------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Bx {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Bx {
    pub fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Bx { x0: x0.min(x1), y0: y0.min(y1), x1: x0.max(x1), y1: y0.max(y1) }
    }
    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f32 {
        self.y1 - self.y0
    }
    pub fn contains(&self, p: [f32; 2]) -> bool {
        p[0] >= self.x0 && p[0] <= self.x1 && p[1] >= self.y0 && p[1] <= self.y1
    }
    pub fn expand(&self, m: f32) -> Bx {
        Bx { x0: self.x0 - m, y0: self.y0 - m, x1: self.x1 + m, y1: self.y1 + m }
    }
    pub fn center(&self) -> [f32; 2] {
        [(self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pen {
    pub width: f32,
    pub color: Rgba,
    /// Dash and gap lengths.
    pub dash: Option<[f32; 2]>,
}

impl Pen {
    pub fn new(width: f32, color: Rgba) -> Self {
        Pen { width, color, dash: None }
    }
    pub fn dashed(mut self, dash: f32, gap: f32) -> Self {
        self.dash = Some([dash, gap]);
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Text {
    /// The anchor point: x by `anchor`, y on the baseline.
    pub at: [f32; 2],
    pub text: String,
    pub size: f32,
    pub font: Font,
    pub color: Rgba,
    pub anchor: Anchor,
    /// Turned to read upwards (around `at`).
    pub vertical: bool,
    /// Slanted, as the scope's logo.
    pub italic: bool,
    pub link: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Prim {
    Rect {
        r: Bx,
        fill: Option<Rgba>,
        stroke: Option<Pen>,
        radius: f32,
    },
    Line {
        pts: Vec<[f32; 2]>,
        pen: Pen,
    },
    /// A filled convex polygon.
    Poly {
        pts: Vec<[f32; 2]>,
        fill: Rgba,
    },
    Ellipse {
        c: [f32; 2],
        r: [f32; 2],
        fill: Option<Rgba>,
        stroke: Option<Pen>,
    },
    /// Square dots of side `size` centred on the points.
    Dots {
        pts: Vec<[f32; 2]>,
        size: f32,
        color: Rgba,
    },
    Text(Text),
    /// Clips what follows to the box, or ends the clipping.
    Clip(Option<Bx>),
}

/// Something in the figure the editor can pick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Note(usize),
    Cursor(usize),
    Dot(usize),
    Legend,
    Readout,
    Table,
    Title,
}

/// Where an item is on the canvas: a box, or for lines and arrows their segment.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hit {
    pub item: Item,
    pub bx: Bx,
    pub seg: Option<[[f32; 2]; 2]>,
}

impl Hit {
    /// Distance from `p` (0 inside a box).
    pub fn distance(&self, p: [f32; 2]) -> f32 {
        match self.seg {
            Some([a, b]) => seg_distance(p, a, b),
            None => {
                let dx = (self.bx.x0 - p[0]).max(p[0] - self.bx.x1).max(0.0);
                let dy = (self.bx.y0 - p[1]).max(p[1] - self.bx.y1).max(0.0);
                dx.hypot(dy)
            }
        }
    }
}

pub fn seg_distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

/// The plot's place on the canvas and the mapping between data and canvas.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame {
    pub canvas: Bx,
    pub plot: Bx,
    pub view: View,
    /// Size factor: 1 on a 1600 x 900 canvas at normal text size.
    pub k: f32,
}

impl Frame {
    pub fn px(&self, x: f64) -> f32 {
        self.plot.x0 + ((x - self.view.x0) / (self.view.x1 - self.view.x0)) as f32 * self.plot.w()
    }
    pub fn py(&self, y: f64) -> f32 {
        self.plot.y1 - ((y - self.view.y0) / (self.view.y1 - self.view.y0)) as f32 * self.plot.h()
    }
    pub fn x_at(&self, px: f32) -> f64 {
        self.view.x0 + ((px - self.plot.x0) / self.plot.w()) as f64 * (self.view.x1 - self.view.x0)
    }
    pub fn y_at(&self, py: f32) -> f64 {
        self.view.y0 + ((self.plot.y1 - py) / self.plot.h()) as f64 * (self.view.y1 - self.view.y0)
    }
    pub fn at(&self, p: [f64; 2]) -> [f32; 2] {
        [self.px(p[0]), self.py(p[1])]
    }
}

/// A rendered figure.
pub struct Scene {
    pub frame: Frame,
    pub prims: Vec<Prim>,
    /// Pickable items, last drawn last.
    pub hits: Vec<Hit>,
}

// --- layout and drawing ------------------------------------------------------------------------

struct Painter<'a> {
    look: &'a Look,
    k: f32,
    out: Vec<Prim>,
    hits: Vec<Hit>,
}

impl Painter<'_> {
    fn rect(&mut self, r: Bx, fill: Option<Rgba>, stroke: Option<Pen>, radius: f32) {
        self.out.push(Prim::Rect { r, fill, stroke, radius });
    }

    fn line(&mut self, pts: Vec<[f32; 2]>, pen: Pen) {
        if pts.len() >= 2 {
            self.out.push(Prim::Line { pts, pen });
        }
    }

    fn seg(&mut self, a: [f32; 2], b: [f32; 2], pen: Pen) {
        self.line(vec![a, b], pen);
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, at: [f32; 2], text: impl Into<String>, size: f32, font: Font, color: Rgba, anchor: Anchor) -> Bx {
        let text = text.into();
        let w = fonts::width(&text, size, font);
        let x0 = match anchor {
            Anchor::Start => at[0],
            Anchor::Middle => at[0] - w / 2.0,
            Anchor::End => at[0] - w,
        };
        let bx = Bx::new(x0, at[1] - fonts::ascent(size, font), x0 + w, at[1] + fonts::descent(size, font));
        self.out.push(Prim::Text(Text { at, text, size, font, color, anchor, vertical: false, italic: false, link: None }));
        bx
    }

    /// Text centred vertically on `y` (on half its capital height).
    #[allow(clippy::too_many_arguments)]
    fn text_mid(&mut self, x: f32, y: f32, text: impl Into<String>, size: f32, font: Font, color: Rgba, anchor: Anchor) -> Bx {
        self.text([x, y + fonts::cap_height(size, font) / 2.0], text, size, font, color, anchor)
    }

    fn last_text(&mut self) -> Option<&mut Text> {
        match self.out.last_mut() {
            Some(Prim::Text(t)) => Some(t),
            _ => None,
        }
    }
}

/// Lines in the format of `chart::fmt_value` for ticks of a linear axis.
fn axis_ticks(lo: f64, hi: f64, unit: &str, target: f64) -> Vec<(f64, String)> {
    let axis = Axis { label: String::new(), unit: unit.to_string(), log: false, min: lo, max: hi };
    let t = chart::ticks(&axis, target);
    t.major.iter().map(|&v| (v, chart::tick_label(v, &t, &axis))).collect()
}

/// The time grid of the scope style as (step, anchor): one line per division from the record's
/// centre while the whole record shows, round steps from zero once zoomed.
fn scope_x_grid(fig: &Figure) -> (f64, f64) {
    let span = fig.view.x1 - fig.view.x0;
    if let Some((d0, d1)) = fig.data_x() {
        let whole = (fig.view.x0 - d0).abs() < span * 1e-6 && (fig.view.x1 - d1).abs() < span * 1e-6;
        if whole && fig.x_per_div > 0.0 && (4.0..=40.0).contains(&(span / fig.x_per_div)) {
            // from the trigger point when it shows, so the labels are round; else the centre
            let anchor = if fig.view.x0 <= 0.0 && fig.view.x1 >= 0.0 { 0.0 } else { (d0 + d1) / 2.0 };
            return (fig.x_per_div, anchor);
        }
    }
    (ceil_125((span / 12.0).max(1e-15)), 0.0)
}

/// The points to draw for the visible part of a trace: all of them when few, otherwise the
/// first, lowest, highest and last of every column, so narrow peaks survive.
pub fn decimate(t: &Trace, x0: f64, x1: f64, columns: usize) -> Vec<(f64, f64)> {
    let n = t.data.x.len().min(t.data.y.len());
    decimate_xy(&t.data.x[..n], &t.data.y[..n], x0, x1, columns)
}

/// [`decimate`] on samples `x`, `y` (x ascending).
fn decimate_xy(x: &[f64], y: &[f64], x0: f64, x1: f64, columns: usize) -> Vec<(f64, f64)> {
    let n = x.len().min(y.len());
    if n == 0 {
        return Vec::new();
    }
    let a = x[..n].partition_point(|&v| v < x0).saturating_sub(1);
    let b = (x[..n].partition_point(|&v| v < x1) + 1).min(n);
    if a >= b {
        return Vec::new();
    }
    if b - a <= columns.max(1) * 4 {
        return (a..b).map(|i| (x[i], y[i])).collect();
    }
    let mut out = Vec::with_capacity(columns * 4);
    let span = (x1 - x0).max(f64::MIN_POSITIVE);
    let col = |v: f64| (((v - x0) / span) * columns as f64).floor() as i64;
    let mut i = a;
    while i < b {
        let c = col(x[i]);
        let start = i;
        let (mut lo, mut hi) = (i, i);
        while i < b && col(x[i]) == c {
            if y[i] < y[lo] {
                lo = i;
            }
            if y[i] > y[hi] {
                hi = i;
            }
            i += 1;
        }
        let last = i - 1;
        let mut idx = [start, lo, hi, last];
        idx.sort_unstable();
        let mut prev = usize::MAX;
        for j in idx {
            if j != prev {
                out.push((x[j], y[j]));
                prev = j;
            }
        }
    }
    out
}

/// Samples each side of a point that sin(x)/x reads.
const SINC_REACH: usize = 6;

/// The points that draw a trace from `x0` to `x1` on `columns` pixels, as its [`Curve`] asks:
/// the samples, filled in with sin(x)/x where they are sparse, or smoothed; where they are
/// dense, the lowest and highest of each column.
pub fn trace_points(t: &Trace, x0: f64, x1: f64, columns: usize) -> Vec<(f64, f64)> {
    let d = &t.data;
    let n = d.x.len().min(d.y.len());
    if t.curve == Curve::Lines || n < 4 {
        return decimate(t, x0, x1, columns);
    }
    let sigma = t.smooth.clamp(0.5, 60.0) as f64;
    let reach = if t.curve == Curve::Smooth { (3.0 * sigma).ceil() as usize } else { SINC_REACH };
    let (first, last) = (t.lower(x0), t.lower(x1));
    let a = first.saturating_sub(1 + reach);
    let b = (last + 1 + reach).min(n);
    if b < a + 4 {
        return decimate(t, x0, x1, columns);
    }
    let (x, y) = (&d.x[a..b], &d.y[a..b]);
    match t.curve {
        Curve::Smooth => decimate_xy(x, &gaussian(y, sigma), x0, x1, columns),
        _ => {
            // only where there are fewer samples than pixels to fill in
            let shown = (last - first).max(1);
            match (shown * 2 < columns).then(|| sinc_fill(x, y, (columns / shown).clamp(2, 32))).flatten() {
                Some((x, y)) => decimate_xy(&x, &y, x0, x1, columns),
                None => decimate(t, x0, x1, columns),
            }
        }
    }
}

/// `y` smoothed by a Gaussian of `sigma` samples; at the ends and around gaps, by what is there.
fn gaussian(y: &[f64], sigma: f64) -> Vec<f64> {
    let r = (3.0 * sigma).ceil() as isize;
    let w: Vec<f64> = (-r..=r).map(|k| (-((k * k) as f64) / (2.0 * sigma * sigma)).exp()).collect();
    let n = y.len() as isize;
    (0..n)
        .map(|i| {
            let (mut s, mut ws) = (0.0, 0.0);
            for k in -r..=r {
                let j = i + k;
                if j >= 0 && j < n && y[j as usize].is_finite() {
                    let wk = w[(k + r) as usize];
                    s += wk * y[j as usize];
                    ws += wk;
                }
            }
            if ws > 0.0 { s / ws } else { f64::NAN }
        })
        .collect()
}

/// `up` points per sample interval through evenly spaced samples, by a windowed sin(x)/x
/// (Lanczos); None when the samples are not evenly spaced.
fn sinc_fill(x: &[f64], y: &[f64], up: usize) -> Option<(Vec<f64>, Vec<f64>)> {
    let n = x.len().min(y.len());
    if n < 2 || up < 2 {
        return None;
    }
    let dt = (x[n - 1] - x[0]) / (n - 1) as f64;
    if !dt.is_finite() || dt <= 0.0 || x[..n].iter().enumerate().any(|(i, &v)| (v - (x[0] + i as f64 * dt)).abs() > 0.01 * dt) {
        return None;
    }
    let reach = SINC_REACH as f64;
    let kernel = |u: f64| -> f64 {
        if u.abs() < 1e-12 {
            return 1.0;
        }
        if u.abs() >= reach {
            return 0.0;
        }
        let a = std::f64::consts::PI * u;
        (a.sin() / a) * ((a / reach).sin() / (a / reach))
    };
    let mut xs = Vec::with_capacity((n - 1) * up + 1);
    let mut ys = Vec::with_capacity((n - 1) * up + 1);
    for i in 0..n - 1 {
        for f in 0..up {
            let pos = i as f64 + f as f64 / up as f64;
            xs.push(x[0] + pos * dt);
            if f == 0 {
                ys.push(y[i]);
                continue;
            }
            let (lo, hi) = ((i + 1).saturating_sub(SINC_REACH), (i + SINC_REACH).min(n - 1));
            let (mut s, mut ws) = (0.0, 0.0);
            for (k, &yk) in y.iter().enumerate().take(hi + 1).skip(lo) {
                if yk.is_finite() {
                    let wk = kernel(pos - k as f64);
                    s += wk * yk;
                    ws += wk;
                }
            }
            ys.push(if ws.abs() > 1e-9 { s / ws } else { f64::NAN });
        }
    }
    xs.push(x[n - 1]);
    ys.push(y[n - 1]);
    Some((xs, ys))
}

/// Lays the figure out on its canvas and draws it.
pub fn render(fig: &Figure, look: &Look) -> Scene {
    let (w, h) = (fig.width.max(200) as f32, fig.height.max(150) as f32);
    let k = (w.min(h * 16.0 / 9.0) / 1600.0).max(0.25) * fig.text.clamp(0.5, 3.0);
    let mut p = Painter { look, k, out: Vec::new(), hits: Vec::new() };
    let canvas = Bx::new(0.0, 0.0, w, h);
    p.rect(canvas, Some(look.page), None, 0.0);
    let pad = 28.0 * k;

    // bands
    let mut top = 0.0;
    if fig.header {
        top = header(&mut p, &fig.source, w);
    }
    let mut bottom = h;
    if fig.footer {
        bottom = footer(&mut p, w, h);
    }

    // title
    let mut y = top + pad * 0.85;
    let title_size = 30.0 * k;
    if !fig.title.trim().is_empty() {
        let b = p.text([pad, y + fonts::ascent(title_size, Font::Bold)], fig.title.trim(), title_size, Font::Bold, look.ink, Anchor::Start);
        p.hits.push(Hit { item: Item::Title, bx: b.expand(4.0 * k), seg: None });
        y = b.y1 + 4.0 * k;
    }
    if !fig.subtitle.trim().is_empty() {
        let s = 17.0 * k;
        let b = p.text([pad, y + fonts::ascent(s, Font::Regular)], fig.subtitle.trim(), s, Font::Regular, look.muted, Anchor::Start);
        y = b.y1;
    }
    let plot_top = if fig.title.trim().is_empty() && fig.subtitle.trim().is_empty() { top + pad } else { y + 18.0 * k };

    // what goes under the plot, from the bottom up
    let mut yb = bottom - pad * 0.7;
    let info_h = 28.0 * k;
    let info_y = if fig.show_info && !fig.info.is_empty() {
        yb -= info_h;
        let at = yb;
        yb -= 14.0 * k;
        Some(at)
    } else {
        None
    };
    let row_h = 27.0 * k;
    let table_rows = fig.table.len();
    let show_table = table_rows > 0 && fig.table_place != Place::Off;
    let table_below_h = if show_table && fig.table_place == Place::Below { row_h * (table_rows + 1) as f32 + 12.0 * k } else { 0.0 };
    if table_below_h > 0.0 {
        yb -= table_below_h + 10.0 * k;
    }
    let legend_below = fig.legend == Place::Below && fig.visible().next().is_some();
    if legend_below {
        yb -= 30.0 * k;
    }
    let tick_size = 15.0 * k;
    let axis_size = 16.0 * k;
    yb -= tick_size * 1.9;
    if fig.style == Style::Plot && !fig.x_label.is_empty() {
        yb -= axis_size * 1.5;
    }
    let plot_bottom = yb.max(plot_top + 60.0 * k);

    // the side: tick labels on the left, the table on the right
    let y_ticks: Vec<(f64, String, Rgba)> = match fig.style {
        Style::Plot => axis_ticks(fig.view.y0, fig.view.y1, &fig.y_unit, ((plot_bottom - plot_top) / (60.0 * k)).clamp(3.0, 12.0) as f64)
            .into_iter()
            .map(|(v, s)| (v, s, look.muted))
            .collect(),
        Style::Scope => scope_y_labels(fig, look),
    };
    let label_w = y_ticks.iter().map(|(_, s, _)| fonts::width(s, tick_size, Font::Mono)).fold(0.0, f32::max);
    let mut xl = pad + label_w + 12.0 * k;
    if fig.style == Style::Plot && !fig.y_label.is_empty() {
        xl += axis_size * 1.6;
    }
    if fig.style == Style::Scope {
        // room for the channel flags
        xl += 26.0 * k;
    }
    // beside the plot, one under the other: the table, the cursor read-out, the legend
    let lines = fig.readout_lines();
    let has_traces = fig.visible().next().is_some();
    let table_side = show_table && matches!(fig.table_place, Place::Right | Place::Auto);
    let readout_side = !lines.is_empty() && (fig.readout == Place::Right || fig.readout == Place::Auto && table_side);
    let legend_side = has_traces && fig.legend == Place::Right;
    let table_w = if show_table { table_width(fig, k) } else { 0.0 };
    let readout_wh = readout_size(&lines, k, look.hantek, readout_side);
    let legend_wh = legend_size(fig, look, k);
    let side_w =
        [(table_side, table_w), (readout_side, readout_wh[0]), (legend_side, legend_wh[0])].into_iter().filter(|(on, _)| *on).map(|(_, w)| w).fold(0.0, f32::max);
    let mut xr = w - pad;
    if side_w > 0.0 {
        xr -= side_w + 22.0 * k;
    }
    let plot = Bx::new(xl, plot_top, xr.max(xl + 100.0 * k), plot_bottom);
    let mut view = fig.view;
    if view.x1.partial_cmp(&view.x0) != Some(std::cmp::Ordering::Greater) {
        view.x1 = view.x0 + 1.0;
    }
    if view.y1.partial_cmp(&view.y0) != Some(std::cmp::Ordering::Greater) {
        view.y1 = view.y0 + 1.0;
    }
    let frame = Frame { canvas, plot, view, k };

    // the plot
    p.rect(plot, Some(look.plot), None, 0.0);
    p.out.push(Prim::Clip(Some(plot)));
    grid(&mut p, fig, &frame);
    for (i, n) in fig.notes.iter().enumerate() {
        if n.kind == NoteKind::Band {
            band_body(&mut p, &frame, i, n);
        }
    }
    let columns = (plot.w() as usize).max(16);
    // what a box in a corner would hide, for the boxes placed "Auto"
    let mut crowd: Vec<[f32; 2]> = Vec::new();
    for (_, t) in fig.visible() {
        let c = look.trace(t);
        let pts: Vec<[f32; 2]> =
            trace_points(t, view.x0, view.x1, columns).into_iter().filter(|(_, v)| v.is_finite()).map(|(x, v)| [frame.px(x), frame.py(t.y_of(fig.style, v))]).collect();
        let mut pen = Pen::new(t.width.max(0.3) * k, c);
        if t.dashed {
            pen = pen.dashed(8.0 * k, 5.0 * k);
        }
        // a sample every few pixels or more: mark the samples
        let sparse = pts.len() >= 2 && (pts[pts.len() - 1][0] - pts[0][0]) / (pts.len() as f32) > 9.0 * k;
        if sparse {
            for q in &pts {
                p.out.push(Prim::Ellipse { c: *q, r: [2.4 * k; 2], fill: Some(c), stroke: None });
            }
        }
        along(&pts, 4.0 * k, &mut crowd);
        p.line(pts, pen);
    }
    for (i, c) in fig.cursors.iter().enumerate() {
        cursor(&mut p, fig, &frame, i, c);
    }
    for (i, n) in fig.notes.iter().enumerate() {
        note(&mut p, fig, &frame, i, n);
    }
    for (i, d) in fig.dots.iter().enumerate() {
        dot(&mut p, fig, &frame, i, d);
    }
    p.out.push(Prim::Clip(None));

    // the frame, labels and flags
    frame_and_labels(&mut p, fig, &frame, &y_ticks, tick_size, axis_size);

    // boxes beside the plot
    let side_x = w - pad - side_w;
    let mut side_y = plot.y0;
    if table_side {
        let h = table_height(fig, k);
        table(&mut p, fig, Bx::new(side_x, side_y, side_x + side_w, side_y + h));
        side_y += h + 16.0 * k;
    }
    if readout_side {
        readout(&mut p, Bx::new(side_x, side_y, side_x + side_w, side_y + readout_wh[1]), &lines, true);
        side_y += readout_wh[1] + 16.0 * k;
    }
    if legend_side {
        legend_box(&mut p, fig, Bx::new(side_x, side_y, side_x + side_w, side_y + legend_wh[1]));
    }

    // boxes over the plot
    let mut used: Vec<Place> = Vec::new();
    let below_x_labels = plot.y1 + tick_size * 1.9 + if fig.style == Style::Plot && !fig.x_label.is_empty() { axis_size * 1.5 } else { 0.0 };
    if legend_below {
        legend_row(&mut p, fig, &frame, below_x_labels);
    } else if has_traces && fig.legend != Place::Off && !legend_side {
        let corners = [Place::TopRight, Place::TopLeft, Place::BottomRight, Place::BottomLeft];
        let place = if fig.legend.inside() { fig.legend } else { best_corner(fig, &frame, legend_wh, corners, &used, &crowd, &p.hits) };
        legend_box(&mut p, fig, corner_box(&frame, place, legend_wh[0], legend_wh[1]));
        used.push(place);
    }
    if !lines.is_empty() && fig.readout != Place::Off && !readout_side {
        let wh = readout_size(&lines, k, look.hantek, false);
        let corners = [Place::TopLeft, Place::TopRight, Place::BottomLeft, Place::BottomRight];
        // never on top of the legend
        let place = if fig.readout.inside() && !used.contains(&fig.readout) { fig.readout } else { best_corner(fig, &frame, wh, corners, &used, &crowd, &p.hits) };
        readout(&mut p, corner_box(&frame, place, wh[0], wh[1]), &lines, false);
        used.push(place);
    }
    if show_table && !table_side {
        let h = table_height(fig, k);
        let b = if fig.table_place == Place::Below {
            let y = below_x_labels + if legend_below { 30.0 * k } else { 0.0 } + 10.0 * k;
            Bx::new(plot.x0, y, plot.x0 + table_w, y + h)
        } else {
            let place = if used.contains(&fig.table_place) {
                [Place::BottomRight, Place::BottomLeft, Place::TopRight, Place::TopLeft].into_iter().find(|q| !used.contains(q)).unwrap_or(Place::BottomRight)
            } else {
                fig.table_place
            };
            corner_box(&frame, place, table_w, h)
        };
        table(&mut p, fig, b);
    }
    if let Some(iy) = info_y {
        info_line(&mut p, fig, iy, info_h, plot.x0, w - pad);
    }
    Scene { frame, prims: p.out, hits: p.hits }
}

/// Heights of the title band and the signature at k = 1.
const HEADER_H: f32 = 62.0;
const FOOTER_H: f32 = 40.0;

fn header(p: &mut Painter, source: &str, w: f32) -> f32 {
    let (k, look) = (p.k, p.look);
    let h = (HEADER_H * k).round();
    let band = Bx::new(0.0, 0.0, w, h);
    let pad = 28.0 * k;
    let cy = h / 2.0;
    match look.band_style {
        BandStyle::Solid | BandStyle::Hantek => p.rect(band, Some(look.band), None, 0.0),
        BandStyle::Rule => p.rect(Bx::new(0.0, h - 3.0 * k, w, h), Some(look.accent), None, 0.0),
    }
    let big = if look.band_style == BandStyle::Hantek { 30.0 * k } else { 26.0 * k };
    let b = p.text_mid(pad, cy, BRAND, big, Font::Bold, look.brand, Anchor::Start);
    if look.band_style == BandStyle::Hantek
        && let Some(t) = p.last_text()
    {
        t.italic = true;
    }
    let name = p.text_mid(b.x1 + 12.0 * k, cy, BRAND_LONG, 19.0 * k, Font::Medium, look.band_muted, Anchor::Start);
    // the source only where it fits beside the name (narrow images)
    let size = 14.0 * k;
    if !source.is_empty() && w - pad - fonts::width(source, size, Font::Regular) > name.x1 + 24.0 * k {
        p.text_mid(w - pad, cy, source.to_string(), size, Font::Regular, look.band_muted, Anchor::End);
    }
    h
}

fn footer(p: &mut Painter, w: f32, h: f32) -> f32 {
    let (k, look) = (p.k, p.look);
    let fh = (FOOTER_H * k).round();
    let top = h - fh;
    let pad = 28.0 * k;
    let cy = top + fh / 2.0;
    let size = 15.0 * k;
    match look.band_style {
        BandStyle::Solid | BandStyle::Hantek => p.rect(Bx::new(0.0, top, w, h), Some(look.band), None, 0.0),
        BandStyle::Rule => p.rect(Bx::new(0.0, top, w, top + 1.5 * k), Some(look.accent), None, 0.0),
    }
    let letter = |p: &mut Painter, x: f32, l: &str| -> f32 {
        let s = 20.0 * k;
        p.rect(Bx::new(x, cy - s / 2.0, x + s, cy + s / 2.0), Some(look.accent), None, 2.0 * k);
        p.text_mid(x + s / 2.0, cy, l, 14.0 * k, Font::Bold, look.on_accent, Anchor::Middle);
        x + s + 8.0 * k
    };
    let mut x = pad;
    if look.band_style == BandStyle::Hantek {
        x = letter(p, x, "B");
    }
    p.text_mid(x, cy, AUTHOR, size, Font::Medium, look.band_ink, Anchor::Start);
    let lw = fonts::width(LINK, size, Font::Medium);
    let mut xr = w - pad - lw;
    if look.band_style == BandStyle::Hantek {
        xr -= 28.0 * k;
        letter(p, xr, "G");
        xr += 28.0 * k;
    }
    p.text_mid(xr, cy, LINK, size, Font::Medium, if look.band_style == BandStyle::Hantek { look.band_ink } else { look.accent }, Anchor::Start);
    if let Some(t) = p.last_text() {
        t.link = Some(URL.to_string());
    }
    top
}

/// The scope style's labels on the left, at round values of the traces (0 V, 1 V...). When the
/// traces lie in bands of their own, each band has its trace's scale; else the whole height has
/// the first trace's.
fn scope_y_labels(fig: &Figure, look: &Look) -> Vec<(f64, String, Rgba)> {
    let shown: Vec<&Trace> = fig.visible().map(|(_, t)| t).collect();
    let view = fig.view;
    let scales: Vec<ScaleTrace> = shown
        .iter()
        .map(|t| ScaleTrace {
            per_div: t.per_div,
            offset: t.offset,
            span: t.extent(view.x0, view.x1).map(|(lo, hi)| (t.y_of(Style::Scope, lo), t.y_of(Style::Scope, hi))),
        })
        .collect();
    scope_scale(&scales, view.y0, view.y1).into_iter().map(|(y, v, i)| (y, si(v, &shown[i].unit), look.trace(shown[i]).mix(look.page, 0.15))).collect()
}

/// A trace as the scale of a scope screen sees it: units per division, where its zero is and
/// where its data lies, both in divisions.
#[derive(Clone, Copy, Debug)]
pub struct ScaleTrace {
    pub per_div: f64,
    pub offset: f64,
    pub span: Option<(f64, f64)>,
}

impl ScaleTrace {
    fn y_of(&self, v: f64) -> f64 {
        v / self.per_div + self.offset
    }

    fn value_of(&self, y: f64) -> f64 {
        (y - self.offset) * self.per_div
    }
}

/// The labels of a scope screen's vertical scale from `y0` to `y1` divisions, as (position in
/// divisions, value, index of the trace): at round values of the traces (0 V, 1 V...). When 2 to
/// 4 traces lie in bands of their own, each band has its trace's scale, from a little outside the
/// trace up to halfway to its neighbours; else the whole height has the first trace's.
pub fn scope_scale(traces: &[ScaleTrace], y0: f64, y1: f64) -> Vec<(f64, f64, usize)> {
    if traces.is_empty() {
        return Vec::new();
    }
    let span = y1 - y0;
    let step = if span <= 16.0 { if span <= 4.0 { 0.5 } else { 1.0 } } else { ceil_125(span / 8.0) };
    let labels = |i: usize, a0: f64, a1: f64, out: &mut Vec<(f64, f64, usize)>| {
        let t = &traces[i];
        let vstep = step * t.per_div.abs().max(1e-30);
        let (a, b) = (t.value_of(a0), t.value_of(a1));
        let lo = (a.min(b) / vstep - 1e-9).ceil() as i64;
        let hi = (a.max(b) / vstep + 1e-9).floor() as i64;
        if hi - lo <= 400 {
            out.extend((lo..=hi).map(|j| {
                let v = j as f64 * vstep;
                (t.y_of(v), v, i)
            }));
        }
    };
    let bands: Vec<(f64, f64)> = traces.iter().filter_map(|t| t.span.map(|(a, b)| (a.min(b), a.max(b)))).collect();
    let mut order: Vec<usize> = (0..bands.len()).collect();
    order.sort_by(|&a, &b| bands[a].0.total_cmp(&bands[b].0));
    let separate = (2..=4).contains(&traces.len()) && bands.len() == traces.len() && order.windows(2).all(|w| bands[w[1]].0 - bands[w[0]].1 >= 0.25 * step);
    let mut out = Vec::new();
    if separate {
        for (n, &i) in order.iter().enumerate() {
            let (lo, hi) = bands[i];
            let below = if n == 0 { y0 } else { (bands[order[n - 1]].1 + lo) / 2.0 };
            let above = if n + 1 == order.len() { y1 } else { (hi + bands[order[n + 1]].0) / 2.0 };
            labels(i, (lo - 0.5 * step).max(below).max(y0), (hi + 0.5 * step).min(above).min(y1), &mut out);
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
    } else {
        labels(0, y0, y1, &mut out);
    }
    out
}

fn grid(p: &mut Painter, fig: &Figure, f: &Frame) {
    let (k, look) = (p.k, p.look);
    let r = f.plot;
    let line = Pen::new((1.0 * k).max(0.6), look.grid);
    let axis = Pen::new((1.0 * k).max(0.6), look.axis);
    match fig.style {
        Style::Plot => {
            if fig.grid == Grid::Off {
                return;
            }
            let xt = axis_ticks(f.view.x0, f.view.x1, &fig.x_unit, (r.w() / (110.0 * k)).clamp(3.0, 14.0) as f64);
            let yt = axis_ticks(f.view.y0, f.view.y1, &fig.y_unit, (r.h() / (60.0 * k)).clamp(3.0, 12.0) as f64);
            let pen = if fig.grid == Grid::Dotted { line.dashed(1.5 * k, 3.5 * k) } else { line };
            for (x, _) in xt {
                let px = f.px(x);
                p.seg([px, r.y0], [px, r.y1], pen);
            }
            for (y, _) in yt {
                let py = f.py(y);
                p.seg([r.x0, py], [r.x1, py], pen);
            }
            // zero lines
            if f.view.y0 < 0.0 && f.view.y1 > 0.0 {
                p.seg([r.x0, f.py(0.0)], [r.x1, f.py(0.0)], axis);
            }
        }
        Style::Scope => {
            let (step, anchor) = scope_x_grid(fig);
            let span_y = f.view.y1 - f.view.y0;
            let ystep = if span_y <= 16.0 { 1.0 } else { ceil_125(span_y / 8.0) };
            let xs: Vec<f64> = {
                let a = ((f.view.x0 - anchor) / step).ceil() as i64;
                let b = ((f.view.x1 - anchor) / step).floor() as i64;
                if b - a > 400 { Vec::new() } else { (a..=b).map(|i| anchor + i as f64 * step).collect() }
            };
            let ys: Vec<f64> = {
                let a = (f.view.y0 / ystep).ceil() as i64;
                let b = (f.view.y1 / ystep).floor() as i64;
                if b - a > 400 { Vec::new() } else { (a..=b).map(|i| i as f64 * ystep).collect() }
            };
            let centre_x = (anchor >= f.view.x0 && anchor <= f.view.x1).then(|| f.px(anchor));
            let centre_y = (f.view.y0 <= 0.0 && f.view.y1 >= 0.0).then(|| f.py(0.0));
            if fig.grid != Grid::Off {
                let fx = (f.px(anchor + step) - f.px(anchor)).abs() / 5.0;
                let fy = (f.py(0.0) - f.py(ystep)).abs() / 5.0;
                // positions of the fifths of a division across and down the plot
                let fifths = |lo: f32, hi: f32, at: f32, d: f32| -> Vec<f32> {
                    if d < 2.0 * k {
                        return Vec::new();
                    }
                    let a = ((lo - at) / d).ceil() as i32;
                    let b = ((hi - at) / d).floor() as i32;
                    (a..=b).map(|i| at + i as f32 * d).collect()
                };
                let fxs = fifths(r.x0, r.x1, centre_x.unwrap_or(f.px(anchor)), fx);
                let fys = fifths(r.y0, r.y1, centre_y.unwrap_or(f.py(0.0)), fy);
                if fig.grid == Grid::Dotted {
                    let size = (1.5 * k).max(1.0);
                    let mut dots = Vec::new();
                    for &x in &xs {
                        let px = f.px(x);
                        if Some(px) == centre_x || px - r.x0 < 2.0 || r.x1 - px < 2.0 {
                            continue;
                        }
                        dots.extend(fys.iter().map(|&y| [px, y]));
                    }
                    for &y in &ys {
                        let py = f.py(y);
                        if Some(py) == centre_y || py - r.y0 < 2.0 || r.y1 - py < 2.0 {
                            continue;
                        }
                        dots.extend(fxs.iter().map(|&x| [x, py]));
                    }
                    p.out.push(Prim::Dots { pts: dots, size, color: if look.hantek { look.axis } else { look.grid.mix(look.axis, 0.5) } });
                } else {
                    for &x in &xs {
                        p.seg([f.px(x), r.y0], [f.px(x), r.y1], line);
                    }
                    for &y in &ys {
                        p.seg([r.x0, f.py(y)], [r.x1, f.py(y)], line);
                    }
                }
                // the centre cross with ticks every fifth
                let tick = 4.0 * k;
                if let Some(cy) = centre_y {
                    p.seg([r.x0, cy], [r.x1, cy], axis);
                    for &x in &fxs {
                        p.seg([x, cy - tick], [x, cy + tick], axis);
                    }
                }
                if let Some(cx) = centre_x {
                    p.seg([cx, r.y0], [cx, r.y1], axis);
                    for &y in &fys {
                        p.seg([cx - tick, y], [cx + tick, y], axis);
                    }
                }
                // the scope's rulers on the frame
                if look.hantek {
                    for &x in &fxs {
                        p.seg([x, r.y0], [x, r.y0 + tick], axis);
                        p.seg([x, r.y1 - tick], [x, r.y1], axis);
                    }
                    for &y in &fys {
                        p.seg([r.x0, y], [r.x0 + tick, y], axis);
                        p.seg([r.x1 - tick, y], [r.x1, y], axis);
                    }
                }
            }
        }
    }
}

fn frame_and_labels(p: &mut Painter, fig: &Figure, f: &Frame, y_ticks: &[(f64, String, Rgba)], tick_size: f32, axis_size: f32) {
    let (k, look) = (p.k, p.look);
    let r = f.plot;
    p.rect(r, None, Some(Pen::new((1.2 * k).max(0.8), look.axis)), 0.0);
    // time labels
    let xt: Vec<(f64, String)> = match fig.style {
        Style::Plot => axis_ticks(f.view.x0, f.view.x1, &fig.x_unit, (r.w() / (110.0 * k)).clamp(3.0, 14.0) as f64),
        Style::Scope => {
            let (step, anchor) = scope_x_grid(fig);
            let a = ((f.view.x0 - anchor) / step).ceil() as i64;
            let b = ((f.view.x1 - anchor) / step).floor() as i64;
            if b - a > 400 {
                Vec::new()
            } else {
                (a..=b)
                    .map(|i| {
                        let t = anchor + i as f64 * step;
                        let t = if t.abs() < step * 1e-6 { 0.0 } else { t };
                        (t, si(t, &fig.x_unit))
                    })
                    .collect()
            }
        }
    };
    // every other label when they would touch
    let widest = xt.iter().map(|(_, s)| fonts::width(s, tick_size, Font::Mono)).fold(0.0, f32::max);
    let gap = if xt.len() >= 2 { (f.px(xt[1].0) - f.px(xt[0].0)).abs() } else { f32::MAX };
    let every = if gap < widest + 10.0 * k { 2 } else { 1 };
    // when every other: the one at the trigger point (or zero) keeps its label
    let (step, anchor) = match fig.style {
        Style::Scope => scope_x_grid(fig),
        Style::Plot => (if xt.len() >= 2 { xt[1].0 - xt[0].0 } else { 1.0 }, 0.0),
    };
    let base = r.y1 + 8.0 * k + fonts::ascent(tick_size, Font::Mono);
    for (x, s) in &xt {
        if every == 2 && step > 0.0 && (((x - anchor) / step).round() as i64).rem_euclid(2) != 0 {
            continue;
        }
        let px = f.px(*x);
        let anchor = if px - r.x0 < widest / 2.0 {
            Anchor::Start
        } else if r.x1 - px < widest / 2.0 {
            Anchor::End
        } else {
            Anchor::Middle
        };
        p.text([px, base], s.clone(), tick_size, Font::Mono, look.muted, anchor);
    }
    // vertical labels
    let every = if y_ticks.len() > 1 && (f.py(y_ticks[0].0) - f.py(y_ticks[1].0)).abs() < tick_size * 1.3 { 2 } else { 1 };
    let flag_room = if fig.style == Style::Scope { 26.0 * k } else { 0.0 };
    for (i, (y, s, c)) in y_ticks.iter().enumerate() {
        if i % every != 0 {
            continue;
        }
        let py = f.py(*y);
        p.text_mid(r.x0 - 10.0 * k - flag_room, py, s.clone(), tick_size, Font::Mono, *c, Anchor::End);
        if fig.style == Style::Scope && py > r.y0 + 1.0 && py < r.y1 - 1.0 {
            // where the value is, when the trace's zero is between grid lines
            p.seg([r.x0, py], [r.x0 + 7.0 * k, py], Pen::new((1.4 * k).max(0.8), *c));
        }
    }
    if fig.style == Style::Plot {
        if !fig.x_label.is_empty() {
            let t = axis_title(&fig.x_label, &fig.x_unit);
            p.text([(r.x0 + r.x1) / 2.0, base + tick_size * 0.6 + axis_size * 1.2], t, axis_size, Font::Medium, look.muted, Anchor::Middle);
        }
        if !fig.y_label.is_empty() {
            let t = axis_title(&fig.y_label, &fig.y_unit);
            let lw = y_ticks.iter().map(|(_, s, _)| fonts::width(s, tick_size, Font::Mono)).fold(0.0, f32::max);
            let x = r.x0 - 10.0 * k - lw - axis_size * 0.6;
            p.text([x, (r.y0 + r.y1) / 2.0], t, axis_size, Font::Medium, look.muted, Anchor::Middle);
            if let Some(t) = p.last_text() {
                t.vertical = true;
            }
        }
    }
    // channel flags at each trace's zero
    if fig.style == Style::Scope {
        for (_, t) in fig.visible().collect::<Vec<_>>().into_iter().rev() {
            let y = f.py(t.offset.clamp(f.view.y0, f.view.y1));
            let c = look.trace(t);
            let tag = match t.role {
                Role::Ch1 => "1".to_string(),
                Role::Ch2 => "2".to_string(),
                Role::Math => "M".to_string(),
                Role::Other(_) => t.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
            };
            let (fw, fh) = (18.0 * k, 16.0 * k);
            let tip = r.x0 - 2.0 * k;
            let x0 = tip - fw - 6.0 * k;
            p.out.push(Prim::Poly { pts: vec![[x0, y - fh / 2.0], [tip - 6.0 * k, y - fh / 2.0], [tip, y], [tip - 6.0 * k, y + fh / 2.0], [x0, y + fh / 2.0]], fill: c });
            p.text_mid(x0 + fw / 2.0, y, tag, 12.0 * k, Font::MonoBold, look.ink_on(c), Anchor::Middle);
        }
    }
}

fn axis_title(label: &str, unit: &str) -> String {
    if unit.is_empty() || chart::uses_si(unit) && unit != "s" && unit != "V" && unit != "Hz" && unit != "A" { label.to_string() } else { format!("{label} ({unit})") }
}

fn cursor(p: &mut Painter, fig: &Figure, f: &Frame, i: usize, c: &Cursor) {
    let (k, look) = (p.k, p.look);
    let r = f.plot;
    let col = c.color.unwrap_or(look.cursor);
    let pen = Pen::new((1.3 * k).max(0.8), col).dashed(7.0 * k, 4.0 * k);
    let name = fig.cursor_name(i);
    let tag = |p: &mut Painter, x: f32, y: f32, anchor: Anchor| -> Bx {
        let s = 13.0 * k;
        let w = fonts::width(&name, s, Font::MonoBold) + 12.0 * k;
        let h = 20.0 * k;
        let x0 = match anchor {
            Anchor::Start => x,
            Anchor::Middle => x - w / 2.0,
            Anchor::End => x - w,
        };
        let b = Bx::new(x0, y, x0 + w, y + h);
        p.rect(b, Some(col), None, 3.0 * k);
        p.text_mid(b.center()[0], b.center()[1], name.clone(), s, Font::MonoBold, look.ink_on(col), Anchor::Middle);
        b
    };
    match c.axis {
        CursorAxis::X => {
            let x = f.px(c.at);
            p.seg([x, r.y0], [x, r.y1], pen);
            let b = tag(p, x, r.y0 + 2.0 * k, Anchor::Middle);
            // where it crosses the traces
            for (_, t) in fig.visible() {
                if let Some(v) = t.value_at(c.at) {
                    let at = [x, f.py(t.y_of(fig.style, v))];
                    let s = 4.5 * k;
                    if look.hantek {
                        p.rect(Bx::new(at[0] - s, at[1] - s, at[0] + s, at[1] + s), None, Some(Pen::new(1.2 * k, look.ink)), 0.0);
                    } else {
                        p.out.push(Prim::Ellipse { c: at, r: [s; 2], fill: Some(look.trace(t)), stroke: Some(Pen::new(1.5 * k, look.plot)) });
                    }
                }
            }
            p.hits.push(Hit { item: Item::Cursor(i), bx: Bx::new(x - 6.0 * k, r.y0, x + 6.0 * k, r.y1), seg: None });
            p.hits.push(Hit { item: Item::Cursor(i), bx: b, seg: None });
        }
        CursorAxis::Y => {
            let y = f.py(c.at);
            p.seg([r.x0, y], [r.x1, y], pen);
            let b = tag(p, r.x1 - 4.0 * k, y - 10.0 * k, Anchor::End);
            p.hits.push(Hit { item: Item::Cursor(i), bx: Bx::new(r.x0, y - 6.0 * k, r.x1, y + 6.0 * k), seg: None });
            p.hits.push(Hit { item: Item::Cursor(i), bx: b, seg: None });
        }
    }
}

fn dot(p: &mut Painter, fig: &Figure, f: &Frame, i: usize, d: &Dot) {
    let (k, look) = (p.k, p.look);
    let Some((x, y, v)) = fig.dot_point(d) else { return };
    let Some(t) = fig.traces.get(d.trace) else { return };
    let c = d.color.unwrap_or_else(|| look.trace(t));
    let at = f.at([x, y]);
    let r = 6.0 * k;
    p.out.push(Prim::Ellipse { c: at, r: [r + 2.5 * k; 2], fill: Some(look.plot.alpha(0.85)), stroke: None });
    p.out.push(Prim::Ellipse { c: at, r: [r; 2], fill: Some(c), stroke: Some(Pen::new(1.5 * k, look.ink_on(look.plot).mix(look.plot, 0.1))) });
    let mut bx = Bx::new(at[0] - r, at[1] - r, at[0] + r, at[1] + r);
    if d.label {
        let text = format!("{}  @ {}", chart::fmt_value(v, &t.unit, 4), chart::fmt_value(x, &fig.x_unit, 4));
        let s = 14.0 * k;
        let w = fonts::width(&text, s, Font::Mono) + 14.0 * k;
        let h = 24.0 * k;
        let right = at[0] + 12.0 * k + w < f.plot.x1;
        let up = at[1] - 12.0 * k - h > f.plot.y0;
        let x0 = if right { at[0] + 10.0 * k } else { at[0] - 10.0 * k - w };
        let y0 = if up { at[1] - 10.0 * k - h } else { at[1] + 10.0 * k };
        let b = Bx::new(x0, y0, x0 + w, y0 + h);
        p.rect(b, Some(look.panel), Some(Pen::new(1.2 * k, c)), look.radius * k);
        p.text_mid(b.x0 + 7.0 * k, b.center()[1], text, s, Font::Mono, look.ink, Anchor::Start);
        bx = Bx::new(bx.x0.min(b.x0), bx.y0.min(b.y0), bx.x1.max(b.x1), bx.y1.max(b.y1));
    }
    p.hits.push(Hit { item: Item::Dot(i), bx: bx.expand(3.0 * k), seg: None });
}

/// Where a note's text box goes and how large it is.
pub fn note_text_box(n: &Note, f: &Frame) -> Bx {
    let k = f.k;
    let size = n.size * k;
    let lines: Vec<&str> = n.text.lines().collect();
    let w = lines.iter().map(|l| fonts::width(l, size, Font::Medium)).fold(0.0, f32::max);
    let lh = size * 1.3;
    let h = lh * lines.len().max(1) as f32;
    let pad = if n.boxed { 8.0 * k } else { 0.0 };
    let a = f.at(n.a);
    match n.kind {
        NoteKind::Arrow => {
            // the text sits at the tail, on the side away from the head
            let b = f.at(n.b);
            let (bw, bh) = (w + 2.0 * pad, h + 2.0 * pad);
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let x0 = if dx.abs() >= dy.abs() * 0.5 { if dx >= 0.0 { a[0] - bw - 4.0 * k } else { a[0] + 4.0 * k } } else { a[0] - bw / 2.0 };
            let y0 = if dy.abs() > dx.abs() * 0.5 { if dy >= 0.0 { a[1] - bh - 4.0 * k } else { a[1] + 4.0 * k } } else { a[1] - bh / 2.0 };
            Bx::new(x0, y0, x0 + bw, y0 + bh)
        }
        NoteKind::Band => {
            let (x0, x1) = (f.px(n.a[0].min(n.b[0])), f.px(n.a[0].max(n.b[0])));
            let cx = (x0 + x1) / 2.0;
            // under the time cursors' flags
            let top = f.plot.y0 + 30.0 * k;
            Bx::new(cx - w / 2.0 - pad, top, cx + w / 2.0 + pad, top + h + 2.0 * pad)
        }
        _ => Bx::new(a[0], a[1], a[0] + w + 2.0 * pad, a[1] + h + 2.0 * pad),
    }
}

fn note_text(p: &mut Painter, n: &Note, f: &Frame, col: Rgba) -> Option<Bx> {
    if n.text.trim().is_empty() {
        return None;
    }
    let (k, look) = (p.k, p.look);
    let b = note_text_box(n, f);
    let size = n.size * k;
    if n.boxed {
        p.rect(b, Some(look.panel), Some(Pen::new(1.2 * k, col)), look.radius * k);
    }
    let pad = if n.boxed { 8.0 * k } else { 0.0 };
    let ink = if n.boxed || n.kind == NoteKind::Text && n.color.is_none() { look.ink } else { col };
    let ink = if n.kind == NoteKind::Text && !n.boxed { col } else { ink };
    for (i, line) in n.text.lines().enumerate() {
        let y = b.y0 + pad + size * 1.3 * i as f32 + size * 1.3 / 2.0;
        p.text_mid(b.x0 + pad, y, line, size, Font::Medium, ink, Anchor::Start);
    }
    Some(b)
}

fn note(p: &mut Painter, fig: &Figure, f: &Frame, i: usize, n: &Note) {
    let (k, look) = (p.k, p.look);
    let col = note_colour(n, look);
    let mut pen = Pen::new(n.width.max(0.3) * k, col);
    if n.dashed {
        pen = pen.dashed(8.0 * k, 5.0 * k);
    }
    let (a, b) = (f.at(n.a), f.at(n.b));
    let _ = fig;
    match n.kind {
        NoteKind::Text => {
            let bx = note_text(p, n, f, col).unwrap_or_else(|| Bx::new(a[0], a[1], a[0] + 20.0 * k, a[1] + 20.0 * k));
            p.hits.push(Hit { item: Item::Note(i), bx, seg: None });
        }
        NoteKind::Arrow | NoteKind::Line => {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = dx.hypot(dy).max(1e-3);
            let (ux, uy) = (dx / len, dy / len);
            let mut end = b;
            if n.kind == NoteKind::Arrow {
                let hl = (12.0 + 3.0 * n.width) * k;
                let hw = hl * 0.45;
                let base = [b[0] - ux * hl, b[1] - uy * hl];
                p.out.push(Prim::Poly { pts: vec![b, [base[0] - uy * hw, base[1] + ux * hw], [base[0] + uy * hw, base[1] - ux * hw]], fill: col });
                end = [b[0] - ux * hl * 0.8, b[1] - uy * hl * 0.8];
            }
            p.line(vec![a, end], pen);
            let tb = note_text(p, n, f, col);
            p.hits.push(Hit { item: Item::Note(i), bx: Bx::new(a[0], a[1], b[0], b[1]).expand(6.0 * k), seg: Some([a, b]) });
            if let Some(tb) = tb {
                p.hits.push(Hit { item: Item::Note(i), bx: tb, seg: None });
            }
        }
        NoteKind::Rect => {
            let r = Bx::new(a[0], a[1], b[0], b[1]);
            p.rect(r, n.fill.then(|| col.alpha(0.14)), Some(pen), 2.0 * k);
            let tb = note_text_under(p, n, f, col, r);
            p.hits.push(Hit { item: Item::Note(i), bx: r.expand(4.0 * k), seg: None });
            if let Some(tb) = tb {
                p.hits.push(Hit { item: Item::Note(i), bx: tb, seg: None });
            }
        }
        NoteKind::Ellipse => {
            let r = Bx::new(a[0], a[1], b[0], b[1]);
            p.out.push(Prim::Ellipse { c: r.center(), r: [r.w() / 2.0, r.h() / 2.0], fill: n.fill.then(|| col.alpha(0.14)), stroke: Some(pen) });
            let tb = note_text_under(p, n, f, col, r);
            p.hits.push(Hit { item: Item::Note(i), bx: r.expand(4.0 * k), seg: None });
            if let Some(tb) = tb {
                p.hits.push(Hit { item: Item::Note(i), bx: tb, seg: None });
            }
        }
        NoteKind::Band => {
            // the span went under the traces (band_body); its label goes over them
            if let Some(tb) = note_text(p, n, f, col) {
                p.hits.push(Hit { item: Item::Note(i), bx: tb, seg: None });
            }
        }
    }
}

fn note_colour(n: &Note, look: &Look) -> Rgba {
    n.color.unwrap_or(if n.kind == NoteKind::Band { look.highlight } else { look.note })
}

/// A highlighted span of time, under the traces.
fn band_body(p: &mut Painter, f: &Frame, i: usize, n: &Note) {
    let (k, col) = (p.k, note_colour(n, p.look));
    let (x0, x1) = (f.px(n.a[0].min(n.b[0])), f.px(n.a[0].max(n.b[0])));
    let r = Bx::new(x0, f.plot.y0, x1, f.plot.y1);
    p.rect(r, Some(col.alpha(0.13)), None, 0.0);
    let edge = Pen::new((1.2 * k).max(0.8), col.alpha(0.8)).dashed(6.0 * k, 4.0 * k);
    p.seg([x0, r.y0], [x0, r.y1], edge);
    p.seg([x1, r.y0], [x1, r.y1], edge);
    p.hits.push(Hit { item: Item::Note(i), bx: r, seg: None });
}

/// The label of a box or an ellipse, centred under it.
fn note_text_under(p: &mut Painter, n: &Note, f: &Frame, col: Rgba, r: Bx) -> Option<Bx> {
    if n.text.trim().is_empty() {
        return None;
    }
    let k = f.k;
    let tb = note_text_box(n, f);
    let moved = Note { a: [f.x_at(r.center()[0] - tb.w() / 2.0), f.y_at(r.y1 + 6.0 * k)], ..n.clone() };
    note_text(p, &Note { kind: NoteKind::Text, ..moved }, f, col)
}

/// The box of a group of lines in a corner of the plot.
fn corner_box(f: &Frame, place: Place, w: f32, h: f32) -> Bx {
    let m = 12.0 * f.k;
    let r = f.plot;
    let (x0, y0) = match place {
        Place::TopLeft => (r.x0 + m, r.y0 + m),
        Place::BottomLeft => (r.x0 + m, r.y1 - m - h),
        Place::BottomRight => (r.x1 - m - w, r.y1 - m - h),
        _ => (r.x1 - m - w, r.y0 + m),
    };
    Bx::new(x0, y0, x0 + w, y0 + h)
}

/// The legend's lines: the name (and the scale in scope style), the colour, dashed.
fn legend_entries(fig: &Figure, look: &Look) -> Vec<(String, Rgba, bool)> {
    fig.visible()
        .map(|(_, t)| {
            let scale = if fig.style == Style::Scope { format!("  {}/div", si(t.per_div, &t.unit)) } else { String::new() };
            (format!("{}{scale}", t.name), look.trace(t), t.dashed)
        })
        .collect()
}

const LEGEND_SAMPLE: f32 = 26.0;
const LEGEND_GAP: f32 = 10.0;

fn legend_size(fig: &Figure, look: &Look, k: f32) -> [f32; 2] {
    let entries = legend_entries(fig, look);
    let (size, row, pad) = (15.0 * k, 24.0 * k, 10.0 * k);
    let w = entries.iter().map(|(s, _, _)| (LEGEND_SAMPLE + LEGEND_GAP) * k + fonts::width(s, size, Font::Medium)).fold(0.0, f32::max) + 2.0 * pad;
    let h = row * entries.len() as f32 + 2.0 * pad - (row - size * 1.2);
    [w, h]
}

fn legend_entry(p: &mut Painter, x: f32, cy: f32, (s, c, dashed): &(String, Rgba, bool)) {
    let (k, look) = (p.k, p.look);
    let mut pen = Pen::new(3.0 * k, *c);
    if *dashed {
        pen = pen.dashed(6.0 * k, 4.0 * k);
    }
    p.seg([x, cy], [x + LEGEND_SAMPLE * k, cy], pen);
    p.text_mid(x + (LEGEND_SAMPLE + LEGEND_GAP) * k, cy, s.clone(), 15.0 * k, Font::Medium, look.ink, Anchor::Start);
}

/// The legend in a box: in a corner of the plot or beside it.
fn legend_box(p: &mut Painter, fig: &Figure, b: Bx) {
    let (k, look) = (p.k, p.look);
    let entries = legend_entries(fig, look);
    let (size, row, pad) = (15.0 * k, 24.0 * k, 10.0 * k);
    p.rect(b, Some(look.panel), Some(Pen::new(1.0 * k, look.panel_line)), look.radius * k);
    for (i, e) in entries.iter().enumerate() {
        legend_entry(p, b.x0 + pad, b.y0 + pad + size * 0.6 + row * i as f32, e);
    }
    p.hits.push(Hit { item: Item::Legend, bx: b, seg: None });
}

/// The legend on one line under the plot, centred.
fn legend_row(p: &mut Painter, fig: &Figure, f: &Frame, y: f32) {
    let k = p.k;
    let entries = legend_entries(fig, p.look);
    let widths: Vec<f32> = entries.iter().map(|(s, _, _)| (LEGEND_SAMPLE + LEGEND_GAP) * k + fonts::width(s, 15.0 * k, Font::Medium)).collect();
    let total: f32 = widths.iter().sum::<f32>() + 28.0 * k * entries.len().saturating_sub(1) as f32;
    let x0 = (f.plot.x0 + f.plot.x1) / 2.0 - total / 2.0;
    let mut x = x0;
    let cy = y + 15.0 * k;
    for (e, w) in entries.iter().zip(&widths) {
        legend_entry(p, x, cy, e);
        x += w + 28.0 * k;
    }
    p.hits.push(Hit { item: Item::Legend, bx: Bx::new(x0, y, x0 + total, y + 30.0 * k), seg: None });
}

/// Points every `step` pixels along a polyline: what a box laid over it would hide.
fn along(pts: &[[f32; 2]], step: f32, out: &mut Vec<[f32; 2]>) {
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / step).ceil().clamp(1.0, 2000.0) as usize;
        for i in 0..n {
            let t = i as f32 / n as f32;
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    if let Some(&last) = pts.last() {
        out.push(last);
    }
}

fn overlap(a: Bx, b: Bx) -> f32 {
    (a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0) * (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0)
}

/// The corner where a box of `size` hides the least: of the traces, and more so of the notes,
/// cursors, dots and other boxes. Ties go to the first of `order`.
#[allow(clippy::too_many_arguments)]
fn best_corner(fig: &Figure, f: &Frame, size: [f32; 2], order: [Place; 4], used: &[Place], crowd: &[[f32; 2]], hits: &[Hit]) -> Place {
    let k = f.k;
    let mut best = (f32::INFINITY, order[0]);
    for q in order.into_iter().filter(|q| !used.contains(q)) {
        let b = corner_box(f, q, size[0], size[1]).expand(8.0 * k);
        let traces = crowd.iter().filter(|c| b.contains(**c)).count() as f32;
        let marks: f32 = hits
            .iter()
            .map(|h| match h.item {
                // a highlighted span only minds its label
                Item::Note(i) if fig.notes.get(i).is_some_and(|n| n.kind == NoteKind::Band) => {
                    let n = &fig.notes[i];
                    if n.text.trim().is_empty() { 0.0 } else { overlap(b, note_text_box(n, f)) }
                }
                Item::Title => 0.0,
                _ => match h.seg {
                    Some([s0, s1]) => {
                        let mut on = Vec::new();
                        along(&[s0, s1], 3.0 * k, &mut on);
                        on.iter().filter(|c| b.contains(**c)).count() as f32 * 9.0 * k * k
                    }
                    None => overlap(b, h.bx),
                },
            })
            .sum();
        let cost = traces + marks / (3.0 * k * k);
        if cost < best.0 - 0.5 {
            best = (cost, q);
        }
    }
    best.1
}

const READOUT_SIZE: f32 = 14.0;
const READOUT_PAD: f32 = 9.0;
/// Height of a box's title row (the table's head, "Cursors").
const HEAD_H: f32 = 33.0;

/// The size of the cursor read-out; `titled` beside the plot, under a "Cursors" head.
fn readout_size(lines: &[String], k: f32, hantek: bool, titled: bool) -> [f32; 2] {
    if lines.is_empty() {
        return [0.0; 2];
    }
    let (size, pad) = (READOUT_SIZE * k, READOUT_PAD * k);
    let text_w = lines.iter().map(|l| fonts::width(l, size, Font::Mono)).fold(0.0, f32::max);
    let n = lines.len() as f32;
    if hantek {
        return [text_w + 2.0 * pad, 25.0 * k * n + 4.0 * k * (n - 1.0)];
    }
    let row = 21.0 * k;
    let body = row * n + 2.0 * pad - (row - size);
    if titled { [text_w + 29.0 * k, HEAD_H * k + body - pad * 0.4] } else { [text_w + 2.0 * pad, body] }
}

fn readout(p: &mut Painter, b: Bx, lines: &[String], titled: bool) {
    let (k, look) = (p.k, p.look);
    let (size, pad) = (READOUT_SIZE * k, READOUT_PAD * k);
    if look.hantek {
        // as on the scope: each line in a box of its own
        let (row, gap) = (25.0 * k, 4.0 * k);
        for (i, l) in lines.iter().enumerate() {
            let y = b.y0 + (row + gap) * i as f32;
            let r = Bx::new(b.x0, y, b.x1, y + row);
            p.rect(r, Some(look.panel), None, 5.0 * k);
            p.text_mid(r.x0 + pad, r.center()[1], l.clone(), size, Font::Mono, look.ink, Anchor::Start);
        }
        p.hits.push(Hit { item: Item::Readout, bx: b, seg: None });
        return;
    }
    let row = 21.0 * k;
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
        p.text_mid(x, top + size / 2.0 + row * i as f32, l.clone(), size, Font::Mono, look.ink, Anchor::Start);
    }
    p.hits.push(Hit { item: Item::Readout, bx: b, seg: None });
}

/// Column widths of the table: name, value, then the statistics.
fn table_columns(fig: &Figure, k: f32) -> Vec<f32> {
    let size = 14.5 * k;
    let head = ["Measurement", "Value", "Mean", "Min", "Max"];
    let n = if fig.table_stats && fig.table.iter().any(|r| !r.stats.is_empty()) { 5 } else { 2 };
    (0..n)
        .map(|c| {
            let font = if c == 0 { Font::Medium } else { Font::Mono };
            let cells = fig.table.iter().map(|r| match c {
                0 => fonts::width(&r.name, size, font) + 16.0 * k,
                1 => fonts::width(&r.value, size, Font::MonoBold),
                _ => r.stats.get(c - 2).map_or(0.0, |s| fonts::width(s, size, font)),
            });
            cells.fold(fonts::width(head[c], 12.5 * k, Font::Medium), f32::max) + 18.0 * k
        })
        .collect()
}

fn table_width(fig: &Figure, k: f32) -> f32 {
    table_columns(fig, k).iter().sum::<f32>() + 16.0 * k
}

fn table_height(fig: &Figure, k: f32) -> f32 {
    27.0 * k * (fig.table.len() + 1) as f32 + 12.0 * k
}

/// The measurement table in box `b`; a wider box gives the room to the names.
fn table(p: &mut Painter, fig: &Figure, b: Bx) {
    let (k, look) = (p.k, p.look);
    let mut cols = table_columns(fig, k);
    if let Some(c) = cols.first_mut() {
        *c += (b.w() - table_width(fig, k)).max(0.0);
    }
    let row = 27.0 * k;
    let size = 14.5 * k;
    p.rect(b, Some(look.panel), Some(Pen::new(1.0 * k, look.panel_line)), look.radius * k);
    let head = ["Measurement", "Value", "Mean", "Min", "Max"];
    let mut x = b.x0 + 8.0 * k;
    let hy = b.y0 + 6.0 * k + row / 2.0;
    for (c, cw) in cols.iter().enumerate() {
        let (tx, anchor) = if c == 0 { (x + 9.0 * k, Anchor::Start) } else { (x + cw - 9.0 * k, Anchor::End) };
        p.text_mid(tx, hy, head[c], 12.5 * k, Font::Medium, look.muted, anchor);
        x += cw;
    }
    p.seg([b.x0 + 8.0 * k, b.y0 + 6.0 * k + row], [b.x1 - 8.0 * k, b.y0 + 6.0 * k + row], Pen::new(1.0 * k, look.panel_line));
    for (i, r) in fig.table.iter().enumerate() {
        let cy = b.y0 + 6.0 * k + row * (i + 1) as f32 + row / 2.0;
        let mut x = b.x0 + 8.0 * k;
        let c = r.role.map_or(look.muted, |role| look.role(role));
        p.rect(Bx::new(x + 2.0 * k, cy - 7.0 * k, x + 5.0 * k, cy + 7.0 * k), Some(c), None, 1.5 * k);
        for (j, cw) in cols.iter().enumerate() {
            match j {
                0 => {
                    p.text_mid(x + 13.0 * k, cy, r.name.clone(), size, Font::Medium, look.ink, Anchor::Start);
                }
                1 => {
                    p.text_mid(x + cw - 9.0 * k, cy, r.value.clone(), size, Font::MonoBold, look.ink, Anchor::End);
                }
                _ => {
                    if let Some(s) = r.stats.get(j - 2) {
                        p.text_mid(x + cw - 9.0 * k, cy, s.clone(), size, Font::Mono, look.muted, Anchor::End);
                    }
                }
            }
            x += cw;
        }
    }
    p.hits.push(Hit { item: Item::Table, bx: b, seg: None });
}

fn info_line(p: &mut Painter, fig: &Figure, y: f32, h: f32, x0: f32, x1: f32) {
    let (k, look) = (p.k, p.look);
    let size = 14.0 * k;
    let mut x = x0;
    for it in &fig.info {
        let c = it.role.map_or(look.ink, |r| look.role(r));
        let tag_w = fonts::width(&it.tag, size, Font::MonoBold) + 12.0 * k;
        let text_w = fonts::width(&it.text, size, Font::Mono);
        if look.hantek {
            // a solid box: the tag on the left, the text on the right
            let w = (tag_w + text_w + 28.0 * k).max(150.0 * k);
            if x + w > x1 {
                break;
            }
            let b = Bx::new(x, y, x + w, y + h);
            let fill = if it.role.is_some() { c } else { Rgba::rgb(0xa8a6a1) };
            p.rect(b, Some(fill), None, 2.0 * k);
            let ink = look.ink_on(fill);
            p.text_mid(b.x0 + 8.0 * k, b.center()[1], it.tag.clone(), 17.0 * k, Font::Bold, ink, Anchor::Start);
            p.text_mid(b.x1 - 8.0 * k, b.center()[1], it.text.clone(), size, Font::Medium, ink, Anchor::End);
            x = b.x1 + 8.0 * k;
        } else {
            let w = tag_w + 8.0 * k + text_w;
            if x + w > x1 {
                break;
            }
            let tb = Bx::new(x, y + h / 2.0 - 10.0 * k, x + tag_w, y + h / 2.0 + 10.0 * k);
            p.rect(tb, Some(c), None, 4.0 * k);
            p.text_mid(tb.center()[0], tb.center()[1], it.tag.clone(), size, Font::MonoBold, look.ink_on(c), Anchor::Middle);
            p.text_mid(tb.x1 + 8.0 * k, tb.center()[1], it.text.clone(), size, Font::Mono, if it.role.is_some() { c } else { look.ink }, Anchor::Start);
            x += w + 22.0 * k;
        }
    }
    let _ = fig;
}

// --- files -------------------------------------------------------------------------------------

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn fill_attr(c: Rgba) -> String {
    if c.3 == 255 { format!(r#"fill="{}""#, c.hex()) } else { format!(r#"fill="{}" fill-opacity="{:.3}""#, c.hex(), c.opacity()) }
}

fn stroke_attr(p: &Pen) -> String {
    let mut s = format!(r#"stroke="{}" stroke-width="{:.2}""#, p.color.hex(), p.width);
    if p.color.3 != 255 {
        let _ = write!(s, r#" stroke-opacity="{:.3}""#, p.color.opacity());
    }
    if let Some([d, g]) = p.dash {
        let _ = write!(s, r#" stroke-dasharray="{d:.2} {g:.2}""#);
    }
    s
}

/// The figure as an SVG document.
pub fn svg(scene: &Scene) -> String {
    let c = scene.frame.canvas;
    let mut s = String::with_capacity(64 * 1024);
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#,
        w = c.w().round(),
        h = c.h().round()
    );
    let mut clips = 0;
    let mut open = false;
    for prim in &scene.prims {
        match prim {
            Prim::Rect { r, fill, stroke, radius } => {
                let f = fill.map_or(r#"fill="none""#.to_string(), fill_attr);
                let st = stroke.as_ref().map(stroke_attr).unwrap_or_default();
                let _ = writeln!(s, r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{radius:.2}" {f} {st}/>"#, r.x0, r.y0, r.w(), r.h());
            }
            Prim::Line { pts, pen } => {
                let mut d = String::with_capacity(pts.len() * 14);
                for (i, q) in pts.iter().enumerate() {
                    let _ = write!(d, "{}{:.2} {:.2}", if i == 0 { "M" } else { "L" }, q[0], q[1]);
                }
                let _ = writeln!(s, r#"<path d="{d}" fill="none" {} stroke-linejoin="round" stroke-linecap="round"/>"#, stroke_attr(pen));
            }
            Prim::Poly { pts, fill } => {
                let points: Vec<String> = pts.iter().map(|q| format!("{:.2},{:.2}", q[0], q[1])).collect();
                let _ = writeln!(s, r#"<polygon points="{}" {}/>"#, points.join(" "), fill_attr(*fill));
            }
            Prim::Ellipse { c, r, fill, stroke } => {
                let f = fill.map_or(r#"fill="none""#.to_string(), fill_attr);
                let st = stroke.as_ref().map(stroke_attr).unwrap_or_default();
                let _ = writeln!(s, r#"<ellipse cx="{:.2}" cy="{:.2}" rx="{:.2}" ry="{:.2}" {f} {st}/>"#, c[0], c[1], r[0], r[1]);
            }
            Prim::Dots { pts, size, color } => {
                if pts.is_empty() {
                    continue;
                }
                let mut d = String::with_capacity(pts.len() * 24);
                for q in pts {
                    let _ = write!(d, "M{:.2} {:.2}h{size:.2}v{size:.2}h-{size:.2}z", q[0] - size / 2.0, q[1] - size / 2.0);
                }
                let _ = writeln!(s, r#"<path d="{d}" {}/>"#, fill_attr(*color));
            }
            Prim::Text(t) => {
                let anchor = match t.anchor {
                    Anchor::Start => "start",
                    Anchor::Middle => "middle",
                    Anchor::End => "end",
                };
                let mut transform = String::new();
                if t.vertical {
                    transform = format!(r#" transform="rotate(-90 {:.2} {:.2})""#, t.at[0], t.at[1]);
                } else if t.italic {
                    // slant around the baseline point
                    transform =
                        format!(r#" transform="translate({x:.2} {y:.2}) skewX(-12) translate({nx:.2} {ny:.2})""#, x = t.at[0], y = t.at[1], nx = -t.at[0], ny = -t.at[1]);
                }
                // characters the font lacks go in runs of their own font, each placed by hand (a
                // run with its own x is shaped alone; otherwise resvg would draw the whole line in
                // the font that has them all)
                let runs = fonts::runs(&t.text, t.font);
                let (anchor, body) = if runs.len() <= 1 {
                    (anchor, esc(&t.text))
                } else {
                    let total: f32 = runs.iter().map(|(f, s)| fonts::width(s, t.size, *f)).sum();
                    let mut x = match t.anchor {
                        Anchor::Start => t.at[0],
                        Anchor::Middle => t.at[0] - total / 2.0,
                        Anchor::End => t.at[0] - total,
                    };
                    let mut body = String::new();
                    for (f, run) in &runs {
                        let _ = write!(body, r#"<tspan x="{x:.2}" font-family="{}" font-weight="{}">{}</tspan>"#, f.family(), f.weight(), esc(run));
                        x += fonts::width(run, t.size, *f);
                    }
                    ("start", body)
                };
                let text = format!(
                    r#"<text x="{:.2}" y="{:.2}" font-family="{}" font-size="{:.2}" font-weight="{}" {} text-anchor="{anchor}"{transform} xml:space="preserve">{body}</text>"#,
                    t.at[0],
                    t.at[1],
                    t.font.family(),
                    t.size,
                    t.font.weight(),
                    fill_attr(t.color),
                );
                match &t.link {
                    Some(url) => {
                        let _ = writeln!(s, r#"<a xlink:href="{}" href="{}">{text}</a>"#, esc(url), esc(url));
                    }
                    None => {
                        let _ = writeln!(s, "{text}");
                    }
                }
            }
            Prim::Clip(Some(r)) => {
                if open {
                    s.push_str("</g>\n");
                }
                clips += 1;
                let _ = writeln!(
                    s,
                    r#"<clipPath id="clip{clips}"><rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}"/></clipPath><g clip-path="url(#clip{clips})">"#,
                    r.x0,
                    r.y0,
                    r.w(),
                    r.h()
                );
                open = true;
            }
            Prim::Clip(None) => {
                if open {
                    s.push_str("</g>\n");
                    open = false;
                }
            }
        }
    }
    if open {
        s.push_str("</g>\n");
    }
    s.push_str("</svg>\n");
    s
}

static FONTDB: LazyLock<resvg::usvg::FontdbResolver> = LazyLock::new(|| {
    resvg::usvg::FontdbResolver::new(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        for f in Font::ALL {
            db.load_font_data(f.data().to_vec());
        }
        db.set_sans_serif_family("Geist");
        db.set_monospace_family("JetBrains Mono");
        db
    })
});

/// Renders the SVG of a figure at `scale` x its size with the bundled fonts: RGBA pixels, width,
/// height.
pub fn png(svg: &str, scale: f32) -> Result<(Vec<u8>, u32, u32), String> {
    let resolvers = resvg::usvg::Resolvers { font: &*FONTDB, ..Default::default() };
    let opt = resvg::usvg::Options { font_family: "Geist".into(), ..Default::default() };
    let tree = resvg::usvg::Tree::from_str(svg, &opt, &resolvers).map_err(|e| e.to_string())?;
    let size = tree.size();
    let w = (size.width() * scale).round().max(1.0) as u32;
    let h = (size.height() * scale).round().max(1.0) as u32;
    if (w as u64) * (h as u64) > 150_000_000 {
        return Err("the image would be too large".into());
    }
    let mut pm = resvg::tiny_skia::Pixmap::new(w, h).ok_or("the image would be too large")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pm.as_mut());
    Ok((pm.data().to_vec(), w, h))
}

// --- bands around other images -------------------------------------------------------------------

/// The title band and the signature of an image that is not a figure (a screenshot, a graph),
/// each a scene as wide as the image.
pub struct Bands {
    pub top: Option<Scene>,
    pub bottom: Option<Scene>,
}

impl Bands {
    /// Bands `w` units wide in the style of `look`, drawn at `k` (1: as on a 1600-pixel-wide
    /// figure); `source` goes at the right of the title band.
    pub fn new(look: &Look, w: f32, k: f32, source: &str, top: bool, bottom: bool) -> Bands {
        let w = w.round().max(1.0);
        let scene = |h: f32, draw: &dyn Fn(&mut Painter)| -> Scene {
            let mut p = Painter { look, k, out: Vec::new(), hits: Vec::new() };
            let canvas = Bx::new(0.0, 0.0, w, h);
            p.rect(canvas, Some(look.page), None, 0.0);
            draw(&mut p);
            Scene { frame: Frame { canvas, plot: canvas, view: View::default(), k }, prims: p.out, hits: p.hits }
        };
        let fh = (FOOTER_H * k).round();
        Bands {
            top: top.then(|| {
                scene((HEADER_H * k).round(), &|p| {
                    header(p, source, w);
                })
            }),
            bottom: bottom.then(|| {
                scene(fh, &|p| {
                    footer(p, w, fh);
                })
            }),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.top.is_none() && self.bottom.is_none()
    }

    /// Heights of the title band and the signature (0 when off).
    pub fn heights(&self) -> (f32, f32) {
        let h = |s: &Option<Scene>| s.as_ref().map_or(0.0, |s| s.frame.canvas.h());
        (h(&self.top), h(&self.bottom))
    }

    fn width(&self) -> f32 {
        self.top.as_ref().or(self.bottom.as_ref()).map_or(0.0, |s| s.frame.canvas.w())
    }

    /// An SVG document `h` units high, as wide as the bands, between them.
    pub fn around_svg(&self, inner: &str, h: f32) -> String {
        if self.is_empty() {
            return inner.to_string();
        }
        let (ht, hb) = self.heights();
        let (w, total) = (self.width(), ht + h.round() + hb);
        let mut s = String::with_capacity(inner.len() + 16 * 1024);
        let _ =
            writeln!(s, r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{total}" viewBox="0 0 {w} {total}">"#);
        if let Some(t) = &self.top {
            s.push_str(&svg(t));
        }
        // an XML declaration may only start a document
        let inner = match inner.trim_start().strip_prefix("<?xml") {
            Some(rest) => rest.split_once("?>").map_or(inner, |(_, body)| body),
            None => inner,
        };
        let _ = writeln!(s, r#"<g transform="translate(0 {ht})">"#);
        s.push_str(inner.trim());
        s.push_str("\n</g>\n");
        if let Some(b) = &self.bottom {
            let _ = writeln!(s, r#"<g transform="translate(0 {})">"#, ht + h.round());
            s.push_str(&svg(b));
            s.push_str("</g>\n");
        }
        s.push_str("</svg>\n");
        s
    }

    /// Pixels (RGBA, `w` x `h`, rendered at `scale` x the bands' units) between the bands.
    pub fn around_pixels(&self, rgba: &[u8], w: u32, h: u32, scale: f32) -> Result<(Vec<u8>, u32, u32), String> {
        if self.is_empty() || w == 0 {
            return Ok((rgba.to_vec(), w, h));
        }
        let band = |s: &Option<Scene>| s.as_ref().map(|s| png(&svg(s), scale)).transpose();
        let (top, bottom) = (band(&self.top)?, band(&self.bottom)?);
        let rows = |b: &Option<(Vec<u8>, u32, u32)>| b.as_ref().map_or(0, |b| b.2);
        let total = rows(&top) + h + rows(&bottom);
        let mut out = Vec::with_capacity(w as usize * total as usize * 4);
        // a band a pixel narrower or wider than the image (rounding): cut, or widen with its
        // last column
        let mut put = |px: &[u8], pw: u32, ph: u32| {
            let (pw, w) = (pw as usize, w as usize);
            for y in 0..ph as usize {
                let row = &px[y * pw * 4..(y + 1) * pw * 4];
                let n = pw.min(w);
                out.extend_from_slice(&row[..n * 4]);
                for _ in n..w {
                    out.extend_from_slice(&row[(pw - 1) * 4..pw * 4]);
                }
            }
        };
        if let Some((px, pw, ph)) = &top {
            put(px, *pw, *ph);
        }
        put(rgba, w, h);
        if let Some((px, pw, ph)) = &bottom {
            put(px, *pw, *ph);
        }
        Ok((out, w, total))
    }
}

/// Reads a saved figure.
pub fn read(text: &str) -> Result<Figure, String> {
    ron::from_str(text).map_err(|e| e.to_string())
}

/// A figure as the text of a `.husbbfig` file.
pub fn write(fig: &Figure) -> Result<String, String> {
    ron::ser::to_string_pretty(fig, ron::ser::PrettyConfig::new().compact_arrays(true)).map_err(|e| e.to_string())
}

/// A figure of the columns of a table (a CSV file): the first column across, the others as
/// traces, on plain axes.
pub fn from_columns(names: &[String], cols: &[Vec<f64>], title: &str) -> Option<Figure> {
    let (xs, rest) = cols.split_first()?;
    if rest.is_empty() || xs.len() < 2 {
        return None;
    }
    let (x_label, x_unit) = split_unit(names.first().map_or("x", String::as_str));
    let x_label = match x_label.to_ascii_lowercase().as_str() {
        "time" => "Time".to_string(),
        // a measurement log's seconds since it started
        "elapsed" => "Elapsed time".to_string(),
        _ => x_label,
    };
    // ms, µs, mV...: in the base unit, so the labels get their prefixes as anywhere else
    let (kx, x_unit) = base_unit(&x_unit);
    let mut order: Vec<usize> = (0..xs.len()).filter(|&i| xs[i].is_finite()).collect();
    order.sort_by(|&a, &b| xs[a].total_cmp(&xs[b]));
    let x: Vec<f64> = order.iter().map(|&i| xs[i] * kx).collect();
    let mut fig = Figure { title: title.to_string(), style: Style::Plot, x_label, x_unit: x_unit.clone(), x_per_div: 0.0, grid: Grid::Lines, ..Figure::default() };
    let mut units = Vec::new();
    let mut others = 0u8;
    for (name, col) in names.iter().skip(1).zip(rest) {
        let (label, unit) = split_unit(name);
        let (ky, unit) = base_unit(&unit);
        // HUSBB's own columns (ch1_V, ch2_V, math_V) keep the channel colours
        let role = match label.to_ascii_lowercase().as_str() {
            "ch1" => Role::Ch1,
            "ch2" => Role::Ch2,
            "math" => Role::Math,
            _ => {
                others += 1;
                Role::Other(others - 1)
            }
        };
        let label = if matches!(role, Role::Other(_)) { label } else { label.to_ascii_uppercase() };
        let y: Vec<f64> = order.iter().map(|&i| col.get(i).map_or(f64::NAN, |v| v * ky)).collect();
        units.push(unit.clone());
        fig.traces.push(Trace { name: label, unit, role, data: Arc::new(Samples { x: x.clone(), y }), ..Trace::default() });
    }
    let unit = units.first().cloned().unwrap_or_default();
    let same = units.iter().all(|u| *u == unit);
    if !same {
        // several quantities (a measurement log): those of the first one's unit on its axis, the
        // others a click away in the list of traces
        for t in &mut fig.traces {
            t.visible = t.unit == unit;
        }
    }
    let shown: Vec<&str> = fig.traces.iter().filter(|t| t.visible).map(|t| t.name.as_str()).collect();
    // "Frequency CH1" and "Frequency CH2" are frequencies
    let first_word = |n: &str| n.split_whitespace().next().unwrap_or("").to_string();
    fig.y_label = match shown.as_slice() {
        _ if unit == "V" => "Voltage".into(),
        [one] if !same => one.to_string(),
        [a, rest @ ..] if !same && rest.iter().all(|n| first_word(n) == first_word(a)) && !first_word(a).is_empty() => first_word(a),
        _ => "Value".into(),
    };
    fig.y_unit = unit;
    // a waveform in volts against time reads best as on the scope: one band per trace
    if same && x_unit == "s" && fig.y_unit == "V" {
        fig.style = Style::Scope;
        fig.grid = Grid::Dotted;
        let span = x.last().copied().unwrap_or(0.0) - x.first().copied().unwrap_or(0.0);
        fig.x_per_div = if span > 0.0 { ceil_125(span / 12.0) } else { 0.0 };
        stack(&mut fig);
    }
    fig.fit();
    Some(fig)
}

/// Scales and places the traces of a scope-style figure one above the other, each on a round
/// number of volts per division.
pub fn stack(fig: &mut Figure) {
    let n = fig.traces.len().max(1) as f64;
    let band = 8.0 / n;
    for (k, t) in fig.traces.iter_mut().enumerate() {
        let (lo, hi) = t.data.y.iter().filter(|v| v.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
        let (lo, hi) = if lo.is_finite() { (lo, hi) } else { (-1.0, 1.0) };
        let span = (hi - lo).max(hi.abs().max(lo.abs()) * 1e-3).max(1e-12);
        t.per_div = ceil_125(span / (band * 0.8));
        let centre = 4.0 - band * (k as f64 + 0.5);
        // a round position, a fifth of a division
        t.offset = ((centre - (lo + hi) / 2.0 / t.per_div) * 5.0).round() / 5.0;
    }
}

/// The factor that takes a column named with a prefixed unit ("time_ms", "CH1 (mV)") to its base
/// unit; 1 without a unit.
pub(crate) fn column_scale(name: &str) -> f64 {
    base_unit(&split_unit(name).1).0
}

/// A unit with an SI prefix as its factor and base unit: "ms" -> (1e-3, "s").
fn base_unit(unit: &str) -> (f64, String) {
    let k = match unit {
        "ms" | "mV" | "mA" | "mW" => 1e-3,
        "us" | "\u{b5}s" | "\u{3bc}s" | "uV" | "\u{b5}V" | "uA" | "\u{b5}A" => 1e-6,
        "ns" => 1e-9,
        "kHz" | "kV" => 1e3,
        "MHz" => 1e6,
        _ => return (1.0, unit.to_string()),
    };
    let base: String = unit.chars().skip(1).collect();
    (k, base)
}

/// "CH1 (V)" -> ("CH1", "V"); "Time [s]" -> ("Time", "s").
fn split_unit(name: &str) -> (String, String) {
    let name = name.trim();
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some(stripped) = name.strip_suffix(close)
            && let Some(i) = stripped.rfind(open)
        {
            return (stripped[..i].trim().to_string(), stripped[i + 1..].trim().to_string());
        }
    }
    // HUSBB's own CSV: time_s, ch1_V
    if let Some((base, unit)) = name.rsplit_once('_')
        && !base.is_empty()
        && matches!(unit, "s" | "ms" | "us" | "ns" | "V" | "mV" | "A" | "mA" | "Hz" | "kHz" | "MHz" | "dB" | "dBV" | "W" | "%" | "deg" | "V2")
    {
        return (base.to_string(), unit.to_string());
    }
    (name.to_string(), String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_figure() -> Figure {
        let n = 2000;
        let x: Vec<f64> = (0..n).map(|i| -1e-3 + i as f64 * 1e-6).collect();
        let y1: Vec<f64> = x.iter().map(|t| 2.0 * (t * 2.0 * std::f64::consts::PI * 1e3).sin()).collect();
        let y2: Vec<f64> = x.iter().map(|t| if (t * 1e3).rem_euclid(1.0) < 0.5 { 3.3 } else { 0.0 }).collect();
        let mut fig = Figure { title: "Test".into(), x_per_div: 200e-6, ..Figure::default() };
        fig.traces.push(Trace { name: "CH1".into(), role: Role::Ch1, per_div: 1.0, offset: 1.0, data: Arc::new(Samples { x: x.clone(), y: y1 }), ..Trace::default() });
        fig.traces.push(Trace { name: "CH2".into(), role: Role::Ch2, per_div: 2.0, offset: -2.0, data: Arc::new(Samples { x, y: y2 }), ..Trace::default() });
        fig.fit();
        fig
    }

    #[test]
    fn values_and_extremes_on_a_trace() {
        let fig = sine_figure();
        let t = &fig.traces[0];
        assert!((t.value_at(0.25e-3).unwrap() - 2.0).abs() < 1e-3);
        assert!(t.value_at(5.0).is_none());
        let (x, v) = t.extreme(-1e-3, 0.0, true).unwrap();
        assert!((v - 2.0).abs() < 1e-3 && (x + 0.75e-3).abs() < 2e-6, "{x} {v}");
        let (_, v) = t.extreme(-1e-3, 0.0, false).unwrap();
        assert!((v + 2.0).abs() < 1e-3);
        // scope style: 2 V at 1 V/div, zero one division up
        assert_eq!(t.y_of(Style::Scope, 2.0), 3.0);
        assert_eq!(t.value_of(Style::Scope, 3.0), 2.0);
    }

    #[test]
    fn decimation_keeps_the_peaks() {
        let fig = sine_figure();
        let t = &fig.traces[0];
        let pts = decimate(t, fig.view.x0, fig.view.x1, 100);
        assert!(pts.len() <= 400 && pts.len() > 100, "{}", pts.len());
        let hi = pts.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        let lo = pts.iter().map(|p| p.1).fold(f64::MAX, f64::min);
        assert!((hi - 2.0).abs() < 1e-3 && (lo + 2.0).abs() < 1e-3);
        assert!(pts.windows(2).all(|w| w[0].0 <= w[1].0));
    }

    #[test]
    fn cursor_readout() {
        let mut fig = sine_figure();
        fig.cursors.push(Cursor { axis: CursorAxis::X, at: 0.0, ..Cursor::default() });
        fig.cursors.push(Cursor { axis: CursorAxis::X, at: 0.5e-3, ..Cursor::default() });
        fig.cursors.push(Cursor { axis: CursorAxis::Y, at: 3.0, trace: 0, ..Cursor::default() });
        fig.cursors.push(Cursor { axis: CursorAxis::Y, at: 1.0, trace: 0, ..Cursor::default() });
        assert_eq!(fig.cursor_name(1), "B");
        assert_eq!(fig.cursor_name(3), "B");
        let lines = fig.readout_lines();
        assert!(lines[0].starts_with("AX = 0s"), "{lines:?}");
        assert!(lines.iter().any(|l| l == "BX-AX = 500.0µs"), "{lines:?}");
        assert!(lines.iter().any(|l| l == "1/|dX| = 2.000kHz"), "{lines:?}");
        assert!(lines.iter().any(|l| l == "AY = 2.000V"), "{lines:?}");
        assert!(lines.iter().any(|l| l == "BY-AY = -2.000V"), "{lines:?}");
    }

    #[test]
    fn renders_to_svg_and_png() {
        let mut fig = sine_figure();
        fig.source = "DSO2D15 test".into();
        fig.cursors.push(Cursor { axis: CursorAxis::X, at: 0.1e-3, ..Cursor::default() });
        fig.dots.push(Dot { trace: 0, x: 0.25e-3, label: true, ..Dot::default() });
        fig.notes.push(Note { kind: NoteKind::Arrow, a: [-0.5e-3, 3.0], b: [0.25e-3, 3.0], text: "peak".into(), ..Note::default() });
        fig.notes.push(Note { kind: NoteKind::Band, a: [0.6e-3, 0.0], b: [0.8e-3, 0.0], text: "fall".into(), ..Note::default() });
        fig.table.push(Row { name: "Frequency".into(), value: "1.000kHz".into(), stats: vec!["1kHz".into(), "999Hz".into(), "1.001kHz".into()], role: Some(Role::Ch1) });
        fig.info.push(Info { tag: "1".into(), text: "1V/div DC".into(), role: Some(Role::Ch1) });
        for look in [Look::light(), Look { hantek: true, band_style: BandStyle::Hantek, ..Look::light() }] {
            let scene = render(&fig, &look);
            let f = scene.frame;
            assert!(f.plot.w() > 600.0 && f.plot.h() > 300.0, "{:?}", f.plot);
            // the mapping goes both ways
            assert!((f.x_at(f.px(1e-4)) - 1e-4).abs() < 1e-9);
            assert!((f.y_at(f.py(1.5)) - 1.5).abs() < 1e-6);
            assert!(scene.hits.iter().any(|h| h.item == Item::Dot(0)));
            assert!(scene.hits.iter().any(|h| h.item == Item::Note(0) && h.seg.is_some()));
            assert!(scene.hits.iter().any(|h| h.item == Item::Table));
            let s = svg(&scene);
            assert!(s.starts_with("<svg") && s.trim_end().ends_with("</svg>"));
            for text in [BRAND, BRAND_LONG, AUTHOR, LINK, "Test", "peak", "Frequency", "DSO2D15 test"] {
                assert!(s.contains(text), "{text} missing");
            }
            assert!(s.contains(URL));
            let (px, w, h) = png(&s, 0.5).unwrap();
            assert_eq!((w, h), (800, 450));
            assert_eq!(px.len(), (w * h * 4) as usize);
        }
        // the bands can be turned off
        fig.header = false;
        fig.footer = false;
        let s = svg(&render(&fig, &Look::light()));
        assert!(!s.contains(BRAND_LONG) && !s.contains(LINK));
    }

    #[test]
    fn style_switch_keeps_notes_on_the_waveform() {
        let mut fig = sine_figure();
        fig.notes.push(Note { kind: NoteKind::Text, a: [0.0, 3.0], ..Note::default() });
        fig.set_style(Style::Plot);
        // 3 divisions with zero one division up at 1 V/div: 2 V
        assert!((fig.notes[0].a[1] - 2.0).abs() < 1e-9);
        assert!(fig.view.y0 < -2.0 && fig.view.y1 > 3.3);
        fig.set_style(Style::Scope);
        assert!((fig.notes[0].a[1] - 3.0).abs() < 1e-9);
        assert_eq!((fig.view.y0, fig.view.y1), (-4.0, 4.0));
    }

    #[test]
    fn saved_and_read_back() {
        let mut fig = sine_figure();
        fig.notes.push(Note { kind: NoteKind::Text, text: "a \"quoted\" note".into(), color: Some(Rgba::rgb(0x123456)), ..Note::default() });
        let text = write(&fig).unwrap();
        let back = read(&text).unwrap();
        assert_eq!(back.traces.len(), 2);
        assert_eq!(back.traces[1].data.y.len(), 2000);
        assert_eq!(back.notes[0].text, "a \"quoted\" note");
        assert_eq!(back.notes[0].color, Some(Rgba::rgb(0x123456)));
        // a file from an older version, with fields missing, still opens
        let old = read("(title: \"old\", traces: [])").unwrap();
        assert_eq!(old.title, "old");
        assert!(old.header && old.footer);
    }

    #[test]
    fn columns_make_a_plot() {
        let names = vec!["Frequency (Hz)".to_string(), "Gain (dB)".to_string(), "Phase (°)".to_string()];
        let cols = vec![vec![1000.0, 10.0, 100.0], vec![-3.0, 0.0, -0.1], vec![-45.0, -0.6, -5.7]];
        let fig = from_columns(&names, &cols, "Bode").unwrap();
        assert_eq!(fig.style, Style::Plot);
        assert_eq!(fig.x_unit, "Hz");
        assert_eq!(fig.traces.len(), 2);
        // sorted by the first column
        assert_eq!(fig.traces[0].data.x, vec![10.0, 100.0, 1000.0]);
        assert_eq!(fig.traces[0].data.y, vec![0.0, -0.1, -3.0]);
        assert_eq!(fig.traces[0].unit, "dB");
        // two quantities: the first on its own axis, the phase a click away
        assert_eq!((fig.y_label.as_str(), fig.y_unit.as_str()), ("Gain", "dB"));
        assert!(fig.traces[0].visible && !fig.traces[1].visible);
        assert_eq!(split_unit("Time [s]"), ("Time".to_string(), "s".to_string()));
    }

    #[test]
    fn curves_between_the_samples() {
        // a 100 kHz sine at 1.25 MSa/s: 12.5 samples a period
        let dt = 0.8e-6;
        let x: Vec<f64> = (0..400).map(|i| i as f64 * dt).collect();
        let f = |t: f64| (2.0 * std::f64::consts::PI * 1e5 * t).sin();
        let y: Vec<f64> = x.iter().map(|&t| f(t)).collect();
        let mut t = Trace { data: Arc::new(Samples { x: x.clone(), y }), ..Trace::default() };
        // as sampled: the samples themselves
        assert_eq!(trace_points(&t, x[100], x[140], 1200), decimate(&t, x[100], x[140], 1200));
        // sin(x)/x: points between the samples, on the sine
        t.curve = Curve::Sinc;
        let pts = trace_points(&t, x[100], x[140], 1200);
        assert!(pts.len() > 40 * 8, "{}", pts.len());
        let worst = pts.iter().filter(|(px, _)| *px > x[110] && *px < x[130]).map(|(px, py)| (py - f(*px)).abs()).fold(0.0, f64::max);
        assert!(worst < 0.01, "{worst}");
        // dense samples are left as they are
        assert_eq!(trace_points(&t, x[0], x[399], 300), decimate(&t, x[0], x[399], 300));
        // smoothed: 8-bit steps of 0.04 become a ramp, a constant stays put
        let steps: Vec<f64> = (0..400).map(|i| (i / 40) as f64 * 0.04).collect();
        t.data = Arc::new(Samples { x: x.clone(), y: steps });
        t.curve = Curve::Smooth;
        t.smooth = 12.0;
        let pts = trace_points(&t, x[0], x[399], 4000);
        let at = |i: usize| pts.iter().find(|p| (p.0 - x[i]).abs() < dt / 2.0).map(|p| p.1).unwrap();
        // mid-step on the level, at the step half-way between the levels, rising in between
        assert!((at(220) - 0.2).abs() < 0.002 && (at(200) - 0.18).abs() < 0.002, "{} {}", at(220), at(200));
        assert!(at(195) < at(200) && at(200) < at(205), "{} {} {}", at(195), at(200), at(205));
        assert!((at(0) - 0.0).abs() < 1e-3, "the ends keep their level: {}", at(0));
        assert!(gaussian(&[2.5; 50], 4.0).iter().all(|v| (v - 2.5).abs() < 1e-12));
        // uneven samples: no sin(x)/x
        assert!(sinc_fill(&[0.0, 1.0, 3.0, 4.0], &[0.0; 4], 4).is_none());
    }

    #[test]
    fn scope_scale_labels_round_values_per_band() {
        // CH1 1 V/div with its zero 3.4 div down, CH2 likewise 0.4 div up: 0..3.3 V each
        let a = ScaleTrace { per_div: 1.0, offset: -3.4, span: Some((-3.4, -0.1)) };
        let b = ScaleTrace { per_div: 1.0, offset: 0.4, span: Some((0.4, 3.7)) };
        let got = scope_scale(&[a, b], -4.0, 4.0);
        let of = |i: usize| -> Vec<f64> { got.iter().filter(|l| l.2 == i).map(|l| l.1).collect() };
        assert_eq!(of(0), [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(of(1), [0.0, 1.0, 2.0, 3.0]);
        assert!(got.windows(2).all(|w| w[0].0 < w[1].0), "bottom to top");
        assert!((got[0].0 + 3.4).abs() < 1e-9, "0 V of CH1 at its zero");
        // overlapping traces: the first one's scale over the whole height
        let c = ScaleTrace { per_div: 0.5, offset: 0.0, span: Some((-2.0, 2.0)) };
        let got = scope_scale(&[c, b], -4.0, 4.0);
        assert!(got.iter().all(|l| l.2 == 0));
        assert_eq!(got.first().map(|l| l.1), Some(-2.0));
        assert_eq!(got.last().map(|l| l.1), Some(2.0));
    }

    #[test]
    fn bands_frame_other_images() {
        let look = Look::light();
        let bands = Bands::new(&look, 800.0, 0.8, "DSO2D15", true, true);
        let (top, bottom) = bands.heights();
        assert_eq!((top, bottom), ((HEADER_H * 0.8).round(), (FOOTER_H * 0.8).round()));
        let px = |rgba: &[u8], w: u32, x: u32, y: u32| -> [u8; 3] {
            let i = ((y * w + x) * 4) as usize;
            [rgba[i], rgba[i + 1], rgba[i + 2]]
        };
        // an SVG document between the bands, drawn where it belongs at twice the size
        let inner = r##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="800" height="300" viewBox="0 0 800 300"><rect width="800" height="300" fill="#ff0000"/></svg>"##;
        let svg = bands.around_svg(inner, 300.0);
        assert!(!svg.contains("<?xml"));
        let (rgba, w, h) = png(&svg, 2.0).unwrap();
        assert_eq!((w, h), (1600, ((top + 300.0 + bottom) * 2.0) as u32));
        assert_eq!(px(&rgba, w, 800, (top * 2.0) as u32 + 300), [255, 0, 0]);
        assert_eq!(px(&rgba, w, 1500, 4), [255, 255, 255], "the page above the accent rule");
        assert_eq!(px(&rgba, w, 1500, h - 4), [255, 255, 255]);
        // pixels between the bands, with a band a pixel off the image's width
        let image = [0u8, 0, 255, 255].repeat(801 * 100);
        let (out, w, h) = bands.around_pixels(&image, 801, 100, 1.0).unwrap();
        assert_eq!((w, h), (801, top as u32 + 100 + bottom as u32));
        assert_eq!(out.len(), (w * h * 4) as usize);
        assert_eq!(px(&out, w, 400, top as u32 + 50), [0, 0, 255]);
        assert_eq!(px(&out, w, 800, 2), [255, 255, 255]);
        // nothing switched on: the image as it is
        let none = Bands::new(&look, 801.0, 1.0, "", false, false);
        assert_eq!(none.around_pixels(&image, 801, 100, 1.0).unwrap(), (image.clone(), 801, 100));
        assert_eq!(none.around_svg(inner, 300.0), inner);
    }

    #[test]
    fn prefixed_units_read_in_base_units() {
        let names = vec!["time_ms".to_string(), "ch1_mV".to_string()];
        let cols = vec![vec![0.0, 0.5, 1.0], vec![100.0, 200.0, 300.0]];
        let fig = from_columns(&names, &cols, "").unwrap();
        assert_eq!((fig.x_unit.as_str(), fig.y_unit.as_str(), fig.style), ("s", "V", Style::Scope));
        assert!((fig.traces[0].data.x[2] - 1e-3).abs() < 1e-15 && (fig.traces[0].data.y[0] - 0.1).abs() < 1e-12);
    }

    #[test]
    fn a_measurement_log_opens_one_quantity_at_a_time() {
        let names: Vec<String> = ["elapsed_s", "Frequency CH1 [Hz]", "Peak-peak CH1 [V]", "Frequency CH2 [kHz]"].iter().map(|s| s.to_string()).collect();
        let cols = vec![vec![0.5, 1.1, 1.7], vec![1000.0, 999.0, 1001.0], vec![3.2, 3.3, 3.2], vec![1.0, 1.001, 0.999]];
        let fig = from_columns(&names, &cols, "").unwrap();
        assert_eq!((fig.style, fig.x_label.as_str(), fig.x_unit.as_str()), (Style::Plot, "Elapsed time", "s"));
        assert_eq!((fig.y_label.as_str(), fig.y_unit.as_str()), ("Frequency", "Hz"));
        let shown: Vec<bool> = fig.traces.iter().map(|t| t.visible).collect();
        assert_eq!(shown, [true, false, true]);
        // kHz read in Hz, on the same axis as the other frequency
        assert!((fig.traces[2].data.y[1] - 1001.0).abs() < 1e-9);
    }

    #[test]
    fn husbb_csv_opens_as_on_the_scope() {
        let names: Vec<String> = ["time_s", "ch1_V", "ch2_V"].iter().map(|s| s.to_string()).collect();
        let x: Vec<f64> = (0..2400).map(|i| -1.2e-3 + i as f64 * 1e-6).collect();
        let a: Vec<f64> = x.iter().map(|t| 1.5 * (t * 2e3 * std::f64::consts::PI).sin()).collect();
        let b: Vec<f64> = x.iter().map(|t| if (t * 1e3).rem_euclid(1.0) < 0.5 { 3.3 } else { 0.0 }).collect();
        let fig = from_columns(&names, &[x, a, b], "").unwrap();
        assert_eq!(fig.style, Style::Scope);
        assert_eq!((fig.x_label.as_str(), fig.x_unit.as_str()), ("Time", "s"));
        assert_eq!((fig.traces[0].role, fig.traces[0].name.as_str()), (Role::Ch1, "CH1"));
        assert_eq!(fig.traces[1].role, Role::Ch2);
        assert!((fig.x_per_div - 200e-6).abs() < 1e-12, "{}", fig.x_per_div);
        // one band each: CH1 above the centre, CH2 below, inside the screen
        for (t, above) in fig.traces.iter().zip([true, false]) {
            let (lo, hi) = t.extent(-1.0, 1.0).unwrap();
            let (y0, y1) = (t.y_of(Style::Scope, lo), t.y_of(Style::Scope, hi));
            assert!(y0 >= -4.0 && y1 <= 4.0 && y1 > y0, "{y0} {y1}");
            assert_eq!((y0 + y1) / 2.0 > 0.0, above);
        }
    }

    #[test]
    fn auto_boxes_keep_off_the_data() {
        // a trace along the top only: the legend drops to a bottom corner
        let x: Vec<f64> = (0..2000).map(|i| -1e-3 + i as f64 * 1e-6).collect();
        let y: Vec<f64> = x.iter().map(|t| 3.4 + 0.3 * (t * 2.0 * std::f64::consts::PI * 2e4).sin()).collect();
        let mut fig = Figure { x_per_div: 200e-6, ..Figure::default() };
        fig.traces.push(Trace { name: "CH1".into(), role: Role::Ch1, data: Arc::new(Samples { x, y }), ..Trace::default() });
        fig.fit();
        assert_eq!(fig.legend, Place::Auto);
        let s = render(&fig, &Look::light());
        let legend = s.hits.iter().find(|h| h.item == Item::Legend).expect("legend").bx;
        assert!(legend.center()[1] > s.frame.plot.center()[1], "legend over the trace: {legend:?}");
        // the read-out goes beside the measurement table when there is one
        fig.cursors.push(Cursor { at: 0.0, ..Cursor::default() });
        fig.table.push(Row { name: "Frequency".into(), value: "2.000kHz".into(), ..Row::default() });
        let s = render(&fig, &Look::light());
        let readout = s.hits.iter().find(|h| h.item == Item::Readout).expect("read-out").bx;
        assert!(readout.x0 > s.frame.plot.x1, "read-out not beside the plot: {readout:?}");
        // and in the emptiest corner when there is none
        fig.table.clear();
        let s = render(&fig, &Look::light());
        let readout = s.hits.iter().find(|h| h.item == Item::Readout).expect("read-out").bx;
        assert!(s.frame.plot.contains(readout.center()) && readout.center()[1] > s.frame.plot.center()[1], "{readout:?}");
    }

    #[test]
    fn each_band_has_its_own_scale() {
        let mut fig = sine_figure();
        // CH1 (±2 V at 1 V/div) from -4 to 0 div, CH2 (0..3.3 V at 1 V/div) from 0.5 to 3.8 div
        (fig.traces[0].offset, fig.traces[1].per_div, fig.traces[1].offset) = (-2.0, 1.0, 0.5);
        let look = Look::light();
        let labels = scope_y_labels(&fig, &look);
        let (c1, c2) = (look.trace(&fig.traces[0]).mix(look.page, 0.15), look.trace(&fig.traces[1]).mix(look.page, 0.15));
        let ch1: Vec<&str> = labels.iter().filter(|l| l.2 == c1).map(|l| l.1.as_str()).collect();
        let ch2: Vec<&str> = labels.iter().filter(|l| l.2 == c2).map(|l| l.1.as_str()).collect();
        assert!(ch1.contains(&"0V") && ch1.contains(&"-2V") && !ch1.contains(&"3V"), "{ch1:?}");
        assert!(ch2.contains(&"0V") && ch2.contains(&"3V"), "{ch2:?}");
        // traces on top of each other: one scale, the first trace's, over the whole height
        fig.traces[1].offset = -1.0;
        let labels = scope_y_labels(&fig, &look);
        assert!(labels.iter().all(|l| l.2 == c1) && labels.len() >= 8, "{labels:?}");
    }

    #[test]
    fn colours() {
        assert_eq!(Rgba::from_hex("#18d0e0"), Some(Rgba::rgb(0x18d0e0)));
        assert_eq!(Rgba::rgb(0x18d0e0).hex(), "#18d0e0");
        assert_eq!(Rgba::from_hex("nope"), None);
        let l = Look::light();
        assert_eq!(l.ink_on(Rgba::rgb(0xf8f601)), Rgba::rgb(0));
        assert_eq!(l.ink_on(Rgba::rgb(0x0b1020)), Rgba::rgb(0xffffff));
    }
}
