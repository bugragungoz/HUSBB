//! The spectrum screen: dBV against frequency (linear or log), over the harmonics of the main
//! source or up to half the sample rate, its peaks, harmonic distortion and noise figures, hover
//! readout, wheel zoom on the frequency axis and a right-click menu (span, window, combining,
//! copy, export).

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2};

use husbb::measure::{ceil_125, si};
use husbb::spectrum::{Combine, Spectrum, Window, db};

use super::analysis::{Derived, FftCfg, FftSpan, Purity, level_unit};
use super::harmonics_view::thd_percent;
use super::overview::{self, Strip};
use super::screen::{self, ScreenAction, text_panel};
use super::theme;

#[derive(Default)]
pub struct SpecView {
    /// The frequencies zoomed to by hand; `None` shows the span chosen in the settings.
    pub window: Option<(f64, f64)>,
    /// Where the span that follows the harmonics ends, kept while it suits the signal.
    follow: Option<f64>,
    /// How many records in a row had no tone to follow, and the last one counted.
    lost: (u32, u64),
    /// Spectrogram image (built by the app from the pipeline's rows) and the frequencies it
    /// covers.
    pub waterfall: Option<(egui::TextureHandle, (f64, f64))>,
    /// The harmonic under the pointer, on its bars or in their table, and the one clicked: it
    /// stays when the pointer is elsewhere.
    pub pointed: Option<usize>,
    pub kept: Option<usize>,
    /// How far the wheel has been turned over the bars since the last step of their scale.
    pub(super) turned: f32,
    /// The full height of the bars' scale, and what it counts.
    pub(super) full: f64,
    pub(super) full_of: super::analysis::Level,
}

impl SpecView {
    /// The frequencies shown for `d`; `None` is the whole spectrum.
    pub fn shown(&self, d: &Derived, cfg: &FftCfg) -> Option<(f64, f64)> {
        if self.window.is_some() || cfg.span == FftSpan::Whole {
            return self.window;
        }
        let s = &d.spectra.first()?.1;
        let end = d.tone.map_or(self.follow, |f0| Some(follow_end(f0, self.follow)))?;
        let start = if cfg.log_freq { round_down(end / 24.0).max(s.resolution()) } else { 0.0 };
        (end < 0.9 * s.nyquist() && end > start).then_some((start, end))
    }

    /// Keeps the span that follows the harmonics from record to record: a frequency that wavers
    /// does not move the scale, and a few records without a signal do not either.
    fn keep(&mut self, d: &Derived) {
        if let Some(f0) = d.tone {
            self.follow = Some(follow_end(f0, self.follow));
            self.lost = (0, d.frame.seq);
        } else if self.lost.1 != d.frame.seq {
            self.lost = (self.lost.0 + 1, d.frame.seq);
            if self.lost.0 > 5 {
                self.follow = None;
            }
        }
    }
}

/// Round ends for a frequency scale, times a power of ten.
const ROUND: [f64; 11] = [1.0, 1.2, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0];

/// The round number at or above `f`.
fn round_up(f: f64) -> f64 {
    let decade = 10f64.powf(f.log10().floor());
    ROUND.iter().map(|r| r * decade).find(|r| *r >= f * (1.0 - 1e-9)).unwrap_or(10.0 * decade)
}

/// The round number at or below `f`.
fn round_down(f: f64) -> f64 {
    let decade = 10f64.powf(f.log10().floor());
    ROUND.iter().rev().map(|r| r * decade).find(|r| *r <= f * (1.0 + 1e-9)).unwrap_or(decade)
}

/// Where the span that shows `f0` and its harmonics up to the tenth ends: the end it had, `was`,
/// while that still suits, else a round number.
fn follow_end(f0: f64, was: Option<f64>) -> f64 {
    was.filter(|w| (10.2 * f0..=16.0 * f0).contains(w)).unwrap_or_else(|| round_up(10.5 * f0))
}

