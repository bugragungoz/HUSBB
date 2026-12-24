//! The command palette (Ctrl+K): every action of the toolbar, the menus and the side panel,
//! found by typing a few letters of its name.

use eframe::egui::{self, Align2, FontId, Key, RichText, Sense, vec2};

use husbb::acquire::Command;
use husbb::standards::Standard;

use super::analysis::{Derived, Gate, Level, MeasItem, MeasKind, Source};
use super::screen::CursorMode;
use super::{DockTab, HusbbApp, ViewMode, theme};

/// The open palette: what has been typed and the highlighted row.
#[derive(Default)]
pub struct Palette {
    query: String,
    selected: usize,
}

impl Palette {
    /// Opened with something already typed (automation).
    pub fn with_query(query: &str) -> Self {
        Self { query: query.to_string(), selected: 0 }
    }
}

/// What a row does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    Undo,
    RunStop,
    Single,
    Autoset,
    ForceTrigger,
    Hold,
    Channel(usize, bool),
    View(ViewMode),
    /// The harmonics as bars, in the FFT view or under the traces.
    Harmonics,
    /// What each harmonic carries of the power.
    PowerOfHarmonics,
    /// These limits at the bars of the harmonics.
    Limits(Standard),
    Dock(DockTab),
    ToggleDock,
    ToggleBottom,
    FullScreen,
    Measure(MeasKind, Source),
    Cursors(CursorMode),
    WholeRecord,
    ClearMarkers,
    Gate(Gate),
    ResetStats,
    CopyTable,
    CopyScreen,
    Export,
    SaveSetup,
    OpenSetup,
    SaveSession,
    OpenSession,
    /// A file of the recent list, by its place in it.
    OpenRecent(usize),
    Settings,
    Updates,
    /// Settings at a section.
    SettingsAt(super::settings::Section),
    /// Open a session, setup, figure or data file.
    OpenAny,
    ToFigure,
    /// Something of the figure in the Figure view.
    Figure(super::figure_view::Act),
    FigureUndo,
    Github,
    Help,
    Manual(bool),
    Tips,
    Theme(theme::ThemeId),
    Demo(bool),
    Link(bool),
    Remote(bool),
    Zoom(f32),
}

pub struct Entry {
    pub label: String,
    /// The key that does the same, shown on the right; for a theme its name in files.
    pub keys: &'static str,
    pub act: Act,
    pub enabled: bool,
}

impl Entry {
    fn new(label: impl Into<String>, keys: &'static str, act: Act, enabled: bool) -> Self {
        Self { label: label.into(), keys, act, enabled }
    }
}

