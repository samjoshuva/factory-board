//! The board reads work from a Source, whichever it is. Every scenario here runs twice: with
//! GitHub issues, and with a second Source whose keys are not numbers.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::ports::{SecretStore, SourceWrite};
use factory_board_engine::{
    Card, CardKind, Command, Engine, ImportFilter, ImportMode, Mover, Phase, Plan, PlanState, SourceChoice, Status,
    TimelineKind,
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Src {
    Github,
    Tasks,
}

const BOTH: [Src; 2] = [Src::Github, Src::Tasks];
const BODY: &str = "Do it.\n\n## Acceptance criteria\n\n1. It works\n";

struct Board {
    src: Src,
    fakes: Fakes,
    engine: Engine,
}

fn tasks() -> SourceChoice {
    SourceChoice::Dpaperwork { address: "https://work.example".into(), project_id: "p1".into(), project_name: "Acme".into(), more: vec![] }
}

impl Board {
    fn new(src: Src) -> Self {
        let fakes = Fakes::new();
        let mut engine = Engine::new(fakes.ports(100)).unwrap();
        match src {
            Src::Github => {
                engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap();
            }
            Src::Tasks => {
                fakes.secrets.set("source:https://work.example", "tok").unwrap();
                engine.dispatch(Command::SetSource { source: tasks() }).unwrap();
            }
        }
        let filter = ImportFilter { mode: ImportMode::Labels(vec!["factory".into()]), include_closed: false };
        engine.dispatch(Command::SetImportFilter { filter }).unwrap();
        Board { src, fakes, engine }
    }

    /// Add work at the Source and answer its key there.
    fn file(&self, title: &str) -> String {
        match self.src {
            Src::Github => self.fakes.github.file_issue(title, BODY, &["factory"]).to_string(),
            Src::Tasks => self.fakes.tasks.file(title, BODY, &["factory"]),
        }
    }

    fn part_of(&self, child: &str, parent: &str) {
        match self.src {
            Src::Github => self.fakes.github.link_sub_issue(parent.parse().unwrap(), child.parse().unwrap()),
            Src::Tasks => self.fakes.tasks.edit(child, |i| i.parent = Some(parent.to_string())),
        }
    }

    fn blocked_by(&self, key: &str, blocker: &str) {
        match self.src {
            Src::Github => self.fakes.github.block(key.parse().unwrap(), blocker.parse().unwrap()),
            Src::Tasks => self.fakes.tasks.edit(key, |i| i.blocked_by = vec![blocker.to_string()]),
        }
    }

    fn set_done(&self, key: &str, done: bool) {
        use factory_board_engine::IssueState;
        match self.src {
            Src::Github => self.fakes.github.edit(key.parse().unwrap(), |i| {
                i.state = if done { IssueState::Closed } else { IssueState::Open }
            }),
            Src::Tasks => self.fakes.tasks.edit(key, |i| i.done = done),
        }
    }

    fn done_at_source(&self, key: &str) -> bool {
        match self.src {
            Src::Github => {
                self.fakes.github.issue(key.parse().unwrap()).state == factory_board_engine::IssueState::Closed
            }
            Src::Tasks => self.fakes.tasks.item(key).done,
        }
    }

    fn sync(&mut self) {
        self.engine.dispatch(Command::Sync).unwrap();
    }

    fn card(&self, key: &str) -> Card {
        let cards = &self.engine.state().cards;
        cards.iter().find(|c| c.origin.key == key).unwrap_or_else(|| panic!("no card for {key}")).clone()
    }
}

#[test]
fn matching_work_becomes_one_card_named_as_the_source_names_it() {
    for src in BOTH {
        let mut b = Board::new(src);
        let key = b.file("Export");
        b.sync();
        b.sync();

        assert_eq!(b.engine.state().cards.len(), 1, "{src:?}");
        let card = b.card(&key);
        let (source, label) = match src {
            Src::Github => ("github", "#1"),
            Src::Tasks => ("dpaperwork", "T-1"),
        };
        assert_eq!((card.origin.source.as_str(), card.origin.label.as_str()), (source, label), "{src:?}");
        assert_eq!(b.engine.state().ref_of(card.id), label);
        assert!(b.engine.card_page(card.id).unwrap().issue_url.is_some(), "{src:?}");
        assert!(b.engine.timeline(card.id).iter().any(|e| e.kind == TimelineKind::Imported), "{src:?}");
    }
}

#[test]
fn parents_and_blockers_are_read_from_the_source() {
    for src in BOTH {
        let mut b = Board::new(src);
        let (parent, first, second) = (b.file("Boards"), b.file("Export"), b.file("Import"));
        b.part_of(&first, &parent);
        b.part_of(&second, &parent);
        b.blocked_by(&second, &first);
        b.sync();

        assert_eq!(b.card(&parent).kind, CardKind::Spec, "{src:?}");
        assert_eq!(b.card(&second).status, Status::Blocked, "{src:?}");

        b.set_done(&first, true);
        b.sync();

        assert!(b.card(&first).phase.is_done(), "{src:?}");
        assert_eq!(b.card(&second).status, Status::Idle, "{src:?}");
    }
}

#[test]
fn done_at_the_source_is_done_on_the_board_and_reopened_comes_back() {
    for src in BOTH {
        let mut b = Board::new(src);
        let key = b.file("Export");
        b.sync();

        b.set_done(&key, true);
        b.sync();
        assert!(b.card(&key).phase.is_done(), "{src:?}");

        b.set_done(&key, false);
        b.sync();
        assert_eq!(b.card(&key).phase, Phase::inbox(), "{src:?}");
    }
}

#[test]
fn finishing_a_card_finishes_it_at_its_source() {
    for src in BOTH {
        let mut b = Board::new(src);
        let key = b.file("Export");
        b.sync();
        let card = b.card(&key).id;

        b.engine.dispatch(Command::MoveCard { card, to: Phase::done(), by: Mover::Founder }).unwrap();
        b.sync();

        assert!(b.done_at_source(&key), "{src:?}");
        assert!(b.card(&key).phase.is_done(), "{src:?}");
    }
}

/// A repo to push to, with two Tickets of the second Source built, proved and in one pull request.
fn pull_request_for_tasks() -> (Fakes, Engine, u64, [String; 2]) {
    let fakes = Fakes::new();
    fakes.secrets.set("source:https://work.example", "tok").unwrap();
    let keys = [fakes.tasks.file("Export", BODY, &["factory"]), fakes.tasks.file("Import", BODY, &["factory"])];
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n[repo.merge_method]\nmain = \"squash\"\n[worktree]\nsetup = []\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n[gates]\nmigration_paths = []\nauth_paths = []\n[limits]\nretries = 2\n");
    fakes.agent.reviewer_finds_nothing();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::ConnectRepo { repo: "fake/repo".into() }).unwrap();
    engine.dispatch(Command::SetSource { source: tasks() }).unwrap();
    engine.dispatch(Command::Sync).unwrap();
    let ids: Vec<u64> = engine.state().cards.iter().map(|c| c.id).collect();
    let mut state = engine.state().clone();
    for card in &mut state.cards {
        (card.kind, card.phase, card.waiting) = (CardKind::Ticket, Phase::new("Build"), true);
    }
    for id in &ids {
        state.plans.insert(
            *id,
            Plan {
                summary: "Plan".into(),
                proof_kinds: vec![],
                criteria: Default::default(),
                split: Default::default(),
                decisions: vec![], pr_group: ids.clone(),
                state: PlanState::Approved,
                notes: vec![],
                approved_at: Some(1),
            },
        );
    }
    *fakes.store.saved.lock().unwrap() = state;
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine.dispatch(Command::Sync).unwrap();
    for (id, file) in ids.iter().zip(["src/app.ts", "src/lib.ts"]) {
        fakes.worktrees.set_changed_files(&[file]);
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s", &["Built it"], 0.1, 3));
        engine.dispatch(Command::StartRun { card: *id, repo: "/repo".into(), prompt: None }).unwrap();
        engine.dispatch(Command::MoveCard { card: *id, to: Phase::new("Checks"), by: Mover::Agent }).unwrap();
        engine.dispatch(Command::RunProving { card: *id, repo: "/repo".into() }).unwrap();
        engine.dispatch(Command::SendToReview { card: *id, approve_unproved: true }).unwrap();
    }
    engine.dispatch(Command::OpenPullRequest { card: ids[0], repo: "/repo".into() }).unwrap();
    let review = *engine.state().pull_requests.keys().next().unwrap();
    (fakes, engine, review, keys)
}

