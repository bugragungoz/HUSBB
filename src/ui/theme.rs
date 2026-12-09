//! Visual tokens: a flat, dense instrument look in the warm neutrals of the "Bugra" palette, the
//! DSO2D15's own trace colours, and egui style setup.
//!
//! Colour carries meaning only: trace colours, RUN (green) / STOP (red) as on the scope's key,
//! the live link LED. Everything else is neutral.

use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, vec2};

// --- surfaces and text -------------------------------------------------------------------

pub const BG: Color32 = Color32::from_rgb(0x15, 0x14, 0x13);
pub const DOCK: Color32 = Color32::from_rgb(0x18, 0x17, 0x15);
pub const FIELD: Color32 = Color32::from_rgb(0x1f, 0x1d, 0x1b);
pub const HOVER: Color32 = Color32::from_rgb(0x27, 0x25, 0x22);
pub const SELECTED: Color32 = Color32::from_rgb(0x34, 0x31, 0x2d);
pub const SCREEN_BG: Color32 = Color32::from_rgb(0x0b, 0x0b, 0x0a);
pub const INK: Color32 = Color32::from_rgb(0xec, 0xe8, 0xe1);
pub const MUTED: Color32 = Color32::from_rgb(0x9a, 0x93, 0x89);
pub const FAINT: Color32 = Color32::from_rgb(0x6e, 0x68, 0x61);
pub const LINE: Color32 = Color32::from_rgb(0x2a, 0x28, 0x25);
pub const BORDER: Color32 = Color32::from_rgb(0x3a, 0x37, 0x33);
pub const DISABLED_INK: Color32 = Color32::from_rgb(0x5c, 0x57, 0x51);

pub const ACCENT: Color32 = Color32::from_rgb(0x3d, 0xdc, 0x84);
pub const RUN: Color32 = Color32::from_rgb(0x34, 0xc7, 0x6f);
pub const STOP: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);
pub const WARN: Color32 = Color32::from_rgb(0xe8, 0x8a, 0x3c);
pub const INFO: Color32 = Color32::from_rgb(0x8a, 0xb8, 0xe8);

pub const RADIUS: u8 = 3;
pub const CONTROL_H: f32 = 26.0;

// --- the scope's own colours (firmware `phoenix`, ARGB table at 0xcb1e8) ---------------------

pub const CH1: Color32 = Color32::from_rgb(0xff, 0xff, 0x00);
pub const CH2: Color32 = Color32::from_rgb(0x00, 0xff, 0x00);
/// Magenta from the same table, used for the math channel.
pub const MATH: Color32 = Color32::from_rgb(0xff, 0x4d, 0xf0);
pub const TRIGGER: Color32 = Color32::from_rgb(0xff, 0x80, 0x00);
pub const REF: [Color32; 2] = [Color32::from_rgb(0xd8, 0xd4, 0xcc), Color32::from_rgb(0x9c, 0xc8, 0xff)];
pub const GRID: Color32 = Color32::from_rgb(0x2b, 0x2a, 0x28);
pub const GRID_AXIS: Color32 = Color32::from_rgb(0x4a, 0x48, 0x45);
pub const CURSOR: Color32 = INFO;

pub fn channel(ch: usize) -> Color32 {
    match ch {
        2 => CH2,
        3 => MATH,
        _ => CH1,
    }
}

/// A colour at a fraction of its brightness, for fills behind text in that colour.
pub fn dim(c: Color32, k: f32) -> Color32 {
    Color32::from_rgb((c.r() as f32 * k) as u8, (c.g() as f32 * k) as u8, (c.b() as f32 * k) as u8)
}

pub fn medium() -> FontFamily {
    FontFamily::Name("geist-medium".into())
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("geist-semibold".into())
}

pub fn mono_bold() -> FontFamily {
    FontFamily::Name("mono-semibold".into())
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add("geist", include_bytes!("../../assets/fonts/Geist-Regular.ttf"));
    add("geist-medium", include_bytes!("../../assets/fonts/Geist-Medium.ttf"));
    add("geist-semibold", include_bytes!("../../assets/fonts/Geist-SemiBold.ttf"));
    add("mono", include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf"));
    add("mono-semibold", include_bytes!("../../assets/fonts/JetBrainsMono-SemiBold.ttf"));
    let fallback_prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let fallback_mono = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let with = |first: &str, rest: &[String]| std::iter::once(first.to_string()).chain(rest.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, with("geist", &fallback_prop));
    fonts.families.insert(FontFamily::Monospace, with("mono", &fallback_mono));
    fonts.families.insert(medium(), with("geist-medium", &fallback_prop));
    fonts.families.insert(semibold(), with("geist-semibold", &fallback_prop));
    fonts.families.insert(mono_bold(), with("mono-semibold", &fallback_mono));
    ctx.set_fonts(fonts);

    ctx.global_style_mut(|style| {
        style.text_styles = BTreeMap::from([
            (TextStyle::Heading, FontId::new(14.0, semibold())),
            (TextStyle::Body, FontId::new(13.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(12.5, medium())),
            (TextStyle::Small, FontId::new(11.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
        ]);
        let sp = &mut style.spacing;
        sp.item_spacing = vec2(6.0, 6.0);
        sp.button_padding = vec2(10.0, 4.0);
        sp.interact_size.y = 24.0;
        sp.combo_height = 320.0;
        sp.slider_width = 160.0;
        sp.menu_margin = egui::Margin::same(4);

        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = Some(INK);
        v.weak_text_color = Some(MUTED);
        v.panel_fill = BG;
        v.window_fill = DOCK;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.window_corner_radius = CornerRadius::same(4);
        v.menu_corner_radius = CornerRadius::same(4);
        v.window_shadow = egui::epaint::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(140) };
        v.popup_shadow = v.window_shadow;
        v.extreme_bg_color = FIELD;
        v.faint_bg_color = Color32::from_rgb(0x1b, 0x1a, 0x18);
        v.code_bg_color = SCREEN_BG;
        v.warn_fg_color = WARN;
        v.error_fg_color = STOP;
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = SELECTED;
        v.selection.stroke = Stroke::new(1.0, INK);
        v.striped = true;
        v.slider_trailing_fill = true;

        let w = &mut v.widgets;
        w.noninteractive.bg_fill = DOCK;
        w.noninteractive.weak_bg_fill = DOCK;
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        w.noninteractive.fg_stroke = Stroke::new(1.0, INK);
        w.noninteractive.corner_radius = CornerRadius::same(RADIUS);
        for (state, fill, stroke) in [
            (&mut w.inactive, FIELD, BORDER),
            (&mut w.hovered, HOVER, Color32::from_rgb(0x55, 0x51, 0x4b)),
            (&mut w.active, SELECTED, Color32::from_rgb(0x6a, 0x65, 0x5e)),
            (&mut w.open, HOVER, BORDER),
        ] {
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, stroke);
            state.fg_stroke = Stroke::new(1.2, INK);
            state.corner_radius = CornerRadius::same(RADIUS);
            state.expansion = 0.0;
        }
    });
}
