//! Themes: colour tokens, shapes and fonts, switchable while the app runs.
//!
//! - **Bugra** (default): warm black grounds, one green accent, Geist and JetBrains Mono, pill
//!   buttons, hairline rules instead of shadows.
//! - **Bugra light**: the derived light counterpart, with a paper-white screen that prints well.
//! - **Lab**: a bench look: slate panes floating on a deep blue ground, system colours, channel
//!   cards with coloured borders, the system UI font.
//! - **Hantek**: the DSO2D15's own screen, colour for colour from its screenshots: black screen,
//!   grey dotted graticule with rulers, yellow CH1, green CH2, cyan labels, grey menu cards with
//!   white value pills.
//! - **Graphite**: neutral greys with a blue accent, square controls.
//! - **Midnight**: deep navy with a teal accent.
//! - **Paper**: cool white with a blue accent, for printing and daylight.
//! - The rest come as lists of colours in [`super::themes`]; some bring corners, a frame and a
//!   typeface of their own ([`Frame`]).
//!
//! Colour carries meaning: trace colours, run and stop, the live link, the one primary action.
//! Everything else stays neutral. Code reads tokens through [`p`]; nothing outside this file
//! hard-codes a colour.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, LazyLock};

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, LayerId, Mesh, Pos2, Stroke, StrokeKind, TextStyle, pos2, vec2,
};
use husbb::fonts::Font;
use serde::{Deserialize, Serialize};

use super::themes::{self, Published};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
pub enum ThemeId {
    #[default]
    Bugra,
    BugraLight,
    Lab,
    Hantek,
    Graphite,
    Midnight,
    Paper,
    TonalPurple,
    TonalPurpleLight,
    TonalGreen,
    Peach,
    Bronze,
    Synthwave,
    Ink,
    Blueprint,
    Nord,
    Dracula,
    Mocha,
    TokyoNight,
    Gruvbox,
    RosePine,
    Everforest,
    Kanagawa,
    OneDark,
    NightOwl,
    Ayu,
    SolarizedDark,
    Latte,
    GruvboxLight,
    RosePineDawn,
    EverforestLight,
    SolarizedLight,
    Flexoki,
}

/// Where the picker shows a theme.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    /// Made for HUSBB.
    Own,
    /// With corners, a frame or a typeface of their own.
    Design,
    /// Known from code editors.
    Editor,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Own, Group::Design, Group::Editor];

    pub fn label(self) -> &'static str {
        match self {
            Group::Own => "HUSBB",
            Group::Design => "With a design",
            Group::Editor => "Well-known",
        }
    }

    pub fn themes(self) -> impl Iterator<Item = ThemeId> {
        ThemeId::ALL.into_iter().filter(move |t| t.group() == self)
    }
}

impl ThemeId {
    /// In the order of the enum: the own ones, then those of [`themes::PUBLISHED`].
    pub const ALL: [ThemeId; 33] = [
        ThemeId::Bugra,
        ThemeId::BugraLight,
        ThemeId::Lab,
        ThemeId::Hantek,
        ThemeId::Graphite,
        ThemeId::Midnight,
        ThemeId::Paper,
        ThemeId::TonalPurple,
        ThemeId::TonalPurpleLight,
        ThemeId::TonalGreen,
        ThemeId::Peach,
        ThemeId::Bronze,
        ThemeId::Synthwave,
        ThemeId::Ink,
        ThemeId::Blueprint,
        ThemeId::Nord,
        ThemeId::Dracula,
        ThemeId::Mocha,
        ThemeId::TokyoNight,
        ThemeId::Gruvbox,
        ThemeId::RosePine,
        ThemeId::Everforest,
        ThemeId::Kanagawa,
        ThemeId::OneDark,
        ThemeId::NightOwl,
        ThemeId::Ayu,
        ThemeId::SolarizedDark,
        ThemeId::Latte,
        ThemeId::GruvboxLight,
        ThemeId::RosePineDawn,
        ThemeId::EverforestLight,
        ThemeId::SolarizedLight,
        ThemeId::Flexoki,
    ];

