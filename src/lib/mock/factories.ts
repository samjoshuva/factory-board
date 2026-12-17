/**
 * The demo's stand-in for the engine's `Factories`: the new-factory draft, read into files and
 * commands, and nothing "written" before Create. It follows the engine's rules (a step needs the
 * steps before it, a change clears the review, two Codebases each say what they own) so the
 * flow can be exercised in a plain browser.
 */
import type { DraftCodebase, DraftSetup, FactoryEvent, SetupNews, PhaseCommands, DraftFile, DraftStep, DraftView, FactoryCommand, FactoryDraft, FactorySummary, WayOfWorking } from "@/lib/engine";
import { DRAFT_STEPS } from "@/lib/engine";

interface Deps {
  templates: { id: string; text: string; skills: { name: string; text: string }[] }[];
  way: (workflow: string | null, config: string | null, drafted?: Record<string, string>) => WayOfWorking;
  defaultConfig: string;
  /** The board starts empty (a first visit). */
  empty: boolean;
  /** Put a file in the demo board's Project. */
  write: (path: string, text: string) => Promise<void>;
  approve: (commands: PhaseCommands[]) => void;
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const fail = (text: string): never => {
  throw new Error(text);
};

const blank = (): FactoryDraft => ({
  start: { type: "scratch" },
  step: "home",
  home: null,
  name: "",
  description: "",
  codebases: [],
  template: null,
  source: null,
  reviewed: null,
});

const has = (d: FactoryDraft, step: DraftStep): boolean => {
  switch (step) {
    case "start":
      return true;
    case "home":
      return !!d.home?.folder.trim();
    case "factory":
      return !!d.name.trim() && d.codebases.length > 0;
    case "workflow":
      return d.template !== null;
    case "source":
      return d.source !== null;
    case "review":
      return d.reviewed !== null;
  }
};

const LABEL: Record<DraftStep, string> = {
  start: "Start",
  home: "Home",
  factory: "The Factory's name and Codebases",
  workflow: "The Workflow",
  source: "The Source",
  review: "The review",
};

const q = (s: string) => JSON.stringify(s);

const STEPS = ["Reading the first Codebase", "Reading the next Codebase", "Looking at each one's scripts", "Writing the phases", "Writing the instructions"];
const STEP_MS = 800;

/** The Workflow said in words: what the demo's fixed draft holds. No agent runs in a browser. */
interface Words extends DraftSetup {
  text: string;
}

export function createFactories(deps: Deps) {
  let draft: FactoryDraft | null = null;
  /** The words draft, kept apart from the draft as the engine keeps it inside it. */
  let words: Words | null = null;
  let run = 0;
  let failNext = new URLSearchParams(location.search).get("demo") === "setuperror";
  const listeners = new Set<(news: SetupNews) => void>();
  const tell = (news: SetupNews) => listeners.forEach((l) => l(news));
  let created = false;
  const made: FactorySummary[] = [];

  // `?demo=newfactory`: a draft part way, at the Workflow step.
  if (new URLSearchParams(location.search).get("demo") === "newfactory") {
    draft = {
      ...blank(),
      step: "workflow",
      home: { type: "local", folder: "/Users/demo/factories/issue-tracker" },
      name: "Issue tracker factory",
      description: "Everything that builds and ships the issue tracker.",
      codebases: [{ name: "app", folder: "/demo/factory-demo", owns: "The React app: screens and styles." }],
    };
  }

  const chosen = (d: FactoryDraft) => d.template !== null || (words !== null && words.state !== "drafting" && words.text !== "");

  const hasStep = (d: FactoryDraft, step: DraftStep) => (step === "workflow" ? chosen(d) : has(d, step));

  const files = (d: FactoryDraft): DraftFile[] => {
    const t = deps.templates.find((x) => x.id === (d.template ?? "software"));
    if (!t || !d.home || !chosen(d)) return [];
    const home = d.home.folder;
    const factoryToml = [
      `name = ${q(d.name)}`,
      `description = ${q(d.description)}`,
      "",
      ...d.codebases.flatMap((c) => ["[[codebase]]", `name = ${q(c.name)}`, `folder = ${q(c.folder)}`, `owns = ${q(c.owns)}`, ""]),
      "[source]",
      'kind = "none"',
      "",
    ].join("\n");
    const out: DraftFile[] = [
      { folder: home, path: ".factory/factory.toml", text: factoryToml, before: null },
      { folder: home, path: ".factory/workflow.toml", text: d.template ? t.text : (words?.text ?? t.text), before: null },
    ];
    if (!d.template) {
      const name = /^\[workflows\.([^\]]+)\]/m.exec(t.text)?.[1] ?? "software";
      out.push({ folder: home, path: `.factory/orchestrator/${name}.md`, text: "Send it back when the checks fail twice. Ask me before anything is delivered.\n", before: null });
    }
    for (const c of d.codebases) {
      out.push({ folder: c.folder, path: "project.toml", text: deps.defaultConfig, before: null });
      for (const s of t.skills) out.push({ folder: c.folder, path: `.claude/skills/${s.name}/SKILL.md`, text: s.text, before: null });
    }
    return out;
  };

