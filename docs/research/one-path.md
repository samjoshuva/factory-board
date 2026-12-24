# One path: getting the work done with less code

2026-12-23. A proposal, not a decision. It follows `experience-audit.md` and covers every feature. Nobody loses something they can do today; the code that does the same thing two or three ways goes.

Figures come from the main board on the founder's Mac, Dec 10 to 16: one person, mostly one project. Good enough to choose a direction, not to prove one.

## What Factory is

Four things a person does, and nothing else:

> **Say it. Agree the plan. Get it built and checked. Accept it.**

Every feature should be a part of that path or stay out of its way. Today the path has side roads, and each one is code, a state to get stuck in, and a thing to learn.

## What the record says

**Building was the small part of the cost.** About $77 was spent on agents:

| Building | Judging and reviewing | Directing (the Orchestrator's own turns) | Planning |
| --- | --- | --- | --- |
| $23 | $33 | $16 | $5 |

Judging and reviewing were made much cheaper on Dec 15, and cost $0.51 on Dec 16. The cost is mostly fixed. The rest below is not.

**Checks sent work back more than they passed it.** 12 passes, 31 failures:

| Why it failed | Times |
| --- | --- |
| The reviewer found problems. In 13 of the 20 the first problem named was about a test, not the product | 20 |
| The criteria judge could not see the proof in the evidence | 3 |
| The reviewer had used up its number of looks, so the run failed by rule | 3 |
| The reviewer's answer could not be read | 2 |
| Lint | 2 |
| There was nothing to deliver | 1 |

Some of those findings were right and worth having. But five of the 31 were Factory tripping over itself.

**The person then overruled it.** Seven times the founder sent work on with criteria marked unproved, six of them with four or more. A proof that is usually waved through is a stop, not a proof.

**The Orchestrator mostly did what a rule can do.** Of 62 recorded decisions, 41 were "start the next card" or "run the Checks". 14 sent work back, mostly repeating what the Checks had just said. About three needed judgement. The board also refused 40 of its calls, and 25 of those asked for something the board already knew was impossible: no free slot, or a project not ready.

## Feature by feature

| Feature | Its one job | Said or done how many ways today | Make it one |
| --- | --- | --- | --- |
| **Handing over work** | Say it once | One box. Good | Leave it |
| **Orchestration** | Keep work moving | Three: by hand, by the agent, or by rules (`routine_by_rules`, off by default) | Rules always move the work. The agent is for talking and for judgement |
| **Checking** | Is it right? | Four agents that each read the work: done check, checklist, criteria judge, reviewer. Up to three look at one card in Checks | One checker, one answer |
| **Accepting** | Yes or no | With GitHub and the Orchestrator off: Send to review, Open draft pull request, Merge, confirm | One **Accept** |
| **Looking** | What happened, what needs me | Morning review, Board, Specs and Run activity each list the same cards their own way | Home answers it. Board is the same cards as columns |
| **Setting up** | Point at a folder | Two flows: a new Factory (`factories/`) and a setup in words (`setup/`), plus a getting started list and a readiness panel | One flow with defaults. Changing it later is the same screen |

## The three that matter

### 1. One mover

**What it feels like.** Work moves whether or not the Orchestrator is on. There is no mode to understand. The switch stops meaning "does anything happen" and means "may it start work I have not started". You talk to the Orchestrator when you want something, and it speaks when it needs you.

**The rule.** If a fact on the board settles the next step, the board takes it. An agent is woken only for:

- a choice between paths
- a Worker's question
- a failure that came back twice for the same reason
- something you said

**What goes.** The setting `routine_by_rules`, and every branch on it. The wake-ups that tell an agent to do what a rule can: `tell_ready`, `tell_idle`, `tell_unproved`. The tool `run_proving`. The memory that exists only so the agent is not told twice: `ready_told`, `unproved_told`, `idle_told`, `nudged`. The separate rule for who proves a Worker's build (`directed_by_orchestrator`). The client's own copy of what starts next (`goOn`).

**What it costs.** The agent reviewed a build before Checks and once sent back work the Worker itself had called unfinished. The checker has to catch that instead.

### 2. One checker

**What it feels like.** One answer on a card: "Does what you asked", or "Not yet, because...". Not five panels to add up.

**The rule.** The project's own commands run first. Then one fresh, read-only agent gets the request, the change and the evidence, and answers once. Work goes back only when the result is wrong or a criterion is not met. A weak test is a note you can read, not another round. When it cannot tell, it says what it looked at and you decide; it does not start a rebuild. If its own answer is broken, it is asked again and the card is not blamed.

**What goes.** Three of the four agents, with their prompts, answer formats, parsers, retry and usage-limit handling: `done_check.rs`, `checklist.rs`, `judge.rs` and `review.rs` are 1,379 lines. The cap on looks (`max_reviews`) and the stops it causes.

**What it costs.** Two independent looks catch things one misses. Try it on ten past cards first and compare. If it misses real faults, keep two looks but one answer. Letting weak tests through as notes is a real loosening, so failures after merge must be watched.

### 3. One accept

**What it feels like.** You see the result and its proof. You press Accept. It is delivered.

**The rule.** When Checks pass, the card is ready for you, with nothing to "send". Accept does whatever this project calls delivery: open and merge the pull request, merge on this computer, or save to the folder. If GitHub refuses, the card says why and waits. "Request changes" stays beside it.

**What goes.** The step between Checks and Review, the two extra presses and their buttons on two screens, and the special case that already does this for cards without GitHub (`send_proved_local_card`).

**What does not change.** Nothing leaves the computer before you press it. Agents still never approve or merge. A team that wants the pull request opened for others to read can still have that.

## Then

- **Looking.** Home becomes two lists: finished since you were here, and needs you. It replaces the six sections instead of joining them.
- **Setting up.** Merge the two flows after the three above, since it is the largest (about 7,800 lines) and touches every new user.

## Code that has not earned its place

These have never been used on the boards counted. The question is only whether to keep paying for them.

| What | Lines, without tests | Used |
| --- | --- | --- |
| Retro and lessons | 1,900 | No retro and no lesson, ever. Six open tickets (#246 to #251) would make it bigger |
| More than one Blueprint on a board | Part of 7,300 | One Blueprint, on every board |
| Specs that run by themselves | 1,200 | Three Specs |

**Suggestion:** build none of the Retro tickets. Decide on deleting it after the three changes above, when there is enough finished work for a retro to read.

The guard (`gates.rs`) shows no use either. It stays: it is there for the day it is needed.

## Order

1. **One mover.** The smallest, and it stops cards standing still.
2. **One accept.** The change a person feels most.
3. **One checker.** The largest effect on work getting done, and the one that needs a trial first.

Each is finished when the old way is gone, not when the new one works beside it. Each should leave the code smaller, tests included. An amount is not promised here, because it has not been tried.

**One number to watch:** of the cards you start, how many reach you done, needing only the plan and the accept.

## Decisions this would change

ADR 0019 (a project may let the board merge) relies on a separate reviewer clearing the work, so it has to be rewritten with 3, and its merge rules kept as strict. ADR 0015 (a Spec runs as its own cards) needs a look before 2. ADR 0018 (the Retro improves itself) is accepted and not built; it would be put on hold.
