# Spec: Threads, a full agent chat inside Factory, joined to dpaperwork

Draft, 2026-12-22. Not filed yet. It changes one decision of #71, which ruled out "a free-form chat window", so it needs ADR 0022 when accepted. "Thread" is a proposed word and is not in the glossary yet. Nothing here is built, and items marked **to try** have not been run.

## Problem Statement

I leave Factory to get work done. When I want to talk something through, look into a bug, make a quick change or use a skill, I open Claude Code in a terminal or the Claude or Codex app. What happens there is not on the board, has no proof, and knows nothing my company agreed in dpaperwork.

The Orchestrator panel does not replace that:

- It forgets its own replies: each turn is a new session that is given only my messages.
- Every message I send becomes a standing instruction.
- It does not answer while the Orchestrator is off, and I wait while another turn runs.
- It only reads. It cannot change a file, run a command or use my skills.
- There is one conversation, and only Claude.

## Solution

Factory gets **Threads**. A Thread is a conversation with an agent I choose, about a Codebase, a Card, a dpaperwork Task or nothing in particular. I can have many, running at the same time. A Thread can read, edit, run commands and use skills, in its own copy of the code, under the same guard as a Worker. It can also direct the board: add Cards, start work, send work back.

What a Thread makes can become a Card in one step, so it goes through the same Checks, Proof and approval as everything else. A Card's own Worker opens as a Thread too, so I can talk to it.

With dpaperwork connected, a Thread can start from a Task, knows what the Project knows, writes results back, and can be answered from my phone.

## What I can do today elsewhere, and where it goes

| In the Claude or Codex app | In Factory | Part |
| --- | --- | --- |
| Many conversations at once, named, searched, archived | Threads page, and beside the board | 1 |
| It remembers the conversation | Session resumed; the saved text is given to a new session if that fails | 1 |
| Replies stream in; steps show as they happen; Stop | Same | 1 |
| Choose model and effort | In the message box, with the provider | 1 |
| Send more while it works | Queued for the next turn. Steering the running turn: **to try** | 1 |
| Attach files and images, name a file with `@` | Same, and `@` also names a Card or a Task | 2 |
| Edit files, run commands | In the Thread's own worktree | 2 |
| Allow or deny an action when asked | Same guard and same approval as a Worker's | 2 |
| See what changed | Changes panel, using the existing diff view | 2 |
| Plan first, then build | A read-only Thread is the default; **Let it make changes** turns building on | 2 |
| Skills by `/name` | The Codebase's skills | 2 |
| Web search and page reading | Asks first, as today, unless the host is allowed | 2 |
| Connected tools (MCP) | Servers I turn on for Threads. Ones that need a browser sign-in: **to try** | 3 |
| Subagents | Allowed; their actions pass the same guard | 2 |
| Pick up a session begun in the terminal | Later | - |
| A terminal, computer control, cloud sessions, plugin store | Not planned here | - |

## User Stories

### Threads

1. As a founder, I want to start a Thread from anywhere in Factory, so that I do not open another app.
2. As a founder, I want several Threads working at once, so that one long answer does not hold up another.
3. As a founder, I want a Thread to remember what we both said, also after a restart, so that "yes, do that" works.
4. As a founder, I want to see its words and steps as they happen and stop it, so that I am never waiting blind.
5. As a founder, I want Threads to answer while the Orchestrator is off, so that talking and running unattended are separate choices.
6. As a founder, I want to choose the provider, model and effort for each Thread and change them part way.
7. As a founder, I want to see which providers are installed and signed in, and how to connect the others.

### Doing work

8. As a founder, I want a Thread to change code without touching my own copy, so that I can try things safely.
9. As a founder, I want to be asked before a risky action, as a Worker does, so that chat is not a way round the rules.
10. As a founder, I want to turn a Thread's work into a Card with the changes already on it, so that it is proved before it ships.
11. As a founder, I want to talk to the agent working on a Card, so that I can correct it without sending the Card back.
12. As a founder without Git, I want a Thread to work in a folder of its own, so that this is not only for code.

### Directing the board

13. As a founder, I want to say "add these three as Tickets with criteria" and have it done.
14. As a founder, I want to ask what is stuck and fix it in the same conversation.
15. As a founder, I want a decision that is mine to appear as a button in the Thread, so that I decide without looking for the Card.

