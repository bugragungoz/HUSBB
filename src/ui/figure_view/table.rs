//! The rows of a figure's table in the inspector. Measured ones can be left out, any can be worded
//! anew or moved to another place, and others can be typed in beside them.

use super::*;
use husbb::figure::{RowSource, Taken};
use husbb::fonts::Font;

const TAKE_TIP: &str = "Values of any trace - a simulation's, a file's, a theory's too - measured over all of it, in rows that follow its data";
const OWN_TIP: &str = "A row of your own: a component's value, what was to be expected, how far off the measurement is";
const ROW_H: f32 = 27.0;
/// What the values get of a row's width, and the button at its end.
const VALUE_W: f32 = 112.0;
const BUTTON_W: f32 = 22.0;
/// The mark in the row's colour, which the row is dragged by.
const GRIP_W: f32 = 12.0;

/// The names of a list's row, a little apart from any other list's.
fn field(what: &'static str, k: usize) -> egui::Id {
    egui::Id::unique(("fig-table", what, k))
}

/// The table's rows, each with its name, its value and a button that takes it out; and one for
/// another.
pub(super) fn rows(ui: &mut Ui, fig: &mut Figure, look: &Look, ch: &mut Changes) {
    let t = theme::p();
    let dragged = egui::Id::unique("fig-table-dragged");
    let mut from: Option<usize> = ui.data(|d| d.get_temp(dragged));
    let n = fig.table.len();
    let mut dropped = false;
    let (mut out, mut another) = (None, false);
    let mut lines: Vec<Rect> = Vec::new();
    let colours: Vec<Rgba> = fig.table.iter().map(|r| fig.row_colour(r, look)).collect();
    let mut names: Vec<String> = fig.table.iter().map(|r| fig.row_name(r).into_owned()).collect();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
        for ((k, r), words) in fig.table.iter_mut().enumerate().zip(&mut names) {
            let line = ui.horizontal(|ui| {
                let (grip, resp) = ui.allocate_exact_size(vec2(GRIP_W, ROW_H), Sense::DRAG);
                let mark = Rect::from_center_size(grip.center() - vec2(2.0, 0.0), vec2(3.0, 14.0));
                let colour = c32(colours[k]);
                if look.dark != t.dark {
                    // as on the figure: its colours are made for that ground
                    ui.painter().rect_filled(mark.expand(3.0), CornerRadius::same(3), c32(look.plot));
                }
                ui.painter().rect_filled(mark, CornerRadius::same(1), if r.hidden { colour.gamma_multiply(0.35) } else { colour });
                if resp.drag_started() {
                    from = Some(k);
                }
                dropped |= resp.drag_stopped();
                resp.on_hover_cursor(CursorIcon::Grab).on_hover_text("Drag the row to another place");
                let ink = if r.hidden { t.faint } else { t.ink };
                let width = ui.available_width() - VALUE_W - BUTTON_W - 2.0 * ui.spacing().item_spacing.x;
                let set = words.clone();
                // (the key is spent: the box that gets the keyboard would take it for its own)
                let entered = |ui: &Ui, resp: &egui::Response| resp.lost_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
                let name = symbols::quiet(ui, field("name", k), words, &set, "Name", width, Font::Regular, egui::Align2::LEFT_CENTER, ink);
                if name.changed() {
                    // (the value of one that was measured or fitted goes on to follow)
                    let was = std::mem::replace(&mut r.name, std::mem::take(words));
                    if r.source != RowSource::Own {
                        r.was.get_or_insert(was);
                    }
                    ch.run(true, "row-name", k);
                }
                if entered(ui, &name) {
                    ui.memory_mut(|m| m.request_focus(field("value", k)));
                }
                let grey = if r.hidden { t.faint } else { t.muted };
                let set = look.value(r.value.clone());
                let value = symbols::quiet(ui, field("value", k), &mut r.value, &set, "Value", VALUE_W, Font::Mono, egui::Align2::RIGHT_CENTER, grey);
                if value.changed() {
                    (r.source, r.was) = (RowSource::Own, None);
                    ch.run(true, "row-value", k);
                }
                // one after the other: Enter goes on to the next
                another |= k + 1 == n && r.source == RowSource::Own && !r.value.trim().is_empty() && entered(ui, &value);
                // what was measured cannot be typed in again: it stays in the list
                let (icon, tip) = match (&r.source, r.hidden) {
                    (RowSource::Measured, true) => (Icon::EyeOff, "Not in the table: click to put it in"),
                    (RowSource::Measured, false) => (Icon::Eye, "In the table: click to leave it out"),
                    _ => (Icon::Close, "Take the row out"),
                };
                if widgets::icon_button(ui, icon, tip, BUTTON_W).clicked() {
                    if r.source == RowSource::Measured {
                        r.hidden = !r.hidden;
                        ch.step();
                    } else {
                        out = Some(k);
                    }
                }
            });
            lines.push(line.response.rect);
        }
    });
    if let Some(k) = out {
        fig.table.remove(k);
        ch.step();
    }
    // where a dragged row would go: a line between the rows
    if let (Some(a), Some(p), Some(last)) = (from, ui.ctx().pointer_latest_pos(), lines.last()) {
        let to = lines.iter().position(|r| p.y < r.center().y).unwrap_or(lines.len());
        let stays = to == a || to == a + 1;
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if !stays {
            let y = lines.get(to).map_or(last.bottom(), |r| r.top());
            ui.painter().hline(last.x_range(), y, Stroke::new(2.0, t.accent));
        }
        if dropped && !stays && a < fig.table.len() {
            let r = fig.table.remove(a);
            fig.table.insert(if to > a { to - 1 } else { to }, r);
            ch.step();
        }
    }
    ui.data_mut(|d| match from.filter(|_| !dropped) {
        Some(k) => {
            d.insert_temp(dragged, k);
        }
        None => d.remove::<usize>(dragged),
    });
    ui.add_space(4.0);
    let (add, asked) = ui
        .horizontal(|ui| {
            let add = widgets::button(ui, Some(Icon::Plus), "Add a row").on_hover_text(OWN_TIP).clicked();
            (add, measure_button(ui, fig, None))
        })
        .inner;
    if let Some((i, q, on)) = asked {
        fig.take(i, q, on);
        ch.step();
    }
    if add || another {
        // one that was left empty is taken again
        if fig.table.last().is_none_or(|r| !is_empty(r)) {
            fig.open_table();
            fig.table.push(Row { source: RowSource::Own, ..Row::default() });
            ch.step();
        }
        ui.memory_mut(|m| m.request_focus(field("name", fig.table.len() - 1)));
    }
}

