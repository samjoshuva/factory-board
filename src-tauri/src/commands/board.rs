//! `dispatch` and the engine's read accessors.

use factory_board_engine::{
    Activity, DeliveryFigures, AsWrittenCandidate, BoardState, CardPage, Command, Event, Kanban, MorningReview, SpecProgress, TimelineEntry,
};
use tauri::{AppHandle, State};

use crate::host::{notify, AppEngine};

#[tauri::command(async)]
pub fn dispatch(app: AppHandle, engine: State<AppEngine>, command: Command) -> Result<Vec<Event>, String> {
    // Accepting how you work or saving the project file changes what the Project needs: try it again.
    let retry = match &command {
        Command::SaveConfig { repo, .. } | Command::SaveWorkflow { repo, .. } | Command::AcceptSetup { repo, .. } => Some(repo.clone()),
        _ => None,
    };
    let events = engine.lock().dispatch(command).map_err(|e| e.to_string())?;
    if let Some(job) = retry.and_then(|repo| engine.lock().start_try(&repo)) {
        crate::jobs::spawn(app.clone(), job);
    }
    // The UI gets the events as the return value; the notice is the shell's alone.
    for e in &events {
        notify(&app, e);
        if let Event::QuestionAnswered { card, .. } = e {
            crate::jobs::after_answer(&app, *card);
        }
    }
    // An answer or a comment may be what the Orchestrator was waiting for.
    crate::jobs::settle(&app);
    Ok(events)
}

/// The founder's merge, asked of GitHub with no engine held. The answer arrives as a
/// `pull_request_merged` or `merge_refused` event.
#[tauri::command(async)]
pub fn merge_in_background(app: AppHandle, engine: State<AppEngine>, card: u64, repo: String) -> Result<(), String> {
    let job = engine.lock().start_merge(card, &repo).map_err(|e| e.to_string())?;
    crate::jobs::spawn(app, job);
    Ok(())
}

/// Add a Codebase to the open Factory (a folder, Git or not, and what it owns).
#[tauri::command(async)]
pub fn add_codebase(engine: State<AppEngine>, codebase: factory_board_engine::Codebase) -> Result<(), String> {
    engine.factories().dispatch(factory_board_engine::FactoryCommand::AddCodebase { codebase }).map(|_| ()).map_err(|e| e.to_string())
}

/// The open Factory's Codebases, in order.
#[tauri::command(async)]
pub fn codebases(engine: State<AppEngine>) -> Vec<factory_board_engine::Codebase> {
    engine.lock().state().codebases.clone()
}

#[tauri::command(async)]
pub fn board_state(engine: State<AppEngine>) -> BoardState {
    engine.lock().state().clone()
}

#[tauri::command(async)]
pub fn morning_review(engine: State<AppEngine>) -> MorningReview {
    engine.lock().morning_review()
}

#[tauri::command(async)]
pub fn specs(engine: State<AppEngine>) -> Vec<SpecProgress> {
    engine.lock().specs()
}

#[tauri::command(async)]
pub fn as_written_candidates(engine: State<AppEngine>) -> Vec<AsWrittenCandidate> {
    engine.lock().as_written_candidates()
}

#[tauri::command(async)]
pub fn kanban(engine: State<AppEngine>, workflow: Option<String>) -> Kanban {
    engine.lock().kanban_of(workflow.as_deref().unwrap_or(""))
}

#[tauri::command(async)]
pub fn timeline(engine: State<AppEngine>, card: u64) -> Vec<TimelineEntry> {
    engine.lock().timeline(card).to_vec()
}

#[tauri::command(async)]
pub fn card_page(engine: State<AppEngine>, card: u64) -> Result<CardPage, String> {
    engine.lock().card_page(card).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn pending_comments(engine: State<AppEngine>, card: u64) -> Vec<TimelineEntry> {
    engine.lock().pending_comments(card)
}

/// Spend, runs, time per phase and pass rates.
#[tauri::command(async)]
pub fn activity(engine: State<AppEngine>) -> Activity {
    engine.lock().activity()
}

/// Cost, time and stops per delivered Card over the last `days` days; `None` for all.
#[tauri::command(async)]
pub fn delivery_figures(engine: State<AppEngine>, days: Option<u32>) -> DeliveryFigures {
    engine.lock().delivery_figures(days)
}

/// The full text of a stored proof file (a check log), by card, run and name.
#[tauri::command(async)]
pub fn proof_text(engine: State<AppEngine>, card: u64, run: u32, name: String) -> Result<Option<String>, String> {
    let bytes = engine.lock().proof_file(card, run, &name).map_err(|e| e.to_string())?;
    Ok(bytes.map(|b| String::from_utf8_lossy(&b).into_owned()))
}

/// The bytes of a stored proof file (a screenshot), by card, run and name.
#[tauri::command(async)]
pub fn proof_bytes(engine: State<AppEngine>, card: u64, run: u32, name: String) -> Result<Option<Vec<u8>>, String> {
    engine.lock().proof_file(card, run, &name).map_err(|e| e.to_string())
}

/// The Spec children that would wait if `card` were left out.
#[tauri::command(async)]
pub fn waits_on(engine: State<AppEngine>, card: u64) -> Vec<u64> {
    engine.lock().waits_on(card)
}