    fn published(self) -> Option<&'static Published> {
        self.index().checked_sub(ThemeId::ALL.len() - themes::PUBLISHED.len()).map(|i| &themes::PUBLISHED[i])
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeId::Bugra => "Bugra",
            ThemeId::BugraLight => "Bugra light",
            ThemeId::Lab => "Lab",
            ThemeId::Hantek => "Hantek",
            ThemeId::Graphite => "Graphite",
            ThemeId::Midnight => "Midnight",
            ThemeId::Paper => "Paper",
            _ => self.published().map_or("", |p| p.label),
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            ThemeId::Bugra => "Warm black, one green accent, pill controls.",
            ThemeId::BugraLight => "Warm paper, dark ink, a white screen for printing.",
            ThemeId::Lab => "Slate panes on deep blue, channel cards, system font.",
            ThemeId::Hantek => "The DSO2D15's own look: black, yellow, green, cyan.",
            ThemeId::Graphite => "Neutral greys, a blue accent, square controls.",
            ThemeId::Midnight => "Deep navy with a teal accent.",
            ThemeId::Paper => "Cool white with a blue accent, made for print.",
            _ => self.published().map_or("", |p| p.blurb),
        }
    }

    /// Its name in files and on the command line, that of the gallery (there Hantek is "scope").
    pub fn key(self) -> &'static str {
        match self {
            ThemeId::Bugra => "bugra",
            ThemeId::BugraLight => "bugra-light",
            ThemeId::Lab => "lab",
            ThemeId::Hantek => "hantek",
            ThemeId::Graphite => "graphite",
            ThemeId::Midnight => "midnight",
            ThemeId::Paper => "paper",
            _ => self.published().map_or("", |p| p.key),
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        if s == "scope" {
            return Some(ThemeId::Hantek);
        }
        ThemeId::ALL.into_iter().find(|t| t.key() == s)
    }

    pub fn group(self) -> Group {
        match self {
            _ if self.published().is_none() => Group::Own,
            _ if palette(self).frame != Frame::Plain || palette(self).r_most < 255 => Group::Design,
            _ => Group::Editor,
        }
    }

    /// The same theme by day or by night, for images of the other brightness: its own
    /// counterpart, or Paper and Graphite.
    pub fn counterpart(self) -> ThemeId {
        const PAIRS: [(ThemeId, ThemeId); 7] = [
            (ThemeId::Bugra, ThemeId::BugraLight),
            (ThemeId::TonalPurple, ThemeId::TonalPurpleLight),
            (ThemeId::Mocha, ThemeId::Latte),
            (ThemeId::Gruvbox, ThemeId::GruvboxLight),
            (ThemeId::RosePine, ThemeId::RosePineDawn),
            (ThemeId::Everforest, ThemeId::EverforestLight),
            (ThemeId::SolarizedDark, ThemeId::SolarizedLight),
        ];
        PAIRS.iter().find_map(|&(night, day)| if night == self { Some(day) } else { (day == self).then_some(night) }).unwrap_or(if palette(self).dark {
            ThemeId::Paper
        } else {
            ThemeId::Graphite
        })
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

/// What marks the edges of the window and its panes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Frame {
    /// Hairlines between flat panes.
    Plain,
    /// Lab: floating panes with a light rim and a shadow on a glowing backdrop.
    Glow,
    /// Rounded panes set apart by their tone alone.
    Tonal,
    /// Square blocks of a terminal, without lines.
    Terminal,
    /// A double line around the window, a single one around each pane.
    Double,
    /// As a technical drawing: the frame line inside the edge of the sheet, panes in outline.
    Drawing,
    /// As plain; the traces glow.
    Neon,
}

/// How the scope screen is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScreenStyle {
    /// HUSBB's own: dotted lines on round time steps, status chips, a line of badges.
    Modern,
    /// As on the DSO2D15: a line on every division with a dot every fifth, rulers on the frame,
    /// a status box and cyan H, D and T labels on top, solid channel boxes below.
    Hantek,
}

pub struct Palette {
    pub id: ThemeId,
    pub dark: bool,
    pub chrome: Chrome,
    pub frame: Frame,
    /// The side panel's sections are cards (otherwise ruled blocks).
    pub cards: bool,
    pub screen_style: ScreenStyle,

    // grounds
    /// The window ground; with floating chrome, the backdrop's first colour.
    pub bg: Color32,
    /// The backdrop's second colour (floating chrome only).
    pub bg2: Color32,
    /// The toolbar along the top.
    pub toolbar: Color32,
    /// Side and bottom panes, the toolbar with floating chrome.
    pub panel: Color32,
    /// Menus and dialogs.
    pub surface: Color32,
    /// The side panel's section cards.
    pub card: Color32,
    /// Inside of spin boxes and drop-downs (the value of a setting).
    pub field: Color32,
    /// Text on `field`.
    pub field_ink: Color32,
    /// Inside of text boxes.
    pub edit_bg: Color32,
    pub hover: Color32,
    /// A selected row, a pressed control, the selected menu item.
    pub selected: Color32,
    /// The chosen segment of a segmented control and a switched-on button, and its text.
    pub seg_on: Color32,
    pub seg_on_ink: Color32,
    /// The scope screen.
    pub screen: Color32,
    /// Read-outs drawn over the screen.
    pub overlay: Color32,

    // ink
    pub ink: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub disabled: Color32,
    /// Section titles.
    pub title_ink: Color32,
    /// The app's name in the toolbar.
    pub brand: Color32,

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
    /// The traces that are no channel's, in the order they are handed out: trends, imported and
    /// added traces, references. As far from the channels' colours and from each other as the
    /// theme allows, also for a reader who tells red and green apart badly.
    pub more: [Color32; 6],
    pub markers: [Color32; 2],
    pub grid: Color32,
    pub grid_axis: Color32,
    pub cursor: Color32,
    pub decode: Color32,

    // shape
    /// Dialogs.
    pub r_box: u8,
    /// Floating panes.
    pub r_pane: u8,
    /// Fields, menus, notes, snackbars.
    pub r_field: u8,
    /// Buttons, segmented controls, chips (ignored where `pill` is set).
    pub r_ctl: u8,
    /// Menu rows and inner segments.
    pub r_row: u8,
    /// No corner is rounder than this, whatever it is on ([`round`]).
    pub r_most: u8,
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
    /// JetBrains Mono for everything.
    Mono,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// A colour with straight (not premultiplied) alpha.
fn rgba(hex: u32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, (a * 255.0).round() as u8)
}