  const problems = (d: FactoryDraft): string[] => [
    ...(words?.state === "drafting" ? ["The Workflow is still being drafted. Fix: wait for it to finish."] : []),
    ...(d.codebases.length >= 2
      ? d.codebases.filter((c) => !c.owns.trim()).map((c) => `Codebase "${c.name}" has no sentence on what it owns. Fix: say what it owns, so work goes to the right Codebase.`)
      : []),
  ];

  const view = (): DraftView | null => {
    if (!draft) return null;
    const list = chosen(draft) && hasStep(draft, "home") && draft.codebases.length ? files(draft) : [];
    const first = draft.codebases[0];
    const text = list.find((f) => f.path === ".factory/workflow.toml")?.text ?? null;
    const config = list.find((f) => first && f.folder === first.folder && f.path === "project.toml")?.text ?? null;
    // The first Codebase's own files are where the Workflow's skills are read from.
    const drafted = Object.fromEntries(list.filter((f) => first && f.folder === first.folder).map((f) => [f.path, f.text]));
    const way = text ? deps.way(text, config, drafted) : null;
    // Whatever a Factory approved before, these commands are shown as not approved yet.
    way?.commands.forEach((p) => p.commands.forEach((c) => (c.approved = false)));
    return structuredClone({
      draft,
      setup: words ? ({ number: words.number, state: words.state, words: words.words, asked: words.asked, failure: words.failure, summary: words.summary, cost_usd: words.cost_usd } satisfies DraftSetup) : null,
      done: DRAFT_STEPS.filter((s) => hasStep(draft!, s)),
      files: list,
      way,
      notes: [],
      problems: problems(draft),
      reviewed: draft.reviewed !== null,
    });
  };

  const edit = (change: (d: FactoryDraft) => void) => {
    if (!draft) return fail("there is no new Factory being made. Fix: start one first.");
    const next = structuredClone(draft);
    change(next);
    next.reviewed = null;
    if (next.step === "review") next.step = "source";
    draft = next;
    return [{ type: "draft_changed", step: next.step }];
  };

  const dispatch = async (c: FactoryCommand): Promise<FactoryEvent[]> => {
    await wait(60);
    switch (c.type) {
      case "start_draft":
        draft = blank();
        words = null;
        return [{ type: "draft_changed", step: "home" }];
      case "discard_draft":
        draft = null;
        words = null;
        run++;
        return [{ type: "draft_discarded" }];
      case "go_to_step": {
        if (!draft) return fail("there is no new Factory being made. Fix: start one first.");
        if (c.step === "review") return fail("the review opens when you ask for it. Fix: press Review on the last step.");
        const missing = DRAFT_STEPS.slice(0, DRAFT_STEPS.indexOf(c.step)).find((s) => !hasStep(draft!, s));
        if (missing) return fail(`${LABEL[missing]} is not done yet. Fix: finish it before going on to ${LABEL[c.step]}.`);
        draft = { ...draft, reviewed: null, step: c.step };
        return [{ type: "draft_changed", step: c.step }];
      }
      case "set_draft_home": {
        const folder = c.home.folder.trim().replace(/\/$/, "");
        if (!folder) return fail("the home folder is empty. Fix: pick the folder that will hold the Factory's files.");
        if (draft?.home?.folder !== folder) words = null;
        return edit((d) => void (d.home = { type: "local", folder }));
      }
      case "set_draft_factory":
        if (!c.name.trim()) return fail('the Factory\'s name is empty. Fix: name it after its scope of work, for example "Issue tracker factory".');
        return edit((d) => {
          d.name = c.name.trim();
          d.description = c.description.trim();
        });
      case "set_draft_codebases": {
        const seen = new Set<string>();
        const out: DraftCodebase[] = [];
        for (const x of c.codebases) {
          const name = x.name.trim();
          const folder = x.folder.trim().replace(/\/$/, "");
          if (!name || !folder) return fail("a Codebase needs a name and a folder. Fix: fill both in or remove it.");
          if (seen.has(name)) return fail(`two Codebases are called "${name}". Fix: give each its own name.`);
          seen.add(name);
          out.push({ name, folder, owns: x.owns.trim() });
        }
        if (draft && (draft.codebases.length !== out.length || draft.codebases.some((x, i) => x.name !== out[i].name || x.folder !== out[i].folder))) words = null;
        return edit((d) => void (d.codebases = out));
      }
      case "choose_draft_template":
        if (!deps.templates.some((t) => t.id === c.template)) return fail(`there is no template "${c.template}". Fix: pick one from the list.`);
        words = null;
        return edit((d) => void (d.template = c.template));
      case "draft_factory_setup":
        return fail("the demo drafts in the background. Fix: use the Draft button.");
      case "choose_draft_source":
        if (c.source.kind !== "none") return fail('only "no Source" can be chosen while a Factory is made. Fix: choose none; add a Source in Settings once the Factory exists.');
        return edit((d) => void (d.source = c.source));
      case "review_draft": {
        const v = view();
        if (!v) return fail("there is no new Factory being made. Fix: start one first.");
        const missing = DRAFT_STEPS.slice(0, 5).find((s) => !hasStep(v.draft, s));
        if (missing) return fail(`${LABEL[missing]} is not done yet. Fix: finish it before the review.`);
        if (v.problems.length) return fail(`the Factory cannot be made as it is:\n${v.problems.join("\n")}`);
        draft = { ...draft!, reviewed: v.files, step: "review" };
        return [{ type: "draft_changed", step: "review" }];
      }
      case "create_factory": {
        if (!draft?.reviewed) return fail("the files have not been read in review since the last change. Fix: review them, then create. Nothing was written.");
        const first = draft.codebases[0];
        for (const f of draft.reviewed) {
          if (f.folder === first.folder) await deps.write(f.path, f.text);
          else if (f.path === ".factory/workflow.toml") await deps.write("workflow.toml", f.text);
        }
        deps.approve(view()?.way?.commands ?? []);
        const id = `factory-${made.length + 1}`;
        made.push({
          id,
          name: draft.name,
          description: draft.description,
          codebases: draft.codebases.map((x) => ({ ...x, git: true })),
          home: draft.home?.folder ?? null,
        });
        draft = null;
        words = null;
        created = true;
        return [{ type: "factory_created", id }];
      }
    }
  };

