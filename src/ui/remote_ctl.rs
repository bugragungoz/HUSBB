//! Remote control of HUSBB: answers the commands of [`husbb::remote`] from the application.
//!
//! Scope settings use the DSO2D15's own command names and go through the same validated commands
//! as the controls of the window; measurements, waveforms and HUSBB's own settings have commands of
//! their own. The full list is in docs/REMOTE.md.

use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;

use husbb::acquire::{Command as ScopeCmd, Shared, Status};
use husbb::measure::parse_si;
use husbb::props::{Kind, Prop, Value};
use husbb::protocol::COUNTS_PER_DIV;
use husbb::remote::{Command, Request, Server, header_matches, nr3};
use husbb::scope::{Slope, Sweep};

use super::analysis::{Gate, MeasItem, MeasKind, Source};
use super::screen::CursorMode;
use super::{HusbbApp, ViewMode, session_file, setup_file, theme};

/// An error of a command: SCPI error code and text.
type Fail = (i32, String);
type Answer = Result<Option<String>, Fail>;

fn undefined() -> Fail {
    (-113, "undefined header".into())
}

fn bad_value(what: impl Into<String>) -> Fail {
    (-224, what.into())
}

fn failed(what: impl Into<String>) -> Fail {
    (-200, what.into())
}

fn missing() -> Fail {
    (-109, "missing parameter".into())
}

/// The remote-control server and what it keeps between commands.
pub struct RemoteCtl {
    server: Option<Server>,
    /// The port last asked for (None: switched off), so a failure is not retried every frame.
    tried: Option<u16>,
    /// Why the server is not listening.
    pub error: Option<String>,
    /// The error queue read by `:SYSTem:ERRor?`.
    errors: VecDeque<Fail>,
    /// `:ACQuire:NEXT?` queries: answered once the record count passes the number, or at the time.
    waiting: Vec<(Request, u64, Instant)>,
    wave_source: Source,
    /// Commands answered so far.
    pub served: u64,
    /// The port as being typed in Settings.
    pub port_edit: Option<String>,
    /// The language of the example in Settings.
    pub example: usize,
}

impl Default for RemoteCtl {
    fn default() -> Self {
        Self { server: None, tried: None, error: None, errors: VecDeque::new(), waiting: Vec::new(), wave_source: Source::Ch1, served: 0, port_edit: None, example: 0 }
    }
}

impl RemoteCtl {
    /// The port listened on, and the connections open.
    pub fn listening(&self) -> Option<(u16, usize)> {
        self.server.as_ref().map(|s| (s.port(), s.clients()))
    }
}

/// Starts or stops the server as the settings say, and answers the commands waiting.
pub fn poll(app: &mut HusbbApp, ctx: &egui::Context, shared: &Shared) {
    let want = app.prefs.remote.then_some(app.prefs.remote_port);
    if want != app.remote.tried {
        app.remote.tried = want;
        app.remote.error = None;
        // the old server first, so that its port is free again
        for (r, _, _) in app.remote.waiting.drain(..) {
            r.answer(Some("0".into()));
        }
        app.remote.server = None;
        if let Some(port) = want {
            let c = ctx.clone();
            match Server::start(port, move || c.request_repaint()) {
                Ok(s) => {
                    log::info!("remote control on 127.0.0.1:{}", s.port());
                    app.remote.server = Some(s);
                }
                Err(e) => {
                    let why = if e.kind() == std::io::ErrorKind::AddrInUse { format!("port {port} is used by another program") } else { e.to_string() };
                    app.remote.error = Some(why);
                }
            }
        }
    }
    let Some(server) = &app.remote.server else { return };
    let requests: Vec<Request> = std::iter::from_fn(|| server.next()).take(500).collect();
    for r in requests {
        handle(app, ctx, shared, r);
    }
    if app.remote.waiting.is_empty() {
        return;
    }
    let now = Instant::now();
    let records = app.pipe.records;
    let mut still = Vec::new();
    for (r, after, until) in std::mem::take(&mut app.remote.waiting) {
        if records > after {
            r.answer(Some(records.to_string()));
        } else if now >= until {
            r.answer(Some("0".into()));
        } else {
            ctx.request_repaint_after(until - now);
            still.push((r, after, until));
        }
    }
    app.remote.waiting = still;
}

