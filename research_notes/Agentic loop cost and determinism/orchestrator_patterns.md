# Orchestrator patterns: deterministic rules vs LLM decisions in multi-agent software engineering

Research date: 2026-12-16. Web pages were read through a fetch tool that summarises with a small model, so check exact wording and figures at the source before quoting. Items marked UNVERIFIED rest on secondary sources or search snippets only.

## 1. Anthropic's guidance: workflows vs agents, orchestrator-workers, routing, simplest solution

### Takeaway
Use the simplest thing that works: one LLM call, then a predefined workflow, and only then an agent. An LLM orchestrator is justified when the subtasks cannot be known in advance and the task is valuable enough to pay several times the tokens.

### Cited Findings
- "Building Effective Agents" (19 December 2024) defines workflows as LLMs and tools "orchestrated through predefined code paths" and agents as systems where the model directs its own process and tool use. - [Anthropic](https://www.anthropic.com/engineering/building-effective-agents)
- It recommends finding the simplest solution and adding complexity only when needed. Agentic systems trade latency and cost for performance, and for many applications a single well-built LLM call with retrieval and examples is enough. - [Anthropic](https://www.anthropic.com/engineering/building-effective-agents)
- Workflows suit well-defined tasks (predictability, consistency). Agents suit open-ended problems where the number of steps cannot be predicted, at higher cost and with compounding errors. Sandboxed testing, guardrails and stopping conditions such as a maximum iteration count are advised. - [Anthropic](https://www.anthropic.com/engineering/building-effective-agents)
- Patterns named: prompt chaining (with programmatic gates between steps), routing (classify, then send to a specialised path; example: easy questions to a small model, hard ones to a larger one), parallelisation (sectioning, voting), orchestrator-workers (a central LLM decides subtasks at run time; that is what separates it from parallelisation), evaluator-optimizer (only with clear criteria and measurable gain from iteration). - [Anthropic](https://www.anthropic.com/engineering/building-effective-agents)
- The post's evidence is qualitative: work with "dozens of teams" and two application domains. It gives no performance percentages for the patterns beyond SWE-bench references. - [Anthropic](https://www.anthropic.com/engineering/building-effective-agents)
- The later research system (13 June 2025) uses an LLM lead that plans and spawns parallel subagents, each with its own context window, returning condensed findings. Effort rules written into the prompt: simple fact-finding 1 agent with 3-10 tool calls; comparisons 2-4 subagents with 10-15 calls each; complex research more than 10 subagents. - [Anthropic](https://www.anthropic.com/engineering/multi-agent-research-system)
- OpenAI's Agents SDK makes the same split: orchestrating via code is "more deterministic and predictable, in terms of speed, cost and performance"; orchestrating via LLM (handoffs, or agents-as-tools under a manager) suits open-ended work; the two can be mixed. Code patterns listed: structured-output classification then code dispatch, chaining, an evaluator `while` loop, parallel `asyncio.gather`. - [OpenAI Agents SDK](https://openai.github.io/openai-agents-python/multi_agent/)
- HumanLayer's 12-factor agents, factor 8: write your own control loop; let the model pick an intent, and let code decide whether to continue, or break and wait (clarification, approval, long job) and resume from a saved thread. The most useful pause point is between tool selection and tool execution. - [12-factor agents](https://github.com/humanlayer/12-factor-agents/blob/main/content/factor-08-own-your-control-flow.md)

### Inferences
- A useful test for each orchestrator decision: can the inputs be enumerated and the right output written as a table? If yes, write code. If the input is free text or the set of subtasks is unknown, use a model, with a structured output that code then acts on.
- "Orchestrator" covers two roles worth separating: a scheduler (who runs, when, how many, what state) and a planner/judge (what the work is, what to do when something odd happens). The sources support code for the first and a model for the second.

### Gaps
- Anthropic publishes no controlled measurement comparing workflow and agent implementations of the same task.

## 2. Token and cost multipliers, and what drives the overhead

### Takeaway
Published multipliers run from about 2-4x (single-model orchestration methods) through about 7x (Claude Code agent teams) to about 15x chat tokens (Anthropic's research system). The drivers are separate context windows re-reading the same material, coordination turns, and model-driven decisions on every step.

### Cited Findings
- Agents use about 4x the tokens of chat; multi-agent systems about 15x. Token usage alone explained 80% of performance variance on BrowseComp (95% with tool-call count and model choice). Opus 4 lead with Sonnet 4 subagents beat single-agent Opus 4 by 90.2% on an internal research eval. - [Anthropic, June 2025](https://www.anthropic.com/engineering/multi-agent-research-system)
- The same post says the task must be valuable enough to pay for the extra tokens, and that domains needing shared context or many inter-agent dependencies, including most coding tasks, are poor fits. - [Anthropic](https://www.anthropic.com/engineering/multi-agent-research-system)
- Claude Code agent teams use about 7x the tokens of standard sessions when teammates run in plan mode; cost scales roughly with team size; advice is Sonnet for teammates, small teams, focused spawn prompts. Average enterprise Claude Code cost is about $13 per developer per active day, $150-250 per month. - [Claude Code costs](https://code.claude.com/docs/en/costs)
- Scaling study (the v3 abstract counts 260 configurations), single-agent vs four multi-agent topologies, about 4,800 reasoning tokens per trial (v1, December 2025). Overhead over single agent: independent 58%, decentralised 263%, centralised 285%, hybrid 515%. Mean turns: 7.2, 11.4, 26.1, 27.7, 44.3 (single, independent, decentralised, centralised, hybrid). Successes per 1,000 tokens: 67.7, 42.4, 23.9, 21.5, 13.6. Turns grew as roughly (agents + 0.5)^1.72. - [Kim et al., arXiv 2512.08296v1](https://arxiv.org/html/2512.08296v1)
- Same study: coordination shows diminishing or negative returns once the single-agent baseline exceeds about 45% success; every multi-agent variant was 39-70% worse on sequential planning (PlanCraft). The abstract of the latest revision (April 2026) reports a range from +80.8% (decomposable financial reasoning) to -70.0% (sequential planning) and picks the best architecture for 87% of held-out configurations. Figures may differ between v1 and v3. - [abstract](https://arxiv.org/abs/2512.08296)
- Controlled evaluation (1 August 2026) of Self-Refine, Best-of-N and Debate across five models and three domains: at most +4.6 points over optimised chain-of-thought, for roughly 2-4x the tokens; gains did not clearly grow with difficulty and depended heavily on the model. - [Leins et al., arXiv 2608.00685](https://arxiv.org/abs/2608.00685)
- LangChain (10 June 2025, gpt-4o, modified tau-bench with distractor domains): single-agent tokens rise with each added domain while supervisor and swarm stay roughly flat; supervisor uses more tokens than swarm because it relays and paraphrases sub-agent output. Removing handoff messages from sub-agent context and letting the supervisor forward replies verbatim gave a reported nearly 50% performance improvement. Values are in charts, not text. - [LangChain](https://www.langchain.com/blog/benchmarking-multi-agent-architectures)
- Claude Code docs list hidden costs of long-lived sessions: the full context is resent on every request; idle gaps longer than the cache lifetime reprocess everything; scheduled wakeups and inbound agent messages each send the full context. - [Claude Code costs](https://code.claude.com/docs/en/costs)
- Cache-aware fan-out: agents with identical model, tools and system prompt share a prompt-cache prefix, so the runtime starts the first and holds the rest (up to 5 s by default) until the cache is written. - [Claude Code workflows](https://code.claude.com/docs/en/workflows)

### Inferences
- For an LLM orchestrator, each wakeup costs about one full context read. Cost is roughly wakeups x context size, so the levers are fewer wakeups (event-driven, batched, filtered by code) and a small context (a state summary rather than a transcript).
- Multi-agent helps context isolation and parallel breadth; it hurts on sequential, shared-state work, which is what a single coding card usually is.

### Gaps
- No published figure found for the cost of the orchestrator's own decisions as a share of total spend in a coding-agent system.

## 3. Which decisions production systems give to rules and which to an LLM; concrete architectures

### Takeaway
In the documented production and reference systems, scheduling, concurrency, retry, branch and merge permissions, and status gates are code; the model implements, plans, breaks work down and judges open-ended output. The exceptions (Claude Code agent teams, Cursor's planner and judge) put planning and assignment in a model but still back it with code-held state.

### Cited Findings

**OpenAI Symphony (issue-tracker orchestrator spec; fetched from the main branch, date not captured)** - [SPEC.md](https://github.com/openai/symphony/blob/main/SPEC.md)
- The orchestrator is deterministic code and the only writer of scheduling state. Internal claim states: Unclaimed, Claimed, Running, RetryQueued, Released.
- Poll every 30 s; each tick reconciles running work, validates config, fetches candidates, sorts (priority, then age, then identifier) and dispatches while slots remain.
- Concurrency: global default 10, optional per-state limits; claimed/running checks prevent duplicate dispatch.
- Retry: 1 s continuation retry after a normal exit; abnormal exit uses min(10 s x 2^(attempt-1), 5 min). Stall timeout 5 min of silence, then kill and retry. Worker default 20 turns, rechecking the tracker after each.
- The orchestrator only reads the tracker. State changes, comments and PR links are made by the agent through host-side tools; a successful run often ends in a handoff state such as Human Review.
- Scheduler state is in memory only; restart rebuilds from the tracker and workspaces.

**GitHub Copilot cloud/coding agent** - [risks and mitigations](https://docs.github.com/en/copilot/concepts/agents/cloud-agent/risks-and-mitigations)
- Only users with write access can trigger it; it pushes to one branch (the PR's branch or a new `copilot/` branch); no arbitrary git commands.
- It cannot mark its PR ready, approve or merge; the requester cannot approve; Actions workflows wait for a human to approve them (configurable); network is firewalled; hidden characters and HTML comments are stripped from input.
- UNVERIFIED: a session cap of about 60 minutes (community discussion only; see [GitHub community](https://github.com/orgs/community/discussions/159068)).

**Stripe Minions (19 February 2026)** - [Stripe, part 2](https://stripe.dev/blog/minions-stripes-one-shot-end-to-end-coding-agents-part-2)
- "Blueprints" are code-defined workflows mixing agent nodes (implement task, fix CI failures) with deterministic nodes (run linters, push changes) that call no model.
- Stated reasons: reliability from bounding each model call, per-node tailoring of tools and prompts, and token and CI savings.
- Hard loop bound: push, CI with autofixes, one agent fix attempt, second push and CI run, then hand to a human.

**Claude Code**
- The docs compare who decides what runs next: subagents (the model, turn by turn), agent teams (the lead model), workflows (a script). A workflow holds loop, branching and intermediate results in code, so the model's context holds only the final answer; finished agent results are cached and replayed on resume. - [workflows](https://code.claude.com/docs/en/workflows)
- Workflow limits: 16 concurrent agents by default (configurable 1-256), 1,000 agent calls per run, 4,096 items per fan-out, up to five stall restarts per agent; a warning above 25 agents or 1.5M projected tokens; no mid-run user input (split into separate workflows for sign-off). - [workflows](https://code.claude.com/docs/en/workflows)
- Agent teams: an LLM lead creates and assigns tasks; the shared task list is code (pending/in progress/completed, automatic unblocking of dependents, file-locked claiming); hooks on TaskCreated, TaskCompleted and TeammateIdle can reject with exit code 2; suggested size 3-5. Known limit: teammates sometimes fail to mark tasks done, which blocks dependents, and the lead may declare the work finished early. - [agent teams](https://code.claude.com/docs/en/agent-teams)

**Cursor long-running agents (14 January 2026)** - [Cursor](https://cursor.com/blog/scaling-agents)
- Flat self-coordination with locks failed: agents held or forgot locks, and 20 agents fell to the throughput of two or three. Optimistic concurrency was more robust, but without hierarchy agents avoided hard tasks.
- Working design: LLM planners (recursive) create tasks, workers implement and push without coordinating, a judge agent decides whether to start another cycle. An added integrator role was removed because it created bottlenecks.
- Prompts mattered more than harness or model for coordination behaviour; much improvement came from removing structure.

**OpenHands** - deterministic limits around the loop: per-conversation max iterations (default 500), optional budget per task, stuck detection (see section 5). - [API reference](https://docs.openhands.dev/sdk/guides/agent-server/api-reference/conversations/get-conversation.md), [stuck detector](https://docs.openhands.dev/sdk/guides/agent-stuck-detector)

**Devin (Cognition)**
- Human review is still needed for PRs and test logic; best on clear, verifiable tasks of roughly 4-8 junior-engineer hours; performs worse when requirements arrive mid-task; humans decide work allocation. Reported PR merge rate 67%, up from 34% the year before. - [2025 performance review](https://cognition.com/blog/devin-annual-performance-review-2025)
- Cognition (12 June 2025) argues against parallel multi-agent designs: share full context and traces, because actions carry implicit decisions that conflict; prefer one linear agent. - [Don't build multi-agents](https://cognition.com/blog/dont-build-multi-agents)

**LangGraph supervisor vs hand-written graphs** - LangChain says most real systems are custom because domain-specific architectures usually perform better; a generic supervisor is for flexibility or third-party agents. - [LangChain](https://www.langchain.com/blog/benchmarking-multi-agent-architectures)

### Inferences
| Decision | Usual owner in the sources | Why |
|---|---|---|
| Pick next task, priority order | Code | Enumerable (Symphony sort order) |
| Concurrency slots, claim, de-duplication | Code (locks or single writer) | Correctness; model-managed locks failed (Cursor) |
| Retry, backoff, stall, timeout | Code | Symphony, workflows, Stripe |
| Lint, test, push, CI loop bound | Code | Stripe deterministic nodes |
| Merge, approve, ready-for-review | Code gate plus human | Copilot |
| Status transitions | Code from observed events, or agent tool call into a handoff state | Symphony uses the latter for tracker states |
| Plan, decompose, size the fan-out | LLM | Anthropic orchestrator-workers, Cursor planners |
| Interpret free-text user messages, ambiguity | LLM, then structured output | OpenAI triage, factor 8 |
| Diagnose unexpected failure | LLM, with a bounded attempt count, then human | Stripe, factor 8 |
| "Is it actually done?" | Deterministic checks first, LLM judge for the rest, human for high risk | MAST verification failures; Cursor judge |

### Gaps
- Factory.ai droids, Sweep and Cursor's cloud/background agent product were not researched (tool budget). CrewAI and AutoGen orchestration internals were not researched either; MAST covers some frameworks of that generation.
- Devin's and Copilot's internal schedulers are not public.

## 4. Hybrid patterns: LLM as exception handler, event wakeups, deterministic scheduler plus LLM planner, human gates

### Takeaway
The recurring shape is a code-owned state machine that wakes a model only at defined judgement points and stops it at defined gates. Human gates sit at plan approval, before irreversible or high-risk actions, at merge, and after a bounded number of failed attempts.

### Cited Findings
- Exception handler: Stripe applies autofixes in code and sends only failures without an autofix to an agent node, once, then to a human. - [Stripe](https://stripe.dev/blog/minions-stripes-one-shot-end-to-end-coding-agents-part-2)
- Deterministic scheduler plus model workers: Symphony's polling orchestrator contains no model decisions; intelligence lives in the worker runs, which also perform tracker writes. - [SPEC.md](https://github.com/openai/symphony/blob/main/SPEC.md)
- Model-written plan, code-run execution: Claude writes a workflow script once and the runtime executes it; the user can inspect and approve the script or phases before launch. - [workflows](https://code.claude.com/docs/en/workflows)
- Event-driven break and resume: on a clarification or approval intent the loop saves the thread and exits; a webhook resumes it. - [12-factor, factor 8](https://github.com/humanlayer/12-factor-agents/blob/main/content/factor-08-own-your-control-flow.md)
- Events in agent teams: idle notifications, task completion hooks and automatic dependency unblocking replace polling by the lead. A teammate spawned in plan mode has its plan approved automatically on arrival unless the permission mode was changed, so that step is not a real review gate by default. - [agent teams](https://code.claude.com/docs/en/agent-teams)
- Human gates in Copilot: trigger permission, CI approval, review and merge. - [GitHub docs](https://docs.github.com/en/copilot/concepts/agents/cloud-agent/risks-and-mitigations)
- UNVERIFIED (secondary summaries of OpenAI's "Practical guide to building agents", 2025): escalate to a human when retry or action limits are exceeded, and for sensitive or irreversible actions; start with one agent and split only when instructions or tools overload it. - [guide PDF](https://cdn.openai.com/business-guides-and-resources/a-practical-guide-to-building-agents.pdf)
- Resumability: Anthropic's research system resumes from checkpoints after errors rather than restarting, combines model adaptation with retry logic, and uses rainbow deployments so running agents are not broken by releases. - [Anthropic](https://www.anthropic.com/engineering/multi-agent-research-system)

### Inferences
- For a board-style factory: code owns card status, queueing, limits and waits; an LLM turn is triggered by events code cannot classify (new free-text message, a failed check with no known fix, a phase asking a question, conflicting signals). Code should dedupe and batch events before waking the model, and should be able to handle the common path with no model call at all.
- Give the model a closed set of actions (dispatch, ask human, retry with note, park) and have code validate each one against state. A wrong choice then degrades to a rejected command rather than a corrupted board.

### Gaps
- No study found that measures "LLM as exception handler" against "LLM on every step" on the same coding workload.

## 5. Reliability: failure modes of LLM-routed orchestration vs rules, with numbers

### Takeaway
Multi-agent failures are common and mostly structural (specification, coordination, verification), not model weakness alone. Models beat brittle rules at reading ambiguous intent, but rules and caps are what contain loops and error cascades; no head-to-head study covering both cost and reliability was found.

### Cited Findings
- MAST (Cemri et al., 2025; 1,642 annotated traces): failure rates of 41% to 86.7% across seven open-source multi-agent systems (different benchmarks, so not comparable). Shares: step repetition 15.7%, reasoning-action mismatch 13.2%, unaware of termination conditions 12.4%, disobeying task spec 11.8%, incorrect verification 9.1%, no or incomplete verification 8.2%, task derailment 7.4%, failure to ask for clarification 6.8%, premature termination 6.2%. By category (summed from per-mode figures): design about 44%, inter-agent misalignment about 32%, verification about 24%. Fixes to role specs (+9.4%) and adding objective verification (+15.6%) on ChatDev helped but left completion low. - [arXiv 2503.13657v3](https://arxiv.org/html/2503.13657v3)
- Error amplification relative to a single agent: independent 17.2x, decentralised 7.8x, hybrid 5.1x, centralised 4.4x. A central checker contains errors but does not remove the amplification. - [arXiv 2512.08296v1](https://arxiv.org/html/2512.08296v1)
- OrchestraBench (5 August 2026; templated, failure-injected workflows, so mechanism probes rather than real workloads): on a 26-case routing diagnostic a keyword/flag router scored 0% on adversarial cases and a model router 100%. Tool faults recovered fully (1.0), ambiguous delegation partly (0.30), three latent semantic failure types never (0.0). Blind retry reproduced latent faults and delayed detection. Mean cascade radius rose from 0.9 (pipeline depth 3) to 4.7 (depth 7). Containment gains came mainly from a trusted state signal, not the agent's own detection. - [arXiv 2608.05263](https://arxiv.org/abs/2608.05263)
- Early failures of Anthropic's LLM orchestrator: 50 subagents for a simple query, endless search for nonexistent sources, continuing after results sufficed, subagents distracting each other. Addressed mainly by prompt-level effort rules. - [Anthropic](https://www.anthropic.com/engineering/multi-agent-research-system)
- LLM supervisor relay loses information (the "telephone" problem) and costs tokens. - [LangChain](https://www.langchain.com/blog/benchmarking-multi-agent-architectures)

### Inferences
- Use deterministic routing when the routing signal is structured (status, labels, exit codes, check results). Use a model when the signal is natural language; a keyword router is the worst of both.
- Retry policy should depend on failure class: infrastructure or tool faults get code retry; same-input semantic failures should not be blindly retried, and need new information, a different prompt or a human.
- Verification should rest on state the worker cannot fake (tests, CI, git, tracker), which matches the trusted-state result.

### Gaps
- No production data found giving rates of wrong routing or cost blowups for LLM orchestrators vs rule-based ones. Anecdotal blog figures on this were excluded.

## 6. Cost-control features in orchestrators

### Takeaway
Caps belong in code at several levels: per call, per run, per fan-out and globally. Defaults in common SDKs are unlimited, so the orchestrator has to set them.

### Cited Findings
- Claude Agent SDK: `max_turns` and `max_budget_usd` both default to no limit; results end with `error_max_turns` or `error_max_budget_usd`. Budget includes subagent spend and blocks new spawns once reached, but is checked after responses arrive, so it can overshoot by the last response plus running subagents. The session can be resumed after hitting a limit. - [agent loop](https://code.claude.com/docs/en/agent-sdk/agent-loop)
- Claude Code workflows: concurrency cap (16 default), 1,000-agent run cap, stall watchdog with bounded restarts, pause (not fail) at usage limits, at most two waits per run, cached results on resume, size guideline (advisory only). - [workflows](https://code.claude.com/docs/en/workflows)
- Symphony: global and per-state concurrency, capped exponential backoff, stall kill, max turns, claim set for idempotent dispatch, reconciliation that stops workers whose issue is closed or no longer eligible, token accounting from absolute totals to avoid double counting, latest rate-limit snapshot. - [SPEC.md](https://github.com/openai/symphony/blob/main/SPEC.md)
- OpenHands stuck detector thresholds: same action and observation 4+ times; same action erroring 3+ times; 3+ consecutive agent messages without progress; two-step alternation for 6+ cycles; repeated context-window errors. Appears to be rule-based event comparison (the page does not say so explicitly). - [OpenHands](https://docs.openhands.dev/sdk/guides/agent-stuck-detector)
- Stripe: at most two CI runs before human handoff. - [Stripe](https://stripe.dev/blog/minions-stripes-one-shot-end-to-end-coding-agents-part-2)
- Model tiering: Anthropic advises small models for easy routes; Claude Code docs advise Sonnet for teammates and Haiku for simple subagents; lower effort for routine work. - [Building effective agents](https://www.anthropic.com/engineering/building-effective-agents), [costs](https://code.claude.com/docs/en/costs)
- Output filtering by code before the model sees it (e.g. a hook that keeps only error or last lines of test logs) cuts context from tens of thousands of tokens to hundreds in the docs' example. - [costs](https://code.claude.com/docs/en/costs)

### Inferences
- Recommended minimum set for an orchestrator: global and per-phase concurrency; per-run turn and dollar budget with headroom; per-card attempt cap; circuit breaker on repeated same-error or usage-limit (pause the board); idempotency keys for dispatch and external writes; stall detection; reconciliation against external state; a cap on orchestrator wakeups per card and per hour; spend accounting that includes subagents.
- "Attempts without progress" (same diff, same failing check) is a better breaker than raw iteration count.

### Gaps
- No documented off-the-shelf "circuit breaker" for dollar spend across many runs was found in these sources beyond organisation or workspace spend limits and gateways.
- No published comparison of how much each control saves.

## Design principles (synthesis of the above; inferences)

### Takeaway
Keep the loop, state and limits in code; spend model calls on planning, language and genuine exceptions.

### Cited Findings
- See sections 1-6; each principle below derives from the sources cited there.

### Inferences
1. Default to no model call. Add one only where the input is unstructured or the answer cannot be tabulated.
2. One writer for orchestration state, and it is code. Models propose; code validates and applies.
3. Wake on events, not on turns or timers that resend large context; batch and filter first.
4. Bound every loop (Stripe: one repair round), then escalate with the evidence.
5. Verify with trusted external signals before any model judgement.
6. Parallelise only independent work; a sequential coding task goes to one agent with full context.
7. Classify failures before retrying.
8. Make every step resumable and idempotent so a crash or usage limit does not re-spend tokens.
9. Measure per decision type (tokens, wrong-route rate, escalation rate) so rules can replace recurring model decisions over time.

### Gaps
- These principles are a synthesis, not validated as a set by any single study.
