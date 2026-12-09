//! Controls in the instrument style: flat bordered buttons, segmented selectors, spin boxes with
//! a value list, collapsible sections, small switches.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

use super::icons::{self, Icon};
use super::theme;

fn font() -> FontId {
    FontId::new(12.5, theme::medium())
}

/// Small upper-case label, as on instrument panels.
pub fn caps(text: &str) -> RichText {
    RichText::new(text.to_uppercase()).font(FontId::new(10.5, theme::medium())).color(theme::MUTED).extra_letter_spacing(0.6)
}

pub fn caption(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).size(11.5).color(theme::MUTED));
}

pub fn led(p: &egui::Painter, c: Pos2, color: Color32, r: f32) {
    p.circle_filled(c, r + 2.0, color.gamma_multiply(0.18));
    p.circle_filled(c, r, color);
}

/// Flat bordered button, 26 px high, optional icon.
pub fn button(ui: &mut Ui, icon: Option<Icon>, label: &str) -> Response {
    button_ex(ui, icon, label, true, false)
}

pub fn button_ex(ui: &mut Ui, icon: Option<Icon>, label: &str, enabled: bool, active: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), font(), theme::INK);
    let icon_w = if icon.is_some() { if label.is_empty() { 14.0 } else { 20.0 } } else { 0.0 };
    let pad = if label.is_empty() { 6.0 } else { 10.0 };
    let size = vec2(galley.size().x + icon_w + 2.0 * pad, theme::CONTROL_H);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let hovered = enabled && resp.hovered();
        let pressed = enabled && resp.is_pointer_button_down_on();
        let fill = if active || pressed { theme::SELECTED } else if hovered { theme::HOVER } else { theme::FIELD };
        let stroke = if hovered { Color32::from_rgb(0x55, 0x51, 0x4b) } else { theme::BORDER };
        let fg = if enabled { theme::INK } else { theme::DISABLED_INK };
        let p = ui.painter();
        p.rect(rect, CornerRadius::same(theme::RADIUS), fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        let mut x = rect.left() + pad;
        if let Some(ic) = icon {
            let r = Rect::from_center_size(pos2(x + 7.0, rect.center().y), Vec2::splat(14.0));
            icons::paint(p, r, ic, fg);
            x += icon_w;
        }
        p.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, label, font(), fg);
    }
    resp
}

/// The RUN/STOP key: one button, its LED green while running and red while stopped.
pub fn run_stop(ui: &mut Ui, running: Option<bool>, enabled: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(96.0, theme::CONTROL_H), if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let hovered = enabled && resp.hovered();
        let (color, text) = match running {
            Some(true) => (theme::RUN, "Running"),
            Some(false) => (theme::STOP, "Stopped"),
            None => (theme::FAINT, "Run / Stop"),
        };
        let p = ui.painter();
        let fill = if hovered { theme::HOVER } else { theme::FIELD };
        p.rect(rect, CornerRadius::same(theme::RADIUS), fill, Stroke::new(1.0, theme::dim(color, 0.55)), StrokeKind::Inside);
        let lamp = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(10.0, 10.0));
        p.rect_filled(lamp, CornerRadius::same(2), if enabled { color } else { theme::dim(color, 0.4) });
        let fg = if enabled { theme::INK } else { theme::DISABLED_INK };
        p.text(pos2(rect.left() + 26.0, rect.center().y), Align2::LEFT_CENTER, text, font(), fg);
    }
    resp
}

/// Borderless icon button with a hover fill.
pub fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        if hovered {
            ui.painter().rect_filled(rect, CornerRadius::same(theme::RADIUS), theme::HOVER);
        }
        let ir = Rect::from_center_size(rect.center(), Vec2::splat((size * 0.6).min(16.0)));
        icons::paint(ui.painter(), ir, icon, if hovered { theme::INK } else { theme::MUTED });
    }
    resp.on_hover_text(tooltip)
}

/// Joined buttons; one is selected. Returns true when the value changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) -> bool {
    segmented_with(ui, value, items.iter().map(|(v, l)| (*v, Seg::Text(l))).collect::<Vec<_>>().as_slice(), None)
}

