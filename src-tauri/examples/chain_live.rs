//! One real card through the job chain, by hand: Claude Code builds it in a folder project, and the
//! engine says what follows (the done check, and back to the agent while it falls short). It runs
//! the same loop as the shell's `jobs.rs`, on real adapters, and prints each job and its follow-ups.
//! It uses your Claude login and costs a few agent runs.
//!
//!     cargo run -p factory-board --example chain_live -- <folder with blueprint.toml> "<card title>"

use std::sync::Arc;

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Command, Engine, Event};
use factory_board_lib::{card_folders::FsCardFolders, claude_runner::ClaudeRunner, gate_hook, git_worktrees::GitWorktrees, repo_files::FsRepoFiles};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = gate_hook::maybe_run_as_hook(&args) {
        std::process::exit(code);
    }
    let [folder, title] = &args[1..3] else { panic!("give a folder and a card title") };
    let mut ports = Fakes::new().ports(0);
    ports.agent = Arc::new(ClaudeRunner::default());
    ports.repo = Arc::new(FsRepoFiles);
    ports.worktrees = Arc::new(GitWorktrees);
    ports.folders = Arc::new(FsCardFolders);
    let mut engine = Engine::new(ports).unwrap();
    engine.dispatch(Command::ConnectFolder { folder: folder.clone() }).unwrap();
    engine.dispatch(Command::CaptureIdea { title: title.clone() }).unwrap();
    let card = engine.state().cards[0].id;
    engine.dispatch(Command::TakeOn { card }).unwrap();

    let mut job = engine.start_build(card, folder, None, false).unwrap();
    for step in 1.. {
        println!("\n== job {step}: {job:?}");
        let report = job.execute(
            &mut |e| {
                if let Event::RunProgress { text, .. } = e {
                    println!("   {text}");
                }
            },
            &mut |_| vec![],
        );
        let finished = engine.finish_job(&job, report).unwrap();
        for e in &finished.events {
            println!("   event: {e:?}");
        }
        let c = &engine.state().cards[0];
        println!("   card is now: {} / {:?}", c.phase, c.status);
        match finished.next.into_iter().next() {
            Some(next) => job = next,
            None => {
                println!("\nnothing follows: the chain ended");
                break;
            }
        }
    }
}
