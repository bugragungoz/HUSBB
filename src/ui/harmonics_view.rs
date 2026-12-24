//! The harmonics as bars, the way a power analyser shows them: how much of each multiple of the
//! fundamental a signal holds - as a share of the fundamental, in volts or in decibels - with the
//! THD of each source and a table of its harmonics beside them.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2};

use husbb::harmonics::{Harmonic, Harmonics};
use husbb::measure::{ceil_125, si, si_sig, typeset};
use husbb::standards::{Standard, Verdict};

use super::analysis::{Derived, FftCfg, HarmCfg, Level, Source};
use super::screen::{self, ScreenAction, text_panel};
use super::spectrum_view::{self, BESIDE_LIST, BOTTOM, Extras, LEFT, RIGHT, SpecView, TOP};
use super::theme;

/// The last orders offered.
pub const ORDERS: [usize; 3] = [10, 25, 50];
/// Where the scale can end, over its full height.
const TOPS: [f64; 10] = [1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01, 0.005, 0.002, 0.001];
/// Where the scale in decibels can start, under the fundamental.
const DEPTHS: [f64; 5] = [20.0, 40.0, 60.0, 80.0, 100.0];
/// Width of the figures and the table beside the bars.
const TABLE: f32 = 236.0;
/// The widest bar.
const WIDEST: f32 = 34.0;
/// Room over the scale for the tallest bar's value, as a part of the scale.
pub const HEAD: f32 = 0.08;

mod power;

type Of<'a> = &'a (Source, Harmonics);

/// The level of a line as the bars show it.
pub fn level_of(kind: Level, h: &Harmonics, l: &Harmonic) -> f64 {
    match kind {
        Level::Percent => 100.0 * h.share(l),
        Level::Rms | Level::Watts => l.rms,
        Level::Db => 20.0 * h.share(l).max(1e-9).log10(),
    }
}

/// The limit that `s` has for harmonic `k` of a signal in `unit`, as the bars show levels.
fn limit_level(s: Standard, kind: Level, h: &Harmonics, unit: &str, k: usize) -> Option<f64> {
    let share = |rms: f64| rms / h.base().rms;
    s.allowed(h, unit, k).map(|rms| match kind {
        Level::Percent => 100.0 * share(rms),
        Level::Rms | Level::Watts => rms,
        Level::Db => 20.0 * share(rms).max(1e-9).log10(),
    })
}

/// What `s` says of each of the sources that it is for.
fn verdicts<'a>(s: Standard, shown: &[Of<'a>], units: &[&str]) -> Vec<(Of<'a>, Verdict)> {
    shown.iter().zip(units).filter_map(|(o, unit)| Some((*o, s.check(&o.1, unit)?))).collect()
}

/// A distortion, a ratio, as its number of percent: three digits, no more than three of them
/// after the point.
fn thd_text(ratio: f64) -> String {
    let v = 100.0 * ratio;
    let decimals = [99.95, 9.995, 0.9995].iter().filter(|least| v < **least).count();
    format!("{v:.decimals$}")
}

/// A distortion in percent. Where noise alone would make as much (`hidden`) it is no more than a
/// bound, two digits rounded up: "<0.44%".
pub fn thd_percent(ratio: f64, hidden: bool) -> String {
    if !hidden || ratio <= 0.0 {
        return format!("{}%", thd_text(ratio));
    }
    let v = 100.0 * ratio;
    let decimals = (1 - v.log10().floor() as i32).clamp(0, 3);
    let step = 10f64.powi(-decimals);
    format!("<{:.*}%", decimals as usize, (v / step - 1e-9).ceil() * step)
}

/// The THD of `h` in percent.
pub fn thd_of(h: &Harmonics) -> String {
    h.thd().map_or("--".to_string(), |v| thd_percent(v, h.is_pure()))
}

/// A share as its number of percent: with two decimals where these are small, or `fine`.
fn percent(v: f64, fine: bool) -> String {
    if fine { format!("{v:.2}") } else { format!("{v:.1}") }
}

/// The phase of a line where it means something.
fn phase_text(h: &Harmonics, l: &Harmonic) -> String {
    if !h.is_clear(l) {
        return "\u{2013}".to_string();
    }
    let whole = l.phase.round() as i32;
    format!("{}°", if whole == -180 { 180 } else { whole })
}

/// The scale of the bars.
struct Scale {
    lo: f64,
    hi: f64,
    plot: Rect,
}

impl Scale {
    fn y(&self, v: f64) -> f32 {
        let u = ((v - self.lo) / (self.hi - self.lo)) as f32;
        self.plot.bottom() - u.clamp(0.0, 1.0 + HEAD) * self.plot.height() / (1.0 + HEAD)
    }

    /// Runs off the top.
    fn cuts(&self, v: f64) -> bool {
        v > self.hi + (self.hi - self.lo) * f64::from(HEAD)
    }

    /// The numbers on it: steps of 1, 2, 2.5 or 5 that meet both ends, as many as there is room
    /// for.
    fn ticks(&self) -> Vec<f64> {
        let span = self.hi - self.lo;
        let most = f64::from(self.plot.height() / 30.0).clamp(2.0, 10.0);
        let decade = 10f64.powf((span / most).log10().floor());
        let whole = |s: &f64| (span / s - (span / s).round()).abs() < 1e-6;
        let step = [1.0, 2.0, 2.5, 5.0, 10.0, 20.0, 50.0].map(|m| m * decade).into_iter().filter(|s| *s >= span / most * 0.999).find(whole).unwrap_or(span);
        (0..=(span / step).round() as usize).map(|k| self.lo + k as f64 * step).collect()
    }
}

/// How many decimals numbers `step` apart need to be told right: 2.5 one, 0.25 two.
fn decimals(step: f64) -> usize {
    let whole = |d: &i32| {
        let s = step * 10f64.powi(*d);
        (s - s.round()).abs() < 1e-6 && s > 0.5
    };
    (0..4).find(whole).unwrap_or(3) as usize
}

/// Full height of a scale that holds `most`: the one it had, `was`, while that still suits, so
/// that a level that wavers does not move the scale.
pub fn full_height(most: f64, was: f64) -> f64 {
    if most <= was * 1.03 && most >= was * 0.36 { was } else { ceil_125(most) }
}

/// Where the bars stand: `sources` of them side by side for each order.
struct Bars {
    plot: Rect,
    orders: usize,
    sources: usize,
    ppp: f32,
}

impl Bars {
    fn pitch(&self) -> f32 {
        self.plot.width() / self.orders as f32
    }

    fn centre(&self, order: usize) -> f32 {
        self.plot.left() + (order as f32 - 0.5) * self.pitch()
    }

    /// The left and the right edge of the bar of source number `i`, on whole pixels.
    fn bar(&self, order: usize, i: usize) -> (f32, f32) {
        let n = self.sources.max(1) as f32;
        let gap = if self.pitch() / n > 9.0 { 2.0 } else { 1.0 };
        let w = ((self.pitch() * 0.8 - gap * (n - 1.0)) / n).clamp(1.0, WIDEST);
        let left = self.centre(order) - (n * w + (n - 1.0) * gap) / 2.0 + i as f32 * (w + gap);
        let snap = |x: f32| (x * self.ppp).round() / self.ppp;
        let l = snap(left);
        (l, l + (w * self.ppp).round().max(1.0) / self.ppp)
    }

    fn order_at(&self, at: Pos2) -> Option<usize> {
        let inside = at.x >= self.plot.left() && at.x < self.plot.right() && at.y >= self.plot.top() && at.y <= self.plot.bottom() + BOTTOM;
        inside.then(|| ((at.x - self.plot.left()) / self.pitch()) as usize + 1).filter(|k| *k <= self.orders)
    }
}

/// The step from `now` to the next of `steps`, `by` places on.
fn stepped(steps: &[f64], now: f64, by: i32) -> f64 {
    let at = steps.iter().enumerate().min_by(|a, b| (a.1 / now).ln().abs().total_cmp(&(b.1 / now).ln().abs())).map_or(0, |(i, _)| i as i32);
    steps[(at + by).clamp(0, steps.len() as i32 - 1) as usize]
}

