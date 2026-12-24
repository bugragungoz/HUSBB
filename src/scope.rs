//! A DSO2000-series scope over USBTMC: identification, settings, commands and display records.

use thiserror::Error;

use crate::props::{self, Prop, Value, sci};
use crate::protocol::{Acquisition, Assembler, Feed, ProtocolError};
use crate::visa::{ResourceManager, Session, VisaError};

pub const VID: u16 = 0x049F;
pub const PID: u16 = 0x505E;
const TIMEOUT_MS: u32 = 3000;
const CONNECT_TIMEOUT_MS: u32 = 1000;

#[derive(Debug, Error)]
pub enum ScopeError {
    #[error("no Hantek DSO2000 scope found on USB")]
    NotFound,
    #[error("the scope did not answer in time")]
    Timeout,
    #[error("connection lost: {0}")]
    Disconnected(String),
    #[error("VISA: {0}")]
    Visa(String),
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    #[error("unexpected reply to {cmd}: {reply:?}")]
    BadReply { cmd: String, reply: String },
    /// HUSBB never sends this command (not on its list, or a factory/calibration command).
    #[error("refused to send {0:?}")]
    Refused(String),
    #[error("{0}")]
    Invalid(String),
}

impl ScopeError {
    /// Whether the connection is gone; anything else is one exchange that went wrong.
    pub fn is_lost(&self) -> bool {
        matches!(self, ScopeError::Disconnected(_) | ScopeError::NotFound | ScopeError::Visa(_))
    }
}

pub type Result<T> = std::result::Result<T, ScopeError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Slope {
    Rising,
    Falling,
    Either,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Sweep {
    Auto,
    Normal,
    Single,
}

impl Sweep {
    pub const ALL: [Sweep; 3] = [Sweep::Auto, Sweep::Normal, Sweep::Single];

    pub fn label(self) -> &'static str {
        match self {
            Sweep::Auto => "Auto",
            Sweep::Normal => "Normal",
            Sweep::Single => "Single",
        }
    }

    fn scpi(self) -> &'static str {
        match self {
            Sweep::Auto => "AUTO",
            Sweep::Normal => "NORMal",
            Sweep::Single => "SINGle",
        }
    }
}

/// Settings that are not in the waveform header; each costs one query to refresh.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub timebase: f64,
    pub x_increment: f64,
    pub x_origin: f64,
    pub trigger_source: usize,
    pub trigger_level: f64,
    pub trigger_slope: Slope,
    pub trigger_sweep: Sweep,
    pub probe: [f64; 2],
    pub coupling: [String; 2],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            timebase: 0.0,
            x_increment: 0.0,
            x_origin: 0.0,
            trigger_source: 1,
            trigger_level: 0.0,
            trigger_slope: Slope::Rising,
            trigger_sweep: Sweep::Auto,
            probe: [0.0; 2], // unknown until polled
            coupling: [String::new(), String::new()],
        }
    }
}

/// One refreshable setting; the acquisition loop polls them round-robin, one per record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Timebase,
    XIncrement,
    XOrigin,
    TriggerSource,
    TriggerLevel,
    TriggerSlope,
    TriggerSweep,
    Probe(usize),
    Coupling(usize),
}

impl Setting {
    pub const ALL: [Setting; 11] = [
        Setting::Timebase,
        Setting::XIncrement,
        Setting::XOrigin,
        Setting::TriggerSource,
        Setting::TriggerLevel,
        Setting::TriggerSlope,
        Setting::TriggerSweep,
        Setting::Probe(1),
        Setting::Probe(2),
        Setting::Coupling(1),
        Setting::Coupling(2),
    ];
}

/// Every USB instrument VISA lists (USBTMC), the DSO2D15 or not.
pub fn usb_instruments(rm: &ResourceManager) -> Result<Vec<String>> {
    rm.find("USB?*INSTR").map_err(|e| ScopeError::Visa(e.to_string()))
}

/// Whether a VISA resource name is a DSO2D15 (by its USB vendor and product id, written in hex
/// or decimal depending on the VISA).
pub fn is_dso(resource: &str) -> bool {
    let tag = format!("0X{VID:04X}::0X{PID:04X}");
    let dec = format!("::{VID}::{PID}::");
    resource.to_uppercase().contains(&tag) || resource.contains(&dec)
}

pub fn find(rm: &ResourceManager) -> Result<Vec<String>> {
    Ok(usb_instruments(rm)?.into_iter().filter(|r| is_dso(r)).collect())
}

