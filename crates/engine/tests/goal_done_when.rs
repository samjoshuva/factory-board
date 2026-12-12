//! An agent phase says its goal and when it is done. The goal replaces the old prompt, both reach
//! the run and the Orchestrator, and done-when never stands in for a Check.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Engine, PhaseChange, PhaseEdit, PhaseField};

const FILE: &str = r#"version = 1
default = "software"

[workflows.software]

[[workflows.software.phases]]
name = "Drafting"
step = "agent"
prompt = "Write the article."

[[workflows.software.phases]]
name = "Polishing"
step = "agent"
goal = "Make it read well."
done_when = "No sentence runs past 25 words."

[[workflows.software.phases]]
name = "Review"
step = "approval"
"#;

fn engine() -> Engine {
    Engine::new(Fakes::new().ports(100)).unwrap()
}

fn phase_of(e: &Engine, text: &str, i: usize) -> factory_board_engine::PhaseSummary {
    e.workflow_outline_of(text).workflows[0].phases[i].clone()
}

fn edit(e: &Engine, text: &str, phase: usize, change: PhaseChange) -> Result<String, String> {
    e.edit_workflow_text(text, &PhaseEdit { workflow: "software".into(), phase, change })
}

#[test]
fn a_phase_reads_its_goal_and_done_when_and_an_old_prompt_shows_as_the_goal() {
    let e = engine();
    let out = e.workflow_outline_of(FILE);
    assert!(out.problems.is_empty(), "{:?}", out.problems);
    let (old, new) = (phase_of(&e, FILE, 0), phase_of(&e, FILE, 1));
    assert_eq!((old.goal.as_deref(), old.done_when.as_deref()), (Some("Write the article."), None));
    assert_eq!((new.goal.as_deref(), new.done_when.as_deref()), (Some("Make it read well."), Some("No sentence runs past 25 words.")));
    assert!(new.editable.contains(&PhaseField::Goal) && new.editable.contains(&PhaseField::DoneWhen));
    assert!(!new.editable.contains(&PhaseField::Prompt));
}

#[test]
fn the_file_is_only_rewritten_when_saved_and_then_the_goal_replaces_the_prompt() {
    let e = engine();
    // Reading changes nothing in the text.
    assert!(FILE.contains("prompt = \"Write the article.\""));
    let t = edit(&e, FILE, 0, PhaseChange::Goal(Some("Write a better article.".into()))).unwrap();
    assert!(!t.contains("prompt ="), "{t}");
    assert_eq!(phase_of(&e, &t, 0).goal.as_deref(), Some("Write a better article."));
    let t = edit(&e, &t, 0, PhaseChange::DoneWhen(Some("It has an H1.".into()))).unwrap();
    assert_eq!(phase_of(&e, &t, 0).done_when.as_deref(), Some("It has an H1."));
    let t = edit(&e, &t, 0, PhaseChange::DoneWhen(None)).unwrap();
    assert_eq!(phase_of(&e, &t, 0).done_when, None);
    // Not offered on a phase that is not an agent's.
    assert!(edit(&e, &t, 2, PhaseChange::Goal(Some("x".into()))).is_err());
}

#[test]
fn an_override_changes_the_goal_and_done_when() {
    let e = engine();
    let text = format!(
        "{FILE}\n[workflows.short]\nbase = \"software\"\nlabels = [\"short\"]\n[workflows.short.override.Polishing]\ngoal = \"Cut it down.\"\ndone_when = \"Under 300 words.\"\n"
    );
    let out = e.workflow_outline_of(&text);
    assert!(out.problems.is_empty(), "{:?}", out.problems);
    let p = out.workflows.iter().find(|w| w.name == "short").unwrap().phases[1].clone();
    assert_eq!((p.goal.as_deref(), p.done_when.as_deref()), (Some("Cut it down."), Some("Under 300 words.")));
    assert_eq!(p.changed, vec!["goal", "done_when"]);
}

mod runs {
    use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
    use factory_board_engine::workflow::DEFAULT_WORKFLOW;
    use factory_board_engine::{Card, CardKind, Command, CriterionPlan, Engine, Phase, Plan, PlanDraft, PlanState, ProofKind, Status};
    use serde_json::{json, Value};

    const REPO: &str = "/repo";
    const BODY: &str = "Export the board.\n\n## Acceptance criteria\n\n1. Export writes a file\n";

    fn workflow(goal_lines: &str) -> String {
        DEFAULT_WORKFLOW.replacen("name = \"Building\"\n", &format!("name = \"Building\"\n{goal_lines}\n"), 1)
    }

