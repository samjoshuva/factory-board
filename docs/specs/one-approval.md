# One approval for a whole piece of work

Status: approved by the founder 2026-12-31. Step 1 of the [order of building](#order-of-building) is built; steps 2 to 4 are not.

A person hands over a big piece of work, reads one plan, approves once, and gets it back finished. Factory stops them only for a real decision or a risky change.

## What happened before

Factory can already split a big card into 2 to 8 Tickets. Four things stop that from delivering the whole:

| Today | Effect |
| --- | --- |
| Each new Ticket waits for its own plan and its own approval | 8 Tickets are 8 more approvals |
| A new Ticket carries only its title and criteria | Its agent gets the person's whole text, but not what the plan worked out for that Ticket |
| Tickets are put in order only when they are in different Codebases | In one Codebase, a Ticket can start before the one it needs |
| Nothing checks the whole at the end | Every part can pass and the result still not do the job |

## How it would work

```mermaid
flowchart LR
  A[You write what you want] --> B[Factory reads the repo<br/>and drafts one plan]
  B --> C{You read one page}
  C -->|Change this| B
  C -->|Approve once| D[Tickets run in order]
  D --> E[The whole is checked]
  E --> F[Done: one summary]
  D -.->|only a real decision<br/>or a risky change| G[You]
  G -.-> D
```

### 1. One plan

The plan for a big card has:

- the Tickets, in order, and which waits for which;
- for each Ticket: what to build in plain words, its criteria, and the proof of each;
- the decisions the plan makes, and the questions only the person can answer, asked now and not later;
- which Tickets touch protected files, so the person knows where it will stop;
- what "finished" means for the whole;
- a spending limit for the whole.

The whole text goes to every Ticket's agent, with the approved plan and that Ticket's own part of it. Marking the Tickets that touch protected files, and the spending limit, come with step 3.

### 2. One approval

Approving creates the Tickets and approves all of them. Questions must be answered first. The proof is tried on the base branch, as it is for a single plan today.

### 3. Each Ticket plans itself again just before it starts

A plan written on the first day is wrong by the fifth Ticket, because the code has moved. So each Ticket gets a short plan of its own against the code as it is then. The board, not an agent, decides if it may start:

```mermaid
flowchart TD
  A[Ticket's turn] --> B[Short plan against today's code]
  B --> C{Same criteria?<br/>Proof as strong?<br/>No new decision?<br/>Proof can run?}
  C -->|All yes| D[Build]
  C -->|Any no| Q[Ask you that one thing]
  Q --> D
  D --> E[Checks, proof, reviewer]
  E -->|A fault| D
  E -->|Same fault twice| Q
  E -->|All proved| F{Protected files<br/>changed?}
  F -->|No| G[Merged by the board]
  F -->|Yes| H[You approve the merge]
  G --> N[Next Ticket]
  H --> N
```

The person's approval covers what they read. Anything beyond it comes back to them. Agents still never approve or merge.

### 4. One stop does not stop everything

A Ticket that waits holds only the Tickets that need it. The others go on.

### 5. The whole is checked

After the last Ticket, "finished" is proved on the base branch like any other criteria. What fails becomes one more Ticket inside the same approval, at most twice, and then a question.

## When it stops for you

| It stops | It does not stop |
| --- | --- |
| A question only you can answer | Starting the next Ticket |
| Protected files: database, sign-in, access, payments, Factory's own rules | A failed Check, the first times |
| The same fault twice | A reviewer's note |
| A criterion only a person can judge | A plan that stays within what you approved |
| The spending limit | Your Claude usage limit: it waits and goes on |

## Choices for the founder

| Choice | Proposed | Instead |
| --- | --- | --- |
| Where Tickets go | Each merges into the base branch when proved. The plan orders them so the product works after each, and turns the new thing on last | All on one shared branch, merged once at the end. Built before ([ADR 0015](../adr/0015-a-spec-runs-as-its-own-cards.md)) and dropped: very large pull requests, and its own set of rules |
| Merging | Needs **Merge when proved**. Without it, each Ticket waits for a merge | |
| Spending limit | Shown on the plan and required | No limit |

## What does not change

Parts stay ordinary cards, each with its own proof and review, and the parent finishes with the last. There is no new kind of run and no shared branch. It works without GitHub. A small card works as it does now.

## Order of building

Each step is useful by itself.

1. **Approve once.** Tickets keep the full text, get their order, and start with no second approval. Until step 2, each is built from the plan approved for it. The proof of a split across several Codebases is not tried before approval.
2. **Plan again before each start,** with the board's rule for going ahead.
3. **The whole:** what is running, what waits and why, the spending limit, all in one place on the parent.
4. **The last check** of the whole.

## Done when

The dpaperwork Playbooks spec goes from one approval to finished, and every stop on the way was a question, a protected file or a real fault. Failed proofs and failures after merge do not rise.

## Risks

- **A wrong plan is wrong many times over.** The page must be short enough to be read, and work stops at the first Ticket that departs from it.
- **The planner says there is no new decision when there is.** The board compares criteria and proof itself, but it cannot see a decision nobody wrote down. The reviewer gets the approved decisions and is the second look.
- **A spec that is too big.** Above 8 Tickets the plan covers a first part and says what it leaves out.
