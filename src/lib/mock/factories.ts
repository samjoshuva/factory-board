import { addCheck } from "@/lib/mock/blueprintFile";
/** The engine's first Factory id (`FIRST_FACTORY_ID` in the engine). */
/**
 * The demo's stand-in for the engine's `Factories`: the new-factory draft, read into files and
 * commands, and nothing "written" before Create. It follows the engine's rules (a step needs the
 * steps before it, a change clears the review, two Codebases each say what they own) so the
 * flow can be exercised in a plain browser.
 */
import type { SourceChoice, RepoChoice, DraftCodebase, DraftSetup, FactoryEvent, SetupNews, PhaseCommands, DraftFile, DraftStep, DraftView, FactoryCommand, FactoryDraft, FactorySummary, WayOfWorking } from "@/lib/engine";
import { DRAFT_STEPS } from "@/lib/engine";
import type { BundleImportView, BlueprintImportPreview } from "@/lib/engine";
import { parseFactorySection, renderFactorySection } from "@/lib/mock/bundle";
import { demoFolderSlug } from "@/lib/mock/repos";
import { repoName } from "@/lib/repoFolder";

type ParsedBundle = { blueprint: string; skills: Map<string, { content: string; files: Map<string, string> }>; instructions: string | null; factory: string | null };

interface Deps {
  bundle: {
    preview: (text: string) => Promise<BlueprintImportPreview>;
    parse: (text: string) => ParsedBundle | { problems: string[] };
    /** The open Blueprint as a bundle, for export. */
    exportBlueprint: () => Promise<string>;
  };
  templates: { id: string; text: string; skills: { name: string; text: string }[] }[];
  way: (blueprint: string | null, config: string | null, drafted?: Record<string, string>) => WayOfWorking;
  defaultConfig: string;
  /** The board starts empty (a first visit). */
  empty: boolean;
  /** Put a file in the demo board's Project. */
  write: (path: string, text: string) => Promise<void>;
  approve: (commands: PhaseCommands[]) => void;
  /** The repos the demo account can see, with why one cannot be a home. Rejects when signed out, in the sign-in words. */
  repos: () => Promise<RepoChoice[]>;
  /** The demo account's login, so a new repo's full name can be shown. */
  login: string;
  /** Make this the demo board's Source. */
  useSource: (source: SourceChoice) => void;
  /** Put another Factory's board in place of the open one's (`fresh`: a Factory just made, with an empty board). */
  switchBoard: (from: string, to: string, fresh?: boolean) => void;
  /** `?demo=factories`: a second Factory exists from the start. */
  several: boolean;
}

/** A repo's name as a Factory's name makes it, as the engine does. */
const slug = (name: string) =>
  name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");

/** The new repo's name: the one typed, else the Factory's. */
const newRepoSlug = (home: { type: "new_repo"; name?: string }, factory: string) => slug(home.name ?? "") || slug(factory);

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const fail = (text: string): never => {
  throw new Error(text);
};

const blank = (): FactoryDraft => ({
  start: { type: "scratch" },
  step: "home",
  furthest: "home",
  home: null,
  name: "",
  description: "",
  codebases: [],
  template: null,
  source: null,
  github: { codebase_repos: {}, issues_repo: null },
  bundle: null,
  reviewed: null,
  drafting_owns: [],
  codebases_confirmed: true,
  blueprint_in_home: false,
});

/** The demo's pretend home that already holds a Factory (made on a teammate's machine). */
const LINKABLE = "/Users/demo/shared/issue-tracker";
const LINKED_CODEBASES: DraftCodebase[] = [
  { name: "api", folder: "/Users/teammate/work/api", owns: "The HTTP API and its data." },
  { name: "ui", folder: "/Users/teammate/work/ui", owns: "The React app: screens and styles." },
];
/** Folders that exist here: the demo's own. */
const onThisMachine = (folder: string) => folder.startsWith("/Users/demo/") || folder.startsWith("/demo/");

