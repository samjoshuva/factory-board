//! The state diagram of a Blueprint: its phases and the paths between them, as the board would
//! follow them, for a Blueprint, a Template, an import preview and a Card (with its route).

use factory_board_engine::fakes::Fakes;
use factory_board_engine::blueprint::{PathKind, DEFAULT_BLUEPRINT};
use factory_board_engine::{Card, Command, Diagram, Engine, Mover, Phase, Status, TimelineEntry, TimelineKind};

fn engine() -> Engine {
    Engine::new(Fakes::new().ports(100)).unwrap()
}

/// The paths as one line each: `from > to`, ` (back)` for a way back, `: condition` when it has one.
fn lines(diagram: &Diagram) -> Vec<String> {
    diagram
        .paths
        .iter()
        .map(|p| {
            let back = if p.kind == PathKind::Fail { " (back)" } else { "" };
            let when = p.when.as_deref().map(|w| format!(": {w}")).unwrap_or_default();
            format!("{} > {}{back}{when}", p.from, p.to)
        })
        .collect()
}

fn names(diagram: &Diagram) -> Vec<&str> {
    diagram.nodes.iter().map(|n| n.name.as_str()).collect()
}

fn diagram_of(text: &str) -> Diagram {
    engine().blueprint_outline_of(text).blueprints.remove(0).diagram
}

#[test]
fn a_blueprint_is_drawn_from_the_inbox_through_delivery_to_done() {
    let diagram = diagram_of(DEFAULT_BLUEPRINT);
    assert_eq!(names(&diagram), ["Inbox", "Planning", "Building", "Proving", "Review", "Merge", "Done"]);
    assert_eq!(
        lines(&diagram),
        [
            "Inbox > Planning",
            "Planning > Building",
            "Building > Proving",
            "Proving > Review",
            "Proving > Building (back)",
            "Review > Merge",
            "Review > Building (back)",
            "Merge > Done",
        ]
    );
}

#[test]
fn declared_paths_carry_their_conditions_in_the_order_they_are_tried() {
    let text = DEFAULT_BLUEPRINT
        .replace(
            "name = \"Building\"\nstep = \"agent\"",
            "name = \"Building\"\nstep = \"agent\"\npaths = [{ to = \"Docs\", when = \"docs change\" }, { to = \"Proving\" }]",
        )
        .replace(
            "[[blueprints.software.phases]]\nname = \"Proving\"",
            "[[blueprints.software.phases]]\nname = \"Docs\"\nstep = \"agent\"\npaths = [{ to = \"Proving\" }]\n\n[[blueprints.software.phases]]\nname = \"Proving\"",
        )
        .replace("name = \"Review\"\nstep = \"approval\"", "name = \"Review\"\nstep = \"approval\"\napproved = \"Done\"\nchanges = \"Docs\"");
    let diagram = diagram_of(&text);
    let out = lines(&diagram);
    assert_eq!(out[2..5], ["Building > Docs: docs change", "Building > Proving", "Docs > Proving"]);
    // Done is reached through the delivery, so that is how it is drawn.
    assert!(out.contains(&"Review > Merge".to_string()), "{out:?}");
    assert!(out.contains(&"Review > Docs (back)".to_string()), "{out:?}");
}

#[test]
fn a_template_shows_its_diagram_before_it_is_added() {
    let templates = engine().blueprint_templates();
    let article = templates.iter().find(|t| t.id == "seo-article").unwrap();
    assert_eq!(article.diagram.nodes.first().unwrap().name, "Inbox");
    assert_eq!(article.diagram.nodes.len(), article.phases.len() + 2);
}

#[test]
fn an_import_preview_shows_the_diagram_of_the_file() {
    let preview = engine().preview_blueprint_import("me/app", DEFAULT_BLUEPRINT);
    assert_eq!(preview.diagram, diagram_of(DEFAULT_BLUEPRINT));
}

const FACTORY_TOML: &str = "[repo]\nbase_branch = \"main\"\n\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n\n[limits]\nretries = 2\n";

/// An engine on the built-in Blueprint, with a repo connected.
fn connected(fakes: &Fakes) -> Engine {
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.repo.put("blueprint.toml", DEFAULT_BLUEPRINT);
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    engine
}

fn capture(engine: &mut Engine) -> u64 {
    engine.dispatch(Command::CaptureIdea { title: "Export".into() }).unwrap();
    let card = engine.state().cards[0].id;
    engine.dispatch(Command::PromoteToTicket { card, criteria: vec!["Works".into()] }).unwrap();
    card
}