fn handle(app: &mut HusbbApp, ctx: &egui::Context, shared: &Shared, req: Request) {
    app.remote.served += 1;
    let c = req.command.clone();
    if c.query && c.matches("ACQuire:NEXT").is_some() {
        let secs = c.arg(0).and_then(|a| parse_si(a, "s")).unwrap_or(10.0).clamp(0.0, 60.0);
        app.remote.waiting.push((req, app.pipe.records, Instant::now() + Duration::from_secs_f64(secs)));
        return;
    }
    match execute(app, ctx, shared, &c) {
        Ok(response) => req.answer(if c.query { Some(response.unwrap_or_default()) } else { None }),
        Err((code, msg)) => {
            log::warn!("remote: {} -> {code}, {msg}", c.text());
            app.snack(format!("Error: remote command {}: {msg}", c.text()));
            if app.remote.errors.len() >= 32 {
                app.remote.errors.pop_front();
            }
            app.remote.errors.push_back((code, format!("{msg}; {}", c.text())));
            // a failed query answers with the error rather than leaving the script waiting
            req.answer(c.query.then(|| format!("ERROR: {code},\"{msg}\"")));
        }
    }
}

fn execute(app: &mut HusbbApp, ctx: &egui::Context, shared: &Shared, c: &Command) -> Answer {
    for group in [common, scope, measure, waveform, harmonics, husbb_own] {
        if let Some(answer) = group(app, ctx, shared, c) {
            return answer;
        }
    }
    Err(undefined())
}

fn bool_arg(c: &Command) -> Result<bool, Fail> {
    match c.arg(0).map(str::to_ascii_uppercase).as_deref() {
        Some("ON" | "1") => Ok(true),
        Some("OFF" | "0") => Ok(false),
        Some(_) => Err(bad_value("ON or OFF expected")),
        None => Err(missing()),
    }
}

fn num_arg(c: &Command, unit: &str) -> Result<f64, Fail> {
    let a = c.arg(0).ok_or_else(missing)?;
    parse_si(a, unit).ok_or_else(|| bad_value(format!("'{a}' is not a number")))
}

fn flag(on: bool) -> String {
    (if on { "1" } else { "0" }).to_string()
}

// ---------------------------------------------------------------------------------------------
// IEEE 488.2 common commands and the system subsystem

fn common(app: &mut HusbbApp, _ctx: &egui::Context, shared: &Shared, c: &Command) -> Option<Answer> {
    let q = c.query;
    if c.matches("*IDN").is_some() && q {
        let serial = match &shared.status {
            Status::Connected { idn, .. } => idn.split(',').nth(2).map_or("0".to_string(), |s| s.trim().to_string()),
            Status::Demo => "DEMO".to_string(),
            _ => "0".to_string(),
        };
        return Some(Ok(Some(format!("HUSBB,DSO2D15 bridge,{serial},{}", env!("CARGO_PKG_VERSION")))));
    }
    if c.matches("*OPC").is_some() {
        return Some(Ok(q.then(|| "1".to_string())));
    }
    if c.matches("*CLS").is_some() && !q {
        app.remote.errors.clear();
        return Some(Ok(None));
    }
    if c.matches("*WAI").is_some() && !q {
        return Some(Ok(None));
    }
    if c.matches("SYSTem:ERRor[:NEXT]").is_some() && q {
        let e = app.remote.errors.pop_front().map_or_else(|| "0,\"No error\"".to_string(), |(code, msg)| format!("{code},\"{}\"", msg.replace('"', "'")));
        return Some(Ok(Some(e)));
    }
    if c.matches("SYSTem:CONNection").is_some() && q {
        let s = match &shared.status {
            Status::Starting => "STARTING",
            Status::NoVisa(_) => "NOVISA",
            Status::Searching => "SEARCHING",
            Status::Connecting => "CONNECTING",
            Status::Connected { .. } => "CONNECTED",
            Status::Lost(_) => "LOST",
            Status::Manual { .. } => "OFF",
            Status::Demo => "DEMO",
        };
        return Some(Ok(Some(s.to_string())));
    }
    None
}

