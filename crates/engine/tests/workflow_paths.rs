//! Paths in the Workflow file: where a phase leads, with conditions in plain words, and the
//! rules that keep a path from getting round an approval or the Checks.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::workflow::{holds_floor, not_runnable, parse, read, Path, PathKind, PathTo, PhasePath, DEFAULT_WORKFLOW};
use factory_board_engine::{Card, Command, Engine, Event, Mover, Phase, Status};

/// The software Workflow with a Docs phase between Building and Proving.
fn with_docs() -> String {
    DEFAULT_WORKFLOW.replace(
        "[[workflows.software.phases]]\nname = \"Proving\"",
        "[[workflows.software.phases]]\nname = \"Docs\"\nstep = \"agent\"\n\n[[workflows.software.phases]]\nname = \"Proving\"",
    )
}

/// `with_docs`, with `extra` lines added after the named phase's `step` line.
fn edited(phase: &str, extra: &str) -> String {
    let text = with_docs();
    let at = text.find(&format!("name = \"{phase}\"")).expect("phase");
    let line_end = at + text[at..].find("\nstep = ").unwrap();
    let after = line_end + 1 + text[line_end + 1..].find('\n').unwrap();
    format!("{}\n{}{}", &text[..after], extra, &text[after..])
}

fn problems_of(text: &str) -> Vec<String> {
    match read(text) {
        Ok((_, all)) => all,
        Err(p) => p,
    }
}

fn refused(text: &str) -> String {
    problems_of(text).join("\n")
}

fn paths(text: &str, phase: &str) -> Vec<Path> {
    let file = parse(text).unwrap_or_else(|p| panic!("{p:?}"));
    let flow = &file.workflows["software"];
    flow.paths_from(flow.index_of(phase).unwrap())
}

fn path(kind: PathKind, to: PathTo, when: Option<&str>) -> Path {
    Path { kind, to, when: when.map(String::from) }
}

#[test]
fn a_phase_without_a_list_leads_to_the_next_phase() {
    assert!(problems_of(&with_docs()).is_empty());
    assert_eq!(paths(&with_docs(), "Building"), vec![path(PathKind::Next, PathTo::Phase(2), None)]);
}

#[test]
fn an_agent_phase_lists_its_destinations_in_order_with_plain_conditions() {
    let text = edited("Building", "paths = [{ to = \"Proving\", when = \"no docs change\" }, { to = \"Docs\" }]");
    assert!(problems_of(&text).is_empty(), "{:?}", problems_of(&text));
    assert_eq!(
        paths(&text, "Building"),
        vec![
            path(PathKind::Next, PathTo::Phase(3), Some("no docs change")),
            path(PathKind::Next, PathTo::Phase(2), None),
        ]
    );
}

#[test]
fn only_the_last_of_several_destinations_may_have_no_condition() {
    let text = edited("Building", "paths = [{ to = \"Proving\" }, { to = \"Docs\" }]");
    assert!(refused(&text).contains("only the last"), "{}", refused(&text));
}

#[test]
fn a_task_phase_lists_destinations_too() {
    let text = DEFAULT_WORKFLOW.replace(
        "[[workflows.software.phases]]\nname = \"Proving\"",
        "[[workflows.software.phases]]\nname = \"Sign-off\"\nstep = \"task\"\nprompt = \"Call the client.\"\npaths = [{ to = \"Proving\" }]\n\n[[workflows.software.phases]]\nname = \"Proving\"",
    );
    assert!(problems_of(&text).is_empty(), "{:?}", problems_of(&text));
}

#[test]
fn an_approval_declares_where_approved_and_changes_requested_lead() {
    let text = edited("Review", "approved = \"Done\"\nchanges = \"Building\"");
    assert!(problems_of(&text).is_empty(), "{:?}", problems_of(&text));
    assert_eq!(
        paths(&text, "Review"),
        vec![path(PathKind::Next, PathTo::Done, None), path(PathKind::Fail, PathTo::Phase(1), None)]
    );
    // Without them it is the next phase and the way back, as before.
    assert_eq!(
        paths(&with_docs(), "Review"),
        vec![path(PathKind::Next, PathTo::Done, None), path(PathKind::Fail, PathTo::Phase(2), None)]
    );
}

#[test]
fn a_checks_phase_destinations_apply_after_a_pass_and_its_failure_route_is_unchanged() {
    let text = edited("Proving", "paths = [{ to = \"Review\" }]");
    assert_eq!(
        paths(&text, "Proving"),
        vec![path(PathKind::Next, PathTo::Phase(4), None), path(PathKind::Fail, PathTo::Phase(1), None)]
    );
}

#[test]
fn a_destination_that_does_not_exist_is_reported() {
    let text = edited("Building", "paths = [{ to = \"Nowhere\" }]");
    assert!(refused(&text).contains("\"Nowhere\""), "{}", refused(&text));
    let text = edited("Review", "changes = \"Nowhere\"");
    assert!(refused(&text).contains("\"Nowhere\""), "{}", refused(&text));
}

