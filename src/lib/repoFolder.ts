import { useState } from "react";

const REPO_KEY = "factory-board.repo-folder";

/** The saved local folder of the repo, trimmed; empty when none is saved. */
export function readRepoFolder(): string {
  return (localStorage.getItem(REPO_KEY) ?? "").trim();
}

/**
 * The repo folder the founder typed, shared by every panel that needs it. `repo` is the raw
 * input value; `folder` is the trimmed value to use; `save()` stores the trimmed value and
 * returns it.
 */
export function useRepoFolder() {
  const [repo, setRepo] = useState(readRepoFolder);
  const folder = repo.trim();
  const save = () => {
    localStorage.setItem(REPO_KEY, folder);
    return folder;
  };
  return { repo, setRepo, folder, save };
}
