# Open Factory Spec (Warp): what to take and what to leave

Researched 2026-12-17. Source: the repository `warpdotdev/open-factory-spec` (v0.2.0, MIT, last pushed 2026-12-14): `README.md`, `SPEC.md`, the eight component guides under `docs/` and the schemas for workers, runners and the shared definitions. Not read: Warp's own documentation and blog posts that the repo links to. Nothing was run. Where a line below is our reading and not the spec's words, it says so.

## What it is

A declarative file layout for a "software factory": a `factory.yaml` plus Markdown and YAML files for workers, a blueprint (stages, transitions, human gates), runners (sandboxes), automations and webhooks (triggers), skills, scorers (LLM judges) and benchmarks (replay past tasks across models). It separates what a factory does from the infrastructure that runs it, and invites other runtimes. Warp's cloud product is the reference runtime and uses its own schema version. Maintained by Warp for now.

## What lines up with Factory

| Open Factory Spec | Factory today | Reading |
| --- | --- | --- |
| Blueprint: stages, natural-language transitions the agent chooses, human gates | Workflow with Paths, Questions and gates (#99, ADR 0007 and 0008) | Same idea. Ours keeps safety fixed. The spec adds nested scopes and `extends` for shared parts. |
| Foreman worker | Orchestrator | Same role. |
| Skills: `SKILL.md`, factory-wide or scoped to one worker, scoped wins | Project skills, named by a phase (ADR 0010, #83) | Same format. Matches the founder's rule: skills at each step, no agent of our own. |
| Worker names a `harness` (`type`, `model`, `reasoningLevel`, `auth`) and a `runner` | One agent per Workflow, model and effort pickers | The shape to copy for Track A. |
| Runner: sandbox as data (OS, arch, image, compute shape, setup commands, GUI capability) | Local sandbox and Docker sandbox (ADR 0009, 0012) | The shape to copy for a Place. |
| `networkPolicy` per worker: allowed and denied hosts; an empty object denies all | Per-phase network list for delivery commands | Same idea, wider reach. |
| Hooks: a runtime that cannot enforce the declared hooks must refuse the run, a strict source that fails denies the action, an allow never overrides a denial, an unanswered approval denies | The guard, the canary, "an agent that cannot block a tool may not build" | Independent confirmation of our safety rule, and wording worth reusing. |
| Scorers: rubric file, labels with scores, passing score, sampling rate, per worker or stage | Criteria judge (#94) and reviewer (#115) | Ours judges one Card. Theirs also samples production runs over time. |
| Benchmarks: replay tasks pinned to commit SHAs across a matrix of models and harnesses, compare quality, latency and cost | Nothing | The missing piece for choosing a provider with evidence. |

## What the spec says about harnesses

- A harness is a name plus settings: `type` (examples given: `oz`, `claude-code`, `codex`, `gemini`, `pi`), `model`, `reasoningLevel` and `auth`. The spec keeps the list open.
- `auth` is either a named managed secret or the ambient environment. A secret is referenced by name and its value is never in a file. Same as our keychain rule.
- `model` and `harness` are mutually exclusive. `model: x` means "x on the runtime's default harness".
- A factory-level default cascades to workers, and a worker overrides only what it names. Lists such as secrets and MCP servers replace, and an empty list clears.
- Scorers have their own default model, separate from workers, so judging can use a cheaper model.

Our reading: this is wrap, not build. The spec never describes an agent loop. A harness is something the runtime launches. That matches the decision to use existing agents and skills.

## What to take

1. **The harness shape for per-phase choice** (roadmap A2): `agent`, `model`, `effort` and `auth` by name, set as a default and overridden per phase, with the same inherit and clear rules.
2. **A Place as a declared profile** (roadmap B1): OS, image, size, setup commands, network policy, whether a GUI browser is available. An adapter (local sandbox, Docker, E2B, Daytona) implements the profile. The spec has no hosted-sandbox vendors in it, so it does not answer the E2B and Daytona question; it only says the profile belongs in data.
3. **Benchmarks, as "compare on your own past Cards"** (new roadmap A4). Our Cards already keep the Workflow, skills and instructions they started with, so a past Card can be replayed against another provider and compared on result, time and cost. This is what makes "use a cheaper model for review" a decision with evidence.
4. **Sampled scoring** on finished work over time, feeding the Retro. Smaller, and later.
5. **The hook rules**, as the wording for the harness contract (#198).

## What to leave

- Warp hosted shared components (`warp/core/...`). We have Workflow export and import (#92) and no host.
- Cloud-only runners and a hosted foreman. Factory runs on one person's computer.
- Automations and webhooks as the main way work starts. They need something always listening. ADR 0013 removed schedules because the board runs only while the app is open. They come back only with an unattended-runs decision (roadmap B3).
- Many small files for one Workflow. ADR 0002 keeps a Workflow as one data file, and that stays.
- Team-first parts: several repositories, integrations by name, cloud role federation.

## Compatibility

The spec invites other runtimes, and a later import from or export to it looks feasible for workers, stages, skills and gates. Our Checks, Proof and criteria have no counterpart there, so a round trip would lose them. Borrowing its field names now keeps that option cheap. We do not claim compatibility until it exists (`docs/positioning.md`).

## Open questions

- Warp's own documentation may define harness types and the runner contract more precisely than the repo does. Read it before the harness contract is final.
- The spec's `v0.2.0` changed from `v0.1`. Expect it to move.
