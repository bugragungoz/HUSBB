//! Remote control: SCPI-style text commands over TCP, from this computer only.
//!
//! [`Server`] listens on 127.0.0.1, reads newline-terminated program messages from a few clients
//! at a time, splits each into commands ([`Command`]) and hands them to the application one by one
//! as [`Request`]s. The application answers every request, in order; the answers of the queries of
//! one message go back as one line, separated by `;` (IEEE 488.2). A connection whose first line is
//! an HTTP request is closed at once, so a web page open in a browser cannot drive the server.

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// The usual port of SCPI over raw sockets.
pub const DEFAULT_PORT: u16 = 5025;
/// Clients served at once; more are turned away.
pub const MAX_CLIENTS: usize = 4;
/// Longest program message accepted; a longer one closes the connection.
const MAX_LINE: usize = 64 * 1024;
/// How often waiting threads look at the stop flag.
const TICK: Duration = Duration::from_millis(100);

/// One command of a program message: `:MEASure:FREQuency? CH1` has the header `MEASURE:FREQUENCY`
/// (upper case, no leading colon), is a query and has one argument, `CH1`.
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub header: String,
    pub query: bool,
    pub args: Vec<String>,
}

impl Command {
    /// The command in `text`, or `None` for an empty one.
    pub fn parse(text: &str) -> Option<Command> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let (head, rest) = match text.find(char::is_whitespace) {
            Some(i) => (&text[..i], text[i..].trim()),
            None => (text, ""),
        };
        let (head, query) = match head.strip_suffix('?') {
            Some(h) => (h, true),
            None => (head, false),
        };
        let args = if rest.is_empty() { Vec::new() } else { split_outside_quotes(rest, ',').iter().map(|a| unquote(a.trim())).collect() };
        Some(Command { header: head.trim_start_matches(':').to_ascii_uppercase(), query, args })
    }

    /// The numeric suffixes if the header names `pattern` (see [`header_matches`]).
    pub fn matches(&self, pattern: &str) -> Option<Vec<u32>> {
        header_matches(pattern, &self.header)
    }

    pub fn arg(&self, i: usize) -> Option<&str> {
        self.args.get(i).map(String::as_str)
    }

    /// The command as typed (normalised), for messages.
    pub fn text(&self) -> String {
        let mut s = format!(":{}{}", self.header, if self.query { "?" } else { "" });
        if !self.args.is_empty() {
            s.push(' ');
            s.push_str(&self.args.join(","));
        }
        s
    }
}

/// Splits at `sep`, except inside single or double quotes.
fn split_outside_quotes(text: &str, sep: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in text.chars() {
        match quote {
            Some(q) if c == q => {
                quote = None;
                cur.push(c);
            }
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                cur.push(c);
            }
            None if c == sep => parts.push(std::mem::take(&mut cur)),
            None => cur.push(c),
        }
    }
    parts.push(cur);
    parts
}

fn unquote(arg: &str) -> String {
    for q in ['"', '\''] {
        if arg.len() >= 2 && arg.starts_with(q) && arg.ends_with(q) {
            // a doubled quote inside stands for one (IEEE 488.2 strings)
            return arg[1..arg.len() - 1].replace(&format!("{q}{q}"), &q.to_string());
        }
    }
    arg.to_string()
}

