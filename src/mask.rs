//! Pass/fail mask test on the PC: a band around a reference trace, and every new record checked
//! against it. The band is `dy` volts above and below the reference and is widened by `dx`
//! seconds to each side, so edges may move that much in time before a record fails.

use std::io::{self, BufRead, Write};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Mask {
    /// Time of the first point and the spacing of the points, seconds.
    pub t0: f64,
    pub dt: f64,
    /// Lowest and highest allowed value at each point.
    pub lo: Vec<f64>,
    pub hi: Vec<f64>,
}

/// The result of one record.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Verdict {
    /// Samples that fell inside the mask's time span.
    pub checked: usize,
    /// Indexes (in the tested trace) of the samples outside the band.
    pub failures: Vec<usize>,
}

impl Verdict {
    pub fn pass(&self) -> bool {
        self.checked > 0 && self.failures.is_empty()
    }
}

impl Mask {
    /// The band around `v` (sampled every `dt` from `t0`).
    pub fn around(v: &[f64], t0: f64, dt: f64, dx: f64, dy: f64) -> Option<Mask> {
        if v.is_empty() || dt.is_nan() || dt <= 0.0 || !t0.is_finite() {
            return None;
        }
        let k = (dx.max(0.0) / dt).round() as usize;
        let n = v.len();
        let (mut lo, mut hi) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for i in 0..n {
            let w = &v[i.saturating_sub(k)..=(i + k).min(n - 1)];
            let (a, b) = w.iter().filter(|x| x.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &x| (a.min(x), b.max(x)));
            // a window without a valid sample allows anything
            let (a, b) = if a <= b { (a - dy.abs(), b + dy.abs()) } else { (f64::NEG_INFINITY, f64::INFINITY) };
            lo.push(a);
            hi.push(b);
        }
        Some(Mask { t0, dt, lo, hi })
    }

    pub fn len(&self) -> usize {
        self.lo.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lo.is_empty()
    }

    /// Time of point `j`.
    pub fn time(&self, j: usize) -> f64 {
        self.t0 + j as f64 * self.dt
    }

    /// Checks `v` (sampled every `dt` from `t0`, which may differ from the mask's own grid).
    /// Samples outside the mask's time span are not checked.
    pub fn test(&self, v: &[f64], t0: f64, dt: f64) -> Verdict {
        let mut out = Verdict::default();
        let n = self.lo.len();
        if n == 0 || dt.is_nan() || dt <= 0.0 {
            return out;
        }
        for (i, &x) in v.iter().enumerate() {
            if !x.is_finite() {
                continue;
            }
            let j = ((t0 + i as f64 * dt - self.t0) / self.dt).round();
            if j < 0.0 || j >= n as f64 {
                continue;
            }
            let j = j as usize;
            out.checked += 1;
            if x < self.lo[j] || x > self.hi[j] {
                out.failures.push(i);
            }
        }
        out
    }

    /// Time, lower and upper limit, one row per point.
    pub fn write_csv(&self, path: &Path) -> io::Result<()> {
        let mut out = io::BufWriter::new(std::fs::File::create(path)?);
        writeln!(out, "time_s,low,high")?;
        for j in 0..self.len() {
            writeln!(out, "{:.9e},{:.6e},{:.6e}", self.time(j), self.lo[j], self.hi[j])?;
        }
        out.flush()
    }

    /// Reads what [`Mask::write_csv`] writes. The points must be evenly spaced.
    pub fn read_csv(path: &Path) -> io::Result<Mask> {
        let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
        let mut rows: Vec<[f64; 3]> = Vec::new();
        for line in io::BufReader::new(std::fs::File::open(path)?).lines() {
            let line = line?;
            let cells: Vec<f64> = line.split([',', ';', '\t']).filter_map(|c| c.trim().parse().ok()).collect();
            if let [t, lo, hi] = cells[..] {
                rows.push([t, lo, hi]);
            }
        }
        if rows.len() < 2 {
            return Err(bad("a mask needs at least two rows of time, low, high"));
        }
        let dt = (rows[rows.len() - 1][0] - rows[0][0]) / (rows.len() - 1) as f64;
        if dt.is_nan() || dt <= 0.0 {
            return Err(bad("the times must increase"));
        }
        Ok(Mask { t0: rows[0][0], dt, lo: rows.iter().map(|r| r[1]).collect(), hi: rows.iter().map(|r| r[2]).collect() })
    }
}

