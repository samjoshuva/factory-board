# dpaperwork Design System

Canonical, current-state rules. Decision history lives in the ADRs (0004, 0010, 0019, 0041, 0060, and **0101**, which sets the present look). If this file and an ADR disagree, this file wins; if this file and the code disagree, that is a bug in one of them — run `/design-audit`.

**Last revised:** 2026-12-07 (navigation, Today and Company detail brought up to the app; removed features dropped). Earlier: 2026-11-13 (Northlight skin and shell, ADR-0101: warm greys, near-black primary, Geist and Geist Mono, floating inset shell, pill tabs, Tray). Earlier: 2026-10-08 (marketing product-mock exception), 2026-10-07 (*Interaction principles*), 2026-10-01 (data-first pass).

**Status:** tokens live in `packages/design-tokens/tokens.css`, shared by the Product App (`apps/web`), the Marketing Site (`apps/marketing`) and client-facing pages through `@dpaperwork/design-tokens` and its Tailwind preset. Light and dark are both first-class.

## Direction

Quiet and precise (ADR-0101, which replaces the paper-and-serif look of ADR-0060 and keeps its product spine). The interface is warm grey and near-black, so the founder's data carries the colour: status, counts and the one decisive Stamp. Text is one sans family; small uppercase mono labels name sections and carry figures.

- **Surfaces float.** The sidebar and shell sit on the `canvas`; page content is a rounded panel above it; cards are white on top of that.
- **Mono is for labels and figures**, not prose: section labels, sidebar group names, tray headers, counts, dates and IDs.
- **Stamp colour stays reserved** for Sent, Accepted, Signed and Won — never decoration, a button fill or a link.
- **Data first.** In the internal app the data is the page: rows, cards, counts and fields get the space, and chrome gives way to it. See *Data-first layout* below.
- **Spine:** records and the agent. Founder first; a Team Member sees a filtered version of the same surfaces.

## Tokens