/// The commands of a program message (`*IDN?;:MEAS:FREQ? CH1`), as text.
pub fn split_message(line: &str) -> Vec<String> {
    split_outside_quotes(line, ';').into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// Whether `header` (upper case, as in [`Command`]) names the path `pattern`, written as in the
/// SCPI standard: each node in its long form with the short form in capitals (`MEASure` takes
/// `MEAS` and `MEASURE`), `#` for a numeric suffix (`CHANnel#`, 1 when left out), a fixed suffix
/// (`CHANnel1`) and optional nodes in brackets (`SYSTem:ERRor[:NEXT]`). Gives the suffixes.
pub fn header_matches(pattern: &str, header: &str) -> Option<Vec<u32>> {
    let pattern = pattern.trim_start_matches(':').replace("[:", ":[");
    let pat: Vec<(&str, bool)> = pattern
        .split(':')
        .map(|n| match n.strip_prefix('[').and_then(|n| n.strip_suffix(']')) {
            Some(inner) => (inner, true),
            None => (n, false),
        })
        .collect();
    let hdr: Vec<&str> = header.trim_start_matches(':').split(':').collect();
    let mut caps = Vec::new();
    match_nodes(&pat, &hdr, &mut caps).then_some(caps)
}

fn match_nodes(pat: &[(&str, bool)], hdr: &[&str], caps: &mut Vec<u32>) -> bool {
    let Some(&(p, optional)) = pat.first() else { return hdr.is_empty() };
    if let Some(h) = hdr.first()
        && let Some(suffix) = node_matches(p, h)
    {
        let n = caps.len();
        caps.extend(suffix);
        if match_nodes(&pat[1..], &hdr[1..], caps) {
            return true;
        }
        caps.truncate(n);
    }
    optional && match_nodes(&pat[1..], hdr, caps)
}

/// `None` if the node does not match; otherwise the suffix it captured, if the pattern asks for one.
fn node_matches(pat: &str, input: &str) -> Option<Option<u32>> {
    let (pm, psuf) = split_suffix(pat, true);
    let (im, isuf) = split_suffix(input, false);
    let long = pm.to_ascii_uppercase();
    let short: String = pm.chars().take_while(|c| !c.is_ascii_lowercase()).collect();
    if im != long && im != short {
        return None;
    }
    let given: Option<u32> = if isuf.is_empty() { None } else { Some(isuf.parse().ok()?) };
    match psuf {
        "" => given.is_none().then_some(None),
        "#" => Some(Some(given.unwrap_or(1))),
        fixed => (given.unwrap_or(1) == fixed.parse::<u32>().ok()?).then_some(None),
    }
}

/// `CHANnel12` -> (`CHANnel`, `12`); with `hash`, also `CHANnel#` -> (`CHANnel`, `#`).
fn split_suffix(node: &str, hash: bool) -> (&str, &str) {
    if hash && let Some(m) = node.strip_suffix('#') {
        return (m, "#");
    }
    let i = node.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    node.split_at(i)
}

/// A first line that is an HTTP request (`GET / HTTP/1.1`), as a browser would send.
pub fn looks_like_http(line: &str) -> bool {
    let l = line.trim_start();
    const METHODS: [&str; 9] = ["GET ", "POST ", "PUT ", "DELETE ", "HEAD ", "OPTIONS ", "PATCH ", "CONNECT ", "TRACE "];
    l.contains(" HTTP/") || METHODS.iter().any(|m| l.len() >= m.len() && l[..m.len()].eq_ignore_ascii_case(m))
}

/// A command waiting for the application's answer.
#[derive(Debug)]
pub struct Request {
    /// Which connection sent it (numbered from 1).
    pub client: u64,
    pub command: Command,
    reply: Sender<Option<String>>,
}

impl Request {
    /// Answers the command: the text of a query's response, `None` for a command without one (or a
    /// query that failed). Every request must be answered (or dropped) before its client goes on.
    pub fn answer(self, response: Option<String>) {
        let _ = self.reply.send(response);
    }
}

type Notify = Arc<dyn Fn() + Send + Sync>;

/// The listening server; dropping it stops listening and closes the connections.
pub struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
    clients: Arc<AtomicUsize>,
    requests: Receiver<Request>,
    handle: Option<JoinHandle<()>>,
}

