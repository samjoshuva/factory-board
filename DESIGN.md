# dpaperwork — Design Specification

> **Status (2026-12-07): matches the app as built.** The look (tokens, type, shape, motion), the agent surface and the interaction principles are owned by **`docs/design-system.md`** (Northlight, ADR-0101). **If this file disagrees with it about the look, that file wins.** This file keeps the page-by-page spec, the mobile rules and the UI/UX standards. History lives in `docs/adr/`.

- **Chat drives, pages configure** (ADR-0007). **`/today` is the daily landing page** for founders and team members (ADR-0043, ADR-0044).
- **The Company is the spine** (ADR-0009): Clients and Pipeline around the client relationship. Contacts keep their own pages (ADR-0020).
- **Phone first:** every layout is designed for the phone, then adapted up.
- **Founder and the person doing the work** are both the audience. A member on default settings can start, do and finish their own Task (ADR-0103).
- **Removed, do not design for them:** Documents and Money (ADR-0093, replaced by Artifacts, ADR-0094); OKRs, Cadence, Ops, People and Modules (ADR-0095).

---

## Interaction Model (read this first)

Five load-bearing rules (ADR-0007, updated for ADR-0060: the product spine is records and the agent, and the agent proposes while a human accepts):

1. **Chat is the primary driver; `/today` is the landing surface.** The founder *operates through conversation* — but since ADR-0043/0044 the post-login route is `/today`, and Chat is reached from there and from the sidebar. Chat is also no longer only a founder↔agent surface: it carries **Channels and direct team Conversations** alongside agent conversations (see **Chat** under Pages). "Chat is home" now means the **conversation list** is a home, not that the agent transcript is the landing page.
2. **Chat renders rich, interactive inline cards — generative UI.** Answers are not prose-with-links; the platform selects from a **card library** (below) and populates each card from context. The founder views *and acts* inline — change a Deal stage, log an Interaction, check off a Task, trigger a Skill — without leaving the conversation. A change made from Chat offers Undo, and a risky one waits for the person's Confirm.
3. **Pages are power/bulk surfaces.** Dedicated pages exist for what chat is bad at: dragging a pipeline, scanning/sorting a large table, arranging a Kanban, deep per-record detail. Reached from a card's `[Open ↗]` or from nav. Not the default place work starts.
4. **The Agent Panel (ADR-0060, shipped).** On any page, the **Agent** button in the top bar or **⌘.** opens a right-hand panel (docked beside the content at ≥1280px, an overlay on the right edge below that) holding the *same* record-scoped agent Conversation ⌘K used to open (ADR-0021). It anchors to the current record, keeps its history, and its open state is remembered. **⌘K is search only**; the search bar's "Ask AI" row opens the panel and sends the query. The old ⌘K chat dialog is removed.
5. **Operate via chat; configure via pages.** High-frequency, low-stakes, single-record work (records, deals, tasks, the brief, logging, triggering) is **chat-first**. Low-frequency, high-stakes, permissions-sensitive setup (Skills, Authority Levels, Team & roles, Workspace/Context/Memory settings, Integrations) is **page-first**. Chat may offer shortcuts into config but isn't the primary route.

### The Card Library (the spine of the chat-first UI)

Chat output is composed from a fixed, reusable set of card components the platform selects and fills. The same card components are reused across Chat, the Agent Panel, and (as rows/tiles) on pages — one visual language, not per-context bespoke UI. Core card types:

| Card | Shows | Inline actions | `[Open ↗]` target |
|---|---|---|---|
| **Record card** (Deal / Company / Contact / Project / Cycle / Task / custom Record) | 3–5 key Fields + status | Edit a key Field (e.g. Stage ▾), log Interaction, assign, trigger | the record's detail page |
| **Company card** ("how's Acme?") | health header summary (status, last contact, open value, at-risk count) | open hub, log Interaction, draft an Artifact | the Company hub |
| **Record-list card** | compact rows of Record cards (e.g. "stale deals") | per-row quick action | the relevant lens (filtered) |
| **Signal card** | a Monitor signal / risk (what + why + age) | act-on / dismiss / open | the at-risk record |
| **Metric card** | a number / pipeline-health / completion-rate snapshot | — (read-only) | relevant page; pinnable to Chat home |
| **Draft-preview card** | a generated Artifact, email or Skill draft | confirm / open editor | the editor page |

Cards follow the design system: white surface, `shadow-card`, hairline border, `rounded-lg`, colour reserved for status and data. Agent replies around them are unbubbled prose; the founder's messages stay compact pills.

**Cards in a Channel render collapsed.** The Card Library was sized for a one-to-one agent transcript. In a Channel with many people talking, several full-width cards per screen is unreadable — so in a **`channel`-kind Conversation an agent reply renders its cards collapsed to a one-line summary**, expanding in place on demand. Human messages never carry cards. Direct agent conversations keep the full-card treatment.

---

## Design System

Tokens, type, colour, theming, shape and motion are defined in `docs/design-system.md` (Northlight, ADR-0101); the build rules are in its *Non-negotiable rules*. They are not repeated here.

### shadcn components in use

