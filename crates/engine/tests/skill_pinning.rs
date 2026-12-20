//! A Card keeps the skills it started with: the text of each skill is part of the version of the
//! Blueprint it keeps. Editing a skill does not change work in progress; a person moves the Card to
//! the current version when they choose.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::blueprint::DEFAULT_BLUEPRINT;
use factory_board_engine::{Command, CriterionPlan, Engine, PlanDraft, ProofKind};

const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[limits]\ncost_usd_per_card = 5.0\n";
const REPO: &str = "/repo";
const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";
const WRITE: &str = "---\nname: write\ndescription: Write well\n---\nKeep sentences short.\n";
const WRITE_V2: &str = "---\nname: write\ndescription: Write well\n---\nKeep sentences long.\n";

fn board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    let text = DEFAULT_BLUEPRINT.replacen("name = \"Building\"\n", "name = \"Building\"\nskills = [\"write\"]\n", 1);
    fakes.repo.put("blueprint.toml", &text);
    fakes.repo.put(".claude/skills/write/SKILL.md", WRITE);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Export", BODY, &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    // Name the project folder so the file and its skills are read before cards are placed.
    let previous = fakes.repo.get("blueprint.toml");
    engine.dispatch(Command::SaveBlueprint { repo: REPO.into(), text, previous }).unwrap();
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    (fakes, engine)
}

fn plan_and_approve(engine: &mut Engine, fakes: &Fakes) {
    let draft = PlanDraft {
        summary: "Write the exporter".into(),
        criteria: vec![CriterionPlan { number: 1, proof: ProofKind::BehaviourOrData, recipe: None, page: None }],
        ..Default::default()
    };
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("plan", draft));
    engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
}

fn edit_skill(engine: &mut Engine, new: &str, previous: &str) {
    engine
        .dispatch(Command::SaveSkill { repo: REPO.into(), name: "write".into(), text: new.into(), previous: Some(previous.into()) })
        .unwrap();
}

fn build(engine: &mut Engine, fakes: &Fakes) -> String {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
    fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone()
}

#[test]
fn editing_a_skill_does_not_change_the_run_of_a_started_card() {
    let (fakes, mut engine) = board();
    plan_and_approve(&mut engine, &fakes);
    edit_skill(&mut engine, WRITE_V2, WRITE);
    let prompt = build(&mut engine, &fakes);
    assert!(prompt.contains("Keep sentences short."), "{prompt}");
    assert!(!prompt.contains("Keep sentences long."), "{prompt}");
}

#[test]
fn a_started_card_still_runs_when_its_skill_is_deleted() {
    let (fakes, mut engine) = board();
    plan_and_approve(&mut engine, &fakes);
    engine.dispatch(Command::DeleteSkill { repo: REPO.into(), name: "write".into(), even_if_used: true }).unwrap();
    assert!(build(&mut engine, &fakes).contains("Keep sentences short."));
}

#[test]
fn the_card_says_a_newer_skill_exists_and_moving_to_it_gives_the_new_text() {
    let (fakes, mut engine) = board();
    plan_and_approve(&mut engine, &fakes);
    assert!(engine.card_page(1).unwrap().blueprint_update.is_none(), "nothing changed yet");

    edit_skill(&mut engine, WRITE_V2, WRITE);
    let update = engine.card_page(1).unwrap().blueprint_update.expect("a newer version exists");
    assert_eq!(update.changed_skills, vec!["write"]);

    engine.dispatch(Command::UseCurrentBlueprint { card: 1 }).unwrap();
    assert!(engine.card_page(1).unwrap().blueprint_update.is_none());
    assert!(build(&mut engine, &fakes).contains("Keep sentences long."));
}

#[test]
fn moving_to_the_newer_skills_is_refused_while_the_card_runs() {
    let (fakes, mut engine) = board();
    plan_and_approve(&mut engine, &fakes);
    edit_skill(&mut engine, WRITE_V2, WRITE);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    let prepared = engine.start_build(1, REPO, None, false).unwrap();
    let refused = engine.dispatch(Command::UseCurrentBlueprint { card: 1 }).unwrap_err().to_string();
    assert!(refused.contains("run"), "{refused}");
    drop(prepared);
}

#[test]
fn a_card_in_the_inbox_takes_the_current_skills() {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    let text = DEFAULT_BLUEPRINT.replacen("name = \"Building\"\n", "name = \"Building\"\nskills = [\"write\"]\n", 1);
    fakes.repo.put("blueprint.toml", &text);
    fakes.repo.put(".claude/skills/write/SKILL.md", WRITE);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Export", BODY, &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    let previous = fakes.repo.get("blueprint.toml");
    engine.dispatch(Command::SaveBlueprint { repo: REPO.into(), text, previous }).unwrap();
    edit_skill(&mut engine, WRITE_V2, WRITE);
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    plan_and_approve(&mut engine, &fakes);
    assert!(build(&mut engine, &fakes).contains("Keep sentences long."));
}

#[test]
fn a_skill_missing_when_the_card_started_is_never_picked_up_later() {
    let (fakes, mut engine) = {
        let fakes = Fakes::new();
        fakes.repo.put("factory.toml", FACTORY_TOML);
        let text = DEFAULT_BLUEPRINT.replacen("name = \"Building\"\n", "name = \"Building\"\nskills = [\"write\"]\n", 1);
        fakes.repo.put("blueprint.toml", &text);
        let mut engine = Engine::new(fakes.ports(100)).unwrap();
        engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
        fakes.github.file_issue("Export", BODY, &["inbox"]);
        engine.dispatch(Command::Sync).unwrap();
        let previous = fakes.repo.get("blueprint.toml");
        engine.dispatch(Command::SaveBlueprint { repo: REPO.into(), text, previous }).unwrap();
        engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
        (fakes, engine)
    };
    // The skill did not exist when the card started.
    plan_and_approve(&mut engine, &fakes);
    engine
        .dispatch(Command::SaveSkill { repo: REPO.into(), name: "write".into(), text: WRITE_V2.into(), previous: None })
        .unwrap();
    let before = fakes.agent.requests.lock().unwrap().len();
    let refused = engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap_err().to_string();
    assert!(refused.contains("write") && refused.contains("newer version"), "{refused}");
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), before, "no run started");
    let update = engine.card_page(1).unwrap().blueprint_update.expect("the newer version is offered");
    assert_eq!(update.changed_skills, vec!["write"]);
    engine.dispatch(Command::UseCurrentBlueprint { card: 1 }).unwrap();
    assert!(build(&mut engine, &fakes).contains("Keep sentences long."));
}
