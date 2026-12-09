import { useCallback, useEffect, useState } from "react";
import { githubAuth, type GithubAuthStatus } from "@/lib/engine";

// One shared copy of "who the board acts as on GitHub", so the connect dialog and the sidebar
// chip tooltip always agree. `refreshGithubAuth` re-reads it after a sign-in or sign-out.
let current: GithubAuthStatus | null = null;
const listeners = new Set<(s: GithubAuthStatus | null) => void>();

export async function refreshGithubAuth(): Promise<GithubAuthStatus | null> {
  try {
    current = await githubAuth.status();
  } catch {
    current = null;
  }
  listeners.forEach((l) => l(current));
  return current;
}

export function setGithubAuth(status: GithubAuthStatus) {
  current = status;
  listeners.forEach((l) => l(current));
}

/** The GitHub sign-in status; `null` while loading or when it could not be read. */
export function useGithubAuth() {
  const [status, setStatus] = useState<GithubAuthStatus | null>(current);
  const [loading, setLoading] = useState(current === null);
  useEffect(() => {
    const on = (s: GithubAuthStatus | null) => {
      setStatus(s);
      setLoading(false);
    };
    listeners.add(on);
    if (current === null) void refreshGithubAuth().then(() => setLoading(false));
    return () => void listeners.delete(on);
  }, []);
  const refresh = useCallback(() => refreshGithubAuth(), []);
  return { status, loading, refresh };
}
