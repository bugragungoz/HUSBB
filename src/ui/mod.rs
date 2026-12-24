//! HUSBB window: toolbar, scope screen (time, spectrum, XY), the graph workspace, right dock
//! (Scope / Analysis / Measure / Generator / Record), measurement table and trend, status bar.

mod analysis;
mod app_menu;
mod bode;
mod bottom;
mod brand;
mod connect;
mod controls;
mod dock;
mod figure_view;
mod generator;
mod graph;
mod harmonics_view;
mod icons;
mod limit_test;
mod mask_test;
mod meas_marks;
mod overview;
mod palette;
mod plot;
mod remote_ctl;
mod screen;
mod session_file;
mod settings;
mod setup_file;
mod spectrum_view;
mod symbols;
pub mod theme;
mod themes;
mod timeline;
mod undo;
mod updates;
mod widgets;
mod window;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Key, Layout, Margin, Rect, RichText, Stroke, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};

use husbb::acquire::{Acquirer, Command, Shared, Status};
use husbb::card::Card;
use husbb::formats::{Table, write_pdf};
use husbb::measure::si;
use husbb::record::{MeasureLog, WaveRecorder, write_wav};
use husbb::spectrum::db;

use analysis::{AcqMode, DecodeCfg, Derived, FftCfg, MathCfg, MeasItem, Persist, Pipeline, ProcCfg, Source, format_value};
use icons::Icon;
use screen::{CursorMode, Interp, RefTrace, ScreenAction, Tags, TimeInput, TimeView};
use spectrum_view::SpecView;

pub use window::DEFAULT_OWN as OWN_FRAME;
pub const APP_NAME: &str = "HUSBB";
/// The user manual online, in English and in Turkish.
const MANUAL_URL: &str = "https://github.com/bugragungoz/HUSBB/blob/main/docs/MANUAL.md";
const MANUAL_TR_URL: &str = "https://github.com/bugragungoz/HUSBB/blob/main/docs/MANUAL.tr.md";
const THEMES_URL: &str = "https://github.com/bugragungoz/HUSBB/blob/main/docs/THEMES.md";
pub const MODEL: &str = "DSO2D15";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewMode {
    Time,
    Split,
    Fft,
    Xy,
    /// The graph workspace: several graphs, graph tools, export.
    Graphs,
    /// The arbitrary waveform editor.
    Editor,
    /// Frequency response with the built-in generator.
    Bode,
    /// A figure for a report: the record with notes, cursors and dots, exported as PNG, SVG, PDF.
    Figure,
}

/// The pages of the help window.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HelpPage {
    Scope,
    Graphs,
    Figure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DockTab {
    Scope,
    Analysis,
    Measure,
    Generator,
    Record,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BottomTab {
    Measurements,
    Trend,
    Decode,
}

/// How often the acquisition reads the scope's own settings between records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Pace {
    /// One setting with every record: changes made on the scope show up within seconds.
    #[default]
    Balanced,
    /// One setting every few records: more records a second.
    Fast,
}

impl Pace {
    /// Records between two background setting queries.
    pub fn refresh_every(self) -> u32 {
        match self {
            Pace::Balanced => 1,
            Pace::Fast => 4,
        }
    }
}

/// Remembered between runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub export_dir: Option<PathBuf>,
    pub export_png: bool,
    pub export_csv: bool,
    pub export_wav: bool,
    pub overlay: bool,
    /// The whole record (or spectrum) in a strip over a zoomed screen.
    pub strip: bool,
    /// Shown in HUSBB: CH1, CH2, MATH.
    pub show: [bool; 3],
    pub view: ViewMode,
    pub mode: AcqMode,
    pub avg_n: usize,
    pub persist: Persist,
    pub interp: Interp,
    pub dots: bool,
    pub histogram: bool,
    pub math: MathCfg,
    /// The math channel's formula (over ch1, ch2 and t) and its unit.
    pub math_formula: String,
    pub math_unit: String,
    /// The toolbar is the title bar, in the theme's colours.
    pub own_frame: bool,
    /// The window fills the screen when HUSBB starts.
    pub start_maximized: bool,
    /// Remote control over TCP (127.0.0.1 only), off unless switched on.
    pub remote: bool,
    pub remote_port: u16,
    pub fft: FftCfg,
    pub decode: DecodeCfg,
    pub items: Vec<MeasItem>,
    pub history_cap: usize,
    pub dock: DockTab,
    pub bottom: BottomTab,
    pub axis: Source,
    pub graph: graph::GraphPrefs,
    /// What new figures start with.
    pub figure: figure_view::FigurePrefs,
    pub bode: husbb::bode::Config,
    pub mask: mask_test::MaskCfg,
    pub limits: limit_test::LimitCfg,
    /// The right dock and the bottom table; the graph view has its own bottom switch.
    pub dock_visible: bool,
    pub bottom_visible: bool,
    pub graph_bottom: bool,
    pub theme: theme::ThemeId,
    /// The first-run tips on the scope screen were closed.
    pub tips_seen: bool,
    /// Sessions and setups opened or saved lately, newest first.
    pub recent: Vec<PathBuf>,
    /// Names for CH1, CH2 and MATH ("Vin", "Vout"), empty for none.
    pub names: [String; 3],
    /// What CH1 and CH2 measure: a voltage, or a current through a shunt.
    pub sensors: [analysis::Sensor; 2],
    /// The part of the record the measurements are taken over.
    pub gate: analysis::Gate,
    /// Statistics of timing measurements count every cycle of a record.
    pub per_cycle: bool,
    /// Asks GitHub at the start whether there is a newer version.
    pub look_for_updates: bool,
    /// How CSV and TXT exports write numbers.
    pub csv: husbb::formats::CsvFormat,
    /// The start of exported files' names; empty for HUSBB_DSO2D15.
    pub file_prefix: String,
    /// How often the scope's own settings are read back between records.
    pub pace: Pace,
    /// Records a waveform recording saves before it stops; 0 until stopped.
    pub rec_limit: u64,
    /// Minutes a recording into one file runs before it stops; 0 until stopped.
    pub rec_minutes: u32,
    /// A recording is one CSV file for each record, in place of one `.husbb` file.
    pub rec_csv: bool,
    /// Records by itself whenever the scope is read.
    pub rec_auto: bool,
    /// Minutes a measurement log runs before it stops; 0 until stopped.
    pub log_minutes: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            export_dir: None,
            export_png: true,
            export_csv: true,
            export_wav: false,
            overlay: false,
            strip: true,
            show: [true, true, true],
            view: ViewMode::Time,
            mode: AcqMode::Normal,
            avg_n: 16,
            persist: Persist::Off,
            interp: Interp::Linear,
            dots: false,
            histogram: false,
            math: MathCfg::default(),
            math_formula: "ch1 - ch2".into(),
            math_unit: "V".into(),
            own_frame: window::DEFAULT_OWN,
            start_maximized: true,
            remote: false,
            remote_port: husbb::remote::DEFAULT_PORT,
            fft: FftCfg::default(),
            decode: DecodeCfg::default(),
            items: MeasItem::defaults(),
            history_cap: 500,
            dock: DockTab::Scope,
            bottom: BottomTab::Measurements,
            axis: Source::Ch1,
            graph: graph::GraphPrefs::default(),
            figure: figure_view::FigurePrefs::default(),
            bode: husbb::bode::Config::default(),
            mask: mask_test::MaskCfg::default(),
            limits: limit_test::LimitCfg::default(),
            dock_visible: true,
            bottom_visible: true,
            graph_bottom: false,
            tips_seen: false,
            recent: Vec::new(),
            names: Default::default(),
            sensors: Default::default(),
            gate: analysis::Gate::Record,
            per_cycle: false,
            csv: husbb::formats::CsvFormat::default(),
            file_prefix: String::new(),
            pace: Pace::Balanced,
            rec_limit: 0,
            rec_minutes: 0,
            rec_csv: false,
            rec_auto: false,
            look_for_updates: true,
            log_minutes: 0,
            theme: theme::ThemeId::default(),
        }
    }
}

pub struct Options {
    pub resource: Option<String>,
    pub demo: bool,
    /// Save a screenshot of the window to this file after `screenshot_after`, then quit.
    pub screenshot: Option<PathBuf>,
    pub screenshot_after: Duration,
    pub cursors: Option<CursorMode>,
    pub view: Option<ViewMode>,
    pub dock: Option<DockTab>,
    pub bottom: Option<BottomTab>,
    pub setup: Vec<String>,
    /// Session or setup files to open (named on the command line, or "Open with" HUSBB).
    pub open: Vec<PathBuf>,
}

/// What the screen shows while on hold.
enum Held {
    /// The live view as it was when Hold was pressed (averages and all).
    Snapshot(Box<Derived>),
    /// A record from the history, as captured; by sequence number.
    History(u64),
}

/// A short confirmation over the bottom of the screen.
struct Snack {
    msg: String,
    at: Instant,
    /// The message tells of a change that can be put back: it has an Undo button.
    undo: Option<Back>,
    /// The file or folder the message names: it has a button to show it.
    file: Option<PathBuf>,
}

/// What the Undo button of a message puts back.
#[derive(Clone)]
enum Back {
    /// The last change of the scope or the screen, as Ctrl+Z does.
    Last,
    /// The last change of the figure, which has steps of its own.
    Figure,
    /// The settings new figures had.
    NewFigures(Box<figure_view::FigurePrefs>),
}

impl Snack {
    fn new(msg: String, undo: Option<Back>) -> Self {
        let file = named_path(&msg);
        Self { msg, at: Instant::now(), undo, file }
    }

    /// Seconds on the screen: longer with a button, to leave time to reach it, and for an error,
    /// to leave time to read it.
    fn life(&self) -> f32 {
        if self.undo.is_some() || self.file.is_some() || self.msg.starts_with("Error") { 8.0 } else { 5.0 }
    }
}

/// The file or folder a confirmation names ("Saved <file>", "Saved 12 records to <file>",
/// "Exported a.png, a.csv to <folder>"), when it is there.
fn named_path(msg: &str) -> Option<PathBuf> {
    let rest = msg.strip_prefix("Saved ").or_else(|| msg.strip_prefix("Exported "))?;
    // the path is all of it, or what follows one of the " to " (a path may hold one too)
    std::iter::once(0).chain(rest.match_indices(" to ").map(|(i, _)| i + 4)).map(|i| PathBuf::from(&rest[i..])).find(|p| p.exists())
}

pub struct HusbbApp {
    acq: Acquirer,
    resource: Option<String>,
    prefs: Prefs,
    pipe: Pipeline,
    time: TimeView,
    spec: SpecView,
    hold: Option<Held>,
    /// The held history record as derived, with the settings it was derived with.
    held_cache: Option<(u64, ProcCfg, Derived)>,
    refs: [Option<RefTrace>; 2],
    wave_rec: Option<WaveRecorder>,
    /// The recording into one file.
    stream: Option<husbb::recording::Recorder>,
    /// The last one that ended, to open at a click.
    last_recording: Option<PathBuf>,
    /// This connection's recording has started by itself.
    auto_recorded: bool,
    log: Option<MeasureLog>,
    /// The measurements of the running log, in the order of its columns.
    log_items: Vec<MeasItem>,
    screen_rect: Rect,
    view_divs: (f32, f32),
    settings_open: bool,
    settings_tab: settings::Section,
    /// How much the toolbar drops to stay on one line, from the widths it measured.
    toolbar_fit: widgets::BarFit<6>,
    bottom_fit: widgets::BarFit<3>,
    /// Automation: a toolbar menu to open for a screenshot ("app" or "export").
    open_menu: Option<&'static str>,
    snack: Option<Snack>,
    /// Changes Ctrl+Z puts back.
    undo: undo::History,
    auto_shot: Option<(PathBuf, Instant)>,
    /// The last frame of those a picture of the screen may be taken of, and whether this is one:
    /// then nothing is on the screen that belongs to the program and not to the measurement.
    picture_until: std::cell::Cell<u64>,
    clean: bool,
    selected: Option<MeasItem>,
    /// The measurement row under the pointer this frame: the screen shows where it is taken.
    hover_item: Option<MeasItem>,
    /// The measurement row being dragged to another place in the table.
    row_drag: Option<usize>,
    /// Frame times, logged when HUSBB_PERF is set.
    perf: Perf,
    /// The decoded item under the pointer in the decode table this frame, and the one last
    /// clicked there: times on the screen, shown on it.
    hover_decode: Option<(f64, f64)>,
    decode_sel: Option<(f64, f64)>,
    /// Automated runs (screenshots) do not save their settings over the user's.
    ephemeral: bool,
    /// Automation: hold and step back this many records once enough have arrived.
    auto_hold: Option<i64>,
    editor: generator::WaveEditor,
    last_notice: u64,
    last_shot: u64,
    /// The scope's own screen, as fetched: texture, pixels (RGBA) and size.
    scope_shot: Option<(egui::TextureHandle, Vec<u8>, [usize; 2])>,
    fullscreen: bool,
    /// Before it covered the screen (Windows).
    was_maximized: bool,
    updates: updates::Updates,
    /// The section Settings showed in the last frame; `None`: closed.
    settings_shown: Option<settings::Section>,
    /// Automation: also write a PDF report when the screenshot is taken.
    auto_pdf: Option<PathBuf>,
    graph: graph::Workspace,
    /// The figure being edited in the figure view.
    figure: figure_view::FigureEditor,
    bode: bode::BodeState,
    mask: mask_test::MaskTest,
    limits: limit_test::LimitTest,
    /// The scope part of an opened setup, sent once the scope is ready.
    pending_setup: Option<husbb::setup::ScopeSetup>,
    help_open: bool,
    /// The page of the help window; none yet: the one of the view.
    help_page: Option<HelpPage>,
    /// The command palette (Ctrl+K), when open.
    palette: Option<palette::Palette>,
    /// The interface zoom last seen, to tell the user when Ctrl +/- changed it.
    last_zoom: f32,
    /// Automation of the graph view (see `apply_graph_auto`).
    graph_auto: Vec<String>,
    /// The strip of all records under a held screen.
    timeline: timeline::Timeline,
    /// A saved session shown in place of the live scope.
    session: Option<session_file::OpenSession>,
    /// A session being saved or opened in the background.
    session_job: session_file::Jobs,
    /// The window title as last set.
    title: String,
    /// Remote control: the server and its state.
    remote: remote_ctl::RemoteCtl,
    /// Hears of further starts of HUSBB: this window comes to the front instead.
    instance: Option<std::sync::Arc<husbb::single::Instance>>,
}

/// A copy of the settings as they were last read, next to the file eframe keeps them in.
const KEPT_PREFS: &str = "settings-kept.ron";

/// The settings of the last run. eframe writes them in place, so a computer that goes off at that
/// moment leaves half a file; the copy at `kept` then stands in for it.
fn load_prefs(stored: Option<String>, kept: Option<&Path>) -> Prefs {
    if let Some((text, prefs)) = stored.and_then(|t| ron::from_str::<Prefs>(&t).ok().map(|p| (t, p))) {
        if let Some(kept) = kept
            && std::fs::read_to_string(kept).ok().as_ref() != Some(&text)
        {
            let new = kept.with_extension("new");
            if let Err(e) = std::fs::write(&new, &text).and_then(|()| std::fs::rename(&new, kept)) {
                log::warn!("no copy of the settings: {e}");
            }
        }
        return prefs;
    }
    let copy = kept.and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| ron::from_str(&t).ok());
    if copy.is_some() {
        log::warn!("the settings could not be read; using the copy of the last start");
    }
    copy.unwrap_or_default()
}

