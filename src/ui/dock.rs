//! The right dock: Scope (channels, timebase, trigger), Analysis (acquisition on the PC, display,
//! math, spectrum, references), Measure (cursors, markers, measurement choice) and Record
//! (history, recording, measurement log).

use eframe::egui::{self, Align, Layout, RichText, Ui, vec2};

use husbb::acquire::{Command, Shared, Status};
use husbb::decode::{CAN_RATES, Parity, STANDARD_BAUDS};
use husbb::dsp::MathOp;
use husbb::measure::{ceil_125, ladder_125, si, step_125};
use husbb::props::{Prop, Value};
use husbb::record::{MeasureLog, WaveRecorder, Waveform};
use husbb::scope::{Slope, Sweep};
use husbb::spectrum::{Combine, Window};
use husbb::standards::Standard;

use super::analysis::{AcqMode, Derived, FftSpan, Gate, Level, MeasItem, MeasKind, Persist, Protocol, Source, format_value};
use super::controls::{self, current_word, reply_on};
use super::icons::Icon;
use super::screen::{self, CursorMode, Interp, RefTrace};
use super::widgets::{self, Seg};
use super::{APP_NAME, DockTab, HusbbApp, MODEL, theme};

pub fn show(app: &mut HusbbApp, ui: &mut Ui, ctx: &egui::Context, shared: &Shared, d: Option<&Derived>, scope_ready: bool) {
    widgets::tab_bar_full(
        ui,
        &mut app.prefs.dock,
        &[(DockTab::Scope, "Scope"), (DockTab::Analysis, "Analysis"), (DockTab::Measure, "Measure"), (DockTab::Generator, "Generator"), (DockTab::Record, "Record")],
    );
    ui.add_space(if theme::is_floating() { 6.0 } else { 4.0 });
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        ui.set_width(ui.available_width() - 4.0);
        match app.prefs.dock {
            DockTab::Scope => scope_tab(app, ui, ctx, shared, d, scope_ready),
            DockTab::Analysis => analysis_tab(app, ui, d),
            DockTab::Measure => measure_tab(app, ui, d),
            DockTab::Generator => super::generator::dock_tab(app, ui, shared, scope_ready),
            DockTab::Record => record_tab(app, ui, d),
        }
    });
}

/// The user's name for a trace ("Vin"), shown on the screen, in the table, the graphs and
/// reports.
fn name_row(ui: &mut Ui, names: &mut [String; 3], src: Source) {
    let t = theme::p();
    widgets::row(ui, "Name", |ui| {
        let hint = match src {
            Source::Ch1 => "e.g. Vin",
            Source::Ch2 => "e.g. Vout",
            Source::Math => "e.g. Power",
        };
        ui.add_sized(
            [168.0, t.control_h],
            egui::TextEdit::singleline(&mut names[src.index()]).char_limit(super::analysis::NAME_MAX).hint_text(format!("{} ({hint})", src.label())),
        )
        .on_hover_text(format!(
            "A name for {} on the screen, in the measurement table, the graphs and reports. Files and commands keep {}.",
            src.label(),
            src.label()
        ));
    });
}

/// The power measurements in one click, once one channel is a current and the other a voltage.
fn power_row(ui: &mut Ui, app: &mut HusbbApp) {
    let missing: Vec<MeasItem> = MeasKind::POWER.into_iter().map(|k| MeasItem::new(k, Source::Ch1)).filter(|it| !app.prefs.items.contains(it)).collect();
    if missing.is_empty() {
        return;
    }
    widgets::row(ui, "", |ui| {
        let tip = "Puts the real, apparent and reactive power, the power factor and cos φ at the top of the measurement table";
        if widgets::button(ui, None, "Measure power").on_hover_text(tip).clicked() {
            let before = super::undo::items(app);
            app.prefs.items.splice(0..0, missing);
            super::undo::record(app, "Power added to the table", "the measurements", before);
        }
    });
}

/// What the channel measures: a voltage, or the current through a shunt or a current probe.
fn sensor_row(ui: &mut Ui, ch: usize, s: &mut super::analysis::Sensor) {
    widgets::row(ui, "Measures", |ui| {
        widgets::segmented(ui, &mut s.current, &[(false, "Voltage"), (true, "Current")]);
    });
    if s.current {
        widgets::row(ui, "Shunt", |ui| {
            let r = ui.scope(|ui| controls::num_entry(ui, ("shunt", ch), Some(s.ohms), "Ω", 100.0, true));
            r.response.on_hover_text(
                "The resistor the voltage is taken across. For a current probe its volts per ampere: 100 mV/A is 100mΩ. The probe factor comes on top of it.",
            );
            if let Some(v) = r.inner.filter(|v| *v > 0.0) {
                s.ohms = v;
            }
            ui.label(RichText::new(format!("1V is {}", si(1.0 / s.ohms, "A"))).size(12.0).color(theme::p().muted));
        });
    }
}

fn ladder(lo: f64, hi: f64, unit: &str, suffix: &str) -> Vec<(f64, String)> {
    ladder_125().into_iter().filter(|v| *v >= lo * 0.999 && *v <= hi * 1.001).map(|v| (v, format!("{}{suffix}", si(v, unit)))).collect()
}

// --- Scope -------------------------------------------------------------------------------------

