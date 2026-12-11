//! Starting and stopping the long work: builds, plans, Proving and the Retro. Each returns as
//! soon as the work is prepared; progress arrives on `run-event`.

use std::sync::Arc;

use factory_board_engine::{Command, Engine, GateDecision, PreparedPlan, PreparedProving, PreparedRetro};
use tauri::{AppHandle, State};

use crate::claude_runner::ClaudeRunner;
use crate::host::AppEngine;
use crate::jobs;

/// Start (or resume) a card's agent run in the background. The engine is held only to check
/// and mark the card running, and again to record the outcome, so the board stays usable
/// while the agent works. Live progress goes to the UI as `run-event` events.
#[tauri::command(async)]
pub fn start_run(
    app: AppHandle,
    engine: State<AppEngine>,
    card: u64,
    repo: String,
    prompt: Option<String>,
    resume: bool,
) -> Result<(), String> {
    let prepared = engine.lock().prepare_run(card, &repo, prompt, resume).map_err(|e| e.to_string())?;
    jobs::spawn_build(app, prepared, card, repo);
    Ok(())
}

/// Run the planning agent on a card in Planning, in the background. Same shape as `start_run`.
#[tauri::command(async)]
pub fn plan_card(app: AppHandle, engine: State<AppEngine>, card: u64, repo: String) -> Result<(), String> {
    let prepared = engine.lock().prepare_plan(card, &repo).map_err(|e| e.to_string())?;
    jobs::spawn(app, prepared, PreparedPlan::execute, Engine::finish_plan);
    Ok(())
}

/// Run the Retro in the background. `only_if_due` is the clock-driven tick: nothing happens
/// unless two weeks have passed since the last Retro. Otherwise it is "Run retro now". The
/// result arrives on `run-event` as `retro_finished`. Returns whether a Retro started.
#[tauri::command(async)]
pub fn run_retro(app: AppHandle, engine: State<AppEngine>, repo: String, only_if_due: bool) -> Result<bool, String> {
    let Some(prepared) = engine.lock().prepare_retro(&repo, only_if_due).map_err(|e| e.to_string())? else {
        return Ok(false);
    };
    jobs::spawn(app, prepared, PreparedRetro::execute, Engine::finish_retro);
    Ok(true)
}

/// Make the changes of a Retro's approved proposals for one project, in the background (an
/// agent run in a worktree). The card that carries them is then an ordinary card: the run's
/// events arrive on `run-event`, and it goes through Proving, review and one pull request.
#[tauri::command(async)]
pub fn ship_retro_changes(app: AppHandle, engine: State<AppEngine>, retro: u64, repo: String) -> Result<(), String> {
    let (ticket, prepared) = engine.lock().prepare_ship(retro, &repo).map_err(|e| e.to_string())?;
    jobs::spawn_build(app, prepared, ticket, repo);
    Ok(())
}

/// Run Checks and Proof for a card in Proving, in the background. Same shape as `start_run`.
/// The result arrives on `run-event` as `proving_ended` (and `card_moved` when sent back).
#[tauri::command(async)]
pub fn run_proving(app: AppHandle, engine: State<AppEngine>, card: u64, repo: String) -> Result<(), String> {
    let prepared = engine.lock().prepare_proving(card, &repo).map_err(|e| e.to_string())?;
    jobs::spawn_proving(app, prepared, card, repo);
    Ok(())
}

/// The builder: start Building on the top Ready cards whose blockers are closed, up to the
/// concurrency limit, each in the background like `start_run`. Returns the cards it started.
#[tauri::command(async)]
pub fn run_builder(app: AppHandle, engine: State<AppEngine>, repo: String) -> Result<Vec<u64>, String> {
    let mut engine = engine.lock();
    let picked = engine.build_candidates(&repo).map_err(|e| e.to_string())?;
    let mut started = vec![];
    for card in picked {
        let Ok(prepared) = engine.prepare_run(card, &repo, None, false) else { continue };
        started.push(card);
        jobs::spawn_build(app.clone(), prepared, card, repo.clone());
    }
    Ok(started)
}

/// Record the founder's decision on a blocked action, then resume the run with it. The
/// decision is recorded first, so a refused resume (cap reached, for example) still keeps it.
#[tauri::command(async)]
pub fn decide_gate(
    app: AppHandle,
    engine: State<AppEngine>,
    card: u64,
    repo: String,
    decision: GateDecision,
) -> Result<(), String> {
    let prepared = {
        let mut engine = engine.lock();
        engine.dispatch(Command::DecideGate { card, decision }).map_err(|e| e.to_string())?;
        engine.prepare_run(card, &repo, None, true).map_err(|e| e.to_string())?
    };
    jobs::spawn_build(app, prepared, card, repo);
    Ok(())
}

/// Delete a card's worktree and private database, so a build can start again from the plan.
#[tauri::command(async)]
pub fn teardown_run(engine: State<AppEngine>, card: u64, repo: String) -> Result<(), String> {
    engine.lock().dispatch(Command::TeardownRun { card, repo }).map(|_| ()).map_err(|e| e.to_string())
}

/// Stop a running card's agent cleanly. It can be resumed from its stored session.
#[tauri::command]
pub fn stop_run(runner: State<Arc<ClaudeRunner>>, card: u64) -> bool {
    runner.stop(card)
}
