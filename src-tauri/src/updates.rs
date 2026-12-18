//! The app updating itself. The shell asks the public release whether a newer version is out,
//! the UI shows it, and the engine decides nothing here. Nothing in this file holds the engine:
//! it only asks `jobs::working()` whether a build, a Proving run or an Orchestrator turn is in
//! flight, and the download runs with no lock held.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;

use crate::jobs;

/// How long after a check the next one is due: about once a day.
const CHECK_EVERY_SECS: u64 = 24 * 60 * 60;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Available {
    pub version: String,
    pub notes: Option<String>,
    /// The person said "not now" to this version. A newer one is offered again.
    pub declined: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Downloading,
    /// Downloaded and checked, waiting for the current work to finish before restarting.
    Waiting,
    Restarting,
}

/// What Settings and the notice show.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct UpdateView {
    pub current: String,
    pub last_checked: Option<u64>,
    pub phase: Phase,
    pub available: Option<Available>,
    /// A plain sentence (what happened, that nothing changed, the fix) for the last check or install that failed.
    pub error: Option<String>,
    /// A build, a Proving run or an Orchestrator turn is running, so an install waits for it.
    pub working: bool,
}

/// What is kept between runs.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Saved {
    pub last_checked: Option<u64>,
    pub declined: Option<String>,
}

impl Saved {
    /// A missing or unreadable file is a first run, never an error.
    pub fn load(path: &Path) -> Saved {
        std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Ok(text) = serde_json::to_string(self) {
            let _ = std::fs::write(path, text);
        }
    }
}

/// Why a check or an install did not work, as far as the person can do something about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failure {
    Offline,
    Signature,
    Other,
}

pub fn plain_check_error(why: Failure) -> String {
    match why {
        Failure::Offline => "Could not check for a new version because GitHub could not be reached. Nothing has changed. Fix: check your internet connection, then press Check now.",
        Failure::Signature => "The new version's signature could not be checked, so it was not offered. Nothing has changed. Fix: try Check now again later.",
        Failure::Other => "Could not check for a new version. Nothing has changed. Fix: try Check now again in a few minutes.",
    }
    .to_string()
}

pub fn plain_install_error(why: Failure) -> String {
    match why {
        Failure::Offline => "Could not download the new version because GitHub could not be reached. Nothing has changed. Fix: check your internet connection, then press Install again.",
        Failure::Signature => "The download did not match its signature, so it was not installed. Nothing has changed. Fix: press Install again later. If it keeps happening, download Factory again from the website.",
        Failure::Other => "Could not install the new version. Nothing has changed. Fix: press Install again, or download Factory again from the website.",
    }
    .to_string()
}

fn failure_of(e: &tauri_plugin_updater::Error) -> Failure {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Reqwest(_) | E::Network(_) => Failure::Offline,
        E::Minisign(_) | E::Base64(_) | E::SignatureUtf8(_) | E::SignedVersionMismatch { .. } | E::MissingSignedVersion => Failure::Signature,
        _ => Failure::Other,
    }
}

/// A release newer than the running app: its version and notes.
pub type Found = (String, Option<String>);

/// The rules, with no Tauri in them.
#[derive(Debug)]
pub struct UpdateState {
    current: String,
    last_checked: Option<u64>,
    /// The last try since launch, good or not (not kept): a failed check is tried again in a day too, not every clock tick.
    last_attempt: Option<u64>,
    declined: Option<String>,
    available: Option<Found>,
    phase: Phase,
    error: Option<String>,
}

impl UpdateState {
    pub fn new(current: &str, saved: Saved) -> Self {
        Self { current: current.into(), last_checked: saved.last_checked, last_attempt: None, declined: saved.declined, available: None, phase: Phase::Idle, error: None }
    }

    pub fn saved(&self) -> Saved {
        Saved { last_checked: self.last_checked, declined: self.declined.clone() }
    }

    /// At every launch (what was found is not kept) and then about once a day.
    pub fn due(&self, now: u64) -> bool {
        self.phase == Phase::Idle && self.last_attempt.map_or(true, |t| now.saturating_sub(t) >= CHECK_EVERY_SECS)
    }

