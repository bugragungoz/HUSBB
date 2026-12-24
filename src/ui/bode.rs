//! Bode view: frequency response with the scope's own generator. Sweep settings on the left,
//! gain and phase over a logarithmic frequency axis on the right, bandwidth and stability margins,
//! CSV and PNG export.

use std::path::PathBuf;
use std::time::Instant;

use eframe::egui::{self, Align, Color32, CornerRadius, Layout, Rect, RichText, Stroke, Ui, pos2, vec2};
use husbb::acquire::Shared;
use husbb::bode::{self, Config, Point, Summary, Sweep};
use husbb::chart::{self, Axis, Chart, Rgb, Series, Span, Style, VLine};
use husbb::demo::RECORD_DIVS;
use husbb::figure::{Cursor, Figure, Origin, Place, Role, Row, Samples, Style as FigStyle, Trace};
use husbb::measure::{si, typeset};
use std::sync::Arc;

use super::icons::Icon;
use super::plot::{self, PlotView, Tool};
use super::{APP_NAME, HusbbApp, MODEL, ViewMode, controls, theme, widgets};

/// The sweep and the two graph views, kept while the app runs.
#[derive(Default)]
pub struct BodeState {
    pub sweep: Option<Sweep>,
    views: [PlotView; 2],
    /// The room the wider labels of the two graphs take, so that both start on one line.
    left: f32,
    /// Automation: start a sweep as soon as the scope delivers records.
    pub auto_start: bool,
}

impl BodeState {
    pub fn new(auto_start: bool) -> Self {
        Self { auto_start, ..Default::default() }
    }

    pub(super) fn points(&self) -> &[Point] {
        self.sweep.as_ref().map_or(&[], |s| &s.points)
    }

    pub fn running(&self) -> bool {
        self.sweep.as_ref().is_some_and(Sweep::running)
    }

    /// A sweep has run to its end (or was stopped) and left points.
    pub fn done(&self) -> bool {
        self.sweep.as_ref().is_some_and(|s| !s.running() && !s.points.is_empty())
    }
}

/// Drives a running sweep; call once per frame, whatever view is shown.
pub fn tick(app: &mut HusbbApp, shared: &Shared, ready: bool) {
    if app.bode.auto_start && ready && shared.frame.is_some() {
        app.bode.auto_start = false;
        start(app, shared);
    }
    let mut finished = None;
    if let Some(sweep) = app.bode.sweep.as_mut().filter(|s| s.running()) {
        if ready {
            for c in sweep.tick(shared.frame.as_ref(), Instant::now()) {
                app.acq.send(c);
            }
        } else {
            sweep.stop();
            sweep.status = "Stopped: the link to the scope is off".into();
        }
        if !sweep.running() {
            finished = Some(sweep.status.clone());
        }
    }
    // in this view the line beside the start button says it
    if let Some(msg) = finished
        && app.prefs.view != ViewMode::Bode
    {
        app.snack(msg);
    }
}

fn start(app: &mut HusbbApp, shared: &Shared) {
    let (sweep, cmds) = Sweep::start(app.prefs.bode.clone(), shared.frame.as_ref(), Instant::now());
    for c in cmds {
        app.acq.send(c);
    }
    app.bode.sweep = Some(sweep);
    app.bode.views = Default::default();
}

