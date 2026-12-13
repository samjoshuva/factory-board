import { CircleCheck } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { ConnectProject } from "@/components/ConnectProject";
import { GithubSignIn } from "@/components/GithubSignIn";
import { engine } from "@/lib/engine";
import { repoName, useRepoFolder, useRepoSlug } from "@/lib/repoFolder";
import { navigate } from "@/lib/route";
import { useUi } from "@/lib/ui";

/** The project the board works on: which one, the GitHub sign-in, and changing it. */
export function ConnectRepo() {
  const { connectOpen, setConnectOpen } = useUi();
  const folder = useRepoFolder();
  const slug = useRepoSlug();
  const [changing, setChanging] = useState(false);
  useEffect(() => {
    if (!connectOpen) setChanging(false);
  }, [connectOpen]);

  /** Straight on to saying how you work, when the project has no setup yet. */
  const connected = (path: string) => {
    setConnectOpen(false);
    void engine.wayOfWorking(path).then((way) => !way.set_up && navigate("workflows"), () => undefined);
  };

  const showing = folder !== "" && !changing;
  return (
    <Dialog open={connectOpen} onOpenChange={setConnectOpen}>
      <DialogContent className="max-h-[90vh] max-w-2xl overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{showing ? "Your project" : "Where is your work?"}</DialogTitle>
          <DialogDescription>{showing ? "The board works on one project at a time." : "Pick the folder or repo it happens in. Connecting writes nothing to it."}</DialogDescription>
        </DialogHeader>
        {showing ? (
          <>
            <section aria-label="Current project" className="flex flex-wrap items-center gap-3 rounded-md border bg-card px-3 py-2.5 shadow-card">
              <CircleCheck className="size-4 shrink-0 text-status-success" aria-hidden />
              <p className="min-w-0 flex-1 text-sm">
                <span className="font-medium">{slug || repoName(folder)}</span>{" "}
                <span className="break-all font-mono text-xs text-muted-foreground">{folder}</span>
              </p>
              <Button variant="outline" size="sm" onClick={() => setChanging(true)}>
                Change project
              </Button>
            </section>
            <GithubSignIn active={connectOpen} />
          </>
        ) : (
          <ConnectProject onConnected={connected} />
        )}
      </DialogContent>
    </Dialog>
  );
}
