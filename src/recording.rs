//! Long recordings: every record the scope sends, as it comes, in one file.
//!
//! A `.husbb` file of a second kind beside the saved session: after the magic line come blocks,
//! each a few records packed like a small session, with their number and times in front. Blocks are
//! written every couple of seconds, so a crash or a cut cable costs no more than that, and a file
//! of any length opens at once: the blocks are listed without unpacking them, and any part of the
//! recording is read on its own.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, TimeZone as _};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};

use crate::card::crc32;
use crate::session::{self, Record, Session, SessionError};

pub const MAGIC: &[u8] = b"HUSBB-RECORDING\n";

/// In front of each block: the length and checksum of what follows, then of the records in it
/// their number, their samples in bytes, and the times of the first and the last (µs since 1970).
const HEAD: usize = 4 + 4 + 4 + 4 + 8 + 8;

/// A block is written after this many records or samples, or this long, whichever comes first.
const BLOCK_RECORDS: usize = 64;
const BLOCK_BYTES: usize = 8 << 20;
const BLOCK_TIME: Duration = Duration::from_secs(2);

/// Compression of the blocks: quick, and nearly as small as the best.
const LEVEL: u8 = 4;

fn sample_bytes(r: &Record) -> usize {
    r.acq.traces.iter().map(|t| t.samples.len()).sum()
}

