//! The app menu on the logo: files, the layout and help, so that the toolbar keeps what is used
//! all the time and the Export menu only exports.

use eframe::egui::{self, FontId, Rect, Response, Sense, Ui, pos2, vec2};

use super::analysis::Derived;
use super::icons::{self, Icon};
use super::settings::Section;
use super::{APP_NAME, HusbbApp, MANUAL_TR_URL, MANUAL_URL, MODEL, ViewMode, session_file, theme, widgets};

/// The logo, the name and a chevron as one button.
pub fn button(ui: &mut Ui, compact: bool) -> Response {
    let t = theme::p();
    let name = ui.painter().layout_no_wrap(APP_NAME.into(), FontId::new(15.0, theme::semibold()), t.brand);
    let model = (!compact).then(|| ui.painter().layout_no_wrap(MODEL.into(), theme::mono(11.5), t.muted));
    let w = 4.0 + 24.0 + 8.0 + name.size().x + model.as_ref().map_or(0.0, |m| 7.0 + m.size().x) + 4.0 + 12.0 + 4.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, t.control_h.max(28.0)), Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let p = ui.painter();
    if resp.hovered() || open {
        p.rect_filled(rect, theme::ctl_radius(rect.height()), if open { t.selected } else { t.hover });
    }
    let cy = rect.center().y;
    let mut x = rect.left() + 4.0;
    icons::paint_logo(p, Rect::from_center_size(pos2(x + 12.0, cy), vec2(24.0, 24.0)));
    x += 24.0 + 8.0;
    let nw = name.size().x;
    p.galley(pos2(x, cy - name.size().y / 2.0), name, t.brand);
    x += nw;
    if let Some(m) = model {
        x += 7.0;
        let mw = m.size().x;
        p.galley(pos2(x, cy - m.size().y / 2.0 + 0.5), m, t.muted);
        x += mw;
    }
    icons::paint(p, Rect::from_center_size(pos2(x + 4.0 + 6.0, cy), vec2(12.0, 12.0)), Icon::ChevronDown, t.muted);
    resp.on_hover_text("Files, layout, help and settings")
}

fn head(ui: &mut Ui, text: &str) {
    ui.add_space(2.0);
    ui.label(widgets::small_label(text));
}

fn item(ui: &mut Ui, text: &str, keys: &str, enabled: bool) -> bool {
    let clicked = ui.add_enabled(enabled, egui::Button::new(text).shortcut_text(keys)).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// The menu's rows.
pub fn menu(app: &mut HusbbApp, ui: &mut Ui, ctx: &egui::Context, d: Option<&Derived>) {
    let t = theme::p();
    ui.set_min_width(250.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(format!("{APP_NAME} {}", env!("CARGO_PKG_VERSION"))).font(FontId::new(13.0, theme::semibold())).color(t.ink));
        ui.label(egui::RichText::new("HantekUSBBridge").size(12.0).color(t.muted));
    });
    ui.separator();

    head(ui, "File");
    let idle = app.session_job.is_none();
    if item(ui, "Open...", "Ctrl+O", idle) {
        open_dialog(app);
    }
    if !app.prefs.recent.is_empty() {
        ui.add_enabled_ui(idle, |ui| {
            ui.menu_button("Open recent", |ui| {
                if let Some(path) = app.recent_menu(ui) {
                    session_file::open_any(app, path);
                }
            });
        });
    }
    let n = app.pipe.history.len();
    if ui
        .add_enabled(idle && n > 0, egui::Button::new("Save session..."))
        .on_hover_text(format!("The {n} records of the history with their settings, to browse and measure later without the scope"))
        .clicked()
    {
        session_file::save_dialog(app);
        ui.close();
    }
    if app.session.is_some() && item(ui, "Close session", "", true) {
        session_file::close(app);
    }
    if ui.button("Save setup...").on_hover_text("Analysis settings and the scope's channels, timebase, trigger and generator in one file").clicked() {
        app.save_setup_dialog();
        ui.close();
    }
    if item(ui, "Open export folder", "", app.prefs.export_dir.is_some())
        && let Some(dir) = &app.prefs.export_dir
    {
        super::open_folder(dir);
    }
    ui.separator();

    head(ui, "Layout");
    let graphs = app.prefs.view == ViewMode::Graphs;
    ui.checkbox(&mut app.prefs.dock_visible, "Side panel");
    if graphs {
        ui.checkbox(&mut app.prefs.graph_bottom, "Table under the graphs");
    } else {
        ui.checkbox(&mut app.prefs.bottom_visible, "Measurement table");
    }
    if item(ui, if app.fullscreen { "Leave full screen" } else { "Full screen" }, "F11", true) {
        app.fullscreen = !app.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(app.fullscreen));
    }
    if item(ui, "Find a command...", "Ctrl+K", true) {
        app.palette = Some(super::palette::Palette::default());
    }
    ui.separator();

    head(ui, "Help");
    if item(ui, "Keys and mouse", "F1", true) {
        app.help_open = true;
    }
    if item(ui, "User manual", "", true) {
        ctx.open_url(egui::OpenUrl::new_tab(MANUAL_URL));
    }
    if item(ui, "Kullanım kılavuzu (Türkçe)", "", true) {
        ctx.open_url(egui::OpenUrl::new_tab(MANUAL_TR_URL));
    }
    if item(ui, "Getting started tips", "", app.prefs.tips_seen) {
        super::palette::run(app, ctx, d, super::palette::Act::Tips);
    }
    ui.separator();
    if item(ui, "Settings...", "Ctrl+,", true) {
        app.settings_open = true;
    }
    if item(ui, "About HUSBB", "", true) {
        app.open_settings(Section::About);
    }
    if item(ui, "github.com/bugragungoz", "", true) {
        ctx.open_url(egui::OpenUrl::new_tab(husbb::figure::URL));
    }
}

/// Opens any file HUSBB writes: a session, a setup, a figure or data (CSV, TXT).
pub fn open_dialog(app: &mut HusbbApp) {
    let all = [husbb::session::EXTENSION, husbb::figure::EXT, husbb::figure::SHEET_EXT, "ron", "csv", "txt", "tsv"];
    let mut dialog = rfd::FileDialog::new()
        .add_filter("HUSBB files", &all)
        .add_filter("Session", &[husbb::session::EXTENSION])
        .add_filter("Figure or page of figures", &[husbb::figure::EXT, husbb::figure::SHEET_EXT])
        .add_filter("Setup", &["ron"])
        .add_filter("Data or simulation (CSV, TXT, LTspice export)", &["csv", "txt", "tsv"]);
    if let Some(dir) = &app.prefs.export_dir {
        dialog = dialog.set_directory(dir);
    }
    if let Some(path) = dialog.pick_file() {
        session_file::open_any(app, path);
    }
}
