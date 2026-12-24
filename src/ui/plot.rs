//! Interactive graph: draws a [`Chart`] in the window's style and handles the graph tools
//! (zoom box, pan, A/B markers, notes), the mouse wheel and the context menu.
//!
//! What is exported is the same chart with the view's ranges, markers and notes applied
//! ([`PlotView::apply`]).

use eframe::egui::epaint::TextShape;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Id, Key, PointerButton, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};

use husbb::chart::{self, Axis, Chart, Note, Rgb, Series, Style, VLine};

use super::icons::Icon;
use super::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tool {
    /// Read values under the pointer; drag pans.
    Pointer,
    /// Drag a box to zoom into it.
    Zoom,
    /// Click or drag to place markers A and B.
    Markers,
    /// Click to pin a note.
    Note,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::Pointer, Tool::Zoom, Tool::Markers, Tool::Note];

    pub fn icon(self) -> Icon {
        match self {
            Tool::Pointer => Icon::Pointer,
            Tool::Zoom => Icon::ZoomBox,
            Tool::Markers => Icon::Markers,
            Tool::Note => Icon::Note,
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Tool::Pointer => "Inspect (V): read values under the pointer, drag to pan",
            Tool::Zoom => "Zoom (Z): drag a box to zoom in; a thin box zooms one axis",
            Tool::Markers => "Markers (M): click or drag to place A and B; the table shows the values between them",
            Tool::Note => "Note (N): click to pin a note; click a note to edit it, clear its text to remove it",
        }
    }
}

const MARKER_RGB: [Rgb; 2] = [Rgb(0x8a, 0xb8, 0xe8), Rgb(0xf0, 0xb4, 0x6a)];

type Range = (f64, f64);

enum Drag {
    Pan { x: Range, y: Range, from: Pos2 },
    Box { from: Pos2, to: Pos2 },
    Marker(usize),
}

struct NoteEdit {
    /// The note being edited; None for a new one.
    index: Option<usize>,
    x: f64,
    y: f64,
    text: String,
    opened: bool,
}

#[derive(Default)]
pub struct PlotView {
    /// Visible ranges; None follows the data.
    pub x: Option<Range>,
    pub y: Option<Range>,
    undo: Vec<(Option<Range>, Option<Range>)>,
    pub markers: [Option<f64>; 2],
    pub notes: Vec<Note>,
    drag: Option<Drag>,
    edit: Option<NoteEdit>,
    /// The corner the legend is in: see [`legend`].
    corner: usize,
    /// Ranges drawn in the last frame.
    pub shown: (Range, Range),
}

impl PlotView {
    fn push(&mut self) {
        self.undo.push((self.x, self.y));
        if self.undo.len() > 64 {
            self.undo.remove(0);
        }
    }

