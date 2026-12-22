import { MessageSquarePlus } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Kbd } from "@/components/ui/kbd";
import { modKey } from "@/lib/platform";
import { useUi } from "@/lib/ui";

const GROUPS: { label: string; rows: { keys: string[]; text: string }[] }[] = [
  {
    label: "Go to",
    rows: [
      { keys: ["g", "r"], text: "Morning review" },
      { keys: ["g", "k"], text: "Board" },
      { keys: ["g", "s"], text: "Specs" },
      { keys: ["g", "a"], text: "Activity" },
      { keys: ["g", "t"], text: "Retro" },
      { keys: ["g", "w"], text: "Blueprint" },
      { keys: ["g", ","], text: "Settings" },
      { keys: ["g", "p"], text: "Settings: project file" },
      { keys: ["g", "o"], text: "Settings: Orchestrator" },
      { keys: ["g", "l"], text: "Settings: skills" },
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
      { keys: [modKey, "K"], text: "Search and commands" },
      { keys: ["c"], text: "Add work" },
      { keys: ["/"], text: "Say what to change, on Blueprint" },
      { keys: ["a"], text: "Show or hide Run activity" },
      { keys: ["?"], text: "This sheet" },
    ],
  },
];

const WORDS = [
  ["Gate", "A move only you can approve."],
  ["Proof", "The before-and-after screenshots or numbers that show what a Ticket changed."],
  ["Check", "A command the project runs as part of done."],
  ["Spec", "A larger piece of work, shown as the progress of its Tickets."],
  ["Needs you", "The card cannot go on until you decide or do something."],
];

/** The shortcut sheet, opened with ? or from the palette. */
export function ShortcutSheet() {
  const { sheetOpen, setSheetOpen, setFeedbackOpen } = useUi();
  return (
    <Dialog open={sheetOpen} onOpenChange={setSheetOpen}>
      <DialogContent className="max-h-[90vh] max-w-lg overflow-y-auto">
        <DialogTitle>Help</DialogTitle>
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
        <section aria-label="Words">
          <h3 className="mb-2 font-mono text-xs uppercase tracking-widest text-muted-foreground">Words</h3>
          <dl className="flex flex-col gap-1.5 text-sm">
            {WORDS.map(([word, meaning]) => (
              <div key={word}>
                <dt className="inline font-medium">{word}. </dt>
                <dd className="inline text-muted-foreground">{meaning}</dd>
              </div>
            ))}
          </dl>
        </section>
        <div className="flex items-center justify-between gap-3 border-t pt-3">
          <p className="text-sm text-muted-foreground">Found a bug, or want something changed?</p>
          <Button
            variant="outline"
            size="sm"
            onClick={() => {
              setSheetOpen(false);
              setFeedbackOpen(true);
            }}
          >
            <MessageSquarePlus aria-hidden /> Send feedback
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
