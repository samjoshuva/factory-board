import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createMock } from "./mock/backend";

/** The name of one of a Blueprint's phases, or "Inbox" before the first and "Done" after the last. */
export type Phase = string;
export type Status = "idle" | "running" | "needs_you" | "failed" | "blocked" | "later";

export type CardKind = "idea" | "ticket" | "spec" | "review" | "retro";

export interface SpecProgress {
  id: number;
  title: string;
  shipped: number;
  total: number;
  /** The Spec's Tickets, in board order. */
  children: Card[];
  /** The parent's own card, checked and approved once every Ticket has landed. */
  parent: Card;
  /** It was started and has not been delivered. */
  running: boolean;
  landed: number[];
  /** Why each Ticket that is not moving is not, by card id. */
  held: Record<number, string>;
  /** The Tickets in the order they run, each with where it is. */
  order: SpecChild[];
  /** The whole Spec is paused: nothing new starts on any Ticket. */
  paused: boolean;
}

/** Where one Ticket of a Spec is, as one word. */
export type ChildStage = "waiting" | "ready" | "running" | "needs_you" | "failed" | "paused" | "landed" | "left_out" | "done";

export interface SpecChild {
  id: number;
  stage: ChildStage;
  /** The blockers still holding it back. */
  waits_for: number[];
  /** Why it is not built, when it is left out. */
  why: string | null;
  /** Every blocker it has, met or not. */
  blockers: number[];
}

/** Where a card came from, and how that place names it. */
export interface CardOrigin {
  /** The Source's kind (`github`, `dpaperwork`), or `board` for a card made here. */
  source: string;
  key: string;
  /** The number people see: `#12`, `ACME-12`, `L-3`. */
  label: string;
  url: string | null;
}

export interface SourceProjectRef {
  id: string;
  name: string;
}

/** What the Source knows about the work, and what the person shares of it with agents. */
export interface SourceKnowledge {
  context_on: boolean;
  projects: { name: string; client: string | null; facts: number; pages: number }[];
  skills: { id: string; name: string; description: string; body: string; on: boolean; changed: boolean }[];
}

/** What one card's agents are given from the Source. */
export interface CardKnowledge {
  facts: string[];
  skills: string[];
  notes: number;
}

export type SourceChoice =
  | { kind: "github" }
  | { kind: "dpaperwork"; address: string; project_id: string; project_name: string; more?: SourceProjectRef[] }
  | { kind: "none" };

/** The code to compare while the person lets Factory in on dpaperwork's own page. */
export interface SignInStart {
  user_code: string;
  url: string;
  interval: number;
  expires_in: number;
}

export type SignInState =
  | { status: "pending"; interval: number }
  | { status: "slow_down"; interval: number }
  | { status: "signed_in"; address: string; workspace: string; you: string }
  | { status: "denied"; message: string }
  | { status: "expired"; message: string };

/** The host people sign in to. Self-hosted installs type their own. */
export const DEFAULT_DPAPERWORK_HOST = "https://app.dpaperwork.in";

export interface SourceAccount {
  workspace: string;
  you: string;
  projects: { id: string; name: string }[];
}

/** Why a card is waiting to be told what happens to it. */
export type Lapse = { kind: "gone" } | { kind: "unmatched" } | { kind: "same_name"; key: string; label: string };
export type LapseChoice = "keep" | "make_anyway" | "use_existing" | "delete";

export interface SentResult {
  text: string;
  link: string | null;
}

/** A folder a Factory builds in, Git or not, with a sentence on what it owns. */
export interface Codebase {
  name: string;
  folder: string;
  git: boolean;
  owns: string;
}

export interface Card {
  /** The board's own key. Show `cardRef(id)`, never this. */
  id: number;
  title: string;
  phase: Phase;
  /** Queued at the start of its phase, not yet started. */
  waiting: boolean;
  status: Status;
  kind: CardKind;
  created_at: number;
  origin: CardOrigin;
}

export interface MorningReview {
  /** When each listed card entered its current phase and status. */
  since: Record<number, number>;
  needs_you: Card[];
  failed: Card[];
  inbox_ideas: Card[];
  ready: Card[];
  running: Card[];
  in_review: Card[];
  /** Questions the Orchestrator asked you that nobody has answered. */
  questions: Question[];
}

/** A question on a card: a Worker asks the Orchestrator, the Orchestrator or a phase asks you. */
export interface Question {
  id: number;
  card: number;
  from: "worker" | "orchestrator" | "phase" | "check";
  to: "orchestrator" | "founder";
  text: string;
  asked_at: number;
  /** A Worker's question the Orchestrator passed on to you. */
  passed: boolean;
  answer: string | null;
  answered_at: number | null;
  /** For a phase's question: the phase that asks, and the condition it was asked under. */
  phase?: string | null;
  when?: string | null;
  /** The card went on before it was answered. */
  withdrawn?: boolean;
}

export type Mover = "founder" | "agent" | "board";

type EngineEvent = { type: string; reason?: string; card?: { id: number }; git?: boolean; key?: string; label?: string };

/** The engine answers a refused move with an event, not an error: say why in plain words. */
function refusal(events: EngineEvent[]): void {
  const refused = events.find((e) => e.type === "move_refused");
  if (refused) throw new Error(refused.reason ?? "The board did not allow that move.");
}

/** What a Blueprint phase does; Inbox and Done have none. */
export type StepType = "agent" | "checks" | "approval" | "task" | "wait" | "deliver";

export interface KanbanColumn {
  /** The Blueprint's name for the phase; "Inbox" first and "Done" last. */
  name: string;
  step: StepType | null;
  /** The phase drafts a plan that a person approves before the card moves on. */
  plan: boolean;
  /** A wait phase: what it waits for, in words. */
  waiting_for?: string | null;
  phase: Phase;
  /** Cards in the column; the waiting ones come last, in start order. */
  cards: Card[];
  /** The cards approved and waiting for their turn to start, in start order. */
  waiting: number[];
}

/** An Inbox card whose labels match more than one Blueprint. */
export interface LabelConflict {
  card: number;
  /** Names both Blueprints and the fix. */
  reason: string;
}

export interface Kanban {
  /** When each card entered its current phase and status. */
  since: Record<number, number>;
  /** The Blueprint these columns belong to. */
  blueprint: string;
  /** Every Blueprint the project has, the default first. */
  blueprints: string[];
  columns: KanbanColumn[];
  /** The Tickets each Review card carries, by the Review card's id. */
  carries: Record<number, number[]>;
  /** Cards needing the founder, across every Blueprint. */
  need_you: number;
  /** Cards the board cannot place; they show in every Blueprint's Inbox. */
  conflicts: LabelConflict[];
  usage: UsageView;
  /** The name of the Codebase each card is built in, by card; empty unless the Factory has several. */
  codebases?: Record<number, string>;
}

/** The pause at Claude's usage limit. */
export interface UsageView {
  /** Null when agents may start. `exact` is false when Claude did not say when it resets. */
  pause: { since: number; until: number; exact: boolean } | null;
  /** Cards that carry on by themselves, now or after the pause. */
  held: number[];
}

/** A Blueprint as a state diagram, as the engine follows it. */
export interface Diagram {
  /** "Inbox", the phases in file order, then "Done". */
  nodes: { name: string; step: StepType | null; waits: boolean }[];
  paths: DiagramPath[];
}

export interface DiagramPath {
  from: string;
  to: string;
  /** `fail` is the way back: failed checks, or changes asked for at an approval. */
  kind: "next" | "fail";
  /** It goes back: a `fail` path, or one to a phase every card taking it has already been in. */
  back: boolean;
  /** The condition written on the path, in plain words. */
  when: string | null;
}

/** The Blueprint a card follows, with the way it has come. */
export interface CardDiagram {
  blueprint: string;
  diagram: Diagram;
  /** The phases the card has been in, in order, ending where it is. */
  route: string[];
}

/** One phase of a Blueprint, as the list shows it. */
export interface PhaseSummary {
  name: string;
  step: StepType;
  /** A person must say so before the card leaves. */
  waits: boolean;
  /** Where a failure goes; null means it stops and asks. */
  on_fail: { back_to: string; retries: number | null } | null;
  /** The Project's skills whose full text the run is given. */
  skills?: string[];
  /** The connected tools an agent phase may use. */
  tools?: string[];
  prompt?: string | null;
  /** What an agent phase is for. An older prompt shows here until the goal is saved. */
  goal?: string | null;
  /** How to tell an agent phase is done. The Orchestrator judges against it; it is never a Check. */
  done_when?: string | null;
  /** The file a wait phase ends on. */
  file?: string | null;
  /** Where the card may go next, in order; empty means the next phase. */
  paths?: PhasePath[];
  /** Where an approval leads when approved; null means the next phase. */
  approved?: string | null;
  /** Where an approval leads when changes are requested; null means the nearest agent phase before. */
  changes?: string | null;
  /** The question an agent or checks phase asks you when its work is done. */
  question?: PhaseQuestion | null;
  /** Whether a checks phase runs the reviewer after everything else has passed. */
  review: boolean;
  /** The shell commands a checks or deliver phase runs itself. */
  commands?: string[];
  /** The checklist a checks phase scores the work against. */
  checklist?: string | null;
  /** Whether a checks phase runs the project's own checks. */
  project_checks?: boolean;
  /** Whether a checks phase judges the evidence for each acceptance criterion. */
  judge_criteria?: boolean;
  /** Where a delivery goes. Neither: its own commands deliver. */
  pull_request?: boolean;
  save_to_folder?: boolean;
  /** What is wrong with this phase, in plain words. */
  problems?: string[];
  /** Settings that differ from the Blueprint's base (names as in the file); empty without a base. */
  changed: string[];
}

/** A phase's question: what you are asked, and when (in plain words; absent means always). */
export interface PhaseQuestion {
  ask: string;
  when?: string | null;
}

/** One destination of a phase: a phase name or "Done", and when it is the one, in plain words. */
export interface PhasePath {
  to: string;
  when?: string | null;
}

export interface BlueprintSummary {
  name: string;
  /** The Blueprint a card takes when no label picks another. */
  is_default: boolean;
  labels: string[];
  /** The Blueprint this one is based on; `phases` is the combined result. */
  base: string | null;
  phases: PhaseSummary[];
  diagram: Diagram;
}

/** A Project's Blueprints as a list of phases. `blueprints` is empty when the file cannot be read; `problems` says why. */
export interface BlueprintOutline {
  /** False when the repo has no blueprint.toml and these are the built-in Blueprint. */
  on_disk: boolean;
  blueprints: BlueprintSummary[];
  problems: string[];
  /** The problems not about one phase; the rest are on their phase. */
  file_problems?: string[];
}

/** A ready-made Blueprint someone starts from. Its phases show before anything is written. */
export interface BlueprintTemplate {
  id: string;
  name: string;
  summary: string;
  phases: PhaseSummary[];
  diagram: Diagram;
  /** The skills it comes with. */
  skills: string[];
}

/** One command a phase asks to run, as it will be typed, and whether a person approved exactly this text. */
export interface CommandToApprove {
  command: string;
  approved: boolean;
}

