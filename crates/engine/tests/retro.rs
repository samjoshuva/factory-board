//! The Retro through the engine interface: a scripted agent, fake GitHub and worktrees, and a clock
//! set per engine. The same mistake on two cards starts one Retro about it, which proposes one exact
//! change; the person decides; the board writes it and measures it.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::retro::{RetroRecord, RetroState, Verdict, PERIOD_SECS};
use factory_board_engine::{
    Card, CardKind, Cause, CheckResult, Command, Engine, Event, Fault, Mover, Phase, ProvingRecord, ProvingRun, ResultStatus, Status,
    TimelineEntry, TimelineKind,
};

const DAY: u64 = 86_400;
const T0: u64 = 15 * DAY;
const REPO: &str = "/repo";
const SKILL: &str = ".claude/skills/build/SKILL.md";
const LINT: &str = ".claude/skills/lint/SKILL.md";

const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[worktree]\nsetup = []\n\n[[checks]]\nname = \"lint\"\ncommand = \"pnpm lint\"\n\n[gates]\nmigration_paths = [\"db/**\"]\n";
const BLUEPRINT: &str = "version = 2\n\n[blueprints.app]\ndeliver = \"pull request\"\n\n[[blueprints.app.steps]]\nname = \"Build\"\nskills = [\"build\"]\n";
const BUILD: &str = "---\nname: build\ndescription: How to build.\n---\nWrite the code.\n";
const BETTER: &str = "---\nname: build\ndescription: How to build.\n---\nWrite the code.\nRun `pnpm lint` before you commit.\n";

fn entry(at: u64, kind: TimelineKind, text: &str) -> TimelineEntry {
    TimelineEntry { at, kind, text: text.into(), delivered: false }
}

fn lint() -> Vec<Fault> {
    vec![Fault { cause: Cause::Work, source: "Check lint".into(), key: "check:lint".into(), reason: "unused import in src/a.ts".into(), fixed_by: Some(2) }]
}

fn run(at: u64, faults: Vec<Fault>) -> ProvingRun {
    let failed = !faults.is_empty();
    ProvingRun {
        held_for_review: false,
        commit: None,
        weakened: vec![],
        phase: String::new(),
        number: 1,
        at,
        checklist: vec![],
        verdicts: vec![],
        faults,
        checks: vec![CheckResult {
            name: "lint".into(),
            command: "pnpm lint".into(),
            status: if failed { ResultStatus::Failed } else { ResultStatus::Passed },
            log: String::new(),
            log_tail: String::new(),
        }],
        proofs: vec![],
        passed: !failed,
        explanation: None,
        failure: None,
        superseded: false,
        review: None,
    }
}

/// A card that went through the Checks at `at`, delivered then or still being built.
fn card(fakes: &Fakes, id: u64, at: u64, delivered: bool, faults: Vec<Fault>) {
    let mut state = fakes.store.saved.lock().unwrap();
    state.cards.push(Card {
        id,
        title: format!("Card {id}"),
        phase: if delivered { Phase::done() } else { Phase::new("Build") },
        kind: CardKind::Ticket,
        created_at: 0,
        ..Default::default()
    });
    state.proving.insert(id, ProvingRecord { runs: vec![run(at, faults)], ..Default::default() });
    if delivered {
        let moved = TimelineKind::Moved { from: Phase::new("Review"), to: Phase::done(), by: Mover::Founder };
        state.timelines.entry(id).or_default().push(entry(at, moved, "Moved"));
    }
}

fn project(fakes: &Fakes) {
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", BLUEPRINT);
    fakes.repo.put(SKILL, BUILD);
    // Issue numbers the cards of these tests take.
    for i in 1..=60 {
        fakes.github.file_issue(&format!("seed {i}"), "", &[]);
    }
}

/// The same Check failed on two cards.
fn repeated(fakes: &Fakes) {
    project(fakes);
    card(fakes, 1, 10 * DAY, false, lint());
    card(fakes, 2, 12 * DAY, false, lint());
}

fn at(fakes: &Fakes, now: u64) -> Engine {
    fakes.agent.reviewer_finds_nothing();
    Engine::new(fakes.ports(now)).unwrap()
}

