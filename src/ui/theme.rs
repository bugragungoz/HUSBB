//! Themes: colour tokens, shapes and fonts, switchable while the app runs.
//!
//! - **Bugra** (default): warm black grounds, one green accent, Geist and JetBrains Mono, pill
//!   buttons, hairline rules instead of shadows.
//! - **Bugra light**: the derived light counterpart, with a paper-white screen that prints well.
//! - **Lab**: a bench look: slate panes floating on a deep blue ground, system colours, channel
//!   cards with coloured borders, the system UI font.
//!
//! Colour carries meaning: trace colours, run and stop, the live link, the one primary action.
//! Everything else stays neutral. Code reads tokens through [`p`]; nothing outside this file
//! hard-codes a colour.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, LazyLock};

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, LayerId, Mesh, Pos2, Stroke, TextStyle, pos2, vec2,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum ThemeId {
    #[default]
    Bugra,
    BugraLight,
    Lab,
}

impl ThemeId {
    pub const ALL: [ThemeId; 3] = [ThemeId::Bugra, ThemeId::BugraLight, ThemeId::Lab];

    pub fn label(self) -> &'static str {
        match self {
            ThemeId::Bugra => "Bugra",
            ThemeId::BugraLight => "Bugra light",
            ThemeId::Lab => "Lab",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            ThemeId::Bugra => "Warm black, one green accent, pill controls.",
            ThemeId::BugraLight => "Warm paper, dark ink, a white screen for printing.",
            ThemeId::Lab => "Slate panes on deep blue, channel cards, system font.",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ThemeId::Bugra => "bugra",
            ThemeId::BugraLight => "bugra-light",
            ThemeId::Lab => "lab",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        ThemeId::ALL.into_iter().find(|t| t.key() == s)
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// How the window is built: flat panes divided by rules, or rounded panes floating on a backdrop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chrome {
    Flat,
    Floating,
}

pub struct Palette {
    pub id: ThemeId,
    pub dark: bool,
    pub chrome: Chrome,

    // grounds
    /// The window ground; with floating chrome, the backdrop's first colour.
    pub bg: Color32,
    /// The backdrop's second colour (floating chrome only).
    pub bg2: Color32,
    /// Side and bottom panes, the toolbar with floating chrome.
    pub panel: Color32,
    /// Cards, menus and dialogs.
    pub surface: Color32,
    /// Inside of text fields and spin boxes.
    pub field: Color32,
    pub hover: Color32,
    /// The selected segment of a segmented control, the selected tab.
    pub selected: Color32,
    /// The scope screen.
    pub screen: Color32,
    /// Read-outs drawn over the screen.
    pub overlay: Color32,

    // ink
    pub ink: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub disabled: Color32,

    // rules and outlines
    /// Hairline dividers; decorative only.
    pub line: Color32,
    /// Outline of buttons, chips, menus.
    pub line_strong: Color32,
    /// Outline of fields and switches, at least 3:1 on every ground.
    pub border: Color32,

    // the accent
    pub accent: Color32,
    pub accent_hover: Color32,
    /// The accent as text or an outline.
    pub accent_ink: Color32,
    pub on_accent: Color32,

    // status
    pub run: Color32,
    pub stop: Color32,
    pub warn: Color32,
    pub info: Color32,

    // traces and the screen
    pub ch1: Color32,
    pub ch2: Color32,
    pub math: Color32,
    pub trigger: Color32,
    pub refs: [Color32; 2],
    pub markers: [Color32; 2],
    pub grid: Color32,
    pub grid_axis: Color32,
    pub cursor: Color32,
    pub decode: Color32,

