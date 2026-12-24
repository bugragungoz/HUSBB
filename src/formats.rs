//! More data formats: text tables (TXT/CSV), NumPy `.npy`, JSON, and a one-page PDF report.

use crate::card::Card;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// What separates the columns of a CSV file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Sep {
    #[default]
    Comma,
    /// For Excel where numbers are written 1,5 (Turkish, German, French...).
    Semicolon,
    Tab,
}

impl Sep {
    pub const ALL: [Sep; 3] = [Sep::Comma, Sep::Semicolon, Sep::Tab];
    pub fn char(self) -> char {
        match self {
            Sep::Comma => ',',
            Sep::Semicolon => ';',
            Sep::Tab => '\t',
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Sep::Comma => "Comma",
            Sep::Semicolon => "Semicolon",
            Sep::Tab => "Tab",
        }
    }
}

/// How numbers are written to CSV and text files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CsvFormat {
    pub sep: Sep,
    /// 1,5 rather than 1.5 (then the columns cannot be separated by commas).
    pub decimal_comma: bool,
    /// Significant digits of the values; the time column gets at least nine.
    pub digits: u8,
    /// 0.001234 rather than 1.234e-3.
    pub plain: bool,
    /// The unit of the time column as a power of ten: 0 s, -3 ms, -6 µs.
    pub time_exp: i8,
    /// Lines starting with # above the column names, with the scope's settings.
    pub header: bool,
}

impl Default for CsvFormat {
    fn default() -> Self {
        CsvFormat { sep: Sep::Comma, decimal_comma: false, digits: 7, plain: false, time_exp: 0, header: false }
    }
}

impl CsvFormat {
    #[cfg(test)]
    fn csv_preview_of(&self, t: &Table) -> String {
        t.csv_preview(self, &[], usize::MAX)
    }

    /// The separator actually used: never a comma with decimal commas.
    pub fn sep_char(&self) -> char {
        if self.decimal_comma && self.sep == Sep::Comma { ';' } else { self.sep.char() }
    }

    /// "s", "ms" or "us" for the time column's name.
    pub fn time_unit(&self) -> &'static str {
        match self.time_exp {
            -3 => "ms",
            -6 => "us",
            -9 => "ns",
            _ => "s",
        }
    }

    /// Seconds to the time column's unit.
    pub fn time_scale(&self) -> f64 {
        10f64.powi(-(self.time_exp as i32))
    }

    /// A value with `digits` significant digits; empty for NaN.
    pub fn num(&self, v: f64, digits: u8) -> String {
        if !v.is_finite() {
            return String::new();
        }
        let digits = digits.clamp(1, 17) as i32;
        let s = if self.plain {
            let mag = if v == 0.0 { 0 } else { v.abs().log10().floor() as i32 };
            let decimals = (digits - 1 - mag).clamp(0, 18) as usize;
            format!("{v:.decimals$}")
        } else {
            format!("{v:.*e}", (digits - 1) as usize)
        };
        if self.decimal_comma { s.replace('.', ",") } else { s }
    }
}

/// Columns of equal length (shorter ones are padded with NaN).
pub struct Table<'a> {
    pub names: Vec<String>,
    pub columns: Vec<&'a [f64]>,
}

