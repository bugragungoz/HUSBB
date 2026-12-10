//! Limits on measurements: a low and a high bound, the verdict for a value, and a CSV log of the
//! values that fell outside.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::measure::si_sig;

/// Limits are typed by hand: show them, and the values held against them, to the digit.
fn num(v: f64, unit: &str) -> String {
    si_sig(v, unit, 6, true)
}

/// Bounds of one measurement; either may be missing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bounds {
    pub lo: Option<f64>,
    pub hi: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Low,
    High,
}

impl Verdict {
    pub fn failed(self) -> bool {
        self != Verdict::Pass
    }
}

impl Bounds {
    pub fn is_set(&self) -> bool {
        self.lo.is_some() || self.hi.is_some()
    }

    /// Low and high in the right order, whichever way they were typed.
    pub fn sorted(self) -> Self {
        match (self.lo, self.hi) {
            (Some(a), Some(b)) if a > b => Self { lo: Some(b), hi: Some(a) },
            _ => self,
        }
    }

    /// The bounds are inclusive: a value on a bound passes.
    pub fn check(&self, v: f64) -> Verdict {
        if self.lo.is_some_and(|lo| v < lo) {
            Verdict::Low
        } else if self.hi.is_some_and(|hi| v > hi) {
            Verdict::High
        } else {
            Verdict::Pass
        }
    }

    /// "900Hz to 1.1kHz", "≥ 900Hz", "≤ 1.1kHz" or "none".
    pub fn describe(&self, unit: &str) -> String {
        match (self.lo, self.hi) {
            (Some(lo), Some(hi)) => format!("{} to {}", num(lo, unit), num(hi, unit)),
            (Some(lo), None) => format!("≥ {}", num(lo, unit)),
            (None, Some(hi)) => format!("≤ {}", num(hi, unit)),
            (None, None) => "none".into(),
        }
    }

    /// Why `v` failed: "1.21kHz, above 1.1kHz".
    pub fn explain(&self, v: f64, unit: &str) -> String {
        match self.check(v) {
            Verdict::Pass => num(v, unit),
            Verdict::Low => format!("{}, below {}", num(v, unit), num(self.lo.unwrap_or(f64::NAN), unit)),
            Verdict::High => format!("{}, above {}", num(v, unit), num(self.hi.unwrap_or(f64::NAN), unit)),
        }
    }
}

/// Records tested and records that failed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub tested: u64,
    pub failed: u64,
}

impl Counts {
    pub fn add(&mut self, failed: bool) {
        self.tested += 1;
        self.failed += u64::from(failed);
    }

    pub fn fail_rate(&self) -> f64 {
        if self.tested == 0 { 0.0 } else { self.failed as f64 / self.tested as f64 }
    }
}

/// One CSV row per value outside its limits, for unattended runs.
pub struct FailLog {
    out: BufWriter<File>,
    pub path: PathBuf,
    pub rows: u64,
}

impl FailLog {
    /// Creates `<prefix>_limits_<date>_<time>.csv` in `dir`.
    pub fn start(dir: &Path, prefix: &str) -> io::Result<Self> {
        let path = dir.join(format!("{prefix}_limits_{}.csv", crate::record::stamp()));
        let mut out = BufWriter::new(File::create(&path)?);
        writeln!(out, "time,record,measurement,value,unit,low,high,verdict")?;
        out.flush()?;
        Ok(Self { out, path, rows: 0 })
    }

    /// A value of `None` is a measurement that could not be made on the record.
    pub fn row(&mut self, record: u64, measurement: &str, value: Option<f64>, unit: &str, b: &Bounds) -> io::Result<()> {
        let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f");
        let num = |v: Option<f64>| v.map_or(String::new(), |v| format!("{v:e}"));
        let verdict = match value.map(|v| b.check(v)) {
            None => "no value",
            Some(Verdict::Pass) => "pass",
            Some(Verdict::Low) => "low",
            Some(Verdict::High) => "high",
        };
        writeln!(self.out, "{now},{record},{},{},{unit},{},{},{verdict}", measurement.replace(',', ";"), num(value), num(b.lo), num(b.hi))?;
        // flushed per row: a run can end by pulling the plug
        self.out.flush()?;
        self.rows += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts_and_text() {
        let b = Bounds { lo: Some(900.0), hi: Some(1100.0) };
        assert_eq!(b.check(1000.0), Verdict::Pass);
        assert_eq!(b.check(900.0), Verdict::Pass);
        assert_eq!(b.check(1100.0), Verdict::Pass);
        assert_eq!(b.check(899.9), Verdict::Low);
        assert_eq!(b.check(1210.0), Verdict::High);
        assert_eq!(b.describe("Hz"), "900Hz to 1.1kHz");
        assert_eq!(b.explain(1210.0, "Hz"), "1.21kHz, above 1.1kHz");
        assert_eq!(b.explain(850.0, "Hz"), "850Hz, below 900Hz");
        // close to a bound the digits that decide it show
        let tight = Bounds { lo: Some(999.0), hi: Some(1001.0) };
        assert_eq!(tight.describe("Hz"), "999Hz to 1.001kHz");
        assert_eq!(tight.explain(998.8, "Hz"), "998.8Hz, below 999Hz");
        assert_eq!(tight.explain(1001.04, "Hz"), "1.00104kHz, above 1.001kHz");
        let hi = Bounds { lo: None, hi: Some(0.5) };
        assert_eq!(hi.check(-1e9), Verdict::Pass);
        assert_eq!(hi.describe("V"), "≤ 500mV");
        assert_eq!(Bounds { lo: Some(2.0), hi: None }.describe("V"), "≥ 2V");
        assert!(!Bounds::default().is_set());
        assert_eq!(Bounds { lo: Some(5.0), hi: Some(1.0) }.sorted(), Bounds { lo: Some(1.0), hi: Some(5.0) });
    }

    #[test]
    fn counts_and_log() {
        let mut c = Counts::default();
        for f in [false, true, false, false] {
            c.add(f);
        }
        assert_eq!((c.tested, c.failed), (4, 1));
        assert!((c.fail_rate() - 0.25).abs() < 1e-12);

        let dir = std::env::temp_dir().join(format!("husbb_limits_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut log = FailLog::start(&dir, "T").unwrap();
        log.row(7, "Frequency, CH1", Some(1210.0), "Hz", &Bounds { lo: Some(900.0), hi: Some(1100.0) }).unwrap();
        log.row(8, "Rise time CH2", None, "s", &Bounds { lo: None, hi: Some(1e-6) }).unwrap();
        let text = std::fs::read_to_string(&log.path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "time,record,measurement,value,unit,low,high,verdict");
        assert!(lines[1].ends_with(",7,Frequency; CH1,1.21e3,Hz,9e2,1.1e3,high"), "{}", lines[1]);
        assert!(lines[2].ends_with(",8,Rise time CH2,,s,,1e-6,no value"), "{}", lines[2]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
