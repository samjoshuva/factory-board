import { useState } from "react";
import { Check, Play, X } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { DiffLines } from "@/components/DiffLines";
import { Markdown } from "@/components/Markdown";
import { useActions } from "@/lib/actions";
import { cardRef } from "@/lib/engine";
import { lineDiff } from "@/lib/lineDiff";
import { cn } from "@/lib/utils";
import type { CardPage, RetroChange, RetroFigures, RetroRecord, Verdict } from "@/lib/engine";

const heading = "font-mono text-xs uppercase tracking-widest text-muted-foreground";

const VERDICT: Record<Verdict, { label: string; text: string; tone: string }> = {
  keep: { label: "Keep", text: "The mistake happens less, and nothing else got worse.", tone: "bg-status-success-muted text-status-success-fg" },
  revert: {
    label: "Revert",
    text: "The mistake happens as often or more, or something else got worse. Taking the change back is proposed as a Retro of its own.",
    tone: "bg-status-warning-muted text-status-warning-fg",
  },
  not_enough_data: { label: "Not enough data", text: "No card since could have met this mistake.", tone: "bg-muted text-muted-foreground" },
};

/** The "Run retro now" button. Starts the Retro in the background; a proposal shows up under Needs you. */
export function RunRetroButton({ variant = "outline" }: { variant?: "outline" | "default" | "ghost" }) {
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  return (
    <Button
      variant={variant}
      size="sm"
      disabled={busy}
      onClick={async () => {
        setBusy(true);
        await actions.runRetro();
        setBusy(false);
      }}
    >
      <Play aria-hidden />
      Run retro now
    </Button>
  );
}

function CardLink({ id, onOpenCard }: { id: number; onOpenCard: (card: number) => void }) {
  return (
    <Button variant="outline" size="sm" className="h-6 rounded-md px-1.5 font-mono text-xs underline underline-offset-2" onClick={() => onOpenCard(id)}>
      {cardRef(id)}
    </Button>
  );
}

/** The one file a Retro would change, and the step its skill goes to. */
function ChangeShown({ change: c }: { change: RetroChange }) {
  const diff = c.text === null ? null : lineDiff(c.before ?? "", c.text);
  return (
    <div className="flex flex-col gap-2">
      <h3 className={heading}>The change</h3>
      <p className="flex flex-wrap items-center gap-2 text-sm">
        <span className="font-mono text-xs">{c.file}</span>
        {diff && <Badge variant="outline">{c.before === null ? "New file" : `${diff.added} added, ${diff.removed} removed`}</Badge>}
      </p>
      {diff && <DiffLines lines={diff.lines} className="max-h-96" />}
      {c.step && (
        <p className="text-sm text-muted-foreground">
          The skill is {c.take_out ? "taken out of" : "given to"} the step <span className="font-medium text-foreground">{c.step.step}</span> of the Blueprint {c.step.blueprint}
          {!c.take_out && ", once it is in your folder"}.
        </p>
      )}
    </div>
  );
}

const of = (n: number, all: number) => (all === 0 ? "None" : `${n} of ${all}`);

