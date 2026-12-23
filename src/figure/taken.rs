//! What is measured on the traces of a figure themselves - a simulation's, a file's, a theory's as
//! well as a channel's - for rows of its table that follow the data; and the words for the caption
//! that goes under the figure in a report.

use super::*;
use crate::measure::{Measurements, measure};
use std::cell::RefCell;
use std::sync::Weak;

/// A value that can be measured on a trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    Vpp,
    Max,
    Min,
    Amplitude,
    Mean,
    Rms,
    AcRms,
    Frequency,
    Period,
    Duty,
    Width,
    Rise,
    Fall,
    Overshoot,
}

impl Taken {
    /// What makes sense over any axis, then what takes time along it.
    pub const ALL: [Taken; 14] = [
        Taken::Vpp,
        Taken::Max,
        Taken::Min,
        Taken::Amplitude,
        Taken::Mean,
        Taken::Rms,
        Taken::AcRms,
        Taken::Frequency,
        Taken::Period,
        Taken::Duty,
        Taken::Width,
        Taken::Rise,
        Taken::Fall,
        Taken::Overshoot,
    ];

    /// The name, as the measurements of the scope have it.
    pub fn name(self) -> &'static str {
        match self {
            Taken::Vpp => "Peak-peak",
            Taken::Max => "Maximum",
            Taken::Min => "Minimum",
            Taken::Amplitude => "Amplitude",
            Taken::Mean => "Mean",
            Taken::Rms => "RMS",
            Taken::AcRms => "AC RMS",
            Taken::Frequency => "Frequency",
            Taken::Period => "Period",
            Taken::Duty => "+Duty",
            Taken::Width => "+Width",
            Taken::Rise => "Rise time",
            Taken::Fall => "Fall time",
            Taken::Overshoot => "Overshoot",
        }
    }

    fn called(name: &str) -> Option<Taken> {
        Taken::ALL.into_iter().find(|q| q.name() == name)
    }

    fn of(self, m: &Measurements) -> Option<f64> {
        match self {
            Taken::Vpp => Some(m.vpp),
            Taken::Max => Some(m.vmax),
            Taken::Min => Some(m.vmin),
            Taken::Amplitude => Some(m.vamp),
            Taken::Mean => Some(m.vavg),
            Taken::Rms => Some(m.vrms),
            Taken::AcRms => Some(m.vac),
            Taken::Frequency => m.freq,
            Taken::Period => m.period,
            Taken::Duty => m.duty,
            Taken::Width => m.pos_width,
            Taken::Rise => m.rise,
            Taken::Fall => m.fall,
            Taken::Overshoot => m.overshoot,
        }
    }

    fn told(self, m: Option<&Measurements>, unit: &str) -> String {
        let unit = match self {
            Taken::Frequency => "Hz",
            Taken::Period | Taken::Width | Taken::Rise | Taken::Fall => "s",
            Taken::Duty | Taken::Overshoot => "%",
            _ => unit,
        };
        match m.and_then(|m| self.of(m)).filter(|v| v.is_finite()) {
            None => "--".into(),
            Some(v) if unit.starts_with("dB") => format!("{v:.2} {unit}"),
            Some(v) if matches!(unit, "%" | "\u{b0}") => format!("{v:.2}{unit}"),
            Some(v) => crate::measure::si_sig(v, unit, 4, false),
        }
    }
}

/// The step of the converter that `y` comes from; 0 where there is none to be seen.
fn step_of(y: &[f64], span: f64) -> f64 {
    let step = y.windows(2).map(|w| (w[1] - w[0]).abs()).filter(|d| *d > 1e-9 * span).fold(f64::INFINITY, f64::min);
    if step.is_finite() && step > span / 1024.0 { step } else { 0.0 }
}