#[test]
fn pull_requests_go_to_github_while_the_work_comes_from_somewhere_else() {
    let (fakes, mut engine, review, keys) = pull_request_for_tasks();
    fakes.github.file_issue("Not the Source's business", BODY, &["factory", "inbox"]);
    engine.dispatch(Command::Sync).unwrap();

    assert_eq!(fakes.github.pull_requests().len(), 1);
    assert_eq!(fakes.github.pull_request(review).head, "factory/card-T-1");
    assert_eq!(engine.state().cards.len(), 3, "two Tasks and the pull request; no issue became a card");

    engine.dispatch(Command::MergePullRequest { card: review, repo: "/repo".into() }).unwrap();

    engine.dispatch(Command::Sync).unwrap();
    assert!(keys.iter().all(|k| fakes.tasks.item(k).done), "merging finishes the Tasks");
    let sent = fakes.tasks.sent();
    assert!(sent.iter().all(|w| matches!(w, SourceWrite::SetStatus { .. } | SourceWrite::PostResult { .. })), "{sent:?}");
}

#[test]
fn a_pull_request_merged_on_github_finishes_the_cards_at_their_source() {
    let (fakes, mut engine, review, keys) = pull_request_for_tasks();
    fakes.github.edit_pull(review, |p| {
        p.merged = true;
        p.draft = false;
    });

    engine.dispatch(Command::Sync).unwrap();
    engine.dispatch(Command::Sync).unwrap();

    assert!(keys.iter().all(|k| fakes.tasks.item(k).done));
}

