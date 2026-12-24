//! What the screen shows while there is no record yet: how far the connection to the DSO2D15
//! got (VISA driver, the scope on USB, the session), what to try when it gets no further, and a
//! way to work without it (the demo, a saved session). Also the tips shown on the first run.

use std::time::Duration;

use eframe::egui::{self, Align, Color32, FontId, Layout, Rect, RichText, Stroke, Ui, UiBuilder, pos2, vec2};

use husbb::acquire::{Shared, Status};
use husbb::scope;

use super::icons::Icon;
use super::{HusbbApp, MODEL, screen, session_file, theme, widgets};

/// Where a step of the connection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Done,
    Busy,
    Failed,
    Todo,
}

#[derive(Debug, Clone)]
struct Step {
    mark: Mark,
    title: String,
    detail: String,
    /// Names shown in monospace under the detail (VISA resources, an error).
    names: Vec<String>,
}

impl Step {
    fn new(mark: Mark, title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self { mark, title: title.into(), detail: detail.into(), names: Vec::new() }
    }

    fn names(mut self, names: impl IntoIterator<Item = String>) -> Self {
        self.names.extend(names);
        self
    }
}

/// The page for one state of the connection.
#[derive(Debug, Clone)]
struct Guide {
    title: String,
    lead: String,
    steps: Vec<Step>,
    tips_title: &'static str,
    tips: Vec<String>,
    /// Offer the VISA download page.
    get_visa: bool,
    /// Offer to switch the live link on.
    link_on: bool,
}

const VISA: &str = "VISA driver";
const LINK: &str = "Connection";
/// At most this many instruments are listed by name.
const LIST_MAX: usize = 4;
/// The widest the page gets.
const PAGE_W: f32 = 640.0;

fn on_usb() -> String {
    format!("{MODEL} on USB")
}

