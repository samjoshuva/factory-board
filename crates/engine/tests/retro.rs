//! Retro through the engine interface: a scripted Retro agent, fake GitHub and worktrees, a
//! clock set per engine. The Retro reads only stored records, refuses proposals without linked
//! evidence, ranks and caps them, remembers rejections, ships approved changes as one ordinary
//! Review card per project, and re-measures accepted changes at the next Retro.

use factory_board_engine::fakes::{Fakes, ScriptedRun};
use factory_board_engine::retro::{
    Metric, MetricKind, ProposalDraft, ProposalState, ProposalTarget, RetroDraft, Verdict, PERIOD_SECS,
};
use factory_board_engine::{
    parse_retro, Card, CardKind, CheckResult, Command, Engine, Event, Mover, Phase, ProvingRecord, ProvingRun,
    ProofKind, ResultStatus, Status, TimelineEntry, TimelineKind,
};

const DAY: u64 = 86_400;
const T0: u64 = 15 * DAY;
const REPO: &str = "/repo";

const FACTORY_TOML: &str = r#"
[repo]
base_branch = "main"

[worktree]
setup = []

[[checks]]
name = "tests"
command = "cargo test"

[limits]
retries = 2
"#;

fn entry(at: u64, kind: TimelineKind, text: &str) -> TimelineEntry {
    TimelineEntry { at, kind, text: text.into(), delivered: false }
}

/// Four Tickets with something to learn from in their timelines, all captured by day 0.
fn seeded(fakes: &Fakes) {
    fakes.repo.put("factory.toml", FACTORY_TOML);
    // Issue numbers 1..=10 are taken by the seeded cards and whatever they carry.
    for i in 1..=10 {
        fakes.github.file_issue(&format!("seed {i}"), "", &[]);
    }
    let mut state = fakes.store.saved.lock().unwrap();
    for (id, title) in [(1, "Export"), (2, "Import"), (3, "Billing"), (4, "Search")] {
        state.cards.push(Card {
            id,
            title: title.into(),
            phase: Phase::new("Building"),
            status: Status::Idle,
            kind: CardKind::Ticket,
            created_at: 0, origin: Default::default(), ..Default::default()
        });
    }
    let t = &mut state.timelines;
    t.insert(
        1,
        vec![
            entry(2 * DAY, TimelineKind::GateBlocked, "Blocked at Outward action: curl https://example.com. Waiting for your decision."),
            entry(2 * DAY + 1, TimelineKind::GateDecision, "You denied: curl https://example.com. Note: do not use the network"),
            entry(3 * DAY, TimelineKind::Comment, "please stop touching the migrations folder"),
        ],
    );
    t.insert(
        2,
        vec![
            entry(3 * DAY, TimelineKind::GateBlocked, "Blocked at Migration or auth change: psql prod"),
            entry(4 * DAY, TimelineKind::ProvingFailed, "Proving run 1 failed: Check \"engine\" failed"),
        ],
    );
    state.proving.insert(
        2,
        ProvingRecord {
            runs: vec![ProvingRun {
                held_for_review: false,
                commit: None,
                weakened: vec![],
                phase: String::new(),
                number: 1,
                at: 4 * DAY,
                checklist: vec![],
                verdicts: vec![],
                checks: vec![CheckResult {
                    name: "engine".into(),
                    command: "cargo test".into(),
                    status: ResultStatus::Failed,
                    log: String::new(),
                    log_tail: String::new(),
                }],
                proofs: vec![],
                passed: false,
                explanation: Some("Check \"engine\" failed".into()),
                failure: None,
                superseded: false,
                review: None,
            }],
            ..Default::default()
        },
    );
    let t = &mut state.timelines;
    t.insert(3, vec![entry(5 * DAY, TimelineKind::MergeRefused, "GitHub refused the merge: required check missing.")]);
    t.insert(4, vec![entry(6 * DAY, TimelineKind::Comment, "naming is inconsistent")]);
}

fn engine_at(fakes: &Fakes, now: u64) -> Engine {
    fakes.agent.reviewer_finds_nothing();
    Engine::new(fakes.ports(now)).unwrap()
}

