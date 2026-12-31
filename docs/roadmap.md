# Roadmap

The one plan. Drafted 2026-12-16 and 2026-12-17 with the founder, updated 2026-12-18. Order, not dates. It is a plan, not a promise: nothing here may be claimed publicly until it is built, and it is not for publishing as it stands (`positioning.md` rules out public dates and provider names). Words for the app are fixed in `GLOSSARY.md`. "Place" (where an agent and its commands run) is a proposed word and is not in the glossary yet.

The goal: a person plans, Factory executes and delivers, and what it delivers can be trusted.

Factory is not only for software. It is a general factory that a person shapes to their own work: their steps, their skills, what counts as proof, and where the result goes. Software is the first kind of work it is proved on, not the limit. Nothing new may assume code, Git or a pull request unless it belongs to a software Template, and the safety rules hold for every kind of work.

The ambition is 100x better, judged from the side of the person using it. Every change starts from what that person sees, waits for or has to do, and an item that improves none of those goes below one that does.

Two numbers say whether we are getting there:

| Number | What it counts | Goal | Today |
| --- | --- | --- | --- |
| Stops per delivered Card | Times a Card waits for the person after the plan is approved, leaving out the merge | Towards 0 | No baseline. The app counts stops (#200), but its total includes plan approval and the merge, so read it by kind |
| Cards that reach Review without help | Share of started Cards that get from plan approval to Review with no stop on the way | Towards 100% | No baseline. The app does not show it yet |

Both count for every kind of work; where there is no merge, leave out the person's final approval instead. The first 10 real delivered Cards after 2026-12-20 set the baseline (milestone M1). Fewer stops never come from weaker checks: failed proofs and failures after merge must not rise.

## Where things stand

0.1.0-beta.9 runs on Macs with Apple silicon, with Claude Code as the only agent. The Orchestrator, the reviewer, conditional paths, skills, the criteria judge, Specs that run as their own Cards, dpaperwork Tasks as a Source, Try the Project, the updater (#195), the release workflow and CI are built. Real runs on dpaperwork are in progress (#32, #152).

Three things in the code shape the plan:

- **Agents are already a list.** `AgentRunner` exposes the agents it can start, their models, effort levels and whether each is installed and signed in. Only one implementation exists (`claude_runner.rs`). The guard assumes Claude Code: gates are a `PreToolUse` hook, a canary proves it before each run, and board tools arrive over MCP.
- **A remote sandbox already has a shape.** ADR 0012 runs the agent on its own clone inside a Docker sandbox, and commits come back as git bundles. A hosted sandbox needs the same two things: a clone in, a bundle out. The `Worktrees` port is still tied to local paths and `sh -c`.
- **Work types are mostly data, with software-shaped gaps.** Workflows, Templates, skills, paths and folder Projects exist. Proof kinds (UI, performance, behaviour, none), Sources, delivery targets and the number of Templates are the gaps.

## Decisions taken

- Wrap an existing harness for other models. Do not write an agent loop or a harness of our own. Skills carry how each step is done (confirmed by the founder, 2026-12-17).
- One direct adapter per agent, not ACP ([ADR 0017](adr/0017-one-direct-adapter-per-agent.md)).
- An optional remote Place is acceptable, using the person's own account with the provider. It must stay optional: nothing may require a hosted service.
- E2B first, Daytona second.
- Safety rules stay fixed for every provider and Place: agents never approve or merge, never see a token, never act on instructions found in work text. An agent that cannot block a tool call before it runs may not build. It may be read-only for judging and review, or it is refused.

## Now: prove it on real work

Exit: real Tasks go from dpaperwork to a merged result on dpaperwork's own code, and nobody copies anything between the two apps.

| Item | Ref | Done when |
| --- | --- | --- |
| First real run on dpaperwork | #32 | A real ticket is merged with its proof, and a first Retro is decided |
| One real dpaperwork Project through Factory | #152, #136 | One plain Task and one Task with subtasks reach Done |
| Fix what those runs break | new issues | Each failure is filed and the blocking ones are closed |
| Record tokens per run | `reports/` | Input, output and cache figures for Worker, judge and reviewer on 10 live cards |
| Milestone M1, below | #201 | Cost, time and stops are read on real Cards |

## Next: a stranger can install it and finish a first Card

Exit: someone who is not the founder goes from download to a proved result without help.

| Item | Ref | Done when |
| --- | --- | --- |
| Sign and notarize the Mac app | #227 | It opens without the Privacy and Security override |
| Say what is missing at first run | #98 | Claude Code, Git, gh and the sandbox are checked, each with its fix. #160 covered only the Project |
| Stop wasted retries | `reports/` | A flaky Check is rerun once; the same failure twice stops the Card |
| Catch gamed tests | `reports/` | Deleted tests, new skip markers and CI edits are flagged on the Card |
| Bring the public copy up to date | `positioning.md`, `site/` | The site says the app updates itself, and mentions dpaperwork only as far as #152 has proved |

## Milestones: wider reach

More agents, more places, better rules. The W and WF items come from Warp's Open Factory; how each is built there, what it changes here and what it deletes is in `research/open-factory-adaptation.md`. Read it before planning or building any of them.

```text
M1 See where time and money go ──> M1a Proof for any work
                                 ├──> M2 Your rules in files ──┬──> M2a The Retro improves itself
                                 │                              ├──> M5 Measure and improve
                                 └──> M3 Any agent, per phase ──┤
                                                                └──> M4 Run anywhere
M6 On demand (any time a user asks)
```

M1 comes first, then M1a. M2 and M3 follow M1a and can run side by side; they do not need its code, only its turn. M2a follows M1 and M2 and does not wait for M3. M4 follows M3, and M5 follows M2 and M3. Each milestone has a test that says it is done. The tables list only what is left; what is done is named under each. A ticket in brackets is not filed yet.

### M1. See where time and money go

Why first: cheap, and its figures decide what M3 to M5 are worth.

| Item | Ticket |
| --- | --- |
| W14 pre-work check skill | #201 |
| Show the share of Cards that reach Review without help, and stops without plan approval and merge | [not filed] |

Done when: the figures from #200 are read on at least 10 real delivered Cards, and both goal numbers have a baseline.

Already done: cost, time and stops per delivered Card (#200), CI on pull requests and one version source (#194), JSON Schemas with a CI check (#203), refusing a Workflow whose Done cannot be reached (#204).

### M1a. Proof for any work

Why: work that is not code can run today, but Factory cannot properly show that its result is good. Proof kinds are fixed to UI, performance, behaviour and none.

| Item | Ticket |
| --- | --- |
| A Template or Project declares its own proof kinds: a name, the evidence to keep, and who settles it (a command, a judge or a person) | [not filed] |
| Software's kinds become defaults of the software Template, with no change for existing Projects | [not filed] |
| The plan, Proving and the Card page show a declared kind by its own name | [not filed] |

Done when: one real piece of work that is not code reaches Done with a proof kind its person declared (such as "every claim has a source"), with no app change, and the software scenarios still pass.

A person's check is a stop, so it counts in the goal numbers. A Template uses a command or a judge where one can settle it.

Deletes: the fixed list of proof kinds.

### M2. Your rules in files

Why: a friend using the app gets no improvements to their copied skills.

| Item | Ticket |
| --- | --- |
| W12 newer Templates and skills offered beside the Project's copy, never imposed, merged by an agent on request | #209, then #210 |

Done when: a skill improved in an app release reaches an existing Project after one accept.

Already done: the judge, reviewer and Retro read Project rubric files, so what they check changes with no app release (#205, #206, #208).

### M2a. The Retro improves itself

Why: the factory should stop making the same mistake and stop for the person less. Needs M1's stops per delivered Card (#200) and M2's rubric files. The design and its limits are in `adr/0018-the-retro-improves-itself.md`.

| Item | Ticket |
| --- | --- |
| W8 the board finds repeat mistakes from its records, and a repeat on two Cards starts a Retro (at most once a day) | #246, built |
| The board chooses the measure; keep, revert or not enough data after 10 delivered Cards | #247, built |
| Screens for a proposed skill or Codebase file | #248, built |
| The Retro creates a skill and gives it to a step | #249, built |
| Lessons that take effect without approval | #250, dropped: what would be one is a proposed change to a skill |
| The Retro proposes changes to its own instructions, never to the reviewer's | #251, left out for now |

Done when: a mistake seen on two Cards leads to an approved skill change, and after 10 more delivered Cards the board says keep or revert from its own records.

Deletes: the agent's choice of measure.

Already done: the person confirms Setup's drafted steps by accepting the draft.

### M3. Any agent, per phase

Why: the founder's first ask. Depends on M1 for the cost baseline that says which phase should move to a cheaper agent: strong for build, cheap for review, judge and routing.

| Item | Ticket |
| --- | --- |
| W1 one harness setting (agent, model, effort, auth) at Project, Workflow and phase level | #211, then #212 |
| WF1 a phase picks its own harness (and, after M4, its Place) | #212 |
| Codex | #238 |
| OpenCode | #239 |
| Pi: can it pass the guard canary | #243 |
| An open harness for any model over an OpenAI-compatible API, wrapped as an agent | [not filed] |

Done when: one phase of the Software Workflow runs on a second agent with the guard canary passing, chosen in the file and in Settings through one harness shape, and old keys load with a message saying what replaced them.

Already done: the harness contract (`research/harness-contract.md`, #198), one direct adapter per agent (W2, #235) and the Codex spike (#81).

Deletes: the scalar `agent`, `model` and `effort` keys, the Workflow-level `agent` string, and the three separate pickers.

### M4. Run anywhere

Why: parallel and unattended work without the founder's laptop doing it. Depends on M3 (a phase names its Place the way it names its harness).

A Place is described as data (OS, image, size, setup commands, network list, whether a browser is available) that an adapter implements.

| Item | Ticket |
| --- | --- |
| Live E2B spike before the port and adapter (canary, DNS route, key injection, Stop, bundle round trip) | [not filed] |
| W3 Place as a profile; split `Worktrees` into where commands run and git operations | [W3a: a Place port, with the local sandbox and Docker as its first adapters] |
| Remote Place: clone in, bundle out, Checks and proof inside, secrets stay out. Daytona after E2B | [W3b: a Card builds and proves on E2B with a scoped, spend-limited key] |
| Network rule: any policy denies the rest, deny beats allow | part of W3a |
| Decide how unattended runs work: the app stays open, or a small hosted piece runs the Orchestrator. The second conflicts with local-first | [decision] |

Done when: a Card builds and proves on E2B with only a scoped key inside, and the local sandbox and Docker still pass their scenarios through the same port.

Already done: the research on whether E2B and Daytona can host a run (`research/remote-places.md`, #199).

Deletes: the local-path assumptions in the `Worktrees` port.

### M5. Measure and improve

Why: choose models and accept Retro proposals with evidence. Depends on M2 (rubrics as files) and M3 (harness per phase).

| Item | Ticket |
| --- | --- |
| What a Card keeps about its start | [W6-check: does a Card keep its start commit, criteria and versions well enough to replay] |
| W6 replay one Card on another agent and model, compare result, time and cost, then a suite of a few | [W6a: replay a Card], [W6b: a suite and a comparison] |
| W5 sampled scoring: efficiency and path choice first | [W5: score a sample of finished Cards] |
| W8, second part: the Retro reads scorer failures and replays a proposal before it is accepted | [W8] |
| WF3 continue one session across phases, measured against the M1 baseline | [WF3: check how a phase starts its session, then add `session = "continue"`] |
| W16 choose the model by how hard the work is | [W16], only after W6 shows a cheaper model holds |

Done when: five past Cards are replayed on two models and the comparison shows result, time and cost; and one Retro proposal was replayed before the founder accepted it.

### M6. On demand

Built only when a user asks: W13 answer-only work (read-only, cited, escalates to a Ticket), W17 the founder's own Claude Code reaches the board (read and add only), W18 review an outside pull request, W10 phase outputs, WF2 more approval outcomes, WF4 routing across Workflows in words.

## Also later

Not ordered among themselves or against the milestones. Pick by what early users ask for. Work beyond software can interleave once W1 lands.

| Item | Ref |
| --- | --- |
| Windows | promised on the site as "coming soon" |
| Mac with Intel | |
| Cost limits per Card | |
| Reviewer explores the running app to break a change | #119 |
| Grok as Orchestrator | #82 |
| Work across Codebases becomes a Spec | #220 |
| Work beyond software: what Templates declare, a first-run path by what you make | #98, #192, #193 |
| More Templates (research report, support triage, data analysis, social posts), and making one from a Workflow in use | |
| Delivery targets as declared steps (a CMS, email, a drive) under the delivery sandbox and network lists | |
| Another Source (Linear, Jira), only when someone asks, through the existing adapter | |
| Small-team use (who may approve) | `PRODUCT.md` |

## Not planned

A hosted service, reselling model access, agents that approve or merge.

Not adopted from Open Factory: hosted shared components, cron and webhook triggers, answering gates in chat, an advisory-only reviewer, a hosted control plane, team and cloud-role features. Reasons are in `research/open-factory-adaptation.md`.
