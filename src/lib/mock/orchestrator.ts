import type { OrchestratorState } from "@/lib/engine";

/**
 * The demo Orchestrator: a turn takes a moment, then records what it would do next on one card.
 * `decide` does the recording and says whether there was a card to record it on.
 */
export function createOrchestrator(decide: () => void) {
  const state: OrchestratorState = { enabled: false, repo: null, working: false, failure: null, last_turn_at: null };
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
    status: copy,
  };
}
