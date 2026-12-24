//! Settings: the sections on the left, the chosen section's settings on the right.

use eframe::egui::{self, Align, Align2, CornerRadius, FontId, Layout, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2};

use husbb::figure::{Curve, Face, Grid, Letters, Place, Style, Units};
use husbb::formats::{CsvFormat, Sep, Table};

use super::analysis::Derived;
use super::figure_view;
use super::icons::{self, Icon};
use super::theme::{self, ThemeId};
use super::{APP_NAME, HusbbApp, MANUAL_TR_URL, MANUAL_URL, MODEL, Pace, THEMES_URL, widgets};

/// The project's page and the author's.
const REMOTE_URL: &str = "https://github.com/bugragungoz/HUSBB/blob/main/docs/REMOTE.md";
const EXAMPLE_URL: &str = "https://github.com/bugragungoz/HUSBB/blob/main/examples/remote.py";
pub const REPO_URL: &str = "https://github.com/bugragungoz/HUSBB";

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Section {
    #[default]
    Appearance,
    Images,
    Files,
    Acquisition,
    Remote,
    About,
}

impl Section {
    pub const ALL: [Section; 6] = [Section::Appearance, Section::Images, Section::Files, Section::Acquisition, Section::Remote, Section::About];

    pub fn label(self) -> &'static str {
        match self {
            Section::Appearance => "Appearance",
            Section::Images => "Images and figures",
            Section::Files => "Export and files",
            Section::Acquisition => "Acquisition",
            Section::Remote => "Remote control",
            Section::About => "About HUSBB",
        }
    }

    fn blurb(self) -> &'static str {
        match self {
            Section::Appearance => "The theme and the size of the interface.",
            Section::Images => "What exported images carry, and what new figures for reports start with.",
            Section::Files => "Where Export saves, what it saves, and how numbers are written to CSV.",
            Section::Acquisition => "The record history, the record rate and where the records come from.",
            Section::Remote => "Let a script of yours measure with the scope through HUSBB.",
            Section::About => "",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Section::Appearance => Icon::Palette,
            Section::Images => Icon::Figure,
            Section::Files => Icon::Folder,
            Section::Acquisition => Icon::Record,
            Section::Remote => Icon::Link,
            Section::About => Icon::Logo,
        }
    }

    /// For `--set open=settings:files` and the command search.
    pub fn from_key(key: &str) -> Option<Section> {
        Some(match key {
            "appearance" | "theme" => Section::Appearance,
            "images" | "figures" => Section::Images,
            "files" | "export" | "csv" => Section::Files,
            "acquisition" => Section::Acquisition,
            "remote" => Section::Remote,
            "about" => Section::About,
            _ => return None,
        })
    }
}

const NAV_W: f32 = 210.0;

