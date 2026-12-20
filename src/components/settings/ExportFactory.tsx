import { useEffect, useState } from "react";
import { Copy, Download, Share2 } from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Textarea } from "@/components/ui/textarea";
import { factories } from "@/lib/engine";
import { message } from "@/lib/message";

/** The Factory as one Bundle file to hand to someone else. They read every part of it before anything is added. */
export function ExportFactory() {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    setText(null);
    setError(null);
    if (open) factories.exportFactory().then(setText, (e) => setError(message(e)));
  }, [open]);
  const files = [...(text ?? "").matchAll(/^=== file: (.+) ===$/gm)].map((m) => m[1]);
  const download = () => {
    const url = URL.createObjectURL(new Blob([text ?? ""], { type: "text/plain" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = "factory.bundle.txt";
    a.click();
    URL.revokeObjectURL(url);
  };
  return (
    <>
      <div className="flex flex-wrap items-center gap-3 rounded-md border bg-card px-3 py-2.5 shadow-card">
        <p className="min-w-0 flex-1 text-sm text-muted-foreground">
          One file with this Factory&apos;s name, Codebases, Source, Blueprint, skills and instructions. It holds no folders and no passwords.
        </p>
        <Button variant="outline" size="sm" onClick={() => setOpen(true)}>
          <Share2 aria-hidden /> Export as a Bundle
        </Button>
      </div>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>Export this Factory</DialogTitle>
            <DialogDescription>
              Read it before you send it. Whoever imports it reads every phase, command, skill and instruction first, and nothing is added until they accept.
            </DialogDescription>
          </DialogHeader>
          {error && <p role="alert" className="whitespace-pre-line text-sm text-status-danger-fg">{error}</p>}
          <ul className="flex flex-wrap gap-1.5" aria-label="Files in this Bundle">
            {files.map((f) => (
              <li key={f}>
                <Badge variant="outline" className="font-mono">{f}</Badge>
              </li>
            ))}
          </ul>
          <Textarea readOnly value={text ?? ""} className="h-64 font-mono text-xs" aria-label="Factory Bundle" />
          <DialogFooter>
            <Button variant="outline" disabled={!text} onClick={() => navigator.clipboard.writeText(text ?? "").then(() => toast.success("Copied"))}>
              <Copy aria-hidden /> Copy
            </Button>
            <Button disabled={!text} onClick={download}>
              <Download aria-hidden /> Save as file
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
