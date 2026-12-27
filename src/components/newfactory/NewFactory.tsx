import { useEffect, useState, type ReactNode } from "react";
import { ArrowLeft, ArrowRight, Check, Loader2, ShieldCheck, X } from "lucide-react";
import { toast } from "sonner";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Skeleton } from "@/components/ui/skeleton";
import { Toaster } from "@/components/ui/sonner";
import { ErrorState } from "@/components/card-bits";
import { LogoMark } from "@/components/LogoMark";
import { LinkedCodebasesStep, LinkedSourceStep, LinkedBlueprintStep } from "@/components/newfactory/LinkedSteps";
import { FindAgents } from "@/components/newfactory/FindAgents";
import { ProjectStep, ReviewStep, SourceStep, StartStep, BlueprintStep, type StepProps } from "@/components/newfactory/steps";
import { factories, type DraftStep, type DraftView, type FactoryCommand } from "@/lib/engine";
import { message } from "@/lib/message";
import { navigate } from "@/lib/route";
import { repoName, writeConnection } from "@/lib/repoFolder";
import { useTheme } from "@/lib/theme";
import { factoryOpened } from "@/lib/useFactories";
import { useFactoryDraft } from "@/lib/useFactoryDraft";
import { useWindowButtons } from "@/lib/windowButtons";
import { cn } from "@/lib/utils";

/** The pages a person goes through. The engine keeps the home and the Factory apart; here they are one page. */
type Page = "project" | "blueprint" | "source" | "review";
const PAGES: readonly Page[] = ["project", "blueprint", "source", "review"];
const pageOf = (step: DraftStep): Page => (step === "start" || step === "home" || step === "factory" ? "project" : step);
const stepOf = (page: Page): DraftStep => (page === "project" ? "factory" : page);
const isDone = (page: Page, done: DraftStep[]) => (page === "project" ? done.includes("home") && done.includes("factory") : done.includes(page));

const LABEL: Record<Page, string> = {
  project: "Project",
  blueprint: "Blueprint",
  source: "Source",
  review: "Review and create",
};

const NEXT: Record<Page, string> = {
  project: "Continue",
  blueprint: "Continue",
  source: "Review",
  review: "Create the Factory",
};

/** What a page holds so far, in a few words, so the rail reads as the Factory taking shape. */
function held(page: Page, view: DraftView | null): string | null {
  if (!view) return null;
  const d = view.draft;
  switch (page) {
    case "project":
      return d.name.trim() ? `${d.name.trim()}${d.codebases.length > 1 ? `, ${d.codebases.length} Codebases` : ""}` : null;
    case "blueprint":
      return view.setup ? "In your own words" : d.blueprint_in_home ? "From the home" : d.bundle ? "From the Bundle" : d.template;
    case "source":
      return d.source ? (d.source.kind === "github" ? "GitHub issues" : d.source.kind === "dpaperwork" ? "dpaperwork" : "None") : null;
    case "review":
      return null;
  }
}

/** The step rail: where you are, what is done, and a way back to any step already reachable. */
function Rail({ at, done, go, view }: { at: Page; done: DraftStep[]; go: (page: Page) => Promise<void>; view: DraftView | null }) {
  // A page filled in for you is not done until you have been to it.
  const seen = Math.max(PAGES.indexOf(pageOf(view?.draft.furthest ?? "home")), PAGES.indexOf(at));
  const reachable = (i: number) => i <= seen && PAGES.slice(0, i).every((p) => isDone(p, done));
  return (
    <ol aria-label="New factory steps" className="flex flex-row gap-1 overflow-x-auto md:flex-col md:overflow-visible">
      {PAGES.map((step, i) => {
        const current = step === at;
        const finished = i <= seen && isDone(step, done) && !current && step !== "review";
        const canGo = !current && step !== "review" && reachable(i);
        return (
          <li key={step} aria-current={current ? "step" : undefined}>
            <Button
              variant="ghost"
              disabled={!canGo}
              onClick={() => void go(step)}
              className={cn(
                "h-auto w-full justify-start gap-3 whitespace-nowrap px-2.5 py-2 text-sm font-normal disabled:opacity-100 [&>span:first-child]:self-start [&>span:first-child]:mt-0.5",
                current ? "bg-accent font-medium" : "text-muted-foreground",
              )}
            >
              <span
                className={cn(
                  "flex size-5 shrink-0 items-center justify-center rounded-full font-mono text-xs tabular-nums",
                  current ? "bg-primary text-primary-foreground" : finished ? "bg-status-success-muted text-status-success-fg" : "border",
                )}
              >
                {finished ? <Check className="size-3" aria-label="Done" /> : i + 1}
              </span>
              <span className="flex min-w-0 flex-col items-start text-left">
                {LABEL[step]}
                {finished && held(step, view) && <span className="max-w-full truncate text-xs font-normal text-muted-foreground">{held(step, view)}</span>}
              </span>
            </Button>
          </li>
        );
      })}
    </ol>
  );
}

