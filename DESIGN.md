# Factory: design specification

How the desktop board looks and behaves, as built (2026-12-13). Words are fixed in `GLOSSARY.md`. Token values live in `design-tokens/tokens.css` and the Tailwind preset in `design-tokens/tailwind-preset.ts`.

The look is Northlight, copied once from dpaperwork. `docs/design-system.md` is that copy, kept for the token table, type and motion. Its pages, navigation and features belong to the dpaperwork product and do not apply here. Where the two disagree about this app, this file wins.

## Who and why

A founder who plans work, hands it to agents and comes back to decide. The board is an operating surface: scanning, comparing and approving matter more than expression. Every page answers one question.

| Page | Question |
|---|---|
| Morning review | What needs me now? |
| Board | Where is everything? |
| Specs | How far along is each Spec? |
| Activity | What ran, and what did it cost? |
| Retro | What should change? |
| How you work | What happens to a piece of work? |
| Settings | What is set, and where do I change it? |

## Principles

1. **Decide with the evidence in view.** Anything you approve shows what you are approving beside the button: the plan, the stopped action, the proof. Gaps in the proof are named.
2. **The engine owns the rules.** The UI offers only what the engine will accept and never works out a board rule itself.
3. **One word per outcome.** Deny stops a plan or an action. Request changes sends built work back. Reject is for Retro proposals. A card that has been delivered is Done; a pull request is merged. Do not write "ship" in the interface.
4. **Say it once.** A section that names a status does not repeat it on every row.
5. **Nothing completes silently.** Every action gets a visible result, and a failure stays where you acted.
6. **Protect only what is hard to undo.** Confirm merging, saving over files, discarding a worktree and skipping phases. Do not confirm routine moves.

## Surfaces and type

- Ladder: `canvas` (shell and sidebar), `background` (the floating panel), `muted` (a tray), `card`.
- Semantic tokens only. No raw colours, no Tailwind palette classes, no `dark:` overrides. Light and dark are both checked.
- Geist for text. Geist Mono, small and uppercase, for section labels; mono with `tabular-nums` for ids and figures.
- A box that sends words to an agent is a `Composer` (`src/components/ui/composer.tsx`): text, then a footer inside the same frame with what happens to the words, any secondary action, and a send button named for its action with the Cmd+Enter shortcut shown. Used for the Orchestrator steer box, a Card's comment box, a question's answer, the first-run draft, the change box at the foot of the setup pages (its `collapsed` form is one quiet line), and every note that goes with a decision (Deny, Override, Start anyway, Send back). Only a send that stops or discards something uses `destructive`.
- Icons are from `lucide-react`. No emoji.
- Status colour (`status-info`, `-warning`, `-danger`, `-success`) marks state and nothing else, and always comes with text or an icon.
- No coloured side stripes on cards or rows.

## Shell

- **Sidebar:** on the canvas, 15rem, collapsible to icons, collapsed by default under 1280px until you choose. It holds navigation, the project and its sync state, Settings and Help. Density is picked in the Board header (and the command palette); it also tightens Morning review rows.
- **Content:** one rounded panel. Pages swap at once, with no transition.
- **Run activity:** opened from the activity button at the right of the title bar (key `a`); a second panel beside the content from 1200px; below that it lies over the page.
- **Card:** a large dialog over the page, linkable with `?card=`. Esc closes it.
- **Skip link:** "Skip to content" is the first stop for the keyboard.

## Pages

### Morning review

Sections in this order: Needs you, Failed, Inbox ideas, Ready, In review, Running. A section with cards is a tray with a heading, a count and a footer such as the oldest wait; an empty section is one quiet line.

The Orchestrator is not part of this page. The indicator at the right of the title bar opens it on every page as a panel beside the content (24rem, in the same place as Run activity; one of the two shows at a time). The panel is a chat: switch, spend, Wake, instructions and Settings in one row; messages oldest first; the questions waiting for you at the end of the thread with their answer boxes; and one message box at the foot (Cmd+Enter sends, and what you send is kept for every later turn). While a question waits, the indicator turns to the warning colour and says how many.

A row shows the number, kind, title, one line saying why it is here, how long it has waited, and its actions. Rows that ask for a decision show the evidence beneath. Row actions are `outline`, with the alternative as `ghost`: a list of filled buttons has no priority.

### Board

Columns are the Blueprint's phases between Inbox and Done. They share the width (144px to 256px), so a usual Blueprint fits at 1440px. An empty column folds to a narrow rail and reopens while a card is dragged over it. A Review card draws the Tickets it carries inside itself when they share its column, so a pull request and its work read as one; each Ticket still opens on its own, and one with the same title shows only its number, kind, age and status. A board with no cards says so and offers to capture an idea, and to choose what to import when a repo is connected.

### Settings

Every setting is reached from this one page; do not add a door to one elsewhere. A list on the left groups sections by what they apply to: Project (Project and GitHub, Project file, Skills, Secrets), Board (Orchestrator), This computer (Claude Code and browser, Appearance). A button elsewhere that means "change this" opens the section.

### First run

