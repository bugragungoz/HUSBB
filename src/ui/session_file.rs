//! Sessions in the window: saving the history to a file, and opening a saved one in place of the
//! live scope to browse and measure it without the instrument.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui;
use husbb::acquire::Frame;
use husbb::recording::{self, Recorder, Recording};
use husbb::session::{self, Record, Session, SessionError};

use super::analysis::{MeasItem, Pipeline, ProcCfg, Stored};
use super::limit_test::LimitCfg;
use super::{Held, HusbbApp, Prefs, ViewMode, file_stem, setup_file};

/// Opened records are numbered from here, far above the live ones.
const SEQ_BASE: u64 = 1 << 48;

/// Of a recording this much is in memory at a time.
const PART: usize = 5000;
const PART_BYTES: usize = 256 << 20;

/// A long recording of which a part is open.
#[derive(Clone)]
pub struct Part {
    pub of: Arc<Recording>,
    /// The number of the part's first record, from 0.
    pub first: u64,
}

/// A session shown in place of the live scope.
pub struct OpenSession {
    pub name: String,
    pub span_s: f64,
    pub written_by: String,
    /// The settings from before it was opened; they come back when it is closed.
    prefs_before: Box<Prefs>,
    /// Records already in the statistics, the trend and the limit counts, and what they were
    /// measured with.
    pub analysed: usize,
    /// The recording it is a part of.
    pub part: Option<Part>,
    basis: Option<(ProcCfg, Vec<MeasItem>, LimitCfg)>,
    t0: chrono::DateTime<chrono::Local>,
}

/// Saving and opening run in the background; their result comes back through this.
pub enum Job {
    Saved(PathBuf, Result<usize, SessionError>),
    Opened(PathBuf, Result<(Session, Option<Part>), SessionError>),
    /// Another part of the open recording, and the number of the record to hold.
    Moved(Part, u64, Result<Vec<Record>, SessionError>),
    /// The records as CSV files in a folder.
    Tables(Result<(PathBuf, u64), std::io::Error>),
}

pub type Jobs = Option<Receiver<Job>>;

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// "350 ms", "12.4 s", "3 min 05 s", "2 h 07 min".
pub fn duration(s: f64) -> String {
    if s < 1.0 {
        format!("{:.0} ms", s * 1e3)
    } else if s < 100.0 {
        format!("{s:.1} s")
    } else if s < 3600.0 {
        let s = s.round() as u64;
        format!("{} min {:02} s", s / 60, s % 60)
    } else {
        let m = (s / 60.0).round() as u64;
        format!("{} h {:02} min", m / 60, m % 60)
    }
}

/// The history as a session, with the analysis settings.
pub fn snapshot(app: &HusbbApp) -> Session {
    Session {
        written_by: setup_file::written_by(),
        setup: setup_file::to_text(&setup_file::current(app, false)).ok(),
        records: app.pipe.history.iter().map(|s| Record { acq: s.frame.acq.clone(), settings: s.frame.settings.clone(), at: s.at }).collect(),
    }
}

pub fn save_dialog(app: &mut HusbbApp) {
    if app.pipe.history.is_empty() {
        app.snack("Error: there are no records to save yet.");
        return;
    }
    let name = app.session.as_ref().map_or_else(|| format!("{}.{}", file_stem(), session::EXTENSION), |s| s.name.clone());
    let mut dialog = rfd::FileDialog::new().set_file_name(name).add_filter("HUSBB session", &[session::EXTENSION]);
    if let Some(dir) = &app.prefs.export_dir {
        dialog = dialog.set_directory(dir);
    }
    if let Some(path) = dialog.save_file() {
        save(app, path);
    }
}

/// Writes the history to `path` in the background.
pub fn save(app: &mut HusbbApp, path: PathBuf) {
    let s = snapshot(app);
    let n = s.records.len();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = session::write(&path, &s).map(|()| s.records.len());
        let _ = tx.send(Job::Saved(path, r));
    });
    app.session_job = Some(rx);
    app.snack(format!("Saving {n} records..."));
}

pub fn open_dialog(app: &mut HusbbApp) {
    let mut dialog = rfd::FileDialog::new().add_filter("HUSBB session", &[session::EXTENSION]);
    if let Some(dir) = &app.prefs.export_dir {
        dialog = dialog.set_directory(dir);
    }
    if let Some(path) = dialog.pick_file() {
        open(app, path);
    }
}

pub fn read(path: &Path) -> Result<(Session, Option<Part>), SessionError> {
    if !recording::is_recording(path) {
        return Ok((session::read(path)?, None));
    }
    let of = Recording::open(path)?;
    let records = of.read(0, PART, PART_BYTES)?;
    Ok((Session { written_by: of.written_by.clone(), setup: of.setup.clone(), records }, Some(Part { of: Arc::new(of), first: 0 })))
}