    /// Back to following the data.
    pub fn fit(&mut self) {
        if self.x.is_some() || self.y.is_some() {
            self.push();
        }
        self.x = None;
        self.y = None;
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some((x, y)) => {
                self.x = x;
                self.y = y;
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Sets the x range (linked axes) without touching y.
    pub fn set_x(&mut self, x: Option<Range>) {
        if self.x != x {
            self.x = x;
        }
    }

    /// The x region statistics cover: between the markers, or the visible range.
    pub fn region(&self) -> Range {
        match self.markers {
            [Some(a), Some(b)] => (a.min(b), a.max(b)),
            _ => self.shown.0,
        }
    }

    /// The chart as on screen: visible ranges, markers and notes.
    pub fn apply(&self, c: &Chart) -> Chart {
        let mut c = c.clone();
        c.x.set(self.shown.0);
        c.y.set(self.shown.1);
        for (k, m) in self.markers.iter().enumerate() {
            if let Some(x) = m {
                c.vlines.push(VLine { x: *x, label: ["A", "B"][k].into(), color: MARKER_RGB[k], dashed: false });
            }
        }
        if let [Some(a), Some(b)] = self.markers {
            c.band = Some((a, b));
        }
        c.notes.extend(self.notes.iter().cloned());
        c
    }
}

pub struct Opts {
    pub tool: Tool,
    pub grid: bool,
    pub legend: bool,
    /// The largest part of the plot the legend may take; a larger one is left out.
    pub legend_part: f32,
    /// Dots on the samples.
    pub points: bool,
    /// Pointer readout (off for automated screenshots).
    pub hover: bool,
    /// Highlight the frame (the focused panel).
    pub focused: bool,
    /// Least room left of the plot, so that plots one above the other line up.
    pub left: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Export,
    ToFigure,
    CopyImage,
    SaveCsv,
    LogX,
    LogY,
}

pub struct Out {
    /// The plotting area.
    pub plot: Rect,
    pub hovered: bool,
    /// Pressed anywhere in the graph (makes it the focused panel).
    pub pressed: bool,
    pub x_changed: bool,
    pub action: Option<Action>,
    /// The room this plot needs at its left.
    pub left: f32,
}

/// A series colour on screen, as in an exported graph: the chart palette is made for dark grounds,
/// and on a light theme the light ones of it are darkened so that thin lines keep their contrast.
pub fn c32(c: Rgb) -> Color32 {
    let c = if theme::p().dark { c } else { c.on_light() };
    Color32::from_rgb(c.0, c.1, c.2)
}

/// Position along an axis in its own space (decades on a log axis).
fn space(log: bool, v: f64) -> f64 {
    if log { v.max(f64::MIN_POSITIVE).log10() } else { v }
}

fn unspace(log: bool, v: f64) -> f64 {
    if log { 10f64.powf(v) } else { v }
}

fn valid(r: Range, log: bool) -> bool {
    r.0.is_finite() && r.1.is_finite() && r.1 > r.0 && (!log || r.0 > 0.0) && (r.1 - r.0) > 1e-18 * r.0.abs().max(r.1.abs()).max(1e-300)
}

/// Zooms `r` by `k` (< 1 zooms in) around the point at fraction `f`.
fn zoom_range(r: Range, log: bool, f: f64, k: f64) -> Range {
    let (a, b) = (space(log, r.0), space(log, r.1));
    let c = a + f * (b - a);
    let out = (unspace(log, c - (c - a) * k), unspace(log, c + (b - c) * k));
    if valid(out, log) { out } else { r }
}

/// Shifts `r` by `df` of its span.
fn pan_range(r: Range, log: bool, df: f64) -> Range {
    let (a, b) = (space(log, r.0), space(log, r.1));
    let d = df * (b - a);
    (unspace(log, a + d), unspace(log, b + d))
}

/// The ticks of an axis as an exported graph has them: numbers alone, their unit in the title.
fn labelled(a: &Axis, target: f64) -> chart::AxisTicks {
    let mut t = chart::label_ticks(chart::ticks(a, target), a, !a.label.is_empty());
    t.major.iter_mut().for_each(|(_, s)| *s = s.replace('-', "\u{2212}"));
    t
}

pub fn show(ui: &mut Ui, outer: Rect, id: Id, chart: &Chart, view: &mut PlotView, opts: &Opts) -> Out {
    let mut out = Out { plot: Rect::NOTHING, hovered: false, pressed: false, x_changed: false, action: None, left: 0.0 };
    let p = ui.painter_at(outer);
    let log_x = chart.x.log;
    let log_y = chart.y.log;
    // ranges: the view's, or the data's
    if view.x.is_some_and(|r| !valid(r, log_x)) {
        view.x = None;
    }
    if view.y.is_some_and(|r| !valid(r, log_y)) {
        view.y = None;
    }
    let home_x = chart.x_home.filter(|r| valid(*r, log_x));
    let data_x = chart.auto_x().filter(|r| valid(*r, log_x));
    let auto_x = match (data_x, home_x) {
        (Some(a), Some(b)) => (a.0.min(b.0), a.1.max(b.1)),
        (a, b) => a.or(b).unwrap_or(if log_x { (1.0, 10.0) } else { (0.0, 1.0) }),
    };
    let xr = view.x.unwrap_or(auto_x);
    let empty_y = chart.y_home.filter(|r| valid(*r, log_y)).unwrap_or(if log_y { (1.0, 10.0) } else { (-1.0, 1.0) });
    // the data's y range over an x range; worked out again only when that changes
    let mut auto_y_at: Option<(Range, Option<Range>)> = None;
    let mut auto_y = |x: Range| match auto_y_at {
        Some((at, r)) if at == x => r,
        _ => auto_y_at.insert((x, chart.auto_y(x))).1,
    };
    let yr = view.y.or_else(|| auto_y(xr)).filter(|r| valid(*r, log_y)).unwrap_or(empty_y);
    let mut xa: Axis = chart.x.clone();
    xa.set(xr);
    let mut ya: Axis = chart.y.clone();
    ya.set(yr);

    // layout: tick labels left and below, axis titles outside them
    let mono = theme::mono(10.5);
    let y_target = ((outer.height() - 60.0) / 46.0).clamp(2.0, 10.0) as f64;
    let yt = labelled(&ya, y_target);
    let label_w = yt.major.iter().map(|(_, l)| p.layout_no_wrap(l.clone(), mono.clone(), theme::p().muted).size().x).fold(0.0, f32::max);
    out.left = label_w + 30.0;
    let left = out.left.max(opts.left);
    let plot = Rect::from_min_max(pos2(outer.left() + left, outer.top() + 8.0), pos2(outer.right() - 12.0, outer.bottom() - 38.0));
    out.plot = plot;
    if plot.width() < 40.0 || plot.height() < 30.0 {
        return out;
    }
    let to_x = |x: f64| (plot.left() as f64 + xa.frac(x) * plot.width() as f64).clamp(-1e6, 1e6) as f32;
    let to_y = |y: f64| (plot.bottom() as f64 - ya.frac(y) * plot.height() as f64).clamp(-1e6, 1e6) as f32;
    let from_x = |px: f32| xa.value(((px - plot.left()) / plot.width()) as f64);
    let from_y = |py: f32| ya.value(((plot.bottom() - py) / plot.height()) as f64);

    // --- input ---------------------------------------------------------------------------
    let resp = ui.interact(plot, id, Sense::click_and_drag());
    out.hovered = resp.hovered();
    let pointer = resp.hover_pos().filter(|q| plot.contains(*q));
    let before_x = view.x;
    if resp.is_pointer_button_down_on() || resp.secondary_clicked() {
        out.pressed = true;
    }
    let near_marker = |q: Pos2, view: &PlotView| -> Option<usize> {
        (0..2).filter_map(|k| view.markers[k].map(|x| (k, (to_x(x) - q.x).abs()))).filter(|(_, d)| *d < 6.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k)
    };
    // mouse wheel: x; with Shift: y; with Ctrl: both
    if let Some(q) = pointer
        && view.drag.is_none()
    {
        let w = super::widgets::wheel(ui);
        if w != 0.0 {
            let (shift, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
            let k = (-(w as f64) / 400.0).exp();
            let fx = ((q.x - plot.left()) / plot.width()) as f64;
            let fy = ((plot.bottom() - q.y) / plot.height()) as f64;
            if !shift || ctrl {
                view.x = Some(zoom_range(xr, log_x, fx, k));
            }
            if shift || ctrl {
                view.y = Some(zoom_range(yr, log_y, fy, k));
            }
        }
    }
    // drags
    if resp.drag_started() {
        let from = ui.input(|i| i.pointer.press_origin()).unwrap_or_default();
        let middle = resp.drag_started_by(PointerButton::Middle) || resp.drag_started_by(PointerButton::Secondary);
        view.drag = if middle {
            Some(Drag::Pan { x: xr, y: yr, from })
        } else if let Some(k) = near_marker(from, view) {
            Some(Drag::Marker(k))
        } else {
            match opts.tool {
                Tool::Pointer | Tool::Note => Some(Drag::Pan { x: xr, y: yr, from }),
                Tool::Zoom => Some(Drag::Box { from, to: from }),
                Tool::Markers => {
                    let k = place_marker(view, from_x(from.x));
                    Some(Drag::Marker(k))
                }
            }
        };
        if matches!(view.drag, Some(Drag::Pan { .. }) | Some(Drag::Box { .. })) {
            view.push();
        }
    }
    let cur = resp.interact_pointer_pos();
    match (&view.drag, cur) {
        (Some(Drag::Pan { x, y, from }), Some(q)) => {
            let (x, y, from) = (*x, *y, *from);
            let dx = -((q.x - from.x) / plot.width()) as f64;
            let dy = ((q.y - from.y) / plot.height()) as f64;
            view.x = Some(pan_range(x, log_x, dx));
            view.y = Some(pan_range(y, log_y, dy));
        }
        (Some(Drag::Marker(k)), Some(q)) => {
            let k = *k;
            view.markers[k] = Some(from_x(q.x.clamp(plot.left(), plot.right())));
        }
        (Some(Drag::Box { .. }), Some(q)) => {
            if let Some(Drag::Box { to, .. }) = &mut view.drag {
                *to = q;
            }
        }
        _ => {}
    }
    // a press and release within one frame may never report the end of the drag
    if resp.drag_stopped() || (view.drag.is_some() && !resp.dragged()) {
        if let Some(Drag::Box { from, to }) = view.drag {
            let b = Rect::from_two_pos(from, to).intersect(plot);
            // a thin box zooms one axis only
            if b.width() > 6.0 {
                view.x = Some((from_x(b.left()), from_x(b.right())));
            }
            if b.height() > 6.0 {
                view.y = Some((from_y(b.bottom()), from_y(b.top())));
            }
            if b.width() <= 6.0 && b.height() <= 6.0 {
                view.undo();
            }
        }
        view.drag = None;
    }
    // double-click fits, except where clicks place things (two quick marker clicks are A and B)
    if resp.double_clicked() && matches!(opts.tool, Tool::Pointer | Tool::Zoom) {
        view.fit();
    } else if resp.clicked()
        && let Some(q) = cur
    {
        match opts.tool {
            Tool::Markers => {
                place_marker(view, from_x(q.x));
            }
            Tool::Note => {
                let hit = view.notes.iter().position(|n| note_rect(&p, pos2(to_x(n.x), to_y(n.y)), &n.text).contains(q));
                view.edit = Some(match hit {
                    Some(i) => NoteEdit { index: Some(i), x: view.notes[i].x, y: view.notes[i].y, text: view.notes[i].text.clone(), opened: false },
                    None => NoteEdit { index: None, x: from_x(q.x), y: from_y(q.y), text: String::new(), opened: false },
                });
            }
            _ => {}
        }
    }
    resp.context_menu(|ui| {
        ui.set_min_width(190.0);
        if ui.button("Fit to data").clicked() {
            view.fit();
            ui.close();
        }
        if view.can_undo() && ui.button("Undo zoom").clicked() {
            view.undo();
            ui.close();
        }
        if view.y.is_some() && ui.button("Fit vertically").clicked() {
            view.push();
            view.y = None;
            ui.close();
        }
        ui.separator();
        let (mut lx, mut ly) = (chart.x.log, chart.y.log);
        if ui.checkbox(&mut lx, "Logarithmic x").clicked() {
            out.action = Some(Action::LogX);
            ui.close();
        }
        if ui.checkbox(&mut ly, "Logarithmic y").clicked() {
            out.action = Some(Action::LogY);
            ui.close();
        }
        let marked = view.markers.iter().any(Option::is_some);
        if marked || !view.notes.is_empty() {
            ui.separator();
        }
        if marked && ui.button("Clear markers").clicked() {
            view.markers = [None, None];
            ui.close();
        }
        if !view.notes.is_empty() && ui.button("Clear notes").clicked() {
            view.notes.clear();
            ui.close();
        }
        ui.separator();
        if ui.button("Send to figure").on_hover_text("A figure for a report: add a title, notes, arrows, cursors and dots, then export PNG, SVG or PDF").clicked() {
            out.action = Some(Action::ToFigure);
            ui.close();
        }
        if ui.button("Export this graph...").clicked() {
            out.action = Some(Action::Export);
            ui.close();
        }
        if ui.button("Copy as an image").clicked() {
            out.action = Some(Action::CopyImage);
            ui.close();
        }
        if ui.button("Save visible data as CSV...").clicked() {
            out.action = Some(Action::SaveCsv);
            ui.close();
        }
    });
    out.x_changed = view.x != before_x;
    // the ranges may have changed: draw with the new ones
    let xr = view.x.unwrap_or(auto_x);
    let yr = view.y.or_else(|| auto_y(xr)).filter(|r| valid(*r, log_y)).unwrap_or(yr);
    xa.set(xr);
    ya.set(yr);
    view.shown = (xr, yr);
    let to_x = |x: f64| (plot.left() as f64 + xa.frac(x) * plot.width() as f64).clamp(-1e6, 1e6) as f32;
    let to_y = |y: f64| (plot.bottom() as f64 - ya.frac(y) * plot.height() as f64).clamp(-1e6, 1e6) as f32;
    let yt = labelled(&ya, y_target);
    let xt = labelled(&xa, (plot.width() / 96.0).clamp(2.0, 14.0) as f64);

    // --- drawing -------------------------------------------------------------------------
    p.rect_filled(plot, CornerRadius::ZERO, theme::p().screen);
    let clip = p.with_clip_rect(plot);
    if opts.grid {
        let minor = Stroke::new(1.0, theme::dim(theme::p().grid, 0.6));
        for &v in &xt.minor {
            let x = to_x(v).round() + 0.5;
            clip.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], minor);
        }
        for &v in &yt.minor {
            let y = to_y(v).round() + 0.5;
            clip.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], minor);
        }
        let major = Stroke::new(1.0, theme::p().grid);
        for &(v, _) in &xt.major {
            let x = to_x(v).round() + 0.5;
            clip.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], if v == 0.0 && !log_x { Stroke::new(1.0, theme::p().grid_axis) } else { major });
        }
        for &(v, _) in &yt.major {
            let y = to_y(v).round() + 0.5;
            clip.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], if v == 0.0 && !log_y { Stroke::new(1.0, theme::p().grid_axis) } else { major });
        }
    }
    // band between the markers
    if let [Some(a), Some(b)] = view.markers {
        let (x0, x1) = (to_x(a.min(b)), to_x(a.max(b)));
        clip.rect_filled(Rect::from_x_y_ranges(x0..=x1, plot.y_range()), CornerRadius::ZERO, theme::p().info.gamma_multiply(0.07));
    }
    for s in &chart.series {
        draw_series(&clip, s, &xa, &ya, plot, opts.points, &to_x, &to_y);
    }
    draw_lines(&clip, plot, chart, (&xa, &ya), &to_x, &to_y);
    // markers
    for k in 0..2 {
        if let Some(x) = view.markers[k] {
            let px = to_x(x);
            if px >= plot.left() - 1.0 && px <= plot.right() + 1.0 {
                let col = theme::p().markers[k];
                clip.line_segment([pos2(px, plot.top()), pos2(px, plot.bottom())], Stroke::new(1.2, col));
                let tag = Rect::from_min_size(pos2(px - 7.0, plot.top()), vec2(14.0, 15.0));
                p.rect_filled(tag, CornerRadius::same(2), col);
                p.text(tag.center(), Align2::CENTER_CENTER, ["A", "B"][k], FontId::new(10.5, theme::semibold()), theme::p().screen);
            }
        }
    }
    // notes
    for n in &view.notes {
        draw_note(&clip, pos2(to_x(n.x), to_y(n.y)), &n.text);
    }
    // zoom box
    if let Some(Drag::Box { from, to }) = view.drag {
        let b = Rect::from_two_pos(from, to).intersect(plot);
        p.rect(b, CornerRadius::ZERO, theme::p().info.gamma_multiply(0.08), Stroke::new(1.0, theme::p().info), StrokeKind::Inside);
    }
    p.rect_stroke(plot, CornerRadius::ZERO, Stroke::new(1.0, if opts.focused { theme::dim(theme::p().info, 0.7) } else { theme::p().border }), StrokeKind::Outside);

    if !chart.has_data() {
        p.text(plot.center(), Align2::CENTER_CENTER, &chart.empty, FontId::proportional(13.0), theme::p().muted);
    }

    // axes
    let (x_title, y_title) = (chart::axis_title(&xa.label, &xt.unit), chart::axis_title(&ya.label, &yt.unit));
    for (v, label) in yt.major {
        let y = to_y(v);
        if y >= plot.top() - 1.0 && y <= plot.bottom() + 1.0 {
            p.text(pos2(plot.left() - 6.0, y), Align2::RIGHT_CENTER, label, mono.clone(), theme::p().muted);
        }
    }
    let mut last_right = f32::NEG_INFINITY;
    for (v, label) in xt.major {
        let g = p.layout_no_wrap(label, mono.clone(), theme::p().muted);
        // centred under its line, or moved in at an end of the graph
        let half = g.size().x / 2.0;
        let x = to_x(v).min(outer.right() - half).max(outer.left() + half);
        let r = Rect::from_center_size(pos2(x, plot.bottom() + 11.0), g.size());
        if r.left() > last_right + 6.0 {
            last_right = r.right();
            p.galley(r.min, g, theme::p().muted);
        }
    }
    let title_font = FontId::new(11.0, theme::medium());
    p.text(pos2(plot.center().x, outer.bottom() - 8.0), Align2::CENTER_BOTTOM, x_title, title_font.clone(), theme::p().muted);
    let g = p.layout_no_wrap(y_title, title_font, theme::p().muted);
    let gw = g.size().x;
    p.add(Shape::Text(TextShape::new(pos2(outer.left() + 2.0, plot.center().y + gw / 2.0), g, theme::p().muted).with_angle(-std::f32::consts::FRAC_PI_2)));

    if opts.legend {
        legend(&p, plot, chart, (&xa, &ya), &mut view.corner, opts.legend_part);
    }

    // pointer readout
    if opts.hover
        && view.drag.is_none()
        && let Some(q) = pointer
    {
        readout(&p, plot, q, chart, &xa, &ya, &to_x, &to_y);
    }

    // note editor
    if let Some(edit) = &mut view.edit {
        let at = pos2(to_x(edit.x), to_y(edit.y));
        clip.circle_filled(at, 3.0, theme::p().ink);
        let mut done = None;
        egui::Area::new(id.with("note_edit")).order(egui::Order::Foreground).fixed_pos(at + vec2(10.0, -36.0)).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut edit.text).hint_text("Note - Enter to pin").desired_width(200.0));
                if !edit.opened {
                    r.request_focus();
                    edit.opened = true;
                }
                if r.lost_focus() {
                    done = Some(!ui.input(|i| i.key_pressed(Key::Escape)));
                }
            });
        });
        if let Some(keep) = done {
            let e = view.edit.take().expect("note being edited");
            let text = e.text.trim().to_string();
            match (keep, e.index) {
                (true, Some(i)) if text.is_empty() => {
                    view.notes.remove(i);
                }
                (true, Some(i)) => view.notes[i].text = text,
                (true, None) if !text.is_empty() => view.notes.push(Note { x: e.x, y: e.y, text }),
                _ => {}
            }
        }
    }
    out
}

