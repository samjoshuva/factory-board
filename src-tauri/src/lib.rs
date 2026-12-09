//! Thin Tauri shell. It owns no behaviour: it holds one `Engine` and exposes
//! `dispatch`, `board_state` and `morning_review` to the UI. Real adapters replace the
//! fakes here as later tickets land (store is real; GitHub is a local stand-in).

mod claude_runner;
pub mod gate_hook;
mod file_store;
mod gh_cli;
mod git_worktrees;
mod proof_folder;
mod repo_files;

use std::sync::{Arc, Mutex};

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{
    Activity, AutopilotStatus, BoardState, CardPage, Command, Engine, Event, GateDecision, Kanban, MorningReview,
    SpecProgress, TimelineEntry,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

use claude_runner::ClaudeRunner;
use file_store::{FileStore, LocalIssues};
use gh_cli::GhCli;
use git_worktrees::GitWorktrees;

struct AppEngine(Mutex<Engine>);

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

fn github_slug(url: &str) -> Option<String> {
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

#[tauri::command]
fn board_state(engine: State<AppEngine>) -> BoardState {
    engine.0.lock().unwrap().state().clone()
}

#[tauri::command]
fn morning_review(engine: State<AppEngine>) -> MorningReview {
    engine.0.lock().unwrap().morning_review()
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
            for e in events {
                publish(&app, &e);
            }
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
    let (_ticket, prepared) = engine.0.lock().unwrap().prepare_ship(retro, &repo).map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let report = prepared.execute(&mut |e| {
            publish(&app, &e);
        });
        let engine = app.state::<AppEngine>();
        let finished = engine.0.lock().unwrap().finish_run(&prepared, report);
        if let Ok(events) = finished {
            for e in events {
                publish(&app, &e);
            }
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
        std::thread::spawn(move || {
            let report = prepared.execute(&mut |e| {
                publish(&app, &e);
            });
            let engine = app.state::<AppEngine>();
            let finished = engine.0.lock().unwrap().finish_run(&prepared, report);
            if let Ok(events) = finished {
                for e in events {
                    publish(&app, &e);
                }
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
            for e in events {
                publish(&app, &e);
            }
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
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let mut ports = Fakes::new().ports(0);
            ports.store = Arc::new(FileStore::new(dir.join("board.json")));
            ports.github = Arc::new(GhCli::new(LocalIssues::new(dir.join("issue-counter"))));
            ports.repo = Arc::new(repo_files::FsRepoFiles);
            ports.clock = Arc::new(SystemClock);
            let runner = Arc::new(ClaudeRunner::default());
            ports.agent = runner.clone();
            ports.worktrees = Arc::new(GitWorktrees);
            // Proof lives in the app data folder, never in a project repo.
            ports.proof = Arc::new(proof_folder::FsProofFolder::new(dir.join("proof")));
            app.manage(runner);
            app.manage(AppEngine(Mutex::new(Engine::new(ports)?)));
            // Pull loop: once a minute, sync if a repo is connected. Errors surface on the
            // next manual Sync; nothing is retried faster than the interval.
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(60));
                let engine = handle.state::<AppEngine>();
                let mut engine = engine.0.lock().unwrap();
                if engine.state().github.repo.is_some() {
                    let _ = engine.dispatch(Command::Sync);
                }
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
            activity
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