const REPO = /^[^\s/]+\/[^\s/]+$/;
const checkRepo = (repo: string): string => {
  const r = repo.trim().replace(/^\/|\/$/g, "");
  return REPO.test(r) ? r : fail(`"${r}" is not a repo. Fix: write it owner/name, for example me/app.`);
};
/** Every repo issues are read from, the issues-only one first. */
const repos = (d: FactoryDraft): string[] => {
  const out = d.github.issues_repo ? [d.github.issues_repo] : [];
  for (const c of d.codebases) {
    const r = d.github.codebase_repos[c.name] ?? c.repo;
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
      return !!d.name.trim() && d.codebases.length > 0 && d.codebases_confirmed && d.codebases.every((c) => !!c.folder.trim());
    case "blueprint":
      return d.template !== null || d.blueprint_in_home || !!d.bundle;
    case "source":
      return d.source !== null;
    case "review":
      return d.reviewed !== null;
  }
};

const later = (a: DraftStep, b: DraftStep): DraftStep => (DRAFT_STEPS.indexOf(a) > DRAFT_STEPS.indexOf(b) ? a : b);

const LABEL: Record<DraftStep, string> = {
  start: "Start",
  home: "Home",
  factory: "The Factory's name and Codebases",
  blueprint: "The Blueprint",
  source: "The Source",
  review: "The review",
};

const q = (s: string) => JSON.stringify(s);

const STEPS = ["Reading the first Codebase", "Reading the next Codebase", "Looking at each one's scripts", "Writing the steps", "Writing the instructions"];
const STEP_MS = 800;