/// Places a marker at `x`: A first, then B, then whichever is nearer. Returns its index.
fn place_marker(view: &mut PlotView, x: f64) -> usize {
    let k = match view.markers {
        [None, _] => 0,
        [Some(_), None] => 1,
        [Some(a), Some(b)] => usize::from((x - b).abs() < (x - a).abs()),
    };
    view.markers[k] = Some(x);
    k
}

#[allow(clippy::too_many_arguments)]
fn draw_series(p: &egui::Painter, s: &Series, xa: &Axis, ya: &Axis, plot: Rect, points: bool, to_x: &dyn Fn(f64) -> f32, to_y: &dyn Fn(f64) -> f32) {
    let col = c32(s.color);
    match s.style {
        Style::Bars => {
            let w = if s.len() >= 2 { (s.xs[1] - s.xs[0]).abs() } else { 0.0 };
            let base = to_y(if ya.log { ya.min } else { 0f64.min(ya.max).max(ya.min) });
            for i in s.span(xa.min, xa.max) {
                let (x, y) = (s.xs[i], s.ys[i]);
                if !y.is_finite() || y == 0.0 {
                    continue;
                }
                let (x0, x1) = (to_x(x - w * 0.45), to_x(x + w * 0.45));
                let top = to_y(y).clamp(plot.top() - 2.0, plot.bottom() + 2.0);
                let r = Rect::from_x_y_ranges(x0.min(x1)..=x0.max(x1).max(x0.min(x1) + 1.0), top.min(base)..=top.max(base));
                p.rect_filled(r, CornerRadius::ZERO, col.gamma_multiply(0.45));
                p.line_segment([pos2(r.left(), top), pos2(r.right(), top)], Stroke::new(1.2, col));
            }
        }
        Style::Points => {
            for i in s.span(xa.min, xa.max).take(60_000) {
                let (x, y) = (s.xs[i], s.ys[i]);
                if x.is_finite() && y.is_finite() {
                    p.circle_filled(pos2(to_x(x), to_y(y)), 1.5, col);
                }
            }
        }
        Style::Line | Style::Step => {
            let pts = chart::decimate(s, xa, plot.width().max(1.0) as usize);
            let stroke = Stroke::new(1.3, col);
            let mut seg: Vec<Pos2> = Vec::new();
            let flush = |seg: &mut Vec<Pos2>| {
                if seg.len() >= 2 {
                    if s.dashed {
                        p.extend(Shape::dashed_line(&seg[..], stroke, 6.0, 4.0));
                    } else {
                        p.add(Shape::line(std::mem::take(seg), stroke));
                    }
                } else if seg.len() == 1 {
                    p.circle_filled(seg[0], 1.2, col);
                }
                seg.clear();
            };
            for &(x, y) in &pts {
                if !x.is_finite() || !y.is_finite() {
                    flush(&mut seg);
                    continue;
                }
                let q = pos2(to_x(x), to_y(y));
                if s.style == Style::Step
                    && let Some(last) = seg.last().copied()
                {
                    seg.push(pos2(q.x, last.y));
                }
                seg.push(q);
            }
            flush(&mut seg);
            if points && pts.len() < 4000 {
                for &(x, y) in &pts {
                    if x.is_finite() && y.is_finite() {
                        p.circle_filled(pos2(to_x(x), to_y(y)), 1.8, col);
                    }
                }
            }
        }
    }
}