/// Every action that makes sense now.
pub fn entries(app: &HusbbApp, d: Option<&Derived>, ready: bool, zoom: f32) -> Vec<Entry> {
    let live = app.hold.is_none() && app.session.is_none();
    let edit = ready && live;
    let running = d.is_none_or(|d| d.frame.acq.header.running);
    let mut v = Vec::new();
    let figure = app.figure.fig.as_ref().filter(|_| app.prefs.view == ViewMode::Figure);
    if figure.is_some() {
        v.push(Entry::new("Undo the last change of the figure", "Ctrl+Z", Act::FigureUndo, app.figure.can_undo()));
    } else if let Some(step) = app.undo.last() {
        v.push(Entry::new(format!("Undo {}", step.what), "Ctrl+Z", Act::Undo, true));
    }
    v.extend([
        Entry::new(if running { "Stop" } else { "Run" }, "Space", Act::RunStop, ready),
        Entry::new("Single acquisition", "S", Act::Single, ready),
        Entry::new("Auto setup", "", Act::Autoset, edit),
        Entry::new("Force trigger", "", Act::ForceTrigger, edit),
        Entry::new(if app.hold.is_some() { "Resume (back to live)" } else { "Hold the screen" }, "H", Act::Hold, app.session.is_none()),
    ]);
    if let Some(d) = d {
        for ch in 1..=2 {
            let on = d.frame.acq.header.enabled[ch - 1];
            v.push(Entry::new(format!("Channel {ch} {}", if on { "off" } else { "on" }), "", Act::Channel(ch, !on), edit));
        }
    }
    for (view, name) in [
        (ViewMode::Time, "Time"),
        (ViewMode::Split, "Time + FFT"),
        (ViewMode::Fft, "FFT (spectrum)"),
        (ViewMode::Xy, "XY"),
        (ViewMode::Graphs, "Graphs"),
        (ViewMode::Bode, "Bode (frequency response)"),
        (ViewMode::Editor, "Wave editor"),
        (ViewMode::Figure, "Figure (for reports)"),
    ] {
        let bars = app.prefs.fft.harmonics.on;
        v.push(Entry::new(format!("View: {name}"), "F", Act::View(view), app.prefs.view != view || view == ViewMode::Fft && bars));
        if view == ViewMode::Fft {
            let there = bars && matches!(app.prefs.view, ViewMode::Split | ViewMode::Fft);
            v.push(Entry::new("Figure: Phasor diagram (RMS, angle, impedance)", "", Act::Figure(super::figure_view::Act::FromPhasors), d.is_some()));
            v.push(Entry::new("View: Harmonics as bars (THD, power analyser)", "", Act::Harmonics, !there));
            v.push(Entry::new(
                "View: Power of the harmonics (voltage \u{d7} current)",
                "",
                Act::PowerOfHarmonics,
                !there || app.prefs.fft.harmonics.level != Level::Watts,
            ));
            for s in Standard::ALL {
                let name = if s == Standard::Off { "Harmonics: without limits".to_string() } else { format!("Harmonics: limits of {}", s.label()) };
                v.push(Entry::new(name, "", Act::Limits(s), app.prefs.fft.harmonics.limits != s));
            }
        }
    }
    for (tab, name) in [
        (DockTab::Scope, "Scope (channels, timebase, trigger)"),
        (DockTab::Analysis, "Analysis (math, FFT, decoding)"),
        (DockTab::Measure, "Measure (cursors, markers, mask test, limits, measurements)"),
        (DockTab::Generator, "Generator"),
        (DockTab::Record, "Record (history, sessions, recording, log)"),
    ] {
        v.push(Entry::new(format!("Panel: {name}"), "", Act::Dock(tab), true));
    }
    if let Some(fig) = figure {
        v.extend(
            super::figure_view::commands(fig, &app.prefs.figure, d.is_some())
                .into_iter()
                .map(|(label, keys, act, enabled)| Entry::new(label, keys, Act::Figure(act), enabled)),
        );
    }
    v.push(Entry::new(if app.prefs.dock_visible { "Hide the side panel" } else { "Show the side panel" }, "", Act::ToggleDock, true));
    v.push(Entry::new(if app.prefs.bottom_visible { "Hide the measurement table" } else { "Show the measurement table" }, "", Act::ToggleBottom, true));
    v.push(Entry::new("Full screen", "F11", Act::FullScreen, true));
    // measurements of the traces there are
    let sources: Vec<Source> = match d {
        Some(d) => d.traces.iter().map(|t| t.source).collect(),
        None => vec![Source::Ch1, Source::Ch2],
    };
    // in the order of the Measure tab: timing first, then levels, then the pair
    for kind in MeasKind::TIME.into_iter().chain(MeasKind::VOLTAGE).chain(MeasKind::PAIR).chain(MeasKind::POWER) {
        if kind.is_pair() {
            let there = app.prefs.items.contains(&MeasItem::new(kind, Source::Ch1));
            v.push(Entry::new(
                if kind.is_power() { format!("Measure {}", kind.name().to_lowercase()) } else { format!("Measure {} CH1→CH2", kind.name()) },
                if there { "in table" } else { "" },
                Act::Measure(kind, Source::Ch1),
                true,
            ));
            continue;
        }
        for &src in &sources {
            let there = app.prefs.items.contains(&MeasItem::new(kind, src));
            v.push(Entry::new(format!("Measure {} of {}", kind.name(), src.label()), if there { "in table" } else { "" }, Act::Measure(kind, src), true));
        }
    }
    let mode = app.time.cursors.mode;
    v.push(Entry::new("Cursors: time (A and B on the samples)", "", Act::Cursors(CursorMode::Track), mode != CursorMode::Track));
    v.push(Entry::new("Cursors: level", "", Act::Cursors(CursorMode::Voltage), mode != CursorMode::Voltage));
    v.push(Entry::new("Cursors off", "", Act::Cursors(CursorMode::Off), mode != CursorMode::Off));
    v.push(Entry::new("Whole record (undo the zoom)", "Esc", Act::WholeRecord, app.time.zoom.window.is_some()));
    v.push(Entry::new("Clear the markers", "", Act::ClearMarkers, !app.time.markers.is_empty()));
    for (gate, name) in
        [(Gate::Record, "Measure the whole record"), (Gate::Screen, "Measure what the screen shows (zoom)"), (Gate::Cursors, "Measure between the time cursors")]
    {
        v.push(Entry::new(name, "", Act::Gate(gate), app.prefs.gate != gate));
    }
    v.push(Entry::new("Reset statistics", "", Act::ResetStats, true));
    v.push(Entry::new("Copy the measurement table", "", Act::CopyTable, !app.prefs.items.is_empty()));
    v.push(Entry::new("Copy the screen", "", Act::CopyScreen, d.is_some()));
    v.push(Entry::new("Export to the export folder", "E", Act::Export, d.is_some()));
    v.push(Entry::new("Send to figure (for a report)", "", Act::ToFigure, d.is_some()));
    if app.figure.fig.is_some() && figure.is_none() {
        use super::figure_view::{Act as Figure, Fresh};
        v.push(Entry::new("Update the figure that is open: new data, its words and looks stay", "", Act::Figure(Figure::Update(Fresh::Screen)), d.is_some()));
    }
    v.push(Entry::new("Open a file (session, setup, figure, CSV)...", "Ctrl+O", Act::OpenAny, app.session_job.is_none()));
    v.push(Entry::new("Save setup...", "", Act::SaveSetup, true));
    v.push(Entry::new("Open setup...", "", Act::OpenSetup, true));
    v.push(Entry::new("Save session...", "", Act::SaveSession, app.session_job.is_none() && !app.pipe.history.is_empty()));
    v.push(Entry::new("Open session...", "", Act::OpenSession, app.session_job.is_none()));
    for (i, path) in app.prefs.recent.iter().enumerate() {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        v.push(Entry::new(format!("Open recent: {name}"), "", Act::OpenRecent(i), app.session_job.is_none()));
    }
    v.push(Entry::new("Settings", "Ctrl+,", Act::Settings, true));
    v.push(Entry::new("Look for a new version (update)", "", Act::Updates, true));
    for section in super::settings::Section::ALL {
        v.push(Entry::new(format!("Settings: {}", section.label()), "", Act::SettingsAt(section), true));
    }
    v.push(Entry::new("GitHub: github.com/bugragungoz", "", Act::Github, true));
    v.push(Entry::new("Keys and mouse", "F1", Act::Help, true));
    v.push(Entry::new("User manual (online)", "", Act::Manual(false), true));
    v.push(Entry::new("Kullanım kılavuzu (Türkçe, online)", "", Act::Manual(true), true));
    v.push(Entry::new("Getting started tips", "", Act::Tips, app.prefs.tips_seen));
    for id in theme::ThemeId::ALL {
        v.push(Entry::new(format!("Theme: {}", id.label()), id.key(), Act::Theme(id), app.prefs.theme != id));
    }
    let demo = app.acq.is_demo();
    v.push(Entry::new(if demo { "Demo mode off (use the DSO2D15)" } else { "Demo mode (a simulated scope)" }, "", Act::Demo(!demo), true));
    let link = app.acq.link();
    v.push(Entry::new(if link { "Live link off (unlock the scope's keys)" } else { "Live link on" }, "", Act::Link(!link), true));
    v.push(Entry::new(if app.prefs.remote { "Remote control off" } else { "Remote control on (scripts over TCP)" }, "", Act::Remote(!app.prefs.remote), true));
    v.push(Entry::new("Interface larger", "Ctrl +", Act::Zoom((zoom + 0.1).min(2.0)), zoom < 2.0));
    v.push(Entry::new("Interface smaller", "Ctrl -", Act::Zoom((zoom - 0.1).max(0.7)), zoom > 0.7));
    v.push(Entry::new("Interface at 100 %", "Ctrl 0", Act::Zoom(1.0), (zoom - 1.0).abs() > 0.01));
    v
}

