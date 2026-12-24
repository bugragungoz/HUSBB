//! The time-domain screen and the XY screen: graticule with axis labels, traces (CH1, CH2, math,
//! references), envelope and persistence, histogram, cursors on real samples, markers, zoom and
//! pan, hover readout, and the scope-style status line.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, TextureHandle, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

use husbb::decode::{Annotation, Kind as DecodeKind};
use husbb::dsp;
use husbb::figure::{ScaleTrace, scope_labels, scope_scale, step_label};
use husbb::measure::{ceil_125, si};
use husbb::record::Waveform;
use husbb::scope::{Slope, Sweep};

use super::analysis::{Derived, Gate, MeasItem, MeasKind, Source, TraceData};
use super::icons::Icon;
use super::meas_marks::{Mark, Marks};
use super::overview::{self, Strip};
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
    /// A level marker being dragged, with where it would go.
    grab: Option<Grab>,
    /// The trace the right-click menu measures (nearest to where it was opened).
    menu_source: Option<Source>,
    /// The measurement under the pointer in that menu: the screen shows where it would be taken.
    pub menu_hover: Option<MeasItem>,
    /// The part marked by dragging over the plot, and one being marked: from where.
    pub area: Option<Area>,
    marking: Option<Pos2>,
    area_holds: bool,
}

/// A part of the record marked on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub t: (f64, f64),
    /// In divisions; without them the whole height.
    pub y: Option<(f64, f64)>,
    /// The record is held for it, and let go with it.
    pub holds: bool,
}

/// A marker at the edge of the screen being dragged; sent to the scope on release.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Grab {
    /// A channel's (or the math trace's) position, divisions.
    Offset(Source, f64),
    /// Trigger level, volts.
    Level(f64),
    /// The trigger point moved this many seconds to the right.
    Shift(f64),
}

/// What the user did on the scope screen that the app carries out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScreenAction {
    /// A trace's new vertical position, divisions.
    Offset(Source, f64),
    /// New trigger level, volts.
    /// In volts at the scope, whatever the channel shows.
    TriggerLevel(f64),
    /// Trigger level to the middle of the source signal.
    TriggerMid,
    /// The trigger point was dragged this many seconds to the right.
    ShiftTrigger(f64),
    /// Trigger point back to the middle of the record.
    CenterTrigger,
    Measure(MeasKind, Source),
    ClearMarkers,
    /// Measure over another part of the record.
    Gate(Gate),
    /// Marker `n` was taken away (right-click on it).
    MarkerRemoved(usize, Marker),
    Hold,
    Copy,
    Export,
    Autoset,
    /// An area was marked on the plot, and what is to be done with it.
    AreaMarked,
    AreaToFigure,
    AreaZoom,
    AreaMeasure,
    AreaCsv,
    AreaClose,
    /// The record into the figure view.
    ToFigure,
    /// The spectrum, or its harmonics, into the figure view.
    SpectrumToFigure,
    /// The table of harmonics onto the clipboard.
    CopyHarmonics,
    /// New data into the figure that is open there.
    UpdateFigure,
}

/// The menus' last words on figures: a new one of what they are of, and new data for the one that
/// is open (`update`), when it is of that. Returns which was asked for.
pub fn figure_items(ui: &mut egui::Ui, update: bool, new: ScreenAction, tip: &str) -> Option<ScreenAction> {
    let mut action = None;
    if ui.button("Send to figure").on_hover_text(tip).clicked() {
        action = Some(new);
    }
    if update && ui.button("Update the figure").on_hover_text(UPDATE_TIP).clicked() {
        action = Some(ScreenAction::UpdateFigure);
    }
    if action.is_some() {
        ui.close();
    }
    action
}

pub const UPDATE_TIP: &str = "This into the figure that is open, in the place of its data: its title, notes, names, colours and size stay";

/// Measurements offered in the right-click menu.
pub const QUICK_MEASURE: [MeasKind; 12] = [
    MeasKind::Freq,
    MeasKind::Period,
    MeasKind::Vpp,
    MeasKind::Vamp,
    MeasKind::Vrms,
    MeasKind::Vavg,
    MeasKind::Vmax,
    MeasKind::Vmin,
    MeasKind::Rise,
    MeasKind::Fall,
    MeasKind::Duty,
    MeasKind::PosWidth,
];

