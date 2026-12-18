# Retry, escalation, stuck detection and loop state machines in agentic coding systems

Researched 2026-12-16. "Unverified" marks anything seen only in a search summary or a secondary source, with the paper itself not opened.

## How do known systems bound and structure loops?

### Takeaway
Shipped limits are layered: a small inner retry cap for mechanical errors (3 in Aider and SWE-agent), pattern-based stuck detection (3 to 6 repeats in OpenHands), and a large outer cap on turns or dollars. The outer cap is often off or generous by default.

### Cited Findings
- Aider: `max_reflections = 3`, reset per user message, so at most 4 model sends. Malformed edits, lint errors, test errors and newly mentioned files all feed this one counter. At the cap it warns "Only 3 reflections allowed, stopping." and returns control to the user (code on main, read Dec 2026) — [base_coder.py](https://raw.githubusercontent.com/Aider-AI/aider/main/aider/coders/base_coder.py)
- Aider lints edited files by default; with `--test-cmd` and `--auto-test` it runs tests after each edit and tries to fix a non-zero exit — [Aider docs](https://aider.chat/docs/usage/lint-test.html)
- SWE-agent code default: `per_instance_cost_limit` $3.00; `total_cost_limit` 0; `per_instance_call_limit` 0 — [models.py](https://raw.githubusercontent.com/SWE-agent/SWE-agent/main/sweagent/agent/models.py)
- SWE-agent `max_requeries = 3` for format errors, blocked commands and bash syntax errors; on exhaustion it exits `exit_format` and autosubmits whatever diff exists. Cost, context, total time, repeated command timeouts and environment errors also end in autosubmit (`exit_cost`, `exit_context`, ...). The total (cross-task) cost limit re-raises instead — [agents.py](https://raw.githubusercontent.com/SWE-agent/SWE-agent/main/sweagent/agent/agents.py)
- SWE-agent paper (2024, v3 Nov 2024) used a $4 per-instance limit with auto-submission on exceed — [SWE-agent paper](https://arxiv.org/html/2405.15793v3)
- OpenHands SDK: `max_iterations` default 500; `max_budget_per_run` (USD) default None, i.e. unbounded; `stuck_detection` default True — [state.py](https://raw.githubusercontent.com/OpenHands/software-agent-sdk/main/openhands-sdk/openhands/sdk/conversation/state.py)
- Claude Agent SDK: `max_turns` and `max_budget_usd` both default to no limit. Hitting them returns result subtype `error_max_turns` or `error_max_budget_usd`, with no final text but with cost, usage and `session_id`, so the session can be resumed. Structured output has its own retry limit (`error_max_structured_output_retries`) — [Claude docs: agent loop](https://code.claude.com/docs/en/agent-sdk/agent-loop)
- Claude SDK budget is checked after each response, so spend can overshoot by one response plus running subagents' spend; subagent spend counts toward the cap, and at the cap new subagents fail and background ones are stopped (needs Claude Code v2.1.217+) — [Claude docs](https://code.claude.com/docs/en/agent-sdk/agent-loop)
- Agentless (2024): no agent loop at all. Fixed localize, repair, validate pipeline; the model never chooses the next action. 40 patch samples per issue (4 edit-location sets x 10), 40 candidate reproduction tests, then filtering by tests. 32.0% (96 issues) on SWE-bench Lite at $0.70 and about 78k tokens per issue. It reports SWE-agent at $1.62 (Claude 3.5 Sonnet) and $2.53 (GPT-4o), OpenDevin $1.14, CodeR $3.34; Moatless ($0.14 to $0.17) and AutoCodeRover ($0.45) were cheaper — [Agentless](https://arxiv.org/html/2407.01489v2)
- Cursor: stop/subagentStop hooks have a `loop_limit` on automatic follow-ups, default 5, null removes it (unverified: community blogs and GitHub repos in search results, not official docs) — [SwiftLee](https://www.avanderlee.com/ai-development/agent-hooks-claude-code-cursor-codex/), [mempalace guide](https://github.com/MemPalace/mempalace/blob/develop/website/guide/cursor-hooks.md)

### Inferences
- "Finish with what you have" (SWE-agent autosubmit) and "stop and report, resumable" (Claude SDK, Aider) are the two common cap behaviours. For an unattended board, the second keeps the work recoverable; the first only makes sense if a verifier follows.
- Because the SDK has no default caps, a host such as Factory must set them itself per run.

### Gaps
- No reliable source found for Devin (ACU/session limits) or GitHub Copilot coding agent session limits; Cursor agent's own tool-call or iteration caps also not found.

## Diminishing returns of retries

### Takeaway
Most of the gain from in-context repair arrives in the first 1 to 3 attempts; later attempts add little. A fresh attempt (new context, or an independent sample) often competes with or beats another repair turn.

### Cited Findings
- "Is Self-Repair a Silver Bullet?" (Olausson et al., v5 Feb 2024; CodeLlama, GPT-3.5, GPT-4 on HumanEval and APPS): once repair cost is counted, gains are often modest, vary within and between datasets, and are sometimes absent; i.i.d. resampling without repair is equal or better in several cases, especially at small budgets; repair helps more when the budget is also spread across diverse initial samples — [paper](https://arxiv.org/html/2306.09896v5)
- Same paper: the bottleneck is feedback. Stronger-model feedback helps substantially. Replacing GPT-4's self-feedback with human feedback raised repair success 1.58x (33.3% to 52.6% overall; competition-level 3.67% to 14.67%) — [paper](https://arxiv.org/html/2306.09896v5)
- Debugging Decay Index (v2 Jul 2025): "most models lose 60-80% of their debugging capability within just 2-3 attempts" (abstract) — [paper](https://arxiv.org/html/2506.18403)
- Same paper, fresh start (drop debugging history and regenerate) within a six-attempt budget: llama3.1:8b 72.56% to 82.32%; deepseek-coder-v2:16b 84.15% to 92.07% (tokens about 108k to 89k); mistral:instruct 54.27% to 62.80%. Not universal: devstral:24b 94.51% to 93.90%, codestral:22b 89.02% to 88.41%. Small HumanEval-style setting; the paper has internal inconsistencies (text vs table) — [paper](https://arxiv.org/html/2506.18403)
- "Is Three the Magic Number?" (6 Jul 2026; Gemma-4-31B-it, Qwen3.5-27B, gpt-4o-mini; code generation, test generation, translation): first three to four repair steps give most gains, near zero after about steps 5 to 7. Relative improvement per step 1..5, OpenCodeInterpreter with tests: 4.6, 0.7, 0.3, 0.3, 0.0%; INTERVENOR: 6.7, 1.7, 1.2, 1.9, 0.2%; CASCADE: 14.3, 3.1, 3.0, 0.4, 0.0%. No explicit cap recommended — [paper](https://arxiv.org/html/2607.05197v1)
- SWE-agent trajectories: resolved runs had median $1.21 and 12 steps; unresolved had mean $2.52 and 21 steps (median vs mean, not like for like). 93.0% of resolved instances submitted before exhausting budget vs 69.0% of all — [SWE-agent paper](https://arxiv.org/html/2405.15793v3)
- SWE-agent: an edit attempt has 90.5% chance of eventually succeeding, but 57.2% after one failed edit. 51.7% of trajectories (1,185 of 2,294) had at least one failed edit — [SWE-agent paper](https://arxiv.org/html/2405.15793v3)
- Agentless: performance plateaus around 40 patch samples; a single greedy sample per location set fixes about 80 issues vs 96 selected; 126 (42.0%) if an oracle picked from all samples — [Agentless](https://arxiv.org/html/2407.01489v2)
- "Hard Issue, Weak Model, or Bad Run?" (5 Nov 2026, SWE-bench Verified): run-to-run variation is 42% of outcome variation vs 4.6% for issue-specific model specialization; issue difficulty 53% in the repeated-run pilot. So a rerun has real room to help, but trajectory-based failure predictors (AUROC about 0.6) cannot tell a bad run from a hard issue — [paper](https://arxiv.org/html/2611.08285)

### Inferences
- A defensible default: about 2 in-context repair turns, then at most one fresh-context attempt (preferably with stronger model or better feedback), then stop and ask. This is a synthesis; no source tests exactly this policy.
- Retries are worth more when the feedback is new and objective (test output) than when the model critiques itself.
- A failed, expensive run is a weak bet to continue: cost and step counts are about double for unresolved runs.

### Gaps
- No source found giving, for a current frontier model in a repository-level coding agent, the conditional success rate of the 2nd and 3rd full attempt after a failed 1st.
- The older repair-decay numbers are from small models and function-level benchmarks; transfer to today's agents is unverified.

## Stuck and loop detection

### Takeaway
Published heuristics are simple and cheap: compare recent (action, result) pairs ignoring IDs, count identical errors, nudge once, then stop. Failure studies show repetition and not knowing when to stop are among the most common agent failures.

### Cited Findings
- OpenHands SDK stuck detector defaults: identical action+observation 4 times; same action with same error: nudge at 3, stop at 4; 3 consecutive agent messages with no action or user input (monologue); alternating A/B pattern over 6 events. Window resets at the last user message; parallel calls count as one attempt. The context-window-error loop check is a TODO that returns False — [stuck_detector.py](https://raw.githubusercontent.com/OpenHands/software-agent-sdk/main/openhands-sdk/openhands/sdk/conversation/stuck_detector.py), [types.py](https://raw.githubusercontent.com/OpenHands/software-agent-sdk/main/openhands-sdk/openhands/sdk/conversation/types.py)
- OpenHands nudge text tells the agent that repeating the exact call "will not work" and to correct arguments or change approach — [stuck_detector.py](https://raw.githubusercontent.com/OpenHands/software-agent-sdk/main/openhands-sdk/openhands/sdk/conversation/stuck_detector.py)
- SWE-agent failure analysis (248 unresolved SWE-bench Lite instances): incorrect or overly specific implementation about 52% combined; cascading failed edits 23.4% — [SWE-agent paper](https://arxiv.org/html/2405.15793v3)
- SWE-agent lint guardrail on edits: 18.0% resolved with it vs 15.0% without (10.3% with no edit command) — [SWE-agent paper](https://arxiv.org/html/2405.15793v3)
- MAST, "Why Do Multi-Agent LLM Systems Fail?" (Mar 2025, v3 Oct 2025; 1,600+ traces, 7 frameworks, 14 modes): step repetition 15.7% (highest), reasoning-action mismatch 13.2%, unaware of termination conditions 12.4%, disobey task spec 11.8%, incorrect verification 9.1%, no/incomplete verification 8.2%, premature termination 6.2%. Categories: system design about 44%, inter-agent misalignment about 32%, task verification about 24% — [MAST](https://arxiv.org/html/2503.13657v3)

### Inferences
- A host that only sees run results can still apply the same idea one level up: hash the failing check output and diff; if two attempts give the same failure or an empty/unchanged diff, stop retrying.
- Step repetition plus termination-unawareness (about 28% of MAST labels) argue for termination being decided by the harness, not the model. MAST covers multi-agent systems, so the transfer to single coding agents is an inference.

### Gaps
- No controlled study found measuring how much cost a stuck detector saves or how often it kills a run that would have succeeded.

## Model cascading and escalation

### Takeaway
"Cheap first, escalate on a verifiable failure" saves money when the cheap model succeeds often and failure is cheap to detect; 2026 coding-agent studies report roughly 16 to 35% savings in the measured settings, far below FrugalGPT's headline 98% on non-agentic QA-type tasks. Routing between cheap recovery and escalation after a failure does better than always escalating.

### Cited Findings
- FrugalGPT (May 2023): LLM cascade matches the best single model (GPT-4) with up to 98% lower cost, or +4% accuracy at equal cost — [FrugalGPT](https://arxiv.org/abs/2305.05176)
- RouteLLM (Jun 2024, v4 Feb 2025), savings vs GPT-4 at 50% quality-gap recovered: MT Bench 3.66x (95% of GPT-4 quality), MMLU 1.41x (92%), GSM8K 1.49x (87%); at 80%: 2.49x, 1.14x, 1.27x. Abstract: over 2x "in certain cases". These are pre-generation routers on chat/QA benchmarks, not coding agents — [RouteLLM](https://arxiv.org/html/2406.18665v4)
- Timeout cascades for coding agents (18 Nov 2026, SWE-bench Verified): GLM-4.7-Flash (30B) first, escalate to GLM-4.7 (355B) on timeout, empty patch, syntax error or failed tests; large model restarts from the original state. GPU-hours 2,585 to 2,160 (-16.4%), easy tasks -33.5%; resolve rate 73.4% vs 71.2% large-only; oracle-style task router -17.9% — [paper](https://arxiv.org/html/2611.24324v1)
- Same paper: mean runtime rises from 41.6 min (large only) to 65.5 min (30-min small timeout) and 84.5 min (120-min). Cheapest setting was the longest timeout swept (120 min). Small vs large resolve rate: easy 62% vs 77%, medium 36% vs 68%, hard 2% vs 36% — [paper](https://arxiv.org/html/2611.24324v1)
- CodeRescue (21 Jul 2026), recovery after a cheap model fails (test split n=360; solve rate, mean cost in millidollars): always-reflect 0.275 / 1.24; always-replan 0.453 / 1.59; always-escalate 0.686 / 7.22; learned router 0.817 / 5.51; calibrated point 0.717 / about 2.56. Oracle view: 28% of failures solvable only by cheap recovery, 45% only by escalation, 27% by either — [CodeRescue](https://arxiv.org/html/2607.19338v1)
- "Hard Issue, Weak Model, or Bad Run?": sending every failure to one fixed second model gains +6.91 pp over the best single model (95% CI -4.67 to 9.15, so not clearly significant), attributed to the extra attempt rather than better model matching; per-issue routing +0.09 pp — [paper](https://arxiv.org/html/2611.08285)
- Self-repair study: stronger-model feedback to a weaker model gives substantially larger gains than self-feedback — [paper](https://arxiv.org/html/2306.09896v5)
- Anthropic (Dec 2024) recommends routing as a workflow pattern, e.g. easy questions to smaller cheaper models, hard ones to more capable — [Building effective agents](https://www.anthropic.com/engineering/building-effective-agents)

### Inferences
- Escalation triggers should be harness-observable facts (tests failed, empty diff, timeout), which all three coding cascades rely on in some form.
- A cascade is not free in latency, and it wastes spend on hard tasks; a routing hint that sends known-hard work straight to the strong model should help.
- Escalating feedback only (strong model reviews, cheap model fixes) is a middle option supported for function-level code by the self-repair study; not verified for agents.

### Gaps
- No dollar-denominated cascade result found for commercial models (e.g. Haiku/Sonnet/Opus) in a repository-level coding agent; the timeout paper measures GPU-hours on self-hosted models.
- Unverified leads not opened: SWE-Router (early-turn escalation) via [AgentPatterns.ai](https://agentpatterns.ai/patterns/agent-design/trajectory-conditioned-model-escalation/); "Escalate on Failure" single-model mode switching [2611.38055](https://arxiv.org/pdf/2611.38055).

## State-machine and workflow approaches

### Takeaway
Putting control flow in code (fixed pipeline or state machine) and leaving only bounded steps to the model buys predictability and, in published cases, large cost savings. Durable execution adds replayable determinism for the orchestration, not for model output.

### Cited Findings
- Anthropic (19 Dec 2024): workflows orchestrate models through "predefined code paths"; agents direct their own process. Agents trade latency and cost for performance, compound errors, and commonly need stopping conditions such as a maximum iteration count; checkpoints for human feedback; evaluator-optimizer loops fit when criteria are clear and iteration measurably helps — [Building effective agents](https://www.anthropic.com/engineering/building-effective-agents)
- StateFlow (arXiv 2403.11322, NeurIPS 2024): LLM workflow as a state machine; with GPT-3.5, 13% and 28% higher success than ReAct on InterCode SQL and ALFWorld at 5x and 3x less cost (seen in search summary; v1 reported smaller gains over a refined ReAct) — [StateFlow](https://arxiv.org/html/2403.11322v5)
- Agentless: a fixed pipeline beat or matched contemporary agents at lower cost on SWE-bench Lite in 2024 (figures in the first section) — [Agentless](https://arxiv.org/html/2407.01489v2)
- LangGraph: a graph that exceeds `recursion_limit` steps raises `GRAPH_RECURSION_LIMIT`, typically from a cycle; the limit is configurable per invocation — [LangChain docs](https://docs.langchain.com/oss/python/langgraph/errors/GRAPH_RECURSION_LIMIT)
- Temporal: workflow definitions must be deterministic so they can be replayed; non-deterministic work (API calls) goes in Activities. Default activity retry: 1 s initial, backoff 2.0, max interval 100x, unlimited attempts, no non-retryable errors. Workflows are not retried by default because replay repeats the same logic — [Temporal retry policies](https://docs.temporal.io/encyclopedia/retry-policies)

### Inferences
- Temporal-style unlimited exponential retry suits transient infrastructure errors (rate limits, network), not "the agent failed the task". Keep two separate retry classes with separate counters.
- A pure engine that takes commands and emits events (Factory's `Engine::dispatch`) is already the deterministic side of this split; agent runs are the "activities".

### Gaps
- LangGraph default recursion limit value not stated on the page fetched.
- No study found isolating the effect of "explicit state machine" from other changes on a current repository-level coding benchmark.

## Budget policies

### Takeaway
Common practice is a per-task cap in dollars or turns with a defined exit: submit partial work (SWE-agent) or return a typed, resumable error (Claude SDK). Evidence on the ideal cap size is thin, but successful runs tend to finish well under it.

### Cited Findings
- SWE-agent: $3 per instance in current code, $4 in the paper; at the cap, autosubmit the current diff — [models.py](https://raw.githubusercontent.com/SWE-agent/SWE-agent/main/sweagent/agent/models.py), [paper](https://arxiv.org/html/2405.15793v3)
- SWE-agent: resolved runs median $1.21 vs unresolved mean $2.52 — [paper](https://arxiv.org/html/2405.15793v3)
- Claude SDK: error result subtype at the cap, with cost and session id; can overshoot by one response; budget accumulates across messages in a streaming session and `/clear` resets it — [Claude docs](https://code.claude.com/docs/en/agent-sdk/agent-loop)
- Claude SDK also offers per-session and per-subagent `effort` levels to trade reasoning depth for cost — [Claude docs](https://code.claude.com/docs/en/agent-sdk/agent-loop)
- OpenHands: optional `max_budget_per_run` (USD), unbounded by default; a resumed conversation keeps its cap — [state.py](https://raw.githubusercontent.com/OpenHands/software-agent-sdk/main/openhands-sdk/openhands/sdk/conversation/state.py)
- Debug-loop budgets should be explicit, reported variables given early saturation — [repair-loop study, 2026](https://arxiv.org/html/2607.05197v1)

### Inferences
- Budget at two levels: per run (SDK `max_budget_usd`, leaving headroom) and per card across attempts (tracked by the engine), so retries and escalations cannot multiply the per-run cap unnoticed.
- At the cap: keep the diff and session id, record the reason, run the cheap verifier on what exists, and surface to the human rather than silently retrying.
- Calibrate caps from the project's own successful runs (e.g. a high percentile of their cost), not a fixed number from a benchmark.

### Gaps
- No source found comparing cap policies (hard stop vs autosubmit vs model downgrade) or giving a principled method to choose cap size.