/// The chart's own lines (a mean, a corner frequency) with their labels, and the arrows between
/// two heights.
fn draw_lines(p: &egui::Painter, plot: Rect, chart: &Chart, (xa, ya): (&Axis, &Axis), to_x: &dyn Fn(f64) -> f32, to_y: &dyn Fn(f64) -> f32) {
    let within = |x: f64| (0.0..=1.0).contains(&xa.frac(x));
    let ground = theme::p().screen.gamma_multiply(0.92);
    let label = |text: &str, col: Color32| p.layout_no_wrap(text.to_string(), theme::mono(11.0), col);
    let boxed = |at: Pos2, g: std::sync::Arc<egui::Galley>, col: Color32| {
        p.rect_filled(Rect::from_min_size(at, g.size() + vec2(6.0, 2.0)), CornerRadius::same(2), ground);
        p.galley(at + vec2(3.0, 1.0), g, col);
    };
    let shown: Vec<(&VLine, f32)> = chart.vlines.iter().filter(|v| within(v.x)).map(|v| (v, to_x(v.x))).collect();
    for (v, x) in &shown {
        let ends = [pos2(*x, plot.top()), pos2(*x, plot.bottom())];
        let stroke = Stroke::new(1.0, c32(v.color));
        if v.dashed {
            p.extend(Shape::dashed_line(&ends, stroke, 5.0, 4.0));
        } else {
            p.line_segment(ends, stroke);
        }
    }
    let labels: Vec<_> = shown.iter().map(|(v, _)| (!v.label.is_empty()).then(|| label(&v.label, c32(v.color)))).collect();
    let lines: Vec<(f64, f64)> = shown.iter().zip(&labels).map(|((_, x), g)| (*x as f64, g.as_ref().map_or(0.0, |g| g.size().x as f64 + 6.0))).collect();
    let spots = chart::line_labels(&lines, (plot.left() as f64, plot.right() as f64), 2.0);
    for ((g, (v, _)), (x, row)) in labels.into_iter().zip(&shown).zip(spots) {
        if let Some(g) = g {
            let h = g.size().y + 4.0;
            boxed(pos2(x as f32, plot.top() + 3.0 + h * row as f32), g, c32(v.color));
        }
    }
    for a in chart.spans.iter().filter(|a| within(a.x)) {
        let (x, col) = (to_x(a.x), c32(a.color));
        let (y0, y1) = (to_y(a.from).min(to_y(a.to)), to_y(a.from).max(to_y(a.to)));
        p.line_segment([pos2(x, y0), pos2(x, y1)], Stroke::new(2.0, col));
        if y1 - y0 > 16.0 {
            for (y, d) in [(y0, 8.0), (y1, -8.0)] {
                p.add(Shape::convex_polygon(vec![pos2(x, y), pos2(x - 3.6, y + d), pos2(x + 3.6, y + d)], col, Stroke::NONE));
            }
        }
        let g = label(&a.label, col);
        let size = g.size() + vec2(6.0, 2.0);
        let top = ((y0 + y1 - size.y) / 2.0).clamp(plot.top() + 2.0, (plot.bottom() - size.y - 2.0).max(plot.top() + 2.0));
        // beside the arrow, where no trace is
        let value = |px: f32| xa.value(((px - plot.left()) / plot.width()) as f64);
        let level = |py: f32| ya.value(((plot.bottom() - py) / plot.height()) as f64);
        let fits = |l: f32| l >= plot.left() && l + size.x <= plot.right();
        let free = |l: f32| fits(l) && chart.hits((value(l - 3.0), value(l + size.x + 3.0)), (level(top + size.y + 3.0), level(top - 3.0))) == 0;
        let sides = [x + 7.0, x - 7.0 - size.x];
        let left = sides.into_iter().find(|l| free(*l)).or(sides.into_iter().find(|l| fits(*l))).unwrap_or(sides[0]);
        boxed(pos2(left, top), g, col);
    }
}

