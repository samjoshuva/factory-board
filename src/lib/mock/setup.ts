import { addCheck } from "@/lib/mock/blueprintFile";
/**
 * The demo's stand-in for the engine's setup: a draft that takes a few seconds, a summary read from
 * the drafted files, and nothing in the Project before it is accepted. The draft itself is a fixed
 * example, since no agent runs in a browser. `?demo=setuperror` makes the first draft fail.
 */
import type { PhaseCommands, SetupFile, SetupNews, SetupView, WayOfWorking, BlueprintOutline } from "@/lib/engine";
import { configOutline } from "./config";

interface Board {
  templates: { id: string; text: string; skills: { name: string; text: string }[] }[];
  outlineOf: (text: string, drafted?: Record<string, string>) => BlueprintOutline;
  commandsOf: (text: string) => PhaseCommands[];
  /** A file of the Project, or null when it is not there. */
  read: (path: string) => string | null;
  write: (path: string, text: string) => Promise<void>;
  approve: (commands: PhaseCommands[]) => void;
  defaultBlueprint: () => string;
  defaultConfig: string;
  hasGit: () => boolean;
}

const STEPS = ["Reading README.md", "Reading package.json", "Looking at the last commits", "Writing the steps", "Writing the skills"];
const STEP_MS = 900;
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** What the demo drafts for a folder without Git: work that is saved to a folder. */
const FOLDER_BLUEPRINT = `version = 2

[blueprints.document]
labels = ["document"]
deliver = "folder"

[[blueprints.document.steps]]
name = "Draft"
do = "Turn the brief on the card into a finished document."
check = ["It answers the brief"]
`;