/// Draws the view into the central area; returns the rectangle a screenshot crops to.
pub fn view(app: &mut HusbbApp, ui: &mut Ui, shared: &Shared, ready: bool) -> Rect {
    let full = ui.max_rect();
    let t = theme::p();
    ui.painter().rect_filled(full, CornerRadius::ZERO, t.bg);

    let bar = Rect::from_min_size(full.min, vec2(full.width(), 48.0));
    ui.painter().line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, t.line));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(14.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
    toolbar(app, &mut child, shared, ready);

    let body = Rect::from_min_max(pos2(full.left(), bar.bottom() + 1.0), full.max);
    let side = Rect::from_min_max(body.min, pos2(body.left() + 286.0, body.bottom()));
    ui.painter().rect_filled(side, theme::pane_corners(false, false, true, false), t.panel);
    ui.painter().line_segment([side.right_top(), side.right_bottom()], Stroke::new(1.0, t.line));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(side.shrink2(vec2(14.0, 10.0))).layout(Layout::top_down(Align::Min)));
    egui::ScrollArea::vertical().id_salt("bode_side").auto_shrink([false, false]).show(&mut child, |ui| settings(app, ui));

    let area = Rect::from_min_max(pos2(side.right() + 1.0, body.top()), body.max);
    let points = app.bode.points().to_vec();
    let summary = bode::summary(&points);
    let current = app.bode.sweep.as_ref().and_then(Sweep::current);
    let (gain, phase) = charts(&points, &summary, &app.prefs.bode, current);
    let mid = area.top() + area.height() * 0.52;
    let top = Rect::from_min_max(area.min, pos2(area.right(), mid));
    let bottom = Rect::from_min_max(pos2(area.left(), mid + 1.0), area.max);
    ui.painter().line_segment([pos2(area.left(), mid), pos2(area.right(), mid)], Stroke::new(1.0, t.line));
    let opts = plot::Opts { tool: Tool::Pointer, grid: true, legend: false, legend_part: 1.0, points: true, hover: !app.ephemeral, focused: false, left: app.bode.left };
    let o1 = plot::show(ui, top.shrink2(vec2(8.0, 6.0)), ui.scope_id().with("bode_gain"), &gain, &mut app.bode.views[0], &opts);
    let o2 = plot::show(ui, bottom.shrink2(vec2(8.0, 6.0)), ui.scope_id().with("bode_phase"), &phase, &mut app.bode.views[1], &opts);
    let left = o1.left.max(o2.left);
    if left != app.bode.left {
        app.bode.left = left;
        ui.ctx().request_repaint();
    }
    // one frequency axis for both graphs
    if o1.x_changed {
        let x = app.bode.views[0].x;
        app.bode.views[1].set_x(x);
    } else if o2.x_changed {
        let x = app.bode.views[1].x;
        app.bode.views[0].set_x(x);
    }
    for action in [o1.action, o2.action].into_iter().flatten() {
        match action {
            plot::Action::SaveCsv => save_csv(app),
            plot::Action::ToFigure => super::figure_view::run(app, super::figure_view::Act::FromBode, None),
            plot::Action::Export | plot::Action::CopyImage => save_image(app),
            plot::Action::LogX | plot::Action::LogY => {}
        }
    }
    full
}