impl Server {
    /// Listens on 127.0.0.1:`port` (0: any free port). `notify` is called whenever a request is
    /// waiting or a client came or went (to wake the application).
    pub fn start(port: u16, notify: impl Fn() + Send + Sync + 'static) -> std::io::Result<Server> {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let clients = Arc::new(AtomicUsize::new(0));
        let (tx, requests) = mpsc::channel();
        let notify: Notify = Arc::new(notify);
        let handle = {
            let (stop, clients) = (stop.clone(), clients.clone());
            thread::Builder::new().name("husbb-remote".into()).spawn(move || accept_loop(&listener, &stop, &clients, &tx, &notify))?
        };
        Ok(Server { port, stop, clients, requests, handle: Some(handle) })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Connections open now.
    pub fn clients(&self) -> usize {
        self.clients.load(Ordering::SeqCst)
    }

    /// The next request waiting, if any.
    pub fn next(&self) -> Option<Request> {
        self.requests.try_recv().ok()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn accept_loop(listener: &TcpListener, stop: &Arc<AtomicBool>, clients: &Arc<AtomicUsize>, tx: &Sender<Request>, notify: &Notify) {
    let mut next_id = 1u64;
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((mut stream, addr)) => {
                if !addr.ip().is_loopback() {
                    continue;
                }
                if clients.load(Ordering::SeqCst) >= MAX_CLIENTS {
                    let _ = stream.write_all(b"ERROR: too many clients\n");
                    continue;
                }
                let (id, stop, clients, tx, notify) = (next_id, stop.clone(), clients.clone(), tx.clone(), notify.clone());
                next_id += 1;
                clients.fetch_add(1, Ordering::SeqCst);
                notify();
                let spawned = thread::Builder::new().name(format!("husbb-remote-{id}")).spawn(move || {
                    serve(stream, id, &stop, &tx, &notify);
                    clients.fetch_sub(1, Ordering::SeqCst);
                    notify();
                });
                if spawned.is_err() {
                    log::warn!("remote: no thread for client {id}");
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(40)),
            Err(e) => {
                log::warn!("remote: accept: {e}");
                thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

/// Reads program messages from one client and writes the responses, until it closes.
fn serve(mut stream: TcpStream, id: u64, stop: &AtomicBool, tx: &Sender<Request>, notify: &Notify) {
    // an accepted socket may inherit the listener's non-blocking mode
    if stream.set_nonblocking(false).is_err() || stream.set_read_timeout(Some(TICK)).is_err() {
        return;
    }
    let _ = stream.set_nodelay(true);
    let mut pending: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut first = true;
    loop {
        while let Some(end) = pending.iter().position(|&b| b == b'\n') {
            let raw: Vec<u8> = pending.drain(..=end).collect();
            let line = String::from_utf8_lossy(&raw);
            let line = line.trim_end_matches(['\r', '\n']);
            if std::mem::take(&mut first) && looks_like_http(line) {
                log::warn!("remote: an HTTP request was refused");
                return;
            }
            let mut responses = Vec::new();
            for text in split_message(line) {
                let Some(command) = Command::parse(&text) else { continue };
                let query = command.query;
                let (reply, answer) = mpsc::channel();
                if tx.send(Request { client: id, command, reply }).is_err() {
                    return;
                }
                notify();
                let response = loop {
                    match answer.recv_timeout(TICK) {
                        Ok(r) => break r,
                        Err(RecvTimeoutError::Timeout) if !stop.load(Ordering::SeqCst) => {}
                        Err(_) => return,
                    }
                };
                if query && let Some(r) = response {
                    responses.push(r);
                }
            }
            if !responses.is_empty() {
                let mut out = responses.join(";");
                out.push('\n');
                if stream.write_all(out.as_bytes()).is_err() {
                    return;
                }
            }
        }
        if pending.len() > MAX_LINE || stop.load(Ordering::SeqCst) {
            return;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return,
            Ok(n) => pending.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
            Err(_) => return,
        }
    }
}

/// A number as SCPI writes a real (NR3), with `digits` significant digits; 9.91E+37 (SCPI's
/// "not a number") for a missing or non-finite value.
pub fn nr3(v: Option<f64>, digits: usize) -> String {
    match v {
        Some(x) if x.is_finite() => {
            let s = format!("{:.*E}", digits.saturating_sub(1), x);
            match s.split_once('E') {
                Some((m, e)) => {
                    let e: i32 = e.parse().unwrap_or(0);
                    format!("{m}E{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
                }
                None => s,
            }
        }
        _ => "9.91E+37".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::time::Instant;

    use super::*;

    #[test]
    fn parsing_and_matching() {
        let c = Command::parse(":MEAS:FREQ? CH1").unwrap();
        assert_eq!((c.header.as_str(), c.query, c.args.clone()), ("MEAS:FREQ", true, vec!["CH1".to_string()]));
        assert!(c.matches("MEASure:FREQuency").is_some());
        assert!(c.matches("MEASure:VALue").is_none());
        assert_eq!(Command::parse("  ").map(|c| c.header), None);

        assert_eq!(header_matches("CHANnel#:SCALe", "CHANNEL2:SCAL"), Some(vec![2]));
        assert_eq!(header_matches("CHANnel#:SCALe", "CHAN:SCALE"), Some(vec![1]));
        assert_eq!(header_matches("CHANnel#:SCALe", "CHA2:SCAL"), None);
        assert_eq!(header_matches("SYSTem:ERRor[:NEXT]", "SYST:ERR"), Some(vec![]));
        assert_eq!(header_matches("SYSTem:ERRor[:NEXT]", "SYSTEM:ERROR:NEXT"), Some(vec![]));
        assert_eq!(header_matches("SYSTem:ERRor[:NEXT]", "SYST:ERRO"), None);
        assert_eq!(header_matches(":CHANnel1:COUPling", "CHAN1:COUP"), Some(vec![]));
        assert_eq!(header_matches(":CHANnel1:COUPling", "CHAN:COUP"), Some(vec![]));
        assert_eq!(header_matches(":CHANnel1:COUPling", "CHAN2:COUP"), None);
        assert_eq!(header_matches(":TRIGger:UNDER_Am:SOURce", "TRIG:UNDER_A:SOUR"), Some(vec![]));
        assert_eq!(header_matches("*IDN", "*IDN"), Some(vec![]));
        assert_eq!(header_matches("RUN", "RUNNING"), None);

        let parts = split_message(r#"HUSB:SET "mathf=min(ch1, ch2)";*IDN?; ;:RUN"#);
        assert_eq!(parts.len(), 3);
        let set = Command::parse(&parts[0]).unwrap();
        assert_eq!(set.args, vec!["mathf=min(ch1, ch2)".to_string()]);
        assert_eq!(Command::parse(r#"X "say ""hi""", 'a,b'"#).unwrap().args, vec![r#"say "hi""#.to_string(), "a,b".to_string()]);

        assert!(looks_like_http("GET / HTTP/1.1"));
        assert!(looks_like_http("post /api HTTP/1.0"));
        assert!(looks_like_http("OPTIONS * HTTP/1.1"));
        assert!(!looks_like_http("*IDN?"));
        assert!(!looks_like_http(":MEAS:FREQ? CH1"));

        assert_eq!(nr3(Some(1000.8), 6), "1.00080E+03");
        assert_eq!(nr3(Some(-2.5e-7), 3), "-2.50E-07");
        assert_eq!(nr3(None, 6), "9.91E+37");
        assert_eq!(nr3(Some(f64::NAN), 6), "9.91E+37");
    }

    /// Answers requests on this thread until `until` passes, as the application does.
    fn answer_for(server: &Server, until: Duration) -> Vec<Command> {
        let end = Instant::now() + until;
        let mut seen = Vec::new();
        while Instant::now() < end {
            match server.next() {
                Some(r) => {
                    seen.push(r.command.clone());
                    let resp = r.command.query.then(|| r.command.header.clone());
                    r.answer(resp);
                }
                None => thread::sleep(Duration::from_millis(5)),
            }
        }
        seen
    }

    #[test]
    fn server_round_trip_and_http_refused() {
        let server = Server::start(0, || {}).unwrap();
        let port = server.port();
        let client = thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(b"*IDN?;:MEAS:FREQ? CH1\r\n:RUN\n*OPC?\n").unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut a, mut b) = (String::new(), String::new());
            r.read_line(&mut a).unwrap();
            r.read_line(&mut b).unwrap();
            // a browser's request is not executed and the connection is closed
            let mut web = TcpStream::connect(("127.0.0.1", port)).unwrap();
            web.write_all(b"POST / HTTP/1.1\r\nHost: localhost\r\n\r\n:STOP\n").unwrap();
            let mut rest = Vec::new();
            let n = web.read_to_end(&mut rest).unwrap_or(0);
            (a, b, n)
        });
        let seen = answer_for(&server, Duration::from_millis(900));
        let (a, b, n) = client.join().unwrap();
        assert_eq!(a, "*IDN;MEAS:FREQ\n");
        assert_eq!(b, "*OPC\n");
        assert_eq!(n, 0);
        let headers: Vec<&str> = seen.iter().map(|c| c.header.as_str()).collect();
        assert_eq!(headers, ["*IDN", "MEAS:FREQ", "RUN", "*OPC"]);
        assert!(!headers.contains(&"STOP"));
        drop(server);
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "still listening after the server was dropped");
    }
}
