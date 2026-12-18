import type { CloneProgress, DemoFolder, LocalClone, RepoChoice } from "../engine";

const delay = <T>(value: T, ms = 90): Promise<T> => new Promise((resolve) => setTimeout(() => resolve(value), ms));
const daysAgo = (d: number) => new Date(Date.now() - d * 86400_000).toISOString();

const NOT_SIGNED_IN =
  "Not signed in to GitHub. Use Sign in with GitHub in the connect dialog, or run `gh auth login` in a terminal, then connect again.";
const READ_ONLY =
  "You only have read access to this repo. The board pushes branches and opens pull requests as you, so it needs write access.";

const ARCHIVED = "This repo is archived on GitHub, so nothing can be pushed to it.";

const repo = (
  full_name: string,
  description: string | null,
  days: number,
  extra: Partial<RepoChoice> = {},
): RepoChoice => ({
  full_name,
  description,
  private: false,
  default_branch: "main",
  updated_at: daysAgo(days),
  permission: "admin",
  archived: false,
  connectable: true,
  reason: null,
  ...extra,
});

/** The demo account's repos. One is read-only, to show the "no push access" row. */
const REPOS: RepoChoice[] = [
  repo("samjoshuva/factory-board", "A desktop board that turns ideas into reviewed pull requests", 0.1, { private: true }),
  repo("samjoshuva/dpaperwork", "Back office for a one-person agency: clients, deals, projects", 1),
  repo("acme/billing-api", "Invoices, payments and the nightly reconciliation job", 2, { permission: "push" }),
  repo("acme/handbook", "How the team works", 5, { permission: "pull", connectable: false, reason: READ_ONLY }),
  repo("samjoshuva/recipes", null, 9),
  repo("acme/legacy-api", "The API before the rewrite", 200, { archived: true, connectable: false, reason: ARCHIVED }),
  repo("acme/marketing-site", "The public website", 14, { permission: "push" }),
  repo("samjoshuva/dotfiles", "Shell and editor settings", 40),
  repo("open-source/tiny-parser", "A small, fast parser for config files", 120, { permission: "push", private: false }),
];

/** The demo's pretend file system, for the simulated folder picker. */
const FOLDERS: DemoFolder[] = [
  { path: "/Users/demo/dev/factory-board", github: "samjoshuva/factory-board" },
  { path: "/Users/demo/dev/factory-board-fork", github: "someone-else/factory-board" },
  { path: "/Users/demo/dev/billing-api", github: "acme/billing-api" },
  { path: "/Users/demo/Documents/Work/marketing-site", github: "acme/marketing-site" },
  { path: "/Users/demo/Desktop/notes", github: null },
  { path: "/Users/demo/Downloads", github: null },
];

const CLONES: Record<string, LocalClone[]> = {
  "samjoshuva/factory-board": [
    { path: "/Users/demo/dev/factory-board", branch: "main" },
    { path: "/Users/demo/Desktop/old/factory-board", branch: "feat/github-oauth" },
  ],
  "acme/marketing-site": [{ path: "/Users/demo/Documents/Work/marketing-site", branch: "main" }],
};

/** The GitHub origin of a demo folder; unknown folders have none. */
export function demoFolderSlug(folder: string): string | null {
  const known = FOLDERS.find((f) => f.path === folder.trim());
  if (known) return known.github;
  return /\/repos\/[^/]+$/.test(folder) ? `acme/${folder.split("/").pop()}` : null;
}

const filter = (rows: RepoChoice[], query?: string) => {
  const q = (query ?? "").trim().toLowerCase();
  return q ? rows.filter((r) => r.full_name.toLowerCase().includes(q) || (r.description ?? "").toLowerCase().includes(q)) : rows;
};

/**
 * The simulated GitHub repo list, local clone search, folder list and clone. `?demo=norepos`
 * returns no repos; `?demo=cloneerror` makes a clone stop part way with a plain error.
 */
export function createRepos(flag: string | null, signedIn: () => boolean) {
  const listeners = new Set<(p: CloneProgress) => void>();
  let cancelled = false;
  let running = false;
  const emit = (p: CloneProgress) => listeners.forEach((l) => l(p));

  return {
    list: async (query?: string): Promise<RepoChoice[]> => {
      await delay(null, 700);
      if (!signedIn()) throw new Error(NOT_SIGNED_IN);
      if (flag === "norepos") return [];
      return filter(structuredClone(REPOS), query);
    },
    findLocalClones: async (fullName: string): Promise<LocalClone[]> => delay(structuredClone(CLONES[fullName] ?? []), 500),
    defaultCloneParent: async () => "/Users/demo/factory-board/repos",
    demoFolders: () => structuredClone(FOLDERS),
    cancelClone: async () => {
      if (!running) return false;
      cancelled = true;
      return true;
    },
    onProgress: (cb: (p: CloneProgress) => void) => {
      listeners.add(cb);
      return () => void listeners.delete(cb);
    },
    clone: async (fullName: string, destParent: string): Promise<string> => {
      if (running) throw new Error("A clone is already running. Wait for it, or cancel it first.");
      const name = fullName.split("/")[1] ?? fullName;
      const dest = `${destParent.replace(/\/$/, "")}/${name}`;
      if (FOLDERS.some((f) => f.path === dest)) {
        throw new Error(`${dest} already exists and is not empty, so nothing was cloned. Choose another folder, or use the existing copy.`);
      }
      running = true;
      cancelled = false;
      try {
        const stages = ["Counting objects", "Receiving objects", "Resolving deltas"];
        emit({ full_name: fullName, stage: "Starting", percent: null });
        for (const [i, stage] of stages.entries()) {
          for (let pct = 0; pct <= 100; pct += 10) {
            await delay(null, 90);
            if (cancelled) throw new Error("Clone cancelled. Nothing was kept.");
            if (flag === "cloneerror" && i === 1 && pct >= 60) {
              throw new Error("Could not reach GitHub. Check your internet connection, then retry.");
            }
            emit({ full_name: fullName, stage, percent: pct });
          }
        }
        emit({ full_name: fullName, stage: "Done", percent: 100 });
        return dest;
      } finally {
        running = false;
      }
    },
  };
}
