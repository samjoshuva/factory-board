//! A parent and its children run as one piece of work, for both Sources.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::ports::SourceWrite;
use factory_board_engine::{CardKind, ChildStage, Command, Engine, Event, Secret, Status, TimelineKind, WorkStatus};

const REPO: &str = "me/app";
const DIR: &str = "/repo";
const BODY: &str = "Do it.\n\n## Acceptance criteria\n\n1. It works\n";

/// Children are ready to build as they stand: no plan phase, one check, one approval.
const BLUEPRINT: &str = r#"
version = 1
default = "software"

[blueprints.software]

[[blueprints.software.phases]]
name = "Building"
step = "agent"

[[blueprints.software.phases]]
name = "Proving"
step = "checks"
project_checks = true
on_fail = { back_to = "Building", retries = 1 }

[[blueprints.software.phases]]
name = "Review"
step = "approval"

[[blueprints.software.phases]]
name = "Merge"
step = "deliver"
pull_request = true

[blueprints.note]
labels = ["note"]

[[blueprints.note.phases]]
name = "Writing"
step = "agent"

[[blueprints.note.phases]]
name = "Sign off"
step = "approval"
"#;

#[derive(Clone, Copy, PartialEq, Debug)]
enum From {
    Issues,
    Tasks,
}

struct Board {
    fakes: Fakes,
    engine: Engine,
    parent: u64,
    children: Vec<u64>,
}

fn fakes(blueprint: &str) -> Fakes {
    let fakes = Fakes::new();
    fakes.repo.put("blueprint.toml", blueprint);
    fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n");
    fakes.agent.reviewer_finds_nothing();
    fakes
}

/// A parent with `count` children; `blocks` are (child, blocker) by position.
fn board(from: From, count: usize, blocks: &[(usize, usize)], labels: &[(usize, &str)]) -> Board {
    board_from(fakes(BLUEPRINT), from, count, blocks, labels)
}

fn board_from(fakes: Fakes, from: From, count: usize, blocks: &[(usize, usize)], labels: &[(usize, &str)]) -> Board {
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    let labels_of = |i: usize| labels.iter().filter(|(c, _)| *c == i).map(|(_, l)| *l).collect::<Vec<_>>();
    let (parent, children) = match from {
        From::Issues => {
            engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap();
            let parent = fakes.github.file_issue("Export", "The whole export.\n\n## Acceptance criteria\n\n1. All of it\n", &["inbox"]);
            let children: Vec<u64> = (0..count)
                .map(|i| {
                    let mut l = labels_of(i);
                    l.push("inbox");
                    let n = fakes.github.file_issue(&format!("Part {}", i + 1), BODY, &l);
                    fakes.github.link_sub_issue(parent, n);
                    n
                })
                .collect();
            for (child, blocker) in blocks {
                fakes.github.block(children[*child], children[*blocker]);
            }
            engine.dispatch(Command::Sync).unwrap();
            (parent, children)
        }
        From::Tasks => {
            engine
                .dispatch(Command::ConnectTasks {
                    address: "https://work.example/mcp".into(),
                    token: Secret("t".into()),
                    project_id: "p1".into(),
                    project_name: "Acme".into(),
                    more: vec![],
                })
                .unwrap();
            let parent = fakes.tasks.file("Export", "The whole export.\n\n## Acceptance criteria\n\n1. All of it\n", &["factory"]);
            let children: Vec<String> = (0..count).map(|i| fakes.tasks.file(&format!("Part {}", i + 1), BODY, &labels_of(i))).collect();
            for c in &children {
                fakes.tasks.edit(c, |i| i.parent = Some(parent.clone()));
            }
            for (child, blocker) in blocks {
                {
                let blocker = children[*blocker].clone();
                fakes.tasks.edit(&children[*child], |i| i.blocked_by.push(blocker));
            }
            }
            engine.dispatch(Command::Sync).unwrap();
            let id = |key: &str| engine.state().cards.iter().find(|c| c.origin.key == key).expect("a card").id;
            (id(&parent), children.iter().map(|c| id(c)).collect())
        }
    };
    Board { fakes, engine, parent, children }
}

