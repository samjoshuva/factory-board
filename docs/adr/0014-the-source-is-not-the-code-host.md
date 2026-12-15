# Where work comes from is separate from where code goes

Status: accepted, 2026-12-14. Builds on 0004.

GitHub did two jobs for the board: it held the work and it held the code. They are now two interfaces. A **Source** lists work with its parents, blockers and done state, and takes writes back. The **code host** holds branches, pull requests and merges. A Project chooses its Source (GitHub issues, dpaperwork or neither) and can have a repo or not, either way round.

Rules never name a Source. Each one declares what it supports (parents, blockers, labels, text, statuses, results, new items) and the board keeps to itself whatever the Source cannot take. Only the adapters know GitHub or dpaperwork.

The saved board keeps the name `github` for the mirror of the Source's work, so boards saved before load unchanged. A Source whose keys are not numbers gets board ids from a reserved range, and `Card.origin` says where each Card came from.
