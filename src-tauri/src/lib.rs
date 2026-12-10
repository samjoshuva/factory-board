//! Thin Tauri shell. It owns no behaviour: it holds one `Engine` and exposes
//! `dispatch`, `board_state` and `morning_review` to the UI. Real adapters replace the
//! fakes here as later tickets land (store is real; GitHub is a local stand-in).

mod claude_runner;
mod clone;
pub mod gate_hook;
mod file_store;
mod gh_cli;
mod git_worktrees;
mod keychain;
mod local_repos;
mod oauth_http;
mod proof_folder;
mod repo_files;

use std::sync::{Arc, Mutex};

use factory_board_engine::fakes::Fakes;
use factory_board_engine::auth::{GithubAuthService, GithubAuthStatus, LoginPoll, LoginStart};
use factory_board_engine::{
    Activity, AutopilotStatus, BoardState, CardPage, Command, Engine, Event, GateDecision, ImportFilter, Kanban,
    MorningReview, RepoLabel, SpecProgress, SyncStatus, TimelineEntry,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

use claude_runner::ClaudeRunner;
use file_store::{FileStore, LocalIssues};
use gh_cli::GhCli;
use git_worktrees::GitWorktrees;

struct AppEngine(Mutex<Engine>);

/// What the sidebar shows about sync. Kept outside the engine lock so it can be read while a
/// pass is running (a pass holds the engine for as long as GitHub takes to answer).
#[derive(Clone, serde::Serialize)]
struct SyncSnapshot {
    status: SyncStatus,
    syncing: bool,
    /// The connected repo, or none (the sidebar then says Not connected).
    repo: Option<String>,
    filter: ImportFilter,
}

#[derive(Default)]
struct SyncShared(Mutex<Option<SyncSnapshot>>);

static SYNC_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn snapshot_of(engine: &Engine, syncing: bool) -> SyncSnapshot {
    let github = &engine.state().github;
    SyncSnapshot {
        status: engine.sync_status(),
        syncing,
        repo: github.repo.clone(),
        filter: github.import_filter.clone(),
    }
}

fn announce_sync(app: &AppHandle, snapshot: SyncSnapshot) {
    *app.state::<SyncShared>().0.lock().unwrap() = Some(snapshot.clone());
    let _ = app.emit("sync-status", snapshot);
}

/// One pull through the same path as the `Sync` command (failures are recorded in the board by
/// the engine), then tell the UI. The background loop and `sync_now` both come here. A pass
/// already running is not doubled; its snapshot comes back instead.
fn run_sync_pass(app: &AppHandle) -> SyncSnapshot {
    use std::sync::atomic::Ordering;
    let shared = app.state::<SyncShared>();
    if SYNC_BUSY.swap(true, Ordering::SeqCst) {
        let current = shared.0.lock().unwrap().clone();
        return current.unwrap_or_else(|| snapshot_of(&app.state::<AppEngine>().0.lock().unwrap(), true));
    }
    let last = shared.0.lock().unwrap().clone();
    if let Some(mut s) = last {
        s.syncing = true;
        announce_sync(app, s);
    }
    let engine = app.state::<AppEngine>();
    let snapshot = {
        let mut engine = engine.0.lock().unwrap();
        if engine.state().github.repo.is_some() {
            if let Ok(events) = engine.dispatch(Command::Sync) {
                for e in &events {
                    publish(app, e);
                }
            }
        }
        snapshot_of(&engine, false)
    };
    SYNC_BUSY.store(false, Ordering::SeqCst);
    announce_sync(app, snapshot.clone());
    snapshot
}

#[tauri::command]
fn sync_status(app: AppHandle, engine: State<AppEngine>, shared: State<SyncShared>) -> SyncSnapshot {
    if let Some(s) = shared.0.lock().unwrap().clone() {
        return s;
    }
    let _ = &app;
    snapshot_of(&engine.0.lock().unwrap(), false)
}

/// Run one pull now, off the UI thread, and return how it went.
#[tauri::command]
async fn sync_now(app: AppHandle) -> Result<SyncSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || run_sync_pass(&app)).await.map_err(|e| e.to_string())
}

/// Labels of the repo with open issue counts, from the last full pull (no network).
#[tauri::command]
fn repo_labels(engine: State<AppEngine>) -> Vec<RepoLabel> {
    engine.0.lock().unwrap().repo_labels()
}

