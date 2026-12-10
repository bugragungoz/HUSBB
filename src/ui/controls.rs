//! Controls for scope and generator properties: each shows the value the scope reported and
//! sends a validated command when changed.

use std::collections::BTreeMap;

use eframe::egui::{self, RichText, Ui};

use husbb::acquire::{Acquirer, Command};
use husbb::measure::{parse_si, si};
use husbb::props::{Kind, Prop, Value};

use super::theme;
use super::widgets;

/// Friendly label for an SCPI word.
pub fn word_label(w: &str) -> String {
    match w {
        "CHANnel1" => "CH1".into(),
        "CHANnel2" => "CH2".into(),
        "POSItive" | "POSITIVE" => "Positive".into(),
        "NEGAtive" | "NEGATIVE" => "Negative".into(),
        "FALLing" => "Negative".into(),
        "DOUBle" => "Either".into(),
        "RISIng" | "RAISING" => "Rising".into(),
        "FALLING" => "Falling".into(),
        "GREAt" => ">".into(),
        "LESS" => "<".into(),
        "EQUAl" => "=".into(),
        "NEQUal" => "≠".into(),
        "NORMal" => "Normal".into(),
        "AVERage" => "Average".into(),
        "PEAK" => "Peak".into(),
        "HRESolution" => "Hi-res".into(),
        "MAIN" => "YT".into(),
        "XY" => "XY".into(),
        "ROLL" => "Roll".into(),
        "EDGE" => "Edge".into(),
        "PULSe" => "Pulse width".into(),
        "SLOPe" => "Slope".into(),
        "TIMeout" => "Timeout".into(),
        "WINdow" => "Window".into(),
        "INTerval" => "Interval".into(),
        "UNDerthrow" => "Runt".into(),
        "TV" => "Video".into(),
        "ALINes" => "All lines".into(),
        "LINEs" => "Line no.".into(),
        "FIEld1" => "Odd field".into(),
        "FIEld2" => "Even field".into(),
        "AFIelds" => "All fields".into(),
        "SINE" => "Sine".into(),
        "SQUAre" => "Square".into(),
        "RAMP" => "Ramp".into(),
        "EXP" => "Exp".into(),
        "NOISe" => "Noise".into(),
        "N_CYCLE" => "N cycles".into(),
        "INFInit" => "Infinite".into(),
        "EXT" => "External".into(),
        "MANU" => "Manual".into(),
        other => other.to_string(),
    }
}

/// Does the scope's reply `reply` name the word `word`? (long or short SCPI form, any case)
pub fn reply_is(reply: &str, word: &str) -> bool {
    let r = reply.trim().trim_matches('"').to_ascii_uppercase();
    if r.is_empty() {
        return false;
    }
    let long = word.to_ascii_uppercase();
    let short: String = word.chars().filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_').collect();
    if r == long || r == short {
        return true;
    }
    // "CH1" for "CHANnel1"
    if long.starts_with("CHANNEL") && r.starts_with("CH") && r.ends_with(&long[7..]) {
        return true;
    }
    r.len() >= short.len() && long.starts_with(&r)
}

pub fn reply_on(reply: Option<&String>) -> Option<bool> {
    let r = reply?.trim().to_ascii_uppercase();
    match r.as_str() {
        "ON" | "1" => Some(true),
        "OFF" | "0" => Some(false),
        _ => None,
    }
}

pub fn reply_num(reply: Option<&String>) -> Option<f64> {
    reply?.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The current choice of a property, as one of its words.
pub fn current_word(p: Prop, props: &BTreeMap<Prop, String>) -> Option<&'static str> {
    let Kind::Choice(list) = p.kind() else { return None };
    let reply = props.get(&p)?;
    list.iter().copied().find(|w| reply_is(reply, w))
}

/// A text field for a number with SI prefix (`1.5k`, `200m`); the value is sent on Enter or when
/// the field loses focus. Shows the scope's value while not being edited.
pub fn num_entry(ui: &mut Ui, id_salt: impl std::hash::Hash + std::fmt::Debug, current: Option<f64>, unit: &str, width: f32, enabled: bool) -> Option<f64> {
    let id = ui.make_persistent_id(("num_entry", id_salt));
    let shown = current.map_or("--".to_string(), |v| match unit {
        "%" => format!("{v:.2}%"),
        "" => format!("{v}"),
        u => si(v, u),
    });
    let mut text: String = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| shown.clone());
    let resp = ui.add_enabled(enabled, egui::TextEdit::singleline(&mut text).desired_width(width).font(theme::mono(12.5)).align(egui::Align2::CENTER_CENTER));
    let mut out = None;
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    } else {
        if resp.lost_focus() && text != shown {
            out = parse_si(&text, unit);
        }
        ui.data_mut(|d| d.remove::<String>(id));
    }
    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        out = None;
    }
    out
}

