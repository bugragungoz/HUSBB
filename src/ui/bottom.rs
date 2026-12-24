//! The bottom dock: the measurement table with statistics, and the trend of one measurement
//! over time.

use std::io::Write;
use std::path::Path;

use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};

use husbb::decode::Kind;
use husbb::measure::{ceil_125, si_step};

use super::analysis::{Derived, Gate, MeasItem, Protocol, format_value};
use super::icons::Icon;
use super::screen::text_panel;
use super::{BottomTab, HusbbApp, dock, theme, widgets};

pub fn show(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        // where the buttons would lie on the tabs they drop words: the longest first, then all but
        // the span the measurements are taken over
        let (span, span_off) = app.gate_chip();
        let w = ui.available_width();
        let step = app.bottom_fit.step(ui, w, app.prefs.bottom as u32 | (span.len() as u32) << 2);
        widgets::tab_bar(ui, &mut app.prefs.bottom, &[(BottomTab::Measurements, "Measurements"), (BottomTab::Trend, "Trend"), (BottomTab::Decode, "Decode")]);
        let left_end = ui.min_rect().right();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // the statistics belong to the table, and the trend plots the measurements of the table
            if app.prefs.bottom == BottomTab::Measurements && named(ui, step, Icon::Reset, "Reset statistics", "Mean, minimum, maximum, σ and count start again") {
                app.pipe.reset_stats();
                super::session_file::reanalyse(app);
            }
            let word = |w: &'static str| if step < 2 { w } else { "" };
            if app.prefs.bottom != BottomTab::Decode {
                let add = widgets::button(ui, Some(Icon::Plus), word("Add")).on_hover_text("Add a measurement to the table");
                egui::Popup::menu(&add).width(300.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    let room = (ui.ctx().content_rect().height() - 260.0).clamp(200.0, 470.0);
                    egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).show(ui, |ui| {
                        if let Some(it) = dock::measurement_matrix(ui, &mut app.prefs.items) {
                            app.hover_item = Some(it);
                        }
                    });
                });
            }
            if app.prefs.bottom == BottomTab::Measurements
                && !app.prefs.items.is_empty()
                && named(ui, step, Icon::Copy, "Copy table", "Tab-separated: paste it into a spreadsheet or a document.\nRight-click a row for more.")
            {
                copy_table(app, d, false);
            }
            // (over the whole record there is nothing to say; the Measure tab and the screen's menu choose)
            if app.prefs.bottom == BottomTab::Measurements && (app.prefs.gate != Gate::Record || app.prefs.per_cycle) {
                let tip = if span_off {
                    "The time cursors are off, so the whole record is measured: turn them on, or choose another span"
                } else {
                    "The part of the record the measurements are taken over, and whether the statistics count records or cycles"
                };
                let b = widgets::button_ex(ui, Some(Icon::ZoomBox), &span, true, true).on_hover_text(tip);
                egui::Popup::menu(&b).width(210.0).show(|ui| app.gate_menu(ui));
            }
            if app.prefs.bottom == BottomTab::Trend && widgets::button(ui, Some(Icon::Trash), "Clear trend").clicked() {
                app.pipe.trend.clear();
                super::session_file::reanalyse(app);
            }
            if app.prefs.bottom == BottomTab::Decode {
                let has = d.is_some_and(|d| !d.decoded.is_empty());
                if widgets::button_ex(ui, Some(Icon::SaveAs), "Save CSV", has, false).on_hover_text("Every decoded item of this record with its time").clicked()
                    && let Some(d) = d
                {
                    save_decode_csv(app, d);
                }
            }
            app.bottom_fit.measured(ui, step, w, left_end, ui.min_rect().left());
        });
    });
    ui.add_space(4.0);
    match app.prefs.bottom {
        BottomTab::Measurements => table(app, ui, d),
        BottomTab::Trend => trend(app, ui),
        BottomTab::Decode => decode_table(app, ui, d),
    }
}

