import type { AgentChoice, OrchestratorState } from "@/lib/engine";

/**
 * The demo Orchestrator: a turn takes a moment, then records what it would do next on one card.
 * `decide` does the recording and says whether there was a card to record it on.
 */
export function createOrchestrator(decide: () => void) {
  // What the demo's adapter reports; the real one asks each agent's command.
  const choices: AgentChoice[] = [{ id: "claude", name: "Claude", models: ["opus", "sonnet", "haiku"], installed: true, signed_in: true }];
  const state: OrchestratorState = { settings: { agent: "claude", models: {} }, enabled: false, repo: null, working: false, failure: null, last_turn_at: null };
  let timer: ReturnType<typeof setTimeout> | undefined;
  const copy = async () => ({ ...state });

  const turn = () => {
    state.working = true;
    timer = setTimeout(() => {
      decide();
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
        state.working = false;
      } else if (!state.working) turn();
      return copy();
    },
    wake: async () => {
      if (!state.enabled) throw new Error("The Orchestrator is off. Fix: turn it on first.");
      if (state.working) throw new Error("The Orchestrator is already working. Fix: wait for it to finish.");
      turn();
      return copy();
    },
    /** You answered or commented: it wakes at once, unless it is already looking. */
    hear: () => {
      if (state.enabled && !state.working) turn();
    },
    status: copy,
    agents: async () => choices.map((c) => ({ ...c, models: [...c.models] })),
    setAgent: async (agent: string) => {
      if (!choices.some((c) => c.id === agent)) throw new Error(`The board cannot run an agent called ${agent}. Fix: pick one listed in Settings.`);
      state.settings = { ...state.settings, agent };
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
