//! The strip over a zoomed screen: the whole record (or spectrum) in small, with the part on the
//! screen framed. Dragging the frame moves it, its ends resize it and a press beside it brings it
//! there; the wheel zooms, and a double-click shows everything again.

use eframe::egui::{self, Align2, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};

use super::{theme, widgets};

/// Between the strip and the plot: the trigger's marker stands there.
const GAP: f32 = 14.0;
/// The least a plot keeps of its height.
const PLOT: f32 = 130.0;
/// An end of the frame is held this far outside it.
const REACH: f32 = 7.0;

/// `start` moved so that `span` from it lies inside `whole`. (`clamp` would not do: rounding can
/// leave the span of the whole a hair longer than the whole.)
pub fn inside(start: f64, span: f64, whole: (f64, f64)) -> f64 {
    start.min(whole.1 - span).max(whole.0)
}

/// The part `(a, b)` of `whole` zoomed about `at`: `k` times as long, but at least `least`.
pub fn zoomed(at: f64, (a, b): (f64, f64), k: f64, least: f64, whole: (f64, f64)) -> (f64, f64) {
    let span = ((b - a) * k).max(least).min(whole.1 - whole.0);
    let start = inside(at - (at - a) * span / (b - a), span, whole);
    (start, start + span)
}

/// How much a plot `height` high gives up for the strip and the gap under it, growing as the strip
/// appears. Nothing where too little of the plot would be left.
pub fn room(ui: &Ui, id: Id, on: bool, height: f32) -> f32 {
    let strip = (height * 0.1).clamp(18.0, 32.0);
    let on = on && height - strip - GAP >= PLOT;
    let t = ui.ctx().animate_bool_with_time(id.with("room"), on, 0.12);
    (t * (strip + GAP)).round()
}

/// The strip in the `room` above a plot.
pub struct Strip {
    pub rect: Rect,
    /// What it spans: seconds, or frequencies (their logarithms on a log axis).
    pub whole: (f64, f64),
}

/// What is held of the frame: an end or all of it, and how far that is from the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hold {
    Start(f64),
    End(f64),
    Frame(f64),
}

/// What the pointer did on the strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// Another part of the whole on the screen.
    Window(f64, f64),
    Whole,
}

impl Strip {
    /// `None` while the strip is too low to show anything.
    pub fn new(body: Rect, room: f32, whole: (f64, f64)) -> Option<Self> {
        (room >= GAP + 8.0 && whole.1 > whole.0).then(|| Self { rect: Rect::from_min_size(body.min, vec2(body.width(), room - GAP)), whole })
    }

    pub fn x(&self, v: f64) -> f32 {
        self.rect.left() + ((v - self.whole.0) / (self.whole.1 - self.whole.0)) as f32 * self.rect.width()
    }

    fn at(&self, x: f32) -> f64 {
        self.whole.0 + ((x - self.rect.left()) / self.rect.width()) as f64 * (self.whole.1 - self.whole.0)
    }

    /// What a press at `x` takes hold of. Beside the frame that is its middle, which comes to the
    /// pointer; the ends of a narrow frame leave room between them to take the frame itself.
    fn hold(&self, x: f32, (a, b): (f64, f64)) -> Hold {
        let (xa, xb, at) = (self.x(a), self.x(b), self.at(x));
        let inner = (xb - xa).min(20.0) / 4.0;
        if x >= xa - REACH && x < xa + inner {
            Hold::Start(a - at)
        } else if x > xb - inner && x <= xb + REACH {
            Hold::End(b - at)
        } else if x >= xa && x <= xb {
            Hold::Frame(a - at)
        } else {
            Hold::Frame((a - b) / 2.0)
        }
    }

    /// The part shown once what is held has followed the pointer to `x`: never shorter than
    /// `least`, and inside the whole.
    fn moved(&self, hold: Hold, x: f32, (a, b): (f64, f64), least: f64) -> (f64, f64) {
        let at = self.at(x);
        match hold {
            Hold::Start(d) => ((at + d).min(b - least).max(self.whole.0), b),
            Hold::End(d) => (a, (at + d).max(a + least).min(self.whole.1)),
            Hold::Frame(d) => {
                let start = inside(at + d, b - a, self.whole);
                (start, start + (b - a))
            }
        }
    }