fn bugra() -> Palette {
    Palette {
        id: ThemeId::Bugra,
        dark: true,
        chrome: Chrome::Flat,
        frame: Frame::Plain,
        cards: false,
        screen_style: ScreenStyle::Modern,
        bg: rgb(0x131110),
        bg2: rgb(0x131110),
        toolbar: rgb(0x131110),
        panel: rgb(0x1b1917),
        surface: rgb(0x1b1917),
        card: rgb(0x1b1917),
        field: rgb(0x151311),
        field_ink: rgb(0xf4f1ec),
        edit_bg: rgb(0x151311),
        hover: rgb(0x24211e),
        selected: rgb(0x322e2a),
        seg_on: rgb(0x322e2a),
        seg_on_ink: rgb(0xf4f1ec),
        screen: rgb(0x0c0b0a),
        overlay: rgba(0x0c0b0a, 0.92),
        ink: rgb(0xf4f1ec),
        muted: rgb(0xa29b91),
        faint: rgb(0x7a736a),
        disabled: rgb(0x6d6a66),
        title_ink: rgb(0xf4f1ec),
        brand: rgb(0xf4f1ec),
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
        more: [rgb(0x74a8ff), rgb(0xfb7a60), rgb(0x0a9a9a), rgb(0x6adefe), rgb(0xeae7e0), rgb(0xb28408)],
        markers: [rgb(0x8ab8e8), rgb(0xf0b46a)],
        grid: rgba(0xf4f1ec, 0.07),
        grid_axis: rgba(0xf4f1ec, 0.2),
        cursor: rgb(0x8ab8e8),
        decode: rgb(0xc9a2f2),
        r_box: 14,
        r_pane: 0,
        r_field: 10,
        r_ctl: 10,
        r_row: 7,
        r_most: 255,
        pill: true,
        control_h: 28.0,
        fonts: FontSet::Geist,
    }
}

fn bugra_light() -> Palette {
    Palette {
        id: ThemeId::BugraLight,
        dark: false,
        chrome: Chrome::Flat,
        frame: Frame::Plain,
        cards: false,
        screen_style: ScreenStyle::Modern,
        bg: rgb(0xf6f3ee),
        bg2: rgb(0xf6f3ee),
        toolbar: rgb(0xf6f3ee),
        panel: rgb(0xffffff),
        surface: rgb(0xffffff),
        card: rgb(0xffffff),
        field: rgb(0xfaf8f4),
        field_ink: rgb(0x131110),
        edit_bg: rgb(0xfaf8f4),
        hover: rgb(0xebe7e0),
        selected: rgb(0xdfd9d0),
        seg_on: rgb(0xdfd9d0),
        seg_on_ink: rgb(0x131110),
        screen: rgb(0xfdfcfa),
        overlay: rgba(0xfdfcfa, 0.94),
        ink: rgb(0x131110),
        muted: rgb(0x5f5850),
        faint: rgb(0x8a8279),
        disabled: rgb(0xa29d96),
        title_ink: rgb(0x131110),
        brand: rgb(0x131110),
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
        more: [rgb(0x1a75ee), rgb(0xc63407), rgb(0x2c8b95), rgb(0x6437cb), rgb(0x55504a), rgb(0x873300)],
        markers: [rgb(0x1a5a94), rgb(0xb8661a)],
        grid: rgba(0x131110, 0.07),
        grid_axis: rgba(0x131110, 0.22),
        cursor: rgb(0x1a5a94),
        decode: rgb(0x6a3fb0),
        r_box: 14,
        r_pane: 0,
        r_field: 10,
        r_ctl: 10,
        r_row: 7,
        r_most: 255,
        pill: true,
        control_h: 28.0,
        fonts: FontSet::Geist,
    }
}

fn lab() -> Palette {
    Palette {
        id: ThemeId::Lab,
        dark: true,
        chrome: Chrome::Floating,
        frame: Frame::Glow,
        cards: true,
        screen_style: ScreenStyle::Modern,
        bg: rgb(0x0b1733),
        bg2: rgb(0x1d3f86),
        toolbar: rgb(0x2a2b37),
        panel: rgb(0x2a2b37),
        surface: rgb(0x323341),
        card: rgb(0x323341),
        field: rgb(0x1f2028),
        field_ink: rgb(0xf5f5f7),
        edit_bg: rgb(0x1f2028),
        hover: rgb(0x3a3b4a),
        selected: rgb(0x4c4d60),
        seg_on: rgb(0x4c4d60),
        seg_on_ink: rgb(0xf5f5f7),
        screen: rgb(0x16161d),
        overlay: rgba(0x16161d, 0.92),
        ink: rgb(0xf5f5f7),
        muted: rgb(0xa0a0ab),
        faint: rgb(0x7a7a87),
        disabled: rgb(0x5d5d68),
        title_ink: rgb(0xf5f5f7),
        brand: rgb(0xf5f5f7),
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
        more: [rgb(0x6fbbfe), rgb(0xfb4a26), rgb(0x329592), rgb(0xfe93be), rgb(0xe6e8ef), rgb(0xfc8f07)],
        markers: [rgb(0x64d2ff), rgb(0xff9f0a)],
        grid: rgba(0xffffff, 0.07),
        grid_axis: rgba(0xffffff, 0.2),
        cursor: rgb(0x64d2ff),
        decode: rgb(0xd0a2ff),
        r_box: 12,
        r_pane: 12,
        r_field: 6,
        r_ctl: 6,
        r_row: 5,
        r_most: 255,
        pill: false,
        control_h: 28.0,
        fonts: FontSet::System,
    }
}

