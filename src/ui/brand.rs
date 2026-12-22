//! The title band (HUSBB HantekUSBBridge) and the signature (bugra, github.com/bugragungoz) on
//! exported images: the scope screen, graphs, Bode plots and the scope's own screen. Each is a
//! switch in Settings (Images and figures), on by default, and drawn in the style of a theme.

use husbb::figure::{Bands, Look, Rgba};

use super::theme::ThemeId;
use super::{HusbbApp, MODEL, figure_view};

#[derive(Clone)]
pub struct Branding {
    look: Look,
    source: String,
    top: bool,
    bottom: bool,
}

impl Branding {
    /// As switched in Settings, in the style of `theme`.
    pub fn new(app: &HusbbApp, theme: ThemeId) -> Self {
        Self::with_look(app, figure_view::look(theme))
    }

    /// As switched in Settings, in the style of the theme with the brightness of an image:
    /// light graphs get a light band even when the app is dark.
    pub fn for_image(app: &HusbbApp, light: bool) -> Self {
        Self::with_look(app, look_for(app.prefs.theme, light))
    }

    pub fn with_look(app: &HusbbApp, look: Look) -> Self {
        let source = format!("{MODEL}  ·  {}", chrono::Local::now().format("%Y-%m-%d %H:%M"));
        Branding { look, source, top: app.prefs.figure.header, bottom: app.prefs.figure.footer }
    }

    fn off(&self) -> bool {
        !self.top && !self.bottom
    }

    /// Around a screenshot `w` x `h` pixels taken at `ppp` pixels per point, the bands at about
    /// the size of the interface's own text. The image as it is when they cannot be drawn.
    pub fn pixels(&self, rgba: Vec<u8>, w: u32, h: u32, ppp: f32) -> (Vec<u8>, u32, u32) {
        if self.off() {
            return (rgba, w, h);
        }
        let k = (w as f32 / 1600.0).max(0.8 * ppp);
        let bands = Bands::new(&self.look, w as f32, k, &self.source, self.top, self.bottom);
        match bands.around_pixels(&rgba, w, h, 1.0) {
            Ok(out) => out,
            Err(e) => {
                log::error!("drawing the bands: {e}");
                (rgba, w, h)
            }
        }
    }

    /// The bands for a page `w` units wide.
    pub fn bands(&self, w: f32) -> Bands {
        Bands::new(&self.look, w, w / 1600.0, &self.source, self.top, self.bottom)
    }
}

/// White paper, with the traces and the bands of `theme` or of its light counterpart.
pub fn paper(theme: ThemeId) -> Look {
    let white = Rgba::rgb(0xffffff);
    Look { page: white, plot: white, panel: white, band: white, ..look_for(theme, true) }
}

/// The look of `theme`, or of its counterpart of the other brightness: Bugra and Bugra light
/// pair up, other dark themes print on Paper, and Paper shows dark on Graphite.
pub fn look_for(theme: ThemeId, light: bool) -> Look {
    let own = figure_view::look(theme);
    if own.dark != light {
        return own;
    }
    figure_view::look(match (theme, light) {
        (ThemeId::Bugra, true) => ThemeId::BugraLight,
        (_, true) => ThemeId::Paper,
        (ThemeId::BugraLight, false) => ThemeId::Bugra,
        (_, false) => ThemeId::Graphite,
    })
}