/// How many new cards a filter would import, from the last full pull (no network).
#[tauri::command]
fn import_preview(engine: State<AppEngine>, filter: ImportFilter) -> Option<usize> {
    engine.0.lock().unwrap().import_preview(&filter)
}

/// Send an engine event to the UI on `run-event`. A `needs_you` event also raises a native
/// notification (the engine says it once per card entering Needs you or Failed). The shell decides
/// nothing here: it only forwards.
fn publish(app: &AppHandle, event: &Event) {
    let _ = app.emit("run-event", event);
    if let Event::NeedsYou { card, reason } = event {
        let _ = app
            .notification()
            .builder()
            .title(format!("Card #{card} needs you"))
            .body(reason)
            .show();
    }
}

#[tauri::command]
fn dispatch(app: AppHandle, engine: State<AppEngine>, command: Command) -> Result<Vec<Event>, String> {
    let events = engine.0.lock().unwrap().dispatch(command).map_err(|e| e.to_string())?;
    // The UI gets the events as the return value; the notice is the shell's alone.
    for e in events.iter().filter(|e| matches!(e, Event::NeedsYou { .. })) {
        if let Event::NeedsYou { card, reason } = e {
            let _ = app.notification().builder().title(format!("Card #{card} needs you")).body(reason).show();
        }
    }
    Ok(events)
}

/// What the connect dialog needs to know about a folder: its GitHub remote (as `owner/name`) and
/// whether it already has a valid project file. Read-only.
#[derive(serde::Serialize)]
struct RepoInspection {
    github: Option<String>,
    has_config: bool,
    config_error: Option<String>,
}

pub(crate) fn github_slug(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let rest = url
        .strip_prefix("git@github.com:")
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))
        .or_else(|| url.strip_prefix("https://github.com/"))
        .or_else(|| url.strip_prefix("http://github.com/"))?;
    let mut parts = rest.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    (!owner.is_empty() && !name.is_empty() && parts.next().is_none()).then(|| format!("{owner}/{name}"))
}

#[tauri::command]
fn inspect_repo(engine: State<AppEngine>, folder: String) -> Result<RepoInspection, String> {
    let path = std::path::Path::new(folder.trim());
    if !path.is_dir() {
        return Err(format!("{} is not a folder on this computer. Check the path and try again.", folder.trim()));
    }
    let out = std::process::Command::new("git")
        .args(["-C", folder.trim(), "remote", "get-url", "origin"])
        .output()
        .map_err(|e| format!("could not run git ({e}). Install git and try again."))?;
    let github = out.status.success().then(|| github_slug(&String::from_utf8_lossy(&out.stdout))).flatten();
    let has_config = path.join("factory.toml").is_file();
    let config_error = if has_config {
        engine.0.lock().unwrap().project_config(folder.trim()).err().map(|e| e.to_string())
    } else {
        None
    };
    Ok(RepoInspection { github, has_config, config_error })
}

#[tauri::command]
fn read_config(engine: State<AppEngine>, folder: String) -> Result<factory_board_engine::ConfigFile, String> {
    engine.0.lock().unwrap().config_file(folder.trim()).map_err(|e| e.to_string())
}

#[tauri::command]
fn check_config(engine: State<AppEngine>, text: String) -> Vec<String> {
    engine.0.lock().unwrap().config_problems(&text)
}

#[cfg(test)]
mod inspect_tests {
    use super::github_slug;

    #[test]
    fn reads_the_owner_and_name_from_common_remote_forms() {
        for url in [
            "https://github.com/samjoshuva/factory-board.git\n",
            "git@github.com:samjoshuva/factory-board.git",
            "ssh://git@github.com/samjoshuva/factory-board",
            "https://github.com/samjoshuva/factory-board/",
        ] {
            assert_eq!(github_slug(url).as_deref(), Some("samjoshuva/factory-board"), "{url}");
        }
        assert_eq!(github_slug("https://gitlab.com/a/b.git"), None);
        assert_eq!(github_slug("https://github.com/only-owner"), None);
    }
}