/** The commands of one checks or deliver phase. The board runs none of them until each is approved. */
export interface PhaseCommands {
  blueprint: string;
  phase: string;
  step: StepType;
  commands: CommandToApprove[];
}

/** A secret a Blueprint's delivery names, and whether a person has stored it. The value is never sent back. */
export interface SecretStatus {
  name: string;
  stored: boolean;
  /** Each Blueprint and phase that names it. */
  used_by: string[];
}

/** A skill in a bundle, shown in full before it is written. */
export interface ImportSkill {
  name: string;
  description: string;
  /** The whole SKILL.md. */
  content: string;
  files: { name: string; content: string }[];
  problems: string[];
  /** A skill of this name is here with other text: not replaced, and the import is refused. */
  taken: boolean;
  /** The Project already has exactly this skill. */
  same: boolean;
}

export interface ImportInstructions {
  content: string;
  /** The Blueprint already has instructions here with other text: not replaced, and the import is refused. */
  taken: boolean;
  same: boolean;
}

/** What importing a shared Blueprint file would do, read without writing anything. */
export interface BlueprintImportPreview {
  /** The Blueprint's name in the file, when it has exactly one. */
  blueprint: string | null;
  labels: string[];
  diagram: Diagram;
  /** Every phase with every command it would run once a person approves it. */
  phases: { phase: string; step: StepType; commands: string[]; skills: string[]; goal: string | null; done_when: string | null; question: PhaseQuestion | null }[];
  /** A Blueprint of that name already exists in this project. */
  name_taken: boolean;
  label_conflicts: { label: string; blueprint: string }[];
  /** The skills a bundle brings, each in full. Empty for a plain Blueprint file. */
  skills: ImportSkill[];
  /** The bundle's Orchestrator instructions, in full. */
  instructions: ImportInstructions | null;
  /** Why the file cannot be imported at all (does not parse, or the board cannot run it). */
  problems: string[];
}

/** The Orchestrator's instructions for one Blueprint: a file in the Project, kept with a card's version like its skills. */
export interface BlueprintInstructions {
  blueprint: string;
  /** Where the file is, relative to the Project. */
  path: string;
  /** The text as written; null when there is no file yet. */
  content: string | null;
  /** What is wrong with it, in words that never repeat the text. */
  problems: string[];
}

/** A skill installed on this machine that can be copied into the Project. */
export interface InstalledSkill {
  /** The folder name; what the copy is called in the Project. */
  name: string;
  /** How Claude Code invokes it, for example `plugin:name`. */
  invoked_as: string;
  /** Where it was found, in words. */
  source: string;
  description: string;
  /** Its other files, copied with it. */
  files: string[];
  /** The Project already has a skill of this name: a copy is refused, never overwrites. */
  in_project: boolean;
}

/** What the step form holds. Mirrors the engine's `StepEdit`; empty means the setting is not written. */
export interface StepEdit {
  blueprint: string;
  /** The step being changed, by its name now; null adds one. */
  original: string | null;
  /** For a new step, the one it follows; null puts it first. */
  after: string | null;
  name: string;
  step: StepType;
  goal: string;
  done_when: string;
  skills: string[];
  tools: string[];
  prompt: string;
  wait: boolean;
  question: PhaseQuestion | null;
  paths: PhasePath[];
  project_checks: boolean;
  judge_criteria: boolean;
  review: boolean;
  checklist: string;
  back_to: string | null;
  retries: number | null;
  commands: string[];
  file: string;
  pull_request: boolean;
  save_to_folder: boolean;
}

export type StepMove = "up" | "down" | "remove";

/** The blueprint file before and after a step change; `before` is null when the project has none yet. */
export interface StepChange {
  before: string | null;
  after: string;
}

/** One skill of the Project: a folder in `.claude/skills` with a SKILL.md. */
export interface Skill {
  /** The folder name. */
  name: string;
  /** From the front matter; empty when missing. */
  description: string;
  /** The whole SKILL.md as written. */
  content: string;
  /** The instructions after the front matter. */
  body: string;
  /** Other files in the folder, copied with the skill. */
  files: string[];
  /** What is wrong with it, in words that never repeat the content. */
  problems: string[];
  /** The phases that name it, as `blueprint / phase`. */
  used_by: string[];
}

/** The project file in the editor; `on_disk` is false when `text` is a draft for a repo with none. */
export type MergeMethod = "squash" | "merge" | "rebase";
export interface ConfigCheck {
  name: string;
  command: string;
}
/** How hard an agent thinks. More costs more and takes longer. */
export type Effort = "low" | "medium" | "high" | "xhigh" | "max";
/** The Codebase file (project.toml) with defaults filled in. Mirrors the engine's `ProjectConfig` (the parts the form shows). */
export interface ConfigValues {
  repo: { base_branch: string; merge_method: Record<string, MergeMethod> };
  agent: { model: string | null; effort: Effort | null; api_key_switch: boolean; allowed_env: string[] };
  worktree: { setup: string[]; teardown: string[] };
  /** What the board starts before a build and before Proving when it is down. */
  services: { name: string; ready: string; start: string }[];
  checks: ConfigCheck[];
  proof: { screenshot: unknown[]; performance: unknown | null; behaviour: unknown | null };
  gates: { migration_paths: string[]; migration_commands: string[]; auth_paths: string[]; outward_allow: string[] };
  limits: { concurrency: number; retries: number; command_minutes: number; cost_usd_per_card: number | null; max_turns_per_card: number | null };
  instructions: { files: string[] };
  autopilot: { build_ready_issues: boolean; ready_label?: string | null; open_pull_request: boolean; merge_when_proved: boolean };
  review: { e2e: string | null };
}
export interface ConfigOutline {
  /** Null when the text cannot be read as settings. */
  values: ConfigValues | null;
  /** The settings written in the text, as `section.key`. */
  set: string[];
  problems: { section: string | null; message: string }[];
}
export type ConfigValue = boolean | number | string | string[] | ConfigCheck[] | Record<string, MergeMethod>;
export interface ConfigChange {
  section: string;
  key: string;
  value: ConfigValue | null;
}

export interface ConfigFile {
  text: string;
  on_disk: boolean;
  /** The file in use: project.toml, or factory.toml from before. */
  path: string;
  /** Set when both files exist: says the old one is ignored. */
  ignored: string | null;
}

/** How a Project works, read from its files: every sentence comes from a setting, so it holds whoever wrote the file. */
export interface WayOfWorking {
  outline: BlueprintOutline;
  /** The Project has a blueprint.toml or factory.toml of its own. */
  set_up: boolean;
  /** The branch work starts from; null for a folder without Git. */
  base_branch: string | null;
  /** Commands run once in each card's copy. */
  prepare: string[];
  /** What "done" means: the project's checks, in order. */
  checks: ConfigCheck[];
  /** What it does without asking, and where it stops by itself. */
  alone: string[];
  /** What agents and commands may use beyond the card's own folder. */
  reach: string[];
  /** Commands the phases themselves run, with what a person has approved. */
  commands: PhaseCommands[];
}

/** One file a setup writes. `before` is what it holds now; null when it is new. */
export interface SetupFile {
  path: string;
  text: string;
  before: string | null;
}

/** A setup being worked out, as you read it before accepting. Nothing is written until then. */
export interface SetupView {
  repo: string;
  /** Accepting names it, so it is the draft that was shown. */
  number: number;
  state: "drafting" | "ready" | "failed";
  /** What you wrote that this draft answers: how you work, then each change. */
  words: string[];
  /** What you wrote last, until a draft answers it. */
  asked: string | null;
  failure: string | null;
  /** The agent's own account of the draft. Show it as that, never as what the files do. */
  summary: string;
  /** What to check in a project file the board drafted itself. */
  notes: string[];
  cost_usd: number;
  /** How the Project would work, read from the drafted files. Null when there is no draft yet. */
  way: WayOfWorking | null;
  files: SetupFile[];
  /** Why it cannot be accepted as it is. */
  problems: string[];
}

export type CriterionState = "pending" | "proved" | "unproved" | "not_applicable";
export type TimelineKind =
  | { type: "moved"; from: Phase; to: Phase; by: Mover }
  | { type: "task_done"; phase: Phase }
  | { type: "wait_ended"; phase: Phase; file: string | null }
  | { type: "move_refused"; from: Phase; to: Phase; by: Mover; reason: string }
  | { type: "captured" }
  | { type: "imported" }
  | { type: "promoted" }
  | { type: "comment" }
  | { type: "criterion_updated" }
  | { type: "comments_delivered" }
  | { type: "decision" }
  | { type: "worker_started" }
  | { type: "worker_report" }
  | { type: "question_asked"; id: number }
  | { type: "question_answered"; id: number }
  | { type: "later" }
  | { type: "tool_refused"; by: "orchestrator" | { worker: { card: number } }; tool: string }
  | { type: "run_started" }
  | { type: "run_progress" }
  | { type: "done_checked" }
  | { type: "run_ended" }
  | { type: "run_cap_reached" }
  | { type: "version_kept" }
  | { type: "version_restored" }
  | { type: "gate_blocked" }
  | { type: "gate_decision" }
  | { type: "plan_drafted" }
  | { type: "plan_approved" }
  | { type: "plan_denied" }
  | { type: "proving_started" }
  | { type: "check_finished" }
  | { type: "proof_recorded" }
  | { type: "proving_passed" }
  | { type: "proving_failed" }
  | { type: "environment_problem" }
  | { type: "usage_limit" }
  | { type: "sent_back" }
  | { type: "unproved_approved" }
  | { type: "pull_request_opened" }
  | { type: "pull_request_updated" }
  | { type: "pull_request_warning" }
  | { type: "merge_gate_approved" }
  | { type: "pull_request_merged" }
  | { type: "merged_locally" }
  | { type: "saved_to_folder" }
  | { type: "save_held" }
  | { type: "merge_refused" }
  | { type: "auto_merge_changed" }
  | { type: "changes_requested" }
  | { type: "landed" }
  | { type: "caps_changed" }
  | { type: "teardown_failed" }
  | { type: "autopilot" }
  | { type: "recovered" };

export type ResultStatus = "passed" | "failed" | "skipped";

/** One Check's result in one Proving run. `log` is the evidence link to the full log. */
export interface CheckResult {
  name: string;
  command: string;
  status: ResultStatus;
  log: string;
  log_tail: string;
}

/**
 * Why a Proof item or a run failed. A wrong result is the work's and spends a retry; an
 * environment failure (no recipe, a command that cannot start, a service down) is the machine's or
 * the project file's: no retry is spent and the card waits for you with the fix.
 */
export type FailureClass = "wrong" | "environment";

/** One piece of Proof. `files` are evidence links into the local proof folder. */
export interface ProofItem {
  kind: ProofKind;
  name: string;
  status: ResultStatus;
  summary: string;
  files: string[];
  /** Set when the item failed. */
  failure?: FailureClass | null;
}

/** A person's override of a failed checklist item. The score itself is kept. */
export interface ChecklistOverride {
  note: string;
  at: number;
}