fn taken(data: &Samples) -> Option<Measurements> {
    let points: Vec<(f64, f64)> = data.x.iter().copied().zip(data.y.iter().copied()).filter(|(x, y)| x.is_finite() && y.is_finite()).collect();
    let (first, last) = (points.first()?.0, points.last()?.0);
    let n = points.len();
    if n < 2 || last <= first {
        return None;
    }
    let (lo, hi) = points.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let dt = (last - first) / (n - 1) as f64;
    let even = points.iter().enumerate().all(|(k, p)| (p.0 - first - k as f64 * dt).abs() < 0.5 * dt);
    if even {
        let y: Vec<f64> = points.iter().map(|p| p.1).collect();
        return measure(&y, 1.0 / dt, step_of(&y, hi - lo));
    }
    // a simulation takes its steps as it needs them: read off evenly
    let n = (4 * n).clamp(20_000, 400_000);
    let dt = (last - first) / (n - 1) as f64;
    let mut k = 0;
    let y: Vec<f64> = (0..n)
        .map(|i| {
            let x = first + i as f64 * dt;
            while k + 2 < points.len() && points[k + 1].0 < x {
                k += 1;
            }
            let (a, b) = (points[k], points[k + 1]);
            if b.0 > a.0 { a.1 + (b.1 - a.1) * ((x - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { b.1 }
        })
        .collect();
    let m = measure(&y, 1.0 / dt, 0.0)?;
    Some(Measurements { vmax: hi, vmin: lo, vpp: hi - lo, ..m })
}

thread_local! {
    /// What was measured last, by the samples: a figure is worked out again with every change.
    static KNOWN: RefCell<Vec<(Weak<Samples>, Option<Measurements>)>> = const { RefCell::new(Vec::new()) };
}

fn known(data: &Arc<Samples>) -> Option<Measurements> {
    KNOWN.with_borrow_mut(|known| {
        known.retain(|(d, _)| d.strong_count() > 0);
        if let Some((_, m)) = known.iter().find(|(d, _)| std::ptr::eq(d.as_ptr(), Arc::as_ptr(data))) {
            return *m;
        }
        let m = taken(data);
        if known.len() >= 16 {
            known.remove(0);
        }
        known.push((Arc::downgrade(data), m));
        m
    })
}

impl Figure {
    /// What can be measured on trace `i`: nothing on bars and on a path (XY), no times where the
    /// horizontal axis is not one of time.
    pub fn can_take(&self, i: usize) -> &'static [Taken] {
        match self.traces.get(i) {
            Some(t) if t.has_bars() || t.path || t.len() < 2 => &[],
            Some(_) if self.x_unit == "s" => &Taken::ALL,
            Some(_) => &Taken::ALL[..3],
            None => &[],
        }
    }

    /// The row of the table that has `q` of trace `i`: one of its own, or one the scope measured.
    fn row_of(&self, i: usize, q: Taken) -> Option<usize> {
        let own = |r: &Row| matches!(&r.source, RowSource::Trace { trace, value } if *trace == i && value == q.name());
        self.table.iter().position(own).or_else(|| {
            let t = &self.traces.get(i)?;
            let name = format!("{} {}", q.name(), t.name.trim());
            self.table.iter().position(|r| r.source == RowSource::Measured && r.role == Some(t.role) && self.row_name(r) == name)
        })
    }

    /// Whether the table shows `q` of trace `i`.
    pub fn takes(&self, i: usize, q: Taken) -> bool {
        self.table_place != Place::Off && self.row_of(i, q).is_some_and(|k| !self.table[k].hidden)
    }

    /// Puts `q` of trace `i` into the table, or takes it out.
    pub fn take(&mut self, i: usize, q: Taken, on: bool) {
        if on {
            self.open_table();
        }
        match self.row_of(i, q) {
            Some(k) if on || self.table[k].source == RowSource::Measured => self.table[k].hidden = !on,
            Some(k) => {
                self.table.remove(k);
            }
            None if on => {
                self.table.push(Row { source: RowSource::Trace { trace: i, value: q.name().into() }, ..Row::default() });
                self.tell_taken();
            }
            None => {}
        }
    }

    /// Writes the rows measured on the traces as these are now.
    pub(super) fn tell_taken(&mut self) {
        for k in 0..self.table.len() {
            let RowSource::Trace { trace, value } = &self.table[k].source else { continue };
            let Some((t, q)) = self.traces.get(*trace).zip(Taken::called(value)) else {
                // (a file changed by hand)
                self.table[k].source = RowSource::Own;
                continue;
            };
            let name = format!("{} {}", q.name(), t.name.trim()).trim_end().to_string();
            let told = q.told(known(&t.data).as_ref(), &t.unit);
            let row = &mut self.table[k];
            row.value = told;
            *if row.was.is_some() { row.was.get_or_insert_default() } else { &mut row.name } = name;
        }
    }

    /// A caption for the report, in no language but that of the figure: its title and what is
    /// under it, the traces with their scales, and the values of the table.
    pub fn caption(&self) -> String {
        let plain = |s: &str| s.trim().trim_end_matches('.').to_string();
        let head: Vec<String> = [&self.title, &self.subtitle].into_iter().map(|s| plain(s)).filter(|s| !s.is_empty()).collect();
        let scope = self.style == Style::Scope;
        let mut traces: Vec<String> = self
            .visible()
            .filter(|(_, t)| !t.name.trim().is_empty())
            .map(
                |(_, t)| {
                    if scope && !t.unit.is_empty() { format!("{} ({}/div)", t.name.trim(), crate::measure::si(t.per_div, &t.unit)) } else { t.name.trim().to_string() }
                },
            )
            .collect();
        if scope && self.x_unit == "s" {
            traces.extend(self.info.iter().find(|i| i.tag == "H").and_then(|i| i.text.split("  ").next()).map(|t| t.trim().to_string()));
        }
        let rows = if self.table_place == Place::Off { &[][..] } else { &self.table[..] };
        let values: Vec<String> = rows.iter().filter(|r| r.shows() && r.value != "--").map(|r| format!("{} = {}", self.row_name(r).trim(), r.value.trim())).collect();
        let parts = [head.join(": "), traces.join(", "), values.join("; ")];
        let mut out: String = parts.into_iter().filter(|p| !p.is_empty()).map(|p| p + ". ").collect();
        out.truncate(out.trim_end().len());
        crate::measure::typeset(&out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn figure(x: Vec<f64>) -> Figure {
        let y = x.iter().map(|t| 1.0 + 2.0 * (std::f64::consts::TAU * 1e3 * t).sin()).collect();
        let trace = Trace { name: "Vsim".into(), unit: "V".into(), role: Role::Other(0), data: Arc::new(Samples { x, y }), ..Trace::default() };
        Figure { x_unit: "s".into(), traces: vec![trace], ..Figure::default() }
    }

    fn value(fig: &Figure, name: &str) -> String {
        fig.table.iter().find(|r| r.name == name).map(|r| r.value.clone()).unwrap_or_else(|| panic!("no {name}"))
    }

    #[test]
    fn a_trace_is_measured_whatever_its_steps() {
        let even = (0..5000).map(|k| k as f64 * 1e-6).collect();
        // steps that grow and shrink fivefold
        let step = |k: usize| 1e-6 * (3.0 + 2.0 * (k as f64 / 40.0).sin()) / 3.0;
        let uneven = (0..5000)
            .scan(0.0, |t, k| {
                *t += step(k);
                Some(*t)
            })
            .collect();
        for x in [even, uneven] {
            let mut fig = figure(x);
            for q in [Taken::Vpp, Taken::Frequency, Taken::Mean] {
                fig.take(0, q, true);
                assert!(fig.takes(0, q));
            }
            let number = |name: &str| {
                crate::measure::parse_si(&value(&fig, name), "")
                    .or_else(|| crate::measure::parse_si(&value(&fig, name), if name.starts_with('F') { "Hz" } else { "V" }))
                    .unwrap()
            };
            assert!(
                (number("Peak-peak Vsim") - 4.0).abs() < 0.01 && (number("Frequency Vsim") - 1000.0).abs() < 1.0 && (number("Mean Vsim") - 1.0).abs() < 0.03,
                "{:?}",
                fig.table
            );
        }
    }

    #[test]
    fn rows_follow_their_trace() {
        let mut fig = figure((0..5000).map(|k| k as f64 * 1e-6).collect());
        fig.traces.insert(0, Trace { name: "other".into(), ..fig.traces[0].clone() });
        fig.take(1, Taken::Max, true);
        fig.take(0, Taken::Rms, true);
        fig.traces[1].name = "Vout".into();
        let d = Arc::make_mut(&mut fig.traces[1].data);
        d.y.iter_mut().for_each(|y| *y *= 2.0);
        fig.calculate();
        assert_eq!(value(&fig, "Maximum Vout"), "6.000V");
        // the first trace goes, its row too, and the other row stays with its own
        fig.remove_trace(0);
        assert_eq!(fig.table.len(), 1);
        assert_eq!(fig.table[0].source, RowSource::Trace { trace: 0, value: "Maximum".into() });
        fig.take(0, Taken::Max, false);
        assert!(fig.table.is_empty());
        // over another axis there are no times
        fig.x_unit = "Hz".into();
        assert!(!fig.can_take(0).contains(&Taken::Rise) && fig.can_take(0).contains(&Taken::Max));
    }

    #[test]
    fn what_the_scope_measured_is_not_there_twice() {
        let mut fig = figure((0..5000).map(|k| k as f64 * 1e-6).collect());
        fig.table_place = Place::Right;
        fig.table.push(Row { name: "RMS Vsim".into(), value: "1.7V".into(), role: Some(Role::Other(0)), hidden: true, ..Row::default() });
        fig.take(0, Taken::Rms, true);
        assert!(fig.table.len() == 1 && fig.takes(0, Taken::Rms));
        fig.take(0, Taken::Rms, false);
        assert!(fig.table.len() == 1 && fig.table[0].hidden);
    }

    #[test]
    fn a_caption_has_the_title_the_traces_and_the_values() {
        let mut fig = figure((0..5000).map(|k| k as f64 * 1e-6).collect());
        (fig.title, fig.subtitle, fig.style) = ("RC filter".into(), "step response.".into(), Style::Plot);
        fig.take(0, Taken::Max, true);
        assert_eq!(fig.caption().replace(['\u{a0}', '\u{202f}', '\u{2009}'], " "), "RC filter: step response. Vsim. Maximum Vsim = 3.000 V.");
    }
}