/// Running totals of a mask test.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tally {
    pub tested: u64,
    pub failed: u64,
    /// Samples outside the band, over all records.
    pub violations: u64,
}

impl Tally {
    pub fn add(&mut self, v: &Verdict) {
        if v.checked == 0 {
            return;
        }
        self.tested += 1;
        if !v.failures.is_empty() {
            self.failed += 1;
            self.violations += v.failures.len() as u64;
        }
    }

    pub fn passed(&self) -> u64 {
        self.tested - self.failed
    }

    /// Failed records over tested records, 0..1.
    pub fn fail_rate(&self) -> f64 {
        if self.tested == 0 { 0.0 } else { self.failed as f64 / self.tested as f64 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(shift: usize) -> Vec<f64> {
        // falling edges at 50, 250, ..., rising edges at 150, 350, ... (plus `shift`)
        (0..1000).map(|i| if (i + 1050 - shift) % 200 < 100 { 1.0 } else { 0.0 }).collect()
    }

    #[test]
    fn band_and_test() {
        let m = Mask::around(&square(0), -0.5e-3, 1e-6, 3e-6, 0.1).unwrap();
        assert_eq!(m.len(), 1000);
        // flat parts: ±0.1 V; near an edge the band spans both levels
        assert_eq!((m.lo[200], m.hi[200]), (0.9, 1.1));
        assert_eq!((m.lo[149], m.hi[149]), (-0.1, 1.1));
        // the same trace passes, an edge 2 samples late passes, 5 samples late fails
        assert!(m.test(&square(0), -0.5e-3, 1e-6).pass());
        assert!(m.test(&square(2), -0.5e-3, 1e-6).pass());
        let v = m.test(&square(5), -0.5e-3, 1e-6);
        assert!(!v.pass() && !v.failures.is_empty(), "{v:?}");
        // a glitch fails at its sample
        let mut g = square(0);
        g[100] = 0.5;
        assert_eq!(m.test(&g, -0.5e-3, 1e-6).failures, vec![100]);
    }

    #[test]
    fn other_time_grid() {
        let m = Mask::around(&vec![0.0; 100], 0.0, 1e-3, 0.0, 0.5).unwrap();
        // half the record lies outside the mask's span: only the overlap is checked
        let v = m.test(&vec![0.2; 100], 0.05, 1e-3);
        assert_eq!(v.checked, 50);
        assert!(v.pass());
        assert!(!m.test(&vec![0.6; 100], 0.0, 0.5e-3).pass());
    }

    #[test]
    fn tally_and_csv() {
        let mut t = Tally::default();
        t.add(&Verdict { checked: 10, failures: vec![] });
        t.add(&Verdict { checked: 10, failures: vec![1, 2] });
        t.add(&Verdict { checked: 0, failures: vec![] });
        assert_eq!((t.tested, t.passed(), t.failed, t.violations), (2, 1, 1, 2));
        assert!((t.fail_rate() - 0.5).abs() < 1e-12);

        let m = Mask::around(&square(0), -0.5e-3, 1e-6, 2e-6, 0.05).unwrap();
        let p = std::env::temp_dir().join(format!("husbb_mask_{}.csv", std::process::id()));
        m.write_csv(&p).unwrap();
        let r = Mask::read_csv(&p).unwrap();
        std::fs::remove_file(&p).ok();
        assert_eq!(r.len(), m.len());
        assert!((r.t0 - m.t0).abs() < 1e-12 && (r.dt - m.dt).abs() < 1e-12);
        assert!(r.lo.iter().zip(&m.lo).all(|(a, b)| (a - b).abs() < 1e-9));
    }
}