/// The repos the founder can choose from, filtered by `query`. Read-only. Runs off the UI
/// thread: it makes up to three GitHub calls.
#[tauri::command]
async fn list_repos(app: AppHandle, query: Option<String>) -> Result<Vec<factory_board_engine::RepoChoice>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppEngine>().0.lock().unwrap().list_repos(query.as_deref()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Clones of `full_name` already on this computer: a bounded, read-only look at the usual
/// project folders, matching each repo's origin.
#[tauri::command]
async fn find_local_clones(full_name: String) -> Result<Vec<local_repos::LocalClone>, String> {
    let home = home_dir()?;
    tauri::async_runtime::spawn_blocking(move || {
        local_repos::find_clones(&full_name, &local_repos::default_roots(&home), &github_slug)
    })
    .await
    .map_err(|e| e.to_string())
}

fn home_dir() -> Result<std::path::PathBuf, String> {
    std::env::var_os("HOME").map(std::path::PathBuf::from).ok_or_else(|| "Could not find your home folder.".to_string())
}

/// Where Clone puts repos unless the founder picks another folder.
#[tauri::command]
fn default_clone_parent() -> Result<String, String> {
    Ok(home_dir()?.join("factory-board").join("repos").to_string_lossy().into_owned())
}

/// The native folder picker. `None` when the founder cancels. The dialog is opened from Rust,
/// so the window needs no dialog permission of its own.
#[tauri::command]
async fn choose_folder(app: AppHandle, start: Option<String>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = app.dialog().file().set_title("Choose a folder");
        if let Some(dir) = start.filter(|s| std::path::Path::new(s).is_dir()) {
            dialog = dialog.set_directory(dir);
        }
        dialog.blocking_pick_folder().map(|p| p.to_string())
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Clone, serde::Serialize)]
struct CloneProgress {
    full_name: String,
    stage: String,
    percent: Option<u8>,
}

/// Clone `full_name` into `<dest_parent>/<name>` as the founder, in the background. Progress
/// arrives on `clone-progress`. Refuses a folder that already has files in it. Resolves with the
/// new folder's path.
#[tauri::command]
async fn clone_repo(
    app: AppHandle,
    gh: State<'_, Arc<GhCli>>,
    job: State<'_, Arc<clone::CloneJob>>,
    full_name: String,
    dest_parent: Option<String>,
) -> Result<String, String> {
    let (_, name) = clone::valid_slug(&full_name)
        .ok_or_else(|| format!("{full_name} is not a GitHub repo name like owner/name."))?;
    let parent = match dest_parent.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => std::path::PathBuf::from(p),
        None => std::path::PathBuf::from(default_clone_parent()?),
    };
    if !parent.is_absolute() {
        return Err("Choose a folder by its full path.".to_string());
    }
    let dest = clone::destination(&parent, name)?;
    std::fs::create_dir_all(&parent).map_err(|e| format!("Could not create {}. {e}", parent.display()))?;
    let cancel = job.begin().ok_or("A clone is already running. Wait for it, or cancel it first.")?;
    let token = gh.token();
    let (job, name_for_events, path) = ((*job).clone(), full_name.clone(), dest.clone());
    let result = tauri::async_runtime::spawn_blocking(move || {
        let outcome = clone::run_clone(&name_for_events, &path, token.as_deref(), &cancel, &mut |stage, percent| {
            let _ = app.emit(
                "clone-progress",
                CloneProgress { full_name: name_for_events.clone(), stage: stage.to_string(), percent },
            );
        });
        job.end();
        outcome
    })
    .await
    .map_err(|e| e.to_string())?;
    result.map(|_| dest.to_string_lossy().into_owned())
}

/// Stop the running clone and remove what it had written.
#[tauri::command]
fn cancel_clone(job: State<Arc<clone::CloneJob>>) -> bool {
    job.cancel()
}

/// Who the board acts as on GitHub. Answered from the shared auth service, not the engine, so
/// asking `gh` who it is never holds up the board.
#[tauri::command]
fn github_auth_status(auth: State<Arc<GithubAuthService>>) -> GithubAuthStatus {
    auth.status()
}

/// Start Sign in with GitHub: returns the one-time code to type on GitHub.
#[tauri::command]
fn github_login_start(auth: State<Arc<GithubAuthService>>) -> Result<LoginStart, String> {
    auth.start().map_err(|e| e.to_string())
}

/// Poll the sign-in once. The network call happens here, outside the engine lock.
#[tauri::command]
fn github_login_poll(auth: State<Arc<GithubAuthService>>) -> Result<LoginPoll, String> {
    auth.poll().map_err(|e| e.to_string())
}