/// A button of the bar: with its word where there is room, else the icon with the word as its tip.
fn named(ui: &mut Ui, step: usize, icon: Icon, word: &str, tip: &str) -> bool {
    if step == 0 {
        widgets::button(ui, Some(icon), word).on_hover_text(tip).clicked()
    } else {
        widgets::icon_button(ui, icon, &format!("{word}: {tip}"), theme::p().control_h).clicked()
    }
}

/// The columns of the table and their widths. The last two are there while a measurement has a
/// limit.
const COLS: [(&str, f32); 10] = [
    ("Measurement", 150.0),
    ("Source", 72.0),
    ("Value", 96.0),
    ("Mean", 96.0),
    ("Min", 96.0),
    ("Max", 96.0),
    ("σ", 90.0),
    ("Count", 64.0),
    ("Limit", 176.0),
    ("Failed", 64.0),
];

/// The columns a table this wide has whole, as half a number reads as another one: the statistics
/// give way from the right, before what a limit says.
fn columns_that_fit(width: f32, limits: bool) -> Vec<usize> {
    let mut left = width;
    let order = [0, 1, 2, 9, 8, 3, 4, 5, 6, 7].into_iter().filter(|k| limits || *k < 8);
    let mut shown: Vec<usize> = order
        .take_while(|&k| {
            left -= COLS[k].1;
            left >= 0.0
        })
        .collect();
    shown.sort_unstable();
    shown
}

