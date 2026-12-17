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
} from "@misty/ui";

export function HerdrPluginInstallDialog({
  open,
  busy = false,
  onClose,
  onInstall,
}: {
  open: boolean;
  busy?: boolean;
  onClose(): void;
  onInstall(source: string, name?: string): Promise<void>;
}) {
  const [source, setSource] = useState("");
  const [name, setName] = useState("");
  const [error, setError] = useState<string>();

  async function submit() {
    const trimmed = source.trim();
    if (!trimmed || busy) return;
    setError(undefined);
    try {
      await onInstall(trimmed, name.trim() || undefined);
      setSource("");
      setName("");
      onClose();
    } catch (issue) {
      setError(issue instanceof Error ? issue.message : String(issue));
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && !busy && onClose()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Install Herdr plugin</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid min-w-0 gap-3">
          <Field label="Source path or Git URL">
            <Input
              autoFocus
              aria-label="Plugin source"
              placeholder="https://github.com/org/herdr-plugin.git or /path/to/plugin"
              value={source}
              disabled={busy}
              onChange={(event) => setSource(event.target.value)}
            />
          </Field>
          <Field label="Plugin name (optional)">
            <Input
              aria-label="Plugin name"
              placeholder="Leave empty to use manifest name"
              value={name}
              disabled={busy}
              onChange={(event) => setName(event.target.value)}
            />
          </Field>
          <Text size="meta" tone="muted" wrap>
            Installs into your local Herdr plugin directory on this device.
          </Text>
          {error && (
            <Text size="meta" tone="danger" role="alert" wrap>
              {error}
            </Text>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy || !source.trim()} onClick={() => void submit()}>
            Install
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
