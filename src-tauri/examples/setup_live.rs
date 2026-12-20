//! One real setup draft, by hand: Claude Code reads a project and drafts how it works.
//! It uses your Claude login and costs an agent run. Nothing is written to the project unless
//! `--accept` is given.
//!
//!     cargo run -p factory-board --example setup_live -- <folder> "<how you work>" [--accept]
//!
//! An example and not a test because the gate hook runs the board's own program, and a test
//! binary cannot stand in for it.

use std::sync::Arc;

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Command, Engine, Event};
use factory_board_lib::{card_folders::FsCardFolders, claude_runner::ClaudeRunner, gate_hook, git_worktrees::GitWorktrees, repo_files::FsRepoFiles};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = gate_hook::maybe_run_as_hook(&args) {
        std::process::exit(code);
    }
    let [folder, words] = &args[1..3] else { panic!("give a folder and how you work") };
    let mut ports = Fakes::new().ports(0);
    ports.agent = Arc::new(ClaudeRunner::default());
    ports.repo = Arc::new(FsRepoFiles);
    ports.worktrees = Arc::new(GitWorktrees);
    ports.folders = Arc::new(FsCardFolders);
    let mut engine = Engine::new(ports).unwrap();

    let job = engine.start_setup(folder, words).unwrap();
    let report = job.execute(
        &mut |e| {
            if let Event::SetupProgress { text } = e {
                println!("  {text}");
            }
        },
        &mut |_| vec![],
    );
    engine.finish_job(&job, report).unwrap();

    let view = engine.setup_view(folder).unwrap();
    println!("\n{:?}, ${:.2}\n", view.state, view.cost_usd);
    if let Some(why) = &view.failure {
        println!("Failed: {why}");
    }
    println!("{}\n", view.summary);
    for f in &view.files {
        println!("--- {} ({})\n{}", f.path, if f.before.is_some() { "changed" } else { "new" }, f.text);
    }
    println!("Problems: {:#?}", view.problems);
    if args.iter().any(|a| a == "--accept") {
        engine.dispatch(Command::AcceptSetup { repo: folder.clone(), number: view.number }).unwrap();
        println!("Accepted. The board can run it: {:?}", engine.blueprint_problem(folder));
    }
}
