//! New data in the open figure: what the scope has now, or a file's - its own, read again, or
//! another's. Its words, notes, names and looks stay (see [`Figure::renew`]).

use super::*;
use husbb::figure::Origin;

/// Where the new data of a figure are to come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fresh {
    /// From where the figure has its data: its file, read again, else what the scope has now.
    Again,
    Screen,
    File,
}

pub const TIP: &str = "Puts new data into this figure, as when a measurement is made once more: its title, notes, names, colours and size stay; the measurements, the fitted curves and the settings line follow";

/// What of the scope a figure shows: what it was made of, else what its axis is for.
fn part(fig: &Figure) -> Option<Origin> {
    let has = |unit: &str| fig.traces.iter().any(|t| t.unit == unit && !t.is_calculated());
    match &fig.made.from {
        Origin::File | Origin::Unknown => match fig.x_unit.as_str() {
            "s" => Some(Origin::Screen),
            "Hz" if has("dB") || has("\u{b0}") => Some(Origin::Bode),
            "Hz" => Some(Origin::Spectrum),
            "V" if fig.traces.iter().any(|t| t.path) => Some(Origin::Xy),
            _ => None,
        },
        o => Some(o.clone()),
    }
}

/// There is something to update `fig` from in one step: its file, or what the scope has.
pub(super) fn ready(fig: &Figure, record: bool) -> bool {
    fig.made.from == Origin::File || part(fig).is_some_and(|of| record || of == Origin::Bode)
}

/// What `part` of the scope is called in a sentence.
fn called(part: &Origin) -> String {
    match part {
        Origin::Spectrum => "the spectrum".into(),
        Origin::Harmonics => "the harmonics".into(),
        Origin::Power => "the power of the harmonics".into(),
        Origin::Phasors => "the phasors".into(),
        Origin::Xy => "the XY view".into(),
        Origin::Bode => "the Bode sweep".into(),
        Origin::Graph(settings) => format!("the {} graph", graph::kind_of(settings).map_or("same", graph::Kind::name)),
        _ => "the screen".into(),
    }
}

/// What there is to take new data from.
#[derive(Clone, Copy)]
pub(super) struct Sources<'a> {
    /// The scope has a record.
    pub record: bool,
    /// The files the figure and its data are from.
    path: Option<&'a Path>,
    data: Option<&'a Path>,
}

impl<'a> Sources<'a> {
    pub(super) fn new(record: bool, path: &'a Option<PathBuf>, data: &'a Option<PathBuf>) -> Self {
        Sources { record, path: path.as_deref(), data: data.as_deref() }
    }

    /// The file with the data of `fig`: the one they were read from, or one of its name beside the
    /// saved figure.
    pub(super) fn data_of(&self, fig: &Figure) -> Option<PathBuf> {
        let made = &fig.made;
        let beside = || {
            let name = Path::new(&made.source).file_name().filter(|_| made.from == Origin::File)?;
            Some(self.path?.with_file_name(name))
        };
        self.data.map(Path::to_path_buf).or_else(beside).filter(|p| p.is_file())
    }
}

/// The channels whose spectra the open figure is of: they are kept up while it is open, averages
/// and all.
pub fn spectra(ed: &FigureEditor) -> Option<[bool; 3]> {
    let fig = ed.fig.as_ref()?;
    match &fig.made.from {
        Origin::Spectrum => Some(channels(fig)),
        Origin::Graph(settings) => graph::spectra_of(settings),
        _ => None,
    }
}

/// The channels whose harmonics the open figure is of, kept up in the same way.
pub fn harmonics_of(ed: &FigureEditor) -> Option<[bool; 3]> {
    let fig = ed.fig.as_ref()?;
    match fig.made.from {
        Origin::Harmonics => Some(channels(fig)),
        Origin::Power => Some([true, true, false]),
        Origin::Phasors => Some([true; 3]),
        _ => None,
    }
}

/// The channels `fig` has the data of.
fn channels(fig: &Figure) -> [bool; 3] {
    Source::ALL.map(|s| fig.traces.iter().any(|t| t.role == role_of(s) && t.given.is_some()))
}

