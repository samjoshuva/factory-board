# Cutting token and dollar cost of headless Claude Code (claude -p) in a build/verify loop

All web sources were accessed 2026-12-16. The Anthropic docs pages are living documents with no printed publication date; version gates they quote (up to Claude Code v2.1.348) show how current they are. Dated sources are marked inline. "Third party" marks claims not verified from an Anthropic source.

## 1. Prompt caching in practice, and what a resume after 1-3 minutes means

### Takeaway
A resume 1-3 minutes later should hit the cache even on the 5-minute TTL, provided model, speed, tool set and prefix are unchanged. Cache reads on the newest models cost 0.05x base input (not 0.1x), so a warm resume is very cheap and a cold one costs 25x as much per prefix token (1.25x write vs 0.05x read).

### Cited Findings
Prices and TTL
- Write multipliers: 5-minute 1.25x base input, 1-hour 2x. Read: 0.1x on most models, 0.05x on Opus 5.5 and Sonnet 5.5, 0.025x on Fable/Mythos 5.1 and 5.2. 5-minute caching pays off after one read, 1-hour after two. Multipliers stack with Batch and data residency. — [Pricing](https://platform.claude.com/docs/en/about-claude/pricing)
- Each hit refreshes the TTL at no extra cost. The TTL is measured from the start of the request that writes or reads the entry, so generation time counts against it. — [API prompt caching](https://platform.claude.com/docs/en/build-with-claude/prompt-caching)
- Minimum cacheable prefix: 512 tokens for Fable/Mythos 5.x, Opus 5.5, Opus 5, Sonnet 5.5, Haiku 5.5; 1,024 for Opus 4.8, Sonnet 5, Sonnet 4.6; 2,048 for Opus 4.7; 4,096 for Opus 4.6, Opus 4.5, Haiku 4.5. Shorter prompts are silently not cached. — [API prompt caching](https://platform.claude.com/docs/en/build-with-claude/prompt-caching)
- Up to 4 explicit breakpoints; reads look back up to 20 blocks. A cache entry is available only after the first response starts, so parallel requests should wait for the first. — [API prompt caching](https://platform.claude.com/docs/en/build-with-claude/prompt-caching)
- `max_tokens: 0` pre-warms a cache (write charge, zero output). Caches are isolated per workspace on the Claude API. — [API prompt caching](https://platform.claude.com/docs/en/build-with-claude/prompt-caching)

Invalidation (API)
- Hierarchy is tools, then system, then messages; a change invalidates that level and everything after. Changing tool definitions invalidates everything; web search/citations toggle or speed invalidates system and messages; tool_choice, images, thinking parameters and effort invalidate messages. Caches are model-specific. — [API prompt caching](https://platform.claude.com/docs/en/build-with-claude/prompt-caching)

Claude Code behaviour
- TTL defaults for the main conversation (includes `-p` runs): 1 hour on a subscription within plan usage; 5 minutes on API key, cloud provider, or usage credits. Subagents, forks, compaction and titles get 5 minutes. — [Claude Code prompt caching](https://code.claude.com/docs/en/prompt-caching)
- Overrides: `CLAUDE_CODE_PROMPT_CACHE_TTL` / `promptCacheTtl` (main), `CLAUDE_CODE_SUBAGENT_PROMPT_CACHE_TTL` / `subagentPromptCacheTtl`, both `5m` or `1h` (v2.1.242+); `ENABLE_PROMPT_CACHING_1H=1`, `FORCE_PROMPT_CACHING_5M=1`. Check which TTL was used: `usage.cache_creation.ephemeral_1h_input_tokens` / `ephemeral_5m_input_tokens` in `--output-format json`. — [Claude Code prompt caching](https://code.claude.com/docs/en/prompt-caching)
- Invalidators in Claude Code: model switch (including a skill with a `model` value, `opusplan`, automatic fallback), effort change on most models, fast mode toggle, tool-set change when tools are not deferred, denying a whole tool when tool search is off, compaction, image pruning, Claude Code upgrade. — [Claude Code prompt caching](https://code.claude.com/docs/en/prompt-caching)
- On an API key or subscription, changing effort keeps the cache on Fable 5.1+, Opus 5.5, Sonnet 5.5 and Haiku 5.5 (the API page lists effort as invalidating messages in general). — [Claude Code prompt caching](https://code.claude.com/docs/en/prompt-caching)
- Keep the cache: editing repo files, editing CLAUDE.md mid-session, permission mode changes, invoking skills, rewind, spawning subagents. — [Claude Code prompt caching](https://code.claude.com/docs/en/prompt-caching)
- Cache scope is effectively one machine and directory (system prompt embeds auto-memory paths; first message carries cwd, platform, shell, OS). Parallel sessions in one directory can share; sequential sessions share only if the startup git status snapshot matches. — [Claude Code prompt caching](https://code.claude.com/docs/en/prompt-caching)
- A resumed session reuses the system prompt recorded on its first request (new `--append-system-prompt` text waits until compaction). `--system-prompt-snapshot off` rebuilds every request. With `--bare`, recording is off unless `--system-prompt-snapshot on` is passed. — [CLI reference](https://code.claude.com/docs/en/cli-reference); [SDK system prompts](https://code.claude.com/docs/en/agent-sdk/modifying-system-prompts)
- A subagent's first request does not read the parent's cache; a fork does. A resumed subagent can read its earlier cache. — [Claude Code prompt caching](https://code.claude.com/docs/en/prompt-caching)

### Inferences
- A loop with 1-3 minute gaps is inside the 5-minute TTL. But the clock starts at the start of the last request, so a long final generation plus a 3-minute test run can exceed 5 minutes; use 1h if gaps sometimes pass 5 minutes.
- On API billing, 1h costs 0.75x base more on every written token. It is worth it only when it prevents expiries: one avoided miss saves roughly 1.2x base on the whole prefix, so for long resumed builder sessions with occasional long test runs, `1h` pays; for one-shot judge calls, keep 5m.
- Worked example, 100k-token prefix. Sonnet 5.5 ($2 input): warm read $0.01, 5m rewrite $0.25, 1h write $0.40. Opus 5.5 ($4): warm $0.02, 5m rewrite $0.50. (Arithmetic from the pricing table.)
- A separate git worktree per card gives a different cwd and git snapshot, so different cards will not share the project-context part of the cache. `--exclude-dynamic-system-prompt-sections` plus `includeGitInstructions: false` should widen system-prompt sharing.

### Gaps
- Whether `--no-session-persistence` affects caching: not stated anywhere found.
- No primary figure for the real hit rate of a `-p --resume` loop; measure `cache_read_input_tokens` and `cache_creation_input_tokens`.

## 2. What Claude Code loads every session, and the flags and settings that reduce it

### Takeaway
`claude -p` loads everything an interactive session does (hooks, skills, plugins, MCP including claude.ai connectors, CLAUDE.md, auto memory). `--bare` removes nearly all of it but needs an API key; subscription users need `--strict-mcp-config` plus `--setting-sources`/env switches.

### Cited Findings
What loads
- Before the prompt: system prompt, CLAUDE.md (or AGENTS.md), auto memory, environment info, MCP tool names, skill descriptions. The docs' illustrative (not measured) example: system prompt 4,200 tokens, memory 680, environment 280, MCP names 120, skills 450, user CLAUDE.md 320, project CLAUDE.md 1,800. `/context` shows the real breakdown. — [Context window](https://code.claude.com/docs/en/context-window)
- Without `--bare`, `-p` also runs project hooks and connects `.mcp.json` servers even in untrusted folders. — [Headless](https://code.claude.com/docs/en/headless)
- claude.ai connectors are fetched when authenticated by subscription login, including in `-p`. — [MCP docs](https://code.claude.com/docs/en/mcp)
- Non-fork custom subagents load their own prompt (not the Claude Code system prompt), the task message, the full CLAUDE.md hierarchy and git status. `omitClaudeMd: true` drops CLAUDE.md; Explore, Plan and web-fetch skip it. A skill named in `skills:` is injected in full. — [Subagents](https://code.claude.com/docs/en/sub-agents)
- Opus 4.7, Sonnet 5, Haiku 4.5 and older use the full system prompt by default; newer models use a shorter one with abbreviated tool descriptions (`CLAUDE_CODE_SIMPLE_SYSTEM_PROMPT=1` forces it). — [Env vars](https://code.claude.com/docs/en/env-vars)

CLI flags (all verified in [CLI reference](https://code.claude.com/docs/en/cli-reference))
- `--bare`: skip hooks, skills, custom commands, subagents, MCP servers, auto memory, CLAUDE.md; tools are Bash, file read, file edit. Docs call it the recommended mode for scripted calls and say it will become the `-p` default. It does not use claude.ai login or `CLAUDE_CODE_OAUTH_TOKEN`; needs `ANTHROPIC_API_KEY` or `apiKeyHelper` (or cloud credentials). No system reminders, no background tasks; hooks never run. — [Headless](https://code.claude.com/docs/en/headless)
- `--strict-mcp-config` with `--mcp-config`: load only the servers passed.
- `--tools "Bash,Edit,Read"` (`""` disables all built-ins): restricts built-in tools only; MCP unaffected, use `--disallowedTools "mcp__*"`. A bare tool name in `--disallowedTools` removes it from context. `--allowedTools` only controls permission, not context.
- `--disable-slash-commands`: disables all skills and commands.
- `--setting-sources user,project,local`: choose which settings sources load (in the SDK, this also controls CLAUDE.md loading — [SDK system prompts](https://code.claude.com/docs/en/agent-sdk/modifying-system-prompts)).
- `--exclude-dynamic-system-prompt-sections`: moves per-user context from system prompt to first user message for cross-machine cache reuse; ignored with `--system-prompt`.
- `--system-prompt` replaces the whole default prompt (also drops the git status snapshot — [Headless](https://code.claude.com/docs/en/headless)); `--append-system-prompt` adds to it.
- `--model`, `--effort low|medium|high|xhigh|max|ultracode`, `--fallback-model`.
- `--max-turns` (print mode, no default limit); `--max-budget-usd` (print mode; client-side estimate, can be overshot, includes subagents, earlier runs' spend does not count after `--resume`).
- `--no-session-persistence`: session not saved, cannot be resumed. It is not a token-saving flag per its description.
- `--json-schema` for validated structured output; `--output-format json` returns `total_cost_usd`, `usage`, per-model costs (client estimates; cumulative across resumes) — [Headless](https://code.claude.com/docs/en/headless)
- Also: `--agents`, `--plugin-dir`, `--settings`, `--autocompact`, `--safe-mode`, `--restricted`.

Settings and environment variables
- `CLAUDE_CODE_DISABLE_CLAUDE_MDS`, `..._AUTO_MEMORY`, `..._BUNDLED_SKILLS`, `..._GIT_INSTRUCTIONS`, `ENABLE_CLAUDEAI_MCP_SERVERS=false`, `CLAUDE_CODE_SUBAGENT_MODEL`, `CLAUDE_CODE_EFFORT_LEVEL` (overrides `--effort`), `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC`. — [Env vars](https://code.claude.com/docs/en/env-vars)
- Settings: `disableClaudeAiConnectors`, `disableBundledSkills`, `includeGitInstructions`, `claudeMdExcludes`, `enabledPlugins`, `skillOverrides`, `skillListingBudgetFraction`. — [Settings reference](https://code.claude.com/docs/en/settings-reference)
- Anthropic advises CLAUDE.md under 200 lines, moving workflow text to skills; prefer CLIs (`gh`) over MCP; use hooks to filter test output (example: keep last 100 lines); delegate verbose work to subagents. — [Costs](https://code.claude.com/docs/en/costs)

Measured (third party)
- Feature request in anthropics/claude-code#106413 (opened 2026-10-31, subscription login, one-line prompt), cumulative switches: default 429,388 input tokens; `+--strict-mcp-config` 2,854; `+--disable-slash-commands` 2,854; `+CLAUDE_CODE_DISABLE_*` variables 1,711; `+--system-prompt-file` 600. The account had many claude.ai connectors. — [GitHub issue 106413](https://github.com/anthropics/claude-code/issues/106413)
- A commenter on 2.1.316 with Haiku: `claude -p` about 60k; `--tools ""` about 276k; `--tools "" --strict-mcp-config` about 5k. The jump happens because removing `ToolSearch` loads MCP tools upfront. — [startdebugging.net, 2026-11-24](https://startdebugging.net/2026/11/how-to-cut-claude-p-input-tokens-from-claude-ai-connectors/)
- Another post reports about 150,000 tokens before any work on a cold `-p` run in a repo root (year not printed, probably 2026; v2.1.182+). — [DEV, Rulestack](https://dev.to/rulestack/claude-p-what-headless-claude-code-actually-loads-and-when-bare-is-the-right-call-182c)
- The official docs confirm the mechanism: if `ToolSearch` is denied or left out of `--tools`, MCP tools load upfront. — [MCP docs](https://code.claude.com/docs/en/mcp)

### Inferences
- For judge/reviewer/router runs on a subscription: `--strict-mcp-config --tools "Read,Grep,Glob" --disable-slash-commands --system-prompt <short> --setting-sources ""` (or the env switches), run from a neutral directory. With no MCP servers, omitting `ToolSearch` is harmless. The empty-string form of `--setting-sources` is not documented; verify it.
- For builder runs that need project context, keep CLAUDE.md but drop connectors, unused MCP and bundled skills; if MCP is kept and `--tools` is used, include `ToolSearch`.
- With an API key, `--bare` plus `--append-system-prompt` and explicit `--mcp-config` is the simplest lean and reproducible setup.

### Gaps
- No official number for the baseline token size of a default or `--bare` `-p` run, or for the built-in tool definitions in Claude Code.
- No official measurement of agent-listing or plugin context size.
- Third-party numbers depend on account setup and version; re-measure locally (sum input, cache read and cache creation tokens).

## 3. Token cost of MCP tool definitions and skills; tool search and deferred loading

### Takeaway
Upfront MCP definitions can run to tens or hundreds of thousands of tokens; tool search (on by default in Claude Code) cuts this by about 85% or more. Skill listings are budgeted at about 1% of the context window.

### Cited Findings
- 5 servers, 58 tools, about 55K tokens (GitHub 35 tools about 26K, Slack 11 about 21K, Sentry about 3K, Grafana about 3K, Splunk about 2K); Jira alone about 17K; Anthropic has seen 134K. — [Anthropic, Advanced tool use, 2025-11-24](https://www.anthropic.com/engineering/advanced-tool-use)
- Tool Search Tool: about 77K to 8.7K tokens of upfront context (85% reduction); MCP eval accuracy Opus 4 49% to 74%, Opus 4.5 79.5% to 88.1%. Programmatic tool calling: 43,588 to 27,297 tokens (37% less) on complex research tasks. — same source
- Code execution with MCP: 150,000 to 2,000 tokens (98.7%) in an illustrative scenario. — [Anthropic, 2025-11-04](https://www.anthropic.com/engineering/code-execution-with-mcp)
- Claude Code defers all MCP tools by default (Opus 4 / Sonnet 4 / Haiku 4.5 and later); only names and server instructions enter context. `ENABLE_TOOL_SEARCH`: unset/`true` defer; `auto` loads upfront while definitions are under 10% of the window; `auto:N` custom percentage; `false` load all. `alwaysLoad` exempts a server. — [MCP docs](https://code.claude.com/docs/en/mcp); [Costs](https://code.claude.com/docs/en/costs)
- Server instructions and upfront tool descriptions are cut at 4,096 characters, deferred descriptions at 16,384. MCP output: warning at 10,000 tokens, default cap 25,000 (`MAX_MCP_OUTPUT_TOKENS`). — [MCP docs](https://code.claude.com/docs/en/mcp)
- With tools deferred, the tool list from the first request is kept for the whole conversation, so servers connecting or dropping do not break the cache. — [Claude Code prompt caching](https://code.claude.com/docs/en/prompt-caching)
- Skill listing budget is 1% of the context window (fallback 8,000 characters); every name is always listed, descriptions are dropped from least-used first; each description capped at 1,536 characters. `disable-model-invocation: true` removes a description; `skillOverrides` can set `name-only` or `off` (not for plugin skills). Invoked bodies stay in context; after compaction each is re-attached up to 5,000 tokens, 25,000 total. `/skill-doctor` shows per-skill cost. — [Skills](https://code.claude.com/docs/en/skills); [Env vars](https://code.claude.com/docs/en/env-vars)
- API tool overhead: tool-use system prompt 286 tokens (Opus 5.5, Sonnet 5.5, Haiku 5.5), 496 (Haiku 4.5); bash tool +325 (4.7+ models); text editor +974. — [Pricing](https://platform.claude.com/docs/en/about-claude/pricing)
- Newer models' tokenizer (4.7+) produces about 30% more tokens for the same text. — [Pricing](https://platform.claude.com/docs/en/about-claude/pricing)

### Inferences
- On a 1M-context model the 1% skill budget is up to about 10k tokens; machines with many plugin skills pay this in every agent run unless `--disable-slash-commands` or `--bare` is used.

### Gaps
- No independent controlled study of per-server MCP cost was fetched; search snippets quoting "up to 18,000 tokens per server" are unverified and left out as findings.
- No published measurement of accuracy or cost effect of skills listings.

## 4. Model tiering: prices and when a small model is enough

### Takeaway
Haiku 5.5 is 20-40x cheaper than Opus 5.5 per token and suits high-volume work with checkable outputs; Sonnet 5.5 is close to Opus on coding per solved task. Anthropic says to compare cost per completed task, and "cheap first, escalate failures" beats running everything high.

### Cited Findings
Prices per million tokens: input / 5m write / 1h write / cache read / output — [Pricing](https://platform.claude.com/docs/en/about-claude/pricing)
- Fable 5.2: $8 / $10 / $16 / $0.20 / $40
- Fable 5.1: $10 / $12.50 / $20 / $0.25 / $50; Fable 5: same but read $1
- Opus 5.5: $4 / $5 / $8 / $0.20 / $20
- Opus 5, 4.8, 4.7, 4.6, 4.5: $5 / $6.25 / $10 / $0.50 / $25
- Sonnet 5.5: $2 / $2.50 / $4 / $0.10 / $10
- Sonnet 5: $2 / $2.50 / $4 / $0.20 / $10
- Sonnet 4.6: $3 / $3.75 / $6 / $0.30 / $15
- Haiku 5.5, prompt up to 100k: $0.10 / $0.125 / $0.20 / $0.01 / $0.50; prompt over 100k (counting cache reads and writes): $0.50 / $0.625 / $1 / $0.05 / $2.50
- Haiku 4.5: $1 / $1.25 / $2 / $0.10 / $5
- Claude 4.6+ (except Haiku 5.5) has 1M context at flat price; US-only inference 1.1x; fast mode Opus 5.5 $8/$40. — same source

Claude Code specifics
- On the Anthropic API, `opus`, `sonnet`, `haiku` resolve to Opus 5.5, Sonnet 5.5, Haiku 5.5; some cloud providers resolve to older versions. Default effort is `medium` for Fable 5.2, Opus 5.5, Sonnet 5.5, Haiku 5.5; `high` for most others. — [Model config](https://code.claude.com/docs/en/model-config)
- Guidance: start with Opus for complex multi-step work, Sonnet for lighter well-scoped tasks, `model: haiku` for simple subagents. Thinking is billed as output. Enterprise average about $13 per developer per active day. — [Costs](https://code.claude.com/docs/en/costs)

Anthropic benchmarks (internal, "directional") — [Optimizing for cost and intelligence](https://platform.claude.com/docs/en/about-claude/models/optimizing-for-cost-and-intelligence)
- Haiku 5.5 "Suits high-volume and latency-sensitive work with checkable outputs." GPQA: 85% vs 91% for Opus/Sonnet 5.5 at about 1/20 and 1/10 their cost per correct answer. Internal 79-task agent set: 93% passed, about $0.011 per pass.
- SWE-bench Pro subset: Sonnet 5.5 high 87.6% at $0.11 per solved task; Opus 5.5 low 87.4% at $0.12; Opus 5.5 medium 92.8% at $0.21; high 95.3% at $0.29; xhigh 96.7% at $0.74 (one run). Sonnet 5.5 medium scored about 7 points below high at about 59% of the cost.
- Escalation: Opus 5.5 `low` with failures re-run at `high` solved about 97% for about $0.17 per task, versus 95.3% at $0.29 all-`high`. Requires a reliable checker.
- Advisor pattern helps only if the executor actually consults; the tool adds about 1,000 prompt tokens per request; in some tests consults were near zero.
- Orchestrator plus cheap workers helped only for work larger than one context or routine work with a long cost tail. Opus orchestrating Sonnet matched Opus alone for about a third less on a defect-search benchmark; Haiku subagents on coding cut cost 32% but pass rate about 4 points.
- Removing stale "verify twice" / "be maximally thorough" prompt instructions reduced cost per ticket with no accuracy loss.

### Inferences
- Routing, classification and rubric judging with schema-checked output fit Haiku 5.5; keep its prompt under 100k tokens (price rises 5x above).
- Code review is not covered by Anthropic's Haiku guidance; Sonnet 5.5 at low/medium is a reasonable reviewer to validate on your own cases, since a weak checker lets bad work through and undermines escalation.
- In a build/verify loop, deterministic checks (tests, lint, build) are the cheapest verifier and give the failure signal for low-then-high escalation. Escalation by effort keeps the cache on 5.5 models; escalation by model does not.

### Gaps
- No Anthropic benchmark specifically on LLM judging, PR review or routing by model tier.
- The guidance page was only read for its first 100,000 of 195,670 characters.

## 5. Batch API and other discounts for non-interactive review work

### Takeaway
The Message Batches API halves token prices and stacks with caching, but it is a raw Messages API feature: `claude -p` cannot use it (inference), so it suits single-shot reviews or judging with all context inlined.

### Cited Findings
- 50% off input and output; e.g. Opus 5.5 $2/$10, Sonnet 5.5 $1/$5, Haiku 5.5 (up to 100k) $0.05/$0.25. — [Pricing](https://platform.claude.com/docs/en/about-claude/pricing)
- Most batches finish within 1 hour; expire at 24 hours; up to 100,000 requests or 256 MB; results kept 29 days. Cache hits are best-effort, "typically" 30% to 98%; use the 1h TTL for shared context; `max_tokens: 0` not allowed. Not eligible for zero data retention. — [Batch processing](https://platform.claude.com/docs/en/build-with-claude/batch-processing)
- No fast mode with Batch; Managed Agents sessions have no batch mode. — [Pricing](https://platform.claude.com/docs/en/about-claude/pricing)
- Since 2026-10-07, Max, Ultra and Team plans include monthly API credits usable by `claude -p` and the Agent SDK only with a Console API key. Signed-in `claude -p` still draws from subscription limits; a previously announced change to Agent SDK billing was paused on 2026-06-15. (Some third-party posts still describe that change as live.) — [Support article, 2026-10-30](https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan)
- Credit amounts per search summary of the help pages (not fetched in full): Max $100, Ultra $200, Team $20/$100 per seat capped at $500 per month. — [API credits article](https://support.claude.com/en/articles/17154008-monthly-api-credits-for-max-ultra-and-team-plans)
- Volume discounts are negotiated case by case. — [Pricing](https://platform.claude.com/docs/en/about-claude/pricing)

### Inferences
- A tool-using reviewer needs a round trip per tool call, so batching it would be impractical; batch only one-turn verdicts where waiting up to hours is acceptable. In an interactive-latency build/verify loop this is rarely worth it.
- API key plus `--bare` lets a user apply the included credits and get the leanest context, at the price of 5-minute default TTL (set `CLAUDE_CODE_PROMPT_CACHE_TTL=1h` if needed).

### Gaps
- No official statement found either way on using the Batch API from Claude Code or the Agent SDK.