// ---------------------------------------------------------------------------------------------
// The scope: the DSO2D15's own command names

/// Every property HUSBB may set, once.
fn all_props() -> BTreeSet<Prop> {
    let mut set: BTreeSet<Prop> = Prop::SCOPE.into_iter().chain(Prop::GENERATOR).chain([Prop::Probe(1), Prop::Probe(2)]).collect();
    for mode in ["PULSe", "SLOPe", "TIMeout", "WINdow", "INTerval", "UNDerthrow", "TV"] {
        set.extend(Prop::for_trigger(mode).iter().copied());
    }
    set
}

fn scope(app: &mut HusbbApp, _ctx: &egui::Context, shared: &Shared, c: &Command) -> Option<Answer> {
    let q = c.query;
    let ready = app.acq.link() && matches!(shared.status, Status::Connected { .. } | Status::Demo);
    let frame = shared.frame.as_ref();
    // a setting changes the scope: it must be there
    let send = |app: &mut HusbbApp, cmd: ScopeCmd| -> Answer {
        if !ready {
            return Err(failed("the scope is not connected (or the live link is off)"));
        }
        app.acq.send(cmd);
        Ok(None)
    };
    let no_record = || failed("no record from the scope yet");

    for (pattern, cmd) in
        [("RUN", ScopeCmd::Run), ("STOP", ScopeCmd::Stop), ("SINGle", ScopeCmd::Single), ("AUToset", ScopeCmd::AutoSetup), ("TRIGger:FORCe", ScopeCmd::ForceTrigger)]
    {
        if c.matches(pattern).is_some() && !q {
            return Some(send(app, cmd));
        }
    }
    if c.matches("RUNning").is_some() {
        return Some(if q {
            frame.map(|f| Some(flag(f.acq.header.running))).ok_or_else(no_record)
        } else {
            bool_arg(c).and_then(|on| send(app, if on { ScopeCmd::Run } else { ScopeCmd::Stop }))
        });
    }
    if let Some(n) = c.matches("CHANnel#:DISPlay") {
        let ch = n[0] as usize;
        if !(1..=2).contains(&ch) {
            return Some(Err(bad_value("CHANnel1 or CHANnel2")));
        }
        return Some(if q {
            frame.map(|f| Some(flag(f.acq.header.enabled[ch - 1]))).ok_or_else(no_record)
        } else {
            bool_arg(c).and_then(|on| send(app, ScopeCmd::ChannelDisplay(ch, on)))
        });
    }
    if let Some(n) = c.matches("CHANnel#:SCALe") {
        let ch = n[0] as usize;
        if !(1..=2).contains(&ch) {
            return Some(Err(bad_value("CHANnel1 or CHANnel2")));
        }
        return Some(if q {
            frame.map(|f| Some(nr3(Some(f.acq.header.volts_per_div[ch - 1]), 4))).ok_or_else(no_record)
        } else {
            num_arg(c, "V").and_then(|v| if v > 0.0 { send(app, ScopeCmd::ChannelScale(ch, v)) } else { Err(bad_value("the scale must be above 0")) })
        });
    }
    if let Some(n) = c.matches("CHANnel#:OFFSet") {
        let ch = n[0] as usize;
        if !(1..=2).contains(&ch) {
            return Some(Err(bad_value("CHANnel1 or CHANnel2")));
        }
        return Some(if q {
            frame
                .map(|f| {
                    let h = &f.acq.header;
                    Some(nr3(Some(h.offsets[ch - 1] as f64 / COUNTS_PER_DIV * h.volts_per_div[ch - 1]), 4))
                })
                .ok_or_else(no_record)
        } else {
            num_arg(c, "V").and_then(|v| send(app, ScopeCmd::ChannelOffset(ch, v)))
        });
    }
    if c.matches("TIMebase[:MAIN]:SCALe").is_some() {
        return Some(if q {
            frame.map(|f| Some(nr3(Some(f.settings.timebase), 4))).ok_or_else(no_record)
        } else {
            num_arg(c, "s").and_then(|v| if v > 0.0 { send(app, ScopeCmd::Timebase(v)) } else { Err(bad_value("the time base must be above 0")) })
        });
    }
    if c.matches("TRIGger:EDGe:SOURce").is_some() {
        return Some(if q {
            frame.map(|f| Some(format!("CHANnel{}", f.settings.trigger_source))).ok_or_else(no_record)
        } else {
            match c.arg(0).map(|a| header_matches("CHANnel#", &a.to_ascii_uppercase()).or_else(|| header_matches("CH#", &a.to_ascii_uppercase()))) {
                Some(Some(n)) if (1..=2).contains(&n[0]) => send(app, ScopeCmd::TriggerSource(n[0] as usize)),
                Some(_) => Err(bad_value("CHANnel1 or CHANnel2")),
                None => Err(missing()),
            }
        });
    }
    if c.matches("TRIGger:EDGe:LEVel").is_some() {
        return Some(if q {
            frame.map(|f| Some(nr3(Some(f.settings.trigger_level), 4))).ok_or_else(no_record)
        } else {
            num_arg(c, "V").and_then(|v| send(app, ScopeCmd::TriggerLevel(v)))
        });
    }
    if c.matches("TRIGger:EDGe:SLOPe").is_some() {
        return Some(if q {
            frame
                .map(|f| {
                    Some(
                        match f.settings.trigger_slope {
                            Slope::Rising => "RISIng",
                            Slope::Falling => "FALLing",
                            Slope::Either => "EITHer",
                        }
                        .to_string(),
                    )
                })
                .ok_or_else(no_record)
        } else {
            let a = c.arg(0).unwrap_or_default().to_ascii_uppercase();
            let slope = if ["RIS", "RISI", "RISE", "RISING", "POS", "POSITIVE"].contains(&a.as_str()) {
                Some(Slope::Rising)
            } else if ["FALL", "FALLING", "NEG", "NEGATIVE"].contains(&a.as_str()) {
                Some(Slope::Falling)
            } else if ["EITH", "EITHER", "BOTH", "ALT", "ALTERNATE"].contains(&a.as_str()) {
                Some(Slope::Either)
            } else {
                None
            };
            slope.map_or_else(|| Err(bad_value("RISIng, FALLing or EITHer")), |s| send(app, ScopeCmd::TriggerSlope(s)))
        });
    }
    if c.matches("TRIGger:SWEep").is_some() {
        return Some(if q {
            frame
                .map(|f| {
                    Some(
                        match f.settings.trigger_sweep {
                            Sweep::Auto => "AUTO",
                            Sweep::Normal => "NORMal",
                            Sweep::Single => "SINGle",
                        }
                        .to_string(),
                    )
                })
                .ok_or_else(no_record)
        } else {
            let a = c.arg(0).unwrap_or_default().to_ascii_uppercase();
            let sweep = Sweep::ALL.into_iter().find(|s| {
                let name = match s {
                    Sweep::Auto => "AUTO",
                    Sweep::Normal => "NORMal",
                    Sweep::Single => "SINGle",
                };
                header_matches(name, &a).is_some()
            });
            sweep.map_or_else(|| Err(bad_value("AUTO, NORMal or SINGle")), |s| send(app, ScopeCmd::TriggerSweep(s)))
        });
    }
    // the closed list of further properties (coupling, probe, acquisition, trigger modes, generator)
    let prop = all_props().into_iter().find(|p| c.matches(&p.scpi()).is_some())?;
    if q {
        return Some(match shared.props.get(&prop) {
            Some(v) => Ok(Some(v.trim().to_string())),
            None => {
                if ready {
                    app.acq.send(ScopeCmd::Refresh(vec![prop]));
                }
                Err(failed("not read from the scope yet; ask again in a moment"))
            }
        });
    }
    let Some(arg) = c.arg(0) else { return Some(Err(missing())) };
    let value = match prop.kind() {
        // the long or the short form of a word (NORMal takes NORM and NORMAL)
        Kind::Choice(list) => {
            let up = arg.to_ascii_uppercase();
            list.iter().find(|w| w.eq_ignore_ascii_case(arg) || header_matches(w, &up).is_some()).map(|w| Value::Word(w.to_string()))
        }
        Kind::Switch => match arg.to_ascii_uppercase().as_str() {
            "ON" | "1" => Some(Value::On(true)),
            "OFF" | "0" => Some(Value::On(false)),
            _ => None,
        },
        Kind::Number(unit) => parse_si(arg, unit).map(Value::Num),
        Kind::Values(_) | Kind::Integer(..) => parse_si(arg, "").map(Value::Num),
    };
    let accepted = value.as_ref().and_then(|v| prop.command(v)).is_some();
    Some(match value {
        Some(v) if accepted => send(app, ScopeCmd::Set(prop, v)),
        _ => Err(bad_value(match prop.kind() {
            Kind::Choice(list) => format!("one of {}", list.join(", ")),
            Kind::Switch => "ON or OFF".to_string(),
            Kind::Values(list) => format!("one of {}", list.iter().map(|v| format!("{v}")).collect::<Vec<_>>().join(", ")),
            Kind::Integer(lo, hi) => format!("a whole number from {lo} to {hi}"),
            Kind::Number(unit) => format!("a number in {unit}"),
        })),
    })
}

