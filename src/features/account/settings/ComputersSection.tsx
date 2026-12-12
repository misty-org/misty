import { Check, History, Star } from "lucide-react";
import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ListRow,
  MenuItem,
  Switch,
  Text,
  notify,
} from "@misty/ui";
import {
  DesktopSettingsRow as Row,
  resolveSetting,
  useDevicePreferences,
} from "@/features/settings";
import {
  readHostRemoteControlAudit,
  setHostRemoteControl,
} from "@/features/account/devices/host_remote_control";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  useRemoteDevicesStore,
  type RemoteAuditEntry,
} from "@/features/account/devices/remote_control";
import { errorText } from "@/shared/lib/format";
import { isMobileApp } from "@/shared/platform/mobile";

function formatAuditTime(atMs: number): string {
  if (!atMs) return "";
  return new Date(atMs).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

function ControlLogDialog({ open, onClose }: { open: boolean; onClose(): void }) {
  const [entries, setEntries] = useState<RemoteAuditEntry[]>([]);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    if (!open) return;
    setLoading(true);
    void readHostRemoteControlAudit(100)
      .then((list) => setEntries(list))
      .catch(() => setEntries([]))
      .finally(() => setLoading(false));
  }, [open]);

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent tone="page">
        <DialogHeader>
          <DialogTitle>Control log</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {!loading && entries.length === 0 ? (
            <EmptyState title="No remote control requests recorded on this computer yet" />
          ) : (
            <div className="flex flex-col">
              {entries.map((entry, index) => (
                <ListRow
                  key={`${entry.at_ms}-${index}`}
                  label={`${entry.op} (${entry.outcome})`}
                  description={entry.subject || entry.detail || entry.from_device_id}
                  trailing={
                    <Text size="meta" tone="muted">
                      {formatAuditTime(entry.at_ms)}
                    </Text>
                  }
                />
              ))}
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function ComputersSection() {
  const devices = useRemoteDevicesStore((state) => state.devices);
  const load = useRemoteDevicesStore((state) => state.load);
  const makeMain = useRemoteDevicesStore((state) => state.makeMain);
  const prefs = useDevicePreferences((state) => state.state);
  const editPreference = useDevicePreferences((state) => state.edit);
  const allowRemote = prefs ? Boolean(resolveSetting(prefs, "remote.allow_control").value) : false;
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [logOpen, setLogOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const desktop = !isMobileApp();

  useEffect(() => {
    installRemoteControlRealtime();
    void load();
  }, [load]);

  const computers = computerDevicesOf(devices);

  const applyRemoteControl = async (enabled: boolean) => {
    setBusy(true);
    try {
      await setHostRemoteControl(enabled);
      await editPreference("remote.allow_control", enabled);
      setConfirmOpen(false);
    } catch (error) {
      notify({ message: errorText(error), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      {desktop ? (
        <>
          <Row
            label="Allow control from my other devices"
            description="Let your phone and other computers run agents and use terminals here"
          >
            <Switch
              aria-label="Allow control from my other devices"
              checked={Boolean(allowRemote)}
              disabled={busy}
              onCheckedChange={(next) => {
                if (next) setConfirmOpen(true);
                else void applyRemoteControl(false);
              }}
            />
          </Row>
          <Row
            label="Control log"
            description="Every remote control request received on this computer"
          >
            <Button variant="secondary" onClick={() => setLogOpen(true)}>
              <History />
              View log
            </Button>
          </Row>
        </>
      ) : null}
      {computers.map((computer) => (
        <Row
          key={computer.id}
          label={computer.name || "Computer"}
          description={computer.is_main ? "Main computer" : computer.platform}
          menu={
            <MenuItem
              icon={computer.is_main ? Check : Star}
              label="Make main"
              disabled={computer.is_main}
              onSelect={() => {
                void makeMain(computer.id).catch((error: unknown) =>
                  notify({ message: errorText(error), tone: "error" }),
                );
              }}
            />
          }
        >
          <Text size="meta" tone="muted">
            {computer.online ? "Online" : "Asleep"}
          </Text>
        </Row>
      ))}
      <Dialog open={confirmOpen} onOpenChange={(next) => (next ? undefined : setConfirmOpen(false))}>
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Allow control from your other devices?</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Your phone and other computers signed in to your account can run your agents here,
              answer approvals, use your terminals and read the folders your agents use.
            </Text>
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={busy} onClick={() => setConfirmOpen(false)}>
              Cancel
            </Button>
            <Button variant="primary" disabled={busy} onClick={() => void applyRemoteControl(true)}>
              Turn on
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <ControlLogDialog open={logOpen} onClose={() => setLogOpen(false)} />
    </>
  );
}