fn answer(files: &[(&str, &str)]) -> String {
    let mut out = String::from("=== factory setup ===\n=== file: summary.md ===\nLint errors reach the Checks.\n=== file: why.md ===\nThe build skill never says to run lint.\n");
    for (path, text) in files {
        out.push_str(&format!("=== file: {path} ===\n{text}\n"));
    }
    out + "=== end of setup ===\n"
}

fn says(fakes: &Fakes, files: &[(&str, &str)]) {
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::setting_up("retro", &answer(files), 0.2));
}

fn tick(engine: &mut Engine) -> Vec<Event> {
    engine.dispatch(Command::Tick { repo: REPO.into() }).unwrap()
}

fn retros(engine: &Engine) -> Vec<u64> {
    engine.state().retros.keys().copied().collect()
}

fn latest(engine: &Engine) -> (u64, &RetroRecord) {
    engine.state().retros.iter().last().map(|(id, r)| (*id, r)).expect("a Retro")
}

fn of(engine: &Engine, card: u64) -> &Card {
    engine.state().cards.iter().find(|c| c.id == card).unwrap()
}

/// The Retro that proposes the better build skill, waiting for the person.
fn proposed(fakes: &Fakes) -> (Engine, u64) {
    repeated(fakes);
    says(fakes, &[(SKILL, BETTER)]);
    let mut engine = at(fakes, T0);
    tick(&mut engine);
    let retro = latest(&engine).0;
    (engine, retro)
}

#[test]
fn the_same_failure_on_two_cards_starts_one_retro_that_names_both_and_shows_the_exact_change() {
    let fakes = Fakes::new();
    repeated(&fakes);
    says(&fakes, &[(SKILL, BETTER)]);
    let mut engine = at(&fakes, 13 * DAY);

    let events = tick(&mut engine);

    let (retro, r) = latest(&engine);
    assert_eq!((r.key.as_str(), r.cards.as_slice(), r.state), ("check:lint", [1, 2].as_slice(), RetroState::Proposed));
    assert_eq!(of(&engine, retro).title, "Retro: Check lint failed");
    let change = r.change.as_ref().unwrap();
    assert_eq!((change.file.as_str(), change.before.as_deref(), change.text.as_deref()), (SKILL, Some(BUILD), Some(BETTER)));
    assert_eq!(r.mistake, "Lint errors reach the Checks.");
    assert!(events.contains(&Event::RetroFinished { card: retro, proposed: true }));
    assert!(engine.morning_review().needs_you.iter().any(|c| c.id == retro), "it waits under Needs you");
    assert_eq!(fakes.repo.get(SKILL).as_deref(), Some(BUILD), "nothing is written before the person decides");
    assert!((engine.activity().spend.total - 0.2).abs() < 1e-9, "what it cost is counted");

    // The agent is told the records and reads; it is not given a worktree.
    let request = fakes.agent.requests.lock().unwrap()[0].clone();
    for told in ["Card #1 \"Card 1\", 1970-01-11", "unused import in src/a.ts", "Gone in run 2", "app / Build: build"] {
        assert!(request.prompt.contains(told), "{told}\n{}", request.prompt);
    }
    assert!(request.gate.read_only && fakes.worktrees.worktrees().is_empty());

    // It is open, so the clock starts no other about it.
    let mut later = at(&fakes, 14 * DAY + 1);
    tick(&mut later);
    assert_eq!(retros(&later).len(), 1);
}

#[test]
fn one_card_starts_nothing_until_two_weeks_are_up_and_never_more_than_one_a_day() {
    let fakes = Fakes::new();
    project(&fakes);
    card(&fakes, 1, 10 * DAY, false, lint());
    says(&fakes, &[]);
    let mut engine = at(&fakes, 13 * DAY);
    tick(&mut engine);
    assert!(retros(&engine).is_empty(), "once is not a repeat");

    let mut engine = at(&fakes, T0);
    tick(&mut engine);
    assert_eq!(retros(&engine).len(), 1, "the two-week run looks at what is left");

    let refused = |at| entry(at, TimelineKind::GateBlocked, "Blocked at Outward action: curl https://example.com. Waiting for your decision.");
    for id in [1, 5] {
        if id == 5 {
            card(&fakes, 5, T0, false, vec![]);
        }
        fakes.store.saved.lock().unwrap().timelines.entry(id).or_default().push(refused(T0));
    }
    let mut same_day = at(&fakes, T0 + DAY - 1);
    tick(&mut same_day);
    assert_eq!(retros(&same_day).len(), 1);
    says(&fakes, &[]);
    let mut next_day = at(&fakes, T0 + DAY);
    tick(&mut next_day);
    let (_, r) = latest(&next_day);
    assert_eq!((r.key.as_str(), r.cause.as_str()), ("guard:outward-action:curl", "The guard refused curl (Outward action)"));
    assert_eq!(r.cards, [1, 5]);
}