/// What the scope has now of what `fig` shows, as a figure.
pub(super) fn of_scope(app: &mut HusbbApp, fig: &Figure, d: Option<&Derived>) -> Result<Figure, String> {
    let of = part(fig).ok_or_else(|| format!("the figure is over {}, which the scope does not measure along", fig.x_label))?;
    let record = d.ok_or("no record on the screen yet");
    // where the figure looks is worked out closely
    let (show, span) = (channels(fig), Some((fig.view.x0, fig.view.x1)));
    let mut new = match &of {
        Origin::Bode => super::super::bode::figure(app).ok_or("no sweep yet: start one in the Bode view")?,
        Origin::Spectrum => {
            let d = app.with_spectra(record?, show);
            spectrum(app, &d, show, span).ok_or("the scope has none of the figure's channels on")?
        }
        Origin::Power => {
            let d = app.with_harmonics(record?, [true, true, false]);
            harmonics::power_again(app, &d, fig).ok_or("the power needs a voltage on one channel and a current on the other")?
        }
        Origin::Harmonics => {
            let d = app.with_harmonics(record?, show);
            harmonics::again(app, &d, fig, show).ok_or("the channels of the figure are off, or do not repeat in this record")?
        }
        Origin::Phasors => {
            let d = app.with_harmonics(record?, [true; 3]);
            phasors::figure(&app.prefs, &d).ok_or(NO_PHASORS)?
        }
        Origin::Xy => graph::xy_figure(app, record?).ok_or("XY needs CH1 and CH2 on")?,
        Origin::Graph(settings) => {
            let d = match graph::spectra_of(settings) {
                Some(show) => app.with_spectra(record?, show),
                None => record?.clone(),
            };
            graph::figure_again(app, settings, span, &d).ok_or("the graph is still empty")?
        }
        _ => record_as_figure(app, record?, show, true),
    };
    if let Some(d) = d {
        measure_missing(app, d, fig, &mut new);
    }
    Ok(new)
}

/// What the scope has for a figure to be laid over what it has: more of the same, but over time
/// all that is on the screen. And what that is called.
pub(super) fn lay_over(app: &mut HusbbApp, fig: &Figure, d: &Derived) -> Result<(Figure, String), String> {
    match part(fig).filter(|of| *of != Origin::Screen) {
        Some(of) => Ok((of_scope(app, fig, Some(d))?, called(&of))),
        None => Ok((from_record(app, d), "the screen".into())),
    }
}

/// Its name in a menu: "the screen's traces", "the spectrum on the scope".
pub(super) fn laid_over(fig: &Figure) -> String {
    match part(fig).filter(|of| *of != Origin::Screen) {
        Some(Origin::Bode) => "the last Bode sweep".into(),
        Some(of) => format!("{} on the scope", called(&of)),
        None => "the screen's traces".into(),
    }
}

/// The measurements in the table of `fig` that are in the list no more are taken all the same.
fn measure_missing(app: &HusbbApp, d: &Derived, fig: &Figure, new: &mut Figure) {
    for r in &fig.table {
        if new.table.iter().all(|n| n.item != r.item)
            && let Some(item) = item_of(&r.item)
        {
            new.table.push(measured_row(app, d, &item));
        }
    }
}

/// Puts new data into the open figure; without one, makes one.
pub fn run(app: &mut HusbbApp, how: Fresh, d: Option<&Derived>) {
    let Some(fig) = app.figure.fig.clone() else {
        return super::run(app, if how == Fresh::File { Act::Open } else { Act::FromScreen }, d);
    };
    let file = match how {
        Fresh::Screen => None,
        Fresh::Again if fig.made.from != Origin::File => None,
        Fresh::Again if let Some(p) = Sources::new(false, &app.figure.path, &app.figure.data).data_of(&fig) => Some(p),
        _ => match rfd::FileDialog::new().add_filter("Data or simulation", &["csv", "txt", "tsv", figure::EXT]).pick_file() {
            Some(p) => Some(p),
            None => return,
        },
    };
    match file {
        Some(p) => from_file(app, &p),
        None => {
            let new = of_scope(app, &fig, d);
            let what = part(&fig).as_ref().map_or_else(|| "the screen".into(), called);
            put(app, new, &what, None);
        }
    }
}

