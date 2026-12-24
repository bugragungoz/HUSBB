//! Figures as vector PDF files: every line, box and letter as it is drawn, with the letters used
//! from each font embedded, so a figure stays sharp at any zoom in a report and its text can be
//! searched and copied.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use subsetter::GlyphRemapper;

use crate::card::Card;
use crate::figure::{Bx, Marker, Pen, Prim, Rgba, Scene, Text, area_corners};
use crate::fonts::{self, Face, Font, Run};

/// Length of the Bézier handles of a quarter circle, per unit of radius.
const KAPPA: f32 = 0.552_284_8;

/// The PDF of a rendered figure: one page, `width_cm` wide.
pub fn write(scene: &Scene, title: &str, width_cm: f32) -> Vec<u8> {
    write_with(scene, title, width_cm, None)
}

/// [`write`] with the details of `card` in the file (its title, then, in place of `title`).
pub fn write_with(scene: &Scene, title: &str, width_cm: f32, card: Option<&Card>) -> Vec<u8> {
    // the scene holds the very fonts it was measured in
    fonts::with_face(Face::Sans, || {
        let c = scene.frame.canvas;
        let (w, h) = (c.w().max(1.0), c.h().max(1.0));
        // points per canvas pixel
        let scale = width_cm.clamp(1.0, 500.0) / 2.54 * 72.0 / w;
        let mut page = Page { ops: String::with_capacity(256 * 1024), fonts: Vec::new(), alphas: Vec::new(), links: Vec::new(), height: h, scale };
        // canvas pixels with y down, onto the page in points with y up
        let _ = writeln!(page.ops, "{scale:.6} 0 0 {:.6} 0 {} cm", -scale, num(h * scale));
        let mut clipped = false;
        for prim in &scene.prims {
            match prim {
                Prim::Rect { r, fill, stroke, radius } => page.shape(*fill, stroke.as_ref(), false, |p| p.rect(r, *radius)),
                Prim::Line { pts, pen } if pts.len() >= 2 => page.shape(None, Some(pen), true, |p| p.polyline(pts, false)),
                Prim::Poly { pts, fill } if pts.len() >= 3 => page.shape(Some(*fill), None, false, |p| p.polyline(pts, true)),
                Prim::Strokes { segs, pen } if !segs.is_empty() => page.shape(None, Some(pen), false, |p| segs.iter().for_each(|s| p.polyline(s, false))),
                Prim::Area { pts, base, fill } if pts.len() >= 2 => page.shape(Some(*fill), None, false, |p| p.polyline(&area_corners(pts, *base), true)),
                Prim::Ellipse { c, r, fill, stroke } => page.shape(*fill, stroke.as_ref(), false, |p| p.ellipse(*c, *r)),
                Prim::Marks { at, shape, r, fill, stroke } if !at.is_empty() => page.shape(*fill, stroke.as_ref(), true, |p| {
                    for c in at {
                        if *shape == Marker::Circle {
                            p.ellipse(*c, [*r; 2]);
                        }
                        for part in shape.corners(*c, *r) {
                            p.polyline(&part, shape.is_closed());
                        }
                    }
                }),
                Prim::Dots { pts, size, color } if !pts.is_empty() => page.shape(Some(*color), None, false, |p| {
                    let s = num(*size);
                    for q in pts {
                        let _ = write!(p.ops, "{} {} {s} {s} re ", num(q[0] - size / 2.0), num(q[1] - size / 2.0));
                    }
                }),
                Prim::Text(t) => page.text(t),
                Prim::Clip(r) => {
                    if clipped {
                        page.ops.push_str("Q\n");
                        clipped = false;
                    }
                    if let Some(r) = r {
                        let _ = writeln!(page.ops, "q {} {} {} {} re W n", num(r.x0), num(r.y0), num(r.w()), num(r.h()));
                        clipped = true;
                    }
                }
                _ => {}
            }
        }
        if clipped {
            page.ops.push_str("Q\n");
        }
        page.finish(w * scale, h * scale, title, card)
    })
}