    /// False while a check or an install is already going.
    pub fn begin_check(&mut self) -> bool {
        if self.phase != Phase::Idle {
            return false;
        }
        self.phase = Phase::Checking;
        true
    }

    /// A failed check leaves what was known as it was and says so in words.
    pub fn finish_check(&mut self, now: u64, result: Result<Option<Found>, Failure>) {
        self.phase = Phase::Idle;
        self.last_attempt = Some(now);
        match result {
            Ok(found) => {
                self.last_checked = Some(now);
                self.error = None;
                self.available = found;
            }
            Err(why) => self.error = Some(plain_check_error(why)),
        }
    }

    /// "Not now" for this version only.
    pub fn decline(&mut self, version: &str) {
        if self.available.as_ref().is_some_and(|(v, _)| v == version) {
            self.declined = Some(version.into());
        }
    }

    /// Install was pressed: false when there is nothing to install or something is already going.
    pub fn begin_install(&mut self) -> bool {
        if self.phase != Phase::Idle || self.available.is_none() {
            return false;
        }
        self.phase = Phase::Downloading;
        self.error = None;
        true
    }

    /// The download is checked and ready: restart now, or say that it waits for the work.
    pub fn downloaded(&mut self, working: bool) {
        self.phase = if working { Phase::Waiting } else { Phase::Restarting };
    }

    /// The work ended while waiting.
    pub fn work_ended(&mut self) -> bool {
        let waiting = self.phase == Phase::Waiting;
        if waiting {
            self.phase = Phase::Restarting;
        }
        waiting
    }

    /// An install that failed leaves the app as it was.
    pub fn install_failed(&mut self, why: Failure) {
        self.phase = Phase::Idle;
        self.error = Some(plain_install_error(why));
    }

    pub fn view(&self, working: bool) -> UpdateView {
        UpdateView {
            current: self.current.clone(),
            last_checked: self.last_checked,
            phase: self.phase,
            available: self.available.as_ref().map(|(version, notes)| Available {
                version: version.clone(),
                notes: notes.clone(),
                declined: self.declined.as_deref() == Some(version.as_str()),
            }),
            error: self.error.clone(),
            working,
        }
    }
}

/// The shell's one copy: the rules, where they are kept, and the update that was found.
pub struct Updates {
    state: Mutex<UpdateState>,
    file: PathBuf,
    found: Mutex<Option<tauri_plugin_updater::Update>>,
}

impl Updates {
    pub fn new(current: &str, dir: &Path) -> Self {
        let file = dir.join("updates.json");
        Self { state: Mutex::new(UpdateState::new(current, Saved::load(&file))), file, found: Mutex::new(None) }
    }

    fn with<T>(&self, app: &AppHandle, f: impl FnOnce(&mut UpdateState) -> T) -> T {
        let mut state = self.state.lock().unwrap();
        let out = f(&mut state);
        state.saved().save(&self.file);
        let _ = app.emit("update-status", state.view(jobs::working()));
        out
    }

    fn view(&self) -> UpdateView {
        self.state.lock().unwrap().view(jobs::working())
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Ask the public release. Never holds a lock while the network answers.
async fn check(app: &AppHandle) {
    let updates = app.state::<Updates>();
    if !updates.with(app, |s| s.begin_check()) {
        return;
    }
    let result = match app.updater() {
        Ok(updater) => updater.check().await,
        Err(e) => Err(e),
    };
    let outcome = match result {
        Ok(Some(update)) => {
            let found = (update.version.clone(), update.body.clone());
            *updates.found.lock().unwrap() = Some(update);
            Ok(Some(found))
        }
        Ok(None) => {
            *updates.found.lock().unwrap() = None;
            Ok(None)
        }
        Err(e) => Err(failure_of(&e)),
    };
    updates.with(app, |s| s.finish_check(now(), outcome));
}

/// Download (the signature is checked as it is read), then wait for the work to finish, then
/// install and restart. Runs on a thread of its own.
fn install_in_background(app: AppHandle) {
    std::thread::spawn(move || {
        let updates = app.state::<Updates>();
        let Some(update) = updates.found.lock().unwrap().clone() else {
            updates.with(&app, |s| s.install_failed(Failure::Other));
            return;
        };
        let bytes = tauri::async_runtime::block_on(update.download(|_, _| {}, || {}));
        let bytes = match bytes {
            Ok(b) => b,
            Err(e) => {
                updates.with(&app, |s| s.install_failed(failure_of(&e)));
                return;
            }
        };
        updates.with(&app, |s| s.downloaded(jobs::working()));
        while jobs::working() {
            std::thread::sleep(Duration::from_secs(5));
        }
        // Work may have started again since the last look: go on only when nothing runs.
        while jobs::working() {
            std::thread::sleep(Duration::from_secs(5));
        }
        updates.with(&app, |s| s.work_ended());
        match update.install(bytes) {
            Ok(()) => app.restart(),
            Err(e) => updates.with(&app, |s| s.install_failed(failure_of(&e))),
        }
    });
}

/// At launch and about once a day. A pass that is not due does nothing.
pub fn spawn_clock(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        loop {
            let due = app.state::<Updates>().state.lock().unwrap().due(now());
            if due {
                tauri::async_runtime::block_on(check(&app));
            }
            std::thread::sleep(Duration::from_secs(10 * 60));
        }
    });
}

