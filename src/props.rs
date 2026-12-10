//! Scope and generator settings beyond the basics, as a closed list of SCPI properties.
//!
//! Every value a property accepts was read from the DSO2D15 firmware (`phoenix`, the SCPI handler
//! of each command compares its argument against a string table). HUSBB can only send these
//! properties, with these values; anything else is rejected before it reaches USB.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Prop {
    // vertical, per channel (1 or 2)
    Coupling(u8),
    BwLimit(u8),
    Invert(u8),
    Probe(u8),
    // acquisition and horizontal
    AcqType,
    AcqCount,
    AcqPoints,
    TbMode,
    TbPosition,
    // trigger, common
    TrigMode,
    Holdoff,
    NReject,
    // pulse width
    PulseSource,
    PulsePolarity,
    PulseWhen,
    PulseWidth,
    PulseLevel,
    // slope (rise/fall time)
    SlopeSource,
    SlopePolarity,
    SlopeWhen,
    SlopeWidth,
    SlopeHigh,
    SlopeLow,
    // timeout (overtime)
    TimeoutSource,
    TimeoutPolarity,
    TimeoutWidth,
    TimeoutLevel,
    // window
    WindowSource,
    WindowHigh,
    WindowLow,
    // interval
    IntervalSource,
    IntervalSlope,
    IntervalWhen,
    IntervalTime,
    IntervalLevel,
    // runt (under amplitude)
    RuntSource,
    RuntPolarity,
    RuntWhen,
    RuntTime,
    RuntHigh,
    RuntLow,
    // video
    TvSource,
    TvStandard,
    TvMode,
    TvPolarity,
    TvLine,
    // generator (DDS)
    DdsOutput,
    DdsType,
    DdsFreq,
    DdsAmp,
    DdsOffset,
    DdsDuty,
    DdsModOn,
    DdsModType,
    DdsModWave,
    DdsModFreq,
    DdsModDepth,
    DdsBurstOn,
    DdsBurstType,
    DdsBurstCount,
    DdsBurstSource,
    DdsBurstSlope,
    DdsBurstGate,
}