#[test]
fn paths_belong_to_phases_that_can_have_them() {
    assert!(refused(&edited("Review", "paths = [{ to = \"Done\" }]")).contains("approved"));
    assert!(refused(&edited("Building", "approved = \"Done\"")).contains("approval"));
}

#[test]
fn a_phase_nothing_leads_to_is_reported() {
    // Docs is skipped by Building, and changes requested no longer lead to it.
    let text = edited("Building", "paths = [{ to = \"Proving\" }]")
        .replace("name = \"Review\"\nstep = \"approval\"", "name = \"Review\"\nstep = \"approval\"\nchanges = \"Building\"");
    let out = refused(&text);
    assert!(out.contains("\"Docs\"") && out.contains("nothing leads to"), "{out}");
}

#[test]
fn phases_with_no_way_to_done_are_reported_in_one_line() {
    let text = edited("Docs", "paths = [{ to = \"Building\" }]");
    let text = text.replacen(
        "name = \"Building\"\nstep = \"agent\"",
        "name = \"Building\"\nstep = \"agent\"\npaths = [{ to = \"Docs\" }]",
        1,
    );
    let all = problems_of(&text);
    let lines: Vec<&String> = all.iter().filter(|p| p.contains("no way to Done")).collect();
    assert_eq!(lines.len(), 1, "{all:?}");
    assert!(lines[0].contains("\"Building\"") && lines[0].contains("\"Docs\""));
}

#[test]
fn a_path_into_delivery_with_no_approval_after_the_last_agent_phase_is_refused() {
    let text = edited("Proving", "paths = [{ to = \"Done\" }]");
    let out = refused(&text);
    assert!(out.contains("Proving") && out.contains("without an approval"), "{out}");
    // Naming the delivery phase is the same thing.
    let text = edited("Proving", "paths = [{ to = \"Merge\" }]");
    assert!(refused(&text).contains("without an approval"));
}

#[test]
fn a_path_into_delivery_that_gets_round_the_checks_is_refused() {
    let text = edited("Building", "paths = [{ to = \"Review\" }]");
    let out = refused(&text);
    assert!(out.contains("without the checks"), "{out}");
    // A Workflow with no checks phase has nothing to get round.
    let no_checks = DEFAULT_WORKFLOW
        .replace("[[workflows.software.phases]]\nname = \"Proving\"\nstep = \"checks\"\nproject_checks = true\njudge_criteria = true\non_fail = { back_to = \"Building\" }\n\n", "")
        .replace("name = \"Building\"\nstep = \"agent\"", "name = \"Building\"\nstep = \"agent\"\npaths = [{ to = \"Review\" }]");
    assert!(not_runnable(&parse(&no_checks).unwrap()).is_empty());
}

#[test]
fn loops_cannot_hide_an_unsafe_route_to_delivery() {
    // Changes requested leads to a fix-up phase that goes straight on to delivery.
    let text = DEFAULT_WORKFLOW
        .replace(
            "[[workflows.software.phases]]\nname = \"Merge\"",
            "[[workflows.software.phases]]\nname = \"Fixup\"\nstep = \"agent\"\npaths = [{ to = \"Done\" }]\n\n[[workflows.software.phases]]\nname = \"Merge\"",
        )
        .replace("name = \"Review\"\nstep = \"approval\"", "name = \"Review\"\nstep = \"approval\"\napproved = \"Merge\"\nchanges = \"Fixup\"");
    let out = refused(&text);
    assert!(out.contains("\"Fixup\": its path to delivery can be taken without an approval"), "{out}");
    // A loop that goes back through the gates is fine.
    let ok = edited("Review", "changes = \"Docs\"");
    assert!(problems_of(&ok).is_empty(), "{:?}", problems_of(&ok));
}

#[test]
fn the_rules_hold_for_a_base_override() {
    let text = format!(
        "{}\n[workflows.hotfix]\nbase = \"software\"\nlabels = [\"hotfix\"]\n\n[workflows.hotfix.override.Building]\npaths = [{{ to = \"Review\" }}]\n",
        DEFAULT_WORKFLOW
    );
    let (_, all) = read(&text).unwrap();
    assert!(all.iter().any(|p| p.contains("hotfix") && p.contains("checks")), "{all:?}");
    // An override that stays on the safe road is read as written.
    let safe = text.replace("{ to = \"Review\" }", "{ to = \"Proving\" }");
    let (file, all2) = read(&safe).unwrap();
    assert!(all2.is_empty(), "{all2:?}");
    let building = file.workflows["hotfix"].index_of("Building").unwrap();
    assert_eq!(file.workflows["hotfix"].paths_from(building).len(), 1);
}

#[test]
fn a_pinned_version_with_an_unsafe_path_is_never_followed() {
    let file = parse(&with_docs()).unwrap();
    let mut flow = file.workflows["software"].clone();
    assert!(holds_floor("software", &flow));
    let building = flow.index_of("Building").unwrap();
    flow.phases[building].paths = vec![PhasePath { to: "Review".into(), when: None }];
    assert!(!holds_floor("software", &flow));
}

