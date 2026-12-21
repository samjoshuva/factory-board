# Factory

A desktop board where a founder captures work, approves a plan, and lets agents build, prove and ship it in isolated worktrees. This glossary fixes the words the board uses.

## Language

**Factory**:
A board set up for one scope of work, named after it: an issue tracker factory, an SEO/AEO factory. It has its own name, description, Blueprints and Source, and groups the Codebases that scope covers, for example one for the API and one for the UI. Its files live in one home: a repo or a folder on this machine. One person can have several Factories and works in one at a time.
_Avoid_: Workspace, organisation (as a container of boards)

**Card**:
One piece of work on the board, from a Source or captured on the board. Where a Source owns a fact about it, the Card shows that fact and keeps no copy of its own.
_Avoid_: Task, item

**Idea**:
A card captured as a thought, before it has acceptance criteria. Becomes a Ticket when promoted, when the founder says Start, or when the Orchestrator starts it because its issue or Task carries the Factory's ready label (`ready-for-agent` unless changed) and the Factory allows that.
_Avoid_: Inbox item

**Done check**:
The proof of work nothing else proves. When an agent finishes a phase that says when it is done, in a Blueprint with no checks phase, a fresh read-only agent looks at the work. Done moves the Card on; not done sends the same session back with what is missing, up to the retry limit; something only the founder can supply is asked as a question, and the answer starts the work again. It approves nothing.
_Avoid_: validation, QA step

**Ticket**:
A card with numbered acceptance criteria, small enough for one agent run.
_Avoid_: Story, task

**Review card**:
The card for one pull request. Lists the tickets the pull request carries; they ship together when it merges.
_Avoid_: PR card

**Spec**:
A parent issue whose child issues are Tickets. Shown as a progress rollup, not as a card in a column.
_Avoid_: Epic, project

**Spec run**:
Building a Spec's Tickets as one piece of work, in the order their blockers give, each on the ones before it, ending in one review and one pull request. Each Ticket is a Card of its own.

**Landed**:
A Ticket of a Spec run that finished its working phases and was merged into the Spec's shared branch. It frees the Tickets it blocked; nothing has reached the base branch.
_Avoid_: Batch, sprint

**Blueprint**:
The shareable description of how a Card gets from captured to shipped: which phases it passes through, what runs in each and where the founder is asked.
The file is `.factory/blueprint.toml`. It was called a Workflow: `workflow.toml` and `[workflows.*]` in an existing project are still read.
_Avoid_: Workflow, pipeline, process, flow

**Path**:
A declared way from one phase of a Blueprint to another, or to Done, with an optional condition in plain words. A Card with several takes the first that fits. A phase that declares none has one, to the next phase. The Inbox has them too: they say where a Card enters, and with none declared that is the first phase.
_Avoid_: Transition, edge, branch, Gate (a founder-only move)

**Question**:
Something the founder is asked on a Card, which stays where it is until they answer. A phase may carry one in the Blueprint, with an optional condition in plain words; the Orchestrator may ask its own. It only ever adds a stop: an answer is never an approval.
_Avoid_: Gate, prompt

**Codebase**:
One folder a Factory works in, with a sentence saying what it owns ("the React app, screens and styles"). It may or may not be a Git repository. A Factory has one or more; each Card is built in exactly one, chosen by reading what each Codebase owns. Work that needs several is split into a Spec with a Ticket per Codebase.
_Avoid_: Project (people say it for the whole product, which is the Factory), repo (when Git is not meant)

**Setup**:
How a Factory comes to work the way its person does: they say it in their own words, an agent reads every Codebase and drafts the Blueprint, each Codebase's file and skills, and nothing is written until they accept. The app calls the result "How you work". Saying what to change later is the same Setup.
_Avoid_: Onboarding, configuration, wizard

**Template**:
A ready-made way of working someone starts from and changes.
Shipped: Software, and SEO article (a brief to a saved article).
_Avoid_: Preset, boilerplate

**Step type**:
One of the kinds of work a Blueprint's phases are built from: agent run, checks and proof, approval, deliver, a person's task or a wait.
_Avoid_: Node, action