/// The Settings window, when open.
pub fn show(app: &mut HusbbApp, ctx: &egui::Context, d: Option<&Derived>) {
    if !app.settings_open {
        app.settings_shown = None;
        return;
    }
    let screen = ctx.content_rect();
    let size = vec2((screen.width() - 48.0).clamp(560.0, 900.0), (screen.height() - 64.0).clamp(380.0, 640.0));
    let mut done = false;
    let t = theme::p();
    let frame = theme::dialog(0);
    let resp = egui::Modal::new(egui::Id::unique("husbb_settings")).frame(frame).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let round = t.r_box;
        let nav = Rect::from_min_size(rect.min, vec2(NAV_W, size.y));
        ui.painter().rect_filled(nav, CornerRadius { nw: round, sw: round, ne: 0, se: 0 }, t.panel);
        ui.painter().line_segment([nav.right_top(), nav.right_bottom()], Stroke::new(1.0, t.line));

        // the sections
        let mut nav_ui = ui.new_child(UiBuilder::new().max_rect(nav.shrink2(vec2(12.0, 16.0))).layout(Layout::top_down(Align::Min)));
        nav_ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("Settings").font(FontId::new(17.0, theme::semibold())).color(t.ink));
        });
        nav_ui.add_space(12.0);
        for s in Section::ALL {
            if nav_item(&mut nav_ui, s, app.settings_tab == s).clicked() {
                app.settings_tab = s;
            }
        }
        let foot = Rect::from_min_max(pos2(nav.left() + 18.0, nav.bottom() - 34.0), pos2(nav.right() - 12.0, nav.bottom() - 12.0));
        ui.painter().text(foot.left_center(), Align2::LEFT_CENTER, format!("{APP_NAME} {}", env!("CARGO_PKG_VERSION")), theme::mono(11.5), t.faint);

        // the chosen section
        let body = Rect::from_min_max(pos2(nav.right() + 1.0, rect.top()), rect.max);
        let mut body_ui = ui.new_child(UiBuilder::new().max_rect(body.shrink2(vec2(26.0, 18.0))).layout(Layout::top_down(Align::Min)));
        let tab = app.settings_tab;
        body_ui.horizontal(|ui| {
            ui.label(RichText::new(tab.label()).font(FontId::new(17.0, theme::semibold())).color(t.ink));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::icon_button(ui, Icon::Close, "Close (Esc)", 28.0).clicked() {
                    done = true;
                }
            });
        });
        if !tab.blurb().is_empty() {
            widgets::caption(&mut body_ui, tab.blurb());
        }
        body_ui.add_space(8.0);
        let bottom_h = 44.0;
        let scroll_h = (body_ui.available_height() - bottom_h).max(120.0);
        let mut area = egui::ScrollArea::vertical().id_salt(("settings_body", tab)).max_height(scroll_h).auto_shrink([false, false]);
        // a section is seen from its top whenever it is opened
        if app.settings_shown.replace(tab) != Some(tab) {
            area = area.vertical_scroll_offset(0.0);
        }
        area.show(&mut body_ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.set_width(ui.available_width() - 10.0);
            match tab {
                Section::Appearance => appearance(app, ui, ctx),
                Section::Images => images(app, ui, d),
                Section::Files => files(app, ui, d),
                Section::Acquisition => acquisition(app, ui, ctx),
                Section::Remote => remote(app, ui),
                Section::About => about(app, ui),
            }
        });
        body_ui.add_space(8.0);
        body_ui.horizontal(|ui| {
            widgets::caption(ui, "Saved as you go");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary(ui, None, "Done", true).clicked() {
                    done = true;
                }
            });
        });
    });
    if done || resp.should_close() {
        app.settings_open = false;
    }
}

fn nav_item(ui: &mut Ui, s: Section, on: bool) -> egui::Response {
    let t = theme::p();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    let fill = if on {
        t.selected
    } else if resp.hovered() {
        t.hover
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, CornerRadius::same(t.r_field), fill);
    if on {
        let bar = Rect::from_min_size(pos2(r.left(), r.top() + 8.0), vec2(3.0, r.height() - 16.0));
        ui.painter().rect_filled(bar, theme::round(2), t.accent_ink);
    }
    let ink = if on { t.ink } else { t.muted };
    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), vec2(17.0, 17.0)), s.icon(), if on { t.accent_ink } else { t.muted });
    let font = if on { FontId::new(13.0, theme::semibold()) } else { FontId::proportional(13.0) };
    ui.painter().text(pos2(r.left() + 38.0, r.center().y), Align2::LEFT_CENTER, s.label(), font, ink);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A heading inside a section.
fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(widgets::small_label(text));
}

/// `label`  [control]  with the label in a column of its own.
fn setting<R>(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let t = theme::p();
        let (r, _) = ui.allocate_exact_size(vec2(150.0, t.control_h), Sense::hover());
        ui.painter().text(pos2(r.left(), r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(13.0), t.ink);
        body(ui)
    })
    .inner
}

/// A switch with its label and a line under it.
fn switch(ui: &mut Ui, on: &mut bool, label: &str, note: &str) -> bool {
    let t = theme::p();
    let mut changed = false;
    ui.horizontal(|ui| {
        changed = widgets::toggle(ui, on).changed();
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(label).size(13.0).color(t.ink));
            if !note.is_empty() {
                ui.label(RichText::new(note).size(11.5).color(t.muted));
            }
        });
    });
    changed
}

// --- sections ------------------------------------------------------------------------------------

