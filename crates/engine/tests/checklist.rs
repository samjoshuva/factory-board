//! A step's own `check` lines in Checks: a second, read-only agent scores the work against them.

use factory_board_engine::fakes::{Attempt, Fakes, ScriptedRun};
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::{
    Command, CriterionPlan, Engine, ItemScore, Mover, Phase, PlanDraft, ProofKind, ResultStatus, Status,
    TimelineKind,
};

const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[limits]\nretries = 1\n";

const BLUEPRINT: &str = r#"
version = 2

[blueprints.writing]
deliver = "pull request"

[[blueprints.writing.steps]]
name = "Plan"
approve = true

[[blueprints.writing.steps]]
name = "Draft"
check = ["Has a title", "Cites a source", "No jargon"]
"#;

const REPO: &str = "/repo";

fn scores(list: &[(u32, bool, &str)]) -> ScriptedRun {
    ScriptedRun {
        messages: vec![AgentMessage::Scores(
            list.iter().map(|(n, pass, why)| ItemScore { number: *n, pass: *pass, reason: (*why).into(), ask: None }).collect(),
        )],
        outcome: RunOutcome::Completed,
        attempts: vec![],
    }
}

fn scoring_card() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", BLUEPRINT);
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    fakes.github.file_issue("Essay", "Write it.\n\n## Acceptance criteria\n\n1. Reads well\n", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::PromoteToTicket { card: 1, criteria: vec![] }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning(
        "plan",
        PlanDraft {
            summary: "Write".into(),
            criteria: vec![CriterionPlan { number: 1, proof: ProofKind::None, recipe: None, page: None }],
            ..Default::default()
        },
    ));
    engine.dispatch(Command::PlanCard { card: 1, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 1 }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("build", &["Drafted"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 1, repo: REPO.into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    (fakes, engine)
}

fn score(engine: &mut Engine) {
    engine.dispatch(Command::RunProving { card: 1, repo: REPO.into() }).unwrap();
}

#[test]
fn each_item_shows_a_pass_or_fail_with_a_reason() {
    let (fakes, mut engine) = scoring_card();
    fakes.agent.scripted.lock().unwrap().push(scores(&[
        (1, true, "Title is Essay"),
        (2, true, "Cites the 2024 report"),
        (3, true, "Plain words throughout"),
    ]));
    score(&mut engine);

    let run = &engine.card_page(1).unwrap().proving.unwrap().runs[0];
    assert!(run.passed);
    let seen: Vec<_> = run.checklist.iter().map(|i| (i.item.as_str(), i.status, i.reason.as_str())).collect();
    assert_eq!(seen[1], ("Cites a source", ResultStatus::Passed, "Cites the 2024 report"));
    assert_eq!(seen.len(), 3);
    // The reviewer reads the change after the lines are scored.
    let prompt = fakes.agent.requests.lock().unwrap().iter().rev().nth(1).unwrap().prompt.clone();
    assert!(prompt.contains("1. Has a title") && prompt.contains("3. No jargon"), "{prompt}");
}

#[test]
fn a_failed_item_sends_the_card_back_with_the_reasons() {
    let (fakes, mut engine) = scoring_card();
    fakes.agent.scripted.lock().unwrap().push(scores(&[(1, true, "ok"), (2, false, "No source is named"), (3, true, "ok")]));
    score(&mut engine);

    assert_eq!(engine.state().cards[0].phase, Phase::new("Draft"));
    let record = engine.card_page(1).unwrap().proving.unwrap();
    assert!(!record.runs[0].passed);
    assert_eq!(record.runs[0].checklist[1].status, ResultStatus::Failed);
    let feedback = record.feedback.unwrap_or_default();
    assert!(feedback.contains("Cites a source") && feedback.contains("No source is named"), "{feedback}");
}

#[test]
fn an_item_the_scorer_left_out_does_not_pass() {
    let (fakes, mut engine) = scoring_card();
    fakes.agent.scripted.lock().unwrap().push(scores(&[(1, true, "ok")]));
    score(&mut engine);
    let run = &engine.card_page(1).unwrap().proving.unwrap().runs[0];
    assert!(!run.passed);
    assert_eq!(run.checklist[2].status, ResultStatus::Failed);
}

#[test]
fn the_scoring_agent_cannot_change_the_work() {
    let (fakes, mut engine) = scoring_card();
    let mut run = scores(&[(1, true, "ok"), (2, true, "ok"), (3, true, "ok")]);
    run.attempts = vec![Attempt::tool("Write", serde_json::json!({ "file_path": "draft.md" }))];
    fakes.agent.scripted.lock().unwrap().push(run);
    score(&mut engine);

    let request = fakes.agent.requests.lock().unwrap().last().unwrap().clone();
    assert!(request.gate.read_only);
    assert!(engine.timeline(1).iter().any(|e| e.text.contains("scoring agent tried")), "the attempt is recorded");
}

#[test]
fn a_person_overrides_a_failed_item_with_a_note_and_it_is_recorded() {
    let (fakes, mut engine) = scoring_card();
    // One retry is allowed; the second failure stops the card for the person.
    for _ in 0..2 {
        fakes.agent.scripted.lock().unwrap().push(scores(&[(1, true, "ok"), (2, false, "No source"), (3, true, "ok")]));
        score(&mut engine);
        engine.dispatch(Command::MoveCard { card: 1, to: Phase::new("Checks"), by: Mover::Agent }).ok();
    }
    assert_eq!(engine.state().cards[0].status, Status::NeedsYou);

    let blank = Command::OverrideChecklist { card: 1, run: 2, item: 2, note: "  ".into() };
    assert!(engine.dispatch(blank).is_err(), "a note is required");
    let note = "Source is in the footnote";
    engine.dispatch(Command::OverrideChecklist { card: 1, run: 2, item: 2, note: note.into() }).unwrap();

    let record = engine.card_page(1).unwrap().proving.unwrap();
    let item = &record.runs[1].checklist[1];
    assert_eq!(item.status, ResultStatus::Failed, "the score itself is kept");
    assert_eq!(item.overridden.as_ref().unwrap().note, note);
    // The reviewer had not read that work yet, so the next run keeps the override and reaches it.
    assert!(!record.runs[1].passed);
    fakes.agent.scripted.lock().unwrap().push(scores(&[(1, true, "ok"), (2, false, "No source"), (3, true, "ok")]));
    score(&mut engine);
    let record = engine.card_page(1).unwrap().proving.unwrap();
    assert!(record.runs[2].passed && record.stopped.is_none(), "{:?}", record.runs[2].explanation);
    assert!(engine.timeline(1).iter().any(|e| matches!(e.kind, TimelineKind::ProofRecorded) && e.text.contains(note)));
    // The run passed with the override, so the checks count as passed and the card may be sent on.
    engine.dispatch(Command::SendToReview { card: 1, approve_unproved: true }).unwrap();
    assert_eq!(engine.state().cards[0].phase, Phase::new("Review"));
}

#[test]
fn the_scorers_cost_is_entered_in_the_ledger() {
    let (fakes, mut engine) = scoring_card();
    let mut run = scores(&[(1, true, "ok"), (2, true, "ok"), (3, true, "ok")]);
    run.messages.push(AgentMessage::Usage { cost_usd: 0.4, turns: 3 });
    fakes.agent.scripted.lock().unwrap().push(run);

    score(&mut engine);

    let card = engine.activity().cards.into_iter().find(|c| c.card == 1).unwrap();
    assert!((card.cost_usd - 0.6).abs() < 1e-9, "plan 0.1, build 0.1 and scorer 0.4, got {}", card.cost_usd);
    assert_eq!(card.agent_runs, 4, "the reviewer is the fourth");
}

#[test]
fn a_line_only_a_person_can_meet_asks_them_and_the_answer_goes_to_the_builder() {
    let (fakes, mut engine) = scoring_card();
    let mut run = scores(&[(1, true, "ok"), (2, false, "No source is named"), (3, true, "ok")]);
    if let AgentMessage::Scores(list) = &mut run.messages[0] {
        list[1].ask = Some("Which report may we cite?".into());
    }
    fakes.agent.scripted.lock().unwrap().push(run);
    score(&mut engine);

    let record = engine.card_page(1).unwrap().proving.unwrap();
    assert_eq!((engine.state().cards[0].phase.as_str(), engine.state().cards[0].status, record.retries_used), ("Checks", Status::NeedsYou, 0));
    engine.dispatch(Command::ConnectFolder { folder: REPO.into() }).unwrap();
    let asked = engine.founder_questions();
    assert_eq!(asked[0].text, "Which report may we cite?");

    engine.dispatch(Command::AnswerQuestion { question: asked[0].id, text: "The 2024 one".into() }).unwrap();
    assert_eq!((engine.state().cards[0].phase.as_str(), engine.state().cards[0].status), ("Draft", Status::Idle));
    assert_eq!(engine.jobs_after_answer(1).len(), 1, "the builder goes on by itself");
}

#[test]
fn letting_the_line_through_withdraws_the_question() {
    let (fakes, mut engine) = scoring_card();
    let mut run = scores(&[(1, true, "ok"), (2, false, "No source is named"), (3, true, "ok")]);
    if let AgentMessage::Scores(list) = &mut run.messages[0] {
        list[1].ask = Some("Which report may we cite?".into());
    }
    fakes.agent.scripted.lock().unwrap().push(run);
    score(&mut engine);
    engine.dispatch(Command::OverrideChecklist { card: 1, run: 1, item: 2, note: "None is needed".into() }).unwrap();
    fakes.agent.scripted.lock().unwrap().push(scores(&[(1, true, "ok"), (2, false, "No source"), (3, true, "ok")]));
    score(&mut engine);

    assert!(engine.founder_questions().is_empty());
    assert!(engine.card_page(1).unwrap().proving.unwrap().runs[1].passed);
}