**Skill**:
A folder in a Codebase with a SKILL.md, in the format Claude Code uses: a name, a description and the instructions that say how one kind of work is done. Kept in the Codebase (`.claude/skills`), with or without Git, so what an agent is told is a file anyone can read. A skill only says how to work; it never grants permission. A skill installed on the machine can be copied into a Codebase; the copy never replaces a Codebase skill of the same name and is not kept in step with the original.
_Avoid_: Prompt, plugin, slash command

**Bundle**:
One text file that shares a Blueprint whole, or a whole Factory: the Blueprint file, the skills its phases name with their supporting files, and its Orchestrator instructions, and for a Factory also its name, description, Codebases and Source. Importing it shows every phase, command, skill and instruction first and adds nothing until the founder accepts. A skill or instruction already in the Factory or a Codebase is never replaced. A Blueprint file shared on its own still imports.

**Source**:
A system Cards come from and report back to, such as GitHub issues or dpaperwork. Separate from the code host, which holds branches and pull requests; a Factory can have either without the other.

**Exchange**:
The pass with a Source that can show a Card to its owner and take their replies. The Source shows each Card's state, the one **Ask** it has for the person, and what was proved; a **Reply** made there is applied like a press on the board.

**Ask**:
The one thing a Card needs from the person, such as a plan to approve or a question to answer.

**Reply**:
What the person did in the Source: answered an Ask, sent an item to the board, or asked for changes.
_Avoid_: Integration, tracker

**Sign in with dpaperwork**:
How Factory is connected to dpaperwork: it shows a short code, the person lets it in on dpaperwork's own page and picks the workspace, and the token goes to the keychain without being copied. The same token is listed, and revoked, in dpaperwork under Settings, MCP.

**Deliver**:
Work leaving the board after a person approves it: a merged pull request, files saved to a folder, a sent report, a published page. Never done by an agent. A person does it, except where a project turns on merging by rule: then the board itself merges what is fully proved.
_Avoid_: Ship (a delivered Card ends in Done), deploy

**Later**:
The status of a Card its owner has decided not to work on yet. Nothing starts it, and what it blocks waits.
_Avoid_: Backlog, snoozed

**Phase**:
One step of a Blueprint, and the column a card in it sits in. The Blueprint names them, and their number and order are its own; only Inbox and Done are fixed on every board. Its Step type decides who moves the card on. A card waiting to start an agent phase sits inside that phase; there is no separate Ready column.
_Avoid_: Stage, lane

**Goal**:
What an agent phase is for. It is given to the Worker with the card and the Orchestrator judges the result against it. It replaces the phase's older prompt, which is still read and shown as the goal.
_Avoid_: Prompt, instructions

**Done when**:
How to tell an agent phase is done, in the phase's own words. The Worker is told it and the Orchestrator judges the result against it, naming what fell short when sending work back. It is never a Check: it passes nothing and changes no approval.
_Avoid_: Check, acceptance criteria

**Status**:
A card's condition inside its phase: idle, running, needs you, failed, blocked or later. Separate from the phase.
_Avoid_: State

**Gate**:
A move between phases that only the founder can approve.
_Avoid_: Checkpoint, approval step

**Check**:
A named command a Codebase declares as part of done. It passes or fails, and its result is stored on the Review card.
_Avoid_: Test, gate

**Service**:
Something a Codebase needs running on this machine before its commands can work, such as a database. The Codebase's file says how to tell it is up and how to start it. The board starts what is down before a build and before Proving, shares it between Cards and leaves it running. One that will not start is the machine's problem, never the work's.
_Avoid_: Dependency, container

**Proof kind**:
The type of evidence a ticket needs: UI, performance, behaviour or data, or none.
_Avoid_: Proof type

**Proof**:
The before-and-after screenshots or metrics that show what a ticket changed.
_Avoid_: Evidence, results

**Criteria judge**:
A fresh read-only agent session that runs after a checks phase's Checks and Proof pass (when the phase sets `judge_criteria`). It reads each acceptance criterion with the evidence Proof claimed for it and answers `shows`, `does_not_show` or `cannot_tell`. It never saw the build and can only withhold "proved".
_Avoid_: Verifier, grader

