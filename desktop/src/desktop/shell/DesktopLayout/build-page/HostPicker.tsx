import { useEffect, useState } from "react";
import { Plus, RefreshCw, Server, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  IconButton,
  Input,
  OverflowFadeText,
  PaneLoading,
  Text,
  notify,
} from "@misty-ui/desktop";
import {
  readHostRemotesStatus,
  removeSshRemote,
  saveSshRemote,
  validateSshTarget,
  type RemoteMachineStatus,
} from "./sshHosts";
import { failureText } from "./worktrees";

/** The SSH servers the person saved, to add or take off. */
export function HostPickerDialog({ open, onClose }: { open: boolean; onClose(): void }) {
  const [servers, setServers] = useState<RemoteMachineStatus[]>([]);
  const [loading, setLoading] = useState(false);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [target, setTarget] = useState("");
  const [session, setSession] = useState("");
  const [forwardAgent, setForwardAgent] = useState(false);
  const [saving, setSaving] = useState(false);
  const [formError, setFormError] = useState("");

  const load = async () => {
    setLoading(true);
    try {
      setServers((await readHostRemotesStatus()).filter((row) => !row.local));
    } catch (error) {
      notify({ tone: "error", message: failureText(error) });
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!open) return;
    void load();
  }, [open]);

  const handleSave = async () => {
    setFormError("");
    if (!name.trim()) {
      setFormError("Enter a name for this server.");
      return;
    }
    if (!validateSshTarget(target)) {
      setFormError("Enter an address such as dev@buildbox.");
      return;
    }
    setSaving(true);
    try {
      await saveSshRemote({
        name: name.trim(),
        target: target.trim(),
        forwardAgent,
        session: session.trim() || undefined,
      });
      setName("");
      setTarget("");
      setSession("");
      setForwardAgent(false);
      setAdding(false);
      notify({ message: "Saved." });
      await load();
    } catch (error) {
      setFormError(error instanceof Error ? error.message : "Couldn’t save this server.");
    } finally {
      setSaving(false);
    }
  };

  const handleRemove = async (remoteName: string) => {
    try {
      await removeSshRemote(remoteName);
      notify({ message: `Removed ${remoteName}.` });
      await load();
    } catch (error) {
      notify({
        tone: "error",
        message: error instanceof Error ? error.message : "Couldn’t remove this server.",
      });
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent>
        <DialogHeader>
          <div className="flex items-center justify-between gap-2">
            <DialogTitle>SSH servers</DialogTitle>
            <IconButton label="Check again" disabled={loading} onClick={() => void load()}>
              <RefreshCw />
            </IconButton>
          </div>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-3">
            {loading && <PaneLoading inline label="Checking servers" />}

            <div className="flex flex-col gap-1.5">
              {servers.length === 0 && !adding && !loading && (
                <Text size="meta" tone="muted" wrap>
                  Add a server you already reach with SSH. Misty uses your own SSH settings and
                  keys.
                </Text>
              )}
              {servers.map((remote) => {
                return (
                  <div
                    key={remote.name}
                    className="flex items-center justify-between gap-2 rounded-lg border border-edge px-3 py-2"
                  >
                    <div className="flex min-w-0 items-center gap-2">
                      <Server />
                      <div className="min-w-0">
                        <OverflowFadeText className="text-body font-medium">
                          {remote.name}
                        </OverflowFadeText>
                        <OverflowFadeText className="text-caption text-ink-muted">
                          {remote.target}
                        </OverflowFadeText>
                      </div>
                    </div>
                    <div className="flex items-center gap-1.5">
                      <Badge tone={remote.online ? "green" : undefined}>
                        {remote.online ? "Online" : "Offline"}
                      </Badge>
                      <IconButton
                        label={`Remove ${remote.name}`}
                        onClick={() => void handleRemove(remote.name)}
                      >
                        <Trash2 />
                      </IconButton>
                    </div>
                  </div>
                );
              })}

              {adding && (
                <div className="flex flex-col gap-2 rounded-lg border border-edge bg-surface-subtle/40 p-3">
                  <Field label="Name">
                    <Input
                      value={name}
                      onChange={(e) => setName(e.target.value)}
                      placeholder="Buildbox"
                    />
                  </Field>
                  <Field label="Address or name in your SSH settings">
                    <Input
                      value={target}
                      onChange={(e) => setTarget(e.target.value)}
                      placeholder="dev@buildbox.internal"
                    />
                  </Field>
                  <Field label="Misty session (optional)">
                    <Input
                      value={session}
                      onChange={(e) => setSession(e.target.value)}
                      placeholder="default"
                    />
                  </Field>
                  <label className="flex items-center gap-2">
                    <Checkbox
                      checked={forwardAgent}
                      onCheckedChange={(v) => setForwardAgent(Boolean(v))}
                    />
                    <Text size="meta">Forward SSH agent</Text>
                  </label>
                  {formError && (
                    <Text role="alert" size="meta" tone="danger" wrap>
                      {formError}
                    </Text>
                  )}
                  <div className="flex justify-end gap-2">
                    <Button size="sm" variant="secondary" onClick={() => setAdding(false)}>
                      Cancel
                    </Button>
                    <Button
                      size="sm"
                      variant="primary"
                      disabled={saving}
                      onClick={() => void handleSave()}
                    >
                      Save server
                    </Button>
                  </div>
                </div>
              )}
            </div>
          </div>
        </DialogBody>
        <DialogFooter
          start={
            adding ? null : (
              <Button variant="quiet" icon={Plus} onClick={() => setAdding(true)}>
                Add server
              </Button>
            )
          }
        >
          <Button variant="secondary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
