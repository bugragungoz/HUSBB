//! The way to the scope from the VISA library up, against a scope that is not there: a small VISA
//! library (`fake_visa.c`) plays packets recorded from a real DSO2D15, and fails as USB does.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::Command as Run;
use std::time::{Duration, Instant};

use husbb::acquire::{Acquirer, Command, Shared, Status};
use husbb::props::{Prop, Value};

/// What the scope is at, once `ok` says it is where it should be.
fn wait(acq: &Acquirer, what: &str, ok: impl Fn(&Shared) -> bool) -> Shared {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let s = acq.shared();
        if ok(&s) {
            return s;
        }
        assert!(Instant::now() < end, "{what}: {:?}, {:?}, record {:?}", s.status, s.last_error, s.frame.map(|f| f.seq));
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn seq(s: &Shared) -> u64 {
    s.frame.as_ref().map_or(0, |f| f.seq)
}

fn library(dir: &Path) -> PathBuf {
    let lib = dir.join("libfakevisa.so");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake_visa.c");
    let done = Run::new("cc").args(["-shared", "-fPIC", "-o"]).arg(&lib).arg(source).status().expect("a C compiler");
    assert!(done.success());
    lib
}

#[test]
fn a_scope_that_misbehaves_is_read_on() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let ctl = dir.join("fake_visa.txt");
    let now = |what: &str| std::fs::write(&ctl, what).unwrap();
    now("ok");
    let lib = library(dir);
    // SAFETY: the only test of this program; no other thread runs yet.
    unsafe {
        std::env::set_var("HUSBB_VISA", lib);
        std::env::set_var("FAKE_VISA_CTL", &ctl);
        std::env::set_var("FAKE_VISA_DATA", Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data"));
    }
    let acq = Acquirer::spawn(None, || {});

    // the recorded screen comes through with its scales
    let s = wait(&acq, "the first record", |s| seq(s) > 2);
    assert!(matches!(&s.status, Status::Connected { idn, .. } if idn.contains("DSO2D15")), "{:?}", s.status);
    let f = s.frame.unwrap();
    assert_eq!((f.acq.points(), f.acq.header.sample_rate, f.settings.timebase, f.settings.x_increment), (3850, 1.25e6, 2e-4, 8e-7));

    // a command arrives and is read back
    acq.send(Command::Timebase(1e-3));
    wait(&acq, "the timebase", |s| s.frame.as_ref().is_some_and(|f| f.settings.timebase == 1e-3));
    acq.send(Command::Set(Prop::Coupling(1), Value::Word("AC".into())));
    wait(&acq, "the coupling", |s| s.props.get(&Prop::Coupling(1)).is_some_and(|v| v == "AC"));

    // one setting the scope answers badly, or not at all, costs neither the records nor the rest
    for fault in ["garbage :CHANnel1:PROBe", "silent :TRIGger:SWEep"] {
        now(fault);
        let from = seq(&acq.shared());
        wait(&acq, fault, |s| seq(s) > from + 60);
        assert!(matches!(acq.shared().status, Status::Connected { .. }));
        assert!(acq.shared().last_error.is_some(), "{fault}: nobody was told");
        now("ok");
    }
    wait(&acq, "the end of the error message", |s| s.last_error.is_none());

    // unplugged and plugged in again
    now("unplugged");
    let s = wait(&acq, "unplugging", |s| matches!(s.status, Status::Lost(_)));
    now("ok");
    // the count of the records goes on: the history finds them by it
    let from = seq(&s);
    wait(&acq, "plugging in", |s| matches!(s.status, Status::Connected { .. }) && seq(s) > from + 3);

    // the link off leaves the scope alone, on goes on
    acq.set_link(false);
    let from = seq(&wait(&acq, "the link off", |s| matches!(s.status, Status::Manual { .. })));
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(seq(&acq.shared()), from);
    acq.set_link(true);
    wait(&acq, "the link on", |s| matches!(s.status, Status::Connected { .. }));
}
