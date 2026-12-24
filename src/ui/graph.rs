//! The graph workspace: up to four graphs of the record on screen (waveform, spectrum, XY,
//! histogram) or of the measurement history (trend, distribution), with graph tools, snapshots
//! to compare against, statistics between markers, and export as PNG, SVG, PDF or CSV.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};

use husbb::chart::{self, Axis, Chart, Rgb, Series, Style, Table, VLine};
use husbb::figure::{self, Cursor, CursorAxis, Figure, LineStyle, Note, NoteKind, Origin, Place, Role, Row, Samples, Scene, Trace, axis_frac, axis_value};
use husbb::measure::typeset;
use husbb::spectrum::{Spectrum, Window, db};
use husbb::{fonts, graph_page};

use super::analysis::{Derived, MeasItem, MeasKind, Pipeline, Source, format_sig, format_value};
use super::brand::{self, Branding};
use super::icons::{self, Icon};
use super::plot::{self, Action, PlotView, Tool};
use super::{APP_NAME, HusbbApp, MODEL, figure_view, theme, widgets};

// --- configuration -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Waveform,
    Spectrum,
    Xy,
    Histogram,
    Trend,
    Distribution,
}

impl Kind {
    pub const ALL: [Kind; 6] = [Kind::Waveform, Kind::Spectrum, Kind::Xy, Kind::Histogram, Kind::Trend, Kind::Distribution];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Waveform => "Waveform",
            Kind::Spectrum => "Spectrum",
            Kind::Xy => "XY",
            Kind::Histogram => "Histogram",
            Kind::Trend => "Trend",
            Kind::Distribution => "Distribution",
        }
    }

    /// In a sentence.
    pub fn name(self) -> &'static str {
        if self == Kind::Xy { "XY" } else { self.file_tag() }
    }

    fn file_tag(self) -> &'static str {
        match self {
            Kind::Waveform => "waveform",
            Kind::Spectrum => "spectrum",
            Kind::Xy => "xy",
            Kind::Histogram => "histogram",
            Kind::Trend => "trend",
            Kind::Distribution => "distribution",
        }
    }

    fn uses_sources(self) -> bool {
        matches!(self, Kind::Waveform | Kind::Spectrum | Kind::Histogram)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelCfg {
    pub kind: Kind,
    /// CH1, CH2, MATH.
    pub sources: [bool; 3],
    pub snapshots: bool,
    pub log_x: bool,
    pub log_y: bool,
    /// Spectrum in dBV; otherwise in volts RMS.
    pub db: bool,
    pub bins: usize,
    /// Trend: the measurements shown; empty shows the first two of the list.
    pub items: Vec<MeasItem>,
    /// Distribution: the measurement; None uses the first of the list.
    pub item: Option<MeasItem>,
    /// Trend: deviation from the mean in percent, so that different units compare.
    pub relative: bool,
}

impl Default for PanelCfg {
    fn default() -> Self {
        Self::of(Kind::Waveform)
    }
}

impl PanelCfg {
    pub fn of(kind: Kind) -> Self {
        Self {
            kind,
            sources: [true, true, false],
            snapshots: true,
            log_x: kind == Kind::Spectrum,
            log_y: false,
            db: true,
            bins: if kind == Kind::Distribution { 40 } else { 128 },
            items: Vec::new(),
            item: None,
            relative: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Arrange {
    One,
    Rows,
    Columns,
    Grid,
}

impl Arrange {
    pub fn count(self) -> usize {
        match self {
            Arrange::One => 1,
            Arrange::Rows | Arrange::Columns => 2,
            Arrange::Grid => 4,
        }
    }

    fn cols(self) -> usize {
        match self {
            Arrange::One | Arrange::Rows => 1,
            Arrange::Columns | Arrange::Grid => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    Png,
    Svg,
    Pdf,
    Csv,
}

impl Format {
    fn ext(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Svg => "svg",
            Format::Pdf => "pdf",
            Format::Csv => "csv",
        }
    }
}

/// The sizes offered for an image of graphs; a height of 0 is as much as the graphs need.
const SIZES: [(u32, u32, &str); 7] = [
    (1920, 0, "1920 wide, as high as needed"),
    (1280, 720, "1280 × 720 (HD)"),
    (1920, 1080, "1920 × 1080 (Full HD)"),
    (2560, 1440, "2560 × 1440 (QHD)"),
    (3840, 2160, "3840 × 2160 (4K)"),
    (1600, 1200, "1600 × 1200 (4:3)"),
    (3508, 2480, "3508 × 2480 (A4, 300 dpi)"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportCfg {
    pub format: Format,
    /// Pixels; a height of 0 is as much as the graphs need.
    pub size: (u32, u32),
    /// White background for print.
    pub light: bool,
    /// All graphs of the layout in one image.
    pub all: bool,
    pub title: bool,
    pub stats: bool,
}

impl Default for ExportCfg {
    fn default() -> Self {
        Self { format: Format::Png, size: (1920, 0), light: false, all: false, title: true, stats: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphPrefs {
    pub arrange: Arrange,
    pub panels: Vec<PanelCfg>,
    /// Zooming the time (or frequency) axis of one graph zooms the others of the same kind.
    pub link_x: bool,
    pub grid: bool,
    pub legend: bool,
    pub points: bool,
    pub stats: bool,
    pub tool: Tool,
    pub export: ExportCfg,
}

impl Default for GraphPrefs {
    fn default() -> Self {
        Self {
            arrange: Arrange::Rows,
            panels: vec![PanelCfg::of(Kind::Waveform), PanelCfg::of(Kind::Spectrum), PanelCfg::of(Kind::Histogram), PanelCfg::of(Kind::Trend)],
            link_x: true,
            grid: true,
            legend: true,
            points: false,
            stats: true,
            tool: Tool::Pointer,
            export: ExportCfg::default(),
        }
    }
}

impl GraphPrefs {
    fn fix(&mut self) {
        while self.panels.len() < 4 {
            let k = [Kind::Waveform, Kind::Spectrum, Kind::Histogram, Kind::Trend][self.panels.len()];
            self.panels.push(PanelCfg::of(k));
        }
        self.panels.truncate(4);
    }

    /// Sources whose spectra the visible graphs need.
    pub fn spectra(&self) -> Option<[bool; 3]> {
        let mut need = [false; 3];
        let mut any = false;
        for p in self.panels.iter().take(self.arrange.count()) {
            if p.kind == Kind::Spectrum {
                any = true;
                for (n, s) in need.iter_mut().zip(p.sources) {
                    *n |= s;
                }
            }
        }
        any.then_some(need)
    }
}

// --- runtime state -----------------------------------------------------------------------------

/// A stored trace to compare against: captured from a record or imported from a file.
pub struct Snapshot {
    pub name: String,
    pub color: Rgb,
    pub unit: String,
    pub t0: f64,
    pub dt: f64,
    pub ys: Vec<f64>,
    /// Bin spacing and RMS volts per bin.
    pub spectrum: Option<(f64, Vec<f64>)>,
    pub visible: bool,
    pub source: Option<Source>,
    /// Snapshots taken together share a group (XY pairs CH1 with CH2).
    pub group: u32,
}

impl Snapshot {
    fn times(&self) -> Vec<f64> {
        (0..self.ys.len()).map(|i| self.t0 + i as f64 * self.dt).collect()
    }
}

const SNAP_COLORS: [Rgb; 6] = [Rgb(0xd8, 0xd4, 0xcc), Rgb(0x9c, 0xc8, 0xff), Rgb(0xff, 0x9e, 0x7a), Rgb(0x7a, 0xe0, 0xd2), Rgb(0xc9, 0xa6, 0xff), Rgb(0xff, 0xd3, 0x7a)];

const MAX_SNAPSHOTS: usize = 24;

#[derive(Default)]
pub struct Workspace {
    pub views: [PlotView; 4],
    pub focus: usize,
    pub snapshots: Vec<Snapshot>,
    captures: u32,
    export_open: bool,
    /// What the export dialog says of the image: the pixels, and the points its labels print at;
    /// for the choices made there and the graph selected.
    outcome: Option<(ExportCfg, usize, (u32, u32), f32)>,
    /// How much of the toolbar is shown in words.
    bar: widgets::BarFit<5>,
    /// Charts and statistics of the last frame, for export.
    built: [Option<Built>; 4],
    /// What the trends and distributions among them were built from.
    keys: [Option<BuildKey>; 4],
}

/// What a trend or a distribution is built from. While it stays the same the panel keeps its
/// chart: a trend of hours is long to copy at every frame.
#[derive(PartialEq)]
struct BuildKey {
    cfg: PanelCfg,
    /// [`super::analysis::Trend::version`].
    version: u64,
    theme: super::theme::ThemeId,
    /// The measurements, with their names and units.
    items: Vec<(MeasItem, String, &'static str)>,
}

struct Built {
    chart: Chart,
    /// Statistics computed with the data (histograms); others follow the view.
    table: Option<Table>,
}

fn rgb(c: Color32) -> Rgb {
    Rgb(c.r(), c.g(), c.b())
}

impl Workspace {
    /// Stores the traces of `d` as snapshots.
    pub fn capture(&mut self, d: &Derived, window: Window) -> usize {
        self.captures += 1;
        let group = self.captures;
        let at = chrono::Local::now().format("%H:%M:%S");
        let mut n = 0;
        for t in &d.traces {
            let color = SNAP_COLORS[self.snapshots.len() % SNAP_COLORS.len()];
            let spectrum = Spectrum::compute(&t.volts, 1.0 / d.dt, window).map(|s| (s.df, s.vrms));
            self.snapshots.push(Snapshot {
                name: format!("S{group} {} {at}", t.label),
                color,
                unit: t.unit.to_string(),
                t0: d.t0,
                dt: d.dt,
                ys: t.volts.clone(),
                spectrum,
                visible: true,
                source: Some(t.source),
                group,
            });
            n += 1;
        }
        self.trim();
        n
    }

    /// Adds the columns of a CSV or text file as snapshots (first column: time in seconds).
    pub fn import(&mut self, path: &Path, window: Window) -> Result<usize, String> {
        let text = husbb::formats::read_text(path).map_err(|e| e.to_string())?;
        let (names, cols) = chart::read_columns(&text)?;
        let t = &cols[0];
        let n = t.len();
        let dt = (t[n - 1] - t[0]) / (n - 1) as f64;
        if !dt.is_finite() || dt <= 0.0 {
            return Err("the first column must be increasing time in seconds".into());
        }
        self.captures += 1;
        let group = self.captures;
        let stem = path.file_stem().map_or("data".into(), |s| s.to_string_lossy().to_string());
        for (name, ys) in names.iter().zip(&cols).skip(1) {
            let color = SNAP_COLORS[self.snapshots.len() % SNAP_COLORS.len()];
            let spectrum = Spectrum::compute(ys, 1.0 / dt, window).map(|s| (s.df, s.vrms));
            let unit = if name.to_lowercase().contains("mv") { "mV" } else { "V" };
            self.snapshots.push(Snapshot {
                name: format!("{stem}: {name}"),
                color,
                unit: if unit == "mV" { "V".into() } else { unit.into() },
                t0: t[0],
                dt,
                ys: if unit == "mV" { ys.iter().map(|v| v / 1000.0).collect() } else { ys.clone() },
                spectrum,
                visible: true,
                source: None,
                group,
            });
        }
        self.trim();
        Ok(cols.len() - 1)
    }

    fn trim(&mut self) {
        while self.snapshots.len() > MAX_SNAPSHOTS {
            self.snapshots.remove(0);
        }
    }

    pub fn fit_all(&mut self) {
        for v in &mut self.views {
            v.fit();
        }
    }

    pub fn focused(&mut self) -> &mut PlotView {
        &mut self.views[self.focus.min(3)]
    }

    pub fn open_export(&mut self) {
        self.export_open = true;
    }
}

// --- building charts -----------------------------------------------------------------------

/// Builds the chart of one panel from the record on screen and the measurement history.
fn build(cfg: &PanelCfg, d: Option<&Derived>, pipe: &Pipeline, items: &[MeasItem], snaps: &[Snapshot]) -> Built {
    let mut c = Chart { title: cfg.kind.label().into(), grid: true, legend: true, ..Default::default() };
    let mut table = None;
    let visible_snaps = || snaps.iter().filter(|s| s.visible && cfg.snapshots);
    match cfg.kind {
        Kind::Waveform => {
            c.x = Axis::new("Time", "s");
            c.y = Axis::new("Voltage", "V");
            if let Some(d) = d {
                let xs: Vec<f64> = (0..d.points()).map(|i| d.time(i as f64)).collect();
                for src in Source::ALL {
                    if !cfg.sources[src.index()] {
                        continue;
                    }
                    if let Some(t) = d.trace(src) {
                        c.series.push(Series::new(t.label.clone(), t.unit, rgb(src.color()), xs.clone(), t.volts.clone()));
                    }
                }
            }
            for s in visible_snaps() {
                c.series.push(Series::new(s.name.clone(), s.unit.clone(), s.color, s.times(), s.ys.clone()).dashed(true));
            }
            set_y_unit(&mut c, "Voltage");
            if matches!(c.y.unit.as_str(), "A" | "W") {
                c.y.label = quantity(&c.y.unit).into();
            }
            c.empty = if d.is_none() { "No record yet".into() } else { "Choose CH1, CH2 or MATH above".into() };
        }
        Kind::Spectrum => {
            c.x = Axis::new("Frequency", "Hz").log(cfg.log_x);
            c.y = if cfg.db { Axis::new("Level", "dBV") } else { Axis::new("Level", "V").log(cfg.log_y) };
            let conv = |v: f64| if cfg.db { db(v) } else { v };
            if let Some(d) = d {
                for (src, sp) in &d.spectra {
                    if !cfg.sources[src.index()] {
                        continue;
                    }
                    let n = sp.vrms.len();
                    let xs: Vec<f64> = (1..n).map(|i| i as f64 * sp.df).collect();
                    let ys: Vec<f64> = sp.vrms[1..].iter().map(|&v| conv(v)).collect();
                    let own = d.trace(*src).map_or("V", |t| t.unit);
                    let unit = if cfg.db { super::analysis::level_unit(own) } else { own };
                    c.series.push(Series::new(src.display(), unit, rgb(src.color()), xs, ys));
                }
            }
            for s in visible_snaps() {
                if let Some((df, vrms)) = &s.spectrum {
                    let xs: Vec<f64> = (1..vrms.len()).map(|i| i as f64 * df).collect();
                    let ys: Vec<f64> = vrms[1..].iter().map(|&v| conv(v)).collect();
                    c.series.push(Series::new(s.name.clone(), if cfg.db { super::analysis::level_unit(&s.unit) } else { &s.unit }, s.color, xs, ys).dashed(true));
                }
            }
            if let Some(unit) = c.series.first().map(|s| s.unit.clone()) {
                let one = c.series.iter().all(|s| s.unit == unit);
                c.y.unit = if one { unit } else { if cfg.db { "dB" } else { "" }.into() };
            }
            if cfg.db {
                c.y_span_max = Some(140.0);
            }
            c.empty = if d.is_none() { "No record yet".into() } else { "Computing the spectrum...".into() };
        }
        Kind::Xy => {
            let (n1, n2) = (Source::Ch1.display(), Source::Ch2.display());
            c.x = Axis::new(&n1, "V");
            c.y = Axis::new(&n2, "V");
            if let Some(d) = d
                && let (Some(a), Some(b)) = (d.trace(Source::Ch1), d.trace(Source::Ch2))
            {
                (c.x.unit, c.y.unit) = (a.unit.into(), b.unit.into());
                c.series.push(Series::new(format!("{n2} vs {n1}"), b.unit, rgb(theme::p().accent), a.volts.clone(), b.volts.clone()));
                let mut tb = Table::default();
                if let Some(ph) = d.pair.phase {
                    tb.header = format!("Phase {n1}→{n2}  {ph:.1}°");
                }
                table = Some(tb);
            }
            let groups: Vec<u32> = visible_snaps().map(|s| s.group).collect();
            for g in groups.iter().copied().collect::<std::collections::BTreeSet<_>>() {
                let a = snaps.iter().find(|s| s.group == g && s.source == Some(Source::Ch1));
                let b = snaps.iter().find(|s| s.group == g && s.source == Some(Source::Ch2));
                if let (Some(a), Some(b)) = (a, b)
                    && a.ys.len() == b.ys.len()
                {
                    c.series.push(Series::new(format!("S{g} {n2} vs {n1}"), "V", a.color, a.ys.clone(), b.ys.clone()).dashed(true));
                }
            }
            c.empty = "XY needs CH1 and CH2".into();
        }
        Kind::Histogram => {
            // (volts and amperes beside each other are values)
            let of = |t: &&str| t.to_string();
            let live = d.into_iter().flat_map(|d| Source::ALL.into_iter().filter(|s| cfg.sources[s.index()]).filter_map(|s| d.trace(s)).map(|t| t.unit));
            let units: Vec<String> = live.collect::<Vec<_>>().iter().map(of).chain(visible_snaps().map(|s| s.unit.clone())).collect();
            c.x = match units.split_first() {
                Some((u, rest)) if rest.iter().all(|r| r == u) => Axis::new(quantity(u), u),
                None => Axis::new("Voltage", "V"),
                _ => Axis::new("Value", ""),
            };
            c.y = Axis::new("Samples", "%");
            c.zero_y = true;
            let mut tb = Table { cols: ["", "Samples", "Mean", "σ", "Min", "Max", "Median"].map(String::from).to_vec(), ..Default::default() };
            let mut add = |name: String, unit: &str, color: Rgb, values: &[f64], dashed: bool, c: &mut Chart| {
                if let Some((xs, counts, _)) = chart::histogram(values, cfg.bins) {
                    let total: f64 = counts.iter().sum();
                    let ys = counts.iter().map(|n| 100.0 * n / total.max(1.0)).collect();
                    c.series.push(Series::new(name.clone(), "%", color, xs, ys).style(Style::Bars).dashed(dashed));
                    if let Some(r) = chart::summary(values) {
                        let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
                        sorted.sort_by(f64::total_cmp);
                        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(f64::NAN);
                        c.vlines.push(VLine { x: r.mean, label: String::new(), color, dashed: true });
                        let f = |v: f64| chart::fmt_value(v, unit, 4);
                        tb.rows.push((color, vec![name, r.n.to_string(), f(r.mean), f(r.std), f(r.min), f(r.max), f(median)]));
                    }
                }
            };
            if let Some(d) = d {
                for src in Source::ALL {
                    if cfg.sources[src.index()]
                        && let Some(t) = d.trace(src)
                    {
                        add(t.label.clone(), t.unit, rgb(src.color()), &t.volts, false, &mut c);
                    }
                }
            }
            for s in visible_snaps() {
                add(s.name.clone(), &s.unit, s.color, &s.ys, true, &mut c);
            }
            tb.header = "Sample values of the record (dashed line: mean)".into();
            table = Some(tb);
            c.empty = if d.is_none() { "No record yet".into() } else { "Choose CH1, CH2 or MATH above".into() };
        }
        Kind::Trend => {
            c.x = Axis::new("Elapsed", "s");
            c.y = Axis::new("Value", "");
            let unit_of = |it: &MeasItem| d.map_or_else(|| it.kind.unit("V"), |d| d.unit_of(it));
            let chosen = trend_items(cfg, items, &unit_of);
            for (it, color) in chosen.iter().zip(item_colours(&chosen)) {
                if let Some(pts) = pipe.trend.series.get(it) {
                    let xs = pts.iter().map(|p| p[0]).collect();
                    let mut ys: Vec<f64> = pts.iter().map(|p| p[1]).collect();
                    let mut unit = unit_of(it);
                    if cfg.relative {
                        let mean = chart::summary(&ys).map_or(0.0, |r| r.mean);
                        if mean != 0.0 {
                            ys.iter_mut().for_each(|v| *v = 100.0 * (*v - mean) / mean.abs());
                        }
                        unit = "%";
                    }
                    let style = if pts.len() < 2 { Style::Points } else { Style::Line };
                    c.series.push(Series::new(it.label(), unit, color, xs, ys).style(style));
                }
            }
            // named after the measurement where there is one, or after what they all are
            let kind = chosen.first().map(|it| it.kind.name()).filter(|_| chosen.iter().all(|it| it.kind.name() == chosen[0].kind.name()));
            c.title = match (&chosen[..], kind) {
                ([one], _) => format!("Trend of {}", one.label()),
                (_, Some(kind)) => format!("Trend of {kind}"),
                _ => c.title,
            };
            let unit = c.series.first().map_or("", |s| s.unit.as_str());
            let label = if cfg.relative { "Deviation from the mean" } else { kind.unwrap_or(quantity(unit)) };
            set_y_unit(&mut c, label);
            c.empty = if chosen.is_empty() { "Add measurements in the Measure tab".into() } else { "Waiting for measurements...".into() };
        }
        Kind::Distribution => {
            let it = distribution_item(cfg, items);
            c.y = Axis { whole: true, ..Axis::new("Records", "") };
            c.zero_y = true;
            match it {
                Some(it) => {
                    let unit = d.map_or_else(|| it.kind.unit("V"), |d| d.unit_of(&it));
                    c.x = Axis::new(it.label(), unit);
                    c.title = format!("Distribution of {}", it.label());
                    let color = item_colours(&[it])[0];
                    let values: Vec<f64> = pipe.trend.series.get(&it).map(|p| p.iter().map(|p| p[1]).collect()).unwrap_or_default();
                    if let Some((xs, counts, _)) = chart::histogram(&values, cfg.bins) {
                        c.series.push(Series::new(it.label(), "", color, xs, counts).style(Style::Bars));
                    }
                    if let Some(r) = chart::summary(&values) {
                        let col = rgb(theme::p().ink);
                        c.vlines.push(VLine { x: r.mean, label: "μ".into(), color: col, dashed: false });
                        if r.std > 0.0 {
                            c.vlines.push(VLine { x: r.mean - r.std, label: "−σ".into(), color: col, dashed: true });
                            c.vlines.push(VLine { x: r.mean + r.std, label: "+σ".into(), color: col, dashed: true });
                        }
                        let n = digits(r.mean, r.pp());
                        let f = |v: f64| format_value(Some(v), unit);
                        let fine = |v: f64| format_sig(Some(v), unit, n);
                        let rel = if r.mean != 0.0 { format!("{:.3}%", 100.0 * r.std / r.mean.abs()) } else { "--".into() };
                        table = Some(Table {
                            header: format!("{} records of the measurement history", r.n),
                            cols: ["", "Mean", "σ", "σ / mean", "Min", "Max", "Spread"].map(String::from).to_vec(),
                            hint: String::new(),
                            rows: vec![(color, vec![it.label(), fine(r.mean), f(r.std), rel, fine(r.min), fine(r.max), f(r.pp())])],
                        });
                    }
                    c.empty = "Waiting for measurements...".into();
                }
                None => {
                    c.x = Axis::new("Value", "");
                    c.empty = "Add measurements in the Measure tab".into();
                }
            }
        }
    }
    Built { chart: c, table }
}

/// The digits that show how values with a mean of `mean` differ, `spread` from the lowest to the
/// highest: four, or as many as there are down to a hundredth of the spread.
fn digits(mean: f64, spread: f64) -> usize {
    if spread > 0.0 && mean != 0.0 { ((mean.abs() / spread).log10().ceil() as i64 + 2).clamp(4, 7) as usize } else { 4 }
}

/// A colour for each of `items`: its channel's for the first of a channel, for the others those
/// the theme has for more traces.
fn item_colours(items: &[MeasItem]) -> Vec<Rgb> {
    let mut others = theme::p().more.into_iter().cycle();
    let first = |i: usize| !items[i].kind.is_pair() && items[..i].iter().all(|it| it.kind.is_pair() || it.source != items[i].source);
    (0..items.len()).filter_map(|i| if first(i) { Some(items[i].source.color()) } else { others.next() }).map(rgb).collect()
}

/// The measurements a trend shows: the chosen ones, or the first of the list with the ones that
/// share its unit (so that they fit one axis).
fn trend_items(cfg: &PanelCfg, items: &[MeasItem], unit_of: &dyn Fn(&MeasItem) -> &'static str) -> Vec<MeasItem> {
    if !cfg.items.is_empty() {
        return cfg.items.iter().filter(|i| items.contains(i)).copied().collect();
    }
    let Some(first) = items.first() else { return Vec::new() };
    let unit = unit_of(first);
    items.iter().filter(|i| unit_of(i) == unit).take(3).copied().collect()
}

/// The measurement whose distribution shows: the chosen one, or the first of the list.
fn distribution_item(cfg: &PanelCfg, items: &[MeasItem]) -> Option<MeasItem> {
    cfg.item.filter(|i| items.contains(i)).or_else(|| items.first().copied())
}

/// What is measured in `unit`.
fn quantity(unit: &str) -> &'static str {
    match unit {
        "V" | "Vrms" => "Voltage",
        "A" => "Current",
        "W" => "Power",
        "s" => "Time",
        "Hz" => "Frequency",
        "\u{b0}" => "Angle",
        _ => "Value",
    }
}

/// The legend says what the axes do not: a single curve of one channel against another, or of a
/// distribution, needs none.
fn needs_legend(kind: Kind, c: &Chart) -> bool {
    c.series.len() > 1 || !matches!(kind, Kind::Xy | Kind::Distribution)
}

/// The y axis carries the unit when all series share it.
fn set_y_unit(c: &mut Chart, label: &str) {
    let first = c.series.first().map(|s| s.unit.clone()).unwrap_or_else(|| c.y.unit.clone());
    let same = c.series.iter().all(|s| s.unit == first);
    c.y.unit = if same { first } else { String::new() };
    c.y.label = if same { label.into() } else { "Value (mixed units)".into() };
}

/// Statistics of the series between the markers (or of the visible range).
fn region_table(kind: Kind, c: &Chart, view: &PlotView) -> Table {
    let (a, b) = (view.markers[0], view.markers[1]);
    let (x0, x1) = view.region();
    let xu = &c.x.unit;
    let dx_name = match xu.as_str() {
        "s" => "Δt",
        "Hz" => "Δf",
        _ => "Δx",
    };
    let mut hint = String::new();
    let header = match (a, b) {
        (Some(a), Some(b)) => {
            let dx = b - a;
            let mut h = format!("Between markers A and B   {dx_name} {}", chart::fmt_value(dx, xu, 5));
            if xu == "s" && dx != 0.0 {
                h += &format!("   1/{dx_name} {}", chart::fmt_value(1.0 / dx.abs(), "Hz", 5));
            }
            h
        }
        _ => {
            hint = "(place markers A and B with M for a region)".into();
            format!("Visible range {} to {}", chart::fmt_value(x0, xu, 4), chart::fmt_value(x1, xu, 4))
        }
    };
    let spectrum = kind == Kind::Spectrum;
    // the effective value of a run of readings says nothing
    let trend = kind == Kind::Trend;
    let cols: Vec<String> = match kind {
        Kind::Spectrum => ["", "At A", "At B", "B − A", "Peak", "Peak at", "Lowest"].map(String::from).to_vec(),
        Kind::Trend => ["", "At A", "At B", "B − A", "Min", "Max", "Mean", "Pk-pk", "σ"].map(String::from).to_vec(),
        _ => ["", "At A", "At B", "B − A", "Min", "Max", "Mean", "RMS", "Pk-pk", "σ"].map(String::from).to_vec(),
    };
    let mut rows = Vec::new();
    for s in &c.series {
        let u = s.unit.as_str();
        let r = chart::region(s, x0, x1);
        // a trend is about the small differences
        let n = r.as_ref().filter(|_| trend).map_or(4, |r| digits(r.mean, r.pp()));
        let f = |v: Option<f64>| v.map_or("--".into(), |v| chart::fmt_value(v, u, 4));
        let fine = |v: Option<f64>| v.map_or("--".into(), |v| chart::fmt_value(v, u, n));
        let va = a.and_then(|x| s.value_at(x));
        let vb = b.and_then(|x| s.value_at(x));
        let delta = va.zip(vb).map(|(a, b)| b - a);
        let mut row = vec![s.name.clone(), fine(va), fine(vb), f(delta)];
        if spectrum {
            row.push(f(r.map(|r| r.max)));
            row.push(r.map_or("--".into(), |r| chart::fmt_value(r.x_at_max, xu, 5)));
            row.push(f(r.map(|r| r.min)));
        } else {
            row.extend([fine(r.map(|r| r.min)), fine(r.map(|r| r.max)), fine(r.map(|r| r.mean))]);
            row.extend((!trend).then(|| fine(r.map(|r| r.rms))));
            row.extend([f(r.map(|r| r.pp())), f(r.map(|r| r.std))]);
        }
        rows.push((s.color, row));
    }
    Table { header, hint, cols, rows }
}

// --- the view ----------------------------------------------------------------------------------

const TOOLBAR_H: f32 = 40.0;
const HEADER_H: f32 = 32.0;

/// Draws the workspace into `area`; returns the rectangle a screen export should crop to.
pub fn show(app: &mut HusbbApp, ui: &mut Ui, area: Rect, d: Option<&Derived>) -> Rect {
    app.prefs.graph.fix();
    let hover = !app.ephemeral;
    let window = app.prefs.fft.window;
    let mut snack: Option<String> = None;

    // toolbar
    let bar = Rect::from_min_size(area.min, vec2(area.width(), TOOLBAR_H));
    ui.painter().rect_filled(bar, CornerRadius::ZERO, theme::p().bg);
    ui.painter().line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, theme::p().line));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(12.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
    toolbar(app, &mut child, d, window, &mut snack);

    // panels
    let body = Rect::from_min_max(pos2(area.left(), bar.bottom() + 1.0), area.max);
    let gp = &app.prefs.graph;
    let count = gp.arrange.count();
    let cols = gp.arrange.cols();
    let rows = count.div_ceil(cols);
    let (cw, ch) = (body.width() / cols as f32, body.height() / rows as f32);
    let mut x_changed: Option<usize> = None;
    for i in 0..count {
        let r = Rect::from_min_size(pos2(body.left() + (i % cols) as f32 * cw, body.top() + (i / cols) as f32 * ch), vec2(cw, ch));
        let r = r.shrink2(vec2(if cols > 1 { 0.5 } else { 0.0 }, if rows > 1 { 0.5 } else { 0.0 }));
        if cols > 1 && i % cols == 1 {
            ui.painter().line_segment([r.left_top() - vec2(0.5, 0.0), r.left_bottom() - vec2(0.5, 0.0)], Stroke::new(1.0, theme::p().line));
        }
        if rows > 1 && i / cols == 1 {
            ui.painter().line_segment([r.left_top() - vec2(0.0, 0.5), r.right_top() - vec2(0.0, 0.5)], Stroke::new(1.0, theme::p().line));
        }
        if panel(app, ui, i, r, d, hover, &mut snack) {
            x_changed = Some(i);
        }
    }
    // linked x axes: graphs of the same kind follow the one that moved
    if let Some(i) = x_changed
        && app.prefs.graph.link_x
    {
        let kind = app.prefs.graph.panels[i].kind;
        let x = app.graph.views[i].x;
        for j in 0..count {
            if j != i && app.prefs.graph.panels[j].kind == kind && matches!(kind, Kind::Waveform | Kind::Spectrum | Kind::Trend) {
                app.graph.views[j].set_x(x);
            }
        }
    }
    export_dialog(app, ui.ctx(), d, &mut snack);
    if let Some(s) = snack {
        app.snack(s);
    }
    body
}

fn toolbar(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>, window: Window, snack: &mut Option<String>) {
    ui.spacing_mut().item_spacing.x = 6.0;
    // a docked side panel on a laptop leaves little room: words go first where the icon says it
    let mut groups: Vec<u32> = app.graph.snapshots.iter().map(|s| s.group).collect();
    groups.dedup();
    let w = ui.available_width();
    let step = app.graph.bar.step(ui, w, groups.len() as u32);
    let folded = step >= 1; // the display switches in a menu
    let compact = step >= 2; // Undo and Snapshot as icons
    let tight = step >= 3; // Fit, Link and To figure too
    let tiny = step >= 4; // the menu and Export as icons, the layouts in a menu
    let gp = &mut app.prefs.graph;
    let tools: Vec<(Tool, Icon, &str)> = Tool::ALL.iter().map(|t| (*t, t.icon(), t.tip())).collect();
    widgets::segmented_icons(ui, &mut gp.tool, &tools);
    widgets::divider(ui, 22.0);
    if widgets::button(ui, Some(Icon::Fit), if tight { "" } else { "Fit" }).on_hover_text("Fit every graph to its data (A); double-click fits one graph").clicked() {
        app.graph.fit_all();
    }
    let can_undo = app.graph.views[app.graph.focus].can_undo();
    if widgets::button_ex(ui, Some(Icon::Undo), if compact { "" } else { "Undo zoom" }, can_undo, false)
        .on_hover_text("Undo the last zoom of the selected graph (Backspace)")
        .clicked()
    {
        app.graph.focused().undo();
    }
    widgets::divider(ui, 22.0);
    let gp = &mut app.prefs.graph;
    if widgets::button_ex(ui, Some(Icon::Link), if tight { "" } else { "Link" }, true, gp.link_x)
        .on_hover_text("Link: zoom the time or frequency axis of all graphs of the same kind together")
        .clicked()
    {
        gp.link_x = !gp.link_x;
    }
    let switches = [
        ("Grid", &mut gp.grid, "Grid lines"),
        ("Legend", &mut gp.legend, "Names of the traces"),
        ("Dots", &mut gp.points, "A dot on every sample"),
        ("Statistics", &mut gp.stats, "Values at the markers and statistics of the region under each graph"),
    ];
    if folded {
        let on = switches.iter().filter(|(_, f, _)| **f).count();
        let (icon, label) = if tiny { (Icon::Eye, String::new()) } else { (Icon::Caret, format!("Show ({on})")) };
        let resp = widgets::button(ui, Some(icon), &label).on_hover_text("Show or hide: grid, legend, dots and statistics");
        egui::Popup::menu(&resp).width(250.0).show(|ui| {
            for (label, flag, tip) in switches {
                widgets::check(ui, flag, label).on_hover_text(tip);
            }
        });
    } else {
        for (label, flag, tip) in switches {
            if widgets::button_ex(ui, None, label, true, *flag).on_hover_text(tip).clicked() {
                *flag = !*flag;
            }
        }
    }
    let layouts = [
        (Arrange::One, Icon::LayoutOne, "One graph"),
        (Arrange::Rows, Icon::LayoutRows, "Two graphs, one above the other"),
        (Arrange::Columns, Icon::LayoutCols, "Two graphs side by side"),
        (Arrange::Grid, Icon::LayoutGrid, "Four graphs"),
    ];
    if tiny {
        let now = layouts.iter().find(|(a, ..)| *a == gp.arrange).map_or(Icon::LayoutOne, |(_, icon, _)| *icon);
        let resp = widgets::button(ui, Some(now), "").on_hover_text("How many graphs, and where");
        egui::Popup::menu(&resp).width(230.0).show(|ui| {
            for (a, _, label) in layouts {
                if ui.selectable_label(gp.arrange == a, label).clicked() {
                    gp.arrange = a;
                }
            }
        });
    } else {
        widgets::divider(ui, 22.0);
        widgets::segmented_icons(ui, &mut gp.arrange, &layouts);
    }
    let left_end = ui.min_rect().right();
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let label = match (tiny, compact) {
            (true, _) => "",
            (_, true) => "Export...",
            _ => "Export graph...",
        };
        if widgets::button(ui, Some(Icon::Export), label).on_hover_text("PNG, SVG, PDF or CSV of the selected graph or of all of them").clicked() {
            app.graph.export_open = true;
        }
        if widgets::button(ui, Some(Icon::Figure), if tight { "" } else { "To figure" }).on_hover_text(TO_FIGURE_TIP).clicked() {
            figure_view::run(app, figure_view::Act::FromGraph(app.graph.focus), d);
        }
        widgets::divider(ui, 22.0);
        let caret = widgets::button(ui, Some(Icon::Caret), "");
        egui::Popup::menu(&caret).width(300.0).show(|ui| snapshot_menu(app, ui, d, window, snack));
        let label = match (groups.len(), compact) {
            (0, false) => "Snapshot".to_string(),
            (0, true) => String::new(),
            (n, false) => format!("Snapshot ({n})"),
            (n, true) => n.to_string(),
        };
        if widgets::button_ex(ui, Some(Icon::Camera), &label, d.is_some(), false)
            .on_hover_text("Snapshot: keep the traces on screen to compare with later records (C)")
            .clicked()
            && let Some(d) = d
        {
            let k = app.graph.capture(d, window);
            *snack = Some(format!("Stored {k} trace(s) as snapshot S{}", app.graph.captures));
        }
        app.graph.bar.measured(ui, step, w, left_end, ui.min_rect().left());
    });
}

fn snapshot_menu(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>, window: Window, snack: &mut Option<String>) {
    if ui.add_enabled(d.is_some(), egui::Button::new("Store the traces on screen")).clicked()
        && let Some(d) = d
    {
        let k = app.graph.capture(d, window);
        *snack = Some(format!("Stored {k} trace(s) as snapshot S{}", app.graph.captures));
        ui.close();
    }
    if ui.button("Import data (CSV, TXT)...").on_hover_text("First column: time in seconds; every other column becomes a trace").clicked() {
        if let Some(path) = rfd::FileDialog::new().add_filter("Data", &["csv", "txt", "tsv"]).pick_file() {
            match app.graph.import(&path, window) {
                Ok(n) => *snack = Some(format!("Imported {n} trace(s) from {}", path.display())),
                Err(e) => *snack = Some(format!("Error: {e}")),
            }
        }
        ui.close();
    }
    if app.graph.snapshots.is_empty() {
        ui.separator();
        widgets::caption(ui, "No snapshots yet. They are drawn dashed over the live traces.");
        return;
    }
    ui.separator();
    let mut remove = None;
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for (k, s) in app.graph.snapshots.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(14.0, 18.0), Sense::hover());
                ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(2.0, plot::c32(s.color)));
                widgets::check(ui, &mut s.visible, &s.name);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::icon_button(ui, Icon::Trash, "Remove", 20.0).clicked() {
                        remove = Some(k);
                    }
                });
            });
        }
    });
    if let Some(k) = remove {
        app.graph.snapshots.remove(k);
    }
    ui.separator();
    if ui.button("Remove all snapshots").clicked() {
        app.graph.snapshots.clear();
        ui.close();
    }
}

