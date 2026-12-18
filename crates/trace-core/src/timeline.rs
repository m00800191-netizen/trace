use crate::model::{Action, Recording};
use std::time::Duration;

pub const MIN_SPEED: f64 = 0.1;
pub const MAX_SPEED: f64 = 16.0;

/// One scheduled action. `at` is when to fire it, measured from playback start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub at: Duration,
    /// Original recording time (ms), useful for progress reporting.
    pub t: u64,
    pub action: Action,
}

pub fn clamp_speed(speed: f64) -> f64 {
    if speed.is_finite() {
        speed.clamp(MIN_SPEED, MAX_SPEED)
    } else {
        1.0
    }
}

pub fn plan(rec: &Recording, speed: f64) -> Vec<Step> {
    let s = clamp_speed(speed);
    rec.events
        .iter()
        .map(|e| Step {
            at: Duration::from_secs_f64(e.t as f64 / 1000.0 / s),
            t: e.t,
            action: e.action,
        })
        .collect()
}

pub fn scaled_duration(rec: &Recording, speed: f64) -> Duration {
    Duration::from_secs_f64(rec.duration_ms as f64 / 1000.0 / clamp_speed(speed))
}