/// The DSO2D15's screen. Colours sampled from its own screenshots (800 x 480, RGB565): screen
/// `#000000`, graticule and frame `#787471`, CH1 `#F8F601`, CH2 `#00F401`, the H/D/T labels
/// `#18D0E0`, STOP `#F80200`, the trigger position `#00A0E1`, the menu `#202021` with cards
/// `#606461` and value pills `#F8F6F1`, cursor read-outs `#303031`.
fn hantek() -> Palette {
    Palette {
        id: ThemeId::Hantek,
        dark: true,
        chrome: Chrome::Flat,
        frame: Frame::Plain,
        cards: true,
        screen_style: ScreenStyle::Hantek,
        bg: rgb(0x000000),
        bg2: rgb(0x000000),
        toolbar: rgb(0x000000),
        panel: rgb(0x202021),
        surface: rgb(0x2c2c2d),
        card: rgb(0x606461),
        field: rgb(0xf8f6f1),
        field_ink: rgb(0x000000),
        edit_bg: rgb(0x303031),
        hover: rgb(0x48484a),
        selected: rgb(0x505052),
        seg_on: rgb(0xf8f6f1),
        seg_on_ink: rgb(0x000000),
        screen: rgb(0x000000),
        overlay: rgba(0x303031, 0.94),
        ink: rgb(0xf8f6f1),
        muted: rgb(0xd2d0cb),
        faint: rgb(0xa8a6a1),
        disabled: rgb(0x8a8884),
        title_ink: rgb(0x18d0e0),
        brand: rgb(0x0074f1),
        line: rgba(0xf8f6f1, 0.10),
        line_strong: rgba(0xf8f6f1, 0.24),
        border: rgb(0xa8a6a1),
        accent: rgb(0x18d0e0),
        accent_hover: rgb(0x5ce2ee),
        accent_ink: rgb(0x18d0e0),
        on_accent: rgb(0x000000),
        run: rgb(0x00f401),
        stop: rgb(0xf80200),
        warn: rgb(0xf8a400),
        info: rgb(0x00a0e1),
        ch1: rgb(0xf8f601),
        ch2: rgb(0x00f401),
        math: rgb(0xf800f8),
        trigger: rgb(0x00a0e1),
        more: [rgb(0x00a0e1), rgb(0xf80200), rgb(0x18d0e0), rgb(0xf890c8), rgb(0xf8f6f1), rgb(0xf8a400)],
        markers: [rgb(0x18d0e0), rgb(0xf8a400)],
        grid: rgba(0x787471, 0.6),
        grid_axis: rgb(0x787471),
        cursor: rgb(0x8c8884),
        decode: rgb(0x18d0e0),
        r_box: 8,
        r_pane: 0,
        r_field: 10,
        r_ctl: 6,
        r_row: 5,
        r_most: 255,
        pill: true,
        control_h: 28.0,
        fonts: FontSet::Geist,
    }
}

fn graphite() -> Palette {
    Palette {
        id: ThemeId::Graphite,
        dark: true,
        chrome: Chrome::Flat,
        frame: Frame::Plain,
        cards: false,
        screen_style: ScreenStyle::Modern,
        bg: rgb(0x1e1f22),
        bg2: rgb(0x1e1f22),
        toolbar: rgb(0x1e1f22),
        panel: rgb(0x2b2d30),
        surface: rgb(0x2b2d30),
        card: rgb(0x2b2d30),
        field: rgb(0x1e1f22),
        field_ink: rgb(0xdfe1e5),
        edit_bg: rgb(0x1e1f22),
        hover: rgb(0x393b40),
        selected: rgb(0x43454a),
        seg_on: rgb(0x43454a),
        seg_on_ink: rgb(0xdfe1e5),
        screen: rgb(0x141517),
        overlay: rgba(0x141517, 0.92),
        ink: rgb(0xdfe1e5),
        muted: rgb(0xa0a4ab),
        faint: rgb(0x7a7e85),
        disabled: rgb(0x5e6167),
        title_ink: rgb(0xdfe1e5),
        brand: rgb(0xdfe1e5),
        line: rgba(0xdfe1e5, 0.08),
        line_strong: rgba(0xdfe1e5, 0.17),
        border: rgb(0x6f737a),
        accent: rgb(0x3574f0),
        accent_hover: rgb(0x4d85f5),
        accent_ink: rgb(0x6ea0ff),
        on_accent: rgb(0xffffff),
        run: rgb(0x5fb865),
        stop: rgb(0xe5534b),
        warn: rgb(0xe2a33d),
        info: rgb(0x6ea0ff),
        ch1: rgb(0xf2c94c),
        ch2: rgb(0x4fc1c9),
        math: rgb(0xc77dff),
        trigger: rgb(0xf0883e),
        more: [rgb(0x6a8ad0), rgb(0xd9927a), rgb(0x66a60a), rgb(0xe14f97), rgb(0xdce2f2), rgb(0x56f5a6)],
        markers: [rgb(0x6ea0ff), rgb(0xf0883e)],
        grid: rgba(0xdfe1e5, 0.07),
        grid_axis: rgba(0xdfe1e5, 0.22),
        cursor: rgb(0x6ea0ff),
        decode: rgb(0xc77dff),
        r_box: 10,
        r_pane: 0,
        r_field: 6,
        r_ctl: 6,
        r_row: 5,
        r_most: 255,
        pill: false,
        control_h: 28.0,
        fonts: FontSet::Geist,
    }
}