/** One item of a checks phase's written checklist, scored by a second agent. */
export interface ChecklistResult {
  number: number;
  item: string;
  status: ResultStatus;
  reason: string;
  overridden: ChecklistOverride | null;
}

/** What the criteria judge says one criterion's evidence does. */
export type CriterionVerdict = "shows" | "does_not_show" | "cannot_tell";

/** The criteria judge's verdict on one criterion of a Proving run. A rejection can be overridden; the verdict itself is kept. */
export interface CriterionJudgement {
  number: number;
  /** The criterion's words as judged; absent or empty for runs saved before they were kept. */
  criterion?: string;
  verdict: CriterionVerdict;
  /** One sentence naming what was seen. */
  reason: string;
  /** The evidence Proof claimed for the criterion. */
  evidence: string | null;
  overridden: ChecklistOverride | null;
}

/** One thing the reviewer found wrong. */
export interface ReviewFinding {
  where: string;
  tried: string;
  happened: string;
  /** Worth saying, but it did not send the card back. */
  note?: boolean;
}

/** `off`: the phase does not review. `skipped`: an earlier step failed. `no_verdict`: no usable answer, never a pass. */
export type ReviewStatus = "off" | "skipped" | "passed" | "failed" | "no_verdict";

/** The reviewer's part of a Proving run. A pass means nothing was found, not that the change is proved. */
export interface Review {
  status: ReviewStatus;
  reason: string;
  findings: ReviewFinding[];
  /** The board's own run of the end-to-end suite; skipped when none is configured. Absent when the reviewer was not started. */
  e2e?: CheckResult | null;
  /** A person's override of a failed review. The findings stay. */
  overridden?: ChecklistOverride | null;
  /** The suite failed and the reviewer gave no verdict: nobody read the work, so it cannot be overridden. */
  no_answer?: boolean;
  /** Criteria (number, evidence link) the run would have proved had the review not failed. */
  held?: [number, string][];
  /** Whether a person may override this review now. Set on the card page. */
  can_override?: boolean;
  /** The checks phase to move the card to first, when nothing else stands in the way of an override. */
  override_in?: string | null;
}

export interface ProvingRun {
  number: number;
  at: number;
  /** The checks phase it ran in. Absent for runs saved before this was recorded. */
  phase?: string;
  checks: CheckResult[];
  proofs: ProofItem[];
  checklist: ChecklistResult[];
  /** Empty when the phase does not judge, the judge did not run, or the run is older than judging. */
  verdicts: CriterionJudgement[];
  /** Absent for a phase that is not a checks phase and for runs older than the reviewer. */
  review?: Review;
  passed: boolean;
  explanation: string | null;
  /** Set when the run failed. */
  failure?: FailureClass | null;
  /** An agent has worked on the card since this run, so it says nothing about that work. */
  superseded?: boolean;
  /** Ways the change weakens what checks it: deleted or switched-off tests, edited CI files. */
  weakened?: string[];
}

export interface ProvingRecord {
  runs: ProvingRun[];
  retries_used: number;
  /** Plain explanation shown when the retry limit was reached (the card needs you). */
  stopped: string | null;
  approved_unproved: number[];
}

export type ProofKind = "ui" | "performance" | "behaviour_or_data" | "none";
/** A card with acceptance criteria still waiting for a plan. */
export interface AsWrittenCandidate {
  id: number;
  title: string;
  criteria: number;
  /** A drafted plan is waiting; approving as written drops it. */
  has_plan: boolean;
}

export type PlanState = "proposed" | "approved" | "denied";

/** Which Proof settles one acceptance criterion; `none` means no automatic proof can. */
export interface CriterionPlan {
  number: number;
  proof: ProofKind;
  recipe?: string | null;
  /** For UI proof, the page that shows it, such as `/clients`. */
  page?: string | null;
}

/** A smaller Ticket proposed in place of one too big for one agent run. */
export interface ChildDraft {
  title: string;
  criteria: string[];
  /** In a Factory with several Codebases: the name of the one it is built in. Tickets are blocked in list order. */
  codebase?: string | null;
}

/** A card's plan: the build reads the summary, later phases the Proof kinds and PR grouping. */
export interface Plan {
  summary: string;
  proof_kinds: ProofKind[];
  criteria?: CriterionPlan[];
  /** Not empty: approving makes these Tickets instead of building this one. */
  split?: ChildDraft[];
  /** Tickets sharing one pull request, this card included. */
  pr_group: number[];
  state: PlanState;
  notes: string[];
  approved_at: number | null;
}

export type Gate =
  | "plan_approval"
  | "migration_or_auth"
  | "rule_change"
  | "pull_request_ready"
  | "release"
  | "outward_action";

/** An action the guard stopped; the founder decides. `gate` is null when the guard itself failed. */
export interface PendingApproval {
  gate: Gate | null;
  action: string;
  explanation: string;
  at: number;
}

/** A changed file on a gated path: the gate badge. */
export interface GatedPath {
  gate: Gate;
  path: string;
}

/** The founder's choice on a blocked action. There is no always-approve. */
export type GateDecision =
  | { type: "approve_once" }
  | { type: "approve_for_card" }
  | { type: "deny"; note: string };

export interface Criterion {
  number: number;
  text: string;
  state: CriterionState;
  evidence: string | null;
}

export interface TimelineEntry {
  at: number;
  kind: TimelineKind;
  text: string;
  delivered: boolean;
}

/** The draft pull request the board opened. Its Review card has the same id as `number`. */
export interface PullRequest {
  number: number;
  url: string;
  branch: string;
  base: string;
  draft: boolean;
  lead: number;
  tickets: number[];
  updates: number;
  /** How it stands on GitHub, as last seen or as the board left it. */
  on_github?: "open" | "merged" | "closed";
}

export type ProposalTarget =
  | { type: "rules_entry"; file: string; entry: string }
  | { type: "project_setting"; setting: string }
  | { type: "check"; name: string }
  | { type: "skill"; name: string }
  | { type: "follow_up_idea"; title: string };

export type ProposalState = "proposed" | "approved" | "rejected";
export type Verdict = "kept" | "revert_proposed" | "inconclusive";

export interface Metric {
  kind: string;
  contains: string | null;
}

export interface Proposal {
  /** Stable within its Retro. The list order is the ranking, most severe first. */
  number: number;
  summary: string;
  target: ProposalTarget;
  project: string;
  severity: number;
  /** Cards that show the problem: at least two, or one flagged as a severe incident. */
  evidence: number[];
  severe_incident: boolean;
  metric: Metric | null;
  state: ProposalState;
  baseline: number | null;
  /** The card carrying the change, once shipped. */
  change: number | null;
  idea: number | null;
  revert_of: { retro: number; number: number } | null;
  verdict: Verdict | null;
  measured: { at: number; since: number; before: number; after: number } | null;
}

export interface RetroRecord {
  at: number;
  repo: string;
  report: string;
  numbers: { label: string; value: string }[];
  digest: string;
  proposals: Proposal[];
  refused: { summary: string; reason: string }[];
  remeasured: {
    proposal: { retro: number; number: number };
    summary: string;
    metric: string;
    before: number;
    after: number;
    verdict: Verdict;
  }[];
}

export interface MoveOption {
  phase: Phase;
  skips: string[];
}

/** Where a card's own agent run stands, and what can be done with it. */
export interface RunSummary {
  state: "running" | "completed" | "stopped" | "cap_reached" | "failed" | "torn_down" | "needs_approval";
  resumable: boolean;
  has_worktree: boolean;
  discardable: boolean;
  reason: string | null;
  /** The Project skills this run was given, by name. */
  skills?: string[];
  /** What the Orchestrator told the Worker to do; null for a run you started. */
  brief: string | null;
}

/** Where a plan says its card is built, and why. */
export interface PlanCodebase {
  /** The Codebase; null while the plan could not tell (a Question waits for you). */
  codebase: Codebase | null;
  reason: string;
  question: number | null;
}

export interface CardPage {
  card: Card;
  /** Where the plan says the card is built; null unless the Factory has several Codebases. */
  plan_codebase?: PlanCodebase | null;
  /** The Codebase the card is built in; null unless the Factory has several. */
  codebase?: Codebase | null;
  /** What the card's agents are given from the Source; null when nothing is shared. */
  knowledge?: CardKnowledge | null;
  /** Its Blueprint as a state diagram, with the route it has taken. */
  diagram?: CardDiagram | null;
  /** When the card entered its current phase and status. */
  since: number;
  /** Each time the card waited on you, oldest first. */
  stops: CardStop[];
  /** The phases you can move the card to now, each with the phases the move passes over. */
  moves: MoveOption[];
  /** The issue's text; empty when the card has no issue yet. */
  body: string;
  issue_url: string | null;
  /** Why this card is waiting to be told what happens to it. */
  lapse?: Lapse | null;
  /** What was, or is waiting to be, posted on the card's Task. */
  result?: SentResult | null;
  criteria: Criterion[];
  timeline: TimelineEntry[];
  pending_comments: TimelineEntry[];
  /** Questions asked on this card, oldest first. */
  questions: Question[];
  /** Of those, the ones waiting for your answer. */
  questions_for_founder: Question[];
  /** The rest worth reading: answered ones, and a Worker's not yet passed on to you. */
  questions_earlier: Question[];
  carries: Card[];
  pending_approval: PendingApproval | null;
  gated_paths: GatedPath[];
  plan: Plan | null;
  proving: ProvingRecord | null;
  run: RunSummary | null;
  pull_request: PullRequest | null;
  /** Review card: every gated path has your approval for merging (true when nothing is gated). */
  merge_gate_approved: boolean;
  /** Retro card: the report, figures, ranked proposals and re-measures. */
  retro: RetroRecord | null;
  /** A newer version of the card's Blueprint exists than the one it started with. */
  blueprint_update: BlueprintUpdate | null;
  /** The person's task the card waits on, with the phase's instructions. */
  task: PersonTask | null;
  approval_question: PersonTask | null;
  /** A project without Git: the kept versions of the Card's folder, newest first. */
  versions: FolderVersion[];
  /** At an approval: the files the phases since the last approval named as their evidence, read from the Card's folder. */
  proof_files: PhaseProofFile[];
  /** What the card waits for in a wait phase. */
  waiting_for: WaitingFor | null;
  /** Set while the card waits for a person to deliver it by saving to a folder. */
  save_delivery: SaveDelivery | null;
  /** The card waits for the founder to merge it into the local base branch (no GitHub repo). */
  local_merge: boolean;
  /** GitHub has been asked to merge its pull request and has not answered. */
  merging?: boolean;
  /** GitHub last refused the merge over conflicts. */
  conflicted?: boolean;
  /** The project lets the board merge this by itself: where that stands. */
  auto_merge?: { reason: string; needs_person: boolean } | null;
}

/** One kept version of a Card's folder (a project without Git). */
export interface FolderVersion {
  id: string;
  /** Unix seconds. */
  at: number;
  label: string;
}

/** A delivery that saves the card's files to a folder a person chooses. */
export interface SaveDelivery {
  phase: string;
  /** The folder chosen for this phase, once there is one. */
  folder: string | null;
}