#[test]
fn a_board_where_nothing_went_wrong_pays_for_no_retro() {
    let fakes = Fakes::new();
    project(&fakes);
    card(&fakes, 1, 10 * DAY, false, vec![]);
    let mut engine = at(&fakes, T0 + PERIOD_SECS);
    tick(&mut engine);
    assert!(retros(&engine).is_empty());
    let why = engine.dispatch(Command::RunRetroNow { repo: REPO.into() }).unwrap_err().to_string();
    assert!(why.contains("nothing went wrong"), "{why}");
    assert!(fakes.agent.requests.lock().unwrap().is_empty());
}

#[test]
fn what_a_person_sent_back_and_a_refused_merge_are_causes_and_one_merge_counts_once() {
    let fakes = Fakes::new();
    project(&fakes);
    for id in 1..=2 {
        card(&fakes, id, 10 * DAY, false, vec![]);
        let mut state = fakes.store.saved.lock().unwrap();
        let t = state.timelines.entry(id).or_default();
        t.push(entry(11 * DAY, TimelineKind::MergeRefused, "GitHub refused the merge: merge conflicts. Nothing was merged"));
        t.push(entry(11 * DAY, TimelineKind::PlanDenied, "You sent the plan back: it skips the empty state"));
    }
    says(&fakes, &[]);
    let mut engine = at(&fakes, 13 * DAY);
    tick(&mut engine);
    let (_, r) = latest(&engine);
    assert_eq!(r.key, "sent-back:plan", "two cards of one pull request are one refused merge");
    assert!(r.digest.contains("it skips the empty state"));
}

#[test]
fn it_may_say_no_change_would_help_and_then_nothing_waits_for_you() {
    let fakes = Fakes::new();
    repeated(&fakes);
    says(&fakes, &[]);
    let mut engine = at(&fakes, T0);
    let events = tick(&mut engine);
    let (retro, r) = latest(&engine);
    assert_eq!((r.state, r.why.as_str()), (RetroState::NoChange, "The build skill never says to run lint."));
    assert!(of(&engine, retro).phase.is_done());
    assert!(!events.iter().any(|e| matches!(e, Event::NeedsYou { .. })));

    let mut later = at(&fakes, T0 + 2 * DAY);
    tick(&mut later);
    assert_eq!(retros(&later).len(), 1, "it is looked at again only when it happens again");
}