/// One graph with its header and statistics. Returns true when its x range changed.
fn panel(app: &mut HusbbApp, ui: &mut Ui, i: usize, r: Rect, d: Option<&Derived>, hover: bool, snack: &mut Option<String>) -> bool {
    let header = Rect::from_min_size(r.min, vec2(r.width(), HEADER_H));
    let focused = app.graph.focus == i && app.prefs.graph.arrange.count() > 1;
    ui.painter().rect_filled(header, CornerRadius::ZERO, theme::p().panel);
    if focused {
        ui.painter().rect_filled(Rect::from_min_size(header.min, vec2(header.width(), 2.0)), CornerRadius::ZERO, theme::dim(theme::p().info, 0.8));
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(header.shrink2(vec2(10.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
    let mut action = panel_header(app, &mut child, i);

    let cfg = app.prefs.graph.panels[i].clone();
    let key = matches!(cfg.kind, Kind::Trend | Kind::Distribution).then(|| BuildKey {
        cfg: cfg.clone(),
        version: app.pipe.trend.version,
        theme: app.prefs.theme,
        items: app.prefs.items.iter().map(|it| (*it, it.label(), d.map_or_else(|| it.kind.unit("V"), |d| d.unit_of(it)))).collect(),
    });
    let kept = if key.is_some() && app.graph.keys[i] == key { app.graph.built[i].take() } else { None };
    let mut built = kept.unwrap_or_else(|| build(&cfg, d, &app.pipe, &app.prefs.items, &app.graph.snapshots));
    app.graph.keys[i] = key;
    built.chart.grid = app.prefs.graph.grid;
    built.chart.legend = app.prefs.graph.legend && needs_legend(cfg.kind, &built.chart);

    let (head, cols, rows) = match &built.table {
        Some(t) => (!t.header.is_empty(), !t.cols.is_empty(), t.rows.len()),
        None => (true, true, built.chart.series.len()),
    };
    let need = 12.0 + if head { 17.0 } else { 0.0 } + if cols { 15.0 + 17.0 * rows as f32 } else { 0.0 };
    let stats_h = if app.prefs.graph.stats { need.clamp(30.0, (r.height() * 0.42).max(30.0)) } else { 0.0 };
    let plot_rect = Rect::from_min_max(pos2(r.left(), header.bottom()), pos2(r.right(), r.bottom() - stats_h));
    // the table under a small graph has the names and their colours: no legend over a good part of it
    let legend_part = if stats_h > 0.0 && cols { 0.07 } else { 1.0 };
    let gp = &app.prefs.graph;
    let opts = plot::Opts { tool: gp.tool, grid: built.chart.grid, legend: built.chart.legend, legend_part, points: gp.points, hover, focused, left: 0.0 };
    let id = ui.scope_id().with(("graph", i));
    let out = plot::show(ui, plot_rect.shrink2(vec2(6.0, 4.0)), id, &built.chart, &mut app.graph.views[i], &opts);
    if out.pressed || out.hovered && ui.input(|inp| inp.pointer.any_pressed()) {
        app.graph.focus = i;
    }
    action = action.or(out.action);

    if stats_h > 0.0 {
        let sr = Rect::from_min_max(pos2(r.left(), r.bottom() - stats_h), r.max);
        let table = built.table.clone().unwrap_or_else(|| region_table(cfg.kind, &built.chart, &app.graph.views[i]));
        stats_strip(ui, sr, &table.filled());
    }

    match action {
        Some(Action::LogX) => {
            let p = &mut app.prefs.graph.panels[i];
            p.log_x = !p.log_x;
            app.graph.views[i].x = None;
        }
        Some(Action::LogY) => {
            let p = &mut app.prefs.graph.panels[i];
            p.log_y = !p.log_y;
            app.graph.views[i].y = None;
        }
        Some(Action::Export) => {
            app.graph.focus = i;
            app.graph.export_open = true;
        }
        Some(Action::ToFigure) => {
            app.graph.focus = i;
            app.graph.built[i] = Some(Built { chart: built.chart.clone(), table: built.table.clone() });
            figure_view::run(app, figure_view::Act::FromGraph(i), d);
        }
        Some(Action::CopyImage) => {
            app.graph.focus = i;
            let cfg = ExportCfg { all: false, ..app.prefs.graph.export.clone() };
            app.graph.built[i] = Some(Built { chart: built.chart.clone(), table: built.table.clone() });
            *snack = Some(match copy_graph(app, &cfg, d) {
                Ok(()) => "Graph copied to the clipboard".into(),
                Err(e) => format!("Error: {e}"),
            });
        }
        Some(Action::SaveCsv) => {
            let c = app.graph.views[i].apply(&built.chart);
            if let Some(path) =
                rfd::FileDialog::new().set_file_name(format!("{}_{}.csv", super::file_stem(), cfg.kind.file_tag())).add_filter("CSV", &["csv"]).save_file()
            {
                *snack = Some(match chart::write_csv(&c, &path, &app.prefs.csv) {
                    Ok(()) => format!("Saved {}", path.display()),
                    Err(e) => format!("Error: {e}"),
                });
            }
        }
        None => {}
    }
    app.graph.built[i] = Some(built);
    out.x_changed
}

/// Room between two controls of a header.
const GAP: f32 = 6.0;

/// How far the header of a graph gives way to its width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fold {
    /// Everything in the row.
    Open,
    /// The actions in a menu.
    Actions,
    /// And the sources as 1, 2 and M.
    Names,
    /// And the settings of the graph's kind in the menu.
    Settings,
}

impl Fold {
    /// The first that fits a header `room` wide, for the widths of its parts: the kind selector,
    /// the sources with their names and without, the settings, the actions and the menu.
    fn of(room: f32, kind: f32, named: f32, short: f32, settings: f32, actions: f32, menu: f32) -> Fold {
        [(Fold::Open, kind + named + settings + actions), (Fold::Actions, kind + named + settings + menu), (Fold::Names, kind + short + settings + menu)]
            .into_iter()
            .find(|(_, w)| *w <= room)
            .map_or(Fold::Settings, |(f, _)| f)
    }
}

const KIND_W: f32 = 112.0;
const BINS: [usize; 7] = [16, 32, 40, 64, 128, 256, 512];
const BINS_W: f32 = 82.0;
const ITEM_W: f32 = 170.0;
const ACTION: f32 = 24.0;

fn short_name(s: Source) -> &'static str {
    match s {
        Source::Ch1 => "1",
        Source::Ch2 => "2",
        Source::Math => "M",
    }
}

/// The kind selector, the sources, the settings and the actions of one graph.
fn panel_header(app: &mut HusbbApp, ui: &mut Ui, i: usize) -> Option<Action> {
    ui.spacing_mut().item_spacing.x = GAP;
    let mut action = None;
    let snaps = !app.graph.snapshots.is_empty();
    let items = app.prefs.items.clone();
    let cfg = &mut app.prefs.graph.panels[i];
    let kinds: Vec<(Kind, String)> = Kind::ALL.iter().map(|k| (*k, k.label().to_string())).collect();
    let before = cfg.kind;
    let room = ui.available_width();
    widgets::combo(ui, &format!("graph_kind_{i}"), &mut cfg.kind, KIND_W, &kinds);
    if cfg.kind != before {
        *cfg = PanelCfg { sources: cfg.sources, snapshots: cfg.snapshots, ..PanelCfg::of(cfg.kind) };
        app.graph.views[i] = PlotView::default();
    }
    let view = &mut app.graph.views[i];
    let marked = view.markers.iter().any(Option::is_some) || !view.notes.is_empty();
    let sources = if cfg.kind.uses_sources() { &Source::ALL[..] } else { &[] };
    let snaps = snaps && !matches!(cfg.kind, Kind::Trend | Kind::Distribution);
    let fold = {
        let chips = |name: fn(Source) -> &'static str| sources.iter().map(|s| chip_width(ui, name(*s), true) + GAP).sum::<f32>();
        let named = chips(Source::label) + if snaps { chip_width(ui, "Snapshots", false) + GAP } else { 0.0 };
        let short = chips(short_name) + if snaps { ICON_CHIP + GAP } else { 0.0 };
        let actions = if marked { 5.0 } else { 4.0 } * (ACTION + GAP) - GAP;
        Fold::of(room, KIND_W + GAP, named, short, settings_width(ui, cfg, &items), actions, ACTION)
    };
    for src in sources {
        if fold < Fold::Names {
            chip(ui, src.label(), Some(src.color()), &mut cfg.sources[src.index()]);
        } else {
            chip(ui, short_name(*src), Some(src.color()), &mut cfg.sources[src.index()]).on_hover_text(src.label());
        }
    }
    if snaps && fold < Fold::Names {
        chip(ui, "Snapshots", None, &mut cfg.snapshots);
    } else if snaps {
        icon_chip(ui, Icon::Camera, "Snapshots", &mut cfg.snapshots);
    }
    if fold < Fold::Settings {
        settings(ui, cfg, view, i, &items);
    }
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let clear = |v: &mut PlotView| {
            v.markers = [None, None];
            v.notes.clear();
        };
        if fold == Fold::Open {
            if widgets::icon_button(ui, Icon::Export, "Export this graph...", ACTION).clicked() {
                action = Some(Action::Export);
            }
            if widgets::icon_button(ui, Icon::Figure, TO_FIGURE_TIP, ACTION).clicked() {
                action = Some(Action::ToFigure);
            }
            if widgets::icon_button(ui, Icon::Copy, "Copy this graph as an image", ACTION).clicked() {
                action = Some(Action::CopyImage);
            }
            if widgets::icon_button(ui, Icon::Fit, "Fit to data (double-click the graph)", ACTION).clicked() {
                view.fit();
            }
            if marked && widgets::icon_button(ui, Icon::Close, "Clear the markers and notes", ACTION).clicked() {
                clear(view);
            }
            return;
        }
        let more = widgets::icon_button(ui, Icon::Caret, if fold == Fold::Settings { "Settings and actions of this graph" } else { "Graph actions" }, ACTION);
        let menu = egui::Popup::menu(&more).width(if fold == Fold::Settings { 300.0 } else { 210.0 });
        menu.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            if fold == Fold::Settings && settings_menu(ui, cfg, view, &items) {
                ui.separator();
            }
            for (label, tip, what) in [
                ("Send to figure", TO_FIGURE_TIP, Action::ToFigure),
                ("Export this graph...", "PNG, SVG, PDF or CSV", Action::Export),
                ("Copy as an image", "The graph as it shows, to paste into a document", Action::CopyImage),
            ] {
                if ui.button(label).on_hover_text(tip).clicked() {
                    action = Some(what);
                    ui.close();
                }
            }
            if ui.button("Fit to data").clicked() {
                view.fit();
                ui.close();
            }
            if marked && ui.button("Clear the markers and notes").clicked() {
                clear(view);
                ui.close();
            }
        });
    });
    action
}