fn plural(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// Tips for a scope that does not show up on USB.
fn usb_tips() -> Vec<String> {
    let mut v = vec![
        "Use the USB port on the back of the scope; the one on the front is for USB sticks.".to_string(),
        "On a laptop with only USB 3 ports, put a USB 2.0 hub between the laptop and the scope.".to_string(),
    ];
    if cfg!(windows) {
        v.push(
            "Device Manager should list the scope under USB Test and Measurement Devices. Under Other devices, with a warning sign: install the VISA driver again."
                .to_string(),
        );
    } else {
        v.push("lsusb should list 049f:505e, and your user needs access to it (a udev rule for that id).".to_string());
    }
    v.push("Only one program can use the scope at a time: close Hantek's software or another HUSBB.".to_string());
    v
}

fn guide(status: &Status, visa: Option<&str>, seen: &[String], last_error: Option<&str>) -> Guide {
    let visa_ok = || Step::new(Mark::Done, VISA, visa.unwrap_or("loaded"));
    let scopes: Vec<String> = seen.iter().filter(|r| scope::is_dso(r)).cloned().collect();
    let others: Vec<&String> = seen.iter().filter(|r| !scope::is_dso(r)).collect();
    let blank = |title: String, lead: String| Guide { title, lead, steps: Vec::new(), tips_title: "", tips: Vec::new(), get_visa: false, link_on: false };
    match status {
        Status::NoVisa(e) => {
            let mut tips = vec![
                "Keysight IO Libraries Suite is free; its installer is also on Hantek's CD (Driver/IOLibSuite_*.exe).".to_string(),
                "R&S VISA works as well.".to_string(),
                "HUSBB looks for the driver again every 5 seconds: no restart needed once it is installed.".to_string(),
            ];
            if !cfg!(windows) {
                tips.push("If the library is somewhere unusual, start HUSBB with HUSBB_VISA set to its path.".to_string());
            }
            Guide {
                title: "Install a VISA driver".into(),
                lead: format!(
                    "HUSBB talks to the {MODEL} through VISA, the standard driver for test instruments - Hantek's own software uses it too. None was found on this computer."
                ),
                steps: vec![Step::new(Mark::Failed, VISA, "not found").names([e.clone()]), Step::new(Mark::Todo, on_usb(), ""), Step::new(Mark::Todo, LINK, "")],
                tips_title: "Install one",
                tips,
                get_visa: true,
                link_on: false,
            }
        }
        Status::Starting | Status::Searching => {
            let visa_step = if visa.is_some() { visa_ok() } else { Step::new(Mark::Busy, VISA, "loading") };
            let usb = if others.is_empty() {
                Step::new(Mark::Busy, on_usb(), "searching - no USB instrument found yet")
            } else {
                Step::new(Mark::Busy, on_usb(), format!("searching - VISA lists {}, none is a {MODEL}:", plural(others.len(), "USB instrument"))).names(listed(&others))
            };
            Guide {
                title: format!("Connect the {MODEL}"),
                lead: "Connect the scope's rear USB port to this computer and switch the scope on. HUSBB looks for it every second and connects by itself.".into(),
                steps: vec![visa_step, usb, Step::new(Mark::Todo, LINK, "")],
                tips_title: "If it does not show up",
                tips: usb_tips(),
                get_visa: false,
                link_on: false,
            }
        }
        Status::Connecting => Guide {
            title: format!("Opening the {MODEL}"),
            lead: "The scope is on USB; HUSBB is opening a session with it.".into(),
            steps: vec![
                visa_ok(),
                Step::new(Mark::Done, on_usb(), "found").names(scopes.into_iter().take(1)),
                Step::new(Mark::Busy, LINK, if last_error.is_some() { "opening - the last try failed:" } else { "opening" }).names(last_error.map(str::to_string)),
            ],
            tips_title: "If it stays here",
            tips: vec![
                "Only one program can use the scope at a time: close Hantek's software or another HUSBB.".into(),
                "Switch the scope off and on, or plug the cable in again.".into(),
            ],
            get_visa: false,
            link_on: false,
        },
        Status::Connected { idn, resource } => {
            let mut g = blank("Reading the first record".into(), idn_text(idn));
            g.steps = vec![
                visa_ok(),
                Step::new(Mark::Done, on_usb(), "found").names([resource.clone()]),
                Step::new(Mark::Busy, LINK, "connected - waiting for the first record"),
            ];
            g
        }
        Status::Lost(reason) => Guide {
            title: format!("The {MODEL} was disconnected"),
            lead: "HUSBB connects again by itself as soon as the scope is back on USB.".into(),
            steps: vec![visa_ok(), Step::new(Mark::Failed, on_usb(), "lost").names([reason.clone()]), Step::new(Mark::Todo, LINK, "waiting for the scope")],
            tips_title: "If it keeps disconnecting",
            tips: vec![
                "On a laptop with only USB 3 ports, put a USB 2.0 hub between the laptop and the scope - it ended the drop-outs on the bench HUSBB was made on.".into(),
                "Try another cable, and a port on the computer itself rather than on a monitor or a dock.".into(),
                "Windows: switch off USB selective suspend in the power options.".into(),
            ],
            get_visa: false,
            link_on: false,
        },
        Status::Manual { .. } => {
            let mut g = blank("Live link off".into(), format!("Nothing is sent to the {MODEL}, so its own keys work. Switch the link on to read it again."));
            g.link_on = true;
            g
        }
        Status::Demo => blank("Starting the demo".into(), format!("A simulated {MODEL}; nothing is sent over USB.")),
    }
}

/// "HANTEK,DSO2D15,CN...,3.0.1(...)" as "HANTEK DSO2D15, firmware 3.0.1(...)".
fn idn_text(idn: &str) -> String {
    let f: Vec<&str> = idn.split(',').map(str::trim).collect();
    match f.as_slice() {
        [maker, model, _, fw, ..] => format!("{maker} {model}, firmware {fw}"),
        _ => idn.trim().to_string(),
    }
}

fn listed(names: &[&String]) -> Vec<String> {
    let mut v: Vec<String> = names.iter().take(LIST_MAX).map(|s| s.to_string()).collect();
    if names.len() > LIST_MAX {
        v.push(format!("and {} more", names.len() - LIST_MAX));
    }
    v
}

/// Paints the page over an empty screen; returns the screen's rectangle.
pub fn show(app: &mut HusbbApp, ui: &mut Ui, shared: &Shared) -> Rect {
    let (outer, _) = screen::paint_idle(ui);
    let g = guide(&shared.status, shared.visa.as_deref(), &shared.seen, shared.last_error.as_deref());
    let w = (outer.width() - 40.0).min(PAGE_W);
    if w < 260.0 || outer.height() < 140.0 {
        return outer;
    }
    // centred on the tallest it has been: the steps come and go while the scope is looked for, and
    // the page must not move with them; it scrolls when the screen is short
    let id = egui::Id::unique("husbb_connect_page");
    let last_h: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(380.0);
    let max_h = outer.height() - 32.0;
    let top = (outer.center().y - last_h.min(max_h) / 2.0).max(outer.top() + 16.0);
    let rect = Rect::from_min_size(pos2(outer.center().x - w / 2.0, top), vec2(w, max_h));
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)));
    let frame = theme::dialog(20);
    let resp = frame.show(&mut child, |ui| {
        ui.set_width(w - 40.0);
        page(app, ui, &g, max_h - 40.0);
    });
    let h = resp.response.rect.height();
    if h > last_h + 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(id, h));
        ui.ctx().request_discard("the page's height");
    }
    if g.steps.iter().any(|s| s.mark == Mark::Busy) {
        ui.ctx().request_repaint_after(Duration::from_millis(70));
    }
    outer
}

