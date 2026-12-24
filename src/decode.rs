//! Serial protocol decoding on the PC, from the analog records: UART (with baud rate detection),
//! I2C (SDA and SCL on the two channels), SPI (clock and one data line), CAN (one line: CAN_H,
//! CAN_L or a transceiver pin), LIN and 1-Wire.
//!
//! Each channel is turned into logic levels at the middle of its swing with 10 % hysteresis.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Data,
    Address,
    Start,
    Stop,
    Ack,
    Nack,
    /// A protocol field other than data: a length, a sync byte, a CRC or a checksum.
    Field,
    Error,
}

/// A decoded item between two (fractional) sample indices.
#[derive(Debug, Clone, PartialEq)]
pub struct Annotation {
    pub start: f64,
    pub end: f64,
    pub text: String,
    pub kind: Kind,
    /// The byte, for data and address items.
    pub value: Option<u32>,
}

/// Logic levels with hysteresis around the middle of the swing; `None` if the trace is flat.
pub fn digitize(v: &[f64]) -> Option<Vec<bool>> {
    let (lo, hi) = v.iter().filter(|x| x.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &x| (a.min(x), b.max(x)));
    if hi.is_nan() || lo.is_nan() || hi <= lo {
        return None;
    }
    let mid = (lo + hi) / 2.0;
    let h = 0.1 * (hi - lo);
    let mut state = v.first().is_some_and(|&x| x > mid);
    Some(
        v.iter()
            .map(|&x| {
                if x > mid + h {
                    state = true;
                } else if x < mid - h {
                    state = false;
                }
                state
            })
            .collect(),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Parity {
    None,
    Odd,
    Even,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UartCfg {
    /// `None` finds the rate from the shortest pulse.
    pub baud: Option<f64>,
    pub data_bits: u8,
    pub parity: Parity,
    pub stop_bits: u8,
    /// Idle level low (RS-232 levels on the line, or an inverted signal).
    pub inverted: bool,
}

impl Default for UartCfg {
    fn default() -> Self {
        Self { baud: None, data_bits: 8, parity: Parity::None, stop_bits: 1, inverted: false }
    }
}

pub const STANDARD_BAUDS: [f64; 21] = [
    300.0, 600.0, 1200.0, 2400.0, 4800.0, 9600.0, 14400.0, 19200.0, 28800.0, 31250.0, 38400.0, 57600.0, 76800.0, 115200.0, 230400.0, 250000.0, 460800.0, 500000.0,
    921600.0, 1e6, 2e6,
];

/// Baud rate from the shortest run between level changes, snapped to a standard rate when close.
pub fn detect_baud(bits: &[bool], sample_rate: f64) -> Option<f64> {
    let mut runs: Vec<usize> = Vec::new();
    let mut last = 0usize;
    for i in 1..bits.len() {
        if bits[i] != bits[i - 1] {
            if last > 0 {
                runs.push(i - last);
            }
            last = i;
        }
    }
    if runs.len() < 3 {
        return None;
    }
    runs.sort_unstable();
    // the shortest few runs, ignoring single-sample glitches
    let short: Vec<usize> = runs.iter().copied().filter(|&r| r >= 2).take(5).collect();
    let bit = *short.first()? as f64;
    let raw = sample_rate / bit;
    let snapped = STANDARD_BAUDS.iter().copied().min_by(|a, b| (a / raw - 1.0).abs().total_cmp(&(b / raw - 1.0).abs()))?;
    Some(if (snapped / raw - 1.0).abs() < 0.12 { snapped } else { raw })
}

/// Decodes UART frames. Returns the items and the baud rate used.
pub fn uart(v: &[f64], sample_rate: f64, cfg: &UartCfg) -> (Vec<Annotation>, Option<f64>) {
    let Some(mut bits) = digitize(v) else { return (Vec::new(), None) };
    if cfg.inverted {
        bits.iter_mut().for_each(|b| *b = !*b);
    }
    let Some(baud) = cfg.baud.or_else(|| detect_baud(&bits, sample_rate)) else { return (Vec::new(), None) };
    let spb = sample_rate / baud;
    if spb < 2.0 {
        return (Vec::new(), Some(baud));
    }
    let n = bits.len();
    let data_bits = cfg.data_bits.clamp(5, 9) as usize;
    let frame_bits = 1 + data_bits + usize::from(cfg.parity != Parity::None) + cfg.stop_bits.clamp(1, 2) as usize;
    let sample = |pos: f64| -> Option<bool> {
        let i = pos.round();
        (i >= 0.0 && (i as usize) < n).then(|| bits[i as usize])
    };
    let mut out = Vec::new();
    let mut i = 1usize;
    // wait for an idle (high) line before the first start bit
    while i < n && !bits[i] {
        i += 1;
    }
    while i < n {
        // falling edge = start bit
        if bits[i - 1] && !bits[i] {
            let s = i as f64;
            if s + frame_bits as f64 * spb >= n as f64 {
                break;
            }
            if sample(s + 0.5 * spb) != Some(false) {
                i += 1;
                continue; // glitch
            }
            let mut value = 0u32;
            let mut ones = 0;
            for b in 0..data_bits {
                let bit = sample(s + (1.5 + b as f64) * spb).unwrap_or(true);
                if bit {
                    value |= 1 << b;
                    ones += 1;
                }
            }
            let mut pos = 1 + data_bits;
            let mut parity_ok = true;
            if cfg.parity != Parity::None {
                let p = sample(s + (pos as f64 + 0.5) * spb).unwrap_or(true);
                let total = ones + usize::from(p);
                parity_ok = match cfg.parity {
                    Parity::Even => total % 2 == 0,
                    Parity::Odd => total % 2 == 1,
                    Parity::None => true,
                };
                pos += 1;
            }
            let stop_ok = sample(s + (pos as f64 + 0.5) * spb) == Some(true);
            let end = s + frame_bits as f64 * spb;
            let ch = char::from_u32(value).filter(|c| c.is_ascii_graphic() || *c == ' ');
            let mut text = match ch {
                Some(c) => format!("{value:02X} '{c}'"),
                None => format!("{value:02X}"),
            };
            let kind = if !stop_ok {
                text += " framing";
                Kind::Error
            } else if !parity_ok {
                text += " parity";
                Kind::Error
            } else {
                Kind::Data
            };
            out.push(Annotation { start: s, end, text, kind, value: Some(value) });
            // continue after the stop bit
            i = (s + (frame_bits as f64 - 0.5) * spb) as usize;
            while i < n && !bits[i] {
                i += 1;
            }
        }
        i += 1;
    }
    (out, Some(baud))
}

/// Decodes I2C: start, 7-bit address with R/W, data bytes, ACK/NACK, stop.
pub fn i2c(sda: &[f64], scl: &[f64]) -> Vec<Annotation> {
    let (Some(d), Some(c)) = (digitize(sda), digitize(scl)) else { return Vec::new() };
    let n = d.len().min(c.len());
    let mut out = Vec::new();
    let mut in_frame = false;
    let mut bits: Vec<(bool, usize)> = Vec::new();
    let mut first_byte = true;
    let mut byte_start = 0usize;
    for i in 1..n {
        // start / repeated start: SDA falls while SCL is high
        if c[i] && c[i - 1] && d[i - 1] && !d[i] {
            out.push(Annotation { start: i as f64, end: i as f64, text: if in_frame { "Sr".into() } else { "S".into() }, kind: Kind::Start, value: None });
            in_frame = true;
            first_byte = true;
            bits.clear();
            continue;
        }
        // stop: SDA rises while SCL is high
        if c[i] && c[i - 1] && !d[i - 1] && d[i] && in_frame {
            out.push(Annotation { start: i as f64, end: i as f64, text: "P".into(), kind: Kind::Stop, value: None });
            in_frame = false;
            bits.clear();
            continue;
        }
        // data is sampled on the rising edge of SCL
        if in_frame && !c[i - 1] && c[i] {
            if bits.is_empty() {
                byte_start = i;
            }
            bits.push((d[i], i));
            if bits.len() == 9 {
                let value = bits[..8].iter().fold(0u32, |acc, (b, _)| (acc << 1) | u32::from(*b));
                let ack = !bits[8].0;
                let ack_at = bits[8].1 as f64;
                let byte_end = bits[7].1 as f64;
                if first_byte {
                    let rw = if value & 1 == 1 { "R" } else { "W" };
                    out.push(Annotation {
                        start: byte_start as f64,
                        end: byte_end,
                        text: format!("{:02X} {rw}", value >> 1),
                        kind: Kind::Address,
                        value: Some(value >> 1),
                    });
                    first_byte = false;
                } else {
                    out.push(Annotation { start: byte_start as f64, end: byte_end, text: format!("{value:02X}"), kind: Kind::Data, value: Some(value) });
                }
                out.push(Annotation {
                    start: ack_at,
                    end: ack_at,
                    text: if ack { "A".into() } else { "N".into() },
                    kind: if ack { Kind::Ack } else { Kind::Nack },
                    value: None,
                });
                bits.clear();
            }
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpiCfg {
    /// Clock idles high (CPOL = 1).
    pub cpol: bool,
    /// Data is sampled on the second clock edge (CPHA = 1).
    pub cpha: bool,
    pub msb_first: bool,
    pub bits: u8,
}

impl Default for SpiCfg {
    fn default() -> Self {
        Self { cpol: false, cpha: false, msb_first: true, bits: 8 }
    }
}

/// Decodes SPI words from a clock and one data line. Without a chip select, words are framed by
/// pauses in the clock (longer than four clock periods) and counted from there.
pub fn spi(clk: &[f64], data: &[f64], cfg: &SpiCfg) -> Vec<Annotation> {
    let (Some(c), Some(d)) = (digitize(clk), digitize(data)) else { return Vec::new() };
    let n = c.len().min(d.len());
    // sampling edge: rising for modes 0 and 3, falling for 1 and 2
    let sample_on_rising = cfg.cpol == cfg.cpha;
    let edges: Vec<usize> = (1..n).filter(|&i| c[i] != c[i - 1] && c[i] == sample_on_rising).collect();
    if edges.len() < cfg.bits as usize {
        return Vec::new();
    }
    let mut gaps: Vec<usize> = edges.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_unstable();
    let period = gaps[gaps.len() / 2].max(1);
    let bits = cfg.bits.clamp(4, 32) as usize;
    let mut out = Vec::new();
    let mut word: Vec<(bool, usize)> = Vec::new();
    let mut prev: Option<usize> = None;
    for &e in &edges {
        if let Some(p) = prev
            && e - p > 4 * period
        {
            word.clear();
        }
        prev = Some(e);
        word.push((d[e], e));
        if word.len() == bits {
            let ordered: Vec<bool> = if cfg.msb_first { word.iter().map(|w| w.0).collect() } else { word.iter().rev().map(|w| w.0).collect() };
            let value = ordered.iter().fold(0u32, |acc, b| (acc << 1) | u32::from(*b));
            let width = (bits as u32).div_ceil(4) as usize;
            out.push(Annotation {
                start: word[0].1 as f64 - period as f64 / 2.0,
                end: word[bits - 1].1 as f64 + period as f64 / 2.0,
                text: format!("{value:0width$X}"),
                kind: Kind::Data,
                value: Some(value),
            });
            word.clear();
        }
    }
    out
}

/// Length of one bit in samples. Starts from the shortest run between level changes that at least
/// two other runs agree with (so one glitch does not count), takes the mean of the one-bit runs
/// around it (their lengths in whole samples scatter by one or two), then refines that over every
/// run of up to `max_bits` whole bits.
fn bit_length(bits: &[bool], max_bits: f64) -> Option<f64> {
    let edges: Vec<usize> = (1..bits.len()).filter(|&i| bits[i] != bits[i - 1]).collect();
    if edges.len() < 4 {
        return None;
    }
    let mut runs: Vec<f64> = edges.windows(2).map(|w| (w[1] - w[0]) as f64).collect();
    runs.sort_by(f64::total_cmp);
    let near = |r: f64| runs.partition_point(|&q| q < 1.25 * r) - runs.partition_point(|&q| q <= 0.75 * r);
    let mut unit = runs.iter().copied().filter(|&r| r >= 2.0).find(|&r| near(r) >= 3)?;
    for _ in 0..3 {
        let one: Vec<f64> = runs.iter().copied().filter(|&r| (r / unit - 1.0).abs() < 0.3).collect();
        if one.is_empty() {
            break;
        }
        unit = one.iter().sum::<f64>() / one.len() as f64;
    }
    let (mut sum, mut count) = (0.0, 0.0);
    for &r in &runs {
        let k = (r / unit).round();
        if (1.0..=max_bits).contains(&k) && (r / (k * unit) - 1.0).abs() < 0.15 {
            sum += r;
            count += k;
        }
    }
    (count > 0.0).then_some(sum / count)
}

/// `raw` moved to the nearest of `standard` when it is within the relative tolerance `tol`.
fn snap(raw: f64, standard: &[f64], tol: f64) -> f64 {
    standard.iter().copied().min_by(|a, b| (a / raw - 1.0).abs().total_cmp(&(b / raw - 1.0).abs())).filter(|s| (s / raw - 1.0).abs() < tol).unwrap_or(raw)
}

/// The fewest samples per bit CAN and LIN are decoded from.
pub const MIN_SAMPLES_PER_BIT: f64 = 4.0;

/// Bit rates CAN buses run at; a detected rate close to one of them is taken as that rate.
pub const CAN_RATES: [f64; 11] = [10e3, 20e3, 33.333e3, 50e3, 83.333e3, 100e3, 125e3, 250e3, 500e3, 800e3, 1e6];

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CanCfg {
    /// Bit rate in bit/s; `None` finds it from the lengths of the bits (with at least five
    /// samples per bit).
    pub bitrate: Option<f64>,
    /// The dominant level is the high one: CAN_H, or CAN_H - CAN_L. Off for CAN_L and for the
    /// transceiver's RX and TX pins.
    pub dominant_high: bool,
}

/// Reads bits of a nominal length, moving the bit boundary to any edge within half a bit of it.
struct BitClock<'a> {
    /// `true` is recessive.
    bits: &'a [bool],
    /// Samples per bit.
    tb: f64,
    /// Where the next bit starts, in samples.
    t: f64,
}

impl BitClock<'_> {
    /// The next bit's level, start and end; `None` at the end of the record.
    fn next(&mut self) -> Option<(bool, f64, f64)> {
        let n = self.bits.len();
        // an edge between samples k - 1 and k lies at k - 0.5
        let lo = (self.t - 0.5 * self.tb + 0.5).ceil().max(1.0) as usize;
        let hi = ((self.t + 0.5 * self.tb + 0.5).floor().max(0.0) as usize).min(n.saturating_sub(1));
        let mut edge: Option<f64> = None;
        for k in lo..=hi {
            let e = k as f64 - 0.5;
            if self.bits[k] != self.bits[k - 1] && edge.is_none_or(|b| (e - self.t).abs() < (b - self.t).abs()) {
                edge = Some(e);
            }
        }
        if let Some(e) = edge {
            self.t = e;
        }
        let at = (self.t + 0.5 * self.tb).round();
        if at < 0.0 || at as usize >= n {
            return None;
        }
        let start = self.t;
        self.t += self.tb;
        Some((self.bits[at as usize], start, self.t))
    }
}

/// Why a CAN frame stopped being read.
enum CanStop {
    /// The record ended.
    End,
    /// Six equal bits where a stuff bit belonged, at this bit.
    Stuff(f64, f64),
}

/// CAN bits with the stuff bits taken out and the CRC-15 kept up to date.
struct Destuff<'a> {
    clk: BitClock<'a>,
    /// Level and length of the run of equal bits on the line, stuff bits included.
    level: bool,
    run: usize,
    crc: u32,
}

impl Destuff<'_> {
    fn bit(&mut self) -> Result<(bool, f64, f64), CanStop> {
        loop {
            let (b, s, e) = self.clk.next().ok_or(CanStop::End)?;
            let stuff = self.run == 5;
            if b == self.level {
                self.run += 1;
            } else {
                self.level = b;
                self.run = 1;
            }
            if stuff {
                if self.run != 1 {
                    return Err(CanStop::Stuff(s, e));
                }
                continue;
            }
            return Ok((b, s, e));
        }
    }

    /// `k` bits, the first one most significant, with where they start and end.
    fn field(&mut self, k: usize) -> Result<(u32, f64, f64), CanStop> {
        let (mut v, mut start, mut end) = (0u32, 0.0, 0.0);
        for j in 0..k {
            let (b, s, e) = self.bit()?;
            let next = b ^ (self.crc >> 14 & 1 == 1);
            self.crc = (self.crc << 1) & 0x7FFF;
            if next {
                self.crc ^= 0x4599;
            }
            v = (v << 1) | u32::from(b);
            if j == 0 {
                start = s;
            }
            end = e;
        }
        Ok((v, start, end))
    }
}

/// Decodes classic CAN 2.0A and 2.0B frames: identifier (11 or 29 bits), remote flag, length,
/// data, CRC (checked) and acknowledge, with the stuff bits removed. A CAN FD frame is marked and
/// skipped. Returns the items and the bit rate used.
pub fn can(v: &[f64], sample_rate: f64, cfg: &CanCfg) -> (Vec<Annotation>, Option<f64>) {
    let Some(mut bits) = digitize(v) else { return (Vec::new(), None) };
    if cfg.dominant_high {
        bits.iter_mut().for_each(|b| *b = !*b);
    }
    // a run on a CAN bus is at most five bits long, stuff bits see to that
    let Some(rate) = cfg.bitrate.or_else(|| bit_length(&bits, 5.0).map(|b| snap(sample_rate / b, &CAN_RATES, 0.08))) else { return (Vec::new(), None) };
    let tb = sample_rate / rate;
    if tb < MIN_SAMPLES_PER_BIT {
        return (Vec::new(), Some(rate));
    }
    // a frame starts with a dominant bit after at least seven recessive ones (an end of frame),
    // or right after a frame that ended cleanly (three bits of intermission)
    let idle = (7.0 * tb) as usize;
    let mut out = Vec::new();
    let mut recessive = usize::from(bits[0]);
    let mut i = 1;
    while i < bits.len() {
        if bits[i] {
            recessive += 1;
            i += 1;
        } else if recessive >= idle {
            let (end, clean) = can_frame(&bits, i, tb, &mut out);
            i = end.max(i + 1);
            recessive = if clean { idle } else { 0 };
        } else {
            recessive = 0;
            i += 1;
        }
    }
    (out, Some(rate))
}

/// Reads one frame from its start bit at sample `sof`. Returns the sample where it ended and
/// whether it ended with a clean end of frame.
fn can_frame(bits: &[bool], sof: usize, tb: f64, out: &mut Vec<Annotation>) -> (usize, bool) {
    let mut rd = Destuff { clk: BitClock { bits, tb, t: sof as f64 - 0.5 }, level: true, run: 0, crc: 0 };
    match can_fields(&mut rd, out) {
        Ok((end, clean)) => (end.ceil() as usize, clean),
        Err(CanStop::End) => (bits.len(), false),
        Err(CanStop::Stuff(s, e)) => {
            out.push(Annotation { start: s, end: e, text: "stuff error".into(), kind: Kind::Error, value: None });
            (e.ceil() as usize, false)
        }
    }
}

fn can_fields(rd: &mut Destuff, out: &mut Vec<Annotation>) -> Result<(f64, bool), CanStop> {
    let item = |start: f64, end: f64, text: String, kind: Kind| Annotation { start, end, text, kind, value: None };
    let (_, sof, _) = rd.field(1)?;
    out.push(item(sof, sof, "SOF".into(), Kind::Start));
    let (base, id_start, _) = rd.field(11)?;
    let (rtr_or_srr, _, after) = rd.field(1)?;
    let (ide, _, _) = rd.field(1)?;
    let (id, extended, remote, id_end) = if ide == 1 {
        let (low, _, _) = rd.field(18)?;
        let (rtr, _, e) = rd.field(1)?;
        let (fdf, s, _) = rd.field(1)?;
        if fdf == 1 {
            out.push(item(s, s, "CAN FD, not decoded".into(), Kind::Error));
            return Ok((s, false));
        }
        rd.field(1)?; // r0
        ((base << 18) | low, true, rtr == 1, e)
    } else {
        let (fdf, s, _) = rd.field(1)?;
        if fdf == 1 {
            out.push(item(s, s, "CAN FD, not decoded".into(), Kind::Error));
            return Ok((s, false));
        }
        (base, false, rtr_or_srr == 1, after)
    };
    let text = if extended { format!("ID {id:08X}") } else { format!("ID {id:03X}") };
    out.push(Annotation { start: id_start, end: id_end, text: if remote { text + " RTR" } else { text }, kind: Kind::Address, value: Some(id) });
    let (dlc, s, e) = rd.field(4)?;
    out.push(item(s, e, format!("DLC {dlc}"), Kind::Field));
    // a remote frame carries no data; lengths 9 to 15 mean 8 bytes in classic CAN
    for _ in 0..if remote { 0 } else { dlc.min(8) } {
        let (byte, s, e) = rd.field(8)?;
        out.push(Annotation { start: s, end: e, text: format!("{byte:02X}"), kind: Kind::Data, value: Some(byte) });
    }
    let expect = rd.crc;
    let (crc, s, e) = rd.field(15)?;
    out.push(if crc == expect { item(s, e, format!("CRC {crc:04X}"), Kind::Field) } else { item(s, e, format!("CRC {crc:04X}, expected {expect:04X}"), Kind::Error) });
    // a stuff bit can follow the last five equal bits of the CRC; nothing after it is stuffed
    if rd.run == 5 {
        let (b, s, e) = rd.clk.next().ok_or(CanStop::End)?;
        if b == rd.level {
            return Err(CanStop::Stuff(s, e));
        }
    }
    let (delimiter, s, e) = rd.clk.next().ok_or(CanStop::End)?;
    if !delimiter {
        out.push(item(s, e, "CRC delimiter dominant".into(), Kind::Error));
        return Ok((e, false));
    }
    let (ack, s, e) = rd.clk.next().ok_or(CanStop::End)?;
    out.push(if ack { item(s, e, "no ACK".into(), Kind::Nack) } else { item(s, e, "ACK".into(), Kind::Ack) });
    let mut end = e;
    for k in 0..8 {
        // the ACK delimiter, then seven bits of end of frame, all recessive
        let (b, s, e) = rd.clk.next().ok_or(CanStop::End)?;
        if !b {
            out.push(item(s, e, if k == 0 { "ACK delimiter dominant".into() } else { "error frame".into() }, Kind::Error));
            return Ok((e, false));
        }
        end = e;
    }
    out.push(item(end, end, "EOF".into(), Kind::Stop));
    Ok((end, true))
}

/// One 8N1 byte whose start bit begins at sample `s`, at `t` samples per bit: the value (least
/// significant bit first) and whether the stop bit is high. `None` past the end of the record.
fn uart_byte(bits: &[bool], s: f64, t: f64) -> Option<(u32, bool)> {
    let at = |k: f64| -> Option<bool> {
        let i = (s + k * t).round();
        (i >= 0.0 && (i as usize) < bits.len()).then(|| bits[i as usize])
    };
    let mut v = 0;
    for b in 0..8 {
        if at(1.5 + b as f64)? {
            v |= 1 << b;
        }
    }
    Some((v, at(9.5)?))
}

/// The LIN identifier with its two parity bits (the protected identifier).
pub fn lin_pid(id: u32) -> u32 {
    let b = |k: u32| id >> k & 1;
    let p0 = b(0) ^ b(1) ^ b(2) ^ b(4);
    let p1 = 1 ^ (b(1) ^ b(3) ^ b(4) ^ b(5));
    (id & 0x3F) | p0 << 6 | p1 << 7
}

/// The LIN checksum: the inverted eight-bit sum with carry.
pub fn lin_checksum(bytes: impl IntoIterator<Item = u32>) -> u32 {
    let mut sum = 0;
    for b in bytes {
        sum += b & 0xFF;
        if sum > 0xFF {
            sum -= 0xFF;
        }
    }
    !sum & 0xFF
}

/// Decodes LIN frames: break, sync (the bit rate is measured on it), identifier (parity checked),
/// data and checksum (the enhanced and the classic form are both accepted). Returns the items and
/// the bit rate of the last frame.
pub fn lin(v: &[f64], sample_rate: f64) -> (Vec<Annotation>, Option<f64>) {
    let Some(bits) = digitize(v) else { return (Vec::new(), None) };
    let edges: Vec<usize> = (1..bits.len()).filter(|&i| bits[i] != bits[i - 1]).collect();
    let item = |start: f64, end: f64, text: String, kind: Kind, value: Option<u32>| Annotation { start, end, text, kind, value };
    let mut out = Vec::new();
    let mut rate = None;
    let mut k = 0;
    while k + 1 < edges.len() {
        let (fall, rise) = (edges[k], edges[k + 1]);
        if bits[fall] {
            k += 1;
            continue;
        }
        // a break is a long low, then the sync byte 0x55: five falling edges two bits apart
        let falls: Vec<usize> = edges[k + 1..].iter().copied().filter(|&e| !bits[e]).take(5).collect();
        if falls.len() < 5 {
            break;
        }
        let t = (falls[4] - falls[0]) as f64 / 8.0;
        let even = falls.windows(2).all(|w| ((w[1] - w[0]) as f64 / (2.0 * t) - 1.0).abs() < 0.2);
        // 13 bits nominal, from 11 a slave takes it as a break
        if !even || t < MIN_SAMPLES_PER_BIT || ((rise - fall) as f64) < 10.5 * t || ((falls[0] - rise) as f64) > 14.0 * t {
            k += 1;
            continue;
        }
        rate = Some(sample_rate / t);
        out.push(item(fall as f64 - 0.5, rise as f64 - 0.5, "Break".into(), Kind::Start, None));
        // the bytes of the frame, each with where its start bit begins
        let mut bytes: Vec<(u32, f64)> = Vec::new();
        let mut framing = None;
        let mut s = falls[0] as f64 - 0.5;
        let mut end = s;
        while bytes.len() < 11 {
            let Some((b, stop)) = uart_byte(&bits, s, t) else { break };
            if !stop {
                // a low stop bit: the next break if the low goes on, otherwise a framing error
                let low_from = s.ceil() as usize;
                let low = bits[low_from..].iter().take_while(|b| !**b).count() as f64;
                if low < 10.5 * t {
                    framing = Some(item(s, s + 10.0 * t, format!("{b:02X} framing"), Kind::Error, Some(b)));
                    end = s + 10.0 * t;
                }
                break;
            }
            bytes.push((b, s));
            end = s + 10.0 * t;
            // the next start bit, after a gap of at most a few bits
            let from = (s + 9.5 * t).ceil() as usize;
            match edges[edges.partition_point(|&e| e < from)..].iter().find(|&&e| !bits[e]) {
                Some(&e) if (e as f64) < s + 10.0 * t + 14.0 * t => s = e as f64 - 0.5,
                _ => break,
            }
        }
        let span = |j: usize| (bytes[j].1, bytes[j].1 + 10.0 * t);
        if let Some(&(sync, _)) = bytes.first() {
            let (a, b) = span(0);
            out.push(if sync == 0x55 { item(a, b, "Sync".into(), Kind::Field, None) } else { item(a, b, format!("sync {sync:02X}"), Kind::Error, None) });
        }
        if let Some(&(pid, _)) = bytes.get(1) {
            let (a, b) = span(1);
            let id = pid & 0x3F;
            out.push(if lin_pid(id) == pid {
                item(a, b, format!("ID {id:02X}"), Kind::Address, Some(id))
            } else {
                item(a, b, format!("ID {id:02X} parity"), Kind::Error, Some(id))
            });
            if bytes.len() == 2 {
                if framing.is_none() {
                    out.push(item(b, b, "no response".into(), Kind::Nack, None));
                }
            } else if bytes.len() == 3 {
                let (a, b) = span(2);
                out.push(item(a, b, format!("{:02X} short response", bytes[2].0), Kind::Error, Some(bytes[2].0)));
            } else {
                let last = bytes.len() - 1;
                for &(byte, s) in &bytes[2..last] {
                    out.push(item(s, s + 10.0 * t, format!("{byte:02X}"), Kind::Data, Some(byte)));
                }
                let data = bytes[2..last].iter().map(|b| b.0);
                let (sum, (a, b)) = (bytes[last].0, span(last));
                let enhanced = lin_checksum(std::iter::once(pid).chain(data.clone()));
                out.push(if sum == enhanced {
                    item(a, b, format!("CS {sum:02X}"), Kind::Field, None)
                } else if sum == lin_checksum(data) {
                    item(a, b, format!("CS {sum:02X} classic"), Kind::Field, None)
                } else {
                    item(a, b, format!("CS {sum:02X}, expected {enhanced:02X}"), Kind::Error, None)
                });
            }
        }
        // the byte that ended the frame with a framing error, in time order after the rest
        out.extend(framing);
        // carry on after the frame
        k = edges.iter().position(|&e| e as f64 > end).unwrap_or(edges.len());
    }
    (out, rate)
}

// --- 1-Wire ---------------------------------------------------------------------------------

/// Timing of a 1-Wire speed, microseconds.
struct OwSpeed {
    /// Shortest reset low.
    reset: f64,
    /// A slot low for less than this reads as a 1: the master samples the line here.
    sample: f64,
    /// Longest slot low (writing a 0), and the length of a slot.
    max_low: f64,
    slot: f64,
    /// A presence pulse starts at most this long after the reset and lasts at most `presence`.
    presence_wait: f64,
    presence: f64,
}

const OW_STANDARD: OwSpeed = OwSpeed { reset: 380.0, sample: 15.0, max_low: 130.0, slot: 65.0, presence_wait: 75.0, presence: 300.0 };
const OW_OVERDRIVE: OwSpeed = OwSpeed { reset: 40.0, sample: 2.0, max_low: 17.0, slot: 9.0, presence_wait: 10.0, presence: 30.0 };

/// The Dallas/Maxim CRC-8 (x^8 + x^5 + x^4 + 1) of ROM codes and scratchpads: 0 over the bytes
/// with their CRC.
pub fn crc8_maxim(bytes: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in bytes {
        let mut x = b;
        for _ in 0..8 {
            let mix = (crc ^ x) & 1;
            crc >>= 1;
            if mix != 0 {
                crc ^= 0x8C;
            }
            x >>= 1;
        }
    }
    crc
}

fn ow_rom_command(cmd: u8) -> Option<&'static str> {
    Some(match cmd {
        0x33 => "Read ROM",
        0x55 => "Match ROM",
        0xCC => "Skip ROM",
        0xF0 => "Search ROM",
        0xEC => "Alarm search",
        0x3C => "Overdrive skip ROM",
        0x69 => "Overdrive match ROM",
        0xA5 => "Resume",
        _ => return None,
    })
}

/// Function commands of the DS18B20 family of thermometers, the most common 1-Wire parts.
fn ow_function(cmd: u8) -> Option<&'static str> {
    Some(match cmd {
        0x44 => "Convert T",
        0xBE => "Read scratchpad",
        0x4E => "Write scratchpad",
        0x48 => "Copy scratchpad",
        0xB8 => "Recall E2",
        0xB4 => "Read power supply",
        _ => return None,
    })
}

