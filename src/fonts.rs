//! The bundled fonts: Geist for text and JetBrains Mono for numbers, and Liberation Serif (the
//! metrics of Times New Roman) for figures set in a serif face. The window, the figures and the
//! files exported from them all use these, so a figure looks the same everywhere.
//!
//! The Geist files here differ from the published ones in one entry of their character map: they
//! gave the small omega the capital's glyph, so "ω = 2πf" read "Ω = 2πf". Without the entry
//! it comes from the fallback, like most of the Greek letters.

use std::cell::Cell;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU16, Ordering};

use serde::{Deserialize, Serialize};

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider;
use skrifa::raw::tables::gpos::{PairPos, PositionSubtables};
use skrifa::raw::tables::layout::ClassDef;
use skrifa::{FontRef, GlyphId16, MetadataProvider, Tag};

pub static GEIST_REGULAR: &[u8] = include_bytes!("../assets/fonts/Geist-Regular.ttf");
pub static GEIST_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Geist-Medium.ttf");
pub static GEIST_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Geist-SemiBold.ttf");
pub static MONO_REGULAR: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
pub static MONO_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-SemiBold.ttf");
pub static SERIF_REGULAR: &[u8] = include_bytes!("../assets/fonts/LiberationSerif-Regular.ttf");
pub static SERIF_BOLD: &[u8] = include_bytes!("../assets/fonts/LiberationSerif-Bold.ttf");

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Font {
    Regular,
    Medium,
    Bold,
    Mono,
    MonoBold,
    Serif,
    SerifBold,
}

impl Font {
    pub const ALL: [Font; 7] = [Font::Regular, Font::Medium, Font::Bold, Font::Mono, Font::MonoBold, Font::Serif, Font::SerifBold];

    pub fn data(self) -> &'static [u8] {
        match self {
            Font::Regular => GEIST_REGULAR,
            Font::Medium => GEIST_MEDIUM,
            Font::Bold => GEIST_SEMIBOLD,
            Font::Mono => MONO_REGULAR,
            Font::MonoBold => MONO_SEMIBOLD,
            Font::Serif => SERIF_REGULAR,
            Font::SerifBold => SERIF_BOLD,
        }
    }

    /// The family the font file names itself by.
    pub fn family(self) -> &'static str {
        match self {
            Font::Mono | Font::MonoBold => "JetBrains Mono",
            Font::Serif | Font::SerifBold => "Liberation Serif",
            _ => "Geist",
        }
    }

    /// The PostScript name, as a PDF names the embedded font.
    pub fn ps_name(self) -> &'static str {
        match self {
            Font::Regular => "Geist-Regular",
            Font::Medium => "Geist-Medium",
            Font::Bold => "Geist-SemiBold",
            Font::Mono => "JetBrainsMono-Regular",
            Font::MonoBold => "JetBrainsMono-SemiBold",
            Font::Serif => "LiberationSerif",
            Font::SerifBold => "LiberationSerif-Bold",
        }
    }

    /// The families an SVG asks for: the bundled font, then look-alikes a computer without it
    /// has (Liberation Serif has the very metrics of Times New Roman, so the layout holds).
    pub fn css_family(self) -> &'static str {
        match self {
            Font::Mono | Font::MonoBold => "'JetBrains Mono', Consolas, Menlo, monospace",
            Font::Serif | Font::SerifBold => "'Liberation Serif', 'Times New Roman', Times, serif",
            _ => "Geist, 'Segoe UI', Helvetica, Arial, sans-serif",
        }
    }

    /// The font that draws the characters this one lacks (Greek in Geist, for instance).
    pub fn fallback(self) -> Font {
        match self {
            Font::Regular | Font::Medium | Font::Serif => Font::Mono,
            Font::Bold | Font::SerifBold => Font::MonoBold,
            Font::Mono => Font::Regular,
            Font::MonoBold => Font::Bold,
        }
    }

    pub fn weight(self) -> u16 {
        match self {
            Font::Regular | Font::Mono | Font::Serif => 400,
            Font::Medium => 500,
            Font::Bold | Font::MonoBold => 600,
            Font::SerifBold => 700,
        }
    }

    /// This font in the face set by [`with_face`]: in the serif face every text and number
    /// font becomes Liberation Serif, bold ones its bold.
    pub fn in_face(self) -> Font {
        match (FACE.get(), self) {
            (Face::Serif, Font::Regular | Font::Medium | Font::Mono) => Font::Serif,
            (Face::Serif, Font::Bold | Font::MonoBold) => Font::SerifBold,
            _ => self,
        }
    }
}

/// The typeface of a figure.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum Face {
    /// Geist for words, JetBrains Mono for numbers: the look of the app.
    #[default]
    Sans,
    /// Liberation Serif throughout, to sit in a report set in Times New Roman.
    Serif,
}

