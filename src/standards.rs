//! How much of each harmonic the standards allow: EN 50160 in the voltage of the public mains,
//! IEC 61000-3-2 in the current that a device draws from it.

use serde::{Deserialize, Serialize};

use crate::harmonics::Harmonics;

/// The limits that harmonics are held against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Standard {
    #[default]
    Off,
    /// The voltage of the low-voltage mains, in the edition of 2010. (Its amendment A3 of 2019
    /// allows more of the 15th and the 21st.)
    En50160,
    /// The current of equipment up to 16 A a phase, class A.
    Iec61000,
}

/// EN 50160:2010, table 1: percent of the fundamental, from the 2nd to the 25th.
const EN: [f64; 24] = [2.0, 5.0, 1.0, 6.0, 0.5, 5.0, 0.5, 1.5, 0.5, 3.5, 0.5, 3.0, 0.5, 0.5, 0.5, 2.0, 0.5, 1.5, 0.5, 0.5, 0.5, 1.5, 0.5, 1.5];
/// The THD that EN 50160 allows, in percent, and the order it goes up to.
const EN_THD: (f64, usize) = (8.0, 40);
/// IEC 61000-3-2, table 1 (class A): amperes, from the 2nd to the 14th. Those after it fall with
/// the order.
const IEC: [f64; 13] = [1.08, 2.30, 0.43, 1.14, 0.30, 0.77, 0.23, 0.40, 0.184, 0.33, 0.23 * 8.0 / 12.0, 0.21, 0.23 * 8.0 / 14.0];

/// The percent of the fundamental that EN 50160 allows of harmonic `n`; it has none beyond the 25th.
pub fn en50160(n: f64) -> f64 {
    order(n).and_then(|k| EN.get(k.checked_sub(2)?)).copied().unwrap_or(f64::NAN)
}

/// The amperes that IEC 61000-3-2 allows of harmonic `n` in class A; it has none beyond the 40th.
pub fn iec61000a(n: f64) -> f64 {
    match order(n) {
        Some(k @ 2..=14) => IEC[k - 2],
        Some(k @ 15..=40) if k % 2 == 1 => 0.15 * 15.0 / k as f64,
        Some(k @ 15..=40) => 0.23 * 8.0 / k as f64,
        _ => f64::NAN,
    }
}

fn order(n: f64) -> Option<usize> {
    (n >= 1.0 && n.fract() == 0.0 && n < 1e6).then_some(n as usize)
}

/// What came of holding the harmonics of a signal against a standard.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Verdict {
    /// The orders of which there is more than allowed.
    pub over: Vec<usize>,
    /// The THD is over the one allowed.
    pub thd_over: bool,
    /// Orders whose limit is lower than what the noise of the record can hide.
    pub hidden: Vec<usize>,
}

impl Verdict {
    pub fn passed(&self) -> bool {
        self.over.is_empty() && !self.thd_over
    }

    /// "within", "H3 over", "H3, H5, THD over", and with many "7 over".
    pub fn text(&self) -> String {
        if self.passed() {
            return match self.hidden.len() {
                0 => "within".into(),
                n => format!("within, {n} in the noise"),
            };
        }
        let mut what = if self.over.len() > 4 { vec![format!("{} harmonics", self.over.len())] } else { self.over.iter().map(|k| format!("H{k}")).collect() };
        if self.thd_over {
            what.push("THD".into());
        }
        format!("{} over", what.join(", "))
    }
}

impl Standard {
    pub const ALL: [Standard; 3] = [Standard::Off, Standard::En50160, Standard::Iec61000];

