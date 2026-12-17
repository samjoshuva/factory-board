/**
 * The demo's stand-in for the engine's `Factories`: the new-factory draft, read into files and
 * commands, and nothing "written" before Create. It follows the engine's rules (a step needs the
 * steps before it, a change clears the review, two Codebases each say what they own) so the
 * flow can be exercised in a plain browser.
 */
import type { DraftCodebase, FactoryEvent, PhaseCommands, DraftFile, DraftStep, DraftView, FactoryCommand, FactoryDraft, FactorySummary, WayOfWorking } from "@/lib/engine";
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
  drafting_owns: [],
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

export function createFactories(deps: Deps) {
  let draft: FactoryDraft | null = null;
  let created = false;
  const made: FactorySummary[] = [];
  const flag = new URLSearchParams(location.search).get("demo");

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

  // `?demo=multicodebase`: two Codebases at the Factory step, one repo and one folder, one with no sentence yet.
  if (flag === "multicodebase") {
    draft = {
      ...blank(),
      step: "factory",
      home: { type: "local", folder: "/Users/demo/factories/issue-tracker" },
      name: "Issue tracker factory",
      description: "Everything that builds and ships the issue tracker.",
      codebases: [
        { name: "web", folder: "/demo/factory-demo", repo: "acme/web", owns: "The React app: screens, components and styles." },
        { name: "api", folder: "/Users/demo/factory-board/repos/api", repo: "acme/api", owns: "" },
        { name: "docs", folder: "/Users/demo/work/docs", repo: null, owns: "" },
      ],
    };
  }

  const files = (d: FactoryDraft): DraftFile[] => {
    const t = deps.templates.find((x) => x.id === d.template);
    if (!t || !d.home) return [];
    const home = d.home.folder;
    const factoryToml = [
      `name = ${q(d.name)}`,
      `description = ${q(d.description)}`,
      "",
      ...d.codebases.flatMap((c) => ["[[codebase]]", `name = ${q(c.name)}`, `folder = ${q(c.folder)}`, ...(c.repo ? [`repo = ${q(c.repo)}`] : []), `owns = ${q(c.owns)}`, ""]),
      "[source]",
      'kind = "none"',
      "",
    ].join("\n");
    const out: DraftFile[] = [
      { folder: home, path: ".factory/factory.toml", text: factoryToml, before: null },
      { folder: home, path: ".factory/workflow.toml", text: t.text, before: null },
    ];
    for (const c of d.codebases) {
      out.push({ folder: c.folder, path: "project.toml", text: deps.defaultConfig, before: null });
      for (const s of t.skills) out.push({ folder: c.folder, path: `.claude/skills/${s.name}/SKILL.md`, text: s.text, before: null });
    }
    return out;
  };

  const problems = (d: FactoryDraft): string[] => [
    ...(d.drafting_owns.length ? ["The sentences on what each Codebase owns are still being drafted. Fix: wait for it to finish."] : []),
    ...(d.codebases.length >= 2
      ? d.codebases.filter((c) => !c.owns.trim()).map((c) => `Codebase "${c.name}" has no sentence on what it owns. Fix: say what it owns, so work goes to the right Codebase.`)
      : []),
  ];

  const view = (): DraftView | null => {
    if (!draft) return null;
    const list = draft.template && has(draft, "home") && draft.codebases.length ? files(draft) : [];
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
      done: DRAFT_STEPS.filter((s) => has(draft!, s)),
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
        return [{ type: "draft_changed", step: "home" }];
      case "discard_draft":
        draft = null;
        return [{ type: "draft_discarded" }];
      case "go_to_step": {
        if (!draft) return fail("there is no new Factory being made. Fix: start one first.");
        if (c.step === "review") return fail("the review opens when you ask for it. Fix: press Review on the last step.");
        const missing = DRAFT_STEPS.slice(0, DRAFT_STEPS.indexOf(c.step)).find((s) => !has(draft!, s));
        if (missing) return fail(`${LABEL[missing]} is not done yet. Fix: finish it before going on to ${LABEL[c.step]}.`);
        draft = { ...draft, reviewed: null, step: c.step };
        return [{ type: "draft_changed", step: c.step }];
      }
      case "set_draft_home": {
        const folder = c.home.folder.trim().replace(/\/$/, "");
        if (!folder) return fail("the home folder is empty. Fix: pick the folder that will hold the Factory's files.");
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
        const repos = new Set<string>();
        for (const x of c.codebases) {
          const name = x.name.trim();
          const folder = x.folder.trim().replace(/\/$/, "");
          if (!name || !folder) return fail("a Codebase needs a name and a folder. Fix: fill both in or remove it.");
          if (seen.has(name)) return fail(`two Codebases are called "${name}". Fix: give each its own name.`);
          seen.add(name);
          const repo = x.repo?.trim() || null;
          if (repo) {
            if (!/^[\w.-]+\/[\w.-]+$/.test(repo)) return fail(`"${repo}" is not a GitHub repo name like owner/name. Fix: choose the repo from the list, or leave the repo out for a plain folder.`);
            if (repos.has(repo.toLowerCase())) return fail(`${repo} is the repo of two Codebases. Fix: add each repo once.`);
            repos.add(repo.toLowerCase());
          }
          out.push({ name, folder, ...(repo ? { repo } : {}), owns: x.owns.trim() });
        }
        return edit((d) => void (d.codebases = out));
      }
      case "draft_owns": {
        if (!draft) return fail("there is no new Factory being made. Fix: start one first.");
        for (const n of c.names) if (!draft.codebases.some((x) => x.name === n)) return fail(`there is no Codebase "${n}" in the draft. Fix: pick one from the list.`);
        if (draft.drafting_owns.length) return fail("the sentences are already being drafted. Fix: wait for it to finish.");
        const chosen = draft.codebases.filter((x) => (c.names.length ? c.names.includes(x.name) : !x.owns.trim()));
        if (!chosen.length) return [{ type: "owns_drafted", drafted: [], failed: [] }];
        draft = { ...draft, drafting_owns: chosen.map((x) => x.name) };
        await wait(1400);
        const drafted: string[] = [];
        const failed: [string, string][] = [];
        for (const x of chosen) {
          // `?demo=ownserror`: the agent cannot be started, and the person types the sentences.
          if (flag === "ownserror") {
            failed.push([x.name, "The agent could not run: Claude Code is not signed in. Fix: check that Claude Code is installed and signed in (run `claude` once in a terminal), or type the sentence yourself."]);
            continue;
          }
          const now = draft?.codebases.find((y) => y.name === x.name && y.folder === x.folder);
          if (now && now.owns === x.owns) {
            now.owns = `The ${x.name} Codebase: ${x.repo ? `the code of ${x.repo}` : "the files in this folder"}.`;
            drafted.push(x.name);
          }
        }
        if (draft) {
          draft = { ...draft, drafting_owns: [], ...(drafted.length ? { reviewed: null, step: draft.step === "review" ? "source" : draft.step } : {}) };
        }
        return [{ type: "owns_drafted", drafted, failed }];
      }
      case "choose_draft_template":
        if (!deps.templates.some((t) => t.id === c.template)) return fail(`there is no template "${c.template}". Fix: pick one from the list.`);
        return edit((d) => void (d.template = c.template));
      case "choose_draft_source":
        if (c.source.kind !== "none") return fail('only "no Source" can be chosen while a Factory is made. Fix: choose none; add a Source in Settings once the Factory exists.');
        return edit((d) => void (d.source = c.source));
      case "review_draft": {
        const v = view();
        if (!v) return fail("there is no new Factory being made. Fix: start one first.");
        const missing = DRAFT_STEPS.slice(0, 5).find((s) => !has(v.draft, s));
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
        created = true;
        return [{ type: "factory_created", id }];
      }
    }
  };

  return {
    firstVisit: async () => deps.empty && !created,
    draft: async () => {
      await wait(30);
      return view();
    },
    dispatch,
    list: async (): Promise<[FactorySummary[], string]> => [made, made[made.length - 1]?.id ?? ""],
  };
}
