//! What an exported image says about itself inside the file: title, description, author, the
//! author's page, the program and its repository. PNG files carry it three ways, for the programs
//! that read only one: as EXIF, as XMP and as PNG's own texts; SVG files as `<metadata>`; PDF files
//! in the document's information and as XMP.

use std::fmt::Write as _;

use chrono::{DateTime, Local};

/// The program's repository.
pub const REPO: &str = "https://github.com/bugragungoz/HUSBB";

/// The details written into an image file. Empty ones are left out.
#[derive(Clone, Debug)]
pub struct Card {
    pub title: String,
    /// What is seen: the caption, the values of the table, the scope's settings.
    pub description: String,
    pub author: String,
    /// The author's page.
    pub link: String,
    /// What the image was made of: the instrument and when the record was taken.
    pub source: String,
    pub made: DateTime<Local>,
}

impl Card {
    pub fn new(author: &str, link: &str) -> Card {
        let clean = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        Card { title: String::new(), description: String::new(), author: clean(author), link: clean(link), source: String::new(), made: Local::now() }
    }

    pub fn titled(mut self, title: impl Into<String>, description: impl Into<String>, source: impl Into<String>) -> Card {
        (self.title, self.description, self.source) = (title.into().trim().into(), description.into().trim().into(), source.into().trim().into());
        self
    }

    /// The program that made it, with its version.
    pub fn software() -> String {
        format!("HUSBB {} (HantekUSBBridge)", env!("CARGO_PKG_VERSION"))
    }

    /// The link as an address a program can open.
    fn url(&self) -> String {
        match self.link.as_str() {
            "" => String::new(),
            l if l.contains("://") => l.to_string(),
            l => format!("https://{l}"),
        }
    }

    /// The description with where it comes from: for programs that show one text only.
    pub fn about(&self) -> String {
        let mut lines: Vec<String> = [&self.description, &self.source].into_iter().filter(|s| !s.is_empty()).cloned().collect();
        let by: Vec<String> = [self.author.clone(), self.url()].into_iter().filter(|s| !s.is_empty()).collect();
        if !by.is_empty() {
            lines.push(format!("By {}", by.join(", ")));
        }
        lines.push(format!("Made with {}, {REPO}", Card::software()));
        lines.join("\n")
    }

    /// The RDF of the XMP packet.
    fn rdf(&self) -> String {
        let mut s = String::from(
            "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n<rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\" xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\">\n",
        );
        let alt = |s: &mut String, tag: &str, text: &str| {
            if !text.is_empty() {
                let _ = writeln!(s, "<{tag}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></{tag}>", xml(text));
            }
        };
        alt(&mut s, "dc:title", &self.title);
        alt(&mut s, "dc:description", &self.about());
        if !self.author.is_empty() {
            let _ = writeln!(s, "<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>", xml(&self.author));
        }
        if !self.link.is_empty() {
            let _ = writeln!(s, "<photoshop:Credit>{}</photoshop:Credit>", xml(&self.url()));
        }
        if !self.source.is_empty() {
            let _ = writeln!(s, "<photoshop:Source>{}</photoshop:Source>", xml(&self.source));
        }
        let date = self.made.to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
        let _ = writeln!(s, "<dc:source>{REPO}</dc:source>");
        let _ = writeln!(s, "<xmp:CreatorTool>{}</xmp:CreatorTool>", xml(&Card::software()));
        let _ = writeln!(s, "<pdf:Producer>{}</pdf:Producer>", xml(&Card::software()));
        let _ = writeln!(s, "<xmp:CreateDate>{date}</xmp:CreateDate>\n</rdf:Description>\n</rdf:RDF>");
        s
    }

