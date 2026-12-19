//! The spectrum screen: dBV against frequency (linear or log), peaks of the main source, harmonic
//! distortion and noise figures, hover readout, wheel zoom on the frequency axis and a right-click
//! menu (zoom to the harmonics, window, combining, copy, export).

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2};

use husbb::measure::{ceil_125, si};
use husbb::spectrum::{Combine, Spectrum, Window, db};

use super::analysis::{Derived, FftCfg};
use super::screen::{ScreenAction, text_panel};
use super::theme;

#[derive(Default)]
pub struct SpecView {
    /// Visible frequency window; `None` is 0 .. Nyquist.
    pub window: Option<(f64, f64)>,
    /// Spectrogram image (built by the app from the pipeline's rows).
    pub waterfall_tex: Option<egui::TextureHandle>,
}

const LEFT: f32 = 58.0;
const RIGHT: f32 = 16.0;
const TOP: f32 = 30.0;
const BOTTOM: f32 = 24.0;
const DB_DIVS: f64 = 10.0;
const DB_PER_DIV: f64 = 10.0;

struct Axis {
    plot: Rect,
    f0: f64,
    f1: f64,
    log: bool,
    top_db: f64,
}

impl Axis {
    fn x(&self, f: f64) -> f32 {
        let u = if self.log {
            let (a, b) = (self.f0.max(1e-9).log10(), self.f1.log10());
            (f.max(1e-9).log10() - a) / (b - a)
        } else {
            (f - self.f0) / (self.f1 - self.f0)
        };
        self.plot.left() + u as f32 * self.plot.width()
    }
    fn f(&self, x: f32) -> f64 {
        let u = ((x - self.plot.left()) / self.plot.width()) as f64;
        if self.log {
            let (a, b) = (self.f0.max(1e-9).log10(), self.f1.log10());
            10f64.powf(a + u * (b - a))
        } else {
            self.f0 + u * (self.f1 - self.f0)
        }
    }
    fn y(&self, level_db: f64) -> f32 {
        let u = (self.top_db - level_db) / (DB_DIVS * DB_PER_DIV);
        self.plot.top() + (u.clamp(-0.02, 1.02) as f32) * self.plot.height()
    }
}

/// The fundamental of the main source: from the distortion figures, or its measured frequency.
fn fundamental(d: &Derived, cfg: &FftCfg) -> Option<f64> {
    d.distortion.as_ref().map(|x| x.f0).or_else(|| d.meas.get(&cfg.main).and_then(|m| m.freq)).filter(|f| f.is_finite() && *f > 0.0)
}

/// The frequency window that shows `f0` and its first ten harmonics.
fn harmonic_window(f0: f64, nyq: f64, log: bool, fmin: f64) -> Option<(f64, f64)> {
    let w = if log { ((f0 / 2.0).max(fmin), (f0 * 20.0).min(nyq)) } else { (0.0, (f0 * 10.5).min(nyq)) };
    (w.1 > w.0 && w.1 < nyq * 0.999).then_some(w)
}

/// The right-click menu of the spectrum; returns what the app has to do (copy, export).
fn context_menu(ui: &mut egui::Ui, d: &Derived, cfg: &mut FftCfg, st: &mut SpecView, nyq: f64, fmin: f64) -> Option<ScreenAction> {
    let mut action = None;
    ui.set_min_width(230.0);
    let f0 = fundamental(d, cfg);
    let window = f0.and_then(|f| harmonic_window(f, nyq, cfg.log_freq, fmin));
    let tip = f0.map_or_else(|| "No fundamental found".to_string(), |f| format!("{} and its harmonics up to the 10th", si(f, "Hz")));
    if ui.add_enabled(window.is_some(), egui::Button::new("Zoom to the harmonics")).on_hover_text(tip).clicked() {
        st.window = window;
        ui.close();
    }
    if ui.add_enabled(st.window.is_some(), egui::Button::new("Whole span").shortcut_text("Double-click")).clicked() {
        st.window = None;
        ui.close();
    }
    ui.separator();
    if ui.add(egui::Button::new("Log frequency axis").selected(cfg.log_freq)).clicked() {
        cfg.log_freq = !cfg.log_freq;
        st.window = None;
        ui.close();
    }
    ui.menu_button("Window", |ui| {
        for w in Window::ALL {
            if ui.add(egui::Button::new(w.label()).selected(cfg.window == w)).clicked() {
                cfg.window = w;
                ui.close();
            }
        }
    });
    ui.menu_button("Combine", |ui| {
        for (c, label) in [
            (Combine::Off, "Off"),
            (Combine::Average(4), "Average 4"),
            (Combine::Average(16), "Average 16"),
            (Combine::Average(64), "Average 64"),
            (Combine::PeakHold, "Peak hold"),
        ] {
            if ui.add(egui::Button::new(label).selected(cfg.combine == c)).clicked() {
                cfg.combine = c;
                ui.close();
            }
        }
    });
    ui.menu_button("Peaks listed", |ui| {
        for n in [0usize, 3, 5, 10] {
            let label = if n == 0 { "None".to_string() } else { n.to_string() };
            if ui.add(egui::Button::new(label).selected(cfg.peaks == n)).clicked() {
                cfg.peaks = n;
                ui.close();
            }
        }
    });
    ui.separator();
    if ui.button("Send to figure").on_hover_text("The spectrum in a figure for a report, with its peaks and distortion").clicked() {
        action = Some(ScreenAction::SpectrumToFigure);
        ui.close();
    }
    if ui.button("Copy screen").clicked() {
        action = Some(ScreenAction::Copy);
        ui.close();
    }
    if ui.add(egui::Button::new("Export").shortcut_text("E")).clicked() {
        action = Some(ScreenAction::Export);
        ui.close();
    }
    action
}