#[test]
fn a_source_without_parents_blockers_or_labels_still_works() {
    let mut b = Board::new(Src::Tasks);
    *b.fakes.tasks.capabilities.lock().unwrap() = Default::default();
    let key = b.file("Export");
    b.sync();
    let card = b.card(&key).id;

    b.engine.dispatch(Command::AddLabel { card, label: "urgent".into() }).unwrap();
    b.engine.dispatch(Command::SetBody { card, body: "Mine".into() }).unwrap();
    b.sync();

    assert_eq!(b.engine.sync_status().pending_writes, 0);
    assert!(b.fakes.tasks.sent().is_empty(), "what it cannot take stays on the board");

    b.engine.dispatch(Command::MoveCard { card, to: Phase::done(), by: Mover::Founder }).unwrap();
    b.sync();
    assert!(b.done_at_source(&key), "finishing is always sent");
}

#[test]
fn changing_the_source_keeps_the_cards_and_sends_nothing_to_the_old_one() {
    let mut b = Board::new(Src::Tasks);
    let key = b.file("Export");
    b.sync();
    let card = b.card(&key).id;

    b.engine.dispatch(Command::SetSource { source: SourceChoice::None }).unwrap();
    b.engine.dispatch(Command::MoveCard { card, to: Phase::done(), by: Mover::Founder }).unwrap();

    assert_eq!(b.engine.state().cards.len(), 1);
    assert!(b.engine.dispatch(Command::Sync).is_err(), "nothing to read");
    assert!(b.fakes.tasks.sent().is_empty());
    assert!(!b.done_at_source(&key));
}

#[test]
fn a_source_that_cannot_be_reached_says_why_and_the_board_stays() {
    let mut b = Board::new(Src::Tasks);
    b.file("Export");
    b.sync();
    b.fakes.tasks.refuse(Some("Could not reach dpaperwork. Check your connection."));

    assert!(b.engine.dispatch(Command::Sync).is_err());

    assert_eq!(b.engine.state().cards.len(), 1);
    let said = format!("{:?}", b.engine.sync_status().last_result);
    assert!(said.contains("Could not reach dpaperwork. Check your connection."), "{said}");
}