/// How wide [`settings`] is.
fn settings_width(ui: &Ui, cfg: &PanelCfg, items: &[MeasItem]) -> f32 {
    let row = |w: &[f32]| w.iter().map(|w| w + GAP).sum::<f32>();
    const DIVIDER: f32 = 13.0;
    match cfg.kind {
        Kind::Spectrum => row(&[DIVIDER, widgets::width_of_segmented(ui, &["dBV", "Vrms"]), chip_width(ui, "Log f", false)]),
        Kind::Histogram => row(&[DIVIDER, BINS_W]),
        Kind::Distribution => row(&[DIVIDER, BINS_W, ITEM_W]),
        Kind::Trend => row(&[widgets::width_of_button(ui, None, &shown_label(cfg, items)), widgets::width_of_segmented(ui, &["Values", "Deviation %"])]),
        Kind::Waveform | Kind::Xy => 0.0,
    }
}

/// The measurements a trend shows.
fn shown_items(cfg: &PanelCfg, items: &[MeasItem]) -> Vec<MeasItem> {
    trend_items(cfg, items, &|it: &MeasItem| it.kind.unit(if it.source == Source::Math { "" } else { "V" }))
}

fn shown_label(cfg: &PanelCfg, items: &[MeasItem]) -> String {
    format!("Measurements ({})", shown_items(cfg, items).len())
}

