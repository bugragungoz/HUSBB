//! Several figures on one page, as the panels (a), (b), ... of a figure in a report: each laid
//! out anew for the size it prints at, one title band above and one signature below them.

use super::*;

/// The figures of a page and how they stand on it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sheet {
    pub panels: Vec<Figure>,
    /// Side by side in a row: 1 or 2.
    pub cols: usize,
    /// Height of a panel in parts of its width.
    pub shape: f32,
    /// How wide the page prints, and how large the labels of the axes, in points.
    pub print_cm: f32,
    pub points: f32,
    /// The table and the scope's settings of each panel.
    pub tables: bool,
    pub info: bool,
    /// "(a) Title" below each panel, in place of the title above it.
    pub letters: bool,
    pub header: bool,
    pub footer: bool,
}

impl Default for Sheet {
    fn default() -> Self {
        Sheet { panels: Vec::new(), cols: 2, shape: 0.75, print_cm: 16.0, points: 7.0, tables: false, info: false, letters: true, header: true, footer: true }
    }
}

/// A panel's width on the canvas.
const PANEL_W: u32 = 1600;

/// The extension of a saved page.
pub const SHEET_EXT: &str = "husbbpage";

/// "(a)" for the first panel.
pub fn letter(i: usize) -> String {
    let c = (b'a' + (i % 26) as u8) as char;
    format!("({c})")
}

impl Sheet {
    /// The page as the text of a `.husbbpage` file, its figures whole.
    pub fn write(&self) -> Result<String, String> {
        as_ron(&Sheet { panels: self.panels.iter().map(slim).collect(), ..*self })
    }

    pub fn read(text: &str) -> Result<Sheet, String> {
        let s: Sheet = ron::from_str(text).map_err(|e| e.to_string())?;
        // (a file changed by hand may hold sizes that cannot be drawn)
        let within = |v: f32, lo: f32, hi: f32, usual: f32| if v.is_finite() { v.clamp(lo, hi) } else { usual };
        Ok(Sheet {
            panels: s.panels.into_iter().map(settled).collect(),
            shape: within(s.shape, 0.4, 1.2, 0.75),
            print_cm: within(s.print_cm, 6.0, 40.0, 16.0),
            points: within(s.points, 4.0, 14.0, 7.0),
            ..s
        })
    }

    pub fn cols(&self) -> usize {
        self.cols.clamp(1, 2).min(self.panels.len().max(1))
    }

    /// How large the axis labels print, in points: as asked for, as far as the text sizes go.
    pub fn printed_points(&self) -> f32 {
        self.page().points().0
    }

    fn page(&self) -> Page {
        let height = (PANEL_W as f32 * self.shape.clamp(0.4, 1.2)).round() as u32;
        Page { width: PANEL_W, height, text: 1.0, print_cm: self.print_cm / self.cols() as f32 }.with_points(self.points)
    }

    /// Panel `i` as it goes on the page.
    fn panel(&self, i: usize) -> Figure {
        let mut f = self.panels[i].clone();
        f.set_page(self.page());
        (f.header, f.footer, f.face) = (false, false, self.panels[0].face);
        f.show_info &= self.info;
        if !self.tables {
            f.table_place = Place::Off;
        }
        if self.letters {
            (f.title, f.subtitle) = (String::new(), String::new());
        }
        f
    }

    /// What stands below panel `i`.
    fn below(&self, i: usize) -> String {
        format!("{} {}", letter(i), self.panels[i].title.trim()).trim_end().to_string()
    }

    /// The page in `look`, every panel in the same.
    pub fn render(&self, look: &Look) -> Option<Scene> {
        let first = self.panels.first()?;
        let (cols, page) = (self.cols(), self.page());
        let (pw, ph) = (page.width as f32, page.height as f32);
        let w = pw * cols as f32;
        // canvas pixels per printed point
        let point = w / (self.print_cm.max(0.1) / 2.54 * 72.0);
        let size = (self.printed_points() * 1.2).max(7.0) * point;
        fonts::with_face(first.face, || {
            let mut p = Painter::new(look, 1.0);
            let mut y = 0.0;
            for (r, row) in (0..self.panels.len()).collect::<Vec<_>>().chunks(cols).enumerate() {
                // (one that is left over stands in the middle)
                let left = (w - pw * row.len() as f32) / 2.0;
                let mut under = 0.0f32;
                for (k, &i) in row.iter().enumerate() {
                    let x = left + pw * k as f32;
                    let drawn = render(&self.panel(i), look);
                    let middle = x + (drawn.frame.plot.x0 + drawn.frame.plot.x1) / 2.0;
                    p.out.extend(drawn.prims.into_iter().map(|q| q.shifted(x, y)));
                    if self.letters {
                        let (size, lines) = fit_text(&self.below(i), size, Font::Medium, 2.0 * (middle - x).min(x + pw - middle) - 0.04 * pw);
                        for (n, line) in lines.iter().enumerate() {
                            p.text([middle, y + ph + size * (0.9 + 1.25 * n as f32)], line.as_str(), size, Font::Medium, look.ink, Anchor::Middle);
                        }
                        under = under.max(size * (1.25 * lines.len() as f32 + 0.6));
                    }
                }
                y += ph + under;
                if r + 1 < self.panels.len().div_ceil(cols) {
                    y += 0.02 * pw;
                }
            }
            // (whole pixels: the last row would show through)
            let y = y.ceil();
            let source = if self.panels.iter().all(|f| f.source == first.source) { first.source.as_str() } else { "" };
            let bands = Bands::new(look, w, w / 1600.0, source, self.header, self.footer);
            let whole = Prim::Rect { r: Bx::new(0.0, 0.0, w, y), fill: Some(look.page), stroke: None, radius: 0.0 };
            Some(bands.around(std::iter::once(whole).chain(p.out).collect(), w, y))
        })
    }

