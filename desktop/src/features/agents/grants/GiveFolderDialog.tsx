import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  notify,
  SearchablePicker,
} from "@misty-ui/desktop";
import { liveAgents } from "@/shared/lib/liveAgentsPort";
import { disk } from "@/features/file-access";
import { folderName, messageOf } from "./folderWords";

export function GiveFolderDialog({
  path,
  onClose,
  onGiven,
}: {
  path: string;
  onClose(): void;
  onGiven?(): void;
}) {
  const [options] = useState(() =>
    liveAgents().map((agent) => ({ value: agent.id, label: agent.name })),
  );
  const [agentId, setAgentId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const give = async () => {
    if (!agentId) {
      setError("Pick an agent first.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await disk.giveFolder({ agentId, path });
      onGiven?.();
      onClose();
    } catch (cause) {
      setError(messageOf(cause, "The folder couldn't be added."));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{`Give an agent ${folderName(path)}`}</DialogTitle>
          <DialogDescription>
            The agent can read and change everything in this folder, until you take it back in Hub,
            Agents.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <Field label="Agent" error={error ?? undefined}>
            <SearchablePicker
              label="Agent"
              placeholder="Pick an agent"
              options={options}
              value={agentId}
              searchLabel="Search agents"
              emptyLabel="No agents match"
              onPick={(value) => {
                setAgentId(value);
                setError(null);
              }}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy} onClick={() => void give()}>
            Add
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export async function giveFolderTo(agentId: string, path: string) {
  try {
    await disk.giveFolder({ agentId, path });
    return true;
  } catch (cause) {
    notify({ message: messageOf(cause, "The folder couldn't be added."), tone: "error" });
    return false;
  }
}
