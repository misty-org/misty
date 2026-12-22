import { useEffect, useState } from "react";
import { Monitor, Plus, RefreshCw, Server } from "lucide-react";
import {
  Badge,
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Field,
  IconButton,
  Input,
  NavRow,
  NavRowLabel,
  OptionSelect,
  PaneLoading,
  Text,
  notify,
} from "@misty/ui";
import { useHostsStore } from "@/features/account";
import { openSettings } from "@/features/settings";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  addRemoteBot,
  filterRemoteBotDevices,
  isLoopbackSshHost,
  useCurrentDeviceId,
  type RemoteBotEntry,
  type RemoteBotHostId,
} from "@/desktop/shell/DesktopLayout/workbench/bot_registry";
import {
  readHostRemotesStatus,
  saveSshRemote,
  validateSshTarget,
  type RemoteMachineStatus,
} from "@/desktop/shell/DesktopLayout/workbench/ssh_hosts";

type Transport = "paired" | "ssh";
type Step = 1 | 2 | 3;

const ENGINE_OPTIONS = [
  { value: "shell", label: "Shell only" },
  { value: "claude", label: "Claude Code" },
  { value: "codex", label: "Codex" },
  { value: "gemini", label: "Gemini CLI" },
  { value: "grok", label: "Grok" },
  { value: "antigravity", label: "Antigravity" },
];