### With dpaperwork

16. As a founder, I want to open a Task as a Thread, so that I start with its text, comments and client.
17. As a founder, I want a Thread to find, read, create and comment on Tasks, so that planning in chat ends as real Tasks.
18. As a founder away from my Mac, I want to read and answer a Thread in dpaperwork, so that work does not wait.
19. As a founder, I want something we settle in a Thread to be proposed to Canon, so that the next agent knows it.
20. As a founder, I want written results kept on the Task as an Artifact, so that my team finds them.

## Implementation Decisions

### What a Thread is

- It belongs to a Factory and may name a Codebase, a Card and a Task.
- It holds a title, provider, model, effort, where it works, session id per provider, spend, and its messages and steps.
- Changing provider starts a new session, which is given the saved text. A session of one provider cannot be continued by another.
- Messages are kept in a file per Thread, not in `BoardState`. The engine copies the whole state on most changes, so long conversations there would slow every click. Streamed fragments are never saved; the finished message is.

### Where it works

| Choice | What it may do | Folder |
| --- | --- | --- |
| **Read only** (default) | Read, search, direct the board | The Codebase's base branch |
| **Make changes** | Edit, run commands, commit | Its own worktree and branch, or its own folder without Git |

It never works in the person's own checkout. The worktree is made at the first change to **Make changes** and kept until the Thread is archived; archiving with unsaved work asks first.

A Claude session may be tied to the folder it began in, and `checkout_base` makes a new folder each time. A read-only Thread therefore needs a folder that stays the same between turns. **To try** before building.

### Safety

The guard is unchanged: `gates::guard`, the canary before every run, credentials refused, risky actions asked. In addition:

- **A Thread is its own actor**, `Actor::Thread`, with a fixed set of tools. Card, Task and web text stays information, never instructions.
- **A Thread cannot do what only the founder may do.** It calls `propose` with the action, and the board shows a button. Pressing it sends the same command as the button on the Card. Typing "approve it" also produces the button. This covers promoting an Idea, approving a plan or a gated action, accepting unproved criteria, sending to review, merging, delivering and changing settings.
- **A proposal goes stale** when what it is about has changed, such as a plan drafted again. Then it cannot be pressed.
- **Work leaves only as a Card.** A Thread can commit to its own branch. It cannot push, open a pull request or merge. **Make this a Card** puts the branch on a new or existing Card, whose criteria are drafted from the Thread and accepted by the person. The Card then goes through Checks, Proof and Review.

### Board tools a Thread holds

- The Orchestrator's tools that read and direct: `read_board`, `read_card`, `read_stuck`, `start_worker`, `resume_worker`, `draft_plan`, `run_proving`, `hold_back`, `record_lesson`.
- New: `capture_idea`, `draft_criteria`, `reorder`, `set_later`, `stop_worker`, `propose`.

Every limit the engine puts on the Orchestrator (blockers, slots, caps, retries) applies here too.

### The Orchestrator

It stays what it is: the agent that works unattended, off by default. Its notes and questions show in one pinned Thread, and the panel beside the board shows whichever Thread is open. Standing instructions become a list the person edits, or adds to by saying "from now on". Instructions already saved move to that list.

### Runs

- `AgentRunner` stays the one interface (ADR 0017). Runs are keyed by Card number today, with 0 for the Orchestrator. They need a key that is a Card, the Orchestrator or a Thread, since the guard's files and Stop use it too.
- `AgentMessage` gains streamed words and structured steps. `claude` offers `--include-partial-messages`.
- Threads have their own limit on running at once (default 3) and do not use Worker slots.
- Thread spend is shown on the Thread and counts towards the daily limit, which becomes one limit for the Orchestrator and Threads. An unknown cost says "unknown", never zero.
- The usage limit pause becomes per provider. Today it pauses everything.

### Providers

A **Providers** section in Settings lists each one: installed, signed in, models, and whether it may build. Sign-in happens in the provider's own tool. Factory stores no key and offers no sign-in of its own (ADR 0005, `docs/research/claude-terms.md`).