fn rule(file: &str, entry: &str) -> ProposalTarget {
    ProposalTarget::RulesEntry { file: file.into(), entry: entry.into() }
}

fn draft(summary: &str, target: ProposalTarget, evidence: &[u64], severity: u8) -> ProposalDraft {
    ProposalDraft {
        summary: summary.into(),
        target,
        evidence: evidence.to_vec(),
        severe: false,
        severity,
        metric: None,
        project: None,
    }
}

fn script(fakes: &Fakes, report: &str, proposals: Vec<ProposalDraft>) {
    fakes
        .agent
        .scripted
        .lock()
        .unwrap()
        .push(ScriptedRun::retro("retro-session", RetroDraft { report: report.into(), proposals }));
}

fn retro_card(engine: &Engine) -> u64 {
    engine.state().cards.iter().rev().find(|c| c.kind == CardKind::Retro).expect("a Retro card").id
}

fn summaries(engine: &Engine, retro: u64) -> Vec<String> {
    engine.state().retros[&retro].proposals.iter().map(|p| p.summary.clone()).collect()
}

fn run_now(engine: &mut Engine) -> u64 {
    engine.dispatch(Command::RunRetroNow { repo: REPO.into() }).unwrap();
    retro_card(engine)
}

#[test]
fn run_retro_now_creates_a_retro_card_with_a_report_and_ranked_proposals() {
    let fakes = Fakes::new();
    seeded(&fakes);
    script(
        &fakes,
        "Two gate blocks and one refused merge this fortnight.",
        vec![
            draft("Add a migrations rule", rule("CLAUDE.md", "migrations"), &[1, 2], 2),
            draft("Require the engine Check earlier", ProposalTarget::Check { name: "engine".into() }, &[2, 3], 5),
            draft("Raise the retry limit", ProposalTarget::ProjectSetting { setting: "limits.retries".into() }, &[2, 4], 3),
        ],
    );
    let mut engine = engine_at(&fakes, T0);

    let events = engine.dispatch(Command::RunRetroNow { repo: REPO.into() }).unwrap();

    let retro = retro_card(&engine);
    let card = engine.state().cards.iter().find(|c| c.id == retro).unwrap();
    assert_eq!(card.kind, CardKind::Retro);
    assert_eq!(card.status, Status::NeedsYou, "the founder has proposals to decide");
    assert!(events.iter().any(|e| matches!(e, Event::RetroFinished { proposals: 3, refused: 0, .. })));
    let page = engine.card_page(retro).unwrap();
    let record = page.retro.expect("the card page carries the Retro");
    assert_eq!(record.report, "Two gate blocks and one refused merge this fortnight.");
    let figure = |label: &str| record.numbers.iter().find(|n| n.label == label).map(|n| n.value.clone());
    assert_eq!(figure("Gate blocks").as_deref(), Some("2"));
    assert_eq!(figure("Merges refused by GitHub").as_deref(), Some("1"));
    assert_eq!(figure("Gate denials by the founder").as_deref(), Some("1"));
    assert_eq!(figure("Founder notes").as_deref(), Some("2"));
    // Most severe first, whatever order the agent wrote them in.
    assert_eq!(
        summaries(&engine, retro),
        ["Require the engine Check earlier", "Raise the retry limit", "Add a migrations rule"]
    );
    assert!(record.proposals.iter().all(|p| p.state == ProposalState::Proposed));
    assert!(engine.morning_review().needs_you.iter().any(|c| c.id == retro));
}

#[test]
fn the_retro_agent_is_handed_only_the_boards_records() {
    let fakes = Fakes::new();
    seeded(&fakes);
    script(&fakes, "ok", vec![]);
    let mut engine = engine_at(&fakes, T0);

    run_now(&mut engine);

    let requests = fakes.agent.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let prompt = &requests[0].prompt;
    for fact in [
        "please stop touching the migrations folder", // the founder's note
        "do not use the network",                      // a gate denial
        "psql prod",                                    // a gate block
        "required check missing",                       // what happened to a pull request
        "Check \"engine\" failed",                      // proving
        "Card #1 \"Export\"",
        "Gate blocks: 2",
    ] {
        assert!(prompt.contains(fact), "the digest should carry: {fact}\n{prompt}");
    }
    assert!(prompt.contains("do not read the repo"), "the agent is told to use the digest alone");
    assert!(fakes.worktrees.worktrees().is_empty(), "a Retro makes no worktree");
}

