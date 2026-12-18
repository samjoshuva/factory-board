//! A Factory with several Codebases: each Card is built in the one it carries, and what the
//! build needs (worktree, Checks, Services, Proof, Try the Codebase) comes from that Codebase.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::gates::{guard, Verdict};
use factory_board_engine::{
    Card, Codebase, Command, Engine, EngineError, Factories, FactoryCommand, Mover, Phase, Status,
};

const API: &str = "/work/api";
const UI: &str = "/work/ui";

fn codebase(name: &str, folder: &str, owns: &str) -> Codebase {
    Codebase { name: name.into(), folder: folder.into(), git: true, owns: owns.into() }
}

fn api_file() -> String {
    "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"api tests\"\ncommand = \"make api-test\"\n\n[[services]]\nname = \"postgres\"\nready = \"pg_isready\"\nstart = \"docker start pg\"\n".into()
}

fn ui_file() -> String {
    "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"ui build\"\ncommand = \"pnpm build\"\n".into()
}

/// Two Codebases, each with its own Codebase file, and Cards waiting to build.
fn factory(cards: &[u64]) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put_in(API, "factory.toml", &api_file());
    fakes.repo.put_in(UI, "factory.toml", &ui_file());
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.codebases = vec![codebase("api", API, "the HTTP API and database"), codebase("ui", UI, "the React app")];
        for id in cards {
            state.cards.push(Card {
                id: *id,
                title: format!("Card {id}"),
                phase: Phase::new("Building"),
                waiting: true,
                status: Status::Idle,
                kind: Default::default(),
                created_at: 0,
                origin: Default::default(),
            });
        }
    }
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

fn set(engine: &mut Engine, card: u64, folder: &str) -> Result<(), String> {
    engine.dispatch(Command::SetCardCodebase { card, folder: folder.into() }).map(|_| ()).map_err(|e| e.to_string())
}

fn run(engine: &mut Engine, card: u64) -> Result<(), EngineError> {
    // The shell names one folder for every command; a Card's own Codebase wins over it.
    engine.dispatch(Command::StartRun { card, repo: API.into(), prompt: None }).map(|_| ())
}

#[test]
fn a_factory_with_two_codebases_is_loaded_and_saved() {
    let fakes = Fakes::new();
    let mut old = Engine::new(fakes.ports(1)).unwrap();
    old.dispatch(Command::ConnectFolder { folder: API.into() }).unwrap();
    let mut f = Factories::new(fakes.ports(2), fakes.factory_store.clone()).unwrap();

    f.dispatch(FactoryCommand::AddCodebase { codebase: codebase("ui", UI, "the React app") }).unwrap();

    let id = f.open_id().to_string();
    let listed: Vec<_> = f.list()[0].codebases.iter().map(|c| c.folder.as_str()).collect();
    assert_eq!(listed, vec![API, UI]);
    assert_eq!(f.engine().state().codebases.len(), 2, "the open board knows them");

    drop(f);
    let again = Factories::new(fakes.ports(3), fakes.factory_store.clone()).unwrap();
    assert_eq!(again.open_id(), id);
    let loaded = &again.list()[0].codebases;
    assert_eq!(loaded.iter().map(|c| (c.folder.as_str(), c.owns.as_str())).collect::<Vec<_>>(), vec![(API, ""), (UI, "the React app")]);
    assert_eq!(again.engine().state().codebases.len(), 2);
}

#[test]
fn adding_a_codebase_twice_is_refused() {
    let fakes = Fakes::new();
    let mut old = Engine::new(fakes.ports(1)).unwrap();
    old.dispatch(Command::ConnectFolder { folder: API.into() }).unwrap();
    let mut f = Factories::new(fakes.ports(2), fakes.factory_store.clone()).unwrap();

    let err = f.dispatch(FactoryCommand::AddCodebase { codebase: codebase("again", API, "") }).unwrap_err();

    assert!(err.to_string().contains("already"), "{err}");
    assert_eq!(f.list()[0].codebases.len(), 1);
}

