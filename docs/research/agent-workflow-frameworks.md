# How other agent and workflow frameworks model customizable workflows

Research note, 2026-12-10. Primary sources only (official docs and vendor pages), fetched for this note. Each claim carries its URL. Where a page did not say something, the cell reads "not found" and nothing is guessed. Our own design is in `GLOSSARY.md`, `crates/engine/README.md`, ADRs 0002, 0006, 0007, 0008 and spec #38.

No repo convention for research notes existed (no `.scratch/`, nothing under `docs/` but ADRs, agents and the design system), so this file starts `docs/research/`.

## 1. Comparison

Shorthand: HITL = human in the loop. "Code" means the process is written in a programming language, not a data file.

| Framework | Declared as | Human approval and waiting | Retries and failure routing | Scheduling | Secrets | Sharing and templates | Visual editor | Safety defaults |
|---|---|---|---|---|---|---|---|---|
| Mastra | Code: steps with schemas, chained (M1) | A step suspends, a later `resume()` continues; snapshot kept in storage (M2) | Retries per workflow or step, non-retryable error, `onError`, branch by condition (M3) | Not found on the workflow pages (M1) | Not found | Workflows nest and clone (M1) | Studio shows a graph and per-step status; it runs and inspects, it does not author (M1) | Scorers grade step or agent output, sampled (M4) |
| Vercel Workflow SDK | Code: `"use workflow"` orchestrates, `"use step"` does work (V1) | Hooks pause and resume with external data; sleep for timers (V2) | Steps retry 3 times by default; fatal and retryable errors (V3) | `sleep` and timer events (V4) | Tokens and secrets must be made inside a step, not the replayed function (V1) | Not found | Not found | Hook token does not authorize the sender; the route must (V2) |
| Vercel agent products | eve agent as a directory of TypeScript and Markdown; dashboard agent builder (V5, V6); software factory is an architecture guide plus a template (V7, V8) | Template: person decides ready and merge; unattended runs stop at a draft PR (V8) | Template: two revision cycles, then report without a PR (V8) | Not found | Git credentials injected at the sandbox firewall, never inside it (V8) | Template exists (V8) | Dashboard agent builder (V6) | Push refuses main; no merge tool; evals for routing, safety, injection (V8) |
| LangGraph | Code: state graph, nodes, edges (L1) | `interrupt()` saves state, `Command(resume=...)` continues; checkpointer and thread id required (L2) | Retry policy per node; recursion limit raises an error (L1, L3) | Not found | Not found | Not found | Not checked | Interrupt payloads must be serializable; node reruns from its start on resume (L2) |
| Temporal | Code: workflow functions, activities do outside work (T1) | Signal sets a flag the workflow waits on; update returns a result and can validate (T2) | Activity retry policy with backoff, unlimited attempts by default; workflows do not retry by default (T3) | Schedules with overlap policy, catchup window, pause, backfill (T4) | Not covered on pages read | Not found | Not checked | Determinism enforced by replay (T1) |
| Inngest | Code: functions with `step.run` (I1) | `step.waitForEvent` with a match key and a timeout that returns null (I2) | Four retries by default, per step, non-retriable error (I1) | Cron trigger, UTC default, no DST correction (I3) | Not found | Not found | Not checked | Completed steps are not re-run (I1) |
| n8n | JSON workflow of nodes on a canvas (N1) | Review step before an AI tool call; approve or deny over chat, Slack, email and others (N2) | Error workflow starts with an Error Trigger; node On Error: stop, continue, or error output (N3, N4) | Not found on pages read | Credentials encrypted with an instance key; exports carry credential names, not values (N5, N1) | JSON export and import; templates carry no credentials; import from URL removed in 3.0 (N1, N6) | Canvas | Instance security guides: SSRF, node blocking, redaction (N5) |
| CrewAI | Tasks in a config file plus Python Flows with `@start`, `@listen`, `@router` (C1, C2) | `@human_feedback` blocks, or raises a pending state, saves it and resumes later (C3) | Guardrail failure returns the error to the agent; `guardrail_max_retries` default 3 (C1) | Not found | Not found | Not found | Not checked | Flow state saved to SQLite by default (C2) |
| OpenAI Agents SDK | Code: agents, tools, handoffs (O1) | `needs_approval` on a tool pauses the run; reviewer approves or rejects; state serializes (O1) | `MaxTurnsExceeded`; error handlers give a fallback output (O2) | Not found | Not found | Not found | Not found | Serialized state is unauthenticated; verify the reviewer server-side (O1); input guardrails run in parallel by default (O3) |
| Dify | YAML DSL exported from a canvas (D1) | Human Input node: form by web app or email; default timeout 3 days with a timeout branch (D2) | Not verified (error-handling page returned 404) | Schedule trigger, one per workflow, and webhook trigger (D3) | Secret-type variables are left out of exports (D1) | DSL export and import; apps shared as templates (D1) | Canvas | Request closes after first response (D2) |
| Flowise | Nodes on a canvas (F1) | Human Input node: proceed or reject, with feedback (F1) | Loop node back to an earlier node, max 5 by default; condition node (F1) | Not found | Encrypted credentials, key stored locally or in AWS Secrets Manager (F2) | Not found | Canvas (F1) | Loop cap by default (F1) |
| GitHub Actions | YAML: `on`, `permissions`, `jobs` (G1) | Environment required reviewers, wait timer, block self-approval (G2) | `needs` between jobs; failure routing not checked | `on.schedule` with `cron` and optional timezone (G1) | Environment secrets withheld until reviewers approve (G2); never in plain text in files (G3) | Starter workflows with a properties file (G4) | Not checked | Pin third-party actions to a commit; avoid `pull_request_target`; read-only token default advised (G3) |
| Buildkite | YAML `pipeline.yml` of steps (B1) | `block` step: prompt, fields, `allowed_teams` (B1) | `retry` automatic by exit status with a limit, manual with a reason; `depends_on` (B2) | Not found on pages read | `secrets` key names them; values in an encrypted store (B3) | Not found | Not checked | Signed pipelines: agent refuses a step whose signature is missing or wrong (B4); upload rejects secret-looking env values (B5) |

