import { isDemo } from "@/lib/engine";
import { readPref, useRawPref, writePref } from "@/lib/prefs";

const REPO_KEY = "factory-board.repo-folder";
const SLUG_KEY = "factory-board.repo-slug";
const DEMO_REPO = "/demo/factory-demo";

/** The saved local folder of the repo, trimmed; empty when none is saved. */
export function readRepoFolder(): string {
  return (readPref(REPO_KEY) ?? "").trim();
}

/** Remember the connected repo: its GitHub name and the local folder the board works in. */
export function writeConnection(slug: string, folder: string) {
  writePref(SLUG_KEY, slug.trim());
  writePref(REPO_KEY, folder.trim());
}

/** Take the folder the board already works in, when this window has none saved (a new build, a
 *  cleared web view), so it does not ask to connect a repo the board is running. */
export function adoptRepoFolder(folder: string | null | undefined) {
  if (folder?.trim() && !readRepoFolder()) writePref(REPO_KEY, folder.trim());
}

/** The last connected repo as `owner/name`; empty when none is saved. */
export function readRepoSlug(): string {
  return (readPref(SLUG_KEY) ?? "").trim();
}

/** The connected repo folder, reactive. */
export function useRepoFolder() {
  return useRawPref(REPO_KEY).trim();
}

/** The connected repo's `owner/name`, reactive. Empty for a folder saved before names were remembered. */
export function useRepoSlug() {
  return useRawPref(SLUG_KEY).trim();
}

/** The folder an agent action runs in. Demo mode has no real folder, so it borrows a placeholder,
 *  except on a first visit (`?demo=empty`), which has no project yet. */
export function repoForRun(): string {
  const firstVisit = () => new URLSearchParams(location.search).get("demo") === "empty";
  return readRepoFolder() || (isDemo && !firstVisit() ? DEMO_REPO : "");
}

export function repoName(folder: string): string {
  const parts = folder.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? folder;
}
