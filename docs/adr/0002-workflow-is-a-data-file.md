# The workflow is a shareable data file with a fixed safety floor

Status: accepted, partly built (ADR 0006). The four step types and fixed phases are superseded by ADR 0008, and the step types and bases by ADR 0021.

Phases and rules are fixed in the engine's code, and the board is meant to be a general agent factory, for software and for other work such as accounting and SEO. We decided a Workflow is a TOML file whose phases are built from four step types the engine knows: agent run, checks and proof, approval and deliver. Merging a pull request is one kind of delivery, not a step type of its own.

Each phase names its step type, its skill or commands, whether it waits for a person, and which earlier phase it returns to on failure, with a retry limit. One file can hold several Workflows, picked by label, with a default. A Workflow chooses its agent: Claude Code now, Codex later (Codex needs its own guard enforcement, not yet investigated). Today's board ships as the default Workflow, and a shared base can carry local overrides.

Each team writes its own Workflow; the factory ships only the software one as a starting point. The generic factory is built before the Spec run, which then becomes one of its Workflows. What is built and what comes next is in ADR 0006.

No file can let an agent deliver work, turn off the guard, or skip a person's approval of a new or changed file's commands. A file may add approvals and may drop plan approval.

## Considered options

- Settings only, or today's phases with configurable contents: much smaller, but not a general factory.
- Pull request and merge as step types: meaningless outside software.
- Code plugins, as in DeepSeek Harness: more powerful, but a shared plugin cannot be read and trusted the way a data file can.