/// The harmonics `of` some sources as text for a spreadsheet: a line for each order, tabs between
/// the values.
pub fn as_text(d: &Derived, of: &[Of], orders: usize) -> String {
    let (names, columns) = columns(d, of, orders);
    let mut out = names.join("\t");
    for i in 0..columns.first().map_or(0, Vec::len) {
        out.push('\n');
        let row: Vec<String> = columns.iter().map(|c| c.get(i).filter(|v| v.is_finite()).map_or(String::new(), |v| format!("{v:.6}"))).collect();
        out += &row.iter().map(|s| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { s }).collect::<Vec<_>>().join("\t");
    }
    out
}

/// The harmonics `of` some sources up to `orders` as columns with their names: the order, the
/// frequency, and for each source the RMS level, the share of the fundamental in percent and the
/// phase in degrees.
pub fn columns(d: &Derived, of: &[Of], orders: usize) -> (Vec<String>, Vec<Vec<f64>>) {
    let lines = of.iter().map(|(_, h)| h.lines.len()).max().unwrap_or(0).min(orders);
    let f0 = of.iter().find(|(s, _)| *s == d.cfg.fft.main).or(of.first()).map_or(0.0, |(_, h)| h.f0);
    let mut names = vec!["harmonic".to_string(), "freq_Hz".to_string()];
    let mut columns = vec![(1..=lines).map(|k| k as f64).collect::<Vec<f64>>(), (1..=lines).map(|k| k as f64 * f0).collect()];
    for (s, h) in of {
        let name = s.label().to_lowercase();
        let unit = d.trace(*s).map_or("V", |t| t.unit);
        let each = |f: &dyn Fn(&Harmonic) -> f64| (1..=lines).map(|k| h.line(k).map_or(f64::NAN, f)).collect::<Vec<f64>>();
        // (a source with a fundamental of its own)
        if (h.f0 / f0 - 1.0).abs() > 1e-3 {
            names.push(format!("{name}_freq_Hz"));
            columns.push(each(&|l| l.freq));
        }
        names.extend([format!("{name}_{}rms", if unit.is_empty() { String::new() } else { unit.to_string() }), format!("{name}_percent"), format!("{name}_phase_deg")]);
        columns.extend([each(&|l| l.rms), each(&|l| 100.0 * h.share(l)), each(&|l| l.phase)]);
        // (what is allowed of each, in the unit of its level)
        let limits = d.cfg.fft.harmonics.limits;
        if (2..=lines).any(|k| limits.allowed(h, unit, k).is_some()) {
            names.push(format!("{name}_limit_{unit}rms"));
            columns.push((1..=lines).map(|k| limits.allowed(h, unit, k).unwrap_or(f64::NAN)).collect());
        }
    }
    // what each carries of the power, beside its voltage and its current
    if let Some((.., all)) = powers(d, of) {
        let each = |f: &dyn Fn(&husbb::power::OfOrder) -> f64| (0..lines).map(|k| all.get(k).map_or(f64::NAN, f)).collect::<Vec<f64>>();
        names.extend(["power_W".to_string(), "current_lag_deg".to_string()]);
        columns.extend([each(&|o| o.watts), each(&|o| o.angle)]);
    }
    (names, columns)
}

/// What each harmonic carries of the power, where the voltage and the current are both in `of`.
fn powers<'a>(d: &'a Derived, of: &[Of]) -> Option<(Of<'a>, Of<'a>, Vec<husbb::power::OfOrder>)> {
    let there = |x: Of| of.iter().any(|(s, _)| *s == x.0);
    d.power_by_order().filter(|(v, i, _)| there(v) && there(i))
}

/// What was taken apart, a line for each source: for the head of a file.
pub fn summary(d: &Derived, of: &[Of]) -> Vec<String> {
    let line = |(s, h): Of| {
        let unit = d.trace(*s).map_or("V", |t| t.unit);
        let thd = h.thd().map_or(String::new(), |_| format!("  THD {}", typeset(&thd_of(h))));
        let count = format!("{} period{}", h.periods, if h.periods == 1 { "" } else { "s" });
        let limits = d.cfg.fft.harmonics.limits;
        let limits = limits.check(h, unit).map_or(String::new(), |v| format!("  {}: {}", limits.name(), v.text()));
        format!("Harmonics of {}: fundamental {}  {} RMS{thd}  DC {}  over {count}{limits}", s.label(), si(h.f0, "Hz"), si(h.lines[0].rms, unit), si(h.dc, unit))
    };
    let power = powers(d, of).map(|(v, i, all)| {
        let whole = d.power().map_or(String::new(), |p| format!("{} real, ", si(p.real, "W")));
        format!("Power of {} and {}: {whole}{} by the fundamental, {} by the mean values", v.0.label(), i.0.label(), si(all[0].watts, "W"), si(v.1.dc * i.1.dc, "W"))
    });
    let combined = (d.spectra_averaged > 1).then(|| format!("Harmonics: {} records combined", d.spectra_averaged));
    of.iter().copied().map(line).chain(power).chain(combined).collect()
}