fn table(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>) {
    let row_h = 20.0;
    let font = theme::mono(12.0);
    // header
    let (hr, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
    let mut x = hr.left() + 8.0;
    let limits_on = app.prefs.limits.active(&app.prefs.items);
    let shown = columns_that_fit(hr.width() - 8.0, limits_on);
    for &i in &shown {
        let (name, w) = COLS[i];
        let (pos, align) = if i < 2 { (pos2(x, hr.center().y), Align2::LEFT_CENTER) } else { (pos2(x + w - 10.0, hr.center().y), Align2::RIGHT_CENTER) };
        ui.painter().text(pos, align, name, FontId::new(11.5, theme::medium()), theme::p().muted);
        x += w;
    }
    if app.prefs.items.is_empty() {
        widgets::caption(ui, "No measurements. Add some with + Add or in the Measure tab.");
        return;
    }
    let mut remove = None;
    let mut select = None;
    let mut row_menu: Option<(RowAct, MeasItem)> = None;
    // a row dragged to another place: from, to (the index it goes before)
    let mut moved: Option<(usize, usize)> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let mut rows: Vec<Rect> = Vec::new();
        let mut dropped = None;
        for (k, item) in app.prefs.items.iter().enumerate() {
            let (rr, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click_and_drag());
            rows.push(rr);
            if resp.drag_started() {
                app.row_drag = Some(k);
            }
            if resp.drag_stopped() {
                dropped = Some(k);
            }
            if resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            resp.context_menu(|ui| {
                ui.set_min_width(190.0);
                for (act, label) in [
                    (RowAct::CopyValue, "Copy value"),
                    (RowAct::CopyRow, "Copy row"),
                    (RowAct::CopyTable, "Copy table"),
                    (RowAct::CopyNumbers, "Copy table as numbers"),
                    (RowAct::Trend, "Show the trend"),
                    (RowAct::Limits, "Set limits..."),
                    (RowAct::Remove, "Remove"),
                ] {
                    if matches!(act, RowAct::Trend | RowAct::Remove) {
                        ui.separator();
                    }
                    let b = ui.button(label);
                    let b = if act == RowAct::CopyNumbers { b.on_hover_text("Plain numbers in base units (Hz, s, V) with a unit column, for calculations") } else { b };
                    if b.clicked() {
                        row_menu = Some((act, *item));
                        ui.close();
                    }
                }
            });
            if resp.hovered() {
                app.hover_item = Some(*item);
            }
            let p = ui.painter();
            let selected = app.selected == Some(*item);
            let fill = if selected {
                theme::p().selected
            } else if resp.hovered() {
                theme::p().hover
            } else if k % 2 == 1 {
                theme::mix(theme::p().panel, theme::p().ink, 0.03)
            } else {
                Color32::TRANSPARENT
            };
            p.rect_filled(rr, CornerRadius::ZERO, fill);
            p.rect_filled(Rect::from_min_size(rr.min, vec2(3.0, rr.height())), CornerRadius::ZERO, item.color());
            let unit = d.map_or_else(|| item.kind.unit("V"), |d| d.unit_of(item));
            let value = d.and_then(|d| d.value(item));
            let st = app.pipe.stats.get(item).copied().unwrap_or_default();
            let fmt = |v: f64| if st.count > 0 { format_value(Some(v), unit) } else { "--".into() };
            let (limit, failed) = match app.prefs.limits.bounds(item).filter(|_| limits_on) {
                Some(b) => (b.describe(unit), app.limits.per_item.get(item).copied().unwrap_or_default().failed.to_string()),
                None => (String::new(), String::new()),
            };
            let failing = failed.parse::<u64>().is_ok_and(|n| n > 0);
            let cells = [
                item.kind.name().to_string(),
                item.source_label().to_string(),
                format_value(value, unit),
                fmt(st.mean),
                fmt(st.min),
                fmt(st.max),
                if st.count > 1 { super::analysis::format_sig(Some(st.std_dev()), unit, 3) } else { "--".into() },
                st.count.to_string(),
                limit,
                failed,
            ];
            let verdict = d.and_then(|d| app.prefs.limits.verdict(item, d));
            let mut x = rr.left() + 8.0;
            for (i, text) in cells.into_iter().enumerate().filter(|(i, _)| shown.contains(i)) {
                let w = COLS[i].1;
                let color = match i {
                    0 => theme::p().ink,
                    1 => item.color(),
                    2 => match verdict {
                        Some(Some(husbb::limits::Verdict::Pass)) => theme::p().run,
                        Some(_) => theme::p().stop,
                        None => theme::p().ink,
                    },
                    7 => theme::p().faint,
                    9 if failing => theme::p().stop,
                    9 => theme::p().faint,
                    _ => theme::p().muted,
                };
                let f = if i == 0 {
                    FontId::proportional(12.5)
                } else if i == 2 {
                    FontId::new(12.5, theme::mono_bold())
                } else {
                    font.clone()
                };
                if i < 2 {
                    p.text(pos2(x, rr.center().y), Align2::LEFT_CENTER, text, f, color);
                } else {
                    p.text(pos2(x + w - 10.0, rr.center().y), Align2::RIGHT_CENTER, text, f, color);
                }
                x += w;
            }
            // the last values as a sparkline
            let spark = Rect::from_min_max(pos2(x + 12.0, rr.top() + 4.0), pos2((x + 260.0).min(rr.right() - 34.0), rr.bottom() - 4.0));
            if spark.width() > 50.0
                && let Some(series) = app.pipe.trend.series.get(item)
                && series.len() >= 2
            {
                let tail = &series[series.len().saturating_sub(90)..];
                let (lo, hi) = tail.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q[1]), b.max(q[1])));
                let span = if hi - lo > 1e-15 { hi - lo } else { 1.0 };
                let pts: Vec<egui::Pos2> = tail
                    .iter()
                    .enumerate()
                    .map(|(j, q)| {
                        let fx = j as f32 / (tail.len() - 1) as f32;
                        let fy = ((q[1] - lo) / span) as f32;
                        pos2(spark.left() + fx * spark.width(), if hi - lo > 1e-15 { spark.bottom() - fy * spark.height() } else { spark.center().y })
                    })
                    .collect();
                p.line(pts, Stroke::new(1.0, item.color().gamma_multiply(0.7)));
            }
            if resp.hovered() {
                let xr = Rect::from_center_size(pos2(rr.right() - 14.0, rr.center().y), vec2(18.0, 18.0));
                let over = ui.rect_contains_pointer(xr);
                super::icons::paint(p, xr.shrink(3.0), Icon::Close, if over { theme::p().ink } else { theme::p().muted });
                if resp.clicked() && over {
                    remove = Some(k);
                    continue;
                }
            }
            if resp.clicked() {
                select = Some(*item);
            }
            if resp.double_clicked() {
                app.prefs.bottom = BottomTab::Trend;
            }
        }
        // where a dragged row would go: a line between the rows
        if let (Some(from), Some(ptr)) = (app.row_drag, ui.ctx().pointer_latest_pos())
            && let (Some(first), Some(last)) = (rows.first(), rows.last())
        {
            // near the top or bottom edge the list scrolls on by itself
            let clip = ui.clip_rect();
            let dy = if ptr.y < clip.top() + 14.0 {
                4.0
            } else if ptr.y > clip.bottom() - 14.0 {
                -4.0
            } else {
                0.0
            };
            if dy != 0.0 {
                ui.scroll_with_delta(vec2(0.0, dy));
                ui.ctx().request_repaint();
            }
            let to = rows.iter().position(|r| ptr.y < r.center().y).unwrap_or(rows.len());
            if to != from && to != from + 1 {
                let y = rows.get(to).map_or(last.bottom(), |r| r.top());
                ui.painter().hline(first.x_range(), y, Stroke::new(2.0, theme::p().accent));
            }
            if let Some(k) = dropped {
                app.row_drag = None;
                if k == from && to != from && to != from + 1 {
                    moved = Some((from, to));
                }
            }
        }
        if dropped.is_some() {
            app.row_drag = None;
        }
    });
    if let Some((from, to)) = moved {
        let before = super::undo::items(app);
        let item = app.prefs.items.remove(from);
        app.prefs.items.insert(if to > from { to - 1 } else { to }, item);
        app.undo.push(format!("moving {} of {}", item.kind.name(), item.source_label()), before);
    }
    if let Some(it) = remove.and_then(|k| app.prefs.items.get(k).copied()) {
        super::undo::remove_item(app, it);
    }
    if let Some(it) = select {
        app.selected = if app.selected == Some(it) { None } else { Some(it) };
    }
    if let Some((act, item)) = row_menu {
        row_action(app, d, act, item);
    }
}