/// The data of a file into the open figure.
pub fn from_file(app: &mut HusbbApp, path: &Path) {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let new = read_figure(app, path).map(|(f, _)| f);
    put(app, new, &name, Some(path.to_path_buf()));
}

fn put(app: &mut HusbbApp, new: Result<Figure, String>, what: &str, data: Option<PathBuf>) {
    match new.and_then(|new| app.figure.renew(new, data)) {
        Ok(gone) => {
            app.prefs.view = ViewMode::Figure;
            let gone = if gone.is_empty() { String::new() } else { format!("; not in it any more: {}", gone.join(", ")) };
            app.snack_back(format!("Updated from {what}{gone}"), Back::Figure);
        }
        Err(e) => app.snack(format!("Error: no update from {what}: {e}")),
    }
}

impl FigureEditor {
    /// Puts the data of `new` in the place of the figure's as one undo step; `data` is the file
    /// they are from. Returns what they do not have, which has gone.
    pub(super) fn renew(&mut self, new: Figure, data: Option<PathBuf>) -> Result<Vec<String>, String> {
        let mut fig = self.fig.clone().ok_or("no figure is open")?;
        let marks = |f: &Figure| (f.notes.len(), f.cursors.len(), f.dots.len(), f.traces.len());
        let had = marks(&fig);
        let gone = fig.renew(new)?;
        // (what is after one that went has its place in the list)
        if marks(&fig) != had {
            (self.sel, self.show_trace) = (None, None);
        }
        self.drag = None;
        self.edit(None, |f| *f = fig);
        self.data = data;
        Ok(gone)
    }
}

/// The ways to put new data into `fig`, as menu entries.
pub(super) fn menu(ui: &mut Ui, fig: &Figure, from: Sources) -> Option<Act> {
    let mut act = None;
    let own = (fig.made.from == Origin::File).then(|| from.data_of(fig)).flatten();
    if let Some(p) = &own {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if ui.add(egui::Button::new(format!("Read {name} again")).shortcut_text("U")).on_hover_text(p.display().to_string()).clicked() {
            act = Some(Fresh::Again);
        }
    }
    if let Some(of) = part(fig) {
        let there = from.record || of == Origin::Bode;
        let mut b = egui::Button::new(format!("From {}", called(&of)));
        if fig.made.from != Origin::File {
            b = b.shortcut_text("U");
        }
        if ui.add_enabled(there, b).on_hover_text(TIP).clicked() {
            act = Some(Fresh::Screen);
        }
    }
    let mut b = egui::Button::new("From a file... (CSV, TXT, LTspice)");
    if fig.made.from == Origin::File && own.is_none() {
        b = b.shortcut_text("U");
    }
    if ui.add(b).on_hover_text("The columns with the names of the figure's traces take their place").clicked() {
        act = Some(Fresh::File);
    }
    if act.is_some() {
        ui.close();
    }
    act.map(Act::Update)
}

/// The figure takes what the view `view` shows of the scope: the menus there offer to update it.
pub fn takes(ed: &FigureEditor, view: ViewMode) -> bool {
    let Some(of) = ed.fig.as_ref().and_then(part) else { return false };
    match view {
        ViewMode::Time => of == Origin::Screen,
        ViewMode::Split => matches!(of, Origin::Screen | Origin::Spectrum | Origin::Harmonics | Origin::Power | Origin::Phasors),
        ViewMode::Fft => matches!(of, Origin::Spectrum | Origin::Harmonics | Origin::Power | Origin::Phasors),
        ViewMode::Xy => of == Origin::Xy,
        ViewMode::Bode => of == Origin::Bode,
        ViewMode::Graphs => matches!(of, Origin::Graph(_)),
        ViewMode::Editor | ViewMode::Figure => false,
    }
}
