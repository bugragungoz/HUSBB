//! The time axis of a record.

use crate::protocol::Acquisition;
use crate::scope::Settings;

/// Seconds of each sample relative to the trigger point. Uses the scope's own
/// `:WAVeform:XINCrement?` / `:WAVeform:XORigin?` when known, otherwise the sample rate with the
/// trigger in the middle of the record.
pub fn time_axis(acq: &Acquisition, settings: &Settings) -> Vec<f64> {
    let n = acq.points();
    let (dx, x0) = if settings.x_increment > 0.0 {
        (settings.x_increment, settings.x_origin)
    } else {
        let dx = 1.0 / acq.header.sample_rate;
        (dx, n as f64 / 2.0 * dx)
    };
    (0..n).map(|i| i as f64 * dx - x0).collect()
}
