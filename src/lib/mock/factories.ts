/**
 * The demo's stand-in for the engine's `Factories`: the new-factory draft, read into files and
 * commands, and nothing "written" before Create. It follows the engine's rules (a step needs the
 * steps before it, a change clears the review, two Codebases each say what they own) so the
 * flow can be exercised in a plain browser.
 */
import type { SourceChoice, DraftCodebase, FactoryEvent, PhaseCommands, DraftFile, DraftStep, DraftView, FactoryCommand, FactoryDraft, FactorySummary, WayOfWorking } from "@/lib/engine";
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
  /** Make this the demo board's Source. */
  useSource: (source: SourceChoice) => void;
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
  github: { codebase_repos: {}, issues_repo: null },
  reviewed: null,
});

const REPO = /^[^\s/]+\/[^\s/]+$/;
const checkRepo = (repo: string): string => {
  const r = repo.trim().replace(/^\/|\/$/g, "");
  return REPO.test(r) ? r : fail(`"${r}" is not a repo. Fix: write it owner/name, for example me/app.`);
};
/** Every repo issues are read from, the issues-only one first. */
const repos = (d: FactoryDraft): string[] => {
  const out = d.github.issues_repo ? [d.github.issues_repo] : [];
  for (const c of d.codebases) {
    const r = d.github.codebase_repos[c.name];
    if (r && !out.includes(r)) out.push(r);
  }
  return out;
};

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
  /** The dpaperwork token, held for Create only; a real draft never saves it. */
  let draftToken: string | null = null;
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

  const files = (d: FactoryDraft): DraftFile[] => {
    const t = deps.templates.find((x) => x.id === d.template);
    if (!t || !d.home) return [];
    const home = d.home.folder;
    const src = d.source;
    const factoryToml = [
      `name = ${q(d.name)}`,
      `description = ${q(d.description)}`,
      ...(d.github.issues_repo ? [`issues_repo = ${q(d.github.issues_repo)}`] : []),
      "",
      ...d.codebases.flatMap((c) => [
        "[[codebase]]",
        `name = ${q(c.name)}`,
        `folder = ${q(c.folder)}`,
        ...(d.github.codebase_repos[c.name] ? [`repo = ${q(d.github.codebase_repos[c.name])}`] : []),
        `owns = ${q(c.owns)}`,
        "",
      ]),
      "[source]",
      `kind = ${q(src?.kind ?? "none")}`,
      ...(src?.kind === "dpaperwork" ? [`address = ${q(src.address)}`, `project_id = ${q(src.project_id)}`, `project_name = ${q(src.project_name)}`] : []),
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
    ...(d.source?.kind === "github" && repos(d).length === 0
      ? ["GitHub issues have no repo to read. Fix: give a Codebase its repo, or name a repo that holds only issues, or choose another Source."]
      : []),
    ...(d.source?.kind === "dpaperwork" && draftToken === null
      ? ["dpaperwork's token is not on this computer. Fix: connect dpaperwork again on the Source step; a token is never kept in a draft."]
      : []),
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
        for (const x of c.codebases) {
          const name = x.name.trim();
          const folder = x.folder.trim().replace(/\/$/, "");
          if (!name || !folder) return fail("a Codebase needs a name and a folder. Fix: fill both in or remove it.");
          if (seen.has(name)) return fail(`two Codebases are called "${name}". Fix: give each its own name.`);
          seen.add(name);
          out.push({ name, folder, owns: x.owns.trim() });
        }
        return edit((d) => {
          d.codebases = out;
          for (const k of Object.keys(d.github.codebase_repos)) if (!out.some((x) => x.name === k)) delete d.github.codebase_repos[k];
        });
      }
      case "choose_draft_template":
        if (!deps.templates.some((t) => t.id === c.template)) return fail(`there is no template "${c.template}". Fix: pick one from the list.`);
        return edit((d) => void (d.template = c.template));
      case "choose_draft_source":
        if (c.source.kind === "dpaperwork") return fail("dpaperwork is connected with its address and token. Fix: use Connect dpaperwork on the Source step.");
        draftToken = null;
        return edit((d) => void (d.source = c.source));
      case "set_draft_github_repos": {
        const kept: Record<string, string> = {};
        for (const [name, repo] of Object.entries(c.codebase_repos)) {
          if (!draft?.codebases.some((x) => x.name === name)) return fail(`there is no Codebase "${name}" in the draft. Fix: add it on the Factory step first.`);
          if (repo.trim()) kept[name] = checkRepo(repo);
        }
        const issues = c.issues_repo?.trim() ? checkRepo(c.issues_repo) : null;
        return edit((d) => void (d.github = { codebase_repos: kept, issues_repo: issues }));
      }
      case "connect_draft_dpaperwork": {
        if (!draft) return fail("there is no new Factory being made. Fix: start one first.");
        if (!c.address.trim().startsWith("https://")) return fail(`${c.address.trim()} is not an https address. Fix: copy it from dpaperwork's Settings, MCP page.`);
        if (c.token.trim() === "wrong") return fail("dpaperwork did not accept the token. Fix: make a new one in dpaperwork's Settings, MCP page, and connect again.");
        draftToken = c.token.trim();
        return edit((d) => void (d.source = { kind: "dpaperwork", address: c.address.trim(), project_id: c.project_id, project_name: c.project_name }));
      }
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
        if (draft.source) deps.useSource(draft.source);
        draftToken = null;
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