pub(super) const LEFT: f32 = 58.0;
pub(super) const RIGHT: f32 = 16.0;
pub(super) const TOP: f32 = 30.0;
pub(super) const BOTTOM: f32 = 24.0;
/// Width of the list of peaks, and the least a plot keeps beside it: in a narrower window the
/// list lies over the plot.
const LIST: f32 = 226.0;
pub(super) const BESIDE_LIST: f32 = 440.0;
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

/// Which harmonic of `f0` the line at `f` is, within what the record can tell apart.
pub(super) fn harmonic(f: f64, f0: f64, resolution: f64) -> Option<u32> {
    let k = (f / f0).round();
    (k >= 1.0 && (f - k * f0).abs() < (0.004 * f).max(0.5 * resolution).min(0.3 * f0)).then_some(k as u32)
}

/// The records combined into what is shown, as a menu.
pub(super) fn combine_menu(ui: &mut egui::Ui, cfg: &mut FftCfg) {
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
}

/// The lines of the list on how pure the main source is, of which the record holds so many
/// `periods`; `least` of them tell noise from harmonics. `told` is a fundamental set by hand.
/// Priorities as in [`show`].
fn purity_lines(x: Option<&Purity>, told: Option<f64>, periods: f64, least: usize) -> Vec<(u8, String, Color32)> {
    let t = theme::p();
    let Some(x) = x else {
        return match told {
            // (the record holds no whole period of it, or nothing there)
            Some(f) => vec![(4, format!("f0     {}  (set)", si(f, "Hz")), t.muted), (2, "THD    --".to_string(), t.ink)],
            // (a period and a half show that it repeats)
            None => vec![(4, format!("THD: show {} periods or more", if periods < 1.5 { 2 } else { least }), t.faint)],
        };
    };
    let thd = thd_percent(x.thd, x.hidden);
    // (where all harmonics are noise, their levels are too)
    let (level, clear) = if x.hidden { (String::new(), 0) } else { (format!("  ({:.1}dB)", db(x.thd)), 4) };
    let mut lines = vec![(4, format!("f0     {}", si(x.f0, "Hz")), t.muted), (2, format!("THD    {thd}{level}"), t.ink)];
    let dbc: Vec<String> = x.dbc.iter().take(clear).enumerate().map(|(k, v)| format!("H{} {v:.0}", k + 2)).collect();
    for (k, two) in dbc.chunks(2).enumerate() {
        let two: String = two.iter().map(|s| format!("{s:<8}")).collect();
        lines.push((5, format!("{:<7}{}", if k == 0 { "dBc" } else { "" }, two.trim_end()), t.muted));
    }
    match x.noise {
        Some(n) => lines.extend([
            (4, format!("THD+N  {}", thd_percent(n.thd_n, false)), t.ink),
            (5, format!("SFDR   {:.1}dB", n.sfdr_db), t.ink),
            (5, format!("SNR    {:.1}dB", n.snr_db), t.ink),
            (5, format!("SINAD  {:.1}dB", n.sinad_db), t.ink),
            (5, format!("ENOB   {:.2} bit", n.enob), t.ink),
        ]),
        None if x.is_sine() => lines.push((5, format!("SNR: show {least} periods or more"), t.faint)),
        None => lines.push((5, "SNR, ENOB: for sine waves".to_string(), t.faint)),
    }
    lines
}

