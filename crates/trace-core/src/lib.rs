//! Platform-neutral heart of **trace**: what a recording is, how it is captured
//! and cleaned up, how it is scheduled for replay, and where it is stored.
//! Nothing here touches the OS, so it is fully unit-testable anywhere.

mod model;
mod recorder;
mod store;
mod timeline;

pub use model::*;
pub use recorder::{ButtonTracker, Recorder};
pub use store::{valid_id, Store};
pub use timeline::{clamp_speed, plan, scaled_duration, Step, MAX_SPEED, MIN_SPEED};

#[cfg(test)]
mod tests;
