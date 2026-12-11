import { invoke } from "@tauri-apps/api/core";
import { toast } from "sonner";

/**
 * The app's webview does not follow links out. Send every web link to the machine's default
 * browser instead. In a plain browser nothing is installed: links already work there.
 */
export function openLinksInBrowser() {
  if (!("__TAURI_INTERNALS__" in window)) return;
  const handle = (e: MouseEvent) => {
    if (e.defaultPrevented) return;
    const link = (e.target as Element | null)?.closest?.("a[href]") as HTMLAnchorElement | null;
    // The app's own pages are hash links on its own origin.
    if (!link || !/^https?:$/.test(link.protocol) || link.origin === window.location.origin) return;
    e.preventDefault();
    invoke("open_link", { url: link.href }).catch((error) =>
      toast.error("Could not open the link", { description: `${String(error)} The address is ${link.href}` }),
    );
  };
  document.addEventListener("click", handle);
  // Middle click.
  document.addEventListener("auxclick", (e) => e.button === 1 && handle(e));
}