function Measured({ before, after }: { before: RetroFigures; after: RetroFigures }) {
  const rows: [string, (f: RetroFigures) => string][] = [
    ["Cards that met this mistake", (f) => of(f.met, f.could)],
    ["Passed the Checks the first time", (f) => of(f.first_time, f.checked)],
    ["Stops for you, per card", (f) => (f.cards === 0 ? "None" : (f.stops / f.cards).toFixed(1))],
  ];
  return (
    <table className="w-full max-w-xl text-sm">
      <thead>
        <tr className="border-b text-left text-xs text-muted-foreground">
          <th className="py-1.5 font-normal">Delivered cards</th>
          <th className="py-1.5 text-right font-normal">{before.cards} before</th>
          <th className="py-1.5 text-right font-normal">{after.cards} since</th>
        </tr>
      </thead>
      <tbody>
        {rows.map(([label, show]) => (
          <tr key={label} className="border-b last:border-0">
            <th scope="row" className="py-1.5 text-left font-normal">
              {label}
            </th>
            <td className="py-1.5 text-right tabular-nums">{show(before)}</td>
            <td className="py-1.5 text-right tabular-nums">{show(after)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** What became of an approved change: the card that carries it, then how it did. */
function Outcome({ retro: r, onOpenCard }: { retro: RetroRecord; onOpenCard: (card: number) => void }) {
  return (
    <div className="flex flex-col gap-2">
      <h3 className={heading}>Since you approved it</h3>
      {r.carried_by !== null && (
        <p className="flex flex-wrap items-center gap-1 text-sm">
          The change is on card <CardLink id={r.carried_by} onOpenCard={onOpenCard} />
        </p>
      )}
      {r.judged && r.shipped ? (
        <>
          <p className="flex flex-wrap items-center gap-2 text-sm">
            <Badge variant="outline" className={cn("border-transparent", VERDICT[r.judged.verdict].tone)}>
              {VERDICT[r.judged.verdict].label}
            </Badge>
            {VERDICT[r.judged.verdict].text}
          </p>
          <Measured before={r.shipped.before} after={r.judged.after} />
        </>
      ) : (
        <p className="text-sm text-muted-foreground">
          {!r.shipped
            ? "It is in use once that card is merged and your folder has the merged version."
            : r.revert_of !== null
              ? "It is in use."
              : "It is in use. After 10 more delivered cards the board says whether it helped."}
        </p>
      )}
    </div>
  );
}

/** One Retro: the mistake, the cards it happened on, the change to decide on, and how it did. */
export function RetroPanel({ page, onOpenCard }: { page: CardPage; onOpenCard: (card: number) => void }) {
  const { card, retro: r } = page;
  const actions = useActions();
  const [busy, setBusy] = useState(false);
  if (!r) return null;

  const decide = async (action: (retro: number) => Promise<boolean>) => {
    setBusy(true);
    await action(card.id);
    setBusy(false);
  };

  return (
    <section aria-label="Retro" className="flex flex-col gap-5">
      {card.status === "running" && (
        <p role="status" className="text-sm text-muted-foreground">
          The Retro agent is looking for what would stop this.
        </p>
      )}
      {card.status === "failed" && (
        <p role="alert" className="rounded-md bg-status-danger-muted p-3 text-sm text-status-danger-fg">
          This Retro did not finish. See the timeline, then run it again.
        </p>
      )}
      <div className="flex flex-col gap-2">
        {r.mistake && <Markdown text={r.mistake} className="text-base font-medium" />}
        {r.cause && (
          <p className="flex flex-wrap items-center gap-1 text-sm text-muted-foreground">
            {r.cause}, on {r.cards.map((id) => <CardLink key={id} id={id} onOpenCard={onOpenCard} />)}
          </p>
        )}
        {r.why && <Markdown text={r.why} />}
      </div>

      {r.change && <ChangeShown change={r.change} />}

      {r.state === "proposed" && (
        <div className="flex flex-col gap-2">
          <div className="flex gap-2">
            <Button size="sm" disabled={busy} onClick={() => void decide(actions.approveRetro)}>
              <Check aria-hidden />
              Approve
            </Button>
            <Button size="sm" variant="outline" disabled={busy} onClick={() => void decide(actions.rejectRetro)}>
              <X aria-hidden />
              Reject
            </Button>
          </div>
          <p className="text-xs text-muted-foreground">
            Approving makes a card with exactly this text. It is checked and reviewed like any other, and nothing changes until it is merged. In a folder without Git the change is made at once.
          </p>
        </div>
      )}
      {r.state === "rejected" && (
        <p className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
          You rejected this. It will not be proposed again.
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => void decide(actions.reopenRetro)}>
            Undo
          </Button>
        </p>
      )}
      {r.state === "no_change" && <p className="text-sm text-muted-foreground">It found no change that would help, so there is nothing to decide. If this happens on two more cards, it is looked at again.</p>}
      {r.state === "refused" && (
        <div className="flex flex-col gap-1 text-sm">
          <p>The board refused what was proposed, so there is nothing to decide:</p>
          <ul className="list-disc pl-5 text-muted-foreground">
            {r.problems.map((p) => (
              <li key={p}>{p}</li>
            ))}
          </ul>
        </div>
      )}
      {r.state === "approved" && <Outcome retro={r} onOpenCard={onOpenCard} />}
    </section>
  );
}