fn toolbar(app: &mut HusbbApp, ui: &mut Ui, shared: &Shared, ready: bool) {
    let t = theme::p();
    ui.spacing_mut().item_spacing.x = 8.0;
    if app.bode.running() {
        if widgets::button(ui, Some(Icon::Stop), "Stop sweep").clicked()
            && let Some(s) = &mut app.bode.sweep
        {
            s.stop();
        }
    } else if widgets::primary(ui, Some(Icon::Play), "Start sweep", ready)
        .on_hover_text("Sets the generator to a sine and steps it through the frequencies; the scope's timebase and V/div follow")
        .clicked()
    {
        start(app, shared);
    }
    let running = app.bode.running();
    let status = match &app.bode.sweep {
        Some(s) => s.status.clone(),
        None if !ready => "Connect the scope (or start the demo) and turn the link on".to_string(),
        None => "Frequency response with the built-in generator".to_string(),
    };
    // the buttons keep their words where the state of the sweep still has its room
    let words = ["Clear", "Save image", "To figure", "Save CSV"];
    let icons = [Icon::Trash, Icon::Export, Icon::Figure, Icon::SaveAs];
    let gap = ui.spacing().item_spacing.x;
    let need: f32 = words.iter().zip(icons).map(|(w, i)| widgets::width_of_button(ui, Some(i), w) + gap).sum();
    let state = if running { PROGRESS_W + 170.0 } else { 200.0 };
    let [clear, image, figure, csv] = if need + state <= ui.available_width() { words } else { [""; 4] };
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let has = !app.bode.points().is_empty();
        if has {
            if widgets::button_ex(ui, Some(Icon::Trash), clear, !running, false).on_hover_text("Clear: remove this sweep from the graphs").clicked() {
                app.bode.sweep = None;
                app.bode.views = Default::default();
            }
            if widgets::button_ex(ui, Some(Icon::Export), image, true, false).on_hover_text("Save image: both graphs as one picture, PNG, SVG or PDF").clicked() {
                save_image(app);
            }
            if widgets::button_ex(ui, Some(Icon::Figure), figure, true, false)
                .on_hover_text("To figure: gain and phase in one figure for a report, with title, notes and cursors; PNG, SVG or PDF")
                .clicked()
            {
                super::figure_view::run(app, super::figure_view::Act::FromBode, None);
            }
            if widgets::button_ex(ui, Some(Icon::SaveAs), csv, true, false)
                .on_hover_text("Save CSV: frequency, gain (dB), phase (°) and both amplitudes (V rms)")
                .clicked()
            {
                save_csv(app);
            }
        }
        // the state of the sweep in what is left, cut short where it is longer
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            if let Some(s) = app.bode.sweep.as_ref().filter(|s| s.running()) {
                ui.add(egui::ProgressBar::new(s.progress() as f32).desired_width(PROGRESS_W).desired_height(8.0).fill(t.accent));
                ui.label(RichText::new(format!("{}/{}", s.points.len(), s.freqs.len())).font(theme::mono(12.0)).color(t.ink));
            }
            ui.add(egui::Label::new(RichText::new(status).size(12.5).color(t.muted)).truncate());
        });
    });
}

/// How long the bar is that shows how far a sweep has come.
const PROGRESS_W: f32 = 150.0;

/// Rough length of a sweep: a record or two per frequency, more at low frequencies.
fn estimate_secs(cfg: &Config) -> f64 {
    cfg.frequencies().iter().map(|&f| (cfg.averages as f64 + 1.0) * (RECORD_DIVS * bode::timebase_for(f) + 0.6).max(0.7)).sum()
}