fn appearance(app: &mut HusbbApp, ui: &mut Ui, ctx: &egui::Context) {
    heading(ui, "Theme");
    if widgets::theme_picker(ui, &mut app.prefs.theme) {
        theme::apply(ctx, app.prefs.theme);
    }
    heading(ui, "Interface size");
    ui.horizontal(|ui| {
        let zoom = ctx.zoom_factor();
        let sizes = [0.9f32, 1.0, 1.1, 1.25, 1.5];
        let pick = sizes.iter().copied().min_by(|a, b| (a - zoom).abs().total_cmp(&(b - zoom).abs())).unwrap_or(1.0);
        let items: Vec<(u32, String)> = sizes.iter().map(|z| ((z * 100.0).round() as u32, format!("{:.0} %", z * 100.0))).collect();
        let mut key = (pick * 100.0).round() as u32;
        let labels: Vec<(u32, &str)> = items.iter().map(|(k, l)| (*k, l.as_str())).collect();
        if widgets::segmented(ui, &mut key, &labels) {
            ctx.set_zoom_factor(key as f32 / 100.0);
        }
        widgets::caption(ui, "Ctrl + and Ctrl - too; Ctrl 0 resets");
    });
    heading(ui, "Window");
    if switch(
        ui,
        &mut app.prefs.own_frame,
        "HUSBB's own title bar",
        "The toolbar moves the window and has its buttons, in the theme's colours; off: the bar of the system",
    ) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!app.prefs.own_frame));
    }
    switch(ui, &mut app.prefs.start_maximized, "Fill the screen at the start", "Off: the size and place it had last");
    heading(ui, "Zoomed screen");
    switch(ui, &mut app.prefs.strip, "Overview strip", "The whole record, or spectrum, in small over the part on the screen: drag the frame to move along it");
    heading(ui, "Channel names");
    widgets::caption(ui, "Shown on the screen, in the tables, in exported files and in figures (CH1 when empty).");
    for (i, default) in ["CH1", "CH2", "MATH"].iter().enumerate() {
        setting(ui, default, |ui| {
            ui.add(egui::TextEdit::singleline(&mut app.prefs.names[i]).hint_text(format!("{default} (e.g. {})", ["Vin", "Vout", "Vin - Vout"][i])).desired_width(220.0));
        });
    }
}

