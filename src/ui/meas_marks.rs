//! Where a measurement is taken: marks over the scope screen for the measurement row under the
//! pointer (or the selected row), so a value can be checked against the trace it comes from.

use husbb::measure::{self, Landmarks, Measurements, si};

use super::analysis::{Derived, MeasItem, MeasKind, Source};

/// One mark. Levels are values of `source`'s trace; times are on the screen's time axis (seconds,
/// 0 at the trigger).
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    /// A level across the screen, named at its right end.
    Level { source: Source, v: f64, label: String },
    /// A time across the screen, named at its top when there is a name.
    Time { t: f64, label: Option<String> },
    /// A time span between two arrows at a level of `source`'s trace, named above it.
    Span { source: Source, a: f64, b: f64, v: f64, label: String },
    /// A point of the trace.
    Point { source: Source, t: f64, v: f64 },
    /// A straight line between two points of the trace (a slope).
    Line { source: Source, a: (f64, f64), b: (f64, f64) },
}

/// The marks of one measurement and a line on how it is taken.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Marks {
    pub marks: Vec<Mark>,
    pub note: String,
}

/// Points drawn for the edge and pulse counts at most.
const MAX_POINTS: usize = 400;

/// The marks of `item` on the record `d`. Timing marks show one cycle: the first whole one in the
/// visible window `view` (seconds), else the first of the record.
pub fn marks(d: &Derived, item: &MeasItem, view: (f64, f64)) -> Marks {
    let mut out = Marks::default();
    let Some((from, to)) = d.measured else { return out };
    let landmarks = |s: Source| -> Option<(Measurements, Landmarks, &'static str)> {
        let t = d.trace(s)?;
        let v: Vec<f64> = t.volts.get(from..to.min(t.volts.len()))?.iter().map(|x| if x.is_finite() { *x } else { 0.0 }).collect();
        let (m, l) = measure::landmarks(&v, 1.0 / d.dt, t.lsb)?;
        Some((m, l, t.unit))
    };
    // seconds on the screen of a sample position in the measured span
    let time = |i: f64| d.time(from as f64 + i);
    let len = |a: f64, b: f64| si((b - a).abs() * d.dt, "s");
    let src = item.source;
    let name = src.display();
    let kind = item.kind;

    if let (true, Some(p)) = (kind.is_power(), d.power()) {
        out.note = format!("P {}, S {}, Q {} of {}", si(p.real, "W"), si(p.apparent, "VA"), si(p.reactive, "var"), item.source_label());
        return out;
    }
    if kind.is_power() {
        out.note = "Needs a voltage on one channel and a current on the other: Scope tab, Measures".into();
        return out;
    }
    if kind.is_pair() {
        let (Some((ma, la, _)), Some((mb, lb, _))) = (landmarks(Source::Ch1), landmarks(Source::Ch2)) else { return out };
        let edges = la.period_edges();
        let half = ma.period.map_or(f64::INFINITY, |p| p / d.dt / 2.0);
        let pairs: Vec<(f64, f64)> = la.rising.iter().filter_map(|&a| Some((a, measure::nearest_edge(a, &lb.rising, half)?))).collect();
        let (a2, b2) = (Source::Ch1.display(), Source::Ch2.display());
        if let Some(&(a, b)) = pick(&pairs, |p| (time(p.0.min(p.1)), time(p.0.max(p.1))), view) {
            out.marks.push(Mark::Time { t: time(a), label: None });
            out.marks.push(Mark::Time { t: time(b), label: None });
            out.marks.push(Mark::Level { source: Source::Ch1, v: ma.vmid, label: format!("{a2} 50 %") });
            out.marks.push(Mark::Level { source: Source::Ch2, v: mb.vmid, label: format!("{b2} 50 %") });
            out.marks.push(Mark::Span { source: Source::Ch1, a: time(a), b: time(b), v: ma.vmid, label: format!("Δt {}", si((b - a) * d.dt, "s")) });
            out.marks.push(Mark::Point { source: Source::Ch1, t: time(a), v: ma.vmid });
            out.marks.push(Mark::Point { source: Source::Ch2, t: time(b), v: mb.vmid });
            if kind == MeasKind::Phase
                && let Some(next) = edges.iter().copied().find(|e| *e > a)
            {
                let v = ma.vbase + 0.25 * ma.vamp;
                out.marks.push(Mark::Time { t: time(next), label: None });
                out.marks.push(Mark::Span { source: Source::Ch1, a: time(a), b: time(next), v, label: format!("T {}", len(a, next)) });
            }
        }
        out.note = match kind {
            MeasKind::Delay => format!("{a2} rising edge to the nearest {b2} rising edge at 50 %; mean of {}", plural(pairs.len(), "edge")),
            _ => format!("how far {b2} lags {a2}, from the fundamentals of both at {a2}'s frequency"),
        };
        out.note = format!("{} {}: {}", kind.name(), item.source_label(), out.note);
        return out;
    }

    let Some((m, l, unit)) = landmarks(src) else { return out };
    let level = |v: f64, what: &str| Mark::Level { source: src, v, label: format!("{what} {}", si(v, unit)) };
    let point = |i: f64, v: f64| Mark::Point { source: src, t: time(i), v };
    let edge_time = |i: f64| Mark::Time { t: time(i), label: None };
    let lower = m.lower();
    let upper = m.upper();
    let mut marks = Vec::new();
    match kind {
        MeasKind::Freq | MeasKind::Period => {
            let edges = l.period_edges();
            let periods: Vec<(f64, f64)> = edges.windows(2).map(|w| (w[0], w[1])).collect();
            if let Some(&(a, b)) = pick(&periods, |p| (time(p.0), time(p.1)), view) {
                marks.extend([edge_time(a), edge_time(b), level(m.vmid, "50 %"), point(a, m.vmid), point(b, m.vmid)]);
                marks.push(Mark::Span { source: src, a: time(a), b: time(b), v: m.vmid, label: format!("T {}", len(a, b)) });
            }
            out.note =
                format!("Between {} edges at 50 % of base to top; mean of {}", if l.rising.len() >= 2 { "rising" } else { "falling" }, plural(periods.len(), "period"));
        }
        MeasKind::PosWidth | MeasKind::NegWidth | MeasKind::Duty | MeasKind::NegDuty => {
            let high = matches!(kind, MeasKind::PosWidth | MeasKind::Duty);
            let (starts, ends) = if high { (&l.rising, &l.falling) } else { (&l.falling, &l.rising) };
            let pulses: Vec<(f64, f64)> = starts.iter().filter_map(|&a| Some((a, ends.iter().copied().find(|&e| e > a)?))).collect();
            if let Some(&(a, b)) = pick(&pulses, |p| (time(p.0), time(p.1)), view) {
                let sign = if high { "+" } else { "−" };
                marks.extend([edge_time(a), edge_time(b), level(m.vmid, "50 %"), point(a, m.vmid), point(b, m.vmid)]);
                marks.push(Mark::Span { source: src, a: time(a), b: time(b), v: m.vmid, label: format!("{sign}W {}", len(a, b)) });
                if matches!(kind, MeasKind::Duty | MeasKind::NegDuty)
                    && let Some(next) = starts.iter().copied().find(|&e| e > a)
                {
                    let v = if high { m.vbase + 0.25 * m.vamp } else { m.vbase + 0.75 * m.vamp };
                    marks.push(edge_time(next));
                    marks.push(Mark::Span { source: src, a: time(a), b: time(next), v, label: format!("T {}", len(a, next)) });
                }
            }
            let what = if high { "rising to falling edge" } else { "falling to rising edge" };
            out.note = match kind {
                MeasKind::Duty | MeasKind::NegDuty => format!("Width ({what} at 50 %) over the period; mean of {}", plural(pulses.len(), "pulse")),
                _ => format!("From the {what} at 50 % of base to top; mean of {}", plural(pulses.len(), "pulse")),
            };
        }
        MeasKind::Rise | MeasKind::Fall | MeasKind::SlewRise | MeasKind::SlewFall => {
            let rising = matches!(kind, MeasKind::Rise | MeasKind::SlewRise);
            let all = if rising { &l.rises } else { &l.falls };
            if let Some(&(a, b)) = pick(all, |p| (time(p.0), time(p.1)), view) {
                let (va, vb) = if rising { (lower, upper) } else { (upper, lower) };
                marks.extend([edge_time(a), edge_time(b), level(upper, "90 %"), level(lower, "10 %"), point(a, va), point(b, vb)]);
                let name = if rising { "tr" } else { "tf" };
                marks.push(Mark::Span { source: src, a: time(a), b: time(b), v: m.vmid, label: format!("{name} {}", len(a, b)) });
                if matches!(kind, MeasKind::SlewRise | MeasKind::SlewFall) {
                    marks.push(Mark::Line { source: src, a: (time(a), va), b: (time(b), vb) });
                }
            }
            let (from_to, what) = if rising { ("10 % to 90 %", "rising") } else { ("90 % to 10 %", "falling") };
            out.note = match kind {
                MeasKind::SlewRise | MeasKind::SlewFall => format!("80 % of the amplitude over the {what} time ({from_to} of base to top)"),
                _ => format!("{from_to} of base to top; mean of {}", plural(all.len(), &format!("{what} edge"))),
            };
        }
        MeasKind::Vpp => {
            marks.extend([level(m.vmax, "max"), level(m.vmin, "min"), point(l.imax as f64, m.vmax), point(l.imin as f64, m.vmin)]);
            out.note = "Highest minus lowest sample".into();
        }
        MeasKind::Vmax | MeasKind::TMax => {
            marks.extend([level(m.vmax, "max"), point(l.imax as f64, m.vmax)]);
            if kind == MeasKind::TMax {
                marks.push(Mark::Time { t: time(l.imax as f64), label: Some(format!("t {}", si(time(l.imax as f64), "s"))) });
            }
            out.note = if kind == MeasKind::TMax { "Time of the first highest sample, from the trigger".into() } else { "Highest sample".into() };
        }
        MeasKind::Vmin | MeasKind::TMin => {
            marks.extend([level(m.vmin, "min"), point(l.imin as f64, m.vmin)]);
            if kind == MeasKind::TMin {
                marks.push(Mark::Time { t: time(l.imin as f64), label: Some(format!("t {}", si(time(l.imin as f64), "s"))) });
            }
            out.note = if kind == MeasKind::TMin { "Time of the first lowest sample, from the trigger".into() } else { "Lowest sample".into() };
        }
        MeasKind::Vtop | MeasKind::Vbase | MeasKind::Vamp => {
            let pulse = m.overshoot.is_some();
            if kind != MeasKind::Vbase {
                marks.push(level(m.vtop, "top"));
            }
            if kind != MeasKind::Vtop {
                marks.push(level(m.vbase, "base"));
            }
            out.note = match (kind, pulse) {
                (MeasKind::Vamp, _) => "Top minus base".into(),
                (_, true) => "The flat level of a pulse: the most common value of its half".into(),
                (_, false) => "No flat levels in this trace: the highest and lowest sample".into(),
            };
        }
        MeasKind::Upper | MeasKind::Middle | MeasKind::Lower => {
            let (v, what) = match kind {
                MeasKind::Upper => (upper, "90 %"),
                MeasKind::Lower => (lower, "10 %"),
                _ => (m.vmid, "50 %"),
            };
            marks.extend([level(m.vtop, "top"), level(v, what), level(m.vbase, "base")]);
            out.note = format!("{what} of the way from base to top");
        }
        MeasKind::Vavg => {
            marks.push(level(m.vavg, "mean"));
            out.note = "Mean of every sample".into();
        }
        MeasKind::Vrms | MeasKind::Dbv | MeasKind::Dbu | MeasKind::Dbm => {
            marks.push(level(m.vrms, "RMS"));
            out.note = match kind {
                MeasKind::Dbv => "RMS in dB relative to 1 V".into(),
                MeasKind::Dbu => "RMS in dB relative to 0.775 V (1 mW in 600 Ω)".into(),
                MeasKind::Dbm => "Power in a 50 Ω load, dB relative to 1 mW".into(),
                _ => "RMS of every sample, DC included".into(),
            };
        }
        MeasKind::Vac => {
            marks.extend([level(m.vavg, "mean"), level(m.vavg + m.vac, "+AC RMS"), level(m.vavg - m.vac, "−AC RMS")]);
            out.note = "RMS around the mean: DC removed".into();
        }
        MeasKind::CycleMean | MeasKind::CycleRms | MeasKind::CycleArea => {
            let edges = l.period_edges();
            if edges.len() >= 2 {
                let (a, b) = (edges[0], edges[1]);
                marks.extend([edge_time(a), edge_time(b)]);
                let v = match kind {
                    MeasKind::CycleMean => m.cycle_mean,
                    MeasKind::CycleRms => m.cycle_rms,
                    _ => Some(0.0),
                };
                if let Some(v) = v {
                    let what = match kind {
                        MeasKind::CycleMean => "mean",
                        MeasKind::CycleRms => "RMS",
                        _ => "0",
                    };
                    marks.push(level(v, what));
                }
                marks.push(Mark::Span { source: src, a: time(a), b: time(b), v: m.vmid, label: format!("T {}", len(a, b)) });
            }
            out.note = "Over the first whole period of the record".into();
        }
        MeasKind::Area => {
            marks.push(level(0.0, "0"));
            out.note = "Integral of the trace above 0 minus below it".into();
        }
        MeasKind::Overshoot => {
            marks.extend([level(m.vmax, "max"), level(m.vtop, "top"), level(m.vbase, "base"), point(l.imax as f64, m.vmax)]);
            out.note = "(max − top) over the amplitude (top − base)".into();
        }
        MeasKind::Preshoot => {
            marks.extend([level(m.vtop, "top"), level(m.vbase, "base"), level(m.vmin, "min"), point(l.imin as f64, m.vmin)]);
            out.note = "(base − min) over the amplitude (top − base)".into();
        }
        MeasKind::Crest => {
            let (i, peak) = if m.vmax.abs() >= m.vmin.abs() { (l.imax, m.vmax) } else { (l.imin, m.vmin) };
            marks.extend([level(peak, "peak"), level(m.vrms, "RMS"), point(i as f64, peak)]);
            out.note = "Peak over RMS".into();
        }
        MeasKind::RisingEdges | MeasKind::FallingEdges | MeasKind::PosPulses | MeasKind::NegPulses => {
            marks.push(level(m.vmid, "50 %"));
            let edges: Vec<f64> = match kind {
                MeasKind::RisingEdges => l.rising.clone(),
                MeasKind::FallingEdges => l.falling.clone(),
                _ => {
                    let high = kind == MeasKind::PosPulses;
                    let (starts, ends) = if high { (&l.rising, &l.falling) } else { (&l.falling, &l.rising) };
                    starts.iter().filter_map(|&a| Some([a, ends.iter().copied().find(|&e| e > a)?])).flatten().collect()
                }
            };
            marks.extend(edges.iter().take(MAX_POINTS).map(|&i| point(i, m.vmid)));
            out.note = "Crossings of 50 % of base to top, with 10 % hysteresis against noise".into();
        }
        MeasKind::BurstWidth => {
            let first = l.rising.first().into_iter().chain(l.falling.first()).copied().fold(f64::INFINITY, f64::min);
            let last = l.rising.last().into_iter().chain(l.falling.last()).copied().fold(f64::NEG_INFINITY, f64::max);
            if last > first {
                marks.extend([edge_time(first), edge_time(last), point(first, m.vmid), point(last, m.vmid)]);
                marks.push(Mark::Span { source: src, a: time(first), b: time(last), v: m.vmid, label: len(first, last) });
            }
            out.note = "From the first to the last edge at 50 %".into();
        }
        MeasKind::Thd => {
            // the whole periods it is worked out over
            if let Some((_, h)) = d.harmonics.iter().find(|(s, _)| *s == src) {
                let end = h.periods as f64 / h.f0 / d.dt;
                marks.extend([edge_time(0.0), edge_time(end)]);
                let label = if h.periods == 1 { "1 period".to_string() } else { format!("{} periods", h.periods) };
                marks.push(Mark::Span { source: src, a: time(0.0), b: time(end), v: m.vbase + 0.25 * m.vamp, label });
                out.note = format!("Harmonics 2 to {} together over the fundamental of {}", h.lines.len(), si(h.f0, "Hz"));
            } else {
                out.note = "The harmonics over the fundamental, for a signal that repeats: show a period and a half of it or more".into();
            }
        }
        MeasKind::Delay | MeasKind::Phase | MeasKind::RealPower | MeasKind::ApparentPower | MeasKind::ReactivePower | MeasKind::PowerFactor | MeasKind::CosPhi => {}
    }
    out.marks = marks;
    if d.measured != Some((0, d.points())) {
        out.note.push_str(" · in the gate");
    }
    out.note = format!("{} {name}: {}", kind.name(), out.note);
    out
}

/// The first item that lies wholly in the visible window, else the first that starts in it, else
/// the first.
fn pick<T>(items: &[T], span: impl Fn(&T) -> (f64, f64), (t0, t1): (f64, f64)) -> Option<&T> {
    items
        .iter()
        .find(|x| {
            let (a, b) = span(x);
            a >= t0 && b <= t1
        })
        .or_else(|| items.iter().find(|x| span(x).0 >= t0 && span(x).0 <= t1))
        .or_else(|| items.first())
}

fn plural(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_prefers_a_whole_item_in_view() {
        let spans = [(0.0, 1.0), (1.0, 2.0), (2.0, 3.0)];
        let f = |p: &(f64, f64)| *p;
        assert_eq!(pick(&spans, f, (0.5, 2.5)), Some(&(1.0, 2.0)));
        assert_eq!(pick(&spans, f, (1.5, 2.5)), Some(&(2.0, 3.0)));
        assert_eq!(pick(&spans, f, (5.0, 6.0)), Some(&(0.0, 1.0)));
        assert_eq!(pick::<(f64, f64)>(&[], f, (0.0, 1.0)), None);
    }
}