/// A 64-bit ROM code as printed on parts: family, serial number (most significant byte first).
fn ow_rom_text(rom: &[u8]) -> String {
    let serial: String = rom[1..7].iter().rev().map(|b| format!("{b:02X}")).collect();
    format!("{:02X}-{serial}", rom[0])
}

/// What one transaction, from a presence pulse to the next reset, is in.
#[derive(Debug, Clone, Copy, PartialEq)]
enum OwPhase {
    Rom,
    /// The 64 bits of a ROM code after Read or Match ROM.
    RomCode,
    /// The 64 triplets of a search.
    Search,
    Function,
    Data,
}

/// The bits of one 1-Wire transaction, turned into annotations as they complete.
struct OwFrame {
    phase: OwPhase,
    /// Bits not yet part of an item: value, slot start and end (sample indices).
    bits: Vec<(bool, f64, f64)>,
    family: Option<u8>,
    function: Option<u8>,
    data: Vec<(u8, f64, f64)>,
    /// The ROM command asked for overdrive speed from the next slot.
    to_overdrive: bool,
}

impl OwFrame {
    fn new() -> Self {
        Self { phase: OwPhase::Rom, bits: Vec::new(), family: None, function: None, data: Vec::new(), to_overdrive: false }
    }

    fn byte(bits: &[(bool, f64, f64)]) -> u8 {
        bits.iter().enumerate().fold(0u8, |b, (i, (bit, _, _))| if *bit { b | (1 << i) } else { b })
    }

