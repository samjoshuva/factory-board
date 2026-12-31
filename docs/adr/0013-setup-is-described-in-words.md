# Setup is described in words

Status: accepted. It replaces the visual editor, the test Card and the schedule in ADR 0008. The rest of 0008 stands. Orchestrator instructions are no longer drafted (see ADR 0023), and a new Factory and a later change use the same path.

The point of the board is that a person says how they work and then work gets done that way. Setting it up meant learning it first: a form per phase, a project file to approve, skills to write or move over, and a test Card to find out whether it was right. We decided the person writes how they work in their own words, an agent reads the Project and drafts every file, and the person reads a plain summary and says what is wrong until it is right. The same box changes a Project already set up.

- The draft is `workflow.toml`, `factory.toml`, skills and Orchestrator instructions, nothing else. It lives on the board, and nothing is written to the Project before the person accepts it.
- Text in a Project can steer an agent, so the summary a person accepts is read from the drafted files by the board, with every command and every file in full. The agent's own note is shown as a note.
- The drafting agent only reads: a throwaway checkout of the base branch, or the folder itself without Git. The board checks the draft and gives the agent one chance to fix what it finds.
- Accepting approves the phase commands that were shown, and is refused when a file changed on disk since.
- A ready-made way of working starts without an agent and without cost.
- `workflow.toml` can still be edited as text, shared and imported.

## Removed

- The phase form. It was a second language for the same file, and the person had to think in phases, returns and step types to use it.
- Test Cards. The summary says what will happen before anything runs, and a first real Card stops where the person said. A test Card needed its own rule in every command that reaches outside the board.
- Schedules. The board runs only while the app is open, so a weekly Card came late or not at all.
- One skill per phase as a slash command (`skill`, `[agent] build_skill`), and moving one over. Phases name skills that are files in the Project.

A file that still has a removed setting is refused with the fix. A saved board that has one still loads.

## Considered options

- A questionnaire that fills in the form: cheaper than an agent run, but it asks the person to translate their work into our words, which is the part that was hard.
- Letting the agent write the files directly: fewer steps, but a Project's own text could then decide what the board runs.
- Keeping the form beside the words: two ways to make every change, and the form would still have to learn each new setting.
