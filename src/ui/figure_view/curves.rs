//! Curves in the figure editor: fits to the traces and theories from a formula - their menus, what
//! the inspector has of them, and what is done when one is chosen.

use super::*;
use husbb::figure::Theory;
use husbb::fit::Model;
use husbb::fonts::{self, Font};
use husbb::measure::si_sig;

const FORMULA_TIP: &str = "Values of your own first, if you like, then the curve:\nR = 1.6k; C = 100n\n3.3*(1 - exp(-t/(R*C)))\n\nNumbers take p n u m k M G, with a unit or without. There are + - * / ^, sin cos tan atan exp ln log10 sqrt abs min max, pi, step(t), sq(f*t) for a square wave and db(x) for decibels.";
const ERROR_TIP: &str = "± is the standard error: how far the scatter of the points leaves the value open. How exact the scope itself is comes on top of it.";
const QUALITY_TIP: &str = "How much of what the trace does the curve accounts for: 1 for all of it";
const START_TIP: &str = "Where the curve begins; the time in its equation counts from here";
const AGAIN_TIP: &str = "To what the two cursors (X) mark now; without them, to the span it has";
const NOTE_TIP: &str = "The equation and the values as a note beside the curve; they follow when it is fitted again";
const ROWS_TIP: &str = "The values as rows of the figure's table: for a plot with no room for a note";
const ERRORS_TIP: &str = "The values on the figure with their standard errors: (160.2 \u{b1} 0.3) \u{b5}s";
pub(super) const TOOL_TIP: &str = "Curves (C): fit one to a trace (a time constant, a corner frequency...) or draw the theory over it";

/// A symbol for a line of plain words: "V∞" for V_{∞}, "R²" for R^2.
pub(super) fn in_words(text: &str) -> String {
    text.replace("^2", "\u{b2}").replace("_0", "\u{2080}").replace(['_', '{', '}'], "")
}

/// A menu's line with letters at its right end, set as a figure sets them.
fn item(ui: &mut Ui, label: &str, letters: &str, tip: &str) -> bool {
    let t = theme::p();
    let r = ui.add(egui::Button::new(label).min_size(vec2(ui.available_width(), 0.0)));
    let w = fonts::width(letters, 13.0, Font::Regular);
    paint_words(ui.painter(), pos2(r.rect.right() - 10.0 - w, r.rect.center().y + 4.5), letters, 13.0, Font::Regular, if r.hovered() { t.ink } else { t.muted });
    r.on_hover_text(tip).clicked()
}

/// The curves that can be fitted to trace `i` over an axis in `x_unit`, `marked` when two time
/// cursors say where.
pub(super) fn models(ui: &mut Ui, x_unit: &str, marked: bool, i: usize, near: Option<f64>) -> Option<Act> {
    let mut act = None;
    ui.set_width(236.0);
    for &model in Model::suited(x_unit) {
        if item(ui, model.label(), model.letters(), model.gives()) {
            act = Some(Act::Fit { of: i, model, near });
            ui.close();
        }
    }
    ui.add_space(2.0);
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        widgets::caption(ui, if marked { "To what the two cursors (X) mark." } else { "To what shows. Two cursors (X) mark a part." });
    });
    act
}

/// The theories that suit the figure, and a formula of one's own.
pub(super) fn theories(ui: &mut Ui, fig: &Figure) -> Option<Act> {
    let mut act = None;
    for (k, t) in Theory::suited(fig).iter().enumerate() {
        if ui.button(t.label).clicked() {
            act = Some(Act::Theory(Some(k)));
            ui.close();
        }
    }
    let limits = fig.standards();
    if !limits.is_empty() {
        ui.separator();
        for s in limits {
            if ui.button(format!("Limits: {}", s.label())).on_hover_text(s.about()).clicked() {
                act = Some(Act::Limits(s));
                ui.close();
            }
        }
    }
    ui.separator();
    if ui.button("A formula of my own").clicked() {
        act = Some(Act::Theory(None));
        ui.close();
    }
    act
}