/// Reads the part of the open recording from record `first` on in the background, or from `hold`
/// where it would not reach that far; the screen then holds the record `hold`.
fn go_to_part(app: &mut HusbbApp, first: u64, hold: u64) {
    let Some(of) = app.session.as_ref().and_then(|s| s.part.as_ref()).map(|p| p.of.clone()) else { return };
    if app.session_job.is_some() {
        return;
    }
    let hold = hold.min(of.records().saturating_sub(1));
    let mut first = first.min(hold);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut r = of.read(first, PART, PART_BYTES);
        if r.as_ref().is_ok_and(|r| first + r.len() as u64 <= hold) {
            first = hold;
            r = of.read(first, PART, PART_BYTES);
        }
        let _ = tx.send(Job::Moved(Part { of, first }, hold, r));
    });
    app.session_job = Some(rx);
}

/// The part after the open one, or the one before it (which ends where this one starts). False
/// when there is none.
pub fn next_part(app: &mut HusbbApp, forward: bool) -> bool {
    let Some(p) = app.session.as_ref().and_then(|s| s.part.as_ref()) else { return false };
    let (first, n) = (p.first, app.pipe.history.len() as u64);
    if forward && first + n < p.of.records() {
        go_to_part(app, first + n, first + n);
        true
    } else if !forward && first > 0 {
        go_to_part(app, first.saturating_sub(n.max(1)), first - 1);
        true
    } else {
        false
    }
}

/// Holds record `n` of all there are, counted from 0: at once when it is in memory, else once the
/// part of the recording around it is read.
pub fn go_to(app: &mut HusbbApp, n: u64) {
    let first = app.session.as_ref().and_then(|s| s.part.as_ref()).map_or(0, |p| p.first);
    match n.checked_sub(first).and_then(|i| app.pipe.history.get(i as usize)) {
        Some(s) => app.hold = Some(Held::History(s.frame.seq)),
        None => go_to_part(app, n.saturating_sub(PART as u64 / 4), n),
    }
}

/// Writes every record there is in memory as a CSV file of its own, in the background.
pub fn save_tables(app: &mut HusbbApp) {
    let start = app.prefs.export_dir.clone();
    let mut dialog = rfd::FileDialog::new().set_title("Folder for the CSV files");
    if let Some(dir) = start {
        dialog = dialog.set_directory(dir);
    }
    if let Some(dir) = dialog.pick_folder() {
        write_tables(app, &dir);
    }
}

pub fn write_tables(app: &mut HusbbApp, dir: &Path) {
    let records = snapshot(app).records;
    let (fmt, ohms, dir) = (app.prefs.csv, app.proc_cfg().ohms, dir.to_path_buf());
    let written_by = setup_file::written_by();
    let (tx, rx) = mpsc::channel();
    app.snack(format!("Writing {} records as CSV files...", records.len()));
    std::thread::spawn(move || {
        let work = || -> std::io::Result<(PathBuf, u64)> {
            let mut to = husbb::record::WaveRecorder::start(&dir, &super::file_stem(), fmt, 0)?;
            for r in &records {
                let chans: Vec<usize> = (1..=2).filter(|&c| r.acq.trace(c).is_some()).collect();
                let comments = if fmt.header { vec![format!("{written_by} - {}", r.at.format("%Y-%m-%d %H:%M:%S%.3f"))] } else { Vec::new() };
                to.write(&r.acq, &r.settings, &chans, ohms, &comments)?;
            }
            Ok((to.dir.clone(), to.count))
        };
        let _ = tx.send(Job::Tables(work()));
    });
    app.session_job = Some(rx);
}

// --- recording ---------------------------------------------------------------------------------

/// Starts recording every new record into one file in the export folder.
pub fn start_recording(app: &mut HusbbApp) {
    let Some(dir) = app.prefs.export_dir.clone() else {
        app.snack("Error: choose a folder for recordings first.");
        return;
    };
    stop_recording(app);
    let limit = (app.prefs.rec_minutes > 0).then(|| Duration::from_secs(u64::from(app.prefs.rec_minutes) * 60));
    let setup = setup_file::to_text(&setup_file::current(app, false)).ok();
    match Recorder::start(&dir, &format!("{}_{}", super::APP_NAME, super::MODEL), setup_file::written_by(), setup, limit) {
        Ok(r) => {
            app.acq.record_to(Some(r.sender()));
            app.stream = Some(r);
        }
        Err(e) => app.snack(format!("Error: {}: {e}", dir.display())),
    }
}

