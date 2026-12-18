mod engine;
mod input;

use engine::{Engine, Mode, PlayOpts};
use std::sync::{mpsc, Arc};
use tauri::{AppHandle, Manager, State};
use trace_core::{Recording, Summary};

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[tauri::command]
fn get_mode(eng: State<'_, Arc<Engine>>) -> Mode {
    eng.mode()
}

#[tauri::command]
fn list_recordings(eng: State<'_, Arc<Engine>>) -> Result<Vec<Summary>, String> {
    eng.store.list().map_err(err)
}

#[tauri::command]
fn get_recording(eng: State<'_, Arc<Engine>>, id: String) -> Result<Recording, String> {
    eng.store.load(&id).map_err(err)
}

#[tauri::command]
fn rename_recording(eng: State<'_, Arc<Engine>>, id: String, name: String) -> Result<(), String> {
    eng.store.rename(&id, &name).map_err(err)
}

#[tauri::command]
fn delete_recording(eng: State<'_, Arc<Engine>>, id: String) -> Result<(), String> {
    eng.store.delete(&id).map_err(err)
}

/// Keeps the F9 hotkey in sync with whatever is selected in the UI.
#[tauri::command]
fn set_selection(eng: State<'_, Arc<Engine>>, id: Option<String>, opts: PlayOpts) {
    eng.set_selection(id, opts);
}

#[tauri::command]
fn start_recording(
    app: AppHandle,
    eng: State<'_, Arc<Engine>>,
    delay_s: u32,
) -> Result<(), String> {
    engine::start_record(&app, &eng, delay_s)
}

#[tauri::command]
fn start_playback(
    app: AppHandle,
    eng: State<'_, Arc<Engine>>,
    id: String,
    opts: PlayOpts,
) -> Result<(), String> {
    engine::start_play(&app, &eng, &id, opts)
}

#[tauri::command]
fn stop(app: AppHandle, eng: State<'_, Arc<Engine>>) {
    engine::stop_any(&app, &eng);
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?.join("recordings");
            let eng = Arc::new(Engine::new(trace_core::Store::new(dir)?));
            app.manage(eng.clone());

            let (tx, rx) = mpsc::channel();
            input::listen(tx);
            engine::spawn_dispatcher(app.handle().clone(), eng, rx);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_mode,
            list_recordings,
            get_recording,
            rename_recording,
            delete_recording,
            set_selection,
            start_recording,
            start_playback,
            stop,
        ])
        .run(tauri::generate_context!())
        .expect("error while running trace");
}