/// The right-click menu of the spectrum; returns what the app has to do (copy, export).
fn context_menu(ui: &mut egui::Ui, d: &Derived, cfg: &mut FftCfg, st: &mut SpecView, update_figure: bool) -> Option<ScreenAction> {
    let mut action = None;
    ui.set_min_width(230.0);
    if ui.button("Harmonics as bars").on_hover_text("How much of each multiple of the fundamental there is, as a power analyser shows it").clicked() {
        cfg.harmonics.on = true;
        ui.close();
    }
    ui.separator();
    let tip = d.tone.map_or_else(
        || format!("{} has no line clear of its noise: the whole span shows", cfg.main.display()),
        |f| format!("{} and its harmonics up to the 10th", si(f, "Hz")),
    );
    let by_hand = st.window.is_some();
    for (span, label, tip) in
        [(FftSpan::Harmonics, format!("Harmonics of {}", cfg.main.display()), tip), (FftSpan::Whole, "Whole span".to_string(), "Up to half the sample rate".to_string())]
    {
        // the one a double-click brings
        let next = if by_hand { cfg.span == span } else { cfg.span != span };
        let button = egui::Button::new(label).selected(!by_hand && cfg.span == span).shortcut_text(if next { "Double-click" } else { "" });
        if ui.add(button).on_hover_text(tip).clicked() {
            (cfg.span, st.window) = (span, None);
            ui.close();
        }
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
    combine_menu(ui, cfg);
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
    let tip = "The spectrum in a figure for a report, with its peaks and distortion";
    action = action.or(screen::figure_items(ui, update_figure, ScreenAction::SpectrumToFigure, tip));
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

/// What the app adds to the spectrum's screen.
pub struct Extras<'a> {
    pub left_tags: &'a [(String, Color32)],
    /// The whole spectrum in a strip over the plot while it is zoomed.
    pub strip: bool,
    /// Hover readout (off for automated screenshots).
    pub hover: bool,
    /// A figure is open that takes this spectrum in the place of its own.
    pub update_figure: bool,
    /// This frame is for a picture: nothing on it to click.
    pub clean: bool,
}

/// The line over the plot, from `x` on: what is shown, with the switch between the two there are,
/// and the tags. Returns where it ends.
pub(super) fn top_line(ui: &mut egui::Ui, p: &egui::Painter, at: Pos2, on: &mut bool, with: &Extras, info: &str) -> f32 {
    let tag = |x: f32, text: &str, c: Color32| -> f32 {
        let g = p.layout_no_wrap(text.to_string(), FontId::new(11.0, theme::mono_bold()), c);
        let r = Align2::LEFT_CENTER.anchor_size(pos2(x, at.y), g.size() + vec2(12.0, 6.0));
        p.rect_filled(r, CornerRadius::same(2), theme::p().overlay);
        p.galley(r.min + vec2(6.0, 3.0), g, c);
        r.right() + 6.0
    };
    let names = ["Spectrum", "Harmonics"];
    let mut x = if with.clean {
        tag(at.x, names[usize::from(*on)], theme::p().ink)
    } else {
        let mut switch = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(at.x, at.y - 12.0), vec2(260.0, 24.0))));
        super::widgets::segmented_low(&mut switch, on, &[(false, names[0]), (true, names[1])]);
        switch.min_rect().right() + 8.0
    };
    for (s, c) in with.left_tags {
        x = tag(x, s, *c);
    }
    if info.is_empty() { x } else { tag(x, info, theme::p().muted) }
}

