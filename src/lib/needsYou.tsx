import { useEffect, useRef } from "react";
import { toast } from "sonner";
import { useBoard } from "@/lib/board";
import { cardRef, onNeedsYou } from "@/lib/engine";
import { openCard } from "@/lib/route";

/**
 * Raises a toast with an Open action when a card newly needs the founder. It listens to the
 * engine's `needs_you` run-events inside the Tauri shell; the demo backend simulates the same.
 */
export function NeedsYouNotices() {
  const { refresh, cardById } = useBoard();
  const titles = useRef(cardById);
  titles.current = cardById;

  useEffect(
    () =>
      onNeedsYou((n) => {
        const title = titles.current(n.card)?.title;
        toast(`${cardRef(n.card)} needs you`, {
          description: title ? `${title}. ${n.reason}` : n.reason,
          action: { label: "Open", onClick: () => openCard(n.card) },
        });
        void refresh(true);
      }),
    [refresh],
  );

  return null;
}
