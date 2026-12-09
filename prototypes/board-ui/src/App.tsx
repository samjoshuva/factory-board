// PROTOTYPE: three structurally different Board UIs on one route, switched by ?variant=A|B|C.
// Question: what should the founder's board look like for capturing, approving and following work?
import { useEffect, useState } from "react";
import { StoreProvider } from "./store";
import { VariantA } from "./variants/A";
import { VariantB } from "./variants/B";
import { VariantC } from "./variants/C";

const VARIANTS = [
  { key: "A", name: "Kanban board", C: VariantA },
  { key: "B", name: "Morning review", C: VariantB },
  { key: "C", name: "Spec rows", C: VariantC },
];

function currentKey() {
  return new URLSearchParams(location.search).get("variant") ?? "A";
}

export function App() {
  const [key, setKey] = useState(currentKey());
  const idx = Math.max(0, VARIANTS.findIndex((v) => v.key === key));
  const go = (i: number) => {
    const k = VARIANTS[(i + VARIANTS.length) % VARIANTS.length].key;
    const u = new URL(location.href);
    u.searchParams.set("variant", k);
    history.replaceState(null, "", u);
    setKey(k);
  };
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement;
      if (["INPUT", "TEXTAREA"].includes(el.tagName) || el.isContentEditable) return;
      if (e.key === "ArrowLeft") go(idx - 1);
      if (e.key === "ArrowRight") go(idx + 1);
    };
    addEventListener("keydown", h);
    return () => removeEventListener("keydown", h);
  });
  const V = VARIANTS[idx];
  return (
    <StoreProvider>
      <V.C />
      <div className="fixed bottom-4 left-1/2 z-50 flex -translate-x-1/2 items-center gap-3 rounded-full bg-black px-4 py-2 text-sm text-white shadow-lg">
        <button onClick={() => go(idx - 1)} aria-label="Previous variant">&larr;</button>
        <span>{V.key} ({V.name})</span>
        <button onClick={() => go(idx + 1)} aria-label="Next variant">&rarr;</button>
      </div>
    </StoreProvider>
  );
}