fn images(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>) {
    let fp = &mut app.prefs.figure;
    heading(ui, "On every image");
    switch(ui, &mut fp.footer, "Signature", "bugra on the left and github.com/bugragungoz on the right, along the bottom");
    widgets::caption(
        ui,
        "On exported and copied screens, graphs and Bode plots, and on new figures; a figure has a switch of its own too. The title band \
         along the top, with the instrument and the time, is always there, and so are the details in the file (EXIF, XMP): who made it, the \
         title and the program.",
    );

    heading(ui, "New figures");
    setting(ui, "Style", |ui| {
        widgets::segmented(ui, &mut fp.style, &[(Style::Scope, "Scope"), (Style::Plot, "Plot")]);
        widgets::caption(ui, if fp.style == Style::Scope { "Records as on the scope's screen, in divisions" } else { "Records on axes with numbers and units" });
    });
    setting(ui, "Ink", |ui| {
        widgets::segmented(ui, &mut fp.mono, &figure_view::INKS);
        widgets::caption(ui, if fp.mono { "Black on white, traces told apart by their lines" } else { "The theme's colours" });
    });
    setting(ui, "Theme", |ui| {
        let mut th = ThemeId::from_key(&fp.theme);
        let mut items: Vec<(Option<ThemeId>, String)> = vec![(None, "Like the app".to_string())];
        items.extend(ThemeId::ALL.iter().map(|t| (Some(*t), t.label().to_string())));
        if widgets::combo(ui, "set-fig-theme", &mut th, 200.0, &items) {
            fp.theme = th.map_or_else(String::new, |t| t.key().to_string());
        }
        widgets::caption(ui, "Paper prints well");
    });
    let mut page = fp.page();
    let changed = setting(ui, "Size", |ui| figure_view::page_combo(ui, "set-fig-size", &mut page, 230.0));
    if changed {
        fp.set_page(page);
    }
    setting(ui, "PNG resolution", |ui| {
        let mut k = (fp.scale.round() as u32).clamp(1, 4);
        if widgets::segmented(ui, &mut k, &[(1, "1x"), (2, "2x"), (3, "3x"), (4, "4x")]) {
            fp.scale = k as f32;
        }
        widgets::caption(ui, format!("{} × {} px, {:.0} dpi in print", fp.width as f32 * fp.scale, fp.height as f32 * fp.scale, fp.page().dpi() * fp.scale));
    });
    let usual = figure_view::FigurePrefs::default();
    let set: Vec<&str> = [
        (fp.face != usual.face, "font"),
        (fp.units != usual.units, "units"),
        (fp.grid != usual.grid, "grid"),
        (fp.curve != usual.curve, "curves"),
        (fp.legend != usual.legend, "legend"),
        (fp.readout != usual.readout, "read-out"),
        (fp.table_place() != usual.table_place() || fp.table_stats != usual.table_stats, "table"),
        (fp.info != usual.info, "scope settings"),
        (fp.letters != usual.letters, "SVG text"),
    ]
    .iter()
    .filter(|(changed, _)| *changed)
    .map(|(_, name)| *name)
    .collect();
    widgets::more(ui, "set-figures", &if set.is_empty() { String::new() } else { format!("changed: {}", set.join(", ")) }, |ui| {
        let mut page = fp.page();
        let mut changed = false;
        changed |= setting(ui, "Print width", |ui| figure_view::print_width(ui, &mut page));
        changed |= setting(ui, "Axis labels", |ui| {
            ui.spacing_mut().slider_width = 180.0;
            let changed = figure_view::label_points(ui, &mut page);
            figure_view::small_print(ui, &page);
            changed
        });
        if changed {
            fp.set_page(page);
        }
        setting(ui, "Text in SVG files", |ui| {
            let items: Vec<(Letters, &str)> = Letters::ALL.iter().map(|l| (*l, l.label())).collect();
            widgets::segmented(ui, &mut fp.letters, &items);
            widgets::caption(ui, if fp.letters == Letters::Shapes { "Looks the same on every computer" } else { "Can be edited; without the fonts, others are used" });
        });
        setting(ui, "Font", |ui| {
            let items: Vec<(Face, &str)> = Face::ALL.iter().map(|f| (*f, f.label())).collect();
            widgets::segmented(ui, &mut fp.face, &items);
            widgets::caption(ui, if fp.face == Face::Serif { "Liberation Serif, with the metrics of Times New Roman" } else { "Geist, with JetBrains Mono for numbers" });
        });
        setting(ui, "Units", |ui| {
            let items: Vec<(Units, &str)> = Units::ALL.iter().map(|u| (*u, u.label())).collect();
            widgets::segmented(ui, &mut fp.units, &items);
            widgets::caption(ui, format!("{} (Plot style)", fp.units.tip()));
        });
        setting(ui, "Grid", |ui| {
            let items: Vec<(Grid, &str)> = Grid::ALL.iter().map(|g| (*g, g.label())).collect();
            widgets::segmented(ui, &mut fp.grid, &items);
        });
        setting(ui, "Curves", |ui| {
            let items: Vec<(Curve, &str)> = Curve::LINES.iter().map(|c| (*c, c.label())).collect();
            widgets::segmented(ui, &mut fp.curve, &items);
            if fp.curve == Curve::Smooth {
                ui.add(egui::DragValue::new(&mut fp.smooth).range(0.5..=60.0).speed(0.1).max_decimals(1).suffix(" samples"));
            }
        });
        widgets::caption(
            ui,
            match fp.curve {
                Curve::Lines | Curve::Bars => "Straight lines between the samples.",
                Curve::Sinc => "The band-limited curve through the samples, as the scope draws a fast record: smooth sines with few samples per period.",
                Curve::Smooth => "For the eye: no 8-bit steps and less noise; edges get rounder as it widens. Values and dots read the samples.",
            },
        );
        setting(ui, "Legend", |ui| {
            let items: Vec<(Place, String)> = Place::LEGEND.iter().map(|p| (*p, p.label().to_string())).collect();
            widgets::combo(ui, "set-fig-legend", &mut fp.legend, 200.0, &items);
        });
        setting(ui, "Cursor read-out", |ui| {
            let items: Vec<(Place, String)> = Place::READOUT.iter().map(|p| (*p, p.label().to_string())).collect();
            widgets::combo(ui, "set-fig-readout", &mut fp.readout, 200.0, &items);
        });
        setting(ui, "Table", |ui| {
            let items: Vec<(Place, String)> = Place::TABLE.iter().map(|p| (*p, p.label().to_string())).collect();
            let mut at = fp.table_place();
            if widgets::combo(ui, "set-fig-table", &mut at, 200.0, &items) {
                fp.set_table_place(at);
            }
            ui.add_enabled_ui(fp.table, |ui| widgets::check(ui, &mut fp.table_stats, "with mean, min and max"));
        });
        setting(ui, "Scope settings", |ui| {
            widgets::check(ui, &mut fp.info, "V/div, time/div and trigger under the plot");
        });
    });

    heading(ui, "Preview");
    let fig = match d {
        Some(d) => figure_view::from_record(app, d),
        None => figure_view::sample(&app.prefs.figure),
    };
    let w = ui.available_width().min(560.0);
    figure_view::paint_page(ui, &fig, app.prefs.theme, w);
    widgets::caption(ui, if d.is_some() { "The record on the screen, as Send to figure would make it." } else { "A sample; with a record on the screen, the record." });
}