/// A font as the page uses it: its glyphs numbered anew for the subset, each with the character
/// it draws (for copying text out of the file).
struct Used {
    font: Font,
    remap: GlyphRemapper,
    /// New glyph id -> old glyph id and the character.
    glyphs: BTreeMap<u16, (u16, char)>,
}

struct Page {
    ops: String,
    fonts: Vec<Used>,
    /// Opacities of fill and stroke, named /G0, /G1...
    alphas: Vec<(u8, u8)>,
    /// Links: the box in page points (from the bottom left) and the address.
    links: Vec<([f32; 4], String)>,
    /// Canvas height, pixels.
    height: f32,
    /// Points per canvas pixel.
    scale: f32,
}

impl Page {
    fn alpha(&mut self, fill: u8, stroke: u8) {
        if (fill, stroke) == (255, 255) {
            return;
        }
        let i = match self.alphas.iter().position(|a| *a == (fill, stroke)) {
            Some(i) => i,
            None => {
                self.alphas.push((fill, stroke));
                self.alphas.len() - 1
            }
        };
        let _ = write!(self.ops, "/G{i} gs ");
    }

    fn pen(&mut self, p: &Pen, round: bool) {
        let _ = write!(self.ops, "{} w {} {} ", num(p.width), ink(p.color, true), if round { "1 J 1 j" } else { "0 J 0 j" });
        if let Some(dash) = p.dash {
            let _ = write!(self.ops, "[{}] 0 d ", dash.map(num).join(" "));
        }
    }

    /// Fills and strokes the path `path` writes; nothing when both are invisible.
    fn shape(&mut self, fill: Option<Rgba>, stroke: Option<&Pen>, round: bool, path: impl FnOnce(&mut Self)) {
        let fill = fill.filter(|c| c.3 > 0);
        let stroke = stroke.filter(|p| p.color.3 > 0 && p.width > 0.0);
        let op = match (fill.is_some(), stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            (false, false) => return,
        };
        self.ops.push_str("q ");
        self.alpha(fill.map_or(255, |c| c.3), stroke.map_or(255, |p| p.color.3));
        if let Some(c) = fill {
            let _ = write!(self.ops, "{} ", ink(c, false));
        }
        if let Some(p) = stroke {
            self.pen(p, round);
        }
        path(self);
        self.ops.push_str(op);
        self.ops.push_str(" Q\n");
    }

    fn to(&mut self, op: &str, p: [f32; 2]) {
        let _ = write!(self.ops, "{} {} {op} ", num(p[0]), num(p[1]));
    }