fn scope_tab(app: &mut HusbbApp, ui: &mut Ui, ctx: &egui::Context, shared: &Shared, d: Option<&Derived>, scope_ready: bool) {
    let Some(d) = d else {
        widgets::section(ui, "conn", "Connection", None, true, |ui| {
            let text = match &shared.status {
                Status::Manual { .. } => "The live link is off. Turn it on (toolbar) to read the DSO2D15.".to_string(),
                Status::NoVisa(e) => format!(
                    "No VISA library ({e}). HUSBB talks to the DSO2D15 through VISA, like Hantek's own software: install Keysight IO Libraries Suite (the installer is on Hantek's CD under Driver/IOLibSuite_*.exe) or R&S VISA. HUSBB finds it a few seconds after the installation."
                ),
                _ => format!("Waiting for the {MODEL} on USB. Use the scope's rear USB port; on a laptop with only USB 3 ports put a USB 2.0 hub in between."),
            };
            widgets::caption(ui, text);
            ui.add_space(4.0);
            if matches!(shared.status, Status::NoVisa(_)) && widgets::button(ui, Some(Icon::Export), "Keysight IO Libraries download page").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab("https://www.keysight.com/find/iosuite"));
            }
            if !app.acq.is_demo() && widgets::button(ui, Some(Icon::Play), "Try demo mode").on_hover_text("A simulated DSO2D15; nothing is sent over USB").clicked() {
                app.set_demo(ctx, true);
            }
        });
        return;
    };
    let editable = scope_ready && app.hold.is_none();
    if !editable {
        ui.add_space(6.0);
        widgets::caption(ui, if app.hold.is_some() { "On hold: scope controls are off until you go back to live." } else { "Live link off: scope controls are off." });
    }
    let h = d.frame.acq.header.clone();
    let s = d.frame.settings.clone();
    for ch in 1..=2usize {
        let on = h.enabled[ch - 1];
        let vdiv = h.volts_per_div[ch - 1];
        // what is shown for a volt of the scope's
        let (k, unit) = app.prefs.sensors[ch - 1].divisor().map_or((1.0, "V"), |r| (1.0 / r, "A"));
        let summary = if on { format!("{}/div", si(vdiv * k, unit)) } else { "off".into() };
        let src = if ch == 1 { Source::Ch1 } else { Source::Ch2 };
        let name = app.prefs.names[src.index()].trim();
        let title = if name.is_empty() { format!("Channel {ch}") } else { format!("Channel {ch}: {name}") };
        widgets::group(ui, &format!("ch{ch}"), &title, Some(&summary), Some(theme::channel(ch)), true, |ui| {
            widgets::row(ui, "Channel", |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 2, theme::channel(ch));
                ui.add_enabled_ui(editable, |ui| {
                    let mut v = on;
                    if widgets::toggle(ui, &mut v).on_hover_text("Channel on or off at the DSO2D15").changed() {
                        app.acq.send(Command::ChannelDisplay(ch, v));
                    }
                });
                ui.label(RichText::new(if on { "on" } else { "off" }).size(12.5).color(theme::p().muted));
            });
            ui.add_enabled_ui(editable && on, |ui| {
                let probe = if s.probe[ch - 1] > 0.0 { s.probe[ch - 1] } else { 1.0 };
                let mut values = ladder(1e-3 * probe, 10.0 * probe, "V", "/div");
                values.iter_mut().for_each(|(v, text)| *text = format!("{}/div", si(*v * k, unit)));
                widgets::row(ui, "Scale", |ui| {
                    let r = widgets::spin(ui, ("vdiv", ch), &format!("{}/div", si(vdiv * k, unit)), 168.0, Some(&values));
                    if r.step != 0 {
                        app.acq.send(Command::ChannelScale(ch, step_125(vdiv, r.step)));
                    }
                    if let Some(v) = r.pick {
                        app.acq.send(Command::ChannelScale(ch, v));
                    }
                });
                let off = h.offsets[ch - 1] as f64 / husbb::protocol::COUNTS_PER_DIV;
                widgets::row(ui, "Position", |ui| {
                    let r = widgets::spin(ui, ("pos", ch), &format!("{off:+.2} div"), 168.0, None);
                    if r.step != 0 {
                        app.acq.send(Command::ChannelOffset(ch, (off + 0.2 * r.step as f64) * vdiv));
                    }
                    if widgets::icon_button(ui, Icon::Reset, "Centre (0 div)", 24.0).clicked() {
                        app.acq.send(Command::ChannelOffset(ch, 0.0));
                    }
                });
            });
            // coupling and probe also arrive with the basic settings poll
            let chn = ch as u8;
            let mut view = shared.props.clone();
            if !s.coupling[ch - 1].is_empty() {
                view.entry(Prop::Coupling(chn)).or_insert_with(|| s.coupling[ch - 1].clone());
            }
            if s.probe[ch - 1] > 0.0 {
                view.entry(Prop::Probe(chn)).or_insert_with(|| s.probe[ch - 1].to_string());
            }
            controls::prop_row(ui, "Coupling", Prop::Coupling(chn), &view, &app.acq, editable);
            controls::prop_row(ui, "Probe", Prop::Probe(chn), &view, &app.acq, editable);
            let set = [
                (!app.prefs.show[src.index()], "not drawn"),
                (app.prefs.sensors[ch - 1].current, "current"),
                (reply_on(view.get(&Prop::BwLimit(chn))) == Some(true), "20 MHz limit"),
                (reply_on(view.get(&Prop::Invert(chn))) == Some(true), "inverted"),
            ];
            let set: Vec<&str> = set.iter().filter(|(on, _)| *on).map(|(_, what)| *what).collect();
            widgets::more(ui, ("channel", ch), &widgets::capital(&set.join(", ")), |ui| {
                widgets::check(ui, &mut app.prefs.show[src.index()], "Draw the trace")
                    .on_hover_text("Off: the scope still reads the channel, but HUSBB does not draw or export it");
                name_row(ui, &mut app.prefs.names, src);
                sensor_row(ui, ch, &mut app.prefs.sensors[ch - 1]);
                let [a, b] = app.prefs.sensors.map(|s| s.divisor().is_some());
                if app.prefs.sensors[ch - 1].divisor().is_some() && a != b {
                    power_row(ui, app);
                }
                widgets::row(ui, "20 MHz limit", |ui| {
                    controls::prop_control(ui, Prop::BwLimit(chn), &view, &app.acq, editable);
                    ui.add_space(8.0);
                    ui.label(RichText::new("Invert").size(12.5).color(theme::p().muted));
                    controls::prop_control(ui, Prop::Invert(chn), &view, &app.acq, editable);
                });
            });
        });
    }

    let tb = s.timebase;
    widgets::section(ui, "horizontal", "Horizontal", Some(&format!("{}/div", si(tb, "s"))), true, |ui| {
        ui.add_enabled_ui(editable, |ui| {
            let values = ladder(5e-9, 50.0, "s", "/div");
            widgets::row(ui, "Time/div", |ui| {
                let r = widgets::spin(ui, "tb", &format!("{}/div", si(tb, "s")), 168.0, Some(&values));
                if r.step != 0 {
                    app.acq.send(Command::Timebase(step_125(tb, r.step)));
                }
                if let Some(v) = r.pick {
                    app.acq.send(Command::Timebase(v));
                }
            });
        });
        widgets::row(ui, "Position", |ui| {
            controls::prop_control(ui, Prop::TbPosition, &shared.props, &app.acq, editable);
            if editable && widgets::icon_button(ui, Icon::Reset, "Trigger point back to the middle", 24.0).clicked() {
                app.acq.send(Command::Set(Prop::TbPosition, Value::Num(0.0)));
            }
        });
        controls::prop_row(ui, "Mode", Prop::TbMode, &shared.props, &app.acq, editable);
        widgets::value_row(ui, "Record", &format!("{} at {}", si(d.dt * d.points() as f64, "s"), si(1.0 / d.dt, "Sa/s")), theme::p().ink);
        if let Some((a, b)) = app.time.zoom.window {
            widgets::row(ui, "PC zoom", |ui| {
                let z = d.dt * d.points().saturating_sub(1) as f64 / (b - a);
                ui.label(RichText::new(format!("{z:.1}x")).font(theme::mono(12.5)));
                if widgets::button(ui, Some(Icon::Reset), "Reset").on_hover_text("Esc; the mouse wheel on the screen zooms").clicked() {
                    app.time.zoom.window = None;
                }
            });
        }
    });

    let acq_type = current_word(Prop::AcqType, &shared.props).map(controls::word_label).unwrap_or_else(|| "--".into());
    widgets::section(ui, "scope_acq", "Acquisition (scope)", Some(&acq_type), false, |ui| {
        controls::prop_row(ui, "Type", Prop::AcqType, &shared.props, &app.acq, editable);
        if current_word(Prop::AcqType, &shared.props) == Some("AVERage") {
            controls::prop_row(ui, "Averages", Prop::AcqCount, &shared.props, &app.acq, editable);
        }
        controls::prop_row(ui, "Memory", Prop::AcqPoints, &shared.props, &app.acq, editable);
        widgets::about(ui, "Settings of the scope itself. HUSBB reads the record on screen in every mode; peak detect catches narrow pulses at slow time/div.");
    });

    let slope_sym = match s.trigger_slope {
        Slope::Rising => "↑",
        Slope::Falling => "↓",
        Slope::Either => "↕",
    };
    let summary = format!("CH{} {slope_sym} {}", s.trigger_source, d.trigger_level());
    let mode = current_word(Prop::TrigMode, &shared.props).unwrap_or("EDGE");
    let summary = if mode == "EDGE" { summary } else { controls::word_label(mode) };
    widgets::group(ui, "trigger", "Trigger", Some(&summary), Some(theme::p().trigger), true, |ui| {
        controls::prop_row(ui, "Type", Prop::TrigMode, &shared.props, &app.acq, editable);
        if mode != "EDGE" {
            for q in Prop::for_trigger(mode) {
                controls::prop_row(ui, trigger_label(*q), *q, &shared.props, &app.acq, editable);
            }
        }
        ui.add_enabled_ui(editable, |ui| {
            if mode == "EDGE" {
                widgets::row(ui, "Source", |ui| {
                    let mut src = s.trigger_source;
                    if widgets::segmented_with(ui, &mut src, &[(1, Seg::Colored("CH1", theme::p().ch1)), (2, Seg::Colored("CH2", theme::p().ch2))], None) {
                        app.acq.send(Command::TriggerSource(src));
                    }
                });
                widgets::row(ui, "Slope", |ui| {
                    let mut sl = s.trigger_slope;
                    if widgets::segmented_icons(
                        ui,
                        &mut sl,
                        &[(Slope::Rising, Icon::Rising, "Rising"), (Slope::Falling, Icon::Falling, "Falling"), (Slope::Either, Icon::Either, "Either")],
                    ) {
                        app.acq.send(Command::TriggerSlope(sl));
                    }
                });
            }
            widgets::row(ui, "Mode", |ui| {
                let mut sw = s.trigger_sweep;
                if widgets::segmented(ui, &mut sw, &[(Sweep::Auto, "Auto"), (Sweep::Normal, "Normal"), (Sweep::Single, "Single")]) {
                    app.acq.send(Command::TriggerSweep(sw));
                }
            });
            let src = if s.trigger_source == 2 { Source::Ch2 } else { Source::Ch1 };
            let step = 0.2 * h.volts_per_div[s.trigger_source.clamp(1, 2) - 1];
            if mode == "EDGE" {
                widgets::row(ui, "Level", |ui| {
                    let r = widgets::spin(ui, "level", &d.trigger_level(), 140.0, None);
                    if r.step != 0 {
                        app.acq.send(Command::TriggerLevel(s.trigger_level + step * r.step as f64));
                    }
                    let mid = d.meas.get(&src).map(|m| (m.vtop + m.vbase) / 2.0 * d.trace(src).map_or(1.0, |t| t.per_unit));
                    if widgets::button_ex(ui, None, "50%", mid.is_some(), false).on_hover_text("Level to the middle of the source signal (computed on the PC)").clicked()
                        && let Some(m) = mid
                    {
                        app.acq.send(Command::TriggerLevel(m));
                    }
                });
            }
        });
        widgets::more(ui, "trigger", if reply_on(shared.props.get(&Prop::NReject)) == Some(true) { "Noise reject" } else { "" }, |ui| {
            controls::prop_row(ui, "Holdoff", Prop::Holdoff, &shared.props, &app.acq, editable);
            widgets::row(ui, "Noise reject", |ui| {
                controls::prop_control(ui, Prop::NReject, &shared.props, &app.acq, editable);
                ui.add_space(8.0);
                if widgets::button_ex(ui, None, "Force trigger", editable, false).on_hover_text("One acquisition now, without waiting for the trigger").clicked() {
                    app.acq.send(Command::ForceTrigger);
                }
            });
        });
    });
}

