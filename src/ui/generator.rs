//! The generator (DDS) of the DSO2D15: the dock tab with its settings, and the wave editor for
//! the four arbitrary slots (ARB1..ARB4).

use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use husbb::acquire::{Command, Shared};
use husbb::awg::{self, POINTS, Shape as WaveShape};
use husbb::props::{DDS_TYPES, Prop, Value};

use super::analysis::{Derived, Source};
use super::controls::{self, current_word, reply_on};
use super::icons::Icon;
use super::{HusbbApp, ViewMode, theme, widgets};

pub struct WaveEditor {
    pub points: Vec<f64>,
    pub shape: WaveShape,
    pub cycles: f64,
    pub param: f64,
    pub formula: String,
    pub error: Option<String>,
    pub slot: u8,
    pub name: String,
    undo: Vec<Vec<f64>>,
    last_draw: Option<(usize, f64)>,
    /// Slot waiting for the user to confirm the upload.
    pub confirm: Option<u8>,
}

impl Default for WaveEditor {
    fn default() -> Self {
        Self {
            points: awg::generate(WaveShape::Sine, 1.0, 0.5, 1),
            shape: WaveShape::Sine,
            cycles: 1.0,
            param: 0.5,
            formula: "sin(2*pi*x) + 0.25*sin(6*pi*x)".into(),
            error: None,
            slot: 1,
            name: "Sine".into(),
            undo: Vec::new(),
            last_draw: None,
            confirm: None,
        }
    }
}

impl WaveEditor {
    fn push_undo(&mut self) {
        self.undo.push(self.points.clone());
        if self.undo.len() > 30 {
            self.undo.remove(0);
        }
    }

    fn set(&mut self, points: Vec<f64>, name: impl Into<String>) {
        self.push_undo();
        self.points = awg::resample(&points);
        self.name = name.into();
        self.error = None;
    }
}

// --- dock tab --------------------------------------------------------------------------------