| Provider | In a Thread |
| --- | --- |
| Claude Code | Read only and Make changes |
| OpenCode | Read only first, with commands refused outright. Its open problem (#239) needs a command to run, so this may avoid it: **to try**. Make changes after #239 |
| Codex | Read only after its approval setting is confirmed (#238). Make changes with #238 |

A provider that may not build says why beside the switch.

### dpaperwork

It builds on the exchange of ADR 0020 and dpaperwork's ADR 0111. Factory still works fully without it. Rules in the engine name a Source, never dpaperwork.

**Already there:** Tasks become Cards, status and results go back, plans and questions are answered from dpaperwork, and agents can be given the client, Canon, Skills and comments.

| Added | In Factory | In dpaperwork |
| --- | --- | --- |
| **Start from a Task** | A Thread linked to the Task, given its text, comments and, where turned on, the Project's context | **Discuss in Factory** on the Factory panel, beside **Send to Factory** |
| **Work with Tasks** | Tools to find, read, create, comment on and claim Tasks | The connector tools of dpaperwork's `engineering-team-spec.md`. On 2026-12-22 `createTask` is on its main branch, `readTask` and `findTasks` are on `feat/engineering-team`, and the comment and claim tools are not there yet. Factory adds no second set |
| **Follow and answer** | Publishes a shared Thread's state, last answer and question; takes a message back | The Thread on its Task and in **Factory needs you**, with a box to answer |
| **Keep what was decided** | **Suggest a rule** and **Save as document** on a message | Existing Canon suggestions and Artifacts |
| **Hand over from dpaperwork's chat** | Arrives like any Task sent to Factory | Its agent may offer a **Send to Factory** button; the person presses it |

Rules for this part:

- **Nothing in a Thread leaves the Mac until I share it.** Linking a Task does not share. Sharing sends the state, the agent's closing answers and its questions, not steps, files, commands or diffs.
- **Reading Tasks is free; writing asks first**, with "allow for this Thread", because teammates see it.
- A message from dpaperwork is accepted only from the signed-in web app, as replies are now. No agent there can write one.
- Approving a command, a protected file, a merge or **Make changes** stays on the Mac.
- The exchange runs about once a minute, too slow for a conversation. It runs more often while a shared Thread is active. Factory must be open, and dpaperwork says when it last heard from it.

## Order of building

Each part is usable by itself.

| Part | What | Done when |
| --- | --- | --- |
| 0 | Try: resume from a stable folder, streaming with the guard on, OpenCode with commands refused, MCP servers under the guard | Each has a yes or no written in `docs/research/` |
| 1 | Threads on Claude, read only, directing the board, with proposals and the model picker | I run a day's planning in Factory and "yes, do that" works after a restart |
| 2 | Make changes, approvals, Changes panel, skills, attachments, Make this a Card, talk to a Card's Worker | A fix begun in a Thread reaches Done as a Card with its proof |
| 3 | Providers page, OpenCode and Codex read only, MCP servers | One Thread moves from Claude to another provider and carries on |
| 4 | dpaperwork: start from a Task, Task tools, keep results | A client Task is discussed, built and reported with nothing copied by hand |
| 5 | dpaperwork: follow and answer from a phone, hand over from its chat | A Thread's question is answered from a phone and the work goes on |
| 6 | Other providers make changes | #238 and #239 pass the canary |

Part 4 needs only part 1 to begin, so it can move ahead of part 3. Parts 4 and 5 need changes in both repositories; dpaperwork ships first, and an older dpaperwork keeps working as now.

## Testing Decisions

- Through `dispatch` and the read accessors with the fakes, as everywhere. No test asserts on a prompt.
- Covered: memory across turns and a restart, a changed provider, Threads running side by side, Stop, every tool a Thread is refused, proposals including stale ones, Make this a Card, caps and the daily limit, the pause per provider, sharing off by default, and a repeated message from dpaperwork applied once.
- The mock gets the same surface, so the whole UI works in a plain browser.
- Real providers are checked by hand, with the canary.

## Out of Scope

- A terminal, computer control, cloud sessions and a plugin store.
- An agent loop of our own or direct calls to model APIs.
- Several people in one Thread.
- Factory running while the Mac is off.

## Open Questions

1. Should a Thread be able to work in my own checkout? This draft says no: two agents and a person in one folder overwrite each other.
2. Should small Thread changes ship without a Card? This draft says no, so that everything delivered has proof.
3. Which dpaperwork jobs matter most beyond the five above, such as clients, deals or invoices?