/// Ends the recording and says where it is.
pub fn stop_recording(app: &mut HusbbApp) {
    app.acq.record_to(None);
    let Some(r) = app.stream.take() else { return };
    let (path, n, error) = r.finish();
    match error {
        Some(e) => app.snack(format!("Error: the recording stopped after {n} records: {e}")),
        // nothing came: no file of nothing
        None if n == 0 => {
            let _ = std::fs::remove_file(&path);
            app.snack("The recording was empty: no record came in.");
        }
        None => {
            app.remember(&path);
            app.snack(format!("Recorded {n} records to {}", path.display()));
            app.last_recording = Some(path);
        }
    }
}

/// With every frame: a recording whose time is over ends, and one that is to start by itself does
/// once the scope sends records. It waits for the next connection when it was stopped by hand.
pub fn tick_recording(app: &mut HusbbApp, reading: bool) {
    if app.stream.as_ref().is_some_and(Recorder::done) {
        stop_recording(app);
    }
    if !reading {
        app.auto_recorded = false;
    } else if app.prefs.rec_auto && !app.auto_recorded && !app.acq.is_demo() {
        app.auto_recorded = true;
        if app.stream.is_none() && app.prefs.export_dir.is_some() {
            start_recording(app);
        }
    }
}

/// Reads `path` in the background; the session replaces the live view when it is in.
pub fn open(app: &mut HusbbApp, path: PathBuf) {
    app.snack(format!("Opening {}...", file_name(&path)));
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = read(&path);
        let _ = tx.send(Job::Opened(path, r));
    });
    app.session_job = Some(rx);
}

/// Picks up a finished save or open.
pub fn poll(app: &mut HusbbApp) {
    let Some(rx) = &app.session_job else { return };
    let job = match rx.try_recv() {
        Ok(job) => job,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => {
            app.session_job = None;
            app.snack("Error: the session file could not be handled");
            return;
        }
    };
    app.session_job = None;
    match job {
        Job::Saved(path, Ok(n)) => {
            app.remember(&path);
            app.snack(format!("Saved {n} records to {}", path.display()));
        }
        Job::Opened(path, Ok((s, part))) => install(app, &path, s, part),
        Job::Moved(part, hold, Ok(records)) => move_to(app, part, hold, records),
        Job::Tables(Ok((dir, n))) => app.snack(format!("Wrote {n} CSV files to {}", dir.display())),
        Job::Tables(Err(e)) => app.snack(format!("Error: the CSV files: {e}")),
        Job::Saved(path, Err(e)) | Job::Opened(path, Err(e)) => app.snack(format!("Error: {}: {e}", file_name(&path))),
        Job::Moved(part, _, Err(e)) => app.snack(format!("Error: {}: {e}", file_name(&part.of.path))),
    }
}

/// Shows `s` in place of the live scope, with the analysis settings it was saved with. Live
/// records are not taken in until it is closed.
pub fn install(app: &mut HusbbApp, path: &Path, s: Session, part: Option<Part>) {
    // the steps belong to the settings swapped out here
    app.undo.clear();
    let prefs_before = match app.session.take() {
        Some(old) => old.prefs_before,
        None => Box::new(app.prefs.clone()),
    };
    if let Some(file) = s.setup.as_deref().and_then(|t| setup_file::from_text(t).ok()) {
        app.prefs = setup_file::merged(&app.prefs, file.analysis);
    }
    if matches!(app.prefs.view, ViewMode::Bode | ViewMode::Editor) {
        app.prefs.view = ViewMode::Time;
    }
    let span_s = s.span_s();
    let t0 = s.records.first().map_or_else(chrono::Local::now, |r| r.at);
    let n = s.records.len();
    show(app, s.records, 0, 0);
    let name = file_name(path);
    let said = match &part {
        Some(p) if p.of.cut => format!("Opened {name}: {} records over {}; its end was cut off", p.of.records(), duration(p.of.span_s())),
        Some(p) => format!("Opened {name}: {} records over {}", p.of.records(), duration(p.of.span_s())),
        None => format!("Opened {name}: {n} records over {}", duration(span_s)),
    };
    app.snack(said);
    let span_s = part.as_ref().map_or(span_s, |p| p.of.span_s());
    app.session = Some(OpenSession { name, span_s, written_by: s.written_by, prefs_before, analysed: 0, part, basis: None, t0 });
    app.remember(path);
}