/// The right-click menu of a measurement row.
#[derive(Debug, Clone, Copy, PartialEq)]
enum RowAct {
    CopyValue,
    CopyRow,
    CopyTable,
    CopyNumbers,
    Trend,
    Limits,
    Remove,
}

fn row_action(app: &mut HusbbApp, d: Option<&Derived>, act: RowAct, item: MeasItem) {
    let copy = |app: &mut HusbbApp, text: String, what: &str| match super::clipboard_text(text) {
        Ok(()) => app.snack(format!("Copied {what}")),
        Err(e) => app.snack(format!("Error: clipboard: {e}")),
    };
    match act {
        RowAct::CopyValue => {
            let unit = d.map_or_else(|| item.kind.unit("V"), |d| d.unit_of(&item));
            let text = format_value(d.and_then(|d| d.value(&item)), unit);
            copy(app, text.clone(), &format!("{} {text}", item.kind.name()));
        }
        RowAct::CopyRow => {
            let text = table_text(app, d, Some(item), false);
            copy(app, text, &format!("the {} row", item.kind.name()));
        }
        RowAct::CopyTable => copy_table(app, d, false),
        RowAct::CopyNumbers => copy_table(app, d, true),
        RowAct::Trend => {
            app.selected = Some(item);
            app.prefs.bottom = BottomTab::Trend;
        }
        RowAct::Limits => {
            app.selected = Some(item);
            app.prefs.dock = super::DockTab::Measure;
            app.prefs.dock_visible = true;
        }
        RowAct::Remove => super::undo::remove_item(app, item),
    }
}

/// The measurement table on the clipboard, tab-separated: it pastes as columns into a
/// spreadsheet and as a table into a document. `numbers`: plain numbers in base units with a
/// unit column, in place of the values as shown.
pub(crate) fn copy_table(app: &mut HusbbApp, d: Option<&Derived>, numbers: bool) {
    let n = app.prefs.items.len();
    match super::clipboard_text(table_text(app, d, None, numbers)) {
        Ok(()) => app.snack(format!("Copied {n} measurement{}: paste into a spreadsheet or a document", if n == 1 { "" } else { "s" })),
        Err(e) => app.snack(format!("Error: clipboard: {e}")),
    }
}