pub fn segmented_icons<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, Icon, &str)]) -> bool {
    let segs: Vec<(T, Seg)> = items.iter().map(|(v, i, t)| (*v, Seg::Icon(*i, t))).collect();
    segmented_with(ui, value, &segs, None)
}

#[derive(Clone, Copy)]
pub enum Seg<'a> {
    Text(&'a str),
    /// Text with a coloured square, e.g. a channel.
    Colored(&'a str, Color32),
    Icon(Icon, &'a str),
}

pub fn segmented_with<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, Seg)], full_width: Option<f32>) -> bool {
    let widths: Vec<f32> = items
        .iter()
        .map(|(_, s)| match s {
            Seg::Text(t) => ui.painter().layout_no_wrap(t.to_string(), font(), theme::INK).size().x + 20.0,
            Seg::Colored(t, _) => ui.painter().layout_no_wrap(t.to_string(), font(), theme::INK).size().x + 32.0,
            Seg::Icon(..) => 30.0,
        })
        .collect();
    let natural: f32 = widths.iter().sum();
    let scale = full_width.map_or(1.0, |w| (w / natural).max(1.0));
    let total = natural * scale;
    let (outer, _) = ui.allocate_exact_size(vec2(total, theme::CONTROL_H), Sense::hover());
    let mut changed = false;
    let mut x = outer.left();
    let p = ui.painter().clone();
    p.rect(outer, CornerRadius::same(theme::RADIUS), theme::FIELD, Stroke::NONE, StrokeKind::Inside);
    for (i, ((v, seg), w)) in items.iter().zip(&widths).enumerate() {
        let r = Rect::from_min_size(pos2(x, outer.top()), vec2(w * scale, outer.height()));
        x += w * scale;
        let resp = ui.interact(r, ui.scope_id().with(("seg", outer.min.x as i32, outer.min.y as i32, i)), Sense::click());
        let selected = *value == *v;
        if resp.clicked() && !selected {
            *value = *v;
            changed = true;
        }
        let fill = if selected { theme::SELECTED } else if resp.hovered() { theme::HOVER } else { Color32::TRANSPARENT };
        let cr = CornerRadius {
            nw: if i == 0 { theme::RADIUS } else { 0 },
            sw: if i == 0 { theme::RADIUS } else { 0 },
            ne: if i + 1 == items.len() { theme::RADIUS } else { 0 },
            se: if i + 1 == items.len() { theme::RADIUS } else { 0 },
        };
        p.rect_filled(r, cr, fill);
        if i > 0 && !selected && *value != items[i - 1].0 {
            p.line_segment([pos2(r.left(), r.top() + 5.0), pos2(r.left(), r.bottom() - 5.0)], Stroke::new(1.0, theme::BORDER));
        }
        let fg = if selected { theme::INK } else { theme::MUTED };
        match seg {
            Seg::Text(t) => {
                p.text(r.center(), Align2::CENTER_CENTER, *t, font(), fg);
            }
            Seg::Colored(t, c) => {
                let g = p.layout_no_wrap(t.to_string(), font(), fg);
                let x0 = r.center().x - (g.size().x + 12.0) / 2.0;
                p.rect_filled(Rect::from_center_size(pos2(x0 + 3.5, r.center().y), vec2(7.0, 7.0)), CornerRadius::same(1), *c);
                p.galley(pos2(x0 + 12.0, r.center().y - g.size().y / 2.0), g, fg);
            }
            Seg::Icon(ic, tip) => {
                icons::paint(&p, Rect::from_center_size(r.center(), Vec2::splat(16.0)), *ic, fg);
                resp.on_hover_text(*tip);
            }
        }
    }
    p.rect_stroke(outer, CornerRadius::same(theme::RADIUS), Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
    changed
}

/// 30x16 switch.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(30.0, 16.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
        let p = ui.painter();
        let track = if *on { theme::dim(theme::ACCENT, 0.75) } else { theme::FIELD };
        let outline = if *on { theme::dim(theme::ACCENT, 0.75) } else if resp.hovered() { theme::MUTED } else { theme::BORDER };
        p.rect(rect, CornerRadius::same(8), track, Stroke::new(1.0, outline), StrokeKind::Inside);
        let x = egui::lerp(rect.left() + 8.0..=rect.right() - 8.0, t);
        p.circle_filled(pos2(x, rect.center().y), 5.0, if *on { theme::SCREEN_BG } else { theme::MUTED });
    }
    resp
}

