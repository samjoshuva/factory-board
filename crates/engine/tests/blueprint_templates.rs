//! The ready-made Blueprints: each is whole, runnable, and comes with the skills its phases name.

use std::collections::BTreeSet;

use factory_board_engine::fakes::Fakes;
use factory_board_engine::blueprint::StepType;
use factory_board_engine::{Command, Engine, PhaseSummary};

const REPO: &str = "/repo";

/// A folder Project, or a Git one for a Template that opens a pull request.
fn board(git: bool) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.folders.set_folder(REPO, git);
    let engine = Engine::new(fakes.ports(1)).unwrap();
    (fakes, engine)
}

fn set_up(engine: &mut Engine, template: &str) {
    engine.dispatch(Command::StandardSetup { repo: REPO.into(), template: template.into() }).unwrap();
    let number = engine.setup_view(REPO).unwrap().number;
    engine.dispatch(Command::AcceptSetup { repo: REPO.into(), number }).unwrap();
}

#[test]
fn the_list_shows_each_ones_phases_before_anything_is_written() {
    let (fakes, engine) = board(true);
    let software = engine.blueprint_templates().into_iter().find(|t| t.id == "software").expect("software template");
    let names: Vec<_> = software.phases.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Planning", "Building", "Proving", "Review", "Merge"]);
    assert!(!software.summary.is_empty() && fakes.repo.list_all().is_empty());
}

#[test]
fn every_template_is_runnable_with_the_skills_it_ships() {
    for t in board(true).1.blueprint_templates() {
        let (_f, mut engine) = board(t.phases.iter().any(|p| p.pull_request));
        set_up(&mut engine, &t.id);
        assert_eq!(engine.blueprint_problem(REPO), None, "{}", t.id);
        let skills = engine.skills(REPO).unwrap();
        for s in &skills {
            assert!(s.problems.is_empty(), "{}: {:?}", s.name, s.problems);
            assert!(s.description.len() > 20 && s.body.trim().len() > 200, "{} is too thin", s.name);
        }
        let names: BTreeSet<_> = skills.iter().map(|s| s.name.clone()).collect();
        assert_eq!(names, t.skills.iter().cloned().collect(), "{}", t.id);
        for p in engine.blueprint_outline(REPO).blueprints[0].phases.iter().filter(|p| p.step == StepType::Agent) {
            assert!(p.goal.is_some() && p.done_when.is_some(), "{} / {} needs a goal and done-when", t.id, p.name);
            assert!(!p.skills.is_empty() && p.skills.iter().all(|s| names.contains(s)), "{} / {}", t.id, p.name);
        }
    }
}

#[test]
fn an_existing_skill_of_the_same_name_is_kept() {
    let (fakes, mut engine) = board(true);
    let ours = "---\nname: plan-ticket\ndescription: Ours.\n---\nOur way of planning.\n";
    fakes.repo.put(".claude/skills/plan-ticket/SKILL.md", ours);
    set_up(&mut engine, "software");
    assert_eq!(fakes.repo.get(".claude/skills/plan-ticket/SKILL.md").as_deref(), Some(ours));
    assert!(fakes.repo.get(".claude/skills/build-ticket/SKILL.md").is_some());
}

#[test]
fn the_software_template_is_the_built_in_blueprint_with_skills() {
    let (_f, engine) = board(true);
    let built_in = engine.blueprint_outline(REPO);
    assert!(built_in.problems.is_empty(), "{:?}", built_in.problems);
    let template = engine.blueprint_templates().into_iter().find(|t| t.id == "software").unwrap();
    let phases = |ps: &[PhaseSummary]| ps.iter().map(|p| (p.name.clone(), p.step)).collect::<Vec<_>>();
    assert_eq!(phases(&template.phases), phases(&built_in.blueprints[0].phases));
}

#[test]
fn an_unknown_template_is_refused() {
    let (_f, mut engine) = board(true);
    let no = engine.dispatch(Command::StandardSetup { repo: REPO.into(), template: "nope".into() }).unwrap_err();
    assert!(no.to_string().contains("nope") && engine.setup_view(REPO).is_none());
}