/// What a graph of its kind has to set, in the row of its header.
fn settings(ui: &mut Ui, cfg: &mut PanelCfg, view: &mut PlotView, i: usize, items: &[MeasItem]) {
    match cfg.kind {
        Kind::Waveform | Kind::Xy => {}
        Kind::Spectrum => {
            widgets::divider(ui, 18.0);
            level_unit(ui, cfg, view);
            if chip(ui, "Log f", None, &mut cfg.log_x).changed() {
                view.x = None;
            }
        }
        Kind::Histogram | Kind::Distribution => {
            widgets::divider(ui, 18.0);
            let bins: Vec<(usize, String)> = BINS.iter().map(|&b| (b, format!("{b} bins"))).collect();
            widgets::combo(ui, &format!("graph_bins_{i}"), &mut cfg.bins, BINS_W, &bins);
            if cfg.kind == Kind::Distribution {
                let list: Vec<(Option<MeasItem>, String)> = items.iter().map(|it| (Some(*it), it.label())).collect();
                cfg.item = cfg.item.or(items.first().copied());
                widgets::combo(ui, &format!("graph_item_{i}"), &mut cfg.item, ITEM_W, &list);
            }
        }
        Kind::Trend => {
            let b = widgets::button(ui, None, &shown_label(cfg, items));
            egui::Popup::menu(&b).width(240.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| trend_list(ui, cfg, items));
            deviation(ui, cfg, view);
        }
    }
}