/// Checkbox in the theme: a 14 px square with a check.
pub fn check(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let g = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(12.5), theme::INK);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(20.0 + g.size().x, 20.0), Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let p = ui.painter();
    let b = Rect::from_min_size(pos2(rect.left(), rect.center().y - 7.0), vec2(14.0, 14.0));
    p.rect(b, CornerRadius::same(2), if *value { theme::SELECTED } else { theme::FIELD }, Stroke::new(1.0, if resp.hovered() { theme::MUTED } else { theme::BORDER }), StrokeKind::Inside);
    if *value {
        let c = b.center();
        p.line(vec![c + vec2(-3.5, 0.0), c + vec2(-1.0, 2.5), c + vec2(3.5, -2.5)], Stroke::new(1.6, theme::INK));
    }
    p.galley(pos2(rect.left() + 20.0, rect.center().y - g.size().y / 2.0), g, theme::INK);
    resp
}

/// Result of a spin box: a step (-1, 0, +1) or a value picked from its list.
#[derive(Default)]
pub struct Spin {
    pub step: i32,
    pub pick: Option<f64>,
}

/// Mouse wheel movement this frame in points (positive: wheel up), from the raw events.
pub fn wheel(ui: &Ui) -> f32 {
    ui.input(|i| {
        i.events
            .iter()
            .map(|e| match e {
                egui::Event::MouseWheel { unit, delta, .. } => {
                    let d = delta.y + delta.x;
                    match unit {
                        egui::MouseWheelUnit::Point => d,
                        egui::MouseWheelUnit::Line => d * 50.0,
                        egui::MouseWheelUnit::Page => d * 400.0,
                    }
                }
                _ => 0.0,
            })
            .sum()
    })
}

/// `[-]  value  [+]` in one box. With `menu`, clicking the value opens the list of values. The
/// mouse wheel deliberately does nothing here: scrolling the panel must never change the scope.
pub fn spin(ui: &mut Ui, id_salt: impl std::hash::Hash + std::fmt::Debug, text: &str, width: f32, menu: Option<&[(f64, String)]>) -> Spin {
    let mut out = Spin::default();
    let (rect, _) = ui.allocate_exact_size(vec2(width, theme::CONTROL_H - 2.0), Sense::hover());
    let id = ui.scope_id().with(("spin", id_salt));
    let p = ui.painter().clone();
    p.rect(rect, CornerRadius::same(theme::RADIUS), theme::FIELD, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
    let cell = 22.0;
    let minus = Rect::from_min_size(rect.min, vec2(cell, rect.height()));
    let plus = Rect::from_min_size(pos2(rect.right() - cell, rect.top()), vec2(cell, rect.height()));
    let mid = Rect::from_min_max(pos2(minus.right(), rect.top()), pos2(plus.left(), rect.bottom()));
    for (r, icon, d, salt) in [(minus, Icon::Minus, -1, "m"), (plus, Icon::Plus, 1, "p")] {
        let resp = ui.interact(r, id.with(salt), Sense::click());
        if resp.hovered() {
            p.rect_filled(r.shrink(1.0), CornerRadius::same(2), theme::HOVER);
        }
        if resp.clicked() {
            out.step = d;
        }
        icons::paint(&p, Rect::from_center_size(r.center(), Vec2::splat(12.0)), icon, theme::INK);
    }
    for x in [minus.right(), plus.left()] {
        p.line_segment([pos2(x, rect.top() + 4.0), pos2(x, rect.bottom() - 4.0)], Stroke::new(1.0, theme::LINE));
    }
    let value_resp = ui.interact(mid, id.with("v"), if menu.is_some() { Sense::click() } else { Sense::hover() });
    if value_resp.hovered() && menu.is_some() {
        p.rect_filled(mid, CornerRadius::ZERO, theme::HOVER);
    }
    p.text(mid.center(), Align2::CENTER_CENTER, text, FontId::new(12.5, theme::mono_bold()), theme::INK);
    if let Some(items) = menu {
        egui::Popup::menu(&value_resp).width(mid.width().max(120.0)).show(|ui| {
            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                for (v, label) in items {
                    let selected = label == text;
                    let r = ui.selectable_label(selected, RichText::new(label).font(theme::mono(12.5)));
                    if selected && !ui.ctx().memory(|m| m.everything_is_visible()) {
                        r.scroll_to_me(None);
                    }
                    if r.clicked() {
                        out.pick = Some(*v);
                        ui.close();
                    }
                }
            });
        });
    }
    out
}