#[tauri::command]
fn github_login_cancel(auth: State<Arc<GithubAuthService>>) {
    auth.cancel();
}

/// Remove the OAuth token from the Keychain. The gh login is untouched.
#[tauri::command]
fn github_sign_out(auth: State<Arc<GithubAuthService>>) -> Result<GithubAuthStatus, String> {
    auth.sign_out().map_err(|e| e.to_string())?;
    Ok(auth.status())
}

/// Save the OAuth App's public client id (empty clears it).
#[tauri::command]
fn set_github_client_id(engine: State<AppEngine>, client_id: String) -> Result<(), String> {
    engine
        .0
        .lock()
        .unwrap()
        .dispatch(Command::SetGithubClientId { client_id })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Open a page in the founder's browser. Only the few GitHub pages the board links to are
/// allowed (the device-code page, app settings, the setup steps), all on github.com over HTTPS.
#[tauri::command]
fn open_in_browser(url: String) -> Result<(), String> {
    let allowed = [
        "https://github.com/login/device",
        "https://github.com/settings/applications",
        "https://github.com/settings/developers",
        "https://github.com/samjoshuva/factory-board#sign-in-with-github",
    ];
    let ok = allowed.iter().any(|a| url == *a || url.strip_prefix(a).is_some_and(|r| r.starts_with('?')));
    if !ok {
        return Err("The board only opens GitHub's sign-in and settings pages from here.".into());
    }
    std::process::Command::new("open").arg(&url).status().map_err(|e| format!("could not open the browser ({e})"))?;
    Ok(())
}

#[tauri::command]
fn board_state(engine: State<AppEngine>) -> BoardState {
    engine.0.lock().unwrap().state().clone()
}

#[tauri::command]
fn morning_review(engine: State<AppEngine>) -> MorningReview {
    engine.0.lock().unwrap().morning_review()
}

/// Record a finished build, then start Proving on it if it ended cleanly.
fn after_run(app: &AppHandle, events: Vec<Event>, card: u64, repo: &str) {
    for e in events {
        publish(app, &e);
    }
    let engine = app.state::<AppEngine>();
    let next = engine.0.lock().unwrap().prepare_follow_up(card, repo);
    // A refusal (no project file, say) leaves the card in Proving, where "Run proving" says why.
    let Ok(Some(prepared)) = next else { return };
    let report = prepared.execute(&mut |e| {
        publish(app, &e);
    });
    let finished = engine.0.lock().unwrap().finish_proving(&prepared, report);
    for e in finished.unwrap_or_default() {
        publish(app, &e);
    }
}

/// Start (or resume) a card's agent run in the background. The engine is held only to check
/// and mark the card running, and again to record the outcome, so the board stays usable
/// while the agent works. Live progress goes to the UI as `run-event` events.
#[tauri::command]
fn start_run(
    app: AppHandle,
    engine: State<AppEngine>,
    card: u64,
    repo: String,
    prompt: Option<String>,
    resume: bool,
) -> Result<(), String> {
    let prepared = engine
        .0
        .lock()
        .unwrap()
        .prepare_run(card, &repo, prompt, resume)
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let report = prepared.execute(&mut |e| {
            publish(&app, &e);
        });
        let engine = app.state::<AppEngine>();
        let finished = engine.0.lock().unwrap().finish_run(&prepared, report);
        if let Ok(events) = finished {
            after_run(&app, events, card, &repo);
        }
    });
    Ok(())
}

/// Run the planning agent on a card in Planning, in the background. Same shape as `start_run`.
#[tauri::command]
fn plan_card(app: AppHandle, engine: State<AppEngine>, card: u64, repo: String) -> Result<(), String> {
    let prepared = engine.0.lock().unwrap().prepare_plan(card, &repo).map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let report = prepared.execute(&mut |e| {
            publish(&app, &e);
        });
        let engine = app.state::<AppEngine>();
        let finished = engine.0.lock().unwrap().finish_plan(&prepared, report);
        if let Ok(events) = finished {
            for e in events {
                publish(&app, &e);
            }
        }
    });
    Ok(())
}