/// The same, one under the other in the menu of a narrow graph. False where there is nothing.
fn settings_menu(ui: &mut Ui, cfg: &mut PanelCfg, view: &mut PlotView, items: &[MeasItem]) -> bool {
    let bins = |ui: &mut Ui, bins: &mut usize| {
        widgets::caption(ui, "Bins");
        let names = BINS.map(|b| b.to_string());
        let list: Vec<(usize, &str)> = BINS.iter().zip(&names).map(|(b, n)| (*b, n.as_str())).collect();
        widgets::segmented(ui, bins, &list);
    };
    match cfg.kind {
        Kind::Waveform | Kind::Xy => return false,
        Kind::Spectrum => {
            level_unit(ui, cfg, view);
            if widgets::check(ui, &mut cfg.log_x, "Logarithmic frequency axis").changed() {
                view.x = None;
            }
        }
        Kind::Histogram => bins(ui, &mut cfg.bins),
        Kind::Distribution => {
            bins(ui, &mut cfg.bins);
            widgets::caption(ui, "Measurement");
            cfg.item = cfg.item.or(items.first().copied());
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                for it in items {
                    if ui.selectable_label(cfg.item == Some(*it), it.label()).clicked() {
                        cfg.item = Some(*it);
                    }
                }
            });
        }
        Kind::Trend => {
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| trend_list(ui, cfg, items));
            deviation(ui, cfg, view);
        }
    }
    true
}

fn level_unit(ui: &mut Ui, cfg: &mut PanelCfg, view: &mut PlotView) {
    if widgets::segmented(ui, &mut cfg.db, &[(true, "dBV"), (false, "Vrms")]) {
        view.y = None;
    }
}

fn deviation(ui: &mut Ui, cfg: &mut PanelCfg, view: &mut PlotView) {
    if widgets::segmented(ui, &mut cfg.relative, &[(false, "Values"), (true, "Deviation %")]) {
        view.y = None;
    }
}

/// The measurements a trend can show, those it shows ticked.
fn trend_list(ui: &mut Ui, cfg: &mut PanelCfg, items: &[MeasItem]) {
    if cfg.items.is_empty() {
        cfg.items = shown_items(cfg, items);
    }
    for it in items {
        let mut on = cfg.items.contains(it);
        if widgets::check(ui, &mut on, &it.label()).changed() {
            if on {
                cfg.items.push(*it);
            } else {
                cfg.items.retain(|x| x != it);
            }
        }
    }
    if items.is_empty() {
        widgets::caption(ui, "Add measurements in the Measure tab.");
    }
}

/// An on/off chip, e.g. a source of the graph. On: filled with the source's dot; off: an outline
/// with a hollow dot.
fn chip(ui: &mut Ui, label: &str, color: Option<Color32>, on: &mut bool) -> egui::Response {
    let t = theme::p();
    let (rect, resp) = chip_frame(ui, chip_width(ui, label, color.is_some()), on);
    let p = ui.painter();
    let mut x = rect.left() + 9.0;
    if let Some(c) = color {
        let center = pos2(x + 3.5, rect.center().y);
        if *on {
            p.circle_filled(center, 3.5, c);
        } else {
            p.circle_stroke(center, 3.0, Stroke::new(1.2, c.gamma_multiply(0.7)));
        }
        x += 12.0;
    }
    p.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, label, chip_font(), if *on { t.seg_on_ink } else { t.muted });
    resp
}

/// The same with an icon in place of the words.
fn icon_chip(ui: &mut Ui, icon: Icon, tip: &str, on: &mut bool) -> egui::Response {
    let (rect, resp) = chip_frame(ui, ICON_CHIP, on);
    let ink = if *on { theme::p().seg_on_ink } else { theme::p().muted };
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(14.0, 14.0)), icon, ink);
    resp.on_hover_text(tip)
}

const ICON_CHIP: f32 = 30.0;

fn chip_font() -> FontId {
    FontId::new(11.5, theme::medium())
}

fn chip_width(ui: &Ui, label: &str, dot: bool) -> f32 {
    ui.painter().layout_no_wrap(label.to_string(), chip_font(), theme::p().ink).size().x + if dot { 26.0 } else { 18.0 }
}