/// Fits to the traces that show, `first` before the others, and the theories. `near` is where on
/// the axis the menu was asked for.
pub(super) fn menu(ui: &mut Ui, fig: &Figure, first: Option<usize>, near: Option<f64>) -> Option<Act> {
    let mut act = None;
    // for harmonics the theories are what it is for: at once in the menu of the button
    let at_once = near.is_none() && fig.counts();
    if at_once {
        ui.with_layout(Layout::top_down(Align::Min), |ui| widgets::caption(ui, "Theory: what each bar should be"));
        act = theories(ui, fig);
        ui.separator();
    }
    let mut measured: Vec<usize> = fig.visible().filter(|(_, t)| !t.is_calculated()).map(|(i, _)| i).collect();
    measured.sort_by_key(|i| Some(*i) != first);
    for i in measured.into_iter().take(if first.is_some() { 1 } else { 8 }) {
        let name = in_words(&fig.traces[i].name);
        let title = if name.trim().is_empty() { format!("Fit a curve to trace {}", i + 1) } else { format!("Fit a curve to {name}") };
        ui.menu_button(title, |ui| act = act.or_else(|| models(ui, &fig.x_unit, fig.marked_span().is_some(), i, near)));
    }
    if !at_once {
        ui.menu_button("Theory", |ui| {
            ui.set_width(if fig.counts() { 268.0 } else { 230.0 });
            act = act.or_else(|| theories(ui, fig));
        });
    }
    act
}

/// The fits and the theories for the command search.
pub(super) fn commands(fig: &Figure) -> Vec<(String, &'static str, Act, bool)> {
    let mut v = Vec::new();
    for (i, t) in fig.visible().filter(|(_, t)| !t.is_calculated()).take(8) {
        let name = if t.name.trim().is_empty() { format!("trace {}", i + 1) } else { in_words(&t.name) };
        for &model in Model::suited(&fig.x_unit) {
            v.push((format!("Fit to {name}: {}", model.label()), "", Act::Fit { of: i, model, near: None }, true));
        }
    }
    for (k, t) in Theory::suited(fig).iter().enumerate() {
        v.push((format!("Theory: {}", t.label), "", Act::Theory(Some(k)), true));
    }
    v.push(("Theory: a formula of my own".into(), "", Act::Theory(None), true));
    v.extend(fig.standards().into_iter().map(|s| (format!("Harmonics: limits of {}", s.label()), "", Act::Limits(s), true)));
    v
}

/// `name = value` with the name set as a figure sets it.
fn value_line(ui: &mut Ui, name: &str, value: &str, tip: Option<&str>) {
    let t = theme::p();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    paint_words(ui.painter(), pos2(r.left(), r.center().y + 4.8), name, 14.0, Font::Regular, t.muted);
    ui.painter().text(pos2(r.right(), r.center().y), egui::Align2::RIGHT_CENTER, value, theme::mono(12.5), t.ink);
    if let Some(tip) = tip {
        resp.on_hover_text(tip);
    }
}

/// A text box for a place along the axis that may be left empty; what was typed in.
fn place_field(ui: &mut Ui, id: egui::Id, value: Option<f64>, unit: &str, hint: &str) -> Option<Option<f64>> {
    let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| value.map_or_else(String::new, |v| si_sig(v, unit, 6, true)));
    let resp = ui.add(egui::TextEdit::singleline(&mut text).id(id).font(theme::mono(12.5)).desired_width(f32::INFINITY).hint_text(hint));
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    }
    if !resp.lost_focus() {
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    let typed = if text.trim().is_empty() { None } else { Some(parse_si(&text, unit)?) };
    (typed != value).then_some(typed)
}

/// What the names in a formula stand for: "t: time in s · ch1 · ch2 · y1: Current".
pub(super) fn legend_of_names(fig: &Figure) -> String {
    let along = fig.axis_names()[0];
    let what = in_words(fig.x_label.trim());
    let mut out = match (what.is_empty(), fig.x_unit.is_empty()) {
        (true, true) => format!("{along}: along the axis"),
        (true, false) => format!("{along} in {}", fig.x_unit),
        (false, true) => format!("{along}: {what}"),
        (false, false) => format!("{along}: {what} in {}", fig.x_unit),
    };
    for (name, i) in fig.formula_traces().iter().take(8) {
        let is = in_words(&fig.traces[*i].name);
        out += &if is.eq_ignore_ascii_case(name) { format!(" \u{b7} {name}") } else { format!(" \u{b7} {name}: {is}") };
    }
    out
}

