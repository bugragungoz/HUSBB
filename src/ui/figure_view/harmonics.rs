//! The harmonics as a figure: the bars of the FFT view on the axes of a report, with the THD and
//! what the signal is made of in the table.

use super::super::Prefs;
use super::super::analysis::Level;
use super::super::harmonics_view::{HEAD, ORDERS, full_height, level_of, thd_of};
use super::*;
use husbb::harmonics::{Harmonic, Harmonics};
use husbb::standards::Standard;

type Of<'a> = &'a (Source, Harmonics);

/// How many of the strongest harmonics have a row of the table each.
const ROWS: usize = 8;

/// The harmonics as the FFT view shows them; none where nothing repeats.
pub fn from_harmonics(app: &HusbbApp, d: &Derived) -> Option<Figure> {
    let cfg = &app.prefs.fft;
    if cfg.harmonics.level == Level::Watts {
        return power(&app.prefs, d, cfg.harmonics.orders);
    }
    let shown = cfg.shown(&d.harmonics);
    let show = Source::ALL.map(|s| shown.iter().any(|(o, _)| *o == s));
    let mut fig = figure(&app.prefs, d, show, cfg.harmonics.level, cfg.harmonics.orders, &[], cfg.harmonics.limits)?;
    fig.add_limits(cfg.harmonics.limits, &look(theme_of(&fig, app.prefs.theme)));
    Some(fig)
}

/// What the scope has now for the figure `fig` of harmonics: of its channels, in its level and up to
/// its last order.
pub(super) fn again(app: &HusbbApp, d: &Derived, fig: &Figure, show: [bool; 3]) -> Option<Figure> {
    let level = match fig.y_unit.as_str() {
        "%" => Level::Percent,
        u if u.starts_with("dB") => Level::Db,
        _ => Level::Rms,
    };
    let most = fig.traces.iter().filter(|t| t.given.is_some()).map(Trace::len).max().unwrap_or(0);
    let orders = ORDERS.into_iter().find(|n| *n >= most).unwrap_or(ORDERS[2]);
    // those that its table tells of
    let told = |s: &Standard| *s != Standard::Off && fig.table.iter().any(|r| r.item.starts_with(&format!("harmonics {}", s.name())));
    let limits = Standard::ALL.into_iter().find(told).unwrap_or_default();
    figure(&app.prefs, d, show, level, orders, &fig.table, limits)
}

fn figure(prefs: &Prefs, d: &Derived, show: [bool; 3], level: Level, orders: usize, kept: &[Row], limits: Standard) -> Option<Figure> {
    let shown: Vec<Of> = d.harmonics.iter().filter(|(s, _)| show[s.index()]).collect();
    if shown.is_empty() {
        return None;
    }
    let unit = |s: Source| d.trace(s).map_or("V", |t| t.unit);
    let lines = |h: &'_ Harmonics| h.lines.len().min(orders);
    let mut fig = Figure::default();
    prefs.figure.apply(&mut fig);
    fig.style = Style::Plot;
    fig.title = if let [(s, _)] = shown[..] { format!("Harmonics of {}", s.display()) } else { "Harmonics".into() };
    fig.subtitle = subtitle(d, &shown);
    (fig.x_label, fig.x_unit, fig.x_per_div, fig.x_log) = ("Harmonic order".into(), String::new(), 0.0, false);
    // (where the fundamental is not there, the strongest one is what the others are compared with)
    let of = if shown.iter().all(|(_, h)| h.base().order == 1) { "fundamental" } else { "strongest harmonic" };
    (fig.y_label, fig.y_unit) = match level {
        Level::Percent => (format!("Share of the {of}"), "%".into()),
        Level::Rms | Level::Watts => ("RMS value".into(), unit(shown[0].0).to_string()),
        Level::Db => (format!("Level re {of}"), "dB".into()),
    };
    for (s, h) in &shown {
        let l = &h.lines[..lines(h)];
        let data = Samples { x: l.iter().map(|l| l.order as f64).collect(), y: l.iter().map(|l| level_of(level, h, l)).collect() };
        let own = if level == Level::Rms { unit(*s).to_string() } else { fig.y_unit.clone() };
        // (power beside volts)
        let right = own != fig.y_unit;
        if right {
            (fig.right_label, fig.right_unit) = (fig.y_label.clone(), own.clone());
        }
        fig.traces.push(Trace { name: s.display(), unit: own, role: role_of(*s), curve: Curve::Bars, values: true, right, data: Arc::new(data), ..Trace::default() });
    }
    fig.table = rows(d, &shown, orders, kept, limits);
    fig.source = source_line();
    fig.fit();
    // the scale of the view, where it is not simply all there is
    let h = &prefs.fft.harmonics;
    let most = |of: &dyn Fn(&Harmonics, &Harmonic) -> f64| shown.iter().flat_map(|(_, x)| x.lines[..lines(x)].iter().map(|l| of(x, l))).fold(0.0, f64::max);
    let over = |lo: f64, hi: f64| (lo, hi + (hi - lo) * f64::from(HEAD));
    match level {
        Level::Db => {
            let top = (20.0 * most(&|x, l| x.share(l)).max(1.0).log10() / 10.0 - 0.03).ceil().max(0.0) * 10.0;
            (fig.view.y0, fig.view.y1) = over(top - h.depth, top);
        }
        _ if h.top >= 1.0 || fig.has_right() => {}
        Level::Percent => (fig.view.y0, fig.view.y1) = over(0.0, 100.0 * h.top * full_height(most(&|x, l| x.share(l)).max(1.0), 1.0)),
        Level::Rms | Level::Watts => (fig.view.y0, fig.view.y1) = over(0.0, h.top * full_height(most(&|_, l| l.rms), 0.0)),
    }
    Some(fig.made_from(Origin::Harmonics))
}

