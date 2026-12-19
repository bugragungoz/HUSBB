//! Simulation results exported as text (LTspice: File > Export data as text), read for figures,
//! so a measured waveform and its simulation can share one plot.

/// One run of a simulation: the column names with their units in brackets, as HUSBB names its
/// own ("V(out) (V)"), and the columns, the sweep (time, frequency) first. A `.step` simulation
/// gives one run per step, named after its parameters ("R=1k"); otherwise `step` is empty.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub step: String,
    pub names: Vec<String>,
    pub cols: Vec<Vec<f64>>,
}

/// The unit of a column named like a SPICE probe: V(out) is a voltage, I(R1) and Ix(U1:OUT)
/// are currents, and any other expression with brackets (V(out)/V(in)) has none.
fn probe_unit(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let bare = |prefix: &str| lower.strip_prefix(prefix).and_then(|r| r.strip_suffix(')')).is_some_and(|inner| !inner.contains(['(', ')', '/', '*', '+']));
    if bare("v(") {
        Some("V")
    } else if bare("i(") || bare("ix(") {
        Some("A")
    } else if name.contains('(') && name.ends_with(')') {
        Some("")
    } else {
        None
    }
}

/// The sweep's column, named for a figure: time in seconds, frequency in hertz.
fn sweep_name(name: &str) -> String {
    match name.to_ascii_lowercase().trim_end_matches('.') {
        "time" => "Time (s)".into(),
        "freq" | "frequency" => "Frequency (Hz)".into(),
        "temp" | "temperature" => "Temperature (\u{b0}C)".into(),
        // a DC sweep of a source: V1 in volts, I1 in amperes
        n if n.len() > 1 && n.starts_with('v') && n[1..].chars().all(|c| c.is_ascii_alphanumeric()) => format!("{name} (V)"),
        n if n.len() > 1 && n.starts_with('i') && n[1..].chars().all(|c| c.is_ascii_alphanumeric()) => format!("{name} (A)"),
        _ => name.to_string(),
    }
}

/// A number with whatever unit follows it: "-6.02e+000dB", "-1.8e+002°".
fn number(cell: &str) -> Option<f64> {
    let s = cell.trim().trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.');
    s.parse::<f64>().ok().or_else(|| s.replace(',', ".").parse().ok()).filter(|v| v.is_finite())
}

/// A complex cell of an AC analysis as gain (dB) and phase (degrees): LTspice writes
/// "(-6.02dB,-45°)" in its Bode format and "(0.5,-0.5)" in its cartesian one.
fn complex(cell: &str) -> Option<(f64, f64)> {
    let inner = cell.trim().strip_prefix('(')?.strip_suffix(')')?;
    let (a, b) = inner.split_once(',')?;
    let (x, y) = (number(a)?, number(b)?);
    if a.to_ascii_lowercase().contains("db") {
        return Some((x, y));
    }
    let mag = x.hypot(y);
    Some((if mag > 0.0 { 20.0 * mag.log10() } else { -400.0 }, y.atan2(x).to_degrees()))
}