/// The right-click menu of the bars; returns what the app has to do.
fn context_menu(ui: &mut egui::Ui, d: &Derived, cfg: &mut FftCfg, update_figure: bool) -> Option<ScreenAction> {
    let mut action = None;
    ui.set_min_width(230.0);
    if ui.button("Spectrum").on_hover_text("dBV against frequency, with what lies between the harmonics").clicked() {
        cfg.harmonics.on = false;
        ui.close();
    }
    ui.separator();
    let h = &mut cfg.harmonics;
    ui.menu_button("Harmonics shown", |ui| {
        for n in ORDERS {
            if ui.add(egui::Button::new(format!("Up to the {n}th")).selected(h.orders == n)).clicked() {
                h.orders = n;
                ui.close();
            }
        }
    });
    ui.menu_button("Height of the bars", |ui| {
        for (level, label) in [
            (Level::Percent, "% of the fundamental"),
            (Level::Rms, "RMS value"),
            (Level::Db, "dB under the fundamental"),
            (Level::Watts, "Power (voltage \u{d7} current)"),
        ] {
            if ui.add(egui::Button::new(label).selected(h.level == level)).clicked() {
                h.level = level;
                ui.close();
            }
        }
    });
    ui.menu_button("Fundamental", |ui| {
        if ui.add(egui::Button::new("Found in the record").selected(h.f0.is_none())).clicked() {
            h.f0 = None;
            ui.close();
        }
        let told = h.f0.filter(|f| ![50.0, 60.0, 400.0].contains(f));
        for f in [50.0, 60.0, 400.0].into_iter().chain(told) {
            if ui.add(egui::Button::new(si(f, "Hz")).selected(h.f0 == Some(f))).clicked() {
                h.f0 = Some(f);
                ui.close();
            }
        }
        ui.weak("Any other in Analysis, Spectrum");
    });
    ui.add_enabled_ui(h.level != Level::Watts, |ui| {
        ui.menu_button("Limits", |ui| {
            for s in Standard::ALL {
                if ui.add(egui::Button::new(s.label()).selected(h.limits == s)).on_hover_text(s.about()).clicked() {
                    h.limits = s;
                    ui.close();
                }
            }
        });
    });
    spectrum_view::combine_menu(ui, cfg);
    ui.separator();
    let some = !d.harmonics.is_empty();
    ui.add_enabled_ui(some, |ui| {
        let tip = "The bars in a figure for a report, with the THD and the strongest harmonics";
        action = action.or(screen::figure_items(ui, update_figure, ScreenAction::SpectrumToFigure, tip));
        if ui.button("Copy the table").on_hover_text("Order, frequency, RMS, percent and phase, to paste into a spreadsheet").clicked() {
            action = Some(ScreenAction::CopyHarmonics);
            ui.close();
        }
    });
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

/// The wheel over the bars and a double-click: a closer look at the small ones, or back.
fn zoom_by_hand(ui: &egui::Ui, resp: &egui::Response, cfg: &mut FftCfg, st: &mut SpecView) {
    if resp.hovered() {
        st.turned += super::widgets::wheel(ui);
        let by = (st.turned / 50.0).trunc() as i32;
        if by != 0 {
            st.turned -= by as f32 * 50.0;
            let h = &mut cfg.harmonics;
            match h.level {
                Level::Db => h.depth = stepped(&DEPTHS, h.depth, -by),
                _ => h.top = stepped(&TOPS, h.top, by),
            }
        }
    }
    if resp.double_clicked() {
        (cfg.harmonics.top, cfg.harmonics.depth) = (1.0, 60.0);
    }
}

/// Paints the harmonics of `d`; returns the screen rectangle and what its menu asked for.
pub fn show(ui: &mut egui::Ui, d: &Derived, cfg: &mut FftCfg, st: &mut SpecView, with: &Extras) -> (Rect, Option<ScreenAction>) {
    let (resp, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let outer = resp.rect;
    let t = theme::p();
    p.rect_filled(outer, CornerRadius::ZERO, t.screen);
    let full = Rect::from_min_max(outer.min + vec2(LEFT, TOP), outer.max - vec2(RIGHT, BOTTOM));
    let line = pos2(full.left(), outer.top() + TOP / 2.0);
    let mut action = None;
    resp.context_menu(|ui| action = context_menu(ui, d, cfg, with.update_figure));

    if cfg.harmonics.level == Level::Watts {
        power::show(ui, d, cfg, st, with, &resp, &p);
        return (outer, action);
    }
    let shown: Vec<Of> = cfg.shown(&d.harmonics);
    let Some(first) = shown.iter().find(|(s, _)| *s == cfg.main).or(shown.first()).copied() else {
        st.pointed = None;
        nothing(&p, full, d, cfg);
        spectrum_view::top_line(ui, &p, line, &mut cfg.harmonics.on, with, "");
        return (outer, action);
    };

    zoom_by_hand(ui, &resp, cfg, st);
    st.kept = st.kept.filter(|k| *k <= cfg.harmonics.orders);
    let h = cfg.harmonics;

    let beside = full.width() - TABLE - RIGHT >= BESIDE_LIST;
    let plot = Rect::from_min_max(full.min, full.max - vec2(if beside { TABLE + RIGHT } else { 0.0 }, 0.0));
    let seen = |x: &Harmonics| x.lines.len().min(h.orders);
    let most = |of: &dyn Fn(&Harmonics, &Harmonic) -> f64| shown.iter().flat_map(|(_, x)| x.lines[..seen(x)].iter().map(|l| of(x, l))).fold(0.0, f64::max);
    let (lo, hi) = match h.level {
        Level::Db => {
            let top = (20.0 * most(&|x, l| x.share(l)).max(1.0).log10() / 10.0 - 0.03).ceil().max(0.0) * 10.0;
            (top - h.depth, top)
        }
        Level::Percent => {
            st.full = full_height(most(&|x, l| x.share(l)).max(1.0), if st.full_of == Level::Percent { st.full } else { 1.0 });
            (0.0, 100.0 * st.full * h.top)
        }
        Level::Rms | Level::Watts => {
            st.full = full_height(most(&|_, l| l.rms), if st.full_of == Level::Rms { st.full } else { 0.0 });
            (0.0, st.full * h.top)
        }
    };
    st.full_of = h.level;
    let scale = Scale { lo, hi, plot };
    let bars = Bars { plot, orders: h.orders, sources: shown.len(), ppp: ui.ctx().pixels_per_point() };

    // what is pointed at: a bar, or a line of the table
    let pointer = resp.hover_pos().filter(|_| with.hover && !with.clean && !resp.context_menu_opened());
    let units: Vec<&str> = shown.iter().map(|(s, _)| d.trace(*s).map_or("V", |t| t.unit)).collect();
    let mut pointed = pointer.and_then(|at| bars.order_at(at));
    let table = Table { shown: &shown, units: &units, cfg };
    let column = Rect::from_min_max(pos2(full.right() - TABLE, full.top()), pos2(full.right(), outer.bottom() - 6.0));
    let rows = if beside { table.rows(column) } else { Vec::new() };
    if pointed.is_none() {
        pointed = pointer.and_then(|at| rows.iter().find(|(r, _)| r.contains(at)).map(|(_, k)| *k));
    }
    if resp.clicked()
        && let Some(k) = pointed
    {
        st.kept = (st.kept != Some(k)).then_some(k);
    }
    if st.pointed != pointed {
        // the curves over the trace are drawn before the bars
        ui.ctx().request_repaint();
    }
    st.pointed = pointed;

    grid(&p, &scale, &scale.ticks(), h.level, units[0]);
    lit(&p, &bars, [pointed, st.kept]);
    paint_bars(&p, &bars, &scale, h.level, &shown);
    let verdicts = verdicts(h.limits, &shown, &units);
    limits(&p, &bars, &scale, &h, &shown, &units);
    values(&p, &bars, &scale, &h, &shown, &units);
    orders(&p, &bars, pointed.or(st.kept), seen(&first.1), |k| shown.iter().zip(&units).any(|((_, x), unit)| h.limits.is_over(x, unit, k)));

    if beside {
        table.paint(&p, column, &rows, [pointed, st.kept]);
    } else {
        // the main figures over the corner the bars leave free
        let lines: Vec<(String, Color32)> =
            shown.iter().zip(&units).map(|((s, x), unit)| (format!("{:<4} THD {:>6}  H1 {}", s.display(), thd_of(x), si(x.lines[0].rms, unit)), s.color())).collect();
        text_panel(&p, plot.right_top() + vec2(-6.0, 6.0), Align2::RIGHT_TOP, &lines);
    }

    let info = format!("{}  {}", si(first.1.f0, "Hz"), if first.1.periods == 1 { "1 period".to_string() } else { format!("{} periods", first.1.periods) });
    let info = if d.cfg.gate.is_some() { format!("{info} in the gate") } else { info };
    let x = spectrum_view::top_line(ui, &p, line, &mut cfg.harmonics.on, with, &info);
    let right = full.right();
    let without: Vec<String> = Source::ALL
        .into_iter()
        .filter(|s| cfg.show[s.index()] && d.trace(*s).is_some() && !d.harmonics.iter().any(|(o, _)| o == s))
        .map(|s| format!("{} does not repeat", s.display()))
        .collect();
    let zoomed = match h.level {
        Level::Db => h.depth != 60.0,
        _ => h.top != 1.0,
    };
    let limits = (h.limits != Standard::Off).then(|| match &verdicts[..] {
        [] => {
            let need = if h.limits == Standard::Iec61000 && !units.contains(&"A") { "needs a channel in amperes" } else { "nothing here to hold against it" };
            (format!("{}: {need}", h.limits.label()), t.muted)
        }
        all => {
            let one = |((s, _), v): &(Of, Verdict)| if shown.len() > 1 { format!("{} {}", s.display(), v.text()) } else { v.text() };
            let color = if all.iter().all(|(_, v)| v.passed()) { t.ink } else { t.stop };
            let long = format!("{}: {}", h.limits.label(), all.iter().map(one).collect::<Vec<_>>().join("; "));
            // (where that is too long for the line)
            let word = if color == t.ink { "within" } else { "over" };
            let room = right - x - 18.0;
            let fits = p.layout_no_wrap(long.clone(), theme::mono(11.0), color).size().x < room;
            (if fits { long } else { format!("{}: {word}", h.limits.label()) }, color)
        }
    });
    let notes = [
        limits,
        zoomed.then(|| ("double-click: the whole scale".to_string(), t.faint)),
        (!without.is_empty()).then(|| (without.join(", "), t.muted)),
        (d.spectra_averaged > 0).then(|| (format!("{} records", d.spectra_averaged), t.muted)),
    ];
    paint_notes(&p, notes.into_iter().flatten(), line.y, x, right);
    if let (Some(k), Some(at)) = (pointed, pointer.filter(|at| bars.order_at(*at).is_some())) {
        read_out(&p, &bars, at, k, &shown, &units, h.limits);
    }
    (outer, action)
}

/// What to do when there are no harmonics to show.
fn nothing(p: &egui::Painter, full: Rect, d: &Derived, cfg: &FftCfg) {
    let t = theme::p();
    let main = cfg.main.display();
    let length = d.dt * d.points() as f64;
    let (head, tip) = match cfg.harmonics.f0 {
        _ if d.trace(cfg.main).is_none() && !d.traces.iter().any(|t| cfg.show[t.source.index()]) => ("No harmonics: turn on a channel".to_string(), String::new()),
        Some(f) if length * f < 0.999 => {
            (format!("Less than one period of {}", si(f, "Hz")), "Choose a longer time base, or another fundamental (right-click)".to_string())
        }
        Some(f) => {
            (format!("Nothing at {} or its multiples", si(f, "Hz")), "Turn the volts per division down, or let HUSBB find the fundamental (right-click)".to_string())
        }
        None => (
            format!("{main} does not repeat in this record"),
            "Show a period and a half of it or more (a longer time base), or tell the fundamental (right-click)".to_string(),
        ),
    };
    p.text(full.center() - vec2(0.0, 12.0), Align2::CENTER_CENTER, head, FontId::new(14.0, theme::medium()), t.muted);
    p.text(full.center() + vec2(0.0, 12.0), Align2::CENTER_CENTER, tip, FontId::proportional(12.5), t.faint);
}

/// The places of the harmonic pointed at and of the one that is kept.
fn lit(p: &egui::Painter, bars: &Bars, marked: [Option<usize>; 2]) {
    for (k, light) in marked.into_iter().zip([0.09, 0.13]) {
        if let Some(k) = k {
            let (l, r) = (bars.centre(k) - bars.pitch() / 2.0, bars.centre(k) + bars.pitch() / 2.0);
            p.rect_filled(Rect::from_x_y_ranges(l..=r, bars.plot.y_range()), CornerRadius::ZERO, theme::p().ink.gamma_multiply(light));
        }
    }
}

/// Notes in the line over the bars from `right` to the left, as many as fit beside what ends at `x`.
fn paint_notes(p: &egui::Painter, notes: impl Iterator<Item = (String, Color32)>, y: f32, x: f32, mut right: f32) {
    for (text, color) in notes {
        let g = p.layout_no_wrap(text, theme::mono(11.0), color);
        let left = right - g.size().x;
        if left > x {
            p.galley(pos2(left, y - g.size().y / 2.0), g, color);
            right = left - 18.0;
        }
    }
}

/// The ground of the table.
fn table_panel(p: &egui::Painter, panel: Rect) {
    let t = theme::p();
    if theme::hantek_screen() {
        p.rect_filled(panel, CornerRadius::same(4), t.overlay);
    } else {
        p.rect(panel, CornerRadius::same(t.r_field.min(8)), t.overlay, Stroke::new(1.0, t.line_strong), StrokeKind::Inside);
    }
}

/// The scale at the left with its lines.
fn grid(p: &egui::Painter, scale: &Scale, ticks: &[f64], kind: Level, unit: &str) {
    let t = theme::p();
    let r = scale.plot;
    let font = theme::mono(10.5);
    let decimals = decimals(if ticks.len() > 1 { ticks[1] - ticks[0] } else { 1.0 });
    for v in ticks {
        let y = scale.y(*v);
        if *v > scale.lo {
            p.extend(Shape::dotted_line(&[pos2(r.left(), y), pos2(r.right(), y)], t.grid_axis, 4.0, 0.6));
        }
        let text = match kind {
            Level::Percent => format!("{v:.decimals$}%"),
            Level::Rms | Level::Watts if *v == 0.0 => format!("0{unit}"),
            Level::Rms | Level::Watts => si(*v, unit),
            Level::Db => format!("{v:.0}dB"),
        };
        // (the lowest one keeps clear of the word under it)
        let y = if *v > scale.lo { y } else { y - 3.0 };
        p.text(pos2(r.left() - 6.0, y), Align2::RIGHT_CENTER, text, font.clone(), t.faint);
    }
    p.rect_stroke(r, 0.0, Stroke::new(1.0, t.grid_axis), StrokeKind::Outside);
}

/// The numbers under the bars; `last` is the last one the record reaches.
fn orders(p: &egui::Painter, bars: &Bars, pointed: Option<usize>, last: usize, over: impl Fn(usize) -> bool) {
    let t = theme::p();
    let y = bars.plot.bottom() + 4.0;
    let step = [1, 2, 4, 8].into_iter().find(|s| bars.pitch() * *s as f32 >= 19.0).unwrap_or(8);
    p.text(pos2(bars.plot.left() - 6.0, y), Align2::RIGHT_TOP, "order", theme::mono(10.5), t.faint);
    for k in 1..=bars.orders {
        let own = pointed == Some(k);
        // the one pointed at takes the place of those beside it
        let covered = pointed.is_some_and(|o| o != k && (bars.centre(o) - bars.centre(k)).abs() < 17.0);
        if own || (k - 1) % step == 0 && !covered {
            let color = if over(k) {
                t.stop
            } else if own {
                t.ink
            } else {
                t.faint
            };
            p.text(pos2(bars.centre(k), y), Align2::CENTER_TOP, k.to_string(), theme::mono(10.5), color);
        }
    }
    // beyond half the sample rate there is nothing to show
    if last < bars.orders {
        let x = bars.centre(last) + bars.pitch() / 2.0;
        let rest = Rect::from_min_max(pos2(x, bars.plot.top()), bars.plot.right_bottom());
        p.rect_filled(rest, CornerRadius::ZERO, t.ink.gamma_multiply(0.05));
        let mut y = rest.center().y - 9.0;
        for text in ["beyond half the sample rate", "a faster time base shows them"] {
            let g = p.layout(text.to_string(), FontId::proportional(11.5), t.faint, (rest.width() - 12.0).max(60.0));
            if g.size().x + 8.0 < rest.width() {
                let h = g.size().y;
                p.galley(pos2(rest.center().x - g.size().x / 2.0, y), g, t.faint);
                y += h + 3.0;
            }
        }
    }
}

fn paint_bars(p: &egui::Painter, bars: &Bars, scale: &Scale, kind: Level, shown: &[Of]) {
    let t = theme::p();
    let bottom = scale.plot.bottom();
    for (i, (s, h)) in shown.iter().enumerate() {
        let color = s.color();
        for l in h.lines.iter().take(bars.orders) {
            let v = level_of(kind, h, l);
            let (left, right) = bars.bar(l.order, i);
            let y = scale.y(v);
            if bottom - y < 0.4 {
                continue;
            }
            let r = Rect::from_min_max(pos2(left, y.min(bottom - 1.0)), pos2(right, bottom));
            let round = ((right - left) / 3.0).min(3.0).min(r.height()) as u8;
            if scale.cuts(v) {
                // it goes on: the bar runs into the top, broken by a slanted gap
                p.rect_filled(r, CornerRadius::ZERO, color);
                let (y, w) = (r.top() + 13.0, 2.5);
                let gap = vec![pos2(left - 1.0, y + 3.0), pos2(right + 1.0, y - 3.0), pos2(right + 1.0, y - 3.0 + w), pos2(left - 1.0, y + 3.0 + w)];
                p.add(Shape::convex_polygon(gap, t.screen, Stroke::NONE));
            } else {
                p.rect_filled(r, CornerRadius { nw: round, ne: round, sw: 0, se: 0 }, color);
            }
        }
    }
    p.line_segment([pos2(scale.plot.left(), bottom), pos2(scale.plot.right(), bottom)], Stroke::new(1.0, t.muted));
}

/// The most that is allowed of harmonic `k` on the scale: a line across the bar of each source that
/// there is a limit for.
fn limit_lines(bars: &Bars, scale: &Scale, cfg: &HarmCfg, shown: &[Of], units: &[&str], k: usize) -> Vec<[Pos2; 2]> {
    let line = |(i, ((_, h), unit)): (usize, (&Of, &&str))| {
        let v = limit_level(cfg.limits, cfg.level, h, unit, k).filter(|v| *v > scale.lo && !scale.cuts(*v))?;
        let (l, r) = bars.bar(k, i);
        // (seen beside the bar as well as on it)
        let (y, out) = (scale.y(v), ((bars.pitch() - (r - l)) / 2.0).clamp(1.0, 4.0) / shown.len() as f32);
        Some([pos2(l - out, y), pos2(r + out, y)])
    };
    shown.iter().zip(units).enumerate().filter_map(line).collect()
}

fn limits(p: &egui::Painter, bars: &Bars, scale: &Scale, cfg: &HarmCfg, shown: &[Of], units: &[&str]) {
    let t = theme::p();
    let last = shown.iter().map(|(_, h)| h.lines.len()).max().unwrap_or(0).min(bars.orders);
    for ends in (2..=last).flat_map(|k| limit_lines(bars, scale, cfg, shown, units, k)) {
        p.line_segment(ends, Stroke::new(4.0, t.screen));
        p.line_segment(ends, Stroke::new(1.6, t.ink));
    }
}

/// Points down at what is over its limit.
fn over_mark(p: &egui::Painter, c: Pos2) {
    p.add(Shape::convex_polygon(vec![c + vec2(-4.0, -3.0), c + vec2(4.0, -3.0), c + vec2(0.0, 4.0)], theme::p().stop, Stroke::NONE));
}

/// Finds room for the labels `at` over the bars of one order, from left to right: each where it
/// is, or as little aside as clears its neighbours and what is not `free`, with the middle of its
/// bar still under it. `None` when one of them has none.
fn side_by_side(mut at: Vec<Rect>, free: impl Fn(Rect) -> bool) -> Option<Vec<Rect>> {
    const APART: f32 = 4.0;
    let over: Vec<f32> = at.iter().map(|r| r.center().x).collect();
    // two at about one height give way to each other
    for _ in 0..3 {
        for n in 1..at.len() {
            let (a, b) = (at[n - 1], at[n]);
            let close = a.right() + APART - b.left();
            if close > 0.0 && a.y_range().intersects(b.y_range()) {
                at[n - 1] = a.translate(vec2(-close / 2.0, 0.0));
                at[n] = b.translate(vec2(close / 2.0, 0.0));
            }
        }
    }
    let mut out: Vec<Rect> = Vec::new();
    for (r, over) in at.into_iter().zip(over) {
        let aside = (0..=r.width() as i32).flat_map(|n| [n as f32 * 0.5, n as f32 * -0.5]);
        let clear = |r: &Rect| r.x_range().contains(over) && free(*r) && !out.iter().any(|o| o.expand2(vec2(APART - 1.0, 0.0)).intersects(*r));
        let r = aside.map(|d| r.translate(vec2(d, 0.0))).find(clear)?;
        out.push(r);
    }
    Some(out)
}

/// A level written over the bar it is the one of, or beside one that runs off the top.
#[derive(Clone, Debug, PartialEq)]
struct Label {
    bar: (f32, f32),
    r: Rect,
    text: String,
    cut: bool,
    color: Color32,
}

/// Room for the labels of one order, from left to right: for all of them, or else for the highest
/// alone. Equal ones at one height are one.
fn over_bars(labels: Vec<Label>, free: impl Fn(Rect) -> bool) -> Vec<Label> {
    let mut all: Vec<Label> = Vec::new();
    for l in labels {
        match all.last_mut() {
            Some(a) if a.text == l.text && a.cut == l.cut && a.color == l.color && (a.r.top() - l.r.top()).abs() < 2.0 => {
                let bar = (a.bar.0, l.bar.1);
                let r = if l.cut { l.r } else { l.r.translate(vec2((bar.0 + bar.1) / 2.0 - l.r.center().x, 0.0)) };
                *a = Label { bar, r, ..l };
            }
            _ => all.push(l),
        }
    }
    let highest: Vec<Label> = all.iter().min_by(|a, b| a.r.top().total_cmp(&b.r.top())).cloned().into_iter().collect();
    for labels in [all, highest] {
        if let Some(at) = side_by_side(labels.iter().map(|l| l.r).collect(), &free) {
            return labels.into_iter().zip(at).map(|(l, r)| Label { r, ..l }).collect();
        }
    }
    Vec::new()
}

/// The levels over the bars, the strongest first, where they cover neither a bar nor each other.
fn values(p: &egui::Painter, bars: &Bars, scale: &Scale, cfg: &HarmCfg, shown: &[Of], units: &[&str]) {
    let (t, kind) = (theme::p(), cfg.level);
    let font = theme::mono(10.0);
    let fine = scale.hi < 5.0;
    let last = shown.iter().map(|(_, h)| h.lines.len()).max().unwrap_or(0).min(bars.orders);
    let top_of = |k: usize, i: usize| {
        let h = &shown[i].1;
        h.line(k).map(|l| (level_of(kind, h, l), l)).filter(|(v, l)| h.is_clear(l) && scale.plot.bottom() - scale.y(*v) > 3.0)
    };
    let mut taken: Vec<Rect> = Vec::new();
    for k in 1..=last {
        for i in 0..shown.len() {
            if let Some((v, _)) = top_of(k, i) {
                let (l, r) = bars.bar(k, i);
                taken.push(Rect::from_min_max(pos2(l, scale.y(v)), pos2(r, scale.plot.bottom())));
            }
        }
    }
    let height = |k: usize| (0..shown.len()).filter_map(|i| top_of(k, i)).map(|(v, _)| v).fold(f64::NEG_INFINITY, f64::max);
    let mut order: Vec<usize> = (1..=last).filter(|k| height(*k).is_finite()).collect();
    order.sort_by(|a, b| height(*b).total_cmp(&height(*a)));
    for k in order {
        let lines = limit_lines(bars, scale, cfg, shown, units, k);
        let labels: Vec<Label> = (0..shown.len())
            .filter_map(|i| {
                let (v, _) = top_of(k, i)?;
                let color = if cfg.limits.is_over(&shown[i].1, units[i], k) { t.stop } else { t.ink };
                let text = match kind {
                    Level::Percent if v > 99.95 => format!("{v:.0}"),
                    Level::Percent => percent(v, fine),
                    Level::Rms | Level::Watts => si(v, units[i]),
                    Level::Db => format!("{:.0}", v.round() + 0.0),
                };
                let size = p.layout_no_wrap(text.clone(), font.clone(), t.ink).size();
                let (l, r) = bars.bar(k, i);
                let cut = scale.cuts(v);
                let mut at = Align2::CENTER_BOTTOM.anchor_size(pos2((l + r) / 2.0, scale.y(v) - 1.0), size);
                if cut {
                    // beside a bar that runs off the top
                    at = Align2::LEFT_TOP.anchor_size(pos2(r + 3.0, scale.plot.top() + 2.0), size);
                }
                // over a limit that would run through it
                let through = |at: &Rect| lines.iter().find(|[a, b]| at.expand(2.0).intersects(Rect::from_two_pos(*a, *b))).copied();
                for _ in 0..lines.len() {
                    if let Some([a, _]) = through(&at) {
                        at = at.translate(vec2(0.0, a.y - 3.0 - at.bottom()));
                    }
                }
                // (the first and the last one may stand a little to the side)
                let aside = (scale.plot.left() + 1.0 - at.left()).max(0.0) - (at.right() - scale.plot.right() + 1.0).max(0.0);
                Some(Label { bar: (l, r), r: at.translate(vec2(aside, 0.0)), text, cut, color })
            })
            .collect();
        let free = |r: Rect| {
            let r = r.expand2(vec2(1.0, 0.0));
            r.left() >= scale.plot.left() && r.right() <= scale.plot.right() && !taken.iter().any(|o| o.intersects(r))
        };
        let placed = over_bars(labels, free);
        for l in placed {
            p.text(l.r.min, Align2::LEFT_TOP, l.text, font.clone(), l.color);
            taken.push(l.r);
        }
    }
}

/// All about one order, beside the pointer.
fn read_out(p: &egui::Painter, bars: &Bars, at: Pos2, k: usize, shown: &[Of], units: &[&str], limits: Standard) {
    let main = &shown[0].1;
    let own = shown.iter().any(|(_, h)| (h.f0 / main.f0 - 1.0).abs() > 1e-3);
    let mut lines = vec![(if own { format!("H{k}") } else { format!("H{k}   {}", si(k as f64 * main.f0, "Hz")) }, theme::p().ink)];
    for ((s, h), unit) in shown.iter().zip(units) {
        let Some(l) = h.line(k) else { continue };
        let f = if own { format!("  {}", si(l.freq, "Hz")) } else { String::new() };
        let db = level_of(Level::Db, h, l);
        let (share, volts) = (percent(100.0 * h.share(l), true), si_sig(l.rms, unit, 3, false));
        lines.push((format!("{:<4} {share:>6}%  {volts:>7}  {:>7}  {:>5}{f}", s.display(), format!("{db:.1}dB"), phase_text(h, l)), s.color()));
        if let Some(most) = limits.allowed(h, unit, k) {
            let over = limits.is_over(h, unit, k);
            let (share, volts) = (percent(100.0 * most / h.base().rms, true), si_sig(most, unit, 3, false));
            let color = if over { theme::p().stop } else { theme::p().muted };
            lines.push((format!("{:<4} {share:>6}%  {volts:>7}  {}", "most", if over { "over the limit" } else { "allowed" }), color));
        }
    }
    beside_pointer(p, bars, at, &lines);
}

/// Lines beside the pointer, on the side where there is room.
fn beside_pointer(p: &egui::Painter, bars: &Bars, at: Pos2, lines: &[(String, Color32)]) {
    let right_side = at.x + 300.0 < bars.plot.right();
    let below = at.y < bars.plot.center().y;
    let anchor = at + vec2(if right_side { 14.0 } else { -14.0 }, if below { 14.0 } else { -14.0 });
    let align = match (right_side, below) {
        (true, true) => Align2::LEFT_TOP,
        (false, true) => Align2::RIGHT_TOP,
        (true, false) => Align2::LEFT_BOTTOM,
        (false, false) => Align2::RIGHT_BOTTOM,
    };
    // (a line of it takes 25 at most: with little height it stays below the top of the bars)
    let height = 25.0 * lines.len() as f32 + 8.0;
    let top = bars.plot.top();
    if !below && anchor.y - height < top {
        text_panel(p, pos2(anchor.x, top + 2.0), if right_side { Align2::LEFT_TOP } else { Align2::RIGHT_TOP }, lines);
        return;
    }
    text_panel(p, anchor, align, lines);
}

/// The figures beside the bars: of each source its THD, fundamental and mean, and under them the
/// harmonics that count.
struct Table<'a> {
    shown: &'a [Of<'a>],
    units: &'a [&'a str],
    cfg: &'a FftCfg,
}

