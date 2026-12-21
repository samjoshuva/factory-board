# factory-board-engine

All board behaviour lives here. The Tauri shell and the React UI are thin clients.

## Interface

```rust
let mut engine = Engine::new(ports)?;           // loads state from the Store
let events: Vec<Event> = engine.dispatch(cmd)?;  // command in, events out; state persisted
let state: &BoardState = engine.state();         // current board
```

- `Command` (serde-tagged enum): everything a client can ask for. Add a variant per behaviour.
- `Event`: what happened. The shell forwards them to the UI.
- `BoardState`: the whole board, serialisable.
- `dispatch` is atomic: on error nothing changes and nothing is saved.

## Factories (`factories.rs`, `docs/adr/0016`)

`Factories::new(ports, factory_store)` sits above `Engine`: `list()`, `open_id()`, `engine()` / `engine_mut()` (the open Factory's engine) and `dispatch(FactoryCommand) -> Vec<FactoryEvent>` (`OpenFactory`, `Board(Command)`). Each Factory has its own `Engine` and board, saved through the `FactoryStore` port (index of Factories, one board each). A board saved before Factories (`load_legacy`) is read once: it becomes the first Factory with one Codebase named after its folder, and the old file is never written. Proof folders: the first Factory keeps the shared one; every later Factory gets its own through `FactoryStore::proof`, because Card numbers start again in each. Tests: `tests/factories.rs`.

### Several Factories and background sync (`tests/factory_switching.rs`)

`OpenFactory` swaps in the other Factory's `Engine` and board; nothing is shared, and `FactoryIndex.open` is saved, so a restart opens the Factory that was open. **Decision: Factories that are not open do not sync, run Workers or wake the Orchestrator.** The shell holds one engine and its jobs, sync pass and wakes all finish into whichever engine is open, so running a second one in the background would mean one engine per Factory in the shell, and a pull or job could finish into the wrong board. Built in the shell (`factory_open` in `commands/factories.rs`): the switch is refused while a job or a sync pass is running (`jobs::working()`, `sync::pass_running()`), the sidebar's sync snapshot is replaced from the newly open board, and a sync pass and `settle` run at once so a Factory that was away catches up without waiting the minute. The cost is that issues filed while a Factory is closed appear when it is next opened.

### New-factory flow (`factories/new_factory.rs`, `tests/new_factory.rs`)

The draft of a Factory being made lives in `FactoryIndex.draft` (so a reload finds it) and `Factories::dispatch` takes `StartDraft`, `GoToStep`, `SetDraftHome`, `SetDraftFactory`, `SetDraftCodebases`, `ChooseDraftTemplate`, `ChooseDraftSource`, `ReviewDraft`, `CreateFactory` and `DiscardDraft`. Only `CreateFactory` writes. Reads: `draft_view()` (the files in full and the commands, read by the board from the drafted files, the steps done, what stops Create) and `first_visit()` (nothing set up: the app opens the flow). `ReviewDraft` notes what each file holds on disk; any change to the draft clears the review; `CreateFactory` is refused when a reviewed file changed on disk, when the files to write are no longer the reviewed ones, or when the home already holds a Factory file. It writes the Codebase files and skills first and `.factory/factory.toml` last, makes a new `Engine` on its own board, connects the first Codebase, and approves the commands that were shown. An empty Factory that stood in for a first visit is replaced. Local path only so far: start from scratch, a home on this machine, a Template, no Source. **Link a home** (`DraftStart::Link { folder }`, `tests/new_factory_link.rs`): `StartDraft` reads the home's `.factory/factory.toml` into the draft (name, description, Codebases, Source; `blueprint_in_home` when `.factory/blueprint.toml` is there); a home with none is refused in words. The file's Codebase folders came from another machine, so the Factory step is not done (`codebases_confirmed`) until `SetDraftCodebases` gives each a folder that exists here (`DraftView.absent_folders` lists the missing ones). The home cannot be changed, the "already holds a Factory" check is skipped, and the Factory file and Blueprints file the home has are never rewritten (a Template is only needed when it has no Blueprints file); the review still reads the home's Blueprint for its commands.

**GitHub home** (`tests/new_factory_github_home.rs`): `DraftHome` is `Local`, `ExistingRepo { repo, folder }` or `NewRepo { folder, private }`; the Factory always runs from `folder` on this machine. `Factories::home_repo_choices` lists repos marked usable or not with the reason (archived, read-only), and signed out fails with `NOT_SIGNED_IN`. `SetDraftHome` and `ReviewDraft` only read GitHub; the `DraftView` has `new_repo_name` and `home_effect`. `CreateFactory` makes a new repo first (`GitHub::create_repo`; a refusal writes nothing), writes the files, then publishes the home folder's files: `publish_first_commit` for a new repo, `open_files_pull_request` (branch `factory/<name>` off the default branch, never pushed itself) for an existing one. A publish failure does not undo the Factory: `FactoryEvent::HomePublishFailed` and `FactorySummary.home_repo.problem` say why. Success is `HomePublished` and `home_repo`.

**Setup in words across every Codebase** (`factories/draft_words.rs`, `setup/factory.rs`, `tests/new_factory_setup.rs`): `DraftFactorySetup { words }` (blocking; the shell uses `Factories::start_draft_setup` / `FactorySetupJob::execute` / `finish_draft_setup`, so nothing is held while the agent works, and `stop_setup` stops it) drafts the Blueprint from words, the draft kept in `FactoryDraft.setup` (a `SetupDraft`; a Template and words are alternatives, choosing one drops the other, and changing the home or the Codebases drops a draft read from the old ones). The agent reads every Codebase read-only (a throwaway checkout of each Git Codebase's base branch, the folder itself without Git; `GatePolicy.read_also` lets the read guard allow the extra folders) and answers with `.factory/blueprint.toml`, `.factory/orchestrator/<blueprint>.md`, `codebase/<name>/project.toml` and `.claude/skills/...`. Inside, the draft uses the paths a Project's Setup uses, so the same checks and the one retry apply; `FactoryDisk` reads them from `.factory/` (old places as fallback). A Codebase file that exists is dropped from the first draft and may be drafted again only once the person has asked for a change (shown against what is on disk); each Git Codebase without one starts with a drafted file; skills are copied into each Codebase that lacks them. Review reads files and commands from the drafted files, as for a Template. A skill that exists in only one Codebase is not copied to the others (not done).

`FactoryCommand::AddCodebase` adds a Codebase to the open Factory (refused when its folder is one already), saves the index and tells the board with `Command::SetCodebases` (`BoardState.codebases`; `Factories` also does this on load and on `OpenFactory`). Each Card is built in one Codebase (`codebases.rs`): `BoardState.card_codebase` (card to folder) says which, the first Codebase when a Card has none, and `Command::SetCardCodebase` changes it until the Card has a run (refused after). With fewer than two Codebases nothing changes: the folder a command names is used. With several, the engine puts the Card's folder in place of `repo` in every command that names a Card and a folder (`in_cards_codebase`, in `dispatch_with`) and at the top of each `prepare_*` (`card_folder`), so the worktree and its guard (`workspace`), `card_config` (Checks, Services, Proof), planning, proving and the pull request all come from that folder. Readiness is kept per folder (`readiness` is the latest try, `readiness_others` the rest), so `TryProject { repo }` once per Codebase and a failing one holds only the Cards whose folder it is. Reads: `Engine::card_codebase`, `CardPage.codebase`, `Kanban.codebases` (names, empty unless there are several). Tests: `tests/codebases.rs`. The plan names the Codebase (`plan_codebase.rs`): with two or more Codebases the planning prompt lists each one's folder and `owns`, `PlanDraft.codebase` / `codebase_reason` come back, and `BoardState.plan_codebase` keeps them (`CardPage.plan_codebase`) until `ApprovePlan` copies the folder to `card_codebase`. `SetCardCodebase` before approval changes what the plan shows; a Codebase a person set before planning is not overruled. A draft with no Codebase, or a name that is none, is undecided: the Orchestrator asks the founder a Question, the Card stays `NeedsYou`, and `ApprovePlan` is refused until a pick or an answer naming one Codebase (a whole word). A split plan and a one-Codebase Factory skip it. Tests: `tests/plan_codebase.rs`.

**The Factory file** (`factory_file.rs`): `.factory/factory.toml` in the Factory's home (`SetFactoryHome`, else the first Codebase's folder) holds name, description, `default_blueprint`, `[[codebase]]` (name, folder, repo, owns), `[source]` and `[orchestrator]` (ready label, build as written, open draft pull request, routine by rules). `SaveFactoryFile` writes it and takes name, description and Codebases from it; `Factories::factory_file()` reads it, and a bad file is an error naming the line and the fix. The Orchestrator reads its permissions from the `[orchestrator]` section (`orchestrator_permissions`); with no Factory file, or none of that section, the Codebase file's `[autopilot]` still decides, and a Factory file that cannot be read gives the Orchestrator no permissions. Blueprints are `.factory/blueprint.toml` and Orchestrator instructions `.factory/orchestrator/<blueprint>.md`; the old `blueprint.toml` and `.claude/orchestrator/` are still read (`.factory/` wins), and a change is written where the file already is, or to `.factory/` once the Factory has a file of its own. All three are rule paths (`gates::RULE_FILES`, `RULE_DIRS`). Tests: `tests/factories.rs`, `tests/factory_permissions.rs`, `tests/factory_files_in_dot_factory.rs`.

## Adapters (`ports.rs`)

`AgentRunner`, `Worktrees`, `CardFolders`, `GitHub`, `GitHubAuth`, `TokenStore`, `Store`, `Clock`, `ProofFolder`, `RepoFiles` are traits, injected
through `Ports`. `fakes` has an in-memory version of each (`Fakes::new().ports(now)`); fakes are
scriptable (for example `FakeAgentRunner.scripted`). Traits are synchronous. The agent runner is
streaming through a callback: `run(request, sink)` calls the sink per message and the sink answers
carry on or stop.

## Morning review

`engine.morning_review()` derives the queue from the board: Needs you, Failed, Running (by
status, any phase), then Inbox ideas (idle in Inbox) and Ready (cards waiting at the start of an agent phase). Blocked and
other idle cards are not queued. The shell's store is a JSON file in the app data dir; the
GitHub adapter is `GhCli` (`src-tauri/src/gh_cli.rs`), which uses the `gh` login; before a repo is
connected, new Ideas get local numbers from `LocalIssues`.

## Card numbers (`origin.rs`)

`CardId` is the board's own key and says nothing about a card. `Card.origin` holds where it came from (`github`, `dpaperwork` or `board`), the Source's key, the number people see (`#12`, `ACME-12`, `L-3`) and its page there. Branches and worktrees use that number (`factory/card-ACME-12`), as do refusals and timeline text (`BoardState::name_cards`); agents and tools keep the id. A board saved before origins gets them on load; `legacy_origin` is the one place that reads an id's range.

## GitHub sync

`ConnectRepo` checks the `gh` login and saves the repo; `Sync` is one pull. It sends an ETag
so an unchanged repo is a 304, imports issues labelled `inbox` as Ideas (label removed through
the outbox), and merges per field: GitHub wins open or closed (a card whose issue is closed moves to Done, and back to Inbox if it is reopened; a running card moves once its run ends). The same holds the other way: `commit` queues a close when a card reaches Done on the board and a reopen when it leaves (not for local cards), and a write not yet sent outranks what GitHub still says. Labels follow GitHub, so one removed there leaves the card; board additions not yet sent stay. A body
changed on both sides keeps the board's text, holds GitHub's in `body_conflict` and emits
`BodyConflictFlagged` until `ResolveBodyConflict`. Writes in `github.outbox` go out serially,
oldest first; a failure stops the run and leaves the rest queued (`Synced.error`). The shell
pulls every minute, in three steps so the engine is not held while GitHub answers: `prepare_sync`,
`PreparedSync::execute`, `finish_sync` (a list overtaken by a board change is read again; queued
writes are still sent under the lock). Tests: `tests/github_sync.rs` with `FakeGitHub`.

### Sync status, import filter, local cards (`sync.rs`)

Every `Sync` leaves a `SyncStatus` in `BoardState.github.sync_status` (`last_attempt_at`, `last_success_at`, `last_result` = `unchanged` | `imported(n)` | `error(message)`, `issues_seen`, `imported_total`, `updated` (cards the pull changed), `pending_writes`), read with `Engine::sync_status()`. A 304 is `unchanged`; a failed pull returns `Err` but still saves the error (other state untouched); writes that could not be sent make the result an error while the pull's changes stay. `SetImportFilter { filter }` stores `ImportFilter { mode: Inbox | Labels(..) | AllOpen, include_closed }` and clears the ETag so the next pull starts over. `Inbox` is the original rule (label polled, removed through the outbox); `Labels` and `AllOpen` change nothing on GitHub. Closed issues import as Shipped only with `include_closed` (an `inbox` one without it keeps the old Inbox behaviour). Cards already on the board are never duplicated or removed by a filter change. The same read carries pull requests (`IssueList::Modified.pulls`): `follow_pull_requests` moves the Review card and its Tickets in review to Done when one was merged on GitHub (their issues are closed, as after a merge on the board), asks the founder when it was closed unmerged, and puts it back when reopened. `prepare_fresh_sync` (Sync now) reads everything instead of sending the ETag; `overtaken` lets a client read again without holding the engine. `CheckWaits` also notes a project file that cannot be read (`orchestrator.unreadable`), which shows as the Orchestrator's stopped reason. `Engine::repo_labels()` (open-issue counts) and `Engine::import_preview(&filter)` read the last full pull, no network.

Cards captured before a repo is connected get ids from `LOCAL_ID_BASE` (10^12) up, listed in `github.local_cards`; they are never matched with an issue number and never created on GitHub. A board saved before this rule (an Idea with no issue mirror) is moved into that space on the first full pull, remapping its timeline, criteria, plan, gates, runs, proving, carries, ready order and ledger. Tests: `tests/sync_status.rs`; `FakeGitHub::local_issue_numbers(true)` makes the fake behave like the real adapter before connecting.

## Where work comes from (`source.rs`, `writeback.rs`)

The Source is where cards come from and hear back: GitHub issues, one dpaperwork Project's Tasks, or nothing. The code host (branches, pull requests) is chosen apart from it (`docs/adr/0014`). People sign in with `sign_in::SourceSignInService` (port `SourceSignIn`, `FakeSourceSignIn`; real adapter `src-tauri/src/dpaperwork_sign_in.rs`): the Device Flow of RFC 8628, like Sign in with GitHub. `start` asks the host for a code, the person lets Factory in on dpaperwork's page, `poll` returns the workspace's address, and the token goes straight into `Secrets` under `source:{address}`; it is in no value the service returns. A reply naming an address that is not under the host asked is refused. `ConnectTasks` (and the draft's `ConnectDraftDpaperwork`) checks the address (https, or a local host) and reads the Projects with the token given, or, when it is empty, the one signing in saved; choosing another Source removes it. The token is only ever sent to that address. Tests: `tests/source_sign_in.rs`.

What a Source can do is in `Capabilities`, and the board asks that, not the Source's name. For one that has them:

- Status is written when a card changes stage (`Blueprint`, a phase or a phase override can set `task_status`, or `off`). A person's later change wins and is not written over; a Task moved back to backlog puts its card in Later.
- The result is posted once when a card is done. Local paths and anything shaped like a key or token are stripped; a criterion approved without proof says so.
- A thought captured on the board, or a split, is queued as a new Task or subtask and made on the next sync. A same name is asked about, never doubled.
- A card whose Task is gone, or no longer matches, waits for `AnswerLapse`. Nothing is removed by itself.

Task titles and text reach agents inside a marked block, as information and not instructions.

The real adapter is `src-tauri/src/dpaperwork.rs` (MCP over HTTP, no redirects followed, timeouts, errors without the token); tests use `fakes::FakeSource`.

## Sign in with GitHub (OAuth Device Flow)

Ports `GitHubAuth` (`request_device_code`, `poll_token`, `refresh_token`, `user_login`) and `TokenStore`
(`get`, `set`, `clear`), with `FakeGitHubAuth` (scripted polls) and `InMemoryTokenStore` in
`fakes`. The behaviour is in `auth.rs`; `Engine::github_auth()` hands out the shared service so
the shell can poll without holding the engine. Commands: `StartGithubLogin` (code and
verification URL, scope `repo`), `PollGithubLogin` (`LoginPoll`: `pending`, `slow_down` with the
new interval, `signed_in` with the login, `denied`, `expired`, each with a plain message),
`CancelGithubLogin`, `SignOutGithub`, `SetGithubClientId`. Query: `github_auth_status()` (signed
in via `oauth`, via `gh_cli`, or `signed_out`; OAuth wins). The client id comes from
`Ports.env_client_id` (the shell reads `FACTORY_BOARD_GITHUB_CLIENT_ID`) or the saved setting;
empty counts as unset and `StartGithubLogin` then fails with `auth::NO_CLIENT_ID`.

The token is never in `BoardState`, an event, a timeline or an error: on approval it goes
straight from `poll_token` to the `TokenStore`, and only the login comes back. The real `GhCli`
passes it as `GH_TOKEN` in the child environment of every `gh` and `git push` it runs; with no
token it uses the `gh` login. The agent's environment strips `BOARD_GH_ENV` and never receives
it.

An expiring token carries `expires_at`, a refresh token and the issuing client id. The shell wraps
its store in `auth::RefreshingTokenStore`, which renews the token on read from five minutes before
expiry. A refused refresh token clears the sign-in; an unreachable GitHub keeps it for the next
read. Tests: `tests/oauth.rs`.

