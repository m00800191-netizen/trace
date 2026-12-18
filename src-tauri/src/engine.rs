//! The state machine behind the UI:  idle -> countdown -> recording | playing -> idle.

use crate::input::{self, Hotkey, Input};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use trace_core::{plan, Action, ButtonTracker, Recorder, Recording, Store};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Idle,
    Countdown,
    Recording,
    Playing,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayOpts {
    /// 0.5 = half speed, 2 = twice as fast
    pub speed: f64,
    /// number of runs; 0 = loop until stopped
    pub repeat: u32,
    /// seconds to wait before recording / replaying starts
    pub delay_s: u32,
    /// pause between repeats
    pub gap_ms: u64,
}

impl Default for PlayOpts {
    fn default() -> Self {
        Self {
            speed: 1.0,
            repeat: 1,
            delay_s: 3,
            gap_ms: 400,
        }
    }
}

/// What the UI hears while something is running (record or replay).
#[derive(Debug, Clone, Serialize)]
struct Tick {
    phase: &'static str, // "rec" | "play"
    t: u64,
    x: f64,
    y: f64,
    act: &'static str, // move | down | up | wheel
    #[serde(skip_serializing_if = "Option::is_none")]
    b: Option<&'static str>,
    run: u32,
}

struct Active {
    rec: Recorder,
    t0: Instant,
    pos: (f64, f64),
    last_emit: Instant,
}

pub struct Engine {
    mode: Mutex<Mode>,
    active: Mutex<Option<Active>>,
    cancel: AtomicBool,
    pub store: Store,
    selected: Mutex<Option<String>>,
    opts: Mutex<PlayOpts>,
    last_hotkey: Mutex<Instant>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic in another thread must not brick the whole app.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

const TICK_EVERY: Duration = Duration::from_millis(33);

fn act_name(a: &Action) -> (&'static str, Option<&'static str>) {
    use trace_core::Button::*;
    let btn = |b: &trace_core::Button| match b {
        Left => "left",
        Right => "right",
        Middle => "middle",
    };
    match a {
        Action::Move { .. } => ("move", None),
        Action::Down { b } => ("down", Some(btn(b))),
        Action::Up { b } => ("up", Some(btn(b))),
        Action::Wheel { .. } => ("wheel", None),
    }
}

impl Engine {
    pub fn new(store: Store) -> Self {
        Self {
            mode: Mutex::new(Mode::Idle),
            active: Mutex::new(None),
            cancel: AtomicBool::new(false),
            store,
            selected: Mutex::new(None),
            opts: Mutex::new(PlayOpts::default()),
            last_hotkey: Mutex::new(Instant::now() - Duration::from_secs(5)),
        }
    }

    pub fn mode(&self) -> Mode {
        *lock(&self.mode)
    }

    pub fn set_selection(&self, id: Option<String>, opts: PlayOpts) {
        *lock(&self.selected) = id;
        *lock(&self.opts) = opts;
    }

    fn set_mode(&self, app: &AppHandle, m: Mode) {
        *lock(&self.mode) = m;
        let _ = app.emit("trace:state", m);
    }

    /// Atomically move Idle -> Countdown, or refuse.
    fn claim(&self, app: &AppHandle) -> Result<(), String> {
        let mut m = lock(&self.mode);
        if *m != Mode::Idle {
            return Err("busy".into());
        }
        *m = Mode::Countdown;
        self.cancel.store(false, Ordering::SeqCst);
        let _ = app.emit("trace:state", Mode::Countdown);
        Ok(())
    }
}

// ---------------------------------------------------------------- window helpers

fn hide_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.minimize();
    }
}

fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Returns false when cancelled.
fn countdown(app: &AppHandle, eng: &Engine, secs: u32) -> bool {
    for n in (1..=secs).rev() {
        let _ = app.emit("trace:countdown", n);
        let until = Instant::now() + Duration::from_secs(1);
        while Instant::now() < until {
            if eng.cancel.load(Ordering::SeqCst) {
                let _ = app.emit("trace:countdown", 0u32);
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
    let _ = app.emit("trace:countdown", 0u32);
    !eng.cancel.load(Ordering::SeqCst)
}

// ---------------------------------------------------------------- recording

pub fn start_record(app: &AppHandle, eng: &Arc<Engine>, delay_s: u32) -> Result<(), String> {
    eng.claim(app)?;
    let (app, eng) = (app.clone(), eng.clone());
    thread::spawn(move || {
        if !countdown(&app, &eng, delay_s.min(10)) {
            eng.set_mode(&app, Mode::Idle);
            return;
        }
        let mut rec = Recorder::new();
        let mut pos = (0.0, 0.0);
        // The hook only reports *movement*, so ask for where the cursor is right now.
        if let Ok(p) = app.cursor_position() {
            pos = (p.x, p.y);
            rec.push(0, Action::Move { x: p.x, y: p.y });
        }
        *lock(&eng.active) = Some(Active {
            rec,
            t0: Instant::now(),
            pos,
            last_emit: Instant::now(),
        });
        eng.set_mode(&app, Mode::Recording);
        hide_window(&app);
    });
    Ok(())
}

pub fn stop_record(app: &AppHandle, eng: &Arc<Engine>) {
    let active = lock(&eng.active).take();
    eng.set_mode(app, Mode::Idle);
    show_window(app);
    let Some(a) = active else { return };

    let created = now_ms();
    let name = format!("Trace {}", eng.store.count() + 1);
    match a.rec.finish(eng.store.new_id(created), name, created) {
        Some(rec) if rec.events.len() > 1 => match eng.store.save(&rec) {
            Ok(()) => {
                let _ = app.emit("trace:saved", rec.summary());
            }
            Err(e) => {
                let _ = app.emit("trace:error", format!("save failed: {e}"));
            }
        },
        _ => {
            let _ = app.emit("trace:empty", ());
        }
    }
}

fn on_mouse(app: &AppHandle, eng: &Engine, action: Action) {
    let mut guard = lock(&eng.active);
    let Some(a) = guard.as_mut() else { return };

    let t = a.t0.elapsed().as_millis() as u64;
    a.rec.push(t, action);
    if let Action::Move { x, y } = action {
        a.pos = (x, y);
        if a.last_emit.elapsed() < TICK_EVERY {
            return;
        }
        a.last_emit = Instant::now();
    }
    let (act, b) = act_name(&action);
    let _ = app.emit(
        "trace:tick",
        Tick {
            phase: "rec",
            t,
            x: a.pos.0,
            y: a.pos.1,
            act,
            b,
            run: 0,
        },
    );
}

// ---------------------------------------------------------------- playback

/// Sleep coarsely, spin finely: Windows sleeps in ~15 ms steps, which would smear a mouse path.
/// Returns false if cancelled.
fn wait_until(start: Instant, at: Duration, cancel: &AtomicBool) -> bool {
    loop {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let now = start.elapsed();
        if now >= at {
            return true;
        }
        let remaining = at - now;
        if remaining > Duration::from_millis(20) {
            thread::sleep((remaining - Duration::from_millis(16)).min(Duration::from_millis(10)));
        } else {
            std::hint::spin_loop();
        }
    }
}

pub fn start_play(
    app: &AppHandle,
    eng: &Arc<Engine>,
    id: &str,
    opts: PlayOpts,
) -> Result<(), String> {
    let rec: Recording = eng.store.load(id).map_err(|e| e.to_string())?;
    if rec.events.is_empty() {
        return Err("empty recording".into());
    }
    eng.claim(app)?;
    let (app, eng) = (app.clone(), eng.clone());
    thread::spawn(move || {
        if !countdown(&app, &eng, opts.delay_s.min(10)) {
            eng.set_mode(&app, Mode::Idle);
            return;
        }
        eng.set_mode(&app, Mode::Playing);
        hide_window(&app);
        run_playback(&app, &eng, &rec, opts);
        eng.set_mode(&app, Mode::Idle);
        show_window(&app);
        let _ = app.emit("trace:done", ());
    });
    Ok(())
}

fn run_playback(app: &AppHandle, eng: &Engine, rec: &Recording, opts: PlayOpts) {
    let steps = plan(rec, opts.speed);
    let mut buttons = ButtonTracker::default();
    let mut run = 0u32;

    'runs: loop {
        run += 1;
        let start = Instant::now();
        let mut pos = (0.0_f64, 0.0_f64);
        let mut last_emit = Instant::now() - TICK_EVERY;

        for step in &steps {
            if !wait_until(start, step.at, &eng.cancel) {
                break 'runs;
            }
            if let Err(e) = input::simulate(&step.action) {
                let _ = app.emit("trace:error", e);
                break 'runs;
            }
            buttons.apply(&step.action);
            if let Action::Move { x, y } = step.action {
                pos = (x, y);
                if last_emit.elapsed() < TICK_EVERY {
                    continue;
                }
                last_emit = Instant::now();
            }
            let (act, b) = act_name(&step.action);
            let _ = app.emit(
                "trace:tick",
                Tick {
                    phase: "play",
                    t: step.t,
                    x: pos.0,
                    y: pos.1,
                    act,
                    b,
                    run,
                },
            );
        }

        if opts.repeat != 0 && run >= opts.repeat {
            break;
        }
        // gap between repeats, still cancellable
        let gap_end = Instant::now() + Duration::from_millis(opts.gap_ms);
        while Instant::now() < gap_end {
            if eng.cancel.load(Ordering::Relaxed) {
                break 'runs;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    // Whatever happened, never leave a mouse button stuck down.
    for a in buttons.release_all() {
        let _ = input::simulate(&a);
    }
}

// ---------------------------------------------------------------- stop & hotkeys

pub fn stop_any(app: &AppHandle, eng: &Arc<Engine>) {
    match eng.mode() {
        Mode::Recording => stop_record(app, eng),
        Mode::Countdown | Mode::Playing => eng.cancel.store(true, Ordering::SeqCst),
        Mode::Idle => {}
    }
}

fn on_hotkey(app: &AppHandle, eng: &Arc<Engine>, key: Hotkey) {
    {
        // holding a key auto-repeats; ignore the repeats
        let mut last = lock(&eng.last_hotkey);
        if last.elapsed() < Duration::from_millis(350) {
            return;
        }
        *last = Instant::now();
    }
    let opts = *lock(&eng.opts);
    match key {
        Hotkey::Record => match eng.mode() {
            Mode::Idle => {
                let _ = start_record(app, eng, opts.delay_s);
            }
            _ => stop_any(app, eng),
        },
        Hotkey::Play => {
            if eng.mode() == Mode::Idle {
                let id = lock(&eng.selected).clone();
                if let Some(id) = id {
                    let _ = start_play(app, eng, &id, opts);
                }
            }
        }
        Hotkey::Stop => stop_any(app, eng),
    }
}

/// Single consumer of everything the input hook produces.
pub fn spawn_dispatcher(app: AppHandle, eng: Arc<Engine>, rx: Receiver<Input>) {
    thread::Builder::new()
        .name("trace-dispatch".into())
        .spawn(move || {
            for input in rx {
                match input {
                    Input::Mouse(a) => on_mouse(&app, &eng, a),
                    Input::Hotkey(h) => on_hotkey(&app, &eng, h),
                }
            }
        })
        .expect("failed to start dispatcher");
}