#[test]
fn a_retro_is_created_every_two_weeks_by_the_clock() {
    let fakes = Fakes::new();
    seeded(&fakes);
    script(&fakes, "first", vec![]);
    script(&fakes, "second", vec![]);

    // Two weeks have not passed since the board's first card.
    let mut early = engine_at(&fakes, T0 - 2 * DAY);
    early.dispatch(Command::Tick { repo: REPO.into() }).unwrap();
    assert!(early.state().retros.is_empty(), "not due yet");

    let mut due = engine_at(&fakes, T0);
    due.dispatch(Command::Tick { repo: REPO.into() }).unwrap();
    assert_eq!(due.state().retros.len(), 1, "a Retro card is created when two weeks are up");

    due.dispatch(Command::Tick { repo: REPO.into() }).unwrap();
    assert_eq!(due.state().retros.len(), 1, "one tick later it is not due again");

    let mut next_period = engine_at(&fakes, T0 + PERIOD_SECS - 1);
    next_period.dispatch(Command::Tick { repo: REPO.into() }).unwrap();
    assert_eq!(next_period.state().retros.len(), 1);

    let mut next_period = engine_at(&fakes, T0 + PERIOD_SECS);
    next_period.dispatch(Command::Tick { repo: REPO.into() }).unwrap();
    assert_eq!(next_period.state().retros.len(), 2, "and again two weeks later");
}

#[test]
fn run_retro_now_works_at_any_time_and_resets_the_clock() {
    let fakes = Fakes::new();
    seeded(&fakes);
    script(&fakes, "manual", vec![]);
    let mut engine = engine_at(&fakes, 3 * DAY);
    assert!(!engine.retro_due());

    run_now(&mut engine);

    assert_eq!(engine.state().retros.len(), 1);
    let mut later = engine_at(&fakes, T0);
    later.dispatch(Command::Tick { repo: REPO.into() }).unwrap();
    assert_eq!(later.state().retros.len(), 1, "the manual Retro counted, so nothing is due at day 15");
}

#[test]
fn a_proposal_without_linked_evidence_cannot_be_created() {
    let fakes = Fakes::new();
    seeded(&fakes);
    script(
        &fakes,
        "r",
        vec![
            draft("No evidence at all", rule("CLAUDE.md", "a"), &[], 4),
            draft("One card that is not severe", rule("CLAUDE.md", "b"), &[4], 4),
            draft("Two cards", rule("CLAUDE.md", "c"), &[1, 2], 2),
        ],
    );
    let mut engine = engine_at(&fakes, T0);
    let retro = run_now(&mut engine);

    assert_eq!(summaries(&engine, retro), ["Two cards"], "only the proposal with evidence exists");
    let refused = &engine.state().retros[&retro].refused;
    assert_eq!(refused.len(), 2);
    assert!(refused.iter().all(|r| r.reason.contains("evidence")));

    // The same rule through the command: refused, nothing is stored.
    let before = engine.state().clone();
    for evidence in [vec![], vec![4], vec![1, 1]] {
        let bad = draft("Still no evidence", rule("CLAUDE.md", "d"), &evidence, 5);
        let err = engine.dispatch(Command::AddProposal { retro, proposal: bad }).unwrap_err();
        assert!(err.to_string().contains("cannot be created"), "{err}");
    }
    let unknown = draft("Evidence that is not on the board", rule("CLAUDE.md", "e"), &[1, 99], 5);
    assert!(engine.dispatch(Command::AddProposal { retro, proposal: unknown }).is_err());
    assert_eq!(engine.state(), &before, "a refused proposal changes nothing");
}

