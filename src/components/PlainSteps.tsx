import { Badge } from "@/components/ui/badge";
import { pickSentence } from "@/components/AgentFields";
import type { AgentPick, Deliver, Step } from "@/lib/engine";
import { CHECKS_SENTENCE, REVIEW_SENTENCE, checksAfter, commandsOf, conditionsOf, deliverSentence, stepSentence, stopFor } from "@/lib/steps";

const row = "rounded-md border bg-card px-3 py-2";

/** A Blueprint that is not in the project yet, read in full: every step, check, skill and command. */
export function PlainSteps({ steps, deliver, checker }: { steps: Step[]; deliver: Deliver | null; checker?: AgentPick | null }) {
  const after = checksAfter(steps, deliver);
  return (
    <ol className="flex flex-col gap-2">
      {steps.map((s, i) => (
        <li key={`${i}-${s.name}`} className="flex flex-col gap-2">
          <div className={row}>
            <p className="text-sm font-medium">
              <span className="mr-2 font-mono text-xs text-muted-foreground">{i + 1}</span>
              {s.name}
              {stopFor(s) && <span className="ml-2 font-normal text-muted-foreground">{stopFor(s)}</span>}
            </p>
            <p className="mt-1 whitespace-pre-line text-sm">{stepSentence(s)}</p>
            {conditionsOf(s).map((c) => (
              <p key={c} className="text-sm text-muted-foreground">{c}</p>
            ))}
            {pickSentence(s) && <p className="text-sm text-muted-foreground">{pickSentence(s)}</p>}
            {(s.check ?? []).map((c) => (
              <p key={c} className="text-sm"><span className="text-muted-foreground">Checked: </span>{c}</p>
            ))}
            {!!(s.skills?.length || s.tools?.length) && (
              <p className="mt-1 flex flex-wrap items-center gap-1.5 text-sm">
                <span className="text-muted-foreground">Uses:</span>
                {[...(s.skills ?? []), ...(s.tools ?? [])].map((k) => (
                  <Badge key={k} variant="outline" className="font-mono">{k}</Badge>
                ))}
              </p>
            )}
          </div>
          {i === after && <Added name="Checks" text={[CHECKS_SENTENCE, pickSentence(checker)].filter(Boolean).join(" ")} />}
        </li>
      ))}
      <li className="flex flex-col gap-2">
        <Added name="Review" text={REVIEW_SENTENCE} />
        <div className={row}>
          <p className="text-sm">{deliverSentence(deliver)}</p>
          {commandsOf(deliver).map((c) => (
            <div key={c} className="mt-1.5 flex items-center gap-2">
              <code className="min-w-0 flex-1 break-all rounded-md bg-muted px-2 py-1 font-mono text-xs">{c}</code>
              <Badge variant="outline">Not approved</Badge>
            </div>
          ))}
        </div>
      </li>
    </ol>
  );
}

function Added({ name, text }: { name: string; text: string }) {
  return (
    <div className="rounded-md border border-dashed bg-muted px-3 py-2">
      <p className="text-sm font-medium">{name}</p>
      <p className="text-sm text-muted-foreground">{text}</p>
    </div>
  );
}
