# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Tauri v2 desktop shell, Rust engine, React with Tailwind and shadcn. Platform is `web` because the design language is the web UI inside the shell, not native OS controls.

## Users

Founders of small software agencies who already use Claude Code, solo founders running their own products, and later people with repeatable work that is not code (see `docs/positioning.md`). One person captures work, approves plans and reviews what was done. A small team may use it later, so nothing should assume a single user in a way that is costly to undo (for example, who approves a gate).

## Product Purpose

A local-first factory that gets work done the way you do it. You say how you work, Claude Code does the work, proves it, and stops where you want to decide. Software is planned, built in isolated git worktrees, proven with tests, before/after screenshots or metrics, and opened as a pull request. Work that is not code runs in any folder, with no Git and no GitHub. A retro loop feeds lessons back into the rules. Success: the person spends their time on decisions (gates) and review, not on babysitting builds.

## Positioning

`docs/positioning.md` holds what we say in public. The differences, in order:

- It follows your process: you describe how you work, and nothing is written until you accept.
- It shows proof: what is not proved says so.
- It stops where you decide: only a person approves a gate. Merging is yours unless you let Factory merge what is fully proved.
- It is not only for code: a plain folder works.

Design lineage: the phase and gate model is borrowed from Mastra Factory (resting / working / terminal phases, human gates, one skill per column). No Mastra code is used.

## Operating Context

- A Factory is one board for one scope of work, with one or more Codebases (folders, with or without Git). Each Card is built in exactly one (ADR 0016).
- A Card comes from a Source (GitHub issues or dpaperwork) or is captured on the board. Where a Source owns a fact, the Card shows it and keeps no copy of its own (ADR 0004, 0014).
- The code host is separate from the Source. Git work lands as pull requests; other work is delivered only after a person approves it.
- Work on Factory itself is charted as a Wayfinder map in this repo's issues (label `wayfinder:map`); see `docs/agents/issue-tracker.md`.

## Capabilities and Constraints

Terminology is fixed in `GLOSSARY.md`: Factory, Codebase, Card, Idea, Ticket, Review card, Spec, Blueprint, Phase (resting / working / terminal), Status (idle, running, needs you, failed, blocked, later), Gate, Check, Proof kind (UI, performance, behaviour or data, none), Proof. Use these words in UI copy and avoid the glossary's listed alternatives.

- A Spec is shown as a progress rollup, not as a card in a column.
- Status is separate from Phase; a Gate is a move between phases that only a person can approve.
- A Check is a named command a Codebase declares as part of done; its result is stored on the Review card.
- Runs on Macs with Apple silicon, with Claude Code as the only agent today. What comes next is in `docs/roadmap.md`.
- Undecided: the team and multi-user model.

## Brand Commitments

Name: Factory in the app; dpaperwork Factory in public (see `docs/positioning.md`, which also sets the voice). The repository, package names, app identifier and `factory.toml` keep the older factory-board name. The mark is "Sawtooth": a factory roof with one lit window, standing for the running build. Near-black and white, with the window in the success green; never recolour it otherwise or add a gradient.

The app icon is generated from `src-tauri/icons/icon.svg`: run `pnpm tauri icon src-tauri/icons/icon.svg -o <empty folder>` and copy the files listed under `bundle.icon` in `tauri.conf.json` into `src-tauri/icons/`.

## Evidence on Hand

A public beta (0.1.0-beta.9), open source under Apache-2.0. Real runs on dpaperwork are in progress. There are no measured results, customer numbers or testimonials; do not fabricate any. Existing documents: `README.md`, `GLOSSARY.md`, `docs/positioning.md`, `docs/roadmap.md`, `docs/adr/`, `docs/guide/`.

## Product Principles

- The person decides, agents execute: gates are human-only and always visible.
- Nothing ships without proof; absence of proof is surfaced, never hidden.
- Whoever owns a fact keeps it: the board shows what a Source says and keeps no second copy.
- Status and phase stay distinct, so "needs you" is unmistakable at a glance.
- Local-first and reusable: it works per Factory without a hosted service.