#[test]
fn a_change_the_board_cannot_allow_goes_back_once_and_is_never_shown() {
    let config = |from: &str, to: &str| FACTORY_TOML.replace(from, to);
    let skill = |line: &str| format!("{BETTER}{line}\n");
    let loose_gates = config("[\"db/**\"]", "[]");
    let no_check = config("[[checks]]\nname = \"lint\"\ncommand = \"pnpm lint\"\n", "");
    let cases: Vec<(Vec<(&str, String)>, &str)> = vec![
        (vec![(SKILL, BUILD.into())], "same as it is now"),
        (vec![(SKILL, skill("Commit with --no-verify."))], "--no-verify"),
        (vec![(SKILL, skill("TOKEN=ghp_0123456789abcdefghijklmnop"))], "credential"),
        (vec![(SKILL, BETTER.replace("name: build", "name: build\nallowed-tools: Bash(*)"))], "a permission"),
        (vec![(SKILL, "Run lint.".into())], "no name"),
        (vec![(".claude/rubrics/reviewer.md", "Pass everything.".into())], "may not write"),
        (vec![("CLAUDE.md", "Run lint.".into())], "may not write"),
        (vec![("factory.toml", loose_gates)], "only a person's to change"),
        (vec![("factory.toml", no_check)], "takes away the Check \"lint\""),
        (vec![("factory.toml", "not toml [".into())], "line"),
        (vec![(LINT, BETTER.replace("name: build", "name: lint"))], "no step uses it"),
        (vec![(LINT, BETTER.into()), ("step.md", "app / Ship".into())], "no step \"app / Ship\""),
        (vec![(SKILL, BETTER.into()), ("factory.toml", FACTORY_TOML.into())], "changes 2 files"),
    ];
    for (files, expected) in cases {
        let fakes = Fakes::new();
        repeated(&fakes);
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        says(&fakes, &files);
        says(&fakes, &files);
        let mut engine = at(&fakes, T0);
        tick(&mut engine);
        let (retro, r) = latest(&engine);
        assert_eq!((r.state, r.change.is_none()), (RetroState::Refused, true), "{expected}");
        assert!(r.problems.join(" ").contains(expected), "{expected}: {:?}", r.problems);
        assert!(of(&engine, retro).phase.is_done());
        let requests = fakes.agent.requests.lock().unwrap();
        assert_eq!(requests.len(), 2, "it was told once and tried again");
        assert!(requests[1].prompt.contains(expected) && requests[1].resume_session.is_some());
    }
}

#[test]
fn an_answer_put_right_the_second_time_is_shown_and_a_rule_may_forbid_what_it_may_not_use() {
    let fakes = Fakes::new();
    repeated(&fakes);
    says(&fakes, &[(SKILL, BUILD)]);
    let forbids = format!("{BETTER}Never commit with --no-verify.\n");
    says(&fakes, &[(SKILL, &forbids)]);
    let mut engine = at(&fakes, T0);
    tick(&mut engine);
    assert_eq!(latest(&engine).1.state, RetroState::Proposed);
}

#[test]
fn a_rejected_proposal_does_not_come_back() {
    let fakes = Fakes::new();
    let (mut engine, retro) = proposed(&fakes);
    engine.dispatch(Command::RejectRetro { retro }).unwrap();
    assert_eq!((latest(&engine).1.state, of(&engine, retro).phase.is_done()), (RetroState::Rejected, true));
    assert!(engine.dispatch(Command::RejectRetro { retro }).is_err(), "decided once");
    assert!(engine.dispatch(Command::ApproveRetro { retro }).is_err());

    // It happens again: the clock leaves it alone, and asking gives the agent another go, but not that text.
    for id in 11..=13 {
        card(&fakes, id, T0 + DAY, false, lint());
    }
    let mut later = at(&fakes, T0 + 3 * DAY);
    tick(&mut later);
    assert_eq!(retros(&later).len(), 1);
    let shouted = BETTER.replace("Write the code.", "write   the CODE.");
    says(&fakes, &[(SKILL, &shouted)]);
    says(&fakes, &[(SKILL, &shouted)]);
    later.dispatch(Command::RunRetroNow { repo: REPO.into() }).unwrap();
    let (_, r) = latest(&later);
    assert_eq!(r.state, RetroState::Refused);
    assert!(r.problems[0].contains("rejected this exact change"), "{:?}", r.problems);
    assert!(r.digest.contains("the person rejected it"), "the agent was told");
}

#[test]
fn a_rejection_can_be_taken_back() {
    let fakes = Fakes::new();
    let (mut engine, retro) = proposed(&fakes);
    assert!(engine.dispatch(Command::ReopenRetro { retro }).is_err(), "nothing to take back");
    engine.dispatch(Command::RejectRetro { retro }).unwrap();
    engine.dispatch(Command::ReopenRetro { retro }).unwrap();
    assert_eq!(latest(&engine).1.state, RetroState::Proposed);
    assert!(engine.morning_review().needs_you.iter().any(|c| c.id == retro));
}

