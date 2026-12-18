//! Limits on the measurements of the table: a pass or fail for every record, colours in the table,
//! and what to do when a record fails (beep, stop and hold, save it, log it).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, Ui};
use husbb::acquire::Command;
use husbb::limits::{Bounds, Counts, FailLog, Verdict};
use husbb::measure::{parse_si, si_sig};
use serde::{Deserialize, Serialize};

use super::analysis::{Derived, MeasItem};
use super::icons::Icon;
use super::{APP_NAME, Held, HusbbApp, MODEL, file_stem, theme, widgets, write_derived_csv};

/// Most records saved as files in one run; after this, failures are only counted and logged.
const MAX_SAVED: u64 = 1000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LimitCfg {
    pub enabled: bool,
    /// Bounds by measurement; kept while a measurement is out of the table.
    pub rules: Vec<(MeasItem, Bounds)>,
    pub beep: bool,
    /// Stop the scope and hold the failing record.
    pub stop: bool,
    pub save_csv: bool,
    pub save_png: bool,
    pub log: bool,
}

impl Default for LimitCfg {
    fn default() -> Self {
        Self { enabled: true, rules: Vec::new(), beep: false, stop: false, save_csv: false, save_png: false, log: false }
    }
}

impl LimitCfg {
    pub fn bounds(&self, item: &MeasItem) -> Option<Bounds> {
        self.rules.iter().find(|(i, _)| i == item).map(|(_, b)| *b).filter(Bounds::is_set)
    }

    pub fn set(&mut self, item: MeasItem, b: Bounds) {
        self.rules.retain(|(i, _)| *i != item);
        if b.is_set() {
            self.rules.push((item, b.sorted()));
        }
    }

    /// Whether a measurement of `items` has a limit and testing is on.
    pub fn active(&self, items: &[MeasItem]) -> bool {
        self.enabled && items.iter().any(|i| self.bounds(i).is_some())
    }

    /// How a measurement of `d` stands against its limit; `None` without a limit, and a
    /// missing value is `Some(None)`.
    pub fn verdict(&self, item: &MeasItem, d: &Derived) -> Option<Option<Verdict>> {
        if !self.enabled {
            return None;
        }
        let b = self.bounds(item)?;
        Some(d.value(item).filter(|v| v.is_finite()).map(|v| b.check(v)))
    }
}

/// A measurement outside its limit, or without a value.
pub struct Failure {
    pub item: MeasItem,
    pub value: Option<f64>,
    pub bounds: Bounds,
    pub unit: &'static str,
}

impl Failure {
    pub fn text(&self) -> String {
        match self.value {
            Some(v) => format!("{} {}", self.item.label(), self.bounds.explain(v, self.unit)),
            None => format!("{}: no value", self.item.label()),
        }
    }
}

#[derive(Default)]
pub struct LimitTest {
    pub records: Counts,
    pub per_item: HashMap<MeasItem, Counts>,
    /// The limits the counts were made with: changed limits start new counts.
    counted_with: Option<Vec<(MeasItem, Bounds)>>,
    log: Option<FailLog>,
    saved: u64,
    last_beep: Option<Instant>,
    /// The latest failure, with the time.
    pub last_fail: Option<String>,
    warned_no_folder: bool,
}

impl LimitTest {
    pub fn reset_counts(&mut self) {
        self.records = Counts::default();
        self.per_item.clear();
        self.last_fail = None;
    }

    /// Tests `d` against the limits and counts it. `None` when nothing was tested; otherwise the
    /// failures, empty when the record passed.
    pub fn count(&mut self, cfg: &LimitCfg, items: &[MeasItem], d: &Derived) -> Option<Vec<Failure>> {
        if !cfg.active(items) {
            return None;
        }
        if self.counted_with.as_ref() != Some(&cfg.rules) {
            self.reset_counts();
            self.counted_with = Some(cfg.rules.clone());
        }
        let mut fails = Vec::new();
        for item in items {
            let Some(bounds) = cfg.bounds(item) else { continue };
            let value = d.value(item).filter(|v| v.is_finite());
            let failed = value.is_none_or(|v| bounds.check(v).failed());
            self.per_item.entry(*item).or_default().add(failed);
            if failed {
                fails.push(Failure { item: *item, value, bounds, unit: d.unit_of(item) });
            }
        }
        self.records.add(!fails.is_empty());
        Some(fails)
    }