/// The page: title and lead, the steps and tips (scrolling when the screen is short), and the
/// actions, which always stay in view.
fn page(app: &mut HusbbApp, ui: &mut Ui, g: &Guide, max_h: f32) {
    let t = theme::p();
    let top = ui.cursor().min.y;
    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
    ui.label(RichText::new(&g.title).font(FontId::new(18.0, theme::semibold())).color(t.ink));
    ui.add(egui::Label::new(RichText::new(&g.lead).size(12.5).color(t.muted)).wrap());
    if !g.steps.is_empty() || !g.tips.is_empty() {
        // the buttons, and the recent sessions under them
        let actions_h = if app.prefs.recent.is_empty() { 52.0 } else { 80.0 };
        let room = (max_h - (ui.cursor().min.y - top) - actions_h).max(60.0);
        egui::ScrollArea::vertical().max_height(room).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if !g.steps.is_empty() {
                ui.add_space(6.0);
                for (i, s) in g.steps.iter().enumerate() {
                    step_row(ui, s, i + 1 == g.steps.len());
                }
            }
            if !g.tips.is_empty() {
                ui.add_space(4.0);
                ui.label(widgets::small_label(g.tips_title));
                for tip in &g.tips {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new("•").size(12.5).color(t.faint));
                        ui.add(egui::Label::new(RichText::new(tip).size(12.5).color(t.ink)).wrap());
                    });
                }
            }
        });
    }
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        let ctx = ui.ctx().clone();
        if g.get_visa && widgets::primary(ui, Some(Icon::Export), "Keysight IO Libraries", true).on_hover_text("Opens the download page in the browser").clicked() {
            ctx.open_url(egui::OpenUrl::new_tab("https://www.keysight.com/find/iosuite"));
        }
        if g.link_on && widgets::primary(ui, Some(Icon::Link), "Switch the link on", true).clicked() {
            app.acq.set_link(true);
            app.snack("Live link on");
        }
        if !app.acq.is_demo()
            && widgets::button(ui, Some(Icon::Play), "Try the demo").on_hover_text(format!("A simulated {MODEL} with its generator; nothing is sent over USB")).clicked()
        {
            app.set_demo(&ctx, true);
        }
        if widgets::button(ui, Some(Icon::Folder), "Open a session...").on_hover_text("Records saved earlier, to browse, measure and export without the scope").clicked()
        {
            session_file::open_dialog(app);
        }
        if widgets::button(ui, Some(Icon::Help), "Keys and mouse").on_hover_text("F1").clicked() {
            app.help_open = true;
        }
    });
    recent_sessions(app, ui);
}

/// The sessions opened or saved lately, one click each.
fn recent_sessions(app: &mut HusbbApp, ui: &mut Ui) {
    let t = theme::p();
    let sessions: Vec<std::path::PathBuf> =
        app.prefs.recent.iter().filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(husbb::session::EXTENSION))).take(3).cloned().collect();
    if sessions.is_empty() || app.session_job.is_some() {
        return;
    }
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.label(widgets::small_label("Recent sessions"));
        for path in sessions {
            let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
            let link = ui.add(egui::Label::new(RichText::new(name).size(12.0).color(t.info).underline()).sense(egui::Sense::click()));
            if link.on_hover_text(path.display().to_string()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                if path.exists() {
                    session_file::open(app, path);
                } else {
                    app.prefs.recent.retain(|p| p != &path);
                    app.snack(format!("Error: {} is no longer there", path.display()));
                }
            }
        }
    });
}

