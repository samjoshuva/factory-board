# Roadmap

The one plan. Drafted 2026-12-16 and 2026-12-17 with the founder, updated 2026-12-31, when every open issue was closed and the plan was trimmed to match. Order, not dates. It is a plan, not a promise: nothing here may be claimed publicly until it is built, and it is not for publishing as it stands (`positioning.md` rules out public dates and provider names). Words for the app are fixed in `GLOSSARY.md`. "Place" (where an agent and its commands run) is a proposed word and is not in the glossary yet.

The goal: a person plans, Factory executes and delivers, and what it delivers can be trusted.

Factory is not only for software. It is a general factory that a person shapes to their own work: their steps, their skills, what counts as proof, and where the result goes. Software is the first kind of work it is proved on, not the limit. Nothing new may assume code, Git or a pull request unless it belongs to a software Template, and the safety rules hold for every kind of work.

The ambition is 100x better, judged from the side of the person using it. Every change starts from what that person sees, waits for or has to do, and an item that improves none of those goes below one that does.

Two numbers say whether we are getting there:

| Number | What it counts | Goal | Today |
| --- | --- | --- | --- |
| Stops per delivered Card | Times a Card waits for the person after the plan is approved, leaving out the merge | Towards 0 | No baseline. The app counts stops (#200), but its total includes plan approval and the merge, so read it by kind |
| Cards that reach Review without help | Share of started Cards that get from plan approval to Review with no stop on the way | Towards 100% | No baseline. The app does not show it yet |

Both count for every kind of work; where there is no merge, leave out the person's final approval instead. The first 10 real delivered Cards after 2026-12-20 set the baseline. Fewer stops never come from weaker checks: failed proofs and failures after merge must not rise.

## Where things stand

The latest release, 0.1.0-beta.15, runs on Macs with Apple silicon, Windows 11 and Ubuntu 24.04, with Claude Code as the only agent. Since then the app was made about 15% smaller: one way to set a Factory up, a smaller Orchestrator, one reviewer, proof per acceptance criterion, and a Retro that proposes one exact change. That version has not yet taken a real Card to a merge.

## Decisions taken

- Wrap an existing harness for other models. Do not write an agent loop or a harness of our own. Skills carry how each step is done (confirmed by the founder, 2026-12-17).
- One direct adapter per agent, not ACP ([ADR 0017](adr/0017-one-direct-adapter-per-agent.md)).
- An optional remote Place is acceptable, using the person's own account with the provider. It must stay optional: nothing may require a hosted service.
- E2B first, Daytona second.
- Safety rules stay fixed for every provider and Place: agents never approve or merge, never see a token, never act on instructions found in work text. An agent that cannot block a tool call before it runs may not build. It may be read-only for judging and review, or it is refused.

## Now: prove it on real work

| Item | Done when |
| --- | --- |
| One real Card on the trimmed version | It goes from capture to a merged pull request in the desktop app. Nothing is released before that |
| Fix what that run breaks | Each failure is filed and the blocking ones are closed |
| A baseline for both goal numbers | The figures are read on 10 real delivered Cards |

## Next

| Item | Done when |
| --- | --- |
| Show the share of Cards that reach Review without help, and stops without plan approval and merge | Both goal numbers can be read in the app |
| Stop wasted retries (`reports/`) | A flaky Check is rerun once. The same failure twice already stops the Card |
| Record tokens per run (`reports/`) | Input, output and cache figures for Worker and reviewer on 10 real Cards |

## Later

No ticket is filed for any of these, and they are not in order. Pick by what early users ask for. The W, WF and M labels are the ones `research/open-factory-adaptation.md` uses; read it before planning any of them.

- **Proof for any work (M1a).** A Template or Codebase declares its own proof kinds: a name, the evidence to keep, and who settles it (a command, a judge or a person). Done when one real piece of work that is not code reaches Done with a kind its person declared.
- **Run anywhere (M4, W3).** An agent and its commands run on E2B, then Daytona, on the person's own account: a clone in, a git bundle out, secrets left behind. Start with a live E2B spike. The research is in `research/remote-places.md`. Whether unattended runs need the app open is undecided.
- **Measure and improve (M5).** Replay one Card on another model and compare result, time and cost (W6); score a sample of finished Cards (W5); replay a Retro's proposal before it is accepted (W8); continue one session across steps (WF3); choose the model by how hard the work is (W16), only once W6 shows a cheaper one holds.
- **On demand (M6).** Answer-only work (W13), the founder's own Claude Code reaching the board to read and add (W17), reviewing an outside pull request (W18), step outputs (W10), more approval outcomes (WF2), choosing a Blueprint in words (WF4).
- **More kinds of work.** More Templates, making one from a Blueprint in use, and delivery to a CMS, email or a drive.
- **Smaller ones.** Mac with Intel, another Source (Linear, Jira) through the existing adapter, small-team use (`PRODUCT.md`).

## Dropped

Closed as not planned on 2026-12-31. The issues can still be read; reopen one to put it back on the plan.

| Item | Issue |
| --- | --- |
| Other agents: Codex, OpenCode, Pi, Grok as Orchestrator | #238, #239, #243, #82 |
| One harness setting, and an agent per step through it | #211, #212 |
| Sign and notarize the Mac app | #227 |
| Offer newer shipped skills beside a Codebase's copy, and merge them | #209, #210 |
| The Retro changes its own instructions | #251 |
| Check for existing work before a plan | #201 |
| Work across Codebases becomes a Spec | #220 |
| Templates say what they need and what done looks like, and a first-run path beyond software | #98, #192, #193 |
| The reviewer explores the running app | #119 |
| The dpaperwork Project run and spec, and the first real run there | #32, #136, #152 |

## Never planned

A hosted service, reselling model access, agents that approve or merge.

Not adopted from Open Factory: hosted shared components, cron and webhook triggers, answering gates in chat, an advisory-only reviewer, a hosted control plane, team and cloud-role features. Reasons are in `research/open-factory-adaptation.md`.