/// Status shown on the screen's top line.
pub struct Tags {
    /// The scope sends nothing at the moment (link off, unplugged): this is the last it sent.
    pub last: bool,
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
    /// The whole record in a strip over the plot while it shows a part of it.
    pub strip: bool,
    /// Hover readout (off for automated screenshots).
    pub hover: bool,
    /// Serial decoding to draw under the traces.
    pub decoded: &'a [Annotation],
    pub mask: Option<MaskOverlay<'a>>,
    /// The channel and trigger markers can be dragged (a live scope, not a held record).
    pub scope_edit: bool,
    /// The math trace's marker can be dragged (live records).
    pub math_edit: bool,
    /// The trigger is an edge trigger (its level can be dragged).
    pub edge: bool,
    /// On hold (the menu offers Resume).
    pub held: bool,
    /// The measurements in the table (ticked in the menu).
    pub items: &'a [MeasItem],
    /// What the measurements are taken over, and the time span when it is a part of the record
    /// (dimmed outside).
    pub gate: Gate,
    pub gate_span: Option<(f64, f64)>,
    /// Where the measurement under the pointer in the table (or the selected one) is taken, in
    /// its colour.
    pub marks: Option<(&'a Marks, Color32)>,
    /// A decoded item picked in the decode table: its time span, seconds.
    pub highlight: Option<(f64, f64)>,
    /// A figure is open that takes this record in the place of its own.
    pub update_figure: bool,
    /// The harmonic pointed at among the bars: what the signal is with the harmonics up to it is
    /// drawn over the trace, and the harmonic itself.
    pub upto: Option<usize>,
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
    pub action: Option<ScreenAction>,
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
    fn div(&self, y: f32) -> f64 {
        f64::from((self.plot.center().y - y) * V_DIVS / self.plot.height())
    }
}

/// A translucent panel with lines of text, anchored by `align` at `anchor`.
pub fn text_panel(p: &egui::Painter, anchor: Pos2, align: Align2, lines: &[(String, Color32)]) -> Rect {
    if theme::hantek_screen() {
        return line_boxes(p, anchor, align, lines);
    }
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

/// How many lines a `text_panel` of the height `h` takes.
pub fn panel_room(h: f32) -> usize {
    room_for(h, theme::hantek_screen())
}

fn room_for(h: f32, boxes: bool) -> usize {
    // (a line of 12 px monospace and its gap; a box has its edges around each line)
    let (line, edges) = if boxes { (25.0, -BOX_GAP) } else { (18.0, 8.0) };
    ((h - edges) / line).floor().max(0.0) as usize
}

/// Between the boxes of the DSO2D15's read-out.
const BOX_GAP: f32 = 3.0;

/// The DSO2D15's read-out: each line in a box of its own, the boxes as wide as the widest. An
/// empty line is a gap.
fn line_boxes(p: &egui::Painter, anchor: Pos2, align: Align2, lines: &[(String, Color32)]) -> Rect {
    let pal = theme::p();
    let galleys: Vec<_> = lines.iter().map(|(t, c)| p.layout_no_wrap(t.clone(), theme::mono(12.0), *c)).collect();
    let w = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max) + 14.0;
    let row = galleys.iter().map(|g| g.size().y).fold(14.0, f32::max) + 6.0;
    let step = |text: &str| if text.is_empty() { 2.0 * BOX_GAP } else { row + BOX_GAP };
    let h = lines.iter().map(|(t, _)| step(t)).sum::<f32>() - BOX_GAP;
    let rect = align.anchor_size(anchor, vec2(w, h.max(0.0)));
    let mut y = rect.top();
    for (g, (text, _)) in galleys.into_iter().zip(lines) {
        if !text.is_empty() {
            let r = Rect::from_min_size(pos2(rect.left(), y), vec2(w, row));
            p.rect_filled(r, theme::round(4), pal.overlay);
            p.galley(pos2(r.left() + 7.0, r.center().y - g.size().y / 2.0), g, pal.ink);
        }
        y += step(text);
    }
    rect
}

/// A small filled tag with text, e.g. a cursor name.
fn tag(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, fg: Color32, bg: Color32) -> Rect {
    let g = p.layout_no_wrap(text.to_string(), FontId::new(11.0, theme::mono_bold()), fg);
    let r = align.anchor_size(pos, g.size() + vec2(12.0, 6.0));
    p.rect_filled(r, theme::round(if theme::p().pill { (r.height() / 2.0) as u8 } else { 3 }), bg);
    p.galley(r.min + vec2(6.0, 3.0), g, fg);
    r
}

fn nice_step(span: f64, target: f64) -> f64 {
    ceil_125((span / target).max(1e-15))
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

/// A trace of the whole record in the strip, on the screen's divisions.
fn in_small(d: &Derived, t: &TraceData, s: &Strip) -> Vec<Vec<Pos2>> {
    let (mid, div) = (s.rect.center().y, (s.rect.height() - 4.0) / V_DIVS);
    let y = |v: f64| mid - t.y_div(v).clamp(-4.0, 4.0) as f32 * div;
    overview::thinned(t.volts.iter().enumerate().map(|(i, v)| v.is_finite().then(|| pos2(s.x(d.time(i as f64)), y(*v)))))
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
    let body = Rect::from_min_max(outer.min + vec2(LEFT, TOP), outer.max - vec2(RIGHT, BOTTOM_LABELS + footer_h + 4.0));
    let d = input.d;
    let tb = d.frame.settings.timebase.max(d.dt);
    let n = d.points();
    let full = (d.time(0.0), d.time(n.saturating_sub(1) as f64));
    let (full0, full1) = full;
    // zoom window, kept inside the record; one from before a time/div change may lie outside the
    // new record
    let eps = (full1 - full0) * 1e-6;
    let part = |(a, b): (f64, f64)| (b > a && b - a < (full1 - full0) * 0.999 && a >= full0 - eps && b <= full1 + eps).then_some((a, b));
    st.zoom.window = st.zoom.window.and_then(part);
    // at least this much is shown
    let least = d.dt * 8.0;

    // the whole record over the plot while a part of it is shown
    let strip_id = resp.id.with("overview");
    let room = overview::room(ui, strip_id, input.strip && st.zoom.window.is_some(), body.height());
    let strip = Strip::new(body, room, full);
    let mut strip_held = false;
    if let (Some(s), Some(w)) = (&strip, st.zoom.window) {
        let (r, change) = s.interact(ui, strip_id, w, least);
        match change {
            Some(overview::Change::Window(a, b)) => st.zoom.window = part((a, b)),
            Some(overview::Change::Whole) => st.zoom.window = None,
            None => {}
        }
        strip_held = r.is_pointer_button_down_on();
        r.on_hover_text_at_pointer("The whole record: drag the frame to move along it, its ends to show more or less; double-click shows all of it (Esc)");
    }
    let plot = Rect::from_min_max(body.min + vec2(0.0, room), body.max);
    let (t0, t1) = st.zoom.window.unwrap_or(full);
    let g = Geom { plot, t0, t1 };

    // zoom with the wheel, pan by dragging the background
    if let Some(ptr) = resp.hover_pos().filter(|p| plot.contains(*p)) {
        let scroll = widgets::wheel(ui);
        if scroll.abs() > 0.5 && n > 8 {
            let k = (1.0 - scroll as f64 * 0.0015).clamp(0.5, 2.0);
            st.zoom.window = part(overview::zoomed(g.t(ptr.x), (t0, t1), k, least, full));
        }
    }
    // dragging over the whole record marks a part of it; while zoomed, with Shift
    if resp.drag_started_by(egui::PointerButton::Primary) && (st.zoom.window.is_none() || ui.input(|i| i.modifiers.shift)) {
        st.marking = ui.input(|i| i.pointer.press_origin()).filter(|p| plot.contains(*p));
        if st.marking.is_some() {
            // (what was held for the one before stays held for this one)
            st.area_holds = st.area.take().is_some_and(|a| a.holds);
        }
    }
    if resp.dragged_by(egui::PointerButton::Primary)
        && st.marking.is_none()
        && let Some((a, b)) = st.zoom.window
    {
        let dt = -(resp.drag_delta().x / plot.width()) as f64 * (b - a);
        let start = overview::inside(a + dt, b - a, full);
        st.zoom.window = part((start, start + (b - a)));
    }
    let g = Geom { plot, t0: st.zoom.window.map_or(full0, |w| w.0), t1: st.zoom.window.map_or(full1, |w| w.1) };
    // the markers at the edges: handled before the traces are drawn, so a trace being moved
    // follows the pointer
    let mut action = grab_markers(ui, &g, d, input, st);
    let moved: Option<TraceData> = match st.grab {
        Some(Grab::Offset(src, div)) => d.trace(src).map(|t| TraceData { offset_div: snap_div(div), ..t.clone() }),
        _ => None,
    };
    let trace_of = |src: Source| moved.as_ref().filter(|m| m.source == src).or_else(|| d.trace(src));
    let i0 = d.index_f(g.t0).floor().max(0.0) as usize;
    let i1 = (d.index_f(g.t1).ceil().max(0.0) as usize).min(n.saturating_sub(1));

    // persistence below everything else
    if input.persistence
        && let Some(tex) = &st.persist_tex
    {
        painter.image(tex.id(), plot, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    let hantek = theme::hantek_screen();
    let (step, anchor) = time_grid(&g, tb, st.zoom.window.is_some(), hantek);
    if hantek {
        graticule_hantek(&painter, &g, step, anchor);
    } else {
        graticule(&painter, &g, step);
    }
    // the scale follows the traces as drawn (a trace being dragged included), the chosen one first
    let mut scaled: Vec<&TraceData> = Vec::new();
    for src in [input.axis, Source::Ch1, Source::Ch2, Source::Math] {
        if input.show[src.index()] && !scaled.iter().any(|t| t.source == src) {
            scaled.extend(trace_of(src));
        }
    }
    axis_labels(&painter, &g, step, anchor, &scaled, (i0, i1));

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
            clip.line(pts, Stroke::new(1.2, theme::p().reference(k).gamma_multiply(0.85)));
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
        let Some(t) = trace_of(src) else { continue };
        if let Some((lo, hi)) = &t.envelope {
            band(&clip, d, t, &g, lo, hi, i0, i1);
        }
        let width = if input.persistence { 1.1 } else { 1.4 };
        let parts = input.upto.and_then(|k| d.harmonics.iter().find(|(s, h)| *s == src && k <= h.lines.len()).map(|(_, h)| (k, h)));
        // (behind the curves of its harmonics)
        let color = if parts.is_some() { src.color().gamma_multiply(0.55) } else { src.color() };
        for run in trace_points(d, t, &g, i0, i1, input.interp) {
            if theme::neon() {
                for (more, light) in [(5.0, 0.10), (2.4, 0.18)] {
                    clip.line(run.clone(), Stroke::new(width + more, color.gamma_multiply(light)));
                }
            }
            clip.line(run, Stroke::new(width, color));
        }
        if let Some((k, h)) = parts {
            harmonic_curves(&clip, d, t, &g, h, k);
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
    if let Some(span) = input.highlight {
        highlight(&clip, &g, span, !input.decoded.is_empty());
    }
    if let Some(span) = input.gate_span {
        gate_shade(&clip, &g, span);
    }
    if let Some((marks, color)) = input.marks {
        meas_marks(&clip, &g, d, marks, color);
    }
    level_markers(&painter, &g, d, input.show, st.grab);
    if let Some(s) = &strip {
        let lines: Vec<(Vec<Pos2>, Color32)> = order
            .into_iter()
            .filter(|src| input.show[src.index()])
            .filter_map(trace_of)
            .flat_map(|t| in_small(d, t, s).into_iter().map(|l| (l, t.source.color())))
            .collect();
        let mut marks = vec![(0.0, theme::p().trigger)];
        if st.cursors.mode == CursorMode::Track {
            marks.extend(st.cursors.t.map(|t| (t, theme::p().cursor)));
        }
        marks.retain(|(t, _)| (full0..=full1).contains(t));
        s.paint(&painter, (g.t0, g.t1), &lines, &marks, strip_held);
        s.label(&painter, &si(d.dt * n as f64, "s"));
    }
    let footer_rect = Rect::from_min_max(pos2(outer.left(), outer.bottom() - FOOTER), outer.max);
    if hantek {
        tags_hantek(&painter, outer, &g, &input.tags, d);
        if input.footer {
            footer_hantek(&painter, footer_rect, g.plot, d, input.show);
        }
    } else {
        tags(&painter, outer, &g, &input.tags);
        if input.footer {
            footer(&painter, footer_rect, d, input.show);
        }
    }

    if let Some(a) = mark_area(ui, &resp, &clip, &g, input, st, least) {
        action = Some(a);
    }
    let dragging = cursors(ui, &painter, &g, d, input.show, &mut st.cursors) || st.grab.is_some();
    let removed = markers(&resp, &painter, &g, d, input.show, &mut st.markers);
    // the menu sets it again while a measurement in it is under the pointer
    let menu_hover = st.menu_hover.take();
    // right-click: a menu (unless the click removed a marker)
    if let Some((n, m)) = removed {
        action = Some(ScreenAction::MarkerRemoved(n, m));
    } else {
        if resp.secondary_clicked() {
            let at = resp.interact_pointer_pos().unwrap_or(plot.center());
            st.menu_source = nearest_trace(&g, d, input.show, at).or(Some(input.axis));
        }
        resp.context_menu(|ui| {
            if let Some(a) = screen_menu(ui, input, st) {
                action = Some(a);
            }
        });
    }
    if st.menu_hover != menu_hover {
        // the marks follow on the next frame
        ui.ctx().request_repaint();
    }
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
    TimeOut { rect: outer, view_divs, action }
}

/// The part of the record being marked, or marked, and what can be done with it.
fn mark_area(ui: &egui::Ui, resp: &egui::Response, p: &egui::Painter, g: &Geom, input: &TimeInput, st: &mut TimeView, least: f64) -> Option<ScreenAction> {
    let mut action = None;
    if let Some(from) = st.marking {
        if let Some(to) = resp.interact_pointer_pos() {
            let r = Rect::from_two_pos(from, to).intersect(g.plot);
            // a flat stroke marks a time alone
            let flat = r.height() < 24.0;
            st.area =
                (r.width() > 4.0).then(|| Area { t: (g.t(r.left()), g.t(r.right())), y: (!flat).then(|| (g.div(r.bottom()), g.div(r.top()))), holds: st.area_holds });
        }
        if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            st.marking = None;
            st.area = st.area.take().filter(|a| a.t.1 - a.t.0 >= least);
            action = Some(if st.area.is_some() { ScreenAction::AreaMarked } else { ScreenAction::AreaClose });
        }
    }
    let a = st.area?;
    if !input.hover {
        return action;
    }
    let (y0, y1) = a.y.map_or((g.plot.top(), g.plot.bottom()), |(lo, hi)| (g.y(hi), g.y(lo)));
    let r = Rect::from_min_max(pos2(g.x(a.t.0), y0), pos2(g.x(a.t.1), y1));
    let t = theme::p();
    p.rect_filled(r, CornerRadius::ZERO, t.accent.gamma_multiply(0.12));
    p.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
    let size = format!("{}  ({})", si(a.t.1 - a.t.0, "s"), si(1.0 / (a.t.1 - a.t.0), "Hz"));
    if st.marking.is_some() {
        text_panel(p, r.center_top() + vec2(0.0, 6.0), Align2::CENTER_TOP, &[(size, t.ink)]);
        return action;
    }
    // under it, over it, or in it where there is no room for either
    let y = match (r.bottom() + 56.0 <= g.plot.bottom(), r.top() - 52.0 >= g.plot.top()) {
        (true, _) => r.bottom() + 8.0,
        (false, true) => r.top() - 48.0,
        _ => g.plot.bottom() - 48.0,
    };
    let at = pos2(r.center().x.clamp(g.plot.left() + 230.0, (g.plot.right() - 230.0).max(g.plot.left() + 230.0)), y);
    egui::Area::new(egui::Id::unique("marked-area")).fixed_pos(at).pivot(Align2::CENTER_TOP).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        theme::dialog(6).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(size).font(theme::mono(11.5)).color(t.muted));
                let buttons = [
                    (Icon::Figure, "Send to figure", "This part in the figure editor: mark it, label it, export it", ScreenAction::AreaToFigure),
                    (Icon::Magnify, "Zoom in", "Only this part on the screen", ScreenAction::AreaZoom),
                    (Icon::Measure, "Measure", "Cursors at its ends, and the measurements over what is between them", ScreenAction::AreaMeasure),
                    (Icon::SaveAs, "CSV", "The samples of this part as a file", ScreenAction::AreaCsv),
                ];
                for (icon, label, tip, what) in buttons {
                    let r = if what == ScreenAction::AreaToFigure { widgets::primary(ui, Some(icon), label, true) } else { widgets::button(ui, Some(icon), label) };
                    if r.on_hover_text(tip).clicked() {
                        action = Some(what);
                    }
                }
                if widgets::icon_button(ui, Icon::Close, "Let go (Esc)", 24.0).clicked() {
                    action = Some(ScreenAction::AreaClose);
                }
            });
        });
    });
    action
}

