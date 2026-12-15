# Agent factory building blocks: how others built them

Research note, 2026-12-11. Sources: X posts and articles found by signed-in search, then the original engineering posts, specs and repos behind them. Vendor and author figures are their own claims. Our side was checked by searching and reading parts of `crates/engine` and `src-tauri` on `spec/71-orchestrator`; nothing was run.

## Answer

- Mature setups share one shape: a trigger, an isolated workspace, a fixed workflow where code does the deterministic steps, verification by something other than the builder, a small retry cap, then a person on risky changes.
- Our Factory has most of that shape. The two gaps that matter most are **what counts as proof of a criterion** and **the agent's own sandbox**.
- No source we read gives a controlled comparison of defect rates between a fully unattended factory and a human-reviewed one. Unattended merge is still a bet.

## How the building blocks are implemented

| Block | Implementations |
|---|---|
| Intake | Stripe: Slack tag or a button on a flaky-test ticket; relevant tools are run before the model starts ([1](https://stripe.dev/blog/minions-stripes-one-shot-end-to-end-coding-agents)). Symphony: polls the tracker every 30 s, holds blocked issues ([spec](https://github.com/openai/symphony/blob/main/SPEC.md)) |
| Workflow as code | Warp: `factory.yaml` plus `stages/`, `workers/`, `skills/`, `automations/`, `scorers/`, `benchmarks/`; transitions carry a natural-language `when`; gates pause for a typed answer ([spec v0.1](https://github.com/warpdotdev/open-factory-spec/blob/main/SPEC.md)). Stripe "blueprints" mix deterministic and agent nodes ([2](https://stripe.dev/blog/minions-stripes-one-shot-end-to-end-coding-agents-part-2)) |
| Isolation | Stripe: pre-warmed EC2 devbox, no production access or open egress, so agents run without prompts. Ramp: Modal VM per session, image rebuilt every 30 minutes ([3](https://builders.ramp.com/post/why-we-built-our-background-agent)). Spotify: container with few binaries ([4](https://engineering.atspotify.com/2025/12/feedback-loops-background-coding-agents-part-3)) |
| Verification | Spotify: verifiers run before any PR, then a judge compares diff with prompt; it vetoes about a quarter of sessions and the agent recovers half the time. Akshay's plugin: a read-only evaluator passes only if every criterion has direct evidence ([file](https://github.com/patchy631/ai-software-factory/blob/main/plugins/factory/agents/evaluator.md)). OpenAI: browser-driven checks and custom linters whose errors tell the agent how to fix them ([5](https://openai.com/index/harness-engineering/)) |
| Retry cap | Stripe: two CI rounds. Akshay: 2 builds per ticket, stop hook blocks at most 3 times. Symphony: 20 turns, backoff to 5 minutes, no attempt cap |
| Merge risk | Warp skill: five signals, weighted (impact and verification 2x, rollback cost 1.5x, alignment and error detection 1x); low below 1.5, high from 2.25 ([skill](https://github.com/warpdotdev/common-skills/blob/main/.agents/skills/merge-risk/SKILL.md)). Akshay uses hard rules instead: protected paths, deleted files, over 400 changed lines, destructive migrations ([config](https://github.com/patchy631/ai-software-factory/blob/main/factory/config.json)) |
| Merge | Akshay: one branch at a time, merge without commit, run checks, commit only if green. Uber: queue, then bisect a broken main and fix or revert ([6](https://x.com/hudaman/status/2130787630245969995)). OpenAI: agents often merge their own PRs |
| Skills | Uber: Git marketplace of `SKILL.md` folders, linter, evals, with/without comparisons judged blind ([7](https://x.com/UberEng/status/2125008806249930999)) |
| Measure and improve | Warp: judge agents label runs against a rubric; a scheduled agent opens PRs from failures ([8](https://x.com/BHolmesDev/status/2130735556640362575)). Uber: agents file "papercut" bug reports |
| Cost | Uber reports cost per session down 52% from its June 2026 peak; five queries run as code instead of tool calls saved 55% to nearly 100% of tokens ([9](https://www.uber.com/us/en/blog/efficient-software-factory/)). Ramp cut daily spend about 35% by routing background work to cheaper models |

## Reported scale

| Who | Claim | Review policy |
|---|---|---|
| Stripe | Over 1,300 PRs a week (Feb 2026) | Every PR reviewed by a person |
| Ramp | 30% of merged PRs at first; 76.5% over six months (Jun 2026, [10](https://x.com/_dylanga/status/2067999346780524753)) | PR opened as the user, so nobody approves their own |
| OpenAI (one team) | About 1,500 PRs, 3 then 7 engineers, 5 months | Mostly agent to agent |
| Uber | More than 70% of PRs from agents (Aug 2026) | Low risk passes, the rest to a person |
| StrongDM | "Code must not be reviewed by humans" ([11](https://factory.strongdm.ai/)) | None; publishes no gates or thresholds |

## Evidence on quality

- [Faros](https://www.faros.ai/research/ai-acceleration-whiplash) (telemetry, 22K developers): high AI adoption goes with more bugs per PR (+28%), 3x incidents per PR and 5x median review time. Observational, vendor-run, about AI use in general, and only the summary page was read.
- [SlopCodeBench](https://www.scbench.ai/): where a solution is extended step by step, the best listed model solves 32.1%, and code erosion stays high.
- [Anthropic](https://www.anthropic.com/engineering/harness-design-long-running-apps): agents praise their own work; adding a separate evaluator turned a broken app into a working one at about 20x the cost. One run per setup.
- [HumanLayer](https://github.com/humanlayer/advanced-context-engineering-for-coding-agents/blob/main/wsff.md): one team's lights-off attempt, abandoned. Opinion, from a vendor of review tooling.
- OpenAI: cleaning up "AI slop" took a fifth of the week until recurring cleanup agents replaced it.

## Our Factory

| Block | State in the code |
|---|---|
| Workflow as data, phases, gates | Present |
| Worktrees, guard with canary | Present |
| Retry cap | Present: `retries = 2`, then Needs you with the reason; no retry when the Check cannot start or also fails on the base branch (`proving.rs`) |
| Turn, cost and concurrency limits | Present (`[limits]` in `factory.toml`) |
| Second-agent scoring | Present but optional: a checks phase with a `checklist` gets a read-only scorer (`checklist.rs`). The shipped software Workflow has none |
| Proof of acceptance criteria | Partial: a criterion is marked proved when the planned proof recipe returns evidence and nothing in that proof kind failed. In that path nothing reads the evidence against the criterion's wording |
| Project command sandbox | Present (`srt`, ADR 0009 steps 2 and 3) |
| Agent run sandbox | Not found: ADR 0009 step 4. No sandbox setting in `claude_runner.rs` or `gate_hook.rs` |
| Merge-risk report | Not found |
| Re-run Checks on branch plus latest base before merge | Not found in `merge.rs`, `pr.rs`, `proving.rs`; GitHub branch protection is the guard |
| Test files protected from the builder | No: only `factory.toml` and `workflow.toml` are rule files (`gates.rs`) |
| Run records | Cost, turns and time per run (`activity.rs`); no quality score outside checklists |
| Self-improvement | Retro with founder-approved proposals; lessons shared across Cards |

The first version of this note listed bounded rework, per-run records and an independent evaluator as missing. That was wrong or overstated: it had been compared with the glossary only.

## What to do, in order

1. **Judge each acceptance criterion.** Extend the existing checklist scorer so the criteria are its items and the captured proof is its input, and turn it on in the software Workflow. Smallest change with the largest effect.
2. **Finish ADR 0009 step 4** (agent sandbox) before relying on unattended runs.
3. **Re-run Checks on the combined branch** before merge.
4. **Merge-risk on the Review card**, starting with Akshay-style hard rules; a model score can come later.
5. **Flag changes to existing tests** on the Review card.
6. **Earn autonomy per Project** from numbers. [Limestone](https://x.com/LimestoneHQ/status/2130939333272392029) allows non-draft PRs only after 70% first-pass CI, half of PRs merged unchanged and 20 runs without a revert.

Keep merge with a person for now.

## Not covered

- Videos and slide decks, including Lauren Tan's talk and Uber's PortCon deck (the deck page returned no text).
- The SlopCodeBench paper and the full Faros report.
- Parts of Symphony's spec (sections 15 to 18) were seen only as a summary.
- CI failures after a PR is opened: how our board handles them was not checked.
