//! The figure editor: the record on the screen (or data from a file) laid out for a report,
//! with a title, cursors, tracking dots, notes and arrows, the legend, the cursor read-out and
//! the measurement table. The page is drawn exactly as it is saved (PNG, SVG, PDF), in the
//! colours of the theme, and keeps as a `.husbbfig` file to edit again later.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontId, Key, Layout, Mesh, PointerButton, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2,
    vec2,
};
use serde::{Deserialize, Serialize};

use husbb::card::Card;
use husbb::chart;
use husbb::figure::{
    self, Anchor, BandStyle, Bx, Cursor, CursorAxis, Curve, Dot, Face, Figure, Grid, Info, Item, Letters, LineStyle, Look, Marker, Note, NoteKind, Origin, Page, Place,
    Prim, Rgba, Role, Row, Samples, Scene, Span, Style, Trace, Units, View,
};
use husbb::measure::{parse_si, si, step_125, typeset};
use husbb::scope::Slope;

use super::analysis::{Derived, MeasItem, MeasKind, Source, format_sig, format_value};
use super::icons::{self, Icon};
use super::screen::{Area, CursorMode, points_label};
use super::theme::{self, ThemeId};
use super::{Back, HusbbApp, MODEL, ViewMode, brand, graph, symbols, widgets};
use husbb::fit::Model;

mod curves;
mod defaults;
mod harmonics;
mod phasors;
mod sheet;
mod table;
pub use table::take_auto;
mod update;
pub use curves::auto as curve_auto;
pub use sheet::{auto as sheet_auto, open_page};
pub use update::{Fresh, from_file as update_from, harmonics_of, spectra, takes};

// --- settings ----------------------------------------------------------------------------------

/// What a new figure starts with (Settings).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FigurePrefs {
    /// How the record on the screen is drawn: as the scope does, or as a plot.
    pub style: Style,
    /// The HUSBB band along the top.
    pub header: bool,
    /// The author and the GitHub link along the bottom.
    pub footer: bool,
    pub width: u32,
    pub height: u32,
    /// Text size factor.
    pub text: f32,
    /// How wide figures print, in centimetres; 0 in settings from before there was one (see
    /// [`FigurePrefs::page`]).
    #[serde(default = "no_print_width")]
    pub print_cm: f32,
    /// PNG export: image pixels per figure pixel.
    pub scale: f32,
    /// SVG export: text as shapes, or as text.
    pub letters: Letters,
    pub table: bool,
    /// Where the table goes when there is one.
    pub table_at: Place,
    pub table_stats: bool,
    pub info: bool,
    pub legend: Place,
    pub readout: Place,
    pub grid: Grid,
    /// Theme key; empty follows the app.
    pub theme: String,
    /// Black ink on white in place of the theme's colours.
    pub mono: bool,
    /// How traces are drawn between their samples, and the smoothing width in samples.
    pub curve: Curve,
    pub smooth: f32,
    /// The typeface of new figures.
    pub face: Face,
    /// Where the axes of the plot style have their unit.
    pub units: Units,
}

fn no_print_width() -> f32 {
    0.0
}

impl Default for FigurePrefs {
    fn default() -> Self {
        let page = PRESETS[0].page();
        Self {
            style: Style::Scope,
            header: true,
            footer: true,
            width: page.width,
            height: page.height,
            text: page.text,
            print_cm: page.print_cm,
            scale: 2.0,
            letters: Letters::Shapes,
            table: true,
            table_at: Place::Right,
            table_stats: true,
            info: true,
            legend: Place::Auto,
            readout: Place::Auto,
            grid: Grid::Dotted,
            theme: String::new(),
            mono: false,
            curve: Curve::Lines,
            smooth: 6.0,
            face: Face::Sans,
            units: Units::Title,
        }
    }
}

/// A page offered: its size in pixels at 1x, how wide it prints, and its axis labels in points
/// there.
pub struct Preset {
    pub width: u32,
    pub height: u32,
    pub cm: f32,
    pub points: f32,
    pub label: &'static str,
}

impl Preset {
    const fn new(width: u32, height: u32, cm: f32, points: f32, label: &'static str) -> Self {
        Self { width, height, cm, points, label }
    }

    pub fn page(&self) -> Page {
        Page { width: self.width, height: self.height, text: 1.0, print_cm: self.cm }.with_points(self.points)
    }

    /// Its name and how wide it prints.
    fn title(&self) -> String {
        format!("{}, {} cm", self.label, self.cm)
    }

    fn is_slide(&self) -> bool {
        self.cm > 30.0
    }
}

/// Axis labels in a report: on a figure across the page, a good half of its text of 11 or 12 pt;
/// on a smaller one, the least that reads well.
const PAGE_PT: f32 = 7.0;
const PRINT_PT: f32 = 6.0;
/// Below this, labels are hard to read on paper.
const SMALL_PT: f32 = 5.0;

/// The pages offered: across the text of an A4 page, a smaller figure, a column of a paper (or
/// two figures side by side), and a slide, which is read from afar.
pub const PRESETS: [Preset; 8] = [
    Preset::new(1600, 900, 16.0, PAGE_PT, "Page width 16:9"),
    Preset::new(1500, 1000, 16.0, PAGE_PT, "Page width 3:2"),
    Preset::new(1600, 1200, 16.0, PAGE_PT, "Page width 4:3"),
    Preset::new(1800, 900, 16.0, PAGE_PT, "Page width 2:1"),
    Preset::new(1200, 900, 12.0, PRINT_PT, "Medium 4:3"),
    Preset::new(1200, 1200, 12.0, PRINT_PT, "Medium 1:1"),
    Preset::new(1000, 750, 8.5, PRINT_PT, "Column 4:3"),
    Preset::new(1920, 1080, 33.9, 12.0, "Slide 16:9"),
];

/// The preset of a page's pixels, if it is one.
fn preset_of(width: u32, height: u32) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.width == width && p.height == height)
}

/// `page` on another preset: labels set to a size by hand keep it in points, unless one of the two
/// is a slide, which is read from afar.
pub fn on_preset(page: Page, to: &Preset) -> Page {
    let here = preset_of(page.width, page.height);
    let points = page.points().0;
    let by_hand = here.is_none_or(|p| (points - p.points).abs() > 0.05);
    let alike = here.is_some_and(Preset::is_slide) == to.is_slide();
    if by_hand && alike { to.page().with_points(points) } else { to.page() }
}

/// The pages offered, in a list; the page itself when it is none of them.
pub fn page_combo(ui: &mut Ui, id: &str, page: &mut Page, width: f32) -> bool {
    let is = |p: &Preset| p.width == page.width && p.height == page.height && (p.cm - page.print_cm).abs() < 0.05;
    let mut sel = PRESETS.iter().position(is).unwrap_or(usize::MAX);
    let mut items: Vec<(usize, String)> = PRESETS.iter().enumerate().map(|(i, p)| (i, p.title())).collect();
    if sel == usize::MAX {
        items.push((usize::MAX, format!("{} × {}, {:.1} cm", page.width, page.height, page.print_cm)));
    }
    let picked = widgets::combo(ui, id, &mut sel, width, &items) && sel < PRESETS.len();
    if picked {
        *page = on_preset(*page, &PRESETS[sel]);
    }
    picked
}

/// A control that changes the page's size: the labels keep the points they had when the drag
/// began, wherever the text sizes ran out on the way.
fn keep_points(ui: &mut Ui, page: &mut Page, salt: &str, edit: impl FnOnce(&mut Ui, &mut Page) -> egui::Response) -> bool {
    let id = egui::Id::unique(("keep-points", salt));
    let had = page.points().0;
    let r = edit(ui, page);
    if r.drag_started() {
        ui.data_mut(|d| d.insert_temp(id, had));
    }
    if !r.changed() {
        return false;
    }
    let points = if r.dragged() { ui.data(|d| d.get_temp(id)).unwrap_or(had) } else { had };
    *page = page.with_points(points);
    true
}

/// The page's pixels.
pub fn page_pixels(ui: &mut Ui, page: &mut Page) -> bool {
    keep_points(ui, page, "page-pixels", |ui, page| {
        let a = ui.add(egui::DragValue::new(&mut page.width).range(400..=8000).speed(4.0).suffix(" px"));
        ui.label(RichText::new("×").color(theme::p().muted));
        let b = ui.add(egui::DragValue::new(&mut page.height).range(300..=8000).speed(4.0).suffix(" px"));
        a.union(b)
    })
}

/// How wide the page prints.
pub fn print_width(ui: &mut Ui, page: &mut Page) -> bool {
    keep_points(ui, page, "page-print", |ui, page| {
        ui.add(egui::DragValue::new(&mut page.print_cm).range(3.0..=60.0).speed(0.05).fixed_decimals(1).suffix(" cm wide")).on_hover_text(
            "How wide the figure goes in the report: 16 cm spans the text of an A4 page, 8.5 cm a column.\nExported files carry this size, so Word and LaTeX place the figure at it.",
        )
    })
}

/// The size of the axis labels in print; every other text goes with them.
pub fn label_points(ui: &mut Ui, page: &mut Page) -> bool {
    let (mut pt, title) = page.points();
    let (lo, hi) = page.point_range();
    // in tenths of a point
    let range = (lo * 10.0).ceil() / 10.0..=(hi * 10.0).floor() / 10.0;
    let r = ui.add(slider(&mut pt, range, 0.1).fixed_decimals(1).suffix(" pt")).on_hover_text(format!(
        "The axis labels as printed {:.1} cm wide; the other text goes with them (the title: {title:.1} pt).\n6 to 8 pt reads well in a report.",
        page.print_cm
    ));
    if r.changed() {
        *page = page.with_points(pt);
    }
    r.changed()
}

/// A slider that moves by `step`. A value between two steps (pixels hardly ever come out in whole
/// tenths of a point) stays as it is until the slider is moved: rounded, it would count as changed.
fn slider(value: &mut f32, range: std::ops::RangeInclusive<f32>, step: f64) -> egui::Slider<'_> {
    egui::Slider::new(value, range).step_by(step).clamping(egui::SliderClamping::Edits)
}

/// Says so when the labels print too small to read.
pub fn small_print(ui: &mut Ui, page: &Page) {
    let (pt, _) = page.points();
    if too_small(pt) {
        let text = format!("{pt:.1} pt is hard to read on paper: 6 to 8 pt reads well");
        ui.add(egui::Label::new(RichText::new(text).size(11.5).color(theme::p().warn)).wrap());
    }
}

/// Labels of `pt` points are hard to read on paper.
pub fn too_small(pt: f32) -> bool {
    pt < SMALL_PT - 0.05
}

impl FigurePrefs {
    /// The page of new figures. Settings from before there was a print width take their size's;
    /// the text that size came with then becomes its text now, a size set by hand stays.
    pub fn page(&self) -> Page {
        let page = Page { width: self.width.clamp(400, 8000), height: self.height.clamp(300, 8000), text: self.text, print_cm: self.print_cm };
        if self.print_cm > 0.0 {
            return page;
        }
        let preset = preset_of(self.width, self.height);
        let came_with = match (self.width, self.height) {
            (1200, 900) => 1.35,
            (1000, 750) => 1.7,
            _ => 1.0,
        };
        match preset {
            Some(p) if (self.text - came_with).abs() < 0.01 => p.page(),
            _ => Page { print_cm: preset.map_or(16.0, |p| p.cm), ..page },
        }
    }

    pub fn set_page(&mut self, p: Page) {
        (self.width, self.height, self.text, self.print_cm) = (p.width, p.height, p.text, p.print_cm);
    }

    /// The page of one channel against the other: no wider than 4:3, its labels as large in print.
    pub fn page_xy(&self) -> Page {
        let p = self.page();
        let width = (p.height as f32 * 4.0 / 3.0).min(p.width as f32);
        Page { width: width as u32, print_cm: p.print_cm * width / p.width as f32, ..p }.with_points(p.points().0)
    }

    /// Where the table is, or off.
    pub fn table_place(&self) -> Place {
        if self.table { self.table_at } else { Place::Off }
    }

    pub fn set_table_place(&mut self, at: Place) {
        self.table = at != Place::Off;
        if self.table {
            self.table_at = at;
        }
    }

    pub fn apply(&self, fig: &mut Figure) {
        fig.header = self.header;
        fig.footer = self.footer;
        fig.set_page(self.page());
        fig.table_stats = self.table_stats;
        fig.show_info = self.info;
        fig.legend = self.legend;
        fig.readout = self.readout;
        fig.grid = self.grid;
        fig.theme = self.theme.clone();
        fig.mono = self.mono;
        (fig.face, fig.units) = (self.face, self.units);
        fig.table_place = self.table_place();
    }

    /// The curve of every trace, once the traces are there.
    pub fn shape(&self, fig: &mut Figure) {
        for t in &mut fig.traces {
            (t.curve, t.smooth) = (self.curve, self.smooth.clamp(0.5, 60.0));
        }
    }

    /// A figure of the data in file `name`, `sim`: of a simulation.
    fn of_file(&self, mut fig: Figure, name: String, sim: bool) -> Figure {
        self.apply(&mut fig);
        // a simulation's time steps are uneven: straight lines between them, never sin(x)/x
        // (and bars are amounts, not samples of a curve)
        if !sim && !fig.is_of_bars() {
            self.shape(&mut fig);
        }
        // what a scope recorded looks like what is on its screen now
        if fig.is_record() {
            fig.set_style(self.style);
        }
        fig.source = name;
        let mut fig = fig.made_from(Origin::File);
        fig.set_page(self.page_of(&fig));
        fig
    }
}

// --- colours -----------------------------------------------------------------------------------

fn rgba(c: Color32) -> Rgba {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Rgba(r, g, b, a)
}

fn c32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.0, c.1, c.2, c.3)
}

/// The figure's colours in theme `id`: the page, the plot and the bands follow the theme, so a
/// figure looks like the app it came from (Hantek: like the DSO2D15's own screen).
pub fn look(id: ThemeId) -> Look {
    let p = theme::palette(id);
    let ink = rgba(p.ink);
    let accent = rgba(p.accent_ink);
    let on = |c: Rgba| if c.luma() > 0.55 { Rgba::rgb(0x000000) } else { Rgba::rgb(0xffffff) };
    if p.screen_style == theme::ScreenStyle::Hantek {
        let cyan = rgba(p.accent);
        return Look {
            dark: true,
            page: Rgba::rgb(0x000000),
            plot: Rgba::rgb(0x000000),
            grid: rgba(p.grid),
            axis: rgba(p.grid_axis),
            ink,
            muted: rgba(p.muted),
            accent: cyan,
            on_accent: on(cyan),
            band: Rgba::rgb(0x000000),
            band_ink: ink,
            band_muted: rgba(p.muted),
            brand: Rgba::rgb(0x0074f1),
            band_style: BandStyle::Hantek,
            panel: rgba(p.overlay),
            panel_line: Rgba::rgb(0x606461),
            traces: [rgba(p.ch1), rgba(p.ch2), rgba(p.math)],
            extra: p.more.map(rgba),
            cursor: rgba(p.cursor),
            note: cyan,
            highlight: cyan,
            hantek: true,
            mono: false,
            radius: 3.0,
        };
    }
    Look {
        dark: p.dark,
        page: rgba(p.panel),
        plot: rgba(p.screen),
        grid: ink.alpha(if p.dark { 0.17 } else { 0.15 }),
        axis: ink.alpha(0.42),
        ink,
        muted: rgba(p.muted),
        accent,
        on_accent: on(accent),
        band: rgba(p.bg),
        band_ink: ink,
        band_muted: rgba(p.muted),
        brand: accent,
        band_style: if p.dark { BandStyle::Solid } else { BandStyle::Rule },
        panel: rgba(p.overlay),
        panel_line: rgba(p.line_strong),
        traces: [rgba(p.ch1), rgba(p.ch2), rgba(p.math)],
        extra: p.more.map(rgba),
        cursor: rgba(p.cursor),
        note: rgba(p.markers[1]),
        highlight: rgba(p.info),
        hantek: false,
        radius: p.r_field as f32 * 0.6,
        mono: false,
    }
}

/// The colours of `fig`: black ink, or those of its theme or the app's.
pub fn look_of(fig: &Figure, app: ThemeId) -> Look {
    if fig.mono { Look::black() } else { look(theme_of(fig, app)) }
}

/// Colours offered for traces and notes: the theme's own first.
fn swatches(look: &Look) -> Vec<Rgba> {
    let fixed = [Rgba::rgb(0xe5484d), Rgba::rgb(0x3e63dd), Rgba::rgb(0x30a46c)];
    let mut v: Vec<Rgba> = Vec::new();
    // two that look about the same are one too many
    let alike = |a: &Rgba, b: &Rgba| a.0.abs_diff(b.0) as u32 + a.1.abs_diff(b.1) as u32 + (a.2.abs_diff(b.2) as u32) / 2 < 60;
    for c in look.traces.iter().chain(&look.extra).chain([&look.cursor, &look.note]).chain(&fixed).chain([&look.ink]) {
        if !v.iter().any(|o| alike(o, c)) {
            v.push(*c);
        }
    }
    v
}

// --- figures from the app ----------------------------------------------------------------------

pub fn role_of(src: Source) -> Role {
    match src {
        Source::Ch1 => Role::Ch1,
        Source::Ch2 => Role::Ch2,
        Source::Math => Role::Math,
    }
}

/// The record on the screen as a figure: the traces shown, the zoom, the cursors and markers,
/// the measurements with their statistics so far, and the scope's settings.
pub fn from_record(app: &HusbbApp, d: &Derived) -> Figure {
    record_as_figure(app, d, app.prefs.show, false)
}

/// The part of the record marked on the screen: a figure of the record that shows that part.
fn from_area(app: &HusbbApp, d: &Derived, a: &Area) -> Figure {
    let mut fig = from_record(app, d);
    (fig.view.x0, fig.view.x1) = a.t;
    if let Some((lo, hi)) = a.y {
        // marked in divisions, which a plot reads on the first of its traces
        let first = fig.visible().next().map(|(_, t)| t.clone());
        (fig.view.y0, fig.view.y1) = match (fig.style, first) {
            (Style::Plot, Some(t)) => (t.value_of(Style::Scope, lo), t.value_of(Style::Scope, hi)),
            _ => (lo, hi),
        };
    }
    fig
}

/// [`from_record`] with the channels `show` and, with `hidden`, the references that are not shown
/// as well.
fn record_as_figure(app: &HusbbApp, d: &Derived, show: [bool; 3], hidden: bool) -> Figure {
    let mut fig = Figure::default();
    app.prefs.figure.apply(&mut fig);
    fig.x_per_div = d.frame.settings.timebase;
    let mut index: [Option<usize>; 3] = [None; 3];
    for src in Source::ALL {
        let Some(t) = d.trace(src) else { continue };
        if !show[src.index()] || t.volts.is_empty() {
            continue;
        }
        let x: Vec<f64> = (0..t.volts.len()).map(|i| d.time(i as f64)).collect();
        index[src.index()] = Some(fig.traces.len());
        fig.traces.push(Trace {
            name: src.display(),
            unit: t.unit.to_string(),
            role: role_of(src),
            per_div: t.vdiv,
            offset: t.offset_div,
            data: Arc::new(Samples { x, y: t.volts.clone() }),
            ..Trace::default()
        });
    }
    // the references on the screen, in their colours
    for (i, r) in app.refs.iter().enumerate() {
        let Some(r) = r else { continue };
        if !(r.visible || hidden) || r.wave.time.is_empty() {
            continue;
        }
        fig.traces.push(Trace {
            name: r.label.clone(),
            unit: r.unit.to_string(),
            role: Role::Other(theme::Palette::reference_slot(i) as u8),
            per_div: r.vdiv,
            offset: r.offset_div,
            data: Arc::new(Samples { x: r.wave.time.clone(), y: r.wave.values.clone() }),
            ..Trace::default()
        });
    }
    fig.fit();
    if let Some((a, b)) = app.time.zoom.window
        && b > a
    {
        (fig.view.x0, fig.view.x1) = (a, b);
    }
    let c = &app.time.cursors;
    match c.mode {
        CursorMode::Track => {
            for t in c.t.into_iter().filter(|t| t.is_finite()) {
                fig.cursors.push(Cursor { axis: CursorAxis::X, at: t, ..Cursor::default() });
            }
        }
        CursorMode::Voltage => {
            if let (Some(k), Some(tr)) = (index[c.source.index()], d.trace(c.source)) {
                for v in c.v.into_iter().filter(|v| v.is_finite()) {
                    fig.cursors.push(Cursor { axis: CursorAxis::Y, at: tr.y_div(v), trace: k, ..Cursor::default() });
                }
            }
        }
        CursorMode::Off => {}
    }
    // markers on samples follow the waveform as tracking dots
    for m in &app.time.markers {
        if let Some(k) = index[m.source.index()] {
            fig.dots.push(Dot { trace: k, x: d.time(m.index as f64), label: true, ..Dot::default() });
        }
    }
    fig.table = measurement_rows(app, d);
    fig.info = settings_line(d, show);
    fig.source = source_line();
    app.prefs.figure.shape(&mut fig);
    fig.set_style(app.prefs.figure.style);
    fig.made_from(Origin::Screen)
}

/// The measurements of the list, with their statistics so far.
pub fn measurement_rows(app: &HusbbApp, d: &Derived) -> Vec<Row> {
    app.prefs.items.iter().map(|it| measured_row(app, d, it)).collect()
}

/// A measurement as a row of the table, with its statistics where it is in the list.
pub fn measured_row(app: &HusbbApp, d: &Derived, it: &MeasItem) -> Row {
    let unit = d.unit_of(it);
    let st = app.pipe.stats.get(it).copied().unwrap_or_default();
    let stats = if st.count > 0 { [st.mean, st.min, st.max].map(|v| format_sig(Some(v), unit, 4)).to_vec() } else { Vec::new() };
    let (role, item) = ((!it.kind.is_pair()).then(|| role_of(it.source)), item_key(it));
    Row { name: it.label(), value: format_value(d.value(it), unit), stats, role, item, ..Row::default() }
}

/// What a row of the table keeps of the measurement it is, whatever its channel is called.
pub fn item_key(it: &MeasItem) -> String {
    format!("{} {}", it.kind.scpi(), it.source.label())
}

/// The measurement of an [`item_key`].
fn item_of(key: &str) -> Option<MeasItem> {
    let (kind, source) = key.split_once(' ')?;
    Some(MeasItem::new(MeasKind::all().find(|k| k.scpi() == kind)?, Source::ALL.into_iter().find(|s| s.label() == source)?))
}

/// Where the data came from and when, for the title band: "DSO2D15  ·  2026-12-18 14:03".
pub fn source_line() -> String {
    format!("{MODEL}  ·  {}", chrono::Local::now().format("%Y-%m-%d %H:%M"))
}

/// A spectrum as a figure's samples: every bin where a figure looks closely - the first ones, and
/// those between `span.0` and `span.1` Hz - and elsewhere the strongest of every four, which
/// keeps the peaks and the file small. `level` is that of each bin from the first on: the one
/// before it is the mean.
pub fn spectrum_samples(df: f64, bins: std::ops::Range<usize>, level: impl Fn(usize) -> f64, span: (f64, f64)) -> Samples {
    let close = |i: usize| i < 1024 || (span.0..=span.1).contains(&(i as f64 * df)) && span.1 - span.0 < 4096.0 * df;
    let mut out = Samples::default();
    let mut i = bins.start;
    while i < bins.end {
        let n = if close(i) || close(i + 3) { 1 } else { 4 };
        let Some((best, v)) = (i..(i + n).min(bins.end)).map(|k| (k, level(k))).max_by(|a, b| a.1.total_cmp(&b.1)) else { break };
        out.x.push(best as f64 * df);
        out.y.push(v);
        i += n;
    }
    out
}

/// A level as a figure keeps it: in thousandths of a decibel.
pub fn rounded_db(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// How the spectrum was taken: the window, the resolution and what was averaged.
pub fn spectrum_line(d: &Derived, sp: &husbb::spectrum::Spectrum) -> String {
    let mut sub = vec![format!("{} window", sp.window.label()), format!("RBW {}", typeset(&si(sp.rbw, "Hz")))];
    if d.spectra_averaged > 1 {
        sub.push(format!("{} records combined", d.spectra_averaged));
    }
    sub.join("  \u{b7}  ")
}

pub const NO_HARMONICS: &str = "Error: no harmonics: the channels of the FFT view are off, or do not repeat in this record";

/// The distortion figures of the FFT view's main source; those of its noise when it is near a
/// sine.
pub fn distortion_rows(app: &HusbbApp, d: &Derived) -> Vec<Row> {
    let Some(x) = d.purity() else { return Vec::new() };
    let row = |name: &str, value: String| Row { name: name.into(), value, role: Some(role_of(app.prefs.fft.main)), ..Row::default() };
    let percent = super::harmonics_view::thd_percent;
    let mut out = vec![row("Fundamental", format!("{}  {}", si(x.f0, "Hz"), si(x.rms, "Vrms"))), row("THD", percent(x.thd, x.hidden))];
    if let Some(n) = x.noise {
        out.extend([
            row("THD+N", percent(n.thd_n, false)),
            row("SNR", format!("{:.1} dB", n.snr_db)),
            row("SINAD", format!("{:.1} dB  ENOB {:.2}", n.sinad_db, n.enob)),
            row("SFDR", format!("{:.1} dB", n.sfdr_db)),
        ]);
    }
    out
}

/// The spectrum as on the FFT view: dBV against frequency (in decades when the view's axis is
/// logarithmic) over the frequencies it shows, the main source's peaks there as labelled dots and
/// its distortion in the table.
pub fn from_spectrum(app: &HusbbApp, d: &Derived) -> Option<Figure> {
    spectrum(app, d, app.prefs.fft.show, None)
}

/// [`from_spectrum`] of the channels `show`, looked at closely, and its peaks looked for, where the
/// figure it is for shows it (`close`).
fn spectrum(app: &HusbbApp, d: &Derived, show: [bool; 3], close: Option<(f64, f64)>) -> Option<Figure> {
    let cfg = &app.prefs.fft;
    let shown: Vec<&(Source, husbb::spectrum::Spectrum)> = d.spectra.iter().filter(|(s, sp)| show[s.index()] && sp.vrms.len() > 2).collect();
    let first = &shown.first()?.1;
    let mut fig = Figure::default();
    app.prefs.figure.apply(&mut fig);
    fig.style = Style::Plot;
    (fig.title, fig.subtitle) = ("Spectrum".into(), spectrum_line(d, first));
    (fig.x_label, fig.x_unit, fig.x_per_div, fig.x_log) = ("Frequency".into(), "Hz".into(), 0.0, cfg.log_freq);
    let own: Vec<&str> = shown.iter().map(|(s, _)| d.trace(*s).map_or("V", |t| t.unit)).collect();
    let alike = own.iter().all(|u| *u == own[0]);
    let unit = if alike { super::analysis::level_unit(own[0]) } else { "dB" };
    let label = match own[0] {
        "V" | "" if alike => "Level".to_string(),
        u if alike => format!("Level re 1 {u}"),
        _ => "Level re 1 of the unit".to_string(),
    };
    (fig.y_label, fig.y_unit) = (label, unit.into());
    let start = if cfg.log_freq { first.resolution() } else { 0.0 };
    let view = app.spec.shown(d, cfg).filter(|(a, b)| b > a && (!cfg.log_freq || *a > 0.0)).unwrap_or((start, first.nyquist()));
    let span = close.filter(|(a, b)| b > a && *a < first.nyquist()).unwrap_or(view);
    let mut main = None;
    for (src, sp) in &shown {
        if *src == cfg.main {
            main = Some((fig.traces.len(), sp));
        }
        let data = Arc::new(spectrum_samples(sp.df, 1..sp.vrms.len(), |i| rounded_db(husbb::spectrum::db(sp.vrms[i])), span));
        fig.traces.push(Trace { name: src.display(), unit: unit.into(), role: role_of(*src), width: 1.6, data, ..Trace::default() });
    }
    // the main source's strongest peaks among the frequencies shown, as on the screen's list
    if let Some((k, sp)) = main {
        for p in sp.peaks(100, cfg.ref_db - 90.0).into_iter().filter(|p| (span.0..=span.1).contains(&p.freq)).take(cfg.peaks.min(5)) {
            let name = d.tone.and_then(|f0| super::spectrum_view::harmonic(p.freq, f0, sp.resolution())).map_or_else(String::new, |n| format!("H{n}"));
            fig.dots.push(Dot::on(k, p.freq, name));
        }
    }
    fig.table = distortion_rows(app, d);
    fig.source = source_line();
    // the frequencies of the view, and its 100 dB of scale
    (fig.view.x0, fig.view.x1) = view;
    (fig.view.y0, fig.view.y1) = (cfg.ref_db - 100.0, cfg.ref_db);
    Some(fig.made_from(Origin::Spectrum))
}

/// The scope's settings as the line under the plot: the channels, the time base and the trigger.
pub fn settings_line(d: &Derived, show: [bool; 3]) -> Vec<Info> {
    let s = &d.frame.settings;
    let mut out = Vec::new();
    for (src, tag) in [(Source::Ch1, "1"), (Source::Ch2, "2")] {
        let Some(t) = d.trace(src) else { continue };
        if !show[src.index()] {
            continue;
        }
        let ch = src.channel().unwrap_or(1) - 1;
        let mut text = format!("{}/div", si(t.vdiv, t.unit));
        if !s.coupling[ch].is_empty() {
            text += &format!("  {}", s.coupling[ch]);
        }
        if s.probe[ch] > 0.0 {
            text += &format!("  {}x", s.probe[ch]);
        }
        out.push(Info { tag: tag.into(), text, role: Some(role_of(src)) });
    }
    if let Some(t) = d.trace(Source::Math)
        && show[2]
    {
        out.push(Info { tag: "M".into(), text: format!("{}  {}/div", t.label, si(t.vdiv, t.unit)), role: Some(Role::Math) });
    }
    out.push(Info { tag: "H".into(), text: format!("{}/div  {}  {}", si(s.timebase, "s"), si(1.0 / d.dt, "Sa/s"), points_label(d.points())), role: None });
    let slope = match s.trigger_slope {
        Slope::Rising => "↑",
        Slope::Falling => "↓",
        Slope::Either => "↕",
    };
    out.push(Info { tag: "T".into(), text: format!("CH{} {slope} {}  {}", s.trigger_source, d.trigger_level(), s.trigger_sweep.label()), role: None });
    out
}

/// The scope's settings as text lines: "CH1: 1V/div  DC  10x", "Timebase: ...", "Trigger: ...".
pub fn settings_lines(d: &Derived, show: [bool; 3]) -> Vec<String> {
    settings_line(d, show)
        .into_iter()
        .map(|it| {
            let name = match it.tag.as_str() {
                "1" => "CH1",
                "2" => "CH2",
                "M" => "Math",
                "H" => "Timebase",
                "T" => "Trigger",
                other => other,
            };
            format!("{name}: {}", it.text.replace('\u{2191}', "rising").replace('\u{2193}', "falling").replace('\u{2195}', "either edge"))
        })
        .collect()
}

// --- the editor --------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tool {
    #[default]
    Select,
    Zoom,
    Text,
    Arrow,
    Line,
    Rect,
    Ellipse,
    Band,
    CursorX,
    CursorY,
    Dot,
    Measure,
    Detail,
}

