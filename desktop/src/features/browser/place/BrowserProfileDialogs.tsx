import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  Text,
  notify,
} from "@misty-ui/desktop";
import { createBrowserProfile } from "@/features/browser/settings/browserProfiles";

export function NewBrowserProfileDialog({
  scope,
  onCreated,
  onClose,
}: {
  scope: string;
  onCreated(profileId: string, name: string): void;
  onClose(): void;
}) {
  const [name, setName] = useState("");
  const [error, setError] = useState("");

  const submit = (event: React.FormEvent) => {
    event.preventDefault();
    setError("");
    try {
      const created = createBrowserProfile(scope, name);
      notify({ message: `Created profile ${created.name}.` });
      onCreated(created.id, created.name);
      onClose();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "Could not create profile.");
    }
  };

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="sm" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>New browser profile</DialogTitle>
        </DialogHeader>
        <form onSubmit={submit}>
          <DialogBody>
            <Field label="Profile name">
              <Input
                aria-label="Profile name"
                value={name}
                onChange={(event) => setName(event.target.value)}
                placeholder="Work, Staging, QA…"
                maxLength={48}
                autoFocus
              />
            </Field>
            {error ? (
              <Text role="alert" size="meta" tone="danger" className="mt-2" wrap>
                {error}
              </Text>
            ) : null}
          </DialogBody>
          <DialogFooter>
            <Button type="button" variant="quiet" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={!name.trim()}>
              Create
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

export function SwitchProfileDialog({
  profileName,
  onConfirm,
  onClose,
}: {
  profileName: string;
  onConfirm(): void;
  onClose(): void;
}) {
  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{`Switch to ${profileName}`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <Text size="control" tone="muted" wrap>
            Switching profiles reloads this tab in a separate browsing session. Any unsaved form
            data on this page will be lost.
          </Text>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              onConfirm();
              onClose();
            }}
          >
            Switch
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
