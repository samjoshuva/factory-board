# Adapting Open Factory: how it is built, and what we change or delete

Read this before planning, writing tickets for or building: other agents and models, sandboxes ("Places"), scoring and judging, comparing models, or the Workflow and project file formats. It is the implementation reference behind `docs/roadmap-wider-reach.md`. The summary of the spec itself is in `docs/research/open-factory-spec.md`.

Sources, all read on 2026-12-17: the spec repository `warpdotdev/open-factory-spec` (v0.2.0, MIT); Warp's documentation at `docs.warp.dev/factories/` (workers, configuration, harnesses, runners, security, factory-as-code, blueprints, scorers, benchmarks, skills); four Warp blog posts (blueprints, self-improving factory, LLM-as-a-judge, benchmarks). A second pass the same day read: the remaining docs pages (how factories work, gates, measure and improve, self-improvement, automations, secrets, environments, shared components, custom routers, dashboard, Factory MCP, self-hosting), every JSON Schema in the spec repository, and `warpdotdev/warp-factory-examples` (the default blueprint with its workers, skills, scorers and automations). Not read: the scorer page's field reference for `self-improvement/agent.md`. Numbers from Warp are its own claims and unverified. "Reading" marks our inference, not Warp's words. Do not copy their text; MIT allows reuse, and ideas need no licence.

Rule for every item below: wrap an existing agent and carry how each step is done in skills and Project files. No agent loop or harness of our own (founder, 2026-12-17). Safety rules do not bend for any provider or Place.

## The adopt list at a glance