#[test]
fn existing_files_keep_their_meaning() {
    for text in [DEFAULT_WORKFLOW, include_str!("../src/seo_article.toml"), include_str!("../src/software.toml")] {
        let file = parse(text).unwrap();
        assert!(not_runnable(&file).is_empty());
    }
}

// The founder moves along paths, and may not enter the approval before the checks have passed.

const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n\n[limits]\nretries = 2\n";

fn card_in(phase: &str, waiting: bool, text: &str) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("workflow.toml", text);
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 7,
        title: "Export".into(),
        phase: Phase::new(phase),
        waiting,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0,
    });
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 3));
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    (fakes, engine)
}

fn moved(engine: &mut Engine, to: &str) -> Vec<Event> {
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new(to), by: Mover::Founder }).unwrap()
}

fn here(engine: &Engine) -> String {
    engine.state().cards[0].phase.to_string()
}

#[test]
fn the_founder_moves_a_card_along_a_declared_path_and_anywhere_else_he_could() {
    let text = edited("Building", "paths = [{ to = \"Proving\", when = \"no docs change\" }, { to = \"Docs\" }]");
    let (_f, mut engine) = card_in("Building", false, &text);
    moved(&mut engine, "Docs");
    assert_eq!(here(&engine), "Docs");
    moved(&mut engine, "Building");
    assert_eq!(here(&engine), "Building");
    moved(&mut engine, "Proving");
    assert_eq!(here(&engine), "Proving");
}

#[test]
fn a_founder_move_into_the_approval_needs_the_checks_to_have_passed_since_the_last_agent_phase() {
    let (_f, mut engine) = card_in("Building", true, &with_docs());
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    let events = moved(&mut engine, "Review");
    assert!(
        events.iter().any(|e| matches!(e, Event::MoveRefused { reason, .. } if reason.contains("checks"))),
        "{events:?}"
    );
    assert_eq!(here(&engine), "Building");
}

#[test]
fn once_the_checks_pass_the_founder_may_send_it_on_until_an_agent_works_on_it_again() {
    let (_f, mut engine) = card_in("Building", true, DEFAULT_WORKFLOW);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Review");
    assert_eq!(here(&engine), "Review");

    // Back to the agent, and straight to the approval again: refused.
    moved(&mut engine, "Building");
    let events = moved(&mut engine, "Review");
    assert!(events.iter().any(|e| matches!(e, Event::MoveRefused { .. })), "{events:?}");
    // Moving it to the checks phase does not make them pass.
    moved(&mut engine, "Proving");
    let sent = engine.dispatch(Command::SendToReview { card: 7, approve_unproved: true }).unwrap();
    assert!(sent.iter().any(|e| matches!(e, Event::MoveRefused { .. })), "{sent:?}");
    assert_eq!(here(&engine), "Proving");
}

#[test]
fn a_line_with_no_declared_path_may_keep_an_agent_phase_after_the_checks() {
    let text = DEFAULT_WORKFLOW.replace(
        "[[workflows.software.phases]]\nname = \"Review\"",
        "[[workflows.software.phases]]\nname = \"Polish\"\nstep = \"agent\"\n\n[[workflows.software.phases]]\nname = \"Review\"",
    );
    assert!(problems_of(&text).is_empty(), "{:?}", problems_of(&text));
    // Once any path is declared, the whole Workflow is held to the checks.
    let declared = text.replace("name = \"Building\"\nstep = \"agent\"", "name = \"Building\"\nstep = \"agent\"\npaths = [{ to = \"Proving\" }]");
    assert!(refused(&declared).contains("without the checks"));

    let (_f, mut engine) = card_in("Polish", false, &text);
    moved(&mut engine, "Review");
    assert_eq!(here(&engine), "Review");
}

#[test]
fn back_means_a_phase_the_card_has_been_in_not_one_earlier_in_the_file() {
    // Docs is written before Building, and Building may lead to it.
    let text = DEFAULT_WORKFLOW
        .replace(
            "[[workflows.software.phases]]\nname = \"Building\"\nstep = \"agent\"",
            "[[workflows.software.phases]]\nname = \"Docs\"\nstep = \"agent\"\npaths = [{ to = \"Proving\" }]\n\n[[workflows.software.phases]]\nname = \"Building\"\nstep = \"agent\"\npaths = [{ to = \"Docs\", when = \"docs change\" }, { to = \"Proving\" }]",
        )
        .replace("name = \"Planning\"\nstep = \"agent\"", "name = \"Planning\"\nstep = \"agent\"\npaths = [{ to = \"Building\" }]");
    assert!(problems_of(&text).is_empty(), "{:?}", problems_of(&text));
    let (_f, mut engine) = card_in("Building", false, &text);

    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Docs"), by: Mover::Agent }).unwrap();
    // New to the card, so it is queued like any phase ahead of it.
    assert_eq!((here(&engine).as_str(), engine.state().cards[0].waiting), ("Docs", true));

    // Building it has been in: going there again is going back, and it starts at once.
    moved(&mut engine, "Building");
    assert_eq!((here(&engine).as_str(), engine.state().cards[0].waiting), ("Building", false));
}