impl Face {
    pub const ALL: [Face; 2] = [Face::Sans, Face::Serif];

    pub fn label(self) -> &'static str {
        match self {
            Face::Sans => "Sans",
            Face::Serif => "Serif",
        }
    }
}

thread_local! {
    static FACE: Cell<Face> = const { Cell::new(Face::Sans) };
}

/// Runs `f` with `face` as the face fonts are measured and drawn in (see [`Font::in_face`]).
pub fn with_face<R>(face: Face, f: impl FnOnce() -> R) -> R {
    struct Restore(Face);
    impl Drop for Restore {
        fn drop(&mut self) {
            FACE.set(self.0);
        }
    }
    let _restore = Restore(FACE.replace(face));
    f()
}

/// Metrics in ems.
struct Metrics {
    ascent: f32,
    descent: f32,
    cap: f32,
    /// Advance of the characters below U+0300 (0 where the font has none).
    advance: Vec<f32>,
    /// How pairs of letters close up; none in a font where all are as wide.
    kern: Option<Kern>,
}

/// Characters past the table are measured on demand.
const TABLE: u32 = 0x300;

fn load(font: Font) -> Metrics {
    let Ok(f) = FontRef::new(font.data()) else {
        return Metrics { ascent: 0.95, descent: 0.25, cap: 0.7, advance: Vec::new(), kern: None };
    };
    let m = f.metrics(Size::unscaled(), LocationRef::default());
    let em = f32::from(m.units_per_em.max(1));
    let map = f.charmap();
    let glyphs = f.glyph_metrics(Size::unscaled(), LocationRef::default());
    let advance = (0..TABLE).map(|c| map.map(c).and_then(|g| glyphs.advance_width(g)).unwrap_or(0.0) / em).collect();
    Metrics { ascent: m.ascent / em, descent: -m.descent / em, cap: m.cap_height.unwrap_or(m.ascent * 0.7) / em, advance, kern: Kern::of(&f) }
}

/// The kerning of a font: how much closer (or further apart) some pairs of letters stand than
/// their widths have them, "To" or "V.", so that all gaps look alike.
struct Kern {
    /// The lookups of the font's `kern` feature for Latin text.
    lookups: Vec<u16>,
    /// The pairs of common characters met so far: 0 before, then the value in font units plus
    /// [`Kern::ZERO`].
    met: Vec<AtomicU16>,
    em: f32,
}

impl Kern {
    const ZERO: i32 = 0x4000;
    /// Common characters: ASCII, Latin-1 and the letters of the European languages.
    const COMMON: usize = 95 + 224;

    fn slot(c: char) -> Option<usize> {
        match c as usize {
            c @ 0x20..0x7f => Some(c - 0x20),
            c @ 0xa0..0x180 => Some(c - 0xa0 + 95),
            _ => None,
        }
    }

    fn of(f: &FontRef) -> Option<Kern> {
        let gpos = f.gpos().ok()?;
        let scripts = gpos.script_list().ok()?;
        let latin = scripts.script_records().iter().find(|r| r.script_tag() == Tag::new(b"latn"))?.script(scripts.offset_data()).ok()?;
        let features = gpos.feature_list().ok()?;
        let mut lookups = Vec::new();
        for i in latin.default_lang_sys()?.ok()?.feature_indices() {
            let r = features.feature_records().get(usize::from(i.get()))?;
            if r.feature_tag() == Tag::new(b"kern") {
                lookups.extend(r.feature(features.offset_data()).ok()?.lookup_list_indices().iter().map(|i| i.get()));
            }
        }
        lookups.sort_unstable();
        lookups.dedup();
        let em = f32::from(f.metrics(Size::unscaled(), LocationRef::default()).units_per_em.max(1));
        let met = std::iter::repeat_with(|| AtomicU16::new(0)).take(Kern::COMMON * Kern::COMMON).collect();
        (!lookups.is_empty()).then_some(Kern { lookups, met, em })
    }

    /// The kerning between `a` and `b` in ems.
    fn between(&self, font: Font, a: char, b: char) -> f32 {
        let units = match (Kern::slot(a), Kern::slot(b)) {
            (Some(i), Some(j)) => {
                let cell = &self.met[i * Kern::COMMON + j];
                match cell.load(Ordering::Relaxed) {
                    0 => {
                        let v = self.read(font, a, b).clamp(1 - Kern::ZERO, Kern::ZERO);
                        cell.store((v + Kern::ZERO) as u16, Ordering::Relaxed);
                        v
                    }
                    v => i32::from(v) - Kern::ZERO,
                }
            }
            _ => self.read(font, a, b),
        };
        units as f32 / self.em
    }

