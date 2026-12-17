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

Updater and release (#194, #195), the Windows path, and cost limits per Card.

## Order

A1 and B1 first: one is a spike and one is a prefactor, both cheap. Then A2 with #81, and B2 on E2B. Track C interleaves once A3 lands. Foundation does not wait.
