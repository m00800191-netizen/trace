use crate::model::{Action, Event, Recording, FORMAT_VERSION};

/// Moves closer together than this are merged (the latest wins).
const MIN_MOVE_GAP_MS: u64 = 4;
/// Idle time before the first real action is capped to this.
const HEAD_GAP_CAP_MS: u64 = 300;

/// Tracks which buttons are currently held so nothing is ever left stuck down.
#[derive(Debug, Default, Clone)]
pub struct ButtonTracker {
    down: [bool; 3],
}

impl ButtonTracker {
    pub fn apply(&mut self, a: &Action) {
        match a {
            Action::Down { b } => self.down[b.index()] = true,
            Action::Up { b } => self.down[b.index()] = false,
            _ => {}
        }
    }

    /// `Up` actions for every held button; clears the state.
    pub fn release_all(&mut self) -> Vec<Action> {
        use crate::model::Button::*;
        let mut out = Vec::new();
        for (i, b) in [Left, Right, Middle].into_iter().enumerate() {
            if self.down[i] {
                out.push(Action::Up { b });
                self.down[i] = false;
            }
        }
        out
    }
}

#[derive(Debug, Default)]
pub struct Recorder {
    events: Vec<Event>,
    pos: Option<(f64, f64)>,
    last_move_t: Option<u64>,
    pending: Option<(u64, f64, f64)>,
    buttons: ButtonTracker,
}

impl Recorder {
    pub fn new() -> Self {
        Self::default()
    }

    /// `t` is milliseconds on any monotonic clock; it is rebased in `finish`.
    pub fn push(&mut self, t: u64, action: Action) {
        match action {
            Action::Move { x, y } => {
                if self.pos == Some((x, y)) && self.pending.is_none() {
                    return;
                }
                let too_soon = self
                    .last_move_t
                    .is_some_and(|lt| t.saturating_sub(lt) < MIN_MOVE_GAP_MS);
                if too_soon {
                    self.pending = Some((t, x, y));
                } else {
                    self.pending = None;
                    self.emit_move(t, x, y);
                }
            }
            other => {
                self.flush_pending();
                self.buttons.apply(&other);
                self.events.push(Event { t, action: other });
            }
        }
    }

    fn emit_move(&mut self, t: u64, x: f64, y: f64) {
        self.events.push(Event {
            t,
            action: Action::Move { x, y },
        });
        self.pos = Some((x, y));
        self.last_move_t = Some(t);
    }

    fn flush_pending(&mut self) {
        if let Some((t, x, y)) = self.pending.take() {
            self.emit_move(t, x, y);
        }
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Close the recording. Returns `None` when nothing was captured.
    pub fn finish(mut self, id: String, name: String, created_ms: u64) -> Option<Recording> {
        self.flush_pending();
        let end_t = self.events.last()?.t;
        for a in self.buttons.release_all() {
            self.events.push(Event {
                t: end_t,
                action: a,
            });
        }

        let base = self.events[0].t;
        for e in &mut self.events {
            e.t -= base;
        }
        // Don't replay a long pause between the start position and the first real action.
        if self.events.len() > 1 {
            let first_real = self.events[1].t;
            if first_real > HEAD_GAP_CAP_MS {
                let shift = first_real - HEAD_GAP_CAP_MS;
                for e in &mut self.events[1..] {
                    e.t -= shift;
                }
            }
        }
        let duration_ms = self.events.last().map_or(0, |e| e.t);
        Some(Recording {
            version: FORMAT_VERSION,
            id,
            name,
            created_ms,
            duration_ms,
            events: self.events,
        })
    }
}
