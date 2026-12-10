//! A Workflow can create a Card on a schedule. The clock port says when; a missed schedule makes
//! one Card; a scheduled Card goes through the same approvals as any other.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::{Command, Engine, Event, Mover, Phase};

const REPO: &str = "/repo";
// 2026-12-14, 21, 28 and 2027-01-04, 00:00 UTC (Mondays).
const DEC_14: u64 = 1_797_206_400;
const DEC_21: u64 = 1_797_811_200;
const DEC_28: u64 = 1_798_416_000;
const JAN_04: u64 = 1_799_020_800;
const DAY: u64 = 86_400;

const FILE: &str = r#"version = 1
default = "articles"

[workflows.articles]
[workflows.articles.schedule]
every = "weekly"
title = "Write this week's article"
brief = "Pick a topic from the backlog and draft 800 words."
starts = "2026-12-14"

[[workflows.articles.phases]]
name = "Drafting"
step = "agent"

[[workflows.articles.phases]]
name = "Review"
step = "approval"
"#;

fn at(fakes: &Fakes, now: u64) -> Engine {
    Engine::new(fakes.ports(now)).unwrap()
}

fn tick(e: &mut Engine) -> Vec<Event> {
    e.dispatch(Command::RunSchedules { repo: REPO.into() }).unwrap()
}

fn board() -> Fakes {
    let fakes = Fakes::new();
    fakes.repo.put("workflow.toml", FILE);
    fakes
}

fn created(events: &[Event]) -> usize {
    events.iter().filter(|e| matches!(e, Event::ScheduledCardCreated { .. })).count()
}

#[test]
fn a_due_schedule_creates_one_card_with_its_title_and_brief() {
    let fakes = board();
    assert_eq!(created(&tick(&mut at(&fakes, DEC_14 - DAY))), 0, "not due yet");
    let mut e = at(&fakes, DEC_14 + 60);
    let events = tick(&mut e);
    assert_eq!(created(&events), 1);
    let card = e.state().cards.last().unwrap().clone();
    assert_eq!(card.title, "Write this week's article");
    assert!(card.phase.is_inbox());
    assert_eq!(e.state().github.issues[&card.id].body, "Pick a topic from the backlog and draft 800 words.");
    // Asking again in the same moment does not make a second one.
    assert_eq!(created(&tick(&mut e)), 0);
    assert_eq!(e.state().cards.len(), 1);
}

#[test]
fn a_schedule_missed_while_closed_creates_one_card_not_one_per_missed_time() {
    let fakes = board();
    tick(&mut at(&fakes, DEC_14 - DAY));
    // The app stays closed through Dec 14, 21 and 28.
    let mut e = at(&fakes, JAN_04 - 60);
    assert_eq!(created(&tick(&mut e)), 1);
    assert_eq!(e.state().cards.len(), 1);
    // The next one is the next date that is still to come.
    let outline = e.workflow_outline(REPO);
    assert_eq!(outline.workflows[0].schedule.as_ref().unwrap().next_due, JAN_04);
    assert_eq!(created(&tick(&mut at(&fakes, JAN_04 + 60))), 1);
}

#[test]
fn a_paused_schedule_creates_nothing_and_shows_its_next_date() {
    let fakes = board();
    let mut e = at(&fakes, DEC_14 - DAY);
    tick(&mut e);
    e.dispatch(Command::SetSchedulePaused { repo: REPO.into(), workflow: "articles".into(), paused: true }).unwrap();
    let mut later = at(&fakes, DEC_21 + 60);
    assert_eq!(created(&tick(&mut later)), 0);
    let s = later.workflow_outline(REPO).workflows[0].schedule.clone().unwrap();
    assert!(s.paused);
    assert_eq!(s.every, "weekly");

    // Resuming does not make up what was skipped: the next date is the next one to come.
    later.dispatch(Command::SetSchedulePaused { repo: REPO.into(), workflow: "articles".into(), paused: false }).unwrap();
    assert_eq!(created(&tick(&mut later)), 0);
    assert_eq!(later.workflow_outline(REPO).workflows[0].schedule.as_ref().unwrap().next_due, DEC_28);
}

#[test]
fn a_scheduled_card_follows_its_workflow_and_still_needs_a_person_to_approve() {
    let fakes = board();
    tick(&mut at(&fakes, DEC_14 - DAY));
    let mut e = at(&fakes, DEC_14 + 60);
    tick(&mut e);
    let card = e.state().cards[0].id;
    assert_eq!(e.state().placements[&card].workflow, "articles");
    e.dispatch(Command::MoveCard { card, to: Phase::new("Drafting"), by: Mover::Founder }).unwrap();
    e.dispatch(Command::MoveCard { card, to: Phase::new("Review"), by: Mover::Founder }).unwrap();
    // An agent cannot approve it into Done, as with any card.
    let events = e.dispatch(Command::MoveCard { card, to: Phase::done(), by: Mover::Agent }).unwrap();
    assert!(matches!(events[0], Event::MoveRefused { .. }), "{events:?}");
}