/** One file a phase named as its evidence. */
export interface PhaseProofFile {
  phase: Phase;
  /** The name as the phase wrote it, relative to the Card's folder. */
  name: string;
  /** The file is not in the Card's folder. */
  missing: boolean;
  /** What the file says (cut at 64 KB); null when missing. */
  text: string | null;
  truncated: boolean;
}

/** What a card in a wait phase waits for. A person can end the wait; a file in the card's folder ends it too. */
export interface WaitingFor {
  phase: Phase;
  description: string;
  file: string | null;
}

/** A phase only a person can do. Marking it done is a person's action; the agent and the Orchestrator never do it. */
export interface PersonTask {
  phase: Phase;
  instructions: string;
}

/** An offer to move a started card to the current version of its Blueprint. */
export interface BlueprintUpdate {
  blueprint: string;
  /** The phase the card would land in. */
  lands_in: Phase;
  /** Skills whose text differs between the card's version and the current one. */
  changed_skills: string[];
  /** The Orchestrator's instructions for the Blueprint differ between the card's version and the current one. */
  instructions_changed: boolean;
}

export interface RepoInspection {
  /** `owner/name` of the folder's GitHub origin, or null when it has none. */
  github: string | null;
  has_config: boolean;
  /** Plain-words problem with an existing project file, with its line and fix. */
  config_error: string | null;
}

const tauriEngine = {
  /**
   * Run the Retro over the board's records (background). With `onlyIfDue` it is the clock tick:
   * nothing starts unless two weeks have passed. Resolves with whether a Retro started.
   */
  runRetro: (repo: string, onlyIfDue: boolean) => invoke<boolean>("run_retro", { repo, onlyIfDue }),
  approveProposal: (retro: number, number: number) =>
    invoke("dispatch", { command: { type: "approve_proposal", retro, number } }),
  rejectProposal: (retro: number, number: number) =>
    invoke("dispatch", { command: { type: "reject_proposal", retro, number } }),
  /** Take back a decision on a proposal, while nothing has been made from it. */
  reopenProposal: (retro: number, number: number) => invoke("dispatch", { command: { type: "reopen_proposal", retro, number } }),
  /** Make the approved changes for one project (background): one card, one pull request. */
  shipRetroChanges: (retro: number, repo: string) => invoke("ship_retro_changes", { retro, repo }),
  /**
   * Start (or resume) a card's agent run in the background. `resume` continues the stored session
   * (after a crash or a stop); without it the run starts fresh. Progress arrives on `run-event`.
   */
  startRun: (card: number, repo: string, prompt: string | null, resume: boolean) =>
    invoke("start_run", { card, repo, prompt, resume }),
  /** Ask a running agent to stop. False when no agent process is running for the card. */
  stopRun: (card: number) => invoke<boolean>("stop_run", { card }),
  /** Delete the card's worktree and private database. Commits on its branch are kept. */
  teardownRun: (card: number, repo: string) => invoke("teardown_run", { card, repo }),
  /** Run the planning agent in the repo checkout (background). Progress arrives on `run-event`. */
  planCard: (card: number, repo: string) => invoke("plan_card", { card, repo }),
  approvePlan: (card: number) => invoke("dispatch", { command: { type: "approve_plan", card } }),
  denyPlan: (card: number, note: string) =>
    invoke("dispatch", { command: { type: "deny_plan", card, note } }),
  /** Mark the person's task a card waits on as done; the card moves on. */
  completeTask: (card: number) => invoke("dispatch", { command: { type: "complete_task", card } }),
  /** End the wait a card is in; the card moves on. */
  completeWait: (card: number) => invoke("dispatch", { command: { type: "complete_wait", card } }),
  /** Move a started card to the current version of its Blueprint. */
  useCurrentBlueprint: (card: number) => invoke("dispatch", { command: { type: "use_current_blueprint", card } }),
  /** Take a Ticket with acceptance criteria to Ready with no planning run. */
  approveAsWritten: (card: number, proofKinds: ProofKind[]) =>
    invoke("dispatch", { command: { type: "approve_as_written", card, proof_kinds: proofKinds } }),
  /** Send a pull request back: new review comments and the note go to the build. */
  requestChanges: (card: number, note: string) =>
    invoke("dispatch", { command: { type: "request_changes", card, note } }),
  /** One card's own caps, instead of the project file's. */
  setCardCaps: (card: number, costCents: number | null, maxTurns: number | null) =>
    invoke("dispatch", { command: { type: "set_card_caps", card, cost_cents: costCents, max_turns: maxTurns } }),
  moveInReady: (card: number, direction: "up" | "down") =>
    invoke("dispatch", { command: { type: "move_in_ready", card, direction } }),
  /** Start Building on the top Ready cards with closed blockers, up to the concurrency limit. */
  runBuilder: (repo: string) => invoke<number[]>("run_builder", { repo }),
  /** Run the Checks and Proof for a card in Proving (background). The result arrives on `run-event`. */
  runProving: (card: number, repo: string) => invoke("run_proving", { card, repo }),
  /** Send a Proving card to Review. Unproved criteria need `approveUnproved`, recorded on the timeline. */
  sendToReview: (card: number, approveUnproved: boolean) =>
    invoke<EngineEvent[]>("dispatch", { command: { type: "send_to_review", card, approve_unproved: approveUnproved } }).then(refusal),
  /** The board pushes the branch and opens the draft pull request for this Ticket and its plan's group. */
  openPullRequest: (card: number, repo: string) =>
    invoke("dispatch", { command: { type: "open_pull_request", card, repo } }),
  /** After a rework: edit the same pull request to show the latest run. */
  updatePullRequest: (card: number, repo: string) =>
    invoke("dispatch", { command: { type: "update_pull_request", card, repo } }),
  /** Approve the gated paths of a pull request. Recorded on the timeline; a gated diff cannot merge without it. */
  approveMergeGate: (card: number) =>
    invoke("dispatch", { command: { type: "approve_merge_gate", card } }),
  /**
   * Merge the pull request (founder's click only). Resolves with the events; a `merge_refused`
   * event carries GitHub's own reason and means nothing changed.
   */
  mergePullRequest: async (card: number, repo: string, started: () => void) => {
    type Outcome = { type: string; review?: number; reason?: string };
    let answer: (o: Outcome) => void = () => undefined;
    const answered = new Promise<Outcome>((resolve) => (answer = resolve));
    const off = await listen<Outcome>("run-event", ({ payload: p }) => {
      if (p.review === card && (p.type === "pull_request_merged" || p.type === "merge_refused")) answer(p);
    });
    try {
      // The board asks GitHub in the background, so the window stays usable while it answers.
      await invoke("merge_in_background", { card, repo });
      started();
      return [await answered];
    } finally {
      off();
    }
  },
  /** Send the card back to merge the base branch into its work (founder's click only). */
  fixConflicts: (card: number, repo: string) =>
    invoke<EngineEvent[]>("dispatch", { command: { type: "fix_conflicts", card, repo } }).then(refusal),
  /** Merge into the local base branch (founder's click only, with no repo connected). */
  mergeLocally: (card: number, repo: string) =>
    invoke<{ type: string; reason?: string }[]>("dispatch", { command: { type: "merge_locally", card, repo } }),
  /**
   * Deliver by saving the card's files to a folder (a person's click only). `folder` null uses the
   * one chosen before. A `save_needs_yes` event lists files that would be replaced: nothing was
   * saved; call again with `overwrite` true to replace them.
   */
  saveToFolder: (card: number, repo: string, folder: string | null, overwrite: boolean) =>
    invoke<{ type: string; existing?: string[]; files?: string[] }[]>("dispatch", {
      command: { type: "save_to_folder", card, repo, folder, overwrite },
    }),
  /** The full text of a stored proof file, such as a check log. */
  proofBytes: (card: number, run: number, name: string) => invoke<number[] | null>("proof_bytes", { card, run, name }),
  proofText: (card: number, run: number, name: string) => invoke<string | null>("proof_text", { card, run, name }),
  /** Put a Card's folder back to a kept version. The folder as it is now is kept first, so no version is lost. */
  restoreVersion: (card: number, repo: string, version: string) =>
    invoke("dispatch", { command: { type: "restore_version", card, repo, version } }),
  cardPage: (card: number) => invoke<CardPage>("card_page", { card }),
  /** The Factory's Codebases, in order. One only (or none) for a board with a single folder. */
  codebases: () => invoke<Codebase[]>("codebases"),
  /** Say which Codebase a card is built in. Rejects once its first run has started. */
  setCardCodebase: (card: number, folder: string) =>
    invoke("dispatch", { command: { type: "set_card_codebase", card, folder } }),
  /** Add a Codebase to the open Factory. Rejects when its folder is already one. */
  addCodebase: (codebase: Codebase) => invoke<void>("add_codebase", { codebase }),
  /** Record the decision, then resume the run with it. `repo` is the local checkout folder. */
  decideGate: (card: number, repo: string, decision: GateDecision) =>
    invoke("decide_gate", { card, repo, decision }),
  addComment: (card: number, text: string) =>
    invoke("dispatch", { command: { type: "add_comment", card, text } }),
  /** Answer a question the Orchestrator asked you; it wakes the Orchestrator. */
  answerQuestion: (question: number, text: string) =>
    invoke("dispatch", { command: { type: "answer_question", question, text } }),
  /** A person's override of a `does_not_show` verdict, with a note. The engine refuses it from an agent or the Orchestrator. */
  overrideCriterion: (card: number, run: number, criterion: number, note: string) =>
    invoke("dispatch", { command: { type: "override_criterion", card, run, criterion, note } }),
  /** A person's override of a failed review, with a note. Only the latest run, with the card in its checks phase and not running. */
  overrideReview: (card: number, run: number, note: string) =>
    invoke("dispatch", { command: { type: "override_review", card, run, note } }),
  overrideChecklist: (card: number, run: number, item: number, note: string) =>
    invoke("dispatch", { command: { type: "override_checklist", card, run, item, note } }),
  setCriterion: (card: number, number: number, state: CriterionState, evidence: string | null) =>
    invoke("dispatch", { command: { type: "set_criterion", card, number, state, evidence } }),
  /** How the project works now, read from its files. */
  wayOfWorking: (folder: string) => invoke<WayOfWorking>("way_of_working", { folder }),
  /** The setup being worked out for this folder, or null. */
  setupView: (folder: string) => invoke<SetupView | null>("setup_view", { folder }),
  /** Ask Claude Code for a draft from your words, or for a change to the one shown. Runs in the background; `run-event`s say how it goes. */
  draftSetup: (folder: string, words: string) => invoke<void>("draft_setup", { folder, words }),
  /** Stop the agent that is drafting. */
  stopSetup: () => invoke<boolean>("stop_setup"),
  /** Draft from a ready-made way of working, with no agent. */
  /** Write the draft that was shown and approve the commands in it. Refused when the draft or a file it replaces changed since. */
  acceptSetup: (repo: string, number: number) => invoke("dispatch", { command: { type: "accept_setup", repo, number } }),
  discardSetup: () => invoke("dispatch", { command: { type: "discard_setup" } }),
  readConfig: (folder: string) => invoke<ConfigFile>("read_config", { folder }),
  checkConfig: (text: string) => invoke<string[]>("check_config", { text }),
  /** factory.toml text as form fields, saved or not. */
  configOutlineOf: (text: string) => invoke<ConfigOutline>("config_outline_of", { text }),
  /** The text with one setting changed; comments and other lines stay. */
  editConfigText: (text: string, change: ConfigChange) => invoke<string>("edit_config_text", { text, change }),
  /** What is wrong with the repo's blueprint.toml, or null. */
  checkBlueprint: (folder: string) => invoke<string | null>("check_blueprint", { folder }),
  readBlueprint: (folder: string) => invoke<ConfigFile>("read_blueprint", { folder }),
  /** The Blueprints as a list of phases, read from the file the board runs. Writes nothing. */
  blueprintOutline: (folder: string) => invoke<BlueprintOutline>("blueprint_outline", { folder }),
  /** The same list for text being edited, saved or not. With `folder`, a phase naming a skill the Project lacks or cannot use shows it as a problem. */
  blueprintOutlineOf: (text: string, folder?: string | null) => invoke<BlueprintOutline>("blueprint_outline_of", { text, folder: folder ?? null }),
  /** The built-in Templates, each with its phases. */
  blueprintTemplates: () => invoke<BlueprintTemplate[]>("blueprint_templates"),
  /** The commands the blueprint file asks to run, with what is approved. */
  commandApprovals: (folder: string) => invoke<PhaseCommands[]>("command_approvals", { folder }),
  /** Approve the commands of a phase exactly as shown; refused when the file changed since. */
  approveCommands: (repo: string, blueprint: string, phase: string, commands: string[]) =>
    invoke("dispatch", { command: { type: "approve_commands", repo, blueprint, phase, commands } }),
  /** The secrets the Blueprints name, and which are stored in the keychain. */
  secrets: (folder: string) => invoke<SecretStatus[]>("secrets", { folder }),
  /** Enter or replace a secret. It goes to the keychain and is never shown again. */
  setSecret: (repo: string, name: string, value: string) =>
    invoke("dispatch", { command: { type: "set_secret", repo, name, value } }),
  removeSecret: (repo: string, name: string) => invoke("dispatch", { command: { type: "remove_secret", repo, name } }),
  /** One Blueprint as a file to give to another team. */
  exportBlueprint: (folder: string, blueprint: string) => invoke<string>("export_blueprint", { folder, blueprint }),
  /** What importing this file would do. Writes nothing. */
  previewBlueprintImport: (folder: string, text: string) => invoke<BlueprintImportPreview>("preview_blueprint_import", { folder, text }),
  /** Add a shared Blueprint to the project. Its commands stay unapproved. Rejects when the name or a label is in use. */
  importBlueprint: (repo: string, text: string, name: string | null, withoutLabels: boolean) =>
    invoke("dispatch", { command: { type: "import_blueprint", repo, text, name, without_labels: withoutLabels } }),
  /** The Project's skills, each with its problems and the phases using it. */
  skills: (folder: string) => invoke<Skill[]>("skills", { folder }),
  /** Create a skill (`previous` null) or edit one (`previous` is the text opened). Rejects with a message that never repeats a secret. */
  saveSkill: (repo: string, name: string, text: string, previous: string | null) =>
    invoke("dispatch", { command: { type: "save_skill", repo, name, text, previous } }),
  /** Delete a skill's folder. Rejects naming the phases that use it unless `evenIfUsed`. */
  deleteSkill: (repo: string, name: string, evenIfUsed: boolean) =>
    invoke("dispatch", { command: { type: "delete_skill", repo, name, even_if_used: evenIfUsed } }),
  /** The Orchestrator's instructions for each Blueprint of the Project. */
  orchestratorInstructions: (folder: string) => invoke<BlueprintInstructions[]>("orchestrator_instructions", { folder }),
  /** Create (`previous` null) or edit a Blueprint's instructions. Rejects with a message that never repeats a secret. They steer the Orchestrator; they cannot widen what it may do. */
  saveOrchestratorInstructions: (repo: string, blueprint: string, text: string, previous: string | null) =>
    invoke("dispatch", { command: { type: "save_orchestrator_instructions", repo, blueprint, text, previous } }),
  /** The skills installed on this machine (user folder, plugins), each saying whether the Project already has one of that name. */
  installedSkills: (folder: string) => invoke<InstalledSkill[]>("installed_skills", { folder }),
  /** Copy an installed skill into the Project with its supporting files. Rejects, writing nothing, when the Project has one of that name or the skill holds a credential (never repeated). */
  copySkill: (repo: string, name: string, source: string | null) =>
    invoke("dispatch", { command: { type: "copy_skill", repo, name, source } }),
  /** Open a skill's folder in the machine's editor or file manager. */
  openSkillFolder: (folder: string, name: string) => invoke<void>("open_skill_folder", { folder, name }),
  checkBlueprintText: (text: string) => invoke<string[]>("check_blueprint_text", { text }),
  /** The blueprint file as it would be with one step added or changed; nothing is written. Rejects with why the board could not run it. */
  stepChange: (folder: string, edit: StepEdit) => invoke<StepChange>("step_change", { folder, edit }),
  /** The file as it would be with a step moved a place or taken out; nothing is written. */
  stepReshape: (folder: string, blueprint: string, step: string, how: StepMove) => invoke<StepChange>("step_reshape", { folder, blueprint, step, how }),
  saveBlueprint: (repo: string, text: string, previous: string | null) =>
    invoke("dispatch", { command: { type: "save_blueprint", repo, text, previous } }),
  saveConfig: (repo: string, text: string, previous: string | null) =>
    invoke("dispatch", { command: { type: "save_config", repo, text, previous } }),
  morningReview: () => invoke<MorningReview>("morning_review"),
  /** The board of one Blueprint (the default when none is given or the name is unknown). */
  kanban: (blueprint?: string) => invoke<Kanban>("kanban", { blueprint: blueprint ?? null }),
  timeline: (card: number) => invoke<TimelineEntry[]>("timeline", { card }),
  moveCard: (card: number, to: Phase) =>
    invoke<EngineEvent[]>("dispatch", { command: { type: "move_card", card, to, by: "founder" } }).then(refusal),
  /** Move a card to a Kanban column, by its position in `kanban().columns`. Throws the plain reason when refused. */
  moveToColumn: (card: number, column: number) =>
    invoke<EngineEvent[]>("dispatch", { command: { type: "move_to_column", card, column, by: "founder" } }).then(refusal),
  specs: () => invoke<SpecProgress[]>("specs"),
  /** Cards that `approveAsWritten` would accept now. */
  asWrittenCandidates: () => invoke<AsWrittenCandidate[]>("as_written_candidates"),
  promoteToTicket: (card: number, criteria: string[]) =>
    invoke("dispatch", { command: { type: "promote_to_ticket", card, criteria } }),
  /** "Do this": the idea goes on from the Inbox with no criteria to write first. */
  orchestratorEnabled: (): Promise<boolean> => orchestrator.status().then((s) => s.enabled),
  takeOn: (card: number) => invoke("dispatch", { command: { type: "take_on", card } }),
  /** Replace a card's text (its issue body on GitHub, when it has one). */
  setBody: (card: number, body: string) => invoke("dispatch", { command: { type: "set_body", card, body } }),
  captureIdea: (title: string) => invoke<EngineEvent[]>("dispatch", { command: { type: "capture_idea", title } }),
  connectRepo: (repo: string) => invoke("dispatch", { command: { type: "connect_repo", repo } }),
  /** Connect any folder as the Project, Git or not. Without Git each card works in its own folder beside it (`<folder>-cards/card-<n>`). */
  /** Resolves to whether the folder is a Git repository. */
  connectFolder: (folder: string) =>
    invoke<EngineEvent[]>("dispatch", { command: { type: "connect_folder", folder } }).then((events) =>
      events.some((e) => e.type === "folder_connected" && e.git === true),
    ),
  /** Read-only look at a local folder: its GitHub remote and whether it has a valid project file. */
  inspectRepo: (folder: string) => invoke<RepoInspection>("inspect_repo", { folder }),
  sync: () => invoke("dispatch", { command: { type: "sync" } }),
  /** You added usage or changed account: end the pause at Claude's usage limit now. */
  endUsagePause: () => invoke("dispatch", { command: { type: "end_usage_pause" } }),
};