fn settings(app: &mut HusbbApp, ui: &mut Ui) {
    let running = app.bode.running();
    let t = theme::p();
    let cfg = &mut app.prefs.bode;
    ui.add_enabled_ui(!running, |ui| {
        widgets::section(ui, "bode_sweep", "Sweep", None, true, |ui| {
            widgets::row(ui, "Start", |ui| {
                if let Some(v) = controls::num_entry(ui, "bode_start", Some(cfg.start), "Hz", 120.0, true) {
                    cfg.start = v.clamp(bode::MIN_FREQ, bode::MAX_FREQ);
                }
            });
            widgets::row(ui, "Stop", |ui| {
                if let Some(v) = controls::num_entry(ui, "bode_stop", Some(cfg.stop), "Hz", 120.0, true) {
                    cfg.stop = v.clamp(bode::MIN_FREQ, bode::MAX_FREQ);
                }
            });
            widgets::row(ui, "Points", |ui| {
                let items: Vec<(usize, String)> = [5usize, 10, 20, 50].iter().map(|&n| (n, format!("{n} per decade"))).collect();
                widgets::combo(ui, "bode_ppd", &mut cfg.per_decade, 120.0, &items);
            });
            widgets::row(ui, "Amplitude", |ui| {
                if let Some(v) = controls::num_entry(ui, "bode_amp", Some(cfg.amplitude), "V", 120.0, true) {
                    cfg.amplitude = v.clamp(0.01, 20.0);
                }
                ui.label(RichText::new("pp").size(12.0).color(t.muted));
            });
            let n = cfg.frequencies().len();
            widgets::caption(ui, format!("{n} frequencies, about {:.0} s with the scope", estimate_secs(cfg)));
        });
        widgets::section(ui, "bode_ch", "Channels", None, true, |ui| {
            widgets::row(ui, "Input", |ui| {
                widgets::segmented(ui, &mut cfg.input, &[(1usize, "CH1"), (2usize, "CH2")]);
            });
            widgets::value_row(ui, "Output", &format!("CH{}", cfg.output()), t.ink);
            widgets::row(ui, "Auto range", |ui| {
                widgets::toggle(ui, &mut cfg.autoscale).on_hover_text("Set V/div on both channels at every frequency so the sine fills the screen");
            });
            widgets::row(ui, "Average", |ui| {
                let items: Vec<(usize, String)> = [1usize, 2, 4, 8].iter().map(|&n| (n, if n == 1 { "1 record".into() } else { format!("{n} records") })).collect();
                widgets::combo(ui, "bode_avg", &mut cfg.averages, 120.0, &items);
            });
            widgets::about(
                ui,
                format!(
                    "Wire the generator output to the circuit's input and to CH{}, the circuit's output to CH{}. The generator plays a sine of the amplitude above; for a circuit with a DC bias use AC coupling.",
                    cfg.input,
                    cfg.output()
                ),
            );
        });
    });
    if app.bode.points().is_empty() {
        return;
    }
    widgets::section(ui, "bode_result", "Result", None, true, |ui| {
        let points = app.bode.points();
        let s = bode::summary(points);
        let text = |v: Option<String>| v.unwrap_or_else(|| "--".into());
        widgets::value_row(ui, "Peak", &text(s.peak.map(|(f, g)| format!("{} at {}", db(g), si(f, "Hz")))), t.ink);
        let band: Vec<String> = [s.low_3db, s.high_3db].iter().flatten().map(|f| si(*f, "Hz")).collect();
        widgets::value_row(ui, "-3 dB", &text((!band.is_empty()).then(|| band.join(", "))), t.ink);
        if let (Some(shape), Some(r)) = (s.shape, s.reference) {
            widgets::caption(ui, format!("-3 dB below the {}, {}", shape.reference_name(), db(r)));
        }
        widgets::value_row(ui, "Phase margin", &text(s.phase_margin.map(|(f, m)| format!("{m:.1}° at {}", si(f, "Hz")))), t.ink);
        widgets::value_row(ui, "Gain margin", &text(s.gain_margin.map(|(f, m)| format!("{m:.1}dB at {}", si(f, "Hz")))), t.ink);
        ui.add_space(6.0);
        let phase = bode::unwrapped_phase(points);
        egui::Grid::new("bode_table").num_columns(3).spacing([14.0, 2.0]).striped(true).show(ui, |ui| {
            for h in ["Frequency", "Gain", "Phase"] {
                ui.label(RichText::new(h).size(11.5).color(t.muted));
            }
            ui.end_row();
            for (p, ph) in points.iter().zip(phase) {
                let cell = |s: String| RichText::new(s).font(theme::mono(11.5));
                ui.label(cell(si(p.freq, "Hz")).color(t.ink));
                if p.valid() {
                    ui.label(cell(db(p.gain_db)).color(t.ch1));
                    ui.label(cell(format!("{:.1}°", unsigned_zero(ph, 0.05))).color(t.ch2));
                } else {
                    ui.label(cell("--".into()).color(t.faint));
                    ui.label(cell("--".into()).color(t.faint));
                }
                ui.end_row();
            }
        });
    });
}

fn rgb(c: Color32) -> Rgb {
    Rgb(c.r(), c.g(), c.b())
}