/// Rows whose label holds every word typed, in any order; rows starting with the first word
/// come first.
pub fn filter<'a>(all: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut hits: Vec<(bool, usize, &Entry)> = all
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let label = e.label.to_lowercase();
            words
                .iter()
                .all(|w| label.contains(w.as_str()) || matches!(e.act, Act::Theme(_)) && e.keys.contains(w.as_str()))
                .then(|| (!words.first().is_some_and(|w| label.starts_with(w.as_str())), i, e))
        })
        .collect();
    hits.sort_by_key(|(later, i, _)| (*later, *i));
    hits.into_iter().map(|(_, _, e)| e).collect()
}

/// Shows the palette; returns the action chosen with Enter or a click.
pub fn show(ctx: &egui::Context, p: &mut Palette, all: &[Entry], open: &mut bool) -> Option<Act> {
    let t = theme::p();
    let id = egui::Id::unique("husbb_palette");
    let hits = filter(all, &p.query);
    let (up, down, enter) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Enter)));
    if down {
        p.selected = (p.selected + 1).min(hits.len().saturating_sub(1));
    }
    if up {
        p.selected = p.selected.saturating_sub(1);
    }
    p.selected = p.selected.min(hits.len().saturating_sub(1));
    let mut chosen = None;
    let area = egui::Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, 72.0));
    let resp = egui::Modal::new(id).area(area).frame(theme::dialog(12)).show(ctx, |ui| {
        ui.set_width(560.0);
        let field = egui::TextEdit::singleline(&mut p.query)
            .hint_text("Type a command: stop, fft, measure freq ch2, theme, export...")
            .font(FontId::proportional(15.0))
            .desired_width(f32::INFINITY);
        let r = ui.add(field);
        r.request_focus();
        if r.changed() {
            p.selected = 0;
        }
        ui.add_space(6.0);
        if hits.is_empty() {
            ui.label(RichText::new("No command matches.").size(12.5).color(t.muted));
            return;
        }
        let row_h = 26.0;
        let max_h = (ctx.content_rect().height() - 240.0).clamp(140.0, 420.0);
        egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
            for (k, e) in hits.iter().enumerate() {
                let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                let on = k == p.selected;
                if on {
                    ui.painter().rect_filled(rect, theme::round(6), t.selected);
                    if up || down {
                        ui.scroll_to_rect(rect, None);
                    }
                } else if row.hovered() {
                    ui.painter().rect_filled(rect, theme::round(6), t.hover);
                }
                let color = if e.enabled { t.ink } else { t.faint };
                ui.painter().text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, &e.label, FontId::proportional(13.0), color);
                if !e.keys.is_empty() {
                    ui.painter().text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, e.keys, theme::mono(11.5), t.muted);
                }
                if row.clicked() && e.enabled {
                    chosen = Some(e.act);
                }
            }
        });
        ui.add_space(4.0);
        ui.label(RichText::new("↑ ↓ choose   Enter run   Esc close").size(11.5).color(t.faint));
    });
    if enter && let Some(e) = hits.get(p.selected).filter(|e| e.enabled) {
        chosen = Some(e.act);
    }
    if chosen.is_some() || resp.should_close() {
        *open = false;
        *p = Palette::default();
    }
    chosen
}

