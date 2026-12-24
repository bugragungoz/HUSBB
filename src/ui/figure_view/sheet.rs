//! Several figures on one page: the window that collects them as panels (a), (b), ... and writes
//! the page.

use super::*;
use husbb::figure::{SHEET_EXT, Sheet, letter};

pub(super) const TIP: &str = "Figures side by side or one below the other on one page, as (a), (b), ... of one figure in a report";
/// Panels on a page: more would not be read.
const MOST: usize = 8;

/// The page being put together, and its window.
#[derive(Default)]
pub struct Panels {
    sheet: Sheet,
    open: bool,
    /// The panel that was opened in the editor, to be put back.
    editing: Option<usize>,
    /// The file the page was saved in or opened from.
    path: Option<PathBuf>,
    /// The page that an opened one took the place of, to go back to.
    before: Option<(Sheet, Option<PathBuf>)>,
    /// The page as drawn, until something changes.
    drawn: Option<(ThemeId, Arc<Scene>)>,
}

impl Panels {
    fn look(&self, app: ThemeId) -> Look {
        self.sheet.panels.first().map_or_else(|| look(app), |f| look_of(f, app))
    }

    fn scene(&mut self, app: ThemeId) -> Option<Arc<Scene>> {
        if self.drawn.as_ref().is_none_or(|(t, _)| *t != app) {
            self.drawn = Some((app, Arc::new(self.sheet.render(&self.look(app))?)));
        }
        self.drawn.as_ref().map(|(_, s)| s.clone())
    }

    fn add(&mut self, fig: Figure) -> bool {
        let room = self.sheet.panels.len() < MOST;
        if room {
            self.sheet.panels.push(fig);
            self.drawn = None;
        }
        room
    }
}

/// Opens a saved page in the window; the one it takes the place of can be had back there.
pub fn open_page(app: &mut HusbbApp, path: &Path) {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    match husbb::formats::read_text(path).map_err(|e| e.to_string()).and_then(|t| Sheet::read(&t)) {
        Ok(new) => {
            let p = &mut app.figure.panels;
            let old = (std::mem::replace(&mut p.sheet, new), p.path.replace(path.to_path_buf()));
            p.before = Some(old).filter(|(s, _)| !s.panels.is_empty());
            (p.open, p.editing, p.drawn) = (true, None, None);
            app.prefs.view = ViewMode::Figure;
            app.remember(path);
            app.snack(format!("Opened {name}"));
        }
        Err(e) => app.snack(format!("Error: {name}: {e}")),
    }
}

fn save_page(app: &mut HusbbApp, path: &Path) {
    let r = app.figure.panels.sheet.write().and_then(|t| std::fs::write(path, t).map_err(|e| e.to_string()));
    if r.is_ok() {
        app.figure.panels.path = Some(path.to_path_buf());
        app.remember(path);
    }
    report(app, r, path);
}

/// Opens the window; a page without panels starts with the open figure.
pub(super) fn open(app: &mut HusbbApp) {
    let set = app.prefs.figure.page();
    let ed = &mut app.figure;
    if ed.panels.sheet.panels.is_empty() {
        let (print_cm, points) = (set.print_cm, set.points().0);
        ed.panels.sheet = Sheet { print_cm, points, header: app.prefs.figure.header, footer: app.prefs.figure.footer, ..Sheet::default() };
        if let Some(fig) = ed.fig.clone() {
            ed.panels.add(fig);
        }
    }
    ed.panels.open = true;
}

pub(super) fn add_open_figure(app: &mut HusbbApp) {
    let Some(fig) = app.figure.fig.clone() else { return };
    if app.figure.panels.sheet.panels.is_empty() {
        // (the page takes the open figure as it opens)
        open(app);
    } else if !app.figure.panels.add(fig) {
        return app.snack(format!("Error: a page holds up to {MOST} panels"));
    }
    app.figure.panels.open = false;
    let n = app.figure.panels.sheet.panels.len();
    app.snack(format!("Panel {} is on the page: Export, Page of panels shows it", letter(n - 1)));
}

fn name(app: &HusbbApp, ext: &str) -> String {
    let title = app.figure.panels.sheet.panels.first().map(|f| f.title.trim().to_string()).unwrap_or_default();
    let title: String = curves::in_words(&title).chars().map(|c| if c.is_alphanumeric() || " -_.,()".contains(c) { c } else { '_' }).collect();
    if title.trim().is_empty() { format!("{}_panels.{ext}", crate::ui::file_stem()) } else { format!("{} (panels).{ext}", title.trim()) }
}