    /// The same from the font's tables, in font units.
    fn read(&self, font: Font, a: char, b: char) -> i32 {
        let read = || {
            let f = FontRef::new(font.data()).ok()?;
            let map = f.charmap();
            let glyph = |c| GlyphId16::try_from(map.map(c)?).ok();
            let (a, b) = (glyph(a)?, glyph(b)?);
            let lookups = f.gpos().ok()?.lookup_list().ok()?;
            let mut sum = 0;
            for i in &self.lookups {
                let Ok(PositionSubtables::Pair(tables)) = lookups.lookups().get(usize::from(*i)).ok()?.subtables() else { continue };
                // the first of a lookup's tables that knows the pair counts
                for t in tables.iter().flatten() {
                    let found = match t {
                        PairPos::Format1(t) => t.coverage().ok()?.get(a).and_then(|i| {
                            let set = t.pair_sets().get(usize::from(i)).ok()?;
                            let r = set.pair_value_records().iter().flatten().find(|r| r.second_glyph() == b)?;
                            Some(r.value_record1().x_advance())
                        }),
                        PairPos::Format2(t) => t.coverage().ok()?.get(a).map(|_| {
                            let class = |d: Result<ClassDef, _>, g: GlyphId16| d.map_or(0, |d| usize::from(d.get(g)));
                            let row = t.class1_records().get(class(t.class_def1(), a)).ok()?;
                            let r = row.class2_records().get(class(t.class_def2(), b)).ok()?;
                            r.value_record1().x_advance()
                        }),
                    };
                    if let Some(v) = found {
                        sum += i32::from(v.unwrap_or(0));
                        break;
                    }
                }
            }
            Some(sum)
        };
        read().unwrap_or(0)
    }
}

/// How much further apart `a` and `b` stand in `font` than their widths have them, in ems
/// (closer: negative).
fn kerning(font: Font, a: char, b: char) -> f32 {
    METRICS[font as usize].kern.as_ref().map_or(0.0, |k| k.between(font, a, b))
}

static METRICS: LazyLock<Vec<Metrics>> = LazyLock::new(|| Font::ALL.into_iter().map(load).collect());

/// Advance of `c` in `font`, in ems, if the font has it.
fn own_advance(font: Font, c: char) -> Option<f32> {
    let m = &METRICS[font as usize];
    if (c as u32) < TABLE {
        return m.advance.get(c as usize).copied().filter(|a| *a > 0.0);
    }
    FontRef::new(font.data()).ok().and_then(|f| {
        let em = f32::from(f.metrics(Size::unscaled(), LocationRef::default()).units_per_em.max(1));
        let g = f.charmap().map(c)?;
        f.glyph_metrics(Size::unscaled(), LocationRef::default()).advance_width(g).map(|a| a / em)
    })
}

/// The font has a glyph for `c`.
pub fn covers(font: Font, c: char) -> bool {
    own_advance(font, c).is_some()
}

/// The font that draws `c` in a text set in `font`.
fn drawn_in(font: Font, c: char) -> Font {
    if c.is_whitespace() || covers(font, c) || !covers(font.fallback(), c) { font } else { font.fallback() }
}

fn advance_of(font: Font, c: char) -> f32 {
    own_advance(font, c).or_else(|| own_advance(font.fallback(), c)).unwrap_or(if matches!(font, Font::Mono | Font::MonoBold) { 0.6 } else { 0.55 })
}

/// The gap between a number and its unit: a narrow no-break space. A whole space of a monospaced
/// font is as wide as a digit and pulls them apart.
pub const NARROW: char = '\u{202f}';

/// Its width in ems.
const NARROW_EM: f32 = 0.26;

/// How a character stands on its line.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Level {
    /// Its size as a part of the line's.
    scale: f32,
    /// How far its baseline is above the line's, in ems of the line.
    rise: f32,
    /// In how many scripts it is, one within the other, and whether the innermost is a power.
    depth: u8,
    power: bool,
}

impl Level {
    const BASE: Level = Level { scale: 1.0, rise: 0.0, depth: 0, power: false };

    /// What stands below this, or above it as a power. A third script within two gets no smaller.
    fn script(self, power: bool) -> Level {
        Level {
            scale: if self.depth < 2 { 0.72 * self.scale } else { self.scale },
            rise: self.rise + if power { 0.36 } else { -0.17 } * self.scale,
            depth: self.depth.saturating_add(1),
            power,
        }
    }
}

/// Pasted text can have the signs for ohm, kelvin and ångström, which are the letters Ω, K and Å
/// again and which few fonts have.
fn letter(c: char) -> char {
    match c {
        '\u{2126}' => '\u{3a9}',
        '\u{212a}' => 'K',
        '\u{212b}' => '\u{c5}',
        c => c,
    }
}

