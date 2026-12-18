import { useEffect, useState } from "react";
import { Copy, Play, Plus, Server, Square, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  IconButton,
  Input,
  OptionSelect,
  OverflowFadeText,
  SectionHeading,
  Text,
  notify,
} from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  addForwardedPort,
  formatPortForwardCommand,
  listActivePortForwards,
  readHostRemotesStatus,
  removeForwardedPort,
  startPortForward,
  stopPortForward,
  useForwardedPorts,
  type ActivePortForward,
  type ForwardedPortRule,
  type RemoteMachineStatus,
} from "./ssh_hosts";

export function RemotePortsSummary({ scope }: { scope: string }) {
  const [remotes, setRemotes] = useState<RemoteMachineStatus[]>([]);
  const [activeForwards, setActiveForwards] = useState<Record<string, ActivePortForward>>({});
  const [busyId, setBusyId] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [selectedHost, setSelectedHost] = useState("");
  const [localPort, setLocalPort] = useState("8080");
  const [remotePort, setRemotePort] = useState("8080");
  const [error, setError] = useState("");
  const rules = useForwardedPorts(scope);

  useEffect(() => {
    if (!hasTauriInternals()) return;
    let active = true;
    void Promise.allSettled([readHostRemotesStatus(), listActivePortForwards()]).then(
      ([remotesResult, forwardsResult]) => {
        if (!active) return;
        if (remotesResult.status === "fulfilled") {
          const ssh = remotesResult.value.filter((row) => !row.local);
          setRemotes(ssh);
          if (ssh[0] && !selectedHost) setSelectedHost(`ssh:${ssh[0].name}`);
        } else {
          setRemotes([]);
        }
        if (forwardsResult.status === "fulfilled") {
          const next: Record<string, ActivePortForward> = {};
          for (const item of forwardsResult.value) next[item.id] = item;
          setActiveForwards(next);
        }
      },
    );
    return () => {
      active = false;
    };
  }, [selectedHost]);

  const handleAdd = () => {
    setError("");
    const host = remotes.find((r) => `ssh:${r.name}` === selectedHost) ?? remotes[0];
    if (!host) {
      setError("Save an SSH host first.");
      return;
    }
    try {
      addForwardedPort(scope, {
        hostId: `ssh:${host.name}`,
        target: host.target,
        localPort: Number(localPort),
        remotePort: Number(remotePort),
      });
      setAdding(false);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Invalid port forward.");
    }
  };

  const toggleForward = async (rule: ForwardedPortRule) => {
    if (!hasTauriInternals() || busyId === rule.id) return;
    setBusyId(rule.id);
    const running = Boolean(activeForwards[rule.id]);
    try {
      if (running) {
        await stopPortForward(rule.id);
        setActiveForwards((prev) => {
          const next = { ...prev };
          delete next[rule.id];
          return next;
        });
        notify({ message: `Stopped port forward ${rule.localPort}.` });
      } else {
        const started = await startPortForward(rule);
        setActiveForwards((prev) => ({ ...prev, [started.id]: started }));
        notify({
          message: `Forwarding localhost:${rule.localPort} to ${rule.target}:${rule.remotePort}.`,
        });
      }
    } catch (cause) {
      notify({
        tone: "error",
        message: cause instanceof Error ? cause.message : String(cause),
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleRemove = async (rule: ForwardedPortRule) => {
    if (activeForwards[rule.id] && hasTauriInternals()) {
      try {
        await stopPortForward(rule.id);
        setActiveForwards((prev) => {
          const next = { ...prev };
          delete next[rule.id];
          return next;
        });
      } catch {
        // Best effort before removing the saved rule.
      }
    }
    removeForwardedPort(scope, rule.id);
  };

  const copyCommand = async (target: string, local: number, remote: number) => {
    try {
      const cmd = formatPortForwardCommand(target, local, remote);
      await navigator.clipboard.writeText(cmd);
      notify({ message: "Copied SSH port forward command." });
    } catch {
      notify({ tone: "error", message: "Could not copy command." });
    }
  };

  if (remotes.length === 0 && rules.length === 0) return null;

  return (
    <div className="flex flex-col gap-2 border-t border-edge p-3">
      <div className="flex items-center justify-between gap-2">
        <SectionHeading title="SSH hosts and forwards" />
        {remotes.length > 0 && (
          <IconButton label="Add forwarded port" onClick={() => setAdding((v) => !v)}>
            <Plus />
          </IconButton>
        )}
      </div>

      {remotes.map((remote) => (
        <div
          key={remote.name}
          className="flex items-center justify-between gap-2 rounded-md border border-edge/60 px-2 py-1.5"
        >
          <div className="flex min-w-0 items-center gap-1.5">
            <Server />
            <OverflowFadeText className="text-caption font-medium">{remote.name}</OverflowFadeText>
          </div>
          <Badge tone={remote.online ? "green" : undefined}>
            {remote.online ? `${remote.terminals} live` : "Offline"}
          </Badge>
        </div>
      ))}

      {adding && remotes.length > 0 && (
        <div className="flex flex-col gap-2 rounded-md border border-edge bg-surface-subtle/40 p-2">
          <OptionSelect
            aria-label="SSH host"
            value={selectedHost || `ssh:${remotes[0].name}`}
            options={remotes.map((r) => ({ value: `ssh:${r.name}`, label: r.name }))}
            onValueChange={setSelectedHost}
          />
          <div className="flex items-center gap-1.5">
            <Input
              aria-label="Local port"
              value={localPort}
              onChange={(e) => setLocalPort(e.target.value)}
              placeholder="Local"
            />
            <Input
              aria-label="Remote port"
              value={remotePort}
              onChange={(e) => setRemotePort(e.target.value)}
              placeholder="Remote"
            />
          </div>
          {error && (
            <Text size="meta" tone="danger">
              {error}
            </Text>
          )}
          <div className="flex justify-end gap-1.5">
            <Button size="sm" variant="secondary" onClick={() => setAdding(false)}>
              Cancel
            </Button>
            <Button size="sm" variant="primary" onClick={handleAdd}>
              Save
            </Button>
          </div>
        </div>
      )}

      {rules.map((rule) => {
        const running = Boolean(activeForwards[rule.id]);
        const isBusy = busyId === rule.id;
        return (
          <div
            key={rule.id}
            className="flex items-center justify-between gap-2 rounded-md border border-edge/60 px-2 py-1.5"
          >
            <div className="flex min-w-0 items-center gap-1.5">
              <OverflowFadeText className="text-caption">
                {`${rule.localPort} -> ${rule.target}:${rule.remotePort}`}
              </OverflowFadeText>
              {running && <Badge tone="green">Active</Badge>}
            </div>
            <div className="flex items-center gap-1">
              <IconButton
                label={running ? "Stop port forward" : "Start port forward"}
                disabled={isBusy || !hasTauriInternals()}
                onClick={() => void toggleForward(rule)}
              >
                {running ? <Square /> : <Play />}
              </IconButton>
              <IconButton
                label="Copy SSH tunnel command"
                onClick={() => void copyCommand(rule.target, rule.localPort, rule.remotePort)}
              >
                <Copy />
              </IconButton>
              <IconButton
                label="Remove port forward"
                disabled={isBusy}
                onClick={() => void handleRemove(rule)}
              >
                <Trash2 />
              </IconButton>
            </div>
          </div>
        );
      })}
    </div>
  );
}
