//! Undo (Ctrl+Z, or Undo on the confirmation): a scope setting moved on the screen, an auto
//! setup, and measurements or markers taken away are put back, newest first.

use husbb::acquire::{Command, Status};
use husbb::setup::ScopeSetup;

use super::HusbbApp;
use super::analysis::MeasItem;
use super::screen::Marker;

/// Steps kept; the oldest is dropped first.
const DEPTH: usize = 20;

/// What a step puts back.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// Commands that set the scope back.
    Scope(Vec<Command>),
    /// The measurement list and the selected row.
    Items(Vec<MeasItem>, Option<MeasItem>),
    /// The math trace's scale (V/div and position) and whether it follows the signal.
    Math(Option<(f64, f64)>, bool),
    /// The markers on the screen.
    Markers(Vec<Marker>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// What was changed, as "Undone: ..." and "Undo: ..." say it.
    pub what: String,
    pub change: Change,
}

/// The steps that can be undone, oldest first.
#[derive(Debug, Default)]
pub struct History {
    steps: Vec<Step>,
}

impl History {
    pub fn push(&mut self, what: impl Into<String>, change: Change) {
        if self.steps.len() >= DEPTH {
            self.steps.remove(0);
        }
        self.steps.push(Step { what: what.into(), change });
    }

    pub fn pop(&mut self) -> Option<Step> {
        self.steps.pop()
    }

    /// The step Ctrl+Z undoes next.
    pub fn last(&self) -> Option<&Step> {
        self.steps.last()
    }

    /// Forgets every step: what they put back belongs to a state that is gone (another scope,
    /// an opened session or setup).
    pub fn clear(&mut self) {
        self.steps.clear();
    }
}

/// Keeps `change` for Ctrl+Z and confirms `msg` with an Undo button.
pub fn record(app: &mut HusbbApp, msg: impl Into<String>, what: impl Into<String>, change: Change) {
    app.undo.push(what, change);
    app.snack_undo(msg);
}

/// The measurement list as it is, to be put back.
pub fn items(app: &HusbbApp) -> Change {
    Change::Items(app.prefs.items.clone(), app.selected)
}

/// A measurement taken off the list, with an Undo.
pub fn remove_item(app: &mut HusbbApp, item: MeasItem) {
    if !app.prefs.items.contains(&item) {
        return;
    }
    let before = items(app);
    app.prefs.items.retain(|i| *i != item);
    if app.selected == Some(item) {
        app.selected = None;
    }
    let name = format!("{} of {}", item.kind.name(), item.source_label());
    record(app, format!("Removed {name}"), format!("removing {name}"), before);
}

/// The marker `n` taken away, with an Undo.
pub fn remove_marker(app: &mut HusbbApp, n: usize) {
    if n >= app.time.markers.len() {
        return;
    }
    let before = Change::Markers(app.time.markers.clone());
    app.time.markers.remove(n);
    record(app, "Marker removed", "removing the marker", before);
}

/// Every marker taken away, with an Undo.
pub fn clear_markers(app: &mut HusbbApp) {
    let n = app.time.markers.len();
    if n == 0 {
        return;
    }
    let before = Change::Markers(std::mem::take(&mut app.time.markers));
    let what = if n == 1 { "1 marker".to_string() } else { format!("{n} markers") };
    record(app, format!("Cleared {what}"), format!("clearing {what}"), before);
}

/// Auto setup on the scope; the settings it replaces are kept for Ctrl+Z.
pub fn autoset(app: &mut HusbbApp) {
    let shared = app.acq.shared();
    app.acq.send(Command::AutoSetup);
    match &shared.frame {
        Some(frame) => {
            let before = ScopeSetup::capture(frame, &shared.props);
            record(app, "Auto setup: the scope chose new settings", "the auto setup", Change::Scope(before.commands()));
        }
        None => app.snack("Auto setup sent"),
    }
}

/// Puts back the newest step.
pub fn undo(app: &mut HusbbApp) {
    let Some(step) = app.undo.pop() else {
        app.snack("Nothing to undo");
        return;
    };
    if matches!(step.change, Change::Scope(_)) {
        let shared = app.acq.shared();
        let ready = app.acq.link() && matches!(shared.status, Status::Connected { .. } | Status::Demo);
        if !ready {
            app.snack(format!("Cannot undo {} while the scope is not connected", step.what));
            app.undo.steps.push(step);
            return;
        }
    }
    let what = step.what;
    match step.change {
        Change::Scope(commands) => {
            for c in commands {
                app.acq.send(c);
            }
        }
        Change::Items(items, selected) => {
            app.prefs.items = items;
            app.selected = selected;
        }
        Change::Math(scale, auto) => {
            app.pipe.math_scale = scale;
            app.pipe.math_auto = auto;
        }
        Change::Markers(markers) => app.time.markers = markers,
    }
    app.snack(format!("Undone: {what}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_keeps_the_newest_steps_and_undoes_them_newest_first() {
        let mut h = History::default();
        for k in 0..DEPTH + 5 {
            h.push(format!("step {k}"), Change::Markers(Vec::new()));
        }
        assert_eq!(h.steps.len(), DEPTH);
        assert_eq!(h.last().map(|s| s.what.as_str()), Some(format!("step {}", DEPTH + 4).as_str()));
        assert_eq!(h.pop().map(|s| s.what), Some(format!("step {}", DEPTH + 4)));
        assert_eq!(h.steps.first().map(|s| s.what.as_str()), Some("step 5"));
        h.clear();
        assert!(h.pop().is_none());
    }
}