fn chip_frame(ui: &mut Ui, width: f32, on: &mut bool) -> (Rect, egui::Response) {
    let t = theme::p();
    let (rect, mut resp) = ui.allocate_exact_size(vec2(width, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let fill = if *on {
        t.seg_on
    } else if resp.hovered() {
        t.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect(rect, theme::ctl_radius(22.0), fill, Stroke::new(1.0, if *on { t.line_strong } else { t.line }), StrokeKind::Inside);
    (rect, resp)
}

/// Where the columns of a table end, for columns as wide as `w` in `room`: well apart, closer
/// together in a narrow graph, then with the names cut short, though not so far that "Frequency
/// CH1" and "Frequency CH2" read the same. A column there is still no room for is left out, as
/// half a number reads as another one.
fn column_ends(w: &[f32], room: f32) -> Vec<f32> {
    const GAP: f32 = 22.0;
    const NEAR: f32 = 11.0;
    const NAME: f32 = 92.0;
    let all: f32 = w.iter().sum();
    // the gap after the names is a little wider than the others
    let lead = 1.25;
    let gaps = (w.len() as f32 - 2.0).max(0.0) + lead;
    let gap = ((room - all) / gaps).clamp(NEAR, GAP);
    let over = (all + gaps * gap - room).max(0.0);
    let mut x = 0.0;
    let ends = w.iter().enumerate().map(|(k, wk)| {
        let wk = if k == 0 { (wk - over).max(NAME.min(*wk)) } else { *wk };
        x += match k {
            0 => wk,
            1 => lead * gap + wk,
            _ => gap + wk,
        };
        x
    });
    ends.enumerate().take_while(|(k, x)| *k == 0 || *x <= room + 0.5).map(|(_, x)| x).collect()
}

/// A line of text, cut with an ellipsis where it is wider than `width`.
fn shortened(text: &str, font: FontId, ink: Color32, width: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width + 0.5);
    job
}

fn stats_strip(ui: &mut Ui, r: Rect, t: &Table) {
    let p = ui.painter_at(r);
    p.rect_filled(r, CornerRadius::ZERO, theme::p().panel);
    p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, theme::p().line));
    let inner = r.shrink2(vec2(14.0, 6.0));
    let mut y = inner.top();
    if !t.header.is_empty() {
        // the hint only where there is room for all of it
        let font = theme::mono(11.0);
        let line = p.layout_job(shortened(&t.header, font.clone(), theme::p().muted, inner.width()));
        let hint = p.layout_no_wrap(t.hint.clone(), font, theme::p().faint);
        let at = inner.left() + line.size().x + 20.0;
        p.galley(pos2(inner.left(), y), line, theme::p().muted);
        if at + hint.size().x <= inner.right() + 4.0 {
            p.galley(pos2(at, y), hint, theme::p().faint);
        }
        y += 17.0;
    }
    if t.cols.is_empty() {
        return;
    }
    let cell = theme::mono(11.5);
    let head = FontId::new(11.0, theme::medium());
    let n = t.cols.len();
    let mut w = vec![0.0f32; n];
    for (k, c) in t.cols.iter().enumerate() {
        w[k] = p.layout_no_wrap(c.clone(), head.clone(), theme::p().muted).size().x;
    }
    for (_, row) in &t.rows {
        for (k, c) in row.iter().enumerate().take(n) {
            w[k] = w[k].max(p.layout_no_wrap(c.clone(), cell.clone(), theme::p().ink).size().x);
        }
    }
    w[0] = w[0].min(220.0);
    let left0 = inner.left() + 10.0;
    let right: Vec<f32> = column_ends(&w, inner.right() - left0).into_iter().map(|x| left0 + x).collect();
    let n = right.len();
    for (k, c) in t.cols.iter().enumerate().take(n) {
        let (pos, align) = if k == 0 { (pos2(left0, y), Align2::LEFT_TOP) } else { (pos2(right[k], y), Align2::RIGHT_TOP) };
        p.text(pos, align, c, head.clone(), theme::p().muted);
    }
    y += 15.0;
    for (color, row) in &t.rows {
        if y + 15.0 > inner.bottom() + 4.0 {
            p.text(pos2(left0, y - 2.0), Align2::LEFT_TOP, "…", cell.clone(), theme::p().muted);
            break;
        }
        p.rect_filled(Rect::from_min_size(pos2(inner.left(), y + 2.0), vec2(3.0, 12.0)), CornerRadius::ZERO, plot::c32(*color));
        for (k, c) in row.iter().enumerate().take(n) {
            if k == 0 {
                let name = shortened(c, cell.clone(), theme::p().ink, right[0] - left0);
                p.galley(pos2(left0, y), p.layout_job(name), theme::p().ink);
            } else {
                p.text(pos2(right[k], y), Align2::RIGHT_TOP, c, cell.clone(), theme::p().ink);
            }
        }
        y += 17.0;
    }
}

// --- to the figure editor ------------------------------------------------------------------

const TO_FIGURE_TIP: &str = "A figure for a report of this graph, with its zoom, markers and notes: add a title, arrows, cursors and dots, then save PNG, SVG or PDF";

/// Graph `i` as a figure for a report, as it shows.
pub fn figure(app: &HusbbApp, i: usize, d: Option<&Derived>) -> Option<Figure> {
    let b = app.graph.built.get(i)?.as_ref()?;
    let view = &app.graph.views[i];
    to_figure(app, &app.prefs.graph.panels[i], b, Some(view), Some(view.shown.0), d)
}

/// The graph of a figure once more, of the record and the measurements there are now: `settings`
/// are those it was made with, `close` what the figure shows of its axis.
pub fn figure_again(app: &HusbbApp, settings: &str, close: Option<(f64, f64)>, d: &Derived) -> Option<Figure> {
    let cfg: PanelCfg = ron::from_str(settings).ok()?;
    to_figure(app, &cfg, &build(&cfg, Some(d), &app.pipe, &app.prefs.items, &app.graph.snapshots), None, close, Some(d))
}

/// The kind of the graph a figure was made of.
pub fn kind_of(settings: &str) -> Option<Kind> {
    ron::from_str(settings).ok().map(|cfg: PanelCfg| cfg.kind)
}

/// The channels whose spectra that graph shows; none for one of another kind.
pub fn spectra_of(settings: &str) -> Option<[bool; 3]> {
    ron::from_str(settings).ok().filter(|cfg: &PanelCfg| cfg.kind == Kind::Spectrum).map(|cfg| cfg.sources)
}

/// The XY view as a figure: CH2 against CH1.
pub fn xy_figure(app: &HusbbApp, d: &Derived) -> Option<Figure> {
    let cfg = PanelCfg::of(Kind::Xy);
    let fig = to_figure(app, &cfg, &build(&cfg, Some(d), &app.pipe, &app.prefs.items, &[]), None, None, Some(d))?;
    Some(fig.made_from(Origin::Xy))
}

/// A graph as a figure, in the view it has, or with all it shows; `close` is what of its axis is
/// kept in detail.
fn to_figure(app: &HusbbApp, cfg: &PanelCfg, b: &Built, view: Option<&PlotView>, close: Option<(f64, f64)>, d: Option<&Derived>) -> Option<Figure> {
    let c = &b.chart;
    if !c.has_data() {
        return None;
    }
    let mut fig = Figure::default();
    app.prefs.figure.apply(&mut fig);
    fig.style = figure::Style::Plot;
    fig.x_per_div = 0.0;
    (fig.x_label, fig.x_unit, fig.x_log) = (c.x.label.clone(), c.x.unit.clone(), c.x.log);
    (fig.y_label, fig.y_unit, fig.y_log) = (c.y.label.clone(), c.y.unit.clone(), c.y.log);
    let shown = view.map(|v| v.shown).filter(|(x, y)| x.1 > x.0 && y.1 > y.0);

    // the traces; those of a second unit on an axis of their own
    let units: Vec<&str> = c.series.iter().fold(Vec::new(), |mut all, s| {
        if !all.contains(&s.unit.as_str()) {
            all.push(&s.unit);
        }
        all
    });
    if let [left, right] = units[..] {
        let name = |unit: &str| match c.series.iter().filter(|s| s.unit == unit).collect::<Vec<_>>()[..] {
            [one] => one.name.clone(),
            _ => quantity(unit).to_string(),
        };
        (fig.y_label, fig.y_unit) = (name(left), left.into());
        (fig.right_label, fig.right_unit) = (name(right), right.into());
    }
    let t = theme::p();
    let channels = [(rgb(t.ch1), Role::Ch1), (rgb(t.ch2), Role::Ch2), (rgb(t.math), Role::Math)];
    let mut others = 0u8;
    for s in &c.series {
        let role = channels.iter().find(|(col, _)| *col == s.color).map(|c| c.1).unwrap_or_else(|| {
            others += 1;
            Role::Other(others - 1)
        });
        let data = match (cfg.kind, close.filter(|x| x.1 > x.0)) {
            (Kind::Spectrum, Some(x)) if s.len() > 2 => {
                let df = s.xs[1] - s.xs[0];
                figure_view::spectrum_samples(df, 1..s.len() + 1, |i| if cfg.db { figure_view::rounded_db(s.ys[i - 1]) } else { s.ys[i - 1] }, x)
            }
            _ => samples(s),
        };
        fig.traces.push(Trace {
            name: s.name.clone(),
            unit: s.unit.clone(),
            role,
            width: if cfg.kind == Kind::Spectrum { 1.6 } else { 2.0 },
            line: match (s.style, s.dashed) {
                (Style::Points, _) => LineStyle::Off,
                (_, true) => LineStyle::Dashed,
                _ => LineStyle::Auto,
            },
            area: s.style == Style::Bars,
            path: !s.sorted,
            right: units.len() == 2 && s.unit == units[1],
            data: Arc::new(data),
            ..Trace::default()
        });
    }
    // a line without a name is the mean of the trace of its colour
    let top = c.series.iter().flat_map(|s| &s.ys).copied().filter(|v| v.is_finite()).fold(0.0, f64::max);
    for l in c.vlines.iter().filter(|l| l.label.is_empty()) {
        if let Some(of) = c.series.iter().position(|s| s.color == l.color) {
            let t = &fig.traces[of];
            let (name, line) = (format!("Mean {}", t.name), LineStyle::Dashed);
            let data = Arc::new(Samples { x: vec![l.x; 2], y: vec![0.0, top] });
            fig.traces.push(Trace { name, unit: t.unit.clone(), role: t.role, width: 1.6, line, data, ..Trace::default() });
        }
    }
    fig.fit();
    if let Some((x, y)) = shown {
        (fig.view.x0, fig.view.x1) = x;
        if units.len() != 2 {
            (fig.view.y0, fig.view.y1) = y;
        } else {
            fig.fit_y();
        }
    }

    // the markers as cursors, the notes as arrows, the graph's own lines with their names
    let v = fig.drawn_view();
    if let Some(view) = view {
        fig.cursors.extend(view.markers.into_iter().flatten().map(|at| Cursor { axis: CursorAxis::X, at, ..Cursor::default() }));
        for n in &view.notes {
            let (fx, fy) = (axis_frac(n.x, v.x0, v.x1, fig.x_log), axis_frac(n.y, v.y0, v.y1, fig.y_log));
            let tail = [fx + if fx > 0.75 { -0.08 } else { 0.08 }, fy + if fy > 0.8 { -0.14 } else { 0.14 }];
            let a = [axis_value(tail[0], v.x0, v.x1, fig.x_log), axis_value(tail[1], v.y0, v.y1, fig.y_log)];
            fig.notes.push(Note { kind: NoteKind::Arrow, a, b: [n.x, n.y], text: n.text.clone(), ..Note::default() });
        }
    }
    for l in c.vlines.iter().filter(|l| !l.label.is_empty()) {
        let (a, b) = ([l.x, v.y1], [l.x, v.y0]);
        let (text, found) = (l.label.clone(), Some((l.x, l.label.clone())));
        fig.notes.push(Note { kind: NoteKind::Line, a, b, text, width: 1.5, dashed: l.dashed, found, ..Note::default() });
    }

    // what the graph is of
    let of = |src: Source| cfg.sources[src.index()];
    let rows_of = |tb: &Table| {
        // column by column: the means one under the other, then the deviations; of several traces
        // only what tells them apart
        let mut out = Vec::new();
        let many = tb.rows.len() > 1;
        for (k, col) in tb.cols.iter().enumerate().skip(1).filter(|(_, c)| !many || !matches!(c.as_str(), "Samples" | "Median")) {
            for ((_, cells), tr) in tb.rows.iter().zip(&fig.traces) {
                let name = if many { format!("{col} {}", tr.name) } else { col.clone() };
                out.extend(cells.get(k).map(|v| Row { name, value: v.clone(), role: Some(tr.role), ..Row::default() }));
            }
        }
        out
    };
    if cfg.kind != Kind::Waveform {
        fig.title = c.title.clone();
    }
    match (cfg.kind, d) {
        (Kind::Waveform, Some(d)) => {
            fig.table = figure_view::measurement_rows(app, d);
            fig.info = figure_view::settings_line(d, cfg.sources);
        }
        (Kind::Spectrum, Some(d)) => {
            if let Some((_, sp)) = d.spectra.iter().find(|(s, _)| of(*s)) {
                fig.subtitle = figure_view::spectrum_line(d, sp);
            }
            if of(app.prefs.fft.main) {
                fig.table = figure_view::distortion_rows(app, d);
            }
        }
        (Kind::Xy, Some(d)) => {
            fig.title = format!("{} against {}", fig.y_label, fig.x_label);
            fig.info = figure_view::settings_line(d, [true, true, false]);
            let row = |name: String, value: String, role| Row { name, value, role, ..Row::default() };
            let of = |kind: MeasKind, src: Source| figure_view::item_key(&MeasItem::new(kind, src));
            for src in [Source::Ch1, Source::Ch2] {
                if let Some(f) = d.meas.get(&src).and_then(|m| m.freq) {
                    let r = row(format!("Frequency {}", src.display()), format_value(Some(f), "Hz"), Some(figure_view::role_of(src)));
                    fig.table.push(Row { item: of(MeasKind::Freq, src), ..r });
                }
            }
            if let Some(ph) = d.pair.phase {
                let r = row(format!("Phase {}\u{2192}{}", fig.x_label, fig.y_label), format_value(Some(ph), "\u{b0}"), None);
                fig.table.push(Row { item: of(MeasKind::Phase, Source::Ch1), ..r });
            }
        }
        (Kind::Histogram, d) => {
            fig.table = b.table.as_ref().map(rows_of).unwrap_or_default();
            fig.info = d.map(|d| figure_view::settings_line(d, cfg.sources)).unwrap_or_default();
        }
        (Kind::Distribution, _) => {
            if let Some(tb) = &b.table {
                (fig.table, fig.subtitle) = (rows_of(tb), typeset(&tb.header));
            }
        }
        (Kind::Trend, _) => {
            for (s, tr) in c.series.iter().zip(&fig.traces) {
                if let (Some(r), Some(last)) = (chart::summary(&s.ys), s.ys.last()) {
                    let f = |v: f64| format_sig(Some(v), &s.unit, digits(r.mean, r.pp()));
                    fig.table.push(Row { name: s.name.clone(), value: f(*last), stats: vec![f(r.mean), f(r.min), f(r.max)], role: Some(tr.role), ..Row::default() });
                }
            }
            // the statistics are what it is for: under the plot there is room for them
            if fig.table_place != Place::Off {
                (fig.table_place, fig.table_stats) = (Place::Below, true);
            }
        }
        _ => {}
    }
    fig.source = figure_view::source_line();
    app.prefs.figure.shape(&mut fig);

    // one trace has its name on the axes or in the title
    if fig.traces.len() == 1 && cfg.kind != Kind::Trend {
        fig.legend = Place::Off;
    }
    if cfg.kind == Kind::Xy {
        // a page that is no wider than 4:3, and round circles
        fig.set_page(app.prefs.figure.page_xy());
        let zoomed = view.is_some_and(|v| v.x.is_some() || v.y.is_some());
        if !zoomed && fig.suits_equal_scales() {
            fig.fit();
            fig.equal = true;
        }
    }
    // the graph it is, whatever its panel shows later
    let mut kept = cfg.clone();
    match kept.kind {
        Kind::Trend => kept.items = trend_items(cfg, &app.prefs.items, &|it| d.map_or_else(|| it.kind.unit("V"), |d| d.unit_of(it))),
        Kind::Distribution => kept.item = distribution_item(cfg, &app.prefs.items),
        _ => {}
    }
    let as_drawn = |zoom: fn(&PlotView) -> bool| view.is_none_or(|v| !zoom(v));
    let from = Origin::Graph(ron::to_string(&kept).unwrap_or_default());
    Some(fig.made_from(from).following(as_drawn(|v| v.x.is_some()), as_drawn(|v| v.y.is_some())))
}