/// What a property's argument is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// One of these words (SCPI spelling).
    Choice(&'static [&'static str]),
    /// ON / OFF.
    Switch,
    /// A number in this unit.
    Number(&'static str),
    /// One of these numbers.
    Values(&'static [f64]),
    /// An integer in this range.
    Integer(i64, i64),
}

const SOURCES: &[&str] = &["CHANnel1", "CHANnel2"];
const POLARITY: &[&str] = &["POSItive", "NEGAtive"];
const WHEN: &[&str] = &["GREAt", "LESS", "EQUAl", "NEQUal"];
pub const DDS_TYPES: &[&str] = &["SINE", "SQUAre", "RAMP", "EXP", "NOISe", "DC", "ARB1", "ARB2", "ARB3", "ARB4"];

impl Prop {
    pub fn is_dds(self) -> bool {
        self >= Prop::DdsOutput
    }

    /// SCPI path, without argument or `?`.
    pub fn scpi(self) -> String {
        let s: &str = match self {
            Prop::Coupling(ch) => return format!(":CHANnel{ch}:COUPling"),
            Prop::BwLimit(ch) => return format!(":CHANnel{ch}:BWLimit"),
            Prop::Invert(ch) => return format!(":CHANnel{ch}:INVert"),
            Prop::Probe(ch) => return format!(":CHANnel{ch}:PROBe"),
            Prop::AcqType => ":ACQuire:TYPE",
            Prop::AcqCount => ":ACQuire:COUNt",
            Prop::AcqPoints => ":ACQuire:POINts",
            Prop::TbMode => ":TIMebase:MODE",
            Prop::TbPosition => ":TIMebase:POSition",
            Prop::TrigMode => ":TRIGger:MODE",
            Prop::Holdoff => ":TRIGger:HOLDoff",
            Prop::NReject => ":TRIGger:NREJect",
            Prop::PulseSource => ":TRIGger:PULSe:SOURce",
            Prop::PulsePolarity => ":TRIGger:PULSe:POLarity",
            Prop::PulseWhen => ":TRIGger:PULSe:WHEN",
            Prop::PulseWidth => ":TRIGger:PULSe:WIDth",
            Prop::PulseLevel => ":TRIGger:PULSe:LEVel",
            Prop::SlopeSource => ":TRIGger:SLOPe:SOURce",
            Prop::SlopePolarity => ":TRIGger:SLOPe:POLarity",
            Prop::SlopeWhen => ":TRIGger:SLOPe:WHEN",
            Prop::SlopeWidth => ":TRIGger:SLOPe:WIDth",
            Prop::SlopeHigh => ":TRIGger:SLOPe:ALEVel",
            Prop::SlopeLow => ":TRIGger:SLOPe:BLEVel",
            Prop::TimeoutSource => ":TRIGger:TIMeout:SOURce",
            Prop::TimeoutPolarity => ":TRIGger:TIMeout:POLarity",
            Prop::TimeoutWidth => ":TRIGger:TIMeout:WIDth",
            Prop::TimeoutLevel => ":TRIGger:TIMeout:LEVel",
            Prop::WindowSource => ":TRIGger:WINDOw:SOURce",
            Prop::WindowHigh => ":TRIGger:WINDOw:ALEVel",
            Prop::WindowLow => ":TRIGger:WINDOw:BLEVel",
            Prop::IntervalSource => ":TRIGger:INTERVAl:SOURce",
            Prop::IntervalSlope => ":TRIGger:INTERVAl:SLOp",
            Prop::IntervalWhen => ":TRIGger:INTERVAl:WHEN",
            Prop::IntervalTime => ":TRIGger:INTERVAl:TIME",
            Prop::IntervalLevel => ":TRIGger:INTERVAl:ALEVel",
            Prop::RuntSource => ":TRIGger:UNDER_Am:SOURce",
            Prop::RuntPolarity => ":TRIGger:UNDER_Am:POLarity",
            Prop::RuntWhen => ":TRIGger:UNDER_Am:WHEN",
            Prop::RuntTime => ":TRIGger:UNDER_Am:TIME",
            Prop::RuntHigh => ":TRIGger:UNDER_Am:ALEVel",
            Prop::RuntLow => ":TRIGger:UNDER_Am:BLEVel",
            Prop::TvSource => ":TRIGger:TV:SOURce",
            Prop::TvStandard => ":TRIGger:TV:STANdard",
            Prop::TvMode => ":TRIGger:TV:MODE",
            Prop::TvPolarity => ":TRIGger:TV:POLarity",
            Prop::TvLine => ":TRIGger:TV:LINE",
            Prop::DdsOutput => ":DDS:SWITch",
            Prop::DdsType => ":DDS:TYPE",
            Prop::DdsFreq => ":DDS:FREQ",
            Prop::DdsAmp => ":DDS:AMP",
            Prop::DdsOffset => ":DDS:OFFSet",
            Prop::DdsDuty => ":DDS:DUTY",
            Prop::DdsModOn => ":DDS:WAVE:MODE",
            Prop::DdsModType => ":DDS:MODE:TYPE",
            Prop::DdsModWave => ":DDS:MODE:WAVE:TYPE",
            Prop::DdsModFreq => ":DDS:MODE:FREQ",
            Prop::DdsModDepth => ":DDS:MODE:DEPThordeviation",
            Prop::DdsBurstOn => ":DDS:BURSt:SWITch",
            Prop::DdsBurstType => ":DDS:BURSt:TYPE",
            Prop::DdsBurstCount => ":DDS:BURSt:CNT",
            Prop::DdsBurstSource => ":DDS:BURSt:SRC",
            Prop::DdsBurstSlope => ":DDS:BURSt:SLOPE",
            Prop::DdsBurstGate => ":DDS:BURSt:GATE:POLArity",
        };
        s.to_string()
    }

    pub fn kind(self) -> Kind {
        match self {
            Prop::Coupling(_) => Kind::Choice(&["DC", "AC", "GND"]),
            Prop::BwLimit(_) | Prop::Invert(_) | Prop::NReject | Prop::DdsOutput | Prop::DdsModOn | Prop::DdsBurstOn => Kind::Switch,
            Prop::Probe(_) => Kind::Values(&[1.0, 10.0, 100.0, 1000.0]),
            Prop::AcqType => Kind::Choice(&["NORMal", "AVERage", "PEAK", "HRESolution"]),
            Prop::AcqCount => Kind::Values(&[4.0, 8.0, 16.0, 32.0, 64.0, 128.0]),
            Prop::AcqPoints => Kind::Values(&[4e3, 40e3, 400e3, 4e6, 8e6]),
            Prop::TbMode => Kind::Choice(&["MAIN", "XY", "ROLL"]),
            Prop::TrigMode => Kind::Choice(&["EDGE", "PULSe", "SLOPe", "TIMeout", "WINdow", "INTerval", "UNDerthrow", "TV"]),
            Prop::PulseSource | Prop::SlopeSource | Prop::TimeoutSource | Prop::WindowSource | Prop::IntervalSource | Prop::RuntSource | Prop::TvSource => {
                Kind::Choice(SOURCES)
            }
            Prop::PulsePolarity | Prop::SlopePolarity | Prop::TimeoutPolarity | Prop::TvPolarity => Kind::Choice(POLARITY),
            // the firmware's table for this one is POSItive, FALLing, DOUBle (positive, negative, either)
            Prop::RuntPolarity => Kind::Choice(&["POSItive", "FALLing", "DOUBle"]),
            Prop::IntervalSlope => Kind::Choice(&["RISIng", "FALLing", "DOUBle"]),
            Prop::PulseWhen | Prop::SlopeWhen | Prop::IntervalWhen | Prop::RuntWhen => Kind::Choice(WHEN),
            Prop::TbPosition | Prop::Holdoff | Prop::PulseWidth | Prop::SlopeWidth | Prop::TimeoutWidth | Prop::IntervalTime | Prop::RuntTime => Kind::Number("s"),
            Prop::PulseLevel
            | Prop::SlopeHigh
            | Prop::SlopeLow
            | Prop::TimeoutLevel
            | Prop::WindowHigh
            | Prop::WindowLow
            | Prop::IntervalLevel
            | Prop::RuntHigh
            | Prop::RuntLow
            | Prop::DdsAmp
            | Prop::DdsOffset => Kind::Number("V"),
            Prop::TvStandard => Kind::Choice(&["NTSC", "PAL"]),
            Prop::TvMode => Kind::Choice(&["ALINes", "LINEs", "FIEld1", "FIEld2", "AFIelds"]),
            Prop::TvLine => Kind::Integer(1, 625),
            Prop::DdsType => Kind::Choice(DDS_TYPES),
            Prop::DdsFreq | Prop::DdsModFreq => Kind::Number("Hz"),
            Prop::DdsDuty => Kind::Number("%"),
            Prop::DdsModDepth => Kind::Number(""),
            Prop::DdsModType => Kind::Choice(&["AM", "FM"]),
            Prop::DdsModWave => Kind::Choice(&["SINE", "SQUAre", "RAMP"]),
            Prop::DdsBurstType => Kind::Choice(&["N_CYCLE", "INFInit"]),
            Prop::DdsBurstCount => Kind::Integer(1, 1_000_000),
            Prop::DdsBurstSource => Kind::Choice(&["EXT", "MANU"]),
            Prop::DdsBurstSlope => Kind::Choice(&["RAISING", "FALLING"]),
            Prop::DdsBurstGate => Kind::Choice(&["POSITIVE", "NEGATIVE"]),
        }
    }

    /// The full command for `value`, if the value is one this property accepts.
    pub fn command(self, value: &Value) -> Option<String> {
        let arg = match (self.kind(), value) {
            (Kind::Choice(list), Value::Word(w)) => list.iter().find(|x| x.eq_ignore_ascii_case(w))?.to_string(),
            (Kind::Switch, Value::On(on)) => (if *on { "ON" } else { "OFF" }).to_string(),
            (Kind::Number(_), Value::Num(x)) if x.is_finite() && x.abs() < 1e12 => sci(*x),
            (Kind::Values(list), Value::Num(x)) => {
                let v = list.iter().find(|v| (*v - x).abs() <= 1e-9 * v.abs().max(1.0))?;
                if v.fract() == 0.0 { format!("{}", *v as i64) } else { sci(*v) }
            }
            (Kind::Integer(lo, hi), Value::Num(x)) if x.fract() == 0.0 && (lo..=hi).contains(&(*x as i64)) => format!("{}", *x as i64),
            _ => return None,
        };
        Some(format!("{} {arg}", self.scpi()))
    }

    /// Properties shown for a trigger mode (as returned by `:TRIGger:MODE?`).
    pub fn for_trigger(mode: &str) -> &'static [Prop] {
        let m = mode.to_ascii_uppercase();
        if m.starts_with("PUL") {
            &[Prop::PulseSource, Prop::PulsePolarity, Prop::PulseWhen, Prop::PulseWidth, Prop::PulseLevel]
        } else if m.starts_with("SLOP") {
            &[Prop::SlopeSource, Prop::SlopePolarity, Prop::SlopeWhen, Prop::SlopeWidth, Prop::SlopeHigh, Prop::SlopeLow]
        } else if m.starts_with("TIM") {
            &[Prop::TimeoutSource, Prop::TimeoutPolarity, Prop::TimeoutWidth, Prop::TimeoutLevel]
        } else if m.starts_with("WIN") {
            &[Prop::WindowSource, Prop::WindowHigh, Prop::WindowLow]
        } else if m.starts_with("INT") {
            &[Prop::IntervalSource, Prop::IntervalSlope, Prop::IntervalWhen, Prop::IntervalTime, Prop::IntervalLevel]
        } else if m.starts_with("UND") {
            &[Prop::RuntSource, Prop::RuntPolarity, Prop::RuntWhen, Prop::RuntTime, Prop::RuntHigh, Prop::RuntLow]
        } else if m.starts_with("TV") {
            &[Prop::TvSource, Prop::TvStandard, Prop::TvMode, Prop::TvPolarity, Prop::TvLine]
        } else {
            &[]
        }
    }

    pub const GENERATOR: [Prop; 17] = [
        Prop::DdsOutput,
        Prop::DdsType,
        Prop::DdsFreq,
        Prop::DdsAmp,
        Prop::DdsOffset,
        Prop::DdsDuty,
        Prop::DdsModOn,
        Prop::DdsModType,
        Prop::DdsModWave,
        Prop::DdsModFreq,
        Prop::DdsModDepth,
        Prop::DdsBurstOn,
        Prop::DdsBurstType,
        Prop::DdsBurstCount,
        Prop::DdsBurstSource,
        Prop::DdsBurstSlope,
        Prop::DdsBurstGate,
    ];

    /// Read once after connecting (and refreshed one per record afterwards).
    pub const SCOPE: [Prop; 14] = [
        Prop::Coupling(1),
        Prop::Coupling(2),
        Prop::BwLimit(1),
        Prop::BwLimit(2),
        Prop::Invert(1),
        Prop::Invert(2),
        Prop::AcqType,
        Prop::AcqCount,
        Prop::AcqPoints,
        Prop::TbMode,
        Prop::TbPosition,
        Prop::TrigMode,
        Prop::Holdoff,
        Prop::NReject,
    ];
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Word(String),
    On(bool),
    Num(f64),
}