impl Tool {
    const ALL: [Tool; 13] = [
        Tool::Select,
        Tool::Zoom,
        Tool::Text,
        Tool::Arrow,
        Tool::Line,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Band,
        Tool::CursorX,
        Tool::CursorY,
        Tool::Dot,
        Tool::Measure,
        Tool::Detail,
    ];
    const GROUPS: [&'static [Tool]; 3] = [
        &[Tool::Select, Tool::Zoom],
        &[Tool::Text, Tool::Arrow, Tool::Line, Tool::Rect, Tool::Ellipse, Tool::Band],
        &[Tool::CursorX, Tool::CursorY, Tool::Dot, Tool::Measure, Tool::Detail],
    ];

    fn icon(self) -> Icon {
        match self {
            Tool::Select => Icon::Pointer,
            Tool::Zoom => Icon::ZoomBox,
            Tool::Text => Icon::Text,
            Tool::Arrow => Icon::Arrow,
            Tool::Line => Icon::Line,
            Tool::Rect => Icon::Shape,
            Tool::Ellipse => Icon::Ellipse,
            Tool::Band => Icon::Highlight,
            Tool::CursorX => Icon::CursorX,
            Tool::CursorY => Icon::CursorY,
            Tool::Dot => Icon::Dot,
            Tool::Measure => Icon::Measure,
            Tool::Detail => Icon::Magnify,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Zoom => "Zoom",
            Tool::Text => "Text",
            Tool::Arrow => "Arrow",
            Tool::Line => "Line",
            Tool::Rect => "Box",
            Tool::Ellipse => "Ellipse",
            Tool::Band => "Highlight",
            Tool::CursorX => "Cursor X",
            Tool::CursorY => "Cursor Y",
            Tool::Dot => "Dot",
            Tool::Measure => "Measure",
            Tool::Detail => "Detail",
        }
    }

    fn tip(self) -> &'static str {
        match self {
            Tool::Select => "Select (V): click to pick, drag to move; drag the plot to pan, wheel to zoom",
            Tool::Zoom => "Zoom (Z): drag a box; click zooms in, right-click out",
            Tool::Text => "Text (T): click where it goes",
            Tool::Arrow => "Arrow (A): drag from the label to the point",
            Tool::Line => "Line (L)",
            Tool::Rect => "Box (R)",
            Tool::Ellipse => "Ellipse (O)",
            Tool::Band => "Highlight (H): a span of time",
            Tool::CursorX => "Time cursor (X): two of them read the time between and the frequency",
            Tool::CursorY => "Level cursor (Y): two of them read the difference",
            Tool::Dot => "Tracking dot (D): stays on the trace when dragged, with its value",
            Tool::Measure => "Measuring arrow (M): drag from one point of a trace to another for the time or the level between; click an edge for its period",
            Tool::Detail => "Magnified detail (I): drag a box over the part to show larger",
        }
    }

    fn key(self) -> Key {
        match self {
            Tool::Select => Key::V,
            Tool::Zoom => Key::Z,
            Tool::Text => Key::T,
            Tool::Arrow => Key::A,
            Tool::Line => Key::L,
            Tool::Rect => Key::R,
            Tool::Ellipse => Key::O,
            Tool::Band => Key::H,
            Tool::CursorX => Key::X,
            Tool::CursorY => Key::Y,
            Tool::Dot => Key::D,
            Tool::Measure => Key::M,
            Tool::Detail => Key::I,
        }
    }

    fn note(self) -> Option<NoteKind> {
        Some(match self {
            Tool::Text => NoteKind::Text,
            Tool::Arrow => NoteKind::Arrow,
            Tool::Line => NoteKind::Line,
            Tool::Rect => NoteKind::Rect,
            Tool::Ellipse => NoteKind::Ellipse,
            Tool::Band => NoteKind::Band,
            Tool::Measure => NoteKind::Measure,
            Tool::Detail => NoteKind::Detail,
            _ => return None,
        })
    }
}

/// A drag on the page, in canvas pixels.
#[derive(Clone, Copy, Debug)]
enum Drag {
    /// Moving the data under the pointer.
    Pan {
        view: View,
        from: [f32; 2],
    },
    Zoom {
        from: [f32; 2],
        to: [f32; 2],
    },
    /// Moving a note, a cursor or a dot.
    Move {
        item: Item,
        last: [f32; 2],
    },
    /// Moving a dot's label, held `grab` from its centre.
    Label {
        dot: usize,
        grab: [f32; 2],
    },
    /// One end of a note: 0 = `a`, 1 = `b`, 2 and 3 the other corners of a box; 4 to 7 those of a
    /// detail's window.
    Handle {
        note: usize,
        end: usize,
    },
    /// A note being drawn.
    Draw {
        note: usize,
    },
    /// The legend, the read-out or the table on its way to another corner.
    Place {
        item: Item,
        from: [f32; 2],
        at: [f32; 2],
    },
}

/// A state of the figure for undo.
#[derive(Clone)]
struct Snap {
    fig: Figure,
    path: Option<PathBuf>,
    data: Option<PathBuf>,
}

const UNDO_MAX: usize = 100;

#[derive(Default)]
pub struct FigureEditor {
    pub fig: Option<Figure>,
    /// The file the figure came from or was saved to.
    pub path: Option<PathBuf>,
    /// The file its data were read from, to be read again.
    data: Option<PathBuf>,
    undo: Vec<Snap>,
    redo: Vec<Snap>,
    /// The last change that typing or dragging a value goes on with: one undo step for a run.
    last_key: Option<(&'static str, usize, Instant)>,
    pub tool: Tool,
    sel: Option<Item>,
    drag: Option<Drag>,
    /// Changed since opened or saved.
    pub dirty: bool,
    /// The last export without a dialog: the name it asked for and the file it got.
    exported: Option<(PathBuf, PathBuf)>,
    /// Bumped on every change: the rendered page is kept until it moves.
    rev: u64,
    cache: Option<(u64, ThemeId, Arc<Scene>)>,
    /// The inspector puts the keyboard in the selected note's text (or the title).
    focus_text: bool,
    focus_title: bool,
    /// The trace whose settings the inspector opens, and whether its formula gets the keyboard.
    show_trace: Option<(usize, bool)>,
    /// The toolbar opens its menu of curves, or closes it: its key was pressed.
    curves_key: bool,
    /// Lines that show what the thing being dragged is in line with.
    guides: Vec<[[f32; 2]; 2]>,
    /// Where the context menu was opened, in canvas pixels.
    menu_at: Option<[f32; 2]>,
    /// Several figures on one page.
    panels: sheet::Panels,
}

impl FigureEditor {
    /// A new figure in the editor; the one it replaces stays one Ctrl+Z away.
    pub fn set(&mut self, fig: Figure, path: Option<PathBuf>) {
        if let Some(old) = self.fig.take() {
            self.push_undo(self.snap(old));
        }
        self.redo.clear();
        self.fig = Some(fig);
        self.path = path;
        self.data = None;
        self.sel = None;
        self.show_trace = None;
        self.drag = None;
        self.tool = Tool::Select;
        self.last_key = None;
        self.exported = None;
        self.rev += 1;
        self.dirty = self.path.is_none();
    }

    /// What the figure is called: the file it was saved in, else its title, else the data file it
    /// was made from.
    pub fn name(&self) -> Option<String> {
        let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().to_string());
        if let Some(p) = &self.path {
            return stem(p);
        }
        let fig = self.fig.as_ref()?;
        let source = Path::new(&fig.source);
        let from_file = source.extension().is_some_and(|e| ["csv", "txt", "tsv", "dat"].iter().any(|k| e.eq_ignore_ascii_case(k)));
        Some(as_file_name(&fig.title)).filter(|t| !t.is_empty()).or_else(|| stem(source).filter(|_| from_file))
    }

    /// `fig` with the files it has now, for undo.
    fn snap(&self, fig: Figure) -> Snap {
        Snap { fig, path: self.path.clone(), data: self.data.clone() }
    }

    fn push_undo(&mut self, s: Snap) {
        self.undo.push(s);
        if self.undo.len() > UNDO_MAX {
            self.undo.remove(0);
        }
    }