| Component | Where used |
|---|---|
| `Button` | All buttons throughout the app |
| `IconButton` | Every icon-only button (design-system rule 14) |
| `AlertDialog` | Confirming destructive actions |
| `Input` / `Textarea` | All form fields; the chat composer |
| `Dialog` | Creation dialogs and forms, the large Task dialog, the **⌘K search** |
| `Sheet` | Settings panels and the mobile "More" and stage-change sheets. **Not** for record detail — records are dedicated pages (ADR-0006); the one exception is the Task `Dialog` |
| `DropdownMenu` | Profile dropdown, action menus, inline card field editors (e.g. Stage ▾) |
| `Tabs` | Tabbed sections inside pages and config sheets |
| `Badge` | Unread counts, status labels, role chips |
| `Avatar` / `AvatarFallback` | User initials in sidebar, threads, assignees |
| `Card` | The chat card library + page content cards |
| `Table` | Lens list/data views (Clients, Contacts, Skills) |
| `DatePicker` / `Select` / `Combobox` | Every date, fixed-list and searchable/person field (no native controls) |
| `Skeleton` / `Progress` / `Tooltip` / `Sonner` | Loading, step and meter state, icon-button labels, toasts and Undo |
| `Label` | Form labels |
| `Separator` | Section dividers |
| `ScrollArea` | Scrollable regions inside panels and the chat transcript |

---

## Spacing, Alignment, Buttons & Tables (platform-wide, as implemented)

These are the conventions actually in use across the codebase today (surveyed across `app/` and `components/ui/`) — treat them as the binding defaults for new UI, not just the Clients pages that happen to follow them.

### Spacing scale