| Item | What | When |
| --- | --- | --- |
| W7 | Cost, time and human stops per delivered Card (#200) | Now |
| W14 | A pre-work check for every Ticket, not only bugs (#201) | Now |
| W1 | One harness setting at Project, Workflow and phase level | Next |
| WF1 | A phase picks its own harness and Place | Next, with W1 and W3 |
| W2 | Spike: ACP as the transport for other agents | Next |
| W3 | A Place as a profile an adapter implements | Next |
| W4 | Judge, reviewer and Retro prompts as Project files | Next |
| W9 | JSON Schemas, `x-` keys, CI validation | With CI |
| WF6 | Refuse a Workflow whose Done cannot be reached | With W9 |
| W12 | Newer Templates and skills offered to a Project, never imposed | Next |
| W13 | Answer-only work: read-only, cited, escalates to a Ticket | Later |
| W5 | Sampled scoring, starting with efficiency and path choice | Later |
| W6 | Replay a Card on another agent and model | Later |
| W8 | Retro: also started by failures, fed by scorers | Later |
| WF3 | Continue one session across phases | After W7 |
| W16 | Choose the model by how hard the work is | After W6 |
| W17 | The founder's own Claude Code reaches the board | Later |
| W10, WF2, WF4, W18 | Phase outputs; more approval outcomes; routing across Workflows; reviewing an outside pull request | Only on demand |

## Adopt

### W1. One harness setting, three levels

**Warp.** A worker names `harness: { type, model, reasoningLevel, auth }`. `type` is a name (`oz`, `claude`, `codex`, `pi`; `claude-code` is an alias). `model` and `harness` exclude each other, and `model: x` means "x on the default harness". Set at factory level (required, with `type` and `model`), overridden per worker with only the fields named. `null` inherits for `type`, `model`; clears for `reasoningLevel`, `auth`. Lists and maps replace, never merge; an empty one clears. `auth` is a named secret or the ambient environment. Scorers have their own default and never inherit the worker's model. Docs: factory-agents/configuration, harnesses; spec section 4.

**Ours today.** Agent, model and effort sit in three places: `[agent]` in `factory.toml` (`config.rs`), `agent =` on a Workflow (`workflow.rs`), and the Orchestrator's own model setting (`orchestrator/settings.rs`). The judge, reviewer and Retro take theirs separately.

**Change.** One `harness` shape (agent, model, effort, auth by name), set as a Project default, overridden by a Workflow, overridden by a phase. A separate default for judging and review. Old keys keep loading, with a plain message saying what replaced them, the way ADR 0013 handled removed settings.

**Delete.** The scalar `agent`, `model` and `effort` keys, and the three separate pickers, once the shape is in. Keep what the pickers already do (models from the engine's own list).

**Verify.** How the Orchestrator's model fits: it is a harness too, so it should read the same shape.

### W2. A standard transport for other agents

**Warp.** "Claude Code, Codex, and Pi run over ACP by default on Linux and macOS runners", with a terminal (PTY) fallback on Windows or when no ACP adapter exists. Pi is ACP-only. Docs: harnesses. The docs say nothing more about ACP.

**Ours today.** `claude_runner.rs` (about 1100 lines) starts `claude -p --output-format stream-json` with `--settings`, `--model`, `--effort`, `--resume`, `--permission-mode` and parses each line. The guard is a Claude `PreToolUse` hook (`gate_hook.rs`) proved by a canary.

**Reading, to verify.** ACP is a protocol for talking to an agent process, with an event stream, sessions that resume, and a permission request the host answers before a tool runs. If its permission request can carry our guard, one ACP client could replace a parser per agent, and "block a tool before it runs" would be answered once in the protocol. This is the hypothesis for the harness-contract ticket (#198) and the Codex spike (#81). Check it against the ACP specification, not against this note.

**Change or delete.** If it holds: add an ACP runner beside the Claude one, move Claude onto it when it matches on guard, resume, cost and images, then delete the stream-json parser and its flags. Until then change nothing.

### W3. A Place is a profile that an adapter implements

**Warp.** A runner is data: OS, CPU architecture, instance size, image, `setupCommands`, optional GUI capability. Lifecycle on Warp-hosted compute: provision a fresh sandbox, clone the repositories, run the runner's `setupCommands` in order, run the environment's setup, start the agent. A setup command that exits nonzero, or runs over 30 minutes, fails the run during setup. Linux is a fresh container, macOS a fresh VM, Windows a fresh VM. The foreman can pick a different runner per dispatch without changing saved config. Docs: runners.

What enters a sandbox: repositories; execution secrets "from an explicit per-agent allowlist", none by default; harness credentials, which are "readable by same-user code and the host during the run" (security page). What leaves: prompts, results, transcripts and artifacts, even when self-hosted.

Network: with no policy, outbound is unrestricted. Once any level declares one, hosts outside the combined allowlist are blocked, except platform hosts that are always allowed. A denied host beats an allowed one at either level. Docs: factory-as-code, security.

**Ours today.** Two Places exist without the name: the local sandbox (`sandbox-runtime`, ADR 0009) and Docker (ADR 0012, clone in, git bundle out). The `Worktrees` port is tied to local paths and `sh -c`. Setup failures already count as Environment and spend no retry.

**Warp, second pass.** It separates an environment (image, repositories, setup commands, variables, secrets: the workspace) from a runner (compute, OS, size: where it runs), and the host is chosen apart from both. A self-hosted worker "opens an outbound connection, so task assignment requires no inbound firewall port". Secrets are scoped by an allowlist per agent; an empty list clears inherited defaults but not factory-wide ones; rotating keeps the name.

**Change.** Describe a Place as data (OS, image, size, setup commands, network list, browser available) and make the local sandbox, Docker, E2B and Daytona adapters of one port. Keep what a Card's workspace needs (`[worktree] setup`, services) apart from where it runs, as Warp does. For unattended runs (roadmap B3), a remote worker that calls out to the app, with no port opened on the founder's machine, is the shape to study. Split `Worktrees` into where commands run and git operations. Adopt the network rule (any policy means deny the rest, platform hosts always allowed, deny beats allow). Let the Orchestrator choose a Place per Card.

**Rule for a remote Place.** A harness credential is readable by whatever code the agent runs, so a remote Place gets a scoped, spend-limited key and never the founder's own login or a token. Warp's own cloud workers do not use personal subscription sign-in, only API keys; ours uses the local login today, so this is a real difference to design for (#199).

### W4. Rubrics as Project files

**Warp.** A scorer is a file: a rubric body, labels each with a score, a pass threshold, a sampling rate, a target (workers, stages, or a whole task), a judge model separate from workers. "Classification, not a numeric grade", 1 to 20 labels. A label for "insufficient evidence" scores inside the passing range so such runs drop out of failure analysis. Each rubric runs in its own context. Rescoring replaces the earlier result. Docs: scorers; blog: LLM-as-a-judge.

**Ours today.** The criteria judge (`judge.rs`), the reviewer (`review.rs`) and the Retro (`retro.rs`) each build their prompt in Rust. A team cannot read or change what a judge looks for. The judge's `cannot_tell` already plays the part of "insufficient evidence".

**Change.** Ship each prompt as a default rubric file in the Project (like skills: readable, editable, versioned with the Card). Labels, pass rule and judge model declared in the file. Accepting a change to one goes through the same approval as a skill (ADR 0010).

**Delete.** The prompt strings in the three Rust files, replaced by loading the file with the shipped default as fallback.

### W5. Sampled scoring over time

**Warp.** Scorers run on a percentage of finished runs (default 10% when generated; 0 turns it off). Scoring "accounts for about 3% of total token costs" in their factory (their claim). Default scorers: Code Quality, Efficiency, Task Compliance, Procedure Compliance, Verbosity, Stage Transition Compliance. Results sit on a dashboard. Docs: scorers; blog: self-improving factory, LLM-as-a-judge.

**Ours today.** The judge grades one Card's criteria. Nothing grades quality over many Cards, and nothing grades whether the Orchestrator chose the right path.

**Change.** After W4, add scorers that sample finished Cards. Start with two: efficiency (rework, retries) and path choice (did the Orchestrator send the Card the right way, reading the reason it wrote on the Card). Path choice answers a gap Warp's blueprint post leaves open: nothing measures whether a prose transition routes well.

**Caveat from Warp's posts.** Neither validates a judge against human labels. Check each scorer by hand on a few Cards before trusting it (their own advice).

### W6. Compare providers on our own past Cards

**Warp.** A benchmark is tasks, configurations and scorers. It runs every task on every configuration, scores each result on every scorer, and shows quality against cost and duration. A task is a prompt plus correctness criteria and repositories pinned to exact commits; it can be made from a finished run. Held constant: tasks and criteria; a run keeps its inputs so later edits do not change old results. Repetitions add cost and cut variance. Averages use the final attempt of trials that ran; totals include retries; a missing value is not zero; an execution failure is separate from a scoring error. Up to six configurations a suite. Not run automatically ("not cheap"); run it when a new model appears or a prompt or skill changes. Their example starts with five tasks. Costs are estimates. Docs: benchmarks; blog: benchmarks.

**Ours today.** Cards keep the Workflow and skills they started with (#86). Whether a Card keeps its starting commit and its criteria in a form a replay can use is not confirmed.

**Warp, second pass.** A run page has an action to turn the run into a benchmark task.

**Change.** "Replay this Card on another agent and model", started from the Card's page: a throwaway checkout at the Card's start commit, the same criteria, the same scorers, then a side-by-side of result, time and cost. Do the single-Card replay first; a suite of several Cards and a configuration matrix after. Reuse our failure classes: Environment versus Wrong already matches their execution versus scoring distinction.

**Verify first.** What a Card stores about its start state.

### W7. A baseline figure before anything else

**Warp.** The self-improvement post says to track baseline metrics first: total spend, then cost per merged pull request, "similar to DORA metrics", before scorers.

**Warp, second pass.** The dashboard has Spend, Efficiency, Productivity, Scorers, Autonomy and Adoption tabs. Cost per merged pull request is "lifetime attributed cost of factory PRs opened in the range, merged or not, divided by distinct PRs merged in the range". Spend figures are "comparison metrics, not invoice totals". Home shows "Waiting on you".

**Change.** Show three figures per delivered Card on the Activity page: cost, time to delivered, and how many times it stopped for the founder, split by kind (plan approval, question, environment problem, readiness hold, review, merge). We already record usage per run and every stop on the timeline, so all three are derived. The third measures the founder's own complaint that the factory still needs them in most places, and tells us which stops to remove first. Use Warp's definition for cost, so unmerged work counts against cost but not toward the count. Say the figures are estimates.

**Verify first.** That every stop is on the timeline with a kind that can be counted.

### W8. Keep the Retro, feed it scorer results

**Warp.** A scheduled self-improvement agent gathers failing runs, looks for a common failure and opens pull requests against skills, environment or harness config. It needs at least 10 failures to avoid overfitting; PRs go through code owners; success is checked after merge. Their post says they have no pre-merge test.

**Ours today.** The Retro is already stricter: evidence from two Cards or one severe incident, at most five proposals, rejected ones not repeated, each accepted change re-measured with the metric kept from acceptance and proposed for revert if it did not help.

**Warp, second pass.** The scheduled check starts "after an agent has 25 distinct unreviewed failures, or when its oldest unreviewed failure is seven days old"; the count is settable from 1 to 50. Each proposal lists the failing runs it addresses ("Regressions addressed"). "Nothing is adopted without your review." The measure page says to benchmark a configuration proposal before applying it.

**Ours.** The Retro runs every 14 days (`PERIOD_SECS` in `retro.rs`) and on demand.

**Change.** Add W5 scorer failures to the Retro's digest. Also start a Retro when failures pile up, not only on the clock, with the count in the project file. Once W6 exists, offer to replay a few of the failing Cards with a proposed skill or setting change before the founder accepts it. Keep everything else. Do not lower our evidence rule to copy theirs.

### W9. File format hygiene

**Warp.** JSON Schema for every file type for editor autocomplete and validation; the core schema rejects unknown keys, except keys starting `x-` that runtimes may use for their own settings; duplicate keys rejected; validation runs on every change (a `warp/factory-config` check on pull requests); on a failed validation the factory "keeps the last valid definition"; editing a definition "does not reroute an existing run". Docs: factory-as-code; spec sections 1 and 3.

**Ours today.** `not_runnable` refuses an unrunnable Workflow with the fix. Cards keep their starting versions. No published schema. CI runs `cargo test` and `pnpm build` on pull requests (#196) but does not check the files against a schema.

**Change.** Publish JSON Schemas for `workflow.toml` and `factory.toml`. Allow `x-` keys for settings a future runtime adds. Confirm what happens to a running board when the file on disk becomes invalid, and keep the last valid version if it does not already. Run validation in CI.

### W10. A hand-off contract per phase (small, later)

**Warp.** A stage declares `inputs` and `outputs` in words: what it receives and what it must report. Dispatched workers "report its outputs, and stop".

**Ours today.** A phase has `goal` and `done_when`; the next phase gets the Card, not a named hand-off.

**Change.** Optional `outputs` on a phase, shown on the Card as what that phase produced. Only if a real run shows phases losing context between them.

## Blueprint versus Workflow, field by field

Warp's Blueprint (`factory.yaml`, spec section 5.3) and our Workflow (`workflow.toml`, ADR 0008, 0011) are the same idea. Read for this section: the spec, `docs/blueprints.md`, the blueprints doc and blog post, `docs/guide/workflow-file.md`, `workflow.rs`, `software.toml`, ADR 0006 to 0011.

| Warp Blueprint | Our Workflow | Verdict |
| --- | --- | --- |
| Stages in a graph | Phases in a graph | Same |
| `to` edges with prose `when`, first match wins, order matters | `paths` with prose `when`, first match wins, only the last may have none | Same |
| If no condition fits, the worker asks the person | The last path must have no condition, so something always fits | Keep ours |
| `start.to`, entry from automations at any stage | `inbox` with conditions, and the Orchestrator can advance a Card | Same effect |
| Gate: pause with a `prompt`, an optional `when`, and `outputs` (the answers allowed); `to` can branch on a gate's answer | `approval` step with `approved` and `changes` destinations; `question` on an agent phase | Partly. See WF2. A gate's `when` is modelled by a conditional path into an approval phase, so no change |
| Stage `worker` (own model, harness, runner, tools, secrets) | One `agent` for the whole Workflow | Gap. See WF1 |
| Stages on the same worker share one conversation; other workers run as child runs | A Card has a resumable session; whether phases continue one session is not confirmed | Check. See WF3 |
| `inputs` and `outputs` in words per stage | `goal` and `done_when` | Different, not worse. See W10 |
| Stage prompt inline or in `stages/<name>.md` | `goal` inline; procedure lives in skill files | Same intent, keep ours |
| Nested scopes for inner loops (implement and review) | `on_fail` with `back_to` and `retries`, `max_returns` | Keep ours. A loop limit is built in; I did not find one in what I read of Warp's spec |
| `extends` a shared blueprint, with `params`, `staffing`, `workers`, `gateOverrides`, semver selectors, hosted | `base` plus `override.<Phase>` on the same file | Same for local reuse. Selectors and hosting need a host, so no |
| Only agent-driven stages; gates do not enforce permissions | Six step types; checks, deliver, wait and task are board acts; only the founder approves and merges, enforced | Keep ours. This is the main thing Warp's format lacks |
| Reachability: `end` reachable from `start` in every scope; stage names unique | `problems()` and `not_runnable` refuse with a fix; a reachability rule was not found by search | Check. See WF6 |
| One foreman drives the whole graph | One Orchestrator, a single path needs no judgment | Same |

### WF1. A phase picks its own harness and Place

**Warp.** Each stage names a worker, and the worker carries model, harness, runner, secrets and tools. A cheap model can triage while a strong one implements.

**Change.** Add `harness` and `place` to a phase, inherited from the Workflow and then the Project (W1, W3). This is the largest real gap between the two formats.

**Delete.** The Workflow-level `agent` string, folded into `harness`.

### WF2. Named outcomes on an approval

**Warp.** A gate declares the answers it accepts, for example "approved" or "revise", and an edge can branch on the answer.

**Ours.** An approval has two outcomes, `approved` and `changes`.

**Change, small and only on demand.** Let an approval declare more outcomes, each with a destination, for example "do not build" going to Done with a reason. Do not add it until a real Workflow needs a third outcome.

### WF3. Continue one session across phases

**Warp.** Stages on the same worker run in one conversation, so findings from triage are still in context when it implements. The docs say follow-ups "continue the worker's existing conversation".

**Ours.** Runs store a session so a stopped run can resume (`runs.rs`). Not confirmed: whether the next phase of a Card starts a fresh session or continues the previous one.

**Change, after checking.** An optional `session = "continue"` on a phase. It saves re-reading the repository and keeps the reasoning, and it costs context size. Measure with W7 before making it a default.

### WF4. Choosing the Workflow in words (option)

**Ours.** A label picks the Workflow and `inbox` picks the first phase inside it. A card with conflicting labels already needs a special case.

**Option.** A Project-level routing list in prose, like `inbox` but across Workflows, so work from a source with no labels (typed, dpaperwork Tasks) is routed by what it asks. Check how an unlabelled Card chooses a Workflow today before deciding.

### WF6. Refuse a Workflow whose Done cannot be reached

**Warp.** The spec requires `end` to be reachable from `start` in every scope.

**Ours.** Not found by search in `workflow.rs`.

**Check first, add if missing.** A Workflow where some phase can never lead to Done, or a loop that cannot end, is refused with the fix. The existing `max_returns` bounds a loop but not an unreachable end.

### What can be deleted from the Workflow format

Almost nothing, and that is the finding. The format is already close to Warp's and carries more guarantees. Candidates, each small:

- The Workflow-level `agent` string, once `harness` exists (WF1).
- The `Retired` keys (`schedule`, `skill`) after a release or two, since they exist only to refuse old files with a fix.
- Nothing else: step types, `goal`, `done_when`, `max_returns` and `base` all earn their place.

The bigger savings are outside the Workflow file: the scattered agent settings (W1), the hardcoded prompts (W4) and, if it holds, the Claude-specific parser (W2).

## Found in the second pass

### W12. Newer Templates and skills are offered, never imposed

**Warp.** Shared components have versions that never change once published. Warp re-syncs when a new admitted version appears, and on a conflict it "places an update hold and keeps your factory running on its last applied version", offering "Keep current version" or "Update with agent". A component can be ejected to stop updates.

**Ours.** Adding a Template copies its Workflow and skills into the Project once (`templates.rs`, ADR 0010). A later app release with a better skill never reaches a Project that already has the old one. Nothing tells the founder a newer one exists.

**Change.** When the app ships a newer version of a Template's Workflow or skill, show it on "How you work" beside the Project's copy, with the difference. Keep the Project's copy until the founder accepts. If the Project changed its copy, offer to merge with an agent, shown as a draft the same way setup drafts are. Cards keep the version they started with. Matters now that someone other than the founder uses the app.

### W13. Answer-only work

**Warp.** The default blueprint routes "bounded informational questions" to a researcher that "inspects your repositories read-only and returns a cited answer", and "escalates" when the question turns out to need a change.

**Ours.** Every Card is work to build. A question goes through planning or is typed to the Orchestrator.

**Change.** An inbox path, or a small Template, where a read-only agent answers a Card's question with file and commit citations, the Card ends with the answer, and a "make this a Ticket" action turns it into work. Works for non-code Projects too (answer from the folder).

### W14. A pre-work check for every Ticket

**Warp.** A built-in `pre-work-checks` skill: "existing-work discovery and scoping checklist", used before work starts.

**Ours.** Only the `triage-bug` skill checks for a duplicate. A feature Ticket is planned without checking whether it is already done on the base branch, already open as another Card or pull request, or larger than it looks.

**Change.** Ship a `pre-work-check` skill in the Software Template and name it on Planning: already done, already in flight, scope. A skill file only, no engine change. Cheap, and it saves whole builds.

### W16. Choose the model by how hard the work is

**Warp.** A router file chooses the model. A complexity router classifies each task as easy, medium or hard and maps each to a model; a rule router reads prose rules top to bottom, first match wins, with a default. The choice is reused for later prompts in the same run. Targets must be concrete models. Warp's own claim is a 63% cost cut on some task types, with no task count or variance given.

**Ours.** "Routine by rules" already sends some checking work to a small model. Models are otherwise fixed per Workflow.

**Change.** After W1 and W6: allow a phase's model to be a small router (prose rules or easy, medium, hard), decided once per Card and phase and shown on the Card. Do not build it before W6 can show the cheaper model holds up.

### W17. The founder's own Claude Code reaches the board

**Warp.** A hosted Factory MCP server lets a local agent send work in, read a run and its conversation, pick a run up to work on locally, and hand it back as a pushed branch. "Factory MCP does not modify your files." It has "no read-only or per-factory scopes".

**Ours.** `board_mcp.rs` gives the board's tools only to the agent of one run, over a socket that lasts that run.

**Change, later.** A local MCP server for the founder's own sessions: add work, read Cards, the Morning review and timelines, take a Card to work on by hand and give it back. Read and add only. Never approve, merge, deliver or answer a gate through it; those stay in the app. Do better than Warp on scopes: read-only by default.

### W18. Review a pull request someone else opened (on demand)

**Warp.** Labelling an existing pull request routes it straight to the review stage; a submitted review routes back to implement. One example factory does code review only.

**Ours.** The reviewer reviews only work the board built. Review comments on the board's own pull request already go back to Building (`pr.rs`).

**Option.** A Template where a Card comes from an outside pull request and the reviewer's findings are shown to the founder, who decides whether to post them. Only if someone asks.

## Do not adopt

| Warp feature | Why not |
| --- | --- |
| Hosted shared components (`warp/core@^1`, `extends` with params, staffing, gate overrides) | Needs a host. Our Workflow export and import (#92) copies and keeps the Card's version. Revisit if sharing grows versions. |
| Automations, webhooks, cron triggers as the main way work starts | Need something always listening. ADR 0013 removed schedules because the board runs only while the app is open. Back only with the unattended-runs decision (roadmap B3). |
| "If no condition fits, the worker asks for the missing decision" | Our paths require a last path with no condition, so it cannot happen. Keep that. |
| Gates answered in the foreman's chat | Ours are approvals and Questions on the board. |
| Several repositories, integrations by name, cloud role federation, a `credentialStrategy` | Team and cloud concerns. One person, one computer. |
| A worker per role with `spawnableBy` | Our phases and Orchestrator cover it. |
| Their gate note: "gates do not enforce permissions" | Ours do: only the founder approves and merges, enforced by the guard. Do not weaken. |
| An advisory reviewer ("Its verdict is advisory") | Ours can send work back and hold the pull request. Keep ours. |
| One event starting several runs; follow-ups only from the starter | Team and hosted concerns. |
| A hosted control plane that keeps run data | Run data stays on the founder's computer. |

## Changes and deletions, at a glance

| # | What | Kind | Depends on | Check before starting |
| --- | --- | --- | --- | --- |
| 1 | One `harness` shape replaces agent, model and effort scalars and the separate model settings | Change, then delete | W1 | How the Orchestrator's model reads it |
| 2 | Default rubric files replace prompt strings in `judge.rs`, `review.rs`, `retro.rs` | Change, then delete | W4 | Judge tests still pass with the file as the source |
| 3 | An ACP client replaces the stream-json parser and CLI flags in `claude_runner.rs` | Delete, conditional | W2 spike | Guard, resume, cost and image parity |
| 4 | `Worktrees` split into a Place port and git operations | Change | W3 | Docker adapter keeps working |
| 5 | The three agent and model pickers become one | Delete (UI) | W1 | Models still come from the engine's list |
| 6 | Network rule: any policy denies the rest, deny beats allow | Change | W3 | Existing per-phase delivery lists keep their meaning |
| 7 | Scorer failures enter the Retro digest | Change (small) | W5 | None |
| 8 | JSON Schemas for `workflow.toml` and `factory.toml`; `x-` keys | Add | W9 | None |
| 9 | Cost, time and stops per delivered Card shown | Add | W7 | Every stop is on the timeline with a countable kind |
| 10 | The Workflow-level `agent` string folds into a phase-level `harness` | Change, then delete | WF1 | Same as row 1 |
| 11 | The `Retired` keys (`schedule`, `skill`) removed after a release or two | Delete | None | No shipped Template or guide still shows them |
| 12 | Refuse a Workflow whose Done cannot be reached | Add | WF6 | Confirm it is not already refused under another name |
| 13 | Optional `session = "continue"` on a phase | Add | WF3 | How a new phase starts its session today |
| 14 | Template and skill versions compared with the Project's copy | Add | W12 | Where a Template's version would be recorded |
| 15 | `pre-work-check` skill in the Software Template | Add (file only) | W14 | None |
| 16 | Retro also starts on a failure count | Change | W8 | None |

Nothing here removes a safety rule. If a change would, stop and ask.

## How to use this when writing a ticket

1. Name the item (W1 to W10) in the ticket's "What to build".
2. Copy the "Check before starting" as the first acceptance criterion where it applies.
3. State what is deleted, so the ticket is not only an addition.
4. A provider or Place ticket must also say how it meets the guard: block a tool before it runs, or run read-only, or be refused.