/// The records in place of those in memory, numbered from `first`, the one with the number `hold` held.
fn show(app: &mut HusbbApp, records: Vec<Record>, first: u64, hold: u64) {
    let now = Instant::now();
    let mut pipe = Pipeline::default();
    pipe.history_cap = app.prefs.history_cap;
    let seq = |i: usize| SEQ_BASE + first + i as u64;
    let held = (hold.saturating_sub(first) as usize).min(records.len().saturating_sub(1));
    pipe.history =
        records.into_iter().enumerate().map(|(i, r)| Stored { frame: Frame { acq: r.acq, settings: r.settings, changed_at: now, seq: seq(i) }, at: r.at }).collect();
    app.pipe = pipe;
    app.hold = Some(Held::History(seq(held)));
    app.held_cache = None;
    app.limits.reset_counts();
}

/// Another part of the open recording; the settings stay as they are.
fn move_to(app: &mut HusbbApp, part: Part, hold: u64, records: Vec<Record>) {
    let Some(t0) = records.first().map(|r| r.at) else { return };
    // (closed, or another file opened, in the meantime)
    if !app.session.as_ref().and_then(|s| s.part.as_ref()).is_some_and(|p| Arc::ptr_eq(&p.of, &part.of)) {
        return;
    }
    show(app, records, part.first, hold);
    if let Some(s) = &mut app.session {
        (s.t0, s.analysed, s.basis, s.part) = (t0, 0, None, Some(part));
    }
}

/// Goes back to the live scope, with the settings from before the session.
pub fn close(app: &mut HusbbApp) {
    let Some(s) = app.session.take() else { return };
    app.undo.clear();
    app.prefs = setup_file::merged(&app.prefs, *s.prefs_before);
    app.pipe = Pipeline::default();
    app.pipe.history_cap = app.prefs.history_cap;
    app.hold = None;
    app.held_cache = None;
    app.limits.reset_counts();
    app.snack(format!("Closed {}; back to the live scope", s.name));
}

/// The settings to keep when the window closes: the user's, not an open session's.
pub fn prefs_to_keep(app: &HusbbApp) -> Prefs {
    match &app.session {
        Some(s) => setup_file::merged(&app.prefs, (*s.prefs_before).clone()),
        None => app.prefs.clone(),
    }
}

/// Feeds the session's records to the statistics and the trend, as many as fit in a few
/// milliseconds per frame; from the start again when the measurements or the processing change.
pub fn analyse(app: &mut HusbbApp, ctx: &egui::Context) {
    let cfg = app.proc_cfg();
    let Some(s) = &mut app.session else { return };
    let basis = (cfg, app.prefs.items.clone(), app.prefs.limits.clone());
    if s.basis.as_ref() != Some(&basis) {
        s.basis = Some(basis);
        s.analysed = 0;
        app.pipe.reset_stats();
        app.pipe.trend.clear();
        app.limits.reset_counts();
    }
    let start = Instant::now();
    while s.analysed < app.pipe.history.len() && start.elapsed() < Duration::from_millis(12) {
        let st = &app.pipe.history[s.analysed];
        let (f, t) = (st.frame.clone(), session::seconds_between(s.t0, st.at));
        let d = app.pipe.derive_raw(&f, &cfg);
        app.pipe.add_values(&d, t, &app.prefs.items, cfg.per_cycle);
        app.limits.count(&app.prefs.limits, &app.prefs.items, &d);
        s.analysed += 1;
    }
    if s.analysed < app.pipe.history.len() {
        ctx.request_repaint();
    }
}

/// Measures the whole session again (after "Reset statistics" or "Clear trend").
pub fn reanalyse(app: &mut HusbbApp) {
    if let Some(s) = &mut app.session {
        s.basis = None;
    }
}

/// Opens what was dropped on the window or named on the command line: a session or a setup.
pub fn open_any(app: &mut HusbbApp, path: PathBuf) {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_deref() {
        Some(session::EXTENSION) => open(app, path),
        Some(husbb::figure::EXT | "csv" | "txt" | "tsv") => super::figure_view::open_path(app, &path),
        Some(husbb::figure::SHEET_EXT) => super::figure_view::open_page(app, &path),
        Some("ron") => match setup_file::read(&path) {
            Ok(f) => {
                setup_file::apply(app, f);
                app.remember(&path);
                app.snack(format!("Setup opened: {}", file_name(&path)));
            }
            Err(e) => app.snack(format!("Error: {e}")),
        },
        _ => app.snack(format!(
            "Error: {} is not a HUSBB session (.husbb), setup (.ron), figure (.husbbfig), page of figures (.husbbpage) or data file (.csv)",
            file_name(&path)
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::duration;

    #[test]
    fn durations() {
        assert_eq!(duration(0.35), "350 ms");
        assert_eq!(duration(12.44), "12.4 s");
        assert_eq!(duration(185.0), "3 min 05 s");
        assert_eq!(duration(7620.0), "2 h 07 min");
    }
}
