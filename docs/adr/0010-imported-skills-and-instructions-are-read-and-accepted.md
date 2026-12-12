# Imported skills and instructions are read and accepted before they can run

Status: accepted, built in the Workflow bundle (ticket #92 of spec #83).

ADR 0002 says a Workflow is a data file a team can read and trust: its commands are shown and wait for approval, and no file can lower the safety floor. Skills and Orchestrator instructions are different. They are prose that steers an agent, so a stranger's skill can tell a Worker to do something the Workflow file never mentions, and no parser can say whether a paragraph is harmless. The safety floor still holds whatever the prose says (an agent cannot deliver, turn off the guard or skip an approval), but a skill can still waste a run, leak what the agent reads into a pull request, or push the work somewhere the team did not intend.

We decided a shared Workflow travels as one bundle (a single text file) and that nothing in it is added until a person has read and accepted it.

- Import shows every phase, command, skill (in full, with supporting files) and instruction before anything is written. Previewing writes nothing.
- Accepting the import in the app is the founder's action and the only way a shared skill or instruction enters the Project. There is no command, tool or setting that installs one without that preview, and an agent cannot reach it.
- Nothing is overwritten. A Workflow, skill or instructions file already here with other text is reported and the whole import is refused, so an import cannot change what an existing Workflow's phases are told. Identical text is not a clash.
- Imported commands stay unapproved, as before.
- A bundle holding something that looks like a credential is refused, naming the file and line and never repeating it, so a secret is not passed on by sharing.
- Once written, skills and instructions are rule files: a later change by an agent is gated like any rule file.
- A Workflow file shared the old way still imports, as a bundle with no skills.

## Considered options

- Install on import, review afterwards: a skill would be in place, and could be run by a Card, before anyone read it.
- Overwrite or merge on a name clash: the receiving team's own way of working could change without them seeing it.
- A zip or other binary bundle: cannot be read before trusting it, which is the whole point.
- Signed or trusted publishers: nothing here is a marketplace (out of scope in spec #83); reading is the check.