/// A number for a spreadsheet: ten significant digits, without the binary noise of the last
/// places (3.28, not 3.2800000000000002).
fn plain(v: f64) -> String {
    format!("{v:.9e}").parse::<f64>().map_or_else(|_| v.to_string(), |r| r.to_string())
}

/// The table (or one row of it) as tab-separated lines with a header.
fn table_text(app: &HusbbApp, d: Option<&Derived>, only: Option<MeasItem>, numbers: bool) -> String {
    let mut lines = vec![["Measurement", "Source", "Value", "Mean", "Min", "Max", "Std dev", "Count"].join("\t") + if numbers { "\tUnit" } else { "" }];
    for item in app.prefs.items.iter().filter(|i| only.is_none_or(|o| o == **i)) {
        let unit = d.map_or_else(|| item.kind.unit("V"), |d| d.unit_of(item));
        let value = d.and_then(|d| d.value(item));
        let st = app.pipe.stats.get(item).copied().unwrap_or_default();
        let (sd, has, has2) = (st.std_dev(), st.count > 0, st.count > 1);
        let cell = |v: Option<f64>| match (v.filter(|v| v.is_finite()), numbers) {
            (Some(v), true) => plain(v),
            (Some(v), false) => format_value(Some(v), unit),
            (None, true) => String::new(),
            (None, false) => "--".to_string(),
        };
        let mut row = vec![
            item.kind.name().to_string(),
            item.source_label().to_string(),
            cell(value),
            cell(has.then_some(st.mean)),
            cell(has.then_some(st.min)),
            cell(has.then_some(st.max)),
            if numbers {
                cell(has2.then_some(sd))
            } else if has2 {
                super::analysis::format_sig(Some(sd), unit, 3)
            } else {
                "--".into()
            },
            st.count.to_string(),
        ];
        if numbers {
            row.push(unit.to_string());
        }
        lines.push(row.join("\t"));
    }
    lines.join("\n") + "\n"
}

/// An empty decode table: what to do, and a button that shows the decoding settings.
fn decode_hint(app: &mut HusbbApp, ui: &mut Ui, text: &str) {
    ui.horizontal_wrapped(|ui| {
        widgets::caption(ui, text);
        if widgets::button(ui, Some(Icon::Settings), "Decode settings").clicked() {
            app.prefs.dock = super::DockTab::Analysis;
            app.prefs.dock_visible = true;
            widgets::reveal_section(ui.ctx(), "decode");
        }
    });
}

/// Columns of the decode table; the last takes the rest of the width.
const DECODE_COLS: [(&str, f32); 4] = [("#", 56.0), ("Time", 112.0), ("Item", 96.0), ("Value", 0.0)];