/// One step: a mark on a rail, the title, what happened, and names in monospace.
fn step_row(ui: &mut Ui, s: &Step, last: bool) {
    let t = theme::p();
    let (color, title_color) = match s.mark {
        Mark::Done => (t.run, t.ink),
        Mark::Busy => (t.warn, t.ink),
        Mark::Failed => (t.stop, t.ink),
        Mark::Todo => (t.faint, t.muted),
    };
    let top = ui.cursor().min;
    let r = ui
        .horizontal_top(|ui| {
            ui.add_space(26.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(&s.title).font(FontId::new(13.5, theme::medium())).color(title_color));
                if !s.detail.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&s.detail).size(12.0).color(t.muted)).wrap());
                }
                for n in &s.names {
                    ui.add(egui::Label::new(RichText::new(n).font(theme::mono(11.5)).color(t.faint)).wrap());
                }
                ui.add_space(if last { 0.0 } else { 6.0 });
            });
        })
        .response
        .rect;
    let p = ui.painter();
    let c = pos2(top.x + 9.0, top.y + 9.0);
    if !last {
        p.line_segment([pos2(c.x, c.y + 11.0), pos2(c.x, r.bottom() + 6.0)], Stroke::new(1.0, t.line_strong));
    }
    mark(p, ui.ctx(), c, s.mark, color);
}

fn mark(p: &egui::Painter, ctx: &egui::Context, c: egui::Pos2, m: Mark, color: Color32) {
    let t = theme::p();
    match m {
        Mark::Done => {
            p.circle_filled(c, 8.0, color);
            let k = t.screen;
            p.line_segment([c + vec2(-3.6, 0.2), c + vec2(-1.0, 2.8)], Stroke::new(1.8, k));
            p.line_segment([c + vec2(-1.0, 2.8), c + vec2(3.8, -2.6)], Stroke::new(1.8, k));
        }
        Mark::Failed => {
            p.circle_filled(c, 8.0, color);
            let k = t.screen;
            p.line_segment([c + vec2(-3.0, -3.0), c + vec2(3.0, 3.0)], Stroke::new(1.8, k));
            p.line_segment([c + vec2(3.0, -3.0), c + vec2(-3.0, 3.0)], Stroke::new(1.8, k));
        }
        Mark::Busy => {
            // a dot that breathes
            let phase = (ctx.input(|i| i.time) * 2.4).sin() as f32 * 0.5 + 0.5;
            p.circle_stroke(c, 7.5, Stroke::new(1.5, color));
            p.circle_filled(c, 2.5 + 2.5 * phase, theme::mix(color, t.surface, 0.35 * (1.0 - phase)));
        }
        Mark::Todo => {
            p.circle_stroke(c, 7.5, Stroke::new(1.2, color));
        }
    }
}

/// What the screen does not show by itself: keys and pointer actions, for the first-run tips.
const TIPS: &[(&str, &str)] = &[
    ("Drag 1 2 M", "move a trace; drag T for the trigger level, ▼ for the trigger point"),
    ("Right-click", "measure the trace under the pointer, cursors, hold, copy"),
    ("Figure view", "this screen as an image for a report: title, notes, cursors; PNG, SVG or PDF"),
    ("Drag", "mark a part of the screen: into a figure, larger, measured, or as CSV"),
    ("Wheel", "zoom; Esc shows the whole record again"),
    ("Ctrl+K", "find any command by its name"),
    ("Space S H", "run/stop, single, hold - then ← → step through the history"),
];

