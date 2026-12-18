# Roadmap

The one plan. Drafted 2026-12-16 and 2026-12-17 with the founder, updated 2026-12-18. Order, not dates. It is a plan, not a promise: nothing here may be claimed publicly until it is built, and it is not for publishing as it stands (`positioning.md` rules out public dates and provider names). Words for the app are fixed in `GLOSSARY.md`. "Place" (where an agent and its commands run) is a proposed word and is not in the glossary yet.

The goal: a person plans, Factory executes and delivers, and what it delivers can be trusted.

## Where things stand

0.1.0-beta.5 runs on Macs with Apple silicon, with Claude Code as the only agent. The Orchestrator, the reviewer, conditional paths, skills, the criteria judge, Specs that run as their own Cards, dpaperwork Tasks as a Source, Try the Project, the updater (#195), the release workflow and CI are built. Real runs on dpaperwork are in progress (#32, #152).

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
| Milestone M1, below | #200, #201 | Cost, time and stops are read on real Cards |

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
M1 See where time and money go ──┬──> M2 Your rules in files ──┬──> M2a The Retro improves itself
                                 │                              ├──> M5 Measure and improve
                                 └──> M3 Any agent, per phase ──┤
                                                                └──> M4 Run anywhere
M6 On demand (any time a user asks)
```

M1 comes first. M2 and M3 can run side by side. M2a follows M1 and M2 and does not wait for M3. M4 follows M3, and M5 follows M2 and M3. Each milestone has a test that says it is done. A ticket in brackets is not filed yet. Done is marked as of 2026-12-18.

### M1. See where time and money go

Why first: cheap, and its figures decide what M3 to M5 are worth.

| Item | Ticket |
| --- | --- |
| W7 cost, time and stops per delivered Card | #200 |
| W14 pre-work check skill | #201 |
| CI on pull requests and one version source | Done (#194, in #196) |
| W9 JSON Schemas for `workflow.toml` and `factory.toml`, `x-` keys, validation in CI | Done (#203) |
| WF6 refuse a Workflow whose Done cannot be reached | Done (#204) |

Done when: the figures from #200 are read on at least 10 real delivered Cards, and CI runs on every pull request.

Deletes: nothing.

### M2. Your rules in files

Why: the judge, reviewer and Retro are the parts a team most wants to tune. A friend using the app gets no improvements to their copied skills.

| Item | Ticket |
| --- | --- |
| W4 judge, reviewer and Retro prompts become Project rubric files with labels and a pass rule | Done (#205, #206, #208) |
| W12 newer Templates and skills offered beside the Project's copy, never imposed, merged by an agent on request | #209, then #210 |

Done when: a Project changes what the judge checks by editing a file, with no app release; and a skill improved in an app release reaches an existing Project after one accept.

Deletes: the prompt strings in `judge.rs`, `review.rs` and `retro.rs` (shipped defaults become files).

### M2a. The Retro improves itself

Why: the factory should stop making the same mistake and stop for the person less. Needs M1's stops per delivered Card (#200) and M2's rubric files. The design and its limits are in `adr/0018-the-retro-improves-itself.md`.

| Item | Ticket |
| --- | --- |
| W8 the board finds repeat mistakes from its records, and a repeat on two Cards starts a Retro (at most once a day) | #246 |
| The board chooses the measure; keep, revert or not enough data after 10 delivered Cards | #247, after #200 |
| Screens for new and changed skills and Lessons | #248 |
| The Retro creates a skill and attaches it to a phase | #249, after #248 |
| The founder sees and deletes Lessons; a Retro removes one that does not help | #250, after #247 and #248 |
| The Retro proposes changes to its own instructions, never to the judge's or reviewer's | #251, after #247 and #248 |
| Setup's drafted steps are confirmed by the person | Done: accepting a Setup draft covers this |

Done when: a mistake seen on two Cards leads to an approved skill change, and after 10 more delivered Cards the board says keep or revert from its own records.

Deletes: the agent's choice of measure.

### M3. Any agent, per phase

Why: the founder's first ask. Depends on M1 for the cost baseline that says which phase should move to a cheaper agent: strong for build, cheap for review, judge and routing.

| Item | Ticket |
| --- | --- |
| Harness contract (`research/harness-contract.md`) | Done (#198) |
| W2 one direct adapter per agent | Decided (#235) |
| W1 one harness setting (agent, model, effort, auth) at Project, Workflow and phase level | #211, then #212 |
| WF1 a phase picks its own harness (and, after M4, its Place) | #212 |
| Codex | #238 (spike #81 done) |
| OpenCode | #239 |
| Pi: can it pass the guard canary | #243 |
| An open harness for any model over an OpenAI-compatible API, wrapped as an agent | [not filed] |

Done when: one phase of the Software Workflow runs on a second agent with the guard canary passing, chosen in the file and in Settings through one harness shape, and old keys load with a message saying what replaced them.

Deletes: the scalar `agent`, `model` and `effort` keys, the Workflow-level `agent` string, and the three separate pickers.

### M4. Run anywhere

Why: parallel and unattended work without the founder's laptop doing it. Depends on M3 (a phase names its Place the way it names its harness).

A Place is described as data (OS, image, size, setup commands, network list, whether a browser is available) that an adapter implements.

| Item | Ticket |
| --- | --- |
| Can E2B and Daytona host a run (`research/remote-places.md`) | Done (#199): E2B first |
| Live E2B spike before the port and adapter (canary, DNS route, key injection, Stop, bundle round trip) | [not filed] |
| W3 Place as a profile; split `Worktrees` into where commands run and git operations | [W3a: a Place port, with the local sandbox and Docker as its first adapters] |
| Remote Place: clone in, bundle out, Checks and proof inside, secrets stay out. Daytona after E2B | [W3b: a Card builds and proves on E2B with a scoped, spend-limited key] |
| Network rule: any policy denies the rest, deny beats allow | part of W3a |
| Decide how unattended runs work: the app stays open, or a small hosted piece runs the Orchestrator. The second conflicts with local-first | [decision] |

Done when: a Card builds and proves on E2B with only a scoped key inside, and the local sandbox and Docker still pass their scenarios through the same port.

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

Deletes: nothing.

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
| Proof kinds are declared (a command, a judge or a person's check, with a name and evidence); software's four become defaults | |
| More Templates (research report, support triage, data analysis, social posts), and making one from a Workflow in use | |
| Delivery targets as declared steps (a CMS, email, a drive) under the delivery sandbox and network lists | |
| Another Source (Linear, Jira), only when someone asks, through the existing adapter | |
| Small-team use (who may approve) | `PRODUCT.md` |

## Not planned

A hosted service, reselling model access, agents that approve or merge.

Not adopted from Open Factory: hosted shared components, cron and webhook triggers, answering gates in chat, an advisory-only reviewer, a hosted control plane, team and cloud-role features. Reasons are in `research/open-factory-adaptation.md`.