fn decode_table(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>) {
    let Some(d) = d.filter(|d| !d.decode_info.is_empty()) else {
        if app.prefs.decode.protocol == Protocol::Off {
            decode_hint(app, ui, "Serial decoding is off. Pick UART, I2C, SPI, CAN, LIN or 1-Wire in Analysis > Serial decode.");
        } else {
            widgets::caption(ui, "Waiting for a record to decode.");
        }
        return;
    };
    ui.label(RichText::new(&d.decode_info).size(12.0).color(theme::p().muted));
    // the acknowledge bit after every I2C byte and CAN frame would double the rows; a 1-Wire
    // presence pulse stays
    let items: Vec<&husbb::decode::Annotation> = d.decoded.iter().filter(|a| a.value.is_some() || a.kind != Kind::Ack || a.text.len() > 3).collect();
    if items.is_empty() {
        decode_hint(app, ui, "Nothing decoded in this record: check the channels, the bit rate and the threshold.");
        return;
    }
    // the data bytes as text, then a row per item
    let text: String = d
        .decoded
        .iter()
        .filter(|a| a.kind == Kind::Data)
        .filter_map(|a| a.value)
        .filter_map(char::from_u32)
        .map(|c| if c.is_ascii_graphic() || c == ' ' { c } else { '.' })
        .collect();
    ui.label(RichText::new(format!("ASCII: {text}")).font(theme::mono(12.0)).color(theme::p().ink));
    let row_h = 20.0;
    let (hr, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
    let mut x = hr.left() + 8.0;
    for (name, w) in DECODE_COLS {
        ui.painter().text(pos2(x, hr.center().y), Align2::LEFT_CENTER, name, FontId::new(11.5, theme::medium()), theme::p().muted);
        x += w;
    }
    let span = |a: &husbb::decode::Annotation| (d.time(a.start), d.time(a.end));
    let mut go = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_h, items.len(), |ui, rows| {
        for n in rows {
            let a = items[n];
            let (rr, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
            let resp = resp.on_hover_text_at_pointer("Click to show it on the screen");
            let selected = app.decode_sel == Some(span(a));
            if resp.hovered() {
                app.hover_decode = Some(span(a));
            }
            if resp.clicked() {
                go = Some(span(a));
            }
            let p = ui.painter();
            let fill = if selected {
                theme::p().selected
            } else if resp.hovered() {
                theme::p().hover
            } else if n % 2 == 1 {
                theme::mix(theme::p().panel, theme::p().ink, 0.03)
            } else {
                Color32::TRANSPARENT
            };
            p.rect_filled(rr, CornerRadius::ZERO, fill);
            let error = matches!(a.kind, Kind::Error | Kind::Nack);
            let cells = [
                (format!("{}", n + 1), theme::mono(11.5), theme::p().faint),
                (husbb::measure::si(d.time(a.start), "s"), theme::mono(11.5), theme::p().ink),
                (format!("{:?}", a.kind), FontId::proportional(12.0), theme::p().muted),
                (a.text.clone(), theme::mono(12.0), if error { theme::p().stop } else { theme::p().ink }),
            ];
            let mut x = rr.left() + 8.0;
            for ((_, w), (text, font, color)) in DECODE_COLS.iter().zip(cells) {
                p.text(pos2(x, rr.center().y), Align2::LEFT_CENTER, text, font, color);
                x += w;
            }
        }
    });
    if let Some(span) = go {
        // live, the next record would move the item away: hold this one
        if app.hold.is_none() && app.session.is_none() {
            app.hold = Some(super::Held::Snapshot(Box::new(d.clone())));
            app.snack("Held, so the item stays on the screen: H or Esc for live records");
        }
        app.show_on_screen(d, span);
        app.decode_sel = Some(span);
    }
}

fn save_decode_csv(app: &mut HusbbApp, d: &Derived) {
    let mut dialog = rfd::FileDialog::new().set_file_name(format!("{}_decode.csv", super::file_stem())).add_filter("CSV", &["csv"]);
    if let Some(dir) = &app.prefs.export_dir {
        dialog = dialog.set_directory(dir);
    }
    let Some(path) = dialog.save_file() else { return };
    match write_decode_csv(&path, d) {
        Ok(()) => app.snack(format!("Saved {}", path.display())),
        Err(e) => app.snack(format!("Error: {e}")),
    }
}

/// The decoded items of a record: start and end time, kind, value and text.
pub(crate) fn write_decode_csv(path: &Path, d: &Derived) -> std::io::Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    writeln!(f, "index,start_s,end_s,item,value_hex,text")?;
    for (n, a) in d.decoded.iter().enumerate() {
        let value = a.value.map(|v| format!("{v:X}")).unwrap_or_default();
        writeln!(f, "{},{:.9e},{:.9e},{:?},{value},\"{}\"", n + 1, d.time(a.start), d.time(a.end), a.kind, a.text.replace('"', "\"\""))?;
    }
    f.flush()
}