/// Run the Retro in the background. `only_if_due` is the clock-driven tick: nothing happens
/// unless two weeks have passed since the last Retro. Otherwise it is "Run retro now". The
/// result arrives on `run-event` as `retro_finished`. Returns whether a Retro started.
#[tauri::command]
fn run_retro(app: AppHandle, engine: State<AppEngine>, repo: String, only_if_due: bool) -> Result<bool, String> {
    let Some(prepared) = engine.0.lock().unwrap().prepare_retro(&repo, only_if_due).map_err(|e| e.to_string())? else {
        return Ok(false);
    };
    std::thread::spawn(move || {
        let report = prepared.execute(&mut |e| {
            publish(&app, &e);
        });
        let engine = app.state::<AppEngine>();
        let finished = engine.0.lock().unwrap().finish_retro(&prepared, report);
        if let Ok(events) = finished {
            for e in events {
                publish(&app, &e);
            }
        }
    });
    Ok(true)
}

/// Make the changes of a Retro's approved proposals for one project, in the background (an
/// agent run in a worktree). The card that carries them is then an ordinary card: the run's
/// events arrive on `run-event`, and it goes through Proving, review and one pull request.
#[tauri::command]
fn ship_retro_changes(app: AppHandle, engine: State<AppEngine>, retro: u64, repo: String) -> Result<(), String> {
    let (ticket, prepared) = engine.0.lock().unwrap().prepare_ship(retro, &repo).map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let report = prepared.execute(&mut |e| {
            publish(&app, &e);
        });
        let engine = app.state::<AppEngine>();
        let finished = engine.0.lock().unwrap().finish_run(&prepared, report);
        if let Ok(events) = finished {
            after_run(&app, events, ticket, &repo);
        }
    });
    Ok(())
}

/// Run Checks and Proof for a card in Proving, in the background. Same shape as `start_run`.
/// The result arrives on `run-event` as `proving_ended` (and `card_moved` when sent back).
#[tauri::command]
fn run_proving(app: AppHandle, engine: State<AppEngine>, card: u64, repo: String) -> Result<(), String> {
    let prepared = engine.0.lock().unwrap().prepare_proving(card, &repo).map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let report = prepared.execute(&mut |e| {
            publish(&app, &e);
        });
        let engine = app.state::<AppEngine>();
        let finished = engine.0.lock().unwrap().finish_proving(&prepared, report);
        if let Ok(events) = finished {
            for e in events {
                publish(&app, &e);
            }
        }
    });
    Ok(())
}

/// The full text of a stored proof file (a check log), by card, run and name.
#[tauri::command]
fn proof_text(engine: State<AppEngine>, card: u64, run: u32, name: String) -> Result<Option<String>, String> {
    let bytes = engine.0.lock().unwrap().proof_file(card, run, &name).map_err(|e| e.to_string())?;
    Ok(bytes.map(|b| String::from_utf8_lossy(&b).into_owned()))
}

/// The bytes of a stored proof file (a screenshot), by card, run and name.
#[tauri::command]
fn proof_bytes(engine: State<AppEngine>, card: u64, run: u32, name: String) -> Result<Option<Vec<u8>>, String> {
    engine.0.lock().unwrap().proof_file(card, run, &name).map_err(|e| e.to_string())
}

/// The builder: start Building on the top Ready cards whose blockers are closed, up to the
/// concurrency limit, each in the background like `start_run`. Returns the cards it started.
#[tauri::command]
fn run_builder(app: AppHandle, engine: State<AppEngine>, repo: String) -> Result<Vec<u64>, String> {
    let mut engine = engine.0.lock().unwrap();
    let picked = engine.build_candidates(&repo).map_err(|e| e.to_string())?;
    let mut started = vec![];
    for card in picked {
        let Ok(prepared) = engine.prepare_run(card, &repo, None, false) else { continue };
        started.push(card);
        let app = app.clone();
        let repo = repo.clone();
        std::thread::spawn(move || {
            let report = prepared.execute(&mut |e| {
                publish(&app, &e);
            });
            let engine = app.state::<AppEngine>();
            let finished = engine.0.lock().unwrap().finish_run(&prepared, report);
            if let Ok(events) = finished {
                after_run(&app, events, card, &repo);
            }
        });
    }
    Ok(started)
}