/// Gain and phase graphs, with the -3 dB and crossover frequencies marked.
fn charts(points: &[Point], s: &Summary, cfg: &Config, current: Option<f64>) -> (Chart, Chart) {
    let t = theme::p();
    let unwrapped = bode::unwrapped_phase(points);
    let (mut xs, mut gs, mut ps) = (Vec::new(), Vec::new(), Vec::new());
    for (p, ph) in points.iter().zip(&unwrapped) {
        if p.valid() {
            xs.push(p.freq);
            gs.push(p.gain_db);
            ps.push(*ph);
        }
    }
    let (input, output) = (cfg.input, cfg.output());
    let x = Axis::new("Frequency", "Hz").log(true);
    let mut gain = Chart {
        title: "Gain".into(),
        subtitle: format!("CH{output} / CH{input}"),
        x: x.clone(),
        y: Axis::new("Gain", "dB"),
        grid: true,
        empty: format!("Wire the generator to the circuit and CH{input}, the circuit's output to CH{output}, then start a sweep."),
        x_home: Some((cfg.start.min(cfg.stop), cfg.start.max(cfg.stop))),
        y_home: Some((-40.0, 10.0)),
        ..Default::default()
    };
    gain.series.push(Series::new("Gain", "dB", rgb(t.ch1), xs.clone(), gs).style(Style::Line));
    let mut phase = Chart {
        title: "Phase".into(),
        subtitle: format!("CH{output} \u{2212} CH{input}"),
        x,
        y: Axis::new("Phase", "°"),
        grid: true,
        x_home: gain.x_home,
        y_home: Some((-180.0, 180.0)),
        ..Default::default()
    };
    phase.series.push(Series::new("Phase", "°", rgb(t.ch2), xs, ps).style(Style::Line));

    let line = |x: f64, label: String, c: Color32| VLine { x, label, color: rgb(c), dashed: true };
    // the corners: the frequency on the gain's graph, the phase there on the other
    for f in [s.low_3db, s.high_3db].into_iter().flatten() {
        gain.vlines.push(line(f, format!("-3 dB at {}", si(f, "Hz")), t.muted));
        let there = bode::at(&phase.series[0].xs, &phase.series[0].ys, f).map_or(String::new(), |p| format!("{p:.1}°"));
        phase.vlines.push(line(f, there, t.muted));
    }
    // the margins as arrows: from -180° up to the phase where the gain is 0 dB, and from the gain
    // up to 0 dB where the phase is -180°
    if let Some((f, m)) = s.phase_margin {
        gain.vlines.push(line(f, String::new(), t.warn));
        phase.vlines.push(line(f, String::new(), t.warn));
        phase.spans.push(Span { x: f, from: -180.0, to: m - 180.0, label: format!("PM {m:.0}°"), color: rgb(t.warn) });
    }
    if let Some((f, m)) = s.gain_margin {
        gain.vlines.push(line(f, String::new(), t.warn));
        phase.vlines.push(line(f, String::new(), t.warn));
        gain.spans.push(Span { x: f, from: -m, to: 0.0, label: format!("GM {m:.1}dB"), color: rgb(t.warn) });
    }
    if let Some(f) = current {
        gain.vlines.push(VLine { x: f, label: String::new(), color: rgb(t.info), dashed: false });
    }
    (gain, phase)
}

/// A gain in dB with its sign, without a "-0.00" for a gain that rounds to zero.
fn db(v: f64) -> String {
    format!("{:+.2}dB", unsigned_zero(v, 0.005))
}

/// `v`, or a positive zero when it rounds to zero at the shown precision.
fn unsigned_zero(v: f64, half_step: f64) -> f64 {
    if v.abs() < half_step { 0.0 } else { v }
}

/// The summary, for under an exported graph.
fn footer(s: &Summary) -> Vec<String> {
    let mut out = Vec::new();
    if let Some((f, g)) = s.peak {
        out.push(format!("Peak {} at {}", db(g), si(f, "Hz")));
    }
    let band: Vec<String> = [s.low_3db, s.high_3db].iter().flatten().map(|f| si(*f, "Hz")).collect();
    if !band.is_empty() {
        out.push(format!("-3 dB at {}", band.join(" and ")));
    }
    if let Some((f, m)) = s.phase_margin {
        out.push(format!("Phase margin {m:.1}° at {}", si(f, "Hz")));
    }
    if let Some((f, m)) = s.gain_margin {
        out.push(format!("Gain margin {m:.1}dB at {}", si(f, "Hz")));
    }
    out
}