/// Paints the spectra of `d`, or their harmonics; returns the screen rectangle and what its menu
/// asked for.
pub fn show(ui: &mut egui::Ui, d: &Derived, cfg: &mut FftCfg, st: &mut SpecView, with: &Extras) -> (Rect, Option<ScreenAction>) {
    if cfg.harmonics.on {
        return super::harmonics_view::show(ui, d, cfg, st, with);
    }
    st.pointed = None;
    let (resp, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let outer = resp.rect;
    p.rect_filled(outer, CornerRadius::ZERO, theme::p().screen);
    let waterfall = cfg.waterfall && !cfg.log_freq && st.waterfall.is_some();
    let wf_h = if waterfall { (outer.height() * 0.38).max(60.0) } else { 0.0 };
    let full = Rect::from_min_max(outer.min + vec2(LEFT, TOP), outer.max - vec2(RIGHT, BOTTOM + wf_h));
    let spectra: Vec<&(super::analysis::Source, Spectrum)> = d.spectra.iter().filter(|(s, _)| cfg.show[s.index()]).collect();
    let Some(nyq) = d.spectra.first().map(|(_, s)| s.nyquist()) else {
        p.text(full.center(), Align2::CENTER_CENTER, "No spectrum: turn on a channel", FontId::new(14.0, theme::medium()), theme::p().muted);
        return (outer, None);
    };
    // the lines of a record lie no closer than this
    let bin = d.spectra[0].1.resolution();
    let fmin_log = bin.max(1e-9);
    let whole = (if cfg.log_freq { fmin_log } else { 0.0 }, nyq);
    st.keep(d);
    // the list of peaks has a column of its own where there is room, so it hides nothing
    let main = d.spectra.iter().find(|(s, _)| *s == cfg.main);
    let listed = main.is_some() && (cfg.peaks > 0 || st.follow.is_some());
    let beside = listed && full.width() - LIST - RIGHT >= BESIDE_LIST;
    let body = Rect::from_min_max(full.min, full.max - vec2(if beside { LIST + RIGHT } else { 0.0 }, 0.0));
    let (mut f0, mut f1) = st.shown(d, cfg).unwrap_or(whole);
    (f0, f1) = (f0.max(whole.0), f1.min(nyq));
    if f1.is_nan() || f1 <= f0 {
        (f0, f1) = whole;
        st.window = None;
    }
    // places along the axis, and back to frequencies
    let log = cfg.log_freq;
    let along = |f: f64| if log { f.max(fmin_log).log10() } else { f };
    let back = |v: f64| if log { 10f64.powf(v) } else { v };
    let ends = (along(whole.0), along(nyq));
    let least = if log { 0.3 } else { (bin * 5.0).min(nyq) };
    // all the way out is the whole span, whichever the settings choose
    let window_to = |(a, b): (f64, f64), cfg: &FftCfg| {
        let (a, b) = (back(a), back(b));
        if b - a >= (nyq - whole.0) * 0.999 { (cfg.span != FftSpan::Whole).then_some(whole) } else { Some((a, b)) }
    };

    // the whole spectrum over the plot while a part chosen by hand is shown
    let strip_id = resp.id.with("overview");
    let chosen = st.window.is_some() && f1 - f0 < (nyq - whole.0) * 0.999;
    let room = overview::room(ui, strip_id, with.strip && chosen, body.height());
    let strip = Strip::new(body, room, ends);
    let mut strip_held = false;
    if let Some(s) = strip.as_ref().filter(|_| chosen) {
        let (r, change) = s.interact(ui, strip_id, (along(f0), along(f1)), least);
        match change {
            Some(overview::Change::Window(a, b)) => st.window = window_to((a, b), cfg),
            Some(overview::Change::Whole) => st.window = (cfg.span != FftSpan::Whole).then_some(whole),
            None => {}
        }
        (f0, f1) = st.window.map_or(whole, |(a, b)| (a.max(whole.0), b.min(nyq)));
        strip_held = r.is_pointer_button_down_on();
        r.on_hover_text_at_pointer("The whole spectrum: drag the frame to move along it, its ends to show more or less; double-click shows all of it");
    }
    let plot = Rect::from_min_max(body.min + vec2(0.0, room), body.max);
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
                st.window = window_to(overview::zoomed(along(ax.f(ptr.x)), (along(f0), along(f1)), k, least, ends), cfg);
            }
        }
    }
    if resp.dragged_by(egui::PointerButton::Primary) && f1 - f0 < 0.999 * (nyq - whole.0) {
        let by = (resp.drag_delta().x / plot.width()) as f64;
        let span = along(f1) - along(f0);
        let a = overview::inside(along(f0) - by * span, span, ends);
        let to = (back(a), back(a + span));
        // against the end of the span it stays as it was, following the harmonics
        if (to.0 - f0).abs() > 1e-6 * (f1 - f0) {
            st.window = Some(to);
        }
    }
    if resp.double_clicked() && st.window.take().is_none() {
        cfg.span = if cfg.span == FftSpan::Whole { FftSpan::Harmonics } else { FftSpan::Whole };
    }
    let mut action = None;
    resp.context_menu(|ui| action = context_menu(ui, d, cfg, st, with.update_figure));
    (ax.f0, ax.f1) = st.shown(d, cfg).map_or(whole, |(a, b)| (a.max(whole.0), b.min(nyq)));
    ax.log = cfg.log_freq;
    if ax.f1 <= ax.f0 {
        (ax.f0, ax.f1) = whole;
    }

    let mut levels = spectra.iter().map(|(s, _)| level_unit(d.trace(*s).map_or("V", |t| t.unit)));
    let level = levels.next().unwrap_or("dBV");
    grid(&p, &ax, if levels.all(|u| u == level) { level } else { "dB" });
    if waterfall && let Some((tex, (t0, t1))) = &st.waterfall {
        let r = Rect::from_min_max(pos2(plot.left(), plot.bottom() + BOTTOM), pos2(plot.right(), outer.bottom() - 6.0));
        let u = |f: f64| ((f - t0) / (t1 - t0)) as f32;
        let (u0, u1) = (u(ax.f0), u(ax.f1));
        p.image(tex.id(), r, Rect::from_min_max(pos2(u0, 0.0), pos2(u1, 1.0)), Color32::WHITE);
        p.rect_stroke(r, 0.0, Stroke::new(1.0, theme::p().grid_axis), StrokeKind::Outside);
        p.text(pos2(r.left() - 6.0, r.top()), Align2::RIGHT_TOP, "old", theme::mono(10.0), theme::p().faint);
        p.text(pos2(r.left() - 6.0, r.bottom()), Align2::RIGHT_BOTTOM, "new", theme::mono(10.0), theme::p().faint);
    }
    if let Some(s) = &strip {
        let small = Axis { plot: s.rect.shrink2(vec2(0.0, 2.0)), f0: whole.0, f1: nyq, log, top_db: cfg.ref_db };
        let lines: Vec<(Vec<Pos2>, Color32)> = spectra.iter().map(|(src, s)| (decimated(s, &small), src.color())).filter(|(l, _)| l.len() >= 2).collect();
        s.paint(&p, (along(ax.f0), along(ax.f1)), &lines, &[], strip_held);
    }
    let clip = p.with_clip_rect(plot.expand(1.0));
    for (src, s) in &spectra {
        let pts = decimated(s, &ax);
        if pts.len() >= 2 {
            clip.line(pts, Stroke::new(1.2, src.color()));
        }
    }
    // peaks of the main source. A short plot keeps only the lines that matter most and numbers
    // that would overlap are left out; the markers themselves always stay.
    // (priority, line): 0 is shown first, higher numbers are dropped first
    let mut lines: Vec<(u8, String, Color32)> = Vec::new();
    if let Some((src, s)) = main {
        let ink = theme::p().ink;
        let floor = cfg.ref_db - DB_DIVS * DB_PER_DIV;
        let peaks = s.peaks(cfg.peaks, floor + 10.0);
        if cfg.peaks > 0 && (beside || !peaks.is_empty()) {
            lines.push((0, format!("Peaks {}", src.display()), src.color()));
            if peaks.is_empty() {
                lines.push((1, "no line clear of the noise".to_string(), theme::p().faint));
            }
        }
        let mut taken: Vec<Rect> = Vec::new();
        for (k, pk) in peaks.iter().enumerate() {
            let (x, y) = (ax.x(pk.freq), ax.y(db(pk.vrms)));
            let number = format!("{}", k + 1);
            // outside the span: an arrow on the edge it lies beyond
            let beyond = if x < plot.left() - 0.5 {
                Some((plot.left() + 2.0, 1.0))
            } else if x > plot.right() + 0.5 {
                Some((plot.right() - 2.0, -1.0))
            } else {
                None
            };
            let (mark, label, align) = match beyond {
                Some((x, inward)) => (
                    vec![pos2(x, y), pos2(x + 7.0 * inward, y - 4.0), pos2(x + 7.0 * inward, y + 4.0)],
                    pos2(x + 10.0 * inward, y),
                    if inward > 0.0 { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER },
                ),
                None => (vec![pos2(x - 4.0, y - 10.0), pos2(x + 4.0, y - 10.0), pos2(x, y - 3.0)], pos2(x, y - 12.0), Align2::CENTER_BOTTOM),
            };
            let color = if beyond.is_some() { theme::p().muted } else { ink };
            clip.add(Shape::convex_polygon(mark, color, Stroke::NONE));
            let room = align.anchor_size(label, vec2(10.0, 12.0));
            if !taken.iter().any(|r| r.intersects(room)) {
                // (apart from a trace that runs behind it)
                for (dx, dy) in [(-1.0, -1.0), (0.0, -1.5), (1.0, -1.0), (-1.5, 0.0), (1.5, 0.0), (-1.0, 1.0), (0.0, 1.5), (1.0, 1.0)] {
                    clip.text(label + vec2(dx, dy), align, &number, theme::mono(10.5), theme::p().screen);
                }
                clip.text(label, align, number, theme::mono(10.5), color);
                taken.push(room);
            }
            let level = level_unit(d.trace(*src).map_or("V", |t| t.unit));
            let order = d.tone.and_then(|f| harmonic(pk.freq, f, s.resolution())).map_or(String::new(), |h| format!("H{h}"));
            lines.push((if k < 3 { 1 } else { 3 }, format!("{:<2} {:>9}  {:>7.1}{level}  {order:<3}", k + 1, si(pk.freq, "Hz"), db(pk.vrms)), color));
        }
        // (noise has no fundamental, and so no distortion)
        if !peaks.is_empty()
            && let Some(f0) = d.tone
        {
            lines.push((2, String::new(), ink));
            let told = cfg.harmonics.f0.filter(|_| d.cfg.gate.is_none());
            lines.extend(purity_lines(d.purity().as_ref(), told, f0 * d.dt * d.points() as f64, s.min_periods()));
        }
    }
    // over the plot it covers no more than about two thirds of the height
    let (at, room) =
        if beside { (pos2(full.right() - LIST, body.top()), outer.bottom() - 6.0 - body.top()) } else { (plot.right_top() + vec2(-6.0, 6.0), plot.height() * 0.68) };
    let shown = fit_lines(&lines, screen::panel_room(room));
    if shown.len() >= 2 {
        text_panel(&p, at, if beside { Align2::LEFT_TOP } else { Align2::RIGHT_TOP }, &shown);
    }
    let y = outer.top() + TOP / 2.0;
    let s0 = &d.spectra[0].1;
    let info = format!("{}  RBW {}  Δf {}", s0.window.label(), si(s0.rbw, "Hz"), si(s0.resolution(), "Hz"));
    let x = top_line(ui, &p, pos2(plot.left(), y), &mut cfg.harmonics.on, with, &info);
    // on the right: how many spectra are combined, and the part of the spectrum shown
    let mut right = full.right();
    let hz = |f: f64| if f == 0.0 { "0".to_string() } else { si(f, "Hz") };
    let part = ax.f1 - ax.f0 < 0.999 * (nyq - whole.0);
    let notes = [
        part.then(|| (format!("{} to {} of {}", hz(ax.f0), hz(ax.f1), hz(nyq)), if st.window.is_some() { theme::p().ink } else { theme::p().muted })),
        (d.spectra_averaged > 0).then(|| (format!("{} spectra", d.spectra_averaged), theme::p().muted)),
    ];
    for (text, color) in notes.into_iter().flatten() {
        let g = p.layout_no_wrap(text, theme::mono(11.0), color);
        let left = right - g.size().x;
        if left > x {
            p.galley(pos2(left, y - g.size().y / 2.0), g, color);
            right = left - 18.0;
        }
    }
    if with.hover {
        hover(&p, &ax, d, &spectra, resp.hover_pos());
    }
    (outer, action)
}