    /// Handles the pointer on the strip: the part shown is `(a, b)`, and never gets shorter than
    /// `least`.
    pub fn interact(&self, ui: &mut Ui, id: Id, (a, b): (f64, f64), least: f64) -> (Response, Option<Change>) {
        let resp = ui.interact(self.rect.expand2(vec2(REACH, 2.0)), id.with("strip"), Sense::click_and_drag());
        let key = id.with("held");
        let mut held: Option<Hold> = ui.data(|d| d.get_temp(key));
        let mut change = None;
        let (down, origin, pos) = ui.input(|i| (i.pointer.primary_down(), i.pointer.press_origin(), i.pointer.latest_pos()));
        // a tap can be over before a frame has seen it held
        if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.clicked() && held.is_none()) {
            let to = self.moved(self.hold(q.x, (a, b)), q.x, (a, b), least);
            change = Some(Change::Window(to.0, to.1));
        }
        if resp.is_pointer_button_down_on() && down {
            let hold = held.or_else(|| origin.map(|o| self.hold(o.x, (a, b))));
            if let (Some(hold), Some(pos)) = (hold, pos) {
                let to = self.moved(hold, pos.x, (a, b), least);
                if to != (a, b) {
                    change = Some(Change::Window(to.0, to.1));
                }
            }
            held = hold;
        } else {
            held = None;
        }
        ui.data_mut(|d| match held {
            Some(h) => drop(d.insert_temp(key, h)),
            None => d.remove::<Hold>(key),
        });
        if let Some(p) = resp.hover_pos() {
            let scroll = widgets::wheel(ui);
            if held.is_none() && scroll.abs() > 0.5 {
                let k = (1.0 - scroll as f64 * 0.0015).clamp(0.5, 2.0);
                let (a, b) = zoomed(self.at(p.x).max(a).min(b), (a, b), k, least, self.whole);
                change = Some(Change::Window(a, b));
            }
            ui.ctx().set_cursor_icon(match held.unwrap_or_else(|| self.hold(p.x, (a, b))) {
                Hold::Start(_) | Hold::End(_) => CursorIcon::ResizeHorizontal,
                Hold::Frame(_) if held.is_some() => CursorIcon::Grabbing,
                Hold::Frame(_) => CursorIcon::Grab,
            });
        }
        if resp.double_clicked() {
            change = Some(Change::Whole);
        }
        (resp, change)
    }

    /// Draws the strip: `lines` in their colours, brighter in the frame around `(a, b)`, and
    /// `marks`, places on the axis such as the trigger's.
    pub fn paint(&self, p: &egui::Painter, (a, b): (f64, f64), lines: &[(Vec<Pos2>, Color32)], marks: &[(f64, Color32)], held: bool) {
        let pal = theme::p();
        let round = CornerRadius::same(if theme::hantek_screen() { 0 } else { 3 });
        let r = self.rect;
        p.rect_filled(r, round, pal.screen);
        let clip = p.with_clip_rect(r);
        for (v, c) in marks {
            let x = self.x(*v);
            clip.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, theme::mix(pal.screen, *c, 0.55)));
        }
        for (pts, c) in lines {
            clip.add(Shape::line(pts.clone(), Stroke::new(1.0, theme::mix(pal.screen, *c, 0.4))));
        }
        p.rect_stroke(r, round, Stroke::new(1.0, pal.grid_axis), StrokeKind::Outside);
        // the frame: at least a few pixels wide, so it is seen at any zoom
        let (mid, half) = ((self.x(a) + self.x(b)) / 2.0, ((self.x(b) - self.x(a)) / 2.0).max(2.5));
        let mid = mid.clamp(r.left() + half, (r.right() - half).max(r.left() + half));
        let f = Rect::from_min_max(pos2(mid - half, r.top()), pos2(mid + half, r.bottom()));
        p.rect_filled(f, round, pal.ink.gamma_multiply(if held { 0.16 } else { 0.10 }));
        let clip = p.with_clip_rect(f);
        for (pts, c) in lines {
            clip.add(Shape::line(pts.clone(), Stroke::new(1.0, *c)));
        }
        let edge = if held { pal.accent_ink } else { pal.muted };
        p.rect_stroke(f, round, Stroke::new(1.0, edge), StrokeKind::Middle);
        // grips at its ends
        if f.width() >= 12.0 {
            let grip = vec2(3.0, (r.height() * 0.45).round());
            for x in [f.left(), f.right()] {
                p.rect_filled(
                    Rect::from_center_size(pos2(x, f.center().y), grip),
                    CornerRadius::same(if theme::hantek_screen() { 0 } else { 1 }),
                    if held { edge } else { pal.ink },
                );
            }
        }
    }

    /// The whole's length, left of the strip.
    pub fn label(&self, p: &egui::Painter, text: &str) {
        p.text(pos2(self.rect.left() - 8.0, self.rect.center().y), Align2::RIGHT_CENTER, text, theme::mono(10.5), theme::p().faint);
    }
}

