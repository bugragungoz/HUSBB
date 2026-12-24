//! Setup files: HUSBB's analysis settings and the scope's own state (channels, timebase, trigger,
//! generator) in one readable text file.

use std::path::Path;

use husbb::setup::ScopeSetup;
use serde::{Deserialize, Serialize};

use super::{APP_NAME, HusbbApp, Prefs};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SetupFile {
    /// What wrote the file.
    pub written_by: String,
    pub analysis: Prefs,
    /// Missing when no record had arrived yet.
    pub scope: Option<ScopeSetup>,
}

/// What wrote a file: this program and its version.
pub fn written_by() -> String {
    format!("{APP_NAME} {}", env!("CARGO_PKG_VERSION"))
}

/// The current settings; `with_scope` adds the scope's state as the latest record shows it.
pub fn current(app: &HusbbApp, with_scope: bool) -> SetupFile {
    let shared = app.acq.shared();
    SetupFile {
        written_by: written_by(),
        analysis: app.prefs.clone(),
        scope: if with_scope { shared.frame.as_ref().map(|f| ScopeSetup::capture(f, &shared.props)) } else { None },
    }
}

pub fn to_text(file: &SetupFile) -> Result<String, String> {
    ron::ser::to_string_pretty(file, ron::ser::PrettyConfig::default()).map_err(|e| e.to_string())
}

pub fn from_text(text: &str) -> Result<SetupFile, String> {
    ron::from_str(text).map_err(|e| e.to_string())
}

pub fn save(app: &HusbbApp, path: &Path) -> Result<(), String> {
    husbb::session::write_whole(path, to_text(&current(app, true))?).map_err(|e| e.to_string())
}

pub fn read(path: &Path) -> Result<SetupFile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    from_text(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The analysis settings of `analysis` with what belongs to this PC (export folder, theme, panel
/// layout) taken from `keep`.
pub fn merged(keep: &Prefs, analysis: Prefs) -> Prefs {
    let mut p = analysis;
    p.export_dir.clone_from(&keep.export_dir);
    (p.export_png, p.export_csv, p.export_wav) = (keep.export_png, keep.export_csv, keep.export_wav);
    p.theme = keep.theme;
    (p.dock_visible, p.bottom_visible, p.graph_bottom) = (keep.dock_visible, keep.bottom_visible, keep.graph_bottom);
    // a file from another PC must not switch the remote control on here
    (p.remote, p.remote_port) = (keep.remote, keep.remote_port);
    (p.own_frame, p.start_maximized) = (keep.own_frame, keep.start_maximized);
    p.tips_seen = keep.tips_seen;
    p.recent.clone_from(&keep.recent);
    p.look_for_updates = keep.look_for_updates;
    (p.rec_auto, p.rec_csv, p.rec_minutes) = (keep.rec_auto, keep.rec_csv, keep.rec_minutes);
    p
}

/// Takes the analysis settings of `file`, keeping what belongs to this PC. The scope part waits
/// in `pending_setup` until the scope is ready.
pub fn apply(app: &mut HusbbApp, file: SetupFile) {
    app.undo.clear();
    app.prefs = merged(&app.prefs, file.analysis);
    app.pending_setup = file.scope;
}