fn files(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>) {
    let t = theme::p();
    heading(ui, "Export folder");
    ui.horizontal(|ui| {
        let text = app.prefs.export_dir.as_ref().map_or("Not set".to_string(), |d| d.display().to_string());
        let w = (ui.available_width() - 200.0).max(160.0);
        ui.allocate_ui_with_layout(vec2(w, 26.0), Layout::left_to_right(Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(text).font(theme::mono(11.5)).color(t.muted)).truncate());
        });
        if widgets::button(ui, Some(Icon::Folder), "Choose").clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            app.prefs.export_dir = Some(dir);
        }
        if let Some(dir) = &app.prefs.export_dir
            && widgets::button(ui, None, "Open").clicked()
        {
            super::open_folder(dir);
        }
    });
    heading(ui, "Export (E) saves");
    ui.horizontal(|ui| {
        widgets::check(ui, &mut app.prefs.export_png, "The screen as PNG");
        widgets::check(ui, &mut app.prefs.export_csv, "The data as CSV");
        widgets::check(ui, &mut app.prefs.export_wav, "The data as WAV");
    });
    widgets::caption(ui, "In the Figure view, E saves the figure as PNG instead.");
    heading(ui, "File names");
    setting(ui, "Start with", |ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut app.prefs.file_prefix).hint_text(format!("{APP_NAME}_{MODEL}")).desired_width(200.0));
        if r.changed() {
            super::set_file_prefix(&app.prefs.file_prefix);
        }
    });
    widgets::caption(ui, format!("Then the date and time: {}.csv", super::file_stem()));

    heading(ui, "CSV and text files");
    let csv = &mut app.prefs.csv;
    setting(ui, "Written for", |ui| {
        if widgets::button(ui, None, "Excel, Turkish and European").on_hover_text("Semicolons and decimal commas").clicked() {
            *csv = CsvFormat { sep: Sep::Semicolon, decimal_comma: true, plain: true, ..*csv };
        }
        if widgets::button(ui, None, "Python, MATLAB, English Excel").on_hover_text("Commas and decimal points").clicked() {
            *csv = CsvFormat { sep: Sep::Comma, decimal_comma: false, ..*csv };
        }
    });
    setting(ui, "Columns separated by", |ui| {
        let items: Vec<(Sep, &str)> = Sep::ALL.iter().map(|s| (*s, s.label())).collect();
        if widgets::segmented(ui, &mut csv.sep, &items) && csv.sep == Sep::Comma {
            csv.decimal_comma = false;
        }
    });
    setting(ui, "Decimal mark", |ui| {
        let mut comma = csv.decimal_comma;
        if widgets::segmented(ui, &mut comma, &[(false, "Point  1.5"), (true, "Comma  1,5")]) {
            csv.decimal_comma = comma;
            if comma && csv.sep == Sep::Comma {
                csv.sep = Sep::Semicolon;
            }
        }
    });
    let usual = CsvFormat::default();
    let set: Vec<&str> =
        [(csv.plain, "0.001234"), (csv.digits != usual.digits, "digits"), (csv.time_exp != usual.time_exp, "time unit"), (csv.header != usual.header, "settings above")]
            .iter()
            .filter(|(changed, _)| *changed)
            .map(|(_, name)| *name)
            .collect();
    widgets::more(ui, "set-csv", &set.join(", "), |ui| {
        setting(ui, "Numbers", |ui| {
            widgets::segmented(ui, &mut csv.plain, &[(false, "1.234e-3"), (true, "0.001234")]);
        });
        setting(ui, "Significant digits", |ui| {
            let items: Vec<(u8, String)> = [4u8, 5, 6, 7, 9, 12].iter().map(|n| (*n, n.to_string())).collect();
            widgets::combo(ui, "set-csv-digits", &mut csv.digits, 80.0, &items);
            widgets::caption(ui, "the time column gets at least 9");
        });
        setting(ui, "Time in", |ui| {
            widgets::segmented(ui, &mut csv.time_exp, &[(0, "s"), (-3, "ms"), (-6, "\u{b5}s")]);
        });
        setting(ui, "Settings above", |ui| {
            widgets::check(ui, &mut csv.header, "# lines with the scope's settings");
        });
    });
    let fmt = app.prefs.csv;
    let preview = match d {
        Some(d) => super::data_csv_preview(d, app.prefs.show, &fmt, 4),
        None => {
            let (x, y) = ([-1.0e-3, -0.9992e-3, -0.9984e-3, -0.9976e-3], [0.08, 0.1012, 0.1224, 0.1433]);
            let table = Table { names: vec![format!("time_{}", fmt.time_unit()), "ch1_V".into()], columns: vec![&x, &y] };
            let x: Vec<f64> = x.iter().map(|v| v * fmt.time_scale()).collect();
            let table = Table { columns: vec![&x, table.columns[1]], ..table };
            table.csv_preview(&fmt, &[format!("{APP_NAME} {}, {MODEL}", env!("CARGO_PKG_VERSION"))], 4)
        }
    };
    egui::Frame::new().fill(t.edit_bg).stroke(Stroke::new(1.0, t.line)).corner_radius(CornerRadius::same(t.r_field)).inner_margin(egui::Margin::same(10)).show(
        ui,
        |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(preview.trim_end()).font(theme::mono(11.5)).color(t.ink));
        },
    );
    widgets::caption(
        ui,
        "Applies to every CSV and TXT file: exports, recordings, the measurement log, graphs, Bode sweeps and spectra. HUSBB reads all these forms back (Open, or drop the file on the window).",
    );
}

