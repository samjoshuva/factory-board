# 0023. The Orchestrator is one ongoing agent, and the board makes the routine moves

Status: accepted, 2026-12-23. Since then its own notes, holding a Card back, the instructions per Blueprint, and the buttons to wake it and to list what is stuck were removed: the chat and "from now on" cover them.

There were two movers. With the Orchestrator's switch on, a paid turn started Cards, ran the Checks and sent failures back; with it off, a person did, or a setting (`routine_by_rules`) had the board do it. Every feature had to work three ways, and a Card could stand still because the mover it waited for was off.

We decided that the board always makes the routine moves by rule, and that the Orchestrator has no switch. It is one agent that stays with the project and is woken only for judgement: a choice of paths, a Worker's question or failed run, a comment, or the founder's words. We took the pattern from LangChain's "Patterns for building persistent agents":

| Pattern | Here |
| --- | --- |
| Goals that outlast a session | Cards |
| Other agents do the work | Workers |
| Quiet unless something matters | Woken for judgement only |
| A heartbeat | The board's own minute clock, which costs nothing |
| Memory it tidies itself | One page of notes it rewrites (`keep_notes`), at most 4,000 characters |
| Scheduled playbooks | Left out |

Each turn is still a fresh session, given the notes, the standing instructions and the last messages. The board is the record, so a restart or a change of model loses nothing.

## Consequences

- Sending a pull request is a rule too, so the Orchestrator lost those tools, and the one that ran the Checks.
- With no switch to hold it, spending is held by a daily limit, $5 unless changed. At the limit the routine work goes on, a Worker's question goes to the founder, and a choice of paths waits for the next day.
- `[autopilot] merge_when_proved` is now enough by itself for the board to merge.
- Nobody reads a Worker's closing words after a clean run. The Checks and the reviewer have to catch unfinished work.
- Project files that set `routine_by_rules` still load; it does nothing.

## Considered options

- One endless session: it grows, costs more each turn, and is lost with the provider's session.
- A paid look every hour: almost all of them would find nothing.