/// What can be measured on trace `i`, each to be put into the table or taken out.
pub(super) fn quantities(ui: &mut Ui, fig: &Figure, i: usize) -> Option<(usize, Taken, bool)> {
    let mut asked = None;
    ui.set_width(170.0);
    for &q in fig.can_take(i) {
        let mut on = fig.takes(i, q);
        if widgets::check(ui, &mut on, q.name()).changed() {
            asked = Some((i, q, on));
        }
    }
    asked
}

/// The button that measures on trace `of`, or on one to be chosen.
pub(super) fn measure_button(ui: &mut Ui, fig: &Figure, of: Option<usize>) -> Option<(usize, Taken, bool)> {
    let some: Vec<usize> = fig.visible().map(|(i, _)| i).filter(|i| of.is_none_or(|of| of == *i) && !fig.can_take(*i).is_empty()).collect();
    if some.is_empty() {
        return None;
    }
    let button = widgets::button(ui, Some(Icon::Markers), "Measure").on_hover_text(TAKE_TIP);
    let stays = egui::PopupCloseBehavior::CloseOnClickOutside;
    let shown = egui::Popup::menu(&button).close_behavior(stays).show(|ui| match some[..] {
        [i] => quantities(ui, fig, i),
        _ => {
            let mut asked = None;
            ui.set_width(200.0);
            for i in some {
                let name = curves::in_words(fig.traces[i].name.trim());
                let name = if name.is_empty() { format!("Trace {}", i + 1) } else { name };
                egui::containers::menu::SubMenuButton::new(name)
                    .config(egui::containers::menu::MenuConfig::new().close_behavior(stays))
                    .ui(ui, |ui| asked = quantities(ui, fig, i).or(asked));
            }
            asked
        }
    });
    shown.and_then(|r| r.inner)
}

/// Rows measured on traces for screenshots: "1:RMS,Rise time" for the second trace.
pub fn take_auto(ed: &mut FigureEditor, v: &str) {
    let Some((i, list)) = v.split_once(':').and_then(|(i, list)| Some((i.parse::<usize>().ok()?, list))) else { return };
    ed.edit(None, |fig| {
        for name in list.split(',') {
            if let Some(q) = fig.can_take(i).iter().find(|q| q.name() == name) {
                fig.take(i, *q, true);
            }
        }
    });
}

/// A row of one's own with nothing in it yet; the figure does without it.
fn is_empty(r: &Row) -> bool {
    r.source == RowSource::Own && r.name.trim().is_empty() && r.value.trim().is_empty()
}
