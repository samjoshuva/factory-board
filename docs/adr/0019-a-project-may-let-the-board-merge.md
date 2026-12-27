# A project may let the board merge what is proved

Status: accepted, 2026-12-20. Changes the rule that only a person merges. [ADR 0023](0023-the-orchestrator-is-one-ongoing-agent.md) removed the Orchestrator's switch, which this also needed.

Merging was the last routine wait after a plan was approved, against the goal that a person plans and Factory delivers. We decided a project may turn on `[autopilot] merge_when_proved`. It is off unless the file says so, and the file that holds it is itself gated, so no agent can turn it on.

The board merges, never an agent: there is no tool for it, and agents still cannot approve or merge. It merges only when all of this holds, from its own records and from GitHub:

- the last Proving run passed on the commit that would be merged, and a reviewer cleared it in that run;
- the Card has acceptance criteria and every one is proved, with none let through unproved;
- no gated path, rule file or `.github/` file changed;
- no test was deleted, switched off or narrowed to one (read from the patch by the usual test names and skip markers, so it can miss an unusual one);
- it is one Ticket, or a whole Spec, not a group of Tickets proved apart;
- on GitHub the branch is at that commit, no check failed or is running, no review asks for changes or an approval, and nobody with write access commented.

A draft is marked ready, then left a moment so GitHub's checks can start. GitHub is asked to merge only that exact commit. A refusal is not asked again until the work changes; a conflict goes back to the agent twice, then to a person. Whatever is held waits for the person with the reason on the Card.

## Consequences

- A bad change can reach the base branch before anyone reads it. The gates, the Checks and the reviewer are what stand in the way, so a project with weak Checks should leave this off.
- With no checks on GitHub, the board relies on its own.
- A comment from a bot without write access does not hold a merge.

## Considered options

- GitHub's own auto-merge: waits only for what branch protection requires, which many repos do not set, and does nothing without GitHub.
- On for everyone: the first run of a new project has not earned it.
