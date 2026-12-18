//! The only file that talks to the OS input stack.
//! Windows: global low-level hooks (capture) + SendInput (replay), through `rdev`.
//! Other platforms get a harmless stub so the project still type-checks anywhere.

use std::sync::mpsc::Sender;
use trace_core::Action;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hotkey {
    /// F8 - start / stop recording
    Record,
    /// F9 - replay the selected trace
    Play,
    /// F10 - stop anything that is running
    Stop,
}

#[derive(Debug, Clone, Copy)]
pub enum Input {
    Mouse(Action),
    Hotkey(Hotkey),
}

pub fn listen(tx: Sender<Input>) {
    imp::listen(tx)
}

pub fn simulate(action: &Action) -> Result<(), String> {
    imp::simulate(action)
}

#[cfg(windows)]
mod imp {
    use super::{Hotkey, Input};
    use rdev::{EventType, Key};
    use std::sync::mpsc::Sender;
    use trace_core::{Action, Button};

    fn from_rdev(b: rdev::Button) -> Option<Button> {
        match b {
            rdev::Button::Left => Some(Button::Left),
            rdev::Button::Right => Some(Button::Right),
            rdev::Button::Middle => Some(Button::Middle),
            rdev::Button::Unknown(_) => None,
        }
    }

    fn to_rdev(b: Button) -> rdev::Button {
        match b {
            Button::Left => rdev::Button::Left,
            Button::Right => rdev::Button::Right,
            Button::Middle => rdev::Button::Middle,
        }
    }

    pub fn listen(tx: Sender<Input>) {
        std::thread::Builder::new()
            .name("trace-input-hook".into())
            .spawn(move || {
                // The hook callback runs inside the OS input path: do nothing but forward.
                let result = rdev::listen(move |ev| {
                    let input = match ev.event_type {
                        EventType::MouseMove { x, y } => Some(Input::Mouse(Action::Move { x, y })),
                        EventType::ButtonPress(b) => {
                            from_rdev(b).map(|b| Input::Mouse(Action::Down { b }))
                        }
                        EventType::ButtonRelease(b) => {
                            from_rdev(b).map(|b| Input::Mouse(Action::Up { b }))
                        }
                        EventType::Wheel { delta_x, delta_y } => {
                            Some(Input::Mouse(Action::Wheel {
                                dx: delta_x,
                                dy: delta_y,
                            }))
                        }
                        EventType::KeyPress(Key::F8) => Some(Input::Hotkey(Hotkey::Record)),
                        EventType::KeyPress(Key::F9) => Some(Input::Hotkey(Hotkey::Play)),
                        EventType::KeyPress(Key::F10) => Some(Input::Hotkey(Hotkey::Stop)),
                        _ => None,
                    };
                    if let Some(i) = input {
                        let _ = tx.send(i);
                    }
                });
                if let Err(e) = result {
                    eprintln!("trace: input listener stopped: {e:?}");
                }
            })
            .expect("failed to start the input hook thread");
    }

    pub fn simulate(action: &Action) -> Result<(), String> {
        let ev = match *action {
            Action::Move { x, y } => EventType::MouseMove { x, y },
            Action::Down { b } => EventType::ButtonPress(to_rdev(b)),
            Action::Up { b } => EventType::ButtonRelease(to_rdev(b)),
            Action::Wheel { dx, dy } => EventType::Wheel {
                delta_x: dx,
                delta_y: dy,
            },
        };
        rdev::simulate(&ev).map_err(|e| format!("{e:?}"))
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Input;
    use std::sync::mpsc::Sender;
    use trace_core::Action;

    pub fn listen(_tx: Sender<Input>) {
        eprintln!("trace: global input capture is only implemented for Windows");
    }

    pub fn simulate(_action: &Action) -> Result<(), String> {
        Err("input replay is only implemented for Windows".into())
    }
}
