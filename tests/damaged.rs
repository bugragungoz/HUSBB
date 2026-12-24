//! Files that were cut short or changed by accident: every reader says so or makes the best of
//! it, and none stops the program or keeps it busy.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use husbb::figure::{self, Figure, Look, Sheet};
use husbb::protocol::{Acquisition, Assembler, Feed};
use husbb::recording::{Recorder, Recording};
use husbb::scope::Settings;
use husbb::session::{self, Record, Session};
use husbb::{awg, chart, formats, mask::Mask, record::Waveform, spice};

/// A small random number generator (xorshift): the same damage on every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

fn damage(good: &[u8], dice: &mut Dice) -> Vec<u8> {
    let mut b = good.to_vec();
    for _ in 0..=dice.below(3) {
        let at = dice.below(b.len());
        match dice.below(6) {
            0 => b.truncate(at),
            1 => b.iter_mut().skip(at).take(1).for_each(|x| *x ^= 1 << dice.below(8)),
            2 => drop(b.drain(at..(at + dice.below(40)).min(b.len()))),
            3 => {
                let again = b[at..(at + dice.below(40)).min(b.len())].to_vec();
                b.splice(at..at, again);
            }
            _ => {
                // another number in place of the next one
                let digit = |x: &u8| x.is_ascii_digit() || b".-+eE".contains(x);
                if let Some(from) = b.iter().skip(at).position(u8::is_ascii_digit).map(|k| at + k) {
                    let to = from + b[from..].iter().position(|x| !digit(x)).unwrap_or(b.len() - from);
                    let other = ["0", "-1", "1e300", "-1e300", "1e-300", "NaN", "inf", "99999999999", "4294967295", ""][dice.below(10)];
                    b.splice(from..to, other.bytes());
                }
            }
        }
    }
    b
}

fn dir() -> &'static Path {
    Path::new(env!("CARGO_TARGET_TMPDIR"))
}

/// Reads `times` damaged versions of `good` with `read`.
fn survives(name: &str, good: &[u8], times: usize, read: impl Fn(&[u8])) {
    read(good);
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15 ^ name.len() as u64);
    for i in 0..times {
        let bad = damage(good, &mut dice);
        let start = Instant::now();
        let fine = catch_unwind(AssertUnwindSafe(|| read(&bad))).is_ok();
        if !fine || start.elapsed() > Duration::from_secs(5) {
            let kept = dir().join(format!("damaged-{name}"));
            std::fs::write(&kept, &bad).unwrap();
            panic!("{name}, damage {i}: {} after {:?}, kept as {}", if fine { "slow" } else { "a panic" }, start.elapsed(), kept.display());
        }
    }
}

/// `read` for a reader that takes the path of a file.
fn from_file(name: &str, read: impl Fn(&Path)) -> impl Fn(&[u8]) {
    let path: PathBuf = dir().join(name);
    move |b| {
        std::fs::write(&path, b).unwrap();
        read(&path);
    }
}

fn acquisition() -> Acquisition {
    let mut a = Assembler::default();
    a.feed(include_bytes!("data/disp_both_0.bin")).unwrap();
    a.feed(include_bytes!("data/disp_both_1.bin")).unwrap();
    let Feed::Complete(acq) = a.feed(include_bytes!("data/disp_both_2.bin")).unwrap() else { panic!() };
    acq
}

fn records() -> Vec<Record> {
    let settings = Settings { timebase: 2e-4, x_increment: 8e-7, x_origin: 1.54e-3, ..Settings::default() };
    vec![Record { acq: acquisition().into(), settings, at: chrono::Local::now() }; 3]
}

fn draw(fig: &Figure) {
    figure::svg(&figure::render(fig, &Look::light()));
}

fn table() -> String {
    (0..120).fold("time_s,ch1_V,ch2_V\n".into(), |t, i| t + &format!("{:e},{:.4},{:.3}\n", i as f64 * 1e-5, (i as f64 / 9.0).sin(), (i % 20 / 10) as f64 * 3.3))
}

fn draw_table(b: &[u8]) {
    if let Ok((names, cols)) = chart::read_columns(&formats::decode_text(b))
        && let Some(fig) = figure::from_columns(&names, &cols, "")
    {
        draw(&fig);
    }
}

#[test]
fn packets() {
    for (name, good) in [("header.bin", &include_bytes!("data/disp_both_0.bin")[..]), ("samples.bin", &include_bytes!("data/disp_both_1.bin")[..])] {
        survives(name, good, 4000, |b| {
            let mut a = Assembler::default();
            for p in [b, include_bytes!("data/disp_both_1.bin"), b, include_bytes!("data/disp_both_2.bin")] {
                if let Ok(Feed::Complete(acq)) = a.feed(p) {
                    (1..=4).for_each(|ch| drop(acq.volts(ch)));
                }
            }
        });
    }
}

