//! Session files (`.husbb`): the records of the history with everything needed to analyse them
//! again later, on any PC and without the scope.
//!
//! A file is the line `HUSBB-SESSION` and a newline, then one zlib stream holding
//!
//! * the length of the index, as a little-endian `u32`,
//! * the index: RON text with the version, the analysis settings and, for every record, its
//!   waveform header, its scope settings and the time it arrived,
//! * the samples: for every record in index order, each listed channel's points as the scope sent
//!   them (signed 8-bit screen counts, 25 per division).

use std::path::Path;
use std::sync::Arc;

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::protocol::{Acquisition, Header, Trace};
use crate::scope::{Settings, Slope, Sweep};

pub const EXTENSION: &str = "husbb";
const MAGIC: &[u8] = b"HUSBB-SESSION\n";
const FORMAT: u32 = 1;
/// Refuses to unpack more than this: a damaged or hostile file cannot fill the memory.
const MAX_UNPACKED: usize = 1 << 30;

#[derive(Debug, Error)]
pub enum SessionError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("not a HUSBB session file")]
    NotASession,
    #[error("the session file is damaged ({0})")]
    Damaged(String),
    #[error("the session was saved by a newer HUSBB (format {0}); update HUSBB to open it")]
    TooNew(u32),
    #[error("there are no records to save")]
    Empty,
}

/// One record: an acquisition with the settings it was taken with and when it arrived.
#[derive(Debug, Clone)]
pub struct Record {
    pub acq: Arc<Acquisition>,
    pub settings: Settings,
    pub at: DateTime<Local>,
}

#[derive(Debug, Clone, Default)]
pub struct Session {
    /// The program and version that wrote the file.
    pub written_by: String,
    /// The application's analysis settings as it saved them (opaque here).
    pub setup: Option<String>,
    pub records: Vec<Record>,
}

impl Session {
    /// Seconds from the first record to the last.
    pub fn span_s(&self) -> f64 {
        match (self.records.first(), self.records.last()) {
            (Some(a), Some(b)) => seconds_between(a.at, b.at),
            _ => 0.0,
        }
    }
}

pub fn seconds_between(a: DateTime<Local>, b: DateTime<Local>) -> f64 {
    (b - a).num_microseconds().map_or(0.0, |us| us as f64 * 1e-6)
}

#[derive(Debug, Serialize, Deserialize)]
struct Index {
    format: u32,
    written_by: String,
    setup: Option<String>,
    records: Vec<Meta>,
}

/// What a record holds besides its samples, decoupled from the in-memory types so that they can
/// change without breaking old files.
#[derive(Debug, Serialize, Deserialize)]
struct Meta {
    /// RFC 3339, with the UTC offset of the PC that saved it.
    at: String,
    running: bool,
    triggered: bool,
    total: usize,
    offsets: [i32; 4],
    volts_per_div: [f64; 4],
    enabled: [bool; 4],
    sample_rate: f64,
    timebase: f64,
    x_increment: f64,
    x_origin: f64,
    trigger_source: usize,
    trigger_level: f64,
    trigger_slope: Slope,
    trigger_sweep: Sweep,
    probe: [f64; 2],
    coupling: [String; 2],
    /// Channel and number of points of each trace, in the order of their samples.
    traces: Vec<(usize, usize)>,
}

impl Meta {
    fn of(r: &Record) -> Self {
        let (h, s) = (&r.acq.header, &r.settings);
        Self {
            at: r.at.to_rfc3339(),
            running: h.running,
            triggered: h.triggered,
            total: h.total,
            offsets: h.offsets,
            volts_per_div: h.volts_per_div,
            enabled: h.enabled,
            sample_rate: h.sample_rate,
            timebase: s.timebase,
            x_increment: s.x_increment,
            x_origin: s.x_origin,
            trigger_source: s.trigger_source,
            trigger_level: s.trigger_level,
            trigger_slope: s.trigger_slope,
            trigger_sweep: s.trigger_sweep,
            probe: s.probe,
            coupling: s.coupling.clone(),
            traces: r.acq.traces.iter().map(|t| (t.channel, t.samples.len())).collect(),
        }
    }