export type Engine = typeof tauriEngine;

/** True outside the Tauri shell (a plain browser): the board runs on seeded in-memory demo data. */
export const isDemo = typeof window !== "undefined" && !("__TAURI_INTERNALS__" in window);

const mock = isDemo ? createMock() : null;

/** Every command and read goes through here, so `cardRef` knows the number of each card it has seen. */
export const engine: Engine = new Proxy(mock ? mock.engine : tauriEngine, {
  get(target, key, receiver) {
    const member = Reflect.get(target, key, receiver);
    if (typeof member !== "function") return member;
    return (...args: unknown[]) => {
      const result = (member as (...a: unknown[]) => unknown).apply(target, args);
      return result instanceof Promise ? result.then(learnCards) : learnCards(result);
    };
  },
});

// --- Activity and needs-you notices (additive) ---

/** Timeline kinds added with crash recovery: `{ type: "recovered" }`. `{ type: "autopilot" }` is only in boards saved by the old Autopilot. */
export interface RunningCard {
  card: number;
  title: string;
  phase: Phase;
  started_at: number | null;
  progress: string[];
}
export interface CardActivity {
  card: number;
  title: string;
  phase: Phase;
  cost_usd: number;
  turns: number;
  agent_runs: number;
  proving_runs: number;
  phase_secs: { phase: Phase; secs: number }[];
}
export type StopKind =
  | "plan_approval"
  | "question"
  | "guard"
  | "environment"
  | "readiness"
  | "send_to_review"
  | "merge"
  | "your_task"
  | "failure"
  | "other";
export interface CardStop {
  kind: StopKind;
  phase: Phase;
  started: number;
  waited_secs: number;
  open: boolean;
}
export interface DeliveryFigures {
  delivered: number;
  cost_usd: number;
  cost_per_delivered_usd: number | null;
  avg_secs_to_delivered: number | null;
  stops_since: number | null;
  stops: number;
  stops_per_delivered: number | null;
  kinds: { kind: StopKind; count: number; waited_secs: number }[];
}
export interface Activity {
  running: RunningCard[];
  spend: { today: number; this_week: number; total: number };
  cards: CardActivity[];
  runs_per_day: { day: string; agent_runs: number; proving_runs: number }[];
  check_pass_rate: number | null;
  checks_passed: number;
  checks_run: number;
  avg_inbox_to_shipped_secs: number | null;
}

export interface OrchestratorSettings {
  agent: string;
  /** The model chosen for each agent by id. No entry: that agent's default. */
  models: Record<string, string>;
  /** Null: the agent's own default. */
  effort: Effort | null;
  /** What its own turns may cost per day (UTC), in dollars. Null: no limit. */
  daily_limit_usd: number | null;
}

