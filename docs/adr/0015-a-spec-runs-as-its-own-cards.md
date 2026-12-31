# A Spec runs as its own Cards on a shared branch

Status: no longer used. Every part of a parent is now an ordinary Card with its own review and pull request, and the parent is done when they are. In use it was one more way to run work, with its own page, branches and rules, for something blocked-by links already order.

ADR 0003 gave a whole Spec to one agent run using the `implement-spec` skill. Since then the board has gained an Orchestrator with a Worker per Card. We decided the board runs a Spec's Tickets as Cards. Each has its own proof, retries and spending limit; it works without Git; and it depends on no skill the user may not have.

The Spec has a branch off the base branch. A Ticket starts from that branch, and when it finishes its working phases it is merged into it (it has landed), which frees the Tickets it blocked. Nothing reaches the base branch until the parent, carrying every Ticket, has been checked and approved once.

## Considered options

- One agent run with `implement-spec`: less to build, but one spend cap for the whole Spec, little to see per Ticket, and Git only.
- One pull request per Ticket, or stacked pull requests: rejected in ADR 0003 for the same reasons.

## Consequences

- A very large Spec makes a very large pull request. Splitting it is the founder's call.
- A check that fails on the whole goes back to the Ticket that landed last, which may not be the one at fault.