With no working Project the Morning review is titled "Set up", shows three numbered steps and hides the capture box. After the setup is accepted a Getting started list names what is still worth setting; each line opens its section, and the list can be closed and reopened from Settings.

### Project file

`factory.toml` as a form with instructions, or as text; both edit the same file. A section index on the left (hidden below 1280px) jumps to each section and counts its problems. Every setting shows its name, the key it writes, one line of help and its control, stacked. Placeholders show a default, or an example starting "For example:". Proof recipes and sandbox are written as text. Save is off while the file has a problem; unsaved edits stay when you leave the page.

### How you work

The Project's way of working as sentences: each phase with what happens in it and where it stops for you, then what done means and what runs by itself. Every line comes from a setting in the files. A box at the foot, always in view, changes it in words. Diagram and Text (`blueprint.toml`, with its own Save) are the other two views.

Without a Project or a way of working, this page is the setup, one question at a time: where the work is, how you work, is this right. Morning review shows the same setup while the board is empty. A draft is read in the same summary, with the agent's note above it and every file in full under Files. "Use this" is the primary button until a change is typed; then it is "Draft again", so an unsent change is never accepted over. A failed draft keeps what was typed and says why at the top.

### State diagram

One component (`BlueprintDiagram.tsx`) for a Blueprint, a Template, an import preview and a Card's Route tab. Phases run top to bottom in file order; a step to the next is a straight arrow and every other path runs down a lane at the right with its condition where it leaves. Paths back are dashed. A Card's route is the thick `status-info` line, its phase is marked "Card is here", and the order is also written out below. Read only: the engine says what the paths are.

### Card

Two columns from 1100px, each scrolling on its own; below that they stack. The Phase field is in the header.

- **Left, the card:** task and wait panels, a stopped action, questions, the issue text (a card with no GitHub issue has an editable Card text box instead), then the panels for where the card stands (plan, proof, pull request), criteria with the proved count, and a Details strip. Only the latest Proving run is open.
- **Right, the activity:** a filter (All, You, Agents, Problems), whatever stopped the card with its way on, the comment box, then the timeline newest first and grouped by day. A build run and a Proving run each read as one item; a build shows its latest step and folds the earlier ones. On a narrow window the stopped banner leads the card instead.

- Issue text is plain text, never rendered as markup, folded when long.
- The Phase field offers only legal moves. A move that skips phases, or ends the card, asks first and names what is skipped.
- A criterion's verdict is read-only until "Change verdict", offered in Proving and Review. Proved needs an evidence link.
- Links leave the app for the default browser.

## Components

shadcn components in `src/components/ui`; add new ones in the same style (Radix, `cva`, `cn`) before hand-rolling markup.

- **Buttons:** at most one filled primary in a panel or dialog. `destructive` only for what removes work.
- **Icon-only buttons** are `IconButton`; its label is both the name and the tooltip.
- **Confirmations** are `AlertDialog`: name the card and the consequence, focus Cancel, repeat the verb on the confirm button.
- **Trays:** `Tray`, `TrayHeader`, `TrayFooter`. The header label is an `h2`. Never nest a tray in a card.
- **Card facts:** `CardNumber`, `KindChip`, `StatusDot` and `Age` from `card-bits`, so they read the same everywhere.

## States

- **Loading:** a `Skeleton` in the shape of what is coming.
- **Empty:** one line and, where there is something to do, one action.
- **Errors:** what happened, what is safe, what to do next. A failed action on a card shows a toast and an `ActionError` that stays on the row and card until dismissed or something on that card works. Typed text is never lost.
- **Waiting:** `Age` counts from the last change of phase or status. Neutral under 3 days, warning from 3, danger from 5, always as text.

## Keyboard and access

- The box that asks what needs doing: Enter makes the card and starts it, Shift+Enter is a new line, a long or many-lined text becomes the card's text, and the clock button keeps it for later. A card nothing has started on shows one Start button, on its row and at the top of its page. Criteria are optional.
- The Orchestrator is one switch until it is turned on or has messages.
- Show what a day's work needs and keep the rest one press away: the sidebar lists Morning review, Board and How you work, with the other pages under More; Settings lists every section, and the Project file shows all of its own; How you work shows the summary, with the diagram, file and sharing under one button.
- `g` then `r`, `k`, `s`, `a`, `t` to move between pages; `Cmd+K` to search; `c` to capture; `a` for Run activity; `?` for the list.
- `j` and `k` move the selection and focus together; Enter opens; `y` approves, `d` denies, `p` promotes the selected row. Decision keys act only on a selected row and ignore key repeat. Nothing merges from a single key.
- Text contrast at least 4.5:1 in both themes. Targets at least 24px. Every control shows a focus ring.
- Motion shows that something changed or where it went, never decoration, and respects reduced motion.

## Widths

A desktop app: design at 1440px and keep it usable at 900px. Rows wrap their actions under the title before cutting it short. Phone layouts are not a target.

## Known gaps

- Dragging a card on the Board moves it without the skip confirmation; the engine's gates still apply.
- Stopped cards appear in no Morning review section.