fn midnight() -> Palette {
    Palette {
        id: ThemeId::Midnight,
        dark: true,
        chrome: Chrome::Flat,
        frame: Frame::Plain,
        cards: false,
        screen_style: ScreenStyle::Modern,
        bg: rgb(0x0b1020),
        bg2: rgb(0x0b1020),
        toolbar: rgb(0x0b1020),
        panel: rgb(0x111830),
        surface: rgb(0x151d38),
        card: rgb(0x151d38),
        field: rgb(0x0e1428),
        field_ink: rgb(0xe6ecff),
        edit_bg: rgb(0x0e1428),
        hover: rgb(0x1c2647),
        selected: rgb(0x253159),
        seg_on: rgb(0x253159),
        seg_on_ink: rgb(0xe6ecff),
        screen: rgb(0x060a16),
        overlay: rgba(0x060a16, 0.92),
        ink: rgb(0xe6ecff),
        muted: rgb(0x9aa6c8),
        faint: rgb(0x6e7aa0),
        disabled: rgb(0x4e5878),
        title_ink: rgb(0xe6ecff),
        brand: rgb(0xe6ecff),
        line: rgba(0xe6ecff, 0.08),
        line_strong: rgba(0xe6ecff, 0.16),
        border: rgb(0x6672a0),
        accent: rgb(0x2dd4bf),
        accent_hover: rgb(0x5eead4),
        accent_ink: rgb(0x2dd4bf),
        on_accent: rgb(0x04121a),
        run: rgb(0x34d399),
        stop: rgb(0xf87171),
        warn: rgb(0xfbbf24),
        info: rgb(0x60a5fa),
        ch1: rgb(0xfde047),
        ch2: rgb(0x22d3ee),
        math: rgb(0xf472b6),
        trigger: rgb(0xfb923c),
        more: [rgb(0x6173f9), rgb(0xc97e08), rgb(0x169c78), rgb(0x7fc829), rgb(0xe5ebfa), rgb(0xedae90)],
        markers: [rgb(0x60a5fa), rgb(0xfb923c)],
        grid: rgba(0xe6ecff, 0.07),
        grid_axis: rgba(0xe6ecff, 0.2),
        cursor: rgb(0x60a5fa),
        decode: rgb(0xa78bfa),
        r_box: 12,
        r_pane: 0,
        r_field: 8,
        r_ctl: 8,
        r_row: 6,
        r_most: 255,
        pill: true,
        control_h: 28.0,
        fonts: FontSet::Geist,
    }
}

fn paper() -> Palette {
    Palette {
        id: ThemeId::Paper,
        dark: false,
        chrome: Chrome::Flat,
        frame: Frame::Plain,
        cards: false,
        screen_style: ScreenStyle::Modern,
        bg: rgb(0xf4f5f7),
        bg2: rgb(0xf4f5f7),
        toolbar: rgb(0xf4f5f7),
        panel: rgb(0xffffff),
        surface: rgb(0xffffff),
        card: rgb(0xffffff),
        field: rgb(0xf7f8fa),
        field_ink: rgb(0x111317),
        edit_bg: rgb(0xffffff),
        hover: rgb(0xeaecef),
        selected: rgb(0xdde1e6),
        seg_on: rgb(0xdbe6fb),
        seg_on_ink: rgb(0x0f2f6b),
        screen: rgb(0xffffff),
        overlay: rgba(0xffffff, 0.94),
        ink: rgb(0x111317),
        muted: rgb(0x555b66),
        faint: rgb(0x858b96),
        disabled: rgb(0xa9aeb7),
        title_ink: rgb(0x111317),
        brand: rgb(0x111317),
        line: rgba(0x111317, 0.09),
        line_strong: rgba(0x111317, 0.18),
        border: rgb(0x7d838d),
        accent: rgb(0x1f5fd1),
        accent_hover: rgb(0x174cab),
        accent_ink: rgb(0x1f5fd1),
        on_accent: rgb(0xffffff),
        run: rgb(0x16803c),
        stop: rgb(0xc0392b),
        warn: rgb(0xa35f00),
        info: rgb(0x1f5fd1),
        ch1: rgb(0xba7f00),
        ch2: rgb(0x0f7b3e),
        math: rgb(0xa3207f),
        trigger: rgb(0xd35400),
        more: [rgb(0x2b74f0), rgb(0xd62a0a), rgb(0x078ca6), rgb(0x3431b4), rgb(0x6d6d6d), rgb(0x7f2a00)],
        markers: [rgb(0x1f5fd1), rgb(0xc2570c)],
        grid: rgba(0x111317, 0.08),
        grid_axis: rgba(0x111317, 0.28),
        cursor: rgb(0x1f5fd1),
        decode: rgb(0x6b3fb0),
        r_box: 10,
        r_pane: 0,
        r_field: 6,
        r_ctl: 6,
        r_row: 5,
        r_most: 255,
        pill: false,
        control_h: 28.0,
        fonts: FontSet::Geist,
    }
}