    /// Keeps `before` for undo, unless it continues the last run of the same change.
    fn checkpoint(&mut self, before: Figure, key: Option<(&'static str, usize)>) {
        let now = Instant::now();
        let same = matches!((key, self.last_key), (Some((k, i)), Some((lk, li, at))) if k == lk && i == li && now - at < Duration::from_millis(1200));
        if !same {
            self.push_undo(self.snap(before));
            self.redo.clear();
        }
        self.last_key = key.map(|(k, i)| (k, i, now));
        self.touch();
    }

    fn touch(&mut self) {
        if let Some(fig) = &mut self.fig {
            let notes = fig.notes.len();
            fig.calculate();
            // those of a curve went with it: another note may have the place of the selected one
            if fig.notes.len() < notes && matches!(self.sel, Some(Item::Note(_))) {
                self.sel = None;
            }
        }
        self.rev += 1;
        self.dirty = true;
    }

    /// The figure as it is now, for undo, before a change made over several frames (a drag).
    fn snapshot(&mut self) {
        if let Some(f) = self.fig.clone() {
            self.checkpoint(f, None);
        }
    }

    /// Changes the figure as one undo step (or part of the run `key`).
    fn edit(&mut self, key: Option<(&'static str, usize)>, f: impl FnOnce(&mut Figure)) {
        let Some(fig) = self.fig.as_mut() else { return };
        let before = fig.clone();
        f(fig);
        self.checkpoint(before, key);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn undo(&mut self) {
        let Some(prev) = self.undo.pop() else { return };
        if let Some(cur) = self.fig.replace(prev.fig) {
            self.redo.push(self.snap(cur));
        }
        (self.path, self.data) = (prev.path, prev.data);
        self.after_history();
    }

    pub fn redo(&mut self) {
        let Some(next) = self.redo.pop() else { return };
        if let Some(cur) = self.fig.replace(next.fig) {
            self.push_undo(self.snap(cur));
        }
        (self.path, self.data) = (next.path, next.data);
        self.after_history();
    }

    fn after_history(&mut self) {
        self.drag = None;
        self.last_key = None;
        if let (Some(fig), Some(sel)) = (&self.fig, self.sel)
            && !exists(fig, sel)
        {
            self.sel = None;
        }
        self.touch();
    }

    pub fn fit(&mut self) {
        self.edit(None, Figure::fit);
    }

    fn frame(&self) -> Option<figure::Frame> {
        self.cache.as_ref().map(|(_, _, s)| s.frame)
    }

    fn scene(&mut self, theme: ThemeId) -> Option<Arc<Scene>> {
        let fig = self.fig.as_ref()?;
        if let Some((rev, th, s)) = &self.cache
            && *rev == self.rev
            && *th == theme
        {
            return Some(s.clone());
        }
        let s = Arc::new(figure::render(fig, &look_of(fig, theme)));
        self.cache = Some((self.rev, theme, s.clone()));
        Some(s)
    }

    /// Between the theme's colours and black ink on white.
    fn toggle_mono(&mut self) {
        self.edit(None, |fig| fig.mono = !fig.mono);
    }

    fn delete_selected(&mut self) {
        let Some(item) = self.sel.take() else { return };
        self.edit(None, |fig| match item {
            Item::Note(i) if i < fig.notes.len() => {
                fig.notes.remove(i);
            }
            Item::Cursor(i) if i < fig.cursors.len() => {
                fig.cursors.remove(i);
            }
            Item::Dot(i) if i < fig.dots.len() => {
                fig.dots.remove(i);
            }
            Item::Legend => fig.legend = Place::Off,
            Item::Readout => fig.readout = Place::Off,
            Item::Table => fig.table_place = Place::Off,
            Item::Title => fig.title.clear(),
            _ => {}
        });
    }

    /// A copy of the selected note a little down and to the right.
    fn duplicate(&mut self) {
        let (Some(Item::Note(i)), Some(f)) = (self.sel, self.frame()) else { return };
        let d = [24.0 * f.k, 24.0 * f.k];
        let mut new = None;
        self.edit(None, |fig| {
            if let Some(n) = fig.notes.get(i).cloned() {
                let mut n = n;
                n.shift(&f, d);
                if let Some(w) = &mut n.detail {
                    w.shift(d, f.plot);
                }
                fig.notes.push(n);
                new = Some(fig.notes.len() - 1);
            }
        });
        if let Some(j) = new {
            self.sel = Some(Item::Note(j));
        }
    }

    fn bring_to_front(&mut self) {
        let Some(Item::Note(i)) = self.sel else { return };
        let mut last = i;
        self.edit(None, |fig| {
            if i < fig.notes.len() {
                let n = fig.notes.remove(i);
                fig.notes.push(n);
                last = fig.notes.len() - 1;
            }
        });
        self.sel = Some(Item::Note(last));
    }

    /// Moves the selection by canvas pixels (arrow keys).
    fn nudge(&mut self, dx: f32, dy: f32) {
        let (Some(item), Some(f)) = (self.sel, self.frame()) else { return };
        self.edit(Some(("nudge", 0)), |fig| match item {
            Item::Note(i) => {
                if let Some(n) = fig.notes.get_mut(i) {
                    n.shift(&f, [dx, dy]);
                }
            }
            Item::Cursor(i) => {
                let Some(c) = fig.cursors.get(i) else { return };
                let at = match c.axis {
                    // to the bar beside it
                    CursorAxis::X if fig.is_of_bars() => fig.next_bar(c.at, dx as i32, None),
                    CursorAxis::X => f.x_at(f.px(c.at) + dx),
                    CursorAxis::Y => f.y_at(f.py(c.at) + dy),
                };
                fig.cursors[i].at = at;
            }
            Item::Dot(i) => {
                let Some(d) = fig.dots.get(i) else { return };
                let x = match fig.traces.get(d.trace) {
                    // to the samples before or after, up and right being on
                    Some(t) if t.path => (d.x + (dx - dy) as f64).round().clamp(0.0, t.len().saturating_sub(1) as f64),
                    Some(t) if t.has_bars() => fig.next_bar(d.x, dx as i32, Some(d.trace)),
                    _ => f.x_at(f.px(d.x) + dx),
                };
                fig.dots[i].x = x;
            }
            _ => {}
        });
    }

    /// Keys of the figure view (nothing has the keyboard). Returns what the app does.
    pub fn keys(&mut self, ctx: &egui::Context) -> Option<Act> {
        use egui::Modifiers as M;
        let mut act = None;
        if ctx.input_mut(|i| i.consume_key(M::COMMAND | M::SHIFT, Key::Z) || i.consume_key(M::COMMAND, Key::Y)) {
            self.redo();
        }
        if ctx.input_mut(|i| i.consume_key(M::COMMAND, Key::Z)) {
            self.undo();
        }
        if ctx.input_mut(|i| i.consume_key(M::COMMAND, Key::S)) {
            act = Some(Act::Save);
        }
        if ctx.input_mut(|i| i.consume_key(M::COMMAND, Key::O)) {
            act = Some(Act::Open);
        }
        if self.fig.is_none() {
            return act;
        }
        if ctx.input_mut(|i| i.consume_key(M::COMMAND, Key::D)) {
            self.duplicate();
        }
        if ctx.input_mut(|i| i.consume_key(M::COMMAND, Key::C)) {
            act = Some(Act::Copy);
        }
        let plain = |k: Key| ctx.input(|i| i.key_pressed(k) && i.modifiers.is_none());
        for tool in Tool::ALL {
            if plain(tool.key()) {
                self.tool = tool;
                self.drag = None;
            }
        }
        if plain(Key::Delete) || plain(Key::Backspace) {
            self.delete_selected();
        }
        if plain(Key::Escape) && self.drag.take().is_none() {
            if self.sel.is_some() {
                self.sel = None;
            } else {
                self.tool = Tool::Select;
            }
        }
        if plain(Key::F) {
            self.fit();
        }
        if plain(Key::B) {
            self.toggle_mono();
        }
        self.curves_key |= plain(Key::C);
        if plain(Key::U) {
            act = Some(Act::Update(Fresh::Again));
        }
        if plain(Key::E) {
            act = Some(Act::QuickExport);
        }
        let step = if ctx.input(|i| i.modifiers.shift) { 10.0 } else { 1.0 };
        let arrows = ctx.input(|i| [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown].map(|k| i.key_pressed(k)));
        let (dx, dy) =
            (if arrows[0] { -step } else { 0.0 } + if arrows[1] { step } else { 0.0 }, if arrows[2] { -step } else { 0.0 } + if arrows[3] { step } else { 0.0 });
        if dx != 0.0 || dy != 0.0 {
            self.nudge(dx, dy);
        }
        act
    }
}

/// The figure still has `item`.
fn exists(fig: &Figure, item: Item) -> bool {
    match item {
        Item::Note(i) | Item::Detail(i) => i < fig.notes.len(),
        Item::Cursor(i) => i < fig.cursors.len(),
        Item::Dot(i) | Item::DotLabel(i) => i < fig.dots.len(),
        _ => true,
    }
}

pub fn theme_of(fig: &Figure, app: ThemeId) -> ThemeId {
    ThemeId::from_key(&fig.theme).unwrap_or(app)
}

/// A figure like the ones the settings make, for a preview when there is no record: a square
/// wave through an RC filter.
pub fn sample(prefs: &FigurePrefs) -> Figure {
    let mut fig = Figure { title: "RC low-pass, 1 kHz square wave".into(), subtitle: "R = 1.2 k\u{3a9}, C = 100 nF".into(), x_per_div: 200e-6, ..Figure::default() };
    prefs.apply(&mut fig);
    let x: Vec<f64> = (0..1200).map(|i| -1.2e-3 + i as f64 * 2e-6).collect();
    let sq = |t: f64| if (t * 1e3).rem_euclid(1.0) < 0.5 { 3.3 } else { 0.0 };
    let mut v = 0.0;
    let rc: Vec<f64> = x
        .iter()
        .map(|&t| {
            v += (sq(t) - v) * (2e-6 / 120e-6);
            v
        })
        .collect();
    let input: Vec<f64> = x.iter().map(|&t| sq(t)).collect();
    fig.traces.push(Trace { name: "CH1".into(), role: Role::Ch1, per_div: 1.0, offset: -3.4, data: Arc::new(Samples { x: x.clone(), y: rc }), ..Trace::default() });
    fig.traces.push(Trace { name: "CH2".into(), role: Role::Ch2, per_div: 1.0, offset: 0.4, data: Arc::new(Samples { x, y: input }), ..Trace::default() });
    fig.fit();
    prefs.shape(&mut fig);
    fig.set_style(prefs.style);
    fig
}

/// Paints `fig` `width` points wide, as it will be exported; returns where.
pub fn paint_page(ui: &mut Ui, fig: &Figure, app_theme: ThemeId, width: f32) -> Rect {
    let scene = figure::render(fig, &look_of(fig, app_theme));
    let k = width / fig.width.max(1) as f32;
    let (r, _) = ui.allocate_exact_size(vec2(width, fig.height as f32 * k), Sense::hover());
    paint_scene(ui.painter(), &scene, Xf { origin: r.min, k });
    ui.painter().rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0, theme::p().line_strong), StrokeKind::Outside);
    r
}

// --- drawing the page with egui ----------------------------------------------------------------

/// Canvas pixels to the screen: `origin + p * k`.
#[derive(Clone, Copy)]
struct Xf {
    origin: Pos2,
    k: f32,
}

impl Xf {
    fn p(&self, q: [f32; 2]) -> Pos2 {
        pos2(self.origin.x + q[0] * self.k, self.origin.y + q[1] * self.k)
    }
    fn r(&self, b: Bx) -> Rect {
        Rect::from_min_max(self.p([b.x0.min(b.x1), b.y0.min(b.y1)]), self.p([b.x0.max(b.x1), b.y0.max(b.y1)]))
    }
    fn inv(&self, p: Pos2) -> [f32; 2] {
        [(p.x - self.origin.x) / self.k, (p.y - self.origin.y) / self.k]
    }
}

fn stroke(pen: &figure::Pen, k: f32) -> Stroke {
    Stroke::new((pen.width * k).max(0.4), c32(pen.color))
}

/// A dashed line on the screen, the dashes counted along the whole line as the files have them.
/// There the round ends of a pen (`round`) reach half its width past each dash. The pieces here
/// end square: longer by what makes them as large, less the pixel their soft edges add.
fn dashes(pts: &[Pos2], pen: &figure::Pen, [d, g, d2, g2]: [f32; 4], k: f32, round: bool) -> Vec<Shape> {
    let ends = if round { std::f32::consts::FRAC_PI_4 * pen.width * k - 1.0 } else { 0.0 };
    let dash = |l: f32| (l * k + ends).max(1.0);
    // the pattern repeats as in the files
    let lengths = [dash(d), ((d + g) * k - dash(d)).max(1.0), dash(d2), ((d2 + g2) * k - dash(d2)).max(1.0)];
    let stroke = stroke(pen, k);
    let Some(&first) = pts.first() else { return Vec::new() };
    // noise from edge to edge has more dashes than anyone could tell apart
    let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    if total / lengths.iter().sum::<f32>() > 8000.0 {
        return vec![Shape::line(pts.to_vec(), stroke)];
    }
    let mut out = Vec::new();
    let mut piece = vec![first];
    // the dash or gap at hand and what is left of it
    let (mut n, mut left) = (0, lengths[0]);
    for w in pts.windows(2) {
        let length = w[0].distance(w[1]);
        let mut at = 0.0;
        while length - at > left {
            at += left;
            let q = w[0] + (w[1] - w[0]) * (at / length);
            if n % 2 == 0 {
                piece.push(q);
                out.push(Shape::line(std::mem::take(&mut piece), stroke));
            } else {
                piece.push(q);
            }
            n = (n + 1) % 4;
            left = lengths[n];
        }
        left -= length - at;
        if n % 2 == 0 {
            piece.push(w[1]);
        }
    }
    if n % 2 == 0 && piece.len() > 1 {
        out.push(Shape::line(piece, stroke));
    }
    out
}

/// The scene as egui shapes: the same display list the SVG and PNG files are made of.
fn paint_scene(base: &egui::Painter, scene: &Scene, xf: Xf) {
    paint_prims(base, &scene.prims, xf);
}

fn paint_prims(base: &egui::Painter, prims: &[Prim], xf: Xf) {
    let mut p = base.clone();
    for prim in prims {
        match prim {
            Prim::Clip(Some(b)) => p = base.with_clip_rect(xf.r(*b).intersect(base.clip_rect())),
            Prim::Clip(None) => p = base.clone(),
            Prim::Rect { r, fill, stroke: pen, radius } => {
                let rect = xf.r(*r);
                let cr = CornerRadius::same((radius * xf.k).round().clamp(0.0, 255.0) as u8);
                if let Some(f) = fill {
                    p.rect_filled(rect, cr, c32(*f));
                }
                if let Some(pen) = pen {
                    match pen.dash {
                        None => {
                            p.rect_stroke(rect, cr, stroke(pen, xf.k), StrokeKind::Middle);
                        }
                        Some(d) => {
                            let pts = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
                            p.extend(dashes(&pts, pen, d, xf.k, false));
                        }
                    }
                }
            }
            Prim::Line { pts, pen } => {
                let pts: Vec<Pos2> = pts.iter().map(|q| xf.p(*q)).collect();
                match pen.dash {
                    None => {
                        p.add(Shape::line(pts, stroke(pen, xf.k)));
                    }
                    Some(d) => p.extend(dashes(&pts, pen, d, xf.k, true)),
                }
            }
            Prim::Strokes { segs, pen } => p.extend(segs.iter().map(|s| Shape::line_segment(s.map(|q| xf.p(q)), stroke(pen, xf.k)))),
            Prim::Poly { pts, fill } => {
                p.add(Shape::convex_polygon(pts.iter().map(|q| xf.p(*q)).collect(), c32(*fill), Stroke::NONE));
            }
            Prim::Area { pts, base, fill } => {
                let mut mesh = Mesh::default();
                for (i, q) in pts.iter().enumerate() {
                    mesh.colored_vertex(xf.p(*q), c32(*fill));
                    mesh.colored_vertex(xf.p([q[0], *base]), c32(*fill));
                    if i > 0 {
                        let k = 2 * i as u32;
                        mesh.add_triangle(k - 2, k - 1, k);
                        mesh.add_triangle(k - 1, k, k + 1);
                    }
                }
                p.add(Shape::mesh(mesh));
            }
            Prim::Ellipse { c, r, fill, stroke: pen } => {
                let (center, radius) = (xf.p(*c), vec2(r[0] * xf.k, r[1] * xf.k));
                if let Some(f) = fill {
                    p.add(Shape::ellipse_filled(center, radius, c32(*f)));
                }
                if let Some(pen) = pen {
                    match pen.dash {
                        None => {
                            p.add(Shape::ellipse_stroke(center, radius, stroke(pen, xf.k)));
                        }
                        Some(d) => {
                            let pts: Vec<Pos2> = (0..=96)
                                .map(|i| {
                                    let a = i as f32 / 96.0 * std::f32::consts::TAU;
                                    center + vec2(a.cos() * radius.x, a.sin() * radius.y)
                                })
                                .collect();
                            p.extend(dashes(&pts, pen, d, xf.k, false));
                        }
                    }
                }
            }
            Prim::Marks { at, shape, r, fill, stroke: pen } => {
                let (fill, line) = (fill.map_or(Color32::TRANSPARENT, c32), pen.as_ref().map_or(Stroke::NONE, |q| stroke(q, xf.k)));
                // of one colour in one piece: a seam would show between the disc and its outline
                let (radius, around) = if fill == line.color { (r * xf.k + line.width / 2.0, Stroke::NONE) } else { (r * xf.k, line) };
                for c in at {
                    if *shape == Marker::Circle {
                        p.add(egui::epaint::CircleShape { center: xf.p(*c), radius, fill, stroke: around });
                    }
                    for part in shape.corners(*c, *r) {
                        let pts: Vec<Pos2> = part.iter().map(|q| xf.p(*q)).collect();
                        p.add(if shape.is_closed() { Shape::convex_polygon(pts, fill, line) } else { Shape::line(pts, line) });
                    }
                }
            }
            Prim::Dots { pts, size, color } => {
                let s = (size * xf.k).max(1.0);
                let mut mesh = Mesh::default();
                for q in pts {
                    mesh.add_colored_rect(Rect::from_center_size(xf.p(*q), Vec2::splat(s)), c32(*color));
                }
                p.add(Shape::mesh(mesh));
            }
            Prim::Text(t) => paint_text(&p, t, xf),
        }
    }
}

/// Words as a figure sets them, scripts and all, with their baseline at `at`.
pub(super) fn paint_words(p: &egui::Painter, at: Pos2, text: &str, size: f32, font: husbb::fonts::Font, color: Color32) {
    let words =
        figure::Text { at: [at.x, at.y], text: text.to_string(), size, font, color: rgba(color), anchor: Anchor::Start, vertical: false, italic: false, link: None };
    paint_text(p, &words, Xf { origin: Pos2::ZERO, k: 1.0 });
}

fn paint_text(p: &egui::Painter, t: &figure::Text, xf: Xf) {
    let size = t.size * xf.k;
    if t.text.is_empty() || size < 2.0 {
        return;
    }
    let color = c32(t.color);
    let runs = husbb::fonts::runs(&t.text, t.font);
    let galleys: Vec<_> = runs
        .iter()
        .map(|r| {
            let mut job = egui::text::LayoutJob::simple_singleline(r.text.clone(), FontId::new(size * r.scale, theme::fig_family(r.font)), color);
            if t.italic
                && let Some(s) = job.sections.first_mut()
            {
                s.format.italics = true;
            }
            p.layout_job(job)
        })
        .collect();
    // a line in one piece is as wide as egui sets it; the pieces of others stand where the
    // exported files have them
    let w = match (&galleys[..], runs.last()) {
        ([one], _) => one.size().x,
        (_, last) => last.map_or(0.0, |r| (r.x + r.width) * size),
    };
    let shift = match t.anchor {
        Anchor::Start => 0.0,
        Anchor::Middle => w / 2.0,
        Anchor::End => w,
    };
    let at = xf.p(t.at);
    for (r, galley) in runs.iter().zip(galleys) {
        let base = galley.rows.first().and_then(|row| row.row.glyphs.first().map(|g| row.pos.y + g.pos.y)).unwrap_or(size * r.scale * 0.8);
        // along the line and above its baseline
        let (along, up) = (r.x * size - shift, r.rise * size + base);
        if t.vertical {
            // turned a quarter to the left about the anchor on the baseline
            let pos = pos2(at.x - up, at.y - along);
            p.add(egui::epaint::TextShape::new(pos, galley, color).with_angle(-std::f32::consts::FRAC_PI_2));
        } else {
            p.galley(pos2(at.x + along, at.y - up), galley, color);
        }
    }
}

// --- picking -----------------------------------------------------------------------------------

/// The item under canvas point `c`: the selected one first, then the topmost.
fn pick(scene: &Scene, sel: Option<Item>, c: [f32; 2], tol: f32) -> Option<Item> {
    let under = |sel: Option<Item>| scene.hits.iter().rev().filter(|h| sel.is_none_or(|s| h.item.owner() == s)).find(|h| h.distance(c) <= tol);
    let h = sel.and_then(|s| under(Some(s))).or_else(|| under(None))?;
    // on a label right beside its dot: the label, though the dot is near
    if let Item::Dot(i) = h.item
        && h.distance(c) > 0.0
        && scene.hits.iter().any(|h| h.item == Item::DotLabel(i) && h.distance(c) <= 0.0)
    {
        return Some(Item::DotLabel(i));
    }
    Some(h.item)
}

fn item_box(scene: &Scene, item: Item) -> Option<Bx> {
    scene.hits.iter().filter(|h| h.item == item).map(|h| h.bx).reduce(|a, b| Bx::new(a.x0.min(b.x0), a.y0.min(b.y0), a.x1.max(b.x1), a.y1.max(b.y1)))
}

/// The grips of a selected note, numbered as in [`Drag::Handle`].
fn handles(fig: &Figure, f: &figure::Frame, item: Item) -> Vec<(usize, [f32; 2])> {
    let Item::Note(i) = item else { return Vec::new() };
    let Some(n) = fig.notes.get(i) else { return Vec::new() };
    let (a, b) = (f.at(n.a), f.at(n.b));
    match n.kind {
        NoteKind::Arrow | NoteKind::Line => vec![(0, a), (1, b)],
        NoteKind::Rect | NoteKind::Ellipse => vec![(0, a), (1, b), (2, [a[0], b[1]]), (3, [b[0], a[1]])],
        NoteKind::Band => {
            let y = f.plot.center()[1];
            vec![(0, [a[0], y]), (1, [b[0], y])]
        }
        NoteKind::Text => Vec::new(),
        NoteKind::Measure => {
            let [a, b] = fig.ends_of(n).map(|q| f.at(q));
            // (its line moves with the text)
            vec![(0, a), (1, b)]
        }
        NoteKind::Detail => {
            let own = [(0, a), (1, b), (2, [a[0], b[1]]), (3, [b[0], a[1]])];
            let window = n.detail.iter().flat_map(|w| w.corners(f.plot)).enumerate().map(|(k, q)| (k + 4, q));
            own.into_iter().chain(window).collect()
        }
    }
}

/// Moves a grip of note `i` to canvas point `c`; within `reach` it catches on what is there.
fn drag_handle(fig: &mut Figure, i: usize, end: usize, c: [f32; 2], f: &figure::Frame, reach: f32) {
    let Some(n) = fig.notes.get(i) else { return };
    let p = [f.x_at(c[0]), f.y_at(c[1])];
    match n.kind {
        NoteKind::Measure => {
            // (at the height of the other end there is a time to measure, and no level)
            let timed = n.span.unwrap_or_default().axis == CursorAxis::X;
            let other = fig.ends_of(n)[1 - end.min(1)];
            let (at, on) = fig.snap_end(f, c, timed.then_some(other), reach);
            let n = &mut fig.notes[i];
            *if end == 0 { &mut n.a } else { &mut n.b } = at;
            n.span.get_or_insert_default().on[end] = on;
        }
        NoteKind::Detail if end >= 4 => {
            if let Some(w) = &mut fig.notes[i].detail {
                w.set_corner(end - 4, c, f.plot);
            }
        }
        NoteKind::Arrow | NoteKind::Line => {
            // level with the other end, or straight above it
            let o = f.at(if end == 0 { n.b } else { n.a });
            let far = dist(c, o) > 4.0 * reach;
            // the head of an arrow on the trace it is brought near: a peak, or the line itself
            if n.kind == NoteKind::Arrow
                && end == 1
                && let (at, Some(_)) = fig.snap_end(f, c, None, reach)
            {
                move_handle(&mut fig.notes[i], end, at);
                return;
            }
            let q = [0, 1].map(|k| if far && (c[k] - o[k]).abs() < 0.6 * reach { o[k] } else { c[k] });
            move_handle(&mut fig.notes[i], end, [f.x_at(q[0]), f.y_at(q[1])]);
        }
        _ => move_handle(&mut fig.notes[i], end, p),
    }
}

/// A measuring arrow being drawn, its second end at canvas point `c`: it measures along the way it
/// goes further, at the height or the place of that end.
fn draw_span(fig: &mut Figure, i: usize, c: [f32; 2], f: &figure::Frame, reach: f32) {
    drag_handle(fig, i, 1, c, f, reach);
    let Some([a, b]) = fig.notes.get(i).map(|n| fig.ends_of(n)) else { return };
    let (pa, pb) = (f.at(a), f.at(b));
    let across = (pb[0] - pa[0]).abs() >= (pb[1] - pa[1]).abs();
    let s = fig.notes[i].span.get_or_insert_default();
    (s.axis, s.line) = if across { (CursorAxis::X, b[1]) } else { (CursorAxis::Y, b[0]) };
}

/// What a note made with a click at `c` has of the data there: a measuring arrow the period of the
/// trace, a detail the height of the traces and a place for its window.
fn settle_note(fig: &mut Figure, i: usize, c: [f32; 2], scene: &Scene) {
    let f = &scene.frame;
    match fig.notes.get(i).map(|n| n.kind) {
        Some(NoteKind::Measure) => {
            let (at, on) = fig.snap_end(f, c, None, 45.0 * f.k);
            if let Some(trace) = on
                && let Some(x) = fig.next_like(trace, at[0])
            {
                let n = &mut fig.notes[i];
                (n.a, n.b) = (at, [x, at[1]]);
                n.span = Some(Span { line: at[1], on: [on; 2], trace, ..Span::default() });
            }
        }
        Some(NoteKind::Detail) => {
            fig.fit_detail(i);
            fig.notes[i].detail = Some(fig.place_detail(i, f, &scene.hits));
        }
        _ => {}
    }
}

/// How far to move what is dragged by `d` for it to be in line with something: its edges and its
/// middle with those of the other notes and the plot's middle, within `reach`. And the lines that
/// show it.
fn lined_up(fig: &Figure, scene: &Scene, item: Item, d: [f32; 2], reach: f32) -> ([f32; 2], Vec<[[f32; 2]; 2]>) {
    let none = ([0.0; 2], Vec::new());
    let Some(own) = (match item {
        Item::Note(i) if fig.notes.get(i).is_some_and(|n| matches!(n.kind, NoteKind::Text | NoteKind::Rect | NoteKind::Ellipse)) => item_box(scene, item),
        Item::Detail(_) => item_box(scene, item),
        _ => None,
    }) else {
        return none;
    };
    let b = Bx { x0: own.x0 + d[0], y0: own.y0 + d[1], x1: own.x1 + d[0], y1: own.y1 + d[1] };
    let plot = scene.frame.plot;
    let other = |h: &&figure::Hit| {
        h.seg.is_none()
            && h.item.owner() != item.owner()
            && matches!(h.item, Item::Note(_) | Item::Detail(_) | Item::DotLabel(_) | Item::Legend | Item::Readout | Item::Table)
    };
    let mut boxes: Vec<Bx> = scene.hits.iter().filter(other).map(|h| h.bx).collect();
    let [cx, cy] = plot.center();
    boxes.push(Bx::new(cx, plot.y0, cx, plot.y1));
    boxes.push(Bx::new(plot.x0, cy, plot.x1, cy));
    let (mut by, mut lines) = ([0.0; 2], Vec::new());
    for (k, by) in by.iter_mut().enumerate() {
        let ends = |b: &Bx| if k == 0 { [b.x0, b.center()[0], b.x1] } else { [b.y0, b.center()[1], b.y1] };
        // (the plot's middle line along the way says nothing of the way itself)
        let named = |o: &&Bx| {
            ends(o)[0] < ends(o)[2] - 1.0 && !(if k == 0 { o.x0 <= plot.x0 && o.x1 >= plot.x1 } else { o.y0 <= plot.y0 && o.y1 >= plot.y1 }) || ends(o)[0] == ends(o)[2]
        };
        let near = boxes.iter().filter(named).flat_map(|o| ends(o).into_iter().map(move |v| (v, *o))).flat_map(|(v, o)| ends(&b).map(|e| (v - e, v, o)));
        if let Some((off, v, o)) = near.filter(|(off, ..)| off.abs() <= reach).min_by(|p, q| p.0.abs().total_cmp(&q.0.abs())) {
            *by = off;
            let all = b.union(o);
            lines.push(if k == 0 { [[v, all.y0], [v, all.y1]] } else { [[all.x0, v], [all.x1, v]] });
        }
    }
    (by, lines)
}

fn move_handle(n: &mut Note, end: usize, p: [f64; 2]) {
    match (n.kind, end) {
        (NoteKind::Band, 0) => n.a[0] = p[0],
        (NoteKind::Band, _) => n.b[0] = p[0],
        (_, 0) => n.a = p,
        (_, 1) => n.b = p,
        (_, 2) => {
            n.a[0] = p[0];
            n.b[1] = p[1];
        }
        _ => {
            n.b[0] = p[0];
            n.a[1] = p[1];
        }
    }
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The visible trace nearest to canvas point `c` (vertically, but to a path in any direction).
fn nearest_trace(fig: &Figure, f: &figure::Frame, c: [f32; 2]) -> Option<usize> {
    let x = f.x_at(c[0]);
    fig.visible()
        .filter_map(|(i, t)| {
            if t.path {
                return fig.nearest_sample(t, f, c).map(|(_, d)| (i, d));
            }
            if t.has_bars() {
                return fig.far_from_bar(i, f, c).map(|d| (i, d));
            }
            let v = t.value_on(x, fig.log_x())?;
            let py = if fig.on_right(t) { f.py_r(v) } else { f.py(t.y_of(fig.style, v)) };
            Some((i, (py - c[1]).abs()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
        .or_else(|| fig.visible().next().map(|(i, _)| i))
}

/// Where a box dropped at `c` goes.
fn place_at(f: &figure::Frame, c: [f32; 2]) -> Place {
    let p = f.plot;
    if c[1] > p.y1 + 8.0 * f.k {
        return Place::Below;
    }
    if c[0] > p.x1 {
        return Place::Right;
    }
    match (c[1] < p.center()[1], c[0] < p.center()[0]) {
        (true, true) => Place::TopLeft,
        (true, false) => Place::TopRight,
        (false, true) => Place::BottomLeft,
        (false, false) => Place::BottomRight,
    }
}

/// A note of kind `kind` at canvas point `c`, at a sensible size for a click.
fn default_note(kind: NoteKind, c: [f32; 2], f: &figure::Frame) -> Note {
    let k = f.k;
    let (a, b) = match kind {
        NoteKind::Arrow => ([c[0] - 110.0 * k, c[1] - 70.0 * k], c),
        NoteKind::Line => (c, [c[0] + 140.0 * k, c[1]]),
        NoteKind::Measure => ([c[0] - 90.0 * k, c[1]], [c[0] + 90.0 * k, c[1]]),
        NoteKind::Detail => ([c[0] - 0.05 * f.plot.w(), c[1] - 0.1 * f.plot.h()], [c[0] + 0.05 * f.plot.w(), c[1] + 0.1 * f.plot.h()]),
        NoteKind::Rect | NoteKind::Ellipse => ([c[0] - 80.0 * k, c[1] - 45.0 * k], [c[0] + 80.0 * k, c[1] + 45.0 * k]),
        NoteKind::Band => ([c[0] - 50.0 * k, f.plot.y0], [c[0] + 50.0 * k, f.plot.y1]),
        NoteKind::Text => (c, c),
    };
    let data = |q: [f32; 2]| [f.x_at(q[0]), f.y_at(q[1])];
    let span = (kind == NoteKind::Measure).then(|| Span { line: data(a)[1], ..Span::default() });
    Note { kind, a: data(a), b: data(b), span, text: if kind == NoteKind::Text { "Text".into() } else { String::new() }, ..Note::default() }
}

// --- the view ----------------------------------------------------------------------------------

/// What the user asked the app for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// A part of the record marked on the screen.
    FromArea(Area),
    /// What the view shows: the spectrum in the FFT view, CH2 against CH1 in the XY view, the
    /// sweep in the Bode view, the selected graph in the Graphs view, else the record.
    FromScreen,
    FromSpectrum,
    FromHarmonics,
    FromXy,
    FromPhasors,
    FromBode,
    /// A graph of the Graphs view.
    FromGraph(usize),
    Open,
    /// Traces from a file (a simulation, another record) into the open figure.
    AddFile,
    /// The screen's traces into the open figure: a new record beside the one it has.
    AddScreen,
    /// New data in the place of those the open figure has.
    Update(Fresh),
    Save,
    SaveAs,
    Export(Out),
    /// PNG into the export folder (or Save as when there is none).
    QuickExport,
    Copy,
    /// The words for under the figure in a report.
    CopyCaption,
    /// The window with several figures on one page, and this one onto it.
    Panels,
    ToPanels,
    /// A curve fitted to trace `of`: to the part of it nearest to `near` along the axis.
    Fit {
        of: usize,
        model: Model,
        near: Option<f64>,
    },
    /// A fitted curve once more, to what the cursors mark now.
    FitAgain(usize),
    /// The equation and the values of a fitted curve as a note.
    FitNote(usize, bool),
    FitRows(usize, bool),
    /// One of the theories that suit the figure; none: a formula still to be typed.
    Theory(Option<usize>),
    /// The limits of a standard at the bars of harmonics.
    Limits(husbb::standards::Standard),
    RemoveTrace(usize),
    /// Black ink on white, or back to the theme's colours.
    Ink,
    /// One of the tools above the page.
    Tool(Tool),
    /// The figure's settings for new figures, and those of new figures for it.
    SaveDefaults,
    UseDefaults,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Out {
    Png(f32),
    Svg(Letters),
    Pdf,
}

impl Out {
    fn ext(self) -> &'static str {
        match self {
            Out::Png(_) => "png",
            Out::Svg(_) => "svg",
            Out::Pdf => "pdf",
        }
    }
}

const STRIP_H: f32 = 56.0;
const SIDE_W: f32 = 318.0;
/// More of it where the sections are cards, for their edges.
const CARD_W: f32 = 20.0;

/// The figure view in `area`; returns the page's rectangle on the screen.
pub fn show(app: &mut HusbbApp, ui: &mut Ui, area: Rect, d: Option<&Derived>) -> Rect {
    let strip = Rect::from_min_size(area.min, vec2(area.width(), STRIP_H));
    let body = Rect::from_min_max(pos2(area.left(), strip.bottom()), area.max);
    let has = app.figure.fig.is_some();
    let side_w = if has { (SIDE_W + if theme::p().cards { CARD_W } else { 0.0 }).min(body.width() * 0.42) } else { 0.0 };
    let canvas_r = Rect::from_min_max(body.min, pos2(body.right() - side_w, body.bottom()));
    let side = Rect::from_min_max(pos2(canvas_r.right(), body.top()), body.max);
    let mut act = toolbar(app, ui, strip, d.is_some());
    let app_theme = app.prefs.theme;
    let page = if has {
        let (page, a) = canvas(&mut app.figure, ui, canvas_r, app_theme);
        act = act.or(a);
        act = act.or(inspector(&mut app.figure, ui, side, app_theme, &app.prefs.figure, d.is_some()));
        page
    } else {
        act = act.or(empty(ui, canvas_r, d.is_some()));
        canvas_r
    };
    if let Some(a) = act {
        run(app, a, d);
    }
    sheet::window(app, ui.ctx());
    page
}

fn toolbar(app: &mut HusbbApp, ui: &mut Ui, r: Rect, have_record: bool) -> Option<Act> {
    let t = theme::p();
    ui.painter().rect_filled(r, CornerRadius::ZERO, t.panel);
    ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, t.line));
    let quick_tip = match &app.prefs.export_dir {
        Some(dir) => format!("Save a PNG ({}x) to {} (E)", app.prefs.figure.scale, dir.display()),
        None => "Save as PNG (choose an export folder in Settings for one click)".to_string(),
    };
    let ed = &mut app.figure;
    let mut act = None;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(12.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
    let ui = &mut child;
    ui.spacing_mut().item_spacing.x = 2.0;
    // what the names of the tools take, beside the buttons on the right with theirs
    let named = r.width() >= 1180.0;
    if ed.fig.is_some() {
        for (i, group) in Tool::GROUPS.iter().enumerate() {
            if i > 0 {
                widgets::divider(ui, 24.0);
            }
            for tool in *group {
                if widgets::tool_button(ui, tool.icon(), if named { tool.name() } else { "" }, tool.tip(), ed.tool == *tool, true).clicked() {
                    ed.tool = *tool;
                    ed.drag = None;
                }
            }
        }
        let button = widgets::tool_button(ui, Icon::Curve, if named { "Curve" } else { "" }, curves::TOOL_TIP, false, true);
        if std::mem::take(&mut ed.curves_key) {
            egui::Popup::toggle_id(ui.ctx(), egui::Popup::default_response_id(&button));
        }
        egui::Popup::menu(&button).width(236.0).show(|ui| {
            if let Some(fig) = &ed.fig {
                act = act.or_else(|| curves::menu(ui, fig, None, None));
            }
        });
        widgets::divider(ui, 24.0);
        let word = |w: &'static str| if named { w } else { "" };
        if widgets::tool_button(ui, Icon::Undo, word("Undo"), "Undo (Ctrl+Z)", false, !ed.undo.is_empty()).clicked() {
            ed.undo();
        }
        if widgets::tool_button(ui, Icon::Redo, word("Redo"), "Redo (Ctrl+Y)", false, !ed.redo.is_empty()).clicked() {
            ed.redo();
        }
        if widgets::tool_button(ui, Icon::Fit, word("Fit"), "Fit: the whole record (F, or double-click the plot)", false, true).clicked() {
            ed.fit();
        }
    }
    ui.spacing_mut().item_spacing.x = 6.0;
    // where the room runs out (a narrow window, a large interface) the buttons drop their words
    let gap = ui.spacing().item_spacing.x;
    let room = ui.available_width() - 12.0;
    let [from_l, file_l, export_l] = [["From screen", "File", "Export"], ["", "File", "Export"], [""; 3]]
        .into_iter()
        .find(|set| set.iter().map(|l| widgets::split_width(ui, l) + gap).sum::<f32>() <= room)
        .unwrap_or([""; 3]);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if let Some(dpi) = ed.fig.as_ref().map(|f| f.page().dpi()) {
            let (main, caret) = widgets::split_button(ui, Icon::Export, export_l);
            egui::Popup::menu(&caret).width(290.0).show(|ui| {
                for (label, out) in [
                    ("PNG for reports (2x)...", Out::Png(2.0)),
                    ("PNG (1x)...", Out::Png(1.0)),
                    ("PNG for print and posters (4x)...", Out::Png(4.0)),
                    ("SVG, vector...", Out::Svg(app.prefs.figure.letters)),
                    ("PDF, vector (LaTeX, print)...", Out::Pdf),
                ] {
                    let mut button = egui::Button::new(label);
                    if let Out::Png(scale) = out {
                        button = button.shortcut_text(format!("{:.0} dpi", dpi * scale));
                    }
                    if ui.add(button).clicked() {
                        act = Some(Act::Export(out));
                        ui.close();
                    }
                }
                ui.separator();
                if ui.add(egui::Button::new("Copy image").shortcut_text("Ctrl+C")).clicked() {
                    act = Some(Act::Copy);
                    ui.close();
                }
                if ui.button("Copy caption").on_hover_text(CAPTION_TIP).clicked() {
                    act = Some(Act::CopyCaption);
                    ui.close();
                }
            });
            if main.on_hover_text(quick_tip.as_str()).clicked() {
                act = Some(Act::QuickExport);
            }
            caret.on_hover_text("PNG, SVG, PDF or the clipboard");
        }
        let has_fig = ed.fig.is_some();
        let file = widgets::button(ui, Some(Icon::Folder), file_l).on_hover_text("Open, save, add traces from a file, and several figures on one page");
        egui::Popup::menu(&file).width(270.0).show(|ui| {
            let mut item = |ui: &mut Ui, on: bool, label: &str, keys: &str, tip: &str, a: Act| {
                if ui.add_enabled(on, egui::Button::new(label).shortcut_text(keys)).on_hover_text(tip).clicked() {
                    act = Some(a);
                    ui.close();
                }
            };
            item(ui, true, "Open...", "Ctrl+O", "A saved figure (.husbbfig), data (CSV, TXT) or an LTspice export, as a new figure", Act::Open);
            item(ui, has_fig, "Save", "Ctrl+S", "The figure to edit later (.husbbfig)", Act::Save);
            item(ui, has_fig, "Save as...", "", "", Act::SaveAs);
            ui.separator();
            item(ui, has_fig, "Add traces from a file...", "", ADD_FILE_TIP, Act::AddFile);
            ui.separator();
            item(ui, true, "Page of panels...", "", sheet::TIP, Act::Panels);
            item(ui, has_fig, "Add to the page of panels", "", "This figure as the next panel; then make another and add that", Act::ToPanels);
        });
        let (main, caret) = widgets::split_button(ui, Icon::Camera, from_l);
        egui::Popup::menu(&caret).width(250.0).show(|ui| {
            for (a, label, tip, on) in [
                (Act::FromScreen, "Scope screen", "The record with its cursors, markers and measurements", have_record),
                (Act::FromSpectrum, "Spectrum (FFT)", "dBV against frequency, the peaks and the distortion", have_record),
                (Act::FromHarmonics, "Harmonics", "A bar for each harmonic: its share of the fundamental, with the THD", have_record),
                (Act::FromXy, "XY", "CH2 against CH1: a Lissajous figure, a characteristic", have_record),
                (Act::FromPhasors, "Phasors", "The fundamentals as arrows, RMS value and angle; with a voltage and a current the impedance too", have_record),
                (Act::FromBode, "Bode sweep", "Gain and phase against frequency, the -3 dB points and the margins", true),
            ] {
                if ui.add_enabled(on, egui::Button::new(label)).on_hover_text(tip).clicked() {
                    act = Some(a);
                    ui.close();
                }
            }
            ui.separator();
            let of = ed.fig.as_ref().map_or_else(|| "the screen's traces".into(), update::laid_over);
            if ui.add_enabled(has_fig && have_record, egui::Button::new(format!("Add {of} to this figure"))).on_hover_text(ADD_SCREEN_TIP).clicked() {
                act = Some(Act::AddScreen);
                ui.close();
            }
        });
        if main.on_hover_text("A new figure of the record on the screen, with its cursors, markers and measurements").clicked() && have_record {
            act = Some(Act::FromScreen);
        }
        caret.on_hover_text("From the spectrum, the harmonics, the XY view, the phasors or the Bode sweep");
        if ed.fig.is_some() {
            let name = ed.name().unwrap_or_else(|| "Untitled figure".to_string());
            let text = if ed.dirty { format!("{name} •") } else { name };
            ui.add_space(6.0);
            // the name in what is left of the bar, cut short where it is longer
            let left = ui.available_width() - 12.0;
            if left > 80.0 {
                let galley = egui::WidgetText::from(RichText::new(&text).size(12.5).color(t.muted)).into_galley(
                    ui,
                    Some(egui::TextWrapMode::Truncate),
                    left,
                    egui::TextStyle::Body,
                );
                let (r, resp) = ui.allocate_exact_size(galley.size(), Sense::hover());
                let cut = galley.elided;
                ui.painter().galley(r.min, galley, t.muted);
                if cut {
                    resp.on_hover_text(text);
                }
            }
        }
    });
    act
}

/// No figure yet: what the view is for and how to start.
fn empty(ui: &mut Ui, r: Rect, have_record: bool) -> Option<Act> {
    let t = theme::p();
    ui.painter().rect_filled(r, CornerRadius::ZERO, t.screen);
    let mut act = None;
    use egui::emath::GuiRounding as _;
    let card = Rect::from_center_size(r.center(), vec2(520.0f32.min(r.width() - 40.0), 300.0)).round_to_pixels(ui.pixels_per_point());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(card).layout(Layout::top_down(Align::Center)));
    let ui = &mut child;
    // a page to read and click, not text to mark by dragging
    ui.style_mut().interaction.selectable_labels = false;
    let (ir, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
    icons::paint(ui.painter(), ir, Icon::Figure, t.accent_ink);
    ui.add_space(8.0);
    ui.label(RichText::new("Figures for your reports").font(FontId::new(20.0, theme::semibold())).color(t.ink));
    ui.add_space(6.0);
    ui.label(
        RichText::new(
            "Bring the record on the screen here (or the spectrum, or a Bode sweep), or open a CSV, an LTspice export or a saved figure. Add a title, cursors, tracking dots, notes and arrows, lay a simulation over the measurement, pick the colours, then export PNG, SVG or PDF.",
        )
        .size(13.0)
        .color(t.muted),
    );
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        let w = widgets::width_of_button(ui, Some(Icon::Camera), "From the screen")
            + ui.spacing().item_spacing.x
            + widgets::width_of_button(ui, Some(Icon::Folder), "Open...");
        ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
        if widgets::primary(ui, Some(Icon::Camera), "From the screen", have_record).clicked() {
            act = Some(Act::FromScreen);
        }
        if widgets::button(ui, Some(Icon::Folder), "Open...").clicked() {
            act = Some(Act::Open);
        }
    });
    ui.add_space(12.0);
    let tip = if have_record { "Also: right-click the scope screen and choose Send to figure." } else { "Connect the scope (or start the demo) to take a record first." };
    ui.label(RichText::new(tip).size(12.0).color(t.faint));
    act
}

