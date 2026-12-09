//! Recording on the PC: every record to its own CSV file, a measurement log (one row per
//! record), and WAV export for audio tools.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::export::{time_axis, write_csv};
use crate::protocol::Acquisition;
use crate::scope::Settings;

fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d_%H%M%S").to_string()
}

/// Writes each record to `<folder>/rec_000001.csv`, `rec_000002.csv`, ...
pub struct WaveRecorder {
    pub dir: PathBuf,
    pub count: u64,
}

impl WaveRecorder {
    /// Creates a new folder `HUSBB_DSO2D15_rec_<date>_<time>` inside `parent`.
    pub fn start(parent: &Path, prefix: &str) -> io::Result<Self> {
        let dir = parent.join(format!("{prefix}_rec_{}", stamp()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir, count: 0 })
    }

    pub fn write(&mut self, acq: &Acquisition, settings: &Settings, channels: &[usize]) -> io::Result<()> {
        self.count += 1;
        write_csv(&self.dir.join(format!("rec_{:06}.csv", self.count)), acq, settings, channels)
    }
}

/// CSV with a timestamp and one column per measurement, one row per record.
pub struct MeasureLog {
    out: BufWriter<File>,
    pub path: PathBuf,
    pub rows: u64,
    t0: std::time::Instant,
}

impl MeasureLog {
    pub fn start(parent: &Path, prefix: &str, columns: &[String]) -> io::Result<Self> {
        let path = parent.join(format!("{prefix}_log_{}.csv", stamp()));
        let mut out = BufWriter::new(File::create(&path)?);
        write!(out, "time,elapsed_s")?;
        for c in columns {
            write!(out, ",{}", c.replace(',', ";"))?;
        }
        writeln!(out)?;
        out.flush()?;
        Ok(Self { out, path, rows: 0, t0: std::time::Instant::now() })
    }

    pub fn row(&mut self, values: &[Option<f64>]) -> io::Result<()> {
        let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f");
        write!(self.out, "{now},{:.3}", self.t0.elapsed().as_secs_f64())?;
        for v in values {
            match v {
                Some(x) if x.is_finite() => write!(self.out, ",{x:.6e}")?,
                _ => write!(self.out, ",")?,
            }
        }
        writeln!(self.out)?;
        self.rows += 1;
        // flushed every row: a log that stops with the app (or a lost USB link) keeps its data
        self.out.flush()
    }
}

/// 32-bit float WAV at the record's sample rate, one audio channel per scope channel. Full screen
/// height (±4 divisions) is ±1.0, so audio tools show the trace as the scope did.
pub fn write_wav(path: &Path, acq: &Acquisition, settings: &Settings, channels: &[usize]) -> io::Result<()> {
    let _ = settings;
    let cols: Vec<Vec<f32>> = channels
        .iter()
        .filter_map(|&ch| {
            let full = 4.0 * acq.header.volts_per_div[ch - 1];
            Some(acq.volts(ch)?.into_iter().map(|v| if full > 0.0 { (v / full) as f32 } else { 0.0 }).collect())
        })
        .collect();
    if cols.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "no channel to write"));
    }
    let frames = cols[0].len() as u32;
    let nch = cols.len() as u16;
    let rate = acq.header.sample_rate.round().clamp(1.0, u32::MAX as f64) as u32;
    let data_len = frames * nch as u32 * 4;
    let mut f = BufWriter::new(File::create(path)?);
    f.write_all(b"RIFF")?;
    f.write_all(&(4 + (8 + 16) + (8 + 4) + (8 + data_len)).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&3u16.to_le_bytes())?; // IEEE float
    f.write_all(&nch.to_le_bytes())?;
    f.write_all(&rate.to_le_bytes())?;
    f.write_all(&rate.saturating_mul(nch as u32 * 4).to_le_bytes())?;
    f.write_all(&(nch * 4).to_le_bytes())?;
    f.write_all(&32u16.to_le_bytes())?;
    f.write_all(b"fact")?;
    f.write_all(&4u32.to_le_bytes())?;
    f.write_all(&frames.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data_len.to_le_bytes())?;
    for i in 0..frames as usize {
        for c in &cols {
            f.write_all(&c[i].to_le_bytes())?;
        }
    }
    f.flush()
}

/// A saved waveform: time axis and values, for reference traces.
#[derive(Debug, Clone, PartialEq)]
pub struct Waveform {
    pub time: Vec<f64>,
    pub values: Vec<f64>,
}

impl Waveform {
    pub fn from_record(acq: &Acquisition, settings: &Settings, values: Vec<f64>) -> Self {
        Self { time: time_axis(acq, settings), values }
    }

    pub fn save_csv(&self, path: &Path, column: &str) -> io::Result<()> {
        let mut f = BufWriter::new(File::create(path)?);
        writeln!(f, "time_s,{column}")?;
        for (t, v) in self.time.iter().zip(&self.values) {
            writeln!(f, "{t:.9e},{v:.6e}")?;
        }
        f.flush()
    }

    /// Reads the first two numeric columns of a CSV (header lines and comments are skipped), as
    /// written by HUSBB's own CSV export.
    pub fn load_csv(path: &Path) -> io::Result<Self> {
        let text = std::fs::read_to_string(path)?;
        let (mut time, mut values) = (Vec::new(), Vec::new());
        for line in text.lines() {
            let mut it = line.split([',', ';', '\t']).map(str::trim);
            if let (Some(Ok(t)), Some(Ok(v))) = (it.next().map(str::parse::<f64>), it.next().map(str::parse::<f64>)) {
                time.push(t);
                values.push(v);
            }
        }
        if time.len() < 2 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "no time/value columns found"));
        }
        Ok(Self { time, values })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Header, Trace};

    fn acq() -> Acquisition {
        Acquisition {
            header: Header {
                running: true,
                triggered: true,
                total: 0,
                offsets: [0; 4],
                volts_per_div: [1.0, 2.0, 0.0, 0.0],
                enabled: [true, true, false, false],
                sample_rate: 1e6,
            },
            traces: vec![Trace { channel: 1, samples: vec![0, 25, 50, -25] }, Trace { channel: 2, samples: vec![0, 0, 25, 25] }],
        }
    }

    #[test]
    fn wav_layout() {
        let dir = std::env::temp_dir().join(format!("husbb_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.wav");
        write_wav(&p, &acq(), &Settings::default(), &[1, 2]).unwrap();
        let b = std::fs::read(&p).unwrap();
        assert_eq!(&b[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize, b.len() - 8);
        assert_eq!(u16::from_le_bytes(b[22..24].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(b[24..28].try_into().unwrap()), 1_000_000);
        // second frame, CH1: 25 counts = 1 div of 4 -> 0.25
        let at = b.len() - 4 * 4 * 2 + 8;
        assert_eq!(f32::from_le_bytes(b[at..at + 4].try_into().unwrap()), 0.25);
        let ref_path = dir.join("r.csv");
        let w = Waveform { time: vec![0.0, 1.0, 2.0], values: vec![1.0, 2.0, 3.0] };
        w.save_csv(&ref_path, "ch1_V").unwrap();
        assert_eq!(Waveform::load_csv(&ref_path).unwrap(), w);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
