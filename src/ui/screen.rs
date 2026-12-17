//! The time-domain screen and the XY screen: graticule with axis labels, traces (CH1, CH2, math,
//! references), envelope and persistence, histogram, cursors on real samples, markers, zoom and
//! pan, hover readout, and the scope-style status line.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, TextureHandle, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

use husbb::decode::{Annotation, Kind as DecodeKind};
use husbb::dsp;
use husbb::measure::{ceil_125, si};
use husbb::record::Waveform;
use husbb::scope::Slope;

use super::analysis::{Derived, Source, TraceData};
use super::{theme, widgets};

pub const V_DIVS: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CursorMode {
    Off,
    /// Two vertical cursors snapped to samples; reads every visible trace at each.
    Track,
    /// Two horizontal cursors on one trace.
    Voltage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Interp {
    Linear,
    Sinc,
    Step,
}

#[derive(Debug, Clone)]
pub struct Cursors {
    pub mode: CursorMode,
    /// Times of the track cursors, seconds from the trigger.
    pub t: [f64; 2],
    /// Voltage cursor levels (in the source's unit).
    pub v: [f64; 2],
    pub source: Source,
}

impl Default for Cursors {
    fn default() -> Self {
        Self { mode: CursorMode::Off, t: [f64::NAN; 2], v: [f64::NAN; 2], source: Source::Ch1 }
    }
}

/// A marker on one trace's sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marker {
    pub source: Source,
    pub index: usize,
}

/// A stored waveform drawn for comparison.
#[derive(Debug, Clone)]
pub struct RefTrace {
    pub wave: Waveform,
    pub vdiv: f64,
    pub offset_div: f64,
    pub label: String,
    pub unit: &'static str,
    pub visible: bool,
}

/// Horizontal view: centre and span in seconds; `None` shows the whole record.
#[derive(Debug, Clone, Copy, Default)]
pub struct Zoom {
    pub window: Option<(f64, f64)>,
}

#[derive(Default)]
pub struct TimeView {
    pub cursors: Cursors,
    pub markers: Vec<Marker>,
    pub zoom: Zoom,
    pub persist_tex: Option<TextureHandle>,
}

/// Status shown on the screen's top line.
pub struct Tags {
    pub running: Option<bool>,
    pub triggered: bool,
    pub left: Vec<(String, Color32)>,
    pub right: Vec<(String, Color32)>,
}

pub struct TimeInput<'a> {
    pub d: &'a Derived,
    pub show: [bool; 3],
    pub refs: &'a [Option<RefTrace>; 2],
    pub tags: Tags,
    pub overlay: &'a [(String, String, Color32)],
    pub interp: Interp,
    pub dots: bool,
    pub histogram: bool,
    pub persistence: bool,
    pub axis: Source,
    pub footer: bool,
    /// Hover readout (off for automated screenshots).
    pub hover: bool,
    /// Serial decoding to draw under the traces.
    pub decoded: &'a [Annotation],
    pub mask: Option<MaskOverlay<'a>>,
}

/// A pass/fail mask on the screen: the band and the failing samples of the record shown.
pub struct MaskOverlay<'a> {
    pub mask: &'a husbb::mask::Mask,
    pub source: Source,
    pub failures: &'a [usize],
}

pub struct TimeOut {
    /// Whole screen including labels and footer (exports crop to this).
    pub rect: Rect,
    /// Visible window in divisions of the timebase, for persistence.
    pub view_divs: (f32, f32),
}

// --- geometry -------------------------------------------------------------------------------

struct Geom {
    plot: Rect,
    /// Visible time window, seconds.
    t0: f64,
    t1: f64,
}

impl Geom {
    fn x(&self, t: f64) -> f32 {
        self.plot.left() + ((t - self.t0) / (self.t1 - self.t0)) as f32 * self.plot.width()
    }
    fn t(&self, x: f32) -> f64 {
        self.t0 + ((x - self.plot.left()) / self.plot.width()) as f64 * (self.t1 - self.t0)
    }
    fn y(&self, div: f64) -> f32 {
        self.plot.center().y - (div as f32) * self.plot.height() / V_DIVS
    }
}

/// A translucent panel with lines of text, anchored by `align` at `anchor`.
pub fn text_panel(p: &egui::Painter, anchor: Pos2, align: Align2, lines: &[(String, Color32)]) -> Rect {
    let galleys: Vec<_> = lines.iter().map(|(t, c)| p.layout_no_wrap(t.clone(), theme::mono(12.0), *c)).collect();
    let w = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max);
    let h: f32 = galleys.iter().map(|g| g.size().y).sum::<f32>() + 2.0 * galleys.len().saturating_sub(1) as f32;
    let rect = align.anchor_size(anchor, vec2(w + 16.0, h + 10.0));
    p.rect(rect, CornerRadius::same(theme::p().r_field.min(8)), theme::p().overlay, Stroke::new(1.0, theme::p().line_strong), StrokeKind::Inside);
    let mut y = rect.top() + 5.0;
    for g in galleys {
        let gh = g.size().y;
        p.galley(pos2(rect.left() + 8.0, y), g, theme::p().ink);
        y += gh + 2.0;
    }
    rect
}

/// A small filled tag with text, e.g. a cursor name.
fn tag(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, fg: Color32, bg: Color32) -> Rect {
    let g = p.layout_no_wrap(text.to_string(), FontId::new(11.0, theme::mono_bold()), fg);
    let r = align.anchor_size(pos, g.size() + vec2(12.0, 6.0));
    p.rect_filled(r, CornerRadius::same(if theme::p().pill { (r.height() / 2.0) as u8 } else { 3 }), bg);
    p.galley(r.min + vec2(6.0, 3.0), g, fg);
    r
}

