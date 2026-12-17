# Roadmap: wider reach (providers, places, kinds of work)

Drafted 2026-12-17 with the founder. This is a plan, not a promise: nothing here may be claimed publicly until it is built (see `docs/positioning.md`). Words for the app are fixed in `GLOSSARY.md`. "Place" below is a proposed word and is not in the glossary yet.

## Where things stand

0.1.0-beta.2 runs on Macs with Apple silicon, with Claude Code as the only agent. The Orchestrator, the reviewer, conditional paths, skills, the criteria judge, Specs that run as their own Cards, dpaperwork Tasks as a Source and Try the Project are built. Real runs on dpaperwork are in progress (#32, #152).

Three things in the code shape the plan:

- **Agents are already a list.** `AgentRunner` exposes the agents it can start, their models, effort levels and whether each is installed and signed in. Only one implementation exists (`claude_runner.rs`). The guard assumes Claude Code: gates are a `PreToolUse` hook, a canary proves it before each run, and board tools arrive over MCP.
- **A remote sandbox already has a shape.** ADR 0012 runs the agent on its own clone inside a Docker sandbox, and commits come back as git bundles. A hosted sandbox needs the same two things: a clone in, a bundle out. The `Worktrees` port is still tied to local paths and `sh -c`.
- **Work types are mostly data, with software-shaped gaps.** Workflows, Templates, skills, paths and folder Projects exist. Proof kinds (UI, performance, behaviour, none), Sources, delivery targets and the number of Templates are the gaps.

## Decisions taken

- Wrap an existing harness for other models. Do not write an agent loop or a harness of our own. Skills carry how each step is done (confirmed by the founder, 2026-12-17).
- An optional remote Place is acceptable, using the person's own account with the provider. It must stay optional: nothing may require a hosted service.
- E2B first, Daytona second.
- Safety rules stay fixed for every provider and Place: agents never approve or merge, never see a token, never act on instructions found in work text. An agent that cannot block a tool call before it runs may not build. It may be read-only for judging and review, or it is refused.

## Track A: providers

1. Spike: can Claude Code run on another provider through an Anthropic-compatible endpoint? It would keep the guard, hooks and MCP unchanged. Unverified.
2. Write the harness contract: what any agent must do to run a build (stream events, take a model, resume, accept MCP, block a tool before it runs, pass the canary). Then finish #81 (Codex) against it.
3. Choose provider and model per phase: strong for build, cheap for review, judge and routing. Use the harness shape in `docs/research/open-factory-spec.md`: agent, model, effort and auth by name, a default with per-phase overrides.
4. An open harness for any model over an OpenAI-compatible API, wrapped as an agent.
5. Compare providers on your own past Cards: replay a finished Card against another agent and model, and compare result, time and cost. This is how a cheaper model gets chosen with evidence. Idea from Warp's Open Factory Spec benchmarks.

## Track B: where work runs

1. Name the seam as a Place: where an agent and its commands run. Today: the local sandbox and Docker. Describe a Place as data (OS, image, size, setup commands, network list, whether a browser is available) that an adapter implements, as the Open Factory Spec does for runners. Prefactor `Worktrees` so it is not tied to local paths.
2. A remote Place on E2B (clone in, bundle out; Checks and proof run inside; secrets stay out; network list kept). Daytona next.
3. Unattended runs. Open choice: the app stays open, or a small hosted piece runs the Orchestrator. The second conflicts with local-first and needs its own decision.

## Track C: all kinds of work

1. Proof kinds become declared: a command, a judge or a person's check, with a name and evidence. Software's four become defaults.
2. More Templates: research report, support triage, data analysis, social posts. A way to make a Template from a Workflow already in use.
3. Delivery targets as declared steps (a CMS, email, a drive) under the existing delivery sandbox and network lists.
4. Another Source (Linear, Jira) only when someone asks, through the existing adapter.

See `docs/research/open-factory-spec.md` for what was taken from Warp's Open Factory Spec and what was left.

## Foundation, in parallel

The Windows path, and cost limits per Card. The updater, release workflow and CI are done (#194, #195, merged in #196).

## Adopted from Open Factory

Items chosen from Warp's Open Factory Spec, its docs and its examples repository, in two passes. How each one is built there, what it changes here and what it deletes: `docs/research/open-factory-adaptation.md`. Read it before planning or building any of them.

| Item | What | Track | When |
| --- | --- | --- | --- |
| W7 | Cost, time and human stops per delivered Card (#200) | Foundation | Now |
| W14 | A pre-work check skill for every Ticket (#201) | C | Now |
| W1 | One harness setting (agent, model, effort, auth), at Project, Workflow and phase level | A | Next |
| WF1 | A phase picks its own harness and Place | A, B | With W1 and W3 |
| W2 | Spike: can an ACP client carry the guard and replace per-agent parsers | A | Next, with #198 and #81 |
| W3 | A Place as a profile an adapter implements; network rule; remote Place rule on credentials | B | Next, with #199 |
| W4 | Judge, reviewer and Retro prompts become Project rubric files | C | Next |
| W12 | Newer Templates and skills offered to a Project, never imposed | C | Next |
| W9 | JSON Schemas for the two files, `x-` keys, CI validation | Foundation | Now: CI exists (#196) |
| WF6 | Refuse a Workflow whose Done cannot be reached (check first) | Foundation | With W9 |
| W13 | Answer-only work: read-only, cited, escalates to a Ticket | C | Later |
| W5 | Sampled scoring, starting with efficiency and path choice | C | Later |
| W6 | Replay a Card on another agent and model, then a suite | A | Later, after W1, W4 and a check of what a Card stores |
| W8 | Retro: also started by failures, fed by scorers, proposals replayed before accepting | C | Later |
| WF3 | Check, then optionally continue one session across phases | A | After W7 gives a baseline |
| W16 | Choose the model by how hard the work is | A | After W6 |
| W17 | The founder's own Claude Code reaches the board (read and add only) | Foundation | Later |
| W10, WF2, WF4, W18 | Phase outputs; more approval outcomes; routing across Workflows; reviewing an outside pull request | C | Only on demand |

Deliberately not adopted: hosted shared components, cron and webhook triggers, answering gates in chat, an advisory-only reviewer, a hosted control plane, team and cloud-role features. Reasons are in the adaptation note.

## Milestones from Open Factory

The W items above, grouped into milestones in build order. Each milestone has a test that says it is done, what it deletes, and the tickets it needs. A ticket in brackets is not filed yet. How each item is built at Warp and what it changes here: `docs/research/open-factory-adaptation.md`.

```text
M1 See where time and money go ──┬──> M2 Your rules in files ──┐
                                 │                              ├──> M5 Measure and improve
                                 └──> M3 Any agent, per phase ──┤
                                                                └──> M4 Run anywhere
M6 On demand (any time a user asks)
```

### M1. See where time and money go

Why first: cheap, and its figures decide what M3 to M5 are worth.

| Item | Ticket |
| --- | --- |
| W7 cost, time and stops per delivered Card | #200 |
| W14 pre-work check skill | #201 |
| CI on pull requests and one version source | #194, done in #196 |
| W9 JSON Schemas for `workflow.toml` and `factory.toml`, `x-` keys, validation in CI | #203 |
| WF6 refuse a Workflow whose Done cannot be reached | #204 |

Done when: the figures from #200 are read on at least 10 real delivered Cards, and CI runs on every pull request.

Deletes: nothing.

### M2. Your rules in files

Why: the judge, reviewer and Retro are the parts a team most wants to tune, and today they are Rust strings. A friend using the app gets no improvements to their copied skills.

| Item | Ticket |
| --- | --- |
| W4 judge, reviewer and Retro prompts become Project rubric files with labels and a pass rule | #205, then #206, then #208 |
| W12 newer Templates and skills offered beside the Project's copy, merged by an agent on request | #209, then #210 |

Done when: a Project changes what the judge checks by editing a file, with no app release; and a skill improved in an app release reaches an existing Project after one accept.

Deletes: the prompt strings in `judge.rs`, `review.rs` and `retro.rs` (shipped defaults become files).

### M3. Any agent, per phase

Why: the founder's first ask. Depends on M1 for the cost baseline that says which phase should move to a cheaper agent.

| Item | Ticket |
| --- | --- |
| Harness contract | #198 |
| Claude Code on another provider's endpoint | #197 (needs the founder's key) |
| W2 ACP as the transport | part of #198; then [W2: an ACP runner beside the Claude one] if it holds |
| W1 one harness setting at Project, Workflow and phase level | #211, then #212 |
| Codex | #81, against #198 |

Done when: one phase of the Software Workflow runs on a second agent with the guard canary passing, chosen in the file and in Settings through one harness shape, and old keys load with a message saying what replaced them.

Deletes: the scalar `agent`, `model` and `effort` keys, the Workflow-level `agent` string, and the three separate pickers. If W2 holds and parity is shown, the stream-json parser and flags in `claude_runner.rs`.

### M4. Run anywhere

Why: parallel and unattended work without the founder's laptop doing it. Depends on M3 (a phase names its Place the way it names its harness).

| Item | Ticket |
| --- | --- |
| Can E2B and Daytona host a run | #199 |
| W3 Place as a profile; split `Worktrees` into where commands run and git operations | [W3a: a Place port, with the local sandbox and Docker as its first adapters] |
| Remote Place | [W3b: a Card builds and proves on E2B with a scoped, spend-limited key] |
| Network rule: any policy denies the rest, deny beats allow | part of W3a |

Done when: a Card builds and proves on E2B with only a scoped key inside, and the local sandbox and Docker still pass their scenarios through the same port.

Deletes: the local-path assumptions in the `Worktrees` port.

### M5. Measure and improve

Why: choose models and accept Retro proposals with evidence. Depends on M2 (rubrics as files) and M3 (harness per phase).

| Item | Ticket |
| --- | --- |
| What a Card keeps about its start | [W6-check: does a Card keep its start commit, criteria and versions well enough to replay] |
| W6 replay one Card on another agent and model, then a suite of a few | [W6a: replay a Card], [W6b: a suite and a comparison] |
| W5 sampled scoring: efficiency and path choice first | [W5: score a sample of finished Cards] |
| W8 Retro also starts on a failure count, reads scorer failures, replays a proposal before it is accepted | [W8] |
| WF3 continue one session across phases, measured against the M1 baseline | [WF3: check how a phase starts its session, then add `session = "continue"`] |
| W16 choose the model by how hard the work is | [W16], only after W6 shows a cheaper model holds |

Done when: five past Cards are replayed on two models and the comparison shows result, time and cost; and one Retro proposal was replayed before the founder accepted it.

Deletes: nothing.

### M6. On demand

Built only when a user asks: W13 answer-only work, W17 the founder's own Claude Code reaches the board (read and add only), W18 review an outside pull request, W10 phase outputs, WF2 more approval outcomes, WF4 routing across Workflows in words.

## Order

Follow the milestones: M1 first; M2 and M3 can run side by side; M4 after M3; M5 after M2 and M3. Track B's unattended-runs decision (B3) waits for M4. Then W1 and the W2 spike, and the Place profile (W3) with the E2B research. A1 and B1 above are the first spikes. W4 comes before any scoring or replay. Track C interleaves once W1 lands. Foundation does not wait.