impl Board {
    fn start(&mut self) {
        self.engine.dispatch(Command::StartSpec { card: self.parent, repo: DIR.into() }).unwrap();
    }
    fn run(&mut self) -> Vec<Event> {
        self.engine.dispatch(Command::RunSpecs { repo: DIR.into() }).unwrap()
    }
    fn card(&self, id: u64) -> &factory_board_engine::Card {
        self.engine.state().cards.iter().find(|c| c.id == id).expect("card")
    }
    fn landed(&self) -> Vec<u64> {
        self.engine.state().spec_runs.get(&self.parent).map(|r| r.landed.clone()).unwrap_or_default()
    }
    fn order(&self) -> Vec<factory_board_engine::SpecChild> {
        self.engine.specs().into_iter().find(|s| s.id == self.parent).unwrap().order
    }
    fn held(&self) -> std::collections::BTreeMap<u64, String> {
        self.engine.specs().into_iter().find(|s| s.id == self.parent).unwrap().held
    }
}

const BOTH: [From; 2] = [From::Issues, From::Tasks];

#[test]
fn one_start_runs_the_children_in_blocker_order_each_on_the_ones_before() {
    for from in BOTH {
        let mut b = board(from, 3, &[(0, 1)], &[]);
        b.start();
        b.run();

        let landed = b.landed();
        let at = |c: u64| landed.iter().position(|x| *x == c).unwrap_or_else(|| panic!("{from:?}: {c} did not land"));
        assert!(at(b.children[1]) < at(b.children[0]), "{from:?}: {landed:?}");
        assert_eq!(landed.len(), 3, "{from:?}");
        let spec_branch = b.engine.state().runs[&b.parent].branch.clone().unwrap();
        let bases = b.fakes.worktrees.bases();
        assert_eq!(bases[0].1, "main", "{from:?}: the Spec's branch is off the base");
        assert!(bases[1..].iter().all(|(_, base)| *base == spec_branch), "{from:?}: {bases:?}");
        assert!(b.fakes.worktrees.base_merges().is_empty() && b.fakes.github.pull_requests().is_empty(), "nothing reached the base");
    }
}

#[test]
fn the_whole_gets_one_review_carrying_every_child_and_merging_finishes_them() {
    for from in BOTH {
        let mut b = board(from, 2, &[], &[]);
        b.start();
        b.run();

        let parent = b.card(b.parent).clone();
        assert_eq!((parent.kind, parent.phase.to_string().as_str()), (CardKind::Ticket, "Review"), "{from:?}");
        let alone = b.engine.dispatch(Command::OpenPullRequest { card: b.children[0], repo: DIR.into() });
        assert!(alone.is_err(), "{from:?}: a child cannot ship alone");
        assert!(b.engine.dispatch(Command::RequestChanges { card: b.parent, note: "x".into() }).unwrap_err().to_string().contains("which"), "{from:?}");

        if from == From::Tasks {
            let github = Command::ConnectRepo { repo: REPO.into() };
            b.engine.dispatch(github).unwrap();
        }
        b.engine.dispatch(Command::OpenPullRequest { card: b.parent, repo: DIR.into() }).unwrap();
        let review = b.engine.state().cards.iter().find(|c| c.kind == CardKind::Review).expect("a review card").id;
        b.engine.dispatch(Command::MergePullRequest { card: review, repo: DIR.into() }).unwrap();

        for id in b.children.iter().chain([&b.parent]) {
            assert!(b.card(*id).phase.is_done(), "{from:?}: {id} is {}", b.card(*id).phase);
        }
        assert!(b.engine.state().spec_runs.is_empty(), "{from:?}");
        let kept: Vec<_> = b.engine.state().runs.values().filter(|r| r.worktree.is_some()).collect();
        assert!(kept.is_empty(), "{from:?}: every worktree is torn down: {kept:?}");
    }
}

#[test]
fn a_failed_child_stops_only_what_depends_on_it_and_the_end_waits() {
    for from in BOTH {
        let mut b = board(from, 3, &[(1, 0)], &[]);
        b.fakes.worktrees.script_check("cargo test", false, "boom");
        b.fakes.worktrees.set_changed_files(&["src/a.rs"]);
        b.start();
        b.run();

        assert!(b.landed().is_empty(), "{from:?}");
        let held = b.held();
        assert!(held[&b.children[1]].starts_with("Waits for"), "{from:?}: {held:?}");
        assert_ne!(b.card(b.parent).phase.to_string(), "Review", "{from:?}");
        assert_eq!(b.engine.waits_on(b.children[0]), [b.children[1]], "{from:?}: shown before leaving it out");
    }
}

