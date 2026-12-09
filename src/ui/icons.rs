//! Single-stroke outline icons on a 24-unit grid, drawn with the painter so they follow the theme.

use eframe::egui::epaint::{CircleShape, PathShape, PathStroke};
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

/// Paints `icon` into `rect` (square), in `color`.
pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = rect.width().min(rect.height()) / 24.0;
    let o = rect.center() - eframe::egui::vec2(12.0 * s, 12.0 * s);
    let at = |x: f32, y: f32| -> Pos2 { pos2(o.x + x * s, o.y + y * s) };
    let width = (1.7 * s).max(1.2);
    let stroke = Stroke::new(width, color);
    let line = |pts: &[(f32, f32)]| {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| at(x, y)).collect();
        p.add(Shape::Path(PathShape::line(v, PathStroke::new(width, color))));
    };
    let closed = |pts: &[(f32, f32)]| {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| at(x, y)).collect();
        p.add(Shape::Path(PathShape::closed_line(v, PathStroke::new(width, color))));
    };
    let filled = |pts: &[(f32, f32)]| {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| at(x, y)).collect();
        p.add(Shape::convex_polygon(v, color, Stroke::NONE));
    };
    let circle = |x: f32, y: f32, r: f32| {
        p.add(Shape::Circle(CircleShape::stroke(at(x, y), r * s, stroke)));
    };
    match icon {
        Icon::Play => filled(&[(8.0, 5.5), (18.5, 12.0), (8.0, 18.5)]),
        Icon::Stop => filled(&[(7.0, 7.0), (17.0, 7.0), (17.0, 17.0), (7.0, 17.0)]),
        Icon::Pause => {
            filled(&[(7.0, 6.0), (10.5, 6.0), (10.5, 18.0), (7.0, 18.0)]);
            filled(&[(13.5, 6.0), (17.0, 6.0), (17.0, 18.0), (13.5, 18.0)]);
        }
        Icon::Record => {
            p.add(Shape::Circle(CircleShape::filled(at(12.0, 12.0), 5.5 * s, color)));
        }
        Icon::Single => line(&[(3.5, 17.0), (8.0, 17.0), (8.0, 7.0), (16.0, 7.0), (16.0, 17.0), (20.5, 17.0)]),
        Icon::Auto => {
            line(&[(5.0, 19.0), (15.0, 9.0)]);
            line(&[(17.5, 3.5), (17.5, 7.5)]);
            line(&[(15.5, 5.5), (19.5, 5.5)]);
            line(&[(8.0, 4.5), (8.0, 7.5)]);
            line(&[(6.5, 6.0), (9.5, 6.0)]);
        }
        Icon::Export => {
            line(&[(12.0, 4.0), (12.0, 14.5)]);
            line(&[(7.5, 10.0), (12.0, 14.5), (16.5, 10.0)]);
            line(&[(4.5, 15.5), (4.5, 19.5), (19.5, 19.5), (19.5, 15.5)]);
        }
        Icon::SaveAs | Icon::Folder => closed(&[(3.5, 6.5), (9.5, 6.5), (11.5, 8.5), (20.5, 8.5), (20.5, 18.5), (3.5, 18.5)]),
        Icon::Settings => {
            for (y, k) in [(7.0, 15.0), (12.0, 8.5), (17.0, 13.0)] {
                line(&[(4.0, y), (k - 2.2, y)]);
                line(&[(k + 2.2, y), (20.0, y)]);
                circle(k, y, 2.2);
            }
        }
        Icon::Close => {
            line(&[(6.5, 6.5), (17.5, 17.5)]);
            line(&[(17.5, 6.5), (6.5, 17.5)]);
        }
        Icon::Minus => line(&[(6.0, 12.0), (18.0, 12.0)]),
        Icon::Plus => {
            line(&[(6.0, 12.0), (18.0, 12.0)]);
            line(&[(12.0, 6.0), (12.0, 18.0)]);
        }
        Icon::ChevronDown => line(&[(6.5, 9.5), (12.0, 15.0), (17.5, 9.5)]),
        Icon::Left => line(&[(14.5, 6.5), (9.0, 12.0), (14.5, 17.5)]),
        Icon::Right | Icon::ChevronRight => line(&[(9.5, 6.5), (15.0, 12.0), (9.5, 17.5)]),
        Icon::Caret => filled(&[(7.5, 10.0), (16.5, 10.0), (12.0, 15.0)]),
        Icon::Eye | Icon::EyeOff => {
            let top: Vec<(f32, f32)> = (0..=16).map(|i| {
                let t = i as f32 / 16.0;
                (3.0 + 18.0 * t, 12.0 - 6.5 * (t * std::f32::consts::PI).sin())
            }).collect();
            let bottom: Vec<(f32, f32)> = top.iter().map(|&(x, y)| (x, 24.0 - y)).collect();
            line(&top);
            line(&bottom);
            circle(12.0, 12.0, 2.8);
            if icon == Icon::EyeOff {
                line(&[(4.0, 20.0), (20.0, 4.0)]);
            }
        }
        Icon::Rising => {
            line(&[(3.5, 18.0), (9.0, 18.0), (15.0, 6.0), (20.5, 6.0)]);
            line(&[(9.5, 12.5), (12.0, 10.0), (14.5, 12.5)]);
        }
        Icon::Falling => {
            line(&[(3.5, 6.0), (9.0, 6.0), (15.0, 18.0), (20.5, 18.0)]);
            line(&[(9.5, 11.5), (12.0, 14.0), (14.5, 11.5)]);
        }
        Icon::Either => {
            line(&[(3.5, 18.0), (7.0, 18.0), (10.5, 6.0), (13.5, 6.0), (17.0, 18.0), (20.5, 18.0)]);
        }
        Icon::Reset => {
            let arc: Vec<(f32, f32)> = (0..=20)
                .map(|i| {
                    let a = (40.0 + 290.0 * i as f32 / 20.0).to_radians();
                    (12.0 + 7.0 * a.cos(), 12.0 - 7.0 * a.sin())
                })
                .collect();
            line(&arc);
            let (ex, ey) = arc[0];
            line(&[(ex - 4.0, ey - 0.5), (ex, ey), (ex + 0.5, ey - 4.0)]);
        }
        Icon::Trash => {
            line(&[(4.5, 7.0), (19.5, 7.0)]);
            line(&[(9.5, 7.0), (9.5, 4.5), (14.5, 4.5), (14.5, 7.0)]);
            closed(&[(6.5, 7.0), (17.5, 7.0), (16.5, 19.5), (7.5, 19.5)]);
        }
        Icon::Pointer => closed(&[(6.5, 3.5), (6.5, 18.5), (10.2, 14.8), (13.0, 20.5), (15.4, 19.4), (12.7, 13.8), (17.8, 13.8)]),
        Icon::ZoomBox => {
            circle(10.5, 10.5, 6.0);
            line(&[(15.0, 15.0), (20.0, 20.0)]);
            line(&[(7.8, 10.5), (13.2, 10.5)]);
            line(&[(10.5, 7.8), (10.5, 13.2)]);
        }
        Icon::Markers => {
            line(&[(8.0, 6.0), (8.0, 20.5)]);
            line(&[(16.0, 6.0), (16.0, 20.5)]);
            filled(&[(5.5, 3.5), (10.5, 3.5), (10.5, 7.0), (5.5, 7.0)]);
            filled(&[(13.5, 3.5), (18.5, 3.5), (18.5, 7.0), (13.5, 7.0)]);
            line(&[(10.0, 14.0), (14.0, 14.0)]);
        }
        Icon::Note => {
            closed(&[(4.0, 5.0), (20.0, 5.0), (20.0, 15.5), (11.0, 15.5), (7.0, 19.5), (7.0, 15.5), (4.0, 15.5)]);
            line(&[(7.5, 8.8), (16.5, 8.8)]);
            line(&[(7.5, 12.0), (13.5, 12.0)]);
        }
        Icon::Fit => {
            line(&[(4.0, 9.0), (4.0, 4.0), (9.0, 4.0)]);
            line(&[(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)]);
            line(&[(20.0, 15.0), (20.0, 20.0), (15.0, 20.0)]);
            line(&[(9.0, 20.0), (4.0, 20.0), (4.0, 15.0)]);
            line(&[(7.5, 14.5), (10.5, 10.0), (13.0, 12.5), (16.5, 8.5)]);
        }
        Icon::Undo => {
            line(&[(8.5, 6.0), (4.5, 10.0), (8.5, 14.0)]);
            let arc: Vec<(f32, f32)> = (0..=12)
                .map(|i| {
                    let a = (90.0 - 180.0 * i as f32 / 12.0).to_radians();
                    (13.5 + 5.5 * a.cos(), 15.5 - 5.5 * a.sin())
                })
                .collect();
            let mut pts = vec![(4.5, 10.0)];
            pts.extend(arc);
            pts.push((9.0, 21.0));
            line(&pts);
        }
        Icon::Link => {
            for (cx, cy) in [(9.0, 15.0), (15.0, 9.0)] {
                let pts: Vec<(f32, f32)> = (0..=24)
                    .map(|i| {
                        let t = i as f32 / 24.0 * std::f32::consts::TAU;
                        let (u, v) = (5.0 * t.cos(), 2.6 * t.sin());
                        let a = -std::f32::consts::FRAC_PI_4;
                        (cx + u * a.cos() - v * a.sin(), cy + u * a.sin() + v * a.cos())
                    })
                    .collect();
                line(&pts);
            }
        }
        Icon::Camera => {
            closed(&[(3.5, 8.0), (8.0, 8.0), (9.5, 5.5), (14.5, 5.5), (16.0, 8.0), (20.5, 8.0), (20.5, 18.5), (3.5, 18.5)]);
            circle(12.0, 13.0, 3.4);
        }
        Icon::LayoutOne | Icon::LayoutRows | Icon::LayoutCols | Icon::LayoutGrid => {
            closed(&[(4.0, 5.0), (20.0, 5.0), (20.0, 19.0), (4.0, 19.0)]);
            if matches!(icon, Icon::LayoutRows | Icon::LayoutGrid) {
                line(&[(4.0, 12.0), (20.0, 12.0)]);
            }
            if matches!(icon, Icon::LayoutCols | Icon::LayoutGrid) {
                line(&[(12.0, 5.0), (12.0, 19.0)]);
            }
        }
        Icon::Copy => {
            closed(&[(8.5, 8.5), (19.5, 8.5), (19.5, 19.5), (8.5, 19.5)]);
            line(&[(5.0, 15.5), (5.0, 5.0), (15.5, 5.0)]);
        }
        Icon::SidePanel => {
            closed(&[(4.0, 5.0), (20.0, 5.0), (20.0, 19.0), (4.0, 19.0)]);
            line(&[(14.5, 5.0), (14.5, 19.0)]);
        }
        Icon::BottomPanel => {
            closed(&[(4.0, 5.0), (20.0, 5.0), (20.0, 19.0), (4.0, 19.0)]);
            line(&[(4.0, 14.0), (20.0, 14.0)]);
        }
        Icon::Help => {
            circle(12.0, 12.0, 8.5);
            line(&[(9.4, 9.6), (10.1, 8.0), (12.0, 7.3), (13.9, 8.0), (14.6, 9.6), (13.9, 11.1), (12.0, 12.3), (12.0, 14.2)]);
            p.add(Shape::Circle(CircleShape::filled(at(12.0, 16.9), 1.1 * s, color)));
        }
    }
}

/// The HUSBB mark: dark tile, hairline edge, green sine (same as assets/icon.svg).
pub fn paint_logo(p: &Painter, rect: Rect) {
    use super::theme;
    let r = (rect.width() * 0.22) as u8;
    p.rect(rect, r, theme::SCREEN_BG, Stroke::new(1.0, theme::BORDER), eframe::egui::StrokeKind::Inside);
    let w = rect.width();
    let pts: Vec<Pos2> = (0..=48)
        .map(|i| {
            let t = i as f32 / 48.0;
            pos2(rect.left() + w * (0.2 + 0.6 * t), rect.center().y - w * 0.19 * (t * std::f32::consts::TAU).sin())
        })
        .collect();
    p.add(Shape::Path(PathShape::line(pts, PathStroke::new((w * 0.075).max(1.5), theme::ACCENT))));
}