const NO_PHASORS: &str = "phasors need two traces on that repeat with the same frequency";

/// The page, drawn and edited. Returns its rectangle and anything for the app to do.
fn canvas(ed: &mut FigureEditor, ui: &mut Ui, r: Rect, app_theme: ThemeId) -> (Rect, Option<Act>) {
    let t = theme::p();
    let mut act = None;
    ui.painter().rect_filled(r, CornerRadius::ZERO, theme::mix(t.screen, t.bg, 0.5));
    let Some(fig) = ed.fig.as_ref() else { return (r, None) };
    let theme_id = theme_of(fig, app_theme);
    let (w, h) = (fig.width.max(200) as f32, fig.height.max(150) as f32);
    let status_h = 24.0;
    let m = 20.0;
    let k = ((r.width() - 2.0 * m) / w).min((r.height() - 2.0 * m - status_h) / h).max(0.02);
    let page = Rect::from_center_size(pos2(r.center().x, r.top() + m + (r.height() - 2.0 * m - status_h) / 2.0), vec2(w * k, h * k));
    let pa = ui.painter();
    for (grow, alpha) in [(7.0, 14u8), (4.0, 22), (1.5, 36)] {
        pa.rect_filled(page.expand(grow).translate(vec2(0.0, grow * 0.5)), CornerRadius::same(grow as u8 + 2), Color32::from_black_alpha(alpha));
    }
    let Some(scene) = ed.scene(theme_id) else { return (r, None) };
    let xf = Xf { origin: page.min, k };
    paint_scene(&ui.painter_at(page), &scene, xf);
    pa.rect_stroke(page, CornerRadius::ZERO, Stroke::new(1.0, t.line_strong), StrokeKind::Outside);

    let f = scene.frame;
    let tol = 7.0 / k;
    let id = ui.make_persistent_id("figure-canvas");
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let pointer = ui.input(|i| i.pointer.latest_pos());
    let cp = pointer.map(|p| xf.inv(p));
    let active = resp.hovered() || resp.dragged();
    let in_plot = |c: [f32; 2]| f.plot.contains(c);
    let hover = if active && ed.drag.is_none() { cp.and_then(|c| pick(&scene, ed.sel, c, tol)) } else { None };
    let grip = match (cp, ed.sel, ed.fig.as_ref()) {
        (Some(c), Some(s), Some(fig)) if ed.tool == Tool::Select && active => handles(fig, &f, s).into_iter().find(|(_, p)| dist(*p, c) <= tol * 1.4).map(|(e, _)| e),
        _ => None,
    };

    // the wheel zooms about the pointer: time; with Shift the height; with Ctrl both
    if resp.hovered()
        && ed.drag.is_none()
        && let Some(c) = cp.filter(|c| in_plot(*c))
    {
        let wheel = widgets::wheel(ui);
        if wheel != 0.0 {
            let z = (-wheel as f64 / 50.0 * 0.16).exp();
            let (shift, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
            ed.edit(Some(("view", 0)), |fig| {
                let both = ctrl || fig.has_equal_scales();
                fig.view = zoomed(&f, c, z, [!shift || both, shift || both]);
            });
        }
    }

    // Ctrl: nothing catches
    let (shift, loose) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
    // a drag begins where the button went down
    let primary = resp.drag_started_by(PointerButton::Primary);
    let pan = resp.drag_started_by(PointerButton::Middle) || resp.drag_started_by(PointerButton::Secondary);
    if (primary || pan)
        && ed.drag.is_none()
        && let Some(o) = ui.input(|i| i.pointer.press_origin()).map(|p| xf.inv(p))
    {
        let view = f.view;
        ed.drag = if pan {
            in_plot(o).then(|| {
                ed.snapshot();
                Drag::Pan { view, from: o }
            })
        } else {
            begin_drag(ed, &scene, o, tol)
        };
    }
    if let (Some(drag), Some(c)) = (ed.drag.as_mut(), cp)
        && (resp.dragged() || resp.drag_stopped())
        && let Some(fig) = ed.fig.as_mut()
    {
        ed.guides.clear();
        match drag {
            Drag::Pan { view, from } => {
                let dx = (c[0] - from[0]) as f64 / f.plot.w() as f64;
                let dy = (c[1] - from[1]) as f64 / f.plot.h() as f64;
                let (x0, x1) = figure::axis_shift(view.x0, view.x1, -dx, f.x_log);
                let (y0, y1) = figure::axis_shift(view.y0, view.y1, dy, f.y_log);
                let (r0, r1) = figure::axis_shift(view.r0, view.r1, dy, f.r_log);
                fig.view = View { x0, x1, y0, y1, r0, r1 };
            }
            Drag::Zoom { to, .. } => *to = c,
            Drag::Move { item, last } => {
                let mut d = [c[0] - last[0], c[1] - last[1]];
                let mut c = c;
                if !loose {
                    let (by, lines) = lined_up(fig, &scene, *item, d, 6.0 / k);
                    (d, c) = ([d[0] + by[0], d[1] + by[1]], [c[0] + by[0], c[1] + by[1]]);
                    ed.guides = lines;
                }
                match *item {
                    Item::Note(i) => {
                        if let Some(n) = fig.notes.get_mut(i) {
                            n.shift(&f, d);
                        }
                    }
                    Item::Detail(i) => {
                        if let Some(w) = fig.notes.get_mut(i).and_then(|n| n.detail.as_mut()) {
                            w.shift(d, f.plot);
                        }
                    }
                    Item::Cursor(i) => {
                        let along = fig.on_a_bar(f.x_at(c[0]));
                        if let Some(cu) = fig.cursors.get_mut(i) {
                            cu.at = if cu.axis == CursorAxis::X { along } else { f.y_at(c[1]) };
                        }
                    }
                    Item::Dot(i) => {
                        let at = fig.dots.get(i).map(|d| fig.place_on(d.trace, &f, c));
                        if let (Some(d), Some(at)) = (fig.dots.get_mut(i), at) {
                            d.x = at;
                        }
                    }
                    _ => {}
                }
                *last = c;
            }
            Drag::Label { dot, grab } => {
                let at = fig.dots.get(*dot).and_then(|d| fig.dot_point(d)).map(|(x, y, _)| f.at([x, y]));
                if let (Some(at), Some(d)) = (at, fig.dots.get_mut(*dot)) {
                    d.offset = Some([(c[0] - grab[0] - at[0]) / f.k, (c[1] - grab[1] - at[1]) / f.k]);
                }
            }
            Drag::Handle { note, end } => {
                drag_handle(fig, *note, *end, c, &f, if loose { 0.0 } else { 10.0 / k });
            }
            Drag::Draw { note } => {
                let reach = if loose { 0.0 } else { 10.0 / k };
                if fig.notes.get(*note).is_some_and(|n| n.kind == NoteKind::Measure) {
                    draw_span(fig, *note, c, &f, reach);
                } else {
                    drag_handle(fig, *note, 1, c, &f, reach);
                }
            }
            Drag::Place { at, .. } => *at = c,
        }
        ed.touch();
    }
    if resp.drag_stopped()
        && let Some(drag) = ed.drag.take()
    {
        ed.guides.clear();
        finish_drag(ed, drag, &scene, shift);
    }

    // clicks
    let click_at = cp.filter(|_| resp.clicked() || resp.secondary_clicked());
    if resp.clicked()
        && let Some(c) = click_at
    {
        click(ed, &scene, c, tol, shift);
    }
    if resp.double_clicked()
        && ed.tool == Tool::Select
        && let Some(c) = cp
    {
        match pick(&scene, None, c, tol) {
            Some(Item::Note(_) | Item::Detail(_) | Item::DotLabel(_)) => ed.focus_text = true,
            Some(Item::Title) => ed.focus_title = true,
            None if in_plot(c) => ed.fit(),
            _ => {}
        }
    }
    if resp.secondary_clicked()
        && let Some(c) = click_at
    {
        if ed.tool == Tool::Zoom {
            zoom_at(ed, &f, c, 2.0);
        } else {
            ed.menu_at = Some(c);
            ed.sel = pick(&scene, ed.sel, c, tol).map(Item::owner);
        }
    }
    if ed.tool != Tool::Zoom {
        resp.context_menu(|ui| {
            if let Some(a) = context_menu(ed, ui, &scene) {
                act = Some(a);
            }
        });
    }

    // what the pointer would do
    if active {
        let icon = match (ed.drag, ed.tool) {
            (Some(Drag::Pan { .. }), _) => CursorIcon::Grabbing,
            (Some(Drag::Place { .. } | Drag::Move { .. } | Drag::Label { .. }), _) => CursorIcon::Grabbing,
            (Some(_), _) => CursorIcon::Crosshair,
            (None, Tool::Select) if grip.is_some() => CursorIcon::Crosshair,
            (None, Tool::Select) if hover.is_some() => CursorIcon::Grab,
            (None, Tool::Select) if cp.is_some_and(in_plot) => CursorIcon::Move,
            (None, Tool::Select) => CursorIcon::Default,
            (None, Tool::Zoom) => CursorIcon::ZoomIn,
            (None, _) => CursorIcon::Crosshair,
        };
        ui.ctx().set_cursor_icon(icon);
    }
    overlay(ed, ui, &scene, xf, hover, page);
    status(ed, ui, r, page, cp.filter(|c| active && in_plot(*c)), &f);
    (page, act)
}

fn begin_drag(ed: &mut FigureEditor, scene: &Scene, o: [f32; 2], tol: f32) -> Option<Drag> {
    let f = scene.frame;
    let inside = f.plot.contains(o);
    let data = [f.x_at(o[0]), f.y_at(o[1])];
    match ed.tool {
        Tool::Select => {
            let fig = ed.fig.as_ref()?;
            let view = f.view;
            if let Some(sel) = ed.sel
                && let Item::Note(i) = sel
                && let Some((end, _)) = handles(fig, &f, sel).into_iter().find(|(_, p)| dist(*p, o) <= tol * 1.4)
            {
                ed.snapshot();
                return Some(Drag::Handle { note: i, end });
            }
            if let Some(item) = pick(scene, ed.sel, o, tol) {
                ed.sel = Some(item.owner());
                return match item {
                    Item::Legend | Item::Readout | Item::Table => Some(Drag::Place { item, from: o, at: o }),
                    Item::Title => None,
                    Item::DotLabel(dot) => {
                        let c = item_box(scene, item)?.center();
                        ed.snapshot();
                        Some(Drag::Label { dot, grab: [o[0] - c[0], o[1] - c[1]] })
                    }
                    _ => {
                        ed.snapshot();
                        Some(Drag::Move { item, last: o })
                    }
                };
            }
            inside.then(|| {
                ed.snapshot();
                Drag::Pan { view, from: o }
            })
        }
        Tool::Zoom => inside.then_some(Drag::Zoom { from: o, to: o }),
        Tool::Text => {
            if !inside {
                return None;
            }
            let i = add_note(ed, default_note(NoteKind::Text, o, &f));
            ed.focus_text = true;
            Some(Drag::Move { item: Item::Note(i), last: o })
        }
        Tool::CursorX | Tool::CursorY => {
            if !inside {
                return None;
            }
            let i = add_cursor(ed, &f, o);
            Some(Drag::Move { item: Item::Cursor(i), last: o })
        }
        Tool::Dot => {
            if !inside {
                return None;
            }
            let i = add_dot(ed, &f, o)?;
            Some(Drag::Move { item: Item::Dot(i), last: o })
        }
        tool => {
            let kind = tool.note()?;
            if !inside {
                return None;
            }
            let mut n = Note { kind, a: data, b: data, text: String::new(), ..Note::default() };
            if kind == NoteKind::Measure {
                let (a, on) = ed.fig.as_ref()?.snap_end(&f, o, None, tol * 1.4);
                (n.a, n.b) = (a, a);
                n.span = Some(Span { line: a[1], on: [on; 2], trace: on.unwrap_or(0), ..Span::default() });
            }
            let i = add_note(ed, n);
            Some(Drag::Draw { note: i })
        }
    }
}

fn finish_drag(ed: &mut FigureEditor, drag: Drag, scene: &Scene, shift: bool) {
    let f = &scene.frame;
    match drag {
        Drag::Zoom { from, to } => {
            let (w, h) = ((to[0] - from[0]).abs(), (to[1] - from[1]).abs());
            if w < 6.0 && h < 6.0 {
                return;
            }
            let (x0, x1) = (f.x_at(from[0].min(to[0])), f.x_at(from[0].max(to[0])));
            let (y0, y1) = (f.y_at(from[1].max(to[1])), f.y_at(from[1].min(to[1])));
            let (r0, r1) = (f.r_at(from[1].max(to[1])), f.r_at(from[1].min(to[1])));
            ed.edit(None, |fig| {
                fig.view = f.view;
                if w >= 6.0 {
                    (fig.view.x0, fig.view.x1) = (x0, x1);
                }
                if h >= 6.0 {
                    (fig.view.y0, fig.view.y1, fig.view.r0, fig.view.r1) = (y0, y1, r0, r1);
                }
                // a stretch of one axis: the other one goes along
                if fig.has_equal_scales() && w.min(h) < 6.0 {
                    fig.view = f.even(fig.view, Some(if w >= 6.0 { CursorAxis::X } else { CursorAxis::Y }));
                }
            });
        }
        Drag::Place { item, from, at } => {
            if dist(from, at) < 4.0 {
                return;
            }
            let place = place_at(f, at);
            ed.edit(None, |fig| match item {
                Item::Legend => fig.legend = place,
                Item::Readout => fig.readout = place,
                Item::Table => fig.table_place = place,
                _ => {}
            });
        }
        Drag::Draw { note } => {
            // a mere click draws it at the usual size
            if let Some(fig) = ed.fig.as_mut()
                && let Some(n) = fig.notes.get_mut(note)
                && dist(f.at(n.a), f.at(n.b)) < 5.0 * f.k
            {
                let at = f.at(n.b);
                *n = default_note(n.kind, at, f);
                settle_note(fig, note, at, scene);
                ed.touch();
            } else if let Some(fig) = ed.fig.as_mut()
                && fig.notes.get(note).is_some_and(|n| n.kind == NoteKind::Detail)
            {
                let window = fig.place_detail(note, f, &scene.hits);
                fig.notes[note].detail = Some(window);
                ed.touch();
            }
            if !shift {
                ed.tool = Tool::Select;
            }
        }
        Drag::Move { item: Item::Note(_) | Item::Cursor(_) | Item::Dot(_), .. } if ed.tool != Tool::Select && !shift => {
            ed.tool = Tool::Select;
        }
        _ => {}
    }
}

fn click(ed: &mut FigureEditor, scene: &Scene, c: [f32; 2], tol: f32, shift: bool) {
    let f = scene.frame;
    let inside = f.plot.contains(c);
    match ed.tool {
        Tool::Select => ed.sel = pick(scene, ed.sel, c, tol).map(Item::owner),
        Tool::Zoom => {
            if inside {
                zoom_at(ed, &f, c, if shift { 2.0 } else { 0.5 });
            }
        }
        Tool::CursorX | Tool::CursorY if inside => {
            add_cursor(ed, &f, c);
        }
        Tool::Dot if inside => {
            add_dot(ed, &f, c);
        }
        tool => {
            let Some(kind) = tool.note().filter(|_| inside) else { return };
            add_default(ed, kind, c, scene);
            ed.focus_text = kind == NoteKind::Text;
        }
    }
    if ed.tool != Tool::Select && ed.tool != Tool::Zoom && !shift && inside {
        ed.tool = Tool::Select;
    }
}

fn zoom_at(ed: &mut FigureEditor, f: &figure::Frame, c: [f32; 2], factor: f64) {
    ed.edit(None, |fig| fig.view = zoomed(f, c, factor, [true, fig.has_equal_scales()]));
}

/// What shows in `f`, `factor` times as much of it about canvas point `c`: along, up or both.
fn zoomed(f: &figure::Frame, c: [f32; 2], factor: f64, [along, up]: [bool; 2]) -> View {
    let mut v = f.view;
    if along {
        (v.x0, v.x1) = figure::axis_zoom(v.x0, v.x1, f.x_at(c[0]), factor, f.x_log);
    }
    if up {
        (v.y0, v.y1) = figure::axis_zoom(v.y0, v.y1, f.y_at(c[1]), factor, f.y_log);
        (v.r0, v.r1) = figure::axis_zoom(v.r0, v.r1, f.r_at(c[1]), factor, f.r_log);
    }
    v
}

fn add_note(ed: &mut FigureEditor, n: Note) -> usize {
    let mut i = 0;
    ed.edit(None, |fig| {
        fig.notes.push(n);
        i = fig.notes.len() - 1;
    });
    ed.sel = Some(Item::Note(i));
    i
}

/// A note of kind `kind` where the page was clicked, in one step.
fn add_default(ed: &mut FigureEditor, kind: NoteKind, c: [f32; 2], scene: &Scene) {
    let n = default_note(kind, c, &scene.frame);
    let i = add_note(ed, n);
    if let Some(fig) = ed.fig.as_mut() {
        settle_note(fig, i, c, scene);
        ed.touch();
    }
}

fn add_cursor(ed: &mut FigureEditor, f: &figure::Frame, c: [f32; 2]) -> usize {
    let axis = if ed.tool == Tool::CursorY { CursorAxis::Y } else { CursorAxis::X };
    let trace = ed.fig.as_ref().and_then(|fig| nearest_trace(fig, f, c)).unwrap_or(0);
    let mut i = 0;
    ed.edit(None, |fig| {
        let at = if axis == CursorAxis::X { fig.on_a_bar(f.x_at(c[0])) } else { f.y_at(c[1]) };
        fig.cursors.push(Cursor { axis, at, trace, ..Cursor::default() });
        i = fig.cursors.len() - 1;
    });
    ed.sel = Some(Item::Cursor(i));
    i
}

fn add_dot(ed: &mut FigureEditor, f: &figure::Frame, c: [f32; 2]) -> Option<usize> {
    let fig = ed.fig.as_ref()?;
    let trace = nearest_trace(fig, f, c)?;
    let x = fig.place_on(trace, f, c);
    let mut i = 0;
    ed.edit(None, |fig| {
        fig.dots.push(Dot { trace, x, label: true, ..Dot::default() });
        i = fig.dots.len() - 1;
    });
    ed.sel = Some(Item::Dot(i));
    Some(i)
}

fn context_menu(ed: &mut FigureEditor, ui: &mut Ui, scene: &Scene) -> Option<Act> {
    let f = &scene.frame;
    let mut act = None;
    let at = ed.menu_at.unwrap_or(f.plot.center());
    let inside = f.plot.contains(at);
    let sel = ed.sel;
    if let Some(item) = sel {
        if matches!(item, Item::Note(_)) && ui.add(egui::Button::new("Duplicate").shortcut_text("Ctrl+D")).clicked() {
            ed.duplicate();
            ui.close();
        }
        if matches!(item, Item::Note(_)) && ui.button("Bring to front").clicked() {
            ed.bring_to_front();
            ui.close();
        }
        if let Item::Dot(i) = item
            && ed.fig.as_ref().is_some_and(|fig| fig.dots.get(i).is_some_and(|d| d.label && d.offset.is_some()))
            && ui.button("Place the label automatically").clicked()
        {
            ed.edit(None, |fig| fig.dots[i].offset = None);
            ui.close();
        }
        if ui.add(egui::Button::new("Delete").shortcut_text("Del")).clicked() {
            ed.delete_selected();
            ui.close();
        }
        ui.separator();
    }
    if inside {
        ui.menu_button("Add here", |ui| {
            ui.set_min_width(150.0);
            let tool = ed.tool;
            let along = match ed.fig.as_ref().map(|f| cursor_place(f, CursorAxis::X)) {
                Some("place") | None => "Cursor".to_string(),
                Some(place) => widgets::capital(&format!("{place} cursor")),
            };
            for (label, t) in [
                ("Text", Tool::Text),
                (along.as_str(), Tool::CursorX),
                ("Level cursor", Tool::CursorY),
                ("Tracking dot", Tool::Dot),
                ("Measuring arrow", Tool::Measure),
                ("Magnified detail", Tool::Detail),
            ] {
                if ui.button(label).clicked() {
                    ed.tool = t;
                    match t {
                        Tool::Text => {
                            add_note(ed, default_note(NoteKind::Text, at, f));
                            ed.focus_text = true;
                        }
                        Tool::Dot => {
                            add_dot(ed, f, at);
                        }
                        Tool::Measure | Tool::Detail => {
                            if let Some(kind) = t.note() {
                                add_default(ed, kind, at, scene);
                            }
                        }
                        _ => {
                            add_cursor(ed, f, at);
                        }
                    }
                    ed.tool = tool;
                    ui.close();
                }
            }
        });
    }
    if inside && let Some(fig) = &ed.fig {
        let near = nearest_trace(fig, f, at).filter(|&i| !fig.traces[i].is_calculated());
        act = act.or_else(|| curves::menu(ui, fig, near, Some(f.x_at(at[0]))));
        ui.separator();
    }
    if ui.add(egui::Button::new("Fit the view").shortcut_text("F")).clicked() {
        ed.fit();
        ui.close();
    }
    if ui.add(egui::Button::new("Copy image").shortcut_text("Ctrl+C")).clicked() {
        act = Some(Act::Copy);
        ui.close();
    }
    if ui.button("Copy caption").on_hover_text(CAPTION_TIP).clicked() {
        act = Some(Act::CopyCaption);
        ui.close();
    }
    if ui.add(egui::Button::new("Export PNG").shortcut_text("E")).clicked() {
        act = Some(Act::QuickExport);
        ui.close();
    }
    act
}

/// The selection, the item under the pointer and the drag in progress, over the page.
fn overlay(ed: &FigureEditor, ui: &Ui, scene: &Scene, xf: Xf, hover: Option<Item>, page: Rect) {
    let t = theme::p();
    let pa = ui.painter_at(page.expand(8.0));
    let accent = if theme::is_floating() { t.accent } else { t.accent_ink };
    let f = scene.frame;
    if let Some(h) = hover.filter(|h| Some(*h) != ed.sel)
        && let Some(b) = item_box(scene, h)
    {
        pa.rect_stroke(xf.r(b).expand(2.0), CornerRadius::same(3), Stroke::new(1.0, accent.gamma_multiply(0.55)), StrokeKind::Outside);
    }
    if let Some(sel) = ed.sel {
        let grips = ed.fig.as_ref().map(|fig| handles(fig, &f, sel)).unwrap_or_default();
        let line = ed
            .fig
            .as_ref()
            .is_some_and(|fig| matches!(sel, Item::Note(i) if fig.notes.get(i).is_some_and(|n| matches!(n.kind, NoteKind::Arrow | NoteKind::Line | NoteKind::Measure))));
        let label = match sel {
            Item::Dot(i) => item_box(scene, Item::DotLabel(i)),
            Item::Note(i) => item_box(scene, Item::Detail(i)),
            _ => None,
        };
        for b in [item_box(scene, sel).filter(|_| !line), label].into_iter().flatten() {
            let r = xf.r(b).expand(3.0);
            let pts = vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            pa.extend(Shape::dashed_line(&pts, Stroke::new(1.2, accent), 5.0, 3.0));
        }
        for (_, g) in grips {
            let c = xf.p(g);
            pa.circle_filled(c, 5.0, Color32::WHITE);
            pa.circle_stroke(c, 5.0, Stroke::new(1.6, accent));
        }
    }
    for [a, b] in &ed.guides {
        pa.line_segment([xf.p(*a), xf.p(*b)], Stroke::new(1.0, accent));
    }
    match ed.drag {
        Some(Drag::Zoom { from, to }) => {
            let r = Rect::from_two_pos(xf.p(from), xf.p(to));
            pa.rect(r, CornerRadius::ZERO, accent.gamma_multiply(0.12), Stroke::new(1.0, accent), StrokeKind::Inside);
        }
        Some(Drag::Place { item, from, at }) => {
            if let Some(b) = item_box(scene, item) {
                let r = xf.r(b).translate(xf.p(at) - xf.p(from));
                pa.rect(r, CornerRadius::same(4), accent.gamma_multiply(0.10), Stroke::new(1.2, accent), StrokeKind::Inside);
                let place = place_at(&f, at);
                widgets::chip(&pa, r.center(), egui::Align2::CENTER_CENTER, place.label(), t.on_accent, accent, None);
            }
        }
        _ => {}
    }
}

/// Under the page: the time and the traces' values at the pointer.
fn status(ed: &FigureEditor, ui: &Ui, r: Rect, page: Rect, at: Option<[f32; 2]>, f: &figure::Frame) {
    let t = theme::p();
    let y = (page.bottom() + r.bottom()) / 2.0 + 2.0;
    let pa = ui.painter();
    let Some(fig) = ed.fig.as_ref() else { return };
    let Some(c) = at else {
        let cm = [fig.print_cm, fig.print_cm * fig.height as f32 / fig.width.max(1) as f32];
        let mut parts = vec![format!("{} × {} px", fig.width, fig.height), format!("prints {:.1} × {:.1} cm", cm[0], cm[1])];
        let wheel = if fig.has_equal_scales() { "wheel: zoom" } else { "wheel: zoom (Shift: height)" };
        parts.extend([wheel, "drag: move", "right-click: menu"].map(String::from));
        // as many of them as there is room for
        let line = |n: usize| pa.layout_no_wrap(parts[..n].join("   ·   "), FontId::proportional(12.0), t.muted);
        let galley = (1..=parts.len()).rev().map(line).find(|g| page.left() + g.size().x < r.right() - 8.0);
        if let Some(g) = galley {
            pa.galley(pos2(page.left(), y - g.size().y / 2.0), g, t.muted);
        }
        return;
    };
    // an axis's title without the unit, which the value has
    let title = |label: &str, or: &str| {
        let label = if chart::names_unit(label) { label.rsplit_once([' ', '\t']).map_or(label, |l| l.0) } else { label }.trim();
        if label.is_empty() { or.to_string() } else { label.to_string() }
    };
    let x = fig.on_a_bar(f.x_at(c[0]));
    let mut values = vec![(title(&fig.x_label, if fig.x_unit == "s" { "Time" } else { "x" }), x, fig.x_unit.as_str())];
    values.extend(fig.visible().filter_map(|(_, tr)| Some((tr.name.clone(), tr.value_on(x, fig.log_x())?, tr.unit.as_str()))));
    if fig.style == Style::Plot && fig.visible().any(|(_, t)| t.path) {
        values.push((title(&fig.y_label, "y"), f.y_at(c[1]), &fig.y_unit));
    }
    // set as in the figure: names with their subscripts, a space before the unit
    let (size, font) = (11.5, husbb::fonts::Font::Mono);
    let mut left = page.left();
    for (name, v, unit) in values {
        let value = husbb::measure::typeset(&chart::fmt_value(v, unit, 4));
        let w = [&name, &value].map(|s| husbb::fonts::width(s, size, font));
        if left + w[0] + w[1] + 30.0 > r.right() {
            paint_words(pa, pos2(left, y + 4.0), "…", size, font, t.muted);
            break;
        }
        paint_words(pa, pos2(left, y + 4.0), &name, size, font, t.muted);
        paint_words(pa, pos2(left + w[0] + 8.0, y + 4.0), &value, size, font, t.ink);
        left += w[0] + w[1] + 30.0;
    }
}

// --- the inspector -----------------------------------------------------------------------------

/// What the inspector changed this frame: one undo step, or part of a run (typing, dragging).
#[derive(Default)]
struct Changes(Option<Option<(&'static str, usize)>>);

impl Changes {
    fn step(&mut self) {
        self.0 = Some(None);
    }
    fn step_if(&mut self, changed: bool) {
        if changed {
            self.step();
        }
    }
    fn run(&mut self, changed: bool, key: &'static str, i: usize) {
        if changed && self.0.is_none() {
            self.0 = Some(Some((key, i)));
        }
    }
}

fn inspector(ed: &mut FigureEditor, ui: &mut Ui, r: Rect, app_theme: ThemeId, prefs: &FigurePrefs, have_record: bool) -> Option<Act> {
    let t = theme::p();
    ui.painter().rect_filled(r, CornerRadius::ZERO, t.panel);
    ui.painter().line_segment([r.left_top(), r.left_bottom()], Stroke::new(1.0, t.line));
    let fitted = ed.cache.as_ref().map(|c| c.2.fitted).unwrap_or_default();
    let frame = ed.frame();
    let fig = ed.fig.as_mut()?;
    let mut ask = None;
    let look = look_of(fig, app_theme);
    // in black ink, the line and the marks each trace was given
    let inked = ed.cache.as_ref().filter(|_| fig.mono).and_then(|c| c.2.inked.as_ref().map(|i| i.0.traces.clone())).unwrap_or_default();
    let before = fig.clone();
    let from = update::Sources::new(have_record, &ed.path, &ed.data);
    let mut ch = Changes::default();
    let mut sel = ed.sel;
    let (mut focus_text, mut focus_title) = (std::mem::take(&mut ed.focus_text), std::mem::take(&mut ed.focus_title));
    let show = ed.show_trace.take();
    if show.is_some() {
        widgets::reveal_section(ui.ctx(), "fig-traces");
    }
    let mut todo: Option<fn(&mut FigureEditor)> = None;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(1.0, 0.0))).layout(Layout::top_down(Align::Min)));
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut child, |ui| {
        egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 14, top: 10, bottom: 12 }).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if let Some(item) = sel.filter(|s| exists(fig, *s)) {
                selection(ui, fig, item, &look, &mut ch, &mut focus_text, &mut focus_title, &mut todo);
            } else {
                sel = None;
            }
            ask = ask.take().or(page_section(ui, fig, app_theme, prefs, &mut ch, focus_title));
            traces_section(ui, fig, &look, &inked, &mut ch, from, show, &mut ask);
            boxes_section(ui, fig, fitted, &mut ch);
            // (of the one that is selected they are above)
            if sel != Some(Item::Table) {
                let shown = fig.table.iter().filter(|r| !r.hidden).count();
                widgets::group(ui, "fig-table", "Table", Some(&shown.to_string()), None, false, |ui| table::rows(ui, fig, &look, &mut ch));
            }
            if fig.style == Style::Plot {
                axes_section(ui, fig, frame, &mut ch);
            }
        });
    });
    ed.sel = sel;
    ed.focus_text = focus_text && ed.focus_text;
    if let Some(key) = ch.0 {
        ed.checkpoint(before, key);
    }
    if let Some(f) = todo {
        f(ed);
    }
    ask
}