#[test]
fn one_card_is_enough_only_when_it_is_flagged_as_a_severe_incident() {
    let fakes = Fakes::new();
    seeded(&fakes);
    script(&fakes, "r", vec![]);
    let mut engine = engine_at(&fakes, T0);
    let retro = run_now(&mut engine);

    // Card 3 had a merge refused: a severe incident. Card 4 only has a note.
    let severe = ProposalDraft { severe: true, ..draft("Protect main", rule("CLAUDE.md", "merge"), &[3], 5) };
    engine.dispatch(Command::AddProposal { retro, proposal: severe }).unwrap();
    let p = &engine.state().retros[&retro].proposals[0];
    assert!(p.severe_incident);
    assert_eq!(p.evidence, [3]);

    let not_severe = ProposalDraft { severe: true, ..draft("Naming", rule("CLAUDE.md", "names"), &[4], 5) };
    let err = engine.dispatch(Command::AddProposal { retro, proposal: not_severe }).unwrap_err();
    assert!(err.to_string().contains("no"), "{err}");
}

#[test]
fn at_most_five_proposals_are_kept_most_severe_first() {
    let fakes = Fakes::new();
    seeded(&fakes);
    let many = (1..=7).map(|i| draft(&format!("Change {i}"), rule("CLAUDE.md", &format!("e{i}")), &[1, 2], i as u8 % 5 + 1)).collect();
    script(&fakes, "r", many);
    let mut engine = engine_at(&fakes, T0);
    let retro = run_now(&mut engine);

    let record = &engine.state().retros[&retro];
    assert_eq!(record.proposals.len(), 5);
    let severities: Vec<u8> = record.proposals.iter().map(|p| p.severity).collect();
    assert!(severities.windows(2).all(|w| w[0] >= w[1]), "{severities:?}");
    assert_eq!(record.refused.len(), 2);
    assert!(record.refused.iter().all(|r| r.reason.contains("at most 5")));
    let sixth = draft("One more", rule("CLAUDE.md", "more"), &[1, 2], 5);
    assert!(engine.dispatch(Command::AddProposal { retro, proposal: sixth }).is_err());
}

#[test]
fn each_proposal_is_approved_or_rejected_on_its_own_and_a_rejection_is_not_proposed_again() {
    let fakes = Fakes::new();
    seeded(&fakes);
    script(
        &fakes,
        "r",
        vec![
            draft("Add a migrations rule", rule("CLAUDE.md", "migrations"), &[1, 2], 5),
            draft("Retry more", ProposalTarget::ProjectSetting { setting: "limits.retries".into() }, &[2, 4], 4),
        ],
    );
    let mut engine = engine_at(&fakes, T0);
    let retro = run_now(&mut engine);

    engine.dispatch(Command::RejectProposal { retro, number: 1 }).unwrap();
    let proposals = &engine.state().retros[&retro].proposals;
    assert_eq!(proposals[0].state, ProposalState::Rejected);
    assert_eq!(proposals[1].state, ProposalState::Proposed, "the other proposal is untouched");
    assert_eq!(engine.state().cards.iter().find(|c| c.id == retro).unwrap().status, Status::NeedsYou);
    assert!(engine.dispatch(Command::RejectProposal { retro, number: 1 }).is_err(), "decided once");

    engine.dispatch(Command::ApproveProposal { retro, number: 2 }).unwrap();
    assert_eq!(engine.state().retros[&retro].proposals[1].state, ProposalState::Approved);
    assert_eq!(engine.state().cards.iter().find(|c| c.id == retro).unwrap().status, Status::Idle, "everything is decided");

    // The next Retro proposes the same thing again (different case and spacing): it is refused.
    script(
        &fakes,
        "second",
        vec![
            draft("add a  MIGRATIONS rule", rule("CLAUDE.md", "Migrations"), &[1, 2], 5),
            draft("A new idea", rule("CLAUDE.md", "other"), &[1, 2], 1),
        ],
    );
    let mut later = engine_at(&fakes, T0 + 20 * DAY);
    let second = run_now(&mut later);
    assert_eq!(summaries(&later, second), ["A new idea"]);
    let refused = &later.state().retros[&second].refused;
    assert_eq!(refused.len(), 1);
    assert!(refused[0].reason.contains("rejected"));
    // The same summary on a different target is a different proposal.
    let other_target = draft("Add a migrations rule", rule("CLAUDE.md", "elsewhere"), &[1, 2], 2);
    later.dispatch(Command::AddProposal { retro: second, proposal: other_target }).unwrap();
}