fn trigger_label(p: Prop) -> &'static str {
    match p {
        Prop::PulseSource | Prop::SlopeSource | Prop::TimeoutSource | Prop::WindowSource | Prop::IntervalSource | Prop::RuntSource | Prop::TvSource => "Source",
        Prop::PulsePolarity | Prop::SlopePolarity | Prop::TimeoutPolarity | Prop::RuntPolarity | Prop::TvPolarity => "Polarity",
        Prop::PulseWhen | Prop::SlopeWhen | Prop::IntervalWhen | Prop::RuntWhen => "When",
        Prop::PulseWidth | Prop::SlopeWidth | Prop::TimeoutWidth => "Width",
        Prop::IntervalTime | Prop::RuntTime => "Time",
        Prop::PulseLevel | Prop::TimeoutLevel | Prop::IntervalLevel => "Level",
        Prop::SlopeHigh | Prop::WindowHigh | Prop::RuntHigh => "Upper level",
        Prop::SlopeLow | Prop::WindowLow | Prop::RuntLow => "Lower level",
        Prop::IntervalSlope => "Edge",
        Prop::TvStandard => "Standard",
        Prop::TvMode => "Sync on",
        Prop::TvLine => "Line",
        _ => "",
    }
}

// --- Analysis ------------------------------------------------------------------------------------