impl HusbbApp {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: Options, instance: Option<std::sync::Arc<husbb::single::Instance>>) -> Self {
        let kept = eframe::storage_dir(APP_NAME).filter(|_| opts.screenshot.is_none()).map(|d| d.join(KEPT_PREFS));
        let mut prefs = load_prefs(cc.storage.and_then(|s| s.get_string(eframe::APP_KEY)), kept.as_deref());
        set_file_prefix(&prefs.file_prefix);
        let ctx = cc.egui_ctx.clone();
        let notify = move || ctx.request_repaint();
        let acq = if opts.demo { Acquirer::spawn_demo(notify) } else { Acquirer::spawn(opts.resource.clone(), notify) };
        let mut time = TimeView::default();
        if let Some(mode) = opts.cursors {
            time.cursors.mode = mode;
        }
        if let Some(v) = opts.view {
            prefs.view = v;
        }
        if let Some(d) = opts.dock {
            prefs.dock = d;
        }
        if let Some(b) = opts.bottom {
            prefs.bottom = b;
        }
        for s in &opts.setup {
            apply_setup(&mut prefs, s);
        }
        // screenshots for the docs show the screen, not the first-run tips (--set tips=on does)
        if opts.screenshot.is_some() {
            prefs.tips_seen = true;
        }
        theme::apply(&cc.egui_ctx, prefs.theme);
        // automation: scope commands from --set (sent through the same validation as the UI)
        for kv in &opts.setup {
            use husbb::props::{Prop, Value};
            let Some((k, v)) = kv.split_once('=') else { continue };
            let cmd = match k {
                "gen" => Some(Command::Set(Prop::DdsOutput, Value::On(v == "on"))),
                "gentype" => Some(Command::Set(Prop::DdsType, Value::Word(v.to_string()))),
                "genfreq" => v.parse().ok().map(|f| Command::Set(Prop::DdsFreq, Value::Num(f))),
                "timebase" => husbb::measure::parse_si(v, "s").map(Command::Timebase),
                "trig" => Some(Command::Set(Prop::TrigMode, Value::Word(v.to_string()))),
                "coupling1" => Some(Command::Set(Prop::Coupling(1), Value::Word(v.to_string()))),
                // upload=<slot> loads a preset shape, upload=<slot>:<file> a waveform file (CSV / TXT)
                "upload" => match v.split_once(':') {
                    Some((slot, file)) => match husbb::awg::load_text(Path::new(file)) {
                        Ok(w) => slot.parse().ok().map(|slot| Command::UploadArb(slot, w)),
                        Err(e) => {
                            log::warn!("upload: {file}: {e}");
                            None
                        }
                    },
                    None => v.parse().ok().map(|slot| Command::UploadArb(slot, husbb::awg::generate(husbb::awg::Shape::Cardiac, 1.0, 0.5, 1))),
                },
                "scopeshot" => Some(Command::Screenshot),
                _ => None,
            };
            if let Some(c) = cmd {
                acq.send(c);
            }
        }
        let mut pipe = Pipeline::default();
        pipe.history_cap = prefs.history_cap;
        let mut app = Self {
            acq,
            resource: opts.resource,
            prefs,
            pipe,
            time,
            spec: SpecView::default(),
            hold: None,
            held_cache: None,
            refs: [None, None],
            wave_rec: None,
            stream: None,
            last_recording: None,
            auto_recorded: false,
            log: None,
            log_items: Vec::new(),
            screen_rect: Rect::NOTHING,
            view_divs: (0.0, 0.0),
            settings_open: false,
            settings_tab: settings::Section::default(),
            toolbar_fit: Default::default(),
            bottom_fit: Default::default(),
            open_menu: None,
            snack: None,
            undo: undo::History::default(),
            ephemeral: opts.screenshot.is_some(),
            auto_hold: opts.setup.iter().find_map(|s| s.strip_prefix("hold=").and_then(|n| n.parse().ok())),
            editor: generator::WaveEditor::default(),
            last_notice: 0,
            last_shot: 0,
            scope_shot: None,
            fullscreen: false,
            was_maximized: false,
            updates: updates::Updates::default(),
            settings_shown: None,
            auto_pdf: opts.setup.iter().find_map(|s| s.strip_prefix("pdf=").map(PathBuf::from)),
            auto_shot: opts.screenshot.map(|p| (p, Instant::now() + opts.screenshot_after)),
            picture_until: std::cell::Cell::new(0),
            clean: false,
            selected: None,
            hover_item: None,
            row_drag: None,
            perf: Perf::default(),
            hover_decode: None,
            decode_sel: None,
            graph: graph::Workspace::default(),
            figure: figure_view::FigureEditor::default(),
            bode: bode::BodeState::new(opts.setup.iter().any(|s| s == "bode=run")),
            mask: mask_test::MaskTest {
                auto: opts.setup.iter().find_map(|s| match s.as_str() {
                    "mask=ch1" => Some(Source::Ch1),
                    "mask=ch2" => Some(Source::Ch2),
                    "mask=math" => Some(Source::Math),
                    _ => None,
                }),
                ..Default::default()
            },
            limits: limit_test::LimitTest::default(),
            pending_setup: None,
            help_open: false,
            help_page: None,
            palette: None,
            last_zoom: 0.0,
            graph_auto: opts.setup.iter().filter(|s| s.split_once('=').is_some_and(|(k, _)| WHILE_RUNNING.contains(&k))).cloned().collect(),
            session: None,
            timeline: timeline::Timeline::default(),
            session_job: None,
            title: window_title(),
            remote: remote_ctl::RemoteCtl::default(),
            instance,
        };
        window::at_start(&app, &cc.egui_ctx);
        updates::at_start(&app, &cc.egui_ctx);
        if let Some(i) = &app.instance {
            let ctx = cc.egui_ctx.clone();
            i.on_request(move || ctx.request_repaint());
        }
        // a setup file named on the command line
        if let Some(path) = opts.setup.iter().find_map(|s| s.strip_prefix("setup=")) {
            match setup_file::read(Path::new(path)) {
                Ok(f) => setup_file::apply(&mut app, f),
                Err(e) => log::error!("setup: {e}"),
            }
        }
        // a session named on the command line opens before the first frame (automation waits for it)
        if let Some(path) = opts.setup.iter().find_map(|s| s.strip_prefix("session=")) {
            match session_file::read(Path::new(path)) {
                Ok((s, part)) => {
                    session_file::install(&mut app, Path::new(path), s, part);
                    // the command line wins over the session's own layout
                    if let Some(v) = opts.view {
                        app.prefs.view = v;
                    }
                    if let Some(b) = opts.bottom {
                        app.prefs.bottom = b;
                    }
                    if let Some(d) = opts.dock {
                        app.prefs.dock = d;
                    }
                }
                Err(e) => log::error!("session {path}: {e}"),
            }
        }
        for path in opts.open {
            session_file::open_any(&mut app, path);
        }
        // automation: open a dialog for its screenshot
        for s in &opts.setup {
            match s.as_str() {
                "open=help" => app.help_open = true,
                "open=settings" => app.settings_open = true,
                kv if kv.starts_with("open=settings:") => {
                    app.settings_open = true;
                    app.settings_tab = settings::Section::from_key(&kv["open=settings:".len()..]).unwrap_or_default();
                }
                "open=export" => app.graph.open_export(),
                "open=appmenu" => app.open_menu = Some("app"),
                "open=exportmenu" => app.open_menu = Some("export"),
                "open=commands" => app.palette = Some(palette::Palette::default()),
                "link=off" => app.acq.set_link(false),
                "tips=on" => app.prefs.tips_seen = false,
                // the harmonic clicked
                kv if kv.starts_with("harmkeep=") => app.spec.kept = kv["harmkeep=".len()..].parse().ok(),
                kv if kv.starts_with("commands=") => app.palette = Some(palette::Palette::with_query(&kv["commands=".len()..])),
                // a time span in seconds from the trigger: "-0.0005,0.0005"
                kv if kv.starts_with("zoom=") || kv.starts_with("cursors=") => {
                    let (k, v) = kv.split_once('=').unwrap_or_default();
                    let t: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    if let [a, b] = t[..] {
                        if k == "zoom" {
                            app.time.zoom.window = Some((a.min(b), a.max(b)));
                        } else {
                            app.time.cursors.mode = CursorMode::Track;
                            app.time.cursors.t = [a, b];
                        }
                    }
                }
                _ => {}
            }
        }
        app
    }

    fn snack(&mut self, msg: impl Into<String>) {
        self.snack = Some(Snack::new(msg.into(), None));
    }

    /// A confirmation of a change Ctrl+Z puts back, with an Undo button.
    fn snack_undo(&mut self, msg: impl Into<String>) {
        self.snack = Some(Snack::new(msg.into(), Some(Back::Last)));
    }

    /// The same with another change to put back.
    fn snack_back(&mut self, msg: impl Into<String>, undo: Back) {
        self.snack = Some(Snack::new(msg.into(), Some(undo)));
    }

    /// Puts a session or setup file at the top of the recent list.
    fn remember(&mut self, path: &Path) {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        // an open session's own settings are swapped out on close, but the list is kept
        // (setup_file::merged)
        remember_in(&mut self.prefs.recent, path);
    }

    /// The recent files as menu entries (name, the folder on hover); returns the one clicked.
    /// A file that is gone is taken off the list.
    fn recent_menu(&mut self, ui: &mut Ui) -> Option<PathBuf> {
        let mut pick = None;
        for path in &self.prefs.recent {
            let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
            let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            let kind = match ext.as_str() {
                "ron" => "setup",
                husbb::figure::EXT => "figure",
                husbb::figure::SHEET_EXT => "page",
                "csv" | "txt" | "tsv" => "data",
                _ => "session",
            };
            if ui.add(egui::Button::new(name).right_text(RichText::new(kind).color(theme::p().faint))).on_hover_text(path.display().to_string()).clicked() {
                pick = Some(path.clone());
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Clear the list").clicked() {
            self.prefs.recent.clear();
            ui.close();
        }
        let path = pick?;
        if path.exists() {
            Some(path)
        } else {
            self.prefs.recent.retain(|p| p != &path);
            self.snack(format!("Error: {} is no longer there", path.display()));
            None
        }
    }

    /// Switches between the real scope and the simulated one. The old reader is closed in the
    /// background, so a USB timeout cannot freeze the window.
    fn set_demo(&mut self, ctx: &egui::Context, demo: bool) {
        let c = ctx.clone();
        let notify = move || c.request_repaint();
        let new = if demo { Acquirer::spawn_demo(notify) } else { Acquirer::spawn(self.resource.clone(), notify) };
        session_file::stop_recording(self);
        let old = std::mem::replace(&mut self.acq, new);
        std::thread::spawn(move || drop(old));
        self.pipe = Pipeline::default();
        self.pipe.history_cap = self.prefs.history_cap;
        self.hold = None;
        self.held_cache = None;
        self.time.markers.clear();
        self.undo.clear();
        self.snack(if demo { "Demo mode: a simulated DSO2D15 (nothing is sent over USB)" } else { "Looking for the DSO2D15..." });
    }

    fn proc_cfg(&self) -> ProcCfg {
        let mut fft = self.prefs.fft;
        let mut need_fft = matches!(self.prefs.view, ViewMode::Split | ViewMode::Fft);
        if self.prefs.view == ViewMode::Graphs
            && let Some(need) = self.prefs.graph.spectra()
        {
            need_fft = true;
            for (s, n) in fft.show.iter_mut().zip(need) {
                *s |= n;
            }
        }
        if self.prefs.view == ViewMode::Figure
            && let Some(need) = figure_view::spectra(&self.figure)
        {
            need_fft = true;
            for (s, n) in fft.show.iter_mut().zip(need) {
                *s |= n;
            }
        }
        // (another view's figures want the harmonics of one source or another as well)
        let mut harmonics = if need_fft { fft.harmonics_of() } else { [false; 3] };
        for it in self.prefs.items.iter().filter(|it| it.kind == analysis::MeasKind::Thd) {
            harmonics[it.source.index()] = true;
        }
        if self.prefs.view == ViewMode::Figure
            && let Some(need) = figure_view::harmonics_of(&self.figure)
        {
            for (h, n) in harmonics.iter_mut().zip(need) {
                *h |= n;
            }
        }
        let formula = self.prefs.math.op == husbb::dsp::MathOp::Formula;
        ProcCfg {
            ohms: self.prefs.sensors.map(|s| s.divisor()),
            gate: self.gate_span(),
            per_cycle: self.prefs.per_cycle,
            mode: self.prefs.mode,
            avg_n: self.prefs.avg_n,
            math: self.prefs.math,
            formula: if formula { analysis::formula_hash(&self.prefs.math_formula) } else { 0 },
            formula_unit: if formula { analysis::math_unit(&self.prefs.math_unit) } else { "" },
            fft,
            need_fft,
            harmonics,
            decode: self.prefs.decode,
        }
    }

    /// `d` with the spectra of the sources `show`, which are only worked out where a view needs
    /// them.
    fn with_spectra(&mut self, d: &Derived, show: [bool; 3]) -> Derived {
        let mut cfg = self.proc_cfg();
        (cfg.need_fft, cfg.fft.show) = (true, show);
        cfg.harmonics[cfg.fft.main.index()] = true;
        self.pipe.derive_again(d, &cfg).unwrap_or_else(|| d.clone())
    }

    /// `d` with the harmonics of the sources `show`, and those of the main one: the others are
    /// taken apart at its fundamental.
    fn with_harmonics(&mut self, d: &Derived, show: [bool; 3]) -> Derived {
        let mut cfg = self.proc_cfg();
        cfg.harmonics = show;
        cfg.harmonics[cfg.fft.main.index()] = true;
        self.pipe.derive_again(d, &cfg).unwrap_or_else(|| d.clone())
    }

    /// Brings the time span `(a, b)` (seconds) onto the time screen, centred: keeps the zoom when
    /// the span takes a twelfth to a half of the screen at it, else zooms so it takes a sixth.
    fn show_on_screen(&mut self, d: &Derived, (a, b): (f64, f64)) {
        let n = d.points();
        if n < 2 {
            return;
        }
        let (full0, full1) = (d.time(0.0), d.time((n - 1) as f64));
        let full = full1 - full0;
        let (v0, v1) = self.time.zoom.window.unwrap_or((full0, full1));
        let len = (b - a).abs().max(d.dt);
        let shown = v1 - v0;
        let span = if len * 2.0 <= shown && len * 12.0 >= shown { shown } else { (len * 6.0).max(d.dt * 16.0) }.min(full);
        let start = overview::inside((a + b) / 2.0 - span / 2.0, span, (full0, full1));
        self.time.zoom.window = (span < full * 0.999).then_some((start, start + span));
        if !matches!(self.prefs.view, ViewMode::Time | ViewMode::Split) {
            self.prefs.view = ViewMode::Time;
        }
    }

    /// The time span the measurements are taken over, `None` for the whole record: the zoomed
    /// part of the screen, or between the time cursors while they are on.
    fn gate_span(&self) -> Option<(f64, f64)> {
        let ok = |(a, b): (f64, f64)| (a.is_finite() && b.is_finite() && a != b).then_some((a.min(b), a.max(b)));
        match self.prefs.gate {
            analysis::Gate::Record => None,
            analysis::Gate::Screen => self.time.zoom.window.and_then(ok),
            analysis::Gate::Cursors => (self.time.cursors.mode == CursorMode::Track).then(|| ok((self.time.cursors.t[0], self.time.cursors.t[1]))).flatten(),
        }
    }

    /// Measurements over `gate`; the time cursors come on for the cursor gate.
    fn set_gate(&mut self, gate: analysis::Gate) {
        if gate == self.prefs.gate {
            return;
        }
        self.prefs.gate = gate;
        if gate == analysis::Gate::Cursors && self.time.cursors.mode != CursorMode::Track {
            self.time.cursors.mode = CursorMode::Track;
        }
        self.snack(match gate {
            analysis::Gate::Record => "Measuring the whole record",
            analysis::Gate::Screen => "Measuring what the screen shows: zoom in to measure a part",
            analysis::Gate::Cursors => "Measuring between the time cursors: drag A and B",
        });
    }

    /// The choice of what the measurements are taken over, and how the statistics count, as
    /// menu entries.
    fn gate_menu(&mut self, ui: &mut Ui) {
        ui.label(widgets::small_label("Measure over"));
        for gate in analysis::Gate::ALL {
            if ui.add(egui::Button::new(gate.label()).selected(self.prefs.gate == gate)).on_hover_text(gate.tip()).clicked() {
                self.set_gate(gate);
                ui.close();
            }
        }
        ui.separator();
        ui.label(widgets::small_label("Statistics"));
        for (on, label) in [(false, "Per record"), (true, "Per cycle")] {
            if ui.add(egui::Button::new(label).selected(self.prefs.per_cycle == on)).on_hover_text(CYCLES_TIP).clicked() {
                self.prefs.per_cycle = on;
                ui.close();
            }
        }
    }

    /// What the measurements are taken over, for the table and menus: text and whether it needs
    /// attention (the cursor gate with the cursors off measures the whole record).
    fn gate_text(&self) -> (String, bool) {
        let span = self.gate_span().map(|(a, b)| si(b - a, "s"));
        match (self.prefs.gate, span) {
            (analysis::Gate::Record, _) => ("Whole record".into(), false),
            (analysis::Gate::Screen, Some(w)) => (format!("Screen {w}"), false),
            (analysis::Gate::Screen, None) => ("Screen (whole record)".into(), false),
            (analysis::Gate::Cursors, Some(w)) => (format!("Cursors {w}"), false),
            // (off, or one on the other)
            (analysis::Gate::Cursors, None) => ("No cursor span: whole record".into(), true),
        }
    }

    /// The label of the table's measuring button: the span, and "per cycle" when it counts so.
    fn gate_chip(&self) -> (String, bool) {
        let (text, off) = self.gate_text();
        (if self.prefs.per_cycle { format!("{text} · per cycle") } else { text }, off)
    }

    /// Saves the window as PNG; a part of it (the scope screen) with the title band and the
    /// signature, as switched in Settings.
    fn save_png(&self, ctx: &egui::Context, path: PathBuf, crop: Option<Rect>, then_quit: bool) {
        let ppp = ctx.pixels_per_point();
        let quit_ctx = ctx.clone();
        let brand = crop.map(|_| brand::Branding::new(self, self.prefs.theme));
        let card = crop.map(|_| self.screen_card());
        if crop.is_some() {
            self.take_picture(ctx);
        }
        ctx.request_screenshot(move |img| {
            match save_color_image(&img, crop, ppp, brand.as_ref(), card.as_ref(), &path) {
                Ok(()) => log::info!("saved {}", path.display()),
                Err(e) => log::error!("saving {}: {e}", path.display()),
            }
            if then_quit {
                quit_ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    /// What an image of the scope screen says about itself in its file.
    fn screen_card(&self) -> Card {
        let (d, at) = match &self.hold {
            Some(Held::Snapshot(d)) => (Some(&**d), self.pipe.history.iter().find(|s| s.frame.seq == d.frame.seq).map(|s| s.at)),
            Some(Held::History(seq)) => (self.held_cache.as_ref().map(|(_, _, d)| d), self.pipe.history.iter().find(|s| s.frame.seq == *seq).map(|s| s.at)),
            None => (self.pipe.live.as_ref(), None),
        };
        let lines = d.map_or_else(Vec::new, |d| {
            let mut l = figure_view::settings_lines(d, self.prefs.show);
            l.extend(self.prefs.items.iter().map(|it| format!("{}: {}", it.label(), format_value(d.value(it), d.unit_of(it)))));
            l
        });
        let at = at.unwrap_or_else(chrono::Local::now).format("%Y-%m-%d %H:%M:%S");
        brand::card(format!("Hantek {MODEL} oscilloscope screen"), lines.join("\n"), format!("{MODEL}, {at}"))
    }

    /// The next frame, which a picture asked for now is taken of, shows the measurement alone: no
    /// messages, switches or read-outs at the pointer.
    fn take_picture(&self, ctx: &egui::Context) {
        self.picture_until.set(ctx.cumulative_frame_nr() + 1);
        ctx.request_repaint();
    }

    /// Opens Settings at a section.
    fn open_settings(&mut self, section: settings::Section) {
        self.settings_tab = section;
        self.settings_open = true;
    }

    fn export_now(&mut self, ctx: &egui::Context, d: Option<&Derived>) {
        let Some(dir) = self.prefs.export_dir.clone() else {
            self.open_settings(settings::Section::Files);
            self.snack("Choose an export folder first.");
            return;
        };
        let Some(d) = d else {
            self.snack("Error: there is no record to export yet.");
            return;
        };
        if !self.prefs.export_png && !self.prefs.export_csv && !self.prefs.export_wav {
            self.open_settings(settings::Section::Files);
            self.snack("Turn on PNG, CSV or WAV export in Settings.");
            return;
        }
        if !dir.is_dir() {
            // deleted, or on a drive that is not plugged in
            self.open_settings(settings::Section::Files);
            self.snack(format!("Error: the export folder {} is not there; choose another one.", dir.display()));
            return;
        }
        let base = dir.join(file_stem());
        let mut saved = Vec::new();
        let result = (|| -> std::io::Result<()> {
            if self.prefs.export_csv {
                write_derived_csv(&base.with_extension("csv"), d, self.prefs.show, &self.prefs.csv)?;
                saved.push("CSV");
                // and what is under the traces, or in their place
                let beside = |what: &str| dir.join(format!("{}_{what}.csv", file_stem()));
                match matches!(self.prefs.view, ViewMode::Split | ViewMode::Fft).then_some(self.prefs.fft.harmonics.on) {
                    Some(true) if !d.harmonics.is_empty() => {
                        write_harmonics_csv(&beside("harmonics"), d, &self.prefs)?;
                        saved.push("harmonics CSV");
                    }
                    Some(false) if !d.spectra.is_empty() => {
                        write_spectrum_csv(&beside("fft"), d, &self.prefs)?;
                        saved.push("spectrum CSV");
                    }
                    _ => {}
                }
            }
            if self.prefs.export_wav {
                write_wav(&base.with_extension("wav"), &d.frame.acq, &visible_channels(d, self.prefs.show))?;
                saved.push("WAV");
            }
            Ok(())
        })();
        if let Err(e) = result {
            self.snack(format!("Error: export to {} failed: {e}", dir.display()));
            return;
        }
        if self.prefs.export_png {
            self.save_png(ctx, base.with_extension("png"), Some(self.screen_rect), false);
            saved.push("PNG");
        }
        self.snack(format!("Exported {} to {}", saved.join(", "), dir.display()));
    }

    /// The record on screen: the held one, or the live one.
    fn displayed(&mut self) -> Option<Derived> {
        match &mut self.hold {
            None => self.pipe.live.clone(),
            Some(Held::Snapshot(_)) => {
                // worked out again when the analysis settings change, or a view needs more of it
                let cfg = self.proc_cfg();
                let Some(Held::Snapshot(d)) = &mut self.hold else { return None };
                if let Some(new) = self.pipe.derive_again(d, &cfg) {
                    **d = new;
                }
                Some((**d).clone())
            }
            Some(Held::History(seq)) => {
                let seq = *seq;
                // derived again when the analysis settings change (math, FFT, decoding...)
                let cfg = self.proc_cfg();
                if let Some((s, c, d)) = &self.held_cache
                    && *s == seq
                    && *c == cfg
                {
                    return Some(d.clone());
                }
                let f = self.pipe.history.iter().find(|s| s.frame.seq == seq).or_else(|| self.pipe.history.front())?.frame.clone();
                let d = self.pipe.derive_raw(&f, &cfg);
                self.held_cache = Some((seq, cfg, d.clone()));
                Some(d)
            }
        }
    }

    /// Lets go of the area marked on the screen, and of the record held for it.
    fn leave_area(&mut self) {
        if self.time.area.take().is_some_and(|a| a.holds) && matches!(self.hold, Some(Held::Snapshot(_))) {
            self.toggle_hold();
        }
    }

    fn toggle_hold(&mut self) {
        if self.session.is_some() {
            // a session is always held; Close session goes back to live
        } else if self.hold.is_some() {
            self.hold = None;
            self.held_cache = None;
            // (marked on the record that goes)
            self.time.area = None;
        } else if let Some(d) = self.pipe.live.clone() {
            self.hold = Some(Held::Snapshot(Box::new(d)));
        }
    }

    /// Steps through the history while on hold (negative: older).
    fn browse(&mut self, step: i64) {
        let n = self.pipe.history.len();
        if n == 0 {
            return;
        }
        let cur = match &self.hold {
            Some(Held::History(seq)) => self.pipe.history.iter().position(|s| s.frame.seq == *seq).unwrap_or(n - 1),
            Some(Held::Snapshot(d)) => self.pipe.history.iter().position(|s| s.frame.seq == d.frame.seq).unwrap_or(n - 1),
            None => n - 1,
        } as i64;
        // over the end of a part of a long recording into the next one
        if (cur + step < 0 || cur + step >= n as i64) && step != 0 && session_file::next_part(self, step > 0) {
            return;
        }
        let next = (cur + step).clamp(0, n as i64 - 1) as usize;
        self.hold = Some(Held::History(self.pipe.history[next].frame.seq));
    }

    /// The number of the first record in memory, from 0, and how many there are in all: more than
    /// in memory while a part of a long recording is open.
    fn numbering(&self) -> (u64, u64) {
        self.session.as_ref().and_then(|s| s.part.as_ref()).map_or((0, self.pipe.history.len() as u64), |p| (p.first, p.of.records()))
    }

    fn history_position(&self) -> Option<usize> {
        let seq = match &self.hold {
            Some(Held::History(seq)) => *seq,
            Some(Held::Snapshot(d)) => d.frame.seq,
            None => return None,
        };
        self.pipe.history.iter().position(|s| s.frame.seq == seq)
    }

    fn keyboard(&mut self, ctx: &egui::Context, d: Option<&Derived>, scope_ready: bool) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::K)) {
            self.palette = if self.palette.is_some() { None } else { Some(palette::Palette::default()) };
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::O)) && self.session_job.is_none() {
            app_menu::open_dialog(self);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Comma)) {
            self.settings_open = true;
        }
        if self.palette.is_some() || ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        // the figure view has keys of its own (tools, undo, export)
        if self.prefs.view == ViewMode::Figure {
            if ctx.input(|i| i.key_pressed(Key::F11)) {
                window::full_screen(self, ctx, !self.fullscreen);
            }
            if ctx.input(|i| i.key_pressed(Key::F1)) {
                self.help_open = !self.help_open;
            }
            if let Some(act) = self.figure.keys(ctx) {
                figure_view::run(self, act, d);
            }
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Z)) {
            // the graph view keeps its own steps (zoom, markers); Backspace there too
            if self.prefs.view == ViewMode::Graphs {
                self.graph.focused().undo();
            } else {
                undo::undo(self);
            }
        }
        if self.prefs.view != ViewMode::Graphs
            && ctx.input(|i| i.key_pressed(Key::Delete) && i.modifiers.is_none())
            && let Some(item) = self.selected
        {
            undo::remove_item(self, item);
        }
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            window::full_screen(self, ctx, !self.fullscreen);
        }
        let (space, s, h, e, f, left, right, esc) = ctx.input(|i| {
            (
                i.key_pressed(Key::Space),
                i.key_pressed(Key::S),
                i.key_pressed(Key::H),
                i.key_pressed(Key::E),
                i.key_pressed(Key::F),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::Escape),
            )
        });
        if space && scope_ready {
            let running = d.is_none_or(|d| d.frame.acq.header.running);
            self.acq.send(if running { Command::Stop } else { Command::Run });
        }
        if s && scope_ready {
            self.acq.send(Command::Single);
        }
        if h {
            self.toggle_hold();
        }
        if ctx.input(|i| i.key_pressed(Key::F1)) {
            self.help_open = !self.help_open;
        }
        let graphs = self.prefs.view == ViewMode::Graphs;
        if e && graphs {
            self.export_graph_now(d);
        } else if e {
            self.export_now(ctx, d);
        }
        if f {
            self.prefs.view = match self.prefs.view {
                ViewMode::Time => ViewMode::Split,
                ViewMode::Split => ViewMode::Fft,
                ViewMode::Fft => ViewMode::Xy,
                ViewMode::Xy => ViewMode::Graphs,
                ViewMode::Graphs => ViewMode::Bode,
                ViewMode::Bode | ViewMode::Editor | ViewMode::Figure => ViewMode::Time,
            };
        }
        if graphs {
            use plot::Tool;
            let keys = ctx.input(|i| [Key::V, Key::Z, Key::M, Key::N, Key::A, Key::Backspace, Key::Delete, Key::C].map(|k| i.key_pressed(k) && i.modifiers.is_none()));
            for (k, tool) in [Tool::Pointer, Tool::Zoom, Tool::Markers, Tool::Note].into_iter().enumerate() {
                if keys[k] {
                    self.prefs.graph.tool = tool;
                }
            }
            if keys[4] {
                self.graph.fit_all();
            }
            if keys[5] {
                self.graph.focused().undo();
            }
            if keys[6] {
                let v = self.graph.focused();
                v.markers = [None, None];
                v.notes.clear();
            }
            if keys[7]
                && let Some(d) = d
            {
                let n = self.graph.capture(d, self.prefs.fft.window);
                self.snack(format!("Stored {n} trace(s) as a snapshot"));
            }
        }
        if left || right {
            self.browse(if left { -1 } else { 1 });
        }
        if esc {
            if self.time.area.is_some() {
                self.leave_area();
            } else if self.hold.is_some() && self.session.is_none() {
                self.hold = None;
                self.held_cache = None;
                // a decoded item picked on the held record means nothing on the live ones
                self.decode_sel = None;
            } else if (self.selected.is_some() || self.decode_sel.is_some()) && !graphs {
                self.selected = None;
                self.decode_sel = None;
            } else if graphs {
                self.graph.fit_all();
            } else {
                self.time.zoom.window = None;
                self.spec.window = None;
            }
        }
    }
}

