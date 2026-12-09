// PROTOTYPE: small shared bits only. Layouts are NOT shared.
import { useState } from "react";
import { Check, CircleDashed, Minus, ShieldAlert } from "lucide-react";
import { GATE_LABEL, useStore, type Card, type Status } from "./store";

export const STATUS: Record<Status, { label: string; dot: string; text: string }> = {
  idle: { label: "Idle", dot: "bg-stone-400", text: "text-stone-600" },
  running: { label: "Running", dot: "bg-blue-500 animate-pulse", text: "text-blue-700" },
  "needs-you": { label: "Needs you", dot: "bg-amber-500", text: "text-amber-700" },
  failed: { label: "Failed", dot: "bg-red-500", text: "text-red-700" },
  blocked: { label: "Blocked", dot: "bg-stone-500", text: "text-stone-600" },
};

export function StatusPill({ status }: { status: Status }) {
  const s = STATUS[status];
  return (
    <span className={`inline-flex items-center gap-1.5 text-xs font-medium ${s.text}`}>
      <span className={`size-2 rounded-full ${s.dot}`} />
      {s.label}
    </span>
  );
}

export function Criteria({ card }: { card: Card }) {
  if (!card.criteria) return null;
  return (
    <ul className="space-y-1.5">
      {card.criteria.map((c, i) => (
        <li key={i} className="flex items-start gap-2 text-sm">
          {c.state === "proved" ? <Check className="mt-0.5 size-4 shrink-0 text-emerald-600" /> : c.state === "na" ? <Minus className="mt-0.5 size-4 shrink-0 text-stone-400" /> : <CircleDashed className="mt-0.5 size-4 shrink-0 text-amber-600" />}
          <span>
            {c.text}
            {c.evidence && <span className="ml-2 text-xs text-stone-500">evidence: {c.evidence}</span>}
            {c.state === "unproved" && <span className="ml-2 text-xs text-amber-700">unproved</span>}
          </span>
        </li>
      ))}
    </ul>
  );
}

export function Timeline({ card }: { card: Card }) {
  return (
    <ol className="space-y-1 border-l border-stone-300 pl-3 text-sm text-stone-600">
      {card.timeline.map((e, i) => (
        <li key={i}>{e}</li>
      ))}
    </ol>
  );
}

export function ApproveBar({ card }: { card: Card }) {
  const { dispatch } = useStore();
  const [note, setNote] = useState("");
  if (card.status !== "needs-you") return null;
  const label = GATE_LABEL[card.phase] ?? "Approve";
  return (
    <div className="rounded-lg border border-amber-300 bg-amber-50 p-3">
      {card.ask && (
        <p className="mb-2 flex gap-2 text-sm text-amber-900">
          <ShieldAlert className="mt-0.5 size-4 shrink-0" />
          {card.ask}
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <button onClick={() => dispatch({ type: "approve", id: card.id, scope: "once" })} className="rounded-md bg-stone-900 px-3 py-1.5 text-sm font-medium text-white hover:bg-stone-700">
          {card.phase === "review" ? "Merge" : `${label} (once)`}
        </button>
        {card.phase !== "review" && card.phase !== "planning" && (
          <button onClick={() => dispatch({ type: "approve", id: card.id, scope: "card" })} className="rounded-md border border-stone-300 bg-white px-3 py-1.5 text-sm hover:bg-stone-100">
            Approve for this card
          </button>
        )}
        <input value={note} onChange={(e) => setNote(e.target.value)} placeholder="Note to the agent" className="min-w-40 flex-1 rounded-md border border-stone-300 bg-white px-2 py-1.5 text-sm" />
        <button onClick={() => { dispatch({ type: "deny", id: card.id, note }); setNote(""); }} className="rounded-md border border-red-300 bg-white px-3 py-1.5 text-sm text-red-700 hover:bg-red-50">
          Deny
        </button>
      </div>
    </div>
  );
}

export function Capture({ big }: { big?: boolean }) {
  const { dispatch } = useStore();
  const [v, setV] = useState("");
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (!v.trim()) return;
        dispatch({ type: "capture", title: v.trim() });
        setV("");
      }}
      className="flex w-full gap-2"
    >
      <input
        value={v}
        onChange={(e) => setV(e.target.value)}
        placeholder="Add a thought and press Enter"
        className={`flex-1 rounded-md border border-stone-300 bg-white px-3 ${big ? "py-3 text-base" : "py-1.5 text-sm"}`}
      />
      <button className="rounded-md bg-stone-900 px-3 text-sm font-medium text-white">Add</button>
    </form>
  );
}

export function Comment({ card }: { card: Card }) {
  const { dispatch } = useStore();
  const [v, setV] = useState("");
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (!v.trim()) return;
        dispatch({ type: "comment", id: card.id, text: v.trim() });
        setV("");
      }}
      className="flex gap-2"
    >
      <input value={v} onChange={(e) => setV(e.target.value)} placeholder="Add an update or instruction" className="flex-1 rounded-md border border-stone-300 bg-white px-2 py-1.5 text-sm" />
      <button className="rounded-md border border-stone-300 bg-white px-3 text-sm hover:bg-stone-100">Send</button>
    </form>
  );
}

export function CardDetail({ card, onBack }: { card: Card; onBack?: () => void }) {
  const { cards } = useStore();
  return (
    <div className="space-y-4">
      {onBack && <button onClick={onBack} className="text-sm text-stone-500 hover:underline">&larr; Back to board</button>}
      <div>
        <div className="flex items-center gap-3">
          <h2 className="text-xl font-semibold">{card.title}</h2>
          <StatusPill status={card.status} />
        </div>
        <p className="mt-1 text-xs uppercase tracking-wide text-stone-500">
          {card.kind} &middot; {card.phase}{card.spec ? ` · ${card.spec}` : ""}{card.pr ? ` · PR ${card.pr}` : ""}{card.proofKinds ? ` · proof: ${card.proofKinds.join(", ")}` : ""}
        </p>
      </div>
      <ApproveBar card={card} />
      {card.tickets && (
        <div>
          <h3 className="mb-1 text-sm font-semibold">Tickets in this pull request</h3>
          <ul className="list-disc pl-5 text-sm">{card.tickets.map((id) => <li key={id}>{cards.find((c) => c.id === id)?.title}</li>)}</ul>
        </div>
      )}
      {card.criteria && (
        <div>
          <h3 className="mb-1 text-sm font-semibold">Acceptance criteria</h3>
          <Criteria card={card} />
        </div>
      )}
      <div>
        <h3 className="mb-1 text-sm font-semibold">Timeline</h3>
        <Timeline card={card} />
      </div>
      <Comment card={card} />
    </div>
  );
}