/// A curve with no more points than its pixel columns can show: the first, the lowest, the highest
/// and the last of each. A gap (`None`) ends a line.
pub fn thinned(points: impl Iterator<Item = Option<Pos2>>) -> Vec<Vec<Pos2>> {
    let mut out: Vec<Vec<Pos2>> = vec![Vec::new()];
    // the column being filled: its first, lowest, highest and last point
    let mut col: Option<[Pos2; 4]> = None;
    let close = |col: &mut Option<[Pos2; 4]>, line: &mut Vec<Pos2>| {
        if let Some([first, low, high, last]) = col.take() {
            // the way the curve goes through the column
            let (a, b) = if (first.y - low.y).abs() <= (first.y - high.y).abs() { (low, high) } else { (high, low) };
            for q in [first, a, b, last] {
                if line.last() != Some(&q) {
                    line.push(q);
                }
            }
        }
    };
    for q in points {
        let line = out.last_mut().expect("one line");
        match (q, &mut col) {
            (Some(q), Some(c)) if q.x.floor() == c[0].x.floor() => {
                if q.y < c[1].y {
                    c[1] = q;
                }
                if q.y > c[2].y {
                    c[2] = q;
                }
                c[3] = q;
            }
            (Some(q), _) => {
                close(&mut col, line);
                col = Some([q; 4]);
            }
            (None, _) => {
                close(&mut col, line);
                if !line.is_empty() {
                    out.push(Vec::new());
                }
            }
        }
    }
    close(&mut col, out.last_mut().expect("one line"));
    out.retain(|l| l.len() >= 2);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip() -> Strip {
        Strip::new(Rect::from_min_size(pos2(100.0, 20.0), vec2(1000.0, 400.0)), 46.0, (-1.0, 1.0)).unwrap()
    }

    #[test]
    fn zooming_out_stops_at_the_record() {
        // 1 µs/div with the trigger a division away: the record's length is a hair more than there
        // is from its start to its end, in floating point
        let dt = 1e-6 * 15.4 / 3850.0;
        let start = 1e-6 - 1925.0 * dt;
        let whole = (start, start + 3849.0 * dt);
        let span = whole.1 - whole.0;
        assert!(whole.1 - span < whole.0);
        let same = |(a, b): (f64, f64), to: (f64, f64)| (a - to.0).abs() < 1e-9 * span && (b - to.1).abs() < 1e-9 * span;
        for k in [1.0, 1.075, 2.0] {
            assert!(same(zoomed(0.3e-6, whole, k, 32e-9, whole), whole));
        }
        assert_eq!((inside(5.0, span, whole), inside(-5.0, span, whole)), (whole.0, whole.0));
        // some of the many records where `hi - (hi - lo) < lo`, which `clamp` would not take
        let mut crossed = 0;
        for i in 1..4000 {
            let whole = (-1e-9 * i as f64 / 7.0, 1.3e-9 * i as f64 / 3.0);
            crossed += usize::from(whole.1 - (whole.1 - whole.0) < whole.0);
            assert!(same(zoomed(0.0, whole, 2.0, 1e-12, whole), whole), "{i}");
        }
        assert!(crossed > 100, "{crossed}");
        // and in to the least, about the pointer
        let (a, b) = zoomed(0.5, (0.0, 1.0), 0.5, 0.1, (0.0, 2.0));
        assert_eq!((a, b), (0.25, 0.75));
        let (a, b) = zoomed(0.5, (0.45, 0.55), 0.5, 0.08, (0.0, 2.0));
        assert!((a - 0.46).abs() < 1e-12 && (b - 0.54).abs() < 1e-12);
    }

    #[test]
    fn the_frame_follows_the_pointer() {
        let s = strip();
        assert_eq!((s.rect.height(), s.x(0.0), s.at(600.0)), (32.0, 600.0, 0.0));
        // 500 px per unit: the frame from 550 to 700
        let w = (-0.1, 0.2);
        let near = |(a, b): (f64, f64), to: (f64, f64)| assert!((a - to.0).abs() < 1e-6 && (b - to.1).abs() < 1e-6, "{a} {b}, not {to:?}");
        // taken in the middle it keeps its place under the pointer
        let h = s.hold(650.0, w);
        assert!(matches!(h, Hold::Frame(_)));
        near(s.moved(h, 650.0, w, 0.01), w);
        near(s.moved(h, 700.0, w, 0.01), (0.0, 0.3));
        near(s.moved(h, 5000.0, w, 0.01), (0.7, 1.0));
        near(s.moved(h, -5000.0, w, 0.01), (-1.0, -0.7));
        // its ends, and no further than the least span or the record's end
        let h = s.hold(546.0, w);
        assert!(matches!(h, Hold::Start(_)));
        near(s.moved(h, 546.0, w, 0.01), w);
        near(s.moved(h, 496.0, w, 0.01), (-0.2, 0.2));
        near(s.moved(h, 900.0, w, 0.01), (0.19, 0.2));
        near(s.moved(h, -900.0, w, 0.01), (-1.0, 0.2));
        let h = s.hold(702.0, w);
        assert!(matches!(h, Hold::End(_)));
        near(s.moved(h, 752.0, w, 0.01), (-0.1, 0.3));
        near(s.moved(h, 100.0, w, 0.01), (-0.1, -0.09));
        near(s.moved(h, 9000.0, w, 0.01), (-0.1, 1.0));
        // a press beside it brings its middle there
        near(s.moved(s.hold(900.0, w), 900.0, w, 0.01), (0.45, 0.75));
        // a frame two pixels wide can still be taken, and resized
        let w = (0.0, 0.004);
        assert!(matches!(s.hold(601.0, w), Hold::Frame(_)));
        assert!(matches!(s.hold(596.0, w), Hold::Start(_)));
        assert!(matches!(s.hold(606.0, w), Hold::End(_)));
    }

    #[test]
    fn a_curve_keeps_its_peaks() {
        // 10 000 points on 100 px: a spike of one sample stays, in no more than four points a column
        let y = |i: usize| if i == 5005 { 0.0 } else { 20.0 + (i % 2) as f32 };
        let lines = thinned((0..10_000).map(|i| Some(pos2(i as f32 / 100.0, y(i)))));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].len() <= 400 && lines[0].iter().any(|q| q.y == 0.0), "{}", lines[0].len());
        assert!(lines[0].windows(2).all(|w| w[1].x >= w[0].x - 1.0));
        // few points are left as they are, and a gap parts the line
        let few = thinned([Some(1.0), Some(2.0), None, None, Some(4.0), Some(5.0), None, Some(7.0)].into_iter().map(|x| x.map(|x: f32| pos2(x * 10.0, x))));
        assert_eq!(few, [vec![pos2(10.0, 1.0), pos2(20.0, 2.0)], vec![pos2(40.0, 4.0), pos2(50.0, 5.0)]]);
        assert!(thinned(std::iter::empty()).is_empty());
    }
}