#[test]
fn a_child_left_out_is_not_built_and_keeps_the_parent_open() {
    for from in BOTH {
        let mut b = board(from, 2, &[], &[]);
        b.start();
        b.engine.dispatch(Command::LeaveOut { card: b.children[1], out: true }).unwrap();
        b.run();

        assert_eq!(b.landed(), [b.children[0]], "{from:?}");
        assert!(b.held()[&b.children[1]].contains("you left it out"), "{from:?}");
        assert_eq!(b.card(b.parent).phase.to_string(), "Review", "{from:?}: the end is reached without it");

        if from == From::Tasks {
            b.engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap();
        }
        b.engine.dispatch(Command::OpenPullRequest { card: b.parent, repo: DIR.into() }).unwrap();
        let review = b.engine.state().cards.iter().find(|c| c.kind == CardKind::Review).unwrap().id;
        b.engine.dispatch(Command::MergePullRequest { card: review, repo: DIR.into() }).unwrap();

        assert!(b.card(b.children[0]).phase.is_done(), "{from:?}");
        assert_eq!(b.card(b.parent).kind, CardKind::Spec, "{from:?}");
        assert!(!b.card(b.parent).phase.is_done(), "{from:?}: the parent stays open");
        let why = b.engine.timeline(b.parent).iter().any(|e| e.kind == TimelineKind::Decision && e.text.contains("stays open"));
        assert!(why, "{from:?}: it says why");
    }
}

#[test]
fn sending_it_back_runs_only_the_children_named() {
    for from in BOTH {
        let mut b = board(from, 2, &[], &[]);
        b.start();
        b.run();
        let before = b.engine.timeline(b.children[0]).len();

        b.engine.dispatch(Command::SendSpecBack { card: b.parent, children: vec![b.children[1]], note: "Say more".into() }).unwrap();

        assert_eq!(b.landed(), [b.children[0]], "{from:?}");
        assert_eq!(b.card(b.parent).kind, CardKind::Spec, "{from:?}");
        b.run();
        assert_eq!(b.landed(), [b.children[0], b.children[1]], "{from:?}");
        assert_eq!(b.engine.timeline(b.children[0]).len(), before, "{from:?}: the other did not run again");
        assert_eq!(b.card(b.parent).phase.to_string(), "Review", "{from:?}");
    }
}

#[test]
fn a_conflict_when_landing_goes_back_to_that_child() {
    let mut b = board(From::Issues, 2, &[], &[]);
    b.fakes.worktrees.conflict_on(&format!("factory/card-{}", b.children[1]));
    b.start();
    b.run();

    assert_eq!(b.landed(), [b.children[0]]);
    assert!(b.engine.timeline(b.children[1]).iter().any(|e| e.text.contains("conflict")));
}

#[test]
fn a_childs_own_label_picks_its_blueprint_and_one_without_checks_lands() {
    for from in BOTH {
        let mut b = board(from, 2, &[], &[(1, "note")]);
        b.start();
        b.run();

        assert_eq!(b.landed().len(), 2, "{from:?}: {:?}", b.held());
        assert!(b.engine.state().proving.get(&b.children[1]).is_none(), "{from:?}: no checks for a note");
    }
}

#[test]
fn a_circle_of_blockers_is_refused_naming_the_children() {
    for from in BOTH {
        let mut b = board(from, 2, &[(0, 1), (1, 0)], &[]);

        let refused = b.engine.dispatch(Command::StartSpec { card: b.parent, repo: DIR.into() }).unwrap_err().to_string();

        assert!(refused.contains("circle"), "{refused}");
        assert!(refused.contains(&b.card(b.children[0]).origin.label), "{from:?}: {refused}");
    }
}

#[test]
fn a_run_half_way_survives_a_restart() {
    let mut b = board(From::Issues, 2, &[(1, 0)], &[]);
    b.start();
    let Board { fakes, engine, parent, children } = b;
    drop(engine);

    let engine = Engine::new(fakes.ports(100)).unwrap();
    let mut b = Board { fakes, engine, parent, children };
    b.run();

    assert_eq!(b.landed(), b.children);
}