/// Opens a folder in the system's file manager.
/// Opens the folder of `path` in the file manager, with the file selected where the system can.
fn show_in_folder(path: &Path) {
    if path.is_dir() {
        open_folder(path);
        return;
    }
    #[cfg(windows)]
    let r = {
        use std::os::windows::process::CommandExt as _;
        std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn()
    };
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(path.parent().unwrap_or(path)).spawn();
    if let Err(e) = r {
        log::warn!("cannot show {}: {e}", path.display());
    }
}

pub(crate) fn open_folder(dir: &std::path::Path) {
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Err(e) = std::process::Command::new(program).arg(dir).spawn() {
        log::warn!("cannot open {}: {e}", dir.display());
    }
}

/// The start of exported files' names (Settings), for [`file_stem`].
static FILE_PREFIX: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

fn set_file_prefix(prefix: &str) {
    // only what file names may hold on Windows, macOS and Linux
    let clean: String = prefix.trim().chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    if let Ok(mut p) = FILE_PREFIX.write() {
        *p = clean;
    }
}

fn file_stem() -> String {
    let prefix = FILE_PREFIX.read().map(|p| p.clone()).unwrap_or_default();
    let prefix = if prefix.is_empty() { format!("{APP_NAME}_{MODEL}") } else { prefix };
    format!("{prefix}_{}", chrono::Local::now().format("%Y%m%d_%H%M%S"))
}

/// A running time as 0:42, 12:05 or 1:02:05.
pub(crate) fn clock(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn file_name(ext: &str) -> String {
    format!("{}.{ext}", file_stem())
}

fn visible_channels(d: &Derived, show: [bool; 3]) -> Vec<usize> {
    (1..=2).filter(|&c| show[c - 1] && d.frame.acq.trace(c).is_some()).collect()
}

/// CSV of what is on screen: time, the visible channels (averaged if averaging is on) and math,
/// written as Settings say.
fn write_derived_csv(path: &Path, d: &Derived, show: [bool; 3], fmt: &husbb::formats::CsvFormat) -> std::io::Result<()> {
    data_table_in(d, show, fmt, |t| t.write_csv(path, fmt, &csv_comments(d, show)))
}

/// [`write_derived_csv`] of the samples from `t.0` to `t.1` alone.
fn write_part_csv(path: &Path, d: &Derived, show: [bool; 3], fmt: &husbb::formats::CsvFormat, t: (f64, f64)) -> std::io::Result<()> {
    let n = d.points();
    let (a, b) = (d.index_f(t.0).ceil().max(0.0) as usize, (d.index_f(t.1).floor().max(0.0) as usize + 1).min(n));
    if a >= b {
        return Err(std::io::Error::other("no sample lies in this part"));
    }
    data_table_in(d, show, fmt, |all| {
        let part = Table { names: all.names.clone(), columns: all.columns.iter().map(|c| &c[a.min(c.len())..b.min(c.len())]).collect() };
        part.write_csv(path, fmt, &csv_comments(d, show))
    })
}

/// The first rows of [`write_derived_csv`]'s file, for Settings.
fn data_csv_preview(d: &Derived, show: [bool; 3], fmt: &husbb::formats::CsvFormat, rows: usize) -> String {
    let mut out = String::new();
    let _ = data_table_in(d, show, fmt, |t| {
        out = t.csv_preview(fmt, &csv_comments(d, show), rows);
        Ok(())
    });
    out
}

/// The visible traces of a record as a table, the time in the unit of `fmt`.
fn data_table_in(d: &Derived, show: [bool; 3], fmt: &husbb::formats::CsvFormat, write: impl FnOnce(&Table) -> std::io::Result<()>) -> std::io::Result<()> {
    let k = fmt.time_scale();
    let time: Vec<f64> = (0..d.points()).map(|i| d.time(i as f64) * k).collect();
    let cols: Vec<&analysis::TraceData> = d.traces.iter().filter(|t| show[t.source.index()]).collect();
    let mut names = vec![format!("time_{}", fmt.time_unit())];
    names.extend(cols.iter().map(|t| format!("{}_{}", t.source.label().to_lowercase(), t.unit.replace('\u{b2}', "2").replace('Ω', "ohm"))));
    let mut columns: Vec<&[f64]> = vec![&time];
    columns.extend(cols.iter().map(|t| t.volts.as_slice()));
    write(&Table { names, columns })
}

/// The scope's settings for the "# " lines above a CSV file's columns.
fn csv_comments(d: &Derived, show: [bool; 3]) -> Vec<String> {
    let mut out = vec![format!("{APP_NAME} {} - {MODEL} - {}", env!("CARGO_PKG_VERSION"), chrono::Local::now().format("%Y-%m-%d %H:%M:%S"))];
    for it in figure_view::settings_lines(d, show) {
        out.push(it);
    }
    out
}

/// The spectra the FFT view shows of a record, in dBV against frequency, written as Settings say.
fn write_spectrum_csv(path: &Path, d: &Derived, prefs: &Prefs) -> std::io::Result<()> {
    let shown = prefs.fft.shown(&d.spectra);
    let Some((_, first)) = shown.first() else { return Err(std::io::Error::other("no spectrum")) };
    let freq: Vec<f64> = (0..first.len()).map(|i| i as f64 * first.df).collect();
    let levels: Vec<Vec<f64>> = shown.iter().map(|(_, s)| (0..first.len()).map(|i| s.vrms.get(i).map_or(f64::NAN, |v| db(*v))).collect()).collect();
    let mut names = vec!["freq_Hz".to_string()];
    names.extend(shown.iter().map(|(s, _)| format!("{}_{}", s.label().to_lowercase(), analysis::level_unit(d.trace(*s).map_or("V", |t| t.unit)))));
    let mut columns: Vec<&[f64]> = vec![&freq];
    columns.extend(levels.iter().map(Vec::as_slice));
    Table { names, columns }.write_csv(path, &prefs.csv, &csv_comments(d, prefs.show))
}

/// The harmonics the FFT view shows of a record, a line for each order, written as Settings say.
fn write_harmonics_csv(path: &Path, d: &Derived, prefs: &Prefs) -> std::io::Result<()> {
    let mut shown = prefs.fft.shown(&d.harmonics);
    // (beside the power the voltage and the current it is of)
    if prefs.fft.harmonics.level == analysis::Level::Watts
        && let Some((v, i, _)) = d.power_by_order()
    {
        shown = d.harmonics.iter().filter(|(s, _)| *s == v.0 || *s == i.0).collect();
    }
    if shown.is_empty() {
        return Err(std::io::Error::other("no harmonics"));
    }
    let (names, columns) = harmonics_view::columns(d, &shown, husbb::harmonics::ORDERS);
    let comments: Vec<String> = csv_comments(d, prefs.show).into_iter().chain(harmonics_view::summary(d, &shown)).collect();
    Table { names, columns: columns.iter().map(Vec::as_slice).collect() }.write_csv(path, &prefs.csv, &comments)
}

fn save_color_image(img: &egui::ColorImage, crop: Option<Rect>, ppp: f32, brand: Option<&brand::Branding>, card: Option<&Card>, path: &Path) -> Result<(), String> {
    let (rgb, w, h) = crop_rgb(img, crop, ppp, false);
    let rgba: Vec<u8> = rgb.as_chunks::<3>().0.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect();
    let (rgba, w, h) = match brand {
        Some(b) => b.pixels(rgba, w, h, ppp),
        None => (rgba, w, h),
    };
    husbb::chart::save_png(path, &rgba, w, h, card).map_err(|e| e.to_string())
}

impl HusbbApp {
    /// New records: processed, recorded, logged and tested (not while a saved session is shown);
    /// sweeps advanced, a recalled setup sent, remote commands answered. Needs no painting.
    fn process(&mut self, ctx: &egui::Context) {
        // the user's trace names, for everything named this frame (logs included)
        analysis::set_names(&self.prefs.names);
        let shared = self.acq.shared();
        let cfg = self.proc_cfg();
        self.acq.set_refresh_every(self.prefs.pace.refresh_every());
        self.pipe.history_cap = self.prefs.history_cap;
        self.pipe.set_formula(&self.prefs.math_formula);
        session_file::poll(self);
        // new records: process, record, log (not while a saved session is shown)
        let ingest = if self.session.is_some() {
            session_file::analyse(self, ctx);
            None
        } else {
            self.pipe.update(shared.frame.as_ref(), &cfg, &self.prefs.items)
        };
        if let Some(ing) = ingest {
            let d = &ing.derived;
            if let Some(rec) = &mut self.wave_rec {
                let chans: Vec<usize> = (1..=2).filter(|&c| d.frame.acq.trace(c).is_some()).collect();
                let comments = if self.prefs.csv.header { csv_comments(d, [true, true, false]) } else { Vec::new() };
                if let Err(e) = rec.write(&d.frame.acq, &d.frame.settings, &chans, d.cfg.ohms, &comments) {
                    self.wave_rec = None;
                    self.snack = Some(Snack::new(format!("Error: recording stopped: {e}"), None));
                }
            }
            if let Some(log) = &mut self.log {
                // the columns were fixed when the log started: a later change of the table does not shift them
                let values: Vec<Option<f64>> = self.log_items.iter().map(|it| d.value(it)).collect();
                if let Err(e) = log.row(&values) {
                    self.log = None;
                    self.snack = Some(Snack::new(format!("Error: measurement log stopped: {e}"), None));
                }
            }
            if let Some(src) = self.mask.auto.take() {
                let cfg = mask_test::MaskCfg { source: src, ..self.prefs.mask.clone() };
                if let Err(e) = self.mask.create(&cfg, d) {
                    log::error!("mask: {e}");
                }
            } else if self.mask.check(d) == Some(true) && self.prefs.mask.stop_on_fail && self.hold.is_none() {
                self.acq.send(Command::Stop);
                self.hold = Some(Held::Snapshot(Box::new(d.clone())));
                self.snack = Some(Snack::new("Mask test failed: the scope is stopped and the record held".to_string(), None));
            }
            limit_test::on_record(self, ctx, d);
            let tb = d.frame.settings.timebase.max(d.dt);
            if self.view_divs.1 > self.view_divs.0 {
                self.pipe.persist(tb, self.view_divs, self.prefs.persist);
            }
        }
        // a recording or a log with a limit ends by itself
        if let Some(rec) = self.wave_rec.take_if(|r| r.done()) {
            self.snack(format!("Saved {} records to {}", rec.count, rec.dir.display()));
        }
        if let Some(log) = self.log.take_if(|l| l.done()) {
            self.snack(format!("Saved {} rows to {}", log.rows, log.path.display()));
        }
        let scope_ready = self.acq.link() && matches!(shared.status, Status::Connected { .. } | Status::Demo);
        session_file::tick_recording(self, scope_ready && shared.frame.is_some());
        bode::tick(self, &shared, scope_ready);
        if scope_ready
            && shared.frame.is_some()
            && let Some(setup) = self.pending_setup.take()
        {
            for c in setup.commands() {
                self.acq.send(c);
            }
            self.snack("Scope settings from the setup file sent");
        }
        remote_ctl::poll(self, ctx, &shared);
    }
}

impl eframe::App for HusbbApp {
    /// Runs before every frame, and also while the window is minimized or hidden, so that records
    /// are still processed, recorded, logged and tested, and remote commands answered.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process(ctx);
        self.further_starts(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let started = Instant::now();
        self.draw(ui);
        self.perf.frame(started.elapsed(), frame.info().cpu_usage, self.pipe.records);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if !self.ephemeral {
            eframe::set_value(storage, eframe::APP_KEY, &session_file::prefs_to_keep(self));
        }
    }
}

impl HusbbApp {
    /// HUSBB was started again: the window that is there comes to the front and opens the files the
    /// other start was given.
    fn further_starts(&mut self, ctx: &egui::Context) {
        while let Some(r) = self.instance.as_ref().and_then(|i| i.take()) {
            log::info!("started again, with {} files", r.files.len());
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            // (a desktop that does not let a program take the focus marks it in the task bar)
            if !cfg!(windows) {
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
            }
            for path in r.files.clone() {
                session_file::open_any(self, path);
            }
            r.done();
        }
    }

    /// What decides which panels there are around the screen.
    fn panels(&self) -> (ViewMode, bool, bool, bool) {
        (self.prefs.view, self.prefs.dock_visible, self.prefs.bottom_visible, self.prefs.graph_bottom)
    }

    /// The whole window, once per frame.
    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let shared = self.acq.shared();
        self.clean = ctx.cumulative_frame_nr() <= self.picture_until.get();
        self.hover_item = None;
        self.hover_decode = None;
        let title = self.session.as_ref().map_or_else(window_title, |s| format!("{} - {APP_NAME}", s.name));
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for path in dropped {
            session_file::open_any(self, path);
        }
        if self.prefs.persist != Persist::Off && self.hold.is_none() && self.pipe.persistence.dirty {
            let img = self.pipe.persistence.image();
            match &mut self.time.persist_tex {
                Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                None => self.time.persist_tex = Some(ctx.load_texture("persistence", img, egui::TextureOptions::LINEAR)),
            }
        }

        if let Some(back) = self.auto_hold
            && self.pipe.history.len() as i64 > back + 2
        {
            self.auto_hold = None;
            self.browse(-back);
        }
        if let Some((id, msg)) = &shared.notice
            && *id != self.last_notice
        {
            self.last_notice = *id;
            self.snack(msg.clone());
        }
        if let Some((id, bmp)) = &shared.screenshot
            && *id != self.last_shot
        {
            self.last_shot = *id;
            match image::load_from_memory(bmp) {
                Ok(img) => {
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let pixels = rgba.into_raw();
                    let tex = ctx.load_texture("scope_screen", egui::ColorImage::from_rgba_unmultiplied(size, &pixels), egui::TextureOptions::LINEAR);
                    self.scope_shot = Some((tex, pixels, size));
                }
                Err(e) => self.snack(format!("Error: the scope's screen could not be read: {e}")),
            }
        }
        let d = self.displayed();
        // the spectrogram, of the frequencies shown
        if self.prefs.fft.waterfall
            && matches!(self.prefs.view, ViewMode::Split | ViewMode::Fft)
            && let Some((d, nyq)) = d.as_ref().and_then(|d| Some((d, d.spectra.first()?.1.nyquist())))
        {
            let span = self.spec.shown(d, &self.prefs.fft).unwrap_or((0.0, nyq));
            if (self.pipe.waterfall_dirty || self.spec.waterfall.as_ref().is_none_or(|(_, s)| *s != span))
                && let Some(img) = waterfall_image(&self.pipe.waterfall, self.pipe.waterfall_df, span, self.prefs.fft.ref_db)
            {
                self.pipe.waterfall_dirty = false;
                match &mut self.spec.waterfall {
                    Some((t, s)) => {
                        t.set(img, egui::TextureOptions::LINEAR);
                        *s = span;
                    }
                    None => self.spec.waterfall = Some((ctx.load_texture("waterfall", img, egui::TextureOptions::LINEAR), span)),
                }
            }
        }
        let linked = self.acq.link();
        let connected = matches!(shared.status, Status::Connected { .. } | Status::Demo);
        let scope_ready = linked && connected;
        self.keyboard(&ctx, d.as_ref(), scope_ready);

        theme::paint_backdrop(&ctx);
        let t = theme::p();
        let floating = theme::is_floating();
        let gap: i8 = if floating { 8 } else { 0 };
        let panels = self.panels();
        // with no record yet the table is all dashes: the screen's connection help gets the room
        let show_bottom = d.is_some()
            && match self.prefs.view {
                ViewMode::Graphs => self.prefs.graph_bottom,
                ViewMode::Bode | ViewMode::Figure => false,
                _ => self.prefs.bottom_visible,
            };
        // the figure view has its own panel on the right
        let show_dock = self.prefs.dock_visible && self.prefs.view != ViewMode::Figure;
        let right_gap = if show_dock { 0 } else { gap };
        // the window's three buttons reach to its corner
        let own = window::own(self);
        let bar_end: i8 = if floating { 8 } else { 0 };
        egui::Panel::top("toolbar")
            .exact_size(if floating { 60.0 } else { 52.0 })
            .show_separator_line(!floating)
            .frame(theme::pane(
                t.toolbar,
                Margin { left: 14, right: if own { bar_end } else { 14 }, top: 0, bottom: 0 },
                Margin { left: gap, right: gap, top: gap, bottom: 0 },
            ))
            .show(ui, |ui| {
                if own {
                    let bar = ui.max_rect().with_min_x(ui.max_rect().left() - 14.0);
                    window::drag_bar(self, ui, bar);
                }
                self.toolbar(ui, &ctx, &shared, d.as_ref(), scope_ready);
            });
        egui::Panel::bottom("status")
            .exact_size(if floating { 30.0 } else { 26.0 })
            .show_separator_line(!floating)
            .frame(egui::Frame::new().fill(if floating { Color32::TRANSPARENT } else { t.bg }).inner_margin(Margin::symmetric(if floating { 18 } else { 14 }, 0)))
            .show(ui, |ui| {
                self.status_bar(ui, &shared);
            });
        if show_dock {
            let inner = if floating { Margin { left: 10, right: 8, top: 10, bottom: 8 } } else { Margin { left: 16, right: 12, top: 12, bottom: 8 } };
            egui::Panel::right("dock")
                .default_size(340.0)
                .size_range(300.0..=480.0)
                .resizable(true)
                .show_separator_line(!floating)
                .frame(theme::pane(t.panel, inner, Margin { left: gap, right: gap, top: gap, bottom: 0 }))
                .show(ui, |ui| {
                    dock::show(self, ui, &ctx, &shared, d.as_ref(), scope_ready);
                });
        }
        if show_bottom {
            let inner = if floating { Margin { left: 12, right: 12, top: 4, bottom: 6 } } else { Margin { left: 14, right: 14, top: 4, bottom: 6 } };
            // the table gets about a quarter of the window and never more than half of it
            let h = ctx.content_rect().height();
            egui::Panel::bottom("measurements")
                .default_size((h * 0.24).clamp(130.0, 260.0))
                .size_range(110.0..=(h * 0.5).clamp(140.0, 480.0))
                .resizable(true)
                .show_separator_line(!floating)
                .frame(theme::pane(t.panel, inner, Margin { left: gap, right: right_gap, top: gap, bottom: 0 }))
                .show(ui, |ui| {
                    bottom::show(self, ui, d.as_ref());
                });
        }
        egui::CentralPanel::default()
            .frame(theme::pane(t.screen, Margin::ZERO, Margin { left: gap, right: right_gap, top: gap, bottom: if show_bottom { 0 } else { gap } }))
            .show(ui, |ui| {
                self.central(ui, &shared, d.as_ref());
            });

        settings::show(self, &ctx, d.as_ref());
        self.scope_shot_window(&ctx);
        self.help_dialog(&ctx);
        if let Some(mut p) = self.palette.take() {
            let all = palette::entries(self, d.as_ref(), scope_ready, ctx.zoom_factor());
            let mut open = true;
            let act = palette::show(&ctx, &mut p, &all, &mut open);
            if open {
                self.palette = Some(p);
            }
            if let Some(a) = act {
                palette::run(self, &ctx, d.as_ref(), a);
            }
        }
        // Ctrl +/- zoom the whole interface (egui keeps the factor between runs)
        let zoom = ctx.zoom_factor();
        if (zoom - self.last_zoom).abs() > 0.001 {
            // the settings dialog shows the size itself
            if self.last_zoom > 0.0 && !self.settings_open {
                self.snack(format!("Interface at {:.0} % (Ctrl 0: 100 %)", zoom * 100.0));
            }
            self.last_zoom = zoom;
        }
        self.apply_graph_auto(d.as_ref());
        paint_drop_target(&ctx);
        if own {
            window::edges(&ctx);
        }
        // the view was changed while this frame was drawn: with the panels of the view before, it
        // would show for one frame in the wrong place and then jump
        if self.panels() != panels {
            ctx.request_discard("the view changed");
        }

        if let Some((path, at)) = self.auto_shot.clone()
            && Instant::now() >= at
        {
            self.auto_shot = None;
            for kv in std::mem::take(&mut self.graph_auto) {
                let (all, path) = match kv.split_once('=') {
                    Some(("gexport", p)) => (false, p),
                    Some(("gexportall", p)) => (true, p),
                    Some(("savesetup", p)) => {
                        if let Err(e) = setup_file::save(self, Path::new(p)) {
                            log::error!("setup {p}: {e}");
                        }
                        continue;
                    }
                    Some(("savesession", p)) => {
                        if let Err(e) = husbb::session::write(Path::new(p), &session_file::snapshot(self)) {
                            log::error!("session {p}: {e}");
                        }
                        continue;
                    }
                    Some(("decodecsv", p)) => {
                        if let Some(d) = d.as_ref()
                            && let Err(e) = bottom::write_decode_csv(Path::new(p), d)
                        {
                            log::error!("decode export {p}: {e}");
                        }
                        continue;
                    }
                    Some(("figexport", p)) => {
                        if let Err(e) = figure_view::export_auto(self, Path::new(p)) {
                            log::error!("figure export {p}: {e}");
                        }
                        continue;
                    }
                    Some((k @ ("bodepng" | "bodecsv"), p)) => {
                        if let Err(e) = bode::export_to(self, Path::new(p), k == "bodepng") {
                            log::error!("bode export {p}: {e}");
                        }
                        continue;
                    }
                    Some(("screenpng", p)) => {
                        self.save_png(&ctx, PathBuf::from(p), Some(self.screen_rect), false);
                        continue;
                    }
                    _ => continue,
                };
                if let Err(e) = graph::export_to(self, d.as_ref(), Path::new(path), all) {
                    log::error!("graph export {path}: {e}");
                }
            }
            if let Some(pdf) = self.auto_pdf.take()
                && let Some(d) = self.displayed()
            {
                let lines = self.report_lines(&d);
                self.save_pdf(&ctx, pdf, self.screen_rect, lines);
            }
            self.save_png(&ctx, path, None, true);
        }
        ctx.request_repaint_after(self.idle_wait(&shared));
    }

    /// How soon to draw again when nothing new comes: soon while the status bar counts tenths of
    /// a second since the last change, or a sweep or a timed action waits for its moment; once a
    /// second otherwise (the scope stopped or away), for the clocks. Records, input and the
    /// remote control wake the window at once.
    fn idle_wait(&self, shared: &Shared) -> Duration {
        let live = matches!(shared.status, Status::Connected { .. } | Status::Demo);
        let fresh = live && shared.frame.as_ref().is_some_and(|f| f.changed_at.elapsed() < FRESH);
        if fresh || self.bode.running() || self.auto_shot.is_some() { Duration::from_millis(100) } else { Duration::from_secs(1) }
    }
}