/// Writes the page, in the format of the extension of `path`.
pub fn write(app: &mut HusbbApp, path: &Path) -> Result<(), String> {
    let scene = app.figure.panels.scene(app.prefs.theme).ok_or("no panels on the page")?;
    let sheet = &app.figure.panels.sheet;
    let cm = sheet.print_cm;
    let first = &sheet.panels[0];
    let card = brand::card(app, curves::in_words(&first.title), curves::in_words(&sheet.caption()), first.source.as_str());
    let card = card.as_ref();
    match path.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
        Some("svg") => std::fs::write(path, brand::svg_with(figure::svg_printed(&scene, cm, app.prefs.figure.letters), card)).map_err(|e| e.to_string()),
        Some("pdf") => std::fs::write(path, husbb::pdf::write_with(&scene, &first.title, cm, card)).map_err(|e| e.to_string()),
        _ => {
            let (px, w, h) = figure::png(&scene, pixels(&scene, app.prefs.figure.scale))?;
            chart::save_png_printed(path, &px, w, h, cm, card).map_err(|e| e.to_string())
        }
    }
}

/// The scale at which the page is as fine as a figure of the usual width at `scale`.
fn pixels(scene: &Scene, scale: f32) -> f32 {
    scale.clamp(0.25, 8.0) * 1600.0 / scene.frame.canvas.w().max(1.0)
}

fn copy(app: &mut HusbbApp) -> Result<(), String> {
    let scene = app.figure.panels.scene(app.prefs.theme).ok_or("no panels on the page")?;
    let (px, w, h) = figure::png(&scene, pixels(&scene, 2.0))?;
    crate::ui::clipboard_image(w as usize, h as usize, px)
}

/// What a click in the window asks for.
enum Ask {
    AddOpen,
    PutBack(usize),
    AddFiles,
    Up(usize),
    Remove(usize),
    Edit(usize),
    Copy,
    Caption,
    Save(&'static str),
    SavePage,
    OpenPage,
    Before,
}

/// The window, while it is open.
pub(super) fn window(app: &mut HusbbApp, ctx: &egui::Context) {
    if !app.figure.panels.open {
        return;
    }
    let scene = app.figure.panels.scene(app.prefs.theme);
    let has_fig = app.figure.fig.is_some();
    let screen = ctx.content_rect().size();
    let size = vec2((screen.x - 80.0).min(1180.0), (screen.y - 90.0).min(760.0));
    let (mut ask, mut close, mut changed) = (None, false, false);
    let editing = app.figure.panels.editing.filter(|_| has_fig);
    let had = app.figure.panels.before.is_some();
    let file = app.figure.panels.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string());
    let sheet = &mut app.figure.panels.sheet;
    let resp = egui::Modal::new(egui::Id::unique("figure_panels")).frame(theme::dialog(22)).show(ctx, |ui| {
        ui.set_width(size.x - 44.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Page of panels").font(FontId::new(15.0, theme::semibold())));
            if let Some(name) = &file {
                ui.label(RichText::new(name).size(12.0).color(theme::p().muted));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(scene.is_some(), |ui| {
                    let tip = "The page with all its figures as one file (.husbbpage), to change it later";
                    if widgets::button(ui, Some(Icon::SaveAs), "Save page...").on_hover_text(tip).clicked() {
                        ask = Some(Ask::SavePage);
                    }
                });
                if widgets::button(ui, Some(Icon::Folder), "Open page...").clicked() {
                    ask = Some(Ask::OpenPage);
                }
                if had && widgets::button(ui, Some(Icon::Undo), "Page before").on_hover_text("Back to the page that the opened one took the place of").clicked() {
                    ask = Some(Ask::Before);
                }
            });
        });
        ui.add_space(8.0);
        let side = 318.0;
        let height = size.y - 130.0;
        ui.horizontal_top(|ui| {
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width() - side - 20.0, height), Sense::hover());
            preview(ui, area, scene.as_deref());
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.set_width(side);
                egui::ScrollArea::vertical().max_height(height).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ask = list(ui, sheet, &mut changed).or(ask.take());
                    ui.horizontal(|ui| {
                        let room = sheet.panels.len() < MOST;
                        ui.add_enabled_ui(has_fig && room, |ui| {
                            if widgets::button(ui, Some(Icon::Plus), "This figure").on_hover_text("The figure open in the editor, as it is now").clicked() {
                                ask = Some(Ask::AddOpen);
                            }
                        });
                        ui.add_enabled_ui(room, |ui| {
                            if widgets::button(ui, Some(Icon::Folder), "From files...").on_hover_text("Saved figures (.husbbfig) or data (CSV, TXT, LTspice)").clicked() {
                                ask = Some(Ask::AddFiles);
                            }
                        });
                    });
                    if let Some(i) = editing {
                        let label = format!("Put this figure back as {}", letter(i));
                        if widgets::button(ui, Some(Icon::Update), &label).on_hover_text("The panel that was opened in the editor, with what was changed there").clicked()
                        {
                            ask = Some(Ask::PutBack(i));
                        }
                    }
                    ui.separator();
                    changed |= settings(ui, sheet);
                });
            });
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(scene.is_some(), |ui| {
                if widgets::button(ui, Some(Icon::Copy), "Copy image").clicked() {
                    ask = Some(Ask::Copy);
                }
                if widgets::button(ui, Some(Icon::Text), "Copy caption").on_hover_text("(a) and (b) with their titles, traces and values, for under the figure").clicked()
                {
                    ask = Some(Ask::Caption);
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(scene.is_some(), |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::primary(ui, Some(Icon::Export), "PNG...", scene.is_some()).clicked() {
                            ask = Some(Ask::Save("png"));
                        }
                        for (ext, label) in [("pdf", "PDF..."), ("svg", "SVG...")] {
                            if widgets::button(ui, None, label).clicked() {
                                ask = Some(Ask::Save(ext));
                            }
                        }
                    });
                });
                if widgets::button(ui, None, "Close").clicked() {
                    close = true;
                }
            });
        });
    });
    if changed {
        app.figure.panels.drawn = None;
    }
    if let Some(a) = ask {
        close |= matches!(a, Ask::Edit(_));
        answer(app, a);
    }
    if close || resp.should_close() {
        app.figure.panels.open = false;
    }
}