fn nice_step(span: f64, target: f64) -> f64 {
    ceil_125((span / target).max(1e-15))
}

/// Time labels with a sensible number of digits for the step.
fn time_label(t: f64, step: f64) -> String {
    if t.abs() < step * 1e-6 {
        return "0".into();
    }
    si(t, "s")
}

/// Points of a trace for drawing between sample indices `i0..=i1`.
fn trace_points(d: &Derived, t: &TraceData, g: &Geom, i0: usize, i1: usize, interp: Interp) -> Vec<Vec<Pos2>> {
    let n = t.volts.len();
    if n == 0 || i0 > i1 {
        return Vec::new();
    }
    let px_per_sample = (g.x(d.time(1.0)) - g.x(d.time(0.0))).abs();
    let clamp = |div: f64| div.clamp(-4.6, 4.6);
    let mut runs: Vec<Vec<Pos2>> = vec![Vec::new()];
    let push = |p: Option<Pos2>, runs: &mut Vec<Vec<Pos2>>| match p {
        Some(p) => runs.last_mut().expect("one run").push(p),
        None => {
            if !runs.last().expect("one run").is_empty() {
                runs.push(Vec::new());
            }
        }
    };
    match interp {
        Interp::Sinc if px_per_sample > 3.0 => {
            let steps = ((px_per_sample / 2.0).ceil() as usize).clamp(2, 64);
            for i in i0..i1 {
                for k in 0..steps {
                    let fi = i as f64 + k as f64 / steps as f64;
                    let v = dsp::sinc_at(&t.volts, fi);
                    push(v.is_finite().then(|| pos2(g.x(d.time(fi)), g.y(clamp(t.y_div(v))))), &mut runs);
                }
            }
            let v = t.volts[i1];
            push(v.is_finite().then(|| pos2(g.x(d.time(i1 as f64)), g.y(clamp(t.y_div(v))))), &mut runs);
        }
        Interp::Step => {
            for i in i0..=i1 {
                let v = t.volts[i];
                if !v.is_finite() {
                    push(None, &mut runs);
                    continue;
                }
                let y = g.y(clamp(t.y_div(v)));
                push(Some(pos2(g.x(d.time(i as f64)), y)), &mut runs);
                if i < i1 {
                    push(Some(pos2(g.x(d.time(i as f64 + 1.0)), y)), &mut runs);
                }
            }
        }
        _ => {
            for i in i0..=i1 {
                let v = t.volts[i];
                push(v.is_finite().then(|| pos2(g.x(d.time(i as f64)), g.y(clamp(t.y_div(v))))), &mut runs);
            }
        }
    }
    runs.retain(|r| r.len() >= 2);
    runs
}