/// The palette of a published list of colours.
fn published(id: ThemeId, t: &Published) -> Palette {
    let s = &t.shape;
    let line = t.line.map(|c| rgba(c >> 8, (c & 0xff) as f32 / 255.0));
    let (surface, ink) = (rgb(t.surface), rgb(t.ink));
    let framed = matches!(s.frame, Frame::Tonal | Frame::Terminal | Frame::Double | Frame::Drawing);
    // white lines on the drawing's blue show their squares; elsewhere the grid stays behind
    let grid = match s.frame {
        Frame::Drawing => [0.14, 0.34],
        _ if t.dark => [0.07, 0.2],
        _ => [0.08, 0.24],
    };
    Palette {
        id,
        dark: t.dark,
        chrome: if framed { Chrome::Floating } else { Chrome::Flat },
        frame: s.frame,
        cards: false,
        screen_style: ScreenStyle::Modern,
        bg: rgb(t.bg),
        bg2: rgb(t.bg),
        toolbar: if s.frame == Frame::Terminal { surface } else { rgb(t.bg) },
        panel: if s.frame == Frame::Drawing { rgb(t.bg) } else { surface },
        surface,
        card: surface,
        field: rgb(t.field),
        field_ink: ink,
        edit_bg: rgb(t.field),
        hover: rgb(t.surface_2),
        selected: rgb(t.selected),
        seg_on: rgb(t.selected),
        seg_on_ink: ink,
        screen: rgb(t.screen),
        overlay: rgba(t.screen, if t.dark { 0.92 } else { 0.94 }),
        ink,
        muted: rgb(t.muted),
        faint: rgb(t.faint),
        disabled: mix(surface, ink, 0.38),
        title_ink: if s.frame == Frame::Double { rgb(t.accent_ink) } else { ink },
        brand: if matches!(s.frame, Frame::Double | Frame::Neon) { rgb(t.accent_ink) } else { ink },
        line: line[0],
        line_strong: line[1],
        border: rgb(t.border),
        accent: rgb(t.accent),
        accent_hover: rgb(t.accent_hover),
        accent_ink: rgb(t.accent_ink),
        on_accent: rgb(t.on_accent),
        run: rgb(t.ok),
        stop: rgb(t.warn),
        warn: rgb(t.caution),
        info: rgb(t.info),
        ch1: rgb(t.traces[0]),
        ch2: rgb(t.traces[1]),
        math: rgb(t.traces[2]),
        trigger: rgb(t.trigger),
        more: t.more.map(rgb),
        markers: [rgb(t.info), rgb(t.trigger)],
        grid: rgba(t.ink, grid[0]),
        grid_axis: rgba(t.ink, grid[1]),
        cursor: rgb(t.info),
        decode: rgb(t.traces[2]),
        r_box: s.window,
        r_pane: s.panel,
        r_field: s.control,
        r_ctl: s.button.min(s.control),
        r_row: s.control - s.control / 4,
        r_most: s.button,
        pill: s.button == 255,
        control_h: 28.0,
        fonts: if s.mono { FontSet::Mono } else { FontSet::Geist },
    }
}

/// Indexed by [`ThemeId::index`].
static PALETTES: LazyLock<Vec<Palette>> = LazyLock::new(|| {
    let own = vec![bugra(), bugra_light(), lab(), hantek(), graphite(), midnight(), paper()];
    own.into_iter().chain(ThemeId::ALL.into_iter().filter_map(|id| id.published().map(|t| published(id, t)))).collect()
});

impl Palette {
    /// The place of reference `k` (R1, R2) in [`Palette::more`].
    pub const fn reference_slot(k: usize) -> usize {
        4 - k
    }

    /// The colour of reference `k`, on the screen and in figures.
    pub fn reference(&self, k: usize) -> Color32 {
        self.more[Self::reference_slot(k)]
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);
/// The font set in the context now: 0 none yet, 1 Geist, 2 system, 3 mono.
static FONTS_IN: AtomicU8 = AtomicU8::new(0);

/// The active palette.
pub fn p() -> &'static Palette {
    &PALETTES[CURRENT.load(Ordering::Relaxed) as usize % PALETTES.len()]
}

/// The screen is drawn as on the DSO2D15.
pub fn hantek_screen() -> bool {
    p().screen_style == ScreenStyle::Hantek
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

/// The hover fill inside a field (spin box, drop-down): the field shaded towards its ink.
pub fn field_hover() -> Color32 {
    mix(p().field, p().field_ink, 0.09)
}

/// A colour faded into the pane ground: a fill behind text in that colour.
pub fn dim(c: Color32, k: f32) -> Color32 {
    mix(p().panel, c, k)
}

/// `r` pixels round, or as round as the theme allows.
pub fn round(r: u8) -> CornerRadius {
    CornerRadius::same(r.min(p().r_most))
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

/// The family of a figure font (the same files the figure exports use).
pub fn fig_family(f: Font) -> FontFamily {
    FontFamily::Name(
        match f {
            Font::Regular => "fig-regular",
            Font::Medium => "fig-medium",
            Font::Bold => "fig-bold",
            Font::Mono => "fig-mono",
            Font::MonoBold => "fig-mono-bold",
            Font::Serif => "fig-serif",
            Font::SerifBold => "fig-serif-bold",
        }
        .into(),
    )
}

fn font_key(f: Font) -> &'static str {
    match f {
        Font::Regular => "geist",
        Font::Medium => "geist-medium",
        Font::Bold => "geist-semibold",
        Font::Mono => "mono",
        Font::MonoBold => "mono-semibold",
        Font::Serif => "liberation-serif",
        Font::SerifBold => "liberation-serif-bold",
    }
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
    for f in Font::ALL {
        add(font_key(f), FontData::from_static(f.data()));
    }
    // one width for all letters takes more room: a little smaller, the lines stay as long
    for f in [Font::Mono, Font::MonoBold] {
        add(if f == Font::Mono { "ui-mono" } else { "ui-mono-semibold" }, FontData::from_static(f.data()).tweak(FontTweak { scale: 0.92, ..Default::default() }));
    }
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
        FontSet::Mono => ("ui-mono", "ui-mono", "ui-mono-semibold"),
    };
    let fallback_prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let fallback_mono = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let with = |first: &str, rest: &[String]| std::iter::once(first.to_string()).chain(rest.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, with(regular, &fallback_prop));
    fonts.families.insert(FontFamily::Monospace, with("mono", &fallback_mono));
    fonts.families.insert(medium(), with(mid, &fallback_prop));
    fonts.families.insert(semibold(), with(strong, &fallback_prop));
    fonts.families.insert(mono_bold(), with("mono-semibold", &fallback_mono));
    // the figure editor draws with the very fonts of the exported files, whatever the theme
    for f in Font::ALL {
        let rest = [font_key(f.fallback()).to_string()].into_iter().chain(fallback_prop.iter().cloned()).collect::<Vec<_>>();
        fonts.families.insert(fig_family(f), with(font_key(f), &rest));
    }
    ctx.set_fonts(fonts);
}