    // shape
    /// Cards and dialogs.
    pub r_box: u8,
    /// Fields, menus, notes, snackbars.
    pub r_field: u8,
    /// Buttons, segmented controls, chips (ignored where `pill` is set).
    pub r_ctl: u8,
    /// Menu rows and inner segments.
    pub r_row: u8,
    /// Buttons, chips and toggles are fully rounded.
    pub pill: bool,
    pub control_h: f32,
    pub fonts: FontSet,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FontSet {
    /// Geist and JetBrains Mono, bundled.
    Geist,
    /// Segoe UI from Windows with JetBrains Mono; falls back to Geist.
    System,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// A colour with straight (not premultiplied) alpha.
fn rgba(hex: u32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, (a * 255.0).round() as u8)
}

static PALETTES: LazyLock<[Palette; 3]> = LazyLock::new(|| {
    [
        Palette {
            id: ThemeId::Bugra,
            dark: true,
            chrome: Chrome::Flat,
            bg: rgb(0x131110),
            bg2: rgb(0x131110),
            panel: rgb(0x1b1917),
            surface: rgb(0x1b1917),
            field: rgb(0x151311),
            hover: rgb(0x24211e),
            selected: rgb(0x322e2a),
            screen: rgb(0x0c0b0a),
            overlay: rgba(0x0c0b0a, 0.92),
            ink: rgb(0xf4f1ec),
            muted: rgb(0xa29b91),
            faint: rgb(0x7a736a),
            disabled: rgb(0x6d6a66),
            line: rgba(0xf4f1ec, 0.09),
            line_strong: rgba(0xf4f1ec, 0.18),
            border: rgb(0x857e74),
            accent: rgb(0x3ddc84),
            accent_hover: rgb(0x6ff0a8),
            accent_ink: rgb(0x3ddc84),
            on_accent: rgb(0x131110),
            run: rgb(0x3ddc84),
            stop: rgb(0xe8705a),
            warn: rgb(0xe8a25a),
            info: rgb(0x8ab8e8),
            ch1: rgb(0xf5d54a),
            ch2: rgb(0x62dd95),
            math: rgb(0xe87ad8),
            trigger: rgb(0xf0a04b),
            refs: [rgb(0xd8d2c8), rgb(0x9cc8ff)],
            markers: [rgb(0x8ab8e8), rgb(0xf0b46a)],
            grid: rgba(0xf4f1ec, 0.07),
            grid_axis: rgba(0xf4f1ec, 0.2),
            cursor: rgb(0x8ab8e8),
            decode: rgb(0xc9a2f2),
            r_box: 14,
            r_field: 10,
            r_ctl: 10,
            r_row: 7,
            pill: true,
            control_h: 28.0,
            fonts: FontSet::Geist,
        },
        Palette {
            id: ThemeId::BugraLight,
            dark: false,
            chrome: Chrome::Flat,
            bg: rgb(0xf6f3ee),
            bg2: rgb(0xf6f3ee),
            panel: rgb(0xffffff),
            surface: rgb(0xffffff),
            field: rgb(0xfaf8f4),
            hover: rgb(0xebe7e0),
            selected: rgb(0xdfd9d0),
            screen: rgb(0xfdfcfa),
            overlay: rgba(0xfdfcfa, 0.94),
            ink: rgb(0x131110),
            muted: rgb(0x5f5850),
            faint: rgb(0x8a8279),
            disabled: rgb(0xa29d96),
            line: rgba(0x131110, 0.1),
            line_strong: rgba(0x131110, 0.2),
            border: rgb(0x7a7369),
            accent: rgb(0x3ddc84),
            accent_hover: rgb(0x2fc274),
            accent_ink: rgb(0x086b37),
            on_accent: rgb(0x131110),
            run: rgb(0x1a8a45),
            stop: rgb(0xa63a25),
            warn: rgb(0x9a5a0c),
            info: rgb(0x1a5a94),
            ch1: rgb(0xa87d00),
            ch2: rgb(0x138a4a),
            math: rgb(0xb0289b),
            trigger: rgb(0xc45f00),
            refs: [rgb(0x6b645b), rgb(0x1a5a94)],
            markers: [rgb(0x1a5a94), rgb(0xb8661a)],
            grid: rgba(0x131110, 0.07),
            grid_axis: rgba(0x131110, 0.22),
            cursor: rgb(0x1a5a94),
            decode: rgb(0x6a3fb0),
            r_box: 14,
            r_field: 10,
            r_ctl: 10,
            r_row: 7,
            pill: true,
            control_h: 28.0,
            fonts: FontSet::Geist,
        },
        Palette {
            id: ThemeId::Lab,
            dark: true,
            chrome: Chrome::Floating,
            bg: rgb(0x0b1733),
            bg2: rgb(0x1d3f86),
            panel: rgb(0x2a2b37),
            surface: rgb(0x323341),
            field: rgb(0x1f2028),
            hover: rgb(0x3a3b4a),
            selected: rgb(0x4c4d60),
            screen: rgb(0x16161d),
            overlay: rgba(0x16161d, 0.92),
            ink: rgb(0xf5f5f7),
            muted: rgb(0xa0a0ab),
            faint: rgb(0x72727e),
            disabled: rgb(0x5d5d68),
            line: rgba(0xffffff, 0.07),
            line_strong: rgba(0xffffff, 0.15),
            border: rgb(0x55566a),
            accent: rgb(0x0a84ff),
            accent_hover: rgb(0x409cff),
            accent_ink: rgb(0x5aa9ff),
            on_accent: rgb(0xffffff),
            run: rgb(0x34c759),
            stop: rgb(0xff453a),
            warn: rgb(0xff9f0a),
            info: rgb(0x64d2ff),
            ch1: rgb(0xffcc00),
            ch2: rgb(0x34c759),
            math: rgb(0xbf5af2),
            trigger: rgb(0xff9500),
            refs: [rgb(0xd1d1d6), rgb(0x5ac8fa)],
            markers: [rgb(0x64d2ff), rgb(0xff9f0a)],
            grid: rgba(0xffffff, 0.07),
            grid_axis: rgba(0xffffff, 0.2),
            cursor: rgb(0x64d2ff),
            decode: rgb(0xd0a2ff),
            r_box: 12,
            r_field: 6,
            r_ctl: 6,
            r_row: 5,
            pill: false,
            control_h: 28.0,
            fonts: FontSet::System,
        },
    ]
});

static CURRENT: AtomicU8 = AtomicU8::new(0);
/// The font set in the context now: 0 none yet, 1 Geist, 2 system.
static FONTS_IN: AtomicU8 = AtomicU8::new(0);

/// The active palette.
pub fn p() -> &'static Palette {
    &PALETTES[CURRENT.load(Ordering::Relaxed) as usize % 3]
}

pub fn palette(id: ThemeId) -> &'static Palette {
    &PALETTES[id.index()]
}

