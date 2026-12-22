import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { SecretFields } from "@/components/SecretFields";
import { engine, type SecretStatus } from "@/lib/engine";
import { repoForRun } from "@/lib/repoFolder";

type Ask = { folder: string; resolve: () => void };
let open: ((ask: Ask) => void) | null = null;

/**
 * Before a card is delivered, ask for any secret a Blueprint names that is not in the keychain yet.
 * Resolves when the person is done or chooses to go on without: the engine has the last word and
 * refuses the delivery, saying which secret is missing, if one that the card needs is still not stored.
 */
export async function askForDeliverySecrets(): Promise<void> {
  const folder = repoForRun();
  if (!folder || !open) return;
  const missing = await engine.secrets(folder).then((all) => all.filter((s) => !s.stored), () => []);
  if (missing.length === 0) return;
  await new Promise<void>((resolve) => open?.({ folder, resolve }));
}

/** Mount once. Shows the missing secrets of a delivery and lets a person enter them. */
export function DeliverySecretsDialog() {
  const [ask, setAsk] = useState<Ask | null>(null);
  const [secrets, setSecrets] = useState<SecretStatus[]>([]);

  useEffect(() => {
    open = setAsk;
    return () => {
      open = null;
    };
  }, []);

  const read = (folder: string) => engine.secrets(folder).then(setSecrets, () => setSecrets([]));
  useEffect(() => {
    if (ask) void read(ask.folder);
  }, [ask]);

  const close = () => {
    ask?.resolve();
    setAsk(null);
  };
  const waiting = secrets.filter((s) => !s.stored);

  return (
    <Dialog open={ask !== null} onOpenChange={(o) => !o && close()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Enter the secrets this delivery uses</DialogTitle>
          <DialogDescription>
            The Blueprint names them. They are kept in your system's password store, given only to the approved delivery command, and never shown again.
          </DialogDescription>
        </DialogHeader>
        {ask && <SecretFields folder={ask.folder} secrets={secrets} onChange={() => void read(ask.folder)} />}
        <DialogFooter>
          <Button variant={waiting.length === 0 ? "default" : "outline"} onClick={close}>
            {waiting.length === 0 ? "Deliver" : "Go on without"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