impl Table<'_> {
    fn rows(&self) -> usize {
        self.columns.iter().map(|c| c.len()).max().unwrap_or(0)
    }

    fn at(&self, col: usize, row: usize) -> f64 {
        self.columns[col].get(row).copied().unwrap_or(f64::NAN)
    }

    /// Text with a header line; `sep` is a tab for .txt (opens straight in Excel), `,` for .csv.
    pub fn write_text(&self, path: &Path, sep: char) -> io::Result<()> {
        let mut f = BufWriter::new(File::create(path)?);
        let sep = sep.to_string();
        writeln!(f, "{}", self.names.join(&sep))?;
        for r in 0..self.rows() {
            let line: Vec<String> = (0..self.columns.len())
                .map(|c| {
                    let v = self.at(c, r);
                    if v.is_finite() { format!("{v:.9e}") } else { String::new() }
                })
                .collect();
            writeln!(f, "{}", line.join(&sep))?;
        }
        f.flush()
    }

    /// CSV (or tab-separated text) as `fmt` says, the first column being time: `comments` go
    /// first as `# ` lines when the format has a header.
    pub fn write_csv(&self, path: &Path, fmt: &CsvFormat, comments: &[String]) -> io::Result<()> {
        let mut f = BufWriter::new(File::create(path)?);
        self.csv_to(&mut f, fmt, comments, usize::MAX)?;
        f.flush()
    }

    /// The first `rows` rows as [`Table::write_csv`] writes them, for a preview.
    pub fn csv_preview(&self, fmt: &CsvFormat, comments: &[String], rows: usize) -> String {
        let mut out = Vec::new();
        let _ = self.csv_to(&mut out, fmt, comments, rows);
        String::from_utf8_lossy(&out).into_owned()
    }

    fn csv_to(&self, f: &mut impl Write, fmt: &CsvFormat, comments: &[String], rows: usize) -> io::Result<()> {
        let sep = fmt.sep_char().to_string();
        if fmt.header {
            for c in comments {
                writeln!(f, "# {c}")?;
            }
        }
        writeln!(f, "{}", self.names.join(&sep))?;
        let time_digits = fmt.digits.max(9);
        // a first column that counts something, the order of a harmonic, reads 1, 2, 3
        let counts = self.columns.first().is_some_and(|c| c.iter().all(|v| v.fract() == 0.0 && v.abs() < 1e9));
        let number = |c: usize, v: f64| match c {
            0 if counts && v.is_finite() => format!("{v:.0}"),
            0 => fmt.num(v, time_digits),
            _ => fmt.num(v, fmt.digits),
        };
        for r in 0..self.rows().min(rows) {
            let line: Vec<String> = (0..self.columns.len()).map(|c| number(c, self.at(c, r))).collect();
            writeln!(f, "{}", line.join(&sep))?;
        }
        Ok(())
    }

    /// NumPy `.npy` (format 1.0): float64, shape (rows, columns), columns in table order.
    pub fn write_npy(&self, path: &Path) -> io::Result<()> {
        let (rows, cols) = (self.rows(), self.columns.len());
        let dict = format!("{{'descr': '<f8', 'fortran_order': False, 'shape': ({rows}, {cols}), }}");
        let unpadded = 6 + 2 + 2 + dict.len() + 1;
        let pad = (64 - unpadded % 64) % 64;
        let header = format!("{dict}{}\n", " ".repeat(pad));
        let mut f = BufWriter::new(File::create(path)?);
        f.write_all(b"\x93NUMPY\x01\x00")?;
        f.write_all(&(header.len() as u16).to_le_bytes())?;
        f.write_all(header.as_bytes())?;
        for r in 0..rows {
            for c in 0..cols {
                f.write_all(&self.at(c, r).to_le_bytes())?;
            }
        }
        f.flush()
    }

    /// JSON: `{"meta": {...}, "columns": {"name": [...], ...}}`, NaN as null.
    pub fn write_json(&self, path: &Path, meta: &[(&str, String)]) -> io::Result<()> {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let mut f = BufWriter::new(File::create(path)?);
        write!(f, "{{\"meta\":{{")?;
        for (i, (k, v)) in meta.iter().enumerate() {
            write!(f, "{}\"{}\":\"{}\"", if i > 0 { "," } else { "" }, esc(k), esc(v))?;
        }
        write!(f, "}},\"columns\":{{")?;
        for (c, name) in self.names.iter().enumerate() {
            write!(f, "{}\"{}\":[", if c > 0 { "," } else { "" }, esc(name))?;
            for r in 0..self.rows() {
                let v = self.at(c, r);
                let sep = if r > 0 { "," } else { "" };
                if v.is_finite() {
                    write!(f, "{sep}{v:e}")?;
                } else {
                    write!(f, "{sep}null")?;
                }
            }
            write!(f, "]")?;
        }
        writeln!(f, "}}}}")?;
        f.flush()
    }
}

/// PDF string literal: escapes, and plain ASCII only (the standard fonts have no µ etc.).
fn pdf_text(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '(' | ')' | '\\' => format!("\\{c}"),
            'µ' => "u".into(),
            '°' => " deg".into(),
            'σ' => "s".into(),
            '→' => "->".into(),
            '≤' => "<=".into(),
            '≥' => ">=".into(),
            c if (' '..='~').contains(&c) => c.to_string(),
            _ => "?".into(),
        })
        .collect()
}

