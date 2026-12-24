//! The strip under a held screen: every record of the history, the session or the long recording as
//! a column from its lowest to its highest value, each channel in a lane of its own, so that a
//! dropout or a spike shows among thousands of records and is one click away.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};

use husbb::measure::si;
use husbb::protocol::Acquisition;
use husbb::recording::Recording;

use super::analysis::Stored;
use super::theme;

/// The lowest and the highest value of a record in volts, for each channel that was on.
type Level = [Option<[f32; 2]>; 2];

fn level(acq: &Acquisition) -> Level {
    [1, 2].map(|ch| {
        let t = acq.trace(ch)?;
        let (lo, hi) = t.samples.iter().fold((i8::MAX, i8::MIN), |(a, b), &s| (a.min(s), b.max(s)));
        let volts = |s: i8| ((f64::from(s) - f64::from(acq.header.offsets[ch - 1])) * acq.volts_per_count(ch)) as f32;
        (lo <= hi).then(|| [volts(lo), volts(hi)])
    })
}

/// The levels of a long recording, read in the background from its start to its end.
struct Scan {
    of: Arc<Recording>,
    levels: Arc<Mutex<Vec<Level>>>,
    stop: Arc<AtomicBool>,
}

impl Scan {
    fn start(of: Arc<Recording>, ctx: egui::Context) -> Scan {
        let (levels, stop) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let scan = Scan { of: of.clone(), levels: levels.clone(), stop: stop.clone() };
        std::thread::spawn(move || {
            let _ = of.scan(|first, records| {
                let new: Vec<Level> = records.iter().map(|r| level(&r.acq)).collect();
                let mut all = levels.lock().expect("levels");
                // (what could not be read stays empty)
                all.resize(first as usize, [None; 2]);
                all.extend(new);
                drop(all);
                ctx.request_repaint_after(Duration::from_millis(100));
                !stop.load(Ordering::Relaxed)
            });
        });
        scan
    }
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct Timeline {
    /// Of the records in memory, by their number.
    known: HashMap<u64, Level>,
    scan: Option<Scan>,
}

/// What to look for among the records.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Find {
    Highest,
    Lowest,
    Largest,
    Smallest,
}

impl Find {
    const ALL: [(Find, &str); 4] =
        [(Find::Highest, "Highest value"), (Find::Lowest, "Lowest value"), (Find::Largest, "Largest peak-peak"), (Find::Smallest, "Smallest peak-peak")];

    /// The record of `levels` that has it on channel `ch` (0 or 1), the first of equals.
    fn among(self, levels: &[Level], ch: usize) -> Option<usize> {
        let score = |[lo, hi]: [f32; 2]| match self {
            Find::Highest => hi,
            Find::Lowest => -lo,
            Find::Largest => hi - lo,
            Find::Smallest => lo - hi,
        };
        let mut best: Option<(usize, f32)> = None;
        for (i, l) in levels.iter().enumerate() {
            if let Some(v) = l[ch].map(score)
                && best.is_none_or(|b| v > b.1)
            {
                best = Some((i, v));
            }
        }
        best.map(|b| b.0)
    }
}

/// The records behind the strip.
pub struct Records<'a> {
    /// Those in memory.
    pub loaded: &'a mut dyn Iterator<Item = &'a Stored>,
    /// The number of the first of them, and how many there are in all.
    pub first: u64,
    pub all: u64,
    /// The one on the screen.
    pub at: Option<u64>,
    pub recording: Option<Arc<Recording>>,
}