## 2. Evidence by framework

Short, in my own words. Source ids match the table.

### Mastra
- M1 https://mastra.ai/docs/workflows/overview : steps get input and output schemas, a workflow chains them; Studio gives a graph view, a generated input form, live status and replay, but runs rather than authors.
- M2 https://mastra.ai/docs/workflows/suspend-and-resume : a step suspends, status becomes suspended, a later resume restarts at that step; each step may declare a schema for the resume data; snapshots persist across restarts.
- M3 https://mastra.ai/docs/workflows/error-handling : `retryConfig` on a workflow, `retries` on a step, a non-retryable error to stop early, `onFinish` and `onError` callbacks, `.branch()` for conditions.
- M4 https://mastra.ai/docs/evals/overview : scorers return 0 to 1, attach to agents or single steps, run asynchronously at a sampling rate, and can be run later over stored traces.

### Vercel
- V1 https://workflow-sdk.dev/docs/foundations/workflows-and-steps : the workflow function is replayed from an event log, so it must be deterministic; steps hold side effects and retry; unguessable tokens belong in a step.
- V2 https://workflow-sdk.dev/docs/foundations/hooks : a hook pauses a run until external data arrives; the documented approval pattern posts a decision to a route that resumes the hook; the token alone does not prove who is sending, so the route must check the approver.
- V3 https://workflow-sdk.dev/docs/foundations/errors-and-retries : three retries by default, a fatal error skips them, a retryable error can set the delay.
- V4 https://workflow-sdk.dev/docs/api-reference/workflow/sleep : sleep by duration or date, no compute while paused.
- V5 https://vercel.com/agents.md : eve is an open-source framework where an agent is a directory of TypeScript and Markdown; the page names a visual agent builder and lists software factories as a use case.
- V6 https://vercel.com/changelog/build-and-deploy-eve-agents-from-the-vercel-dashboard : a dashboard agent builder (announced 2026-08-28) scaffolds an eve agent, makes a private Git repo and deploys it; the changelog says nothing on approvals.
- V7 https://vercel.com/kb/architecture/software-factories : an architecture guide, not a product. Stations classify, analyze, implement and review; people keep merge authority; deterministic rules, not the model, decide what waits; draft PRs only; each station in its own sandbox with deny-by-default egress; a separate verifier reruns checks.
- V8 https://vercel.com/templates/eve/eve-software-factory : the template. Foreman orchestrates Classifier, Analyst, Implementer and Reviewer; the reviewer uses a different model vendor and does not see the implementer's reasoning; two revision cycles then a report without a PR; draft PR only; tools have no merge; push refuses main; credentials injected at the sandbox firewall.

