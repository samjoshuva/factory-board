# Experience audit: why someone would come back to Factory

2026-12-23. An audit and a proposed approach. Nothing here is built or decided.

How it was done: the browser demo was used from first visit to a first card, the interface and engine code were read, the app's own records on the founder's Mac were counted (totals only), and the public docs of other tools were read. The Mac app itself was not driven, no other tool was used by hand, and nobody else was watched using Factory.

## The finding

Factory is built to be correct. It is not built to be returned to. It tells you what you owe it (six kinds of waiting work) and almost never what it did for you.

The clearest evidence is our own use:

| Agent runs started in Factory | Dec 10 | 11 | 14 | 15 | 16 | 17 to 21 | 22 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Runs | 14 | 17 | 20 | 20 | 24 | 0 | 3 |

From Dec 17 to 23 this repo took 105 commits, not counting merges. The boards in the app's data folder show one card worked on in that time. Factory is being built outside Factory. Until its own maker prefers it, more features will not make a stranger prefer it. (Boards cleared before a backup was taken could hide some runs.)

## What to learn first: how a tool becomes a habit

The usual model is Nir Eyal's Hook: a trigger, an easy action, a reward that varies, and an investment that makes next time better ([summary](https://amplitude.com/blog/the-hook-model)). Put against Factory:

| Part | In a tool people love | In Factory today |
| --- | --- | --- |
| **Trigger** | "Your thing is ready" | Notifies only when a card needs you, fails, or the usage limit is reached. Never when work is finished |
| **Action** | One small step, at once | Adding work is excellent: one box, Enter. Setup before it and approvals after it are not |
| **Reward** | Seeing the result, and it is often better than expected | A finished card leaves the home page. The merge message says "It is Done" |
| **Investment** | It learns you, so leaving costs something | Skills, Lessons and Retro exist, but sit under More and do not show that they helped |

Three more ideas matter here:

- **Time to first value.** People judge a tool on the first result, not on the setup.
- **Fluid is mostly waiting.** An agent run takes minutes however fast the interface is. Fluid means you always know what is happening, never press the same intention twice, and can leave safely.
- **Trust is the habit.** People hand over a second task because the first came back right.

### On "addicted"

Aim for a habit, not an addiction. Streaks, points and nagging would work against a tool whose promise is that you can walk away, and its buyers are founders guarding their time. The feeling to aim for is opening it with coffee to see what got done. The test: would the person thank us for this notification?

## What was found

### Breaks in the flow

| # | What happens | Where | Real app or demo |
| --- | --- | --- | --- |
| 1 | You press Enter to start work and approve its plan. It then stops in Ready and wants **Start** again. With the Orchestrator off, which is the default, nothing builds until you notice | `approvePlan` in `src/lib/actions.ts`; `take_ready_jobs` in `crates/engine/src/job.rs` | Both |
| 2 | After the build, the demo card stops in Checks for good while the home page says "All clear. Nothing needs you." The website publishes this demo, so it is many people's first impression | `startRun` in `src/lib/mock/backend.ts` | Demo. The real engine goes on to Checks by itself |
| 3 | The home page leaves out any idle card in Build or Checks, so a real stall would be invisible too. On Dec 15 the founder's board had four cards idle in Checks | `morning_review` in `crates/engine/src/engine.rs` | Both |
| 4 | Nothing handles closing the window, so closing it should quit the app and end running agents; their cards come back as Failed. The records show at least 12 runs lost to a quit or crash. Read from code, not tried | `src-tauri/src/lib.rs`, `recovery.rs` | Real app |

### First visit

- After choosing a folder it took five more screens and five presses to create the Factory. Every default was accepted. They could have been one screen.
- Those screens teach Home, Codebase, Blueprint, Source and Bundle before the person has seen anything work.
- The reward for finishing is an empty page: "Nothing on the board yet." It does not suggest a task, though the folder has just been read.
- Before all that come an operating system warning and a separate Claude Code install and sign-in.

### While it works

- A running card on the home page is a title and an age. What the agent is doing is behind another panel.
- One press of Enter raised three stacked messages.
- Board columns read "Working, agent" even when every card in them is idle.

### When you come back

- The page is called Morning review but has no list of what was finished. Its sections are Needs you, Failed, Inbox ideas, Ready, In review and Running. With nothing waiting, it is six lines beginning "Nothing" or "No".
- Requests are led by process ("Checks passed. 2 criteria are not proved"), not by the result.
- The strongest thing we have, before and after proof, needs a card opened to be seen.
- The figures page leads with money spent.

### Trust

