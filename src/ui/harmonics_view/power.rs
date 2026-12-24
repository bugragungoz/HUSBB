//! What each harmonic carries of the power, as bars: upwards what the load takes, downwards what
//! flows back; with the power as a whole beside them.

use super::*;
use husbb::power::OfOrder;

/// The colour of the power: that of the math trace, which is what comes of both channels.
fn color() -> Color32 {
    Source::Math.color()
}

/// The parts of the full height that the scale can go down to under zero.
const UNDER: [f64; 4] = [0.0, 0.25, 0.5, 1.0];

/// The full height for powers up to `most` and down to `least`, from the one it had, and the part
/// of it that is wanted under zero.
fn reach(most: f64, least: f64, was: f64) -> (f64, f64) {
    let full = full_height(most.max(-least), was);
    let under = -least / full;
    // (a trace of power that flows back needs no room of its own)
    let part = if under < 0.01 { 0.0 } else { UNDER.into_iter().find(|u| *u >= under * 1.05).unwrap_or(1.0) };
    (full, part)
}

/// The numbers on a scale that goes under zero: round ones from zero both ways.
fn ticks(scale: &Scale) -> Vec<f64> {
    if scale.lo >= 0.0 {
        return scale.ticks();
    }
    let up = Scale { lo: 0.0, hi: scale.hi, plot: Rect::from_min_max(scale.plot.min, pos2(scale.plot.right(), scale.y(0.0))) }.ticks();
    let step = up[1] - up[0];
    let down = (1..).map(|k| -f64::from(k) * step).take_while(|v| *v >= scale.lo * (1.0 + 1e-9));
    let mut all: Vec<f64> = down.collect();
    all.reverse();
    all.extend(up);
    all
}

/// The angle of an order where it means something.
fn angle_text(o: &OfOrder) -> String {
    if !o.clear {
        return "\u{2013}".into();
    }
    let whole = o.angle.round() as i32;
    format!("{}°", if whole == -180 { 180 } else { whole })
}

fn watts(v: f64) -> String {
    si_sig(v, "W", 3, false)
}

/// Why there is no power to show, and what helps.
fn missing(d: &Derived) -> (&'static str, &'static str) {
    let unit = |s: Source| d.trace(s).map(|t| t.unit);
    match (unit(Source::Ch1), unit(Source::Ch2)) {
        (Some("V"), Some("A")) | (Some("A"), Some("V")) => {
            ("Voltage and current do not repeat together", "Show a period and a half of them or more, or tell the fundamental (right-click)")
        }
        (Some(_), Some(_)) => ("Power needs a voltage and a current", "Tell HUSBB which channel measures a current: Scope tab, the channel's More, Measures"),
        _ => ("Power needs both channels", "Turn on the other one: a voltage on one of them, a current on the other"),
    }
}

