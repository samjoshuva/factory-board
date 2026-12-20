//! Paths in the Blueprint file: where a phase leads, with conditions in plain words, and the
//! rules that keep a path from getting round an approval or the Checks.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::blueprint::{holds_floor, not_runnable, parse, read, Path, PathKind, PathTo, PhasePath, DEFAULT_BLUEPRINT};
use factory_board_engine::ports::{AgentMessage, RunOutcome};
use factory_board_engine::{Card, Command, Engine, Event, ItemScore, Mover, Phase, Status};

/// The software Blueprint with a Docs phase between Building and Proving.
fn with_docs() -> String {
    DEFAULT_BLUEPRINT.replace(
        "[[blueprints.software.phases]]\nname = \"Proving\"",
        "[[blueprints.software.phases]]\nname = \"Docs\"\nstep = \"agent\"\n\n[[blueprints.software.phases]]\nname = \"Proving\"",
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
    let flow = &file.blueprints["software"];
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
    let text = DEFAULT_BLUEPRINT.replace(
        "[[blueprints.software.phases]]\nname = \"Proving\"",
        "[[blueprints.software.phases]]\nname = \"Sign-off\"\nstep = \"task\"\nprompt = \"Call the client.\"\npaths = [{ to = \"Proving\" }]\n\n[[blueprints.software.phases]]\nname = \"Proving\"",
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
    let text = edited("Proving", "paths = [{ to = \"Merge\" }]");
    let out = refused(&text);
    assert!(out.contains("Proving") && out.contains("without an approval"), "{out}");
}

#[test]
fn a_path_into_delivery_that_gets_round_the_checks_is_refused() {
    let text = edited("Building", "paths = [{ to = \"Review\" }]");
    let out = refused(&text);
    assert!(out.contains("without the checks"), "{out}");
    // A Blueprint with no checks phase has nothing to get round.
    let no_checks = DEFAULT_BLUEPRINT
        .replace("[[blueprints.software.phases]]\nname = \"Proving\"\nstep = \"checks\"\nproject_checks = true\njudge_criteria = true\nreview = true\non_fail = { back_to = \"Building\" }\n\n", "")
        .replace("name = \"Building\"\nstep = \"agent\"", "name = \"Building\"\nstep = \"agent\"\npaths = [{ to = \"Review\" }]");
    assert!(not_runnable(&parse(&no_checks).unwrap()).is_empty());
}

#[test]
fn loops_cannot_hide_an_unsafe_route_to_delivery() {
    // Changes requested leads to a fix-up phase that goes straight on to delivery.
    let text = DEFAULT_BLUEPRINT
        .replace(
            "[[blueprints.software.phases]]\nname = \"Merge\"",
            "[[blueprints.software.phases]]\nname = \"Fixup\"\nstep = \"agent\"\npaths = [{ to = \"Merge\" }]\n\n[[blueprints.software.phases]]\nname = \"Merge\"",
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
        "{}\n[blueprints.hotfix]\nbase = \"software\"\nlabels = [\"hotfix\"]\n\n[blueprints.hotfix.override.Building]\npaths = [{{ to = \"Review\" }}]\n",
        DEFAULT_BLUEPRINT
    );
    let (_, all) = read(&text).unwrap();
    assert!(all.iter().any(|p| p.contains("hotfix") && p.contains("checks")), "{all:?}");
    // An override that stays on the safe road is read as written.
    let safe = text.replace("{ to = \"Review\" }", "{ to = \"Proving\" }");
    let (file, all2) = read(&safe).unwrap();
    assert!(all2.is_empty(), "{all2:?}");
    let building = file.blueprints["hotfix"].index_of("Building").unwrap();
    assert_eq!(file.blueprints["hotfix"].paths_from(building).len(), 1);
}

#[test]
fn a_pinned_version_with_an_unsafe_path_is_never_followed() {
    let file = parse(&with_docs()).unwrap();
    let mut flow = file.blueprints["software"].clone();
    assert!(holds_floor("software", &flow));
    let building = flow.index_of("Building").unwrap();
    flow.phases[building].paths = vec![PhasePath { to: "Review".into(), when: None }];
    assert!(!holds_floor("software", &flow));
}

#[test]
fn existing_files_keep_their_meaning() {
    for text in [DEFAULT_BLUEPRINT, include_str!("../src/seo_article.toml"), include_str!("../src/software.toml")] {
        let file = parse(text).unwrap();
        assert!(not_runnable(&file).is_empty());
    }
}

// The founder moves along paths, and may not enter the approval before the checks have passed.

const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n\n[limits]\nretries = 2\n";

fn card_in(phase: &str, waiting: bool, text: &str) -> (Fakes, Engine) {
    let fakes = Fakes::new();
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", text);
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 7,
        title: "Export".into(),
        phase: Phase::new(phase),
        waiting,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0, origin: Default::default(),
    });
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["built"], 0.1, 3));
    fakes.agent.reviewer_finds_nothing();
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
    let (_f, mut engine) = card_in("Building", true, DEFAULT_BLUEPRINT);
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
    let text = DEFAULT_BLUEPRINT.replace(
        "[[blueprints.software.phases]]\nname = \"Review\"",
        "[[blueprints.software.phases]]\nname = \"Polish\"\nstep = \"agent\"\n\n[[blueprints.software.phases]]\nname = \"Review\"",
    );
    assert!(problems_of(&text).is_empty(), "{:?}", problems_of(&text));
    // Once any path is declared, the whole Blueprint is held to the checks.
    let declared = text.replace("name = \"Building\"\nstep = \"agent\"", "name = \"Building\"\nstep = \"agent\"\npaths = [{ to = \"Proving\" }]");
    assert!(refused(&declared).contains("without the checks"));

    let (_f, mut engine) = card_in("Polish", false, &text);
    moved(&mut engine, "Review");
    assert_eq!(here(&engine), "Review");
}

