import { isDemo } from "@/lib/engine";
import { readPref, useRawPref, writePref } from "@/lib/prefs";

const REPO_KEY = "factory-board.repo-folder";
const DEMO_REPO = "/demo/factory-demo";

/** The saved local folder of the repo, trimmed; empty when none is saved. */
export function readRepoFolder(): string {
  return (readPref(REPO_KEY) ?? "").trim();
}

export function writeRepoFolder(folder: string) {
  writePref(REPO_KEY, folder.trim());
}

/** The connected repo folder, reactive. */
export function useRepoFolder() {
  return useRawPref(REPO_KEY).trim();
}

/** The folder an agent action runs in. Demo mode has no real folder, so it borrows a placeholder. */
export function repoForRun(): string {
  return readRepoFolder() || (isDemo ? DEMO_REPO : "");
}

export function repoName(folder: string): string {
  const parts = folder.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? folder;
}