**Reviewer**:
A fresh read-only agent session that audits the diff and tests. It runs when a checks phase sets `review` (the shipped software Blueprint does), after that phase's Checks, Proof and Criteria judge pass. It reads the diff against the Card's title, text and approved plan, audits the changed test files and the end-to-end suite result the board got fresh, and answers `pass` or `fail` with findings, each saying where, what was tried and what happened. It only reads: its worktree and what this Proving run stored. It does not run or probe the change (an explore run is not built yet). A pass means nothing found, not proved. It never saw the build, and it cannot approve, merge or deliver. The judge settles criteria; the Reviewer looks for what is wrong. A person may override a failed review with a note; the next Proving run reviews afresh. It is not the Review phase, where a person approves.
_Avoid_: Verifier, grader, auditor, second judge

**Board browser**:
The headless Chrome for Testing the board downloads once into its own data folder and uses to take UI proof screenshots when a recipe names `serve` and `ready_url` instead of a `capture` command. It opens only localhost pages. Settings shows whether it is installed.
_Avoid_: Playwright, capture script

**Canary**:
A harmless test action put through the guard before every run. It must be denied, or the run does not start.
_Avoid_: Smoke test

**Approval**:
The founder's decision on an action the guard stopped: approve once, approve for this card, or deny with a note.
_Avoid_: Permission, always-approve

**Retro**:
The card for a look back at the board's own records. It holds a short report with numbers and at most five proposals. It can change or add a skill and attach it to a phase, and may propose changes to its own instructions, never to the judge's or the reviewer's. It judges whether an earlier change made things better: keep, revert or not enough data, by a measure the board chooses.
_Avoid_: Review, post-mortem

**Proposal**:
One change a Retro suggests. It names exactly one target (a rules-file entry, a Factory or Codebase setting, a Check, a skill, the Retro's own instructions or a follow-up Idea) and links its evidence. The founder approves or rejects it on its own.
_Avoid_: Suggestion, recommendation

**Screen**:
An automatic test a new or changed skill or Lesson must pass before it can take effect: that it is well formed, holds no secret, grants no permission, weakens no safety rule and was not rejected before. It approves nothing.
_Avoid_: gate (a founder-only move), Check (a Codebase's command), eval

**Lesson**:
Something learned on a Card that later Workers should know. It takes effect once it passes the Screens, without the founder's approval; the founder can see and delete it, and a Retro removes one that does not help.
_Avoid_: memory

**Repeat mistake**:
The same mistake happening again after it has been seen. Fewer of them is what a Retro's changes are meant to achieve.
_Avoid_: mistake caught, reward

**Orchestrator instructions**:
A file per Blueprint in the Factory's home saying how to run that kind of work: what to do first, when to rework, when to ask the founder. The Orchestrator is given the instructions of each Card's Blueprint, kept with the Card's version like its skills. They guide; they never grant permission.

**Orchestrator**:
A Factory's agent that directs the board through the board's own tools. It reads Cards and decides what should happen next; it never does the work, and never approves, merges or Delivers. Off by default. It drafts plans for Tickets that have none, starts a Worker on a waiting Card with an approved plan, runs Proving and sends failures back, routes a Ticket from the Inbox and moves a Card on along one of its declared Paths, never through a gate, with its reason on the Card, judges whether the condition on a phase's Question holds, and opens or updates the draft pull request only where the Factory lets it. It never promotes an Idea, except one labelled `ready-for-agent` with acceptance criteria where the Factory lets it build those as written, and never completes a person's task or a wait. The Factory's switch for it is off by default.
_Avoid_: Manager, lead agent, supervisor

**Worker**:
The agent session that does one Card's work, in that Card's own worktree or folder.
_Avoid_: Subagent, child agent

**Job**:
One piece of long work the board does without a person: a build, a done check, proving, a plan, a retro, a Setup draft or an Orchestrator turn. The board decides which Job follows a finished one, and a Job that cannot start or be recorded stops its Card at Needs you with the reason on the Card.
_Avoid_: Task (a person's, or dpaperwork's), run (a build's record)

**Readiness**:
Whether a Codebase can build and prove a Card today, found by trying it on the base branch with no Card and no agent. The app says "Try the Codebase", never "readiness check": a Check keeps its own meaning.
_Avoid_: Doctor, health check, preflight

**Brief**:
What the Orchestrator writes for a Worker when it starts it: the goal, the approved plan, the criteria and what was learned from other Cards.
_Avoid_: Prompt, instructions

**Autopilot**:
The old name for the Orchestrator's switch. Autopilot walked a fixed list of steps and is gone; say Orchestrator.
_Avoid_: Auto mode, automation
