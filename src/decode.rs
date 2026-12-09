//! Serial protocol decoding on the PC, from the analog records: UART (with baud rate detection),
//! I2C (SDA and SCL on the two channels) and SPI (clock and one data line).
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
    300.0, 600.0, 1200.0, 2400.0, 4800.0, 9600.0, 14400.0, 19200.0, 28800.0, 31250.0, 38400.0, 57600.0, 76800.0, 115200.0, 230400.0, 250000.0,
    460800.0, 500000.0, 921600.0, 1e6, 2e6,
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