    /// The XMP packet.
    pub fn xmp(&self) -> String {
        format!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n{}</x:xmpmeta>\n<?xpacket end=\"r\"?>",
            self.rdf()
        )
    }

    /// EXIF, as a little-endian TIFF structure. The `XP` fields are those Windows shows in the
    /// details of a file.
    pub fn exif(&self) -> Vec<u8> {
        const ASCII: u16 = 2;
        const BYTE: u16 = 1;
        let text = |s: &str| (ASCII, s.bytes().filter(|b| *b != 0).chain([0]).collect::<Vec<u8>>());
        let wide = |s: &str| (BYTE, s.encode_utf16().filter(|u| *u != 0).chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>());
        let mut fields: Vec<(u16, (u16, Vec<u8>))> =
            vec![(0x010e, text(&self.about())), (0x0131, text(&Card::software())), (0x0132, text(&self.made.format("%Y:%m:%d %H:%M:%S").to_string()))];
        if !self.author.is_empty() {
            fields.push((0x013b, text(&self.author)));
        }
        if !self.title.is_empty() {
            fields.push((0x9c9b, wide(&self.title)));
        }
        fields.push((0x9c9c, wide(&self.about())));
        if !self.author.is_empty() {
            fields.push((0x9c9d, wide(&self.author)));
        }
        // the header, one directory of 12-byte entries in the order of their tags, then what is
        // longer than the four bytes an entry has room for
        let mut out = b"II*\0\x08\0\0\0".to_vec();
        out.extend((fields.len() as u16).to_le_bytes());
        let mut at = 8 + 2 + 12 * fields.len() + 4;
        let mut rest: Vec<u8> = Vec::new();
        for (tag, (kind, data)) in &fields {
            out.extend(tag.to_le_bytes());
            out.extend(kind.to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            if data.len() <= 4 {
                let mut v = data.clone();
                v.resize(4, 0);
                out.extend(v);
            } else {
                out.extend((at as u32).to_le_bytes());
                rest.extend(data);
                at += data.len();
                if data.len() % 2 == 1 {
                    rest.push(0);
                    at += 1;
                }
            }
        }
        out.extend([0; 4]);
        out.extend(rest);
        out
    }

    /// `png` with these details in it; unchanged when it is no PNG file.
    pub fn in_png(&self, mut png: Vec<u8>) -> Vec<u8> {
        // the signature and the header chunk, which comes first
        const AFTER_HEADER: usize = 33;
        if png.len() < AFTER_HEADER || &png[12..16] != b"IHDR" {
            return png;
        }
        let mut chunks = chunk(b"eXIf", &self.exif());
        chunks.extend(png_text("XML:com.adobe.xmp", &self.xmp(), true));
        let url = self.url();
        let date = self.made.to_rfc2822();
        let (software, about) = (Card::software(), self.about());
        let texts = [
            ("Title", self.title.as_str()),
            ("Author", &self.author),
            ("Description", &about),
            ("Software", &software),
            ("Creation Time", &date),
            ("Source", &self.source),
            ("URL", &url),
            ("Repository", REPO),
        ];
        for (key, text) in texts.into_iter().filter(|(_, t)| !t.is_empty()) {
            chunks.extend(png_text(key, text, false));
        }
        png.splice(AFTER_HEADER..AFTER_HEADER, chunks);
        png
    }

    /// An SVG file with these details after its opening tag.
    pub fn in_svg(&self, mut svg: String) -> String {
        let Some(at) = svg.find("<svg").and_then(|i| svg[i..].find('>').map(|k| i + k + 1)) else { return svg };
        let mut s = String::from("\n");
        if !self.title.is_empty() {
            let _ = writeln!(s, "<title>{}</title>", xml(&self.title));
        }
        let _ = writeln!(s, "<desc>{}</desc>", xml(&self.about()));
        let _ = write!(s, "<metadata>\n{}</metadata>", self.rdf());
        svg.insert_str(at, &s);
        svg
    }
}

/// A PNG chunk with its length and checksum.
pub(crate) fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    out.extend(name);
    out.extend(data);
    out.extend(crc32(&out[4..]).to_be_bytes());
    out
}

/// A text of a PNG file: Latin letters in the chunk every program reads, others as UTF-8.
fn png_text(key: &str, text: &str, utf8: bool) -> Vec<u8> {
    let latin: Option<Vec<u8>> = text.chars().map(|c| u8::try_from(c).ok().filter(|b| *b == b'\n' || (32..127).contains(b) || *b > 160)).collect();
    let mut data = key.as_bytes().to_vec();
    data.push(0);
    match latin.filter(|_| !utf8) {
        Some(l) => {
            data.extend(l);
            chunk(b"tEXt", &data)
        }
        None => {
            // not compressed; no language, no translated keyword
            data.extend([0, 0, 0, 0]);
            data.extend(text.as_bytes());
            chunk(b"iTXt", &data)
        }
    }
}

/// The checksum of PNG chunks, zip files and recordings.
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let (mut c, mut k) = (i as u32, 0);
            while k < 8 {
                c = if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
                k += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    !bytes.iter().fold(!0u32, |c, b| TABLE[((c ^ u32::from(*b)) & 0xff) as usize] ^ (c >> 8))
}

