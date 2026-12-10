# The board runs a workflow file in steps, and refuses what it cannot run

Status: accepted, first step built.

A team writes its own Workflow (ADR 0002), but the board's phases are still fixed. Rather than rewrite both at once, the board takes from `workflow.toml` what it can honour and refuses a file that asks for more, naming what and why. Silently ignoring a setting would let a team believe a rule was in force when it was not.

Today it honours, per issue label: the Planning and Building skill and instructions, and the Proving retry limit. What the file leaves out comes from `factory.toml`.

The order after this (superseded by ADR 0008):

1. Let cards follow a Workflow's own phases, including on the Kanban.
2. Add cards with no GitHub and no repository, each with its own folder.
3. Connect dpaperwork, then prepare the open-source release.

Dropping plan approval, and a file's own commands, stay refused until the board asks a person to approve a new or changed file's commands.