/// Points of a spectrum, keeping the highest bin per pixel column (peaks stay visible).
fn decimated(s: &Spectrum, ax: &Axis) -> Vec<Pos2> {
    // the bins shown, and one more on each side
    let first = ((ax.f0 / s.df) as usize).max(1);
    let last = ((ax.f1 / s.df).ceil() as usize + 1).min(s.vrms.len() - 1);
    let mut cols: Vec<(f32, f64)> = Vec::new();
    for i in first..=last {
        let x = ax.x(i as f64 * s.df);
        let v = s.vrms[i];
        // apart by a pixel or more they keep their place, so lobes stay round
        match cols.last_mut() {
            Some((lx, l)) if x - *lx < 1.0 => *l = l.max(v),
            _ => cols.push((x, v)),
        }
    }
    cols.into_iter().map(|(x, v)| pos2(x, ax.y(db(v)))).collect()
}

fn grid(p: &egui::Painter, ax: &Axis, unit: &str) {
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
    p.text(pos2(r.left() - 6.0, r.top() - 14.0), Align2::RIGHT_CENTER, unit, font.clone(), theme::p().faint);
    // under its line, and all of it on the view at the ends of the axis
    let frequency = |x: f32, f: f64| {
        let text = if f == 0.0 { "0".to_string() } else { si(f, "Hz") };
        let g = p.layout_no_wrap(text, font.clone(), theme::p().faint);
        let w = g.size().x;
        let at = (x - w / 2.0).min(r.right() + RIGHT - 3.0 - w).max(r.left() - LEFT + 3.0);
        p.galley(pos2(at, r.bottom() + 4.0), g, theme::p().faint);
    };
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
                    frequency(x, f);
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
            frequency(x, f);
            k += 1;
        }
    }
    p.rect_stroke(r, 0.0, Stroke::new(1.0, theme::p().grid_axis), StrokeKind::Outside);
}