    fn board(workflow: &str) -> (Fakes, Engine) {
        let fakes = Fakes::new();
        fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n\n[limits]\nconcurrency = 3\ncost_usd_per_card = 5.0\n");
        fakes.repo.put("workflow.toml", workflow);
        let mut engine = Engine::new(fakes.ports(100)).unwrap();
        engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
        fakes.github.file_issue("Export", BODY, &["inbox"]);
        engine.dispatch(Command::Sync).unwrap();
        engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
        let draft = PlanDraft {
            summary: "Write the exporter".into(),
            criteria: vec![CriterionPlan { number: 1, proof: ProofKind::BehaviourOrData, recipe: None }],
            ..Default::default()
        };
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("plan", draft));
        engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
        engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
        (fakes, engine)
    }

    fn last_prompt(fakes: &Fakes) -> String {
        fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone()
    }

    fn build(engine: &mut Engine, fakes: &Fakes) {
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Built"], 0.1, 3));
        engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
    }

    #[test]
    fn the_run_is_given_the_goal_and_done_when() {
        let (fakes, mut engine) = board(&workflow("goal = \"Export the board as JSON.\"\ndone_when = \"The file opens in a browser.\""));
        build(&mut engine, &fakes);
        let prompt = last_prompt(&fakes);
        assert!(prompt.contains("Export the board as JSON."), "{prompt}");
        assert!(prompt.contains("The file opens in a browser."), "{prompt}");
    }

    #[test]
    fn an_old_prompt_reaches_the_run_as_the_goal() {
        let (fakes, mut engine) = board(&workflow("prompt = \"Keep it small.\""));
        build(&mut engine, &fakes);
        assert!(last_prompt(&fakes).contains("Keep it small."));
    }

    // The Orchestrator.

    fn ready(fakes: &Fakes) -> Engine {
        {
            let mut state = fakes.store.saved.lock().unwrap();
            state.cards.push(Card {
                id: 1,
                title: "card 1".into(),
                phase: Phase::new("Building"),
                waiting: true,
                status: Status::Idle,
                kind: CardKind::Ticket,
                created_at: 0,
            });
            state.github.issues.entry(1).or_default().body = BODY.into();
            state.plans.insert(
                1,
                Plan {
                    summary: "Write the export module".into(),
                    proof_kinds: vec![ProofKind::None],
                    criteria: Default::default(),
                    split: Default::default(),
                    pr_group: vec![],
                    state: PlanState::Approved,
                    notes: vec![],
                    approved_at: Some(1),
                },
            );
        }
        fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
        fakes.repo.put("workflow.toml", &workflow("goal = \"Export the board as JSON.\"\ndone_when = \"The file opens in a browser.\""));
        let mut engine = Engine::new(fakes.ports(100)).unwrap();
        engine.dispatch(Command::SetOrchestrator { repo: REPO.into(), enabled: true }).unwrap();
        engine
    }

    fn wake(fakes: &Fakes, engine: &mut Engine, calls: Vec<Attempt>) {
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::attempting("o", calls));
        engine.dispatch(Command::WakeOrchestrator { repo: REPO.into() }).unwrap();
    }

    #[test]
    fn the_orchestrator_reads_the_goal_and_done_when_of_the_cards_phase() {
        let fakes = Fakes::new();
        let mut engine = ready(&fakes);
        wake(&fakes, &mut engine, vec![Attempt::board("read_card", json!({"card": 1}))]);
        let reply: Value = serde_json::from_str(&fakes.agent.replies()[0].text).unwrap();
        assert_eq!(reply["phase"]["goal"], "Export the board as JSON.");
        assert_eq!(reply["phase"]["done_when"], "The file opens in a browser.");
        // Done-when is given on its own: it is not a Check and counts for nothing in Proving.
        assert!(reply["proving"].is_null());
    }

    #[test]
    fn the_orchestrator_is_told_to_judge_against_them_and_name_what_fell_short() {
        let fakes = Fakes::new();
        let mut engine = ready(&fakes);
        wake(&fakes, &mut engine, vec![]);
        let prompt = last_prompt(&fakes);
        assert!(prompt.contains("done_when") && prompt.contains("what fell short"), "{prompt}");
    }

    #[test]
    fn done_when_is_not_a_check_and_changes_no_approval() {
        let (fakes, mut engine) = board(&workflow("done_when = \"Never true.\""));
        build(&mut engine, &fakes);
        let page = engine.card_page(1).unwrap();
        // The build ended cleanly; the card is where it would be without a done-when.
        let (fakes2, mut engine2) = board(&workflow(""));
        build(&mut engine2, &fakes2);
        let plain = engine2.card_page(1).unwrap();
        assert_eq!(page.card.phase, plain.card.phase);
        assert_eq!(page.card.status, plain.card.status);
        assert_eq!(page.proving.is_some(), plain.proving.is_some());
        assert_eq!(page.criteria.len(), plain.criteria.len());
    }
}
