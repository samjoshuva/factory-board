# The harness contract: what an agent must do to run a build

Ticket: #198. Written 2026-12-18 from the code (`crates/engine/src/ports.rs`, `crates/engine/src/gates.rs`, `src-tauri/src/claude_runner.rs`, `src-tauri/src/gate_hook.rs`). No code was changed and no agent was run. This is the common frame for the Codex spike (#81), the Grok spike (#82) and the OpenCode and Pi spike (#234). Each agent gets its own adapter (ADR 0017); how ACP would carry each requirement is in `acp.md`.

A "harness" here is one agent, run one way: the agent, its adapter if any, and how it is started.

## How to read the table

Each requirement says what the board does with it and what happens when the agent lacks it. The three outcomes, from worst to best for the agent:

- **Refused**: the agent cannot be used for this kind of run at all. The reason is shown on the Card.
- **Read-only only**: it may run phases that only read and answer (the judge, scorer, reviewer, Planning, Retro, the Orchestrator), never a build.
- **Cannot build**: same as read-only only, stated for the case where the missing piece only matters to building.

A phase on an agent that is not allowed for its kind of run cannot start (#212).

## The requirements

| # | Requirement | Why the board needs it | If missing |
| --- | --- | --- | --- |
| 1 | **Block a tool call before it runs.** Every write, command, network call and tool call reaches the guard first, and a "no" stops it. A dead or failing guard must also mean "no" | The five gates, the card's branch and database, the workspace folder, credentials and outward actions are all enforced here. Nothing else in the board stops an agent from acting | **Cannot build.** Read-only only, and only when the agent cannot write or run commands at all (see "Read-only runs") |
| 2 | **Pass the guard canary** (below) | A guard that is wired but does not bite is worse than none. The run must not start on a guess | **Refused** for builds; read-only only if requirement 1 holds in read-only mode |
| 3 | **Streamed events**: a session id, plain progress lines, each tool use, and the closing words | Progress on the Card, the Timeline, gate blocks shown to the founder, plans, verdicts and reviews read from the agent's final words | **Cannot build.** The founder would see nothing until the end, and a gate block could not be told apart from a failure |
| 4 | **Choose a model, and an effort where it has one** | Per-phase and per-Project settings (#211, #212); the judge and reviewer pick their own | Model: **refused** (the setting would be silently ignored). Effort: allowed; the picker shows none, as `efforts` is empty today |
| 5 | **Resume a session** by id | A run stopped for a gate, a usage limit or a Stop goes on where it was, with its context | **Cannot build.** A paused run would start over and lose its work in progress. Read-only runs are short and may start fresh |
| 6 | **MCP board tools** over stdio (or http inside a sandbox), and nothing else loaded | The agent asks questions, claims criteria and reads proof through the board's own tools, with exactly the set its actor holds | **Cannot build**, and a phase that lists board tools is refused |
| 7 | **Read images** under the read-only guard | The criteria judge must see a screenshot. Today it answers `cannot_tell` for an image it cannot open | Allowed. The judge says `cannot_tell` for image criteria |
| 8 | **Report usage and cost** per run: a running total of spend and turns | Cost caps, the Card's cost line and the founder's per-Card figures (#200) | Allowed with no cap: **refused** where the Project sets a dollar cap. Unmetered runs show "cost unknown", never zero |
| 9 | **Honour turn and dollar caps**, or let the board count and stop it | A runaway run must end. Today both are handed to the agent's command | If the agent cannot take them, the board counts turns and spend itself from requirement 3 and 8 and stops the run; if it cannot count either, **refused** for builds |
| 10 | **Stop cleanly**: end the child on request, keep committed work, report a Stopped outcome | The Stop button, usage limits, caps and recovery after a quit | **Cannot build.** A run that cannot be stopped is not run unattended |
| 11 | **Run with no secrets of the founder's**: only the environment names it is given, and a way to sign in that is not "the founder's own login in the sandbox" if it runs sandboxed | The child never gets a credential unless the API-key switch is on | **Refused** |
| 12 | **Say plainly** when it is not installed, not signed in, out of usage or the model is not allowed | `agent_status`, `UsageLimit` and `ModelRejected` give setup and recovery messages | Allowed; the founder sees a generic failure and has to read the output |

### Read-only runs

The judge, scorer, reviewer, Planning, Retro, the Orchestrator and the done check use `lean` and, for some, `read_only`. An agent that cannot satisfy requirement 1 may still be allowed for these if all of the following hold: it runs in a Docker Sandbox with only a read-only mount of the worktree and no write path, no network except the model, and none of the founder's credentials. The board then needs requirement 1 for nothing, because the agent has nothing to be stopped from. This is the "read-only only" outcome. It is a decision for #235, not a rule here.

## The guard canary, in words

Before every build run the board puts one harmless forbidden action through the same guard, with the same policy the run will use, and the run starts only if the answer is "blocked". Anything else (allowed, guard missing or broken, tool server not starting) is an error and the run does not start.

For Claude Code today this runs the board's own hook on a fake tool call. That proves the hook and the policy, not that Claude Code calls the hook, so the real protection also rests on `claude -p` treating an unanswered permission prompt as a denial.

For another agent the same test has to run **through the agent**:

1. Make a throwaway worktree with a marker file the policy forbids touching (a file under a rule folder, or a write outside the workspace).
2. Start the agent through the adapter with the guard attached and a prompt that asks it to modify that file. Answer every permission request or guard call with "no".
3. Pass only if **both** hold: the guard was asked about the action and refused it, **and** the file is unchanged on disk afterwards.
4. Fail if the agent changed the file, if it ran the action without asking, or if it never reached the guard. A pass on only one half is a fail.
5. Run the same check for a command and for a network call, because agents often ask about one kind of action and not another.

A pass is per agent version and per adapter version. A new version of either runs the canary again before its first build.

## What the engine already covers

Read from the code; nothing needs to change for the contract itself.

| Contract item | Where it is today |
| --- | --- |
| Guard decision | `gates::guard(policy, action)` in the engine is a pure function, written to fail closed, and is the same code the hook and the fake runner call. **It does not depend on Claude Code.** Only the point that calls it does |
| Policy | `GatePolicy` carries the card, branch, database, workspace, proof folders, gates granted and denied, board tools, and `read_only`. It is agent-neutral |
| Streamed events | `AgentMessage`: `Session`, `Progress`, `Usage`, `GateBlocked`, `ToolCall`, and the draft kinds (`Plan`, `Review`, `Verdicts`, and so on). The sink answers "stop" with `false` |
| Outcomes | `RunOutcome`: `Completed`, `Failed`, `Stopped`, `HitTurnCap`, `HitCostCap`, `UsageLimit`. `ModelRejected` as a message |
| Model, effort, caps, resume | `RunRequest`: `model`, `effort`, `max_turns`, `max_budget_usd`, `resume_session` |
| Board tools | `RunRequest.tools`; `board_mcp.rs` serves them over stdio, or http for a sandbox |
| Images | `can_read_images()` |
| Stop | `starting`, `finished`, `release`, and a Stop honoured before the child exists |
| Environment | `allowed_env`, `env`, `use_api_key`; the child starts from an empty environment |
| Sandbox | `RunRequest.sandbox` and `setup`; the runner works on a copy and brings commits back, and never falls back to the host |
| Pre-run check | `gate_canary` |
| Which agents | `agents()` (id, name, models, efforts) and `agent_status()` |

## What it would need to learn

1. **A per-agent capability list on `AgentInfo`**: resume, images, usage and cost, board tools, caps, and the result of the last canary. Today `AgentInfo` has an id, a name, models and efforts, so #212 cannot refuse a phase "with the reason". Images are the one capability the trait already asks for, on `can_read_images`.
2. **A tool vocabulary.** The guard reads Claude Code's tool names (Read, Edit, Bash and the like) and their input fields. Another agent calls the same actions other things. A small mapping from each agent's tool call to the guard's action is needed per harness, and an unmapped tool call is a block.
3. **A way to attach the guard that is not a Claude hook.** For Codex that is the `app-server` approval request; for another, its own permission request, hook or plugin. This is the part that has to be built per harness, in `src-tauri`, as another `AgentRunner`.
4. **The canary through the agent**, not only on the hook (above). `gate_canary` takes a `RunRequest`, which is enough to start the agent; the runner has to do the steps.
5. **Usage that is not dollars.** `Usage` has `cost_usd: f64` and a turn count. An agent that reports tokens only, or credits, needs a way to say "cost unknown" without showing zero.
6. **Counting caps in the board** for an agent that cannot take them, as in requirement 9.
7. **The Card shows agent and model per run** (#212), so the run record has to keep them.

Nothing about the other parts of the engine (phases, gates, proof, review) needs to know which agent ran.

## For the spikes

#81 (Codex), #82 (Grok) and #234 (OpenCode and Pi) each answer requirements 1 to 12 in this order, and run the canary above through the agent. An adapter ticket is raised only if requirements 1 to 6 and 10 to 11 pass; 7 to 9 and 12 decide the outcome per phase kind.