    /// Rebuilds the record, taking its samples from the front of `samples`.
    fn into_record(self, samples: &mut &[u8]) -> Result<Record, SessionError> {
        let at = DateTime::parse_from_rfc3339(&self.at).map_err(|e| SessionError::Damaged(format!("time {:?}: {e}", self.at)))?.with_timezone(&Local);
        if self.traces.iter().any(|(c, _)| !(1..=4).contains(c)) {
            return Err(SessionError::Damaged(format!("traces {:?}", self.traces)));
        }
        let mut traces = Vec::with_capacity(self.traces.len());
        for &(channel, points) in &self.traces {
            let Some((head, rest)) = samples.split_at_checked(points) else {
                return Err(SessionError::Damaged("the samples end early".into()));
            };
            *samples = rest;
            traces.push(Trace { channel, samples: head.iter().map(|&b| b as i8).collect() });
        }
        let header = Header {
            running: self.running,
            triggered: self.triggered,
            total: self.total,
            offsets: self.offsets,
            volts_per_div: self.volts_per_div,
            enabled: self.enabled,
            sample_rate: self.sample_rate,
        };
        let settings = Settings {
            timebase: self.timebase,
            x_increment: self.x_increment,
            x_origin: self.x_origin,
            trigger_source: self.trigger_source,
            trigger_level: self.trigger_level,
            trigger_slope: self.trigger_slope,
            trigger_sweep: self.trigger_sweep,
            probe: self.probe,
            coupling: self.coupling,
        };
        Ok(Record { acq: Arc::new(Acquisition { header, traces }), settings, at })
    }
}

/// The whole file in memory.
pub fn to_bytes(session: &Session) -> Result<Vec<u8>, SessionError> {
    if session.records.is_empty() {
        return Err(SessionError::Empty);
    }
    Ok([MAGIC, &pack(session, 6)?].concat())
}

/// The records with their index in one compressed stream; also a block of a recording.
pub(crate) fn pack(session: &Session, level: u8) -> Result<Vec<u8>, SessionError> {
    let index = Index { format: FORMAT, written_by: session.written_by.clone(), setup: session.setup.clone(), records: session.records.iter().map(Meta::of).collect() };
    let text = ron::to_string(&index).map_err(|e| std::io::Error::other(e.to_string()))?;
    let samples: usize = session.records.iter().flat_map(|r| &r.acq.traces).map(|t| t.samples.len()).sum();
    let mut payload = Vec::with_capacity(4 + text.len() + samples);
    payload.extend_from_slice(&(text.len() as u32).to_le_bytes());
    payload.extend_from_slice(text.as_bytes());
    for t in session.records.iter().flat_map(|r| &r.acq.traces) {
        payload.extend(t.samples.iter().map(|&s| s as u8));
    }
    Ok(miniz_oxide::deflate::compress_to_vec_zlib(&payload, level))
}

pub fn from_bytes(bytes: &[u8]) -> Result<Session, SessionError> {
    unpack(bytes.strip_prefix(MAGIC).ok_or(SessionError::NotASession)?)
}

pub(crate) fn unpack(packed: &[u8]) -> Result<Session, SessionError> {
    let payload = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(packed, MAX_UNPACKED).map_err(|e| SessionError::Damaged(format!("{:?}", e.status)))?;
    let (len, rest) = payload.split_first_chunk::<4>().ok_or_else(|| SessionError::Damaged("no index".into()))?;
    let len = u32::from_le_bytes(*len) as usize;
    let (text, mut samples) = rest.split_at_checked(len).ok_or_else(|| SessionError::Damaged("the index ends early".into()))?;
    let text = std::str::from_utf8(text).map_err(|e| SessionError::Damaged(e.to_string()))?;
    // the version first, so that a newer file gets a clear message instead of a parse error
    #[derive(Deserialize)]
    struct Version {
        format: u32,
    }
    let version: Version = ron::from_str(text).map_err(|_| SessionError::Damaged("no format version".into()))?;
    if version.format > FORMAT {
        return Err(SessionError::TooNew(version.format));
    }
    let index: Index = ron::from_str(text).map_err(|e| SessionError::Damaged(e.to_string()))?;
    let mut records = Vec::with_capacity(index.records.len());
    for m in index.records {
        records.push(m.into_record(&mut samples)?);
    }
    if !samples.is_empty() {
        return Err(SessionError::Damaged(format!("{} bytes left over", samples.len())));
    }
    Ok(Session { written_by: index.written_by, setup: index.setup, records })
}