    /// The captions of the panels, one after the other.
    pub fn caption(&self) -> String {
        let one = |(i, f): (usize, &Figure)| {
            let mut f = f.clone();
            if !self.tables {
                f.table_place = Place::Off;
            }
            format!("{} {}", letter(i), f.caption()).trim_end().to_string()
        };
        self.panels.iter().enumerate().map(one).collect::<Vec<_>>().join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(n: usize) -> Sheet {
        let x: Vec<f64> = (0..500).map(|k| k as f64 * 1e-5).collect();
        let y = x.iter().map(|t| (6283.0 * t).sin()).collect();
        let data = Arc::new(Samples { x, y });
        let panel = |i: usize| {
            let t = Trace { name: "CH1".into(), unit: "V".into(), data: data.clone(), ..Trace::default() };
            let mut f = Figure { title: format!("Step {i}"), style: Style::Plot, x_unit: "s".into(), traces: vec![t], source: "DSO2D15".into(), ..Figure::default() };
            f.fit();
            f
        };
        Sheet { panels: (0..n).map(panel).collect(), ..Sheet::default() }
    }

    fn texts(s: &Scene) -> Vec<(String, [f32; 2])> {
        s.prims.iter().filter_map(|p| if let Prim::Text(t) = p { Some((t.text.clone(), t.at)) } else { None }).collect()
    }

    #[test]
    fn panels_stand_side_by_side_with_their_letters() {
        assert!(sheet(0).render(&Look::light()).is_none());
        let s = sheet(3).render(&Look::light()).unwrap();
        let at = |what: &str| texts(&s).into_iter().find(|(t, _)| t == what).unwrap_or_else(|| panic!("no {what}")).1;
        let (a, b, c) = (at("(a) Step 0"), at("(b) Step 1"), at("(c) Step 2"));
        // under the middle of their plots, the one that is left over in the middle of the page
        assert!((800.0..1000.0).contains(&a[0]) && (b[0] - a[0] - 1600.0).abs() < 0.1 && (c[0] - a[0] - 800.0).abs() < 0.1, "{a:?} {b:?} {c:?}");
        assert!(a[1] == b[1] && c[1] > b[1] + 1200.0);
        assert_eq!(s.frame.canvas.w(), 3200.0);
        assert!(c[1] < s.frame.canvas.h());
        // one title band and one signature
        assert_eq!(texts(&s).iter().filter(|(t, _)| t == "HUSBB").count(), 1);
        // all of it is on the page
        assert!(texts(&s).iter().all(|(_, p)| p[0] >= 0.0 && p[0] <= 3200.0 && p[1] >= 0.0 && p[1] <= s.frame.canvas.h()));
    }

    #[test]
    fn labels_print_as_asked_whatever_the_number_of_columns() {
        for (cols, most) in [(1, 7.0), (2, 6.0)] {
            let s = Sheet { cols, points: most, ..sheet(2) };
            assert!((s.printed_points() - most).abs() < 0.05, "{cols}: {}", s.printed_points());
        }
    }

    #[test]
    fn a_saved_page_comes_back_as_it_was() {
        let mut s = Sheet { cols: 1, points: 6.5, tables: true, ..sheet(2) };
        s.panels[1].add_theory(None, &Look::light());
        let back = Sheet::read(&s.write().unwrap()).unwrap();
        assert_eq!((back.cols, back.points, back.tables, back.panels.len()), (1, 6.5, true, 2));
        assert_eq!(back.panels[0].traces[0].data.y, s.panels[0].traces[0].data.y);
        assert_eq!(back.render(&Look::light()).unwrap().prims, s.render(&Look::light()).unwrap().prims);
        assert!(Sheet::read("nonsense").is_err());
        assert_eq!(Sheet::read("(print_cm: inf, points: 900.0)").map(|s| (s.print_cm, s.points)), Ok((16.0, 14.0)));
    }

    #[test]
    fn the_caption_goes_through_the_panels() {
        assert_eq!(sheet(2).caption(), "(a) Step 0. CH1. (b) Step 1. CH1.");
    }
}