fn analysis_tab(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>) {
    let p = &mut app.prefs;
    let mode_summary = match p.mode {
        AcqMode::Normal => "normal".to_string(),
        AcqMode::Average => format!("average {}", p.avg_n),
        AcqMode::Envelope => "envelope".to_string(),
    };
    widgets::section(ui, "acq", "Averaging and envelope", Some(&mode_summary), true, |ui| {
        widgets::row(ui, "Mode", |ui| {
            widgets::segmented(ui, &mut p.mode, &[(AcqMode::Normal, "Normal"), (AcqMode::Average, "Average"), (AcqMode::Envelope, "Envelope")]);
        });
        if p.mode == AcqMode::Average {
            widgets::row(ui, "Records", |ui| {
                let items: Vec<(usize, String)> = [2usize, 4, 8, 16, 32, 64, 128, 256].iter().map(|&n| (n, n.to_string())).collect();
                widgets::combo(ui, "avg_n", &mut p.avg_n, 90.0, &items);
            });
        }
        widgets::about(
            ui,
            match p.mode {
                AcqMode::Normal => "Each record as the scope sent it.",
                AcqMode::Average => "Averages the last records on the PC: less noise, finer than 8 bits on a stable, triggered signal.",
                AcqMode::Envelope => "Minimum and maximum of every sample since the last change: catches jitter and glitches.",
            },
        );
    });

    let display_summary = if p.persist == Persist::Off { String::new() } else { format!("persistence {}", p.persist.label().to_lowercase()) };
    widgets::section(ui, "display", "Display", Some(&display_summary), true, |ui| {
        widgets::row(ui, "Persistence", |ui| {
            let items: Vec<(Persist, String)> = Persist::ALL.iter().map(|&x| (x, x.label().to_string())).collect();
            if widgets::combo(ui, "persist", &mut p.persist, 110.0, &items) {
                app.pipe.persistence.clear();
            }
            if p.persist != Persist::Off && widgets::button(ui, Some(Icon::Trash), "Clear").clicked() {
                app.pipe.persistence.clear();
            }
        });
        widgets::row(ui, "Drawing", |ui| {
            widgets::segmented(ui, &mut p.interp, &[(Interp::Linear, "Linear"), (Interp::Sinc, "Sin(x)/x"), (Interp::Step, "Step")]);
        });
        let set: Vec<&str> = [(p.dots, "sample points"), (p.histogram, "histogram"), (p.overlay, "measurements")].iter().filter(|(on, _)| *on).map(|(_, n)| *n).collect();
        widgets::more(ui, "display", &set.join(", "), |ui| {
            widgets::row(ui, "Axis labels", |ui| {
                widgets::segmented_with(
                    ui,
                    &mut p.axis,
                    &[
                        (Source::Ch1, Seg::Colored("CH1", theme::p().ch1)),
                        (Source::Ch2, Seg::Colored("CH2", theme::p().ch2)),
                        (Source::Math, Seg::Colored("M", theme::p().math)),
                    ],
                    None,
                );
            });
            ui.horizontal(|ui| {
                ui.add_space(widgets::LABEL_W + 6.0);
                ui.vertical(|ui| {
                    widgets::check(ui, &mut p.dots, "Sample points");
                    widgets::check(ui, &mut p.histogram, "Voltage histogram");
                    widgets::check(ui, &mut p.overlay, "Measurements on the screen");
                });
            });
        });
    });

    let math_summary = match p.math.op {
        MathOp::Off => "off".to_string(),
        MathOp::Formula => {
            let f = p.math_formula.trim();
            if f.chars().count() > 24 { format!("{}...", f.chars().take(22).collect::<String>()) } else { f.to_string() }
        }
        op => op.label(p.math.src),
    };
    widgets::group(ui, "math", "Math", Some(&math_summary), Some(theme::p().math), p.math.op != MathOp::Off, |ui| {
        widgets::row(ui, "Function", |ui| {
            let items: Vec<(MathOp, String)> = MathOp::ALL.iter().map(|&o| (o, o.name().to_string())).collect();
            widgets::combo(ui, "math_op", &mut p.math.op, 168.0, &items);
        });
        if p.math.op.is_unary() {
            widgets::row(ui, "Input", |ui| {
                widgets::segmented_with(ui, &mut p.math.src, &[(1, Seg::Colored("CH1", theme::p().ch1)), (2, Seg::Colored("CH2", theme::p().ch2))], None);
            });
        }
        if p.math.op == MathOp::Formula {
            formula_editor(ui, p, app.pipe.formula.as_ref());
        }
        if p.math.op == MathOp::LowPass {
            let values = ladder(1.0, 50e6, "Hz", "");
            widgets::row(ui, "Corner", |ui| {
                let r = widgets::spin(ui, "cutoff", &si(p.math.cutoff, "Hz"), 140.0, Some(&values));
                if r.step != 0 {
                    p.math.cutoff = step_125(p.math.cutoff, r.step);
                }
                if let Some(v) = r.pick {
                    p.math.cutoff = v;
                }
            });
        }
        if p.math.op != MathOp::Off {
            name_row(ui, &mut p.names, Source::Math);
            widgets::row(ui, "Show", |ui| {
                let shown = p.show[2];
                if widgets::icon_button(ui, if shown { Icon::Eye } else { Icon::EyeOff }, "Show or hide the math trace", 24.0).clicked() {
                    p.show[2] = !shown;
                }
            });
            if let Some((vdiv, off)) = app.pipe.math_scale {
                let unit = if p.math.op == MathOp::Formula { super::analysis::math_unit(&p.math_unit) } else { p.math.op.unit(p.sensors.map(|s| s.unit()), p.math.src) };
                let values = ladder(1e-9, 1e9, unit, "/div");
                widgets::row(ui, "Scale", |ui| {
                    let r = widgets::spin(ui, "mvdiv", &format!("{}/div", si(vdiv, unit)), 140.0, Some(&values));
                    let new = if r.step != 0 { Some(step_125(vdiv, r.step)) } else { r.pick };
                    if let Some(v) = new {
                        // keep the trace's centre where it is
                        app.pipe.math_scale = Some((v, off * vdiv / v));
                        app.pipe.math_auto = false;
                    }
                });
                widgets::row(ui, "Position", |ui| {
                    let r = widgets::spin(ui, "mpos", &format!("{off:+.2} div"), 140.0, None);
                    if r.step != 0 {
                        app.pipe.math_scale = Some((vdiv, off + 0.2 * r.step as f64));
                        app.pipe.math_auto = false;
                    }
                    if widgets::button_ex(ui, Some(Icon::Auto), "Auto", !app.pipe.math_auto, false).on_hover_text("Fit the trace again").clicked() {
                        app.pipe.math_scale = None;
                        app.pipe.math_auto = true;
                    }
                });
            }
        }
        widgets::about(ui, "Computed on the PC from the records (averaged ones when averaging is on).");
    });

    let bars = p.fft.harmonics.on;
    let fft_summary = if bars { "harmonics".to_string() } else { p.fft.window.label().to_string() };
    let fft_open = matches!(p.view, super::ViewMode::Split | super::ViewMode::Fft);
    widgets::section(ui, "fft", "Spectrum (FFT)", Some(&fft_summary), fft_open, |ui| {
        widgets::row(ui, "Show", |ui| {
            widgets::segmented(ui, &mut p.fft.harmonics.on, &[(false, "Spectrum"), (true, "Harmonics")]);
        });
        if !bars {
            widgets::row(ui, "Window", |ui| {
                let items: Vec<(Window, String)> = Window::ALL.iter().map(|&w| (w, w.label().to_string())).collect();
                widgets::combo(ui, "window", &mut p.fft.window, 150.0, &items);
            });
        }
        widgets::row(ui, if bars { "Main" } else { "Peaks of" }, |ui| {
            widgets::segmented_with(
                ui,
                &mut p.fft.main,
                &[
                    (Source::Ch1, Seg::Colored("CH1", theme::p().ch1)),
                    (Source::Ch2, Seg::Colored("CH2", theme::p().ch2)),
                    (Source::Math, Seg::Colored("M", theme::p().math)),
                ],
                None,
            );
        });
        if bars {
            let current = p.sensors.iter().any(|s| s.unit() == "A");
            let h = &mut p.fft.harmonics;
            widgets::row(ui, "Up to", |ui| {
                widgets::segmented(ui, &mut h.orders, &[(10, "10th"), (25, "25th"), (50, "50th")]);
            });
            widgets::row(ui, "Height", |ui| {
                let all = [(Level::Percent, "%"), (Level::Rms, "RMS"), (Level::Db, "dB"), (Level::Watts, "W")];
                // (watts only where a channel measures a current)
                let some = current || h.level == Level::Watts;
                widgets::segmented(ui, &mut h.level, &all[..if some { 4 } else { 3 }]);
            });
            // (the standards limit voltages and currents, not what they carry together)
            if h.level != Level::Watts {
                widgets::row(ui, "Limits", |ui| {
                    let items: Vec<(Standard, String)> = Standard::ALL.iter().map(|&s| (s, s.label().to_string())).collect();
                    widgets::combo(ui, "harm_limits", &mut h.limits, 150.0, &items);
                });
            }
        }
        // (the spectrum's list and the THD measured go by one that is told as well)
        if bars || p.fft.harmonics.f0.is_some() {
            let h = &mut p.fft.harmonics;
            widgets::row(ui, "Fundamental", |ui| {
                let found = d.and_then(|d| d.harmonics.iter().find(|(s, _)| *s == d.cfg.fft.main)).map(|(_, h)| h.f0);
                if let Some(f) = super::controls::num_entry(ui, "f0", h.f0.or(found), "Hz", 84.0, true).filter(|f| *f > 0.0) {
                    h.f0 = Some(f);
                }
                if widgets::button_ex(ui, Some(Icon::Auto), "Find", true, h.f0.is_none()).on_hover_text("Look for it in each record").clicked() {
                    h.f0 = None;
                }
            });
        }
        if !bars {
            widgets::row(ui, "Frequency", |ui| {
                widgets::segmented(ui, &mut p.fft.log_freq, &[(false, "Linear"), (true, "Log")]);
            });
            widgets::row(ui, "Span", |ui| {
                // choosing one also leaves a zoom by hand
                let before = p.fft.span;
                widgets::segmented(ui, &mut p.fft.span, &[(FftSpan::Harmonics, "Harmonics"), (FftSpan::Whole, "Whole")]);
                if p.fft.span != before {
                    app.spec.window = None;
                }
            });
        }
        let mut set: Vec<String> = Vec::new();
        match p.fft.combine {
            Combine::Off => {}
            Combine::Average(n) => set.push(format!("average {n}")),
            Combine::PeakHold => set.push("peak hold".into()),
        }
        if !bars && p.fft.waterfall {
            set.push("spectrogram".into());
        }
        widgets::more(ui, "fft", &set.join(", "), |ui| {
            widgets::row(ui, "Traces", |ui| {
                for (i, name) in ["CH1", "CH2", "MATH"].iter().enumerate() {
                    widgets::check(ui, &mut p.fft.show[i], name);
                }
            });
            widgets::row(ui, "Combine", |ui| {
                let items = vec![
                    (Combine::Off, "Off".to_string()),
                    (Combine::Average(4), "Average 4".to_string()),
                    (Combine::Average(16), "Average 16".to_string()),
                    (Combine::Average(64), "Average 64".to_string()),
                    (Combine::PeakHold, "Peak hold".to_string()),
                ];
                widgets::combo(ui, "combine", &mut p.fft.combine, 120.0, &items);
            });
            if !bars {
                widgets::row(ui, "Spectrogram", |ui| {
                    widgets::check(ui, &mut p.fft.waterfall, "under the spectrum (linear axis)");
                });
                widgets::row(ui, "Top", |ui| {
                    let r = widgets::spin(ui, "refdb", &format!("{:+.0}dBV", p.fft.ref_db), 120.0, None);
                    if r.step != 0 {
                        p.fft.ref_db = (p.fft.ref_db + 10.0 * r.step as f64).clamp(-80.0, 60.0);
                    }
                });
                widgets::row(ui, "Peak list", |ui| {
                    let r = widgets::spin(ui, "npeaks", &p.fft.peaks.to_string(), 90.0, None);
                    if r.step != 0 {
                        p.fft.peaks = (p.fft.peaks as i32 + r.step).clamp(0, 12) as usize;
                    }
                });
            }
        });
        widgets::about(
            ui,
            if bars {
                "Taken over whole periods of the main trace: each bar is one multiple of its fundamental. The wheel makes small harmonics larger, a double-click shows the whole scale again. Limits puts a line across each bar at the most a standard allows: EN 50160 (2010) for the voltage of the mains, IEC 61000-3-2 class A for the current of a device, on a channel in amperes."
            } else {
                "Harmonics follows the source the peaks are of, up to its 10th. The wheel zooms, a drag moves along, a double-click goes back or switches the span; Shift+wheel moves the dB scale."
            },
        );
    });

    let proto = if p.decode.protocol == Protocol::Off { "off" } else { p.decode.protocol.label() };
    widgets::section(ui, "decode", "Serial decode", Some(proto), p.decode.protocol != Protocol::Off, |ui| {
        let dc = &mut p.decode;
        widgets::row(ui, "Protocol", |ui| {
            let items: Vec<(Protocol, String)> = Protocol::ALL.iter().map(|&k| (k, k.label().to_string())).collect();
            widgets::combo(ui, "decode_protocol", &mut dc.protocol, 120.0, &items);
        });
        let chans = [(1usize, Seg::Colored("CH1", theme::p().ch1)), (2usize, Seg::Colored("CH2", theme::p().ch2))];
        match dc.protocol {
            Protocol::Off => widgets::caption(
                ui,
                "Decodes UART, I2C, SPI, CAN, LIN or 1-Wire from the two channels on the PC; the bytes appear under the trace and in the Decode tab below.",
            ),
            Protocol::Uart => {
                widgets::row(ui, "Line", |ui| {
                    widgets::segmented_with(ui, &mut dc.channel, &chans, None);
                });
                widgets::row(ui, "Baud", |ui| {
                    let mut items: Vec<(Option<u64>, String)> = vec![(None, "Detect".into())];
                    items.extend(STANDARD_BAUDS.iter().map(|b| (Some(*b as u64), format!("{b}"))));
                    let mut cur = dc.uart.baud.map(|b| b as u64);
                    if widgets::combo(ui, "baud", &mut cur, 120.0, &items) {
                        dc.uart.baud = cur.map(|b| b as f64);
                    }
                });
                widgets::row(ui, "Data bits", |ui| {
                    widgets::segmented(ui, &mut dc.uart.data_bits, &[(7, "7"), (8, "8"), (9, "9")]);
                });
                widgets::row(ui, "Parity", |ui| {
                    widgets::segmented(ui, &mut dc.uart.parity, &[(Parity::None, "None"), (Parity::Odd, "Odd"), (Parity::Even, "Even")]);
                });
                widgets::row(ui, "Stop bits", |ui| {
                    widgets::segmented(ui, &mut dc.uart.stop_bits, &[(1, "1"), (2, "2")]);
                });
                ui.horizontal(|ui| {
                    ui.add_space(widgets::LABEL_W + 6.0);
                    widgets::check(ui, &mut dc.uart.inverted, "Inverted (RS-232 levels)");
                });
            }
            Protocol::I2c => {
                widgets::row(ui, "SDA", |ui| {
                    widgets::segmented_with(ui, &mut dc.channel, &chans, None);
                    ui.label(RichText::new(if dc.channel == 1 { "SCL on CH2" } else { "SCL on CH1" }).size(12.0).color(theme::p().muted));
                });
            }
            Protocol::Spi => {
                widgets::row(ui, "Clock", |ui| {
                    widgets::segmented_with(ui, &mut dc.channel, &chans, None);
                    ui.label(RichText::new(if dc.channel == 1 { "data on CH2" } else { "data on CH1" }).size(12.0).color(theme::p().muted));
                });
                widgets::row(ui, "Mode", |ui| {
                    let mut mode = u8::from(dc.spi.cpol) * 2 + u8::from(dc.spi.cpha);
                    if widgets::segmented(ui, &mut mode, &[(0, "0"), (1, "1"), (2, "2"), (3, "3")]) {
                        dc.spi.cpol = mode >= 2;
                        dc.spi.cpha = mode % 2 == 1;
                    }
                });
                widgets::row(ui, "Bit order", |ui| {
                    widgets::segmented(ui, &mut dc.spi.msb_first, &[(true, "MSB first"), (false, "LSB first")]);
                });
                widgets::row(ui, "Word", |ui| {
                    widgets::segmented(ui, &mut dc.spi.bits, &[(8, "8 bit"), (16, "16 bit")]);
                });
            }
            Protocol::Can => {
                widgets::row(ui, "Line", |ui| {
                    widgets::segmented_with(ui, &mut dc.channel, &chans, None);
                });
                widgets::row(ui, "Bit rate", |ui| {
                    let mut items: Vec<(Option<u64>, String)> = vec![(None, "Detect".into())];
                    items.extend(CAN_RATES.iter().map(|&b| (Some(b.round() as u64), husbb::measure::si(b, "bit/s"))));
                    let mut cur = dc.can.bitrate.map(|b| b.round() as u64);
                    if widgets::combo(ui, "can_rate", &mut cur, 120.0, &items) {
                        dc.can.bitrate = cur.map(|b| b as f64);
                    }
                });
                widgets::row(ui, "Dominant", |ui| {
                    widgets::segmented(ui, &mut dc.can.dominant_high, &[(false, "Low"), (true, "High")]);
                });
                widgets::about(
                    ui,
                    "Low for a transceiver's RX or TX pin and for CAN_L, high for CAN_H. Standard and extended frames, CRC and ACK are checked; the bit rate is found from 5 samples per bit.",
                );
            }
            Protocol::Lin => {
                widgets::row(ui, "Line", |ui| {
                    widgets::segmented_with(ui, &mut dc.channel, &chans, None);
                });
                widgets::about(ui, "The bit rate is measured on each frame's sync byte; identifier parity and both checksum forms (classic and enhanced) are checked.");
            }
            Protocol::OneWire => {
                widgets::row(ui, "Line", |ui| {
                    widgets::segmented_with(ui, &mut dc.channel, &chans, None);
                });
                widgets::about(
                    ui,
                    "Resets, presence pulses, ROM commands and codes (CRC checked), searches and DS18B20 commands; a thermometer's scratchpad reads as °C. Standard speed and overdrive; 2 MSa/s or more.",
                );
            }
        }
        if let Some(d) = d
            && !d.decode_info.is_empty()
        {
            // wraps, so a long note cannot widen the panel
            ui.add_space(2.0);
            ui.label(RichText::new(format!("{}, {} items", d.decode_info, d.decoded.len())).size(12.0).color(theme::p().ink));
        }
    });

    widgets::section(ui, "refs", "Reference waveforms", None, false, |ui| {
        for k in 0..2 {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 2, theme::p().reference(k));
                ui.label(RichText::new(format!("R{}", k + 1)).font(theme::mono(12.5)));
                let mut clear = false;
                match &mut app.refs[k] {
                    Some(r) => {
                        ui.label(RichText::new(&r.label).size(12.0).color(theme::p().muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::icon_button(ui, Icon::Trash, "Clear", 22.0).clicked() {
                                clear = true;
                            }
                            if widgets::icon_button(ui, Icon::SaveAs, "Save as CSV...", 22.0).clicked()
                                && let Some(path) = rfd::FileDialog::new().set_file_name(format!("{APP_NAME}_ref{}.csv", k + 1)).add_filter("CSV", &["csv"]).save_file()
                            {
                                let _ = r.wave.save_csv(&path, &format!("value_{}", r.unit.replace('²', "2")));
                            }
                            if widgets::icon_button(ui, if r.visible { Icon::Eye } else { Icon::EyeOff }, "Show or hide", 22.0).clicked() {
                                r.visible = !r.visible;
                            }
                        });
                    }
                    None => {
                        ui.label(RichText::new("empty").size(12.0).color(theme::p().faint));
                    }
                }
                if clear {
                    app.refs[k] = None;
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                if let Some(d) = d {
                    for t in &d.traces {
                        if ui.small_button(format!("Save {}", t.source.label())).clicked() {
                            app.refs[k] = Some(RefTrace {
                                wave: Waveform { time: (0..t.volts.len()).map(|i| d.time(i as f64)).collect(), values: t.volts.clone() },
                                vdiv: t.vdiv,
                                offset_div: t.offset_div,
                                label: format!("{} {}", t.label, chrono::Local::now().format("%H:%M:%S")),
                                unit: t.unit,
                                visible: true,
                            });
                        }
                    }
                }
                if ui.small_button("Load...").clicked()
                    && let Some(path) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).pick_file()
                {
                    match Waveform::load_csv(&path) {
                        Ok(w) => {
                            let (lo, hi) = w.values.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
                            let vdiv = ceil_125(((hi - lo) / 6.0).max(1e-9));
                            let name = path.file_stem().map_or("file".into(), |s| s.to_string_lossy().to_string());
                            app.refs[k] = Some(RefTrace { wave: w, vdiv, offset_div: -(hi + lo) / 2.0 / vdiv, label: name, unit: "V", visible: true });
                        }
                        Err(e) => app.snack(format!("Error: {e}")),
                    }
                }
            });
        }
        widgets::about(ui, "References keep their own time and voltage scale. CSV: time in s, value.");
    });
}

