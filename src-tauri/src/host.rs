//! What every part of the shell shares: the one engine and the way its events reach the UI.

use std::ops::{Deref, DerefMut};
use std::sync::{Mutex, MutexGuard};

use factory_board_engine::{Engine, Event, Factories};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

/// The Factories, reached as the open Factory's engine. Hold the guard only briefly: never
/// across an agent run, a Check or a pull.
pub struct AppEngine(Mutex<Factories>);

/// The open Factory's `Engine`, held through the lock on `Factories`.
pub struct OpenEngine<'a>(MutexGuard<'a, Factories>);

impl Deref for OpenEngine<'_> {
    type Target = Engine;
    fn deref(&self) -> &Engine {
        self.0.engine()
    }
}

impl DerefMut for OpenEngine<'_> {
    fn deref_mut(&mut self) -> &mut Engine {
        self.0.engine_mut()
    }
}

impl AppEngine {
    pub fn new(factories: Factories) -> Self {
        Self(Mutex::new(factories))
    }

    /// The Factories themselves, for what is above one board (adding a Codebase).
    pub fn factories(&self) -> MutexGuard<'_, Factories> {
        self.0.lock().unwrap()
    }

    pub fn lock(&self) -> OpenEngine<'_> {
        OpenEngine(self.0.lock().unwrap())
    }

    /// The Factories themselves, for the commands that list, switch and make them.
    pub fn factories(&self) -> MutexGuard<'_, Factories> {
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