#[test]
fn a_follow_up_idea_proposal_captures_an_idea_when_approved() {
    let fakes = Fakes::new();
    seeded(&fakes);
    script(
        &fakes,
        "r",
        vec![draft("Look at flaky exports", ProposalTarget::FollowUpIdea { title: "Investigate flaky exports".into() }, &[1, 2], 3)],
    );
    let mut engine = engine_at(&fakes, T0);
    let retro = run_now(&mut engine);

    engine.dispatch(Command::ApproveProposal { retro, number: 1 }).unwrap();

    let idea = engine.state().retros[&retro].proposals[0].idea.expect("an Idea was captured");
    let card = engine.state().cards.iter().find(|c| c.id == idea).unwrap();
    assert_eq!((card.kind, card.phase.clone(), card.title.as_str()), (CardKind::Idea, Phase::inbox(), "Investigate flaky exports"));
}

/// Drive the Ticket-like card a Retro created through the ordinary pipeline to a merge.
fn through_the_gates(engine: &mut Engine, ticket: u64) -> u64 {
    engine.dispatch(Command::MoveCard { card: ticket, to: Phase::new("Proving"), by: Mover::Agent }).unwrap();
    engine.dispatch(Command::RunProving { card: ticket, repo: REPO.into() }).unwrap();
    engine.dispatch(Command::SendToReview { card: ticket, approve_unproved: true }).unwrap();
    engine.dispatch(Command::OpenPullRequest { card: ticket, repo: REPO.into() }).unwrap();
    *engine.state().pull_requests.keys().next().expect("a pull request")
}

#[test]
fn approved_proposals_ship_as_one_ordinary_review_card_per_project() {
    let fakes = Fakes::new();
    seeded(&fakes);
    script(
        &fakes,
        "r",
        vec![
            draft("Add a migrations rule", rule("CLAUDE.md", "migrations"), &[1, 2], 5),
            draft("Retry more", ProposalTarget::ProjectSetting { setting: "limits.retries".into() }, &[2, 4], 4),
            draft("Drop the lint Check", ProposalTarget::Check { name: "lint".into() }, &[1, 4], 2),
        ],
    );
    let mut engine = engine_at(&fakes, T0);
    let retro = run_now(&mut engine);
    engine.dispatch(Command::ApproveProposal { retro, number: 1 }).unwrap();
    engine.dispatch(Command::ApproveProposal { retro, number: 2 }).unwrap();
    engine.dispatch(Command::RejectProposal { retro, number: 3 }).unwrap();
    assert!(fakes.github.pull_requests().is_empty(), "nothing ships until the founder says so");

    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("change", &["Edited CLAUDE.md and factory.toml"], 0.1, 3));
    engine.dispatch(Command::ShipApprovedProposals { retro, repo: REPO.into() }).unwrap();

    // One Ticket-like card carries both approved changes; an agent run made them in a worktree.
    let proposals = &engine.state().retros[&retro].proposals;
    let ticket = proposals[0].change.expect("the change is carried by a card");
    assert_eq!(proposals[1].change, Some(ticket));
    assert_eq!(proposals[2].change, None, "the rejected proposal ships nothing");
    assert_eq!(fakes.worktrees.worktrees().len(), 1);
    let prompt = fakes.agent.requests.lock().unwrap().last().unwrap().prompt.clone();
    assert!(prompt.contains("migrations") && prompt.contains("limits.retries"), "{prompt}");
    assert!(!prompt.contains("lint"), "a rejected proposal is not in the change prompt");
    let page = engine.card_page(ticket).unwrap();
    assert_eq!(page.card.kind, CardKind::Ticket);
    assert_eq!(page.card.phase, Phase::new("Building"));
    assert_eq!(page.criteria.len(), 2, "one criterion per approved change");
    let timeline = engine.timeline(ticket);
    assert!(
        timeline.iter().any(|e| e.kind == TimelineKind::PlanApproved && e.text.contains("proposals 1, 2") && e.text.contains("none")),
        "the proposal approval is recorded as the plan approval"
    );
    assert_eq!(engine.state().plans[&ticket].proof_kinds, vec![ProofKind::None]);
    assert!(engine.dispatch(Command::ShipApprovedProposals { retro, repo: REPO.into() }).is_err(), "nothing left to ship");

    // The normal gates: Proving, the founder's send to review, then one PR and its Review card.
    let review = through_the_gates(&mut engine, ticket);
    assert_eq!(fakes.github.pull_requests().len(), 1);
    let review_page = engine.card_page(review).unwrap();
    assert_eq!(review_page.card.kind, CardKind::Review);
    assert_eq!(review_page.carries.iter().map(|c| c.id).collect::<Vec<_>>(), [ticket]);
    assert_eq!(fakes.github.pull_request(review).head.as_str(), format!("factory/card-{}", engine.state().ref_of(ticket).trim_start_matches('#')));

    // The agent cannot take it past the merge gate; the founder merges.
    let refused = engine.dispatch(Command::MoveCard { card: review, to: Phase::done(), by: Mover::Agent }).unwrap();
    assert!(matches!(refused[0], Event::MoveRefused { .. }));
    engine.dispatch(Command::MergePullRequest { card: review, repo: REPO.into() }).unwrap();
    assert!(fakes.github.pull_request(review).merged);
}