    fn curve(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2]) {
        let _ = write!(self.ops, "{} {} {} {} {} {} c ", num(a[0]), num(a[1]), num(b[0]), num(b[1]), num(c[0]), num(c[1]));
    }

    fn polyline(&mut self, pts: &[[f32; 2]], close: bool) {
        self.to("m", pts[0]);
        for q in &pts[1..] {
            self.to("l", *q);
        }
        if close {
            self.ops.push_str("h ");
        }
    }

    /// A box with corners rounded as SVG rounds them (the radius at most half a side).
    fn rect(&mut self, r: &Bx, radius: f32) {
        let (x0, x1, y0, y1) = (r.x0.min(r.x1), r.x0.max(r.x1), r.y0.min(r.y1), r.y0.max(r.y1));
        let rad = radius.clamp(0.0, (x1 - x0).min(y1 - y0) / 2.0);
        if rad < 0.01 {
            let _ = write!(self.ops, "{} {} {} {} re ", num(x0), num(y0), num(x1 - x0), num(y1 - y0));
            return;
        }
        let h = rad * KAPPA;
        self.to("m", [x0 + rad, y0]);
        self.to("l", [x1 - rad, y0]);
        self.curve([x1 - rad + h, y0], [x1, y0 + rad - h], [x1, y0 + rad]);
        self.to("l", [x1, y1 - rad]);
        self.curve([x1, y1 - rad + h], [x1 - rad + h, y1], [x1 - rad, y1]);
        self.to("l", [x0 + rad, y1]);
        self.curve([x0 + rad - h, y1], [x0, y1 - rad + h], [x0, y1 - rad]);
        self.to("l", [x0, y0 + rad]);
        self.curve([x0, y0 + rad - h], [x0 + rad - h, y0], [x0 + rad, y0]);
        self.ops.push_str("h ");
    }

    fn ellipse(&mut self, c: [f32; 2], r: [f32; 2]) {
        let (hx, hy) = (r[0] * KAPPA, r[1] * KAPPA);
        let [cx, cy] = c;
        self.to("m", [cx + r[0], cy]);
        self.curve([cx + r[0], cy + hy], [cx + hx, cy + r[1]], [cx, cy + r[1]]);
        self.curve([cx - hx, cy + r[1]], [cx - r[0], cy + hy], [cx - r[0], cy]);
        self.curve([cx - r[0], cy - hy], [cx - hx, cy - r[1]], [cx, cy - r[1]]);
        self.curve([cx + hx, cy - r[1]], [cx + r[0], cy - hy], [cx + r[0], cy]);
        self.ops.push_str("h ");
    }

    /// The text in runs of the font and its fallback, each placed by hand as the SVG does, so
    /// the PDF and the PNG set every line alike.
    fn text(&mut self, t: &Text) {
        if t.text.trim().is_empty() || t.color.3 == 0 || t.size <= 0.0 {
            return;
        }
        let runs = fonts::runs(&t.text, t.font);
        let total = runs.last().map_or(0.0, |r| (r.x + r.width) * t.size);
        // the text matrix turns the letters upright again under the page's flip
        let line = t.baseline(total);
        let matrix = [line.dir, line.up].as_flattened().iter().map(|v| num(*v)).collect::<Vec<_>>().join(" ");
        self.ops.push_str("q ");
        self.alpha(t.color.3, 255);
        let _ = write!(self.ops, "BT {} ", ink(t.color, false));
        for r in &runs {
            let (i, glyphs) = self.encode(r);
            let at = line.at(r.x * t.size, r.rise * t.size);
            let _ = write!(self.ops, "/F{i} {} Tf {matrix} {} {} Tm [{glyphs}] TJ ", num(r.scale * t.size), num(at[0]), num(at[1]));
        }
        self.ops.push_str("ET Q\n");
        if let Some(url) = &t.link {
            let (a, b) = (line.at(0.0, fonts::ascent(t.size, t.font)), line.at(total, -fonts::descent(t.size, t.font)));
            let k = self.scale;
            let (x0, y0, x1, y1) = (a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1]));
            self.links.push(([x0 * k, (self.height - y1) * k, x1 * k, (self.height - y0) * k], url.clone()));
        }
    }

    /// The font's resource number, and the glyphs of `run` as the subset numbers them (hex, two
    /// bytes each), with the steps back and forth of the kerning between them.
    fn encode(&mut self, run: &Run) -> (usize, String) {
        let font = run.font;
        let i = match self.fonts.iter().position(|u| u.font == font) {
            Some(i) => i,
            None => {
                self.fonts.push(Used { font, remap: GlyphRemapper::new(), glyphs: BTreeMap::new() });
                self.fonts.len() - 1
            }
        };
        let used = &mut self.fonts[i];
        let mut out = String::with_capacity(run.text.len() * 4 + 2);
        let Ok(f) = FontRef::new(font.data()) else {
            return (i, out);
        };
        let map = f.charmap();
        out.push('<');
        for (c, kern) in run.kerned() {
            let old = map.map(c).map_or(0, |g| u16::try_from(g.to_u32()).unwrap_or(0));
            let new = used.remap.remap(old);
            if old != 0 {
                used.glyphs.entry(new).or_insert((old, c));
            }
            if kern != 0.0 {
                // in thousandths of the size, back
                let _ = write!(out, ">{}<", num(-1000.0 * kern));
            }
            let _ = write!(out, "{new:04X}");
        }
        out.push('>');
        (i, out)
    }

    fn finish(self, pw: f32, ph: f32, title: &str, card: Option<&Card>) -> Vec<u8> {
        // 1 catalog, 2 pages, 3 the page, 4 its content, 5 the document's information, then six
        // objects for each font and one for each link
        const FIRST_FONT: usize = 6;
        let first_link = FIRST_FONT + PER_FONT * self.fonts.len();
        let mut objs: Vec<Vec<u8>> = Vec::with_capacity(first_link + self.links.len());
        objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        objs.push(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec());
        let mut res = String::from("/Font <<");
        for i in 0..self.fonts.len() {
            let _ = write!(res, " /F{i} {} 0 R", FIRST_FONT + PER_FONT * i);
        }
        res.push_str(" >>");
        if !self.alphas.is_empty() {
            res.push_str(" /ExtGState <<");
            for (i, (fill, stroke)) in self.alphas.iter().enumerate() {
                let _ = write!(res, " /G{i} << /ca {} /CA {} >>", unit(*fill), unit(*stroke));
            }
            res.push_str(" >>");
        }
        let annots = if self.links.is_empty() {
            String::new()
        } else {
            let refs: Vec<String> = (0..self.links.len()).map(|i| format!("{} 0 R", first_link + i)).collect();
            format!(" /Annots [{}]", refs.join(" "))
        };
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents 4 0 R /Resources << {res} >>{annots} >>", num(pw), num(ph)).into_bytes());
        objs.push(stream("", self.ops.as_bytes()));
        let date = chrono::Local::now().format("D:%Y%m%d%H%M%S");
        let mut info = format!("<< /Producer (HUSBB {}) /Creator (HUSBB) /CreationDate ({date})", env!("CARGO_PKG_VERSION"));
        if !title.trim().is_empty() {
            let _ = write!(info, " /Title <{}>", utf16_hex(title.trim(), true));
        }
        info.push_str(" >>");
        objs.push(info.into_bytes());
        for (i, used) in self.fonts.iter().enumerate() {
            objs.extend(font_objects(used, FIRST_FONT + PER_FONT * i));
        }
        for (r, url) in &self.links {
            objs.push(
                format!(
                    "<< /Type /Annot /Subtype /Link /Rect [{} {} {} {}] /Border [0 0 0] /A << /S /URI /URI ({}) >> >>",
                    num(r[0]),
                    num(r[1]),
                    num(r[2]),
                    num(r[3]),
                    literal(url)
                )
                .into_bytes(),
            );
        }
        let info = card.map_or(5, |c| details(&mut objs, title, c));
        crate::formats::pdf_file(&objs, Some(info))
    }
}