#[test]
fn sessions_and_recordings() {
    let session = Session { written_by: "test".into(), setup: None, records: records() };
    survives("session.husbb", &session::to_bytes(&session).unwrap(), 1500, |b| drop(session::from_bytes(b)));

    let to = dir().join("damaged-recordings");
    std::fs::create_dir_all(&to).unwrap();
    let r = Recorder::start(&to, "x", "test".into(), None, None).unwrap();
    for x in records() {
        r.sender().send(Some(x)).unwrap();
    }
    let (path, n, error) = r.finish();
    assert_eq!((n, error), (3, None));
    let good = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let read = |p: &Path| {
        if let Ok(r) = Recording::open(p) {
            let _ = (r.read(0, 10, 1 << 24), r.span_s(), r.time_of(1), r.scan(|_, _| true));
        }
    };
    survives("recording.husbb", &good, 1500, from_file("recording.husbb", read));
}

#[test]
fn figures_and_pages() {
    let (names, cols) = chart::read_columns(&table()).unwrap();
    let fig = figure::from_columns(&names, &cols, "Two channels").unwrap();
    // with the line ends of either system: the damage falls elsewhere
    let text = figure::write(&fig).unwrap().replace('\r', "");
    for text in [text.replace('\n', "\r\n"), text] {
        survives("figure.husbbfig", text.as_bytes(), 400, |b| {
            if let Ok(fig) = figure::read(&String::from_utf8_lossy(b)) {
                draw(&fig);
            }
        });
    }
    let page = Sheet { panels: vec![fig.clone(), fig], ..Sheet::default() };
    survives("page.husbbpage", page.write().unwrap().as_bytes(), 150, |b| {
        if let Ok(page) = Sheet::read(&String::from_utf8_lossy(b)) {
            page.render(&Look::light());
        }
    });
}

#[test]
fn tables_and_simulations() {
    survives("table.csv", table().as_bytes(), 600, draw_table);
    let mut sim = "time\tV(out)\tV(in)\n".to_string();
    let mut sweep = "Freq.\tV(out)\n".to_string();
    for i in 0..80 {
        sim += &format!("{:.6e}\t{:.6e}\t{:.6e}\n", i as f64 * 1e-6, 1.0 - (-i as f64 / 20.0).exp(), 1.0);
        sweep += &format!("{:.6e}\t({:.6e}dB,{:.6e}\u{b0})\n", 10f64.powf(i as f64 / 20.0), -0.1 * i as f64, -(i as f64));
    }
    for (name, text) in [("sim.txt", sim), ("sweep.txt", sweep)] {
        survives(name, text.as_bytes(), 400, |b| {
            let text = formats::decode_text(b);
            if let Some(fig) = spice::read(&text).and_then(|runs| figure::from_spice(&runs, "")) {
                draw(&fig);
            }
        });
    }
}

#[test]
fn masks_waves_and_references() {
    let v: Vec<f64> = (0..200).map(|i| (i as f64 / 20.0).sin()).collect();
    let path = |n: &str| dir().join(format!("good-{n}"));
    Mask::around(&v, 0.0, 1e-6, 4e-6, 0.1).unwrap().write_csv(&path("mask.csv")).unwrap();
    awg::save_arb(&path("wave.arb"), &v).unwrap();
    awg::save_csv(&path("wave.csv"), &v).unwrap();
    let rec = &records()[0];
    husbb::record::write_wav(&path("wave.wav"), &rec.acq, &[1, 2]).unwrap();
    Waveform::from_record(&rec.acq, &rec.settings, rec.acq.volts(1).unwrap()).save_csv(&path("ref.csv"), "ref").unwrap();
    let go = |n: &str, read: &dyn Fn(&Path)| survives(n, &std::fs::read(path(n)).unwrap(), 400, from_file(n, read));
    go("mask.csv", &|p| {
        if let Ok(m) = Mask::read_csv(p) {
            m.test(&v, 0.0, 1e-6);
        }
    });
    go("wave.arb", &|p| drop(awg::load_arb(p).map(|v| awg::upload_message(&awg::resample(&v)))));
    go("wave.csv", &|p| drop(awg::load_text(p).map(|v| awg::upload_message(&awg::resample(&v)))));
    go("wave.wav", &|p| drop(awg::load_wav(p).map(|v| awg::upload_message(&awg::resample(&v)))));
    go("ref.csv", &|p| drop(Waveform::load_csv(p)));
}