  /** Say how you work, or what is wrong: a few steps of progress, then a fixed example draft. */
  const draftSetup = async (said: string) => {
    await wait(60);
    if (!draft) return fail("there is no new Factory being made. Fix: start one first.");
    if (!draft.codebases.length) return fail("the Factory has no Codebase to read yet. Fix: add the folders it builds in first.");
    if (!said.trim()) return fail("there is nothing to go on. Fix: write a few sentences on how you work.");
    if (words?.state === "drafting") return fail("a setup is being drafted. Fix: wait for it, or stop it first.");
    const t = deps.templates.find((x) => x.id === "software")!;
    const before: Words = words ?? { number: 0, state: "failed", words: [], asked: null, failure: null, summary: "", cost_usd: 0, text: "" };
    words = { ...before, number: before.number + 1, state: "drafting", asked: said.trim(), failure: null };
    draft = { ...draft, template: null, reviewed: null, step: draft.step === "review" ? "source" : draft.step };
    const mine = ++run;
    void (async () => {
      for (const step of STEPS) {
        await wait(STEP_MS);
        if (run !== mine) return;
        tell({ type: "progress", text: step });
      }
      if (!words || run !== mine) return;
      if (failNext) {
        failNext = false;
        words = { ...words, state: "failed", failure: "Claude Code stopped before it finished: the connection was lost. Fix: check you are online, then try again." };
        return tell({ type: "changed" });
      }
      const first = before.text === "";
      const sentence = said.trim().replace(/\s+/g, " ");
      const text = first ? t.text.replace('step = "agent"\n', `step = "agent"\ndone_when = ${JSON.stringify(sentence)}\n`) : before.text.replace(/^done_when = ".*"$/m, (l) => `${l.slice(0, -1)} Also: ${sentence.replace(/"/g, "'")}"`);
      words = {
        ...words,
        state: "ready",
        words: [...words.words, said.trim()],
        asked: null,
        cost_usd: words.cost_usd + 0.42,
        text,
        summary: first
          ? "This is the demo's fixed example, not a reading of what you wrote. In the app, Claude Code says here how it turned your words into phases, which Codebases it read, and what it was unsure about."
          : "This is demo data. Your change was added to what the first phase must finish.",
      };
      tell({ type: "changed" });
    })();
  };

  return {
    subscribe: (cb: (news: SetupNews) => void) => {
      listeners.add(cb);
      return () => void listeners.delete(cb);
    },
    draftSetup,
    stopSetup: async () => {
      if (words?.state !== "drafting") return false;
      run++;
      words = { ...words, state: "failed", failure: "You stopped it. What you wrote is kept." };
      tell({ type: "changed" });
      return true;
    },
    firstVisit: async () => deps.empty && !created,
    draft: async () => {
      await wait(30);
      return view();
    },
    dispatch,
    list: async (): Promise<[FactorySummary[], string]> => [made, made[made.length - 1]?.id ?? ""],
  };
}
