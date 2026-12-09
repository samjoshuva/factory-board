# factory-board

A reusable, local-first software factory: a board where ideas are captured, planned in the morning, built in isolated git worktrees by Claude Code, proven with before/after screenshots or metrics, and shipped as PRs for human review. A retro loop feeds lessons back into the rules.

Status: planning. The work is charted as a Wayfinder map in this repo's issues (label `wayfinder:map`).

The board's own `factory.toml` has an empty `[worktree] teardown` because this repo has no database: there is no per-card database to drop, so a finished card removes only its worktree. A project with a database sets `setup = ["createdb {db}"]` and `teardown = ["dropdb --if-exists {db}"]` (see `crates/engine/README.md`).

Design lineage: the phase and gate model is borrowed from Mastra Factory (resting / working / terminal phases, human gates, one skill per column). No Mastra code is used.
