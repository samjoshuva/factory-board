# Published cost figures and case studies: AI coding agents and LLM code review

Research date: 2026-12-16. All money is USD as published. Figures marked "computed" are simple arithmetic by the researcher. Page contents were read through a summarising fetch tool, so re-check exact wording against the source before quoting. Several long pages (the two 2026 arXiv papers, Agentless) were only partly read.

## 1. Cost per task / per attempt for coding agents

### Takeaway
On SWE-bench-style tasks, published costs run from about $0.15 to $3 per attempt, with tokens from about 40k to 2M+. Interactive multi-turn sessions on frontier models in 2026 run about $1.60 to $7 per twelve turns. The same task can differ by about 2x in cost from run to run (up to 30x at the extreme).

### Cited Findings

Table A. SWE-bench Lite, average per issue (2024 models; Table 1 of Agentless v2) — [Agentless, arXiv 2407.01489v2](https://arxiv.org/html/2407.01489v2)

| Agent | Model | $ / issue | Tokens / issue |
|---|---|---|---|
| Moatless | GPT-4o | 0.14 | not reported |
| Moatless | Claude 3.5 Sonnet | 0.17 | not reported |
| AutoCodeRover | GPT-4 | 0.45 | 38,663 |
| SpecRover | GPT-4o + Claude 3.5 Sonnet | 0.65 | not reported |
| Agentless | GPT-4o | 0.70 | 78,166 |
| SIMA | GPT-4o | 0.82 | not reported |
| OpenDevin (OpenHands) CodeAct 1.8 | Claude 3.5 Sonnet | 1.14 | not reported |
| SWE-agent | Claude 3.5 Sonnet | 1.62 | 521,208 |
| SWE-agent | GPT-4 | 2.51 | 245,008 |
| SWE-agent | GPT-4o | 2.53 | 498,346 |
| CodeR | GPT-4 | 3.34 | 323,802 |

- The first version of Agentless reported $0.34 per issue; v2 reports $0.70. Cite the version — [v1](https://arxiv.org/html/2407.01489v1), [v2](https://arxiv.org/html/2407.01489v2)
- Agentless stage costs (ablation, do not sum to the total): localisation $0.02 to $0.07; repair with 40 samples $0.22 to $0.29; patch selection from $0.00 (majority vote) to $0.25 cumulative once reproduction tests are generated — [Agentless v2](https://arxiv.org/html/2407.01489v2)

Table B. SWE-bench Verified, OpenHands harness, 2026 models (Bai et al., "How Do AI Agents Spend Your Money?", latest version) — [arXiv 2604.22750](https://arxiv.org/html/2604.22750)

| Item | Figure |
|---|---|
| Mean tokens per task across 12 models | about 2.00M |
| GPT-6 Astra tokens per task | about 0.7M |
| Kimi K3 | about 1.5M |
| Claude Opus 5 (95% resolved) | about 2.3M |
| $ per resolved task: Claude Sonnet 5 / Kimi K3 / GPT-6 Astra | 0.85 / 0.90 / 1.95 |
| Sonnet 5 per task with vs without cache discount | $0.74 vs $4.09 (5.5x) |
| Most vs least expensive problem (mean over models) | $3.16 vs $0.37 |
| mini-SWE-agent vs OpenHands tokens (mean of 4 models) | 0.34M vs 1.60M |
| Input share of tokens (OpenHands) | 98.9% |
| Output share of tokens / of dollars (OpenHands) | 1 to 5% / 26% |
| Sonnet 4.5 phase analysis: cache reads | 95% of tokens, 52% of cost |
| Sonnet 4.5: output | 0.8% of tokens, 22% of cost |
| Sonnet 4.5: uncached input + cache writes | 4% of tokens, 26% of cost |
| Same task, most vs least expensive run | mean 2.39x, median 2.03x tokens; 2.15x dollars |

- The abstract as surfaced in search says runs on the same task differ by up to 30x in total tokens, accuracy peaks at intermediate cost, and models predict their own token use poorly (correlation up to 0.39) and underestimate it — [arXiv 2604.22750v2](https://arxiv.org/pdf/2604.22750v2). Note that v2 (search snippet) discusses GPT-5.2 and Sonnet 4.5 while the current HTML version discusses newer models.

Table C. Aider polyglot benchmark (225 Exercism tasks, not SWE-bench; 2025) — [Aider leaderboard](https://aider.chat/docs/leaderboards/). $/task is computed (total / 225).

| Model (date) | Pass | Total run $ | $ / task (computed) |
|---|---|---|---|
| DeepSeek-V3.2-Exp Reasoner (2025-10-03) | 74.2% | 1.30 | 0.006 |
| gpt-4.1 (2025-04-14) | 52.4% | 9.86 | 0.044 |
| o3 high (2025-06-25) | 81.3% | 21.23 | 0.094 |
| Claude Sonnet 4, 32k thinking (2025-05-24) | 61.3% | 26.58 | 0.118 |
| GPT-5 high (2025-08-23) | 88.0% | 29.08 | 0.129 |
| Gemini 2.5 Pro, 32k thinking (2025-06-06) | 83.1% | 49.88 | 0.222 |
| Claude Opus 4, 32k thinking (2025-05-25) | 72.0% | 65.75 | 0.292 |

Table D. Claude Code and another harness (puq code), mean per session, high effort, Sep to Nov 2026 — [Torun and Yilmaz, arXiv 2612.11850](https://arxiv.org/html/2612.11850v1) (authors build puq code, so they have an interest; most differences are reported as not statistically resolved)

| Session | Claude Code | puq code |
|---|---|---|
| Sonnet 5.5, 4 turns, clean profile | $0.215 | $0.174 |
| Opus 5.5, 4 turns, clean profile | $0.487 | $0.479 |
| Sonnet 5.5, 12 turns, clean | $1.80 | $1.59 |
| Opus 5.5, 12 turns, clean | $3.58 | $3.28 |
| Sonnet 5.5, 4 turns, everyday developer profile | $0.400 | $0.194 |
| Opus 5.5, 4 turns, everyday profile | $1.015 | $0.494 |
| Fable 5.1, 4 turns, everyday profile | $1.610 | $1.362 |

- Twelve-turn Claude Code sessions: Sonnet 4.46M cache reads, 127k cache writes, 58.8k output; Opus 6.95M, 151k, 71.7k — [arXiv 2612.11850](https://arxiv.org/html/2612.11850v1)
- In 4-turn sessions output was the largest cost share (45% Sonnet, 51% Opus); in 12-turn sessions cache reads were (52% Sonnet, 41% Opus) — [arXiv 2612.11850](https://arxiv.org/html/2612.11850v1)
- Sonnet 5.5 cache reads were priced at $0.20/MTok in that study; the paper says the current rate is $0.10 — [arXiv 2612.11850](https://arxiv.org/html/2612.11850v1)
- Multiplier rules of thumb: agents use about 4x the tokens of chat, multi-agent systems about 15x; token use alone explained 80% of performance variance on BrowseComp (research, not coding) — [Anthropic engineering, multi-agent research system (2025)](https://www.anthropic.com/engineering/multi-agent-research-system)

Products (pricing, not measured per-task cost):
- Devin: secondary sources give $2.25 per ACU (about 15 minutes of work) on an older Pro plan; they also say self-serve moved to subscription tiers in April 2026 and another says no standard ACU price is published. Unverified — [DEV post](https://dev.to/jovan_chan_9500711396d4e6/devin-20-review-2026-the-500-ai-engineer-is-now-20-and-bundled-with-windsurf-2h2e), [Lindy](https://www.lindy.ai/blog/devin-pricing.md)
- GitHub Copilot moved from premium request units to usage-based AI Credits on 2026-06-01 (secondary; not checked against GitHub's billing docs) — [DEV post](https://dev.to/gabrielanhaia/the-flat-rate-ai-coding-subscription-era-is-ending-eae)

### Inferences
- Calibration for one issue-to-patch loop: "cheap" is roughly under $0.50 and under 500k tokens; "typical" $0.75 to $2 and about 1 to 2M tokens (mostly cache reads); "expensive" above $3 to $5 or above 5M tokens. These bands are the researcher's synthesis of tables A, B and D.
- Token counts across 2024 and 2026 tables are not comparable in cost terms: caching changed the price per token by roughly 5x or more.

### Gaps
- No vendor-published cost per task found for Devin, Cursor agent or Copilot coding agent.
- Per-model cache breakdown and price list of arXiv 2604.22750 (its Appendix G) not read.
- The swebench.com Verified page fetched gave no cost figures. An aggregator lists about $0.55 to $0.75 per instance for Claude Opus 4.5/4.6 on mini-SWE-agent ([developersdigest](https://www.developersdigest.tech/benchmarks/swe-bench)), unverified. Princeton HAL reports whole-run totals on Verified Mini (e.g. Sonnet 4.5 High $463.90 at 72%; Opus 4.1 High $1,599.90 at 54%) — [HAL](https://hal.cs.princeton.edu/swebench_verified_mini).

## 2. Cost of LLM code review and judge pipelines

### Takeaway
Published per-review costs span about 25x: roughly $1 to $1.50 per run for diff-focused bots (Cursor Bugbot, Greptile Base) up to $15 to $25 for Anthropic's multi-agent Code Review. Cost scales with pushes, review level and number of candidate findings to verify.

### Cited Findings

| Product | Published cost per review | Basis / date | Source |
|---|---|---|---|
| Anthropic Claude Code Review | $15 to $25 average, about 20 min | token-billed; launch 2026-03-09 (vendor figure) | [Anthropic blog](https://claude.com/blog/code-review) |
| Cursor Bugbot | $1.00 to $1.50 average per run (per run, not per PR) | usage-based, 2026 (vendor figure) | [Cursor help](https://cursor.com/help/account-and-billing/bugbot-usage-based-billing.md), [Cursor blog May 2026](https://cursor.com/blog/may-2026-bugbot-changes) |
| Greptile | Base $1, Plus $3, Apex $10, TREX run $3 (list price, not cost) | pricing page, read 2026-12 | [Greptile pricing](https://www.greptile.com/pricing) |
| CodeRabbit | per seat (about $24/user/month annual on the entry paid tier), no per-review price | secondary, unverified | [DEV post](https://dev.to/rahulxsingh/coderabbit-pricing-in-2026-free-tier-pro-plans-and-enterprise-costs-1pc4) |

- Claude Code Review findings by PR size (Anthropic internal, marketing-adjacent): over 1,000 changed lines, 84% get findings (avg 7.5); under 50 lines, 31% (avg 0.5); under 1% of findings marked incorrect — [Anthropic blog](https://claude.com/blog/code-review)
- Its cost "scales with the review level, the size of the change, the complexity of the surrounding code, and how many candidate issues need verification". Triggers: once per PR, after every push (multiplies by push count) or manual; drafts and fork PRs are skipped automatically. Spend can be capped monthly — [Claude Code docs, Code Review costs](https://code.claude.com/docs/en/code-review-costs)
- GitHub Copilot code review (2026-07-10): replacing its own exploration tools with shared CLI tools first raised cost in offline tests; after rewriting instructions to start from the diff, narrow with grep/glob and read only focused ranges, average review cost fell about 20% at the same quality. No absolute figures — [GitHub blog](https://blog.github.com/ai-and-ml/github-copilot/better-tools-made-copilot-code-review-worse-heres-how-we-actually-improved-it/)
- GitHub also reports removing line-number prefixes and compressing output each cut prompt tokens per review about 5% (search snippet) — [GitHub blog](https://blog.github.com/ai-and-ml/github-copilot/how-we-make-ai-coding-more-cost-efficient-without-sacrificing-task-quality/)
- Judge cascades: a cheap judge first, escalating only low-confidence items (research, not deployment) — [Trust or Escalate, arXiv 2407.18370](https://arxiv.org/pdf/2407.18370)
- A survey paper warns that when the small judge is near chance, a confidence-gated cascade escalates 92.3 to 100% of items and the saving disappears (search summary, not read in full) — [arXiv 2610.33775](https://arxiv.org/pdf/2610.33775)

### Inferences
- A self-run reviewer costing under $1 per small PR would be cheap against these list prices; $15+ per PR is the premium, deep multi-agent tier. The price of a bot subscription is not its token cost.
- With review-per-push, a PR with four pushes can cost four times the headline figure.

### Gaps
- No vendor publishes tokens per review.
- No per-run figure found for the Claude Code GitHub Action, the local /code-review command, or Sourcegraph.
- No production case study with cost per LLM-judge evaluation found.

## 3. Anthropic's published Claude Code cost statistics and guidance

### Takeaway
Enterprise average is about $13 per developer per active day and $150 to $250 per month, with 90% of users under $30 per active day. The guidance is mostly about keeping context small, using cheaper models for simple work and limiting parallel agents.

### Cited Findings
All from [Claude Code docs, Manage costs effectively](https://code.claude.com/docs/en/costs) (read 2026-12-16) unless noted.
- About $13 per developer per active day; $150 to $250 per developer per month; below $30 per active day for 90% of users. (Older versions of this page quoted lower averages; use the current figure.)
- Agent teams use about 7x more tokens than standard sessions when teammates run in plan mode.
- Subagents and dynamic workflow agents each send their own requests; delegating verbose work to subagents keeps the main context small but still draws usage.
- Long sessions: the full conversation is re-sent with every tool-result batch (at cached rate); a break longer than the cache lifetime reprocesses the full context. Scheduled tasks, background check-ins, cross-session messages and compaction also send large contexts.
- Unexpected API spend "usually traces back to" long sessions never cleared or Opus left as default.
- Practices: `/clear` between tasks; custom compaction instructions; Sonnet for lighter work, `model: haiku` for simple subagents; disable unused MCP servers (tool definitions are deferred by default) and prefer CLI tools such as `gh`; code-intelligence plugins; hooks that filter output (example: a 10,000-line log cut to the ERROR lines, "tens of thousands of tokens to hundreds"); keep CLAUDE.md under 200 lines and move workflows to skills; lower effort/thinking (thinking billed as output, default budget can be tens of thousands of tokens per request); plan mode; specific prompts; give verification targets.
- Example `/usage` output in the docs: 1.2k input, 5.3k output, 940k cache read, 50k cache write = $0.55 on claude-sonnet-4-6.
- Measurement aids: `--max-budget-usd`, OpenTelemetry per-user token and cost metrics, a prompt-cache hit line in `/usage`.

### Inferences
- For an unattended loop, $13 per developer-day is a useful anchor: one agent task costing $15+ equals more than a whole average interactive day.

### Gaps
- No published Anthropic percentage for how much MCP or subagents raise cost, beyond the 7x (agent teams) figure.

## 4. Case studies of large cost reductions

### Takeaway
Documented, measured reductions are mostly 20 to 65% per change: enabling and stabilising prompt caching, moving deterministic reads out of the agent, gating out unnecessary calls, and routing to a smaller model. Claims of 90%+ are mostly unverified blog posts.

### Cited Findings

| Who (date) | Change | Before to after | Source / strength |
|---|---|---|---|
| Tars (2026-09-22) | Turned on Anthropic caching (never enabled), stable-to-volatile prompt order, sticky routing, stable tool definitions | cached input 26.4% to 74.5%; $0.86 to $0.32 per MTok input (-63%); Anthropic traffic $2.24 to $0.69 (-69%); 16 days vs 14 days | [Tars engineering](https://hellotars.com/blog/engineering/cutting-llm-costs-with-prompt-caching); vendor blog, measured, not coding-specific |
| GitHub Agentic Workflows (2026-05-07, updated 05-13) | Deterministic data reads moved into pre-agent CLI steps (Auto-Triage) | -62% "effective tokens" over 109 runs (about 7.8M ET saved) | [GitHub blog](https://blog.github.com/ai-and-ml/github-copilot/improving-token-efficiency-in-github-agentic-workflows/) |
| same, Security Guard | Relevance gate: skip the LLM for PRs not touching security-sensitive files | -43% | same |
| same, Smoke Claude | MCP tool pruning plus switch to Haiku | -59% | same |
| same, other workflows | not specified | Compiler Quality -19% (12 runs); Attribution -37% (8 runs); Contribution Check +5% (heavier workload) | same |
| Copilot code review (2026-07-10) | Diff-first instructions with grep/glob/view | about -20% cost per review | [GitHub blog](https://blog.github.com/ai-and-ml/github-copilot/better-tools-made-copilot-code-review-worse-heres-how-we-actually-improved-it/) |
| puq code harness (Sep to Oct 2026) | Test-output digest with 8k cap, stable prefix, fixed uncached tail, fewer calls | 12-turn session: Opus $6.70 to $3.28 (-51%), Sonnet $2.22 to $1.59 (-28%); only the Opus tail fix is statistically resolved | [arXiv 2612.11850](https://arxiv.org/html/2612.11850v1) |
| same | Effort high to medium | -17% to -40%, all tests still passing | same |
| same | Routing Opus to Sonnet by a decision model (decision cost under 0.1% of session) | 6-turn $1.09 to $0.38 (-65%); hard 10-turn $1.82 to $0.65 (-64%) | same |
| same | Cache defect fixes | cache writes per 8-turn Opus session 232k to 44k ($1.45 to $0.28) | same |

- In GitHub's study, removing eight unused MCP tools from one workflow did not reduce effective tokens in that case, while pruning elsewhere cut 8 to 12 KB per call. One workflow called a single search tool 342 times in a run (58% of tool calls); another was stuck in a 64-turn fallback loop because of a bad bash allowlist — [GitHub blog](https://blog.github.com/ai-and-ml/github-copilot/improving-token-efficiency-in-github-agentic-workflows/)
- Unverified: "94% cut with three-layer caching" ([DEV](https://dev.to/anilatambharii/how-we-cut-llm-api-costs-by-94-a-3-layer-caching-strategy-145l)); "$12,340 to $3,680 per month" via caching and routing ([DZone](https://dzone.com/articles/reduce-llm-api-costs), attribution to this URL inferred from search summary).

### Inferences
- The order of attack that the measured cases support: stop unnecessary calls (deterministic gates and pre-fetch), fix cache hits, route or lower effort, then trim context and output.
- The single-turn optimisations in arXiv 2612.11850 (40 to 61% on Haiku 4.5) did not hold in multi-turn sessions, so one-shot measurements can mislead.

### Gaps
- No large engineering organisation was found publishing a before/after dollar cost per merged PR.
- No batch-API case study for agent pipelines was found.

## 5. Share of spend in verification/review vs generation

### Takeaway
Two academic studies put review/verification at more than half of tokens in multi-agent pipelines. This is evidence about specific research frameworks, not production coding agents.

### Cited Findings
- ChatDev with GPT-5 reasoning (gpt-5-2025-08-07), 30 tasks: Code Review 59.4% of tokens, Code Completion 26.8% (only 6 tasks), Documentation 20.1%, Testing 10.3% (12 tasks), Coding 8.6%, Design 2.4%. Shares are per-phase averages and do not sum to 100%. Overall 53.9% input, 24.4% output, 21.6% reasoning — [Tokenomics, arXiv 2601.14470](https://arxiv.org/html/2601.14470) (Jan 2026, preliminary)
- SWE-Review (issue resolution): review's share of tokens rises as the generator gets weaker, from 36% up to 66% (search summary only) — [arXiv 2607.06065](https://arxiv.org/pdf/2607.06065)
- In Agentless, patch validation with generated reproduction tests is the largest selection cost ($0.25 cumulative, against $0.29 for repair sampling) — [Agentless v2](https://arxiv.org/html/2407.01489v2)

### Inferences
- Independent review and test generation can cost as much as or more than writing the code, so review caps, cheap reviewers and rules-first routing have a large lever.
- A weak (cheap) generator can shift spend into review, so cheaper generation is not automatically cheaper per accepted change.

### Gaps
- No company running an agent fleet was found publishing a verification vs generation spend split.

## 6. Known cost blowups

### Takeaway
The recurring failure shapes are unbounded loops or retries, recursive subagent fan-out, kills that do not stop children, and background features re-sending full context. Most reports are user-filed or retold, so treat amounts as anecdotes.

### Cited Findings
- "$47K agent loop": four LangChain agents, two (analyser and verifier) stuck in a clarification loop for about 11 days; no step cap or per-conversation budget. This DEV account is a retelling of a Medium post; its weekly figures ($127, $891, $6,240, $18,400) sum to about $25.7k, not $47k. Unverified — [DEV](https://dev.to/gabrielanhaia/the-agent-that-spent-47k-on-itself-an-autonomous-loop-postmortem-3313)
- Claude Code issue: subagents spawning children 50+ levels deep, permission denials prompting more spawning (user report) — [anthropics/claude-code #68619](https://github.com/anthropics/claude-code/issues/68619)
- Recursive subagent loop, about 800k tokens, $27.60, near-zero output (user report, third-party mirror) — [claudeissues 69578](https://claudeissues.com/issue/69578-bug-report-uncontrolled-sub-agent-recursive-loop-caused-800k-token-consumption-2)
- TaskStop did not stop subagent children; about 750k tokens billed after kill (user report, mirror) — [claudeissues 82104](https://claudeissues.com/issue/82104-taskstop-does-not-stop-subagent-children-750k-tokens-billed-after-kill-with-no-l)
- A status-line summary feature reportedly re-sent whole conversations to Opus every 30 seconds per running agent, about 15% of one author's bill (search summary, unverified) — [Level Up Coding](https://levelup.gitconnected.com/i-ran-a-background-check-on-claude-codes-agents-15-of-my-bill-was-a-status-line-e0e8b7eb4769)
- GitHub's own workflows: one tool called 342 times in a run; a 64-turn fallback loop from a blocked command (first-party) — [GitHub blog](https://blog.github.com/ai-and-ml/github-copilot/improving-token-efficiency-in-github-agentic-workflows/)
- Retrying agent on a malformed API response adding each failure to context, "$10,000 AWS bill" (framed in a how-to guide; unverified as an incident) — [AWS Builder Center](https://builder.aws.com/content/3FemiD2KFjeKbKBfOuXWze0ILIF/woke-up-to-a-dollar10000-aws-bill-how-to-stop-runaway-amazon-bedrock-agent-loops-before-they-drain-your-wallet)
- Cache misses as a quiet blowup: without cache discounts the same Sonnet 5 runs would cost 5.5x — [arXiv 2604.22750](https://arxiv.org/html/2604.22750)

### Inferences
- Useful guards implied by these: per-run dollar and turn caps that block before the next call, a depth limit on spawning, stopping the whole process tree on cancel, repeated-call detection, and logging cache hit rate per run.

### Gaps
- No first-party vendor or company postmortem of a large agent-loop bill was found.