// ---------------------------------------------------------------------------------------------
// Measurements of the record on the screen

fn parse_kind(text: &str) -> Option<MeasKind> {
    let up = text.trim().to_ascii_uppercase();
    MeasKind::all().find(|k| header_matches(k.scpi(), &up).is_some() || k.name().eq_ignore_ascii_case(text.trim()))
}

fn parse_source(text: Option<&str>) -> Result<Source, Fail> {
    let Some(t) = text else { return Ok(Source::Ch1) };
    let up = t.trim().to_ascii_uppercase();
    for (pattern, src) in [("CHANnel#", None), ("CH#", None), ("C#", None), ("MATH", Some(Source::Math)), ("M", Some(Source::Math))] {
        if let Some(n) = header_matches(pattern, &up) {
            return match (src, n.first()) {
                (Some(s), _) => Ok(s),
                (None, Some(1)) => Ok(Source::Ch1),
                (None, Some(2)) => Ok(Source::Ch2),
                _ => Err(bad_value("CH1, CH2 or MATH")),
            };
        }
    }
    match up.as_str() {
        "1" => Ok(Source::Ch1),
        "2" => Ok(Source::Ch2),
        _ => Err(bad_value("CH1, CH2 or MATH")),
    }
}

/// The item named by the arguments from `first` on: a kind, then a source (CH1 when left out).
fn item_from(c: &Command, first: usize) -> Result<MeasItem, Fail> {
    let name = c.arg(first).ok_or_else(missing)?;
    let kind = parse_kind(name).ok_or_else(|| bad_value(format!("no measurement called '{name}' (see :MEASure:LIST?)")))?;
    Ok(MeasItem::new(kind, parse_source(c.arg(first + 1))?))
}

