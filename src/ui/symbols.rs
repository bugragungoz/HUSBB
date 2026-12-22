//! Text boxes for the words of a figure. A button at their right end opens the symbols an
//! electronics report needs, few of which are on a keyboard, and shows how subscripts and
//! superscripts are typed.

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Id, IdSalt, Margin, Rect, Response, Sense, Stroke, TextEdit, Ui, Vec2, pos2, vec2};

use super::{figure_view, theme, widgets};
use husbb::fonts::Font;

/// The symbols with their names, in rows of [`COLUMNS`]; all of them are in the bundled fonts.
const SYMBOLS: [(&str, &str); 48] = [
    ("\u{3a9}", "ohm, Omega"),
    ("\u{b5}", "micro"),
    ("\u{b0}", "degree"),
    ("\u{b1}", "plus or minus"),
    ("\u{d7}", "times"),
    ("\u{b7}", "middle dot"),
    ("\u{f7}", "divided by"),
    ("\u{221a}", "square root"),
    ("\u{2248}", "about equal"),
    ("\u{2260}", "not equal"),
    ("\u{2264}", "at most"),
    ("\u{2265}", "at least"),
    ("\u{221e}", "infinity"),
    ("\u{2225}", "in parallel"),
    ("\u{222b}", "integral"),
    ("\u{2202}", "partial derivative"),
    ("\u{3b1}", "alpha"),
    ("\u{3b2}", "beta"),
    ("\u{3b3}", "gamma"),
    ("\u{3b4}", "delta"),
    ("\u{3b5}", "epsilon"),
    ("\u{3b6}", "zeta"),
    ("\u{3b7}", "eta"),
    ("\u{3b8}", "theta"),
    ("\u{3ba}", "kappa"),
    ("\u{3bb}", "lambda"),
    ("\u{3c0}", "pi"),
    ("\u{3c1}", "rho"),
    ("\u{3c3}", "sigma"),
    ("\u{3c4}", "tau"),
    ("\u{3c6}", "phi"),
    ("\u{3c9}", "omega"),
    ("\u{394}", "Delta"),
    ("\u{393}", "Gamma"),
    ("\u{39b}", "Lambda"),
    ("\u{3a0}", "Pi"),
    ("\u{3a3}", "Sigma, sum"),
    ("\u{3a6}", "Phi"),
    ("\u{3a8}", "Psi"),
    ("\u{bd}", "one half"),
    ("\u{2192}", "right arrow"),
    ("\u{2190}", "left arrow"),
    ("\u{2191}", "up arrow"),
    ("\u{2193}", "down arrow"),
    ("\u{2194}", "both ways"),
    ("\u{2013}", "en dash"),
    ("\u{2032}", "prime"),
    ("\u{2030}", "per thousand"),
];
const COLUMNS: usize = 8;
/// Side of a symbol's button.
const CELL: f32 = 29.0;

/// What is typed for a subscript or a superscript; each goes into the text with a click.
const SCRIPTS: [(&str, &str); 4] = [("V_out", "a word after _"), ("V_{CE(sat)}", "anything in braces"), ("10^-6", "a power after ^"), ("e^{-t/\u{3c4}}", "a longer one")];

/// A text box for one line of words.
pub fn line(ui: &mut Ui, text: &mut String, hint: &str) -> Response {
    show(ui, text, true, |text| TextEdit::singleline(text).hint_text(hint.to_string()).desired_width(f32::INFINITY)).0
}