/// The power of the harmonics in the record there is now, up to the last order of `fig`.
pub(super) fn power_again(app: &HusbbApp, d: &Derived, fig: &Figure) -> Option<Figure> {
    let most = fig.traces.iter().filter(|t| t.given.is_some()).map(Trace::len).max().unwrap_or(0);
    power(&app.prefs, d, ORDERS.into_iter().find(|n| *n >= most).unwrap_or(ORDERS[2]))
}

/// What each harmonic carries of the power as bars, with the power as a whole in the table.
fn power(prefs: &Prefs, d: &Derived, orders: usize) -> Option<Figure> {
    let (v, i, all) = d.power_by_order()?;
    let mut fig = Figure::default();
    prefs.figure.apply(&mut fig);
    fig.style = Style::Plot;
    fig.title = "Power of the harmonics".into();
    fig.subtitle = format!("{}  \u{b7}  voltage {}, current {}", subtitle(d, &[v]).split("  \u{b7}  THD").next().unwrap_or_default(), v.0.display(), i.0.display());
    (fig.x_label, fig.x_unit, fig.x_per_div, fig.x_log) = ("Harmonic order".into(), String::new(), 0.0, false);
    (fig.y_label, fig.y_unit) = ("Real power".into(), "W".into());
    let seen = &all[..all.len().min(orders)];
    let data = Samples { x: seen.iter().map(|o| o.order as f64).collect(), y: seen.iter().map(|o| o.watts).collect() };
    fig.traces.push(Trace {
        name: "P".into(),
        unit: "W".into(),
        role: role_of(Source::Math),
        curve: Curve::Bars,
        values: true,
        data: Arc::new(data),
        ..Trace::default()
    });
    let row = |name: &str, value: String, hidden: bool| Row { name: name.into(), value, item: format!("harmonics power {name}"), hidden, ..Row::default() };
    let watts = |v: f64| format_sig(Some(v), "W", 3);
    if let Some(p) = d.power() {
        let ratio = |v: Option<f64>| v.map_or("--".to_string(), |v| format!("{v:.3}"));
        fig.table.push(row("Real power P", watts(p.real), false));
        fig.table.push(row("Apparent power S", format_sig(Some(p.apparent), "VA", 3), false));
        fig.table.push(row("Reactive power Q", format_sig(Some(p.reactive), "var", 3), true));
        fig.table.push(row("Power factor", ratio(p.factor()), false));
        fig.table.push(row("cos \u{3c6}", ratio(p.cos_phi), false));
    }
    let (dc, size) = (v.1.dc * i.1.dc, d.power().map_or(0.0, |p| p.apparent));
    if dc.abs() > 0.001 * size {
        fig.table.push(row("P of the DC", watts(dc), false));
    }
    fig.table.push(row("P of H1", watts(all[0].watts), false));
    fig.table.push(row("P of the others", watts(all[1..].iter().filter(|o| o.clear).map(|o| o.watts).sum()), false));
    let thd = |of: Of, what: &str| row(&format!("THD of the {what}"), thd_of(&of.1), false);
    fig.table.extend([thd(v, "voltage"), thd(i, "current")]);
    fig.source = source_line();
    fig.fit();
    // (from zero up, unless some of it flows back)
    let (least, most) = seen.iter().fold((0.0, 0.0), |(lo, hi): (f64, f64), o| (lo.min(o.watts), hi.max(o.watts)));
    if -least < 0.01 * most {
        (fig.view.y0, fig.view.y1) = (0.0, full_height(most, 0.0) * (1.0 + f64::from(HEAD)));
    }
    Some(fig.made_from(Origin::Power))
}