/// A one-page A4 landscape PDF: a title, lines of text, and an RGB image scaled to fit.
pub fn write_pdf(path: &Path, title: &str, lines: &[String], rgb: &[u8], width: u32, height: u32, card: Option<&Card>) -> io::Result<()> {
    if width == 0 || height == 0 || rgb.len() != (width as usize) * (height as usize) * 3 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "image size does not match"));
    }
    let (pw, ph) = (842.0f64, 595.0f64);
    let margin = 36.0;
    let text_h = 22.0 + 11.0 * lines.len() as f64;
    let (avail_w, avail_h) = (pw - 2.0 * margin, ph - 2.0 * margin - text_h - 8.0);
    let k = (avail_w / width as f64).min(avail_h / height as f64);
    let (iw, ih) = (width as f64 * k, height as f64 * k);
    let mut content = String::new();
    content += &format!("BT /F1 14 Tf {margin} {} Td ({}) Tj ET\n", ph - margin - 14.0, pdf_text(title));
    for (i, l) in lines.iter().enumerate() {
        content += &format!("BT /F2 9 Tf {margin} {} Td ({}) Tj ET\n", ph - margin - 34.0 - 11.0 * i as f64, pdf_text(l));
    }
    content += &format!("q {iw:.2} 0 0 {ih:.2} {margin} {margin} cm /Im1 Do Q\n");
    let image = miniz_oxide::deflate::compress_to_vec_zlib(rgb, 6);
    let mut objs: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw} {ph}] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> /XObject << /Im1 7 0 R >> >> >>"
        )
        .into_bytes(),
        [format!("<< /Length {} >>\nstream\n", content.len()).into_bytes(), content.into_bytes(), b"\nendstream".to_vec()].concat(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_vec(),
        [
            format!(
                "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                image.len()
            )
            .into_bytes(),
            image,
            b"\nendstream".to_vec(),
        ]
        .concat(),
    ];
    let info = card.map(|c| crate::pdf::details(&mut objs, title, c));
    std::fs::write(path, pdf_file(&objs, info))
}

/// The bytes of a PDF made of these objects (numbered from 1; the first is the catalog), with the
/// document information in object `info`.
pub(crate) fn pdf_file(objs: &[Vec<u8>], info: Option<usize>) -> Vec<u8> {
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    let info = info.map(|i| format!(" /Info {i} 0 R")).unwrap_or_default();
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R{info} >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

/// The text of a data file in whatever encoding it came in: UTF-8 (with or without a BOM),
/// UTF-16 with a BOM (LTspice, some Windows tools), else the Windows ANSI code page of Turkish
/// Excel (1254: Latin-1 with ğ, ı, ş, Ğ, İ, Ş), so no CSV fails over its header's letters.
pub fn decode_text(bytes: &[u8]) -> String {
    let utf16 = |be: bool, b: &[u8]| -> String {
        let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|&c| if be { u16::from_be_bytes(c) } else { u16::from_le_bytes(c) }).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(false, rest),
        [0xFE, 0xFF, rest @ ..] => utf16(true, rest),
        // UTF-16 without a BOM: ASCII text with every other byte zero (NUL is valid UTF-8)
        _ if bytes.len() >= 4 && bytes.iter().skip(1).step_by(2).take(64).all(|&b| b == 0) && bytes[0] != 0 => utf16(false, bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_string(),
            Err(_) => bytes
                .iter()
                .map(|&b| match b {
                    0xD0 => '\u{11e}',
                    0xDD => '\u{130}',
                    0xDE => '\u{15e}',
                    0xF0 => '\u{11f}',
                    0xFD => '\u{131}',
                    0xFE => '\u{15f}',
                    0x80 => '\u{20ac}',
                    0x96 => '\u{2013}',
                    0x97 => '\u{2014}',
                    _ => char::from(b),
                })
                .collect(),
        },
    }
}

