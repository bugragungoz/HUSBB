//! Controls drawn from the theme tokens: outline buttons (pills in Bugra), a split button,
//! segmented selectors, spin boxes with a value list, groups (ruled in Bugra, cards in Lab),
//! switches, checkboxes and chips.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

use super::icons::{self, Icon};
use super::theme::{self, Chrome};

fn font() -> FontId {
    FontId::new(12.5, theme::medium())
}

/// A small label in sentence case: column heads, captions over a control.
pub fn small_label(text: &str) -> RichText {
    RichText::new(text).font(FontId::new(11.5, theme::medium())).color(theme::p().muted)
}

/// Small muted text; it wraps in a row too, so a long one cannot widen a dialog.
pub fn caption(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(RichText::new(text.into()).size(11.5).color(theme::p().muted)).wrap());
}

/// What a section is about, for who asks: an (i) beside its title tells it. Outside a section it
/// is a caption.
pub fn about(ui: &mut Ui, text: impl Into<String>) {
    let text = text.into();
    let id = egui::Id::unique(ABOUT);
    let left = ui.data_mut(|d| match d.get_temp_mut_or_default::<Option<String>>(id) {
        Some(told) => {
            if !told.is_empty() {
                told.push_str("\n\n");
            }
            told.push_str(&text);
            false
        }
        None => true,
    });
    if left {
        caption(ui, text);
    }
}

const ABOUT: &str = "section_about";

/// Runs the body of a section and returns what it says about itself.
fn told(ui: &mut Ui, body: impl FnOnce(&mut Ui)) -> String {
    let id = egui::Id::unique(ABOUT);
    let outer = ui.data_mut(|d| d.get_temp_mut_or_default::<Option<String>>(id).replace(String::new()));
    body(ui);
    ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<Option<String>>(id), outer)).unwrap_or_default()
}

/// The (i) at `x` in the header `rect` of a section, with its explanation.
fn about_mark(ui: &mut Ui, id: egui::Id, rect: Rect, x: f32, text: &str) {
    if text.is_empty() {
        return;
    }
    let r = Rect::from_center_size(pos2(x + 13.0, rect.center().y), Vec2::splat(20.0));
    let resp = ui.interact(r, id.with("about"), Sense::hover());
    let t = theme::p();
    icons::paint(ui.painter(), r.shrink(3.5), Icon::Info, if resp.hovered() { t.ink } else { t.faint });
    resp.on_hover_text(text);
}

/// Settings that are seldom touched, folded away under a line of their own. `set` names those in
/// there that are not as usual.
pub fn more(ui: &mut Ui, id_salt: impl std::hash::Hash + std::fmt::Debug, set: &str, body: impl FnOnce(&mut Ui)) {
    let t = theme::p();
    let id = ui.make_persistent_id(("more", id_salt));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    if resp.clicked() {
        state.toggle(ui);
    }
    let open = state.is_open();
    let ink = if resp.hovered() { t.ink } else { t.muted };
    let pa = ui.painter();
    let cy = rect.center().y;
    let r = pa.text(pos2(rect.left(), cy), Align2::LEFT_CENTER, if open { "Less" } else { "More" }, font(), ink);
    icons::paint(pa, Rect::from_center_size(pos2(r.right() + 10.0, cy), Vec2::splat(12.0)), if open { Icon::ChevronDown } else { Icon::ChevronRight }, ink);
    if !open {
        pa.text(pos2(rect.left() + LABEL_W + 6.0, cy), Align2::LEFT_CENTER, set, FontId::proportional(12.0), t.ink);
    }
    state.show_body_unindented(ui, body);
}

/// A status lamp.
pub fn led(pa: &egui::Painter, c: Pos2, color: Color32, r: f32) {
    if theme::is_glowing() {
        pa.circle_filled(c, r + 2.5, color.gamma_multiply(0.22));
    }
    pa.circle_filled(c, r, color);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Outline,
    Primary,
}

/// Outline button, optional icon.
pub fn button(ui: &mut Ui, icon: Option<Icon>, label: &str) -> Response {
    draw_button(ui, icon, label, true, false, Kind::Outline)
}

/// Outline button that can be disabled or shown as switched on (`active`).
pub fn button_ex(ui: &mut Ui, icon: Option<Icon>, label: &str, enabled: bool, active: bool) -> Response {
    draw_button(ui, icon, label, enabled, active, Kind::Outline)
}

/// The one filled button of a view: the action the view is for.
pub fn primary(ui: &mut Ui, icon: Option<Icon>, label: &str, enabled: bool) -> Response {
    draw_button(ui, icon, label, enabled, false, Kind::Primary)
}

/// A bar with two halves stays on one line by dropping words, then controls, step by step: at
/// step 0 it shows everything. Each step's width is measured as it is drawn, so the widest step
/// that fits is chosen whatever the theme, the interface size or the window.
pub struct BarFit<const STEPS: usize> {
    /// The width the bar needed at each step; 0 until that step has been drawn.
    need: [f32; STEPS],
    /// What the widths depend on: the theme, the interface size and what the bar has to show.
    key: Option<(theme::ThemeId, u32, u32)>,
}

impl<const STEPS: usize> Default for BarFit<STEPS> {
    fn default() -> Self {
        BarFit { need: [0.0; STEPS], key: None }
    }
}

impl<const STEPS: usize> BarFit<STEPS> {
    /// Room kept between the two halves of the bar.
    const GAP: f32 = 12.0;
    /// The narrowest step.
    const LAST: usize = STEPS - 1;