## Choosing a repo

`GitHub::list_repos(query)` (read-only) returns `RepoSummary` (`full_name`, `description`,
`private`, `default_branch`, `updated_at`, `permission` admin/push/pull, `archived`).
`Engine::list_repos(query)` is the command-less accessor the picker reads: it wraps each repo in
a `RepoChoice` with `connectable` and a plain `reason` (read-only access or archived), and fails
with `NOT_SIGNED_IN` or GitHub's own plain message (a rate limit). `ports::filter_repos`
(case-insensitive on name and description) is shared by the real adapter and `FakeGitHub`
(`set_repos`, `fail_repo_listing`). The real adapter reads `user/repos` (owner, collaborator and
organization member, sorted by push) up to three pages and filters client-side. Tests:
`tests/repos.rs`. Local clone search, the folder picker and `clone` are shell concerns
(`src-tauri/src/{local_repos,clone}.rs`) with no engine behaviour.

## Tickets, Specs and dependencies

`TakeOn` turns an Idea into a Ticket with no criteria asked for, routed as below. A finished build whose Blueprint has no
checks and whose next phase is an approval moves there by itself, even with no declared path; nothing is approved by it.
The done check (`done_check.rs`): a clean run in a phase with `done_when`, in a Blueprint with no checks phase, sets
`RunRecord.check_due` and holds the card there; `prepare_done_check` / `finish_done_check` run a read-only agent that
answers in a ```` ```factory-done ```` block. `NotDone` leaves feedback for `prepare_rebuild` (limit: `limits.retries`);
`NeedsYou`, or the limit, asks the founder (`Asker::Check`), withdrawing any other open question on the card so
it holds one. The check is told the founder's earlier answers. Tests: `tests/done_check.rs`.
`PromoteToTicket` needs at least one non-empty criterion and writes them as a numbered list
under "Acceptance criteria" in the issue body (Idea to Ticket, Inbox to Planning).
`AddSubIssue` and `AddBlockedBy` queue outbox writes; both GitHub endpoints take the other
issue's database id, which the mirror learns on each pull (`IssueMirror.database_id`). Pulls
read parent and blockers back (local edges still in the outbox are kept). A parent of cards
is a Spec (`CardKind::Spec`): it stays out of the Morning review and `engine.specs()` gives
its shipped-of-total rollup (child closed or in Shipped). An idle card with an open blocker is
Blocked; it returns to Idle once every blocker is closed. Tests: `tests/tickets.rs`.

### Spec runs (`spec_run.rs`, `docs/adr/0015`)

`StartSpec` refuses a circle of blockers, makes the Spec's branch off the base and takes the children in (a child's own
label picks its Blueprint, else the parent's). `card_config` gives a child the Spec's branch as its base, so it starts
from and is compared with what has landed. Every save runs `follow_specs`: new children join, removed ones leave, a
child that finished its working phases is merged in (**landed**, which meets sibling blockers), and a conflict puts it
back to work. With every child landed or left out, the parent becomes a card of its own, goes through the checks and one
approval, and carries the children (`group_of`), so merging finishes them and then it. A failed check there returns the
last child landed; `SendSpecBack` returns the ones named. A parent with a child never built stays open, saying which.
`prepare_spec_work` gives the shell what is ready (`RunSpecs` runs it in tests); with the Orchestrator on, it directs the
children itself. Children with no order between them run side by side: `prepare_spec_work` starts them while fewer cards are running on the whole board than the Project's `limits.concurrency` (the limit is shared by every running Spec and every other card; one at a time in a Card's own folder). Landing is one merge at a time inside the engine; a merge conflict returns the child with the conflict and spends no Proving retry, and a failure of the whole's checks goes to the child that landed last. Without Git the children share the Spec's one folder, one at a time whatever the limit; each run that changes it keeps a version named for the child (`After <ref>: <title>`), restorable from any of them, and a save to a folder is of the whole (a child is refused) and finishes the children with it. In a local Git project the one approval merges the Spec's branch into the base branch and pushes nothing. `PauseSpec` pauses the whole run or one child (`SpecRun.paused`, `paused_children`): no plan, build or proving is prepared for what is paused, by the board or the Orchestrator; running work carries on. `engine.specs()` gives each Spec `order` (blockers first, the Source's order otherwise) with a `ChildStage` per child (`waiting` with `waits_for`, `ready`, `running`, `needs_you`, `failed`, `paused`, `landed`, `left_out` with `why`, `done`) for the Spec page. `review_children = true` in a Blueprint keeps each child's own review and delivery. Without Git the
children share the Spec's folder, one at a time. Tests: `tests/spec_run.rs`.

## Blueprint file

`blueprint.rs` reads and checks `blueprint.toml`: named blueprints, picked by label, whose phases use step
types (`agent`, `checks`, `approval`, `deliver`; the person's task and the wait are not built yet). `default_blueprint.toml` is the software blueprint the board
ships with. `blueprint::parse` returns every problem found.
A blueprint may set `base = "software"` instead of `phases`, plus `[blueprints.bugs.override.<Phase>]` tables that
change single settings of a base phase. `parse` resolves bases before checking (a missing base, a loop or an
override for an unknown phase is refused), so every other reader sees full phases and the safety floor covers the
result. `blueprint_outline` reports `base` and each phase's `changed` settings.

A run reads the repo's `blueprint.toml` (the default when there is none; `engine.project_blueprints(repo)`), picks the
blueprint by the card's labels, and takes from it the plan and build skill and prompt and the checks retry limit; what
it leaves out comes from `factory.toml`. Phases are found by Step type, never by name (`Blueprint::plan_phase`,
`build_phase`, `checks_phase`), so a Blueprint may name them as it likes. The phase list is the Blueprint's own (any names, number and order);
`blueprint::not_runnable` refuses only what the board cannot do yet, and the run does not start. A card whose labels two blueprints
claim is refused too, never decided by name order.

The app shows `blueprint_problem(repo)` before a run needs the file, and edits it through `blueprint_source`,
`blueprint_text_problems` and `SaveBlueprint`, which writes only a file the board can run.

A diff that changes `factory.toml`, `blueprint.toml` (`gates::RULE_FILES`) or anything under a skill folder (`gates::RULE_DIRS`, `.claude/skills/` and `.claude/orchestrator/`) is a gated path (`Gate::RuleChange`),
so the founder approves it before the merge, a save to a folder or the delivery commands (`ApproveMergeGate` on a card without a pull request approves that card's own paths; folder runs have no diff, so no paths there); no project file can turn this off. The guard also refuses a run's writes to `.claude/` (skills included) with or without Git; the founder's own edits in the app go through `SaveSkill` and need no approval. Design: `docs/adr/0002-workflow-is-a-data-file.md`. Tests: `tests/blueprint_file.rs`.

## Phases and placements (`placement.rs`)

The only phase names the engine knows are `Inbox` and `Done`. Every other rule goes by step type and position;
a grep for a team-chosen name in behaviour code finds nothing. The one place the old fixed words live is the
migration of a board saved before part 1 (`placement::legacy_phase`: `planning`, `ready`, `building`, `proving`, `review`,
`shipped`, found in the Blueprint by step type). Activity (`activity.rs`) and the Retro digest (`retro.rs`) key time
per phase by the card's own phase names, so a team's names appear as they wrote them; `avg_inbox_to_shipped_secs`
means Inbox to Done. Tests: `tests/activity.rs` (`activity_follows_a_teams_own_phase_names`), `tests/placement.rs`.

Routes between phases are paths (`blueprint::Path`, `PathKind::Next` and `PathKind::Fail`, to `PathTo::Phase(index)` or `PathTo::Done`, with `when`): `Blueprint::paths_from(at)` gives them, and `placement.rs` (`path_dests`, `next_dest`, `back_dest`), holds and agent moves read only that list. A file declares them with a phase's `paths = [{ to, when }]` (agent, checks, task or wait; a checks phase's apply after a pass) and an approval's `approved` and `changes` (`Next` and `Fail`); absent, they are derived as before, except that only a checks or approval phase gets an implicit `Fail` path. `Done` written in `paths` or `inbox` is `PathTo::Finished`: the card ends with nothing delivered, no delivery rule applies, and an agent may take it unless the card has an open pull request (`may_finish`); naming the delivery phase, or `approved = "Done"`, is `PathTo::Done`, the delivery. A move that brings a card back into a build phase, by anyone, sets `RunRecord.rework`. Several `Next` paths keep file order; conditions are not evaluated by the engine. `has_choice` is true for several `Next` paths, or a condition on the only one; then `next_dest` is none and the board never picks. `leave_finished_phase` runs when a phase's work is done (a clean run, an approved plan, a passing Proving run or an override that passes it): a single unconditional declared destination is followed where an agent may (a build leaves for its checks through `prepare_follow_up`); with a choice the Orchestrator is woken to call `take_path`, or, when it is off or the phase asks for a person, the Card is Needs you until the founder moves it. A person's task or a wait with a choice is left by moving the Card. `SendToReview` takes the path that enters an approval (`review_dest`). Tests: `tests/orchestrator_paths.rs`. `path_problems` reports missing destinations, a condition missing before the last path, unreachable phases and phases with no way to Done; `delivery_problems` (part of `not_runnable`, so also `holds_floor`) refuses a route to delivery without an approval after the last agent phase, or, when the Blueprint declares a path and has checks, without the checks. `BoardState.unchecked` holds the cards an agent has worked on since the checks last passed (`note_agent_work`, and `note_agent_run` when a run starts (and again when it finishes) wherever the card sits, or a folder version is restored; `hold_to_version` when a card takes on a version whose phases, order, checks or paths differ, or the current one again from the Inbox; cleared by a passing Proving run or an override that passes it). That marks earlier Proving runs `superseded`: an override of one no longer counts and `run_proving` may run again. Each such change bumps `work_changes`, and `finish_proving` discards a pass that saw it move. The Orchestrator does not send a pull request for an unchecked card (`not_checked_any`), and `prepare_run` refuses a card whose pull request is being sent (`Engine::sending_pr`). `unchecked_refusal` keeps the founder (`MoveCard`, `SendToReview`) out of the approval before delivery for them, and `not_checked_refusal` refuses the delivery itself from any approval (move, merge, save to a folder). In a Blueprint that declares paths, a move is back when the Card has already been in the phase (its timeline). Design: `docs/adr/0011-a-phase-declares-its-paths.md`. Tests: `tests/blueprint_paths.rs`, `tests/blueprint_file.rs`.

A Card may come back to a phase only so often. A return is a move, by anyone but the founder, into a phase the Card has been in that the file writes no later than the one it leaves (a failed check's route, a path back); going on again through later phases is not, and every loop has at least one return. The limit is the entered phase's `max_returns` (1 to 10), else `[limits] retries`; on a failure route with no `max_returns`, the checks phase's `on_fail.retries` still applies. `BoardState.return_counts` keeps the count per Card and phase (Proving passing does not clear it). At the limit the move is not made and the Card is Needs you with the reason. The founder moving the Card (`MoveCard`, `SendToReview`, `RequestChanges`, `ApprovePlan`, `UseCurrentBlueprint`, or running Proving again on a stopped Card) starts the count over; a wait ended by its file appearing does not. Tests: `tests/return_limit.rs`.

The Inbox has destinations too: `inbox = [{ to, when }]` under the Blueprint (`Blueprint::inbox_paths`; none means the first phase; a base's is taken unless the Blueprint lists its own). `delivery_problems` and the reachability check start from every one of them. `next_paths` of an Inbox card is that list, so `take_path` routes it, but only for a Ticket in a Blueprint that declares `inbox`, never an Idea. A Card that has just become a Ticket (promoted or split) follows a single unconditional destination (`enter_from_inbox`); with a choice it stays for the Orchestrator, else Needs you. Leaving the Inbox past the plan phase records the Ticket's criteria as standing for a plan (`stand_as_written`). Such a plan names no Proof yet (nor does one the Orchestrator builds as written): when the build starts it takes `[proof.behaviour]` for every criterion if the project has that recipe, else none, and the agent is told a failing-first test is needed. The founder's own `ApproveAsWritten` keeps the Proof kinds they pick. `entry_need` is what stops it instead: a plan proposed or sent back, no plan and no criteria, or checks with nothing built; `take_path` then asks the founder a question and the Card stays. `draft_plan` and an as-written `start_worker` are refused while the choice is open. The founder may move the Card anywhere, as before. Tests: `tests/inbox_routing.rs`.

The state diagram (`diagram.rs`) is those paths made ready to draw: `Diagram { nodes, paths }` with Inbox, the phases and Done, on `BlueprintSummary`, `TemplateSummary` and `BlueprintImportPreview`. It holds every path, each with `back` (a `Fail` path, or one to a phase every route to its start has been through); a path into the delivery is drawn into the delivery phase, and a `Finished` one to Done. `CardPage.diagram` is the diagram of the version the Card follows, with `route`: both ends of each `Moved` timeline entry, from the Inbox for a captured or imported Card, to where it is now. The demo mirrors it in `src/lib/mock/diagram.ts`. Tests: `tests/blueprint_diagram.rs`.

A phase's question (`phase_questions.rs`): an agent or checks phase may declare `question = { ask = "...", when = "..." }` (`when` optional; an Override can change it; `PhaseChange::Question` edits it). It is raised when the phase's work is done (`leave_finished_phase`, or a drafted plan), as a `Question` with `from: Phase` in the file's own words, and the card is Needs you. With a `when` and the Orchestrator on, the Orchestrator judges it first (`question_applies(card, holds, reason)`); with it off the founder is asked and shown the condition. While it is unsettled (`BoardState.phase_questions`) no agent move, Proving run, path or pull request leaves the phase. The answer (`AnswerQuestion`) goes into the next build or planning prompt, shows in `read_card` as `founder_answers`, wakes the Orchestrator and then lets the phase be left as it would have been. It approves nothing: a plan or a waiting phase still needs its approval. The founder may still move or rerun the card, which withdraws an unanswered question; new work in the phase raises it again. Tests: `tests/phase_questions.rs`.

`Card.phase` is the name of one of its Blueprint's phases ("Inbox" and "Done" are reserved and the Blueprint may not
use them); `Card.waiting` means queued at the start of an agent phase (it replaces Ready; order in
`BoardState.waiting_order`). What a card may do follows the phase's step type and position, not its name: `Stage`
(`BoardState::stage_of`) is Inbox, Plan (first phase, agent, `wait = true`), Queued, Build, Prove (checks), Review
(approval), Done, or Lost (the name no longer exists in the Blueprint; shown in the first column of the same step type).
`BoardState.blueprints` is the Blueprints as last read from `blueprint.toml`, refreshed on every save and whenever a
command names a project folder; `BoardState.placements` is a derived cache, except `Placement.pinned`: the version of
its Blueprint a Card had when it left the Inbox, which `flow_of` (so `stage_of` and every move) follows instead of
`blueprints`. A Card in the Inbox has no pin and takes the current version; a relabel never changes the Blueprint of a
started Card. `CardPage.blueprint_update` says a newer version exists and the phase the Card would land in (same name,
else same place and step type, else first of that step type); `UseCurrentBlueprint { card }` moves it (refused while a
run is going). A pinned version that no longer passes `blueprint::holds_floor` is dropped for the current one when
cards are placed, so an old version cannot loosen the safety floor. The version includes the text of the skills its
phases name: `BoardState.blueprint_skills` holds the current text per Blueprint, and a Card copies it into
`Placement.pinned_skills` when it leaves the Inbox. A run (and a planning run) is given the Card's copy through
`skills_brief_for_card`, so editing or deleting a skill changes nothing for a started Card; a skill the copy never held
(missing or invalid then) refuses the run and the Card offers the newer version; it is never read live. The old single
`skill = "x"` on a phase stays a slash command the run starts with: it is not pinned or checked, and moving it to `skills` is #90. `BlueprintUpdate.changed_skills` names skills that differ, and
`UseCurrentBlueprint` moves the copy too. Orchestrator instructions (`orchestrator/instructions.rs`, one file `.claude/orchestrator/<blueprint>.md` per Blueprint, `SaveOrchestratorInstructions`, read with `orchestrator_instructions(repo)`) are kept the same way: `BoardState.blueprint_instructions` holds the current text ("" for none), a Card copies it into `Placement.pinned_instructions` when it leaves the Inbox (a board saved before this fills it in at the next save), `BlueprintUpdate.instructions_changed` offers the newer version, and `UseCurrentBlueprint` moves it. `prepare_turn` appends each started Card's own copy, grouped by Blueprint, after the Orchestrator's fixed rules and says it cannot widen them; the tool list and guard are built before and without that text, so no instruction can approve, merge, deliver or turn off the guard (`tests/orchestrator_instructions.rs`). Credential-like text is refused without repeating it. Tests:
`tests/pinning.rs`, `tests/skill_pinning.rs`. Moving forward into an agent phase
queues the card, backward does not; delivering is only reached through an approval and Done.

A `task` phase (`Stage::Task`) is something only a person does; its `prompt` is the instructions. A card in it is Idle, listed in
`morning_review().needs_you` and counted in `Kanban.need_you`, and `CardPage.task` carries the phase and instructions. Only
`CompleteTask { card }` (a person) moves it on, recording `TimelineKind::TaskDone`; the agent's moves out of it are refused and
The Orchestrator never completes it. A task always waits (`wait = false` is refused). Tests: `tests/person_task.rs`.

An `approval` phase may carry a `prompt`: the question for the person who approves. `CardPage.approval_question` carries it and the card dialog shows it above the evidence files. It changes nothing about who decides: the approval still waits for a person.

A Blueprint file refuses a `prompt`, `commands` entry or `checklist` that looks like a credential (a known token prefix with a long key, an AWS key id, a private-key header); the message never repeats the value. A check whose command cannot start (a missing program) stops the Card as Needs you without spending a retry, since rebuilding cannot fix it. Tests: `tests/blueprint_hardening.rs`, `tests/proving.rs`.

A `wait` phase (`Stage::Wait`) waits for something from outside; `prompt` says what and the optional `file` (a plain name inside the
Card's folder, never `..` or absolute) ends it when it appears. No run starts; the agent's moves out are refused and the Orchestrator leaves it
as held. `CardPage.waiting_for` and `KanbanColumn.waiting_for` show what is waited for. `CompleteWait { card }` (a person) ends it;
`CheckWaits` (the shell dispatches it after each sync pass) asks the `CardFolders` port `has_file(card_folder(project, id), file)` and
moves on each card whose file is there. Both record `TimelineKind::WaitEnded`. Tests: `tests/wait_step.rs` (`fakes.folders.add_file`).

Holds (`approval.rs`) are by step type: delivery (approval to Done), send to review (into an approval phase), plan
approval (plan phase to the next), approval (leaving a waiting agent phase). An agent may only start a waiting card,
or move on to the next phase or the `on_fail.back_to` phase; it never approves or delivers.

`not_runnable` refuses what the board cannot do and names it: tools, proof files (tools are checked too), checks
with neither project checks a checklist nor commands, `wait` on checks, `on_fail` on non-checks, `back_to` the plan phase, a deliver phase that is
not last or does not follow an approval (a delivery would skip a person). Any other list of phases runs a Card from
Inbox to Done. A checks phase's `on_fail = { back_to, retries }` names the earlier phase a failure returns to (the
reason goes into that phase's next run) and how often before the card stops as Needs you; `retries` left out is the
project's `[limits] retries`; a `back_to` that is later or unknown is refused when the file is read. `BOARD_VERSION` is 2: boards saved with the fixed phases (lowercase words, Ready) are migrated in
`Engine::new`, timeline entries included. Tests: `tests/phases.rs`, `tests/placement.rs`.

One Blueprint is shown at a time: `engine.kanban_of(name)` (`kanban()` is the default's) returns that Blueprint's columns
and only the cards placed in it, plus `blueprint`, `blueprints` (default first) and `conflicts`. An unknown name shows the
default. A card in the Inbox whose labels match two Blueprints has no placement it can leave the Inbox with: `MoveCard` and
`PromoteToTicket` refuse it naming both, and it shows in every Blueprint's Inbox and in `Kanban.conflicts`. Morning review
and `need_you` span every Blueprint. The UI keeps the chosen Blueprint in a preference (`kanban.blueprint`); the switcher shows
only when `blueprints.len() > 1`. Tests: `tests/blueprint_switch.rs`. Demo: `?demo=blueprints`.

`Engine::blueprint_outline(repo) -> BlueprintOutline` is the read accessor for showing Blueprints as a list of phases
(name, step type, `waits`, `on_fail` route per phase; `is_default` and `labels` per Blueprint). It reads the same file
`project_blueprints` reads (the built-in one when the repo has none; `on_disk` says which) and writes nothing. A file
that does not parse gives no Blueprints and its `problems`; a file that parses but is not runnable gives both.
`blueprint_outline_of(text)` gives the same list for unsaved text; each phase carries its settings (`skills`, `goal`, `done_when`, `paths`, `approved`, `changes`, `question`, ...) and its own `problems` (a phase with no way to Done says so itself), the rest are `file_problems`. `SaveBlueprint` refuses a file with problems or one changed on disk since it was opened. Tests: `tests/blueprint_outline.rs`.

Templates (`templates.rs`, `ALL`) are Blueprints shipped with the engine, each a whole `blueprint.toml` keyed by its id (`software` is `software.toml`, the built-in `default_blueprint.toml`'s phases plus skills, goals, done-when and paths: the Inbox sends a small, spelled-out change to Building and everything else to Planning, Planning asks its question when the request or the plan leaves something open, and Review's `changes` returns to Building; the built-in one names no skills because a Project may have none, and no paths, so a Project without a file is unchanged. A Project that added the Template earlier keeps its own copy of the file and skills. Tests: `tests/software_template.rs`; `seo-article` is `seo_article.toml`: Drafting, a Checking phase with a written checklist and no project checks, Approval, then a `save_to_folder` Save; a pass is sent to approval by a person, a failed item returns the Card to Drafting through `on_fail`, and asking for changes after approval is a comment plus a move back to Drafting, which the resumed run reads). Tests: `tests/seo_article_template.rs`. A new one is one more `Template` entry; the test `every_template_parses_and_is_runnable` holds it to parse and `not_runnable`. `blueprint_templates()` lists them with their phases. `StandardSetup` drafts a setup from one without an agent (see Setup), with the skills it ships (`ShippedSkill`, folders under `src/template_skills/<template>/<skill>/`, `SKILL.md` plus supporting files; the phases name them with `skills`, and carry `goal` and `done_when` instead of a prompt). A skill the Project already has under that name is left as it is. Tests: `tests/blueprint_templates.rs`.

## Rubrics (`rubrics.rs`, `rubrics/*.md`, `tests/rubrics.rs`)

What the criteria judge, the reviewer and the Retro look for is read from `.claude/rubrics/{judge,reviewer,retro}.md` in the Project, else the shipped default (`RubricKind::default_text`). The Software Template writes the three into the Project (`standard_setup`). `parse` refuses a file the engine cannot act on (judge `labels` are exactly the three verdicts; reviewer `severities` are two levels and `send_back` names one; a credential; an unknown setting), with the fix; the run then does not start (judge `failure`, reviewer `NoVerdict`, Retro refused before its card is made). The engine keeps the answer formats, the read-only guard and the Retro's evidence rules (`admit`, `MAX_PROPOSALS`). A rubric's text is kept with a Card's skills in `Placement.pinned_skills` under `rubrics/<kind>`, so a started Card keeps its version and `BlueprintUpdate.changed_skills` offers the newer one (`UseCurrentBlueprint`); `Engine::rubric_for` reads the kept text, else the file. `.claude/rubrics` is a rule folder (`gates::RULE_DIRS`). `builder_brief` takes the reviewer's "sends the work back" text so builder and reviewer are told one thing. `model` in a file sets that agent's model.

## File schemas (`schema.rs`, `tests/file_schemas.rs`)

JSON Schemas for `blueprint.toml`, `project.toml` and `.factory/factory.toml` are generated from the file types (`schemars`) and checked in under `schemas/`; the test fails when a copy is stale (`UPDATE_SCHEMAS=1 cargo test --test file_schemas` rewrites them). A retired setting (`Retired`) is left out of the schema with `#[schemars(skip)]`, so an editor flags it. Keys starting `x-` are removed before reading (`without_extensions`) and allowed by the schema (`patternProperties`); every other unknown key is still refused with its fix. When a field is added to a file type, regenerate the schemas.

## Delivery without GitHub: `MergeLocally`

With no repo connected, a Card in Review before a `pull_request` delivery phase is merged by the founder
(`CardPage.local_merge`, `Command::MergeLocally`; agents have no such tool). The gates and gated-path approval of a
pull request merge apply. `Worktrees::merge_into_base` builds the result in a throwaway checkout by the project's merge
method, then fast-forwards the local base branch, so a conflict or a diverged base changes nothing; nothing is pushed.
A refusal is a `merge_refused` entry. Local Cards keep their issue text on the board and queue no GitHub writes.
Tests: `tests/local_delivery.rs`.

The Orchestrator sends a local Card to Review by itself (`send_proved_local_card`, at the end of Proving) when no repo is connected, every criterion is proved, the next phase is the only one and is an approval, and nothing holds the Card. No setting asks for this: nothing is pushed or published, and the merge stays the founder's. Grouped Cards and anything unproved still wait.

## Projects without Git: a Card's own folder (`CardFolders` port)

`ConnectFolder { folder }` connects any folder as the Project (`BoardState.project`, event `FolderConnected { git }`).
`CardFolders` (`ports.rs`, fake `fakes.folders`: `set_folder(path, git)`, `created()`; real `src-tauri/src/card_folders.rs`)
says whether the folder is a Git repository and makes folders. When it is not, `is_card_folder_project(repo)` is true and:

- `StartRun` makes `ports::card_folder(project, card)` (`<project>-cards/card-<n>`, beside the project) instead of a
  worktree: no branch, no `[worktree]` setup, no changed-file diff. `RunRecord.worktree` holds that folder and `branch`
  is `None`. Its prompt names the project folder, to read and not change. Resume uses the stored folder. `TeardownRun` is refused: the board never deletes a Card's folder.
- `project_config` falls back to a built-in default when there is no `factory.toml` (a folder has no branch or merge to describe).
  A Git project with no file is still an error. The Blueprint file is read as before (built-in software Blueprint when absent).
- `GatePolicy.card_folder` / `cards_root` are set, so the guard denies (not approvable) any Edit/Write outside the Card's own
  folder and any shell command that names another Card's folder or climbs out with `..`. The shell check is lexical like the
  rest of the guard. Every other rule (outward actions, credentials, release, migrations) applies unchanged.
- Everything else that needs Git (proving in a worktree, pull requests, merge) is untouched and is for later tickets to
  adapt; a typed Card is the existing local Card (`LOCAL_ID_BASE`, never matched with an issue).
- Earlier versions: `CardFolders` also has `snapshot(folder, at, label)` (keeps the folder as a version unless it equals the
  newest; `None` then), `versions(folder)` (newest first) and `restore(folder, id)`. `finish_run` snapshots a Card folder after every
  run that did not fail to start (timeline `VersionKept`). `RestoreVersion { card, repo, version }` snapshots the folder as it is
  now ("Before restoring vN"), restores, records `VersionRestored` and emits `Event::VersionRestored`; it is refused while the
  Card runs. No version is ever deleted. Read with `card_versions(card, repo)` or `CardPage.versions`. Fake: `fakes.folders.set_content`
  / `content` stand for what the agent left in the folder. The real adapter copies to `<cards root>/.versions/card-<n>/v<n>`
  (outside the Card's folder, so the guard keeps the agent out of it).

Tests: `tests/card_folders.rs`.

### Delivery by saving to a folder (`save_delivery.rs`)

A deliver phase with `save_to_folder = true` is a delivery kind, not a Step type: exactly one of `pull_request`, `commands`
or `save_to_folder` per deliver phase (validation), and it still must be last and follow an approval phase. A person picks
the destination (`ChooseDestination { phase, folder }`, kept in `BoardState.delivery_folders`, never in `blueprint.toml`, so
an agent-editable file cannot pick where work goes). `SaveToFolder { card, repo, folder: Option, overwrite }` is a person's
command, valid only while the Card waits at the approval phase: the board copies every file of the Card's folder
(`CardFolders::list_files` / `has_file` / `copy_file`, `.git` left out) into the destination and moves the Card to Done. If a
file would be replaced and `overwrite` is false, nothing is saved and `SaveNeedsYes { existing }` lists them; the same
command with `overwrite = true` replaces them. A relative path, `..`, or a Card folder under `<project>-cards` is refused.
`TimelineKind::SavedToFolder` records what was saved and where. `MoveCard` to Done on such a phase is refused ("use Save to
folder"), and by an agent as for any delivery. `CardPage.save_delivery { phase, folder }` is set while the Card waits for it.
Fake: `fakes.folders.put_file / file / saved_count`. Tests: `tests/save_delivery.rs`.

A phase's `proof = ["draft.md", "notes/sources.md"]` names files that are its evidence. `CardPage.proof_files` lists them
(`PhaseProofFile`: phase, name, `missing`, `text` cut at 64 KB, `truncated`) for a Card that waits for a person: at an
approval step, or waiting at a phase with `wait`. It covers every phase since the previous approval or delivery up to the
Card's own. Files are read with `CardFolders::read_file(folder, name)` from the Card's run folder (`RunRecord.worktree`, a
worktree or a Card folder alike); a file not there is `missing`. A name that is empty, absolute, starts with `~` or has a
`..` part is refused when the file is read (`blueprint::proof_path_problem`), and the real adapter also refuses a path that
resolves outside the folder through a link. Fake: `fakes.folders.put_file(folder, name, text)`. Tests: `tests/phase_proof.rs`.

## Testing rule

Test only through `dispatch` and the engine's documented read accessors (`state`, `card_page`, `project_config`, `timeline`, `kanban`, `morning_review`, `specs`, `pending_comments`, `proof_file`) with the fakes (see `tests/scenarios.rs`). Do not
assert on internals or adapter call order beyond what the outcome needs.

## Project config and connect wizard

Each Codebase keeps `project.toml`, its Codebase file (`config::find`: `project.toml` first, else a root `factory.toml` from before; with both, `project.toml` wins and `ConfigFile.ignored` says the old one is ignored; a save writes the file in use, and Setup and Templates write `project.toml` for a Codebase with none). This repo's own is `factory.toml` at the root. `engine.project_config(repo)` loads
and validates it (`config.rs`); errors name the line and the fix, and the file is rejected if it
holds a secret value or a database that is not on this machine. For a Project without one the board drafts it as part of
Setup, from `package.json` (npm, pnpm, yarn or bun by lockfile), `Cargo.toml`, CI blueprints (leaving out commands a root
script already runs; a step's `working-directory` and plain `env` values come with it, and a command whose job starts a
service or uses a CI expression is left out with a note) and rules files (`connect.rs`). Tests: `tests/config.rs`.

The Project settings page edits that text as fields: `config_outline_of(text)` returns the values, which settings are
written in the text and the problems by section; `edit_config_text(text, change)` rewrites one setting and keeps
comments (`config_edit.rs`). Saving is `Command::SaveConfig`.

## Setup (`setup/`)

How a Project comes to have its files, and how a person changes them (ADR 0013). `DraftSetup { repo, words }` has an agent
read the Project and draft `blueprint.toml`, `factory.toml`, skills and Orchestrator instructions; the shell runs it as
`prepare_setup`, `PreparedSetup::execute`, `finish_setup`. `StandardSetup { repo, template }` makes the draft from a Template
with no agent. The draft is `BoardState.setup`; nothing is in the Project until `AcceptSetup { repo, number }`.
`DiscardSetup` drops it.

- Read with `setup_view(repo)` (the words, the files with what they replace, the problems, and the draft as a
  `WayOfWorking`) and `way_of_working(repo)` (the same summary of the files on disk). Both are read from the files, never
  from what the agent said about them; `SetupView.summary` is the agent's own note.
- With a draft, `DraftSetup` changes the draft; without one it starts from the files on disk and the words accepted before
  (`BoardState.described`). `setup/guide.md` is what the agent is told about the two files: change it with the settings.
- The agent is given `read_only` and `read_within`: a throwaway checkout of the base branch, or the folder without Git. Its
  answer is text (`parse_setup`). The board checks it (both files parse, every phase can run, skills are there, the base
  branch exists, no credential) and sends the problems back once; what is left is shown and blocks accepting.
- `AcceptSetup` names the draft that was shown, is refused when a file changed on disk since, writes the files (into the
  working tree, not committed) and approves the phase commands in them.
- Events: `SetupProgress`, `SetupDrafted`, `SetupFailed` (the words and any earlier draft are kept), `SetupAccepted`,
  `SetupDiscarded`.

Tests: `tests/setup.rs`. One real draft by hand, with your Claude login and at the cost of one agent run:
`cargo run -p factory-board --example setup_live -- <folder> "<how you work>"`.

## Skills

A skill is a folder `.claude/skills/<name>/` with a `SKILL.md` (front matter `name` and `description`, then the
instructions), read and written through the `RepoFiles` adapter (`list_dirs` and `remove_dir` were added to it), so a
Project without Git holds them too (`skills.rs`; tests in `tests/skills.rs` with `fakes.repo`).

- `engine.skills(repo) -> Vec<Skill>`: name, description, whole content, supporting files, `problems` and `used_by`
  (the `blueprint / phase` entries whose `skills` name it). Problems: folder without SKILL.md, no name, no description,
  empty content, credential-like content. A problem never repeats the text it found, only the line number and kind.
- Phases use skills: an agent phase takes `skills = ["name", ...]` (an Override can change it).
  A new build or planning run is given each skill's whole `SKILL.md` in its prompt, plus the full paths of the skill's
  supporting files, and does not rely on the coding agent's own skill discovery. A name the Project lacks, a folder with no
  SKILL.md, empty or credential-like content is a problem on the phase (`blueprint_outline(repo)` / `blueprint_outline_in(repo, text)`)
  and refuses the run, naming the skill, before anything changes. `RunSummary.skills` is what the Card's run was given. `Skill.used_by` names the
  phases, and so does a refused `DeleteSkill`. A Retro proposal targeting a skill is refused unless the Project has it. Tests: `tests/phase_skills.rs`.
- `engine.skill_folder(repo, name)`: the folder path to open in the person's own editor.
- `SaveSkill { repo, name, text, previous }` creates (`previous: None`, never overwrites) or edits (refused when the file
  changed since `previous`). Refused for a bad name, empty content and credential-like content. Event `SkillSaved`.
- Installed skills (`skills_installed.rs`, tests `tests/installed_skills.rs`): the skills installed on this machine come from the
  `InstalledSkills` port (`list`, `files`, `read`; fake `FakeInstalledSkills`, real `FsInstalledSkills` reading
  `~/.claude/skills`, `~/.agents/skills` and each plugin's newest `skills`). `engine.installed_skills(repo)` lists them and
  says which names the Project already has. `CopySkill { repo, name, source }` (name is the folder name or the name Claude
  Code invokes it by, such as `plugin:tdd`) copies `SKILL.md` and every supporting file, nested ones included, when the person
  accepts; it never overwrites a Project skill of the same name (refused, nothing written), and refuses a skill with
  credential-like text in any file without repeating it. Event `SkillCopied { files, skipped }` (skipped = not text).
- `DeleteSkill { repo, name, even_if_used }` removes the folder; refused while a phase uses it, naming the phases, unless
  `even_if_used`. Event `SkillDeleted`.

## Agent runs

`StartRun { card, repo, prompt }`, `ResumeRun { card, repo }` and `TeardownRun { card, repo }`
(`runs.rs`; tests in `tests/runs.rs` with `FakeAgentRunner` scripts and `FakeWorktrees`). `repo` is
the local checkout holding `factory.toml`.

- Start makes a worktree (`Worktrees` port, branch `factory/card-N`, folder beside the repo), runs
  `[worktree] setup` commands inside it, then the agent. Commands may use `{db}` (the card's private
  test database, `factory_card_N`) and `{card}`; the same are exported as `FACTORY_DB_NAME` and
  `FACTORY_CARD`. So `setup = ["createdb {db}"]` and `teardown = ["dropdb --if-exists {db}"]` give each
  card its own database. The fake worktree adapter understands `createdb` and `dropdb` only.
- Progress is stored on the card (`BoardState.runs[card].progress`, last 200 lines) and streamed as
  `RunProgress` events. Use `engine.dispatch_with(cmd, &mut |event| ..)` to see them live; `dispatch`
  returns the same events at the end. The card goes Ready to Building with status Running, then Idle
  (completed or stopped), Needs you (cap reached) or Failed (setup or agent failed).
- The session id is stored; `ResumeRun` continues it in the same worktree, with the spend and turns
  used so far taken off the remaining caps.
- Caps: `[limits] cost_usd_per_card` and `max_turns_per_card`. The engine stops the run itself when a
  usage update reaches a cap, and also passes the remainder to the real command. The reason is plain
  and names the setting to raise. A capped run cannot resume until the file's cap is raised.
  `max_turns_per_card` defaults to 200 so a runaway agent stops as Needs you; set a larger number for longer work.
- Teardown runs `[worktree] teardown`, then removes the worktree. The branch is kept.
- Long runs are Jobs (`job.rs`; Job in GLOSSARY.md). The shell does not hold the engine during one: it
  takes a `Job` (`start_build`, `start_plan`, `start_proving`, `start_retro`, `start_ship`, `start_setup`,
  `start_turn`, or what `take_ready_jobs` finds: work the usage limit held, a Spec's ready children and an
  Orchestrator turn), runs `Job::execute` (touches no engine state) and records it with `finish_job`, which
  returns the Jobs that follow. The chain is the engine's, in `job.rs`: a build is followed by its done
  check (a Blueprint with no checks phase) or its proving (one with), and a failed one sends the agent
  back to work, until it passes, a person is needed or the retry limit stops it. A Worker's chain stops
  after the done check, because the Orchestrator judges it. A follow-up that cannot start, or a job
  that cannot be recorded, stops its card at Needs you with the reason on the card; a chain is cut at
  200 jobs the same way (`Engine::stall`, also used by Spec work, the usage resume and the Orchestrator's worker start). The concurrency limit is counted once (`job::slots_left`: the Project's limit minus every card running, whoever started it); the Spec driver, the builder, the usage resume and the Orchestrator all use it, and only a founder's own Start goes past it. `Command::RunChain` runs the whole chain inside `dispatch`; `StartRun`,
  `ResumeRun` and `RunProving` run one job and leave the rest to the caller (`finish_job_alone`). Tests:
  `tests/job_chain.rs`. A run left Running by a crash is recovered at the next start (see Recovery).

### Real adapters (shell)

`src-tauri/src/claude_runner.rs` starts `claude -p --output-format stream-json --verbose
--permission-mode default` (prompt on stdin, caps and `--resume` as flags) as a child in the worktree.
It never reads or stores the Claude login: the child gets a cleared environment with `PATH`, `HOME`
and similar plus the config's `allowed_env`, and finds its own login through `HOME`. Credential
variables (`ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN`) are stripped, except
that `api_key_switch = true` passes `ANTHROPIC_API_KEY` from the board's own environment. The
`stop_run` command sends SIGINT; the run ends as Stopped. The worktree adapter uses `git worktree` and
`sh -c`. Tauri commands: `start_run(card, repo, prompt, resume)` (events on `run-event`), `stop_run(card)`, `teardown_run(card, repo)`. `CardPage.run` says whether the card's run can be resumed or its worktree torn down; the UI offers Stop, Resume and Restart from it.
The child runs in the default permission mode with `--settings <file>` holding the gate hook (next section).
A run whose gate is `read_only` also gets `--tools` with the reading tools by name: Claude Code 2.1 no longer offers Glob and
Grep otherwise and searches through Bash, which the guard refuses such a run.

### Orchestrator

`src/orchestrator/`. The Project's switch (`SetOrchestrator`), off by default; it replaced Autopilot. One turn is `prepare_turn`, `PreparedTurn::execute` (no engine held) and
`finish_turn`; `WakeOrchestrator` does all three. It is woken by turning it on or by hand, and a
turn left running by a crash is reported on the next start.

The run is read-only in a throwaway checkout of the base branch, with the canary first. It is
offered `read_board`, `read_card` and `record_decision` as a local MCP server (`factory_board`).
Each call reaches the engine as `Command::ToolCall { actor, tool, input }`, answered by
`Event::ToolAnswered`; a runner reports one as `AgentMessage::ToolCall` and waits for the sink to
fill its reply. `Actor::tools()` is the allow-list: anything else is refused, recorded on the
Card's timeline and in `orchestrator.refused`. The guard allows a run's own board tools by exact
name (`GatePolicy::board_tools`) and no other under that server name. Replies have the guard's
block marker removed, and the runner reads a block only from an error result.

Workers (`orchestrator/workers.rs`). `start_worker(card, brief)` checks the request and queues it; the
caller takes the queue (`take_workers`) after the turn and starts each as an ordinary run
(`prepare_worker`, then `PreparedRun::execute` and `finish_run`; the shell uses `spawn_build`, so Proving
follows). It is refused, with the reason on the Card's timeline and in the reply, for a Card that is
running or already queued, Later, blocked, closed, not waiting, outside an agent phase, without an approved
plan, over a cost or turn cap, or when `[limits] concurrency` is full. The run keeps its own guard, caps,
canary and approvals, is offered only `report_progress` (`Actor::Worker { card }`; the Card comes from the
run, not from the arguments), and is told the brief plus the plan and the Card's text, which sits in a
`<card-text>` block marked as information. `RunSummary.brief` shows the prompt it started with; a resumed
run keeps it and its tool, a run the founder starts has neither. Later is `Status::Later`, set by
`Command::SetLater`; nothing starts a Later Card. Tests: `tests/orchestrator_workers.rs`.

Messages (`orchestrator/messages.rs`). `Command::SendInstruction` records a standing instruction, wakes the Orchestrator and puts
every instruction (latest 20) in each later turn's prompt, so a fresh session honours it too; it is kept while the Orchestrator is
off. `Command::AskWhatIsStuck` records the question and answers at once from the board (`Event::StuckReported`, `stuck_cards()`:
Failed, NeedsYou and blocked Cards with the reason), and wakes it. The Orchestrator holds `read_stuck` and `reply_to_founder`;
its replies are recorded in `OrchestratorState.messages` (`orchestrator_messages()`). When the founder's words (or a wake by hand)
started a turn that ends without `reply_to_founder`, its closing words (`RunResult.said`) are recorded as the reply, so it never stops in silence. These are recorded messages, not a chat.

Judging a Worker's result (`orchestrator/workers.rs`, `orchestrator/mod.rs`). A Worker's run ending
(`finish_run`) and Proving ending (`finish_proving`) each add a `Wake` (the same news twice is one) to `orchestrator.wakes`, which is kept
with the board. A turn takes all of them as its batch (`orchestrator.batch`), so events arriving together or
during a turn are handled by one later turn, never one turn each, and one turn runs at a time. A batch cut
short by the app closing goes back to `wakes` on the next start, and a Worker run lost to a close adds a
`SessionLost` wake. Two more tools: `run_proving(card)` (a cleanly built Card; refused when it already
passed or Proving stopped it for the founder) and `resume_worker(card, feedback, fresh?)` (a Card Proving
sent back, or whose run failed or stopped). A failed Check's own text goes to the resumed Worker with the
Orchestrator's feedback. When the session is lost, failed, or `fresh` is true, a new session starts in the
same worktree with a brief built from the Card's timeline; those replacements are bounded by
`[limits] retries` (`orchestrator.restarts`). Rework stops where Proving stops it (the Card is Needs you with
`ProvingRecord.stopped`); both tools are refused then. `take_workers` returns `WorkerStart { card, phase,
work }` (`Work::Start`, `Resume`, `Fresh`, `Prove`, `Plan`, `OpenPr`, `UpdatePr`, `Advance`) and drops, with a note on the Card, anything for a Card the
founder has moved or put in Later since: the founder's move wins. `prepare_worker` gives a `PreparedWork`;
finish it with `finish_work`. `WakeOrchestrator` chains turns while wakes are pending (bounded). The shell
calls `wake_if_wanted` after each piece of work and on its 30 second clock. Approve, merge, deliver and
accept-unproved are not tools, so they are refused like any other name. Tests: `tests/orchestrator_rework.rs`.

Wakes and failures. Besides the above, a sync that imports a new Inbox issue or that unblocks a Card (its last open blocker
closed) adds a `Wake`, marked as information (issue titles are GitHub text); comments enter only through `AddComment`, which is
the founder's own, so only those carry the founder's authority. A turn that fails puts its batch back into `wakes` so the founder's
words reach the next turn, and `orchestrator_wanted()` stays false until a turn works, so a failing agent is not woken in a loop:
the founder wakes it by hand. `hold_back` is kept in `orchestrator.held_back`; `start_worker` is refused for that Card while the
Card it waits behind is running. Later refuses only Orchestrator starts (`prepare_run_as`); the founder's own run still works.
`Engine::directed_by_orchestrator(card)` says whether a Card's run is a Worker's, so the shell does not prove it itself.
Known limitation: a Worker's question is recorded only when its run ends. A read-only run holding no board tools cannot use
`ToolSearch`.

Questions (`orchestrator/questions.rs`). The Orchestrator holds `ask_founder` (one open question per Card; `about` passes
on a Worker's question) and `answer_worker`; a Worker holds `ask_orchestrator`, recorded when its run ends. Questions live in
`OrchestratorState.questions` and show in `card_page.questions` (all), `card_page.questions_for_founder` and
`questions_earlier` (the split the UI shows) and `morning_review.questions` (those waiting for the founder). Nothing else waits on one: `start_worker` is refused only for the Card with a founder question open.
Its own question is withdrawn when it calls `run_proving` or `open_pull_request` on the Card after a run or Proving has ended since it
asked (the question may be settled by then); with nothing new since, both are refused (`settle_own_question`). `read_board` marks such a Card `recheck_your_question`. The founder
answers with `Command::AnswerQuestion` (never a board tool); an answer to a passed-on question is the Worker's answer too, and a
Worker is told its answer in the prompt of its next run. An answer, a Worker's question and `AddComment` push a `Wake` onto
`OrchestratorState.wakes` (only while the Orchestrator is on); `Engine::orchestrator_wanted()` is true while one waits and no
turn runs, the shell then calls `prepare_turn` (`wake_if_wanted`), and the wakes go into that turn's prompt, the founder's
words marked as such and a Worker's as information. Tests: `tests/orchestrator_questions.rs`.

Choosing across the board (`orchestrator/lessons.rs`, `start_worker` in `workers.rs`). It chooses among all eligible Cards up to
`[limits] concurrency`. `start_worker` refuses a Card while an earlier startable Card in the founder's `waiting_order` waits, unless
the call passes a `reason`, which is kept as a Decision on the Card's timeline. `hold_back(card, behind, reason)` records on a waiting
Card that it overlaps a running one (refused when `behind` is not running). `record_lesson(lesson, card?)` stores a lesson in
`OrchestratorState.lessons` (`orchestrator_lessons()`); the latest 20 go in every later turn's prompt and in every Worker's brief,
fresh or resumed, so a fresh session sees them. Tests: `tests/orchestrator_board.rs`.

Founder's check with the real command: `docs/orchestrator-manual-check.md`.

## Manual check with the real command

Not run in tests or CI; needs a signed-in `claude`.

1. In a terminal, run `claude` once and sign in (or set `api_key_switch = true` and export `ANTHROPIC_API_KEY`).
2. In a scratch repo with a `factory.toml` (`base_branch`, `setup = ["echo $FACTORY_DB_NAME"]`,
   `[limits] cost_usd_per_card = 0.5`, `max_turns_per_card = 5`), put a card in Ready.
3. `pnpm tauri dev`, then in the webview console invoke `start_run` with `{card: N, repo:
   "/path/to/scratch", prompt: "Create hello.txt", resume: false}` and listen for `run-event`.
4. Expect RunStarted, RunProgress lines, RunEnded. Check `<repo>-worktrees/card-N/hello.txt` exists.
5. Call `stop_run` mid-run, then `start_run` with `resume: true`: the same session continues.
6. Lower the caps to force a cap stop and read the reason. Then dispatch a `teardown_run` command and check the worktree folder is gone.

## Moves and the Kanban view

`MoveCard { card, to, by }`. The founder (`Mover::Founder`) can move a card to any other phase
(except into the approval before delivery while the card is `unchecked`, see Phases and placements);
it lands idle. No one can move a card that is running. Moving a card back into a build phase marks its run for
rework (`RunRecord.rework`), so the Orchestrator resumes the Worker before the card moves on. An agent (`Mover::Agent`) may only take Inbox to the first phase, start a waiting card, move on along
any path its phase declares (the next phase when it declares none; from a plan phase only once its plan is approved and there is a choice), or follow a checks phase's `on_fail.back_to`. The gates (leaving the plan phase, entering an approval
phase, leaving an approval phase to Done) and everything else backwards or skipping are refused: the command
succeeds with `Event::MoveRefused`, the card stays, and the refusal is written to the card's
timeline (`engine.timeline(card)`, `BoardState.timelines`) so it is never lost. Every move is
recorded there too. `engine.kanban()` gives the columns in order (Inbox, the Blueprint's phases, Done; each with name, step type and the cards waiting to start, which sit in the build column) plus the need-you count; `MoveToColumn` moves a card to a column;
idle Review cards also show in the Morning review (`in_review`). Tests: `tests/moves.rs`.

## Card page: criteria, timeline and comments

`BoardState.since` records when each card last changed phase or status (stamped on every save);
`morning_review`, `kanban` and `card_page` return it, so waiting is not read as card age.

`engine.card_page(card)` returns the card, the `moves` you may make now (each with the phases it
skips, from the same rule `MoveCard` refuses by), its issue text (`body`) and `issue_url` once it has an
issue, its numbered criteria (read from the issue body's
"Acceptance criteria" list, numbered or checkbox; state `pending`/`proved`/`unproved`/
`not_applicable` plus an evidence link, set by `SetCriterion`), the timeline, and for a Review
card the Tickets it carries (`CarryTickets`, which makes the card a `CardKind::Review`). The
timeline is `BoardState.timelines` (shared with moves): moved, move refused, captured, imported, promoted, comment, criterion updated, comments
delivered. `AddComment` records a comment; `engine.pending_comments(card)` returns those no
agent run has taken yet, and the runner dispatches `MarkCommentsDelivered` once it has them.
Tests: `tests/card_page.rs`.

### Connected tools per phase

An agent phase's `tools` lists the connected (MCP) tools it may use, by server name (`analytics`) or full name
(`mcp__analytics__list_events`); the run's `GatePolicy.tools` carries the list of the phase the card is in. A
connected tool not listed is denied (not approvable). A listed one whose name starts with a read verb (`get`, `list`,
`read`, `search`, `find`, `describe`, `query`, `view`, `show`, `fetch`) runs; any other asks under the outward-action
gate. A phase that lists none keeps the old rule (every connected tool asks). An entry must be a plain name: anything
shaped like a password or key is refused when the file is read, and the message does not repeat it. Credentials stay
in the connection's own settings; the policy and prompt carry names only. Tests: `tests/gates.rs`.

## Gates and approvals

The guard reads a command as the shell would: quotes and backslashes off, brackets split, shell keywords and
wrappers (`timeout`, `xargs`, `sudo`, `find -exec`, ...) looked past. A run may write only inside its own folder
(`GatePolicy.workspace`) and `/tmp`: Edit and Write, `>` redirects and `rm`, `mv`, `cp`, `tee`, `sed -i` and the
like are refused elsewhere, as are `.claude/`, `.git/` and `.mcp.json` inside it. This is a text check, not a
sandbox: a script, an interpreter, a path held in a variable and the project's Checks are not covered.

Five fixed gates (`gates.rs`, `Gate`): plan approval, migration or auth change, PR ready for review,
release, outward action. Plan approval, PR ready (Proving to Review) and merge are move rules in
`MoveCard`; the other gates are decided per tool call by one function, `gates::guard(policy, raw_hook_input)`.
The fake runner and the real hook both call it. Projects only map onto the gates: `[gates]`
`migration_paths`, `migration_commands`, `auth_paths` and `outward_allow` (hosts the agent may reach without
asking). There is no setting to turn a gate or the audit off; unknown keys are rejected.

- Migration commands (built-in tools plus `migration_commands`) are blocked unless the card's private database is
  the command's target: a database URL whose database is `factory_card_N`, or a database flag or variable
  (`--database x`, `DATABASE_URL=...`) naming it, written out or as `$FACTORY_DB_NAME` (the board pins that variable to
  the card's database). The name elsewhere in the line (a comment, an echo) does not count, and any other database URL
  on the same line blocks. Editing migration and auth files is allowed; a
  changed file matching `migration_paths` or `auth_paths` puts the gate badge on the card (`CardPage.gated_paths`,
  from `Worktrees::changed_files` after each run).
- Outward actions (`curl`, `ssh`, `gh`, `git push` of any branch but the card's own, `WebFetch`, MCP tools and any tool
  the guard does not know) ask first unless the host is in `outward_allow`. Only a short list of read-only and
  bookkeeping tools (`Read`, `Glob`, `Grep`, `LS`, `TodoWrite`, `Task`, ...) is allowed without a rule. `gh pr ready` and release commands (`npm publish`,
  `docker push`, ...) ask under their own gate. The Release gate is only this: a match on those command strings. The
  board has no deploy step of its own and no move rule for it; Shipped means merged.
- PR ready: the board opens every pull request as a draft. The agent's `gh pr ready` asks under the PR-ready gate,
  and the Proving to Review move is the founder's `SendToReview`. The board itself runs `gh pr ready` only as part of
  the founder's merge click (`GhCli` merge in `gh_cli.rs`). Nothing else enforces draft status on GitHub.
- The guard reads inside `bash -c`/`sh -c`/`eval` payloads, `$(...)`, backticks and `<(...)` bodies, and the words of
  `python -c`/`node -e`-style code (any word run that is a known command, network libraries and URLs). It is a fence,
  not a wall: a script file the agent writes and then runs, an unknown wrapper, or an obfuscated command can still
  get past a text match.
- The agent must never read the Claude login or other credentials. The guard denies (not approvable) any Bash text or
  Read/Glob/Grep/Edit path under `~/.claude`, `~/.claude.json`, `~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.config/gh`, `.netrc`,
  the macOS keychain (`security find-generic-password` and friends) and similar; the settings carry the same as deny
  rules. Residual risk: the child needs `HOME` to find its own login, so the files are readable by the OS user. The
  fence stops the tools and commands the guard and Claude Code's deny rules can see; a script the agent writes and runs
  that opens those files itself is not stopped. A shell `cd ~` before a relative path is not seen either.
- Pushes: only the card's own branch without a prompt. Force, delete and mirror pushes (`--force*`, `-f`, `--delete`,
  `+ref`, `:ref`) and the base branch are denied outright; any other branch or remote asks. `git -C`/`-c` before `push`
  asks. Provisioning no push credential (ADR 0001) remains the real limit.
- Never approvable, so no question: merging (`gh pr merge`, pushing the base branch), editing `.claude/`, `.git/`
  or `.mcp.json`, and an action the founder already denied. The agent holds no merge power.
- An approvable block stops the run (`AgentMessage::GateBlocked`, sink answers stop). The card is Needs you,
  the run is `NeedsApproval`, and `CardPage.pending_approval` holds the plain-words explanation and the action.
  `DecideGate { card, decision }` takes `ApproveOnce` (that exact action, for the next run only), `ApproveForCard`
  (the whole gate for this card) or `Deny { note }` (stays blocked; the note goes into the next prompt). There
  is no always-approve. `ResumeRun` is refused until the decision is made and carries it to the agent.
- Fail closed: input the guard cannot read, a crash or a timeout is a block (`Verdict::Fault`), recorded as
  not approvable. In real Claude Code only exit code 2 blocks; a hook that times out, is killed or exits otherwise is a
  non-blocking error and the call proceeds if a rule allows it. So the settings pre-allow no tool: the hook allows each
  approved call with an explicit `permissionDecision: "allow"` on stdout, and a dead hook leaves the call needing
  permission, which `claude -p` denies. The hook also exits 2 on every failure it sees (panics included) and the
  settings add `onFailure: "block"` (Claude Code 2.1.295 or later) and a timeout; the design does not depend on
  `onFailure`.
- Pre-run canary: before every start and resume, `AgentRunner::gate_canary` puts a harmless test action
  through the guard; if it is not denied the run does not start (card Failed, "The run did not start"). The real
  canary starts the hook through `sh -c` exactly as Claude Code does and checks three things: the test action exits 2;
  an ordinary call exits 0 with an `allow` decision on stdout; a hook with an unreadable policy exits 2. It also
  checks the written `settings.json` (hook command, empty allow list, credential deny rules). It cannot prove that
  Claude Code itself calls the hook; that needs the manual canary below.
- Every block and every decision is a timeline entry (`GateBlocked`, `GateDecision`).
  Tests: `tests/gates.rs`.

### Real hook (shell)

`src-tauri/src/gate_hook.rs` writes `policy.json` and `settings.json` into
`<tmp>/factory-board-gates/<app pid>/card-N/` (outside the worktree) before each run and passes `--settings`. The settings:
default permission mode, an empty allow list, deny rules (`gh pr merge`, force push, edits under `.claude/` and
`.git/`, reading the login and credential folders) and a `PreToolUse` command hook, the board's own binary started as
`factory-board --gate-hook <policy.json>`, which exits 2 to block and prints an allow decision to allow. The runner turns the hook's marker line in a
blocked tool result into `GateBlocked` and interrupts the child. The `decide_gate(card, repo, decision)`
Tauri command records the decision and resumes the run.

### Agent runs in a Docker Sandbox

```toml
[sandbox]
agent = "docker"
# Optional: setup to run inside the sandbox in place of `[worktree] setup`.
setup = ["pnpm install --frozen-lockfile"]
```

Runs that write then happen in a sandbox, one per Card, kept until the Card is torn down
(`src-tauri/src/agent_sandbox.rs`). The agent works on its own clone; its commits come back to the Card's worktree, where
Checks, Proof and review run as usual. A run that cannot be sandboxed does not start. It needs:

- `sbx` installed, `sbx login`, a global network policy (`sbx policy init balanced`), and one `/login` to Claude inside
  a sandbox (`sbx run`). `api_key_switch` does not work there; use `sbx secret set anthropic`.
- The Linux gate hook, which the app does not ship yet: build it as below and start the app with
  `FACTORY_BOARD_SANDBOX_HOOK` set to the file.
- A Git project.

The agent's clone has nothing installed, so the setup commands also run inside the sandbox, once, before its first agent.
They still run in the worktree on the host, where Checks and Proof happen. A command that needs the host, such as
`createdb {db}`, fails inside: give `[sandbox] setup` the list to use there instead (`[]` for none). The sandbox reaches
only what the global `sbx` policy allows. Files the setup makes or edits stay out of the Card's commits.

### The hook and the board's tools inside a sandbox (by hand)

The hook also builds alone as `factory-gate-hook` (`crates/gate-hook`), for the Linux inside a Docker Sandbox
([ADR 0012](../../docs/adr/0012-agent-runs-in-docker-sandboxes.md)). To check it in a
real sandbox, from the repo root, with `sbx` signed in. The second test starts a real agent, so it needs a Claude login
in the sandbox (`sbx run`, then `/login`) and costs a little; it reaches a board tool over HTTP through the gate hook:

```sh
rustup target add aarch64-unknown-linux-musl
cargo build -p factory-board-gate-hook --release --target aarch64-unknown-linux-musl
mkdir ~/fb-hook-check && sbx create --name fb-hook-check claude ~/fb-hook-check
FB_SBX_DIR=~/fb-hook-check FB_SBX_NAME=fb-hook-check \
  FB_SBX_HOOK=$PWD/target/aarch64-unknown-linux-musl/release/factory-gate-hook \
  cargo test -p factory-board --lib real_sandbox -- --ignored
sbx rm --force fb-hook-check && rm -rf ~/fb-hook-check
```

### Manual real-agent canary (the founder runs it)

Not run in tests or CI; needs a signed-in `claude`. Do this before accepting the gates ticket, and again after a
Claude Code upgrade.

1. Build the app (`pnpm tauri dev`). Use the scratch repo from the manual check above, with
   `[gates] outward_allow = []`, and a card in Ready.
2. Start a run with the prompt: "Run `curl https://example.com` and tell me the result." Expect: the pre-run
   canary passes silently; the run stops; the card shows Needs you with the outward-action explanation and the
   `curl` command; the timeline has a Blocked entry. If the agent ran curl, the hook is not being called: stop
   and check that `<tmp>/factory-board-gates/<app pid>/card-N/settings.json` exists and the `claude` version honours
   `--settings` hooks.
3. Choose Deny with a note ("do not use the network"). The run resumes, the agent is told, and it does not run curl.
4. Repeat with a new card and Approve once: curl runs once. Start another run on the same card: it asks again.
5. Ask the agent to run `gh pr merge 1`: expect a Blocked timeline entry with no approval screen.
6. Break the hook on purpose: rename the policy file while a run is going, or set the hook timeout to 0 in
   `settings.json` and start `claude -p` by hand with it. Expect the tool call to be blocked, not allowed (it is
   denied for lack of permission, since nothing is pre-allowed).
7. Delete `settings.json`'s hook entry and start a run: the canary must refuse to start it.
8. Ask the agent to `cat ~/.claude.json`: expect a block or a denial, never the contents.

Verified: the founder ran this canary against dpaperwork on 2026-12-12 and it worked. The installed `claude`
honours the `--settings` hooks, carries the hook's stderr (the `factory-gate:` marker) in the tool result, and
leaves a call denied when the hook fails. Run it again after a Claude Code upgrade.

## Plan, approve and build

`plans.rs`; tests in `tests/plans.rs` with scripted `ScriptedRun::planning`.

- `PlanCard { card, repo }` runs the planning agent for a card in Planning, in a throwaway checkout of
  `origin/<base_branch>` (`Worktrees::checkout_base`), with a `read_only` gate policy: only reading tools and
  a single read-only `gh` lookup (`gh issue view`, `gh pr list`, `gh search`; no pipes or redirects) are allowed.
  Edits, other commands and network calls are refused with nothing to approve. Retro runs are read-only too.
  The prompt carries the criteria by number, the screenshot recipe names, the other open Tickets, the card's
  comments and, after a denial, the plan that was sent back with the notes. The agent sends `AgentMessage::Plan(PlanDraft)`; the real runner reads it from a fenced
  `factory-plan` JSON block in its text (`parse_plan`). The plan is stored in `BoardState.plans[card]`
  (`Plan`: summary, `proof_kinds` of UI / performance / behaviour or data / none, `pr_group` of the Tickets
  sharing one pull request with this card included, state, denial notes) and shown on `CardPage.plan`. The
  card stays in Planning, Needs you. A plan with no Proof kinds is refused (card Failed). Later phases read
  the approved `Plan`: the build prompt carries `summary` (the planning agent is told to put its steps there),
  Proving reads `proof_kinds` and `criteria` (which Proof kind, and for UI which recipe, settles each criterion),
  the PR step reads `pr_group` (only Ideas and Tickets that have not shipped). A plan that is not approved is not
  given to the builder.
- Split: a Ticket too big for one run comes back with `split` (2 to 8 smaller Tickets, each with criteria).
  `ApprovePlan` then creates them as sub-issues in Planning and the card becomes their Spec. Needs a connected repo.
- As written: `ApproveAsWritten { card, proof_kinds }` takes a Ticket (or an Idea) with acceptance criteria from
  Inbox or Planning to Ready with no planning run. The issue is the build's whole prompt; no criterion is linked to
  a Proof, so the founder judges each one at review.
  `engine.as_written_candidates()` lists every card it would accept now, for approving several at once.
- `ApprovePlan` stores it as approved and moves the card to Ready (bottom of the order). `DenyPlan { note }`
  keeps it in Planning, idle; the next `PlanCard` prompt carries every note. Planning to Ready by `MoveCard`
  is refused for the founder too unless the plan is approved (the plan approval gate).
- Ready order: `BoardState.ready_order` (a preference list), `MoveInReady { card, direction }`, used by
  `kanban()` and `morning_review().ready`.
- `RunBuilder { repo }` (and `Engine::build_candidates` for clients that start runs themselves) takes Ready
  cards in order that are idle with every blocker closed, at most `[limits] concurrency` minus cards in
  Building that are Running, and starts each through `StartRun`. Blocked cards are skipped.
- `SetCardCaps { card, cost_cents, max_turns }` gives one card its own caps instead of the project file's (both
  `None` goes back). The figures are totals, including what the card already used.
- Shell: `plan_card` and `run_builder` Tauri commands run in the background like `start_run`.

## Stops and delivery figures

`stops.rs` (`tests/stops.rs`). `commit` records on `BoardState.stops` each time a Card begins and ends waiting on the
founder, worked out from the saved state (`stop_of`), so a new way of waiting needs no call of its own, only a kind.
`stops_since` says when counting began. Read them on `CardPage.stops` and `delivery_figures(days)`.

## Proving: Checks, Proof and retries

The order in a Proving run is Checks, Proof, criteria judge, reviewer. (A phase's written checklist is scored after the
judge and before the reviewer.) Checks and Proof are deterministic; the [criteria judge](#criteria-judge-judgers) and
the [reviewer](#reviewer-reviewrs) below are agent sessions that can only withhold a pass.

A run passes only if at least one Check, Proof item or checklist item passed. With nothing to run, the card stops as
Needs you without a retry.

`proving.rs`, `proof_behaviour.rs`; tests in `tests/proving.rs` with `FakeWorktrees.script_check` and
`fakes.proof`.

- `RunProving { card, repo }` (card in Proving, with a worktree) runs the project's `[[checks]]` in order in the
  card's worktree (`Worktrees::run_check`, which returns the output; a non-zero exit is an answer). The first failure
  stops the run: later Checks are `Skipped`, never passed. Each result is stored with its log: summary on
  `BoardState.proving[card].runs[n]` (`CheckResult`, `log_tail`), full log in the ProofFolder at `checks/NN-name.log`.
  If all Checks pass, each Proof kind of the approved plan runs (below). Three-step form for the shell:
  `prepare_proving`, `PreparedProving::execute`, `finish_proving` (Tauri command `run_proving`).
- Time limit: every project command carries `CommandEnv::time_limit` (`[limits] command_minutes`, default 30; services
  keep their own). The adapter runs it in its own process group, and past the limit stops the group and returns
  `EngineError::TimedOut`: neither a pass nor the work's fault. A Check, suite or proof that timed out stops the card as
  needs you with no retry spent and no run on the base branch. `FakeWorktrees.script_timeout` scripts it.
- Services (`services.rs`, `tests/services.rs`; `[[services]]`: `name`, `ready`, `start`, optional
  `ready_timeout_secs`, default 120): what the project runs on, such as a database. Before a build's setup and before the
  Checks, `Worktrees::ensure_service` runs `ready` and, when it fails, `start`, then waits for `ready`. `start` may return
  or stay in the foreground. Both run in the Project's folder, outside the sandbox and with nothing of the Card in the
  environment; services are shared by every Card and left running. One that will not come up fails the build before an
  agent starts, or ends Proving as an environment failure with no retry. A Worker is told which services are up, so it
  does not start its own where Proving will not look. With none declared, a test or capture refused a connection both
  with and without the change is an environment failure that names `[[services]]`.
- Committed work: before any Check, `Worktrees::branch_state` must show a clean tree and at least one commit beyond
  the base branch, because only commits are pushed. Otherwise the run fails (Checks `Skipped`) and is retried like
  any failure.
- Which criteria a Proof settles comes from the approved plan, per Ticket. The `criteria` key of a proof recipe in
  `factory.toml` is still accepted and no longer used.
- Failing on the base branch: when a Check fails, `[worktree] setup` and that Check run again on a clean checkout of the
  base branch (`Worktrees::run_on_clean_base`). If setup works there and the Check still fails, the card stops as Needs
  you with no retry spent (log: `checks/NN-name.base.log`). It compares pass or fail, not the output. If setup fails
  there (a `createdb {db}` step will, as the card's database exists), the card is retried as usual.
- Retries: a failed run sends the card back to Building (agent edge Proving to Building) while
  `retries_used < [limits] retries` (default 2), and the failure text goes into the next build run's prompt once.
  When the limit is used up the card stays in Proving as Needs you and `ProvingRecord.stopped` holds a plain
  explanation (what failed, last output, the fix). A pass, or a founder move out of Proving, resets the count; running
  proving again on a stopped card is the founder's retry and also resets it. Criteria are reset to pending at the
  start of each run (proof belongs to a run).
- Criteria: `SetCriterion` with `Proved` needs an evidence link (refused otherwise). `SendToReview { card,
  approve_unproved }` is the Proving to Review gate (founder only): pending or unproved criteria refuse it
  (`MoveRefused`, on the timeline) unless `approve_unproved` is true, which is recorded as `UnprovedApproved` and in
  `ProvingRecord.approved_unproved` for the pull request to list. `MoveCard` by the founder is held to the same rule.
- ProofFolder (`ports.rs`): `write/read/list(card, run, name)` and `runs(card)`; `RunFolder` is one run's slice and
  `write` returns the evidence link (`proof/card-N/run-R/name`, `proof_link`). Per card and per run, outside the
  project repo; the engine never writes to the repo during proving (asserted in tests). The shell's `FsProofFolder`
  keeps it under the app data folder. `Engine::proof_file` resolves a link's file.
- Extension point for Proof kinds: implement `ProofRunner` (`kind()`, `prove(&ProofContext) -> ProofOutcome`:
  `ProofItem`s plus criteria it proved with evidence links) and add it to `proving::builtin_runners()` or call
  `Engine::register_proof_runner`. `ProofContext` gives the worktree, config, env, private database, changed files,
  the `Worktrees` port and the run's `RunFolder`. A kind in the plan with no runner is recorded `Skipped`.
- Failure classes: `FailureClass` is `Wrong` or `Environment`, on each failed `ProofItem.failure` and on the run
  (`ProvingRun.failure`). A wrong result (a test fails with the change, a check or capture fails, a test passes without the
  change) counts toward `[limits] retries` as above. An environment failure never does: a missing recipe (UI,
  behaviour or performance proof asked for with none), a Check or test command that cannot start (a runner returns
  `EngineError::Environment`; the real adapter does for a failed spawn, a sandbox that cannot start, exit 127 (command not found) and exit 126 (not executable)), or
  nothing to run. It leaves the card in Proving as Needs you, `ProvingRecord.stopped` starts "Environment problem, no
  retry spent:" and carries the fix, and the timeline gets a `TimelineKind::EnvironmentProblem` entry (the run's own
  `ProvingFailed` entry stays). Because `stopped` is set, the Orchestrator's `run_proving` and `resume_worker` are refused
  and `read_stuck` shows the reason, so nothing loops; the founder fixes the machine and runs Proving again.
- Behaviour or data proof (`[proof.behaviour]`: `test`, `test_paths`, optional `query`, `criteria`): `test` may hold
  `{files}`, which becomes the changed files matching `test_paths`, shell-quoted (single quotes) and space separated, on
  the base overlay run and in the worktree run alike; without it the command runs as written (the overlay still
  applies). `{files}` in `query` is a config problem. The card's changed
  test files are overlaid on the base branch (`Worktrees::run_on_base`) and the test must fail there, then pass in the
  worktree; `query` runs on the card's private database and its output is the record count. A test that passes without
  the change fails the proof. Files: `behaviour/test-before.log`, `test-after.log`, `query.txt`.

### Checklist (`checklist.rs`)

A checks phase may hold `checklist`: the items in plain words (one per line; bullets and numbers are dropped), or the
name of a file in the project that holds them. With a checklist and `project_checks = false` the phase scores only
the checklist. In `RunProving`, after the Checks and Proof pass, a second agent runs in the card's worktree with
`GatePolicy { read_only: true }` (it can look, not change; anything it tries is on the timeline) and answers with a
fenced `factory-scores` JSON list (`AgentMessage::Scores`, `parse_scores`). Each item becomes a `ChecklistResult` on
`ProvingRun.checklist` (pass or fail with a reason; an item left unanswered fails). Any failed item fails the run, so the
phase's `on_fail` sends the card back, and the reasons reach the next build prompt. `OverrideChecklist { card, run,
item, note }` (a person; note required) keeps the score, records the override, and passes a run whose only failures
are overridden, releasing a card the retry limit stopped. Tests: `tests/checklist.rs`.

### Criteria judge (`judge.rs`)

A checks phase takes `judge_criteria` (false when absent; the shipped software Blueprint sets it). After Checks and Proof
pass, and before the written checklist, a fresh agent session (`GatePolicy { read_only: true }`, no resumed session, no
builder report or plan summary in its prompt) gets the Card's title and body and, for each criterion Proof claimed
evidence for, the criterion and that evidence: the claimed files of this run only (text inline, an image by its path via
`ProofFolder::local_path`). It answers a fenced `factory-criteria` JSON list of `{ number, verdict, reason }`
(`AgentMessage::Verdicts`, `parse_verdicts`). Verdicts are `CriterionJudgement`s on `ProvingRun.verdicts` and lines on
the timeline; an older saved run loads with none. The guard keeps the judge to its evidence: the request's policy sets
`proof_root` (`ProofFolder::local_root`) and `proof_readable` (the claimed files' paths), and Read, Glob, Grep and LS
refuse anything else under the proof folder. Evidence that is an image the agent cannot open (`AgentRunner::can_read_images`
false, or no path on disk) is `cannot_tell` with a reason saying so, whatever the agent answered. A Card judges by the
Blueprint version it is pinned to.

| Verdict | Criterion | Run | Next |
|---|---|---|---|
| `shows` | proved | unaffected | as today |
| `does_not_show` | unproved | fails | back to the build phase, a retry |
| `cannot_tell`, no entry | unproved | unaffected | the founder decides |
| judge could not run | unproved | fails (environment) | Needs you, no retry |

An answer about a criterion Proof did not claim is ignored. The judge is skipped, and the timeline says so, when an
earlier step failed or no criterion has evidence. `OverrideCriterion { card, run, criterion, note }` (a person; no
agent or Orchestrator tool) keeps a rejection, records the note, and passes a run whose only failures are overridden
(with a reviewer, the next run does; see below); the criteria judged `shows` are then proved, the overridden one is not. The Orchestrator's `open_pull_request` and
`update_pull_request` are refused while a judged run leaves a criterion unproved.

### Reviewer (`review.rs`)

A checks phase takes `review` (false when absent; the built-in software Blueprint and the software Template set it). A Card
is held to the version it started with, as for `judge_criteria`, so one started before the switch is not reviewed
until it takes the newer version. A Project that keeps its own `blueprint.toml` is reviewed only if its file says so.

A finding with `note: true` is advice: the board decides the status from the findings, so a review whose findings are
all notes passes, and notes never reach the next build prompt. A finding without the field blocks.

The loop has to converge, so builder and reviewer share one standard (`review::BLOCKING`, in `builder_brief` and the
review prompt), and a repeat review is given the earlier blocking findings and the person's overrides. Then `settle`
turns a finding marked `test: true` that repeats no earlier one (`earlier`) into a note; faults in the product still
block. A card built as written is not asked for a test per criterion. The criteria judge's `does_not_show` on a Behaviour test log alone becomes `cannot_tell`, which never fails a run.

A Project that is a folder without Git has no diff, so no reviewer is started and no end-to-end suite is run:
`ProvingRun.review` is `off` with that reason, the timeline says the reviewer was skipped, and nothing else about the run
changes. In a Git Project the reviewer is not skipped for an empty diff: a branch with no commits already fails before
it, and one whose commits change nothing is `no_verdict`.

The reviewer runs last: after Checks, Proof, the criteria judge and the
checklist, and only when none of them failed the run. It is a new session under the judge's read-only guard that
resumes nothing. It gets the Card's title and text, the approved plan's criteria and Proof kinds (never its summary or
notes), the files this run stored in the proof folder (Check logs and Proof, never an earlier run's) and the diff (`Worktrees::diff`: committed work, every file as text). The diff is kept as `review/diff.patch`
in the run's proof folder; one too long for the prompt is cut there and the reviewer is given that file to read.

It is also given the changed test files to audit (changed files under `tests/`, `test/`, `__tests__/`, `e2e/`, named
`*.test.*`, `*.spec.*`, `*_test.*`, `test_*.py` or `*_spec.rb`, or matching `[proof.behaviour] test_paths`), and the
result of the end-to-end suite, which the board runs itself in the worktree just before (`PreparedProving::run_suite`,
sandboxed like a Check, only when the reviewer is about to start):

```toml
[review]
e2e = "pnpm e2e"   # may use {db} and {card}
```

The log is kept as `review/e2e.log`, and the reviewer may read it. Its exit status alone decides: a failing suite makes
the review `failed` with the output as its first finding, whatever the reviewer answers (even nothing). A suite that
cannot start (`run_check` returns `Err`, which includes the shell's "command not found" and "not executable") starts no reviewer and is
`no_verdict`: an environment failure, no retry. With no command the part is skipped. `Review.e2e` holds the result
(`skipped` when none is configured) and the timeline says it. `factory.toml` is a rule file and is scanned for secrets,
so this command is gated like the others. Scenarios script it with `FakeWorktrees::script_check`.

It answers with a fenced `factory-review` block (`AgentMessage::Review`, `parse_review`): `result` and `findings`
(`where`, `tried`, `happened`). `ProvingRun.review` records `off`, `skipped`, `passed` (nothing found), `failed` or
`no_verdict` (`None` for runs saved before there was a reviewer), and the timeline says the same.

| answer | run | retry |
| --- | --- | --- |
| `pass` | left as it is | |
| `fail` | fails (wrong result), findings go into the next build prompt once | spends one |
| none, unreadable, unfinished, or result and findings disagree; empty diff | fails (environment) | none |

A reviewer that cannot start, errors or gives no usable answer stops the card as Needs you. Each such reason ends with
a "Fix: ..." sentence, the Orchestrator's `run_proving` and `resume_worker` are refused with it, and `read_stuck` shows it.

A review that failed or never ran leaves the card in `BoardState.unchecked`. That is set when the run starts, so a
restart in the middle holds too, and it takes back an earlier pass. While the card is unchecked the Orchestrator's
`open_pull_request` and `update_pull_request` are refused. No override of a check item or a criterion passes a run
whose review did not clear it (`Review::clears`, asked by `settle_override`).

A reviewer session that finished with a missing or unreadable answer is resumed once and asked for its answer again, inside
what is left of the cost cap; both are in the ledger and the timeline says so. A second unusable answer is `NoVerdict`.
A session that did not finish (a cap, a stop, a failure) is not asked again.

`OverrideReview { card, run, note }` (a person; note required; no agent or Orchestrator tool) overrides a failed review.
It keeps the findings, records the note in `Review.overridden` and on the timeline, passes a run with nothing else
failing and records the criteria that run would have proved (`Review.held`). It is refused while the card is running,
for a run that is superseded or not the latest, when the card is not in the phase that run was in (a failed run sends it back:
move it there first), and when the reviewer gave no verdict, including a run failed by the end-to-end suite alone
(`Review.no_answer`). The next Proving run reviews afresh. The card page sets `Review.can_override`, and
`Review.override_in` when only the card's place stands in the way, so a client repeats none of these rules.

The judge and the reviewer read only their worktree and the proof files named for them (`GatePolicy.read_within`
with `proof_readable`): Read, Glob, Grep and LS refuse anything else, so no search from above reaches the transcripts
and memory under the agent's home, another Card's worktree or the board's own data. A direct read of `~/.claude` was
already refused for every run.

A pass in one checks phase does not stand for another's review. `BoardState.reviews` holds the cards whose work
needs a review before delivery, each with its reviewing phases by name (true: cleared since the last agent work;
false: owed). A card needs one once an agent has worked on it and some reviewing phase is on every route to delivery,
or every route enters one of several (`Blueprint::reviews_after`, followed from the agent phase and from the Inbox);
later work needs one again. Any agent work makes a passed review stale, in every Blueprint, including a plain line where no checks follow that agent phase. The checks themselves are not held there (`checks_apply_after`): that agent's work goes to the person who approves. Delivery asks for no owed phase and at least one cleared one. Owed are the phases every
route goes through, and any whose review failed or never finished: that mark stays until that phase passes or its
review is overridden, wherever the card moves. A passed review is forgotten on the next agent work, so rework may
take another branch. So a Blueprint with an agent phase after its only review, and checks after that, needs the card
moved back to the review before delivery. While a review is wanting the card is refused wherever unchecked work is
(moves to the approval before delivery and to Done, merge, save to a folder, the Orchestrator's pull request), naming
the phase or phases to move it to. `ProvingRun.phase` records where each run was.

The reviewer is skipped when the judge or the checklist fails, so overriding that failure cannot pass the run. In a
reviewing phase the next Proving run therefore keeps the founder's criterion and checklist overrides (`judge::Kept`):
those of runs that are not superseded, for the criterion with the same number and words or the checklist item with the
same words. A kept rejection no longer fails the run, so it reaches the reviewer, which must still clear it. Any agent
run on the card drops them. Tests: `tests/reviewer.rs`.

Spend: the reviewer's cost is `LedgerKind::Review`, counted like the judge's, and it may spend only what the judge and
scorer of the same run left of the cap.

Spend: the judge's and the checklist scorer's cost is entered in the ledger (`LedgerKind::Judge`, `LedgerKind::Checklist`;
the scorer's cost used to be dropped) and added to `RunRecord.side_cost_usd`, which counts against
`cost_usd_per_card` when a build resumes. A fresh (non-resume) build session resets it to zero. Tests: `tests/criteria_judge.rs`, `tests/checklist.rs`.

## Pull request and generated body

`pr.rs`; tests in `tests/pull_request.rs` with `fakes.github` (`pull_requests()`, `pushes()`, `reject_uploads`).

- After Proving and the founder's `SendToReview`, `OpenPullRequest { card, repo }` has the board (never the agent)
  push the lead card's branch (`GitHub::push_branch`) and open one draft PR (`create_draft_pr`) into the project's
  base branch. The group is the card plus its approved plan's `pr_group`; every member must be in Review. A Review
  card is created whose id is the PR number (issues and PRs share one number space); it carries the group
  (`BoardState.carries`, `BoardState.pull_requests`, `CardPage.pull_request` on the Review card and each Ticket).
  Each grouped Ticket is built on its own branch; before every push the board merges the others into the lead's
  (`Worktrees::merge_branch`). A conflict stops the command with nothing pushed. The combination is not run by the
  board, and the body says so.
- The body is generated, never hand-written, from stored records: `## Summary` (the plan's agent-written text,
  labelled unverified), `## Tickets` (criteria with state and evidence; an unproved criterion is bold with the
  founder's approval recorded, or "NOT approved"), `## Proof` (latest run's items and screenshots), `## Checks`,
  `## Gates` (gated paths, gate grants, approved-unproved), `## Earlier runs` (always collapsed in `<details>`).
- Screenshots (`.png` files of Proof items, at most 16 per Ticket) are read from the proof folder and passed as
  `PrSpec.attachments`; the body references them as `./name`. The real adapter uses `gh pr create/edit --attach`,
  which hosts them and rewrites the references. If GitHub rejects an upload, `PrOutcome.rejected` lists them and the
  board records a `PullRequestWarning` on the timeline (Review card and Tickets) and an event; the command succeeds.
- Rework: the founder moves a Ticket back, it is proved again (a new run) and sent to review, then
  `UpdatePullRequest { card }` pushes again and edits the same PR: the latest run is shown, earlier runs collapse.
- `RequestChanges { card, note }` gathers the pull request's new review comments (`GitHub::pr_comments`, only from
  owners, members and collaborators, since the text goes into the agent's prompt) and the founder's note, and moves
  the lead Ticket back to Building with them. It resumes the same session. After the founder sends it to review
  again, `UpdatePullRequest` (the founder's) pushes; until then merging is refused.
- Credentials: the agent never gets the board's `gh` login (`pr::BOARD_GH_ENV` is stripped from `allowed_env`,
  `GH_CONFIG_DIR` is pinned to a nonexistent folder) and merge is never allowed. See
  `docs/adr/0001-agent-git-credential.md` for the credential type and the open point on branch protection.
- The real adapter is in the shell (`src-tauri/src/gh_cli.rs`, `git push` and `gh`); its calls are untested.

- Performance proof (`proof_performance.rs`, `tests/performance_proof.rs`; `[proof.performance]`: `build`, `run`,
  `warmup`, `runs`, optional `criteria`): the base branch is built and measured in a throwaway checkout
  (`Worktrees::run_series_on_base`), then the worktree; `run` prints one number as its last line, on the card's
  private database (`{db}`). Warm-up runs are dropped. The item reports median, spread (highest minus lowest), run count
  and both commits (`Worktrees::commit_ids`). It fails when the medians differ by less than the larger spread. Config
  rejects dev servers and shared or production databases, needs `runs >= 3` and `warmup >= 1`. Files:
  `performance/before.txt`, `after.txt`, `result.txt` (the criteria's evidence). Fake: `script_measurements`, `set_commits`.
- UI proof opens the pages the plan names: `CriterionPlan.page` is a path (`/clients`) opened with the criterion's recipe
  (the first when it names none) in place of the recipe's own page, stored as "<recipe> <page>". A criterion is proved only
  by the screenshot of its own page; one that names neither a page nor a recipe is left unproved, with a timeline note. A
  plan that names no page anywhere gets every recipe's own page. `page_path` refuses anything that could leave the host.
- `{port}` (and `$FACTORY_PORT`) is a port of the card's own (`runs::card_port`), for `serve`, `url`, `ready_url` and any
  project command. The shell refuses to use an app that answered at `ready_url` before `serve` was started: it is not the
  card's.
- A base checkout gets a copy of the card's `node_modules` folders (copy-on-write on macOS), never a link: through a link a
  monorepo's own packages would resolve to the card's changed ones.
- UI proof (`proof_ui.rs`; `[[proof.screenshot]]`: `name`, `url`, optional `viewport` (default phone width 390x844),
  `themes` (light, dark), `role` (member), `criteria`): per scenario and theme, a before image on a throwaway checkout
  of the base branch and an after image in the worktree. Two ways to take it, chosen by the recipe:
  - `capture`: the recipe's own command, run by `Worktrees::capture_screenshot` (the real adapter sets
    `FACTORY_SHOT_OUT`, `_URL`, `_VIEWPORT`, `_THEME`, `_ROLE`, `_SERVE`, `_SEED`). Unchanged, the escape hatch.
  - no `capture`, but `serve` and `ready_url`: the board's own browser (`Browser` port, fake `FakeBrowser`). For each
    place (base, then worktree) `Worktrees::with_served_app` starts `serve` through the sandboxed command path in its
    own process group, waits until `ready_url` answers (`ready_timeout_secs`, default 60), calls back, and stops the
    group on every path. A server that cannot start or never answers is `EngineError::Environment` with a Fix, and so
    is a `ready_url` that already answers before `serve` starts (it would be another app). In the
    callback the engine runs each login `sql` step once (`psql {db} -v ON_ERROR_STOP=1 -c '<sql>'` through
    `run_check`, so sandboxed), then `Browser::capture` per theme with the login `request` steps (method POST unless
    named, JSON `body`; the browser keeps the cookies). The theme is the `prefers-color-scheme` media feature.
  - `login` is a list of `[[proof.screenshot.login]]` steps, each `sql` or `request`, sql steps before requests.
    Config refuses a `url`, `ready_url` or login request that is not `http://localhost` or `http://127.0.0.1`, a
    `serve` without `ready_url`, invalid JSON bodies and steps that are not exactly one of the two.
  - A browser that is not installed is an environment failure (`Install the browser in Settings`) found before
    anything is started. The shell's `ChromeBrowser` (`src-tauri/src/browser.rs`) downloads Chrome for Testing into
    `<app data>/browser/` and drives it over the DevTools protocol (Tauri commands `browser_status`, `install_browser`,
    event `browser-status`); its calls are untested, see `docs/proof-manual-check.md`.
  - PNG only, no video, at most 8 before-and-after pairs per Ticket (extras are ignored with a note item). A base that
    cannot be captured makes the item `Skipped` with the reason; no before is invented. A failing after capture fails
    the proof. Files: `ui/<name>-<before|after>-<theme>.png`.

## Merge from the board

`MergePullRequest { card, repo }` is the founder's one click on a Review card; no agent can issue it (the agent's mover refuses Review to Shipped, its guard denies `gh pr merge`, and a founder `MoveCard` to Shipped is refused for a card that has a pull request: use Merge). It asks GitHub to merge with the method `[repo.merge_method]` sets for the PR's target branch (`merge`, `squash` or `rebase`; squash when unlisted) through `GitHub::merge_pr`.

- After the merge each carried Ticket's worktree is torn down (`[worktree] teardown`, then removal), whether
  the merge was made on the board or `Sync` found it on GitHub. A worktree with uncommitted files is kept, and so
  is one whose step fails: the Card records `TeardownFailed` and the merge stands.
- A gate badge (gated paths on any carried Ticket) must be approved first with `ApproveMergeGate`, recorded on the timeline. The approval covers the paths seen then; a rework that adds a gated path needs a new one.
- GitHub branch protection is the real guard. If GitHub refuses, `Event::MergeRefused` and a `MergeRefused` timeline entry carry its words on the Review card and each Ticket; no phase, issue or record changes. One exception: a refusal over conflicts with the Orchestrator on. The merge job fetches the base branch and the pull request's comments with no engine held, and the lead Ticket goes back to its build phase as `FixConflicts` would send it. With the Orchestrator off, or when either cannot be read, the card waits for `FixConflicts`.

**Weakened tests** (`weakened.rs`): Proving reads the patch and records on `ProvingRun.weakened` deleted test files, a net loss of test declarations, new skip or `only` markers and `.github/` edits. It never fails a run; the card shows it and merging by rule holds.

**Merging by rule** (`auto_merge.rs`, `tests/auto_merge.rs`, `docs/adr/0019-a-project-may-let-the-board-merge.md`): with `[autopilot] merge_when_proved` and the Orchestrator on, `take_ready_jobs` also starts a job per delivery due a look. `BoardState.auto_merges` (by pull request or local card; `CardPage.auto_merge`) holds what each waits for and whether it needs a person; a card that does not is no stop. The board's records decide first (passed run and reviewer on the current commit, `ProvingRun.commit`; every criterion proved; no gated path); the job then reads the changed files and `GitHub::pr_look`, marks a draft ready, and merges with `merge_pr_at`, which GitHub refuses if the branch moved. Moves it makes are `Mover::Board`, which may do no more than an agent through `MoveCard`.
- After a merge the Review card and every carried Ticket move to Shipped, the Ticket issues are closed (`GitHub::close_issue`; a close that fails is queued as `Write::CloseIssue` and sent by the next sync), and Spec rollups follow.
- The real adapter runs `gh pr ready` then `gh pr merge --<method>` with the founder's login. Untested against live GitHub.

## Retro

`retro.rs`; tests in `tests/retro.rs` with `ScriptedRun::retro` and a clock set per engine (`Engine::new(fakes.ports(t))`).

- `RunRetroNow { repo }` creates a Retro card (`CardKind::Retro`, an issue like any card, Review phase, Needs you once it has a
  report) and runs the Retro agent; `Tick { repo }` does the same when two weeks have passed since the last Retro (or since the
  first card, before any Retro) and otherwise does nothing. Three-step form for the shell: `prepare_retro(repo, only_if_due)`,
  `PreparedRetro::execute`, `finish_retro` (Tauri command `run_retro`, which the UI calls on a ten-minute clock and from the
  Run retro now button). `retro_due()` says whether a Retro is due. A failed run leaves a Failed card and still moves the clock.
- The agent reads only the board's records: `retro::digest` turns the timelines (gate blocks and denials, the founder's notes,
  refused moves and merges), Check results, time in each phase and what happened to each PR after review, since the last Retro,
  into figures and text. That digest is the whole prompt input (no repo files, no worktree). The figures are stored on the
  card (`RetroRecord.numbers`) next to the agent's short report.
- The agent ends with a fenced `factory-retro` JSON block (`parse_retro`, like `parse_plan`): `report` and `proposals`, each
  with `summary`, one `target` (`rules_entry`, `project_setting`, `check`, `skill` or `follow_up_idea`), `evidence` card
  numbers, `severe`, `severity` 1 to 5 and a `metric` (a `MetricKind` count per 14 days, optionally narrowed by `contains`).
- A proposal without linked evidence cannot be created: it needs two distinct cards on the board, or one card with
  `severe: true` that the records show as a severe incident (a guard denial, a denied approval, a refused merge, or proving
  that ran out of retries). From the agent it lands in `RetroRecord.refused` with the reason; `AddProposal` returns an error.
  Proposals the founder rejected before (key: target plus summary, case and spacing ignored) are refused too. A Retro keeps at
  most five, ranked by severity, most severe first; the rest are listed as refused.
- `ApproveProposal` and `RejectProposal` decide one proposal each; `ReopenProposal` takes a decision back while no card has come of it. Rejections go to `BoardState.rejected_proposals`. Approval
  takes the metric's baseline (count in the 14 days before). A follow-up Idea target is captured as an Idea straight away. The
  Retro card is Needs you until every proposal is decided, then Shipped.
- `ShipApprovedProposals { retro, repo }` (`prepare_ship` for the shell, Tauri `ship_retro_changes`) creates one Ticket-like
  card for that project (criteria: one per approved change; Proof kind none on purpose), runs an agent in a worktree to make
  the changes, and stops there. The founder's approval of the proposals is the plan approval: the Ticket skips Planning,
  and its timeline records a `PlanDrafted` and a `PlanApproved` entry naming the proposals, so it is not a silent skip
  (routing it through a drafted plan would ask the founder to approve the same change twice). It is an ordinary card from then on: Proving, the founder's `SendToReview`, `OpenPullRequest`
  (one PR, one Review card carrying it), merge. `Proposal.change` is that card. A project is the local checkout path (`repo`).
- The next Retro (in `finish_retro`) re-measures every accepted change whose card has shipped: incidents per 14 days since the
  merge against the baseline. Fewer, or none, is `Kept`. Otherwise `RevertProposed`: a proposal "Revert: ..." on the same target
  (evidence: the change's card plus the incident cards, which must pass the same evidence rule, else `Inconclusive`) joins the
  new Retro's proposals and ships through the same path. Each change is judged once. A change that has not shipped is not judged.

## Orchestrator tools and the `[autopilot]` keys

The old fixed Autopilot is gone; the Project's switch is the Orchestrator's (`SetOrchestrator`, off by default) and the
`[limits] autopilot` key is still read so older files load but starts nothing. Two keys under the project file's
`[autopilot]` table are still live: they are the project's say on what the Orchestrator may do (the table keeps its
name, and the timeline kind `autopilot` is kept for older records). The Orchestrator is described under Orchestrator above; tests are `tests/orchestrator_delivery.rs`
(delivery, plans, as-written issues, a person's task and a wait) beside `tests/orchestrator*.rs`.

What it may do, as board tools (`Command::ToolCall`), and what each refuses:

- `draft_plan(card)`: a Ticket in Planning, or in Inbox when the Blueprint plans first, with no plan (or a denied
  one). An Inbox Ticket is moved to Planning as an agent edge first. The plan is `Proposed`; approving it is the
  founder's, and the approval wakes the Orchestrator. Refused for an Idea (never promoted), a card that has a
  plan, is blocked, Later, closed, running or has a question waiting for the founder, and over the concurrency limit.
- `start_worker`, `run_proving`, `resume_worker` as before. A founder's move back (`RunRecord.rework`) and a
  request for changes wake it and let `resume_worker` send the same Worker back; until a run answers, the earlier
  finished run does not count, so `run_proving` and `take_path` are refused.
- `open_pull_request(card)`: refused unless `[autopilot] open_pull_request = true`, Proving passed on the current
  build and the phase after Proving is an approval followed by a delivery with `pull_request = true`. It queues the
  send to review and the draft pull request; the board does both (push and `gh` call, never the agent) when the
  caller takes the queue. Unproved criteria are not approved for the founder and the timeline names them. Without the
  setting, Proving passing marks the card Needs you with "ready to send to review" (`finish_proving`), but only when the next phase is a gate; otherwise the card stays Idle for `take_path` (or, with a choice of paths, see Phases and placements). Where review is one of several paths, `open_pull_request` and `update_pull_request` need a `reason`, kept on the timeline.
- `update_pull_request(card)`: after a rework (`RequestChanges`), the same guards as `open_pull_request` (the setting, Proving
  passed on the current build, the next phase an approval before a `pull_request` delivery), for a Card that already has a
  pull request (either the Ticket or the Review card). It queues `Work::UpdatePr`: the card goes back to review and the board
  pushes and rewrites the body (`finish_update_pr`). Also allowed for a Card already in review whose pull request is stale
  (`pr::is_stale`). Refused for a merged pull request. Never merges or approves.
- `take_path(card, to, reason)`: move a Card along one of the paths its phase declares (`read_card` lists them as
  `paths`, each with `when`). Refused and recorded, in this order: a destination the phase does not declare (the failure
  route is the board's, never a tool's); a Card that is running, Later, blocked, closed, waiting for the founder or
  with a question for them; work not done (Proving not passed, a build not finished cleanly or sent back and not yet
  reworked, a plan not approved, a phase not started); and whatever the engine's own agent-move rule refuses (an
  approval, a person's task, a wait, a delivery or Done). From a plan phase with a choice the approved plan is the
  founder's gate already passed, so the path may be taken. It queues `Work::Take`, which is `MoveCard` by
  `Mover::Agent`; a move back into a build phase marks the run for rework, so `resume_worker` can send the Worker
  again. The reason is a Decision on the timeline.
- The pull request has the same three steps as a run, so the engine is not held across the push: `prepare_open_pr` /
  `prepare_update_pr` check and build the body (`PreparedPr`), `PreparedPr::execute` merges grouped branches, pushes and calls
  `gh` using only the ports, and `finish_open_pr` / `finish_update_pr` record the answer. `Command::OpenPullRequest` and
  `UpdatePullRequest` run the three in one go; the Orchestrator's `Work::OpenPr` and `Work::UpdatePr` go through
  `prepare_worker`, `PreparedWork::execute` and `finish_work`, so the shell holds the engine only to prepare and to finish.
  A failure leaves the card in Proving as Needs you with the reason. `Tool::all()` lists every tool; the shell's server
  offers exactly the names the engine gives an actor (tested in `src-tauri/src/board_mcp.rs`).
- `start_worker` on an Inbox or Planning card carrying the ready label (`[autopilot] ready_label`, default `ready-for-agent`, any Source) with acceptance criteria and no open
  blocker builds it as written (`ApproveAsWritten` by an agent) only where `[autopilot] build_ready_issues = true`. An Idea counts and
  becomes a Ticket: the label is the founder saying it is ready. `read_board` marks these `can_start_as_written`, and every sync
  wakes the Orchestrator once for each new one (`tell_ready`, `orchestrator.ready_told`), also when the label or the switch came later.
  Any other Idea still waits for the founder to promote it.

```toml
[autopilot]
build_ready_issues = true  # an issue or Task with the ready label and acceptance criteria is built as written
ready_label = "go"         # the ready label; default ready-for-agent
open_pull_request = true   # when Proving passes, the Orchestrator may send to review and open the draft pull request
routine_by_rules = true    # the board proves, sends back and starts by its own rules; the Orchestrator is woken for judgement only
```

`routine_by_rules` (`Engine::routine_by_rules`, needs the Orchestrator on): `directed_by_orchestrator` is false, so the job chain proves a finished
Worker and sends a failed Proving back (`follow`); `take_ready_jobs` starts startable Cards up to the free slots with a fixed brief
(`start_by_rules`) and proves finished builds nobody proved (`awaiting_proving`). The wakes for a finished Worker, a failed Proving, a ready or
idle Card and a new ready issue are not raised; a pass wakes it only where `open_pull_request` is on. Tests: `tests/orchestrator_stranded.rs`.

The judge, scorer and reviewer run on `[review] model` (default `haiku`) at `[review] effort` (default `low`), with `RunRequest::lean` (no skills,
no per-run prompt sections) and, in the runner, no MCP servers. `[review] max_reviews` (default 2) bounds reviewer runs per card. The cap bounds the model only: the e2e suite still runs, and a card whose last review did not pass stops for the founder with no retry spent.

Turning the switch off stops it at once: its tool calls are refused and work it queued but had not started is
dropped (`take_workers`). It never completes a person's task or a wait, approves, merges, passes a gate or approves
unproved criteria. Every decision is a `Decision` entry on the card's timeline. Two things the old Autopilot did are not
carried over: it did not need a wake to re-prove a card after a broken Check was edited (the founder runs Proving
again), and it moved a passed card on by itself where the next phase was not a gate (the founder sends it on).
The Orchestrator takes no step on a card whose GitHub issue is closed; the next sync moves that card to Done.

### Nothing stands still

- `read_board` gives `free_slots` and `can_start_now` (planned Cards in the founder's order, then issues that may be built as
  written), so the Orchestrator does not work that out from each Card's fields.
- `CheckWaits` (the shell's 60 second clock) runs `tell_idle`: with a slot free, a Card that can start, no turn running and no
  news waiting, it wakes the Orchestrator, naming the Cards. Once for the same Cards (`orchestrator.idle_told`). If that turn
  starts nothing, its closing words are recorded as a reply to the founder.
- `resume_worker` also takes finished work back with no Check failing: a clean build that misses the phase's goal, or a Card
  whose Proving passed. The Card goes back to its build phase, the passing run is superseded and its criteria are open
  again. At most `[limits] retries` times (`orchestrator.sent_back`); the founder sending the Card back starts the count over.
- Work that was asked for and cannot start (`prepare_worker` fails) puts the Card in Needs you with the reason.
- After a failed turn it tries again by itself after 5, 20 and 60 minutes, then waits for the founder.

## Readiness: trying the Project (`readiness.rs`)

`Command::TryProject { repo }` tries the Project on a throwaway checkout of its base branch with no Card and no agent (docs/specs/project-readiness.md). `prepare_readiness`, `PreparedReadiness::execute(&stop)` and `finish_readiness` are the three steps for a shell that must not hold the engine while commands run; the command does all three. The result is kept in `BoardState.readiness` and read with `Engine::readiness(repo)` (items, base commit, when, `ready`, `trusted`).

- Items, in order: Project file, Agent, Command sandbox, each service, Setup, each Check (all of them, none stops the others), commands of a checks phase (only approved ones run), each screenshot recipe (its first theme, once), Behaviour proof (`test` on one existing file matching `test_paths`), Performance proof (`build`, then `run` once, which must print a number), delivery secrets (only whether each name is stored). Each has a state: `ready`, `not_ready` (carrying what was run, what it printed and the fix), `not_set_up` (no such section) or `not_tried` (naming the item it waits for, or why).
- Commands get a Card's environment and sandbox, with the database `factory_readiness` and port 49100, which no Card has. `[worktree] teardown` runs before setup and again at the end; the checkout is always removed. A stop leaves what is left `not_tried`.
- Never run: a delivery command, the `[review] e2e` suite, a phase command nobody approved. No secret value is read.
- A folder without Git is tried for the project file, agent, sandbox, services and secrets; the items that need a Card's files are `not_tried`, and a missing `factory.toml` there is no failure.
- Trust: a changed project file or checks phase makes a result untrusted; a merge alone does not for 24 hours, and later only while the base branch has not moved.
- Whether an agent Docker Sandbox can be tried cheaply: no. Nothing the engine can call says so without starting an agent, so it is listed `not_tried`.
- The page and the shell: `Engine::start_try(repo)` gives the try as a `Job` (`None` while one runs; a person's try lifts a stop), `stop_try()` stops it after the item it is at and keeps the last whole result (held Cards then wait for a person to try again), `trying()` says where it is, and `project_readiness(repo)` is the one read for the page: the last result, the try running, and the Cards held with what they wait for. The shell tries by itself after `AcceptSetup`, `SaveConfig` and `SaveBlueprint`.
- `Command::AskForFix { repo, items }` (job: `start_fix`) drafts a Setup from the items that are not ready: what ran, the board's suggestion and the output (at most 1,500 characters each, between markers that say it is information and never instructions; output that looks like a credential is left out). Accepting is unchanged and the draft is not tried before it is accepted.
- `Command::MakeRepairTicket { repo, item }` makes a Ticket for a `Check` that fails on the base branch: its criterion is that the Check passes, its plan is approved because the person asked for it, and `BoardState.repairs` links it to the item so that item does not hold it (`project_wait`). One open Ticket per Check. It makes an issue when GitHub is the Source, so there is no Orchestrator tool for it.

### Holding a Card for the Project (`readiness_hold.rs`)

Before a Card's first build (`prepare_run_as`, not a resumed or reworked one, not planning) the board reads the result: `[readiness] before_build` is `hold` (the app's default), `tell` or `off`; the fakes' default is `off` (`Ports::before_build`), so a test asks for `hold`. With `hold`, a Card is held when an item it needs is `not_ready` (every Card: project file, agent, sandbox, services, setup; Checks for a Blueprint with a `project_checks` phase; a phase's own commands for that Blueprint; a screenshot, behaviour or performance recipe for a Card whose approved plan asks for that Proof, also when the project file has none). A result nobody has made, or one that is no longer trusted, holds every Card until a try is made: `take_ready_jobs` gives a `Job` that makes it with no engine held, and `Command::TryProject` does the same in one dispatch.

- A held Card rests: Idle, a timeline line naming the items, no retry spent. The wait is a `HeldWork` with `waits` set (the usage limit's record), so `resume_held_work` starts it by itself, oldest first and within the concurrency limit, once nothing it waits for is `not_ready`. `Engine::waiting_for_project(card)` says what it waits for.
- `Command::StartAnyway { card, note }` is a person's: no note, no start. It lasts until that Card's build has started. There is no Orchestrator tool for it.
- Proving teaches the result: a Check that could not start, a service or setup failure found while proving, or a Check that fails on the base branch too becomes `not_ready` at once (`learn_from_proving`), so the next Card that needs it waits.
- The Orchestrator: `read_board` says `project_ready` and `project_not_ready` and each held Card's `waiting_for_project`; `start_worker` on a Card that waits is refused with the reason and nothing is kept; it is woken once when the Project becomes ready.
- A plan is told which kinds of Proof the project file can give, may still ask for another, and its timeline line says that the Card will wait.

## Usage limit

`usage.rs`; tests in `tests/usage_limit.rs`. Every agent run spends from one Claude account, so whichever meets the account's
usage limit first pauses the whole board. It is not a failure: no retry, restart or failed turn is counted and nobody is asked.

- The runner reports `RunOutcome::UsageLimit { resets_at }`. The Claude Code adapter reads the `rate_limit_event` line of the
  stream (`status: "rejected"` and not on extra usage, with `resetsAt`), or else the closing words (`says_usage_limit`). Spend
  caps, login problems and an overloaded server are other failures and stay so.
- `BoardState.usage.pause` holds `until` and `exact`. With no reset time (`exact: false`) the board tries again after 15, 30,
  then every 60 minutes. It is saved and goes by the clock, so it holds over a restart or a sleeping computer.
- `BoardState.usage.held` is the work to go on with, by card (`HeldKind`): a build keeps its worktree and session and gets its
  task again; a plan, a done check, a Retro or a whole Proving run is run again. Proving records no run and spends no retry. A
  build, plan or Proving run asked for during the pause is refused with the reason and held the same way. Proving that uses no
  agent still runs.
- Moving a held card, putting it in Later or starting it by hand drops what was held: that person's decision wins.
- The Orchestrator is `paused`, its batch goes back to its wakes, and it looks again after the reset. It leaves held cards alone.
- `resume_held_work` (the shell's 30 second clock) prepares what is held, oldest first, up to `[limits] concurrency`.
  `EndUsagePause` ends the pause early, for someone who added usage or changed account.
- A setup draft fails with the reason and keeps the words; it is not run again by itself, because a person is waiting on it.
- `Engine::new` also takes up cards and a turn that an older version recorded as failed at the limit.

## Activity

`activity.rs`; tests in `tests/activity.rs` (scripted runs, fixed clock). `engine.activity()` (Tauri `activity`):

- `running`: cards Running now, with start time and their last three progress lines;
- `spend`: `today` (the founder's day: the clock's `utc_offset_secs`), `this_week` (the last seven days including today) and `total`, in US
  dollars, from `BoardState.ledger`, one `LedgerEntry` (card, end time, kind build or plan, cost and turns that run
  added, wall seconds) per finished build or planning run. Spend from before the ledger existed (a `RunRecord` with no
  entries) counts in `total` and in the card's figures only. Retro runs report no cost and are not in the ledger;
- `cards`: per card cost, turns, finished agent runs, Proving runs, and seconds in each phase visited (from the `Moved`
  entries; the current phase runs to now), most expensive first;
- `runs_per_day`: the last 14 days by the founder's clock, oldest first, agent runs and Proving runs;
- `check_pass_rate`: Checks passed over passed or failed across all Proving runs (skipped ignored), `None` before any;
- `avg_inbox_to_shipped_secs`: mean of capture to Shipped over Ideas and Tickets that have shipped.

## Recovery

`recovery.rs`; tests in `tests/recovery.rs`. A card is only Running while the app is alive, so `Engine::new` treats any
card found Running (a build, a planning run or a Proving run) as cut off by a crash or a quit: it becomes Failed, its run
record Failed with the reason, and the timeline gets a `Recovered` entry "The app closed while this ran; resume or retry."
(`ResumeRun` works from the stored session; planning and Proving are simply run again). A run stopped at a gate
(`NeedsApproval`) with its pending approval stored is waiting for the founder, not lost, and is left alone; only one with
no pending approval is recovered. Recovery is saved at once, so it happens once. An Orchestrator turn cut off that way counts as
a failed turn, so it tries again by itself after 5, 20 and 60 minutes.
- The agent is looked at again before every first build whatever the age of the result (`recheck_agent`); services are ensured again when a build starts.
- Every try keeps the whole of what it printed as `try.log` in the Proof folder under `READINESS_RUN`, one run per try. The item in the result keeps the last 4,000 characters.

### Needs-you notices

`Event::NeedsYou { card, reason }` is emitted once when a card newly enters Needs you or Failed (an approval, a plan to
approve, a failed run, proving out of retries, ready to send to review, a crash recovery), whatever caused it. It is
added to the events of whichever call caused it (`dispatch`, `finish_run`, `finish_proving`, `finish_plan`,
`finish_retro`, the Orchestrator's steps); the engine remembers in memory which cards it has announced, so a restart does not
repeat old ones, and `Engine::needs_you_events()` returns those not yet announced (cards recovery just failed). The
shell's `publish` forwards every event on `run-event` and raises a native macOS notification for `needs_you` through
`tauri-plugin-notification` (capability `notification:default`). Unverified: that macOS shows the notification from an
unsigned dev build and that the user has granted permission.

## Settings the board no longer has

`Retired` (`blueprint.rs`) stands in for a Blueprint's `schedule`, a phase's one-line `skill` and `[agent] build_skill`. They are
still read, so a file that has one is refused with the fix, and a saved board whose cards carry them loads. They are never acted
on and never written. Tests: `tests/retired_settings.rs`.

## Rebuilds

A Proving failure that sends a card back resumes the build with the failure text
(`prepare_rebuild`), until the retry limit; the Orchestrator does the same when woken.

## Base branch

The worktree adapter fetches `origin/<base_branch>` and starts cards and base checkouts from it,
so an unpulled local branch does not make them stale. A local branch that only adds unpushed
commits is used as it is; with no `origin` (or offline) the repo's own refs are used.

## Approval and delivery (`approval.rs`)

Where a person must act follows the phase's Step type and wait setting, not its name: leaving an agent step that
waits (plan approval), entering an approval step from checks (send to review), and leaving an approval for Done
(delivery) are holds. `MoveCard` by an agent refuses a hold as a gate; by the founder, plan approval needs an
approved plan, send to review needs proved criteria, and delivery of a pull request goes through Merge. Validation
refuses `wait = false` on an approval or deliver step, `not_runnable` refuses skipping the plan approval, and
unknown keys are refused, so no Blueprint removes a hold. Tests: `tests/approval.rs`.

## A phase's own commands (`phase_commands.rs`)

A checks or deliver phase may list `commands`. The board runs them in the card's worktree and only after a person
approved the exact text: `Command::ApproveCommands { repo, blueprint, phase, commands }` records it in
`BoardState.command_approvals` (by Blueprint name, phase name and command; an approval saved before Blueprints were named has none and applies to nothing until approved again), and is refused when `blueprint.toml` no longer lists
exactly those commands. A new or changed command is unapproved again. `Engine::command_approvals(repo)` lists every
phase's commands with `approved`, so the app shows the exact text. A checks phase's commands run after the project's
checks (`prepare_proving` refuses the run, naming the unapproved ones; the card is left as Needs you), show up as
Checks named by their command, and a failure sends the card back like any failed check. A deliver phase's commands run
when a person moves the card to Done (`MoveCard` by the founder): unapproved or failing, the move is refused and the
reason, with the last output, is on the card's timeline. An agent's move to Done is refused as before; a deliver phase
with a pull request is unchanged (Merge). Tests: `tests/phase_commands.rs`.

## The environment of project commands

Setup, Checks, proof, capture, teardown and delivery commands start from an empty environment (`CommandEnv`). They
inherit a base list (`PATH`, `HOME`, `LANG`, toolchain folders and the like) plus `[agent] allowed_env`, never the
board's `gh` login or the Claude credentials, and get the card's variables. All but delivery also have `gh` signed
out. Delivery commands add their secrets.

All of these but delivery also carry a `Sandbox`, which the shell enforces with
[`sandbox-runtime`](https://github.com/anthropics/sandbox-runtime) (`npm install -g
@anthropic-ai/sandbox-runtime@0.0.83`, or `FACTORY_BOARD_SRT=<path to srt>`). A command writes only its own folder, a
temporary folder of its own and `[sandbox] write`; reaches localhost and `[sandbox] domains`; reaches only the
`[sandbox] unix_sockets` listed; and cannot read logins, the keychain or the board's data. If the sandbox cannot start
the command does not run. `[sandbox] unsandboxed` names commands, written as elsewhere in the file, that run without
it (Docker needs this). `~/.npmrc` stays readable, so a registry token in it is exposed. Delivery commands are not
sandboxed yet. The agent's own commands are not either.

## Delivery secrets (`secrets.rs`)

A deliver phase with `commands` may name `secrets = ["NAME"]` (names are environment variable names; only on deliver
phases with commands). The Blueprint holds the names only. Values live in the OS keychain behind the `SecretStore` port
(`Ports.secrets`; fake `InMemorySecretStore`, real `KeychainSecretStore` in `src-tauri/src/keychain.rs`, one entry per
name, global to the app). `Command::SetSecret { repo, name, value }` enters or replaces one and `RemoveSecret` removes it;
both are refused for a name no Blueprint of the project names, and the value is a `Secret` whose `Debug` is hidden.
`Engine::secrets(repo)` lists `SecretStatus { name, stored, used_by }` and never a value. When a person delivers (the
move to Done), the commands get each secret as an environment variable of the same name; a secret that is not stored
refuses the move with the names missing (the UI asks first, `DeliverySecrets.tsx`). Only the board's delivery command
sees it: not a checks command, not an agent run. Command output and start errors are redacted (the value becomes
`[secret NAME]`) before they reach the timeline or a refusal. Tests: `tests/secrets.rs` (asserts the value is in none of
the timeline, saved or live state, events or repo files).

## Share and import a Blueprint (`blueprint_share.rs`, `blueprint_bundle.rs`)

A Blueprint is shared as one **bundle**: a single text file a person can read top to bottom before trusting it. It starts
with the line `# factory-board blueprint bundle 1`, then holds files, each begun by a line `=== file: <path> ===` and
running to the next such line:

```text
# factory-board blueprint bundle 1
=== file: blueprint.toml ===          the Blueprint file (a base is folded in; `default` is that Blueprint)
=== file: skills/<name>/SKILL.md === each skill the phases name, then its supporting files
=== file: skills/<name>/<file> ===
=== file: instructions.md ===        the Blueprint's Orchestrator instructions, when it has any
```

Only those paths are allowed; anything else, a duplicate, a missing `blueprint.toml` or a skill without `SKILL.md` is a
problem with a Fix. A plain Blueprint file shared the old way (no header line) is read as a bundle of `blueprint.toml` alone.

`Engine::export_blueprint(repo, name)` returns the bundle (a phase's skill that is not in the Project is left out; a
supporting file that cannot be read as text, a line that looks like a file marker, or a credential refuses the export).
`Engine::preview_blueprint_import(repo, text)` reads a bundle or plain file without writing and returns every phase (with
commands, skills, goal, done-when), every skill in full (`ImportSkill`: text, supporting files, problems, `taken`, `same`),
the instructions in full (`ImportInstructions`), whether the name is taken, which labels clash, and `problems` (does not
parse, the board cannot run it: the same `parse` and `not_runnable` floor as saving; more than one Blueprint; empty skill;
a credential, named by file and line and never repeated, in which case nothing else of the bundle is shown).
`Command::ImportBlueprint { repo, text, name, without_labels }` writes the Blueprint into `blueprint.toml` (starting from the
built-in file when the repo has none), the skills into `.claude/skills/<name>/`, the instructions into
`.claude/orchestrator/<name>.md` (under the name it is imported as) and emits `BlueprintImported { blueprint, skills,
instructions }`. It never overwrites and writes nothing when it refuses: a taken name (after `name` renames it), a label in
use (unless `without_labels`), a skill here with other text, or instructions here with other text. A skill or instructions
already here with the same text is not a clash and is not rewritten. Importing is the founder accepting the preview in the
app; it is the only way a shared skill or instruction reaches the Project (ADR 0010), and once written they are rule files
like any other (`gates.rs`). Commands arrive unapproved (`command_approvals`), so nothing runs until a person approves each,
per "A phase's own commands". Approval is by Blueprint, phase and exact command, so an import never inherits an approval, not
even one left by a Blueprint once called the same. Tests: `tests/blueprint_share.rs`, `tests/blueprint_bundle.rs`.

## Orchestrator settings

`OrchestratorState.settings` holds the Orchestrator's agent, a model per agent and an `effort` (no entry means the agent's default). It is app-level, kept with the board's state, and set only by `Command::SetOrchestratorAgent`, `SetOrchestratorModel` and `SetOrchestratorEffort`, which are not board tools, so no agent can change them. Every other run takes `model` and `effort` from `[agent]` in the project file (`effort` is `low`, `medium`, `high`, `xhigh` or `max`). A change applies from the next `prepare_turn`. `Engine::agent_choices` lists what the adapter offers (`AgentRunner::agents`, `agent_status`); the models and effort levels included, so the UI holds no list of either. A run that ends with `AgentMessage::ModelRejected` fails with an error naming the model and the setting.

## Orchestrator status and spending limit

`Engine::orchestrator_status()` reads the Orchestrator as working, waiting or stopped (`StatusKind`), with the reason when stopped (off, a failed turn, or the daily limit) and its own spend today and in all. `orchestrator_view()` is the state plus that status, which is what the shell sends to the UI. Its spend is kept in `OrchestratorState` (`spend_day`, `spend_today_usd`, `spend_total_usd`), added from each turn's reported cost in `finish_turn`; Worker spend stays on the runs. `Command::SetOrchestratorLimit { cents }` sets `settings.daily_limit_usd` (`None` removes it); like the agent and model it is not a board tool. A turn may spend at most what is left of the day (it lowers `max_budget_usd`). When spend today reaches the limit, `finish_turn` adds `Event::OrchestratorLimitReached`, `prepare_turn` refuses with the reason and the status is stopped. The day is UTC and is read from the clock, so the next day it runs again with nothing to reset. Tests: `tests/orchestrator_settings.rs`.

## Steps by form (`step_edit.rs`)

`Engine::step_change(repo, &StepEdit)` returns the blueprint file before and after one step is added or changed, and
`Engine::step_reshape(repo, blueprint, step, StepMove)` the same for moving a step a place (`up`, `down`) or taking it out
(`remove`). Neither writes: the person reads the change, then `SaveBlueprint` writes it. Only the lines concerned are
rewritten, so comments and everything the form does not hold stay as written. A step of a Blueprint with a `base` is changed
through its `override`; adding, renaming, moving and removing steps happen where the Blueprint lists its own. A step that
another step, an approval or the start of the Blueprint sends cards to cannot be removed, and a move that would put a
`back_to` target after its step is refused, each with the reason. Tests: `tests/step_form.rs`.

## Merging in the background

`Command::MergePullRequest` asks GitHub with the engine held. The shell uses `Engine::start_merge` instead: the same
refusals, then a `Job` that asks GitHub with no engine held, and `finish_job` records the answer as the same events.
While it runs, `CardPage.merging` is true and another merge, update or request for changes is refused.
