//! Updates from inside the window: asks GitHub at the start, says in the status bar when there is a
//! newer version, and fetches and installs it from Settings, About. The work is in [`husbb::update`].

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::{self, Color32, CornerRadius, Layout, RichText, Sense, Ui, ViewportCommand, vec2};
use husbb::update::{self, Kind, Release, Version};

use super::icons::Icon;
use super::settings::Section;
use super::{APP_NAME, HusbbApp, theme, widgets};

#[derive(Clone, Default)]
enum State {
    #[default]
    NotAsked,
    Asking,
    /// This is the newest, as of this time.
    Newest(String),
    Newer(Release),
    Fetching(Release),
    Ready(Release, PathBuf),
    /// The new version takes over once this one has ended.
    Handing,
    /// What went wrong, and the release it was about.
    Failed(String, Option<Release>),
}

#[derive(Default)]
pub struct Updates {
    state: Arc<Mutex<State>>,
    so_far: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
}

impl Updates {
    fn state(&self) -> State {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set(&self, s: State) {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = s;
    }

    /// Does `work` beside the window; its result is the next state.
    fn beside(&self, ctx: &egui::Context, now: State, work: impl FnOnce() -> State + Send + 'static) {
        self.set(now);
        let (state, ctx) = (self.state.clone(), ctx.clone());
        let started = std::thread::Builder::new().name("update".into()).spawn(move || {
            let next = work();
            *state.lock().unwrap_or_else(PoisonError::into_inner) = next;
            ctx.request_repaint();
        });
        if let Err(e) = started {
            self.set(State::Failed(e.to_string(), None));
        }
    }

    /// Asks which version is the latest. `quietly`: without a connection nothing is said.
    pub fn ask(&self, ctx: &egui::Context, quietly: bool) {
        self.beside(ctx, State::Asking, move || match update::latest() {
            Ok(r) if r.version > Version::own() => State::Newer(r),
            Ok(_) => State::Newest(chrono::Local::now().format("%H:%M").to_string()),
            Err(e) => {
                log::info!("looking for a new version: {e}");
                if quietly { State::NotAsked } else { State::Failed(e, None) }
            }
        });
    }

    fn fetch(&self, ctx: &egui::Context, r: Release) {
        let Some(asset) = r.asset(kind()).cloned() else { return };
        let Some(dir) = eframe::storage_dir(APP_NAME).map(|d| d.join("updates")) else {
            return self.set(State::Failed("There is no folder to save the update in".into(), Some(r)));
        };
        self.so_far.store(0, Ordering::Relaxed);
        self.cancel.store(false, Ordering::Relaxed);
        let (so_far, cancel, c) = (self.so_far.clone(), self.cancel.clone(), ctx.clone());
        self.beside(ctx, State::Fetching(r.clone()), move || {
            let progress = |n| {
                so_far.store(n, Ordering::Relaxed);
                c.request_repaint();
            };
            match update::download(&asset, &dir, &cancel, progress) {
                Ok(file) => State::Ready(r, file),
                Err(_) if cancel.load(Ordering::Relaxed) => State::Newer(r),
                Err(e) => State::Failed(e, Some(r)),
            }
        });
    }

    /// The newer version, when one is known.
    fn newer(&self) -> Option<Version> {
        match self.state() {
            State::Newer(r) | State::Fetching(r) | State::Ready(r, _) | State::Failed(_, Some(r)) => Some(r.version),
            _ => None,
        }
    }
}

fn kind() -> Kind {
    std::env::current_exe().map_or(Kind::Portable, |e| Kind::of(&e))
}

/// The files of the releases are for Windows.
fn can_install() -> bool {
    cfg!(windows) || cfg!(debug_assertions)
}

/// At the start, when Settings say so.
pub fn at_start(app: &HusbbApp, ctx: &egui::Context) {
    if app.prefs.look_for_updates && !app.ephemeral {
        app.updates.ask(ctx, true);
    }
}

/// In the status bar: the version, or that there is a newer one.
pub fn in_status_bar(app: &mut HusbbApp, ui: &mut Ui, muted: Color32) {
    let t = theme::p();
    let own = env!("CARGO_PKG_VERSION");
    let (text, ink, tip) = match app.updates.newer() {
        Some(v) => (format!("v{own}, {v} is available"), if theme::is_floating() { t.ink } else { t.accent_ink }, "See what is new and update"),
        None => (format!("v{own}"), muted, "About HUSBB and its versions"),
    };
    let label = egui::Label::new(RichText::new(text).font(theme::mono(11.0)).color(ink)).selectable(false).sense(Sense::click());
    if ui.add(label).on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        app.open_settings(Section::About);
    }
}

fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

fn page_button(ui: &mut Ui, label: &str, page: &str) {
    if widgets::button(ui, Some(Icon::Github), label).on_hover_text(page).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(page));
    }
}

fn line(ui: &mut Ui, text: impl Into<String>, ink: Color32) {
    ui.add(egui::Label::new(RichText::new(text).size(13.0).color(ink)).wrap());
}