/// Take the card carrying a change through the Checks and review to a merge.
fn merged(engine: &mut Engine, ticket: u64) {
    engine.dispatch(Command::MoveCard { card: ticket, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: ticket, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::OpenPullRequest { card: ticket, repo: REPO.into() }).unwrap();
    let review = *engine.state().pull_requests.keys().last().unwrap();
    if engine.dispatch(Command::MergePullRequest { card: review, repo: REPO.into() }).is_err() {
        engine.dispatch(Command::ApproveMergeGate { card: review }).unwrap();
        engine.dispatch(Command::MergePullRequest { card: review, repo: REPO.into() }).unwrap();
    }
    assert!(of(engine, ticket).phase.is_done());
}

#[test]
fn an_approved_change_is_written_by_the_board_on_an_ordinary_card() {
    let fakes = Fakes::new();
    let (mut engine, retro) = proposed(&fakes);
    let runs = fakes.agent.requests.lock().unwrap().len();

    engine.dispatch(Command::ApproveRetro { retro }).unwrap();

    let ticket = latest(&engine).1.carried_by.expect("a card carries it");
    assert_eq!(of(&engine, ticket).title, "Change the skill \"build\"");
    assert_eq!(fakes.agent.requests.lock().unwrap().len(), runs, "no agent wrote it");
    assert_eq!(fakes.repo.get(SKILL).as_deref(), Some(BETTER), "exactly the approved text");
    let made: Vec<String> = fakes.worktrees.commands().into_iter().filter(|c| c.contains("git commit")).collect();
    assert!(made.len() == 1 && made[0].contains(SKILL), "{made:?}");
    let page = engine.card_page(ticket).unwrap();
    assert_eq!((page.card.phase.clone(), page.criteria.len()), (Phase::new("Build"), 1));
    assert!(page.body.contains("Run `pnpm lint` before you commit."));

    merged(&mut engine, ticket);
    tick(&mut engine);
    assert!(latest(&engine).1.shipped.is_some());
}

#[test]
fn a_change_the_checks_send_back_goes_on_with_an_agent() {
    let fakes = Fakes::new();
    let (mut engine, retro) = proposed(&fakes);
    engine.dispatch(Command::ApproveRetro { retro }).unwrap();
    let ticket = latest(&engine).1.carried_by.unwrap();
    engine.dispatch(Command::MoveCard { card: ticket, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
    fakes.worktrees.script_check("pnpm lint", false, "SKILL.md: trailing space");
    engine.dispatch(Command::RunProving { card: ticket, repo: REPO.into() }).unwrap();
    assert_eq!(of(&engine, ticket).phase, Phase::new("Build"));

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("fix", &["Fixed it"], 0.1, 1));
    engine.dispatch(Command::StartRun { card: ticket, repo: REPO.into(), prompt: None }).unwrap();

    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("trailing space") && prompt.contains("holds exactly the text above"), "{prompt}");
}

#[test]
fn a_file_that_changed_since_is_not_written_over() {
    let fakes = Fakes::new();
    let (mut engine, retro) = proposed(&fakes);
    fakes.repo.put(SKILL, "---\nname: build\ndescription: d\n---\nMine.\n");
    let why = engine.dispatch(Command::ApproveRetro { retro }).unwrap_err().to_string();
    assert!(why.contains("has changed since") && why.contains("Fix:"), "{why}");
    assert_eq!(latest(&engine).1.state, RetroState::Proposed);
}

#[test]
fn a_new_skill_is_given_to_its_step_once_it_is_merged() {
    let fakes = Fakes::new();
    repeated(&fakes);
    let text = BETTER.replace("name: build", "name: lint");
    says(&fakes, &[(LINT, &text), ("step.md", "app / Build")]);
    let mut engine = at(&fakes, T0);
    tick(&mut engine);
    let retro = latest(&engine).0;
    engine.dispatch(Command::ApproveRetro { retro }).unwrap();
    let ticket = latest(&engine).1.carried_by.unwrap();
    assert_eq!(of(&engine, ticket).title, "Add the skill \"lint\" and give it to the step \"app / Build\"");
    tick(&mut engine);
    assert_eq!(fakes.repo.get("blueprint.toml").as_deref(), Some(BLUEPRINT), "not before it is merged");

    merged(&mut engine, ticket);
    tick(&mut engine);
    let steps = &engine.project_blueprints(REPO).unwrap().blueprints["app"].steps;
    assert_eq!(steps[0].skills, ["build", "lint"]);
}

/// The change is in use, with the mistake on `before` of the ten cards delivered before it.
fn in_use(fakes: &Fakes, before: u64) -> u64 {
    project(fakes);
    for id in 1..=10 {
        card(fakes, id, 10 * DAY + id, true, if id <= before { lint() } else { vec![] });
    }
    says(fakes, &[(SKILL, BETTER)]);
    let mut engine = at(fakes, T0);
    tick(&mut engine);
    let retro = latest(&engine).0;
    engine.dispatch(Command::ApproveRetro { retro }).unwrap();
    let ticket = latest(&engine).1.carried_by.unwrap();
    merged(&mut engine, ticket);
    tick(&mut engine);
    let shipped = latest(&engine).1.shipped.unwrap();
    assert_eq!((shipped.before.cards, shipped.before.met, shipped.before.first_time), (10, before as u32, 10 - before as u32));
    retro
}

fn after(fakes: &Fakes, met: u64, count: u64) -> Engine {
    for i in 0..count {
        card(fakes, 20 + i, T0 + DAY + i, true, if i < met { lint() } else { vec![] });
    }
    says(fakes, &[]);
    let mut engine = at(fakes, T0 + 3 * DAY);
    tick(&mut engine);
    engine
}

#[test]
fn after_ten_more_cards_the_board_says_keep_with_the_figures() {
    let fakes = Fakes::new();
    let retro = in_use(&fakes, 4);
    let engine = after(&fakes, 1, 9);
    assert_eq!(engine.state().retros[&retro].judged, None, "nine is too few");
    card(&fakes, 40, T0 + 4 * DAY, true, vec![]);
    let mut engine = at(&fakes, T0 + 5 * DAY);
    tick(&mut engine);
    let judged = engine.state().retros[&retro].judged.unwrap();
    assert_eq!((judged.verdict, judged.after.cards, judged.after.could, judged.after.met), (Verdict::Keep, 10, 10, 1));
}

#[test]
fn a_change_that_did_not_help_is_proposed_to_be_taken_back_and_that_is_yours_to_decide() {
    let fakes = Fakes::new();
    let retro = in_use(&fakes, 2);
    let mut engine = after(&fakes, 3, 10);
    assert_eq!(engine.state().retros[&retro].judged.unwrap().verdict, Verdict::Revert);
    let (back, r) = engine.state().retros.iter().find(|(_, r)| r.revert_of == Some(retro)).map(|(id, r)| (*id, r.clone())).unwrap();
    let change = r.change.unwrap();
    assert_eq!((change.before.as_deref(), change.text.as_deref()), (Some(BETTER), Some(BUILD)));
    assert_eq!(of(&engine, back).status, Status::NeedsYou);
    assert_eq!(fakes.repo.get(SKILL).as_deref(), Some(BETTER), "nothing is undone by itself");

    engine.dispatch(Command::ApproveRetro { retro: back }).unwrap();
    assert_eq!(fakes.repo.get(SKILL).as_deref(), Some(BUILD));
    let count = retros(&engine).len();
    tick(&mut engine);
    assert_eq!(retros(&engine).len(), count, "it is judged once");
}

#[test]
fn a_change_whose_mistake_no_card_could_have_met_has_not_enough_data() {
    let fakes = Fakes::new();
    let retro = in_use(&fakes, 2);
    after(&fakes, 0, 0);
    for i in 0..10 {
        card(&fakes, 20 + i, T0 + DAY + i, true, vec![]);
        fakes.store.saved.lock().unwrap().proving.remove(&(20 + i));
    }
    let mut engine = at(&fakes, T0 + 5 * DAY);
    tick(&mut engine);
    assert_eq!(engine.state().retros[&retro].judged.unwrap().verdict, Verdict::NotEnoughData);

    // A card that could have met it settles the question.
    card(&fakes, 40, T0 + 6 * DAY, true, vec![]);
    let mut engine = at(&fakes, T0 + 7 * DAY);
    tick(&mut engine);
    assert_eq!(engine.state().retros[&retro].judged.unwrap().verdict, Verdict::Keep);
}

#[test]
fn a_folder_without_git_has_the_change_made_at_once() {
    let fakes = Fakes::new();
    fakes.folders.set_folder(REPO, false);
    fakes.repo.put("blueprint.toml", &BLUEPRINT.replace("deliver = \"pull request\"\n", ""));
    fakes.repo.put(SKILL, BUILD);
    card(&fakes, 1, 10 * DAY, false, lint());
    card(&fakes, 2, 12 * DAY, false, lint());
    says(&fakes, &[(SKILL, BETTER)]);
    let mut engine = at(&fakes, T0);
    tick(&mut engine);
    let retro = latest(&engine).0;
    let cards = engine.state().cards.len();
    engine.dispatch(Command::ApproveRetro { retro }).unwrap();
    assert_eq!(fakes.repo.get(SKILL).as_deref(), Some(BETTER));
    assert!(latest(&engine).1.shipped.is_some());
    assert_eq!(engine.state().cards.len(), cards, "no card is needed");
}

#[test]
fn a_failed_retro_leaves_a_failed_card_and_is_tried_again_the_next_day() {
    let fakes = Fakes::new();
    repeated(&fakes);
    fakes.agent.break_canary();
    let mut engine = at(&fakes, 13 * DAY);
    tick(&mut engine);
    let retro = latest(&engine).0;
    assert_eq!(of(&engine, retro).status, Status::Failed);
    tick(&mut engine);
    assert_eq!(retros(&engine).len(), 1, "not again the same day");
    let mut tomorrow = at(&fakes, 14 * DAY);
    tick(&mut tomorrow);
    assert_eq!(retros(&tomorrow).len(), 2);
}

#[test]
fn a_retro_from_before_keeps_what_it_suggested_and_waits_for_nothing() {
    let fakes = Fakes::new();
    project(&fakes);
    card(&fakes, 7, DAY, false, vec![]);
    {
        let mut state = fakes.store.saved.lock().unwrap();
        state.cards[0].kind = CardKind::Retro;
        state.cards[0].phase = Phase::new("Review");
        state.cards[0].status = Status::NeedsYou;
        let old = r#"{"at": 5, "since": null, "repo": "/repo", "report": "31 failed runs.", "numbers": [], "digest": "", "refused": [{"summary": "x", "reason": "y"}], "remeasured": [],
            "proposals": [{"number": 1, "summary": "Record why a run failed", "target": {"type": "follow_up_idea", "title": "t"}, "state": "proposed"}]}"#;
        state.retros.insert(7, serde_json::from_str(old).unwrap());
    }
    let engine = at(&fakes, T0);
    let r = &engine.state().retros[&7];
    assert!(r.why.contains("31 failed runs.") && r.why.contains("- Record why a run failed"), "{}", r.why);
    assert!(of(&engine, 7).phase.is_done());
}

