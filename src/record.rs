//! Recording on the PC: every record to its own CSV file, a measurement log (one row per
//! record), and WAV export for audio tools.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::export::time_axis;
use crate::formats::{CsvFormat, Table};
use crate::protocol::Acquisition;
use crate::scope::Settings;

pub(crate) fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d_%H%M%S").to_string()
}

/// Writes each record to `<folder>/rec_000001.csv`, `rec_000002.csv`, ... in the CSV format of
/// Settings.
pub struct WaveRecorder {
    pub dir: PathBuf,
    pub count: u64,
    /// Records to save before the recording ends by itself; 0 for no limit.
    pub limit: u64,
    pub started: Instant,
    fmt: CsvFormat,
}

impl WaveRecorder {
    /// Creates a new folder `HUSBB_DSO2D15_rec_<date>_<time>` inside `parent`.
    pub fn start(parent: &Path, prefix: &str, fmt: CsvFormat, limit: u64) -> io::Result<Self> {
        let dir = parent.join(format!("{prefix}_rec_{}", stamp()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir, count: 0, limit, started: Instant::now(), fmt })
    }

    /// Saves the next record: time, then the channels in volts, or in
    /// amperes where `ohms` has the volts for each. `comments` (the first one a title)
    /// go above the columns as `#` lines when the format has them, with the record's number.
    pub fn write(&mut self, acq: &Acquisition, settings: &Settings, channels: &[usize], ohms: [Option<f64>; 2], comments: &[String]) -> io::Result<()> {
        self.count += 1;
        let k = self.fmt.time_scale();
        let time: Vec<f64> = time_axis(acq, settings).into_iter().map(|t| t * k).collect();
        let shunt = |ch: usize| ohms.get(ch - 1).copied().flatten();
        let volts: Vec<(usize, Vec<f64>)> = channels
            .iter()
            .filter_map(|&ch| {
                let v = acq.volts(ch)?;
                Some((ch, if let Some(r) = shunt(ch) { v.into_iter().map(|x| x / r).collect() } else { v }))
            })
            .collect();
        let mut names = vec![format!("time_{}", self.fmt.time_unit())];
        names.extend(volts.iter().map(|(ch, _)| format!("ch{ch}_{}", if shunt(*ch).is_some() { "A" } else { "V" })));
        let mut columns: Vec<&[f64]> = vec![&time];
        columns.extend(volts.iter().map(|(_, v)| v.as_slice()));
        let mut lines = comments.to_vec();
        lines.insert(lines.len().min(1), format!("record {} of the recording", self.count));
        Table { names, columns }.write_csv(&self.dir.join(format!("rec_{:06}.csv", self.count)), &self.fmt, &lines)
    }

    /// The limit is reached.
    pub fn done(&self) -> bool {
        self.limit > 0 && self.count >= self.limit
    }
}

/// CSV with a timestamp and one column per measurement, one row per record, in the CSV format of
/// Settings.
pub struct MeasureLog {
    out: BufWriter<File>,
    pub path: PathBuf,
    pub rows: u64,
    pub started: Instant,
    /// How long to log before the log ends by itself.
    pub limit: Option<Duration>,
    fmt: CsvFormat,
}

impl MeasureLog {
    /// `comments` go above the column names as `#` lines when the format has them.
    pub fn start(parent: &Path, prefix: &str, columns: &[String], fmt: CsvFormat, comments: &[String], limit: Option<Duration>) -> io::Result<Self> {
        let path = parent.join(format!("{prefix}_log_{}.csv", stamp()));
        let mut out = BufWriter::new(File::create(&path)?);
        let sep = fmt.sep_char();
        if fmt.header {
            for c in comments {
                writeln!(out, "# {c}")?;
            }
        }
        write!(out, "time{sep}elapsed_s")?;
        for c in columns {
            // a name never splits a column
            write!(out, "{sep}{}", c.replace(sep, " "))?;
        }
        writeln!(out)?;
        out.flush()?;
        Ok(Self { out, path, rows: 0, started: Instant::now(), limit, fmt })
    }

    pub fn row(&mut self, values: &[Option<f64>]) -> io::Result<()> {
        let sep = self.fmt.sep_char();
        let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f");
        let elapsed = format!("{:.3}", self.started.elapsed().as_secs_f64());
        let elapsed = if self.fmt.decimal_comma { elapsed.replace('.', ",") } else { elapsed };
        write!(self.out, "{now}{sep}{elapsed}")?;
        for v in values {
            write!(self.out, "{sep}{}", v.map_or(String::new(), |x| self.fmt.num(x, self.fmt.digits)))?;
        }
        writeln!(self.out)?;
        self.rows += 1;
        // flushed every row: a log that stops with the app (or a lost USB link) keeps its data
        self.out.flush()
    }

