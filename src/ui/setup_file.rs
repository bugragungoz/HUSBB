//! Setup files: HUSBB's analysis settings and the scope's own state (channels, timebase, trigger,
//! generator) in one readable text file.

use std::path::Path;

use husbb::setup::ScopeSetup;
use serde::{Deserialize, Serialize};

use super::{APP_NAME, HusbbApp, Prefs};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SetupFile {
    /// What wrote the file.
    pub written_by: String,
    pub analysis: Prefs,
    /// Missing when no record had arrived yet.
    pub scope: Option<ScopeSetup>,
}

impl Default for SetupFile {
    fn default() -> Self {
        Self { written_by: String::new(), analysis: Prefs::default(), scope: None }
    }
}

pub fn save(app: &HusbbApp, path: &Path) -> Result<(), String> {
    let shared = app.acq.shared();
    let file = SetupFile {
        written_by: format!("{APP_NAME} {}", env!("CARGO_PKG_VERSION")),
        analysis: app.prefs.clone(),
        scope: shared.frame.as_ref().map(|f| ScopeSetup::capture(f, &shared.props)),
    };
    let text = ron::ser::to_string_pretty(&file, ron::ser::PrettyConfig::default()).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

pub fn read(path: &Path) -> Result<SetupFile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    ron::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Takes the analysis settings of `file`, keeping what belongs to this PC (export folder, theme,
/// panel layout). The scope part waits in `pending_setup` until the scope is ready.
pub fn apply(app: &mut HusbbApp, file: SetupFile) {
    let keep = app.prefs.clone();
    let mut p = file.analysis;
    p.export_dir = keep.export_dir;
    (p.export_png, p.export_csv, p.export_wav) = (keep.export_png, keep.export_csv, keep.export_wav);
    p.theme = keep.theme;
    (p.dock_visible, p.bottom_visible, p.graph_bottom) = (keep.dock_visible, keep.bottom_visible, keep.graph_bottom);
    app.prefs = p;
    app.pending_setup = file.scope;
}
