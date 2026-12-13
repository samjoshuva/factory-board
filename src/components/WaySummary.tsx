import { useCallback, useEffect, useState, type ReactNode } from "react";
import { ArrowUpLeft, Check, Hand, MessageCircleQuestion, TriangleAlert } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, Tray, TrayHeader } from "@/components/ui/card";
import { SegmentedControl } from "@/components/ui/segmented";
import { SecretFields } from "@/components/SecretFields";
import { engine, type PhaseCommands, type PhaseSummary, type SecretStatus, type WayOfWorking, type WorkflowSummary } from "@/lib/engine";
import { message } from "@/lib/message";
import { cn } from "@/lib/utils";
import { phaseSentence, routesFrom, stopsForYou } from "@/lib/steps";

/** The Workflow being looked at: the one picked, else the default. */
export function pickWorkflow(way: WayOfWorking, picked: string | null): WorkflowSummary | undefined {
  const all = way.outline.workflows;
  return all.find((w) => w.name === picked) ?? all.find((w) => w.is_default) ?? all[0];
}

/** Which kind of work to look at, when the project has more than one. */
export function WorkflowPicker({ way, value, onChange }: { way: WayOfWorking; value: string | null; onChange: (name: string) => void }) {
  const all = way.outline.workflows;
  if (all.length < 2) return null;
  return (
    <SegmentedControl
      className="w-fit"
      label="Kind of work"
      value={pickWorkflow(way, value)?.name ?? ""}
      onChange={onChange}
      options={all.map((w) => ({ value: w.name, label: w.is_default ? `${w.name} (default)` : w.name }))}
    />
  );
}

export function Problems({ title, problems }: { title: string; problems: string[] }) {
  if (problems.length === 0) return null;
  return (
    <div role="alert" className="flex gap-2 rounded-md border border-status-warning-border bg-status-warning-muted px-3 py-2 text-sm">
      <TriangleAlert className="mt-0.5 size-4 shrink-0 text-status-warning-fg" aria-hidden />
      <div className="min-w-0">
        <p className="font-medium">{title}</p>
        {problems.map((p) => (
          <p key={p} className="whitespace-pre-line text-muted-foreground">{p}</p>
        ))}
      </div>
    </div>
  );
}

/**
 * How a project works, to read in a minute: what happens to a piece of work, where it stops for
 * you, what "done" means and what it may do by itself. Everything here is read from the files, never
 * from what an agent says about them. With `folder`, phase commands can be allowed and the secrets
 * they use entered; a draft leaves it out.
 */