/// Adds the details of `card` to the objects of a PDF whose first is its catalog: as XMP, and as the
/// document's information, whose number it returns.
pub(crate) fn details(objs: &mut Vec<Vec<u8>>, title: &str, card: &Card) -> usize {
    let title = if card.title.is_empty() { title.trim() } else { &card.title };
    let mut info = format!("<< /Producer (HUSBB {}) /Creator (HUSBB) /CreationDate ({})", env!("CARGO_PKG_VERSION"), card.made.format("D:%Y%m%d%H%M%S"));
    for (key, text) in [("Title", title), ("Author", &card.author), ("Subject", &card.about())] {
        if !text.is_empty() {
            let _ = write!(info, " /{key} <{}>", utf16_hex(text, true));
        }
    }
    info.push_str(" >>");
    let xmp = card.xmp();
    objs.push(format!("<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n{xmp}\nendstream", xmp.len()).into_bytes());
    objs[0] = format!("<< /Type /Catalog /Pages 2 0 R /Metadata {} 0 R >>", objs.len()).into_bytes();
    objs.push(info.into_bytes());
    objs.len()
}

/// Objects each embedded font takes.
const PER_FONT: usize = 6;

/// The objects of an embedded font, numbered from `id`: the composite font, its CID font, the
/// descriptor, the font file (only the glyphs used), the map back to characters, and the map from
/// the glyph numbers of the page to the font's (used when the font could not be cut down).
fn font_objects(u: &Used, id: usize) -> [Vec<u8>; PER_FONT] {
    let data = u.font.data();
    let f = FontRef::new(data).ok();
    let metrics = f.as_ref().map(|f| f.metrics(Size::unscaled(), LocationRef::default()));
    let em = metrics.as_ref().map_or(1000.0, |m| f32::from(m.units_per_em.max(1)));
    let k = 1000.0 / em;
    let name = u.font.ps_name();
    // a subset is named with a tag of six capitals made from the glyphs it holds
    let mut hash: u32 = 2_166_136_261;
    for (new, (old, _)) in &u.glyphs {
        for b in [new.to_be_bytes(), old.to_be_bytes()].concat() {
            hash = (hash ^ u32::from(b)).wrapping_mul(16_777_619);
        }
    }
    let tag: String = (0..6).map(|i| char::from(b'A' + ((hash >> (i * 5)) % 26) as u8)).collect();

    // only the glyphs used, renumbered; where the font cannot be cut down, the whole of it and a
    // map from the page's glyph numbers to the font's
    let (base, file, cid_to_gid, gid_map) = match subsetter::subset(data, 0, &u.remap) {
        Ok(sub) => (format!("{tag}+{name}"), sub, "/Identity".to_string(), b"null".to_vec()),
        Err(e) => {
            log::warn!("PDF: the font {name} is embedded whole ({e:?})");
            let max = u.glyphs.keys().next_back().copied().unwrap_or(0) as usize;
            let mut map = vec![0u8; 2 * (max + 1)];
            for (new, (old, _)) in &u.glyphs {
                let at = 2 * *new as usize;
                map[at..at + 2].copy_from_slice(&old.to_be_bytes());
            }
            (name.to_string(), data.to_vec(), format!("{} 0 R", id + 5), stream("", &map))
        }
    };

    let glyph_metrics = f.as_ref().map(|f| f.glyph_metrics(Size::unscaled(), LocationRef::default()));
    let mut widths = String::new();
    for (new, (old, _)) in &u.glyphs {
        let adv = glyph_metrics.as_ref().and_then(|g| g.advance_width(GlyphId::new(u32::from(*old)))).unwrap_or(0.0);
        let _ = write!(widths, "{new} [{}] ", (adv * k).round());
    }
    let (ascent, descent, cap) = metrics.as_ref().map_or((900.0, -250.0, 700.0), |m| (m.ascent * k, m.descent * k, m.cap_height.unwrap_or(m.ascent * 0.7) * k));
    let bbox = metrics.as_ref().and_then(|m| m.bounds).map_or_else(
        || "[-200 -300 1200 1000]".to_string(),
        |b| format!("[{} {} {} {}]", (b.x_min * k).round(), (b.y_min * k).round(), (b.x_max * k).round(), (b.y_max * k).round()),
    );
    let flags = 4 | if matches!(u.font, Font::Serif | Font::SerifBold) { 2 } else { 0 } | if matches!(u.font, Font::Mono | Font::MonoBold) { 1 } else { 0 };
    let stem = if u.font.weight() >= 600 { 140 } else { 80 };

    // the characters back from the glyphs, a hundred to a block
    let mut cmap = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let entries: Vec<(&u16, &(u16, char))> = u.glyphs.iter().collect();
    for block in entries.chunks(100) {
        let _ = writeln!(cmap, "{} beginbfchar", block.len());
        for (new, (_, c)) in block {
            let _ = writeln!(cmap, "<{new:04X}> <{}>", utf16_hex(&c.to_string(), false));
        }
        cmap.push_str("endbfchar\n");
    }
    cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");

    [
        format!("<< /Type /Font /Subtype /Type0 /BaseFont /{base} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>", id + 1, id + 4).into_bytes(),
        format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{base} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /DW 1000 /W [{widths}] /CIDToGIDMap {cid_to_gid} >>",
            id + 2
        )
        .into_bytes(),
        format!(
            "<< /Type /FontDescriptor /FontName /{base} /Flags {flags} /FontBBox {bbox} /ItalicAngle 0 /Ascent {} /Descent {} /CapHeight {} /StemV {stem} /FontFile2 {} 0 R >>",
            ascent.round(),
            descent.round(),
            cap.round(),
            id + 3
        )
        .into_bytes(),
        stream(&format!("/Length1 {}", file.len()), &file),
        stream("", cmap.as_bytes()),
        gid_map,
    ]
}

