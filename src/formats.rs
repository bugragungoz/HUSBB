//! More data formats: text tables (TXT/CSV), NumPy `.npy`, JSON, and a one-page PDF report.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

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
pub fn write_pdf(path: &Path, title: &str, lines: &[String], rgb: &[u8], width: u32, height: u32) -> io::Result<()> {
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
    let objs: Vec<Vec<u8>> = vec![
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
    std::fs::write(path, pdf_file(&objs))
}

/// A one-page PDF of the page size given (points) that the RGB image fills: a figure as it is.
pub fn write_pdf_image(path: &Path, rgb: &[u8], width: u32, height: u32, page_w: f64, page_h: f64) -> io::Result<()> {
    if width == 0 || height == 0 || rgb.len() != (width as usize) * (height as usize) * 3 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "image size does not match"));
    }
    let (pw, ph) = (page_w.max(36.0), page_h.max(36.0));
    let content = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /Im1 Do Q\n");
    let image = miniz_oxide::deflate::compress_to_vec_zlib(rgb, 6);
    let objs: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Contents 4 0 R /Resources << /XObject << /Im1 5 0 R >> >> >>").into_bytes(),
        [format!("<< /Length {} >>\nstream\n", content.len()).into_bytes(), content.into_bytes(), b"\nendstream".to_vec()].concat(),
        [
            format!(
                "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Interpolate true /Filter /FlateDecode /Length {} >>\nstream\n",
                image.len()
            )
            .into_bytes(),
            image,
            b"\nendstream".to_vec(),
        ]
        .concat(),
    ];
    std::fs::write(path, pdf_file(&objs))
}

/// The bytes of a PDF made of these objects (numbered from 1; the first is the catalog).
fn pdf_file(objs: &[Vec<u8>]) -> Vec<u8> {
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
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
        write_pdf(&pdf, "HUSBB (test)", &["line 1 µs".into()], &[255u8; 4 * 3 * 3], 4, 3).unwrap();
        let b = std::fs::read(&pdf).unwrap();
        assert!(b.starts_with(b"%PDF-1.4") && b.ends_with(b"%%EOF\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