#[test]
fn back_means_a_phase_the_card_has_been_in_not_one_earlier_in_the_file() {
    // Docs is written before Building, and Building may lead to it.
    let text = DEFAULT_BLUEPRINT
        .replace(
            "[[blueprints.software.phases]]\nname = \"Building\"\nstep = \"agent\"",
            "[[blueprints.software.phases]]\nname = \"Docs\"\nstep = \"agent\"\npaths = [{ to = \"Proving\" }]\n\n[[blueprints.software.phases]]\nname = \"Building\"\nstep = \"agent\"\npaths = [{ to = \"Docs\", when = \"docs change\" }, { to = \"Proving\" }]",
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

// Every route into delivery needs the checks to have passed since an agent last worked on the card.

/// Two approvals: a design review in the middle, and the one before delivery.
const TWO_APPROVALS: &str = r#"version = 1
default = "software"

[blueprints.software]
phases = [
  { name = "Building", step = "agent" },
  { name = "Proving", step = "checks", project_checks = true },
  { name = "Design", step = "approval", approved = "Polish" },
  { name = "Polish", step = "agent" },
  { name = "Reproving", step = "checks", project_checks = true },
  { name = "Final", step = "approval" },
  { name = "Ship", step = "deliver", pull_request = true },
]
"#;

fn refused_for_checks(events: &[Event]) -> bool {
    events.iter().any(|e| matches!(e, Event::MoveRefused { reason, .. } if reason.contains("checks")))
}

#[test]
fn an_approval_in_the_middle_is_no_way_to_delivery_with_unproved_work() {
    assert!(problems_of(TWO_APPROVALS).is_empty(), "{:?}", problems_of(TWO_APPROVALS));
    let (_f, mut engine) = card_in("Building", true, TWO_APPROVALS);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    moved(&mut engine, "Design");
    assert_eq!(here(&engine), "Design");

    let events = moved(&mut engine, "Done");

    assert!(refused_for_checks(&events), "{events:?}");
    assert_eq!(here(&engine), "Design");
}

#[test]
fn a_pull_request_is_not_merged_with_work_the_checks_have_not_passed() {
    let (_f, mut engine) = card_in("Building", true, TWO_APPROVALS);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    moved(&mut engine, "Design");
    let opened = engine.dispatch(Command::OpenPullRequest { card: 7, repo: "/repo".into() }).unwrap();
    let review = opened.iter().find_map(|e| match e {
        Event::PullRequestOpened { review, .. } => Some(*review),
        _ => None,
    });

    let refused = engine.dispatch(Command::MergePullRequest { card: review.expect("opened"), repo: "/repo".into() });

    let why = refused.expect_err("merged unproved work").to_string();
    assert!(why.contains("checks"), "{why}");
}

#[test]
fn a_run_resumed_in_the_approval_has_to_pass_the_checks_before_delivery() {
    let (fakes, mut engine) = card_in("Building", true, DEFAULT_BLUEPRINT);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Review");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["changed"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();

    let events = moved(&mut engine, "Done");

    assert!(refused_for_checks(&events), "{events:?}");
}

#[test]
fn an_override_of_a_run_older_than_the_agents_work_does_not_count_as_the_checks_passing() {
    let blueprint = DEFAULT_BLUEPRINT.replace("project_checks = true", "project_checks = true\nchecklist = \"- The export is documented\"");
    let (fakes, mut engine) = card_in("Building", true, &blueprint);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    moved(&mut engine, "Proving");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![AgentMessage::Scores(vec![ItemScore { number: 1, pass: false, reason: "not there".into() }])],
        outcome: RunOutcome::Completed,
        attempts: vec![],
    });
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    if here(&engine) != "Building" {
        moved(&mut engine, "Building");
    }
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["changed"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Proving");

    engine.dispatch(Command::OverrideChecklist { card: 7, run: 1, item: 1, note: "It is in the help.".into() }).unwrap();

    let events = moved(&mut engine, "Review");
    assert!(refused_for_checks(&events), "{events:?}");
}

// Only a phase that runs a check or asks for changes has a way back nobody wrote.

#[test]
fn a_loop_between_agent_phases_with_no_way_out_is_reported() {
    let text = r#"version = 1
default = "software"

[blueprints.software]
inbox = [{ to = "Docs", when = "only docs" }, { to = "Building" }]
phases = [
  { name = "Docs", step = "agent", paths = [{ to = "Proving" }] },
  { name = "Building", step = "agent", paths = [{ to = "Verify" }] },
  { name = "Verify", step = "agent", paths = [{ to = "Building" }] },
  { name = "Proving", step = "checks", project_checks = true },
  { name = "Review", step = "approval" },
]
"#;
    let out = refused(text);
    assert!(out.contains("no way to Done") && out.contains("\"Building\"") && out.contains("\"Verify\""), "{out}");
}

#[test]
fn an_agent_phase_no_path_names_is_reported() {
    let text = r#"version = 1
default = "software"

[blueprints.software]
phases = [
  { name = "Building", step = "agent", paths = [{ to = "Proving" }] },
  { name = "Spare", step = "agent" },
  { name = "Polish", step = "agent", paths = [{ to = "Proving" }] },
  { name = "Proving", step = "checks", project_checks = true, on_fail = { back_to = "Building" } },
  { name = "Review", step = "approval", changes = "Building" },
]
"#;
    let out = refused(text);
    assert!(out.contains("\"Spare\": nothing leads to it") && out.contains("\"Polish\": nothing leads to it"), "{out}");
}

// A path to Done that names no delivery delivers nothing, so it needs no approval or checks.

const NO_CHANGE: &str = "paths = [{ to = \"Done\", when = \"nothing needs to change\" }, { to = \"Proving\" }]";

#[test]
fn a_path_to_done_that_delivers_nothing_needs_no_approval_or_checks() {
    let text = edited("Docs", NO_CHANGE);
    assert!(problems_of(&text).is_empty(), "{:?}", problems_of(&text));
    let inbox = DEFAULT_BLUEPRINT.replacen(
        "[blueprints.software]",
        "[blueprints.software]\ninbox = [{ to = \"Done\", when = \"already done\" }, { to = \"Planning\" }]",
        1,
    );
    assert!(problems_of(&inbox).is_empty(), "{:?}", problems_of(&inbox));
}

#[test]
fn the_founder_finishes_a_card_along_a_path_that_delivers_nothing() {
    let (fakes, mut engine) = card_in("Building", true, &with_docs().replacen("name = \"Building\"\nstep = \"agent\"", &format!("name = \"Building\"\nstep = \"agent\"\npaths = [{{ to = \"Done\", when = \"nothing to change\" }}, {{ to = \"Docs\" }}]"), 1));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();

    moved(&mut engine, "Done");

    assert_eq!(here(&engine), "Done");
    assert!(fakes.github.pull_requests().is_empty());
}

#[test]
fn nothing_is_saved_to_a_folder_with_work_the_checks_have_not_passed() {
    let blueprint = DEFAULT_BLUEPRINT.replace("pull_request = true", "save_to_folder = true");
    let (fakes, mut engine) = card_in("Building", true, &blueprint);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Review");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["changed"], 0.1, 3));
    engine.dispatch(Command::ResumeRun { card: 7, repo: "/repo".into() }).unwrap();

    let refused = engine.dispatch(Command::SaveToFolder { card: 7, repo: "/repo".into(), folder: Some("/tmp/out".into()), overwrite: false });

    let why = refused.expect_err("saved unproved work").to_string();
    assert!(why.contains("checks"), "{why}");
}

#[test]
fn an_agent_does_not_finish_a_card_past_a_pull_request_still_open() {
    let blueprint = DEFAULT_BLUEPRINT.replace(
        "name = \"Building\"\nstep = \"agent\"",
        "name = \"Building\"\nstep = \"agent\"\npaths = [{ to = \"Done\", when = \"nothing to change\" }, { to = \"Proving\" }]",
    );
    let (_f, mut engine) = card_in("Building", true, &blueprint);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Review");
    engine.dispatch(Command::OpenPullRequest { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Building");

    let events = engine.dispatch(Command::MoveCard { card: 7, to: Phase::done(), by: Mover::Agent }).unwrap();

    assert!(events.iter().any(|e| matches!(e, Event::MoveRefused { .. })), "{events:?}");
    assert_eq!(here(&engine), "Building");
}

// Agent work counts from the moment its run starts, however the run ends.

/// The app is closed while a resumed run is going, and opened again.
fn closed_during_a_resumed_run(fakes: &Fakes, mut engine: Engine) -> Engine {
    engine.start_build(7, "/repo", None, true).unwrap();
    drop(engine);
    fakes.agent.reviewer_finds_nothing();
    Engine::new(fakes.ports(200)).unwrap()
}

#[test]
fn a_run_cut_off_by_a_restart_has_to_pass_the_checks_before_delivery() {
    let (fakes, mut engine) = card_in("Building", true, DEFAULT_BLUEPRINT);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Review");
    let mut engine = closed_during_a_resumed_run(&fakes, engine);

    let events = moved(&mut engine, "Done");

    assert!(refused_for_checks(&events), "{events:?}");
}

#[test]
fn an_override_after_a_run_cut_off_by_a_restart_does_not_count_as_the_checks_passing() {
    let blueprint = DEFAULT_BLUEPRINT.replace("project_checks = true", "project_checks = true\nchecklist = \"- The export is documented\"");
    let (fakes, mut engine) = card_in("Building", true, &blueprint);
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    moved(&mut engine, "Proving");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun {
        messages: vec![AgentMessage::Scores(vec![ItemScore { number: 1, pass: false, reason: "not there".into() }])],
        outcome: RunOutcome::Completed,
        attempts: vec![],
    });
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    if here(&engine) != "Proving" {
        moved(&mut engine, "Proving");
    }
    let mut engine = closed_during_a_resumed_run(&fakes, engine);

    engine.dispatch(Command::OverrideChecklist { card: 7, run: 1, item: 1, note: "It is in the help.".into() }).unwrap();

    let events = moved(&mut engine, "Review");
    assert!(refused_for_checks(&events), "{events:?}");
}

// The floor of the version a card takes on applies to the work it already has.

/// The built-in Blueprint before anyone added checks to it.
fn without_checks() -> String {
    DEFAULT_BLUEPRINT.replace(
        "[[blueprints.software.phases]]\nname = \"Proving\"\nstep = \"checks\"\nproject_checks = true\njudge_criteria = true\nreview = true\non_fail = { back_to = \"Building\" }\n\n",
        "",
    )
}

/// Card #7 built under `without_checks`, then the file gains its checks.
fn built_before_the_checks() -> (Fakes, Engine) {
    let (fakes, mut engine) = card_in("Building", true, &without_checks());
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    (fakes, engine)
}

#[test]
fn moving_a_card_to_a_newer_version_with_checks_holds_its_work_to_them() {
    let (fakes, mut engine) = built_before_the_checks();
    assert_eq!(here(&engine), "Review");
    fakes.repo.put("blueprint.toml", DEFAULT_BLUEPRINT);
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    engine.dispatch(Command::UseCurrentBlueprint { card: 7 }).unwrap();
    assert_eq!(here(&engine), "Review");

    let events = moved(&mut engine, "Done");

    assert!(refused_for_checks(&events), "{events:?}");
}

#[test]
fn a_card_that_takes_the_current_version_again_from_the_inbox_is_held_to_its_checks() {
    let (fakes, mut engine) = built_before_the_checks();
    moved(&mut engine, "Inbox");
    fakes.repo.put("blueprint.toml", DEFAULT_BLUEPRINT);
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();

    let events = moved(&mut engine, "Review");

    assert!(refused_for_checks(&events), "{events:?}");
}

#[test]
fn moving_to_a_version_that_reorders_the_checks_holds_the_work_to_them() {
    let polish = "[[blueprints.software.phases]]\nname = \"Polish\"\nstep = \"agent\"\n\n";
    // Without a reviewer: this is about the checks alone.
    let before = |phase: &str| {
        DEFAULT_BLUEPRINT.replace("review = true\n", "").replace(
            &format!("[[blueprints.software.phases]]\nname = \"{phase}\""),
            &format!("{polish}[[blueprints.software.phases]]\nname = \"{phase}\""),
        )
    };
    // Polish comes after the checks, and has worked on the card since they passed.
    let (fakes, mut engine) = card_in("Building", true, &before("Review"));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    engine.dispatch(Command::MoveCard { card: 7, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: 7, repo: "/repo".into() }).unwrap();
    moved(&mut engine, "Polish");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["polished"], 0.1, 3));
    engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap();
    moved(&mut engine, "Review");

    fakes.repo.put("blueprint.toml", &before("Proving"));
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    engine.dispatch(Command::UseCurrentBlueprint { card: 7 }).unwrap();

    let events = moved(&mut engine, "Done");
    assert!(refused_for_checks(&events), "{events:?}");
}