/// Writes a file whole or not at all: a crash or a full disk while writing must not destroy an
/// older file of the same name.
pub fn write_whole(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    let tmp = path.with_file_name(name);
    std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

pub fn write(path: &Path, session: &Session) -> Result<(), SessionError> {
    Ok(write_whole(path, to_bytes(session)?)?)
}

pub fn read(path: &Path) -> Result<Session, SessionError> {
    from_bytes(&std::fs::read(path)?)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn record(i: usize, channels: &[usize]) -> Record {
        let traces = channels.iter().map(|&channel| Trace { channel, samples: (0..3850).map(|k| ((k * 7 + i * 13 + channel) % 256) as u8 as i8).collect() }).collect();
        let header = Header {
            running: i.is_multiple_of(2),
            triggered: true,
            total: 99 + 3850 * channels.len(),
            offsets: [12, -30, 0, 0],
            volts_per_div: [0.5, 2.0, 1.0, 1.0],
            enabled: [channels.contains(&1), channels.contains(&2), false, false],
            sample_rate: 250e6 / (i + 1) as f64,
        };
        let settings = Settings {
            timebase: 1e-3 * (i + 1) as f64,
            x_increment: 4e-9,
            x_origin: -7.7e-6,
            trigger_source: 2,
            trigger_level: 0.125,
            trigger_slope: Slope::Falling,
            trigger_sweep: Sweep::Normal,
            probe: [10.0, 1.0],
            coupling: ["DC".into(), "AC".into()],
        };
        let at = DateTime::parse_from_rfc3339("2026-12-10T14:03:07.125+03:00").unwrap().with_timezone(&Local) + chrono::TimeDelta::milliseconds(40 * i as i64);
        Record { acq: Arc::new(Acquisition { header, traces }), settings, at }
    }

    #[test]
    fn round_trip() {
        let session = Session {
            written_by: "HUSBB test".into(),
            setup: Some("(view: Time)".into()),
            records: vec![record(0, &[1, 2]), record(1, &[1]), record(2, &[2]), record(3, &[1, 2])],
        };
        let bytes = to_bytes(&session).unwrap();
        assert!(bytes.starts_with(MAGIC));
        let back = from_bytes(&bytes).unwrap();
        assert_eq!(back.written_by, session.written_by);
        assert_eq!(back.setup, session.setup);
        assert_eq!(back.records.len(), 4);
        for (a, b) in session.records.iter().zip(&back.records) {
            assert_eq!(a.acq, b.acq);
            assert_eq!(a.settings, b.settings);
            assert_eq!(a.at, b.at);
        }
        assert!((back.span_s() - 0.12).abs() < 1e-9);
    }

    #[test]
    fn file_round_trip_and_errors() {
        let dir = std::env::temp_dir().join(format!("husbb_session_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.husbb");
        let session = Session { written_by: "t".into(), setup: None, records: vec![record(5, &[1, 2])] };
        write(&path, &session).unwrap();
        assert!(!path.with_extension("husbb.part").exists());
        assert_eq!(read(&path).unwrap().records[0].acq, session.records[0].acq);

        assert!(matches!(to_bytes(&Session::default()), Err(SessionError::Empty)));
        assert!(matches!(from_bytes(b"PK\x03\x04 not a session"), Err(SessionError::NotASession)));
        // cut short: the zlib stream does not end
        let bytes = to_bytes(&session).unwrap();
        assert!(matches!(from_bytes(&bytes[..bytes.len() / 2]), Err(SessionError::Damaged(_))));
        // a newer format is named as such
        let text = ron::to_string(&Index { format: 9, written_by: String::new(), setup: None, records: Vec::new() }).unwrap();
        let mut payload = (text.len() as u32).to_le_bytes().to_vec();
        payload.extend_from_slice(text.as_bytes());
        let mut newer = MAGIC.to_vec();
        newer.extend_from_slice(&miniz_oxide::deflate::compress_to_vec_zlib(&payload, 1));
        assert!(matches!(from_bytes(&newer), Err(SessionError::TooNew(9))));
        // samples missing
        let text = ron::to_string(&Index { format: 1, written_by: String::new(), setup: None, records: vec![Meta::of(&session.records[0])] }).unwrap();
        let mut payload = (text.len() as u32).to_le_bytes().to_vec();
        payload.extend_from_slice(text.as_bytes());
        payload.extend_from_slice(&[0; 100]);
        let mut short = MAGIC.to_vec();
        short.extend_from_slice(&miniz_oxide::deflate::compress_to_vec_zlib(&payload, 1));
        assert!(matches!(from_bytes(&short), Err(SessionError::Damaged(_))));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