/// The character that a subscript or superscript of Unicode (`₀`, `⁻`) is a small one of, and
/// whether it is a power. The fonts lack many of them, and Geist's `₀` has a stroke through it.
fn small(c: char) -> Option<(char, bool)> {
    const BELOW: &str = "\u{208a}+\u{208b}\u{2212}\u{208c}=\u{208d}(\u{208e})\u{2090}a\u{2091}e\u{2092}o\u{2093}x\u{2095}h\u{2096}k\u{2097}l\u{2098}m\u{2099}n\u{209a}p\u{209b}s\u{209c}t\u{1d62}i\u{2c7c}j\u{1d63}r\u{1d64}u\u{1d65}v";
    const ABOVE: &str = "\u{b9}1\u{b2}2\u{b3}3\u{207a}+\u{207b}\u{2212}\u{207c}=\u{207d}(\u{207e})\u{207f}n\u{2071}i";
    let digit = |from: u32| char::from_digit(c as u32 - from, 10);
    let of = |pairs: &str| {
        let mut it = pairs.chars();
        std::iter::from_fn(|| Some((it.next()?, it.next()?))).find(|p| p.0 == c).map(|p| p.1)
    };
    match c {
        ..'\u{b2}' => None,
        '\u{2080}'..='\u{2089}' => digit(0x2080).map(|d| (d, false)),
        '\u{2070}' | '\u{2074}'..='\u{2079}' => digit(0x2070).map(|d| (d, true)),
        '\u{b2}'..='\u{b9}' | '\u{1d62}'..='\u{1d65}' | '\u{2071}'..='\u{209c}' | '\u{2c7c}' => of(BELOW).map(|d| (d, false)).or_else(|| of(ABOVE).map(|d| (d, true))),
        _ => None,
    }
}

/// Hands each character of `text` to `f` with its level. Formula symbols get their subscripts and
/// powers their superscripts: `V_out`, `f_c`, `R_1C_1` (one letter, and letters or digits after
/// it; before it may stand a number or a Greek letter, `2πf_c`), `10^-6`, `x^2`, `e^x`, and with
/// braces anything at all, also scripts within a script: `V_{CE(sat)}`, `e^{-t/τ_1}`. Those of
/// Unicode (`t₀`, `10⁻⁶`) are set the same way. Names with underscores (`ch1_V`, `my_file`,
/// `x_per_div`) stay as they are, and so does what follows a backslash (`V\_out`).
fn each(text: &str, mut f: impl FnMut(char, Level)) {
    if !text.contains(|c: char| matches!(c, '_' | '^' | '\\') || small(c).is_some()) {
        text.chars().for_each(|c| f(letter(c), Level::BASE));
        return;
    }
    set(&text.chars().collect::<Vec<char>>(), Level::BASE, &mut f);
}

/// [`each`] for a piece of a text that stands at level `at`.
fn set(c: &[char], at: Level, f: &mut dyn FnMut(char, Level)) {
    let greek = |c: char| ('\u{370}'..='\u{3ff}').contains(&c);
    let word = |i: usize| c.get(i).is_some_and(|c| c.is_alphanumeric());
    let run = |from: usize, is: fn(&char) -> bool| from + c[from.min(c.len())..].iter().take_while(|c| is(c)).count();
    // the brace that closes the one before `from`
    let closing = |from: usize| {
        let mut open = 0usize;
        c[from..].iter().position(|c| match c {
            '}' if open == 0 => true,
            '}' => {
                open -= 1;
                false
            }
            _ => {
                open += usize::from(*c == '{');
                false
            }
        })
    };
    // a hyphen in a power is a minus sign
    let own = |ch: char| if ch == '-' && at.power { '\u{2212}' } else { letter(ch) };
    // where the symbol at hand can start: at the text's start, after a script, after a sign
    let mut fresh = 0;
    let mut i = 0;
    while i < c.len() {
        if let Some((_, power)) = small(c[i]) {
            let end = i + c[i..].iter().take_while(|c| small(**c).is_some_and(|s| s.1 == power)).count();
            // the fonts have ² and ³ to go with their letters
            let plain = c[i..end].iter().all(|c| matches!(c, '\u{b9}' | '\u{b2}' | '\u{b3}'));
            for ch in &c[i..end] {
                match small(*ch).filter(|_| !plain) {
                    Some((ch, _)) => f(ch, at.script(power)),
                    None => f(*ch, at),
                }
            }
            (i, fresh) = (end, end);
            continue;
        }
        let power = match c[i] {
            '\\' if matches!(c.get(i + 1), Some('_' | '^' | '\\')) => {
                f(c[i + 1], at);
                i += 2;
                continue;
            }
            '_' if i > 0 => Some(false),
            '^' if i > 0 && !c[i - 1].is_whitespace() => Some(true),
            _ => None,
        };
        // what the script takes, and where the text goes on
        let script: Option<(usize, usize, usize)> = if power.is_none() {
            None
        } else if c.get(i + 1) == Some(&'{') {
            closing(i + 2).filter(|n| *n > 0).map(|n| (i + 2, i + 2 + n, i + 3 + n))
        } else if power == Some(true) {
            let signed = i + 1 + usize::from(matches!(c.get(i + 1), Some('-' | '+' | '\u{2212}')));
            let end = run(signed, char::is_ascii_digit);
            if end > signed { Some((i + 1, end, end)) } else { (word(i + 1) && !word(i + 2)).then_some((i + 1, i + 2, i + 2)) }
        } else {
            // one letter before it, that starts a symbol; a number may stand before that
            let digits = c[fresh.min(i - 1)..i - 1].iter().rev().take_while(|c| c.is_ascii_digit()).count();
            let from = i - 1 - digits;
            let symbol = c[i - 1].is_alphabetic() && (from == fresh || from == 0 || greek(c[from - 1]) || !word(from - 1) && c[from - 1] != '_');
            let end = if c.get(i + 1).is_some_and(char::is_ascii_digit) { run(i + 1, char::is_ascii_digit) } else { run(i + 1, |c| c.is_alphanumeric()) };
            // not a name like x_per_div or a_b.csv
            let name = c.get(end) == Some(&'_') || c.get(end) == Some(&'.') && word(end + 1);
            (symbol && end > i + 1 && !name).then_some((i + 1, end, end))
        };
        match script {
            Some((from, to, next)) => {
                set(&c[from..to], at.script(power == Some(true)), f);
                (i, fresh) = (next, next);
            }
            None => {
                f(own(c[i]), at);
                i += 1;
            }
        }
    }
}

