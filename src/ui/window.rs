//! HUSBB's own window frame: the toolbar is the title bar, in the colours of the theme. It moves
//! the window, a double click makes it fill the screen or gives its size back, and the three
//! buttons stand at its right end. The edges size the window as those of the system do.

use eframe::egui::{self, Color32, CornerRadius, CursorIcon, Rect, ResizeDirection, Response, Sense, Stroke, StrokeKind, Ui, ViewportCommand, pos2, vec2};

use super::{HusbbApp, theme};

/// How near the edge the pointer sizes the window.
const EDGE: f32 = 5.0;
/// Width of one of the three buttons.
const BUTTON_W: f32 = 42.0;

/// macOS keeps its own frame: its three buttons belong to the system's menu and full screen.
pub const DEFAULT_OWN: bool = cfg!(not(target_os = "macos"));

/// Whether the toolbar is the title bar. (Pictures for the manual show the window without one.)
pub fn own(app: &HusbbApp) -> bool {
    app.prefs.own_frame && !app.ephemeral
}

/// Fills the screen, keeping the task bar in view, and in the frame chosen, from the first picture on.
pub fn at_start(app: &HusbbApp, ctx: &egui::Context) {
    if app.ephemeral {
        return;
    }
    if own(app) != DEFAULT_OWN {
        ctx.send_viewport_cmd(ViewportCommand::Decorations(!own(app)));
    }
    if app.prefs.start_maximized {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
    }
}

fn filled(ctx: &egui::Context) -> (bool, bool) {
    ctx.input(|i| (i.viewport().maximized == Some(true), i.viewport().fullscreen == Some(true)))
}