    /// One line for the screen's top tags.
    pub fn tag(&self, cfg: &LimitCfg, items: &[MeasItem]) -> Option<(String, bool)> {
        cfg.active(items).then(|| (format!("Limits {}/{} failed", self.records.failed, self.records.tested), self.records.failed > 0))
    }
}

#[cfg(windows)]
fn beep() {
    use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION;
    // SAFETY: plays the system's warning sound; no pointers are passed
    unsafe {
        MessageBeep(MB_ICONEXCLAMATION);
    }
}

#[cfg(not(windows))]
fn beep() {}

/// Tests a new live record and does what the settings ask when it fails.
pub fn on_record(app: &mut HusbbApp, ctx: &egui::Context, d: &Derived) {
    let Some(fails) = app.limits.count(&app.prefs.limits, &app.prefs.items, d) else { return };
    let Some(first) = fails.first() else { return };
    let cfg = app.prefs.limits.clone();
    let mut text = first.text();
    if fails.len() > 1 {
        text += &format!(" (and {} more)", fails.len() - 1);
    }
    app.limits.last_fail = Some(format!("{}  {text}", chrono::Local::now().format("%H:%M:%S")));
    if cfg.beep && app.limits.last_beep.is_none_or(|t| t.elapsed() > Duration::from_millis(900)) {
        beep();
        app.limits.last_beep = Some(Instant::now());
    }
    let mut problems = Vec::new();
    if cfg.log || cfg.save_csv || cfg.save_png {
        match app.prefs.export_dir.clone() {
            None if !app.limits.warned_no_folder => {
                app.limits.warned_no_folder = true;
                problems.push("choose an export folder in Settings to save failures".to_string());
            }
            None => {}
            Some(dir) => {
                if cfg.log {
                    if app.limits.log.is_none() {
                        match FailLog::start(&dir, &format!("{APP_NAME}_{MODEL}")) {
                            Ok(l) => app.limits.log = Some(l),
                            Err(e) => problems.push(format!("log: {e}")),
                        }
                    }
                    if let Some(log) = &mut app.limits.log {
                        for f in &fails {
                            if let Err(e) = log.row(app.pipe.records, &f.item.label(), f.value, f.unit, &f.bounds) {
                                problems.push(format!("log: {e}"));
                                app.limits.log = None;
                                break;
                            }
                        }
                    }
                }
                if (cfg.save_csv || cfg.save_png) && app.limits.saved < MAX_SAVED {
                    app.limits.saved += 1;
                    let base = dir.join(format!("{}_fail{:04}", file_stem(), app.limits.saved));
                    if cfg.save_csv
                        && let Err(e) = write_derived_csv(&base.with_extension("csv"), d, app.prefs.show, &app.prefs.csv)
                    {
                        problems.push(format!("CSV: {e}"));
                    }
                    if cfg.save_png {
                        app.save_png(ctx, base.with_extension("png"), Some(app.screen_rect), false);
                    }
                    if app.limits.saved == MAX_SAVED {
                        problems.push(format!("{MAX_SAVED} failing records saved; later ones are only counted"));
                    }
                }
            }
        }
    }
    let mut msg = format!("Limit failed: {text}");
    if cfg.stop && app.hold.is_none() {
        app.acq.send(Command::Stop);
        app.hold = Some(Held::Snapshot(Box::new(d.clone())));
        msg += "; the scope is stopped and the record held";
    }
    if !problems.is_empty() {
        msg = format!("Error: {msg} ({})", problems.join(", "));
    }
    app.snack(msg);
}

/// A limit as typed: `1.5k`, `20m`, `3.3` (the unit may be typed too). Returns `Some(None)` when
/// the field was emptied, `None` while nothing was committed.
fn bound_entry(ui: &mut Ui, id_salt: impl std::hash::Hash + std::fmt::Debug, current: Option<f64>, unit: &str) -> Option<Option<f64>> {
    let id = ui.make_persistent_id(id_salt);
    let shown = current.map_or(String::new(), |v| si_sig(v, unit, 6, true));
    let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| shown.clone());
    // sized explicitly: in a grid a text field would shrink to the column of the first frame
    let size = egui::vec2(68.0, ui.spacing().interact_size.y);
    let resp = ui.add_sized(size, egui::TextEdit::singleline(&mut text).font(theme::mono(12.0)).hint_text("none"));
    let mut out = None;
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    } else {
        if resp.lost_focus() && text != shown && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            let t = text.trim();
            out = if t.is_empty() { Some(None) } else { parse_si(t, unit).map(Some) };
        }
        ui.data_mut(|d| d.remove::<String>(id));
    }
    out
}

