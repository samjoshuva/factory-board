import type { ReactNode } from "react";
import { Hand, TriangleAlert } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Card, Tray, TrayHeader } from "@/components/ui/card";
import { SegmentedControl } from "@/components/ui/segmented";
import type { BlueprintSummary, StepSummary, WayOfWorking } from "@/lib/engine";
import { cn } from "@/lib/utils";
import type { WayChanges } from "@/lib/wayChanges";
import { CHECKS_SENTENCE, REVIEW_SENTENCE, conditionsOf, deliverSentence, pickSentence, stepSentence, stopFor } from "@/lib/steps";

/** The Blueprint being looked at: the one picked, else the default. */
export function pickBlueprint(way: WayOfWorking, picked: string | null): BlueprintSummary | undefined {
  const all = way.outline.blueprints;
  return all.find((w) => w.name === picked) ?? all.find((w) => w.is_default) ?? all[0];
}

/** Which kind of work to look at, when the project has more than one. */
export function BlueprintPicker({ way, value, onChange }: { way: WayOfWorking; value: string | null; onChange: (name: string) => void }) {
  const all = way.outline.blueprints;
  if (all.length < 2) return null;
  return (
    <SegmentedControl
      className="w-fit"
      label="Blueprint"
      value={pickBlueprint(way, value)?.name ?? ""}
      onChange={onChange}
      options={all.map((w) => ({ value: w.name, label: w.is_default ? `${w.name} (default)` : w.name }))}
    />
  );
}

export function Problems({ title, problems, children }: { title: string; problems: string[]; children?: ReactNode }) {
  if (problems.length === 0) return null;
  return (
    <div role="status" className="flex gap-2 rounded-md border border-status-warning-border bg-status-warning-muted px-3 py-2 text-sm">
      <TriangleAlert className="mt-0.5 size-4 shrink-0 text-status-warning-fg" aria-hidden />
      <div className="min-w-0">
        <p className="font-medium">{title}</p>
        {problems.map((p) => (
          <p key={p} className="whitespace-pre-line text-muted-foreground">{p}</p>
        ))}
        {children}
      </div>
    </div>
  );
}

/**
 * How a project works, to read in a minute: what happens to a piece of work, where it stops for
 * you, what "done" means and what it may do by itself. Everything here is read from the files, never
 * from what an agent says about them.
 */
