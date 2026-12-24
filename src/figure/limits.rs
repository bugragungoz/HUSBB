//! The limits of a standard on the bars of a figure of harmonics: a mark across each bar where the
//! most that is allowed of that harmonic lies.

use super::*;
use crate::standards::Standard;

/// How a formula says what the first harmonic comes to.
const FIRST: &str = "H1 = ";

impl Figure {
    /// The RMS of the first harmonic of bar trace `i` and its unit, where the figure tells them.
    fn first_harmonic(&self, i: usize) -> Option<(f64, &'static str)> {
        let t = self.traces.get(i)?;
        let first = t.data.x.iter().zip(&t.data.y).find(|(n, _)| **n == 1.0).map(|(_, y)| *y).filter(|y| y.is_finite())?;
        let units = ["V", "A"];
        if let Some(unit) = units.into_iter().find(|u| *u == t.unit) {
            return Some((first, unit));
        }
        // shares are of the first one, unless there is as good as none
        let of_first = if t.has_zero() { (first - 100.0).abs() < 0.5 } else { first.abs() < 0.05 };
        if !of_first {
            return None;
        }
        let row = self.table.iter().find(|r| r.item.starts_with("harmonics H1 RMS") && r.role == Some(t.role));
        // (a file tells the shares alone: those of a voltage, as far as anyone knows)
        let Some(row) = row else { return Some((f64::NAN, "V")) };
        let unit = units.into_iter().find(|u| row.value.ends_with(*u))?;
        Some((crate::measure::parse_si(&row.value, unit)?, unit))
    }

    /// The formula of the limits of `s` for bar trace `i`; none where they are not for it.
    fn limit_of(&self, s: Standard, i: usize) -> Option<String> {
        let t = self.traces.get(i).filter(|t| t.visible && t.has_bars() && !t.is_calculated())?;
        let (first, unit) = self.first_harmonic(i)?;
        if s == Standard::Off || unit != s.unit() {
            return None;
        }
        // as a share of the first harmonic, or as RMS; which of them needs the first one's value
        let (share, rms) = match s {
            Standard::Iec61000 => ("iec61000a(n)/H1", "iec61000a(n)"),
            _ => ("en50160(n)/100", "H1*en50160(n)/100"),
        };
        let level = match t.unit.as_str() {
            "%" if s == Standard::En50160 => "en50160(n)".to_string(),
            "%" => format!("100*{share}"),
            u if u.starts_with("dB") => format!("20*log10({share})"),
            _ => rms.to_string(),
        };
        if !level.contains("H1") {
            return Some(level);
        }
        let first = Some(first).filter(|v| *v > 0.0)?;
        Some(format!("{FIRST}{}\n{level}", told(first)))
    }

    /// The bar traces that the limits of `s` are for, with the formula of each.
    fn limits(&self, s: Standard) -> Vec<(usize, String)> {
        if self.counted().is_none() {
            return Vec::new();
        }
        (0..self.traces.len()).filter_map(|i| Some((i, self.limit_of(s, i)?))).collect()
    }

    /// The standards that have limits for what the bars of the figure are.
    pub fn standards(&self) -> Vec<Standard> {
        Standard::ALL.into_iter().filter(|s| !self.limits(*s).is_empty()).collect()
    }

    /// Marks the limits of `s` on the bars; returns where in the list the first new trace is, none
    /// where the standard says nothing about them.
    pub fn add_limits(&mut self, s: Standard, look: &Look) -> Option<usize> {
        let mut limits = self.limits(s);
        let at = self.traces.len();
        let first = limits.first()?.clone();
        let bars = self.visible().filter(|(_, t)| t.has_bars() && !t.is_calculated()).count();
        // the same for all of them: one mark across all
        let common = limits.len() == bars && limits.iter().all(|l| l.1 == first.1);
        if common {
            limits.truncate(1);
        }
        let free = |m: &Marker| self.traces.iter().all(|t| !t.is_calculated() || t.marker != *m);
        let marker = [Marker::Dash, Marker::Triangle, Marker::Diamond].into_iter().find(free).unwrap_or(Marker::Square);
        for (over, formula) in limits {
            let (role, _) = self.dress(over, None, look);
            let of = &self.traces[over];
            let name = if common { s.name().to_string() } else { format!("{}, {}", s.name(), of.name) };
            let mut calc = Calc::default();
            (calc.formula, calc.of) = (formula, (bars == 1 || !common).then_some(over));
            let (unit, right) = (of.unit.clone(), of.right);
            let name = self.free_name(name);
            self.traces.push(Trace { name, unit, right, role, line: LineStyle::Off, marker, hollow: true, width: 2.5, calc: Some(Box::new(calc)), ..Trace::default() });
        }
        self.calculate();
        Some(at)
    }

    /// What the limits marked across all bars, of whichever trace, are calculated from.
    pub(super) fn is_limit(t: &Trace) -> bool {
        t.calc.as_deref().is_some_and(|c| c.formula.contains("en50160(") || c.formula.contains("iec61000a("))
    }

    /// The first harmonic that a limit is worked out with is that of the data there are now.
    pub(super) fn renew_limits(&mut self) {
        for i in 0..self.traces.len() {
            let t = &self.traces[i];
            let Some(calc) = t.calc.as_deref().filter(|c| Figure::is_limit(t) && c.formula.starts_with(FIRST)) else { continue };
            let Some((first, _)) = calc.of.and_then(|k| self.first_harmonic(k)).filter(|f| f.0 > 0.0) else { continue };
            let rest = calc.formula.find(['\n', ';']).map_or(String::new(), |k| calc.formula[k..].to_string());
            if let Some(c) = self.traces[i].calc.as_mut() {
                c.formula = format!("{FIRST}{}{rest}", told(first));
            }
        }
    }
}

