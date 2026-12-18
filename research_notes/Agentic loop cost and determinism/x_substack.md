# X and Substack practitioners on cost and determinism in agentic coding loops

How to read the source tags:
- [fetched]: the page was fetched and read (through a summarising fetch tool, so verify exact wording before quoting).
- [snippet]: only a web-search result or search summary was seen. Treat as unverified.
- x.com refused both post fetches attempted (HTTP 402). Every X claim below is [snippet].
- Cross-checks that are not X or Substack (vendor blogs, arXiv, podcasts) are labelled as such.
- Research date: December 2026.

## What concrete tactics do practitioners report, with before/after numbers?

### Takeaway
The best-documented savings come from keeping the prompt cache warm, compressing history, and routing models at the start of a job rather than mid-job. Most numbers are single-author, small-benchmark or vendor figures, and tool-reported "tokens saved" often does not turn into a lower bill.

### Cited Findings

Prompt caching and context
- Vishnu Kalugotla (20 Apr 2026), own minimal 3-tool agent, 8-task benchmark: uncached baseline $0.62 per run; caching only $0.18 and $0.17; compression plus caching $0.14 in the best run but $0.35 in another; embedding retrieval of the top 5 turns $1.66 and 58 turns (worst); Claude Code reference $0.72. Quality 4.0-4.2 across conditions (single LLM judge). He calls the small benchmark best case for caching and worst case for compression. [fetched] — [Ship's Log](https://rocketvish.substack.com/p/where-ai-coding-costs-actually-come)
- Same author (14 Apr 2026): input per turn grew from 2,444 tokens (turn 1) to 14,082 (turn 20). Summarising history once it passed 12,000 tokens cut one context from 12,733 to 2,255; input fell 25.6% against his uncompressed agent (quality 4.2 vs 4.3), and cost was 44.4% below Claude Code (not like-for-like). Compressing hand-off context between tasks, four different ways, made no meaningful difference. One model, one run per condition. [fetched] — [Ship's Log](https://rocketvish.substack.com/p/how-i-made-coding-agents-44-cheaper)
- One post claims a 12.8M-token job costs $38.40 uncached against $3.84 cached (title: a session that hit $40). Arithmetic illustration, not a measured A/B. [snippet] — [youcanbuildthings](https://youcanbuildthings.substack.com/p/claude-code-token-cost-why-one-session)
- Cache-busting bugs (post dated 1 Apr 2026): a string replacement broke caching when billing internals appeared in the conversation, resume caused a full miss, and nested config files were re-injected. Community analysis (not independently measured) put inflation at 10-20x. User reports: a Pro limit exhausted in "3 to 5 prompts"; a Max 5x window 83% used in 40 minutes. Fixes attributed to Claude Code 2.1.88; some users said problems persisted. Suggested check: look for near-zero cache_read tokens on the API. [fetched] — [AI Tamers](https://aitamers.substack.com/p/two-cache-bugs-were-costing-claude)

Model tiering
- Matthew Kruczek (1 Dec 2026), from his own logs (498 sessions, about 75,700 turns, 30.7B input tokens, 98.8% from cache): normal turns were 99.6% cached, the 8 model-switch turns typically 9.1%; a switch turn cost about $1.30 at Opus API list price against about 4 cents from cache. His simulation of a 60-turn job: switching once and staying saves 20-23%; switching back and forth saves only 2-11% against the 25% the price list implies; switching back after cache expiry costs 2 to nearly 6 times staying put. Worked example: re-reading a 150k history is about 3 cents staying on Opus against 37.5 cents switching to Sonnet. Simulations are his model; 8 switches is a small sample. He suggests 80%+ of input from cache as a healthy loop, the best above 94%. [fetched] — [Context Engineering](https://matthewkruczek.substack.com/p/the-mythical-model-switch-why-swapping)
- Kruczek also relays, without independent verification: Anthropic reports an Opus lead with Sonnet helpers cost "about a third less" at a similar score; Cursor reports 60% and OpenRouter 74% savings from their routing (vendor claims). [fetched] — [same](https://matthewkruczek.substack.com/p/the-mythical-model-switch-why-swapping)
- John Cook (12 Jun 2026): three subagents on one task cost roughly 4x a single thread; set `model:` per agent (planner on Opus, workers on Haiku, reviewer on Sonnet); check that `CLAUDE_CODE_SUBAGENT_MODEL` is not silently overriding frontmatter; use the Batch API (half price) for overnight work. He estimates routing alone cuts the subagent line about 30% (estimate, not a measurement; his per-token prices are from an older model generation). [fetched] — [youcanbuildthings](https://youcanbuildthings.substack.com/p/why-claude-code-subagents-burn-so)
- Dex Horthy (podcast, 17 Feb 2026; cross-check source): a cheaper model writes code and a stronger one checks it; plan phases run as sub-agents for context isolation. A hackathon ran six VMs for 6-8 hours at about $600-700 (roughly $10-11 per hour). [fetched] — [LinearB Dev Interrupted](https://linearb.io/dev-interrupted/podcast/dex-horthy-humanlayer-rpi-methodology-ralph-loop)

Output and log trimming
- Zarar Siddiqi (4 Sep 2026): full logs go to disk, the model gets a digest capped at 64 KiB, and the second-model reviewer sees only the patch. He says this saves "thousands of tokens" but gives no measurement. [fetched] — [Bit Byte Bit](https://bitbytebit.substack.com/p/replacing-prompts-with-loops-an-example)
- Bilgin Ibryam (6 Jun 2026): compress passing output, expand failing output ("Success should be compressed. Failure should be actionable."). [fetched] — [The Generative Programmer](https://generativeprogrammer.com/p/stop-babysitting-your-coding-agent)

X posts (all [snippet], promotional in tone)
- Avi Chawla: with InsForge Skills plus CLI as a backend context layer, 10.4M tokens / 10 errors / $9.21 fell to 3.7M / 0 errors / $2.81. One self-reported build that promotes a tool. Date not seen. — [X](https://x.com/_avichawla/status/2097242863964958760)
- Poonam Soni: a "stop being polite" prompt cuts 30-50% of output tokens; also extract text from PDFs, use /compact, /clear, /context. No method given. — [X](https://x.com/CodeByPoonam/status/2067571006315897267)
- Jason Zhou: relays a thread claiming up to 60% savings, mainly via the RTK output filter (disputed below). — [X](https://x.com/jasonzhou1993/status/2038215854584906078)

War stories
- DDD (Dominik, 18 Jul 2026; consultancy blog, cross-check): an agent passed 239 tests and delivered nothing that worked; a 1 euro per day spend cap was nearly doubled because the check counted money already spent, not the worst case already committed. The firm keeps per-pass tests, a senior who can stop the run, and no agent self-merge. [fetched] — [ddd.consulting](https://ddd.consulting/blog/ralph-wiggum-loop-in-production)
- Enterprise budgets (secondary aggregators, not X/Substack, check originals): Uber reportedly exhausted its annual AI budget about four months into 2026 and then capped AI coding spend at $1,500 per engineer per month. [snippet] — [byteiota](https://byteiota.com/uber-blows-2026-ai-budget-on-claude-code-in-4-months/), [Daniel Vaughan](https://codex.danielvaughan.com/2026/06/06/token-cost-crisis-microsoft-uber-claude-code-budget-blowouts-codex-cli-cost-defence/)

### Inferences
- For a board that orchestrates many headless runs, the biggest lever is probably a stable prefix and a high cache-read share, then picking a model per run or per role (each fresh run has its own cache anyway), not switching models inside one session.
- The relevant metric is billed cost per passing task, not tokens removed from tool output.

### Gaps
- No X or Substack source found with a controlled, multi-run before/after on a large real codebase.
- No substantive first-person "overnight loop burned $N" postmortem found on X or Substack. Figures seen in search (for example 15,000 calls and about $50k attributed to a Mandiant report; $1,500 from a retry loop) came from vendor blogs with no checked primary source, so they are not used as findings.

## Which claims are contested or disproven by others?

### Takeaway
Output-compression tool claims (RTK, 60-90%) are the clearest case of being contradicted by independent benchmarks. Mid-task model switching, heavy context files and cheap "Ralph" headline figures are also challenged.

### Cited Findings
- RTK: Kotrys and Migdal (Quesma, 11 Sep 2026; 1,740 attempts on Terminal-Bench 2.1, over $1,500 spent) found total cost 5% lower on Claude (Fable 5.0), mostly from one task, and 5% higher on DeepSeek; pass rates slipped 1-2 points; `rtk gain` claimed 89% saved on DeepSeek with no matching bill reduction. One attempt hit 339 consecutive rewrite-loop errors at about 9x cost (they report it fixed in 0.46.0). They do not recommend it as a general cost saver. [fetched, cross-check] — [Quesma](https://quesma.com/blog/does-rtk-make-ai-coding-cheaper/)
- RTK: JetBrains (July 2026) reported a median 7.6% cost increase at low reasoning effort over 80 pairs, no measurable saving at high effort, and that identical repeats of one task differ by a median 22% in cost. Fetch was refused (403). [snippet, cross-check] — [JetBrains AI blog](https://blog.jetbrains.com/ai/2026/07/rtk-claude-code-token-savings/)
- Caveman prompt: a TechTimes article says a promised 65% output saving measured 8.5% on real agent work. Single secondary source. [snippet] — [TechTimes](https://www.techtimes.com/articles/321223/20260721/rtk-raises-claude-code-costs-low-effort-jetbrains-benchmark-debunks-6090-claim.htm). Compare the 30-50% output claim in [Soni's post](https://x.com/CodeByPoonam/status/2067571006315897267) (different setups).
- Model routing: Kruczek argues list-price savings overstate the gain when switching mid-task, and notes LiteLLM disputes this ("A switch is not an eviction"), citing 97.4% of returns to an earlier model still finding a warm cache; he says three of LiteLLM's five datasets were modelled. He also notes Anthropic's cost guide and engineering blog give conflicting advice on mid-session switching. [fetched] — [Context Engineering](https://matthewkruczek.substack.com/p/the-mythical-model-switch-why-swapping)
- Context files: arXiv 2602.11988 (cross-check) reports LLM-generated AGENTS.md-style files lowered success in 5 of 8 settings and raised cost 20-23% on average; developer-written files improved success about 2.4% on average while still raising cost (up to 19%), and did not help Claude Code. Popular "delete your CLAUDE.md" write-ups quote larger success drops than the paper. [snippet] — [arXiv](https://arxiv.org/pdf/2602.11988)
- Ralph itself: Travis Johnson (12 Jan 2026) argues the Anthropic plugin differs from Huntley's original because it keeps one compacting context, where the original starts a fresh process per iteration with state in files; also that people skip the long spec conversation up front. No cost data. [fetched] — [Travis's Substack](https://thetrav.substack.com/p/the-real-ralph-wiggum-loop-what-everyone)
- "$50k contract for $297 of API" is a widely repeated anecdote that no source here verified. [snippet] — [search hit set, e.g. Patricia](https://pfkimmerle.substack.com/p/ralph-wiggum-loop)
- Context "dumb zone" threshold: secondary sources variously give about 40% of the window, about 100k, or 100-200k tokens, and the fetched podcast gives no number. Unverified. [fetched] — [LinearB](https://linearb.io/dev-interrupted/podcast/dex-horthy-humanlayer-rpi-methodology-ralph-loop)

### Inferences
- Claims that measure bytes or tokens removed, not billed dollars with repeats, should be discounted; with about 22% run-to-run noise (JetBrains), single-run before/after figures (including several above) cannot separate effects below that size.

### Gaps
- No rebuttal found for the InsForge numbers or Kalugotla's results.
- Cursor, OpenRouter, AWS and Not Diamond routing claims lack checked methods.

## What do they say about making loops deterministic?

### Takeaway
The consistent advice: let code (not the model) own sequence, counters and side effects; run tests, types and lint before any LLM review; feed failures back during the work; cap retries, rounds and iterations, and mark stuck items blocked. No source measured how much this saves in dollars.

### Cited Findings

Scripts and state machines own control flow
- Siddiqi (4 Sep 2026): a Bash script owns sequence, counters, file scope, side effects, and the single branch/commit/PR. Full suite first; only failing tests rerun; Claude edits; a second model (Codex) reviews only the patch and returns structured JSON. Stop on 3 consecutive clean full-suite passes, hard cap 20 suite runs, up to 5 review rounds per iteration. [fetched] — [Bit Byte Bit](https://bitbytebit.substack.com/p/replacing-prompts-with-loops-an-example)
- Horthy, "12-factor agents" (essay April 2025): "don't use prompts for control flow" where ordinary code will do; keep the model for classification and judgement at branch points. Wording seen via secondary summaries. [snippet] — [12-factor agents mirror](https://github.com/sahanatvessel/12-factor-agents), [The Humans in the Loop interview](https://thehumansintheloop.substack.com/p/making-agents-mainstream-for-dev-with-dexter-horthy)
- Horthy (17 Feb 2026): the product should enforce the process rather than rely on users knowing "magic words"; engineers spent about three days designing how the agent could deterministically check its work before any code; humans steer at intermediate artifacts. [fetched] — [LinearB](https://linearb.io/dev-interrupted/podcast/dex-horthy-humanlayer-rpi-methodology-ralph-loop)
- An arXiv paper on COBOL-to-Python migration (cross-check) reports deterministic orchestration used substantially fewer tokens than LLM-controlled orchestration with comparable outcomes. [snippet] — [arXiv 2605.09894](https://arxiv.org/pdf/2605.09894)
- A DEV Community post (not X/Substack) claims 70% less multi-agent token waste by replacing supervisor LLMs with typed state machines; self-reported, not fetched. [snippet] — [DEV](https://dev.to/anasbuilds997/how-we-cut-70-of-multi-agent-token-waste-by-replacing-supervisor-llms-with-typed-state-machines-4alk)

Backpressure and gates
- Ibryam (6 Jun 2026): document exact check commands in AGENTS.md/CLAUDE.md; layer by speed (typecheck, lint, focused tests, build during the session; full, integration and security before a PR; mutation, fuzzing, evals on a schedule); failure messages should name file, expected and actual, and constraints such as not changing the test; when the same error is corrected twice, turn it into a test, type, lint rule or script. Backpressure is what the agent sees while working; a gate runs after. No numbers. [fetched] — [The Generative Programmer](https://generativeprogrammer.com/p/stop-babysitting-your-coding-agent)
- Other posts in the same vein: deterministic checks before LLM evaluation; slow or flaky tests teach the agent to rerun rather than fix; a wrong or vague spec still yields a confident green. [snippet] — [Addy Osmani](https://addyo.substack.com/p/agentic-verification), [Roni Thomas](https://ronithomas.substack.com/p/harness-engineering-the-system-around)

Hooks
- Boris Cherny (X, about January 2026): giving Claude a way to verify its work gives "2-3x the quality" (his claim, no data); search summary says he also mentions an agent Stop hook for long-running tasks. [snippet] — [X](https://x.com/bcherny/status/2007179861115511237)
- X articles describe a Stop hook that runs tests and blocks the turn from ending (exit code 2), with a `stop_hook_active` check or retry cap to avoid an endless loop. One account says Claude Code overrode a hook after nine consecutive blocks; not confirmed against docs. [snippet, third-party] — [Rahul on X](https://x.com/sairahul1/status/2054820977226457301)

Retry limits, stuck detection, loop design
- Lalit Mishra (11 Jan 2026): exit on COMPLETE (exit 0), STUCK when all remaining stories are blocked (exit 2), or iteration cap (exit 1; demo used 25). A `failedAttempts` counter in prd.json marks a story BLOCKED after 3 failures and moves on. Demo: 15 stories in 15 iterations, then a schema-changing feature in 5; no cost data. Note the counter is maintained by the model via the prompt. [fetched] — [The Engineer's Lens](https://lmishra.substack.com/p/ralph-autonomous-coding-with-claude)
- Travis Johnson (12 Jan 2026): fresh process per iteration with state in git, fix_plan.md and AGENT.md; iteration cap passed to the script; observed failures (reimplementing existing code, placeholders, forgetting to commit) were patched by adding instructions to PROMPT.md; regenerate the plan when stuck; Huntley runs on isolated VMs because of skip-permissions. [fetched] — [Travis's Substack](https://thetrav.substack.com/p/the-real-ralph-wiggum-loop-what-everyone)
- Other Substack posts name thrashing (fixing A breaks B, then the reverse) as the main token sink, and say the completion signal must be objective (tests), never the agent's own assessment. [snippet] — [Zen and the Art of Ralph Looping](https://mariocde.substack.com/p/zen-and-the-art-of-ralph-looping), [Ralph, Claude, and why long sessions fall apart](https://aaifcommunity.substack.com/p/ralph-claude-and-why-long-agent-sessions)
- DDD (18 Jul 2026): budget gates must count committed worst-case spend, not spend already incurred; green tests alone are not proof of working delivery. [fetched] — [ddd.consulting](https://ddd.consulting/blog/ralph-wiggum-loop-in-production)

### Inferences
- A design consistent with these sources: engine-owned retry and round counters (not model-maintained fields), deterministic checks before any reviewer model, capped log digests, diff-only review, explicit blocked state, and a budget check that reserves the worst case of the next run before starting it.
- Iteration caps bound spend but do not detect non-convergence; a repeated-failure or no-progress signal is a separate need.

### Gaps
- No measured cost comparison of "gates before LLM review" against LLM review alone on X or Substack.
- No rigorous loop-detection method (for example error-signature hashing) with results was found.
- Huntley's and Horthy's original posts and tweets were not fetched.
- Research stopped after about 28 search and fetch calls; X coverage is weak because x.com blocks fetches.
