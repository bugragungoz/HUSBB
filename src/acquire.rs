//! Acquisition thread: owns the scope connection, applies commands between records, keeps the
//! settings fresh, and publishes the latest record. The UI never blocks on USB.
//!
//! The link can be switched off: the session is closed and nothing is sent to the scope. The
//! DSO2D15 locks its front panel on every USB command and unlocks it by itself once no command
//! has arrived for about 5 s (firmware `phoenix`, check at 0x9428c: 4999 ms), so switching the
//! link off hands the scope back to its own keys.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};

use crate::demo::{DemoEvent, DemoScope};
use crate::props::{Prop, Value};
use crate::protocol::Acquisition;
use crate::recording::Tapped;
use crate::scope::{self, Scope, ScopeError, Setting, Settings, Slope, Sweep};
use crate::session::Record;
use crate::visa::{ResourceManager, VisaError};

/// How long an error stays in the status bar once records arrive again.
const ERROR_STAYS: Duration = Duration::from_secs(10);

/// The number of the last record. One count for the whole program: the numbers go on after the
/// scope was unplugged, so a record in the history is never taken for a newer one.
static LAST_SEQ: AtomicU64 = AtomicU64::new(0);

/// How long after the last USB command the scope unlocks its front panel.
pub const PANEL_UNLOCK_AFTER: Duration = Duration::from_millis(5000);

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Run,
    Stop,
    Single,
    AutoSetup,
    ChannelDisplay(usize, bool),
    ChannelScale(usize, f64),
    ChannelOffset(usize, f64),
    Timebase(f64),
    TriggerSource(usize),
    TriggerLevel(f64),
    TriggerSlope(Slope),
    TriggerSweep(Sweep),
    /// Sets a property (only to a value it accepts) and reads it back.
    Set(Prop, Value),
    /// Reads these properties now.
    Refresh(Vec<Prop>),
    /// Reads all generator settings.
    RefreshGenerator,
    ForceTrigger,
    /// Loads 4096 points (-1..1) into generator slot ARB1..ARB4.
    UploadArb(u8, Vec<f64>),
    /// Fetches the scope's own screen (BMP).
    Screenshot,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Starting,
    /// The VISA library could not be loaded; retried every few seconds.
    NoVisa(String),
    Searching,
    Connecting,
    Connected {
        idn: String,
        resource: String,
    },
    Lost(String),
    /// Link switched off: nothing is sent; `since` is when the last command went out.
    Manual {
        since: Instant,
    },
    /// Simulated scope (demo mode), no hardware involved.
    Demo,
}