// --- Measure -------------------------------------------------------------------------------------

fn measure_tab(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>) {
    let mode = app.time.cursors.mode;
    let summary = match mode {
        CursorMode::Off => "off",
        CursorMode::Track => "time",
        CursorMode::Voltage => "voltage",
    };
    widgets::section(ui, "cursors", "Cursors", Some(summary), true, |ui| {
        let c = &mut app.time.cursors;
        widgets::row(ui, "Type", |ui| {
            widgets::segmented(ui, &mut c.mode, &[(CursorMode::Off, "Off"), (CursorMode::Track, "Time"), (CursorMode::Voltage, "Voltage")]);
        });
        match c.mode {
            CursorMode::Off => {}
            CursorMode::Track => {
                if let Some(d) = d
                    && let Some(([ta, tb], vals)) = screen::track_readout(d, c, app.prefs.show)
                {
                    let dt = tb - ta;
                    egui::Grid::new("track").num_columns(4).spacing([10.0, 3.0]).show(ui, |ui| {
                        for h in ["", "A", "B", "B-A"] {
                            ui.label(widgets::small_label(h));
                        }
                        ui.end_row();
                        cell_row(ui, "Time", [si(ta, "s"), si(tb, "s"), si(dt, "s")], theme::p().ink);
                        for (src, [va, vb], unit) in &vals {
                            cell_row(ui, &src.display(), [si(*va, unit), si(*vb, unit), si(vb - va, unit)], src.color());
                        }
                        cell_row(ui, "1/Δt", [String::new(), String::new(), if dt != 0.0 { si(1.0 / dt.abs(), "Hz") } else { "--".into() }], theme::p().ink);
                    });
                }
            }
            CursorMode::Voltage => {
                widgets::row(ui, "On", |ui| {
                    widgets::segmented_with(
                        ui,
                        &mut c.source,
                        &[
                            (Source::Ch1, Seg::Colored("CH1", theme::p().ch1)),
                            (Source::Ch2, Seg::Colored("CH2", theme::p().ch2)),
                            (Source::Math, Seg::Colored("M", theme::p().math)),
                        ],
                        None,
                    );
                });
                if c.v[0].is_finite() && c.v[1].is_finite() {
                    let unit = d.and_then(|d| d.trace(c.source)).map_or("V", |t| t.unit);
                    egui::Grid::new("vcur").num_columns(4).spacing([10.0, 3.0]).show(ui, |ui| {
                        for h in ["", "A", "B", "B-A"] {
                            ui.label(widgets::small_label(h));
                        }
                        ui.end_row();
                        cell_row(ui, &c.source.display(), [si(c.v[0], unit), si(c.v[1], unit), si(c.v[1] - c.v[0], unit)], c.source.color());
                    });
                }
            }
        }
        widgets::about(ui, "Time cursors snap to real samples and read every trace at A and B. Drag the dashed lines on the screen.");
    });

    widgets::section(ui, "markers", "Markers", Some(&app.time.markers.len().to_string()), !app.time.markers.is_empty(), |ui| {
        if app.time.markers.is_empty() {
            widgets::caption(ui, "Double-click a trace to mark a sample.");
        }
        widgets::about(ui, "Double-click a trace on the screen to mark a sample. Right-click a marker to remove it.");
        let mut remove = None;
        if let Some(d) = d {
            for (n, m) in app.time.markers.iter().enumerate().take(12) {
                ui.horizontal(|ui| {
                    let Some(t) = d.trace(m.source) else { return };
                    let v = t.volts.get(m.index).copied().unwrap_or(f64::NAN);
                    ui.label(RichText::new(format!("M{}", n + 1)).font(egui::FontId::new(12.0, theme::mono_bold())));
                    ui.label(RichText::new(m.source.display()).font(theme::mono(12.0)).color(m.source.color()));
                    ui.label(RichText::new(format!("{}  {}", si(d.time(m.index as f64), "s"), si(v, t.unit))).font(theme::mono(12.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::icon_button(ui, Icon::Close, "Remove", 20.0).clicked() {
                            remove = Some(n);
                        }
                    });
                });
            }
            if app.time.markers.len() >= 2 {
                let (a, b) = (app.time.markers[0], app.time.markers[1]);
                let dt = d.time(b.index as f64) - d.time(a.index as f64);
                widgets::value_row(
                    ui,
                    "M2 - M1",
                    &format!("Δt {}  1/Δt {}", si(dt, "s"), if dt != 0.0 { si(1.0 / dt.abs(), "Hz") } else { "--".into() }),
                    theme::p().ink,
                );
            }
        }
        if let Some(n) = remove {
            super::undo::remove_marker(app, n);
        }
        if !app.time.markers.is_empty() && widgets::button(ui, Some(Icon::Trash), "Clear markers").clicked() {
            super::undo::clear_markers(app);
        }
    });

    super::mask_test::section(app, ui, d);
    super::limit_test::section(app, ui, d);

    widgets::section(ui, "choose", "Measurements", Some(&format!("{} shown", app.prefs.items.len())), true, |ui| {
        widgets::row(ui, "Over", |ui| {
            let mut gate = app.prefs.gate;
            if widgets::segmented(ui, &mut gate, &[(Gate::Record, "Record"), (Gate::Screen, "Screen"), (Gate::Cursors, "Cursors")]) {
                app.set_gate(gate);
            }
        });
        match (app.prefs.gate, app.gate_text()) {
            (Gate::Record, _) => {}
            (_, (_, true)) => widgets::caption(ui, "The time cursors are off: the whole record is measured."),
            (Gate::Screen, (text, _)) => widgets::caption(ui, format!("{text}: zoom in to measure a part of the record.")),
            (Gate::Cursors, (text, _)) => widgets::caption(ui, format!("{text}: drag A and B on the screen.")),
        }
        widgets::row(ui, "Statistics", |ui| {
            let mut on = app.prefs.per_cycle;
            if widgets::segmented(ui, &mut on, &[(false, "Per record"), (true, "Per cycle")]) {
                app.prefs.per_cycle = on;
            }
        });
        widgets::about(
            ui,
            "Over: the whole record, what a zoom shows of it, or what is between the time cursors.\n\nPer record: one value for each, the mean over its cycles. Per cycle: period, frequency, widths, duty, rise and fall count every cycle, so min, max and σ show the jitter.",
        );
        if let Some(it) = measurement_matrix(ui, &mut app.prefs.items) {
            app.hover_item = Some(it);
        }
        ui.horizontal(|ui| {
            if widgets::button(ui, None, "Defaults").on_hover_text("The default measurements in place of these (Ctrl+Z puts them back)").clicked()
                && app.prefs.items != MeasItem::defaults()
            {
                let before = super::undo::items(app);
                app.prefs.items = MeasItem::defaults();
                super::undo::record(app, "Measurements back to the defaults", "the default measurements", before);
            }
        });
    });
}

fn cell_row(ui: &mut Ui, name: &str, cells: [String; 3], color: egui::Color32) {
    ui.label(RichText::new(name).size(12.0).color(theme::p().muted));
    for c in cells {
        ui.label(RichText::new(c).font(theme::mono(12.0)).color(color));
    }
    ui.end_row();
}

/// The measurements to choose from, a check per source: the usual ones, and the rest under "More".
/// Returns the one under the pointer.
pub fn measurement_matrix(ui: &mut Ui, items: &mut Vec<MeasItem>) -> Option<MeasItem> {
    let usual = |k: &MeasKind| super::screen::QUICK_MEASURE.contains(k);
    let mut hovered = measurement_grid(ui, "usual", items, super::screen::QUICK_MEASURE.into_iter().chain(MeasKind::PAIR));
    let mut on: Vec<&str> = Vec::new();
    for it in items.iter().filter(|it| !usual(&it.kind) && !MeasKind::PAIR.contains(&it.kind)) {
        if !on.contains(&it.kind.name()) {
            on.push(it.kind.name());
        }
    }
    let set = if on.len() > 2 { format!("{} shown", on.len()) } else { on.join(", ") };
    widgets::more(ui, "measurements", &set, |ui| {
        let rest = |of: &[MeasKind]| of.iter().copied().filter(|k| !usual(k)).collect::<Vec<_>>();
        for (title, kinds) in [("Time", rest(&MeasKind::TIME)), ("Level", rest(&MeasKind::VOLTAGE)), ("Power", rest(&MeasKind::POWER))] {
            ui.add_space(4.0);
            ui.label(widgets::small_label(title));
            hovered = measurement_grid(ui, title, items, kinds).or(hovered);
        }
    });
    hovered
}

/// Rows of measurement kinds, a check per source; one check for those between the channels.
fn measurement_grid(ui: &mut Ui, id: &str, items: &mut Vec<MeasItem>, kinds: impl IntoIterator<Item = MeasKind>) -> Option<MeasItem> {
    let mut hovered = None;
    let mut cell = |ui: &mut Ui, it: MeasItem| {
        let mut on = items.contains(&it);
        let r = widgets::check(ui, &mut on, "");
        if r.changed() {
            if on {
                items.push(it);
            } else {
                items.retain(|x| *x != it);
            }
        }
        if r.hovered() {
            hovered = Some(it);
        }
    };
    egui::Grid::new(("meas_matrix", id)).num_columns(4).spacing([14.0, 2.0]).striped(true).show(ui, |ui| {
        // the columns of all the lists stand under each other
        ui.allocate_space(egui::vec2(118.0, 1.0));
        for s in Source::ALL {
            ui.label(RichText::new(s.label()).font(egui::FontId::new(11.0, theme::mono_bold())).color(s.color()));
        }
        ui.end_row();
        for kind in kinds {
            let pair = MeasKind::PAIR.contains(&kind);
            let name = if pair { format!("{} CH1→CH2", kind.name()) } else { kind.name().to_string() };
            ui.label(RichText::new(name).size(12.0).color(theme::p().ink)).on_hover_text(kind.about());
            if pair || kind.is_power() {
                cell(ui, MeasItem::new(kind, Source::Ch1));
            } else {
                for s in Source::ALL {
                    cell(ui, MeasItem::new(kind, s));
                }
            }
            ui.end_row();
        }
    });
    hovered
}

// --- Record --------------------------------------------------------------------------------------

fn record_tab(app: &mut HusbbApp, ui: &mut Ui, d: Option<&Derived>) {
    let n = app.pipe.history.len();
    if let Some(s) = &app.session {
        let (name, span, by, analysed) = (s.name.clone(), super::session_file::duration(s.span_s), s.written_by.clone(), s.analysed);
        widgets::section(ui, "history", "Session", Some(&format!("{n} records")), true, |ui| {
            widgets::value_row(ui, "File", &name, theme::p().ink);
            widgets::value_row(ui, "Span", &span, theme::p().ink);
            part_rows(app, ui);
            let stats = if analysed < n {
                format!("measuring {analysed} of {n}")
            } else {
                format!("all {n} records{}", if app.session.as_ref().is_some_and(|s| s.part.is_some()) { " of this part" } else { "" })
            };
            widgets::value_row(ui, "Statistics", &stats, theme::p().muted);
            if !by.is_empty() {
                widgets::value_row(ui, "Saved by", &by, theme::p().muted);
            }
            ui.horizontal(|ui| {
                if widgets::button_ex(ui, Some(Icon::SaveAs), "Save as...", app.session_job.is_none(), false).clicked() {
                    super::session_file::save_dialog(app);
                }
                if widgets::button_ex(ui, None, "As CSV...", app.session_job.is_none(), false)
                    .on_hover_text("Each record as a CSV file of its own, in a folder")
                    .clicked()
                {
                    super::session_file::save_tables(app);
                }
            });
            widgets::about(
                ui,
                "A saved session, shown in place of the live scope: step through it with ← / →. The measurement table and the trend cover all of its records.",
            );
        });
    } else {
        widgets::section(ui, "history", "History", Some(&format!("{n} records")), true, |ui| {
            widgets::row(ui, "Keep", |ui| {
                let items: Vec<(usize, String)> = [100usize, 500, 2000, 5000].iter().map(|&n| (n, format!("{n} records"))).collect();
                widgets::combo(ui, "hist_cap2", &mut app.prefs.history_cap, 130.0, &items);
            });
            ui.horizontal(|ui| {
                if widgets::button_ex(ui, Some(Icon::Trash), "Clear", n > 0, false).on_hover_text("Forget the records kept in memory").clicked() {
                    app.pipe.history.clear();
                    app.hold = None;
                    app.held_cache = None;
                }
            });
            ui.horizontal(|ui| {
                let idle = app.session_job.is_none();
                if widgets::button_ex(ui, Some(Icon::SaveAs), "Save session...", idle && n > 0, false)
                    .on_hover_text("All records with their settings, in one file")
                    .clicked()
                {
                    super::session_file::save_dialog(app);
                }
            });
            widgets::about(
                ui,
                "Every new record is kept in memory. Hold the screen and step back with ← / → to find a glitch the scope has already drawn over, or save them all as a session to look at later without the scope.",
            );
        });
    }

    recording(app, ui);

    widgets::section(ui, "log", "Measurement log", Some(if app.log.is_some() { "logging" } else { "off" }), app.log.is_some(), |ui| {
        folder_row(app, ui);
        let dir = app.prefs.export_dir.clone();
        let t = theme::p();
        match &app.log {
            Some(log) => {
                widgets::value_row(ui, "Rows", &log.rows.to_string(), t.stop);
                let of = log.limit.map_or(String::new(), |l| format!(" of {}", super::clock(l)));
                widgets::value_row(ui, "Time", &format!("{}{of}", super::clock(log.started.elapsed())), t.ink);
                widgets::value_row(ui, "File", &log.path.file_name().map_or(String::new(), |s| s.to_string_lossy().to_string()), t.ink);
                let (path, rows) = (log.path.clone(), log.rows);
                ui.horizontal(|ui| {
                    if widgets::button(ui, Some(Icon::Stop), "Stop log").clicked() {
                        app.log = None;
                        app.snack(format!("Saved {rows} rows to {}", path.display()));
                    }
                    if widgets::button(ui, Some(Icon::Folder), "Show").on_hover_text("Show the log in its folder").clicked() {
                        super::show_in_folder(&path);
                    }
                });
            }
            None => {
                widgets::row(ui, "Stop after", |ui| {
                    minutes_combo(ui, "log_limit", &mut app.prefs.log_minutes);
                });
                if widgets::button_ex(ui, Some(Icon::Record), "Start log", dir.is_some(), false)
                    .on_hover_text(if dir.is_some() { "Adds a row for every new record until you stop" } else { "Choose a folder first" })
                    .clicked()
                {
                    start_log(app, d);
                }
            }
        }
        widgets::about(
            ui,
            "A row with the time and every measurement in the table, for each new record. Good for long runs; Open (Ctrl+O) turns a log into a figure of the values over time.",
        );
        csv_format_link(app, ui);
        if let Some(d) = d
            && !app.prefs.items.is_empty()
        {
            let it = &app.prefs.items[0];
            widgets::value_row(ui, "Now", &format!("{} {}", it.label(), format_value(d.value(it), d.unit_of(it))), theme::p().muted);
        }
    });
}

/// Recording the raw records: into one file, or into a CSV file each.
fn recording(app: &mut HusbbApp, ui: &mut Ui) {
    let t = theme::p();
    let busy = app.stream.is_some() || app.wave_rec.is_some();
    widgets::section(ui, "rec", "Recording", Some(if busy { "recording" } else { "off" }), true, |ui| {
        if let Some(rec) = &app.stream {
            let of = rec.limit.map_or(String::new(), |l| format!(" of {}", super::clock(l)));
            widgets::value_row(ui, "Saved", &format!("{} records, {}", rec.records(), megabytes(rec.bytes())), t.stop);
            widgets::value_row(ui, "Time", &format!("{}{of}", super::clock(rec.started.elapsed())), t.ink);
            widgets::value_row(ui, "File", &rec.path.file_name().map_or(String::new(), |s| s.to_string_lossy().to_string()), t.ink);
            if widgets::button(ui, Some(Icon::Stop), "Stop recording").clicked() {
                super::session_file::stop_recording(app);
            }
        } else if let Some(rec) = &app.wave_rec {
            let of = if rec.limit > 0 { format!(" of {}", rec.limit) } else { String::new() };
            widgets::value_row(ui, "Saved", &format!("{}{of} records", rec.count), t.stop);
            widgets::value_row(ui, "Time", &super::clock(rec.started.elapsed()), t.ink);
            widgets::value_row(ui, "Folder", &rec.dir.file_name().map_or(String::new(), |s| s.to_string_lossy().to_string()), t.ink);
            let (dir, count) = (rec.dir.clone(), rec.count);
            if widgets::button(ui, Some(Icon::Stop), "Stop recording").clicked() {
                app.wave_rec = None;
                app.snack(format!("Saved {count} records to {}", dir.display()));
            }
        } else {
            recording_setup(app, ui);
        }
        widgets::about(
            ui,
            "Keeps the raw data of every record, for hours if need be, whatever the window shows. Open the file later (Ctrl+O), without the scope: step through it, measure, zoom, and make figures of it.",
        );
    });
}

fn recording_setup(app: &mut HusbbApp, ui: &mut Ui) {
    folder_row(app, ui);
    let dir = app.prefs.export_dir.is_some();
    widgets::row(ui, "Save as", |ui| {
        widgets::segmented(ui, &mut app.prefs.rec_csv, &[(false, "One file"), (true, "CSV files")]);
    });
    widgets::row(ui, "Stop after", |ui| {
        if app.prefs.rec_csv {
            let mut counts = vec![0u64, 10, 50, 100, 500, 1000];
            if !counts.contains(&app.prefs.rec_limit) {
                counts.push(app.prefs.rec_limit);
                counts.sort_unstable();
            }
            let items: Vec<(u64, String)> = counts.iter().map(|&n| (n, if n == 0 { "Until stopped".to_string() } else { format!("{n} records") })).collect();
            widgets::combo(ui, "rec_limit", &mut app.prefs.rec_limit, 150.0, &items);
        } else {
            minutes_combo(ui, "rec_minutes", &mut app.prefs.rec_minutes);
        }
    });
    ui.horizontal(|ui| {
        if widgets::button_ex(ui, Some(Icon::Record), "Start recording", dir && app.session.is_none(), false)
            .on_hover_text(if dir { "Saves every new record until you stop" } else { "Choose a folder first" })
            .clicked()
        {
            start_recording(app);
        }
        if let Some(path) = app.last_recording.clone()
            && widgets::button_ex(ui, Some(Icon::Folder), "Open the last", app.session_job.is_none(), false).on_hover_text(path.display().to_string()).clicked()
        {
            super::session_file::open(app, path);
        }
    });
    if app.prefs.rec_csv {
        csv_format_link(app, ui);
    } else {
        ui.add_enabled_ui(dir, |ui| {
            widgets::check(ui, &mut app.prefs.rec_auto, "Always record when the scope is connected")
                .on_hover_text("A recording starts by itself with every connection, so the raw data are there whatever happens. About 25 MB an hour.");
        });
    }
}

/// Which part of a long recording is open, and the way to the others.
fn part_rows(app: &mut HusbbApp, ui: &mut Ui) {
    let n = app.pipe.history.len() as u64;
    let Some(p) = app.session.as_ref().and_then(|s| s.part.clone()) else { return };
    let all = p.of.records();
    if n >= all {
        return;
    }
    let id = egui::Id::unique("part-at");
    let mut at = ui.data(|d| d.get_temp::<u64>(id)).unwrap_or(p.first);
    widgets::value_row(ui, "In view", &format!("{} to {} of {all}", p.first + 1, p.first + n), theme::p().ink);
    widgets::row(ui, "Go to", |ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 8.0).max(80.0);
        let r = ui.add_enabled(app.session_job.is_none(), egui::Slider::new(&mut at, 0..=all - 1).show_value(false));
        if r.dragged() || r.has_focus() {
            ui.data_mut(|d| d.insert_temp(id, at));
            if let Some(t) = p.of.time_of(at) {
                r.show_tooltip_text(format!("record {}, {}", at + 1, t.format("%H:%M:%S")));
            }
        }
        if r.drag_stopped() || r.clicked() {
            ui.data_mut(|d| d.remove::<u64>(id));
            super::session_file::go_to_part(app, at, false);
        }
    });
}

