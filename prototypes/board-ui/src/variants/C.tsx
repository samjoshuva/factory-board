// Variant C: Spec rows. One row per ticket grouped by spec, a phase stepper per row, expand in place.
import { useState } from "react";
import { PHASES, useStore, type Card } from "../store";
import { Capture, CardDetail, StatusPill } from "../parts";

function Stepper({ card }: { card: Card }) {
  const at = PHASES.findIndex((p) => p.key === card.phase);
  return (
    <div className="flex items-center gap-1">
      {PHASES.map((p, i) => (
        <div key={p.key} title={p.label} className={`h-1.5 w-7 rounded-full ${i < at ? "bg-stone-800" : i === at ? (card.status === "needs-you" ? "bg-amber-500" : card.status === "failed" ? "bg-red-500" : "bg-blue-500") : "bg-stone-300"}`} />
      ))}
    </div>
  );
}

export function VariantC() {
  const { cards } = useStore();
  const [open, setOpen] = useState<string | null>(null);
  const specs = Array.from(new Set(cards.filter((c) => c.kind === "ticket").map((c) => c.spec ?? "No spec")));
  const needs = cards.filter((c) => c.status === "needs-you");
  const ideas = cards.filter((c) => c.kind === "idea");

  return (
    <div className="mx-auto max-w-4xl p-6 pb-28">
      <div className="mb-6"><Capture big /></div>
      {ideas.length > 0 && (
        <div className="mb-6 rounded-lg border border-dashed border-stone-300 p-3">
          <p className="mb-1 text-xs font-semibold uppercase tracking-wide text-stone-500">Ideas to turn into tickets</p>
          {ideas.map((c) => <p key={c.id} className="text-sm">{c.title}</p>)}
        </div>
      )}
      {specs.map((s) => {
        const tickets = cards.filter((c) => c.kind === "ticket" && (c.spec ?? "No spec") === s);
        const done = tickets.filter((c) => c.phase === "shipped").length;
        return (
          <section key={s} className="mb-6">
            <h2 className="mb-2 flex items-baseline gap-3 text-base font-semibold">{s}<span className="text-xs font-normal text-stone-500">{done} of {tickets.length} shipped</span></h2>
            <div className="divide-y divide-stone-200 rounded-lg border border-stone-200 bg-white">
              {tickets.map((c) => (
                <div key={c.id}>
                  <button onClick={() => setOpen(open === c.id ? null : c.id)} className="grid w-full grid-cols-[1fr_auto_8rem] items-center gap-4 px-3 py-2.5 text-left hover:bg-stone-50">
                    <span className="text-sm">{c.title}</span>
                    <Stepper card={c} />
                    <StatusPill status={c.status} />
                  </button>
                  {open === c.id && <div className="border-t border-stone-100 bg-stone-50 p-4"><CardDetail card={c} /></div>}
                </div>
              ))}
            </div>
          </section>
        );
      })}
      {needs.length > 0 && (
        <div className="fixed inset-x-0 bottom-0 z-40 border-t border-amber-300 bg-amber-50 px-6 py-2 pb-14 text-sm text-amber-900">
          {needs.length} need you: {needs.map((c) => c.title).join(" · ")}
        </div>
      )}
    </div>
  );
}
