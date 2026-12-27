import type { AgentChoice, Effort, OrchestratorMessage, OrchestratorState, OrchestratorStatus } from "@/lib/engine";

/**
 * The demo Orchestrator: a turn takes a moment, then records what it would do next on one card.
 * `decide` does the recording and says whether there was a card to record it on.
 */
export function createOrchestrator(decide: () => void, stuck: () => string[], paused: () => boolean, answer: (text: string, card: number | null) => Promise<{ steps: string[]; text: string }>) {
  // What the demo's adapter reports; the real one asks each agent's command.
  const choices: AgentChoice[] = [{ id: "claude", name: "Claude", models: ["opus", "sonnet", "haiku"], efforts: ["low", "medium", "high", "xhigh", "max"], installed: true, signed_in: true }];
  // `?demo=noagent`: Claude Code is not installed (nor GitHub signed in); it turns up, then is signed in, some seconds later.
  // `?demo=agentsignedout`: it is there and signed in some seconds later.
  const demo = new URLSearchParams(location.search).get("demo");
  if (demo === "noagent" || demo === "agentsignedout") {
    Object.assign(choices[0], { installed: demo === "agentsignedout", signed_in: false });
    setTimeout(() => (choices[0].installed = true), 12_000);
    setTimeout(() => (choices[0].signed_in = true), 24_000);
  }
  const state: Omit<OrchestratorState, "status"> = {
    settings: { agent: "claude", models: {}, effort: null, daily_limit_usd: null },
    enabled: false,
    repo: null,
    working: false,
    failure: null,
    last_turn_at: null,
    messages: [] as OrchestratorMessage[],
  };
  const say = (from: OrchestratorMessage["from"], kind: OrchestratorMessage["kind"], text: string, card: number | null = null) =>
    state.messages.push({ id: state.messages.length + 1, at: Math.floor(Date.now() / 1000), from, kind, text, card });
  const listeners = new Set<(text: string) => void>();
  const step = (text: string) => listeners.forEach((cb) => cb(text));
  // Counts up when an answer is stopped, so a late one is dropped.
  let talk = 0;
  // What one demo turn costs, and what it has spent today (the demo's day never rolls over).
  const TURN_COST = 0.12;
  let spentToday = 0;
  let spentTotal = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const limit = () => state.settings.daily_limit_usd;
  const limitReached = () => limit() !== null && spentToday >= (limit() as number);
  const status = (): OrchestratorStatus => {
    let kind: OrchestratorStatus["state"] = "waiting";
    let reason: string | null = null;
    if (state.working) kind = "working";
    else if (!state.enabled) [kind, reason] = ["stopped", "It is switched off."];
    else if (paused()) [kind, reason] = ["paused", "Claude's usage limit is reached. It carries on by itself when the limit resets."];
    else if (limitReached()) [kind, reason] = ["stopped", `It reached its daily limit of $${(limit() as number).toFixed(2)} and stops until tomorrow. Fix: raise the limit in Settings to carry on today.`];
    else if (state.failure) [kind, reason] = ["stopped", state.failure];
    const can_wake = state.enabled && !state.working && !paused() && !limitReached();
    return { state: kind, reason, can_wake, spend_today_usd: spentToday, spend_total_usd: spentTotal, daily_limit_usd: limit() };
  };
  const copy = async (): Promise<OrchestratorState> => ({ ...state, messages: [...state.messages], status: status() });

  const turn = () => {
    if (paused()) return;
    state.working = true;
    timer = setTimeout(() => {
      decide();
      spentToday += TURN_COST;
      spentTotal += TURN_COST;
      state.working = false;
      state.last_turn_at = Math.floor(Date.now() / 1000);
    }, 1500);
  };

  return {
    set: (repo: string, enabled: boolean) => {
      state.enabled = enabled;
      state.repo = repo;
      if (!enabled) {
        clearTimeout(timer);
        talk++;
        state.working = false;
      } else if (!state.working && !limitReached()) turn();
      return copy();
    },
    wake: async () => {
      if (!state.enabled) throw new Error("The Orchestrator is off. Fix: turn it on first.");
      if (state.working) throw new Error("The Orchestrator is already working. Fix: wait for it to finish.");
      if (limitReached()) throw new Error(status().reason as string);
      turn();
      return copy();
    },
    /** You answered or commented: it wakes at once, unless it is already looking. */
    hear: () => {
      if (state.enabled && !state.working) turn();
    },
    /** Answered also while it is off. The demo keeps a message that says "from now on". */
    send: async (text: string, card: number | null) => {
      if (!text.trim()) throw new Error("The message is empty. Fix: write something first.");
      if (limitReached()) throw new Error(status().reason as string);
      say("founder", /^from now on/i.test(text.trim()) ? "instruction" : "message", text.trim(), card);
      clearTimeout(timer);
      state.working = true;
      const mine = ++talk;
      const wait = () => new Promise((r) => setTimeout(r, 900));
      void (async () => {
        await wait();
        if (mine !== talk) return;
        const { steps, text: reply } = await answer(text.trim(), card);
        for (const line of steps) {
          if (mine !== talk) return;
          step(line);
          await wait();
        }
        if (mine !== talk) return;
        say("orchestrator", "reply", reply);
        spentToday += TURN_COST;
        spentTotal += TURN_COST;
        state.working = false;
        state.last_turn_at = Math.floor(Date.now() / 1000);
      })();
      return copy();
    },
    dropInstruction: async (id: number) => {
      state.messages = state.messages.map((m) => (m.id === id ? { ...m, kind: "message" as const } : m));
      return copy();
    },
    stop: async () => {
      if (state.working) {
        talk++;
        clearTimeout(timer);
        state.working = false;
        say("orchestrator", "reply", "Stopped.");
      }
      return copy();
    },
    onStep: (cb: (text: string) => void) => {
      listeners.add(cb);
      return () => void listeners.delete(cb);
    },
    askStuck: async () => {
      say("founder", "ask", "What is stuck, and why?");
      const lines = stuck();
      say("orchestrator", "reply", lines.length === 0 ? "Nothing is stuck." : `${lines.length} stuck. ${lines.join(" | ")}`);
      if (state.enabled && !state.working) turn();
      return copy();
    },
    status: copy,
    findAgents: async () => (await new Promise((r) => setTimeout(r, 400)), { ready: choices.some((c) => c.installed && c.signed_in), agents: structuredClone(choices), not_yet: ["OpenCode"] }),
    agents: async () => choices.map((c) => ({ ...c, models: [...c.models] })),
    setAgent: async (agent: string) => {
      if (!choices.some((c) => c.id === agent)) throw new Error(`The board cannot run an agent called ${agent}. Fix: pick one listed in Settings.`);
      state.settings = { ...state.settings, agent };
      return copy();
    },
    setLimit: async (usd: number | null) => {
      if (usd !== null && !(usd > 0)) throw new Error("The daily limit must be more than zero. Fix: type an amount in dollars, or clear it for no limit.");
      state.settings = { ...state.settings, daily_limit_usd: usd };
      return copy();
    },
    setEffort: async (effort: Effort | null) => {
      state.settings = { ...state.settings, effort };
      return copy();
    },
    setModel: async (agent: string, model: string) => {
      const name = model.trim();
      if (name.startsWith("-") || /\s/.test(name)) throw new Error(`"${name}" is not a model name. Fix: type the name as the agent spells it, with no spaces.`);
      const models = { ...state.settings.models };
      if (name) models[agent] = name;
      else delete models[agent];
      state.settings = { ...state.settings, models };
      return copy();
    },
  };
}
