import { useState } from "react";
import { Check, KeyRound, Trash2 } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { engine, type SecretStatus } from "@/lib/engine";

/**
 * The secrets a delivery names. A person types a value once; it goes to the operating system's
 * keychain and is never shown again, only replaced or removed. `onChange` runs after any change so
 * the caller reads the list again.
 */
export function SecretFields({ folder, secrets, onChange }: { folder: string; secrets: SecretStatus[]; onChange: () => void }) {
  return (
    <div className="flex flex-col gap-2">
      {secrets.map((s) => (
        <SecretField key={s.name} folder={folder} secret={s} onChange={onChange} />
      ))}
    </div>
  );
}

function SecretField({ folder, secret, onChange }: { folder: string; secret: SecretStatus; onChange: () => void }) {
  const [value, setValue] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const entering = !secret.stored || editing;

  const run = (action: () => Promise<unknown>, after?: () => void) =>
    action().then(
      () => {
        setError(null);
        setValue("");
        after?.();
        onChange();
      },
      (e) => setError(e instanceof Error ? e.message : String(e)),
    );

  return (
    <div className="flex flex-col gap-1">
      <div className="flex flex-wrap items-center gap-2">
        <KeyRound className="size-3.5 shrink-0 text-muted-foreground" aria-hidden />
        <code className="rounded-md bg-muted px-2 py-1 font-mono text-xs">{secret.name}</code>
        {secret.stored ? (
          <Badge variant="secondary" className="gap-1">
            <Check className="size-3" aria-hidden /> In the keychain
          </Badge>
        ) : (
          <Badge variant="outline">Not stored</Badge>
        )}
        {secret.stored && !editing && (
          <>
            <Button size="sm" variant="outline" onClick={() => setEditing(true)}>
              Replace
            </Button>
            <Button size="sm" variant="ghost" onClick={() => void run(() => engine.removeSecret(folder, secret.name))}>
              <Trash2 /> Remove
            </Button>
          </>
        )}
      </div>
      {entering && (
        <form
          className="flex items-center gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            void run(() => engine.setSecret(folder, secret.name, value), () => setEditing(false));
          }}
        >
          <Input
            type="password"
            autoComplete="off"
            aria-label={`Value of ${secret.name}`}
            placeholder="Value, kept in the keychain"
            value={value}
            onChange={(e) => setValue(e.target.value)}
            className="h-8 flex-1 font-mono text-xs"
          />
          <Button size="sm" type="submit" disabled={!value.trim()}>
            Save
          </Button>
          {editing && (
            <Button size="sm" type="button" variant="ghost" onClick={() => setEditing(false)}>
              Cancel
            </Button>
          )}
        </form>
      )}
      {error && (
        <p role="alert" className="text-xs text-status-danger-fg">
          {error}
        </p>
      )}
    </div>
  );
}