/// A context with the fonts in, for tests that lay out a part of the interface without a window.
#[cfg(test)]
pub fn without_a_window() -> egui::Context {
    let ctx = egui::Context::default();
    set_fonts(&ctx, FontSet::Geist);
    ctx
}

/// Makes `id` the active theme: tokens, fonts and egui's own widget style.
pub fn apply(ctx: &egui::Context, id: ThemeId) {
    CURRENT.store(id.index() as u8, Ordering::Relaxed);
    let p = p();
    let want = match p.fonts {
        FontSet::Geist => 1,
        FontSet::System => 2,
        FontSet::Mono => 3,
    };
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
        // a scroll bar under the pointer stays clear of what is beside it
        sp.scroll.bar_width = 6.0;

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
        v.extreme_bg_color = p.edit_bg;
        v.text_edit_bg_color = Some(p.edit_bg);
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
        let generic = if p.field_ink == p.ink { p.field } else { p.edit_bg };
        for (state, fill, stroke) in [
            (&mut w.inactive, generic, p.line_strong),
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
    if p.frame != Frame::Glow {
        painter.rect_filled(screen, CornerRadius::ZERO, p.bg);
        let edge = |inset: f32, width: f32, c: Color32| {
            painter.rect_stroke(screen.shrink(inset), CornerRadius::ZERO, Stroke::new(width, c), StrokeKind::Inside);
        };
        match p.frame {
            Frame::Double => {
                edge(0.0, 1.0, p.border);
                edge(2.0, 1.0, p.border);
            }
            Frame::Drawing => {
                edge(0.0, 1.0, p.line_strong);
                edge(3.0, 1.0, p.line_strong);
            }
            _ => {}
        }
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
        Chrome::Floating => {
            let pane = egui::Frame::new().fill(fill).inner_margin(inner).outer_margin(gap).corner_radius(CornerRadius::same(p.r_pane));
            match p.frame {
                Frame::Glow => {
                    pane.stroke(Stroke::new(1.0, p.line)).shadow(egui::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(90) })
                }
                Frame::Double => pane.stroke(Stroke::new(1.0, p.border)),
                Frame::Drawing => pane.stroke(Stroke::new(1.0, p.line_strong)),
                _ => pane,
            }
        }
    }
}