pub(super) fn show(ui: &mut egui::Ui, d: &Derived, cfg: &mut FftCfg, st: &mut SpecView, with: &Extras, resp: &egui::Response, p: &egui::Painter) {
    let (t, outer) = (theme::p(), resp.rect);
    let full = Rect::from_min_max(outer.min + vec2(LEFT, TOP), outer.max - vec2(RIGHT, BOTTOM));
    let line = pos2(full.left(), outer.top() + TOP / 2.0);
    let Some((v, i, all)) = d.power_by_order() else {
        st.pointed = None;
        let (head, tip) = missing(d);
        p.text(full.center() - vec2(0.0, 12.0), Align2::CENTER_CENTER, head, FontId::new(14.0, theme::medium()), t.muted);
        p.text(full.center() + vec2(0.0, 12.0), Align2::CENTER_CENTER, tip, FontId::proportional(12.5), t.faint);
        spectrum_view::top_line(ui, p, line, &mut cfg.harmonics.on, with, "");
        return;
    };
    zoom_by_hand(ui, resp, cfg, st);
    st.kept = st.kept.filter(|k| *k <= cfg.harmonics.orders);
    let h = cfg.harmonics;
    let seen = &all[..all.len().min(h.orders)];

    let beside = full.width() - TABLE - RIGHT >= BESIDE_LIST;
    let plot = Rect::from_min_max(full.min, full.max - vec2(if beside { TABLE + RIGHT } else { 0.0 }, 0.0));
    let ends = seen.iter().fold((0.0, 0.0), |(lo, hi): (f64, f64), o| (lo.min(o.watts), hi.max(o.watts)));
    let (height, under) = reach(ends.1, ends.0, if st.full_of == Level::Watts { st.full } else { 0.0 });
    (st.full, st.full_of) = (height, Level::Watts);
    // looked at closely, what flows back may reach further down than the small rest goes up
    let hi = height * h.top;
    let under = if h.top < 1.0 && ends.0 < -0.01 * hi { (-ends.0 / hi).clamp(under, 1.0) } else { under };
    let scale = Scale { lo: -hi * under, hi, plot };
    let bars = Bars { plot, orders: h.orders, sources: 1, ppp: ui.ctx().pixels_per_point() };

    let pointer = resp.hover_pos().filter(|_| with.hover && !with.clean && !resp.context_menu_opened());
    let column = Rect::from_min_max(pos2(full.right() - TABLE, full.top()), pos2(full.right(), outer.bottom() - 6.0));
    let table = Table::of(d, all[0].watts, v.1.dc * i.1.dc);
    let rows = if beside { table.rows(column, seen) } else { Vec::new() };
    let pointed = pointer.and_then(|at| bars.order_at(at).or_else(|| rows.iter().find(|(r, _)| r.contains(at)).map(|(_, o)| o.order)));
    if resp.clicked()
        && let Some(k) = pointed
    {
        st.kept = (st.kept != Some(k)).then_some(k);
    }
    if st.pointed != pointed {
        ui.ctx().request_repaint();
    }
    st.pointed = pointed;

    let ticks = ticks(&scale);
    grid(p, &scale, &ticks, Level::Rms, "W");
    lit(p, &bars, [pointed, st.kept]);
    paint(p, &bars, &scale, seen);
    orders(p, &bars, pointed.or(st.kept), seen.len(), |_| false);
    if beside {
        table.paint(p, column, &rows, [pointed, st.kept]);
    } else {
        text_panel(p, plot.right_top() + vec2(-6.0, 6.0), Align2::RIGHT_TOP, &table.main.iter().take(3).map(|(n, v)| (format!("{n:<6} {v}"), t.ink)).collect::<Vec<_>>());
    }

    let info = format!("{}  {} \u{d7} {}", si(v.1.f0, "Hz"), v.0.display(), i.0.display());
    let info = if d.cfg.gate.is_some() { format!("{info} in the gate") } else { info };
    let x = spectrum_view::top_line(ui, p, line, &mut cfg.harmonics.on, with, &info);
    let notes = [
        (h.top != 1.0).then(|| ("double-click: the whole scale".to_string(), t.faint)),
        (d.spectra_averaged > 0).then(|| (format!("{} records", d.spectra_averaged), t.muted)),
    ];
    paint_notes(p, notes.into_iter().flatten(), line.y, x, full.right());

    if let (Some(k), Some(at)) = (pointed, pointer.filter(|at| bars.order_at(*at).is_some()))
        && let Some(o) = seen.get(k - 1)
    {
        let of = |(s, h): Of, unit: &str| (format!("{:<4} {:>7}", s.display(), si_sig(h.lines[k - 1].rms, unit, 3, false)), s.color());
        let share = if o.watts.abs() > 0.0 && all[0].watts.abs() > 0.0 { format!("  {}%", percent(100.0 * o.watts / all[0].watts, true)) } else { String::new() };
        let lines = vec![
            (format!("H{k}   {}", si(k as f64 * v.1.f0, "Hz")), t.ink),
            of(v, "V"),
            of(i, "A"),
            (format!("P    {:>7}{share}", watts(o.watts)), color()),
            (if o.clear { format!("\u{3c6}    {:>7}", angle_text(o)) } else { "lost in the noise".into() }, t.muted),
        ];
        beside_pointer(p, &bars, at, &lines);
    }
}

