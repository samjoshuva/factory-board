import softwareToml from "../../../crates/engine/src/software.toml?raw";
import { applyStep, reshapeStep } from "@/lib/mock/stepEdit";
import seoArticleToml from "../../../crates/engine/src/seo_article.toml?raw";
import planTicket from "../../../crates/engine/src/template_skills/software/plan-ticket/SKILL.md?raw";
import triageBug from "../../../crates/engine/src/template_skills/software/triage-bug/SKILL.md?raw";
import buildTicket from "../../../crates/engine/src/template_skills/software/build-ticket/SKILL.md?raw";
import readSeoBrief from "../../../crates/engine/src/template_skills/seo-article/read-seo-brief/SKILL.md?raw";
import writeSeoArticle from "../../../crates/engine/src/template_skills/seo-article/write-seo-article/SKILL.md?raw";
import type {
  DeliveryFigures,
  StopKind,
  Codebase,
  Activity,
  Question,
  UsageView,
  Card,
  CardPage,
  CriterionState,
  Engine,
  GateDecision,
  GithubAuthStatus,
  ImportFilter,
  Lapse,
  LapseChoice,
  SentResult,
  FeedbackIssue,
  FeedbackKind,
  SignInStart,
  SignInState,
  SourceAccount,
  SourceChoice,
  Kanban,
  LoginPoll,
  LoginStart,
  MorningReview,
  NeedsYou,
  PhaseSummary,
  PhaseCommands,
  SecretStatus,
  Skill,
  InstalledSkill,
  BlueprintOutline,
  BlueprintImportPreview,
  CheckResult,
  BlueprintTemplate,
  BlueprintSummary,
  RepoLabel,
  SpecChild,
  ChildStage,
  SpecProgress,
  SyncSnapshot,
  UpdateView,
  StepType,
  SyncStatus,
  TimelineEntry,
  TimelineKind,
  RunSummary,
} from "../engine";
import { diagramOf, inboxIn, routeOf } from "./diagram";
import { configEdit, configOutline } from "@/lib/mock/config";
import { createSetup } from "./setup";
import { createFactories } from "./factories";
import { writePref } from "@/lib/prefs";
import { readRepoFolder } from "@/lib/repoFolder";
import { createOrchestrator } from "./orchestrator";
import { createReadiness } from "./readiness";
import { createRepos, demoFolderSlug } from "./repos";
import { issueOrigin, pageOf, seedBoard, sinceOf, stopsOf, type Rec } from "./seed";

/** A stand-in screenshot, drawn from its file name: side and theme change what it shows. */
async function demoShot(name: string): Promise<number[] | null> {
  if (!name.endsWith(".png")) return null;
  const dark = name.includes("-dark");
  const after = name.includes("-after-");
  const narrow = name.includes("narrow");
  const canvas = document.createElement("canvas");
  canvas.width = narrow ? 390 : 1280;
  canvas.height = narrow ? 700 : 800;
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  const ink = dark ? "white" : "black";
  ctx.fillStyle = dark ? "black" : "white";
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.fillStyle = ink;
  ctx.globalAlpha = 0.08;
  ctx.fillRect(0, 0, canvas.width, 64);
  ctx.globalAlpha = 1;
  ctx.font = "600 28px sans-serif";
  ctx.fillText("Specs", 32, 120);
  ctx.font = "22px sans-serif";
  ctx.fillText(after ? "Nothing to ship yet." : "No data.", 32, 220);
  if (after) {
    ctx.fillText("Capture an idea to start.", 32, 256);
    ctx.fillRect(32, 290, 180, 48);
  }
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  return blob ? [...new Uint8Array(await blob.arrayBuffer())] : null;
}

/** What the demo's board logic calls a card's place; the phase names come from the Blueprint, a waiting card is "ready". */
type Place = "inbox" | "planning" | "ready" | "building" | "proving" | "review" | "shipped";
const ORDER: Place[] = ["inbox", "planning", "ready", "building", "proving", "review", "shipped"];

const clone = <T>(value: T): T => structuredClone(value);
const delay = <T>(value: T, ms = 90): Promise<T> => new Promise((resolve) => setTimeout(() => resolve(value), ms));
const nowSec = () => Math.floor(Date.now() / 1000);

/** One finished build or planning run in the demo ledger (what the engine keeps in `BoardState.ledger`). */
interface LedgerEntry {
  card: number;
  at: number;
  kind: "build" | "plan";
  cost: number;
  turns: number;
  secs: number;
}

const DAY = 86400;
const CONCURRENCY = 2;
const BUILD_TICKS = 3;

/**
 * The in-browser stand-in for the Tauri engine, over a seeded in-memory board. It implements the
 * same `engine` surface, so the whole UI can be driven in a plain browser. Nothing is persisted.
 */
/** A skill a Template ships: name, SKILL.md and the other files in its folder. */
type TemplateSkill = [string, string, string[]];

/** Where the demo numbers its board cards from, clear of its issue numbers. */
const LOCAL_ID_BASE = 1_000_000_000_000;