/// The page as it prints, as large as it goes in `area`.
fn preview(ui: &Ui, area: Rect, scene: Option<&Scene>) {
    let t = theme::p();
    ui.painter().rect_filled(area, CornerRadius::same(6), t.bg);
    let Some(scene) = scene else {
        let text = "Add the open figure or saved ones: each becomes a panel";
        ui.painter().text(area.center(), egui::Align2::CENTER_CENTER, text, FontId::proportional(13.0), t.muted);
        return;
    };
    let c = scene.frame.canvas;
    let room = area.shrink(10.0);
    let k = (room.width() / c.w()).min(room.height() / c.h());
    let page = Rect::from_center_size(room.center(), vec2(c.w(), c.h()) * k);
    paint_scene(&ui.painter_at(page), scene, Xf { origin: page.min, k });
    ui.painter().rect_stroke(page, CornerRadius::ZERO, Stroke::new(1.0, t.line), egui::StrokeKind::Outside);
}

/// A line for each panel: its letter, its title, and what can be done with it.
fn list(ui: &mut Ui, sheet: &mut Sheet, changed: &mut bool) -> Option<Ask> {
    let mut ask = None;
    for (i, f) in sheet.panels.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new(letter(i)).size(13.0).strong());
            let w = ui.available_width() - 3.0 * 28.0;
            *changed |= ui.add(egui::TextEdit::singleline(&mut f.title).desired_width(w - 16.0).hint_text("Title")).changed();
            ui.add_enabled_ui(i > 0, |ui| {
                if widgets::icon_button(ui, Icon::Left, "One place earlier", 24.0).clicked() {
                    ask = Some(Ask::Up(i));
                }
            });
            if widgets::icon_button(ui, Icon::Figure, "Open it in the editor", 24.0).clicked() {
                ask = Some(Ask::Edit(i));
            }
            if widgets::icon_button(ui, Icon::Close, "Take it off the page", 24.0).clicked() {
                ask = Some(Ask::Remove(i));
            }
        });
    }
    ask
}

fn settings(ui: &mut Ui, sheet: &mut Sheet) -> bool {
    let mut changed = false;
    widgets::row(ui, "In a row", |ui| changed |= widgets::segmented(ui, &mut sheet.cols, &[(1, "1"), (2, "2")]));
    widgets::row(ui, "Shape", |ui| {
        changed |= widgets::segmented(ui, &mut sheet.shape, &[(0.5625, "16:9"), (2.0 / 3.0, "3:2"), (0.75, "4:3"), (1.0, "1:1")]);
    });
    widgets::row(ui, "Printed", |ui| {
        changed |= ui.add(egui::DragValue::new(&mut sheet.print_cm).range(6.0..=40.0).speed(0.1).max_decimals(1).suffix(" cm wide")).changed();
    });
    widgets::row(ui, "Labels", |ui| {
        changed |= ui.add(egui::DragValue::new(&mut sheet.points).range(4.0..=14.0).speed(0.05).max_decimals(1).suffix(" pt")).changed();
    });
    let is = sheet.printed_points();
    if (is - sheet.points).abs() > 0.05 {
        widgets::caption(ui, format!("At this width the labels print at {is:.1} pt. One in a row or a wider page gives them room."));
    }
    changed |= widgets::check(ui, &mut sheet.letters, "(a), (b), ... with the titles below").changed();
    changed |= widgets::check(ui, &mut sheet.tables, "Tables").changed();
    changed |= widgets::check(ui, &mut sheet.info, "The scope's settings").changed();
    changed |= widgets::check(ui, &mut sheet.header, "Title band").changed();
    changed |= widgets::check(ui, &mut sheet.footer, "Signature").changed();
    widgets::caption(ui, "Colours and font are those of the first panel.");
    changed
}