#[test]
fn a_child_added_at_the_source_joins() {
    let mut b = board(From::Issues, 1, &[], &[]);
    b.start();
    let late = b.fakes.github.file_issue("Late", BODY, &["inbox"]);
    b.fakes.github.link_sub_issue(b.parent, late);
    b.engine.dispatch(Command::Sync).unwrap();
    b.run();

    assert_eq!(b.landed(), [b.children[0], late]);
}

#[test]
fn tasks_show_review_when_landed_done_when_approved_and_the_parent_lists_them() {
    let mut b = board(From::Tasks, 2, &[], &[]);
    b.start();
    b.run();
    b.engine.dispatch(Command::Sync).unwrap();

    let status = |b: &Board, id: u64| {
        let key = b.card(id).origin.key.clone();
        b.fakes.tasks.sent().into_iter().rev().find_map(|w| match w {
            SourceWrite::SetStatus { key: k, status, .. } if k == key => Some(status),
            _ => None,
        })
    };
    assert_eq!(status(&b, b.children[0]), Some(WorkStatus::Review));
    b.engine.dispatch(Command::ConnectRepo { repo: REPO.into() }).unwrap();
    b.engine.dispatch(Command::OpenPullRequest { card: b.parent, repo: DIR.into() }).unwrap();
    let review = b.engine.state().cards.iter().find(|c| c.kind == CardKind::Review).unwrap().id;
    b.engine.dispatch(Command::MergePullRequest { card: review, repo: DIR.into() }).unwrap();
    b.engine.dispatch(Command::Sync).unwrap();

    assert_eq!(status(&b, b.children[1]), Some(WorkStatus::Done));
    assert_eq!(status(&b, b.parent), Some(WorkStatus::Done));
    let result = b.engine.card_page(b.parent).unwrap().result.unwrap().text;
    assert!(result.contains("Parts:") && result.contains("Part 1") && result.contains("Part 2"), "{result}");
    assert_eq!(b.card(b.parent).status, Status::Idle);
    }

#[test]
fn the_whole_is_set_up_before_its_checks() {
    let mut b = board(From::Issues, 1, &[], &[]);
    b.fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n[worktree]\nsetup = [\"install\"]\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n");
    b.start();
    b.run();

    let spec = b.engine.state().runs[&b.parent].worktree.clone().unwrap();
    let here = format!("{spec}: ");
    let ran: Vec<String> = b.fakes.worktrees.commands().iter().filter_map(|c| c.strip_prefix(&here).map(str::to_string)).collect();
    let at = |c: &str| ran.iter().position(|x| x == c).unwrap_or_else(|| panic!("{c}: {ran:?}"));
    assert!(at("install") < at("cargo test"), "{ran:?}");
}

fn status_sent(b: &Board, id: u64) -> Option<WorkStatus> {
    let key = b.card(id).origin.key.clone();
    b.fakes.tasks.sent().into_iter().rev().find_map(|w| match w {
        SourceWrite::SetStatus { key: k, status, .. } if k == key => Some(status),
        _ => None,
    })
}

#[test]
fn the_parent_shows_in_progress_from_the_first_child() {
    let mut b = board(From::Tasks, 2, &[], &[]);
    b.start();
    let ready = b.engine.take_ready_jobs().jobs;
    b.engine.dispatch(Command::Sync).unwrap();

    assert!(!ready.is_empty());
    assert_eq!(status_sent(&b, b.parent), Some(WorkStatus::InProgress));
}