#[test]
fn approving_a_proposal_is_not_shipping_it_for_another_project() {
    let fakes = Fakes::new();
    seeded(&fakes);
    script(&fakes, "r", vec![draft("Retry more", ProposalTarget::ProjectSetting { setting: "limits.retries".into() }, &[2, 4], 4)]);
    let mut engine = engine_at(&fakes, T0);
    let retro = run_now(&mut engine);
    engine.dispatch(Command::ApproveProposal { retro, number: 1 }).unwrap();
    let err = engine.dispatch(Command::ShipApprovedProposals { retro, repo: "/elsewhere".into() }).unwrap_err();
    assert!(err.to_string().contains("no approved proposal"), "{err}");
}

/// Retro one proposes a measurable change; it is approved, shipped and merged at T0.
fn accepted_and_shipped(fakes: &Fakes) -> (u64, u64) {
    seeded(fakes);
    let proposal = ProposalDraft {
        metric: Some(Metric { kind: MetricKind::GateBlocks, contains: None }),
        ..draft("Forbid network calls in the rules", rule("CLAUDE.md", "network"), &[1, 2], 5)
    };
    script(fakes, "first", vec![proposal]);
    let mut engine = engine_at(fakes, T0);
    let retro = run_now(&mut engine);
    engine.dispatch(Command::ApproveProposal { retro, number: 1 }).unwrap();
    let p = &engine.state().retros[&retro].proposals[0];
    assert_eq!(p.baseline, Some(2.0), "two gate blocks in the 14 days before acceptance");
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("change", &["Edited CLAUDE.md"], 0.1, 3));
    engine.dispatch(Command::ShipApprovedProposals { retro, repo: REPO.into() }).unwrap();
    let ticket = engine.state().retros[&retro].proposals[0].change.unwrap();
    let review = through_the_gates(&mut engine, ticket);
    engine.dispatch(Command::MergePullRequest { card: review, repo: REPO.into() }).unwrap();
    (retro, ticket)
}

fn gate_blocks_after_merge(fakes: &Fakes, cards: &[u64]) {
    let mut state = fakes.store.saved.lock().unwrap();
    for (i, card) in cards.iter().enumerate() {
        state
            .timelines
            .entry(*card)
            .or_default()
            .push(entry(T0 + DAY + i as u64, TimelineKind::GateBlocked, "Blocked at Outward action: curl https://example.com"));
    }
}

#[test]
fn the_next_retro_marks_an_accepted_change_kept_when_the_metric_improved() {
    let fakes = Fakes::new();
    let (first, _) = accepted_and_shipped(&fakes);
    gate_blocks_after_merge(&fakes, &[1]); // one block in the fortnight after, against two before
    script(&fakes, "second", vec![]);
    let mut engine = engine_at(&fakes, T0 + PERIOD_SECS);

    let second = run_now(&mut engine);

    let p = &engine.state().retros[&first].proposals[0];
    assert_eq!(p.verdict, Some(Verdict::Kept));
    let m = p.measured.as_ref().unwrap();
    assert_eq!((m.before, m.after), (2.0, 1.0));
    let re = &engine.state().retros[&second].remeasured;
    assert_eq!(re.len(), 1);
    assert_eq!(re[0].verdict, Verdict::Kept);
    assert!(engine.state().retros[&second].proposals.is_empty(), "no revert is proposed for a change that helped");
}

