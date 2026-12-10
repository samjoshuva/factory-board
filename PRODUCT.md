# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Tauri desktop shell around a web UI (user's answer). Frontend framework not yet decided. Platform is `web` because the design language is the web UI inside the shell, not native OS controls.

## Users

A solo founder running their own software projects, who captures work, approves plans and reviews pull requests. Designed for one person now; a small team may use it later, so nothing should assume a single user in a way that is costly to undo (for example, who approves a gate).

## Product Purpose

A local-first software factory. Ideas are captured on a board, planned in the morning, built by Claude Code in isolated git worktrees, proven with before/after screenshots or metrics, and shipped as pull requests for human review. A retro loop feeds lessons back into the project's rules. Success: the founder spends their time on decisions (gates) and review, not on babysitting builds.

## Positioning

Two things a neighboring tracker or background-agent tool could not truthfully copy:

- Every ticket ships with proof (screenshots or metrics) before it reaches a pull request, and only the founder can approve a gate.
- It is local-first and reusable across projects: runs on the founder's machine in isolated worktrees, with GitHub issues as the single source of truth and a retro loop that improves the rules.

Design lineage: the phase and gate model is borrowed from Mastra Factory (resting / working / terminal phases, human gates, one skill per column). No Mastra code is used.

## Operating Context

- A card is the board's view of one GitHub issue and never a separate record that can drift from it.
- Work is charted as a Wayfinder map in the repo's issues (label `wayfinder:map`); issue tracker is GitHub via the `gh` CLI (see `docs/agents/issue-tracker.md`).
- Agents run in isolated git worktrees; results land as pull requests.

## Capabilities and Constraints

Terminology is fixed in `GLOSSARY.md`: Card, Idea, Ticket, Review card, Spec, Phase (resting / working / terminal), Status (idle, running, needs you, failed, blocked), Gate, Check, Proof kind (UI, performance, behaviour or data, none), Proof. Use these words in UI copy; avoid the glossary's listed alternatives (task, item, stage, lane, state, evidence).

- A Spec is shown as a progress rollup, not as a card in a column.
- Status is separate from Phase; a Gate is a move between phases that only the founder can approve.
- A Check is a named command a project declares as part of done; its result is stored on the Review card.
- Undecided: frontend framework, how the board talks to GitHub and Claude Code, multi-project handling, team/multi-user model.

## Brand Commitments

Name: dpaperwork Factory ("dpaperwork" is always lowercase). The repository, package names, app identifier and `factory.toml` keep the older factory-board name. The mark is "Sawtooth": a factory roof with one lit window, standing for the running build. Near-black and white, with the window in the success green; never recolour it otherwise or add a gradient. No voice guide yet.

The app icon is generated from `src-tauri/icons/icon.svg`: run `pnpm tauri icon src-tauri/icons/icon.svg -o <empty folder>` and copy the files listed under `bundle.icon` in `tauri.conf.json` into `src-tauri/icons/`.

## Evidence on Hand

Status is planning. No application code, screenshots, users or metrics exist yet; future work must not fabricate any. Existing documents: `README.md`, `GLOSSARY.md`, `docs/agents/issue-tracker.md`.

## Product Principles

- The founder decides, agents execute: gates are human-only and always visible.
- Nothing ships without proof; absence of proof is surfaced, never hidden.
- GitHub is the source of truth; the board is a view, never a second record.
- Status and phase stay distinct, so "needs you" is unmistakable at a glance.
- Local-first and reusable: the board works per project without a hosted service.
