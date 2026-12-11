//! Agent phases name skills of the Project; a run is given their full text, and a missing or
//! invalid skill is shown on the phase and stops the run.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::workflow::DEFAULT_WORKFLOW;
use factory_board_engine::{
    Command, CriterionPlan, Engine, PlanDraft, ProofKind,
};

const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[limits]\ncost_usd_per_card = 5.0\n";
const REPO: &str = "/repo";
const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";

const REVIEW: &str = "---\nname: review\ndescription: Review a change before it ships\n---\n\n# Review\n\nRead the diff first.\n";
const WRITE: &str = "---\nname: write\ndescription: Write well\n---\nKeep sentences short.\n";

fn board(workflow: &str) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("workflow.toml", workflow);
    fakes.repo.put(".claude/skills/review/SKILL.md", REVIEW);
    fakes.repo.put(".claude/skills/review/checklist.md", "- tests\n");
    fakes.repo.put(".claude/skills/write/SKILL.md", WRITE);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Export", BODY, &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    (fakes, engine)
}

/// The default workflow with a `skills` line on the named phase.
fn with_skills(phase: &str, skills: &str) -> String {
    DEFAULT_WORKFLOW.replacen(&format!("name = \"{phase}\"\n"), &format!("name = \"{phase}\"\nskills = [{skills}]\n"), 1)
}

fn prompts(fakes: &Fakes) -> Vec<String> {
    fakes.agent.requests.lock().unwrap().iter().map(|r| r.prompt.clone()).collect()
}

fn plan(engine: &mut Engine, fakes: &Fakes) {
    let draft = PlanDraft {
        summary: "Write the exporter".into(),
        criteria: vec![CriterionPlan { number: 1, proof: ProofKind::BehaviourOrData, recipe: None }],
        ..Default::default()
    };
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("plan", draft));
    engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
}

fn build(engine: &mut Engine, fakes: &Fakes) -> Result<(), String> {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).map(|_| ()).map_err(|e| e.to_string())
}

#[test]
fn a_build_run_is_given_the_full_text_of_its_skills_and_where_their_files_are() {
    let (fakes, mut engine) = board(&with_skills("Building", "\"review\", \"write\""));
    plan(&mut engine, &fakes);
    build(&mut engine, &fakes).unwrap();
    let prompt = prompts(&fakes).pop().unwrap();
    assert!(prompt.contains("Read the diff first.") && prompt.contains("Keep sentences short."), "{prompt}");
    assert!(prompt.contains(".claude/skills/review/checklist.md"), "{prompt}");
    // Not the coding agent's own discovery: no slash command is used.
    assert!(!prompt.starts_with('/'), "{prompt}");
}

#[test]
fn a_planning_run_is_given_the_skills_of_the_plan_phase() {
    let (fakes, mut engine) = board(&with_skills("Planning", "\"write\""));
    plan(&mut engine, &fakes);
    assert!(prompts(&fakes)[0].contains("Keep sentences short."));
}

#[test]
fn a_card_shows_which_skills_its_run_was_given() {
    let (fakes, mut engine) = board(&with_skills("Building", "\"review\", \"write\""));
    plan(&mut engine, &fakes);
    build(&mut engine, &fakes).unwrap();
    let page = engine.card_page(1).unwrap();
    assert_eq!(page.run.unwrap().skills, vec!["review", "write"]);
}

#[test]
fn a_missing_or_invalid_skill_shows_on_the_phase_and_the_run_does_not_start() {
    let (fakes, mut engine) = board(&with_skills("Building", "\"review\", \"ghost\""));
    fakes.repo.put(".claude/skills/empty/SKILL.md", "---\nname: empty\ndescription: d\n---\n\n");
    let outline = engine.workflow_outline(REPO);
    let phase = &outline.workflows[0].phases[1];
    assert!(phase.problems.iter().any(|p| p.contains("ghost")), "{:?}", phase.problems);
    assert!(!phase.problems.iter().any(|p| p.contains("review")), "{:?}", phase.problems);

    plan(&mut engine, &fakes);
    let before = fakes.agent.requests.lock().unwrap().len();
    let refused = build(&mut engine, &fakes).unwrap_err();
    assert!(refused.contains("ghost"), "{refused}");
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), before);

    let (fakes, mut engine) = board(&with_skills("Building", "\"empty\""));
    fakes.repo.put(".claude/skills/empty/SKILL.md", "---\nname: empty\ndescription: d\n---\n\n");
    plan(&mut engine, &fakes);
    assert!(build(&mut engine, &fakes).unwrap_err().contains("empty"));
}

#[test]
fn an_override_can_change_the_skills_of_a_phase() {
    let text = format!(
        "{}\n[workflows.bugs]\nbase = \"software\"\nlabels = [\"bug\"]\n[workflows.bugs.override.Building]\nskills = [\"write\"]\n",
        with_skills("Building", "\"review\"")
    );
    let (_f, engine) = board(&text);
    let bugs = engine.workflow_outline(REPO).workflows.into_iter().find(|w| w.name == "bugs").unwrap();
    assert_eq!(bugs.phases[1].skills, vec!["write"]);
    assert_eq!(bugs.phases[1].changed, vec!["skills"]);
}

#[test]
fn deleting_a_skill_says_which_phases_use_it() {
    let (_f, mut engine) = board(&with_skills("Building", "\"review\""));
    let skills = engine.skills(REPO).unwrap();
    assert_eq!(skills.iter().find(|s| s.name == "review").unwrap().used_by, vec!["software / Building"]);
    let err = engine.dispatch(Command::DeleteSkill { repo: REPO.into(), name: "review".into(), even_if_used: false }).unwrap_err();
    assert!(err.to_string().contains("software / Building"), "{err}");
}

#[test]
fn the_old_single_skill_setting_still_starts_the_run_as_before() {
    let old = DEFAULT_WORKFLOW.replacen("name = \"Building\"\n", "name = \"Building\"\nskill = \"team:build\"\n", 1);
    let (fakes, mut engine) = board(&old);
    plan(&mut engine, &fakes);
    build(&mut engine, &fakes).unwrap();
    assert!(prompts(&fakes).pop().unwrap().starts_with("/team:build "));
}

#[test]
fn the_editor_can_set_the_skills_of_a_phase() {
    use factory_board_engine::{PhaseChange, PhaseEdit};
    let (_f, engine) = board(DEFAULT_WORKFLOW);
    let text = engine
        .edit_workflow_text(DEFAULT_WORKFLOW, &PhaseEdit { workflow: "software".into(), phase: 1, change: PhaseChange::Skills(vec!["review".into(), "write".into()]) })
        .unwrap();
    assert!(text.contains("skills = [\"review\", \"write\"]"), "{text}");
    let o = engine.workflow_outline_of(&text);
    assert_eq!(o.workflows[0].phases[1].skills, vec!["review", "write"]);
    let cleared = engine
        .edit_workflow_text(&text, &PhaseEdit { workflow: "software".into(), phase: 1, change: PhaseChange::Skills(vec![]) })
        .unwrap();
    assert!(!cleared.contains("skills = "), "{cleared}");
}
