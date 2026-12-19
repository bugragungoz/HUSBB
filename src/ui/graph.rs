//! The graph workspace: up to four graphs of the record on screen (waveform, spectrum, XY,
//! histogram) or of the measurement history (trend, distribution), with graph tools, snapshots
//! to compare against, statistics between markers, and export as PNG, SVG, PDF or CSV.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};

use husbb::chart::{self, Axis, Chart, Rgb, Series, Style, VLine};
use husbb::figure::Bands;
use husbb::formats::write_pdf;
use husbb::spectrum::{Spectrum, Window, db};

use super::analysis::{Derived, MeasItem, Pipeline, Source, format_value};
use super::brand::Branding;
use super::icons::Icon;
use super::plot::{self, Action, PlotView, Tool};
use super::{APP_NAME, HusbbApp, MODEL, theme, widgets};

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

const SIZES: [(u32, u32, &str); 6] = [
    (1280, 720, "1280 × 720 (HD)"),
    (1920, 1080, "1920 × 1080 (Full HD)"),
    (2560, 1440, "2560 × 1440 (QHD)"),
    (3840, 2160, "3840 × 2160 (4K)"),
    (1600, 1200, "1600 × 1200 (4:3)"),
    (3508, 2480, "3508 × 2480 (A4, 300 dpi)"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportCfg {
    pub format: Format,
    pub size: (u32, u32),
    /// White background for print.
    pub light: bool,
    /// All graphs of the layout in one figure.
    pub all: bool,
    pub title: bool,
    pub stats: bool,
}

impl Default for ExportCfg {
    fn default() -> Self {
        Self { format: Format::Png, size: (1920, 1080), light: false, all: false, title: true, stats: true }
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

const TREND_COLORS: [Rgb; 6] = [Rgb(0xff, 0xe0, 0x4a), Rgb(0x4a, 0xe0, 0x8c), Rgb(0x8a, 0xb8, 0xe8), Rgb(0xff, 0x7a, 0xd8), Rgb(0xff, 0x9a, 0x5a), Rgb(0x9a, 0xe6, 0xe6)];

const MAX_SNAPSHOTS: usize = 24;

#[derive(Default)]
pub struct Workspace {
    pub views: [PlotView; 4],
    pub focus: usize,
    pub snapshots: Vec<Snapshot>,
    captures: u32,
    export_open: bool,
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

/// The statistics under a graph.
#[derive(Clone, Default)]
struct Table {
    header: String,
    cols: Vec<String>,
    rows: Vec<(Color32, Vec<String>)>,
}

impl Table {
    /// Fixed-width lines, for exported figures.
    fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.header.is_empty() {
            out.push(self.header.clone());
        }
        if self.cols.is_empty() {
            return out;
        }
        let n = self.cols.len();
        let mut w = vec![0usize; n];
        for (k, c) in self.cols.iter().enumerate() {
            w[k] = c.chars().count();
        }
        for (_, r) in &self.rows {
            for (k, c) in r.iter().enumerate().take(n) {
                w[k] = w[k].max(c.chars().count());
            }
        }
        let fmt = |cells: &[String]| -> String {
            cells
                .iter()
                .enumerate()
                .take(n)
                .map(|(k, c)| if k == 0 { format!("{c:<width$}", width = w[k]) } else { format!("{c:>width$}", width = w[k]) })
                .collect::<Vec<_>>()
                .join("  ")
        };
        out.push(fmt(&self.cols));
        for (_, r) in &self.rows {
            out.push(fmt(r));
        }
        out
    }
}

fn rgb(c: Color32) -> Rgb {
    Rgb(c.r(), c.g(), c.b())
}

fn c32(c: Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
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
                    let unit = if cfg.db { "dBV" } else { "V" };
                    c.series.push(Series::new(src.display(), unit, rgb(src.color()), xs, ys));
                }
            }
            for s in visible_snaps() {
                if let Some((df, vrms)) = &s.spectrum {
                    let xs: Vec<f64> = (1..vrms.len()).map(|i| i as f64 * df).collect();
                    let ys: Vec<f64> = vrms[1..].iter().map(|&v| conv(v)).collect();
                    c.series.push(Series::new(s.name.clone(), if cfg.db { "dBV" } else { "V" }, s.color, xs, ys).dashed(true));
                }
            }
            if cfg.db {
                c.y_span_max = Some(140.0);
            }
            c.empty = if d.is_none() { "No record yet".into() } else { "Computing the spectrum...".into() };
        }
        Kind::Xy => {
            c.x = Axis::new("CH1", "V");
            c.y = Axis::new("CH2", "V");
            if let Some(d) = d
                && let (Some(a), Some(b)) = (d.trace(Source::Ch1), d.trace(Source::Ch2))
            {
                c.series.push(Series::new("CH2 vs CH1", "V", rgb(theme::p().accent), a.volts.clone(), b.volts.clone()));
                let mut tb = Table::default();
                if let Some(ph) = d.pair.phase {
                    tb.header = format!("Phase {}→{}  {ph:.1}°", Source::Ch1.display(), Source::Ch2.display());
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
                    c.series.push(Series::new(format!("S{g} CH2 vs CH1"), "V", a.color, a.ys.clone(), b.ys.clone()).dashed(true));
                }
            }
            c.empty = "XY needs CH1 and CH2".into();
        }
        Kind::Histogram => {
            c.x = Axis::new("Voltage", "V");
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
                        tb.rows.push((c32(color), vec![name, r.n.to_string(), f(r.mean), f(r.std), f(r.min), f(r.max), f(median)]));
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
            for (k, it) in chosen.iter().enumerate() {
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
                    c.series.push(Series::new(it.label(), unit, TREND_COLORS[k % TREND_COLORS.len()], xs, ys).style(style));
                }
            }
            set_y_unit(&mut c, if cfg.relative { "Deviation from the mean" } else { "Value" });
            c.empty = if chosen.is_empty() { "Add measurements in the Measure tab".into() } else { "Waiting for measurements...".into() };
        }
        Kind::Distribution => {
            let it = cfg.item.filter(|i| items.contains(i)).or_else(|| items.first().copied());
            c.y = Axis::new("Records", "");
            c.zero_y = true;
            match it {
                Some(it) => {
                    let unit = d.map_or_else(|| it.kind.unit("V"), |d| d.unit_of(&it));
                    c.x = Axis::new(it.label(), unit);
                    c.title = format!("Distribution of {}", it.label());
                    let values: Vec<f64> = pipe.trend.series.get(&it).map(|p| p.iter().map(|p| p[1]).collect()).unwrap_or_default();
                    if let Some((xs, counts, _)) = chart::histogram(&values, cfg.bins) {
                        c.series.push(Series::new(it.label(), "", TREND_COLORS[0], xs, counts).style(Style::Bars));
                    }
                    if let Some(r) = chart::summary(&values) {
                        let col = Rgb(0xec, 0xe8, 0xe1);
                        c.vlines.push(VLine { x: r.mean, label: "μ".into(), color: col, dashed: false });
                        if r.std > 0.0 {
                            c.vlines.push(VLine { x: r.mean - r.std, label: "−σ".into(), color: col, dashed: true });
                            c.vlines.push(VLine { x: r.mean + r.std, label: "+σ".into(), color: col, dashed: true });
                        }
                        let f = |v: f64| format_value(Some(v), unit);
                        let rel = if r.mean != 0.0 { format!("{:.3}%", 100.0 * r.std / r.mean.abs()) } else { "--".into() };
                        table = Some(Table {
                            header: format!("{} records of the measurement history", r.n),
                            cols: ["", "Mean", "σ", "σ / mean", "Min", "Max", "Spread"].map(String::from).to_vec(),
                            rows: vec![(c32(TREND_COLORS[0]), vec![it.label(), f(r.mean), f(r.std), rel, f(r.min), f(r.max), f(r.pp())])],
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
    let header = match (a, b) {
        (Some(a), Some(b)) => {
            let dx = b - a;
            let mut h = format!("Between markers A and B   {dx_name} {}", chart::fmt_value(dx, xu, 5));
            if xu == "s" && dx != 0.0 {
                h += &format!("   1/{dx_name} {}", chart::fmt_value(1.0 / dx.abs(), "Hz", 5));
            }
            h
        }
        _ => format!("Visible range {} to {}   (place markers A and B with M for a region)", chart::fmt_value(x0, xu, 4), chart::fmt_value(x1, xu, 4)),
    };
    let spectrum = kind == Kind::Spectrum;
    let cols: Vec<String> = if spectrum {
        ["", "At A", "At B", "B − A", "Peak", "Peak at", "Lowest"].map(String::from).to_vec()
    } else {
        ["", "At A", "At B", "B − A", "Min", "Max", "Mean", "RMS", "Pk-pk", "σ"].map(String::from).to_vec()
    };
    let mut rows = Vec::new();
    for s in &c.series {
        let u = s.unit.as_str();
        let f = |v: Option<f64>| v.map_or("--".into(), |v| chart::fmt_value(v, u, 4));
        let va = a.and_then(|x| s.value_at(x));
        let vb = b.and_then(|x| s.value_at(x));
        let delta = va.zip(vb).map(|(a, b)| b - a);
        let r = chart::region(s, x0, x1);
        let mut row = vec![s.name.clone(), f(va), f(vb), f(delta)];
        if spectrum {
            row.push(f(r.map(|r| r.max)));
            row.push(r.map_or("--".into(), |r| chart::fmt_value(r.x_at_max, xu, 5)));
            row.push(f(r.map(|r| r.min)));
        } else {
            row.extend([f(r.map(|r| r.min)), f(r.map(|r| r.max)), f(r.map(|r| r.mean)), f(r.map(|r| r.rms)), f(r.map(|r| r.pp())), f(r.map(|r| r.std))]);
        }
        rows.push((c32(s.color), row));
    }
    Table { header, cols, rows }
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
    // a docked side panel on a laptop leaves about 1000 px: fold the display switches into a menu first
    let w = ui.available_width();
    let compact = w < 1180.0;
    let tight = w < 960.0;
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
    if compact {
        let on = switches.iter().filter(|(_, f, _)| **f).count();
        let resp = widgets::button(ui, Some(Icon::Caret), &format!("Show ({on})")).on_hover_text("Grid, legend, dots and statistics");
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
    widgets::divider(ui, 22.0);
    widgets::segmented_icons(
        ui,
        &mut gp.arrange,
        &[
            (Arrange::One, Icon::LayoutOne, "One graph"),
            (Arrange::Rows, Icon::LayoutRows, "Two graphs, one above the other"),
            (Arrange::Columns, Icon::LayoutCols, "Two graphs side by side"),
            (Arrange::Grid, Icon::LayoutGrid, "Four graphs"),
        ],
    );
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if widgets::button(ui, Some(Icon::Export), if compact { "Export..." } else { "Export graph..." })
            .on_hover_text("PNG, SVG, PDF or CSV of the selected graph or of all of them")
            .clicked()
        {
            app.graph.export_open = true;
        }
        widgets::divider(ui, 22.0);
        let caret = widgets::button(ui, Some(Icon::Caret), "");
        egui::Popup::menu(&caret).width(300.0).show(|ui| snapshot_menu(app, ui, d, window, snack));
        let mut groups: Vec<u32> = app.graph.snapshots.iter().map(|s| s.group).collect();
        groups.dedup();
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
                ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(2.0, c32(s.color)));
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
    built.chart.legend = app.prefs.graph.legend;

    let (head, cols, rows) = match &built.table {
        Some(t) => (!t.header.is_empty(), !t.cols.is_empty(), t.rows.len()),
        None => (true, true, built.chart.series.len()),
    };
    let need = 12.0 + if head { 17.0 } else { 0.0 } + if cols { 15.0 + 17.0 * rows as f32 } else { 0.0 };
    let stats_h = if app.prefs.graph.stats { need.clamp(30.0, (r.height() * 0.42).max(30.0)) } else { 0.0 };
    let plot_rect = Rect::from_min_max(pos2(r.left(), header.bottom()), pos2(r.right(), r.bottom() - stats_h));
    let opts = plot::Opts { tool: app.prefs.graph.tool, grid: built.chart.grid, legend: built.chart.legend, points: app.prefs.graph.points, hover, focused };
    let id = ui.scope_id().with(("graph", i));
    let out = plot::show(ui, plot_rect.shrink2(vec2(6.0, 4.0)), id, &built.chart, &mut app.graph.views[i], &opts);
    if out.pressed || out.hovered && ui.input(|inp| inp.pointer.any_pressed()) {
        app.graph.focus = i;
    }
    action = action.or(out.action);

    if stats_h > 0.0 {
        let sr = Rect::from_min_max(pos2(r.left(), r.bottom() - stats_h), r.max);
        let table = built.table.clone().unwrap_or_else(|| region_table(cfg.kind, &built.chart, &app.graph.views[i]));
        stats_strip(ui, sr, &table);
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
        Some(Action::CopyImage) => {
            app.graph.focus = i;
            let cfg = ExportCfg { all: false, ..app.prefs.graph.export.clone() };
            app.graph.built[i] = Some(Built { chart: built.chart.clone(), table: built.table.clone() });
            *snack = Some(match copy_figure(app, &cfg, d) {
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

/// The kind selector, the sources and the options of one graph.
fn panel_header(app: &mut HusbbApp, ui: &mut Ui, i: usize) -> Option<Action> {
    ui.spacing_mut().item_spacing.x = 6.0;
    let mut action = None;
    let n_snaps = app.graph.snapshots.len();
    let items = app.prefs.items.clone();
    let cfg = &mut app.prefs.graph.panels[i];
    let kinds: Vec<(Kind, String)> = Kind::ALL.iter().map(|k| (*k, k.label().to_string())).collect();
    let before = cfg.kind;
    widgets::combo(ui, &format!("graph_kind_{i}"), &mut cfg.kind, 112.0, &kinds);
    if cfg.kind != before {
        *cfg = PanelCfg { sources: cfg.sources, snapshots: cfg.snapshots, ..PanelCfg::of(cfg.kind) };
        app.graph.views[i] = PlotView::default();
    }
    let cfg = &mut app.prefs.graph.panels[i];
    if cfg.kind.uses_sources() {
        for src in Source::ALL {
            chip(ui, src.label(), Some(src.color()), &mut cfg.sources[src.index()]);
        }
    }
    if n_snaps > 0 && cfg.kind != Kind::Trend && cfg.kind != Kind::Distribution {
        chip(ui, "Snapshots", None, &mut cfg.snapshots);
    }
    match cfg.kind {
        Kind::Spectrum => {
            widgets::divider(ui, 18.0);
            let mut unit = cfg.db;
            if widgets::segmented(ui, &mut unit, &[(true, "dBV"), (false, "Vrms")]) {
                cfg.db = unit;
                app.graph.views[i].y = None;
            }
            let mut log = cfg.log_x;
            if chip(ui, "Log f", None, &mut log).changed() {
                cfg.log_x = log;
                app.graph.views[i].x = None;
            }
        }
        Kind::Histogram | Kind::Distribution => {
            widgets::divider(ui, 18.0);
            let bins: Vec<(usize, String)> = [16usize, 32, 40, 64, 128, 256, 512].iter().map(|&b| (b, format!("{b} bins"))).collect();
            widgets::combo(ui, &format!("graph_bins_{i}"), &mut cfg.bins, 82.0, &bins);
        }
        _ => {}
    }
    if cfg.kind == Kind::Distribution {
        let list: Vec<(Option<MeasItem>, String)> = items.iter().map(|it| (Some(*it), it.label())).collect();
        if cfg.item.is_none() {
            cfg.item = items.first().copied();
        }
        widgets::combo(ui, &format!("graph_item_{i}"), &mut cfg.item, 170.0, &list);
    }
    if cfg.kind == Kind::Trend {
        let unit_of = |it: &MeasItem| it.kind.unit(if it.source == Source::Math { "" } else { "V" });
        let current = trend_items(cfg, &items, &unit_of);
        let b = widgets::button(ui, None, &format!("Measurements ({})", current.len()));
        egui::Popup::menu(&b).width(240.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            if cfg.items.is_empty() {
                cfg.items = current.clone();
            }
            for it in &items {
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
        });
        let mut rel = cfg.relative;
        if widgets::segmented(ui, &mut rel, &[(false, "Values"), (true, "Deviation %")]) {
            cfg.relative = rel;
            app.graph.views[i].y = None;
        }
    }
    let marked = {
        let v = &app.graph.views[i];
        v.markers.iter().any(Option::is_some) || !v.notes.is_empty()
    };
    // the icons need about 100 px; in a narrow graph they fold into one menu
    let roomy = ui.available_width() >= if marked { 124.0 } else { 96.0 };
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if roomy {
            if widgets::icon_button(ui, Icon::Export, "Export this graph...", 24.0).clicked() {
                action = Some(Action::Export);
            }
            if widgets::icon_button(ui, Icon::Copy, "Copy this graph as an image", 24.0).clicked() {
                action = Some(Action::CopyImage);
            }
            if widgets::icon_button(ui, Icon::Fit, "Fit to data (double-click the graph)", 24.0).clicked() {
                app.graph.views[i].fit();
            }
            if marked && widgets::icon_button(ui, Icon::Close, "Clear the markers and notes", 24.0).clicked() {
                let v = &mut app.graph.views[i];
                v.markers = [None, None];
                v.notes.clear();
            }
        } else {
            let more = widgets::icon_button(ui, Icon::Caret, "Graph actions", 24.0);
            egui::Popup::menu(&more).width(210.0).show(|ui| {
                if ui.button("Export this graph...").clicked() {
                    action = Some(Action::Export);
                }
                if ui.button("Copy as an image").clicked() {
                    action = Some(Action::CopyImage);
                }
                if ui.button("Fit to data").clicked() {
                    app.graph.views[i].fit();
                }
                if marked && ui.button("Clear the markers and notes").clicked() {
                    let v = &mut app.graph.views[i];
                    v.markers = [None, None];
                    v.notes.clear();
                }
            });
        }
    });
    action
}

/// An on/off chip, e.g. a source of the graph. On: filled with the source's dot; off: an outline
/// with a hollow dot.
fn chip(ui: &mut Ui, label: &str, color: Option<Color32>, on: &mut bool) -> egui::Response {
    let t = theme::p();
    let font = FontId::new(11.5, theme::medium());
    let g = ui.painter().layout_no_wrap(label.to_string(), font.clone(), t.ink);
    let pad = if color.is_some() { 26.0 } else { 18.0 };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(g.size().x + pad, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let p = ui.painter();
    let fill = if *on {
        t.seg_on
    } else if resp.hovered() {
        t.hover
    } else {
        Color32::TRANSPARENT
    };
    p.rect(rect, theme::ctl_radius(22.0), fill, Stroke::new(1.0, if *on { t.line_strong } else { t.line }), StrokeKind::Inside);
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
    p.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, label, font, if *on { t.seg_on_ink } else { t.muted });
    resp
}

fn stats_strip(ui: &mut Ui, r: Rect, t: &Table) {
    let p = ui.painter_at(r);
    p.rect_filled(r, CornerRadius::ZERO, theme::p().panel);
    p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, theme::p().line));
    let inner = r.shrink2(vec2(14.0, 6.0));
    let mut y = inner.top();
    if !t.header.is_empty() {
        p.text(pos2(inner.left(), y), Align2::LEFT_TOP, &t.header, theme::mono(11.0), theme::p().muted);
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
    let gap = 22.0;
    let mut right = Vec::with_capacity(n);
    let mut x = inner.left() + 10.0;
    for (k, wk) in w.iter().enumerate() {
        x += wk;
        right.push(x);
        x += if k == 0 { gap + 6.0 } else { gap };
    }
    let left0 = inner.left() + 10.0;
    for (k, c) in t.cols.iter().enumerate() {
        let (pos, align) = if k == 0 { (pos2(left0, y), Align2::LEFT_TOP) } else { (pos2(right[k], y), Align2::RIGHT_TOP) };
        p.text(pos, align, c, head.clone(), theme::p().muted);
    }
    y += 15.0;
    for (color, row) in &t.rows {
        if y + 15.0 > inner.bottom() + 4.0 {
            p.text(pos2(left0, y - 2.0), Align2::LEFT_TOP, "…", cell.clone(), theme::p().muted);
            break;
        }
        p.rect_filled(Rect::from_min_size(pos2(inner.left(), y + 2.0), vec2(3.0, 12.0)), CornerRadius::ZERO, *color);
        for (k, c) in row.iter().enumerate().take(n) {
            if k == 0 {
                let g = p.layout_no_wrap(c.clone(), cell.clone(), theme::p().ink);
                let clip = p.with_clip_rect(Rect::from_min_max(pos2(left0, y), pos2(right[0], y + 16.0)));
                clip.galley(pos2(left0, y), g, theme::p().ink);
            } else {
                p.text(pos2(right[k], y), Align2::RIGHT_TOP, c, cell.clone(), theme::p().ink);
            }
        }
        y += 17.0;
    }
}

// --- export --------------------------------------------------------------------------------

fn subtitle(d: Option<&Derived>) -> String {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    match d {
        Some(d) => format!("Hantek {MODEL}  ·  {now}  ·  {}Sa/s  ·  {} points", husbb::measure::si(1.0 / d.dt, ""), d.points()),
        None => format!("Hantek {MODEL}  ·  {now}"),
    }
}

/// The charts to export, as on screen, with title and statistics as chosen; and the columns.
fn figure(app: &HusbbApp, cfg: &ExportCfg, d: Option<&Derived>) -> (Vec<Chart>, usize) {
    let gp = &app.prefs.graph;
    let idx: Vec<usize> = if cfg.all { (0..gp.arrange.count()).collect() } else { vec![app.graph.focus.min(3)] };
    let mut charts = Vec::new();
    for i in idx {
        let Some(b) = &app.graph.built[i] else { continue };
        let view = &app.graph.views[i];
        let mut c = view.apply(&b.chart);
        c.grid = gp.grid;
        c.legend = gp.legend;
        if cfg.title {
            if !cfg.all || i == 0 {
                c.subtitle = subtitle(d);
            }
        } else {
            c.title.clear();
        }
        if cfg.stats {
            let t = b.table.clone().unwrap_or_else(|| region_table(gp.panels[i].kind, &b.chart, view));
            c.footer = t.lines();
        }
        charts.push(c);
    }
    let cols = if cfg.all { gp.arrange.cols() } else { 1 };
    (charts, cols)
}

/// The graphs laid out for export between the title band and the signature (as switched in
/// Settings), at the scale that renders them at the chosen pixel size.
struct Picture {
    graphs: String,
    /// Height of the graphs alone, in layout units.
    h: f32,
    bands: Bands,
    scale: f32,
}

impl Picture {
    fn new(app: &HusbbApp, charts: &[Chart], cols: usize, cfg: &ExportCfg) -> Self {
        let (w, h) = (cfg.size.0.max(320) as f64, cfg.size.1.max(200) as f64);
        // lay out at a fixed logical width so that text keeps its size relative to the graph
        let logical_w = if charts.len() > 1 { 1600.0 } else { 1280.0 };
        let scale = w / logical_w;
        let theme = chart_theme(cfg.light);
        // the bands take their height from the graphs: the image keeps the chosen size
        let brand = if cfg.light { Branding::for_image(app, true) } else { Branding::new(app, app.prefs.theme) };
        let bands = brand.bands(logical_w as f32);
        let (top, bottom) = bands.heights();
        let graphs_h = (h / scale - (top + bottom) as f64).round().max(160.0);
        Picture { graphs: chart::grid_svg(charts, cols, logical_w, graphs_h, &theme), h: graphs_h as f32, bands, scale: scale as f32 }
    }

    fn svg(&self) -> String {
        self.bands.around_svg(&self.graphs, self.h)
    }

    fn pixels(&self) -> Result<(Vec<u8>, u32, u32), String> {
        let (rgba, w, h) = chart::render(&self.graphs, self.scale)?;
        self.bands.around_pixels(&rgba, w, h, self.scale)
    }
}

/// The colours of an exported graph: the theme's, as on screen, or white paper for print.
fn chart_theme(light: bool) -> chart::Theme {
    if light {
        return chart::Theme::light();
    }
    let p = theme::p();
    // the palette's translucent lines, drawn over what they lie on; the grid a little stronger
    // than on screen, for print
    let over = |bg: Color32, c: Color32, min_alpha: f32| -> Rgb {
        let a = c.a() as f32 / 255.0;
        let k = if a > 0.0 { a.max(min_alpha) / a } else { 0.0 };
        let ch = |b: u8, x: u8| (b as f32 * (1.0 - a * k) + x as f32 * k).round().clamp(0.0, 255.0) as u8;
        Rgb(ch(bg.r(), c.r()), ch(bg.g(), c.g()), ch(bg.b(), c.b()))
    };
    chart::Theme {
        light: !p.dark,
        bg: over(p.bg, p.panel, 0.0),
        plot: over(p.bg, p.screen, 0.0),
        grid: over(p.screen, p.grid, 0.16),
        grid_minor: over(p.screen, p.grid.gamma_multiply(0.5), 0.08),
        frame: over(p.panel, p.line_strong, 0.0),
        text: over(p.panel, p.ink, 0.0),
        muted: over(p.panel, p.muted, 0.0),
    }
}

fn copy_figure(app: &HusbbApp, cfg: &ExportCfg, d: Option<&Derived>) -> Result<(), String> {
    let (charts, cols) = figure(app, cfg, d);
    if charts.is_empty() {
        return Err("nothing to copy".into());
    }
    let (rgba, w, h) = Picture::new(app, &charts, cols, cfg).pixels()?;
    super::clipboard_image(w as usize, h as usize, rgba)
}

fn save_figure(app: &HusbbApp, cfg: &ExportCfg, d: Option<&Derived>, path: &Path) -> Result<(), String> {
    let (charts, cols) = figure(app, cfg, d);
    if charts.is_empty() {
        return Err("nothing to export".into());
    }
    match cfg.format {
        Format::Csv => chart::write_csv(&charts[0], path, &app.prefs.csv).map_err(|e| e.to_string()),
        // the SVG keeps the layout size; viewers scale it freely
        Format::Svg => std::fs::write(path, Picture::new(app, &charts, cols, cfg).svg()).map_err(|e| e.to_string()),
        Format::Png => {
            let (rgba, w, h) = Picture::new(app, &charts, cols, cfg).pixels()?;
            chart::save_png(path, &rgba, w, h).map_err(|e| e.to_string())
        }
        Format::Pdf => {
            let (rgba, w, h) = Picture::new(app, &charts, cols, cfg).pixels()?;
            let rgb: Vec<u8> = rgba.as_chunks::<4>().0.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
            let title = format!("{APP_NAME} - Hantek {MODEL} - {}", charts.iter().map(|c| c.title.as_str()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", "));
            write_pdf(path, &title, &[subtitle(d)], &rgb, w, h).map_err(|e| e.to_string())
        }
    }
}

fn export_dialog(app: &mut HusbbApp, ctx: &egui::Context, d: Option<&Derived>, snack: &mut Option<String>) {
    if !app.graph.export_open {
        return;
    }
    let frame = theme::dialog(22);
    let mut close = false;
    let mut save = false;
    let mut copy = false;
    let focus = app.graph.focus.min(3);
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
                widgets::segmented(ui, &mut cfg.all, &[(false, sel.as_str()), (true, "All in one figure")]);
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
            if cfg.format != Format::Svg {
                widgets::row(ui, "Size", |ui| {
                    let items: Vec<((u32, u32), String)> = SIZES.iter().map(|(w, h, l)| ((*w, *h), l.to_string())).collect();
                    widgets::combo(ui, "graph_export_size", &mut cfg.size, 220.0, &items);
                });
            }
            widgets::row(ui, "Colours", |ui| {
                widgets::segmented(ui, &mut cfg.light, &[(false, "As on screen"), (true, "White, for print")]);
            });
            widgets::row(ui, "Include", |ui| {
                widgets::check(ui, &mut cfg.title, "Title and date");
                widgets::check(ui, &mut cfg.stats, "Statistics table");
            });
            widgets::caption(
                ui,
                match cfg.format {
                    Format::Svg => "Vector graphics: sharp at any size, editable in Inkscape or Illustrator, fits in LaTeX and Word.",
                    Format::Pdf => "One A4 page with the graph, ready to print or attach.",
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
                if widgets::button_ex(ui, Some(Icon::Export), "Save...", true, true).clicked() {
                    save = true;
                }
                if widgets::button(ui, None, "Cancel").clicked() {
                    close = true;
                }
            });
        });
    });
    let cfg = app.prefs.graph.export.clone();
    if copy {
        *snack = Some(match copy_figure(app, &cfg, d) {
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
            *snack = Some(match save_figure(app, &cfg, d, &path) {
                Ok(()) => format!("Saved {}", path.display()),
                Err(e) => format!("Error: {e}"),
            });
            close = true;
        }
    }
    if close || resp.should_close() {
        app.graph.export_open = false;
    }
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
    save_figure(app, &cfg, d, path)
}

pub fn default_name(app: &HusbbApp, ext: &str) -> PathBuf {
    let kind = app.prefs.graph.panels[app.graph.focus.min(3)].kind.file_tag();
    PathBuf::from(format!("{}_{kind}.{ext}", super::file_stem()))
}