/// "840 kB", "12.4 MB".
fn megabytes(n: u64) -> String {
    if n < 1_000_000 { format!("{} kB", n / 1000) } else { format!("{:.1} MB", n as f64 * 1e-6) }
}

/// How long something runs before it stops by itself; 0 minutes until it is stopped.
fn minutes_combo(ui: &mut Ui, id: &str, value: &mut u32) {
    let mut minutes = vec![0u32, 1, 10, 30, 60, 480, 1440];
    if !minutes.contains(value) {
        minutes.push(*value);
        minutes.sort_unstable();
    }
    let items: Vec<(u32, String)> = minutes
        .iter()
        .map(|&m| {
            let text = match m {
                0 => "Until stopped".to_string(),
                m if m < 60 || m % 60 != 0 => format!("{m} min"),
                m => format!("{} h", m / 60),
            };
            (m, text)
        })
        .collect();
    widgets::combo(ui, id, value, 150.0, &items);
}

/// Starts saving every new record, as chosen in the Record tab.
pub fn start_recording(app: &mut HusbbApp) {
    if !app.prefs.rec_csv {
        super::session_file::start_recording(app);
        return;
    }
    let Some(dir) = app.prefs.export_dir.clone() else { return };
    match WaveRecorder::start(&dir, &format!("{APP_NAME}_{MODEL}"), app.prefs.csv, app.prefs.rec_limit) {
        Ok(r) => app.wave_rec = Some(r),
        Err(e) => app.snack(format!("Error: {e}")),
    }
}