/// The corners of a fill that reaches to these corners of its pane.
pub fn pane_corners(nw: bool, ne: bool, sw: bool, se: bool) -> CornerRadius {
    let r = |at: bool| if at && is_floating() { p().r_pane } else { 0 };
    CornerRadius { nw: r(nw), ne: r(ne), sw: r(sw), se: r(se) }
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

/// Panes with gaps between them.
pub fn is_floating() -> bool {
    p().chrome == Chrome::Floating
}

/// Lab's glow: halos around lamps, white knobs, the accent as it is for outlines.
pub fn is_glowing() -> bool {
    p().frame == Frame::Glow
}

/// Traces with a soft light around them.
pub fn neon() -> bool {
    p().frame == Frame::Neon
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A colour in linear light.
    fn linear(c: Color32) -> [f64; 3] {
        [c.r(), c.g(), c.b()].map(|v| {
            let v = v as f64 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        })
    }

    fn times(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
        m.map(|r| (0..3).map(|i| r[i] * v[i]).sum())
    }

    /// How far apart two colours look, in OKLab; about 0.02 is just seen side by side.
    fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
        let lab = |v: [f64; 3]| {
            let lms = times([[0.4122, 0.5363, 0.0514], [0.2119, 0.6807, 0.1074], [0.0883, 0.2817, 0.6300]], v.map(|v| v.clamp(0.0, 1.0)));
            times([[0.2105, 0.7936, -0.0041], [1.9780, -2.4286, 0.4506], [0.0259, 0.7828, -0.8087]], lms.map(f64::cbrt))
        };
        let (a, b) = (lab(a), lab(b));
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
    }

    /// How clearly `ink` stands out from `ground` (the ratio of the WCAG: 4.5 for text, 3 for
    /// large text and lines), with what is behind a translucent ground.
    fn contrast(ink: Color32, ground: Color32, behind: Color32) -> f64 {
        // (its colours are premultiplied)
        let over = |c: u8, under: u8| (c as f64 + under as f64 * (1.0 - ground.a() as f64 / 255.0)).round().min(255.0) as u8;
        let ground = Color32::from_rgb(over(ground.r(), behind.r()), over(ground.g(), behind.g()), over(ground.b(), behind.b()));
        let light = |c: Color32| {
            let [r, g, b] = linear(c);
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (light(ink), light(ground));
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_theme_of_the_gallery_is_there_under_its_name() {
        for (key, id) in [
            ("bugra", ThemeId::Bugra),
            ("paper", ThemeId::Paper),
            ("scope", ThemeId::Hantek),
            ("tonal-mor", ThemeId::TonalPurple),
            ("tonal-mor-acik", ThemeId::TonalPurpleLight),
            ("tonal-yesil", ThemeId::TonalGreen),
            ("seftali", ThemeId::Peach),
            ("tunc", ThemeId::Bronze),
            ("synthwave-84", ThemeId::Synthwave),
            ("murekkep", ThemeId::Ink),
            ("ozalit", ThemeId::Blueprint),
            ("nord", ThemeId::Nord),
            ("dracula", ThemeId::Dracula),
            ("mocha", ThemeId::Mocha),
            ("tokyo-night", ThemeId::TokyoNight),
            ("gruvbox-dark", ThemeId::Gruvbox),
            ("rose-pine", ThemeId::RosePine),
            ("everforest", ThemeId::Everforest),
            ("kanagawa", ThemeId::Kanagawa),
            ("one-dark", ThemeId::OneDark),
            ("night-owl", ThemeId::NightOwl),
            ("ayu-dark", ThemeId::Ayu),
            ("solarized-dark", ThemeId::SolarizedDark),
            ("latte", ThemeId::Latte),
            ("gruvbox-light", ThemeId::GruvboxLight),
            ("rose-pine-dawn", ThemeId::RosePineDawn),
            ("everforest-light", ThemeId::EverforestLight),
            ("solarized-light", ThemeId::SolarizedLight),
            ("flexoki", ThemeId::Flexoki),
        ] {
            assert_eq!(ThemeId::from_key(key), Some(id), "{key}");
        }
        for (i, id) in ThemeId::ALL.into_iter().enumerate() {
            assert_eq!((id.index(), palette(id).id, ThemeId::from_key(id.key())), (i, id, Some(id)));
            assert!(!id.label().is_empty() && !id.blurb().is_empty(), "{id:?}");
            let other = id.counterpart();
            assert_ne!(palette(other).dark, palette(id).dark, "{id:?} and {other:?}");
        }
        assert_eq!(Group::ALL.map(|g| g.themes().count()), [7, 8, 18]);
        // the settings file has them by these names
        assert_eq!(ron::from_str::<ThemeId>("BugraLight").unwrap(), ThemeId::BugraLight);
    }

    #[test]
    fn text_can_be_read_on_what_is_behind_it() {
        for id in ThemeId::ALL {
            let p = palette(id);
            let pairs = [
                ("ink on read-outs", p.ink, p.overlay, 7.0),
                ("muted on read-outs", p.muted, p.overlay, 4.5),
                ("faint on read-outs", p.faint, p.overlay, 3.0),
                ("faint on the screen", p.faint, p.screen, 3.0),
                ("CH1 on the screen", p.ch1, p.screen, 3.0),
                ("CH2 on the screen", p.ch2, p.screen, 3.0),
                ("MATH on the screen", p.math, p.screen, 3.0),
                ("cursors on the screen", p.cursor, p.screen, 3.0),
                ("letters of the cursors", p.screen, p.cursor, 3.0),
                ("letters of the trigger", p.screen, p.trigger, 3.0),
                ("ink on the panel", p.ink, p.panel, 7.0),
                ("muted on the panel", p.muted, p.panel, 4.5),
                ("faint on the panel", p.faint, p.panel, 3.0),
                ("ink on a card", p.ink, p.card, 4.5),
                ("muted on a card", p.muted, p.card, 3.0),
                ("ink in a dialog", p.ink, p.surface, 7.0),
                ("muted in a dialog", p.muted, p.surface, 4.5),
                ("a value in its field", p.field_ink, p.field, 7.0),
                ("ink in a text box", p.ink, p.edit_bg, 7.0),
                ("the chosen segment", p.seg_on_ink, p.seg_on, 4.5),
                ("on the main button", p.on_accent, p.accent, 3.0),
                ("the selected row", p.ink, p.selected, 4.5),
            ];
            for (what, ink, ground, least) in pairs {
                let c = contrast(ink, ground, p.screen);
                assert!(c >= least, "{id:?}: {what}: {c:.2}, not {least}");
            }
        }
    }

    #[test]
    fn the_traces_of_a_theme_look_unlike_each_other() {
        // as seen without the red, or the green, cones (Machado, Oliveira and Fernandes, 2009)
        let without_red = [[0.1523, 1.0526, -0.2049], [0.1145, 0.7863, 0.0992], [-0.0039, -0.0481, 1.0520]];
        let without_green = [[0.3673, 0.8606, -0.2280], [0.2801, 0.6725, 0.0474], [-0.0118, 0.0429, 0.9689]];
        for id in ThemeId::ALL {
            let p = palette(id);
            let all: Vec<[f64; 3]> = [p.ch1, p.ch2, p.math].into_iter().chain(p.more).map(linear).collect();
            for (i, &a) in all.iter().enumerate() {
                for (j, &b) in all.iter().enumerate().skip(i + 1) {
                    assert!(apart(a, b) > 0.11, "{id:?}: traces {i} and {j}: {:.3}", apart(a, b));
                    let blind = [without_red, without_green].map(|m| apart(times(m, a), times(m, b)));
                    let blind = blind[0].min(blind[1]);
                    assert!(blind > 0.03, "{id:?}: traces {i} and {j} without a cone: {blind:.3}");
                }
            }
        }
    }
}