fn pick_path(app: &HusbbApp, name: &str, filter: &str, ext: &str) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_file_name(name).add_filter(filter, &[ext]);
    if let Some(dir) = &app.prefs.export_dir {
        dialog = dialog.set_directory(dir);
    }
    dialog.save_file()
}

fn save_csv(app: &mut HusbbApp) {
    let points = app.bode.points().to_vec();
    if points.is_empty() {
        return;
    }
    let Some(path) = pick_path(app, &format!("{}_bode.csv", super::file_stem()), "CSV", "csv") else { return };
    let msg = match bode::write_csv(&path, &points, &app.prefs.csv, &csv_comments(&points)) {
        Ok(()) => format!("Saved {}", path.display()),
        Err(e) => format!("Error: {e}"),
    };
    app.snack(msg);
}

fn save_image(app: &mut HusbbApp) {
    if app.bode.points().is_empty() {
        return;
    }
    let mut dialog = rfd::FileDialog::new().set_file_name(format!("{}_bode.png", super::file_stem()));
    for (name, ext) in [("PNG image", "png"), ("SVG drawing", "svg"), ("PDF", "pdf")] {
        dialog = dialog.add_filter(name, &[ext]);
    }
    if let Some(dir) = &app.prefs.export_dir {
        dialog = dialog.set_directory(dir);
    }
    let Some(path) = dialog.save_file() else { return };
    let msg = match write_image(app, &path) {
        Ok(()) => format!("Saved {}", path.display()),
        Err(e) => format!("Error: {e}"),
    };
    app.snack(msg);
}

/// Automation: writes the last sweep as an image or CSV.
pub fn export_to(app: &HusbbApp, path: &std::path::Path, image: bool) -> Result<(), String> {
    let points = app.bode.points();
    if points.is_empty() {
        return Err("no sweep".into());
    }
    if image { write_image(app, path) } else { bode::write_csv(path, points, &app.prefs.csv, &csv_comments(points)).map_err(|e| e.to_string()) }
}

/// The `#` lines above a sweep's columns.
fn csv_comments(points: &[bode::Point]) -> Vec<String> {
    let mut out =
        vec![format!("{} {} - {} - Bode plot - {}", super::APP_NAME, env!("CARGO_PKG_VERSION"), super::MODEL, chrono::Local::now().format("%Y-%m-%d %H:%M:%S"))];
    if let (Some(a), Some(b)) = (points.first(), points.last()) {
        out.push(format!("{} points from {} to {}", points.len(), si(a.freq, "Hz"), si(b.freq, "Hz")));
    }
    out
}

/// The chart with the ranges shown on screen, or its whole data before it was ever drawn.
fn ranged(view: &PlotView, c: &Chart) -> Chart {
    let (x, y) = view.shown;
    if x.0 > 0.0 && x.1 > x.0 && y.1 > y.0 {
        return view.apply(c);
    }
    let mut c = c.clone();
    if let Some(xr) = c.auto_x() {
        c.x.set(xr);
        if let Some(yr) = c.auto_y(xr) {
            c.y.set(yr);
        }
    }
    c
}