/// Paints the spectra of `d`; returns the screen rectangle and what its menu asked for.
pub fn show(ui: &mut egui::Ui, d: &Derived, cfg: &mut FftCfg, st: &mut SpecView, left_tags: &[(String, Color32)], with_hover: bool) -> (Rect, Option<ScreenAction>) {
    let (resp, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let outer = resp.rect;
    p.rect_filled(outer, CornerRadius::ZERO, theme::p().screen);
    let waterfall = cfg.waterfall && !cfg.log_freq && st.waterfall_tex.is_some();
    let wf_h = if waterfall { (outer.height() * 0.38).max(60.0) } else { 0.0 };
    let plot = Rect::from_min_max(outer.min + vec2(LEFT, TOP), outer.max - vec2(RIGHT, BOTTOM + wf_h));
    let spectra: Vec<&(super::analysis::Source, Spectrum)> = d.spectra.iter().filter(|(s, _)| cfg.show[s.index()]).collect();
    let Some(nyq) = d.spectra.first().map(|(_, s)| s.nyquist()) else {
        p.text(plot.center(), Align2::CENTER_CENTER, "No spectrum: turn on a channel", FontId::new(14.0, theme::medium()), theme::p().muted);
        return (outer, None);
    };
    let df = d.spectra[0].1.df;
    let fmin_log = df.max(1e-9);
    let (mut f0, mut f1) = st.window.unwrap_or((if cfg.log_freq { fmin_log } else { 0.0 }, nyq));
    if cfg.log_freq {
        f0 = f0.max(fmin_log);
    }
    if f1.is_nan() || f1 <= f0 {
        (f0, f1) = (0.0, nyq);
        st.window = None;
    }
    let mut ax = Axis { plot, f0, f1, log: cfg.log_freq, top_db: cfg.ref_db };

    // wheel: zoom frequency around the pointer; Shift+wheel: move the dB scale
    if let Some(ptr) = resp.hover_pos().filter(|pt| plot.contains(*pt)) {
        let scroll = super::widgets::wheel(ui);
        let shift = ui.input(|i| i.modifiers.shift);
        if scroll.abs() > 0.5 {
            if shift {
                cfg.ref_db = (cfg.ref_db + if scroll > 0.0 { 10.0 } else { -10.0 }).clamp(-80.0, 60.0);
            } else {
                let k = (1.0 - scroll as f64 * 0.0015).clamp(0.5, 2.0);
                let at = ax.f(ptr.x);
                let lo_lim = if cfg.log_freq { fmin_log } else { 0.0 };
                let (a, b) = if cfg.log_freq {
                    let (la, lb, lat) = (f0.log10(), f1.log10(), at.log10());
                    let span = ((lb - la) * k).clamp(0.3, (nyq.log10() - lo_lim.log10()).max(0.3));
                    let a = (lat - (lat - la) * span / (lb - la)).clamp(lo_lim.log10(), nyq.log10() - span);
                    (10f64.powf(a), 10f64.powf(a + span))
                } else {
                    let span = ((f1 - f0) * k).clamp(df * 20.0, nyq);
                    let a = (at - (at - f0) * span / (f1 - f0)).clamp(0.0, nyq - span);
                    (a, a + span)
                };
                st.window = if (b - a) >= (nyq - lo_lim) * 0.999 { None } else { Some((a, b)) };
            }
        }
    }
    if resp.dragged_by(egui::PointerButton::Primary)
        && let Some((a, b)) = st.window
        && !cfg.log_freq
    {
        let shift = -(resp.drag_delta().x / plot.width()) as f64 * (b - a);
        let span = b - a;
        let a2 = (a + shift).clamp(0.0, nyq - span);
        st.window = Some((a2, a2 + span));
    }
    if resp.double_clicked() {
        st.window = None;
    }
    let mut action = None;
    resp.context_menu(|ui| action = context_menu(ui, d, cfg, st, nyq, fmin_log));
    if let Some((a, b)) = st.window {
        (ax.f0, ax.f1) = (a, b);
    }

    grid(&p, &ax);
    if waterfall && let Some(tex) = &st.waterfall_tex {
        let r = Rect::from_min_max(pos2(plot.left(), plot.bottom() + BOTTOM), pos2(plot.right(), outer.bottom() - 6.0));
        let (u0, u1) = ((ax.f0 / nyq) as f32, (ax.f1 / nyq) as f32);
        p.image(tex.id(), r, Rect::from_min_max(pos2(u0, 0.0), pos2(u1, 1.0)), Color32::WHITE);
        p.rect_stroke(r, 0.0, Stroke::new(1.0, theme::p().grid_axis), StrokeKind::Outside);
        p.text(pos2(r.left() - 6.0, r.top()), Align2::RIGHT_TOP, "old", theme::mono(10.0), theme::p().faint);
        p.text(pos2(r.left() - 6.0, r.bottom()), Align2::RIGHT_BOTTOM, "new", theme::mono(10.0), theme::p().faint);
    }
    let clip = p.with_clip_rect(plot.expand(1.0));
    for (src, s) in &spectra {
        let pts = decimated(s, &ax);
        if pts.len() >= 2 {
            clip.line(pts, Stroke::new(1.2, src.color()));
        }
    }
    // peaks of the main source. A short plot keeps only the lines that matter most (the
    // panel never covers more than about two thirds of it) and numbers that would overlap
    // are left out; the markers themselves always stay.
    let main = d.spectra.iter().find(|(s, _)| *s == cfg.main);
    // (priority, line): 0 is shown first, higher numbers are dropped first
    let mut lines: Vec<(u8, String, Color32)> = Vec::new();
    if let Some((src, s)) = main {
        let ink = theme::p().ink;
        let floor = cfg.ref_db - DB_DIVS * DB_PER_DIV;
        let peaks = s.peaks(cfg.peaks, floor + 10.0);
        if !peaks.is_empty() {
            lines.push((0, format!("Peaks {}", src.display()), src.color()));
        }
        let mut taken: Vec<Rect> = Vec::new();
        for (k, pk) in peaks.iter().enumerate() {
            let x = ax.x(pk.freq);
            if x >= plot.left() && x <= plot.right() {
                let y = ax.y(db(pk.vrms));
                clip.add(Shape::convex_polygon(vec![pos2(x - 4.0, y - 10.0), pos2(x + 4.0, y - 10.0), pos2(x, y - 3.0)], ink, Stroke::NONE));
                let label = Rect::from_center_size(pos2(x, y - 18.0), vec2(10.0, 12.0));
                if !taken.iter().any(|r| r.intersects(label)) {
                    clip.text(pos2(x, y - 12.0), Align2::CENTER_BOTTOM, format!("{}", k + 1), theme::mono(10.5), ink);
                    taken.push(label);
                }
            }
            lines.push((if k < 3 { 1 } else { 3 }, format!("{}  {:>9}  {:>7.1} dBV", k + 1, si(pk.freq, "Hz"), db(pk.vrms)), ink));
        }
        if d.distortion.is_none() && !peaks.is_empty() {
            lines.push((4, String::new(), ink));
            lines.push((4, format!("THD: show {} periods or more", s.min_periods()), theme::p().faint));
        }
        if let Some(dist) = &d.distortion {
            lines.push((2, String::new(), ink));
            lines.push((4, format!("f0     {}", si(dist.f0, "Hz")), theme::p().muted));
            lines.push((2, format!("THD    {:.3}%  ({:.1} dB)", 100.0 * dist.thd, 20.0 * dist.thd.max(1e-12).log10()), ink));
            let dbc: Vec<String> = dist.harmonic_levels.iter().take(4).enumerate().map(|(k, h)| format!("H{} {:.0}", k + 2, db(*h) - db(dist.fundamental))).collect();
            if !dbc.is_empty() {
                lines.push((5, format!("dBc    {}", dbc.join("  ")), theme::p().muted));
            }
            if dist.thd < 0.1 {
                lines.push((4, format!("THD+N  {:.3}%", 100.0 * dist.thd_n), ink));
                lines.push((5, format!("SFDR   {:.1} dB", dist.sfdr_db), ink));
                lines.push((5, format!("SNR    {:.1} dB", dist.snr_db), ink));
                lines.push((5, format!("SINAD  {:.1} dB", dist.sinad_db), ink));
                lines.push((5, format!("ENOB   {:.2} bit", dist.enob), ink));
            } else {
                lines.push((5, "SNR, SINAD, ENOB: for sine waves".to_string(), theme::p().faint));
            }
        }
    }
    let room = ((plot.height() * 0.68 - 10.0) / PANEL_LINE).floor().max(0.0) as usize;
    let shown = fit_lines(&lines, room);
    if shown.len() >= 2 {
        text_panel(&p, plot.right_top() + vec2(-6.0, 6.0), Align2::RIGHT_TOP, &shown);
    }
    // top line
    let y = outer.top() + TOP / 2.0;
    let mut x = plot.left();
    let tag = |p: &egui::Painter, x: f32, text: &str, c: Color32| -> f32 {
        let g = p.layout_no_wrap(text.to_string(), FontId::new(11.0, theme::mono_bold()), c);
        let r = Align2::LEFT_CENTER.anchor_size(pos2(x, y), g.size() + vec2(12.0, 6.0));
        p.rect_filled(r, CornerRadius::same(2), theme::p().field);
        p.galley(r.min + vec2(6.0, 3.0), g, c);
        r.right() + 6.0
    };
    x = tag(&p, x, "FFT", theme::p().ink);
    for (s, c) in left_tags {
        x = tag(&p, x, s, *c);
    }
    let s0 = &d.spectra[0].1;
    let info = format!("{}  RBW {}  Δf {}", s0.window.label(), si(s0.rbw, "Hz"), si(s0.df, "Hz"));
    let _ = tag(&p, x, &info, theme::p().muted);
    if d.spectra_averaged > 0 {
        p.text(pos2(plot.right(), y), Align2::RIGHT_CENTER, format!("{} spectra", d.spectra_averaged), theme::mono(11.0), theme::p().muted);
    }
    if with_hover {
        hover(&p, &ax, &spectra, resp.hover_pos());
    }
    (outer, action)
}

/// Points of a spectrum, keeping the highest bin per pixel column (peaks stay visible).
fn decimated(s: &Spectrum, ax: &Axis) -> Vec<Pos2> {
    let mut cols: Vec<(f32, f64)> = Vec::new();
    for (i, &v) in s.vrms.iter().enumerate().skip(1) {
        let f = i as f64 * s.df;
        if f < ax.f0 - s.df || f > ax.f1 + s.df {
            continue;
        }
        let x = ax.x(f).round();
        let level = db(v);
        match cols.last_mut() {
            Some((lx, l)) if *lx == x => *l = l.max(level),
            _ => cols.push((x, level)),
        }
    }
    cols.into_iter().map(|(x, l)| pos2(x, ax.y(l))).collect()
}

fn grid(p: &egui::Painter, ax: &Axis) {
    let r = ax.plot;
    let font = theme::mono(10.5);
    let every = if r.height() / DB_DIVS as f32 >= 15.0 { 1 } else { 2 };
    for j in 0..=DB_DIVS as i32 {
        let level = ax.top_db - j as f64 * DB_PER_DIV;
        let y = ax.y(level);
        if j > 0 && j < DB_DIVS as i32 {
            p.extend(Shape::dotted_line(&[pos2(r.left(), y), pos2(r.right(), y)], theme::p().grid_axis, 4.0, 0.6));
        }
        if j % every == 0 {
            p.text(pos2(r.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{level:.0}"), font.clone(), theme::p().faint);
        }
    }
    p.text(pos2(r.left() - 6.0, r.top() - 14.0), Align2::RIGHT_CENTER, "dBV", font.clone(), theme::p().faint);
    if ax.log {
        let mut decade = 10f64.powf(ax.f0.log10().floor());
        while decade <= ax.f1 {
            for m in 1..10 {
                let f = decade * m as f64;
                if f < ax.f0 || f > ax.f1 {
                    continue;
                }
                let x = ax.x(f);
                let color = if m == 1 { theme::p().grid_axis } else { theme::p().grid };
                p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, color));
                if m == 1 || ((m == 2 || m == 5) && r.width() > 500.0) {
                    p.text(pos2(x, r.bottom() + 4.0), Align2::CENTER_TOP, si(f, "Hz"), font.clone(), theme::p().faint);
                }
            }
            decade *= 10.0;
        }
    } else {
        let step = ceil_125((ax.f1 - ax.f0) / 10.0);
        let mut k = (ax.f0 / step).ceil() as i64;
        while k as f64 * step <= ax.f1 + 1e-9 {
            let f = k as f64 * step;
            let x = ax.x(f);
            p.extend(Shape::dotted_line(&[pos2(x, r.top()), pos2(x, r.bottom())], theme::p().grid_axis, 4.0, 0.6));
            p.text(pos2(x, r.bottom() + 4.0), Align2::CENTER_TOP, if f == 0.0 { "0".into() } else { si(f, "Hz") }, font.clone(), theme::p().faint);
            k += 1;
        }
    }
    p.rect_stroke(r, 0.0, Stroke::new(1.0, theme::p().grid_axis), StrokeKind::Outside);
}

fn hover(p: &egui::Painter, ax: &Axis, spectra: &[&(super::analysis::Source, Spectrum)], at: Option<Pos2>) {
    let Some(pos) = at.filter(|pt| ax.plot.contains(*pt)) else { return };
    let f = ax.f(pos.x);
    let mut lines = vec![(format!("f  {}", si(f, "Hz")), theme::p().ink)];
    for (src, s) in spectra {
        let i = (f / s.df).round() as usize;
        if let Some(&v) = s.vrms.get(i) {
            lines.push((format!("{:<4} {:>7.1} dBV  {}", src.display(), db(v), si(v, "V")), src.color()));
        }
    }
    p.line_segment([pos2(pos.x, ax.plot.top()), pos2(pos.x, ax.plot.bottom())], Stroke::new(1.0, theme::p().border));
    let right_side = pos.x + 220.0 < ax.plot.right();
    let below = pos.y < ax.plot.center().y;
    let anchor = pos + vec2(if right_side { 14.0 } else { -14.0 }, if below { 14.0 } else { -14.0 });
    let align = match (right_side, below) {
        (true, true) => Align2::LEFT_TOP,
        (false, true) => Align2::RIGHT_TOP,
        (true, false) => Align2::LEFT_BOTTOM,
        (false, false) => Align2::RIGHT_BOTTOM,
    };
    text_panel(p, anchor, align, &lines);
}

/// Height of one line of `text_panel` (12 px monospace and the gap).
const PANEL_LINE: f32 = 17.0;

/// The lines of a panel that fit in `room` lines: the lowest priorities first, in their
/// original order. A blank separator never ends the panel.
fn fit_lines(lines: &[(u8, String, Color32)], room: usize) -> Vec<(String, Color32)> {
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by_key(|&i| (lines[i].0, i));
    let mut keep: Vec<usize> = order.into_iter().take(room).collect();
    keep.sort_unstable();
    while keep.last().is_some_and(|&i| lines[i].1.is_empty()) {
        keep.pop();
    }
    keep.into_iter().map(|i| (lines[i].1.clone(), lines[i].2)).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn harmonic_window_shows_ten_harmonics_inside_nyquist() {
        assert_eq!(super::harmonic_window(1e3, 625e3, false, 300.0), Some((0.0, 10.5e3)));
        assert_eq!(super::harmonic_window(1e3, 625e3, true, 300.0), Some((500.0, 20e3)));
        // the harmonics fill the whole span already: nothing to zoom to
        assert_eq!(super::harmonic_window(100e3, 625e3, false, 300.0), None);
    }

    use super::*;

    #[test]
    fn panel_keeps_the_important_lines_in_order() {
        let c = Color32::WHITE;
        let line = |p: u8, t: &str| (p, t.to_string(), c);
        let lines = vec![line(0, "Peaks CH1"), line(1, "1"), line(1, "2"), line(1, "3"), line(3, "4"), line(2, ""), line(4, "f0"), line(2, "THD"), line(5, "SNR")];
        let texts = |v: Vec<(String, Color32)>| v.into_iter().map(|(t, _)| t).collect::<Vec<_>>();
        // everything fits
        assert_eq!(texts(fit_lines(&lines, 20)).len(), 9);
        // six lines: header, three peaks, the separator and THD, in their own order
        assert_eq!(texts(fit_lines(&lines, 6)), ["Peaks CH1", "1", "2", "3", "", "THD"]);
        // five: the separator would end the panel, so it goes
        assert_eq!(texts(fit_lines(&lines, 5)), ["Peaks CH1", "1", "2", "3"]);
        assert!(fit_lines(&lines, 0).is_empty());
    }
}