/// Carries out a palette action.
pub fn run(app: &mut HusbbApp, ctx: &egui::Context, d: Option<&Derived>, act: Act) {
    match act {
        Act::RunStop => {
            let running = d.is_none_or(|d| d.frame.acq.header.running);
            app.acq.send(if running { Command::Stop } else { Command::Run });
        }
        Act::Single => app.acq.send(Command::Single),
        Act::Autoset => super::undo::autoset(app),
        Act::Undo => super::undo::undo(app),
        Act::ForceTrigger => app.acq.send(Command::ForceTrigger),
        Act::Hold => app.toggle_hold(),
        Act::Channel(ch, on) => app.acq.send(Command::ChannelDisplay(ch, on)),
        Act::View(v) => {
            app.prefs.view = v;
            // its row says "spectrum"
            app.prefs.fft.harmonics.on &= v != ViewMode::Fft;
        }
        Act::PowerOfHarmonics => {
            app.prefs.fft.harmonics.level = Level::Watts;
            run(app, ctx, d, Act::Harmonics);
        }
        Act::Limits(s) => {
            app.prefs.fft.harmonics.limits = s;
            if s != Standard::Off {
                run(app, ctx, d, Act::Harmonics);
            }
        }
        Act::Harmonics => {
            app.prefs.fft.harmonics.on = true;
            if app.prefs.view != ViewMode::Split {
                app.prefs.view = ViewMode::Fft;
            }
        }
        Act::Dock(tab) => {
            app.prefs.dock = tab;
            app.prefs.dock_visible = true;
        }
        Act::ToggleDock => app.prefs.dock_visible = !app.prefs.dock_visible,
        Act::ToggleBottom => app.prefs.bottom_visible = !app.prefs.bottom_visible,
        Act::FullScreen => {
            super::window::full_screen(app, ctx, !app.fullscreen);
        }
        Act::Measure(kind, src) => {
            let it = MeasItem::new(kind, src);
            if !app.prefs.items.contains(&it) {
                app.prefs.items.push(it);
            }
            app.selected = Some(it);
            app.prefs.bottom_visible = true;
            app.snack(format!("Measuring {} of {}", kind.name(), it.source_label()));
        }
        Act::Cursors(mode) => {
            app.time.cursors.mode = mode;
            app.prefs.dock = DockTab::Measure;
        }
        Act::WholeRecord => app.time.zoom.window = None,
        Act::ClearMarkers => super::undo::clear_markers(app),
        Act::Gate(gate) => app.set_gate(gate),
        Act::ResetStats => {
            app.pipe.reset_stats();
            super::session_file::reanalyse(app);
        }
        Act::CopyTable => super::bottom::copy_table(app, d, false),
        Act::CopyScreen => app.copy_screen(ctx, false),
        Act::Export => app.export_now(ctx, d),
        Act::SaveSetup => app.save_setup_dialog(),
        Act::OpenSetup => app.open_setup_dialog(),
        Act::SaveSession => super::session_file::save_dialog(app),
        Act::OpenSession => super::session_file::open_dialog(app),
        Act::OpenRecent(i) => {
            if let Some(path) = app.prefs.recent.get(i).cloned() {
                if path.exists() {
                    super::session_file::open_any(app, path);
                } else {
                    app.prefs.recent.retain(|p| p != &path);
                    app.snack(format!("Error: {} is no longer there", path.display()));
                }
            }
        }
        Act::Updates => {
            app.open_settings(super::settings::Section::About);
            app.updates.ask(ctx, false);
        }
        Act::Settings => app.settings_open = true,
        Act::SettingsAt(section) => app.open_settings(section),
        Act::OpenAny => super::app_menu::open_dialog(app),
        Act::ToFigure => {
            if let Some(d) = d {
                super::figure_view::run(app, super::figure_view::Act::FromScreen, Some(d));
            }
        }
        Act::Figure(act) => super::figure_view::run(app, act, d),
        Act::FigureUndo => app.figure.undo(),
        Act::Github => ctx.open_url(egui::OpenUrl::new_tab(husbb::figure::URL)),
        Act::Help => app.help_open = true,
        Act::Manual(tr) => ctx.open_url(egui::OpenUrl::new_tab(if tr { super::MANUAL_TR_URL } else { super::MANUAL_URL })),
        Act::Tips => {
            app.prefs.tips_seen = false;
            if !matches!(app.prefs.view, ViewMode::Time | ViewMode::Split) {
                app.prefs.view = ViewMode::Time;
            }
        }
        Act::Theme(id) => {
            app.prefs.theme = id;
            theme::apply(ctx, id);
        }
        Act::Demo(on) => app.set_demo(ctx, on),
        Act::Link(on) => {
            app.acq.set_link(on);
            app.snack(if on { "Live link on" } else { "Live link off - the DSO2D15 keys unlock in about 5 s" });
        }
        Act::Remote(on) => app.prefs.remote = on,
        Act::Zoom(z) => ctx.set_zoom_factor(z),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(label: &str) -> Entry {
        Entry::new(label, "", Act::Help, true)
    }

    #[test]
    fn filter_matches_every_word_and_puts_prefixes_first() {
        let all = [e("Measure Frequency of CH1"), e("Measure Frequency of CH2"), e("View: FFT (spectrum)"), e("Frequency of nothing")];
        let labels = |q: &str| filter(&all, q).iter().map(|e| e.label.clone()).collect::<Vec<_>>();
        assert_eq!(labels("freq ch2"), ["Measure Frequency of CH2"]);
        assert_eq!(labels("FFT"), ["View: FFT (spectrum)"]);
        // "frequency" starts one label: that one first, the rest in their order
        assert_eq!(labels("frequency"), ["Frequency of nothing", "Measure Frequency of CH1", "Measure Frequency of CH2"]);
        assert_eq!(labels("").len(), 4);
        assert!(labels("xyz").is_empty());
    }
}