/// A compressed stream object with `extra` entries in its dictionary.
fn stream(extra: &str, data: &[u8]) -> Vec<u8> {
    let z = miniz_oxide::deflate::compress_to_vec_zlib(data, 6);
    let sep = if extra.is_empty() { "" } else { " " };
    [format!("<< /Length {} /Filter /FlateDecode{sep}{extra} >>\nstream\n", z.len()).into_bytes(), z, b"\nendstream".to_vec()].concat()
}

/// A number for the page: two decimals at most, no trailing zeros.
fn num(v: f32) -> String {
    trim(if v.is_finite() { format!("{v:.2}") } else { "0".into() })
}

/// A colour component, 0 to 1.
fn unit(v: u8) -> String {
    trim(format!("{:.3}", f32::from(v) / 255.0))
}

fn trim(s: String) -> String {
    let t = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if t.is_empty() || t == "-0" { "0".into() } else { t.to_string() }
}

/// The operator that sets the colour of what follows. A grey is written as one, so a figure in
/// black and white has no colour in it and prints with black toner alone.
fn ink(c: Rgba, stroke: bool) -> String {
    if c.0 == c.1 && c.1 == c.2 {
        format!("{} {}", unit(c.0), if stroke { "G" } else { "g" })
    } else {
        format!("{} {} {} {}", unit(c.0), unit(c.1), unit(c.2), if stroke { "RG" } else { "rg" })
    }
}

