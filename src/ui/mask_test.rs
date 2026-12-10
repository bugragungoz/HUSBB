//! The mask (pass/fail) test: settings and counters in the Measure tab; the band and the failing
//! samples are drawn on the time screen.

use eframe::egui::{RichText, Ui};
use husbb::mask::{Mask, Tally, Verdict};
use serde::{Deserialize, Serialize};

use super::analysis::{Derived, Source};
use super::icons::Icon;
use super::{HusbbApp, controls, theme, widgets};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaskCfg {
    pub source: Source,
    /// Tolerances in screen divisions: in time (edges may move this much) and in level.
    pub dx_div: f64,
    pub dy_div: f64,
    /// Stop the scope and hold the failing record.
    pub stop_on_fail: bool,
}

impl Default for MaskCfg {
    fn default() -> Self {
        Self { source: Source::Ch1, dx_div: 0.2, dy_div: 0.3, stop_on_fail: false }
    }
}

#[derive(Default)]
pub struct MaskTest {
    /// The band and the trace it was made for.
    pub mask: Option<(Mask, Source)>,
    pub enabled: bool,
    pub tally: Tally,
    /// Sequence number of the last tested record and its verdict.
    pub last: Option<(u64, Verdict)>,
    /// Automation: make a mask from this trace with the next record.
    pub auto: Option<Source>,
}

impl MaskTest {
    /// Makes the mask from the trace of `cfg.source` in `d` and starts testing.
    pub fn create(&mut self, cfg: &MaskCfg, d: &Derived) -> Result<(), String> {
        let tr = d.trace(cfg.source).ok_or_else(|| format!("{} is off", cfg.source.label()))?;
        let tb = d.frame.settings.timebase.max(d.dt);
        let m = Mask::around(&tr.volts, d.t0, d.dt, cfg.dx_div * tb, cfg.dy_div * tr.vdiv).ok_or("the record is empty")?;
        self.mask = Some((m, cfg.source));
        self.tally = Tally::default();
        self.last = None;
        self.enabled = true;
        Ok(())
    }

    /// Tests a new record. Returns `Some(true)` when it failed.
    pub fn check(&mut self, d: &Derived) -> Option<bool> {
        if !self.enabled {
            return None;
        }
        let (m, src) = self.mask.as_ref()?;
        let tr = d.trace(*src)?;
        let v = m.test(&tr.volts, d.t0, d.dt);
        if v.checked == 0 {
            return None;
        }
        self.tally.add(&v);
        let failed = !v.failures.is_empty();
        self.last = Some((d.frame.seq, v));
        Some(failed)
    }

    /// Failing samples of the record `seq`, if it is the one tested last.
    pub fn failures(&self, seq: u64) -> &[usize] {
        match &self.last {
            Some((s, v)) if *s == seq => &v.failures,
            _ => &[],
        }
    }

    /// One line for the screen's top tags.
    pub fn tag(&self) -> Option<(String, bool)> {
        if !self.enabled || self.mask.is_none() {
            return None;
        }
        let t = &self.tally;
        Some((format!("Mask {}/{} failed", t.failed, t.tested), t.failed > 0))
    }
}

/// The Measure tab's section.
pub fn section(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>) {
    let summary = match (&app.mask.mask, app.mask.enabled) {
        (None, _) => "off".to_string(),
        (Some(_), false) => "paused".to_string(),
        (Some(_), true) => format!("{} failed", app.mask.tally.failed),
    };
    let mut msg: Option<String> = None;
    widgets::section(ui, "mask", "Mask test", Some(&summary), false, |ui| {
        let t = theme::p();
        let cfg = &mut app.prefs.mask;
        let test = &mut app.mask;
        widgets::row(ui, "Trace", |ui| {
            widgets::segmented(ui, &mut cfg.source, &[(Source::Ch1, "CH1"), (Source::Ch2, "CH2"), (Source::Math, "MATH")]);
        });
        widgets::row(ui, "Tolerance X", |ui| {
            if let Some(v) = controls::num_entry(ui, "mask_dx", Some(cfg.dx_div), "", 80.0, true) {
                cfg.dx_div = v.clamp(0.0, 5.0);
            }
            ui.label(RichText::new("div").size(12.0).color(t.muted));
        });
        widgets::row(ui, "Tolerance Y", |ui| {
            if let Some(v) = controls::num_entry(ui, "mask_dy", Some(cfg.dy_div), "", 80.0, true) {
                cfg.dy_div = v.clamp(0.0, 8.0);
            }
            ui.label(RichText::new("div").size(12.0).color(t.muted));
        });
        ui.horizontal_wrapped(|ui| {
            let label = format!("Make from {}", cfg.source.label());
            if widgets::button_ex(ui, Some(Icon::Plus), &label, d.is_some(), false)
                .on_hover_text("A band around the trace on screen, widened by the tolerances")
                .clicked()
                && let Some(d) = d
                && let Err(e) = test.create(cfg, d)
            {
                msg = Some(format!("Error: {e}"));
            }
            if widgets::button(ui, Some(Icon::Folder), "Load...").clicked()
                && let Some(path) = rfd::FileDialog::new().add_filter("Mask", &["csv"]).pick_file()
            {
                match Mask::read_csv(&path) {
                    Ok(m) => {
                        test.mask = Some((m, cfg.source));
                        test.tally = Tally::default();
                        test.last = None;
                        test.enabled = true;
                        msg = Some(format!("Mask loaded for {}", cfg.source.label()));
                    }
                    Err(e) => msg = Some(format!("Error: {e}")),
                }
            }
            if let Some((m, _)) = &test.mask
                && widgets::button(ui, Some(Icon::SaveAs), "Save...").clicked()
                && let Some(path) = rfd::FileDialog::new().set_file_name("mask.csv").add_filter("Mask", &["csv"]).save_file()
            {
                msg = Some(match m.write_csv(&path) {
                    Ok(()) => format!("Saved {}", path.display()),
                    Err(e) => format!("Error: {e}"),
                });
            }
            if test.mask.is_some() && widgets::button(ui, Some(Icon::Trash), "Remove").clicked() {
                *test = MaskTest::default();
            }
        });
        if let Some((_, src)) = &test.mask {
            let src = *src;
            widgets::row(ui, "Test", |ui| {
                widgets::toggle(ui, &mut test.enabled);
                ui.label(RichText::new(format!("each new record of {}", src.label())).size(12.0).color(t.muted));
            });
            widgets::row(ui, "On failure", |ui| {
                widgets::check(ui, &mut cfg.stop_on_fail, "stop and hold");
            });
            let tally = &test.tally;
            let last = match &test.last {
                Some((_, v)) if v.pass() => ("PASS".to_string(), t.run),
                Some((_, v)) => (format!("FAIL, {} samples outside", v.failures.len()), t.stop),
                None => ("--".to_string(), t.muted),
            };
            widgets::value_row(ui, "Last record", &last.0, last.1);
            widgets::value_row(ui, "Tested", &tally.tested.to_string(), t.ink);
            widgets::value_row(ui, "Passed", &tally.passed().to_string(), t.run);
            widgets::value_row(ui, "Failed", &format!("{}  ({:.2}%)", tally.failed, 100.0 * tally.fail_rate()), if tally.failed > 0 { t.stop } else { t.ink });
            if widgets::button(ui, Some(Icon::Reset), "Reset counts").clicked() {
                test.tally = Tally::default();
                test.last = None;
            }
        }
        widgets::caption(ui, "Records that leave the band fail. X lets edges move in time, Y lets the level move, both in divisions of the screen.");
    });
    if let Some(m) = msg {
        app.snack(m);
    }
}