/** An agent the Orchestrator can run on, as the adapter reports it. */
export interface AgentChoice {
  id: string;
  name: string;
  /** Models the adapter suggests. Any other name may be typed. */
  models: string[];
  /** Effort levels it takes, lowest first. Empty: it has no such setting. */
  efforts: Effort[];
  installed: boolean;
  signed_in: boolean;
}

/** Working, waiting for something to wake it, or stopped. */
export interface OrchestratorStatus {
  state: "working" | "waiting" | "paused" | "stopped";
  /** Why it is stopped or paused, and what to do. */
  reason: string | null;
  /** Whether a wake would start a turn now (a failed turn still allows it). */
  can_wake: boolean;
  /** Its own spend today, apart from the Workers'. */
  spend_today_usd: number;
  spend_total_usd: number;
  daily_limit_usd: number | null;
}

/** What you told the Orchestrator and what it said back. */
export interface OrchestratorMessage {
  id: number;
  at: number;
  from: "founder" | "orchestrator";
  /** A standing instruction, your question about what is stuck, or an answer. */
  kind: "instruction" | "ask" | "reply";
  text: string;
}

/** The Orchestrator's switch and how its last turn went. */
export interface OrchestratorState {
  /** The agent and model chosen in Settings. App-level; no agent can change it. */
  settings: OrchestratorSettings;
  enabled: boolean;
  repo: string | null;
  working: boolean;
  /** Why the last turn failed and what to do. */
  failure: string | null;
  last_turn_at: number | null;
  /** Recorded messages, oldest first. */
  messages: OrchestratorMessage[];
  status: OrchestratorStatus;
}

export const orchestrator = {
  set: (repo: string, enabled: boolean): Promise<OrchestratorState> =>
    mock ? mock.orchestrator.set(repo, enabled) : invoke<OrchestratorState>("set_orchestrator", { repo, enabled }),
  wake: (): Promise<OrchestratorState> => (mock ? mock.orchestrator.wake() : invoke<OrchestratorState>("wake_orchestrator")),
  status: (): Promise<OrchestratorState> => (mock ? mock.orchestrator.status() : invoke<OrchestratorState>("orchestrator_status")),
  agents: (): Promise<AgentChoice[]> => (mock ? mock.orchestrator.agents() : invoke<AgentChoice[]>("orchestrator_agents")),
  /** A standing instruction. It is recorded, wakes the Orchestrator and holds for every later turn. */
  instruct: async (text: string): Promise<OrchestratorState> => {
    if (mock) return mock.orchestrator.instruct(text);
    await invoke("dispatch", { command: { type: "send_instruction", text } });
    return invoke<OrchestratorState>("orchestrator_status");
  },
  /** Ask what is stuck: the board answers at once with each stuck card and its reason. */
  askStuck: async (): Promise<OrchestratorState> => {
    if (mock) return mock.orchestrator.askStuck();
    await invoke("dispatch", { command: { type: "ask_what_is_stuck" } });
    return invoke<OrchestratorState>("orchestrator_status");
  },
  /** Applies from the Orchestrator's next wake. */
  setAgent: async (agent: string): Promise<OrchestratorState> => {
    if (mock) return mock.orchestrator.setAgent(agent);
    await invoke("dispatch", { command: { type: "set_orchestrator_agent", agent } });
    return invoke<OrchestratorState>("orchestrator_status");
  },
  /** Dollars per day for its own turns; null removes the limit. Reaching it stops it until tomorrow. */
  setLimit: async (usd: number | null): Promise<OrchestratorState> => {
    if (mock) return mock.orchestrator.setLimit(usd);
    const cents = usd === null ? null : Math.round(usd * 100);
    await invoke("dispatch", { command: { type: "set_orchestrator_limit", cents } });
    return invoke<OrchestratorState>("orchestrator_status");
  },
  /** Null means the agent's own default. */
  setEffort: async (effort: Effort | null): Promise<OrchestratorState> => {
    if (mock) return mock.orchestrator.setEffort(effort);
    await invoke("dispatch", { command: { type: "set_orchestrator_effort", effort } });
    return invoke<OrchestratorState>("orchestrator_status");
  },
  /** An empty model means the agent's own default. */
  setModel: async (agent: string, model: string): Promise<OrchestratorState> => {
    if (mock) return mock.orchestrator.setModel(agent, model);
    await invoke("dispatch", { command: { type: "set_orchestrator_model", agent, model } });
    return invoke<OrchestratorState>("orchestrator_status");
  },
};

export const activity = (): Promise<Activity> => (mock ? mock.activity() : invoke<Activity>("activity"));
export const deliveryFigures = (days: number | null): Promise<DeliveryFigures> =>
  mock ? mock.deliveryFigures(days) : invoke<DeliveryFigures>("delivery_figures", { days });

/** A card newly needs the founder: from the engine's `needs_you` run-event (or the demo's simulation). */
export interface NeedsYou {
  card: number;
  reason: string;
}

/**
 * Subscribe to everything background work reports (`run-event`): runs, Proving, moves, sync. The
 * demo backend has no such stream; its changes arrive through the board's poll.
 */
export function onRunEvent(cb: () => void): () => void {
  if (mock) return () => undefined;
  const pending = listen("run-event", () => cb());
  return () => void pending.then((off) => off());
}

/** What the setup is doing: a line of progress, or a change worth reading `setupView` again for. */
export type SetupNews = { type: "progress"; text: string } | { type: "changed" };

/** Subscribe to the setup being drafted. Returns an unsubscribe. */
export function onSetup(cb: (news: SetupNews) => void): () => void {
  if (mock) return mock.onSetup(cb);
  const pending = listen<{ type: string; text?: string }>("run-event", (e) => {
    if (e.payload.type === "setup_progress") cb({ type: "progress", text: e.payload.text ?? "" });
    else if (e.payload.type.startsWith("setup_")) cb({ type: "changed" });
  });
  return () => void pending.then((off) => off());
}

/** Subscribe to `needs_you` events (the Tauri `run-event` stream, filtered). Returns an unsubscribe. */
export function onNeedsYou(cb: (notice: NeedsYou) => void): () => void {
  if (mock) return mock.onNeedsYou(cb);
  const pending = listen<{ type: string; card?: number; reason?: string }>("run-event", (e) => {
    if (e.payload.type === "needs_you" && typeof e.payload.card === "number") {
      cb({ card: e.payload.card, reason: e.payload.reason ?? "It needs a decision from you." });
    }
  });
  return () => void pending.then((off) => off());
}

// --- Sign in with GitHub (OAuth Device Flow) ---

/** How the board is signed in to GitHub. OAuth wins over the gh CLI login. */
export type AuthVia = "oauth" | "gh_cli" | "signed_out";

export interface GithubAuthStatus {
  via: AuthVia;
  login: string | null;
  /** Whether an OAuth App client id is known (env var, `.env` or the saved setting). */
  client_id_set: boolean;
  /** One plain line, such as "Signed in as @octocat via OAuth". */
  summary: string;
}

/** The one-time code to type on GitHub. The secret half never reaches the UI. */
export interface LoginStart {
  user_code: string;
  verification_uri: string;
  /** Seconds between polls. */
  interval: number;
  expires_in: number;
}

export type LoginPoll =
  | { status: "pending"; interval: number }
  | { status: "slow_down"; interval: number }
  | { status: "signed_in"; login: string }
  | { status: "denied"; message: string }
  | { status: "expired"; message: string };

/** The README section that explains registering the OAuth App. */
export const OAUTH_SETUP_URL = "https://github.com/samjoshuva/factory-board#sign-in-with-github";

export const githubAuth = {
  status: (): Promise<GithubAuthStatus> => (mock ? mock.githubAuth.status() : invoke<GithubAuthStatus>("github_auth_status")),
  start: (): Promise<LoginStart> => (mock ? mock.githubAuth.start() : invoke<LoginStart>("github_login_start")),
  poll: (): Promise<LoginPoll> => (mock ? mock.githubAuth.poll() : invoke<LoginPoll>("github_login_poll")),
  cancel: (): Promise<void> => (mock ? mock.githubAuth.cancel() : invoke<void>("github_login_cancel")),
  /** Remove the OAuth token. The gh login, if any, stays. */
  signOut: (): Promise<GithubAuthStatus> => (mock ? mock.githubAuth.signOut() : invoke<GithubAuthStatus>("github_sign_out")),
  setClientId: (clientId: string): Promise<void> =>
    mock ? mock.githubAuth.setClientId(clientId) : invoke<void>("set_github_client_id", { clientId }),
  /** Open one of GitHub's pages in the founder's browser (the shell allows only a few). */
  openInBrowser: (url: string): Promise<void> => (mock ? mock.githubAuth.openInBrowser(url) : invoke<void>("open_in_browser", { url })),
};

// --- Factories and the new-factory flow ---

/** The steps of the new-factory flow, in order. The rail shows them. */
export type DraftStep = "start" | "home" | "factory" | "blueprint" | "source" | "review";
export const DRAFT_STEPS: readonly DraftStep[] = ["start", "home", "factory", "blueprint", "source", "review"];

export interface DraftCodebase {
  name: string;
  folder: string;
  /** `owner/name` on GitHub, when the Codebase is a copy of a repo. */
  repo?: string | null;
  /** One sentence on what it owns. */
  owns: string;
}

/**
 * Where the Factory's files live. Each runs from a folder on this machine; a repo is where
 * Create publishes them (a new repo with a first commit, or a pull request on an existing one).
 */
export type DraftHome =
  | { type: "local"; folder: string }
  | { type: "existing_repo"; repo: string; folder: string }
  /** `name` is the new repo's name; empty means named after the Factory. */
  | { type: "new_repo"; folder: string; private: boolean; name: string };

/** One file Create writes. `folder` is where it goes: the home, or a Codebase. `before` is what it holds now; null when new. */
export interface DraftFile {
  folder: string;
  path: string;
  text: string;
  before: string | null;
}

/** The Blueprint said in words, as the Factory draft holds it: the agent's account, never what the files do. */
export interface DraftSetup {
  number: number;
  state: "drafting" | "ready" | "failed";
  /** What you wrote that the files answer: how you work, then each change asked for. */
  words: string[];
  /** What you wrote last, until a draft answers it. */
  asked: string | null;
  failure: string | null;
  summary: string;
  cost_usd: number;
}

/** The GitHub repos the Source reads issues from: each Codebase's (by name) and an optional repo that holds only issues. */
export interface DraftGithub {
  codebase_repos: Record<string, string>;
  issues_repo: string | null;
}
/** How a draft was started. A link names a home that already holds `.factory/`. */
export type DraftStart = { type: "scratch" } | { type: "link"; folder: string } | { type: "bundle"; text: string } | { type: "folder"; folder: string };

export interface FactoryDraft {
  start: DraftStart;
  step: DraftStep;
  home: DraftHome | null;
  name: string;
  description: string;
  codebases: DraftCodebase[];
  template: string | null;
  source: SourceChoice | null;
  github: DraftGithub;
  /** The Bundle imported at Start, as text. Its Blueprint stands in for a Template. */
  bundle?: string | null;
  reviewed: DraftFile[] | null;
  /** The Codebases whose sentence an agent is drafting now. */
  drafting_owns: string[];
  /** A linked home's Codebases are the folders its file lists; false until each has a folder on this machine. */
  codebases_confirmed: boolean;
  /** A linked home already holds its Blueprints file, so no Template is needed. */
  blueprint_in_home: boolean;
}