/// Width of one line of `text` at `size` pixels, as [`runs`] sets it.
pub fn width(text: &str, size: f32, font: Font) -> f32 {
    let font = font.in_face();
    let mut w = 0.0;
    let mut before: Option<(char, Font, Level)> = None;
    each(text, |c, level| {
        if c == NARROW {
            w += NARROW_EM * level.scale;
            before = None;
            return;
        }
        let f = drawn_in(font, c);
        let kern = before.filter(|b| (b.1, b.2) == (f, level)).map_or(0.0, |b| kerning(f, b.0, c));
        w += (kern + advance_of(font, c)) * level.scale;
        before = Some((c, f, level));
    });
    w * size
}

/// A piece of a line of text in one font, and where it stands on the line.
#[derive(Clone, PartialEq, Debug)]
pub struct Run {
    pub font: Font,
    pub text: String,
    /// Its size, as a part of the line's.
    pub scale: f32,
    /// Where it starts, how wide it is and how far it is raised above the line's baseline, in
    /// ems of the line.
    pub x: f32,
    pub width: f32,
    pub rise: f32,
}

impl Run {
    /// Its characters, each with the kerning before it in ems of its size.
    pub fn kerned(&self) -> impl Iterator<Item = (char, f32)> {
        let mut before = None;
        self.text.chars().map(move |c| (c, before.replace(c).map_or(0.0, |b| kerning(self.font, b, c))))
    }

    /// Its characters, each with where it starts on the line, in ems of the line.
    pub fn places(&self) -> impl Iterator<Item = (char, f32)> {
        let mut x = self.x;
        self.kerned().map(move |(c, kern)| {
            let at = x + kern * self.scale;
            x = at + advance_of(self.font, c) * self.scale;
            (c, at)
        })
    }
}

/// A step of a letter's outline: points in ems from the start of its baseline, y up.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Move([f32; 2]),
    Line([f32; 2]),
    Quad([[f32; 2]; 2]),
    Cubic([[f32; 2]; 3]),
    Close,
}

/// The outline of `c` as `font` draws it.
pub fn outline(font: Font, c: char) -> Vec<Step> {
    struct Pen(Vec<Step>, f32);
    impl OutlinePen for Pen {
        fn move_to(&mut self, x: f32, y: f32) {
            self.0.push(Step::Move([x / self.1, y / self.1]));
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.0.push(Step::Line([x / self.1, y / self.1]));
        }
        fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
            self.0.push(Step::Quad([[cx / self.1, cy / self.1], [x / self.1, y / self.1]]));
        }
        fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
            self.0.push(Step::Cubic([[ax / self.1, ay / self.1], [bx / self.1, by / self.1], [x / self.1, y / self.1]]));
        }
        fn close(&mut self) {
            self.0.push(Step::Close);
        }
    }
    let Ok(f) = FontRef::new(font.data()) else { return Vec::new() };
    let em = f32::from(f.metrics(Size::unscaled(), LocationRef::default()).units_per_em.max(1));
    let mut pen = Pen(Vec::new(), em);
    if let Some(g) = f.charmap().map(c).and_then(|g| f.outline_glyphs().get(g)) {
        // what a damaged glyph drew before its fault is of no use
        if g.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut pen).is_err() {
            pen.0.clear();
        }
    }
    pen.0
}