/// What calculated trace `i` is worked out from: of a fitted curve its values and where the figure
/// tells them - in a note, in the table -, then its formula and how far it runs.
#[allow(clippy::too_many_arguments)]
pub(super) fn props(ui: &mut Ui, tr: &mut Trace, i: usize, told: [bool; 2], names: &str, x_unit: &str, focus: bool, ch: &mut Changes) -> Option<Act> {
    let t = theme::p();
    let calc = tr.calc.as_deref_mut()?;
    let mut act = None;
    if let Some(fit) = &calc.fit {
        for v in &fit.values {
            value_line(ui, &v.name, &v.with_error(), (v.error > 0.0).then_some(ERROR_TIP));
        }
        for (name, value) in fit.about() {
            let tip = if name.starts_with('R') { QUALITY_TIP } else { START_TIP };
            value_line(ui, &name, &value, Some(tip));
        }
        if let Some(more) = fit.aside() {
            const LINE: f32 = 15.0;
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), LINE * more.lines().count() as f32), Sense::hover());
            for (k, line) in more.lines().enumerate() {
                paint_words(ui.painter(), pos2(r.left(), r.top() + LINE * k as f32 + 11.0), line, 11.5, Font::Regular, t.muted);
            }
        }
        let [mut note, mut rows] = told;
        widgets::row(ui, "On the figure", |ui| {
            if widgets::check(ui, &mut note, "Note").on_hover_text(NOTE_TIP).changed() {
                act = Some(Act::FitNote(i, note));
            }
            if widgets::check(ui, &mut rows, "Table").on_hover_text(ROWS_TIP).changed() {
                act = Some(Act::FitRows(i, rows));
            }
            ch.step_if(widgets::check(ui, &mut calc.errors, "\u{b1}").on_hover_text(ERRORS_TIP).changed());
        });
        if widgets::button(ui, Some(Icon::Reset), "Fit again").on_hover_text(AGAIN_TIP).clicked() {
            act = Some(Act::FitAgain(i));
        }
        ui.add_space(2.0);
    }
    ui.label(RichText::new("Formula").size(12.5).color(t.muted));
    let edit = egui::TextEdit::multiline(&mut calc.formula).font(theme::mono(12.0)).desired_rows(2).desired_width(f32::INFINITY).hint_text("3.3*(1 - exp(-t/100u))");
    let r = ui.add(edit).on_hover_text(FORMULA_TIP);
    if focus {
        r.request_focus();
    }
    if r.changed() {
        // no longer the curve that was fitted, nor what it was called
        if calc.fit.take().is_some_and(|f| f.title() == tr.name) {
            tr.name = "Theory".into();
        }
        calc.of = None;
        ch.run(true, "formula", i);
    }
    match &calc.error {
        Some(e) if !calc.formula.trim().is_empty() => {
            ui.label(RichText::new(e).size(12.0).color(t.stop));
        }
        _ => widgets::caption(ui, names),
    }
    widgets::row(ui, "From, to", |ui| {
        let ids = (ui.make_persistent_id(("fig-calc-from", i)), ui.make_persistent_id(("fig-calc-to", i)));
        ui.columns(2, |c| {
            if let Some(v) = place_field(&mut c[0], ids.0, calc.from, x_unit, "start") {
                calc.from = v;
                ch.step();
            }
            if let Some(v) = place_field(&mut c[1], ids.1, calc.to, x_unit, "end") {
                calc.to = v;
                ch.step();
            }
        });
    });
    act
}

/// What a fit came to, in a line: "Exponential fit, τ = 160.0µs, R² = 0.998".
fn outcome(fig: &Figure, i: usize) -> String {
    let t = &fig.traces[i];
    let quality = t.calc.as_ref().and_then(|c| c.fit.as_ref()).map(|f| format!(", R\u{b2} = {}", f.quality())).unwrap_or_default();
    in_words(&format!("{}{quality}", t.name))
}