fn measure(app: &mut HusbbApp, _ctx: &egui::Context, _shared: &Shared, c: &Command) -> Option<Answer> {
    let q = c.query;
    if !c.header.starts_with("MEAS") {
        return None;
    }
    if c.matches("MEASure:LIST").is_some() && q {
        return Some(Ok(Some(MeasKind::all().map(|k| k.scpi().to_string()).collect::<Vec<_>>().join(","))));
    }
    if c.matches("MEASure:GATE:CURSors").is_some() {
        let cur = &mut app.time.cursors;
        if q {
            let on = cur.mode == CursorMode::Track && cur.t.iter().all(|t| t.is_finite());
            return Some(Ok(Some(if on { format!("{},{}", nr3(Some(cur.t[0]), 6), nr3(Some(cur.t[1]), 6)) } else { format!("{0},{0}", nr3(None, 6)) })));
        }
        let time = |i: usize| -> Result<f64, Fail> {
            let a = c.arg(i).ok_or_else(missing)?;
            parse_si(a, "s").filter(|t| t.is_finite()).ok_or_else(|| bad_value(format!("'{a}' is not a time")))
        };
        return Some(time(0).and_then(|a| Ok((a, time(1)?))).map(|(a, b)| {
            cur.mode = CursorMode::Track;
            cur.t = [a.min(b), a.max(b)];
            None
        }));
    }
    if c.matches("MEASure:GATE").is_some() {
        if q {
            let word = match app.prefs.gate {
                Gate::Record => "RECORD",
                Gate::Screen => "SCREEN",
                Gate::Cursors => "CURSORS",
            };
            return Some(Ok(Some(word.into())));
        }
        let gate = match c.arg(0).map(str::to_ascii_uppercase).as_deref() {
            Some("REC" | "RECORD") => Ok(Gate::Record),
            Some("SCR" | "SCREEN") => Ok(Gate::Screen),
            Some("CURS" | "CURSORS") => Ok(Gate::Cursors),
            Some(_) => Err(bad_value("RECord, SCReen or CURSors expected")),
            None => Err(missing()),
        };
        return Some(gate.map(|g| {
            app.set_gate(g);
            None
        }));
    }
    if c.matches("MEASure:STATistics:MODE").is_some() {
        if q {
            return Some(Ok(Some((if app.prefs.per_cycle { "CYCLE" } else { "RECORD" }).into())));
        }
        let mode = match c.arg(0).map(str::to_ascii_uppercase).as_deref() {
            Some("REC" | "RECORD") => Ok(false),
            Some("CYCL" | "CYCLE") => Ok(true),
            Some(_) => Err(bad_value("RECord or CYCLe expected")),
            None => Err(missing()),
        };
        return Some(mode.map(|on| {
            app.prefs.per_cycle = on;
            None
        }));
    }
    if c.matches("MEASure:STATistics:RESet").is_some() && !q {
        app.pipe.reset_stats();
        session_file::reanalyse(app);
        return Some(Ok(None));
    }
    if c.matches("MEASure:CLEar").is_some() && !q {
        app.prefs.items.clear();
        return Some(Ok(None));
    }
    if c.matches("MEASure:ADD").is_some() && !q {
        return Some(item_from(c, 0).map(|item| {
            if !app.prefs.items.contains(&item) {
                app.prefs.items.push(item);
            }
            None
        }));
    }
    if c.matches("MEASure:TABle").is_some() && q {
        let d = app.displayed();
        let rows: Vec<String> = app
            .prefs
            .items
            .clone()
            .iter()
            .map(|item| {
                let value = d.as_ref().and_then(|d| d.value(item));
                let unit = d.as_ref().map_or(item.kind.unit("V"), |d| d.unit_of(item));
                let st = app.pipe.stats.get(item);
                let stat = |f: fn(&husbb::dsp::Stats) -> f64| nr3(st.filter(|s| s.count > 0).map(f), 6);
                format!(
                    "{},{},{},{},{},{},{},{},{}",
                    item.kind.scpi().to_ascii_uppercase(),
                    item.source.label(),
                    nr3(value, 6),
                    unit,
                    stat(|s| s.mean),
                    stat(|s| s.min),
                    stat(|s| s.max),
                    stat(|s| s.std_dev()),
                    st.map_or(0, |s| s.count)
                )
            })
            .collect();
        return Some(Ok(Some(rows.join(";"))));
    }
    if c.matches("MEASure:STATistics").is_some() && q {
        return Some(item_from(c, 0).and_then(|item| match app.pipe.stats.get(&item) {
            Some(s) if s.count > 0 => {
                Ok(Some(format!("{},{},{},{},{}", nr3(Some(s.mean), 6), nr3(Some(s.min), 6), nr3(Some(s.max), 6), nr3(Some(s.std_dev()), 6), s.count)))
            }
            Some(_) => Ok(Some(format!("{0},{0},{0},{0},0", nr3(None, 6)))),
            None => Err((-221, format!("{} {} is not in the measurement table (:MEASure:ADD)", item.kind.scpi(), item.source.label()))),
        }));
    }
    let unit = c.matches("MEASure:UNIT").is_some();
    if (c.matches("MEASure[:VALue]").is_some() || unit) && q {
        return Some(item_from(c, 0).map(|item| {
            let d = app.displayed();
            if unit { Some(d.as_ref().map_or(item.kind.unit("V"), |d| d.unit_of(&item)).to_string()) } else { Some(nr3(d.as_ref().and_then(|d| d.value(&item)), 6)) }
        }));
    }
    // :MEASure:<kind>? [<source>]
    let node = c.header.split(':').nth(1)?;
    let kind = parse_kind(node)?;
    if !q || c.header.split(':').count() != 2 {
        return Some(Err(undefined()));
    }
    Some(parse_source(c.arg(0)).map(|src| {
        let item = MeasItem::new(kind, src);
        Some(nr3(app.displayed().as_ref().and_then(|d| d.value(&item)), 6))
    }))
}

