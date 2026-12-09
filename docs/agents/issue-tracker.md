# Issue tracker: GitHub

Issues for this repo live on GitHub; use the `gh` CLI. See Wayfinding operations below.

## Wayfinding operations

- **Map**: one issue labelled `wayfinder:map` (Destination / Notes / Decisions so far / Not yet specified / Out of scope).
- **Child ticket**: a GitHub sub-issue of the map, labelled `wayfinder:<type>` (`research`, `prototype`, `grilling`, `task`).
- **Blocking**: native issue dependencies (`gh api --method POST repos/samjoshuva/factory-board/issues/<child>/dependencies/blocked_by -F issue_id=<blocker database id>`).
- **Frontier**: open children with no open blocker and no assignee.
- **Claim**: `gh issue edit <n> --add-assignee @me`.
- **Resolve**: comment the answer, close the issue, append a gist + link to the map's Decisions so far.