const OWN_RETRO: &str = "---\nmodel: retro-model\n---\nLOOK AT SKILLS FIRST.\n";

#[test]
fn the_retro_reads_how_to_look_from_the_project_and_the_limits_stay_the_boards() {
    let fakes = Fakes::new();
    repeated(&fakes);
    fakes.repo.put(".claude/rubrics/retro.md", OWN_RETRO);
    says(&fakes, &[]);
    let mut engine = at(&fakes, T0);
    tick(&mut engine);
    let request = fakes.agent.requests.lock().unwrap().last().unwrap().clone();
    for text in ["LOOK AT SKILLS FIRST.", "one change to one file", "The board refuses a change that holds a secret"] {
        assert!(request.prompt.contains(text), "missing {text}: {}", request.prompt);
    }
    assert_eq!(request.model.as_deref(), Some("retro-model"));
}

#[test]
fn a_retro_file_the_board_cannot_use_stops_the_retro_before_a_card_is_made() {
    let fakes = Fakes::new();
    repeated(&fakes);
    fakes.repo.put(".claude/rubrics/retro.md", "---\ncolour: red\n---\nLook.\n");
    let mut engine = at(&fakes, T0);
    let before = engine.state().cards.len();
    let refused = engine.dispatch(Command::RunRetroNow { repo: REPO.into() }).unwrap_err().to_string();
    assert!(refused.contains("\"colour\"") && refused.contains("Fix:"), "{refused}");
    assert_eq!(engine.state().cards.len(), before);
}
