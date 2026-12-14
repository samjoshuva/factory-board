import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { IconButton } from "@/components/ui/icon-button";
import { cn } from "@/lib/utils";

type Picture = { src: string; label: string };

/** The pictures you can page through from one: those showing in the same dialog (or page), in reading order. */
function around(trigger: HTMLElement): { pictures: Picture[]; at: number } {
  const scope = trigger.closest('[role="dialog"]') ?? document.body;
  const shown = [...scope.querySelectorAll<HTMLElement>("[data-picture]")].filter((el) => el.getClientRects().length > 0);
  return {
    pictures: shown.map((el) => ({ src: el.dataset.picture!, label: el.dataset.label! })),
    at: Math.max(0, shown.indexOf(trigger)),
  };
}

/**
 * A picture's trigger; clicking it shows the picture at full size, over the card, inside the app.
 * The viewer is a horizontal strip: swipe, scroll sideways, or use the arrows and arrow keys.
 */
export function ImageViewer({ src, label, className, children }: { src: string; label: string; className?: string; children: ReactNode }) {
  const [shown, setShown] = useState<{ pictures: Picture[]; start: number } | null>(null);
  const [at, setAt] = useState(0);
  const strip = useRef<HTMLDivElement | null>(null);
  const start = shown?.start ?? 0;
  // Opens on the picture that was clicked, with no sliding to get there.
  const mount = useCallback(
    (el: HTMLDivElement | null) => {
      strip.current = el;
      el?.scrollTo({ left: start * el.clientWidth, behavior: "instant" });
    },
    [start],
  );
  // The arrows slide to the neighbour; a thumbnail jumps, with nothing in between to watch.
  const go = (to: number, behavior?: ScrollBehavior) => {
    const el = strip.current;
    if (el) el.scrollTo({ left: to * el.clientWidth, behavior });
  };
  // The thumbnail of the picture on screen stays in sight.
  const thumbs = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    thumbs.current?.children[at]?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [at]);
  const count = shown?.pictures.length ?? 0;
  const current = shown?.pictures[at];

  return (
    <>
      <button
        type="button"
        data-picture={src}
        data-label={label}
        aria-label={`Open full size: ${label}`}
        onClick={(e) => {
          // A picture inside a link opens the picture, not the link.
          e.preventDefault();
          const found = around(e.currentTarget);
          setAt(found.at);
          setShown({ pictures: found.pictures, start: found.at });
        }}
        className={cn("ring-offset-background focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2", className)}
      >
        {children}
      </button>
      <Dialog open={shown !== null} onOpenChange={(open) => !open && setShown(null)}>
        <DialogContent
          className="flex h-[calc(100vh-var(--titlebar)-1.5rem)] w-[96vw] max-w-[1600px] flex-col gap-3 p-4 max-[768px]:max-w-none"
          onKeyDown={(e) => {
            if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
            e.preventDefault();
            go(at + (e.key === "ArrowLeft" ? -1 : 1));
          }}
        >
          <DialogTitle className="break-words pr-10 leading-snug">
            {current?.label}
            {count > 1 && <span className="ml-2 font-mono text-xs font-normal tabular-nums text-muted-foreground">{at + 1} of {count}</span>}
          </DialogTitle>
          <DialogDescription className="sr-only">The picture at full size. Left and right arrows move between pictures. Escape goes back.</DialogDescription>
          <div className="relative min-h-0 flex-1">
            <div
              ref={mount}
              onScroll={(e) => {
                const el = e.currentTarget;
                if (el.clientWidth) setAt(Math.round(el.scrollLeft / el.clientWidth));
              }}
              className="flex h-full snap-x snap-mandatory overflow-x-auto overflow-y-hidden rounded-md border bg-muted [scrollbar-width:none] motion-safe:scroll-smooth"
            >
              {shown?.pictures.map((p, i) => (
                <Slide key={`${i} ${p.src}`} {...p} />
              ))}
            </div>
            {count > 1 && (
              <>
                <IconButton label="Previous picture" variant="outline" className="absolute left-2 top-1/2 -translate-y-1/2 rounded-full bg-background shadow-lg" disabled={at === 0} onClick={() => go(at - 1)}>
                  <ChevronLeft />
                </IconButton>
                <IconButton label="Next picture" variant="outline" className="absolute right-2 top-1/2 -translate-y-1/2 rounded-full bg-background shadow-lg" disabled={at === count - 1} onClick={() => go(at + 1)}>
                  <ChevronRight />
                </IconButton>
              </>
            )}
          </div>
          {count > 1 && (
            <div ref={thumbs} aria-label="All pictures" role="group" className="flex shrink-0 gap-2 overflow-x-auto p-1 [justify-content:safe_center]">
              {shown?.pictures.map((p, i) => (
                <button
                  key={`${i} ${p.src}`}
                  type="button"
                  aria-label={`Show ${p.label}`}
                  aria-current={i === at}
                  title={p.label}
                  onClick={() => go(i, "instant")}
                  className={cn(
                    "h-14 w-24 shrink-0 overflow-hidden rounded-md border bg-muted ring-offset-background transition-opacity focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
                    i === at ? "ring-2 ring-ring ring-offset-1" : "opacity-60 hover:opacity-100",
                  )}
                >
                  <img src={p.src} alt="" loading="lazy" className="size-full object-cover object-top" />
                </button>
              ))}
            </div>
          )}
        </DialogContent>
      </Dialog>
    </>
  );
}

/** One picture, a full strip wide: fitted whole, or at its own size to read the detail. */
function Slide({ src, label }: Picture) {
  const [failed, setFailed] = useState(false);
  const [zoomed, setZoomed] = useState(false);
  return (
    <div className={cn("h-full w-full shrink-0 snap-center p-3", zoomed ? "overflow-auto" : "overflow-hidden")}>
      {failed ? (
        <p className="text-sm text-muted-foreground">
          This picture could not be loaded here.{" "}
          {/^https?:/i.test(src) && (
            <a href={src} target="_blank" rel="noreferrer" className="text-link underline underline-offset-2">
              Open it in the browser
            </a>
          )}
        </p>
      ) : (
        <button
          type="button"
          aria-label={zoomed ? "Fit to the window" : "Show at actual size"}
          onClick={() => setZoomed((z) => !z)}
          className={cn(
            "flex focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
            zoomed ? "min-h-full w-max min-w-full cursor-zoom-out items-start justify-center" : "size-full cursor-zoom-in items-center justify-center",
          )}
        >
          <img src={src} alt={label} loading="lazy" onError={() => setFailed(true)} className={zoomed ? "max-w-none shrink-0" : "max-h-full max-w-full object-contain"} />
        </button>
      )}
    </div>
  );
}
