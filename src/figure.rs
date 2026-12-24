//! Report figures: a record (or imported data) laid out for a report - a title, the traces on a
//! scope graticule or on plain axes, cursors, tracking dots, notes and arrows, a measurement
//! table, and a branded band along the top and the bottom - drawn the same way in the editor and
//! in the exported PNG, SVG and PDF.
//!
//! A [`Figure`] is the document. [`render`] lays it out on a canvas of its size in the colours of
//! a [`Look`] and returns [`Prim`]itives in canvas pixels: the editor paints them with egui,
//! [`svg`] writes them as SVG and [`png`] rasterises that with the bundled fonts, so a file looks
//! as the figure did on screen.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::chart::{self, Axis, AxisTicks, Ticks, axis_ticks, axis_title, label_ticks, names_unit};
pub use crate::fonts::Face;
use crate::fonts::{self, Font};
use crate::measure::{ceil_125, si, si_sig, si_step, typeset_with};

mod bars;
mod curves;
mod detail;
mod limits;
mod orders;
mod readout;
mod renew;
mod sheet;
mod span;
mod taken;
mod ticks;
use bars::{Bars, Value, ground, moved};
pub use curves::{Calc, Theory, axis_names};
pub use detail::Detail;
pub use orders::from_harmonics_file;
use readout::{ReadoutAt, Strip, readout, readout_size};
pub use renew::{Given, Made, Origin};
pub use sheet::{SHEET_EXT, Sheet, letter};
pub use span::Span;
pub use taken::Taken;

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

    /// Its place among the colours as the eye sees them (OKLab): its lightness, 0 to 1, then how
    /// red or green and how yellow or blue it is.
    fn oklab(self) -> [f32; 3] {
        let [r, g, b] = [self.0, self.1, self.2].map(|v| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        });
        let l = (0.4122 * r + 0.5363 * g + 0.0514 * b).cbrt();
        let m = (0.2119 * r + 0.6807 * g + 0.1074 * b).cbrt();
        let s = (0.0883 * r + 0.2817 * g + 0.6300 * b).cbrt();
        [0.2105 * l + 0.7936 * m - 0.0041 * s, 1.9780 * l - 2.4286 * m + 0.4506 * s, 0.0259 * l + 0.7828 * m - 0.8087 * s]
    }
}

/// How unlike two colours look: 0.02 is just seen where they meet, black and white are 1 apart.
fn unlike_colours(a: Rgba, b: Rgba) -> f32 {
    a.oklab().iter().zip(b.oklab()).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt()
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
    /// Black ink: colours set by hand rest, and each trace is told by its line and its marks.
    pub mono: bool,
}

/// The inks of [`Look::black`]: black, and the greys of traces that a pattern cannot tell apart.
const INKS: [Rgba; 3] = [Rgba(0, 0, 0, 255), Rgba(0x84, 0x84, 0x84, 255), Rgba(0xb4, 0xb4, 0xb4, 255)];

impl Look {
    /// A number HUSBB wrote, as this look sets it: by the rules for reports ("1.5 kHz", "−2 V"),
    /// or in the Hantek look as on the scope's own screen.
    pub fn number(&self, text: String) -> String {
        if self.hantek { text } else { typeset_with(&text, fonts::NARROW) }
    }

    /// A value of the table: a [`Look::number`] with narrow gaps, "(119.6 ± 0.2) µs", as the space
    /// of the monospaced letters is as wide as a digit; in the Hantek look with none before the
    /// unit.
    pub fn value(&self, text: String) -> String {
        let c: Vec<char> = self.number(text).chars().collect();
        let set = |(i, ch): (usize, &char)| {
            let (before, after) = (i.checked_sub(1).map(|k| c[k]), c.get(i + 1));
            let at_number = before.is_some_and(|b| b.is_ascii_digit() || matches!(b, ')' | '\u{b1}')) || after == Some(&'\u{b1}');
            match (*ch == ' ' && at_number, self.hantek && after.is_some_and(|a| a.is_alphabetic())) {
                (false, _) => Some(*ch),
                (true, false) => Some(fonts::NARROW),
                (true, true) => None,
            }
        };
        c.iter().enumerate().filter_map(set).collect()
    }

    /// A number without a unit ("−2", "10k"): only its sign is set.
    fn plain_number(&self, text: String) -> String {
        if self.hantek { text } else { text.replace('-', "\u{2212}") }
    }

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
            traces: [Rgba::rgb(0xba7f00), Rgba::rgb(0x0f7b3e), Rgba::rgb(0xa3207f)],
            extra: [Rgba::rgb(0x1f5fd1), Rgba::rgb(0xd35400), Rgba::rgb(0x5f6670), Rgba::rgb(0x6b3fb0), Rgba::rgb(0x0e7490), Rgba::rgb(0xb91c1c)],
            cursor: Rgba::rgb(0x1f5fd1),
            note: Rgba::rgb(0xc0392b),
            highlight: Rgba::rgb(0x1f5fd1),
            hantek: false,
            radius: 6.0,
            mono: false,
        }
    }

    /// Black ink on white paper, for journals, theses and printers without colour.
    pub fn black() -> Self {
        let [ink, white] = [Rgba::rgb(0x000000), Rgba::rgb(0xffffff)];
        let muted = Rgba::rgb(0x404040);
        Look {
            page: white,
            plot: white,
            grid: Rgba::rgb(0xd9d9d9),
            axis: Rgba::rgb(0x6e6e6e),
            ink,
            muted,
            accent: ink,
            on_accent: white,
            band: white,
            band_ink: ink,
            band_muted: muted,
            brand: ink,
            panel: white,
            panel_line: Rgba::rgb(0x9a9a9a),
            traces: [ink; 3],
            extra: [ink; 6],
            cursor: Rgba::rgb(0x404040),
            note: ink,
            highlight: Rgba::rgb(0x808080),
            radius: 2.0,
            mono: true,
            ..Look::light()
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
            Role::Ink => self.ink,
        }
    }

    /// How well a dashed line of colour `c` shows on a line of colour `under`: how unlike the two
    /// are, and half of what it is lighter or darker than the plot behind them.
    fn stands_out(&self, c: Rgba, under: Rgba) -> f32 {
        unlike_colours(c, under) + 0.5 * (c.oklab()[0] - self.plot.oklab()[0]).abs()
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
    /// The emptiest corner of the plot, or outside it where there is none (the read-out: beside
    /// the plot, under the table, when it is there).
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
    pub const READOUT: [Place; 8] = Place::ALL;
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
    /// A curve in the ink of the texts: a theory over what was measured.
    Ink,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Samples {
    /// Ascending, but on a path (see [`Trace::path`]).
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
    /// No line: a bar at each sample, from zero up to its value (in decibels from the bottom).
    Bars,
}

impl Curve {
    /// The lines, which suit any trace.
    pub const LINES: [Curve; 3] = [Curve::Lines, Curve::Sinc, Curve::Smooth];

    pub fn label(self) -> &'static str {
        match self {
            Curve::Lines => "As sampled",
            Curve::Sinc => "Sin(x)/x",
            Curve::Smooth => "Smoothed",
            Curve::Bars => "Bars",
        }
    }
}

/// How the line of a trace is drawn. Lines of different patterns stay apart in black and white.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum LineStyle {
    /// Solid; in black and white a pattern of its own.
    #[default]
    Auto,
    Solid,
    Dashed,
    Dotted,
    DashDot,
    /// No line: the marks alone, or each sample as a point.
    Off,
}

impl LineStyle {
    pub const ALL: [LineStyle; 6] = [LineStyle::Auto, LineStyle::Solid, LineStyle::Dashed, LineStyle::DashDot, LineStyle::Dotted, LineStyle::Off];

    pub fn label(self) -> &'static str {
        match self {
            LineStyle::Auto => "Auto",
            LineStyle::Solid => "Solid",
            LineStyle::Dashed => "Dashed",
            LineStyle::Dotted => "Dotted",
            LineStyle::DashDot => "Dash-dot",
            LineStyle::Off => "No line",
        }
    }

    /// The pen for a line `width` wide, its dashes in proportion to the width.
    fn pen(self, width: f32, color: Rgba) -> Pen {
        let pen = Pen::new(width, color);
        // the round ends make a dash longer by the width of the line and a point of nearly none
        let point = (0.01 * width).max(0.02);
        match self {
            LineStyle::Auto | LineStyle::Solid | LineStyle::Off => pen,
            LineStyle::Dashed => pen.dashed(4.0 * width, 2.5 * width),
            LineStyle::Dotted => pen.dashed(point, 2.2 * width),
            LineStyle::DashDot => Pen { dash: Some([4.5 * width, 2.4 * width, point, 2.4 * width]), ..pen },
        }
    }

    /// Reads the style of a trace; figures saved before there were styles say `dashed: true`.
    fn read<'de, D: serde::Deserializer<'de>>(d: D) -> Result<LineStyle, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Saved {
            Dashed(bool),
            Style(LineStyle),
        }
        Ok(match Saved::deserialize(d)? {
            Saved::Dashed(true) => LineStyle::Dashed,
            Saved::Dashed(false) => LineStyle::Auto,
            Saved::Style(l) => l,
        })
    }
}

/// What marks the samples of a trace.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Marker {
    /// A small dot on each sample where they are few and far apart.
    #[default]
    Auto,
    None,
    Circle,
    Square,
    Triangle,
    Diamond,
    Cross,
    Plus,
    /// A level: across the bars where there are any.
    Dash,
}

impl Marker {
    pub const ALL: [Marker; 9] =
        [Marker::Auto, Marker::None, Marker::Circle, Marker::Square, Marker::Triangle, Marker::Diamond, Marker::Cross, Marker::Plus, Marker::Dash];

    pub fn label(self) -> &'static str {
        match self {
            Marker::Auto => "Auto",
            Marker::None => "None",
            Marker::Circle => "Circles",
            Marker::Square => "Squares",
            Marker::Triangle => "Triangles",
            Marker::Diamond => "Diamonds",
            Marker::Cross => "Crosses",
            Marker::Plus => "Plus signs",
            Marker::Dash => "Dashes",
        }
    }

    /// A shape of its own, with a size.
    pub fn is_shape(self) -> bool {
        !matches!(self, Marker::Auto | Marker::None)
    }

    /// Encloses an area, which can be filled or left open.
    pub fn is_closed(self) -> bool {
        matches!(self, Marker::Circle | Marker::Square | Marker::Triangle | Marker::Diamond)
    }

    /// The corners of a mark around `c`, as large to the eye as a circle of radius `r`: of one
    /// closed shape, or of the two strokes of a cross. A circle has none.
    pub fn corners(self, c: [f32; 2], r: f32) -> Vec<Vec<[f32; 2]>> {
        let at = |x: f32, y: f32| [c[0] + x * r, c[1] + y * r];
        match self {
            Marker::Square => vec![vec![at(-0.89, -0.89), at(0.89, -0.89), at(0.89, 0.89), at(-0.89, 0.89)]],
            // centred on its centre of gravity
            Marker::Triangle => vec![vec![at(0.0, -1.4), at(1.21, 0.7), at(-1.21, 0.7)]],
            Marker::Diamond => vec![vec![at(0.0, -1.25), at(1.25, 0.0), at(0.0, 1.25), at(-1.25, 0.0)]],
            Marker::Cross => vec![vec![at(-0.85, -0.85), at(0.85, 0.85)], vec![at(-0.85, 0.85), at(0.85, -0.85)]],
            Marker::Plus => vec![vec![at(-1.15, 0.0), at(1.15, 0.0)], vec![at(0.0, -1.15), at(0.0, 1.15)]],
            Marker::Dash => vec![vec![at(-DASH, 0.0), at(DASH, 0.0)]],
            Marker::Auto | Marker::None | Marker::Circle => Vec::new(),
        }
    }
}

/// Half the length of a dash, for a radius of 1.
const DASH: f32 = 1.4;

/// How the area under a filled trace is drawn: in a tint of its colour, or hatched, which tells one
/// black trace from another.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Shade {
    #[default]
    Tint,
    Rising,
    Falling,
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
    #[serde(alias = "dashed", deserialize_with = "LineStyle::read")]
    pub line: LineStyle,
    pub marker: Marker,
    /// Size of the marks in canvas pixels, and whether the plot shows through them.
    pub mark_size: f32,
    pub hollow: bool,
    pub visible: bool,
    /// Scope style: units per division, and where zero is, in divisions from the centre.
    pub per_div: f64,
    pub offset: f64,
    /// Between the samples; values, cursors and dots always read the samples themselves.
    pub curve: Curve,
    /// Width of the smoothing, in samples (the Gaussian's sigma).
    pub smooth: f32,
    /// Plot style: on the right axis, in its own units (the phase of a Bode plot).
    pub right: bool,
    /// How far the trace was moved along the horizontal axis (already in `data`), to line a
    /// simulation or another record up with the rest.
    pub shift: f64,
    /// Filled lightly down to zero, or to the bottom where there is none (decibels, a log axis).
    pub area: bool,
    /// How; chosen as the figure is drawn.
    #[serde(skip)]
    pub shade: Shade,
    /// Bars have their values over them, as many as there is room for.
    pub values: bool,
    /// The samples in their order are a path - one channel against another, a characteristic up
    /// and down - and not values over an ascending axis.
    pub path: bool,
    pub data: Arc<Samples>,
    /// Not measured but worked out from a formula: a theory, a fitted curve.
    pub calc: Option<Box<Calc>>,
    /// The data the figure was made of, as they came; none for a trace added to compare.
    pub given: Option<Given>,
}

/// The marks' size unless set.
pub const MARK_SIZE: f32 = 10.0;

impl Default for Trace {
    fn default() -> Self {
        Trace {
            name: String::new(),
            unit: "V".into(),
            role: Role::Other(0),
            color: None,
            width: 2.0,
            line: LineStyle::Auto,
            marker: Marker::Auto,
            mark_size: MARK_SIZE,
            hollow: false,
            visible: true,
            per_div: 1.0,
            offset: 0.0,
            curve: Curve::Lines,
            smooth: 6.0,
            right: false,
            shift: 0.0,
            area: false,
            shade: Shade::Tint,
            values: false,
            path: false,
            data: Arc::default(),
            calc: None,
            given: None,
        }
    }
}

impl Trace {
    /// Moves the trace along the horizontal axis so that it sits `shift` from where it came from.
    pub fn shift_to(&mut self, shift: f64) {
        let d = shift - self.shift;
        if d != 0.0 && shift.is_finite() {
            self.data = Arc::new(Samples { x: self.data.x.iter().map(|x| x + d).collect(), y: self.data.y.clone() });
            self.shift = shift;
        }
    }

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
        self.x_span(false)
    }

    /// How many samples there are.
    pub fn len(&self) -> usize {
        self.data.x.len().min(self.data.y.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The point `pos` samples along the trace, a fraction lying between two of them.
    pub fn sample_at(&self, pos: f64) -> Option<(f64, f64)> {
        let d = &self.data;
        if !(pos >= 0.0 && pos <= self.len().checked_sub(1)? as f64) {
            return None;
        }
        let (i, f) = (pos.floor() as usize, pos.fract());
        let between = |v: &[f64]| if f > 0.0 { v[i] + (v[i + 1] - v[i]) * f } else { v[i] };
        let (x, y) = (between(&d.x), between(&d.y));
        (x.is_finite() && y.is_finite()).then_some((x, y))
    }

    /// Index of the first sample at or after `x`.
    fn lower(&self, x: f64) -> usize {
        self.data.x.partition_point(|&v| v < x)
    }

    /// The value at `x`, interpolated between the samples around it (none on a path, which may
    /// come by `x` several times).
    pub fn value_at(&self, x: f64) -> Option<f64> {
        self.value_on(x, false)
    }

    /// [`Trace::value_at`], interpolated as the line is drawn: in decades on a log axis. Of bars
    /// that of the bar there.
    pub fn value_on(&self, x: f64, log: bool) -> Option<f64> {
        let d = &self.data;
        if self.has_bars() {
            return self.bar_at(x, log).map(|i| d.y[i]).filter(|v| v.is_finite());
        }
        let (x0, x1) = self.x_range()?;
        if self.path || !(x >= x0 && x <= x1) {
            return None;
        }
        let i = self.lower(x).min(d.x.len() - 1);
        if i == 0 || d.x[i] == x {
            return d.y.get(i).copied().filter(|v| v.is_finite());
        }
        let (xa, xb, ya, yb) = (d.x[i - 1], d.x[i], d.y[i - 1], d.y[i]);
        let f = match log && xa > 0.0 && x > 0.0 {
            true if xb > xa => (x / xa).ln() / (xb / xa).ln(),
            false if xb > xa => (x - xa) / (xb - xa),
            _ => 0.0,
        };
        let v = ya + (yb - ya) * f;
        v.is_finite().then_some(v)
    }

    /// Indices of the samples from `x0` to `x1`, both included; of all of them on a path.
    fn between(&self, x0: f64, x1: f64) -> std::ops::Range<usize> {
        let (d, n) = (&self.data, self.len());
        if self.path {
            return 0..n;
        }
        let (a, b) = (self.lower(x0.min(x1)).min(n), d.x[..n].partition_point(|&v| v <= x0.max(x1)));
        a.min(b)..b
    }

    /// The highest (or lowest) sample from `x0` to `x1`, as places of a [`Dot`].
    pub fn extreme(&self, x0: f64, x1: f64, max: bool) -> Option<(f64, f64)> {
        let d = &self.data;
        let range = if self.path { x0.max(0.0).ceil() as usize..((x1 + 1.0).max(0.0) as usize).min(self.len()) } else { self.between(x0, x1) };
        let place = |i: usize| if self.path { i as f64 } else { d.x[i] };
        range.filter(|&i| d.y[i].is_finite()).map(|i| (place(i), d.y[i])).reduce(|best, p| if (p.1 > best.1) == max && p.1 != best.1 { p } else { best })
    }

    /// Lowest and highest value between `x0` and `x1`.
    pub fn extent(&self, x0: f64, x1: f64) -> Option<(f64, f64)> {
        self.extent_where(x0, x1, f64::is_finite)
    }

    /// Lowest and highest of the values between `x0` and `x1` that `keep` accepts.
    fn extent_where(&self, x0: f64, x1: f64, keep: impl Fn(f64) -> bool) -> Option<(f64, f64)> {
        let d = &self.data;
        let shown = |i: &usize| !self.path || (x0.min(x1)..=x0.max(x1)).contains(&d.x[*i]);
        self.between(x0, x1).filter(shown).map(|i| d.y[i]).filter(|&v| keep(v)).fold(None, |acc, v| match acc {
            None => Some((v, v)),
            Some((lo, hi)) => Some((lo.min(v), hi.max(v))),
        })
    }

    /// First and last sample time; with `positive`, from the first time above zero.
    fn x_span(&self, positive: bool) -> Option<(f64, f64)> {
        let x = &self.data.x;
        if self.path {
            return x.iter().copied().filter(|v| v.is_finite() && (!positive || *v > 0.0)).map(|v| (v, v)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        }
        let a = if positive { x.partition_point(|&v| v <= 0.0) } else { 0 };
        let (lo, hi) = (*x.get(a)?, *x.last()?);
        (lo <= hi).then_some((lo, hi))
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub x0: f64,
    pub x1: f64,
    /// Vertical, in divisions (scope style) or units (plot style).
    pub y0: f64,
    pub y1: f64,
    /// The right axis (plot style, when a trace is on it), in its units.
    pub r0: f64,
    pub r1: f64,
}

impl Default for View {
    fn default() -> Self {
        View { x0: 0.0, x1: 1.0, y0: -4.0, y1: 4.0, r0: -1.0, r1: 1.0 }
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
    /// Its value stands in a tag at the axis, after `name` when it has one: "τ = 160 µs".
    pub tag: bool,
    pub name: String,
    /// Where the data have what it was put on (a −3 dB point); moved, it marks a place of its own.
    pub found: Option<f64>,
}

impl Default for Cursor {
    fn default() -> Self {
        Cursor { axis: CursorAxis::X, at: 0.0, color: None, trace: 0, tag: false, name: String::new(), found: None }
    }
}

impl Cursor {
    /// A cursor on something in the data that new data may have elsewhere (see [`Figure::renew`]).
    pub fn on(at: f64) -> Cursor {
        Cursor { at, found: Some(at), ..Cursor::default() }
    }
}

/// A point that stays on a trace: dragged, it follows the waveform.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Dot {
    pub trace: usize,
    /// Where on the horizontal axis; on a path, how many samples along it.
    pub x: f64,
    pub color: Option<Rgba>,
    /// Shows the value and where it is beside the dot.
    pub label: bool,
    /// What the label calls the point: "Vmax", "H3".
    pub name: String,
    /// Where the label's centre was put, in canvas pixels from the dot at text size 1; without
    /// it the label looks for the best place itself.
    pub offset: Option<[f32; 2]>,
    /// Dashed lines down to the time and across to the level, with the values at the axes.
    pub drops: bool,
    /// What of the data it was put on, a peak of a spectrum: where that is, and what it was called.
    pub found: Option<(f64, String)>,
}

impl Dot {
    /// A labelled dot on something in the data of trace `trace` that new data may have elsewhere
    /// (see [`Figure::renew`]).
    pub fn on(trace: usize, x: f64, name: String) -> Dot {
        Dot { trace, x, label: true, name: name.clone(), found: Some((x, name)), ..Dot::default() }
    }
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
    /// An arrow with two heads that tells how far apart its ends are ([`Span`]).
    Measure,
    /// A part of the plot, drawn larger in a window ([`Detail`]).
    Detail,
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
            NoteKind::Measure => "Measuring arrow",
            NoteKind::Detail => "Magnified detail",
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
    /// A highlight: the traces between its ends are drawn in its colour.
    pub paint: bool,
    /// A highlight without the shade behind the traces.
    pub bare: bool,
    /// Text: on a box.
    pub boxed: bool,
    /// The box has a thin grey edge, like the legend's, in place of one in the note's colour.
    pub plain_edge: bool,
    pub dashed: bool,
    /// Its text is the equation and the values of a fitted curve, until it is typed over.
    pub fit: Option<FitNote>,
    /// A line where the data have something, the mean of a distribution: where along the axis, and
    /// what it was called. Moved, it marks a place of its own.
    pub found: Option<(f64, String)>,
    /// What a measuring arrow measures; its text is only the name.
    pub span: Option<Span>,
    /// The window of a detail; without one, while it is being drawn, only its frame shows.
    pub detail: Option<Detail>,
}

impl Note {
    /// Moves it by `d` canvas pixels. What a measuring arrow measures stays, its line moves.
    pub fn shift(&mut self, f: &Frame, d: [f32; 2]) {
        if self.kind == NoteKind::Measure {
            let s = self.span.get_or_insert_default();
            s.line = match s.axis {
                CursorAxis::X => f.y_at(f.py(s.line) + d[1]),
                CursorAxis::Y => f.x_at(f.px(s.line) + d[0]),
            };
            return;
        }
        for p in [&mut self.a, &mut self.b] {
            *p = f.shift(*p, d);
        }
    }

    /// What it was put on in the data, as long as it is there.
    fn stands_on(&self) -> Option<&str> {
        self.found.as_ref().filter(|(x, _)| self.a[0] == *x && self.b[0] == *x).map(|(_, called)| called.as_str())
    }
}

/// Whose values a note tells: the fitted curve's, by its place in the list of traces, so many of
/// them on a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FitNote {
    pub curve: usize,
    pub columns: usize,
}

impl Default for Note {
    fn default() -> Self {
        Note {
            kind: NoteKind::Text,
            a: [0.0; 2],
            b: [0.0; 2],
            text: String::new(),
            color: None,
            size: 18.0,
            width: 2.0,
            fill: false,
            paint: false,
            bare: false,
            boxed: true,
            plain_edge: false,
            dashed: false,
            fit: None,
            found: None,
            span: None,
            detail: None,
        }
    }
}

/// Where the axes of the plot style write their unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Units {
    /// Once, in the title, over plain numbers: "Time (ms)", as journals ask for it.
    #[default]
    Title,
    /// With every number, as on a scope: "1.5 ms".
    Labels,
}

impl Units {
    pub const ALL: [Units; 2] = [Units::Title, Units::Labels];

    pub fn label(self) -> &'static str {
        match self {
            Units::Title => "In the title",
            Units::Labels => "On the labels",
        }
    }

    /// What the choice looks like.
    pub fn tip(self) -> &'static str {
        match self {
            Units::Title => "\"Time (ms)\" over plain numbers, as journals ask for it",
            Units::Labels => "The unit with every number: \"1.5 ms\"",
        }
    }
}

/// A row of the figure's table, already formatted.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub name: String,
    pub value: String,
    /// Mean, minimum, maximum (when the record had statistics).
    pub stats: Vec<String>,
    pub role: Option<Role>,
    pub source: RowSource,
    /// Which measurement it is, however it is called ("FREQuency CH1"); empty where only its name
    /// tells.
    pub item: String,
    /// What it was called before it got a name of one's own; its value goes on to follow.
    pub was: Option<String>,
    /// Kept for later, but not in the table.
    pub hidden: bool,
}

/// Where a row of the table has its value from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum RowSource {
    /// The record, when the figure was made.
    #[default]
    Measured,
    /// A fitted curve: its place in the list of traces, and what the value is called.
    Fit { curve: usize, value: String },
    /// Measured on a trace of the figure: its place in the list, and what the value is called.
    Trace { trace: usize, value: String },
    /// Typed in.
    Own,
}

impl RowSource {
    /// The trace in the list that the value is of.
    fn trace(&mut self) -> Option<&mut usize> {
        match self {
            RowSource::Fit { curve: i, .. } | RowSource::Trace { trace: i, .. } => Some(i),
            RowSource::Measured | RowSource::Own => None,
        }
    }
}

impl Row {
    /// Has something to show, and is to show it.
    fn shows(&self) -> bool {
        !self.hidden && !(self.name.trim().is_empty() && self.value.trim().is_empty())
    }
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
    /// Black ink on white paper in place of the theme's colours ([`Look::black`]).
    pub mono: bool,
    pub style: Style,
    /// Canvas size in pixels (the size of a PNG at 1x).
    pub width: u32,
    pub height: u32,
    /// Text size, 1 = normal.
    pub text: f32,
    /// The typeface: the app's sans, or a serif for reports set in Times New Roman.
    pub face: Face,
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
    /// Plot style: a logarithmic horizontal axis (frequency in decades), and vertical one.
    pub x_log: bool,
    pub y_log: bool,
    /// Plot style: the right axis, for the traces on it.
    pub right_label: String,
    pub right_unit: String,
    pub right_log: bool,
    /// Plot style, both axes in one unit: a unit is as long across as it is up, so that a circle
    /// is round. One of the ranges of `view` is drawn wider for that, as the plot's shape on the
    /// page asks for it ([`Frame::even`]).
    pub equal: bool,
    /// How wide the figure prints, in centimetres: the size its text comes out at in points, and
    /// the size exported files carry.
    pub print_cm: f32,
    pub units: Units,
    /// Where the data are from, and what was written about them.
    pub made: Made,
}

impl Default for Figure {
    fn default() -> Self {
        Figure {
            title: String::new(),
            subtitle: String::new(),
            theme: String::new(),
            mono: false,
            style: Style::Scope,
            width: 1600,
            height: 900,
            text: 1.0,
            face: Face::Sans,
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
            x_log: false,
            y_log: false,
            right_label: String::new(),
            right_unit: String::new(),
            right_log: false,
            equal: false,
            print_cm: 16.0,
            units: Units::Title,
            made: Made::default(),
        }
    }
}

impl Figure {
    /// The colour of what is said about the trace of `role`: the trace's, also where it was given
    /// one of its own.
    fn role_colour(&self, role: Role, look: &Look) -> Rgba {
        self.traces.iter().find(|t| t.role == role).map_or_else(|| look.role(role), |t| look.trace(t))
    }

    /// The colour of the mark before a row of the table.
    pub fn row_colour(&self, r: &Row, look: &Look) -> Rgba {
        match (&r.source, r.role) {
            (RowSource::Fit { curve: i, .. } | RowSource::Trace { trace: i, .. }, _) if *i < self.traces.len() => look.trace(&self.traces[*i]),
            (_, Some(role)) => self.role_colour(role, look),
            _ => look.muted,
        }
    }

    /// The horizontal axis is logarithmic (plot style only).
    pub fn log_x(&self) -> bool {
        self.style == Style::Plot && self.x_log
    }

    /// The vertical axis is logarithmic (plot style only).
    pub fn log_y(&self) -> bool {
        self.style == Style::Plot && self.y_log
    }

    /// The right axis is logarithmic.
    pub fn log_right(&self) -> bool {
        self.style == Style::Plot && self.right_log
    }

    /// `t` is drawn on the right axis (plot style only).
    pub fn on_right(&self, t: &Trace) -> bool {
        self.style == Style::Plot && t.right
    }

    /// The right axis shows: a visible trace is on it.
    pub fn has_right(&self) -> bool {
        self.visible().any(|(_, t)| self.on_right(t))
    }

    /// Where the legend goes: placed "Auto", nowhere where the only trace has its name on its axis,
    /// or is one of bars, which the title tells about.
    pub fn legend_at(&self) -> Place {
        let mut shown = self.visible().map(|(_, t)| t);
        let alone = shown.next().filter(|_| shown.next().is_none() && self.style == Style::Plot && self.legend == Place::Auto);
        let named = alone.is_some_and(|t| t.has_bars() || t.name.trim() == if t.right { &self.right_label } else { &self.y_label }.trim());
        if named { Place::Off } else { self.legend }
    }

    /// The left axis shows: always, but when every visible trace is on the right one.
    pub fn has_left(&self) -> bool {
        !self.has_right() || self.visible().any(|(_, t)| !self.on_right(t))
    }

    /// Where value `v` of trace `t` is drawn, in the view's vertical units (those of the left
    /// axis: a trace on the right axis is converted).
    pub fn height_of(&self, t: &Trace, v: f64) -> f64 {
        if self.on_right(t) {
            let w = self.drawn_view();
            axis_value(axis_frac(v, w.r0, w.r1, self.log_right()), w.y0, w.y1, self.log_y())
        } else {
            t.y_of(self.style, v)
        }
    }

    /// The right axis's value at the height of `y` on the left one.
    pub fn right_at(&self, y: f64) -> f64 {
        let w = self.drawn_view();
        axis_value(axis_frac(y, w.y0, w.y1, self.log_y()), w.r0, w.r1, self.log_right())
    }

    /// Time span of all the traces (on a log axis, from the first time above zero), with some room
    /// beside the first and the last bar.
    pub fn data_x(&self) -> Option<(f64, f64)> {
        let log = self.log_x();
        let room = 0.75 * self.bar_step().unwrap_or(0.0);
        let of = |t: &Trace| t.x_span(log).map(|(a, b)| if room > 0.0 && t.has_bars() { (moved(a, -room, log), moved(b, room, log)) } else { (a, b) });
        self.traces.iter().filter_map(of).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// Vertical extent of the visible traces of the left (or right) axis over the view's time
    /// span, in view units (on a log axis, of the values above zero).
    fn data_y(&self, right: bool) -> Option<(f64, f64)> {
        let log = if right { self.log_right() } else { self.log_y() };
        self.traces
            .iter()
            .filter(|t| t.visible && self.on_right(t) == right)
            .filter_map(|t| {
                let (lo, hi) = t.extent_where(self.view.x0, self.view.x1, |v| v.is_finite() && (!log || v > 0.0))?;
                let (a, b) = (t.y_of(self.style, lo), t.y_of(self.style, hi));
                Some((a.min(b), a.max(b)))
            })
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// The whole record: all of its time and eight divisions (scope style) or the traces' extent
    /// with a margin (plot style).
    pub fn fit(&mut self) {
        self.fit_x();
        self.fit_y();
    }

    pub fn fit_x(&mut self) {
        let log = self.log_x();
        if let Some((x0, x1)) = self.data_x() {
            self.view.x0 = x0;
            self.view.x1 = if x1 > x0 {
                x1
            } else if log {
                x0 * 10.0
            } else {
                x0 + 1.0
            };
            if !log && self.traces.iter().any(|t| t.visible && t.path) {
                // a path has a margin all around it
                let m = (self.view.x1 - x0) * 0.08;
                (self.view.x0, self.view.x1) = (x0 - m, self.view.x1 + m);
            } else if !log && self.style == Style::Plot {
                // a record ends a sample short of a round time: the axis goes on to it, for its
                // label
                let (a, b) = (self.view.x0, self.view.x1);
                let (step, near) = (ceil_125((b - a) / 8.0), (b - a) * 0.004);
                let (down, up) = ((a / step).floor() * step, (b / step).ceil() * step);
                self.view.x0 = if a - down <= near { down } else { a };
                self.view.x1 = if up - b <= near { up } else { b };
            }
        } else if log {
            (self.view.x0, self.view.x1) = (1.0, 1e6);
        }
    }

    pub fn fit_y(&mut self) {
        match self.style {
            Style::Scope => (self.view.y0, self.view.y1) = (-4.0, 4.0),
            Style::Plot => {
                let (left, right) = (self.fitted_y(false), self.fitted_y(true));
                let shared = self.share_grid(left, right, false);
                ((self.view.y0, self.view.y1), (self.view.r0, self.view.r1)) = shared.unwrap_or((left, right));
            }
        }
    }

    /// Ranges for the two vertical axes that take in `left` and `right`, on one grid (see
    /// [`shared_grid`]); none with one axis or on a log axis. With `keep`, the left one stays.
    fn share_grid(&self, left: Limits, right: Limits, keep: bool) -> Option<(Limits, Limits)> {
        if !(self.has_right() && self.has_left()) || self.log_y() || self.log_right() {
            return None;
        }
        // about how many lines the plot will have
        let (page, text) = page_scale(self.width, self.height, self.text);
        let lines = grid_lines(0.62 * self.height as f32, page * text);
        shared_grid(left, right, [&self.y_unit, &self.right_unit], lines, keep)
    }

    /// The left (or right) axis's range that shows its traces, with a margin.
    fn fitted_y(&self, right: bool) -> (f64, f64) {
        if if right { self.right_log } else { self.y_log } {
            return chart::pad(self.data_y(right).unwrap_or((0.1, 10.0)), 0.05, true);
        }
        let (lo, hi) = self.data_y(right).unwrap_or((-1.0, 1.0));
        // bars stand on zero, at the edge of the plot where none goes below it; over the highest
        // one there is room for its value
        let bars: Vec<&Trace> = self.visible().map(|(_, t)| t).filter(|t| t.has_bars() && self.on_right(t) == right).collect();
        let zero = self.style == Style::Plot && bars.iter().any(|t| t.has_zero());
        let (lo, hi) = if zero { (lo.min(0.0), hi.max(0.0)) } else { (lo, hi) };
        let (lo, hi) = if hi - lo > 0.0 { (lo, hi) } else { (lo - 1.0, hi + 1.0) };
        let m = (hi - lo) * if bars.iter().any(|t| t.values) { 0.12 } else { 0.08 };
        (if zero && lo == 0.0 { lo } else { lo - m }, if zero && hi == 0.0 { hi } else { hi + m })
    }

    /// Turns the logarithmic axes on or off (time, left, right); an axis that changes shows all of
    /// its data again.
    pub fn set_log(&mut self, x: bool, y: bool, right: bool) {
        let cx = x != self.x_log;
        let cy = y != self.y_log || right != self.right_log;
        (self.x_log, self.y_log, self.right_log) = (x, y, right);
        if cx {
            self.fit_x();
        }
        if cy {
            self.fit_y();
        }
    }

    /// Puts trace `i` on the right axis or back on the left; the axis it joins fits its traces.
    pub fn set_right(&mut self, i: usize, right: bool) {
        if self.traces.get(i).is_none_or(|t| t.right == right) {
            return;
        }
        let before = self.view;
        self.fit_y();
        let fitted = self.view == before;
        self.view = before;
        let t = &mut self.traces[i];
        t.right = right;
        if right && self.right_unit.is_empty() && self.right_label.is_empty() {
            (self.right_label, self.right_unit) = (t.name.clone(), t.unit.clone());
        }
        if self.style == Style::Plot {
            if fitted {
                self.fit_y();
            } else if right {
                // zoomed in: the left axis stays as it is
                let (left, fit) = ((self.view.y0, self.view.y1), self.fitted_y(true));
                (self.view.r0, self.view.r1) = self.share_grid(left, fit, true).map_or(fit, |g| g.1);
            } else {
                (self.view.y0, self.view.y1) = self.fitted_y(false);
            }
        }
    }

    /// From `frac` of the view's width before `x` to as far after it (in decades on a log axis).
    pub fn x_around(&self, x: f64, frac: f64) -> (f64, f64) {
        let (lo, hi) = (self.view.x0, self.view.x1);
        if self.log_x() && lo > 0.0 && hi > lo && x > 0.0 {
            let r = (hi / lo).powf(frac);
            (x / r, x * r)
        } else {
            let s = (hi - lo) * frac;
            (x - s, x + s)
        }
    }

    /// The view as drawn: limits in order, and above zero on a log axis.
    pub fn drawn_view(&self) -> View {
        let mut v = self.view;
        if self.log_x() && !(v.x0 > 0.0 && v.x0.is_finite()) {
            let (a, b) = self.data_x().unwrap_or((1.0, 1e6));
            v.x0 = if v.x1 > 0.0 { a.min(v.x1 / 10.0) } else { a.min(b / 10.0) };
        }
        if self.log_y() && !(v.y0 > 0.0 && v.y0.is_finite()) {
            v.y0 = if v.y1 > 0.0 { v.y1 / 1000.0 } else { 1e-3 };
        }
        if self.log_right() && !(v.r0 > 0.0 && v.r0.is_finite()) {
            v.r0 = if v.r1 > 0.0 { v.r1 / 1000.0 } else { 1e-3 };
        }
        let up = |a: f64, b: f64, log: bool| {
            if b.partial_cmp(&a) == Some(std::cmp::Ordering::Greater) {
                b
            } else if log {
                a * 10.0
            } else {
                a + 1.0
            }
        };
        v.x1 = up(v.x0, v.x1, self.log_x());
        v.y1 = up(v.y0, v.y1, self.log_y());
        v.r1 = up(v.r0, v.r1, self.log_right());
        v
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
            if let Some(s) = n.span.as_mut().filter(|s| s.axis == CursorAxis::X) {
                s.line = conv(s.line);
            }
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

    /// The axis titled `label` has plain numbers and its unit in the title; not one without a
    /// title, nor one whose title was typed with a unit.
    fn unit_in_title(&self, label: &str) -> bool {
        self.units == Units::Title && !label.trim().is_empty() && !names_unit(label)
    }

    /// The value at a level cursor and its unit.
    pub fn cursor_value(&self, c: &Cursor) -> (f64, String) {
        match (self.style, self.traces.get(c.trace)) {
            (Style::Scope, Some(t)) => (t.value_of(Style::Scope, c.at), t.unit.clone()),
            (Style::Scope, None) => (c.at, "div".into()),
            (Style::Plot, Some(t)) if t.right && self.has_right() => (self.right_at(c.at), self.right_unit.clone()),
            (Style::Plot, _) => (c.at, self.y_unit.clone()),
        }
    }

    /// The point a dot marks, in view coordinates, and the value there. On a bar it is in the
    /// middle of its end.
    pub fn dot_point(&self, d: &Dot) -> Option<(f64, f64, f64)> {
        let t = self.traces.get(d.trace)?;
        let (x, v) = self.dot_reads(d)?;
        Some((self.marked_at(d.trace, x), self.height_of(t, v), v))
    }

    /// What a dot reads: the place along the axis and the value there.
    pub fn dot_reads(&self, d: &Dot) -> Option<(f64, f64)> {
        let t = self.traces.get(d.trace)?;
        if t.path {
            return t.sample_at(d.x);
        }
        let x = if t.has_bars() { t.data.x[t.bar_at(d.x, self.log_x())?] } else { d.x };
        Some((x, t.value_on(x, self.log_x())?))
    }

    /// From `frac` of the view (of the samples on a path) before dot `d` to as far after it.
    pub fn around(&self, d: &Dot, frac: f64) -> (f64, f64) {
        match self.traces.get(d.trace) {
            Some(t) if t.path => (d.x - frac * t.len() as f64, d.x + frac * t.len() as f64),
            _ => self.x_around(d.x, frac),
        }
    }

    /// The place on trace `trace` for a dot at canvas point `c` of `f`: at the same horizontal
    /// place, or the nearest sample of a path.
    pub fn place_on(&self, trace: usize, f: &Frame, c: [f32; 2]) -> f64 {
        match self.traces.get(trace) {
            Some(t) if t.path => self.nearest_sample(t, f, c).map_or(0.0, |(i, _)| i as f64),
            Some(t) => {
                let x = t.x_range().map_or(f.x_at(c[0]), |(lo, hi)| f.x_at(c[0]).clamp(lo, hi));
                t.bar_at(x, self.log_x()).filter(|_| t.has_bars()).map_or(x, |i| t.data.x[i])
            }
            None => f.x_at(c[0]),
        }
    }

    /// The sample of `t` nearest to canvas point `c`, and how far it is from there.
    pub fn nearest_sample(&self, t: &Trace, f: &Frame, c: [f32; 2]) -> Option<(usize, f32)> {
        let far = |i: usize| {
            let y = t.y_of(self.style, t.data.y[i]);
            let py = if self.on_right(t) { f.py_r(y) } else { f.py(y) };
            (f.px(t.data.x[i]) - c[0]).hypot(py - c[1])
        };
        (0..t.len()).map(|i| (i, far(i))).filter(|(_, d)| d.is_finite()).min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Puts dot `i` on another trace, where it stays at its horizontal place.
    pub fn move_dot(&mut self, i: usize, trace: usize) {
        let (Some(d), Some(to)) = (self.dots.get(i), self.traces.get(trace)) else { return };
        let x = self.dot_reads(d).map_or(d.x, |p| p.0);
        let place = if to.path {
            let far = |i: &usize| (to.data.x[*i] - x).abs();
            (0..to.len()).filter(|i| far(i).is_finite()).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(0) as f64
        } else {
            to.x_range().map_or(x, |(lo, hi)| x.clamp(lo, hi))
        };
        let d = &mut self.dots[i];
        (d.trace, d.x) = (trace, place);
    }

    /// The axes can have one scale: both are in the same unit, neither of them logarithmic.
    pub fn may_be_equal(&self) -> bool {
        self.style == Style::Plot && !self.x_log && !self.y_log && self.x_unit == self.y_unit && !self.x_unit.trim().is_empty()
    }

    /// A unit is as long across as it is up.
    pub fn has_equal_scales(&self) -> bool {
        self.equal && self.may_be_equal()
    }

    /// The channels of a scope over time, and nothing else.
    pub fn is_record(&self) -> bool {
        self.x_unit == "s" && self.y_unit == "V" && self.traces.iter().all(|t| !matches!(t.role, Role::Other(_)) && t.unit == "V")
    }

    /// One channel against another, both in the same unit.
    pub fn is_xy(&self) -> bool {
        self.may_be_equal() && self.traces.iter().any(|t| t.path)
    }

    /// Equal scales leave both of them readable: neither goes four times as far as the other.
    pub fn suits_equal_scales(&self) -> bool {
        let v = self.drawn_view();
        let (w, h) = (v.x1 - v.x0, v.y1 - v.y0);
        self.is_xy() && w.max(h) < 4.0 * w.min(h)
    }

    /// What shows on the page: for equal scales a wider range than that of `view`.
    pub fn view_on_page(&self) -> View {
        if self.has_equal_scales() { render(self, &Look::light()).frame.view } else { self.drawn_view() }
    }

    /// Whether a unit happens to be as long across as it is up, but for a pixel or two.
    fn is_even(&self) -> bool {
        self.may_be_equal() && {
            let f = render(self, &Look::light()).frame;
            (f.longer_up(&f.view) - 1.0).abs() < 0.02
        }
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
    /// The smallest box around both.
    pub fn union(&self, o: Bx) -> Bx {
        Bx { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pen {
    pub width: f32,
    pub color: Rgba,
    /// Lengths of a dash, a gap, a second dash and its gap.
    pub dash: Option<[f32; 4]>,
}

impl Pen {
    pub fn new(width: f32, color: Rgba) -> Self {
        Pen { width, color, dash: None }
    }
    pub fn dashed(mut self, dash: f32, gap: f32) -> Self {
        self.dash = Some([dash, gap, dash, gap]);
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

/// The line a text stands on: where it starts, the way it runs and the way up from it.
pub(crate) struct Baseline {
    pub start: [f32; 2],
    pub dir: [f32; 2],
    pub up: [f32; 2],
}

impl Baseline {
    /// The point `x` along the line and `y` above it.
    pub fn at(&self, x: f32, y: f32) -> [f32; 2] {
        [0, 1].map(|i| self.start[i] + x * self.dir[i] + y * self.up[i])
    }
}

impl Text {
    /// The line under the text, which is `width` long.
    pub(crate) fn baseline(&self, width: f32) -> Baseline {
        /// tan 12°
        const SLANT: f32 = 0.212_556_56;
        let (dir, up) = if self.vertical { ([0.0, -1.0], [-1.0, 0.0]) } else { ([1.0, 0.0], [if self.italic { SLANT } else { 0.0 }, -1.0]) };
        let back = match self.anchor {
            Anchor::Start => 0.0,
            Anchor::Middle => width / 2.0,
            Anchor::End => width,
        };
        Baseline { start: [self.at[0] - back * dir[0], self.at[1] - back * dir[1]], dir, up }
    }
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
    /// Straight strokes of one pen: a hatching.
    Strokes {
        segs: Vec<[[f32; 2]; 2]>,
        pen: Pen,
    },
    /// The area between a line from left to right and the height `base`.
    Area {
        pts: Vec<[f32; 2]>,
        base: f32,
        fill: Rgba,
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
    /// Marks of one shape around the points, `r` the radius of the circle they are as large as.
    Marks {
        at: Vec<[f32; 2]>,
        shape: Marker,
        r: f32,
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

/// The corners of the area between a line and the height `base`.
pub fn area_corners(pts: &[[f32; 2]], base: f32) -> Vec<[f32; 2]> {
    let ends = pts.last().into_iter().chain(pts.first()).map(|q| [q[0], base]);
    pts.iter().copied().chain(ends).collect()
}

/// Slanted strokes across the area between a line and the height `base`, `step` apart: rising to
/// the right, or falling. Those of areas side by side are in line.
fn hatching(pts: &[[f32; 2]], base: f32, step: f32, rising: bool) -> Vec<[[f32; 2]; 2]> {
    let corners = area_corners(pts, base);
    // along a stroke this stays the same: a multiple of the spacing
    let of = |q: [f32; 2]| if rising { q[0] + q[1] } else { q[0] - q[1] };
    let step = step.max(0.5) * std::f32::consts::SQRT_2;
    let mut cuts: BTreeMap<i32, Vec<f32>> = BTreeMap::new();
    for (i, a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        let (from, to) = (of(*a), of(b));
        let (lo, hi) = (from.min(to), from.max(to));
        // a corner two edges share belongs to one of them
        for n in (lo / step).ceil() as i32..(hi / step).ceil() as i32 {
            cuts.entry(n).or_default().push(a[0] + (b[0] - a[0]) * (n as f32 * step - from) / (to - from));
        }
    }
    let ends = |(n, mut xs): (i32, Vec<f32>)| {
        xs.sort_by(f32::total_cmp);
        let at = move |x: f32| [x, if rising { n as f32 * step - x } else { x - n as f32 * step }];
        // in at one edge, out at the next
        xs.chunks(2).filter(|x| x.len() == 2).map(|x| [at(x[0]), at(x[1])]).collect::<Vec<_>>()
    };
    cuts.into_iter().flat_map(ends).collect()
}

impl Prim {
    /// Itself, `dy` further down.
    fn down(self, dy: f32) -> Prim {
        self.shifted(0.0, dy)
    }

    /// Itself, `dx` further to the right and `dy` further down.
    fn shifted(mut self, dx: f32, dy: f32) -> Prim {
        let by = |q: &mut [f32; 2]| *q = [q[0] + dx, q[1] + dy];
        match &mut self {
            Prim::Rect { r, .. } | Prim::Clip(Some(r)) => *r = Bx { x0: r.x0 + dx, y0: r.y0 + dy, x1: r.x1 + dx, y1: r.y1 + dy },
            Prim::Line { pts, .. } | Prim::Poly { pts, .. } | Prim::Dots { pts, .. } | Prim::Marks { at: pts, .. } => pts.iter_mut().for_each(by),
            Prim::Strokes { segs, .. } => segs.iter_mut().flatten().for_each(by),
            Prim::Area { pts, base, .. } => {
                pts.iter_mut().for_each(by);
                *base += dy;
            }
            Prim::Ellipse { c: at, .. } | Prim::Text(Text { at, .. }) => by(at),
            Prim::Clip(None) => {}
        }
        self
    }
}

/// Something in the figure the editor can pick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Note(usize),
    Cursor(usize),
    Dot(usize),
    /// The label of a dot, which moves apart from it.
    DotLabel(usize),
    /// The window of a detail, which moves apart from the part it shows.
    Detail(usize),
    Legend,
    Readout,
    Table,
    Title,
}

impl Item {
    /// What a click on this selects: the dot, for its label.
    pub fn owner(self) -> Item {
        match self {
            Item::DotLabel(i) => Item::Dot(i),
            Item::Detail(i) => Item::Note(i),
            _ => self,
        }
    }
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

/// Where `v` lies from `lo` to `hi`: 0 at `lo`, 1 at `hi`. On a log axis in decades, and a value
/// at or below zero lies far below `lo` (off the plot, never NaN).
pub fn axis_frac(v: f64, lo: f64, hi: f64, log: bool) -> f64 {
    if log && lo > 0.0 && hi > 0.0 {
        let (a, b) = (lo.log10(), hi.log10());
        let lv = if v > 0.0 { v.log10() } else { a - 1e3 * (b - a).abs().max(1.0) };
        (lv - a) / (b - a)
    } else {
        (v - lo) / (hi - lo)
    }
}

/// The value at `f` from `lo` to `hi` (inverse of [`axis_frac`]).
pub fn axis_value(f: f64, lo: f64, hi: f64, log: bool) -> f64 {
    if log && lo > 0.0 && hi > 0.0 { 10f64.powf(lo.log10() + f * (hi.log10() - lo.log10())) } else { lo + f * (hi - lo) }
}

/// `lo..hi` zoomed about `at` by `factor` (below 1 zooms in); in decades on a log axis.
pub fn axis_zoom(lo: f64, hi: f64, at: f64, factor: f64, log: bool) -> (f64, f64) {
    if log && lo > 0.0 && hi > 0.0 && at > 0.0 {
        let (a, b, c) = (lo.ln(), hi.ln(), at.ln());
        ((c - (c - a) * factor).exp(), (c + (b - c) * factor).exp())
    } else {
        (at - (at - lo) * factor, at + (hi - at) * factor)
    }
}

/// `lo..hi` moved by `df` of its span (in decades on a log axis).
pub fn axis_shift(lo: f64, hi: f64, df: f64, log: bool) -> (f64, f64) {
    if log && lo > 0.0 && hi > 0.0 {
        let r = (hi / lo).powf(df);
        (lo * r, hi * r)
    } else {
        let d = (hi - lo) * df;
        (lo + d, hi + d)
    }
}

/// The plot's place on the canvas and the mapping between data and canvas.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame {
    pub canvas: Bx,
    pub plot: Bx,
    pub view: View,
    /// Size factor: 1 on a 1600 x 900 canvas at normal text size.
    pub k: f32,
    /// Size factor of the notes' text: larger than the labels at normal text size, and about as
    /// large on a page set in large type.
    pub note_k: f32,
    /// Logarithmic axes (the view's limits are then above zero).
    pub x_log: bool,
    pub y_log: bool,
    pub r_log: bool,
}

impl Frame {
    pub fn px(&self, x: f64) -> f32 {
        self.plot.x0 + axis_frac(x, self.view.x0, self.view.x1, self.x_log) as f32 * self.plot.w()
    }
    pub fn py(&self, y: f64) -> f32 {
        self.plot.y1 - axis_frac(y, self.view.y0, self.view.y1, self.y_log) as f32 * self.plot.h()
    }
    pub fn x_at(&self, px: f32) -> f64 {
        axis_value(((px - self.plot.x0) / self.plot.w()) as f64, self.view.x0, self.view.x1, self.x_log)
    }
    pub fn y_at(&self, py: f32) -> f64 {
        axis_value(((self.plot.y1 - py) / self.plot.h()) as f64, self.view.y0, self.view.y1, self.y_log)
    }
    /// The right axis: where value `v` is drawn, and the value at a height.
    pub fn py_r(&self, v: f64) -> f32 {
        self.plot.y1 - axis_frac(v, self.view.r0, self.view.r1, self.r_log) as f32 * self.plot.h()
    }
    pub fn r_at(&self, py: f32) -> f64 {
        axis_value(((self.plot.y1 - py) / self.plot.h()) as f64, self.view.r0, self.view.r1, self.r_log)
    }
    pub fn at(&self, p: [f64; 2]) -> [f32; 2] {
        [self.px(p[0]), self.py(p[1])]
    }
    /// `p` moved by `d` canvas pixels, along the axes as they are (linear or log).
    pub fn shift(&self, p: [f64; 2], d: [f32; 2]) -> [f64; 2] {
        [self.x_at(self.px(p[0]) + d[0]), self.y_at(self.py(p[1]) + d[1])]
    }

    /// How many times as long a unit would be up as across, on this plot with the view `v`.
    fn longer_up(&self, v: &View) -> f64 {
        f64::from(self.plot.h()) / (v.y1 - v.y0) * (v.x1 - v.x0) / f64::from(self.plot.w())
    }

    /// `v` with equal scales: a unit as long across as it is up on this plot. The range along
    /// `chosen` stays and the other one follows, about its middle; without one, the range that is
    /// too small for that gets wider.
    pub fn even(&self, v: View, chosen: Option<CursorAxis>) -> View {
        let k = self.longer_up(&v);
        if !(k > 0.0 && k.is_finite()) {
            return v;
        }
        let about = |lo: f64, hi: f64, by: f64, log: bool| axis_zoom(lo, hi, axis_value(0.5, lo, hi, log), by, log);
        let up = chosen.map_or(k > 1.0, |c| c == CursorAxis::X);
        let mut v = v;
        if up {
            (v.y0, v.y1) = about(v.y0, v.y1, k, false);
            // (what is on the right axis stays where it is among the rest)
            (v.r0, v.r1) = about(v.r0, v.r1, k, self.r_log);
        } else {
            (v.x0, v.x1) = about(v.x0, v.x1, 1.0 / k, false);
        }
        v
    }
}

/// A rendered figure.
pub struct Scene {
    pub frame: Frame,
    pub prims: Vec<Prim>,
    /// Pickable items, last drawn last.
    pub hits: Vec<Hit>,
    pub fitted: Fitted,
    /// In black ink: the figure with the line, the marks and the ink each trace was given, and
    /// the look that goes with them.
    pub inked: Option<Box<(Figure, Look)>>,
}

impl Scene {
    /// A page `w` x `h` at scale `k` that holds no figure: bands, graphs.
    fn plain(w: f32, h: f32, k: f32, prims: Vec<Prim>) -> Scene {
        let canvas = Bx::new(0.0, 0.0, w, h);
        let frame = Frame { canvas, plot: canvas, view: View::default(), k, note_k: k, x_log: false, y_log: false, r_log: false };
        Scene { frame, prims, hits: Vec::new(), fitted: Fitted::default(), inked: None }
    }
}

/// What gave way for the boxes around the plot to fit the page: nothing, at the sizes they
/// were made for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted {
    /// The table without its mean, min and max.
    pub lean: bool,
    /// Where the table went, when not where it was put.
    pub moved: Option<Place>,
    /// No room for the line of settings.
    pub info_left_out: bool,
    /// The smallest share of their size the boxes were drawn at.
    pub scale: f32,
}

impl Default for Fitted {
    fn default() -> Self {
        Fitted { lean: false, moved: None, info_left_out: false, scale: 1.0 }
    }
}

// --- layout and drawing ------------------------------------------------------------------------

/// Collects the display list of a page, in the colours of a look.
pub(crate) struct Painter<'a> {
    pub look: &'a Look,
    k: f32,
    pub out: Vec<Prim>,
    hits: Vec<Hit>,
    /// Which of the traces shown have a dot on every sample, for the legend.
    dotted: Vec<usize>,
}

impl<'a> Painter<'a> {
    /// An empty page of scale `k`.
    pub fn new(look: &'a Look, k: f32) -> Self {
        Painter { look, k, out: Vec::new(), hits: Vec::new(), dotted: Vec::new() }
    }

    pub fn rect(&mut self, r: Bx, fill: Option<Rgba>, stroke: Option<Pen>, radius: f32) {
        self.out.push(Prim::Rect { r, fill, stroke, radius });
    }

    pub fn line(&mut self, pts: Vec<[f32; 2]>, pen: Pen) {
        if pts.len() >= 2 {
            self.out.push(Prim::Line { pts, pen });
        }
    }

    pub fn seg(&mut self, a: [f32; 2], b: [f32; 2], pen: Pen) {
        self.line(vec![a, b], pen);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, at: [f32; 2], text: impl Into<String>, size: f32, font: Font, color: Rgba, anchor: Anchor) -> Bx {
        let text = text.into();
        let w = fonts::width(&text, size, font);
        let x0 = match anchor {
            Anchor::Start => at[0],
            Anchor::Middle => at[0] - w / 2.0,
            Anchor::End => at[0] - w,
        };
        let bx = Bx::new(x0, at[1] - fonts::ascent(size, font), x0 + w, at[1] + fonts::descent(size, font));
        // the font of the figure's face, as it was measured in
        let font = font.in_face();
        self.out.push(Prim::Text(Text { at, text, size, font, color, anchor, vertical: false, italic: false, link: None }));
        bx
    }

    /// Text centred vertically on `y` (on half its capital height).
    #[allow(clippy::too_many_arguments)]
    pub fn text_mid(&mut self, x: f32, y: f32, text: impl Into<String>, size: f32, font: Font, color: Rgba, anchor: Anchor) -> Bx {
        self.text([x, y + fonts::cap_height(size, font) / 2.0], text, size, font, color, anchor)
    }

    pub fn last_text(&mut self) -> Option<&mut Text> {
        match self.out.last_mut() {
            Some(Prim::Text(t)) => Some(t),
            _ => None,
        }
    }
}

impl AxisTicks {
    /// The labels as `look` sets them.
    pub(crate) fn labels(self, look: &Look) -> impl Iterator<Item = (f64, String)> {
        self.major.into_iter().map(move |(v, s)| (v, if self.plain { look.plain_number(power_of_ten(s)) } else { look.number(s) }))
    }
}

/// "1e-9" as reports have it, "10^{-9}"; "2e-9" as "2·10^{-9}". Other text stays as it is.
fn power_of_ten(text: String) -> String {
    let Some((m, e)) = text.split_once('e').filter(|(m, e)| m.parse::<f64>().is_ok() && e.parse::<i32>().is_ok()) else { return text };
    match m {
        "1" => format!("10^{{{e}}}"),
        "-1" => format!("-10^{{{e}}}"),
        _ => format!("{m}\u{b7}10^{{{e}}}"),
    }
}

/// About how many horizontal grid lines suit a plot `height` pixels high on a page of scale `k`.
fn grid_lines(height: f32, k: f32) -> f64 {
    (height / (60.0 * k)).clamp(3.0, 12.0) as f64
}

/// The lowest and the highest value of an axis.
type Limits = (f64, f64);

/// Ranges for two vertical axes that take in `left` and `right` and lay the round values of the
/// right one on the grid lines of the left one, as datasheets draw a gain and its phase: those
/// that leave the traces the most height and give both axes numbers that read well, and rather
/// those with zero on zero. `lines`: about how many the plot has. With `keep`, the left range
/// stays as it is, and there may be none for the right one.
fn shared_grid(left: Limits, right: Limits, units: [&str; 2], lines: f64, keep: bool) -> Option<(Limits, Limits)> {
    let zeros = [left, right].iter().all(|r| r.0 <= 0.0 && r.1 >= 0.0);
    let (span_l, span_r) = (left.1 - left.0, right.1 - right.0);
    let mut best: Option<(f64, Limits, Limits)> = None;
    for (sl, _) in chart::round_steps(span_l, units[0], (0.3 * lines, 1.4 * lines), false) {
        // in steps of each axis, value `m` of the right one lies on line `m - d` of the left
        let (a0, a1) = (left.0 / sl, left.1 / sl);
        let counts = if keep { (0.1 * (a1 - a0), a1 - a0) } else { (0.3 * lines, 1.6 * lines) };
        for (sr, _) in chart::round_steps(span_r, units[1], counts, true) {
            let (b0, b1) = (right.0 / sr, right.1 / sr);
            for d in [0.0, (b0 - a0).floor(), (b0 - a0).ceil(), (b1 - a1).floor(), (b1 - a1).ceil()] {
                let (lo, hi) = (a0.min(b0 - d), a1.max(b1 - d));
                if keep && (lo < a0 || hi > a1) {
                    continue;
                }
                // how much of the height each axis's traces have
                let (l, r) = ((a1 - a0) / (hi - lo), (b1 - b0) / (hi - lo));
                let height = (l.min(r).powi(2) + 0.1 * l.max(r)) * if zeros && d == 0.0 { 1.1 } else { 1.0 };
                if best.is_some_and(|b| height <= b.0) {
                    continue;
                }
                let v = View { y0: lo * sl, y1: hi * sl, r0: (lo + d) * sr, r1: (hi + d) * sr, ..View::default() };
                // on this page, and a little on one with room for more lines or fewer
                let reads = |f: f64| steps_together(&v, units, (lines * f).clamp(3.0, 12.0)).map_or(0.6, |s| s.2);
                let score = height * reads(1.0) * (0.8 + (reads(0.5) + reads(0.75) + reads(1.3)) / 15.0);
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, (v.y0, v.y1), (v.r0, v.r1)));
                }
            }
        }
    }
    best.map(|(_, l, r)| (l, r))
}

/// Round steps of the left and the right axis for a plot with about `lines` grid lines, the
/// right one's multiples on the lines of the left one, and how well the two scales read (1 at
/// best): by their numbers, by how many each has, and by how near the lines are to those the left
/// axis takes by itself.
fn steps_together(v: &View, units: [&str; 2], lines: f64) -> Option<(f64, f64, f64)> {
    let left = Axis { unit: units[0].into(), min: v.y0, max: v.y1, ..Axis::default() };
    let usual = chart::ticks(&left, lines).step;
    let per = (v.r1 - v.r0) / (v.y1 - v.y0);
    let few = |lo: f64, hi: f64, step: f64| match ((hi / step).floor() - (lo / step).ceil()) as i64 {
        i64::MIN..=0 => 0.0,
        1 => 0.6,
        2 => 0.8,
        _ => 1.0,
    };
    // far from zero the multiples of a step such as 1.5 no longer look round (12.465, 12.480)
    let plain = |reads: f64, lo: f64, hi: f64, step: f64| if lo.abs().max(hi.abs()) > 25.0 * step { reads.powi(4) } else { reads };
    let mut best: Option<(f64, f64, f64)> = None;
    for (l, reads_l) in chart::round_steps(v.y1 - v.y0, units[0], (0.4 * lines, 2.4 * lines), true) {
        // from one line to the next on the right axis, and the line at its zero in those steps
        let gap = per * l;
        let zero = (v.r0 - v.y0 * per) / gap;
        if !(gap > 0.0 && (zero - zero.round()).abs() < 1e-4) {
            continue;
        }
        let far = (l / usual).log2();
        let near = 1.0 - if far > 0.0 { 0.08 * far } else { -0.12 * far };
        // a value on every line, or on every 2nd to 5th
        for n in 1..=5 {
            if let Some((r, reads_r)) = chart::round_step(gap * n as f64, units[1]) {
                let (reads_l, reads_r) = (plain(reads_l, v.y0, v.y1, l), plain(reads_r, v.r0, v.r1, r));
                let reads = reads_l * reads_r * near * (1.05 - 0.05 * n as f64) * few(v.y0, v.y1, l) * few(v.r0, v.r1, r);
                if reads > best.map_or(0.0, |b| b.2) {
                    best = Some((l, r, reads));
                }
            }
        }
    }
    best
}

/// The ticks of the left and the right axis of a plot with about `lines` grid lines: the right
/// one's on the left one's lines where the two ranges go together (see [`shared_grid`]).
fn y_axes(fig: &Figure, v: &View, lines: f64) -> (AxisTicks, AxisTicks) {
    let (bare_l, bare_r) = (fig.unit_in_title(&fig.y_label), fig.unit_in_title(&fig.right_label));
    let axis = |unit: &str, (min, max): (f64, f64), log: bool, right: bool| {
        let whole = all_whole(fig, unit, |t| fig.on_right(t) == right, |d| &d.y);
        Axis { unit: unit.into(), log, min, max, whole, ..Axis::default() }
    };
    let left = axis(&fig.y_unit, (v.y0, v.y1), fig.log_y(), false);
    let right = axis(&fig.right_unit, (v.r0, v.r1), fig.log_right(), true);
    let both = fig.has_right() && fig.has_left() && !fig.log_y() && !fig.log_right();
    if let Some((l, r, _)) = both.then(|| steps_together(v, [&fig.y_unit, &fig.right_unit], lines)).flatten() {
        let every = |axis: &Axis, step: f64, bare: bool| label_ticks(chart::ticks_every(axis, step), axis, bare);
        return (every(&left, l, bare_l), every(&right, r, bare_r));
    }
    let left = if fig.has_equal_scales() { square_ticks(v, chart::ticks(&left, lines), &left, bare_l) } else { axis_ticks(&left, lines, bare_l) };
    (left, axis_ticks(&right, lines, bare_r))
}

/// The ticks `t` of one of two axes with equal scales: both have the prefix that suits the larger
/// numbers.
fn square_ticks(v: &View, t: Ticks, axis: &Axis, bare: bool) -> AxisTicks {
    let magnitude = [v.x0, v.x1, v.y0, v.y1].into_iter().map(f64::abs).fold(0.0, f64::max);
    label_ticks(Ticks { magnitude, minor: Vec::new(), ..t }, axis, bare)
}

/// The ticks of the axis across, `bare`: without the unit. With equal scales they are as far
/// apart as those of the left axis, so that the grid is one of squares.
fn x_ticks(fig: &Figure, f: &Frame, k: f32, bare: bool) -> AxisTicks {
    if let Some(t) = Bars::of(fig).and_then(|b| b.ticks(fig, f, k, bare)) {
        return t;
    }
    let axis = x_axis(fig, &f.view);
    let left = || y_axes(fig, &f.view, grid_lines(f.plot.h(), k)).0.major;
    let step = |t: Vec<(f64, String)>| t.get(1).zip(t.first()).and_then(|(b, a)| chart::round_step(b.0 - a.0, &fig.y_unit));
    match fig.has_equal_scales().then(left).and_then(step) {
        Some((step, _)) => square_ticks(&f.view, chart::ticks_every(&axis, step), &axis, bare),
        None => axis_ticks(&axis, (f.plot.w() / (110.0 * k)).clamp(3.0, 14.0) as f64, bare),
    }
}

/// The axis across a plot.
fn x_axis(fig: &Figure, v: &View) -> Axis {
    let whole = all_whole(fig, &fig.x_unit, |_| true, |d| &d.x);
    Axis { unit: fig.x_unit.clone(), log: fig.log_x(), min: v.x0, max: v.x1, whole, ..Axis::default() }
}

/// Whether the numbers of an axis are whole ones without a unit: counts, codes, sample numbers
/// (of many, a few thousand are looked at).
fn all_whole<'a>(fig: &'a Figure, unit: &str, on: impl Fn(&Trace) -> bool, of: impl Fn(&'a Samples) -> &'a [f64]) -> bool {
    let some = |v: &'a [f64]| v.iter().step_by(v.len() / 4000 + 1).filter(|v| v.is_finite());
    let mut values = fig.visible().filter(|(_, t)| on(t)).flat_map(|(_, t)| some(of(&t.data))).peekable();
    unit.trim().is_empty() && values.peek().is_some() && values.all(|v| v.fract() == 0.0)
}

/// The time grid of the scope style as (step, anchor): one line per division from the record's
/// centre while the whole record shows, round steps from zero once zoomed.
fn scope_x_grid(fig: &Figure) -> (f64, f64) {
    let span = fig.view.x1 - fig.view.x0;
    // the record's own channels decide, not a simulation or another record laid over them
    let own = |t: &&Trace| t.visible && matches!(t.role, Role::Ch1 | Role::Ch2 | Role::Math);
    let record = fig.traces.iter().filter(own).filter_map(Trace::x_range).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
    if let Some((d0, d1)) = record.or_else(|| fig.data_x()) {
        let whole = (fig.view.x0 - d0).abs() < span * 1e-6 && (fig.view.x1 - d1).abs() < span * 1e-6;
        if whole && fig.x_per_div > 0.0 && (4.0..=40.0).contains(&(span / fig.x_per_div)) {
            // from the trigger point when it shows, so the labels are round; else the centre
            let anchor = if fig.view.x0 <= 0.0 && fig.view.x1 >= 0.0 { 0.0 } else { (d0 + d1) / 2.0 };
            return (fig.x_per_div, anchor);
        }
    }
    (ceil_125((span / 12.0).max(1e-15)), 0.0)
}

/// The step of its lines across: a division, or more while many show.
fn scope_y_grid(v: &View) -> f64 {
    let span = v.y1 - v.y0;
    if span <= 16.0 { 1.0 } else { ceil_125(span / 8.0) }
}

/// The scope's settings as they go with the figure's grid: in the scope style a division is as
/// the grid has it, also when the figure is zoomed in or a trace has another scale than on the
/// scope.
fn drawn_info(fig: &Figure) -> Vec<Info> {
    let mut items = fig.info.clone();
    if fig.style != Style::Scope {
        return items;
    }
    let (x, y) = (scope_x_grid(fig).0, scope_y_grid(&fig.view));
    for it in &mut items {
        let per = match it.role {
            Some(r) => fig.traces.iter().find(|t| t.role == r).map(|t| si(t.per_div * y, &t.unit)),
            None => (it.tag == "H").then(|| si(x, &fig.x_unit)),
        };
        if let Some(per) = per {
            let words: Vec<String> = it.text.split("  ").map(|w| if w.ends_with("/div") { format!("{per}/div") } else { w.to_string() }).collect();
            it.text = words.join("  ");
        }
    }
    items
}

/// The scope's settings with the names of the traces shown, so that they tell which is which as
/// a legend does; none where a trace has no item there.
fn named_info(fig: &Figure) -> Option<Vec<Info>> {
    if fig.style != Style::Scope || !fig.visible().all(|(_, t)| fig.info.iter().any(|it| it.role == Some(t.role))) {
        return None;
    }
    let name = |it: &Info| fig.visible().find(|(_, t)| Some(t.role) == it.role).map(|(_, t)| t.name.trim().to_string());
    let named = |it: &Info| match name(it).filter(|n| !n.is_empty()) {
        // "CH1" is what the 1 stands for
        Some(n) if n == format!("CH{}", it.tag) => Info { tag: n, ..it.clone() },
        Some(n) if !it.text.starts_with(&n) => Info { text: format!("{n}  {}", it.text), ..it.clone() },
        _ => it.clone(),
    };
    Some(fig.info.iter().map(named).collect())
}

/// The points to draw for the visible part of a trace: all of them when few, otherwise the
/// first, lowest, highest and last of every column, so narrow peaks survive. With `log`, the
/// columns are as wide as on a log axis.
pub fn decimate(t: &Trace, x0: f64, x1: f64, columns: usize, log: bool) -> Vec<(f64, f64)> {
    let n = t.data.x.len().min(t.data.y.len());
    decimate_xy(&t.data.x[..n], &t.data.y[..n], x0, x1, columns, log)
}

/// [`decimate`] on samples `x`, `y` (x ascending).
fn decimate_xy(x: &[f64], y: &[f64], x0: f64, x1: f64, columns: usize, log: bool) -> Vec<(f64, f64)> {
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
    let log = log && x0 > 0.0 && x1 > x0;
    let (l0, lspan) = if log { (x0.ln(), (x1.ln() - x0.ln()).max(f64::MIN_POSITIVE)) } else { (0.0, 1.0) };
    let span = (x1 - x0).max(f64::MIN_POSITIVE);
    let col = |v: f64| {
        let f = match log {
            true if v > 0.0 => (v.ln() - l0) / lspan,
            true => -1.0,
            false => (v - x0) / span,
        };
        (f * columns as f64).floor() as i64
    };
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
/// dense, the lowest and highest of each column (as wide as on a log axis with `log`).
pub fn trace_points(t: &Trace, x0: f64, x1: f64, columns: usize, log: bool) -> Vec<(f64, f64)> {
    if t.path {
        return path_points(t, x0, x1, columns);
    }
    let d = &t.data;
    let n = d.x.len().min(d.y.len());
    if matches!(t.curve, Curve::Lines | Curve::Bars) || n < 4 {
        return decimate(t, x0, x1, columns, log);
    }
    let sigma = t.smooth.clamp(0.5, 60.0) as f64;
    let reach = if t.curve == Curve::Smooth { (3.0 * sigma).ceil() as usize } else { SINC_REACH };
    let (first, last) = (t.lower(x0), t.lower(x1));
    let a = first.saturating_sub(1 + reach);
    let b = (last + 1 + reach).min(n);
    if b < a + 4 {
        return decimate(t, x0, x1, columns, log);
    }
    let (x, y) = (&d.x[a..b], &d.y[a..b]);
    match t.curve {
        Curve::Smooth => decimate_xy(x, &gaussian(y, sigma), x0, x1, columns, log),
        _ => {
            // only where there are fewer samples than pixels to fill in
            let shown = (last - first).max(1);
            match (shown * 2 < columns).then(|| sinc_fill(x, y, (columns / shown).clamp(2, 32))).flatten() {
                Some((x, y)) => decimate_xy(&x, &y, x0, x1, columns, log),
                None => decimate(t, x0, x1, columns, log),
            }
        }
    }
}

/// The most samples a path is drawn with; of a longer one, every so many.
const PATH_MOST: usize = 20_000;

/// [`trace_points`] of a path: its samples in their order, without those that lie on the one
/// before, and with a gap where it runs outside `x0` to `x1`.
fn path_points(t: &Trace, x0: f64, x1: f64, columns: usize) -> Vec<(f64, f64)> {
    let n = t.len();
    let every = n.div_ceil(PATH_MOST).max(1);
    let of = |v: &[f64]| -> Vec<f64> { v[..n].iter().copied().step_by(every).collect() };
    let (mut x, mut y) = (of(&t.data.x), of(&t.data.y));
    match t.curve {
        Curve::Smooth => {
            let sigma = (t.smooth.clamp(0.5, 60.0) as f64 / every as f64).max(0.5);
            (x, y) = (gaussian(&x, sigma), gaussian(&y, sigma));
        }
        // rounded off where the samples are few: each coordinate by itself over their count
        Curve::Sinc if (4..2 * columns).contains(&n) => {
            let count: Vec<f64> = (0..n).map(|i| i as f64).collect();
            let up = (4 * columns / n).clamp(2, 16);
            if let (Some((_, a)), Some((_, b))) = (sinc_fill(&count, &x, up), sinc_fill(&count, &y, up)) {
                (x, y) = (a, b);
            }
        }
        _ => {}
    }
    let side = |v: f64| i32::from(v > x1) - i32::from(v < x0);
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(x.len());
    for i in 0..x.len() {
        // outside with both of its neighbours
        let near = [i.saturating_sub(1), (i + 1).min(x.len() - 1)];
        let away = side(x[i]) != 0 && near.iter().all(|&j| side(x[j]) == side(x[i]));
        let q = if away || !x[i].is_finite() { (x[i], f64::NAN) } else { (x[i], y[i]) };
        match out.last() {
            Some(last) if last.1.is_nan() && q.1.is_nan() || *last == q => {}
            _ => out.push(q),
        }
    }
    out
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

/// How strong the colour of a filled trace is under its line.
const AREA_INK: f32 = 0.28;
/// Between the strokes of a hatched one, at k = 1.
const HATCH: f32 = 8.0;

/// The area between the line of a filled trace and the height `base`, in the colour `c`.
fn area_under(pts: &[[f32; 2]], base: f32, shade: Shade, c: Rgba, k: f32) -> Prim {
    match shade {
        Shade::Tint => Prim::Area { pts: pts.to_vec(), base, fill: c.alpha(AREA_INK) },
        _ => Prim::Strokes { segs: hatching(pts, base, HATCH * k, shade == Shade::Rising), pen: Pen::new(1.2 * k, c) },
    }
}

/// Lays the figure out on its canvas and draws it.
pub fn render(fig: &Figure, look: &Look) -> Scene {
    fonts::with_face(fig.face, || {
        if !look.mono {
            return render_in_face(fig, look);
        }
        let inked = in_black(fig, look);
        let scene = render_in_face(&inked.0, &inked.1);
        Scene { inked: Some(Box::new(inked)), ..scene }
    })
}

/// `fig` as black ink draws it, and the look for it. Each trace shown gets a line of its own:
/// solid, dashed, dash-dotted or dotted, then the same in grey; one too restless for a pattern to
/// show is solid, in black or a grey of its own. Of several, those whose samples stand apart get
/// marks of their own too. Traces each in a band of its own are all solid and black. What a
/// calculated curve lies over is grey, for the curve to show on it in black. Lines and marks set
/// by hand stay; colours rest.
fn in_black(fig: &Figure, look: &Look) -> (Figure, Look) {
    let (mut out, mut look) = (fig.clone(), look.clone());
    out.cursors.iter_mut().for_each(|c| c.color = None);
    out.dots.iter_mut().for_each(|d| d.color = None);
    out.notes.iter_mut().for_each(|n| n.color = None);
    const LINES: [LineStyle; 4] = [LineStyle::Solid, LineStyle::Dashed, LineStyle::DashDot, LineStyle::Dotted];
    const MARKS: [(Marker, bool); 6] =
        [(Marker::Circle, false), (Marker::Square, true), (Marker::Triangle, false), (Marker::Diamond, true), (Marker::Circle, true), (Marker::Square, false)];
    let shown: Vec<usize> = fig.visible().map(|(i, _)| i).collect();
    // (bars worked out stand beside the measured ones, not over them)
    let under: Vec<usize> = shown.iter().filter(|i| !fig.traces[**i].has_bars()).filter_map(|&i| fig.lies_over(i)).collect();
    let bands = in_own_bands(fig);
    let mut lines: Vec<(LineStyle, Rgba)> = Vec::new();
    // the filled ones: the first solid, what is worked out after what is measured
    let is_shaded = |t: &Trace| t.area && !t.path || t.has_bars();
    let mut filled: Vec<usize> = shown.iter().copied().filter(|i| is_shaded(&fig.traces[*i])).collect();
    filled.sort_by_key(|i| fig.traces[*i].is_calculated());
    let mut marks: Vec<(Marker, bool)> = shown.iter().map(|&i| &fig.traces[i]).filter(|t| t.marker.is_shape()).map(|t| (t.marker, t.hollow)).collect();
    // the lines set by hand first: the others keep clear of them
    let by_hand = |i: &usize| !matches!(fig.traces[*i].line, LineStyle::Auto);
    let (set, open): (Vec<usize>, Vec<usize>) = shown.iter().copied().partition(by_hand);
    for i in set.into_iter().chain(open) {
        let t = &fig.traces[i];
        let (restless, apart) = drawn_like(fig, t);
        let inks = &INKS[usize::from(under.contains(&i))..];
        let shaded = is_shaded(t);
        let offered: Vec<(LineStyle, Rgba)> = match t.line {
            // (a filled one is told by its shade)
            LineStyle::Auto if bands || t.area || shaded => vec![(LineStyle::Solid, inks[0])],
            line if t.has_bars() => vec![(line, inks[0])],
            LineStyle::Auto if restless => inks.iter().map(|c| (LineStyle::Solid, *c)).collect(),
            LineStyle::Auto => inks[..2].iter().flat_map(|c| LINES.map(|l| (l, *c))).collect(),
            line => inks.iter().map(|c| (line, *c)).collect(),
        };
        let pick = offered.iter().find(|o| !lines.contains(o)).or(offered.first()).copied().unwrap_or((LineStyle::Solid, inks[0]));
        lines.push(pick);
        let o = &mut out.traces[i];
        (o.line, o.color) = (pick.0, Some(pick.1));
        if let Some(nth) = filled.iter().position(|k| *k == i) {
            o.shade = [Shade::Tint, Shade::Rising, Shade::Falling][nth % 3];
        }
        if pick.1 != INKS[0] {
            // a grey line looks thinner than a black one as wide
            o.width *= 1.25;
        }
        if t.marker == Marker::Auto && shown.len() > 1 && !bands {
            let free = MARKS.iter().find(|m| !marks.contains(m)).filter(|_| apart && !t.area && !shaded);
            if let Some(m) = free {
                (o.marker, o.hollow) = *m;
                marks.push(*m);
            } else if t.line != LineStyle::Off {
                o.marker = Marker::None;
            }
        }
        match t.role {
            Role::Ch1 => look.traces[0] = pick.1,
            Role::Ch2 => look.traces[1] = pick.1,
            Role::Math => look.traces[2] = pick.1,
            Role::Other(k) => look.extra[k as usize % 6] = pick.1,
            Role::Ink => {}
        }
    }
    (out, look)
}

/// How a trace shows on the figure's plot: whether it runs up and down so tightly that a pattern of
/// dashes would not show (noise, many periods, a path round and round), and whether its samples
/// stand far enough apart for a mark on each.
fn drawn_like(fig: &Figure, t: &Trace) -> (bool, bool) {
    if t.has_bars() {
        return (false, false);
    }
    let v = fig.drawn_view();
    let (k, _) = page_scale(fig.width, fig.height, 1.0);
    // about the plot's size at k = 1
    let (w, h) = (0.85 * f64::from(fig.width) / f64::from(k), 0.65 * f64::from(fig.height) / f64::from(k));
    let (lo, hi, log) = if fig.on_right(t) { (v.r0, v.r1, fig.log_right()) } else { (v.y0, v.y1, fig.log_y()) };
    let at = |(x, y): (f64, f64)| [axis_frac(x, v.x0, v.x1, fig.log_x()) * w, axis_frac(t.y_of(fig.style, y), lo, hi, log) * h];
    let pts: Vec<[f64; 2]> = trace_points(t, v.x0, v.x1, w as usize, fig.log_x()).into_iter().map(at).filter(|q| q[1].is_finite() && q[1].abs() < 20.0 * h).collect();
    let far = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    let long: f64 = if t.path { pts.windows(2).map(|p| far(p[0], p[1])).sum() } else { pts.first().zip(pts.last()).map_or(0.0, |(a, b)| b[0] - a[0]) };
    let apart = pts.len() >= 3 && t.curve != Curve::Sinc && long / pts.len() as f64 > 24.0;
    if t.path {
        return (!apart, apart);
    }
    // in stretches three dashes wide: one is a muddle where the line is far longer than from its
    // lowest to its highest and back
    const STRETCH: f64 = 40.0;
    let (mut stretches, mut muddles) = (0usize, 0usize);
    let mut end = |len: f64, b: [f64; 4]| {
        stretches += 1;
        muddles += usize::from(len > 2.0 * (b[1] - b[0] + 2.0 * (b[3] - b[2])).max(1.0));
    };
    let mut now: Option<(f64, f64, [f64; 4])> = None;
    for p in pts.windows(2) {
        let (a, b) = (p[0], p[1]);
        let n = ((a[0] + b[0]) / 2.0 / STRETCH).floor();
        let of = [a[0].min(b[0]), a[0].max(b[0]), a[1].min(b[1]), a[1].max(b[1])];
        now = Some(match now.take() {
            Some((m, len, e)) if m == n => (m, len + far(a, b), [e[0].min(of[0]), e[1].max(of[1]), e[2].min(of[2]), e[3].max(of[3])]),
            before => {
                if let Some((_, len, e)) = before {
                    end(len, e);
                }
                (n, far(a, b), of)
            }
        });
    }
    if let Some((_, len, e)) = now {
        end(len, e);
    }
    (muddles * 10 > stretches, apart)
}

/// Scope style: each of several traces lies in a band of its own, so its flag at the left is all
/// it takes to tell it from the others.
fn in_own_bands(fig: &Figure) -> bool {
    let v = fig.drawn_view();
    let mut bands: Vec<(f64, f64)> = Vec::new();
    for (_, t) in fig.visible() {
        let Some((lo, hi)) = t.extent(v.x0, v.x1).map(|(a, b)| (t.y_of(fig.style, a), t.y_of(fig.style, b))) else { return false };
        bands.push((lo.min(hi), lo.max(hi)));
    }
    bands.sort_by(|a, b| a.0.total_cmp(&b.0));
    fig.style == Style::Scope && bands.len() > 1 && bands.windows(2).all(|w| w[0].1 < w[1].0)
}

/// The page's scale (1 on a 1600-pixel-wide page), and the text size within it.
fn page_scale(width: u32, height: u32, text: f32) -> (f32, f32) {
    let (w, h) = (width.max(200) as f32, height.max(150) as f32);
    ((w.min(h * 16.0 / 9.0) / 1600.0).max(0.25), text.clamp(TEXT_MIN, TEXT_MAX))
}

/// Text sizes in canvas pixels at scale 1: the axis labels, the axis titles and the title.
const TICK_PX: f32 = 15.0;
const AXIS_PX: f32 = 16.0;
const TITLE_PX: f32 = 30.0;

/// The text sizes a figure takes, as factors.
pub const TEXT_MIN: f32 = 0.5;
pub const TEXT_MAX: f32 = 3.0;

/// A figure's page: its size in pixels, the size of its text, and how wide it prints.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub width: u32,
    pub height: u32,
    pub text: f32,
    pub print_cm: f32,
}

impl Page {
    /// Points per canvas pixel at scale 1, with the page printed `print_cm` wide.
    fn point(&self) -> f32 {
        let (page_k, _) = page_scale(self.width, self.height, 1.0);
        page_k * self.print_cm.max(0.1) / 2.54 * 72.0 / self.width.max(200) as f32
    }

    /// How large the axis labels and the title print, in points.
    pub fn points(&self) -> (f32, f32) {
        let (_, text) = page_scale(self.width, self.height, self.text);
        (TICK_PX * text * self.point(), TITLE_PX * head_text(text) * self.point())
    }

    /// Canvas pixels per printed inch.
    pub fn dpi(&self) -> f32 {
        self.width as f32 / (self.print_cm.max(0.1) / 2.54)
    }

    /// The label sizes the page can print, in points.
    pub fn point_range(&self) -> (f32, f32) {
        (TICK_PX * TEXT_MIN * self.point(), TICK_PX * TEXT_MAX * self.point())
    }

    /// The size a note's text of `size` prints at, in points, and the size that prints at
    /// `points`.
    pub fn note_points(&self, size: f32) -> f32 {
        let (_, text) = page_scale(self.width, self.height, self.text);
        size * note_text_scale(text) * self.point()
    }

    pub fn note_size(&self, points: f32) -> f32 {
        points / self.note_points(1.0)
    }

    /// The page with its labels printed at `points`, as far as the text sizes go.
    pub fn with_points(self, points: f32) -> Page {
        Page { text: (points / (TICK_PX * self.point())).clamp(TEXT_MIN, TEXT_MAX), ..self }
    }
}

impl Figure {
    pub fn page(&self) -> Page {
        Page { width: self.width, height: self.height, text: self.text, print_cm: self.print_cm }
    }

    pub fn set_page(&mut self, p: Page) {
        (self.width, self.height, self.text, self.print_cm) = (p.width, p.height, p.text, p.print_cm);
    }
}

fn render_in_face(fig: &Figure, look: &Look) -> Scene {
    // the table and the settings line come with their numbers written (the traces are shared)
    let mut set = fig.clone();
    set.table.retain(Row::shows);
    for r in &mut set.table {
        r.name = fig.row_name(r).into_owned();
        for v in std::iter::once(&mut r.value).chain(&mut r.stats) {
            *v = look.value(std::mem::take(v));
        }
    }
    set.info = drawn_info(fig);
    for it in &mut set.info {
        it.text = look.number(std::mem::take(&mut it.text));
    }
    // the measuring arrows with their ends on the traces, and their values
    for (n, own) in set.notes.iter_mut().zip(&fig.notes).filter(|(n, _)| n.kind == NoteKind::Measure) {
        [n.a, n.b] = fig.ends_of(own);
        n.text = fig.span_text(own, look);
    }
    let fig = &set;
    let (w, h) = (fig.width.max(200) as f32, fig.height.max(150) as f32);
    let (page_k, text) = page_scale(fig.width, fig.height, fig.text);
    let k = page_k * text;
    // the bands, the margins and the title grow at half the pace of the labels, which leaves the
    // room to the plot on a page set in large type
    let head_k = page_k * head_text(text);
    let mut p = Painter::new(look, k);
    let canvas = Bx::new(0.0, 0.0, w, h);
    p.rect(canvas, Some(look.page), None, 0.0);
    let pad = 28.0 * head_k;

    // bands: they carry the app's mark, so they keep its face
    p.k = head_k;
    let mut top = 0.0;
    if fig.header {
        top = fonts::with_face(Face::Sans, || header(&mut p, &fig.source, w, pad));
    }
    let mut bottom = h;
    if fig.footer {
        bottom = fonts::with_face(Face::Sans, || footer(&mut p, w, h, pad));
    }
    p.k = k;

    // title and subtitle, on more lines where they are wider than the page
    let content_w = w - 2.0 * pad;
    let mut y = top + pad * 0.85;
    let title = fig.title.trim();
    if !title.is_empty() {
        let (size, lines) = fit_text(title, TITLE_PX * head_k, Font::Bold, content_w);
        let mut hit: Option<Bx> = None;
        for (i, l) in lines.into_iter().enumerate() {
            let base = y + fonts::ascent(size, Font::Bold) + i as f32 * size * 1.18;
            let b = p.text([pad, base], l, size, Font::Bold, look.ink, Anchor::Start);
            hit = Some(hit.map_or(b, |a| a.union(b)));
        }
        if let Some(b) = hit {
            p.hits.push(Hit { item: Item::Title, bx: b.expand(4.0 * head_k), seg: None });
            y = b.y1 + 4.0 * head_k;
        }
    }
    let subtitle = fig.subtitle.trim();
    if !subtitle.is_empty() {
        // never smaller than the labels
        let (size, lines) = fit_text(subtitle, (17.0 * head_k).max(TICK_PX * k), Font::Regular, content_w);
        let top_y = y;
        for (i, l) in lines.into_iter().enumerate() {
            let base = top_y + fonts::ascent(size, Font::Regular) + i as f32 * size * 1.3;
            y = p.text([pad, base], l, size, Font::Regular, look.muted, Anchor::Start).y1;
        }
    }
    let plot_top = if title.is_empty() && subtitle.is_empty() { top + pad } else { y + 18.0 * head_k };

    let tick_size = TICK_PX * k;
    let axis_size = AXIS_PX * k;
    let info_h = 28.0 * k;
    let content_bottom = bottom - pad * 0.7;
    let avail_h = (content_bottom - plot_top).max(1.0);
    let has_traces = fig.visible().next().is_some();
    let show_table = !fig.table.is_empty() && fig.table_place != Place::Off;
    let has_stats = fig.table_stats && fig.table.iter().any(|r| !r.stats.is_empty());
    let show_info = fig.show_info && !fig.info.is_empty();
    let x_title = fig.style == Style::Plot && !fig.x_label.is_empty();
    // (equal scales: one of the ranges wider, for the plot it comes to)
    let asked = fig.drawn_view();
    let view = Cell::new(asked);
    let (log_x, log_y, log_r) = (fig.log_x(), fig.log_y(), fig.log_right());
    let (has_left, has_right) = (fig.has_left(), fig.has_right());
    let axis_colours = axis_colours(fig, look);

    // the cursor read-out: its values in columns, or closed up where that leaves the plot more
    // room; in a box wider than two fifths of the page, each value on a line of its own
    let readouts = fig.readout_boxes(look, |lines| readout_size(lines, k, look.hantek, false)[0] > 0.4 * content_w);
    let has_readout = !readouts[0].is_empty() && fig.readout != Place::Off;
    let strips = if has_readout { Strip::ways(fig, look) } else { Vec::new() };
    let legend_wh = legend_size(fig, look, k);
    let legend = fig.legend_at();
    let legend_side = has_traces && legend == Place::Right;
    // the table at k = 1, with its statistics and without
    let lean_table = TableFit::new(fig, false);
    let full_table = if has_stats { TableFit::new(fig, true) } else { lean_table };
    let pick = |stats: bool, k: f32, groups: usize| (if stats { full_table } else { lean_table }).at(k, groups);

    // the scope style's labels hold for any height; a plot's are counted for its height
    let scope_labels: Vec<(f64, String, Rgba)> = if fig.style == Style::Scope { scope_y_labels(fig, look) } else { Vec::new() };
    let y_labels = |plot_h: f32| -> AxisLabels {
        match fig.style {
            Style::Plot if !has_left => AxisLabels::default(),
            Style::Plot => AxisLabels::new(y_axes(fig, &view.get(), grid_lines(plot_h, k)).0, &fig.y_label, look, axis_colours[0]),
            Style::Scope => AxisLabels { ticks: scope_labels.clone(), title: String::new() },
        }
    };
    let r_labels = |plot_h: f32| -> AxisLabels {
        if !has_right {
            return AxisLabels::default();
        }
        AxisLabels::new(y_axes(fig, &view.get(), grid_lines(plot_h, k)).1, &fig.right_label, look, axis_colours[1])
    };
    let widest = |labels: &AxisLabels| labels.ticks.iter().map(|(_, s, _)| fonts::width(s, tick_size, Font::Mono)).fold(0.0, f32::max);
    // while weighing the ways to fit the boxes: the labels of a plot about as high as it gets
    let rough_w = [widest(&y_labels(avail_h * 0.6)), widest(&r_labels(avail_h * 0.6))];

    // where everything goes for one way of fitting the boxes; `exact`, with the labels for the
    // plot's height
    let geometry = |fit: &Fit, exact: bool| -> Geo {
        let table = pick(has_stats && !fit.lean, k * fit.shrink, fit.groups);
        let table_wh = if fit.table == Place::Off { [0.0; 2] } else { [table.total_width(), table.height()] };
        // what goes under the plot, from the bottom up
        let mut yb = content_bottom;
        let info_y = (show_info && fit.info).then(|| {
            let rows = fit.info_rows.max(1) as f32;
            yb -= (info_h * rows + INFO_ROW_GAP * k * (rows - 1.0)) * fit.info_scale;
            let at = yb;
            yb -= 14.0 * k;
            at
        });
        if fit.table == Place::Below {
            yb -= table_wh[1] + 10.0 * k;
        }
        if fit.readout == ReadoutAt::Below {
            yb -= strips.get(fit.strip).map_or(0.0, |s| s.size[1] * k * fit.strip_scale) + 10.0 * k;
        }
        if fit.legend == LegendAt::Below {
            yb -= 30.0 * k;
        }
        yb -= tick_size * 1.9;
        if x_title {
            yb -= axis_size * 1.5;
        }
        let plot_bottom = yb.max(plot_top + LEAST_PLOT[1] * k);
        // the labels on the left, and the right axis's labels and title
        let (y_ticks, r_ticks) = if exact { (y_labels(plot_bottom - plot_top), r_labels(plot_bottom - plot_top)) } else { Default::default() };
        let (label_w, r_label_w) = if exact { (widest(&y_ticks), widest(&r_ticks)) } else { (rough_w[0], rough_w[1]) };
        let mut xl = pad + label_w + 12.0 * k;
        if fig.style == Style::Plot && has_left && !fig.y_label.is_empty() {
            xl += axis_size * 1.6;
        }
        if fig.style == Style::Scope {
            // room for the channel flags
            xl += 26.0 * k;
        }
        let right_room = if has_right { r_label_w + 12.0 * k + if fig.right_label.is_empty() { 0.0 } else { axis_size * 1.6 } } else { 0.0 };
        // beside the plot, one under the other: the table, the cursor read-out, the legend
        let readout_side = has_readout && fit.readout == ReadoutAt::Beside;
        let side_k = k * fit.side;
        let readout_wh = readout_size(&readouts[usize::from(fit.lined_up)], side_k, look.hantek, readout_side);
        let legend_wh = legend_size(fig, look, side_k);
        let side: Vec<[f32; 2]> =
            [(fit.table == Place::Right, table_wh), (readout_side, readout_wh), (legend_side, legend_wh)].into_iter().filter(|(on, _)| *on).map(|(_, s)| s).collect();
        let side_w = side.iter().map(|s| s[0]).fold(0.0, f32::max);
        let mut xr = w - pad - right_room;
        if side_w > 0.0 {
            xr -= side_w + 22.0 * k;
        }
        let plot = Bx::new(xl, plot_top, xr.max(xl + LEAST_PLOT[0] * k), plot_bottom);
        let below_x_labels = plot.y1 + tick_size * 1.9 + if x_title { axis_size * 1.5 } else { 0.0 };
        // what goes under the plot may reach under the labels at its sides
        let below = [pad, if side_w > 0.0 { plot.x1 + right_room } else { w - pad }];
        let short = (plot.y1 - yb).max(plot.x1 - xr);
        Geo { plot, y_ticks, r_ticks, right_room, side_w, table, table_wh, readout_side, readout_wh, legend_wh, info_y, below_x_labels, below, short }
    };

    // The ways to fit the boxes, each weighed by what is left of the plot and how large the
    // boxes stay; the first of two that weigh about the same wins. The table goes beside the
    // plot or under it (in groups side by side), with its statistics or without; a read-out or
    // legend placed "Auto" goes in a corner of the plot, or under or beside it, the legend also
    // into the line of settings. A box gets smaller than at 80 % text, or than half the figure's
    // text, only where nothing else fits.
    let floor = (0.8 / text).clamp(0.5, 1.0);
    let mut start = Fit {
        table: Place::Off,
        lean: !has_stats,
        groups: 1,
        shrink: 1.0,
        side: 1.0,
        legend: if has_traces && legend == Place::Below { LegendAt::Below } else { LegendAt::Corner },
        readout: match fig.readout {
            Place::Right if has_readout => ReadoutAt::Beside,
            Place::Below if has_readout => ReadoutAt::Below,
            _ => ReadoutAt::Corner,
        },
        strip: 0,
        strip_scale: 1.0,
        lined_up: true,
        info: true,
        info_rows: 1,
        info_scale: 1.0,
    };
    // the line of settings spans the page: one row, a little smaller where that does it, or more;
    // the same with the traces' names in it, for a legend
    let info_x0 = geometry(&start, false).plot.x0;
    let fit_info = |items: &[Info]| if show_info { info_fit(items, look, k, info_x0, w - pad) } else { (1, 1.0) };
    (start.info_rows, start.info_scale) = fit_info(&fig.info);
    let named = named_info(fig).filter(|_| show_info);
    let named_fit = named.as_deref().map(fit_info);
    let want = if fig.table_place == Place::Auto { Place::Right } else { fig.table_place };
    let mut tables: Vec<(Place, bool, usize)> = Vec::new();
    if show_table {
        let stats_first: &[bool] = if has_stats { &[true, false] } else { &[false] };
        for &stats in stats_first {
            if want != Place::Below {
                tables.push((want, stats, 1));
            }
        }
        // a table put in a corner it would crowd goes beside the plot or under it
        if want.inside() {
            for &stats in stats_first {
                tables.push((Place::Right, stats, 1));
            }
        }
        if want != Place::Off {
            for groups in 1..=3 {
                for &stats in stats_first {
                    tables.push((Place::Below, stats, groups));
                }
            }
        }
    } else {
        tables.push((Place::Off, !has_stats, 1));
    }
    let readout_auto = has_readout && fig.readout == Place::Auto;
    let legend_auto = has_traces && legend == Place::Auto;
    let readout_titled = readouts.each_ref().map(|lines| readout_size(lines, k, look.hantek, true));
    let readout_plain = readouts.each_ref().map(|lines| readout_size(lines, k, look.hantek, false));
    let line_ups: &[bool] = if readout_plain[1][0] > readout_plain[0][0] { &[true, false] } else { &[true] };
    let mut rough =
        Frame { canvas, plot: geometry(&start, false).plot, view: asked, k, note_k: page_k * note_text_scale(text), x_log: log_x, y_log: log_y, r_log: log_r };
    if fig.has_equal_scales() {
        rough.view = rough.even(asked, None);
    }
    let occupancy = Occupancy::new(fig, &rough);
    let paths = fig.style == Style::Plot && fig.visible().any(|(_, t)| t.path);
    // a box in its corner, or in the one of the free corners where it hides the least
    let corner_hides = |wh: [f32; 2], plot: Bx, place: Place, used: &mut Vec<Place>| -> f32 {
        let order = if place.inside() {
            vec![place]
        } else {
            [Place::TopRight, Place::TopLeft, Place::BottomRight, Place::BottomLeft].into_iter().filter(|q| !used.contains(q)).collect()
        };
        let (hides, at) = order
            .into_iter()
            .map(|q| (occupancy.hidden(corner_rect(plot, k, q, wh[0], wh[1]), plot), q))
            .fold((f32::MAX, Place::TopRight), |a, b| if b.0 < a.0 { b } else { a });
        used.push(at);
        if hides == f32::MAX { 0.0 } else { hides }
    };
    // a legend and a read-out find room under the plot, so they need not lie on a trace
    let off_traces = |over: f32| if over > 0.01 { over + 0.06 } else { over };
    // under the table beside the plot, the read-out would take more of the plot's width: it would
    // get narrower and wider again as cursors come and go
    let widens = |stats: bool| readout_titled.iter().all(|r| r[0] > pick(stats, k, 1).width());
    let weigh = |mut fit: Fit| -> Weighed {
        let rows = fit.info_rows as f32;
        let column_h = avail_h - if show_info && fit.info { (info_h * rows + INFO_ROW_GAP * k * (rows - 1.0)) * fit.info_scale + 14.0 * k } else { 0.0 };
        // the column beside the plot: two fifths of the page's width, down to the line of settings
        let mut column: Vec<[f32; 2]> = Vec::new();
        if fit.table == Place::Right {
            let t = pick(!fit.lean, k, 1);
            column.push([t.width(), t.height()]);
        }
        if fit.readout == ReadoutAt::Beside {
            column.push(readout_titled[usize::from(fit.lined_up)]);
        }
        if legend_side {
            column.push(legend_wh);
        }
        let column_s = if column.is_empty() {
            1.0
        } else {
            let cw = column.iter().map(|b| b[0]).fold(0.0, f32::max);
            let ch = column.iter().map(|b| b[1]).sum::<f32>() + 16.0 * k * (column.len() - 1) as f32;
            (0.42 * content_w / cw).min(column_h / ch).min(1.0)
        };
        // (smaller than the floor rather than over the line of settings)
        fit.side = column_s.max(0.2);
        let mut table_s = 1.0;
        if fit.table == Place::Right {
            (table_s, fit.shrink) = (column_s, fit.side);
        }
        // under the plot: as wide as the plot, and the plot keeps two fifths of the room
        if fit.table == Place::Below {
            let g0 = geometry(&Fit { table: Place::Off, ..fit }, false);
            let room = if g0.side_w > 0.0 { g0.plot.w() + g0.right_room } else { w - pad - g0.plot.x0 };
            let t = pick(!fit.lean, k, fit.groups);
            table_s = (room / t.total_width()).min((g0.plot.h() - 10.0 * k - 0.42 * avail_h) / t.height()).min(1.0);
            fit.shrink = table_s.max(0.2);
        }
        // the flattest strip there is room for
        let mut strip_s = 1.0;
        if fit.readout == ReadoutAt::Below {
            let [x0, x1] = geometry(&fit, false).below;
            let scale = |s: &Strip| (x1 - x0) / (s.size[0] * k);
            fit.strip = strips.iter().position(|s| scale(s) >= 1.0).unwrap_or(strips.len().saturating_sub(1));
            strip_s = strips.get(fit.strip).map_or(1.0, scale).min(1.0);
            fit.strip_scale = strip_s.max(0.2);
        }
        let g = geometry(&fit, false);
        let plot = g.plot;
        // boxes that do not fit around the smallest plot would lie on one another
        if g.short > 0.0 {
            return Weighed { score: 0.001 / (1.0 + g.short / k), fit, whole: false, high: 0.0, least: 0.0 };
        }
        // what the boxes over the plot hide of it, and how small they get there
        let mut hidden = 0.0;
        let mut hides = 0.0;
        let mut used: Vec<Place> = Vec::new();
        let mut boxes_s = column_s.min(fit.info_scale).min(strip_s);
        // a box too large for a corner covers what is in the plot, whatever corner it takes
        let mut crowded = 1.0;
        if fit.table.inside() {
            let t = pick(!fit.lean, k, 1);
            table_s = corner_scale([t.width(), t.height()], plot, k, [0.6, 0.8], 0.0);
            fit.shrink = corner_scale([t.width(), t.height()], plot, k, [0.6, 0.8], floor);
            hidden += t.width() * t.height() * fit.shrink * fit.shrink;
            hides += corner_hides([t.width() * fit.shrink, t.height() * fit.shrink], plot, fit.table, &mut used);
        }
        if has_traces && !legend_side && legend != Place::Off {
            match fit.legend {
                LegendAt::Settings => {}
                LegendAt::Below => {
                    if legend_row_width(fig, look, k) > plot.w() {
                        return Weighed { score: 0.0, fit, whole: false, high: 0.0, least: 0.0 };
                    }
                }
                LegendAt::Corner => {
                    let s = corner_scale(legend_wh, plot, k, LEGEND_SHARE, 0.0);
                    boxes_s = boxes_s.min(s);
                    crowded *= s;
                    let s = corner_scale(legend_wh, plot, k, LEGEND_SHARE, floor);
                    hidden += legend_wh[0] * legend_wh[1] * s.powi(2);
                    let over = corner_hides([legend_wh[0] * s, legend_wh[1] * s], plot, legend, &mut used);
                    hides += if legend_auto { off_traces(over) } else { over };
                }
            }
        }
        if has_readout && fit.readout == ReadoutAt::Corner {
            let wh = readout_plain[usize::from(fit.lined_up)];
            let s = corner_scale(wh, plot, k, READOUT_SHARE, 0.0);
            boxes_s = boxes_s.min(s);
            crowded *= s;
            let s = corner_scale(wh, plot, k, READOUT_SHARE, floor);
            hidden += wh[0] * wh[1] * s.powi(2);
            let over = corner_hides([wh[0] * s, wh[1] * s], plot, fig.readout, &mut used);
            // (where there is a place under a table, no strip is weighed against it)
            hides += if readout_auto && (fit.table != Place::Right || widens(!fit.lean)) { off_traces(over) } else { over };
        }
        let small = |s: f32| if s < floor { (s / floor).powi(3) } else { 1.0 };
        // one channel against another needs no more width than height
        let (width, square) = if paths { (plot.w().min(1.25 * plot.h()), 0.5 * plot.w() / plot.h().max(1.0)) } else { (plot.w(), 0.0) };
        let (area, high, wide) = (width * plot.h() / (content_w * avail_h), plot.h() / avail_h, (plot.w() / content_w).max(square));
        // a plot lower than 45 % of the room, or narrower than half the page, loses fast
        let low = if high < 0.45 { (high / 0.45).powi(2) } else { 1.0 } * if wide < 0.5 { (wide / 0.5).powi(2) } else { 1.0 };
        let lean = if fit.lean && has_stats { 0.9 } else { 1.0 };
        let groups = 1.0 - 0.06 * (fit.groups - 1) as f32;
        let seen = (1.0 - hidden / (plot.w() * plot.h()).max(1.0)).max(0.05);
        // covering the traces costs more than covering empty plot
        let clear = (1.0 - 2.0 * hides).max(0.05);
        let score = area.max(0.0).powf(0.6) * low * table_s.max(0.01) * small(table_s) * boxes_s.sqrt() * small(boxes_s) * lean * groups * seen * crowded * clear;
        // everything at its size, most of the room for the plot, and little of it hidden
        let whole = table_s >= 0.999 && boxes_s >= 0.999 && high >= 0.6 && wide >= 0.5 && seen >= 0.85 && hides <= 0.06;
        Weighed { score, fit, whole, high, least: table_s.min(boxes_s) }
    };
    // the first way, in this order, with everything at its size and a roomy plot wins; else the
    // best weighed
    let search = |info: bool| -> Option<Weighed> {
        let mut best: Option<Weighed> = None;
        for &(table, stats, groups) in &tables {
            // the read-out under the table that is beside the plot, where there is room; else in
            // a corner, or under the plot, which costs less of it than a wider column at its side
            let readout_at: &[ReadoutAt] = match readout_auto {
                false => &[start.readout],
                true if table == Place::Right && !widens(stats) => &[ReadoutAt::Beside, ReadoutAt::Corner, ReadoutAt::Below],
                true => &[ReadoutAt::Corner, ReadoutAt::Below, ReadoutAt::Beside],
            };
            let legends: &[LegendAt] = match legend_auto {
                true if info && named.is_some() => &[LegendAt::Corner, LegendAt::Settings, LegendAt::Below],
                true => &[LegendAt::Corner, LegendAt::Below],
                false => &[start.legend],
            };
            for (&readout, &legend) in readout_at.iter().flat_map(|r| legends.iter().map(move |l| (r, l))) {
                let (info_rows, info_scale) = named_fit.filter(|_| legend == LegendAt::Settings).unwrap_or((start.info_rows, start.info_scale));
                for &lined_up in if readout == ReadoutAt::Below { &[true] } else { line_ups } {
                    let mut w = weigh(Fit { table, lean: !stats, groups, readout, lined_up, legend, info, info_rows, info_scale, ..start });
                    if w.whole {
                        return Some(w);
                    }
                    // a plot that a table has taken width from needs its height
                    if readout_auto && readout == ReadoutAt::Below && table == Place::Right {
                        w.score *= if w.high < 0.55 { 0.0 } else { 0.85 };
                    }
                    if best.as_ref().is_none_or(|b| w.score > b.score * 1.01) {
                        best = Some(w);
                    }
                }
            }
        }
        best
    };
    let mut best = search(true);
    // a page too small for all of it goes without the line of settings before the plot goes flat
    // or a box too small to read
    if show_info
        && best.as_ref().is_none_or(|b| b.high < 0.4 || b.least < 0.75 * floor)
        && let Some(without) = search(false)
        && best.as_ref().is_none_or(|b| without.score * 0.6 > b.score)
    {
        best = Some(without);
    }
    let mut fit = best.map_or(start, |b| b.fit);
    // to the point: with equal scales the ranges follow the plot's shape, and its left edge the
    // labels that come with them
    let settle = |fit: &Fit| -> Geo {
        let mut g = geometry(fit, true);
        if fig.has_equal_scales() {
            for _ in 0..3 {
                view.set(Frame { plot: g.plot, ..rough }.even(asked, None));
                g = geometry(fit, true);
            }
            view.set(Frame { plot: g.plot, ..rough }.even(asked, None));
            (g.y_ticks, g.r_ticks) = (y_labels(g.plot.h()), r_labels(g.plot.h()));
        }
        g
    };
    let mut g = settle(&fit);
    // the labels for the plot's own height can move its left edge: the line of settings again
    let info_items = named.as_deref().filter(|_| fit.legend == LegendAt::Settings).unwrap_or(&fig.info);
    if show_info && fit.info {
        let (rows, scale) = info_fit(info_items, look, k, g.plot.x0, w - pad);
        if rows > fit.info_rows || rows == fit.info_rows && scale < fit.info_scale {
            (fit.info_rows, fit.info_scale) = (rows, scale);
            g = settle(&fit);
            if g.short > 0.0 {
                fit.info = false;
                g = settle(&fit);
            }
        }
    }
    let (plot, view) = (g.plot, view.get());
    let frame = Frame { plot, view, ..rough };
    let (readout_lines, readout_plain) = (&readouts[usize::from(fit.lined_up)], readout_plain[usize::from(fit.lined_up)]);

    // the plot
    p.rect(plot, Some(look.plot), None, 0.0);
    p.out.push(Prim::Clip(Some(plot)));
    grid(&mut p, fig, &frame);
    let on_the_grid = p.out.len();
    let bars = Bars::of(fig).filter(|b| b.are_apart(&frame));
    let each_bar = bars.as_ref().map_or(Vec::new(), |b| b.on(fig, &frame));
    for (i, n) in fig.notes.iter().enumerate() {
        if n.kind == NoteKind::Band {
            band_body(&mut p, &frame, i, n);
        }
    }
    // what a box in a corner would hide, for the boxes placed "Auto"
    let mut crowd: Vec<[f32; 2]> = Vec::new();
    let mut marked: Vec<Prim> = Vec::new();
    // the lines over all that is filled
    let mut drawn = Painter::new(look, k);
    let mut order: Vec<(usize, (usize, &Trace))> = fig.visible().enumerate().collect();
    if look.mono {
        // the black ones over the greys
        let luma = |o: &(usize, (usize, &Trace))| look.trace(o.1.1).luma();
        order.sort_by(|a, b| luma(b).total_cmp(&luma(a)));
    }
    // the bars first; with too many of them to be seen one by one they are an area, below
    for b in &each_bar {
        let t = &fig.traces[b.trace];
        b.draw(&mut p.out, t.shade, look.trace(t), look, k);
        b.cover([4.0 * k; 2], &mut crowd);
    }
    let lines_from = crowd.len();
    let counted = fig.visible().any(|(_, t)| t.is_calculated()).then(|| fig.counted()).flatten();
    for (nth, (i, t)) in order {
        if bars.is_some() && t.has_bars() {
            continue;
        }
        let c = look.trace(t);
        let place = |x: f64, v: f64| detail::place(fig, t, &frame, x, v);
        let runs = detail::runs(fig, t, &frame);
        if t.has_bars() {
            let base = ground(fig, t, &frame);
            for r in runs.iter().filter(|r| r.len() > 1) {
                p.out.push(if t.shade == Shade::Tint { Prim::Area { pts: r.clone(), base, fill: c } } else { area_under(r, base, t.shade, c, k) });
                along(r, 4.0 * k, &mut crowd);
            }
            continue;
        }
        // what is worked out beside bars that are counted is marked at theirs, and a level goes
        // across them; without a line none at zero, where they stand
        let mut own = counted.as_ref().filter(|_| t.is_calculated() && t.marker.is_shape()).map(|at| t.only_at(at, log_x));
        if let Some(b) = bars.as_ref().filter(|_| own.is_some() || t.marker == Marker::Dash) {
            let of = fig.level_of(i);
            let o = own.get_or_insert_with(|| t.clone());
            let (dash, base) = (t.marker == Marker::Dash, ground(fig, t, &frame));
            if dash {
                o.mark_size = b.level_width(&frame, of.is_some()) / (DASH * k) * (t.mark_size / MARK_SIZE);
            }
            let shows = |x: f64, y: f64| !dash && of.is_none() || place(x, y).is_some_and(|q| (q[1] - base).abs() > k);
            let over = |x: f64| of.and_then(|of| b.middle(of, x)).unwrap_or(x);
            let (x, y) = o.data.x.iter().zip(&o.data.y).filter(|(x, y)| shows(**x, **y)).map(|(x, y)| (over(*x), *y)).unzip();
            o.data = Arc::new(Samples { x, y });
        }
        marked.extend(trace_marks(own.as_ref().unwrap_or(t), nth, c, look, &frame, &runs, place));
        if t.marker == Marker::Auto && !t.area && sparse(t, k, &runs) {
            p.dotted.push(nth);
        }
        if t.area && !t.path {
            let base = ground(fig, t, &frame);
            p.out.extend(runs.iter().filter(|r| r.len() > 1).map(|r| area_under(r, base, t.shade, c, k)));
        }
        let pen = t.line.pen(t.width.max(0.3) * k, c);
        for run in runs {
            along(&run, 4.0 * k, &mut crowd);
            if t.line != LineStyle::Off {
                drawn.line(run, pen);
            }
        }
    }
    p.out.append(&mut drawn.out);
    ticks::coloured_parts(&mut p, fig, &frame);
    ticks::drops(&mut p, fig, &frame);
    // the values over the bars, and no line of the grid through a number
    let lines = lines_from..crowd.len();
    let marks_at: Vec<Bx> = marked.iter().flat_map(mark_boxes).collect();
    let values = bars.as_ref().map_or(Vec::new(), |b| b.values(fig, &frame, look, &each_bar, &marks_at));
    let plate = |v: &Value| Prim::Rect { r: v.r, fill: Some(look.plot), stroke: None, radius: 0.0 };
    p.out.splice(on_the_grid..on_the_grid, values.iter().map(plate));
    for Value { r, .. } in &values {
        along(&[[r.x0, r.center()[1]], [r.x1, r.center()[1]]], 4.0 * k, &mut crowd);
    }
    // the frame over the lines, and the marks over both: whole at the plot's edge
    p.out.push(Prim::Clip(None));
    p.rect(plot, None, Some(Pen::new((1.2 * k).max(0.8), look.axis)), 0.0);
    p.out.append(&mut marked);
    p.out.push(Prim::Clip(Some(plot)));
    // Where the boxes over the plot go: the table where it was put, then the legend and the
    // read-out where they were put or in the emptiest corners left, never on another box. What
    // can move out of their way, the cursors' flags and the dots' labels, is placed after them.
    let mut marks: Vec<Hit> = {
        let mut probe = Painter::new(look, k);
        for (i, c) in fig.cursors.iter().enumerate() {
            probe.hits.push(Hit { item: Item::Cursor(i), bx: cursor_line(&frame, c), seg: None });
            if c.axis == CursorAxis::Y {
                // its flag, at the right end
                let y = frame.py(c.at);
                probe.hits.push(Hit { item: Item::Cursor(i), bx: Bx::new(plot.x1 - 40.0 * k, y - 10.0 * k, plot.x1, y + 10.0 * k), seg: None });
            }
        }
        for (i, n) in fig.notes.iter().enumerate() {
            match n.kind {
                NoteKind::Detail => detail::hits(&mut probe, &frame, i, n),
                _ => note(&mut probe, fig, &frame, i, n),
            }
        }
        probe.hits
    };
    let dot_marks: Vec<Bx> = fig
        .dots
        .iter()
        .filter_map(|d| fig.dot_point(d))
        .map(|(x, y, _)| {
            let c = frame.at([x, y]);
            Bx::new(c[0] - 8.0 * k, c[1] - 8.0 * k, c[0] + 8.0 * k, c[1] + 8.0 * k)
        })
        .collect();
    marks.extend(dot_marks.iter().enumerate().map(|(i, b)| Hit { item: Item::Dot(i), bx: *b, seg: None }));
    // each box with its scale
    let mut over: Vec<(Item, Bx, f32)> = Vec::new();
    let mut used: Vec<Place> = Vec::new();
    let mut put = |item: Item, asked: Place, wh: [f32; 2], s: f32, order: [Place; 4]| {
        let at = |q: Place| corner_box(&frame, q, wh[0], wh[1]);
        let is_free = !used.contains(&asked) && over.iter().all(|(_, b, _)| overlap(at(asked), *b) <= 0.0);
        let place = if asked.inside() && is_free { asked } else { best_corner(fig, &frame, wh, order, &used, &crowd, &marks) };
        used.push(place);
        marks.push(Hit { item, bx: at(place), seg: None });
        over.push((item, at(place), s));
    };
    if fit.table.inside() {
        put(Item::Table, fit.table, g.table_wh, 1.0, [fit.table; 4]);
    }
    if has_traces && legend != Place::Off && !legend_side && fit.legend == LegendAt::Corner {
        let s = corner_scale(legend_wh, plot, k, LEGEND_SHARE, floor);
        let corners = [Place::TopRight, Place::TopLeft, Place::BottomRight, Place::BottomLeft];
        put(Item::Legend, legend, legend_wh.map(|v| v * s), s, corners);
    }
    if has_readout && fit.readout == ReadoutAt::Corner {
        let s = corner_scale(readout_plain, plot, k, READOUT_SHARE, floor);
        let corners = [Place::TopLeft, Place::TopRight, Place::BottomLeft, Place::BottomRight];
        put(Item::Readout, fig.readout, readout_plain.map(|v| v * s), s, corners);
    }

    let boxes: Vec<Bx> = over.iter().map(|(_, b, _)| *b).collect();
    let flags = cursor_flags(fig, &frame, &boxes);
    for (i, c) in fig.cursors.iter().enumerate() {
        cursor(&mut p, fig, &frame, i, c, flags[i]);
    }
    // the values over the bars stand clear of the lines that run through them, and not under a
    // cursor's flag: the read-out has that one
    let flagged = |r: &Bx| fig.cursors.iter().zip(&flags).any(|(c, y)| c.axis == CursorAxis::X && overlap(flag_box(&frame, c, *y), *r) > 0.0);
    for v in values.iter().filter(|v| !flagged(&v.r)) {
        let crossed = crowd[lines.clone()].iter().any(|q| v.r.contains(*q)) || fig.cursors.iter().any(|c| overlap(cursor_line(&frame, c), v.r) > 0.0);
        if crossed {
            p.out.push(plate(v));
        }
        v.draw(&mut p);
    }
    // (the details under the other notes)
    for details in [true, false] {
        for (i, n) in fig.notes.iter().enumerate().filter(|(_, n)| (n.kind == NoteKind::Detail) == details) {
            note(&mut p, fig, &frame, i, n);
        }
    }
    // the dots first, so no label covers another dot, nor the notes' text or a box
    let mut taken = dot_marks;
    taken.extend(boxes);
    taken.extend(values.iter().map(|v| v.r));
    taken.extend(fig.notes.iter().filter_map(|n| note_box(n, &frame)));
    taken.extend(fig.cursors.iter().zip(&flags).filter(|(c, _)| c.axis == CursorAxis::X).map(|(c, y)| flag_box(&frame, c, *y)));
    if !fig.dots.is_empty() {
        // the labels keep off the traces, and off the arrows and the cursors' lines
        let mut lines: Vec<[f32; 2]> = Vec::new();
        for ends in marks.iter().filter_map(|h| h.seg) {
            along(&ends, 4.0 * k, &mut lines);
        }
        for c in &fig.cursors {
            let b = cursor_line(&frame, c);
            let [x, y] = b.center();
            along(&if c.axis == CursorAxis::X { [[x, b.y0], [x, b.y1]] } else { [[b.x0, y], [b.x1, y]] }, 4.0 * k, &mut lines);
        }
        dots(&mut p, fig, &frame, &Ink::new(plot, 4.0 * k, &crowd, &lines), taken);
    }
    p.out.push(Prim::Clip(None));

    // the labels and flags
    let x_end = if g.side_w > 0.0 { w - pad - g.side_w - 6.0 * k } else { w - pad * 0.5 };
    labels_and_flags(&mut p, fig, &frame, &g.y_ticks, axis_colours[0], [pad * 0.5, x_end]);
    if has_right {
        right_axis(&mut p, &frame, &g.r_ticks, tick_size, axis_size, axis_colours[1]);
    }
    ticks::tags(&mut p, fig, &frame, [pad * 0.5, x_end]);

    // boxes beside the plot, at the scale the column fits at
    let side_x = w - pad - g.side_w;
    let mut side_y = plot.y0;
    p.k = k * fit.side;
    if fit.table == Place::Right {
        table(&mut p, fig, Bx::new(side_x, side_y, side_x + g.side_w, side_y + g.table_wh[1]), &g.table);
        side_y += g.table_wh[1] + 16.0 * p.k;
    }
    if g.readout_side {
        readout(&mut p, Bx::new(side_x, side_y, side_x + g.side_w, side_y + g.readout_wh[1]), readout_lines, true);
        side_y += g.readout_wh[1] + 16.0 * p.k;
    }
    if legend_side {
        legend_box(&mut p, fig, Bx::new(side_x, side_y, side_x + g.side_w, side_y + g.legend_wh[1]));
    }
    p.k = k;

    // the boxes over the plot
    for (item, b, s) in over {
        p.k = k * s;
        match item {
            Item::Legend => legend_box(&mut p, fig, b),
            Item::Readout => readout(&mut p, b, readout_lines, false),
            _ => table(&mut p, fig, b, &g.table),
        }
    }
    p.k = k;
    if fit.legend == LegendAt::Below {
        legend_row(&mut p, fig, &frame, g.below_x_labels);
    }
    let mut under = g.below_x_labels + if fit.legend == LegendAt::Below { 30.0 * k } else { 0.0 } + 10.0 * k;
    if let Some(strip) = strips.get(fit.strip).filter(|_| fit.readout == ReadoutAt::Below) {
        // centred under the plot, or as far over as the page has room for it
        let [x0, x1] = g.below;
        p.k = k * fit.strip_scale.min((x1 - x0) / (strip.size[0] * k));
        let w = strip.size[0] * p.k;
        strip.draw(&mut p, [((plot.x0 + plot.x1 - w) / 2.0).min(x1 - w).max(x0), under]);
        p.k = k;
        under += strip.size[1] * k * fit.strip_scale + 10.0 * k;
    }
    if fit.table == Place::Below {
        table(&mut p, fig, Bx::new(plot.x0, under, plot.x0 + g.table_wh[0], under + g.table_wh[1]), &g.table);
    }
    if let Some(iy) = g.info_y {
        let rows = info_layout(info_items, look, k * fit.info_scale, plot.x0, w - pad);
        p.k = k * fit.info_scale;
        info_line(&mut p, fig, info_items, &rows, iy, info_h * fit.info_scale, fit.legend == LegendAt::Settings);
        p.k = k;
    }
    let column = fit.table == Place::Right || g.readout_side || legend_side;
    let strip = fit.readout == ReadoutAt::Below;
    let scale = [(show_table, fit.shrink), (column, fit.side), (strip, fit.strip_scale), (show_info && fit.info, fit.info_scale)]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, s)| s)
        .fold(1.0, f32::min);
    let fitted =
        Fitted { lean: show_table && has_stats && fit.lean, moved: (show_table && fit.table != want).then_some(fit.table), info_left_out: show_info && !fit.info, scale };
    Scene { frame, prims: p.out, hits: p.hits, fitted, inked: None }
}

/// What gives way, on a small page set in large type, for the boxes around the plot to fit:
/// first the table's statistics, then the table's place, then its size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    /// Where the table is drawn: beside the plot, under it, in a corner, or not at all.
    table: Place,
    /// The table without its mean, min and max.
    lean: bool,
    /// The table's rows in this many groups side by side.
    groups: usize,
    /// The table's text and rows at this share of the figure's.
    shrink: f32,
    /// The boxes beside the plot at this share of the figure's size.
    side: f32,
    legend: LegendAt,
    readout: ReadoutAt,
    /// Under the plot: which of the strips it is laid out as, and at what share of its size.
    strip: usize,
    strip_scale: f32,
    /// Else its values in columns, one right under the other.
    lined_up: bool,
    /// The line of settings under the plot, unless there is no room for it.
    info: bool,
    /// Its rows.
    info_rows: usize,
    /// The line of settings at this share of the figure's size.
    info_scale: f32,
}

/// Where a legend goes that is not beside the plot.
#[derive(Clone, Copy, Debug, PartialEq)]
enum LegendAt {
    /// In a box in a corner of the plot.
    Corner,
    /// In the line of settings, whose items for the traces then carry their names.
    Settings,
    /// On a row of its own under the plot.
    Below,
}

/// One way of fitting the boxes, weighed.
struct Weighed {
    score: f32,
    fit: Fit,
    /// Everything at its size, and a roomy plot.
    whole: bool,
    /// The plot's share of the height.
    high: f32,
    /// The scale of the smallest box.
    least: f32,
}

/// Where the plot and the boxes around it go, for one way of fitting them.
struct Geo {
    plot: Bx,
    y_ticks: AxisLabels,
    r_ticks: AxisLabels,
    /// Room for the right axis's labels and title.
    right_room: f32,
    /// Width of the column beside the plot (0: none).
    side_w: f32,
    table: TableFit,
    /// The table's size, all its groups.
    table_wh: [f32; 2],
    readout_side: bool,
    readout_wh: [f32; 2],
    legend_wh: [f32; 2],
    /// Top of the line of settings.
    info_y: Option<f32>,
    /// Under the plot's labels along the bottom.
    below_x_labels: f32,
    /// From where to where a strip under the plot may reach.
    below: [f32; 2],
    /// How far the boxes are from fitting around the smallest plot, in pixels (0 or less: they
    /// fit).
    short: f32,
}

/// The smallest plot, at k = 1.
const LEAST_PLOT: [f32; 2] = [100.0, 60.0];

/// Between two rows of the line of settings, at k = 1.
const INFO_ROW_GAP: f32 = 8.0;

/// The shares of the plot's width and height the legend and the cursor read-out take in a corner.
const LEGEND_SHARE: [f32; 2] = [0.45, 0.5];
const READOUT_SHARE: [f32; 2] = [0.5, 0.55];

/// The scale at which a box of `wh` takes at most `share` of the plot's width and height, down
/// to `floor`, and always stays inside the plot.
fn corner_scale(wh: [f32; 2], plot: Bx, k: f32, share: [f32; 2], floor: f32) -> f32 {
    if wh[0] <= 0.0 || wh[1] <= 0.0 {
        return 1.0;
    }
    let inside = |i: usize, room: f32| (room - 2.0 * CORNER_GAP * k).max(1.0) / wh[i];
    let most = inside(0, plot.w()).min(inside(1, plot.h()));
    (share[0] * plot.w() / wh[0]).min(share[1] * plot.h() / wh[1]).min(1.0).max(floor).min(most)
}

/// The rows and the scale of the line of settings from `x0` to `x1`: on one row, down to 85 %
/// of its size where that keeps it on one, else on as many as it takes.
fn info_fit(items: &[Info], look: &Look, k: f32, x0: f32, x1: f32) -> (usize, f32) {
    let rows = info_layout(items, look, k, x0, x1).len();
    if rows <= 1 {
        return (1, 1.0);
    }
    let gap = if look.hantek { 8.0 } else { 22.0 };
    let one = items.iter().map(|it| info_width(it, look, k)).sum::<f32>() + gap * k * items.len().saturating_sub(1) as f32;
    let scale = (x1 - x0) / one;
    if scale >= 0.85 { (1, scale * 0.999) } else { (rows, 1.0) }
}

/// How the bands, the margins and the title grow with the text size: at half its pace above
/// 100 %.
fn head_text(text: f32) -> f32 {
    if text > 1.0 { 1.0 + (text - 1.0) * 0.5 } else { text }
}

/// How the notes' text grows with the text size: between the labels and the title.
fn note_text_scale(text: f32) -> f32 {
    (text * head_text(text)).sqrt()
}

/// `text` as lines no wider than `max`: at `size`, a little smaller (down to 85 %) where that
/// keeps it on one line, else broken between words.
fn fit_text(text: &str, size: f32, font: Font, max: f32) -> (f32, Vec<String>) {
    let w = fonts::width(text, size, font);
    if w <= max {
        return (size, vec![text.to_string()]);
    }
    if w * 0.85 <= max {
        return (size * max / w, vec![text.to_string()]);
    }
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && fonts::width(&longer, size, font) > max {
            lines.push(std::mem::replace(&mut line, word.to_string()));
        } else {
            line = longer;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    (size, lines)
}

/// Heights of the title band and the signature at k = 1.
const HEADER_H: f32 = 62.0;
const FOOTER_H: f32 = 40.0;

/// The title band, `pad` from the sides (the page's margin, so the mark lines up with the title).
fn header(p: &mut Painter, source: &str, w: f32, pad: f32) -> f32 {
    let (k, look) = (p.k, p.look);
    let h = (HEADER_H * k).round();
    let band = Bx::new(0.0, 0.0, w, h);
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

/// The signature along the bottom, `pad` from the sides.
fn footer(p: &mut Painter, w: f32, h: f32, pad: f32) -> f32 {
    let (k, look) = (p.k, p.look);
    let fh = (FOOTER_H * k).round();
    let top = h - fh;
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
    let scale = scope_scale(&scales, view.y0, view.y1);
    let texts = scope_labels(&scale, |i| &shown[i].unit);
    let colour = |t: &Trace| if look.mono { look.muted } else { look.trace(t).mix(look.page, 0.15) };
    scale.iter().zip(texts).map(|((y, _, i), s)| (*y, look.number(s), colour(shown[*i]))).collect()
}

/// The labels of a [`scope_scale`], those of a trace with one prefix and as many digits:
/// "-0.5V", "0V", "0.5V", "1.0V".
pub fn scope_labels<'a>(scale: &[(f64, f64, usize)], unit: impl Fn(usize) -> &'a str) -> Vec<String> {
    scale
        .iter()
        .map(|&(_, v, i)| {
            let own = || scale.iter().filter(|l| l.2 == i).map(|l| l.1);
            let most = own().fold(0.0, |m: f64, v| m.max(v.abs()));
            let step = own().zip(own().skip(1)).map(|(a, b)| (b - a).abs()).fold(f64::INFINITY, f64::min);
            step_label(v, if step.is_finite() { step } else { most }, most, unit(i))
        })
        .collect()
}

/// A label `step` apart from the next ones, on a scale that goes up to `most`.
pub fn step_label(v: f64, step: f64, most: f64, unit: &str) -> String {
    if v.abs() <= step * 1e-6 { format!("0{unit}") } else { si_step(v, step, most, unit) }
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
/// trace up to halfway to its neighbours; else the whole height has the first trace's. Traces on
/// the same scale and position (a simulation over its measurement) share one band.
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
        if hi.saturating_sub(lo) <= 400 {
            out.extend((lo..=hi).map(|j| {
                let v = j as f64 * vstep;
                (t.y_of(v), v, i)
            }));
        }
    };
    // the traces by scale and position: the first of each, and where they all lie
    let mut groups: Vec<(usize, Option<(f64, f64)>)> = Vec::new();
    for (i, t) in traces.iter().enumerate() {
        let span = t.span.map(|(a, b)| (a.min(b), a.max(b)));
        let same = |j: usize| (traces[j].per_div - t.per_div).abs() <= 1e-9 * t.per_div.abs().max(1e-30) && (traces[j].offset - t.offset).abs() < 1e-6;
        match groups.iter_mut().find(|(j, _)| same(*j)) {
            Some((_, band)) => {
                *band = match (*band, span) {
                    (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
                    (a, b) => a.or(b),
                }
            }
            None => groups.push((i, span)),
        }
    }
    let bands: Vec<(usize, (f64, f64))> = groups.iter().filter_map(|&(i, b)| b.map(|b| (i, b))).collect();
    let mut order: Vec<usize> = (0..bands.len()).collect();
    order.sort_by(|&a, &b| bands[a].1.0.total_cmp(&bands[b].1.0));
    let separate = (2..=4).contains(&groups.len()) && bands.len() == groups.len() && order.windows(2).all(|w| bands[w[1]].1.0 - bands[w[0]].1.1 >= 0.25 * step);
    let mut out = Vec::new();
    if separate {
        for (n, &g) in order.iter().enumerate() {
            let (i, (lo, hi)) = bands[g];
            let below = if n == 0 { y0 } else { (bands[order[n - 1]].1.1 + lo) / 2.0 };
            let above = if n + 1 == order.len() { y1 } else { (hi + bands[order[n + 1]].1.0) / 2.0 };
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
            let xt = x_ticks(fig, f, k, true);
            // the lines go with the left axis, or with the right one where it is alone
            let v = &f.view;
            let left = fig.has_left();
            let (y0, y1, y_log) = if left { (v.y0, v.y1, f.y_log) } else { (v.r0, v.r1, f.r_log) };
            let at = |y: f64| if left { f.py(y) } else { f.py_r(y) };
            let axes = y_axes(fig, v, grid_lines(r.h(), k));
            let yt = if left { axes.0 } else { axes.1 };
            let pen = if fig.grid == Grid::Dotted { line.dashed(1.5 * k, 3.5 * k) } else { line };
            // a log axis: the 2 to 9 of each decade, thinner and fainter than the decades
            let decades = |log: bool| if log { Pen { color: look.grid.mix(look.axis, 0.3), ..pen } } else { pen };
            let minor = Pen::new((0.8 * k).max(0.5), look.grid.alpha(0.55));
            let minor = if fig.grid == Grid::Dotted { minor.dashed(1.2 * k, 3.0 * k) } else { minor };
            for &x in &xt.minor {
                let px = f.px(x);
                p.seg([px, r.y0], [px, r.y1], minor);
            }
            for &y in &yt.minor {
                let py = at(y);
                p.seg([r.x0, py], [r.x1, py], minor);
            }
            // (bars mark their places themselves)
            let across = Bars::of(fig).is_none_or(|b| !b.are_apart(f));
            for (x, _) in xt.major.into_iter().filter(|_| across) {
                let px = f.px(x);
                p.seg([px, r.y0], [px, r.y1], decades(f.x_log));
            }
            for (y, _) in yt.major {
                let py = at(y);
                p.seg([r.x0, py], [r.x1, py], decades(y_log));
            }
            // zero lines
            if !y_log && y0 < 0.0 && y1 > 0.0 {
                p.seg([r.x0, at(0.0)], [r.x1, at(0.0)], axis);
            }
        }
        Style::Scope => {
            let (step, anchor) = scope_x_grid(fig);
            let ystep = scope_y_grid(&f.view);
            let xs: Vec<f64> = {
                let a = ((f.view.x0 - anchor) / step).ceil() as i64;
                let b = ((f.view.x1 - anchor) / step).floor() as i64;
                if b.saturating_sub(a) > 400 { Vec::new() } else { (a..=b).map(|i| anchor + i as f64 * step).collect() }
            };
            let ys: Vec<f64> = {
                let a = (f.view.y0 / ystep).ceil() as i64;
                let b = (f.view.y1 / ystep).floor() as i64;
                if b.saturating_sub(a) > 400 { Vec::new() } else { (a..=b).map(|i| i as f64 * ystep).collect() }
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

/// The colours of the left and right axes' labels: with a right axis, each axis that has a
/// single trace takes its colour, as the axes of a Bode plot do.
fn axis_colours(fig: &Figure, look: &Look) -> [Rgba; 2] {
    let one = |right: bool| -> Option<Rgba> {
        if !fig.has_right() || look.mono {
            return None;
        }
        let mut on = fig.visible().filter(|(_, t)| fig.on_right(t) == right);
        let (_, first) = on.next()?;
        on.next().is_none().then(|| look.trace(first).mix(look.ink, 0.2))
    };
    [one(false).unwrap_or(look.muted), one(true).unwrap_or(look.muted)]
}

/// The right axis: tick marks inside the frame, the values beside it and its title.
fn right_axis(p: &mut Painter, f: &Frame, labels: &AxisLabels, tick_size: f32, axis_size: f32, colour: Rgba) {
    let (k, look) = (p.k, p.look);
    let ticks = &labels.ticks;
    let r = f.plot;
    let every = if ticks.len() > 1 { label_step((f.py_r(ticks[0].0) - f.py_r(ticks[1].0)).abs(), tick_size * 1.3) } else { 1 };
    let mark = Pen::new((1.2 * k).max(0.8), look.axis);
    for (i, (v, s, c)) in ticks.iter().enumerate() {
        let py = f.py_r(*v);
        if py < r.y0 - 0.5 || py > r.y1 + 0.5 {
            continue;
        }
        p.seg([r.x1 - 7.0 * k, py], [r.x1, py], mark);
        if i % every == 0 {
            p.text_mid(r.x1 + 10.0 * k, py, s.clone(), tick_size, Font::Mono, *c, Anchor::Start);
        }
    }
    if !labels.title.is_empty() {
        let lw = ticks.iter().map(|(_, s, _)| fonts::width(s, tick_size, Font::Mono)).fold(0.0, f32::max);
        let x = r.x1 + 10.0 * k + lw + axis_size * 1.3;
        p.text([x, (r.y0 + r.y1) / 2.0], labels.title.clone(), axis_size, Font::Medium, colour, Anchor::Middle);
        if let Some(t) = p.last_text() {
            t.vertical = true;
        }
    }
}

/// Every how many labels one is drawn for `need` pixels between two drawn ones `gap` apart:
/// every one, every other one, every fifth...
fn label_step(gap: f32, need: f32) -> usize {
    [1, 2, 5, 10, 20, 50].into_iter().find(|&e| gap * e as f32 >= need).unwrap_or(100)
}

#[allow(clippy::too_many_arguments)]
fn labels_and_flags(p: &mut Painter, fig: &Figure, f: &Frame, y: &AxisLabels, y_colour: Rgba, x_span: [f32; 2]) {
    let (k, look) = (p.k, p.look);
    let y_ticks = &y.ticks;
    let (tick_size, axis_size) = (TICK_PX * k, AXIS_PX * k);
    let r = f.plot;
    // time labels
    let mut x_title = String::new();
    let xt: Vec<(f64, String)> = match fig.style {
        Style::Plot => {
            let t = x_ticks(fig, f, k, fig.unit_in_title(&fig.x_label));
            x_title = axis_title(&fig.x_label, &t.unit);
            t.labels(look).collect()
        }
        Style::Scope => {
            let (step, anchor) = scope_x_grid(fig);
            let a = ((f.view.x0 - anchor) / step).ceil() as i64;
            let b = ((f.view.x1 - anchor) / step).floor() as i64;
            let most = f.view.x0.abs().max(f.view.x1.abs());
            if b.saturating_sub(a) > 400 {
                Vec::new()
            } else {
                (a..=b)
                    .map(|i| {
                        let t = anchor + i as f64 * step;
                        let t = if t.abs() < step * 1e-6 { 0.0 } else { t };
                        // one prefix along the axis, and digits to tell the labels apart
                        (t, look.number(step_label(t, step, most, &fig.x_unit)))
                    })
                    .collect()
            }
        }
    };
    // fewer labels where they would touch: every other one, every fifth...; the lines of a square
    // grid are often too close for a label on each
    let widest = xt.iter().map(|(_, s)| fonts::width(s, tick_size, Font::Mono)).fold(0.0, f32::max);
    let gap = xt.windows(2).map(|w| (f.px(w[1].0) - f.px(w[0].0)).abs()).fold(f32::MAX, f32::min);
    let every = label_step(gap, widest + if fig.has_equal_scales() { 22.0 } else { 10.0 } * k) as i64;
    // the one at the trigger point (or zero) keeps its label; on a log axis the first one
    let (step, anchor) = match fig.style {
        Style::Scope => scope_x_grid(fig),
        Style::Plot if f.x_log => (0.0, 0.0),
        Style::Plot => (if xt.len() >= 2 { xt[1].0 - xt[0].0 } else { 1.0 }, 0.0),
    };
    let base = r.y1 + 8.0 * k + fonts::ascent(tick_size, Font::Mono);
    // each centred under its line; one at an end of the plot moves in where it would leave
    // `x_span`, and gives way where it then touches the next one
    let mut labels: Vec<(f32, f32, Anchor, String)> = Vec::new();
    for (i, (x, s)) in xt.into_iter().enumerate() {
        let n = if step > 0.0 { ((x - anchor) / step).round() as i64 } else { i as i64 };
        if n.rem_euclid(every) != 0 {
            continue;
        }
        let half = fonts::width(&s, tick_size, Font::Mono) / 2.0;
        let px = f.px(x);
        labels.push(if px - half < x_span[0] {
            (x_span[0], half, Anchor::Start, s)
        } else if px + half > x_span[1] {
            (x_span[1], half, Anchor::End, s)
        } else {
            (px, half, Anchor::Middle, s)
        });
    }
    let ends = |l: &(f32, f32, Anchor, String)| match l.2 {
        Anchor::Start => (l.0, l.0 + 2.0 * l.1),
        Anchor::Middle => (l.0 - l.1, l.0 + l.1),
        Anchor::End => (l.0 - 2.0 * l.1, l.0),
    };
    let touch = |a: &(f32, f32, Anchor, String), b: &(f32, f32, Anchor, String)| ends(a).1 + 6.0 * k > ends(b).0;
    if labels.len() >= 2 && labels[0].2 == Anchor::Start && touch(&labels[0], &labels[1]) {
        labels.remove(0);
    }
    if let [.., a, b] = &labels[..]
        && b.2 == Anchor::End
        && touch(a, b)
    {
        labels.pop();
    }
    for (px, _, anchor, s) in labels {
        p.text([px, base], s, tick_size, Font::Mono, look.muted, anchor);
    }
    // vertical labels
    let every = if y_ticks.len() > 1 { label_step((f.py(y_ticks[0].0) - f.py(y_ticks[1].0)).abs(), tick_size * 1.3) } else { 1 };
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
        if !x_title.is_empty() {
            p.text([(r.x0 + r.x1) / 2.0, base + tick_size * 0.6 + axis_size * 1.2], x_title, axis_size, Font::Medium, look.muted, Anchor::Middle);
        }
        if !y.title.is_empty() {
            let lw = y_ticks.iter().map(|(_, s, _)| fonts::width(s, tick_size, Font::Mono)).fold(0.0, f32::max);
            let x = r.x0 - 10.0 * k - lw - axis_size * 0.6;
            p.text([x, (r.y0 + r.y1) / 2.0], y.title.clone(), axis_size, Font::Medium, y_colour, Anchor::Middle);
            if let Some(t) = p.last_text() {
                t.vertical = true;
            }
        }
    }
    // channel flags at each trace's zero
    if fig.style == Style::Scope {
        for ((_, t), tag) in fig.visible().zip(flag_tags(fig)).collect::<Vec<_>>().into_iter().rev() {
            flag(p, r.x0 - 2.0 * k, f.py(t.offset.min(f.view.y1).max(f.view.y0)), t, tag);
        }
    }
}

/// What the flags of the traces that show say: 1, 2, M or the name's first letter, and a number
/// that is free where two would say the same (V_out and V_in).
fn flag_tags(fig: &Figure) -> Vec<String> {
    let letter = |t: &Trace| match t.role {
        Role::Ch1 => "1".to_string(),
        Role::Ch2 => "2".to_string(),
        Role::Math => "M".to_string(),
        Role::Other(_) | Role::Ink => t.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
    };
    // a curve over a trace has its flag under that one's
    let letters: Vec<(String, bool)> = fig.visible().map(|(_, t)| (letter(t), t.is_calculated())).collect();
    let mut tags: Vec<String> = Vec::new();
    let mut number = 0;
    for (i, (s, calculated)) in letters.iter().enumerate() {
        let shared = |(k, (o, c)): (usize, &(String, bool))| k != i && o == s && !c;
        tags.push(if *calculated || !letters.iter().enumerate().any(shared) {
            s.clone()
        } else {
            number = (number + 1..).find(|n| letters.iter().all(|(o, _)| *o != n.to_string())).unwrap_or(number);
            number.to_string()
        });
    }
    tags
}

/// The flag that names a trace at its zero, its tip at `tip`.
fn flag(p: &mut Painter, tip: f32, y: f32, t: &Trace, tag: String) {
    let (k, look) = (p.k, p.look);
    let c = look.trace(t);
    let (fw, fh) = (18.0 * k, 16.0 * k);
    let x0 = tip - fw - 6.0 * k;
    p.out.push(Prim::Poly { pts: vec![[x0, y - fh / 2.0], [tip - 6.0 * k, y - fh / 2.0], [tip, y], [tip - 6.0 * k, y + fh / 2.0], [x0, y + fh / 2.0]], fill: c });
    p.text_mid(x0 + fw / 2.0, y, tag, 12.0 * k, Font::MonoBold, look.ink_on(c), Anchor::Middle);
}

/// The labels of a vertical axis and its title.
#[derive(Clone, Default)]
struct AxisLabels {
    ticks: Vec<(f64, String, Rgba)>,
    title: String,
}

impl AxisLabels {
    fn new(t: AxisTicks, label: &str, look: &Look, colour: Rgba) -> AxisLabels {
        let title = axis_title(label, &t.unit);
        AxisLabels { ticks: t.labels(look).map(|(v, s)| (v, s, colour)).collect(), title }
    }
}

/// Height of a cursor's flag at k = 1.
const FLAG_H: f32 = 20.0;

/// The heights at which vertical cursor `c` crosses the traces. (Which bar it is at is plain to
/// see, and what that stands for is written there.)
fn crossings<'a>(fig: &'a Figure, f: &'a Frame, c: &'a Cursor) -> impl Iterator<Item = (&'a Trace, f32)> {
    fig.visible().filter(|(_, t)| !t.has_bars()).filter_map(move |(_, t)| {
        let v = t.value_on(c.at, fig.log_x())?;
        Some((t, if fig.on_right(t) { f.py_r(v) } else { f.py(t.y_of(fig.style, v)) }))
    })
}

/// The flag of vertical cursor `c` with its top at `y`.
fn flag_box(f: &Frame, c: &Cursor, y: f32) -> Bx {
    let (x, half) = (f.px(c.at), 11.0 * f.k);
    Bx::new(x - half, y, x + half, y + FLAG_H * f.k)
}

/// The top of each vertical cursor's flag: along the plot's top edge, or along its bottom edge
/// when traces cross the cursors at the top or a note or one of `boxes` lies there, or else each
/// where it is free.
fn cursor_flags(fig: &Figure, f: &Frame, boxes: &[Bx]) -> Vec<f32> {
    let k = f.k;
    let (top, bottom) = (f.plot.y0 + 2.0 * k, f.plot.y1 - (FLAG_H + 2.0) * k);
    // what lies on each cursor: from and to, on the page
    let mut boxes = boxes.to_vec();
    boxes.extend(fig.notes.iter().filter_map(|n| note_box(n, f)));
    let on = |c: &Cursor| -> Vec<(f32, f32)> {
        let x = f.px(c.at);
        let dots = crossings(fig, f, c).map(|(_, y)| (y - 6.0 * k, y + 6.0 * k));
        dots.chain(boxes.iter().filter(|b| b.x0 < x + 11.0 * k && b.x1 > x - 11.0 * k).map(|b| (b.y0, b.y1))).collect()
    };
    let marks: Vec<Vec<(f32, f32)>> = fig.cursors.iter().map(|c| if c.axis == CursorAxis::X { on(c) } else { Vec::new() }).collect();
    let free = |on: &[(f32, f32)], at: f32| on.iter().all(|(y0, y1)| *y1 <= at || *y0 >= at + FLAG_H * k);
    if let Some(&all) = [top, bottom].iter().find(|at| marks.iter().all(|on| free(on, **at))) {
        return vec![all; marks.len()];
    }
    let steps = ((bottom - top) / (4.0 * k)).max(0.0) as usize;
    marks.iter().map(|on| std::iter::once(top).chain([bottom]).chain((1..steps).map(|i| top + 4.0 * k * i as f32)).find(|at| free(on, *at)).unwrap_or(top)).collect()
}

/// A cursor's line as a box a few pixels wide: what a click on it hits.
fn cursor_line(f: &Frame, c: &Cursor) -> Bx {
    let (r, m) = (f.plot, 6.0 * f.k);
    match c.axis {
        CursorAxis::X => Bx::new(f.px(c.at) - m, r.y0, f.px(c.at) + m, r.y1),
        CursorAxis::Y => Bx::new(r.x0, f.py(c.at) - m, r.x1, f.py(c.at) + m),
    }
}

fn cursor(p: &mut Painter, fig: &Figure, f: &Frame, i: usize, c: &Cursor, flag_y: f32) {
    let (k, look) = (p.k, p.look);
    let r = f.plot;
    let col = c.color.unwrap_or(look.cursor);
    let pen = Pen::new((1.3 * k).max(0.8), col).dashed(7.0 * k, 4.0 * k);
    let name = fig.cursor_name(i);
    let tag = |p: &mut Painter, x: f32, y: f32, anchor: Anchor| -> Bx {
        let s = 13.0 * k;
        let w = fonts::width(&name, s, Font::MonoBold) + 12.0 * k;
        let h = FLAG_H * k;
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
            let b = tag(p, x, flag_y, Anchor::Middle);
            for (t, y) in crossings(fig, f, c) {
                let s = 4.5 * k;
                if look.hantek {
                    p.rect(Bx::new(x - s, y - s, x + s, y + s), None, Some(Pen::new(1.2 * k, look.ink)), 0.0);
                } else {
                    p.out.push(Prim::Ellipse { c: [x, y], r: [s; 2], fill: Some(look.trace(t)), stroke: Some(Pen::new(1.5 * k, look.plot)) });
                }
            }
            p.hits.push(Hit { item: Item::Cursor(i), bx: cursor_line(f, c), seg: None });
            p.hits.push(Hit { item: Item::Cursor(i), bx: b, seg: None });
        }
        CursorAxis::Y => {
            let y = f.py(c.at);
            p.seg([r.x0, y], [r.x1, y], pen);
            let b = tag(p, r.x1 - 4.0 * k, y - 10.0 * k, Anchor::End);
            p.hits.push(Hit { item: Item::Cursor(i), bx: cursor_line(f, c), seg: None });
            p.hits.push(Hit { item: Item::Cursor(i), bx: b, seg: None });
        }
    }
}

/// The ink on the plot, on a fine grid summed from its corner: how much of the traces and the
/// lines over them a box would hide, in four look-ups.
struct Ink {
    plot: Bx,
    cell: f32,
    nx: usize,
    ny: usize,
    sums: Vec<u32>,
}

impl Ink {
    /// From points at most a `cell` apart along the traces, and along the `lines` of cursors and
    /// arrows, which mind being covered half as much.
    fn new(plot: Bx, cell: f32, traces: &[[f32; 2]], lines: &[[f32; 2]]) -> Ink {
        let count = |len: f32| (len / cell).ceil().clamp(1.0, 2000.0) as usize;
        let (nx, ny) = (count(plot.w()), count(plot.h()));
        let mut sums = vec![0u32; (nx + 1) * (ny + 1)];
        for (points, weight) in [(lines, 1), (traces, 2)] {
            for p in points.iter().filter(|p| plot.contains(**p)) {
                let (cx, cy) = (((p[0] - plot.x0) / cell) as usize, ((p[1] - plot.y0) / cell) as usize);
                if cx < nx && cy < ny {
                    // marked, not counted: a line drawn with more points is no thicker
                    sums[(cy + 1) * (nx + 1) + cx + 1] = weight;
                }
            }
        }
        for row in 1..=ny {
            let mut run = 0;
            for col in 1..=nx {
                run += sums[row * (nx + 1) + col];
                sums[row * (nx + 1) + col] = run + sums[(row - 1) * (nx + 1) + col];
            }
        }
        Ink { plot, cell, nx, ny, sums }
    }

    /// The ink under `b`, as a share of what one trace straight across it would leave there.
    fn under(&self, b: Bx) -> f32 {
        let col = |x: f32| ((x - self.plot.x0) / self.cell).round().clamp(0.0, self.nx as f32) as usize;
        let row = |y: f32| ((y - self.plot.y0) / self.cell).round().clamp(0.0, self.ny as f32) as usize;
        let at = |cx: usize, cy: usize| self.sums[cy * (self.nx + 1) + cx];
        let (x0, x1, y0, y1) = (col(b.x0), col(b.x1), row(b.y0), row(b.y1));
        let ink = at(x1, y1) + at(x0, y0) - at(x0, y1) - at(x1, y0);
        ink as f32 / 2.0 / (b.w() / self.cell).max(1.0)
    }
}

/// A dot's label: the name and the value over the time or frequency; on a path, the point as a pair
/// (0.50 V, 1.17 V), under its name if it has one.
struct DotLabel {
    name: String,
    value: String,
    at: String,
    size: [f32; 2],
}

const DOT_TEXT: f32 = 14.0;
/// From the dot's centre to its label.
const DOT_GAP: f32 = 10.0;

impl DotLabel {
    fn new(fig: &Figure, d: &Dot, t: &Trace, v: f64, look: &Look, k: f32) -> DotLabel {
        let number = |v: f64, unit: &str| look.number(chart::fmt_value(v, unit, 4));
        let x = fig.dot_reads(d).map_or(d.x, |p| p.0);
        let (name, mut value, mut at) = (d.name.trim().to_string(), number(v, &t.unit), number(x, &fig.x_unit));
        if fig.counts() {
            at = format!("n = {at}");
        }
        if t.path {
            let pair = format!("({at}, {value})");
            (value, at) = if name.is_empty() { (pair, String::new()) } else { (String::new(), pair) };
        }
        let s = DOT_TEXT * k;
        let first = DotLabel::name_width(&name, k) + fonts::width(&value, s, Font::Mono);
        let w = first.max(fonts::width(&at, s, Font::Mono)) + 14.0 * k;
        let h = if at.is_empty() { 24.0 } else { 41.0 };
        DotLabel { name, value, at, size: [w, h * k] }
    }

    /// The name's width with the space after it.
    fn name_width(name: &str, k: f32) -> f32 {
        if name.is_empty() { 0.0 } else { fonts::width(name, DOT_TEXT * k, Font::Medium) + 7.0 * k }
    }

    fn draw(&self, p: &mut Painter, b: Bx, c: Rgba) {
        let (k, look) = (p.k, p.look);
        let s = DOT_TEXT * k;
        p.rect(b, Some(look.panel), Some(Pen::new(1.2 * k, c)), look.radius * k);
        let mid = b.center();
        let named = DotLabel::name_width(&self.name, k);
        let x = mid[0] - (named + fonts::width(&self.value, s, Font::Mono)) / 2.0;
        let y = mid[1] - if self.at.is_empty() { 0.0 } else { 8.5 * k };
        if !self.name.is_empty() {
            p.text_mid(x, y, self.name.as_str(), s, Font::Medium, look.ink, Anchor::Start);
        }
        if !self.value.is_empty() {
            p.text_mid(x + named, y, self.value.as_str(), s, Font::Mono, look.ink, Anchor::Start);
        }
        if !self.at.is_empty() {
            p.text_mid(mid[0], mid[1] + 8.5 * k, self.at.as_str(), s, Font::Mono, look.muted, Anchor::Middle);
        }
    }
}

/// The end of the leader from a dot at `at` to its label `b`: the middle of the side it meets,
/// or a corner; none when the label is right beside the dot.
fn leader_end(at: [f32; 2], b: Bx, k: f32) -> Option<[f32; 2]> {
    let near = [at[0].clamp(b.x0, b.x1), at[1].clamp(b.y0, b.y1)];
    ((near[0] - at[0]).hypot(near[1] - at[1]) > 1.6 * DOT_GAP * k).then_some(near)
}

/// Draws the dots with their labels. A label goes where it was put, or over the dot, beside it
/// or under it, whichever hides the least of the traces (`ink`), and further away on a leader
/// where that is not enough; it covers no box in `taken` and no other label.
fn dots(p: &mut Painter, fig: &Figure, f: &Frame, ink: &Ink, mut taken: Vec<Bx>) {
    let (k, look) = (p.k, p.look);
    let shown: Vec<(usize, &Dot, &Trace, [f32; 2], f64)> = fig
        .dots
        .iter()
        .enumerate()
        .filter_map(|(i, d)| {
            let (x, y, v) = fig.dot_point(d)?;
            let at = f.at([x, y]);
            // not the label of a dot that zooming has left outside
            f.plot.expand(0.5).contains(at).then_some((i, d, fig.traces.get(d.trace)?, at, v))
        })
        .collect();
    let mut labels: Vec<(usize, [f32; 2], DotLabel, Bx)> = Vec::new();
    let area = f.plot.expand(-2.0 * k);
    // those put by hand first: the others keep clear of them
    for (n, (_, d, t, at, v)) in shown.iter().enumerate() {
        if let Some(o) = d.offset.filter(|_| d.label) {
            let l = DotLabel::new(fig, d, t, *v, look, k);
            let c = [at[0] + o[0] * k, at[1] + o[1] * k];
            let b = keep_inside(Bx::new(c[0] - l.size[0] / 2.0, c[1] - l.size[1] / 2.0, c[0] + l.size[0] / 2.0, c[1] + l.size[1] / 2.0), area);
            taken.push(b);
            labels.push((n, *at, l, b));
        }
    }
    for (n, (_, d, t, at, v)) in shown.iter().enumerate() {
        if d.label && d.offset.is_none() {
            let l = DotLabel::new(fig, d, t, *v, look, k);
            let leaders: Vec<[[f32; 2]; 2]> = labels.iter().filter_map(|(_, at, _, b)| Some([*at, leader_end(*at, *b, k)?])).collect();
            let b = dot_label_place(*at, l.size, k, area, ink, &taken, &leaders);
            taken.push(b);
            labels.push((n, *at, l, b));
        }
    }
    let colour = |d: &Dot, t: &Trace| d.color.unwrap_or_else(|| look.trace(t));
    // the leaders under all the labels, the dots over all of them
    for (n, at, _, b) in &labels {
        if let Some(end) = leader_end(*at, *b, k) {
            let c = colour(shown[*n].1, shown[*n].2);
            p.seg(*at, end, Pen::new((1.0 * k).max(0.6), c.alpha(0.8)));
        }
    }
    for (n, _, l, b) in &labels {
        l.draw(p, *b, colour(shown[*n].1, shown[*n].2));
    }
    let r = 6.0 * k;
    for (n, (i, d, t, at, _)) in shown.iter().enumerate() {
        p.out.push(Prim::Ellipse { c: *at, r: [r + 2.5 * k; 2], fill: Some(look.plot.alpha(0.85)), stroke: None });
        p.out.push(Prim::Ellipse { c: *at, r: [r; 2], fill: Some(colour(d, t)), stroke: Some(Pen::new(1.5 * k, look.ink_on(look.plot).mix(look.plot, 0.1))) });
        // the label's hit, then the dot's over it
        if let Some((.., b)) = labels.iter().find(|l| l.0 == n) {
            p.hits.push(Hit { item: Item::DotLabel(*i), bx: *b, seg: None });
        }
        p.hits.push(Hit { item: Item::Dot(*i), bx: Bx::new(at[0] - r, at[1] - r, at[0] + r, at[1] + r).expand(3.0 * k), seg: None });
    }
}

/// Where the label of a dot at `at` goes: see [`dots`].
fn dot_label_place(at: [f32; 2], size: [f32; 2], k: f32, area: Bx, ink: &Ink, taken: &[Bx], leaders: &[[[f32; 2]; 2]]) -> Bx {
    let [w, h] = size;
    // what a step further away costs, a label that touches a trace, and one with a trace all
    // across it
    const FAR: f32 = 0.15;
    const TOUCHES: f32 = 0.5;
    const HIDES: f32 = 1.6;
    let step = 14.0 * k;
    // `b` at `gap` from the dot: over, beside or under it (-1, 0, 1), and to its left or right
    let beside = |dx: f32, dy: f32, gap: [f32; 2]| {
        let along = |at: f32, d: f32, len: f32, gap: f32| if d == 0.0 { at - len / 2.0 } else { at + d * gap + if d < 0.0 { -len } else { 0.0 } };
        let (x, y) = (along(at[0], dx, w, gap[0]), along(at[1], dy, h, gap[1]));
        Bx::new(x, y, x + w, y + h)
    };
    let crosses = |b: &Bx, l: &[[f32; 2]; 2]| {
        let mut on = Vec::new();
        along(l, 4.0 * k, &mut on);
        on.iter().any(|q| b.contains(*q))
    };
    let near = DOT_GAP * k;
    let mut best = (f32::INFINITY, keep_inside(beside(0.0, -1.0, [near; 2]), area));
    for j in 0..30 {
        let far = FAR * j as f32;
        if best.0 <= far {
            break;
        }
        let gap = near + step * j as f32;
        let slant = near + step * j as f32 * 0.7;
        // the neatest first: over the dot, then to its right and left, then under it
        let spots = [
            (0.0, -1.0, [near, gap]),
            (1.0, -1.0, [near, gap]),
            (-1.0, -1.0, [near, gap]),
            (1.0, -1.0, [slant; 2]),
            (-1.0, -1.0, [slant; 2]),
            (1.0, 1.0, [near, gap]),
            (-1.0, 1.0, [near, gap]),
            (1.0, 1.0, [slant; 2]),
            (-1.0, 1.0, [slant; 2]),
            (0.0, 1.0, [near, gap]),
            (1.0, 0.0, [gap, near]),
            (-1.0, 0.0, [gap, near]),
        ];
        for (n, (dx, dy, gap)) in spots.into_iter().enumerate() {
            let b = beside(dx, dy, gap);
            if b.x0 < area.x0 || b.x1 > area.x1 || b.y0 < area.y0 || b.y1 > area.y1 {
                continue;
            }
            let hidden = ink.under(b);
            let mut cost = far + 0.01 * n as f32 + TOUCHES * (hidden * 8.0).min(1.0) + HIDES * hidden.min(2.5);
            let covered: f32 = taken.iter().map(|o| overlap(*o, b.expand(3.0 * k))).sum();
            if covered > 0.0 {
                // only where nothing else is left
                cost += 20.0 + covered / (k * k);
            }
            if cost < best.0 {
                cost += leaders.iter().filter(|l| crosses(&b, l)).count() as f32;
                if let Some(end) = leader_end(at, b, k) {
                    cost += taken.iter().filter(|o| !o.contains(at) && crosses(o, &[at, end])).count() as f32;
                }
            }
            if cost < best.0 {
                best = (cost, b);
            }
        }
    }
    best.1
}

/// What a note covers of the plot: its text, or the window of a detail.
fn note_box(n: &Note, f: &Frame) -> Option<Bx> {
    if n.kind == NoteKind::Detail {
        return n.detail.map(|d| d.on(f.plot));
    }
    (!n.text.trim().is_empty()).then(|| note_text_box(n, f))
}

/// Where a note's text box goes and how large it is.
pub fn note_text_box(n: &Note, f: &Frame) -> Bx {
    let k = f.k;
    let size = n.size * f.note_k;
    let lines: Vec<&str> = n.text.lines().collect();
    let w = lines.iter().map(|l| fonts::width(l, size, Font::Medium)).fold(0.0, f32::max);
    let lh = size * 1.3;
    let h = lh * lines.len().max(1) as f32;
    let pad = if n.boxed { 8.0 * f.note_k } else { 0.0 };
    let a = f.at(n.a);
    let b = match n.kind {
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
        NoteKind::Measure => span::text_place(n, f, [w + 2.0 * pad, h + 2.0 * pad]),
        _ => Bx::new(a[0], a[1], a[0] + w + 2.0 * pad, a[1] + h + 2.0 * pad),
    };
    // all of it on the plot: moved in from an edge it would cross
    keep_inside(b, f.plot.expand(-3.0 * k))
}

/// Where the plot's content is, on a grid of fractions of the plot (the same whatever size it
/// gets): the traces, and more so the dots and the notes. What a box in a corner would hide.
struct Occupancy {
    cells: Vec<f32>,
    /// The weight of the traces and the dots.
    total: f32,
}

const OCC_X: usize = 48;
const OCC_Y: usize = 24;

impl Occupancy {
    /// Of `fig` drawn about as in `frame`: from it comes how large the notes' texts are.
    fn new(fig: &Figure, frame: &Frame) -> Occupancy {
        let unit = Bx::new(0.0, 0.0, 1.0, 1.0);
        let (view, f) = (frame.view, Frame { canvas: unit, plot: unit, ..*frame });
        let mut o = Occupancy { cells: vec![0.0; OCC_X * OCC_Y], total: 0.0 };
        let bars = Bars::of(fig).filter(|b| b.are_apart(frame));
        let mut covered: Vec<[f32; 2]> = Vec::new();
        for b in bars.iter().flat_map(|b| b.on(fig, &f)) {
            b.cover([0.5 / OCC_X as f32, 0.5 / OCC_Y as f32], &mut covered);
        }
        covered.into_iter().for_each(|q| o.mark(q, 1.0));
        for (_, t) in fig.visible().filter(|(_, t)| bars.is_none() || !t.has_bars()) {
            let right = fig.on_right(t);
            let mut last: Option<[f32; 2]> = None;
            for (x, v) in trace_points(t, view.x0, view.x1, 2 * OCC_X, frame.x_log) {
                let y = t.y_of(fig.style, v);
                if !y.is_finite() {
                    last = None;
                    continue;
                }
                let q = [f.px(x), if right { f.py_r(y) } else { f.py(y) }];
                if let Some(a) = last {
                    let n = ((q[0] - a[0]).hypot(q[1] - a[1]) * 2.0 * OCC_X as f32).ceil().clamp(1.0, 400.0) as usize;
                    for i in 1..=n {
                        let s = i as f32 / n as f32;
                        o.mark([a[0] + (q[0] - a[0]) * s, a[1] + (q[1] - a[1]) * s], 1.0);
                    }
                } else {
                    o.mark(q, 1.0);
                }
                last = Some(q);
            }
        }
        for d in &fig.dots {
            if let Some((x, y, _)) = fig.dot_point(d) {
                o.mark(f.at([x, y]), 25.0);
            }
        }
        o.total = o.total.max(1.0);
        // a note is solid all over: a box on two or three cells of one is in its way already
        let mut noted: Vec<[f32; 2]> = Vec::new();
        for n in &fig.notes {
            let (a, b) = (f.at(n.a), f.at(n.b));
            let r = Bx::new(a[0], a[1], b[0], b[1]);
            let step = 0.5 / OCC_X as f32;
            match n.kind {
                NoteKind::Arrow | NoteKind::Line => along(&[a, b], step, &mut noted),
                NoteKind::Measure => along(&span::on_line(n, &f), step, &mut noted),
                NoteKind::Rect | NoteKind::Ellipse | NoteKind::Detail => along(&[[r.x0, r.y0], [r.x1, r.y0], [r.x1, r.y1], [r.x0, r.y1], [r.x0, r.y0]], step, &mut noted),
                NoteKind::Text | NoteKind::Band => {}
            }
            if let Some(t) = note_box(n, frame) {
                let p = frame.plot;
                let [x0, x1] = [t.x0, t.x1].map(|x| ((x - p.x0) / p.w() * OCC_X as f32).round() as usize);
                let [y0, y1] = [t.y0, t.y1].map(|y| ((y - p.y0) / p.h() * OCC_Y as f32).round() as usize);
                noted.extend((y0..y1).flat_map(|y| (x0..x1).map(move |x| [(x as f32 + 0.5) / OCC_X as f32, (y as f32 + 0.5) / OCC_Y as f32])));
            }
        }
        let mut cells: Vec<usize> = noted.into_iter().filter_map(Occupancy::cell).collect();
        cells.sort_unstable();
        cells.dedup();
        for i in cells {
            o.cells[i] += 0.02 * o.total;
        }
        o
    }

    fn cell(q: [f32; 2]) -> Option<usize> {
        let there = (0.0..1.0).contains(&q[0]) && (0.0..1.0).contains(&q[1]);
        there.then(|| (q[1] * OCC_Y as f32) as usize * OCC_X + (q[0] * OCC_X as f32) as usize)
    }

    fn mark(&mut self, q: [f32; 2], weight: f32) {
        if let Some(i) = Occupancy::cell(q) {
            self.cells[i] += weight;
            self.total += weight;
        }
    }

    /// How much of the content is under `b`, a box on `plot`: the share of the traces and dots,
    /// and 0.02 for each cell of a note.
    fn hidden(&self, b: Bx, plot: Bx) -> f32 {
        if self.total <= 0.0 || plot.w() <= 0.0 || plot.h() <= 0.0 {
            return 0.0;
        }
        let (gx, gy) = (OCC_X as f32, OCC_Y as f32);
        let cx = |x: f32| (((x - plot.x0) / plot.w()) * gx).clamp(0.0, gx);
        let cy = |y: f32| (((y - plot.y0) / plot.h()) * gy).clamp(0.0, gy);
        let (x0, x1, y0, y1) = (cx(b.x0).round() as usize, cx(b.x1).round() as usize, cy(b.y0).round() as usize, cy(b.y1).round() as usize);
        let mut sum = 0.0;
        for row in y0..y1 {
            sum += self.cells[row * OCC_X + x0..row * OCC_X + x1].iter().sum::<f32>();
        }
        sum / self.total
    }
}

/// `b` moved as little as it takes to lie in `area`, along each axis where it fits.
fn keep_inside(b: Bx, area: Bx) -> Bx {
    let shift = |lo: f32, hi: f32, a0: f32, a1: f32| {
        if hi - lo > a1 - a0 {
            0.0
        } else if lo < a0 {
            a0 - lo
        } else if hi > a1 {
            a1 - hi
        } else {
            0.0
        }
    };
    let (dx, dy) = (shift(b.x0, b.x1, area.x0, area.x1), shift(b.y0, b.y1, area.y0, area.y1));
    Bx { x0: b.x0 + dx, y0: b.y0 + dy, x1: b.x1 + dx, y1: b.y1 + dy }
}

fn note_text(p: &mut Painter, n: &Note, f: &Frame, col: Rgba) -> Option<Bx> {
    if n.text.trim().is_empty() {
        return None;
    }
    let (k, look) = (p.k, p.look);
    let b = note_text_box(n, f);
    let size = n.size * f.note_k;
    if n.boxed {
        let edge = if n.plain_edge { Pen::new(k, look.panel_line) } else { Pen::new(1.2 * k, col) };
        p.rect(b, Some(look.panel), Some(edge), look.radius * k);
    }
    let pad = if n.boxed { 8.0 * f.note_k } else { 0.0 };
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
        NoteKind::Measure => span::draw(p, f, i, n, col, pen),
        NoteKind::Detail => detail::draw(p, fig, f, i, n, col, pen),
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
    if n.bare {
        // its ends are still to be picked
        for x in [x0, x1] {
            p.hits.push(Hit { item: Item::Note(i), bx: Bx::new(x - 4.0 * k, r.y0, x + 4.0 * k, r.y1), seg: None });
        }
        return;
    }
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

/// Between a box in a corner and the plot's edges, at k = 1.
const CORNER_GAP: f32 = 12.0;

/// The box of a group of lines in a corner of the plot.
fn corner_box(f: &Frame, place: Place, w: f32, h: f32) -> Bx {
    corner_rect(f.plot, f.k, place, w, h)
}

/// A box of `w` by `h` in a corner of `r`, 12 k in from its edges.
fn corner_rect(r: Bx, k: f32, place: Place, w: f32, h: f32) -> Bx {
    let m = CORNER_GAP * k;
    let (x0, y0) = match place {
        Place::TopLeft => (r.x0 + m, r.y0 + m),
        Place::BottomLeft => (r.x0 + m, r.y1 - m - h),
        Place::BottomRight => (r.x1 - m - w, r.y1 - m - h),
        _ => (r.x1 - m - w, r.y0 + m),
    };
    Bx::new(x0, y0, x0 + w, y0 + h)
}

/// Whether the samples of a trace, with its line in `runs`, are few and far apart on the plot.
fn sparse(t: &Trace, k: f32, runs: &[Vec<[f32; 2]>]) -> bool {
    let n: usize = runs.iter().map(Vec::len).sum();
    let ends = runs.iter().find_map(|r| r.first()).zip(runs.iter().rev().find_map(|r| r.last()));
    // how far they are apart: across, or along a path (a curve filled in has none few)
    let long = if !t.path {
        ends.map_or(0.0, |(a, b)| b[0] - a[0])
    } else if t.curve == Curve::Sinc {
        0.0
    } else {
        runs.iter().flat_map(|r| r.windows(2)).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum()
    };
    n >= 2 && long / n as f32 > 14.0 * k
}

/// The marks of a trace, the `nth` of those shown, with its line in `runs`. A shape marks every
/// sample while they stand apart, else places spread evenly along the line, those of one trace
/// between those of the next; without one, samples few and far apart get dots.
fn trace_marks(t: &Trace, nth: usize, c: Rgba, look: &Look, f: &Frame, runs: &[Vec<[f32; 2]>], place: impl Fn(f64, f64) -> Option<[f32; 2]>) -> Option<Prim> {
    let k = f.k;
    let shown = |q: &[f32; 2]| f.plot.expand(0.5).contains(*q);
    if !t.marker.is_shape() {
        let sparse = sparse(t, k, runs);
        // every sample without a line, and one that stands alone, which no line would show; the
        // corners of bars are none
        let all = t.line == LineStyle::Off || sparse && t.marker == Marker::Auto && !t.area;
        let at: Vec<[f32; 2]> = runs.iter().filter(|r| all || r.len() == 1).flatten().copied().filter(shown).collect();
        return match () {
            () if at.is_empty() => None,
            () if all && !sparse => Some(Prim::Dots { pts: at, size: t.width.max(1.2) * k, color: c }),
            () => Some(Prim::Marks { at, shape: Marker::Circle, r: 2.4 * k, fill: Some(c), stroke: None }),
        };
    }
    let r = mark_radius(t, k);
    let d = &t.data;
    if t.path {
        let at = path_marks(t, r, k, nth, f, runs, place);
        let (fill, stroke) = mark_paint(t, c, look, k);
        return (!at.is_empty()).then_some(Prim::Marks { at, shape: t.marker, r, fill, stroke: Some(stroke) });
    }
    let n = d.x.len().min(d.y.len());
    let from = d.x[..n].partition_point(|&x| x < f.view.x0);
    let to = d.x[..n].partition_point(|&x| x <= f.view.x1);
    // every sample, unless there are more than fit side by side
    let most = (f.plot.w() / (2.5 * r)) as usize + 2;
    let mut at: Vec<[f32; 2]> = (from..to).filter_map(|i| place(d.x[i], d.y[i])).take(most + 1).collect();
    let crowded = at.first().zip(at.last()).is_some_and(|(a, b)| at.len() > 1 && b[0] - a[0] < 2.5 * r * (at.len() - 1) as f32);
    if crowded || at.len() > most {
        at.clear();
        let step = (10.0 * r).max(60.0 * k);
        let mut x = f.plot.x0 + step * (0.4 + 0.25 * (nth % 4) as f32);
        for run in runs {
            // none in a gap of the line
            while run.first().is_some_and(|q| x < q[0] && run.len() > 1) {
                x += step;
            }
            for w in run.windows(2) {
                let ([x0, y0], [x1, y1]) = (w[0], w[1]);
                while x <= x1 {
                    at.push([x, if x1 > x0 { y0 + (y1 - y0) * (x - x0) / (x1 - x0) } else { y0 }]);
                    x += step;
                }
            }
            // samples that stand alone: the next one past each place
            if let [q] = run[..]
                && q[0] >= x
            {
                at.push(q);
                x = q[0] + step;
            }
        }
    }
    at.retain(shown);
    (!at.is_empty()).then(|| {
        let (fill, stroke) = mark_paint(t, c, look, k);
        Prim::Marks { at, shape: t.marker, r, fill, stroke: Some(stroke) }
    })
}

/// Where the marks of a path go: on every sample while they stand apart, else evenly along its line.
fn path_marks(t: &Trace, r: f32, k: f32, nth: usize, f: &Frame, runs: &[Vec<[f32; 2]>], place: impl Fn(f64, f64) -> Option<[f32; 2]>) -> Vec<[f32; 2]> {
    let shown = |q: &[f32; 2]| f.plot.expand(0.5).contains(*q);
    let far = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    // as many as fit on the plot side by side a few times over
    if t.len() <= 400 {
        let all: Vec<[f32; 2]> = (0..t.len()).filter_map(|i| place(t.data.x[i], t.data.y[i])).filter(shown).collect();
        if all.windows(2).filter(|w| far(w[0], w[1]) < 2.5 * r).count() * 10 <= all.len() {
            return all;
        }
    }
    let step = (10.0 * r).max(60.0 * k);
    let mut left = step * (0.4 + 0.25 * (nth % 4) as f32);
    let mut at = Vec::new();
    for w in runs.iter().flat_map(|r| r.windows(2)) {
        let len = far(w[0], w[1]);
        let mut s = left;
        while s <= len && len > 0.0 {
            at.push([w[0][0] + (w[1][0] - w[0][0]) * s / len, w[0][1] + (w[1][1] - w[0][1]) * s / len]);
            s += step;
        }
        left = s - len;
    }
    at.retain(shown);
    at
}

/// The room each of these marks takes.
fn mark_boxes(marks: &Prim) -> Vec<Bx> {
    let Prim::Marks { at, shape, r, stroke, .. } = marks else { return Vec::new() };
    let pen = stroke.as_ref().map_or(0.0, |s| s.width / 2.0);
    let [w, h] = if *shape == Marker::Dash { [DASH * r, 0.0] } else { [*r; 2] }.map(|v| v + pen);
    at.iter().map(|c| Bx::new(c[0] - w, c[1] - h, c[0] + w, c[1] + h)).collect()
}

fn mark_radius(t: &Trace, k: f32) -> f32 {
    t.mark_size.clamp(3.0, 60.0) * k / 2.0
}

/// What fills a mark and its outline.
fn mark_paint(t: &Trace, c: Rgba, look: &Look, k: f32) -> (Option<Rgba>, Pen) {
    let fill = t.marker.is_closed().then_some(if t.hollow { look.plot } else { c });
    (fill, Pen::new((0.8 * t.width).clamp(1.2, 3.0) * k, c))
}

/// The legend's lines: the name (and the scale in scope style) and the trace it stands for.
fn legend_entries<'a>(fig: &'a Figure, look: &Look) -> Vec<(String, &'a Trace)> {
    // a curve on the scale of the trace under it needs none of its own
    let placed = |t: &Trace| (t.per_div, t.offset, t.unit.clone());
    let told = |t: &Trace| t.is_calculated() && fig.visible().any(|(_, o)| !o.is_calculated() && placed(o) == placed(t));
    fig.visible()
        .map(|(_, t)| {
            let scale = if fig.style == Style::Scope && !told(t) { format!("  {}/div", look.number(si(t.per_div, &t.unit))) } else { String::new() };
            (format!("{}{scale}", t.name), t)
        })
        .collect()
}

const LEGEND_SAMPLE: f32 = 26.0;
const LEGEND_GAP: f32 = 10.0;

fn legend_size(fig: &Figure, look: &Look, k: f32) -> [f32; 2] {
    let entries = legend_entries(fig, look);
    let (size, row, pad) = (15.0 * k, 24.0 * k, 10.0 * k);
    let w = entries.iter().map(|(s, _)| (LEGEND_SAMPLE + LEGEND_GAP) * k + fonts::width(s, size, Font::Medium)).fold(0.0, f32::max) + 2.0 * pad;
    let h = row * entries.len() as f32 + 2.0 * pad - (row - size * 1.2);
    [w, h]
}

/// The `nth` entry of the legend: the trace's line, or its flag where all lines are alike.
fn legend_entry(p: &mut Painter, x: f32, cy: f32, nth: usize, (s, t): &(String, &Trace), flags: &[String]) {
    if let Some(tag) = flags.get(nth) {
        flag(p, x + (LEGEND_SAMPLE - 1.0) * p.k, cy, t, tag.clone());
    } else {
        sample_line(p, x, cy, t);
        if p.dotted.contains(&nth) {
            // as much larger as the line is wider than in the plot
            let at = vec![[x + LEGEND_SAMPLE * p.k / 2.0, cy]];
            p.out.push(Prim::Marks { at, shape: Marker::Circle, r: 3.6 * p.k, fill: Some(p.look.trace(t)), stroke: None });
        }
    }
    p.text_mid(x + (LEGEND_SAMPLE + LEGEND_GAP) * p.k, cy, s.clone(), 15.0 * p.k, Font::Medium, p.look.ink, Anchor::Start);
}

/// The line and the mark of a trace as the legend shows them, 26 px wide from the origin.
pub fn legend_sample(t: &Trace, look: &Look) -> Vec<Prim> {
    let mut p = Painter::new(look, 1.0);
    sample_line(&mut p, 0.0, 0.0, t);
    p.out
}

fn sample_line(p: &mut Painter, x: f32, cy: f32, t: &Trace) {
    let (k, look) = (p.k, p.look);
    let c = look.trace(t);
    if t.has_bars() {
        let r = Bx::new(x + 3.0 * k, cy - 6.0 * k, x + (LEGEND_SAMPLE - 3.0) * k, cy + 6.0 * k);
        if t.shade == Shade::Tint {
            p.rect(r, Some(c), None, 0.0);
        } else {
            p.out.push(area_under(&[[r.x0, r.y0], [r.x1, r.y0]], r.y1, t.shade, c, k));
            p.rect(r, None, Some(Pen::new(1.5 * k, c)), 0.0);
        }
        return;
    }
    if t.area && !t.path {
        // a filled one as a small bar
        let r = Bx::new(x, cy - 6.0 * k, x + LEGEND_SAMPLE * k, cy + 6.0 * k);
        let tint = (t.shade == Shade::Tint).then(|| c.alpha(AREA_INK));
        if tint.is_none() {
            p.out.push(area_under(&[[r.x0, r.y0], [r.x1, r.y0]], r.y1, t.shade, c, k));
        }
        p.rect(r, tint, (t.line != LineStyle::Off).then(|| t.line.pen(2.0 * k, c)), 0.0);
    } else if t.line != LineStyle::Off {
        // a little bolder than in the plot; a pattern is that of a thinner line, to show whole
        let pen = Pen { width: 3.0 * k, ..t.line.pen(if t.line == LineStyle::Dashed { 1.6 } else { 2.0 } * k, c) };
        p.seg([x, cy], [x + LEGEND_SAMPLE * k, cy], pen);
    }
    let at = vec![[x + LEGEND_SAMPLE * k / 2.0, cy]];
    if t.marker.is_shape() {
        let (fill, stroke) = mark_paint(t, c, look, k);
        let r = if t.marker == Marker::Dash { 7.0 * k } else { mark_radius(t, k).min(7.0 * k) };
        p.out.push(Prim::Marks { at, shape: t.marker, r, fill, stroke: Some(stroke) });
    } else if t.line == LineStyle::Off {
        p.out.push(Prim::Marks { at, shape: Marker::Circle, r: 3.0 * k, fill: Some(c), stroke: None });
    }
}

/// The legend in a box: in a corner of the plot or beside it.
fn legend_box(p: &mut Painter, fig: &Figure, b: Bx) {
    let (k, look) = (p.k, p.look);
    let entries = legend_entries(fig, look);
    let (size, row, pad) = (15.0 * k, 24.0 * k, 10.0 * k);
    let flags = if look.mono && in_own_bands(fig) { flag_tags(fig) } else { Vec::new() };
    p.rect(b, Some(look.panel), Some(Pen::new(1.0 * k, look.panel_line)), look.radius * k);
    for (i, e) in entries.iter().enumerate() {
        legend_entry(p, b.x0 + pad, b.y0 + pad + size * 0.6 + row * i as f32, i, e, &flags);
    }
    p.hits.push(Hit { item: Item::Legend, bx: b, seg: None });
}

/// The width of the legend on one line.
fn legend_row_width(fig: &Figure, look: &Look, k: f32) -> f32 {
    let entries = legend_entries(fig, look);
    entries.iter().map(|(s, _)| (LEGEND_SAMPLE + LEGEND_GAP) * k + fonts::width(s, 15.0 * k, Font::Medium)).sum::<f32>()
        + 28.0 * k * entries.len().saturating_sub(1) as f32
}

/// The legend on one line under the plot, centred.
fn legend_row(p: &mut Painter, fig: &Figure, f: &Frame, y: f32) {
    let k = p.k;
    let entries = legend_entries(fig, p.look);
    let widths: Vec<f32> = entries.iter().map(|(s, _)| (LEGEND_SAMPLE + LEGEND_GAP) * k + fonts::width(s, 15.0 * k, Font::Medium)).collect();
    let total = legend_row_width(fig, p.look, k);
    let x0 = (f.plot.x0 + f.plot.x1) / 2.0 - total / 2.0;
    let mut x = x0;
    let cy = y + 15.0 * k;
    let flags = if p.look.mono && in_own_bands(fig) { flag_tags(fig) } else { Vec::new() };
    for (i, (e, w)) in entries.iter().zip(&widths).enumerate() {
        legend_entry(p, x, cy, i, e, &flags);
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
                // never on another box
                Item::Legend | Item::Readout | Item::Table if overlap(b, h.bx) > 0.0 => 1e9,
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

/// Height of a box's title row (the table's head, "Cursors").
const HEAD_H: f32 = 33.0;

/// The heads of the table's columns; the first where there is more in it than measurements.
const TABLE_HEAD: [&str; 5] = ["Measurement", "Value", "Mean", "Min", "Max"];
const MIXED_HEAD: &str = "Quantity";

fn table_head(fig: &Figure, column: usize) -> &'static str {
    let mixed = column == 0 && fig.table.iter().any(|r| !matches!(r.source, RowSource::Measured | RowSource::Trace { .. }));
    if mixed { MIXED_HEAD } else { TABLE_HEAD[column] }
}
/// Between two groups of the table's rows, at k = 1.
const TABLE_GAP: f32 = 16.0;

/// The measurement table as drawn: its scale, its columns, and its rows in groups side by
/// side. Every size in it grows with k, so the columns are measured once, at k = 1.
#[derive(Clone, Copy, Debug)]
struct TableFit {
    k: f32,
    /// Column widths at k = 1: the name, the value, then the statistics when they are shown.
    cols: [f32; 5],
    n: usize,
    rows: usize,
    groups: usize,
}

impl TableFit {
    fn new(fig: &Figure, stats: bool) -> TableFit {
        let size = 14.5;
        let n = if stats { 5 } else { 2 };
        let mut cols = [0.0; 5];
        for (c, w) in cols.iter_mut().enumerate().take(n) {
            let font = if c == 0 { Font::Medium } else { Font::Mono };
            let cells = fig.table.iter().map(|r| match c {
                0 => fonts::width(&r.name, size, font) + 16.0,
                1 => fonts::width(&r.value, size, Font::MonoBold),
                _ => r.stats.get(c - 2).map_or(0.0, |s| fonts::width(s, size, font)),
            });
            *w = cells.fold(fonts::width(table_head(fig, c), 12.5, Font::Medium), f32::max) + 18.0;
        }
        TableFit { k: 1.0, cols, n, rows: fig.table.len(), groups: 1 }
    }

    fn at(self, k: f32, groups: usize) -> TableFit {
        TableFit { k, groups: groups.max(1), ..self }
    }

    fn columns(&self) -> Vec<f32> {
        self.cols[..self.n].iter().map(|c| c * self.k).collect()
    }

    /// The width of a group of rows.
    fn width(&self) -> f32 {
        (self.cols[..self.n].iter().sum::<f32>() + 16.0) * self.k
    }

    fn total_width(&self) -> f32 {
        let g = self.groups as f32;
        self.width() * g + TABLE_GAP * self.k * (g - 1.0)
    }

    /// Rows in a group.
    fn group_rows(&self) -> usize {
        self.rows.div_ceil(self.groups).max(1)
    }

    fn height(&self) -> f32 {
        (27.0 * (self.group_rows() + 1) as f32 + 12.0) * self.k
    }
}

/// The measurement table in box `b`, its rows in groups side by side; a wider box gives the
/// room to the names.
fn table(p: &mut Painter, fig: &Figure, b: Bx, t: &TableFit) {
    let gw = if t.groups <= 1 { b.w() } else { t.width() };
    for (g, rows) in fig.table.chunks(t.group_rows()).enumerate() {
        let x0 = b.x0 + g as f32 * (gw + TABLE_GAP * t.k);
        table_group(p, fig, Bx::new(x0, b.y0, x0 + gw, b.y1), t, rows);
    }
    p.hits.push(Hit { item: Item::Table, bx: b, seg: None });
}

fn table_group(p: &mut Painter, fig: &Figure, b: Bx, t: &TableFit, rows: &[Row]) {
    let (k, look) = (t.k, p.look);
    let mut cols = t.columns();
    if let Some(c) = cols.first_mut() {
        *c += (b.w() - t.width()).max(0.0);
    }
    let row = 27.0 * k;
    let size = 14.5 * k;
    p.rect(b, Some(look.panel), Some(Pen::new(1.0 * k, look.panel_line)), look.radius * k);
    let mut x = b.x0 + 8.0 * k;
    let hy = b.y0 + 6.0 * k + row / 2.0;
    for (c, cw) in cols.iter().enumerate() {
        let (tx, anchor) = if c == 0 { (x + 9.0 * k, Anchor::Start) } else { (x + cw - 9.0 * k, Anchor::End) };
        p.text_mid(tx, hy, table_head(fig, c), 12.5 * k, Font::Medium, look.muted, anchor);
        x += cw;
    }
    p.seg([b.x0 + 8.0 * k, b.y0 + 6.0 * k + row], [b.x1 - 8.0 * k, b.y0 + 6.0 * k + row], Pen::new(1.0 * k, look.panel_line));
    for (i, r) in rows.iter().enumerate() {
        let cy = b.y0 + 6.0 * k + row * (i + 1) as f32 + row / 2.0;
        let mut x = b.x0 + 8.0 * k;
        p.rect(Bx::new(x + 2.0 * k, cy - 7.0 * k, x + 5.0 * k, cy + 7.0 * k), Some(fig.row_colour(r, look)), None, 1.5 * k);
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
}

/// The width of an item of the line of settings.
fn info_width(it: &Info, look: &Look, k: f32) -> f32 {
    let size = 14.0 * k;
    let tag_w = fonts::width(&it.tag, size, Font::MonoBold) + 12.0 * k;
    let text_w = fonts::width(&it.text, size, Font::Mono);
    if look.hantek { (tag_w + text_w + 28.0 * k).max(150.0 * k) } else { tag_w + 8.0 * k + text_w }
}

/// The items of the line of settings on rows from `x0` to `x1`: each row's items, with where
/// each starts and how wide it is.
fn info_layout(items: &[Info], look: &Look, k: f32, x0: f32, x1: f32) -> Vec<Vec<(usize, f32, f32)>> {
    let gap = if look.hantek { 8.0 * k } else { 22.0 * k };
    let mut rows: Vec<Vec<(usize, f32, f32)>> = Vec::new();
    let mut x = x0;
    for (i, it) in items.iter().enumerate() {
        let w = info_width(it, look, k);
        if rows.is_empty() || (x > x0 && x + w > x1) {
            rows.push(Vec::new());
            x = x0;
        }
        if let Some(r) = rows.last_mut() {
            r.push((i, x, w));
        }
        x += w + gap;
    }
    rows
}

/// The line of settings under the plot, on the rows `info_layout` gave, from `y` down; `legend`
/// when it is the legend too.
fn info_line(p: &mut Painter, fig: &Figure, items: &[Info], rows: &[Vec<(usize, f32, f32)>], y: f32, h: f32, legend: bool) {
    let (k, look) = (p.k, p.look);
    let size = 14.0 * k;
    let mut named: Option<Bx> = None;
    for (n, row) in rows.iter().enumerate() {
        let y = y + n as f32 * (h + INFO_ROW_GAP * k);
        for &(i, x, w) in row {
            let it = &items[i];
            let c = it.role.map_or(look.ink, |r| fig.role_colour(r, look));
            if legend && it.role.is_some() {
                let b = Bx::new(x, y, x + w, y + h);
                named = Some(named.map_or(b, |a| a.union(b)));
            }
            if look.hantek {
                // a solid box: the tag on the left, the text on the right
                let b = Bx::new(x, y, x + w, y + h);
                let fill = if it.role.is_some() { c } else { Rgba::rgb(0xa8a6a1) };
                p.rect(b, Some(fill), None, 2.0 * k);
                let ink = look.ink_on(fill);
                p.text_mid(b.x0 + 8.0 * k, b.center()[1], it.tag.clone(), 17.0 * k, Font::Bold, ink, Anchor::Start);
                p.text_mid(b.x1 - 8.0 * k, b.center()[1], it.text.clone(), size, Font::Medium, ink, Anchor::End);
            } else {
                let tag_w = fonts::width(&it.tag, size, Font::MonoBold) + 12.0 * k;
                let tb = Bx::new(x, y + h / 2.0 - 10.0 * k, x + tag_w, y + h / 2.0 + 10.0 * k);
                p.rect(tb, Some(c), None, 4.0 * k);
                p.text_mid(tb.center()[0], tb.center()[1], it.tag.clone(), size, Font::MonoBold, look.ink_on(c), Anchor::Middle);
                p.text_mid(tb.x1 + 8.0 * k, tb.center()[1], it.text.clone(), size, Font::Mono, if it.role.is_some() && !look.mono { c } else { look.ink }, Anchor::Start);
            }
        }
    }
    if let Some(bx) = named {
        p.hits.push(Hit { item: Item::Legend, bx, seg: None });
    }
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
    match p.dash {
        Some([d, g, d2, g2]) if (d, g) == (d2, g2) => {
            let _ = write!(s, r#" stroke-dasharray="{d:.2} {g:.2}""#);
        }
        Some([d, g, d2, g2]) => {
            let _ = write!(s, r#" stroke-dasharray="{d:.2} {g:.2} {d2:.2} {g2:.2}""#);
        }
        None => {}
    }
    s
}

/// How an SVG file has its text.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Letters {
    /// The outlines of the letters: every program and computer shows them alike.
    #[default]
    Shapes,
    /// Text to search and edit. A computer without the fonts takes others, of other widths.
    Text,
}

impl Letters {
    pub const ALL: [Letters; 2] = [Letters::Shapes, Letters::Text];

    pub fn label(self) -> &'static str {
        match self {
            Letters::Shapes => "As shapes",
            Letters::Text => "As text",
        }
    }
}

/// The figure as an SVG document, a unit to a pixel, its text as shapes.
pub fn svg(scene: &Scene) -> String {
    svg_sized(scene, None, Letters::Shapes)
}

/// The figure as an SVG file that prints `width_cm` wide.
pub fn svg_printed(scene: &Scene, width_cm: f32, letters: Letters) -> String {
    svg_sized(scene, Some(width_cm), letters)
}

/// Path data in relative steps of a hundredth of a unit: a page of letters stays small, and no
/// rounding adds up.
#[derive(Default)]
struct PathData {
    d: String,
    /// The current point and the start of the subpath, in hundredths.
    at: [i32; 2],
    from: [i32; 2],
}

impl PathData {
    fn step(&mut self, op: char, pts: &[[f32; 2]]) {
        self.d.push(op);
        let here = self.at;
        for q in pts {
            self.at = q.map(|v| (v * 100.0).round() as i32);
            self.number(self.at[0] - here[0]);
            self.number(self.at[1] - here[1]);
        }
        if op == 'm' {
            self.from = self.at;
        }
    }

    fn close(&mut self) {
        self.d.push('z');
        self.at = self.from;
    }

    /// Writes `v` hundredths, as short as it goes: 3, -.5, 1.25.
    fn number(&mut self, v: i32) {
        let (whole, part) = (v.unsigned_abs() / 100, v.unsigned_abs() % 100);
        if v < 0 {
            self.d.push('-');
        } else if self.d.ends_with(|c: char| c.is_ascii_digit()) {
            self.d.push(' ');
        }
        if whole > 0 || part == 0 {
            let _ = write!(self.d, "{whole}");
        }
        if part > 0 {
            let _ = if part % 10 == 0 { write!(self.d, ".{}", part / 10) } else { write!(self.d, ".{part:02}") };
        }
    }
}

/// The letters of `t`, set in `runs`, as one outline.
fn text_path(t: &Text, runs: &[fonts::Run]) -> String {
    let line = t.baseline(runs.last().map_or(0.0, |r| (r.x + r.width) * t.size));
    let mut path = PathData::default();
    for r in runs {
        for (c, x) in r.places() {
            let at = |q: [f32; 2]| line.at((x + q[0] * r.scale) * t.size, (r.rise + q[1] * r.scale) * t.size);
            for step in fonts::outline(r.font, c) {
                match step {
                    fonts::Step::Move(a) => path.step('m', &[at(a)]),
                    fonts::Step::Line(a) => path.step('l', &[at(a)]),
                    fonts::Step::Quad(q) => path.step('q', &q.map(at)),
                    fonts::Step::Cubic(q) => path.step('c', &q.map(at)),
                    fonts::Step::Close => path.close(),
                }
            }
        }
    }
    path.d
}

fn svg_sized(scene: &Scene, width_cm: Option<f32>, letters: Letters) -> String {
    let c = scene.frame.canvas;
    let (w, h) = (c.w().round(), c.h().round());
    let size = match width_cm {
        Some(cm) => format!(r#"width="{cm:.2}cm" height="{:.2}cm""#, cm * h / w.max(1.0)),
        None => format!(r#"width="{w}" height="{h}""#),
    };
    let mut s = String::with_capacity(64 * 1024);
    let _ = writeln!(s, r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" {size} viewBox="0 0 {w} {h}">"#);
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
            Prim::Strokes { segs, pen } => {
                if segs.is_empty() {
                    continue;
                }
                let mut d = String::with_capacity(segs.len() * 28);
                for [a, b] in segs {
                    let _ = write!(d, "M{:.2} {:.2}L{:.2} {:.2}", a[0], a[1], b[0], b[1]);
                }
                let _ = writeln!(s, r#"<path d="{d}" fill="none" {}/>"#, stroke_attr(pen));
            }
            Prim::Poly { pts, fill } => {
                let points: Vec<String> = pts.iter().map(|q| format!("{:.2},{:.2}", q[0], q[1])).collect();
                let _ = writeln!(s, r#"<polygon points="{}" {}/>"#, points.join(" "), fill_attr(*fill));
            }
            Prim::Area { pts, base, fill } => {
                let points: Vec<String> = area_corners(pts, *base).iter().map(|q| format!("{:.2},{:.2}", q[0], q[1])).collect();
                let _ = writeln!(s, r#"<polygon points="{}" {}/>"#, points.join(" "), fill_attr(*fill));
            }
            Prim::Ellipse { c, r, fill, stroke } => {
                let f = fill.map_or(r#"fill="none""#.to_string(), fill_attr);
                let st = stroke.as_ref().map(stroke_attr).unwrap_or_default();
                let _ = writeln!(s, r#"<ellipse cx="{:.2}" cy="{:.2}" rx="{:.2}" ry="{:.2}" {f} {st}/>"#, c[0], c[1], r[0], r[1]);
            }
            Prim::Marks { at, shape, r, fill, stroke } => {
                if at.is_empty() {
                    continue;
                }
                let mut d = String::with_capacity(at.len() * 40);
                for c in at {
                    if *shape == Marker::Circle {
                        let _ = write!(d, "M{:.2} {:.2}a{r:.2} {r:.2} 0 1 0 {:.2} 0a{r:.2} {r:.2} 0 1 0 -{:.2} 0z", c[0] - r, c[1], 2.0 * r, 2.0 * r);
                    }
                    for part in shape.corners(*c, *r) {
                        for (i, q) in part.iter().enumerate() {
                            let _ = write!(d, "{}{:.2} {:.2}", if i == 0 { "M" } else { "L" }, q[0], q[1]);
                        }
                        if shape.is_closed() {
                            d.push('z');
                        }
                    }
                }
                let f = fill.map_or(r#"fill="none""#.to_string(), fill_attr);
                let st = stroke.as_ref().map(stroke_attr).unwrap_or_default();
                let _ = writeln!(s, r#"<path d="{d}" {f} {st} stroke-linejoin="round" stroke-linecap="round"/>"#);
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
            Prim::Text(t) if letters == Letters::Shapes => {
                let runs = fonts::runs(&t.text, t.font);
                let d = text_path(t, &runs);
                if d.is_empty() {
                    continue;
                }
                let text: String = runs.iter().map(|r| r.text.as_str()).collect();
                let path = format!(r#"<path aria-label="{}" d="{d}" {}/>"#, esc(text.trim()), fill_attr(t.color));
                match &t.link {
                    Some(url) => {
                        // the whole line can be clicked, not the letters alone
                        let line = t.baseline(fonts::width(&t.text, t.size, t.font));
                        let (a, b) = (line.at(0.0, fonts::ascent(t.size, t.font)), line.at(fonts::width(&t.text, t.size, t.font), -fonts::descent(t.size, t.font)));
                        let _ = writeln!(
                            s,
                            r#"<a xlink:href="{url}" href="{url}"><rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="none" pointer-events="all"/>{path}</a>"#,
                            a[0].min(b[0]),
                            a[1].min(b[1]),
                            (b[0] - a[0]).abs(),
                            (b[1] - a[1]).abs(),
                            url = esc(url),
                        );
                    }
                    None => {
                        let _ = writeln!(s, "{path}");
                    }
                }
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
                // characters the font lacks, scripts and what follows a narrow gap go in runs of
                // their own, each placed by hand
                let runs = fonts::runs(&t.text, t.font);
                let (anchor, body) = match &runs[..] {
                    [] => (anchor, String::new()),
                    [one] => (anchor, esc(&one.text)),
                    [.., last] => {
                        let total = (last.x + last.width) * t.size;
                        let x0 = match t.anchor {
                            Anchor::Start => t.at[0],
                            Anchor::Middle => t.at[0] - total / 2.0,
                            Anchor::End => t.at[0] - total,
                        };
                        let mut body = String::new();
                        for r in &runs {
                            let _ = write!(body, r#"<tspan x="{:.2}""#, x0 + r.x * t.size);
                            if r.rise != 0.0 || r.scale != 1.0 {
                                let _ = write!(body, r#" y="{:.2}" font-size="{:.2}""#, t.at[1] - r.rise * t.size, r.scale * t.size);
                            } else if runs.iter().any(|r| r.rise != 0.0) {
                                let _ = write!(body, r#" y="{:.2}""#, t.at[1]);
                            }
                            let _ = write!(body, r#" font-family="{}" font-weight="{}">{}</tspan>"#, r.font.css_family(), r.font.weight(), esc(&r.text));
                        }
                        ("start", body)
                    }
                };
                let text = format!(
                    r#"<text x="{:.2}" y="{:.2}" font-family="{}" font-size="{:.2}" font-weight="{}" {} text-anchor="{anchor}"{transform} xml:space="preserve">{body}</text>"#,
                    t.at[0],
                    t.at[1],
                    t.font.css_family(),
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

/// Renders the figure at `scale` x its size: RGBA pixels, width, height.
pub fn png(scene: &Scene, scale: f32) -> Result<(Vec<u8>, u32, u32), String> {
    let c = scene.frame.canvas;
    let [w, h] = [c.w(), c.h()].map(|v| (v * scale).round().max(1.0) as u32);
    Ok((png_sized(scene, w, h)?, w, h))
}

/// Renders the figure on `w` x `h` pixels (RGBA), as large as it goes.
pub fn png_sized(scene: &Scene, w: u32, h: u32) -> Result<Vec<u8>, String> {
    if (w as u64) * (h as u64) > 150_000_000 {
        return Err("the image would be too large".into());
    }
    let tree = resvg::usvg::Tree::from_str(&svg(scene), &Default::default(), &Default::default()).map_err(|e| e.to_string())?;
    let mut pm = resvg::tiny_skia::Pixmap::new(w, h).ok_or("the image would be too large")?;
    let (kx, ky) = (w as f32 / tree.size().width(), h as f32 / tree.size().height());
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(kx, ky), &mut pm.as_mut());
    Ok(pm.data().to_vec())
}

// --- bands around other images -------------------------------------------------------------------

/// The title band and the signature of an image that is not a figure (a screenshot, a graph),
/// each a scene as wide as the image.
pub struct Bands {
    pub top: Option<Scene>,
    pub bottom: Option<Scene>,
    /// The colour of the page.
    page: Rgba,
}

impl Bands {
    /// Bands `w` units wide in the style of `look`, drawn at `k` (1: as on a 1600-pixel-wide
    /// figure); `source` goes at the right of the title band.
    pub fn new(look: &Look, w: f32, k: f32, source: &str, top: bool, bottom: bool) -> Bands {
        let w = w.round().max(1.0);
        let scene = |h: f32, draw: &dyn Fn(&mut Painter)| -> Scene {
            let mut p = Painter::new(look, k);
            p.rect(Bx::new(0.0, 0.0, w, h), Some(look.page), None, 0.0);
            draw(&mut p);
            Scene::plain(w, h, k, p.out)
        };
        let fh = (FOOTER_H * k).round();
        Bands {
            page: look.page,
            top: top.then(|| {
                scene((HEADER_H * k).round(), &|p| {
                    header(p, source, w, 28.0 * k);
                })
            }),
            bottom: bottom.then(|| {
                scene(fh, &|p| {
                    footer(p, w, fh, 28.0 * k);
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

    /// A page of `prims`, `w` x `h`, between the bands.
    pub fn around(&self, prims: Vec<Prim>, w: f32, h: f32) -> Scene {
        let (top, bottom) = self.heights();
        let of = |band: &Option<Scene>| band.as_ref().map_or(Vec::new(), |b| b.prims.clone());
        // the whole page first, under the bands and what is between them: a pixel that two parts
        // share would show through
        let whole = Prim::Rect { r: Bx::new(0.0, 0.0, w, top + h + bottom), fill: Some(self.page), stroke: None, radius: 0.0 };
        let mut all: Vec<Prim> = (self.top.is_some() || self.bottom.is_some()).then_some(whole).into_iter().collect();
        all.extend(of(&self.top));
        all.extend(prims.into_iter().map(|p| p.down(top)));
        all.extend(of(&self.bottom).into_iter().map(|p| p.down(top + h)));
        Scene::plain(w, top + h + bottom, 1.0, all)
    }

    /// Pixels (RGBA, `w` x `h`, rendered at `scale` x the bands' units) between the bands.
    pub fn around_pixels(&self, rgba: &[u8], w: u32, h: u32, scale: f32) -> Result<(Vec<u8>, u32, u32), String> {
        if self.is_empty() || w == 0 {
            return Ok((rgba.to_vec(), w, h));
        }
        let band = |s: &Option<Scene>| s.as_ref().map(|s| png(s, scale)).transpose();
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
    ron::from_str(text).map(settled).map_err(|e| e.to_string())
}

/// A figure as it was read from a file, made fit to be drawn.
fn settled(mut fig: Figure) -> Figure {
    // a file written by hand or damaged may hold a page or limits that cannot be drawn
    (fig.width, fig.height) = (fig.width.clamp(400, 8000), fig.height.clamp(300, 8000));
    let before = fig.made.from == Origin::Unknown;
    if before {
        fig.guess_origin();
    }
    fig.calculate();
    let v = fig.view;
    if ![(v.x0, v.x1), (v.y0, v.y1), (v.r0, v.r1)].iter().all(|(a, b)| a.is_finite() && b.is_finite() && b > a) {
        fig.fit();
    }
    // (a round circle stays round now)
    if before && fig.made.from == Origin::Xy {
        fig.equal = fig.is_even();
    }
    fig
}

/// A figure as the text of a `.husbbfig` file.
pub fn write(fig: &Figure) -> Result<String, String> {
    as_ron(&slim(fig))
}

fn as_ron(what: &impl Serialize) -> Result<String, String> {
    ron::ser::to_string_pretty(what, ron::ser::PrettyConfig::new().compact_arrays(true)).map_err(|e| e.to_string())
}

/// The figure as it goes into a file: without what can be worked out again.
fn slim(fig: &Figure) -> Figure {
    let mut fig = fig.clone();
    // a formula says it all
    for t in fig.traces.iter_mut().filter(|t| t.calc.as_ref().is_some_and(|c| c.error.is_none())) {
        t.data = Arc::default();
    }
    fig
}

/// A column across that runs to and fro - a characteristic measured up and down, one channel
/// against another - rather than lists points in some order: from one to the next it goes a small
/// part of its range, where a shuffled list goes a third of it.
fn to_and_fro(x: &[f64]) -> bool {
    let steps = || x.windows(2).map(|w| w[1] - w[0]);
    let (lo, hi) = x.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
    x.len() >= 16 && steps().any(|d| d > 0.0) && steps().any(|d| d < 0.0) && steps().map(f64::abs).sum::<f64>() < 0.1 * (hi - lo) * (x.len() - 1) as f64
}

/// A figure of the columns of a table (a CSV file): the first column across, the others as
/// traces, on plain axes; a first column that runs to and fro makes paths of them.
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
        "freq" => "Frequency".to_string(),
        _ => label_case(&x_label),
    };
    // ms, µs, mV...: in the base unit, so the labels get their prefixes as anywhere else
    let (kx, x_unit) = base_unit(&x_unit);
    let mut order: Vec<usize> = (0..xs.len()).filter(|&i| xs[i].is_finite()).collect();
    let path = !matches!(x_unit.as_str(), "s" | "Hz") && to_and_fro(&order.iter().map(|&i| xs[i]).collect::<Vec<_>>());
    if !path {
        order.sort_by(|&a, &b| xs[a].total_cmp(&xs[b]));
    }
    let x: Vec<f64> = order.iter().map(|&i| xs[i] * kx).collect();
    let mut fig = Figure { title: title.to_string(), style: Style::Plot, x_label, x_unit: x_unit.clone(), x_per_div: 0.0, ..Figure::default() };
    let mut units = Vec::new();
    let mut others = 0u8;
    // a table of several sets of points, each row a point of one of them
    let has = |col: &Vec<f64>, i: usize| col.get(i).is_some_and(|v| v.is_finite());
    let merged = rest.len() > 1 && order.iter().all(|&i| rest.iter().filter(|c| has(c, i)).count() <= 1);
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
        let label = if matches!(role, Role::Other(_)) { label_case(&label) } else { label.to_ascii_uppercase() };
        // An empty cell is a gap in the line; but points measured at a few of the times beside a
        // calculated curve, with the cells between them empty, are a trace of those points.
        let points = merged || order.windows(2).all(|w| !(has(col, w[0]) && has(col, w[1])));
        let data = if points {
            let own = || order.iter().filter(|&&i| has(col, i));
            Samples { x: own().map(|&i| xs[i] * kx).collect(), y: own().map(|&i| col[i] * ky).collect() }
        } else {
            Samples { x: x.clone(), y: order.iter().map(|&i| col.get(i).map_or(f64::NAN, |v| v * ky)).collect() }
        };
        units.push(unit.clone());
        fig.traces.push(Trace { name: label, unit, role, path, data: Arc::new(data), ..Trace::default() });
    }
    // few points beside a curve of many are measured ones: marks, not a line
    let most = fig.traces.iter().map(|t| t.data.x.len()).max().unwrap_or(0);
    for t in fig.traces.iter_mut().filter(|t| (1..=most / 4).contains(&t.data.x.len())) {
        (t.line, t.marker, t.hollow) = (LineStyle::Off, Marker::Circle, true);
    }
    let unit = units.first().cloned().unwrap_or_default();
    let same = units.iter().all(|u| *u == unit);
    // several quantities (a Bode plot, a measurement log): the first one's unit on the left axis,
    // the second's on the right, the others a click away in the list of traces
    let second = units.iter().find(|u| **u != unit).cloned();
    for t in &mut fig.traces {
        t.right = Some(&t.unit) == second.as_ref();
        t.visible = t.unit == unit || t.right;
    }
    // "Frequency CH1" and "Frequency CH2" are frequencies
    let first_word = |n: &str| n.split_whitespace().next().unwrap_or("").to_string();
    let axis_name = |right: bool, unit: &str| -> String {
        let shown: Vec<&str> = fig.traces.iter().filter(|t| t.visible && t.right == right).map(|t| t.name.as_str()).collect();
        match shown.as_slice() {
            [one] if path => one.to_string(),
            _ if unit == "V" => "Voltage".into(),
            _ if unit == "\u{b0}" => "Phase".into(),
            [one] => one.to_string(),
            [a, rest @ ..] if !same && rest.iter().all(|n| first_word(n) == first_word(a)) && !first_word(a).is_empty() => first_word(a),
            _ => match unit {
                "A" => "Current",
                "W" => "Power",
                "Hz" => "Frequency",
                "s" => "Time",
                "\u{3a9}" => "Impedance",
                u if u.starts_with("dB") => "Level",
                _ => "Value",
            }
            .into(),
        }
    };
    fig.y_label = axis_name(false, &unit);
    if let Some(u) = &second {
        fig.right_label = axis_name(true, u);
        fig.right_unit = u.clone();
    }
    fig.y_unit = unit;
    // the channels of a scope read best as on the scope: one band per trace
    if fig.is_record() {
        fig.style = Style::Scope;
    }
    // any other shows as well there once the style is switched
    if x_unit == "s" {
        let span = x.last().copied().unwrap_or(0.0) - x.first().copied().unwrap_or(0.0);
        fig.x_per_div = if span > 0.0 { ceil_125(span / 12.0) } else { 0.0 };
    }
    stack(&mut fig);
    // a frequency over two decades or more (a Bode plot, a spectrum) reads best on a log axis
    if fig.style == Style::Plot
        && fig.x_unit == "Hz"
        && let (Some(a), Some(b)) = (x.iter().copied().find(|v| *v > 0.0), x.last().copied())
        && b >= a * 100.0
    {
        fig.x_log = true;
    }
    fig.fit();
    fig.equal = fig.suits_equal_scales();
    Some(fig)
}

/// What a legend calls the traces of a file by: the time of day of one that HUSBB has named
/// (`HUSBB_DSO2D15_20261223_172509`), the start of any other long name.
pub fn file_tag(stem: &str) -> String {
    const LONGEST: usize = 18;
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts = stem.rsplitn(3, '_');
    if let (Some(time), Some(date), Some(_)) = (parts.next(), parts.next(), parts.next())
        && digits(time, 6)
        && digits(date, 8)
    {
        return format!("{}:{}:{}", &time[..2], &time[2..4], &time[4..]);
    }
    match stem.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}\u{2026}", stem[..end].trim_end_matches([' ', '_', '-'])),
        None => stem.to_string(),
    }
}

/// Adds the traces of `other` (a simulation, another record) to `fig`, to compare them: measured
/// against simulated, before against after. Each gets a colour of its own and, on a clash, its
/// name followed by `tag`; on the scope style it takes the scale and position of the trace it is
/// most like, on the plot style the axis of its unit (a second unit gets the right axis). The
/// view stays. The horizontal axes must be in the same unit. Returns how many were added.
pub fn add_traces(fig: &mut Figure, other: Figure, tag: &str, dashed: bool) -> Result<usize, String> {
    if !other.x_unit.is_empty() && !fig.x_unit.is_empty() && other.x_unit != fig.x_unit {
        return Err(format!("its horizontal axis is in {}, the figure's in {}", other.x_unit, fig.x_unit));
    }
    let extent = |t: &Trace| -> Option<(f64, f64)> {
        let (lo, hi) = t.data.y.iter().filter(|v| v.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
        lo.is_finite().then_some((lo, hi))
    };
    let mut added = 0;
    let before = fig.traces.len();
    let follows = fig.follows();
    // what is calculated from the other figure's traces stays as it is: here the names are others'
    let theirs: Vec<String> = other.formula_traces().into_iter().map(|(n, _)| n).collect();
    let along = axis_names(&fig.x_unit);
    let names: Vec<&str> = along.iter().copied().chain(theirs.iter().map(String::as_str)).collect();
    for mut t in other.traces {
        let own = |c: &Calc| crate::expr::Formula::parse(&c.formula, &names).is_ok_and(|f| (along.len()..names.len()).any(|k| f.uses(k)));
        if t.calc.as_deref().is_some_and(own) {
            t.calc = None;
        }
        if let Some(of) = t.calc.as_mut().and_then(|c| c.of.as_mut()) {
            *of += before;
        }
        t.role = Role::Other(fig.next_other());
        t.color = None;
        t.given = None;
        if dashed && matches!(t.line, LineStyle::Auto | LineStyle::Solid) {
            t.line = LineStyle::Dashed;
        }
        // a name of its own
        if fig.traces.iter().any(|o| o.name == t.name) {
            let base = if tag.is_empty() { t.name.clone() } else { format!("{} ({tag})", t.name) };
            t.name = fig.free_name(base);
        }
        match fig.style {
            Style::Scope => {
                // the scale of the trace it is most like, so it lies over it
                let mine = extent(&t).unwrap_or((-1.0, 1.0));
                let like = fig
                    .traces
                    .iter()
                    .filter(|o| o.visible && o.unit == t.unit)
                    .filter_map(|o| extent(o).map(|e| (o, (e.0 - mine.0).abs() + (e.1 - mine.1).abs())))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(o, _)| (o.per_div, o.offset));
                (t.per_div, t.offset) = like.unwrap_or_else(|| {
                    let per_div = ceil_125(((mine.1 - mine.0).abs()).max(1e-12) / 6.4);
                    (per_div, (-(mine.0 + mine.1) / 2.0 / per_div * 5.0).round() / 5.0)
                });
                t.visible = true;
                t.right = false;
            }
            Style::Plot => {
                let right_unit = fig.has_right().then(|| fig.right_unit.clone());
                t.right = false;
                if t.unit == fig.y_unit {
                    t.visible = true;
                } else if right_unit.as_deref() == Some(t.unit.as_str()) || (right_unit.is_none() && t.visible) {
                    if right_unit.is_none() {
                        (fig.right_label, fig.right_unit) = (if t.unit == "\u{b0}" { "Phase".into() } else { t.name.clone() }, t.unit.clone());
                    }
                    t.right = true;
                    t.visible = true;
                } else {
                    // a third unit waits in the list of traces
                    t.visible = false;
                }
            }
        }
        fig.traces.push(t);
        added += 1;
    }
    // where they overlap the others in time, by shape rather than by swing
    let n = fig.traces.len();
    match_scales(fig, n - added..n);
    // limits that were set stay as long as what is new shows within them (decibels run down out of
    // any)
    let shows = |t: &Trace| {
        let (lo, hi) = if fig.on_right(t) { (fig.view.r0, fig.view.r1) } else { (fig.view.y0, fig.view.y1) };
        let some = 0.02 * (hi - lo);
        extent(t).is_none_or(|(a, b)| b <= hi + some && (a >= lo - some || !t.has_zero()))
    };
    let set = !follows.y && !follows.y_of_all && fig.traces[before..].iter().filter(|t| t.visible).all(shows);
    if fig.style == Style::Plot && added > 0 && !set {
        fig.fit_y();
    }
    Ok(added)
}

/// How unlike trace `t`, moved to `shift`, is to `r` where they overlap: their mean squared
/// difference over `r`'s variance, plus a penalty for covering less of `r` than `t` could
/// (infinite below half of that).
fn unlike(r: &Trace, t: &Trace, shift: f64) -> f64 {
    let (Some(&r0), Some(&r1), Some(&t0), Some(&t1)) = (r.data.x.first(), r.data.x.last(), t.data.x.first(), t.data.x.last()) else { return f64::INFINITY };
    let (h0, h1) = (t0 - t.shift, t1 - t.shift);
    let (sr, st) = (r1 - r0, h1 - h0);
    if !(sr > 0.0 && st > 0.0) {
        return f64::INFINITY;
    }
    let full = (st / sr).min(1.0);
    let (a, b) = (r0.max(h0 + shift), r1.min(h1 + shift));
    let f = (b - a) / sr;
    if f.is_nan() || f < 0.5 * full {
        return f64::INFINITY;
    }
    const K: usize = 160;
    let (mut se, mut n) = (0.0, 0usize);
    let (mut sum, mut sq) = (0.0, 0.0);
    for k in 0..K {
        let x = a + (b - a) * (k as f64 + 0.5) / K as f64;
        if let (Some(u), Some(v)) = (r.value_at(x), t.value_at(x - shift + t.shift)) {
            se += (u - v).powi(2);
            (sum, sq) = (sum + u, sq + u * u);
            n += 1;
        }
    }
    if n < K / 2 {
        return f64::INFINITY;
    }
    let var = (sq / n as f64 - (sum / n as f64).powi(2)).max(1e-30);
    se / n as f64 / var + 0.5 * (1.0 - f / full)
}

/// The traces `t` may be matched with: visible, of its unit, not one of `skip`; measured ones
/// (the channels, math) when there are any.
fn matches_for(fig: &Figure, i: usize, skip: &std::ops::Range<usize>) -> Vec<usize> {
    let Some(t) = fig.traces.get(i) else { return Vec::new() };
    let all: Vec<usize> = (0..fig.traces.len())
        .filter(|&j| j != i && !skip.contains(&j) && fig.traces[j].visible && !fig.traces[j].path && fig.traces[j].unit == t.unit && fig.traces[j].data.x.len() >= 2)
        .collect();
    let measured: Vec<usize> = all.iter().copied().filter(|&j| !matches!(fig.traces[j].role, Role::Other(_))).collect();
    if measured.is_empty() { all } else { measured }
}

/// The trace that trace `i`, where it is now, looks most like (see [`unlike`]).
pub fn most_like(fig: &Figure, i: usize, skip: std::ops::Range<usize>) -> Option<usize> {
    let t = fig.traces.get(i)?;
    matches_for(fig, i, &skip)
        .into_iter()
        .map(|j| (j, unlike(&fig.traces[j], t, t.shift)))
        .filter(|(_, c)| c.is_finite())
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(j, _)| j)
}

/// The shift that lines trace `i` up with the measured trace it looks most like (not one of
/// `skip`, the traces added with it): where the two differ least over their overlap, preferring
/// the widest overlap, so a simulation saved from 10 ms on lands on a record around its
/// trigger. Returns the shift and the trace it matches.
pub fn align_shift(fig: &Figure, i: usize, skip: std::ops::Range<usize>) -> Option<(f64, usize)> {
    let t = fig.traces.get(i).filter(|t| !t.path)?;
    let (h0, h1) = (t.data.x.first()? - t.shift, t.data.x.last()? - t.shift);
    let mut best = (f64::INFINITY, t.shift, usize::MAX);
    for j in matches_for(fig, i, &skip) {
        let r = &fig.traces[j];
        let (r0, r1) = (r.data.x[0], r.data.x[r.data.x.len() - 1]);
        let sr = r1 - r0;
        let full = ((h1 - h0) / sr).min(1.0);
        if !(sr > 0.0 && full > 0.0) {
            continue;
        }
        // every shift with enough overlap, coarse, then finer around the best
        let (lo, hi) = (r0 - h1 + 0.5 * full * sr, r1 - h0 - 0.5 * full * sr);
        let n = ((hi - lo) / (sr / 250.0)).ceil().clamp(1.0, 20_000.0) as usize;
        let mut here = (f64::INFINITY, t.shift);
        for k in 0..=n {
            let d = lo + (hi - lo) * k as f64 / n as f64;
            let c = unlike(r, t, d);
            if c < here.0 {
                here = (c, d);
            }
        }
        let mut span = (hi - lo) / n as f64;
        for _ in 0..3 {
            let base = here.1;
            for k in -10..=10 {
                let d = base + span * k as f64 / 10.0;
                let c = unlike(r, t, d);
                if c < here.0 {
                    here = (c, d);
                }
            }
            span /= 10.0;
        }
        if here.0 < best.0 {
            best = (here.0, here.1, j);
        }
    }
    best.0.is_finite().then_some((best.1, best.2))
}

/// Scope style: each of the traces `added` takes the scale and position of the trace it looks
/// most like where it is now, so it lies over it.
pub fn match_scales(fig: &mut Figure, added: std::ops::Range<usize>) {
    if fig.style != Style::Scope {
        return;
    }
    for i in added.clone() {
        if let Some(j) = most_like(fig, i, added.clone()) {
            let (per_div, offset) = (fig.traces[j].per_div, fig.traces[j].offset);
            (fig.traces[i].per_div, fig.traces[i].offset) = (per_div, offset);
        }
    }
}

/// A figure of a SPICE simulation's runs (see [`crate::spice::read`]): the first run as a table of
/// columns would be, and the steps of a `.step` simulation added after it, each trace named with
/// its step ("V(out) R=2k").
pub fn from_spice(runs: &[crate::spice::Run], title: &str) -> Option<Figure> {
    let (first, rest) = runs.split_first()?;
    let mut fig = from_columns(&first.names, &first.cols, title)?;
    let m = fig.traces.len();
    if !first.step.is_empty() {
        for t in &mut fig.traces {
            t.name = format!("{} {}", t.name, first.step);
        }
    }
    for run in rest {
        let Some(mut more) = from_columns(&run.names, &run.cols, "") else { continue };
        for t in &mut more.traces {
            t.name = format!("{} {}", t.name, run.step);
        }
        // each column of a step lies over the same column of the first run, on its axis
        let n = fig.traces.len();
        let _ = add_traces(&mut fig, more, &run.step, false);
        for j in n..fig.traces.len() {
            let Some(model) = fig.traces.get(j - n).filter(|_| j - n < m) else { continue };
            let (per_div, offset, visible, right) = (model.per_div, model.offset, model.visible, model.right);
            let t = &mut fig.traces[j];
            (t.per_div, t.offset, t.visible, t.right) = (per_div, offset, visible, right);
        }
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

/// A unit with an SI prefix as its factor and base unit: "ms" -> (1e-3, "s"), "kOhm" -> (1e3, "Ω").
fn base_unit(unit: &str) -> (f64, String) {
    const BASES: [&str; 13] = ["s", "V", "A", "W", "Hz", "\u{3a9}", "V\u{b2}", "F", "H", "J", "C", "T", "VA"];
    let plain = |u: &str| match u {
        "ohm" | "Ohm" | "ohms" | "Ohms" | "\u{2126}" => "\u{3a9}".to_string(),
        "V2" | "V^2" => "V\u{b2}".to_string(),
        "deg" | "Deg" | "DEG" | "degree" | "degrees" | "Degrees" => "\u{b0}".to_string(),
        "degC" | "deg C" => "\u{b0}C".to_string(),
        u => u.to_string(),
    };
    let whole = plain(unit);
    if BASES.contains(&whole.as_str()) {
        return (1.0, whole);
    }
    let mut c = unit.chars();
    let k: f64 = match c.next() {
        Some('p') => 1e-12,
        Some('n') => 1e-9,
        Some('u' | '\u{b5}' | '\u{3bc}') => 1e-6,
        Some('m') => 1e-3,
        Some('k') => 1e3,
        Some('M') => 1e6,
        Some('G') => 1e9,
        _ => return (1.0, whole),
    };
    let base = plain(c.as_str());
    match BASES.contains(&base.as_str()) {
        // the prefix of a squared unit is squared with it
        true if base.ends_with('\u{b2}') => (k * k, base),
        true => (k, base),
        false => (1.0, whole),
    }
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
    // HUSBB's own CSV: time_s, ch1_V, frequency_hz, phase_deg
    if let Some((base, unit)) = name.rsplit_once('_')
        && !base.is_empty()
    {
        let unit = match unit {
            "s" | "ms" | "us" | "ns" | "V" | "mV" | "A" | "mA" | "Hz" | "kHz" | "MHz" | "dB" | "dBV" | "W" | "%" | "V2" => Some(unit),
            _ => match unit.to_ascii_lowercase().as_str() {
                "hz" => Some("Hz"),
                "khz" => Some("kHz"),
                "mhz" => Some("MHz"),
                "db" => Some("dB"),
                "dbv" => Some("dBV"),
                "deg" => Some("\u{b0}"),
                "v" | "vrms" => Some("V"),
                "mv" => Some("mV"),
                _ => None,
            },
        };
        if let Some(unit) = unit {
            return (base.to_string(), unit.to_string());
        }
    }
    (name.to_string(), String::new())
}

/// A name from a CSV header as a label: "gain" -> "Gain", "input_level" -> "Input level";
/// names with capitals are kept as they are.
fn label_case(name: &str) -> String {
    // a symbol keeps its case: t, x, v_out, i_c1, u1
    let symbol = |s: &str| s.chars().next().is_some_and(char::is_alphabetic) && s.chars().skip(1).all(|c| c.is_ascii_digit());
    if name.chars().any(char::is_uppercase) || name.matches('_').count() < 2 && name.split('_').next().is_some_and(symbol) {
        return name.to_string();
    }
    let spaced = name.replace('_', " ");
    let mut c = spaced.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts of a drawing, the gaps before their units as plain spaces.
    fn texts(s: &Scene) -> Vec<String> {
        s.prims.iter().filter_map(|p| if let Prim::Text(t) = p { Some(spaced(&t.text)) } else { None }).collect()
    }

    fn spaced(text: &str) -> String {
        text.replace(fonts::NARROW, " ")
    }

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
    fn files_have_short_names_in_the_legend() {
        assert_eq!(file_tag("HUSBB_DSO2D15_20261223_172509"), "17:25:09");
        assert_eq!(file_tag("rc filter"), "rc filter");
        assert_eq!(file_tag("Ölçüm_filtre_çıkışı_deneme_3"), "Ölçüm_filtre_çıkış\u{2026}");
        assert_eq!(file_tag("a_2026_172509"), "a_2026_172509");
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
        let pts = decimate(t, fig.view.x0, fig.view.x1, 100, false);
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
        // in the symbols of a textbook
        let lines: Vec<String> = fig.readout_lines(&Look::light()).iter().map(|l| spaced(l)).collect();
        assert!(lines[0].starts_with("t_A = 0 s   CH1 ") && lines[1].starts_with("t_B = 500.0 µs   CH1 "), "{lines:?}");
        assert_eq!(lines[2..], ["Δt = 500.0 µs", "1/Δt = 2.000 kHz", "V_A = 2.000 V (CH1)", "V_B = 0 V (CH1)", "ΔV = \u{2212}2.000 V"]);
        // the scope's own screen writes them its own way
        let lines = fig.readout_lines(&Look { hantek: true, ..Look::light() });
        assert!(lines[0].starts_with("AX = 0s   CH1") && lines[1].starts_with("BX = 500.0µs   CH1"), "{lines:?}");
        assert_eq!(lines[2..], ["BX-AX = 500.0µs", "1/|dX| = 2.000kHz", "AY = 2.000V", "BY = 0V", "BY-AY = -2.000V"]);
    }

    #[test]
    fn the_readout_names_what_it_reads() {
        let lines = |fig: &Figure| fig.readout_lines(&Look::light()).iter().map(|l| spaced(l).split("   ").map(String::from).collect::<Vec<_>>()).collect::<Vec<_>>();
        let x = |at: f64| Cursor { axis: CursorAxis::X, at, ..Cursor::default() };
        let level = |at: f64, trace: usize| Cursor { axis: CursorAxis::Y, at, trace, ..Cursor::default() };
        // two pairs tell which is which
        let mut fig = sine_figure();
        fig.cursors = [0.0, 1e-4, 2e-4, 5e-4].map(x).to_vec();
        let said: Vec<String> = lines(&fig).into_iter().map(|l| l[0].clone()).collect();
        assert_eq!(said[4..], ["Δt_AB = 100.0 µs", "1/Δt_AB = 10.00 kHz", "Δt_CD = 300.0 µs", "1/Δt_CD = 3.333 kHz"]);
        // over frequency, a ratio of levels
        let mut bode = Figure { style: Style::Plot, x_unit: "Hz".into(), y_unit: "dB".into(), ..sine_figure() };
        bode.traces.truncate(1);
        bode.traces[0].unit = "dB".into();
        bode.cursors = vec![x(1e-4), x(6e-4), level(-1.0, 0), level(1.0, 0)];
        let said: Vec<String> = lines(&bode).into_iter().map(|l| l[0].clone()).collect();
        assert_eq!(said, ["f_A = 100.0 µHz", "f_B = 600.0 µHz", "Δf = 500.0 µHz", "y_A = \u{2212}1.00 dB", "y_B = 1.00 dB", "Δy = 2.00 dB"]);
        // and on a log axis how many times as high
        bode.set_log(true, false, false);
        bode.cursors.truncate(2);
        assert_eq!(lines(&bode)[3], ["f_B/f_A = 6.000"]);
        // on a scope's screen each channel has its own scale: whose level it is, and no
        // difference between volts and amperes
        let mut fig = sine_figure();
        let (scale, other) = ((2.0, -1.0), Trace { name: "I_L".into(), unit: "A".into(), ..fig.traces[0].clone() });
        fig.traces.truncate(1);
        fig.traces.push(Trace { per_div: scale.0, offset: scale.1, ..other });
        fig.cursors = vec![level(1.0, 0), level(1.0, 1)];
        assert_eq!(lines(&fig), [["V_A = 0 V (CH1)"], ["I_B = 4.000 A (I_L)"]]);
        // one channel against another: V on both axes
        let mut fig = Figure { style: Style::Plot, x_unit: "V".into(), y_unit: "V".into(), ..sine_figure() };
        fig.traces.truncate(1);
        fig.cursors = vec![x(0.0), x(5e-4), level(1.0, 0)];
        let said: Vec<String> = lines(&fig).into_iter().map(|l| l[0].clone()).collect();
        assert_eq!(said, ["x_A = 0 V", "x_B = 500.0 µV", "Δx = 500.0 µV", "y_A = 1.000 V"]);
    }

    #[test]
    fn renders_to_svg_and_png() {
        let mut fig = sine_figure();
        fig.source = "DSO2D15 test".into();
        fig.cursors.push(Cursor { axis: CursorAxis::X, at: 0.1e-3, ..Cursor::default() });
        fig.dots.push(Dot { trace: 0, x: 0.25e-3, label: true, ..Dot::default() });
        fig.notes.push(Note { kind: NoteKind::Arrow, a: [-0.5e-3, 3.0], b: [0.25e-3, 3.0], text: "peak".into(), ..Note::default() });
        fig.notes.push(Note { kind: NoteKind::Band, a: [0.6e-3, 0.0], b: [0.8e-3, 0.0], text: "fall".into(), ..Note::default() });
        fig.table.push(Row {
            name: "Frequency".into(),
            value: "1.000kHz".into(),
            stats: vec!["1kHz".into(), "999Hz".into(), "1.001kHz".into()],
            role: Some(Role::Ch1),
            ..Row::default()
        });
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
            let (px, w, h) = png(&scene, 0.5).unwrap();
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
    fn a_table_has_rows_of_ones_own() {
        let mut fig = sine_figure();
        let row = |name: &str, value: &str| Row { name: name.into(), value: value.into(), ..Row::default() };
        fig.table = vec![Row { role: Some(Role::Ch1), ..row("Frequency", "1.000kHz") }, Row { hidden: true, ..row("RMS", "1.0V") }];
        let words = |fig: &Figure, look: &Look| -> Vec<String> {
            render(fig, look).prims.iter().filter_map(|p| if let Prim::Text(t) = p { Some(t.text.replace(fonts::NARROW, "_")) } else { None }).collect()
        };
        let light = Look::light();
        let has = |fig: &Figure, look: &Look, text: &str| words(fig, look).iter().any(|w| w == text);
        assert!(has(&fig, &light, "Measurement") && has(&fig, &light, "1.000_kHz") && !has(&fig, &light, "RMS"));
        // one typed in, and one still empty, which is not there yet
        fig.table.extend([Row { source: RowSource::Own, ..row("R", "1.6 k\u{3a9}") }, Row { source: RowSource::Own, ..Row::default() }]);
        assert!(has(&fig, &light, "Quantity") && has(&fig, &light, "R") && has(&fig, &light, "1.6_k\u{3a9}"));
        let height = |fig: &Figure| render(fig, &light).hits.iter().find(|h| h.item == Item::Table).map(|h| h.bx.h()).unwrap();
        let full = height(&fig);
        fig.table.pop();
        assert_eq!(height(&fig), full);
        // the marks have the colours of the traces, whichever those are
        fig.traces[0].color = Some(Rgba(1, 2, 3, 255));
        assert_eq!([fig.row_colour(&fig.table[0], &light), fig.row_colour(&fig.table[2], &light)], [Rgba(1, 2, 3, 255), light.muted]);
        // values with narrow gaps, as the scope has them in its own look
        let scope = Look { hantek: true, ..light.clone() };
        for (text, set, on_the_scope) in [
            ("1.000kHz", "1.000_kHz", "1.000kHz"),
            ("1.6 k\u{3a9}", "1.6_k\u{3a9}", "1.6k\u{3a9}"),
            ("(119.6 \u{b1} 0.2) \u{b5}s", "(119.6_\u{b1}_0.2)_\u{b5}s", "(119.6_\u{b1}_0.2)\u{b5}s"),
            ("as expected", "as expected", "as expected"),
            ("-3.01 dB", "\u{2212}3.01_dB", "-3.01dB"),
        ] {
            let got = [&light, &scope].map(|l| l.value(text.into()).replace(fonts::NARROW, "_"));
            assert_eq!(got, [set, on_the_scope]);
        }
    }

    #[test]
    fn a_serif_figure_keeps_the_mark_in_the_app_face() {
        let mut fig = sine_figure();
        fig.title = "Step response".into();
        fig.face = Face::Serif;
        let scene = render(&fig, &Look::light());
        let font_of = |text: &str| {
            scene.prims.iter().find_map(|p| match p {
                Prim::Text(t) if t.text == text => Some(t.font),
                _ => None,
            })
        };
        assert_eq!(font_of("Step response"), Some(Font::SerifBold));
        assert_eq!(font_of(BRAND), Some(Font::Bold));
        assert_eq!(font_of(LINK).map(|f| f.family()), Some("Geist"));
        // tick labels too, and the SVG asks for Times New Roman where the font is missing
        assert!(scene.prims.iter().any(|p| matches!(p, Prim::Text(t) if t.font == Font::Serif && t.text.ends_with('V'))));
        let s = svg_printed(&scene, 16.0, Letters::Text);
        assert!(s.contains("'Liberation Serif', 'Times New Roman'") && s.contains("Geist, 'Segoe UI'"));
        // the face is measured in after rendering, too
        assert_eq!(Font::Bold.in_face(), Font::Bold);
        assert!(png(&scene, 0.25).is_ok());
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
        // two quantities: the gain on the left axis, the phase on the right
        assert_eq!((fig.y_label.as_str(), fig.y_unit.as_str()), ("Gain", "dB"));
        assert_eq!((fig.right_label.as_str(), fig.right_unit.as_str()), ("Phase", "\u{b0}"));
        assert!(fig.traces[0].visible && fig.traces[1].visible);
        assert!(!fig.traces[0].right && fig.traces[1].right && fig.has_right());
        // each axis fits its own trace
        assert!(fig.view.y0 < -3.0 && fig.view.y1 > 0.0 && fig.view.y1 < 1.0, "{:?}", fig.view);
        assert!(fig.view.r0 < -45.0 && fig.view.r1 > -0.6 && fig.view.r1 < 10.0, "{:?}", fig.view);
        assert_eq!(split_unit("Time [s]"), ("Time".to_string(), "s".to_string()));
        // two decades of frequency: a log axis from the lowest to the highest
        assert!(fig.x_log && fig.log_x());
        assert_eq!((fig.view.x0, fig.view.x1), (10.0, 1000.0));
    }

    #[test]
    fn a_bode_csv_opens_on_a_log_axis() {
        let names: Vec<String> = ["frequency_hz", "gain_db", "phase_deg", "input_vrms"].iter().map(|s| s.to_string()).collect();
        let f: Vec<f64> = (0..31).map(|i| 10f64.powf(1.0 + i as f64 / 10.0)).collect();
        let gain: Vec<f64> = f.iter().map(|&f| -10.0 * (1.0 + (f / 1000.0).powi(2)).log10()).collect();
        let phase: Vec<f64> = f.iter().map(|&f| -(f / 1000.0).atan().to_degrees()).collect();
        let vin = vec![1.0; f.len()];
        let fig = from_columns(&names, &[f, gain, phase, vin], "RC").unwrap();
        assert_eq!((fig.x_label.as_str(), fig.x_unit.as_str()), ("Frequency", "Hz"));
        assert_eq!((fig.y_label.as_str(), fig.y_unit.as_str()), ("Gain", "dB"));
        assert_eq!(fig.traces[1].unit, "\u{b0}");
        assert!(fig.log_x() && !fig.log_y());
        // the input level (a third unit) is hidden
        assert!(fig.traces[1].right && !fig.traces[2].visible);
        // a level cursor on the phase reads degrees on the right axis
        let mut fig = fig;
        let mid = (fig.view.y0 + fig.view.y1) / 2.0;
        fig.cursors.push(Cursor { axis: CursorAxis::Y, at: mid, trace: 1, ..Cursor::default() });
        let (v, unit) = fig.cursor_value(&fig.cursors[0]);
        assert_eq!(unit, "\u{b0}");
        assert!((v - (fig.view.r0 + fig.view.r1) / 2.0).abs() < 1e-9);
        // a dot on the phase sits where the phase is drawn
        fig.dots.push(Dot { trace: 1, x: 1000.0, ..Dot::default() });
        let (_, y, v) = fig.dot_point(&fig.dots[0]).unwrap();
        assert!((v + 45.0).abs() < 1.0);
        assert!((fig.right_at(y) - v).abs() < 1e-6);
        let out = svg(&render(&fig, &Look::light()));
        assert!(!out.contains("NaN") && !out.contains("inf"));
        // the decades stand out from the lines between them
        let s = render(&fig, &Look::light());
        let line_at = |x: f64| {
            let at = s.frame.px(x);
            let line = s.prims.iter().find_map(|p| match p {
                Prim::Line { pts, pen } if pts.len() == 2 && pts.iter().all(|q| (q[0] - at).abs() < 0.5) => Some(*pen),
                _ => None,
            });
            line.unwrap_or_else(|| panic!("no line at {x}"))
        };
        let (decade, between) = (line_at(100.0), line_at(200.0));
        assert!(decade.color.3 > 2 * between.color.3 && decade.width > between.width, "{decade:?} {between:?}");
        // decade labels under a title with the unit
        for l in ["Frequency (Hz)", "10", "100", "1k", "10k"] {
            assert!(out.contains(&format!("aria-label=\"{l}\"")), "{l}");
        }
        // or each with its unit, and then none in the title
        fig.units = Units::Labels;
        let found = texts(&render(&fig, &Look::light()));
        for l in ["Frequency", "10 Hz", "100 Hz", "1 kHz", "10 kHz"] {
            assert!(found.iter().any(|t| t == l), "{l}: {found:?}");
        }
    }

    #[test]
    fn ticks_share_the_prefix_in_the_title() {
        let ticks = |range: (f64, f64), unit: &str, log: bool, bare: bool| {
            let t = axis_ticks(&Axis { unit: unit.into(), log, min: range.0, max: range.1, ..Axis::default() }, 5.0, bare);
            (t.major.iter().map(|m| m.1.clone()).collect::<Vec<_>>().join(" "), t.unit)
        };
        let is = |got: (String, String), labels: &str, unit: &str| assert_eq!(got, (labels.to_string(), unit.to_string()));
        is(ticks((-500e-6, 500e-6), "s", false, true), "-400 -200 0 200 400", "µs");
        is(ticks((0.0, 20e3), "Hz", false, true), "0 5 10 15 20", "kHz");
        is(ticks((0.0, 0.01), "V", false, true), "0 2 4 6 8 10", "mV");
        // on a log axis one prefix where the numbers stay short under it, else each its own
        is(ticks((1e3, 1e5), "Hz", true, true), "1 10 100", "kHz");
        is(ticks((10.0, 1e5), "Hz", true, true), "10 100 1k 10k 100k", "Hz");
        is(ticks((1e-9, 1e-6), "V/\u{221a}Hz", true, true), "1 10 100 1000", "nV/\u{221a}Hz");
        is(ticks((1e-3, 10.0), "V", true, true), "0.001 0.01 0.1 1 10", "V");
        is(ticks((1e-8, 10.0), "A", true, true), "10n 100n 1\u{b5} 10\u{b5} 100\u{b5} 1m 10m 100m 1 10", "A");
        // seconds stay seconds
        is(ticks((0.0, 8000.0), "s", false, true), "0 2000 4000 6000 8000", "s");
        // with the unit on every label the title has none
        is(ticks((-500e-6, 500e-6), "s", false, false), "-400µs -200µs 0 200µs 400µs", "");
        is(ticks((10.0, 1e5), "Hz", true, false), "10Hz 100Hz 1kHz 10kHz 100kHz", "");
        // decibels, degrees and per cent stand in the title either way
        for bare in [true, false] {
            is(ticks((-60.0, 0.0), "dB", false, bare), "-60 -50 -40 -30 -20 -10 0", "dB");
            is(ticks((-90.0, 0.0), "\u{b0}", false, bare), "-90 -75 -60 -45 -30 -15 0", "\u{b0}");
            // and on a log axis they are written out
            is(ticks((0.01, 100.0), "%", true, bare), "0.01 0.1 1 10 100", "%");
            is(ticks((1e-9, 1e-6), "", true, bare), "1e-9 1e-8 1e-7 1e-6", "");
        }
    }

    #[test]
    fn older_figures_keep_their_dashes() {
        let mut fig = sine_figure();
        fig.traces[0].line = LineStyle::DashDot;
        (fig.traces[1].marker, fig.traces[1].hollow) = (Marker::Triangle, true);
        let text = write(&fig).unwrap();
        let back = read(&text).unwrap();
        assert_eq!((back.traces[0].line, back.traces[1].line), (LineStyle::DashDot, LineStyle::Auto));
        assert_eq!((back.traces[1].marker, back.traces[1].hollow), (Marker::Triangle, true));
        // before there were styles a trace was dashed or not; solid was nobody's choice then
        for (line, old, style) in
            [("line: DashDot", "dashed: true", LineStyle::Dashed), ("line: DashDot", "dashed: false", LineStyle::Auto), ("DashDot", "Solid", LineStyle::Solid)]
        {
            assert!(text.contains(line));
            assert_eq!(read(&text.replace(line, old)).unwrap().traces[0].line, style);
        }
    }

    #[test]
    fn a_damaged_figure_file_can_be_drawn() {
        let mut fig = sine_figure();
        fig.cursors = vec![Cursor { axis: CursorAxis::Y, trace: 7, at: f64::NAN, ..Cursor::default() }, Cursor { at: 1e300, ..Cursor::default() }];
        fig.dots = vec![Dot { trace: 9, x: 0.0, ..Dot::default() }, Dot { trace: 0, x: f64::NAN, label: true, ..Dot::default() }];
        fig.notes = [NoteKind::Text, NoteKind::Measure, NoteKind::Detail]
            .into_iter()
            .flat_map(|kind| {
                let n = Note { kind, a: [f64::NAN, 1.0], b: [f64::INFINITY, -1e300], text: "x".into(), ..Note::default() };
                let window = Some(Detail { at: [f64::NAN, 3.0, -1.0, 0.0], ..Detail::default() });
                let span = Some(Span { on: [Some(0), Some(9)], line: f64::NAN, trace: 7, ..Span::default() });
                [n.clone(), Note { detail: window, span, ..n }, Note { kind, detail: Some(Detail::default()), ..Note::default() }]
            })
            .collect();
        let data = Arc::make_mut(&mut fig.traces[0].data);
        data.y.truncate(5);
        data.x[2] = f64::NAN;
        (fig.width, fig.height, fig.text) = (0, 4_000_000_000, -3.0);
        for view in [View { x0: 5.0, x1: 1.0, ..View::default() }, View { y0: f64::NAN, ..View::default() }, View { r1: f64::INFINITY, ..View::default() }] {
            for style in [Style::Scope, Style::Plot] {
                let back = read(&write(&Figure { view, style, ..fig.clone() }).unwrap()).unwrap();
                let v = back.view;
                assert!(v.x1 > v.x0 && v.y1 > v.y0 && v.r1 > v.r0, "{v:?}");
                assert_eq!((back.width, back.height), (400, 8000));
                for look in [Look::light(), Look::black()] {
                    assert!(svg(&render(&back, &look)).contains("</svg>"));
                }
            }
        }
        assert!(read("(title: \"x\"").is_err());
    }

    /// A shape and where it stands.
    type MarkSet = (Marker, Vec<[f32; 2]>);

    /// The marks of a scene with their shapes, and how many lines are drawn in `c`.
    fn marks_and_lines(s: &Scene, c: Rgba) -> (Vec<MarkSet>, usize) {
        let marks = s.prims.iter().filter_map(|p| if let Prim::Marks { at, shape, .. } = p { (at.len() > 1).then(|| (*shape, at.clone())) } else { None }).collect();
        let lines = s.prims.iter().filter(|p| matches!(p, Prim::Line { pts, pen } if pen.color == c && pts.len() > 1)).count();
        (marks, lines)
    }

    #[test]
    fn marks_stand_on_the_samples() {
        let samples = |n: usize| -> Arc<Samples> {
            let x: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
            Arc::new(Samples { y: x.iter().map(|x| x * x).collect(), x })
        };
        let look = Look::light();
        let mut fig = Figure { style: Style::Plot, legend: Place::Off, ..Figure::default() };
        fig.traces.push(Trace { marker: Marker::Square, line: LineStyle::Off, data: samples(21), ..Trace::default() });
        fig.fit();
        let c = look.trace(&fig.traces[0]);
        // a few: one on every sample, also at the edges, and no line
        let s = render(&fig, &look);
        let (marks, lines) = marks_and_lines(&s, c);
        assert_eq!((marks.len(), marks[0].0, marks[0].1.len(), lines), (1, Marker::Square, 21, 0));
        for (q, (x, y)) in marks[0].1.iter().zip(fig.traces[0].data.x.iter().zip(&fig.traces[0].data.y)) {
            let at = s.frame.at([*x, *y]);
            assert!((q[0] - at[0]).abs() < 0.01 && (q[1] - at[1]).abs() < 0.01, "{q:?} {at:?}");
        }
        // too many for that: spread along the line, which is there now
        fig.traces[0].data = samples(5000);
        fig.traces[0].line = LineStyle::Solid;
        let s = render(&fig, &look);
        let (marks, lines) = marks_and_lines(&s, c);
        let at = &marks[0].1;
        assert!(lines == 1 && (8..40).contains(&at.len()), "{lines} {}", at.len());
        let gaps: Vec<f32> = at.windows(2).map(|w| w[1][0] - w[0][0]).collect();
        assert!(gaps.iter().all(|g| (g - gaps[0]).abs() < 0.1) && gaps[0] > 40.0, "{gaps:?}");
        for q in at {
            let x = s.frame.x_at(q[0]);
            assert!((s.frame.y_at(q[1]) - x * x).abs() < 0.01, "{q:?}");
        }
        // those of the next trace in between
        fig.traces.push(fig.traces[0].clone());
        let (marks, _) = marks_and_lines(&render(&fig, &look), c);
        assert!((marks[0].1[0][0] - marks[1].1[0][0]).abs() > 10.0);
        // without a shape: dots on few samples, none on many, and points alone without a line
        fig.traces.truncate(1);
        fig.traces[0].marker = Marker::Auto;
        assert!(marks_and_lines(&render(&fig, &look), c).0.is_empty());
        fig.traces[0].line = LineStyle::Off;
        let s = render(&fig, &look);
        assert!(s.prims.iter().any(|p| matches!(p, Prim::Dots { pts, color, .. } if pts.len() > 500 && *color == c)) && marks_and_lines(&s, c).1 == 0);
        (fig.traces[0].line, fig.traces[0].data) = (LineStyle::Solid, samples(12));
        assert_eq!(marks_and_lines(&render(&fig, &look), c).0[0].1.len(), 12);
        // the legend shows such a line with a dot on it, and one without marks without
        fig.legend = Place::TopLeft;
        let single = |fig: &Figure| render(fig, &look).prims.iter().filter(|p| matches!(p, Prim::Marks { at, .. } if at.len() == 1)).count();
        assert_eq!(single(&fig), 1);
        fig.traces[0].marker = Marker::None;
        assert_eq!(single(&fig), 0);
        assert!(marks_and_lines(&render(&fig, &look), c).0.is_empty());
    }

    #[test]
    fn the_files_have_the_marks_and_the_dashes() {
        let data = Arc::new(Samples { x: vec![0.0, 0.25, 0.5, 0.75, 1.0], y: vec![0.0, 0.5, 0.0, 0.5, 0.0] });
        let look = Look::light();
        let mut fig = Figure { style: Style::Plot, legend: Place::Off, grid: Grid::Off, ..Figure::default() };
        fig.traces.push(Trace { mark_size: 24.0, data, ..Trace::default() });
        fig.fit();
        let c = look.trace(&fig.traces[0]);
        for m in Marker::ALL.into_iter().filter(|m| m.is_shape()) {
            for hollow in [false, true] {
                (fig.traces[0].marker, fig.traces[0].hollow) = (m, hollow);
                let s = render(&fig, &look);
                let (px, w, _) = png(&s, 1.0).unwrap();
                let at = |q: [f32; 2]| {
                    let i = (q[1] as usize * w as usize + q[0] as usize) * 4;
                    [px[i], px[i + 1], px[i + 2]]
                };
                // open marks hide the line inside them
                let q = s.frame.at([0.25, 0.5]);
                let inside = if hollow && m.is_closed() { look.plot } else { c };
                assert_eq!(at(q), [inside.0, inside.1, inside.2], "{m:?} {hollow}");
                // and the mark goes on around its middle, whatever its shape
                let coloured = (-14..=14).filter(|d| at([q[0], q[1] + *d as f32]) == [c.0, c.1, c.2]).count();
                assert!(coloured > 0, "{m:?} {hollow}");
            }
        }
        for (style, part) in [
            (LineStyle::Dashed, "stroke-dasharray=\"8.00 5.00\""),
            (LineStyle::Dotted, "stroke-dasharray=\"0.02 4.40\""),
            (LineStyle::DashDot, "stroke-dasharray=\"9.00 4.80 0.02 4.80\""),
        ] {
            fig.traces[0].line = style;
            let s = svg(&render(&fig, &look));
            assert!(s.contains(part), "{style:?}");
        }
    }

    #[test]
    fn measured_points_beside_a_curve() {
        let names: Vec<String> = ["Time (ms)", "Calculated (V)", "Measured (V)"].map(String::from).to_vec();
        let nan = f64::NAN;
        let t: Vec<f64> = (0..9).map(f64::from).collect();
        let calc: Vec<f64> = t.iter().map(|t| t * 0.5).collect();
        // two of nine: marks beside the line
        let fig = from_columns(&names, &[t.clone(), calc.clone(), vec![nan, 0.6, nan, nan, nan, 2.4, nan, nan, nan]], "t").unwrap();
        assert_eq!((fig.traces[0].line, fig.traces[0].marker), (LineStyle::Auto, Marker::Auto));
        assert_eq!((fig.traces[1].line, fig.traces[1].marker, fig.traces[1].data.x.len()), (LineStyle::Off, Marker::Circle, 2));
        let fig = from_columns(&names, &[t.clone(), calc.clone(), vec![0.1, nan, nan, 1.4, nan, nan, 3.1, nan, nan]], "t").unwrap();
        // volts of no scope channel: on common axes
        assert_eq!(fig.style, Style::Plot);
        assert_eq!((fig.traces[0].data.x.len(), &fig.traces[1].data.x, &fig.traces[1].data.y), (9, &vec![0.0, 0.003, 0.006], &vec![0.1, 1.4, 3.1]));
        // a value missing here and there is a gap in the line
        let fig = from_columns(&names, &[t.clone(), calc.clone(), vec![0.1, 0.5, nan, 1.4, 2.0, nan, 3.1, 3.4, 4.1]], "t").unwrap();
        assert_eq!((fig.traces[1].data.y.len(), fig.traces[1].data.y[2].is_nan()), (9, true));
        // a table of sets of points, one after the other: each has its own
        let sets = [vec![0.0, 1.0, 2.0, 0.5, 1.5], vec![1.0, 2.0, 3.0, nan, nan], vec![nan, nan, nan, 5.0, 6.0]];
        let fig = from_columns(&names, &sets, "t").unwrap();
        assert_eq!((&fig.traces[0].data.y, &fig.traces[1].data.y), (&vec![1.0, 2.0, 3.0], &vec![5.0, 6.0]));
        assert_eq!(fig.traces[1].data.x, vec![0.5e-3, 1.5e-3]);
        // an empty column stays, and shows nothing
        let fig = from_columns(&names, &[t, calc, vec![nan; 9]], "t").unwrap();
        assert!(fig.traces[1].data.y.is_empty());
        assert!(!render(&fig, &Look::light()).prims.is_empty());
    }

    #[test]
    fn a_figure_writes_each_unit_once() {
        let mut fig = sine_figure();
        fig.set_style(Style::Plot);
        (fig.x_label, fig.x_unit, fig.y_label, fig.y_unit) = ("Time".into(), "s".into(), "Voltage".into(), "V".into());
        fig.fit();
        let count = |fig: &Figure, look: &Look, what: &str| texts(&render(fig, look)).iter().filter(|t| *t == what).count();
        let light = Look::light();
        // once in the title, over plain numbers with a true minus sign
        for (what, n) in [("Time (ms)", 1), ("Voltage (V)", 1), ("\u{2212}2.0", 1), ("\u{2212}2.0 V", 0), ("0.3", 1), ("0.3 ms", 0), ("300 µs", 0)] {
            assert_eq!(count(&fig, &light, what), n, "{what}: {:?}", texts(&render(&fig, &light)));
        }
        // or with every number
        fig.units = Units::Labels;
        for (what, n) in [("Time", 1), ("Voltage", 1), ("\u{2212}2.0 V", 1), ("0.4 ms", 1)] {
            assert_eq!(count(&fig, &light, what), n, "{what}: {:?}", texts(&render(&fig, &light)));
        }
        // without a title to stand in, or beside one typed with a unit, the numbers keep it
        fig.units = Units::Title;
        (fig.x_label, fig.y_label) = (String::new(), "Output [V]".into());
        for (what, n) in [("0.4 ms", 1), ("Output [V]", 1), ("\u{2212}2.0 V", 1)] {
            assert_eq!(count(&fig, &light, what), n, "{what}: {:?}", texts(&render(&fig, &light)));
        }
        // the Hantek look writes as the scope does
        fig.set_style(Style::Scope);
        let hantek = Look { hantek: true, band_style: BandStyle::Hantek, ..Look::light() };
        fig.info.push(Info { tag: "H".into(), text: "200µs/div 1.25MSa/s".into(), role: None });
        assert_eq!(count(&fig, &hantek, "200µs/div 1.25MSa/s"), 1);
        assert_eq!(count(&fig, &light, "200 µs/div 1.25 MSa/s"), 1);
    }

    #[test]
    fn a_scale_has_one_prefix() {
        let scale: Vec<(f64, f64, usize)> = [-0.5, 0.0, 0.5, 1.0].iter().map(|v| (v * 2.0, *v, 0)).chain([(4.0, 0.0, 1), (5.0, 0.2, 1), (6.0, 0.4, 1)]).collect();
        assert_eq!(scope_labels(&scale, |i| ["V", "A"][i]), ["-0.5V", "0V", "0.5V", "1.0V", "0A", "200mA", "400mA"]);
        assert_eq!(scope_labels(&[(1.0, 2.0, 0)], |_| "V"), ["2V"]);
        assert_eq!(scope_labels(&[(1.0, 0.0, 0)], |_| "V"), ["0V"]);
        // zoomed in far from the trigger the labels still differ
        assert_eq!(step_label(1.2342e-3, 2e-7, 1.235e-3, "s"), "1.2342ms");
        assert_eq!(step_label(1e-20, 2e-7, 1e-3, "s"), "0s");
    }

    /// A circle of `n` samples, from its rightmost point on.
    fn circle(n: usize) -> Figure {
        let at = |i: usize| i as f64 / (n - 1) as f64 * std::f64::consts::TAU;
        let data = Samples { x: (0..n).map(|i| 2.0 * at(i).cos()).collect(), y: (0..n).map(|i| 2.0 * at(i).sin()).collect() };
        let mut fig = Figure { style: Style::Plot, x_label: "CH1".into(), x_unit: "V".into(), y_label: "CH2".into(), ..Figure::default() };
        fig.traces.push(Trace { name: "CH2 vs CH1".into(), path: true, data: Arc::new(data), ..Trace::default() });
        fig.fit();
        fig
    }

    /// The lines of a trace in a scene: those of more than `n` points.
    fn curves(s: &Scene, n: usize) -> Vec<&Vec<[f32; 2]>> {
        s.prims.iter().filter_map(|p| if let Prim::Line { pts, .. } = p { Some(pts).filter(|q| q.len() > n) } else { None }).collect()
    }

    fn extent(pts: &[[f32; 2]]) -> Bx {
        pts.iter().fold(Bx::new(pts[0][0], pts[0][1], pts[0][0], pts[0][1]), |b, q| Bx::new(b.x0.min(q[0]), b.y0.min(q[1]), b.x1.max(q[0]), b.y1.max(q[1])))
    }

    /// The lines the traces are drawn with in black ink, in their order: the pattern and the ink.
    fn inks(fig: &Figure) -> Vec<(LineStyle, Rgba)> {
        let s = render(fig, &Look::black());
        let (drawn, _) = &**s.inked.as_ref().unwrap();
        drawn.traces.iter().map(|t| (t.line, t.color.unwrap())).collect()
    }

    fn smooth(n: usize) -> Figure {
        let x: Vec<f64> = (0..2000).map(|i| i as f64 * 1e-6).collect();
        let one = |k: usize| {
            let y = x.iter().map(|t| (k + 1) as f64 * (t * 6e3).sin()).collect();
            Trace { name: format!("T{k}"), role: Role::Other(k as u8), data: Arc::new(Samples { x: x.clone(), y }), ..Trace::default() }
        };
        let mut fig = Figure { style: Style::Plot, mono: true, traces: (0..n).map(one).collect(), ..Figure::default() };
        fig.fit();
        fig
    }

    #[test]
    fn black_ink_tells_traces_by_their_lines() {
        use LineStyle::*;
        let [black, grey, light] = INKS;
        // smooth curves: a pattern each, then the same in grey
        let mut fig = smooth(6);
        let want = [(Solid, black), (Dashed, black), (DashDot, black), (Dotted, black), (Solid, grey), (Dashed, grey)];
        assert_eq!(inks(&fig), want);
        // colours rest, a line set by hand stays, and the others keep clear of it
        fig.traces[0].color = Some(Rgba::rgb(0xff0000));
        fig.traces[1].line = Solid;
        assert_eq!(inks(&fig)[..3], [(Dashed, black), (Solid, black), (DashDot, black)]);
        // many periods, and noise: no pattern would show
        let mut fig = smooth(3);
        for (t, periods) in fig.traces.iter_mut().zip([80.0, 90.0, 0.0]) {
            let d = Arc::make_mut(&mut t.data);
            d.y = d.x.iter().enumerate().map(|(i, x)| if periods > 0.0 { (x * 5e2 * periods * std::f64::consts::TAU).sin() } else { 0.1 * (i % 2) as f64 }).collect();
        }
        fig.fit();
        assert_eq!(inks(&fig), [(Solid, black), (Solid, grey), (Solid, light)]);
        // a trace hidden takes no line from the others
        fig.traces[0].visible = false;
        assert_eq!(render(&fig, &Look::black()).inked.unwrap().0.traces[1].color, Some(black));
    }

    #[test]
    fn few_points_get_marks_in_black_ink() {
        let mut fig = smooth(3);
        for t in &mut fig.traces {
            let d = Arc::make_mut(&mut t.data);
            *d = Samples { x: d.x.iter().copied().step_by(200).collect(), y: d.y.iter().copied().step_by(200).collect() };
        }
        let marks = |fig: &Figure| -> Vec<(Marker, bool)> { render(fig, &Look::black()).inked.unwrap().0.traces.iter().map(|t| (t.marker, t.hollow)).collect() };
        assert_eq!(marks(&fig), [(Marker::Circle, false), (Marker::Square, true), (Marker::Triangle, false)]);
        fig.traces[2].marker = Marker::Circle;
        assert_eq!(marks(&fig), [(Marker::Square, true), (Marker::Triangle, false), (Marker::Circle, false)]);
        // one trace needs none, nor do two that lie in bands of their own on the scope screen
        fig.traces.truncate(1);
        assert_eq!(marks(&fig), [(Marker::Auto, false)]);
        let mut fig = smooth(2);
        fig.style = Style::Scope;
        (fig.traces[0].offset, fig.traces[1].offset) = (2.0, -2.0);
        assert_eq!(inks(&fig), [(LineStyle::Solid, INKS[0]); 2]);
        // over each other they do
        fig.traces[1].offset = 2.0;
        assert_eq!(inks(&fig)[1], (LineStyle::Dashed, INKS[0]));
    }

    #[test]
    fn black_ink_has_no_colour_in_it() {
        let mut fig = smooth(2);
        fig.traces[0].color = Some(Rgba::rgb(0x12_34_56));
        let (red, x) = (Some(Rgba::rgb(0xff0000)), 1e-3);
        fig.cursors.push(Cursor { at: x, color: red, ..Cursor::default() });
        fig.dots.push(Dot { trace: 1, x, label: true, color: red, ..Dot::default() });
        for kind in [NoteKind::Band, NoteKind::Arrow, NoteKind::Text] {
            fig.notes.push(Note { kind, a: [x, 0.5], b: [1.5 * x, 1.0], text: "here".into(), color: red, ..Note::default() });
        }
        let scene = render(&fig, &Look::black());
        let svg = svg(&scene);
        let colours: Vec<&str> = svg.match_indices('#').filter_map(|(i, _)| svg.get(i + 1..i + 7)).filter(|c| c.bytes().all(|b| b.is_ascii_hexdigit())).collect();
        assert!(colours.len() > 20);
        assert!(colours.iter().all(|c| c[..2] == c[2..4] && c[2..4] == c[4..]), "{colours:?}");
        let (px, ..) = png(&scene, 0.5).unwrap();
        assert!(px.as_chunks::<4>().0.iter().all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 255));
        // the figure itself keeps its colours, in its file too
        assert_eq!(fig.traces[0].color, Some(Rgba::rgb(0x12_34_56)));
        let back = read(&write(&fig).unwrap()).unwrap();
        assert!(back.mono && back.traces[0].color.is_some());
    }

    #[test]
    fn a_path_runs_to_and_fro() {
        let mut fig = circle(401);
        let t = &fig.traces[0];
        // it comes by an x twice: no value there, but one at a sample or between two
        assert_eq!(t.value_at(0.5), None);
        let (x, y) = t.sample_at(100.0).unwrap();
        assert!(x.abs() < 1e-9 && (y - 2.0).abs() < 1e-9, "{x} {y}");
        assert!(t.sample_at(400.5).is_none());
        let (lo, hi) = t.x_range().unwrap();
        assert!((lo + 2.0).abs() < 1e-3 && hi == 2.0);
        // all of it shows with a margin around, in one line
        assert!(fig.view.x0 < -2.1 && fig.view.x1 > 2.1 && fig.view.y0 < -2.1 && fig.view.y1 > 2.1, "{:?}", fig.view);
        let scene = render(&fig, &Look::light());
        let found = curves(&scene, 100);
        assert_eq!((found.len(), found[0].len()), (1, 401));
        // a unit is as long across as it is up
        fig.equal = true;
        let scene = render(&fig, &Look::light());
        let b = extent(curves(&scene, 100)[0]);
        assert!((b.w() / b.h() - 1.0).abs() < 0.01, "{b:?}");
        // a dot on it, put where the pointer is nearest
        let f = &scene.frame;
        let at = fig.place_on(0, f, [f.px(0.1), f.py(-1.7)]);
        fig.dots.push(Dot { trace: 0, x: at, ..Dot::default() });
        let (x, y, v) = fig.dot_point(&fig.dots[0]).unwrap();
        assert!((x - 0.1).abs() < 0.1 && (y + 2.0).abs() < 0.02 && y == v, "{x} {y}");
        // labelled as a pair
        fig.dots[0].label = true;
        assert!(texts(&render(&fig, &Look::light())).iter().any(|t| t.starts_with('(') && t.ends_with("V)")));
        // moved to a trace over an axis, it stays at its x
        let line = Samples { x: vec![-2.0, 2.0], y: vec![-1.0, 1.0] };
        fig.traces.push(Trace { data: Arc::new(line), ..Trace::default() });
        fig.move_dot(0, 1);
        assert!((fig.dots[0].x - x).abs() < 1e-9);
        fig.move_dot(0, 0);
        assert!((fig.dot_point(&fig.dots[0]).unwrap().0 - x).abs() < 0.05);
        // the highest sample near a dot, by the samples
        let (i, v) = fig.traces[0].extreme(80.0, 120.0, true).unwrap();
        assert_eq!((i, v), (100.0, 2.0));
    }

    #[test]
    fn a_circle_stays_round_whatever_is_on_the_page() {
        // all of it shows, as wide as it is high, and the frame says so
        let shown = |fig: &Figure, look: &Look, what: &str| -> View {
            let scene = render(fig, look);
            let (b, f) = (extent(curves(&scene, 100)[0]), scene.frame);
            assert!((b.w() / b.h() - 1.0).abs() < 0.005, "{what}: {b:?}");
            assert!(b.x0 > f.plot.x0 && b.x1 < f.plot.x1 && b.y0 > f.plot.y0 && b.y1 < f.plot.y1, "{what}: {b:?} in {:?}", f.plot);
            assert!((b.x0 - f.px(-2.0)).abs() < 1.0 && (b.y0 - f.py(2.0)).abs() < 1.0, "{what}");
            // the grid is one of squares, its numbers with one prefix
            let (x, y) = (x_ticks(fig, &f, f.k, true), y_axes(fig, &f.view, grid_lines(f.plot.h(), f.k)).0);
            let step = |t: &AxisTicks| t.major[1].0 - t.major[0].0;
            assert!((step(&x) - step(&y)).abs() < 1e-9 && x.unit == y.unit && x.major.len() > 2, "{what}: {:?} {:?}", x.major, y.major);
            f.view
        };
        let light = Look::light();
        let mut fig = circle(401);
        fig.equal = true;
        let plain = shown(&fig, &light, "plain");
        fig.title = "CH2 against CH1".into();
        fig.subtitle = "50 Hz on both".into();
        let titled = shown(&fig, &light, "with a title");
        assert!(titled.x1 > plain.x1 && titled.y1 == plain.y1, "{titled:?} {plain:?}");
        fig.table = (0..6).map(|i| Row { name: format!("Row {i}"), value: "1.234 V".into(), ..Row::default() }).collect();
        for (w, h, text) in [(1600, 900, 1.0), (900, 1600, 1.0), (1200, 900, 1.8), (700, 500, 1.4)] {
            (fig.width, fig.height, fig.text) = (w, h, text);
            shown(&fig, &light, &format!("{w} x {h}, text {text}"));
            shown(&fig, &Look::black(), "in black ink");
            shown(&fig, &Look { hantek: true, ..Look::light() }, "with the scope's boxes");
        }
        // everything as before: so is what shows
        fig = Figure { title: String::new(), subtitle: String::new(), table: Vec::new(), width: 1600, height: 900, text: 1.0, ..fig };
        assert_eq!(shown(&fig, &light, "plain again"), plain);

        // limits chosen on one axis hold, and the other one goes along about its middle
        let f = render(&fig, &light).frame;
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        for (axis, v) in [(CursorAxis::X, View { x0: 0.0, x1: 1.0, ..f.view }), (CursorAxis::Y, View { y0: 1.0, y1: 9.0, ..f.view })] {
            let w = f.even(v, Some(axis));
            assert!(near(f.longer_up(&w), 1.0) && near(w.x0 + w.x1, v.x0 + v.x1) && near(w.y0 + w.y1, v.y0 + v.y1), "{w:?}");
            assert!(if axis == CursorAxis::X { (w.x0, w.x1) == (v.x0, v.x1) } else { (w.y0, w.y1) == (v.y0, v.y1) }, "{w:?}");
            fig.view = w;
            let drawn = render(&fig, &light).frame.view;
            assert!((drawn.x1 - w.x1).abs() < 0.02 * (w.x1 - w.x0) && (drawn.y1 - w.y1).abs() < 0.02 * (w.y1 - w.y0), "{drawn:?} {w:?}");
        }

        // a trace on the right axis stays where its dots and cursors take it to be
        fig.fit();
        fig.title = "Two axes".into();
        (fig.right_unit, fig.right_label) = ("Hz".into(), "Rate".into());
        let line = Samples { x: vec![-2.0, 2.0], y: vec![10.0, 40.0] };
        fig.traces.push(Trace { unit: "Hz".into(), right: true, data: Arc::new(line), ..Trace::default() });
        fig.fit_y();
        let f = render(&fig, &light).frame;
        assert!(f.view != fig.view && (f.py_r(25.0) - f.py(fig.height_of(&fig.traces[1], 25.0))).abs() < 0.1);

        // axes in two units or in decades have a scale each
        for other in [Figure { x_unit: "A".into(), ..fig.clone() }, Figure { x_log: true, ..fig.clone() }, Figure { style: Style::Scope, ..fig.clone() }] {
            assert!(!other.has_equal_scales() && render(&other, &light).frame.view == other.drawn_view());
        }
    }

    #[test]
    fn a_path_leaves_the_plot_and_comes_back() {
        let mut fig = circle(401);
        // the right half of the circle, in two parts: out over the top, back in from below
        (fig.view.x0, fig.view.x1) = (0.5, 2.5);
        let scene = render(&fig, &Look::light());
        let found = curves(&scene, 20);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|pts| extent(pts).x0 > scene.frame.plot.x0 - 40.0), "no line across what is outside");
        // smoothed or filled in, it keeps its shape
        for curve in [Curve::Smooth, Curve::Sinc] {
            let mut fig = circle(21);
            (fig.traces[0].curve, fig.traces[0].smooth) = (curve, 0.5);
            let pts = trace_points(&fig.traces[0], -3.0, 3.0, 600, false);
            assert!(pts.iter().all(|p| (p.0.hypot(p.1) - 2.0).abs() < 0.25), "{curve:?} {pts:?}");
            assert!(curve == Curve::Smooth || pts.len() > 100);
        }
        // marks along it: evenly, not crowded where the samples are
        let mut fig = circle(4001);
        fig.traces[0].marker = Marker::Square;
        let scene = render(&fig, &Look::light());
        let marks = scene.prims.iter().find_map(|p| if let Prim::Marks { at, .. } = p { Some(at) } else { None }).unwrap();
        let gaps: Vec<f32> = marks.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).collect();
        let (lo, hi) = gaps.iter().fold((f32::MAX, 0.0f32), |(a, b), &g| (a.min(g), b.max(g)));
        assert!(gaps.len() > 8 && lo > 0.8 * hi, "{gaps:?}");
    }

    #[test]
    fn columns_measured_up_and_down_are_a_path() {
        let names = ["V (V)".to_string(), "I (A)".to_string()];
        let up: Vec<f64> = (0..50).map(|i| i as f64 * 0.1).collect();
        let xs: Vec<f64> = up.iter().chain(up.iter().rev()).copied().collect();
        let ys: Vec<f64> = xs.iter().enumerate().map(|(i, v)| v * v + if i < 50 { 0.0 } else { 0.5 }).collect();
        let mut fig = from_columns(&names, &[xs.clone(), ys.clone()], "loop").unwrap();
        assert!(fig.traces[0].path && fig.traces[0].data.x == xs);
        // its axis has its name: no legend beside it, but one for two of them
        assert_eq!((fig.y_label.as_str(), fig.legend_at(), fig.equal), ("I", Place::Off, false));
        assert!(!render(&fig, &Look::light()).hits.iter().any(|h| h.item == Item::Legend));
        fig.traces.push(fig.traces[0].clone());
        assert!(render(&fig, &Look::light()).hits.iter().any(|h| h.item == Item::Legend));
        // one voltage against another has equal scales, unless one of them would be flat then
        let volts = ["In (V)".to_string(), "Out (V)".to_string()];
        let of = |gain: f64| from_columns(&volts, &[xs.clone(), xs.iter().map(|x| gain * x).collect()], "gain").unwrap();
        assert!(of(2.0).has_equal_scales() && of(0.5).has_equal_scales() && !of(10.0).equal && !of(0.1).equal);
        // points listed in any order are not, nor what goes over time
        let mixed: Vec<f64> = (0..100).map(|i| ((i * 37) % 100) as f64).collect();
        let fig = from_columns(&names, &[mixed.clone(), mixed], "points").unwrap();
        assert!(!fig.traces[0].path && fig.traces[0].data.x.windows(2).all(|w| w[0] < w[1]));
        let fig = from_columns(&["Time (s)".to_string(), "V (V)".to_string()], &[xs, ys], "record").unwrap();
        assert!(!fig.traces[0].path);
    }

    #[test]
    fn a_filled_trace_goes_down_to_zero() {
        let mut fig = Figure { style: Style::Plot, x_label: "Voltage".into(), x_unit: "V".into(), y_label: "Samples".into(), y_unit: "%".into(), ..Figure::default() };
        // two bars and a gap between them
        let data = Samples { x: vec![0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0], y: vec![0.0, 5.0, 5.0, 0.0, f64::NAN, 0.0, 8.0, 8.0, 0.0] };
        fig.traces.push(Trace { name: "CH1".into(), unit: "%".into(), area: true, data: Arc::new(data), ..Trace::default() });
        fig.fit();
        let areas = |fig: &Figure| {
            let scene = render(fig, &Look::light());
            let all: Vec<(Vec<[f32; 2]>, f32)> =
                scene.prims.iter().filter_map(|p| if let Prim::Area { pts, base, .. } = p { Some((pts.clone(), *base)) } else { None }).collect();
            (all, scene)
        };
        let (all, scene) = areas(&fig);
        assert_eq!(all.len(), 2, "one for each bar");
        assert!(all.iter().all(|(_, base)| (base - scene.frame.py(0.0)).abs() < 0.01));
        // no dots on the corners of the bars
        assert!(!scene.prims.iter().any(|p| matches!(p, Prim::Marks { .. })));
        assert!(svg(&scene).matches("<polygon").count() >= 2);
        assert!(crate::pdf::write(&scene, "bars", 16.0).starts_with(b"%PDF"));
        // levels have no zero to stand on: down to the plot's bottom
        fig.traces[0].unit = "dBV".into();
        let (all, scene) = areas(&fig);
        assert!(all.iter().all(|(_, base)| *base == scene.frame.plot.y1));
    }

    #[test]
    fn black_ink_hatches_the_second_of_two_filled_traces() {
        let mut fig = Figure { style: Style::Plot, ..Figure::default() };
        let bars = |a: f64, b: f64| Arc::new(Samples { x: vec![0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0], y: vec![0.0, a, a, 0.0, f64::NAN, 0.0, b, b, 0.0] });
        for (name, role, data) in [("CH1", Role::Ch1, bars(5.0, 8.0)), ("CH2", Role::Ch2, bars(7.0, 3.0))] {
            fig.traces.push(Trace { name: name.into(), role, area: true, data, ..Trace::default() });
        }
        fig.fit();
        let strokes = |s: &Scene| s.prims.iter().filter_map(|p| if let Prim::Strokes { segs, .. } = p { Some(segs.clone()) } else { None }).collect::<Vec<_>>();
        assert!(strokes(&render(&fig, &Look::light())).is_empty(), "colours tell them apart");
        let scene = render(&fig, &Look::black());
        let drawn = &scene.inked.as_ref().unwrap().0.traces;
        assert!(drawn.iter().all(|t| t.line == LineStyle::Solid && t.color == Some(INKS[0])));
        assert_eq!([drawn[0].shade, drawn[1].shade], [Shade::Tint, Shade::Rising]);
        let strokes = strokes(&scene);
        assert_eq!(strokes.len(), 3, "each of its bars, and its sample in the legend");
        let f = &scene.frame;
        for (segs, x0, x1, top) in [(&strokes[0], 0.0, 1.0, 7.0), (&strokes[1], 2.0, 3.0, 3.0)] {
            let bar = Bx::new(f.px(x0), f.py(top), f.px(x1), f.py(0.0)).expand(0.1);
            assert!(segs.len() > 10 && segs.iter().flatten().all(|q| bar.contains(*q)), "{segs:?} in {bar:?}");
            // rising to the right, one as far from the next as all others
            assert!(segs.iter().all(|[a, b]| (b[0] - a[0] - (a[1] - b[1])).abs() < 0.05));
        }
        assert!(svg(&scene).contains("<path"));
    }

    #[test]
    fn a_hatching_fills_what_lies_between_a_line_and_its_base() {
        // a square, and two lobes about the base
        let square = hatching(&[[0.0, 0.0], [10.0, 0.0]], 10.0, 1.0, true);
        let long: f32 = square.iter().map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum();
        assert!((long - 100.0).abs() < 3.0, "strokes 1 apart are as long together as the area is large: {long}");
        let lobes = hatching(&[[0.0, 5.0], [5.0, 0.0], [10.0, 5.0], [15.0, 10.0], [20.0, 5.0]], 5.0, 0.5, false);
        let long: f32 = lobes.iter().map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1])).sum();
        assert!((long * 0.5 - 50.0).abs() < 3.0, "{long}");
        assert!(lobes.iter().all(|[a, b]| (a[0] <= 10.01 && b[0] <= 10.01 && a[1].max(b[1]) <= 5.01) || (a[0] >= 9.99 && b[0] >= 9.99 && a[1].min(b[1]) >= 4.99)));
        // nothing to fill
        assert!(hatching(&[[0.0, 5.0], [10.0, 5.0]], 5.0, 1.0, true).iter().all(|[a, b]| (a[0] - b[0]).abs() < 0.01));
    }

    #[test]
    fn counts_have_whole_numbers() {
        let mut fig = Figure { style: Style::Plot, x_label: "Code".into(), x_unit: String::new(), y_label: "Records".into(), y_unit: String::new(), ..Figure::default() };
        let data = Samples { x: vec![0.0, 1.0, 2.0, 3.0], y: vec![0.0, 2.0, 1.0, 3.0] };
        fig.traces.push(Trace { data: Arc::new(data), unit: String::new(), ..Trace::default() });
        fig.fit();
        let numbers = |fig: &Figure| texts(&render(fig, &Look::light())).into_iter().filter(|t| t.parse::<f64>().is_ok()).collect::<Vec<_>>();
        assert!(numbers(&fig).iter().all(|t| !t.contains('.')), "{:?}", numbers(&fig));
        // with a value between them, the axis has the halves again
        fig.traces[0].data = Arc::new(Samples { x: vec![0.0, 1.0, 2.0, 3.0], y: vec![0.0, 2.5, 1.0, 3.0] });
        assert!(numbers(&fig).iter().any(|t| t.contains('.')), "{:?}", numbers(&fig));
    }

    #[test]
    fn a_title_may_name_its_unit() {
        for (title, unit, shown) in [
            ("Time", "ms", "Time (ms)"),
            ("Time (s)", "ms", "Time (s)"),
            ("Output [V] ", "V", "Output [V]"),
            // names with brackets
            ("V(out)", "V", "V(out) (V)"),
            ("I(R1)", "mA", "I(R1) (mA)"),
            ("Ratio", "", "Ratio"),
            ("", "V", ""),
        ] {
            assert_eq!(axis_title(title, unit), shown);
        }
    }

    #[test]
    fn columns_in_any_unit() {
        for (name, scale, unit) in [
            ("t (ms)", 1e-3, "s"),
            ("R [kOhm]", 1e3, "\u{3a9}"),
            ("math_V2", 1.0, "V\u{b2}"),
            ("P (mW)", 1e-3, "W"),
            ("C (nF)", 1e-9, "F"),
            ("X (mV\u{b2})", 1e-6, "V\u{b2}"),
            // no prefix: a decibel, a minute, a millimetre
            ("Gain (dB)", 1.0, "dB"),
            ("t (min)", 1.0, "min"),
            ("d (mm)", 1.0, "mm"),
        ] {
            let (k, u) = base_unit(&split_unit(name).1);
            assert!((k / scale - 1.0).abs() < 1e-12 && u == unit, "{name}: {k} {u}");
        }
    }

    #[test]
    fn a_trace_moves_to_the_right_axis() {
        let x: Vec<f64> = (0..100).map(|i| i as f64 * 1e-3).collect();
        let volts = x.iter().map(|t| (t * 60.0).sin()).collect();
        let amps = x.iter().map(|t| 0.02 + 0.01 * (t * 60.0).cos()).collect();
        let mut fig = Figure {
            style: Style::Plot,
            traces: vec![
                Trace { name: "Vin".into(), unit: "V".into(), data: Arc::new(Samples { x: x.clone(), y: volts }), ..Trace::default() },
                Trace { name: "Iin".into(), unit: "A".into(), data: Arc::new(Samples { x, y: amps }), ..Trace::default() },
            ],
            ..Figure::default()
        };
        fig.fit();
        assert!(!fig.has_right());
        fig.set_right(1, true);
        assert!(fig.has_right());
        // the right axis takes the trace's name and unit, and fits it alone
        assert_eq!((fig.right_label.as_str(), fig.right_unit.as_str()), ("Iin", "A"));
        assert!(fig.view.r0 > 0.0 && fig.view.r0 < 0.01 && fig.view.r1 > 0.03 && fig.view.r1 < 0.04, "{:?}", fig.view);
        fig.fit();
        assert!(fig.view.y0 < -0.99 && fig.view.y1 > 0.99 && fig.view.y1 < 1.2, "{:?}", fig.view);
        // the amps are drawn where the right axis puts them
        let (_, h, v) = fig.dot_point(&Dot { trace: 1, x: 0.0, ..Dot::default() }).unwrap();
        assert!((fig.right_at(h) - v).abs() < 1e-9);
        // a log right axis keeps its range above zero
        fig.set_log(false, false, true);
        assert!(fig.log_right() && fig.view.r0 > 0.0);
        let svg = svg(&render(&fig, &Look::light()));
        assert!(svg.contains("Iin (mA)") && svg.contains("aria-label=\"10\"") && !svg.contains("NaN"));
        // in the scope style there is no right axis
        fig.set_style(Style::Scope);
        assert!(!fig.has_right() && !fig.log_right());
    }

    /// A plot of a left and a right trace that run from the one to the other of their two values.
    fn two_axes(left: (f64, f64, &str), right: (f64, f64, &str)) -> Figure {
        let x: Vec<f64> = (0..=100).map(|i| i as f64 * 1e-3).collect();
        let trace = |(a, b, unit): (f64, f64, &str), right: bool| Trace {
            name: if right { "R" } else { "L" }.into(),
            unit: unit.into(),
            role: Role::Other(right as u8),
            right,
            data: Arc::new(Samples { y: x.iter().map(|x| a + (b - a) * x / 0.1).collect(), x: x.clone() }),
            ..Trace::default()
        };
        let mut fig = Figure {
            style: Style::Plot,
            y_unit: left.2.into(),
            right_unit: right.2.into(),
            right_label: "R".into(),
            traces: vec![trace(left, false), trace(right, true)],
            ..Figure::default()
        };
        fig.fit();
        fig
    }

    #[test]
    fn two_axes_share_one_grid() {
        // values of the left axis's lines and of the right one's labels, at `lines` of the plot
        let grid = |fig: &Figure, lines: f64| -> (Vec<f64>, Vec<f64>) {
            let (left, right) = y_axes(fig, &fig.drawn_view(), lines);
            (left.major.iter().map(|t| t.0).collect(), right.major.iter().map(|t| t.0).collect())
        };
        // whether every label of the right axis is on a line, and there are two or more
        let on_lines = |fig: &Figure, lines: f64| -> bool {
            let v = fig.drawn_view();
            let (left, right) = grid(fig, lines);
            assert!(right.len() >= 2, "{v:?} {lines}: {right:?}");
            let height = |r: &f64| v.y0 + (r - v.r0) / (v.r1 - v.r0) * (v.y1 - v.y0);
            right.iter().map(height).all(|y| left.iter().any(|l| (l - y).abs() < 1e-6 * (v.y1 - v.y0)))
        };
        let mut zoomed = Vec::new();
        for (l, r) in [
            // a filter's gain and phase, of the first, second and third order, low-pass and high-pass
            ((0.0, -57.5, "dB"), (0.0, -90.0, "\u{b0}")),
            ((4.0, -52.0, "dB"), (0.0, -178.0, "\u{b0}")),
            ((-60.0, 0.0, "dB"), (270.0, 0.0, "\u{b0}")),
            ((-38.0, -3.0, "dB"), (88.0, -85.0, "\u{b0}")),
            // a voltage and its current, one of them of both signs; and both
            ((0.0, 5.0, "V"), (-5e-3, 5e-3, "A")),
            ((-2.0, 2.0, "V"), (-13e-3, 13e-3, "A")),
            ((0.0, 3.3, "V"), (0.0, 0.47, "A")),
            // far from zero, and narrow
            ((11.92, 12.08, "V"), (20.0, 85.0, "\u{b0}C")),
            ((0.0, 1.0, "V"), (999.2e3, 1000.9e3, "Hz")),
            ((1e-9, 7e-9, "A"), (0.31, 0.72, "V")),
            ((0.0, 12.0, "V"), (0.0, 1.7, "A")),
            ((3.1, 3.4, "V"), (0.0, 250.0, "A")),
            ((0.0, 230.0, "V"), (0.0, 16.0, "A")),
            ((-325.0, 325.0, "V"), (-4.2, 4.2, "A")),
            ((-10.0, 10.0, "V"), (0.0, 8.0, "A")),
            ((0.0, 100.0, "%"), (25.0, 61.0, "\u{b0}C")),
        ] {
            let mut fig = two_axes(l, r);
            let v = fig.view;
            for ((a, b, _), (lo, hi)) in [(l, (v.y0, v.y1)), (r, (v.r0, v.r1))] {
                let (a, b) = (a.min(b), a.max(b));
                assert!(lo < a && hi > b, "{l:?} {r:?}: {v:?}");
                // and the grid costs neither much of its height (a margin of 8 % at each end is 0.86)
                assert!((b - a) / (hi - lo) > 0.7, "{l:?} {r:?}: {:.2} of {v:?}", (b - a) / (hi - lo));
            }
            for lines in [3.0, 4.5, 6.0, 7.5, 9.0, 12.0] {
                assert!(on_lines(&fig, lines), "{lines}: {:?}", grid(&fig, lines));
            }
            // zooming both by the same share keeps them together
            for (at, z) in [(0.3, 0.5), (0.7, 0.4), (0.1, 0.7)] {
                let w = fig.view;
                (fig.view.y0, fig.view.y1) = axis_zoom(w.y0, w.y1, w.y0 + at * (w.y1 - w.y0), z, false);
                (fig.view.r0, fig.view.r1) = axis_zoom(w.r0, w.r1, w.r0 + at * (w.r1 - w.r0), z, false);
                zoomed.push(on_lines(&fig, 9.0));
            }
        }
        // but where a close look leaves the right axis a single round value on a line
        assert!(zoomed.iter().filter(|on| !**on).count() <= zoomed.len() / 10, "{zoomed:?}");
        // the numbers a datasheet has, one for each on every line
        let values = |l, r| {
            let (left, right) = grid(&two_axes(l, r), 9.0);
            (left.iter().map(|v| v.round() as i64).collect::<Vec<_>>(), right.iter().map(|v| v.round() as i64).collect::<Vec<_>>())
        };
        assert_eq!(values((0.0, -57.5, "dB"), (0.0, -90.0, "\u{b0}")), (vec![-60, -50, -40, -30, -20, -10, 0], vec![-90, -75, -60, -45, -30, -15, 0]));
        assert_eq!(values((4.0, -52.0, "dB"), (0.0, -178.0, "\u{b0}")), (vec![-60, -50, -40, -30, -20, -10, 0], vec![-180, -150, -120, -90, -60, -30, 0]));
        // far from zero, steps of 1, 2 or 5
        let far = two_axes((40e-3, 44.6e-3, "V"), (12.533e3, 12.466e3, "Hz"));
        let (l, r, _) = steps_together(&far.view, ["V", "Hz"], 9.0).unwrap();
        assert!([l * 1e3, r].iter().all(|s| [0.5, 1.0, 2.0, 5.0, 10.0, 20.0].iter().any(|u| (s - u).abs() < 1e-9)), "{l} {r}");
        // zero on zero where both have both signs
        let v = two_axes((-2.0, 2.0, "V"), (-13e-3, 13e-3, "A")).view;
        assert!((v.y0 / v.y1 - v.r0 / v.r1).abs() < 1e-9, "{v:?}");
        // limits typed by hand that do not go together: round numbers where they fall
        let mut fig = two_axes((0.0, 5.0, "V"), (0.0, 1.0, "A"));
        (fig.view.y0, fig.view.y1, fig.view.r0, fig.view.r1) = (0.0, 5.0, 0.0, 1.3);
        let own: Vec<String> = y_axes(&fig, &fig.drawn_view(), 6.0).1.major.into_iter().map(|t| t.1).collect();
        assert_eq!(own, ["0", "0.2", "0.4", "0.6", "0.8", "1.0", "1.2"]);
    }

    #[test]
    fn a_trace_moved_across_leaves_a_zoom() {
        let mut fig = two_axes((0.0, 5.0, "V"), (0.0, 20e-3, "A"));
        fig.traces[1].right = false;
        // zoomed: the left axis stays, and the right one goes on its lines
        let zoomed = View { y0: 1.1, y1: 2.6, ..fig.view };
        fig.view = zoomed;
        fig.set_right(1, true);
        let v = fig.view;
        assert_eq!((v.y0, v.y1), (zoomed.y0, zoomed.y1));
        assert!(v.r0 < 0.0 && v.r1 > 20e-3, "{v:?}");
        assert!(steps_together(&v, ["V", "A"], 9.0).is_some(), "{v:?}");
        // fitted: both fit again
        fig.fit();
        fig.set_right(1, false);
        assert!(fig.view.y0 < 0.0 && fig.view.y1 > 5.0 && fig.view.y1 < 5.5, "{:?}", fig.view);
        // every trace on the right: the left axis goes, with its title and its room
        let look = Look::light();
        let wide = render(&fig, &look).frame.plot.w();
        fig.y_label = "Voltage".into();
        fig.set_right(1, true);
        fig.set_right(0, true);
        assert!(!fig.has_left());
        let s = render(&fig, &look);
        assert!(!texts(&s).iter().any(|t| t.contains("Voltage")), "{:?}", texts(&s));
        assert!(s.frame.plot.w() < wide && s.frame.plot.x0 < 60.0, "{:?}", s.frame.plot);
    }

    #[test]
    fn log_axes_map_decades_evenly() {
        let view = View { x0: 10.0, x1: 1e5, y0: 1e-3, y1: 1.0, ..View::default() };
        let f =
            Frame { canvas: Bx::new(0.0, 0.0, 1000.0, 500.0), plot: Bx::new(0.0, 0.0, 1000.0, 500.0), view, k: 1.0, note_k: 1.0, x_log: true, y_log: true, r_log: false };
        assert!((f.px(100.0) - 250.0).abs() < 1e-3 && (f.px(1e4) - 750.0).abs() < 1e-3);
        assert!((f.py(0.01) - 333.333).abs() < 1e-2);
        for x in [12.0, 345.0, 9.9e4] {
            assert!((f.x_at(f.px(x)) / x - 1.0).abs() < 1e-5);
        }
        // at or below zero: far off the plot, never NaN
        assert!(f.px(0.0) < -1e5 && f.px(-1.0).is_finite());
        // moving by pixels keeps the ratio
        let p = f.shift([100.0, 0.1], [250.0, 0.0]);
        assert!((p[0] / 1000.0 - 1.0).abs() < 1e-5 && (p[1] / 0.1 - 1.0).abs() < 1e-5);
        // zooming and panning in decades
        let (a, b) = axis_zoom(10.0, 1e5, 1000.0, 0.5, true);
        assert!((a - 100.0).abs() < 1e-6 && (b - 1e4).abs() < 1e-6);
        let (a, b) = axis_shift(10.0, 1e5, 0.25, true);
        assert!((a - 100.0).abs() < 1e-6 && (b - 1e6).abs() < 1e-3);
        assert_eq!(axis_shift(0.0, 10.0, 0.5, false), (5.0, 15.0));
    }

    #[test]
    fn a_log_axis_keeps_the_low_frequencies() {
        // a spectrum: 20000 bins of 50 Hz from DC; on a log axis from 10 Hz the bins below 1 kHz
        // spread over a third of the width and must all be drawn
        let x: Vec<f64> = (0..20000).map(|i| i as f64 * 50.0).collect();
        let y: Vec<f64> = x.iter().map(|&f| if (f - 450.0).abs() < 1.0 { 0.0 } else { -80.0 }).collect();
        let t = Trace { data: Arc::new(Samples { x, y }), ..Trace::default() };
        let pts = decimate(&t, 10.0, 1e6, 600, true);
        assert!(pts.iter().any(|p| p.0 == 450.0 && p.1 == 0.0));
        assert!(pts.iter().filter(|p| p.0 > 0.0 && p.0 < 1000.0).count() >= 19);
        let mut fig = Figure { style: Style::Plot, x_log: true, y_log: false, x_unit: "Hz".into(), traces: vec![t], ..Figure::default() };
        fig.fit();
        // the view starts at the first bin above zero
        assert_eq!(fig.view.x0, 50.0);
        let svg = svg(&render(&fig, &Look::light()));
        assert!(!svg.contains("NaN"));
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
        assert_eq!(trace_points(&t, x[100], x[140], 1200, false), decimate(&t, x[100], x[140], 1200, false));
        // sin(x)/x: points between the samples, on the sine
        t.curve = Curve::Sinc;
        let pts = trace_points(&t, x[100], x[140], 1200, false);
        assert!(pts.len() > 40 * 8, "{}", pts.len());
        let worst = pts.iter().filter(|(px, _)| *px > x[110] && *px < x[130]).map(|(px, py)| (py - f(*px)).abs()).fold(0.0, f64::max);
        assert!(worst < 0.01, "{worst}");
        // dense samples are left as they are
        assert_eq!(trace_points(&t, x[0], x[399], 300, false), decimate(&t, x[0], x[399], 300, false));
        // smoothed: 8-bit steps of 0.04 become a ramp, a constant stays put
        let steps: Vec<f64> = (0..400).map(|i| (i / 40) as f64 * 0.04).collect();
        t.data = Arc::new(Samples { x: x.clone(), y: steps });
        t.curve = Curve::Smooth;
        t.smooth = 12.0;
        let pts = trace_points(&t, x[0], x[399], 4000, false);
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
    fn a_scale_far_off_the_screen_has_no_labels() {
        // (seen in a damaged file: the numbers of the labels do not fit an i64)
        for per_div in [1e-300, 1e300] {
            assert!(scope_scale(&[ScaleTrace { per_div, offset: 1e300, span: None }], -4.0, 4.0).len() < 500);
        }
        let mut fig = sine_figure();
        fig.style = Style::Scope;
        (fig.view.x0, fig.view.x1, fig.view.y0, fig.view.y1) = (-1e300, 1e300, -1e300, 1e300);
        svg(&render(&fig, &Look::light()));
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
        // a simulation over each: still a band each
        let (a2, b2) = (ScaleTrace { span: Some((-3.3, -0.2)), ..a }, ScaleTrace { span: Some((0.4, 3.6)), ..b });
        let got = scope_scale(&[a, b, a2, b2], -4.0, 4.0);
        assert!(got.iter().all(|l| l.2 < 2));
        assert_eq!(got.iter().filter(|l| l.2 == 1).map(|l| l.1).collect::<Vec<_>>(), [0.0, 1.0, 2.0, 3.0]);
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
        // a page between the bands, drawn where it belongs at twice the size
        let page = vec![Prim::Rect { r: Bx::new(0.0, 0.0, 800.0, 300.0), fill: Some(Rgba::rgb(0xff0000)), stroke: None, radius: 0.0 }];
        let (rgba, w, h) = png(&bands.around(page.clone(), 800.0, 300.0), 2.0).unwrap();
        assert_eq!((w, h), (1600, ((top + 300.0 + bottom) * 2.0) as u32));
        let (first, last) = ((top * 2.0) as u32, ((top + 300.0) * 2.0) as u32 - 1);
        assert_eq!((px(&rgba, w, 800, first), px(&rgba, w, 800, last)), ([255, 0, 0], [255, 0, 0]));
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
        assert_eq!(none.around(page.clone(), 800.0, 300.0).prims, page);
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
        // the frequencies on the left axis, the peak-peak voltage on the right
        let shown: Vec<(bool, bool)> = fig.traces.iter().map(|t| (t.visible, t.right)).collect();
        assert_eq!(shown, [(true, false), (true, true), (true, false)]);
        assert_eq!((fig.right_label.as_str(), fig.right_unit.as_str()), ("Voltage", "V"));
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
        let of = |c: Rgba| -> Vec<String> { labels.iter().filter(|l| l.2 == c).map(|l| spaced(&l.1)).collect() };
        let has = |labels: &[String], l: &str| labels.iter().any(|t| t == l);
        let (ch1, ch2) = (of(c1), of(c2));
        assert!(has(&ch1, "0 V") && has(&ch1, "\u{2212}2 V") && !has(&ch1, "3 V"), "{ch1:?}");
        assert!(has(&ch2, "0 V") && has(&ch2, "3 V"), "{ch2:?}");
        // traces on top of each other: one scale, the first trace's, over the whole height
        fig.traces[1].offset = -1.0;
        let labels = scope_y_labels(&fig, &look);
        assert!(labels.iter().all(|l| l.2 == c1) && labels.len() >= 8, "{labels:?}");
    }

    #[test]
    fn a_simulation_lies_over_the_trace_it_is_like() {
        let mut fig = sine_figure();
        let view = fig.view;
        let x: Vec<f64> = (0..500).map(|i| -1e-3 + i as f64 * 4e-6).collect();
        let y: Vec<f64> = x.iter().map(|t| 1.9 * (t * 2.0 * std::f64::consts::PI * 1e3).sin()).collect();
        let sim = from_columns(&["Time (s)".to_string(), "V(out) (V)".to_string()], &[x, y], "").unwrap();
        assert_eq!(add_traces(&mut fig, sim, "sim", true), Ok(1));
        let t = &fig.traces[2];
        assert_eq!((t.name.as_str(), t.role, t.line), ("V(out)", Role::Other(0), LineStyle::Dashed));
        // CH1 swings -2..2 V like it (CH2 is a 0..3.3 V square): its scale and position
        assert_eq!((t.per_div, t.offset), (fig.traces[0].per_div, fig.traces[0].offset));
        assert_eq!(fig.view, view);
        // another record of the same channels: names and colours of their own
        let again = sine_figure();
        assert_eq!(add_traces(&mut fig, again, "new", false), Ok(2));
        let names: Vec<&str> = fig.traces.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["CH1", "CH2", "V(out)", "CH1 (new)", "CH2 (new)"]);
        assert_eq!((fig.traces[3].role, fig.traces[4].role), (Role::Other(1), Role::Other(2)));
        // a spectrum does not go on a time axis
        let mut hz = sine_figure();
        hz.x_unit = "Hz".into();
        assert!(add_traces(&mut fig, hz, "", false).is_err());
    }

    #[test]
    fn a_simulated_bode_plot_takes_the_gain_and_phase_axes() {
        let f: Vec<f64> = (0..30).map(|i| 10f64.powf(1.0 + i as f64 * 0.15)).collect();
        let gain: Vec<f64> = f.iter().map(|f| -10.0 * (1.0 + (f / 1e3).powi(2)).log10()).collect();
        let phase: Vec<f64> = f.iter().map(|f| -(f / 1e3).atan().to_degrees()).collect();
        let names = ["Frequency (Hz)", "Gain (dB)", "Phase (\u{b0})"].map(String::from);
        let mut fig = from_columns(&names, &[f.clone(), gain.clone(), phase.clone()], "").unwrap();
        assert!(fig.x_log && fig.has_right());
        let runs = crate::spice::read("Freq.\tV(out)\n100\t(-0.04dB,-5.7\u{b0})\n1000\t(-3.01dB,-45\u{b0})\n10000\t(-20.04dB,-84.3\u{b0})\n").unwrap();
        let sim = from_spice(&runs, "").unwrap();
        assert_eq!(add_traces(&mut fig, sim, "sim", true), Ok(2));
        let (g, p) = (&fig.traces[2], &fig.traces[3]);
        assert_eq!((g.name.as_str(), g.unit.as_str(), g.right, g.visible), ("V(out)", "dB", false, true));
        assert_eq!((p.name.as_str(), p.right, p.visible), ("V(out) phase", true, true));
    }

    #[test]
    fn stepped_runs_overlay_in_colours_of_their_own() {
        let runs =
            crate::spice::read("time\tV(out)\nStep Information: R=1k  (Run: 1/2)\n0\t0\n1e-3\t1\nStep Information: R=2k  (Run: 2/2)\n0\t0\n5e-4\t0.3\n1e-3\t0.6\n")
                .unwrap();
        let fig = from_spice(&runs, "").unwrap();
        let names: Vec<&str> = fig.traces.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["V(out) R=1k", "V(out) R=2k"]);
        let (a, b) = (&fig.traces[0], &fig.traces[1]);
        assert_ne!(a.role, b.role);
        // on common axes, and on one scale also as a scope would show them
        assert_eq!((fig.style, a.right, b.right), (Style::Plot, false, false));
        assert_eq!((a.per_div, a.offset, a.visible), (b.per_div, b.offset, b.visible));
        assert_eq!((a.per_div, fig.x_per_div), (0.2, 100e-6));
    }

    #[test]
    fn a_simulation_saved_later_lines_up_with_the_record() {
        // the record: a 1 kHz sine around its trigger; the simulation: the same from 10 ms to 13 ms
        let mut fig = sine_figure();
        let x: Vec<f64> = (0..1500).map(|i| 10e-3 + i as f64 * 2e-6).collect();
        let y: Vec<f64> = x.iter().map(|t| 2.0 * (t * 2.0 * std::f64::consts::PI * 1e3).sin()).collect();
        let sim = from_columns(&["Time (s)".to_string(), "V(out) (V)".to_string()], &[x, y], "").unwrap();
        add_traces(&mut fig, sim, "sim", true).unwrap();
        let (d, j) = align_shift(&fig, 2, 2..3).unwrap();
        assert_eq!(j, 0, "lines up with CH1, the sine");
        // a whole number of periods back, so the sim covers the record
        let periods = d / 1e-3;
        assert!((periods - periods.round()).abs() < 0.01 && (-12.5..=-9.5).contains(&periods), "{d}");
        fig.traces[2].shift_to(d);
        for x in [-0.4e-3, 0.1e-3, 0.3e-3] {
            let (a, b) = (fig.traces[0].value_at(x).unwrap(), fig.traces[2].value_at(x).unwrap());
            assert!((a - b).abs() < 0.02, "{x}: {a} {b}");
        }
    }

    #[test]
    fn print_sizes_in_points() {
        // 1600 px across 16 cm: a 15 px label is 1.5 mm, 4.25 pt
        let page = Page { width: 1600, height: 900, text: 1.0, print_cm: 16.0 };
        let (tick, title) = page.points();
        assert!((tick - 4.252).abs() < 0.01 && (title - 2.0 * tick).abs() < 1e-4, "{tick} {title}");
        // twice the text: labels twice as large, the title half as much more
        let (tick2, title2) = Page { text: 2.0, ..page }.points();
        assert!((tick2 - 2.0 * tick).abs() < 1e-4 && (title2 - 1.5 * title).abs() < 1e-4, "{tick2} {title2}");
        // the same labels in points on any page
        for (width, height, print_cm) in [(1600, 900, 16.0), (1500, 1000, 16.0), (1000, 750, 8.5), (1200, 1200, 12.0), (1800, 900, 16.0)] {
            let p = Page { width, height, print_cm, ..page }.with_points(6.0);
            assert!((p.points().0 - 6.0).abs() < 1e-3, "{p:?}: {:?}", p.points());
            assert!((1.0..=TEXT_MAX).contains(&p.text), "{p:?}");
        }
        // a note's text, there and back
        let p = page.with_points(6.0);
        assert!((p.note_points(18.0) / 6.0 - 1.111).abs() < 0.01, "{}", p.note_points(18.0));
        assert!((p.note_size(p.note_points(18.0)) - 18.0).abs() < 1e-3);
        // as far as the text sizes go
        let (lo, hi) = page.point_range();
        assert_eq!(page.with_points(99.0).points().0, hi);
        assert_eq!(page.with_points(0.0).points().0, lo);
    }

    /// A figure with everything on it: ten measurements with statistics, two cursors, four
    /// settings; and the same as a plot with a right axis, without the table.
    fn busy_figures() -> [Figure; 3] {
        let mut full = sine_figure();
        full.title = "RC low-pass: response to a 1 kHz square wave".into();
        full.subtitle = "R = 1.2 kΩ, C = 100 nF".into();
        full.source = "DSO2D15  ·  2026-01-01 12:00".into();
        for (i, name) in
            ["Frequency CH1", "Peak-peak CH1", "RMS CH1", "Rise time CH1", "Overshoot CH1", "Frequency CH2", "Peak-peak CH2", "+Duty CH2", "Phase CH1→CH2", "Mean CH2"]
                .iter()
                .enumerate()
        {
            let stats = vec!["1.000kHz".to_string(), "0.999kHz".to_string(), "1.001kHz".to_string()];
            full.table.push(Row { name: (*name).into(), value: format!("{}.000kHz", i + 1), stats, role: Some(Role::Ch1), ..Row::default() });
        }
        for at in [-0.5e-3, 0.2e-3] {
            full.cursors.push(Cursor { axis: CursorAxis::X, at, ..Cursor::default() });
        }
        for (tag, text) in [("1", "1V/div  DC  10x"), ("2", "2V/div  DC  10x"), ("H", "200µs/div  1.25MSa/s  3.9Kpt"), ("T", "CH2 ↑ 1.6V  Auto")] {
            full.info.push(Info { tag: tag.into(), text: text.into(), role: None });
        }
        let mut plain = Figure { table: Vec::new(), cursors: Vec::new(), ..full.clone() };
        plain.style = Style::Plot;
        (plain.x_label, plain.y_label) = ("Time".into(), "Voltage".into());
        plain.fit();
        let mut two = Figure { cursors: full.cursors.clone(), right_label: "Phase".into(), right_unit: "°".into(), ..plain.clone() };
        two.set_right(1, true);
        two.fit();
        [full, plain, two]
    }

    /// What is wrong with a drawn page: texts off the page or on one another outside the plot,
    /// boxes on one another, a plot gone flat.
    fn page_faults(s: &Scene) -> Vec<String> {
        let mut wrong = Vec::new();
        let page = s.frame.canvas;
        // the texts outside the plot, as boxes a little inside the letters' own
        let texts: Vec<(&str, Bx)> = s
            .prims
            .iter()
            .filter_map(|p| if let Prim::Text(t) = p { (!t.vertical).then_some(t) } else { None })
            .map(|t| {
                let w = fonts::width(&t.text, t.size, t.font);
                let x0 = match t.anchor {
                    Anchor::Start => t.at[0],
                    Anchor::Middle => t.at[0] - w / 2.0,
                    Anchor::End => t.at[0] - w,
                };
                (t.text.as_str(), Bx::new(x0 + 0.5, t.at[1] - 0.68 * t.size, x0 + w - 0.5, t.at[1] + 0.05 * t.size))
            })
            .filter(|(_, b)| overlap(*b, s.frame.plot) <= 0.0)
            .collect();
        for (i, (a, ab)) in texts.iter().enumerate() {
            if ab.x0 < 0.0 || ab.x1 > page.x1 || ab.y0 < 0.0 || ab.y1 > page.y1 {
                wrong.push(format!("{a:?} off the page"));
            }
            wrong.extend(texts[i + 1..].iter().filter(|(_, bb)| overlap(*ab, *bb) > 0.0).map(|(b, _)| format!("{a:?} on {b:?}")));
        }
        let boxes: Vec<&Hit> = s.hits.iter().filter(|h| matches!(h.item, Item::Legend | Item::Readout | Item::Table)).collect();
        for (i, a) in boxes.iter().enumerate() {
            if a.bx.x0 < -0.5 || a.bx.x1 > page.x1 + 0.5 || a.bx.y0 < -0.5 || a.bx.y1 > page.y1 + 0.5 {
                wrong.push(format!("{:?} off the page", a.item));
            }
            wrong.extend(boxes[i + 1..].iter().filter(|b| overlap(a.bx, b.bx) > 1.0).map(|b| format!("{:?} on {:?}", a.item, b.item)));
        }
        if s.frame.plot.h() < 0.12 * page.h() {
            wrong.push(format!("the plot is {:.0} high", s.frame.plot.h()));
        }
        if s.frame.plot.w() < 0.12 * page.w() {
            wrong.push(format!("the plot is {:.0} wide", s.frame.plot.w()));
        }
        wrong
    }

    #[test]
    fn no_page_lets_its_texts_touch() {
        let looks = [Look::light(), Look { hantek: true, band_style: BandStyle::Hantek, ..Look::light() }];
        let mut wrong: Vec<String> = Vec::new();
        let mut check = |fig: &Figure, look: &Look| {
            let what = format!(
                "{}x{} at {}, {:?}{}, table {:?}, legend {:?}, read-out {:?}{}",
                fig.width,
                fig.height,
                fig.text,
                fig.style,
                if fig.has_right() { " right" } else { "" },
                fig.table_place,
                fig.legend,
                fig.readout,
                if look.hantek { ", hantek" } else { "" }
            );
            wrong.extend(page_faults(&render(fig, look)).into_iter().map(|w| format!("{what}: {w}")));
        };
        let figs = busy_figures();
        let pages = [(1600, 900), (1500, 1000), (1600, 1200), (1800, 900), (1200, 900), (1200, 1200), (1000, 750), (1920, 1080), (700, 500), (900, 400), (600, 900)];
        for (width, height) in pages {
            for text in [0.6, 1.0, 1.4, 1.9, 2.4, 2.7, TEXT_MAX] {
                for (fig, look) in figs.iter().flat_map(|f| looks.iter().map(move |l| (f, l))) {
                    check(&Figure { width, height, text, ..fig.clone() }, look);
                }
            }
        }
        // the boxes where they were put by hand
        let places = [Place::Auto, Place::Right, Place::Below, Place::TopLeft, Place::TopRight, Place::BottomLeft];
        for (width, height) in [(1600, 900), (1000, 750), (1200, 1200)] {
            for text in [1.0, 1.4, 2.2] {
                for i in 0..places.len().pow(3) {
                    let of = |n: usize| places[i / places.len().pow(n as u32) % places.len()];
                    let (table_place, legend, readout) = (of(0), of(1), of(2));
                    check(&Figure { width, height, text, table_place, legend, readout, ..figs[0].clone() }, &looks[0]);
                }
            }
        }
        wrong.dedup();
        assert!(wrong.is_empty(), "{} places:\n{}", wrong.len(), wrong.join("\n"));
    }

    #[test]
    fn labels_make_way_for_the_boxes() {
        // dots all over the plot and two cursors, with the legend and the read-out in corners
        let mut fig = sine_figure();
        for i in 0..6 {
            fig.dots.push(Dot { trace: i % 2, x: -0.9e-3 + i as f64 * 0.35e-3, label: true, ..Dot::default() });
        }
        for at in [-0.85e-3, 0.8e-3] {
            fig.cursors.push(Cursor { axis: CursorAxis::X, at, ..Cursor::default() });
        }
        for (legend, readout) in
            [(Place::TopRight, Place::TopLeft), (Place::BottomLeft, Place::TopLeft), (Place::TopLeft, Place::BottomRight), (Place::Auto, Place::Auto)]
        {
            for text in [1.0, 1.4] {
                let s = render(&Figure { legend, readout, text, ..fig.clone() }, &Look::light());
                let boxes: Vec<Bx> =
                    s.hits.iter().filter(|h| matches!(h.item, Item::Legend | Item::Readout) && overlap(h.bx, s.frame.plot) > 0.0).map(|h| h.bx).collect();
                let labels: Vec<Bx> = s.hits.iter().filter(|h| matches!(h.item, Item::DotLabel(_))).map(|h| h.bx).collect();
                let dots: Vec<Bx> = s.hits.iter().filter(|h| matches!(h.item, Item::Dot(_))).map(|h| h.bx.expand(-3.0 * s.frame.k)).collect();
                assert_eq!((labels.len(), dots.len()), (6, 6));
                for (i, b) in labels.iter().enumerate() {
                    let what = format!("{legend:?} {readout:?} at {text}: label {i}");
                    assert!(boxes.iter().all(|o| overlap(*o, *b) <= 0.0), "{what} under a box");
                    assert!(dots.iter().all(|o| overlap(*o, *b) <= 0.0), "{what} over a dot");
                    assert!(labels[..i].iter().all(|o| overlap(*o, *b) <= 0.0), "{what} over another");
                    let p = s.frame.plot;
                    assert!(b.x0 >= p.x0 && b.x1 <= p.x1 && b.y0 >= p.y0 && b.y1 <= p.y1, "{what} off the plot");
                }
                for h in s.hits.iter().filter(|h| matches!(h.item, Item::Cursor(_)) && h.bx.h() < 40.0) {
                    assert!(boxes.iter().all(|o| overlap(*o, h.bx) <= 0.0), "{legend:?} {readout:?} at {text}: {:?} under a box", h.item);
                }
            }
        }
    }

    #[test]
    fn dot_labels_keep_off_the_traces() {
        let look = Look::light();
        let mut fig = sine_figure();
        fig.traces.truncate(1);
        let (x0, x1) = (fig.view.x0, fig.view.x1);
        let label = |fig: &Figure| {
            let s = render(fig, &look);
            let at = |item: Item| s.hits.iter().find(|h| h.item == item).map(|h| h.bx);
            (at(Item::Dot(0)), at(Item::DotLabel(0)), s)
        };
        // along the whole trace: on a slope, a crest and a trough the label hides none of it
        for i in 1..40 {
            fig.dots = vec![Dot { trace: 0, x: x0 + (x1 - x0) * i as f64 / 40.0, label: true, ..Dot::default() }];
            let (Some(_), Some(b), s) = label(&fig) else { panic!("dot {i} has no label") };
            let t = &fig.traces[0];
            let hidden = trace_points(t, x0, x1, 2000, false).iter().filter(|(x, v)| b.contains(s.frame.at([*x, t.y_of(fig.style, *v)]))).count();
            assert_eq!(hidden, 0, "dot {i}");
        }
        // the name, the value and the time, inside the label
        fig.dots[0].name = "Vmax".into();
        let (_, b, s) = label(&fig);
        let b = b.unwrap();
        let texts: Vec<&str> = s.prims.iter().filter_map(|p| if let Prim::Text(t) = p { b.contains(t.at).then_some(t.text.as_str()) } else { None }).collect();
        assert_eq!(texts.len(), 3, "{texts:?}");
        assert_eq!(texts[0], "Vmax");
        // put by hand it stays where it was put, from the dot and in proportion to the text
        fig.dots[0] = Dot { trace: 0, x: 0.0, label: true, offset: Some([90.0, 70.0]), ..Dot::default() };
        for text in [1.0, 1.5] {
            fig.text = text;
            let (dot, b, s) = label(&fig);
            let (c, d) = (b.unwrap().center(), dot.unwrap().center());
            let k = s.frame.k;
            assert!((c[0] - d[0] - 90.0 * k).abs() < 0.01 && (c[1] - d[1] - 70.0 * k).abs() < 0.01, "{c:?} from {d:?} at {k}");
        }
        // but never off the plot
        fig.dots[0].offset = Some([9e3, -9e3]);
        let (_, b, s) = label(&fig);
        let (b, p) = (b.unwrap(), s.frame.plot);
        assert!(b.x1 <= p.x1 && b.y0 >= p.y0, "{b:?} on {p:?}");
        // and no label is left of a dot that zooming has left outside
        fig.view.x0 = 0.1e-3;
        let (dot, b, _) = label(&fig);
        assert!(dot.is_none() && b.is_none());
    }

    #[test]
    fn flags_tell_the_traces_apart() {
        let data = Arc::new(Samples { x: vec![0.0, 1.0], y: vec![0.0, 1.0] });
        let named = |names: &[(&str, Role)]| {
            let traces = names.iter().map(|(n, role)| Trace { name: n.to_string(), role: *role, data: data.clone(), ..Trace::default() }).collect();
            flag_tags(&Figure { traces, style: Style::Scope, ..Figure::default() })
        };
        assert_eq!(named(&[("CH1", Role::Ch1), ("V_out", Role::Ch2), ("Sim", Role::Other(0)), ("a*b", Role::Math)]), ["1", "2", "S", "M"]);
        // the same letter twice says nothing: numbers that no other flag has
        assert_eq!(named(&[("V_out", Role::Other(0)), ("V_in", Role::Other(1))]), ["1", "2"]);
        assert_eq!(named(&[("V_out", Role::Other(0)), ("CH1", Role::Ch1), ("v_in", Role::Other(1)), ("I", Role::Other(2))]), ["2", "1", "3", "I"]);
        // the curve over a trace has the flag and the scale of that one
        let mut fig = Figure { style: Style::Scope, ..Figure::default() };
        fig.traces.push(Trace { name: "V_out".into(), role: Role::Other(0), per_div: 0.5, data: data.clone(), ..Trace::default() });
        fig.traces.push(Trace { name: "V theory".into(), calc: Some(Box::default()), ..fig.traces[0].clone() });
        assert_eq!(flag_tags(&fig)[0], "V");
        let said = |fig: &Figure| legend_entries(fig, &Look::light()).into_iter().map(|e| e.0).collect::<Vec<_>>();
        assert_eq!(said(&fig), ["V_out  500\u{202f}mV/div", "V theory"]);
        fig.traces[1].per_div = 1.0;
        assert_eq!(said(&fig)[1], "V theory  1\u{202f}V/div");
    }

    #[test]
    fn cursor_flags_keep_clear_of_the_traces() {
        // a square wave high at the top of the plot, a sine through its middle
        let mut fig = sine_figure();
        fig.traces[1].offset = 0.0;
        let high = Arc::new(Samples { x: fig.traces[1].data.x.clone(), y: vec![3.95 * fig.traces[1].per_div; fig.traces[1].data.x.len()] });
        for at in [-0.3e-3, 0.1e-3] {
            fig.cursors.push(Cursor { axis: CursorAxis::X, at, ..Cursor::default() });
        }
        let flags = |fig: &Figure| {
            let s = render(fig, &Look::light());
            let plot = s.frame.plot;
            let tags: Vec<f32> = s.prims.iter().filter_map(|p| if let Prim::Text(t) = p { (t.text == "A" || t.text == "B").then_some(t.at[1]) } else { None }).collect();
            assert_eq!(tags.len(), 2);
            tags.iter().map(|y| (y - plot.y0) / plot.h()).collect::<Vec<_>>()
        };
        // free at the top: there, side by side
        let y = flags(&fig);
        assert!(y[0] < 0.1 && y[0] == y[1], "{y:?}");
        // a trace along the top edge: both at the bottom
        fig.traces[1].data = high;
        let y = flags(&fig);
        assert!(y[0] > 0.9 && y[0] == y[1], "{y:?}");
        // traces along both edges: in between
        let mut low = fig.traces[1].clone();
        low.data = Arc::new(Samples { x: low.data.x.clone(), y: vec![-3.95 * low.per_div; low.data.x.len()] });
        fig.traces.push(low);
        let y = flags(&fig);
        assert!(y.iter().all(|y| (0.02..0.95).contains(y)), "{y:?}");
    }

    /// Two square waves that fill the screen from side to side, with the scope's settings.
    fn full_screen() -> Figure {
        let x: Vec<f64> = (0..4000).map(|i| -2e-3 + i as f64 * 1e-6).collect();
        let square = |low: f64| -> Vec<f64> { x.iter().map(|t| if (t * 2e3).rem_euclid(1.0) < 0.5 { 3.8 + low } else { low }).collect() };
        let mut fig = Figure { x_per_div: 500e-6, ..Figure::default() };
        for (i, (role, offset)) in [(Role::Ch1, -3.9), (Role::Ch2, 0.1)].into_iter().enumerate() {
            fig.traces.push(Trace {
                name: format!("CH{}", i + 1),
                role,
                per_div: 1.0,
                offset,
                data: Arc::new(Samples { x: x.clone(), y: square(0.0) }),
                ..Trace::default()
            });
            fig.info.push(Info { tag: format!("{}", i + 1), text: "1V/div  DC  10x".into(), role: Some(role) });
        }
        fig.info.push(Info { tag: "H".into(), text: "500µs/div  1MSa/s  4Kpt".into(), role: None });
        fig.fit();
        fig
    }

    #[test]
    fn the_settings_line_tells_the_traces_apart_where_no_corner_is_free() {
        let look = Look::light();
        let legend = |s: &Scene| s.hits.iter().find(|h| h.item == Item::Legend).map(|h| h.bx);
        let mut fig = full_screen();
        let s = render(&fig, &look);
        // no box over the traces, and no row that says it again
        assert!(legend(&s).unwrap().y0 > s.frame.plot.y1);
        let t = texts(&s);
        // (the 1 and the 2 are on the flags beside the plot)
        assert!(["CH1", "CH2", "1", "2"].iter().all(|w| t.iter().filter(|t| t == w).count() == 1), "{t:?}");
        assert_eq!(t.iter().filter(|t| t.contains("1 V/div")).count(), 2, "{t:?}");
        // with a name of its own the number stays, for the flag beside the plot
        fig.traces[1].name = "V_out".into();
        let t = texts(&render(&fig, &look));
        assert!(t.iter().any(|t| t == "V_out  1 V/div  DC  10x"), "{t:?}");
        // a trace the line does not have: a row under the plot
        let mut third = fig.traces[0].clone();
        (third.name, third.role) = ("Simulated".into(), Role::Other(0));
        fig.traces.push(third);
        let s = render(&fig, &look);
        assert!(legend(&s).unwrap().y0 > s.frame.plot.y1);
        assert!(texts(&s).iter().any(|t| t.starts_with("Simulated")) && texts(&s).contains(&"1".into()));
        // put in a corner by hand, it stays there
        fig.legend = Place::TopRight;
        let s = render(&fig, &look);
        assert!(s.frame.plot.contains(legend(&s).unwrap().center()));
        // and in an empty corner it goes by itself
        let mut fig = sine_figure();
        fig.info = full_screen().info;
        let s = render(&fig, &look);
        assert!(s.frame.plot.contains(legend(&s).unwrap().center()));
        assert!(texts(&s).contains(&"1".into()));
    }

    #[test]
    fn a_readout_under_the_plot_leaves_it_its_width() {
        // traces that leave no corner free
        let x: Vec<f64> = (0..2000).map(|i| i as f64 * 1e-6).collect();
        let wave = |hz: f64, a: f64| x.iter().map(|t| a * (t * hz * std::f64::consts::TAU).sin()).collect::<Vec<_>>();
        let mut fig = Figure { style: Style::Plot, x_per_div: 200e-6, ..Figure::default() };
        for (name, y) in [("V_in", wave(20e3, 3.0)), ("V_out", wave(1e3, 3.3))] {
            fig.traces.push(Trace { name: name.into(), data: Arc::new(Samples { x: x.clone(), y }), ..Trace::default() });
        }
        fig.fit();
        let look = Look::light();
        let readout = |s: &Scene| s.hits.iter().find(|h| h.item == Item::Readout).map(|h| h.bx);
        let alone = render(&fig, &look).frame.plot;
        for at in [2e-4, 9e-4] {
            fig.cursors.push(Cursor { axis: CursorAxis::X, at, ..Cursor::default() });
        }
        let s = render(&fig, &look);
        let b = readout(&s).unwrap();
        assert!(b.y0 > s.frame.plot.y1 && s.frame.plot.w() > 0.97 * alone.w() && s.frame.plot.h() > 0.8 * alone.h(), "{:?} {b:?}", s.frame.plot);
        assert!((b.center()[0] - s.frame.plot.center()[0]).abs() < 1.0);
        // where the cursors are at the left, what lies between them beside it
        let at = |start: &str| s.prims.iter().find_map(|p| if let Prim::Text(t) = p { t.text.starts_with(start).then_some(t.at) } else { None }).unwrap();
        assert!(at("t_A =")[1] == at("Δt =")[1] && at("t_B =")[1] == at("1/Δt =")[1] && at("Δt =")[0] > at("t_A =")[0] + 200.0);
        // by hand it goes there as well, and with levels on one row or, where that is too wide,
        // with these on a line of their own under it
        let mut fig = sine_figure();
        fig.readout = Place::Below;
        for (axis, at) in [(CursorAxis::X, 0.0), (CursorAxis::X, 5e-4), (CursorAxis::Y, 1.0), (CursorAxis::Y, 2.0)] {
            fig.cursors.push(Cursor { axis, at, ..Cursor::default() });
        }
        for look in [look, Look { hantek: true, band_style: BandStyle::Hantek, ..Look::light() }] {
            let high = [1.0, 2.4].map(|text| {
                let s = render(&Figure { text, ..fig.clone() }, &look);
                let b = readout(&s).unwrap();
                assert!(b.y0 > s.frame.plot.y1 && b.x0 >= 0.0 && b.x1 <= fig.width as f32, "{b:?}");
                b.h() / s.frame.k
            });
            assert!(high[0] < 60.0 && high[1] > high[0] + 20.0 && high[1] < 90.0, "{high:?}");
        }
    }

    #[test]
    fn a_readout_closes_up_rather_than_take_room_from_the_plot() {
        let mut fig = sine_figure();
        for at in [0.0, 0.5e-3] {
            fig.cursors.push(Cursor { axis: CursorAxis::X, at, ..Cursor::default() });
        }
        let look = Look::light();
        // in columns or closed up, and in the plot or beside it, for growing text
        let mut seen: Vec<(bool, bool)> = Vec::new();
        for t in 20..=53 {
            fig.text = t as f32 * 0.05;
            let s = render(&fig, &look);
            let lines: Vec<String> = texts(&s).into_iter().filter(|t| t.starts_with("t_A =") || t.starts_with("t_B =")).collect();
            let inside = s.frame.plot.contains(s.hits.iter().find(|h| h.item == Item::Readout).unwrap().bx.center());
            // (in columns the names are texts of their own)
            let alone = |l: &String| l.ends_with('=');
            let in_columns = lines.iter().all(alone);
            assert!(lines.len() == 2 && (in_columns || !lines.iter().any(alone)), "{lines:?}");
            seen.push((in_columns, inside));
        }
        seen.dedup();
        // the columns close up before the box leaves its corner for a place that costs the plot width
        assert_eq!(seen[..2], [(true, true), (false, true)], "{seen:?}");
    }

    #[test]
    fn symbols_keep_their_case_and_words_begin_with_a_capital() {
        let names = ["gain", "input_level", "v_out", "i_c1", "t", "u1", "x_per_div", "V_out", "Time"];
        assert_eq!(names.map(label_case), ["Gain", "Input level", "v_out", "i_c1", "t", "u1", "X per div", "V_out", "Time"]);
    }

    #[test]
    fn far_decades_are_powers_of_ten() {
        assert_eq!(
            ["1e-9", "2e6", "-1e-6", "-5e5", "0.01", "1e", "eel"].map(|t| power_of_ten(t.into())),
            ["10^{-9}", "2\u{b7}10^{6}", "-10^{-6}", "-5\u{b7}10^{5}", "0.01", "1e", "eel"]
        );
        // a ratio over many decades, on an axis without a unit
        let x: Vec<f64> = (1..200).map(|i| i as f64).collect();
        let y = x.iter().map(|x| 10f64.powf(-x / 20.0)).collect();
        let mut fig = Figure { style: Style::Plot, y_label: "Ratio".into(), y_unit: String::new(), ..Figure::default() };
        fig.traces.push(Trace { data: Arc::new(Samples { x, y }), unit: String::new(), ..Trace::default() });
        fig.set_log(false, true, false);
        fig.fit();
        let t = texts(&render(&fig, &Look::light()));
        assert!(t.contains(&"10^{\u{2212}8}".into()) && !t.iter().any(|t| t.contains("1e")), "{t:?}");
    }

    #[test]
    fn a_time_axis_ends_at_the_round_time_a_sample_away() {
        let record = |x: Vec<f64>| {
            let y = x.iter().map(|t| t * 1e3).collect();
            let mut fig = Figure { style: Style::Plot, x_unit: "s".into(), ..Figure::default() };
            fig.traces.push(Trace { data: Arc::new(Samples { x, y }), ..Trace::default() });
            fig.fit();
            fig
        };
        // 0 to 2.998 ms: up to 3 ms, with its label
        let fig = record((0..1500).map(|i| i as f64 * 2e-6).collect());
        assert!(fig.view.x0 == 0.0 && (fig.view.x1 - 3e-3).abs() < 1e-12, "{:?}", fig.view);
        assert!(texts(&render(&fig, &Look::light())).iter().any(|t| t == "3" || t == "3.0"));
        // one that ends elsewhere ends there
        let fig = record((0..1450).map(|i| i as f64 * 2e-6).collect());
        assert_eq!(fig.view.x1, 1449.0 * 2e-6);
    }

    #[test]
    fn the_settings_line_goes_with_the_grid() {
        let look = Look::light();
        let mut fig = full_screen();
        let has = |fig: &Figure, text: &str| texts(&render(fig, &look)).iter().any(|t| t.contains(text));
        assert!(has(&fig, "500 µs/div  1 MSa/s"));
        // zoomed in, a division is what the grid has it to be
        (fig.view.x0, fig.view.x1) = (-0.6e-3, 0.6e-3);
        assert!(has(&fig, "100 µs/div  1 MSa/s") && !has(&fig, "500 µs/div"));
        fig.traces[1].per_div = 2.0;
        assert!(has(&fig, "1 V/div  DC") && has(&fig, "2 V/div  DC"));
        // a plot's axes have numbers of their own: the scope's settings as they were
        fig.set_style(Style::Plot);
        assert!(has(&fig, "500 µs/div  1 MSa/s") && !has(&fig, "2 V/div"));
    }

    #[test]
    fn an_svg_file_carries_how_wide_it_prints() {
        let fig = Figure { width: 1000, height: 750, ..sine_figure() };
        let scene = render(&fig, &Look::light());
        let head = |s: &str| s.lines().next().unwrap_or_default().to_string();
        for letters in Letters::ALL {
            assert!(head(&svg_printed(&scene, 8.5, letters)).contains(r#"width="8.50cm" height="6.38cm" viewBox="0 0 1000 750""#));
        }
        assert!(head(&svg(&scene)).contains(r#"width="1000" height="750" viewBox="0 0 1000 750""#));
    }

    #[test]
    fn a_trace_moves_along_the_time_axis() {
        let mut fig = sine_figure();
        let t = &mut fig.traces[0];
        let x0 = t.data.x[0];
        t.shift_to(1e-4);
        assert!((t.data.x[0] - (x0 + 1e-4)).abs() < 1e-15 && t.shift == 1e-4);
        t.shift_to(-2e-4);
        assert!((t.data.x[0] - (x0 - 2e-4)).abs() < 1e-15);
        t.shift_to(0.0);
        assert!((t.data.x[0] - x0).abs() < 1e-15 && t.shift == 0.0);
        // the other trace stays where it was
        assert_eq!(fig.traces[1].data.x[0], x0);
    }

    #[test]
    fn large_text_keeps_the_boxes_apart() {
        // a busy figure: a table with statistics, two cursors, a dot, notes and the settings line
        let mut fig = sine_figure();
        fig.title = "RC low-pass: response to a 1 kHz square wave".into();
        fig.subtitle = "R = 1.2 kΩ, C = 100 nF".into();
        for (i, name) in ["Frequency CH1", "Peak-peak CH1", "RMS CH1", "Rise time CH1", "Frequency CH2", "Peak-peak CH2", "+Duty CH2", "Phase CH1→CH2"].iter().enumerate()
        {
            let stats = vec!["1.000kHz".to_string(), "0.999kHz".to_string(), "1.001kHz".to_string()];
            fig.table.push(Row {
                name: (*name).into(),
                value: format!("{}.000kHz", i + 1),
                stats,
                role: Some(if i < 4 { Role::Ch1 } else { Role::Ch2 }),
                ..Row::default()
            });
        }
        fig.cursors.push(Cursor { axis: CursorAxis::X, at: -0.5e-3, ..Cursor::default() });
        fig.cursors.push(Cursor { axis: CursorAxis::X, at: 0.2e-3, ..Cursor::default() });
        fig.dots.push(Dot { trace: 0, x: 0.25e-3, label: true, ..Dot::default() });
        fig.notes.push(Note { kind: NoteKind::Arrow, a: [-0.5e-3, -3.0], b: [0.25e-3, 3.0], text: "63 % of the step".into(), ..Note::default() });
        for (tag, text) in [("1", "1V/div DC 10x"), ("2", "2V/div DC 10x"), ("H", "200µs/div 1.25MSa/s 3.9Kpt"), ("T", "CH2 ↑ 1.6V Auto")] {
            fig.info.push(Info { tag: tag.into(), text: text.into(), role: None });
        }
        let hantek = Look { hantek: true, band_style: BandStyle::Hantek, ..Look::light() };
        let boxes =
            |s: &Scene| -> Vec<(Item, Bx)> { s.hits.iter().filter(|h| matches!(h.item, Item::Table | Item::Readout | Item::Legend)).map(|h| (h.item, h.bx)).collect() };
        for (w, h, text, look) in [
            (1600, 900, 1.0, Look::light()),
            (1600, 900, 1.6, Look::light()),
            (1600, 900, 2.0, Look::light()),
            (1000, 750, 1.7, Look::light()),
            (1200, 900, 1.35, hantek.clone()),
            (1600, 900, 2.0, hantek.clone()),
        ] {
            (fig.width, fig.height, fig.text) = (w, h, text);
            let s = render(&fig, &look);
            let found = boxes(&s);
            assert!(found.iter().any(|b| b.0 == Item::Table) && found.iter().any(|b| b.0 == Item::Readout), "{w}x{h} at {text}: {found:?}");
            // no two boxes on each other, all of them on the page and above the signature
            let footer = (FOOTER_H * (w.min(h * 16 / 9) as f32 / 1600.0) * head_text(text)).round();
            for (i, (a, ab)) in found.iter().enumerate() {
                assert!(ab.x0 >= 0.0 && ab.x1 <= w as f32 && ab.y0 >= 0.0 && ab.y1 <= h as f32 - footer, "{w}x{h} at {text}: {a:?} {ab:?} off the page");
                for (b, bb) in &found[i + 1..] {
                    assert!(overlap(*ab, *bb) <= 0.0, "{w}x{h} at {text}: {a:?} {ab:?} on {b:?} {bb:?}");
                }
            }
            // the line of settings under everything else
            let settings = look.number("200µs/div 1.25MSa/s 3.9Kpt".into());
            let info_top = s
                .prims
                .iter()
                .filter_map(|p| {
                    if let Prim::Text(t) = p
                        && t.text == settings
                    {
                        Some(t.at[1] - t.size)
                    } else {
                        None
                    }
                })
                .next()
                .expect("settings line");
            for (a, ab) in &found {
                let inside = s.frame.plot.contains(ab.center());
                assert!(inside || ab.y1 <= info_top, "{w}x{h} at {text}: {a:?} {ab:?} over the settings line at {info_top}");
            }
            // and a plot that is still the figure's largest part
            let p = s.frame.plot;
            assert!(p.h() > 0.25 * h as f32 && p.w() > 0.4 * w as f32, "{w}x{h} at {text}: plot {p:?}");
        }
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