/// Starts a measurement log of the table's measurements in the export folder.
pub fn start_log(app: &mut HusbbApp, d: Option<&Derived>) {
    let Some(dir) = app.prefs.export_dir.clone() else { return };
    let cols: Vec<String> = app
        .prefs
        .items
        .iter()
        .map(|it| {
            let unit = d.map_or_else(|| it.kind.unit("V").to_string(), |d| d.unit_of(it).to_string());
            format!("{} [{}]", it.label(), unit)
        })
        .collect();
    let comments = d.map_or_else(Vec::new, |d| super::csv_comments(d, app.prefs.show));
    let limit = (app.prefs.log_minutes > 0).then(|| std::time::Duration::from_secs(app.prefs.log_minutes as u64 * 60));
    match MeasureLog::start(&dir, &format!("{APP_NAME}_{MODEL}"), &cols, app.prefs.csv, &comments, limit) {
        Ok(l) => {
            app.log = Some(l);
            app.log_items = app.prefs.items.clone();
        }
        Err(e) => app.snack(format!("Error: {e}")),
    }
}

/// The CSV format the files are written in, with a link to change it.
fn csv_format_link(app: &mut HusbbApp, ui: &mut Ui) {
    let f = &app.prefs.csv;
    let sep = match f.sep_char() {
        ',' => "commas",
        ';' => "semicolons",
        _ => "tabs",
    };
    let point = if f.decimal_comma { "decimal commas" } else { "decimal points" };
    let text = format!("{sep}, {point}, time in {}{}", f.time_unit().replace("us", "\u{b5}s"), if f.header { ", settings on top" } else { "" });
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(text).size(11.5).color(theme::p().muted));
        if ui.link(RichText::new("Change").size(11.5)).on_hover_text("Settings, Export and files: the CSV format").clicked() {
            app.open_settings(super::settings::Section::Files);
        }
    });
}