- **Inline/flex gaps:** `gap-1.5` (icon-to-label in compact rows), `gap-2` (the default — most common gap in the app), `gap-3` (looser row/card internals), `gap-4` (section-level). Don't reach for arbitrary values (`gap-2.5`, `gap-0.5`) outside icon-tight contexts — they exist in the codebase but are the exception, not the pattern.
- **Stacked content (`space-y-*`):** `space-y-1.5` (label + helper text / tightly related lines), `space-y-2` (form-field-to-field), `space-y-4` (the default between distinct fields/blocks inside a card or section), `space-y-6` (between named sub-sections on a page), `space-y-8` (between major page sections, e.g. `settings/page.tsx`'s Branding vs Company Context blocks).
- **Container padding:** `p-4` (compact cards, dialog bodies), `p-6` (the standard content-card / page-section padding — matches the 20–24px card padding in the design system), `p-8` (top-level page wrappers, e.g. `SettingsLayout`). Don't hand-pick a one-off padding value when one of these three already fits.
- **Radius:** `rounded-md` and `rounded-lg` are the two workhorses (buttons/inputs/rows vs. cards/panels); `rounded-xl` is reserved for the floating content shell and large surfaces (Sheets, the App Shell card); `rounded-full` for avatars/pills/badges only. Cards use `--radius` (`0.875rem`).

### Alignment

- **Numeric/currency table columns are right-aligned** with `text-right tabular-nums` (see Clients index: Open Value, deal counts) — every new money/count column follows this, never left-aligned digits.
- **Text-first columns are left-aligned**, vertically centered (`align-middle`, the `TableCell`/`TableHead` default) — name/title columns additionally carry `font-medium` to anchor the row.
- **Row primary identifier is always a link**, styled `text-link hover:underline` (per the Navigation & relationships rule in UI/UX Standards), with any secondary line (e.g. industry) directly below it as `block text-xs text-muted-foreground font-normal` — not a second column.
- **Status/badges align with their row's vertical center**, never baseline-offset from surrounding text.

### Buttons

- **Heights come from tokens** (`--control-h`: 36px default, 32px `sm`, 40px `lg`), one step smaller on phones. Don't set `h-*` on a control without a layout reason.
- Use `sm` inside table rows, card headers, toolbars and dialog footers; `default` for a page's main action; `lg` rarely.
- **Icon-only buttons are `<IconButton label="…">`**, never a bare `Button size="icon"`.
- Variants: `default` (near-black) for the primary action, `outline` (white) for secondary, `ghost` for toolbar icons, `destructive` for irreversible actions, `link` where a button must read as text.

### Tables

- Header row: `<TableRow className="bg-muted/50 hover:bg-muted/50">` — a muted band that does **not** pick up the row-hover treatment (avoids implying the header is clickable).
- Body rows: default `hover:bg-muted/50` (from the `TableRow` primitive) for static rows; clickable rows override to `hover:bg-muted/40` with the whole row wrapped or the primary cell linked — pick one row-navigation pattern per table, don't mix per-row.
- **Dense by design (data-first):** list tables sit in `bg-card shadow-card` with `[&_td]:py-2 [&_th]:h-9 [&_th]:text-xs`, header labels in sentence case, `tabular-nums` on numbers, and a column that would be identical on every row dropped. Below `md` a list table becomes a card list (`ul.space-y-2.md:hidden`), never a horizontally scrolling table.
- Every table lives inside the `Table` primitive's own `overflow-auto` wrapper — never let a wide table force the page itself to scroll horizontally (per the responsive rules elsewhere in this document).

### Inputs & dialogs

- `Input`/`Select` share the `default` Button height (`--control-h`), so a form row's field and its trailing button line up without extra alignment hacks.
- Dialog width: `sm:max-w-md` is the default for confirmation/creation dialogs; `sm:max-w-sm` for a single-field or single-choice prompt. Don't introduce a new arbitrary dialog width without a specific layout reason (a wide table-in-a-dialog, etc).

---

## Navigation

Defined in `lib/nav-items.ts` (`NAV_GROUPS`). A sidebar on the canvas beside the floating content panel (collapsed below 1280px until the user picks a state), a workspace switcher at the top, the profile menu at the bottom.

### Primary nav
1. **Today** — carries the unread badge.
2. **Clients** — Clients | Pipeline (needs `manage_clients` / `manage_pipeline`).
3. **Projects** — Delivery (`manage_delivery`).
4. **Artifacts**.
5. **Canon** — Canon | Skills.
6. **Connectors** — every member has their own mailbox there.

- A group's entry lands on its first visible page and is active on any of them.
- `SectionTabs` switches pages inside a group. It shows on index pages only, never on a record page or for a group with one visible page.
- **Role permissions gate pages** (ADR-0069). A member never sees an item they can't open. Domains are not navigation.
- **Chat** sits outside these (sidebar thread list, first mobile tab). **Inbox** is an off-nav archive.

### Bottom — Profile
Avatar, name and email → **Appearance** (inline `ThemeToggle`), **Settings**, **Connectors**, **Help & Docs**, **Show me around** (where a tour exists), **Send Feedback**, **Log out**.

### Search and the Agent Panel
**⌘K** is search only. The **Agent** button (or **⌘.**) toggles the Agent Panel; the button takes the `primary` fill while it is open.

---

## Layout Rules

- **`/today` is the post-login page.** Chat is reached from there and from the sidebar.
- **Records open as dedicated pages** (ADR-0006): `/clients/[companyId]`, `/pipeline/[dealId]`, `/delivery/projects/[id]`, `/delivery/cycles/[id]`, `/artifacts/[artifactId]`, `/crm/contacts/[contactId]`, `/skills/[skillId]`. **Never a Sheet.** A Task opens in a large Dialog from boards.
- **The Company page is its own layout** (ADR-0009), not the generic record page.
- **Config is a page** (`/settings`, the Skill builder).
- **Lenses** (Pipeline, Delivery, Artifacts, Clients) use the full width.
- **The Agent Panel** docks beside the content from 768px; on phones it is full screen. It never floats over the page.
- **Data first:** one row of chrome per page, empty things fold away. See *Data-first layout* in `docs/design-system.md`.

---

## Pages

### Today (home) — ADR-0043, ADR-0044, ADR-0071

`/today` is the post-login landing route and the single daily surface for founders and team members. Since ADR-0071 it is a **fixed ranked briefing**: one column read top to bottom with a sticky **Watch** rail on the right (stacked underneath on narrow screens). The detailed band spec lives in `docs/design-system.md` → *Today*; in short:

- **Order:** interrupt strip, greeting and summary sentence (each clause a jump link), **Needs attention**, **Decide** (with approvals, mail review and record next steps), **Waiting for your review**, **Asked for an update**, **Asked of you**, **Do**, **Unblock**, **Missed**. Empty bands do not render; each loads and fails on its own (skeleton, one-line Retry).
- **Decide:** Proposals awaiting a human and agent suggestions. Each row says why and shows a before to after diff, with Approve / Edit / Reject and a short Undo countdown. "Accept all" only for internal, reversible suggestions; anything touching a client is approved one at a time (ADR-0060).
- **Do:** the Focus list in full, with a capacity meter only when estimates exist. Rows have complete, a `DueDateChip` (reschedule), reorder, "Not today", "Promote to task" for personal to-dos; agent-placed rows carry a "Why?" rationale and are reversible in one tap.
- **Unblock and Missed:** Unblock lists your own stuck work; the founder also sees the team's after their own (five, then "Show more"). One verb per row (Chase, Reschedule, Reassign, Nudge); Chase and Nudge only draft a Proposal. Reassign is for someone else's overdue work; your own slipping and overdue rows have a Done circle with Undo, and on phones the verb sits on its own line so the floating Ask button cannot cover it. Age uses one shared escalation rule: neutral under 3 days, `status-warning` from 3, `status-danger` from 5, always with the age as text.
- **Watch rail:** projects and tasks at risk, budget (founder), suggested next and coming up, each with a hover or focus preview.
- **Needs attention** clicks open the record and mark it read; it is not a dismiss-only list. Morning Brief pins as a hero row expandable to its Top-3 cards. Founders see business-risk signals, team members work and mention signals (split by notification type).
- **No metric tiles** (decided 2026-10-06): no deal or client counts or trend arrows on `/today`; metrics stay in Chat health cards.
- **Density and accessibility:** Comfortable / Compact toggle remembered per user; buttons ≥40px on phones; focus rings on every control; status always paired with text; animation behind `motion-safe:`.
- Keyboard shortcuts: `j`/`k` move selection, `x`/`Enter` complete, `c` quick-add, `t` backlog picker, `e` reschedule, `?` cheat sheet.
- **Not a dashboard** (ADR-0036): nothing on `/today` is user-configured — no widget builder, no layout the founder assembles.

### Chat
Full-page conversational interface. Single unified input — no agent selector, no model switcher.

**Chat carries two kinds of conversation.** An **agent conversation** (founder↔dpaperwork, the original chat-first surface) and **team conversation** (human↔human): named **Channels**, open to any workspace member, and direct Conversations between a few people. They are one entity with a `kind`, one transcript component, one realtime path — not two products sharing a nav item.

**Density differs by kind.** A Channel is a compact message list: messages grouped by author, restrained vertical rhythm, **no card-per-message**. Agent cards inside a Channel render collapsed (see the Card Library note above). A direct agent conversation keeps the generous, card-rich treatment.

**Conversations can be anchored to a record.** An anchored Conversation appears on that record's page as a **tab alongside the Timeline** — one region, two labelled views, never two stacked message panels. This is how the UI states the distinction the platform relies on: **Chat *acts*; the Timeline *records*.** The Timeline remains the per-record ledger of what happened; the Conversation is people talking about it. An anchor never widens who can read the Conversation.

**Mobile.** The **Chat** tab (always the first tab) opens a **conversation list** (Channels, direct Conversations, agent conversations, with the search field pinned to the top), not a transcript. Opening one **pushes** a transcript page with a nav bar, back chevron and working edge-swipe — the standard HIG navigation stack, same as drilling into a record. A thread pushes a further page; it is never a modal and never a second stacked sheet.

**Mentions** (`@`) address a person and create a durable notification record; ordinary messages never enter the Inbox. `@channel` / `@here` do not exist by decision. In a Channel, dpaperwork replies **only when mentioned** — both to keep the transcript quiet and because an agent answering every message is an unbounded credit cost (ADR-0051).

**Morning Brief:** rendered as interactive Signal/Record cards ("3 things need you…"), each actionable inline. Since ADR-0044, the Brief's primary home is the **Needs-attention band's hero row on `/today`** (expandable to the same Top-3 cards) rather than a Chat-home greeting — Chat still renders the identical cards on request. Recurring questions can be **pinned** as prompts in Chat.

**First login (onboarding):** progressive, not a hard gate. The founder lands in a pre-loaded onboarding conversation; completing **Company basics** unlocks the rest of the Workspace. Remaining context (how-you-work, team, rules, current state) is gathered **contextually over the first days** (e.g. asked the first time a Deal is created) and is editable anytime from Workspace settings. Seed Records are created from current-state answers whenever provided. See CONTEXT.md → Company Context.

**Ongoing:** query state across Domains, view/edit records via inline cards, log Interactions, trigger Skills, draft Artifacts — all in natural language. Team Members use Chat scoped to their granted Domains and Role.

**Chat vs Timeline:** Chat *acts*; the Timeline *records*. When the founder tells Chat "log that Acme wants 10% off," the platform writes an Interaction into Acme's Timeline. Chat is the actor, the Timeline is the per-record ledger.

### Inbox — off-nav archive (ADR-0044 §4, ADR-0070)
`/inbox` is **removed from the primary nav and the BottomNav** — the live slice (unread + recent) now lives in Today's Needs-attention band and interrupt strip. Mentions fold into the same rows (ADR-0070): two surfaces, not three. `/inbox` survives as the full notification **archive**: reached only by direct URL or the band's "See all" link, with a back-affordance to `/today`.

- Full history, pagination, **Today / Yesterday / Older** grouping, an unread-only toggle.
- Per-row mark-read **and per-row delete** (delete is archive-only — the band never offers it; read state plus "ages out of the unread view" is enough there).
- Scoped to the active Workspace. Role-aware by content, same split as the band: founder sees business-risk signals (Morning Brief history, Real-time Alerts, escalations, approvals); team member sees work and mention signals.
- Clicking a notification navigates to the relevant record page.
- The single unread badge (fed by the same per-Workspace unread count) now renders on the **Today** nav item, not here.

### Clients — the Company spine
The primary navigable home base. **Index:** one-row header (`font-semibold text-2xl` title, muted count, search, relationship segmented control, actions; secondary actions in a "…" menu), then a health-signal ledger, one row per Company — name/industry, relationship status (Lead / Active / Past, filter buttons, URL-synced), primary contact, last interaction + stale (14+ day) badge, open deal value, active work count, at-risk count, plus any visible custom-field columns. Company/Status sort server-side; Last Interaction/Active Work/At Risk sort within the current page only. **New Company** dialog: name, industry, website, relationship. A **Contacts** button links out to the standalone Contacts index (below). Records are paged on the server (25, Prev/Next, count in the footer); phones get a card list. Search is by name (`?q=`), open value shows a deal count, and the row links straight to the Company hub.

> **Known gap:** a `SavedViewBar`, CSV export, CSV import, and a column picker are all wired up in this page's code but none are rendered in the UI — no button opens them. Don't treat them as shipped Clients-index features; only Pipeline's board (previous DESIGN.md pass) actually exposes this set today.

**Company page** (`/clients/[companyId]`) answers *"how's Acme?"*: a one-row header (back link, editable title, relationship badge, delete that is blocked with a reason while linked records exist), editable details, a health card with "what needs you", then **Contacts**, **Deals**, **Projects**, members, **Interactions** and the Timeline.

### Contacts — standalone destination (ADR-0020)
Not a primary-nav item — reached from the Clients index's **Contacts** button, from a Company hub's Contacts section, or via ⌘K/search.

**Index** (`/crm/contacts`): a debounced name/company search box, a table (Name, Company, Email, Primary + custom-field columns), the same fixed-25 Prev/Next pagination and the same disconnected SavedViewBar/CSV-export/CSV-import/column-picker gap as the Clients index (see the callout above — identical pattern, not independently re-verified feature). **New Contact** dialog: name, email, phone, Company (searchable combobox), and a "primary for this company" checkbox that only appears once a company is chosen.

**Detail** (`/crm/contacts/[contactId]`): the generic record page (editable fields and custom fields) with an **Interactions panel** and **Delete**.

### Pipeline — lens
**Open-stage deal board** across all companies, toggled by an **Open / Closed** segmented control (URL-synced `?view=`): the **Open** tab's columns are the non-protected stages (Lead → Negotiation) with a per-column count + summed value (empty columns collapse to a narrow rail that reopens on drag-over); drag a card to advance it (optimistic, rolls back with a toast on failure). On a phone the board is a stage-grouped list instead — see **Mobile-specific behaviour by surface**. The **Closed** tab swaps in the protected stages (Closed Won / Closed Lost) as its own columns — closed deals are reached by switching tabs, not a separate filter or only the Company hub.

**Closing/reopening is a Deal-detail action, not a board action.** On `/pipeline/[dealId]`: **Mark Won** moves the deal straight to Closed Won; **Mark Lost** opens a dialog requiring a Loss Reason (`Textarea`) before moving it to Closed Lost; a closed deal instead shows **Reopen**, which sends it back to the first open stage. Both closes fire the corresponding `deal.closed_won` / `deal.closed_lost` event-driven Skill trigger (Work-creation Skill). An open Deal has one **owner** and a **next step** (ADR-0105).

**Stage management** (gear icon on the board): a dialog to reorder stages (drag or chevrons), rename inline, add a stage, or delete one (blocked with a reason if deals still reference it) — the two protected Closed stages can't be renamed or deleted.

**New Deal dialog:** title, Company (searchable combobox), value, type (Project / Retainer), initial open stage.

**Saved Views + CSV:** a `SavedViewBar` (per-user saved filter/view combos, `savedView` id also URL-synced) sits above the board; the board also supports CSV export (all fields + custom fields, relation fields resolved to labels) and CSV import via the standard import wizard.

Card → Deal detail page. Single-deal viewing/edits also available as Chat cards (`RecordCard`); an aggregate **Pipeline Snapshot** metric card (stage-by-stage value bars) is also available in Chat.

### Delivery — lens
**One urgency-sorted worklist** merging all in-flight Projects and Cycles (and their tasks): account, type, task-progress, due date / period, days-left, at-risk badge. Final-stretch and untouched work float to the top, mirroring the Monitor. Company-less ("internal") work groups under **Internal**. Boards offer Kanban and a compact list with a Sprint selector (Backlog is a first-class scope); compact density is remembered per browser and is the phone default. Every task shows its Task Number (e.g. `ACME-12`). A Task opens in a large `Dialog` over the board (deep-linked by `?task=<id>`; `/delivery/tasks/[id]` remains for shared links). Clicking a Project/Cycle → its detail page (tasks board, Timeline). Chat handles single-task and status questions ("what's overdue?") via cards; the lens is the cross-company scan.

### Artifacts (ADR-0094)
Editable documents the agent drafts from Workspace records, which the founder can edit or ask Chat to revise. The data in them is static: a refresh is a new revision. An agent revision stays pending, showing what changed, until a person accepts it. Access and sharing follow the Artifact access rule; a list never carries content. Deleted Artifacts go to their own Trash.

### Canon
The company's memory: **Overview** (leads with what needs review), **Pages**, **Facts**, **Graph** and **Activity**. Skills is the second tab of the same nav group.

### Skills — config page (page-first)
List of Skills (name, trigger type, last run, status). **Authoring is page-first** (config): a dedicated builder with **Trigger / Steps / Escalation / Authority** sections. Chat is an optional shortcut — "draft a Skill for me" returns a Draft-preview card that opens the builder pre-filled.

**Authority Level (per-Skill):** a permission matrix — Domain read/write toggles, Integration access, Action scope. New Domains/Integrations created after a Skill is saved are auto-denied; the founder gets an Inbox notification to grant access.

### Connectors — config page
`/integrations`. Each member connects their own mailbox; the Workspace sending account and Calendar are founder only.

## Settings — dedicated page, not Sheets

Reached from the profile menu. `/settings` is a full page with a grouped left nav defined in `settings-nav-items.ts`:

- **Workspace:** General, Your agent, Brand Voice, Monitor, Next Actions, Trash.
- **Team & access:** Members & access, Roles, Cross-Domain, Custom Fields (founder-only items are hidden from others).
- **Billing & analytics:** Billing, Analytics.
- **Personal:** Profile, Security, Usage, Notifications, MCP.

Every page is built from `SettingsPrimitives` (`SettingsPage`, `SettingsSection`, `SettingsRow`, `FounderOnly`, `SettingsSkeleton`); never hand-roll a settings card. Billing is priced in agent **credits** and leads with the plan summary and credits meter (ADR-0064..0067). Authority matrices live per-Skill inside the builder.

---

## Mobile-First Design (Apple HIG)

Mobile (≤ 428pt / ~768px) is the **primary, designed-first** breakpoint — not a degraded fallback of the desktop shell. Build the mobile screen, then scale the same components up for tablet/desktop. Follow Apple's Human Interface Guidelines for every native-feeling interaction: navigation, touch targets, gestures, typography, and motion — even though this is a web app (PWA-quality "feels native" is the bar).

### Navigation — bottom tab bar

- **Bottom tab bar**, fixed, safe-area aware, icon and short label: **Chat**, the first three visible nav groups (for a founder Today, Clients, Projects), **Search**, **More**. An **Ask** button floats above the bar and opens the agent; check it never covers a row's buttons.
- Active tab: `text-primary` icon and label; inactive tabs are `text-muted-foreground`. No new hue.
- Badge (unread count) on **Today**, not a standalone Inbox tab — dot or count on tabs with pending state, same `Badge` component and colours as desktop.
- **More** is a bottom `Sheet`: workspace switcher, a grid of the remaining groups (Artifacts, Canon, Connectors), **Inbox archive**, **Appearance**, then the profile menu entries.
- Tab bar never scrolls away; content scrolls under it with a bottom safe-area gutter so the last item is never obscured.

### Navigation — pushed pages, not the desktop rail

- No fixed sidebar on mobile. Drilling into a Company, Deal, Project, or Artifact **pushes** a new screen (native slide-in-from-right transition), with a **navigation bar** at top: back chevron + short title, matching HIG's navigation-stack pattern (not a breadcrumb trail).
- The nav bar back gesture (edge swipe-to-go-back) must work everywhere a page is pushed — never trap the user with only an in-content back button.
- **Search** is its own button in the tab bar. The agent opens full screen.

### Surfaces — modal vs. sheet vs. page, the HIG way

- **Modal (full-screen or centered):** quick confirmations, single-field edits, destructive-action confirms — dismiss via explicit Cancel/Done in a top bar, not swipe-only.
- **Sheet:** rises from the bottom, rounded top corners, a grabber handle, dismiss by swipe-down or a close control — used for config panels and quick record inspection, same as desktop `Sheet` scaled to full width.
- **Page:** anything long-form (Artifact editor, record detail, builders) is a pushed navigation-stack page, never a mobile modal — matches the desktop rule that record detail is a page, not a Sheet (ADR-0006).
- Never stack more than one modal/sheet at a time; a second action from within a sheet pushes a page instead of nesting another sheet.

### Touch, type, and motion

- **Touch targets ≥ 44×44pt** (HIG minimum) for every tappable control — buttons, row actions, tab bar items, close/back controls. Icon-only buttons get an invisible padded hit-area, not just a larger icon.
- **Dynamic Type–aware sizing:** base body text 17px equivalent (`text-base`), never below 13px for meaningful content; layouts must not clip or truncate at larger system font sizes — wrap, don't cut.
- **Safe areas everywhere:** respect the notch/Dynamic Island and home-indicator insets on every full-bleed screen (top nav bar, bottom tab bar, floating buttons, action sheets).
- **Native-feeling motion:** standard iOS easing/duration for push/pop and sheet present/dismiss; respect `prefers-reduced-motion`. No custom bouncy or novel gesture patterns — predictability over cleverness (HIG's core motion principle).
- **One primary action per screen**, thumb-reachable (bottom of screen or nav-bar trailing position), matching HIG's guidance to keep the common action within easy reach on a one-handed phone.

### Mobile-specific behaviour by surface

- **Chat** and **Today** are fully native-feeling and are the primary mobile experience — Today's interrupt strip, Needs-attention band, and inline Focus-list actions are what most sessions consist of.
- **Clients / Delivery / Artifacts (lenses):** desktop tables/Kanban become **scrollable card lists** on mobile — one record per row/card, tap → pushed detail page.
- **Pipeline:** a **list grouped by stage** (issue #145), not the Kanban — the board isn't mounted below `md`, and the board's pointer sensor never starts a drag from a touch pointer at any width. Each group is a collapsible sticky header (stage name, deal count, summed value) over rows showing title, company, days in stage, signal chips and a right-aligned `tabular-nums` value; rows keep the server-side attention order (ADR-0049) because they read the same per-stage queries as the board. A row's ⇄ button opens a bottom `Sheet` listing the view's stages (current one checked) plus Close as Won / Lost, which closes the sheet before any Won/Lost confirmation opens. Distinct empty states: no deals at all (New Deal), filtered to zero (Clear filters), and "No deals in this stage" inside an empty group. Tapping a row pushes the Deal page, whose `RecordHeader` shows a mobile nav bar (back chevron + title, edge swipe-back in the installed PWA).
- **Config (Settings, Skills, Connectors):** full-screen pushed pages with a nav-bar Save/Done.
- **Mobile data density:** filters fold into one **Filters** button, search and view toggles share a row, the top bar drops the duplicate page title, and a remembered-open Agent Panel does not cover the page on load.
- **Tablet (768–1024pt):** the sidebar reappears as a HIG-style compact/regular size-class split — tab bar collapses into a slim rail once there's room, following the same size-class logic as a native iPad app, not a hard breakpoint jump straight to the 240px desktop sidebar.

---

## UI/UX Standards

These apply across every surface, desktop and mobile, and take precedence over ad hoc per-feature decisions. Where a rule below and the mobile-first HIG rules above overlap for a mobile screen, the HIG rules win.

### Job-first pages
Every page serves one job the founder hired it for ("decide what's waiting", "move this deal"). If an element doesn't help that job, cut it; a metric that doesn't lead to an action is noise. One primary action per surface (page, dialog, card); everything else is secondary or in a "…" menu. The best interface is the one the founder doesn't notice. Full list: *Interaction principles* in `docs/design-system.md` (canonical; it wins over this file).

### Copy & language
Active voice, concise, action-oriented. Labels describe the action or outcome ("Send email", not "Submit"), not internal terminology. No passive voice, no ambiguous CTAs. One word per thing: the same action keeps the same verb everywhere (Delete vs Remove), and UI copy uses the `CONTEXT.md` glossary terms. Icon-only buttons carry a tooltip and an `aria-label`.

### Selection controls
Prefer simple checkboxes/radios for compact or repetitive choices. Use a card-based selector (icon + title + short description) only when the options are few, meaningful, and visual recognition genuinely helps (e.g. choosing a Skill trigger type) — don't card-ify every choice.

### Data representation
Pick the representation for how the data is actually consumed, not by default:
- **Table** — structured, comparable, sortable, bulk-actionable (desktop lenses).
- **List / card list** — lightweight scanning and navigation (all mobile lenses, Inbox, Artifacts).
- **Card grid** — visually distinct entities (Skills, Connectors).
- **Detail page** — complex records needing depth (Company hub, Deal/Project/Artifact detail).

### Colour & tags
Reserve colour for status/data (the `status-*` pills, chart series), the `primary` ink for actions and active state, and the stamp for Stamps only — per `docs/design-system.md`. Keep a colour's meaning identical everywhere it's used (a given status colour always means that status). Never encode meaning by colour alone — pair with a label or icon.

### Navigation & relationships
Every reference to another record is a link to its detail page (a Contact name on a Deal, a Company name on a Deal) — never inert text. Nav-bar back / breadcrumb context must always make "where am I" obvious.

### URL state
Filters, search, sort, tab, and pagination state live in the URL query string so a copied link reproduces the same view for another authorised user. Never put sensitive data in the URL.

### Tables (desktop) / lists (mobile)
Clear hover state on desktop rows; clear pressed state on mobile rows. Row actions (menu) never conflict with row/column navigation — a kebab menu's tap target is isolated from the row's own tap target. Consistent formatting for dates, numbers, currency, status. Only the columns/fields that help a decision — no filler.

### Pagination
Anything that grows with use is paged, never loaded whole: record tables use server pages (25, Prev/Next, count in the footer), Kanban columns load per stage with a cursor, and feeds use "Show more" with a "Showing N of total" line. Infinite scroll only where it's explicitly the better fit (the chat transcript, the Timeline).

### Progressive disclosure
Show the primary information and action first; group advanced/secondary options behind a clearly labelled expansion (e.g. Skill advanced Trigger conditions) rather than surfacing everything at once — but never hide information the user needs to make a decision just to look tidy.

### States & feedback
Every interactive surface accounts for: loading, empty, error, success, disabled, saving/saved, and permission-restricted. No silent failures — a failed send, save, or trigger always surfaces feedback (toast, inline error, or Inbox notification as appropriate). Successes are acknowledged too: nothing completes silently or leaves the user refreshing to check.

**Loading:** a wait over ~300ms shows a `Skeleton` shaped like the final content, or progress / a live status line for long jobs; never a blank region or a lone spinner. Toggles, drags and checkboxes update optimistically and roll back on failure.

**Errors:** say what happened, what is safe, and what to do next, in one or two plain sentences with a retry or fix action. No blame, no jargon, no codes in visible copy, and never lose what the user typed.

### Both themes — a shipping gate, not a nicety
Every new or changed surface is checked in **light and dark** before it ships. This is an acceptance criterion on UI work, not a follow-up. Styling through the semantic tokens makes it pass by default; the failure mode is always a raw colour class (`text-red-600`, `bg-amber-50`, a hard-coded hex in a CSS block) that has no dark value and silently renders wrong. If a surface needs a `dark:` override, that is a signal the component is using a raw colour — fix the colour, don't add the override.

### Forms
Group fields by task, not by schema. Validation errors appear next to the field they concern and never discard already-entered data. Primary action is visually obvious; optional/advanced fields are progressively disclosed. Use the shadcn `DatePicker` for all dates and `Select`/`Combobox` for fixed/searchable choices — never a native `<input type="date">` or `<select>` (see feedback memory: shadcn form controls).

### Actions & destructive operations
Primary action visually dominant; destructive actions (delete, disconnect Integration, remove Team member) are visually distinct (danger colour, separated placement) and require confirmation via `AlertDialog` (or a `Dialog`/mobile modal). Agent output never sends, deletes or overwrites without a human accept and always shows what it changed (ADR-0060). Prefer undo over an extra confirm step for low-risk reversible actions. The confirmation names the thing and the consequence, and its button repeats the verb ("Delete 3 tasks"); routine actions are never confirmed.

### Consistency
The same concept behaves the same way everywhere: a given status always renders in the same colour, entity names always link the same way, filters/pagination behave identically across every list, mobile pushed-page vs. sheet vs. modal choice is consistent for the same kind of task.

### Accessibility
Sufficient contrast on every token pairing; never colour-alone meaning; visible keyboard focus rings (desktop) and full VoiceOver-equivalent labelling on interactive elements (mobile); 44×44pt minimum touch targets; keyboard-operable dialogs/sheets/menus on desktop.

### Empty & first-use states
Distinguish "no data yet" (with a clear primary action to create the first one), "no search results", "filtered to zero" (with a visible "clear filters"), "no permission," and "error loading" — never one generic empty state for all of them. First-use is progressive: teach in place when a feature is first reached (one line, a tooltip), not with a forced tour. Multi-step flows (onboarding, imports, Sprint setup) show a step indicator or `Progress` and say what is next. Where the agent saved effort, show a real number from data, never an invented one.

### Designing for the first visit
The builder knows the maze; the founder doesn't. Review new flows as someone with no context: can they reach the result without help? Keep a visible way to report a problem (page and context captured automatically), and treat repeated clicks on a dead control or abandoned steps as bugs.

### Drive the work, don't only track it
Design for the person doing the Task, not only the founder or manager. Each screen should say what to do next and let the person do it there. For every feature ask: when something is stuck, late or waiting, does the product push it forward, or only record it? A list of statuses with no next step is unfinished.

### Detailing pass: walk every screen before it ships
Tests passing is not the end of UI work. Open each new or changed screen in the running app and use it:

- As a default Member (no Domain ticked) as well as the founder.
- At phone width and desktop, in light and dark.
- With nothing in it, with real data, and when a request fails or is refused.

Read the screen as a whole, not only the part that changed. Look for lines that contradict each other (a "day closed" message above open items), floating controls that cover buttons, and controls that don't use the shared components. Fix small findings in the same piece of work, with a test that fails first. Write down what could not be walked (no data, no access) so nobody takes it as checked.

### Speed details
Speed is part of the design. On first load:

- Fetch what a page needs together, and ask for the same data once. Don't add a request per card.
- Each API route starts cold on its own. Load heavy code (email rendering, image processing) only where it is used, never from a module every route imports, such as `auth`.
- Measure production before and after, with one cold visit and three warm ones. Report the numbers, including when nothing improved. A smaller bundle or fewer requests is not proof of a faster page.

---

## Billing State

Payments are **Razorpay** (ADR-0024 replaced Stripe). Pricing is credit-based across three feature-identical tiers (ADR-0051) — tiers differ in volume of agent work and seats, never in capability. There is no trial; ADR-0023 replaced it with a money-back guarantee.

Billing lives **in-app** at `/settings/billing` — the earlier "no in-app billing UI, redirect to a hosted page" rule no longer applies. That page shows credits remaining against the cycle allotment, a note that purchased credits never expire, and an itemised "what dpaperwork did for you this cycle" breakdown drawn from the credit ledger.

A persistent, non-dismissible banner appears atop every page in three distinct states. All three use the amber status treatment and link in-app, never to an external tab.

**1. Workspace paused** (`read_only` or `pending_payment`):

> "Your workspace is paused. Resolve billing to continue." [Manage Billing →]

**2. Credits exhausted — founder** (`active`, and included + purchased credits are zero):

> "AI usage limit reached for this cycle." [Upgrade →]

**3. Credits exhausted — team member:**

> "dpaperwork is paused — this workspace has used its monthly AI budget. Ask {founder name}."

The team member variant deliberately shows **no figure and no CTA** (US-MP15 / ADR-0032 Decision 15): a member sees the state and who to ask, never a spend number or an action they lack permission to take. This split is binding — do not surface the amount or an Upgrade button to a non-owner.

Credit exhaustion is a hard stop, not a silent degradation (ADR-0051 §5). Auto top-up is opt-in and off by default.

---

## Workspace Switching

From the workspace switcher dropdown at the top of the sidebar. Lists all Workspaces the user belongs to (active one checked); switching re-scopes Chat, Today, Monitor, and all Records instantly. "Create new Workspace" is the last item.