    fn bit(&mut self, bit: bool, start: f64, end: f64, out: &mut Vec<Annotation>) {
        self.bits.push((bit, start, end));
        let item = |start: f64, end: f64, text: String, kind: Kind, value: Option<u32>| Annotation { start, end, text, kind, value };
        let span = |bits: &[(bool, f64, f64)]| (bits[0].1, bits[bits.len() - 1].2);
        match self.phase {
            OwPhase::Rom if self.bits.len() == 8 => {
                let cmd = Self::byte(&self.bits);
                let (a, b) = span(&self.bits);
                self.bits.clear();
                match ow_rom_command(cmd) {
                    Some(name) => out.push(item(a, b, name.into(), Kind::Field, Some(cmd as u32))),
                    None => out.push(item(a, b, format!("ROM cmd {cmd:02X}?"), Kind::Error, Some(cmd as u32))),
                }
                self.to_overdrive = matches!(cmd, 0x3C | 0x69);
                self.phase = match cmd {
                    0x33 | 0x55 | 0x69 => OwPhase::RomCode,
                    0xF0 | 0xEC => OwPhase::Search,
                    0xCC | 0x3C | 0xA5 => OwPhase::Function,
                    _ => OwPhase::Data,
                };
            }
            OwPhase::RomCode if self.bits.len() == 64 => {
                let rom: Vec<u8> = self.bits.chunks(8).map(Self::byte).collect();
                let (a, b) = span(&self.bits);
                self.bits.clear();
                self.rom(&rom, a, b, "ROM", out);
            }
            OwPhase::Search if self.bits.len() == 192 => {
                let (a, b) = span(&self.bits);
                // each triplet: the bit, its complement (both read), the direction written
                let triplets: Vec<[bool; 3]> = self.bits.chunks(3).map(|t| [t[0].0, t[1].0, t[2].0]).collect();
                self.bits.clear();
                if triplets.iter().any(|t| t[0] && t[1]) {
                    out.push(item(a, b, "Search: no device".into(), Kind::Nack, None));
                    self.phase = OwPhase::Data;
                } else {
                    let dirs: Vec<(bool, f64, f64)> = triplets.iter().map(|t| (t[2], 0.0, 0.0)).collect();
                    let rom: Vec<u8> = dirs.chunks(8).map(Self::byte).collect();
                    self.rom(&rom, a, b, "Found", out);
                }
            }
            OwPhase::Function if self.bits.len() == 8 => {
                let cmd = Self::byte(&self.bits);
                let (a, b) = span(&self.bits);
                self.bits.clear();
                let text = ow_function(cmd).map_or_else(|| format!("Cmd {cmd:02X}"), str::to_string);
                out.push(item(a, b, text, Kind::Field, Some(cmd as u32)));
                self.function = Some(cmd);
                self.phase = OwPhase::Data;
            }
            OwPhase::Data if self.bits.len() == 8 && !matches!(self.function, Some(0x44 | 0x48 | 0xB4)) => {
                let (a, b) = span(&self.bits);
                self.data.push((Self::byte(&self.bits), a, b));
                self.bits.clear();
            }
            _ => {}
        }
    }