// ---------------------------------------------------------------------------------------------
// Waveforms and the acquisition count

fn waveform(app: &mut HusbbApp, _ctx: &egui::Context, shared: &Shared, c: &Command) -> Option<Answer> {
    let q = c.query;
    if c.matches("ACQuire:RECords").is_some() && q {
        return Some(Ok(Some(app.pipe.records.to_string())));
    }
    if c.matches("ACQuire:RATE").is_some() && q {
        return Some(Ok(Some(nr3(Some(shared.records_per_s), 3))));
    }
    if !c.header.starts_with("WAV") {
        return None;
    }
    if c.matches("WAVeform:SOURce").is_some() {
        if q {
            return Some(Ok(Some(app.remote.wave_source.label().to_string())));
        }
        return Some(parse_source(Some(c.arg(0).unwrap_or_default())).map(|s| {
            app.remote.wave_source = s;
            None
        }));
    }
    if !q {
        return Some(Err(undefined()));
    }
    let src = match c.arg(0) {
        Some(a) => match parse_source(Some(a)) {
            Ok(s) => s,
            Err(e) => return Some(Err(e)),
        },
        None => app.remote.wave_source,
    };
    let Some(d) = app.displayed() else { return Some(Err(failed("no record yet"))) };
    let trace = d.traces.iter().find(|t| t.source == src);
    let answer = if c.matches("WAVeform:XINCrement").is_some() {
        Ok(Some(nr3(Some(d.dt), 8)))
    } else if c.matches("WAVeform:XORigin").is_some() {
        Ok(Some(nr3(Some(d.t0), 8)))
    } else if c.matches("WAVeform:POINts").is_some() {
        Ok(Some(trace.map_or(0, |t| t.volts.len()).to_string()))
    } else if c.matches("WAVeform:UNIT").is_some() {
        trace.map(|t| Some(t.unit.to_string())).ok_or_else(|| failed(format!("{} is not on", src.label())))
    } else if c.matches("WAVeform:DATA").is_some() {
        trace.map(|t| Some(t.volts.iter().map(|&v| nr3(Some(v), 5)).collect::<Vec<_>>().join(","))).ok_or_else(|| failed(format!("{} is not on", src.label())))
    } else {
        Err(undefined())
    };
    Some(answer)
}