/// How long after a change the status bar counts tenths of a second.
const FRESH: Duration = Duration::from_secs(10);

// --- toolbar -------------------------------------------------------------------------------------

impl HusbbApp {
    /// Left: the app and the instrument, then acquisition (run / stop, single, auto) and what to
    /// look at (view, hold). Right: the link, export, panels, help and settings.
    fn toolbar(&mut self, ui: &mut Ui, ctx: &egui::Context, shared: &Shared, d: Option<&Derived>, scope_ready: bool) {
        let t = theme::p();
        // narrower windows (laptops, a docked side panel) drop words before anything overlaps
        let w = ui.available_width();
        let step =
            self.toolbar_fit.step(ui, w, u32::from(self.session.is_some()) | u32::from(self.hold.is_some()) << 1 | u32::from(self.prefs.view == ViewMode::Figure) << 2);
        let compact = step >= 1; // no model name
        let bare = step >= 2; // no "Live link" text
        let tight = step >= 3; // Single, Auto and Hold as icons
        let narrow = step >= 4; // the views in a drop-down
        let tiny = step >= 5; // Export as an icon
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            // files, layout, help and settings
            let menu = app_menu::button(ui, compact);
            if self.open_menu == Some("app") && d.is_some() {
                self.open_menu = None;
                egui::Popup::open_id(ctx, egui::Popup::default_response_id(&menu));
            }
            egui::Popup::menu(&menu).width(260.0).show(|ui| {
                app_menu::menu(self, ui, ctx, d);
            });
            widgets::divider(ui, 24.0);

            let running = d.map(|d| d.frame.acq.header.running);
            let tip = match running {
                Some(true) => "Running - click to stop the DSO2D15 (Space)",
                Some(false) => "Stopped - click to run the DSO2D15 (Space)",
                None => "Run or stop the DSO2D15 (Space)",
            };
            if widgets::run_stop(ui, running, scope_ready).on_hover_text(tip).clicked() {
                self.acq.send(if running.unwrap_or(true) { Command::Stop } else { Command::Run });
            }
            let word = |w: &'static str| if tight { "" } else { w };
            if widgets::button_ex(ui, Some(Icon::Single), word("Single"), scope_ready, false).on_hover_text("Single: one acquisition, then stop (S)").clicked() {
                self.acq.send(Command::Single);
            }
            if widgets::button_ex(ui, Some(Icon::Auto), word("Auto"), scope_ready, false)
                .on_hover_text("Auto setup on the scope (changes every setting; Ctrl+Z puts them back)")
                .clicked()
            {
                undo::autoset(self);
            }
            widgets::divider(ui, 24.0);
            let views = [
                (ViewMode::Time, "Time"),
                (ViewMode::Split, "Time + FFT"),
                (ViewMode::Fft, "FFT"),
                (ViewMode::Xy, "XY"),
                (ViewMode::Graphs, "Graphs"),
                (ViewMode::Bode, "Bode"),
                (ViewMode::Figure, "Figure"),
            ];
            if narrow {
                let mut items: Vec<(ViewMode, String)> = views.iter().map(|(v, l)| (*v, l.to_string())).collect();
                if self.prefs.view == ViewMode::Editor {
                    items.push((ViewMode::Editor, "Wave editor".to_string()));
                }
                widgets::combo(ui, "view_combo", &mut self.prefs.view, 118.0, &items);
            } else {
                widgets::segmented(ui, &mut self.prefs.view, &views);
            }
            ui.add_space(2.0);
            let holding = self.hold.is_some();
            if self.session.is_some() {
                if widgets::button_ex(ui, Some(Icon::Close), if tight { "Close" } else { "Close session" }, true, true)
                    .on_hover_text("Close the session: back to the live scope and the settings from before")
                    .clicked()
                {
                    session_file::close(self);
                }
            } else if widgets::button_ex(ui, Some(if holding { Icon::Play } else { Icon::Pause }), word(if holding { "Resume" } else { "Hold" }), true, holding)
                .on_hover_text(if holding {
                    "Resume: back to the live records (H)"
                } else {
                    "Hold: freeze the screen and browse the last records (H, arrow keys); the scope keeps running"
                })
                .clicked()
            {
                self.toggle_hold();
            }
            let left_end = ui.min_rect().right();

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if window::own(self) {
                    window::buttons(self, ui);
                    ui.add_space(2.0);
                }
                if widgets::icon_button(ui, Icon::Settings, "Settings (Ctrl+,)", t.control_h).clicked() {
                    self.settings_open = true;
                }
                // (the figure view has its own Export)
                if self.prefs.view != ViewMode::Figure {
                    // export: one click to the folder from Settings; the caret opens Save as
                    let (export, caret) = widgets::split_button(ui, Icon::Export, if tiny { "" } else { "Export" });
                    if self.open_menu == Some("export") && d.is_some() {
                        self.open_menu = None;
                        egui::Popup::open_id(ctx, egui::Popup::default_response_id(&caret));
                    }
                    egui::Popup::menu(&caret).width(230.0).show(|ui| {
                        self.save_as_menu(ui, ctx, d);
                    });
                    let export = export.on_hover_text(match &self.prefs.export_dir {
                        Some(dir) => format!("Save the current view to {} (E)", dir.display()),
                        None => "Choose an export folder in Settings first".to_string(),
                    });
                    if export.clicked() {
                        self.export_now(ctx, d);
                    }
                    caret.on_hover_text("Images, the report and the data, one at a time");
                    widgets::divider(ui, 24.0);
                }
                let mut link = self.acq.link();
                if widgets::toggle(ui, &mut link)
                    .on_hover_text("On: read the DSO2D15 continuously (its keys are locked).\nOff: send nothing; the keys unlock after about 5 s.")
                    .changed()
                {
                    self.acq.set_link(link);
                    self.snack(if link { "Live link on" } else { "Live link off - the DSO2D15 keys unlock in about 5 s" });
                }
                let (dot, text) = match &shared.status {
                    Status::Manual { .. } => (t.faint, "Link off"),
                    _ if !self.acq.link() => (t.faint, "Link off"),
                    Status::Connected { .. } | Status::Demo => (t.run, "Live link"),
                    _ => (t.warn, "Live link"),
                };
                if !bare {
                    ui.label(RichText::new(text).size(12.5).color(t.muted));
                }
                let (lr, resp) = ui.allocate_exact_size(vec2(10.0, 20.0), egui::Sense::hover());
                widgets::led(ui.painter(), lr.center(), dot, 3.5);
                resp.on_hover_text(text);
                self.toolbar_fit.measured(ui, step, w, left_end, ui.min_rect().left());
            });
        });
    }

    /// The Export menu: images first, then data; files and settings are in the app menu.
    fn save_as_menu(&mut self, ui: &mut Ui, ctx: &egui::Context, d: Option<&Derived>) {
        let have = d.is_some();
        ui.label(widgets::small_label("Image"));
        if ui
            .add_enabled(have, egui::Button::new("Send to figure"))
            .on_hover_text(
                "A figure for a report of what the view shows (the record, the spectrum, XY, the selected graph or the Bode sweep): title, notes, arrows, cursors and dots; PNG, SVG or PDF",
            )
            .clicked()
        {
            if let Some(d) = d {
                figure_view::run(self, figure_view::Act::FromScreen, Some(d));
            }
            ui.close();
        }
        if figure_view::takes(&self.figure, self.prefs.view) && ui.add_enabled(have, egui::Button::new("Update the figure")).on_hover_text(screen::UPDATE_TIP).clicked() {
            figure_view::run(self, figure_view::Act::Update(figure_view::Fresh::Screen), d);
            ui.close();
        }
        if ui.button("Screen as PNG...").on_hover_text("With the title band, and the signature as set in Settings").clicked() {
            if let Some(path) = rfd::FileDialog::new().set_file_name(file_name("png")).add_filter("PNG", &["png"]).save_file() {
                self.save_png(ctx, path.clone(), Some(self.screen_rect), false);
                self.snack(format!("Saved {}", path.display()));
            }
            ui.close();
        }
        if ui.add_enabled(have, egui::Button::new("Report as PDF...")).on_hover_text("The screen, the settings and the measurements on one page").clicked() {
            if let Some(d) = d
                && let Some(path) = rfd::FileDialog::new().set_file_name(file_name("pdf")).add_filter("PDF", &["pdf"]).save_file()
            {
                let lines = self.report_lines(d);
                self.save_pdf(ctx, path, self.screen_rect, lines);
            }
            ui.close();
        }
        if ui.button("Copy screen").clicked() {
            self.copy_screen(ctx, false);
            ui.close();
        }
        ui.menu_button("More images", |ui| {
            if ui.button("Copy screen, inverted for print").clicked() {
                self.copy_screen(ctx, true);
                ui.close();
            }
            let ready = self.acq.link() && matches!(self.acq.shared().status, Status::Connected { .. } | Status::Demo);
            if ui
                .add_enabled(ready, egui::Button::new("The DSO2D15's own screen..."))
                .on_hover_text("Fetches the scope's LCD as an image (takes a few seconds)")
                .clicked()
            {
                self.acq.send(Command::Screenshot);
                self.snack("Fetching the scope's screen...");
                ui.close();
            }
        });
        ui.separator();
        ui.label(widgets::small_label("Data of the visible traces"));
        // the numbers of a spectrum stand in the menu itself where one is in front
        let spectrum = matches!(self.prefs.view, ViewMode::Fft | ViewMode::Split);
        if spectrum {
            self.spectrum_items(ui, d);
        }
        if ui.add_enabled(have, egui::Button::new("CSV...")).on_hover_text("Separator, decimal mark and digits as set in Settings").clicked() {
            if let Some(d) = d
                && let Some(path) = rfd::FileDialog::new().set_file_name(file_name("csv")).add_filter("CSV", &["csv"]).save_file()
            {
                match write_derived_csv(&path, d, self.prefs.show, &self.prefs.csv) {
                    Ok(()) => self.snack(format!("Saved {}", path.display())),
                    Err(e) => self.snack(format!("Error: {e}")),
                }
            }
            ui.close();
        }
        if ui.add_enabled(have, egui::Button::new("TXT for Excel...")).on_hover_text("Tab-separated").clicked() {
            if let Some(d) = d
                && let Some(path) = rfd::FileDialog::new().set_file_name(file_name("txt")).add_filter("Text", &["txt"]).save_file()
            {
                let fmt = husbb::formats::CsvFormat { sep: husbb::formats::Sep::Tab, ..self.prefs.csv };
                self.report(data_table_in(d, self.prefs.show, &fmt, |t| t.write_csv(&path, &fmt, &csv_comments(d, self.prefs.show))), &path);
            }
            ui.close();
        }
        ui.menu_button("More formats", |ui| {
            if ui.add_enabled(have, egui::Button::new("WAV...")).on_hover_text("32-bit float; full screen height is ±1.0").clicked() {
                if let Some(d) = d
                    && let Some(path) = rfd::FileDialog::new().set_file_name(file_name("wav")).add_filter("WAV", &["wav"]).save_file()
                {
                    match write_wav(&path, &d.frame.acq, &visible_channels(d, self.prefs.show)) {
                        Ok(()) => self.snack(format!("Saved {}", path.display())),
                        Err(e) => self.snack(format!("Error: {e}")),
                    }
                }
                ui.close();
            }
            if ui.add_enabled(have, egui::Button::new("JSON...")).clicked() {
                if let Some(d) = d
                    && let Some(path) = rfd::FileDialog::new().set_file_name(file_name("json")).add_filter("JSON", &["json"]).save_file()
                {
                    let meta = record_meta(d);
                    self.report(data_table(d, self.prefs.show, |t| t.write_json(&path, &meta.iter().map(|(k, v)| (*k, v.clone())).collect::<Vec<_>>())), &path);
                }
                ui.close();
            }
            if ui.add_enabled(have, egui::Button::new("NumPy (.npy)...")).on_hover_text("float64, columns: time, then the visible traces").clicked() {
                if let Some(d) = d
                    && let Some(path) = rfd::FileDialog::new().set_file_name(file_name("npy")).add_filter("NumPy", &["npy"]).save_file()
                {
                    self.report(data_table(d, self.prefs.show, |t| t.write_npy(&path)), &path);
                }
                ui.close();
            }
            if !spectrum {
                self.spectrum_items(ui, d);
            }
        });
        ui.separator();
        if ui.add_enabled(self.prefs.export_dir.is_some(), egui::Button::new("Open export folder")).clicked() {
            if let Some(dir) = &self.prefs.export_dir {
                open_folder(dir);
            }
            ui.close();
        }
        if ui.button("Export settings...").on_hover_text("The folder, what E saves, file names and the CSV format").clicked() {
            self.open_settings(settings::Section::Files);
            ui.close();
        }
    }

    /// The spectrum and the harmonics as numbers.
    fn spectrum_items(&mut self, ui: &mut Ui, d: Option<&Derived>) {
        let have = d.is_some();
        // (worked out now where the view in front does without them)
        let spectrum = ui.add_enabled(have, egui::Button::new("Spectrum as CSV..."));
        if spectrum.on_hover_text("dBV against frequency, of the traces the FFT view shows").clicked() {
            if let Some(d) = d {
                let d = self.with_spectra(d, self.prefs.fft.show);
                if self.prefs.fft.shown(&d.spectra).is_empty() {
                    self.snack("Error: no spectrum: the traces of the FFT view are off");
                } else if let Some(path) = rfd::FileDialog::new().set_file_name(format!("{}_fft.csv", file_stem())).add_filter("CSV", &["csv"]).save_file() {
                    self.report(write_spectrum_csv(&path, &d, &self.prefs), &path);
                }
            }
            ui.close();
        }
        let bars = ui.add_enabled(have, egui::Button::new("Harmonics as CSV..."));
        if bars.on_hover_text("Order, frequency, RMS, percent of the fundamental and phase, up to the 50th").clicked() {
            if let Some(d) = d {
                let d = self.with_harmonics(d, self.prefs.fft.show);
                if self.prefs.fft.shown(&d.harmonics).is_empty() {
                    self.snack(figure_view::NO_HARMONICS);
                } else if let Some(path) = rfd::FileDialog::new().set_file_name(format!("{}_harmonics.csv", file_stem())).add_filter("CSV", &["csv"]).save_file() {
                    self.report(write_harmonics_csv(&path, &d, &self.prefs), &path);
                }
            }
            ui.close();
        }
    }

    fn save_setup_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new().set_file_name(format!("{}_setup.ron", file_stem())).add_filter("HUSBB setup", &["ron"]).save_file() {
            let msg = match setup_file::save(self, &path) {
                Ok(()) => {
                    self.remember(&path);
                    format!("Saved {}", path.display())
                }
                Err(e) => format!("Error: {e}"),
            };
            self.snack(msg);
        }
    }

    fn open_setup_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter("HUSBB setup", &["ron"]).pick_file() {
            match setup_file::read(&path) {
                Ok(f) => {
                    setup_file::apply(self, f);
                    self.remember(&path);
                    self.snack(format!("Setup opened: {}", path.display()));
                }
                Err(e) => self.snack(format!("Error: {e}")),
            }
        }
    }

    fn status_bar(&mut self, ui: &mut Ui, shared: &Shared) {
        let t = theme::p();
        // on Lab's backdrop the text sits on blue: keep it light
        let (ink, muted) = if theme::is_glowing() { (t.ink, t.ink.gamma_multiply(0.62)) } else { (t.ink, t.muted) };
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            let small = |s: String, c: Color32| RichText::new(s).font(theme::mono(11.0)).color(c);
            let (dot, text) = status_text(&shared.status);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                let (lr, _) = ui.allocate_exact_size(vec2(8.0, 16.0), egui::Sense::hover());
                widgets::led(ui.painter(), lr.center(), dot, 3.0);
                ui.label(RichText::new(text).size(11.5).color(ink));
            });
            if matches!(shared.status, Status::Connected { .. } | Status::Demo) {
                let rate = ui.label(small(format!("{:.1} records/s", shared.records_per_s), muted));
                rate.on_hover_text(format!("{} records in the history (H, then the arrow keys)", self.pipe.history.len()));
                // (while they come in there is nothing to tell)
                if let Some(age) = shared.frame.as_ref().map(|f| f.changed_at.elapsed()).filter(|age| *age >= FRESH) {
                    ui.label(small(format!("last change {} s ago", age.as_secs()), muted));
                }
            }
            if let Some((port, n)) = self.remote.listening() {
                let text = if n > 0 { format!("remote :{port}, {n} connected") } else { format!("remote :{port}") };
                ui.label(small(text, if n > 0 { t.run } else { muted })).on_hover_text("Remote control is on (Settings): scripts on this computer can control HUSBB");
            }
            let busy = |ui: &mut Ui, s: String| -> egui::Response {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (lr, _) = ui.allocate_exact_size(vec2(8.0, 16.0), egui::Sense::hover());
                    widgets::led(ui.painter(), lr.center(), t.stop, 3.0);
                    ui.add(egui::Label::new(RichText::new(s).font(theme::mono(11.0)).color(t.stop)).sense(egui::Sense::click()))
                        .on_hover_text("Show it in the Record tab")
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                })
                .inner
            };
            let mut to_record_tab = false;
            if let Some(rec) = &self.wave_rec {
                let of = if rec.limit > 0 { format!(" of {}", rec.limit) } else { String::new() };
                to_record_tab |= busy(ui, format!("Recording {}, {}{of} records", clock(rec.started.elapsed()), rec.count)).clicked();
            }
            if let Some(rec) = &self.stream {
                to_record_tab |= busy(ui, format!("Recording {}, {} records", clock(rec.started.elapsed()), rec.records())).clicked();
            }
            if let Some(log) = &self.log {
                to_record_tab |= busy(ui, format!("Logging {}, {} rows", clock(log.started.elapsed()), log.rows)).clicked();
            }
            if to_record_tab {
                self.prefs.dock = DockTab::Record;
                self.prefs.dock_visible = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if widgets::icon_button(ui, Icon::Github, "github.com/bugragungoz: HUSBB and the author's other projects", 22.0).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(husbb::figure::URL));
                }
                updates::in_status_bar(self, ui, muted);
                if let Some(e) = &shared.last_error {
                    // in what is left of the line, cut short where it is longer
                    ui.add(egui::Label::new(small(e.clone(), t.warn)).truncate());
                }
            });
        });
    }

    /// A short confirmation over the bottom of the screen; one that tells of a change has an
    /// Undo button and stays while the pointer is on it.
    fn paint_snack(&mut self, ui: &mut Ui) {
        let Some(snack) = self.snack.as_ref().filter(|_| !self.clean) else { return };
        let (life, age) = (snack.life(), snack.at.elapsed().as_secs_f32());
        if age > life {
            self.snack = None;
            return;
        }
        let ctx = ui.ctx().clone();
        let t = theme::p();
        let alpha = ((life - age) / 0.3).clamp(0.0, 1.0);
        let undo = snack.undo.clone().filter(|back| match back {
            Back::Last => self.undo.last().is_some(),
            Back::Figure => self.prefs.view == ViewMode::Figure && self.figure.can_undo(),
            Back::NewFigures(_) => true,
        });
        let keys = if matches!(undo, Some(Back::NewFigures(_))) { "The settings new figures had" } else { "Ctrl+Z" };
        let (msg, file) = (snack.msg.clone(), snack.file.clone());
        let mut undo_clicked = false;
        let shown = egui::Area::new(egui::Id::unique("husbb_snack"))
            .order(egui::Order::Middle)
            .movable(false)
            .pivot(egui::Align2::CENTER_CENTER)
            .fixed_pos(self.screen_rect.center_bottom() - vec2(0.0, 64.0))
            .show(&ctx, |ui| {
                ui.multiply_opacity(alpha);
                let shadow = egui::epaint::Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha(110) };
                egui::Frame::new()
                    .fill(t.hover)
                    .stroke(Stroke::new(1.0, t.line_strong))
                    .corner_radius(CornerRadius::same(t.r_field))
                    .inner_margin(Margin::symmetric(16, 9))
                    .shadow(shadow)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 14.0;
                            match msg.strip_prefix("Error: ") {
                                Some(rest) => {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.label(RichText::new("Error").font(FontId::new(12.5, theme::semibold())).color(t.stop));
                                    ui.label(RichText::new(rest).size(12.5).color(t.ink));
                                    ui.spacing_mut().item_spacing.x = 14.0;
                                }
                                None => {
                                    ui.label(RichText::new(msg).size(12.5).color(t.ink));
                                }
                            }
                            if undo.is_some() {
                                let undo =
                                    ui.add(egui::Label::new(RichText::new("Undo").font(FontId::new(12.5, theme::semibold())).color(t.info)).sense(egui::Sense::click()));
                                if undo.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    ui.painter().hline(undo.rect.x_range(), undo.rect.bottom(), Stroke::new(1.0, t.info));
                                }
                                undo_clicked = undo.on_hover_text(keys).clicked();
                            }
                            if let Some(file) = &file {
                                let show = ui.add(
                                    egui::Label::new(RichText::new("Show in folder").font(FontId::new(12.5, theme::semibold())).color(t.info))
                                        .sense(egui::Sense::click()),
                                );
                                if show.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    ui.painter().hline(show.rect.x_range(), show.rect.bottom(), Stroke::new(1.0, t.info));
                                }
                                if show.clicked() {
                                    show_in_folder(file);
                                }
                            }
                        });
                    });
            });
        if let Some(back) = undo.filter(|_| undo_clicked) {
            self.snack = None;
            match back {
                Back::Last => undo::undo(self),
                Back::Figure => self.figure.undo(),
                Back::NewFigures(had) => self.prefs.figure = *had,
            }
        } else if shown.response.contains_pointer() {
            // stays while the pointer is on it
            if let Some(s) = &mut self.snack {
                s.at = Instant::now() - Duration::from_secs(1);
            }
        }
        let left = life - age;
        ctx.request_repaint_after(Duration::from_secs_f32(if left > 0.3 { left - 0.3 } else { 0.03 }));
    }
}