const PAD: f32 = 10.0;
const ROW: f32 = 17.0;
/// The names and the THD under them.
const NAMES: f32 = 21.0;
const THD: f32 = 26.0;

impl Table<'_> {
    /// How many lines of figures there are under the THD, and rows of harmonics under these, in
    /// so much height.
    fn plan(height: f32) -> (usize, usize) {
        let left = height - 2.0 * PAD - NAMES - THD;
        let rows = |figures: usize| ((left - figures as f32 * ROW - 12.0 - ROW) / ROW).floor().max(0.0) as usize;
        if rows(3) >= 4 {
            (3, rows(3))
        } else if rows(0) >= 2 {
            (0, rows(0))
        } else {
            (((left / ROW).floor().max(0.0) as usize).min(3), 0)
        }
    }

    /// One of the sources has more of harmonic `k` than is allowed.
    fn is_over(&self, k: usize) -> bool {
        self.shown.iter().zip(self.units).any(|((_, h), unit)| self.cfg.harmonics.limits.is_over(h, unit, k))
    }

    /// Where the rows of the table go and which orders they show: those worth listing, the
    /// strongest when there is no room for all, in their order.
    fn rows(&self, column: Rect) -> Vec<(Rect, usize)> {
        let (figures, room) = Self::plan(column.height());
        let share = |k: usize| self.shown.iter().filter_map(|(_, h)| h.line(k).filter(|l| h.is_clear(l)).map(|l| h.share(l))).fold(0.0, f64::max);
        let last = self.shown.iter().map(|(_, h)| h.lines.len()).max().unwrap_or(0).min(self.cfg.harmonics.orders);
        // a thousandth is what an oscilloscope of 8 bits can tell
        let least = if self.cfg.harmonics.top <= 0.02 { 1e-4 } else { 1e-3 };
        let mut orders: Vec<usize> = (1..=last).filter(|k| *k == 1 || share(*k) >= least || self.is_over(*k)).collect();
        // (first those over a limit)
        orders.sort_by(|a, b| self.is_over(*b).cmp(&self.is_over(*a)).then(share(*b).total_cmp(&share(*a))));
        orders.truncate(room);
        orders.sort_unstable();
        let top = column.top() + PAD + NAMES + THD + figures as f32 * ROW + 12.0 + ROW;
        orders.into_iter().enumerate().map(|(i, k)| (Rect::from_min_size(pos2(column.left() + 4.0, top + i as f32 * ROW), vec2(column.width() - 8.0, ROW)), k)).collect()
    }

    fn paint(&self, p: &egui::Painter, column: Rect, rows: &[(Rect, usize)], lit: [Option<usize>; 2]) {
        let t = theme::p();
        let (figures, _) = Self::plan(column.height());
        let bottom = rows.last().map_or(column.top() + PAD + NAMES + THD + figures as f32 * ROW, |(r, _)| r.bottom()) + PAD - 2.0;
        let panel = Rect::from_min_max(column.min, pos2(column.right(), bottom));
        table_panel(p, panel);
        let (small, mono) = (FontId::new(11.0, theme::medium()), theme::mono(12.0));
        let bold = |size: f32| FontId::new(size, theme::mono_bold());
        let (left, right) = (panel.left() + PAD, panel.right() - PAD);
        let n = self.shown.len();
        let one = n == 1;
        // the right edges of the sources' columns
        let label = 34.0;
        let edge = |i: usize| left + label + (right - left - label) * (i + 1) as f32 / n as f32;
        let text = |at: Pos2, align: Align2, s: String, font: &FontId, c: Color32| {
            p.text(at, align, s, font.clone(), c);
        };
        let mut y = panel.top() + PAD - 2.0;
        let thd_color = |i: usize| {
            let v = self.cfg.harmonics.limits.check(&self.shown[i].1, self.units[i]);
            if v.is_some_and(|v| v.thd_over) { t.stop } else { t.ink }
        };
        // the names and the THD
        if one {
            let (s, h) = self.shown[0];
            text(pos2(left, y), Align2::LEFT_TOP, s.display(), &bold(12.5), s.color());
            let r = p.text(pos2(left, y + NAMES - 3.0), Align2::LEFT_TOP, typeset(&thd_of(h)), bold(18.0), thd_color(0));
            text(pos2(r.right() + 8.0, r.bottom() - 3.0), Align2::LEFT_BOTTOM, "THD".into(), &small, t.muted);
        } else {
            text(pos2(left, y + NAMES + 4.0), Align2::LEFT_TOP, "THD".into(), &small, t.muted);
            for (i, (s, h)) in self.shown.iter().enumerate() {
                let g = p.layout_no_wrap(clipped(&s.display(), if n == 2 { 11 } else { 7 }), bold(12.5), s.color());
                p.galley(pos2(edge(i) - g.size().x, y), g, s.color());
                let thd = thd_of(h);
                text(pos2(edge(i), y + NAMES), Align2::RIGHT_TOP, thd, &bold(if n == 2 { 15.0 } else { 13.0 }), thd_color(i));
            }
        }
        y += NAMES + THD;
        // the fundamental, its level and the mean
        let volts = |v: f64, unit: &str| si_sig(v, unit, 3, false);
        let figure = |k: usize, h: &Harmonics, unit: &str| match k {
            0 => si_sig(h.f0, "Hz", if n == 3 { 3 } else { 4 }, false),
            1 => volts(h.lines[0].rms, unit),
            _ => volts(if h.dc.abs() < 1e-6 { 0.0 } else { h.dc }, unit),
        };
        for (k, name) in [if one { "Fundamental" } else { "f\u{2080}" }, "H1", "DC"].into_iter().enumerate().take(figures) {
            let name = match (one, k) {
                (true, 1) => "H1, RMS",
                (true, 2) => "Mean (DC)",
                _ => name,
            };
            text(pos2(left, y + 1.0), Align2::LEFT_TOP, name.into(), &small, t.muted);
            for (i, ((_, h), unit)) in self.shown.iter().zip(self.units).enumerate() {
                text(pos2(edge(i), y), Align2::RIGHT_TOP, figure(k, h, unit), &mono, t.ink);
            }
            y += ROW;
        }
        if rows.is_empty() {
            return;
        }
        // the harmonics
        y += 5.0;
        p.line_segment([pos2(left, y), pos2(right, y)], Stroke::new(1.0, t.line_strong));
        y += 6.0;
        let kind = self.cfg.harmonics.level;
        let fine = self.cfg.harmonics.top <= 0.05;
        let of_base = |h: &Harmonics| if h.base().order == 1 { String::new() } else { format!(" of H{}", h.base().order) };
        text(pos2(left, y), Align2::LEFT_TOP, "n".into(), &small, t.muted);
        let thirds = [0.44, 0.75, 1.0].map(|f| left + (right - left) * f);
        if one {
            let h = &self.shown[0].1;
            let share = if kind == Level::Db { "dB".to_string() } else { format!("%{}", of_base(h)) };
            for (x, s) in thirds.into_iter().zip([share, "RMS".into(), "phase".into()]) {
                text(pos2(x, y), Align2::RIGHT_TOP, s, &small, t.muted);
            }
        } else {
            for (i, (_, h)) in self.shown.iter().enumerate() {
                let s = match kind {
                    Level::Percent => format!("%{}", of_base(h)),
                    Level::Rms | Level::Watts => "RMS".to_string(),
                    Level::Db => "dB".to_string(),
                };
                text(pos2(edge(i), y), Align2::RIGHT_TOP, s, &small, t.muted);
            }
        }
        for (r, k) in rows {
            for (of, light) in lit.into_iter().zip([0.1, 0.14]) {
                if of == Some(*k) {
                    p.rect_filled(*r, CornerRadius::same(3), t.ink.gamma_multiply(light));
                }
            }
            let y = r.top() + 1.0;
            let over = |h: &Harmonics, unit: &str| self.cfg.harmonics.limits.is_over(h, unit, *k);
            text(pos2(left, y), Align2::LEFT_TOP, k.to_string(), &mono, t.muted);
            if self.is_over(*k) {
                over_mark(p, pos2(left + 24.0, r.center().y));
            }
            let number = |h: &Harmonics, l: &Harmonic, unit: &str, kind: Level| match kind {
                Level::Percent => percent(100.0 * h.share(l), fine),
                Level::Db => format!("{:.1}", level_of(Level::Db, h, l) + 0.0),
                Level::Rms | Level::Watts => volts(l.rms, unit),
            };
            if one {
                let (h, unit) = (&self.shown[0].1, self.units[0]);
                let Some(l) = h.line(*k) else { continue };
                let share = if kind == Level::Db { Level::Db } else { Level::Percent };
                for (x, s) in thirds.into_iter().zip([number(h, l, unit, share), volts(l.rms, unit), phase_text(h, l)]) {
                    text(pos2(x, y), Align2::RIGHT_TOP, s, &mono, if over(h, unit) { t.stop } else { t.ink });
                }
            } else {
                for (i, ((_, h), unit)) in self.shown.iter().zip(self.units).enumerate() {
                    let s = h.line(*k).map_or(String::new(), |l| number(h, l, unit, kind));
                    text(pos2(edge(i), y), Align2::RIGHT_TOP, s, &mono, if over(h, unit) { t.stop } else { t.ink });
                }
            }
        }
    }
}