/// One property as a labelled row.
pub fn prop_row(ui: &mut Ui, label: &str, p: Prop, props: &BTreeMap<Prop, String>, acq: &Acquirer, enabled: bool) {
    widgets::row(ui, label, |ui| prop_control(ui, p, props, acq, enabled));
}

/// The control alone.
pub fn prop_control(ui: &mut Ui, p: Prop, props: &BTreeMap<Prop, String>, acq: &Acquirer, enabled: bool) {
    let reply = props.get(&p);
    ui.add_enabled_ui(enabled, |ui| match p.kind() {
        Kind::Choice(list) => {
            let mut cur = current_word(p, props).unwrap_or("");
            let before = cur;
            let short = list.len() <= 4 && list.iter().map(|w| word_label(w).len()).sum::<usize>() <= 22;
            if short {
                let labels: Vec<(String, &'static str)> = list.iter().map(|w| (word_label(w), *w)).collect();
                let items: Vec<(&'static str, widgets::Seg)> = labels.iter().map(|(l, w)| (*w, widgets::Seg::Text(l.as_str()))).collect();
                widgets::segmented_with(ui, &mut cur, &items, None);
            } else {
                let items: Vec<(&'static str, String)> = list.iter().map(|w| (*w, word_label(w))).collect();
                widgets::combo(ui, &format!("{p:?}"), &mut cur, 150.0, &items);
            }
            if cur != before && !cur.is_empty() {
                acq.send(Command::Set(p, Value::Word(cur.to_string())));
            }
        }
        Kind::Switch => {
            let mut on = reply_on(reply).unwrap_or(false);
            if widgets::toggle(ui, &mut on).changed() {
                acq.send(Command::Set(p, Value::On(on)));
            }
            ui.label(
                RichText::new(match reply_on(reply) {
                    Some(true) => "on",
                    Some(false) => "off",
                    None => "--",
                })
                .size(12.0)
                .color(theme::p().muted),
            );
        }
        Kind::Number(unit) => {
            if let Some(v) = num_entry(ui, format!("{p:?}"), reply_num(reply), unit, 120.0, enabled) {
                acq.send(Command::Set(p, Value::Num(v)));
            }
        }
        Kind::Values(list) => {
            let cur = reply_num(reply);
            let mut sel = cur.and_then(|c| list.iter().copied().find(|v| (v - c).abs() <= 1e-6 * v.abs().max(1.0))).unwrap_or(f64::NAN);
            let before = sel;
            let items: Vec<(f64, String)> = list.iter().map(|v| (*v, value_label(p, *v))).collect();
            egui::ComboBox::from_id_salt(format!("{p:?}"))
                .width(120.0)
                .selected_text(RichText::new(if sel.is_nan() { "--".to_string() } else { value_label(p, sel) }).size(12.5))
                .show_ui(ui, |ui| {
                    for (v, l) in &items {
                        if ui.selectable_label(*v == sel, RichText::new(l).size(12.5)).clicked() {
                            sel = *v;
                        }
                    }
                });
            if sel != before && !sel.is_nan() {
                acq.send(Command::Set(p, Value::Num(sel)));
            }
        }
        Kind::Integer(lo, hi) => {
            if let Some(v) = num_entry(ui, format!("{p:?}"), reply_num(reply), "", 90.0, enabled) {
                let v = v.round().clamp(lo as f64, hi as f64);
                acq.send(Command::Set(p, Value::Num(v)));
            }
        }
    });
}

fn value_label(p: Prop, v: f64) -> String {
    match p {
        Prop::Probe(_) => format!("{v}x"),
        Prop::AcqPoints => {
            if v >= 1e6 {
                format!("{}M points", v / 1e6)
            } else {
                format!("{}K points", v / 1e3)
            }
        }
        _ => format!("{v}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies() {
        assert!(reply_is("POSI", "POSItive"));
        assert!(!reply_is("PO", "POSItive"));
        assert!(reply_is("POSITIVE", "POSItive"));
        assert!(reply_is("CH2", "CHANnel2"));
        assert!(reply_is("CHANnel1", "CHANnel1"));
        assert!(!reply_is("CH1", "CHANnel2"));
        assert!(reply_is("SQUA", "SQUAre"));
        assert!(!reply_is("S", "SINE"));
        assert!(reply_is("N_CYCLE", "N_CYCLE"));
    }
}