/// What "Statistics per cycle" does.
const CYCLES_TIP: &str = "Per cycle: period, frequency, widths, duty, rise and fall count every cycle of each record, so min, max and σ show the jitter from cycle to cycle. Per record: one value (the mean over the cycles) per record.";

/// The confirmation of a trace moved on the screen: centred by a double-click, else dragged.
fn moved(name: &str, div: f64) -> String {
    if div == 0.0 { format!("{name} centred") } else { format!("{name} moved") }
}

pub fn window_title() -> String {
    format!("{APP_NAME} - Hantek {MODEL} USB Bridge")
}

/// While files are dragged over the window: what dropping them does.
fn paint_drop_target(ctx: &egui::Context) {
    if ctx.input(|i| i.raw.hovered_files.is_empty()) {
        return;
    }
    let t = theme::p();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("husbb_drop")));
    let r = ctx.content_rect();
    painter.rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(150));
    let inner = r.shrink(24.0);
    painter.rect_stroke(inner, CornerRadius::same(t.r_field), Stroke::new(2.0, t.info), egui::StrokeKind::Inside);
    painter.text(
        inner.center(),
        egui::Align2::CENTER_CENTER,
        "Drop a session (.husbb) or a setup (.ron) to open it",
        FontId::new(20.0, theme::semibold()),
        Color32::WHITE,
    );
}

fn status_text(status: &Status) -> (Color32, String) {
    match status {
        Status::Starting => (theme::p().muted, "Starting...".into()),
        Status::NoVisa(e) => (theme::p().stop, format!("Error: no VISA library ({e})")),
        Status::Searching => (theme::p().warn, format!("Searching for the {MODEL}...")),
        Status::Connecting => (theme::p().warn, format!("Connecting to the {MODEL}...")),
        Status::Connected { idn, resource } => {
            let fw = idn.split(',').nth(3).unwrap_or("").trim().to_string();
            let short = resource.split("::").next().unwrap_or("USB");
            (theme::p().run, format!("{MODEL}  fw {fw}  {short}"))
        }
        Status::Lost(_) => (theme::p().stop, "Error: disconnected - re-plug the USB cable".into()),
        Status::Manual { .. } => match status.panel_unlock_in() {
            Some(left) if !left.is_zero() => (theme::p().info, format!("Link off - scope keys free in {} s", left.as_secs() + 1)),
            _ => (theme::p().info, "Link off - scope keys free".into()),
        },
        Status::Demo => (theme::p().info, format!("Demo - simulated {MODEL}")),
    }
}

// --- central area -----------------------------------------------------------------------------