    /// The step to draw a bar of this width at. `shows` stands for what else makes it wider: a
    /// button that is not always there, a number in a label.
    pub fn step(&mut self, ui: &Ui, width: f32, shows: u32) -> usize {
        self.step_for(width, (theme::p().id, (ui.ctx().zoom_factor() * 100.0).round() as u32, shows))
    }

    fn step_for(&mut self, width: f32, key: (theme::ThemeId, u32, u32)) -> usize {
        if self.key != Some(key) {
            *self = BarFit { key: Some(key), ..Default::default() };
        }
        // the first step not known to be too wide; one never drawn is tried
        (0..Self::LAST).find(|&i| self.need[i] == 0.0 || self.need[i] + Self::GAP <= width).unwrap_or(Self::LAST)
    }

    /// After drawing: where the left half ended and the right one began. A step that turned out
    /// too wide is drawn again as the next one, before anyone sees it.
    pub fn measured(&mut self, ui: &Ui, step: usize, width: f32, left_end: f32, right_start: f32) {
        if self.too_wide(step, width, left_end, right_start) {
            ui.ctx().request_discard("the bar is too wide for this step");
            ui.ctx().request_repaint();
        }
    }

    /// Notes what `step` needed; true when that was news, and more than there is.
    fn too_wide(&mut self, step: usize, width: f32, left_end: f32, right_start: f32) -> bool {
        let need = width - (right_start - left_end);
        let first = self.need[step] == 0.0;
        self.need[step] = need;
        first && step < Self::LAST && need + Self::GAP > width
    }
}

/// How wide [`button`] is with this icon and label.
pub fn width_of_button(ui: &Ui, icon: Option<Icon>, label: &str) -> f32 {
    button_width(ui, icon, label).0
}

/// How wide [`segmented`] is with these labels.
pub fn width_of_segmented(ui: &Ui, labels: &[&str]) -> f32 {
    labels.iter().map(|l| ui.painter().layout_no_wrap((*l).to_string(), font(), theme::p().ink).size().x + SEG_PAD).sum()
}

fn button_width(ui: &Ui, icon: Option<Icon>, label: &str) -> (f32, std::sync::Arc<egui::Galley>) {
    let t = theme::p();
    // no colour of its own: the painter gives it the colour of the state (disabled, on accent)
    let galley = ui.painter().layout_no_wrap(label.to_string(), font(), Color32::PLACEHOLDER);
    if label.is_empty() {
        return (t.control_h, galley);
    }
    let pad = if t.pill { 13.0 } else { 10.0 };
    let icon_w = if icon.is_some() { 21.0 } else { 0.0 };
    ((galley.size().x + icon_w + 2.0 * pad - if icon.is_some() { 2.0 } else { 0.0 }).round(), galley)
}

/// Fill, outline and ink of an outline control in its state.
fn outline_colors(enabled: bool, hovered: bool, pressed: bool, active: bool) -> (Color32, Color32, Color32) {
    let t = theme::p();
    if active {
        // switched on: a quiet filled state, so a row of toggles does not turn into a row of accents
        return (if hovered { theme::mix(t.seg_on, t.seg_on_ink, 0.06) } else { t.seg_on }, t.line_strong, t.seg_on_ink);
    }
    let fill = if !enabled {
        Color32::TRANSPARENT
    } else if pressed {
        t.selected
    } else if hovered {
        t.hover
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if !enabled {
        t.line
    } else if hovered {
        if t.pill { t.ink.gamma_multiply(0.75) } else { t.border }
    } else {
        t.line_strong
    };
    (fill, stroke, if enabled { t.ink } else { t.disabled })
}

fn draw_button(ui: &mut Ui, icon: Option<Icon>, label: &str, enabled: bool, active: bool, kind: Kind) -> Response {
    let t = theme::p();
    let h = t.control_h;
    let (w, galley) = button_width(ui, icon, label);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let hovered = enabled && resp.hovered();
        let pressed = enabled && resp.is_pointer_button_down_on();
        let (fill, stroke, fg) = match kind {
            Kind::Primary => (
                if !enabled {
                    t.hover
                } else if hovered {
                    t.accent_hover
                } else {
                    t.accent
                },
                Color32::TRANSPARENT,
                if enabled { t.on_accent } else { t.disabled },
            ),
            Kind::Outline => outline_colors(enabled, hovered, pressed, active),
        };
        let pa = ui.painter();
        pa.rect(rect, theme::ctl_radius(h), fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        if label.is_empty() {
            if let Some(ic) = icon {
                icons::paint(pa, Rect::from_center_size(rect.center(), Vec2::splat(16.0)), ic, fg);
            }
        } else {
            let pad = if t.pill { 13.0 } else { 10.0 };
            let mut x = rect.left() + pad;
            if let Some(ic) = icon {
                icons::paint(pa, Rect::from_center_size(pos2(x + 7.0, rect.center().y), Vec2::splat(16.0)), ic, fg);
                x += 21.0;
            }
            pa.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, fg);
        }
    }
    resp
}

fn caret_width() -> f32 {
    if theme::p().pill { 30.0 } else { 26.0 }
}

/// How wide a [`split_button`] with `label` is (empty: the icon alone).
pub fn split_width(ui: &Ui, label: &str) -> f32 {
    button_width(ui, Some(Icon::Caret), label).0 + caret_width()
}