impl Timeline {
    /// The levels of all records, as far as they are known by now.
    fn levels(&mut self, ctx: &egui::Context, r: Records) -> Vec<Level> {
        if let Some(of) = r.recording {
            if !self.scan.as_ref().is_some_and(|s| Arc::ptr_eq(&s.of, &of)) {
                self.scan = Some(Scan::start(of, ctx.clone()));
            }
            self.known.clear();
            return self.scan.as_ref().map(|s| s.levels.lock().expect("levels").clone()).unwrap_or_default();
        }
        self.scan = None;
        let start = Instant::now();
        let mut kept = HashMap::with_capacity(r.all as usize);
        let mut out = Vec::with_capacity(r.all as usize);
        let mut waits = false;
        for s in r.loaded {
            let known = self.known.get(&s.frame.seq).copied();
            // a few milliseconds of it with each picture
            let l = known.or_else(|| (start.elapsed() < Duration::from_millis(5)).then(|| level(&s.frame.acq)));
            waits |= l.is_none();
            if let Some(l) = l {
                kept.insert(s.frame.seq, l);
            }
            out.push(l.unwrap_or([None; 2]));
        }
        self.known = kept;
        if waits {
            ctx.request_repaint();
        }
        out
    }

    /// Lets go of everything, when nothing is held.
    pub fn clear(&mut self) {
        if self.scan.is_some() || !self.known.is_empty() {
            *self = Timeline::default();
        }
    }

    /// The strip; returns the number of the record to go to. `describe` says when a record was taken.
    pub fn show(&mut self, ui: &mut Ui, width: f32, r: Records, units: [(f64, &str); 2], describe: impl Fn(u64) -> String) -> Option<u64> {
        let t = theme::p();
        let (rect, resp) = ui.allocate_exact_size(vec2(width, ui.available_height()), Sense::click_and_drag());
        let (all, first, at) = (r.all.max(1), r.first, r.at);
        let loaded = r.loaded.size_hint().0 as u64;
        let whole = r.recording.is_some() && loaded < all;
        let levels = self.levels(ui.ctx(), r);
        let p = ui.painter_at(rect.expand(1.0));
        let round = CornerRadius::same(4);
        p.rect_filled(rect, round, theme::mix(t.bg, t.ink, 0.07));
        let x = |n: f64| rect.left() + (n / all as f64) as f32 * rect.width();
        if whole {
            // what is in memory, to browse without a pause
            p.rect_filled(Rect::from_x_y_ranges(x(first as f64)..=x((first + loaded) as f64), rect.y_range()), round, theme::mix(t.bg, t.ink, 0.14));
        }
        let on: Vec<usize> = (0..2).filter(|&c| levels.iter().any(|l| l[c].is_some())).collect();
        // (two points wide, so that one spike among thousands is seen)
        let columns = (rect.width() / 2.0).max(1.0) as usize;
        let inner = rect.shrink2(vec2(0.0, 3.0));
        for (k, &c) in on.iter().enumerate() {
            let h = inner.height() / on.len() as f32;
            let lane = Rect::from_min_size(pos2(inner.left(), inner.top() + h * k as f32), vec2(inner.width(), h)).shrink2(vec2(0.0, 1.0));
            paint_lane(&p, lane, &columns_of(&levels, c, all as usize, columns), theme::channel(c + 1));
        }
        if let Some(at) = at {
            let (a, b) = (x(at as f64), x(at as f64 + 1.0));
            let w = (b - a).max(2.0);
            let m = (a + b) / 2.0;
            p.rect_filled(
                Rect::from_x_y_ranges(m - w / 2.0..=m + w / 2.0, rect.y_range()),
                CornerRadius::same(1),
                t.ink.gamma_multiply(if w > 6.0 { 0.25 } else { 0.9 }),
            );
        }
        if (levels.len() as u64) < all {
            let done = 100 * levels.len() as u64 / all;
            p.text(rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, format!("reading {done} %"), theme::mono(10.5), t.muted);
        }
        let mut go = None;
        let under = |pos: egui::Pos2| (((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64 * all as f64).min(all as f64 - 1.0) as u64;
        if let Some(pos) = resp.interact_pointer_pos().or_else(|| resp.hover_pos()) {
            let n = under(pos);
            p.vline(x(n as f64 + 0.5), rect.y_range(), Stroke::new(1.0, t.accent));
            let mut text = format!("record {} of {all}   {}", n + 1, describe(n));
            for c in 0..2 {
                if let Some([lo, hi]) = levels.get(n as usize).and_then(|l| l[c]) {
                    let (k, unit) = units[c];
                    text += &format!("\nCH{}  {} to {}", c + 1, si(f64::from(lo) * k, unit), si(f64::from(hi) * k, unit));
                }
            }
            if !resp.context_menu_opened() {
                let id = resp.id.with("record");
                egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), id, egui::PopupAnchor::Pointer).show(|ui| {
                    ui.label(egui::RichText::new(text).font(theme::mono(11.5)));
                });
            }
            let here = (first..first + loaded).contains(&n);
            // what is in memory follows the pointer; the rest is read when it lets go
            let primary = |on: bool| on && !resp.context_menu_opened();
            if primary(resp.clicked()) || resp.drag_stopped_by(egui::PointerButton::Primary) || resp.dragged_by(egui::PointerButton::Primary) && here {
                go = Some(n).filter(|n| Some(*n) != at);
            }
        }
        resp.context_menu(|ui| {
            ui.set_min_width(190.0);
            for &c in &on {
                ui.menu_button(format!("Find in CH{}", c + 1), |ui| {
                    for (find, label) in Find::ALL {
                        if ui.button(label).clicked() {
                            go = find.among(&levels, c).map(|n| n as u64);
                            ui.close();
                        }
                    }
                });
            }
        });
        go
    }
}