export function ConnectBotHostDialog({
  open,
  scope,
  onClose,
  onCreated,
}: {
  open: boolean;
  scope: string;
  onClose(): void;
  onCreated(bot: RemoteBotEntry): void;
}) {
  const devices = useHostsStore((state) => state.devices);
  const currentDeviceId = useCurrentDeviceId();
  const remoteDevices = filterRemoteBotDevices(devices, currentDeviceId);

  const [step, setStep] = useState<Step>(1);
  const [transport, setTransport] = useState<Transport>("paired");
  const [sshRemotes, setSshRemotes] = useState<RemoteMachineStatus[]>([]);
  const [loadingRemotes, setLoadingRemotes] = useState(false);
  const [selectedHostId, setSelectedHostId] = useState<RemoteBotHostId | "">("");
  const [selectedHostLabel, setSelectedHostLabel] = useState("");
  const [addingSsh, setAddingSsh] = useState(false);
  const [sshName, setSshName] = useState("");
  const [sshTarget, setSshTarget] = useState("");
  const [sshSession, setSshSession] = useState("");
  const [savingSsh, setSavingSsh] = useState(false);
  const [botName, setBotName] = useState("");
  const [folder, setFolder] = useState("~");
  const [engine, setEngine] = useState("shell");
  const [error, setError] = useState("");

  const loadSshRemotes = async () => {
    if (!hasTauriInternals()) {
      setSshRemotes([]);
      return;
    }
    setLoadingRemotes(true);
    try {
      const list = await readHostRemotesStatus();
      setSshRemotes(
        list.filter(
          (item) => !item.local && !isLoopbackSshHost(item.name) && !isLoopbackSshHost(item.target),
        ),
      );
    } catch {
      setSshRemotes([]);
    } finally {
      setLoadingRemotes(false);
    }
  };

  useEffect(() => {
    if (!open) return;
    setStep(1);
    setError("");
    setAddingSsh(false);
    setSelectedHostId("");
    setSelectedHostLabel("");
    setBotName("");
    setFolder("~");
    setEngine("shell");
    void loadSshRemotes();
  }, [open]);

  const chooseHost = (hostId: RemoteBotHostId, label: string) => {
    setSelectedHostId(hostId);
    setSelectedHostLabel(label);
    setBotName((prev) => prev.trim() || `${label} bot`);
    setError("");
  };

  const handleSaveSsh = async () => {
    setError("");
    const cleanName = sshName.trim();
    const cleanTarget = validateSshTarget(sshTarget);
    if (!cleanName) {
      setError("Enter a display name for this remote SSH host.");
      return;
    }
    if (isLoopbackSshHost(cleanName)) {
      setError("Bots must run on a separate remote host, never this device.");
      return;
    }
    if (!cleanTarget) {
      setError("Enter a valid SSH target such as dev@buildbox.");
      return;
    }
    if (isLoopbackSshHost(cleanTarget)) {
      setError("Loopback targets are not allowed for remote bots.");
      return;
    }
    setSavingSsh(true);
    try {
      await saveSshRemote({
        name: cleanName,
        target: cleanTarget,
        session: sshSession.trim() || undefined,
      });
      setSshName("");
      setSshTarget("");
      setSshSession("");
      setAddingSsh(false);
      await loadSshRemotes();
      chooseHost(`ssh:${cleanName}`, cleanName);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setSavingSsh(false);
    }
  };

  const handleCreate = () => {
    setError("");
    if (!selectedHostId) {
      setError("Choose a remote host first.");
      return;
    }
    try {
      const created = addRemoteBot(
        scope,
        {
          name: botName,
          hostId: selectedHostId,
          hostLabel: selectedHostLabel,
          folder,
          engine: engine === "shell" ? undefined : engine,
        },
        currentDeviceId,
      );
      notify({ message: `Connected bot ${created.name}.` });
      onCreated(created);
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  };

  const selectedSsh =
    selectedHostId && selectedHostId.startsWith("ssh:")
      ? sshRemotes.find((item) => item.name === selectedHostId.slice(4))
      : undefined;

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>Connect bot host</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-4">
            <div className="flex items-center gap-2">
              <Badge tone={step === 1 ? "blue" : undefined}>1. Host</Badge>
              <Badge tone={step === 2 ? "blue" : undefined}>2. Bot</Badge>
              <Badge tone={step === 3 ? "blue" : undefined}>3. Connect</Badge>
            </div>

            {step === 1 && (
              <div className="flex flex-col gap-3">
                <Text size="meta" tone="muted" wrap>
                  Bots run on a separate computer or server running misty-agents. This device is
                  excluded; use Workspaces for local agents.
                </Text>
                <div className="flex items-center justify-between gap-2">
                  <ChoiceGroup<Transport>
                    label="Bot host transport"
                    value={transport}
                    onChange={(next) => {
                      setTransport(next);
                      setError("");
                    }}
                    options={[
                      { value: "paired", label: "Paired computer" },
                      { value: "ssh", label: "SSH host" },
                    ]}
                  />
                  {transport === "ssh" && (
                    <IconButton
                      label="Refresh SSH hosts"
                      disabled={loadingRemotes}
                      onClick={() => void loadSshRemotes()}
                    >
                      <RefreshCw />
                    </IconButton>
                  )}
                </div>

                {transport === "paired" ? (
                  remoteDevices.length === 0 ? (
                    <EmptyState
                      title="No separate paired computers"
                      action={{
                        label: "Open remote access settings",
                        onClick: () => {
                          onClose();
                          openSettings("access");
                        },
                      }}
                    />
                  ) : (
                    <div className="flex flex-col gap-1">
                      {remoteDevices.map((device) => {
                        const hostId: RemoteBotHostId = `device:${device.id}`;
                        const label = device.name?.trim() || device.id;
                        return (
                          <NavRow
                            key={device.id}
                            current={selectedHostId === hostId}
                            onClick={() => chooseHost(hostId, label)}
                          >
                            <Monitor aria-hidden="true" />
                            <NavRowLabel className="min-w-0 flex-1">{label}</NavRowLabel>
                            <Badge
                              tone={device.online && device.remote_control ? "green" : undefined}
                            >
                              {device.online && device.remote_control
                                ? "Online"
                                : device.online
                                  ? "Remote off"
                                  : "Offline"}
                            </Badge>
                          </NavRow>
                        );
                      })}
                    </div>
                  )
                ) : (
                  <div className="flex flex-col gap-2">
                    {loadingRemotes ? (
                      <PaneLoading inline label="Checking SSH hosts" />
                    ) : sshRemotes.length > 0 ? (
                      <div className="flex flex-col gap-1">
                        {sshRemotes.map((remote) => {
                          const hostId: RemoteBotHostId = `ssh:${remote.name}`;
                          return (
                            <NavRow
                              key={remote.name}
                              current={selectedHostId === hostId}
                              onClick={() => chooseHost(hostId, remote.name)}
                            >
                              <Server aria-hidden="true" />
                              <NavRowLabel className="min-w-0 flex-1">{remote.name}</NavRowLabel>
                              <Badge tone={remote.online ? "green" : undefined}>
                                {remote.online ? "Online" : "Offline"}
                              </Badge>
                            </NavRow>
                          );
                        })}
                      </div>
                    ) : (
                      <Text size="meta" tone="muted" wrap>
                        No remote SSH hosts configured yet. Add one below to run bots over SSH.
                      </Text>
                    )}

                    {selectedSsh && !selectedSsh.online && (
                      <Text size="meta" tone="muted" wrap>
                        Start the daemon on {selectedSsh.name}:{" "}
                        {selectedSsh.bootstrap_command || "misty-agents host start"}
                      </Text>
                    )}

                    {!addingSsh ? (
                      <Button
                        size="sm"
                        variant="secondary"
                        icon={Plus}
                        onClick={() => setAddingSsh(true)}
                      >
                        Add SSH host
                      </Button>
                    ) : (
                      <div className="flex flex-col gap-2 rounded-lg border border-edge p-3">
                        <Field label="Host name">
                          <Input
                            aria-label="Host name"
                            value={sshName}
                            placeholder="buildbox"
                            onChange={(event) => setSshName(event.target.value)}
                          />
                        </Field>
                        <Field label="SSH target">
                          <Input
                            aria-label="SSH target"
                            value={sshTarget}
                            placeholder="dev@buildbox"
                            onChange={(event) => setSshTarget(event.target.value)}
                          />
                        </Field>
                        <Field label="Session name">
                          <Input
                            aria-label="Session name"
                            value={sshSession}
                            placeholder="default"
                            onChange={(event) => setSshSession(event.target.value)}
                          />
                        </Field>
                        <div className="flex justify-end gap-2">
                          <Button size="sm" variant="secondary" onClick={() => setAddingSsh(false)}>
                            Cancel
                          </Button>
                          <Button
                            size="sm"
                            variant="primary"
                            disabled={savingSsh}
                            onClick={() => void handleSaveSsh()}
                          >
                            Save SSH host
                          </Button>
                        </div>
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}

            {step === 2 && (
              <div className="flex flex-col gap-3">
                <Field label="Bot name">
                  <Input
                    aria-label="Bot name"
                    value={botName}
                    placeholder="Mac mini runner"
                    onChange={(event) => setBotName(event.target.value)}
                  />
                </Field>
                <Field label="Remote folder">
                  <Input
                    aria-label="Remote folder"
                    value={folder}
                    placeholder="~"
                    onChange={(event) => setFolder(event.target.value)}
                  />
                </Field>
                <Field label="Default engine">
                  <OptionSelect
                    aria-label="Default engine"
                    value={engine}
                    onValueChange={setEngine}
                    options={ENGINE_OPTIONS}
                  />
                </Field>
              </div>
            )}

            {step === 3 && (
              <div className="flex flex-col gap-2 rounded-lg border border-edge p-3">
                <Text size="body" weight="semibold">
                  {botName.trim()}
                </Text>
                <Text size="meta" tone="muted">
                  Host: {selectedHostLabel} ({selectedHostId.startsWith("ssh:") ? "SSH" : "Paired"})
                </Text>
                <Text size="meta" tone="muted">
                  Folder: {folder.trim() || "~"}
                </Text>
                <Text size="meta" tone="muted">
                  Engine:{" "}
                  {ENGINE_OPTIONS.find((item) => item.value === engine)?.label ?? "Shell only"}
                </Text>
              </div>
            )}

            {error && (
              <Text role="alert" size="meta" tone="danger" wrap>
                {error}
              </Text>
            )}
          </div>
        </DialogBody>
        <DialogFooter>
          {step > 1 ? (
            <Button variant="secondary" onClick={() => setStep((s) => (s === 3 ? 2 : 1))}>
              Back
            </Button>
          ) : (
            <Button variant="secondary" onClick={onClose}>
              Cancel
            </Button>
          )}
          {step === 1 && (
            <Button variant="primary" disabled={!selectedHostId} onClick={() => setStep(2)}>
              Next
            </Button>
          )}
          {step === 2 && (
            <Button
              variant="primary"
              disabled={!botName.trim() || (selectedHostId.startsWith("device:") && !folder.trim())}
              onClick={() => setStep(3)}
            >
              Next
            </Button>
          )}
          {step === 3 && (
            <Button variant="primary" onClick={handleCreate}>
              Create bot
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