/// `[icon label | v]`: a main action and a menu of related ones in one control. Returns the
/// main part and the menu part.
pub fn split_button(ui: &mut Ui, icon: Icon, label: &str) -> (Response, Response) {
    let t = theme::p();
    let h = t.control_h;
    let (main_w, galley) = button_width(ui, Some(icon), label);
    let caret_w = caret_width();
    let (rect, _) = ui.allocate_exact_size(vec2(main_w + caret_w, h), Sense::hover());
    let main = Rect::from_min_size(rect.min, vec2(main_w, h));
    let caret = Rect::from_min_max(pos2(main.right(), rect.top()), rect.max);
    let id = ui.scope_id().with(("split", icon as usize));
    let main_resp = ui.interact(main, id.with(0), Sense::click());
    let caret_resp = ui.interact(caret, id.with(1), Sense::click());
    let pa = ui.painter();
    let cr = theme::ctl_radius(h);
    let hovered = main_resp.hovered() || caret_resp.hovered();
    let (_, stroke, fg) = outline_colors(true, hovered, false, false);
    for (r, resp, round) in
        [(main, &main_resp, CornerRadius { nw: cr.nw, sw: cr.sw, ne: 0, se: 0 }), (caret, &caret_resp, CornerRadius { nw: 0, sw: 0, ne: cr.ne, se: cr.se })]
    {
        let fill = if resp.is_pointer_button_down_on() {
            t.selected
        } else if resp.hovered() {
            t.hover
        } else {
            Color32::TRANSPARENT
        };
        pa.rect_filled(r, round, fill);
    }
    pa.rect_stroke(rect, cr, Stroke::new(1.0, stroke), StrokeKind::Inside);
    pa.line_segment([pos2(caret.left(), rect.top() + 6.0), pos2(caret.left(), rect.bottom() - 6.0)], Stroke::new(1.0, t.line_strong));
    let pad = if t.pill { 13.0 } else { 10.0 };
    let icon_x = if label.is_empty() { main.center().x + 1.0 } else { main.left() + pad + 7.0 };
    icons::paint(pa, Rect::from_center_size(pos2(icon_x, main.center().y), Vec2::splat(16.0)), icon, fg);
    pa.galley(pos2(main.left() + pad + 21.0, main.center().y - galley.size().y / 2.0), galley, fg);
    icons::paint(pa, Rect::from_center_size(caret.center() - vec2(if t.pill { 2.0 } else { 0.0 }, 0.0), Vec2::splat(15.0)), Icon::Caret, fg);
    (main_resp, caret_resp)
}

/// The run / stop key. Like the lamp on the scope's own key, the colour shows the state (green
/// running, red stopped); the label names what a click does.
pub fn run_stop(ui: &mut Ui, running: Option<bool>, enabled: bool) -> Response {
    let t = theme::p();
    let h = t.control_h;
    let (state, label, icon) = match running {
        Some(true) => (t.run, "Stop", Icon::Stop),
        Some(false) => (t.stop, "Run", Icon::Play),
        None => (t.faint, "Run", Icon::Play),
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(84.0, h), if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let hovered = enabled && resp.hovered();
        let pa = ui.painter();
        let solid = theme::hantek_screen() && enabled && running.is_some();
        let (fill, stroke) = if solid {
            (if hovered { theme::mix(state, Color32::WHITE, 0.2) } else { state }, Color32::TRANSPARENT)
        } else if enabled && running.is_some() {
            (state.gamma_multiply(if hovered { 0.22 } else { 0.13 }), state.gamma_multiply(0.75))
        } else {
            (if hovered { t.hover } else { Color32::TRANSPARENT }, t.line_strong)
        };
        pa.rect(rect, theme::ctl_radius(h), fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        let fg = if solid {
            Color32::BLACK
        } else if enabled {
            t.ink
        } else {
            t.disabled
        };
        let ic = if enabled && running.is_some() && !solid { state } else { fg };
        icons::paint(pa, Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(15.0)), icon, ic);
        pa.text(pos2(rect.left() + 34.0, rect.center().y), Align2::LEFT_CENTER, label, font(), fg);
    }
    resp
}

/// Round (Bugra) or rounded-square (Lab) icon button with a hover fill.
pub fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if ui.is_rect_visible(rect) {
        let t = theme::p();
        let hovered = resp.hovered();
        if hovered {
            ui.painter().rect_filled(rect, theme::ctl_radius(size), t.hover);
        }
        let ir = Rect::from_center_size(rect.center(), Vec2::splat((size * 0.62).clamp(12.0, 18.0)));
        icons::paint(ui.painter(), ir, icon, if hovered { t.ink } else { t.muted });
    }
    resp.on_hover_text(tooltip)
}

/// A tool: its icon over its name (or alone, without one), lit while it is the one in hand.
pub fn tool_button(ui: &mut Ui, icon: Icon, name: &str, tip: &str, on: bool, enabled: bool) -> Response {
    let t = theme::p();
    let galley = ui.painter().layout_no_wrap(name.to_string(), egui::FontId::proportional(10.5), t.ink);
    let (w, h) = if name.is_empty() { (32.0, 32.0) } else { ((galley.size().x + 10.0).max(38.0), 44.0) };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let pa = ui.painter();
        let round = CornerRadius::same(t.r_row.min(8));
        let ink = match (enabled, on, resp.hovered()) {
            (false, ..) => t.faint.gamma_multiply(0.6),
            (_, true, _) => t.seg_on_ink,
            (_, _, true) => t.ink,
            _ => t.muted,
        };
        if on {
            pa.rect_filled(rect, round, t.seg_on);
        } else if enabled && resp.hovered() {
            pa.rect_filled(rect, round, t.hover);
        }
        let mid = if name.is_empty() { rect.center() } else { pos2(rect.center().x, rect.top() + 15.0) };
        icons::paint(pa, Rect::from_center_size(mid, Vec2::splat(17.0)), icon, ink);
        pa.galley_with_override_text_color(pos2(rect.center().x - galley.size().x / 2.0, rect.bottom() - 4.0 - galley.size().y), galley, ink);
    }
    resp.on_hover_text(tip)
}