Verdict on "Vercel factory product": there is no product called an agent factory. What exists is the eve software factory template and architecture guide (V7, V8) and the dashboard agent builder (V6). A third-party post uses "agent factory" informally; not used here.

### LangGraph
- L1 https://docs.langchain.com/oss/python/langgraph/use-graph-api : `StateGraph`, nodes, edges, compile; retry policy per node.
- L2 https://docs.langchain.com/oss/python/langgraph/interrupts : `interrupt()` pauses and saves; resume with the same thread id; the node restarts from its beginning so code before the interrupt must be safe to repeat; put writes with side effects after it; the resume value can be validated against a schema.
- L3 https://docs.langchain.com/oss/python/langgraph/graph-api : a recursion limit caps super-steps (default 10,007 from 1.1.4) and raises an error.

### Temporal
- T1 https://docs.temporal.io/workflows : replay from an event history; workflow code must make the same decisions; anything touching the outside world goes in an Activity.
- T2 https://docs.temporal.io/develop/typescript/message-passing : a Signal delivers the human decision; an Update can validate and return a result; a Query reads without changing.
- T3 https://docs.temporal.io/encyclopedia/retry-policies : activity defaults are 1 second initial interval, backoff 2.0, unlimited attempts; non-retryable error types; workflows do not retry by default.
- T4 https://docs.temporal.io/schedule : a Schedule has its own identity; overlap policy defaults to skip; catchup window defaults to one year; pausing stops future actions but manual triggers still work; backfill replays a chosen period.

### Inngest
- I1 https://www.inngest.com/docs/features/inngest-functions/error-retries/retries : four retries after the first attempt, 0 to 20 configurable in the v4 TypeScript SDK, each step has its own counter and finished steps keep their result.
- I2 https://www.inngest.com/docs/features/inngest-functions/steps-workflows/wait-for-event : wait for a matching event with a timeout; returns null on timeout; only events after the wait starts count.
- I3 https://www.inngest.com/docs/guides/scheduled-functions : cron trigger, UTC by default, no daylight-saving correction; the page does not say how missed runs are handled.

### n8n
- N1 https://docs.n8n.io/workflows/export-import/ : workflows are JSON; exports include credential names and ids; remove them before sharing; import from URL was removed in 3.0.
- N2 https://docs.n8n.io/advanced-ai/human-in-the-loop-tools/ : a review step before an AI tool runs, showing the tool and its parameters; deny cancels and tells the agent.
- N3 https://docs.n8n.io/flow-logic/error-handling/ : an error workflow starts with an Error Trigger and gets the failed run's details.
- N4 https://docs.n8n.io/workflows/components/nodes/ : per-node On Error: stop, continue, or continue with an error output. Retry-on-fail limits not documented on that page.
- N5 https://docs.n8n.io/hosting/securing/overview/ : credentials are protected with an encryption key that can be rotated; hardening guides.
- N6 https://docs.n8n.io/workflows/templates/ : templates are pre-built workflows; credentials are not included.

### CrewAI
- C1 https://docs.crewai.com/en/concepts/tasks : tasks declared in config with description and expected output; guardrails by function or by an LLM-checked criterion; on failure the error returns to the agent; `guardrail_max_retries` default 3; `human_input` flag.
- C2 https://docs.crewai.com/en/concepts/flows : `@start`, `@listen`, `@router` and `or_`/`and_`; `@persist` to SQLite; a run can be forked from a saved state.
- C3 https://docs.crewai.com/en/learn/human-feedback-in-flows : human feedback can route through an LLM mapping free text to a listed outcome, or raise a pending state that saves the flow for later resume.

