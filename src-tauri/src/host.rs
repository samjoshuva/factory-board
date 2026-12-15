//! What every part of the shell shares: the one engine and the way its events reach the UI.

use std::sync::{Mutex, MutexGuard};

use factory_board_engine::{Engine, Event};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

/// The one engine. Hold the guard only briefly: never across an agent run, a Check or a pull.
pub struct AppEngine(Mutex<Engine>);

impl AppEngine {
    pub fn new(engine: Engine) -> Self {
        Self(Mutex::new(engine))
    }

    pub fn lock(&self) -> MutexGuard<'_, Engine> {
        self.0.lock().unwrap()
    }
}

/// Raise a native notification for a `needs_you` event (the engine says it once per card
/// entering Needs you or Failed) and for a pause at Claude's usage limit (once a pause).
pub fn notify(app: &AppHandle, event: &Event) {
    if let Event::NeedsYou { card, reason } = event {
        let _ = app.notification().builder().title(format!("Card #{card} needs you")).body(reason).show();
    }
    if let Event::UsagePaused { .. } = event {
        let body = "Nothing is lost. Work carries on by itself when the limit resets.";
        let _ = app.notification().builder().title("Claude's usage limit is reached").body(body).show();
    }
}

/// Send an engine event to the UI on `run-event`, and notify if it needs the founder. The
/// shell decides nothing here: it only forwards.
pub fn publish(app: &AppHandle, event: &Event) {
    let _ = app.emit("run-event", event);
    notify(app, event);
}

pub fn publish_all(app: &AppHandle, events: &[Event]) {
    for event in events {
        publish(app, event);
    }
}