/// `text` in at most `n` characters.
fn clipped(text: &str, n: usize) -> String {
    if text.chars().count() > n { format!("{}\u{2026}", text.chars().take(n - 1).collect::<String>()) } else { text.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(lo: f64, hi: f64, height: f32) -> Scale {
        Scale { lo, hi, plot: Rect::from_min_size(pos2(50.0, 30.0), vec2(600.0, height)) }
    }

    #[test]
    fn the_scale_has_round_numbers_from_end_to_end() {
        let of = |lo: f64, hi: f64, h: f32| scale(lo, hi, h).ticks();
        assert_eq!(of(0.0, 100.0, 420.0), (0..=10).map(|k| 10.0 * k as f64).collect::<Vec<_>>());
        assert_eq!(of(0.0, 100.0, 200.0), [0.0, 20.0, 40.0, 60.0, 80.0, 100.0]);
        assert_eq!(of(0.0, 50.0, 130.0), [0.0, 25.0, 50.0]);
        assert_eq!(of(-60.0, 0.0, 130.0), [-60.0, -40.0, -20.0, 0.0]);
        for top in TOPS {
            for h in [70.0, 120.0, 200.0, 333.0, 500.0, 900.0] {
                let s = scale(0.0, 100.0 * top, h);
                let t = s.ticks();
                assert!(t.len() >= 2 && t.len() <= 11, "{top} {h}: {t:?}");
                assert!((t.last().unwrap() - s.hi).abs() < 1e-9 * s.hi, "{top} {h}: {t:?}");
                assert!(s.y(t[0]) - s.y(t[1]) > 24.0, "{top} {h}: {t:?}");
            }
        }
    }

    #[test]
    fn a_distortion_has_three_digits() {
        let of = |hidden: bool| [1.4, 0.9999, 0.46983, 0.1, 0.09999, 0.01352, 0.003521, 0.00052, 0.0].map(|v| thd_percent(v, hidden));
        assert_eq!(of(false), ["140%", "100%", "47.0%", "10.0%", "10.0%", "1.35%", "0.352%", "0.052%", "0.000%"]);
        assert_eq!(of(true), ["<140%", "<100%", "<47%", "<10%", "<10.0%", "<1.4%", "<0.36%", "<0.052%", "0.000%"]);
    }

    #[test]
    fn a_file_has_the_sources_the_view_shows() {
        use super::super::analysis::tests::{sine, square, taken_apart};
        let d = taken_apart(sine(1000.0, 1.0), square(1000.0, 2.0), husbb::dsp::MathOp::Sub);
        let of = |show: [bool; 3], main: Source| {
            let cfg = FftCfg { show, main, ..FftCfg::default() };
            let shown = cfg.shown(&d.harmonics);
            assert_eq!(summary(&d, &shown).len(), shown.len());
            columns(&d, &shown, 10).0.join(" ")
        };
        assert_eq!(d.harmonics.len(), 3);
        assert_eq!(of([false, true, false], Source::Ch1), "harmonic freq_Hz ch2_Vrms ch2_percent ch2_phase_deg");
        assert_eq!(of([true, false, true], Source::Ch1), "harmonic freq_Hz ch1_Vrms ch1_percent ch1_phase_deg math_Vrms math_percent math_phase_deg");
        // the main one when none is switched on
        assert_eq!(of([false; 3], Source::Ch2), "harmonic freq_Hz ch2_Vrms ch2_percent ch2_phase_deg");
    }

    #[test]
    fn the_numbers_of_the_scale_are_written_in_full() {
        assert_eq!([20.0, 10.0, 5.0, 2.5, 2.0, 1.0, 0.5, 0.25, 0.1, 0.05, 0.025, 0.01].map(decimals), [0, 0, 0, 1, 0, 0, 1, 2, 1, 2, 3, 2]);
    }

    #[test]
    fn a_bar_that_wavers_does_not_move_the_scale() {
        assert_eq!(full_height(1.8, 0.0), 2.0);
        assert_eq!([full_height(1.97, 2.0), full_height(2.05, 2.0), full_height(0.8, 2.0)], [2.0; 3]);
        assert_eq!([full_height(2.2, 2.0), full_height(0.5, 2.0)], [5.0, 0.5]);
        let s = scale(0.0, 20.0, 300.0);
        assert!(!s.cuts(20.5) && s.cuts(33.0));
        assert_eq!(s.y(1e9), s.plot.top());
        assert!((s.y(20.0) - s.plot.top() - 300.0 * HEAD / (1.0 + HEAD)).abs() < 0.01);
    }

    #[test]
    fn the_wheel_goes_through_the_scales() {
        assert_eq!([stepped(&TOPS, 1.0, 1), stepped(&TOPS, 1.0, -1), stepped(&TOPS, 0.05, 2), stepped(&TOPS, 0.001, 3)], [0.5, 1.0, 0.01, 0.001]);
        assert_eq!([stepped(&DEPTHS, 60.0, -1), stepped(&DEPTHS, 60.0, 5)], [40.0, 100.0]);
    }

    #[test]
    fn bars_stand_side_by_side_within_their_order() {
        for orders in ORDERS {
            for sources in 1..=3 {
                for width in [330.0, 660.0, 1400.0] {
                    let b = Bars { plot: Rect::from_min_size(pos2(58.0, 30.0), vec2(width, 300.0)), orders, sources, ppp: 1.0 };
                    let mut end = b.plot.left();
                    for k in 1..=orders {
                        for i in 0..sources {
                            let (l, r) = b.bar(k, i);
                            assert!(l >= end - 0.01 || b.pitch() / sources as f32 <= 3.0, "{orders} {sources} {width}: H{k} bar {i} at {l}, {end} taken");
                            assert!(r > l && r - l <= WIDEST + 1.0);
                            end = r;
                        }
                        assert_eq!(b.order_at(pos2(b.centre(k), 100.0)), Some(k));
                    }
                    assert!(end <= b.plot.right() + 1.0);
                    assert_eq!((b.order_at(pos2(20.0, 100.0)), b.order_at(pos2(b.plot.right() + 1.0, 100.0))), (None, None));
                }
            }
        }
    }

    #[test]
    fn the_values_of_two_bars_stand_side_by_side() {
        let label = |x: f32, y: f32| Rect::from_center_size(pos2(x, y), vec2(24.0, 12.0));
        let all = |_: Rect| true;
        // at one height they give way to each other, at two they stay over their bars
        let at = side_by_side(vec![label(10.0, 50.0), label(29.0, 50.0)], all).unwrap();
        assert!(at[1].left() - at[0].right() >= 3.0 && (at[0].center().x + at[1].center().x) / 2.0 == 19.5, "{at:?}");
        assert_eq!(side_by_side(vec![label(10.0, 50.0), label(29.0, 20.0)], all).unwrap(), [label(10.0, 50.0), label(29.0, 20.0)]);
        // beside a higher bar the lower one's goes to its free side, and only so far
        let bar = |x: f32| move |r: Rect| r.right() <= x;
        let at = side_by_side(vec![label(10.0, 50.0)], bar(19.0)).unwrap();
        assert!(at[0].right() <= 19.0 && at[0].right() > 18.0, "{at:?}");
        assert!(side_by_side(vec![label(10.0, 50.0)], bar(9.0)).is_none());
        // three of them, or none
        assert!(side_by_side(vec![label(10.0, 50.0), label(29.0, 50.0), label(48.0, 50.0)], all).is_some());
        assert!(side_by_side(vec![label(10.0, 50.0), label(14.0, 50.0), label(18.0, 50.0)], all).is_none());
    }

    #[test]
    fn equal_values_are_written_once_and_the_highest_before_none() {
        let label = |x: f32, top: f32, text: &str| Label {
            bar: (x - 5.0, x + 5.0),
            r: Rect::from_min_size(pos2(x - 12.0, top), vec2(24.0, 12.0)),
            text: text.into(),
            cut: false,
            color: Color32::WHITE,
        };
        let texts = |l: &[Label]| l.iter().map(|l| (l.text.clone(), l.r.center().x)).collect::<Vec<_>>();
        // three of 100 % are one over the middle one, two with other values in between are not
        let same = over_bars(vec![label(20.0, 10.0, "100"), label(32.0, 10.0, "100"), label(44.0, 11.0, "100")], |_| true);
        assert_eq!((texts(&same), same[0].bar), (vec![("100".to_string(), 32.0)], (15.0, 49.0)));
        let two = over_bars(vec![label(20.0, 10.0, "33.3"), label(60.0, 10.0, "16.9"), label(100.0, 10.0, "33.3")], |_| true);
        assert_eq!(two.len(), 3);
        // no room to the left of the higher bar: the higher one alone
        let one = over_bars(vec![label(20.0, 50.0, "1.19V"), label(32.0, 10.0, "1.49V")], |r| r.top() < 20.0);
        assert_eq!(texts(&one), [("1.49V".to_string(), 32.0)]);
        assert!(over_bars(vec![label(20.0, 50.0, "1.19V")], |_| false).is_empty() && over_bars(Vec::new(), |_| true).is_empty());
    }

    #[test]
    fn the_table_fits_its_column() {
        for h in [60.0, 90.0, 140.0, 200.0, 300.0, 480.0, 900.0] {
            let (figures, rows) = Table::plan(h);
            let used = 2.0 * PAD + NAMES + THD + figures as f32 * ROW + if rows > 0 { 12.0 + ROW + rows as f32 * ROW } else { 0.0 };
            assert!(used <= h.max(2.0 * PAD + NAMES + THD), "{h}: {figures} figures and {rows} rows take {used}");
        }
        assert_eq!(Table::plan(480.0).0, 3);
        assert!(Table::plan(200.0).1 >= 4);
    }

    #[test]
    fn limits_are_in_the_file_and_in_the_unit_of_the_bars() {
        use super::super::analysis::tests::{square, taken_apart};
        let mut d = taken_apart(square(1000.0, 2.0), |_| 0.0, husbb::dsp::MathOp::Off);
        let of: Vec<Of> = d.harmonics.iter().collect();
        assert!(!columns(&d, &of, 25).0.iter().any(|n| n.contains("limit")));
        d.cfg.fft.harmonics.limits = Standard::En50160;
        let of: Vec<Of> = d.harmonics.iter().take(1).collect();
        let (names, cols) = columns(&d, &of, 30);
        let limit = &cols[names.iter().position(|n| n == "ch1_limit_Vrms").unwrap()];
        let h = &of[0].1;
        assert!(limit[0].is_nan() && limit[25].is_nan() && (limit[2] - 0.05 * h.lines[0].rms).abs() < 1e-12);
        assert!(summary(&d, &of)[0].ends_with("EN 50160:2010: 12 harmonics, THD over"), "{:?}", summary(&d, &of));
        let level = |kind| limit_level(Standard::En50160, kind, h, "V", 3).unwrap();
        assert!((level(Level::Percent) - 5.0).abs() < 1e-9 && (level(Level::Db) + 26.02).abs() < 0.01 && level(Level::Rms) == limit[2]);
        assert!(limit_level(Standard::Iec61000, Level::Rms, h, "V", 3).is_none());
    }
}