/// A text box in a list of them: only the words `set` for it, as a figure has them, until it is
/// typed in; its frame shows under the mouse.
#[allow(clippy::too_many_arguments)]
pub fn quiet(ui: &mut Ui, id: Id, text: &mut String, set: &str, hint: &str, width: f32, font: Font, align: Align2, ink: Color32) -> Response {
    const SIZE: f32 = 12.5;
    let t = theme::p();
    let typed_in = ui.memory(|m| m.has_focus(id)) || ui.data(|d| d.get_temp(id.with("open"))).unwrap_or(false);
    let lit = typed_in || ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    let words = !typed_in && !set.is_empty();
    let frame = egui::Frame::new()
        .fill(if lit { t.edit_bg } else { Color32::TRANSPARENT })
        .stroke(Stroke::new(1.0, if lit { t.line_strong } else { Color32::TRANSPARENT }))
        .corner_radius(t.r_row)
        .inner_margin(Margin::symmetric(5, 4));
    let resp = show(ui, text, typed_in, |text| {
        let font = FontId::new(SIZE, theme::fig_family(font));
        let edit = TextEdit::singleline(text).id(id).font(font).text_color(if words { Color32::TRANSPARENT } else { ink });
        edit.hint_text(hint.to_string()).desired_width(width).min_size(vec2(width, 0.0)).align(align).frame(frame)
    })
    .0;
    if words {
        let r = resp.rect.shrink2(vec2(6.0, 0.0));
        let w = husbb::fonts::width(set, SIZE, font);
        let x = if align == Align2::RIGHT_CENTER { r.right() - w } else { r.left() };
        figure_view::paint_words(&ui.painter().with_clip_rect(r.intersect(ui.clip_rect())), pos2(x, r.center().y + 0.36 * SIZE), set, SIZE, font, ink);
    }
    resp
}

/// A text box for words of several lines; with `select`, it takes the focus with all of its
/// text selected.
pub fn lines(ui: &mut Ui, text: &mut String, hint: &str, select: bool) -> Response {
    let (resp, mut state) = show(ui, text, true, |text| TextEdit::multiline(text).desired_rows(2).hint_text(hint.to_string()).desired_width(f32::INFINITY));
    if select {
        resp.request_focus();
        state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()))));
        state.store(ui.ctx(), resp.id);
    }
    resp
}

/// The text box `edit` makes, with the button for the symbols at its end unless there is none
/// `offered`.
fn show(ui: &mut Ui, text: &mut String, offered: bool, edit: impl FnOnce(&mut String) -> TextEdit<'_>) -> (Response, TextEditState) {
    let slot = IdSalt::new("symbols");
    let edit = edit(text);
    let out = if offered { edit.suffix(egui::Atom::custom(slot, vec2(14.0, 14.0))) } else { edit }.show(ui);
    let (mut resp, mut state) = (out.response.response.clone(), out.state);
    // no button in a box that is scrolled out of sight
    let Some(room) = out.response.rect(slot) else { return (resp, state) };
    let field = resp.rect;
    let at = Rect::from_min_max(pos2(room.left() - 5.0, field.top() + 1.0), pos2(field.right() - 1.0, field.bottom().min(field.top() + 28.0) - 1.0));
    // (Tab goes on to the next text box)
    let button = ui.interact(at, resp.id.with("symbols"), Sense::CLICK).on_hover_text("Symbols, subscripts and superscripts");
    let t = theme::p();
    let popup = egui::Popup::default_response_id(&button);
    if resp.changed() {
        // typing goes on: the symbols are out of the way
        egui::Popup::close_id(ui.ctx(), popup);
    }
    let open = egui::Popup::is_id_open(ui.ctx(), popup);
    // the text box is not left for good: the press on the button took the keyboard from it
    let busy = open || button.is_pointer_button_down_on() || button.clicked();
    ui.data_mut(|d| {
        d.remove::<bool>(resp.id.with("open"));
        if busy {
            d.insert_temp(resp.id.with("open"), true);
        }
    });
    let ink = if open || button.hovered() { t.ink } else { t.muted };
    ui.painter().text(at.center(), Align2::CENTER_CENTER, "\u{3a9}", FontId::new(13.5, theme::fig_family(Font::Regular)), ink);
    let mut put = None;
    egui::Popup::from_toggle_button_response(&button).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| put = palette(ui));
    if let Some(s) = put {
        insert(text, &mut state, s);
        state.clone().store(ui.ctx(), resp.id);
        resp.request_focus();
        resp.mark_changed();
    }
    (resp, state)
}