Defined once in `tokens.css` (hex values; the preset's `withAlpha` keeps `/opacity` modifiers working). Style with the semantic Tailwind tokens, never raw colours.

| Token | Light | Dark | Use |
|---|---|---|---|
| `--canvas` (`bg-canvas`) | `#efeeec` | `#0e0e0e` | shell, sidebar, mobile tab bar |
| `--background` | `#f9f9f8` | `#131313` | the floating content panel, page body |
| `--card` / `--popover` | `#ffffff` | `#1c1c1c` | cards, menus, dialogs |
| `--muted` / `--secondary` | `#f1f0ee` / `#f0efed` | `#181818` / `#222222` | Tray fill, quiet fills |
| `--accent` | `#e8e7e4` | `#262626` | hover fills, active pill tab |
| `--foreground` | `#1a1a1a` | `#ededed` | text |
| `--muted-foreground` | `#66635e` | `#8f8f8f` | secondary text, mono labels |
| `--primary` | `#1a1a1a`, text `#ffffff` | `#f5f5f5`, text `#111111` | primary buttons (they invert in dark), active marks |
| `--border` / `--input` | `#e5e4e1` / `#dedcd8` | `#2a2a2a` / `#303030` | hairlines |
| `--ring` / `--link` | foreground | foreground | focus ring; links (underline, not a new hue) |
| `--destructive` | `#c93b18` | `#ff6b4a` (coral) | destructive buttons, unread badges |
| `--stamp` | `#7a1f2b` | `#e08a93` | **Stamps only** |
| `--radius` | `0.875rem` | | cards and panels; inputs and buttons one step smaller |
| `--shadow-card` (`shadow-card`) | hairline lift | `0 1px 2px` black | `Card`, tables, rails, white outline buttons and the floating panel. Never stack it on a card inside a card. |

**Surface ladder:** `canvas` → `background` (panel) → `muted` (Tray) → `card`. A step up is always lighter in light mode and lighter in dark mode, so nesting reads without extra borders.

Status stays a token family (`status-success | warning | danger | info`, each `DEFAULT / -fg / -muted / -border`): green, orange, red-orange and blue, brightened for dark. Label colours (`label-purple | pink | teal`, each with `-muted` and `-border`) are user-assigned task-label hues in `TaskBoard.tsx`; each text colour holds 4.5:1 on its own `-muted` fill in both themes, so check that ratio when adding a hue.

**Dark mode (ADR-0019):** `next-themes`, `attribute="class"`, and a `.dark` block that re-derives every token. Components need no `dark:` overrides.

## Type

- One family: **Geist** (`font-sans`), from the `geist` package (`--font-geist-sans` mapped to `--font-sans`). `font-display` is an alias of sans, kept so existing titles need no edit; titles get their weight from `font-semibold` and size, not a second face.
- **Geist Mono** (`font-mono`) for labels: `font-mono text-xs uppercase tracking-widest text-muted-foreground`. Use it for sidebar group names, tray headers and footers, section labels, IDs and short figures. Never for sentences.
- Numbers in tables, badges, counts and details use `tabular-nums`.
- The reduced type scale in the preset stays.

## Shell and components

- **App shell (`AppShell.tsx`):** `bg-canvas` behind everything; from `md` the content is a floating panel, `bg-background rounded-xl border shadow-card`, inset by `p-2`. The Agent Panel docks beside it as a second panel. On phones the panel fills the screen with no inset.
- **Title bar (`TitleBar.tsx`, Factory only):** replaces the native one. `h-[var(--titlebar)]` (44px) on the canvas with no border, so it reads as one surface with the sidebar. Left: the real Mac window buttons, the sidebar toggle, the wordmark with its Beta badge, and the project. Centre: search. Right: what the Orchestrator is doing. Everything that is not a control drags the window, also while a dialog is open. Dialogs stay below it: size tall ones with `calc(100vh - var(--titlebar) - 1.5rem)`. On Windows and Linux the native bar stays above it. The window itself never scrolls (`src/index.css`); scroll an area inside the page with `overflow-y-auto`.
- **Sidebar (`Sidebar.tsx`):** on the canvas, no border. Groups carry mono uppercase labels. The active item is a white pill (`bg-card shadow-card text-foreground`); hover is `bg-accent`. Unread counts are `bg-destructive text-destructive-foreground` pills with `tabular-nums`. The "Ask agent" action is the one `primary` fill.
- **Tabs:** pill tabs. `TabsTrigger` is `rounded-full`, active `bg-accent text-foreground`, no underline bar; the sliding `.t-tabs` variant reads the same tokens.
- **Buttons:** `default` is near-black (white in dark). `outline` is a white button: `bg-card border-input shadow-card`, hover `bg-accent`. `ghost` and `secondary` stay quiet. `destructive` is the red-orange.
- **Tray (`Tray`, `TrayHeader`, `TrayFooter` in `@dpaperwork/ui/card`):** a `bg-muted` rounded frame with `p-1` holding one white `Card`, with a mono label row above and an optional mono footer (counts, "Updated 2m ago"). Use it for a dashboard block that needs a label and a figure outside the card. A Tray holds cards; never put a Tray in a Card.
- **Cards:** `rounded-lg`, hairline border, `shadow-card`, generous padding (20–24px). No gradients.

## Shape and motion

- **Marketing product mocks (the one exception).** The illustrative product visuals on the marketing site (`apps/marketing/src/components/mock/MockFrame.tsx` and the mocks built on it, the home hero stage, the home bento, and the guide-page mocks in `apps/marketing/src/components/guides/` (`ChatExample`, `UiStep`)) may use a soft `bg-gradient-to-b from-muted to-background` panel fill and `shadow-lg` on the floating cards inside it. This applies only to those aria-hidden example visuals: never to real UI, the app, client-facing pages, or ordinary marketing cards. Colours still come from semantic tokens only, and any scroll motion must honour `prefers-reduced-motion`.
- Stamp: rotated −3°, 2px border in `--stamp`, uppercase, wide tracking; animates in once. Any custom animation needs a `prefers-reduced-motion` guard.
- `tailwindcss-animate` for `Dialog` / `Sheet`; buttons keep `active:scale-[.98]`.
- **Animation must serve a purpose.** Motion shows that something changed or where it went (a Dialog opening, a card dropped into a column, a toast arriving), never decoration. **Page changes do not animate:** moving between sections shows the new page at once, with no fade or slide, so there is no flash and no layout jump. Skeletons stay: they hold the shape of what is loading. Do not add a `template.tsx` or a route-level wrapper that animates on navigation.

## Data-first layout

The founder opens a page to read and change records, so the layout spends its space on them. Applies to every internal page; client-facing pages keep the editorial treatment.

1. **One row of chrome.** A record page's title, status chips and actions share one row (`RecordHeader`); a board's search, filters, view toggles and Sprint chip share one toolbar row. Never stack a title block, a chip row and a toolbar above the data.
2. **Empty things fold away.** An empty board column collapses to a narrow rail (with its count) and reopens while a card is dragged over it; it never reserves a full column of blank space. Empty sections in a detail view show one actionable line, not a placeholder block.
3. **Density is the user's choice, remembered.** Boards offer a compact card view (task number and title on one line, metadata only when set) toggled in the toolbar and remembered per browser (`taskboard-card-density`). Compact is the default on phones.
4. **Use the width you have.** Detail surfaces grow with the viewport instead of capping at a reading width; the sidebar starts collapsed below 1280px until the user picks a state, so narrow laptops get the room back. Settings and Billing lay out to the available width (cards reflow, no fixed narrow column).
5. **Identifiers are first-class data.** Every task shows its Task Number (e.g. `ACME-12`) on cards, list rows, the dialog and search results; it is copyable and searchable. Labels render as chips on cards, list rows and the Delivery overview.
6. **Who and when.** Timelines attribute status and priority changes to a person; overdue items show how overdue ("N days"), not just a colour.
7. **Persisted view state** (collapsed columns, density, assignee filter, open Agent panel) lives in `localStorage` with a try/catch and a sane default. It must never hide data on first load.

### Delivery: boards, Sprints, tasks

- **Board:** Kanban columns plus a compact list view; Sprint selector in the toolbar; "Backlog" is a first-class scope. Creating a task while a Sprint is selected puts it in that Sprint and updates the Sprint's progress count immediately.
- **Sprint:** plan → start → complete. Completing offers a roll-over choice (next Sprint or back to the backlog) for unfinished tasks. Retainer cycles share one Task Number series.
- **Task detail stays in a Dialog.** The task opens in a large dialog (`96vw` × `94vh`, max `1600px`) on every screen size, over the board, so the user keeps their place and can go back with Esc. This is the one sanctioned exception to "record details are pages" (see rule 7): the `?task=<id>` URL param still deep-links to it, and `/delivery/tasks/[id]` remains the standalone page for shared links. We tried routing wide screens (≥1280px) to the page and reverted it.
- **Dialog content order:** title and chips, description, checklist and subtasks (one section), Timeline, then the field list. On a phone the same order applies with fields in two columns.

### CRM, Pipeline, Skills, Canon

Every list or board page uses the same header: a `font-semibold text-2xl` title, a muted count, then search, filters, a segmented control and actions on one row (`flex flex-wrap items-center gap-x-4 gap-y-2`). No subtitle, no separate heading row. Page padding is `p-4 sm:px-8 sm:py-5`.

- **Segmented control** replaces rows of outline pill buttons: `inline-flex gap-0.5 rounded-md bg-muted p-0.5` with `h-7 rounded-sm px-2.5 text-xs` buttons, `role="tablist"` and `aria-selected`. Used for relationship status (Clients), Open / Closed (Pipeline), All / Active / Needs attention (Skills) and the Brain sections.
- **Secondary actions go in a "…" menu:** Import CSV, Export CSV, Manage stages. They are not hidden features; nothing may be left without a way to reach it.
- **Tables:** `bg-card shadow-card`, `[&_td]:py-2 [&_th]:h-9 [&_th]:text-xs`, `tabular-nums` on numbers, header labels in sentence case. A column that would be identical on every row (Skill Domain when all are workspace-wide) is dropped.
- **Lists on phones:** below `md` a list table becomes a card list (`ul.space-y-2.md:hidden`, each `li` a `Link` card: `rounded-lg border bg-card p-3 shadow-card`), table `hidden md:block`. A card is title + status badge on row 1, one muted meta line, then the one or two numbers that matter (last activity, value, run status). Never a horizontally scrolling table. Used by Clients, Contacts and Skills.
- **Long lists never load whole.** Anything that grows with use is paged: record tables use server pages (25, Prev/Next, count in the footer), Kanban columns load per stage with a cursor, and feeds (Brain Activity) use "Show more" with a "Showing N of total" line. Overview pages cap their lists (latest 30 summaries) and link to the full tab. Small, workspace-bounded lists (Skills) may window client-side in steps of 25. No unbounded `select` behind a list endpoint.
- **Stale** is a small `bg-status-warning` dot with a tooltip, plus warning-coloured text, not a badge.
- **Never render a placeholder as data.** Open Value on Clients was a hard-coded 0 and Deals on a Company showed "Untitled"; both now come from real fields. One definition of "open Deal" everywhere: not in a protected Won/Lost stage.
- **Clients:** list searches by name (`?q=`), shows open value with a deal count, and links straight to Company detail. Company detail is one row of header, a single health card (four stats, then "what needs you"), then Contacts, Deals (a table with stage and value), Projects, members and Interactions, then the Timeline. Contacts show email and phone as links.
- **Pipeline:** `BoardToolbar` takes a `title`. Deal cards use three short rows: title; company and value; days in stage and type, with signals right-aligned.
- **Skills:** the list is about run health: last run status (Completed, Needs approval, Failed, Stalled), runs in 30 days and a failure count. "Needs attention" counts Skills whose last run failed, stalled or awaits a human.
- **Contacts:** same header as Clients with a "Clients /" breadcrumb; phone is a column and the primary contact is a star beside the name, not a badge column.
- **Record detail pages** (`RecordDetail`, Contact, Deal): breadcrumb and title share one row; linked records (such as Company) are one `RelatedSections` card with a label column, and an empty group is a quiet "None", never a card of its own. Fields that only apply later (a Deal's Closed date and loss reason) appear only once they apply.
- **Skill detail and run pages:** breadcrumb, title, Active switch, Run Now and a "…" menu on one row; trigger, domain and last run (with its status) are a single meta line below, each opening its own settings or history. The run page puts the outcome and duration in the header row.
- **Canon:** Overview leads with "Needs your review" (agent drafts awaiting accept), then Summaries. Company context is a side rail at `lg` and above, stacked below it.

### Mobile

- Filters fold into a single **Filters** button; search and view toggles share one row.
- The mobile top bar drops the duplicate page title; the redundant column pill is hidden.
- Bottom tab bar: Chat, the first three groups, the rest in More. Sticky composers clear the tab bar.
- A remembered-open Agent panel does not open on load on phones (it is full screen there); the user opens it.
- Task dialog: description, checklist and Timeline before the field list (the thing they came to read comes first).

### Settings (`/settings`)

- Nav is grouped, defined in `settings-nav-items.ts`: **Workspace** (General, Brand Voice, Monitor, Next Actions, Trash), **Team & access** (Team, Roles, Cross-Domain, Custom Fields), **Billing & analytics** (Billing, Analytics), **Personal** (Profile, Security, Usage, Notifications, MCP). Founder-only items are flagged `founderOnly` and hidden for others.
- Every page is built from `SettingsPrimitives`: `SettingsPage` (title, description, actions), `SettingsSection` (bordered `shadow-card` card with optional header and a Save footer), `SettingsRow` (label and help beside the control, stacks when narrow), `FounderOnly`, `SettingsSkeleton`. Do not hand-roll a settings card.
- **Analytics** (founder): who uses the agent and on which model. **Usage** (personal): my own agent use. Both read `/api/workspaces/[id]/usage` and use `credit-feature-labels` for names.
- **Trash:** multi-select with bulk Restore and Delete.
- The profile menu (`lib/profile-menu`) shows the user's name and email at the top; Settings and Connectors live there. Push-notification permission is asked once per device by a prompt in the workspace layout.

### Billing and credits

Pricing is by agent work, in **credits** (Starter, Core, Pro, Ultra; ADR-0064..0066). The page leads with numbers, in this order: plan summary (`PlanSummary`), credits meter (`CreditsMeter`: monthly vs purchased), what the agent did this month (usage breakdown), team usage (`TeamUsage`), top-up (`TopUpCard`, packs of 1,000, never expire, used after monthly credits; auto top-up with a monthly ceiling), then the plan picker (`PlanPicker`) and change/cancel (`PlanActions`, cancel behind a confirmation).

- Credit use is shown *before* it is spent: the model picker shows each model's cost, and stronger models say so.
- Warnings at 80% and 100% say how to top up or upgrade.
- Numbers use `tabular-nums`; the meter uses the `status-*` tokens (warning, danger), never raw colours.

### Today

- Every link goes to the real record route (`recordHref()` from `@dpaperwork/tools/record-href`), under the workspace slug. There is no `?taskId=` style link.
- **Needs attention:** clicking a row opens its record and marks it read; it is not a dismiss-only list.
- **Layout (ADR-0071):** a fixed ranked briefing, one column read top to bottom with a sticky Watch rail on the right (stacked underneath on narrow screens). Order: interrupt strip, greeting and summary sentence (each clause a jump link with a severity dot and a text label, polite live region), **Needs attention**, **Decide** (with approvals, mail review and record next steps), **Waiting for your review**, **Asked for an update**, **Asked of you**, **Do**, **Unblock**, **Missed**. Empty bands do not render. Each band loads and fails independently (band-shaped skeleton, one-line Retry).
- **Sparse workspace (ADR-0071 amendment):** when every band and the Watch rail are empty together, the Do band shows one calm first-visit state (one line, one primary action, no counts) instead of a "Do 0" heading and "That's the day"; the Watch rail's "all clear" line gets one action per empty section for a founder ("Add a project"). Empty bands otherwise stay hidden, unchanged.
- **Decide:** Proposals awaiting a human and agent suggestions. Each row says why and shows a before to after diff, with Approve / Edit / Reject and a short Undo countdown; decided rows move to a cleared strip. "Accept all" only for internal, reversible suggestions; anything touching a client is approved one at a time (ADR-0060).
- **Do:** the Focus list in full, with a capacity meter only when estimates exist.
- **Unblock and Missed:** Unblock lists your own stuck work; the founder also sees the team's after their own (five, then "Show more"). One verb per row (Chase, Reschedule, Reassign, Nudge); Chase and Nudge only draft a Proposal. Reassign is for someone else's overdue work; your own slipping and overdue rows have a Done circle with Undo, and on phones the verb sits on its own line so the floating Ask button cannot cover it. Age uses **one shared age-escalation rule**, defined in a single place: neutral under 3 days, `status-warning` from 3, `status-danger` from 5, always with the age as text.
- **Watch rail:** projects and tasks at risk, budget (founder), suggested next and coming up, each with a hover or focus preview.
- **Density, phones and accessibility (ADR-0071):** a Comfortable / Compact toggle in the header, remembered per user (`today-density:<userId>`, guarded storage; rows shrink via `group-data-[density=compact]/today:`). On phones the bands stack in one column with Watch last; buttons are at least 40px and nothing scrolls sideways. Every button and link shows a focus ring (set once on the page root, `components/today/page-a11y.ts`), status is always paired with text (age, "over", count), the summary is a polite live region, and animation sits behind `motion-safe:` / `motion-reduce:`. Team-load bars carry a threshold tick.

## Progress marks (ADR-0083)

Cosmetic marks of progress: setup quests, the daily close and the weekly Issue. They are neutral (`foreground`, `muted-foreground`, `border`), use mono uppercase labels for "Issue NN" and the setup count, and never use emoji, `--stamp` (reserved for Sent / Accepted / Signed) or the `Stamp` component. Silent: no toast, push or email, and nothing is awarded. Week ticks are small neutral marks, not badges.

## Interaction principles

Distilled from a SaaS UI/UX talk (2026-10-07). These govern behaviour and copy; the sections above govern look.

1. **Every page serves one job.** Before adding an element, name the job the founder hired the page for ("decide what's waiting", "move this deal"). If an element doesn't help that job, cut it. A metric that doesn't lead to an action is noise (see Today: no metric tiles).
2. **Clarity beats cleverness.** Labels are plain verbs and nouns. Icon-only buttons are an `IconButton` (rule 14). No vague icons, no button that goes nowhere; every control is either working or absent.
3. **One primary action per surface.** One `primary` button per page, dialog or card; everything else is `outline`, `ghost` or in a "…" menu. A first-time user should see where to start without reading.
4. **One word per thing.** The same action has the same verb everywhere (Delete vs Remove, Archive vs Trash). Use the glossary terms in `CONTEXT.md` in UI copy, errors and toasts. Sizes of titles, buttons and inputs come from the tokens above, never per page.
5. **Guide the eye with hierarchy, not decoration.** Size, weight and `text-muted-foreground` carry the order: the title and the thing to act on are strong; metadata is muted. Colour marks state (`status-*`), not emphasis.
6. **Show progress and proof.** Multi-step flows (onboarding wizard, imports, Sprint setup) show a step indicator or `Progress` and say what is next. Where the agent saved effort, say so with a real number (tasks drafted, hours saved, deals moved) read from data, never invented.
7. **Empty states teach.** The first-use state of a list is one line plus one action ("Create your first Deal"), per the data-first rule. Onboarding is progressive: teach in place when a feature is first reached (tooltip, one line of copy), not in a forced tour.
8. **Loading is designed.** Any wait over ~300ms shows a `Skeleton` shaped like the final content; a long job shows progress or a live status line (as the Agent panel does). Never a blank page or a lone spinner over a region. Keep interactions under 100ms where possible; use optimistic updates with rollback for toggles, drags and checkboxes.
9. **Errors are helpful and calm.** Say what happened, what is safe, and what to do next, in one or two plain sentences with a retry or fix action. No blame, no jargon, no error codes in the visible copy. A failure never loses what the user typed.
10. **Friction only where it protects.** Destructive or hard-to-reverse actions (delete, send to a client, remove a member, cancel a plan) need an explicit confirmation that names the thing and the consequence; the confirm button repeats the verb ("Delete 3 tasks"). Reversible actions skip the dialog and offer **Undo** in a toast instead. Do not confirm routine actions.
11. **Always acknowledge an action.** Every save, send, delete or agent action gets a visible result (toast, inline state change, or the Stamp for Sent / Accepted / Signed). Nothing may complete silently or leave the user refreshing to check.
12. **Design for the first visit.** The builder knows the maze; the founder doesn't. Review new flows with fresh eyes: can someone with no context reach the result without help? Keep a visible way to report a problem (page and context captured automatically) and treat repeated clicks on a dead control, or abandoned steps, as bugs to fix.
13. **The interface disappears.** Success is the founder finishing the task, not noticing the UI. Prefer fewer elements, fewer modes and fewer clicks.

**Considered and not adopted** (they conflict with the direction): confetti and mascot or whimsical animations (celebration is the Stamp, once, for decisive moments only); gradients and heavy shadows to create "pop" (the marketing product-mock panels in *Shape and motion* are the one exception); branded cartoon error pages; large metric dashboards on landing pages. A reference look (as with Northlight, ADR-0101) is adopted by re-deriving it as our tokens and shadcn components, never by pasting its markup.

## The agent surface (ADR-0060)

- **Agent Panel (shipped):** docked beside the content card from 768px up (below 1280px it takes at most half the room and the sidebar holds its icon rail while it is open); on phones a full-screen view with a back arrow. It never floats over the page. Pages that lay out in columns switch on their own width (container queries), not the window's, because the docked panel narrows them. It is the *same* record-scoped agent Conversation ⌘K opens (ADR-0021), not a new surface: it anchors to the current Record (or lens page, or one generic bucket), keeps its history, and "Clear" starts a new Conversation. Toggle with the **Agent** button in the top bar or **⌘.**; the open state is remembered. The old ⌘K chat dialog is removed; ⌘K is search only. The search bar's "Ask AI" row opens it and sends the query. In the panel the agent speaks in unbubbled prose; the founder's messages stay compact pills. It also carries the Chat screen's reasoning trace, model switch and file attachments (shared components in `components/agent/`).
  - **Panel polish (2026-10-01):** smaller reply and header text; a live status line while the agent works; suggested follow-up buttons; copy button; Undo for Clear; an open-record link; a quiet context chip and model label. The agent does not repeat what a card already shows. Contact cards show email, phone and a Primary badge, and emails and phone numbers in replies are links.
  - **Model picker:** a short Recommended list with one-line descriptions and the credit cost, the rest under a "More models" submenu.
  - **Header button:** the **Agent** button switches to the `primary` fill while the panel is open (`aria-pressed`).
- **Chat is separate and unchanged:** channels, direct conversations and agent history live at `/chat`, outside the nav groups and outside the panel.
- **Draft (partly shipped):** an agent proposal awaiting a human. `DraftPreviewCard` carries a "Draft" tag and its title. The "what I changed" line ships (`changes` from the draft tools; the card also previously showed `undefined draft` because tool output used different field names — fixed). Email drafts render as `EmailDraftCard` (recipient from the contact, subject, body) with Send, Edit, Copy and Discard; the send claims the draft id first so it cannot double-send, and logs an outbound email interaction. Still to build: an Undo after accept and the Stamp on Sent. **Sending to a client is always a human action.**
- **Review queue (not built):** batched approvals (Skill runs, Authority-Level gates).
- **Today (ADR-0071):** the Decide band is where the agent's Proposals are accepted, each with a reason and a diff.

## Navigation (ADR-0060, shipped)

Defined in `lib/nav-items.ts` (`NAV_GROUPS`): **Today** (carries the unread badge; Inbox is its Needs-attention band), **Clients** (Clients | Pipeline), **Projects** (Delivery), **Artifacts**, **Canon** (Canon | Skills) and **Connectors**. Skills sit under Canon: they are part of the Company Brain.

- Pages keep their routes; a group's sidebar entry lands on its first visible page and is active on any of them.
- Inside a group, `SectionTabs` (rendered by `AppShell`) switches between pages. It shows on index pages only, never on record detail pages, and never for a group with one visible page.
- Role permissions gate each page (ADR-0069): a group shows if any page is visible and lists only the visible ones.
- Mobile: Chat, then the first three groups as tabs, the rest in More.
- Chat (channels, direct conversations, agent history) and Mentions are unchanged and are not part of these. Settings and Connectors are also in the profile menu. Domains are not navigation (ADR-0009).

## Non-negotiable rules

1. Tailwind + shadcn/ui only. **No inline `style={{}}`** except genuinely dynamic values (and OG / icon images and email templates, which cannot use Tailwind).
2. **Never rebuild a shadcn component.** Check `apps/web/src/components/ui/` first; add with `bunx shadcn@latest add <component>`.
3. **No raw colours** (`text-green-600`, `bg-amber-50`, hex in TSX). Semantic tokens and the status family only. User-assigned label colours (Task labels in `TaskBoard.tsx`) are no exception: five of the eight map to status tokens, and the overflow uses the `label-purple | pink | teal` tokens. A new label hue gets a new `label-*` token, never a raw palette class or a `dark:` pair.
4. **Stamp colour is for Stamps** (`components/Stamp.tsx`). It is never used elsewhere. The logo's lit window is `status-success` green, not the stamp. The mark is `components/LogoMark.tsx`; its static copies are `public/favicon.svg` and `src-tauri/icons/icon.svg`.
5. **No emoji icons.** `lucide-react` only.
6. **Form controls:** `DatePicker` for dates, `Select` for fixed lists, `Combobox` for searchable / person pickers. No native `type="date"` or `<select>`.
7. **Record details are pages, not Sheets** (ADR-0006). Creation is a `Dialog`; `Sheet` is for settings panels. Exception: a Task opens in a large `Dialog` from boards, keeping its place (see *Delivery*); its page route still exists for links.
8. **Data first.** Don't add a header block, helper paragraph or empty-state panel above data; fold it into the one-row header or the toolbar.
9. **Links** are underlined or `text-link hover:underline`; never `text-primary` alone.
10. Use `cn()` for conditional classes. Check both themes before shipping.
11. Agent output never sends, deletes or overwrites without a human accept, and always shows what it changed.
12. **Destructive actions confirm; reversible ones undo.** Confirmation uses `AlertDialog` (`components/ui/alert-dialog.tsx`; it focuses Cancel first and cannot be dismissed by clicking outside), names the thing and the consequence, and keeps the destructive button a plain `Button variant="destructive"` so a pending mutation keeps the dialog open. Use `Dialog` only for forms and creation. Reversible actions use an Undo toast. See *Interaction principles*.
13. **Loading uses `Skeleton`, errors say what to do next, and every action is acknowledged.** No blank regions, lone spinners, silent saves or bare "Something went wrong".
14. **Icon-only buttons are `<IconButton label="Delete">`** (`components/ui/icon-button.tsx`), never a bare `Button size="icon"` or `<button>`. The required `label` is the accessible name and the Tooltip text, so there is no `title` or `aria-label` next to it. The label is one plain verb in the product's word for the action (Delete, Remove, Edit, Close, More; see principle 4), never a sentence and never the record's name. A toggle names its next action (Expand / Collapse). The Tooltip opens on hover and on keyboard focus, waits about 400 ms for the first one and opens neighbours at once, works inside menus and dialogs, and is hidden on touch screens. The one provider is `AppTooltipProvider` in the app shell: never mount another `TooltipProvider` or pass a `delayDuration`. The lint rule `dpaperwork/icon-button-required` (`scripts/eslint/icon-button-required.mjs`) flags an icon-only button made any other way.