#[test]
fn a_card_shows_its_codebase_and_a_new_one_is_in_the_first() {
    let (_, mut engine) = factory(&[7, 8]);
    assert_eq!(engine.card_page(7).unwrap().codebase.unwrap().name, "api");

    set(&mut engine, 8, UI).unwrap();

    assert_eq!(engine.card_page(8).unwrap().codebase.unwrap().name, "ui");
    assert_eq!(engine.card_codebase(8).unwrap().folder, UI);
    assert_eq!(engine.state().card_codebase[&8], UI, "the board carries it for its cards");
    let board = engine.kanban().codebases;
    assert_eq!((board[&7].as_str(), board[&8].as_str()), ("api", "ui"), "and the board shows it on each card");
}

#[test]
fn the_codebase_can_be_changed_until_the_first_run_starts_and_not_after() {
    let (fakes, mut engine) = factory(&[7]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Built"], 0.1, 2));
    set(&mut engine, 7, UI).unwrap();
    set(&mut engine, 7, API).unwrap();
    assert!(set(&mut engine, 7, "/work/elsewhere").unwrap_err().contains("not a Codebase"));

    run(&mut engine, 7).unwrap();
    let err = set(&mut engine, 7, UI).unwrap_err();

    assert!(err.contains("first run"), "{err}");
    assert_eq!(engine.card_codebase(7).unwrap().folder, API);
}

#[test]
fn the_workers_worktree_is_in_the_cards_codebase_and_nothing_outside_it_is_writable() {
    let (fakes, mut engine) = factory(&[7]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Built"], 0.1, 2));
    set(&mut engine, 7, UI).unwrap();

    run(&mut engine, 7).unwrap();

    assert_eq!(fakes.worktrees.made_in(), vec![("7".to_string(), UI.to_string())]);
    let gate = fakes.agent.requests.lock().unwrap()[0].gate.clone();
    let write = |path: &str| guard(&gate, &format!(r#"{{"tool_name":"Edit","tool_input":{{"file_path":"{path}"}}}}"#));
    assert_eq!(write("/fake/worktrees/card-7/src/app.tsx"), Verdict::Allow);
    assert!(matches!(write("/work/api/src/main.rs"), Verdict::Deny { .. }), "the API Codebase is not this Card's");
    assert!(matches!(write("/work/ui/src/app.tsx"), Verdict::Deny { .. }), "only the worktree, not the Codebase folder itself");
}

#[test]
fn checks_services_and_proof_are_read_from_the_cards_codebase_file() {
    let (fakes, mut engine) = factory(&[7, 8]);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Built"], 0.1, 2));
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s2", &["Built"], 0.1, 2));
    set(&mut engine, 7, API).unwrap();
    set(&mut engine, 8, UI).unwrap();
    run(&mut engine, 7).unwrap();
    run(&mut engine, 8).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::MoveCard { card: 8, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();

    engine.dispatch(Command::RunProving { card: 7, repo: UI.into() }).unwrap();
    engine.dispatch(Command::RunProving { card: 8, repo: UI.into() }).unwrap();

    let ran = fakes.worktrees.commands();
    assert!(ran.iter().any(|c| c == "/fake/worktrees/card-7: make api-test"), "{ran:?}");
    assert!(!ran.iter().any(|c| c.starts_with("/fake/worktrees/card-7:") && c.contains("pnpm build")), "{ran:?}");
    assert!(ran.iter().any(|c| c == "/fake/worktrees/card-8: pnpm build"), "{ran:?}");
    assert!(!ran.iter().any(|c| c.starts_with("/fake/worktrees/card-8:") && c.contains("make api-test")), "{ran:?}");
    // The API's service is ensured, in the API's folder; the UI file names none.
    let services: Vec<_> = ran.iter().filter(|c| c.contains("service")).collect();
    assert!(!services.is_empty() && services.iter().all(|c| c.starts_with("/work/api:")), "{ran:?}");
}

#[test]
fn trying_each_codebase_holds_only_the_cards_of_the_one_that_fails() {
    let (fakes, engine) = factory(&[7, 8]);
    for (folder, file) in [(API, api_file()), (UI, ui_file())] {
        fakes.repo.put_in(folder, "factory.toml", &format!("{file}\n[readiness]\nbefore_build = \"hold\"\n"));
    }
    let mut engine = {
        drop(engine);
        Engine::new(fakes.ports(100)).unwrap()
    };
    fakes.worktrees.script_check("make api-test", false, "api tests fail on main");
    set(&mut engine, 7, API).unwrap();
    set(&mut engine, 8, UI).unwrap();

    engine.dispatch(Command::TryProject { repo: API.into() }).unwrap();
    engine.dispatch(Command::TryProject { repo: UI.into() }).unwrap();

    assert!(!engine.readiness(API).unwrap().ready);
    assert!(engine.readiness(UI).unwrap().ready, "the UI's result was kept beside the API's");
    let held = engine.start_build(7, API, None, false).unwrap_err().to_string();
    assert!(held.contains("Check api tests"), "{held}");
    assert!(engine.start_build(8, API, None, false).is_ok(), "the UI Card builds although the API is not ready");
}

#[test]
fn a_single_codebase_board_keeps_using_the_folder_it_is_given() {
    let fakes = Fakes::new();
    fakes.repo.put_in("/only", "factory.toml", &ui_file());
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 7,
        title: "Card 7".into(),
        phase: Phase::new("Building"),
        waiting: true,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0,
        origin: Default::default(),
    });
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Built"], 0.1, 2));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();

    engine.dispatch(Command::StartRun { card: 7, repo: "/only".into(), prompt: None }).unwrap();

    assert_eq!(fakes.worktrees.made_in(), vec![("7".to_string(), "/only".to_string())]);
    assert!(engine.card_page(7).unwrap().codebase.is_none());
    assert!(engine.kanban().codebases.is_empty(), "one Codebase is not worth saying on every card");
}

#[test]
fn each_ticket_of_a_cross_codebase_spec_opens_its_own_pull_request_from_its_own_codebase() {
    let (fakes, engine) = factory(&[7, 8]);
    drop(engine);
    fakes.agent.reviewer_finds_nothing();
    let mut state = fakes.store.saved.lock().unwrap().clone();
    for id in [7u64, 8] {
        state.github.issues.entry(id).or_default().body = "Do it.\n\n## Acceptance criteria\n\n1. It works\n".into();
        state.plans.insert(
            id,
            factory_board_engine::Plan {
                summary: "p".into(),
                proof_kinds: vec![factory_board_engine::ProofKind::None],
                criteria: vec![],
                split: Default::default(),
                pr_group: vec![id],
                state: factory_board_engine::PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
        state.cards.iter_mut().find(|c| c.id == id).unwrap().kind = factory_board_engine::CardKind::Ticket;
    }
    *fakes.store.saved.lock().unwrap() = state;
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    set(&mut engine, 7, API).unwrap();
    set(&mut engine, 8, UI).unwrap();
    for id in [7u64, 8] {
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Built"], 0.1, 2));
        run(&mut engine, id).unwrap();
        engine.dispatch(Command::MoveCard { card: id, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
        engine.dispatch(Command::RunProving { card: id, repo: API.into() }).unwrap();
        engine.dispatch(Command::SendToReview { card: id, approve_unproved: true }).unwrap();
    }

    engine.dispatch(Command::OpenPullRequest { card: 7, repo: API.into() }).unwrap();
    engine.dispatch(Command::OpenPullRequest { card: 8, repo: API.into() }).unwrap();

    assert_eq!(fakes.github.pull_requests().len(), 2, "one pull request per Ticket, not one shared");
    assert_eq!(
        fakes.github.pushes(),
        vec![
            ("/fake/worktrees/card-7".to_string(), "factory/card-7".to_string()),
            ("/fake/worktrees/card-8".to_string(), "factory/card-8".to_string()),
        ]
    );
    assert_eq!(fakes.worktrees.made_in(), vec![("7".to_string(), API.to_string()), ("8".to_string(), UI.to_string())]);
}