fn hover(p: &egui::Painter, ax: &Axis, d: &Derived, spectra: &[&(super::analysis::Source, Spectrum)], at: Option<Pos2>) {
    let Some(pos) = at.filter(|pt| ax.plot.contains(*pt)) else { return };
    let f = ax.f(pos.x);
    let mut lines = vec![(format!("f  {}", si(f, "Hz")), theme::p().ink)];
    for (src, s) in spectra {
        let i = (f / s.df).round() as usize;
        if let Some(&v) = s.vrms.get(i) {
            let unit = d.trace(*src).map_or("V", |t| t.unit);
            lines.push((format!("{:<4} {:>7.1}{}  {}", src.display(), db(v), level_unit(unit), si(v, unit)), src.color()));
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
    use super::*;

    #[test]
    fn the_span_follows_the_harmonics_in_round_steps() {
        assert_eq!(follow_end(1e3, None), 12e3);
        // a frequency that wavers keeps the scale...
        assert_eq!(follow_end(1.17e3, Some(12e3)), 12e3);
        assert_eq!(follow_end(0.8e3, Some(12e3)), 12e3);
        // ...and one that changes moves it: the tenth harmonic is in, and not lost at the left
        assert_eq!(follow_end(1.2e3, Some(12e3)), 15e3);
        assert_eq!(follow_end(0.7e3, Some(12e3)), 8e3);
        for k in 0..200 {
            let f0 = 10f64.powf(1.0 + k as f64 * 0.03);
            let end = follow_end(f0, None);
            assert!((10.5 - 1e-6..14.1).contains(&(end / f0)), "{f0} {end}");
            assert_eq!(follow_end(f0, Some(end)), end);
            // a log axis starts under the fundamental
            assert!(round_down(end / 24.0) < f0 / 1.4 && round_down(end / 24.0) > f0 / 4.0, "{f0} {end}");
        }
        assert_eq!((round_up(1.0), round_up(12.0), round_down(12.0), round_down(9.9)), (1.0, 12.0, 12.0, 8.0));
    }

    #[test]
    fn lines_named_after_their_harmonic() {
        assert_eq!(harmonic(1000.0, 1000.0, 325.0), Some(1));
        assert_eq!(harmonic(2994.0, 1000.0, 325.0), Some(3));
        assert_eq!(harmonic(2500.0, 1000.0, 325.0), None);
        assert_eq!(harmonic(300.0, 1000.0, 325.0), None);
        // far up the measured frequency is not known well enough... within 0.4 % it is
        assert_eq!(harmonic(50_150.0, 1000.0, 10.0), Some(50));
        assert_eq!(harmonic(50_400.0, 1000.0, 10.0), None);
    }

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
