# A Factory groups Codebases, and the app holds several Factories

Status: accepted, 2026-12-17. Builds on 0013 and 0014.

The app held one board for one folder. A real product is several repos (an API, a UI), and a person runs more than one kind of work (an issue tracker, SEO/AEO articles). We decided a **Factory** is one board for one scope of work, the app holds several, and each Factory groups one or more **Codebases** (the old Project: one folder, Git or not). One Workflow, one Source and one Orchestrator serve the whole Factory; each Card is built in exactly one Codebase, chosen by the planning model from the sentence each Codebase gives about what it owns, and shown on the plan the person approves. Work that needs several Codebases is split into a Spec with a Ticket per Codebase.

- Factory files (name, description, Codebases, Source, Workflows, Orchestrator instructions) live in `.factory/` in one home: a repo the person picks or has created, or a folder on this machine. Each Codebase keeps its own file (Checks, Services, Proof) and its skills, because the Worker runs in that Codebase's worktree.
- The Factory file is `.factory/factory.toml`. The Codebase file is renamed `project.toml`; a `factory.toml` at a Codebase's root is still read as a Codebase file.
- A Factory is made in a full-window flow outside the board's layout: start (from scratch, link a home that has a Factory, or import a Bundle), code host and home, name and Codebases, Workflow (Setup in words, or a Template), Source, review. The engine keeps a draft; nothing is written anywhere until Create. On an existing home repo, Create opens a pull request and the Factory works from the local files meanwhile.
- A saved single board loads as a Factory with one Codebase, without asking.
- The code keeps its `project` names; the change is in the words people see.

## Considered options

- One Codebase spanning several repos: the scope would match, but Checks, Services, Readiness and worktrees are all per folder, and every one would need a repo dimension.
- One main repo, others read-only context: cannot build a change that needs both.
- Routing by repo of the issue or by a `codebase:` label before the model: the person preferred a single rule; the model reads what each Codebase owns, and a wrong pick is caught at plan approval because a Worker writes only inside its own Codebase.
