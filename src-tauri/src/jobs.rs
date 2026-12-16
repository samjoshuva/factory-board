//! Long work in the background. The engine decides what each job is and what follows it; the
//! shell only runs a job with no engine held, records how it ended, and does the same for what
//! comes next, each job on a thread of its own.

use std::sync::atomic::{AtomicUsize, Ordering};

use factory_board_engine::{Event, Job};
use tauri::{AppHandle, Manager};

use crate::host::{publish, publish_all, AppEngine};

/// Chains running now: a build, a Proving run, a planning run or an Orchestrator turn.
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

/// Whether any job is running. The shell asks this before it restarts into a new version; it
/// decides nothing about the board.
pub fn working() -> bool {
    IN_FLIGHT.load(Ordering::SeqCst) > 0
}

/// Run a job and everything that follows it on a thread of its own, then see what else the
/// board can start (a Spec's next child, work the usage limit held, the Orchestrator's turn).
pub fn spawn(app: AppHandle, job: Job) {
    // Counted before the thread starts and after `settle`, which spawns what comes next, so
    // there is no moment between two jobs when the board looks idle.
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        run_chain(&app, job);
        settle(&app);
        IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    });
}

/// Run `job`, record it, and go on with what the engine says follows. A job that cannot be
/// recorded ends the chain: the engine has put its card in front of the founder.
fn run_chain(app: &AppHandle, first: Job) {
    let mut job = first;
    loop {
        let report = job.execute(&mut |e| publish(app, &e), &mut |command| {
            let events = app.state::<AppEngine>().lock().dispatch(command).unwrap_or_default();
            for e in events.iter().filter(|e| !matches!(e, Event::ToolAnswered { .. })) {
                publish(app, e);
            }
            events
        });
        let Ok(finished) = app.state::<AppEngine>().lock().finish_job(&job, report) else { return };
        publish_all(app, &finished.events);
        let mut next = finished.next.into_iter();
        let Some(following) = next.next() else { return };
        // Work that can go in parallel (the Workers a turn asked for) each has its own chain.
        for other in next {
            spawn(app.clone(), other);
        }
        job = following;
    }
}

/// Start whatever the board is ready for. Called wherever the board may have moved on: a chain
/// ended, an answer or a comment arrived, the clock ticked. Starts nothing twice.
pub fn settle(app: &AppHandle) {
    let ready = app.state::<AppEngine>().lock().take_ready_jobs();
    publish_all(app, &ready.events);
    for job in ready.jobs {
        spawn(app.clone(), job);
    }
}

/// What a founder's answer held back: the agent goes back to work, and the chain goes on.
pub fn after_answer(app: &AppHandle, card: u64) {
    for job in app.state::<AppEngine>().lock().jobs_after_answer(card) {
        spawn(app.clone(), job);
    }
}
