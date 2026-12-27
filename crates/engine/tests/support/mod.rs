//! The app's own loop, for tests: everything the board starts by itself, and what follows it.

use factory_board_engine::Engine;

/// Run until nothing is left to do, as the shell does.
pub fn run_on(engine: &mut Engine) {
    let mut jobs = vec![];
    for _ in 0..60 {
        if jobs.is_empty() {
            jobs = engine.take_ready_jobs().jobs;
        }
        if jobs.is_empty() {
            return;
        }
        let job = jobs.remove(0);
        let report = job.execute(&mut |_| {}, &mut |c| engine.dispatch(c).unwrap_or_default());
        jobs.extend(engine.finish_job(&job, report).unwrap().next);
    }
    panic!("the board never came to rest");
}
