//! The settings of the open figure for new ones, and those of new figures for the open one: the
//! figures of a report look alike.

use super::*;

/// What figures of a kind have of their own among the settings of new figures, and which of those
/// say something about a figure.
struct Settable {
    style: bool,
    table: bool,
    /// Where its kind has the table: a frequency response in a corner the curves leave free, a
    /// trend, whose statistics are what it is for, under the plot.
    own_place: Option<Place>,
    stats: bool,
    info: bool,
    /// (A single trace has its name in the title or on the axis.)
    legend: bool,
    curves: bool,
    /// The data are a file's: the straight lines of a simulation stay straight.
    file: bool,
}

impl Settable {
    fn of(fig: &Figure) -> Settable {
        let from = &fig.made.from;
        let trend = graph_kind(fig) == Some(graph::Kind::Trend);
        let own_place = if trend { Some(Place::Below) } else { (*from == Origin::Bode).then_some(Place::BottomLeft) };
        Settable {
            style: *from == Origin::Screen || *from == Origin::File && fig.is_record(),
            table: !fig.table.is_empty(),
            own_place,
            stats: !trend && fig.table.iter().any(|r| !r.stats.is_empty()),
            info: !fig.info.is_empty(),
            legend: fig.visible().nth(1).is_some(),
            curves: !matches!(from, Origin::Spectrum | Origin::Harmonics | Origin::Power | Origin::Phasors | Origin::Bode),
            file: *from == Origin::File,
        }
    }

    /// The setting for curves is for trace `t`.
    fn curve(&self, t: &Trace) -> bool {
        self.curves && !t.is_calculated() && !t.has_bars() && !(self.file && t.curve == Curve::Lines)
    }
}

fn graph_kind(fig: &Figure) -> Option<graph::Kind> {
    if let Origin::Graph(settings) = &fig.made.from { graph::kind_of(settings) } else { None }
}

impl FigurePrefs {
    /// The page of a new figure of what `fig` shows.
    pub(super) fn page_of(&self, fig: &Figure) -> Page {
        let xy = matches!(fig.made.from, Origin::Xy | Origin::Phasors) || graph_kind(fig) == Some(graph::Kind::Xy) || fig.made.from == Origin::File && fig.is_xy();
        if xy { self.page_xy() } else { self.page() }
    }

    /// These settings as `fig` has them, for new figures like it.
    pub fn like(&self, fig: &Figure) -> FigurePrefs {
        let has = Settable::of(fig);
        let mut p = FigurePrefs {
            header: fig.header,
            footer: fig.footer,
            readout: fig.readout,
            grid: fig.grid,
            theme: fig.theme.clone(),
            mono: fig.mono,
            face: fig.face,
            units: fig.units,
            ..self.clone()
        };
        if fig.page() != self.page_of(fig) {
            p.set_page(fig.page());
        }
        if has.style {
            p.style = fig.style;
        }
        match has.own_place {
            _ if !has.table => {}
            Some(_) => p.table = fig.table_place != Place::Off,
            None => p.set_table_place(fig.table_place),
        }
        if has.stats {
            p.table_stats = fig.table_stats;
        }
        if has.info {
            p.info = fig.show_info;
        }
        if has.legend {
            p.legend = fig.legend;
        }
        // (when they are all drawn alike)
        let mut curves = fig.traces.iter().filter(|t| has.curve(t)).map(|t| (t.curve, if t.curve == Curve::Smooth { t.smooth } else { self.smooth }));
        if let Some(first) = curves.next().filter(|first| curves.all(|c| c == *first)) {
            (p.curve, p.smooth) = first;
        }
        p
    }

    /// Gives `fig` the settings of new figures.
    pub fn dress(&self, fig: &mut Figure) {
        let has = Settable::of(fig);
        let (place, stats, legend) = (fig.table_place, fig.table_stats, fig.legend);
        self.apply(fig);
        fig.set_page(self.page_of(fig));
        if has.style {
            fig.set_style(self.style);
        }
        match has.own_place {
            _ if !has.table => fig.table_place = place,
            Some(own) if self.table => fig.table_place = if place == Place::Off { own } else { place },
            _ => {}
        }
        if !has.stats {
            fig.table_stats = stats;
        }
        if !has.legend {
            fig.legend = legend;
        }
        for t in fig.traces.iter_mut().filter(|t| has.curve(t)) {
            t.curve = self.curve;
            if self.curve == Curve::Smooth {
                t.smooth = self.smooth.clamp(0.5, 60.0);
            }
        }
    }
}

