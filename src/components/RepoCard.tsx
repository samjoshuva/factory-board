import { FileCog, Plug } from "lucide-react";
import { SyncRow } from "@/components/SyncRow";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { repoName, useRepoFolder, useRepoSlug } from "@/lib/repoFolder";
import { useGithubAuth } from "@/lib/useGithubAuth";
import { navigate } from "@/lib/route";
import { useUi } from "@/lib/ui";
import { cn } from "@/lib/utils";

/** The connected repo and its GitHub sync, in one sidebar card. */
export function RepoCard({ collapsed }: { collapsed: boolean }) {
  const { setConnectOpen } = useUi();
  const folder = useRepoFolder();
  const slug = useRepoSlug();
  const auth = useGithubAuth();
  const [owner, name] = slug.includes("/") ? slug.split("/", 2) : ["", slug || (folder ? repoName(folder) : "")];
  const signIn = auth.status?.summary ?? "GitHub sign-in status unknown";

  if (collapsed) {
    return (
      <div className="flex flex-col items-center gap-0.5 rounded-lg border bg-card p-0.5 shadow-card">
        <IconButton label={`${folder ? `Connected: ${slug || name}` : "Connect a repo"}. ${signIn}`} tooltipSide="right" onClick={() => setConnectOpen(true)}>
          <Plug />
        </IconButton>
        {folder && (
          <IconButton label="Project settings" tooltipSide="right" onClick={() => navigate("project")}>
            <FileCog />
          </IconButton>
        )}
        <SyncRow collapsed />
      </div>
    );
  }

  return (
    <section aria-label="Repository" className="rounded-lg border bg-card shadow-card">
      <div className="flex items-center gap-1 p-1">
        <Tooltip>
          <TooltipTrigger asChild>
            <Button variant="ghost" onClick={() => setConnectOpen(true)} className="h-auto min-w-0 flex-1 justify-start gap-2 px-1.5 py-1.5 text-left">
              <Plug className={cn("shrink-0", folder ? "text-foreground" : "text-muted-foreground")} aria-hidden />
              {folder ? (
                <span className="min-w-0 flex-1">
                  {owner && <span className="block truncate font-mono text-xs font-normal text-muted-foreground">{owner}</span>}
                  <span className="block truncate font-medium">{name}</span>
                </span>
              ) : (
                <span className="flex-1 font-medium">Connect a repo</span>
              )}
            </Button>
          </TooltipTrigger>
          <TooltipContent side="right">
            {folder && <span className="block font-mono text-xs">{folder}</span>}
            <span className="block">{signIn}</span>
          </TooltipContent>
        </Tooltip>
        {folder && (
          <IconButton dense label="Project settings" tooltipSide="right" onClick={() => navigate("project")}>
            <FileCog />
          </IconButton>
        )}
      </div>
      <div className="border-t">
        <SyncRow collapsed={false} />
      </div>
    </section>
  );
}