    /// For a button.
    pub fn label(self) -> &'static str {
        match self {
            Standard::Off => "Off",
            Standard::En50160 => "EN 50160",
            Standard::Iec61000 => "IEC 61000-3-2",
        }
    }

    /// For a report: with the edition or the class.
    pub fn name(self) -> &'static str {
        match self {
            Standard::Off => "",
            Standard::En50160 => "EN 50160:2010",
            Standard::Iec61000 => "IEC 61000-3-2, class A",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Standard::Off => "No limits",
            Standard::En50160 => {
                "The voltage of the low-voltage mains: up to the 25th harmonic, and a THD of 8 % (edition of 2010; the later ones allow more of the 15th and the 21st)"
            }
            Standard::Iec61000 => "The current a device draws from the mains, up to 16 A: amperes up to the 40th harmonic, class A. For a channel set to show amperes",
        }
    }

    /// The unit of the signals it is about.
    pub fn unit(self) -> &'static str {
        match self {
            Standard::Off => "",
            Standard::En50160 => "V",
            Standard::Iec61000 => "A",
        }
    }

    /// The RMS it allows of harmonic `k` of a signal in `unit` with the harmonics `h`; none where
    /// it says nothing of it, or where the fundamental that it is a share of is missing.
    pub fn allowed(self, h: &Harmonics, unit: &str, k: usize) -> Option<f64> {
        if unit != self.unit() || h.base().order != 1 {
            return None;
        }
        let v = match self {
            Standard::Off => f64::NAN,
            Standard::En50160 => en50160(k as f64) / 100.0 * h.lines[0].rms,
            Standard::Iec61000 => iec61000a(k as f64),
        };
        v.is_finite().then_some(v)
    }

    /// Harmonic `k` stands clear of the noise and over its limit.
    pub fn is_over(self, h: &Harmonics, unit: &str, k: usize) -> bool {
        self.allowed(h, unit, k).zip(h.line(k)).is_some_and(|(most, l)| l.rms > most && h.is_clear(l))
    }

    /// Holds `h`, of a signal in `unit`, against the limits; none where they are not for it.
    pub fn check(self, h: &Harmonics, unit: &str) -> Option<Verdict> {
        let limits: Vec<(usize, f64)> = (2..=h.lines.len()).filter_map(|k| Some((k, self.allowed(h, unit, k)?))).collect();
        if limits.is_empty() {
            return None;
        }
        let over: Vec<usize> = limits.iter().map(|l| l.0).filter(|k| self.is_over(h, unit, *k)).collect();
        let hidden = limits.iter().filter(|(k, most)| *most < h.floor && !over.contains(k)).map(|l| l.0).collect();
        let thd_over = self == Standard::En50160 && !h.is_pure() && h.thd_to(EN_THD.1).is_some_and(|v| 100.0 * v > EN_THD.0);
        Some(Verdict { over, thd_over, hidden })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harmonics::About;
    use std::f64::consts::TAU;

    /// 50 Hz with an RMS of `base` and these harmonics, as shares of it, over 60 ms.
    fn mains(base: f64, shares: &[(f64, f64)]) -> Harmonics {
        let wave = |t: f64| 2f64.sqrt() * base * ((TAU * 50.0 * t).sin() + shares.iter().map(|(n, s)| s * (TAU * 50.0 * n * t).sin()).sum::<f64>());
        let v: Vec<f64> = (0..6000).map(|k| wave(f64::from(k) * 1e-5)).collect();
        Harmonics::of(&v, 1e5, 0.0, About::Guess(50.0)).unwrap()
    }

    #[test]
    fn the_tables_are_those_of_the_standards() {
        let en: Vec<f64> = [2, 3, 4, 5, 6, 7, 9, 11, 13, 15, 17, 19, 21, 23, 24, 25].map(|n| en50160(f64::from(n))).to_vec();
        assert_eq!(en, [2.0, 5.0, 1.0, 6.0, 0.5, 5.0, 1.5, 3.5, 3.0, 0.5, 2.0, 1.5, 0.5, 1.5, 0.5, 1.5]);
        assert!((3..=12).all(|k| en50160(f64::from(2 * k)) == 0.5));
        for (n, a) in
            [(2, 1.08), (3, 2.3), (4, 0.43), (5, 1.14), (6, 0.3), (7, 0.77), (8, 0.23), (9, 0.4), (11, 0.33), (13, 0.21), (15, 0.15), (39, 2.25 / 39.0), (40, 0.046)]
        {
            assert!((iec61000a(f64::from(n)) - a).abs() < 1e-12, "{n}");
        }
        // even ones fall with the order from the 8th on, without a step
        assert!((4..=20).all(|k| (iec61000a(f64::from(2 * k)) - 1.84 / f64::from(2 * k)).abs() < 1e-12));
        assert!([0.0, 1.0, 2.5, -3.0, 26.0, f64::NAN].iter().all(|n| en50160(*n).is_nan()) && iec61000a(1.0).is_nan() && iec61000a(41.0).is_nan());
    }

    #[test]
    fn a_mains_voltage_is_held_against_its_limits() {
        let check = |shares: &[(f64, f64)]| Standard::En50160.check(&mains(230.0, shares), "V").unwrap();
        let good = check(&[(3.0, 0.045), (5.0, 0.05)]);
        assert!(good.passed() && good.over.is_empty() && good.text().starts_with("within"), "{good:?}");
        let bad = check(&[(3.0, 0.052), (5.0, 0.05), (15.0, 0.007)]);
        assert_eq!((bad.over.clone(), bad.thd_over, bad.text().as_str()), (vec![3, 15], false, "H3, H15 over"));
        // each within its limit, but too many of them
        let many = check(&[(3.0, 0.049), (5.0, 0.059), (7.0, 0.049)]);
        assert_eq!((many.over.len(), many.thd_over, many.text().as_str()), (0, true, "THD over"));
        let most = check(&[(3.0, 0.1), (5.0, 0.1), (7.0, 0.1), (9.0, 0.1), (11.0, 0.1)]);
        assert_eq!(most.text(), "5 harmonics, THD over");
    }

    #[test]
    fn a_current_is_held_against_amperes_whatever_its_fundamental() {
        let small = mains(0.5, &[(3.0, 0.8), (5.0, 0.6), (7.0, 0.4)]);
        assert!(Standard::Iec61000.check(&small, "A").unwrap().over.is_empty());
        let large = mains(5.0, &[(3.0, 0.4), (5.0, 0.25)]);
        assert_eq!(Standard::Iec61000.check(&large, "A").unwrap().over, [5]);
        assert!((Standard::Iec61000.allowed(&large, "A", 5).unwrap() - 1.14).abs() < 1e-12);
        // volts are not for it, nor amperes for the other, and there may be no limits at all
        assert!(Standard::Iec61000.check(&large, "V").is_none() && Standard::En50160.check(&large, "A").is_none());
        assert!(Standard::Off.check(&large, "V").is_none() && Standard::Off.check(&large, "").is_none());
    }

    #[test]
    fn limits_under_the_noise_are_told() {
        let mut h = mains(230.0, &[(3.0, 0.02)]);
        h.floor = 0.007 * 230.0;
        let v = Standard::En50160.check(&h, "V").unwrap();
        assert!(v.passed() && v.hidden.contains(&6) && !v.hidden.contains(&3), "{v:?}");
        assert_eq!(v.text(), format!("within, {} in the noise", v.hidden.len()));
        // without a fundamental there is nothing to be a share of
        h.lines[0].rms = 1e-6;
        assert!(Standard::En50160.check(&h, "V").is_none());
    }
}