fn acquisition(app: &mut HusbbApp, ui: &mut Ui, ctx: &egui::Context) {
    heading(ui, "History");
    setting(ui, "Records kept", |ui| {
        let items: Vec<(usize, String)> = [100usize, 500, 2000, 5000].iter().map(|&n| (n, format!("{n} records"))).collect();
        widgets::combo(ui, "hist_cap", &mut app.prefs.history_cap, 160.0, &items);
    });
    widgets::caption(ui, "Kept in memory to browse on hold (H, arrow keys) and to save as a session.");
    heading(ui, "Record rate");
    setting(ui, "Settings read-back", |ui| {
        widgets::segmented(ui, &mut app.prefs.pace, &[(Pace::Balanced, "With every record"), (Pace::Fast, "Every 4th record")]);
    });
    widgets::caption(
        ui,
        match app.prefs.pace {
            Pace::Balanced => {
                "Each USB query takes the DSO2D15 about 0.2 s. With every record HUSBB also reads back one of the scope's settings, \
                 so a change made with the scope's own knobs shows up within seconds."
            }
            Pace::Fast => {
                "A quarter to a third more records a second: the screen, history and recordings update faster. A change made with \
                 the scope's own keys (trigger, coupling, probe) can take a minute or so to show. The volts, offsets and sample \
                 rate come with every record, and changes made in HUSBB are read back at once."
            }
        },
    );
    heading(ui, "Source");
    let demo = app.acq.is_demo();
    let mut on = demo;
    if switch(ui, &mut on, "Demo mode", if demo { "A simulated DSO2D15: an RC filter on a 1 kHz square wave." } else { "Try HUSBB without the scope." }) {
        app.set_demo(ctx, on);
    }
}