/// What is new, in a frame that scrolls when it is long.
fn news(ui: &mut Ui, r: &Release) {
    let t = theme::p();
    if r.notes.is_empty() {
        return;
    }
    egui::Frame::new().fill(t.field).stroke(egui::Stroke::new(1.0, t.line)).corner_radius(CornerRadius::same(t.r_field)).inner_margin(12.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical().id_salt("update_news").max_height(170.0).auto_shrink([false, true]).show(ui, |ui| {
            for l in r.notes.lines() {
                match l.strip_prefix("\u{2022} ") {
                    // (the lines of an item under each other, beside its point)
                    Some(item) => {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            ui.label(RichText::new("\u{2022}").size(12.5).color(t.muted));
                            ui.add(egui::Label::new(RichText::new(item).size(12.5).color(t.field_ink)).wrap());
                        });
                    }
                    None => {
                        ui.add_space(2.0);
                        ui.add(egui::Label::new(RichText::new(l).font(egui::FontId::new(12.5, theme::semibold())).color(t.field_ink)).wrap());
                    }
                }
            }
        });
    });
}

/// The part of Settings, About.
pub fn group(app: &mut HusbbApp, ui: &mut Ui) {
    let t = theme::p();
    let ctx = ui.ctx().clone();
    let state = app.updates.state();
    let named = |r: &Release| {
        if r.date.is_empty() { format!("{APP_NAME} {} is available", r.version) } else { format!("{APP_NAME} {} is available, from {}", r.version, r.date) }
    };
    match &state {
        State::NotAsked | State::Newest(_) | State::Asking => {
            ui.horizontal(|ui| {
                let asking = matches!(state, State::Asking);
                if widgets::button_ex(ui, Some(Icon::Update), "Look for a new version", !asking, false).clicked() {
                    app.updates.ask(&ctx, false);
                }
                match &state {
                    State::Asking => line(ui, "Asking GitHub...", t.muted),
                    State::Newest(at) => line(ui, format!("This is the newest version (asked at {at})"), t.muted),
                    _ => {}
                }
            });
        }
        State::Newer(r) => {
            line(ui, named(r), t.ink);
            news(ui, r);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                match r.asset(kind()).filter(|_| can_install()) {
                    Some(a) => {
                        if widgets::primary(ui, Some(Icon::Update), "Download the update", true).on_hover_text(format!("{}, {}", a.name, mb(a.size))).clicked() {
                            app.updates.fetch(&ctx, r.clone());
                        }
                    }
                    None => widgets::caption(ui, "It has no file to update this copy with; see its page."),
                }
                page_button(ui, "Its page", &r.page);
            });
        }
        State::Fetching(r) => {
            let all = r.asset(kind()).map_or(1, |a| a.size);
            let n = app.updates.so_far.load(Ordering::Relaxed).min(all);
            line(ui, format!("Downloading {APP_NAME} {}: {} of {}", r.version, mb(n), mb(all)), t.ink);
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width().min(420.0), 6.0), Sense::hover());
            ui.painter().rect_filled(bar, CornerRadius::same(3), t.selected);
            let mut done = bar;
            done.set_width(bar.width() * (n as f32 / all as f32));
            ui.painter().rect_filled(done, CornerRadius::same(3), t.accent);
            if widgets::button(ui, None, "Cancel").clicked() {
                app.updates.cancel.store(true, Ordering::Relaxed);
            }
        }
        State::Ready(r, file) => {
            line(ui, format!("{APP_NAME} {} is downloaded and checked", r.version), t.ink);
            let recording = app.stream.is_some() || app.wave_rec.is_some() || app.log.is_some();
            widgets::caption(
                ui,
                match (recording, kind()) {
                    (true, _) => "A recording is running: stop it first.",
                    (_, Kind::Installed) => "HUSBB closes, Windows asks whether it may install, then the new version starts. Your settings stay.",
                    (_, Kind::Portable) => "HUSBB closes and the new version starts. Your settings stay, and so does the old exe, beside the new one.",
                },
            );
            ui.horizontal(|ui| {
                if widgets::primary(ui, Some(Icon::Update), "Close and update", !recording).clicked() {
                    let done = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| update::install(kind(), file, &exe, r.version));
                    app.updates.set(match done {
                        Ok(()) => {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                            State::Handing
                        }
                        Err(e) => State::Failed(e, Some(r.clone())),
                    });
                }
                page_button(ui, "Its page", &r.page);
            });
        }
        State::Handing => line(ui, "Updating...", t.muted),
        State::Failed(e, about) => {
            line(ui, format!("Error: {e}"), t.stop);
            ui.horizontal(|ui| {
                if widgets::button(ui, Some(Icon::Update), "Try again").clicked() {
                    match about {
                        Some(r) => app.updates.fetch(&ctx, r.clone()),
                        None => app.updates.ask(&ctx, false),
                    }
                }
                page_button(ui, "All versions", about.as_ref().map_or(update::PAGE, |r| r.page.as_str()));
            });
        }
    }
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        widgets::toggle(ui, &mut app.prefs.look_for_updates);
        ui.add_space(4.0);
        ui.with_layout(Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new("Look for a new version at the start").size(13.0).color(t.ink));
            ui.label(RichText::new("Asks github.com; nothing is downloaded or installed without you").size(11.5).color(t.muted));
        });
    });
}