    /// A ROM code, read or matched (`what`), with its CRC checked.
    fn rom(&mut self, rom: &[u8], a: f64, b: f64, what: &str, out: &mut Vec<Annotation>) {
        let ok = crc8_maxim(rom) == 0;
        let text = format!("{what} {}{}", ow_rom_text(rom), if ok { "" } else { " CRC error" });
        out.push(Annotation { start: a, end: b, text, kind: if ok { Kind::Address } else { Kind::Error }, value: Some(rom[0] as u32) });
        self.family = Some(rom[0]);
        self.phase = OwPhase::Function;
    }

    /// The end of the transaction: the data bytes (a thermometer's scratchpad as a temperature),
    /// status slots and bits left over.
    fn finish(mut self, out: &mut Vec<Annotation>) {
        let item = |start: f64, end: f64, text: String, kind: Kind, value: Option<u32>| Annotation { start, end, text, kind, value };
        if self.phase == OwPhase::Data && matches!(self.function, Some(0x44 | 0x48 | 0xB4)) && !self.bits.is_empty() {
            // read slots: the part answers 0 while busy, 1 when done; power supply 0 = parasite
            let (a, b) = (self.bits[0].1, self.bits[self.bits.len() - 1].2);
            let last = self.bits[self.bits.len() - 1].0;
            let text = match self.function {
                Some(0xB4) => (if self.bits[0].0 { "external power" } else { "parasite power" }).to_string(),
                _ => format!("{} {}", self.bits.len(), if last { "slots, done" } else { "slots, busy" }),
            };
            out.push(item(a, b, text, Kind::Field, None));
            self.bits.clear();
        }
        let scratchpad = self.function == Some(0xBE);
        let mut k = 0;
        if scratchpad && self.data.len() >= 2 {
            let raw = i16::from_le_bytes([self.data[0].0, self.data[1].0]) as f64;
            // DS18S20 (family 10): 0.5 °C steps; DS18B20 and DS1822: 1/16 °C
            let celsius = if self.family == Some(0x10) { raw / 2.0 } else { raw / 16.0 };
            out.push(item(self.data[0].1, self.data[1].2, format!("{celsius} °C"), Kind::Data, Some(raw as i32 as u32)));
            k = 2;
        }
        for (i, &(byte, a, b)) in self.data.iter().enumerate().skip(k) {
            if scratchpad && i == 8 {
                let bytes: Vec<u8> = self.data[..9].iter().map(|d| d.0).collect();
                let ok = crc8_maxim(&bytes) == 0;
                out.push(item(a, b, format!("CRC {byte:02X}{}", if ok { "" } else { " error" }), if ok { Kind::Field } else { Kind::Error }, Some(byte as u32)));
            } else {
                out.push(item(a, b, format!("{byte:02X}"), Kind::Data, Some(byte as u32)));
            }
        }
        if !self.bits.is_empty() {
            let (a, b) = (self.bits[0].1, self.bits[self.bits.len() - 1].2);
            out.push(item(a, b, format!("{} bits", self.bits.len()), Kind::Error, None));
        }
    }
}

