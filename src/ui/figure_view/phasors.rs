//! The phasor diagram: the fundamental of each trace as an arrow, as long as its RMS value and
//! turned by its phase, with the impedance or the ratio of the two in the table.

use super::super::Prefs;
use super::*;
use husbb::harmonics::Harmonics;
use husbb::power;

/// The parts of an arrow's head, of the longest arrow: how long it is, and half as wide.
const HEAD: (f64, f64) = (0.05, 0.02);

/// How many strokes fill the head.
const STROKES: u32 = 12;

struct Phasor {
    source: Source,
    unit: &'static str,
    rms: f64,
    /// Degrees ahead of the first one.
    angle: f64,
}

/// The fundamentals of the traces there are, the one the angles count from first: the voltage
/// where the channels show one and a current, else CH1. None without two of the same frequency.
fn phasors(d: &Derived) -> Option<(&Harmonics, Vec<Phasor>)> {
    let there: Vec<(Source, &'static str, &Harmonics)> = Source::ALL
        .into_iter()
        .filter_map(|s| {
            let unit = d.trace(s)?.unit;
            let (_, h) = d.harmonics.iter().find(|(o, h)| *o == s && h.is_clear(&h.lines[0]))?;
            matches!(unit, "V" | "A").then_some((s, unit, h))
        })
        .collect();
    let (from, _, first) = *there.iter().find(|(s, unit, _)| *unit == "V" && *s != Source::Math).or(there.first())?;
    let mut all: Vec<Phasor> = there
        .iter()
        .filter_map(|&(source, unit, h)| {
            let lag = if source == from { 0.0 } else { power::by_order(first, h)?.first()?.angle };
            Some(Phasor { source, unit, rms: h.lines[0].rms, angle: if lag == 0.0 { 0.0 } else { -lag } })
        })
        .collect();
    all.sort_by_key(|p| p.source != from);
    (all.len() > 1).then_some((first, all))
}

/// An arrow from the origin to `(x, y)` as one path, with a head for arrows up to `most` long.
fn arrow((x, y): (f64, f64), most: f64) -> Samples {
    let long = x.hypot(y);
    if long == 0.0 {
        return Samples { x: vec![0.0], y: vec![0.0] };
    }
    let (u, v) = (x / long, y / long);
    // (a short one has a head that suits it)
    let k = most.min(4.0 * long);
    let barb = |side: f64| (x - HEAD.0 * k * u - side * HEAD.1 * k * v, y - HEAD.0 * k * v + side * HEAD.1 * k * u);
    // (filled with strokes from its point to its base, close enough to run into each other)
    let mut path = vec![(0.0, 0.0), (x, y), barb(1.0), barb(-1.0), (x, y)];
    path.extend((1..STROKES).flat_map(|k| [barb(1.0 - 2.0 * f64::from(k) / f64::from(STROKES)), (x, y)]));
    Samples { x: path.iter().map(|p| p.0).collect(), y: path.iter().map(|p| p.1).collect() }
}

/// The round number (1, 2 or 5 and noughts) up to `v`.
fn round_down(v: f64) -> f64 {
    let ten = 10_f64.powf((v.log10() + 1e-9).floor());
    [5.0, 2.0, 1.0].into_iter().map(|m| m * ten).find(|r| *r <= v * (1.0 + 1e-9)).unwrap_or(ten)
}

/// Impedance of `v` over `i`, as its rows of the table.
fn impedance(v: &Phasor, i: &Phasor, f0: f64) -> Vec<(&'static str, String)> {
    let size = v.rms / i.rms;
    let angle = turned(v.angle - i.angle);
    let (sin, cos) = angle.to_radians().sin_cos();
    let (r, x) = (size * cos, size * sin);
    let ohms = |v: f64| format_sig(Some(v), "\u{3a9}", 3);
    let mut rows = vec![("Impedance |Z|", ohms(size)), ("Angle of Z", degrees(angle)), ("Resistance R", ohms(r)), ("Reactance X", ohms(x))];
    // what it would be in series with R; within the errors of a scope's 8 bits it is neither
    let w = std::f64::consts::TAU * f0;
    if x > 0.02 * size {
        rows.push(("Series L", format_sig(Some(x / w), "H", 3)));
    } else if x < -0.02 * size {
        rows.push(("Series C", format_sig(Some(-1.0 / (w * x)), "F", 3)));
    }
    rows
}

/// `a` degrees above -180, up to 180.
fn turned(a: f64) -> f64 {
    let t = a.rem_euclid(360.0);
    if t > 180.0 { t - 360.0 } else { t }
}

fn degrees(a: f64) -> String {
    format!("{:.1}\u{b0}", (a * 10.0).round() / 10.0 + 0.0)
}

pub fn figure(prefs: &Prefs, d: &Derived) -> Option<Figure> {
    let (first, all) = phasors(d)?;
    let mut fig = Figure::default();
    prefs.figure.apply(&mut fig);
    fig.style = Style::Plot;
    let unit = all[0].unit;
    // currents beside voltages: drawn so many volts to the ampere, a round number
    let most = |of: &str| all.iter().filter(|p| p.unit == of).map(|p| p.rms).fold(0.0, f64::max);
    let scale = if unit == "V" && most("A") > 0.0 { round_down(most("V") / most("A")) } else { 1.0 };
    let drawn = |p: &Phasor| if p.unit == unit { p.rms } else { p.rms * scale };
    let longest = all.iter().map(drawn).fold(0.0, f64::max);
    let row = |name: String, value: String, role: Option<Role>| Row { item: format!("phasors {name}"), name, value, role, ..Row::default() };
    for p in &all {
        let (sin, cos) = p.angle.to_radians().sin_cos();
        let name = p.source.display();
        let shown = if p.unit == unit { name.clone() } else { format!("{name} (1 {} as {})", p.unit, typeset(&si(scale, unit))) };
        let data = arrow((drawn(p) * cos, drawn(p) * sin), longest);
        fig.traces.push(Trace { name: shown, unit: unit.into(), role: role_of(p.source), marker: Marker::None, path: true, data: Arc::new(data), ..Trace::default() });
        fig.table.push(row(name, format!("{} \u{2220} {}", format_sig(Some(p.rms), p.unit, 3), degrees(p.angle)), Some(role_of(p.source))));
    }
    let of = |u: &str| all.iter().find(|p| p.unit == u && p.source != Source::Math);
    match (of("V"), of("A")) {
        (Some(v), Some(i)) => fig.table.extend(impedance(v, i, first.f0).into_iter().map(|(n, v)| row(n.into(), v, None))),
        // two of a kind: what a circuit makes of the first
        _ if all[1].source != Source::Math => {
            let name = format!("{} / {}", all[1].source.display(), all[0].source.display());
            fig.table.push(row(name, format!("{:.3}", all[1].rms / all[0].rms), None));
        }
        _ => {}
    }
    fig.title = "Phasor diagram".into();
    fig.subtitle = format!("fundamentals at {}  \u{b7}  RMS values, angles from {}", typeset(&si(first.f0, "Hz")), all[0].source.display());
    (fig.x_label, fig.x_unit, fig.x_per_div, fig.x_log) = ("Real part".into(), unit.into(), 0.0, false);
    (fig.y_label, fig.y_unit) = ("Imaginary part".into(), unit.into());
    fig.source = source_line();
    fig.equal = true;
    fig.fit();
    let ends = |f: fn(&Samples) -> &Vec<f64>| {
        let (lo, hi) = fig.traces.iter().flat_map(|t| f(&t.data).iter()).fold((0.0, 0.0), |(lo, hi): (f64, f64), v| (lo.min(*v), hi.max(*v)));
        (lo - 0.12 * longest, hi + 0.12 * longest)
    };
    let (x, y) = (ends(|s| &s.x), ends(|s| &s.y));
    (fig.view.x0, fig.view.x1, fig.view.y0, fig.view.y1) = (x.0, x.1, y.0, y.1);
    Some(fig.made_from(Origin::Phasors))
}

#[cfg(test)]
mod tests {
    use super::super::super::analysis::tests::{sine, taken_apart};
    use super::super::super::analysis::{Pipeline, ProcCfg};
    use super::*;
    use husbb::dsp::MathOp;

    fn tip(fig: &Figure, i: usize) -> (f64, f64) {
        (fig.traces[i].data.x[1], fig.traces[i].data.y[1])
    }

    fn value<'a>(fig: &'a Figure, name: &str) -> &'a str {
        &fig.table.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("no {name}")).value
    }

    #[test]
    fn a_voltage_behind_another_points_down() {
        let late = |amp: f64, by: f64| move |t: f64| sine(1000.0, amp)(t - by / 360.0 / 1000.0);
        let d = taken_apart(late(2.0, 0.0), late(1.0, 60.0), MathOp::Off);
        let fig = figure(&Prefs::default(), &d).unwrap();
        let rms = std::f64::consts::FRAC_1_SQRT_2;
        let ((ax, ay), (bx, by)) = (tip(&fig, 0), tip(&fig, 1));
        assert!((ax - 2.0 * rms).abs() < 0.01 && ay == 0.0);
        assert!((bx - rms * 0.5).abs() < 0.01 && (by + rms * 0.75_f64.sqrt()).abs() < 0.01, "{bx} {by}");
        assert!(fig.has_equal_scales() && fig.view.y0 < by && fig.view.x1 > ax);
        assert!(value(&fig, "CH2 / CH1").starts_with("0.5") || value(&fig, "CH2 / CH1").starts_with("0.49"));
        // a new record turns the arrow and keeps the figure
        let mut fig = fig;
        fig.title = "Mine".into();
        let new = figure(&Prefs::default(), &taken_apart(late(2.0, 0.0), late(1.0, -90.0), MathOp::Off)).unwrap();
        assert_eq!(fig.renew(new), Ok(Vec::new()));
        assert!(tip(&fig, 1).1 > 0.69 && fig.title == "Mine" && fig.view.y1 > 0.7);
        // of two frequencies there is no angle
        assert!(figure(&Prefs::default(), &taken_apart(sine(1000.0, 1.0), sine(3000.0, 1.0), MathOp::Off)).is_none());
    }

    #[test]
    fn a_voltage_and_its_current_give_the_impedance() {
        // 2 V and 0.2 A, 30\u{b0} behind: R 8.66, X 5 ohms, 796 \u{b5}H at 1 kHz
        let d = taken_apart(sine(1000.0, 2.0), |t| sine(1000.0, 2.0)(t - 30.0 / 360.0 / 1000.0), MathOp::Off);
        let d = Pipeline::default().derive_again(&d, &ProcCfg { ohms: [None, Some(10.0)], ..d.cfg }).unwrap();
        let fig = figure(&Prefs::default(), &d).unwrap();
        let near = |name: &str, unit: &str, v: f64| {
            let is = parse_si(value(&fig, name), unit).unwrap();
            assert!((is / v - 1.0).abs() < 0.02, "{name}: {is}");
        };
        near("Impedance |Z|", "\u{3a9}", 10.0);
        near("Resistance R", "\u{3a9}", 8.66);
        near("Reactance X", "\u{3a9}", 5.0);
        near("Series L", "H", 796e-6);
        assert!(fig.traces[1].name.starts_with("CH2 (1 A as ") && tip(&fig, 1).0 > 0.5, "{}", fig.traces[1].name);
        assert_eq!([round_down(9.99), round_down(5.0), round_down(0.3), round_down(1000.0)], [5.0, 5.0, 0.2, 1000.0]);
        assert_eq!((turned(-180.0), turned(190.0)), (180.0, -170.0));
    }
}