fn trend(app: &mut HusbbApp, ui: &mut Ui) {
    let item: Option<MeasItem> = app.selected.filter(|s| app.prefs.items.contains(s)).or_else(|| app.prefs.items.first().copied());
    let Some(item) = item else {
        widgets::caption(ui, "Add a measurement to see its trend.");
        return;
    };
    let unit = app.pipe.live.as_ref().map_or_else(|| item.kind.unit("V"), |d| d.unit_of(&item));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        ui.label(RichText::new(item.label()).font(FontId::new(12.5, theme::semibold())).color(item.color()));
        // (over the plot they would hide its newest points)
        if let Some(st) = app.pipe.stats.get(&item) {
            let parts = [
                ("mean", format_value(Some(st.mean), unit), theme::p().ink),
                ("σ", super::analysis::format_sig(Some(st.std_dev()), unit, 3), theme::p().muted),
                ("n", st.count.to_string(), theme::p().muted),
            ];
            for (name, value, colour) in parts {
                ui.label(RichText::new(format!("{name} {value}")).font(theme::mono(12.0)).color(colour));
            }
        }
        let hint = "Click a row in Measurements to choose; every new record adds a point";
        if ui.available_width() > 420.0 {
            widgets::caption(ui, hint);
        }
    });
    let (resp, p) = ui.allocate_painter(ui.available_size(), Sense::hover());
    let outer = resp.rect;
    p.rect_filled(outer, CornerRadius::ZERO, theme::p().screen);
    let plot = Rect::from_min_max(outer.min + vec2(70.0, 8.0), outer.max - vec2(12.0, 20.0));
    p.rect_stroke(plot, 0.0, Stroke::new(1.0, theme::p().grid_axis), StrokeKind::Outside);
    let all = app.pipe.trend.series.get(&item).map_or(&[][..], Vec::as_slice);
    if all.len() < 2 {
        p.text(plot.center(), Align2::CENTER_CENTER, "Waiting for records...", FontId::proportional(12.5), theme::p().muted);
        return;
    }
    let (t0, t1) = (all[0][0], all[all.len() - 1][0].max(all[0][0] + 1e-3));
    let pts = thin(all, t0, t1, plot.width().max(1.0) as usize);
    let (mut lo, mut hi) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q[1]), b.max(q[1])));
    if hi - lo < 1e-12 {
        let pad = lo.abs().max(1e-9) * 0.01;
        lo -= pad;
        hi += pad;
    }
    let step = ceil_125((hi - lo) / 4.0);
    let lo = (lo / step).floor() * step;
    let hi = (hi / step).ceil() * step;
    let x = |t: f64| plot.left() + ((t - t0) / (t1 - t0)) as f32 * plot.width();
    let y = |v: f64| plot.bottom() - ((v - lo) / (hi - lo)) as f32 * plot.height();
    let font = theme::mono(10.5);
    let mut v = lo;
    while v <= hi + step * 0.5 {
        let yy = y(v);
        p.extend(Shape::dotted_line(&[pos2(plot.left(), yy), pos2(plot.right(), yy)], theme::p().grid_axis, 4.0, 0.6));
        let label = match unit {
            "%" | "°" | "V/V" => format_value(Some(v), unit),
            u => si_step(v, step, hi.abs().max(lo.abs()), u),
        };
        p.text(pos2(plot.left() - 6.0, yy), Align2::RIGHT_CENTER, label, font.clone(), theme::p().faint);
        v += step;
    }
    let tstep = ceil_125((t1 - t0) / 8.0);
    let mut t = (t0 / tstep).ceil() * tstep;
    while t <= t1 {
        p.text(pos2(x(t), plot.bottom() + 3.0), Align2::CENTER_TOP, elapsed(t), font.clone(), theme::p().faint);
        t += tstep;
    }
    let line: Vec<egui::Pos2> = pts.iter().map(|q| pos2(x(q[0]), y(q[1]))).collect();
    p.with_clip_rect(plot.expand(2.0)).line(line, Stroke::new(1.3, item.color()));
    if let Some(pos) = resp.hover_pos().filter(|q| plot.contains(*q)) {
        let tt = t0 + ((pos.x - plot.left()) / plot.width()) as f64 * (t1 - t0);
        if let Some(q) = pts.iter().min_by(|a, b| (a[0] - tt).abs().total_cmp(&(b[0] - tt).abs())) {
            p.circle_filled(pos2(x(q[0]), y(q[1])), 3.5, item.color());
            text_panel(&p, pos + vec2(12.0, -12.0), Align2::LEFT_BOTTOM, &[(format!("{}  {}", elapsed(q[0]), format_value(Some(q[1]), unit)), theme::p().ink)]);
        }
    }
}

