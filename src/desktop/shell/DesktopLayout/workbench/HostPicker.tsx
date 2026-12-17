import { useEffect, useState } from "react";
import { Cloud, Laptop, Monitor, Plus, RefreshCw, Server, Trash2 } from "lucide-react";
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
} from "@misty/ui";
import { useHostsStore } from "@/features/account";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  readHostRemotesStatus,
  removeSshRemote,
  saveSshRemote,
  validateSshTarget,
  type RemoteMachineStatus,
} from "./ssh_hosts";

const fallbackLocal: RemoteMachineStatus = {
  name: "This machine",
  target: "local",
  local: true,
  online: true,
  session: "default",
  forward_agent: false,
  terminals: 0,
  running: 0,
  waiting: 0,
  bootstrap_command: "",
};

export function HostPickerDialog({
  open,
  selectedHostId = "local",
  title = "Execution host",
  manageOnly = false,
  onSelect,
  onClose,
}: {
  open: boolean;
  selectedHostId?: string;
  title?: string;
  manageOnly?: boolean;
  onSelect?(hostId: string): void;
  onClose(): void;
}) {
  const [statuses, setStatuses] = useState<RemoteMachineStatus[]>([fallbackLocal]);
  const [loading, setLoading] = useState(false);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [target, setTarget] = useState("");
  const [session, setSession] = useState("");
  const [forwardAgent, setForwardAgent] = useState(false);
  const [saving, setSaving] = useState(false);
  const [formError, setFormError] = useState("");
  const computers = useHostsStore((state) => state.devices);

  const load = async () => {
    if (!hasTauriInternals()) {
      setStatuses([fallbackLocal]);
      return;
    }
    setLoading(true);
    try {
      const next = await readHostRemotesStatus();
      setStatuses(next.length ? next : [fallbackLocal]);
    } catch {
      setStatuses([fallbackLocal]);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!open) return;
    void load();
  }, [open]);

  const localStatus = statuses.find((s) => s.local) ?? fallbackLocal;
  const sshRemotes = statuses.filter((s) => !s.local);
  const pairedComputers = computers.filter((device) => device.online && device.remote_control);

  const pick = (hostId: string) => {
    if (manageOnly) return;
    onSelect?.(hostId);
    onClose();
  };

  const handleSave = async () => {
    setFormError("");
    if (!name.trim()) {
      setFormError("Enter a display name for this SSH host.");
      return;
    }
    if (!validateSshTarget(target)) {
      setFormError("Enter a valid SSH target such as dev@buildbox.");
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
      notify({ message: "Saved SSH remote host." });
      await load();
    } catch (error) {
      setFormError(error instanceof Error ? error.message : "Could not save SSH host.");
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
        message: error instanceof Error ? error.message : "Could not remove SSH host.",
      });
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent>
        <DialogHeader>
          <div className="flex items-center justify-between gap-2">
            <DialogTitle>{title}</DialogTitle>
            <IconButton label="Refresh hosts" disabled={loading} onClick={() => void load()}>
              <RefreshCw />
            </IconButton>
          </div>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-3">
            {loading && <PaneLoading inline label="Checking hosts" />}

            <div className="flex flex-col gap-1.5">
              <Text size="meta" tone="muted" weight="medium">
                Local
              </Text>
              <div className="flex items-center justify-between gap-2 rounded-lg border border-edge px-3 py-2">
                <div className="flex min-w-0 items-center gap-2">
                  <Laptop />
                  <div className="min-w-0">
                    <OverflowFadeText className="text-body font-medium">
                      {localStatus.name}
                    </OverflowFadeText>
                    <Text size="meta" tone="muted">
                      {localStatus.terminals} terminals, {localStatus.running} running
                    </Text>
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <Badge tone={localStatus.online ? "green" : undefined}>
                    {localStatus.online ? "Online" : "Offline"}
                  </Badge>
                  {!manageOnly && (
                    <Button
                      size="sm"
                      variant={selectedHostId === "local" ? "primary" : "secondary"}
                      onClick={() => pick("local")}
                    >
                      {selectedHostId === "local" ? "Selected" : "Use"}
                    </Button>
                  )}
                </div>
              </div>
            </div>

            <div className="flex flex-col gap-1.5">
              <div className="flex items-center justify-between gap-2">
                <Text size="meta" tone="muted" weight="medium">
                  SSH remotes
                </Text>
                <Button size="sm" variant="quiet" onClick={() => setAdding((v) => !v)}>
                  <Plus />
                  Add SSH host
                </Button>
              </div>
              {sshRemotes.length === 0 && !adding && (
                <Text size="meta" tone="muted">
                  No SSH remotes saved yet. Add a host backed by misty-agents host bridge.
                </Text>
              )}
              {sshRemotes.map((remote) => {
                const hostId = `ssh:${remote.name}`;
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
                      {!manageOnly && (
                        <Button
                          size="sm"
                          variant={selectedHostId === hostId ? "primary" : "secondary"}
                          onClick={() => pick(hostId)}
                        >
                          {selectedHostId === hostId ? "Selected" : "Use"}
                        </Button>
                      )}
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
                  <Field label="SSH target">
                    <Input
                      value={target}
                      onChange={(e) => setTarget(e.target.value)}
                      placeholder="dev@buildbox.internal"
                    />
                  </Field>
                  <Field label="Host session (optional)">
                    <Input
                      value={session}
                      onChange={(e) => setSession(e.target.value)}
                      placeholder="default"
                    />
                  </Field>
                  <label className="flex items-center gap-2">
                    <Checkbox checked={forwardAgent} onCheckedChange={(v) => setForwardAgent(Boolean(v))} />
                    <Text size="meta">Forward SSH agent</Text>
                  </label>
                  {formError && (
                    <Text role="alert" size="meta" tone="danger">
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
                      Save host
                    </Button>
                  </div>
                </div>
              )}
            </div>

            {pairedComputers.length > 0 && (
              <div className="flex flex-col gap-1.5">
                <Text size="meta" tone="muted" weight="medium">
                  Paired computers
                </Text>
                {pairedComputers.map((device) => {
                  const hostId = `device:${device.id}`;
                  return (
                    <div
                      key={device.id}
                      className="flex items-center justify-between gap-2 rounded-lg border border-edge px-3 py-2"
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <Monitor />
                        <OverflowFadeText className="text-body font-medium">
                          {device.name || "Paired computer"}
                        </OverflowFadeText>
                      </div>
                      <div className="flex items-center gap-2">
                        <Badge tone="green">Online</Badge>
                        {!manageOnly && (
                          <Button
                            size="sm"
                            variant={selectedHostId === hostId ? "primary" : "secondary"}
                            onClick={() => pick(hostId)}
                          >
                            {selectedHostId === hostId ? "Selected" : "Use"}
                          </Button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}

            <div className="flex flex-col gap-1.5">
              <Text size="meta" tone="muted" weight="medium">
                Cloud
              </Text>
              <div
                aria-disabled="true"
                className="flex items-center justify-between gap-2 rounded-lg border border-edge/60 bg-surface-subtle/30 px-3 py-2 opacity-70"
              >
                <div className="flex min-w-0 items-center gap-2">
                  <Cloud />
                  <div className="min-w-0">
                    <Text size="body" weight="medium">
                      Cloud VMs
                    </Text>
                    <Text size="meta" tone="muted">
                      Ephemeral cloud VMs per worktree arrive after beta.
                    </Text>
                  </div>
                </div>
                <Badge>Coming soon</Badge>
              </div>
            </div>
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