### OpenAI Agents SDK
- O1 https://openai.github.io/openai-agents-python/human_in_the_loop/ : a tool can require approval always or by a per-call function; the run pauses, interruptions are listed, state serializes, approve or reject and resume; a stored always-approve decision exists; serialized state is not authenticated.
- O2 https://openai.github.io/openai-agents-python/running_agents/ : a turn limit raises an error unless a handler supplies a fallback.
- O3 https://openai.github.io/openai-agents-python/guardrails/ : input, output and tool guardrails with tripwires; input guardrails run in parallel by default so the agent may already have acted; blocking mode stops it before it starts.
- Also https://ai-sdk.dev/docs/agents/loop-control : the Vercel AI SDK agent loop stops after 20 steps by default, and ends when a call needs approval. https://ai-sdk.dev/docs/ai-sdk-core/tools-and-tool-calling : approval returns a request part to the app instead of blocking.

### Dify and Flowise
- D1 https://docs.dify.ai/en/use-dify/getting-started/key-concepts : DSL is YAML; exports leave out logs and knowledge bases; secret-type variables leave exports unless included on purpose; apps are shared as templates by publishing the DSL.
- D2 https://docs.dify.ai/en/use-dify/nodes/human-input : a form by web app or email; buttons route to different paths; default timeout 3 days with a timeout branch, otherwise the run ends.
- D3 https://docs.dify.ai/en/use-dify/nodes/trigger/overview : schedule and webhook triggers are start nodes.
- F1 https://docs.flowiseai.com/using-flowise/agentflowv2 : node canvas; Human Input with proceed or reject and feedback; Loop node with a max count (default 5); Condition node.
- F2 https://docs.flowiseai.com/configuration/environment-variables : credentials encrypted; the key stored locally or in AWS.

### GitHub Actions and Buildkite (file format)
- G1 https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax : top-level `on`, `permissions` (to give the token the minimum), `jobs`; schedule under `on` with cron.
- G2 https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments : required reviewers, optional self-approval block, wait timer up to 30 days; environment secrets are not released until approval.
- G3 https://docs.github.com/en/actions/reference/security/secure-use : no secrets in plain text in workflow files; pin third-party actions to a commit; keep the token read-only by default; avoid privileged triggers on untrusted code; do not pass untrusted text into inline scripts.
- G4 https://docs.github.com/en/actions/how-tos/reuse-automations/create-workflow-templates : templates live in an organization repo with a properties file (name, description, categories, file patterns).
- B1 https://buildkite.com/docs/pipelines/configure/step-types/block-step : a block step pauses for a person; prompt text, input fields stored for later steps, `allowed_teams`.
- B2 https://buildkite.com/docs/pipelines/configure/step-types/command-step : automatic retry by exit status with a limit, manual retry with a reason, `timeout_in_minutes`, `depends_on`, `concurrency`.
- B3 https://buildkite.com/docs/pipelines/security/secrets/buildkite-secrets : the file names secrets; values live in an encrypted store.
- B4 https://buildkite.com/docs/agent/self-hosted/security/signed-pipelines : steps are signed on upload and the runner refuses mismatches by default.
- B5 https://buildkite.com/docs/pipelines/configure/dynamic-pipelines : pipeline upload can reject values from env vars whose names look like secrets (off by default on agent v3).

## 3. Ideas worth adapting

We already have the hard parts: six Step types (`workflow.rs`), holds by Step type (`approval.rs`), `on_fail` with retry limit, schedules (`schedule.rs`), keychain secrets (`secrets.rs`), Templates (`templates.rs`), base/override, share/import with command approval (`workflow_share.rs`, `phase_commands.rs`), connected tools (`gates.rs`), checklist scoring (`checklist.rs`), test Cards (`test_card.rs`). The ideas below are gaps against them, each with the smallest first step. Ticket numbers are not known for most parts; only spec #38 and the SEO Template ticket #62 are named, otherwise the module is.

1. A reason or form on an approval, not just approve and deny with a note.
   Seen: Mastra step resume schema (M2), LangGraph validated resume value (L2), Buildkite block prompt and fields (B1).
   Maps to: `approval.rs`, the approval Step type in `workflow.rs`.
   Smallest first step: an optional `prompt` on an approval phase, shown beside the proof files when the person approves. Typed fields later, only if a downstream phase needs the answer.

2. A timeout on a wait that raises a notice and never advances the Card.
   Seen: Inngest wait timeout (I2), Dify 3-day timeout (D2), GitHub wait timer (G2).
   Maps to: the wait Step, Needs-you notices (`recovery.rs`).
   Smallest first step: `timeout_days` on a wait; at expiry the Card gets a Needs-you notice. Do not copy the branch that continues on timeout (section 4).