/// Positions are set in steps of 0.02 division.
fn snap_div(div: f64) -> f64 {
    (div * 50.0).round() / 50.0
}

/// The visible trace closest to `at` (vertically, at that time).
fn nearest_trace(g: &Geom, d: &Derived, show: [bool; 3], at: Pos2) -> Option<Source> {
    let idx = d.index_f(g.t(at.x)).round();
    if idx < 0.0 || idx as usize >= d.points() {
        return None;
    }
    d.traces
        .iter()
        .filter(|t| show[t.source.index()])
        .filter_map(|t| {
            let v = *t.volts.get(idx as usize)?;
            v.is_finite().then(|| (t.source, (g.y(t.y_div(v)) - at.y).abs()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(s, _)| s)
}

/// Drag handles on the channel flags (vertical position), the T flag (trigger level) and the
/// trigger point (horizontal position). Dragging shows where the marker goes and sends it on
/// release; a double-click centres it (the trigger level: to the middle of the signal).
fn grab_markers(ui: &mut egui::Ui, g: &Geom, d: &Derived, input: &TimeInput, st: &mut TimeView) -> Option<ScreenAction> {
    let r = g.plot;
    let div_h = r.height() / V_DIVS;
    let id = ui.scope_id().with("husbb_grab");
    let mut action = None;
    // channel flags; CH1 last so it wins where flags overlap, as it is drawn on top
    for src in [Source::Math, Source::Ch2, Source::Ch1] {
        let editable = if src == Source::Math { input.math_edit } else { input.scope_edit };
        if !editable || !input.show[src.index()] {
            continue;
        }
        let Some(t) = d.trace(src) else { continue };
        let div = match st.grab {
            Some(Grab::Offset(s, div)) if s == src => snap_div(div),
            _ => t.offset_div,
        };
        let y = g.y(div.clamp(-4.0, 4.0));
        let hit = Rect::from_min_max(pos2(r.left() - 26.0, y - 9.0), pos2(r.left() + 3.0, y + 9.0));
        let resp = ui.interact(hit, id.with(("offset", src.index())), Sense::click_and_drag());
        if resp.drag_started() {
            st.grab = Some(Grab::Offset(src, t.offset_div));
        }
        if resp.dragged()
            && let Some(Grab::Offset(s, div)) = &mut st.grab
            && *s == src
        {
            *div = (*div - (resp.drag_delta().y / div_h) as f64).clamp(-4.0, 4.0);
        }
        if resp.drag_stopped()
            && let Some(Grab::Offset(s, div)) = st.grab.take()
            && s == src
            && (snap_div(div) - t.offset_div).abs() > 1e-6
        {
            action = Some(ScreenAction::Offset(src, snap_div(div)));
        }
        if resp.double_clicked() {
            action = Some(ScreenAction::Offset(src, 0.0));
        }
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        resp.on_hover_text(format!("{} position: drag up or down; double-click centres it", src.display()));
    }
    if !input.scope_edit {
        st.grab = st.grab.filter(|g| matches!(g, Grab::Offset(Source::Math, _)));
        return action;
    }
    // trigger level
    let s = &d.frame.settings;
    let tsrc = if s.trigger_source == 2 { Source::Ch2 } else { Source::Ch1 };
    if input.edge
        && let Some(t) = d.trace(tsrc)
    {
        let set = s.trigger_level / t.per_unit;
        let level = match st.grab {
            Some(Grab::Level(v)) => v,
            _ => set,
        };
        let y = g.y(t.y_div(level).clamp(-4.0, 4.0));
        let hit = Rect::from_min_max(pos2(r.right() - 3.0, y - 9.0), pos2(r.right() + 26.0, y + 9.0));
        let resp = ui.interact(hit, id.with("level"), Sense::click_and_drag());
        if resp.drag_started() {
            st.grab = Some(Grab::Level(set));
        }
        if resp.dragged()
            && let Some(Grab::Level(v)) = &mut st.grab
        {
            let lim = ((-4.0 - t.offset_div) * t.vdiv, (4.0 - t.offset_div) * t.vdiv);
            *v = (*v - (resp.drag_delta().y / div_h) as f64 * t.vdiv).clamp(lim.0, lim.1);
        }
        if resp.drag_stopped()
            && let Some(Grab::Level(v)) = st.grab.take()
        {
            // steps of 1/50 division, like the level knob
            let step = t.vdiv / 50.0;
            let v = (v / step).round() * step;
            if (v - set).abs() > step * 0.5 {
                action = Some(ScreenAction::TriggerLevel(v * t.per_unit));
            }
        }
        if resp.double_clicked() {
            action = Some(ScreenAction::TriggerMid);
        }
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        resp.on_hover_text("Trigger level: drag up or down; double-click sets it to the middle of the signal");
    }
    // trigger point
    let shift = match st.grab {
        Some(Grab::Shift(dt)) => dt,
        _ => 0.0,
    };
    if (g.t0..=g.t1).contains(&shift) {
        let x = g.x(shift);
        let hit = Rect::from_min_max(pos2(x - 9.0, r.top() - 13.0), pos2(x + 9.0, r.top() + 1.0));
        let resp = ui.interact(hit, id.with("position"), Sense::click_and_drag());
        if resp.drag_started() {
            st.grab = Some(Grab::Shift(0.0));
        }
        if resp.dragged()
            && let Some(Grab::Shift(dt)) = &mut st.grab
        {
            *dt = (*dt + (resp.drag_delta().x / r.width()) as f64 * (g.t1 - g.t0)).clamp(g.t0, g.t1);
        }
        if resp.drag_stopped()
            && let Some(Grab::Shift(dt)) = st.grab.take()
        {
            let step = s.timebase.max(d.dt) / 50.0;
            let dt = (dt / step).round() * step;
            if dt != 0.0 {
                action = Some(ScreenAction::ShiftTrigger(dt));
            }
        }
        if resp.double_clicked() {
            action = Some(ScreenAction::CenterTrigger);
        }
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        resp.on_hover_text("Trigger position: drag left or right; double-click centres it");
    }
    action
}

/// The right-click menu of the scope screen.
fn screen_menu(ui: &mut egui::Ui, input: &TimeInput, st: &mut TimeView) -> Option<ScreenAction> {
    ui.set_min_width(210.0);
    let mut action = None;
    let d = input.d;
    let src = st.menu_source.filter(|s| d.trace(*s).is_some()).or_else(|| d.traces.first().map(|t| t.source));
    if let Some(src) = src {
        ui.menu_button(format!("Measure {}", src.display()), |ui| {
            ui.set_min_width(150.0);
            for kind in QUICK_MEASURE {
                let on = input.items.contains(&MeasItem::new(kind, src));
                let b = egui::Button::new(kind.name()).selected(on).right_text(if on { "in table" } else { "" });
                let b = ui.add(b).on_hover_text(kind.about());
                if b.hovered() {
                    st.menu_hover = Some(MeasItem::new(kind, src));
                }
                if b.clicked() {
                    action = Some(ScreenAction::Measure(kind, src));
                    ui.close();
                }
            }
        });
    }
    ui.menu_button("Cursors", |ui| {
        for (mode, label) in [(CursorMode::Off, "Off"), (CursorMode::Track, "Time (A and B on the samples)"), (CursorMode::Voltage, "Level")] {
            if ui.radio(st.cursors.mode == mode, label).clicked() {
                st.cursors.mode = mode;
                if mode == CursorMode::Voltage
                    && let Some(src) = src
                {
                    st.cursors.source = src;
                }
                ui.close();
            }
        }
    });
    ui.menu_button("Measure over", |ui| {
        for gate in Gate::ALL {
            if ui.radio(input.gate == gate, gate.label()).on_hover_text(gate.tip()).clicked() {
                action = Some(ScreenAction::Gate(gate));
                ui.close();
            }
        }
    });
    // what cannot be done now is not listed
    if st.zoom.window.is_some() || !st.markers.is_empty() {
        ui.separator();
    }
    if st.zoom.window.is_some() && ui.add(egui::Button::new("Whole record").shortcut_text("Esc")).on_hover_text("Undo the zoom").clicked() {
        st.zoom.window = None;
        ui.close();
    }
    if !st.markers.is_empty() && ui.button("Clear markers").clicked() {
        action = Some(ScreenAction::ClearMarkers);
        ui.close();
    }
    ui.separator();
    if ui.add(egui::Button::new(if input.held { "Resume" } else { "Hold" }).shortcut_text("H")).clicked() {
        action = Some(ScreenAction::Hold);
        ui.close();
    }
    if ui.button("Copy screen").clicked() {
        action = Some(ScreenAction::Copy);
        ui.close();
    }
    let tip = "A figure for a report: add a title, notes, arrows, cursors and dots, then export PNG, SVG or PDF";
    action = action.or(figure_items(ui, input.update_figure, ScreenAction::ToFigure, tip));
    if ui.add(egui::Button::new("Export").shortcut_text("E")).on_hover_text("PNG, CSV or WAV into the export folder, as chosen in Settings").clicked() {
        action = Some(ScreenAction::Export);
        ui.close();
    }
    ui.separator();
    if ui.add_enabled(input.scope_edit, egui::Button::new("Auto setup")).on_hover_text("Auto setup on the scope (changes every setting; Ctrl+Z puts them back)").clicked()
    {
        action = Some(ScreenAction::Autoset);
        ui.close();
    }
    action
}

/// The signal of a trace as its harmonics up to the `k`th give it, and the `k`th by itself (dashed,
/// around the mean).
fn harmonic_curves(p: &egui::Painter, d: &Derived, t: &TraceData, g: &Geom, h: &husbb::harmonics::Harmonics, k: usize) {
    let ink = theme::p().ink;
    let (mut sum, mut own) = (Vec::new(), Vec::new());
    for px in g.plot.left().floor() as i32..=g.plot.right().ceil() as i32 {
        let x = px as f32;
        let at = g.t(x) - d.time(0.0);
        let (all, before) = (h.at(at, k), h.at(at, k - 1));
        let y = |v: f64| g.y(t.y_div(v).clamp(-4.6, 4.6));
        sum.push(pos2(x, y(all)));
        own.push(pos2(x, y(h.dc + all - before)));
    }
    if k > 1 {
        p.extend(egui::Shape::dashed_line(&own, Stroke::new(1.0, ink.gamma_multiply(0.75)), 5.0, 3.0));
    }
    p.line(sum, Stroke::new(1.6, ink));
}

/// The time grid as (step, anchor): lines at `anchor + k * step`. Round steps from the trigger
/// point; on the Hantek screen one line per division from the record's centre, as on the scope
/// (round steps from near the middle once zoomed in).
fn time_grid(g: &Geom, tb: f64, zoomed: bool, hantek: bool) -> (f64, f64) {
    let span = g.t1 - g.t0;
    if !hantek {
        return (nice_step(span, 14.0), 0.0);
    }
    if !zoomed && (4.0..=40.0).contains(&(span / tb)) {
        return (tb, (g.t0 + g.t1) / 2.0);
    }
    let step = nice_step(span, 14.0);
    (step, ((g.t0 + g.t1) / 2.0 / step).round() * step)
}

/// The DSO2D15's graticule: a frame with ruler ticks every fifth of a division on all four
/// sides, a line of single dots (one every fifth) on every division, and a solid centre cross
/// with ticks. Everything sits on whole pixels so the dots stay crisp.
fn graticule_hantek(p: &egui::Painter, g: &Geom, step: f64, anchor: f64) {
    let r = g.plot;
    let c = theme::p().grid_axis;
    let ppp = p.pixels_per_point();
    // lines and dots a whole number of device pixels wide, centred so they cover whole pixels
    let wpx = ppp.round().max(1.0);
    let odd = wpx as i32 % 2 == 1;
    let px = |v: f32| if odd { ((v * ppp).floor() + 0.5) / ppp } else { (v * ppp).round() / ppp };
    let line = Stroke::new(wpx / ppp, c);
    let fifth_x = (g.x(anchor + step) - g.x(anchor)).abs() / 5.0;
    let fifth_y = r.height() / V_DIVS / 5.0;
    let ax = g.x(anchor);
    let cy = r.center().y;
    let xs: Vec<f32> = if fifth_x >= 2.0 {
        let k0 = ((r.left() - ax) / fifth_x).ceil() as i32;
        let k1 = ((r.right() - ax) / fifth_x).floor() as i32;
        (k0..=k1).map(|k| ax + k as f32 * fifth_x).collect()
    } else {
        Vec::new()
    };
    let ys: Vec<f32> = (0..=(V_DIVS as i32 * 5)).map(|k| r.top() + k as f32 * fifth_y).collect();
    let mut dots = Mesh::default();
    let size = Vec2::splat(wpx / ppp);
    let mut dot = |x: f32, y: f32| dots.add_colored_rect(Rect::from_center_size(pos2(px(x), px(y)), size), c);
    let k0 = ((g.t0 - anchor) / step).ceil() as i64;
    let k1 = ((g.t1 - anchor) / step).floor() as i64;
    for k in k0..=k1 {
        let x = g.x(anchor + k as f64 * step);
        if k == 0 || x - r.left() < 2.0 || r.right() - x < 2.0 {
            continue;
        }
        for &y in &ys[1..ys.len() - 1] {
            dot(x, y);
        }
    }
    for j in -3..=3 {
        if j == 0 {
            continue;
        }
        let y = g.y(j as f64);
        for &x in &xs {
            dot(x, y);
        }
    }
    p.add(Shape::mesh(dots));
    let tick = 3.0;
    for &x in &xs {
        let x = px(x);
        p.line_segment([pos2(x, r.top()), pos2(x, r.top() + tick)], line);
        p.line_segment([pos2(x, r.bottom() - tick), pos2(x, r.bottom())], line);
        p.line_segment([pos2(x, cy - tick), pos2(x, cy + tick + 1.0)], line);
    }
    let centre_x = (r.left()..=r.right()).contains(&ax).then_some(px(ax));
    for &y in &ys {
        let y = px(y);
        p.line_segment([pos2(r.left(), y), pos2(r.left() + tick, y)], line);
        p.line_segment([pos2(r.right() - tick, y), pos2(r.right(), y)], line);
        if let Some(x) = centre_x {
            p.line_segment([pos2(x - tick, y), pos2(x + tick + 1.0, y)], line);
        }
    }
    let cyp = px(cy);
    p.line_segment([pos2(r.left(), cyp), pos2(r.right(), cyp)], line);
    if let Some(x) = centre_x {
        p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], line);
    }
    p.rect_stroke(Rect::from_min_max(pos2(px(r.left()), px(r.top())), pos2(px(r.right()), px(r.bottom()))), 0.0, line, StrokeKind::Middle);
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

fn axis_labels(p: &egui::Painter, g: &Geom, step: f64, anchor: f64, traces: &[&TraceData], (i0, i1): (usize, usize)) {
    let r = g.plot;
    let font = theme::mono(10.5);
    let first = ((g.t0 - anchor) / step).ceil() as i64;
    let last = ((g.t1 - anchor) / step).floor() as i64;
    // one prefix along the axis, and digits to tell the labels apart when zoomed in; fewer of
    // them where they would touch
    let most = g.t0.abs().max(g.t1.abs());
    let labels: Vec<(i64, f32, String)> = (first..=last)
        .map(|k| {
            let t = anchor + k as f64 * step;
            (k, g.x(t), step_label(t, step, most, "s"))
        })
        .collect();
    let widest = labels.iter().map(|l| l.2.chars().count()).max().unwrap_or(1) as f32 * font.size * 0.6;
    let gap = labels.windows(2).map(|w| w[1].1 - w[0].1).fold(f32::INFINITY, f32::min);
    let every = [1, 2, 5, 10, 20].into_iter().find(|n| gap * *n as f32 >= widest + 10.0).unwrap_or(50);
    for (k, x, text) in labels {
        if k % every == 0 {
            p.text(pos2(x, r.bottom() + 4.0), Align2::CENTER_TOP, text, font.clone(), theme::p().faint);
        }
    }
    // round values (0 V, 1 V...), each trace's over its own band when the traces lie apart
    let scales: Vec<ScaleTrace> = traces
        .iter()
        .map(|t| {
            let seen = t.volts.get(i0..=i1.min(t.volts.len().saturating_sub(1))).unwrap_or(&[]);
            let span = seen.iter().filter(|v| v.is_finite()).fold(None, |acc: Option<(f64, f64)>, &v| Some(acc.map_or((v, v), |(lo, hi)| (lo.min(v), hi.max(v)))));
            ScaleTrace { per_div: t.vdiv, offset: t.offset_div, span: span.map(|(lo, hi)| (t.y_div(lo), t.y_div(hi))) }
        })
        .collect();
    let mut last_y = f32::NEG_INFINITY;
    let scale = scope_scale(&scales, -V_DIVS as f64 / 2.0, V_DIVS as f64 / 2.0);
    let labels = scope_labels(&scale, |i| traces[i].unit);
    for ((y, _, i), label) in scale.into_iter().zip(labels) {
        let py = g.y(y);
        // a short plot keeps the labels apart
        if (py - last_y).abs() < 14.0 {
            continue;
        }
        last_y = py;
        let t = traces[i];
        let c = theme::dim(t.source.color(), 0.75);
        p.text(pos2(r.left() - 27.0, py), Align2::RIGHT_CENTER, label, font.clone(), c);
        p.line_segment([pos2(r.left(), py), pos2(r.left() + 5.0, py)], Stroke::new(1.0, c));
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

fn level_markers(p: &egui::Painter, g: &Geom, d: &Derived, show: [bool; 3], grab: Option<Grab>) {
    let r = g.plot;
    let pal = theme::p();
    for (src, name) in [(Source::Math, "M"), (Source::Ch2, "2"), (Source::Ch1, "1")] {
        if !show[src.index()] {
            continue;
        }
        let Some(t) = d.trace(src) else { continue };
        let div = match grab {
            Some(Grab::Offset(s, div)) if s == src => snap_div(div),
            _ => t.offset_div,
        };
        let y = g.y(div.clamp(-4.0, 4.0));
        if matches!(grab, Some(Grab::Offset(s, _)) if s == src) {
            p.extend(Shape::dashed_line(&[pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0, src.color().gamma_multiply(0.7)), 6.0, 4.0));
            let text = format!("{}  {:+.2} div  {}", src.display(), div, si(div * t.vdiv, t.unit));
            tag(p, pos2(r.left() + 6.0, y - 4.0), Align2::LEFT_BOTTOM, &text, pal.screen, src.color());
        } else if let Some(n) = src.user_name() {
            // the user's name for the trace, at its marker
            tag(p, pos2(r.left() + 5.0, y), Align2::LEFT_CENTER, &n, pal.screen, src.color());
        }
        flag_left(p, y, r.left() - 1.0, name, src.color());
    }
    let s = &d.frame.settings;
    let src = s.trigger_source;
    if let Some(t) = d.trace(if src == 2 { Source::Ch2 } else { Source::Ch1 }) {
        let level = match grab {
            Some(Grab::Level(v)) => v,
            _ => s.trigger_level / t.per_unit,
        };
        let y = g.y(t.y_div(level).clamp(-4.0, 4.0));
        if matches!(grab, Some(Grab::Level(_))) {
            p.extend(Shape::dashed_line(&[pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0, pal.trigger.gamma_multiply(0.8)), 6.0, 4.0));
            tag(p, pos2(r.right() - 6.0, y - 4.0), Align2::RIGHT_BOTTOM, &format!("Trigger {}", si(level, t.unit)), pal.screen, pal.trigger);
        }
        let flag = if theme::hantek_screen() { t.source.color() } else { pal.trigger };
        flag_right(p, y, r.right() + 1.0, "T", flag);
    }
    let shift = match grab {
        Some(Grab::Shift(dt)) => Some(dt),
        _ => None,
    };
    let at = shift.unwrap_or(0.0);
    if g.t0 <= at && g.t1 >= at {
        let x = g.x(at);
        if let Some(dt) = shift {
            p.extend(Shape::dashed_line(&[pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, pal.trigger.gamma_multiply(0.8)), 6.0, 4.0));
            let text = if dt.abs() < s.timebase.max(d.dt) / 100.0 { "Trigger point".to_string() } else { format!("Trigger point {}", signed_time(dt)) };
            let align = if x > r.center().x { Align2::RIGHT_TOP } else { Align2::LEFT_TOP };
            tag(p, pos2(x + if x > r.center().x { -6.0 } else { 6.0 }, r.top() + 6.0), align, &text, pal.screen, pal.trigger);
        }
        if theme::hantek_screen() {
            // hanging from the top line, as on the scope: the settings are right above it
            let top = r.top();
            p.add(Shape::convex_polygon(
                vec![pos2(x - 7.0, top), pos2(x + 7.0, top), pos2(x + 7.0, top + 6.0), pos2(x, top + 12.0), pos2(x - 7.0, top + 6.0)],
                pal.trigger,
                Stroke::NONE,
            ));
        } else {
            p.add(Shape::convex_polygon(vec![pos2(x - 6.0, r.top() - 9.0), pos2(x + 6.0, r.top() - 9.0), pos2(x, r.top() - 1.0)], pal.trigger, Stroke::NONE));
        }
    } else {
        // trigger point outside the zoomed window: an arrow on that side
        let (x, dir) = if g.t1 < at { (r.right() - 2.0, 1.0) } else { (r.left() + 2.0, -1.0) };
        p.add(Shape::convex_polygon(vec![pos2(x, r.top() - 5.0), pos2(x - 8.0 * dir, r.top() - 10.0), pos2(x - 8.0 * dir, r.top())], pal.trigger, Stroke::NONE));
    }
}

/// A time with its sign: "+250µs", "-1.2ms".
fn signed_time(t: f64) -> String {
    let s = si(t.abs(), "s");
    if t < 0.0 { format!("-{s}") } else { format!("+{s}") }
}

fn tags(p: &egui::Painter, outer: Rect, g: &Geom, t: &Tags) {
    let y = outer.top() + TOP / 2.0;
    let mut x = g.plot.left();
    let pal = theme::p();
    let (run_text, dot) = match t.running {
        _ if t.last => ("Last record", pal.faint),
        Some(true) if t.triggered => ("Triggered", pal.run),
        Some(true) => ("Not triggered", pal.warn),
        Some(false) => ("Stopped", pal.stop),
        None => ("No data", pal.faint),
    };
    x = widgets::status_chip(p, pos2(x, y), Align2::LEFT_CENTER, run_text, dot).right() + 6.0;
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

/// Samples in a record as the scope writes them: "4Kpt", "1.2Mpt", "600pt".
pub(super) fn points_label(n: usize) -> String {
    let short = |v: f64| {
        let s = format!("{v:.1}");
        s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
    };
    match n {
        0..1000 => format!("{n}pt"),
        1000..1_000_000 => format!("{}Kpt", short(n as f64 / 1e3)),
        _ => format!("{}Mpt", short(n as f64 / 1e6)),
    }
}

/// The DSO2D15's top line: the state box, then H (time/div, sample rate, points), D (where the
/// screen's centre is from the trigger point) and T (the trigger level in its source's colour).
/// HUSBB's own states (averaging, hold, mask...) follow in read-out boxes.
fn tags_hantek(p: &egui::Painter, outer: Rect, g: &Geom, t: &Tags, d: &Derived) {
    let pal = theme::p();
    let y = outer.top() + TOP / 2.0;
    let s = &d.frame.settings;
    let (state, fill) = match t.running {
        Some(false) => ("STOP", pal.stop),
        Some(true) if t.triggered => ("TD", pal.run),
        Some(true) if s.trigger_sweep == Sweep::Auto => ("AUTO", pal.run),
        Some(true) => ("WAIT", pal.warn),
        None => ("----", pal.faint),
    };
    let box_font = FontId::new(13.0, theme::semibold());
    let text_font = FontId::new(13.0, theme::medium());
    // the right end first, so the left items stop before they reach it
    let mut xr = g.plot.right();
    for (s, c) in t.right.iter().rev() {
        xr = line_boxes(p, pos2(xr, y), Align2::RIGHT_CENTER, &[(s.clone(), *c)]).left() - 6.0;
    }
    let text_w = |s: &str| p.layout_no_wrap(s.to_string(), text_font.clone(), pal.ink).size().x;
    let mut x = g.plot.left();
    let gl = p.layout_no_wrap(state.to_string(), box_font.clone(), Color32::BLACK);
    let sr = Rect::from_min_size(pos2(x, y - 10.0), vec2((gl.size().x + 18.0).max(58.0), 20.0));
    p.rect_filled(sr, theme::round(2), fill);
    p.galley(sr.center() - gl.size() / 2.0, gl, Color32::BLACK);
    x = sr.right() + 16.0;
    let delay = (d.time(0.0) + d.time(d.points().saturating_sub(1) as f64)) / 2.0;
    let delay = if delay.abs() < d.dt / 2.0 { "0.00s".to_string() } else { signed_time(delay).trim_start_matches('+').to_string() };
    let trig = d.trace(if s.trigger_source == 2 { Source::Ch2 } else { Source::Ch1 }).map(|tr| (d.trigger_level(), tr.source.color()));
    let mut groups: Vec<(&str, Vec<(String, Color32)>)> =
        vec![("H", vec![(si(s.timebase, "s"), pal.ink), (si(1.0 / d.dt, "Sa/s"), pal.ink), (points_label(d.points()), pal.ink)]), ("D", vec![(delay, pal.ink)])];
    if let Some((level, c)) = trig {
        groups.push(("T", vec![(level, c)]));
    }
    for (letter, items) in groups {
        let w = 28.0 + items.iter().map(|(s, _)| text_w(s) + 16.0).sum::<f32>();
        if x + w > xr {
            return;
        }
        let lr = Rect::from_min_size(pos2(x, y - 10.0), vec2(20.0, 20.0));
        p.rect_filled(lr, theme::round(2), pal.accent);
        p.text(lr.center(), Align2::CENTER_CENTER, letter, box_font.clone(), Color32::BLACK);
        x = lr.right() + 8.0;
        for (s, c) in items {
            p.text(pos2(x, y), Align2::LEFT_CENTER, &s, text_font.clone(), c);
            x += text_w(&s) + 16.0;
        }
        x += 6.0;
    }
    for (s, c) in &t.left {
        let w = p.layout_no_wrap(s.clone(), theme::mono(12.0), *c).size().x + 14.0;
        if x + w > xr {
            break;
        }
        x = line_boxes(p, pos2(x, y), Align2::LEFT_CENTER, &[(s.clone(), *c)]).right() + 6.0;
    }
}

/// The DSO2D15's channel boxes under the screen: the channel's number and coupling on the left,
/// its volts per division on the right, black on the channel's colour (an outline when hidden).
fn footer_hantek(p: &egui::Painter, r: Rect, plot: Rect, d: &Derived, show: [bool; 3]) {
    let s = &d.frame.settings;
    let pal = theme::p();
    let w = ((plot.width() - 18.0) / 4.0).clamp(120.0, 210.0);
    let mut x = plot.left();
    let big = FontId::new(17.0, theme::semibold());
    let small = FontId::new(11.5, theme::semibold());
    let value = FontId::new(14.0, theme::medium());
    for (src, name) in [(Source::Ch1, "1"), (Source::Ch2, "2"), (Source::Math, "M")] {
        let Some(t) = d.trace(src) else { continue };
        if x + w > r.right() {
            break;
        }
        let b = Rect::from_min_size(pos2(x, r.top() + 2.0), vec2(w, r.height() - 4.0));
        let c = src.color();
        let on = show[src.index()];
        let ink = if on { Color32::BLACK } else { c };
        if on {
            p.rect_filled(b, theme::round(2), c);
        } else {
            p.rect_stroke(b, theme::round(2), Stroke::new(1.0, c), StrokeKind::Inside);
        }
        let n = p.layout_no_wrap(name.to_string(), big.clone(), ink);
        let nw = n.size().x;
        p.galley(pos2(b.left() + 6.0, b.center().y - n.size().y / 2.0), n, ink);
        let sub = match src.channel() {
            Some(ch) => s.coupling[ch - 1].clone(),
            None => t.label.clone(),
        };
        p.text(pos2(b.left() + 8.0 + nw, b.center().y + 1.0), Align2::LEFT_CENTER, sub, small.clone(), ink);
        p.text(pos2(b.right() - 7.0, b.center().y), Align2::RIGHT_CENTER, si(t.vdiv, t.unit), value.clone(), ink);
        x = b.right() + 6.0;
    }
    let _ = pal;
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
        p.rect_filled(b, theme::round(4), c);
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
        let mut text = format!("{}/div", si(t.vdiv, t.unit));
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
        x = badge(p, x, "M", format!("{}  {}/div", t.label, si(t.vdiv, t.unit)), c);
    }
    let tb = format!("{}/div  {}  {}", si(s.timebase, "s"), si(1.0 / d.dt, "Sa/s"), points_label(d.points()));
    x = badge(p, x, "H", tb, theme::p().ink);
    let slope = match s.trigger_slope {
        Slope::Rising => "↑",
        Slope::Falling => "↓",
        Slope::Either => "↕",
    };
    let _ = badge(p, x, "T", format!("CH{} {slope} {}  {}", s.trigger_source, d.trigger_level(), s.trigger_sweep.label()), theme::p().trigger);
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
        p.rect(r, theme::round(3), color.gamma_multiply(0.18), Stroke::new(1.0, color), StrokeKind::Inside);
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

/// A decoded item picked in the table: a band over the screen, outlined in the decode lane.
fn highlight(p: &egui::Painter, g: &Geom, (a, b): (f64, f64), lane: bool) {
    if b < g.t0 || a > g.t1 {
        return;
    }
    let c = theme::p().decode;
    let (mut x0, mut x1) = (g.x(a).max(g.plot.left()), g.x(b).min(g.plot.right()));
    if x1 - x0 < 4.0 {
        let mid = (x0 + x1) / 2.0;
        (x0, x1) = (mid - 2.0, mid + 2.0);
    }
    let band = Rect::from_min_max(pos2(x0, g.plot.top()), pos2(x1, g.plot.bottom()));
    p.rect_filled(band, CornerRadius::ZERO, c.gamma_multiply(0.14));
    for x in [x0, x1] {
        p.line_segment([pos2(x, g.plot.top()), pos2(x, g.plot.bottom())], Stroke::new(1.0, c.gamma_multiply(0.7)));
    }
    if lane {
        let r = Rect::from_min_max(pos2(x0, g.plot.bottom() - 22.0), pos2(x1, g.plot.bottom() - 2.0));
        p.rect_stroke(r, theme::round(3), Stroke::new(2.0, c), StrokeKind::Outside);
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
            // where each cursor stands and meets the traces
            let mut met: [(f32, Vec<(f32, Color32)>); 2] = Default::default();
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
                let level = |t: &TraceData| t.volts.get(idx as usize).filter(|v| v.is_finite()).map(|&v| g.y(t.y_div(v).clamp(-4.0, 4.0)));
                met[i] = (x, d.traces.iter().filter(|t| show[t.source.index()]).filter_map(|t| Some((level(t)?, t.source.color()))).collect());
            }
            // the letters at the top, or at the bottom where a trace runs along the top
            let hidden = |y: f32| met.iter().flat_map(|(_, marks)| marks).filter(|(m, _)| (m - y).abs() < 16.0).count();
            let below = hidden(r.bottom() - 8.0) < hidden(r.top() + 8.0);
            for ((x, marks), letter) in met.iter().zip(["A", "B"]) {
                let (at, align) = if below { (pos2(*x, r.bottom() - 1.0), Align2::CENTER_BOTTOM) } else { (pos2(*x, r.top() + 1.0), Align2::CENTER_TOP) };
                tag(p, at, align, letter, theme::p().screen, theme::p().cursor);
                for &(y, color) in marks {
                    if theme::hantek_screen() {
                        p.rect_stroke(Rect::from_center_size(pos2(*x, y), vec2(8.0, 8.0)), 0.0, Stroke::new(1.0, theme::p().ink), StrokeKind::Middle);
                    } else {
                        p.circle(pos2(*x, y), 3.5, color, Stroke::new(1.5, theme::p().screen));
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

/// Dims the screen outside the measured span, with a bracket at each end of it.
/// Where a measurement is taken: its levels, edges and spans over the traces, and a line on how
/// it is taken at the top left.
fn meas_marks(p: &egui::Painter, g: &Geom, d: &Derived, marks: &Marks, color: Color32) {
    let pal = theme::p();
    let r = g.plot;
    let y_of = |src: Source, v: f64| -> Option<f32> {
        let div = d.trace(src)?.y_div(v);
        (div.is_finite() && div.abs() <= 4.2).then(|| g.y(div))
    };
    let in_x = |t: f64| t >= g.t0 && t <= g.t1;
    // (anchor, align, text, filled with the colour)
    let mut labels: Vec<(Pos2, Align2, String, bool)> = Vec::new();
    for m in &marks.marks {
        match m {
            Mark::Time { t, label } if in_x(*t) => {
                let x = g.x(*t);
                p.extend(Shape::dashed_line(&[pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, color.gamma_multiply(0.6)), 4.0, 3.0));
                if let Some(l) = label {
                    labels.push((pos2(x + 4.0, r.top() + 30.0), Align2::LEFT_TOP, l.clone(), true));
                }
            }
            Mark::Level { source, v, label } => {
                if let Some(y) = y_of(*source, *v) {
                    p.extend(Shape::dashed_line(&[pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0, color.gamma_multiply(0.9)), 6.0, 4.0));
                    labels.push((pos2(r.right() - 6.0, y - 3.0), Align2::RIGHT_BOTTOM, label.clone(), true));
                }
            }
            _ => {}
        }
    }
    let ink = Stroke::new(1.5, pal.ink);
    for m in &marks.marks {
        match m {
            Mark::Span { source, a, b, v, label } => {
                let Some(y) = y_of(*source, *v) else { continue };
                let (a, b) = (a.min(*b), a.max(*b));
                if b < g.t0 || a > g.t1 {
                    continue;
                }
                let (xa, xb) = (g.x(a).max(r.left()), g.x(b).min(r.right()));
                p.line_segment([pos2(xa, y), pos2(xb, y)], ink);
                if xb - xa > 16.0 {
                    for (x, t, dir) in [(xa, a, -1.0), (xb, b, 1.0)] {
                        if in_x(t) {
                            let base = x - dir * 7.0;
                            p.add(Shape::convex_polygon(vec![pos2(x, y), pos2(base, y - 3.5), pos2(base, y + 3.5)], pal.ink, Stroke::NONE));
                        }
                    }
                }
                labels.push((pos2((xa + xb) / 2.0, y - 5.0), Align2::CENTER_BOTTOM, label.clone(), false));
            }
            Mark::Line { source, a, b } => {
                if let (Some(ya), Some(yb)) = (y_of(*source, a.1), y_of(*source, b.1)) {
                    p.line_segment([pos2(g.x(a.0), ya), pos2(g.x(b.0), yb)], ink);
                }
            }
            _ => {}
        }
    }
    for m in &marks.marks {
        if let Mark::Point { source, t, v } = m
            && in_x(*t)
            && let Some(y) = y_of(*source, *v)
        {
            p.circle(pos2(g.x(*t), y), 3.5, pal.screen, Stroke::new(1.5, color));
        }
    }
    // the labels last, moved down past the ones already placed, kept on the screen
    let font = FontId::new(11.0, theme::mono_bold());
    let mut placed: Vec<Rect> = Vec::new();
    let note = (!marks.note.is_empty()).then(|| (r.left_top() + vec2(6.0, 6.0), Align2::LEFT_TOP, marks.note.clone(), false));
    for (pos, align, text, filled) in note.into_iter().chain(labels) {
        let (fg, bg) = if filled { (pal.screen, color) } else { (pal.ink, pal.overlay) };
        let galley = p.layout_no_wrap(text, font.clone(), fg);
        let mut rect = align.anchor_size(pos, galley.size() + vec2(12.0, 6.0));
        rect = rect.translate(vec2((r.left() + 2.0 - rect.left()).max(0.0) + (r.right() - 2.0 - rect.right()).min(0.0), (r.top() + 2.0 - rect.top()).max(0.0)));
        for _ in 0..8 {
            match placed.iter().find(|q| q.expand(1.0).intersects(rect)) {
                Some(q) => rect = rect.translate(vec2(0.0, q.bottom() + 2.0 - rect.top())),
                None => break,
            }
        }
        p.rect(
            rect,
            CornerRadius::same(if pal.pill { (rect.height() / 2.0) as u8 } else { 3 }),
            bg,
            if filled { Stroke::NONE } else { Stroke::new(1.0, pal.line_strong) },
            StrokeKind::Inside,
        );
        p.galley(rect.min + vec2(6.0, 3.0), galley, fg);
        placed.push(rect);
    }
}

fn gate_shade(p: &egui::Painter, g: &Geom, (a, b): (f64, f64)) {
    let pal = theme::p();
    let r = g.plot;
    let (xa, xb) = (g.x(a).clamp(r.left(), r.right()), g.x(b).clamp(r.left(), r.right()));
    let dim = pal.screen.gamma_multiply(0.6);
    if xa > r.left() {
        p.rect_filled(Rect::from_min_max(r.min, pos2(xa, r.bottom())), CornerRadius::ZERO, dim);
    }
    if xb < r.right() {
        p.rect_filled(Rect::from_min_max(pos2(xb, r.top()), r.max), CornerRadius::ZERO, dim);
    }
    let stroke = Stroke::new(1.5, pal.cursor.gamma_multiply(0.8));
    for (x, dir) in [(xa, 1.0), (xb, -1.0)] {
        if x > r.left() && x < r.right() {
            let top = r.top() + 1.0;
            p.line(vec![pos2(x + 6.0 * dir, top), pos2(x, top), pos2(x, top + 10.0)], stroke);
            let bottom = r.bottom() - 1.0;
            p.line(vec![pos2(x + 6.0 * dir, bottom), pos2(x, bottom), pos2(x, bottom - 10.0)], stroke);
        }
    }
}

/// Draws the markers. Double-click drops one on the nearest visible trace; right-click takes the
/// nearest one away and returns it with its place in the list.
fn markers(resp: &egui::Response, p: &egui::Painter, g: &Geom, d: &Derived, show: [bool; 3], list: &mut Vec<Marker>) -> Option<(usize, Marker)> {
    let pos_of = |m: &Marker| -> Option<Pos2> {
        let t = d.trace(m.source)?;
        let v = *t.volts.get(m.index)?;
        v.is_finite().then(|| pos2(g.x(d.time(m.index as f64)), g.y(t.y_div(v).clamp(-4.0, 4.0))))
    };
    let mut removed = None;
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
            removed = Some((i, list.remove(i)));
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
    removed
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
            lines.push((format!("{:<4} {}", t.source.display(), si(v, t.unit)), t.source.color()));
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
    // (the volts and the names along two sides)
    let side = (outer.height() - TOP - 46.0).min(outer.width() - 160.0).max(50.0);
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
            // round values of each channel, as many as there is room for
            let labels = |t: &TraceData| -> Vec<(f32, String)> {
                let scale = scope_scale(&[ScaleTrace { per_div: t.vdiv, offset: t.offset_div, span: None }], -4.0, 4.0);
                let texts = scope_labels(&scale, |_| t.unit);
                let every = if k < 18.0 {
                    4
                } else if k < 40.0 {
                    2
                } else {
                    1
                };
                let nth = |v: f64| (v / t.vdiv).round() as i64;
                scale.iter().zip(texts).filter(|((_, v, _), _)| nth(*v).rem_euclid(every) == 0).map(|((div, _, _), s)| (*div as f32 * k, s)).collect()
            };
            let font = theme::mono(11.0);
            let (cx, cy) = (theme::dim(theme::p().ch1, 0.75), theme::dim(theme::p().ch2, 0.75));
            for (at, s) in labels(a) {
                let x = plot.center().x + at;
                p.line_segment([pos2(x, plot.bottom()), pos2(x, plot.bottom() - 5.0)], Stroke::new(1.0, cx));
                p.text(pos2(x, plot.bottom() + 4.0), Align2::CENTER_TOP, s, font.clone(), cx);
            }
            let mut left = plot.left();
            for (at, s) in labels(b) {
                let y = plot.center().y - at;
                p.line_segment([pos2(plot.left(), y), pos2(plot.left() + 5.0, y)], Stroke::new(1.0, cy));
                left = left.min(p.text(pos2(plot.left() - 7.0, y), Align2::RIGHT_CENTER, s, font.clone(), cy).left());
            }
            // the channels on the axes, that of the left one reading upwards
            let name = |s: Source, t: &TraceData| format!("{}  {}/div", s.display(), si(t.vdiv, t.unit));
            p.text(pos2(plot.center().x, plot.bottom() + 21.0), Align2::CENTER_TOP, name(Source::Ch1, a), font.clone(), theme::p().ch1);
            let up = p.layout_no_wrap(name(Source::Ch2, b), font, theme::p().ch2);
            let size = up.size();
            let at = pos2(left - 8.0 - size.y, plot.center().y + size.x / 2.0);
            p.add(egui::epaint::TextShape::new(at, up, theme::p().ch2).with_angle(-std::f32::consts::FRAC_PI_2));
            if !readout.is_empty() {
                let anchor = if at.x - outer.left() > 200.0 {
                    (pos2(at.x - 12.0, plot.top()), Align2::RIGHT_TOP)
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
/// The screen with nothing on it: its background and graticule. Returns the whole area and the
/// graticule's rectangle.
pub fn paint_idle(ui: &mut egui::Ui) -> (Rect, Rect) {
    let (resp, p) = ui.allocate_painter(ui.available_size(), Sense::hover());
    let outer = resp.rect;
    p.rect_filled(outer, CornerRadius::ZERO, theme::p().screen);
    let plot = Rect::from_min_max(outer.min + vec2(LEFT, TOP), outer.max - vec2(RIGHT, BOTTOM_LABELS + FOOTER + 4.0));
    let g = Geom { plot, t0: -7.0, t1: 7.0 };
    graticule(&p, &g, 1.0);
    (outer, plot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_with_as_many_lines_as_there_is_room_for_fits() {
        let ctx = theme::without_a_window();
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 900.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            for boxes in [false, true] {
                let paint = if boxes { line_boxes } else { text_panel };
                let height = |n: usize| paint(ui.painter(), Pos2::ZERO, Align2::LEFT_TOP, &vec![("THD    48.3%".to_string(), Color32::WHITE); n]).height();
                for h in (40..600).step_by(7).map(|h| h as f32) {
                    let n = room_for(h, boxes);
                    assert!(height(n) <= h, "{n} lines in {h} px, boxes {boxes}: {}", height(n));
                    assert!(height(n + 2) > h, "room for more than {n} lines in {h} px, boxes {boxes}");
                }
            }
        });
        out.textures_delta.clear();
    }

    #[test]
    fn points_as_the_scope_writes_them() {
        assert_eq!(points_label(600), "600pt");
        assert_eq!(points_label(4000), "4Kpt");
        assert_eq!(points_label(3850), "3.9Kpt");
        assert_eq!(points_label(1_200_000), "1.2Mpt");
    }

    #[test]
    fn hantek_grid_is_one_line_per_division_from_the_centre() {
        let plot = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 400.0));
        // a record from -6.4 to +9.6 divisions of 2 µs: lines every 2 µs through its centre
        let g = Geom { plot, t0: -12.8e-6, t1: 19.2e-6 };
        let (step, anchor) = time_grid(&g, 2e-6, false, true);
        assert_eq!(step, 2e-6);
        assert!((anchor - 3.2e-6).abs() < 1e-12);
        // zoomed in: round steps again, from near the middle
        let (step, anchor) = time_grid(&g, 2e-6, true, true);
        assert_eq!(step, nice_step(32e-6, 14.0));
        assert!((anchor / step - (anchor / step).round()).abs() < 1e-9);
        // HUSBB's own screen: round steps from the trigger point
        assert_eq!(time_grid(&g, 2e-6, false, false).1, 0.0);
    }
}