/// `text` cut into runs: of the font and of its fallback, for the characters the font lacks, and
/// of the line and its subscripts and superscripts.
pub fn runs(text: &str, font: Font) -> Vec<Run> {
    let font = font.in_face();
    let mut out: Vec<(Run, Level)> = Vec::new();
    let mut x = 0.0;
    // the next character starts a run of its own
    let mut cut = false;
    each(text, |c, level| {
        if c == NARROW {
            // the text keeps a space there, for whoever copies it
            if let Some((r, _)) = out.last_mut() {
                r.text.push(' ');
            }
            x += NARROW_EM * level.scale;
            cut = true;
            return;
        }
        let f = drawn_in(font, c);
        let mut w = advance_of(font, c) * level.scale;
        match out.last_mut() {
            Some((r, l)) if r.font == f && *l == level && !cut => {
                w += r.text.chars().next_back().map_or(0.0, |b| kerning(f, b, c)) * level.scale;
                r.text.push(c);
                r.width += w;
            }
            _ => out.push((Run { font: f, text: c.to_string(), scale: level.scale, x, width: w, rise: level.rise }, level)),
        }
        x += w;
        cut = false;
    });
    out.into_iter().map(|(r, _)| r).collect()
}

/// Height above the baseline of the tallest glyphs.
pub fn ascent(size: f32, font: Font) -> f32 {
    METRICS[font.in_face() as usize].ascent * size
}

/// Depth below the baseline (positive).
pub fn descent(size: f32, font: Font) -> f32 {
    METRICS[font.in_face() as usize].descent * size
}