/// Record the founder's decision on a blocked action, then resume the run with it. The
/// decision is recorded first, so a refused resume (cap reached, for example) still keeps it.
#[tauri::command]
fn decide_gate(
    app: AppHandle,
    engine: State<AppEngine>,
    card: u64,
    repo: String,
    decision: GateDecision,
) -> Result<(), String> {
    let prepared = {
        let mut engine = engine.0.lock().unwrap();
        engine.dispatch(Command::DecideGate { card, decision }).map_err(|e| e.to_string())?;
        engine.prepare_run(card, &repo, None, true).map_err(|e| e.to_string())?
    };
    std::thread::spawn(move || {
        let report = prepared.execute(&mut |e| {
            publish(&app, &e);
        });
        let engine = app.state::<AppEngine>();
        let finished = engine.0.lock().unwrap().finish_run(&prepared, report);
        if let Ok(events) = finished {
            after_run(&app, events, card, &repo);
        }
    });
    Ok(())
}

/// Stop a running card's agent cleanly. It can be resumed from its stored session.
#[tauri::command]
fn stop_run(runner: State<Arc<ClaudeRunner>>, card: u64) -> bool {
    runner.stop(card)
}

/// Turn autopilot on or off for the project (`repo` is the local checkout). Returns its status.
#[tauri::command]
fn set_autopilot(app: AppHandle, engine: State<AppEngine>, repo: String, enabled: bool) -> Result<AutopilotStatus, String> {
    let status = {
        let mut engine = engine.0.lock().unwrap();
        engine.dispatch(Command::SetAutopilot { repo, enabled }).map_err(|e| e.to_string())?;
        engine.autopilot_status()
    };
    let _ = app.emit("autopilot-status", &status);
    if enabled {
        // Do a pass now instead of waiting for the next 30 seconds.
        let app = app.clone();
        std::thread::spawn(move || run_autopilot_pass(&app));
    }
    Ok(status)
}

/// Autopilot's state: on or off, the last pass, what waits on the founder, what it held and why.
#[tauri::command]
fn autopilot_status(engine: State<AppEngine>) -> AutopilotStatus {
    engine.0.lock().unwrap().autopilot_status()
}

/// Spend, runs, time per phase and pass rates.
#[tauri::command]
fn activity(engine: State<AppEngine>) -> Activity {
    engine.0.lock().unwrap().activity()
}

#[tauri::command]
fn specs(engine: State<AppEngine>) -> Vec<SpecProgress> {
    engine.0.lock().unwrap().specs()
}

#[tauri::command]
fn kanban(engine: State<AppEngine>) -> Kanban {
    engine.0.lock().unwrap().kanban()
}

#[tauri::command]
fn timeline(engine: State<AppEngine>, card: u64) -> Vec<TimelineEntry> {
    engine.0.lock().unwrap().timeline(card).to_vec()
}

#[tauri::command]
fn card_page(engine: State<AppEngine>, card: u64) -> Result<CardPage, String> {
    engine.0.lock().unwrap().card_page(card).map_err(|e| e.to_string())
}

#[tauri::command]
fn pending_comments(engine: State<AppEngine>, card: u64) -> Vec<TimelineEntry> {
    engine.0.lock().unwrap().pending_comments(card)
}

/// Set while a pass is looking for work, so two passes never overlap.
static AUTOPILOT_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// One autopilot pass, off the UI thread and without holding the engine during a run: each
/// piece of work is prepared under the lock, executed without it, and recorded under it again,
/// the same three steps as `start_run`. Does nothing when autopilot is off. When a piece of work
/// ends, another pass follows, so a build flows on to Proving without waiting for the clock.
fn run_autopilot_pass(app: &AppHandle) {
    use std::sync::atomic::Ordering;
    if AUTOPILOT_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let state = app.state::<AppEngine>();
    let target = state.0.lock().unwrap().autopilot_target();
    let Some(repo) = target else {
        AUTOPILOT_BUSY.store(false, Ordering::SeqCst);
        return;
    };
    let began = state.0.lock().unwrap().autopilot_begin(&repo);
    let Ok(mut pass) = began else {
        AUTOPILOT_BUSY.store(false, Ordering::SeqCst);
        return;
    };
    loop {
        let (next, events) = {
            let mut engine = state.0.lock().unwrap();
            let next = engine.autopilot_next(&mut pass);
            (next, pass.take_events())
        };
        for e in &events {
            publish(app, e);
        }
        let Ok(Some(work)) = next else { break };
        let app = app.clone();
        std::thread::spawn(move || {
            let report = work.execute(&mut |e| {
                publish(&app, &e);
            });
            let state = app.state::<AppEngine>();
            let finished = state.0.lock().unwrap().autopilot_finish_work(&work, report);
            if let Ok(events) = finished {
                for e in events {
                    publish(&app, &e);
                }
            }
            // The card moved on: look for what comes next.
            run_autopilot_pass(&app);
        });
    }
    let ended = state.0.lock().unwrap().autopilot_end(pass);
    if let Ok(events) = ended {
        for e in &events {
            publish(app, e);
        }
    }
    let status = state.0.lock().unwrap().autopilot_status();
    let _ = app.emit("autopilot-status", &status);
    AUTOPILOT_BUSY.store(false, Ordering::SeqCst);
}