/** The Factory section of a Bundle. Folders are not shared: they belong to one machine. */
export interface BundleFactory {
  name: string;
  description: string;
  source?: SourceChoice | null;
  codebase: { name: string; repo?: string | null; owns: string }[];
}

/** A Bundle as you read it before it is added: the Factory it carries (none for a Blueprint only), and every phase, command, skill and instruction. */
export interface BundleImportView {
  factory: BundleFactory | null;
  blueprint: BlueprintImportPreview;
}

/** The new Factory as you read it: the files and commands are read by the board from the drafted files. */
export interface DraftView {
  draft: FactoryDraft;
  /** The Blueprint said in words, when it was; the drafted files are in `files`. */
  setup: DraftSetup | null;
  /** The steps whose answers are in. */
  done: DraftStep[];
  files: DraftFile[];
  way: WayOfWorking | null;
  notes: string[];
  /** Why Create cannot be used yet. */
  problems: string[];
  /** The files were read in review and nothing changed since. */
  reviewed: boolean;
  /** For a new-repo home: the name the repo will be made with (the Factory's name, as a repo name). */
  new_repo_name: string | null;
  /** For a GitHub home: what Create will do there, in a sentence. */
  home_effect: string | null;
  /** Codebase folders of a linked home that are not on this machine yet. */
  absent_folders: string[];
  /** The imported Bundle in full; null when there is not one. */
  import?: BundleImportView | null;
}

export type FactoryCommand =
  | { type: "start_draft"; start: DraftStart }
  | { type: "go_to_step"; step: DraftStep }
  | { type: "set_draft_home"; home: DraftHome }
  | { type: "set_draft_factory"; name: string; description: string }
  | { type: "set_draft_codebases"; codebases: DraftCodebase[] }
  | { type: "choose_draft_template"; template: string }
  | { type: "draft_factory_setup"; words: string }
  | { type: "choose_draft_source"; source: SourceChoice }
  | { type: "draft_owns"; names: string[] }
  | { type: "set_draft_github_repos"; codebase_repos: Record<string, string>; issues_repo: string | null }
  /** The token is checked now and kept in memory until Create; it is never saved with the draft. */
  | { type: "connect_draft_dpaperwork"; address: string; token: ""; project_id: string; project_name: string }
  | { type: "review_draft" }
  | { type: "create_factory" }
  | { type: "discard_draft" };

export interface FactorySummary {
  id: string;
  name: string;
  description: string;
  codebases: { name: string; folder: string; git: boolean; owns: string }[];
  home?: string | null;
  /** The GitHub repo the files were published to, when the home is one. */
  home_repo?: { repo: string; pull_request?: string | null; problem?: string | null } | null;
}

export type FactoryEvent =
  | { type: "home_published"; repo: string; pull_request: string | null }
  | { type: "home_publish_failed"; reason: string }
  | { type: "draft_changed"; step: DraftStep } | { type: "draft_discarded" } | { type: "factory_created"; id: string }
  | { type: "owns_drafted"; drafted: string[]; failed: [string, string][] }
  | { type: string };

export const factories = {
  /** Nothing is set up yet: the app opens the new-factory flow. */
  firstVisit: (): Promise<boolean> => (mock ? mock.factories.firstVisit() : invoke<boolean>("factory_first_visit")),
  /** The Factory being made, read from its drafted files, or null. */
  draft: (): Promise<DraftView | null> => (mock ? mock.factories.draft() : invoke<DraftView | null>("factory_draft")),
  /** One step of the flow. Nothing is written until `create_factory`. */
  dispatch: (command: FactoryCommand): Promise<FactoryEvent[]> => (mock ? mock.factories.dispatch(command) : invoke<FactoryEvent[]>("factory_dispatch", { command })),
  /** Have an agent read the named Codebases (every one without a sentence when none) and draft what each owns. Runs as a job. */
  draftOwns: (names: string[]): Promise<FactoryEvent[]> =>
    mock ? mock.factories.dispatch({ type: "draft_owns", names }) : invoke<FactoryEvent[]>("factory_draft_owns", { names }),
  /** Say how you work, or what is wrong with the draft: an agent reads every Codebase and drafts the Blueprint. Runs in the background; `onSetup` says how it goes. */
  draftSetup: (words: string): Promise<void> => (mock ? mock.factories.draftSetup(words) : invoke<void>("factory_draft_setup", { words })),
  /** Stop the agent that is drafting. False when none is. */
  stopSetup: (): Promise<boolean> => (mock ? mock.factories.stopSetup() : invoke<boolean>("stop_setup")),
  list: (): Promise<[FactorySummary[], string]> => (mock ? mock.factories.list() : invoke<[FactorySummary[], string]>("factories_list")),
  /** What adding this Bundle would do. Writes nothing. */
  previewBundle: (text: string): Promise<BundleImportView> => (mock ? mock.factories.previewBundle(text) : invoke<BundleImportView>("factory_preview_bundle", { text })),
  /** The open Factory as one Bundle file's text. */
  exportFactory: (): Promise<string> => (mock ? mock.factories.exportFactory() : invoke<string>("factory_export")),
  /** Open another Factory: its board replaces this one's. Refused while work is running. */
  open: (id: string): Promise<void> => (mock ? mock.factories.open(id) : invoke<void>("factory_open", { id })),
  /** Take a Factory off the app. Its folders, repos and the work it read are untouched. Rejects while work runs, or for the only Factory. */
  remove: (id: string): Promise<void> => (mock ? mock.factories.remove(id) : invoke<void>("factory_remove", { id })),
};

// --- GitHub sync status and import filter (additive) ---

/** The number people see, by card id, for places that hold only the id. */
const cardNumbers = new Map<number, string>();

function learnCards<T>(value: T): T {
  if (Array.isArray(value)) value.forEach(learnCards);
  else if (value && typeof value === "object") {
    const card = value as { id?: unknown; origin?: { label?: string } };
    if (typeof card.id === "number" && card.origin?.label) cardNumbers.set(card.id, card.origin.label);
    Object.values(value).forEach(learnCards);
  }
  return value;
}

/** `#12` for an issue, `ACME-12` for a Task, `L-3` for a card made on the board, `new` before it has an id. */
export function cardRef(id: number): string {
  if (id < 0) return "new";
  return cardNumbers.get(id) ?? `#${id}`;
}

export type SyncResult = "unchanged" | { imported: number } | { error: string };

export interface SyncStatus {
  /** GitHub refused the sign-in on the last pull. */
  needs_sign_in: boolean;
  last_attempt_at: number | null;
  last_success_at: number | null;
  last_result: SyncResult | null;
  issues_seen: number;
  imported_total: number;
  /** Cards already on the board that the last pull changed. */
  updated?: number;
  pending_writes: number;
  /** Matching Tasks another program is already doing. */
  skipped_automated?: number;
}

export type ImportMode = "inbox" | "all_open" | "assigned" | { labels: string[] };

export interface ImportFilter {
  mode: ImportMode;
  include_closed: boolean;
}

export interface SyncSnapshot {
  status: SyncStatus;
  /** A pass is running right now. */
  syncing: boolean;
  /** The connected repo as owner/name, or null (Not connected). */
  repo: string | null;
  filter: ImportFilter;
  source: SourceChoice;
  status_writes: boolean;
  results: boolean;
  knowledge: SourceKnowledge;
}

export interface RepoLabel {
  name: string;
  count: number;
}

/** The board's own browser for screenshots (Chrome for Testing, downloaded once into the app data folder). */
export interface BrowserInfo {
  installed: boolean;
  version: string | null;
  path: string | null;
  installing: boolean;
  /** Why the last download failed, if it did. */
  error: string | null;
}

export const browser = {
  status: (): Promise<BrowserInfo> => (mock ? mock.browser.status() : invoke<BrowserInfo>("browser_status")),
  /** Start the one-time download in the background; `onBrowserStatus` hears when it ends. */
  install: (): Promise<BrowserInfo> => (mock ? mock.browser.install() : invoke<BrowserInfo>("install_browser")),
};

/** The app's own version: what is running, what is out, and where an install has got to. The shell decides; this only shows. */
export interface UpdateView {
  current: string;
  /** Unix seconds of the last check that got an answer, or null before the first. */
  last_checked: number | null;
  phase: "idle" | "checking" | "downloading" | "waiting" | "restarting";
  /** A newer release. `declined` is true when the person said "not now" to this version. */
  available: { version: string; notes: string | null; declined: boolean } | null;
  /** A plain sentence (what happened, that nothing changed, the fix) when the last check or install failed. */
  error: string | null;
  /** A build, a Proving run or an Orchestrator turn is running now, so an install waits for it. */
  working: boolean;
}

export const updates = {
  status: (): Promise<UpdateView> => (mock ? mock.updates.status() : invoke<UpdateView>("update_status")),
  /** Ask the public release now. Resolves with how it went. */
  check: (): Promise<UpdateView> => (mock ? mock.updates.check() : invoke<UpdateView>("check_for_update")),
  /** Download, check the signature and restart (after the current work finishes, if any). */
  install: (): Promise<UpdateView> => (mock ? mock.updates.install() : invoke<UpdateView>("install_update")),
  /** "Not now" for this version; a newer one is offered again. */
  decline: (version: string): Promise<UpdateView> => (mock ? mock.updates.decline(version) : invoke<UpdateView>("decline_update", { version })),
};

/** Subscribe to `update-status` pushes. Returns an unsubscribe. */
export function onUpdateStatus(cb: (s: UpdateView) => void): () => void {
  if (mock) return mock.updates.onStatus(cb);
  const pending = listen<UpdateView>("update-status", (e) => cb(e.payload));
  return () => void pending.then((off) => off());
}

/** Whether one thing the Project needs works. */
export type ReadyState = "ready" | "not_ready" | "not_set_up" | "not_tried";

/** One thing the Project needs, tried or not, with what ran, what it printed and the fix. */
export interface ReadinessItem {
  name: string;
  state: ReadyState;
  ran: string | null;
  output: string | null;
  fix: string | null;
  waits_for: string | null;
  note: string | null;
}

/** The last try of the Project. `trusted` is false once the project file changed, or a day passed and the base branch moved. */
export interface ReadinessView {
  items: ReadinessItem[];
  base_commit: string | null;
  made_at: number;
  ready: boolean;
  trusted: boolean;
}

/** A try that is running: when it began, and the item it is at. */
export interface TryingView {
  started_at: number;
  item: string | null;
  item_since: number | null;
}

/** A Card held for the Project, and what it waits for. */
export interface WaitingCard {
  card: number;
  waits: string[];
}

/** Everything the page and the board show about trying the Project. `now` is the board's clock in seconds. */
export interface ProjectReadiness {
  view: ReadinessView | null;
  trying: TryingView | null;
  waiting: WaitingCard[];
  now: number;
}