3. Separate "could not run" from "failed" in retries.
   Seen: non-retryable errors in Temporal (T3), Inngest (I1), Mastra (M3), Vercel (V3).
   Maps to: `proving.rs`, `phase_commands.rs`, the `on_fail` retry count.
   Smallest first step: a checks or deliver command that cannot start (missing binary, secret not stored) stops the Card as Needs you without spending a retry. Today an unapproved command already refuses the run; this extends the same idea to start errors. Confirm against `proving.rs` before building.

4. Schedule overlap rule and a declared timezone.
   Seen: Temporal overlap default skip and catchup window (T4), Inngest UTC and DST warning (I3), GitHub timezone field (G1).
   Maps to: `schedule.rs`. Ours already makes one Card for missed dates and pauses without backfill; it is UTC only.
   Smallest first step: do not create a scheduled Card while the previous Card of the same schedule is still open (skip), recorded on the timeline. Timezone is an open question.

5. A content hash on exported Workflows, shown on import.
   Seen: GitHub pins actions to a commit (G3), Buildkite signs steps and refuses mismatches (B4).
   Maps to: `workflow_share.rs` (`export_workflow`, `preview_workflow_import`), `command_approvals`.
   Smallest first step: `export_workflow` prepends a hash comment of the folded file; the import preview prints it so two teams can confirm they hold the same file. No signing, no keys, nothing trusted automatically.

6. Refuse secret-looking values anywhere in a Workflow file, not just in `tools`.
   Seen: GitHub says never plain text in files (G3), Buildkite upload check (B5), Dify excludes secret variables from exports (D1), n8n exports leak credential names (N1).
   Maps to: `workflow::parse`; the `tools` check described in README "Connected tools per phase".
   Smallest first step: extend the existing password-shaped refusal to `prompt`, `commands` and `checklist` text, with a message that does not repeat the value. Needs a false-positive review on the SEO and software Templates.

7. A default cap on agent turns.
   Seen: AI SDK stops at 20 steps by default (see loop-control link above), Flowise loop default 5 (F1), LangGraph recursion limit (L3), OpenAI max turns (O2).
   Maps to: `config.rs` `max_turns_per_card` and `cost_usd_per_card`, both `None` by default.
   Smallest first step: decide whether a Project with no limit should get a generous default and a visible "cap reached" Needs-you notice. Behaviour change for existing boards, so it needs the founder's call (see questions).

8. Template metadata.
   Seen: GitHub properties file with description, categories, file patterns (G4).
   Maps to: `templates.rs` (`TemplateSummary`), the SEO Template from #62.
   Smallest first step: add `description` to `TemplateSummary` so the editor shows what a Template is for before it is chosen. File patterns, to suggest a Template for a folder, come later.

9. Show checklist history to the Retro.
   Seen: Mastra scorers keep scores per step and can be run over stored traces (M4).
   Maps to: `checklist.rs`, `retro.rs` (Proposals name one target, including a Check).
   Smallest first step: store, per checklist line, pass and fail counts across Cards; the Retro may propose rewriting a line that fails often. A numeric 0 to 1 score is not needed; our pass or fail with override matches the spec.

10. Keep the scorer blind to the drafter's reasoning.
    Seen: the eve template's reviewer uses a different vendor and does not see the implementer's reasoning (V8); the architecture guide asks for a verifier that reruns checks in a fresh environment (V7).
    Maps to: `checklist.rs` second-agent scoring.
    Smallest first step: check whether the scoring prompt receives only the artifact and the checklist. I did not read `checklist.rs` for this; verify before claiming it holds. A different vendor is out of scope (Codex).

11. State the idempotence rule for delivery commands.
    Seen: LangGraph says put side effects after the pause and make code before it safe to repeat (L2); Inngest keeps finished steps (I1).
    Maps to: `phase_commands.rs` delivery on the founder's move to Done.
    Smallest first step: a README note that a failed delivery can be run again, so commands should be safe to repeat, and a timeline line per attempt. No new mechanism.