fn answer(app: &mut HusbbApp, a: Ask) {
    match a {
        Ask::AddOpen => {
            if let Some(fig) = app.figure.fig.clone() {
                app.figure.panels.add(fig);
            }
        }
        Ask::AddFiles => {
            let types = [figure::EXT, "csv", "txt", "tsv"];
            for p in rfd::FileDialog::new().add_filter("Figures and data", &types).pick_files().unwrap_or_default() {
                add_file(app, &p);
            }
        }
        Ask::PutBack(i) => {
            app.figure.panels.editing = None;
            if let (Some(fig), Some(p)) = (app.figure.fig.clone(), app.figure.panels.sheet.panels.get_mut(i)) {
                *p = fig;
            }
        }
        Ask::Up(i) => {
            app.figure.panels.editing = None;
            app.figure.panels.sheet.panels.swap(i, i - 1);
        }
        Ask::Remove(i) => {
            app.figure.panels.editing = None;
            app.figure.panels.sheet.panels.remove(i);
        }
        Ask::Edit(i) => {
            let fig = app.figure.panels.sheet.panels[i].clone();
            app.figure.set(fig, None);
            app.figure.panels.editing = Some(i);
            app.snack(format!("Panel {} is open as a figure; the page of panels takes it back when it is changed", letter(i)));
        }
        Ask::Copy => match copy(app) {
            Ok(()) => app.snack("Page copied as an image"),
            Err(e) => app.snack(format!("Error: {e}")),
        },
        Ask::Caption => match crate::ui::clipboard_text(curves::in_words(&app.figure.panels.sheet.caption())) {
            Ok(()) => app.snack("Caption copied"),
            Err(e) => app.snack(format!("Error: {e}")),
        },
        Ask::SavePage => {
            let name = app.figure.panels.path.as_ref().and_then(|p| p.file_name()).map_or_else(|| name(app, SHEET_EXT), |n| n.to_string_lossy().to_string());
            if let Some(p) = rfd::FileDialog::new().set_file_name(name).add_filter("HUSBB page", &[SHEET_EXT]).save_file() {
                save_page(app, &p);
            }
        }
        Ask::OpenPage => {
            if let Some(p) = rfd::FileDialog::new().add_filter("HUSBB page", &[SHEET_EXT]).pick_file() {
                open_page(app, &p);
            }
        }
        Ask::Before => {
            let p = &mut app.figure.panels;
            if let Some((sheet, path)) = p.before.take() {
                let now = (std::mem::replace(&mut p.sheet, sheet), std::mem::replace(&mut p.path, path));
                (p.before, p.editing) = (Some(now), None);
            }
        }
        Ask::Save(ext) => {
            let mut dialog = rfd::FileDialog::new().set_file_name(name(app, ext)).add_filter(ext.to_uppercase(), &[ext]);
            if let Some(dir) = &app.prefs.export_dir {
                dialog = dialog.set_directory(dir);
            }
            if let Some(p) = dialog.save_file() {
                let r = write(app, &p);
                report(app, r, &p);
            }
        }
    }
    app.figure.panels.drawn = None;
}

/// A file's figure as a further panel.
fn add_file(app: &mut HusbbApp, path: &Path) {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    match read_figure(app, path) {
        Ok((fig, _)) => {
            if !app.figure.panels.add(fig) {
                app.snack(format!("Error: a page holds up to {MOST} panels"));
            }
        }
        Err(e) => app.snack(format!("Error: {name}: {e}")),
    }
}

/// For screenshots: "this" puts the open figure on the page, "open" opens the window, a file goes
/// on the page; "to=PATH" writes it.
pub fn auto(app: &mut HusbbApp, v: &str) {
    match v.split_once('=') {
        Some(("to", p)) => {
            if let Err(e) = write(app, Path::new(p)) {
                app.snack(format!("Error: {e}"));
            }
        }
        Some(("save", p)) => save_page(app, Path::new(p)),
        Some(("load", p)) => open_page(app, Path::new(p)),
        Some(("cols", n)) => {
            app.figure.panels.sheet.cols = n.parse().unwrap_or(2);
            app.figure.panels.drawn = None;
        }
        _ if v == "this" => add_open_figure(app),
        _ if v == "open" => open(app),
        _ => add_file(app, Path::new(v)),
    }
}