fn note_rect(p: &egui::Painter, at: Pos2, text: &str) -> Rect {
    let g = p.layout_no_wrap(text.to_string(), FontId::proportional(11.5), theme::p().ink);
    Rect::from_min_size(at + vec2(10.0, -30.0), g.size() + vec2(12.0, 6.0))
}

fn draw_note(p: &egui::Painter, at: Pos2, text: &str) {
    let r = note_rect(p, at, text);
    p.line_segment([at, pos2(r.left(), r.bottom())], Stroke::new(1.0, theme::p().muted));
    p.circle_filled(at, 3.0, theme::p().ink);
    p.rect(r, CornerRadius::same(2), theme::p().overlay, Stroke::new(1.0, theme::p().border), StrokeKind::Inside);
    p.text(r.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, text, FontId::proportional(11.5), theme::p().ink);
}

/// The names of the traces in the `corner` of the plot (top right, top left, bottom right, bottom
/// left) where they hide the least of them. They change it only for one that is clearly better,
/// so that a live signal does not send them to and fro.
fn legend(p: &egui::Painter, plot: Rect, chart: &Chart, (xa, ya): (&Axis, &Axis), corner: &mut usize, part: f32) {
    let named: Vec<&Series> = chart.series.iter().filter(|s| !s.name.is_empty()).collect();
    if named.is_empty() {
        return;
    }
    let font = FontId::proportional(11.5);
    let w = named.iter().map(|s| p.layout_no_wrap(s.name.clone(), font.clone(), theme::p().ink).size().x).fold(0.0, f32::max) + 38.0;
    let h = 8.0 + 17.0 * named.len() as f32;
    if w * h > part * plot.area() {
        return;
    }
    let place = |k: usize| {
        let x = if k.is_multiple_of(2) { plot.right() - w - 8.0 } else { plot.left() + 8.0 };
        let y = if k < 2 { plot.top() + 8.0 } else { plot.bottom() - h - 8.0 };
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    };
    let hidden = |k: usize| {
        let r = place(k);
        let value = |px: f32| xa.value(((px - plot.left()) / plot.width()) as f64);
        let level = |py: f32| ya.value(((plot.bottom() - py) / plot.height()) as f64);
        chart.hits((value(r.left()), value(r.right())), (level(r.bottom()), level(r.top())))
    };
    let now = hidden(*corner);
    if now > 0
        && let Some((best, k)) = (0..4).map(|k| (hidden(k), k)).min()
        && best + 2 < now
    {
        *corner = k;
    }
    let r = place(*corner);
    p.rect(r, CornerRadius::same(2), theme::p().bg.gamma_multiply(0.92), Stroke::new(1.0, theme::p().border), StrokeKind::Inside);
    for (k, s) in named.iter().enumerate() {
        let y = r.top() + 12.5 + 17.0 * k as f32;
        let col = c32(s.color);
        let a = pos2(r.left() + 8.0, y);
        let b = pos2(r.left() + 24.0, y);
        if s.dashed {
            p.extend(Shape::dashed_line(&[a, b], Stroke::new(2.0, col), 4.0, 3.0));
        } else if s.style == Style::Bars {
            p.rect_filled(Rect::from_min_max(a - vec2(0.0, 4.0), b + vec2(0.0, 4.0)), CornerRadius::same(1), col.gamma_multiply(0.6));
        } else {
            p.line_segment([a, b], Stroke::new(2.0, col));
        }
        p.text(pos2(r.left() + 30.0, y), Align2::LEFT_CENTER, &s.name, font.clone(), theme::p().ink);
    }
}