fn move_to(engine: &mut Engine, card: u64, to: &str) {
    engine.dispatch(Command::MoveCard { card, to: Phase::new(to), by: Mover::Founder }).unwrap();
}

fn route(engine: &Engine, card: u64) -> Vec<String> {
    engine.card_page(card).unwrap().diagram.unwrap().route
}

#[test]
fn a_card_shows_the_route_it_has_taken_from_the_inbox() {
    let fakes = Fakes::new();
    let mut engine = connected(&fakes);
    let card = capture(&mut engine);
    assert_eq!(route(&engine, card), ["Inbox", "Planning"]);

    move_to(&mut engine, card, "Proving");
    move_to(&mut engine, card, "Building");
    assert_eq!(route(&engine, card), ["Inbox", "Planning", "Proving", "Building"]);

    let drawn = engine.card_page(card).unwrap().diagram.unwrap();
    assert_eq!(drawn.blueprint, "software");
    assert_eq!(drawn.diagram, diagram_of(DEFAULT_BLUEPRINT));
}

#[test]
fn a_card_keeps_the_diagram_of_the_version_it_started_with() {
    let fakes = Fakes::new();
    let mut engine = connected(&fakes);
    let card = capture(&mut engine);
    fakes.repo.put("blueprint.toml", &DEFAULT_BLUEPRINT.replace("name = \"Proving\"", "name = \"Checking\""));
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();

    let drawn = engine.card_page(card).unwrap().diagram.unwrap();
    assert!(drawn.diagram.nodes.iter().any(|n| n.name == "Proving"), "{:?}", drawn.diagram.nodes);
}

#[test]
fn a_route_out_of_an_approval_to_done_passes_the_delivery() {
    let fakes = Fakes::new();
    let at = |from: &str, to: &str| TimelineEntry {
        at: 0,
        kind: TimelineKind::Moved { from: Phase::new(from), to: Phase::new(to), by: Mover::Founder },
        text: String::new(),
        delivered: false,
    };
    {
        let mut saved = fakes.store.saved.lock().unwrap();
        saved.cards.push(Card {
            id: 7,
            title: "Export".into(),
            phase: Phase::done(),
            waiting: false,
            status: Status::Idle,
            kind: Default::default(),
            created_at: 0, origin: Default::default(),
        });
        saved.timelines.insert(7, vec![at("Building", "Proving"), at("Proving", "Review"), at("Review", "Done")]);
    }
    let engine = connected(&fakes);
    // A card with no record of being captured starts where its record does.
    assert_eq!(route(&engine, 7), ["Building", "Proving", "Review", "Merge", "Done"]);
}

#[test]
fn a_path_to_done_that_delivers_nothing_is_drawn_to_done() {
    let text = DEFAULT_BLUEPRINT.replace(
        "name = \"Building\"\nstep = \"agent\"",
        "name = \"Building\"\nstep = \"agent\"\npaths = [{ to = \"Done\", when = \"nothing to change\" }, { to = \"Proving\" }]",
    );
    let out = lines(&diagram_of(&text));
    assert!(out.contains(&"Building > Done: nothing to change".to_string()), "{out:?}");
}

/// The paths marked as going back, one `from > to` each.
fn going_back(diagram: &Diagram) -> Vec<String> {
    diagram.paths.iter().filter(|p| p.back).map(|p| format!("{} > {}", p.from, p.to)).collect()
}

#[test]
fn back_is_a_path_to_a_phase_every_card_there_has_been_in_wherever_it_is_written() {
    // Docs is written before Building, and Building may lead to it or on to the checks.
    let text = r#"version = 1
default = "software"

[blueprints.software]
inbox = [{ to = "Building" }]
phases = [
  { name = "Docs", step = "agent", paths = [{ to = "Proving" }] },
  { name = "Building", step = "agent", paths = [{ to = "Docs", when = "the help changes" }, { to = "Proving" }] },
  { name = "Proving", step = "checks", project_checks = true, paths = [{ to = "Polish", when = "it is rough" }, { to = "Review" }], on_fail = { back_to = "Building" } },
  { name = "Polish", step = "agent", paths = [{ to = "Proving" }] },
  { name = "Review", step = "approval", changes = "Building" },
]
"#;
    assert_eq!(going_back(&diagram_of(text)), ["Proving > Building", "Polish > Proving", "Review > Building"]);
}