#[allow(clippy::too_many_arguments)]
fn band(p: &egui::Painter, d: &Derived, t: &TraceData, g: &Geom, lo: &[f64], hi: &[f64], i0: usize, i1: usize) {
    let mut mesh = Mesh::default();
    let c = t.source.color().gamma_multiply(0.28);
    for i in i0..=i1.min(lo.len().saturating_sub(1)) {
        let x = g.x(d.time(i as f64));
        let a = pos2(x, g.y(t.y_div(lo[i]).clamp(-4.6, 4.6)));
        let b = pos2(x, g.y(t.y_div(hi[i]).clamp(-4.6, 4.6)));
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(a, c);
        mesh.colored_vertex(b + vec2(0.0, if (a.y - b.y).abs() < 1.0 { -1.0 } else { 0.0 }), c);
        if i > i0 {
            mesh.add_triangle(base - 2, base - 1, base);
            mesh.add_triangle(base - 1, base, base + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

// --- the time screen --------------------------------------------------------------------------

const LEFT: f32 = 70.0;
const RIGHT: f32 = 44.0;
const TOP: f32 = 30.0;
const BOTTOM_LABELS: f32 = 20.0;
const FOOTER: f32 = 26.0;

pub fn show_time(ui: &mut egui::Ui, input: &TimeInput, st: &mut TimeView) -> TimeOut {
    let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let outer = resp.rect;
    painter.rect_filled(outer, CornerRadius::ZERO, theme::p().screen);
    let footer_h = if input.footer { FOOTER } else { 0.0 };
    let plot = Rect::from_min_max(outer.min + vec2(LEFT, TOP), outer.max - vec2(RIGHT, BOTTOM_LABELS + footer_h + 4.0));
    let d = input.d;
    let tb = d.frame.settings.timebase.max(d.dt);
    let n = d.points();
    let (full0, full1) = (d.time(0.0), d.time(n.saturating_sub(1) as f64));
    // zoom window, kept inside the record
    let (mut t0, mut t1) = st.zoom.window.unwrap_or((full0, full1));
    // a window from before a time/div change may lie outside the new record
    let eps = (full1 - full0) * 1e-6;
    if t1.is_nan() || t1 <= t0 || (t1 - t0) >= (full1 - full0) * 0.999 || t0 < full0 - eps || t1 > full1 + eps {
        (t0, t1) = (full0, full1);
        st.zoom.window = None;
    }
    let g = Geom { plot, t0, t1 };

    // zoom with the wheel, pan by dragging the background
    if let Some(ptr) = resp.hover_pos().filter(|p| plot.contains(*p)) {
        let scroll = super::widgets::wheel(ui);
        if scroll.abs() > 0.5 && n > 8 {
            let k = (1.0 - scroll as f64 * 0.0015).clamp(0.5, 2.0);
            let at = g.t(ptr.x);
            let min_span = d.dt * 8.0;
            let span = ((t1 - t0) * k).clamp(min_span, full1 - full0);
            let a = at - (at - t0) * span / (t1 - t0);
            let a = a.clamp(full0, full1 - span);
            st.zoom.window = Some((a, a + span));
        }
    }
    if resp.dragged_by(egui::PointerButton::Primary)
        && let Some((a, b)) = st.zoom.window
    {
        let dt = -(resp.drag_delta().x / plot.width()) as f64 * (b - a);
        let span = b - a;
        let a2 = (a + dt).clamp(full0, full1 - span);
        st.zoom.window = Some((a2, a2 + span));
    }
    let g = Geom { plot, t0: st.zoom.window.map_or(full0, |w| w.0), t1: st.zoom.window.map_or(full1, |w| w.1) };
    let i0 = d.index_f(g.t0).floor().max(0.0) as usize;
    let i1 = (d.index_f(g.t1).ceil().max(0.0) as usize).min(n.saturating_sub(1));

    // persistence below everything else
    if input.persistence
        && let Some(tex) = &st.persist_tex
    {
        painter.image(tex.id(), plot, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    let step = nice_step(g.t1 - g.t0, 14.0);
    graticule(&painter, &g, step);
    axis_labels(&painter, &g, step, d, input.axis);

    let clip = painter.with_clip_rect(plot.expand(1.0));
    // references
    for (k, r) in input.refs.iter().enumerate() {
        let Some(r) = r.as_ref().filter(|r| r.visible) else { continue };
        let pts: Vec<Pos2> = r
            .wave
            .time
            .iter()
            .zip(&r.wave.values)
            .filter(|(t, _)| **t >= g.t0 - (g.t1 - g.t0) * 0.01 && **t <= g.t1 + (g.t1 - g.t0) * 0.01)
            .map(|(&t, &v)| pos2(g.x(t), g.y((v / r.vdiv + r.offset_div).clamp(-4.6, 4.6))))
            .collect();
        if pts.len() >= 2 {
            clip.line(pts, Stroke::new(1.2, theme::p().refs[k].gamma_multiply(0.85)));
        }
    }
    // mask band, one vertical span per pixel column
    if let Some(mo) = &input.mask
        && let Some(tr) = d.trace(mo.source)
    {
        let col = theme::p().info;
        let (fill, edge) = (Stroke::new(1.0, col.gamma_multiply(0.13)), Stroke::new(1.0, col.gamma_multiply(0.6)));
        let m = mo.mask;
        let y = |v: f64| g.y((v / tr.vdiv + tr.offset_div).clamp(-4.6, 4.6));
        let (mut upper, mut lower) = (Vec::new(), Vec::new());
        for px in plot.left().floor() as i32..=plot.right().ceil() as i32 {
            let x = px as f32 + 0.5;
            let j = ((g.t(x) - m.t0) / m.dt).round();
            if j < 0.0 || j >= m.len() as f64 {
                continue;
            }
            let (lo, hi) = (m.lo[j as usize], m.hi[j as usize]);
            if !(lo.is_finite() && hi.is_finite()) {
                continue;
            }
            let (ya, yb) = (y(hi), y(lo));
            clip.line_segment([pos2(x, ya), pos2(x, yb)], fill);
            upper.push(pos2(x, ya));
            lower.push(pos2(x, yb));
        }
        if upper.len() >= 2 {
            clip.line(upper, edge);
            clip.line(lower, edge);
        }
    }
    // traces: math under the channels, CH1 on top as on the scope
    let order = [Source::Math, Source::Ch2, Source::Ch1];
    for src in order {
        if !input.show[src.index()] {
            continue;
        }
        let Some(t) = d.trace(src) else { continue };
        if let Some((lo, hi)) = &t.envelope {
            band(&clip, d, t, &g, lo, hi, i0, i1);
        }
        let width = if input.persistence { 1.1 } else { 1.4 };
        for run in trace_points(d, t, &g, i0, i1, input.interp) {
            clip.line(run, Stroke::new(width, src.color()));
        }
        let px_per_sample = (g.x(d.time(1.0)) - g.x(d.time(0.0))).abs();
        if input.dots || px_per_sample > 7.0 {
            for i in i0..=i1 {
                let v = t.volts[i];
                if v.is_finite() {
                    clip.circle_filled(pos2(g.x(d.time(i as f64)), g.y(t.y_div(v).clamp(-4.6, 4.6))), 2.0, src.color());
                }
            }
        }
    }
    // samples outside the mask, over the traces
    if let Some(mo) = &input.mask
        && let Some(tr) = d.trace(mo.source)
    {
        for &i in mo.failures.iter().take(5000) {
            let (Some(&v), t) = (tr.volts.get(i), d.time(i as f64)) else { continue };
            if t >= g.t0 && t <= g.t1 {
                clip.circle_filled(pos2(g.x(t), g.y((v / tr.vdiv + tr.offset_div).clamp(-4.6, 4.6))), 2.4, theme::p().stop);
            }
        }
    }
    if input.histogram {
        histogram(&clip, d, &g, input.show);
    }
    if !input.decoded.is_empty() {
        decode_lane(&clip, d, &g, input.decoded);
    }
    level_markers(&painter, &g, d, input.show);
    tags(&painter, outer, &g, &input.tags);
    if input.footer {
        footer(&painter, Rect::from_min_max(pos2(outer.left(), outer.bottom() - FOOTER), outer.max), d, input.show);
    }

    let dragging = cursors(ui, &painter, &g, d, input.show, &mut st.cursors);
    markers(&resp, &painter, &g, d, input.show, &mut st.markers);
    if !input.overlay.is_empty() {
        let lines: Vec<(String, Color32)> = input.overlay.iter().map(|(k, v, c)| (format!("{k:<18}{v:>10}"), *c)).collect();
        text_panel(&painter, plot.left_bottom() + vec2(6.0, -6.0), Align2::LEFT_BOTTOM, &lines);
    }
    if input.hover && !dragging && !resp.dragged() {
        hover(&painter, &g, d, input.show, resp.hover_pos());
    }
    if resp.double_clicked() && !plot.contains(resp.interact_pointer_pos().unwrap_or_default()) {
        st.zoom.window = None;
    }
    let view_divs = ((g.t0 / tb) as f32, (g.t1 / tb) as f32);
    TimeOut { rect: outer, view_divs }
}

fn graticule(p: &egui::Painter, g: &Geom, step: f64) {
    let r = g.plot;
    let first = (g.t0 / step).ceil() as i64;
    let last = (g.t1 / step).floor() as i64;
    for k in first..=last {
        let x = g.x(k as f64 * step);
        if k == 0 {
            continue;
        }
        p.extend(Shape::dotted_line(&[pos2(x, r.top()), pos2(x, r.bottom())], theme::p().grid_axis, 4.0, 0.6));
    }
    for j in -3..=3 {
        if j != 0 {
            let y = g.y(j as f64);
            p.extend(Shape::dotted_line(&[pos2(r.left(), y), pos2(r.right(), y)], theme::p().grid_axis, 4.0, 0.6));
        }
    }
    let axis = Stroke::new(1.0, theme::p().grid_axis);
    let cy = g.y(0.0);
    p.line_segment([pos2(r.left(), cy), pos2(r.right(), cy)], axis);
    // minor ticks on the centre line: five per grid step
    let minor = step / 5.0;
    let mut k = (g.t0 / minor).ceil() as i64;
    while (k as f64) * minor <= g.t1 {
        let x = g.x(k as f64 * minor);
        p.line_segment([pos2(x, cy - 3.0), pos2(x, cy + 3.0)], axis);
        k += 1;
    }
    if g.t0 <= 0.0 && g.t1 >= 0.0 {
        let x0 = g.x(0.0);
        p.line_segment([pos2(x0, r.top()), pos2(x0, r.bottom())], axis);
        let mut y = -4.0;
        while y <= 4.0 {
            let py = g.y(y);
            p.line_segment([pos2(x0 - 3.0, py), pos2(x0 + 3.0, py)], axis);
            y += 0.2;
        }
    }
    p.rect_stroke(r, 0.0, Stroke::new(1.0, theme::p().grid_axis), StrokeKind::Outside);
}

fn axis_labels(p: &egui::Painter, g: &Geom, step: f64, d: &Derived, axis: Source) {
    let r = g.plot;
    let font = theme::mono(10.5);
    let first = (g.t0 / step).ceil() as i64;
    let last = (g.t1 / step).floor() as i64;
    let count = (last - first + 1).max(1) as f32;
    let every = if r.width() / count < 54.0 { 2 } else { 1 };
    for k in first..=last {
        if k % every != 0 {
            continue;
        }
        let t = k as f64 * step;
        p.text(pos2(g.x(t), r.bottom() + 4.0), Align2::CENTER_TOP, time_label(t, step), font.clone(), theme::p().faint);
    }
    if let Some(t) = d.trace(axis) {
        let c = theme::dim(t.source.color(), 0.75);
        // a short plot labels every other division so the labels never touch
        let every = if r.height() / V_DIVS < 20.0 { 2 } else { 1 };
        for j in -4..=4 {
            if j % every != 0 {
                continue;
            }
            let v = (j as f64 - t.offset_div) * t.vdiv;
            let v = if v.abs() < t.vdiv * 1e-6 { 0.0 } else { v };
            p.text(pos2(r.left() - 27.0, g.y(j as f64)), Align2::RIGHT_CENTER, si(v, t.unit), font.clone(), c);
        }
    }
}

fn flag_left(p: &egui::Painter, y: f32, x: f32, text: &str, color: Color32) {
    let g = p.layout_no_wrap(text.to_string(), FontId::new(11.0, theme::mono_bold()), theme::p().screen);
    let w = g.size().x + 8.0;
    let h = 15.0;
    let tip = pos2(x, y);
    let body = Rect::from_min_size(pos2(x - 6.0 - w, y - h / 2.0), vec2(w, h));
    p.rect_filled(body, CornerRadius { nw: 2, sw: 2, ne: 0, se: 0 }, color);
    p.add(Shape::convex_polygon(vec![body.right_top(), tip, body.right_bottom()], color, Stroke::NONE));
    p.galley(body.min + vec2(4.0, (h - g.size().y) / 2.0), g, theme::p().screen);
}

fn flag_right(p: &egui::Painter, y: f32, x: f32, text: &str, color: Color32) {
    let g = p.layout_no_wrap(text.to_string(), FontId::new(11.0, theme::mono_bold()), theme::p().screen);
    let w = g.size().x + 8.0;
    let h = 15.0;
    let body = Rect::from_min_size(pos2(x + 6.0, y - h / 2.0), vec2(w, h));
    p.rect_filled(body, CornerRadius { nw: 0, sw: 0, ne: 2, se: 2 }, color);
    p.add(Shape::convex_polygon(vec![body.left_top(), body.left_bottom(), pos2(x, y)], color, Stroke::NONE));
    p.galley(body.min + vec2(4.0, (h - g.size().y) / 2.0), g, theme::p().screen);
}

fn level_markers(p: &egui::Painter, g: &Geom, d: &Derived, show: [bool; 3]) {
    let r = g.plot;
    for (src, name) in [(Source::Math, "M"), (Source::Ch2, "2"), (Source::Ch1, "1")] {
        if !show[src.index()] {
            continue;
        }
        let Some(t) = d.trace(src) else { continue };
        let y = g.y(t.offset_div.clamp(-4.0, 4.0));
        flag_left(p, y, r.left() - 1.0, name, src.color());
    }
    let s = &d.frame.settings;
    let src = s.trigger_source;
    if let Some(t) = d.trace(if src == 2 { Source::Ch2 } else { Source::Ch1 }) {
        let y = g.y(t.y_div(s.trigger_level).clamp(-4.0, 4.0));
        flag_right(p, y, r.right() + 1.0, "T", theme::p().trigger);
    }
    if g.t0 <= 0.0 && g.t1 >= 0.0 {
        let x = g.x(0.0);
        p.add(Shape::convex_polygon(vec![pos2(x - 6.0, r.top() - 9.0), pos2(x + 6.0, r.top() - 9.0), pos2(x, r.top() - 1.0)], theme::p().trigger, Stroke::NONE));
    } else {
        // trigger point outside the zoomed window: an arrow on that side
        let (x, dir) = if g.t1 < 0.0 { (r.right() - 2.0, 1.0) } else { (r.left() + 2.0, -1.0) };
        p.add(Shape::convex_polygon(vec![pos2(x, r.top() - 5.0), pos2(x - 8.0 * dir, r.top() - 10.0), pos2(x - 8.0 * dir, r.top())], theme::p().trigger, Stroke::NONE));
    }
}

fn tags(p: &egui::Painter, outer: Rect, g: &Geom, t: &Tags) {
    let y = outer.top() + TOP / 2.0;
    let mut x = g.plot.left();
    let pal = theme::p();
    let (run_text, dot) = match t.running {
        Some(true) => ("Running", pal.run),
        Some(false) => ("Stopped", pal.stop),
        None => ("No data", pal.faint),
    };
    x = widgets::status_chip(p, pos2(x, y), Align2::LEFT_CENTER, run_text, dot).right() + 6.0;
    let (tr, trc) = if t.triggered { ("Triggered", pal.ink) } else { ("Not triggered", pal.muted) };
    x = widgets::chip(p, pos2(x, y), Align2::LEFT_CENTER, tr, trc, pal.overlay, Some(pal.line_strong)).right() + 6.0;
    for (s, c) in &t.left {
        x = widgets::chip(p, pos2(x, y), Align2::LEFT_CENTER, s, *c, pal.overlay, Some(pal.line_strong)).right() + 6.0;
    }
    let mut xr = g.plot.right();
    for (s, c) in t.right.iter().rev() {
        let g = p.layout_no_wrap(s.clone(), theme::mono(11.0), *c);
        let w = g.size().x;
        p.galley(pos2(xr - w, y - g.size().y / 2.0), g, *c);
        xr -= w + 14.0;
    }
}

fn footer(p: &egui::Painter, r: Rect, d: &Derived, show: [bool; 3]) {
    p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, theme::p().line));
    let y = r.center().y;
    let mut x = r.left() + 10.0;
    let s = &d.frame.settings;
    let font = theme::mono(11.5);
    let badge = |p: &egui::Painter, x: f32, name: &str, text: String, c: Color32| -> f32 {
        let g = p.layout_no_wrap(name.to_string(), FontId::new(11.0, theme::mono_bold()), theme::p().screen);
        let b = Rect::from_min_size(pos2(x, y - 8.0), vec2(g.size().x + 8.0, 16.0));
        p.rect_filled(b, CornerRadius::same(4), c);
        p.galley(b.min + vec2(4.0, (16.0 - g.size().y) / 2.0), g, theme::p().screen);
        let t = p.layout_no_wrap(text, font.clone(), c);
        let w = t.size().x;
        p.galley(pos2(b.right() + 6.0, y - t.size().y / 2.0), t, c);
        b.right() + 6.0 + w + 16.0
    };
    for (src, name) in [(Source::Ch1, "1"), (Source::Ch2, "2")] {
        let Some(t) = d.trace(src) else { continue };
        let ch = src.channel().unwrap_or(1);
        let coupling = &s.coupling[ch - 1];
        let probe = s.probe[ch - 1];
        let mut text = format!("{}/", si(t.vdiv, "V"));
        if !coupling.is_empty() {
            text += &format!(" {coupling}");
        }
        if probe > 0.0 {
            text += &format!(" {probe}x");
        }
        let c = if show[src.index()] { src.color() } else { theme::p().faint };
        x = badge(p, x, name, text, c);
    }
    if let Some(t) = d.trace(Source::Math) {
        let c = if show[2] { theme::p().math } else { theme::p().faint };
        x = badge(p, x, "M", format!("{}  {}/", t.label, si(t.vdiv, t.unit)), c);
    }
    let tb = format!("{}/div  {}", si(s.timebase, "s"), si(1.0 / d.dt, "Sa/s"));
    x = badge(p, x, "H", tb, theme::p().ink);
    let slope = match s.trigger_slope {
        Slope::Rising => "↑",
        Slope::Falling => "↓",
        Slope::Either => "↕",
    };
    let _ = badge(p, x, "T", format!("CH{} {slope} {}  {}", s.trigger_source, si(s.trigger_level, "V"), s.trigger_sweep.label()), theme::p().trigger);
}

/// Decoded bytes as boxes along the bottom of the screen.
fn decode_lane(p: &egui::Painter, d: &Derived, g: &Geom, items: &[Annotation]) {
    let y0 = g.plot.bottom() - 22.0;
    let lane = Rect::from_min_max(pos2(g.plot.left(), y0), pos2(g.plot.right(), g.plot.bottom() - 2.0));
    p.rect_filled(lane, CornerRadius::ZERO, theme::p().overlay);
    for (i, a) in items.iter().enumerate() {
        let (x0, x1) = (g.x(d.time(a.start)), g.x(d.time(a.end)));
        if x1 < g.plot.left() || x0 > g.plot.right() {
            continue;
        }
        let color = match a.kind {
            DecodeKind::Data => theme::p().info,
            DecodeKind::Address => theme::p().decode,
            DecodeKind::Start | DecodeKind::Stop => theme::p().run,
            DecodeKind::Ack | DecodeKind::Field => theme::p().muted,
            DecodeKind::Nack | DecodeKind::Error => theme::p().stop,
        };
        if x1 - x0 < 3.0 {
            p.line_segment([pos2(x0, lane.top() + 2.0), pos2(x0, lane.bottom() - 2.0)], Stroke::new(1.5, color));
            // the label, where it does not run into the next item
            let galley = p.layout_no_wrap(a.text.clone(), theme::mono(9.5), color);
            let room = items.get(i + 1).map_or(f32::INFINITY, |n| g.x(d.time(n.start)) - x0);
            if a.kind != DecodeKind::Ack && galley.size().x + 4.0 < room {
                p.galley(pos2(x0 + 2.0, lane.top() + 1.0), galley, color);
            }
            continue;
        }
        let r = Rect::from_min_max(pos2(x0, lane.top() + 3.0), pos2(x1, lane.bottom() - 3.0));
        p.rect(r, CornerRadius::same(3), color.gamma_multiply(0.18), Stroke::new(1.0, color), StrokeKind::Inside);
        // the whole text, else the short form: the value ("ID 123" -> "123"), or the text without
        // its first word ("CRC 0C8B" -> "0C8B")
        let short = match a.value {
            Some(v) => Some(format!("{v:X}")),
            None => a.text.split_once(' ').map(|(_, rest)| rest.to_string()),
        };
        for text in std::iter::once(a.text.clone()).chain(short) {
            let galley = p.layout_no_wrap(text, theme::mono(10.5), theme::p().ink);
            if galley.size().x + 6.0 < r.width() {
                p.galley(r.center() - galley.size() / 2.0, galley, theme::p().ink);
                break;
            }
        }
    }
}

fn histogram(p: &egui::Painter, d: &Derived, g: &Geom, show: [bool; 3]) {
    let rows = (g.plot.height() / 3.0) as usize;
    if rows < 8 {
        return;
    }
    for t in &d.traces {
        if !show[t.source.index()] {
            continue;
        }
        let mut counts = vec![0u32; rows];
        for &v in t.volts.iter().filter(|v| v.is_finite()) {
            let div = t.y_div(v);
            let k = ((4.0 - div) / 8.0 * rows as f64).floor();
            if k >= 0.0 && (k as usize) < rows {
                counts[k as usize] += 1;
            }
        }
        let max = *counts.iter().max().unwrap_or(&1) as f32;
        if max <= 0.0 {
            continue;
        }
        let c = t.source.color().gamma_multiply(0.35);
        let h = g.plot.height() / rows as f32;
        for (k, &cnt) in counts.iter().enumerate() {
            if cnt == 0 {
                continue;
            }
            let w = 70.0 * cnt as f32 / max;
            let y = g.plot.top() + k as f32 * h;
            p.rect_filled(Rect::from_min_max(pos2(g.plot.right() - w, y), pos2(g.plot.right(), y + h)), CornerRadius::ZERO, c);
        }
    }
}

/// Returns true while a cursor is being dragged.
fn cursors(ui: &mut egui::Ui, p: &egui::Painter, g: &Geom, d: &Derived, show: [bool; 3], c: &mut Cursors) -> bool {
    let r = g.plot;
    let stroke = Stroke::new(1.0, theme::p().cursor);
    let mut dragging = false;
    let n = d.points();
    if n == 0 {
        return false;
    }
    match c.mode {
        CursorMode::Off => {}
        CursorMode::Track => {
            let span = g.t1 - g.t0;
            for i in 0..2 {
                if !c.t[i].is_finite() || c.t[i] < g.t0 || c.t[i] > g.t1 {
                    c.t[i] = g.t0 + span * [0.3, 0.7][i];
                }
                // snap to the nearest sample, so every reading is a real sample
                let idx = d.index_f(c.t[i]).round().clamp(0.0, (n - 1) as f64);
                let ts = d.time(idx);
                let x = g.x(ts);
                let hit = Rect::from_min_max(pos2(x - 5.0, r.top()), pos2(x + 5.0, r.bottom()));
                let resp = ui.interact(hit, ui.scope_id().with(("husbb_track", i)), Sense::drag());
                if resp.dragged() {
                    dragging = true;
                    c.t[i] = (c.t[i] + (resp.drag_delta().x / r.width()) as f64 * span).clamp(g.t0, g.t1);
                } else {
                    c.t[i] = ts;
                }
                if resp.hovered() || resp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                p.extend(Shape::dashed_line(&[pos2(x, r.top()), pos2(x, r.bottom())], stroke, 5.0, 3.0));
                tag(p, pos2(x, r.top() + 1.0), Align2::CENTER_TOP, ["A", "B"][i], theme::p().screen, theme::p().cursor);
                for t in &d.traces {
                    if show[t.source.index()]
                        && let Some(&v) = t.volts.get(idx as usize)
                        && v.is_finite()
                    {
                        p.circle(pos2(x, g.y(t.y_div(v).clamp(-4.0, 4.0))), 3.5, t.source.color(), Stroke::new(1.5, theme::p().screen));
                    }
                }
            }
        }
        CursorMode::Voltage => {
            let Some(t) = d.trace(c.source).or_else(|| d.traces.first()) else { return false };
            for i in 0..2 {
                let lim = (-4.0 - t.offset_div) * t.vdiv..=(4.0 - t.offset_div) * t.vdiv;
                if !c.v[i].is_finite() || !lim.contains(&c.v[i]) {
                    c.v[i] = ([1.5, -1.5][i] - t.offset_div) * t.vdiv;
                }
                let y = g.y(t.y_div(c.v[i]));
                let hit = Rect::from_min_max(pos2(r.left(), y - 5.0), pos2(r.right(), y + 5.0));
                let resp = ui.interact(hit, ui.scope_id().with(("husbb_volt", i)), Sense::drag());
                if resp.dragged() {
                    dragging = true;
                    let nv = c.v[i] - (resp.drag_delta().y / (r.height() / V_DIVS)) as f64 * t.vdiv;
                    c.v[i] = nv.clamp(*lim.start(), *lim.end());
                }
                if resp.hovered() || resp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                }
                p.extend(Shape::dashed_line(&[pos2(r.left(), y), pos2(r.right(), y)], stroke, 5.0, 3.0));
                tag(p, pos2(r.left() + 1.0, y), Align2::LEFT_CENTER, ["A", "B"][i], theme::p().screen, theme::p().cursor);
            }
        }
    }
    dragging
}

/// Double-click drops a marker on the nearest visible trace; right-click removes the nearest one.
fn markers(resp: &egui::Response, p: &egui::Painter, g: &Geom, d: &Derived, show: [bool; 3], list: &mut Vec<Marker>) {
    let pos_of = |m: &Marker| -> Option<Pos2> {
        let t = d.trace(m.source)?;
        let v = *t.volts.get(m.index)?;
        v.is_finite().then(|| pos2(g.x(d.time(m.index as f64)), g.y(t.y_div(v).clamp(-4.0, 4.0))))
    };
    if let Some(pt) = resp.interact_pointer_pos() {
        if resp.double_clicked() && g.plot.contains(pt) {
            let idx = d.index_f(g.t(pt.x)).round();
            if idx >= 0.0 && (idx as usize) < d.points() {
                let idx = idx as usize;
                let best = d
                    .traces
                    .iter()
                    .filter(|t| show[t.source.index()])
                    .filter_map(|t| {
                        let v = *t.volts.get(idx)?;
                        v.is_finite().then(|| (t.source, (g.y(t.y_div(v)) - pt.y).abs()))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((source, _)) = best {
                    list.push(Marker { source, index: idx });
                }
            }
        }
        if resp.secondary_clicked()
            && let Some((i, _)) =
                list.iter().enumerate().filter_map(|(i, m)| Some((i, pos_of(m)?.distance(pt)))).filter(|(_, dd)| *dd < 14.0).min_by(|a, b| a.1.total_cmp(&b.1))
        {
            list.remove(i);
        }
    }
    for (n, m) in list.iter().enumerate() {
        if !show[m.source.index()] {
            continue;
        }
        let Some(pt) = pos_of(m) else { continue };
        if !g.plot.contains(pt) {
            continue;
        }
        let Some(t) = d.trace(m.source) else { continue };
        p.circle(pt, 4.5, Color32::TRANSPARENT, Stroke::new(1.5, theme::p().ink));
        p.circle_filled(pt, 2.0, m.source.color());
        let v = t.volts[m.index];
        tag(
            p,
            pt + vec2(7.0, -7.0),
            Align2::LEFT_BOTTOM,
            &format!("M{} {} {}", n + 1, si(d.time(m.index as f64), "s"), si(v, t.unit)),
            theme::p().ink,
            theme::p().overlay,
        );
    }
}

fn hover(p: &egui::Painter, g: &Geom, d: &Derived, show: [bool; 3], at: Option<Pos2>) {
    let Some(pos) = at.filter(|pt| g.plot.contains(*pt)) else { return };
    let n = d.points();
    if n == 0 {
        return;
    }
    let i = d.index_f(g.t(pos.x)).round().clamp(0.0, (n - 1) as f64) as usize;
    let mut lines = vec![(format!("t  {}", si(d.time(i as f64), "s")), theme::p().ink)];
    for t in &d.traces {
        if show[t.source.index()]
            && let Some(&v) = t.volts.get(i)
        {
            lines.push((format!("{:<4} {}", t.source.label(), si(v, t.unit)), t.source.color()));
        }
    }
    let x = g.x(d.time(i as f64));
    p.line_segment([pos2(x, g.plot.top()), pos2(x, g.plot.bottom())], Stroke::new(1.0, theme::p().border));
    let right_side = pos.x + 150.0 < g.plot.right();
    let below = pos.y < g.plot.center().y;
    let anchor = pos + vec2(if right_side { 14.0 } else { -14.0 }, if below { 14.0 } else { -14.0 });
    let align = match (right_side, below) {
        (true, true) => Align2::LEFT_TOP,
        (false, true) => Align2::RIGHT_TOP,
        (true, false) => Align2::LEFT_BOTTOM,
        (false, false) => Align2::RIGHT_BOTTOM,
    };
    text_panel(p, anchor, align, &lines);
}

/// Track cursor readings: (time A, time B), and per visible trace (value at A, at B, unit).
pub type TrackReadout = ([f64; 2], Vec<(Source, [f64; 2], &'static str)>);

pub fn track_readout(d: &Derived, c: &Cursors, show: [bool; 3]) -> Option<TrackReadout> {
    let n = d.points();
    if n == 0 || !c.t[0].is_finite() || !c.t[1].is_finite() {
        return None;
    }
    let ia = d.index_f(c.t[0]).round().clamp(0.0, (n - 1) as f64) as usize;
    let ib = d.index_f(c.t[1]).round().clamp(0.0, (n - 1) as f64) as usize;
    let vals = d.traces.iter().filter(|t| show[t.source.index()]).filter_map(|t| Some((t.source, [*t.volts.get(ia)?, *t.volts.get(ib)?], t.unit))).collect();
    Some(([d.time(ia as f64), d.time(ib as f64)], vals))
}

// --- XY ---------------------------------------------------------------------------------------

pub fn show_xy(ui: &mut egui::Ui, d: &Derived, tags_in: Tags, readout: &[(String, Color32)]) -> Rect {
    let (resp, p) = ui.allocate_painter(ui.available_size(), Sense::hover());
    let outer = resp.rect;
    p.rect_filled(outer, CornerRadius::ZERO, theme::p().screen);
    let side = (outer.height() - TOP - 30.0).min(outer.width() - 120.0).max(50.0);
    let plot = Rect::from_center_size(pos2(outer.center().x, outer.top() + TOP + side / 2.0 + 4.0), Vec2::splat(side));
    let g = Geom { plot, t0: 0.0, t1: 1.0 };
    for j in -4i32..=4 {
        let k = plot.width() / 8.0;
        let x = plot.center().x + j as f32 * k;
        let y = plot.center().y + j as f32 * k;
        if j == 0 {
            p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, theme::p().grid_axis));
            p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, theme::p().grid_axis));
        } else if j.abs() < 4 {
            p.extend(Shape::dotted_line(&[pos2(x, plot.top()), pos2(x, plot.bottom())], theme::p().grid_axis, 4.0, 0.6));
            p.extend(Shape::dotted_line(&[pos2(plot.left(), y), pos2(plot.right(), y)], theme::p().grid_axis, 4.0, 0.6));
        }
    }
    p.rect_stroke(plot, 0.0, Stroke::new(1.0, theme::p().grid_axis), StrokeKind::Outside);
    tags(&p, outer, &g, &tags_in);
    match (d.trace(Source::Ch1), d.trace(Source::Ch2)) {
        (Some(a), Some(b)) => {
            let k = plot.width() / 8.0;
            let pts: Vec<Pos2> = a
                .volts
                .iter()
                .zip(&b.volts)
                .map(|(&x, &y)| pos2(plot.center().x + (a.y_div(x).clamp(-4.2, 4.2) as f32) * k, plot.center().y - (b.y_div(y).clamp(-4.2, 4.2) as f32) * k))
                .collect();
            let c = theme::mix(theme::p().ch1, theme::p().ch2, 0.5);
            p.with_clip_rect(plot.expand(1.0)).line(pts, Stroke::new(1.1, c.gamma_multiply(0.85)));
            p.text(pos2(plot.right() + 8.0, plot.center().y), Align2::LEFT_CENTER, format!("X: CH1 {}/", si(a.vdiv, "V")), theme::mono(11.0), theme::p().ch1);
            p.text(pos2(plot.center().x, plot.top() - 4.0), Align2::CENTER_BOTTOM, format!("Y: CH2 {}/", si(b.vdiv, "V")), theme::mono(11.0), theme::p().ch2);
            if !readout.is_empty() {
                let anchor = if plot.left() - outer.left() > 230.0 {
                    (plot.left_top() + vec2(-16.0, 0.0), Align2::RIGHT_TOP)
                } else {
                    (plot.left_bottom() + vec2(6.0, -6.0), Align2::LEFT_BOTTOM)
                };
                text_panel(&p, anchor.0, anchor.1, readout);
            }
        }
        _ => {
            p.text(plot.center(), Align2::CENTER_CENTER, "XY needs CH1 and CH2 on", FontId::new(14.0, theme::medium()), theme::p().muted);
        }
    }
    outer
}

/// The empty screen while there is no record.
pub fn show_empty(ui: &mut egui::Ui, title: &str, detail: &str) -> Rect {
    let (resp, p) = ui.allocate_painter(ui.available_size(), Sense::hover());
    let outer = resp.rect;
    p.rect_filled(outer, CornerRadius::ZERO, theme::p().screen);
    let plot = Rect::from_min_max(outer.min + vec2(LEFT, TOP), outer.max - vec2(RIGHT, BOTTOM_LABELS + FOOTER + 4.0));
    let g = Geom { plot, t0: -7.0, t1: 7.0 };
    graticule(&p, &g, 1.0);
    let bg = Rect::from_center_size(plot.center(), vec2(420.0, 64.0));
    p.rect_filled(bg, CornerRadius::same(2), theme::p().screen);
    p.text(plot.center() - vec2(0.0, 11.0), Align2::CENTER_CENTER, title, FontId::new(14.0, theme::semibold()), theme::p().ink);
    p.text(plot.center() + vec2(0.0, 12.0), Align2::CENTER_CENTER, detail, FontId::proportional(12.0), theme::p().muted);
    outer
}