pub fn run() {
    // In dev, read the repo-root `.env` (see `.env.example`). Missing is fine, and variables
    // already set in the real environment win. An empty value counts as not set.
    if cfg!(debug_assertions) {
        let _ = dotenvy::from_path("../.env");
        let _ = dotenvy::dotenv();
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let mut ports = Fakes::new().ports(0);
            ports.store = Arc::new(FileStore::new(dir.join("board.json")));
            // The OAuth token lives only in the Keychain; the gh adapter reads it per command.
            let tokens: Arc<dyn factory_board_engine::ports::TokenStore> =
                Arc::new(keychain::KeychainTokenStore::new());
            ports.tokens = tokens.clone();
            ports.auth = Arc::new(oauth_http::HttpGitHubAuth::default());
            ports.env_client_id = std::env::var(factory_board_engine::auth::CLIENT_ID_ENV).ok();
            let gh = Arc::new(GhCli::new(LocalIssues::new(dir.join("issue-counter")), tokens));
            ports.github = gh.clone();
            app.manage(gh);
            app.manage(Arc::new(clone::CloneJob::default()));
            ports.repo = Arc::new(repo_files::FsRepoFiles);
            ports.clock = Arc::new(SystemClock);
            let runner = Arc::new(ClaudeRunner::default());
            ports.agent = runner.clone();
            ports.worktrees = Arc::new(GitWorktrees);
            // Proof lives in the app data folder, never in a project repo.
            ports.proof = Arc::new(proof_folder::FsProofFolder::new(dir.join("proof")));
            app.manage(runner);
            let engine = Engine::new(ports)?;
            app.manage(engine.github_auth());
            let initial = snapshot_of(&engine, false);
            app.manage(SyncShared(Mutex::new(Some(initial))));
            app.manage(AppEngine(Mutex::new(engine)));
            // Pull loop: once a minute, sync if a repo is connected. A failure is recorded in the
            // board (and shown in the sidebar) by the same path as the Sync now button; nothing
            // is retried faster than the interval. The UI hears `sync-status` after every pass.
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(60));
                run_sync_pass(&handle);
            });
            // Autopilot loop: every 30 seconds, if it is on for the connected project, one pass
            // (the first a few seconds after start). Cards the engine has newly put in Needs you or
            // Failed (a crash recovery, for one) are announced first.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(3));
                loop {
                    let notices = handle.state::<AppEngine>().0.lock().unwrap().needs_you_events();
                    for e in &notices {
                        publish(&handle, e);
                    }
                    run_autopilot_pass(&handle);
                    std::thread::sleep(std::time::Duration::from_secs(30));
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            dispatch,
            board_state,
            inspect_repo,
            read_config,
            check_config,
            list_repos,
            find_local_clones,
            default_clone_parent,
            choose_folder,
            clone_repo,
            cancel_clone,
            github_auth_status,
            github_login_start,
            github_login_poll,
            github_login_cancel,
            github_sign_out,
            set_github_client_id,
            open_in_browser,
            morning_review,
            specs,
            kanban,
            timeline,
            card_page,
            pending_comments,
            start_run,
            plan_card,
            run_retro,
            ship_retro_changes,
            run_proving,
            proof_text,
            proof_bytes,
            run_builder,
            decide_gate,
            stop_run,
            set_autopilot,
            autopilot_status,
            activity,
            sync_status,
            sync_now,
            repo_labels,
            import_preview
        ])
        .run(tauri::generate_context!())
        .expect("error while running Factory Board");
}

struct SystemClock;
impl factory_board_engine::ports::Clock for SystemClock {
    fn now_unix(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}