/// Height of capital letters: text is centred on half of it.
pub fn cap_height(size: f32, font: Font) -> f32 {
    METRICS[font.in_face() as usize].cap * size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_and_capital_letters_differ() {
        for f in Font::ALL {
            let font = FontRef::new(f.data()).unwrap();
            let glyph = |c: char| font.charmap().map(c);
            for (small, capital) in "αβγδεζηθικλμνξοπρστυφχψω".chars().zip("ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩ".chars()) {
                assert!(glyph(small).is_none() || glyph(small) != glyph(capital), "{small} looks like {capital} in {f:?}");
            }
        }
        assert!(!covers(Font::Regular, 'ω') && covers(Font::Regular.fallback(), 'ω'));
        // the ohm sign of pasted text is the letter
        assert_eq!(runs("1 k\u{2126}", Font::Regular), runs("1 kΩ", Font::Regular));
        // the words of a Turkish report are in the fonts themselves
        for f in Font::ALL {
            assert!("çğıöşüÇĞİÖŞÜâîû".chars().all(|c| covers(f, c)), "{f:?}");
        }
    }

    #[test]
    fn metrics_come_from_the_fonts() {
        // the mono font has one advance for every character
        let w = width("0123456789", 10.0, Font::Mono);
        assert!((w - 10.0 * width("0", 10.0, Font::Mono)).abs() < 1e-3);
        assert!(w > 50.0 && w < 70.0, "{w}");
        // proportional: W is wider than i
        assert!(width("W", 20.0, Font::Regular) > width("i", 20.0, Font::Regular) * 2.0);
        assert!(width("Bold", 20.0, Font::Bold) >= width("Bold", 20.0, Font::Regular));
        let (a, d, c) = (ascent(100.0, Font::Regular), descent(100.0, Font::Regular), cap_height(100.0, Font::Regular));
        assert!(a > c && c > 50.0 && d > 10.0, "{a} {c} {d}");
        // µ and Ω are in the table, ↑ is measured on demand
        assert!(width("µΩ↑", 12.0, Font::Regular) > 0.0);
        // Greek comes from the mono font, in a run of its own
        let r = runs("τ = 160 µs", Font::Regular);
        assert_eq!((r[0].font, r[0].text.as_str()), (Font::Mono, "τ"));
        assert_eq!(r.last().unwrap().font, Font::Regular);
        // the runs lie end to end, over the width of the line
        assert!((r[1].x - r[0].width).abs() < 1e-6);
        assert!((r[r.len() - 1].x + r[r.len() - 1].width - width("τ = 160 µs", 1.0, Font::Regular)).abs() < 1e-5);
    }

    #[test]
    fn letters_are_kerned_as_a_shaper_does() {
        // the widths HarfBuzz gives, in ems
        for (font, text, ems) in [
            (Font::Regular, "Voltage (V)", 4.949),
            (Font::Regular, "RC low-pass: response to a 1 kHz square wave", 21.242),
            (Font::Regular, "AVATAR To. Ty", 6.268),
            (Font::Regular, "İğne şçö Ğ", 4.803),
            (Font::Bold, "Frekans yanıtı: Çıkış / Giriş", 12.768),
            (Font::Serif, "Voltage (V)", 4.6748),
            (Font::Serif, "AVATAR To. Ty", 6.5137),
            (Font::Mono, "AVATAR To. Ty", 7.8),
        ] {
            for _ in 0..2 {
                // read from the font, then remembered
                assert!((width(text, 1.0, font) - ems).abs() < 1e-3, "{text} in {font:?}: {}", width(text, 1.0, font));
            }
            // the runs are as long, and each letter starts where the one before ends
            let r = runs(text, font);
            let [run] = &r[..] else { panic!("{r:?}") };
            assert!((run.width - ems).abs() < 1e-3);
            let places: Vec<(char, f32)> = run.places().collect();
            assert_eq!(places.len(), text.chars().count());
            assert!(places.windows(2).all(|p| p[1].1 > p[0].1), "{places:?}");
        }
        // T and o close up, scripts and other fonts start afresh
        let close = |t: &str| width(t, 1.0, Font::Regular) - t.chars().map(|c| width(&c.to_string(), 1.0, Font::Regular)).sum::<f32>();
        assert!(close("To") < -0.02, "{}", close("To"));
        assert!((width("T_o", 1.0, Font::Regular) - width("T", 1.0, Font::Regular) - 0.72 * width("o", 1.0, Font::Regular)).abs() < 1e-6);
        assert_eq!(close("Tτ"), 0.0);
    }

    #[test]
    fn outlines_are_the_letters() {
        let bounds = |font: Font, c: char| {
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            let mut add = |p: [f32; 2]| b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
            for s in outline(font, c) {
                match s {
                    Step::Move(p) | Step::Line(p) => add(p),
                    Step::Quad(q) => q.into_iter().for_each(&mut add),
                    Step::Cubic(q) => q.into_iter().for_each(&mut add),
                    Step::Close => {}
                }
            }
            b
        };
        for f in Font::ALL {
            // a capital H stands on the line, as high as capitals are, within its width
            let [x0, y0, x1, y1] = bounds(f, 'H');
            assert!(y0.abs() < 1e-3 && (y1 - cap_height(1.0, f)).abs() < 0.02, "{f:?} {y0} {y1}");
            assert!(x0 >= 0.0 && x1 <= width("H", 1.0, f), "{f:?} {x0} {x1}");
            assert!(bounds(f, 'g')[1] < -0.1);
            assert!(outline(f, ' ').is_empty());
        }
    }

    #[test]
    fn the_serif_face_has_the_metrics_of_times() {
        // Times New Roman: digits half an em; H e l l o = 0.722 + 0.444 + 2 x 0.278 + 0.5 em
        assert!((width("0123456789", 10.0, Font::Serif) - 50.0).abs() < 0.01);
        assert!((width("Hello", 12.0, Font::Serif) - 12.0 * 2.222).abs() < 0.02, "{}", width("Hello", 12.0, Font::Serif));
        // in the serif face every font is measured as the serif one, outside it as before
        let mono = width("1.25 ms", 12.0, Font::Mono);
        let serif = with_face(Face::Serif, || width("1.25 ms", 12.0, Font::Mono));
        assert!((serif - width("1.25 ms", 12.0, Font::Serif)).abs() < 1e-4 && serif < mono, "{serif} {mono}");
        assert_eq!(with_face(Face::Serif, || Font::Bold.in_face()), Font::SerifBold);
        assert_eq!(Font::Bold.in_face(), Font::Bold);
        // Greek and the units are in the serif font itself
        assert!(covers(Font::Serif, 'τ') && covers(Font::Serif, 'Ω') && covers(Font::Serif, 'µ') && covers(Font::Serif, '°'));
        assert_eq!(with_face(Face::Serif, || runs("τ = 160 µs", Font::Regular)).len(), 1);
    }

    #[test]
    fn numbers_stay_in_their_font() {
        // a minus sign from another font would stand at another height and width than its digits
        for font in Font::ALL {
            assert!("\u{2212}1.5 kV·s²×%°µΩ".chars().all(|c| c == ' ' || covers(font, c)), "{font:?}");
        }
        assert_eq!(width("\u{2212}1", 10.0, Font::Mono), width("11", 10.0, Font::Mono));
        // the gap before a unit is narrower than a digit, in a line that still reads with a space
        let r = runs("1.5\u{202f}kHz", Font::Mono);
        assert_eq!(r.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["1.5 ", "kHz"]);
        let gap = r[1].x - r[0].width;
        assert!(gap > 0.2 && gap < 0.3, "{gap}");
        assert!((r[1].x + r[1].width - width("1.5\u{202f}kHz", 1.0, Font::Mono)).abs() < 1e-6);
    }

    #[test]
    fn symbols_get_their_scripts() {
        // what stands on the line, then in brackets what is below and above it
        let set = |text: &str| {
            let (mut out, mut open) = (String::new(), vec![Level::BASE]);
            each(text, |c, level| {
                while open.last() != Some(&level) && open.len() > usize::from(level.depth) {
                    out.push(if open.pop().unwrap().power { '>' } else { ']' });
                }
                if open.last() != Some(&level) {
                    out.push(if level.power { '<' } else { '[' });
                    open.push(level);
                }
                out.push(c);
            });
            out + &open[1..].iter().rev().map(|l| if l.power { '>' } else { ']' }).collect::<String>()
        };
        for (text, want) in [
            ("V_out", "V[out]"),
            ("V_out / V_in", "V[out] / V[in]"),
            ("f_c = 995 Hz", "f[c] = 995 Hz"),
            ("τ = R_1C_1", "τ = R[1]C[1]"),
            ("ΔV_out", "ΔV[out]"),
            ("τ_r (ms)", "τ[r] (ms)"),
            ("f = 1/(2πR_1C_1)", "f = 1/(2πR[1]C[1])"),
            ("cos(2πf_d·(t − t_0))", "cos(2πf[d]·(t − t[0]))"),
            ("2f_s, 0.7V_in, 3dB_m", "2f[s], 0.7V[in], 3dB_m"),
            ("ωL_1", "ωL[1]"),
            ("ab2c_3 x2y_1", "ab2c_3 x2y_1"),
            ("V_{CE(sat)}", "V[CE(sat)]"),
            ("10^-6", "10<\u{2212}6>"),
            ("5\u{d7}10^{-6} A", "5\u{d7}10<\u{2212}6> A"),
            ("x^2 + y^2", "x<2> + y<2>"),
            ("e^x", "e<x>"),
            ("e^{-t/RC}", "e<\u{2212}t/RC>"),
            ("m/s^2", "m/s<2>"),
            // one within the other
            ("V_0·e^{-(t \u{2212} t_0)/τ}", "V[0]·e<\u{2212}(t \u{2212} t[0])/τ>"),
            ("e^{-t/τ_{out}}, V_{C_1}", "e<\u{2212}t/τ[out]>, V[C[1]]"),
            ("e^{x^2}", "e<x<2>>"),
            ("a^{b{c}d}", "a<b{c}d>"),
            // those of Unicode the same way; the fonts' own ² and ³ stay
            ("t\u{2080}, V\u{2098}\u{2090}\u{2093}", "t[0], V[max]"),
            ("10\u{207b}\u{2076} s\u{207b}\u{b9}", "10<\u{2212}6> s<\u{2212}1>"),
            ("m/s\u{b2}, R\u{b2}", "m/s\u{b2}, R\u{b2}"),
            ("e^{-t/t\u{2080}}", "e<\u{2212}t/t[0]>"),
            // names stay as they are
            ("ch1_V", "ch1_V"),
            ("my_file", "my_file"),
            ("x_per_div", "x_per_div"),
            ("a_b.csv", "a_b.csv"),
            ("V_a_b", "V_a_b"),
            ("_x ^y 2^ a_", "_x ^y 2^ a_"),
            ("a^bc", "a^bc"),
            ("V_{", "V_{"),
            ("V_{}", "V_{}"),
            ("V_{a{b}", "V_{a{b}"),
            // and what follows a backslash
            ("V\\_out 10\\^6", "V_out 10^6"),
            ("C:\\data", "C:\\data"),
        ] {
            assert_eq!(set(text), want, "{text}");
        }
        // smaller, below and above the line, and measured so
        let r = runs("V_out^2", Font::Regular);
        assert_eq!(r.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["V", "out", "2"]);
        assert!(r[1].scale < 0.8 && r[1].rise < 0.0 && r[2].rise > 0.0);
        assert!(width("V_out", 10.0, Font::Regular) < width("Vout", 10.0, Font::Regular));
        assert!((r[2].x + r[2].width - width("V_out^2", 1.0, Font::Regular)).abs() < 1e-6);
        // the t\u{2080} of an exponent stands below the exponent, but still above the line
        let r = runs("e^{-t/t_0}", Font::Regular);
        assert_eq!(r.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["e", "\u{2212}t/t", "0"]);
        assert!(r[2].scale < 0.8 * r[1].scale && r[2].rise < r[1].rise && r[2].rise > 0.0, "{r:?}");
        assert!((r[2].x + r[2].width - width("e^{-t/t_0}", 1.0, Font::Regular)).abs() < 1e-6);
        // of what stands beside them in Unicode, only the scripts are scripts
        let all: String = (0..=0xffffu32).filter_map(char::from_u32).filter_map(|c| small(c).map(|s| s.0)).collect();
        assert_eq!(all, "231iruv0i456789+\u{2212}=()n0123456789+\u{2212}=()aeoxhklmnpstj");
    }
}
