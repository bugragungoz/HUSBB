//! The file HUSBB writes of the harmonics as the figure they were: bars in percent of the
//! fundamental, with the THD that stands at the head of the file.

use super::*;

/// Harmonics shown at first; the file may have more.
const SHOWN: f64 = 25.0;

/// The distortion worked out from the shares, for a file without a head. A small one may be no more
/// than the noise and the converter's steps, which the file does not tell: nothing is said of it.
fn distortion(orders: &[f64], share: &[f64]) -> Option<String> {
    let of = |k: &f64| *k >= 2.0;
    let first = orders.iter().zip(share).find(|(k, p)| **k == 1.0 && p.is_finite() && **p > 0.0)?.1;
    let sum: f64 = orders.iter().zip(share).filter(|(k, p)| of(k) && p.is_finite()).map(|(_, p)| p * p).sum();
    let thd = 100.0 * sum.sqrt() / first;
    (thd >= 1.0).then(|| {
        if thd >= 100.0 {
            format!("{thd:.0}%")
        } else if thd >= 10.0 {
            format!("{thd:.1}%")
        } else {
            format!("{thd:.2}%")
        }
    })
}

/// A figure of the harmonics in a CSV file of HUSBB's (its `text`, and the `names` and `cols` read
/// from it); none of any other file.
pub fn from_harmonics_file(text: &str, names: &[String], cols: &[Vec<f64>]) -> Option<Figure> {
    if names.len() != cols.len() || names.first()? != "harmonic" || names.get(1)? != "freq_Hz" {
        return None;
    }
    let mut fig = Figure {
        title: "Harmonics".into(),
        style: Style::Plot,
        x_label: "Harmonic order".into(),
        x_unit: String::new(),
        x_per_div: 0.0,
        y_label: "Share of the fundamental".into(),
        y_unit: "%".into(),
        ..Figure::default()
    };
    if let Some(f0) = cols[1].first().filter(|f| f.is_finite()) {
        fig.subtitle = crate::measure::typeset(&format!("{} fundamental", crate::measure::si(*f0, "Hz")));
    }
    for (name, col) in names.iter().zip(cols) {
        let Some(source) = name.strip_suffix("_percent") else { continue };
        let role = match source {
            "ch1" => Role::Ch1,
            "ch2" => Role::Ch2,
            "math" => Role::Math,
            _ => continue,
        };
        let label = source.to_ascii_uppercase();
        // "# Harmonics of CH1: fundamental 1kHz  1.19V RMS  THD 18.5 %  DC ..."
        let head = format!("Harmonics of {label}:");
        let thd = text
            .lines()
            .take_while(|l| l.trim_start().starts_with('#'))
            .find(|l| l.contains(&head))
            .and_then(|l| l.split("  ").find_map(|p| p.trim().strip_prefix("THD ")));
        if let Some(value) = thd.map(|t| t.trim().to_string()).or_else(|| distortion(&cols[0], col)) {
            fig.table.push(Row { name: format!("THD {label}"), value, role: Some(role), ..Row::default() });
        }
        let (x, y) = cols[0].iter().zip(col).filter(|(x, y)| x.is_finite() && y.is_finite()).map(|(x, y)| (*x, *y)).unzip();
        fig.traces.push(Trace { name: label, unit: "%".into(), role, curve: Curve::Bars, values: true, data: Arc::new(Samples { x, y }), ..Trace::default() });
    }
    if fig.traces.iter().all(Trace::is_empty) {
        return None;
    }
    fig.fit();
    if fig.view.x1 > SHOWN + 1.0 {
        fig.view.x1 = SHOWN + (1.0 - fig.view.x0).max(0.5);
    }
    Some(fig)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_harmonics_is_a_figure_of_bars_again() {
        let mut text =
            "# Harmonics of CH2: fundamental 1kHz  1.49V RMS  THD 47.3 %  DC 1.65V  over 3 periods\nharmonic,freq_Hz,ch2_Vrms,ch2_percent,ch2_phase_deg\n".to_string();
        for k in 1..=50 {
            text += &format!("{k},{},{},{},0\n", 1000 * k, 1.49 / k as f64, 100.0 / k as f64);
        }
        let (names, cols) = chart::read_columns(&text).unwrap();
        let fig = from_harmonics_file(&text, &names, &cols).unwrap();
        let t = &fig.traces[0];
        assert!(fig.traces.len() == 1 && t.has_bars() && t.role == Role::Ch2 && t.len() == 50 && t.data.y[1] == 50.0);
        assert!(fig.counts() && fig.view.x1 > 25.0 && fig.view.x1 < 26.0, "{:?}", fig.view);
        assert_eq!((fig.table[0].name.as_str(), fig.table[0].value.as_str()), ("THD CH2", "47.3 %"));
        assert!(fig.subtitle.starts_with('1') && fig.subtitle.ends_with("kHz fundamental"));
        // without the head: of the harmonics themselves, sqrt(sum of 1/k^2 from 2 to 50) = 79.1 %
        let bare = text.split_once('\n').unwrap().1;
        assert_eq!(from_harmonics_file(bare, &names, &cols).unwrap().table[0].value, "79.1%");
        assert_eq!(distortion(&[1.0, 2.0], &[100.0, 0.3]), None);
        // any other table is not
        assert!(from_harmonics_file("", &["time_s".into(), "ch1_V".into()], &[vec![0.0], vec![0.0]]).is_none());
    }
}