/// The points of a trend to draw in `columns` pixel columns from `t0` to `t1`: the first,
/// lowest, highest and last point of each column, in their order. A run of hours draws as fast as
/// a short one, and looks the same.
fn thin(pts: &[[f64; 2]], t0: f64, t1: f64, columns: usize) -> Vec<[f64; 2]> {
    if pts.len() <= columns * 4 {
        return pts.to_vec();
    }
    let scale = columns as f64 / (t1 - t0);
    let column = |q: &[f64; 2]| ((q[0] - t0) * scale).floor();
    let mut out = Vec::with_capacity(columns * 4 + 4);
    let mut start = 0;
    while start < pts.len() {
        let col = column(&pts[start]);
        let (mut lo, mut hi, mut end) = (start, start, start + 1);
        while end < pts.len() && column(&pts[end]) == col {
            if pts[end][1] < pts[lo][1] {
                lo = end;
            }
            if pts[end][1] > pts[hi][1] {
                hi = end;
            }
            end += 1;
        }
        let mut keep = [start, lo, hi, end - 1];
        keep.sort_unstable();
        let mut last = usize::MAX;
        for k in keep {
            if k != last {
                out.push(pts[k]);
                last = k;
            }
        }
        start = end;
    }
    out
}

fn elapsed(t: f64) -> String {
    if t < 120.0 {
        format!("{t:.0}s")
    } else if t < 7200.0 {
        format!("{:.0}:{:02.0}", (t / 60.0).floor(), t % 60.0)
    } else {
        format!("{:.1}h", t / 3600.0)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_narrow_table_leaves_out_whole_columns() {
        assert_eq!(super::columns_that_fit(1000.0, true), (0..10).collect::<Vec<_>>());
        assert_eq!(super::columns_that_fit(1000.0, false), (0..8).collect::<Vec<_>>());
        assert_eq!(super::columns_that_fit(620.0, false), [0, 1, 2, 3, 4, 5]);
        assert_eq!(super::columns_that_fit(605.0, false), [0, 1, 2, 3, 4]);
        // what a limit says stays, and stands where it always does
        assert_eq!(super::columns_that_fit(760.0, true), [0, 1, 2, 3, 4, 8, 9]);
        assert_eq!(super::columns_that_fit(560.0, true), [0, 1, 2, 8, 9]);
    }

    #[test]
    fn plain_numbers_drop_binary_noise() {
        assert_eq!(super::plain(3.2800000000000002), "3.28");
        assert_eq!(super::plain(0.0002454400000000001), "0.00024544");
        assert_eq!(super::plain(1001.2014417300761), "1001.201442");
        assert_eq!(super::plain(-36.805652114793034), "-36.80565211");
        assert_eq!(super::plain(0.0), "0");
    }

    #[test]
    fn a_long_trend_keeps_its_extremes() {
        let pts: Vec<[f64; 2]> = (0..100_000).map(|k| [k as f64 * 0.1, (k as f64 * 0.01).sin() + if k == 54_321 { 5.0 } else { 0.0 }]).collect();
        let (t0, t1) = (pts[0][0], pts[pts.len() - 1][0]);
        let thin = super::thin(&pts, t0, t1, 500);
        assert!(thin.len() <= 4 * 501, "{} points", thin.len());
        assert_eq!(thin.first(), pts.first());
        assert_eq!(thin.last(), pts.last());
        assert!(thin.windows(2).all(|w| w[1][0] > w[0][0]), "in order, without repeats");
        let max = |p: &[[f64; 2]]| p.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max);
        let min = |p: &[[f64; 2]]| p.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min);
        assert_eq!(max(&thin), max(&pts));
        assert_eq!(min(&thin), min(&pts));
        // a short trend is drawn as it is
        assert_eq!(super::thin(&pts[..1000], t0, pts[999][0], 500), &pts[..1000]);
    }
}