pub fn dock_tab(app: &mut HusbbApp, ui: &mut Ui, shared: &Shared, ready: bool) {
    let props = &shared.props;
    let acq = &app.acq;
    if !ready {
        ui.add_space(6.0);
        widgets::caption(ui, "Connect the DSO2D15 (or start the demo) to use its generator.");
    }
    let output = reply_on(props.get(&Prop::DdsOutput));
    widgets::section(
        ui,
        "gen_out",
        "Output",
        Some(match output {
            Some(true) => "ON",
            Some(false) => "off",
            None => "--",
        }),
        true,
        |ui| {
            widgets::row(ui, "Output", |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 20.0), Sense::hover());
                widgets::led(ui.painter(), r.center(), if output == Some(true) { theme::p().run } else { theme::p().faint }, 3.5);
                controls::prop_control(ui, Prop::DdsOutput, props, acq, ready);
            });
            widgets::caption(ui, "Switches the generator output of the DSO2D15. Check what is connected to it before turning it on.");
        },
    );

    let ty = current_word(Prop::DdsType, props).unwrap_or("SINE");
    widgets::section(ui, "gen_wave", "Waveform", Some(&controls::word_label(ty)), true, |ui| {
        ui.add_enabled_ui(ready, |ui| {
            let mut sel = ty;
            let std_types: Vec<(&'static str, String)> = DDS_TYPES[..6].iter().map(|w| (*w, controls::word_label(w))).collect();
            let items: Vec<(&'static str, widgets::Seg)> = std_types.iter().map(|(w, l)| (*w, widgets::Seg::Text(l.as_str()))).collect();
            widgets::segmented_with(ui, &mut sel, &items, None);
            let arb: Vec<(&'static str, widgets::Seg)> = DDS_TYPES[6..].iter().map(|w| (*w, widgets::Seg::Text(w))).collect();
            widgets::segmented_with(ui, &mut sel, &arb, None);
            if sel != ty {
                acq.send(Command::Set(Prop::DdsType, Value::Word(sel.to_string())));
            }
        });
        controls::prop_row(ui, "Frequency", Prop::DdsFreq, props, acq, ready);
        controls::prop_row(ui, "Amplitude", Prop::DdsAmp, props, acq, ready);
        controls::prop_row(ui, "Offset", Prop::DdsOffset, props, acq, ready);
        if matches!(ty, "SQUAre" | "RAMP") {
            controls::prop_row(ui, if ty == "RAMP" { "Symmetry" } else { "Duty" }, Prop::DdsDuty, props, acq, ready);
        }
        widgets::caption(ui, "Values are read back from the scope after every change. Amplitude is peak-to-peak.");
    });

    let mod_on = reply_on(props.get(&Prop::DdsModOn)) == Some(true);
    widgets::section(ui, "gen_mod", "Modulation", Some(if mod_on { "on" } else { "off" }), false, |ui| {
        controls::prop_row(ui, "Modulation", Prop::DdsModOn, props, acq, ready);
        controls::prop_row(ui, "Type", Prop::DdsModType, props, acq, ready && mod_on);
        controls::prop_row(ui, "Shape", Prop::DdsModWave, props, acq, ready && mod_on);
        controls::prop_row(ui, "Rate", Prop::DdsModFreq, props, acq, ready && mod_on);
        let fm = current_word(Prop::DdsModType, props) == Some("FM");
        controls::prop_row(ui, if fm { "Deviation" } else { "Depth" }, Prop::DdsModDepth, props, acq, ready && mod_on);
    });

    let burst_on = reply_on(props.get(&Prop::DdsBurstOn)) == Some(true);
    widgets::section(ui, "gen_burst", "Burst", Some(if burst_on { "on" } else { "off" }), false, |ui| {
        controls::prop_row(ui, "Burst", Prop::DdsBurstOn, props, acq, ready);
        controls::prop_row(ui, "Mode", Prop::DdsBurstType, props, acq, ready && burst_on);
        controls::prop_row(ui, "Cycles", Prop::DdsBurstCount, props, acq, ready && burst_on);
        controls::prop_row(ui, "Trigger", Prop::DdsBurstSource, props, acq, ready && burst_on);
        controls::prop_row(ui, "Slope", Prop::DdsBurstSlope, props, acq, ready && burst_on);
        controls::prop_row(ui, "Gate", Prop::DdsBurstGate, props, acq, ready && burst_on);
    });

    let name = app.editor.name.clone();
    widgets::section(ui, "gen_arb", "Arbitrary waveform", Some(&name), true, |ui| {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
        mini_plot(ui.painter(), r, &app.editor.points);
        ui.horizontal(|ui| {
            if widgets::button(ui, Some(Icon::Settings), "Open the wave editor").clicked() {
                app.prefs.view = ViewMode::Editor;
            }
        });
        upload_row(app, ui, ready);
    });
}

/// Slot choice and the upload button, with a confirmation step.
fn upload_row(app: &mut HusbbApp, ui: &mut Ui, ready: bool) {
    widgets::row(ui, "Slot", |ui| {
        widgets::segmented(ui, &mut app.editor.slot, &[(1, "ARB1"), (2, "ARB2"), (3, "ARB3"), (4, "ARB4")]);
    });
    let slot = app.editor.slot;
    match app.editor.confirm {
        Some(s) if s == slot => {
            widgets::caption(ui, format!("This replaces ARB{slot} on the DSO2D15 (it keeps it after power off) and selects it."));
            ui.horizontal(|ui| {
                if widgets::button_ex(ui, Some(Icon::Export), &format!("Load into ARB{slot}"), ready, true).clicked() {
                    app.acq.send(Command::UploadArb(slot, app.editor.points.clone()));
                    app.editor.confirm = None;
                    app.snack(format!("Loading the waveform into ARB{slot}..."));
                }
                if widgets::button(ui, None, "Cancel").clicked() {
                    app.editor.confirm = None;
                }
            });
        }
        _ => {
            if widgets::button_ex(ui, Some(Icon::Export), &format!("Load into ARB{slot} on the DSO2D15"), ready, false).clicked() {
                app.editor.confirm = Some(slot);
            }
        }
    }
}

fn mini_plot(p: &egui::Painter, r: Rect, v: &[f64]) {
    p.rect(r, CornerRadius::same(2), theme::p().screen, Stroke::new(1.0, theme::p().line), StrokeKind::Inside);
    p.line_segment([pos2(r.left(), r.center().y), pos2(r.right(), r.center().y)], Stroke::new(1.0, theme::p().grid));
    let n = v.len().max(2);
    let pts: Vec<Pos2> = v
        .iter()
        .enumerate()
        .step_by((n / 600).max(1))
        .map(|(i, &y)| pos2(r.left() + 3.0 + (r.width() - 6.0) * i as f32 / (n - 1) as f32, r.center().y - (r.height() / 2.0 - 4.0) * y as f32))
        .collect();
    p.line(pts, Stroke::new(1.2, theme::p().info));
}

// --- the editor view ---------------------------------------------------------------------------

pub fn editor_view(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>, ready: bool) -> Rect {
    let full = ui.max_rect();
    ui.painter().rect_filled(full, CornerRadius::ZERO, theme::p().bg);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink2(vec2(14.0, 10.0))));
    let ui = &mut child;
    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Wave editor").font(FontId::new(14.0, theme::semibold())));
        widgets::caption(ui, format!("{} points, one period of the generator output, values -1..1", POINTS));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::button(ui, Some(Icon::Close), "Close").clicked() {
                app.prefs.view = ViewMode::Time;
            }
        });
    });
    let ed = &mut app.editor;
    // shapes
    ui.horizontal_wrapped(|ui| {
        ui.label(widgets::small_label("Shape"));
        let items: Vec<(WaveShape, String)> = WaveShape::ALL.iter().map(|s| (*s, s.label().to_string())).collect();
        if widgets::combo(ui, "awg_shape", &mut ed.shape, 190.0, &items) {
            ed.param = ed.shape.parameter().map_or(0.5, |p| p.1);
        }
        ui.label(RichText::new("Cycles").size(12.5).color(theme::p().muted));
        if let Some(v) = controls::num_entry(ui, "awg_cycles", Some(ed.cycles), "", 60.0, true) {
            ed.cycles = v.clamp(0.01, 512.0);
        }
        if let Some((name, _)) = ed.shape.parameter() {
            ui.label(RichText::new(name).size(12.5).color(theme::p().muted));
            if let Some(v) = controls::num_entry(ui, "awg_param", Some(ed.param), "", 60.0, true) {
                ed.param = v;
            }
        }
        if widgets::button(ui, Some(Icon::Play), "Generate").clicked() {
            let v = awg::generate(ed.shape, ed.cycles, ed.param, 0x5eed);
            let name = format!("{} ×{}", ed.shape.label(), ed.cycles);
            ed.set(v, name);
        }
    });
    // formula
    ui.horizontal(|ui| {
        ui.label(widgets::small_label("Formula"));
        let resp =
            ui.add(egui::TextEdit::singleline(&mut ed.formula).desired_width(420.0).font(theme::mono(12.5)).hint_text("x runs 0..1, e.g. sin(2*pi*3*x) * exp(-2*x)"));
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if widgets::button(ui, None, "Apply").clicked() || enter {
            match awg::formula(&ed.formula) {
                Ok(v) => {
                    let name = format!("f(x) = {}", ed.formula);
                    ed.set(v, name);
                }
                Err(e) => ed.error = Some(e),
            }
        }
        if let Some(e) = &ed.error {
            ui.label(RichText::new(e).size(12.0).color(theme::p().stop));
        }
    });
    widgets::caption(
        ui,
        "Functions: sin cos tan atan2 exp ln log10 sqrt abs sign floor round min max pow hypot clamp; sinp(x) sq(x) tri(x) saw(x) with period 1; pi and e.",
    );
    // import, capture, edit
    ui.horizontal_wrapped(|ui| {
        if widgets::button(ui, Some(Icon::Folder), "Import...")
            .on_hover_text("CSV/TXT (one value per line, or time,value), .arb from the scope or WaveEditor, WAV")
            .clicked()
            && let Some(path) = rfd::FileDialog::new().add_filter("Waveforms", &["csv", "txt", "arb", "wav"]).pick_file()
        {
            let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            let r = match ext.as_str() {
                "arb" => awg::load_arb(&path),
                "wav" => awg::load_wav(&path),
                _ => awg::load_text(&path),
            };
            match r {
                Ok(v) => ed.set(v, path.file_name().map_or("file".into(), |n| n.to_string_lossy().to_string())),
                Err(e) => ed.error = Some(format!("{}: {e}", path.display())),
            }
        }
        for src in Source::ALL {
            let t = d.and_then(|d| d.trace(src));
            if ui.add_enabled(t.is_some(), egui::Button::new(format!("Use {}", src.label()))).on_hover_text("The record on screen, fitted to -1..1").clicked()
                && let Some(t) = t
            {
                let mut v: Vec<f64> = t.volts.iter().map(|x| if x.is_finite() { *x } else { 0.0 }).collect();
                awg::fit(&mut v);
                ed.set(v, format!("{} record", src.label()));
            }
        }
        widgets::divider(ui, 20.0);
        if ui.button("Invert").clicked() {
            let v: Vec<f64> = ed.points.iter().map(|x| -x).collect();
            ed.set(v, ed.name.clone());
        }
        if ui.button("Reverse").clicked() {
            let v: Vec<f64> = ed.points.iter().rev().copied().collect();
            ed.set(v, ed.name.clone());
        }
        if ui.button("Fit to ±1").clicked() {
            let mut v = ed.points.clone();
            awg::fit(&mut v);
            ed.set(v, ed.name.clone());
        }
        if ui.button("Smooth").clicked() {
            let v = husbb::dsp::lowpass(&ed.points, 1.0, 0.02);
            ed.set(v, ed.name.clone());
        }
        if ui.add_enabled(!ed.undo.is_empty(), egui::Button::new("Undo")).clicked()
            && let Some(prev) = ed.undo.pop()
        {
            ed.points = prev;
        }
        widgets::divider(ui, 20.0);
        if ui.button("Save .arb...").on_hover_text("The scope's own format; it can also load it from a USB stick").clicked()
            && let Some(path) = rfd::FileDialog::new().set_file_name("HUSBB_wave.arb").add_filter("ARB", &["arb"]).save_file()
            && let Err(e) = awg::save_arb(&path, &ed.points)
        {
            ed.error = Some(e.to_string());
        }
        if ui.button("Save .csv...").on_hover_text("One value per line, like Hantek's WaveEditor").clicked()
            && let Some(path) = rfd::FileDialog::new().set_file_name("HUSBB_wave.csv").add_filter("CSV", &["csv"]).save_file()
            && let Err(e) = awg::save_csv(&path, &ed.points)
        {
            ed.error = Some(e.to_string());
        }
    });
    ui.horizontal(|ui| {
        upload_row(app, ui, ready);
    });
    // the drawing canvas
    let (resp, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let outer = resp.rect;
    p.rect_filled(outer, CornerRadius::same(2), theme::p().screen);
    let plot = outer.shrink2(vec2(44.0, 18.0));
    for j in -4..=4 {
        let y = plot.center().y - plot.height() / 8.0 * j as f32;
        let c = if j == 0 { theme::p().grid_axis } else { theme::p().grid };
        p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, c));
        p.text(pos2(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{:+.2}", j as f64 / 4.0), theme::mono(10.0), theme::p().faint);
    }
    for k in 0..=8 {
        let x = plot.left() + plot.width() * k as f32 / 8.0;
        p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, theme::p().grid));
        p.text(pos2(x, plot.bottom() + 3.0), Align2::CENTER_TOP, format!("{}", k * POINTS / 8), theme::mono(10.0), theme::p().faint);
    }
    let ed = &mut app.editor;
    let to_screen = |i: usize, v: f64| pos2(plot.left() + plot.width() * i as f32 / (POINTS - 1) as f32, plot.center().y - plot.height() / 2.0 * v as f32);
    // freehand drawing
    if let Some(pos) = resp.interact_pointer_pos().filter(|_| resp.dragged())
        && plot.expand(8.0).contains(pos)
    {
        let i = (((pos.x - plot.left()) / plot.width()) * (POINTS - 1) as f32).round().clamp(0.0, (POINTS - 1) as f32) as usize;
        let v = (-((pos.y - plot.center().y) / (plot.height() / 2.0)) as f64).clamp(-1.0, 1.0);
        if resp.drag_started() {
            ed.push_undo();
            ed.name = "drawn".into();
        }
        let (i0, v0) = ed.last_draw.unwrap_or((i, v));
        let (a, b) = if i0 <= i { (i0, i) } else { (i, i0) };
        let (va, vb) = if i0 <= i { (v0, v) } else { (v, v0) };
        // a straight line from the last point drawn, so a fast stroke leaves no gaps
        for (k, pt) in ed.points.iter_mut().enumerate().take(b + 1).skip(a) {
            let f = if b > a { (k - a) as f64 / (b - a) as f64 } else { 1.0 };
            *pt = va + (vb - va) * f;
        }
        ed.last_draw = Some((i, v));
    } else {
        ed.last_draw = None;
    }
    let step = (POINTS / (plot.width() as usize * 2).max(1)).max(1);
    let pts: Vec<Pos2> = (0..POINTS).step_by(step).map(|i| to_screen(i, ed.points[i])).collect();
    p.with_clip_rect(plot.expand(2.0)).line(pts, Stroke::new(1.6, theme::p().info));
    if let Some(pos) = resp.hover_pos().filter(|q| plot.contains(*q)) {
        let i = (((pos.x - plot.left()) / plot.width()) * (POINTS - 1) as f32).round() as usize;
        let i = i.min(POINTS - 1);
        let pt = to_screen(i, ed.points[i]);
        p.circle_filled(pt, 3.0, theme::p().info);
        // the readout goes where it fits: left of the point near the right edge, below it at the top
        let text = format!("#{i}  {:+.4}", ed.points[i]);
        let size = p.layout_no_wrap(text.clone(), theme::mono(11.0), theme::p().ink).size();
        let left = pt.x + 8.0 + size.x > plot.right();
        let below = pt.y - 8.0 - size.y < plot.top();
        let (dx, h) = if left { (-8.0, egui::Align::Max) } else { (8.0, egui::Align::Min) };
        let (dy, v) = if below { (8.0, egui::Align::Min) } else { (-8.0, egui::Align::Max) };
        p.text(pt + vec2(dx, dy), Align2([h, v]), text, theme::mono(11.0), theme::p().ink);
    }
    p.text(plot.right_top() + vec2(0.0, -2.0), Align2::RIGHT_BOTTOM, "drag to draw", FontId::proportional(11.0), theme::p().faint);
    full
}
