//! One running copy of the program per user: a second start hands its files to the copy that is
//! running, which comes to the front, and ends.
//!
//! The running copy holds a lock on `<name>.lock` in the data folder; the system releases it
//! whatever way the program ends, so a crash leaves nothing to clean up. It listens on a port of
//! 127.0.0.1 that `<name>.instance` names, together with a token only this user's programs can
//! read. A second start sends the token and its files there and waits for the answer.

use std::fs::{File, OpenOptions, TryLockError};
use std::hash::{BuildHasher, RandomState};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Longest request read.
const MAX_REQUEST: u64 = 256 * 1024;
/// How long a copy may take to answer before a second start looks at the lock again.
const ANSWER: Duration = Duration::from_secs(3);

/// What a second start found.
pub enum Start {
    /// This is the only copy; keep the [`Instance`] until the program ends.
    First(Instance),
    /// The copy that was running took the request: this one can end.
    HandedOver,
    /// Another copy holds the lock but did not answer in time.
    NoAnswer,
}

/// A second start of the program, as the running copy sees it.
pub struct Request {
    /// The files it was started with.
    pub files: Vec<PathBuf>,
    answer: Sender<()>,
}

impl Request {
    /// Tells the second start that the request is dealt with, so that it can end. A request that
    /// is dropped without this lets it look again whether this copy still runs.
    pub fn done(self) {
        let _ = self.answer.send(());
    }
}

type Wake = Box<dyn Fn() + Send>;

/// The one running copy. Dropping it lets the next start be the first.
pub struct Instance {
    requests: Mutex<Receiver<Request>>,
    wake: Arc<Mutex<Option<Wake>>>,
    _lock: File,
}

impl Instance {
    /// `wake` is called, from another thread, when there is a request to take.
    pub fn on_request(&self, wake: impl Fn() + Send + 'static) {
        *self.wake.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(wake));
    }

    /// The next request, if there is one.
    pub fn take(&self) -> Option<Request> {
        self.requests.lock().unwrap_or_else(PoisonError::into_inner).try_recv().ok()
    }
}