/// A value as a formula has it.
fn told(v: f64) -> String {
    crate::measure::si_sig(v, "", 4, true).replace('\u{b5}', "u")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first ten harmonics of waves with these RMS values of the first one, at 100/n percent.
    fn bars(unit: &str, first: &[(f64, &str)]) -> Figure {
        let x: Vec<f64> = (1..=10).map(f64::from).collect();
        let mut fig = Figure { style: Style::Plot, x_unit: String::new(), y_unit: unit.into(), ..Figure::default() };
        for ((v, u), (name, role)) in first.iter().zip([("CH1", Role::Ch1), ("CH2", Role::Ch2)]) {
            let level = |n: &f64| match unit {
                "%" => 100.0 / n,
                "dB" => -20.0 * n.log10(),
                _ => v / n,
            };
            let data = Arc::new(Samples { y: x.iter().map(level).collect(), x: x.clone() });
            fig.traces.push(Trace { name: name.into(), unit: unit.into(), role, curve: Curve::Bars, data, ..Trace::default() });
            fig.table.push(Row { name: "H1 RMS".into(), value: format!("{v}{u}"), role: Some(role), item: format!("harmonics H1 RMS {name}"), ..Row::default() });
        }
        fig.fit();
        fig.made_from(Origin::Harmonics)
    }

    fn at(fig: &Figure, i: usize, n: f64) -> f64 {
        let d = &fig.traces[i].data;
        d.x.iter().position(|x| *x == n).map_or(f64::NAN, |k| d.y[k])
    }

    #[test]
    fn limits_are_in_the_unit_of_the_bars() {
        let near = |a: f64, b: f64| (a - b).abs() < 2e-3 * b.abs();
        for (unit, third) in [("%", 5.0), ("dB", -26.02), ("V", 11.5)] {
            let mut fig = bars(unit, &[(230.0, "V")]);
            assert_eq!(fig.standards(), [Standard::En50160]);
            let i = fig.add_limits(Standard::En50160, &Look::light()).unwrap();
            let t = &fig.traces[i];
            assert_eq!((t.name.as_str(), t.unit.as_str(), t.marker, t.line), ("EN 50160:2010", unit, Marker::Dash, LineStyle::Off));
            assert!(t.calc.as_ref().unwrap().error.is_none() && near(at(&fig, i, 3.0), third), "{unit}: {}", at(&fig, i, 3.0));
            // the fundamental itself has none
            assert!(!at(&fig, i, 1.0).is_finite() && fig.level_of(i) == Some(0));
            assert!(fig.add_limits(Standard::Iec61000, &Look::light()).is_none());
        }
        for (unit, third) in [("%", 46.0), ("dB", -6.745), ("A", 2.3)] {
            let mut fig = bars(unit, &[(5.0, "A")]);
            assert_eq!(fig.standards(), [Standard::Iec61000]);
            let i = fig.add_limits(Standard::Iec61000, &Look::light()).unwrap();
            assert!(near(at(&fig, i, 3.0), third), "{unit}: {}", at(&fig, i, 3.0));
        }
        // shares of some other harmonic are no shares of the fundamental, and a line is no bar
        let mut fig = bars("%", &[(230.0, "V")]);
        let d = &fig.traces[0].data;
        fig.traces[0].data = Arc::new(Samples { x: d.x.clone(), y: d.y.iter().map(|y| y * 0.3).collect() });
        assert!(fig.standards().is_empty());
        let mut fig = bars("%", &[(230.0, "V")]);
        fig.traces[0].curve = Curve::Lines;
        assert!(fig.standards().is_empty());
    }

    #[test]
    fn two_signals_share_a_limit_only_where_it_is_the_same() {
        let mut same = bars("%", &[(230.0, "V"), (12.0, "V")]);
        let i = same.add_limits(Standard::En50160, &Look::light()).unwrap();
        assert!(same.traces.len() == 3 && same.level_of(i).is_none());
        let mut volts = bars("V", &[(230.0, "V"), (12.0, "V")]);
        let i = volts.add_limits(Standard::En50160, &Look::light()).unwrap();
        assert_eq!([volts.level_of(i), volts.level_of(i + 1)], [Some(0), Some(1)]);
        assert_eq!(volts.traces[i + 1].name, "EN 50160:2010, CH2");
        assert!((at(&volts, i + 1, 3.0) - 0.6).abs() < 1e-3);
        // a voltage beside a current: each its own standard
        let mut both = bars("%", &[(230.0, "V"), (5.0, "A")]);
        assert_eq!(both.standards(), [Standard::En50160, Standard::Iec61000]);
        let i = both.add_limits(Standard::Iec61000, &Look::light()).unwrap();
        assert_eq!((both.level_of(i), both.traces.len()), (Some(1), 3));
    }

    #[test]
    fn limits_follow_a_new_record() {
        let mut fig = bars("%", &[(5.0, "A")]);
        let i = fig.add_limits(Standard::Iec61000, &Look::light()).unwrap();
        assert_eq!(fig.renew(bars("%", &[(10.0, "A")])), Ok(Vec::new()));
        assert!((at(&fig, i, 3.0) - 23.0).abs() < 0.05, "{}", at(&fig, i, 3.0));
        let mut fig = bars("V", &[(230.0, "V")]);
        let i = fig.add_limits(Standard::En50160, &Look::light()).unwrap();
        assert_eq!(fig.renew(bars("V", &[(115.0, "V")])), Ok(Vec::new()));
        assert!((at(&fig, i, 3.0) - 5.75).abs() < 0.01, "{}", at(&fig, i, 3.0));
    }
}
