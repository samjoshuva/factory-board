import { useEffect, useState } from "react";
import { ExternalLink, Loader2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Textarea } from "@/components/ui/textarea";
import { feedback, type FeedbackIssue, type FeedbackKind } from "@/lib/engine";
import { message as words } from "@/lib/message";
import { useUi } from "@/lib/ui";

const KINDS: { value: FeedbackKind; name: string }[] = [
  { value: "bug", name: "Something is wrong" },
  { value: "idea", name: "An idea" },
  { value: "other", name: "Something else" },
];

type Phase = { name: "write" } | { name: "check"; issue: FeedbackIssue } | { name: "sent"; url: string };

/**
 * Send feedback about Factory. It becomes an issue on Factory's public repo, filed with your own
 * GitHub sign-in, so the dialog shows exactly what will be posted before anything leaves.
 */
export function FeedbackDialog() {
  const { feedbackOpen, setFeedbackOpen } = useUi();
  const [kind, setKind] = useState<FeedbackKind>("bug");
  const [text, setText] = useState("");
  const [phase, setPhase] = useState<Phase>({ name: "write" });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (feedbackOpen) return;
    // Closed: the next time starts clean, except what a failure left to retry.
    setPhase((p) => (p.name === "sent" ? { name: "write" } : p));
    setError(null);
  }, [feedbackOpen]);

  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await work();
    } catch (e) {
      setError(words(e));
    } finally {
      setBusy(false);
    }
  };

  const check = () =>
    run(async () => {
      setPhase({ name: "check", issue: await feedback.preview(kind, text) });
    });
  const send = () =>
    run(async () => {
      const url = await feedback.send(kind, text);
      setText("");
      setPhase({ name: "sent", url });
    });

  return (
    <Dialog open={feedbackOpen} onOpenChange={setFeedbackOpen}>
      <DialogContent className="max-h-[90vh] max-w-md overflow-y-auto">
        <DialogHeader>
          <DialogTitle>Send feedback</DialogTitle>
          <DialogDescription>
            It is posted as an issue on Factory&apos;s public repo, as you, with your GitHub sign-in. Do not put anything private in it.
          </DialogDescription>
        </DialogHeader>

        {phase.name === "sent" ? (
          <div className="flex flex-col gap-3 py-2 text-sm" role="status">
            <p>Thanks. Your feedback was filed.</p>
            <a href={phase.url} target="_blank" rel="noreferrer" className="inline-flex w-fit items-center gap-1 underline underline-offset-4">
              See the issue <ExternalLink className="size-3.5" aria-hidden />
            </a>
          </div>
        ) : phase.name === "check" ? (
          <div className="flex flex-col gap-2">
            <p className="text-sm text-muted-foreground">This is what will be posted on {phase.issue.repo}.</p>
            <div className="flex max-h-64 flex-col gap-2 overflow-y-auto rounded-md border bg-muted p-3 text-sm">
              <p className="font-medium">{phase.issue.title}</p>
              <p className="whitespace-pre-wrap text-muted-foreground">{phase.issue.body}</p>
            </div>
          </div>
        ) : (
          <div className="flex flex-col gap-4">
            <RadioGroup value={kind} onValueChange={(v) => setKind(v as FeedbackKind)} aria-label="What is it" className="flex flex-wrap gap-x-4 gap-y-2">
              {KINDS.map((k) => (
                <div key={k.value} className="flex items-center gap-2">
                  <RadioGroupItem value={k.value} id={`feedback-${k.value}`} />
                  <Label htmlFor={`feedback-${k.value}`} className="font-normal">
                    {k.name}
                  </Label>
                </div>
              ))}
            </RadioGroup>
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="feedback-text">What happened, or what would you like?</Label>
              <Textarea id="feedback-text" value={text} onChange={(e) => setText(e.target.value)} rows={6} maxLength={2000} placeholder="The more exact, the faster it is fixed." />
              <p className="text-right text-xs text-muted-foreground">{text.trim().length} / 2000</p>
            </div>
          </div>
        )}

        {error && (
          <div role="alert" className="rounded-md border border-status-danger-border bg-status-danger-muted px-2.5 py-2 text-xs text-status-danger-fg">
            {error}
          </div>
        )}

        <DialogFooter>
          {phase.name === "sent" ? (
            <Button onClick={() => setFeedbackOpen(false)}>Close</Button>
          ) : phase.name === "check" ? (
            <>
              <Button variant="ghost" disabled={busy} onClick={() => setPhase({ name: "write" })}>
                Edit
              </Button>
              <Button disabled={busy} onClick={() => void send()}>
                {busy && <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden />}
                Send
              </Button>
            </>
          ) : (
            <>
              <Button variant="ghost" onClick={() => setFeedbackOpen(false)}>
                Cancel
              </Button>
              <Button disabled={busy || text.trim().length < 10} onClick={() => void check()}>
                {busy && <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden />}
                Review
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