/// Joined buttons; one is selected. Returns true when the value changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) -> bool {
    segmented_with(ui, value, items.iter().map(|(v, l)| (*v, Seg::Text(l))).collect::<Vec<_>>().as_slice(), None)
}

/// A lower one, for the line over a plot.
pub fn segmented_low<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) -> bool {
    segmented_sized(ui, value, items.iter().map(|(v, l)| (*v, Seg::Text(l))).collect::<Vec<_>>().as_slice(), None, 24.0)
}

pub fn segmented_icons<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, Icon, &str)]) -> bool {
    let segs: Vec<(T, Seg)> = items.iter().map(|(v, i, t)| (*v, Seg::Icon(*i, t))).collect();
    segmented_with(ui, value, &segs, None)
}

/// Room beside the text of a segment, both sides together.
const SEG_PAD: f32 = 22.0;

#[derive(Clone, Copy)]
pub enum Seg<'a> {
    Text(&'a str),
    /// Text with a coloured dot, e.g. a channel.
    Colored(&'a str, Color32),
    Icon(Icon, &'a str),
}

pub fn segmented_with<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, Seg)], full_width: Option<f32>) -> bool {
    segmented_sized(ui, value, items, full_width, theme::p().control_h)
}

fn segmented_sized<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, Seg)], full_width: Option<f32>, h: f32) -> bool {
    let t = theme::p();
    let text_w = |s: &str| ui.painter().layout_no_wrap(s.to_string(), font(), t.ink).size().x;
    let widths: Vec<f32> = items
        .iter()
        .map(|(_, s)| match s {
            Seg::Text(s) => text_w(s) + SEG_PAD,
            Seg::Colored(s, _) => text_w(s) + 32.0,
            Seg::Icon(..) => 32.0,
        })
        .collect();
    let natural: f32 = widths.iter().sum();
    let scale = full_width.map_or(1.0, |w| (w / natural).max(1.0));
    let (outer, _) = ui.allocate_exact_size(vec2(natural * scale, h), Sense::hover());
    let pa = ui.painter().clone();
    let outer_r = theme::ctl_radius(h);
    let inset = 3.0;
    let inner_r = if t.pill { CornerRadius::same(((h - 2.0 * inset) / 2.0) as u8) } else { CornerRadius::same(t.r_row.saturating_sub(1)) };
    pa.rect(outer, outer_r, if t.pill { Color32::TRANSPARENT } else { t.field }, Stroke::new(1.0, t.line_strong), StrokeKind::Inside);
    let mut changed = false;
    let mut x = outer.left();
    for (i, ((v, seg), w)) in items.iter().zip(&widths).enumerate() {
        let r = Rect::from_min_size(pos2(x, outer.top()), vec2(w * scale, h));
        x += w * scale;
        let resp = ui.interact(r, ui.scope_id().with(("seg", outer.min.x as i32, outer.min.y as i32, i)), Sense::click());
        let selected = *value == *v;
        if resp.clicked() && !selected {
            *value = *v;
            changed = true;
        }
        let inner = r.shrink(inset);
        if selected {
            pa.rect_filled(inner, inner_r, t.seg_on);
        } else if resp.hovered() {
            pa.rect_filled(inner, inner_r, t.hover);
        }
        let fg = if selected {
            t.seg_on_ink
        } else if resp.hovered() {
            t.ink
        } else {
            t.muted
        };
        match seg {
            Seg::Text(s) => {
                pa.text(r.center(), Align2::CENTER_CENTER, *s, font(), fg);
            }
            Seg::Colored(s, c) => {
                let g = pa.layout_no_wrap(s.to_string(), font(), fg);
                let x0 = r.center().x - (g.size().x + 13.0) / 2.0;
                pa.circle_filled(pos2(x0 + 4.0, r.center().y), 4.0, *c);
                pa.galley(pos2(x0 + 13.0, r.center().y - g.size().y / 2.0), g, fg);
            }
            Seg::Icon(ic, tip) => {
                icons::paint(&pa, Rect::from_center_size(r.center(), Vec2::splat(17.0)), *ic, fg);
                resp.on_hover_text(*tip);
            }
        }
    }
    changed
}

/// Switch. Off: a quiet track with a visible outline; on: the accent.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let t = theme::p();
    let (rect, mut resp) = ui.allocate_exact_size(vec2(34.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let k = ui.ctx().animate_bool_with_time(resp.id, *on, 0.14);
        let pa = ui.painter();
        let track = theme::mix(t.hover, t.accent, k);
        let outline = if *on {
            if theme::is_glowing() { t.accent } else { t.accent_ink }
        } else if resp.hovered() {
            t.ink.gamma_multiply(0.7)
        } else {
            t.border
        };
        pa.rect(rect, theme::round(10), track, Stroke::new(1.0, outline), StrokeKind::Inside);
        let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, k);
        let knob = if theme::is_glowing() { Color32::WHITE } else { theme::mix(t.muted, t.on_accent, k) };
        pa.rect_filled(Rect::from_center_size(pos2(x, rect.center().y), Vec2::splat(13.0)), theme::round(7), knob);
    }
    resp
}

