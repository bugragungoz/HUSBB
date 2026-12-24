//! The icon set: single-stroke outlines on a 24-unit grid with round caps and joins, drawn for
//! HUSBB. Each icon is a small SVG rendered once per pixel size into a white mask and tinted when
//! painted, so it follows the theme and stays crisp at any scale.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use eframe::egui::{self, Color32, Painter, Rect, TextureHandle, TextureId, TextureOptions, Vec2, pos2};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Play,
    Stop,
    Single,
    Auto,
    Export,
    SaveAs,
    Settings,
    Close,
    Minus,
    Plus,
    Left,
    Right,
    ChevronRight,
    ChevronDown,
    Caret,
    Eye,
    EyeOff,
    Pause,
    Record,
    Rising,
    Falling,
    Either,
    Reset,
    Update,
    Folder,
    Trash,
    Pointer,
    ZoomBox,
    Markers,
    Note,
    Fit,
    Undo,
    Link,
    Camera,
    LayoutOne,
    LayoutRows,
    LayoutCols,
    LayoutGrid,
    Copy,
    SidePanel,
    BottomPanel,
    Help,
    Check,
    Search,
    Logo,
    Text,
    Arrow,
    Line,
    Shape,
    Ellipse,
    Highlight,
    CursorX,
    CursorY,
    Dot,
    Measure,
    Magnify,
    Redo,
    Github,
    Figure,
    Palette,
    Contrast,
    Curve,
}

const FRAME: &str = r#"<rect x="3.5" y="5" width="17" height="14" rx="2.2"/>"#;

