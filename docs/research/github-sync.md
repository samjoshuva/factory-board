# GitHub sync for a local board app

Research for samjoshuva/factory-board#4. Date: 2026-12-09. Primary sources only (GitHub docs, GitHub changelog, live API responses). "Verified live" means I called the endpoint with `gh api` as read-only GETs against this repo.

## Recommendation (short)

1. **Source of truth for shared fields is GitHub; the board keeps a local mirror.** Sync is a pull loop plus an outbox of local writes. Do not try to make the board a second authority.
2. **Poll, do not use webhooks, in v1.** Poll `GET /repos/{o}/{r}/issues?state=all&since=<cursor>` with a stored ETag, honour `X-Poll-Interval`, and send serial writes. A local-only app cannot receive webhooks without a tunnel, and `gh webhook forward` is documented as test/dev only.
3. **Model hierarchy as native sub-issues and ordering as native `blocked_by` dependencies.** Both have REST endpoints and webhooks. Keep Projects v2 out of v1 (GraphQL-only, org-only webhooks, and the board is the "project" already).
4. **`inbox` label is the phone capture channel.** Poll for `labels=inbox`; on import, create the card and remove the label (or swap to a `triaged` label) in the same sync step.
5. **Conflicts: field-level last-writer-wins by `updated_at` for scalar fields, with the base snapshot stored per card; set-union for labels; GitHub wins for open/closed state; never auto-merge `body` text, keep both and flag.** GitHub offers no optimistic concurrency for PATCH, so the app must detect conflicts itself.

## 1. Endpoints used, verified

### Sub-issues
Source: https://docs.github.com/en/rest/issues/sub-issues

| Method and path | Notes |
|---|---|
| `POST /repos/{owner}/{repo}/issues/{issue_number}/sub_issues` | Body `sub_issue_id` (integer, required), optional `replace_parent` (boolean). Returns 201 with the issue. |
| `GET .../issues/{n}/sub_issues` | List, `per_page` max 100. |
| `GET .../issues/{n}/parent` | Parent of a sub-issue. |
| `DELETE .../issues/{n}/sub_issue` | Body `sub_issue_id`. Note singular `sub_issue`. |
| `PATCH .../issues/{n}/sub_issues/priority` | Body `sub_issue_id` plus `after_id` or `before_id`. Reorders children. |