/// C `%.6e` formatting ("5.000000e-04"), the form the scope has been seen to accept.
pub fn sci(v: f64) -> String {
    let s = format!("{v:.6e}");
    match s.split_once('e') {
        Some((mantissa, exp)) => {
            let exp: i32 = exp.parse().unwrap_or(0);
            format!("{mantissa}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
        }
        None => s,
    }
}

/// Fills generator properties from `:DDS:SETUp:ALL?`, whose fields the firmware prints as
/// `switch;type;freq;amp;offset;duty;mod on;mod type;mod wave;mod freq;depth;burst;burst type;
/// count;burst source;slope;gate;` (format string at 0xce500 in `phoenix`).
pub fn parse_dds_setup(reply: &str) -> Vec<(Prop, String)> {
    let f: Vec<&str> = reply.trim().trim_end_matches(';').split(';').map(str::trim).collect();
    if f.len() < 17 {
        return Vec::new();
    }
    let order = [
        Prop::DdsOutput,
        Prop::DdsType,
        Prop::DdsFreq,
        Prop::DdsAmp,
        Prop::DdsOffset,
        Prop::DdsDuty,
        Prop::DdsModOn,
        Prop::DdsModType,
        Prop::DdsModWave,
        Prop::DdsModFreq,
        Prop::DdsModDepth,
        Prop::DdsBurstOn,
        Prop::DdsBurstType,
        Prop::DdsBurstCount,
        Prop::DdsBurstSource,
        Prop::DdsBurstSlope,
        Prop::DdsBurstGate,
    ];
    order.iter().zip(f).map(|(p, v)| (*p, v.to_string())).collect()
}

/// Commands HUSBB may send at all; the rest of the firmware's command set (EEPROM, serial
/// number, factory reset, calibration, ...) is refused here, whatever the caller does.
pub fn allowed(cmd: &str) -> bool {
    let c = cmd.trim_start().trim_start_matches(':').to_ascii_uppercase();
    const DENY: &[&str] = &["PRIV", "CAL", "DDS:CAL", "*RST", "SYST", "SAVE", "REC", "MASK", "*TST", "AUTOR"];
    if DENY.iter().any(|d| c.starts_with(d)) {
        return false;
    }
    const ALLOW: &[&str] = &["*IDN?", "CHAN", "TIM", "TRIG", "ACQ", "RUN", "AUTOS", "DDS:", "WAV", "DISP:DATA?", "DISPLAY:DATA?"];
    ALLOW.iter().any(|a| c.starts_with(a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_validated() {
        assert_eq!(Prop::Coupling(1).command(&Value::Word("ac".into())), Some(":CHANnel1:COUPling AC".into()));
        assert_eq!(Prop::Coupling(1).command(&Value::Word("AC;:PRIV:SET:SERIal x".into())), None);
        assert_eq!(Prop::Probe(2).command(&Value::Num(10.0)), Some(":CHANnel2:PROBe 10".into()));
        assert_eq!(Prop::Probe(2).command(&Value::Num(3.0)), None);
        assert_eq!(Prop::PulseWidth.command(&Value::Num(1e-6)), Some(":TRIGger:PULSe:WIDth 1.000000e-06".into()));
        assert_eq!(Prop::DdsOutput.command(&Value::On(true)), Some(":DDS:SWITch ON".into()));
        assert_eq!(Prop::TvLine.command(&Value::Num(1000.0)), None);
        assert_eq!(Prop::AcqPoints.command(&Value::Num(40e3)), Some(":ACQuire:POINts 40000".into()));
    }

    #[test]
    fn allowlist() {
        for ok in [
            ":CHANnel1:SCALe 1.0",
            ":TRIGger:MODE PULSe",
            ":DDS:FREQ 1e3",
            "DDS:ARB:DAC16:BIN #508192",
            ":WAVeform:DATA:DISP?",
            "*IDN?",
            ":RUNning ON",
            ":AUToset",
            ":DISPlay:DATA?",
        ] {
            assert!(allowed(ok), "{ok}");
        }
        for bad in
            [":PRIVate:SET:SERIal 1", "PRIV:WRITE:EEPROM", ":CALibrate:STARt", ":DDS:CAL:AMP 1", "*RST", ":SYSTem:LOCKed OFF", ":SAVE:SETup", ":MASK:CREate", "FOO"]
        {
            assert!(!allowed(bad), "{bad}");
        }
    }

    #[test]
    fn dds_setup() {
        let p = parse_dds_setup("ON;SINE;1000.000000;2.000000;0.000000;50.000000;OFF;AM;SINE;100.000000;50.000000;OFF;N_CYCLE;1;EXT;RAISING;POSITIVE;");
        assert_eq!(p.len(), 17);
        assert_eq!(p[0], (Prop::DdsOutput, "ON".into()));
        assert_eq!(p[2], (Prop::DdsFreq, "1000.000000".into()));
        assert_eq!(p[13], (Prop::DdsBurstCount, "1".into()));
    }
}
