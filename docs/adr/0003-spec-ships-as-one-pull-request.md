# A Spec run is one agent run that ships as one pull request

Status: accepted. One start, one review and one pull request stand. How the Spec runs (one agent run with the `implement-spec` skill) is replaced by [ADR 0015](0015-a-spec-runs-as-its-own-cards.md).

GitHub only closes a blocking issue at merge, so building each Ticket from the base branch would force one merge per Ticket before the next could start. The `implement-spec` skill already builds a Spec's Tickets in dependency order, in parallel where it can, on one integration branch. We decided a Spec run starts one agent run with that skill, and the board then runs the Checks and opens the pull request itself. The founder approves once to start and reviews once at the end, with each Ticket's criteria listed.

Order and blocking are read from GitHub and the board never invents its own. Blockers outside the Spec must be closed on GitHub. A Ticket marked Later (a `later` label on GitHub), or closed as "not planned", is left out and its dependents wait. If a Ticket fails, independent Tickets still build and the pull request is held until the failed one is fixed or dropped.

## Considered options

- The board orchestrating Tickets itself: rebuilds what the skill does. Chosen against at the cost of one spend cap for the whole Spec and less per-Ticket visibility.
- One pull request per Ticket: the founder merges once per Ticket.
- Stacked pull requests: smaller reviews, but rebasing and merge order become the board's problem.
