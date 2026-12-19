//! The bundled fonts: Geist for text and JetBrains Mono for numbers, and Liberation Serif (the
//! metrics of Times New Roman) for figures set in a serif face. The window, the figures and the
//! files exported from them all use these, so a figure looks the same everywhere.

use std::cell::Cell;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};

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
}

/// Characters past the table are measured on demand.
const TABLE: u32 = 0x300;

fn load(font: Font) -> Metrics {
    let Ok(f) = FontRef::new(font.data()) else {
        return Metrics { ascent: 0.95, descent: 0.25, cap: 0.7, advance: Vec::new() };
    };
    let m = f.metrics(Size::unscaled(), LocationRef::default());
    let em = f32::from(m.units_per_em.max(1));
    let map = f.charmap();
    let glyphs = f.glyph_metrics(Size::unscaled(), LocationRef::default());
    let advance = (0..TABLE).map(|c| map.map(c).and_then(|g| glyphs.advance_width(g)).unwrap_or(0.0) / em).collect();
    Metrics { ascent: m.ascent / em, descent: -m.descent / em, cap: m.cap_height.unwrap_or(m.ascent * 0.7) / em, advance }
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

fn advance_of(font: Font, c: char) -> f32 {
    own_advance(font, c).or_else(|| own_advance(font.fallback(), c)).unwrap_or(if matches!(font, Font::Mono | Font::MonoBold) { 0.6 } else { 0.55 })
}

/// Width of one line of `text` at `size` pixels (kerning aside; characters the font lacks as
/// its fallback draws them).
pub fn width(text: &str, size: f32, font: Font) -> f32 {
    let font = font.in_face();
    text.chars().map(|c| advance_of(font, c)).sum::<f32>() * size
}

/// `text` cut into runs of the font and of its fallback, for the characters the font lacks.
pub fn runs(text: &str, font: Font) -> Vec<(Font, String)> {
    let font = font.in_face();
    let mut out: Vec<(Font, String)> = Vec::new();
    for c in text.chars() {
        let f = if c.is_whitespace() || covers(font, c) || !covers(font.fallback(), c) { font } else { font.fallback() };
        match out.last_mut() {
            Some((lf, s)) if *lf == f => s.push(c),
            _ => out.push((f, c.to_string())),
        }
    }
    out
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
        assert_eq!(r[0], (Font::Mono, "τ".to_string()));
        assert_eq!(r.last().unwrap().0, Font::Regular);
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
}