/// Checkbox: a 16 px rounded square, filled with the accent and a check when on.
pub fn check(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let t = theme::p();
    let g = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(12.5), t.ink);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(24.0 + g.size().x, 22.0), Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let pa = ui.painter();
    let b = Rect::from_min_size(pos2(rect.left(), rect.center().y - 8.0), vec2(16.0, 16.0));
    if *value {
        pa.rect_filled(b, theme::round(4), if resp.hovered() { t.accent_hover } else { t.accent });
        icons::paint(pa, b.shrink(1.0), Icon::Check, t.on_accent);
    } else {
        let stroke = if resp.hovered() { t.ink.gamma_multiply(0.8) } else { t.border };
        pa.rect(b, theme::round(4), t.field, Stroke::new(1.0, stroke), StrokeKind::Inside);
    }
    pa.galley(pos2(rect.left() + 24.0, rect.center().y - g.size().y / 2.0), g, t.ink);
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

/// `-  value  +` in one field. With `menu`, clicking the value opens the list of values. The
/// mouse wheel deliberately does nothing here: scrolling the panel must never change the scope.
pub fn spin(ui: &mut Ui, id_salt: impl std::hash::Hash + std::fmt::Debug, text: &str, width: f32, menu: Option<&[(f64, String)]>) -> Spin {
    let t = theme::p();
    let mut out = Spin::default();
    let width = width.min(ui.available_width()).max(96.0);
    let h = t.control_h;
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let id = ui.scope_id().with(("spin", id_salt));
    let pa = ui.painter().clone();
    pa.rect(rect, CornerRadius::same(t.r_field), t.field, Stroke::new(1.0, t.border), StrokeKind::Inside);
    let field_hover = theme::field_hover();
    let field_muted = theme::mix(t.field, t.field_ink, 0.62);
    let cell = h;
    let minus = Rect::from_min_size(rect.min, vec2(cell, h));
    let plus = Rect::from_min_size(pos2(rect.right() - cell, rect.top()), vec2(cell, h));
    let mid = Rect::from_min_max(pos2(minus.right(), rect.top()), pos2(plus.left(), rect.bottom()));
    let hover_r = if t.pill { CornerRadius::same(((h - 8.0) / 2.0) as u8) } else { CornerRadius::same(t.r_row.saturating_sub(1)) };
    for (r, icon, d, salt) in [(minus, Icon::Minus, -1, "m"), (plus, Icon::Plus, 1, "p")] {
        let resp = ui.interact(r, id.with(salt), Sense::click());
        if resp.hovered() {
            pa.rect_filled(r.shrink(4.0), hover_r, field_hover);
        }
        if resp.clicked() {
            out.step = d;
        }
        icons::paint(&pa, Rect::from_center_size(r.center(), Vec2::splat(14.0)), icon, if resp.hovered() { t.field_ink } else { field_muted });
    }
    let value_resp = ui.interact(mid, id.with("v"), if menu.is_some() { Sense::click() } else { Sense::hover() });
    if value_resp.hovered() && menu.is_some() {
        pa.rect_filled(mid.shrink2(vec2(0.0, 4.0)), CornerRadius::same(t.r_row.saturating_sub(1)), field_hover);
    }
    pa.text(mid.center(), Align2::CENTER_CENTER, text, FontId::new(12.5, theme::mono_bold()), t.field_ink);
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

/// Asks the side panel to open the section `id_salt` and scroll it into view the next time it
/// is drawn, e.g. from a "settings" button elsewhere.
pub fn reveal_section(ctx: &egui::Context, id_salt: &'static str) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(REVEAL), id_salt));
    ctx.request_repaint();
}

const REVEAL: &str = "reveal_section";

/// Whether this section was asked to show itself; the request is used up.
fn take_reveal(ctx: &egui::Context, id_salt: &str) -> bool {
    ctx.data_mut(|d| {
        let id = egui::Id::unique(REVEAL);
        let hit = d.get_temp::<&'static str>(id) == Some(id_salt);
        if hit {
            d.remove::<&'static str>(id);
        }
        hit
    })
}

/// A collapsible group of controls with a title and an optional summary on the right.
pub fn section(ui: &mut Ui, id_salt: &str, title: &str, summary: Option<&str>, default_open: bool, body: impl FnOnce(&mut Ui)) {
    group(ui, id_salt, title, summary, None, default_open, body);
}

/// A group marked with a colour, e.g. a channel. Bugra: a ruled block with a coloured dot.
/// Lab: a card with a coloured outline and the title on a coloured tab.
pub fn group(ui: &mut Ui, id_salt: &str, title: &str, summary: Option<&str>, color: Option<Color32>, default_open: bool, body: impl FnOnce(&mut Ui)) {
    let t = theme::p();
    let id = ui.make_persistent_id(("section", id_salt));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    let reveal = take_reveal(ui.ctx(), id_salt);
    if reveal {
        state.set_open(true);
    }
    match t.cards {
        false => {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
            if reveal {
                resp.scroll_to_me(Some(egui::Align::TOP));
            }
            if resp.clicked() {
                state.toggle(ui);
            }
            let x = header(ui, rect, &resp, title, summary, color, state.is_open(), false);
            let mut about = String::new();
            state.show_body_unindented(ui, |ui| {
                about = told(ui, body);
                ui.add_space(12.0);
            });
            about_mark(ui, id, rect, x, &about);
            let y = ui.cursor().top();
            ui.painter().line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.0, t.line));
            ui.add_space(1.0);
        }
        true => {
            let stroke = match color {
                Some(c) => Stroke::new(1.5, c.gamma_multiply(0.8)),
                None => Stroke::new(1.0, t.line_strong),
            };
            let open = state.is_open();
            egui::Frame::new()
                .fill(t.card)
                .stroke(stroke)
                .corner_radius(theme::round(10))
                .inner_margin(Margin { left: 10, right: 8, top: 2, bottom: if open { 10 } else { 2 } })
                .show(ui, |ui| {
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                    if reveal {
                        resp.scroll_to_me(Some(egui::Align::TOP));
                    }
                    if resp.clicked() {
                        state.toggle(ui);
                    }
                    let x = header(ui, rect, &resp, title, summary, color, state.is_open(), true);
                    let mut about = String::new();
                    state.show_body_unindented(ui, |ui| {
                        ui.add_space(2.0);
                        about = told(ui, body);
                    });
                    about_mark(ui, id, rect, x, &about);
                });
            ui.add_space(8.0);
        }
    }
}

