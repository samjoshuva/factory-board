//! Adding a Template gives the Project its skills without overwriting any of its own, and every
//! shipped Template (and the built-in workflow) is runnable with them: no skill problems, every
//! agent phase with a goal and done-when.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Command, Engine, Event};

const REPO: &str = "/repo";

fn board() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.folders.set_folder(REPO, false);
    let engine = Engine::new(fakes.ports(1)).unwrap();
    (fakes, engine)
}

fn add(engine: &mut Engine, template: &str) -> (Vec<String>, Vec<String>) {
    let events = engine.dispatch(Command::AddTemplateSkills { repo: REPO.into(), template: template.into() }).unwrap();
    events
        .into_iter()
        .find_map(|e| match e {
            Event::TemplateSkillsAdded { added, clashes, .. } => Some((added, clashes)),
            _ => None,
        })
        .expect("TemplateSkillsAdded")
}

#[test]
fn every_template_writes_skills_that_are_valid_and_used_by_its_agent_phases() {
    for t in Engine::new(Fakes::new().ports(1)).unwrap().workflow_templates() {
        let (fakes, mut engine) = board();
        let (added, clashes) = add(&mut engine, &t.id);
        assert!(!added.is_empty(), "{} ships no skills", t.id);
        assert!(clashes.is_empty());
        let text = engine.add_workflow_from_template("", &t.id).unwrap().text;
        assert!(engine.workflow_text_problems(&text).is_empty(), "{}", t.id);
        fakes.repo.put("workflow.toml", &text);
        let skills = engine.skills(REPO).unwrap();
        for s in &skills {
            assert!(s.problems.is_empty(), "{}: {:?}", s.name, s.problems);
            assert!(s.description.len() > 20 && s.body.trim().len() > 200, "{} is too thin", s.name);
        }
        let names: Vec<_> = skills.iter().map(|s| s.name.clone()).collect();
        assert_eq!(names, added.iter().cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>());
        for p in engine.workflow_outline(REPO).workflows[0].phases.iter().filter(|p| p.step == factory_board_engine::workflow::StepType::Agent) {
            assert!(p.goal.is_some() && p.done_when.is_some(), "{} / {} needs a goal and done-when", t.id, p.name);
            assert!(!p.skills.is_empty(), "{} / {} uses no skill", t.id, p.name);
            for n in p.skills.clone() {
                assert!(names.contains(&n), "{n} is not shipped");
            }
        }
    }
}

#[test]
fn an_existing_skill_of_the_same_name_is_kept_and_reported() {
    let (fakes, mut engine) = board();
    fakes.repo.put(".claude/skills/plan-ticket/SKILL.md", "---\nname: plan-ticket\ndescription: Ours.\n---\nOur way of planning.\n");
    let (added, clashes) = add(&mut engine, "software");
    assert_eq!(clashes, ["plan-ticket"]);
    assert!(!added.contains(&"plan-ticket".to_string()));
    assert!(fakes.repo.get(".claude/skills/plan-ticket/SKILL.md").unwrap().contains("Our way of planning."));
    assert!(fakes.repo.get(".claude/skills/build-ticket/SKILL.md").is_some());
    assert!(add(&mut engine, "software").0.is_empty(), "a second add writes nothing");
}

#[test]
fn the_software_template_is_the_built_in_workflow_with_skills_goals_and_done_when() {
    let (_f, engine) = board();
    let built_in = engine.workflow_outline(REPO);
    assert!(built_in.problems.is_empty(), "{:?}", built_in.problems);
    let template = engine.workflow_templates().into_iter().find(|t| t.id == "software").unwrap();
    let phases = |ps: &[factory_board_engine::PhaseSummary]| ps.iter().map(|p| (p.name.clone(), p.step)).collect::<Vec<_>>();
    assert_eq!(phases(&template.phases), phases(&built_in.workflows[0].phases));
}

#[test]
fn an_unknown_template_is_refused() {
    let (_f, mut engine) = board();
    assert!(engine.dispatch(Command::AddTemplateSkills { repo: REPO.into(), template: "nope".into() }).is_err());
}