#[test]
fn a_child_that_is_later_someone_elses_or_closed_unbuilt_is_not_built_and_says_why() {
    let mut b = board(From::Tasks, 4, &[], &[]);
    b.start();
    let key = |b: &Board, i: usize| b.card(b.children[i]).origin.key.clone();
    b.engine.dispatch(Command::SetLater { card: b.children[0], later: true }).unwrap();
    let (theirs, robot) = (key(&b, 1), key(&b, 2));
    b.fakes.tasks.edit(&theirs, |i| i.others = true);
    b.fakes.tasks.edit(&robot, |i| i.automated = true);
    b.engine.dispatch(Command::Sync).unwrap();
    b.run();

    assert_eq!(b.landed(), [b.children[3]], "{:?}", b.held());
    let held = b.held();
    assert!(held[&b.children[0]].contains("later"), "{held:?}");
    assert!(held[&b.children[1]].contains("someone else"), "{held:?}");
    assert!(held[&b.children[2]].contains("another program"), "{held:?}");

    let mut b = board(From::Issues, 2, &[], &[]);
    b.start();
    b.fakes.github.edit(b.children[0], |i| {
        i.state = factory_board_engine::IssueState::Closed;
        i.not_planned = true;
    });
    b.engine.dispatch(Command::Sync).unwrap();
    b.run();
    assert_eq!(b.landed(), [b.children[1]]);
    assert!(b.held()[&b.children[0]].contains("without being built"), "{:?}", b.held());
}

#[test]
fn a_child_removed_at_the_source_leaves_the_run() {
    let mut b = board(From::Tasks, 2, &[], &[]);
    b.start();
    let gone = b.card(b.children[1]).origin.key.clone();
    b.fakes.tasks.edit(&gone, |i| i.parent = None);
    b.engine.dispatch(Command::Sync).unwrap();
    b.run();

    assert_eq!(b.landed(), [b.children[0]]);
    assert_eq!(b.card(b.parent).phase.to_string(), "Review");
}

#[test]
fn a_child_waiting_on_a_persons_task_starts_once_it_is_done() {
    let mut b = board(From::Tasks, 2, &[(1, 0)], &[]);
    let theirs = b.card(b.children[0]).origin.key.clone();
    b.fakes.tasks.edit(&theirs, |i| i.others = true);
    b.engine.dispatch(Command::Sync).unwrap();
    b.start();
    b.run();
    assert!(b.landed().is_empty(), "{:?}", b.held());

    b.fakes.tasks.edit(&theirs, |i| i.done = true);
    b.engine.dispatch(Command::Sync).unwrap();
    b.run();

    assert_eq!(b.landed(), [b.children[1]], "{:?}", b.held());
}

#[test]
fn a_blueprint_can_ask_for_a_review_of_each_child() {
    let mut b = board(From::Issues, 2, &[], &[]);
    b.fakes.repo.put("blueprint.toml", &BLUEPRINT.replace("[blueprints.software]\n", "[blueprints.software]\nreview_children = true\n"));
    b.start();
    b.run();

    assert!(b.landed().is_empty());
    assert!(b.fakes.worktrees.bases().iter().all(|(_, base)| base == "main"), "each is built on the base");
    for id in b.children.clone() {
        b.engine.dispatch(Command::SendToReview { card: id, approve_unproved: true }).unwrap();
        b.engine.dispatch(Command::OpenPullRequest { card: id, repo: DIR.into() }).unwrap();
        let review = b.engine.state().cards.iter().find(|c| c.kind == CardKind::Review && !c.phase.is_done()).unwrap().id;
        b.engine.dispatch(Command::MergePullRequest { card: review, repo: DIR.into() }).unwrap();
    }
    assert!(b.card(b.parent).phase.is_done(), "the last delivery finishes the parent");
    assert!(b.engine.state().spec_runs.is_empty());
}

#[test]
fn the_one_pull_request_lists_every_child_then_the_parent_and_gates_once() {
    let mut b = board(From::Issues, 2, &[], &[]);
    b.fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n[gates]\nmigration_paths = [\"db/migrations/**\"]\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n");
    b.fakes.worktrees.set_changed_files(&["db/migrations/001_users.sql"]);
    b.start();
    b.run();
    b.engine.dispatch(Command::OpenPullRequest { card: b.parent, repo: DIR.into() }).unwrap();

    let pulls = b.fakes.github.pull_requests();
    assert_eq!(pulls.len(), 1);
    let body = &pulls[0].body;
    for part in ["Part 1", "Part 2", "All of it"] {
        assert!(body.contains(part), "{part}: {body}");
    }
    let review = b.engine.state().cards.iter().find(|c| c.kind == CardKind::Review).unwrap().id;
    let merge = Command::MergePullRequest { card: review, repo: DIR.into() };
    assert!(b.engine.dispatch(merge.clone()).is_err(), "the gated path needs approval");
    b.engine.dispatch(Command::ApproveMergeGate { card: review }).unwrap();
    b.engine.dispatch(merge).unwrap();
}