#[test]
fn the_next_retro_proposes_reverting_a_change_that_did_not_help_and_never_judges_it_twice() {
    let fakes = Fakes::new();
    let (first, ticket) = accepted_and_shipped(&fakes);
    gate_blocks_after_merge(&fakes, &[1, 2, 3]); // three blocks after, against two before
    script(&fakes, "second", vec![]);
    let mut engine = engine_at(&fakes, T0 + PERIOD_SECS);

    let second = run_now(&mut engine);

    assert_eq!(engine.state().retros[&first].proposals[0].verdict, Some(Verdict::RevertProposed));
    let revert = &engine.state().retros[&second].proposals;
    assert_eq!(revert.len(), 1);
    assert!(revert[0].summary.starts_with("Revert:"));
    assert_eq!(revert[0].revert_of.map(|r| (r.retro, r.number)), Some((first, 1)));
    assert!(revert[0].evidence.contains(&ticket), "the change's own card is evidence");
    assert!(revert[0].evidence.len() >= 2);
    assert_eq!(revert[0].target, rule("CLAUDE.md", "network"));

    // It is an ordinary proposal: the founder can reject it, and it is not judged again.
    script(&fakes, "third", vec![]);
    let mut later = engine_at(&fakes, T0 + 2 * PERIOD_SECS);
    let third = run_now(&mut later);
    assert!(later.state().retros[&third].remeasured.is_empty());
    assert!(later.state().retros[&third].proposals.is_empty());
}

#[test]
fn a_change_that_has_not_shipped_yet_is_not_judged() {
    let fakes = Fakes::new();
    seeded(&fakes);
    let proposal = ProposalDraft {
        metric: Some(Metric { kind: MetricKind::GateBlocks, contains: None }),
        ..draft("Forbid network calls", rule("CLAUDE.md", "network"), &[1, 2], 5)
    };
    script(&fakes, "first", vec![proposal]);
    let mut engine = engine_at(&fakes, T0);
    let retro = run_now(&mut engine);
    engine.dispatch(Command::ApproveProposal { retro, number: 1 }).unwrap();
    script(&fakes, "second", vec![]);
    let mut later = engine_at(&fakes, T0 + PERIOD_SECS);
    let second = run_now(&mut later);
    assert_eq!(later.state().retros[&retro].proposals[0].verdict, None);
    assert!(later.state().retros[&second].remeasured.is_empty());
}

#[test]
fn a_failed_retro_run_leaves_a_failed_card_and_the_clock_moves_on() {
    let fakes = Fakes::new();
    seeded(&fakes);
    fakes.agent.break_canary();
    let mut engine = engine_at(&fakes, T0);

    engine.dispatch(Command::RunRetroNow { repo: REPO.into() }).unwrap();

    let retro = retro_card(&engine);
    assert_eq!(engine.state().cards.iter().find(|c| c.id == retro).unwrap().status, Status::Failed);
    assert!(!engine.retro_due(), "a failed Retro does not make every tick start another");
}

#[test]
fn the_retro_block_is_parsed_from_the_agent_text_like_the_plan() {
    let text = "Here is the Retro.\n```factory-retro\n{\"report\": \"short\", \"proposals\": [{\"summary\": \"s\", \
\"target\": {\"type\": \"check\", \"name\": \"lint\"}, \"evidence\": [1, 2], \"severity\": 4, \
\"metric\": {\"kind\": \"gate_blocks\"}}]}\n```\n";
    let draft = parse_retro(text).expect("a Retro block");
    assert_eq!(draft.report, "short");
    assert_eq!(draft.proposals[0].target, ProposalTarget::Check { name: "lint".into() });
    assert_eq!(draft.proposals[0].evidence, [1, 2]);
    assert_eq!(draft.proposals[0].metric, Some(Metric { kind: MetricKind::GateBlocks, contains: None }));
    assert!(!draft.proposals[0].severe);
    assert!(parse_retro("no block here").is_none());
    assert!(parse_retro("```factory-retro\nnot json\n```").is_none());
}