impl HusbbApp {
    fn central(&mut self, ui: &mut Ui, shared: &Shared, d: Option<&Derived>) {
        let full = ui.max_rect();
        // the history bar takes the bottom of the screen area while on hold
        let hist_h = if self.hold.is_some() { 52.0 } else { 0.0 };
        let screen_area = Rect::from_min_max(full.min, full.max - vec2(0.0, hist_h));
        if self.prefs.view == ViewMode::Bode {
            let ready = self.acq.link() && matches!(shared.status, Status::Connected { .. } | Status::Demo);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(full));
            self.screen_rect = bode::view(self, &mut child, shared, ready);
            self.paint_snack(ui);
            return;
        }
        if self.prefs.view == ViewMode::Figure {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(full));
            self.screen_rect = figure_view::show(self, &mut child, full, d);
            self.paint_snack(ui);
            return;
        }
        let Some(d) = d else {
            // no record yet: how far the connection got and what to try
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(screen_area));
            self.screen_rect = connect::show(self, &mut child, shared);
            self.paint_snack(ui);
            return;
        };
        let mut left_tags: Vec<(String, Color32)> = Vec::new();
        if d.averaged > 0 {
            left_tags.push((format!("Average {}/{}", d.averaged, self.prefs.avg_n), theme::p().ink));
        }
        if self.prefs.mode == AcqMode::Envelope && !d.raw {
            left_tags.push(("Envelope".into(), theme::p().ink));
        }
        if self.prefs.persist != Persist::Off {
            left_tags.push((format!("Persistence {}", self.prefs.persist.label()), theme::p().ink));
        }
        if let Some(pos) = self.history_position() {
            let what = if self.session.is_some() { "Session" } else { "Held" };
            let (first, all) = self.numbering();
            left_tags.push((format!("{what} {}/{all}", first + pos as u64 + 1), theme::p().info));
        } else if self.hold.is_some() {
            left_tags.push(("Held".into(), theme::p().info));
        }
        if let Some((text, failed)) = self.mask.tag() {
            left_tags.push((text, if failed { theme::p().stop } else { theme::p().run }));
        }
        if let Some((text, failed)) = self.limits.tag(&self.prefs.limits, &self.prefs.items) {
            left_tags.push((text, if failed { theme::p().stop } else { theme::p().run }));
        }
        if self.acq.is_demo() && self.session.is_none() {
            left_tags.push(("Demo".into(), theme::p().info));
        }
        // (the line under the traces has the rate and the points; XY is without one)
        let mut right_tags = if theme::hantek_screen() || self.prefs.view != ViewMode::Xy {
            Vec::new()
        } else {
            vec![(format!("{}  {} pts", si(1.0 / d.dt, "Sa/s"), d.points()), theme::p().muted)]
        };
        if let Some((a, b)) = self.time.zoom.window {
            let full_span = d.dt * d.points().saturating_sub(1) as f64;
            right_tags.insert(0, (format!("Zoom {:.1}x", full_span / (b - a)), theme::p().info));
        }
        // the harmonic pointed at under the traces: they are drawn as the harmonics up to it give
        // them
        let upto = (self.prefs.view == ViewMode::Split && self.prefs.fft.harmonics.on)
            .then(|| self.spec.pointed.filter(|_| !self.clean).or(self.spec.kept))
            .flatten()
            .filter(|k| d.harmonics.iter().any(|(_, h)| *k <= h.lines.len()));
        if let Some(k) = upto {
            right_tags.insert(0, (if k == 1 { "H1".to_string() } else { format!("H1 to H{k}") }, theme::p().ink));
        }
        let scope_ready = self.acq.link() && matches!(shared.status, Status::Connected { .. } | Status::Demo);
        let live = self.hold.is_none() && self.session.is_none();
        let tags = || Tags {
            last: live && !scope_ready,
            running: Some(d.frame.acq.header.running),
            triggered: d.frame.acq.header.triggered,
            left: left_tags.clone(),
            right: right_tags.clone(),
        };
        let overlay: Vec<(String, String, Color32)> =
            if self.prefs.overlay { self.prefs.items.iter().map(|it| (it.label(), format_value(d.value(it), d.unit_of(it)), it.color())).collect() } else { Vec::new() };
        let edge = controls::current_word(husbb::props::Prop::TrigMode, &shared.props).is_none_or(|m| m == "EDGE");
        let gate_span = self.gate_span();
        // where the measurement under the pointer in the table or the screen's menu (or the
        // selected one) is taken
        let marked = self.hover_item.or(self.time.menu_hover).or(self.selected.filter(|it| self.prefs.items.contains(it)));
        let marks = marked.map(|it| {
            let full = (d.time(0.0), d.time(d.points().saturating_sub(1) as f64));
            (meas_marks::marks(d, &it, self.time.zoom.window.unwrap_or(full)), it.color())
        });
        let [update_figure, update_spectrum] = [ViewMode::Time, ViewMode::Fft].map(|of| figure_view::takes(&self.figure, of));
        let (hover, clean) = (!self.ephemeral && !self.clean, self.clean);
        let time_input = |footer: bool| TimeInput {
            d,
            show: self.prefs.show,
            refs: &self.refs,
            tags: tags(),
            overlay: &overlay,
            interp: self.prefs.interp,
            dots: self.prefs.dots,
            histogram: self.prefs.histogram,
            strip: self.prefs.strip,
            persistence: self.prefs.persist != Persist::Off,
            axis: self.prefs.axis,
            footer,
            hover,
            decoded: &d.decoded,
            mask: self.mask.mask.as_ref().map(|(m, src)| screen::MaskOverlay { mask: m, source: *src, failures: self.mask.failures(d.frame.seq) }),
            scope_edit: scope_ready && live,
            math_edit: live,
            edge,
            held: self.hold.is_some(),
            items: &self.prefs.items,
            gate: self.prefs.gate,
            gate_span,
            marks: marks.as_ref().map(|(m, c)| (m, *c)),
            highlight: self.hover_decode.or(self.decode_sel),
            update_figure,
            upto,
        };
        let mut screen_action = None;
        match self.prefs.view {
            ViewMode::Time => {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(screen_area));
                let input = time_input(true);
                let out = screen::show_time(&mut child, &input, &mut self.time);
                self.screen_rect = out.rect;
                self.view_divs = out.view_divs;
                screen_action = out.action;
            }
            ViewMode::Split => {
                let split = screen_area.top() + screen_area.height() * 0.56;
                let top = Rect::from_min_max(screen_area.min, pos2(screen_area.right(), split));
                let bottom = Rect::from_min_max(pos2(screen_area.left(), split + 1.0), screen_area.max);
                let mut c1 = ui.new_child(egui::UiBuilder::new().max_rect(top));
                let input = time_input(true);
                let out = screen::show_time(&mut c1, &input, &mut self.time);
                self.view_divs = out.view_divs;
                screen_action = out.action;
                ui.painter().line_segment([pos2(top.left(), split), pos2(top.right(), split)], Stroke::new(1.0, theme::p().line));
                let mut c2 = ui.new_child(egui::UiBuilder::new().max_rect(bottom));
                let with = spectrum_view::Extras { left_tags: &[], strip: self.prefs.strip, hover, update_figure: update_spectrum, clean };
                let (r2, spec_action) = spectrum_view::show(&mut c2, d, &mut self.prefs.fft, &mut self.spec, &with);
                screen_action = screen_action.or(spec_action);
                self.screen_rect = out.rect.union(r2);
            }
            ViewMode::Fft => {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(screen_area));
                let with = spectrum_view::Extras { left_tags: &left_tags, strip: self.prefs.strip, hover, update_figure: update_spectrum, clean };
                let (r, spec_action) = spectrum_view::show(&mut child, d, &mut self.prefs.fft, &mut self.spec, &with);
                self.screen_rect = r;
                screen_action = spec_action;
            }
            ViewMode::Graphs => {
                self.screen_rect = graph::show(self, ui, screen_area, Some(d));
            }
            ViewMode::Editor => {
                let ready = self.acq.link() && matches!(shared.status, Status::Connected { .. } | Status::Demo);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(screen_area));
                self.screen_rect = generator::editor_view(self, &mut child, Some(d), ready);
            }
            // drawn before the record check above
            ViewMode::Bode | ViewMode::Figure => {}
            ViewMode::Xy => {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(screen_area));
                let mut readout = Vec::new();
                let (n1, n2) = (Source::Ch1.display(), Source::Ch2.display());
                if let Some(ph) = d.pair.phase {
                    readout.push((format!("Phase {n1}→{n2}  {ph:.1}°"), theme::p().ink));
                }
                if let (Some(a), Some(b)) = (d.meas.get(&Source::Ch1).and_then(|m| m.freq), d.meas.get(&Source::Ch2).and_then(|m| m.freq)) {
                    readout.push((format!("f {n1} {}   f {n2} {}", si(a, "Hz"), si(b, "Hz")), theme::p().muted));
                }
                self.screen_rect = screen::show_xy(&mut child, d, tags(), &readout);
            }
        }
        if let Some(a) = screen_action {
            let ctx = ui.ctx().clone();
            self.screen_action(&ctx, shared, d, a);
        }
        if !self.prefs.tips_seen && matches!(self.prefs.view, ViewMode::Time | ViewMode::Split) {
            let ctx = ui.ctx().clone();
            connect::first_run_tips(self, &ctx, self.screen_rect);
        }
        if self.hold.is_none() {
            self.timeline.clear();
        } else {
            let bar = Rect::from_min_max(pos2(full.left(), full.bottom() - hist_h), full.max);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(12.0, 5.0))).layout(Layout::left_to_right(Align::Center)));
            self.history_bar(&mut child, bar);
        }
        self.paint_snack(ui);
    }

    /// Carries out what was done on the scope screen: a dragged marker or the right-click menu.
    fn screen_action(&mut self, ctx: &egui::Context, shared: &Shared, d: &Derived, a: ScreenAction) {
        use husbb::props::{Prop, Value};
        match a {
            ScreenAction::Offset(Source::Math, div) => {
                if let Some((vdiv, _)) = self.pipe.math_scale {
                    let before = undo::Change::Math(self.pipe.math_scale, self.pipe.math_auto);
                    self.pipe.math_scale = Some((vdiv, div));
                    self.pipe.math_auto = false;
                    let name = Source::Math.display();
                    undo::record(self, moved(&name, div), format!("the {name} position"), before);
                }
            }
            ScreenAction::Offset(src, div) => {
                if let Some(t) = d.trace(src) {
                    let ch = src.index() + 1;
                    let before = undo::Change::Scope(vec![Command::ChannelOffset(ch, t.offset_div * t.vdiv * t.per_unit)]);
                    self.acq.send(Command::ChannelOffset(ch, div * t.vdiv * t.per_unit));
                    let name = src.display();
                    undo::record(self, moved(&name, div), format!("the {name} position"), before);
                }
            }
            ScreenAction::TriggerLevel(v) => {
                let before = undo::Change::Scope(vec![Command::TriggerLevel(d.frame.settings.trigger_level)]);
                self.acq.send(Command::TriggerLevel(v));
                undo::record(self, "Trigger level moved", "the trigger level", before);
            }
            ScreenAction::TriggerMid => {
                let src = if d.frame.settings.trigger_source == 2 { Source::Ch2 } else { Source::Ch1 };
                match d.meas.get(&src).map(|m| (m.vtop + m.vbase) / 2.0).filter(|v| v.is_finite()) {
                    Some(mid) => {
                        let before = undo::Change::Scope(vec![Command::TriggerLevel(d.frame.settings.trigger_level)]);
                        self.acq.send(Command::TriggerLevel(mid * d.trace(src).map_or(1.0, |t| t.per_unit)));
                        undo::record(
                            self,
                            format!("Trigger level {} (middle of {})", si(mid, d.trace(src).map_or("V", |t| t.unit)), src.display()),
                            "the trigger level",
                            before,
                        );
                    }
                    None => self.snack(format!("{} has no signal to put the trigger level in the middle of.", src.display())),
                }
            }
            ScreenAction::ShiftTrigger(_) | ScreenAction::CenterTrigger => {
                let pos = shared.props.get(&Prop::TbPosition).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0);
                // a later position shows more of what follows the trigger: the trigger point moves left
                let new = if let ScreenAction::ShiftTrigger(dt) = a { pos - dt } else { 0.0 };
                if new != pos {
                    let before = undo::Change::Scope(vec![Command::Set(Prop::TbPosition, Value::Num(pos))]);
                    self.acq.send(Command::Set(Prop::TbPosition, Value::Num(new)));
                    let msg = if new == 0.0 { "Trigger point centred" } else { "Trigger point moved" };
                    undo::record(self, msg, "the trigger position", before);
                }
            }
            ScreenAction::Measure(kind, src) => {
                let it = MeasItem::new(kind, src);
                let before = undo::items(self);
                let added = !self.prefs.items.contains(&it);
                if added {
                    self.prefs.items.push(it);
                }
                self.selected = Some(it);
                self.prefs.bottom_visible = true;
                let name = format!("{} of {}", kind.name(), it.source_label());
                if added {
                    undo::record(self, format!("Measuring {name}"), format!("adding {name}"), before);
                } else {
                    self.snack(format!("Already measuring {name}"));
                }
            }
            ScreenAction::ClearMarkers => undo::clear_markers(self),
            ScreenAction::Gate(gate) => self.set_gate(gate),
            ScreenAction::MarkerRemoved(n, m) => {
                let mut before = self.time.markers.clone();
                before.insert(n.min(before.len()), m);
                undo::record(self, "Marker removed", "removing the marker", undo::Change::Markers(before));
            }
            ScreenAction::Hold => self.toggle_hold(),
            ScreenAction::Copy => self.copy_screen(ctx, false),
            ScreenAction::CopyHarmonics => {
                let orders = self.prefs.fft.harmonics.orders;
                match clipboard_text(harmonics_view::as_text(d, &self.prefs.fft.shown(&d.harmonics), orders)) {
                    Ok(()) => self.snack(format!("Copied the harmonics up to the {orders}th: paste into a spreadsheet or a document")),
                    Err(e) => self.snack(format!("Error: clipboard: {e}")),
                }
            }
            ScreenAction::Export => self.export_now(ctx, Some(d)),
            ScreenAction::Autoset => undo::autoset(self),
            ScreenAction::AreaMarked => {
                // what was marked is what is worked on: the screen stands still meanwhile
                if self.hold.is_none() {
                    self.hold = Some(Held::Snapshot(Box::new(d.clone())));
                    if let Some(a) = &mut self.time.area {
                        a.holds = true;
                    }
                }
            }
            ScreenAction::AreaToFigure => {
                if let Some(a) = self.time.area {
                    figure_view::run(self, figure_view::Act::FromArea(a), Some(d));
                }
                self.leave_area();
            }
            ScreenAction::AreaZoom => {
                if let Some(a) = &self.time.area {
                    self.time.zoom.window = Some(a.t);
                }
                self.leave_area();
            }
            ScreenAction::AreaMeasure => {
                if let Some(a) = self.time.area.take() {
                    self.time.cursors.mode = screen::CursorMode::Track;
                    self.time.cursors.t = [a.t.0, a.t.1];
                    self.set_gate(analysis::Gate::Cursors);
                }
            }
            ScreenAction::AreaCsv => {
                if let Some(a) = &self.time.area {
                    let r = self.save_area_csv(d, a.t);
                    match r {
                        Ok(Some(path)) => self.snack(format!("Saved {}", path.display())),
                        Ok(None) => {}
                        Err(e) => self.snack(format!("Error: {e}")),
                    }
                }
                self.leave_area();
            }
            ScreenAction::AreaClose => self.leave_area(),
            ScreenAction::ToFigure => figure_view::run(self, figure_view::Act::FromScreen, Some(d)),
            ScreenAction::SpectrumToFigure => {
                let act = if self.prefs.fft.harmonics.on { figure_view::Act::FromHarmonics } else { figure_view::Act::FromSpectrum };
                figure_view::run(self, act, Some(d));
            }
            ScreenAction::UpdateFigure => figure_view::run(self, figure_view::Act::Update(figure_view::Fresh::Screen), Some(d)),
        }
    }

    /// The part of the record from `t.0` to `t.1` as a CSV file.
    fn save_area_csv(&self, d: &Derived, t: (f64, f64)) -> std::io::Result<Option<PathBuf>> {
        let mut dialog = rfd::FileDialog::new().set_file_name(format!("{}_part.csv", file_stem())).add_filter("CSV", &["csv"]);
        if let Some(dir) = &self.prefs.export_dir {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.save_file() else { return Ok(None) };
        write_part_csv(&path, d, self.prefs.show, &self.prefs.csv, t)?;
        Ok(Some(path))
    }

    fn history_bar(&mut self, ui: &mut Ui, bar: Rect) {
        ui.painter().rect_filled(bar, CornerRadius::ZERO, theme::p().bg);
        ui.painter().line_segment([bar.left_top(), bar.right_top()], Stroke::new(1.0, theme::p().line));
        let n = self.pipe.history.len();
        if widgets::icon_button(ui, Icon::Left, "Older record (Left arrow)", 24.0).clicked() {
            self.browse(-1);
        }
        if widgets::icon_button(ui, Icon::Right, "Newer record (Right arrow)", 24.0).clicked() {
            self.browse(1);
        }
        let pos = self.history_position();
        if n > 1 {
            // room for the text on the right (a session's time has the date)
            let width = (ui.available_width() - if self.session.is_some() { 350.0 } else { 260.0 }).max(120.0);
            let part = self.session.as_ref().and_then(|s| s.part.as_ref());
            let (first, all) = self.numbering();
            let of = part.map(|p| p.of.clone());
            let units = self.prefs.sensors.map(|s| (s.divisor().map_or(1.0, |r| 1.0 / r), s.unit()));
            let history = &self.pipe.history;
            let describe = |k: u64| {
                let at = k.checked_sub(first).and_then(|i| history.get(i as usize)).map(|s| s.at).or_else(|| of.as_ref().and_then(|of| of.time_of(k)));
                at.map(|t| t.format("%H:%M:%S%.3f").to_string()).unwrap_or_default()
            };
            let records = timeline::Records { loaded: &mut history.iter(), first, all, at: pos.map(|i| first + i as u64), recording: of.clone() };
            if let Some(k) = self.timeline.show(ui, width, records, units, describe) {
                session_file::go_to(self, k);
            }
        }
        let text = match pos {
            Some(i) => {
                let at = self.pipe.history[i].at.format(if self.session.is_some() { "%Y-%m-%d %H:%M:%S%.3f" } else { "%H:%M:%S%.3f" });
                let (first, all) = self.numbering();
                format!("record {} of {all}   {at}", first + i as u64 + 1)
            }
            None => "held view".into(),
        };
        ui.label(RichText::new(text).font(theme::mono(11.5)).color(theme::p().ink));
    }
}

impl HusbbApp {
    /// E in the graph view: the selected graph as PNG into the export folder.
    fn export_graph_now(&mut self, d: Option<&Derived>) {
        match self.prefs.export_dir.clone() {
            Some(dir) => {
                let path = dir.join(graph::default_name(self, "png"));
                match graph::export_to(self, d, &path, false) {
                    Ok(()) => self.snack(format!("Saved {}", path.display())),
                    Err(e) => self.snack(format!("Error: {e}")),
                }
            }
            None => self.graph.open_export(),
        }
    }

    /// Automation of the graph view: `snap=N` stores a snapshot after N records, `markers=a,b`
    /// and `note=text@x,y` place markers and a note (fractions of the first graph's ranges).
    fn apply_graph_auto(&mut self, d: Option<&Derived>) {
        if self.graph_auto.is_empty() {
            return;
        }
        let Some(d) = d else { return };
        let records = self.pipe.records;
        let mut keep = Vec::new();
        let frac = |r: (f64, f64), f: f64| r.0 + f * (r.1 - r.0);
        for kv in std::mem::take(&mut self.graph_auto) {
            let Some((k, v)) = kv.split_once('=') else { continue };
            match k {
                "snap" if records >= v.parse().unwrap_or(1) => {
                    self.graph.capture(d, self.prefs.fft.window);
                }
                "markers" if records >= 4 => {
                    let view = &mut self.graph.views[0];
                    let f: Vec<f64> = v.split(',').filter_map(|x| x.parse().ok()).collect();
                    for (k, f) in f.iter().take(2).enumerate() {
                        view.markers[k] = Some(frac(view.shown.0, *f));
                    }
                }
                // a finished Bode sweep, or after a few records what the view shows
                "figure" if v == "bode" && self.bode.done() => figure_view::run(self, figure_view::Act::FromBode, Some(d)),
                "figure" if v == "phasors" && records >= 4 => figure_view::run(self, figure_view::Act::FromPhasors, Some(d)),
                "figure" if v != "bode" && v != "phasors" && records >= v.parse().unwrap_or(4) => {
                    figure_view::run(self, figure_view::Act::FromScreen, Some(d));
                }
                "record" if records >= 2 => dock::start_recording(self),
                "measlog" if records >= 2 => dock::start_log(self, Some(d)),
                "figdemo" if self.figure.fig.is_some() => figure_view::demo(&mut self.figure),
                "figstyle" if let Some(fig) = &mut self.figure.fig => fig.set_style(if v == "plot" { husbb::figure::Style::Plot } else { husbb::figure::Style::Scope }),
                "figtitle" if self.figure.fig.is_some() => figure_view::title_auto(&mut self.figure, v),
                "figrow" if self.figure.fig.is_some() => figure_view::row_auto(&mut self.figure, v),
                "figpanel" if self.figure.fig.is_some() => figure_view::sheet_auto(self, v),
                "figtake" if self.figure.fig.is_some() => figure_view::take_auto(&mut self.figure, v),
                "figsel" if self.figure.fig.is_some() => figure_view::select_auto(&mut self.figure, v),
                "figtrace" if self.figure.fig.is_some() => figure_view::style_auto(&mut self.figure, v),
                "fignote" if self.figure.fig.is_some() => figure_view::note_auto(&mut self.figure, v, self.prefs.theme),
                "figcursors" if self.figure.fig.is_some() => figure_view::cursors_auto(&mut self.figure, v),
                "figfit" if self.figure.fig.is_some() => figure_view::curve_auto(self, v),
                "figadd" if self.figure.fig.is_some() => figure_view::add_path(self, Path::new(v)),
                // after so many records from where the figure has its data, or a file's data at once
                "figupdate" if self.figure.fig.is_some() && v.parse().map_or(true, |n| records >= n) => match v.parse::<u64>() {
                    Ok(_) => figure_view::run(self, figure_view::Act::Update(figure_view::Fresh::Again), Some(d)),
                    Err(_) => figure_view::update_from(self, Path::new(v)),
                },
                "figaddscreen" if self.figure.fig.is_some() && records >= v.parse().unwrap_or(8) => {
                    figure_view::run(self, figure_view::Act::AddScreen, Some(d));
                }
                "note" if records >= 4 => {
                    if let Some((text, at)) = v.split_once('@')
                        && let Some((fx, fy)) = at.split_once(',')
                        && let (Ok(fx), Ok(fy)) = (fx.parse::<f64>(), fy.parse::<f64>())
                    {
                        let view = &mut self.graph.views[0];
                        let note = husbb::chart::Note { x: frac(view.shown.0, fx), y: frac(view.shown.1, fy), text: text.to_string() };
                        view.notes.push(note);
                    }
                }
                _ => keep.push(kv),
            }
        }
        self.graph_auto = keep;
    }