/// Finds out whether a copy of `name` with this data folder runs already, and if so hands it
/// `files`; gives up after `patience`. An error means that the folder cannot be used for this (no
/// locks on that disk, for example).
pub fn start(dir: &Path, name: &str, files: &[PathBuf], patience: Duration) -> std::io::Result<Start> {
    let until = Instant::now() + patience;
    let lock = OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(format!("{name}.lock")))?;
    let info = dir.join(format!("{name}.instance"));
    loop {
        match lock.try_lock() {
            Ok(()) => return listen(lock, &info).map(Start::First),
            Err(TryLockError::Error(e)) => return Err(e),
            Err(TryLockError::WouldBlock) => {}
        }
        // (the other copy may be starting or ending: then the next look tells)
        if hand_over(&info, files).is_some() {
            return Ok(Start::HandedOver);
        }
        if Instant::now() >= until {
            return Ok(Start::NoAnswer);
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Waits until no copy runs, or `patience` is over; whether none does.
pub fn wait_until_none(dir: &Path, name: &str, patience: Duration) -> bool {
    let until = Instant::now() + patience;
    let Ok(lock) = OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(format!("{name}.lock"))) else {
        return true;
    };
    loop {
        // (free again as the file is closed)
        if !matches!(lock.try_lock(), Err(TryLockError::WouldBlock)) {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Listens for second starts and writes where to `info`.
fn listen(lock: File, info: &Path) -> std::io::Result<Instance> {
    let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    // keys of the standard library's hash maps: random for each process
    let token = format!("{:016x}{:016x}", RandomState::new().hash_one(port), RandomState::new().hash_one(std::process::id()));
    std::fs::write(info, format!("{port}\n{}\n{token}\n", std::process::id()))?;
    let (tx, requests) = mpsc::channel();
    let wake: Arc<Mutex<Option<Wake>>> = Arc::default();
    let waker = wake.clone();
    thread::Builder::new().name("single".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let (tx, token, waker) = (tx.clone(), token.clone(), waker.clone());
            let _ = thread::Builder::new().name("single-start".into()).spawn(move || answer(stream, &token, &tx, &waker));
        }
    })?;
    Ok(Instance { requests: Mutex::new(requests), wake, _lock: lock })
}

/// One second start: its token, its files, an empty line; answered with `ok` once the program has
/// dealt with it.
fn answer(mut stream: TcpStream, token: &str, tx: &Sender<Request>, wake: &Mutex<Option<Wake>>) -> Option<()> {
    stream.set_read_timeout(Some(ANSWER)).ok()?;
    let mut lines = BufReader::new(stream.try_clone().ok()?.take(MAX_REQUEST)).lines();
    if lines.next()?.ok()? != token {
        return None;
    }
    let mut files = Vec::new();
    loop {
        let line = lines.next()?.ok()?;
        if line.is_empty() {
            break;
        }
        files.push(PathBuf::from(line));
    }
    let (done, wait) = mpsc::channel();
    tx.send(Request { files, answer: done }).ok()?;
    if let Some(wake) = &*wake.lock().unwrap_or_else(PoisonError::into_inner) {
        wake();
    }
    // (an error: the program ended before it got to the request)
    wait.recv().ok()?;
    stream.write_all(b"ok\n").ok()
}

/// Hands `files` to the copy that `info` tells of.
fn hand_over(info: &Path, files: &[PathBuf]) -> Option<()> {
    let text = std::fs::read_to_string(info).ok()?;
    let mut lines = text.lines();
    let port: u16 = lines.next()?.parse().ok()?;
    let pid: u32 = lines.next()?.parse().ok()?;
    let token = lines.next()?;
    let mut stream = TcpStream::connect_timeout(&SocketAddrV4::new(Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(1)).ok()?;
    allow_foreground(pid);
    let mut request = format!("{token}\n");
    for f in files {
        // the other copy was started in another folder
        let path = std::path::absolute(f).unwrap_or_else(|_| f.clone());
        request += &format!("{}\n", path.display());
    }
    request.push('\n');
    stream.write_all(request.as_bytes()).ok()?;
    stream.set_read_timeout(Some(ANSWER)).ok()?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).ok()?;
    (reply.trim() == "ok").then_some(())
}

/// Windows lets only the program the user is working with bring a window to the front. That is
/// this one, just started; it passes the right on.
#[cfg(windows)]
fn allow_foreground(pid: u32) {
    // SAFETY: a plain Win32 call without pointers
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(pid) };
}

#[cfg(not(windows))]
fn allow_foreground(_pid: u32) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("husbb_single_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn first(dir: &Path) -> Instance {
        match start(dir, "test", &[], Duration::from_secs(5)).unwrap() {
            Start::First(i) => i,
            _ => panic!("another copy runs"),
        }
    }

    #[test]
    fn a_second_start_hands_its_files_over() {
        let dir = folder("files");
        let one = first(&dir);
        let (woken, wait) = mpsc::channel();
        one.on_request(move || woken.send(()).unwrap());
        let second = {
            let dir = dir.clone();
            thread::spawn(move || start(&dir, "test", &[PathBuf::from("a b.husbb"), PathBuf::from("ölçüm.csv")], Duration::from_secs(10)).unwrap())
        };
        wait.recv_timeout(Duration::from_secs(10)).unwrap();
        let r = one.take().unwrap();
        let here = std::env::current_dir().unwrap();
        assert_eq!(r.files, [here.join("a b.husbb"), here.join("ölçüm.csv")]);
        r.done();
        assert!(matches!(second.join().unwrap(), Start::HandedOver));
        assert!(one.take().is_none());
        // the next start after the end is the first again
        drop(one);
        drop(first(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_start_while_the_other_copy_ends_becomes_the_first() {
        let dir = folder("ending");
        let one = first(&dir);
        let (woken, wait) = mpsc::channel();
        one.on_request(move || {
            let _ = woken.send(());
        });
        let second = {
            let dir = dir.clone();
            thread::spawn(move || start(&dir, "test", &[], Duration::from_secs(20)).unwrap())
        };
        // the request is there, but the window is gone and nobody takes it
        wait.recv_timeout(Duration::from_secs(10)).unwrap();
        drop(one);
        assert!(matches!(second.join().unwrap(), Start::First(_)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_copy_that_does_not_answer_is_told_of() {
        let dir = folder("stuck");
        let _one = first(&dir);
        assert!(matches!(start(&dir, "test", &[], Duration::from_millis(50)).unwrap(), Start::NoAnswer));
    }

    #[test]
    fn only_the_token_opens_the_door() {
        let dir = folder("token");
        let one = first(&dir);
        let port: u16 = std::fs::read_to_string(dir.join("test.instance")).unwrap().lines().next().unwrap().parse().unwrap();
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(b"GET / HTTP/1.1\nfile.husbb\n\n").unwrap();
        let mut reply = String::new();
        let _ = s.read_to_string(&mut reply);
        assert!(reply.is_empty() && one.take().is_none());
    }
}