/// Draws a section's header; where its title ends.
#[allow(clippy::too_many_arguments)]
fn header(ui: &Ui, rect: Rect, resp: &Response, title: &str, summary: Option<&str>, color: Option<Color32>, open: bool, tab: bool) -> f32 {
    let t = theme::p();
    let pa = ui.painter();
    let cy = rect.center().y;
    let title_font = FontId::new(13.0, theme::semibold());
    let end = match color {
        Some(c) if tab => {
            let g = pa.layout_no_wrap(title.to_string(), FontId::new(12.0, theme::semibold()), Color32::BLACK);
            let r = Rect::from_min_size(pos2(rect.left() - 2.0, cy - 10.0), vec2(g.size().x + 16.0, 20.0));
            pa.rect_filled(r, theme::round(10), c);
            pa.galley(pos2(r.left() + 8.0, cy - g.size().y / 2.0), g, Color32::from_rgb(0x14, 0x14, 0x18));
            r.right()
        }
        Some(c) => {
            pa.circle_filled(pos2(rect.left() + 4.5, cy), 4.5, c);
            pa.text(pos2(rect.left() + 16.0, cy), Align2::LEFT_CENTER, title, title_font, t.title_ink).right()
        }
        None => pa.text(pos2(rect.left(), cy), Align2::LEFT_CENTER, title, title_font, t.title_ink).right(),
    };
    let chevron = if open { Icon::ChevronDown } else { Icon::ChevronRight };
    let cc = if resp.hovered() { t.ink } else { t.faint };
    icons::paint(pa, Rect::from_center_size(pos2(rect.right() - 7.0, cy), Vec2::splat(14.0)), chevron, cc);
    if let Some(s) = summary {
        pa.text(pos2(rect.right() - 20.0, cy), Align2::RIGHT_CENTER, s, theme::mono(11.5), t.muted);
    }
    end
}

/// `text` with a capital at its beginning.
pub fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |c| c.to_uppercase().chain(letters).collect())
}

pub const LABEL_W: f32 = 86.0;

/// `label   content` with a fixed label column.
pub fn row<R>(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let t = theme::p();
        let (r, _) = ui.allocate_exact_size(vec2(LABEL_W, t.control_h), Sense::hover());
        ui.painter().text(pos2(r.left(), r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(12.5), t.muted);
        body(ui)
    })
    .inner
}

/// `label   value` read-only.
pub fn value_row(ui: &mut Ui, label: &str, value: &str, color: Color32) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(LABEL_W, 20.0), Sense::hover());
        ui.painter().text(pos2(r.left(), r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(12.5), theme::p().muted);
        ui.label(RichText::new(value).font(theme::mono(12.5)).color(color));
    });
}

/// Page switcher: a segmented control at its natural width.
pub fn tab_bar<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) {
    let segs: Vec<(T, Seg)> = items.iter().map(|(v, l)| (*v, Seg::Text(l))).collect();
    segmented_sized(ui, value, &segs, None, theme::p().control_h);
}

/// Page switcher across the full width, e.g. the side panel's pages.
pub fn tab_bar_full<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) {
    let segs: Vec<(T, Seg)> = items.iter().map(|(v, l)| (*v, Seg::Text(l))).collect();
    let w = ui.available_width();
    segmented_sized(ui, value, &segs, Some(w), 32.0);
}

/// A styled drop-down.
pub fn combo<T: PartialEq + Copy>(ui: &mut Ui, id_salt: &str, value: &mut T, width: f32, items: &[(T, String)]) -> bool {
    // never wider than the room left, so a narrow panel does not overflow
    let width = width.min(ui.available_width() - 4.0).max(80.0);
    let current = items.iter().find(|(v, _)| v == value).map_or("--".to_string(), |(_, l)| l.clone());
    let mut changed = false;
    let t = theme::p();
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            s.corner_radius = CornerRadius::same(t.r_field);
        }
        let menu_widgets = w.clone();
        w.inactive.bg_stroke = Stroke::new(1.0, t.border);
        w.inactive.weak_bg_fill = t.field;
        w.hovered.weak_bg_fill = theme::field_hover();
        w.open.weak_bg_fill = theme::field_hover();
        let arrow = theme::mix(t.field, t.field_ink, 0.62);
        w.inactive.fg_stroke = Stroke::new(1.3, arrow);
        w.hovered.fg_stroke = Stroke::new(1.3, t.field_ink);
        w.open.fg_stroke = Stroke::new(1.3, t.field_ink);
        egui::ComboBox::from_id_salt(id_salt).width(width).height(320.0).selected_text(RichText::new(current).size(12.5).color(t.field_ink)).show_ui(ui, |ui| {
            ui.visuals_mut().widgets = menu_widgets;
            for (v, label) in items {
                if ui.selectable_label(*value == *v, RichText::new(label).size(12.5)).clicked() && *value != *v {
                    *value = *v;
                    changed = true;
                }
            }
        });
    });
    changed
}