/// A slider and its value in the width left on the row.
fn fit_slider(ui: &mut Ui) {
    ui.spacing_mut().slider_width = (ui.available_width() - 76.0).max(60.0);
}

/// A text box for a number with its unit ("1.5 ms"); the value once typed in.
fn si_field(ui: &mut Ui, id: egui::Id, value: f64, unit: &str) -> Option<f64> {
    let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| chart::fmt_value(value, unit, 5));
    let resp = ui.add(egui::TextEdit::singleline(&mut text).id(id).font(theme::mono(12.5)).desired_width(f32::INFINITY));
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    }
    if resp.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        return parse_si(&text, unit);
    }
    None
}

const SWATCH: f32 = 21.0;

fn swatch(ui: &mut Ui, c: Rgba, on: bool, square: bool, tip: &str) -> egui::Response {
    let t = theme::p();
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::click());
    let pa = ui.painter();
    let inner = r.shrink(4.0);
    let ring = if on {
        Some(Stroke::new(1.8, t.ink))
    } else if resp.hovered() {
        Some(Stroke::new(1.0, t.muted))
    } else {
        None
    };
    if square {
        pa.rect(inner, CornerRadius::same(3), c32(c), Stroke::new(1.0, t.line_strong), StrokeKind::Outside);
        if let Some(s) = ring {
            pa.rect_stroke(r.shrink(1.0), CornerRadius::same(5), s, StrokeKind::Inside);
        }
    } else {
        pa.circle(inner.center(), inner.width() / 2.0, c32(c), Stroke::new(1.0, t.line_strong));
        if let Some(s) = ring {
            pa.circle_stroke(r.center(), r.width() / 2.0 - 1.0, s);
        }
    }
    resp.on_hover_text(tip)
}

/// The colour of a cursor, a dot or a note under its label; nothing where all is black.
fn colour_field(ui: &mut Ui, value: &mut Option<Rgba>, auto: Rgba, look: &Look) -> bool {
    if look.mono {
        return false;
    }
    ui.label(RichText::new("Colour").size(12.5).color(theme::p().muted));
    colour_row(ui, value, auto, look)
}

/// The theme's colour (square), the offered colours and any colour; true when changed.
fn colour_row(ui: &mut Ui, value: &mut Option<Rgba>, auto: Rgba, look: &Look) -> bool {
    let mut changed = false;
    // one row: the theme's colour, as many others as fit and the picker
    let fit = ((ui.available_width() / (SWATCH + 1.0)).floor() as usize).saturating_sub(2).clamp(4, 11);
    let offered: Vec<Rgba> = swatches(look).into_iter().filter(|c| *c != auto).take(fit).collect();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(1.0, 1.0);
        if swatch(ui, auto, value.is_none(), true, "The theme's colour: follows the theme").clicked() && value.is_some() {
            *value = None;
            changed = true;
        }
        for &c in &offered {
            if swatch(ui, c, *value == Some(c), false, &c.hex()).clicked() {
                *value = Some(c);
                changed = true;
            }
        }
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::click());
        let custom = value.is_some_and(|v| v != auto && !offered.contains(&v));
        let t = theme::p();
        icons::paint(ui.painter(), r.shrink(3.0), Icon::Palette, if resp.hovered() || custom { t.ink } else { t.muted });
        if custom {
            ui.painter().circle_stroke(r.center(), r.width() / 2.0 - 1.0, Stroke::new(1.8, t.ink));
        }
        let resp = resp.on_hover_text("Any colour");
        egui::Popup::from_toggle_button_response(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            let mut c = c32(value.unwrap_or(auto));
            if egui::color_picker::color_picker_color32(ui, &mut c, egui::color_picker::Alpha::Opaque) {
                *value = Some(rgba(c));
                changed = true;
            }
        });
    });
    changed
}

#[allow(clippy::too_many_arguments)]
fn selection(
    ui: &mut Ui,
    fig: &mut Figure,
    item: Item,
    look: &Look,
    ch: &mut Changes,
    focus_text: &mut bool,
    focus_title: &mut bool,
    todo: &mut Option<fn(&mut FigureEditor)>,
) {
    let title = match item {
        Item::Note(i) | Item::Detail(i) => fig.notes.get(i).map_or("Note", |n| n.kind.label()).to_string(),
        Item::Cursor(i) => format!("Cursor {} ({})", fig.cursor_name(i), cursor_place(fig, fig.cursors[i].axis)),
        Item::Dot(_) | Item::DotLabel(_) => "Tracking dot".into(),
        Item::Legend => "Legend".into(),
        Item::Readout => "Cursor read-out".into(),
        Item::Table => "Table".into(),
        Item::Title => "Title".into(),
    };
    widgets::group(ui, "fig-selection", &title, Some("selected"), Some(look_accent()), true, |ui| {
        match item {
            Item::Note(i) | Item::Detail(i) => note_props(ui, fig, i, look, ch, focus_text),
            Item::Cursor(i) => cursor_props(ui, fig, i, look, ch),
            Item::Dot(i) | Item::DotLabel(i) => dot_props(ui, fig, i, look, ch, focus_text),
            Item::Legend => {
                place_row(ui, "Place", &mut fig.legend, &Place::LEGEND, ch);
                widgets::about(ui, DRAG_HINT);
            }
            Item::Readout => {
                place_row(ui, "Place", &mut fig.readout, &Place::READOUT, ch);
                widgets::about(ui, DRAG_HINT);
            }
            Item::Table => {
                place_row(ui, "Place", &mut fig.table_place, &Place::TABLE, ch);
                widgets::about(ui, DRAG_HINT);
                stats_check(ui, fig, ch);
                ui.add_space(2.0);
                table::rows(ui, fig, look, ch);
            }
            Item::Title => {
                *focus_title = true;
            }
        }
        ui.horizontal(|ui| {
            if matches!(item, Item::Note(_)) {
                if widgets::button(ui, Some(Icon::Copy), "Duplicate").on_hover_text("Ctrl+D").clicked() {
                    *todo = Some(FigureEditor::duplicate);
                }
                if widgets::button(ui, None, "To front").clicked() {
                    *todo = Some(FigureEditor::bring_to_front);
                }
            }
            if widgets::button(ui, Some(Icon::Trash), "Delete").on_hover_text("Del").clicked() {
                *todo = Some(FigureEditor::delete_selected);
            }
        });
    });
}

const DRAG_HINT: &str = "Drag it on the page to another corner.";

fn look_accent() -> Color32 {
    let t = theme::p();
    if theme::is_floating() { t.accent } else { t.accent_ink }
}

fn note_props(ui: &mut Ui, fig: &mut Figure, i: usize, look: &Look, ch: &mut Changes, focus: &mut bool) {
    let page = fig.page();
    let x_unit = fig.x_unit.clone();
    let mut fit = false;
    let Some(n) = fig.notes.get_mut(i) else { return };
    let hint = match n.kind {
        NoteKind::Measure => "Name: T, t_r, V_{pp} (empty: \u{394}t, \u{394}V)",
        NoteKind::Detail => "Title of the detail",
        _ => "Text (a new line with Enter)",
    };
    let r = symbols::lines(ui, &mut n.text, hint, std::mem::take(focus));
    if r.changed() {
        // one's own words now: they stay when the curve is fitted again
        n.fit = None;
        ch.run(true, "note-text", i);
    }
    match n.kind {
        NoteKind::Measure => span_props(ui, n, x_unit == "s", ch),
        NoteKind::Detail => fit = detail_props(ui, n, ch),
        _ => {}
    }
    widgets::row(ui, "Text size", |ui| {
        fit_slider(ui);
        let mut pt = page.note_points(n.size);
        let tenths = |v: f32| (v * 10.0).round() / 10.0;
        let range = tenths(page.note_points(10.0))..=tenths(page.note_points(48.0));
        let r = ui.add(slider(&mut pt, range, 0.1).fixed_decimals(1).suffix(" pt")).on_hover_text("As printed, like the size of the labels");
        if r.changed() {
            n.size = page.note_size(pt);
        }
        ch.run(r.changed(), "note-size", i);
    });
    let auto = match n.kind {
        NoteKind::Band => look.highlight,
        _ => look.note,
    };
    if colour_field(ui, &mut n.color, auto, look) {
        // a colour that was chosen is to be seen
        n.plain_edge &= n.kind != NoteKind::Text;
        ch.run(true, "note-colour", i);
    }
    let kind = n.kind;
    let drawn = !matches!(kind, NoteKind::Text | NoteKind::Band);
    let look_of = |ui: &mut Ui, n: &mut Note, ch: &mut Changes| {
        if drawn {
            widgets::row(ui, "Line", |ui| {
                fit_slider(ui);
                let r = ui.add(slider(&mut n.width, 0.5..=8.0, 0.25).suffix(" px"));
                ch.run(r.changed(), "note-width", i);
            });
        }
        ui.horizontal_wrapped(|ui| {
            if drawn {
                ch.step_if(widgets::check(ui, &mut n.dashed, "Dashed").changed());
            }
            if matches!(kind, NoteKind::Rect | NoteKind::Ellipse | NoteKind::Detail) {
                ch.step_if(widgets::check(ui, &mut n.fill, "Filled").changed());
            }
            if matches!(kind, NoteKind::Text | NoteKind::Arrow | NoteKind::Line | NoteKind::Measure) {
                ch.step_if(widgets::check(ui, &mut n.boxed, "Text on a box").changed());
                if n.boxed {
                    let mut coloured = !n.plain_edge;
                    let r = widgets::check(ui, &mut coloured, "Coloured edge").on_hover_text("Off: a thin grey edge, like the legend's");
                    n.plain_edge = !coloured;
                    ch.step_if(r.changed());
                }
            }
        });
    };
    // a text has two switches; what is drawn has more, folded
    if drawn {
        let set = match (n.dashed, n.fill) {
            (true, true) => "dashed, filled",
            (true, false) => "dashed",
            (false, true) => "filled",
            _ => "",
        };
        widgets::more(ui, "fig-note", set, |ui| look_of(ui, n, ch));
    } else if kind == NoteKind::Text {
        look_of(ui, n, ch);
    } else if kind == NoteKind::Band {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let mut shade = !n.bare;
            if widgets::check(ui, &mut shade, "Shade").changed() {
                n.bare = !shade;
                // one of the two shows where it is
                n.paint |= n.bare;
                ch.step();
            }
            if widgets::check(ui, &mut n.paint, "Colour the traces").on_hover_text("The part of the traces between its ends in this colour").changed() {
                n.bare &= n.paint;
                ch.step();
            }
        });
    }
    if fit {
        fig.fit_detail(i);
        ch.step();
    }
    position(ui, fig, i, ch);
}

/// Where a note is, to be typed: exact times and levels.
fn position(ui: &mut Ui, fig: &mut Figure, i: usize, ch: &mut Changes) {
    let Some(n) = fig.notes.get(i) else { return };
    let (kind, a, b) = (n.kind, n.a, n.b);
    let rows: &[(&str, usize)] = match kind {
        NoteKind::Text => &[("At", 0)],
        NoteKind::Arrow => &[("Points at", 1), ("Text at", 0)],
        NoteKind::Measure => return,
        _ => &[("From", 0), ("To", 1)],
    };
    // a level is in the units of the first trace that shows
    let of = fig.visible().map(|(k, _)| k).next().unwrap_or(0);
    let mut new: Option<(usize, usize, f64)> = None;
    {
        for &(label, end) in rows {
            let p = if end == 0 { a } else { b };
            let level = Cursor { axis: CursorAxis::Y, at: p[1], trace: of, ..Cursor::default() };
            let (v, unit) = fig.cursor_value(&level);
            widgets::row(ui, label, |ui| {
                let w = if kind == NoteKind::Band { ui.available_width() } else { (ui.available_width() - ui.spacing().item_spacing.x) / 2.0 };
                let mut field = |ui: &mut Ui, axis: usize, value: f64, unit: &str| {
                    ui.allocate_ui(vec2(w, theme::p().control_h), |ui| {
                        let typed = si_field(ui, egui::Id::unique(("fig-note-at", i, end, axis)), value, unit);
                        // (a field only looked into changes nothing)
                        if let Some(v) = typed.filter(|v| chart::fmt_value(*v, unit, 5) != chart::fmt_value(value, unit, 5)) {
                            new = Some((end, axis, v));
                        }
                    });
                };
                field(ui, 0, p[0], &fig.x_unit);
                if kind != NoteKind::Band {
                    field(ui, 1, v, &unit);
                }
            });
        }
    }
    if let Some((end, axis, v)) = new {
        let v = if axis == 0 { v } else { fig.traces.get(of).map_or(v, |t| fig.height_of(t, v)) };
        let n = &mut fig.notes[i];
        (if end == 0 { &mut n.a } else { &mut n.b })[axis] = v;
        ch.step();
    }
}

/// What a measuring arrow measures.
fn span_props(ui: &mut Ui, n: &mut Note, timed: bool, ch: &mut Changes) {
    let (a, b) = (n.a, n.b);
    let had = n.span.unwrap_or_default();
    let mut s = had;
    widgets::row(ui, "Measures", |ui| {
        let across = if timed { "Time" } else { "Across" };
        if widgets::segmented_low(ui, &mut s.axis, &[(CursorAxis::X, across), (CursorAxis::Y, "Level")]) {
            s.line = if s.axis == CursorAxis::X { b[1] } else { b[0] };
            ch.step();
        }
    });
    if timed && s.axis == CursorAxis::X {
        ch.step_if(widgets::check(ui, &mut s.inverse, "Frequency too (1/\u{394}t)").changed());
    }
    if s != had {
        n.span = Some(s);
    }
    let loose = s.on.iter().filter(|on| on.is_none()).count();
    let said = match loose {
        0 => "Both ends are on a trace: the value follows its data.",
        1 => "One end is on a trace; drag the other near one and it catches.",
        _ if a == b => "Drag its ends apart.",
        _ => "Drag an end near a trace and it catches there (Ctrl: not).",
    };
    if loose == 0 {
        widgets::about(ui, said);
    } else {
        widgets::caption(ui, said);
    }
}

/// The window of a detail; true to fit its height to the traces.
fn detail_props(ui: &mut Ui, n: &mut Note, ch: &mut Changes) -> bool {
    if let Some(w) = &mut n.detail {
        ui.horizontal_wrapped(|ui| {
            ch.step_if(widgets::check(ui, &mut w.numbers, "Numbers").on_hover_text("At its grid lines").changed());
            ch.step_if(widgets::check(ui, &mut w.lines, "Lines to it").on_hover_text("From the part it shows").changed());
        });
    }
    let fit = widgets::button(ui, Some(Icon::Fit), "As high as the traces").on_hover_text("Fits the part it shows to the traces there").clicked();
    widgets::about(ui, "Drag the frame to show another part, and the window to where it hides nothing.");
    fit
}

fn cursor_props(ui: &mut Ui, fig: &mut Figure, i: usize, look: &Look, ch: &mut Changes) {
    let Some(c) = fig.cursors.get(i).cloned() else { return };
    let style = fig.style;
    let (value, unit) = match c.axis {
        CursorAxis::X => (c.at, fig.x_unit.clone()),
        CursorAxis::Y => fig.cursor_value(&c),
    };
    let names: Vec<(usize, String)> = fig.traces.iter().enumerate().map(|(k, t)| (k, t.name.clone())).collect();
    let id = ui.make_persistent_id(("fig-cursor-at", i));
    let mut new_at = None;
    let place = widgets::capital(cursor_place(fig, c.axis));
    widgets::row(ui, &place, |ui| {
        if let Some(v) = si_field(ui, id, value, &unit) {
            new_at = Some(v);
        }
    });
    if let Some(v) = new_at {
        // a level in the units of the trace it reads (the right axis's for a trace on it)
        let at = match c.axis {
            CursorAxis::X => fig.on_a_bar(v),
            CursorAxis::Y => fig.traces.get(c.trace).map_or(v, |t| fig.height_of(t, v)),
        };
        fig.cursors[i].at = at;
        ch.step();
    }
    let reads = style == Style::Scope || fig.has_right();
    let c = &mut fig.cursors[i];
    if c.axis == CursorAxis::Y && reads && names.len() > 1 {
        widgets::row(ui, "Reads", |ui| {
            let mut k = c.trace;
            if widgets::combo(ui, "fig-cursor-trace", &mut k, 150.0, &names) {
                // the line stays where it is; it reads the other trace's value
                c.trace = k;
                ch.step();
            }
        });
    }
    if colour_field(ui, &mut c.color, look.cursor, look) {
        ch.run(true, "cursor-colour", i);
    }
    ch.step_if(widgets::check(ui, &mut c.tag, "Value at the axis").on_hover_text("A tag where the line meets the axis").changed());
    if c.tag {
        let r = symbols::line(ui, &mut c.name, "Name: \u{3c4}, t_r, V_{th}...");
        ch.run(r.changed(), "cursor-name", i);
    }
    widgets::about(ui, "Two cursors of a kind read the difference (and 1/Δt) in the read-out.");
}

/// What a cursor on `axis` marks.
fn cursor_place(fig: &Figure, axis: CursorAxis) -> &'static str {
    match (axis, fig.x_unit.as_str()) {
        (CursorAxis::Y, _) => "level",
        (_, "s") => "time",
        (_, "Hz") => "frequency",
        _ => "place",
    }
}

fn dot_props(ui: &mut Ui, fig: &mut Figure, i: usize, look: &Look, ch: &mut Changes, focus_text: &mut bool) {
    let Some(d) = fig.dots.get(i).cloned() else { return };
    let r = symbols::line(ui, &mut fig.dots[i].name, "Name: Vmax, H3, -3 dB...");
    if std::mem::take(focus_text) {
        r.request_focus();
    }
    ch.run(r.changed(), "dot-name", i);
    let names: Vec<(usize, String)> = fig.traces.iter().enumerate().map(|(k, t)| (k, t.name.clone())).collect();
    let id = ui.make_persistent_id(("fig-dot-x", i));
    let x_unit = fig.x_unit.clone();
    let mut new_x = None;
    match fig.traces.get(d.trace) {
        Some(t) if t.path => {
            let last = t.len().saturating_sub(1) as f64;
            widgets::row(ui, "Sample", |ui| {
                let mut at = d.x;
                let r = ui
                    .add(egui::DragValue::new(&mut at).range(0.0..=last).speed(0.2).max_decimals(0))
                    .on_hover_text("Which sample of the path, in the order they were taken");
                new_x = r.changed().then_some(at);
            });
        }
        _ => {
            let along = if fig.x_label.trim().is_empty() { "At".to_string() } else { fig.x_label.clone() };
            widgets::row(ui, &along, |ui| new_x = si_field(ui, id, d.x, &x_unit));
        }
    }
    let mut trace = d.trace;
    widgets::row(ui, "On", |ui| {
        if widgets::combo(ui, "fig-dot-trace", &mut trace, 150.0, &names) {
            ch.step();
        }
    });
    let mut snap: Option<bool> = None;
    ui.horizontal(|ui| {
        if widgets::button(ui, None, "Peak").on_hover_text("Move to the highest point nearby").clicked() {
            snap = Some(true);
        }
        if widgets::button(ui, None, "Trough").on_hover_text("Move to the lowest point nearby").clicked() {
            snap = Some(false);
        }
    });
    if trace != d.trace {
        fig.move_dot(i, trace);
    }
    let (lo, hi) = fig.around(&fig.dots[i], 0.08);
    let found = snap.and_then(|max| fig.traces.get(trace).and_then(|t| t.extreme(lo, hi, max)));
    let dd = &mut fig.dots[i];
    if let Some(x) = new_x {
        dd.x = x;
        ch.step();
    }
    if let Some((x, _)) = found {
        dd.x = x;
        ch.step();
    }
    ch.step_if(widgets::check(ui, &mut dd.label, "Label with the value").changed());
    ch.step_if(widgets::check(ui, &mut dd.drops, "Lines to the axes").on_hover_text("Down to its time and across to its level, with both values at the axes").changed());
    if dd.label && dd.offset.is_some() {
        if widgets::button(ui, None, "Place the label automatically").clicked() {
            dd.offset = None;
            ch.step();
        }
    } else if dd.label {
        widgets::about(ui, "Drag the label on the figure to put it elsewhere.");
    }
    let auto = fig.traces.get(trace).map_or(look.note, |t| look.trace(t));
    let dd = &mut fig.dots[i];
    if colour_field(ui, &mut dd.color, auto, look) {
        ch.run(true, "dot-colour", i);
    }
}

fn place_row(ui: &mut Ui, label: &str, value: &mut Place, options: &[Place], ch: &mut Changes) {
    widgets::row(ui, label, |ui| {
        let items: Vec<(Place, String)> = options.iter().map(|p| (*p, p.label().to_string())).collect();
        let salt = format!("fig-place-{label}-{}", options.len());
        ch.step_if(widgets::combo(ui, &salt, value, 150.0, &items));
    });
}

