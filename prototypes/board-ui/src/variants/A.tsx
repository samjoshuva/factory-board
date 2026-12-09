// Variant A: classic Kanban. Seven columns, cards with status, click a card to open its page.
import { useState } from "react";
import { PHASES, useStore } from "../store";
import { Capture, CardDetail, StatusPill } from "../parts";

export function VariantA() {
  const { cards } = useStore();
  const [openId, setOpenId] = useState<string | null>(null);
  const open = cards.find((c) => c.id === openId);
  const needs = cards.filter((c) => c.status === "needs-you").length;

  if (open)
    return (
      <div className="mx-auto max-w-3xl p-6 pb-24">
        <CardDetail card={open} onBack={() => setOpenId(null)} />
      </div>
    );

  return (
    <div className="p-4 pb-24">
      <header className="mb-4 flex flex-wrap items-center gap-4">
        <h1 className="text-lg font-semibold">dpaperwork</h1>
        <span className="rounded-full bg-amber-100 px-3 py-1 text-sm text-amber-800">{needs} need you</span>
        <div className="ml-auto w-full max-w-md"><Capture /></div>
      </header>
      <div className="flex gap-3 overflow-x-auto">
        {PHASES.map((p) => {
          const col = cards.filter((c) => c.phase === p.key && c.kind !== "review");
          return (
            <section key={p.key} className="w-64 shrink-0 rounded-lg bg-stone-200/60 p-2">
              <h2 className="mb-2 flex items-center justify-between px-1 text-sm font-semibold">
                {p.label}
                <span className="text-xs font-normal text-stone-500">{p.kind} &middot; {col.length}</span>
              </h2>
              <div className="space-y-2">
                {col.map((c) => (
                  <button key={c.id} onClick={() => setOpenId(c.id)} className="block w-full rounded-md border border-stone-200 bg-white p-2.5 text-left shadow-sm hover:border-stone-400">
                    <p className="text-sm font-medium leading-snug">{c.title}</p>
                    <div className="mt-2 flex items-center justify-between">
                      <StatusPill status={c.status} />
                      {c.pr && <span className="text-xs text-stone-500">PR {c.pr}</span>}
                    </div>
                  </button>
                ))}
                {col.length === 0 && <p className="px-1 py-4 text-xs text-stone-500">Nothing here.</p>}
              </div>
            </section>
          );
        })}
      </div>
    </div>
  );
}
