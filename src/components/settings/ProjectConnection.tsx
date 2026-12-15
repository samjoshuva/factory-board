import { useEffect, useState } from "react";
import { CircleCheck, Folder, Loader2, RefreshCw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { ConnectProject } from "@/components/ConnectProject";
import { GithubSignIn } from "@/components/GithubSignIn";
import { SettingsGroup, SettingsSection } from "@/components/settings/SettingsSection";
import { engine, type ImportFilter } from "@/lib/engine";
import { repoName, useRepoFolder, useRepoSlug } from "@/lib/repoFolder";
import { navigate } from "@/lib/route";
import { describeSync, setImportPanelOpen, syncNow, useNow, useSyncSnapshot } from "@/lib/syncStatus";

const filterWords = (f: ImportFilter) => {
  const which =
    f.mode === "inbox"
      ? "Issues with the inbox label become cards, and the label is taken off on GitHub."
      : f.mode === "all_open"
        ? "Every open issue becomes a card."
        : `Issues labelled ${f.mode.labels.join(", ") || "(no label chosen)"} become cards.`;
  return `${which}${f.include_closed ? " Closed issues come in as Done." : ""}`;
};

/** Which Project the board works on, the GitHub sign-in, and which of the repo's issues become cards. */
export function ProjectConnection() {
  const folder = useRepoFolder();
  const slug = useRepoSlug();
  const snap = useSyncSnapshot();
  const sync = describeSync(snap, useNow());
  const [changing, setChanging] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => setChanging(false), [folder]);

  /** Straight on to saying how you work, when the project has no setup yet. */
  const connected = (path: string) => {
    setChanging(false);
    void engine.wayOfWorking(path).then((way) => !way.set_up && navigate("workflows"), () => undefined);
  };

  return (
    <SettingsSection title="Project and GitHub" intro="The board works on one Project at a time: a folder on this computer, or a GitHub repo and its copy here. GitHub is optional.">
      <SettingsGroup title="Project" id="set-project">
        {folder && !changing ? (
          <div className="flex flex-wrap items-center gap-3 rounded-md border bg-card px-3 py-2.5 shadow-card">
            <CircleCheck className="size-4 shrink-0 text-status-success" aria-hidden />
            <p className="min-w-0 flex-1 text-sm">
              <span className="font-medium">{slug || repoName(folder)}</span>{" "}
              <span className="break-all font-mono text-xs text-muted-foreground">{folder}</span>
            </p>
            <Button variant="outline" size="sm" onClick={() => setChanging(true)}>
              Change project
            </Button>
          </div>
        ) : (
          <>
            <p className="max-w-[65ch] text-sm text-muted-foreground">Pick the folder or repo the work happens in. Connecting writes nothing to it.</p>
            <ConnectProject onConnected={connected} />
            {changing && (
              <Button variant="ghost" size="sm" className="w-fit" onClick={() => setChanging(false)}>
                Keep {slug || repoName(folder)}
              </Button>
            )}
          </>
        )}
      </SettingsGroup>

      {/* The sign-in carries its own heading. While choosing a Project, the choice asks for it itself. */}
      {folder && !changing && (
        <section aria-label="GitHub" className="flex flex-col gap-3 border-t pt-6">
          <GithubSignIn active />
          {!snap?.repo && (
            <p className="flex max-w-[65ch] items-start gap-2 text-sm text-muted-foreground">
              <Folder className="mt-0.5 size-4 shrink-0" aria-hidden />
              This Project is a folder, so the board does not need GitHub. Sign in only if you want to work from a repo&rsquo;s issues; then change the project to that repo.
            </p>
          )}
        </section>
      )}

      {folder && !changing && snap?.repo && (
        <SettingsGroup title="Issues and sync" id="set-sync">
          <p className="text-sm">
            <span className="font-medium">{sync.label}.</span> <span className="text-muted-foreground">{sync.detail}</span>
          </p>
          {sync.error && (
            <p role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-3 py-2 text-sm text-status-danger-fg">
              {sync.error}
            </p>
          )}
          <p className="max-w-[65ch] text-sm text-muted-foreground">{filterWords(snap.filter)}</p>
          <div className="flex flex-wrap gap-2">
            <Button variant="outline" onClick={() => setImportPanelOpen(true)}>
              Choose which issues to import
            </Button>
            <Button
              variant="ghost"
              disabled={busy || snap.syncing}
              onClick={async () => {
                setBusy(true);
                await syncNow();
                setBusy(false);
              }}
            >
              {busy || snap.syncing ? <Loader2 className="animate-spin motion-reduce:animate-none" /> : <RefreshCw />}
              Sync now
            </Button>
          </div>
        </SettingsGroup>
      )}
    </SettingsSection>
  );
}