fn page_section(ui: &mut Ui, fig: &mut Figure, app_theme: ThemeId, prefs: &FigurePrefs, ch: &mut Changes, focus_title: bool) -> Option<Act> {
    let mut act = None;
    widgets::group(ui, "fig-page", "Figure", None, None, true, |ui| {
        let r = symbols::line(ui, &mut fig.title, "Title");
        if focus_title {
            r.request_focus();
        }
        ch.run(r.changed(), "title", 0);
        let r = symbols::line(ui, &mut fig.subtitle, "Subtitle: circuit, conditions...");
        ch.run(r.changed(), "subtitle", 0);
        ui.add_space(2.0);
        widgets::row(ui, "Style", |ui| {
            let mut st = fig.style;
            if widgets::segmented(ui, &mut st, &[(Style::Scope, "Scope"), (Style::Plot, "Plot")]) {
                fig.set_style(st);
                ch.step();
            }
        });
        tip_row(ui, "Ink", INK_TIP, |ui| ch.step_if(widgets::segmented(ui, &mut fig.mono, &INKS)));
        if !fig.mono {
            widgets::row(ui, "Theme", |ui| {
                let mut th = ThemeId::from_key(&fig.theme);
                let mut items: Vec<(Option<ThemeId>, String)> = vec![(None, format!("Like the app ({})", app_theme.label()))];
                items.extend(ThemeId::ALL.iter().map(|t| (Some(*t), t.label().to_string())));
                if widgets::combo(ui, "fig-theme", &mut th, 170.0, &items) {
                    fig.theme = th.map_or_else(String::new, |t| t.key().to_string());
                    ch.step();
                }
            });
        }
        let mut page = fig.page();
        widgets::row(ui, "Size", |ui| ch.step_if(page_combo(ui, "fig-size", &mut page, ui.available_width())));
        small_print(ui, &page);
        fig.set_page(page);
    });
    widgets::group(ui, "fig-print", "Page and text", None, None, false, |ui| {
        let mut page = fig.page();
        widgets::row(ui, "Pixels", |ui| ch.run(page_pixels(ui, &mut page), "size", 0));
        widgets::row(ui, "Printed", |ui| ch.run(print_width(ui, &mut page), "print", 0));
        widgets::row(ui, "Labels", |ui| {
            fit_slider(ui);
            ch.run(label_points(ui, &mut page), "text", 0);
        });
        fig.set_page(page);
        tip_row(ui, "Font", "Sans: Geist. Serif: Liberation Serif, with the metrics of Times New Roman, for a report set in it", |ui| {
            let items: Vec<(Face, &str)> = Face::ALL.iter().map(|f| (*f, f.label())).collect();
            ch.step_if(widgets::segmented(ui, &mut fig.face, &items));
        });
        widgets::row(ui, "Grid", |ui| {
            let items: Vec<(Grid, &str)> = Grid::ALL.iter().map(|g| (*g, g.label())).collect();
            ch.step_if(widgets::segmented(ui, &mut fig.grid, &items));
        });
        ui.add_space(2.0);
        widgets::row(ui, "Title band", |ui| {
            ch.step_if(widgets::toggle(ui, &mut fig.header).on_hover_text("HUSBB  HantekUSBBridge along the top").changed());
        });
        widgets::row(ui, "Signature", |ui| {
            ch.step_if(widgets::toggle(ui, &mut fig.footer).on_hover_text("bugra and github.com/bugragungoz along the bottom").changed());
        });
        if fig.header {
            let r = symbols::line(ui, &mut fig.source, "Source, at the right of the band");
            ch.run(r.changed(), "source", 0);
        }
        ui.add_space(2.0);
        act = defaults::buttons(ui, fig, prefs);
    });
    act
}

const CURVE_TIP: &str = "As sampled: straight lines between the samples.\nSin(x)/x: the band-limited curve through the samples, as the scope draws a fast record.\nSmoothed: for the eye, without the 8-bit steps and with less noise.\nBars: one from zero up to each sample, for amounts such as harmonics or counts; those of several traces stand side by side.\nValues, cursors and dots always read the samples themselves.";

/// A row that explains itself while the mouse is on it.
fn tip_row(ui: &mut Ui, label: &str, tip: &str, body: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| widgets::row(ui, label, body)).response.on_hover_text(tip);
}

/// What a figure is drawn with: the theme's colours, or black alone.
pub const INKS: [(bool, &str); 2] = [(false, "Colour"), (true, "Black and white")];
pub const INK_TIP: &str = "Black and white: black ink on white paper for journals, theses and printers without colour. Each trace gets a line of its own - solid, dashed, dash-dot, dotted or grey - and few samples get marks; the PNG is a greyscale image and the PDF has no colour in it.";

/// A trace's line in the list: shown or not, its line and marks as in the legend, its name, and
/// the button for the rest. True when that was clicked.
fn trace_header(ui: &mut Ui, tr: &mut Trace, inked: Option<&Trace>, i: usize, look: &Look, open: bool, ch: &mut Changes) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let icon = if tr.visible { Icon::Eye } else { Icon::EyeOff };
        if widgets::icon_button(ui, icon, if tr.visible { "Shown: click to hide" } else { "Hidden: click to show" }, 26.0).clicked() {
            tr.visible = !tr.visible;
            ch.step();
        }
        let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
        // black ink, and colours made for the other ground than the panel's, on a slip of paper
        if look.mono || look.dark != theme::p().dark {
            ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(32.0, 16.0)), CornerRadius::same(3), c32(look.plot));
        }
        paint_prims(ui.painter(), &figure::legend_sample(inked.unwrap_or(tr), look), Xf { origin: r.left_center(), k: 1.0 });
        clicked |= resp.clicked();
        ui.scope(|ui| {
            ui.set_max_width(ui.available_width() - 27.0);
            let r = symbols::line(ui, &mut tr.name, "Name");
            ch.run(r.changed(), "trace-name", i);
        });
        let (icon, tip) = if open { (Icon::ChevronDown, "Less") } else { (Icon::ChevronRight, "Colour, line, points and more") };
        clicked |= widgets::icon_button(ui, icon, tip, 22.0).clicked();
    });
    clicked
}

/// How a trace is drawn: what goes between its samples, its line and the marks on them. Returns
/// the curve that was chosen.
fn trace_line(ui: &mut Ui, tr: &mut Trace, inked: Option<&Trace>, i: usize, counts: bool, ch: &mut Changes) -> Option<Curve> {
    const COMBO: f32 = 124.0;
    let mut curve = tr.curve;
    tip_row(ui, "Curve", CURVE_TIP, |ui| {
        // (a formula has a value everywhere, but beside bars that are counted one for each)
        let bars = (!tr.path && (counts || !tr.is_calculated())).then_some(Curve::Bars);
        let items: Vec<(Curve, String)> = Curve::LINES.iter().copied().chain(bars).map(|c| (c, c.label().to_string())).collect();
        widgets::combo(ui, &format!("fig-curve-{i}"), &mut curve, COMBO, &items);
        if curve == Curve::Smooth {
            let r = ui
                .add(egui::DragValue::new(&mut tr.smooth).range(0.5..=60.0).speed(0.1).max_decimals(1).suffix(" smp"))
                .on_hover_text("How many samples wide the smoothing is: wider hides more of the steps and the noise, and rounds the edges more");
            ch.run(r.changed(), "trace-smooth", i);
        }
    });
    let chosen = Some(curve).filter(|c| *c != tr.curve);
    if tr.has_bars() {
        ch.step_if(widgets::check(ui, &mut tr.values, "Values over the bars").on_hover_text(VALUES_TIP).changed());
        return chosen;
    }
    tip_row(ui, "Line", "Auto: solid; in black and white a pattern or a grey of its own, so the traces stay apart", |ui| {
        let auto = |l: LineStyle| inked.filter(|_| l == LineStyle::Auto).map(|t| format!("Auto: {}", t.line.label().to_lowercase()));
        let items: Vec<(LineStyle, String)> = LineStyle::ALL.iter().map(|l| (*l, auto(*l).unwrap_or_else(|| l.label().to_string()))).collect();
        ch.step_if(widgets::combo(ui, &format!("fig-line-{i}"), &mut tr.line, COMBO, &items));
        let r = ui.add(egui::DragValue::new(&mut tr.width).range(0.5..=8.0).speed(0.05).max_decimals(2).suffix(" px"));
        ch.run(r.changed(), "trace-width", i);
    });
    tip_row(ui, "Points", MARKS_TIP, |ui| {
        // each closed shape filled and open
        let items: Vec<((Marker, bool), String)> = Marker::ALL
            .iter()
            .flat_map(|m| {
                let open = m.is_closed().then(|| ((*m, true), format!("Open {}", m.label().to_lowercase())));
                [Some(((*m, false), m.label().to_string())), open]
            })
            .flatten()
            .collect();
        let mut mark = (tr.marker, tr.hollow && tr.marker.is_closed());
        if widgets::combo(ui, &format!("fig-marks-{i}"), &mut mark, COMBO, &items) {
            (tr.marker, tr.hollow) = mark;
            ch.step();
        }
        if tr.marker.is_shape() {
            let r = ui.add(egui::DragValue::new(&mut tr.mark_size).range(4.0..=40.0).speed(0.1).max_decimals(1).suffix(" px"));
            ch.run(r.changed(), "trace-marks", i);
        }
    });
    if !tr.path {
        ch.step_if(widgets::check(ui, &mut tr.area, "Filled to zero").on_hover_text(AREA_TIP).changed());
    }
    chosen
}

const VALUES_TIP: &str = "What each bar stands for, above it. Where they do not all have room, the highest bars have theirs; the axis and the table tell the rest";

const AREA_TIP: &str = "The area under the trace in a light tint of its colour, as in a histogram; to the bottom of the plot for decibels and on a log axis";

const MARKS_TIP: &str = "Auto: a dot on each sample where they are few and far apart.\nA shape marks every sample while they stand apart, and places along the line where there are too many.\nMarks without a line show measured points beside a calculated curve.";

#[allow(clippy::too_many_arguments)]
fn traces_section(
    ui: &mut Ui,
    fig: &mut Figure,
    look: &Look,
    inked: &[Trace],
    ch: &mut Changes,
    from: update::Sources,
    show: Option<(usize, bool)>,
    ask: &mut Option<Act>,
) {
    let n = fig.traces.len();
    let style = fig.style;
    let mut to_right: Vec<(usize, bool)> = Vec::new();
    let mut line_up: Option<usize> = None;
    let mut drawn: Option<(usize, Curve)> = None;
    // a trace from elsewhere (a simulation, another record) can be moved along a linear axis
    let span = fig.view.x1 - fig.view.x0;
    let (x_unit, log_x) = (fig.x_unit.clone(), fig.log_x());
    let home = |t: &Trace| (t.data.x.first().map(|x| x - t.shift), t.data.x.last().map(|x| x - t.shift));
    let first = fig.traces.first().map(home);
    // what the names in a formula stand for, and whether cursors mark what a curve is fitted to
    let names = if fig.traces.iter().any(Trace::is_calculated) { curves::legend_of_names(fig) } else { String::new() };
    let marked = fig.marked_span().is_some();
    let told: Vec<[bool; 2]> = (0..n).map(|i| fig.fit_told(i)).collect();
    let counts = fig.counts();
    let mut renamed: Option<(usize, String)> = None;
    // (its traces share their samples: a copy to read from while they are changed costs nothing)
    let whole = fig.clone();
    let mut taken = None;
    widgets::group(ui, "fig-traces", "Traces", Some(&n.to_string()), None, true, |ui| {
        let mut above = false;
        for (i, tr) in fig.traces.iter_mut().enumerate() {
            // a single trace shows all there is to set; of more, the ones that are opened
            let id = ui.make_persistent_id(("fig-trace-open", i));
            let mut open = ui.data(|d| d.get_temp(id)).unwrap_or(n == 1);
            let asked = show.filter(|(k, _)| *k == i);
            if asked.is_some() {
                open = true;
                ui.data_mut(|d| d.insert_temp(id, true));
            }
            if above {
                ui.separator();
            }
            let top = ui.cursor().top();
            let was = tr.name.clone();
            if trace_header(ui, tr, inked.get(i), i, look, open, ch) {
                open = !open;
                ui.data_mut(|d| d.insert_temp(id, open));
            }
            if tr.name != was {
                renamed = Some((i, was));
            }
            above = open;
            if !open {
                continue;
            }
            if !look.mono && colour_row(ui, &mut tr.color, look.role(tr.role), look) {
                ch.run(true, "trace-colour", i);
            }
            if let Some(a) = curves::props(ui, tr, i, told[i], &names, &x_unit, asked.is_some_and(|a| a.1), ch) {
                *ask = Some(a);
            }
            if let Some(c) = trace_line(ui, tr, inked.get(i), i, counts, ch) {
                drawn = Some((i, c));
            }
            if style == Style::Plot {
                tip_row(ui, "Axis", "A trace in other units (the phase beside the gain) reads best on an axis of its own at the right", |ui| {
                    let mut right = tr.right;
                    if widgets::segmented(ui, &mut right, &[(false, "Left"), (true, "Right")]) {
                        to_right.push((i, right));
                    }
                });
            } else {
                widgets::row(ui, "Scale", |ui| {
                    let text = format!("{}/div", si(tr.per_div, &tr.unit));
                    let s = widgets::spin(ui, ("fig-vdiv", i), &text, 124.0, None);
                    if s.step != 0 {
                        tr.per_div = step_125(tr.per_div, s.step);
                        ch.step();
                    }
                });
                widgets::row(ui, "Position", |ui| {
                    let r = ui.add(egui::DragValue::new(&mut tr.offset).range(-12.0..=12.0).speed(0.02).max_decimals(2).suffix(" div"));
                    ch.run(r.changed(), "trace-offset", i);
                });
            }
            // (a fitted curve is where it was fitted)
            let fitted = tr.calc.as_ref().is_some_and(|c| c.fit.is_some());
            if !log_x && !tr.path && !fitted && !tr.has_bars() && (tr.shift != 0.0 || Some(home(tr)) != first) {
                widgets::row(ui, "Shift", |ui| {
                    let mut s = tr.shift;
                    let unit = x_unit.clone();
                    let r = ui
                        .add(
                            egui::DragValue::new(&mut s)
                                .speed((span.abs() / 400.0).max(1e-15))
                                .custom_formatter(move |v, _| husbb::measure::si_sig(v, &unit, 4, true))
                                .custom_parser(|text| husbb::measure::parse_si(text, "")),
                        )
                        .on_hover_text(SHIFT_TIP);
                    if r.changed() {
                        tr.shift_to(s);
                        ch.run(true, "trace-shift", i);
                    }
                    if tr.shift != 0.0 && widgets::icon_button(ui, Icon::Reset, "Back to where it came from", 22.0).clicked() {
                        tr.shift_to(0.0);
                        ch.step();
                    }
                    if ui.small_button("Line up").on_hover_text("Moves the trace to where it matches the measured trace it is most like").clicked() {
                        line_up = Some(i);
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                taken = table::measure_button(ui, &whole, Some(i)).or(taken);
                if !tr.is_calculated() {
                    let fit = widgets::button(ui, Some(Icon::Curve), "Fit a curve").on_hover_text(FIT_TIP);
                    egui::Popup::menu(&fit).width(236.0).show(|ui| {
                        if let Some(a) = curves::models(ui, &x_unit, marked, i, None) {
                            *ask = Some(a);
                        }
                    });
                }
                if n > 1 && widgets::button(ui, Some(Icon::Trash), "Remove").on_hover_text("Takes the trace off the figure").clicked() {
                    *ask = Some(Act::RemoveTrace(i));
                }
            });
            if asked.is_some() {
                let r = ui.max_rect();
                ui.scroll_to_rect(Rect::from_min_max(pos2(r.left(), top), pos2(r.right(), ui.cursor().top())), None);
            }
        }
        if above {
            ui.separator();
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let add = widgets::button(ui, Some(Icon::Plus), "Add traces")
                .on_hover_text("Measured against simulated, before against after: traces from a file or the screen, or a theory");
            egui::Popup::menu(&add).width(270.0).show(|ui| {
                if ui.button("From a file... (CSV, TXT, LTspice)").on_hover_text(ADD_FILE_TIP).clicked() {
                    *ask = Some(Act::AddFile);
                    ui.close();
                }
                if ui.add_enabled(from.record, egui::Button::new(widgets::capital(&update::laid_over(fig)))).on_hover_text(ADD_SCREEN_TIP).clicked() {
                    *ask = Some(Act::AddScreen);
                    ui.close();
                }
                ui.menu_button("Theory", |ui| {
                    ui.set_width(230.0);
                    if let Some(a) = curves::theories(ui, fig) {
                        *ask = Some(a);
                    }
                });
            });
            let new = widgets::button(ui, Some(Icon::Update), "Update").on_hover_text(update::TIP);
            egui::Popup::menu(&new).width(270.0).show(|ui| {
                if let Some(a) = update::menu(ui, fig, from) {
                    *ask = Some(a);
                }
            });
        });
    });
    if let Some((i, was)) = renamed {
        fig.follow_name(i, &was);
    }
    if let Some((i, q, on)) = taken {
        fig.take(i, q, on);
        ch.step();
    }
    for (i, right) in to_right {
        fig.set_right(i, right);
        ch.step();
    }
    if let Some((i, c)) = drawn {
        fig.set_curve(i, c);
        ch.step();
    }
    if let Some(i) = line_up
        && let Some((d, _)) = figure::align_shift(fig, i, i..i + 1)
    {
        fig.traces[i].shift_to(d);
        figure::match_scales(fig, i..i + 1);
        ch.step();
    }
}

const FIT_TIP: &str = "A time constant, a frequency, a corner frequency or a slope out of the measurement: the curve goes over the trace, its values into its settings and, with a click, onto the figure";

const ADD_FILE_TIP: &str = "Adds the traces of a CSV or TXT file - an LTspice export (File > Export data as text), another program's data or another HUSBB record - to this figure, to compare: a simulation goes on dashed, each trace in a colour of its own";
const CAPTION_TIP: &str = "Words for under the figure in a report: its title, the traces with their scales and the values of its table";
const ADD_SCREEN_TIP: &str = "What the scope has now, beside what the figure has: before and after a change, with and without a load. A figure of a spectrum or of harmonics gets the present ones";
const SHIFT_TIP: &str = "Moves the trace along the time axis, to line it up with the others (a simulation that starts at 0, a record triggered elsewhere). Drag, or type a value such as 1.5m";

fn boxes_section(ui: &mut Ui, fig: &mut Figure, fitted: figure::Fitted, ch: &mut Changes) {
    widgets::group(ui, "fig-boxes", "Legend and read-outs", None, None, false, |ui| {
        place_row(ui, "Legend", &mut fig.legend, &Place::LEGEND, ch);
        if fig.legend_at() != fig.legend {
            widgets::caption(ui, "One trace, and its axis or the title has its name: no legend beside it.");
        }
        place_row(ui, "Read-out", &mut fig.readout, &Place::READOUT, ch);
        if !fig.table.is_empty() {
            place_row(ui, "Table", &mut fig.table_place, &Place::TABLE, ch);
            stats_check(ui, fig, ch);
        }
        // what the page's size and the text size left no room for
        let mut gave: Vec<String> = Vec::new();
        if fitted.lean {
            gave.push("the table without mean, min and max".into());
        }
        match fitted.moved {
            Some(Place::Below) => gave.push("the table under the plot".into()),
            Some(Place::Right) => gave.push("the table beside the plot".into()),
            _ => {}
        }
        if fitted.scale < 0.97 {
            gave.push(format!("boxes at {:.0} % of their size", fitted.scale * 100.0));
        }
        if fitted.info_left_out {
            gave.push("no room for the scope's settings".into());
        }
        if !gave.is_empty() {
            widgets::caption(ui, format!("To fit the page: {}. A larger page or smaller text gives them room.", gave.join(", ")));
        }
        if !fig.info.is_empty() {
            ch.step_if(widgets::check(ui, &mut fig.show_info, "The scope's settings under the plot").changed());
        }
    });
}

/// The statistics of what was measured, where the record had them.
fn stats_check(ui: &mut Ui, fig: &mut Figure, ch: &mut Changes) {
    if fig.table.iter().any(|r| !r.stats.is_empty()) {
        ch.step_if(widgets::check(ui, &mut fig.table_stats, "Mean, min and max in the table").changed());
    }
}

/// `shown`: the figure as it was last drawn.
fn axes_section(ui: &mut Ui, fig: &mut Figure, shown: Option<figure::Frame>, ch: &mut Changes) {
    let plot = fig.style == Style::Plot;
    let has_right = fig.has_right();
    let summary = match (plot && fig.x_log, plot && fig.y_log) {
        (true, true) => Some("log-log"),
        (true, false) => Some("log x"),
        (false, true) => Some("log y"),
        _ => None,
    };
    widgets::group(ui, "fig-axes", "Axes", summary, None, false, |ui| {
        for (label, text, key) in [
            ("X name", &mut fig.x_label, "x-label"),
            ("X unit", &mut fig.x_unit, "x-unit"),
            ("Y name", &mut fig.y_label, "y-label"),
            ("Y unit", &mut fig.y_unit, "y-unit"),
        ] {
            widgets::row(ui, label, |ui| {
                let r = symbols::line(ui, text, "");
                ch.run(r.changed(), key, 0);
            });
        }
        if !plot {
            widgets::caption(ui, "Log scales and exact limits come with the Plot style.");
            return;
        }
        widgets::row(ui, "Units", |ui| {
            let items: Vec<(Units, &str)> = Units::ALL.iter().map(|u| (*u, u.label())).collect();
            ch.step_if(widgets::segmented(ui, &mut fig.units, &items));
        });
        widgets::caption(ui, fig.units.tip());
        if has_right {
            for (label, text, key) in [("Right name", &mut fig.right_label, "r-label"), ("Right unit", &mut fig.right_unit, "r-unit")] {
                widgets::row(ui, label, |ui| {
                    let r = symbols::line(ui, text, "");
                    ch.run(r.changed(), key, 0);
                });
            }
        }
        ui.add_space(4.0);
        let (mut lx, mut ly, mut lr) = (fig.x_log, fig.y_log, fig.right_log);
        let scales = [("X scale", &mut lx, true), ("Y scale", &mut ly, true), ("Right scale", &mut lr, has_right)];
        for (label, value, show) in scales {
            if show {
                widgets::row(ui, label, |ui| {
                    widgets::segmented(ui, value, &[(false, "Linear"), (true, "Log")]);
                });
            }
        }
        if (lx, ly, lr) != (fig.x_log, fig.y_log, fig.right_log) {
            fig.set_log(lx, ly, lr);
            ch.step();
        }
        if fig.may_be_equal() {
            let tip = format!("One {} as long across as it is up, whatever is on the page: a circle is round, a slope of 1 at 45\u{b0}", fig.x_unit);
            widgets::row(ui, "Equal scales", |ui| {
                let mut on = fig.equal;
                if widgets::toggle(ui, &mut on).on_hover_text(tip).changed() {
                    // what shows stays when they are let go
                    fig.view = shown.map_or_else(|| fig.drawn_view(), |f| f.view);
                    fig.equal = on;
                    ch.step();
                }
            });
        }
        // the limits as drawn; typed ones that a log axis cannot show are left out
        let equal = shown.filter(|_| fig.has_equal_scales());
        let v = equal.map_or_else(|| fig.drawn_view(), |f| f.view);
        let mut set: Option<View> = None;
        let limits = [
            ("X from", "fig-xlim", v.x0, v.x1, fig.x_unit.clone(), fig.x_log, 0),
            ("Y from", "fig-ylim", v.y0, v.y1, fig.y_unit.clone(), fig.y_log, 1),
            ("Right from", "fig-rlim", v.r0, v.r1, fig.right_unit.clone(), fig.right_log, 2),
        ];
        for (label, key, lo, hi, unit, log, axis) in limits {
            if axis == 2 && !has_right {
                continue;
            }
            widgets::row(ui, label, |ui| {
                let ids = (ui.make_persistent_id((key, 0)), ui.make_persistent_id((key, 1)));
                ui.columns(2, |c| {
                    let a = si_field(&mut c[0], ids.0, lo, &unit);
                    let b = si_field(&mut c[1], ids.1, hi, &unit);
                    let (na, nb) = (a.unwrap_or(lo), b.unwrap_or(hi));
                    if (a.is_some() || b.is_some()) && nb > na && (!log || na > 0.0) {
                        let mut nv = set.unwrap_or(v);
                        match axis {
                            0 => (nv.x0, nv.x1) = (na, nb),
                            1 => (nv.y0, nv.y1) = (na, nb),
                            _ => (nv.r0, nv.r1) = (na, nb),
                        }
                        // (with equal scales the other axis goes along)
                        set = Some(match (equal, axis) {
                            (Some(f), 0) => f.even(nv, Some(CursorAxis::X)),
                            (Some(f), 1) => f.even(nv, Some(CursorAxis::Y)),
                            _ => nv,
                        });
                    }
                });
            });
        }
        if let Some(nv) = set {
            fig.view = nv;
            ch.step();
        }
        widgets::caption(ui, "Type a limit and press Enter; Fit (F) shows all the data again.");
    });
}

// --- files -------------------------------------------------------------------------------------

/// What can be done with the open figure, for the command search: its words, its key, and whether
/// it can be done now.
pub fn commands(fig: &Figure, prefs: &FigurePrefs, have_record: bool) -> Vec<(String, &'static str, Act, bool)> {
    let mut v = curves::commands(fig);
    let other = defaults::differs(fig, prefs);
    let tools = [
        (Tool::Measure, "measuring arrow, for a time or a level on a trace (\u{394}t, \u{394}V)", "M"),
        (Tool::Detail, "magnify a part of it in a window (inset, zoom)", "I"),
        (Tool::Text, "text", "T"),
        (Tool::Arrow, "arrow", "A"),
        (Tool::Band, "highlight a span", "H"),
        (Tool::CursorX, "cursor across it (time)", "X"),
        (Tool::CursorY, "level cursor", "Y"),
        (Tool::Dot, "tracking dot on a trace", "D"),
    ];
    v.extend(tools.map(|(tool, what, key)| (format!("Figure: {what}"), key, Act::Tool(tool), true)));
    v.extend([
        ("Update the figure: new data, its words and looks stay".into(), "U", Act::Update(Fresh::Again), update::ready(fig, have_record)),
        ("Update the figure from a file (CSV, TXT, LTspice)...".into(), "", Act::Update(Fresh::File), true),
        ("Add traces from a file (CSV, TXT, LTspice)...".into(), "", Act::AddFile, true),
        (format!("Add {} to the figure", update::laid_over(fig)), "", Act::AddScreen, have_record),
        ("Figure: black and white, or in colour".into(), "B", Act::Ink, true),
        ("Figure: save its settings as the default for new figures".into(), "", Act::SaveDefaults, other),
        ("Figure: use the default settings of new figures".into(), "", Act::UseDefaults, other),
        ("Figure: save as PNG...".into(), "", Act::Export(Out::Png(2.0)), true),
        ("Figure: save as SVG...".into(), "", Act::Export(Out::Svg(prefs.letters)), true),
        ("Figure: save as PDF...".into(), "", Act::Export(Out::Pdf), true),
        ("Figure: PNG into the export folder".into(), "E", Act::QuickExport, true),
        ("Figure: copy the image".into(), "Ctrl+C", Act::Copy, true),
        ("Figure: copy a caption for the report".into(), "", Act::CopyCaption, true),
        ("Figure: page of panels (a), (b), ...".into(), "", Act::Panels, true),
        ("Figure: add it to the page of panels".into(), "", Act::ToPanels, true),
        ("Figure: save (.husbbfig)".into(), "Ctrl+S", Act::Save, true),
        ("Figure: save under another name...".into(), "", Act::SaveAs, true),
    ]);
    v
}

pub fn run(app: &mut HusbbApp, act: Act, d: Option<&Derived>) {
    let act = match (act, app.prefs.view) {
        (Act::FromScreen, ViewMode::Fft) if app.prefs.fft.harmonics.on => Act::FromHarmonics,
        (Act::FromScreen, ViewMode::Fft) => Act::FromSpectrum,
        (Act::FromScreen, ViewMode::Xy) => Act::FromXy,
        (Act::FromScreen, ViewMode::Bode) => Act::FromBode,
        (Act::FromScreen, ViewMode::Graphs) => Act::FromGraph(app.graph.focus),
        (a, _) => a,
    };
    let open = |app: &mut HusbbApp, fig: Figure, what: &str| {
        app.figure.set(fig, None);
        app.prefs.view = ViewMode::Figure;
        app.snack(format!("{what} is in the figure: add a title, notes, cursors and dots"));
    };
    match act {
        Act::FromScreen => match d {
            Some(d) => open(app, from_record(app, d), "The screen"),
            None => app.snack("Error: no record on the screen yet"),
        },
        Act::FromArea(a) => match d {
            Some(d) => open(app, from_area(app, d, &a), "The part"),
            None => app.snack("Error: no record on the screen yet"),
        },
        Act::FromSpectrum => {
            let show = app.prefs.fft.show;
            match d.map(|d| app.with_spectra(d, show)).and_then(|d| from_spectrum(app, &d)) {
                Some(fig) => open(app, fig, "The spectrum"),
                None => app.snack("Error: no spectrum yet: turn on a channel in the FFT view"),
            }
        }
        Act::FromHarmonics => {
            let show = app.prefs.fft.show;
            match d.map(|d| app.with_harmonics(d, show)).and_then(|d| harmonics::from_harmonics(app, &d)) {
                Some(fig) => open(app, fig, "The harmonics"),
                None => app.snack(NO_HARMONICS),
            }
        }
        Act::FromXy => match d.and_then(|d| super::graph::xy_figure(app, d)) {
            Some(fig) => open(app, fig, "The XY plot"),
            None => app.snack("Error: XY needs CH1 and CH2 on"),
        },
        Act::FromPhasors => match d.map(|d| app.with_harmonics(d, [true; 3])).and_then(|d| phasors::figure(&app.prefs, &d)) {
            Some(fig) => open(app, fig, "The phasor diagram"),
            None => app.snack(format!("Error: {NO_PHASORS}")),
        },
        Act::FromGraph(i) => match super::graph::figure(app, i, d) {
            Some(fig) => open(app, fig, "The graph"),
            None => app.snack("Error: the graph is still empty"),
        },
        Act::FromBode => match super::bode::figure(app) {
            Some(fig) => open(app, fig, "The frequency response"),
            None => app.snack("Error: no sweep yet: start one in the Bode view"),
        },
        Act::Open => {
            if let Some(p) = rfd::FileDialog::new().add_filter("Figure, data or simulation", &[figure::EXT, "csv", "txt", "tsv"]).pick_file() {
                open_path(app, &p);
            }
        }
        Act::AddFile if app.figure.fig.is_none() => run(app, Act::Open, d),
        Act::AddFile => {
            if let Some(p) = rfd::FileDialog::new().add_filter("Data or simulation", &["csv", "txt", "tsv", figure::EXT]).pick_file() {
                add_path(app, &p);
            }
        }
        Act::Update(how) => update::run(app, how, d),
        Act::SaveDefaults | Act::UseDefaults => defaults::run(app, act),
        Act::AddScreen => match (d, app.figure.fig.clone()) {
            (Some(d), Some(fig)) => match update::lay_over(app, &fig, d) {
                Ok((other, what)) => {
                    let tag = chrono::Local::now().format("%H:%M:%S").to_string();
                    add_figure(app, other, &tag, false, &what);
                }
                Err(e) => app.snack(format!("Error: nothing to add: {e}")),
            },
            (Some(d), None) => open(app, from_record(app, d), "The screen"),
            (None, _) => app.snack("Error: no record on the screen yet"),
        },
        Act::Save | Act::SaveAs => save(app, act == Act::SaveAs),
        Act::Ink => app.figure.toggle_mono(),
        Act::Tool(tool) => (app.figure.tool, app.figure.drag) = (tool, None),
        Act::Export(out) => {
            let ext = out.ext();
            if let Some(p) = rfd::FileDialog::new().set_file_name(default_name(app, ext)).add_filter(ext.to_uppercase(), &[ext]).save_file() {
                let r = export(app, out, &p);
                report(app, r, &p);
            }
        }
        Act::QuickExport => match app.prefs.export_dir.clone() {
            Some(dir) => {
                // the same figure again: its own file, never another's of that name
                let name = dir.join(default_name(app, "png"));
                let p = app.figure.exported.take().filter(|(asked, _)| *asked == name).map_or_else(|| free_path(&name), |(_, p)| p);
                let r = export(app, Out::Png(app.prefs.figure.scale), &p);
                if r.is_ok() {
                    app.figure.exported = Some((name, p.clone()));
                }
                report(app, r, &p);
            }
            None => run(app, Act::Export(Out::Png(app.prefs.figure.scale)), d),
        },
        Act::Copy => {
            let r = app.figure.fig.as_ref().ok_or_else(|| "no figure".to_string()).and_then(|fig| {
                let (px, w, h) = figure::png(&figure::render(fig, &look_of(fig, app.prefs.theme)), 2.0)?;
                super::clipboard_image(w as usize, h as usize, px)
            });
            match r {
                Ok(()) => app.snack("Figure copied as an image"),
                Err(e) => app.snack(format!("Error: {e}")),
            }
        }
        Act::Panels => {
            app.prefs.view = ViewMode::Figure;
            sheet::open(app);
        }
        Act::ToPanels => sheet::add_open_figure(app),
        Act::CopyCaption => {
            let text = app.figure.fig.as_ref().map(|f| curves::in_words(&f.caption())).unwrap_or_default();
            if text.is_empty() {
                return app.snack("Error: the figure has no title, named traces or values for a caption");
            }
            match super::clipboard_text(text) {
                Ok(()) => app.snack("Caption copied: the title, the traces and the values of the table"),
                Err(e) => app.snack(format!("Error: {e}")),
            }
        }
        Act::Fit { .. } | Act::FitAgain(_) | Act::FitNote(..) | Act::FitRows(..) | Act::Theory(_) | Act::Limits(_) | Act::RemoveTrace(_) => curves::run(app, act),
    }
}

fn report(app: &mut HusbbApp, r: Result<(), String>, path: &Path) {
    match r {
        Ok(()) => app.snack(format!("Saved {}", path.display())),
        Err(e) => app.snack(format!("Error: {e}")),
    }
}

/// The file name for an export: what the figure is called, else the time.
fn default_name(app: &HusbbApp, ext: &str) -> String {
    match app.figure.name() {
        Some(name) => format!("{name}.{ext}"),
        None => format!("{}_figure.{ext}", super::file_stem()),
    }
}

/// `path`, or while there is such a file the same name with a number: "Filter (2).png".
fn free_path(path: &Path) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let numbered = (2..10_000).map(|n| path.with_file_name(format!("{stem} ({n}){ext}")));
    std::iter::once(path.to_path_buf()).chain(numbered).find(|p| !p.exists()).unwrap_or_else(|| path.to_path_buf())
}