#[test]
fn a_parent_with_nothing_to_check_goes_straight_to_its_approval() {
    let mut b = board(From::Issues, 1, &[], &[(0, "note")]);
    b.start();
    b.fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n");
    b.fakes.github.edit(b.parent, |i| i.body = "No list here.".into());
    b.engine.dispatch(Command::Sync).unwrap();
    b.run();

    assert_eq!(b.card(b.parent).phase.to_string(), "Review", "{:?}", b.held());
    assert!(b.engine.state().proving.get(&b.parent).is_none());
}

#[test]
fn the_page_reads_the_order_and_where_each_child_is() {
    for from in BOTH {
        let mut b = board(from, 3, &[(0, 1)], &[]);
        let before = b.order();
        let ids: Vec<u64> = before.iter().map(|c| c.id).collect();
        assert_eq!(ids, [b.children[1], b.children[0], b.children[2]], "{from:?}: blockers come first");
        assert_eq!(before[1].stage, ChildStage::Waiting, "{from:?}");
        assert_eq!(before[1].waits_for, [b.children[1]], "{from:?}: it names what it waits for");
        assert_eq!((before[0].stage, before[2].stage), (ChildStage::Ready, ChildStage::Ready), "{from:?}");

        b.start();
        b.engine.dispatch(Command::LeaveOut { card: b.children[2], out: true }).unwrap();
        let left = b.order().into_iter().find(|c| c.id == b.children[2]).unwrap();
        assert_eq!(left.stage, ChildStage::LeftOut, "{from:?}");
        assert_eq!(left.why.as_deref(), Some("you left it out"), "{from:?}");
        b.run();
        let after = b.order();
        assert!(after.iter().filter(|c| c.id != b.children[2]).all(|c| c.stage == ChildStage::Landed), "{from:?}: {after:?}");
    }
}

#[test]
fn a_paused_spec_starts_nothing_and_goes_on_when_let_go() {
    for from in BOTH {
        let mut b = board(from, 2, &[], &[]);
        b.start();
        b.engine.dispatch(Command::PauseSpec { card: b.parent, paused: true }).unwrap();
        b.run();
        assert!(b.landed().is_empty(), "{from:?}: nothing started while paused");
        assert!(b.engine.specs()[0].paused && b.order().iter().all(|c| c.stage == ChildStage::Paused), "{from:?}");
        assert!(b.engine.start_build(b.children[0], DIR, None, false).unwrap_err().to_string().contains("paused"), "{from:?}: not even by hand");

        b.engine.dispatch(Command::PauseSpec { card: b.parent, paused: false }).unwrap();
        b.run();
        assert_eq!(b.landed().len(), 2, "{from:?}");
    }
}

#[test]
fn one_child_can_be_paused_while_the_others_go_on() {
    for from in BOTH {
        let mut b = board(from, 2, &[], &[]);
        b.start();
        b.engine.dispatch(Command::PauseSpec { card: b.children[1], paused: true }).unwrap();
        b.run();
        assert_eq!(b.landed(), [b.children[0]], "{from:?}");
        let paused = b.order().into_iter().find(|c| c.id == b.children[1]).unwrap();
        assert_eq!(paused.stage, ChildStage::Paused, "{from:?}");

        b.engine.dispatch(Command::PauseSpec { card: b.children[1], paused: false }).unwrap();
        b.run();
        assert_eq!(b.landed().len(), 2, "{from:?}");
        assert!(b.engine.dispatch(Command::PauseSpec { card: 9999, paused: true }).is_err(), "a card outside a Spec cannot be paused");
    }
}

const TWO_AT_ONCE: &str = "[repo]\nbase_branch = \"main\"\n[limits]\nconcurrency = 2\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n";

fn running(b: &Board) -> Vec<u64> {
    b.children.iter().copied().filter(|c| b.card(*c).status == Status::Running).collect()
}

#[test]
fn children_with_no_order_between_them_run_together_up_to_the_limit() {
    let mut b = board(From::Issues, 3, &[], &[]);
    b.fakes.repo.put("factory.toml", TWO_AT_ONCE);
    b.start();

    let first = b.engine.take_ready_jobs().jobs;
    assert_eq!(first.len(), 2, "two of the three start with a limit of 2");
    assert_eq!(running(&b), [b.children[0], b.children[1]]);
    let again = b.engine.take_ready_jobs().jobs;
    assert!(again.is_empty(), "the limit is full while those two run");
}