/// Text for an XML file: markup escaped, and without the control characters XML has no place for.
fn xml(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).fold(String::with_capacity(s.len()), |mut out, c| {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> Card {
        Card::new(" bugra ", "github.com/bugragungoz").titled("RC <low-pass> & τ", "V_out over 1 ms.\nşekil 3", "DSO2D15 · 2026-12-24 14:00")
    }

    /// The chunks of a PNG file, each checksum checked.
    fn chunks(png: &[u8]) -> Vec<(String, Vec<u8>)> {
        let (mut at, mut out) = (8, Vec::new());
        while at < png.len() {
            let n = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
            let end = at + 8 + n;
            assert_eq!(png[end..end + 4], crc32(&png[at + 4..end]).to_be_bytes());
            out.push((String::from_utf8(png[at + 4..at + 8].to_vec()).unwrap(), png[at + 8..end].to_vec()));
            at = end + 4;
        }
        out
    }

    #[test]
    fn a_png_carries_who_made_it() {
        use image::ImageEncoder as _;
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png).write_image(&[7u8; 12], 2, 2, image::ExtendedColorType::Rgb8).unwrap();
        let out = card().in_png(png.clone());
        // the picture is the same
        assert_eq!(image::load_from_memory(&out).unwrap().to_rgb8().into_raw(), vec![7u8; 12]);
        let all = chunks(&out);
        assert_eq!((all[0].0.as_str(), all[1].0.as_str(), all.last().unwrap().0.as_str()), ("IHDR", "eXIf", "IEND"));
        let text = |key: &str| -> String {
            let (kind, data) = all.iter().find(|(k, d)| matches!(k.as_str(), "tEXt" | "iTXt") && d.starts_with(&[key.as_bytes(), &[0]].concat())).unwrap();
            String::from_utf8(data[key.len() + if kind == "iTXt" { 5 } else { 1 }..].to_vec()).unwrap()
        };
        assert_eq!(text("Author"), "bugra");
        assert_eq!(text("URL"), "https://github.com/bugragungoz");
        assert_eq!(text("Repository"), REPO);
        assert_eq!(text("Title"), "RC <low-pass> & τ");
        assert!(text("Description").contains("şekil 3"));
        let xmp = text("XML:com.adobe.xmp");
        assert!(xmp.contains("<rdf:li>bugra</rdf:li>") && xmp.contains("RC &lt;low-pass&gt; &amp; τ"));
        assert!(resvg::usvg::roxmltree::Document::parse(&xmp[xmp.find("<x:").unwrap()..xmp.find("<?xpacket end").unwrap()]).is_ok());
        assert_eq!(card().in_png(b"not a png".to_vec()), b"not a png");
    }

    #[test]
    fn exif_reads_back() {
        let e = card().exif();
        assert_eq!(&e[..8], b"II*\0\x08\0\0\0");
        let u16_at = |i: usize| u16::from_le_bytes([e[i], e[i + 1]]);
        let u32_at = |i: usize| u32::from_le_bytes(e[i..i + 4].try_into().unwrap()) as usize;
        let fields: Vec<(u16, &[u8])> = (0..u16_at(8) as usize)
            .map(|i| {
                let at = 10 + 12 * i;
                let (n, off) = (u32_at(at + 4), u32_at(at + 8));
                (u16_at(at), if n <= 4 { &e[at + 8..at + 8 + n] } else { &e[off..off + n] })
            })
            .collect();
        assert!(fields.windows(2).all(|w| w[0].0 < w[1].0), "the tags are in order");
        let of = |tag: u16| fields.iter().find(|f| f.0 == tag).unwrap().1;
        assert_eq!(of(0x013b), b"bugra\0");
        assert!(String::from_utf8_lossy(of(0x010e)).contains(REPO));
        let wide: Vec<u16> = of(0x9c9b).as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        assert_eq!(String::from_utf16(&wide).unwrap(), "RC <low-pass> & τ\0");
    }

    #[test]
    fn an_svg_stays_an_svg() {
        let svg = card().in_svg("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\">\n<rect width=\"4\" height=\"4\"/>\n</svg>\n".into());
        let doc = resvg::usvg::roxmltree::Document::parse(&svg).unwrap();
        let text = |tag: &str| doc.descendants().find(|n| n.tag_name().name() == tag).and_then(|n| n.text()).unwrap().to_string();
        assert_eq!(text("title"), "RC <low-pass> & τ");
        assert!(text("desc").contains("By bugra, https://github.com/bugragungoz"));
        assert!(resvg::usvg::Tree::from_str(&svg, &Default::default(), &Default::default()).is_ok());
        // without an author nothing is made up
        let none = Card::new("", "").about();
        assert!(!none.contains("By ") && none.contains(REPO));
    }
}