    fn help_dialog(&mut self, ctx: &egui::Context) {
        if !self.help_open {
            self.help_page = None;
            return;
        }
        let frame = theme::dialog(22);
        let mut done = false;
        let resp = egui::Modal::new(egui::Id::unique("husbb_help")).frame(frame).show(ctx, |ui| {
            ui.set_width(880.0);
            ui.label(RichText::new("Keys and mouse").font(FontId::new(15.0, theme::semibold())));
            ui.add_space(6.0);
            let of_view = match self.prefs.view {
                ViewMode::Graphs | ViewMode::Bode => HelpPage::Graphs,
                ViewMode::Figure => HelpPage::Figure,
                _ => HelpPage::Scope,
            };
            let page = self.help_page.get_or_insert(of_view);
            widgets::segmented(ui, page, &[(HelpPage::Scope, "Scope"), (HelpPage::Graphs, "Graphs"), (HelpPage::Figure, "Figure")]);
            let page = *page;
            ui.add_space(8.0);
            let groups: [(&str, &[(&str, &str)]); 9] = [
                (
                    "Scope",
                    &[
                        ("Space", "Run / Stop"),
                        ("S", "Single acquisition"),
                        ("H", "Hold the screen; ← → browse the history"),
                        ("Esc", "Back to live; unselect the measurement; reset the zoom"),
                        ("Ctrl+Z", "Undo a screen drag, auto setup, a row or marker change"),
                    ],
                ),
                (
                    "Window",
                    &[
                        ("F", "Next view: Time, FFT, XY, Graphs, Bode"),
                        ("E", "Export (Graphs: the selected graph as PNG)"),
                        ("Ctrl+K", "Find a command by name"),
                        ("Ctrl+O", "Open a session, setup, figure or CSV"),
                        ("Ctrl+,", "Settings"),
                        ("Ctrl + / - / 0", "Interface larger, smaller, 100 %"),
                        ("F11", "Full screen"),
                        ("F1", "This list"),
                    ],
                ),
                (
                    "Spectrum and harmonics",
                    &[
                        ("Wheel, drag", "Zoom at the pointer, move along"),
                        ("Shift + wheel", "Move the dB scale"),
                        ("Double-click", "Whole scale again; the other span"),
                        ("Wheel over bars", "Look closer at small harmonics"),
                        ("Click a bar", "Keep its sum drawn over the traces (Time + FFT)"),
                    ],
                ),
                (
                    "Mouse on the scope screen",
                    &[
                        ("Wheel", "Zoom into the record at the pointer"),
                        ("Drag", "Mark a part: figure, zoom, measure, CSV"),
                        ("Drag while zoomed", "Move along (Shift: mark a part)"),
                        ("Strip at the top", "The whole record: drag the frame or its ends"),
                        ("Drag 1, 2 or M", "Move the trace (double-click: centre)"),
                        ("Drag T", "Trigger level (double-click: middle of signal)"),
                        ("Drag ▼ at the top", "Trigger position (double-click: centre)"),
                        ("Double-click", "Marker on the nearest trace"),
                        ("Right-click", "Menu: measure, cursors, hold, copy, export"),
                        ("Right-click a marker", "Remove it"),
                        ("Double-click the axes", "Whole record again"),
                        ("Drag a cursor", "Move it (cursors on in the side panel)"),
                    ],
                ),
                (
                    "Measurements and decode list",
                    &[
                        ("Point at a row", "The screen shows where the value is taken"),
                        ("Click a row", "Keep the marks shown (Esc: unselect)"),
                        ("Double-click a row", "Its trend"),
                        ("Drag a row", "Move it in the table"),
                        ("Delete", "Remove the selected measurement"),
                        ("Click a decoded item", "Hold the record and zoom to the item"),
                    ],
                ),
                (
                    "Graphs",
                    &[
                        ("V  Z  M  N", "Tools: inspect, zoom box, markers A/B, note"),
                        ("A", "Fit every graph to its data"),
                        ("Backspace", "Undo the last zoom"),
                        ("Delete", "Clear the markers and notes"),
                        ("C", "Store the traces as a snapshot"),
                    ],
                ),
                (
                    "Mouse in a graph",
                    &[
                        ("Wheel", "Zoom the x axis at the pointer"),
                        ("Shift + wheel", "Zoom the y axis"),
                        ("Ctrl + wheel", "Zoom both axes"),
                        ("Drag", "Pan; a zoom box or a marker with their tools"),
                        ("Middle or right drag", "Pan with any tool"),
                        ("Double-click", "Fit to the data (inspect and zoom tools)"),
                        ("Right-click", "Menu: log axes, clear, export, copy, CSV"),
                    ],
                ),
                (
                    "Tools of the figure",
                    &[
                        ("V  Z", "Select and move; zoom box"),
                        ("T A L R O H", "Text, arrow, line, box, ellipse, highlight"),
                        ("X  Y  D", "Time cursor, level cursor, tracking dot"),
                        ("M  I", "Measuring arrow, magnified detail"),
                        ("C", "Curves: fit one to a trace, or draw a theory"),
                        ("Arrows", "Move the selection (Shift: further)"),
                        ("Ctrl+D  Delete", "Duplicate or delete the selection"),
                        ("Ctrl+Z  Ctrl+Y", "Undo, redo"),
                    ],
                ),
                (
                    "The page",
                    &[
                        ("Wheel, right drag", "Zoom at the pointer, pan"),
                        ("F", "The whole record again"),
                        ("U", "Update: new data, its words and looks stay"),
                        ("B", "Black and white, for print"),
                        ("E", "Save the figure as PNG"),
                        ("Ctrl+C", "Copy the figure"),
                        ("Ctrl+S", "Save the figure (.husbbfig)"),
                    ],
                ),
            ];
            // the groups of each page in two columns
            let (left, right) = match page {
                HelpPage::Scope => (&groups[..3], &groups[3..5]),
                HelpPage::Graphs => (&groups[5..6], &groups[6..7]),
                HelpPage::Figure => (&groups[7..8], &groups[8..]),
            };
            let max_h = (ctx.content_rect().height() - 150.0).max(160.0);
            egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                ui.columns(2, |cols| {
                    for (col, part) in cols.iter_mut().zip([left, right]) {
                        help_list(col, part);
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.hyperlink_to(RichText::new("User manual").size(12.5), MANUAL_URL).on_hover_text("Every panel and task, step by step (opens in the browser)");
                ui.label(RichText::new("·").color(theme::p().faint));
                ui.hyperlink_to(RichText::new("Kullanım kılavuzu (Türkçe)").size(12.5), MANUAL_TR_URL);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::button(ui, None, "Close").clicked() {
                        done = true;
                    }
                });
            });
        });
        if done || resp.should_close() {
            self.help_open = false;
        }
    }

    fn report(&mut self, r: std::io::Result<()>, path: &Path) {
        match r {
            Ok(()) => self.snack(format!("Saved {}", path.display())),
            Err(e) => self.snack(format!("Error: {e}")),
        }
    }

    /// Settings and measurements of the record, for the PDF report.
    fn report_lines(&self, d: &Derived) -> Vec<String> {
        let mut lines = Vec::new();
        let s = &d.frame.settings;
        lines.push(format!("{}   {} Sa/s, {} points, {}/div", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), si(1.0 / d.dt, ""), d.points(), si(s.timebase, "s")));
        for t in &d.traces {
            // CH1 (Vin) when the trace has a name
            let name = t.source.user_name().map_or_else(|| t.label.clone(), |n| format!("{} ({n})", t.label));
            lines.push(format!("{name:<5} {}/div  offset {:+.2} div", si(t.vdiv, t.unit), t.offset_div));
        }
        lines.push(format!("Trigger CH{} {:?} {}  {}", s.trigger_source, s.trigger_slope, d.trigger_level(), s.trigger_sweep.label()));
        if self.prefs.gate != analysis::Gate::Record || self.prefs.per_cycle {
            let (span, _) = self.gate_text();
            lines.push(format!("Measured over: {span}; statistics {}", if self.prefs.per_cycle { "per cycle" } else { "per record" }));
        }
        for it in &self.prefs.items {
            let st = self.pipe.stats.get(it);
            let mut line = format!(
                "{:<26} {:>12}   mean {:>12}  min {:>12}  max {:>12}",
                it.label(),
                format_value(d.value(it), d.unit_of(it)),
                st.map_or("--".into(), |s| format_value(Some(s.mean), d.unit_of(it))),
                st.map_or("--".into(), |s| format_value(Some(s.min), d.unit_of(it))),
                st.map_or("--".into(), |s| format_value(Some(s.max), d.unit_of(it))),
            );
            if let (Some(v), Some(b)) = (self.prefs.limits.verdict(it, d), self.prefs.limits.bounds(it)) {
                let pass = v == Some(husbb::limits::Verdict::Pass);
                line += &format!("   {}  {}", if pass { "PASS" } else { "FAIL" }, b.describe(d.unit_of(it)));
            }
            lines.push(line);
        }
        if self.prefs.limits.active(&self.prefs.items) {
            let r = &self.limits.records;
            lines.push(format!("Limits: {} of {} records failed", r.failed, r.tested));
        }
        lines.truncate(24);
        lines
    }

    fn save_pdf(&self, ctx: &egui::Context, path: PathBuf, crop: Rect, lines: Vec<String>) {
        self.take_picture(ctx);
        let ppp = ctx.pixels_per_point();
        let brand = brand::Branding::new(self, self.prefs.theme);
        let card = self.screen_card();
        ctx.request_screenshot(move |img| {
            let (rgb, w, h) = crop_rgb(&img, Some(crop), ppp, false);
            let rgba: Vec<u8> = rgb.as_chunks::<3>().0.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect();
            let (rgba, w, h) = brand.pixels(rgba, w, h, ppp);
            let rgb: Vec<u8> = rgba.as_chunks::<4>().0.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
            let title = format!("{APP_NAME} - Hantek {MODEL}");
            match write_pdf(&path, &title, &lines, &rgb, w, h, Some(&card)) {
                Ok(()) => log::info!("saved {}", path.display()),
                Err(e) => log::error!("saving {}: {e}", path.display()),
            }
        });
    }

    fn copy_screen(&mut self, ctx: &egui::Context, inverted: bool) {
        self.take_picture(ctx);
        let ppp = ctx.pixels_per_point();
        let crop = self.screen_rect;
        // inverted for print: a light band, whatever the theme
        let brand = if inverted { brand::Branding::for_image(self, true) } else { brand::Branding::new(self, self.prefs.theme) };
        ctx.request_screenshot(move |img| {
            let (rgb, w, h) = crop_rgb(&img, Some(crop), ppp, inverted);
            let rgba: Vec<u8> = rgb.as_chunks::<3>().0.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect();
            let (rgba, w, h) = brand.pixels(rgba, w, h, ppp);
            if let Err(e) = clipboard_image(w as usize, h as usize, rgba) {
                log::error!("clipboard: {e}");
            }
        });
        self.snack(if inverted { "Screen copied (inverted)" } else { "Screen copied" });
    }

    fn scope_shot_window(&mut self, ctx: &egui::Context) {
        let Some((tex, pixels, size)) = &self.scope_shot else { return };
        let mut close = false;
        let mut save = false;
        let frame = theme::dialog(16);
        egui::Modal::new(egui::Id::unique("scope_shot")).frame(frame).show(ctx, |ui| {
            ui.label(RichText::new(format!("The {MODEL}'s screen  ({}x{})", size[0], size[1])).font(FontId::new(14.0, theme::semibold())));
            let max_w = (ctx.content_rect().width() * 0.75).min(size[0] as f32 * 1.5);
            let k = max_w / size[0] as f32;
            ui.image((tex.id(), vec2(size[0] as f32 * k, size[1] as f32 * k)));
            ui.horizontal(|ui| {
                if widgets::button(ui, Some(Icon::SaveAs), "Save PNG...").clicked() {
                    save = true;
                }
                if widgets::button(ui, None, "Close").clicked() {
                    close = true;
                }
            });
        });
        if save && let Some(path) = rfd::FileDialog::new().set_file_name(format!("{}_screen.png", file_stem())).add_filter("PNG", &["png"]).save_file() {
            // the DSO2D15's own screen, in the bands of its own look
            let (rgba, w, h) = brand::Branding::new(self, theme::ThemeId::Hantek).pixels(pixels.clone(), size[0] as u32, size[1] as u32, 1.0);
            let card = brand::card(format!("The {MODEL}'s own screen"), String::new(), format!("{MODEL}, {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S")));
            let r = husbb::chart::save_png(&path, &rgba, w, h, Some(&card)).map_err(|e| e.to_string());
            match r {
                Ok(()) => self.snack(format!("Saved {}", path.display())),
                Err(e) => self.snack(format!("Error: {e}")),
            }
        }
        if close {
            self.scope_shot = None;
        }
    }
}

/// Groups of keys and what they do, one under the other: every row as wide as the column, so the
/// stripes of all groups end at one edge.
fn help_list(ui: &mut egui::Ui, groups: &[(&str, &[(&str, &str)])]) {
    let t = theme::p();
    for (title, rows) in groups {
        ui.label(widgets::small_label(title));
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let keys: Vec<_> = rows.iter().map(|(key, _)| ui.painter().layout_no_wrap(key.to_string(), theme::mono(11.5), t.ink)).collect();
            let column = keys.iter().map(|g| g.size().x).fold(0.0, f32::max) + 16.0;
            for (k, (key, (name, what))) in keys.into_iter().zip(rows.iter()).enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, 20.0), egui::Sense::hover());
                if k % 2 == 1 {
                    ui.painter().rect_filled(r, theme::round(3), ui.visuals().faint_bg_color);
                }
                let at = |x: f32, g: &egui::Galley| pos2(r.left() + x, r.center().y - g.size().y / 2.0);
                let what_it_does = ui.painter().layout_no_wrap(what.to_string(), egui::FontId::proportional(12.0), t.muted);
                ui.painter().galley(at(6.0, &key), key, t.ink);
                ui.painter().galley(at(6.0 + column, &what_it_does), what_it_does, t.muted);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{name}: {what}")));
            }
        });
        ui.add_space(10.0);
    }
}

/// The visible traces of a record as a table: time, then one column per trace.
fn data_table(d: &Derived, show: [bool; 3], write: impl FnOnce(&Table) -> std::io::Result<()>) -> std::io::Result<()> {
    let time: Vec<f64> = (0..d.points()).map(|i| d.time(i as f64)).collect();
    let cols: Vec<&analysis::TraceData> = d.traces.iter().filter(|t| show[t.source.index()]).collect();
    let mut names = vec!["time_s".to_string()];
    names.extend(cols.iter().map(|t| format!("{}_{}", t.source.label().to_lowercase(), t.unit.replace('²', "2"))));
    let mut columns: Vec<&[f64]> = vec![&time];
    columns.extend(cols.iter().map(|t| t.volts.as_slice()));
    write(&Table { names, columns })
}

fn record_meta(d: &Derived) -> Vec<(&'static str, String)> {
    let s = &d.frame.settings;
    vec![
        ("model", MODEL.to_string()),
        ("software", format!("{APP_NAME} {}", env!("CARGO_PKG_VERSION"))),
        ("time", chrono::Local::now().to_rfc3339()),
        ("sample_rate", format!("{}", 1.0 / d.dt)),
        ("timebase_s_per_div", format!("{}", s.timebase)),
        ("trigger", format!("CH{} {:?} {} V {}", s.trigger_source, s.trigger_slope, s.trigger_level, s.trigger_sweep.label())),
    ]
}

/// Crops a screenshot to `crop` (in points) as RGB, optionally inverted for printing.
fn crop_rgb(img: &egui::ColorImage, crop: Option<Rect>, ppp: f32, invert: bool) -> (Vec<u8>, u32, u32) {
    let [w, h] = img.size;
    let (x0, y0, x1, y1) = match crop {
        Some(r) if r.is_positive() => {
            (((r.min.x * ppp) as usize).min(w), ((r.min.y * ppp) as usize).min(h), ((r.max.x * ppp).ceil() as usize).min(w), ((r.max.y * ppp).ceil() as usize).min(h))
        }
        _ => (0, 0, w, h),
    };
    let mut out = Vec::with_capacity((x1 - x0) * (y1 - y0) * 3);
    for y in y0..y1 {
        for x in x0..x1 {
            let c = img.pixels[y * w + x];
            if invert {
                out.extend_from_slice(&[255 - c.r(), 255 - c.g(), 255 - c.b()]);
            } else {
                out.extend_from_slice(&[c.r(), c.g(), c.b()]);
            }
        }
    }
    (out, (x1 - x0) as u32, (y1 - y0) as u32)
}

/// The spectrogram from `span.0` to `span.1` Hz: rows of dBV in bins `df` apart, oldest at the
/// top, in a colour scale from `top - 100` to `top`.
fn waterfall_image(rows: &std::collections::VecDeque<Vec<f32>>, df: f64, span: (f64, f64), top: f64) -> Option<egui::ColorImage> {
    let bins = rows.back()?.len();
    let (first, last) = (span.0 / df, (span.1 / df).min(bins as f64));
    if bins < 2 || !(first >= 0.0 && last - first >= 2.0) {
        return None;
    }
    let w = ((last - first) as usize).min(1024);
    let per_column = (last - first) / w as f64;
    let h = rows.len();
    let mut px = vec![Color32::BLACK; w * h];
    let lo = (top - 100.0) as f32;
    for (y, row) in rows.iter().enumerate() {
        if row.len() != bins {
            continue;
        }
        for x in 0..w {
            // the strongest bin of the ones that fall in this column; not the first of all, the
            // record's mean, which the curve leaves out too
            let a = ((first + x as f64 * per_column) as usize).clamp(1, bins - 1);
            let b = ((first + (x + 1) as f64 * per_column) as usize).clamp(a + 1, bins);
            let v = row[a..b].iter().copied().fold(f32::MIN, f32::max);
            let t = ((v - lo) / 100.0).clamp(0.0, 1.0);
            px[y * w + x] = heat(t);
        }
    }
    Some(egui::ColorImage::new([w, h], px))
}

/// Dark blue, cyan, green, yellow, white.
fn heat(t: f32) -> Color32 {
    let stops = [
        (0.0, [8.0, 8.0, 24.0]),
        (0.3, [20.0, 60.0, 160.0]),
        (0.55, [20.0, 180.0, 170.0]),
        (0.75, [120.0, 220.0, 60.0]),
        (0.9, [250.0, 230.0, 60.0]),
        (1.0, [255.0, 255.0, 255.0]),
    ];
    for w in stops.windows(2) {
        let (a, ca) = w[0];
        let (b, cb) = w[1];
        if t <= b {
            let f = ((t - a) / (b - a)).clamp(0.0, 1.0);
            let c = |i: usize| (ca[i] + (cb[i] - ca[i]) * f) as u8;
            return Color32::from_rgb(c(0), c(1), c(2));
        }
    }
    Color32::WHITE
}