/// Reads a data file as text, whatever its encoding (see [`decode_text`]).
pub fn read_text(path: &Path) -> io::Result<String> {
    std::fs::read(path).map(|b| decode_text(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_files_read_in_any_encoding() {
        assert_eq!(decode_text("time;ölçüm\n".as_bytes()), "time;ölçüm\n");
        assert_eq!(decode_text(b"\xEF\xBB\xBFa,b"), "a,b");
        // Turkish Excel's ANSI: "Gerilim (°C) ış"
        assert_eq!(decode_text(b"Gerilim (\xB0C) \xFD\xFE"), "Gerilim (°C) ış");
        let wide: Vec<u8> = "time\tV(out)".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode_text(&[&[0xFF, 0xFE][..], &wide].concat()), "time\tV(out)");
        assert_eq!(decode_text(&wide), "time\tV(out)");
    }

    #[test]
    fn csv_formats_for_any_spreadsheet() {
        let t = [-1.0e-3, -0.9992e-3];
        let v = [1.5, f64::NAN];
        let table = Table { names: vec!["time_s".into(), "ch1_V".into()], columns: vec![&t, &v] };
        let plain = CsvFormat::default().csv_preview_of(&table);
        assert_eq!(plain, "time_s,ch1_V\n-1.00000000e-3,1.500000e0\n-9.99200000e-4,\n");
        // Excel in Turkish: semicolons and decimal commas, plain numbers, comments above
        let tr = CsvFormat { decimal_comma: true, plain: true, digits: 4, header: true, ..CsvFormat::default() };
        let out = table.csv_preview(&tr, &["DSO2D15".into()], 10);
        assert_eq!(out, "# DSO2D15\ntime_s;ch1_V\n-0,00100000000;1,500\n-0,000999200000;\n");
        // and it reads back
        let (names, cols) = crate::chart::read_columns(&out).unwrap();
        assert_eq!(names, ["time_s", "ch1_V"]);
        assert!((cols[0][1] + 0.9992e-3).abs() < 1e-12 && cols[1][0] == 1.5 && cols[1][1].is_nan());
        // tabs with decimal commas read back too
        let tab = table.csv_preview(&CsvFormat { sep: Sep::Tab, decimal_comma: true, ..CsvFormat::default() }, &[], 10);
        let (_, cols) = crate::chart::read_columns(&tab).unwrap();
        assert!((cols[0][0] + 1e-3).abs() < 1e-12 && cols[1][0] == 1.5, "{tab}");
        assert_eq!(CsvFormat { time_exp: -6, ..CsvFormat::default() }.time_unit(), "us");
        // what counts something counts in whole numbers
        let table = Table { names: vec!["harmonic".into(), "ch1_percent".into()], columns: vec![&[1.0, 2.0, 3.0], &[100.0, 0.05]] };
        let out = CsvFormat::default().csv_preview_of(&table);
        assert_eq!(out, "harmonic,ch1_percent\n1,1.000000e2\n2,5.000000e-2\n3,\n");
    }

    #[test]
    fn npy_json_pdf() {
        let dir = std::env::temp_dir().join(format!("husbb_fmt_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let t = [0.0, 1.0, 2.0];
        let v = [1.5, f64::NAN, -2.0];
        let table = Table { names: vec!["time_s".into(), "ch1_V".into()], columns: vec![&t, &v] };
        let p = dir.join("a.npy");
        table.write_npy(&p).unwrap();
        let b = std::fs::read(&p).unwrap();
        assert_eq!(&b[..6], b"\x93NUMPY");
        let hl = u16::from_le_bytes([b[8], b[9]]) as usize;
        assert_eq!((10 + hl) % 64, 0);
        assert_eq!(b.len(), 10 + hl + 3 * 2 * 8);
        let j = dir.join("a.json");
        table.write_json(&j, &[("model", "DSO2D15".into())]).unwrap();
        let s = std::fs::read_to_string(&j).unwrap();
        assert!(s.contains("\"ch1_V\":[1.5e0,null,-2e0]"), "{s}");
        let tx = dir.join("a.txt");
        table.write_text(&tx, '\t').unwrap();
        assert!(std::fs::read_to_string(&tx).unwrap().starts_with("time_s\tch1_V\n"));
        let pdf = dir.join("a.pdf");
        write_pdf(&pdf, "HUSBB (test)", &["line 1 µs".into()], &[255u8; 4 * 3 * 3], 4, 3, Some(&Card::new("bugra", ""))).unwrap();
        let b = std::fs::read(&pdf).unwrap();
        assert!(b.starts_with(b"%PDF-1.4") && b.ends_with(b"%%EOF\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