/// The bars, from zero up or down, with their values where there is room.
fn paint(p: &egui::Painter, bars: &Bars, scale: &Scale, seen: &[OfOrder]) {
    let (t, zero) = (theme::p(), scale.y(0.0));
    let font = theme::mono(10.0);
    let under = |v: f64| v < scale.lo * (1.0 + 1e-9);
    let mut labels: Vec<(f64, Rect, String)> = Vec::new();
    let mut taken: Vec<Rect> = Vec::new();
    p.line_segment([pos2(scale.plot.left(), zero), pos2(scale.plot.right(), zero)], Stroke::new(1.0, t.muted));
    for o in seen {
        let (l, r) = bars.bar(o.order, 0);
        let y = scale.y(o.watts);
        if (zero - y).abs() < 0.4 {
            continue;
        }
        let bar = if o.watts > 0.0 { Rect::from_x_y_ranges(l..=r, y.min(zero - 1.0)..=zero) } else { Rect::from_x_y_ranges(l..=r, zero..=y.max(zero + 1.0)) };
        // (what is lost in the noise is only just there)
        p.rect_filled(bar, CornerRadius::ZERO, if o.clear { color() } else { color().gamma_multiply(0.4) });
        taken.push(bar);
        let cut = scale.cuts(o.watts) || under(o.watts);
        if cut {
            let (y, w) = (if o.watts > 0.0 { bar.top() + 13.0 } else { bar.bottom() - 13.0 }, 2.5);
            let gap = vec![pos2(l - 1.0, y + 3.0), pos2(r + 1.0, y - 3.0), pos2(r + 1.0, y - 3.0 + w), pos2(l - 1.0, y + 3.0 + w)];
            p.add(Shape::convex_polygon(gap, t.screen, Stroke::NONE));
        }
        if !o.clear || (zero - y).abs() < 3.0 {
            continue;
        }
        let text = watts(o.watts);
        let size = p.layout_no_wrap(text.clone(), font.clone(), t.ink).size();
        let (middle, up) = ((l + r) / 2.0, o.watts > 0.0);
        let at = match (cut, up) {
            (false, true) => Align2::CENTER_BOTTOM.anchor_size(pos2(middle, y - 1.0), size),
            (false, false) => Align2::CENTER_TOP.anchor_size(pos2(middle, y + 1.0), size),
            (true, true) => Align2::LEFT_TOP.anchor_size(pos2(r + 3.0, scale.plot.top() + 2.0), size),
            (true, false) => Align2::LEFT_BOTTOM.anchor_size(pos2(r + 3.0, scale.plot.bottom() - 2.0), size),
        };
        let aside = (scale.plot.left() + 1.0 - at.left()).max(0.0) - (at.right() - scale.plot.right() + 1.0).max(0.0);
        labels.push((o.watts.abs(), at.translate(vec2(aside, 0.0)), text));
    }
    // the largest first
    labels.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, r, text) in labels {
        if scale.plot.contains_rect(r) && !taken.iter().any(|o| o.intersects(r.expand2(vec2(2.0, 0.0)))) {
            p.text(r.min, Align2::LEFT_TOP, text, font.clone(), t.ink);
            taken.push(r);
        }
    }
}

/// The power as a whole, and the harmonics that carry most of it.
struct Table {
    main: Vec<(&'static str, String)>,
    first: f64,
}

impl Table {
    fn of(d: &Derived, first: f64, dc: f64) -> Table {
        let mut main = Vec::new();
        if let Some(all) = d.power() {
            let ratio = |v: Option<f64>| v.map_or("--".to_string(), |v| format!("{v:.3}"));
            main.push(("P", watts(all.real)));
            main.push(("PF", ratio(all.factor())));
            main.push(("S", si_sig(all.apparent, "VA", 3, false)));
            main.push(("Q", si_sig(all.reactive, "var", 3, false)));
            main.push(("cos \u{3c6}", ratio(all.cos_phi)));
            // (what the mean values carry is in the power, but in none of the harmonics)
            if dc.abs() > 0.001 * all.apparent {
                main.push(("P of the DC", watts(dc)));
            }
        }
        Table { main, first }
    }

    fn head(&self, height: f32) -> usize {
        // (the whole list, or with little height the power and its factor)
        if height > 2.0 * PAD + 26.0 + ROW * 9.0 { self.main.len() } else { self.main.len().min(2) }
    }

    fn top(&self, column: Rect) -> f32 {
        column.top() + PAD + 26.0 + ROW * self.head(column.height()).saturating_sub(1) as f32 + 12.0 + ROW
    }

    fn rows(&self, column: Rect, seen: &[OfOrder]) -> Vec<(Rect, OfOrder)> {
        let top = self.top(column);
        let room = ((column.bottom() - PAD - top) / ROW).floor().max(0.0) as usize;
        let mut all: Vec<OfOrder> = seen.iter().copied().filter(|o| o.order == 1 || o.clear && o.watts.abs() >= 1e-4 * self.first.abs()).collect();
        all.sort_by(|a, b| (b.order == 1).cmp(&(a.order == 1)).then(b.watts.abs().total_cmp(&a.watts.abs())));
        all.truncate(room);
        all.sort_by_key(|o| o.order);
        all.into_iter().enumerate().map(|(i, o)| (Rect::from_min_size(pos2(column.left() + 4.0, top + i as f32 * ROW), vec2(column.width() - 8.0, ROW)), o)).collect()
    }