/// What a script looks like, by language; `PORT` stands for the port.
const EXAMPLES: [(&str, &str); 3] = [
    (
        "Python",
        "import socket\n\n\
         s = socket.create_connection((\"127.0.0.1\", PORT))\n\
         answers = s.makefile()\n\n\
         def ask(question):\n    \
             s.sendall((question + \"\\n\").encode())\n    \
             return answers.readline().strip()\n\n\
         ask(\":ACQuire:NEXT?\")                    # wait for a new record\n\
         print(ask(\":MEASure:FREQuency? CH1\"))     # hertz\n\
         print(ask(\":MEASure:VPP? CH1\"))           # volts",
    ),
    (
        "MATLAB",
        "s = tcpclient(\"127.0.0.1\", PORT);\n\n\
         writeline(s, \":ACQuire:NEXT?\");  readline(s);     % wait for a new record\n\
         writeline(s, \":MEASure:FREQuency? CH1\");\n\
         f = str2double(readline(s))                      % hertz\n\n\
         writeline(s, \":WAVeform:DATA? CH1\");\n\
         v = str2double(split(readline(s), \",\"));       % the trace, volts\n\
         plot(v)",
    ),
    (
        "PyVISA",
        "import pyvisa\n\n\
         rm = pyvisa.ResourceManager()\n\
         s = rm.open_resource(\"TCPIP0::127.0.0.1::PORT::SOCKET\",\n                     \
             read_termination=\"\\n\", write_termination=\"\\n\")\n\n\
         s.query(\":ACQuire:NEXT?\")                  # wait for a new record\n\
         print(s.query(\":MEASure:FREQuency? CH1\"))  # hertz",
    ),
];

/// Switch and port, what it is for, and a script to begin with.
fn remote(app: &mut HusbbApp, ui: &mut Ui) {
    let t = theme::p();
    let text = |ui: &mut Ui, s: &str| ui.label(RichText::new(s).size(12.5).color(t.muted));
    text(
        ui,
        "The scope talks to one program at a time, and that is HUSBB. With this on, a script asks HUSBB instead of the scope, \
         while you go on watching the screen.",
    );
    ui.add_space(2.0);
    let (line, color) = match (app.prefs.remote, app.remote.listening(), &app.remote.error) {
        (true, Some((_, 0)), _) => ("On, waiting for a script.".to_string(), t.run),
        (true, Some((_, n)), _) => (format!("On: {n} {} connected, {} commands answered.", if n == 1 { "script" } else { "scripts" }, app.remote.served), t.run),
        (true, None, Some(e)) => (format!("Not on: {e}. Choose another port."), t.stop),
        (true, None, None) => ("Starting...".to_string(), t.muted),
        (false, ..) => ("Off: no program can connect.".to_string(), t.muted),
    };
    ui.horizontal(|ui| {
        widgets::toggle(ui, &mut app.prefs.remote);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new("Scripts may control HUSBB").size(13.0).color(t.ink));
            ui.label(RichText::new(line).size(11.5).color(color));
        });
    });

    heading(ui, "What it is good for");
    for (what, how) in [
        ("Measure by itself", "a value every minute overnight, or 200 parts one after another, straight into a table"),
        ("Sweep", "step the generator's frequency or amplitude and note the output at each step"),
        ("Calculate further", "fetch the trace into Python or MATLAB and work on it there"),
    ] {
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(132.0, 18.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, what, FontId::proportional(12.5), t.ink);
            ui.vertical(|ui| text(ui, how));
        });
    }

    heading(ui, "Try it");
    text(ui, "Turn the switch on, copy the example into a file and run it. It prints what the measurement table shows.");
    let chosen = app.remote.example.min(EXAMPLES.len() - 1);
    let code = EXAMPLES[chosen].1.replace("PORT", &app.prefs.remote_port.to_string());
    ui.horizontal(|ui| {
        let names: Vec<(usize, &str)> = EXAMPLES.iter().enumerate().map(|(i, (name, _))| (i, *name)).collect();
        widgets::segmented(ui, &mut app.remote.example, &names);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::button(ui, Some(Icon::Copy), "Copy").clicked() {
                ui.ctx().copy_text(code.clone());
                app.snack("The example is on the clipboard");
            }
        });
    });
    egui::Frame::new().fill(t.screen).stroke(Stroke::new(1.0, t.line_strong)).corner_radius(CornerRadius::same(t.r_field)).inner_margin(12.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::horizontal().id_salt("remote_example").auto_shrink([false, true]).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(&code).font(theme::mono(12.0)).color(t.ink)).extend());
        });
    });
    ui.horizontal(|ui| {
        if widgets::button(ui, Some(Icon::Help), "All commands").on_hover_text(REMOTE_URL).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(REMOTE_URL));
        }
        if widgets::button(ui, Some(Icon::Github), "A longer example").on_hover_text(EXAMPLE_URL).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(EXAMPLE_URL));
        }
    });

    heading(ui, "Connection");
    setting(ui, "Port", |ui| {
        let mut text = app.remote.port_edit.clone().unwrap_or_else(|| app.prefs.remote_port.to_string());
        let r = ui.add_sized([62.0, 24.0], egui::TextEdit::singleline(&mut text).font(theme::mono(12.0)).char_limit(5));
        if r.changed() {
            app.remote.port_edit = Some(text.clone());
        }
        if r.lost_focus() {
            if let Ok(n) = text.trim().parse::<u16>()
                && n >= 1024
            {
                app.prefs.remote_port = n;
            }
            app.remote.port_edit = None;
        }
        widgets::caption(ui, "5025 is usual for instruments; 1024 to 65535. Leave it unless another program has it.");
    });
    widgets::caption(
        ui,
        "Only programs on this computer can connect, nobody on the network and no web page. A script can set what the window can \
         set; calibration and the scope's memory stay out of reach.",
    );
}