export function WaySummary({ way, picked, folder, onChanged }: { way: WayOfWorking; picked: string | null; folder?: string; onChanged?: () => void }) {
  const shown = pickWorkflow(way, picked);
  const [secrets, setSecrets] = useState<SecretStatus[]>([]);
  const readSecrets = useCallback(() => {
    if (folder) void engine.secrets(folder).then(setSecrets, () => setSecrets([]));
  }, [folder]);
  useEffect(readSecrets, [readSecrets, way]);

  if (!shown) return null;
  const judged = shown.phases.some((p) => p.checklist || p.judge_criteria || p.commands?.length);
  return (
    <div className="flex flex-col gap-4">
      <Tray>
        <TrayHeader>
          <h2>What happens to a piece of work</h2>
          {shown.labels.length > 0 && <span className="normal-case tracking-normal">Cards labelled {shown.labels.join(", ")}</span>}
        </TrayHeader>
        <Card>
          {shown.base && (
            <p className="border-b px-4 py-3 text-sm text-muted-foreground">Based on {shown.base}. A phase that differs from it says so.</p>
          )}
          <Routes routes={routesFrom(shown.diagram, "Inbox")} className="border-b px-4 py-3" lead="A new card" />
          <ol className="divide-y">
            {shown.phases.map((p, i) => (
              <PhaseRow
                key={p.name}
                number={i + 1}
                phase={p}
                routes={routesFrom(shown.diagram, p.name)}
                commands={way.commands.find((c) => c.workflow === shown.name && c.phase === p.name)}
                secrets={secrets.filter((s) => s.used_by.includes(`${shown.name} / ${p.name}`))}
                folder={folder}
                onChanged={onChanged}
                onSecrets={readSecrets}
              />
            ))}
          </ol>
        </Card>
      </Tray>

      <div className="grid gap-4 lg:grid-cols-2">
        <Facts title="Done means">
          {way.checks.map((c) => (
            <li key={c.name} className="flex flex-col gap-1">
              <span>{c.name}</span>
              <Command text={c.command} />
            </li>
          ))}
          {way.checks.length === 0 && !judged && <li>Nothing is checked by the board, so you judge the work yourself.</li>}
          {way.checks.length === 0 && judged && <li>The checks phases above pass. The project has no commands of its own to run.</li>}
        </Facts>
        <Facts title="By itself">
          {way.alone.map((line) => (
            <li key={line}>{line}</li>
          ))}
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

function Routes({ routes, lead, className }: { routes: string[]; lead?: string; className?: string }) {
  if (routes.length === 0) return null;
  return (
    <div className={className}>
      {lead && <p className="text-sm font-medium">{lead}</p>}
      <ul className="flex flex-col gap-0.5 text-sm text-muted-foreground">
        {routes.map((r) => (
          <li key={r}>{r}</li>
        ))}
      </ul>
    </div>
  );
}

function PhaseRow({
  number,
  phase: p,
  routes,
  commands,
  secrets,
  folder,
  onChanged,
  onSecrets,
}: {
  number: number;
  phase: PhaseSummary;
  routes: string[];
  commands?: PhaseCommands;
  secrets: SecretStatus[];
  folder?: string;
  onChanged?: () => void;
  onSecrets: () => void;
}) {
  const stop = stopsForYou(p);
  return (
    <li className="flex gap-3 px-4 py-3">
      <span className="w-5 shrink-0 pt-0.5 font-mono text-xs tabular-nums text-muted-foreground">{number}</span>
      <div className="flex min-w-0 flex-1 flex-col gap-1.5">
        <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
          <h3 className="text-sm font-medium">{p.name}</h3>
          {p.changed.length > 0 && <span className="text-xs text-muted-foreground">Differs: {p.changed.join(", ")}</span>}
          {stop && (
            <span className="ml-auto inline-flex items-center gap-1 text-xs font-medium text-status-warning-fg">
              <Hand className="size-3.5" aria-hidden /> {stop}
            </span>
          )}
        </div>
        <p className="max-w-[68ch] whitespace-pre-line text-sm">{phaseSentence(p, number === 1)}</p>
        {p.done_when && (
          <p className="max-w-[68ch] text-sm text-muted-foreground">
            <span className="font-medium text-foreground">Finished when</span> {p.done_when}
          </p>
        )}
        {p.checklist && <p className="max-w-[68ch] whitespace-pre-line text-sm text-muted-foreground">{p.checklist}</p>}
        {p.question && (
          <p className="flex max-w-[68ch] gap-1.5 text-sm">
            <MessageCircleQuestion className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden />
            <span>
              Asks you: {p.question.ask}
              {p.question.when && <span className="text-muted-foreground"> (when {p.question.when})</span>}
            </span>
          </p>
        )}
        <Routes routes={routes} />
        {p.step === "checks" && (
          <p className="flex items-center gap-1.5 text-sm text-muted-foreground">
            {p.on_fail && <ArrowUpLeft className="size-3.5 shrink-0" aria-hidden />}
            {p.on_fail
              ? `If it fails, the card goes back to ${p.on_fail.back_to}${p.on_fail.retries != null ? `, at most ${p.on_fail.retries} ${p.on_fail.retries === 1 ? "time" : "times"}` : ""}.`
              : "If it fails, the card stops and asks you."}
          </p>
        )}
        {(p.skills?.length ?? 0) > 0 && (
          <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
            Skills
            {p.skills?.map((s) => (
              <Badge key={s} variant="outline" className="font-mono">{s}</Badge>
            ))}
          </div>
        )}
        {(p.problems ?? []).map((x) => (
          <p key={x} className="whitespace-pre-line text-sm text-status-danger-fg">{x}</p>
        ))}
        {commands && <PhaseCommandList commands={commands} folder={folder} onChanged={onChanged} />}
        {folder && secrets.length > 0 && (
          <div className="flex flex-col gap-1.5">
            <p className="max-w-[68ch] text-xs text-muted-foreground">
              Secrets these commands use. They stay in your keychain and go only to the allowed command, never to an agent.
            </p>
            <SecretFields folder={folder} secrets={secrets} onChange={onSecrets} />
          </div>
        )}
      </div>
    </li>
  );
}

/** The commands a phase runs by itself. None runs before a person has allowed exactly this text. */
function PhaseCommandList({ commands: p, folder, onChanged }: { commands: PhaseCommands; folder?: string; onChanged?: () => void }) {
  const [error, setError] = useState<string | null>(null);
  const waiting = p.commands.some((c) => !c.approved);
  const allow = () =>
    engine.approveCommands(folder!, p.workflow, p.phase, p.commands.map((c) => c.command)).then(
      () => {
        setError(null);
        onChanged?.();
      },
      (e) => setError(message(e)),
    );
  return (
    <div className="flex flex-col gap-1.5">
      {p.commands.map((c) => (
        <div key={c.command} className="flex flex-wrap items-center gap-2">
          <Command text={c.command} />
          {folder &&
            (c.approved ? (
              <Badge variant="secondary" className="gap-1">
                <Check className="size-3" aria-hidden /> Allowed
              </Badge>
            ) : (
              <Badge variant="outline">Not allowed yet</Badge>
            ))}
        </div>
      ))}
      {folder && waiting && (
        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" variant="outline" onClick={() => void allow()}>
            Allow {p.commands.length === 1 ? "this command" : "these commands"}
          </Button>
          <span className="text-xs text-muted-foreground">Until then the board does not run {p.commands.length === 1 ? "it" : "them"}. A changed command asks again.</span>
        </div>
      )}
      {error && <p role="alert" className="whitespace-pre-line text-sm text-status-danger-fg">{error}</p>}
    </div>
  );
}