    /// The time limit is reached.
    pub fn done(&self) -> bool {
        self.limit.is_some_and(|l| self.started.elapsed() >= l)
    }
}

/// 32-bit float WAV at the record's sample rate, one audio channel per scope channel. Full screen
/// height (±4 divisions) is ±1.0, so audio tools show the trace as the scope did.
pub fn write_wav(path: &Path, acq: &Acquisition, channels: &[usize]) -> io::Result<()> {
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

    /// Reads the first two numeric columns of a CSV or text file, in any of the forms HUSBB
    /// writes (comma, semicolon or tab, decimal commas, `#` lines); a column named in ms, µs or mV
    /// is read in seconds or volts.
    pub fn load_csv(path: &Path) -> io::Result<Self> {
        let text = crate::formats::read_text(path)?;
        let (names, cols) = crate::chart::read_columns(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let (kt, kv) = (crate::figure::column_scale(&names[0]), crate::figure::column_scale(&names[1]));
        let (time, values): (Vec<f64>, Vec<f64>) = cols[0].iter().zip(&cols[1]).filter(|(t, v)| t.is_finite() && v.is_finite()).map(|(t, v)| (t * kt, v * kv)).unzip();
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
        write_wav(&p, &acq(), &[1, 2]).unwrap();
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

    #[test]
    fn recordings_and_logs_follow_the_csv_format() {
        let dir = std::env::temp_dir().join(format!("husbb_rec_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Turkish Excel: semicolons, decimal commas; time in ms; the settings above the columns
        let fmt = CsvFormat { decimal_comma: true, time_exp: -3, header: true, ..CsvFormat::default() };
        let settings = Settings::default();
        let mut rec = WaveRecorder::start(&dir, "T", fmt, 2).unwrap();
        rec.write(&acq(), &settings, &[1, 2], [None; 2], &["HUSBB test".into(), "CH1 1 V/div".into()]).unwrap();
        assert!(!rec.done());
        rec.write(&acq(), &settings, &[1], [Some(0.1), None], &[]).unwrap();
        assert!(rec.done());
        let first = rec.dir.join("rec_000001.csv");
        let text = std::fs::read_to_string(&first).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(&lines[..4], &["# HUSBB test", "# record 1 of the recording", "# CH1 1 V/div", "time_ms;ch1_V;ch2_V"]);
        assert!(lines[5].contains(','), "{}", lines[5]);
        // read back as a reference in seconds and volts
        let w = Waveform::load_csv(&first).unwrap();
        assert_eq!(w.values, acq().volts(1).unwrap());
        let t = time_axis(&acq(), &settings);
        assert!(w.time.iter().zip(&t).all(|(a, b)| (a - b).abs() < 1e-12), "{:?} {t:?}", w.time);
        assert_eq!(std::fs::read_to_string(rec.dir.join("rec_000002.csv")).unwrap().lines().next(), Some("# record 2 of the recording"));

        let cols = ["Frequency CH1 [Hz]".to_string(), "Peak;peak CH1 [V]".to_string()];
        let mut log = MeasureLog::start(&dir, "T", &cols, fmt, &["HUSBB test".into()], None).unwrap();
        log.row(&[Some(1000.5), None]).unwrap();
        log.row(&[Some(999.25), Some(2.5)]).unwrap();
        assert!(!log.done());
        let text = std::fs::read_to_string(&log.path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(&lines[..2], &["# HUSBB test", "time;elapsed_s;Frequency CH1 [Hz];Peak peak CH1 [V]"]);
        assert!(lines[2].ends_with(";1,000500e3;"), "{}", lines[2]);
        // a log opens as columns: the time of day is left out, elapsed seconds come first
        let (names, cols) = crate::chart::read_columns(&text).unwrap();
        assert_eq!(names, ["elapsed_s", "Frequency CH1 [Hz]", "Peak peak CH1 [V]"]);
        assert_eq!(cols[1], vec![1000.5, 999.25]);
        assert!(cols[2][0].is_nan() && cols[2][1] == 2.5);
        let timed = MeasureLog::start(&dir, "U", &["RMS CH1 [V]".to_string()], fmt, &[], Some(Duration::ZERO)).unwrap();
        assert!(timed.done());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