/// A collapsible section with an upper-case title and an optional summary on the right.
pub fn section(ui: &mut Ui, id_salt: &str, title: &str, summary: Option<&str>, default_open: bool, body: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(("section", id_salt));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    if resp.clicked() {
        state.toggle(ui);
    }
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::ZERO, theme::HOVER.gamma_multiply(0.5));
    }
    let icon = if state.is_open() { Icon::ChevronDown } else { Icon::ChevronRight };
    icons::paint(p, Rect::from_center_size(pos2(rect.left() + 7.0, rect.center().y), Vec2::splat(11.0)), icon, theme::MUTED);
    p.text(
        pos2(rect.left() + 18.0, rect.center().y),
        Align2::LEFT_CENTER,
        title.to_uppercase(),
        FontId::new(10.5, theme::semibold()),
        theme::MUTED,
    );
    if let Some(s) = summary {
        p.text(pos2(rect.right() - 2.0, rect.center().y), Align2::RIGHT_CENTER, s, theme::mono(11.5), theme::FAINT);
    }
    state.show_body_unindented(ui, |ui| {
        ui.add_space(2.0);
        body(ui);
        ui.add_space(8.0);
    });
    let y = ui.cursor().top();
    ui.painter().line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.0, theme::LINE));
    ui.add_space(1.0);
}

pub const LABEL_W: f32 = 86.0;

/// `label   content` with a fixed label column.
pub fn row<R>(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(LABEL_W, theme::CONTROL_H), Sense::hover());
        ui.painter().text(pos2(r.left(), r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(12.5), theme::MUTED);
        body(ui)
    })
    .inner
}

/// `label   value` read-only.
pub fn value_row(ui: &mut Ui, label: &str, value: &str, color: Color32) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(LABEL_W, 18.0), Sense::hover());
        ui.painter().text(pos2(r.left(), r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(12.5), theme::MUTED);
        ui.label(RichText::new(value).font(theme::mono(12.5)).color(color));
    });
}

/// Text tabs with an underline on the selected one.
pub fn tab_bar<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (v, label) in items {
            let g = ui.painter().layout_no_wrap(label.to_string(), FontId::new(12.5, theme::medium()), theme::INK);
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 32.0), Sense::click());
            let selected = *value == *v;
            if resp.clicked() {
                *value = *v;
            }
            let p = ui.painter();
            if resp.hovered() && !selected {
                p.rect_filled(r.shrink2(vec2(0.0, 4.0)), CornerRadius::same(theme::RADIUS), theme::HOVER);
            }
            let fg = if selected { theme::INK } else { theme::MUTED };
            p.galley(r.center() - g.size() / 2.0, g, fg);
            if selected {
                p.rect_filled(Rect::from_min_max(pos2(r.left() + 6.0, r.bottom() - 2.0), pos2(r.right() - 6.0, r.bottom())), CornerRadius::ZERO, theme::ACCENT);
            }
        }
    });
}

/// A styled drop-down.
pub fn combo<T: PartialEq + Copy>(ui: &mut Ui, id_salt: &str, value: &mut T, width: f32, items: &[(T, String)]) -> bool {
    let current = items.iter().find(|(v, _)| v == value).map_or(String::new(), |(_, l)| l.clone());
    let mut changed = false;
    egui::ComboBox::from_id_salt(id_salt).width(width).selected_text(RichText::new(current).size(12.5)).show_ui(ui, |ui| {
        for (v, label) in items {
            if ui.selectable_label(*value == *v, RichText::new(label).size(12.5)).clicked() && *value != *v {
                *value = *v;
                changed = true;
            }
        }
    });
    changed
}

/// Vertical 1 px divider for toolbars.
pub fn divider(ui: &mut Ui, h: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(9.0, h), Sense::hover());
    ui.painter().line_segment([r.center_top(), r.center_bottom()], Stroke::new(1.0, theme::LINE));
}