/// Puts `what` where the text cursor is, in place of what is selected, or at the end of a text
/// that was not edited yet; the cursor goes behind it.
fn insert(text: &mut String, state: &mut TextEditState, what: &str) {
    let len = text.chars().count();
    let (from, to) = state.cursor.char_range().map_or((len, len), |r| {
        let r = r.as_sorted_char_range();
        (r.start.0.min(len), r.end.0.min(len))
    });
    let byte = |n: usize| text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
    let (a, b) = (byte(from), byte(to));
    text.replace_range(a..b, what);
    state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(from + what.chars().count()))));
}

/// The symbols and the examples of scripts; the one that was clicked.
fn palette(ui: &mut Ui) -> Option<&'static str> {
    let t = theme::p();
    let mut put = None;
    let width = COLUMNS as f32 * CELL;
    ui.set_width(width);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let cell = |ui: &mut Ui, size: Vec2, tip: &str| {
        let (r, resp) = ui.allocate_exact_size(size, Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(t.r_field.min(6)), theme::field_hover());
        }
        (r, resp.on_hover_text(tip).clicked())
    };
    for row in SYMBOLS.chunks(COLUMNS) {
        ui.horizontal(|ui| {
            for &(s, name) in row {
                let (r, clicked) = cell(ui, Vec2::splat(CELL), name);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, s, FontId::new(15.5, theme::fig_family(Font::Regular)), t.ink);
                if clicked {
                    put = Some(s);
                }
            }
        });
    }
    ui.add_space(5.0);
    ui.separator();
    ui.add_space(3.0);
    for (typed, what) in SCRIPTS {
        let (r, clicked) = cell(ui, vec2(width, 24.0), what);
        let y = r.center().y;
        ui.painter().text(pos2(r.left() + 7.0, y), Align2::LEFT_CENTER, typed, theme::mono(12.0), t.muted);
        figure_view::paint_words(ui.painter(), pos2(r.left() + 0.62 * width, y + 5.0), typed, 15.0, husbb::fonts::Font::Regular, t.ink);
        if clicked {
            put = Some(typed);
        }
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(7.0);
        ui.vertical(|ui| widgets::caption(ui, "Type _ for a subscript and ^ for a superscript, \\_ and \\^ for the signs themselves."));
    });
    put
}

#[cfg(test)]
mod tests {
    use super::*;
    use husbb::fonts;

    #[test]
    fn symbols_go_in_at_the_cursor() {
        let mut text = "R = 1.2 k, C".to_string();
        let mut state = TextEditState::default();
        // not edited yet: at the end
        insert(&mut text, &mut state, "\u{3c4}");
        assert_eq!(text, "R = 1.2 k, C\u{3c4}");
        // at the cursor, which goes behind it
        state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(9))));
        insert(&mut text, &mut state, "\u{3a9}");
        insert(&mut text, &mut state, "\u{b1}");
        assert_eq!(text, "R = 1.2 k\u{3a9}\u{b1}, C\u{3c4}");
        // in place of the selection, also behind characters of several bytes
        state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(10), CCursor::new(11))));
        insert(&mut text, &mut state, "\u{b7}");
        assert_eq!(text, "R = 1.2 k\u{3a9}\u{b7}, C\u{3c4}");
        // a cursor behind the end of a text that got shorter
        state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(99))));
        insert(&mut text, &mut state, "!");
        assert!(text.ends_with("\u{3c4}!"));
    }

    #[test]
    fn the_fonts_draw_every_symbol() {
        for font in [Font::Regular, Font::Bold, Font::Serif, Font::SerifBold] {
            for (s, name) in SYMBOLS {
                let drawn = |c: char| fonts::covers(font, c) || fonts::covers(font.fallback(), c);
                assert!(s.chars().all(drawn), "{name} in {font:?}");
            }
        }
        let mut seen: Vec<&str> = SYMBOLS.iter().map(|s| s.0).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!((seen.len(), SYMBOLS.len() % COLUMNS), (SYMBOLS.len(), 0));
    }
}