Confirmed facts:
- **`sub_issue_id` is the issue's `id`, not its `number`.** The docs describe it as "the id of the sub-issue" while `issue_number` is the number. Live: issue #4 here has `id` 6893086953 and `number` 4, so the two are very different values. Resolve `id` from `GET /repos/{o}/{r}/issues/{n}` (field `id`) before calling.
- The sub-issue must belong to the same repository owner as the parent.
- Add and remove are subject to secondary rate limiting if content is created or removed too quickly; POST can return 422 for validation failure or spam detection.
- Limits: up to 100 sub-issues per parent, 8 levels of nesting (https://docs.github.com/en/issues/tracking-your-work-with-issues/using-issues/adding-sub-issues). Cross-repo sub-issues are supported in the UI (same page).
- The issue object carries `sub_issues_summary` (`total`, `completed`, `percent_completed`) (https://docs.github.com/en/rest/issues/issues). Verified live on #4.
- The docs page does not state required token scopes.

### Dependencies (blocked_by)
Source: https://docs.github.com/en/rest/issues/issue-dependencies

| Method and path | Notes |
|---|---|
| `POST /repos/{owner}/{repo}/issues/{issue_number}/dependencies/blocked_by` | Body `issue_id` (integer, required): the id of the issue that blocks the current one. 201 with the issue. |
| `GET .../dependencies/blocked_by` | Issues blocking this one. Verified live (returned `[]`, HTTP 200, with an ETag). |
| `DELETE .../dependencies/blocked_by/{issue_id}` | Remove. Path takes the id. |
| `GET .../dependencies/blocking` | Issues this one blocks. |

Confirmed facts:
- `issue_id` is described as an id. The page does not say "not number" in so many words, but the response schema lists `id` and `number` separately and the sub-issue endpoint is explicit; treat it as the `id`. Worth a one-line write test before building on it.
- Dependencies are GA since 2025-08-21 in REST, GraphQL (`addBlockedBy`) and webhooks; limit 50 issues per relationship type (blocked by, blocking) (https://github.blog/changelog/2025-08-21-dependencies-on-issues/).
- The issue object carries `issue_dependencies_summary` (`blocked_by`, `blocking`, `total_blocked_by`, `total_blocking`). Verified live.
- Only `blocked_by` can be written; `blocking` is its inverse and read-only through REST. Store one direction locally.

Not verified: GraphQL input shapes for `addSubIssue` / `addBlockedBy` (the reference index page I could fetch did not list them). REST covers everything needed, so this does not block the design.

## 2. Reading changes: polling vs webhooks

### Polling (recommended for v1)
Sources: https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api and https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api

- Save `etag`, send it back as `If-None-Match`. A `304 Not Modified` does not count against the primary rate limit when the request is authenticated. Conditional requests are GET-only. Verified live: issue list responses carry an `ETag`, and the CORS header exposes `X-Poll-Interval`.
- Keep page size, page number and filters identical across polls to get more 304s. Sorting by `updated` can shift items between pages; use `since` plus a stable sort instead.
- If `X-Poll-Interval` is present, treat it as the minimum wait. Poll on a fixed schedule.
- `GET /repos/{o}/{r}/issues` supports `state=all`, `labels`, `since` (updated after), `sort=updated`. Pull requests appear in the results; skip items with a `pull_request` key (https://docs.github.com/en/rest/issues/issues).
- Relations: sub-issue and dependency changes show up as `sub_issues_summary` / `issue_dependencies_summary` on the issue. When a summary differs from the local mirror, fetch the relation lists for that issue only. Use `updated_at` as a trigger but note I did not find docs stating that relation changes bump `updated_at`; use the summaries as a second signal.
- The Events API is a poor fit: 300 events or 30 days max, and latency from 30 seconds to 6 hours (https://docs.github.com/en/rest/activity/events). Use the issues list, not events.
- Cost: one 304 per 30-60 s is free against the 5,000/hour budget. Without 304s, 1 request/30 s is 120/hour, still tiny.

### Webhooks
Source: https://docs.github.com/en/webhooks/webhook-events-and-payloads

Events that cover the board: `issues` (opened, edited, closed, reopened, labeled, unlabeled, assigned, typed, and more), `issue_comment`, `sub_issues` (`sub_issue_added/removed`, `parent_issue_added/removed`), `issue_dependencies` (`blocked_by_added/removed`, `blocking_added/removed`). All are available as repository, organization and app webhooks.

Problem: a local-only app has no public URL. Options:
- **`gh webhook forward --repo=o/r --events=issues,issue_comment,sub_issues,issue_dependencies --url=http://localhost:PORT/webhook`** (https://docs.github.com/en/webhooks/testing-and-troubleshooting-webhooks/using-the-github-cli-to-forward-webhooks-for-testing). Docs state it is "only designed for use during testing and development" and is not supported for production; one forwarder per repo at a time (`Hook already exists`). Events are lost while the process is down, so you still need a catch-up poll on startup.
- A tunnel or relay (not GitHub-provided; out of scope for primary sources) adds a hosted dependency, which defeats "local-only".

Verdict: webhooks give lower latency, but they need a catch-up poll anyway. Add `gh webhook forward` later as an optional accelerator that just triggers an immediate poll, never as the data path.

### Comparison

| Option | Latency | Complexity | Fits local-only | Risk |
|---|---|---|---|---|
| ETag poll of issues list | 30-60 s | low | yes | none material |
| `gh webhook forward` | seconds | medium | partly (dev-only per docs) | unsupported for production, single forwarder, gaps while offline |
| Tunnel/relay + webhook | seconds | high | no | extra hosted component |
| Events API poll | 30 s - 6 h | low | yes | 300 event / 30 day cap, stale |

## 3. Projects v2 as an alternative

Source: https://docs.github.com/en/issues/planning-and-tracking-with-projects/automating-your-project/using-the-api-to-manage-projects

- Item management is **GraphQL only** (`addProjectV2ItemById`, `updateProjectV2ItemFieldValue`, `deleteProjectV2Item`; list via `items(first:)`). Scopes: `project` (write) or `read:project`. Adding and updating cannot be combined in one call.
- Assignees, labels, milestone, repository cannot be set through the project mutation; use the issue mutations.
- `projects_v2_item` webhook is **organization only** and in public preview, so it does not work for a user-owned repo and may change (https://docs.github.com/en/webhooks/webhook-events-and-payloads).
- Items you cannot view come back as `REDACTED`.
- Benefit: custom fields (status, iteration) and views. Cost: a second model, more scopes, GraphQL point costs, and a preview webhook.

Recommendation: do not use Projects v2 in v1. Map board columns to labels or to the issue `status`/state, and keep card order in the local DB. Revisit only if the founder wants GitHub-side boards.

## 4. The `inbox` label for phone capture

- The GitHub mobile app can create issues; apply the `inbox` label with a template or by hand. No primary source says templates can auto-label on mobile; verify before promising it.
- Poll `GET /repos/{o}/{r}/issues?labels=inbox&state=open` (`labels` is a comma-separated list, AND semantics) with its own ETag.
- On import: create a card, then remove `inbox` and add a triage marker. Prefer `DELETE /repos/{o}/{r}/issues/{n}/labels/inbox` over `PATCH` with `labels`, because **PATCH `labels` replaces the entire set** (https://docs.github.com/en/rest/issues/issues). A full replace would silently drop labels added from the phone between read and write.
- Without push access, label, assignee, milestone and type changes are silently dropped by PATCH (same page), so check permission once at startup.

## 5. Rate limits

Source: https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api

- Primary: 5,000 requests/hour for a personal token (1,000/hour per repo for `GITHUB_TOKEN` in Actions). Live: `X-Ratelimit-Limit: 5000`.
- Secondary: at most 100 concurrent requests; 900 points/minute for REST; content creation about 80/minute and 500/hour. REST GET is 1 point, POST/PATCH/PUT/DELETE is 5 points.
- Best practice: send requests serially, wait at least 1 second between writes, honour `Retry-After`; if `x-ratelimit-remaining` is 0, wait until `x-ratelimit-reset`; otherwise wait at least 1 minute; use exponential backoff for persistent secondary limits. Continuing while limited risks a ban.
- Budget for a first full import of N cards with parents and blockers: about N reads plus relation lists. Writes (create issue, sub-issue, dependency) count toward the content-creation limit, so batch pushes at roughly 1 per second.
- Docs do not say whether 304s count toward the secondary limit; the best-practices page says they do not count against the primary limit.

## 6. Conflict rules

GitHub has no concurrency token for PATCH: the Update-issue docs list no `If-Match` and no 412 (https://docs.github.com/en/rest/issues/issues). `updated_at` is the only signal, and it is coarse (whole issue, not per field). So the app must run its own three-way compare.

Store per card a **base snapshot** (last synced values and the GitHub `updated_at`). On each pull or push, compare local vs base vs remote per field.

| Field | Rule |
|---|---|
| title | Per-field last-writer-wins; the local edit time vs GitHub `updated_at`. |
| body | Never auto-merge. If both changed, keep the remote body, save the local text as a card comment or conflict note, and show a banner. |
| state (open/closed) | GitHub wins; closing locally pushes `state` + `state_reason`; reopening on GitHub reopens the card. |
| labels | Set-union of additions; a removal wins only if the other side did not re-add since base. Use per-label POST/DELETE, never replace. |
| assignees | Same as labels. |
| parent (sub-issue) | Remote wins on pull; push uses `replace_parent` only when the local change is newer than base. |
| blocked_by | Set merge as labels; reject cycles locally before pushing (docs do not describe cycle handling). |
| order among siblings | Local only, except pushed through `sub_issues/priority` if wanted. |
| deleted issue | Local card goes to a soft-deleted state; never hard delete from a poll. Transferred issues (`transferred` event) need a re-link. |

Push protocol: before a PATCH, re-GET the issue; if `updated_at` moved past the base, run the table above and then PATCH only changed fields. A small race remains between that GET and the PATCH and cannot be closed with the documented API.

Loop prevention: tag local writes with the resulting `updated_at` from the response and ignore the next poll hit for the same value.

## 7. Open points

- Whether `updated_at` changes when only a sub-issue or dependency edge changes: not stated in the docs I read. Test with one write.
- `issue_id` semantics for `blocked_by` POST: confirm by a one-time write against a scratch issue.
- Token scope requirements for the sub-issue and dependency writes are not listed on the REST pages; a classic token with `repo` is the safe assumption.
- GraphQL `addSubIssue`/`addBlockedBy` input shapes were not verified (not needed for REST).

## Sources

- https://docs.github.com/en/rest/issues/sub-issues
- https://docs.github.com/en/rest/issues/issue-dependencies
- https://docs.github.com/en/rest/issues/issues
- https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api
- https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api
- https://docs.github.com/en/rest/activity/events
- https://docs.github.com/en/webhooks/webhook-events-and-payloads
- https://docs.github.com/en/webhooks/testing-and-troubleshooting-webhooks/using-the-github-cli-to-forward-webhooks-for-testing
- https://docs.github.com/en/issues/tracking-your-work-with-issues/using-issues/adding-sub-issues
- https://docs.github.com/en/issues/planning-and-tracking-with-projects/automating-your-project/using-the-api-to-manage-projects
- https://github.blog/changelog/2025-08-21-dependencies-on-issues/
- https://github.blog/changelog/2025-04-09-evolving-github-issues-public-preview/