const SAVE_TIP: &str = "New figures start with the settings of this one: its page, theme, ink, font, grid, table, legend and curves. The title band and the signature are those of every exported image.\nAlso in Settings > Images and figures";
const USE_TIP: &str = "This figure takes the settings new figures start with, so that the figures of a report look alike. Its words, notes and colours stay";
const SAME_TIP: &str = "This figure has the settings new figures start with";

/// `fig` has other settings than new figures start with.
pub(super) fn differs(fig: &Figure, prefs: &FigurePrefs) -> bool {
    prefs.like(fig) != *prefs
}

/// The settings of this figure for new ones, and theirs for this one.
pub(super) fn buttons(ui: &mut Ui, fig: &Figure, prefs: &FigurePrefs) -> Option<Act> {
    let mut act = None;
    ui.add_enabled_ui(differs(fig, prefs), |ui| {
        ui.horizontal(|ui| {
            for (label, tip, to_do) in [("Save as default", SAVE_TIP, Act::SaveDefaults), ("Use default", USE_TIP, Act::UseDefaults)] {
                if widgets::button(ui, None, label).on_hover_text(tip).on_disabled_hover_text(SAME_TIP).clicked() {
                    act = Some(to_do);
                }
            }
        });
    });
    act
}

pub(super) fn run(app: &mut HusbbApp, act: Act) {
    let Some(fig) = &app.figure.fig else { return };
    if act == Act::SaveDefaults {
        let like = app.prefs.figure.like(fig);
        let had = std::mem::replace(&mut app.prefs.figure, like);
        app.snack_back("New figures start with these settings", Back::NewFigures(Box::new(had)));
    } else {
        let prefs = app.prefs.figure.clone();
        app.figure.edit(None, |f| prefs.dress(f));
        app.snack_back("The figure has the settings of new figures", Back::Figure);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A figure of each kind as it is made with the settings `p`.
    fn figures(p: &FigurePrefs) -> Vec<Figure> {
        let trace = |role: Role, unit: &str| Trace {
            name: format!("{role:?}"),
            unit: unit.into(),
            role,
            data: Arc::new(Samples { x: (0..200).map(|i| 1.0 + i as f64).collect(), y: (0..200).map(|i| (i as f64 / 9.0).sin()).collect() }),
            ..Trace::default()
        };
        let row = |stats: usize| Row { name: "Vpp".into(), value: "2 V".into(), stats: vec!["2 V".into(); stats], ..Row::default() };
        let of = |unit: &str, traces: usize, stats: Option<usize>| {
            let mut f = Figure::default();
            p.apply(&mut f);
            (f.style, f.x_unit) = (Style::Plot, unit.into());
            f.traces = [trace(Role::Ch1, "V"), trace(Role::Ch2, "V")].into_iter().take(traces).collect();
            f.table = stats.map(row).into_iter().collect();
            f.info = vec![figure::Info { tag: "H".into(), text: "1 ms/div".into(), role: None }];
            f.fit();
            f
        };
        let graph = |kind: graph::Kind| Origin::Graph(ron::to_string(&graph::PanelCfg::of(kind)).unwrap());
        let mut all = Vec::new();
        for traces in [1, 2] {
            let mut screen = of("s", traces, Some(3));
            p.shape(&mut screen);
            screen.style = Style::Scope;
            screen.fit();
            screen.set_style(p.style);
            all.push(screen.made_from(Origin::Screen));
            all.push(of("Hz", traces, Some(0)).made_from(Origin::Spectrum));
            // of files: a simulation, a record of a scope, one channel against another
            let file = |unit: &str| Figure { info: Vec::new(), ..of(unit, traces, None) };
            let mut sim = file("s");
            sim.traces.iter_mut().for_each(|t| t.role = Role::Other(0));
            all.push(p.of_file(sim, "rc.txt".into(), true));
            all.push(p.of_file(Figure { style: Style::Scope, ..file("s") }, "record.csv".into(), false));
            let mut curve = file("V");
            curve.traces.iter_mut().for_each(|t| t.path = true);
            all.push(p.of_file(curve, "loop.csv".into(), false));
            // those with something of their own, whatever the settings say
            let mut bode = of("Hz", traces, Some(0));
            if p.table {
                bode.table_place = Place::BottomRight;
            }
            all.push(bode.made_from(Origin::Bode));
            let mut trend = of("s", traces, Some(3));
            p.shape(&mut trend);
            if p.table {
                (trend.table_place, trend.table_stats) = (Place::Below, true);
            }
            all.push(trend.made_from(graph(graph::Kind::Trend)));
        }
        for from in [Origin::Xy, graph(graph::Kind::Xy)] {
            let mut xy = of("V", 1, Some(0));
            p.shape(&mut xy);
            (xy.traces[0].path, xy.legend) = (true, Place::Off);
            xy.set_page(p.page_xy());
            all.push(xy.made_from(from));
        }
        all
    }

    fn mine() -> FigurePrefs {
        let mut p = FigurePrefs {
            style: Style::Plot,
            header: false,
            table_stats: false,
            info: false,
            legend: Place::Below,
            readout: Place::TopLeft,
            grid: Grid::Lines,
            theme: "paper".into(),
            face: Face::Serif,
            units: Units::Labels,
            curve: Curve::Smooth,
            smooth: 9.0,
            ..FigurePrefs::default()
        };
        p.set_table_place(Place::Below);
        p.set_page(PRESETS[1].page().with_points(8.0));
        p
    }

    #[test]
    fn a_new_figure_has_the_default_settings() {
        let off = FigurePrefs { table: false, legend: Place::Off, mono: true, curve: Curve::Sinc, ..FigurePrefs::default() };
        for p in [FigurePrefs::default(), mine(), off] {
            for fig in figures(&p) {
                assert_eq!(p.like(&fig), p, "{:?}", fig.made.from);
                assert!(!differs(&fig, &p));
            }
        }
        // settings from before there was a print width
        let old: FigurePrefs = ron::from_str("(width: 1600, height: 900, text: 1.0)").unwrap();
        assert!(figures(&old).iter().all(|f| !differs(f, &old)));
    }

    #[test]
    fn a_figure_takes_the_default_settings_and_gives_its_own() {
        let (plain, mine) = (FigurePrefs::default(), mine());
        for (from, to) in [(&plain, &mine), (&mine, &plain)] {
            for mut fig in figures(from) {
                let kind = fig.made.from.clone();
                // its settings for new figures: those are like it then
                assert!(differs(&fig, to), "{kind:?}");
                let like = to.like(&fig);
                assert!(!differs(&fig, &like), "{kind:?}");
                assert_eq!((like.scale, like.letters), (to.scale, to.letters));
                // and theirs for it: only its settings change
                (fig.title, fig.x_label) = ("RC low-pass".into(), "Time".into());
                fig.cursors.push(Cursor { at: 20.0, ..Cursor::default() });
                to.dress(&mut fig);
                assert!(!differs(&fig, to), "{kind:?}: {:?} {to:?}", to.like(&fig));
                assert_eq!((fig.title.as_str(), fig.x_label.as_str(), fig.cursors[0].at), ("RC low-pass", "Time", 20.0));
            }
        }
        // the straight lines of a file's traces stay, a single trace gets no legend, and the table
        // of a frequency response comes back to a corner
        let mut all = figures(&plain);
        all.iter_mut().for_each(|f| mine.dress(f));
        let of = |from: Origin| all.iter().find(|f| f.made.from == from).unwrap();
        assert_eq!(of(Origin::File).traces[0].curve, Curve::Lines);
        assert_eq!((of(Origin::Screen).traces[0].curve, of(Origin::Screen).style), (Curve::Smooth, Style::Plot));
        assert_eq!((of(Origin::Xy).legend, of(Origin::Xy).page()), (Place::Off, mine.page_xy()));
        let mut bode = of(Origin::Bode).clone();
        assert_eq!(bode.table_place, Place::BottomRight);
        bode.table_place = Place::Off;
        plain.dress(&mut bode);
        assert_eq!(bode.table_place, Place::BottomLeft);
    }
}