/// A block of the file as it is written.
fn block(records: Vec<Record>, written_by: &str, setup: Option<String>) -> Result<Vec<u8>, SessionError> {
    let micros = |r: Option<&Record>| r.map_or(0, |r| r.at.timestamp_micros());
    let (count, raw) = (records.len() as u32, records.iter().map(sample_bytes).sum::<usize>() as u32);
    let (t0, t1) = (micros(records.first()), micros(records.last()));
    let packed = session::pack(&Session { written_by: written_by.into(), setup, records }, LEVEL)?;
    let mut out = Vec::with_capacity(HEAD + packed.len());
    out.extend((packed.len() as u32).to_le_bytes());
    out.extend(crc32(&packed).to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(raw.to_le_bytes());
    out.extend(t0.to_le_bytes());
    out.extend(t1.to_le_bytes());
    out.extend(packed);
    Ok(out)
}

// --- writing -----------------------------------------------------------------------------------

/// What a recording is sent: a record, or nothing when it is to end.
pub type Tapped = Option<Record>;

#[derive(Default)]
struct Progress {
    records: AtomicU64,
    bytes: AtomicU64,
    /// It ended by itself: its time is over, or it could not be written.
    done: AtomicBool,
    error: Mutex<Option<String>>,
}

/// A recording under way. Records sent to [`Recorder::sender`] are written by a thread of its own.
pub struct Recorder {
    pub path: PathBuf,
    pub started: Instant,
    pub limit: Option<Duration>,
    tx: Sender<Tapped>,
    progress: Arc<Progress>,
    handle: Option<JoinHandle<()>>,
}

impl Recorder {
    /// Starts a new file `<prefix>_rec_<date>_<time>.husbb` in `dir`; an existing one is never
    /// written over. `setup` are the application's settings, opaque here.
    pub fn start(dir: &Path, prefix: &str, written_by: String, setup: Option<String>, limit: Option<Duration>) -> io::Result<Recorder> {
        let base = format!("{prefix}_rec_{}", crate::record::stamp());
        let mut n = 1;
        let (path, mut file) = loop {
            let name = if n == 1 { format!("{base}.{}", session::EXTENSION) } else { format!("{base}_{n}.{}", session::EXTENSION) };
            let path = dir.join(name);
            match File::create_new(&path) {
                Ok(f) => break (path, f),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 100 => n += 1,
                Err(e) => return Err(e),
            }
        };
        file.write_all(MAGIC)?;
        // the settings in a block without records
        let head = block(Vec::new(), &written_by, setup).map_err(io::Error::other)?;
        file.write_all(&head)?;
        let progress = Arc::new(Progress { bytes: AtomicU64::new((MAGIC.len() + head.len()) as u64), ..Progress::default() });
        let (tx, rx) = crossbeam_channel::unbounded();
        let (told, started) = (progress.clone(), Instant::now());
        let until = limit.map(|l| started + l);
        let handle = std::thread::Builder::new().name("recording".into()).spawn(move || {
            if let Err(e) = write_blocks(&mut file, &rx, until, &written_by, &told) {
                *told.error.lock().expect("recording state") = Some(e.to_string());
            }
            told.done.store(true, Ordering::Release);
        })?;
        Ok(Recorder { path, started, limit, tx, progress, handle: Some(handle) })
    }

    /// Where the records go.
    pub fn sender(&self) -> Sender<Tapped> {
        self.tx.clone()
    }

    pub fn records(&self) -> u64 {
        self.progress.records.load(Ordering::Relaxed)
    }

    /// The size of the file so far.
    pub fn bytes(&self) -> u64 {
        self.progress.bytes.load(Ordering::Relaxed)
    }

    /// It ended by itself.
    pub fn done(&self) -> bool {
        self.progress.done.load(Ordering::Acquire)
    }

    /// Writes what is still to be written and closes the file. The number of records in it, or what went wrong.
    pub fn finish(mut self) -> (PathBuf, u64, Option<String>) {
        self.close();
        let error = self.progress.error.lock().expect("recording state").take();
        (self.path.clone(), self.records(), error)
    }

    fn close(&mut self) {
        let _ = self.tx.send(None);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.close();
    }
}

fn write_blocks(file: &mut File, rx: &Receiver<Tapped>, until: Option<Instant>, written_by: &str, told: &Progress) -> Result<(), SessionError> {
    let mut waiting: Vec<Record> = Vec::new();
    let mut bytes = 0;
    let mut since = Instant::now();
    loop {
        let end = until.is_some_and(|t| Instant::now() >= t);
        let mut wait = BLOCK_TIME.saturating_sub(since.elapsed());
        if let Some(t) = until {
            wait = wait.min(t.saturating_duration_since(Instant::now()));
        }
        let gone = match rx.recv_timeout(wait) {
            Ok(Some(r)) if !end => {
                if waiting.is_empty() {
                    since = Instant::now();
                }
                bytes += sample_bytes(&r);
                waiting.push(r);
                told.records.fetch_add(1, Ordering::Relaxed);
                false
            }
            Ok(Some(_)) | Err(RecvTimeoutError::Timeout) => false,
            Ok(None) | Err(RecvTimeoutError::Disconnected) => true,
        };
        if waiting.is_empty() {
            since = Instant::now();
        } else if gone || end || waiting.len() >= BLOCK_RECORDS || bytes >= BLOCK_BYTES || since.elapsed() >= BLOCK_TIME {
            let out = block(std::mem::take(&mut waiting), written_by, None)?;
            file.write_all(&out)?;
            told.bytes.fetch_add(out.len() as u64, Ordering::Relaxed);
            bytes = 0;
        }
        if gone || end {
            file.sync_all()?;
            return Ok(());
        }
    }
}

// --- reading -----------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct Block {
    /// Where its packed records start in the file.
    at: u64,
    len: u32,
    crc: u32,
    /// The number of its first record, and how many it has.
    first: u64,
    count: u32,
    raw: u32,
    t0: i64,
    t1: i64,
}

/// A recording on the disk, its parts read as they are asked for.
#[derive(Debug, Clone)]
pub struct Recording {
    pub path: PathBuf,
    pub written_by: String,
    pub setup: Option<String>,
    blocks: Vec<Block>,
    /// The file ends in the middle of a block: the recording was cut off there.
    pub cut: bool,
}

/// The file is one of these.
pub fn is_recording(path: &Path) -> bool {
    let mut start = [0; MAGIC.len()];
    File::open(path).and_then(|mut f| f.read_exact(&mut start)).is_ok() && start == *MAGIC
}

fn unpack(file: &mut File, b: &Block) -> Result<Session, SessionError> {
    file.seek(SeekFrom::Start(b.at))?;
    let mut packed = vec![0; b.len as usize];
    file.read_exact(&mut packed)?;
    if crc32(&packed) != b.crc {
        return Err(SessionError::Damaged(format!("the records from {} on", b.first + 1)));
    }
    session::unpack(&packed)
}

