//! Where a card came from, and the number people see for it.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Command, Engine, Phase, LOCAL_ID_BASE};

fn connected() -> (Fakes, Engine) {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(1_000)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
    (fakes, engine)
}

fn capture(engine: &mut Engine, title: &str) -> u64 {
    engine.dispatch(Command::CaptureIdea { title: title.into() }).unwrap();
    engine.state().cards.last().unwrap().id
}

#[test]
fn a_github_card_shows_its_issue_number_and_links_to_the_issue() {
    let (fakes, mut engine) = connected();
    let n = fakes.github.file_issue("From my phone", "", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();

    let page = engine.card_page(n).unwrap();
    assert_eq!((page.card.origin.source.as_str(), page.card.origin.label.as_str()), ("github", format!("#{n}").as_str()));
    assert_eq!(page.issue_url, Some(format!("https://github.com/me/app/issues/{n}")));
}

#[test]
fn a_card_made_on_the_board_is_numbered_l_and_links_nowhere() {
    let mut engine = Engine::new(Fakes::new().ports(1)).unwrap();
    let first = capture(&mut engine, "One");
    let second = capture(&mut engine, "Two");

    assert_eq!(engine.state().ref_of(first), "L-1");
    assert_eq!(engine.state().ref_of(second), "L-2");
    assert_eq!(engine.card_page(second).unwrap().issue_url, None);
}

#[test]
fn what_a_person_reads_names_a_card_by_that_number() {
    let mut engine = Engine::new(Fakes::new().ports(1)).unwrap();
    let id = capture(&mut engine, "One");

    let refused = engine.dispatch(Command::TeardownRun { card: id, repo: "/repo".into() }).unwrap_err().to_string();

    assert!(refused.contains("card L-1"), "{refused}");
    assert!(!refused.contains(&id.to_string()), "{refused}");
}

#[test]
fn a_board_saved_before_origins_loads_with_every_card_right_and_nothing_lost() {
    let (fakes, mut engine) = connected();
    let n = fakes.github.file_issue("An issue", "text", &["inbox"]);
    engine.dispatch(Command::Sync).unwrap();
    let mut old = engine.state().clone();
    // A card captured before a repo was connected, as older versions saved it.
    let mut local = old.cards[0].clone();
    local.id = LOCAL_ID_BASE + 3;
    local.title = "Mine".into();
    old.github.local_cards.push(local.id);
    old.cards.push(local);
    for card in &mut old.cards {
        card.origin = Default::default();
    }
    *fakes.store.saved.lock().unwrap() = old.clone();

    let loaded = Engine::new(fakes.ports(2_000)).unwrap();

    assert_eq!(loaded.state().ref_of(n), format!("#{n}"));
    assert_eq!(loaded.state().ref_of(LOCAL_ID_BASE + 3), "L-3");
    assert_eq!(loaded.state().cards.len(), old.cards.len());
    assert_eq!(loaded.state().github.issues, old.github.issues);
    assert!(loaded.state().cards.iter().all(|c| c.phase == Phase::inbox()));
}