export function createSetup(board: Board) {
  const listeners = new Set<(news: SetupNews) => void>();
  const tell = (news: SetupNews) => listeners.forEach((l) => l(news));
  type Draft = Omit<SetupView, "way" | "files" | "problems">;
  let draft = null as Draft | null;
  let files: Record<string, string> = {};
  let run = 0;
  let failNext = new URLSearchParams(location.search).get("demo") === "setuperror";

  const way = (text: string | null, config: string | null, drafted: Record<string, string> = {}): WayOfWorking => {
    const blueprint = text ?? board.defaultBlueprint();
    const c = config === null ? null : configOutline(config).values;
    const alone: string[] = [];
    const reach: string[] = [];
    if (c) {
      if (c.autopilot.build_ready_issues) alone.push(`Builds an issue or Task labelled ${c.autopilot.ready_label?.trim() || "ready-for-agent"} that has acceptance criteria, with no plan for you to approve.`);
      if (c.autopilot.open_pull_request) alone.push("Opens the draft pull request once the checks pass.");
      if (c.autopilot.merge_when_proved) alone.push("Merges what is fully proved, reviewed and clear, without waiting for you.");
      if (c.limits.concurrency > 1) alone.push(`Works on up to ${c.limits.concurrency} cards at the same time.`);
      alone.push(
        c.limits.retries === 0
          ? "Stops and asks you as soon as a check fails."
          : c.limits.retries === 1
            ? "Tries once more after a failed check, then stops and asks you."
            : `Tries again up to ${c.limits.retries} times after a failed check, then stops and asks you.`,
      );
      if (c.limits.cost_usd_per_card !== null) alone.push(`Stops a card that has cost $${c.limits.cost_usd_per_card.toFixed(2)}.`);
      if (c.gates.outward_allow.length) reach.push(`Agents may reach these sites without asking: ${c.gates.outward_allow.join(", ")}.`);
      reach.push(c.sandbox.agent === "docker" ? "Agents do their writing inside a Docker sandbox." : "Agents and commands run directly on this machine, with your own access.");
    }
    return {
      outline: { ...board.outlineOf(blueprint, drafted), on_disk: text !== null },
      set_up: text !== null || config !== null,
      base_branch: c?.repo.base_branch || null,
      prepare: c?.worktree.setup ?? [],
      checks: c?.checks ?? [],
      alone,
      reach,
      commands: board.commandsOf(blueprint),
    };
  };

  /** The files as they would be, the Project's own where the draft leaves them alone. */
  const at = (path: string) => files[path] ?? board.read(path);

  const view = (): SetupView | null => {
    if (!draft) return null;
    const changed: SetupFile[] = Object.entries(files)
      .filter(([path, text]) => board.read(path) !== text)
      .map(([path, text]) => ({ path, text, before: board.read(path) }));
    const read = Object.keys(files).length ? way(at("blueprint.toml"), at("project.toml"), files) : null;
    return { ...draft, way: read, files: changed, problems: read?.outline.problems ?? [] };
  };

  const fromTemplate = (id: string) => {
    const t = board.templates.find((x) => x.id === id);
    if (!t) throw new Error(`there is no template "${id}".`);
    const out: Record<string, string> = { "blueprint.toml": t.text };
    for (const s of t.skills) {
      const path = `.claude/skills/${s.name}/SKILL.md`;
      if (board.read(path) === null) out[path] = s.text;
    }
    if (board.read("project.toml") === null && board.hasGit()) out["project.toml"] = board.defaultConfig;
    return out;
  };

  /** A change adds what was asked to the last step, so it shows in the summary and the files. */
  const revise = (words: string) => {
    const now = at("blueprint.toml") ?? board.defaultBlueprint();
    const sentence = words.trim().replace(/\s+/g, " ");
    const next = addCheck(now, sentence);
    return { ...files, "blueprint.toml": next };
  };

  const simulate = async (repo: string, words: string) => {
    const mine = ++run;
    for (const text of STEPS) {
      await wait(STEP_MS);
      if (run !== mine) return;
      tell({ type: "progress", text });
    }
    if (!draft) return;
    if (failNext) {
      failNext = false;
      draft = { ...draft, state: "failed", failure: "Claude Code stopped before it finished: the connection was lost. Fix: check you are online, then try again." };
      return tell({ type: "changed" });
    }
    const first = !board.read("blueprint.toml") && !files["blueprint.toml"];
    files = !first ? revise(words) : board.hasGit() ? fromTemplate("software") : { "blueprint.toml": FOLDER_BLUEPRINT };
    draft = {
      ...draft,
      repo,
      number: draft.number + 1,
      state: "ready",
      words: [...draft.words, words],
      asked: null,
      failure: null,
      cost_usd: draft.cost_usd + 0.31,
      summary: first
        ? "This is the demo's fixed example, not a reading of what you wrote. In the app, Claude Code says here how it turned your words into steps and what it was unsure about."
        : "This is demo data. Your change was added to what the finished work must hold.",
    };
    tell({ type: "changed" });
  };

  const engine = {
    wayOfWorking: async () => {
      await wait(80);
      return way(board.read("blueprint.toml"), board.read("project.toml"));
    },
    setupView: async () => {
      await wait(40);
      return structuredClone(view());
    },
    draftSetup: async (folder: string, words: string) => {
      if (!words.trim()) throw new Error("there is nothing to go on. Fix: say how you work in a sentence or two.");
      if (draft?.state === "drafting") throw new Error("a setup is being drafted already. Fix: wait for it, or stop it.");
      draft = { ...(draft ?? { repo: folder, number: 0, words: [], summary: "", notes: [], cost_usd: 0 }), state: "drafting", asked: words.trim(), failure: null };
      void simulate(folder, words.trim());
      tell({ type: "changed" });
    },
    stopSetup: async () => {
      if (draft?.state !== "drafting") return false;
      run++;
      draft = { ...draft, state: "failed", failure: "You stopped it before it finished." };
      tell({ type: "changed" });
      return true;
    },
    acceptSetup: async (_repo: string, number: number) => {
      const shown = view();
      if (!shown || shown.state === "drafting" || shown.number !== number) throw new Error("the setup changed since it was shown. Fix: read it again, then accept it.");
      if (shown.problems.length) throw new Error(`the setup cannot be used yet. ${shown.problems.join(" ")}`);
      await wait(150);
      for (const f of shown.files) await board.write(f.path, f.text);
      if (shown.way) board.approve(shown.way.commands);
      draft = null;
      files = {};
      tell({ type: "changed" });
      return undefined;
    },
    discardSetup: async () => {
      run++;
      draft = null;
      files = {};
      tell({ type: "changed" });
      return undefined;
    },
  };

  return {
    engine,
    way,
    subscribe: (cb: (news: SetupNews) => void) => {
      listeners.add(cb);
      return () => void listeners.delete(cb);
    },
  };
}