/** The Blueprint said in words: what the demo's fixed draft holds. No agent runs in a browser. */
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
  /** The dpaperwork token, held for Create only; a real draft never saves it. */
  let draftToken: string | null = null;
  /** What the imported Bundle shows: read once, when it is imported. */
  let imported: BundleImportView | null = null;
  // The demo board is the first Factory. `?demo=factories` has a second one with a board of its own.
  const made: FactorySummary[] = deps.empty
    ? []
    : [
        { id: "factory-1", name: deps.several ? "Issue tracker factory" : "Factory demo", description: "Everything that builds and ships the issue tracker.", codebases: [{ name: "factory-demo", folder: "/demo/factory-demo", git: true, owns: "" }], home: null },
        ...(deps.several
          ? [{ id: "factory-2", name: "SEO/AEO factory", description: "Articles that answer what people ask.", codebases: [{ name: "site", folder: "/demo/seo-site", git: false, owns: "The articles and their images." }], home: "/demo/seo-site" }]
          : []),
      ];
  let open = made[0]?.id ?? "";
  const flag = new URLSearchParams(location.search).get("demo");

  // `?demo=newfactory`: a draft part way, at the Blueprint step.
  if (new URLSearchParams(location.search).get("demo") === "newfactory") {
    draft = {
      ...blank(),
      step: "blueprint",
      furthest: "blueprint",
      home: { type: "local", folder: "/Users/demo/factories/issue-tracker" },
      name: "Issue tracker factory",
      description: "Everything that builds and ships the issue tracker.",
      codebases: [{ name: "app", folder: "/demo/factory-demo", owns: "The React app: screens and styles." }],
    };
  }

  const linked = (d: FactoryDraft) => d.start.type === "link";
  const absent = (d: FactoryDraft) => (linked(d) ? d.codebases.filter((c) => !onThisMachine(c.folder)).map((c) => c.folder) : []);

  // `?demo=multicodebase`: two Codebases at the Factory step, one repo and one folder, one with no sentence yet.
  if (flag === "multicodebase") {
    draft = {
      ...blank(),
      step: "factory",
      furthest: "factory",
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
  const chosen = (d: FactoryDraft) => d.template !== null || d.blueprint_in_home || !!d.bundle || (words !== null && words.state !== "drafting" && words.text !== "");

  const hasStep = (d: FactoryDraft, step: DraftStep) => (step === "blueprint" ? chosen(d) : has(d, step));

  const files = (d: FactoryDraft): DraftFile[] => {
    const b = d.bundle ? deps.bundle.parse(d.bundle) : null;
    const theirs = b && !("problems" in b) ? b : null;
    // A linked home's own Blueprints file is not written, so the demo reads the first Template in its place.
    const t = theirs
      ? { text: theirs.blueprint, skills: [...theirs.skills.entries()].map(([name, k]) => ({ name, text: k.content })) }
      : deps.templates.find((x) => x.id === (d.template ?? "software"));
    if (!t || !d.home || !chosen(d)) return [];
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
        ...((d.github.codebase_repos[c.name] ?? c.repo) ? [`repo = ${q((d.github.codebase_repos[c.name] ?? c.repo)!)}`] : []),
        `owns = ${q(c.owns)}`,
        "",
      ]),
      "[source]",
      `kind = ${q(src?.kind ?? "none")}`,
      ...(src?.kind === "dpaperwork" ? [`address = ${q(src.address)}`, `project_id = ${q(src.project_id)}`, `project_name = ${q(src.project_name)}`] : []),
      "",
    ].join("\n");
    // A linked home keeps the files it already has.
    const out: DraftFile[] = linked(d)
      ? []
      : [
          { folder: home, path: ".factory/factory.toml", text: factoryToml, before: null },
          { folder: home, path: ".factory/blueprint.toml", text: d.template || theirs ? t.text : (words?.text ?? t.text), before: null },
        ];
    if (!d.template && !theirs && !linked(d)) {
      const name = /^\[blueprints\.([^\]]+)\]/m.exec(t.text)?.[1] ?? "software";
      out.push({ folder: home, path: `.factory/orchestrator/${name}.md`, text: "Send it back when the checks fail twice. Ask me before anything is delivered.\n", before: null });
    }
    const wf = theirs && /^default\s*=\s*"(.+)"/m.exec(theirs.blueprint)?.[1];
    if (theirs?.instructions && wf && !linked(d)) out.push({ folder: home, path: `.factory/orchestrator/${wf.toLowerCase().replace(/[^a-z0-9_-]+/g, "-")}.md`, text: theirs.instructions, before: null });
    for (const c of d.codebases) {
      out.push({ folder: c.folder, path: "project.toml", text: deps.defaultConfig, before: null });
      for (const s of t.skills) out.push({ folder: c.folder, path: `.claude/skills/${s.name}/SKILL.md`, text: s.text, before: null });
    }
    return out;
  };

  const problems = (d: FactoryDraft): string[] => [
    ...(d.drafting_owns.length ? ["The sentences on what each Codebase owns are still being drafted. Fix: wait for it to finish."] : []),
    ...(words?.state === "drafting" ? ["The Blueprint is still being drafted. Fix: wait for it to finish."] : []),
    ...(d.source?.kind === "github" && repos(d).length === 0
      ? ["GitHub issues have no repo to read. Fix: give a Codebase its repo, or name a repo that holds only issues, or choose another Source."]
      : []),
    ...(d.source?.kind === "dpaperwork" && draftToken === null
      ? ["dpaperwork's token is not on this computer. Fix: connect dpaperwork again on the Source step; a token is never kept in a draft."]
      : []),
    ...absent(d).slice(0, 1).map((f) => `${f} is not a folder on this machine. Fix: find a copy of it here, clone it, or pick its folder.`),
    ...(d.codebases.length >= 2
      ? d.codebases.filter((c) => !c.owns.trim()).map((c) => `Codebase "${c.name}" has no sentence on what it owns. Fix: say what it owns, so work goes to the right Codebase.`)
      : []),
  ];

  const homeEffect = (d: FactoryDraft): string | null => {
    if (d.home?.type === "new_repo")
      return `Create makes the ${d.home.private ? "private" : "public"} repo ${newRepoSlug(d.home, d.name) || "named after the Factory"} on your GitHub account and pushes the Factory's files to it as its first commit.`;
    if (d.home?.type === "existing_repo")
      return `Create pushes a new branch of ${d.home.repo} and opens a pull request with the Factory's files. Its default branch is never pushed. The Factory works from the local files until the pull request is merged.`;
    return null;
  };

  const view = (): DraftView | null => {
    if (!draft) return null;
    const list = chosen(draft) && hasStep(draft, "home") && draft.codebases.length && draft.codebases.every((c) => c.folder) ? files(draft) : [];
    const first = draft.codebases[0];
    const text = list.find((f) => f.path === ".factory/blueprint.toml")?.text ?? (draft.blueprint_in_home ? (deps.templates[0]?.text ?? null) : null);
    const config = list.find((f) => first && f.folder === first.folder && f.path === "project.toml")?.text ?? null;
    // The first Codebase's own files are where the Blueprint's skills are read from.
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
      new_repo_name: draft.home?.type === "new_repo" ? newRepoSlug(draft.home, draft.name) || null : null,
      home_effect: homeEffect(draft),
      absent_folders: absent(draft),
      import: draft.bundle ? imported : null,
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

  const previewBundle = async (text: string): Promise<BundleImportView> => {
    const blueprint = await deps.bundle.preview(text);
    // The Blueprint is going to a new Factory: names and labels of the open one do not clash.
    blueprint.name_taken = false;
    blueprint.label_conflicts = [];
    const b = deps.bundle.parse(text);
    if ("problems" in b) return { factory: null, blueprint };
    const factory = b.factory ? parseFactorySection(b.factory) : null;
    if (factory && "problems" in factory) return { factory: null, blueprint: { ...blueprint, problems: [...blueprint.problems, ...factory.problems] } };
    return { factory, blueprint };
  };

  const dispatch = async (c: FactoryCommand): Promise<FactoryEvent[]> => {
    await wait(60);
    switch (c.type) {
      case "start_draft": {
        const next = blank();
        next.start = c.start;
        imported = null;
        words = null;
        if (c.start.type === "scratch") next.template = "software";
        if (c.start.type === "link") {
          const folder = c.start.folder.trim().replace(/\/$/, "");
          if (folder !== LINKABLE) return fail(`${folder} has no Factory: there is no .factory/factory.toml in it. Fix: pick the folder that holds a \`.factory\` folder, or make a new Factory from scratch.`);
          Object.assign(next, {
            home: { type: "local", folder },
            name: "Issue tracker factory",
            description: "Everything that builds and ships the issue tracker.",
            codebases: structuredClone(LINKED_CODEBASES),
            source: { kind: "none" },
            codebases_confirmed: false,
            blueprint_in_home: true,
          });
        }
        if (c.start.type === "bundle") {
          const view = await previewBundle(c.start.text);
          if (view.blueprint.problems.length) return fail(`the Bundle cannot be added:\n${view.blueprint.problems.join("\n")}`);
          imported = view;
          next.bundle = c.start.text;
          if (view.factory) {
            next.name = view.factory.name;
            next.description = view.factory.description;
            next.codebases = view.factory.codebase.map((x) => ({ name: x.name, folder: "", owns: x.owns }));
            next.source = view.factory.source ?? null;
          }
        }
        if (c.start.type === "folder") {
          const folder = c.start.folder.trim().replace(/\/$/, "");
          if (!folder || !onThisMachine(folder)) return fail(`${folder} is not a folder on this computer. Fix: choose a folder that exists.`);
          const leaf = repoName(folder);
          // As in the engine: a folder that already holds a Factory is linked instead.
          if (folder === LINKABLE) return dispatch({ type: "start_draft", start: { type: "link", folder } });
          const repo = demoFolderSlug(folder);
          Object.assign(next, {
            home: { type: "local", folder },
            name: `${leaf} factory`,
            codebases: [{ name: leaf, folder, ...(repo ? { repo } : {}), owns: "" }],
            template: "software",
            source: { kind: repo ? "github" : "none" },
          });
        }
        draft = next;
        return [{ type: "draft_changed", step: next.step === "start" ? "home" : next.step }];
      }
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
        draft = { ...draft, reviewed: null, step: c.step, furthest: later(draft.furthest, c.step) };
        return [{ type: "draft_changed", step: c.step }];
      }
      case "set_draft_home": {
        const folder = c.home.folder.trim().replace(/\/$/, "");
        if (!folder) return fail("the home folder is empty. Fix: pick the folder that will hold the Factory's files.");
        if (draft && linked(draft) && folder !== draft.home?.folder)
          return fail("this Factory is linked to the home you chose first. Fix: discard the draft and start again to use another home.");
        const home = { ...c.home, folder };
        // Read-only, as in the engine: signed out, an unknown, archived or read-only repo is said now.
        const rows = await deps.repos();
        if (home.type === "existing_repo") {
          const row = rows.find((r) => r.full_name.toLowerCase() === home.repo.toLowerCase());
          if (!row) return fail(`${home.repo} is not one of your repos on GitHub. Fix: pick one from the list, or sign in as the account that has it.`);
          if (row.reason) return fail(`${home.repo} cannot be the Factory's home. ${row.reason} Fix: choose another repo, or keep the files on this machine.`);
        }
        if (home.type === "new_repo" && slug(home.name ?? "")) {
          // As in the engine: a name typed is checked now, not at the end.
          const name = slug(home.name ?? "");
          if (rows.some((r) => r.full_name.toLowerCase() === `${deps.login}/${name}`))
            return fail(`a repo called ${name} already exists on your account. Fix: choose another name, or choose that repo as an existing home.`);
        }
        if (draft?.home?.folder !== folder) words = null;
        return edit((d) => void (d.home = home));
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
        const gone = draft && linked(draft) ? out.find((x) => !onThisMachine(x.folder)) : undefined;
        if (gone) return fail(`${gone.folder} is not a folder on this machine. Fix: find a copy of "${gone.name}" here, clone it, or pick its folder.`);
        const same = draft && draft.codebases.length === out.length && draft.codebases.every((x, i) => x.name === out[i].name && x.folder === out[i].folder);
        if (draft && !same) words = null;
        return edit((d) => {
          d.codebases = out;
          // As in the engine: nobody chose a Source yet.
          d.source ??= { kind: out.some((x) => x.repo) ? "github" : "none" };
          d.codebases_confirmed = true;
          for (const k of Object.keys(d.github.codebase_repos)) if (!out.some((x) => x.name === k)) delete d.github.codebase_repos[k];
        });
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
        words = null;
        return edit((d) => {
          d.template = c.template;
          d.bundle = null;
        });
      case "draft_factory_setup":
        return fail("the demo drafts in the background. Fix: use the Draft button.");
      case "choose_draft_source":
        if (c.source.kind === "dpaperwork") return fail("dpaperwork is connected by signing in. Fix: use Sign in with dpaperwork on the Source step.");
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
        if (!c.address.trim().startsWith("https://")) return fail(`${c.address.trim()} is not an https address. Fix: press Sign in with dpaperwork again.`);
        draftToken = "signed-in";
        return edit((d) => void (d.source = { kind: "dpaperwork", address: c.address.trim(), project_id: c.project_id, project_name: c.project_name }));
      }
      case "review_draft": {
        const v = view();
        if (!v) return fail("there is no new Factory being made. Fix: start one first.");
        const missing = DRAFT_STEPS.slice(0, 5).find((s) => !hasStep(v.draft, s));
        if (missing) return fail(`${LABEL[missing]} is not done yet. Fix: finish it before the review.`);
        if (v.problems.length) return fail(`the Factory cannot be made as it is:\n${v.problems.join("\n")}`);
        if (v.draft.home?.type === "new_repo") {
          const name = newRepoSlug(v.draft.home, v.draft.name);
          if ((await deps.repos()).some((r) => r.full_name.toLowerCase() === `${deps.login}/${name}`))
            return fail(`a repo called ${name} already exists on your account. Fix: choose another name, or choose that repo as an existing home.`);
        }
        draft = { ...draft!, reviewed: v.files, step: "review", furthest: "review" };
        return [{ type: "draft_changed", step: "review" }];
      }
      case "create_factory": {
        if (!draft?.reviewed) return fail("the files have not been read in review since the last change. Fix: review them, then create. Nothing was written.");
        const first = draft.codebases[0];
        for (const f of draft.reviewed) {
          if (f.path === ".factory/blueprint.toml") await deps.write("blueprint.toml", f.text);
          else if (f.folder === first.folder) await deps.write(f.path, f.text);
        }
        deps.approve(view()?.way?.commands ?? []);
        if (draft.source) deps.useSource(draft.source);
        draftToken = null;
        const id = `factory-${made.length + 1}`;
        const home = draft.home;
        const events: FactoryEvent[] = [{ type: "factory_created", id }];
        let home_repo: FactorySummary["home_repo"] = null;
        if (home?.type === "new_repo") {
          const repo = `${deps.login}/${newRepoSlug(home, draft.name)}`;
          home_repo = { repo, pull_request: null, problem: null };
          events.push({ type: "home_published", repo, pull_request: null });
        } else if (home?.type === "existing_repo") {
          const url = `https://github.com/${home.repo}/pull/1`;
          home_repo = { repo: home.repo, pull_request: url, problem: null };
          events.push({ type: "home_published", repo: home.repo, pull_request: url });
        }
        // A Factory made beside others has a board of its own, empty; the first one is the demo board.
        if (open) deps.switchBoard(open, id, true);
        open = id;
        made.push({
          id,
          name: draft.name,
          description: draft.description,
          codebases: draft.codebases.map((x) => ({ ...x, git: true })),
          home: draft.home?.folder ?? null,
          home_repo,
        });
        draft = null;
        words = null;
        created = true;
        return events;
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
      const text = first ? addCheck(t.text, sentence) : addCheck(before.text, sentence);
      words = {
        ...words,
        state: "ready",
        words: [...words.words, said.trim()],
        asked: null,
        cost_usd: words.cost_usd + 0.42,
        text,
        summary: first
          ? "This is the demo's fixed example, not a reading of what you wrote. In the app, Claude Code says here how it turned your words into steps, which Codebases it read, and what it was unsure about."
          : "This is demo data. Your change was added to what the finished work must hold.",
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
    previewBundle: async (text: string) => {
      await wait(40);
      return previewBundle(text);
    },
    /** The open Factory as one Bundle: its Blueprint with its skills and instructions, and the Factory section. */
    exportFactory: async (): Promise<string> => {
      const cur = made.find((f) => f.id === open);
      if (!cur) return fail("there is no open Factory. Fix: open one first.");
      const text = await deps.bundle.exportBlueprint();
      const section = renderFactorySection({
        name: cur.name,
        description: cur.description,
        source: { kind: "none" },
        codebase: cur.codebases.map((c) => ({ name: c.name, owns: c.owns, repo: null })),
      });
      return `${text.trimEnd()}\n=== file: factory.toml ===\n${section}`;
    },
    list: async (): Promise<[FactorySummary[], string]> => [structuredClone(made), open],
    remove: async (id: string) => {
      await wait(80);
      if (!made.some((f) => f.id === id)) fail(`There is no Factory ${id}. Fix: pick one from the list.`);
      if (made.length === 1) fail("This is the only Factory. Fix: make another one first, then remove this one.");
      made.splice(made.findIndex((f) => f.id === id), 1);
      if (id === open) {
        deps.switchBoard(open, made[0].id);
        open = made[0].id;
      }
    },
    open: async (id: string) => {
      await wait(60);
      if (!made.some((f) => f.id === id)) fail(`There is no Factory ${id}. Fix: pick one from the list.`);
      if (id !== open) {
        deps.switchBoard(open, id);
        open = id;
      }
    },
  };
}
