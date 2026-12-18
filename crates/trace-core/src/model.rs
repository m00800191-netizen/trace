use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    pub fn index(self) -> usize {
        match self {
            Button::Left => 0,
            Button::Right => 1,
            Button::Middle => 2,
        }
    }
}

/// One thing the mouse did. Positions are absolute physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum Action {
    Move { x: f64, y: f64 },
    Down { b: Button },
    Up { b: Button },
    Wheel { dx: i64, dy: i64 },
}

/// An action stamped with milliseconds since the recording began.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub t: u64,
    #[serde(flatten)]
    pub action: Action,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub moves: usize,
    pub clicks: usize,
    pub wheels: usize,
    pub distance_px: f64,
}

pub const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recording {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub created_ms: u64,
    pub duration_ms: u64,
    pub events: Vec<Event>,
}

/// Lightweight card data for the library list (no full event list).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub id: String,
    pub name: String,
    pub created_ms: u64,
    pub duration_ms: u64,
    pub stats: Stats,
    /// Path preview, fitted into a 100 x 60 box.
    pub thumb: Vec<[f32; 2]>,
    /// Click positions in the same box.
    pub clicks: Vec<[f32; 2]>,
}

pub const THUMB_W: f32 = 100.0;
pub const THUMB_H: f32 = 60.0;

impl Recording {
    pub fn stats(&self) -> Stats {
        let mut s = Stats::default();
        let mut last: Option<(f64, f64)> = None;
        for e in &self.events {
            match e.action {
                Action::Move { x, y } => {
                    s.moves += 1;
                    if let Some((px, py)) = last {
                        s.distance_px += (x - px).hypot(y - py);
                    }
                    last = Some((x, y));
                }
                Action::Down { .. } => s.clicks += 1,
                Action::Up { .. } => {}
                Action::Wheel { .. } => s.wheels += 1,
            }
        }
        s
    }

    /// Fit the cursor path into a `w` x `h` box (aspect preserved) with at most `max_pts` points.
    pub fn thumbnail(&self, w: f32, h: f32, max_pts: usize) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
        let mut path: Vec<(f64, f64)> = Vec::new();
        let mut clicks: Vec<(f64, f64)> = Vec::new();
        let mut pos: Option<(f64, f64)> = None;
        for e in &self.events {
            match e.action {
                Action::Move { x, y } => {
                    pos = Some((x, y));
                    path.push((x, y));
                }
                Action::Down { .. } => {
                    if let Some(p) = pos {
                        clicks.push(p);
                    }
                }
                _ => {}
            }
        }
        if path.is_empty() {
            return (vec![], vec![]);
        }
        let (mut minx, mut miny, mut maxx, mut maxy) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &(x, y) in path.iter().chain(clicks.iter()) {
            minx = minx.min(x);
            miny = miny.min(y);
            maxx = maxx.max(x);
            maxy = maxy.max(y);
        }
        let pad = 6.0_f64;
        let bw = (maxx - minx).max(1.0);
        let bh = (maxy - miny).max(1.0);
        let scale = ((w as f64 - 2.0 * pad) / bw).min((h as f64 - 2.0 * pad) / bh);
        let ox = (w as f64 - bw * scale) / 2.0;
        let oy = (h as f64 - bh * scale) / 2.0;
        let map = |(x, y): (f64, f64)| -> [f32; 2] {
            [
                ((x - minx) * scale + ox) as f32,
                ((y - miny) * scale + oy) as f32,
            ]
        };

        let step = (path.len() as f64 / max_pts.max(2) as f64).max(1.0);
        let mut thumb = Vec::with_capacity(max_pts);
        let mut f = 0.0_f64;
        while (f as usize) < path.len() {
            thumb.push(map(path[f as usize]));
            f += step;
        }
        let last = map(*path.last().unwrap());
        if thumb.last() != Some(&last) {
            thumb.push(last);
        }
        (thumb, clicks.into_iter().map(map).collect())
    }

    pub fn summary(&self) -> Summary {
        let (thumb, clicks) = self.thumbnail(THUMB_W, THUMB_H, 72);
        Summary {
            id: self.id.clone(),
            name: self.name.clone(),
            created_ms: self.created_ms,
            duration_ms: self.duration_ms,
            stats: self.stats(),
            thumb,
            clicks,
        }
    }
}
