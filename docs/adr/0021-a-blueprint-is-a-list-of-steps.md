# A Blueprint is a list of steps

Status: accepted. Replaces ADR 0011, and the parts of ADR 0002, 0007 and 0008 about step types, Workflow bases, waits and where a failure returns. The rest of those stands.

A Blueprint had six step types, keys that differed by type, declared paths with their own safety rules, a base to override, and a diagram to show the result. Reading one took knowing the engine. Almost all of it said the same thing for every team: build, check, have a person look, deliver.

A Blueprint is now the steps a team's Cards go through, in order, and one `deliver`. A step says what to do, in words. It may name skills and connected tools, the lines a second agent checks (`check`), an approval (`approve`), when a Card goes through it (`when`), when a Card ends after it with nothing delivered (`end_when`), that a person does it (`who = "you"`), and which agent and model do it (`provider`, `model`). Unknown keys are refused.

The board adds the places every Blueprint has and no file can leave out or rename: Inbox before the first step, Checks after the last step that builds when a pull request comes out, Review at the end, then delivery and Done. Because Review is always there and delivery always follows it, the rules ADR 0011 needed to keep branches safe are no longer rules about a file: no file can express a way round them.

`when` and `end_when` are prose, judged by the Orchestrator. With it off, a step is never skipped and a Card never ends early. They are the only branching there is; there are no destinations to name. A failed check goes back to the step that built the work, up to the project's retry limit.

The agent and model are chosen per step because planning, building and checking are different work. A Blueprint's `checker` names them for Checks, which is a place the board adds and so has no step to carry them. Left out, the Codebase's settings apply, and a rubric's own model still wins. A provider the board has no adapter for is refused when the file is read (ADR 0017), so a file never names an agent that would be silently replaced.

Files in the older format are refused with one message and are not converted: nobody outside the project had one when this was done. A board saved before it still opens; a Card that had started under an old file loses the version it kept and takes the current Blueprint.

Considered: keeping paths as an advanced form (two ways to say one thing, and the safety rules would have to stay); a converter (code to write and keep for no user); a Checks step written in the file (a team could then leave it out, or put it before the work).