/// Vertical hairline for toolbars.
pub fn divider(ui: &mut Ui, h: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(13.0, h), Sense::hover());
    ui.painter().line_segment([r.center_top(), r.center_bottom()], Stroke::new(1.0, theme::p().line_strong));
}

/// A pill with text, painted (not a widget): screen tags such as "Running" or "Triggered".
pub fn chip(pa: &egui::Painter, pos: Pos2, align: Align2, text: &str, fg: Color32, fill: Color32, outline: Option<Color32>) -> Rect {
    let g = pa.layout_no_wrap(text.to_string(), FontId::new(11.5, theme::medium()), fg);
    let r = align.anchor_size(pos, vec2(g.size().x + 18.0, 20.0));
    let cr = theme::round(if theme::p().pill { 10 } else { 4 });
    pa.rect(r, cr, fill, outline.map_or(Stroke::NONE, |c| Stroke::new(1.0, c)), StrokeKind::Inside);
    pa.galley(pos2(r.left() + 9.0, r.center().y - g.size().y / 2.0), g, fg);
    r
}

/// A chip with a status dot in front of the text.
pub fn status_chip(pa: &egui::Painter, pos: Pos2, align: Align2, text: &str, dot: Color32) -> Rect {
    let t = theme::p();
    let g = pa.layout_no_wrap(text.to_string(), FontId::new(11.5, theme::medium()), t.ink);
    let r = align.anchor_size(pos, vec2(g.size().x + 30.0, 20.0));
    let cr = theme::round(if t.pill { 10 } else { 4 });
    pa.rect(r, cr, t.overlay, Stroke::new(1.0, t.line_strong), StrokeKind::Inside);
    pa.circle_filled(pos2(r.left() + 11.0, r.center().y), 3.5, dot);
    pa.galley(pos2(r.left() + 21.0, r.center().y - g.size().y / 2.0), g, t.ink);
    r
}

/// The themes, a group at a time: each a small picture of the window in that theme with its name,
/// and a line about the one in use. Returns true on a change.
pub fn theme_picker(ui: &mut Ui, value: &mut theme::ThemeId) -> bool {
    use theme::{Group, ThemeId};
    let mut changed = false;
    // the group last looked at, or that of a theme chosen elsewhere
    let at = egui::Id::unique("husbb_theme_group");
    let kept: Option<(ThemeId, Group)> = ui.data(|d| d.get_temp(at));
    let mut group = kept.filter(|k| k.0 == *value).map_or(value.group(), |k| k.1);
    segmented(ui, &mut group, &Group::ALL.map(|g| (g, g.label())));
    ui.add_space(6.0);
    let gap = 10.0;
    let cols = if ui.available_width() >= 560.0 { 5 } else { 4 };
    let w = ((ui.available_width() - (cols - 1) as f32 * gap) / cols as f32).floor();
    let themes: Vec<ThemeId> = group.themes().collect();
    for row in themes.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &id in row {
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 94.0), Sense::click());
                if resp.clicked() && *value != id {
                    *value = id;
                    changed = true;
                }
                let resp = resp.on_hover_text(id.blurb()).on_hover_cursor(egui::CursorIcon::PointingHand);
                let cur = theme::p();
                let pa = ui.painter();
                let shot = Rect::from_min_size(rect.min, vec2(w, 68.0));
                paint_theme_preview(pa, shot.shrink(1.0), theme::palette(id));
                let selected = *value == id;
                let edge = if selected {
                    Stroke::new(2.0, cur.accent_ink)
                } else if resp.hovered() {
                    Stroke::new(1.0, cur.ink.gamma_multiply(0.6))
                } else {
                    Stroke::new(1.0, cur.line_strong)
                };
                pa.rect_stroke(shot, theme::round(10), edge, StrokeKind::Inside);
                let y = shot.bottom() + 13.0;
                let mut x = rect.left() + 2.0;
                if selected {
                    let b = Rect::from_center_size(pos2(x + 6.0, y), Vec2::splat(12.0));
                    icons::paint(pa, b, Icon::Check, cur.accent_ink);
                    x += 16.0;
                }
                let font = FontId::new(12.0, if selected { theme::semibold() } else { egui::FontFamily::Proportional });
                let mut job = egui::text::LayoutJob::simple_singleline(id.label().to_string(), font, cur.ink);
                job.wrap = egui::text::TextWrapping::truncate_at_width(rect.right() - x);
                let g = pa.layout_job(job);
                pa.galley(pos2(x, y - g.size().y / 2.0), g, cur.ink);
            }
        });
    }
    ui.data_mut(|d| d.insert_temp(at, (*value, group)));
    caption(ui, format!("{}: {}", value.label(), value.blurb()));
    changed
}