fn fill_or_restore(app: &mut HusbbApp, ctx: &egui::Context) {
    let (maximized, fullscreen) = filled(ctx);
    if fullscreen || app.fullscreen {
        full_screen(app, ctx, false);
    } else {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
}

/// The commands that make the window cover the whole screen, or end that. On Windows a window with a
/// frame of its own that is maximized draws only as far as the task bar (winit answers
/// WM_NCCALCSIZE with the work area): covering the screen, it had a black strip there. So it stops
/// being maximized first, and is again afterwards.
fn full_screen_steps(on: bool, maximized: bool) -> Vec<ViewportCommand> {
    match (on, maximized) {
        (true, true) => vec![ViewportCommand::Maximized(false), ViewportCommand::Fullscreen(true)],
        (false, true) => vec![ViewportCommand::Fullscreen(false), ViewportCommand::Maximized(true)],
        (_, false) => vec![ViewportCommand::Fullscreen(on)],
    }
}

/// Covers the whole screen (F11), or gives back what was before.
pub fn full_screen(app: &mut HusbbApp, ctx: &egui::Context, on: bool) {
    if on && !app.fullscreen {
        app.was_maximized = cfg!(windows) && filled(ctx).0;
    }
    app.fullscreen = on;
    for c in full_screen_steps(on, app.was_maximized) {
        ctx.send_viewport_cmd(c);
    }
}

/// Moves the window by the free parts of the toolbar; call it before the toolbar's controls, which
/// then lie over it.
pub fn drag_bar(app: &mut HusbbApp, ui: &Ui, bar: Rect) {
    let r = ui.interact(bar, ui.scope_id().with("window_bar"), Sense::click_and_drag());
    if r.double_clicked() {
        fill_or_restore(app, ui.ctx());
    } else if r.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Button {
    Minimize,
    Fill,
    Restore,
    Close,
}

/// The three buttons, from the right end of the toolbar to the left.
pub fn buttons(app: &mut HusbbApp, ui: &mut Ui) {
    let (maximized, fullscreen) = filled(ui.ctx());
    let was = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = 0.0;
    if button(ui, Button::Close).on_hover_text("Close").clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }
    let (kind, tip) = if maximized || fullscreen { (Button::Restore, "Restore the window's size") } else { (Button::Fill, "Fill the screen") };
    if button(ui, kind).on_hover_text(tip).clicked() {
        fill_or_restore(app, ui.ctx());
    }
    if button(ui, Button::Minimize).on_hover_text("Minimize").clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    ui.spacing_mut().item_spacing.x = was;
}

fn button(ui: &mut Ui, kind: Button) -> Response {
    let t = theme::p();
    let floating = theme::is_floating();
    // to the corner of the window, where the pointer lands without aiming
    let h = if floating { 34.0 } else { ui.max_rect().height() };
    let (rect, resp) = ui.allocate_exact_size(vec2(if floating { 38.0 } else { BUTTON_W }, h), Sense::click());
    let mut ink = t.muted;
    if resp.hovered() {
        let fill = if kind == Button::Close { t.stop } else { t.hover };
        ui.painter().rect_filled(rect, if floating { theme::ctl_radius(h) } else { CornerRadius::ZERO }, fill);
        ink = if kind == Button::Close { on(fill) } else { t.ink };
    }
    let (p, c, s) = (ui.painter(), rect.center(), Stroke::new(1.2, ink));
    let k = 4.5;
    match kind {
        Button::Minimize => {
            p.line_segment([c - vec2(k, 0.0), c + vec2(k, 0.0)], s);
        }
        Button::Fill => {
            p.rect_stroke(Rect::from_center_size(c, vec2(2.0 * k, 2.0 * k)), CornerRadius::same(2), s, StrokeKind::Middle);
        }
        Button::Restore => {
            let front = Rect::from_min_size(c + vec2(-k, -k + 2.0), vec2(2.0 * k - 2.0, 2.0 * k - 2.0));
            p.rect_stroke(front, CornerRadius::same(2), s, StrokeKind::Middle);
            let (l, u, r) = (front.left() + 2.0, front.top() - 2.0, front.right() + 2.0);
            p.line(vec![pos2(l, u), pos2(r, u), pos2(r, front.bottom() - 2.0)], s);
        }
        Button::Close => {
            p.line_segment([c - vec2(k, k), c + vec2(k, k)], s);
            p.line_segment([c + vec2(-k, k), c + vec2(k, -k)], s);
        }
    }
    resp
}

/// Black or white, whichever is read better on `fill`.
fn on(fill: Color32) -> Color32 {
    if egui::Rgba::from(fill).intensity() > 0.18 { Color32::BLACK } else { Color32::WHITE }
}

/// Which edge or corner of `window` is at `p`.
fn edge_at(window: Rect, p: egui::Pos2) -> Option<ResizeDirection> {
    use ResizeDirection as D;
    if !window.contains(p) {
        return None;
    }
    let near = |d: f32| d < EDGE;
    // corners reach further along the edges
    let corner = |d: f32| d < 3.0 * EDGE;
    let (l, r, u, d) = (p.x - window.left(), window.right() - p.x, p.y - window.top(), window.bottom() - p.y);
    if !(near(l) || near(r) || near(u) || near(d)) {
        return None;
    }
    Some(match (corner(l), corner(r), corner(u), corner(d)) {
        (true, _, true, _) => D::NorthWest,
        (_, true, true, _) => D::NorthEast,
        (true, _, _, true) => D::SouthWest,
        (_, true, _, true) => D::SouthEast,
        _ if near(l) => D::West,
        _ if near(r) => D::East,
        _ if near(u) => D::North,
        _ => D::South,
    })
}

/// Sizes the window at its edges and draws its outline; after everything else, so that its pointer
/// is the one seen.
pub fn edges(ctx: &egui::Context) {
    if filled(ctx) != (false, false) {
        return;
    }
    let window = ctx.viewport_rect();
    let (at, pressed, busy) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_pressed(), i.pointer.is_decidedly_dragging()));
    if let Some(d) = at.filter(|_| !busy).and_then(|p| edge_at(window, p)) {
        use ResizeDirection as D;
        ctx.set_cursor_icon(match d {
            D::North | D::South => CursorIcon::ResizeVertical,
            D::East | D::West => CursorIcon::ResizeHorizontal,
            D::NorthWest | D::SouthEast => CursorIcon::ResizeNwSe,
            D::NorthEast | D::SouthWest => CursorIcon::ResizeNeSw,
        });
        if pressed {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("window_outline"));
    ctx.layer_painter(layer).rect_stroke(window, CornerRadius::ZERO, Stroke::new(1.0, theme::p().line_strong), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the real Windows: covering the screen from a maximized window leaves no strip, and the
    /// window is maximized again afterwards.
    #[cfg(windows)]
    #[test]
    fn full_screen_reaches_the_edges() {
        use std::time::{Duration, Instant};
        use winit::application::ApplicationHandler;
        use winit::event::WindowEvent;
        use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
        use winit::platform::windows::EventLoopBuilderExtWindows;
        use winit::window::{Fullscreen, Window, WindowId};

        #[derive(Default)]
        struct Trial {
            window: Option<Window>,
            step: usize,
            next: Option<Instant>,
            sizes: Vec<(u32, u32)>,
            screen: (u32, u32),
        }
        impl Trial {
            fn send(&self, steps: Vec<ViewportCommand>) {
                let w = self.window.as_ref().unwrap();
                for c in steps {
                    match c {
                        ViewportCommand::Maximized(on) => w.set_maximized(on),
                        ViewportCommand::Fullscreen(on) => w.set_fullscreen(on.then_some(Fullscreen::Borderless(None))),
                        c => panic!("{c:?}"),
                    }
                }
            }
        }
        impl ApplicationHandler for Trial {
            fn resumed(&mut self, el: &ActiveEventLoop) {
                let w = el.create_window(Window::default_attributes().with_decorations(false).with_maximized(true)).unwrap();
                self.screen = w.current_monitor().unwrap().size().into();
                self.window = Some(w);
                self.next = Some(Instant::now() + Duration::from_millis(700));
            }
            fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
            fn about_to_wait(&mut self, el: &ActiveEventLoop) {
                if self.next.is_none_or(|t| Instant::now() < t) {
                    return el.set_control_flow(ControlFlow::wait_duration(Duration::from_millis(20)));
                }
                self.sizes.push(self.window.as_ref().unwrap().inner_size().into());
                match self.step {
                    // as it was: the strip
                    0 => self.send(vec![ViewportCommand::Fullscreen(true)]),
                    1 => self.send(vec![ViewportCommand::Fullscreen(false)]),
                    2 => self.send(full_screen_steps(true, true)),
                    3 => self.send(full_screen_steps(false, true)),
                    _ => return el.exit(),
                }
                self.step += 1;
                self.next = Some(Instant::now() + Duration::from_millis(700));
            }
        }
        let mut t = Trial::default();
        EventLoop::builder().with_any_thread(true).build().unwrap().run_app(&mut t).unwrap();
        // (straight to the log: what a test prints is not shown when it passes)
        let _ =
            std::io::Write::write_fmt(&mut std::io::stderr(), format_args!("screen {:?}, maximized / full screen before / back / now / back: {:?}\n", t.screen, t.sizes));
        assert_eq!(t.sizes[3], t.screen, "covers the screen");
        assert_eq!(t.sizes[4], t.sizes[0], "maximized again");
    }

    #[test]
    fn maximized_ends_before_the_screen_is_covered() {
        use ViewportCommand::{Fullscreen, Maximized};
        assert_eq!(full_screen_steps(true, true), [Maximized(false), Fullscreen(true)]);
        assert_eq!(full_screen_steps(false, true), [Fullscreen(false), Maximized(true)]);
        assert_eq!(full_screen_steps(true, false), [Fullscreen(true)]);
    }

    #[test]
    fn edges_and_corners() {
        let w = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));
        for (x, y, want) in [
            (1.0, 300.0, Some(ResizeDirection::West)),
            (999.0, 300.0, Some(ResizeDirection::East)),
            (500.0, 2.0, Some(ResizeDirection::North)),
            (500.0, 598.0, Some(ResizeDirection::South)),
            (10.0, 1.0, Some(ResizeDirection::NorthWest)),
            (998.0, 590.0, Some(ResizeDirection::SouthEast)),
            (500.0, 300.0, None),
            (10.0, 10.0, None),
            (-3.0, 300.0, None),
        ] {
            assert_eq!(edge_at(w, pos2(x, y)), want, "at {x}, {y}");
        }
        assert_eq!(on(Color32::from_rgb(0xe8, 0x70, 0x5a)), Color32::BLACK);
        assert_eq!(on(Color32::from_rgb(0xa6, 0x3a, 0x25)), Color32::WHITE);
    }
}
