import { useEffect, useState } from "react";
import { onUpdateStatus, updates, type UpdateView } from "@/lib/engine";

/** The app's own update state: read once, pushed after every check and install step, and read again while a notice is up (work starts and ends without a push). */
export function useUpdates(): UpdateView | null {
  const [view, setView] = useState<UpdateView | null>(null);
  const offered = view?.available != null && !view.available.declined;
  useEffect(() => {
    let live = true;
    const read = () => void updates.status().then((s) => live && setView(s), () => {});
    read();
    const off = onUpdateStatus((s) => live && setView(s));
    window.addEventListener("focus", read);
    return () => {
      live = false;
      off();
      window.removeEventListener("focus", read);
    };
  }, []);
  useEffect(() => {
    if (!offered) return;
    const id = setInterval(() => void updates.status().then(setView, () => {}), 10_000);
    return () => clearInterval(id);
  }, [offered]);
  return view;
}