/// The runs in an LTspice text export, or None when `text` is not one: its first line names the
/// sweep and at least one probe (V(out), I(R1)...), and its columns are tab separated.
pub fn read(text: &str) -> Option<Vec<Run>> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let header = lines.next()?;
    let split = |line: &str| -> Vec<String> {
        if line.contains('\t') { line.split('\t').map(|c| c.trim().to_string()).collect() } else { line.split_whitespace().map(str::to_string).collect() }
    };
    let heads = split(header);
    if heads.len() < 2 || !heads[1..].iter().any(|h| probe_unit(h).is_some_and(|u| !u.is_empty())) {
        return None;
    }
    let mut runs: Vec<Run> = Vec::new();
    // per column after the sweep: complex (gain and phase) or plain, from the first row
    let mut kinds: Option<Vec<bool>> = None;
    let mut step = String::new();
    let mut cols: Vec<Vec<f64>> = Vec::new();
    let flush = |runs: &mut Vec<Run>, step: &str, cols: &mut Vec<Vec<f64>>, kinds: &Option<Vec<bool>>| {
        let Some(kinds) = kinds else { return };
        if cols.first().is_none_or(|c| c.len() < 2) {
            cols.clear();
            return;
        }
        let mut names = vec![sweep_name(&heads[0])];
        for (h, &cx) in heads[1..].iter().zip(kinds) {
            if cx {
                names.push(format!("{h} (dB)"));
                names.push(format!("{h} phase (\u{b0})"));
            } else {
                names.push(format!("{h} ({})", probe_unit(h).unwrap_or("")));
            }
        }
        // "V(out) ()": no unit, no brackets
        for n in &mut names {
            if let Some(s) = n.strip_suffix(" ()") {
                *n = s.to_string();
            }
        }
        runs.push(Run { step: step.to_string(), names, cols: std::mem::take(cols) });
    };
    for line in lines {
        if let Some(info) = line.strip_prefix("Step Information:") {
            flush(&mut runs, &step, &mut cols, &kinds);
            let info = info.split("(Run:").next().unwrap_or(info);
            step = info.split_whitespace().collect::<Vec<_>>().join(" ");
            continue;
        }
        let cells = split(line);
        if cells.len() != heads.len() {
            continue;
        }
        let Some(x) = number(&cells[0]) else { continue };
        let kinds = kinds.get_or_insert_with(|| cells[1..].iter().map(|c| c.starts_with('(')).collect());
        if cols.is_empty() {
            let n = 1 + kinds.iter().map(|&cx| if cx { 2 } else { 1 }).sum::<usize>();
            cols = vec![Vec::new(); n];
        }
        let mut row = vec![x];
        for (c, &cx) in cells[1..].iter().zip(kinds.iter()) {
            if cx {
                let (g, p) = complex(c).unwrap_or((f64::NAN, f64::NAN));
                row.extend([g, p]);
            } else {
                row.push(number(c).unwrap_or(f64::NAN));
            }
        }
        for (col, v) in cols.iter_mut().zip(row) {
            col.push(v);
        }
    }
    flush(&mut runs, &step, &mut cols, &kinds);
    (!runs.is_empty()).then_some(runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transient_export_reads_with_its_units() {
        let text = "time\tV(out)\tV(in)\tI(R1)\n0.000000000000000e+000\t0.000000e+000\t5.000000e+000\t5.0e-003\n1.000000000000000e-004\t2.500000e+000\t5.000000e+000\t2.5e-003\n";
        let runs = read(text).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].names, ["Time (s)", "V(out) (V)", "V(in) (V)", "I(R1) (A)"]);
        assert_eq!(runs[0].cols[0], [0.0, 1e-4]);
        assert_eq!(runs[0].cols[1], [0.0, 2.5]);
        assert_eq!(runs[0].cols[3], [5e-3, 2.5e-3]);
    }

    #[test]
    fn an_ac_export_reads_as_gain_and_phase() {
        // the Bode format, and the cartesian one
        let text = "Freq.\tV(out)\n1.000000000000000e+001\t(-4.34294e-003dB,-7.53982e-001\u{b0})\n1.000000000000000e+003\t(-3.01030e+000dB,-4.50000e+001\u{b0})\n";
        let runs = read(text).unwrap();
        assert_eq!(runs[0].names, ["Frequency (Hz)", "V(out) (dB)", "V(out) phase (\u{b0})"]);
        assert_eq!(runs[0].cols[0], [10.0, 1000.0]);
        assert!((runs[0].cols[1][1] + 3.0103).abs() < 1e-9 && (runs[0].cols[2][1] + 45.0).abs() < 1e-9);
        let text = "Freq.\tV(out)\n1.0e+003\t(5.0e-001,-5.0e-001)\n2.0e+003\t(2.0e-001,-4.0e-001)\n";
        let runs = read(text).unwrap();
        assert!((runs[0].cols[1][0] + 3.0103).abs() < 1e-3, "{:?}", runs[0].cols[1]);
        assert!((runs[0].cols[2][0] + 45.0).abs() < 1e-9);
    }

    #[test]
    fn stepped_runs_come_apart() {
        let text = "time\tV(out)\nStep Information: R=1k  (Run: 1/2)\n0\t0\n1e-3\t1\nStep Information: R=2k  (Run: 2/2)\n0\t0\n0.5e-3\t0.3\n1e-3\t0.6\n";
        let runs = read(text).unwrap();
        assert_eq!(runs.len(), 2);
        assert_eq!((runs[0].step.as_str(), runs[0].cols[0].len()), ("R=1k", 2));
        assert_eq!((runs[1].step.as_str(), runs[1].cols[1].clone()), ("R=2k", vec![0.0, 0.3, 0.6]));
    }

    #[test]
    fn other_tables_are_left_to_the_csv_reader() {
        assert!(read("time_s,ch1_V\n0,1\n1,2\n").is_none());
        assert!(read("Time\tCH1\n0\t1\n1\t2\n").is_none());
        assert!(read("").is_none());
        // a DC sweep of a source names it in volts
        let runs = read("V1\tV(out)\n0\t0\n1\t0.5\n").unwrap();
        assert_eq!(runs[0].names[0], "V1 (V)");
    }
}