impl Status {
    /// Time left until the scope's front panel unlocks, while the link is off.
    pub fn panel_unlock_in(&self) -> Option<Duration> {
        match self {
            Status::Manual { since } => Some(PANEL_UNLOCK_AFTER.saturating_sub(since.elapsed())),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub acq: Arc<Acquisition>,
    pub settings: Settings,
    /// When the record content last changed (the scope hands out each record more than once).
    pub changed_at: Instant,
    pub seq: u64,
}

#[derive(Debug, Clone)]
pub struct Shared {
    pub frame: Option<Frame>,
    pub status: Status,
    pub records_per_s: f64,
    pub last_error: Option<String>,
    /// Latest known value of each property, as the scope printed it.
    pub props: BTreeMap<Prop, String>,
    /// One-off message for the user, numbered so it is shown once.
    pub notice: Option<(u64, String)>,
    /// The scope's own screen (BMP), numbered.
    pub screenshot: Option<(u64, Arc<Vec<u8>>)>,
    /// The VISA library in use, once one was loaded.
    pub visa: Option<String>,
    /// Every USB instrument VISA listed in the last search, the DSO2D15 or not.
    pub seen: Vec<String>,
}

/// The recording that gets every new record, straight from the thread that reads the scope: it
/// misses none while the window is busy or minimised.
type Tap = Arc<Mutex<Option<Sender<Tapped>>>>;

pub struct Acquirer {
    tx: Sender<Command>,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    link: Arc<AtomicBool>,
    /// The background refresh reads one setting every this many records.
    refresh_every: Arc<AtomicU32>,
    /// Where every new record goes besides the window: a recording.
    tap: Tap,
    handle: Option<JoinHandle<()>>,
    demo: bool,
}

impl Acquirer {
    /// Reads the given scope, or the first DSO2D15 found.
    pub fn spawn(resource: Option<String>, notify: impl Fn() + Send + 'static) -> Self {
        Self::start(resource, false, notify)
    }

    /// Simulated scope; nothing is sent over USB.
    pub fn spawn_demo(notify: impl Fn() + Send + 'static) -> Self {
        Self::start(None, true, notify)
    }

    fn start(resource: Option<String>, demo: bool, notify: impl Fn() + Send + 'static) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        let status = if demo { Status::Demo } else { Status::Starting };
        let shared = Arc::new(Mutex::new(Shared {
            frame: None,
            status,
            records_per_s: 0.0,
            last_error: None,
            props: BTreeMap::new(),
            notice: None,
            screenshot: None,
            visa: None,
            seen: Vec::new(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let link = Arc::new(AtomicBool::new(true));
        let refresh_every = Arc::new(AtomicU32::new(1));
        let tap = Tap::default();
        let worker = Worker {
            rx,
            tap: tap.clone(),
            shared: shared.clone(),
            stop: stop.clone(),
            link: link.clone(),
            refresh_every: refresh_every.clone(),
            resource,
            demo,
            notify: Box::new(notify),
        };
        let handle =
            std::thread::Builder::new().name(if demo { "acquisition-demo" } else { "acquisition" }.into()).spawn(move || worker.run()).expect("spawn acquisition thread");
        Self { tx, shared, stop, link, refresh_every, tap, handle: Some(handle), demo }
    }

    pub fn send(&self, cmd: Command) {
        let _ = self.tx.send(cmd);
    }

    pub fn shared(&self) -> Shared {
        self.shared.lock().expect("acquisition state").clone()
    }

    /// Link on: read the scope continuously. Link off: close the session and send nothing.
    pub fn set_link(&self, on: bool) {
        self.link.store(on, Ordering::Relaxed);
    }

    pub fn link(&self) -> bool {
        self.link.load(Ordering::Relaxed)
    }

    /// Sends every new record from now on to `to` as well, or stops that.
    pub fn record_to(&self, to: Option<Sender<Tapped>>) {
        *self.tap.lock().expect("recording tap") = to;
    }

    pub fn is_demo(&self) -> bool {
        self.demo
    }

    /// Reads one of the scope's settings in the background every `n` records (1: with every
    /// record). Each query costs the DSO2D15 about 0.2 s, so a larger `n` gives more records per
    /// second, and changes made on the scope's own keys show up later. Settings changed from
    /// HUSBB are read back at once either way.
    pub fn set_refresh_every(&self, n: u32) {
        self.refresh_every.store(n.max(1), Ordering::Relaxed);
    }
}

impl Drop for Acquirer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

struct Worker {
    rx: Receiver<Command>,
    tap: Tap,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    link: Arc<AtomicBool>,
    refresh_every: Arc<AtomicU32>,
    resource: Option<String>,
    demo: bool,
    notify: Box<dyn Fn() + Send>,
}

/// Turns records into published frames: sequence numbers, change times, record rate.
struct Publisher {
    prev: Option<Arc<Acquisition>>,
    changed_at: Instant,
    window_start: Instant,
    window_records: u32,
    /// The error on show, and since when.
    error: Option<(String, Instant)>,
}

impl Publisher {
    fn new() -> Self {
        Self { prev: None, changed_at: Instant::now(), window_start: Instant::now(), window_records: 0, error: None }
    }

    fn publish(&mut self, worker: &Worker, acq: Arc<Acquisition>, settings: &Settings) {
        if self.prev.as_deref().is_none_or(|p| p.traces != acq.traces) {
            self.changed_at = Instant::now();
            if let Some(tap) = &*worker.tap.lock().expect("recording tap") {
                let _ = tap.send(Some(Record { acq: acq.clone(), settings: settings.clone(), at: chrono::Local::now() }));
            }
        }
        self.prev = Some(acq.clone());
        self.window_records += 1;
        let elapsed = self.window_start.elapsed().as_secs_f64();
        let rate = (elapsed >= 2.0).then_some(self.window_records as f64 / elapsed);
        if rate.is_some() {
            (self.window_start, self.window_records) = (Instant::now(), 0);
        }
        let frame = Frame { acq, settings: settings.clone(), changed_at: self.changed_at, seq: LAST_SEQ.fetch_add(1, Ordering::Relaxed) + 1 };
        worker.set(|s| {
            s.frame = Some(frame);
            if let Some(r) = rate {
                s.records_per_s = r;
            }
            // an error that did not come back is over
            match &s.last_error {
                Some(e) if self.error.as_ref().is_none_or(|(known, _)| known != e) => self.error = Some((e.clone(), Instant::now())),
                Some(_) if self.error.as_ref().is_some_and(|(_, since)| since.elapsed() > ERROR_STAYS) => (s.last_error, self.error) = (None, None),
                Some(_) => {}
                None => self.error = None,
            }
        });
    }
}

enum End {
    Lost(String),
    LinkOff,
    Stopped,
}

/// One item of the background refresh, one per record.
#[derive(Debug, Clone, Copy)]
enum Poll {
    Setting(Setting),
    Prop(Prop),
    Generator,
}

/// The refresh cycle: basic settings, then the scope properties, the current trigger type's
/// properties, and the generator.
fn cycle(trigger_mode: &str) -> Vec<Poll> {
    let mut v: Vec<Poll> = Setting::ALL.iter().map(|s| Poll::Setting(*s)).collect();
    v.extend(Prop::SCOPE.iter().map(|p| Poll::Prop(*p)));
    v.extend(Prop::for_trigger(trigger_mode).iter().map(|p| Poll::Prop(*p)));
    v.push(Poll::Generator);
    v
}

impl Worker {
    fn set(&self, f: impl FnOnce(&mut Shared)) {
        f(&mut self.shared.lock().expect("acquisition state"));
        (self.notify)();
    }

    fn store(&self, values: impl IntoIterator<Item = (Prop, String)>) {
        self.set(|s| s.props.extend(values));
    }

    fn notice(&self, msg: String) {
        self.set(|s| {
            let id = s.notice.as_ref().map_or(1, |n| n.0 + 1);
            s.notice = Some((id, msg));
        });
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn linked(&self) -> bool {
        self.link.load(Ordering::Relaxed)
    }

    fn sleep(&self, d: Duration) {
        let end = Instant::now() + d;
        while !self.stopped() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Link off: stay idle until it is switched back on.
    fn manual(&self) {
        let since = Instant::now();
        self.set(|s| s.status = Status::Manual { since });
        // commands given while off would lock the panel again; drop them
        while !self.stopped() && !self.linked() {
            while self.rx.try_recv().is_ok() {}
            self.sleep(Duration::from_millis(100));
        }
        if !self.stopped() {
            self.set(|s| s.status = Status::Searching);
        }
    }

    fn run(self) {
        if self.demo {
            return self.run_demo();
        }
        while !self.stopped() {
            if !self.linked() {
                self.manual();
                continue;
            }
            let rm = match ResourceManager::new() {
                Ok(rm) => {
                    let lib = rm.library().to_string();
                    self.set(|s| s.visa = Some(lib));
                    rm
                }
                Err(e) => {
                    // the loader's own words: the status already says the library is missing
                    let why = match e {
                        VisaError::Library(why) => why,
                        e => e.to_string(),
                    };
                    self.set(|s| s.status = Status::NoVisa(why));
                    self.sleep(Duration::from_secs(5));
                    continue;
                }
            };
            while !self.stopped() && self.linked() {
                // the scope named on the command line, or the first DSO2D15 VISA lists; what else
                // VISA lists is kept for the connection help on the empty screen
                let target = match &self.resource {
                    Some(r) => Some(r.clone()),
                    None => match scope::usb_instruments(&rm) {
                        Ok(all) => {
                            let first = all.iter().find(|r| scope::is_dso(r)).cloned();
                            self.set(|s| s.seen = all);
                            first
                        }
                        Err(e) => {
                            self.set(|s| s.last_error = Some(e.to_string()));
                            None
                        }
                    },
                };
                let Some(resource) = target else {
                    self.set(|s| {
                        if !matches!(s.status, Status::Lost(_)) {
                            s.status = Status::Searching;
                        }
                    });
                    self.sleep(Duration::from_secs(1));
                    continue;
                };
                self.set(|s| {
                    if matches!(s.status, Status::Starting | Status::Searching | Status::NoVisa(_)) {
                        s.status = Status::Connecting;
                    }
                });
                match Scope::connect(&rm, Some(&resource)) {
                    Ok(scope) => {
                        let (idn, resource) = (scope.idn.clone(), scope.resource.clone());
                        self.set(|s| s.status = Status::Connected { idn, resource });
                        match self.session(scope) {
                            End::Stopped => return,
                            End::LinkOff => break,
                            End::Lost(reason) => self.set(|s| s.status = Status::Lost(reason)),
                        }
                    }
                    Err(ScopeError::NotFound) => self.set(|s| {
                        if !matches!(s.status, Status::Lost(_)) {
                            s.status = Status::Searching;
                        }
                    }),
                    Err(e) => self.set(|s| s.last_error = Some(e.to_string())),
                }
                self.sleep(Duration::from_secs(1));
            }
        }
    }

    fn run_demo(&self) {
        let mut sim = DemoScope::default();
        let mut publisher = Publisher::new();
        self.store(sim.props().clone());
        while !self.stopped() {
            if !self.linked() {
                self.manual();
                self.set(|s| s.status = Status::Demo);
                continue;
            }
            let mut changed = false;
            while let Ok(cmd) = self.rx.try_recv() {
                changed = true;
                match sim.apply(&cmd) {
                    Some(DemoEvent::Notice(msg)) => self.notice(msg),
                    Some(DemoEvent::Screenshot(bmp)) => self.set(|s| {
                        let id = s.screenshot.as_ref().map_or(1, |x| x.0 + 1);
                        s.screenshot = Some((id, Arc::new(bmp)));
                    }),
                    Some(DemoEvent::Refused(msg)) => self.set(|s| s.last_error = Some(msg)),
                    None => {}
                }
            }
            if changed {
                self.store(sim.props().clone());
            }
            let (acq, settings) = sim.acquire();
            publisher.publish(self, Arc::new(acq), &settings);
            // about the real DSO2D15's pace: three 190 ms packets a record, and a setting query
            // with every record or only now and then
            let fast = self.refresh_every.load(Ordering::Relaxed) > 1;
            self.sleep(Duration::from_millis(if fast { 440 } else { 550 }));
        }
    }

    /// Runs until the connection is lost, the link is switched off, or the app stops. The scope
    /// session is dropped (closed) on return.
    fn session(&self, mut scope: Scope) -> End {
        // Each query costs ~200 ms on the DSO2D15: read only what the first record needs, the rest
        // is refreshed round-robin, one item per record.
        let mut settings = Settings::default();
        for s in [Setting::Timebase, Setting::XIncrement, Setting::XOrigin, Setting::TriggerSource, Setting::TriggerLevel] {
            match scope.poll(s, &mut settings) {
                Ok(()) => {}
                // the trigger is asked for again later; without the time axis there is no record
                Err(e) if !e.is_lost() && matches!(s, Setting::TriggerSource | Setting::TriggerLevel) => self.set(|s| s.last_error = Some(e.to_string())),
                Err(e) => return End::Lost(e.to_string()),
            }
        }
        if let Ok(fields) = scope.dds_setup() {
            self.store(fields);
        }
        let mut polls = cycle("EDGE");
        // round-robin starts with what the startup poll above skipped
        let mut poll_i = 5usize;
        let mut last_rate = 0.0;
        let mut publisher = Publisher::new();
        // records since the last background query
        let mut since_poll = 0u32;

        loop {
            if self.stopped() {
                return End::Stopped;
            }
            if !self.linked() {
                return End::LinkOff;
            }
            let mut refresh: Vec<Setting> = Vec::new();
            while let Ok(cmd) = self.rx.try_recv() {
                if let Err(e) = self.execute(&mut scope, &cmd, &mut refresh) {
                    let what = match &cmd {
                        Command::UploadArb(slot, _) => format!("loading ARB{slot}"),
                        Command::Screenshot => "the scope screen".to_string(),
                        other => format!("{other:?}"),
                    };
                    self.set(|s| s.last_error = Some(format!("{what}: {e}")));
                }
            }
            refresh.dedup();
            let step = (|| -> Result<Option<Arc<Acquisition>>, ScopeError> {
                for s in &refresh {
                    scope.poll(*s, &mut settings).inspect_err(|_| last_rate = 0.0)?;
                }
                let Some(acq) = scope.read_display()? else { return Ok(None) };
                if acq.header.sample_rate != last_rate {
                    // the sample rate follows the timebase knob: refresh the time axis right away
                    last_rate = acq.header.sample_rate;
                    // (a record without its time axis is worth nothing: read again with the next)
                    for s in [Setting::Timebase, Setting::XIncrement, Setting::XOrigin] {
                        scope.poll(s, &mut settings).inspect_err(|_| last_rate = 0.0)?;
                    }
                } else {
                    since_poll += 1;
                    if since_poll >= self.refresh_every.load(Ordering::Relaxed) {
                        since_poll = 0;
                        if poll_i >= polls.len() {
                            let mode = self.shared.lock().expect("acquisition state").props.get(&Prop::TrigMode).cloned().unwrap_or_default();
                            polls = cycle(&mode);
                            poll_i = 0;
                        }
                        // the next one next time, whatever comes of this one: a setting this scope
                        // does not answer must not hold up the records
                        let poll = polls[poll_i];
                        poll_i += 1;
                        let done = match poll {
                            Poll::Setting(s) => scope.poll(s, &mut settings),
                            Poll::Prop(p) => scope.read_prop(p).map(|v| self.store([(p, v)])),
                            // older firmware may not answer; that is not a lost connection
                            Poll::Generator => scope.dds_setup().map(|fields| self.store(fields)).or_else(|e| if e.is_lost() { Err(e) } else { Ok(()) }),
                        };
                        match done {
                            Err(e) if e.is_lost() => return Err(e),
                            Err(e) => self.set(|s| s.last_error = Some(format!("reading the scope's settings: {e}"))),
                            Ok(()) => {}
                        }
                    }
                }
                Ok(Some(Arc::new(acq)))
            })();
            match step {
                Ok(Some(acq)) => publisher.publish(self, acq, &settings),
                Ok(None) => self.sleep(Duration::from_millis(100)), // no display record yet
                Err(ScopeError::Timeout) => self.set(|s| s.last_error = Some("the scope did not answer; retrying".into())),
                Err(ScopeError::Protocol(e)) => self.set(|s| s.last_error = Some(e.to_string())),
                Err(e @ (ScopeError::BadReply { .. } | ScopeError::Refused(_) | ScopeError::Invalid(_))) => self.set(|s| s.last_error = Some(e.to_string())),
                Err(e) => return End::Lost(e.to_string()),
            }
        }
    }

    fn execute(&self, scope: &mut Scope, cmd: &Command, refresh: &mut Vec<Setting>) -> Result<(), ScopeError> {
        match cmd {
            Command::Set(p, v) => {
                let reply = scope.set_prop(*p, v)?;
                self.store([(*p, reply.clone())]);
                if *p == Prop::TrigMode {
                    let list = Prop::for_trigger(&reply);
                    let mut values = Vec::new();
                    for q in list {
                        values.push((*q, scope.read_prop(*q)?));
                    }
                    self.store(values);
                }
                if p.is_dds()
                    && let Ok(fields) = scope.dds_setup()
                {
                    self.store(fields);
                }
                Ok(())
            }
            Command::Refresh(list) => {
                let mut values = Vec::new();
                for p in list {
                    values.push((*p, scope.read_prop(*p)?));
                }
                self.store(values);
                Ok(())
            }
            Command::RefreshGenerator => {
                let fields = scope.dds_setup()?;
                self.store(fields);
                Ok(())
            }
            Command::ForceTrigger => scope.force_trigger(),
            Command::UploadArb(slot, points) => {
                scope.upload_arb(*slot, points)?;
                self.notice(format!("Loaded the waveform into ARB{slot} of the DSO2D15"));
                if let Ok(fields) = scope.dds_setup() {
                    self.store(fields);
                }
                Ok(())
            }
            Command::Screenshot => {
                let bmp = scope.screenshot()?;
                self.set(|s| {
                    let id = s.screenshot.as_ref().map_or(1, |x| x.0 + 1);
                    s.screenshot = Some((id, Arc::new(bmp)));
                });
                Ok(())
            }
            basic => {
                execute_basic(scope, basic)?;
                refresh.extend(affected(basic));
                Ok(())
            }
        }
    }
}

/// Settings to read back after a command. Channel on/off, V/div, offset and run state come with
/// every record, so they need no query.
fn affected(cmd: &Command) -> Vec<Setting> {
    match cmd {
        Command::AutoSetup => Setting::ALL.to_vec(),
        Command::Timebase(_) => vec![Setting::Timebase, Setting::XIncrement, Setting::XOrigin],
        Command::TriggerSource(_) => vec![Setting::TriggerSource, Setting::TriggerLevel],
        Command::TriggerLevel(_) => vec![Setting::TriggerLevel],
        Command::TriggerSlope(_) => vec![Setting::TriggerSlope],
        Command::TriggerSweep(_) | Command::Single => vec![Setting::TriggerSweep],
        _ => Vec::new(),
    }
}

fn execute_basic(scope: &mut Scope, cmd: &Command) -> Result<(), ScopeError> {
    match *cmd {
        Command::Run => scope.run(),
        Command::Stop => scope.stop(),
        Command::Single => scope.single(),
        Command::AutoSetup => scope.auto_setup(),
        Command::ChannelDisplay(ch, on) => scope.set_channel_display(ch, on),
        Command::ChannelScale(ch, v) => scope.set_channel_scale(ch, v),
        Command::ChannelOffset(ch, v) => scope.set_channel_offset(ch, v),
        Command::Timebase(s) => scope.set_timebase(s),
        Command::TriggerSource(ch) => scope.set_trigger_source(ch),
        Command::TriggerLevel(v) => scope.set_trigger_level(v),
        Command::TriggerSlope(s) => scope.set_trigger_slope(s),
        Command::TriggerSweep(s) => scope.set_trigger_sweep(s),
        _ => Ok(()),
    }
}
