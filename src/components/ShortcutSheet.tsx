import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Kbd } from "@/components/ui/kbd";
import { useUi } from "@/lib/ui";

const GROUPS: { label: string; rows: { keys: string[]; text: string }[] }[] = [
  {
    label: "Go to",
    rows: [
      { keys: ["g", "r"], text: "Morning review" },
      { keys: ["g", "k"], text: "Kanban" },
      { keys: ["g", "s"], text: "Specs" },
      { keys: ["g", "a"], text: "Activity" },
      { keys: ["g", "t"], text: "Retro" },
    ],
  },
  {
    label: "Cards",
    rows: [
      { keys: ["j"], text: "Next card in the list" },
      { keys: ["k"], text: "Previous card in the list" },
      { keys: ["Enter"], text: "Open the selected card" },
      { keys: ["y"], text: "Approve the selected plan or action" },
      { keys: ["d"], text: "Deny it with a note" },
      { keys: ["p"], text: "Promote the selected idea" },
      { keys: ["Esc"], text: "Close the card, or clear the selection" },
    ],
  },
  {
    label: "Anywhere",
    rows: [
      { keys: ["⌘", "K"], text: "Search and commands" },
      { keys: ["c"], text: "Capture an idea" },
      { keys: ["a"], text: "Show or hide Run activity" },
      { keys: ["?"], text: "This sheet" },
    ],
  },
];

/** The shortcut sheet, opened with ? or from the palette. */
export function ShortcutSheet() {
  const { sheetOpen, setSheetOpen } = useUi();
  return (
    <Dialog open={sheetOpen} onOpenChange={setSheetOpen}>
      <DialogContent className="max-w-lg">
        <DialogTitle>Keyboard shortcuts</DialogTitle>
        <DialogDescription>Single keys work when you are not typing in a field.</DialogDescription>
        <div className="grid gap-5 sm:grid-cols-2">
          {GROUPS.map((g) => (
            <section key={g.label} aria-label={g.label}>
              <h3 className="mb-2 font-mono text-xs uppercase tracking-widest text-muted-foreground">{g.label}</h3>
              <dl className="flex flex-col gap-1.5">
                {g.rows.map((r) => (
                  <div key={r.text} className="flex items-center justify-between gap-3 text-sm">
                    <dt>{r.text}</dt>
                    <dd className="flex gap-1">
                      {r.keys.map((k) => (
                        <Kbd key={k}>{k}</Kbd>
                      ))}
                    </dd>
                  </div>
                ))}
              </dl>
            </section>
          ))}
        </div>
      </DialogContent>
    </Dialog>
  );
}