/**
 * Making a new Factory: a full-window flow with its own step rail, outside the board's layout.
 * The engine keeps the draft; nothing is written anywhere until Create.
 */
export function NewFactory({ firstVisit, onCreated }: { firstVisit: boolean; onCreated: () => void }) {
  const { view, loaded, loadError, reload, run } = useFactoryDraft();
  const theme = useTheme();
  const buttons = useWindowButtons();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState(false);
  /** Continue was pressed on a Project page that lacks something; said until it is there. */
  const [missing, setMissing] = useState(false);
  /** Why the Source page cannot be left yet. */
  const [block, setBlock] = useState<string | null>(null);
  // What was said about it goes once it is settled.
  useEffect(() => setError(null), [block]);
  /** What the current step wants sent before it moves on; the step sets it as it is edited. */
  const [pending, setPending] = useState<FactoryCommand[]>([]);

  const at: Page = pageOf(view?.draft.step ?? "start");
  const done = view?.done ?? [];

  const act = async (...commands: FactoryCommand[]) => {
    setBusy(true);
    setError(null);
    try {
      await run(...commands);
      return true;
    } catch (e) {
      setError(message(e));
      return false;
    } finally {
      setBusy(false);
    }
  };

  const order = PAGES.indexOf(at);
  /** The Project page always has something to send; when it does not, say what is missing. */
  const incomplete = () => {
    if (at !== "project" || pending.length > 0) return false;
    setMissing(true);
    return true;
  };

  const go = async (page: Page) => {
    const step = stepOf(page);
    // Going back keeps what was entered when it can be kept; it never makes you fix a form first.
    if (PAGES.indexOf(page) < order) {
      if (pending.length) await act(...pending).catch(() => false);
      setError(null);
      return void act({ type: "go_to_step", step });
    }
    if (incomplete()) return;
    void act(...pending, { type: "go_to_step", step });
  };
  const back = order > 0 ? PAGES[order - 1] : null;
  // Every answer still ahead is filled in, so the pages between can be passed over.
  const canSkip = (at === "project" || at === "blueprint") && isDone("blueprint", done) && isDone("source", done);
  const skip = () => {
    if (!incomplete()) void act(...pending, { type: "review_draft" });
  };

  const create = async () => {
    const first = view?.draft.codebases[0];
    if (!(await act({ type: "create_factory" }))) return;
    if (first) writeConnection(repoName(first.folder), first.folder);
    // A GitHub home: say where the files went, or why they did not, in words.
    const [made, open] = await factories.list().catch(() => [[], ""] as const);
    const published = made.find((f) => f.id === open)?.home_repo;
    if (published?.problem) toast.error("The files are not on GitHub yet", { description: published.problem });
    else if (published?.pull_request) toast.success("Pull request opened", { description: `The Factory works from the local files until ${published.pull_request} is merged.` });
    else if (published) toast.success(`Made ${published.repo}`, { description: "The Factory's files are its first commit." });
    toast.success(`${view?.draft.name ?? "The Factory"} is ready`, { description: "Write down the first piece of work and it goes through the steps you read." });
    navigate("kanban");
    factoryOpened();
    onCreated();
  };

  const next = async () => {
    if (at === "review") return create();
    if (at === "source" && block) return setError(block);
    if (at === "source") return void act(...pending, { type: "review_draft" });
    return go(PAGES[order + 1]);
  };

  const props: StepProps = { busy, act, setPending };
  const linked = view?.draft.start.type === "link";
  const body: Record<Page, ReactNode> = {
    project: view && (linked ? <LinkedCodebasesStep key="project" {...props} view={view} /> : <ProjectStep key="project" {...props} view={view} />),
    blueprint: view && (view.draft.blueprint_in_home ? <LinkedBlueprintStep key="blueprint" {...props} view={view} /> : <BlueprintStep key="blueprint" {...props} view={view} />),
    source: view && (linked ? <LinkedSourceStep key="source" {...props} view={view} /> : <SourceStep key="source" {...props} view={view} setBlock={setBlock} />),
    review: view && <ReviewStep key="review" {...props} view={view} />,
  };

  return (
    <div className="flex h-screen flex-col bg-canvas text-foreground">
      <header
        data-tauri-drag-region="deep"
        className={cn("flex h-[var(--titlebar)] shrink-0 select-none items-center gap-3 pr-3", buttons ? "pl-[5.5rem]" : "pl-3")}
      >
        <span className="flex items-center gap-1.5 pl-1 text-sm font-semibold">
          <LogoMark className="size-4" />
          Factory
        </span>
        <span aria-hidden className="text-muted-foreground/50">/</span>
        <span className="text-sm text-muted-foreground">New factory</span>
        <span className="flex-1" />
        {!firstVisit && (
          <IconButton dense label="Back to the board" onClick={() => navigate("kanban")}>
            <X />
          </IconButton>
        )}
      </header>
      <div className="flex min-h-0 flex-1 flex-col gap-2 px-2 pb-2 md:flex-row">
        {view && (
          <nav aria-label="Progress" className="shrink-0 rounded-xl border bg-background p-2 shadow-card md:w-64 md:p-3">
            <Rail at={at} done={done} go={go} view={view} />
          </nav>
        )}
        <main id="main" tabIndex={-1} className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-xl border bg-background shadow-card">
          {loadError && !view ? (
            <ErrorState message={`Could not read the draft: ${loadError}`} onRetry={() => void reload()} />
          ) : !loaded ? (
            <div className="p-6" role="status" aria-label="Reading the draft">
              <Skeleton className="h-72 w-full max-w-3xl" />
            </div>
          ) : !view ? (
            <div className="min-h-0 flex-1 overflow-y-auto px-4 py-6 sm:px-8 md:py-[14vh]">
              <div className="mx-auto flex w-full max-w-xl flex-col gap-6">
                <FindAgents>{(found) => <StartStep busy={busy} act={act} found={found} />}</FindAgents>
                {error && <p role="alert" className="whitespace-pre-line text-sm text-status-danger-fg">{error}</p>}
              </div>
            </div>
          ) : (
            <>
              <div className="min-h-0 flex-1 overflow-y-auto px-4 py-6 sm:px-8">
                <div className="mx-auto flex w-full max-w-3xl flex-col gap-5 pb-4">{body[at]}</div>
              </div>
              <footer className="flex flex-wrap items-center gap-3 border-t bg-background px-4 py-3 sm:px-8">
                <div className="mx-auto flex w-full max-w-3xl flex-wrap items-center gap-3">
                  {missing && at === "project" && pending.length === 0 && (
                    <p role="alert" className="basis-full text-sm text-status-danger-fg">
                      Give the Factory a name and at least one Codebase with a folder. If its files go elsewhere, choose where.
                    </p>
                  )}
                  {error && <p role="alert" className="min-w-0 flex-1 basis-full whitespace-pre-line text-sm text-status-danger-fg">{error}</p>}
                  <p className="flex min-w-0 flex-1 items-center gap-2 text-sm text-muted-foreground">
                    <ShieldCheck aria-hidden className="size-4 shrink-0" />
                    Nothing is written until you press Create.
                  </p>
                  <Button variant="ghost" disabled={busy} onClick={() => setConfirm(true)}>
                    Discard
                  </Button>
                  {back && (
                    <Button variant="outline" disabled={busy} onClick={() => void go(back)}>
                      <ArrowLeft aria-hidden /> Back
                    </Button>
                  )}
                  {canSkip && (
                    <Button variant="outline" disabled={busy} onClick={skip}>
                      Skip to review
                    </Button>
                  )}
                  <Button disabled={busy || (at === "review" && view.problems.length > 0)} onClick={() => void next()}>
                    {busy ? <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden /> : null}
                    {NEXT[at]}
                    {at !== "review" && !busy ? <ArrowRight aria-hidden /> : null}
                  </Button>
                </div>
              </footer>
            </>
          )}
        </main>
      </div>
      <AlertDialog open={confirm} onOpenChange={setConfirm}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Discard this draft?</AlertDialogTitle>
            <AlertDialogDescription>Nothing has been written, so nothing is lost but what you entered here.</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep it</AlertDialogCancel>
            <Button
              onClick={() => {
                setConfirm(false);
                setPending([]);
                void act({ type: "discard_draft" });
              }}
            >
              Discard
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
      <Toaster theme={theme.resolved} />
    </div>
  );
}

export type { DraftView };