/// The drawing of each icon: SVG elements in a 24 x 24 box. Strokes are white and unfilled
/// unless an element says otherwise.
fn body(icon: Icon) -> String {
    let s = match icon {
        Icon::Play => r#"<path d="M8.5 5.8v12.4L18.6 12z"/>"#,
        Icon::Stop => r#"<rect x="6.5" y="6.5" width="11" height="11" rx="2"/>"#,
        Icon::Pause => r#"<path d="M9 6.5v11M15 6.5v11"/>"#,
        Icon::Record => r#"<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2.6" fill="white" stroke="none"/>"#,
        Icon::Single => r#"<path d="M3 17h5.5V7h7v10H21"/>"#,
        Icon::Auto => {
            r#"<path d="M4 8.5v-3A1.5 1.5 0 0 1 5.5 4h3M15.5 4h3A1.5 1.5 0 0 1 20 5.5v3M20 15.5v3a1.5 1.5 0 0 1-1.5 1.5h-3M8.5 20h-3A1.5 1.5 0 0 1 4 18.5v-3"/><path d="M7.5 12c1.2-3.2 3.3-3.2 4.5 0s3.3 3.2 4.5 0"/>"#
        }
        Icon::Export => r#"<path d="M12 14.5V4.5M8 8.5l4-4 4 4M5 13.5v5A1.5 1.5 0 0 0 6.5 20h11a1.5 1.5 0 0 0 1.5-1.5v-5"/>"#,
        Icon::SaveAs => r#"<path d="M12 4.5v10M8 10.5l4 4 4-4M5 13.5v5A1.5 1.5 0 0 0 6.5 20h11a1.5 1.5 0 0 0 1.5-1.5v-5"/>"#,
        Icon::Settings => r#"<path d="M4 7.5h9M18 7.5h2M4 16.5h3M12 16.5h8"/><circle cx="15.5" cy="7.5" r="2.5"/><circle cx="9.5" cy="16.5" r="2.5"/>"#,
        Icon::Close => r#"<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>"#,
        Icon::Minus => r#"<path d="M6 12h12"/>"#,
        Icon::Plus => r#"<path d="M12 6v12M6 12h12"/>"#,
        Icon::Left => r#"<path d="M14.5 6l-6 6 6 6"/>"#,
        Icon::Right => r#"<path d="M9.5 6l6 6-6 6"/>"#,
        Icon::ChevronRight => r#"<path d="M10 7l5 5-5 5"/>"#,
        Icon::ChevronDown => r#"<path d="M7 10l5 5 5-5"/>"#,
        Icon::Caret => r#"<path d="M8 10.5l4 4 4-4"/>"#,
        Icon::Eye => r#"<path d="M2.8 12C4.8 8 8 6 12 6s7.2 2 9.2 6c-2 4-5.2 6-9.2 6s-7.2-2-9.2-6z"/><circle cx="12" cy="12" r="2.8"/>"#,
        Icon::EyeOff => r#"<path d="M2.8 12C4.8 8 8 6 12 6s7.2 2 9.2 6c-2 4-5.2 6-9.2 6s-7.2-2-9.2-6z"/><circle cx="12" cy="12" r="2.8"/><path d="M4.5 4.5l15 15"/>"#,
        Icon::Rising => r#"<path d="M3 18h6.5V6H21"/><path d="M7 11l2.5-2.5L12 11"/>"#,
        Icon::Falling => r#"<path d="M3 6h6.5v12H21"/><path d="M7 13l2.5 2.5L12 13"/>"#,
        Icon::Either => r#"<path d="M3 18h4.5V6h9v12H21"/><path d="M5 11l2.5-2.5L10 11M14 13l2.5 2.5L19 13"/>"#,
        Icon::Reset => r#"<path d="M5 8.5A7.8 7.8 0 1 1 4.2 12"/><path d="M5 4v4.5h4.5"/>"#,
        Icon::Update => r#"<path d="M19.6 10.6A7.8 7.8 0 0 0 5.4 8.4M4.4 13.4a7.8 7.8 0 0 0 14.2 2.2"/><path d="M5 4v4.6h4.6M19 20v-4.6h-4.6"/>"#,
        Icon::Folder => r#"<path d="M3.5 7A1.5 1.5 0 0 1 5 5.5h4l2 2.5h8a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z"/>"#,
        Icon::Trash => {
            r#"<path d="M4.5 7h15M9.5 7V5.5a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1V7M6.5 7l.9 11.6A1.5 1.5 0 0 0 8.9 20h6.2a1.5 1.5 0 0 0 1.5-1.4L17.5 7M10.5 11v5M13.5 11v5"/>"#
        }
        Icon::Pointer => r#"<path d="M6 4l13 6.5-5.8 1.9-2.4 5.6z"/>"#,
        Icon::ZoomBox => r#"<circle cx="10.5" cy="10.5" r="6"/><path d="M15 15l4.5 4.5M8 10.5h5M10.5 8v5"/>"#,
        Icon::Markers => r#"<path d="M8 4v16M16 4v16M8 4.5h3.5v3H8M16 4.5h3.5v3H16"/>"#,
        Icon::Note => {
            r#"<path d="M5.5 5h13A1.5 1.5 0 0 1 20 6.5v8a1.5 1.5 0 0 1-1.5 1.5H11l-4 3.5V16H5.5A1.5 1.5 0 0 1 4 14.5v-8A1.5 1.5 0 0 1 5.5 5z"/><path d="M8 9h8M8 12h5"/>"#
        }
        Icon::Fit => {
            r#"<path d="M4 8.5v-3A1.5 1.5 0 0 1 5.5 4h3M15.5 4h3A1.5 1.5 0 0 1 20 5.5v3M20 15.5v3a1.5 1.5 0 0 1-1.5 1.5h-3M8.5 20h-3A1.5 1.5 0 0 1 4 18.5v-3"/><rect x="8.5" y="8.5" width="7" height="7" rx="1.2"/>"#
        }
        Icon::Contrast => r#"<circle cx="12" cy="12" r="7.5"/><path d="M12 4.5a7.5 7.5 0 0 1 0 15z" fill="white" stroke="none"/>"#,
        Icon::Curve => {
            r#"<path d="M3.5 19.5c5.5 0 5.5-13.5 17-13.5"/><circle cx="4.6" cy="14.6" r="1.5" fill="white" stroke="none"/><circle cx="12.6" cy="14" r="1.5" fill="white" stroke="none"/><circle cx="12.2" cy="5.6" r="1.5" fill="white" stroke="none"/><circle cx="19" cy="10.4" r="1.5" fill="white" stroke="none"/>"#
        }
        Icon::Undo => r#"<path d="M9 13.5L4.5 9 9 4.5"/><path d="M4.5 9h10a5 5 0 0 1 0 10H11"/>"#,
        Icon::Link => r#"<path d="M10.5 13.5a3.5 3.5 0 0 0 5 0l3-3a3.5 3.5 0 0 0-5-5l-1 1"/><path d="M13.5 10.5a3.5 3.5 0 0 0-5 0l-3 3a3.5 3.5 0 0 0 5 5l1-1"/>"#,
        Icon::Camera => {
            r#"<path d="M4 8.5A1.5 1.5 0 0 1 5.5 7h2.3l1.4-2h5.6l1.4 2h2.3A1.5 1.5 0 0 1 20 8.5v9a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 17.5z"/><circle cx="12" cy="12.8" r="3.3"/>"#
        }
        Icon::LayoutOne => FRAME,
        Icon::LayoutRows => return format!(r#"{FRAME}<path d="M3.5 12h17"/>"#),
        Icon::LayoutCols => return format!(r#"{FRAME}<path d="M12 5v14"/>"#),
        Icon::LayoutGrid => return format!(r#"{FRAME}<path d="M3.5 12h17M12 5v14"/>"#),
        Icon::SidePanel => return format!(r#"{FRAME}<path d="M14.5 5v14"/>"#),
        Icon::BottomPanel => return format!(r#"{FRAME}<path d="M3.5 14h17"/>"#),
        Icon::Copy => {
            r#"<rect x="8.5" y="8.5" width="11.5" height="11.5" rx="2"/><path d="M15.5 8.5v-3A1.5 1.5 0 0 0 14 4H5.5A1.5 1.5 0 0 0 4 5.5V14a1.5 1.5 0 0 0 1.5 1.5h3"/>"#
        }
        Icon::Help => r#"<circle cx="12" cy="12" r="8.5"/><path d="M9.7 9.6a2.4 2.4 0 1 1 3.3 2.2c-.6.3-1 .8-1 1.5v.4"/><circle cx="12" cy="16.7" r=".5" fill="white"/>"#,
        Icon::Check => r#"<path d="M5.5 12.5l4.2 4.2L18.5 8"/>"#,
        Icon::Search => r#"<circle cx="10.5" cy="10.5" r="6"/><path d="M15 15l4.5 4.5"/>"#,
        Icon::Logo => r#"<rect x="2.5" y="4.5" width="19" height="15" rx="3.5"/><path d="M5.5 13.5h2.4l1.9-4.6 3 7.2 2-5.2 1.2 2.6h2.5"/>"#,
        Icon::Text => r#"<path d="M5.5 7.5V5h13v2.5M12 5v14M9 19h6"/>"#,
        Icon::Arrow => r#"<path d="M5 19L18 6M10 5.5h8.5V14"/>"#,
        Icon::Line => r#"<path d="M6 18L18 6"/><circle cx="6" cy="18" r="1.9" fill="white" stroke="none"/><circle cx="18" cy="6" r="1.9" fill="white" stroke="none"/>"#,
        Icon::Shape => r#"<rect x="4" y="6" width="16" height="12" rx="1.6"/>"#,
        Icon::Ellipse => r#"<ellipse cx="12" cy="12" rx="8.5" ry="6.2"/>"#,
        Icon::Highlight => r#"<rect x="8" y="4" width="8" height="16" fill="white" fill-opacity=".38" stroke="none"/><path d="M8 4v16M16 4v16"/>"#,
        Icon::CursorX => r#"<path d="M12 9v11.5"/><path d="M8.2 3.5h7.6L12 8z" fill="white"/>"#,
        Icon::CursorY => r#"<path d="M3.5 12H15"/><path d="M20.5 8.2v7.6L16 12z" fill="white"/>"#,
        Icon::Dot => r#"<path d="M3 15c3-8.5 6-8.5 9 0s6 8.5 9 0" stroke-opacity=".7"/><circle cx="7.5" cy="8.6" r="2.7" fill="white" stroke="none"/>"#,
        Icon::Measure => r#"<path d="M4 5.5v13M20 5.5v13M5 12h14M8.4 8.8L5.2 12l3.2 3.2M15.6 8.8l3.2 3.2-3.2 3.2"/>"#,
        Icon::Magnify => {
            r#"<rect x="10.5" y="3.5" width="10" height="9" rx="1.2"/><rect x="3.5" y="15.5" width="5" height="4.5" rx=".8"/><path d="M3.5 15.5l7-12M8.5 20l12-7.5" stroke-opacity=".6"/>"#
        }
        Icon::Redo => r#"<path d="M15 13.5l4.5-4.5L15 4.5"/><path d="M19.5 9h-10a5 5 0 0 0 0 10H13"/>"#,
        Icon::Github => {
            r#"<path d="M9 21v-3.2c-3.6-.6-5.5-2.6-5.5-6.3 0-1.4.5-2.6 1.3-3.5-.2-1-.2-2.3.4-3.7 0 0 1.4-.2 3.4 1.3a11 11 0 0 1 6.8 0c2-1.5 3.4-1.3 3.4-1.3.6 1.4.6 2.7.4 3.7.8.9 1.3 2.1 1.3 3.5 0 3.7-1.9 5.7-5.5 6.3V21"/><path d="M9 18.6c-3 .9-3.8-1.2-5.6-1.8"/>"#
        }
        Icon::Figure => r#"<rect x="3.5" y="3.5" width="17" height="17" rx="2.2"/><path d="M3.5 8h17M6.5 15.5c1.5-4.2 3-4.2 4.5 0s3 4.2 4.5 0"/>"#,
        Icon::Palette => {
            r#"<path d="M12 3.5a8.5 8.5 0 0 0 0 17c1 0 1.6-.7 1.6-1.5 0-.5-.2-.9-.5-1.2-.3-.3-.5-.7-.5-1.2 0-.9.7-1.6 1.6-1.6h1.9a4.4 4.4 0 0 0 4.4-4.4C20.5 6.9 16.7 3.5 12 3.5z"/><circle cx="7.8" cy="11" r="1.2" fill="white" stroke="none"/><circle cx="10.5" cy="7.4" r="1.2" fill="white" stroke="none"/><circle cx="15" cy="7.6" r="1.2" fill="white" stroke="none"/>"#
        }
    };
    s.to_string()
}

/// Strokes come out about 1.3 px wide at small sizes and 1.6 units at large ones.
fn svg(icon: Icon, px: u16, ppp: f32) -> String {
    let stroke_px = (px as f32 * 1.6 / 24.0).max(1.3 * ppp);
    let w = stroke_px * 24.0 / px as f32;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{px}" height="{px}" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="{w:.3}" stroke-linecap="round" stroke-linejoin="round">{}</svg>"##,
        body(icon)
    )
}

static CACHE: LazyLock<Mutex<HashMap<(Icon, u16), TextureHandle>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn texture(ctx: &egui::Context, icon: Icon, px: u16) -> Option<TextureId> {
    let mut cache = CACHE.lock().ok()?;
    if let Some(t) = cache.get(&(icon, px)) {
        return Some(t.id());
    }
    let ppp = ctx.pixels_per_point();
    let tree = resvg::usvg::Tree::from_str(&svg(icon, px, ppp), &resvg::usvg::Options::default(), &resvg::usvg::Resolvers::default()).ok()?;
    let mut pm = resvg::tiny_skia::Pixmap::new(px as u32, px as u32)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut pm.as_mut());
    let img = egui::ColorImage::from_rgba_premultiplied([px as usize, px as usize], pm.data());
    let tex = ctx.load_texture(format!("icon-{icon:?}-{px}"), img, TextureOptions::LINEAR);
    let id = tex.id();
    cache.insert((icon, px), tex);
    Some(id)
}

/// Paints `icon` centred in `rect` (its smaller side), in `color`, aligned to whole pixels.
pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let ctx = p.ctx();
    let ppp = ctx.pixels_per_point();
    let px = (rect.width().min(rect.height()) * ppp).round().clamp(6.0, 256.0) as u16;
    let Some(tex) = texture(ctx, icon, px) else { return };
    let size = px as f32 / ppp;
    let c = rect.center();
    let min = pos2(((c.x - size / 2.0) * ppp).round() / ppp, ((c.y - size / 2.0) * ppp).round() / ppp);
    p.image(tex, Rect::from_min_size(min, Vec2::splat(size)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), color);
}

/// The HUSBB mark: a screen with a trace, in the accent.
pub fn paint_logo(p: &Painter, rect: Rect) {
    paint(p, rect, Icon::Logo, super::theme::p().accent_ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Icon; 60] = [
        Icon::Play,
        Icon::Stop,
        Icon::Single,
        Icon::Auto,
        Icon::Export,
        Icon::SaveAs,
        Icon::Settings,
        Icon::Close,
        Icon::Minus,
        Icon::Plus,
        Icon::Left,
        Icon::Right,
        Icon::ChevronRight,
        Icon::ChevronDown,
        Icon::Caret,
        Icon::Eye,
        Icon::EyeOff,
        Icon::Pause,
        Icon::Record,
        Icon::Rising,
        Icon::Falling,
        Icon::Either,
        Icon::Reset,
        Icon::Folder,
        Icon::Trash,
        Icon::Pointer,
        Icon::ZoomBox,
        Icon::Markers,
        Icon::Note,
        Icon::Fit,
        Icon::Undo,
        Icon::Link,
        Icon::Camera,
        Icon::LayoutOne,
        Icon::LayoutRows,
        Icon::LayoutCols,
        Icon::LayoutGrid,
        Icon::Copy,
        Icon::SidePanel,
        Icon::BottomPanel,
        Icon::Help,
        Icon::Check,
        Icon::Search,
        Icon::Logo,
        Icon::Text,
        Icon::Arrow,
        Icon::Line,
        Icon::Shape,
        Icon::Ellipse,
        Icon::Highlight,
        Icon::CursorX,
        Icon::CursorY,
        Icon::Dot,
        Icon::Measure,
        Icon::Magnify,
        Icon::Redo,
        Icon::Github,
        Icon::Figure,
        Icon::Palette,
        Icon::Contrast,
    ];

    /// Every icon parses and draws something.
    #[test]
    fn icons_render() {
        for icon in ALL {
            let tree = resvg::usvg::Tree::from_str(&svg(icon, 32, 1.0), &resvg::usvg::Options::default(), &resvg::usvg::Resolvers::default())
                .unwrap_or_else(|e| panic!("{icon:?}: {e}"));
            let mut pm = resvg::tiny_skia::Pixmap::new(32, 32).unwrap();
            resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut pm.as_mut());
            assert!(pm.data().chunks(4).any(|px| px[3] > 0), "{icon:?} is empty");
        }
    }
}
