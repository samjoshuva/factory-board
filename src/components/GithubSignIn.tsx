import { useEffect } from "react";
import { RefreshCw } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import type { GithubAuthStatus } from "@/lib/engine";
import { useGithubAuth } from "@/lib/useGithubAuth";
import { useSyncSnapshot } from "@/lib/syncStatus";

const SIGN_IN = "gh auth login";

function StatusLine({ status }: { status: GithubAuthStatus }) {
  const on = status.via !== "signed_out";
  return (
    <p className="flex items-center gap-2 text-sm">
      <span className={`size-2 shrink-0 rounded-full ${on ? "bg-status-success" : "bg-muted-foreground"}`} aria-hidden />
      <span className={on ? "font-medium" : "text-muted-foreground"}>{status.summary}</span>
    </p>
  );
}

/** Who the board acts as on GitHub: the login of the `gh` CLI, which is signed in from a terminal. */
export function GithubSignIn({ active, compact }: { active: boolean; compact?: boolean }) {
  const { status, loading, refresh } = useGithubAuth();
  const refused = useSyncSnapshot()?.status.needs_sign_in === true;

  useEffect(() => {
    if (active) void refresh();
  }, [active, refresh]);

  const signedIn = status !== null && status.via !== "signed_out";
  if (compact && signedIn) return <StatusLine status={status} />;

  const check = async () => {
    const now = await refresh();
    if (!now || now.via === "signed_out") toast.error("Still not signed in to GitHub.");
  };

  return (
    <section aria-labelledby="gh-step" className="flex flex-col gap-3">
      <h3 id="gh-step" className="font-mono text-xs uppercase tracking-widest text-muted-foreground">
        GitHub
      </h3>
      {loading ? (
        <Skeleton className="h-9 w-64" />
      ) : status ? (
        <StatusLine status={status} />
      ) : (
        <p className="text-sm text-muted-foreground">Could not read the GitHub sign-in status.</p>
      )}
      {!loading && (!signedIn || refused) && (
        <div className="flex flex-col items-start gap-3 rounded-md border bg-muted p-4 text-sm">
          <p>
            Factory uses the GitHub CLI&rsquo;s login. Install the{" "}
            <a href="https://cli.github.com" target="_blank" rel="noreferrer" className="underline underline-offset-4">
              GitHub CLI
            </a>
            , then run this in a terminal and choose to sign in to Git with it too:
          </p>
          <code className="select-all rounded-md border bg-card px-3 py-2 font-mono">{SIGN_IN}</code>
          <Button variant="outline" size="sm" onClick={() => void check()}>
            <RefreshCw aria-hidden />
            Check again
          </Button>
        </div>
      )}
    </section>
  );
}