fn about(app: &mut HusbbApp, ui: &mut Ui) {
    let t = theme::p();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
        ui.painter().rect_filled(r, theme::round(14), t.selected);
        icons::paint_logo(ui.painter(), r.shrink(12.0));
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(APP_NAME).font(FontId::new(22.0, theme::semibold())).color(t.brand));
                ui.label(RichText::new("HantekUSBBridge").font(FontId::new(15.0, theme::semibold())).color(t.muted));
            });
            ui.label(RichText::new(format!("Version {}  ·  MIT license", env!("CARGO_PKG_VERSION"))).font(theme::mono(11.5)).color(t.muted));
        });
    });
    ui.add_space(6.0);
    super::updates::group(app, ui);
    ui.add_space(6.0);
    ui.label(
        RichText::new(
            "A desktop bridge for the Hantek DSO2D15 over USB: the live screen, measurements with statistics, FFT, XY, \
             Bode plots, decoding, pass/fail tests, sessions, and figures for reports.",
        )
        .size(13.0)
        .color(t.ink),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Made by").size(13.0).color(t.muted));
        ui.label(RichText::new("bugra").size(13.0).strong().color(t.ink));
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if widgets::button(ui, Some(Icon::Github), "github.com/bugragungoz").on_hover_text(husbb::figure::URL).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(husbb::figure::URL));
        }
        if widgets::button(ui, Some(Icon::Github), "The HUSBB project").on_hover_text(REPO_URL).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(REPO_URL));
        }
    });
    ui.horizontal_wrapped(|ui| {
        if widgets::button(ui, Some(Icon::Help), "User manual").clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(MANUAL_URL));
        }
        if widgets::button(ui, Some(Icon::Help), "Kullanım kılavuzu").clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(MANUAL_TR_URL));
        }
    });
    heading(ui, "Keys");
    let keys = [
        ("Space", "Run or stop"),
        ("S", "Single"),
        ("H", "Hold, then ← → through the history"),
        ("E", "Export (the figure in the Figure view)"),
        ("F", "The next view"),
        ("Ctrl+Z", "Undo"),
        ("Ctrl+K", "Find a command"),
        ("Ctrl+O", "Open a file"),
        ("F1", "All keys and mouse actions"),
    ];
    egui::Grid::new("about_keys").num_columns(2).spacing(vec2(18.0, 6.0)).show(ui, |ui| {
        for (k, what) in keys {
            ui.label(RichText::new(k).font(theme::mono(12.0)).color(t.ink));
            ui.label(RichText::new(what).size(12.5).color(t.muted));
            ui.end_row();
        }
    });
    ui.add_space(6.0);
    ui.label(RichText::new("Built with Rust and egui. Not affiliated with Hantek.").size(11.5).color(t.faint));
    ui.hyperlink_to(RichText::new("The themes and the projects they come from").size(11.5), THEMES_URL);
}