/// The Measure tab's section: a low and a high limit for every measurement of the table.
pub fn section(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>) {
    let items = app.prefs.items.clone();
    let set = items.iter().filter(|i| app.prefs.limits.bounds(i).is_some()).count();
    let summary = match (set, app.prefs.limits.enabled) {
        (0, _) => "off".to_string(),
        (_, false) => "paused".to_string(),
        _ => format!("{} failed", app.limits.records.failed),
    };
    let mut reset = false;
    widgets::section(ui, "limits", "Limits", Some(&summary), false, |ui| {
        let t = theme::p();
        let cfg = &mut app.prefs.limits;
        let test = &app.limits;
        if items.is_empty() {
            widgets::caption(ui, "Add measurements to the table first.");
            return;
        }
        egui::Grid::new("limit_grid").num_columns(4).spacing([5.0, 4.0]).show(ui, |ui| {
            for h in ["Measurement", "Low", "High", "Failed"] {
                ui.label(widgets::small_label(h));
            }
            ui.end_row();
            for item in &items {
                let unit = d.map_or_else(|| item.kind.unit("V"), |d| d.unit_of(item));
                let mut b = cfg.bounds(item).unwrap_or_default();
                let color = match d.and_then(|d| cfg.verdict(item, d)) {
                    Some(Some(Verdict::Pass)) => t.run,
                    Some(_) => t.stop,
                    None => t.ink,
                };
                ui.label(RichText::new(item.label()).size(12.0).color(color)).on_hover_text(format!("Unit: {unit}"));
                let lo = bound_entry(ui, ("limit_lo", item), b.lo, unit);
                let hi = bound_entry(ui, ("limit_hi", item), b.hi, unit);
                if lo.is_some() || hi.is_some() {
                    b.lo = lo.unwrap_or(b.lo);
                    b.hi = hi.unwrap_or(b.hi);
                    cfg.set(*item, b);
                }
                let failed = match (cfg.bounds(item), test.per_item.get(item)) {
                    (Some(_), Some(c)) => (c.failed.to_string(), if c.failed > 0 { t.stop } else { t.muted }),
                    (Some(_), None) => ("0".to_string(), t.muted),
                    (None, _) => (String::new(), t.muted),
                };
                ui.label(RichText::new(failed.0).font(theme::mono(12.0)).color(failed.1));
                ui.end_row();
            }
        });
        widgets::row(ui, "Test", |ui| {
            widgets::toggle(ui, &mut cfg.enabled);
            ui.label(RichText::new("each new record").size(12.0).color(t.muted));
        });
        ui.label(widgets::small_label("When a record fails"));
        if cfg!(windows) {
            widgets::check(ui, &mut cfg.beep, "beep");
        }
        widgets::check(ui, &mut cfg.stop, "stop the scope and hold the record");
        widgets::check(ui, &mut cfg.save_csv, "save the record (CSV)");
        widgets::check(ui, &mut cfg.save_png, "save the screen (PNG)");
        widgets::check(ui, &mut cfg.log, "log the failing values (CSV)");
        if (cfg.save_csv || cfg.save_png || cfg.log) && app.prefs.export_dir.is_none() {
            widgets::caption(ui, "Files go to the export folder: choose one in Settings.");
        }
        if cfg.active(&items) {
            let r = &test.records;
            widgets::value_row(ui, "Tested", &r.tested.to_string(), t.ink);
            widgets::value_row(ui, "Failed", &format!("{}  ({:.2}%)", r.failed, 100.0 * r.fail_rate()), if r.failed > 0 { t.stop } else { t.ink });
            if let Some(last) = &test.last_fail {
                ui.label(RichText::new(last).size(12.0).color(t.stop));
            }
            if let Some(log) = &test.log {
                // a caption wraps; a value row would widen the dock to the file name
                widgets::caption(ui, format!("Logging to {}", log.path.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned())));
            }
            reset = widgets::button(ui, Some(Icon::Reset), "Reset counts").clicked();
        }
        widgets::caption(
            ui,
            "Type values like 1.5k, 20m or 3.3; leave a field empty for no limit. A record fails when a measurement with a limit is outside it or cannot be made.",
        );
    });
    if reset {
        app.limits.reset_counts();
        super::session_file::reanalyse(app);
    }
}