export function WaySummary({ way, picked, changes }: {
  way: WayOfWorking;
  picked: string | null;
  /** What a draft does differently from what the project does now. */
  changes?: WayChanges | null;
}) {
  const shown = pickBlueprint(way, picked);
  if (!shown) return null;
  const judged = shown.deliver === "pull request" || shown.steps.some((s) => s.step.check?.length);
  return (
    <div className="flex flex-col gap-4">
      <Tray>
        <TrayHeader>
          <h2>What happens to a card</h2>
          {shown.labels.length > 0 && <span className="normal-case tracking-normal">Cards labelled {shown.labels.join(", ")}</span>}
        </TrayHeader>
        <Card>
          {changes && changes.removed.length > 0 && <p className="border-b px-4 py-3 text-sm">Removed: {changes.removed.join(", ")}</p>}
          <ol className="divide-y">
            {shown.steps.map((s, i) => {
              const name = s.step.name;
              return (
                <li key={name} data-step={name} className="divide-y">
                  <div className="flex gap-3 px-4 py-3">
                    <span className="w-5 shrink-0 pt-0.5 font-mono text-xs tabular-nums text-muted-foreground">{i + 1}</span>
                    <StepRow summary={s} change={changes?.steps[`${shown.name} / ${name}`]} changed={changes?.what[`${shown.name} / ${name}`]} />
                  </div>
                  {s.checks_follow && (
                    <Added name="Checks" text={CHECKS_SENTENCE} change={changes?.steps[`${shown.name} / Checks`]}>
                      {pickSentence(shown.checker) && <p className="text-sm text-muted-foreground">{pickSentence(shown.checker)}</p>}
                    </Added>
                  )}
                </li>
              );
            })}
            <li className="divide-y">
              <Added name="Review" text={REVIEW_SENTENCE} />
              <Added name="Done" text={deliverSentence(shown.deliver)} change={changes?.steps[`${shown.name} / Delivery`]} />
            </li>
          </ol>
        </Card>
      </Tray>

      {way.outline.blueprints.length > 1 && (
        <p className="-mb-2 text-sm text-muted-foreground">What follows applies to every blueprint in the project, not only {shown.name}.</p>
      )}
      <div className="grid gap-4 lg:grid-cols-2">
        <Facts title="A card is done when">
          {way.checks.map((c) => (
            <li key={c.name} className="flex flex-col gap-1">
              <span>{c.name}</span>
              <Command text={c.command} />
            </li>
          ))}
          {way.checks.length === 0 && !judged && <li>Nothing is checked by the board, so you judge the work yourself.</li>}
          {way.checks.length === 0 && judged && <li>The checks above pass. The project has no commands of its own to run.</li>}
        </Facts>
        <Facts title="Without asking you">
          {way.alone.map((line) => (
            <li key={line}>{line}</li>
          ))}
          {way.alone.length === 0 && <li>Nothing beyond the steps above.</li>}
        </Facts>
        <Facts title="Before work starts" className="lg:col-span-2">
          {way.base_branch && <li>Starts every card from {way.base_branch}, in a copy of its own.</li>}
          {!way.base_branch && <li>Gives every card a folder of its own beside the project.</li>}
          {way.prepare.length > 0 && (
            <li className="flex flex-col gap-1">
              <span>Runs these once in each copy before work starts:</span>
              {way.prepare.map((c) => (
                <Command key={c} text={c} />
              ))}
            </li>
          )}
        </Facts>
        {way.reach.length > 0 && (
          <Facts title="May reach" className="lg:col-span-2">
            {way.reach.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </Facts>
        )}
      </div>
    </div>
  );
}

function Facts({ title, className, children }: { title: string; className?: string; children: ReactNode }) {
  return (
    <Tray className={cn("flex flex-col", className)}>
      <TrayHeader>
        <h2>{title}</h2>
      </TrayHeader>
      <Card className="flex-1 px-4 py-3">
        <ul className="flex flex-col gap-2.5 text-sm">{children}</ul>
      </Card>
    </Tray>
  );
}

const Command = ({ text }: { text: string }) => <code className="block w-fit max-w-full break-all rounded-md bg-muted px-2 py-1 font-mono text-xs">{text}</code>;

/** A place the board adds by itself: shown where it happens, never edited. */
function Added({ name, text, change, children }: { name: string; text: string; change?: "New" | "Changed"; children?: ReactNode }) {
  return (
    <div className="flex gap-3 bg-muted px-4 py-3">
      <span className="w-5 shrink-0" />
      <div className="flex min-w-0 flex-1 flex-col gap-1.5">
        <div className="flex flex-wrap items-baseline gap-x-3">
          <h3 className="text-sm font-medium">{name}</h3>
          {change && <Badge variant="secondary">{change}</Badge>}
        </div>
        <p className="max-w-[68ch] text-sm text-muted-foreground">{text}</p>
        {children}
      </div>
    </div>
  );
}

function StepRow({ summary, change, changed }: {
  summary: StepSummary;
  change?: "New" | "Changed";
  /** What differs from before, in words, for a changed step of a draft. */
  changed?: string[];
}) {
  const s = summary.step;
  const stop = stopFor(s, summary.plan);
  const uses = [...(s.skills ?? []), ...(s.tools ?? [])];
  return (
    <div className="flex min-w-0 flex-1 flex-col gap-1.5">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <h3 className="text-sm font-medium">{s.name}</h3>
        {change && <Badge variant="secondary">{change}</Badge>}
        {s.who === "you" && <Badge variant="outline">You do this</Badge>}
        {stop && (
          <span className="ml-auto inline-flex items-center gap-1.5 rounded-md border bg-muted px-2 py-0.5 text-sm font-medium">
            <Hand className="size-3.5" aria-hidden /> {stop}
          </span>
        )}
      </div>
      <p className="max-w-[68ch] whitespace-pre-line text-sm">{stepSentence(s, summary.plan)}</p>
      {conditionsOf(s).map((c) => (
        <p key={c} className="max-w-[68ch] text-sm text-muted-foreground">{c}</p>
      ))}
      {pickSentence(s) && <p className="text-sm text-muted-foreground">{pickSentence(s)}</p>}
      {changed && changed.length > 0 && <p className="text-sm text-muted-foreground">Changed: {changed.join(", ")}.</p>}
      {!!s.check?.length && (
        <div className="text-sm">
          <p className="text-muted-foreground">Checked before it goes on:</p>
          <ul className="list-disc pl-5">
            {s.check.map((c) => (
              <li key={c} className="max-w-[65ch]">{c}</li>
            ))}
          </ul>
        </div>
      )}
      {uses.length > 0 && (
        <div className="flex flex-wrap items-center gap-1.5 text-sm text-muted-foreground">
          Uses
          {uses.map((k) => (
            <Badge key={k} variant="outline" className="font-mono">{k}</Badge>
          ))}
        </div>
      )}
      {summary.problems.map((x) => (
        <p key={x} className="whitespace-pre-line text-sm text-status-danger-fg">{x.charAt(0).toUpperCase() + x.slice(1)}</p>
      ))}
    </div>
  );
}