#[test]
fn a_limit_of_one_runs_the_children_one_at_a_time() {
    let mut b = board(From::Issues, 3, &[], &[]);
    b.start();

    assert_eq!(b.engine.take_ready_jobs().jobs.len(), 1);
    assert_eq!(running(&b).len(), 1);
}

#[test]
fn a_child_that_waits_on_another_does_not_start_beside_it() {
    let mut b = board(From::Issues, 2, &[(1, 0)], &[]);
    b.fakes.repo.put("factory.toml", TWO_AT_ONCE);
    b.start();

    assert_eq!(b.engine.take_ready_jobs().jobs.len(), 1);
    assert_eq!(running(&b), [b.children[0]]);
}

#[test]
fn a_conflict_goes_back_with_the_conflict_spends_no_retry_and_lands_after() {
    let mut b = board(From::Issues, 2, &[], &[]);
    b.fakes.repo.put("factory.toml", TWO_AT_ONCE);
    let (a, c) = (b.children[0], b.children[1]);
    b.fakes.worktrees.conflict_on(&format!("factory/card-{c}"));
    b.start();
    b.run();

    assert_eq!(b.landed(), [a], "one landed, one did not");
    assert!(b.engine.timeline(c).iter().any(|e| e.text.contains("conflict")));
    let used = |b: &Board| b.engine.state().proving.get(&c).map(|p| p.retries_used).unwrap_or(0);
    assert_eq!(used(&b), 0, "a conflict is not a failed check");

    b.fakes.worktrees.conflict_on("none");
    b.run();
    assert_eq!(b.landed(), [a, c], "it lands once the conflict is settled");
    assert_eq!(used(&b), 0);
}

#[test]
fn the_limit_is_shared_between_every_running_spec() {
    let mut b = board(From::Issues, 2, &[], &[]);
    b.fakes.repo.put("factory.toml", TWO_AT_ONCE);
    let other = b.fakes.github.file_issue("Another whole", BODY, &["inbox"]);
    let part = b.fakes.github.file_issue("Its part", BODY, &["inbox"]);
    b.fakes.github.link_sub_issue(other, part);
    b.engine.dispatch(Command::Sync).unwrap();
    let id = |b: &Board, n: u64| b.engine.state().cards.iter().find(|c| c.origin.key.ends_with(&n.to_string())).expect("card").id;
    let other = id(&b, other);
    b.start();
    b.engine.dispatch(Command::StartSpec { card: other, repo: DIR.into() }).unwrap();

    let jobs = b.engine.take_ready_jobs().jobs;
    assert_eq!(jobs.len(), 2, "three children are ready and the Project's limit is 2");
}

#[test]
fn when_the_checks_fail_on_the_shared_branch_the_child_that_landed_last_gets_the_failure() {
    // The children's own blueprint has no checks, so the only checks are those of the whole.
    let mut b = board(From::Issues, 2, &[], &[(0, "note"), (1, "note")]);
    b.fakes.repo.put("factory.toml", TWO_AT_ONCE);
    b.fakes.worktrees.script_check("cargo test", false, "the pieces do not fit");
    b.start();
    b.run();

    let (first, last) = (b.children[0], b.children[1]);
    let said = |id: u64| b.engine.timeline(id).iter().any(|e| e.text.contains("A check failed on the whole Spec"));
    assert!(said(last), "{:?}", b.engine.timeline(last).iter().map(|e| e.text.clone()).collect::<Vec<_>>());
    assert!(!said(first), "only the child that landed last is sent back");
}

// ---- Without GitHub and without Git ----

fn folder_board(blueprint: &str, count: usize) -> Board {
    let f = fakes(blueprint);
    f.folders.set_folder(DIR, false);
    f.repo.put("factory.toml", TWO_AT_ONCE);
    board_from(f, From::Tasks, count, &[], &[])
}

fn spec_folder(b: &Board) -> String {
    format!("{DIR}-cards/card-{}", b.parent)
}