/// The lowest and the highest value in each column of the strip.
fn columns_of(levels: &[Level], c: usize, all: usize, columns: usize) -> Vec<Option<[f32; 2]>> {
    let n = columns.min(all).max(1);
    let mut out: Vec<Option<[f32; 2]>> = vec![None; n];
    for (i, l) in levels.iter().enumerate().take(all) {
        if let Some([lo, hi]) = l[c] {
            let o = &mut out[i * n / all];
            *o = Some(o.map_or([lo, hi], |[a, b]| [a.min(lo), b.max(hi)]));
        }
    }
    out
}

fn paint_lane(p: &egui::Painter, r: Rect, columns: &[Option<[f32; 2]>], colour: Color32) {
    let (lo, hi) = columns.iter().flatten().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v[0]), b.max(v[1])));
    let span = (hi - lo).max(1e-9);
    let w = r.width() / columns.len() as f32;
    let y = |v: f32| r.bottom() - (v - lo) / span * r.height();
    let gap = if w >= 4.0 { 1.0 } else { 0.0 };
    let mut mesh = egui::Mesh::default();
    for (i, [a, b]) in columns.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, v))) {
        let x = r.left() + i as f32 * w;
        let (top, bottom) = (y(b), y(a));
        // one with next to no height is still seen
        let mid = (top + bottom) / 2.0;
        mesh.add_colored_rect(Rect::from_min_max(pos2(x, top.min(mid - 0.6)), pos2(x + w - gap, bottom.max(mid + 0.6))), colour.gamma_multiply(0.75));
    }
    p.add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spike_among_many_records_is_seen_and_found() {
        let mut levels: Vec<Level> = vec![[Some([0.0, 3.3]), None]; 10_000];
        levels[7_321][0] = Some([-0.4, 5.1]);
        levels[40][0] = Some([1.0, 1.2]);
        let cols = columns_of(&levels, 0, 10_000, 800);
        assert_eq!(cols.len(), 800);
        assert_eq!(cols[7_321 * 800 / 10_000], Some([-0.4, 5.1]));
        assert_eq!(cols[0], Some([0.0, 3.3]));
        let found = |f: Find| f.among(&levels, 0);
        assert_eq!([Find::Highest, Find::Lowest, Find::Largest, Find::Smallest].map(found), [Some(7_321), Some(7_321), Some(7_321), Some(40)]);
        assert_eq!(Find::Highest.among(&levels, 1), None);
        // fewer records than columns: one column each; and a file read halfway
        assert_eq!(columns_of(&levels[..3], 0, 5, 800), [Some([0.0, 3.3]), Some([0.0, 3.3]), Some([0.0, 3.3]), None, None]);
    }
}
