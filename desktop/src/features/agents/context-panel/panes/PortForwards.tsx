import { useState } from "react";
import { ArrowRightLeft, Globe, Plus, Square } from "lucide-react";
import {
  Badge,
  Button,
  IconButton,
  Input,
  ListRow,
  notify,
  RowGroupSection,
  RowTools,
  Text,
} from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";
import { portErrorText, type ForwardedPortEntry } from "./usePortForwards";

/** Forwards a port of an SSH host to this computer. */
export function PortForwardForm({ onStarted }: { onStarted(): Promise<void> }) {
  const [host, setHost] = useState("");
  const [remotePort, setRemotePort] = useState("");
  const [localPort, setLocalPort] = useState("");
  const [forwarding, setForwarding] = useState(false);

  const start = async () => {
    const from = Number(remotePort);
    if (!host.trim() || !Number.isInteger(from) || from < 1024 || forwarding) return;
    setForwarding(true);
    try {
      const created = await invoke<ForwardedPortEntry>("project_port_forward_start", {
        host: host.trim(),
        remotePort: from,
        localPort: localPort.trim() ? Number(localPort) : null,
        label: `${host.trim()}:${from}`,
      });
      setRemotePort("");
      setLocalPort("");
      await onStarted();
      notify({ message: `Forwarding ${created.host}:${created.remotePort} → ${created.localUrl}` });
    } catch (cause) {
      notify({ tone: "error", message: portErrorText(cause) });
    } finally {
      setForwarding(false);
    }
  };

  return (
    <div className="flex flex-col gap-2 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover/40 p-2.5">
      <div className="flex items-center gap-1.5">
        <Text bare tone="muted" className="flex shrink-0">
          <ArrowRightLeft aria-hidden="true" />
        </Text>
        <Text size="caption" weight="medium">
          Forward remote dev server port
        </Text>
      </div>
      <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-3">
        <Input
          aria-label="SSH host"
          value={host}
          placeholder="SSH host (e.g. devbox)"
          disabled={forwarding}
          onChange={(e) => setHost(e.target.value)}
        />
        <Input
          aria-label="Remote port"
          value={remotePort}
          placeholder="Remote port (e.g. 3000)"
          disabled={forwarding}
          onChange={(e) => setRemotePort(e.target.value)}
        />
        <div className="flex items-center gap-1">
          <Input
            aria-label="Local port (optional)"
            value={localPort}
            placeholder="Local port"
            disabled={forwarding}
            onChange={(e) => setLocalPort(e.target.value)}
          />
          <Button
            variant="secondary"
            size="sm"
            icon={Plus}
            disabled={forwarding || !host.trim() || !remotePort.trim()}
            onClick={() => void start()}
          >
            Forward
          </Button>
        </div>
      </div>
    </div>
  );
}

/** The forwarded ports, each opened in the Browser or stopped. */
export function ForwardedPorts({
  forwards,
  onOpen,
  onStop,
}: {
  forwards: readonly ForwardedPortEntry[];
  onOpen(url: string): void;
  onStop(id: string): void;
}) {
  return (
    <RowGroupSection title="Forwarded from other hosts" count={forwards.length}>
      {forwards.map((entry) => (
        <ListRow
          key={entry.id}
          label={entry.localUrl}
          description={`${entry.host}:${entry.remotePort}`}
          badge={
            <Badge tone={entry.active ? "green" : undefined}>
              {entry.active ? "Active" : "Stopped"}
            </Badge>
          }
          onOpen={() => onOpen(entry.localUrl)}
          trailing={
            <RowTools reveal="always">
              <IconButton
                label="Open forwarded site in Browser"
                onClick={() => onOpen(entry.localUrl)}
              >
                <Globe />
              </IconButton>
              <IconButton
                label="Stop port forward"
                variant="danger"
                onClick={() => onStop(entry.id)}
              >
                <Square />
              </IconButton>
            </RowTools>
          }
        />
      ))}
    </RowGroupSection>
  );
}