/** Trying the Project: whether it can build and prove a Card today. */
export const readiness = {
  read: (repo: string): Promise<ProjectReadiness> => (mock ? mock.readiness.read(repo) : invoke<ProjectReadiness>("project_readiness", { repo })),
  /** Start a try in the background. Does nothing while one runs. */
  tryNow: (repo: string): Promise<void> => (mock ? mock.readiness.tryNow(repo) : invoke<void>("try_project", { repo })),
  /** Stop after the item it is at. */
  stop: (): Promise<boolean> => (mock ? mock.readiness.stop() : invoke<boolean>("stop_try")),
  /** Ask for a fix: a Setup draft is made from what failed, to read before anything is written. Empty means every item that is not ready. */
  askForFix: (repo: string, items: string[]): Promise<void> => (mock ? mock.readiness.askForFix(repo, items) : invoke<void>("ask_for_fix", { repo, items })),
  /** Make a Ticket whose criterion is that the Check passes. */
  makeTicket: (repo: string, item: string): Promise<void> => (mock ? mock.readiness.makeTicket(repo, item) : invoke<void>("make_repair_ticket", { repo, item })),
  /** Start a held Card though the Project is not ready. A note is needed and stays on the timeline. */
  startAnyway: (card: number, note: string): Promise<void> => (mock ? mock.readiness.startAnyway(card, note) : invoke<void>("start_anyway", { card, note })),
};

/** Subscribe to `browser-status` pushes (the download ended). Returns an unsubscribe. */
export function onBrowserStatus(cb: (s: BrowserInfo) => void): () => void {
  if (mock) return mock.browser.onStatus(cb);
  const pending = listen<BrowserInfo>("browser-status", (e) => cb(e.payload));
  return () => void pending.then((off) => off());
}

export type FeedbackKind = "bug" | "idea" | "other";
/** The issue that would be filed on Factory's own repo. */
export interface FeedbackIssue {
  repo: string;
  title: string;
  body: string;
}

/** Feedback about Factory, filed as an issue on its public repo as the person's own GitHub sign-in. */
export const feedback = {
  /** What would be filed. Sends nothing. Rejects with plain words when the text is too short or long. */
  preview: (kind: FeedbackKind, message: string): Promise<FeedbackIssue> =>
    mock ? mock.feedback.preview(kind, message) : invoke<FeedbackIssue>("feedback_preview", { kind, message }),
  /** File it. Resolves with the issue's address. */
  send: (kind: FeedbackKind, message: string): Promise<string> => (mock ? mock.feedback.send(kind, message) : invoke<string>("feedback_send", { kind, message })),
};

/** Where the Project's work comes from. */
export const source = {
  /** Sign in with dpaperwork: ask the host for a code and open its page, then poll until it is decided. The token is kept in the keychain and never reaches the page. */
  signIn: {
    start: (host: string): Promise<SignInStart> => (mock ? mock.source.signIn.start(host) : invoke<SignInStart>("dpaperwork_sign_in_start", { host })),
    poll: (): Promise<SignInState> => (mock ? mock.source.signIn.poll() : invoke<SignInState>("dpaperwork_sign_in_poll")),
    cancel: (): Promise<void> => (mock ? mock.source.signIn.cancel() : invoke<void>("dpaperwork_sign_in_cancel")),
  },
  /** The Projects the signed-in account opens at this address. */
  projects: (address: string): Promise<SourceAccount> => (mock ? mock.source.projects(address) : invoke<SourceAccount>("source_projects", { address })),
  /** New cards' Tasks are made in the first of `projects`; all of them are read. */
  connect: (address: string, projects: SourceProjectRef[]): Promise<unknown> =>
    mock
      ? mock.source.connect(address, projects)
      : invoke("dispatch", {
          command: { type: "connect_tasks", address, token: "", project_id: projects[0].id, project_name: projects[0].name, more: projects.slice(1) },
        }),
  /** Give agents what the Source knows about the work, then read it at once. */
  setContext: async (on: boolean): Promise<unknown> => {
    if (mock) return mock.source.setContext(on);
    await invoke("dispatch", { command: { type: "set_source_context", on } });
    return invoke("exchange_now");
  },
  /** Propose a rule learnt on a card; a person accepts it in the Source before it guides anyone. */
  suggestRule: async (card: number, statement: string): Promise<unknown> => {
    if (mock) return mock.source.suggestRule(card, statement);
    await invoke("dispatch", { command: { type: "suggest_rule", card, statement } });
    return invoke("exchange_now");
  },
  setSkill: async (id: string, on: boolean): Promise<unknown> => {
    if (mock) return mock.source.setSkill(id, on);
    await invoke("dispatch", { command: { type: "set_source_skill", id, on } });
    return invoke("refresh_sync_status");
  },
  choose: (choice: SourceChoice): Promise<unknown> =>
    mock ? mock.source.choose(choice) : invoke("dispatch", { command: { type: "set_source", source: choice } }),
  writes: (status: boolean, results: boolean): Promise<unknown> =>
    mock ? mock.source.writes(status, results) : invoke("dispatch", { command: { type: "set_source_writes", status, results } }),
  /** Push the new choice to everything that shows sync. */
  refresh: (): Promise<SyncSnapshot> => (mock ? mock.sync.status() : invoke<SyncSnapshot>("refresh_sync_status")),
  answerLapse: (card: number, choice: LapseChoice): Promise<unknown> =>
    mock ? mock.source.answerLapse(card, choice) : invoke("dispatch", { command: { type: "answer_lapse", card, choice } }),
  captureAsNew: (title: string): Promise<unknown> =>
    mock ? mock.source.captureAsNew(title) : invoke("dispatch", { command: { type: "capture_as_new", title } }),
};

/** One start and one review for a parent and its children. */
export const specRuns = {
  start: (card: number, repo: string): Promise<unknown> =>
    mock ? mock.specRuns.start(card) : invoke("dispatch", { command: { type: "start_spec", card, repo } }),
  /** Pause or resume a running Spec, or one of its Tickets: work already running carries on, nothing new starts. */
  pause: (card: number, paused: boolean): Promise<unknown> =>
    mock ? mock.specRuns.pause(card, paused) : invoke("dispatch", { command: { type: "pause_spec", card, paused } }),
  leaveOut: (card: number, out: boolean): Promise<unknown> =>
    mock ? mock.specRuns.leaveOut(card, out) : invoke("dispatch", { command: { type: "leave_out", card, out } }),
  sendBack: (card: number, children: number[], note: string): Promise<unknown> =>
    mock ? mock.specRuns.sendBack(card, children) : invoke("dispatch", { command: { type: "send_spec_back", card, children, note } }),
  /** The Tickets that would wait if this one were left out. */
  waitsOn: (card: number): Promise<number[]> => (mock ? mock.specRuns.waitsOn(card) : invoke<number[]>("waits_on", { card })),
};

export const repoSync = {
  status: (): Promise<SyncSnapshot> => (mock ? mock.sync.status() : invoke<SyncSnapshot>("sync_status")),
  /** One pull now. Resolves with how it went; a failure is in `status.last_result`, not a rejection. */
  now: (): Promise<SyncSnapshot> => (mock ? mock.sync.now() : invoke<SyncSnapshot>("sync_now")),
  /** The repo's labels with open issue counts, from the last pull (empty before the first). */
  labels: (): Promise<RepoLabel[]> => (mock ? mock.sync.labels() : invoke<RepoLabel[]>("repo_labels")),
  /** How many new cards a filter would import, or null before the first pull. */
  preview: (filter: ImportFilter): Promise<number | null> =>
    mock ? mock.sync.preview(filter) : invoke<number | null>("import_preview", { filter }),
  /** Save the filter. The next pull starts from scratch; call `now` after it. */
  setFilter: (filter: ImportFilter): Promise<unknown> =>
    mock ? mock.sync.setFilter(filter) : invoke("dispatch", { command: { type: "set_import_filter", filter } }),
};

/** Subscribe to `sync-status` pushes (after every background or manual pass). Returns an unsubscribe. */
export function onSyncStatus(cb: (s: SyncSnapshot) => void): () => void {
  if (mock) return mock.sync.onStatus(cb);
  const pending = listen<SyncSnapshot>("sync-status", (e) => cb(e.payload));
  return () => void pending.then((off) => off());
}
// --- Choosing a repo ---

/** A GitHub repo the founder can see. `connectable` is false when the board cannot work in it. */
export interface RepoChoice {
  /** `owner/name`. */
  full_name: string;
  description: string | null;
  private: boolean;
  default_branch: string;
  /** ISO 8601. */
  updated_at: string;
  permission: "admin" | "push" | "pull";
  archived: boolean;
  connectable: boolean;
  /** Plain words, set when `connectable` is false. */
  reason: string | null;
}

/** A copy of a repo already on this computer. */
export interface LocalClone {
  path: string;
  /** The branch checked out; null for a detached HEAD. */
  branch: string | null;
}

export interface CloneProgress {
  full_name: string;
  stage: string;
  percent: number | null;
}

/** A folder in the demo's pretend file system, for the simulated folder picker. */
export interface DemoFolder {
  path: string;
  /** `owner/name` of its GitHub origin, or null when it has none. */
  github: string | null;
}

export const repos = {
  /** The repos the founder can see, most recently pushed first. Read-only. Rejects when signed out or GitHub refuses. */
  list: (query?: string): Promise<RepoChoice[]> =>
    mock ? mock.repos.list(query) : invoke<RepoChoice[]>("list_repos", { query: query ?? null }),
  /** Copies of the repo already on this computer (a bounded, read-only look at the usual folders). */
  findLocalClones: (fullName: string): Promise<LocalClone[]> =>
    mock ? mock.repos.findLocalClones(fullName) : invoke<LocalClone[]>("find_local_clones", { fullName }),
  /** The native folder picker. Null when cancelled. In a plain browser the dialog shows its own list instead. */
  chooseFolder: (start?: string): Promise<string | null> =>
    mock ? Promise.reject(new Error("The demo uses its own folder list.")) : invoke<string | null>("choose_folder", { start: start ?? null }),
  /** Where Clone puts repos unless another folder is chosen. */
  defaultCloneParent: (): Promise<string> => (mock ? mock.repos.defaultCloneParent() : invoke<string>("default_clone_parent")),
  /** Clone into `<destParent>/<name>`. Resolves with the new folder. Progress arrives through `onCloneProgress`. */
  clone: (fullName: string, destParent: string): Promise<string> =>
    mock ? mock.repos.clone(fullName, destParent) : invoke<string>("clone_repo", { fullName, destParent }),
  cancelClone: (): Promise<boolean> => (mock ? mock.repos.cancelClone() : invoke<boolean>("cancel_clone")),
  onCloneProgress: (cb: (p: CloneProgress) => void): (() => void) => {
    if (mock) return mock.repos.onProgress(cb);
    const pending = listen<CloneProgress>("clone-progress", (e) => cb(e.payload));
    return () => void pending.then((off) => off());
  },
  /** Demo only: the pretend folders the simulated picker offers. */
  demoFolders: (): DemoFolder[] => (mock ? mock.repos.demoFolders() : []),
};
