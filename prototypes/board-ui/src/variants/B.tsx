// Variant B: Morning review. No columns: a queue of what needs you, with the decision beside it.
import { useState } from "react";
import { useStore, type Card } from "../store";
import { Capture, CardDetail, StatusPill } from "../parts";

function Group({ title, cards, sel, setSel, empty }: { title: string; cards: Card[]; sel?: string; setSel: (id: string) => void; empty: string }) {
  return (
    <section>
      <h2 className="px-3 pb-1 pt-4 text-xs font-semibold uppercase tracking-wide text-stone-500">{title} ({cards.length})</h2>
      {cards.length === 0 && <p className="px-3 py-2 text-sm text-stone-500">{empty}</p>}
      {cards.map((c) => (
        <button key={c.id} onClick={() => setSel(c.id)} className={`block w-full border-l-2 px-3 py-2 text-left ${sel === c.id ? "border-stone-900 bg-white" : "border-transparent hover:bg-stone-100"}`}>
          <p className="text-sm font-medium leading-snug">{c.title}</p>
          <p className="mt-0.5 flex items-center gap-2 text-xs text-stone-500"><StatusPill status={c.status} />{c.phase}</p>
        </button>
      ))}
    </section>
  );
}

export function VariantB() {
  const { cards } = useStore();
  const [sel, setSel] = useState<string | undefined>("c3");
  const needs = cards.filter((c) => c.status === "needs-you");
  const failed = cards.filter((c) => c.status === "failed");
  const running = cards.filter((c) => c.status === "running");
  const ideas = cards.filter((c) => c.phase === "inbox");
  const ready = cards.filter((c) => c.phase === "ready");
  const card = cards.find((c) => c.id === sel) ?? needs[0];

  return (
    <div className="flex min-h-screen pb-20">
      <aside className="w-80 shrink-0 border-r border-stone-300 bg-stone-50">
        <div className="border-b border-stone-200 p-3">
          <p className="mb-2 text-sm font-semibold">Good morning. {needs.length} things need you.</p>
          <Capture />
        </div>
        <Group title="Needs you" cards={needs} sel={sel} setSel={setSel} empty="Nothing needs you." />
        <Group title="Failed" cards={failed} sel={sel} setSel={setSel} empty="Nothing failed." />
        <Group title="Inbox ideas" cards={ideas} sel={sel} setSel={setSel} empty="Inbox is empty." />
        <Group title="Ready for the next run" cards={ready} sel={sel} setSel={setSel} empty="Nothing approved yet." />
        <Group title="Running" cards={running} sel={sel} setSel={setSel} empty="Nothing running." />
      </aside>
      <main className="flex-1 p-8">
        {card ? <div className="mx-auto max-w-2xl"><CardDetail card={card} /></div> : <p className="text-stone-500">All clear. Add a thought on the left.</p>}
      </main>
    </div>
  );
}
