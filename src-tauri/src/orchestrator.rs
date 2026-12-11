//! The shell's side of the Orchestrator: the switch, and one turn run without holding the engine.

use std::sync::Arc;

use factory_board_engine::{agent_choices, AgentChoice, Command, Event, OrchestratorState, PreparedTurn, ORCHESTRATOR_RUN};
use tauri::{AppHandle, Manager, State};

use crate::claude_runner::ClaudeRunner;
use crate::host::{publish, publish_all, AppEngine};

/// Run a prepared turn on its own thread. Each tool call takes the engine only to answer it.
fn run_turn(app: AppHandle, turn: PreparedTurn) {
    std::thread::spawn(move || {
        let report = turn.execute(&mut |e| publish(&app, &e), &mut |command| {
            let events = app.state::<AppEngine>().lock().dispatch(command).unwrap_or_default();
            for e in events.iter().filter(|e| !matches!(e, Event::ToolAnswered { .. })) {
                publish(&app, e);
            }
            events
        });
        let finished = app.state::<AppEngine>().lock().finish_turn(report);
        if let Ok(events) = finished {
            publish_all(&app, &events);
        }
        // The work it asked for each runs on a thread of its own; each ending wakes it again.
        let starts = app.state::<AppEngine>().lock().take_workers();
        let spawned = !starts.is_empty();
        for start in starts {
            let prepared = app.state::<AppEngine>().lock().prepare_worker(&start);
            if let Ok(prepared) = prepared {
                crate::jobs::spawn_work(app.clone(), prepared);
            }
        }
        // What arrived during the turn is the next turn's, unless work it started will wake it.
        if !spawned {
            drive(&app);
        }
    });
}

/// Start a turn if something is waiting for it and none is running. Safe to call at any time:
/// the engine allows one turn at a time, and the wakes are kept with the board.
pub fn drive(app: &AppHandle) {
    let turn = {
        let state = app.state::<AppEngine>();
        let mut engine = state.lock();
        let orchestrator = &engine.state().orchestrator;
        if !orchestrator.enabled || orchestrator.working || orchestrator.wakes.is_empty() {
            return;
        }
        let Some(repo) = orchestrator.repo.clone() else { return };
        engine.prepare_turn(&repo)
    };
    if let Ok(turn) = turn {
        run_turn(app.clone(), turn);
    }
}

/// Turn the Orchestrator on or off (`repo` is the local checkout). On wakes it once; off stops it.
#[tauri::command(async)]
pub fn set_orchestrator(
    app: AppHandle,
    engine: State<AppEngine>,
    runner: State<Arc<ClaudeRunner>>,
    repo: String,
    enabled: bool,
) -> Result<OrchestratorState, String> {
    engine.lock().dispatch(Command::SetOrchestrator { repo: repo.clone(), enabled }).map_err(|e| e.to_string())?;
    if enabled {
        // A turn already running carries on; there is never a second one.
        let turn = engine.lock().prepare_turn(&repo);
        if let Ok(turn) = turn {
            run_turn(app, turn);
        }
    } else {
        runner.stop(ORCHESTRATOR_RUN);
    }
    Ok(engine.lock().state().orchestrator.clone())
}

/// Wake it for one turn.
#[tauri::command(async)]
pub fn wake_orchestrator(app: AppHandle, engine: State<AppEngine>) -> Result<OrchestratorState, String> {
    let turn = {
        let mut engine = engine.lock();
        let repo = engine.state().orchestrator.repo.clone().ok_or("The Orchestrator is off. Fix: turn it on first.")?;
        engine.prepare_turn(&repo).map_err(|e| e.to_string())?
    };
    run_turn(app, turn);
    Ok(engine.lock().state().orchestrator.clone())
}

#[tauri::command(async)]
pub fn orchestrator_status(engine: State<AppEngine>) -> OrchestratorState {
    engine.lock().state().orchestrator.clone()
}

/// The agents the Orchestrator can run on, the models each suggests, and whether each is
/// installed and signed in. Asks each agent's command, so it never holds the engine.
#[tauri::command(async)]
pub fn orchestrator_agents(runner: State<Arc<ClaudeRunner>>) -> Vec<AgentChoice> {
    agent_choices(runner.inner().as_ref())
}