export function createMock() {
  // `?demo=empty` starts from an empty board, to see the first-visit state.
  const demoFlag = new URLSearchParams(location.search).get("demo");
  // `?demo=newfactory` is a first visit with a new-factory draft part way.
  const empty = demoFlag === "empty" || demoFlag === "newfactory";
  // The first visit has no project either, whatever an earlier visit chose.
  if (empty) {
    writePref("factory-board.repo-folder", "");
    writePref("factory-board.repo-slug", "");
  }
  const seed = empty ? { recs: [], readyOrder: [], nextId: 1 } : seedBoard(nowSec());
  const recs = new Map<number, Rec>(seed.recs.map((r) => [r.card.id, r]));
  let readyOrder = [...seed.readyOrder];
  let nextId = seed.nextId;
  // `?demo=dpaperwork`: work comes from a pretend Project's Tasks. One card's Task is gone, one
  // captured thought shares a Task's name, and finished cards show what was posted.
  const demoTasks = new URLSearchParams(location.search).get("demo") === "dpaperwork";
  const demoProject = { kind: "dpaperwork" as const, address: "https://tasks.example/api/workspaces/demo/mcp", project_id: "web", project_name: "Acme web" };
  let sourceChoice: SourceChoice = demoTasks ? demoProject : { kind: "github" };
  let statusWrites = true;
  let resultWrites = true;
  const lapses = new Map<number, Lapse>();
  const specsRunning = new Map<number, { landed: Set<number>; out: Set<number>; paused: boolean; pausedKids: Set<number> }>();
  // The demo opens with a Spec half way: its first Ticket is done, the next has landed, one is being built.
  specsRunning.set(3, { landed: new Set([13]), out: new Set(), paused: false, pausedKids: new Set() });
  const results = new Map<number, SentResult>();
  const taskOrigin = (id: number) => ({ source: "dpaperwork", key: `task-${id}`, label: `ACME-${id}`, url: `https://tasks.example/tasks/${id}` });
  if (demoTasks) {
    for (const r of recs.values()) if (r.card.origin.source === "github") r.card.origin = taskOrigin(r.card.id);
    const waiting = [...recs.values()].filter((r) => r.card.phase === "Inbox" && r.card.kind !== "spec");
    if (waiting[0]) lapses.set(waiting[0].card.id, { kind: "gone" });
    if (waiting[1]) lapses.set(waiting[1].card.id, { kind: "same_name", key: "task-7", label: "ACME-7" });
    for (const r of recs.values()) {
      if (r.card.phase !== "Done" || r.card.kind === "retro" || r.card.kind === "review") continue;
      results.set(r.card.id, {
        text: `Done: ${r.card.title}. Every acceptance criterion was proved before the pull request merged.`,
        link: "https://github.com/acme/factory-demo/pull/12",
      });
    }
  }
  const demoConfig =
    '[repo]\nbase_branch = "main"\n\n[agent]\nagent = "claude"\n\n[worktree]\nsetup = ["pnpm install"]\n\n[[checks]]\nname = "build"\ncommand = "pnpm build"\n\n[limits]\nconcurrency = 1\nretries = 2\n';
  /** Null when the Project has no project.toml: a first visit (`?demo=empty`). */
  let projectFile: string | null = empty ? null : demoConfig;

  // `?demo=usagelimit`: Claude's usage limit stopped the agents for another two hours.
  let usage: UsageView = { pause: null, held: [] };
  if (new URLSearchParams(location.search).get("demo") === "usagelimit") {
    const stopped = [...recs.values()].filter((r) => (r.card.phase === "Building" && !readyOrder.includes(r.card.id)) || r.card.phase === "Proving").slice(0, 2);
    for (const r of stopped) {
      r.card.status = "idle";
      r.timeline.push({ delivered: false, at: nowSec() - 900, kind: { type: "usage_limit" }, text: "Paused: Claude's usage limit was reached. It carries on by itself when the limit resets." });
    }
    usage = { pause: { since: nowSec() - 900, until: nowSec() + 7200, exact: true }, held: stopped.map((r) => r.card.id) };
  }

  /** Null until the demo saves one: the board then uses its built-in blueprint. */
  let blueprintFile: string | null = null;

  // --- Orchestrator instructions: one file per Blueprint, kept in the Project ---
  const instructionFiles = new Map<string, string>();

  // --- Skills: folders with a SKILL.md, kept in the Project ---
  const skillFiles = new Map<string, { content: string; files: string[] }>(
    empty
      ? []
      : [
          [
            "review-diff",
            {
              content:
                "---\nname: review-diff\ndescription: Review a change against the card's acceptance criteria before it ships\n---\n\n# Review a diff\n\nRead the **acceptance criteria** first, then the diff.\n\n## What to check\n\n- Every criterion has a test that fails without the change\n- No file outside the card's scope is touched\n- Names match `GLOSSARY.md`\n\n## Output\n\n1. A verdict: ship or rework\n2. One line per problem, with the file and the line\n\n```\nverdict: rework\nsrc/lib/age.ts:12 rounds down, the criterion says up\n```\n",
              files: ["checklist.md"],
            },
          ],
          [
            "write-article",
            {
              content:
                "---\nname: write-article\ndescription: Write a search-friendly article from a brief\n---\n\n# Write an article\n\nStart from the brief. Keep paragraphs short.\n\n- One idea per paragraph\n- Plain words\n",
              files: [],
            },
          ],
          ["house-notes", { content: "---\nname: house-notes\n---\n\nOld notes copied in by hand.\n", files: [] }],
        ],
  );
  const skillName = /^[a-z0-9][a-z0-9_-]{0,63}$/;
  const frontMatter = (text: string) => {
    const m = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(text.replace(/^\uFEFF/, ""));
    const get = (k: string) => m?.[1].split("\n").map((l) => /^(\w+):\s*(.*)$/.exec(l.trim())).find((x) => x?.[1] === k)?.[2].replace(/^["']|["']$/g, "").trim() ?? "";
    return { name: get("name"), description: get("description"), body: m ? m[2] : text };
  };
  /** The same checks the engine makes: a missing name or description, empty content, credential-like text. The message never repeats the text. */
  const skillProblems = (text: string): string[] => {
    const f = frontMatter(text);
    const out: string[] = [];
    if (!f.name) out.push("it has no name. Fix: add name: to the front matter at the top of SKILL.md.");
    if (!f.description) out.push("it has no description. Fix: add description: to the front matter, saying when to use it.");
    if (!f.body.trim()) out.push("its content is empty. Fix: write the instructions below the front matter.");
    const secret = /(gh[pousr]_[A-Za-z0-9]{20,}|github_pat_\w{20,}|sk-[A-Za-z0-9_-]{20,}|AKIA[A-Z0-9]{16}|-----BEGIN [A-Z ]*PRIVATE KEY)/;
    const at = text.split("\n").findIndex((l) => secret.test(l));
    if (at >= 0)
      out.push(`line ${at + 1} looks like a credential. Fix: remove it; keep secrets in the keychain or an environment variable, never in a file an agent reads.`);
    return out;
  };
  const BUNDLE_HEADER = "# factory-board blueprint bundle 1";
  const BUNDLE_MARK = "=== file: ";
  /** Reads a bundle like the engine does; a plain Blueprint file is a bundle of one file. */
  const parseBundle = (
    text: string,
  ): { blueprint: string; skills: Map<string, { content: string; files: Map<string, string> }>; instructions: string | null; factory: string | null } | { problems: string[] } => {
    const out = { blueprint: text, skills: new Map<string, { content: string; files: Map<string, string> }>(), instructions: null as string | null, factory: null as string | null };
    if (!text.replace(/^\uFEFF/, "").trimStart().startsWith(BUNDLE_HEADER)) return out;
    const files: [string, string][] = [];
    for (const line of text.split("\n")) {
      if (line.startsWith(BUNDLE_MARK) && line.endsWith(" ===")) files.push([line.slice(BUNDLE_MARK.length, -4).trim(), ""]);
      else if (files.length) files[files.length - 1][1] += `${line}\n`;
    }
    const problems: string[] = [];
    let haveBlueprint = false;
    out.blueprint = "";
    const seen = new Set<string>();
    for (const [path, body] of files) {
      if (seen.has(path)) {
        problems.push(`the bundle holds "${path}" twice. Fix: ask whoever shared it for a fresh export.`);
        continue;
      }
      seen.add(path);
      const parts = path.split("/");
      if (path === "blueprint.toml") {
        out.blueprint = body;
        haveBlueprint = true;
      } else if (path === "instructions.md") out.instructions = body;
      else if (path === "factory.toml") out.factory = body;
      else if (parts.length === 3 && parts[0] === "skills" && skillName.test(parts[1]) && parts[2] && !parts[2].startsWith(".") && !parts[2].includes("\\")) {
        const k = out.skills.get(parts[1]) ?? { content: "", files: new Map<string, string>() };
        if (parts[2] === "SKILL.md") k.content = body;
        else k.files.set(parts[2], body);
        out.skills.set(parts[1], k);
      } else
        problems.push(
          `the bundle holds a file "${path}" it may not. Fix: a bundle holds blueprint.toml, instructions.md, factory.toml and skills/<name>/<file>; ask whoever shared it for a fresh export.`,
        );
    }
    if (!haveBlueprint) problems.push("the bundle has no blueprint.toml. Fix: ask whoever shared it for a fresh export.");
    for (const [name, k] of out.skills)
      if (!k.content) problems.push(`the skill "${name}" in the bundle has no SKILL.md. Fix: ask whoever shared it for a fresh export.`);
    return problems.length ? { problems } : out;
  };
  /** A credential in any file of the bundle, by file and line, never repeating it. */
  const bundleCredentials = (b: { blueprint: string; skills: Map<string, { content: string; files: Map<string, string> }>; instructions: string | null }): string[] => {
    const out: string[] = [];
    const scan = (path: string, text: string) => {
      for (const p of skillProblems(text).filter((x) => x.includes("credential"))) out.push(`${path}: ${p}`);
    };
    scan("blueprint.toml", b.blueprint);
    for (const [n, k] of b.skills) {
      scan(`skills/${n}/SKILL.md`, k.content);
      for (const [f, c] of k.files) scan(`skills/${n}/${f}`, c);
    }
    if (b.instructions !== null) scan("instructions.md", b.instructions);
    return out;
  };
  /** `blueprint / phase` for each phase of the default file naming `skill = "..."`. */
  const skillUsers = (name: string): string[] => {
    const users: string[] = [];
    let wf = "";
    let phase = "";
    for (const raw of (blueprintFile ?? "").split("\n")) {
      const line = raw.trim();
      const head = /^\[\[blueprints\.([^.\]]+)\.phases\]\]$/.exec(line);
      if (head) {
        wf = head[1];
        phase = "";
      }
      const kv = /^(\w+)\s*=\s*"(.*)"$/.exec(line);
      if (kv?.[1] === "name") phase = kv[2];
      const list = /^skills\s*=\s*\[(.*)\]$/.exec(line);
      if (list && [...list[1].matchAll(/"([^"]*)"/g)].some((m) => m[1] === name)) users.push(`${wf} / ${phase}`);
    }
    return users;
  };

  // --- Skills installed on this machine, which can be copied into the Project ---
  type Installed = { name: string; invoked_as: string; source: string; content: string; files: string[] };
  const installedSkills: Installed[] = [
    { name: "review-diff", invoked_as: "review-diff", source: "~/.claude/skills", content: "---\nname: review-diff\ndescription: Review a change against the card's acceptance criteria before it ships\n---\n\nInstalled copy, differs from the Project's.\n", files: [] },
    { name: "brandkit", invoked_as: "brandkit", source: "~/.claude/skills", content: "---\nname: brandkit\ndescription: Make a brand kit from a short brief\n---\n\n# Brand kit\n\nStart from the brief.\n", files: ["palette.md", "refs/fonts.md"] },
    { name: "tdd", invoked_as: "mattpocock-skills:tdd", source: "plugin mattpocock-skills", content: "---\nname: tdd\ndescription: Test-driven development, one failing test at a time\n---\n\n# TDD\n\nRed, then green.\n", files: ["tests.md"] },
    { name: "find-skills", invoked_as: "find-skills", source: "~/.agents/skills", content: "---\nname: find-skills\ndescription: Help find an installable skill\n---\n\nSearch first.\n", files: [] },
  ];
  /** The default Blueprint's phases (name and step) read from its text, the way the engine reads the file. */
  const blueprintPhases = (): { name: string; step: StepType }[] => {
    const fallback: { name: string; step: StepType }[] = [
      { name: "Planning", step: "agent" },
      { name: "Building", step: "agent" },
      { name: "Proving", step: "checks" },
      { name: "Review", step: "approval" },
      { name: "Merge", step: "deliver" },
    ];
    const found: { name: string; step: StepType }[] = [];
    let current: Partial<{ name: string; step: StepType }> | null = null;
    const flush = () => {
      if (current?.name && current.step) found.push({ name: current.name, step: current.step });
    };
    for (const line of (blueprintFile ?? "").split("\n")) {
      const text = line.trim();
      if (/^\[\[blueprints\.[^\]]+\.phases\]\]$/.test(text)) {
        flush();
        current = {};
      } else if (text.startsWith("[")) {
        flush();
        current = null;
      } else if (current) {
        const kv = /^(name|step)\s*=\s*"([^"]*)"/.exec(text);
        if (kv?.[1] === "name") current.name = kv[2];
        if (kv?.[1] === "step") current.step = kv[2] as StepType;
      }
    }
    flush();
    // The board runs five phases: agent, agent, checks, approval, deliver. Anything else is the built-in one.
    const shape = found.map((f) => f.step).join();
    return shape === "agent,agent,checks,approval,deliver" ? found : fallback;
  };
  // `?demo=blueprints` adds a second Blueprint ("docs") with its own columns and cards, and one card
  // whose labels match both Blueprints (refused, but visible in every Inbox).
  const demoBlueprints = new URLSearchParams(location.search).get("demo") === "blueprints";
  const docsCards = new Set<number>();
  const conflictCards = new Set<number>();
  const WAIT_WORDS = "The March bank statement.";
  const DOCS_COLUMNS: { name: string; step: StepType | null; plan: boolean; phase: string; waiting_for?: string }[] = [
    { name: "Inbox", step: null, plan: false, phase: "Inbox" },
    { name: "Draft", step: "agent", plan: false, phase: "Draft" },
    { name: "Legal check", step: "task", plan: false, phase: "Legal check" },
    { name: "Bank statement", step: "wait", plan: false, phase: "Bank statement", waiting_for: WAIT_WORDS },
    { name: "Sign off", step: "approval", plan: false, phase: "Sign off" },
    { name: "Publish", step: "deliver", plan: false, phase: "Publish" },
    { name: "Done", step: null, plan: false, phase: "Done" },
  ];
  const CONFLICT_REASON =
    'this card\'s labels match more than one blueprint ("docs" and "software"). Fix: remove one of those labels from the issue.';
  const TEMPLATES = [
    { id: "software", name: "Software", summary: "Build a small fix straight away or plan the rest first, prove it with checks, review it and merge the pull request.", text: softwareToml, skills: [["plan-ticket", planTicket, ["plan-outline.md"]], ["triage-bug", triageBug, []], ["build-ticket", buildTicket, []]] as TemplateSkill[] },
    { id: "seo-article", name: "SEO article", summary: "Turn a typed brief into a draft, score it against a checklist, approve it and save it to a folder.", text: seoArticleToml, skills: [["read-seo-brief", readSeoBrief, []], ["write-seo-article", writeSeoArticle, ["article-structure.md"]]] as TemplateSkill[] },
  ];
  /** The built-in Blueprint, or that plus a second one for `?demo=blueprints`. */
  const defaultBlueprintFull = (): string => {
    const software =
      'version = 1\ndefault = "software"\n\n[blueprints.software]\n\n' +
      '[[blueprints.software.phases]]\nname = "Planning"\nstep = "agent"\nwait = true\n\n' +
      '[[blueprints.software.phases]]\nname = "Building"\nstep = "agent"\n\n' +
      '[[blueprints.software.phases]]\nname = "Proving"\nstep = "checks"\nproject_checks = true\non_fail = { back_to = "Building" }\n\n' +
      '[[blueprints.software.phases]]\nname = "Review"\nstep = "approval"\n\n' +
      '[[blueprints.software.phases]]\nname = "Merge"\nstep = "deliver"\npull_request = true\n';
    const docs =
      '\n[blueprints.docs]\nlabels = ["docs"]\n\n[[blueprints.docs.phases]]\nname = "Draft"\nstep = "agent"\ngoal = "Write the first draft from the brief"\nskills = ["write-article"]\n\n' +
      '[[blueprints.docs.phases]]\nname = "Legal check"\nstep = "task"\nprompt = "Ask legal to read the terms and reply on the card."\n\n' +
      '[[blueprints.docs.phases]]\nname = "Bank statement"\nstep = "wait"\nprompt = "The March bank statement."\nfile = "statement.pdf"\n\n' +
      '[[blueprints.docs.phases]]\nname = "Sign off"\nstep = "approval"\n\n' +
      '[[blueprints.docs.phases]]\nname = "Publish"\nstep = "deliver"\ncommands = ["./scripts/publish.sh docs"]\nsecrets = ["DOCS_PUBLISH_TOKEN"]\n';
    const demo = new URLSearchParams(window.location.search).get("demo");
    if (demo === "paths") {
      // The same phases, with a Docs phase and conditions on the paths.
      return software
        .replace('name = "Planning"\nstep = "agent"\nwait = true\n', 'name = "Planning"\nstep = "agent"\nwait = true\npaths = [{ to = "Docs", when = "only the wording a user reads needs to change, and no behaviour of the app" }, { to = "Building" }]\n')
        .replace('name = "Building"\nstep = "agent"\n', 'name = "Building"\nstep = "agent"\nquestion = { ask = "Should the export include archived cards?", when = "the issue does not say" }\npaths = [{ to = "Docs", when = "the change alters what a user reads" }, { to = "Proving" }]\n')
        .replace('[[blueprints.software.phases]]\nname = "Proving"', '[[blueprints.software.phases]]\nname = "Docs"\nstep = "agent"\npaths = [{ to = "Proving" }]\n\n[[blueprints.software.phases]]\nname = "Proving"')
        .replace('name = "Review"\nstep = "approval"\n', 'name = "Review"\nstep = "approval"\nchanges = "Docs"\n');
    }
    return demo === "blueprints" ? software + docs : software;
  };
  /** Read a blueprint file's phases the way the engine's outline does (a small reader, not a TOML parser). */
  const outlineOf = (text: string, drafted: Record<string, string> = {}): BlueprintOutline => {
    const found = new Map<string, BlueprintSummary>();
    let dflt = "";
    let phase: PhaseSummary | null = null;
    let owner: BlueprintSummary | null = null;
    type Over = { blueprint: string; phase: string; keys: Record<string, string> };
    let over = null as Over | null;
    const overrides: Over[] = [];
    /** A `paths` list still open across lines. */
    let openList: string | null = null;
    const readQuestion = (written: string) => {
      const word = (key: string): string | null => {
        const m = new RegExp(`\\b${key}\\s*=\\s*("(?:[^"\\\\]|\\\\.)*")`).exec(written);
        return m ? (JSON.parse(m[1]) as string) : null;
      };
      return { ask: word("ask") ?? "", when: word("when") };
    };
    const readPaths = (into: PhaseSummary, written: string) => {
      const word = (entry: string, key: string): string | null => {
        const m = new RegExp(`\\b${key}\\s*=\\s*("(?:[^"\\\\]|\\\\.)*")`).exec(entry);
        return m ? (JSON.parse(m[1]) as string) : null;
      };
      into.paths = [...written.matchAll(/\{[^{}]*\}/g)].map(([entry]) => ({ to: word(entry, "to") ?? "", when: word(entry, "when") }));
    };
    for (const raw of text.split("\n")) {
      const line = raw.trim();
      if (openList !== null && phase) {
        if (line.startsWith("#")) continue;
        openList += line;
        if (line.startsWith("]")) {
          readPaths(phase, openList);
          openList = null;
        }
        continue;
      }
      const phaseHead = /^\[\[blueprints\.([^.\]]+)\.phases\]\]$/.exec(line);
      const head = /^\[blueprints\.([^.\]]+)\]$/.exec(line);
      const overHead = /^\[blueprints\.([^.\]]+)\.override\.([^\]]+)\]$/.exec(line);
      if (overHead) {
        over = { blueprint: overHead[1], phase: overHead[2], keys: {} };
        overrides.push(over);
        phase = null;
        owner = null;
      } else if (head) {
        owner = { name: head[1], is_default: false, labels: [], base: null, phases: [], diagram: { nodes: [], paths: [] } };
        found.set(head[1], owner);
        phase = null;
        over = null;
      } else if (phaseHead) {
        owner = found.get(phaseHead[1]) ?? null;
        phase = { name: "", step: "agent", waits: false, on_fail: null, changed: [], skills: [], tools: [], prompt: null, goal: null, done_when: null, review: false, commands: [], problems: [] };
        owner?.phases.push(phase);
      } else if (phase) {
        const kv = /^(\w+)\s*=\s*(.*)$/.exec(line);
        if (!kv) continue;
        if (kv[1] === "name") phase.name = kv[2].replace(/"/g, "");
        if (kv[1] === "step") {
          phase.step = kv[2].replace(/"/g, "") as StepType;
          phase.waits ||= phase.step === "approval" || phase.step === "deliver" || phase.step === "task" || phase.step === "wait";
        }
        if (kv[1] === "wait" && kv[2] === "true") phase.waits = true;
        if (kv[1] === "review") phase.review = kv[2].startsWith("true");
        if (kv[1] === "commands") phase.commands = [...kv[2].matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((m) => JSON.parse(`"${m[1]}"`) as string);
        if (kv[1] === "project_checks") phase.project_checks = kv[2].startsWith("true");
        if (kv[1] === "judge_criteria") phase.judge_criteria = kv[2].startsWith("true");
        if (kv[1] === "pull_request") phase.pull_request = kv[2].startsWith("true");
        if (kv[1] === "save_to_folder") phase.save_to_folder = kv[2].startsWith("true");
        if (kv[1] === "checklist") phase.checklist = /checklist\s*=\s*"""\n?([\s\S]*?)"""/.exec(text.slice(text.indexOf(raw)))?.[1].trim() ?? kv[2].replace(/^"|"$/g, "");
        if (kv[1] === "skills") phase.skills = [...kv[2].matchAll(/"([^"]*)"/g)].map((m) => m[1]);
        if (kv[1] === "tools") phase.tools = [...kv[2].matchAll(/"([^"]*)"/g)].map((m) => m[1]);
        if (kv[1] === "prompt") phase.prompt = kv[2].replace(/^"|"$/g, "");
        if (kv[1] === "goal") phase.goal = kv[2].replace(/^"|"$/g, "");
        if (kv[1] === "done_when") phase.done_when = kv[2].replace(/^"|"$/g, "");
        if (kv[1] === "file") phase.file = kv[2].replace(/^"|"$/g, "");
        if (kv[1] === "question") phase.question = readQuestion(kv[2]);
        if (kv[1] === "approved") phase.approved = kv[2].replace(/^"|"$/g, "");
        if (kv[1] === "changes") phase.changes = kv[2].replace(/^"|"$/g, "");
        if (kv[1] === "paths") {
          if (/\]\s*(#.*)?$/.test(kv[2])) readPaths(phase, kv[2]);
          else openList = kv[2];
        }
        if (kv[1] === "on_fail") {
          const back = /back_to\s*=\s*"([^"]*)"/.exec(kv[2]);
          const retries = /retries\s*=\s*(\d+)/.exec(kv[2]);
          if (back) phase.on_fail = { back_to: back[1], retries: retries ? Number(retries[1]) : null };
        }
      } else if (over) {
        const kv = /^(\w+)\s*=\s*(.*)$/.exec(line);
        if (kv) over.keys[kv[1]] = kv[2];
      } else if (owner) {
        const base = /^base\s*=\s*"([^"]*)"/.exec(line);
        if (base) owner.base = base[1];
        if (line.startsWith("labels")) owner.labels = [...line.matchAll(/"([^"]*)"/g)].map((m) => m[1]);
      } else {
        const d = /^default\s*=\s*"([^"]*)"/.exec(line);
        if (d) dflt = d[1];
      }
    }
    // A Blueprint with a base takes the base's phases and applies its overrides, marking what differs.
    const problemsFound: string[] = [];
    const done = new Set<string>();
    const resolve = (w: BlueprintSummary, trail: string[]) => {
      if (done.has(w.name) || !w.base) return;
      const base = found.get(w.base);
      if (!base) return void problemsFound.push(`blueprint "${w.name}" is based on "${w.base}", which is not a blueprint in this file.`);
      if (trail.includes(w.base)) return void problemsFound.push(`these blueprints are based on each other in a loop: "${w.name}", "${w.base}".`);
      resolve(base, [...trail, w.name]);
      done.add(w.name);
      w.phases = base.phases.map((p) => ({ ...p, changed: [] }));
      for (const o of overrides.filter((x) => x.blueprint === w.name)) {
        const p = w.phases.find((x) => x.name === o.phase);
        if (!p) {
          problemsFound.push(`blueprint "${w.name}" overrides phase "${o.phase}", which its base "${w.base}" does not have.`);
          continue;
        }
        p.changed = Object.keys(o.keys);
        if (o.keys.skills) p.skills = [...o.keys.skills.matchAll(/"([^"]*)"/g)].map((m) => m[1]);
        if (o.keys.goal) p.goal = o.keys.goal.replace(/^"|"$/g, "");
        if (o.keys.prompt && !o.keys.goal) p.goal = o.keys.prompt.replace(/^"|"$/g, "");
        if (o.keys.done_when) p.done_when = o.keys.done_when.replace(/^"|"$/g, "");
        if (o.keys.question) p.question = readQuestion(o.keys.question);
        if (o.keys.step) p.step = o.keys.step.replace(/"/g, "") as StepType;
        if (o.keys.wait) p.waits = o.keys.wait === "true";
        if (o.keys.review) p.review = o.keys.review.startsWith("true");
        if (p.step === "approval" || p.step === "deliver" || p.step === "task" || p.step === "wait") p.waits = true;
      }
    };
    for (const w of found.values()) resolve(w, []);
    const list = [...found.values()].sort((a, b) => a.name.localeCompare(b.name));
    for (const w of list) w.is_default = w.name === dflt;
    const problems = !/^\s*version\s*=\s*1\s*$/m.test(text)
      ? ["version is not known. Fix: set version = 1."]
      : !found.has(dflt)
        ? [`default blueprint "${dflt}" is not defined. Fix: name one of the blueprints.`]
        : problemsFound;
    for (const w of list) {
      w.phases.forEach((ph, i) => {
        // An older prompt on an agent phase shows as its goal; the text changes only when saved.
        if (ph.step === "agent" && !ph.goal && ph.prompt) ph.goal = ph.prompt;
        if (ph.step !== "agent") ph.goal = null;
        if (!ph.name.trim()) ph.problems!.push("the name is empty.");
        if (ph.name === "Inbox" || ph.name === "Done") ph.problems!.push("Inbox and Done are reserved: the board keeps them for every blueprint. Fix: pick another name.");
        const targets = [...(ph.paths ?? []).map((x) => x.to), ph.approved, ph.changes].filter((x): x is string => !!x);
        for (const to of targets) {
          if (to !== "Done" && !w.phases.some((x) => x.name === to))
            ph.problems!.push(`the destination "${to}" is not a phase of this blueprint. Fix: name one of its phases, or Done.`);
          if (to === ph.name) ph.problems!.push(`the path to "${to}" leads back to the phase itself. Fix: name another phase.`);
        }
        (ph.paths ?? []).forEach((path, n, all) => {
          if (!path.when && n + 1 < all.length)
            ph.problems!.push(`only the last destination may have no condition, but the path to "${path.to}" comes before others. Fix: add when = "..." to it, or move it last.`);
          const skips = path.to === "Done" || w.phases.find((x) => x.name === path.to)?.step === "deliver";
          if (skips && ph.step !== "approval" && w.phases.some((x) => x.step === "deliver"))
            ph.problems!.push(`its path to delivery can be taken without an approval after the last agent phase (the path to "${path.to}"). Fix: send it through an approval first.`);
        });
        if (ph.on_fail && !w.phases.slice(0, i).some((x) => x.name === ph.on_fail!.back_to)) ph.problems!.push("on_fail.back_to must name an earlier phase.");
        if (ph.question && ph.step !== "agent" && ph.step !== "checks") ph.problems!.push("question belongs to an agent or checks step. The other steps already stop for a person: put it in prompt, or move the question to the phase before.");
        if (ph.question && !ph.question.ask.trim()) ph.problems!.push("the question is empty. Fix: write what to ask in ask, or remove question.");
        for (const s of ph.skills ?? []) {
          const text = drafted[`.claude/skills/${s}/SKILL.md`];
          const have = text === undefined ? skillFiles.get(s) : { content: text };
          if (!have) ph.problems!.push(`the skill "${s}" is not in this Project. Fix: write it on the Skills page, or pick another.`);
          else for (const p of skillProblems(have.content).filter((x) => x.includes("credential") || x.includes("empty"))) ph.problems!.push(`the skill "${s}" ${p}`);
        }
        if (ph.on_fail?.retries != null && (ph.on_fail.retries < 1 || ph.on_fail.retries > 10)) ph.problems!.push("on_fail.retries must be between 1 and 10.");
      });
    }
    for (const w of list) {
      w.diagram = diagramOf(text, w.name, w.base, w.phases);
      inboxIn(text, w.name).forEach((path, n, all) => {
        const no = (what: string) => problems.push(`blueprint "${w.name}", the Inbox: ${what}`);
        if (path.to !== "Done" && !w.phases.some((x) => x.name === path.to))
          no(`the destination "${path.to}" is not a phase of this blueprint. Fix: name one of its phases, or Done.`);
        if (!path.when && n + 1 < all.length)
          no(`only the last destination may have no condition, but the path to "${path.to}" comes before others. Fix: add when = "..." to it, or move it last.`);
      });
    }
    const onPhases = list.flatMap((w) => w.phases.flatMap((ph) => ph.problems!.map((x) => `blueprint "${w.name}", phase "${ph.name}": ${x}`)));
    return {
      on_disk: blueprintFile !== null,
      blueprints: problems.length ? [] : list,
      problems: [...problems, ...(problems.length ? [] : onPhases)],
      file_problems: problems,
    };
  };
  /** Commands a person approved, by Blueprint, phase and exact text: a changed command is a new one. */
  const approvedCommands = new Set<string>();
  /** Names of secrets a person stored; the mock keeps no values at all. */
  const storedSecrets = new Set<string>();
  /** The commands of each checks or deliver phase in a blueprint file, read the way the engine does. */
  const commandsOf = (text: string): PhaseCommands[] => {
    const out: PhaseCommands[] = [];
    let blueprint = "";
    let phase: { name: string; step: StepType; commands: string[] } | null = null;
    const flush = () => {
      if (phase && phase.commands.length)
        out.push({
          blueprint,
          phase: phase.name,
          step: phase.step,
          commands: phase.commands.map((command) => ({ command, approved: approvedCommands.has(`${blueprint}\n${phase!.name}\n${command}`) })),
        });
    };
    for (const raw of text.split("\n")) {
      const line = raw.trim();
      const head = /^\[\[blueprints\.([^.\]]+)\.phases\]\]$/.exec(line);
      if (head) {
        flush();
        blueprint = head[1];
        phase = { name: "", step: "agent", commands: [] };
      } else if (phase) {
        const kv = /^(\w+)\s*=\s*(.*)$/.exec(line);
        if (kv?.[1] === "name") phase.name = kv[2].replace(/"/g, "");
        if (kv?.[1] === "step") phase.step = kv[2].replace(/"/g, "") as StepType;
        if (kv?.[1] === "commands") phase.commands = [...kv[2].matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]);
      }
    }
    flush();
    return out;
  };
  const PLACE_OF_STEP: Place[] = ["planning", "building", "proving", "review", "shipped"];
  const columnDefs = (): { name: string; step: StepType | null; plan: boolean; phase: string; place: Place }[] => [
    { name: "Inbox", step: null, plan: false, phase: "Inbox", place: "inbox" },
    ...blueprintPhases().map((p, i) => ({ ...p, plan: i === 0, phase: p.name, place: PLACE_OF_STEP[i] })),
    { name: "Done", step: null, plan: false, phase: "Done", place: "shipped" },
  ];
  /** The demo's place for a card, from its phase name and whether it waits. */
  /** Names a started card still holds from an older version of the file, and the place they stood for. */
  const retired = new Map<string, Place>();
  const ph = (c: Pick<Card, "id" | "phase" | "waiting">): Place => {
    if (docsCards.has(c.id) || conflictCards.has(c.id)) {
      return c.phase === "Inbox" ? "inbox" : c.phase === "Draft" ? "building" : c.phase === "Sign off" ? "review" : "shipped";
    }
    if (c.waiting) return "ready";
    return columnDefs().find((d) => d.name === c.phase)?.place ?? retired.get(c.phase) ?? "inbox";
  };
  /** The Blueprint's name for a place. */
  const nm = (p: Place) => columnDefs().find((d) => d.place === (p === "ready" ? "building" : p))?.name ?? p;

  // Past runs, so the Activity page has history on a seeded board. Each ties to a seeded card.
  const t0 = nowSec();
  const ago = (days: number, hours = 0) => t0 - days * DAY - hours * 3600;
  const ledger: LedgerEntry[] = empty
    ? []
    : [
        { card: 4, at: ago(8), kind: "build", cost: 0.84, turns: 31, secs: 1900 },
        { card: 4, at: ago(7, 3), kind: "build", cost: 0.52, turns: 22, secs: 1200 },
        { card: 5, at: ago(5, 20), kind: "plan", cost: 0.15, turns: 7, secs: 240 },
        { card: 9, at: ago(4, 20), kind: "build", cost: 0.93, turns: 36, secs: 2300 },
        { card: 9, at: ago(3, 10), kind: "build", cost: 0.61, turns: 24, secs: 1500 },
        { card: 6, at: ago(3), kind: "plan", cost: 0.12, turns: 6, secs: 200 },
        { card: 11, at: ago(3), kind: "build", cost: 0.77, turns: 29, secs: 1700 },
        { card: 13, at: ago(2, 12), kind: "build", cost: 0.71, turns: 27, secs: 1600 },
        { card: 17, at: ago(2, 2), kind: "build", cost: 0.48, turns: 40, secs: 2600 },
        { card: 10, at: ago(1, 3), kind: "plan", cost: 0.1, turns: 5, secs: 150 },
        { card: 8, at: ago(1, 5), kind: "build", cost: 1.21, turns: 44, secs: 2900 },
        { card: 13, at: ago(0, 9), kind: "build", cost: 0.39, turns: 15, secs: 900 },
        { card: 11, at: ago(0, 6), kind: "build", cost: 0.66, turns: 26, secs: 1500 },
        { card: 20, at: ago(0, 4), kind: "build", cost: 0.31, turns: 12, secs: 800 },
      ];

  // The Orchestrator's switch drives the simulated board; its tick lives further down.
  const ap = { enabled: false };
  const needsListeners = new Set<(n: NeedsYou) => void>();

  /** Files the demo "saved", by destination folder, so a second save to the same place asks first. */
  const savedFiles = new Map<string, string[]>();
  const get = (id: number): Rec => {
    const r = recs.get(id);
    if (!r) throw new Error(`Card #${id} does not exist on this board`);
    return r;
  };
  const folderDemo = new URLSearchParams(location.search).get("demo") === "folder";
  const log = (r: Rec, kind: TimelineKind, text: string, delivered = true) => {
    r.timeline.push({ at: nowSec(), kind, text, delivered });
  };
  const place = (r: Rec, at: Place, status: Card["status"]) => {
    r.card.phase = nm(at);
    r.card.waiting = at === "ready";
    r.card.status = status;
    readyOrder = readyOrder.filter((id) => id !== r.card.id);
    if (at === "ready") readyOrder.push(r.card.id);
  };
  /** The engine's rule, roughly: no moves while running, no passing the plan gate, merge not move. */
  const movesOf = (r: Rec) => {
    if (r.card.status === "running") return [];
    const places: Place[] = ORDER.filter((p) => p !== "ready");
    const here = places.indexOf(ph(r.card) === "ready" ? "building" : ph(r.card));
    return places.flatMap((place, i) => {
      if (i === here) return [];
      if (ph(r.card) === "planning" && place === "building" && r.plan?.state !== "approved") return [];
      if (place === "shipped" && (r.pr || r.savesToFolder)) return [];
      const skips = here >= 0 && i > here + 1 ? places.slice(here + 1, i).map((p) => nm(p)) : [];
      return [{ phase: place === "shipped" ? "Done" : nm(place), skips }];
    });
  };
  /** A card of the demo's repo, or with `local` one made on the board, numbered `L-{local}`. */
  const create = (partial: Omit<Card, "id" | "created_at" | "phase" | "waiting" | "origin"> & { phase: Place }, over: Partial<Rec> = {}, local?: number): Rec => {
    const id = local === undefined ? nextId++ : LOCAL_ID_BASE + local;
    const origin =
      local === undefined ? (sourceChoice.kind === "dpaperwork" ? taskOrigin(id) : issueOrigin(id)) : { source: "board", key: "", label: `L-${local}`, url: null };
    const card: Card = { ...partial, phase: nm(partial.phase), waiting: partial.phase === "ready", id, created_at: nowSec(), origin };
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
    if (card.waiting) readyOrder.push(id);
    return r;
  };
  const cards = () => [...recs.values()].map((r) => r.card);
  // `?demo=codebases`: one Factory, two Codebases. Each card is built in one; the first by default.
  const demoCodebases = new URLSearchParams(location.search).get("demo") === "codebases";
  const codebaseList: Codebase[] = demoCodebases
    ? [
        { name: "api", folder: "/demo/acme-api", git: true, owns: "the HTTP API, the database and its migrations" },
        { name: "ui", folder: "/demo/acme-ui", git: true, owns: "the React app: screens, styles and components" },
      ]
    : [];
  const cardCodebase = new Map<number, string>();
  if (demoCodebases) cards().forEach((c, i) => cardCodebase.set(c.id, codebaseList[i % 2 === 0 ? 0 : 1].folder));
  /** The card's Codebase: its own, else the first. Nothing unless the Factory has several. */
  const codebaseOf = (card: number): Codebase | null =>
    codebaseList.length < 2 ? null : (codebaseList.find((c) => c.folder === cardCodebase.get(card)) ?? codebaseList[0]);
  /** What each plan says about its card's Codebase: the folder (null when it could not tell), why, and its Question. */
  const planCodebase = new Map<number, { folder: string | null; reason: string; question: number | null }>();
  const codebaseNames = (list: Card[]) => Object.fromEntries(list.flatMap((c) => { const cb = codebaseOf(c.id); return cb ? [[c.id, cb.name]] : []; }));
  if (demoBlueprints) {
    const writing = create({ title: "Write the onboarding guide", kind: "idea", status: "idle", phase: "inbox" });
    const drafting = create({ title: "Draft the release notes", kind: "idea", status: "idle", phase: "inbox" });
    drafting.card.phase = "Draft";
    const review = create({ title: "Edit the pricing page copy", kind: "idea", status: "idle", phase: "inbox" });
    review.card.phase = "Sign off";
    const legal = create({ title: "Review the pricing terms", kind: "idea", status: "idle", phase: "inbox" });
    legal.card.phase = "Legal check";
    docsCards.add(legal.card.id);
    const statement = create({ title: "Close the March books", kind: "idea", status: "idle", phase: "inbox" });
    statement.card.phase = "Bank statement";
    docsCards.add(statement.card.id);
    const both = create({ title: "Tidy the changelog", kind: "idea", status: "idle", phase: "inbox" });
    [writing, drafting, review].forEach((r) => docsCards.add(r.card.id));
    conflictCards.add(both.card.id);
  }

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
      if (r.card.status !== "running" || ph(r.card) !== "building") continue;
      // While the Orchestrator drives the board its own tick reports progress.
      if (ap.enabled) continue;
      log(r, { type: "run_progress" }, progress[tick % progress.length]);
    }
    tick += 1;
  }, 7000);

  /** A docs card sitting in the person's task phase: the agent and the Orchestrator never move it on. */
  const taskOf = (c: Card) => (docsCards.has(c.id) && c.phase === "Legal check" ? { phase: c.phase, instructions: "Ask legal to read the terms and reply on the card." } : null);
  /** A docs card in the wait phase: it waits for a file or a person, and no run starts. */
  const waitOf = (c: Card) => (docsCards.has(c.id) && c.phase === "Bank statement" ? { phase: c.phase, description: WAIT_WORDS, file: "statement.pdf" } : null);
  /** Questions the demo Orchestrator asked; a Worker's go to the Orchestrator, which answers them itself. */
  const questions: Question[] = [];
  /** The status each card had when a phase's question stopped it, given back with the answer. */
  const statusBefore = new Map<number, Card["status"]>();
  // `?demo=paths` shows a phase's own question waiting on the card that is in Building.
  const asked = new URLSearchParams(location.search).get("demo") === "paths" ? cards().find((c) => c.phase === "Building" && c.status === "idle" && c.kind !== "spec") : undefined;
  if (asked) {
    const text = "Should the export include archived cards?";
    statusBefore.set(100, asked.status);
    asked.status = "needs_you";
    questions.push({ id: 100, card: asked.id, from: "phase", phase: asked.phase, when: "the issue does not say", to: "founder", text, asked_at: nowSec(), passed: false, answer: null, answered_at: null });
    log(recs.get(asked.id)!, { type: "question_asked", id: 100 }, `The Blueprint asks you: ${text}`);
  }
  /** The card went on: its phase's question is no longer waited for. */
  const withdraw = (card: number) => {
    for (const q of questions) if (q.card === card && q.from === "phase" && q.answer === null) q.withdrawn = true;
  };
  const sinceMap = (list: Card[]) => Object.fromEntries(list.map((c) => [c.id, sinceOf(get(c.id))]));
  const review = (): MorningReview => {
    // Specs are rollups, not cards on the board.
      const all = cards().filter((c) => c.kind !== "spec");
    const taken = new Set<number>();
    const pick = (test: (c: Card) => boolean) => {
      const list = all.filter((c) => !taken.has(c.id) && test(c));
      list.forEach((c) => taken.add(c.id));
      return list;
    };
    const needs_you = pick((c) => c.status === "needs_you" || taskOf(c) !== null);
    const failed = pick((c) => c.status === "failed");
    const inbox_ideas = pick((c) => ph(c) === "inbox" && c.kind === "idea" && c.status === "idle");
    const ready = readyOrder.map((id) => recs.get(id)!.card).filter((c) => !taken.has(c.id) && ph(c) === "ready");
    ready.forEach((c) => taken.add(c.id));
    const in_review = pick((c) => ph(c) === "review" && c.status === "idle");
    const running = pick((c) => c.status === "running");
    return clone({ since: sinceMap(all), needs_you, failed, inbox_ideas, ready, running, in_review, questions: questions.filter((q) => q.answer === null && !q.withdrawn) });
  };

  const unprovedOf = (r: Rec) => r.criteria.filter((c) => c.state === "pending" || c.state === "unproved");

  // --- The Orchestrator (simulated) ---
  const buildTicks = new Map<number, number>();
  const progressNow = (r: Rec) => progress[(buildTicks.get(r.card.id) ?? 0) % progress.length];
  const notice = (r: Rec, reason: string) => needsListeners.forEach((l) => l({ card: r.card.id, reason }));
  /** What the Orchestrator decided on a card, on that card's timeline. */
  const did = (r: Rec, text: string) => log(r, { type: "decision" }, text);

  /** What stands in the way of overriding a run's failed review, as the engine decides it. */
  const reviewOverrideBar = (r: Rec, run: number): { why: string } | { moveTo: string } | null => {
    const found = r.proving?.runs.find((x) => x.number === run);
    const review = found?.review;
    if (r.card.status === "running") return { why: `Card #${r.card.id} is running. Fix: wait for the run to end.` };
    if (!found || !review || review.status !== "failed") return { why: `The review of run ${run} did not fail, so there is nothing to override.` };
    if (review.overridden) return { why: `The review of run ${run} is already overridden.` };
    if (review.no_answer) return { why: `The reviewer gave no verdict on run ${run}, so nobody has read this work. Fix: run Proving again.` };
    if (found.superseded) return { why: `The card's work has changed since run ${run}. Fix: run Proving again.` };
    if (r.proving?.runs[r.proving.runs.length - 1] !== found) return { why: `Run ${run} is not the latest Proving run.` };
    return r.card.phase === nm("proving") ? null : { moveTo: nm("proving") };
  };

  /**
   * One Proving run; true when it passed. With the reviewer on, a card's first review finds
   * something and sends it back, and a later one finds nothing. The founder's criterion and
   * checklist overrides are kept, as the engine keeps them; a review override never is.
   */
  const proveNow = (r: Rec): boolean => {
    const record = (r.proving = r.proving ?? { runs: [], retries_used: 0, stopped: null, approved_unproved: [] });
    const flows = outlineOf(blueprintFile ?? defaultBlueprintFull()).blueprints;
    const flow = flows.find((w) => w.is_default) ?? flows[0];
    const reviews = !!flow?.phases.find((p) => p.name === r.card.phase)?.review || record.runs.some((x) => x.review && x.review.status !== "off");
    const before = reviews ? [...record.runs].reverse().find((x) => !x.superseded) : undefined;
    const found = reviews && !record.runs.some((x) => x.review?.status === "passed" || x.review?.status === "failed");
    const number = record.runs.length + 1;
    const finding = { where: "src/lib/age.ts:12", tried: "Read a timestamp one second in the future", happened: "It shows \"-1 minutes ago\"." };
    const e2e: CheckResult = { name: "End-to-end suite", command: "", status: "skipped", log: "", log_tail: "No end-to-end command is configured ([review] e2e in project.toml)." };
    record.runs.push({
      number,
      at: nowSec(),
      checks: [{ name: "build", command: "pnpm build", status: "passed", log: "", log_tail: "" }],
      proofs: [],
      checklist: clone((before?.checklist ?? []).filter((c) => c.overridden)),
      verdicts: clone((before?.verdicts ?? []).filter((v) => v.overridden)),
      review: !reviews
        ? undefined
        : {
            status: found ? "failed" : "passed",
            reason: found ? "Problems found." : "Nothing found.",
            findings: found ? [finding] : [],
            e2e,
            held: found ? r.criteria.flatMap((c): [number, string][] => (c.evidence && c.state !== "proved" ? [[c.number, c.evidence]] : [])) : [],
          },
      passed: !found,
      explanation: found ? `The reviewer found problems:\n- ${finding.where}: tried ${finding.tried}; happened: ${finding.happened}` : null,
      failure: found ? "wrong" : null,
    });
    record.stopped = null;
    if (found) {
      record.retries_used += 1;
      log(r, { type: "proving_failed" }, `Proving run ${number} failed: the reviewer found problems. Sent back to ${nm("building")} with the findings.`);
      log(r, { type: "moved", from: nm("proving"), to: nm("building"), by: "agent" }, `Moved from ${nm("proving")} to ${nm("building")} by the agent.`);
      place(r, "building", "idle");
    } else {
      for (const [n, link] of before?.review?.held ?? []) {
        const c = r.criteria.find((x) => x.number === n);
        if (c) Object.assign(c, { state: "proved", evidence: link });
      }
      r.card.status = "needs_you";
      log(r, { type: "proving_passed" }, `Proving run ${number} passed.`);
    }
    return !found;
  };

  const activeSlots = () => cards().filter((c) => c.status === "running" && (ph(c) === "building" || ph(c) === "proving")).length;

  /** One turn: each card gets at most one step, and nothing ever passes a founder gate. */
  const orchestratorTick = () => {
    if (!ap.enabled) return;
    const touched = new Set<number>();
    const all = [...recs.values()];

    // Proving that was running finishes; the card then waits for the founder to send it to review.
    for (const r of all.filter((x) => ph(x.card) === "proving" && x.card.status === "running")) {
      touched.add(r.card.id);
      if (!proveNow(r)) continue;
      did(r, "Proving passed and the project file does not let the Orchestrator open the pull request: ready to send to review. Sending it is yours.");
      notice(r, "Ready to send to review.");
    }

    // Building cards report progress, and a clean finished build moves to Proving (the agent edge).
    for (const r of all.filter((x) => ph(x.card) === "building" && x.card.status === "running" && !touched.has(x.card.id))) {
      const n = (buildTicks.get(r.card.id) ?? 0) + 1;
      buildTicks.set(r.card.id, n);
      if (n < BUILD_TICKS) {
        log(r, { type: "run_progress" }, progressNow(r));
        continue;
      }
      buildTicks.delete(r.card.id);
      const started = [...r.timeline].reverse().find((e) => e.kind.type === "run_started")?.at ?? nowSec() - 60;
      ledger.push({ card: r.card.id, at: nowSec(), kind: "build", cost: 0.4 + 0.07 * n, turns: 14 + 3 * n, secs: Math.max(1, nowSec() - started) });
      log(r, { type: "run_ended" }, "The build finished cleanly.");
      place(r, "proving", "idle");
      log(r, { type: "moved", from: nm("building"), to: nm("proving"), by: "agent" }, `Moved from ${nm("building")} to ${nm("proving")} by the agent.`);
      did(r, "The Orchestrator moved this to Proving because the build finished cleanly.");
      touched.add(r.card.id);
    }

    // Proving starts for builds that have not been proved yet.
    for (const r of all.filter((x) => ph(x.card) === "proving" && x.card.status === "idle" && !touched.has(x.card.id))) {
      if (activeSlots() >= CONCURRENCY) break;
      r.card.status = "running";
      log(r, { type: "proving_started" }, "Proving started: running the Checks.");
      did(r, "The Orchestrator ran Proving on the finished build.");
      touched.add(r.card.id);
    }

    // Ready cards start building in the founder's order while a slot is free.
    for (const id of [...readyOrder]) {
      if (activeSlots() >= CONCURRENCY) break;
      const r = get(id);
      if (r.card.kind !== "ticket" || touched.has(id)) continue;
      place(r, "building", "running");
      log(r, { type: "moved", from: nm("building"), to: nm("building"), by: "agent" }, `Started in ${nm("building")} by the agent.`);
      buildTicks.set(id, 0);
      log(r, { type: "run_started" }, `Building started in worktree card-${id}.`);
      log(r, { type: "run_progress" }, "Reading the plan and the affected files.");
      did(r, "The Orchestrator started a Worker on this card.");
      touched.add(id);
    }

    // A Ticket in Planning with no plan gets one drafted; approving it stays with the founder.
    for (const r of all.filter((x) => ph(x.card) === "planning" && x.card.kind === "ticket" && x.card.status === "idle" && !x.plan)) {
      r.plan = {
        summary: "Read the affected modules, change them in two steps, and add a test for each criterion.",
        proof_kinds: ["behaviour_or_data"],
        pr_group: [r.card.id],
        state: "proposed",
        notes: [],
        approved_at: null,
      };
      r.card.status = "needs_you";
      log(r, { type: "plan_drafted" }, "The planning agent drafted a plan.");
      did(r, "The Orchestrator drafted a plan. Approving it is yours.");
      notice(r, "A plan is ready for your approval.");
    }

  };

  let apTimer: ReturnType<typeof setInterval> | null = null;
  let apKick: ReturnType<typeof setTimeout> | null = null;
  const stopTimers = () => {
    if (apTimer) clearInterval(apTimer);
    if (apKick) clearTimeout(apKick);
    apTimer = null;
    apKick = null;
  };

  // --- Activity, derived from the demo board and its ledger ---
  const deliveryNow = (days: number | null): DeliveryFigures => {
    const from = days === null ? 0 : (Math.floor(nowSec() / DAY) - (days - 1)) * DAY;
    const all = [...recs.values()];
    const done = all.flatMap((r) => {
      if (r.card.kind !== "idea" && r.card.kind !== "ticket") return [];
      const move = [...r.timeline].reverse().find((e) => e.kind.type === "moved");
      const at = move?.at ?? sinceOf(r);
      return ph(r.card) === "shipped" && at >= from ? [{ r, at }] : [];
    });
    const kinds = new Map<StopKind, { kind: StopKind; count: number; waited_secs: number }>();
    let stops = 0;
    for (const s of all.flatMap(stopsOf).filter((s) => s.started >= from)) {
      const k = kinds.get(s.kind) ?? { kind: s.kind, count: 0, waited_secs: 0 };
      kinds.set(s.kind, { ...k, count: k.count + 1, waited_secs: k.waited_secs + s.waited_secs });
      stops += 1;
    }
    const cost = ledger.filter((e) => e.at >= from).reduce((n, e) => n + e.cost, 0);
    const per = (n: number) => (done.length === 0 ? null : n / done.length);
    return {
      delivered: done.length,
      cost_usd: cost,
      cost_per_delivered_usd: per(cost),
      avg_secs_to_delivered: per(done.reduce((n, d) => n + (d.at - d.r.card.created_at), 0)),
      stops_since: Math.min(...all.map((r) => r.card.created_at)),
      stops,
      stops_per_delivered: per(stops),
      kinds: [...kinds.values()].sort((a, b) => b.count - a.count || b.waited_secs - a.waited_secs),
    };
  };

  const activityNow = (): Activity => {
    const now = nowSec();
    const dayStart = (t: number) => Math.floor(t / DAY) * DAY;
    const today0 = dayStart(now);
    const sum = (list: LedgerEntry[]) => Math.round(list.reduce((n, e) => n + e.cost, 0) * 100) / 100;
    // A test Card is left out of every figure.
    const all = [...recs.values()];
    const mine = new Set(all.map((r) => r.card.id));
    const led = ledger.filter((e) => mine.has(e.card));
    const week = led.filter((e) => e.at >= today0 - 6 * DAY);
    type Moved = Extract<TimelineKind, { type: "moved" }>;

    const cardsAct = all
      .map((r) => {
        const mine = led.filter((e) => e.card === r.card.id);
        const moves = r.timeline.filter((e) => e.kind.type === "moved");
        const trail: { phase: string; from: number }[] = [];
        if (moves.length === 0) trail.push({ phase: r.card.phase, from: r.card.created_at });
        else {
          trail.push({ phase: (moves[0].kind as Moved).from, from: r.card.created_at });
          for (const m of moves) trail.push({ phase: (m.kind as Moved).to, from: m.at });
        }
        const phase_secs = trail.map((t, i) => ({ phase: t.phase, secs: Math.max(0, (trail[i + 1]?.from ?? now) - t.from) }));
        return {
          card: r.card.id,
          title: r.card.title,
          phase: r.card.phase,
          cost_usd: Math.round(mine.reduce((n, e) => n + e.cost, 0) * 100) / 100,
          turns: mine.reduce((n, e) => n + e.turns, 0),
          agent_runs: mine.length,
          proving_runs: r.proving?.runs.length ?? 0,
          phase_secs,
        };
      })
      .filter((c) => c.agent_runs > 0 || c.proving_runs > 0)
      .sort((a, b) => b.cost_usd - a.cost_usd);

    const runs_per_day = Array.from({ length: 14 }, (_, i) => {
      const start = today0 - (13 - i) * DAY;
      const inDay = (t: number) => t >= start && t < start + DAY;
      return {
        day: new Date(start * 1000).toISOString().slice(0, 10),
        agent_runs: led.filter((e) => inDay(e.at)).length,
        proving_runs: all.reduce((n, r) => n + (r.proving?.runs.filter((x) => inDay(x.at)).length ?? 0), 0),
      };
    });

    const results = all.flatMap((r) => r.proving?.runs.flatMap((x) => x.checks) ?? []).filter((c) => c.status !== "skipped");
    const shipped = all.filter((r) => ph(r.card) === "shipped" && (r.card.kind === "idea" || r.card.kind === "ticket"));
    const spans = shipped.flatMap((r) => {
      const end = [...r.timeline].reverse().find((e) => e.kind.type === "pull_request_merged")?.at;
      return end ? [end - r.card.created_at] : [];
    });

    return clone({
      running: all
        .filter((r) => r.card.status === "running")
        .map((r) => ({
          card: r.card.id,
          title: r.card.title,
          phase: r.card.phase,
          started_at: [...r.timeline].reverse().find((e) => e.kind.type === "run_started" || e.kind.type === "proving_started")?.at ?? null,
          progress: r.timeline.filter((e) => e.kind.type === "run_progress").slice(-3).map((e) => e.text),
        })),
      spend: { today: sum(led.filter((e) => e.at >= today0)), this_week: sum(week), total: sum(led) },
      cards: cardsAct,
      runs_per_day,
      checks_passed: results.filter((c) => c.status === "passed").length,
      checks_run: results.length,
      check_pass_rate: results.length === 0 ? null : results.filter((c) => c.status === "passed").length / results.length,
      avg_inbox_to_shipped_secs: spans.length === 0 ? null : spans.reduce((n, x) => n + x, 0) / spans.length,
    });
  };

  /** A file of the Project as a setup, or a new Factory, writes it. */
  const writeProjectFile = async (path: string, text: string) => {
    if (path === "blueprint.toml") await engine.saveBlueprint("", text, null);
    else if (path === "project.toml") projectFile = text;
    else {
      const name = /^\.claude\/skills\/([^/]+)\/SKILL\.md$/.exec(path)?.[1];
      if (name) skillFiles.set(name, { content: text, files: skillFiles.get(name)?.files ?? [] });
    }
  };
  const approveCommandList = (list: PhaseCommands[]) =>
    list.forEach((p) => p.commands.forEach((c) => approvedCommands.add(`${p.blueprint}\n${p.phase}\n${c.command}`)));

  // --- Setup: say how you work, read the draft, accept it ---
  const setup = createSetup({
    templates: TEMPLATES.map((x) => ({ id: x.id, text: x.text, skills: x.skills.map(([name, text]) => ({ name, text })) })),
    outlineOf,
    commandsOf,
    read: (path) => {
      if (path === "blueprint.toml") return blueprintFile;
      if (path === "project.toml") return projectFile;
      return skillFiles.get(/^\.claude\/skills\/([^/]+)\/SKILL\.md$/.exec(path)?.[1] ?? "")?.content ?? null;
    },
    write: writeProjectFile,
    approve: approveCommandList,
    defaultBlueprint: defaultBlueprintFull,
    hasGit: () => demoFolderSlug(readRepoFolder()) !== null || !empty,
    defaultConfig: demoConfig,
  });

  // Several Factories: each keeps its own Cards. Opening one puts its board in place of the open
  // one's; nothing is shared. `?demo=factories` has a second Factory with a board of its own.
  const boards = new Map<string, { recs: [number, Rec][]; readyOrder: number[]; nextId: number }>();
  const switchBoard = (from: string, to: string, fresh = false) => {
    boards.set(from, { recs: [...recs], readyOrder: [...readyOrder], nextId });
    const next = boards.get(to) ?? { recs: [], readyOrder: [], nextId: fresh ? 9000 + boards.size * 1000 : 1 };
    recs.clear();
    next.recs.forEach(([k, v]) => recs.set(k, v));
    readyOrder = [...next.readyOrder];
    nextId = next.nextId;
  };
  if (demoFlag === "factories") {
    // The second Factory's board, made now and put aside until it is opened.
    const home = { recs: [...recs], readyOrder: [...readyOrder], nextId };
    recs.clear();
    readyOrder = [];
    nextId = 8000;
    create({ title: "Write the pricing page article", kind: "idea", status: "idle", phase: "inbox" });
    create({ title: "Find questions people ask about issue trackers", kind: "ticket", status: "idle", phase: "ready" });
    create({ title: "Publish the getting-started article", kind: "ticket", status: "idle", phase: "shipped" });
    boards.set("factory-2", { recs: [...recs], readyOrder: [...readyOrder], nextId });
    recs.clear();
    home.recs.forEach(([k, v]) => recs.set(k, v));
    readyOrder = home.readyOrder;
    nextId = home.nextId;
  }

  // The new-factory flow: the draft, read into files and commands, and nothing written before Create.
  const factories = createFactories({
    switchBoard,
    several: demoFlag === "factories",
    templates: TEMPLATES.map((x) => ({ id: x.id, text: x.text, skills: x.skills.map(([name, text]) => ({ name, text })) })),
    way: setup.way,
    defaultConfig: demoConfig,
    // Bundles: the same reading the Blueprint import uses, and the open Blueprint as a bundle to export.
    bundle: {
      preview: (text) => engine.previewBlueprintImport("", text),
      parse: parseBundle,
      exportBlueprint: () => {
        const text = blueprintFile ?? defaultBlueprintFull();
        const name = /^default\s*=\s*"(.+)"/m.exec(text)?.[1] ?? outlineOf(text).blueprints[0]?.name ?? "";
        return engine.exportBlueprint("", name);
      },
    },
    empty,
    // Creating writes the first Codebase's files into the demo board and approves what was shown.
    write: writeProjectFile,
    approve: approveCommandList,
    // Read when asked: the repo list is made further down, and follows the demo's sign-in.
    repos: () => repos.list(),
    login: "samjoshuva",
    // Creating makes the chosen Source the demo board's.
    useSource: (choice) => {
      sourceChoice = choice;
      syncFilter = choice.kind === "dpaperwork" ? { mode: { labels: ["factory"] }, include_closed: false } : { mode: "inbox", include_closed: false };
    },
  });

  // `?demo=notready`: a Check fails on the base branch and the screenshot browser is missing, so two Ready Cards wait.
  const readinessDemo = createReadiness({
    broken: new URLSearchParams(location.search).get("demo") === "notready",
    holdable: () => [...readyOrder],
    // `?demo=codebases`: the API fails on its base branch; the UI is fine, so only the API's Cards wait.
    codebases: demoCodebases ? { folderOf: (card) => codebaseOf(card)?.folder ?? null, broken: [codebaseList[0].folder] } : undefined,
    browserInstalled: () => browserInfo.installed,
    draft: (words) => setup.engine.draftSetup("/demo/board", words),
    makeTicket: (item, output) => {
      const check = item.replace(/^Check /, "");
      const r = create(
        { title: `Make the ${check} Check pass on the base branch`, kind: "ticket", phase: "ready", status: "idle" },
        {
          criteria: [{ number: 1, text: `The ${check} Check passes on the base branch.`, state: "pending", evidence: null }],
          plan: { summary: `Make the ${check} Check pass on the base branch.`, proof_kinds: ["none"], pr_group: [], state: "approved", notes: [], approved_at: nowSec() },
          body: `The ${check} Check fails on the base branch.\n\n${output}`,
        },
      );
      place(r, "ready", "idle");
      log(r, { type: "promoted" }, `Made from the Project's list: ${item} fails on the base branch`);
      return r.card.id;
    },
    start: async (card, note) => {
      log(get(card), { type: "decision" }, `Started anyway by the founder, though the Project is not ready: ${note}`);
      await engine.startRun(card, "", null, false);
    },
  });

  const engine: Engine = {
    ...setup.engine,
    startRun: async (card, _repo, _prompt, resume) => {
      const r = get(card);
      const waits = resume ? null : readinessDemo.holds(card);
      if (waits) {
        log(r, { type: "decision" }, `Waits for the Project: ${waits.join(", ")}. It starts by itself once they are ready.`);
        throw new Error(`card #${card} waits for the Project: ${waits.join(", ")}. It starts by itself once they are ready, or a person can start it anyway with a note.`);
      }
      // The phase's skills: a missing or invalid one stops the run before it starts, saying which.
      const here = outlineOf(blueprintFile ?? defaultBlueprintFull()).blueprints.find((w) => w.is_default)?.phases.find((p) => p.name === r.card.phase);
      const given = resume ? (r.run?.skills ?? []) : (here?.skills ?? []);
      if (!resume && here?.problems?.some((x) => x.startsWith("the skill "))) {
        throw new Error(`the phase "${here.name}" cannot run: ${here.problems.filter((x) => x.startsWith("the skill ")).join(" ")}`);
      }
      r.card.status = "running";
      const run: RunSummary = { state: "running", resumable: true, has_worktree: true, discardable: false, reason: null, brief: null, skills: given };
      r.run = run;
      log(r, { type: "run_started" }, resume ? "Resumed from the stored session." : "Started a fresh run.");
      setTimeout(() => {
        // Stopped or restarted since: this run's ending no longer happens.
        if (r.run !== run) return;
        r.run = { ...run, state: "completed", discardable: true };
        ledger.push({ card, at: nowSec(), kind: "build", cost: 0.35, turns: 13, secs: 4 });
        log(r, { type: "run_ended" }, "The build finished cleanly.");
        if (folderDemo) {
          const v = { id: `v${(r.versions?.length ?? 0) + 1}`, at: nowSec(), label: "After a run" };
          (r.versions ??= []).push(v);
          log(r, { type: "version_kept" }, `Version ${v.id} kept: the run changed the folder`);
        }
        place(r, "proving", "idle");
        log(r, { type: "moved", from: nm("building"), to: nm("proving"), by: "agent" }, `Moved from ${nm("building")} to ${nm("proving")} by the agent.`);
      }, 4000);
      return delay(undefined);
    },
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
    reopenProposal: async (retro, number) => {
      const p = get(retro).retro?.proposals.find((x) => x.number === number);
      if (!p || p.state === "proposed" || p.change !== null || p.idea !== null) throw new Error("That decision cannot be taken back");
      p.state = "proposed";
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
        if (codebaseList.length > 1) {
          // As the engine does: a person's earlier pick stands; else the plan reads what each owns, or asks.
          const earlier = planCodebase.get(card)?.question;
          const q = earlier ? questions.find((x) => x.id === earlier) : undefined;
          if (q && q.answer === null) q.withdrawn = true;
          const words = r.card.title.toLowerCase().split(/\W+/);
          const hit = codebaseList.find((c) => c.owns.toLowerCase().split(/\W+/).some((w) => w.length > 3 && words.includes(w)));
          if (hit) planCodebase.set(card, { folder: hit.folder, reason: `The title is about what ${hit.name} owns: ${hit.owns}.`, question: null });
          else {
            const id = Math.max(100, ...questions.map((x) => x.id)) + 1;
            const text = `Which Codebase is this Card built in? The plan could not tell. The choices: ${codebaseList.map((c) => `${c.name} (${c.owns})`).join("; ")}. Pick one on the plan, or answer here with its name.`;
            questions.push({ id, card, from: "orchestrator", to: "founder", text, asked_at: nowSec(), passed: false, answer: null, answered_at: null });
            planCodebase.set(card, { folder: null, reason: "Nothing in the Card says which Codebase owns it.", question: id });
          }
        }
      }, 1800);
      return delay(undefined);
    },
    approvePlan: async (card) => {
      const r = get(card);
      if (!r.plan) throw new Error("This card has no plan to approve");
      const where = planCodebase.get(card);
      if (where && where.folder === null) throw new Error(`Card #${card}'s plan does not say which Codebase it is built in. Fix: pick one on the plan, or answer the Question.`);
      if (where?.folder) cardCodebase.set(card, where.folder);
      r.plan.state = "approved";
      r.plan.approved_at = nowSec();
      place(r, "ready", "idle");
      log(r, { type: "plan_approved" }, `You approved the plan. The card is waiting in ${nm("building")}.`);
      return delay(undefined);
    },
    completeTask: async (card) => {
      const r = get(card);
      const task = taskOf(r.card);
      if (!task) throw new Error(`Card #${card} is not in a person's task. Fix: only a card waiting on a task can be marked done.`);
      const to = "Bank statement";
      r.card.phase = to;
      log(r, { type: "task_done", phase: task.phase }, `You marked the task in ${task.phase} done. Moved to ${to}.`);
      return delay(undefined, 60);
    },
    completeWait: async (card) => {
      const r = get(card);
      const wait = waitOf(r.card);
      if (!wait) throw new Error(`Card #${card} is not in a wait. Fix: only a card waiting on something can be marked done.`);
      const to = "Sign off";
      r.card.phase = to;
      log(r, { type: "wait_ended", phase: wait.phase, file: null }, `You marked the wait in ${wait.phase} done. Moved to ${to}.`);
      return delay(undefined, 60);
    },
    useCurrentBlueprint: async (card) => {
      const r = get(card);
      const update = r.blueprintUpdate;
      if (!update) throw new Error("This card already follows the current version");
      if (r.card.status === "running")
        throw new Error(`card #${card} has a run going. Fix: wait for it to stop, then move it to the new version.`);
      const from = r.card.phase;
      r.card.phase = update.lands_in;
      r.blueprintUpdate = null;
      log(r, { type: "moved", from, to: update.lands_in, by: "founder" }, `You moved this card to the newer version of ${update.blueprint}: ${from} to ${update.lands_in}`);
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
    approveAsWritten: async (card, proofKinds) => {
      const r = get(card);
      if (r.criteria.length === 0) throw new Error("A ticket needs acceptance criteria to be built as written");
      r.card.kind = "ticket";
      r.plan = {
        summary: "",
        proof_kinds: proofKinds.length ? proofKinds : ["none"],
        pr_group: [card],
        state: "approved",
        notes: [],
        approved_at: nowSec(),
      };
      place(r, "ready", "idle");
      log(r, { type: "plan_approved" }, "You approved the ticket as written, with no plan.");
      return delay(undefined);
    },
    requestChanges: async (card, note) => {
      const r = get(card);
      const lead = r.pr ? get(r.pr.lead) : null;
      if (!r.pr || !lead) throw new Error("This card has no pull request to change");
      if (!note.trim()) throw new Error("Write what to change (the demo has no review comments)");
      place(lead, "building", "idle");
      log(r, { type: "changes_requested" }, `You asked for changes: ${note}`);
      log(lead, { type: "changes_requested" }, `You asked for changes: ${note}`);
      return delay(undefined);
    },
    codebases: async () => delay(clone(codebaseList), 40),
    setCardCodebase: async (card, folder) => {
      const r = get(card);
      if (!codebaseList.some((c) => c.folder === folder)) throw new Error(`${folder} is not a Codebase of this Factory. Fix: pick one from the list.`);
      if (r.run || r.card.status === "running" || r.timeline.some((e) => e.kind.type === "run_started")) {
        throw new Error(`Card #${card} has had its first run, so its Codebase is fixed. Fix: make a new Card for work in the other Codebase.`);
      }
      cardCodebase.set(card, folder);
      const where = planCodebase.get(card);
      if (where) {
        const q = questions.find((x) => x.id === where.question);
        if (q && q.answer === null) q.withdrawn = true;
        planCodebase.set(card, { folder, reason: "You chose it.", question: null });
      }
      return delay(undefined, 60);
    },
    addCodebase: async (codebase) => {
      if (codebaseList.some((c) => c.folder === codebase.folder)) throw new Error(`${codebase.folder} is already a Codebase of this Factory.`);
      codebaseList.push(codebase);
      return delay(undefined, 60);
    },
    setCardCaps: async (card, costCents, maxTurns) => {
      const parts = [costCents !== null ? `cost $${(costCents / 100).toFixed(2)}` : "", maxTurns !== null ? `${maxTurns} turns` : ""];
      log(get(card), { type: "caps_changed" }, `You set this card's cap: ${parts.filter(Boolean).join(", ")}`);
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
        log(r, { type: "moved", from: nm("building"), to: nm("building"), by: "agent" }, `Started in ${nm("building")} by the agent.`);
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
      setTimeout(() => proveNow(r), 1500);
      return delay(undefined);
    },
    sendToReview: async (card, approveUnproved) => {
      const r = get(card);
      const reviewed = r.proving?.runs[r.proving.runs.length - 1]?.review;
      if (reviewed?.status === "failed" && !reviewed.overridden) throw new Error("The review failed. Fix: override it, or run Proving again.");
      const unproved = unprovedOf(r);
      if (unproved.length > 0 && !approveUnproved) {
        throw new Error(`Criteria ${unproved.map((c) => c.number).join(", ")} are not proved. Approve sending them anyway.`);
      }
      if (unproved.length > 0) log(r, { type: "unproved_approved" }, `You approved criteria ${unproved.map((c) => c.number).join(", ")} without proof.`);
      place(r, "review", "idle");
      log(r, { type: "moved", from: nm("proving"), to: nm("review"), by: "founder" }, `Sent to ${nm("review")} by you.`);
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
    mergeLocally: async (card) => {
      const r = get(card);
      place(r, "shipped", "idle");
      log(r, { type: "merged_locally" }, "Merged by the founder into main (squash)");
      return delay([{ type: "merged_locally" }]);
    },
    fixConflicts: async (card) => {
      const r = get(card);
      r.conflicted = false;
      log(r, { type: "changes_requested" }, "You asked for changes: merge the base branch and resolve the conflicts.");
      return delay(undefined);
    },
    mergePullRequest: async (card, _repo, started) => {
      const r = get(card);
      if (!r.pr) throw new Error("This card has no pull request");
      r.merging = true;
      started();
      await new Promise((resolve) => setTimeout(resolve, 4000));
      r.merging = false;
      if (r.gated.length > 0 && !r.gateApproved) {
        log(r, { type: "merge_refused" }, "GitHub refused the merge: required status check has not passed.");
        return delay([{ type: "merge_refused", reason: "Required status check has not passed." }]);
      }
      r.pr = { ...r.pr, draft: false, on_github: "merged" };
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
    restoreVersion: async (card, _repo, version) => {
      const r = get(card);
      const list = (r.versions ??= []);
      if (!list.some((v) => v.id === version)) throw new Error(`Card #${card} has no version ${version}. Fix: pick one from its list of versions.`);
      if (r.card.status === "running") throw new Error(`Card #${card} is running. Fix: stop it before restoring a version.`);
      list.push({ id: `v${list.length + 1}`, at: nowSec(), label: `Before restoring ${version}` });
      log(r, { type: "version_restored" }, `Restored version ${version}. Every version is still kept.`);
      return delay(undefined);
    },
    saveToFolder: async (card, _repo, folder, overwrite) => {
      const r = get(card);
      if (!r.savesToFolder || r.card.phase !== nm("review")) {
        throw new Error(`Card #${card} is not waiting to be saved to a folder. Fix: move it to the approval phase of a Blueprint that saves to a folder.`);
      }
      const where = (folder ?? r.saveFolder ?? "").trim();
      if (!where) throw new Error("No folder is chosen to save to. Fix: choose the folder you want the work saved in.");
      if (!where.startsWith("/") || where.includes("..")) throw new Error(`${where} cannot be the destination: it is not a full folder path. Fix: choose another folder.`);
      const files = ["post.md", "images/cover.png"];
      const taken = savedFiles.get(where) ?? [];
      const existing = files.filter((f) => taken.includes(f));
      if (existing.length > 0 && !overwrite) {
        log(r, { type: "save_held" }, `Nothing was saved to ${where}: ${existing.join(", ")} would be replaced. Say yes to replace them.`);
        return delay([{ type: "save_needs_yes", existing }]);
      }
      savedFiles.set(where, files);
      r.saveFolder = where;
      log(r, { type: "saved_to_folder" }, `Saved ${files.length} file(s) to ${where}: ${files.join(", ")}`);
      place(r, "shipped", "idle");
      return delay([{ type: "saved_to_folder", files }]);
    },
    proofBytes: async (_card, _run, name) => delay(await demoShot(name), 10),
    proofText: async (_card, _run, name) => delay(`$ ${name}\n(demo data: the full log is not stored)`, 10),
    cardPage: async (card) => {
      const r = get(card);
      const page: CardPage = pageOf(r);
      page.run = r.run ?? (r.card.status === "running" ? { state: "running", resumable: true, has_worktree: true, discardable: false, reason: null, brief: null } : null);
      page.task = taskOf(r.card);
      page.lapse = lapses.get(card) ?? null;
      page.result = results.get(card) ?? null;
      page.moves = movesOf(r);
      const flows = outlineOf(blueprintFile ?? defaultBlueprintFull()).blueprints;
      const flow = docsCards.has(card) ? flows.find((w) => w.name === "docs") : flows.find((w) => w.is_default);
      const known = knowledge();
      page.knowledge =
        known.context_on && r.card.origin.source === "dpaperwork"
          ? { facts: demoFacts, skills: demoSkills.filter((s) => s.on).map((s) => s.name), notes: 2 }
          : null;
      page.diagram = flow ? { blueprint: flow.name, diagram: flow.diagram, route: routeOf(flow.diagram, r.card.phase, r.timeline) } : null;
      page.waiting_for = waitOf(r.card);
      page.codebase = codebaseOf(card);
      const where = planCodebase.get(card);
      page.plan_codebase = where ? { codebase: codebaseList.find((c) => c.folder === where.folder) ?? null, reason: where.reason, question: where.question } : null;
      page.carries = r.carries.map((id) => get(id).card);
      page.questions = questions.filter((q) => q.card === card);
      page.questions_for_founder = page.questions.filter((q) => q.to === "founder" && q.answer === null && !q.withdrawn);
      page.questions_earlier = page.questions.filter((q) => !page.questions_for_founder.includes(q) && !q.withdrawn && !(q.from === "worker" && q.passed && q.answer === null));
      // As the engine does: the page says whether a failed review can be overridden.
      const shown = clone(page);
      for (const run of shown.proving?.runs ?? []) {
        if (!run.review) continue;
        const bar = reviewOverrideBar(r, run.number);
        run.review.can_override = bar === null;
        run.review.override_in = bar && "moveTo" in bar ? bar.moveTo : null;
      }
      return delay(shown, 110);
    },
    stopRun: async (card) => {
      const r = get(card);
      if (r.card.status !== "running") return delay(false);
      const reason = "Stopped. Resume to continue from where it left off.";
      r.card.status = "idle";
      r.run = { state: "stopped", resumable: true, has_worktree: true, discardable: true, reason, brief: null, skills: r.run?.skills };
      log(r, { type: "run_ended" }, `Run ended (Stopped): ${reason}`);
      return delay(true);
    },
    teardownRun: async (card) => {
      get(card).run = { state: "torn_down", resumable: false, has_worktree: false, discardable: false, reason: null, brief: null };
      return delay(undefined);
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
      orchestrator.hear();
      return delay(undefined);
    },
    answerQuestion: async (question, text) => {
      const q = questions.find((x) => x.id === question && x.answer === null);
      if (!q) throw new Error(`Question #${question} is not waiting for an answer. Fix: reload the board.`);
      if (!text.trim()) throw new Error("An answer is empty. Fix: write the answer first.");
      q.answer = text.trim();
      q.answered_at = nowSec();
      log(get(q.card), { type: "question_answered", id: q.id }, `The founder answered: ${q.answer}`);
      const asked = planCodebase.get(q.card);
      if (asked && asked.question === q.id && asked.folder === null) {
        const words = q.answer.toLowerCase().split(/[^a-z0-9]+/);
        const hits = codebaseList.filter((c) => words.includes(c.name.toLowerCase()));
        if (hits.length === 1) planCodebase.set(q.card, { folder: hits[0].folder, reason: `You answered: ${q.answer}`, question: q.id });
      }
      const r = get(q.card);
      if (q.from === "phase" && r.card.status === "needs_you") r.card.status = statusBefore.get(q.id) ?? "idle";
      orchestrator.hear();
      return delay(undefined);
    },
    overrideChecklist: async (card, run, item, note) => {
      const r = get(card);
      const entry = r.proving?.runs.find((x) => x.number === run)?.checklist.find((x) => x.number === item);
      if (!entry || entry.status !== "failed") throw new Error(`Checklist item ${item} did not fail`);
      if (!note.trim()) throw new Error("An override needs a note saying why.");
      entry.overridden = { note: note.trim(), at: nowSec() };
      log(r, { type: "proof_recorded" }, `You overrode checklist item ${item} "${entry.item}" of run ${run}: ${note.trim()}`);
      return delay(undefined);
    },
    overrideCriterion: async (card, run, criterion, note) => {
      const r = get(card);
      const found = r.proving?.runs.find((x) => x.number === run);
      const entry = found?.verdicts.find((x) => x.number === criterion);
      if (!found || !entry || entry.verdict !== "does_not_show" || entry.overridden) throw new Error(`Criterion ${criterion} has no rejection to override`);
      if (!note.trim()) throw new Error("An override needs a note saying why.");
      entry.overridden = { note: note.trim(), at: nowSec() };
      log(r, { type: "proof_recorded" }, `You overrode the criteria judge on criterion ${criterion} of run ${run}: ${note.trim()}`);
      // The run passes once every rejection is overridden and nothing else failed.
      const otherFailure =
        found.checks.some((c) => c.status === "failed") ||
        found.proofs.some((p) => p.status === "failed") ||
        found.checklist.some((c) => c.status === "failed" && !c.overridden) ||
        found.failure === "environment" ||
        // Overriding anything else never stands in for the reviewer.
        (found.review != null && found.review.status !== "off" && found.review.status !== "passed" && !found.review.overridden);
      if (!otherFailure && !found.passed && found.verdicts.every((v) => v.verdict !== "does_not_show" || v.overridden)) {
        found.passed = true;
        found.explanation = null;
        found.failure = null;
        const latest = r.proving?.runs[r.proving.runs.length - 1]?.number === run;
        if (latest && r.proving) {
          // Mirror the engine: what the judge showed is proved, and a card the retry limit stopped is released.
          for (const v of found.verdicts) {
            const c = r.criteria.find((x) => x.number === v.number);
            if (v.verdict === "shows" && c && v.evidence) {
              c.state = "proved";
              c.evidence = v.evidence;
            }
          }
          if (r.proving.stopped) {
            r.proving.stopped = null;
            r.proving.retries_used = 0;
            if (r.card.status === "needs_you") r.card.status = "idle";
          }
        }
      }
      return delay(undefined);
    },
    overrideReview: async (card, run, note) => {
      const r = get(card);
      const found = r.proving?.runs.find((x) => x.number === run);
      const review = found?.review;
      if (!note.trim()) throw new Error("An override needs a note saying why.");
      const bar = reviewOverrideBar(r, run);
      if (bar) throw new Error("why" in bar ? bar.why : `Card #${card} is not in ${bar.moveTo}. Fix: move it there, then override.`);
      if (!r.proving || !found || !review) throw new Error(`Card #${card} has no Proving run ${run}.`);
      review.overridden = { note: note.trim(), at: nowSec() };
      log(r, { type: "proof_recorded" }, `You overrode the failed review of run ${run}: ${note.trim()}`);
      const otherFailure =
        found.checks.some((c) => c.status === "failed") ||
        found.proofs.some((p) => p.status === "failed") ||
        found.checklist.some((c) => c.status === "failed" && !c.overridden) ||
        found.verdicts.some((v) => v.verdict === "does_not_show" && !v.overridden);
      if (!otherFailure) {
        found.passed = true;
        found.explanation = null;
        found.failure = null;
        for (const [number, link] of review.held ?? []) {
          const c = r.criteria.find((x) => x.number === number);
          if (c) {
            c.state = "proved";
            c.evidence = link;
          }
        }
        if (r.proving.stopped) {
          r.proving.stopped = null;
          r.proving.retries_used = 0;
          if (r.card.status === "needs_you") r.card.status = "idle";
        }
        log(r, { type: "proving_passed" }, `Proving run ${run} passed with your override`);
      }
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
    readConfig: async () => delay({ text: projectFile ?? demoConfig, on_disk: projectFile !== null, path: "project.toml", ignored: null }, 80),
    checkBlueprint: async () =>
      delay(
        new URLSearchParams(window.location.search).get("demo") === "badblueprint"
          ? 'blueprint "bug": the board cannot show named proof files yet.'
          : null,
        30,
      ),
    configOutlineOf: async (text) => delay(configOutline(text), 30),
    editConfigText: async (text, change) => delay(configEdit(text, change), 30),
    checkConfig: async (text) => delay(/\[repo\][^[]*base_branch\s*=/.test(text) ? [] : ["[repo] needs a base_branch. Fix: add base_branch = \"main\" under [repo]."], 30),
    readBlueprint: async () => delay({ text: blueprintFile ?? defaultBlueprintFull(), on_disk: blueprintFile !== null, path: "blueprint.toml", ignored: null }, 80),
    blueprintOutlineOf: async (text) => delay({ ...outlineOf(text), on_disk: true }, 30),
    blueprintTemplates: async () =>
      delay<BlueprintTemplate[]>(TEMPLATES.map((t) => ({ id: t.id, name: t.name, summary: t.summary, phases: outlineOf(t.text).blueprints[0].phases, diagram: outlineOf(t.text).blueprints[0].diagram, skills: t.skills.map(([n]) => n) })), 30),
    blueprintOutline: async () => {
      const bad = new URLSearchParams(window.location.search).get("demo") === "badblueprint";
      const out = outlineOf(blueprintFile ?? defaultBlueprintFull());
      return delay(
        bad ? { ...out, problems: ['blueprint "bug": the board cannot show named proof files yet.'] } : out,
        80,
      );
    },
    commandApprovals: async () => delay(commandsOf(blueprintFile ?? defaultBlueprintFull()), 60),
    approveCommands: async (_repo, blueprint, phase, commands) => {
      const shown = commandsOf(blueprintFile ?? defaultBlueprintFull()).find((p) => p.blueprint === blueprint && p.phase === phase);
      if (!shown || shown.commands.map((c) => c.command).join("\n") !== commands.join("\n")) {
        throw new Error(`the commands of phase "${phase}" are not what you were shown: blueprint.toml changed. Fix: reload and read them again.`);
      }
      for (const c of commands) approvedCommands.add(`${blueprint}\n${phase}\n${c}`);
      return delay([{ type: "commands_approved", blueprint, phase, commands }], 60);
    },
    secrets: async () => {
      const found = new Map<string, SecretStatus>();
      let blueprint = "";
      let phase = "";
      for (const raw of (blueprintFile ?? defaultBlueprintFull()).split("\n")) {
        const line = raw.trim();
        const head = /^\[\[blueprints\.([^.\]]+)\.phases\]\]$/.exec(line);
        if (head) {
          blueprint = head[1];
          phase = "";
          continue;
        }
        const kv = /^(\w+)\s*=\s*(.*)$/.exec(line);
        if (kv?.[1] === "name") phase = kv[2].replace(/"/g, "");
        if (kv?.[1] === "secrets") {
          for (const m of kv[2].matchAll(/"([^"]+)"/g)) {
            const own = found.get(m[1]) ?? { name: m[1], stored: storedSecrets.has(m[1]), used_by: [] };
            own.used_by.push(`${blueprint} / ${phase}`);
            found.set(m[1], own);
          }
        }
      }
      return delay([...found.values()], 40);
    },
    setSecret: async (_repo, name, value) => {
      if (!value.trim()) throw new Error(`the secret "${name}" is empty. Fix: enter its value.`);
      storedSecrets.add(name);
      return delay([{ type: "secret_stored", name }], 40);
    },
    removeSecret: async (_repo, name) => {
      storedSecrets.delete(name);
      return delay([{ type: "secret_removed", name }], 40);
    },
    exportBlueprint: async (_folder, blueprint) => {
      const text = blueprintFile ?? defaultBlueprintFull();
      const mine = (l: string) => l === `[blueprints.${blueprint}]` || l.startsWith(`[[blueprints.${blueprint}.`);
      const out: string[] = [];
      let keep = false;
      for (const raw of text.split("\n")) {
        const l = raw.trim();
        if (l.startsWith("[")) keep = mine(l);
        if (keep) out.push(raw);
      }
      if (!out.length) throw new Error(`this Project has no blueprint "${blueprint}". Fix: pick one from the Blueprint view.`);
      const named = (outlineOf(text).blueprints.find((w) => w.name === blueprint)?.phases ?? []).flatMap((p) => p.skills ?? []);
      const parts = [
        BUNDLE_HEADER,
        "# Read every file below before you import it: the skills and instructions steer an agent.",
        "# Importing adds nothing until you accept it, and no command runs until you approve it.",
        `${BUNDLE_MARK}blueprint.toml ===`,
        `version = 1\ndefault = "${blueprint}"\n\n${out.join("\n").trim()}`,
      ];
      for (const name of new Set(named)) {
        const have = skillFiles.get(name);
        if (!have) continue;
        parts.push(`${BUNDLE_MARK}skills/${name}/SKILL.md ===`, have.content.trimEnd());
        for (const f of have.files) parts.push(`${BUNDLE_MARK}skills/${name}/${f} ===`, `(${f}, a supporting file of ${name})`);
      }
      const ins = instructionFiles.get(blueprint);
      if (ins?.trim()) parts.push(`${BUNDLE_MARK}instructions.md ===`, ins.trimEnd());
      return delay(`${parts.join("\n")}\n`, 40);
    },
    previewBlueprintImport: async (_folder, text): Promise<BlueprintImportPreview> => {
      const mineText = blueprintFile ?? defaultBlueprintFull();
      const mine = outlineOf(mineText).blueprints;
      const empty = { blueprint: null, labels: [], phases: [], diagram: { nodes: [], paths: [] }, name_taken: false, label_conflicts: [], skills: [], instructions: null };
      const bundle = parseBundle(text);
      if ("problems" in bundle) return delay({ ...empty, problems: bundle.problems }, 30);
      const leaked = bundleCredentials(bundle);
      if (leaked.length) return delay({ ...empty, problems: leaked.map((m) => `${m} The bundle was not read further.`) }, 30);
      const theirs = outlineOf(bundle.blueprint).blueprints;
      if (!/^\s*version\s*=\s*1\s*$/m.test(bundle.blueprint) || theirs.length === 0) {
        return delay({ ...empty, problems: ["this is not a blueprint file. Fix: choose a file saved with Share."] }, 30);
      }
      if (theirs.length > 1) {
        return delay({ ...empty, problems: [`the file holds ${theirs.length} blueprints. Fix: a shared file holds one Blueprint; share them one at a time.`] }, 30);
      }
      const w = theirs[0];
      const problems: string[] = [];
      w.phases.forEach((p, i) => {
        if (p.step === "deliver" && w.phases[i - 1]?.step !== "approval")
          problems.push(`blueprint "${w.name}", phase "${p.name}": a delivery would skip a person. Fix: put an approval phase right before it, so a person says so first.`);
      });
      const cmds = commandsOf(bundle.blueprint);
      const skills = [...bundle.skills.entries()].map(([name, k]) => {
        const here = skillFiles.get(name);
        const same = !!here && here.content.trimEnd() === k.content.trimEnd() && [...k.files.keys()].every((f) => here.files.includes(f));
        const fm = frontMatter(k.content);
        const own = skillProblems(k.content);
        for (const p of own.filter((x) => x.includes("empty"))) problems.push(`the skill "${name}" in the bundle: ${p}`);
        return {
          name,
          description: fm.description,
          content: k.content,
          files: [...k.files.entries()].map(([n, c]) => ({ name: n, content: c })),
          problems: own,
          taken: !!here && !same,
          same,
        };
      });
      const hereIns = instructionFiles.get(w.name);
      const instructions =
        bundle.instructions === null
          ? null
          : {
              content: bundle.instructions,
              same: hereIns !== undefined && hereIns.trimEnd() === bundle.instructions.trimEnd(),
              taken: hereIns !== undefined && hereIns.trimEnd() !== bundle.instructions.trimEnd(),
            };
      return delay(
        {
          blueprint: w.name,
          labels: w.labels,
          diagram: w.diagram,
          phases: w.phases.map((p) => ({
            phase: p.name,
            step: p.step,
            commands: cmds.find((c) => c.phase === p.name)?.commands.map((c) => c.command) ?? [],
            skills: p.skills ?? [],
            goal: p.goal ?? null,
            done_when: p.done_when ?? null,
            question: p.question ?? null,
          })),
          name_taken: mine.some((m) => m.name === w.name),
          label_conflicts: w.labels.flatMap((label) => {
            const owner = mine.find((m) => m.labels.some((l) => l.toLowerCase() === label.toLowerCase()));
            return owner ? [{ label, blueprint: owner.name }] : [];
          }),
          skills,
          instructions,
          problems,
        },
        40,
      );
    },
    importBlueprint: async (_repo, text, name, withoutLabels) => {
      const preview = await engine.previewBlueprintImport("", text);
      if (preview.problems.length) throw new Error(preview.problems.join("\n"));
      const target = name?.trim() || preview.blueprint!;
      if (outlineOf(blueprintFile ?? defaultBlueprintFull()).blueprints.some((w) => w.name === target))
        throw new Error(`a blueprint named "${target}" already exists in this Project. Fix: import it under another name; nothing was changed.`);
      if (!withoutLabels && preview.label_conflicts.length)
        throw new Error(
          `${preview.label_conflicts.map((c) => `label "${c.label}" is already used by blueprint "${c.blueprint}"`).join("; ")}. Fix: import it without its labels; nothing was changed.`,
        );
      const clashes = [
        ...preview.skills.filter((k) => k.taken).map((k) => `a skill named "${k.name}" already exists in this Project with other text`),
        ...(preview.instructions && instructionFiles.has(target) && instructionFiles.get(target)!.trimEnd() !== preview.instructions.content.trimEnd()
          ? [`the blueprint "${target}" already has instructions in this Project with other text`]
          : []),
      ];
      if (clashes.length)
        throw new Error(`${clashes.join("; ")}. Fix: rename or remove yours first, or import without this bundle's version; nothing was changed.`);
      const bundle = parseBundle(text) as { blueprint: string; skills: Map<string, { content: string; files: Map<string, string> }>; instructions: string | null };
      let body = bundle.blueprint.replace(/^version\s*=.*\n|^default\s*=.*\n/gm, "").replaceAll(`blueprints.${preview.blueprint}`, `blueprints.${target}`);
      if (withoutLabels) body = body.replace(/^labels\s*=.*\n/m, "");
      const added: string[] = [];
      for (const k of preview.skills.filter((x) => !x.same)) {
        skillFiles.set(k.name, { content: k.content, files: k.files.map((f) => f.name) });
        added.push(k.name);
      }
      let instructionsAdded = false;
      if (bundle.instructions !== null && !instructionFiles.has(target)) {
        instructionFiles.set(target, bundle.instructions);
        instructionsAdded = true;
      }
      blueprintFile = `${(blueprintFile ?? defaultBlueprintFull()).trimEnd()}\n\n${body.trim()}\n`;
      return delay([{ type: "blueprint_imported", repo: _repo, blueprint: target, skills: added, instructions: instructionsAdded }], 60);
    },
    skills: async () =>
      delay(
        [...skillFiles.entries()]
          .sort(([a], [b]) => a.localeCompare(b))
          .map(([name, v]): Skill => ({
            name,
            description: frontMatter(v.content).description,
            content: v.content,
            body: frontMatter(v.content).body,
            files: v.files,
            problems: skillProblems(v.content),
            used_by: skillUsers(name),
          })),
        70,
      ),
    saveSkill: async (_repo, name, text, previous) => {
      if (!skillName.test(name))
        throw new Error(`"${name}" is not a usable skill name. Fix: use lowercase letters, digits, - and _ (up to 64), for example "write-article".`);
      const current = skillFiles.get(name);
      if (previous === null && current)
        throw new Error(`a skill named "${name}" already exists in this Project. Fix: choose another name, or edit that one; nothing was changed.`);
      if (previous !== null && current?.content !== previous)
        throw new Error(`the skill "${name}" changed on disk since you opened it. Fix: reload it, then make your edit again.`);
      const refused = skillProblems(text).filter((p) => p.includes("credential") || p.includes("empty"));
      if (refused.length) throw new Error(`the skill "${name}" was not saved: ${refused.join(" ")}`);
      skillFiles.set(name, { content: text, files: current?.files ?? [] });
      // A started card keeps the skill text it started with; it is offered the new one.
      if (previous !== null && skillUsers(name).length > 0) {
        for (const r of recs.values()) {
          const at = ph(r.card);
          if (at === "inbox" || at === "shipped") continue;
          const update = r.blueprintUpdate ?? { blueprint: "software", lands_in: r.card.phase, changed_skills: [], instructions_changed: false };
          if (!update.changed_skills.includes(name)) update.changed_skills = [...update.changed_skills, name].sort();
          r.blueprintUpdate = update;
        }
      }
      return delay([{ type: "skill_saved", repo: _repo, name }], 60);
    },
    deleteSkill: async (_repo, name, evenIfUsed) => {
      if (!skillFiles.has(name)) throw new Error(`this Project has no skill "${name}". Fix: reload the Skills page.`);
      const users = skillUsers(name);
      if (users.length && !evenIfUsed)
        throw new Error(`the skill "${name}" is used by ${users.join(", ")}. Fix: change those phases first, or delete it anyway; nothing was changed.`);
      skillFiles.delete(name);
      return delay([{ type: "skill_deleted", repo: _repo, name }], 60);
    },
    orchestratorInstructions: async () =>
      delay(
        outlineOf(blueprintFile ?? defaultBlueprintFull()).blueprints.map((w) => {
          const content = instructionFiles.get(w.name) ?? null;
          return {
            blueprint: w.name,
            path: `.claude/orchestrator/${w.name.toLowerCase().replace(/[^a-z0-9_-]+/g, "-")}.md`,
            content,
            problems: content ? skillProblems(content).filter((p) => p.includes("credential")) : [],
          };
        }),
        70,
      ),
    saveOrchestratorInstructions: async (_repo, blueprint, text, previous) => {
      if (!outlineOf(blueprintFile ?? defaultBlueprintFull()).blueprints.some((w) => w.name === blueprint))
        throw new Error(`this Project has no blueprint "${blueprint}". Fix: pick one from the Blueprints page; nothing was changed.`);
      const current = instructionFiles.get(blueprint);
      if (previous === null && current !== undefined)
        throw new Error(`the blueprint "${blueprint}" already has instructions. Fix: edit those instead; nothing was changed.`);
      if (previous !== null && current !== previous)
        throw new Error(`the instructions for "${blueprint}" changed on disk since you opened them. Fix: reload them, then make your edit again.`);
      const refused = skillProblems(text).filter((p) => p.includes("credential"));
      if (refused.length) throw new Error(`the instructions for "${blueprint}" were not saved: ${refused.join(" ")}`);
      instructionFiles.set(blueprint, text);
      // A started card keeps the instructions it started with; it is offered the new ones.
      for (const r of recs.values()) {
        const at = ph(r.card);
        if (at === "inbox" || at === "shipped") continue;
        r.blueprintUpdate = {
          blueprint: "software",
          lands_in: r.card.phase,
          changed_skills: r.blueprintUpdate?.changed_skills ?? [],
          instructions_changed: true,
        };
      }
      return delay([{ type: "orchestrator_instructions_saved", repo: _repo, blueprint }], 60);
    },
    installedSkills: async () =>
      delay(
        installedSkills
          .map((i): InstalledSkill => ({
            name: i.name,
            invoked_as: i.invoked_as,
            source: i.source,
            description: frontMatter(i.content).description,
            files: i.files,
            in_project: skillFiles.has(i.name),
          }))
          .sort((a, b) => a.name.localeCompare(b.name)),
        70,
      ),
    copySkill: async (_repo, name, source) => {
      const wanted = name.trim().replace(/^\//, "");
      const found = installedSkills.find((i) => (i.name === wanted || i.invoked_as === wanted) && (!source || i.source === source));
      if (!found) throw new Error(`no skill "${wanted}" is installed on this machine. Fix: pick one from the list; nothing was copied.`);
      if (skillFiles.has(found.name))
        throw new Error(`this Project already has a skill named "${found.name}", so the installed one was not copied over it. Fix: keep the Project's, or delete or rename it first; nothing was changed.`);
      const refused = skillProblems(found.content).filter((p) => p.includes("credential") || p.includes("empty"));
      if (refused.length) throw new Error(`the skill "${found.name}" was not copied: ${refused.join(" ")}`);
      skillFiles.set(found.name, { content: found.content, files: found.files.filter((f) => !f.includes("/")) });
      return delay([{ type: "skill_copied", repo: _repo, name: found.name, files: found.files, skipped: [] }], 80);
    },
    openSkillFolder: async () => delay(undefined, 40),
    stepChange: async (_folder, edit) => {
      const before = blueprintFile;
      const after = applyStep(before ?? defaultBlueprintFull(), edit, outlineOf(before ?? defaultBlueprintFull()).blueprints.find((w) => w.name === edit.blueprint));
      return delay({ before, after }, 60);
    },
    stepReshape: async (_folder, blueprint, step, how) => {
      const before = blueprintFile;
      const text = before ?? defaultBlueprintFull();
      const after = reshapeStep(text, blueprint, step, how, outlineOf(text).blueprints.find((w) => w.name === blueprint));
      return delay({ before, after }, 60);
    },
    checkBlueprintText: async (text) => delay(/^\s*version\s*=\s*1\s*$/m.test(text) ? [] : ["version is not known. Fix: set version = 1."], 30),
    saveBlueprint: async (_repo, text) => {
      // A card that has started keeps the version it started with: it holds its old phase name and
      // the card page offers to move it. A card in the Inbox or Done takes the new names.
      const before = [...recs.values()].map((r) => ({ r, at: ph(r.card), name: r.card.phase }));
      blueprintFile = text;
      for (const { r, at, name } of before) {
        const started = at !== "inbox" && at !== "shipped";
        if (started && nm(at) !== name) {
          retired.set(name, at);
          r.blueprintUpdate = { blueprint: "software", lands_in: nm(at), changed_skills: r.blueprintUpdate?.changed_skills ?? [], instructions_changed: r.blueprintUpdate?.instructions_changed ?? false };
        } else {
          r.card.phase = nm(at);
        }
      }
      return delay(undefined);
    },
    saveConfig: async (_repo, text) => {
      projectFile = text;
      return delay(undefined);
    },
    morningReview: async () => delay(review(), 120),
    kanban: async (blueprint) => {
      const flows = demoBlueprints ? ["software", "docs"] : ["software"];
      const name = blueprint && flows.includes(blueprint) ? blueprint : "software";
      // Specs are rollups, not cards on the board.
      const all = cards().filter((c) => c.kind !== "spec");
      const mine = all.filter((c) => conflictCards.has(c.id) || docsCards.has(c.id) === (name === "docs"));
      const conflicts = [...conflictCards].map((card) => ({ card, reason: CONFLICT_REASON }));
      const carries = Object.fromEntries(mine.filter((c) => get(c.id).carries.length > 0).map((c) => [c.id, get(c.id).carries]));
      if (name === "docs") {
        return delay(
          clone({
            blueprint: name,
            blueprints: flows,
            since: sinceMap(mine),
            columns: DOCS_COLUMNS.map((def, i) => ({
              ...def,
              cards: mine.filter((c) => (c.phase === "Done" ? i === DOCS_COLUMNS.length - 1 : c.phase === def.phase)),
              waiting: [],
            })),
            carries,
            need_you: all.filter((c) => c.status === "needs_you" || taskOf(c) !== null).length,
            conflicts,
            usage,
            codebases: codebaseNames(mine),
          } satisfies Kanban),
          120,
        );
      }
      const defs = columnDefs();
      const waiting = readyOrder.map((id) => get(id).card).filter((c) => ph(c) === "ready" && mine.includes(c));
      const k: Kanban = {
        blueprint: name,
        blueprints: flows,
        since: sinceMap(mine),
        columns: defs.map((def, i) => {
          const isBuild = def.place === "building" && def.step !== null;
          const here = mine.filter((c) => (ph(c) === "shipped" ? i === defs.length - 1 : ph(c) !== "ready" && i !== defs.length - 1 && c.phase === def.phase));
          return {
            name: def.name,
            step: def.step,
            plan: def.plan,
            phase: def.phase,
            cards: isBuild ? [...here, ...waiting] : here,
            waiting: isBuild ? waiting.map((c) => c.id) : [],
          };
        }),
        carries,
        need_you: all.filter((c) => c.status === "needs_you").length,
        conflicts,
        usage,
        codebases: codebaseNames(mine),
      };
      return delay(clone(k), 120);
    },
    timeline: async (card): Promise<TimelineEntry[]> => delay(clone(get(card).timeline), 40),
    moveCard: async (card, to) => {
      const r = get(card);
      if (conflictCards.has(card)) throw new Error(CONFLICT_REASON.charAt(0).toUpperCase() + CONFLICT_REASON.slice(1));
      if (docsCards.has(card)) {
        const from = r.card.phase;
        if (!DOCS_COLUMNS.some((d) => d.name === to)) throw new Error(`There is no phase called ${to}. Fix: choose one from the board.`);
        r.card.phase = to;
        log(r, { type: "moved", from, to, by: "founder" }, `Moved from ${from} to ${to} by you.`);
        return delay(undefined, 60);
      }
      const target = columnDefs().find((d) => d.name === to);
      if (!target) throw new Error(`There is no phase called ${to}. Fix: choose one from the board.`);
      withdraw(card);
      const from = r.card.phase;
      const here = ph(r.card);
      const refuse = (text: string) => {
        log(r, { type: "move_refused", from, to, by: "founder", reason: text }, `Refused: ${text}`);
        throw new Error(text);
      };
      if (here === "ready" && target.place === "building") {
        place(r, "building", "running");
        log(r, { type: "moved", from, to, by: "founder" }, `Started in ${to} by you.`);
        return delay(undefined, 60);
      }
      if (from === to) return delay(undefined, 30);
      if (r.card.status === "running") refuse(`card #${card} has a run going. Fix: stop it or wait for it to end, then move it.`);
      if (r.card.kind === "idea" && ORDER.indexOf(target.place) > ORDER.indexOf("planning")) {
        refuse(`#${card} is an idea. Promote it to a ticket with criteria before it moves past ${nm("planning")}.`);
      }
      let at: Place = target.place;
      if (here === "planning" && target.place === "building") {
        if (r.plan?.state !== "approved") {
          refuse(`${from} to ${to} is the plan approval gate: approve the plan on the card (or plan it first)`);
        }
        at = "ready";
      }
      place(r, at, at === "inbox" || at === "ready" || at === "review" || at === "shipped" ? "idle" : r.card.status === "running" ? "idle" : r.card.status);
      log(r, { type: "moved", from, to, by: "founder" }, `Moved from ${from} to ${to} by you.`);
      return delay(undefined, 60);
    },
    moveToColumn: async (card, column) => {
      const def = (docsCards.has(card) ? DOCS_COLUMNS : columnDefs())[column];
      if (!def) throw new Error(`There is no column ${column}. Fix: choose one from the board.`);
      return engine.moveCard(card, def.name);
    },
    specs: async () => {
      const out: SpecProgress[] = [...recs.values()]
        .filter((r) => r.card.kind === "spec")
        .map((spec) => {
          const kids = [...recs.values()].filter((r) => r.parent === spec.card.id).map((r) => r.card);
          const run = specsRunning.get(spec.card.id);
          const held: Record<number, string> = {};
          if (run) for (const k of kids) if (run.out.has(k.id)) held[k.id] = "Not built: you left it out";
          const blockers = (id: number) => recs.get(id)?.blockedBy ?? [];
          const placed: number[] = [];
          while (placed.length < kids.length) {
            const next = kids.find((k) => !placed.includes(k.id) && blockers(k.id).every((b) => !kids.some((x) => x.id === b) || placed.includes(b)));
            placed.push((next ?? kids.find((k) => !placed.includes(k.id))!).id);
          }
          const order: SpecChild[] = placed.map((id) => {
            const c = kids.find((k) => k.id === id)!;
            const met = (b: number) => (recs.get(b) ? ph(recs.get(b)!.card) === "shipped" : true) || !!run?.landed.has(b);
            const waits_for = blockers(id).filter((b) => !met(b));
            const left = !!run?.out.has(id);
            const stage: ChildStage = run?.landed.has(id)
              ? "landed"
              : ph(c) === "shipped"
                ? "done"
                : left
                  ? "left_out"
                  : run && (run.paused || run.pausedKids.has(id))
                    ? "paused"
                    : c.status === "failed"
                      ? "failed"
                      : c.status === "needs_you"
                        ? "needs_you"
                        : c.status === "running"
                          ? "running"
                          : waits_for.length
                            ? "waiting"
                            : "ready";
            return { id, stage, waits_for, why: left ? "you left it out" : null, blockers: blockers(id) };
          });
          return {
            id: spec.card.id,
            title: spec.card.title,
            shipped: kids.filter((c) => ph(c) === "shipped").length,
            total: kids.length,
            children: kids,
            parent: spec.card,
            running: !!run,
            landed: run ? kids.filter((c) => !run.out.has(c.id) && run.landed.has(c.id)).map((c) => c.id) : [],
            held,
            order,
            paused: !!run?.paused,
          };
        });
      return delay(clone(out), 100);
    },
    asWrittenCandidates: async () => {
      const out = [...recs.values()]
        .filter((r) => (ph(r.card) === "inbox" || ph(r.card) === "planning") && (r.card.kind === "idea" || r.card.kind === "ticket"))
        .filter((r) => r.card.status !== "running" && r.criteria.length > 0)
        .map((r) => ({ id: r.card.id, title: r.card.title, criteria: r.criteria.length, has_plan: r.plan?.state === "proposed" }))
        .sort((a, b) => a.id - b.id);
      return delay(out, 40);
    },
    promoteToTicket: async (card, criteria) => {
      const r = get(card);
      r.card.kind = "ticket";
      place(r, "planning", "idle");
      r.criteria = criteria.map((text, i) => ({ number: i + 1, text, state: "pending", evidence: null }));
      log(r, { type: "promoted" }, `Promoted to a ticket with ${criteria.length} criteria.`);
      return delay(undefined);
    },
    orchestratorEnabled: async () => false,
    takeOn: async (card) => {
      const r = get(card);
      r.card.kind = "ticket";
      place(r, "planning", "idle");
      log(r, { type: "promoted" }, "Promoted to a ticket");
      return delay(undefined);
    },
    setBody: async (card, body) => {
      get(card).body = body;
      return delay(undefined);
    },
    captureIdea: async (title) => {
      // As the engine does: nothing is made while a Task already has this name.
      const same = [...recs.values()].find((c) => c.card.origin.source === "dpaperwork" && c.card.title.toLowerCase() === title.trim().toLowerCase());
      if (sourceChoice.kind === "dpaperwork" && same) return delay([{ type: "same_name_found", key: same.card.origin.key, label: same.card.origin.label }], 150);
      // A first visit has no repo, so its cards are local ones, as in the app.
      const r = create({ title: title.trim(), kind: "idea", phase: "inbox", status: "idle" }, {}, empty ? nextId++ : undefined);
      log(r, { type: "captured" }, `Captured: ${r.card.title}`);
      return delay([{ type: "card_captured", card: { id: r.card.id } }], 150);
    },
    connectRepo: async () => delay(undefined),
    connectFolder: async (folder) => {
      if (!folder.trim().startsWith("/")) {
        throw new Error(`${folder.trim()} is not a folder on this computer. Fix: choose a folder that exists.`);
      }
      // The demo's pretend folders with a GitHub origin are the Git ones.
      return delay(demoFolderSlug(folder.trim()) !== null);
    },
    inspectRepo: async (folder) => {
      const github = demoFolderSlug(folder);
      if (!folder.startsWith("/")) throw new Error(`${folder.trim()} is not a folder on this computer. Check the path and try again.`);
      return delay({ github, has_config: folder.includes("billing"), config_error: null });
    },
    sync: async () => delay(undefined),
    endUsagePause: async () => {
      usage = { pause: null, held: [] };
      return delay(undefined);
    },
  };
  // `?demo=error` makes every read fail, to see the error states.
  const broken = new URLSearchParams(location.search).get("demo") === "error";
  const fail = () => Promise.reject(new Error("The demo engine is set to fail (?demo=error)"));
  if (broken) {
    for (const name of ["morningReview", "kanban", "specs", "cardPage", "timeline"] as const) {
      (engine as Record<string, unknown>)[name] = fail;
    }
  }

  // Sign in with GitHub, simulated: the code stays pending for about five seconds, then succeeds.
  // `?demo=noclient` has no OAuth App client id, `?demo=denied` and `?demo=expired` end the
  // sign-in that way, `?demo=signedout` starts with no gh login.
  const flag = new URLSearchParams(location.search).get("demo");
  let authVia: GithubAuthStatus["via"] = flag === "signedout" ? "signed_out" : "gh_cli";
  let authLogin: string | null = flag === "signedout" ? null : "samjoshuva";
  let clientId = flag === "noclient" ? "" : "demo-client-id";
  let loginStartedAt: number | null = null;
  const authStatus = (): GithubAuthStatus => ({
    via: authVia,
    login: authLogin,
    client_id_set: clientId !== "",
    summary:
      authVia === "oauth"
        ? `Signed in as @${authLogin} via OAuth`
        : authVia === "gh_cli"
          ? `Signed in as @${authLogin} via the gh CLI`
          : "Not signed in to GitHub",
  });
  const githubAuth = {
    status: async () => delay(authStatus(), 120),
    start: async (): Promise<LoginStart> => {
      if (!clientId) {
        throw new Error(
          "Sign in with GitHub needs an OAuth App client id, and none is set. Register an OAuth App with Device Flow enabled (steps in the README, \"Sign in with GitHub\"), then set FACTORY_BOARD_GITHUB_CLIENT_ID or paste the client id here. Connecting with your gh login still works.",
        );
      }
      loginStartedAt = Date.now();
      return delay({ user_code: "WDJB-MJHT", verification_uri: "https://github.com/login/device", interval: 2, expires_in: flag === "expired" ? 6 : 900 });
    },
    poll: async (): Promise<LoginPoll> => {
      if (loginStartedAt === null) throw new Error("There is no sign-in under way. Start Sign in with GitHub first.");
      const waited = Date.now() - loginStartedAt;
      if (flag === "denied" && waited > 4000) {
        loginStartedAt = null;
        return delay({ status: "denied", message: "You declined the sign-in on GitHub, so nothing was connected. Try again when you are ready." });
      }
      if (flag === "expired" && waited > 5500) {
        loginStartedAt = null;
        return delay({ status: "expired", message: "The code ran out before it was approved. Start again to get a new one." });
      }
      if (waited > 5000 && flag !== "denied" && flag !== "expired") {
        loginStartedAt = null;
        authVia = "oauth";
        authLogin = "samjoshuva";
        return delay({ status: "signed_in", login: "samjoshuva" });
      }
      return delay({ status: "pending", interval: 2 }, 60);
    },
    cancel: async () => {
      loginStartedAt = null;
    },
    signOut: async (): Promise<GithubAuthStatus> => {
      authVia = flag === "signedout" ? "signed_out" : "gh_cli";
      authLogin = flag === "signedout" ? null : "samjoshuva";
      return delay(authStatus());
    },
    setClientId: async (id: string) => {
      clientId = id.trim();
      return delay(undefined);
    },
    openInBrowser: async (url: string) => {
      window.open(url, "_blank", "noopener,noreferrer");
    },
  };

  // GitHub sync, simulated against a made-up repo of 54 issues, none labelled `inbox` (the
  // founder's real case: sync works, nothing imports). `?demo=syncerror` makes every pass fail,
  // `?demo=syncing` makes a pass take a long time, `?demo=notconnected` starts without a repo.
  const syncFlag = new URLSearchParams(location.search).get("demo");
  const remoteIssues = Array.from({ length: 54 }, (_, i) => {
    const n = i + 1;
    const labels = [
      ...(n % 4 === 0 ? ["ready-for-agent"] : []),
      ...(n % 3 === 0 ? ["bug"] : []),
      ...(n % 5 === 0 ? ["enhancement"] : []),
      ...(n % 7 === 0 ? ["ui"] : []),
    ];
    return { number: n, title: `Repo issue ${n}`, labels, closed: n % 6 === 0 };
  });
  const importedNumbers = new Set<number>();
  let syncRepo: string | null = syncFlag === "notconnected" || empty ? null : "samjoshuva/factory-demo";
  let syncFilter: ImportFilter = demoTasks ? { mode: { labels: ["factory"] }, include_closed: false } : { mode: "inbox", include_closed: false };
  let filterChanged = false;
  let syncing = false;
  const syncListeners = new Set<(s: SyncSnapshot) => void>();
  const syncStatus: SyncStatus =
    syncFlag === "syncerror"
      ? {
          last_attempt_at: nowSec() - 40,
          last_success_at: nowSec() - 3 * 3600,
          needs_sign_in: true,
          last_result: { error: "GitHub sign-in is not working. Sign in again, then retry." },
          issues_seen: 54,
          imported_total: 0,
          pending_writes: 2,
        }
      : { needs_sign_in: false, last_attempt_at: nowSec() - 130, last_success_at: nowSec() - 130, last_result: "unchanged", issues_seen: 54, imported_total: 0, pending_writes: 0, skipped_automated: demoTasks ? 2 : 0 };
  // What the pretend dpaperwork knows about the work.
  let contextOn = demoTasks;
  const demoSkills = [
    { id: "sk1", name: "How we export data", description: "Columns, dates and money.", body: "Money is shown with two decimals and its currency. Dates are ISO.", on: demoTasks, changed: false },
    { id: "sk2", name: "Client-facing copy", description: "Tone for anything a client reads.", body: "Short sentences. No jargon.", on: false, changed: demoTasks },
  ];
  const demoFacts = ["Invoices always show the tax line", "Exports are CSV unless the client asks otherwise", "Never email a client from a script"];
  const knowledge = () => ({
    context_on: contextOn,
    projects: contextOn && sourceChoice.kind === "dpaperwork" ? [{ name: sourceChoice.project_name, client: "Acme", facts: demoFacts.length, pages: 2 }] : [],
    skills: contextOn && sourceChoice.kind === "dpaperwork" ? clone(demoSkills) : [],
  });
  const syncSnapshot = (): SyncSnapshot => ({ status: clone(syncStatus), syncing, repo: syncRepo, filter: clone(syncFilter), source: clone(sourceChoice), status_writes: statusWrites, results: resultWrites, knowledge: knowledge() });
  const pushSync = () => {
    const s = syncSnapshot();
    syncListeners.forEach((l) => l(s));
  };
  const picks = (f: ImportFilter, issue: (typeof remoteIssues)[number]) => {
    if (issue.closed && !f.include_closed) return false;
    if (f.mode === "inbox" || f.mode === "assigned") return false;
    if (f.mode === "all_open") return true;
    return f.mode.labels.some((l) => issue.labels.includes(l));
  };
  const previewCount = (f: ImportFilter) => remoteIssues.filter((i) => !importedNumbers.has(i.number) && picks(f, i)).length;
  const sync = {
    status: async () => delay(syncSnapshot(), 60),
    now: async (): Promise<SyncSnapshot> => {
      if ((!syncRepo && sourceChoice.kind !== "dpaperwork") || sourceChoice.kind === "none" || syncing) return syncSnapshot();
      syncing = true;
      pushSync();
      await delay(undefined, syncFlag === "syncing" ? 20000 : 1400);
      const now = nowSec();
      syncStatus.last_attempt_at = now;
      if (syncFlag === "syncerror") {
        syncStatus.needs_sign_in = true;
        syncStatus.last_result = { error: "GitHub sign-in is not working. Sign in again, then retry." };
      } else {
        const fresh = remoteIssues.filter((i) => !importedNumbers.has(i.number) && picks(syncFilter, i));
        for (const i of fresh) {
          importedNumbers.add(i.number);
          const r = create({ title: i.title, kind: "idea", phase: i.closed ? "shipped" : "inbox", status: "idle" });
          log(r, { type: "imported" }, "Imported from GitHub as an idea (not changed on GitHub)");
        }
        syncStatus.last_success_at = now;
        syncStatus.imported_total += fresh.length;
        syncStatus.last_result = fresh.length > 0 || filterChanged ? { imported: fresh.length } : "unchanged";
        filterChanged = false;
      }
      syncing = false;
      pushSync();
      return syncSnapshot();
    },
    labels: async (): Promise<RepoLabel[]> => {
      const counts = new Map<string, number>();
      for (const i of remoteIssues.filter((x) => !x.closed)) for (const l of i.labels) counts.set(l, (counts.get(l) ?? 0) + 1);
      return delay([...counts].map(([name, count]) => ({ name, count })).sort((a, b) => b.count - a.count || a.name.localeCompare(b.name)), 120);
    },
    preview: async (f: ImportFilter) => delay(previewCount(f), 80),
    setFilter: async (f: ImportFilter) => {
      syncFilter = clone(f);
      filterChanged = true;
      return delay(undefined, 60);
    },
    onStatus: (cb: (s: SyncSnapshot) => void) => {
      syncListeners.add(cb);
      return () => void syncListeners.delete(cb);
    },
  };
  /** Feedback about Factory: what would be filed, and sending it (the demo files nothing). */
  const feedback = {
    preview: async (kind: FeedbackKind, message: string): Promise<FeedbackIssue> => {
      const text = message.trim();
      if (text.length < 10) throw new Error("say a little more: at least 10 characters. Fix: describe what you saw or want.");
      if (text.length > 2000) throw new Error(`that is too long: 2000 characters at most (${text.length} now). Fix: shorten it.`);
      const name = { bug: "Bug", idea: "Idea", other: "Feedback" }[kind];
      const first = text.split("\n").find((l) => l.trim())?.trim().slice(0, 60) ?? "";
      return { repo: "samjoshuva/factory-board", title: `[${name}] ${first}`, body: `${text}\n\n---\nFiled from Factory demo.` };
    },
    send: async (kind: FeedbackKind, message: string): Promise<string> => {
      await feedback.preview(kind, message);
      return delay("https://github.com/samjoshuva/factory-board/issues/1", 700);
    },
  };
  let signInPolls = 0;
  const source = {
    // `?demo=signindenied` and `?demo=signinexpired`: the person says no, or the code runs out.
    signIn: {
      start: async (host: string): Promise<SignInStart> => {
        if (!host.trim().startsWith("https://")) throw new Error("The token would cross the network unprotected: only https is allowed, except on this computer.");
        signInPolls = 0;
        return delay({ user_code: "K7MQ-4XPD", url: `${host.trim().replace(/\/$/, "")}/connect-factory?code=K7MQ-4XPD`, interval: 1, expires_in: 600 }, 400);
      },
      poll: async (): Promise<SignInState> => {
        signInPolls += 1;
        if (signInPolls < 4) return delay({ status: "pending", interval: 1 }, 100);
        if (demoFlag === "signindenied") return { status: "denied", message: "You did not let Factory in, so nothing was connected. Try again when you are ready." };
        if (demoFlag === "signinexpired") return { status: "expired", message: "The code ran out before it was approved. Start again to get a new one." };
        return { status: "signed_in", address: "https://app.dpaperwork.in/api/workspaces/demo/mcp", workspace: "Acme", you: "Asha" };
      },
      cancel: async () => void (signInPolls = 0),
    },
    projects: async (address: string): Promise<SourceAccount> => {
      if (!address.startsWith("https://")) throw new Error(`${address.trim()} is not an https address. Fix: press Sign in with dpaperwork again.`);
      return delay({ workspace: "Acme", you: "Asha", projects: [{ id: "web", name: "Acme web" }, { id: "app", name: "Acme mobile" }] }, 500);
    },
    suggestRule: async (_card: number, _statement: string) => delay(undefined, 250),
    setContext: async (on: boolean) => {
      contextOn = on;
      pushSync();
      return delay(undefined, 250);
    },
    setSkill: async (id: string, on: boolean) => {
      for (const s of demoSkills) if (s.id === id) [s.on, s.changed] = [on, false];
      pushSync();
      return delay(undefined, 80);
    },
    connect: async (address: string, projects: { id: string; name: string }[]) => {
      const [project, ...more] = projects;
      sourceChoice = { kind: "dpaperwork", address: address.trim(), project_id: project.id, project_name: project.name, more };
      syncFilter = { mode: { labels: ["factory"] }, include_closed: false };
      pushSync();
      return delay(undefined, 200);
    },
    choose: async (choice: SourceChoice) => {
      sourceChoice = choice;
      lapses.clear();
      syncFilter = { mode: "inbox", include_closed: false };
      pushSync();
      return delay(undefined, 100);
    },
    writes: async (status: boolean, result: boolean) => {
      statusWrites = status;
      resultWrites = result;
      pushSync();
      return delay(undefined, 60);
    },
    answerLapse: async (card: number, choice: LapseChoice) => {
      lapses.delete(card);
      if (choice === "delete") {
        for (const r of [...recs.values()]) if (r.parent === card) recs.delete(r.card.id);
        recs.delete(card);
      }
      return delay(undefined, 150);
    },
    captureAsNew: async (title: string) => {
      create({ title: title.trim(), kind: "idea", phase: "inbox", status: "idle" });
      return delay(undefined, 150);
    },
  };
  const specRuns = {
    start: async (card: number) => {
      const kids = [...recs.values()].filter((r) => r.parent === card).map((r) => r.card);
      // The demo shows a run half way: the first Ticket has landed.
      specsRunning.set(card, { landed: new Set(kids.slice(0, 1).map((c) => c.id)), out: new Set(), paused: false, pausedKids: new Set() });
      return delay(undefined, 200);
    },
    pause: async (card: number, paused: boolean) => {
      const whole = specsRunning.get(card);
      const parent = recs.get(card)?.parent;
      const run = whole ?? (parent == null ? undefined : specsRunning.get(parent));
      if (!run) throw new Error("that card is not part of a Spec that is running.");
      if (whole) whole.paused = paused;
      else if (paused) run.pausedKids.add(card);
      else run.pausedKids.delete(card);
      return delay(undefined, 100);
    },
    leaveOut: async (card: number, out: boolean) => {
      const spec = recs.get(card)?.parent;
      const run = spec === undefined || spec === null ? undefined : specsRunning.get(spec);
      if (out) run?.out.add(card);
      else run?.out.delete(card);
      return delay(undefined, 100);
    },
    sendBack: async (card: number, children: number[]) => {
      for (const c of children) specsRunning.get(card)?.landed.delete(c);
      return delay(undefined, 100);
    },
    waitsOn: async (card: number) => {
      const spec = recs.get(card)?.parent;
      return delay([...recs.values()].filter((r) => r.parent === spec && r.card.id > card && r.card.status === "blocked").map((r) => r.card.id), 60);
    },
  };
  const connect = engine.connectRepo;
  engine.connectRepo = async (repo: string) => {
    await connect(repo);
    syncRepo = repo;
    pushSync();
  };
  const repos = createRepos(flag, () => authVia !== "signed_out");

  const orchestrator = createOrchestrator(() => {
    const r = [...recs.values()].find((c) => c.card.phase === "Inbox" && c.card.kind === "ticket") ?? [...recs.values()][0];
    if (r) log(r, { type: "decision" }, "The Orchestrator would: draft a plan for this Ticket. Why: it has criteria and nothing blocks it.");
    // Once, it cannot decide and asks you on the card; the other cards carry on.
    const ticket = [...recs.values()].find((c) => c.card.kind === "ticket" && c.card.phase !== "Done");
    if (ticket && questions.length === 0) {
      const text = "Should this include archived cards, or only open ones?";
      questions.push({ id: 1, card: ticket.card.id, from: "orchestrator", to: "founder", text, asked_at: nowSec(), passed: false, answer: null, answered_at: null });
      log(ticket, { type: "question_asked", id: 1 }, `The Orchestrator asked the founder: ${text}`);
    }
  }, () =>
    [...recs.values()]
      .filter((r) => r.card.kind !== "spec" && (r.card.status === "failed" || r.card.status === "needs_you"))
      .map((r) => {
        const last = [...r.timeline].reverse()[0]?.text ?? "See its timeline.";
        return `#${r.card.id} ${r.card.title}: ${r.card.status === "failed" ? "It failed." : "It needs you."} ${last}`;
      }), () => usage.pause !== null);

  // The browser the demo "downloads": two seconds, then installed.
  let browserInfo = { installed: false, version: null as string | null, path: null as string | null, installing: false, error: null as string | null };
  const browserListeners = new Set<(s: typeof browserInfo) => void>();
  const browser = {
    status: async () => delay({ ...browserInfo }, 10),
    install: async () => {
      if (!browserInfo.installing) {
        browserInfo = { ...browserInfo, installing: true, error: null };
        setTimeout(() => {
          browserInfo = { installed: true, version: "131.0.6778.85", path: "~/Library/Application Support/factory-board/browser/131.0.6778.85/chrome", installing: false, error: null };
          browserListeners.forEach((f) => f({ ...browserInfo }));
        }, 2000);
      }
      return { ...browserInfo };
    },
    onStatus: (cb: (s: typeof browserInfo) => void) => {
      browserListeners.add(cb);
      return () => void browserListeners.delete(cb);
    },
  };

  // The app's own updates. `?demo=updateavailable` has a newer version out, `?demo=updatewaiting`
  // does too and keeps the install waiting for work to finish, `?demo=updatefailed` makes every check
  // fail; otherwise the app is up to date (a check finds nothing).
  const updateFlag = new URLSearchParams(location.search).get("demo");
  const newer = { version: "0.1.0-beta.3", notes: "- Updates itself and says when a new version is out\n- Fixes a card stuck in Proving after a retry", declined: false };
  let updateView: UpdateView = {
    current: "0.1.0-beta.2",
    last_checked: nowSec() - 3600,
    phase: "idle",
    available: updateFlag === "updateavailable" || updateFlag === "updatewaiting" ? { ...newer } : null,
    error: null,
    working: updateFlag === "updatewaiting",
  };
  const updateListeners = new Set<(s: UpdateView) => void>();
  const setUpdate = (patch: Partial<UpdateView>) => {
    updateView = { ...updateView, ...patch };
    updateListeners.forEach((f) => f({ ...updateView }));
    return { ...updateView };
  };
  const updates = {
    status: async () => delay({ ...updateView }, 10),
    check: async () => {
      if (updateView.phase !== "idle") return { ...updateView };
      setUpdate({ phase: "checking" });
      await delay(null, 700);
      if (updateFlag === "updatefailed") {
        return setUpdate({ phase: "idle", error: "Could not check for a new version because GitHub could not be reached. Nothing has changed. Fix: check your internet connection, then press Check now." });
      }
      return setUpdate({ phase: "idle", error: null, last_checked: nowSec() });
    },
    install: async () => {
      if (updateView.phase !== "idle" || !updateView.available) return { ...updateView };
      setUpdate({ phase: "downloading", error: null });
      setTimeout(() => {
        // `?demo=updatewaiting`: work is running, so the install is ready and waits for it.
        if (updateFlag === "updatewaiting") {
          setUpdate({ phase: "waiting" });
          setTimeout(() => setUpdate({ phase: "restarting" }), 12000);
        } else {
          setUpdate({ phase: "restarting" });
        }
      }, 1500);
      return { ...updateView };
    },
    decline: async (version: string) => {
      if (updateView.available?.version === version) setUpdate({ available: { ...updateView.available, declined: true } });
      return { ...updateView };
    },
    onStatus: (cb: (s: UpdateView) => void) => {
      updateListeners.add(cb);
      return () => void updateListeners.delete(cb);
    },
  };

  return {
    engine,
    onSetup: (cb: Parameters<typeof setup.subscribe>[0]) => {
      const offs = [setup.subscribe(cb), factories.subscribe(cb)];
      return () => offs.forEach((off) => off());
    },
    factories,
    browser,
    updates,
    readiness: readinessDemo,
    sync,
    source,
    feedback,
    specRuns,
    githubAuth,
    repos,
    orchestrator: {
      ...orchestrator,
      // The switch also drives the simulated board: turns come every few seconds while it is on.
      set: (repo: string, enabled: boolean) => {
        stopTimers();
        ap.enabled = enabled;
        if (enabled) {
          apKick = setTimeout(orchestratorTick, 1200);
          apTimer = setInterval(orchestratorTick, 8000);
        }
        return orchestrator.set(repo, enabled);
      },
    },
    activity: async () => (broken ? fail() : delay(activityNow(), 80)),
    deliveryFigures: async (days: number | null) => (broken ? fail() : delay(deliveryNow(days), 80)),
    onNeedsYou: (cb: (n: NeedsYou) => void) => {
      needsListeners.add(cb);
      return () => void needsListeners.delete(cb);
    },
  };
}