On the main board, 31 Checks runs failed and 12 passed. (An earlier version of this page said 36 failed; five of those were notes that a card had stopped, not runs.) Some failures are the product doing its job. `one-path.md` breaks them down. But no interface makes someone love a tool whose work usually comes back failed, so this number matters as much as anything above.

### What is already good

Capture in one box, keyboard control, plain writing, a calm look, and real proof. Keep them. The look is not the problem.

## What others do

From their public docs only.

| | Start | Tells you it is finished | Away from the desk | Reason to return |
| --- | --- | --- | --- | --- |
| [Claude Code desktop](https://code.claude.com/docs/en/desktop) | Sign in, type a task | Yes, when you are not looking at that session | Phone and cloud sessions | Cloud work goes on with the app closed |
| [Codex app](https://learn.chatgpt.com/docs/app) | Sign in, choose a folder, send a message | [Yes, with a choice of when](https://learn.chatgpt.com/codex/notifications) | Phone app | [Scheduled work arrives in an inbox](https://learn.chatgpt.com/docs/automations?surface=app) |
| [Factory.ai](https://docs.factory.com/factory-app/quickstart.md) | Sign in, folder, model, prompt | Not stated | [Phone and tablet](https://factory.com/news/factory-desktop) | Work on a schedule or an event |
| [Warp Factories](https://docs.warp.dev/factories/quickstart/) | Team, code host, repos, name, workflow | Live progress in Slack; [Waiting on you](https://docs.warp.dev/factories/how-factories-work/) on Home | Through Slack or Linear | [Schedules and events](https://docs.warp.dev/factories/automations/) |
| **Ours** | Folder and five screens | No | Only through dpaperwork | The Orchestrator, off by default |

Two lessons. The easy ones put the first task before the setup. All four bring work to you without being asked: a finished notice, a schedule or an event. Warp's setup is about as long as ours, so being a "factory" does not excuse it or doom it.

What none of these pages claims is our opening: each result judged against what you asked for, with evidence. Our reward should be that proof, not another chat.

## The approach

The founder has since narrowed this: get the work done and delete code, with no features added. `one-path.md` is that plan. Steps 1 and 2 below fit it. Steps 4 and 5 add things and are set aside.

Design one loop and make it excellent before adding anything:

> Say it. Leave. Get told it is done. See the proof. Accept it. Give it the next one.

In this order, because each step depends on the one before:

| Step | What changes for the person | Done when |
| --- | --- | --- |
| **1. Never press twice, never lose work** | Approving a plan starts the build. No card can stall unseen. Closing the window keeps work going. The demo reaches Done | One card goes from Enter to a proved result with only the plan approval and the final accept |
| **2. Bring the result** | A "finished" notice. The home page opens with **Since you were last here**: each result in one sentence, its before and after, and Accept. Running cards show their latest step | You can review a night's work without opening a card |
| **3. First result before setup** | Choose a folder, see three small tasks found in it, pick one. The rest of setup uses defaults and is offered after the first result | Someone new gets a proved result in 10 minutes after install, without help |
| **4. Bring work without asking** | Repeating work on a schedule, starting with one useful job such as a weekly check for broken links or outdated packages | The home page has something worth reading on a day you added nothing |
| **5. Show that it learns** | After a correction, offer to remember it. Later say "Used your rule about button wording" | A person can name something Factory knows about how they work |

Step 1 is small. Step 2 matters most. Work on the Checks failure rate runs beside all five.

What this means for current plans:

- **Threads** (`docs/specs/threads.md`) answers a real need, since we leave Factory to talk to an agent. Build it after step 2: without a reason to return, it competes head on with the Claude and Codex apps at what they do best.
- **More agents, remote places and benchmarks** (M3 to M5) wait. They widen a loop that does not hold yet.
- **M1's numbers** stay, with the ones below beside them.

## How to know it works

Factory hosts nothing and collects nothing, so this is learned by watching and asking.

| Question | Measure | Target to start with |
| --- | --- | --- |
| Do we want it ourselves? | Days a week the founder ships through Factory | 4 of 5 |
| Is the first visit good? | Minutes from opening the app to a first proved result | 10 |
| Do people return? | Of five people, how many hand over work in week two unprompted | 3 |
| Does it stay out of the way? | Presses per delivered card | 2: approve the plan, accept the result |

The targets are judgement, not benchmarks.

**A rule for new work.** Before building, write one line for each: what brings the person here, what they do, what they get, and what makes next time better. If the "what they get" line is empty, it waits.

**Before step 3**, watch three people who have never seen Factory install it and try a first task. Say nothing. Where they stop is worth more than this document.