/// A title as the name of a file: without the signs no file name may have, and not too long.
fn as_file_name(title: &str) -> String {
    let plain: String = title
        .chars()
        .filter_map(|c| match c {
            // of the scripts, and a colon between words
            '{' | '}' | '\\' | ':' | '^' => None,
            '/' | '|' | '<' | '>' | '*' | '?' => Some('-'),
            '"' => Some('\''),
            c if c.is_control() => Some(' '),
            c => Some(c),
        })
        .collect();
    let words: Vec<&str> = plain.split_whitespace().collect();
    let name: String = words.join(" ").chars().take(80).collect();
    name.trim_matches(|c: char| c == '.' || c == ' ' || c == '-').to_string()
}

/// Writes the figure as PNG, SVG or PDF, each with how wide it prints.
pub fn export(app: &HusbbApp, out: Out, path: &Path) -> Result<(), String> {
    let fig = app.figure.fig.as_ref().ok_or("no figure to export")?;
    let card = brand::card(app, curves::in_words(&fig.title), curves::in_words(&fig.caption()), fig.source.as_str());
    write_figure(fig, &look_of(fig, app.prefs.theme), out, path, card.as_ref())
}

pub fn write_figure(fig: &Figure, look: &Look, out: Out, path: &Path, card: Option<&Card>) -> Result<(), String> {
    let scene = figure::render(fig, look);
    match out {
        Out::Svg(letters) => {
            let svg = figure::svg_printed(&scene, fig.print_cm, letters);
            std::fs::write(path, brand::svg_with(svg, card)).map_err(|e| e.to_string())
        }
        Out::Png(scale) => {
            let (px, w, h) = figure::png(&scene, scale.clamp(0.25, 8.0))?;
            chart::save_png_printed(path, &px, w, h, fig.print_cm, card).map_err(|e| e.to_string())
        }
        // vector: sharp at any zoom, its text searchable, the fonts embedded
        Out::Pdf => std::fs::write(path, husbb::pdf::write_with(&scene, &fig.title, fig.print_cm, card)).map_err(|e| e.to_string()),
    }
}

fn save(app: &mut HusbbApp, as_new: bool) {
    let Some(fig) = app.figure.fig.as_ref() else { return };
    let path = match app.figure.path.clone().filter(|_| !as_new) {
        Some(p) => p,
        None => {
            let name = default_name(app, figure::EXT);
            match rfd::FileDialog::new().set_file_name(name).add_filter("HUSBB figure", &[figure::EXT]).save_file() {
                Some(p) => p,
                None => return,
            }
        }
    };
    let r = figure::write(fig).and_then(|text| std::fs::write(&path, text).map_err(|e| e.to_string()));
    if r.is_ok() {
        app.figure.path = Some(path.clone());
        app.figure.dirty = false;
        app.remember(&path);
    }
    report(app, r, &path);
}

/// A figure of a file: a saved figure, an LTspice export or a table of columns (CSV, TXT), the
/// page as Settings has it; and whether it is a simulation.
fn read_figure(app: &HusbbApp, path: &Path) -> Result<(Figure, bool), String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let text = husbb::formats::read_text(path).map_err(|e| e.to_string())?;
    if ext == figure::EXT {
        return figure::read(&text).map(|f| (f, false));
    }
    let (fig, sim) = match husbb::spice::read(&text) {
        Some(runs) => (figure::from_spice(&runs, "").ok_or("no data in the simulation")?, true),
        None => {
            let (names, cols) = chart::read_columns(&text)?;
            let fig = figure::from_harmonics_file(&text, &names, &cols).or_else(|| figure::from_columns(&names, &cols, ""));
            (fig.ok_or("no data columns")?, false)
        }
    };
    Ok((app.prefs.figure.of_file(fig, name, sim), sim))
}

/// Opens a saved figure, an LTspice export or data columns (CSV, TXT) as a new figure, in the
/// figure view.
pub fn open_path(app: &mut HusbbApp, path: &Path) {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let saved = path.extension().is_some_and(|e| e.eq_ignore_ascii_case(figure::EXT));
    match read_figure(app, path) {
        Ok((fig, _)) => {
            app.figure.set(fig, saved.then(|| path.to_path_buf()));
            app.figure.data = (!saved).then(|| path.to_path_buf());
            app.prefs.view = ViewMode::Figure;
            app.remember(path);
            app.snack(format!("Opened {name}"));
        }
        Err(e) => app.snack(format!("Error: {name}: {e}")),
    }
}

/// Adds a file's traces to the open figure (see [`figure::add_traces`]).
pub fn add_path(app: &mut HusbbApp, path: &Path) {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    match read_figure(app, path) {
        Ok((other, sim)) => {
            let tag = if sim { "sim".to_string() } else { path.file_stem().map(|s| figure::file_tag(&s.to_string_lossy())).unwrap_or_default() };
            add_figure(app, other, &tag, sim, &name);
        }
        Err(e) => app.snack(format!("Error: {name}: {e}")),
    }
}

/// Adds `other`'s traces to the open figure as one undo step.
fn add_figure(app: &mut HusbbApp, other: Figure, tag: &str, dashed: bool, what: &str) {
    let Some(mut fig) = app.figure.fig.clone() else { return };
    let from = fig.traces.len();
    match figure::add_traces(&mut fig, other, tag, dashed) {
        Ok(0) => app.snack(format!("Error: {what} has no traces to add")),
        Ok(n) => {
            // nothing of them in sight (a simulation saved from 10 ms on): lined up with the
            // measured trace the first one is most like, all by the same shift
            let added = from..fig.traces.len();
            let (x0, x1) = (fig.view.x0.min(fig.view.x1), fig.view.x0.max(fig.view.x1));
            let seen = fig.traces[added.clone()].iter().any(|t| t.visible && t.x_range().is_some_and(|(a, b)| a <= x1 && b >= x0));
            let mut moved = String::new();
            if !seen
                && !fig.log_x()
                && let Some(i) = added.clone().find(|&i| fig.traces[i].visible)
                && let Some((d, j)) = figure::align_shift(&fig, i, added.clone())
            {
                for t in &mut fig.traces[added.clone()] {
                    t.shift_to(d);
                }
                figure::match_scales(&mut fig, added);
                moved = format!(", moved by {} to line up with {}", si(d, &fig.x_unit), fig.traces[j].name);
            }
            app.figure.edit(None, |f| *f = fig);
            app.prefs.view = ViewMode::Figure;
            let s = if n == 1 { "" } else { "s" };
            app.snack(format!("Added {n} trace{s} from {what}{moved}; Shift in the trace's settings moves it in time"));
        }
        Err(e) => app.snack(format!("Error: {what}: {e}")),
    }
}

// --- automation (screenshots for the docs) ---------------------------------------------------

/// The first time a trace crosses the middle of its swing going up, between `from` and `to`.
fn rising_edge(t: &Trace, from: f64, to: f64) -> Option<f64> {
    let (lo, hi) = t.extent(from, to)?;
    let mid = (lo + hi) / 2.0;
    let d = &t.data;
    let a = d.x.partition_point(|&x| x < from).max(1);
    (a..d.x.len()).take_while(|&i| d.x[i] <= to).find(|&i| d.y[i - 1] < mid && d.y[i] >= mid).map(|i| d.x[i])
}

/// A worked example on the figure: the time constant of the demo's RC filter read with two
/// cursors, a tracking dot, an arrow and a highlighted span (`--set figdemo=1`).
pub fn demo(ed: &mut FigureEditor) {
    ed.edit(None, |fig| {
        let v = fig.view;
        let span = v.x1 - v.x0;
        let style = fig.style;
        let visible: Vec<usize> = fig.visible().map(|(i, _)| i).collect();
        let Some(&out) = visible.first() else { return };
        let input = visible.get(1).copied().unwrap_or(out);
        fig.title = "RC low-pass: response to a 1 kHz square wave".into();
        fig.subtitle = "R = 1.2 k\u{3a9}, C = 100 nF, \u{3c4} = RC = 120 \u{b5}s".into();
        let (t_in, t_out) = (fig.traces[input].clone(), fig.traces[out].clone());
        // the step, and where the output has made 63 % of its swing
        let edge = rising_edge(&t_in, v.x0 + span * 0.05, v.x1).unwrap_or(v.x0 + span * 0.3);
        let (lo, hi) = t_out.extent(v.x0, v.x1).unwrap_or((0.0, 1.0));
        let target = lo + 0.632 * (hi - lo);
        let d = &t_out.data;
        let a = d.x.partition_point(|&x| x < edge);
        let tau_at = (a..d.x.len()).find(|&i| d.y[i] >= target).map_or(edge + span * 0.1, |i| d.x[i]);
        fig.cursors = vec![Cursor { axis: CursorAxis::X, at: edge, ..Cursor::default() }, Cursor { axis: CursorAxis::X, at: tau_at, ..Cursor::default() }];
        fig.dots = vec![Dot { trace: out, x: tau_at, label: true, ..Dot::default() }];
        let tau = tau_at - edge;
        let y = t_out.y_of(style, t_out.value_at(tau_at).unwrap_or(target));
        fig.notes = vec![
            Note {
                kind: NoteKind::Arrow,
                a: [tau_at + span * 0.12, y - 1.6],
                b: [tau_at + span * 0.008, y - 0.12],
                text: "63 % of the step: one \u{3c4}".into(),
                ..Note::default()
            },
            Note { kind: NoteKind::Band, a: [edge, v.y1], b: [edge + 5.0 * tau, v.y0], text: "settles in 5\u{3c4}".into(), ..Note::default() },
        ];
    });
    ed.dirty = false;
}

/// A title for screenshots, and after a "|" the line under it.
pub fn title_auto(ed: &mut FigureEditor, v: &str) {
    let (title, under) = v.split_once('|').unwrap_or((v, ""));
    ed.edit(None, |fig| (fig.title, fig.subtitle) = (title.into(), under.into()));
}

/// A row of the table for screenshots, "R|1.6 kΩ"; with nothing behind the "|", the one of that
/// name is left out.
pub fn row_auto(ed: &mut FigureEditor, v: &str) {
    let (name, value) = v.split_once('|').unwrap_or((v, ""));
    ed.edit(None, |fig| {
        if value.is_empty() {
            fig.table.iter_mut().filter(|r| r.name == name).for_each(|r| r.hidden = true);
        } else {
            fig.open_table();
            fig.table.push(Row { name: name.into(), value: value.into(), source: figure::RowSource::Own, ..Row::default() });
        }
    });
}

/// Cursors for screenshots: the times "-500u,120u", and after a ":" the levels, "0,1m:1.2,3".
pub fn cursors_auto(ed: &mut FigureEditor, v: &str) {
    ed.edit(None, |fig| {
        let unit = fig.x_unit.clone();
        for (axis, list) in [CursorAxis::X, CursorAxis::Y].into_iter().zip(v.split(':')) {
            let unit = if axis == CursorAxis::X { unit.as_str() } else { "" };
            let mut at: Vec<f64> = list.split(',').filter_map(|s| parse_si(s, unit)).collect();
            if axis == CursorAxis::X {
                at.iter_mut().for_each(|x| *x = fig.on_a_bar(*x));
            }
            fig.cursors.extend(at.into_iter().map(|at| Cursor { axis, at, ..Cursor::default() }));
        }
    });
}

/// A note on the traces for screenshots: "time|-200u,300u|T", "level|0,250u|V_{pp}" for a measuring
/// arrow between two places of the first trace, "detail|1m,1.2m|Rising edge" for a detail.
pub fn note_auto(ed: &mut FigureEditor, v: &str, theme: ThemeId) {
    let Some(scene) = ed.scene(theme) else { return };
    let mut it = v.split('|');
    let (kind, at, text) = (it.next().unwrap_or_default(), it.next().unwrap_or_default(), it.next().unwrap_or_default());
    ed.edit(None, |fig| {
        let unit = fig.x_unit.clone();
        let xs: Vec<f64> = at.split(',').filter_map(|s| parse_si(s, &unit)).collect();
        let ([x0, x1], Some(trace)) = (&xs[..], fig.visible().next().map(|(i, _)| i)) else { return };
        let mut n = Note { a: [*x0, 0.0], b: [*x1, 0.0], text: text.into(), ..Note::default() };
        if kind == "detail" {
            n.kind = NoteKind::Detail;
            fig.notes.push(n);
            let i = fig.notes.len() - 1;
            fig.fit_detail(i);
            fig.notes[i].detail = Some(fig.place_detail(i, &scene.frame, &scene.hits));
            return;
        }
        let axis = if kind == "level" { CursorAxis::Y } else { CursorAxis::X };
        n.kind = NoteKind::Measure;
        n.span = Some(Span { axis, on: [Some(trace); 2], trace, ..Span::default() });
        [n.a, n.b] = fig.ends_of(&n);
        n.span.get_or_insert_default().line = if axis == CursorAxis::X { n.b[1] } else { *x1 };
        fig.notes.push(n);
    });
}

/// Selects an item, for screenshots of the inspector: "note:0", "cursor:1", "dot:0", "legend".
pub fn select_auto(ed: &mut FigureEditor, v: &str) {
    let (kind, i) = v.split_once(':').unwrap_or((v, "0"));
    let i = i.trim().parse().unwrap_or(0);
    let item = match kind.trim() {
        "note" => Some(Item::Note(i)),
        "cursor" => Some(Item::Cursor(i)),
        "dot" => Some(Item::Dot(i)),
        "legend" => Some(Item::Legend),
        "readout" => Some(Item::Readout),
        "table" => Some(Item::Table),
        "title" => Some(Item::Title),
        _ => None,
    };
    ed.sel = item.filter(|&it| ed.fig.as_ref().is_some_and(|f| exists(f, it)));
}

/// The line and the marks of a trace, for screenshots: "1:off:circle:open", "0:dashed", "2:bars".
pub fn style_auto(ed: &mut FigureEditor, v: &str) {
    let mut it = v.split(':').map(str::trim);
    let i: usize = it.next().and_then(|i| i.parse().ok()).unwrap_or(0);
    let (line, mark, open) = (it.next().unwrap_or_default(), it.next().unwrap_or_default(), it.next() == Some("open"));
    ed.edit(None, |f| {
        if line == "bars" {
            f.set_curve(i, Curve::Bars);
        }
        let Some(t) = f.traces.get_mut(i) else { return };
        t.line = match line {
            "off" => LineStyle::Off,
            l => LineStyle::ALL.into_iter().find(|s| s.label().eq_ignore_ascii_case(l)).unwrap_or(t.line),
        };
        // by the start of the name: "circle", "tri", "plus"
        t.marker = Marker::ALL.into_iter().find(|m| !mark.is_empty() && m.label().to_lowercase().starts_with(mark)).unwrap_or(t.marker);
        t.hollow = open;
    });
}

