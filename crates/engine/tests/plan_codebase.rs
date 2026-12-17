//! The plan names the Card's Codebase: the model reads what each Codebase owns, the plan shows
//! its choice with a reason, and approving it sets where the Card is built.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::{
    Card, Codebase, Command, Engine, Phase, PlanDraft, ProofKind, Status,
};

const API: &str = "/work/api";
const UI: &str = "/work/ui";
const FILE: &str = "[repo]\nbase_branch = \"main\"\n";

fn codebase(name: &str, folder: &str, owns: &str) -> Codebase {
    Codebase { name: name.into(), folder: folder.into(), git: true, owns: owns.into() }
}

/// A Factory of `codebases`, with Card 7 waiting in Planning.
fn factory(codebases: Vec<Codebase>) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    for c in &codebases {
        fakes.repo.put_in(&c.folder, "factory.toml", FILE);
    }
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.codebases = codebases;
        state.cards.push(Card {
            id: 7,
            title: "Show the export button".into(),
            phase: Phase::new("Planning"),
            waiting: false,
            status: Status::Idle,
            kind: Default::default(),
            created_at: 0,
            origin: Default::default(),
        });
    }
    let engine = Engine::new(fakes.ports(100)).unwrap();
    (fakes, engine)
}

fn two() -> (Fakes, Engine) {
    factory(vec![codebase("api", API, "the HTTP API and database"), codebase("ui", UI, "the React app, screens and styles")])
}

fn drafted(codebase: Option<&str>, reason: &str) -> PlanDraft {
    PlanDraft {
        summary: "Add the button".into(),
        proof_kinds: vec![ProofKind::None],
        codebase: codebase.map(Into::into),
        codebase_reason: reason.into(),
        ..Default::default()
    }
}

fn plan(fakes: &Fakes, engine: &mut Engine, draft: PlanDraft) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", draft));
    engine.dispatch(Command::PlanCard { card: 7, repo: API.into() }).unwrap();
}

#[test]
fn a_drafted_plan_names_one_codebase_and_a_reason_and_approving_it_sets_the_cards_codebase() {
    let (fakes, mut engine) = two();

    plan(&fakes, &mut engine, drafted(Some("ui"), "It is a screen, and the UI owns screens."));

    let shown = engine.card_page(7).unwrap().plan_codebase.unwrap();
    assert_eq!(shown.codebase.as_ref().map(|c| c.name.as_str()), Some("ui"));
    assert_eq!(shown.reason, "It is a screen, and the UI owns screens.");
    assert_eq!(engine.card_codebase(7).unwrap().name, "api", "nothing is set until the plan is approved");

    engine.dispatch(Command::ApprovePlan { card: 7 }).unwrap();

    assert_eq!(engine.card_codebase(7).unwrap().folder, UI);
}

#[test]
fn the_planning_prompt_lists_what_each_codebase_owns() {
    let (fakes, mut engine) = two();

    plan(&fakes, &mut engine, drafted(Some("ui"), "screens"));

    let prompt = fakes.agent.requests.lock().unwrap()[0].prompt.clone();
    assert!(prompt.contains("the HTTP API and database") && prompt.contains("the React app, screens and styles"), "{prompt}");
    assert!(prompt.contains(UI) && prompt.contains(API), "{prompt}");
}

#[test]
fn a_codebase_changed_on_the_plan_before_approval_is_kept() {
    let (fakes, mut engine) = two();
    plan(&fakes, &mut engine, drafted(Some("ui"), "screens"));

    engine.dispatch(Command::SetCardCodebase { card: 7, folder: API.into() }).unwrap();
    assert_eq!(engine.card_page(7).unwrap().plan_codebase.unwrap().codebase.unwrap().name, "api");
    engine.dispatch(Command::ApprovePlan { card: 7 }).unwrap();

    assert_eq!(engine.card_codebase(7).unwrap().folder, API);
}

#[test]
fn a_codebase_a_person_set_before_planning_is_not_overruled_by_the_plan() {
    let (fakes, mut engine) = two();
    engine.dispatch(Command::SetCardCodebase { card: 7, folder: API.into() }).unwrap();

    plan(&fakes, &mut engine, drafted(Some("ui"), "screens"));
    engine.dispatch(Command::ApprovePlan { card: 7 }).unwrap();

    assert_eq!(engine.card_codebase(7).unwrap().folder, API);
}

#[test]
fn an_undecidable_card_gets_a_question_and_its_plan_cannot_be_approved() {
    let (fakes, mut engine) = two();

    plan(&fakes, &mut engine, drafted(None, "It touches the export screen and the export endpoint equally."));

    let page = engine.card_page(7).unwrap();
    assert_eq!(page.plan_codebase.as_ref().unwrap().codebase, None);
    let asked = engine.state().orchestrator.questions.iter().filter(|q| q.card == 7 && q.open()).count();
    assert_eq!(asked, 1, "one open Question for the founder");
    assert_eq!(page.card.status, Status::NeedsYou);
    let err = engine.dispatch(Command::ApprovePlan { card: 7 }).unwrap_err().to_string();
    assert!(err.contains("Codebase"), "{err}");
    assert_eq!(engine.card_page(7).unwrap().card.phase, Phase::new("Planning"), "the Card did not start");
}

#[test]
fn answering_the_question_with_a_codebase_name_settles_it() {
    let (fakes, mut engine) = two();
    plan(&fakes, &mut engine, drafted(None, "Cannot tell."));
    let id = engine.state().orchestrator.questions.iter().find(|q| q.card == 7).unwrap().id;

    engine.dispatch(Command::AnswerQuestion { question: id, text: "The UI one".into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 7 }).unwrap();

    assert_eq!(engine.card_codebase(7).unwrap().folder, UI);
}

#[test]
fn picking_the_codebase_on_the_plan_lets_an_undecided_plan_be_approved() {
    let (fakes, mut engine) = two();
    plan(&fakes, &mut engine, drafted(None, "Cannot tell."));

    engine.dispatch(Command::SetCardCodebase { card: 7, folder: UI.into() }).unwrap();
    engine.dispatch(Command::ApprovePlan { card: 7 }).unwrap();

    assert_eq!(engine.card_codebase(7).unwrap().folder, UI);
}

#[test]
fn a_factory_with_one_codebase_skips_the_choice() {
    let (fakes, mut engine) = factory(vec![codebase("api", API, "everything")]);

    plan(&fakes, &mut engine, drafted(None, ""));

    assert!(engine.card_page(7).unwrap().plan_codebase.is_none());
    assert!(engine.state().orchestrator.questions.is_empty());
    let prompt = fakes.agent.requests.lock().unwrap()[0].prompt.clone();
    assert!(!prompt.contains("Codebase"), "{prompt}");
    engine.dispatch(Command::ApprovePlan { card: 7 }).unwrap();
}

#[test]
fn a_name_that_is_no_codebase_counts_as_unsure() {
    let (fakes, mut engine) = two();

    plan(&fakes, &mut engine, drafted(Some("billing"), "billing owns it"));

    assert_eq!(engine.card_page(7).unwrap().plan_codebase.unwrap().codebase, None);
    assert_eq!(engine.state().orchestrator.questions.len(), 1);
}
