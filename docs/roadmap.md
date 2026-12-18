# Roadmap

Draft, 2026-12-16. Order, not dates. Not for publishing as it stands: `positioning.md` rules out public dates and provider names.

The goal: a person plans, Factory executes and delivers, and what it delivers can be trusted.

## Now: prove it on real work

Exit: real Tasks go from dpaperwork to a merged result on dpaperwork's own code, and nobody copies anything between the two apps.

| Item | Ref | Done when |
| --- | --- | --- |
| First real run on dpaperwork | #32 | A real ticket is merged with its proof, and a first Retro is decided |
| One real dpaperwork Project through Factory | #152, #136 | One plain Task and one Task with subtasks reach Done |
| Fix what those runs break | new issues | Each failure is filed and the blocking ones are closed |
| Record tokens per run | `reports/` | Input, output and cache figures for Worker, judge and reviewer on 10 live cards |

## Next: a stranger can install it and finish a first Card

Exit: someone who is not the founder goes from download to a proved result without help.

| Item | Ref | Done when |
| --- | --- | --- |
| Notarize the Mac app | | It opens without the Privacy and Security override |
| Say what is missing at first run | #98 | Claude Code, Git, gh and the sandbox are checked, each with its fix. #160 covered only the Project |
| Stop wasted retries | `reports/` | A flaky Check is rerun once; the same failure twice stops the Card |
| Catch gamed tests | `reports/` | Deleted tests, new skip markers and CI edits are flagged on the Card |
| Bring the public copy up to date | `positioning.md`, `site/` | The site says the app updates itself, and mentions dpaperwork only as far as #152 has proved |

## Later: wider reach

Not ordered among themselves. Pick by what early users ask for.

| Item | Ref |
| --- | --- |
| Windows | promised on the site as "coming soon" |
| Another agent provider | #81, #82 |
| Reviewer explores the running app to break a change | #119, #115 |
| Work beyond software: what Templates declare, a first-run path by what you make | #98 |
| Mac with Intel | |
| Small-team use (who may approve) | `PRODUCT.md` |

## Housekeeping

- Close or trim specs whose tickets are done: #71 (only the two spikes are open), #115 (only #119).
- Check #109 against the app: the board's own browser and `{files}` are built, so it may be closable.
- `PRODUCT.md` still says there is no application code and that GitHub is the only source of truth.

## Not planned

A hosted service, reselling model access, agents that approve or merge, Jira or Linear.