/// The harmonics of a trace, or what they carry of the power: from the fundamental on, separated
/// by commas.
fn harmonics(app: &mut HusbbApp, _ctx: &egui::Context, _shared: &Shared, c: &Command) -> Option<Answer> {
    if !c.header.starts_with("HARM") {
        return None;
    }
    if !c.query {
        return Some(Err(undefined()));
    }
    let power = c.matches("HARMonics:POWer").is_some();
    let src = match c.arg(0).map(|a| parse_source(Some(a))) {
        Some(Ok(s)) => s,
        Some(Err(e)) => return Some(Err(e)),
        None => Source::Ch1,
    };
    let Some(d) = app.displayed() else { return Some(Err(failed("no record yet"))) };
    let d = app.with_harmonics(&d, if power { [true, true, false] } else { Source::ALL.map(|s| s == src) });
    if power {
        let all = d.power_by_order().map(|(.., all)| list(all.iter().map(|o| o.watts)));
        return Some(all.map(Some).ok_or_else(|| failed("the power needs a voltage on one channel and a current on the other, which repeat")));
    }
    let Some((_, h)) = d.harmonics.iter().find(|(s, _)| *s == src) else {
        return Some(Err(failed(format!("{} is not on, or does not repeat in this record", src.label()))));
    };
    let of = |f: &dyn Fn(&husbb::harmonics::Harmonic) -> f64| Some(list(h.lines.iter().map(f)));
    Some(Ok(if c.matches("HARMonics:RMS").is_some() {
        of(&|l| l.rms)
    } else if c.matches("HARMonics:PERCent").is_some() {
        of(&|l| 100.0 * h.share(l))
    } else if c.matches("HARMonics:PHASe").is_some() {
        of(&|l| l.phase)
    } else if c.matches("HARMonics:FUNDamental").is_some() {
        Some(nr3(Some(h.f0), 6))
    } else {
        return Some(Err(undefined()));
    }))
}

