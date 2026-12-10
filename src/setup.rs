//! The scope's state as a file: channels, timebase, trigger and the other settings HUSBB reads,
//! captured from the newest record and the polled properties, and the commands that bring a scope
//! back to it. Only allowlisted commands are produced, and the generator output is never switched
//! on by a recalled setup: a circuit may be connected to it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::acquire::{Command, Frame};
use crate::props::{Kind, Prop, Value};
use crate::protocol::COUNTS_PER_DIV;
use crate::scope::{Slope, Sweep};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelSetup {
    pub on: bool,
    /// Volts per division at the probe tip.
    pub scale: f64,
    /// Position of the trace, volts.
    pub offset: f64,
}

impl Default for ChannelSetup {
    fn default() -> Self {
        Self { on: true, scale: 1.0, offset: 0.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScopeSetup {
    pub channels: [ChannelSetup; 2],
    /// Seconds per division.
    pub timebase: f64,
    pub trigger_source: usize,
    pub trigger_level: f64,
    pub trigger_slope: Slope,
    pub trigger_sweep: Sweep,
    /// Other settings as the scope printed them, by SCPI name.
    pub props: BTreeMap<String, String>,
}

impl Default for ScopeSetup {
    fn default() -> Self {
        Self {
            channels: [ChannelSetup::default(); 2],
            timebase: 1e-3,
            trigger_source: 1,
            trigger_level: 0.0,
            trigger_slope: Slope::Rising,
            trigger_sweep: Sweep::Auto,
            props: BTreeMap::new(),
        }
    }
}

/// The properties a setup keeps, in the order they are restored: probes first, since they change
/// what a V/div means.
fn kept() -> Vec<Prop> {
    let mut out = vec![Prop::Probe(1), Prop::Probe(2)];
    out.extend(Prop::SCOPE);
    out.extend(Prop::GENERATOR.iter().copied().filter(|p| *p != Prop::DdsOutput));
    out
}

/// The list word a scope reply stands for: the long form or the SCPI short form ("SQUA" for
/// "SQUAre", "CHAN1" for "CHANnel1").
fn canonical(list: &[&'static str], reply: &str) -> Option<&'static str> {
    let r = reply.trim().trim_matches('"').to_ascii_uppercase();
    list.iter().copied().find(|w| {
        let short: String = w.chars().filter(|c| !c.is_ascii_lowercase()).collect();
        w.to_ascii_uppercase() == r || short == r
    })
}

/// The value to send for a reply, if the reply makes sense for the property.
pub fn value_of(p: Prop, reply: &str) -> Option<Value> {
    let r = reply.trim();
    match p.kind() {
        Kind::Switch => match r.to_ascii_uppercase().as_str() {
            "ON" | "1" => Some(Value::On(true)),
            "OFF" | "0" => Some(Value::On(false)),
            _ => None,
        },
        Kind::Choice(list) => canonical(list, r).map(|w| Value::Word(w.to_string())),
        Kind::Number(_) | Kind::Values(_) | Kind::Integer(..) => r.parse::<f64>().ok().filter(|v| v.is_finite()).map(Value::Num),
    }
}

impl ScopeSetup {
    /// The state shown by `frame` and the polled `props`.
    pub fn capture(frame: &Frame, props: &BTreeMap<Prop, String>) -> Self {
        let h = &frame.acq.header;
        let s = &frame.settings;
        let mut channels = [ChannelSetup::default(); 2];
        for (k, c) in channels.iter_mut().enumerate() {
            c.on = h.enabled[k];
            c.scale = h.volts_per_div[k];
            c.offset = h.offsets[k] as f64 / COUNTS_PER_DIV * h.volts_per_div[k];
        }
        let props = kept().into_iter().filter_map(|p| Some((p.scpi(), props.get(&p)?.trim().to_string()))).filter(|(_, v)| !v.is_empty()).collect();
        ScopeSetup {
            channels,
            timebase: s.timebase,
            trigger_source: s.trigger_source,
            trigger_level: s.trigger_level,
            trigger_slope: s.trigger_slope,
            trigger_sweep: s.trigger_sweep,
            props,
        }
    }

    /// Commands that bring the scope to this state.
    pub fn commands(&self) -> Vec<Command> {
        let by_name: BTreeMap<String, Prop> = kept().into_iter().map(|p| (p.scpi(), p)).collect();
        let set = |p: Prop| -> Option<Command> {
            let reply = self.props.get(&p.scpi())?;
            let v = value_of(p, reply)?;
            p.command(&v).map(|_| Command::Set(p, v))
        };
        let mut out: Vec<Command> = [Prop::Probe(1), Prop::Probe(2)].into_iter().filter_map(set).collect();
        for (k, c) in self.channels.iter().enumerate() {
            let ch = k + 1;
            out.push(Command::ChannelDisplay(ch, c.on));
            if c.scale.is_finite() && c.scale > 0.0 {
                out.push(Command::ChannelScale(ch, c.scale));
            }
            if c.offset.is_finite() {
                out.push(Command::ChannelOffset(ch, c.offset));
            }
        }
        if self.timebase.is_finite() && self.timebase > 0.0 {
            out.push(Command::Timebase(self.timebase));
        }
        out.push(Command::TriggerSource(self.trigger_source.clamp(1, 2)));
        if self.trigger_level.is_finite() {
            out.push(Command::TriggerLevel(self.trigger_level));
        }
        out.push(Command::TriggerSlope(self.trigger_slope));
        out.push(Command::TriggerSweep(self.trigger_sweep));
        // the rest by name, in the order of `kept`; unknown names from other versions are skipped
        for p in kept().into_iter().skip(2) {
            if by_name.contains_key(&p.scpi())
                && let Some(c) = set(p)
            {
                out.push(c);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::DemoScope;
    use std::sync::Arc;
    use std::time::Instant;

    #[test]
    fn replies_to_values() {
        assert_eq!(value_of(Prop::DdsType, "SQUA"), Some(Value::Word("SQUAre".into())));
        assert_eq!(value_of(Prop::DdsType, "sine"), Some(Value::Word("SINE".into())));
        assert_eq!(value_of(Prop::BwLimit(1), "1"), Some(Value::On(true)));
        assert_eq!(value_of(Prop::Probe(2), "1.000000e+01"), Some(Value::Num(10.0)));
        assert_eq!(value_of(Prop::DdsType, "BANANA"), None);
    }

    /// A setup captured from one simulated scope brings a second one to the same state.
    #[test]
    fn capture_and_restore() {
        let mut a = DemoScope::default();
        for c in [
            Command::ChannelScale(1, 0.2),
            Command::ChannelOffset(1, -0.4),
            Command::ChannelDisplay(2, false),
            Command::Timebase(5e-4),
            Command::TriggerLevel(0.7),
            Command::TriggerSlope(Slope::Falling),
            Command::Set(Prop::Coupling(1), Value::Word("AC".into())),
            Command::Set(Prop::DdsFreq, Value::Num(2500.0)),
            Command::Set(Prop::DdsOutput, Value::On(true)),
        ] {
            a.apply(&c);
        }
        let (acq, settings) = a.acquire();
        let frame = Frame { acq: Arc::new(acq), settings, changed_at: Instant::now(), seq: 1 };
        let setup = ScopeSetup::capture(&frame, a.props());
        assert!(!setup.channels[1].on);
        assert!((setup.channels[0].scale - 0.2).abs() < 1e-9 && (setup.channels[0].offset + 0.4).abs() < 0.01, "{setup:?}");

        let mut b = DemoScope::default();
        for c in setup.commands() {
            assert!(!matches!(c, Command::Set(Prop::DdsOutput, _)), "a setup never switches the generator on");
            b.apply(&c);
        }
        let (acq_b, settings_b) = b.acquire();
        let frame_b = Frame { acq: Arc::new(acq_b), settings: settings_b, changed_at: Instant::now(), seq: 1 };
        let again = ScopeSetup::capture(&frame_b, b.props());
        assert_eq!(again.channels, setup.channels);
        assert_eq!((again.timebase, again.trigger_level, again.trigger_slope), (setup.timebase, setup.trigger_level, setup.trigger_slope));
        assert_eq!(again.props.get(&Prop::Coupling(1).scpi()), setup.props.get(&Prop::Coupling(1).scpi()));
        assert_eq!(again.props.get(&Prop::DdsFreq.scpi()), setup.props.get(&Prop::DdsFreq.scpi()));
    }
}