pub fn channel(ch: usize) -> Color32 {
    match ch {
        2 => p().ch2,
        3 => p().math,
        _ => p().ch1,
    }
}

/// `a` moved towards `b` by `t` (0..1), in gamma space.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// A colour faded into the pane ground: a fill behind text in that colour.
pub fn dim(c: Color32, k: f32) -> Color32 {
    mix(p().panel, c, k)
}

/// Corner radius for a control `h` high: a pill, or the theme's control radius.
pub fn ctl_radius(h: f32) -> CornerRadius {
    if p().pill { CornerRadius::same((h / 2.0).round().min(255.0) as u8) } else { CornerRadius::same(p().r_ctl) }
}

pub fn medium() -> FontFamily {
    FontFamily::Name("ui-medium".into())
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("ui-semibold".into())
}

pub fn mono_bold() -> FontFamily {
    FontFamily::Name("mono-semibold".into())
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Loads a font from the Windows font folder.
fn system_font(file: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    std::fs::read(dir.join("Fonts").join(file)).ok()
}

fn set_fonts(ctx: &egui::Context, set: FontSet) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, data: FontData| {
        fonts.font_data.insert(name.into(), Arc::new(data));
    };
    add("geist", FontData::from_static(include_bytes!("../../assets/fonts/Geist-Regular.ttf")));
    add("geist-medium", FontData::from_static(include_bytes!("../../assets/fonts/Geist-Medium.ttf")));
    add("geist-semibold", FontData::from_static(include_bytes!("../../assets/fonts/Geist-SemiBold.ttf")));
    add("mono", FontData::from_static(include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf")));
    add("mono-semibold", FontData::from_static(include_bytes!("../../assets/fonts/JetBrainsMono-SemiBold.ttf")));
    let (regular, mid, strong) = match set {
        FontSet::System => match (system_font("segoeui.ttf"), system_font("seguisb.ttf")) {
            (Some(r), Some(sb)) => {
                add("system", FontData::from_owned(r));
                add("system-semibold", FontData::from_owned(sb));
                ("system", "system-semibold", "system-semibold")
            }
            _ => ("geist", "geist-medium", "geist-semibold"),
        },
        FontSet::Geist => ("geist", "geist-medium", "geist-semibold"),
    };
    let fallback_prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let fallback_mono = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let with = |first: &str, rest: &[String]| std::iter::once(first.to_string()).chain(rest.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, with(regular, &fallback_prop));
    fonts.families.insert(FontFamily::Monospace, with("mono", &fallback_mono));
    fonts.families.insert(medium(), with(mid, &fallback_prop));
    fonts.families.insert(semibold(), with(strong, &fallback_prop));
    fonts.families.insert(mono_bold(), with("mono-semibold", &fallback_mono));
    ctx.set_fonts(fonts);
}

/// Makes `id` the active theme: tokens, fonts and egui's own widget style.
pub fn apply(ctx: &egui::Context, id: ThemeId) {
    CURRENT.store(id.index() as u8, Ordering::Relaxed);
    let p = p();
    let want = if p.fonts == FontSet::System { 2 } else { 1 };
    if FONTS_IN.swap(want, Ordering::Relaxed) != want {
        set_fonts(ctx, p.fonts);
    }
    let theme = if p.dark { egui::Theme::Dark } else { egui::Theme::Light };
    ctx.set_theme(theme);
    ctx.style_mut_of(theme, |style| {
        style.text_styles = BTreeMap::from([
            (TextStyle::Heading, FontId::new(15.0, semibold())),
            (TextStyle::Body, FontId::new(13.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(12.5, medium())),
            (TextStyle::Small, FontId::new(11.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
        ]);
        let sp = &mut style.spacing;
        sp.item_spacing = vec2(6.0, 6.0);
        sp.button_padding = vec2(10.0, 4.0);
        sp.interact_size.y = 26.0;
        sp.combo_height = 320.0;
        sp.slider_width = 160.0;
        sp.menu_margin = egui::Margin::same(6);

        let v = &mut style.visuals;
        v.dark_mode = p.dark;
        v.override_text_color = Some(p.ink);
        v.weak_text_color = Some(p.muted);
        v.panel_fill = p.panel;
        v.window_fill = p.surface;
        v.window_stroke = Stroke::new(1.0, p.line_strong);
        v.window_corner_radius = CornerRadius::same(p.r_box);
        v.menu_corner_radius = CornerRadius::same(p.r_field);
        let shade = if p.dark { 150 } else { 40 };
        v.window_shadow = egui::epaint::Shadow { offset: [0, 16], blur: 48, spread: 0, color: Color32::from_black_alpha(shade) };
        v.popup_shadow = egui::epaint::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(shade) };
        v.extreme_bg_color = p.field;
        v.text_edit_bg_color = Some(p.field);
        v.faint_bg_color = mix(p.panel, p.ink, 0.035);
        v.code_bg_color = p.screen;
        v.warn_fg_color = p.warn;
        v.error_fg_color = p.stop;
        v.hyperlink_color = p.accent_ink;
        v.selection.bg_fill = p.selected;
        v.selection.stroke = Stroke::new(1.0, p.ink);
        v.striped = true;
        v.slider_trailing_fill = true;
        v.handle_shape = egui::style::HandleShape::Circle;

        let w = &mut v.widgets;
        w.noninteractive.bg_fill = p.panel;
        w.noninteractive.weak_bg_fill = p.panel;
        w.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
        w.noninteractive.fg_stroke = Stroke::new(1.0, p.ink);
        w.noninteractive.corner_radius = CornerRadius::same(p.r_row);
        for (state, fill, stroke) in [
            (&mut w.inactive, p.field, p.line_strong),
            (&mut w.hovered, p.hover, p.line_strong),
            (&mut w.active, p.selected, p.border),
            (&mut w.open, p.hover, p.line_strong),
        ] {
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, stroke);
            state.fg_stroke = Stroke::new(1.3, p.ink);
            state.corner_radius = CornerRadius::same(p.r_row);
            state.expansion = 0.0;
        }
        w.inactive.fg_stroke = Stroke::new(1.3, p.muted);
    });
}

/// Paints the window ground. Floating chrome gets a soft diagonal gradient with a lighter
/// region near the top; flat chrome a plain fill.
pub fn paint_backdrop(ctx: &egui::Context) {
    let p = p();
    let screen = ctx.content_rect();
    let painter = ctx.layer_painter(LayerId::background());
    if p.chrome == Chrome::Flat {
        painter.rect_filled(screen, CornerRadius::ZERO, p.bg);
        return;
    }
    let (nx, ny) = (12, 8);
    let mut mesh = Mesh::default();
    let glow = pos2(0.68, 0.0);
    for j in 0..=ny {
        for i in 0..=nx {
            let (u, v) = (i as f32 / nx as f32, j as f32 / ny as f32);
            let diag = (0.35 * u + 0.65 * (1.0 - v)).clamp(0.0, 1.0);
            let d = ((u - glow.x).powi(2) + (v - glow.y).powi(2) * 1.6).sqrt();
            let lift = (1.0 - d / 0.9).clamp(0.0, 1.0).powf(1.6) * 0.55;
            let c = mix(mix(p.bg, p.bg2, diag * 0.7), p.bg2, lift);
            let pt = Pos2::new(screen.left() + u * screen.width(), screen.top() + v * screen.height());
            mesh.colored_vertex(pt, c);
        }
    }
    let w = nx + 1;
    for j in 0..ny {
        for i in 0..nx {
            let a = (j * w + i) as u32;
            mesh.add_triangle(a, a + 1, a + w as u32);
            mesh.add_triangle(a + 1, a + w as u32 + 1, a + w as u32);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The frame of a pane: flat with no margin, or a rounded floating card with a gap around it.
pub fn pane(fill: Color32, inner: egui::Margin, gap: egui::Margin) -> egui::Frame {
    let p = p();
    match p.chrome {
        Chrome::Flat => egui::Frame::new().fill(fill).inner_margin(inner),
        Chrome::Floating => egui::Frame::new()
            .fill(fill)
            .inner_margin(inner)
            .outer_margin(gap)
            .corner_radius(CornerRadius::same(p.r_box))
            .stroke(Stroke::new(1.0, p.line))
            .shadow(egui::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(90) }),
    }
}

/// A dialog sheet: surface, a visible edge, box corners, a deep shadow.
pub fn dialog(margin: i8) -> egui::Frame {
    let p = p();
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.line_strong))
        .corner_radius(CornerRadius::same(p.r_box))
        .inner_margin(egui::Margin::same(margin))
        .shadow(egui::epaint::Shadow { offset: [0, 24], blur: 64, spread: 0, color: Color32::from_black_alpha(if p.dark { 150 } else { 50 }) })
}

pub fn is_floating() -> bool {
    p().chrome == Chrome::Floating
}