/// The points of a graph's trace as a figure keeps them: bars as the outline of their tops, with a
/// gap where there are none, and steps with their corners.
fn samples(s: &Series) -> Samples {
    let mut out = Samples::default();
    let mut put = |x: f64, y: f64| {
        out.x.push(x);
        out.y.push(y);
    };
    match s.style {
        Style::Bars => {
            let half = s.bin_width() / 2.0;
            let mut up = false;
            for (x, &y) in s.xs.iter().zip(&s.ys) {
                if up != (y > 0.0) {
                    put(x - half, 0.0);
                }
                up = y > 0.0;
                if up {
                    put(x - half, y);
                    put(x + half, y);
                } else {
                    put(x - half, f64::NAN);
                }
            }
            if let Some(end) = s.xs.last().filter(|_| up) {
                put(end + half, 0.0);
            }
        }
        Style::Step => {
            for (i, (x, y)) in s.xs.iter().zip(&s.ys).enumerate() {
                if i > 0 {
                    put(*x, s.ys[i - 1]);
                }
                put(*x, *y);
            }
        }
        Style::Line | Style::Points => return Samples { x: s.xs.clone(), y: s.ys.clone() },
    }
    out
}

// --- export --------------------------------------------------------------------------------

/// What an exported graph says under its title: where the record is from, unless the band above it
/// does, and how it was sampled.
fn subtitle(app: &HusbbApp, d: Option<&Derived>) -> String {
    let mut parts = Vec::new();
    if !app.prefs.figure.header {
        parts.push(format!("Hantek {MODEL}"));
        parts.push(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string());
    }
    if let Some(d) = d {
        parts.push(format!("{}Sa/s", husbb::measure::si(1.0 / d.dt, "")));
        parts.push(format!("{} points", d.points()));
    }
    parts.join("  ·  ")
}

/// The charts to export, as on screen, with title and statistics as chosen; and the columns.
fn exported(app: &HusbbApp, cfg: &ExportCfg, d: Option<&Derived>) -> (Vec<Chart>, usize) {
    let gp = &app.prefs.graph;
    let idx: Vec<usize> = if cfg.all { (0..gp.arrange.count()).collect() } else { vec![app.graph.focus.min(3)] };
    let mut charts = Vec::new();
    for i in idx {
        let Some(b) = &app.graph.built[i] else { continue };
        let view = &app.graph.views[i];
        let mut c = view.apply(&b.chart);
        c.grid = gp.grid;
        c.legend = gp.legend && needs_legend(gp.panels[i].kind, &c);
        if cfg.title {
            if !cfg.all || i == 0 {
                c.subtitle = subtitle(app, d);
            }
        } else {
            c.title.clear();
        }
        if cfg.stats {
            let t = b.table.clone().unwrap_or_else(|| region_table(gp.panels[i].kind, &b.chart, view));
            c.table = Some(t.for_file());
        }
        charts.push(c);
    }
    let cols = if cfg.all { gp.arrange.cols() } else { 1 };
    (charts, cols)
}

/// The pixels of an image of `charts`: those chosen, or as high as the graphs need with their
/// labels at the size set for figures.
fn image_size(app: &HusbbApp, cfg: &ExportCfg, charts: &[Chart], cols: usize) -> (u32, u32) {
    let (w, h) = cfg.size;
    if h > 0 {
        return cfg.size;
    }
    let set = app.prefs.figure.page();
    (w, (w as f32 * graph_page::fitting(charts, cols, set.print_cm, set.points().0)).round() as u32)
}

fn aspect(size: (u32, u32)) -> f32 {
    size.1.max(200) as f32 / size.0.max(320) as f32
}

/// The width `charts` are laid out at for an image of `size` pixels: in whole units, as the bands
/// and the files are, since the page is painted up to its edges.
fn page_width(app: &HusbbApp, charts: &[Chart], cols: usize, size: (u32, u32)) -> f32 {
    let set = app.prefs.figure.page();
    graph_page::width(charts, cols, aspect(size), set.print_cm, set.points().0).round()
}

/// `charts` laid out for a file of `size` pixels between the title band and the signature (as
/// switched in Settings), in the colours and the font of the app's figures, or on white paper.
pub(super) fn page(app: &HusbbApp, mut charts: Vec<Chart>, cols: usize, size: (u32, u32), paper: bool) -> Scene {
    let look = if paper { brand::paper(app.prefs.theme) } else { figure_view::look(app.prefs.theme) };
    // the theme's colours in this look's: on paper, those of a light theme
    let t = theme::p();
    let theirs = [t.ch1, t.ch2, t.math].into_iter().chain(t.more).chain([t.ink]).map(rgb);
    let ours = look.traces.into_iter().chain(look.extra).chain([look.ink]).map(|c| Rgb(c.0, c.1, c.2));
    let pairs: Vec<(Rgb, Rgb)> = theirs.zip(ours).collect();
    let own = |c: &mut Rgb| {
        if let Some((_, ours)) = pairs.iter().find(|(theirs, _)| theirs == c) {
            *c = *ours;
        }
    };
    for c in &mut charts {
        c.series.iter_mut().for_each(|s| own(&mut s.color));
        c.vlines.iter_mut().for_each(|l| own(&mut l.color));
        c.table.iter_mut().flat_map(|t| &mut t.rows).for_each(|r| own(&mut r.0));
    }
    let aspect = aspect(size);
    let w = page_width(app, &charts, cols, size);
    fonts::with_face(app.prefs.figure.face, || {
        let bands = Branding::with_look(app, look.clone()).bands(w);
        let (top, bottom) = bands.heights();
        let h = ((w * aspect).round() - top - bottom).max(160.0);
        bands.around(graph_page::page(&charts, cols, w, h, &look), w, h)
    })
}

/// Writes a page laid out for `size` as PNG of that many pixels, as SVG or as PDF, by the
/// extension of `path`. The file carries how wide figures print (Settings), so Word and LaTeX
/// place it so.
pub(super) fn write_page(app: &HusbbApp, page: &Scene, path: &Path, size: (u32, u32), title: &str) -> Result<(), String> {
    let cm = app.prefs.figure.page().print_cm;
    match path.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
        Some("svg") => std::fs::write(path, figure::svg_printed(page, cm, app.prefs.figure.letters)).map_err(|e| e.to_string()),
        Some("pdf") => std::fs::write(path, husbb::pdf::write(page, title, cm)).map_err(|e| e.to_string()),
        _ => {
            let rgba = figure::png_sized(page, size.0, size.1)?;
            chart::save_png_printed(path, &rgba, size.0, size.1, cm).map_err(|e| e.to_string())
        }
    }
}

fn copy_graph(app: &HusbbApp, cfg: &ExportCfg, d: Option<&Derived>) -> Result<(), String> {
    let (charts, cols) = exported(app, cfg, d);
    if charts.is_empty() {
        return Err("nothing to copy".into());
    }
    let (w, h) = image_size(app, cfg, &charts, cols);
    let rgba = figure::png_sized(&page(app, charts, cols, (w, h), cfg.light), w, h)?;
    super::clipboard_image(w as usize, h as usize, rgba)
}

fn save_graph(app: &HusbbApp, cfg: &ExportCfg, d: Option<&Derived>, path: &Path) -> Result<(), String> {
    let (charts, cols) = exported(app, cfg, d);
    if charts.is_empty() {
        return Err("nothing to export".into());
    }
    if cfg.format == Format::Csv {
        return chart::write_csv(&charts[0], path, &app.prefs.csv).map_err(|e| e.to_string());
    }
    let title = format!("{APP_NAME} - Hantek {MODEL} - {}", charts.iter().map(|c| c.title.as_str()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", "));
    let size = image_size(app, cfg, &charts, cols);
    write_page(app, &page(app, charts, cols, size, cfg.light), path, size, &title)
}