#[tauri::command(async)]
pub fn update_status(updates: State<Updates>) -> UpdateView {
    updates.view()
}

/// Check now, off the UI thread, and say how it went.
#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Result<UpdateView, String> {
    check(&app).await;
    Ok(app.state::<Updates>().view())
}

/// Start the download in the background. The UI hears `update-status` as it moves on.
#[tauri::command(async)]
pub fn install_update(app: AppHandle, updates: State<Updates>) -> UpdateView {
    if updates.with(&app, |s| s.begin_install()) {
        install_in_background(app.clone());
    }
    updates.view()
}

/// "Not now" for a version.
#[tauri::command(async)]
pub fn decline_update(app: AppHandle, updates: State<Updates>, version: String) -> UpdateView {
    updates.with(&app, |s| s.decline(&version));
    updates.view()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> UpdateState {
        UpdateState::new("0.1.0-beta.2", Saved::default())
    }

    fn found(v: &str) -> Result<Option<Found>, Failure> {
        Ok(Some((v.into(), Some("Fixes the board.".into()))))
    }

    #[test]
    fn checks_at_launch_and_then_about_once_a_day() {
        let mut s = state();
        assert!(s.due(1_000));
        assert!(s.begin_check());
        s.finish_check(1_000, Ok(None));
        assert!(!s.due(1_000 + CHECK_EVERY_SECS - 1));
        assert!(s.due(1_000 + CHECK_EVERY_SECS));
    }

    #[test]
    fn a_restart_checks_at_once_however_recent_the_last_check_was() {
        let s = UpdateState::new("0.1.0-beta.2", Saved { last_checked: Some(1_000), declined: None });
        assert!(s.due(1_001));
        assert_eq!(s.view(false).last_checked, Some(1_000));
    }

    #[test]
    fn a_failed_check_is_not_tried_again_before_a_day_is_out() {
        let mut s = state();
        s.begin_check();
        s.finish_check(1_000, Err(Failure::Offline));
        assert!(!s.due(1_000 + 600));
        assert!(s.due(1_000 + CHECK_EVERY_SECS));
    }

    #[test]
    fn a_check_found_a_newer_version_with_its_notes() {
        let mut s = state();
        s.begin_check();
        s.finish_check(5, found("0.1.0-beta.3"));
        let view = s.view(false);
        assert_eq!(view.available, Some(Available { version: "0.1.0-beta.3".into(), notes: Some("Fixes the board.".into()), declined: false }));
        assert_eq!(view.last_checked, Some(5));
        assert_eq!(view.error, None);
    }

    #[test]
    fn up_to_date_offers_nothing() {
        let mut s = state();
        s.begin_check();
        s.finish_check(5, Ok(None));
        assert_eq!(s.view(false).available, None);
        assert_eq!(s.view(false).last_checked, Some(5));
    }

    #[test]
    fn a_failed_check_leaves_everything_as_it_was_and_says_what_to_do() {
        let mut s = state();
        s.begin_check();
        s.finish_check(5, found("0.1.0-beta.3"));
        s.begin_check();
        s.finish_check(99, Err(Failure::Offline));
        let view = s.view(false);
        assert_eq!(view.last_checked, Some(5), "a failed check is not a check");
        assert!(view.available.is_some());
        let error = view.error.unwrap();
        assert!(error.contains("Nothing has changed") && error.contains("Fix:"), "{error}");
        assert_eq!(view.phase, Phase::Idle);
        // A later good check clears the message.
        s.begin_check();
        s.finish_check(100, Ok(None));
        assert_eq!(s.view(false).error, None);
    }

    #[test]
    fn a_failure_is_never_a_stack_trace() {
        for why in [Failure::Offline, Failure::Signature, Failure::Other] {
            for text in [plain_check_error(why), plain_install_error(why)] {
                assert!(text.contains("Nothing has changed") && text.contains("Fix:"), "{text}");
                assert!(!text.contains("::") && !text.contains("Error("), "{text}");
            }
        }
    }

    #[test]
    fn a_declined_version_is_not_offered_again_until_a_newer_one_appears() {
        let mut s = state();
        s.begin_check();
        s.finish_check(5, found("0.1.0-beta.3"));
        s.decline("0.1.0-beta.3");
        assert!(s.view(false).available.unwrap().declined);
        // Checked again: the same version is still declined.
        s.begin_check();
        s.finish_check(6, found("0.1.0-beta.3"));
        assert!(s.view(false).available.unwrap().declined);
        // A newer one is offered.
        s.begin_check();
        s.finish_check(7, found("0.1.0-beta.4"));
        assert!(!s.view(false).available.unwrap().declined);
    }

    #[test]
    fn declining_a_version_that_is_not_offered_is_ignored() {
        let mut s = state();
        s.begin_check();
        s.finish_check(5, found("0.1.0-beta.3"));
        s.decline("9.9.9");
        assert!(!s.view(false).available.unwrap().declined);
    }

    #[test]
    fn install_restarts_at_once_when_no_work_is_running() {
        let mut s = state();
        s.begin_check();
        s.finish_check(5, found("0.1.0-beta.3"));
        assert!(s.begin_install());
        assert_eq!(s.view(false).phase, Phase::Downloading);
        s.downloaded(false);
        assert_eq!(s.view(false).phase, Phase::Restarting);
    }

    #[test]
    fn install_waits_for_the_work_and_then_goes_by_itself() {
        let mut s = state();
        s.begin_check();
        s.finish_check(5, found("0.1.0-beta.3"));
        s.begin_install();
        s.downloaded(true);
        assert_eq!(s.view(false).phase, Phase::Waiting);
        assert!(s.work_ended());
        assert_eq!(s.view(false).phase, Phase::Restarting);
        assert!(!s.work_ended(), "only a waiting install goes on");
    }

    #[test]
    fn a_failed_install_leaves_the_app_as_it_was() {
        let mut s = state();
        s.begin_check();
        s.finish_check(5, found("0.1.0-beta.3"));
        s.begin_install();
        s.install_failed(Failure::Signature);
        let view = s.view(false);
        assert_eq!(view.phase, Phase::Idle);
        assert!(view.available.is_some(), "it can be tried again");
        assert!(view.error.unwrap().contains("signature"));
    }

    #[test]
    fn nothing_starts_twice_and_nothing_installs_without_an_update() {
        let mut s = state();
        assert!(!s.begin_install());
        assert!(s.begin_check());
        assert!(!s.begin_check());
        s.finish_check(5, found("0.1.0-beta.3"));
        assert!(s.begin_install());
        assert!(!s.begin_install());
        assert!(!s.begin_check());
        assert!(!s.due(u64::MAX));
    }

    #[test]
    fn what_was_declined_and_when_it_last_checked_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("factory-updates-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("updates.json");
        assert_eq!(Saved::load(&file), Saved::default(), "no file is a first run");
        let mut s = state();
        s.begin_check();
        s.finish_check(5, found("0.1.0-beta.3"));
        s.decline("0.1.0-beta.3");
        s.saved().save(&file);
        let again = UpdateState::new("0.1.0-beta.2", Saved::load(&file));
        assert_eq!(again.saved(), Saved { last_checked: Some(5), declined: Some("0.1.0-beta.3".into()) });
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(Saved::load(&file), Saved::default(), "a damaged file is a first run");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