    fn paint(&self, p: &egui::Painter, column: Rect, rows: &[(Rect, OfOrder)], marked: [Option<usize>; 2]) {
        let t = theme::p();
        let head = self.head(column.height());
        let bottom = rows.last().map_or(self.top(column) - ROW - 6.0, |(r, _)| r.bottom()) + PAD - 2.0;
        table_panel(p, Rect::from_min_max(column.min, pos2(column.right(), bottom)));
        let (small, mono) = (FontId::new(11.0, theme::medium()), theme::mono(12.0));
        let (left, right) = (column.left() + PAD, column.right() - PAD);
        let mut y = column.top() + PAD - 2.0;
        for (k, (name, value)) in self.main.iter().take(head).enumerate() {
            if k == 0 {
                let r = p.text(pos2(left, y), Align2::LEFT_TOP, value, FontId::new(18.0, theme::mono_bold()), t.ink);
                p.text(pos2(r.right() + 8.0, r.bottom() - 3.0), Align2::LEFT_BOTTOM, "real power", small.clone(), t.muted);
                y += 26.0;
                continue;
            }
            p.text(pos2(left, y + 1.0), Align2::LEFT_TOP, *name, small.clone(), t.muted);
            p.text(pos2(right, y), Align2::RIGHT_TOP, value, mono.clone(), t.ink);
            y += ROW;
        }
        if rows.is_empty() {
            return;
        }
        y = self.top(column) - ROW - 6.0;
        p.line_segment([pos2(left, y), pos2(right, y)], Stroke::new(1.0, t.line_strong));
        y += 5.0;
        let thirds = [0.44, 0.75, 1.0].map(|f| left + (right - left) * f);
        p.text(pos2(left, y), Align2::LEFT_TOP, "n", small.clone(), t.muted);
        for (x, s) in thirds.into_iter().zip(["P", "% of H1", "\u{3c6}"]) {
            p.text(pos2(x, y), Align2::RIGHT_TOP, s, small.clone(), t.muted);
        }
        for (r, o) in rows {
            for (of, light) in marked.into_iter().zip([0.1, 0.14]) {
                if of == Some(o.order) {
                    p.rect_filled(*r, CornerRadius::same(3), t.ink.gamma_multiply(light));
                }
            }
            let y = r.top() + 1.0;
            p.text(pos2(left, y), Align2::LEFT_TOP, o.order.to_string(), mono.clone(), t.muted);
            let share = if self.first == 0.0 { "--".into() } else { percent(100.0 * o.watts / self.first, o.order > 1) };
            for (x, s) in thirds.into_iter().zip([watts(o.watts), share, angle_text(o)]) {
                p.text(pos2(x, y), Align2::RIGHT_TOP, s, mono.clone(), t.ink);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_goes_under_zero_only_for_power_that_flows_back() {
        assert_eq!(reach(9.3, 0.0, 0.0), (10.0, 0.0));
        assert_eq!(reach(9.3, -0.05, 0.0), (10.0, 0.0));
        assert_eq!(reach(9.3, -1.2, 0.0), (10.0, 0.25));
        assert_eq!(reach(9.3, -4.0, 0.0), (10.0, 0.5));
        // a generator: all of it flows back
        assert_eq!(reach(0.1, -9.3, 0.0), (10.0, 1.0));
        let of = |lo: f64, hi: f64| ticks(&Scale { lo, hi, plot: Rect::from_min_size(pos2(0.0, 0.0), vec2(500.0, 320.0)) });
        assert_eq!(of(-5.0, 10.0), [-4.0, -2.0, 0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        assert_eq!(of(0.0, 10.0).first(), Some(&0.0));
        for (lo, hi) in [(-0.25, 1.0), (-1.0, 2.0), (-5.0, 5.0), (-0.0125, 0.05)] {
            let t = of(lo, hi);
            assert!(t.contains(&0.0) && t[0] >= lo * 1.001 && (t[t.len() - 1] - hi).abs() < 1e-12, "{t:?}");
        }
    }
}
