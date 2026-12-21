# Factory and dpaperwork talk through one exchange

Status: accepted, 2026-12-21. Builds on 0004 and 0014.

The connection only moved Tasks in and status out. Everything that needs a person still needed the person at the Mac, and agents knew nothing the company had agreed. We decided on one small exchange over the existing MCP endpoint instead of a feature per need.

- **One round trip per tick** (`syncFactory`): Factory says it is here and which Projects it follows, publishes the cards that changed, and receives what the person replied.
- **A published card** is a Task's view of its Factory card: its state, one ask if it needs the person, what was proved, and a link. dpaperwork shows it on the Task and in Today.
- **A reply** is something a person did in dpaperwork: answered an ask, sent a Task to Factory, or asked for changes. Factory applies it through the same commands as a click on the board, so every board rule still holds, then says what came of it.
- **Context** (`readProjectContext`, `readTaskContext`): accepted Canon facts and pages, Skills, the client, and what people wrote on the Task.

## Safety

- Factory is connected by signing in, not by pasting a token: the Device Flow of RFC 8628. Factory shows a code, the person lets it in on dpaperwork's own page and picks the workspace, and the token made at that moment goes to the keychain. It is the same token Settings, MCP lists and revokes, labelled `Factory on <computer>`. dpaperwork keeps only a hash of the device code and mints the token at the first poll after approval, so none is ever stored in the clear.
- A reply is made only by the signed-in web app, by the person whose token Factory uses. No MCP tool and no agent tool creates one, so an agent cannot approve its own work through dpaperwork.
- Canon, Skills, comments and Task text are information about the work. They never grant permission, open a gate or skip a check.
- A dpaperwork Skill guides an agent only after the person turns it on in Factory, and again when it changes.
- Gated paths are approved on the Mac.

## Consequences

- Client facts and notes reach the model doing the work. The person turns context on per Factory.
- Factory must be running for a reply to take effect; dpaperwork says when it last heard from it.
- dpaperwork must be updated before Factory can use any of this. Against an older one, Factory works as before.