#[allow(clippy::too_many_arguments)]
fn readout(p: &egui::Painter, plot: Rect, q: Pos2, c: &Chart, xa: &Axis, ya: &Axis, to_x: &dyn Fn(f64) -> f32, to_y: &dyn Fn(f64) -> f32) {
    let x = xa.value(((q.x - plot.left()) / plot.width()) as f64);
    let y = ya.value(((plot.bottom() - q.y) / plot.height()) as f64);
    let cross = Stroke::new(1.0, theme::p().grid_axis);
    p.line_segment([pos2(q.x, plot.top()), pos2(q.x, plot.bottom())], cross);
    p.line_segment([pos2(plot.left(), q.y), pos2(plot.right(), q.y)], cross);
    let mut rows: Vec<(String, Color32)> = Vec::new();
    let sorted = c.series.iter().all(|s| s.sorted);
    if sorted {
        rows.push((format!("{} {}", xa.label, chart::fmt_value(x, &xa.unit, 5)), theme::p().ink));
    }
    for s in &c.series {
        if s.sorted {
            if let Some(v) = s.value_at(x) {
                let at = pos2(q.x, to_y(v));
                if plot.contains(at) {
                    p.circle_filled(at, 3.0, c32(s.color));
                }
                rows.push((format!("{}  {}", s.name, chart::fmt_value(v, &s.unit, 5)), c32(s.color)));
            }
        } else {
            // XY: the sample nearest to the pointer, in pixels
            let mut best: Option<(usize, f32)> = None;
            for i in 0..s.len() {
                let d = pos2(to_x(s.xs[i]), to_y(s.ys[i])).distance(q);
                if d.is_finite() && best.is_none_or(|(_, b)| d < b) {
                    best = Some((i, d));
                }
            }
            if let Some((i, _)) = best.filter(|(_, d)| *d < 30.0) {
                let at = pos2(to_x(s.xs[i]), to_y(s.ys[i]));
                p.circle_stroke(at, 4.0, Stroke::new(1.5, c32(s.color)));
                rows.push((format!("{}  x {}  y {}", s.name, chart::fmt_value(s.xs[i], &xa.unit, 4), chart::fmt_value(s.ys[i], &s.unit, 4)), c32(s.color)));
            }
        }
    }
    if !sorted && rows.is_empty() {
        rows.push((format!("x {}  y {}", chart::fmt_value(x, &xa.unit, 4), chart::fmt_value(y, &ya.unit, 4)), theme::p().muted));
    }
    if rows.is_empty() {
        return;
    }
    let font = theme::mono(11.0);
    let galleys: Vec<_> = rows.iter().map(|(t, col)| p.layout_no_wrap(t.clone(), font.clone(), *col)).collect();
    let w = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max) + 16.0;
    let h = galleys.iter().map(|g| g.size().y + 2.0).sum::<f32>() + 10.0;
    let mut at = q + vec2(14.0, 14.0);
    if at.x + w > plot.right() {
        at.x = q.x - 14.0 - w;
    }
    if at.y + h > plot.bottom() {
        at.y = q.y - 14.0 - h;
    }
    let r = Rect::from_min_size(at, vec2(w, h));
    p.rect(r, CornerRadius::same(3), theme::p().bg.gamma_multiply(0.95), Stroke::new(1.0, theme::p().border), StrokeKind::Inside);
    let mut y0 = r.top() + 5.0;
    for (g, (_, col)) in galleys.into_iter().zip(&rows) {
        let gh = g.size().y;
        p.galley(pos2(r.left() + 8.0, y0), g, *col);
        y0 += gh + 2.0;
    }
}