/// 1-Wire on one line: resets, presence pulses, ROM commands and codes (CRC checked), searches,
/// function commands and data; a thermometer's scratchpad is shown as a temperature. Standard
/// speed, and overdrive after an overdrive ROM command until the next standard reset.
pub fn onewire(v: &[f64], sample_rate: f64) -> Vec<Annotation> {
    let Some(bits) = digitize(v) else { return Vec::new() };
    let us = |samples: f64| samples / sample_rate * 1e6;
    // the low pulses: from the falling edge to the rising one; one cut by the record's start or
    // end is left out
    let mut lows: Vec<(usize, usize)> = Vec::new();
    let mut fall = None;
    for i in 1..bits.len() {
        match (bits[i - 1], bits[i]) {
            (true, false) => fall = Some(i),
            (false, true) => {
                if let Some(f) = fall.take() {
                    lows.push((f, i));
                }
            }
            _ => {}
        }
    }
    let item = |start: f64, end: f64, text: String, kind: Kind| Annotation { start, end, text, kind, value: None };
    let mut out = Vec::new();
    let mut speed = &OW_STANDARD;
    let mut frame: Option<OwFrame> = None;
    // the end of the last reset, while its presence pulse is awaited
    let mut presence_from: Option<usize> = None;
    for (k, &(f, r)) in lows.iter().enumerate() {
        let (start, end) = (f as f64 - 0.5, r as f64 - 0.5);
        let low = us((r - f) as f64);
        let reset = low >= OW_STANDARD.reset || (std::ptr::eq(speed, &OW_OVERDRIVE) && low >= OW_OVERDRIVE.reset);
        if reset {
            if let Some(fr) = frame.take() {
                fr.finish(&mut out);
            }
            if low >= OW_STANDARD.reset {
                speed = &OW_STANDARD;
            }
            let od = if std::ptr::eq(speed, &OW_OVERDRIVE) { " (overdrive)" } else { "" };
            out.push(item(start, end, format!("Reset{od}"), Kind::Start));
            presence_from = Some(r);
            continue;
        }
        if let Some(from) = presence_from.take() {
            if us((f - from) as f64) <= speed.presence_wait && low <= speed.presence {
                out.push(item(start, end, "Presence".into(), Kind::Ack));
                frame = Some(OwFrame::new());
                continue;
            }
            out.push(item(from as f64 - 0.5, from as f64 - 0.5 + speed.presence_wait * sample_rate * 1e-6, "No presence".into(), Kind::Nack));
            frame = Some(OwFrame::new());
        }
        if low > speed.max_low {
            out.push(item(start, end, format!("low {:.0} µs", low), Kind::Error));
            continue;
        }
        // the slot lasts until the next one starts, at most its nominal length
        let slot = speed.slot * sample_rate * 1e-6;
        let next = lows.get(k + 1).map_or(f64::INFINITY, |n| n.0 as f64 - 0.5);
        let slot_end = (start + slot).max(end).min(next);
        // slots before the first reset of the record belong to a transaction that began earlier
        let Some(fr) = frame.as_mut() else { continue };
        fr.bit(low < speed.sample, start, slot_end, &mut out);
        if fr.to_overdrive {
            fr.to_overdrive = false;
            speed = &OW_OVERDRIVE;
        }
    }
    if let Some(fr) = frame.take() {
        fr.finish(&mut out);
    }
    // a last reset with no answer while the record went on long enough for one
    if let Some(from) = presence_from
        && us((bits.len() - from) as f64) > speed.presence_wait + speed.presence
    {
        out.push(item(from as f64 - 0.5, from as f64 - 0.5 + speed.presence_wait * sample_rate * 1e-6, "No presence".into(), Kind::Nack));
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1-Wire line at 2 MSa/s from (low µs, high µs) parts, 3.3 V idle.
    fn ow_wave(parts: &[(f64, f64)]) -> Vec<f64> {
        let rate = 2e6;
        let mut v = vec![3.3; 200];
        for &(low, high) in parts {
            v.extend(std::iter::repeat_n(0.0, (low * rate * 1e-6) as usize));
            v.extend(std::iter::repeat_n(3.3, (high * rate * 1e-6) as usize));
        }
        v.extend(std::iter::repeat_n(3.3, 200));
        v
    }

    /// Reset and presence, standard speed.
    fn ow_reset() -> Vec<(f64, f64)> {
        vec![(500.0, 30.0), (120.0, 330.0)]
    }

    /// Slots writing (or a device answering) `bytes`, least significant bit first.
    fn ow_bytes(bytes: &[u8]) -> Vec<(f64, f64)> {
        bytes.iter().flat_map(|b| (0..8).map(move |i| if b >> i & 1 == 1 { (6.0, 64.0) } else { (60.0, 10.0) })).collect()
    }

    fn texts(items: &[Annotation]) -> Vec<String> {
        items.iter().map(|a| a.text.clone()).collect()
    }

    #[test]
    fn crc8_of_the_maxim_example_rom() {
        // the ROM code of Maxim's application note 27
        assert_eq!(crc8_maxim(&[0x02, 0x1C, 0xB8, 0x01, 0x00, 0x00, 0x00]), 0xA2);
        assert_eq!(crc8_maxim(&[0x02, 0x1C, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xA2]), 0);
    }

    #[test]
    fn onewire_reads_a_thermometer() {
        let mut pad = vec![0x91, 0x01, 0x4B, 0x46, 0x7F, 0xFF, 0x0F, 0x10];
        pad.push(crc8_maxim(&pad));
        let mut parts = ow_reset();
        parts.extend(ow_bytes(&[0xCC, 0x44]));
        // busy, busy, done
        parts.extend([(30.0, 40.0), (30.0, 40.0), (6.0, 64.0)]);
        parts.extend(ow_reset());
        parts.extend(ow_bytes(&[0xCC, 0xBE]));
        parts.extend(ow_bytes(&pad));
        let items = onewire(&ow_wave(&parts), 2e6);
        let t = texts(&items);
        assert_eq!(&t[..5], ["Reset", "Presence", "Skip ROM", "Convert T", "3 slots, done"], "{t:?}");
        assert_eq!(&t[5..10], ["Reset", "Presence", "Skip ROM", "Read scratchpad", "25.0625 °C"], "{t:?}");
        assert_eq!(&t[10..16], ["4B", "46", "7F", "FF", "0F", "10"], "{t:?}");
        assert_eq!(t[16], format!("CRC {:02X}", pad[8]));
        assert_eq!(items[16].kind, Kind::Field);
        assert_eq!(items.len(), 17);
        // a wrong CRC is flagged
        let n = parts.len();
        parts[n - 1] = if parts[n - 1].0 < 15.0 { (60.0, 10.0) } else { (6.0, 64.0) };
        let items = onewire(&ow_wave(&parts), 2e6);
        assert_eq!(items.last().map(|a| a.kind), Some(Kind::Error), "{:?}", texts(&items));
    }

    #[test]
    fn onewire_rom_codes_search_and_missing_devices() {
        let rom = [0x02u8, 0x1C, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xA2];
        let mut parts = ow_reset();
        parts.extend(ow_bytes(&[0x33]));
        parts.extend(ow_bytes(&rom));
        // a search that finds the same part: each bit, its complement, then the bit written
        parts.extend(ow_reset());
        parts.extend(ow_bytes(&[0xF0]));
        for b in rom {
            for i in 0..8 {
                let bit = b >> i & 1 == 1;
                for v in [bit, !bit, bit] {
                    parts.push(if v { (6.0, 64.0) } else { (30.0, 40.0) });
                }
            }
        }
        // nobody answers
        parts.extend([(500.0, 500.0)]);
        let items = onewire(&ow_wave(&parts), 2e6);
        let t = texts(&items);
        assert_eq!(t, ["Reset", "Presence", "Read ROM", "ROM 02-00000001B81C", "Reset", "Presence", "Search ROM", "Found 02-00000001B81C", "Reset", "No presence"]);
        assert_eq!(items[3].kind, Kind::Address);
        assert_eq!(items[9].kind, Kind::Nack);
        // a ROM code with a broken CRC
        let mut parts = ow_reset();
        parts.extend(ow_bytes(&[0x55]));
        parts.extend(ow_bytes(&[0x02, 0x1C, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xA3]));
        let items = onewire(&ow_wave(&parts), 2e6);
        assert_eq!(items[3].text, "ROM 02-00000001B81C CRC error");
        assert_eq!(items[3].kind, Kind::Error);
    }

    #[test]
    fn onewire_follows_overdrive() {
        // overdrive skip ROM at standard speed, then a reset and bytes at overdrive speed
        let mut parts = ow_reset();
        parts.extend(ow_bytes(&[0x3C]));
        parts.extend([(70.0, 4.0), (16.0, 40.0)]);
        let od = |b: u8| (0..8).map(move |i| if b >> i & 1 == 1 { (1.0, 9.0) } else { (8.0, 2.0) });
        parts.extend(od(0xCC).chain(od(0x44)));
        let items = onewire(&ow_wave(&parts), 2e6);
        assert_eq!(texts(&items), ["Reset", "Presence", "Overdrive skip ROM", "Reset (overdrive)", "Presence", "Skip ROM", "Convert T"]);
    }

    fn uart_wave(bytes: &[u8], baud: f64, rate: f64, idle: usize) -> Vec<f64> {
        let spb = rate / baud;
        let mut levels = vec![true; idle];
        for &b in bytes {
            let mut frame = vec![false];
            frame.extend((0..8).map(|k| b >> k & 1 == 1));
            frame.push(true);
            for bit in frame {
                let start = levels.len();
                let len = ((start as f64 / spb).round() * spb + spb).round() as usize - start;
                levels.extend(std::iter::repeat_n(bit, len.max(1)));
            }
            levels.extend(std::iter::repeat_n(true, (spb * 2.0) as usize));
        }
        levels.extend(std::iter::repeat_n(true, idle));
        levels.into_iter().map(|b| if b { 3.3 } else { 0.0 }).collect()
    }

    #[test]
    fn uart_with_auto_baud() {
        let v = uart_wave(b"Hi!", 115200.0, 1.25e6, 40);
        let (items, baud) = uart(&v, 1.25e6, &UartCfg::default());
        assert_eq!(baud, Some(115200.0));
        let bytes: Vec<u32> = items.iter().filter_map(|a| a.value).collect();
        assert_eq!(bytes, vec![b'H' as u32, b'i' as u32, b'!' as u32], "{items:?}");
        assert!(items.iter().all(|a| a.kind == Kind::Data));
    }

    #[test]
    fn i2c_address_and_data() {
        // write 0x5A to address 0x3C: S, 0x78 (0x3C<<1|0), A, 0x5A, A, P
        let mut scl = Vec::new();
        let mut sda = Vec::new();
        let mut push = |c: bool, d: bool, n: usize| {
            for _ in 0..n {
                scl.push(if c { 1.0 } else { 0.0 });
                sda.push(if d { 1.0 } else { 0.0 });
            }
        };
        push(true, true, 10);
        push(true, false, 5); // start
        for byte in [0x78u8, 0x5A] {
            for k in (0..8).rev() {
                let b = byte >> k & 1 == 1;
                push(false, b, 5);
                push(true, b, 5);
            }
            push(false, false, 5);
            push(true, false, 5); // ack
        }
        push(false, false, 5);
        push(true, false, 5);
        push(true, true, 10); // stop
        let items = i2c(&sda, &scl);
        let texts: Vec<&str> = items.iter().map(|a| a.text.as_str()).collect();
        assert_eq!(texts, vec!["S", "3C W", "A", "5A", "A", "P"], "{items:?}");
    }

    #[test]
    fn spi_mode0() {
        let mut clk = Vec::new();
        let mut dat = Vec::new();
        for _ in 0..20 {
            clk.push(0.0);
            dat.push(0.0);
        }
        for byte in [0xA5u8, 0x3C] {
            for k in (0..8).rev() {
                let b = if byte >> k & 1 == 1 { 1.0 } else { 0.0 };
                for _ in 0..4 {
                    clk.push(0.0);
                    dat.push(b);
                }
                for _ in 0..4 {
                    clk.push(1.0);
                    dat.push(b);
                }
            }
        }
        for _ in 0..20 {
            clk.push(0.0);
            dat.push(0.0);
        }
        let items = spi(&clk, &dat, &SpiCfg::default());
        let values: Vec<u32> = items.iter().filter_map(|a| a.value).collect();
        assert_eq!(values, vec![0xA5, 0x3C]);
    }

    /// Levels at `spb` samples per bit (`true` = `hi`), with edges of about two samples and a
    /// little noise.
    fn render(levels: &[bool], spb: f64, lo: f64, hi: f64) -> Vec<f64> {
        let n = (levels.len() as f64 * spb) as usize;
        let mut y = if levels[0] { hi } else { lo };
        let mut seed = 0x1234_5678u32;
        (0..n)
            .map(|i| {
                let target = if levels[((i as f64 / spb) as usize).min(levels.len() - 1)] { hi } else { lo };
                y += 0.6 * (target - y);
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                y + (seed as f64 / u32::MAX as f64 - 0.5) * 0.04 * (hi - lo)
            })
            .collect()
    }

    /// A classic CAN frame as it is on the bus, stuff bits included, up to the end of the
    /// intermission; `true` is recessive. The CRC is worked out by long division.
    fn can_bits(id: u32, extended: bool, remote: bool, data: &[u8], ack: bool, corrupt_crc: bool) -> Vec<bool> {
        let push = |b: &mut Vec<bool>, v: u32, n: usize| b.extend((0..n).rev().map(|k| v >> k & 1 == 1));
        let mut b = vec![false];
        if extended {
            push(&mut b, id >> 18, 11);
            b.extend([true, true]); // SRR, IDE
            push(&mut b, id & 0x3FFFF, 18);
            b.extend([remote, false, false]); // RTR, r1, r0
        } else {
            push(&mut b, id, 11);
            b.extend([remote, false, false]); // RTR, IDE, r0
        }
        push(&mut b, data.len() as u32, 4);
        if !remote {
            for &d in data {
                push(&mut b, u32::from(d), 8);
            }
        }
        let mut rem = 0u32;
        for bit in b.iter().copied().chain(std::iter::repeat_n(false, 15)) {
            rem = (rem << 1) | u32::from(bit);
            if rem & 0x8000 != 0 {
                rem ^= 0xC599;
            }
        }
        push(&mut b, if corrupt_crc { rem ^ 1 } else { rem }, 15);
        let mut line = Vec::new();
        let (mut level, mut run) = (true, 0);
        for bit in b {
            line.push(bit);
            if bit == level {
                run += 1;
            } else {
                (level, run) = (bit, 1);
            }
            if run == 5 {
                line.push(!level);
                (level, run) = (!level, 1);
            }
        }
        line.extend([true, !ack]); // CRC delimiter, ACK slot
        line.extend([true; 11]); // ACK delimiter, end of frame, intermission
        line
    }

    #[test]
    fn can_frames_back_to_back() {
        let mut line = vec![true; 20];
        line.extend(can_bits(0x123, false, false, &[0x11, 0x22], true, false));
        line.extend(can_bits(0x18DA_F110, true, false, &[0xDE, 0xAD, 0xBE, 0xEF, 0, 0, 0, 0], true, false));
        line.extend(can_bits(0x7FF, false, true, &[0, 0], false, false));
        line.extend([true; 20]);
        // CAN_H (dominant high), sent 1 % slow: only re-synchronising on the edges keeps the bits
        let dominant: Vec<bool> = line.iter().map(|b| !b).collect();
        let v = render(&dominant, 8.08, 2.5, 3.5);
        let (items, rate) = can(&v, 2e6, &CanCfg { bitrate: None, dominant_high: true });
        assert_eq!(rate, Some(250e3));
        let texts: Vec<&str> = items.iter().map(|a| if a.text.starts_with("CRC ") && a.kind == Kind::Field { "CRC" } else { a.text.as_str() }).collect();
        let expected = [
            &["SOF", "ID 123", "DLC 2", "11", "22", "CRC", "ACK", "EOF"][..],
            &["SOF", "ID 18DAF110", "DLC 8", "DE", "AD", "BE", "EF", "00", "00", "00", "00", "CRC", "ACK", "EOF"],
            &["SOF", "ID 7FF RTR", "DLC 2", "CRC", "no ACK", "EOF"],
        ]
        .concat();
        assert_eq!(texts, expected, "{items:?}");
        // the CRC of the first frame, worked out independently
        assert!(items.iter().any(|a| a.text == "CRC 04B7"), "{items:?}");
        let ids: Vec<u32> = items.iter().filter(|a| a.kind == Kind::Address).filter_map(|a| a.value).collect();
        assert_eq!(ids, vec![0x123, 0x18DA_F110, 0x7FF]);
    }

    #[test]
    fn can_from_coarse_to_fine_sampling() {
        let mut line = vec![true; 20];
        line.extend(can_bits(0x2A5, false, false, &[0x00, 0xFF, 0x55, 0xAA, 0x0F], true, false));
        line.extend([true; 20]);
        for spb in [4.0, 4.4, 5.0, 5.3, 8.0, 12.5, 25.0, 49.7] {
            let v = render(&line, spb * 1.005, 0.0, 3.3);
            // the rate is found from five samples per bit; below that it has to be given
            let bitrate = (spb < 5.0).then_some(250e3);
            let (items, rate) = can(&v, 250e3 * spb, &CanCfg { bitrate, dominant_high: false });
            assert_eq!(rate, Some(250e3), "{spb} samples per bit");
            let data: Vec<u32> = items.iter().filter(|a| a.kind == Kind::Data).filter_map(|a| a.value).collect();
            assert_eq!(data, vec![0x00, 0xFF, 0x55, 0xAA, 0x0F], "{spb} samples per bit: {items:?}");
            assert!(items.iter().all(|a| a.kind != Kind::Error), "{spb} samples per bit: {items:?}");
        }
    }

    #[test]
    fn can_errors() {
        let mut line = vec![true; 20];
        line.extend(can_bits(0x0F0, false, false, &[0xA5], true, true));
        // six dominant bits in the middle of a frame: an error flag, so a stuff error
        let mut bad = can_bits(0x555, false, false, &[0x12, 0x34], true, false);
        bad.splice(20..20, [false; 6]);
        line.extend(bad);
        line.extend([true; 20]);
        let v = render(&line, 8.0, 0.0, 3.3);
        let (items, _) = can(&v, 2e6, &CanCfg { bitrate: Some(250e3), dominant_high: false });
        let errors: Vec<&str> = items.iter().filter(|a| a.kind == Kind::Error).map(|a| a.text.as_str()).collect();
        assert_eq!(errors.len(), 2, "{items:?}");
        assert!(errors[0].starts_with("CRC ") && errors[0].contains("expected"), "{errors:?}");
        assert_eq!(errors[1], "stuff error");
    }

    /// A LIN frame (`true` = recessive): break, delimiter, sync and protected identifier, then
    /// the data and the checksum after a response space; no response without a checksum.
    fn lin_bits(pid: u32, data: &[u8], checksum: Option<u32>) -> Vec<bool> {
        let byte = |l: &mut Vec<bool>, b: u32| {
            l.push(false);
            l.extend((0..8).map(|k| b >> k & 1 == 1));
            l.push(true);
        };
        let mut l = vec![false; 13];
        l.push(true);
        byte(&mut l, 0x55);
        byte(&mut l, pid);
        if let Some(sum) = checksum {
            l.extend([true; 2]);
            for &d in data {
                byte(&mut l, u32::from(d));
                l.push(true);
            }
            byte(&mut l, sum);
        }
        l.extend([true; 6]);
        l
    }

    #[test]
    fn lin_frames() {
        // protected identifiers from the LIN specification's table
        assert_eq!([lin_pid(0x00), lin_pid(0x01), lin_pid(0x10), lin_pid(0x3C), lin_pid(0x3D)], [0x80, 0xC1, 0x50, 0x3C, 0x7D]);
        // the specification's example of a classic checksum
        assert_eq!(lin_checksum([0x4A, 0x55, 0x93, 0xE5]), 0xE6);
        let mut line = vec![true; 10];
        line.extend(lin_bits(0x50, &[0x01, 0x02, 0xFF], Some(0xAC))); // enhanced
        line.extend(lin_bits(0x3C, &[0x4A, 0x55, 0x93, 0xE5], Some(0xE6))); // classic
        line.extend(lin_bits(0xC1, &[], None));
        // a response byte 0x52 whose stop bit is low: a framing error, not a break
        let mut broken = lin_bits(0x80, &[], None);
        broken.truncate(broken.len() - 6);
        broken.extend([true, true, false]);
        broken.extend((0..8).map(|k| 0x52 >> k & 1 == 1));
        broken.extend([false, true, true, true, true, true, true]);
        line.extend(broken);
        line.extend([true; 30]);
        let expected = [
            &["Break", "Sync", "ID 10", "01", "02", "FF", "CS AC"][..],
            &["Break", "Sync", "ID 3C", "4A", "55", "93", "E5", "CS E6 classic"],
            &["Break", "Sync", "ID 01", "no response"],
            &["Break", "Sync", "ID 00", "52 framing"],
        ]
        .concat();
        // from 4.5 to 26 samples per bit
        for rate in [86.4e3, 125e3, 250e3, 500e3] {
            let v = render(&line, rate / 19200.0, 0.6, 12.0);
            let (items, baud) = lin(&v, rate);
            assert!(baud.is_some_and(|b| (b / 19200.0 - 1.0).abs() < 0.03), "{rate}: {baud:?}");
            let texts: Vec<&str> = items.iter().map(|a| a.text.as_str()).collect();
            assert_eq!(texts, expected, "{rate}: {items:?}");
        }
    }
}