/// Their fundamentals are the same.
fn alike(shown: &[Of]) -> bool {
    shown.iter().all(|(_, h)| (h.f0 / shown[0].1.f0 - 1.0).abs() < 1e-3)
}

/// The fundamental, what it was worked out from and what the distortion is of: "1 kHz fundamental
/// \u{b7} 3 periods \u{b7} THD of harmonics 2 to 50".
fn subtitle(d: &Derived, shown: &[Of]) -> String {
    let hertz = |h: &Harmonics| typeset(&si(h.f0, "Hz"));
    let count = |h: &Harmonics| format!("{} period{}", h.periods, if h.periods == 1 { "" } else { "s" });
    let one = &shown[0].1;
    let mut parts = if alike(shown) {
        vec![format!("{} fundamental", hertz(one)), count(one)]
    } else {
        shown.iter().map(|(s, h)| format!("{} {}, {}", s.display(), hertz(h), count(h))).collect()
    };
    if d.spectra_averaged > 1 {
        parts.push(format!("{} records combined", d.spectra_averaged));
    }
    let last = one.lines.len();
    if shown.iter().all(|(_, h)| h.lines.len() == last && h.thd().is_some()) && last > 2 {
        parts.push(format!("THD of harmonics 2 to {last}"));
    }
    parts.join("  \u{b7}  ")
}