/// The sweep as a figure for a report: the gain on the left axis and the phase on the right,
/// over decades of frequency, a cursor on each -3 dB point and the sweep's figures in the table.
pub fn figure(app: &HusbbApp) -> Option<Figure> {
    let points = app.bode.points();
    let phase = bode::unwrapped_phase(points);
    let mut rows: Vec<(f64, f64, f64)> = points.iter().zip(&phase).filter(|(p, _)| p.valid()).map(|(p, ph)| (p.freq, p.gain_db, *ph)).collect();
    if rows.len() < 2 {
        return None;
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let x: Vec<f64> = rows.iter().map(|r| r.0).collect();
    let s = bode::summary(points);
    let cfg = &app.prefs.bode;
    let mut fig = Figure::default();
    app.prefs.figure.apply(&mut fig);
    fig.style = FigStyle::Plot;
    fig.title = "Frequency response".into();
    let hz = |f: f64| typeset(&si(f, "Hz"));
    fig.subtitle = format!("CH{} / CH{}  \u{b7}  {} to {}  \u{b7}  {} points", cfg.output(), cfg.input, hz(x[0]), hz(x[x.len() - 1]), x.len());
    (fig.x_label, fig.x_unit, fig.x_per_div, fig.x_log) = ("Frequency".into(), "Hz".into(), 0.0, true);
    (fig.y_label, fig.y_unit) = ("Gain".into(), "dB".into());
    (fig.right_label, fig.right_unit) = ("Phase".into(), "\u{b0}".into());
    let trace = |name: &str, unit: &str, k: u8, y: Vec<f64>, right: bool| Trace {
        name: name.into(),
        unit: unit.into(),
        role: Role::Other(k),
        right,
        data: Arc::new(Samples { x: x.clone(), y }),
        ..Trace::default()
    };
    fig.traces.push(trace("Gain", "dB", 0, rows.iter().map(|r| r.1).collect(), false));
    fig.traces.push(trace("Phase", "\u{b0}", 1, rows.iter().map(|r| r.2).collect(), true));
    // the corner frequencies: a cursor reads the gain and the phase there
    fig.cursors = [s.low_3db, s.high_3db].into_iter().flatten().map(Cursor::on).collect();
    let row = |name: &str, value: String| Row { name: name.into(), value, ..Row::default() };
    if let Some((f, g)) = s.peak {
        fig.table.push(row("Peak gain", format!("{} at {}", db(g), si(f, "Hz"))));
    }
    for (side, f) in [(" (low)", s.low_3db), (" (high)", s.high_3db)] {
        if let Some(f) = f {
            let shown = if s.low_3db.is_some() && s.high_3db.is_some() { side } else { "" };
            fig.table.push(Row { item: format!("-3 dB{side}"), ..row(&format!("\u{2212}3 dB{shown}"), si(f, "Hz")) });
        }
    }
    if let Some((f, m)) = s.phase_margin {
        fig.table.push(row("Phase margin", format!("{m:.1}\u{b0} at {}", si(f, "Hz"))));
    }
    if let Some((f, m)) = s.gain_margin {
        fig.table.push(row("Gain margin", format!("{m:.1} dB at {}", si(f, "Hz"))));
    }
    // inside the plot, in a corner the curves leave free
    if fig.table_place != Place::Off {
        fig.table_place = if s.shape == Some(bode::Shape::HighPass) { Place::BottomRight } else { Place::BottomLeft };
    }
    fig.source = format!("{MODEL}  \u{b7}  {}", chrono::Local::now().format("%Y-%m-%d %H:%M"));
    fig.fit();
    Some(fig.made_from(Origin::Bode))
}

/// Both graphs as on screen, one above the other on white paper, with the summary under them.
fn write_image(app: &HusbbApp, path: &std::path::Path) -> Result<(), String> {
    let s = bode::summary(app.bode.points());
    let (gain, phase) = charts(app.bode.points(), &s, &app.prefs.bode, None);
    let (gain, mut phase) = (ranged(&app.bode.views[0], &gain), ranged(&app.bode.views[1], &phase));
    phase.table = Some(chart::Table { header: footer(&s).join("   ·   "), ..Default::default() });
    let size = (1920, 1500);
    let page = super::graph::page(app, vec![gain, phase], 1, size, true);
    super::graph::write_page(app, &page, path, size, &format!("{APP_NAME} - Hantek {MODEL} - frequency response"))
}
