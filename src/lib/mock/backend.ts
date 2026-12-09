import type {
  Card,
  CardPage,
  ConfigDraft,
  CriterionState,
  Engine,
  GateDecision,
  Kanban,
  MorningReview,
  Phase,
  SpecProgress,
  TimelineEntry,
  TimelineKind,
} from "../engine";
import { pageOf, seedBoard, type Rec } from "./seed";

const PHASES: Phase[] = ["inbox", "planning", "ready", "building", "proving", "review", "shipped"];

const clone = <T>(value: T): T => structuredClone(value);
const delay = <T>(value: T, ms = 90): Promise<T> => new Promise((resolve) => setTimeout(() => resolve(value), ms));
const nowSec = () => Math.floor(Date.now() / 1000);

/**
 * The in-browser stand-in for the Tauri engine, over a seeded in-memory board. It implements the
 * same `engine` surface, so the whole UI can be driven in a plain browser. Nothing is persisted.
 */
export function createMockEngine(): Engine {
  // `?demo=empty` starts from an empty board, to see the first-visit state.
  const empty = new URLSearchParams(location.search).get("demo") === "empty";
  const seed = empty ? { recs: [], readyOrder: [], nextId: 1 } : seedBoard(nowSec());
  const recs = new Map<number, Rec>(seed.recs.map((r) => [r.card.id, r]));
  let readyOrder = [...seed.readyOrder];
  let nextId = seed.nextId;
  let configs: ConfigDraft[] = [];

  const get = (id: number): Rec => {
    const r = recs.get(id);
    if (!r) throw new Error(`Card #${id} does not exist on this board`);
    return r;
  };
  const log = (r: Rec, kind: TimelineKind, text: string, delivered = true) => {
    r.timeline.push({ at: nowSec(), kind, text, delivered });
  };
  const place = (r: Rec, phase: Phase, status: Card["status"]) => {
    r.card.phase = phase;
    r.card.status = status;
    readyOrder = readyOrder.filter((id) => id !== r.card.id);
    if (phase === "ready") readyOrder.push(r.card.id);
  };
  const create = (partial: Omit<Card, "id" | "created_at">, over: Partial<Rec> = {}, fixedId?: number): Rec => {
    const id = fixedId ?? nextId++;
    const card: Card = { ...partial, id, created_at: nowSec() };
    const r: Rec = {
      card,
      criteria: [],
      timeline: [],
      plan: null,
      proving: null,
      pr: null,
      pending: null,
      gated: [],
      gateApproved: false,
      retro: null,
      carries: [],
      parent: null,
      ...over,
    };
    recs.set(id, r);
    if (card.phase === "ready") readyOrder.push(id);
    return r;
  };
  const cards = () => [...recs.values()].map((r) => r.card);

  // A running card keeps reporting progress, so the activity panel has something live to show.
  const progress = [
    "Editing src/components/Onboarding.tsx.",
    "Running the onboarding scenarios again.",
    "Fixing a failing assertion in the summary step.",
    "Re-running the checks.",
    "Writing the Proof screenshots.",
  ];
  let tick = 0;
  setInterval(() => {
    for (const r of recs.values()) {
      if (r.card.status !== "running" || r.card.phase !== "building") continue;
      log(r, { type: "run_progress" }, progress[tick % progress.length]);
    }
    tick += 1;
  }, 7000);

  const review = (): MorningReview => {
    const all = cards();
    const taken = new Set<number>();
    const pick = (test: (c: Card) => boolean) => {
      const list = all.filter((c) => !taken.has(c.id) && test(c));
      list.forEach((c) => taken.add(c.id));
      return list;
    };
    const needs_you = pick((c) => c.status === "needs_you");
    const failed = pick((c) => c.status === "failed");
    const inbox_ideas = pick((c) => c.phase === "inbox" && c.kind === "idea" && c.status === "idle");
    const ready = readyOrder.map((id) => recs.get(id)!.card).filter((c) => !taken.has(c.id) && c.phase === "ready");
    ready.forEach((c) => taken.add(c.id));
    const in_review = pick((c) => c.phase === "review" && c.status === "idle");
    const running = pick((c) => c.status === "running");
    return clone({ needs_you, failed, inbox_ideas, ready, running, in_review });
  };

  const unprovedOf = (r: Rec) => r.criteria.filter((c) => c.state === "pending" || c.state === "unproved");

  const engine: Engine = {
    runRetro: async (_repo, onlyIfDue) => {
      if (onlyIfDue) return delay(false, 10);
      const r = create(
        { title: `Retro: run on demand`, kind: "retro", phase: "review", status: "running" },
        { timeline: [{ at: nowSec(), kind: { type: "run_started" }, text: "The Retro agent is reading the board's records.", delivered: true }] },
      );
      setTimeout(() => {
        const first = [...recs.values()].find((x) => x.card.id === 15)?.retro;
        if (first) {
          r.retro = { ...clone(first), at: nowSec() };
          r.retro.proposals = r.retro.proposals.map((p) => ({ ...p, state: "proposed" as const, change: null, idea: null }));
        }
        place(r, "review", "needs_you");
        log(r, { type: "run_ended" }, "Retro report ready.");
      }, 2500);
      return delay(true);
    },
    approveProposal: async (retro, number) => {
      const r = get(retro);
      const p = r.retro?.proposals.find((x) => x.number === number);
      if (!p) throw new Error(`Proposal ${number} is not on Retro #${retro}`);
      p.state = "approved";
      if (p.target.type === "follow_up_idea") {
        const idea = create({ title: p.target.title, kind: "idea", phase: "inbox", status: "idle" }, {
          timeline: [{ at: nowSec(), kind: { type: "captured" }, text: `Captured from Retro #${retro}.`, delivered: true }],
        });
        p.idea = idea.card.id;
      }
      return delay(undefined);
    },
    rejectProposal: async (retro, number) => {
      const p = get(retro).retro?.proposals.find((x) => x.number === number);
      if (!p) throw new Error(`Proposal ${number} is not on Retro #${retro}`);
      p.state = "rejected";
      return delay(undefined);
    },
    shipRetroChanges: async (retro, repo) => {
      const r = get(retro);
      const todo = r.retro?.proposals.filter((p) => p.state === "approved" && p.change === null && p.idea === null && p.project === repo) ?? [];
      if (todo.length === 0) throw new Error("No approved changes are waiting for this project");
      const t = create({ title: `Retro changes: ${todo.length} approved`, kind: "ticket", phase: "building", status: "running" });
      todo.forEach((p) => (p.change = t.card.id));
      log(t, { type: "run_started" }, "Making the approved Retro changes in a worktree.");
      return delay(undefined);
    },
    planCard: async (card) => {
      const r = get(card);
      r.card.status = "running";
      log(r, { type: "run_started" }, "The planning agent started reading the repo.");
      setTimeout(() => {
        r.plan = {
          summary: "Read the affected modules, change them in two steps, and add a test for each criterion.",
          proof_kinds: ["behaviour_or_data"],
          pr_group: [card],
          state: "proposed",
          notes: r.plan?.notes ?? [],
          approved_at: null,
        };
        r.card.status = "needs_you";
        log(r, { type: "plan_drafted" }, "The planning agent drafted a plan.");
      }, 1800);
      return delay(undefined);
    },
    approvePlan: async (card) => {
      const r = get(card);
      if (!r.plan) throw new Error("This card has no plan to approve");
      r.plan.state = "approved";
      r.plan.approved_at = nowSec();
      place(r, "ready", "idle");
      log(r, { type: "plan_approved" }, "You approved the plan. The card is Ready.");
      return delay(undefined);
    },
    denyPlan: async (card, note) => {
      const r = get(card);
      if (!r.plan) throw new Error("This card has no plan to send back");
      r.plan.state = "denied";
      r.plan.notes.push(note || "(no note)");
      r.card.status = "idle";
      log(r, { type: "plan_denied" }, note ? `You sent the plan back: ${note}` : "You sent the plan back.");
      return delay(undefined);
    },
    moveInReady: async (card, direction) => {
      const i = readyOrder.indexOf(card);
      if (i < 0) throw new Error(`#${card} is not in Ready`);
      const j = direction === "up" ? i - 1 : i + 1;
      if (j < 0 || j >= readyOrder.length) return delay(undefined);
      [readyOrder[i], readyOrder[j]] = [readyOrder[j], readyOrder[i]];
      return delay(undefined, 40);
    },
    runBuilder: async () => {
      const started: number[] = [];
      for (const id of [...readyOrder]) {
        if (started.length >= 2) break;
        const r = get(id);
        place(r, "building", "running");
        log(r, { type: "run_started" }, `Building started in worktree card-${id}.`);
        log(r, { type: "run_progress" }, "Reading the plan and the affected files.");
        started.push(id);
      }
      return delay(started, 200);
    },
    runProving: async (card) => {
      const r = get(card);
      r.card.status = "running";
      log(r, { type: "proving_started" }, "Proving started: running the Checks.");
      setTimeout(() => {
        const number = (r.proving?.runs.length ?? 0) + 1;
        r.proving = r.proving ?? { runs: [], retries_used: 0, stopped: null, approved_unproved: [] };
        r.proving.runs.push({
          number,
          at: nowSec(),
          checks: [{ name: "build", command: "pnpm build", status: "passed", log: "", log_tail: "" }],
          proofs: [],
          passed: true,
          explanation: null,
        });
        r.proving.stopped = null;
        r.card.status = "needs_you";
        log(r, { type: "proving_passed" }, `Proving run ${number} passed.`);
      }, 1500);
      return delay(undefined);
    },
    sendToReview: async (card, approveUnproved) => {
      const r = get(card);
      const unproved = unprovedOf(r);
      if (unproved.length > 0 && !approveUnproved) {
        throw new Error(`Criteria ${unproved.map((c) => c.number).join(", ")} are not proved. Approve sending them anyway.`);
      }
      if (unproved.length > 0) log(r, { type: "unproved_approved" }, `You approved criteria ${unproved.map((c) => c.number).join(", ")} without proof.`);
      place(r, "review", "idle");
      log(r, { type: "moved", from: "proving", to: "review", by: "founder" }, "Sent to Review by you.");
      return delay(undefined);
    },
    openPullRequest: async (card) => {
      const r = get(card);
      const id = nextId++;
      const review = create(
        { title: `Pull request #${id}: ${r.card.title}`, kind: "review", phase: "review", status: "idle" },
        {
          carries: [card],
          pr: {
            number: id,
            url: `https://github.com/acme/factory-demo/pull/${id}`,
            branch: `board/card-${card}`,
            base: "main",
            draft: true,
            lead: card,
            tickets: [card],
            updates: 0,
          },
        },
        id,
      );
      r.pr = review.pr;
      log(r, { type: "pull_request_opened" }, `Draft pull request #${id} opened.`);
      return delay(undefined);
    },
    updatePullRequest: async (card) => {
      const r = get(card);
      if (!r.pr) throw new Error("This card has no pull request yet");
      r.pr.updates += 1;
      log(r, { type: "pull_request_updated" }, `Pull request #${r.pr.number} updated after a rework.`);
      return delay(undefined);
    },
    approveMergeGate: async (card) => {
      const r = get(card);
      r.gateApproved = true;
      log(r, { type: "merge_gate_approved" }, "You approved the gated paths for merging.");
      return delay(undefined);
    },
    mergePullRequest: async (card) => {
      const r = get(card);
      if (!r.pr) throw new Error("This card has no pull request");
      if (r.gated.length > 0 && !r.gateApproved) {
        log(r, { type: "merge_refused" }, "GitHub refused the merge: required status check has not passed.");
        return delay([{ type: "merge_refused", reason: "Required status check has not passed." }]);
      }
      place(r, "shipped", "idle");
      log(r, { type: "pull_request_merged" }, `Merged pull request #${r.pr.number}.`);
      for (const id of r.carries) {
        const t = recs.get(id);
        if (t) {
          place(t, "shipped", "idle");
          log(t, { type: "pull_request_merged" }, `Merged with pull request #${r.pr.number}.`);
        }
      }
      return delay([{ type: "pull_request_merged" }]);
    },
    proofBytes: async () => delay(null, 10),
    proofText: async (_card, _run, name) => delay(`$ ${name}\n(demo data: the full log is not stored)`, 10),
    cardPage: async (card) => {
      const r = get(card);
      const page: CardPage = pageOf(r);
      page.carries = r.carries.map((id) => get(id).card);
      return delay(clone(page), 110);
    },
    decideGate: async (card, _repo, decision: GateDecision) => {
      const r = get(card);
      if (!r.pending) throw new Error("Nothing is waiting for a decision on this card");
      r.pending = null;
      if (decision.type === "deny") {
        r.card.status = "idle";
        log(r, { type: "gate_decision" }, `You denied it: ${decision.note || "no note"}`);
      } else {
        r.card.status = "running";
        log(r, { type: "gate_decision" }, decision.type === "approve_once" ? "You approved it once. The run resumes." : "You approved it for this card. The run resumes.");
      }
      return delay(undefined);
    },
    addComment: async (card, text) => {
      log(get(card), { type: "comment" }, text, false);
      return delay(undefined);
    },
    setCriterion: async (card, number, state: CriterionState, evidence) => {
      const c = get(card).criteria.find((x) => x.number === number);
      if (!c) throw new Error(`Criterion ${number} does not exist`);
      c.state = state;
      c.evidence = evidence;
      log(get(card), { type: "criterion_updated" }, `Criterion ${number} is now ${state.replace("_", " ")}.`);
      return delay(undefined);
    },
    pendingConfigs: async () => delay(clone(configs), 30),
    proposeConfig: async (repo) => {
      configs = [
        {
          repo,
          text: '[project]\nname = "factory-demo"\n\n[checks]\nbuild = "pnpm build"\ntest = "cargo test"\n\n[merge]\nmethod = "squash"\n',
          notes: ["Found a build script and a test script.", "No CI config found; Checks are read from package.json."],
        },
      ];
      return delay(undefined);
    },
    approveConfig: async (repo) => {
      configs = configs.filter((c) => c.repo !== repo);
      return delay(undefined);
    },
    morningReview: async () => delay(review(), 120),
    kanban: async () => {
      const all = cards();
      const k: Kanban = {
        columns: PHASES.map((phase) => ({
          phase,
          cards: phase === "ready" ? readyOrder.map((id) => get(id).card).filter((c) => c.phase === "ready") : all.filter((c) => c.phase === phase),
        })),
        need_you: all.filter((c) => c.status === "needs_you").length,
      };
      return delay(clone(k), 120);
    },
    timeline: async (card): Promise<TimelineEntry[]> => delay(clone(get(card).timeline), 40),
    moveCard: async (card, to) => {
      const r = get(card);
      if (r.card.phase === to) return delay(undefined, 30);
      if (r.card.kind === "idea" && PHASES.indexOf(to) > PHASES.indexOf("planning")) {
        const text = `#${card} is an idea. Promote it to a ticket with criteria before it moves past Planning.`;
        log(r, { type: "move_refused", from: r.card.phase, to, by: "founder", reason: text }, `Refused: ${text}`);
        throw new Error(text);
      }
      const from = r.card.phase;
      place(r, to, to === "inbox" || to === "ready" || to === "review" || to === "shipped" ? "idle" : r.card.status === "running" ? "idle" : r.card.status);
      log(r, { type: "moved", from, to, by: "founder" }, `Moved from ${from} to ${to} by you.`);
      return delay(undefined, 60);
    },
    specs: async () => {
      const out: SpecProgress[] = [...recs.values()]
        .filter((r) => r.card.kind === "spec")
        .map((spec) => {
          const kids = [...recs.values()].filter((r) => r.parent === spec.card.id).map((r) => r.card);
          return {
            id: spec.card.id,
            title: spec.card.title,
            shipped: kids.filter((c) => c.phase === "shipped").length,
            total: kids.length,
            children: kids,
          };
        });
      return delay(clone(out), 100);
    },
    promoteToTicket: async (card, criteria) => {
      const r = get(card);
      r.card.kind = "ticket";
      place(r, "planning", "idle");
      r.criteria = criteria.map((text, i) => ({ number: i + 1, text, state: "pending", evidence: null }));
      log(r, { type: "promoted" }, `Promoted to a ticket with ${criteria.length} criteria.`);
      return delay(undefined);
    },
    captureIdea: async (title) => {
      const r = create({ title: title.trim(), kind: "idea", phase: "inbox", status: "idle" });
      log(r, { type: "captured" }, `Captured: ${r.card.title}`);
      return delay(undefined, 150);
    },
    connectRepo: async () => delay(undefined),
    sync: async () => delay(undefined),
  };
  return engine;
}