/// UTF-16 (big-endian) in hex, with the byte order mark a text string starts with if `bom`.
fn utf16_hex(s: &str, bom: bool) -> String {
    let mut out = String::from(if bom { "FEFF" } else { "" });
    for u in s.encode_utf16() {
        let _ = write!(out, "{u:04X}");
    }
    out
}

/// A string literal's body: ASCII only, with the brackets and backslash escaped.
fn literal(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii)
        .map(|c| match c {
            '(' | ')' | '\\' => format!("\\{c}"),
            c => c.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figure::{self, Cursor, CursorAxis, Figure, Look, Note, NoteKind, Role, Samples, Style, Trace};
    use std::sync::Arc;

    fn figure() -> Figure {
        let t: Vec<f64> = (0..400).map(|i| i as f64 * 1e-5).collect();
        let v: Vec<f64> = t.iter().map(|t| 1.0 - (-t / 1.2e-3).exp()).collect();
        let mut fig = Figure { title: "Step (τ = 1.2 ms)".into(), style: Style::Plot, source: "DSO2D15 · test".into(), ..Figure::default() };
        fig.traces.push(Trace { name: "Vout".into(), role: Role::Ch1, data: Arc::new(Samples { x: t, y: v }), ..Trace::default() });
        fig.fit();
        fig.cursors.push(Cursor { axis: CursorAxis::X, at: 1.2e-3, ..Cursor::default() });
        fig.notes.push(Note { kind: NoteKind::Arrow, a: [2e-3, 0.3], b: [1.2e-3, 0.63], text: "63 %".into(), ..Note::default() });
        fig.notes.push(Note { kind: NoteKind::Ellipse, a: [3e-3, 0.8], b: [3.5e-3, 0.9], ..Note::default() });
        fig
    }

    #[test]
    fn a_figure_becomes_a_vector_pdf() {
        for face in [Face::Sans, Face::Serif] {
            let fig = Figure { face, ..figure() };
            let scene = figure::render(&fig, &Look::light());
            let pdf = write(&scene, &fig.title, 16.0);
            assert!(pdf.starts_with(b"%PDF-1.4") && pdf.ends_with(b"%%EOF\n"));
            let text = String::from_utf8_lossy(&pdf);
            // the page is as wide as the figure prints (16 cm), the fonts are embedded subsets
            let media = &text[text.find("/MediaBox [0 0 ").unwrap() + 15..];
            let size: Vec<f32> = media[..media.find(']').unwrap()].split(' ').map(|v| v.parse().unwrap()).collect();
            assert!((size[0] - 453.543).abs() < 0.01 && (size[1] - 255.118).abs() < 0.01, "{size:?}");
            assert!(text.contains("/Subtype /Type0") && text.contains("/FontFile2") && text.contains("/ToUnicode"));
            let serif = text.contains("+LiberationSerif");
            assert_eq!(serif, face == Face::Serif);
            // the mark stays in Geist; the link is clickable
            assert!(text.contains("+Geist-"));
            assert!(text.contains("/URI (https://github.com/bugragungoz)"));
            // the title is the document's, in UTF-16
            assert!(text.contains(&format!("/Title <{}>", utf16_hex("Step (τ = 1.2 ms)", true))));
            // a subset is far smaller than the fonts
            assert!(pdf.len() < 200_000, "{}", pdf.len());
            // every object the cross-reference table names starts where it says (in bytes: the
            // compressed streams are not text)
            let tail = String::from_utf8(pdf[pdf.len() - 40..].to_vec()).unwrap();
            let xref: usize = tail[tail.rfind("startxref\n").unwrap() + 10..].lines().next().unwrap().parse().unwrap();
            assert!(pdf[xref..].starts_with(b"xref\n"));
            let table = String::from_utf8_lossy(&pdf[xref..]);
            let mut objects = 0;
            for (n, line) in table.lines().skip(3).take_while(|l| l.ends_with(" n ")).enumerate() {
                let at: usize = line[..10].parse().unwrap();
                assert!(pdf[at..].starts_with(format!("{} 0 obj", n + 1).as_bytes()), "object {}", n + 1);
                objects += 1;
            }
            assert!(objects >= 5 + 6 * 2, "{objects}");
        }
    }

    #[test]
    fn a_figure_in_black_and_white_has_no_colour() {
        let page = |look: &Look| -> String {
            let pdf = write(&figure::render(&figure(), look), "", 16.0);
            let find = |s: &[u8], from: usize| pdf[from..].windows(s.len()).position(|w| w == s).unwrap() + from;
            // the page's content is object 4
            let from = find(b"stream\n", find(b"\n4 0 obj", 0)) + 7;
            String::from_utf8(miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[from..find(b"\nendstream", from)]).unwrap()).unwrap()
        };
        let count = |s: &str, ops: [&str; 2]| s.split_whitespace().filter(|w| ops.contains(w)).count();
        let black = page(&Look::black());
        assert_eq!(count(&black, ["rg", "RG"]), 0);
        assert!(count(&black, ["g", "G"]) > 20);
        assert!(count(&page(&Look::light()), ["rg", "RG"]) > 5);
        assert_eq!((ink(Rgba::rgb(0x000000), false), ink(Rgba::rgb(0xffffff), true)), ("0 g".into(), "1 G".into()));
    }

    #[test]
    fn numbers_and_strings_for_the_page() {
        assert_eq!(num(12.5), "12.5");
        assert_eq!(num(-0.001), "0");
        assert_eq!(num(100.0), "100");
        assert_eq!(num(f32::NAN), "0");
        assert_eq!(unit(255), "1");
        assert_eq!(unit(0), "0");
        assert_eq!(unit(128), "0.502");
        assert_eq!(utf16_hex("µ", false), "00B5");
        assert_eq!(literal("a(b)\\c"), "a\\(b\\)\\\\c");
    }
}
