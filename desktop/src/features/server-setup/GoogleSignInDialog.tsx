import { useState } from "react";
import {
  Button,
  CodeBlock,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  InlineLink,
  Input,
  SecretField,
} from "@misty-ui/desktop";
import { openSystemExternalLink } from "@/shared/platform/openExternalLink";
import { ActionProgress } from "./ActionProgress";
import { serverWizard } from "./serverWizard";
import { useServerActionStore } from "./useServerActionStore";

const googleClientsUrl = "https://console.cloud.google.com/apis/credentials";

/** Adds Google sign-in to a server later. The secret goes straight to that server over SSH. */
export function GoogleSignInDialog({
  address,
  apiBase,
  onClose,
}: {
  address: string;
  apiBase: string;
  /** With true once Google sign-in is on. */
  onClose: (added: boolean) => void;
}) {
  const [clientId, setClientId] = useState("");
  const start = useServerActionStore((state) => state.start);
  const last = useServerActionStore((state) => state.runs[address]);
  const run = last?.action === "google" ? last : undefined;
  const add = async (secret: string) => {
    const id = clientId.trim();
    if (!id) throw new Error("Paste the client ID first.");
    const done = await start(address, "google", () => serverWizard.google(address, id, secret));
    if (!done?.ok) throw new Error("Google sign-in isn’t on yet.");
    onClose(true);
  };
  return (
    <Dialog open onOpenChange={(open) => (open || run?.running ? undefined : onClose(false))}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Add Google sign-in</DialogTitle>
          <DialogDescription>
            In{" "}
            <InlineLink onClick={() => void openSystemExternalLink(googleClientsUrl)}>
              Google Cloud
            </InlineLink>
            , make an OAuth client for a web application with this redirect address.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <div className="grid gap-4">
            <CodeBlock wrap code={`${apiBase}/auth/google/callback`} copyLabel="Copy address" />
            <Field label="Client ID">
              <Input
                value={clientId}
                autoComplete="off"
                spellCheck={false}
                disabled={run?.running}
                onChange={(event) => setClientId(event.target.value)}
              />
            </Field>
            <Field
              label="Client secret"
              hint="Paste it, then press Enter to add it to your server."
            >
              <SecretField
                label="Google client secret"
                saved={false}
                placeholder="Paste the secret"
                disabled={run?.running}
                onSave={add}
                onRemove={() => undefined}
              />
            </Field>
            {run ? <ActionProgress run={run} /> : null}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button disabled={run?.running} onClick={() => onClose(false)}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
