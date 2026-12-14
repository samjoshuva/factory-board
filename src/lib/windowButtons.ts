import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isDemo } from "@/lib/engine";

const mac = !isDemo && navigator.userAgent.includes("Mac OS X");

/** Whether the Mac window buttons sit over the page. They go away in full screen. */
export function useWindowButtons(): boolean {
  const [shown, setShown] = useState(mac);
  useEffect(() => {
    if (!mac) return;
    const w = getCurrentWindow();
    const read = () => void w.isFullscreen().then((full) => setShown(!full)).catch(() => undefined);
    read();
    const off = w.onResized(read);
    return () => void off.then((stop) => stop());
  }, []);
  return shown;
}
