import { useEffect, useRef, useState } from "react";
import { Loader2, Pencil, Square } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { Problems } from "@/components/WaySummary";
import { factories, onSetup, type DraftView, type FactoryCommand } from "@/lib/engine";
import { message } from "@/lib/message";

const EXAMPLE =
  "For example: I write down what I want in a sentence or two. Plan anything bigger than a small fix and show me the plan first. Build it with tests. It is done when the tests and the build pass. Work for the API goes to the API, work for the screens goes to the UI.";

/** What was typed and not sent yet, so leaving the step loses nothing. */
let typed = "";

/**
 * Say how you work in your own words. An agent reads every Codebase, read-only, and drafts the
 * Blueprint, the Orchestrator's instructions and a Codebase file for each Codebase that has none.
 * The drafted files and commands are read in full on the last step; nothing is written before Create.
 */
export function BlueprintWords({ view, busy, act }: { view: DraftView; busy: boolean; act: (...commands: FactoryCommand[]) => Promise<boolean> }) {
  const setup = view.setup;
  const drafting = setup?.state === "drafting";
  const [words, setWords] = useState(typed || setup?.asked || "");
  const [change, setChange] = useState("");
  const [progress, setProgress] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);

  // Progress arrives while the agent works; the end is a change worth reading the draft again for.
  const reread = useRef(act);
  reread.current = act;
  useEffect(
    () =>
      onSetup((news) => {
        if (news.type === "progress") setProgress((p) => [...p, news.text]);
        else {
          setStopping(false);
          void reread.current();
        }
      }),
    [],
  );

  const send = async (text: string, clear: () => void) => {
    setError(null);
    setProgress([]);
    try {
      await factories.draftSetup(text);
      clear();
      await act();
    } catch (e) {
      setError(message(e));
    }
  };

  const steps = view.way?.outline.blueprints[0]?.steps ?? [];
  const ready = !!setup && setup.state !== "drafting" && view.files.length > 0;

  return (
    <section aria-labelledby="words-title" className="flex flex-col gap-3">
      <h2 id="words-title" className="flex items-center gap-2 text-sm font-medium">
        <Pencil aria-hidden className="size-4 text-muted-foreground" /> Or say how you work in your own words
      </h2>
      {error && <Problems title="That could not start" problems={[error]} />}
      {drafting && setup ? (
        <Card className="flex flex-col gap-3 px-4 py-3 text-sm">
          <div className="flex items-center gap-2">
            <Loader2 aria-hidden className="size-3.5 animate-spin motion-reduce:animate-none" />
            <span className="flex-1">Claude Code is reading every Codebase. It writes nothing to them. You can leave this step; the draft waits here.</span>
            <Button
              size="sm"
              variant="outline"
              disabled={stopping}
              onClick={() => {
                setStopping(true);
                void factories.stopSetup().then(() => act(), () => act());
              }}
            >
              <Square /> {stopping ? "Stopping" : "Stop"}
            </Button>
          </div>
          <div>
            <p className="font-mono text-xs uppercase tracking-widest text-muted-foreground">You asked</p>
            <p className="whitespace-pre-line">{setup.asked}</p>
          </div>
          <ul aria-live="polite" aria-label="Progress" className="flex min-h-20 flex-col gap-1 border-t pt-3 text-muted-foreground">
            {progress.length === 0 && <li>Starting Claude Code</li>}
            {progress.map((line, i) => (
              <li key={`${i}-${line}`} className={i === progress.length - 1 ? "text-foreground" : undefined}>
                {line}
              </li>
            ))}
          </ul>
        </Card>
      ) : (
        <>
          {setup?.state === "failed" && setup.failure && (
            <Problems title="The last draft did not finish, so nothing changed" problems={[setup.failure]}>
              {setup.asked && (
                <Button size="sm" variant="outline" className="mt-2" disabled={busy} onClick={() => void send(setup.asked!, () => undefined)}>
                  Try again
                </Button>
              )}
            </Problems>
          )}
          {ready && setup && (
            <Card className="flex flex-col gap-3 px-4 py-3 text-sm">
              <div>
                <p className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Claude Code says</p>
                <p className="whitespace-pre-line">{setup.summary}</p>
              </div>
              {steps.length > 0 && (
                <div className="flex flex-col gap-1.5">
                  <p className="font-mono text-xs uppercase tracking-widest text-muted-foreground">Read from the drafted files</p>
                  <span className="flex flex-wrap gap-1.5">
                    {steps.map(({ step }) => (
                      <Badge key={step.name} variant="outline" className="font-normal">
                        {step.name}
                      </Badge>
                    ))}
                  </span>
                </div>
              )}
              <p className="text-muted-foreground">
                {view.files.length} {view.files.length === 1 ? "file is" : "files are"} drafted, with each command they run. You read them in full on the last step. A Codebase file you already have is left alone unless you ask for a change.
              </p>
            </Card>
          )}
          <div className="flex flex-col gap-1.5">
            <Label htmlFor={ready ? "words-change" : "words-how"}>{ready ? "What is wrong with it?" : "How do you work?"}</Label>
            <Textarea
              id={ready ? "words-change" : "words-how"}
              rows={ready ? 3 : 5}
              value={ready ? change : words}
              placeholder={ready ? "For example: also run the end-to-end tests before anything is delivered." : EXAMPLE}
              onChange={(e) => {
                if (ready) setChange(e.target.value);
                else {
                  typed = e.target.value;
                  setWords(e.target.value);
                }
              }}
            />
            <div>
              <Button
                variant="outline"
                disabled={busy || !(ready ? change : words).trim()}
                onClick={() => void send(ready ? change : words, () => (ready ? setChange("") : undefined))}
              >
                {ready ? "Draft again" : "Draft it"}
              </Button>
            </div>
          </div>
        </>
      )}
    </section>
  );
}