impl Recording {
    /// Lists what is in the file.
    pub fn open(path: &Path) -> Result<Recording, SessionError> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        let mut start = [0; MAGIC.len()];
        if file.read_exact(&mut start).is_err() || start != *MAGIC {
            return Err(SessionError::NotASession);
        }
        let mut blocks: Vec<Block> = Vec::new();
        let (mut at, mut first, mut cut) = (MAGIC.len() as u64, 0u64, false);
        while at < size {
            let mut head = [0; HEAD];
            file.seek(SeekFrom::Start(at))?;
            if at + HEAD as u64 > size {
                cut = true;
                break;
            }
            file.read_exact(&mut head)?;
            let word = |i: usize| u32::from_le_bytes(head[i..i + 4].try_into().expect("four bytes"));
            let long = |i: usize| i64::from_le_bytes(head[i..i + 8].try_into().expect("eight bytes"));
            let b = Block { at: at + HEAD as u64, len: word(0), crc: word(4), first, count: word(8), raw: word(12), t0: long(16), t1: long(24) };
            at = b.at + u64::from(b.len);
            // (an empty block: room on the disk that was never written, after a power cut)
            if at > size || b.len == 0 {
                cut = true;
                break;
            }
            first += u64::from(b.count);
            blocks.push(b);
        }
        let Some(head) = blocks.first().copied() else { return Err(SessionError::Damaged("nothing was recorded".into())) };
        let head = unpack(&mut file, &head)?;
        blocks.retain(|b| b.count > 0);
        if blocks.is_empty() {
            return Err(SessionError::Empty);
        }
        Ok(Recording { path: path.to_path_buf(), written_by: head.written_by, setup: head.setup, blocks, cut })
    }

    pub fn records(&self) -> u64 {
        self.blocks.last().map_or(0, |b| b.first + u64::from(b.count))
    }

    /// Seconds from the first record to the last.
    pub fn span_s(&self) -> f64 {
        match (self.blocks.first(), self.blocks.last()) {
            (Some(a), Some(b)) => (b.t1 - a.t0) as f64 * 1e-6,
            _ => 0.0,
        }
    }

    /// About when record `n` was taken.
    pub fn time_of(&self, n: u64) -> Option<DateTime<Local>> {
        let b = self.blocks.get(self.blocks.partition_point(|b| b.first + u64::from(b.count) <= n)).or(self.blocks.last())?;
        let k = (n.saturating_sub(b.first)) as f64 / (f64::from(b.count) - 1.0).max(1.0);
        Local.timestamp_micros(b.t0 + ((b.t1 - b.t0) as f64 * k.min(1.0)) as i64).single()
    }

    /// Up to `most` records from number `first` (counted from 0) on, no more than `bytes` of
    /// samples but for the first few.
    pub fn read(&self, first: u64, most: usize, bytes: usize) -> Result<Vec<Record>, SessionError> {
        let mut file = File::open(&self.path)?;
        let mut out = Vec::new();
        let mut have = 0;
        let from = self.blocks.partition_point(|b| b.first + u64::from(b.count) <= first);
        for b in &self.blocks[from..] {
            if out.len() >= most || !out.is_empty() && have + b.raw as usize > bytes {
                break;
            }
            have += b.raw as usize;
            let skip = first.saturating_sub(b.first) as usize;
            out.extend(unpack(&mut file, b)?.records.into_iter().skip(skip).take(most - out.len()));
        }
        Ok(out)
    }

    /// Goes through all records from the first to the last, a block at a time: `take` has the number
    /// of the first of them, and says whether to go on. Damaged blocks are left out.
    pub fn scan(&self, mut take: impl FnMut(u64, &[Record]) -> bool) -> Result<(), SessionError> {
        let mut file = File::open(&self.path)?;
        for b in &self.blocks {
            match unpack(&mut file, b) {
                Ok(s) if !take(b.first, &s.records) => return Ok(()),
                Ok(_) | Err(SessionError::Damaged(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("husbb_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_recording_reads_back_in_parts() {
        let d = dir("recording");
        let rec = Recorder::start(&d, "t", "HUSBB test".into(), Some("(a: 1)".into()), None).unwrap();
        let tx = rec.sender();
        let all: Vec<Record> = (0..300).map(|i| session::tests::record(i, &[1, 2])).collect();
        for r in &all {
            tx.send(Some(r.clone())).unwrap();
        }
        // (another sender still there does not keep it from ending)
        let (path, n, error) = rec.finish();
        assert_eq!((n, error), (300, None));
        assert!(is_recording(&path));
        let r = Recording::open(&path).unwrap();
        assert_eq!((r.records(), r.setup.as_deref(), r.written_by.as_str(), r.cut), (300, Some("(a: 1)"), "HUSBB test", false));
        assert!((r.span_s() - 299.0 * 0.04).abs() < 1e-6);
        let same = |got: &[Record], want: &[Record]| {
            assert_eq!(got.len(), want.len());
            for (a, b) in got.iter().zip(want) {
                assert!(a.acq == b.acq && a.settings == b.settings && a.at == b.at);
            }
        };
        same(&r.read(0, 1000, usize::MAX).unwrap(), &all);
        same(&r.read(100, 50, usize::MAX).unwrap(), &all[100..150]);
        same(&r.read(290, 50, usize::MAX).unwrap(), &all[290..]);
        // no more than a block when there is little room
        assert_eq!(r.read(0, 1000, 1).unwrap().len(), BLOCK_RECORDS);
        assert_eq!(r.time_of(299).unwrap(), all[299].at);
        // the same data as one session is not much smaller
        let whole = session::to_bytes(&Session { records: all, ..Session::default() }).unwrap().len();
        assert!(std::fs::metadata(&path).unwrap().len() < whole as u64 * 2);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_cut_or_damaged_one_keeps_what_was_written() {
        let d = dir("recording_cut");
        let rec = Recorder::start(&d, "t", String::new(), None, None).unwrap();
        let tx = rec.sender();
        (0..130).for_each(|i| tx.send(Some(session::tests::record(i, &[1]))).unwrap());
        let (path, ..) = rec.finish();
        let mut bytes = std::fs::read(&path).unwrap();
        // the power went off in the last block
        std::fs::write(&path, &bytes[..bytes.len() - 20]).unwrap();
        let r = Recording::open(&path).unwrap();
        assert!(r.cut && r.records() == 128);
        assert_eq!(r.read(0, 1000, usize::MAX).unwrap().len(), 128);
        // a flipped byte in the second block: the first still reads
        let at = r.blocks[1].at as usize + 10;
        bytes[at] ^= 0x55;
        std::fs::write(&path, &bytes).unwrap();
        let r = Recording::open(&path).unwrap();
        assert_eq!(r.read(0, 64, usize::MAX).unwrap().len(), 64);
        assert!(matches!(r.read(64, 64, usize::MAX), Err(SessionError::Damaged(_))));
        // going through all of it leaves the damaged block out
        let mut seen = Vec::new();
        r.scan(|first, records| {
            seen.push((first, records.len()));
            true
        })
        .unwrap();
        assert_eq!(seen, [(0, 64), (128, 2)]);
        // not one at all, and one stopped before its first record
        std::fs::write(&path, b"something").unwrap();
        assert!(!is_recording(&path) && matches!(Recording::open(&path), Err(SessionError::NotASession)));
        let (path, n, _) = Recorder::start(&d, "e", String::new(), None, None).unwrap().finish();
        assert!(n == 0 && matches!(Recording::open(&path), Err(SessionError::Empty)));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn it_ends_when_its_time_is_over() {
        let d = dir("recording_limit");
        let rec = Recorder::start(&d, "t", String::new(), None, Some(Duration::from_millis(150))).unwrap();
        let tx = rec.sender();
        tx.send(Some(session::tests::record(0, &[1]))).unwrap();
        let t = Instant::now();
        while !rec.done() && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(rec.done());
        // records that still come are dropped, and nothing waits for them
        let _ = tx.send(Some(session::tests::record(1, &[1])));
        let (path, n, error) = rec.finish();
        assert_eq!((n, error), (1, None));
        assert_eq!(Recording::open(&path).unwrap().records(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