/// A card over the corner of the scope screen, shown until it is closed once.
pub fn first_run_tips(app: &mut HusbbApp, ctx: &egui::Context, screen: Rect) {
    // (a window too small for it goes without, rather than have it over the toolbar)
    if screen.width() < 460.0 || screen.height() < 324.0 {
        return;
    }
    let edge = if screen.height() < 380.0 { 8.0 } else { 58.0 };
    let t = theme::p();
    let mut close = false;
    egui::Area::new(egui::Id::unique("husbb_first_run_tips"))
        .order(egui::Order::Middle)
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(screen.right_bottom() - vec2(58.0, edge))
        .show(ctx, |ui| {
            theme::dialog(16).show(ui, |ui| {
                ui.set_width(340.0);
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Getting started").font(FontId::new(14.0, theme::semibold())).color(t.ink));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(ui, Icon::Close, "Close the tips", 22.0).clicked() {
                            close = true;
                        }
                    });
                });
                let wide = |s: &str| ui.painter().layout_no_wrap(s.to_string(), theme::mono(11.5), t.ink).size().x;
                let keys_w = TIPS.iter().map(|(keys, _)| wide(keys)).fold(0.0, f32::max).ceil() + 6.0;
                for (keys, what) in TIPS {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(vec2(keys_w, 16.0), Layout::left_to_right(Align::Min), |ui| {
                            ui.set_min_width(keys_w);
                            ui.label(RichText::new(*keys).font(theme::mono(11.5)).color(t.ink));
                        });
                        ui.add(egui::Label::new(RichText::new(*what).size(12.0).color(t.muted)).wrap());
                    });
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if widgets::primary(ui, None, "Got it", true).clicked() {
                        close = true;
                    }
                    if widgets::button(ui, Some(Icon::Help), "All keys and mouse actions").on_hover_text("F1").clicked() {
                        app.help_open = true;
                        close = true;
                    }
                });
            });
        });
    if close {
        app.prefs.tips_seen = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCOPE: &str = "USB0::0x049F::0x505E::CN2449029001234::INSTR";
    const OTHER: &str = "USB0::0x2A8D::0x1766::MY59001234::INSTR";

    #[test]
    fn no_visa_fails_the_first_step_and_offers_the_driver() {
        let g = guide(&Status::NoVisa("visa64.dll: not found".into()), None, &[], None);
        assert_eq!(g.steps.iter().map(|s| s.mark).collect::<Vec<_>>(), [Mark::Failed, Mark::Todo, Mark::Todo]);
        assert_eq!(g.steps[0].names, ["visa64.dll: not found"]);
        assert!(g.get_visa && !g.link_on);
    }

    #[test]
    fn searching_lists_the_instruments_that_are_not_the_scope() {
        let seen = [OTHER.to_string()];
        let g = guide(&Status::Searching, Some("visa64.dll"), &seen, None);
        assert_eq!(g.steps[0].mark, Mark::Done);
        assert_eq!(g.steps[0].detail, "visa64.dll");
        assert_eq!(g.steps[1].mark, Mark::Busy);
        assert!(g.steps[1].detail.contains("1 USB instrument,"), "{}", g.steps[1].detail);
        assert_eq!(g.steps[1].names, [OTHER]);
        let many: Vec<String> = (0..6).map(|i| format!("USB0::0x1AB1::0x04CE::DS1ZA{i}::INSTR")).collect();
        let g = guide(&Status::Searching, Some("visa64.dll"), &many, None);
        assert_eq!(g.steps[1].names.len(), LIST_MAX + 1);
        assert_eq!(g.steps[1].names.last().map(String::as_str), Some("and 2 more"));
    }

    #[test]
    fn opening_shows_the_scope_found_and_the_last_error() {
        let seen = [OTHER.to_string(), SCOPE.to_string()];
        let g = guide(&Status::Connecting, Some("visa64.dll"), &seen, Some("VISA error: resource locked"));
        assert_eq!(g.steps[1].names, [SCOPE]);
        assert_eq!(g.steps[2].mark, Mark::Busy);
        assert_eq!(g.steps[2].names, ["VISA error: resource locked"]);
    }

    #[test]
    fn link_off_offers_to_switch_it_on() {
        let g = guide(&Status::Manual { since: std::time::Instant::now() }, Some("visa64.dll"), &[], None);
        assert!(g.link_on && g.steps.is_empty());
    }

    #[test]
    fn idn_reads_as_maker_model_and_firmware() {
        assert_eq!(idn_text("HANTEK,DSO2D15,CN2449029001234,3.0.1(250418.00)"), "HANTEK DSO2D15, firmware 3.0.1(250418.00)");
        assert_eq!(idn_text("something else"), "something else");
    }
}