#[test]
fn without_git_the_children_share_one_folder_and_run_one_at_a_time_whatever_the_limit() {
    let mut b = folder_board(BLUEPRINT, 3);
    b.start();

    assert_eq!(b.engine.take_ready_jobs().jobs.len(), 1, "the limit is 2 and still one at a time");
    assert_eq!(b.engine.state().runs[&b.parent].worktree.as_deref(), Some(spec_folder(&b).as_str()));
    assert!(b.engine.state().runs[&b.parent].branch.is_none(), "no branch without Git");
}

#[test]
fn without_git_a_version_is_kept_after_each_child_named_for_it_and_can_be_restored() {
    let mut b = folder_board(BLUEPRINT, 2);
    let folder = spec_folder(&b);
    b.start();
    let (one, two) = (b.children[0], b.children[1]);
    b.fakes.folders.set_content(&folder, "first part");
    b.engine.dispatch(Command::StartRun { card: one, repo: DIR.into(), prompt: None }).unwrap();
    b.fakes.folders.set_content(&folder, "first part and second part");
    b.engine.dispatch(Command::StartRun { card: two, repo: DIR.into(), prompt: None }).unwrap();

    let versions = b.engine.card_versions(two, DIR).unwrap();
    assert_eq!(versions.len(), 2, "{versions:?}");
    let named = |id: u64| versions.iter().any(|v| v.label.starts_with("After ") && v.label.contains(&b.card(id).title));
    assert!(named(one) && named(two), "{versions:?}");

    let before_second = versions.iter().find(|v| v.label.contains(&b.card(one).title)).unwrap().id.clone();
    b.engine.dispatch(Command::RestoreVersion { card: two, repo: DIR.into(), version: before_second }).unwrap();
    assert_eq!(b.fakes.folders.content(&folder), "first part");
}

const SAVES: &str = r#"version = 1
default = "software"

[blueprints.software]

[[blueprints.software.phases]]
name = "Writing"
step = "agent"

[[blueprints.software.phases]]
name = "Review"
step = "approval"

[[blueprints.software.phases]]
name = "Save"
step = "deliver"
save_to_folder = true
"#;

#[test]
fn without_git_the_finished_folder_is_delivered_once_as_the_blueprint_says() {
    let mut b = folder_board(SAVES, 2);
    b.fakes.folders.set_content(&spec_folder(&b), "both parts");
    b.fakes.folders.put_file(&spec_folder(&b), "post.md", "both parts");
    b.start();
    b.run();

    assert_eq!(b.card(b.parent).phase.to_string(), "Review", "{:?}", b.held());
    fn save(b: &mut Board, card: u64) -> Result<Vec<Event>, factory_board_engine::EngineError> {
        b.engine.dispatch(Command::SaveToFolder { card, repo: DIR.into(), folder: Some("/out".into()), overwrite: false })
    }
    let (child, parent) = (b.children[0], b.parent);
    assert!(save(&mut b, child).is_err(), "a child is not delivered alone");

    save(&mut b, parent).unwrap();
    for id in b.children.iter().chain([&b.parent]) {
        assert!(b.card(*id).phase.is_done(), "{id} is {}", b.card(*id).phase);
    }
    assert!(save(&mut b, parent).is_err(), "it is delivered once");
    assert!(b.engine.state().spec_runs.is_empty(), "the run is over");
}

#[test]
fn in_a_local_git_project_the_one_approval_merges_the_shared_branch_and_pushes_nothing() {
    let mut b = board(From::Tasks, 2, &[], &[]);
    b.start();
    b.run();
    assert_eq!(b.card(b.parent).phase.to_string(), "Review", "{:?}", b.held());

    b.engine.dispatch(Command::MergeLocally { card: b.parent, repo: DIR.into() }).unwrap();

    assert!(b.fakes.github.pushes().is_empty(), "nothing is pushed");
    let spec_branch = b.engine.state().runs[&b.parent].branch.clone();
    let spec_branch = spec_branch.expect("a branch");
    assert!(b.fakes.worktrees.base_merges().iter().any(|m| m.starts_with(&format!("{spec_branch} into main"))), "{:?}", b.fakes.worktrees.base_merges());
    for id in b.children.iter().chain([&b.parent]) {
        assert!(b.card(*id).phase.is_done(), "{id} is {}", b.card(*id).phase);
    }
}