/// Does what was chosen: each as one step to undo, with the new curve's settings open.
pub(super) fn run(app: &mut HusbbApp, act: Act) {
    let Some(mut fig) = app.figure.fig.clone() else { return };
    // colours that stand out in the theme also where all is black now
    let look = look(theme_of(&fig, app.prefs.theme));
    // the curve to show in the inspector, and whether its formula is to be typed
    let (shown, said) = match act {
        Act::Fit { of, model, near } => match fig.add_fit(of, model, near, &look) {
            Ok(i) => (Some((i, false)), outcome(&fig, i)),
            Err(e) => return app.snack(format!("Error: {e}")),
        },
        Act::FitAgain(i) => match fig.fit_again(i) {
            Ok(()) => (Some((i, false)), outcome(&fig, i)),
            Err(e) => return app.snack(format!("Error: {e}")),
        },
        Act::FitNote(i, true) => {
            let Some(n) = fig.add_fit_note(i, &look_of(&fig, app.prefs.theme)) else { return };
            app.figure.sel = Some(Item::Note(n));
            (None, "The equation and the values are on the figure: drag the note to where it reads best".to_string())
        }
        Act::FitNote(i, false) => {
            fig.remove_fit_note(i);
            (None, "The note is off the figure".to_string())
        }
        Act::FitRows(i, true) => {
            fig.add_fit_rows(i);
            (None, "The values are in the figure's table".to_string())
        }
        Act::FitRows(i, false) => {
            fig.remove_fit_rows(i);
            (None, "The values are out of the table".to_string())
        }
        Act::Theory(k) => {
            let theory = k.and_then(|k| Theory::suited(&fig).get(k).copied());
            let i = fig.add_theory(theory, &look);
            let said = match theory {
                Some(t) if t.has_values() => "The theory is on the figure: put your own values into its formula",
                Some(_) => "The theory is on the figure",
                None => "Type the formula in the new trace's settings",
            };
            (Some((i, true)), said.to_string())
        }
        Act::Limits(s) => match fig.add_limits(s, &look) {
            Some(i) => (Some((i, false)), format!("The limits of {} are at the bars", s.name())),
            None => return app.snack(format!("Error: {} has no limits for these bars", s.name())),
        },
        Act::RemoveTrace(i) => {
            let name = fig.traces.get(i).map(|t| in_words(&t.name)).unwrap_or_default();
            fig.remove_trace(i);
            (None, format!("{name} is off the figure (Ctrl+Z brings it back)"))
        }
        _ => return,
    };
    app.figure.edit(None, |f| *f = fig);
    app.figure.show_trace = shown;
    app.snack(said);
}

/// Gives `name` another value where the formula has it as `R = 1.6k`.
fn set_value(formula: &mut String, name: &str, value: &str) {
    let given = format!("{name} = ");
    let begins = |i: usize| i == 0 || formula[..i].ends_with([' ', '\n', ';']);
    let Some(from) = formula.match_indices(&given).map(|m| m.0).find(|i| begins(*i)).map(|i| i + given.len()) else { return };
    let to = formula[from..].find([';', '\n']).map_or(formula.len(), |n| from + n);
    formula.replace_range(from..to, value);
}

/// A curve for screenshots: `exponential:0` fitted to the first trace, with `:note` its values on
/// the figure as well, with `:rows` in its table, and with `:errors` how far off they may be;
/// `theory:0` the first theory there is, with `:R=1.2k` a value of one's own in it,
/// `=sin(2*pi*1k*t)` a formula.
pub fn auto(app: &mut HusbbApp, v: &str) {
    if let Some(formula) = v.strip_prefix('=') {
        run(app, Act::Theory(None));
        app.figure.edit(None, |fig| {
            if let Some(c) = fig.traces.last_mut().and_then(|t| t.calc.as_mut()) {
                c.formula = formula.to_string();
            }
        });
        return;
    }
    let mut it = v.split(':');
    let (what, of) = (it.next().unwrap_or_default(), it.next().and_then(|i| i.parse().ok()).unwrap_or(0));
    if what == "theory" {
        run(app, Act::Theory(Some(of)));
        let values: Vec<(&str, &str)> = it.filter_map(|s| s.split_once('=')).collect();
        if !values.is_empty() {
            app.figure.edit(None, |fig| {
                if let Some(c) = fig.traces.last_mut().and_then(|t| t.calc.as_mut()) {
                    values.iter().for_each(|(name, value)| set_value(&mut c.formula, name, value));
                }
            });
        }
        return;
    }
    let Some(model) = Model::ALL.into_iter().find(|m| m.key() == what) else { return };
    let i = app.figure.fig.as_ref().map_or(0, |f| f.traces.len());
    run(app, Act::Fit { of, model, near: None });
    if app.figure.fig.as_ref().is_none_or(|f| f.traces.len() <= i) {
        return;
    }
    for what in it {
        match what {
            "note" => run(app, Act::FitNote(i, true)),
            "rows" => run(app, Act::FitRows(i, true)),
            "errors" => app.figure.edit(None, |fig| fig.traces[i].calc.iter_mut().for_each(|c| c.errors = true)),
            _ => {}
        }
    }
}
