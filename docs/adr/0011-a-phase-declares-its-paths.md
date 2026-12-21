# A phase declares its paths

Status: superseded by ADR 0021. Replaced the part of ADR 0008 that says a Workflow is one line of phases with no conditional branches. The rest of ADR 0008 stands.

Real work does not walk every phase in turn: a typo needs no plan, a risky change needs a security pass others do not. A phase may therefore list where a Card can go next, in order, each with an optional condition in plain words. Only the last of several may have no condition. A phase with no list leads to the next one, so a file without paths means what it did before. An approval declares where approved and changes requested lead. A checks phase's destinations apply after a pass; its failure route and retry limit are as before.

```toml
[[workflows.software.phases]]
name = "Building"
step = "agent"
paths = [
  { to = "Docs", when = "the change alters what a user reads" },
  { to = "Proving" },
]

[[workflows.software.phases]]
name = "Review"
step = "approval"
approved = "Done"
changes = "Building"
```

The Workflow lists where the Inbox leads in the same form; with none it is the first phase, and a Workflow with a base takes the base's unless it lists its own.

```toml
[workflows.software]
inbox = [
  { to = "Planning", when = "a plan is asked for" },
  { to = "Building", when = "the change is defined" },
]
```

Only a Ticket is routed: whether an Idea becomes one stays the founder's choice. A promoted Ticket follows a single unconditional destination; with a choice it stays in the Inbox for the Orchestrator, or for the founder when that is off. A Ticket sent past the plan phase has its acceptance criteria stand in for a plan, recorded as such: the file, which a person approved, says it needs none. When it lacks them, its plan is unapproved, or a checks phase would be entered with nothing built, the Card stays and the founder is asked.

ADR 0008 rejected branches because a shared file stops being something a person can read and trust. Trust now rests on rules the board checks when it reads the file, when it reads an Override of a base, and before it follows the version a Card is pinned to:

- No route, from any Inbox destination, reaches delivery without an approval after the last agent phase on it.
- When the Workflow has a checks phase and declares any path, no route reaches delivery without the checks passing after the last agent phase on it.
- Every phase is reachable and has some way to Done, and every destination exists.

`Done` written in `paths` or `inbox` finishes the Card with nothing delivered, so the first two rules do not apply to it: no delivery command runs and no pull request is opened or merged, and the Orchestrator may take it like any other path (not past a pull request already open). Naming the delivery phase goes through the delivery. `approved = "Done"` on an approval is the delivery, as the step after an approval always was.

Only a checks phase (on a failure) and an approval (on changes asked for) have a way back that nobody wrote. The reachability rules follow no other.

The founder is held to the second rule too: a Card an agent has worked on since the checks last passed cannot be moved into the approval that leads to delivery, nor delivered from any approval (by a move, a merge or a save to a folder). A person's override that passes a Proving run counts as the checks passing, unless an agent has run on the Card since that run.

Agent work counts from the moment its run starts, so a run the app loses counts too; restoring a kept version of a Card's folder counts the same way. A version a Card takes on brings its checks to the work already done: moving to a newer version whose phases, their order, their checks or their paths differ, or taking the current one again after the Inbox, means the checks have to pass again. A Proving run during which the work changed does not count as a pass. The Orchestrator does not send a pull request for unchecked work, and no run starts while one is being sent.

A Workflow that declares no path may still put an agent phase after its checks, as it could before; that work goes to the person who approves. Applying the checks rule to it would have refused files that run today.

In a Workflow that declares paths, going back means going to a phase the Card has already been in, not to one written earlier. Columns stay in file order. The diagram, which has no Card, marks a path back when every route to where it starts has been through where it ends. A Card that goes back into an agent phase by any path needs new work there before it moves on.

A Card is limited in how often it comes back to a phase. Counting every entry into a visited phase would also count going on again after a fix, and whichever phase was passed first would stop the Card. Only returns count: a move into a visited phase written no later than the one left. Every loop has one, so every loop ends.

Conditions are prose. The engine does not evaluate them; choosing among destinations is for whoever moves the Card. The Orchestrator takes the first that fits, with a reason, and asks the founder when none does; with it off, the founder picks. The board never picks: it follows only a single unconditional destination.

A phase may also carry a question for the founder, with an optional condition, asked when its work is done. It is not an approval step: it can only add a stop, so the rules above ignore it.

Considered: conditions as expressions (the board could evaluate them, but a team would have to learn a language and the work they describe is judged, not computed); a separate list of edges beside the phases (harder to read than the destinations written on the phase they leave).
