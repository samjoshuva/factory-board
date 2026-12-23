/** The demo's stand-in for the engine's project.toml form: single-line values only. */
import type { ConfigChange, ConfigCheck, ConfigOutline, ConfigValues } from "@/lib/engine";

const HEADER = /^\s*\[\[?\s*([^\]]+?)\s*\]\]?\s*$/;
const PAIR = /^\s*([A-Za-z0-9_.-]+)\s*=\s*(.*?)\s*$/;

function read(raw: string): unknown {
  const v = raw.replace(/\s+#[^"\]]*$/, "");
  try {
    return JSON.parse(v.replace(/,\s*\]$/, "]"));
  } catch {
    return undefined;
  }
}

export function configOutline(text: string): ConfigOutline {
  const values: ConfigValues = {
    repo: { base_branch: "", merge_method: {} },
    agent: { model: null, effort: null, api_key_switch: false, allowed_env: [] },
    worktree: { setup: [], teardown: [] },
    services: [],
    checks: [],
    proof: { screenshot: [], performance: null, behaviour: null },
    gates: { migration_paths: [], migration_commands: [], auth_paths: [], outward_allow: [] },
    limits: { concurrency: 1, retries: 2, command_minutes: 30, cost_usd_per_card: null, max_turns_per_card: 200 },
    instructions: { files: [] },
    autopilot: { build_ready_issues: false, open_pull_request: false, merge_when_proved: false },
    review: { e2e: null },
    sandbox: { agent: null },
  };
  const set: string[] = [];
  const bag = values as unknown as Record<string, Record<string, unknown>>;
  let section = "";
  let broken = false;
  for (const line of text.split("\n")) {
    const header = HEADER.exec(line);
    if (header) {
      section = header[1];
      if (section === "checks") values.checks.push({ name: "", command: "" });
      if (section === "services") values.services.push({ name: "", ready: "", start: "" });
      if (section === "proof.screenshot") values.proof.screenshot.push({});
      continue;
    }
    if (!line.trim() || line.trim().startsWith("#")) continue;
    const pair = PAIR.exec(line);
    const value = pair && read(pair[2]);
    if (!pair || value === undefined) {
      broken = true;
      continue;
    }
    const key = pair[1];
    if (section === "checks") (values.checks[values.checks.length - 1] as unknown as Record<string, unknown>)[key] = value;
    else if (section === "repo.merge_method") (values.repo.merge_method as Record<string, unknown>)[key] = value;
    else if (bag[section]) bag[section][key] = value;
    set.push(`${section}.${key}`);
  }
  const problems: ConfigOutline["problems"] = [];
  if (broken) problems.push({ section: null, message: "a line cannot be read. Fix: write it as key = value." });
  if (!values.repo.base_branch) problems.push({ section: "repo", message: 'base_branch is empty. Fix: set it to the branch pull requests merge into, for example "main".' });
  if (values.limits.concurrency < 1) problems.push({ section: "limits", message: "concurrency must be at least 1. Fix: set it to 1 or more, or remove the line to use 1." });
  if (values.checks.some((c) => !c.name.trim() || !c.command.trim())) problems.push({ section: "checks", message: "a check needs both a name and a command. Fix: fill in both." });
  return { values: broken ? null : values, set, problems };
}

/** Replace the block under `[name]` (up to the next header) using `change`. */
function inSection(lines: string[], name: string, change: (body: string[]) => string[]): string[] {
  let start = lines.findIndex((l) => HEADER.exec(l)?.[1] === name);
  if (start < 0) lines = [...lines, "", `[${name}]`], (start = lines.length - 1);
  let end = lines.findIndex((l, i) => i > start && HEADER.test(l));
  if (end < 0) end = lines.length;
  return [...lines.slice(0, start + 1), ...change(lines.slice(start + 1, end)), ...lines.slice(end)];
}

function setLine(body: string[], key: string, value: string | null): string[] {
  const at = body.findIndex((l) => PAIR.exec(l)?.[1] === key);
  if (value === null) return body.filter((_, i) => i !== at);
  const line = `${key} = ${value}`;
  if (at >= 0) return body.map((l, i) => (i === at ? line : l));
  let end = body.length;
  while (end > 0 && !body[end - 1].trim()) end--;
  return [...body.slice(0, end), line, ...body.slice(end)];
}

export function configEdit(text: string, { section, key, value }: ConfigChange): string {
  let lines = text.replace(/\n+$/, "").split("\n");
  if (section === "checks") {
    let inCheck = false;
    lines = lines.filter((l) => {
      const header = HEADER.exec(l);
      if (header) inCheck = header[1] === "checks";
      return !inCheck;
    });
    const blocks = ((value ?? []) as ConfigCheck[]).flatMap((c) => ["", "[[checks]]", `name = ${JSON.stringify(c.name)}`, `command = ${JSON.stringify(c.command)}`]);
    lines = [...lines, ...blocks];
  } else if (key === "merge_method") {
    lines = inSection(lines, "repo.merge_method", (body) => Object.entries(value as Record<string, string>).reduce((b, [k, v]) => setLine(b, k, JSON.stringify(v)), body));
  } else {
    lines = inSection(lines, section, (body) => setLine(body, key, value === null ? null : JSON.stringify(value)));
  }
  return `${lines.join("\n").replace(/\n{3,}/g, "\n\n")}\n`;
}