/// A miniature of the main window in palette `t`: toolbar, screen with two traces, side panel.
fn paint_theme_preview(pa: &egui::Painter, r: Rect, t: &theme::Palette) {
    // (its corners are those of the card it is on)
    let round = theme::round(9);
    let k = round.nw;
    pa.rect_filled(r, round, t.bg);
    if t.frame == theme::Frame::Glow {
        // a hint of the backdrop's glow
        pa.rect_filled(Rect::from_min_max(pos2(r.center().x, r.top()), r.right_bottom()), CornerRadius { nw: 0, sw: 0, ne: k, se: k }, theme::mix(t.bg, t.bg2, 0.45));
    }
    let g = if t.chrome == Chrome::Floating { 4.0 } else { 0.0 };
    let pane_r = CornerRadius::same(t.r_pane.min(4));
    let rim = |r: Rect| {
        let c = match t.frame {
            theme::Frame::Double => t.border,
            theme::Frame::Drawing => t.line_strong,
            _ => return,
        };
        pa.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, c), StrokeKind::Inside);
    };
    let bar = Rect::from_min_size(r.min + vec2(g, g), vec2(r.width() - 2.0 * g, 12.0));
    pa.rect_filled(bar, if g > 0.0 { pane_r } else { CornerRadius { nw: k, ne: k, sw: 0, se: 0 } }, t.toolbar);
    rim(bar);
    pa.circle_filled(pos2(bar.left() + 8.0, bar.center().y), 2.5, t.accent);
    for i in 0..3 {
        let pill = Rect::from_min_size(pos2(bar.left() + 16.0 + i as f32 * 15.0, bar.center().y - 3.0), vec2(12.0, 6.0));
        pa.rect_stroke(pill, CornerRadius::same(if t.pill { 3 } else { t.r_most.min(1) }), Stroke::new(1.0, t.line_strong), StrokeKind::Inside);
    }
    let dock = Rect::from_min_max(pos2(r.right() - g - r.width() * 0.28, bar.bottom() + g), pos2(r.right() - g, r.bottom() - g));
    pa.rect_filled(dock, if g > 0.0 { pane_r } else { CornerRadius { nw: 0, ne: 0, sw: 0, se: k } }, t.panel);
    rim(dock);
    for (k, c) in [t.ch1, t.ch2].into_iter().enumerate() {
        let y = dock.top() + 5.0 + k as f32 * 12.0;
        let card = Rect::from_min_size(pos2(dock.left() + 4.0, y), vec2(dock.width() - 8.0, 10.0));
        if t.cards {
            pa.rect(card, CornerRadius::same(3), t.card, Stroke::new(1.0, c), StrokeKind::Inside);
        } else {
            pa.circle_filled(pos2(card.left() + 3.0, card.center().y), 2.0, c);
            pa.line_segment([pos2(card.left() + 8.0, card.center().y), pos2(card.right() - 6.0, card.center().y)], Stroke::new(2.0, t.line_strong));
        }
    }
    let screen = Rect::from_min_max(pos2(r.left() + g, bar.bottom() + g), pos2(dock.left() - g, r.bottom() - g));
    pa.rect_filled(screen, if g > 0.0 { pane_r } else { CornerRadius { nw: 0, ne: 0, sw: k, se: 0 } }, t.screen);
    rim(screen);
    if t.chrome == Chrome::Flat {
        pa.line_segment([pos2(r.left(), bar.bottom()), pos2(r.right(), bar.bottom())], Stroke::new(1.0, t.line));
        pa.line_segment([pos2(dock.left(), dock.top()), pos2(dock.left(), dock.bottom())], Stroke::new(1.0, t.line));
    }
    let s = screen.shrink2(vec2(6.0, 6.0));
    for k in 1..4 {
        let y = s.top() + s.height() * k as f32 / 4.0;
        pa.line_segment([pos2(s.left(), y), pos2(s.right(), y)], Stroke::new(1.0, t.grid));
    }
    let n = 40;
    let square: Vec<Pos2> = (0..=n)
        .map(|i| {
            let u = i as f32 / n as f32;
            let hi = ((u * 3.0).fract() < 0.5) as i32 as f32;
            pos2(s.left() + u * s.width(), s.top() + s.height() * (0.42 - 0.3 * hi))
        })
        .collect();
    pa.line(square, Stroke::new(1.3, t.ch2));
    let wave: Vec<Pos2> = (0..=n)
        .map(|i| {
            let u = i as f32 / n as f32;
            pos2(s.left() + u * s.width(), s.top() + s.height() * (0.72 + 0.18 * (u * std::f32::consts::TAU * 1.5).sin()))
        })
        .collect();
    pa.line(wave, Stroke::new(1.3, t.ch1));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_shows_the_most_that_fits() {
        const NEED: [f32; 4] = [1240.0, 980.0, 700.0, 420.0];
        let mut bar = BarFit::<4>::default();
        // draws the bar as the frame loop does, again as long as a step turns out too wide
        let mut draw = |width: f32, shows: u32, need: [f32; 4]| -> (usize, usize) {
            for passes in 1..=4 {
                let step = bar.step_for(width, (theme::ThemeId::Bugra, 100, shows));
                if !bar.too_wide(step, width, need[step] / 2.0, width - need[step] / 2.0) {
                    return (step, passes);
                }
            }
            unreachable!("a step is tried twice")
        };
        // everything at first, which is too wide here; from then on its width is known
        assert_eq!(draw(1000.0, 0, NEED), (1, 2));
        assert_eq!(draw(1000.0, 0, NEED), (1, 1));
        assert_eq!(draw(1500.0, 0, NEED), (0, 1));
        assert_eq!(draw(500.0, 0, NEED), (3, 2));
        // a gap stays between the halves, and the last step is taken however narrow it gets
        assert_eq!(draw(1240.0 + 11.0, 0, NEED), (1, 1));
        assert_eq!(draw(1240.0 + 12.0, 0, NEED), (0, 1));
        assert_eq!(draw(300.0, 0, NEED), (3, 1));
        // a longer label: measured anew
        assert_eq!(draw(1252.0, 1, NEED.map(|n| n + 30.0)), (1, 2));
        assert_eq!(draw(1282.0, 1, NEED.map(|n| n + 30.0)), (0, 1));
    }
}