fn export_dialog(app: &mut HusbbApp, ctx: &egui::Context, d: Option<&Derived>, snack: &mut Option<String>) {
    if !app.graph.export_open {
        return;
    }
    let frame = theme::dialog(22);
    let mut close = false;
    let mut save = false;
    let mut copy = false;
    let mut to_settings = false;
    let focus = app.graph.focus.min(3);
    let outcome = outcome(app, d);
    let focus_name = app.graph.built[focus].as_ref().map_or_else(|| app.prefs.graph.panels[focus].kind.label().to_string(), |b| b.chart.title.clone());
    let many = app.prefs.graph.arrange.count() > 1;
    let resp = egui::Modal::new(egui::Id::unique("graph_export")).frame(frame).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
        ui.label(RichText::new("Export graph").font(FontId::new(15.0, theme::semibold())));
        let cfg = &mut app.prefs.graph.export;
        widgets::row(ui, "Graph", |ui| {
            if many {
                let sel = format!("Selected: {focus_name}");
                widgets::segmented(ui, &mut cfg.all, &[(false, sel.as_str()), (true, "All in one image")]);
            } else {
                cfg.all = false;
                ui.label(RichText::new(&focus_name).size(12.5));
            }
        });
        widgets::row(ui, "Format", |ui| {
            widgets::segmented(ui, &mut cfg.format, &[(Format::Png, "PNG"), (Format::Svg, "SVG"), (Format::Pdf, "PDF"), (Format::Csv, "CSV")]);
        });
        if cfg.format == Format::Csv {
            cfg.all = false;
            widgets::caption(ui, "The data of the selected graph within its visible range, one column per trace.");
        } else {
            widgets::row(ui, "Size", |ui| {
                let items: Vec<((u32, u32), String)> = SIZES.iter().map(|(w, h, l)| ((*w, *h), l.to_string())).collect();
                widgets::combo(ui, "graph_export_size", &mut cfg.size, 220.0, &items);
            });
            widgets::row(ui, "Colours", |ui| {
                widgets::segmented(ui, &mut cfg.light, &[(false, "As on screen"), (true, "White, for print")]);
            });
            widgets::row(ui, "Include", |ui| {
                widgets::check(ui, &mut cfg.title, "Title and date");
                widgets::check(ui, &mut cfg.stats, "Statistics table");
            });
            let set = app.prefs.figure.page();
            if let Some((w, h, pt)) = outcome {
                let shape = match cfg.format {
                    Format::Png => format!("{w} × {h} px"),
                    _ => format!("Vectors, {:.1} × {:.1} cm", set.print_cm, set.print_cm * h as f32 / w.max(1) as f32),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(5.0, 2.0);
                    let small = figure_view::too_small(pt);
                    let text = match (cfg.format, small) {
                        (_, true) => format!("{shape}, with labels of {pt:.1} pt on paper: hard to read. Choose \"as high as needed\" or fewer graphs."),
                        (Format::Png, _) => format!("{shape}, prints {:.1} cm wide with labels of {pt:.1} pt", set.print_cm),
                        _ => format!("{shape}, with labels of {pt:.1} pt"),
                    };
                    ui.label(RichText::new(text).size(11.5).color(if small { theme::p().warn } else { theme::p().muted }));
                    if ui.link(RichText::new("Change").size(11.5)).on_hover_text("Settings, Images and figures: the print width and the axis labels").clicked() {
                        to_settings = true;
                    }
                });
            }
            widgets::caption(
                ui,
                match cfg.format {
                    Format::Svg => "Sharp at any size, for Word, Inkscape or Illustrator.",
                    Format::Pdf => "Sharp at any size, on a page of the image's own size, for LaTeX.",
                    _ => "Markers, notes, zoom and snapshots are exported as you see them.",
                },
            );
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if cfg.format != Format::Csv && widgets::button(ui, Some(Icon::Copy), "Copy image").clicked() {
                copy = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary(ui, Some(Icon::Export), "Save...", true).clicked() {
                    save = true;
                }
                if widgets::button(ui, None, "Cancel").clicked() {
                    close = true;
                }
            });
        });
    });
    let cfg = app.prefs.graph.export.clone();
    if to_settings {
        app.open_settings(super::settings::Section::Images);
        close = true;
    }
    if copy {
        *snack = Some(match copy_graph(app, &cfg, d) {
            Ok(()) => "Graph copied to the clipboard".into(),
            Err(e) => format!("Error: {e}"),
        });
        close = true;
    }
    if save {
        let tag = if cfg.all { "graphs".to_string() } else { app.prefs.graph.panels[focus].kind.file_tag().to_string() };
        let name = format!("{}_{tag}.{}", super::file_stem(), cfg.format.ext());
        let mut dialog = rfd::FileDialog::new().set_file_name(&name).add_filter(cfg.format.ext().to_uppercase(), &[cfg.format.ext()]);
        if let Some(dir) = &app.prefs.export_dir {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.save_file() {
            *snack = Some(match save_graph(app, &cfg, d, &path) {
                Ok(()) => format!("Saved {}", path.display()),
                Err(e) => format!("Error: {e}"),
            });
            close = true;
        }
    }
    if close || resp.should_close() {
        app.graph.export_open = false;
        app.graph.outcome = None;
    }
}

/// The pixels of the image the export dialog is set to, and the points its labels print at.
fn outcome(app: &mut HusbbApp, d: Option<&Derived>) -> Option<(u32, u32, f32)> {
    let (cfg, focus) = (app.prefs.graph.export.clone(), app.graph.focus);
    if cfg.format == Format::Csv {
        return None;
    }
    let known = app.graph.outcome.as_ref().filter(|(c, f, ..)| (c, f) == (&cfg, &focus)).map(|(.., size, pt)| (*size, *pt));
    let (size, pt) = known.unwrap_or_else(|| {
        let (charts, cols) = exported(app, &cfg, d);
        let size = image_size(app, &cfg, &charts, cols);
        let cm = app.prefs.figure.page().print_cm;
        let pt = graph_page::points(page_width(app, &charts, cols, size), cm);
        app.graph.outcome = Some((cfg, focus, size, pt));
        (size, pt)
    });
    Some((size.0, size.1, pt))
}

/// Saves the selected graph without a dialog (automation and the E key in this view).
pub fn export_to(app: &HusbbApp, d: Option<&Derived>, path: &Path, all: bool) -> Result<(), String> {
    let mut cfg = app.prefs.graph.export.clone();
    cfg.all = all;
    cfg.format = match path.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
        Some("svg") => Format::Svg,
        Some("pdf") => Format::Pdf,
        Some("csv") => Format::Csv,
        _ => Format::Png,
    };
    save_graph(app, &cfg, d, path)
}

pub fn default_name(app: &HusbbApp, ext: &str) -> PathBuf {
    let kind = app.prefs.graph.panels[app.graph.focus.min(3)].kind.file_tag();
    PathBuf::from(format!("{}_{kind}.{ext}", super::file_stem()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(s: &Series) -> Vec<(f64, Option<f64>)> {
        let d = samples(s);
        d.x.iter().copied().zip(d.y.iter().map(|y| y.is_finite().then_some(*y))).collect()
    }

    #[test]
    fn bars_go_into_a_figure_as_the_outline_of_their_tops() {
        let bars = |ys: &[f64]| Series::new("CH1", "%", Rgb(0, 0, 0), (0..ys.len()).map(|i| i as f64).collect(), ys.to_vec()).style(Style::Bars);
        // up at the left of the first, over the tops, down at the right of the last, and a gap
        // where there are none
        let two = [(-0.5, Some(0.0)), (-0.5, Some(2.0)), (0.5, Some(2.0)), (0.5, Some(3.0)), (1.5, Some(3.0)), (1.5, Some(0.0)), (1.5, None)];
        let last = [(2.5, Some(0.0)), (2.5, Some(1.0)), (3.5, Some(1.0)), (3.5, Some(0.0))];
        assert_eq!(points(&bars(&[2.0, 3.0, 0.0, 1.0])), [&two[..], &last[..]].concat());
        let steps = Series::new("CH1", "V", Rgb(0, 0, 0), vec![0.0, 1.0, 2.0], vec![1.0, 2.0, 0.0]).style(Style::Step);
        assert_eq!(points(&steps), [(0.0, Some(1.0)), (1.0, Some(1.0)), (1.0, Some(2.0)), (2.0, Some(2.0)), (2.0, Some(0.0))]);
    }

    #[test]
    fn digits_show_how_values_differ() {
        // about 1 kHz, 2.8 Hz from the lowest to the highest: 998.40 Hz to 1.0012 kHz
        assert_eq!(digits(1000.0, 2.8), 5);
        assert_eq!(digits(1000.0, 3e-3), 7);
        assert_eq!(digits(-3.3, 1.0), 4);
        assert_eq!((digits(3.3, 0.0), digits(0.0, 1.0)), (4, 4));
    }

    #[test]
    fn a_table_fits_a_narrow_graph() {
        let w = [120.0, 50.0, 50.0, 50.0];
        // with room to spare the columns stand apart, the names a little more
        let wide = column_ends(&w, 600.0);
        assert_eq!(wide, [120.0, 197.5, 269.5, 341.5]);
        // with less they move together and still end inside
        let close = column_ends(&w, 315.0);
        assert!((close[3] - 315.0).abs() < 0.1 && close[1] - close[0] > 60.0, "{close:?}");
        // then the names give way
        let short = column_ends(&w, 290.0);
        assert!(short[3] <= 290.1 && short[0] < 120.0 && short[0] >= 92.0, "{short:?}");
        // and at last whole columns, never a part of one
        let few = column_ends(&w, 230.0);
        assert_eq!(few.len(), 3);
        assert!(few[2] <= 230.0, "{few:?}");
        assert_eq!(column_ends(&w, 10.0).len(), 1);
    }

    #[test]
    fn a_header_folds_step_by_step() {
        let of = |room: f32| Fold::of(room, 118.0, 250.0, 150.0, 180.0, 114.0, 24.0);
        assert_eq!(of(700.0), Fold::Open);
        assert_eq!(of(662.0), Fold::Open);
        assert_eq!(of(661.0), Fold::Actions);
        assert_eq!(of(571.0), Fold::Names);
        assert_eq!(of(472.0), Fold::Names);
        assert_eq!(of(471.0), Fold::Settings);
        assert_eq!(of(100.0), Fold::Settings);
        assert!(Fold::Open < Fold::Actions && Fold::Actions < Fold::Names && Fold::Names < Fold::Settings);
    }

    #[test]
    fn a_trend_has_the_colours_of_its_channels() {
        let it = |kind, source| MeasItem { kind, source };
        let t = theme::p();
        let items = [it(MeasKind::Freq, Source::Ch2), it(MeasKind::Vpp, Source::Ch2), it(MeasKind::Freq, Source::Ch1), it(MeasKind::Phase, Source::Ch1)];
        assert_eq!(item_colours(&items), [t.ch2, t.more[0], t.ch1, t.more[1]].map(rgb));
        // the light themes' own colours stay on white paper
        for id in theme::ThemeId::ALL {
            let p = theme::palette(id);
            for c in [p.ch1, p.ch2, p.math].into_iter().chain(p.more).filter(|_| !p.dark).map(rgb) {
                assert_eq!(c.on_light(), c, "{id:?}");
            }
        }
    }
}