12. A "go back to phase" for the founder is the equivalent of fork and replay.
    Seen: CrewAI fork from saved state (C2), Mastra replay (M1).
    Maps to: `MoveCard` and Card folder versions (`CardFolders`).
    Smallest first step: none needed; confirm the UI offers it for non-software Cards. Listed so it is not rebuilt.

## 4. What we should deliberately not copy

The safety floor from ADR 0002 and 0008: an agent never delivers, the guard stays on, approvals wait for a person, commands in a new or changed Workflow need approval, unknown keys are refused. Spec #38 Out of Scope items are named where they apply.

| Pattern seen | Source | Why not | Spec Out of Scope or floor |
|---|---|---|---|
| Stored "always approve" per tool | O1 | Removes the person from future gates; our approvals are once, per Card, or deny with a note | Floor: approvals wait for a person |
| A timeout that continues down another path, or returns null the code then acts on | D2, I2 | Waiting must never turn into consent | Floor: approvals wait for a person |
| An LLM mapping free-text feedback to the next phase | C3 | A model would be choosing a gate outcome | Floor: approvals wait for a person; also conditional branches |
| Conditional branches, routers, parallel paths | M3, L1, C2, D1, F1 | ADR 0008 chose one line of phases so a shared file stays readable | Out of Scope: parallel paths and conditional branches |
| A loop node to retry or iterate | F1 | Our `on_fail` return with a retry limit is the loop | Out of Scope: conditional branches |
| Workflows as code, determinism rules, replay | M1, V1, T1, I1, L2 | ADR 0002 rejected code plugins; a shared program cannot be read and trusted like a data file | ADR 0002 considered options |
| Resume by token, webhook or signal from outside | V2, T2, O1 | A token alone does not prove who is sending (V2) and serialized state is unauthenticated (O1); our approvals are commands from the app on one person's computer | Out of Scope: watching outside services; shared board |
| Approval by email link to external addresses | D2 | Needs a hosted service and more than one person | Out of Scope: shared or hosted board |
| Guard running in parallel with the agent | O3 | The agent may already have acted when the check trips; our canary and guard run before the run starts | Floor: guard stays on |
| Unlimited retries by default | T3 | Our retries are bounded and end as Needs you | Floor: Cards stop and ask |
| Passing secrets to every job or agent step | G3, B3 | Our secrets reach only the board's delivery command, never a checks command or an agent | Floor: agent never delivers; spec stories 56 to 58 |
| Plugin or third-party action ecosystems | G3 | A pin does not fix running unseen code; ours is data plus approved exact commands | Floor: commands need approval; Out of Scope: publishing beyond secret-using commands |
| Import by URL | N1 | n8n removed it; import stays a pasted or opened file with a preview | Floor: commands need approval |
| A graph canvas as the editor | D1, F1 | Our editor is a list that reads and writes the same TOML | ADR 0008 considered options |
| Other agent runtimes (OpenAI Agents SDK, CrewAI agents) | O1, C1 | Claude Code only for now | Out of Scope: Codex or any other agent |
| Draft-PR-only plus a person marking ready | V8 | Matches us already; noted as agreement, not a gap | Floor |

## 5. Open questions

1. Should `max_turns_per_card` and `cost_usd_per_card` have a default? Other SDKs ship one (AI SDK 20 steps). It would change existing boards.
2. Timezone for schedules: keep UTC only, or add a field? Inngest documents that daylight saving can run a schedule zero or two times in a day (I3). We read the clock through a port, so a fake can test it.
3. Is a missed-date policy of one Card enough, or do some teams want a catchup window like Temporal's (T4)? The spec says one Card.
4. Hash on export: worth it, or does the command approval already cover the risk? A hash does not stop a bad file, it only shows two files are the same.
5. Does `checklist.rs` give the scoring agent the drafting agent's reasoning? I did not check; answer before relying on idea 10.
6. What does a failed delivery leave behind? A command that half ran may need a person's judgement; today's timeline shows the output. Is a "delivery attempted" marker needed?
7. Not verified in this note: Dify node retry and error branch (page 404), LangGraph and Temporal secret handling and visual tools, Mastra and Inngest sharing, n8n retry-on-fail limits, GitHub `permissions` defaults, Buildkite scheduling. Fetch before citing.
8. Is a typed approval form (idea 1) wanted before any non-software Workflow needs it?
