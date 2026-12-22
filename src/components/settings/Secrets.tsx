import { useCallback, useEffect, useState } from "react";
import { ArrowRight, KeyRound } from "lucide-react";
import { Button } from "@/components/ui/button";
import { ErrorState } from "@/components/card-bits";
import { SecretFields } from "@/components/SecretFields";
import { SettingsSection } from "@/components/settings/SettingsSection";
import { engine, type SecretStatus } from "@/lib/engine";
import { message } from "@/lib/message";
import { repoForRun, useRepoFolder } from "@/lib/repoFolder";
import { navigate, openSettings } from "@/lib/route";

/** Every secret a delivery names, stored or not, in one place. */
export function Secrets() {
  useRepoFolder();
  const folder = repoForRun();
  const [secrets, setSecrets] = useState<SecretStatus[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    if (!folder) return setSecrets([]);
    try {
      setSecrets(await engine.secrets(folder));
      setError(null);
    } catch (e) {
      setError(message(e));
    }
  }, [folder]);
  useEffect(() => {
    void load();
  }, [load]);

  return (
    <SettingsSection
      title="Secrets"
      intro="Values your delivery commands need, such as a publishing token. A Blueprint names them. They are kept in your system's password store, given only to the approved delivery command, never to an agent, and never shown again."
    >
      {error && !secrets ? (
        <ErrorState message={error} onRetry={() => void load()} />
      ) : !secrets ? (
        <p role="status" className="text-sm text-muted-foreground">Reading the Blueprints</p>
      ) : !folder ? (
        <div className="flex flex-col items-start gap-3">
          <p className="text-sm">Connect a Project first: its Blueprints say which secrets are needed.</p>
          <Button onClick={() => openSettings("project")}>Connect a project</Button>
        </div>
      ) : secrets.length === 0 ? (
        <div className="flex flex-col items-start gap-3">
          <p className="flex items-center gap-2 text-sm font-medium">
            <KeyRound className="size-4 text-muted-foreground" aria-hidden /> No Blueprint in this Project asks for a secret.
          </p>
          <p className="max-w-[65ch] text-sm text-muted-foreground">To use one, say in Blueprint which delivery step needs it.</p>
          <Button variant="outline" onClick={() => navigate("blueprints")}>
            Blueprint <ArrowRight aria-hidden />
          </Button>
        </div>
      ) : (
        <SecretFields folder={folder} secrets={secrets} onChange={() => void load()} />
      )}
    </SettingsSection>
  );
}