pub struct Scope {
    session: Option<Session>,
    assembler: Assembler,
    pub resource: String,
    pub idn: String,
}

impl Scope {
    /// Open the given resource, or the first scope found.
    pub fn connect(rm: &ResourceManager, resource: Option<&str>) -> Result<Self> {
        let resource = match resource {
            Some(r) => r.to_string(),
            None => find(rm)?.into_iter().next().ok_or(ScopeError::NotFound)?,
        };
        // A client that went away in the middle of a transfer leaves the scope's USBTMC side in a
        // state where the first exchange of the next session fails (measured: a timeout, or
        // VI_ERROR_IO); a fresh session then works. Use a short timeout while connecting so this
        // costs about a second instead of several.
        let mut last = ScopeError::NotFound;
        for _ in 0..3 {
            let session = rm.open(&resource, CONNECT_TIMEOUT_MS).map_err(|e| ScopeError::Disconnected(e.to_string()))?;
            let mut scope = Scope { session: Some(session), assembler: Assembler::default(), resource: resource.clone(), idn: String::new() };
            match scope.exchange_init() {
                Ok(()) => return Ok(scope),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn exchange_init(&mut self) -> Result<()> {
        let s = self.session()?;
        s.clear().map_err(|e| ScopeError::Disconnected(e.to_string()))?;
        self.idn = self.query("*IDN?")?;
        self.session()?.set_timeout(TIMEOUT_MS).map_err(|e| ScopeError::Disconnected(e.to_string()))?;
        Ok(())
    }

    pub fn is_connected(&self) -> bool {
        self.session.is_some()
    }

    fn session(&self) -> Result<&Session> {
        self.session.as_ref().ok_or_else(|| ScopeError::Disconnected("not connected".into()))
    }

    fn fail(&mut self, e: VisaError) -> ScopeError {
        match e {
            VisaError::Timeout => {
                // A query left unanswered has to be cleared, or the next read returns its late
                // reply (or nothing at all).
                self.assembler.reset();
                match self.session.as_ref().map(Session::clear) {
                    Some(Ok(())) => ScopeError::Timeout,
                    _ => {
                        self.session = None;
                        ScopeError::Disconnected("timeout, and the device clear failed".into())
                    }
                }
            }
            other => {
                self.session = None;
                ScopeError::Disconnected(other.to_string())
            }
        }
    }

    /// Sends one command. Only commands on HUSBB's list get through (`props::allowed`).
    pub fn write(&mut self, cmd: &str) -> Result<()> {
        if !props::allowed(cmd) {
            log::warn!("refused to send {cmd:?}");
            return Err(ScopeError::Refused(cmd.to_string()));
        }
        let r = self.session()?.write(format!("{cmd}\n").as_bytes());
        r.map_err(|e| self.fail(e))
    }

    fn read(&mut self) -> Result<Vec<u8>> {
        let r = self.session()?.read();
        r.map_err(|e| self.fail(e))
    }

    pub fn query(&mut self, cmd: &str) -> Result<String> {
        self.write(cmd)?;
        let raw = self.read()?;
        Ok(String::from_utf8_lossy(&raw).trim().to_string())
    }

    pub fn query_f64(&mut self, cmd: &str) -> Result<f64> {
        let reply = self.query(cmd)?;
        reply.parse().map_err(|_| ScopeError::BadReply { cmd: cmd.into(), reply })
    }

    /// The record shown on screen, every channel that is on, from one acquisition.
    /// `Ok(None)` when the scope has no display record ready yet.
    pub fn read_display(&mut self) -> Result<Option<Acquisition>> {
        for _ in 0..16 {
            self.write(":WAVeform:DATA:DISP?")?;
            let raw = self.read()?;
            match self.assembler.feed(&raw) {
                Ok(Feed::Pending) => continue,
                Ok(Feed::NoSnapshot) => return Ok(None),
                Ok(Feed::Complete(acq)) => return Ok(Some(acq)),
                Err(e) => {
                    self.assembler.reset();
                    return Err(e.into());
                }
            }
        }
        Err(ScopeError::BadReply { cmd: ":WAVeform:DATA:DISP?".into(), reply: "no complete stream in 16 packets".into() })
    }

    pub fn poll(&mut self, setting: Setting, into: &mut Settings) -> Result<()> {
        match setting {
            Setting::Timebase => into.timebase = self.query_f64(":TIMebase:SCALe?")?,
            Setting::XIncrement => into.x_increment = self.query_f64(":WAVeform:XINCrement?")?,
            Setting::XOrigin => into.x_origin = self.query_f64(":WAVeform:XORigin?")?,
            Setting::TriggerSource => {
                let r = self.query(":TRIGger:EDGe:SOURce?")?;
                into.trigger_source = if r.trim_end().ends_with('2') { 2 } else { 1 };
            }
            Setting::TriggerLevel => into.trigger_level = self.query_f64(":TRIGger:EDGe:LEVel?")?,
            Setting::TriggerSlope => {
                let r = self.query(":TRIGger:EDGe:SLOPe?")?.to_uppercase();
                into.trigger_slope = if r.starts_with("FALL") {
                    Slope::Falling
                } else if r.starts_with("RIS") {
                    Slope::Rising
                } else {
                    Slope::Either
                };
            }
            Setting::TriggerSweep => {
                let r = self.query(":TRIGger:SWEep?")?.to_uppercase();
                into.trigger_sweep = if r.starts_with("SING") {
                    Sweep::Single
                } else if r.starts_with("NORM") {
                    Sweep::Normal
                } else {
                    Sweep::Auto
                };
            }
            Setting::Probe(ch) => into.probe[ch - 1] = self.query_f64(&format!(":CHANnel{ch}:PROBe?"))?,
            Setting::Coupling(ch) => into.coupling[ch - 1] = self.query(&format!(":CHANnel{ch}:COUPling?"))?,
        }
        Ok(())
    }

    pub fn poll_all(&mut self, into: &mut Settings) -> Result<()> {
        for s in Setting::ALL {
            self.poll(s, into)?;
        }
        Ok(())
    }

    pub fn run(&mut self) -> Result<()> {
        self.write(":RUNning ON")
    }

    pub fn stop(&mut self) -> Result<()> {
        self.write(":RUNning OFF")
    }

    /// `:SINGle` is accepted but does nothing on firmware 3.0.1; Hantek's own software sends this.
    pub fn single(&mut self) -> Result<()> {
        self.write(":TRIGger:SWEep SINGle")
    }

    /// `:AUToset`, the name in the firmware's command table.
    pub fn auto_setup(&mut self) -> Result<()> {
        self.write(":AUToset")
    }

    pub fn force_trigger(&mut self) -> Result<()> {
        self.write(":TRIGger:FORCe")
    }

    /// Current value of a property, as the scope prints it.
    pub fn read_prop(&mut self, p: Prop) -> Result<String> {
        self.query(&format!("{}?", p.scpi()))
    }

    /// Sets a property (only to a value it accepts) and reads it back.
    pub fn set_prop(&mut self, p: Prop, v: &Value) -> Result<String> {
        let cmd = p.command(v).ok_or_else(|| ScopeError::Invalid(format!("{} does not take {v:?}", p.scpi())))?;
        self.write(&cmd)?;
        self.read_prop(p)
    }

    /// All generator settings in one query.
    pub fn dds_setup(&mut self) -> Result<Vec<(Prop, String)>> {
        let reply = self.query(":DDS:SETUp:ALL?")?;
        let fields = props::parse_dds_setup(&reply);
        if fields.is_empty() {
            return Err(ScopeError::BadReply { cmd: ":DDS:SETUp:ALL?".into(), reply });
        }
        Ok(fields)
    }

    /// Loads 4096 points (-1..1) into generator slot ARB1..ARB4, as Hantek's WaveEditor does:
    /// select the slot, then send the 12-bit codes as one 8192-byte block.
    ///
    /// The firmware copies the block into the slot of the waveform that is selected at that
    /// moment (and into a neighbouring state byte if a standard waveform is selected), so the
    /// slot is selected first and checked before any data goes out.
    pub fn upload_arb(&mut self, slot: u8, points: &[f64]) -> Result<()> {
        if !(1..=4).contains(&slot) {
            return Err(ScopeError::Invalid(format!("no generator slot ARB{slot}")));
        }
        self.write(&format!(":DDS:TYPE ARB{slot}"))?;
        std::thread::sleep(std::time::Duration::from_millis(150));
        let now = self.query(":DDS:TYPE?")?;
        if !now.trim().eq_ignore_ascii_case(&format!("ARB{slot}")) {
            return Err(ScopeError::BadReply { cmd: ":DDS:TYPE?".into(), reply: now });
        }
        let msg = crate::awg::upload_message(&crate::awg::resample(points));
        if msg.len() != crate::awg::UPLOAD_HEADER.len() + 2 * crate::awg::POINTS || !props::allowed("DDS:ARB:DAC16:BIN") {
            return Err(ScopeError::Invalid("waveform block has the wrong size".into()));
        }
        // binary: one write with explicit length and no terminator, like WaveEditor's viWrite
        let r = self.session()?.write(&msg);
        r.map_err(|e| self.fail(e))?;
        std::thread::sleep(std::time::Duration::from_millis(300));
        Ok(())
    }

    /// The scope's own screen as a BMP (`:DISPlay:DATA?`: the firmware snapshots the LCD to
    /// /tmp/pc_tmp_snap.bmp and sends the file).
    pub fn screenshot(&mut self) -> Result<Vec<u8>> {
        self.session()?.set_timeout(15_000).map_err(|e| ScopeError::Disconnected(e.to_string()))?;
        let r = (|| {
            self.write(":DISPlay:DATA?")?;
            self.read()
        })();
        let _ = self.session().map(|s| s.set_timeout(TIMEOUT_MS));
        let raw = r?;
        block_payload(&raw)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| ScopeError::BadReply { cmd: ":DISPlay:DATA?".into(), reply: String::from_utf8_lossy(&raw[..raw.len().min(32)]).into() })
    }

    pub fn set_channel_display(&mut self, ch: usize, on: bool) -> Result<()> {
        self.write(&format!(":CHANnel{ch}:DISPlay {}", if on { "ON" } else { "OFF" }))
    }

    /// Volts/div at the probe tip.
    pub fn set_channel_scale(&mut self, ch: usize, volts_per_div: f64) -> Result<()> {
        self.write(&format!(":CHANnel{ch}:SCALe {}", sci(volts_per_div)))
    }

    /// Vertical offset in volts at the probe tip.
    pub fn set_channel_offset(&mut self, ch: usize, volts: f64) -> Result<()> {
        self.write(&format!(":CHANnel{ch}:OFFSet {}", sci(volts)))
    }

    pub fn set_timebase(&mut self, seconds_per_div: f64) -> Result<()> {
        self.write(&format!(":TIMebase:SCALe {}", sci(seconds_per_div)))
    }

    pub fn set_trigger_source(&mut self, ch: usize) -> Result<()> {
        self.write(&format!(":TRIGger:EDGe:SOURce CHANnel{ch}"))
    }

    pub fn set_trigger_level(&mut self, volts: f64) -> Result<()> {
        self.write(&format!(":TRIGger:EDGe:LEVel {}", sci(volts)))
    }

    pub fn set_trigger_slope(&mut self, slope: Slope) -> Result<()> {
        let s = match slope {
            Slope::Rising => "RISIng",
            Slope::Falling => "FALLing",
            Slope::Either => "EITHer",
        };
        self.write(&format!(":TRIGger:EDGe:SLOPe {s}"))
    }

    pub fn set_trigger_sweep(&mut self, sweep: Sweep) -> Result<()> {
        self.write(&format!(":TRIGger:SWEep {}", sweep.scpi()))
    }
}

/// The data of an IEEE 488.2 definite-length block (`#<n><len><data>`), or the whole reply if it
/// is not one.
pub fn block_payload(raw: &[u8]) -> Option<&[u8]> {
    if raw.len() >= 2 && raw[0] == b'#' {
        let nd = (raw[1] as char).to_digit(10)? as usize;
        let len: usize = std::str::from_utf8(raw.get(2..2 + nd)?).ok()?.parse().ok()?;
        let start = 2 + nd;
        return raw.get(start..(start + len).min(raw.len()));
    }
    (!raw.is_empty()).then_some(raw)
}

#[cfg(test)]
mod tests {
    #[test]
    fn blocks() {
        assert_eq!(super::block_payload(b"#15hello\n"), Some(&b"hello"[..]));
        assert_eq!(super::block_payload(b"#9000000003abc"), Some(&b"abc"[..]));
        assert_eq!(super::block_payload(b"BM.."), Some(&b"BM.."[..]));
    }

    #[test]
    fn sci_matches_c() {
        assert_eq!(crate::props::sci(5e-4), "5.000000e-04");
        assert_eq!(crate::props::sci(2.5), "2.500000e+00");
        assert_eq!(crate::props::sci(-20.0), "-2.000000e+01");
    }
}