/// The folder recordings, logs and exports go to, with a button to choose it.
fn folder_row(app: &mut HusbbApp, ui: &mut Ui) {
    widgets::row(ui, "Folder", |ui| {
        let (text, color) = match &app.prefs.export_dir {
            Some(d) => (d.display().to_string(), theme::p().ink),
            None => ("Not set".to_string(), theme::p().muted),
        };
        let w = (ui.available_width() - 96.0).max(40.0);
        ui.allocate_ui_with_layout(vec2(w, theme::p().control_h), Layout::left_to_right(Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(text).font(theme::mono(11.5)).color(color)).truncate()).on_hover_text("Also in Settings: Export folder");
        });
        if widgets::button(ui, Some(Icon::Folder), "Choose").clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            app.prefs.export_dir = Some(dir);
        }
    });
}

/// Formulas offered as starting points: text, unit, what it shows.
const FORMULA_EXAMPLES: [(&str, &str, &str); 8] = [
    ("ch1 * ch2", "W", "Power, CH1 voltage times CH2 current"),
    ("ch2 / 0.1", "A", "Current through a 0.1 Ω shunt on CH2"),
    ("(ch1 - ch2) / 1.6k", "A", "Current through a 1.6 kΩ resistor between CH1 and CH2"),
    ("ch1 - ch2", "V", "Differential voltage"),
    ("ch1 / ch2", "Ω", "Impedance, CH1 voltage over CH2 current"),
    ("sqrt(ch1^2 + ch2^2)", "V", "Magnitude of an I/Q pair"),
    ("atan2(ch2, ch1) * 180 / pi", "°", "Phase of an I/Q pair"),
    ("db(ch2 / ch1)", "dB", "Gain in decibels, sample by sample"),
];

/// The math formula: the text, what is wrong with it, its unit and a few examples.
fn formula_editor(ui: &mut Ui, p: &mut super::Prefs, parsed: Option<&Result<husbb::expr::Expr, String>>) {
    let t = theme::p();
    let error = parsed.and_then(|r| r.as_ref().err());
    ui.scope(|ui| {
        if error.is_some() {
            ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0, t.stop);
        }
        let w = ui.available_width();
        ui.add_sized([w, t.control_h], egui::TextEdit::singleline(&mut p.math_formula).font(theme::mono(12.5)).hint_text("e.g. ch1 * ch2"))
            .on_hover_text("A formula of ch1 and ch2 (volts at each sample) and t (seconds from the trigger)");
    });
    if let Some(e) = error {
        ui.label(RichText::new(e).size(12.0).color(t.stop));
    }
    widgets::row(ui, "Unit", |ui| {
        let mut unit = super::analysis::math_unit(&p.math_unit);
        let items: Vec<(&'static str, String)> =
            super::analysis::MATH_UNITS.iter().map(|&u| (u, if u.is_empty() { "none".to_string() } else { u.to_string() })).collect();
        if widgets::combo(ui, "math_unit", &mut unit, 64.0, &items) {
            p.math_unit = unit.to_string();
        }
        ui.menu_button(RichText::new("Examples").size(12.5), |ui| {
            for (f, unit, what) in FORMULA_EXAMPLES {
                let r = ui.add(egui::Button::new(RichText::new(f).font(theme::mono(12.0)))).on_hover_text(what);
                if r.clicked() {
                    p.math_formula = f.to_string();
                    p.math_unit = unit.to_string();
                    ui.close();
                }
            }
        });
    });
    widgets::caption(
        ui,
        "ch1, ch2 in volts, t in seconds. Numbers take p n u m k M G: 1.6k. + - * / ^, sin cos tan atan2 exp ln log10 db sqrt abs sign min max pow hypot clamp step floor round, pi and e.",
    );
}