/// Writes the figure to `path`, the format from its extension (`--set figexport=...`).
pub fn export_auto(app: &HusbbApp, path: &Path) -> Result<(), String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let out = match ext.as_str() {
        "svg" => Out::Svg(app.prefs.figure.letters),
        "pdf" => Out::Pdf,
        _ => Out::Png(app.prefs.figure.scale),
    };
    export(app, out, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_keeps_its_labels_in_points() {
        for p in &PRESETS {
            assert!((p.page().points().0 - p.points).abs() < 0.02, "{}: {:?}", p.label, p.page().points());
            assert_eq!(preset_of(p.width, p.height).map(|q| q.label), Some(p.label));
        }
        let to = |label: &str| PRESETS.iter().find(|p| p.label.starts_with(label)).unwrap();
        // a size set by hand stays on every page of a report
        let page = on_preset(Page { print_cm: 14.0, ..PRESETS[0].page() }.with_points(5.5), to("Column"));
        assert_eq!((page.width, page.height, page.print_cm), (1000, 750, 8.5));
        assert!((page.points().0 - 5.5).abs() < 1e-3, "{:?}", page.points());
        // one that came with the page gives way to the next page's
        assert!((on_preset(PRESETS[0].page(), to("Column")).points().0 - PRINT_PT).abs() < 1e-3);
        assert!((on_preset(to("Column").page(), &PRESETS[1]).points().0 - PAGE_PT).abs() < 1e-3);
        // a slide is read from afar: its own size, and the report's on the way back
        let slide = on_preset(page, to("Slide"));
        assert!((slide.points().0 - 12.0).abs() < 1e-3);
        assert!((on_preset(slide, to("Medium 4:3")).points().0 - PRINT_PT).abs() < 1e-3);
    }

    #[test]
    fn settings_from_before_print_widths() {
        let old = |text: &str| ron::from_str::<FigurePrefs>(text).unwrap().page();
        // the text a size came with becomes the size's text now
        assert_eq!(old("(width: 1600, height: 900, text: 1.0)"), PRESETS[0].page());
        assert_eq!(old("(width: 1200, height: 900, text: 1.35)"), preset_of(1200, 900).unwrap().page());
        // one set by hand stays, on the size's print width
        assert_eq!(old("(width: 1000, height: 750, text: 2.0)"), Page { width: 1000, height: 750, text: 2.0, print_cm: 8.5 });
        assert_eq!(old("(width: 1700, height: 1000, text: 1.0)"), Page { width: 1700, height: 1000, text: 1.0, print_cm: 16.0 });
        // settings saved now read back as they are
        let mut now = FigurePrefs::default();
        now.set_page(Page { width: 1600, height: 900, text: 1.0, print_cm: 12.5 });
        assert_eq!(old(&ron::to_string(&now).unwrap()), now.page());
        assert_eq!(FigurePrefs::default().page(), PRESETS[0].page());
    }

    #[test]
    fn every_theme_makes_a_readable_figure() {
        for id in ThemeId::ALL {
            let l = look(id);
            assert_eq!(l.page.3, 255, "{id:?} page must be opaque for PNG export");
            assert_eq!(l.plot.3, 255, "{id:?} plot must be opaque");
            let contrast = (l.ink.luma() - l.plot.luma()).abs();
            assert!(contrast > 0.5, "{id:?} ink on plot: {contrast}");
            assert_eq!(l.hantek, id == ThemeId::Hantek);
            assert_eq!(l.dark, theme::palette(id).dark);
        }
        assert_eq!(look(ThemeId::Hantek).brand, Rgba::rgb(0x0074f1));
        assert_eq!(look(ThemeId::Hantek).band_style, BandStyle::Hantek);
        assert_eq!(look(ThemeId::BugraLight).band_style, BandStyle::Rule);
    }

    fn editor() -> FigureEditor {
        let x: Vec<f64> = (0..1000).map(|i| i as f64 * 1e-6).collect();
        let y: Vec<f64> = x.iter().map(|t| (t * 2e4).sin()).collect();
        let mut fig = Figure { x_per_div: 100e-6, ..Figure::default() };
        fig.traces.push(Trace { name: "CH1".into(), role: Role::Ch1, per_div: 0.5, data: Arc::new(Samples { x, y }), ..Trace::default() });
        fig.fit();
        let mut ed = FigureEditor::default();
        ed.set(fig, None);
        ed
    }

    #[test]
    fn a_zoom_keeps_circles_round() {
        let mut ed = editor();
        let at = |i: usize| i as f64 / 400.0 * std::f64::consts::TAU;
        let data = Samples { x: (0..401).map(|i| 2.0 * at(i).cos()).collect(), y: (0..401).map(|i| 2.0 * at(i).sin()).collect() };
        ed.edit(None, |f| {
            *f = Figure { style: Style::Plot, x_unit: "V".into(), equal: true, title: "Circle".into(), ..Figure::default() };
            f.traces.push(Trace { path: true, data: Arc::new(data), ..Trace::default() });
            f.fit();
        });
        let round = |f: &figure::Frame| ((f.px(1.0) - f.px(0.0)) / (f.py(0.0) - f.py(1.0)) - 1.0).abs() < 0.005;
        let shown = |ed: &mut FigureEditor| ed.scene(ThemeId::Paper).unwrap().frame;
        let near = |a: f64, b: f64, span: f64| (a - b).abs() < 0.02 * span;
        let all = shown(&mut ed);
        assert!(round(&all));
        // a click of the zoom tool: what is under the pointer stays there
        let c = [all.px(1.0), all.py(-0.5)];
        zoom_at(&mut ed, &all, c, 0.5);
        let half = shown(&mut ed);
        assert!(round(&half) && near(half.x_at(c[0]), 1.0, 1.0) && near(half.y_at(c[1]), -0.5, 1.0));
        assert!(near((half.view.x1 - half.view.x0) * 2.0, all.view.x1 - all.view.x0, 4.0), "{:?} {:?}", half.view, all.view);
        ed.undo();
        assert_eq!(shown(&mut ed).view, all.view);
        // a stretch along one of the axes is just what shows of it; of a box, all of it does
        let (a, b) = ([all.px(-1.0), all.py(1.5)], [all.px(0.5), all.py(-1.2)]);
        for (to, sides) in [([b[0], a[1] + 1.0], [true, false]), ([a[0] + 1.0, b[1]], [false, true]), (b, [false, false])] {
            let scene = ed.scene(ThemeId::Paper).unwrap();
            finish_drag(&mut ed, Drag::Zoom { from: a, to }, &scene, false);
            let f = shown(&mut ed);
            let v = f.view;
            assert!(round(&f), "{sides:?}");
            assert!(!sides[0] || near(v.x0, -1.0, 1.5) && near(v.x1, 0.5, 1.5), "{v:?}");
            assert!(!sides[1] || near(v.y1, 1.5, 2.7) && near(v.y0, -1.2, 2.7), "{v:?}");
            assert!(sides != [false; 2] || v.x0 < -0.98 && v.x1 > 0.48 && v.y1 > 1.48 && v.y0 < -1.18, "{v:?}");
            ed.undo();
        }
    }

    #[test]
    fn undo_redo_and_runs_of_typing() {
        let mut ed = editor();
        ed.edit(None, |f| f.title = "A".into());
        ed.edit(Some(("title", 0)), |f| f.title.push('B'));
        ed.edit(Some(("title", 0)), |f| f.title.push('C'));
        assert_eq!(ed.fig.as_ref().unwrap().title, "ABC");
        // the typing was one step
        ed.undo();
        assert_eq!(ed.fig.as_ref().unwrap().title, "A");
        ed.undo();
        assert_eq!(ed.fig.as_ref().unwrap().title, "");
        ed.redo();
        ed.redo();
        assert_eq!(ed.fig.as_ref().unwrap().title, "ABC");
    }

    /// One frame of the settings beside the figure, without a window or a mouse.
    fn look_at_settings(ctx: &egui::Context, ed: &mut FigureEditor) {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(318.0, 4000.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            let r = ui.max_rect();
            assert!(inspector(ed, ui, r, ThemeId::Bugra, &FigurePrefs::default(), true).is_none());
        });
        out.textures_delta.clear();
    }

    #[test]
    fn settings_only_change_a_figure_when_they_are_used() {
        let ctx = theme::without_a_window();
        for section in ["fig-page", "fig-print", "fig-traces", "fig-boxes", "fig-table", "fig-axes", "fig-selection"] {
            let mut ed = editor();
            let fig = ed.fig.as_mut().unwrap();
            let current = Trace { name: "I".into(), unit: "A".into(), role: Role::Ch2, right: true, ..fig.traces[0].clone() };
            fig.traces.push(current);
            let fit = fig.add_fit(0, husbb::fit::Model::Sine, None, &Look::light()).unwrap();
            fig.add_fit_note(fit, &Look::light());
            fig.add_fit_rows(fit);
            fig.table.push(Row { source: figure::RowSource::Own, ..Row::default() });
            fig.take(0, figure::Taken::Rms, true);
            fig.add_theory(None, &Look::light());
            for kind in [NoteKind::Text, NoteKind::Arrow, NoteKind::Line, NoteKind::Rect, NoteKind::Ellipse, NoteKind::Band, NoteKind::Measure, NoteKind::Detail] {
                // sizes in pixels that come out between two tenths of a point
                fig.notes.push(Note { kind, text: "V_max".into(), b: [5e-4, 0.5], size: 16.0, width: 1.3, ..Note::default() });
            }
            for (axis, at) in [(CursorAxis::X, 1e-4), (CursorAxis::X, 3e-4), (CursorAxis::Y, 0.2)] {
                fig.cursors.push(Cursor { axis, at, ..Cursor::default() });
            }
            fig.dots.push(Dot { x: 2e-4, ..Dot::default() });
            fig.table.push(Row { name: "Vpp".into(), value: "2.0 V".into(), ..Row::default() });
            let notes = fig.notes.len();
            for (style, text, print_cm) in [(Style::Plot, 1.0, 16.0), (Style::Scope, 1.237, 8.5)] {
                let fig = ed.fig.as_mut().unwrap();
                (fig.style, fig.text, fig.print_cm) = (style, text, print_cm);
                ed.undo.clear();
                let items = (0..notes).map(Item::Note).chain((0..3).map(Item::Cursor)).chain([Item::Dot(0), Item::Title, Item::Legend, Item::Readout, Item::Table]);
                for sel in std::iter::once(None).chain(items.map(Some)) {
                    ed.sel = sel;
                    let before = format!("{:?}", ed.fig);
                    widgets::reveal_section(&ctx, section);
                    for _ in 0..3 {
                        look_at_settings(&ctx, &mut ed);
                    }
                    assert!(ed.undo.is_empty() && format!("{:?}", ed.fig) == before, "{section}, {sel:?}, {style:?}");
                }
            }
        }
    }

    #[test]
    fn a_figure_is_named_after_its_title_or_its_data() {
        let mut ed = editor();
        ed.path = None;
        let mut named = |title: &str, source: &str| {
            let fig = ed.fig.as_mut().unwrap();
            (fig.title, fig.source) = (title.into(), source.into());
            ed.name()
        };
        assert_eq!(named("", "rc.csv").as_deref(), Some("rc"));
        assert_eq!(named("", "DSO2D15 \u{b7} 2026-12-21 21:12"), None);
        // what no file name may have is left out or replaced
        assert_eq!(named("RC low-pass: V_{out}/V_{in} at 10^-3 A?", "rc.csv").as_deref(), Some("RC low-pass V_out-V_in at 10-3 A"));
        assert_eq!(named(" ... ", "").as_deref(), None);
        assert_eq!(named(&"\u{11f}".repeat(200), "").map(|n| n.chars().count()), Some(80));
        ed.path = Some(PathBuf::from("/tmp/report 3.husbbfig"));
        assert_eq!(ed.name().as_deref(), Some("report 3"));
    }

    #[test]
    fn an_export_finds_a_free_name() {
        let dir = std::env::temp_dir().join(format!("husbb_free_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("RC filter.png");
        assert_eq!(free_path(&p), p);
        std::fs::write(&p, "1").unwrap();
        assert_eq!(free_path(&p), dir.join("RC filter (2).png"));
        std::fs::write(dir.join("RC filter (2).png"), "2").unwrap();
        assert_eq!(free_path(&p), dir.join("RC filter (3).png"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dashes_run_through_the_points() {
        // a line of a thousand steps, each shorter than a dash
        let pts: Vec<Pos2> = (0..=1000).map(|i| pos2(i as f32, 5.0)).collect();
        let pen = figure::Pen::new(2.0, Rgba(0, 0, 0, 255)).dashed(8.0, 5.0);
        let ends = |s: &Shape| match s {
            Shape::Path(p) => (p.points[0].x, p.points[p.points.len() - 1].x),
            Shape::LineSegment { points, .. } => (points[0].x, points[1].x),
            s => panic!("{s:?}"),
        };
        let d = dashes(&pts, &pen, pen.dash.unwrap(), 1.0, true);
        // every 13 px as in the files, and as large as with round ends (2 px wide, 8 px between
        // their centres) less the soft edge
        let long = 8.0 + std::f32::consts::FRAC_PI_4 * 2.0 - 1.0;
        assert_eq!(d.len(), 77);
        for (i, s) in d.iter().enumerate().take(76) {
            let (a, b) = ends(s);
            assert!((a - 13.0 * i as f32).abs() < 0.01 && (b - a - long).abs() < 0.01, "{i}: {a} {b}");
        }
        // the same around a corner, and a line shorter than a dash
        let corner = [pos2(0.0, 0.0), pos2(6.0, 0.0), pos2(6.0, 20.0)];
        let d = dashes(&corner, &pen, pen.dash.unwrap(), 1.0, true);
        assert!(matches!(&d[0], Shape::Path(p) if p.points[..2] == corner[..2] && (p.points[2].y - (long - 6.0)).abs() < 1e-4), "{d:?}");
        assert_eq!(dashes(&corner[..2], &pen, pen.dash.unwrap(), 1.0, true).len(), 1);
        assert!(dashes(&[], &pen, pen.dash.unwrap(), 1.0, true).is_empty());
    }

    #[test]
    fn black_and_white_is_one_step_there_and_back() {
        let mut ed = editor();
        let inked = |ed: &mut FigureEditor| ed.scene(ThemeId::Hantek).unwrap().inked.is_some();
        assert!(!inked(&mut ed));
        ed.toggle_mono();
        assert!(inked(&mut ed) && look_of(ed.fig.as_ref().unwrap(), ThemeId::Hantek).mono);
        ed.undo();
        assert!(!inked(&mut ed));
        ed.redo();
        ed.toggle_mono();
        assert!(!inked(&mut ed) && look_of(ed.fig.as_ref().unwrap(), ThemeId::Hantek).hantek);
    }

    #[test]
    fn notes_cursors_and_dots_from_the_tools() {
        let mut ed = editor();
        let scene = ed.scene(ThemeId::Bugra).unwrap();
        let f = scene.frame;
        let c = f.plot.center();
        ed.tool = Tool::Dot;
        click(&mut ed, &scene, c, 7.0, false);
        assert_eq!(ed.fig.as_ref().unwrap().dots.len(), 1);
        assert_eq!(ed.sel, Some(Item::Dot(0)));
        assert_eq!(ed.tool, Tool::Select);
        ed.tool = Tool::CursorX;
        click(&mut ed, &scene, c, 7.0, true);
        ed.tool = Tool::CursorX;
        click(&mut ed, &scene, [c[0] + 100.0, c[1]], 7.0, false);
        let fig = ed.fig.as_ref().unwrap();
        assert_eq!(fig.cursors.len(), 2);
        assert_eq!(fig.cursor_name(1), "B");
        assert!(fig.readout_lines(&look(ThemeId::Bugra)).iter().any(|l| l.contains("1/\u{394}t =")));
        assert!(fig.readout_lines(&look(ThemeId::Hantek)).iter().any(|l| l.starts_with("BX-AX")));
        // an arrow by a click points at the click
        ed.tool = Tool::Arrow;
        click(&mut ed, &scene, c, 7.0, false);
        let n = ed.fig.as_ref().unwrap().notes.last().unwrap().clone();
        assert_eq!(n.kind, NoteKind::Arrow);
        assert!(dist(f.at(n.b), c) < 0.5);
        // and goes with Delete
        ed.delete_selected();
        assert!(ed.fig.as_ref().unwrap().notes.is_empty());
        ed.undo();
        assert_eq!(ed.fig.as_ref().unwrap().notes.len(), 1);
    }

    /// Drags with the tool `tool` from one canvas point to another.
    fn draw(ed: &mut FigureEditor, tool: Tool, from: [f32; 2], to: [f32; 2]) -> usize {
        let scene = ed.scene(ThemeId::Bugra).unwrap();
        ed.tool = tool;
        let drag = begin_drag(ed, &scene, from, 7.0).unwrap();
        let Drag::Draw { note } = drag else { panic!("{drag:?}") };
        let fig = ed.fig.as_mut().unwrap();
        if tool == Tool::Measure {
            draw_span(fig, note, to, &scene.frame, 10.0)
        } else {
            drag_handle(fig, note, 1, to, &scene.frame, 10.0)
        }
        finish_drag(ed, drag, &scene, false);
        ed.touch();
        note
    }

    #[test]
    fn the_head_of_an_arrow_catches_on_a_trace() {
        let mut ed = editor();
        ed.edit(None, |fig| {
            fig.traces.truncate(1);
            fig.set_style(Style::Plot);
            fig.fit();
        });
        let f = ed.scene(ThemeId::Bugra).unwrap().frame;
        let fig = ed.fig.as_ref().unwrap();
        let x = fig.view.x0 + 0.3 * (fig.view.x1 - fig.view.x0);
        let on = fig.dot_point(&Dot { x, ..Dot::default() }).unwrap();
        let near = f.at([on.0, on.1]);
        let i = draw(&mut ed, Tool::Arrow, [near[0] - 90.0, near[1] - 90.0], [near[0], near[1] - 5.0]);
        let fig = ed.fig.as_ref().unwrap();
        let b = fig.notes[i].b;
        let line = fig.dot_point(&Dot { x: b[0], ..Dot::default() }).unwrap();
        assert!((f.at(b)[1] - f.at([line.0, line.1])[1]).abs() < 0.5, "{b:?} {line:?}");
        // away from every trace it stays where it was let go
        let to = [f.plot.x0 + 40.0, f.plot.y0 + 3.0];
        let far = draw(&mut ed, Tool::Arrow, [to[0] + 90.0, to[1] + 60.0], to);
        let fig = ed.fig.as_ref().unwrap();
        let there = f.at(fig.notes[far].b);
        let trace = f.at(fig.dot_point(&Dot { x: fig.notes[far].b[0], ..Dot::default() }).map(|p| [p.0, p.1]).unwrap());
        assert!(dist(there, to) < 0.5 || (trace[1] - to[1]).abs() < 12.0);
    }

    #[test]
    fn a_measuring_arrow_catches_on_the_trace() {
        let mut ed = editor();
        ed.edit(None, |fig| {
            fig.traces.truncate(1);
            fig.set_style(Style::Plot);
            fig.traces[0].data = Arc::new(Samples {
                x: (0..4001).map(|i| i as f64 * 1e-6).collect(),
                y: (0..4001).map(|i| 2.0 * (i as f64 * 2e-3 * std::f64::consts::PI).sin()).collect(),
            });
            fig.fit();
        });
        let f = ed.scene(ThemeId::Bugra).unwrap().frame;
        // from about where it rises through zero to about where it does so again: a period
        let near = |x: f64, y: f64, off: [f32; 2]| [f.px(x) + off[0], f.py(y) + off[1]];
        let i = draw(&mut ed, Tool::Measure, near(1e-3, 0.0, [0.0; 2]), near(2e-3, 0.0, [4.0, -3.0]));
        let fig = ed.fig.as_ref().unwrap();
        let s = fig.notes[i].span.unwrap();
        assert_eq!((s.axis, s.on), (CursorAxis::X, [Some(0); 2]));
        assert!((fig.span_value(&fig.notes[i]).unwrap().0 - 1e-3).abs() < 2e-6, "{:?}", fig.span_value(&fig.notes[i]));
        let look = look(ThemeId::Bugra);
        let mut n = fig.notes[i].clone();
        assert!(fig.span_text(&n, &look).starts_with("\u{394}t = "));
        (n.text, n.span.as_mut().unwrap().inverse) = ("T".into(), true);
        let said = fig.span_text(&n, &look);
        assert!(said.starts_with("T = ") && said.contains("\n1/T = ") && said.ends_with("kHz"), "{said}");
        // from a peak to the trough: the level between
        let i = draw(&mut ed, Tool::Measure, near(1.25e-3, 2.0, [2.0, 3.0]), near(1.75e-3, -2.0, [-3.0, -2.0]));
        let mut fig = ed.fig.clone().unwrap();
        let (v, unit) = fig.span_value(&fig.notes[i]).unwrap();
        assert_eq!((fig.notes[i].span.unwrap().axis, unit.as_str()), (CursorAxis::Y, "V"));
        assert!((v - 4.0).abs() < 0.01, "{v}");
        // that end brought to the next peak, a little lower: on the peak, and no level between
        let mut level = fig.clone();
        drag_handle(&mut level, i, 1, near(2.25e-3, 2.0, [3.0, 4.0]), &f, 10.0);
        assert!((level.notes[i].b[0] - 2.25e-3).abs() < 2e-6);
        assert_eq!(level.span_value(&level.notes[i]).unwrap().0, 0.0);
        // moved, it measures the same; in the scope style too, and with other data the new value
        let before = fig.notes[i].clone();
        fig.notes[i].shift(&f, [30.0, 12.0]);
        assert!(fig.notes[i].a == before.a && fig.notes[i].span != before.span);
        fig.set_style(Style::Scope);
        assert!((fig.span_value(&fig.notes[i]).unwrap().0 - v).abs() < 1e-9);
        let d = Arc::make_mut(&mut fig.traces[0].data);
        d.y.iter_mut().for_each(|y| *y *= 0.5);
        assert!((fig.span_value(&fig.notes[i]).unwrap().0 - 2.0).abs() < 0.01);
        // the trace gone, its ends stay where they were
        fig.remove_trace(0);
        assert_eq!(fig.notes[i].span.unwrap().on, [None; 2]);
        // a click on an edge: its period, in one step of undo
        let steps = ed.undo.len();
        let scene = ed.scene(ThemeId::Bugra).unwrap();
        ed.tool = Tool::Measure;
        click(&mut ed, &scene, near(1.05e-3, 2.0 * (0.1 * std::f64::consts::PI).sin(), [0.0; 2]), 7.0, false);
        let fig = ed.fig.as_ref().unwrap();
        assert!((fig.span_value(fig.notes.last().unwrap()).unwrap().0 - 1e-3).abs() < 2e-6);
        assert_eq!((ed.undo.len(), ed.tool), (steps + 1, Tool::Select));
    }

    #[test]
    fn a_detail_shows_its_part_larger() {
        let mut ed = editor();
        let f = ed.scene(ThemeId::Bugra).unwrap().frame;
        let at = |x: f32, y: f32| [f.plot.x0 + x * f.plot.w(), f.plot.y0 + y * f.plot.h()];
        let bare = ed.scene(ThemeId::Bugra).unwrap().prims.len();
        let i = draw(&mut ed, Tool::Detail, at(0.1, 0.1), at(0.2, 0.4));
        let window = ed.fig.as_ref().unwrap().notes[i].detail.unwrap().on(f.plot);
        let from = Bx::new(at(0.1, 0.1)[0], at(0.1, 0.1)[1], at(0.2, 0.4)[0], at(0.2, 0.4)[1]);
        assert!(window.w() > 2.0 * from.w() && !(window.x0 < from.x1 && window.x1 > from.x0 && window.y0 < from.y1 && window.y1 > from.y0), "{window:?}");
        let scene = ed.scene(ThemeId::Bugra).unwrap();
        assert!(scene.prims.len() > bare + 5);
        // the window moves by itself, and no further than the plot; its frame stays
        assert_eq!(pick(&scene, None, window.center(), 7.0), Some(Item::Detail(i)));
        ed.sel = None;
        assert!(matches!(begin_drag(&mut ed, &scene, window.center(), 7.0), Some(Drag::Move { item: Item::Detail(_), .. })));
        assert_eq!(ed.sel, Some(Item::Note(i)));
        let fig = ed.fig.as_mut().unwrap();
        let a = fig.notes[i].a;
        fig.notes[i].detail.as_mut().unwrap().shift([-1e4, 1e4], f.plot);
        let moved = fig.notes[i].detail.unwrap().on(f.plot);
        assert!((moved.x0 - f.plot.x0).abs() < 0.1 && (moved.y1 - f.plot.y1).abs() < 0.1 && (moved.w() - window.w()).abs() < 0.1);
        assert_eq!(fig.notes[i].a, a);
        // a corner of it
        drag_handle(fig, i, 5, [moved.x1 + 50.0, moved.y1 - 20.0], &f, 0.0);
        let wider = fig.notes[i].detail.unwrap().on(f.plot);
        assert!((wider.x1 - moved.x1 - 50.0).abs() < 0.1 && (wider.y1 - moved.y1 + 20.0).abs() < 0.1 && (wider.x0 - moved.x0).abs() < 0.1);
        // both go through a file, and to every kind of picture
        draw(&mut ed, Tool::Measure, at(0.3, 0.5), at(0.6, 0.52));
        let fig = ed.fig.as_ref().unwrap();
        let back = figure::read(&figure::write(fig).unwrap()).unwrap();
        assert!(back.notes[0].detail == fig.notes[0].detail && back.notes[1].span == fig.notes[1].span);
        for mono in [false, true] {
            let scene = figure::render(&Figure { mono, ..back.clone() }, &look_of(&Figure { mono, ..back.clone() }, ThemeId::Bugra));
            assert!(figure::png(&scene, 0.5).is_ok() && figure::svg(&scene).contains("</svg>"));
        }
    }

    #[test]
    fn what_is_dragged_falls_in_line() {
        let mut ed = editor();
        let f = ed.scene(ThemeId::Bugra).unwrap().frame;
        let c = f.plot.center();
        ed.edit(None, |fig| {
            for at in [[c[0] - 200.0, c[1] - 100.0], [c[0] + 60.0, c[1] - 60.0]] {
                let a = [f.x_at(at[0]), f.y_at(at[1])];
                fig.notes.push(Note { a, b: a, text: "Text".into(), ..Note::default() });
            }
        });
        let scene = ed.scene(ThemeId::Bugra).unwrap();
        let fig = ed.fig.as_ref().unwrap();
        let (first, second) = (item_box(&scene, Item::Note(0)).unwrap(), item_box(&scene, Item::Note(1)).unwrap());
        // nearly as high as the other one: on its height, with a line to show it
        let d = [0.0, first.y0 - second.y0 + 4.0];
        let (by, lines) = lined_up(fig, &scene, Item::Note(1), d, 6.0);
        assert!((by[1] + 4.0).abs() < 0.01 && lines.iter().any(|l| (l[0][1] - l[1][1]).abs() < 0.01), "{by:?} {lines:?}");
        assert_eq!(lined_up(fig, &scene, Item::Note(1), [d[0], d[1] + 9.0], 6.0).0[1], 0.0);
    }

    #[test]
    fn the_command_search_knows_the_figure() {
        let of = |x_unit: &str| {
            let trace = |name: &str| Trace {
                name: name.into(),
                unit: "V".into(),
                data: Arc::new(figure::Samples { x: vec![1.0, 2.0, 3.0], y: vec![0.0, 1.0, 0.5] }),
                ..Trace::default()
            };
            let mut fig = Figure { traces: vec![trace("V_out"), trace(""), trace("V_in")], x_unit: x_unit.into(), y_unit: "V".into(), ..Figure::default() };
            fig.traces[2].visible = false;
            fig
        };
        let fig = of("s");
        let prefs = FigurePrefs { letters: Letters::Text, ..FigurePrefs::default() };
        let all = commands(&fig, &prefs, true);
        let act = |label: &str| all.iter().find(|c| c.0 == label).unwrap_or_else(|| panic!("no {label}")).2;
        assert_eq!(act("Fit to Vout: Exponential"), Act::Fit { of: 0, model: Model::Exponential, near: None });
        assert_eq!(act("Fit to trace 2: Sine"), Act::Fit { of: 1, model: Model::Sine, near: None });
        assert_eq!((act("Theory: RC charge"), act("Theory: a formula of my own")), (Act::Theory(Some(0)), Act::Theory(None)));
        assert_eq!(act("Figure: save as SVG..."), Act::Export(Out::Svg(Letters::Text)));
        // nothing twice, and nothing for a trace that does not show
        let labels: std::collections::HashSet<&str> = all.iter().map(|c| c.0.as_str()).collect();
        assert!(labels.len() == all.len() && !labels.iter().any(|l| l.contains("Vin")), "{labels:?}");
        // what suits a frequency response
        let bode = commands(&of("Hz"), &prefs, false);
        assert!(bode.iter().any(|c| c.0 == "Fit to Vout: Low-pass, first order") && !bode.iter().any(|c| c.0.contains("Exponential")));
        // without a record there is nothing on the screen to take: a file can be read again
        let off = |fig: &Figure| commands(fig, &prefs, false).into_iter().filter(|c| !c.3).map(|c| c.2).collect::<Vec<_>>();
        assert_eq!(off(&of("Hz")), [Act::Update(Fresh::Again), Act::AddScreen]);
        assert_eq!(off(&of("s").made_from(Origin::File)), [Act::AddScreen]);
        assert!(all.iter().all(|c| c.3));
        // one with the settings of new figures has none to save or to take
        let mut plain = of("s").made_from(Origin::File);
        prefs.dress(&mut plain);
        assert_eq!(off(&plain), [Act::AddScreen, Act::SaveDefaults, Act::UseDefaults]);
    }

    #[test]
    fn an_update_is_one_step_there_and_back() {
        let mut ed = editor();
        let made = ed.fig.take().unwrap().made_from(Origin::Screen);
        ed.set(made.clone(), None);
        ed.edit(None, |f| {
            f.title = "RC low-pass".into();
            f.notes.push(Note { text: "here".into(), a: [2e-4, 0.5], b: [2e-4, 0.5], ..Note::default() });
        });
        let steps = ed.undo.len();
        // the same measured again, at half the level
        let mut again = made.clone();
        let t = &mut again.traces[0];
        t.data = Arc::new(Samples { x: t.data.x.clone(), y: t.data.y.iter().map(|v| v / 2.0).collect() });
        let top = |ed: &FigureEditor| ed.fig.as_ref().unwrap().traces[0].data.y.iter().fold(0.0f64, |a, v| a.max(*v));
        assert_eq!(ed.renew(again.clone(), Some("again.csv".into())).unwrap(), Vec::<String>::new());
        assert!((top(&ed) - 0.5).abs() < 1e-3 && ed.undo.len() == steps + 1);
        let fig = ed.fig.as_ref().unwrap();
        assert_eq!((fig.title.as_str(), fig.notes.len(), ed.data.as_deref()), ("RC low-pass", 1, Some(Path::new("again.csv"))));
        ed.undo();
        assert!((top(&ed) - 1.0).abs() < 1e-3 && ed.data.is_none() && ed.fig.as_ref().unwrap().title == "RC low-pass");
        ed.redo();
        assert!((top(&ed) - 0.5).abs() < 1e-3 && ed.data.is_some());
        // what does not fit leaves everything as it is
        let before = format!("{:?}", ed.fig);
        again.x_unit = "Hz".into();
        assert!(ed.renew(again.made_from(Origin::Spectrum), None).is_err());
        assert!(format!("{:?}", ed.fig) == before && ed.undo.len() == steps + 1);
    }

    #[test]
    fn a_data_file_is_found_again() {
        let dir = std::env::temp_dir().join(format!("husbb_again_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (csv, saved) = (dir.join("rc.csv"), Some(dir.join("RC filter.husbbfig")));
        let mut fig = editor().fig.unwrap();
        fig.source = "rc.csv".into();
        let fig = fig.made_from(Origin::File);
        let data_of = |fig: &Figure, path: &Option<PathBuf>, data: Option<PathBuf>| update::Sources::new(false, path, &data).data_of(fig);
        assert_eq!(data_of(&fig, &saved, Some(csv.clone())), None);
        std::fs::write(&csv, "t (s),CH1 (V)\n0,1\n1,2\n").unwrap();
        // where it was read from, or beside the saved figure
        assert_eq!(data_of(&fig, &None, Some(csv.clone())), Some(csv.clone()));
        assert_eq!(data_of(&fig, &saved, None), Some(csv.clone()));
        assert_eq!(data_of(&fig, &None, None), None);
        // the source line of a record is not a file
        assert_eq!(data_of(&fig.clone().made_from(Origin::Screen), &saved, None), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn measurements_are_known_by_what_they_are() {
        let all: Vec<MeasItem> = MeasKind::all().flat_map(|k| Source::ALL.map(|s| MeasItem::new(k, s))).collect();
        let mut keys = std::collections::HashMap::new();
        for it in &all {
            assert_eq!(item_of(&item_key(it)), Some(*it));
            assert!(keys.insert(item_key(it), *it).is_none_or(|other| other == *it), "{}", item_key(it));
        }
        for not in ["", "Vpp", "-3 dB", "FREQuency", "FREQuency CH9"] {
            assert_eq!(item_of(not), None, "{not}");
        }
    }

    #[test]
    fn boxes_drop_into_corners() {
        let ed = editor();
        let f = ed.fig.as_ref().map(|fig| figure::render(fig, &look(ThemeId::Paper)).frame).unwrap();
        let p = f.plot;
        assert_eq!(place_at(&f, [p.x0 + 5.0, p.y0 + 5.0]), Place::TopLeft);
        assert_eq!(place_at(&f, [p.x1 - 5.0, p.y1 - 5.0]), Place::BottomRight);
        assert_eq!(place_at(&f, [p.x1 + 40.0, p.y0 + 5.0]), Place::Right);
        assert_eq!(place_at(&f, [p.x0 + 40.0, p.y1 + 40.0]), Place::Below);
    }

    #[test]
    fn handles_reshape_boxes() {
        let mut n = Note { kind: NoteKind::Rect, a: [0.0, 0.0], b: [1.0, 1.0], ..Note::default() };
        move_handle(&mut n, 2, [-1.0, 2.0]);
        assert_eq!((n.a, n.b), ([-1.0, 0.0], [1.0, 2.0]));
        let mut band = Note { kind: NoteKind::Band, a: [0.0, 0.0], b: [1.0, 0.0], ..Note::default() };
        move_handle(&mut band, 1, [3.0, 9.0]);
        assert_eq!(band.b, [3.0, 0.0]);
    }
}