#[test]
fn a_rejected_proposal_can_be_taken_back() {
    let fakes = Fakes::new();
    seeded(&fakes);
    script(&fakes, "r", vec![draft("Drop the lint Check", ProposalTarget::Check { name: "lint".into() }, &[1, 4], 2)]);
    let mut engine = engine_at(&fakes, T0);
    let retro = run_now(&mut engine);
    engine.dispatch(Command::RejectProposal { retro, number: 1 }).unwrap();

    engine.dispatch(Command::ReopenProposal { retro, number: 1 }).unwrap();

    assert_eq!(engine.state().retros[&retro].proposals[0].state, ProposalState::Proposed);
    assert!(engine.state().rejected_proposals.is_empty());
    assert!(engine.morning_review().needs_you.iter().any(|c| c.id == retro), "it waits for you again");
    assert!(engine.dispatch(Command::ReopenProposal { retro, number: 1 }).is_err(), "nothing to take back");
}

#[test]
fn a_proposal_about_a_skill_must_name_a_skill_in_the_project() {
    let fakes = Fakes::new();
    seeded(&fakes);
    fakes.repo.put(".claude/skills/review/SKILL.md", "---\nname: review\ndescription: d\n---\nRead the diff.\n");
    script(&fakes, "r", vec![]);
    let mut engine = engine_at(&fakes, T0);
    let retro = run_now(&mut engine);

    let target = |name: &str| ProposalTarget::Skill { name: name.into() };
    let ghost = draft("Tighten the ghost skill", target("ghost"), &[1, 2], 3);
    let err = engine.dispatch(Command::AddProposal { retro, proposal: ghost }).unwrap_err().to_string();
    assert!(err.contains("ghost") && err.contains("no skill"), "{err}");

    let real = draft("Tighten the review skill", target("review"), &[1, 2], 3);
    engine.dispatch(Command::AddProposal { retro, proposal: real }).unwrap();
    assert_eq!(summaries(&engine, retro), ["Tighten the review skill"]);
}

const OWN_RETRO: &str = "---\nmodel: retro-model\n---\nLOOK ONLY AT REWORKS, THEN RANK.\n";

#[test]
fn the_retro_reads_what_it_looks_for_from_the_project_and_the_evidence_rules_stay_the_boards() {
    let fakes = Fakes::new();
    seeded(&fakes);
    fakes.repo.put(".claude/rubrics/retro.md", OWN_RETRO);
    script(&fakes, "ok", vec![]);
    let mut engine = engine_at(&fakes, T0);

    run_now(&mut engine);

    let request = fakes.agent.requests.lock().unwrap().last().unwrap().clone();
    assert!(request.prompt.contains("LOOK ONLY AT REWORKS, THEN RANK."), "{}", request.prompt);
    assert!(!request.prompt.contains("quotes numbers from the digest"), "the shipped text is not used");
    for rule in ["at most 5 proposals", "at least two card numbers", "A proposal without linked evidence is refused", "Do not repeat a proposal the founder already rejected"] {
        assert!(request.prompt.replace('\n', " ").to_lowercase().contains(&rule.to_lowercase()), "missing {rule}: {}", request.prompt);
    }
    assert_eq!(request.model.as_deref(), Some("retro-model"));
}

#[test]
fn a_retro_file_the_board_cannot_use_stops_the_retro_before_a_card_is_made() {
    let fakes = Fakes::new();
    seeded(&fakes);
    fakes.repo.put(".claude/rubrics/retro.md", "---\ncolour: red\n---\nLook.\n");
    let mut engine = engine_at(&fakes, T0);
    let before = engine.state().cards.len();

    let refused = engine.dispatch(Command::RunRetroNow { repo: REPO.into() }).unwrap_err().to_string();

    assert!(refused.contains("\"colour\"") && refused.contains("Fix:"), "{refused}");
    assert_eq!(engine.state().cards.len(), before);
}