fn list(values: impl Iterator<Item = f64>) -> String {
    values.map(|v| nr3(Some(v), 5)).collect::<Vec<_>>().join(",")
}

// ---------------------------------------------------------------------------------------------
// HUSBB itself: hold, view, settings, files

/// A file name from a script: relative ones go to the export folder (if set), and the extension
/// is added when missing.
fn out_path(app: &HusbbApp, c: &Command, ext: &str) -> Result<PathBuf, Fail> {
    let name = c.arg(0).filter(|a| !a.trim().is_empty()).ok_or_else(missing)?;
    let mut p = PathBuf::from(name.trim());
    if p.is_relative()
        && let Some(dir) = &app.prefs.export_dir
    {
        p = dir.join(p);
    }
    if p.extension().is_none() {
        p.set_extension(ext);
    }
    Ok(p)
}

const VIEWS: [(&str, ViewMode); 8] = [
    ("TIME", ViewMode::Time),
    ("SPLit", ViewMode::Split),
    ("FFT", ViewMode::Fft),
    ("XY", ViewMode::Xy),
    ("GRAPhs", ViewMode::Graphs),
    ("BODE", ViewMode::Bode),
    ("EDITor", ViewMode::Editor),
    ("FIGure", ViewMode::Figure),
];

fn husbb_own(app: &mut HusbbApp, ctx: &egui::Context, _shared: &Shared, c: &Command) -> Option<Answer> {
    let q = c.query;
    if c.matches("HOLD").is_some() {
        if q {
            return Some(Ok(Some(flag(app.hold.is_some()))));
        }
        return Some(bool_arg(c).map(|on| {
            if on != app.hold.is_some() {
                app.toggle_hold();
            }
            None
        }));
    }
    if c.matches("DISPlay:VIEW").is_some() {
        if q {
            let name = VIEWS.iter().find(|(_, v)| *v == app.prefs.view).map_or("TIME", |(n, _)| n);
            return Some(Ok(Some(name.to_ascii_uppercase())));
        }
        let a = c.arg(0).unwrap_or_default().to_ascii_uppercase();
        return Some(match VIEWS.iter().find(|(n, _)| header_matches(n, &a).is_some()) {
            Some((_, v)) => {
                app.prefs.view = *v;
                Ok(None)
            }
            None => Err(bad_value("TIME, SPLit, FFT, XY, GRAPhs, BODE or EDITor")),
        });
    }
    if c.matches("HUSBb:SET").is_some() && !q {
        let Some(kv) = c.arg(0) else { return Some(Err(missing())) };
        let before = app.prefs.theme;
        if !super::apply_setup(&mut app.prefs, kv) {
            return Some(Err(bad_value(format!("'{kv}' is not a setting this command changes (see --set in docs/DEVELOPMENT.md)"))));
        }
        if app.prefs.theme != before {
            theme::apply(ctx, app.prefs.theme);
        }
        return Some(Ok(None));
    }
    if !c.header.starts_with("SAVE") || q {
        return None;
    }
    let result = if c.matches("SAVE:CSV").is_some() {
        out_path(app, c, "csv").and_then(|p| {
            let d = app.displayed().ok_or_else(|| failed("no record yet"))?;
            super::write_derived_csv(&p, &d, app.prefs.show, &app.prefs.csv).map_err(|e| failed(format!("{}: {e}", p.display())))
        })
    } else if c.matches("SAVE:IMAGe").is_some() {
        out_path(app, c, "png").map(|p| app.save_png(ctx, p, Some(app.screen_rect), false))
    } else if c.matches("SAVE:SETup").is_some() {
        out_path(app, c, "ron").and_then(|p| setup_file::save(app, &p).map_err(failed))
    } else if c.matches("SAVE:SESSion").is_some() {
        out_path(app, c, husbb::session::EXTENSION).map(|p| session_file::save(app, p))
    } else {
        Err(undefined())
    };
    Some(result.map(|()| None))
}