/// `--set key=value` for automation (screenshots, tests, remote control). False when `kv` is no
/// setting (or one acted on elsewhere, at start or at run time).
fn apply_setup(p: &mut Prefs, kv: &str) -> bool {
    use husbb::dsp::MathOp;
    use husbb::spectrum::{Combine, Window};
    let Some((k, v)) = kv.split_once('=') else { return false };
    match (k, v) {
        ("math", "sub") => p.math.op = MathOp::Sub,
        ("math", "add") => p.math.op = MathOp::Add,
        ("math", "mul") => p.math.op = MathOp::Mul,
        ("math", "lpf") => p.math.op = MathOp::LowPass,
        ("math", "diff") => p.math.op = MathOp::Derivative,
        ("math", "off") => p.math.op = MathOp::Off,
        ("math", "formula") => p.math.op = MathOp::Formula,
        ("mathf", v) => {
            p.math.op = MathOp::Formula;
            p.math_formula = v.to_string();
        }
        ("mathunit", v) => p.math_unit = analysis::math_unit(v).to_string(),
        ("bode", "run") | ("bodepng" | "bodecsv" | "decodecsv" | "setup" | "savesetup" | "session" | "savesession", _) | ("mask", "ch1" | "ch2" | "math") => {
            return false;
        }
        ("remote", "on") => p.remote = true,
        ("remote", "off") => p.remote = false,
        ("remote", port) => match port.parse::<u16>() {
            Ok(n) if n >= 1024 => {
                p.remote = true;
                p.remote_port = n;
            }
            _ => return false,
        },
        // limit=<row>:<low>:<high> sets the limits of a row of the measurement table (1 = first)
        ("limit", v) => {
            let mut parts = v.split(':');
            if let (Some(n), Some(lo), Some(hi)) = (parts.next().and_then(|n| n.parse::<usize>().ok()), parts.next(), parts.next())
                && let Some(item) = n.checked_sub(1).and_then(|i| p.items.get(i)).copied()
            {
                let unit = item.kind.unit("V");
                p.limits.set(item, husbb::limits::Bounds { lo: husbb::measure::parse_si(lo, unit), hi: husbb::measure::parse_si(hi, unit) });
            }
        }
        ("limitstop", v) => p.limits.stop = v == "on",
        ("limitlog", v) => p.limits.log = v == "on",
        ("limitcsv", v) => p.limits.save_csv = v == "on",
        ("exportdir", v) => p.export_dir = Some(PathBuf::from(v)),
        ("maskx", v) => p.mask.dx_div = v.parse().unwrap_or(p.mask.dx_div),
        ("masky", v) => p.mask.dy_div = v.parse().unwrap_or(p.mask.dy_div),
        ("bodeppd", v) => p.bode.per_decade = v.parse().unwrap_or(p.bode.per_decade).clamp(1, 100),
        ("bodestart", v) => p.bode.start = husbb::measure::parse_si(v, "Hz").unwrap_or(p.bode.start),
        ("bodestop", v) => p.bode.stop = husbb::measure::parse_si(v, "Hz").unwrap_or(p.bode.stop),
        ("theme", v) => {
            if let Some(t) = theme::ThemeId::from_key(v) {
                p.theme = t;
            }
        }
        // a current: volts for each ampere, or "off"
        ("shunt1" | "shunt2", v) => {
            let s = &mut p.sensors[usize::from(kv.starts_with("shunt2"))];
            s.current = v.parse().is_ok_and(|r: f64| r > 0.0);
            s.ohms = v.parse().ok().filter(|r| *r > 0.0).unwrap_or(s.ohms);
        }
        ("persist", "on") => p.persist = Persist::Medium,
        ("persist", "inf") => p.persist = Persist::Infinite,
        ("mode", "avg") => p.mode = AcqMode::Average,
        ("mode", "env") => p.mode = AcqMode::Envelope,
        ("mode", "normal") => p.mode = AcqMode::Normal,
        ("window", "flattop") => p.fft.window = Window::FlatTop,
        ("window", "hann") => p.fft.window = Window::Hann,
        ("fftavg", n) => p.fft.combine = n.parse().map_or(Combine::Off, Combine::Average),
        ("overlay", v) => p.overlay = v == "on",
        ("strip", v) => p.strip = v == "on",
        ("histogram", v) => p.histogram = v == "on",
        ("log", v) => p.fft.log_freq = v == "on",
        ("span", v) => p.fft.span = if v == "whole" { analysis::FftSpan::Whole } else { analysis::FftSpan::Harmonics },
        ("hold", _) => return false, // handled at run time
        ("waterfall", v) => p.fft.waterfall = v == "on",
        ("ffttraces", v) => {
            for (s, on) in Source::ALL.into_iter().zip(&mut p.fft.show) {
                *on = v.split(',').any(|x| x.eq_ignore_ascii_case(s.label()));
            }
        }
        ("fftmain", v) => {
            if let Some(s) = Source::ALL.into_iter().find(|s| v.eq_ignore_ascii_case(s.label())) {
                p.fft.main = s;
            }
        }
        ("harmonics", v) => p.fft.harmonics.on = v == "on",
        ("orders", v) => p.fft.harmonics.orders = v.parse().unwrap_or(25).clamp(1, husbb::harmonics::ORDERS),
        ("harmlevel", v) => {
            p.fft.harmonics.level = match v {
                "rms" => analysis::Level::Rms,
                "db" => analysis::Level::Db,
                "watts" => analysis::Level::Watts,
                _ => analysis::Level::Percent,
            }
        }
        ("harmlimits", v) => {
            p.fft.harmonics.limits = match v {
                "en50160" => husbb::standards::Standard::En50160,
                "iec61000" => husbb::standards::Standard::Iec61000,
                _ => husbb::standards::Standard::Off,
            }
        }
        // where the scale ends, in percent of its whole height
        ("harmtop", v) => p.fft.harmonics.top = v.parse().map_or(1.0, |x: f64| (x / 100.0).clamp(1e-3, 1.0)),
        ("f0", v) => p.fft.harmonics.f0 = v.parse().ok().filter(|f| *f > 0.0),
        ("gen" | "gentype" | "genfreq" | "timebase" | "trig" | "coupling1" | "upload" | "scopeshot" | "pdf", _) => return false, // handled elsewhere
        ("decode", "uart") => p.decode.protocol = analysis::Protocol::Uart,
        ("decode", "i2c") => p.decode.protocol = analysis::Protocol::I2c,
        ("decode", "spi") => p.decode.protocol = analysis::Protocol::Spi,
        ("decode", "can") => p.decode.protocol = analysis::Protocol::Can,
        ("decode", "lin") => p.decode.protocol = analysis::Protocol::Lin,
        ("decode", "onewire" | "1wire") => p.decode.protocol = analysis::Protocol::OneWire,
        ("decode", "off") => p.decode.protocol = analysis::Protocol::Off,
        ("tool", v) => {
            p.graph.tool = match v {
                "zoom" => plot::Tool::Zoom,
                "markers" => plot::Tool::Markers,
                "note" => plot::Tool::Note,
                _ => plot::Tool::Pointer,
            }
        }
        ("arrange", v) => {
            p.graph.arrange = match v {
                "one" => graph::Arrange::One,
                "cols" => graph::Arrange::Columns,
                "grid" => graph::Arrange::Grid,
                _ => graph::Arrange::Rows,
            }
        }
        ("p1" | "p2" | "p3" | "p4", v) => {
            let i = k[1..].parse::<usize>().unwrap_or(1) - 1;
            if let Some(kind) = graph::Kind::ALL.iter().find(|g| g.label().eq_ignore_ascii_case(v)) {
                p.graph.panels.resize_with(4, graph::PanelCfg::default);
                p.graph.panels[i] = graph::PanelCfg::of(*kind);
            }
        }
        ("sources", v) => {
            for panel in &mut p.graph.panels {
                panel.sources = [v.contains('1'), v.contains('2'), v.contains('m')];
            }
        }
        ("light", v) => p.graph.export.light = v == "on",
        ("name1", v) => p.names[0] = v.to_string(),
        ("name2", v) => p.names[1] = v.to_string(),
        ("namem", v) => p.names[2] = v.to_string(),
        ("cycles", v) => p.per_cycle = v == "on",
        ("gate", v) => {
            p.gate = match v {
                "screen" => analysis::Gate::Screen,
                "cursors" => analysis::Gate::Cursors,
                _ => analysis::Gate::Record,
            }
        }
        ("stats", v) => p.graph.stats = v == "on",
        ("dock", v) => p.dock_visible = v == "on",
        ("table", v) => {
            p.bottom_visible = v == "on";
            p.graph_bottom = v == "on";
        }
        ("figfooter", v) => p.figure.footer = v == "on",
        ("figtheme", v) => p.figure.theme = v.to_string(),
        // the text size as a factor, or the axis labels in points; the print width in centimetres
        ("figtext" | "figpt" | "figcm", v) => {
            if let Ok(v) = v.parse::<f32>() {
                let page = p.figure.page();
                p.figure.set_page(match k {
                    "figtext" => husbb::figure::Page { text: v.clamp(husbb::figure::TEXT_MIN, husbb::figure::TEXT_MAX), ..page },
                    "figpt" => page.with_points(v),
                    _ => husbb::figure::Page { print_cm: v.clamp(3.0, 60.0), ..page }.with_points(page.points().0),
                });
            }
        }
        ("figunits", v) => p.figure.units = if v == "labels" { husbb::figure::Units::Labels } else { husbb::figure::Units::Title },
        ("figmono", v) => p.figure.mono = v != "0",
        ("svgtext", v) => p.figure.letters = if v == "text" { husbb::figure::Letters::Text } else { husbb::figure::Letters::Shapes },
        ("figface", v) => p.figure.face = if v == "serif" { husbb::figure::Face::Serif } else { husbb::figure::Face::Sans },
        // "1000x750": a page offered with its print width, or any other size
        ("figsize", v) => {
            if let Some((w, h)) = v.split_once('x')
                && let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>())
            {
                let page = p.figure.page();
                p.figure.set_page(match figure_view::PRESETS.iter().find(|q| q.width == w && q.height == h) {
                    Some(q) => figure_view::on_preset(page, q),
                    None => husbb::figure::Page { width: w.clamp(400, 8000), height: h.clamp(300, 8000), ..page }.with_points(page.points().0),
                });
            }
        }
        ("pace", v) => p.pace = if v == "fast" { Pace::Fast } else { Pace::Balanced },
        ("reclimit", v) => p.rec_limit = v.parse().unwrap_or(0),
        ("recmin", v) => p.rec_minutes = v.parse().unwrap_or(0),
        ("reccsv", v) => p.rec_csv = v == "on",
        ("recauto", v) => p.rec_auto = v == "on",
        ("logmin", v) => p.log_minutes = v.parse().unwrap_or(0),
        ("csvsep", v) => {
            p.csv.sep = match v {
                "semicolon" => husbb::formats::Sep::Semicolon,
                "tab" => husbb::formats::Sep::Tab,
                _ => husbb::formats::Sep::Comma,
            }
        }
        ("csvcomma", v) => p.csv.decimal_comma = v == "on",
        ("csvheader", v) => p.csv.header = v == "on",
        ("csvtime", v) => p.csv.time_exp = v.parse().unwrap_or(0),
        ("figcurve", v) => {
            p.figure.curve = match v {
                "sinc" => husbb::figure::Curve::Sinc,
                "smooth" => husbb::figure::Curve::Smooth,
                _ => husbb::figure::Curve::Lines,
            }
        }
        ("open" | "commands" | "link" | "tips" | "zoom" | "cursors", _) => return false, // handled where they belong
        (k, _) if WHILE_RUNNING.contains(&k) => return false,
        _ => {
            eprintln!("ignoring --set {kv}");
            return false;
        }
    }
    true
}

/// The keys of `--set` that wait for a record or a figure, or for the picture at the end.
const WHILE_RUNNING: [&str; 29] = [
    "snap",
    "markers",
    "note",
    "gexport",
    "gexportall",
    "bodepng",
    "bodecsv",
    "savesetup",
    "decodecsv",
    "savesession",
    "figure",
    "figdemo",
    "figstyle",
    "figtitle",
    "figrow",
    "figtake",
    "figpanel",
    "figexport",
    "figsel",
    "figtrace",
    "figcursors",
    "fignote",
    "figfit",
    "figadd",
    "figaddscreen",
    "figupdate",
    "screenpng",
    "record",
    "measlog",
];

/// When the program started, for the time to the first frame in the log.
pub static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// Frame times and records, logged every 5 s when the HUSBB_PERF environment variable is set.
struct Perf {
    on: bool,
    since: Instant,
    frames: u32,
    /// The time spent building the frames, and the worst one.
    total: Duration,
    worst: Duration,
    /// The whole time of the frames, with drawing them on the screen, as eframe counts it.
    cpu: f64,
    cpu_worst: f64,
    records: u64,
    first_logged: bool,
}

impl Default for Perf {
    fn default() -> Self {
        Self {
            on: std::env::var_os("HUSBB_PERF").is_some(),
            since: Instant::now(),
            frames: 0,
            total: Duration::ZERO,
            worst: Duration::ZERO,
            cpu: 0.0,
            cpu_worst: 0.0,
            records: 0,
            first_logged: false,
        }
    }
}

impl Perf {
    /// Counts a frame that took `took` to build; `cpu`: the whole time of the previous frame.
    fn frame(&mut self, took: Duration, cpu: Option<f32>, records: u64) {
        if !self.first_logged {
            self.first_logged = true;
            if let Some(t) = STARTED.get() {
                log::info!("first frame {} ms after the start", t.elapsed().as_millis());
            }
        }
        if !self.on {
            return;
        }
        self.frames += 1;
        self.total += took;
        self.worst = self.worst.max(took);
        let cpu = f64::from(cpu.unwrap_or(0.0)) * 1e3;
        self.cpu += cpu;
        self.cpu_worst = self.cpu_worst.max(cpu);
        let span = self.since.elapsed();
        if span >= Duration::from_secs(5) {
            let ms = |d: Duration| d.as_secs_f64() * 1e3;
            let n = f64::from(self.frames);
            log::info!(
                "perf: {:.1} frames/s; per frame {:.2} ms to build (worst {:.2} ms), {:.2} ms in all (worst {:.2} ms); {:.1} records/s",
                n / span.as_secs_f64(),
                ms(self.total) / n,
                ms(self.worst),
                self.cpu / n,
                self.cpu_worst,
                (records - self.records) as f64 / span.as_secs_f64()
            );
            *self = Self { on: true, since: Instant::now(), records, first_logged: true, ..Self::default() };
        }
    }
}

pub fn options_from_args() -> Options {
    let mut opts = Options {
        resource: None,
        demo: false,
        screenshot: None,
        screenshot_after: Duration::from_secs(8),
        cursors: None,
        view: None,
        dock: None,
        bottom: None,
        setup: Vec::new(),
        open: Vec::new(),
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--resource" => opts.resource = args.next(),
            "--demo" => opts.demo = true,
            "--screenshot" => opts.screenshot = args.next().map(PathBuf::from),
            "--after" => {
                if let Some(s) = args.next().and_then(|s| s.parse::<f64>().ok()) {
                    opts.screenshot_after = Duration::from_secs_f64(s);
                }
            }
            "--cursors" => {
                opts.cursors = match args.next().as_deref() {
                    Some("track") => Some(CursorMode::Track),
                    Some("voltage") => Some(CursorMode::Voltage),
                    _ => None,
                }
            }
            "--view" => {
                opts.view = match args.next().as_deref() {
                    Some("time") => Some(ViewMode::Time),
                    Some("split") => Some(ViewMode::Split),
                    Some("fft") => Some(ViewMode::Fft),
                    Some("xy") => Some(ViewMode::Xy),
                    Some("graphs") => Some(ViewMode::Graphs),
                    Some("editor") => Some(ViewMode::Editor),
                    Some("bode") => Some(ViewMode::Bode),
                    Some("figure") => Some(ViewMode::Figure),
                    _ => None,
                }
            }
            "--dock" | "--tab" => {
                opts.dock = match args.next().as_deref() {
                    Some("scope") => Some(DockTab::Scope),
                    Some("analysis") => Some(DockTab::Analysis),
                    Some("measure") => Some(DockTab::Measure),
                    Some("record") => Some(DockTab::Record),
                    Some("generator") => Some(DockTab::Generator),
                    _ => None,
                }
            }
            "--bottom" => {
                opts.bottom = match args.next().as_deref() {
                    Some("trend") => Some(BottomTab::Trend),
                    Some("decode") => Some(BottomTab::Decode),
                    _ => Some(BottomTab::Measurements),
                }
            }
            "--set" => {
                if let Some(s) = args.next() {
                    opts.setup.push(s);
                }
            }
            _ if !a.starts_with('-') => opts.open.push(PathBuf::from(a)),
            _ => eprintln!("ignoring unknown argument {a}"),
        }
    }
    opts
}

/// The most recent files kept.
const RECENT_MAX: usize = 8;

fn remember_in(list: &mut Vec<PathBuf>, path: PathBuf) {
    list.retain(|p| p != &path);
    list.insert(0, path);
    list.truncate(RECENT_MAX);
}

#[cfg(test)]
mod recent_tests {
    use std::path::PathBuf;

    #[test]
    fn recent_files_are_newest_first_without_repeats() {
        let mut list = Vec::new();
        for name in ["a", "b", "c", "a"] {
            super::remember_in(&mut list, PathBuf::from(name));
        }
        assert_eq!(list, ["a", "c", "b"].map(PathBuf::from));
        for i in 0..20 {
            super::remember_in(&mut list, PathBuf::from(format!("f{i}")));
        }
        assert_eq!(list.len(), super::RECENT_MAX);
        assert_eq!(list[0], PathBuf::from("f19"));
    }

    #[test]
    fn a_confirmation_names_the_file_it_saved() {
        let dir = std::env::temp_dir().join(format!("husbb_snack_{}", std::process::id()));
        let file = dir.join("to do").join("a to b.png");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"png").unwrap();
        let named = |msg: String| super::named_path(&msg);
        assert_eq!(named(format!("Saved {}", file.display())), Some(file.clone()), "a path with \" to \" in it");
        assert_eq!(named(format!("Saved 12 records to {}", file.display())), Some(file.clone()));
        assert_eq!(named(format!("Exported a.png, a.csv to {}", dir.display())), Some(dir.clone()));
        assert_eq!(named(format!("Saved {}", dir.join("gone.png").display())), None, "only what is there");
        assert_eq!(named(format!("Error: cannot write {}", file.display())), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

thread_local! {
    /// The system clipboard, kept open: on Linux what was copied lives as long as this object.
    static CLIPBOARD: std::cell::RefCell<Option<arboard::Clipboard>> = const { std::cell::RefCell::new(None) };
}

fn with_clipboard(f: impl FnOnce(&mut arboard::Clipboard) -> Result<(), arboard::Error>) -> Result<(), String> {
    CLIPBOARD.with(|c| {
        let mut c = c.borrow_mut();
        if c.is_none() {
            *c = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        let Some(cb) = c.as_mut() else { return Err("no clipboard".to_string()) };
        f(cb).map_err(|e| e.to_string())
    })
}

/// Puts text on the system clipboard.
pub(crate) fn clipboard_text(text: String) -> Result<(), String> {
    with_clipboard(|cb| cb.set_text(text))
}

/// Puts an RGBA image on the system clipboard.
pub(crate) fn clipboard_image(width: usize, height: usize, rgba: Vec<u8>) -> Result<(), String> {
    with_clipboard(|cb| cb.set_image(arboard::ImageData { width, height, bytes: std::borrow::Cow::Owned(rgba) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_broken_file() {
        let dir = std::env::temp_dir().join(format!("husbb-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let kept = dir.join(KEPT_PREFS);
        // the first start: nothing there, nothing kept
        assert_eq!(load_prefs(None, Some(&kept)).file_prefix, Prefs::default().file_prefix);
        assert!(!kept.exists());
        let mine = ron::to_string(&Prefs { file_prefix: "lab3".into(), theme: theme::ThemeId::Hantek, ..Prefs::default() }).unwrap();
        assert_eq!(load_prefs(Some(mine.clone()), Some(&kept)).file_prefix, "lab3");
        for broken in [None, Some(mine[..mine.len() / 2].to_string()), Some(String::new())] {
            let p = load_prefs(broken, Some(&kept));
            assert_eq!((p.file_prefix.as_str(), p.theme), ("lab3", theme::ThemeId::Hantek));
        }
        // settings of an older version, with less in them, are read as they are
        assert_eq!(load_prefs(Some("(file_prefix:\"old\")".into()), None).file_prefix, "old");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