/// The figures of the sources, those of the same thing below each other: the distortion, the
/// fundamental, the mean. The strongest harmonics wait hidden, to be shown where the bars have no
/// values over them, with those that `kept`, the table of a figure that is updated, has already.
fn rows(d: &Derived, shown: &[Of], orders: usize, kept: &[Row], limits: Standard) -> Vec<Row> {
    let several = shown.len() > 1;
    let unit = |s: Source| d.trace(s).map_or("V", |t| t.unit);
    let item = |what: &str, s: Source| format!("harmonics {what} {}", s.label());
    let row = |what: &str, s: Source, value: String, hidden: bool| {
        let name = if several { format!("{what} {}", s.display()) } else { what.to_string() };
        Row { name, value, role: Some(role_of(s)), item: item(what, s), hidden, ..Row::default() }
    };
    let percent = |v: f64| format!("{}%", chart::plain(100.0 * v, 3));
    let volts = |v: f64, s: Source| format_sig(Some(v), unit(s), 3);

    let mut out: Vec<Row> = shown.iter().map(|(s, h)| row("THD", *s, thd_of(h), false)).collect();
    out.extend(shown.iter().filter_map(|(s, h)| Some(row(limits.name(), *s, limits.check(h, unit(*s))?.text(), false))));
    // (one for all where they have the same)
    let at = out.len();
    let common = several && alike(shown);
    out.extend(shown.iter().map(|(s, h)| row("Fundamental", *s, format_sig(Some(h.f0), "Hz", 4), common)));
    if common {
        let first = &mut out[at];
        (first.name, first.role, first.hidden) = ("Fundamental".into(), None, false);
    }
    out.extend(shown.iter().map(|(s, h)| row("H1 RMS", *s, volts(h.lines[0].rms, *s), false)));
    out.extend(shown.iter().map(|(s, h)| row("Mean (DC)", *s, volts(if h.dc.abs() < 1e-6 { 0.0 } else { h.dc }, *s), several)));
    for (s, h) in shown {
        let mut strong: Vec<&Harmonic> = h.lines.iter().take(orders).filter(|l| l.order > 1 && h.is_clear(l)).collect();
        strong.sort_by(|a, b| b.rms.total_cmp(&a.rms));
        strong.truncate(ROWS);
        let strong: Vec<usize> = strong.iter().map(|l| l.order).collect();
        let called = |l: &Harmonic| format!("H{}", l.order);
        let wanted = |l: &&Harmonic| strong.contains(&l.order) || kept.iter().any(|r| r.item == item(&called(l), *s));
        let of = |l: &Harmonic| row(&called(l), *s, format!("{}  {}", percent(h.share(l)), volts(l.rms, *s)), true);
        out.extend(h.lines.iter().filter(wanted).map(of));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::super::analysis::tests::{sine, square, taken_apart};
    use super::*;
    use husbb::dsp::MathOp;

    const CH1: [bool; 3] = [true, false, false];
    const BOTH: [bool; 3] = [true, true, false];

    fn of(d: &Derived, show: [bool; 3], level: Level, orders: usize) -> Figure {
        figure(&Prefs::default(), d, show, level, orders, &[], Standard::Off).unwrap()
    }

    fn table(fig: &Figure) -> Vec<(&str, &str)> {
        fig.table.iter().filter(|r| !r.hidden).map(|r| (r.name.as_str(), r.value.as_str())).collect()
    }

    #[test]
    fn the_harmonics_of_a_square_wave_as_a_report_has_them() {
        let d = taken_apart(|t| 1.0 + square(1000.0, 2.0)(t), sine(1000.0, 1.0), MathOp::Off);
        let fig = of(&d, CH1, Level::Percent, 25);
        assert_eq!(
            (fig.title.as_str(), fig.x_label.as_str(), fig.y_label.as_str(), fig.y_unit.as_str()),
            ("Harmonics of CH1", "Harmonic order", "Share of the fundamental", "%")
        );
        assert_eq!(fig.subtitle, "1 kHz fundamental  \u{b7}  4 periods  \u{b7}  THD of harmonics 2 to 50");
        let t = &fig.traces[0];
        assert!(t.has_bars() && t.values && t.len() == 25 && fig.legend_at() == Place::Off && fig.made.from == Origin::Harmonics);
        let level = |n: usize| t.data.y[n - 1];
        assert!((level(1) - 100.0).abs() < 1e-9 && (level(3) - 33.3).abs() < 0.3 && (level(5) - 20.0).abs() < 0.3 && level(4) < 0.5);
        // the whole of every bar, from zero
        assert!(fig.view.y0 == 0.0 && fig.view.x0 < 1.0 && fig.view.x1 > 25.0 && (100.0..125.0).contains(&fig.view.y1));
        let rows = table(&fig);
        assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), ["THD", "Fundamental", "H1 RMS", "Mean (DC)"]);
        assert!(rows[0].1.starts_with("47.") && rows[1].1 == "1.000kHz" && rows[2].1 == "1.80V", "{rows:?}");
        // the strongest ones wait in the list, in their order
        let more: Vec<&str> = fig.table.iter().filter(|r| r.hidden).map(|r| r.name.as_str()).collect();
        assert_eq!(more, ["H3", "H5", "H7", "H9", "H11", "H13", "H15", "H17"]);
        assert!(fig.table.iter().find(|r| r.name == "H3").unwrap().value.starts_with("33.3%  600"), "{:?}", fig.table);
    }

    #[test]
    fn two_signals_are_told_apart_and_have_one_fundamental() {
        let d = taken_apart(square(1000.0, 2.0), sine(1000.0, 1.0), MathOp::Off);
        let fig = of(&d, BOTH, Level::Percent, 10);
        assert_eq!((fig.title.as_str(), fig.traces.len()), ("Harmonics", 2));
        assert_eq!(table(&fig).iter().map(|r| r.0).collect::<Vec<_>>(), ["THD CH1", "THD CH2", "Fundamental", "H1 RMS CH1", "H1 RMS CH2"]);
        let one = fig.table.iter().find(|r| r.name == "Fundamental").unwrap();
        assert!(one.role.is_none() && fig.legend_at() != Place::Off);
        assert!(fig.table.iter().any(|r| r.name == "Fundamental CH2" && r.hidden));
        // two that do not have the same each say theirs
        let mut two = d.clone();
        two.harmonics[1].1.f0 = 3000.0;
        let fig = of(&two, BOTH, Level::Percent, 10);
        assert!(fig.subtitle.starts_with("CH1 1") && fig.subtitle.contains("CH2 3"), "{}", fig.subtitle);
        assert_eq!(table(&fig).iter().filter(|r| r.0.starts_with("Fundamental CH")).count(), 2);
        // none of them repeats: nothing to show
        assert!(figure(&Prefs::default(), &d, [false; 3], Level::Percent, 10, &[], Standard::Off).is_none());
    }

    #[test]
    fn levels_are_in_the_units_of_the_view_and_on_its_scale() {
        let d = taken_apart(square(1000.0, 2.0), sine(1000.0, 1.0), MathOp::Mul);
        let fig = of(&d, CH1, Level::Rms, 10);
        assert_eq!((fig.y_label.as_str(), fig.y_unit.as_str()), ("RMS value", "V"));
        assert!((fig.traces[0].data.y[0] - 1.80).abs() < 0.01 && !fig.has_right());
        // volts times volts have an axis of their own
        let fig = of(&d, [true, false, true], Level::Rms, 10);
        assert!(fig.has_right() && fig.right_unit != "V" && fig.traces[1].right && fig.traces[1].unit == fig.right_unit);
        // decibels go down to the depth of the view, and a scale that was zoomed stays so
        let fig = of(&d, CH1, Level::Db, 10);
        assert_eq!((fig.y_label.as_str(), fig.y_unit.as_str(), fig.view.y0), ("Level re fundamental", "dB", -60.0));
        assert!((fig.view.y1 - 4.8).abs() < 0.01 && fig.traces[0].data.y[0].abs() < 1e-9);
        let mut prefs = Prefs::default();
        prefs.fft.harmonics.top = 0.2;
        let zoomed = figure(&prefs, &d, CH1, Level::Percent, 10, &[], Standard::Off).unwrap();
        assert!((zoomed.view.y1 - 21.6).abs() < 0.01 && zoomed.view.y0 == 0.0);
        let zoomed = figure(&prefs, &d, CH1, Level::Rms, 10, &[], Standard::Off).unwrap();
        assert!((zoomed.view.y1 - 0.4 * 1.08).abs() < 0.001, "{}", zoomed.view.y1);
        // without a fundamental the shares are of the strongest one
        let mut odd = d.clone();
        odd.harmonics[0].1.lines[0].rms = 1e-6;
        assert_eq!(of(&odd, CH1, Level::Percent, 10).y_label, "Share of the strongest harmonic");
    }

    #[test]
    fn a_new_record_goes_into_a_finished_figure() {
        let before = taken_apart(square(1000.0, 2.0), sine(1000.0, 1.0), MathOp::Off);
        let mut fig = of(&before, CH1, Level::Percent, 10);
        fig.title = "Inverter output".into();
        for r in &mut fig.table {
            r.hidden = !["THD", "H3", "H9"].contains(&r.name.as_str());
        }
        // the wave has hardly a ninth harmonic now, and its row stays
        let clipped = |t: f64| (3.0 * sine(1000.0, 1.0)(t)).clamp(-1.8, 1.8);
        let after = taken_apart(clipped, sine(1000.0, 1.0), MathOp::Off);
        let new = figure(&Prefs::default(), &after, CH1, Level::Percent, 10, &fig.table, Standard::Off).unwrap();
        let expected = |name: &str| new.table.iter().find(|r| r.name == name).unwrap().value.clone();
        let (thd, h3, h9) = (expected("THD"), expected("H3"), expected("H9"));
        let was = fig.view;
        assert_eq!(fig.renew(new).unwrap(), Vec::<String>::new());
        assert_eq!(table(&fig), [("THD", thd.as_str()), ("H3", h3.as_str()), ("H9", h9.as_str())]);
        assert!(fig.title == "Inverter output" && fig.traces[0].has_bars() && fig.view == was && !thd.starts_with("47"));
        assert!(fig.traces[0].data.y[2] < 25.0);
    }

    #[test]
    fn limits_stand_at_the_bars_and_in_the_table() {
        let before = taken_apart(square(1000.0, 2.0), sine(1000.0, 1.0), MathOp::Off);
        let with = |d: &Derived, kept: &[Row]| figure(&Prefs::default(), d, BOTH, Level::Percent, 25, kept, Standard::En50160).unwrap();
        let mut fig = with(&before, &[]);
        fig.add_limits(Standard::En50160, &Look::light()).unwrap();
        let told = |fig: &Figure| fig.table.iter().filter(|r| r.name.starts_with("EN 50160")).map(|r| (r.name.clone(), r.value.clone(), r.hidden)).collect::<Vec<_>>();
        let rows = told(&fig);
        assert_eq!((rows[0].0.as_str(), rows[0].1.as_str(), rows[0].2), ("EN 50160:2010 CH1", "12 harmonics, THD over", false));
        assert!(rows.len() == 2 && rows[1].1.starts_with("within"), "{rows:?}");
        // one mark for both, and the fundamental is still in its place
        assert!(fig.traces.len() == 3 && fig.table.iter().any(|r| r.name == "Fundamental" && !r.hidden));
        // a clean record brings another verdict
        let after = taken_apart(sine(1000.0, 3.0), sine(1000.0, 1.0), MathOp::Off);
        assert_eq!(fig.renew(with(&after, &fig.table)), Ok(Vec::new()));
        assert!(told(&fig)[0].1.starts_with("within") && fig.traces.len() == 3, "{:?}", told(&fig));
    }

    #[test]
    fn the_power_of_the_harmonics_is_a_figure_that_follows() {
        use super::super::super::analysis::{Pipeline, ProcCfg};
        use husbb::measure::parse_si;
        let volts = |t: f64| sine(1000.0, 3.0)(t) + sine(3000.0, 0.6)(t);
        // 0.1 V an ampere: 5 A in step, and a third harmonic of 2 A that flows back
        let record = |a: f64| taken_apart(volts, move |t| 0.1 * a * (sine(1000.0, 5.0)(t) - sine(3000.0, 2.0)(t)), MathOp::Off);
        let amps = |d: &Derived| Pipeline::default().derive_again(d, &ProcCfg { ohms: [None, Some(0.1)], ..d.cfg }).unwrap();
        let d = amps(&record(1.0));
        let mut fig = power(&Prefs::default(), &d, 10).unwrap();
        let bars = fig.traces[0].data.y.clone();
        assert!((bars[0] - 7.5).abs() < 0.1 && (bars[2] + 0.6).abs() < 0.05 && bars[4].abs() < 0.02, "{bars:?}");
        assert!(fig.view.y0 < -0.5 && fig.y_unit == "W" && fig.is_of_bars() && fig.standards().is_empty());
        let value = |fig: &Figure, name: &str| fig.table.iter().find(|r| r.name == name).unwrap().value.clone();
        let watts = |fig: &Figure, name: &str| parse_si(&value(fig, name), "W").unwrap();
        assert!((watts(&fig, "Real power P") - 6.9).abs() < 0.07 && (watts(&fig, "P of the others") + 0.6).abs() < 0.03, "{:?}", fig.table);
        let half = power(&Prefs::default(), &amps(&record(0.5)), 10).unwrap();
        assert_eq!(fig.renew(half), Ok(Vec::new()));
        assert!((fig.traces[0].data.y[0] - 3.75).abs() < 0.1 && (watts(&fig, "Real power P") - 3.45).abs() < 0.07);
        // two voltages have no power together
        assert!(power(&Prefs::default(), &record(1.0), 10).is_none());
    }
}
