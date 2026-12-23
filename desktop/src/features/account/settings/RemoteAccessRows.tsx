// A device preference can outlive its host or a failed write. Read the
// permission the running local host actually enforces, including after a
// change in another Misty window. Never enable access from cached settings.
import { History } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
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
  PaneLoading,
  Switch,
  Text,
  notify,
} from "@misty/ui";
import { DesktopSettingsRow as Row, useDevicePreferences } from "@/features/settings";
import {
  readHostRemoteControl,
  readHostRemoteControlAudit,
  setHostRemoteControl,
} from "@/features/account/devices/host_remote_control";
import type { RemoteAuditEntry } from "@/features/account/devices/remote_control";
import { useUserStore } from "@/features/account/sessions/use_user_store";
import { isAPISessionTransitioning, readAPISessionGeneration } from "@/api/client/session";
import { isMobileApp } from "@/shared/platform/mobile";
import { onWindowFocus } from "@/shared/platform/window_focus";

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
  const [failed, setFailed] = useState(false);
  const [attempt, retry] = useState(0);

  useEffect(() => {
    if (!open) return;
    let current = true;
    setEntries([]);
    setFailed(false);
    setLoading(true);
    void readHostRemoteControlAudit(100)
      .then((list) => {
        if (current) setEntries(list);
      })
      .catch(() => {
        if (current) setFailed(true);
      })
      .finally(() => {
        if (current) setLoading(false);
      });
    return () => {
      current = false;
    };
  }, [open, attempt]);

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? undefined : onClose())}>
      <DialogContent tone="page">
        <DialogHeader>
          <DialogTitle>Control log</DialogTitle>
        </DialogHeader>
        <DialogBody>
          {loading || failed ? (
            <PaneLoading
              label="Reading control log"
              what="the control log"
              error={failed ? "Misty couldn’t read the control log." : null}
              onRetry={() => retry((n) => n + 1)}
            />
          ) : entries.length === 0 ? (
            <EmptyState title="No remote control requests recorded on this device yet" />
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

export function RemoteAccessRows() {
  const identity = useUserStore((state) => state.me?.id);
  if (!identity || isMobileApp()) return null;
  const generation = readAPISessionGeneration();
  return <HostAccess key={JSON.stringify([identity, generation])} generation={generation} />;
}

function HostAccess({ generation }: { generation: number }) {
  const editPreference = useDevicePreferences((state) => state.edit);
  const [allowRemote, setAllowed] = useState<boolean | null>();
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [logOpen, setLogOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const active = useRef(false);
  const changing = useRef(false);
  const version = useRef(0);
  const current = useCallback(
    () =>
      active.current && generation === readAPISessionGeneration() && !isAPISessionTransitioning(),
    [generation],
  );
  const check = useCallback(async () => {
    if (!current() || changing.current) return;
    const request = ++version.current;
    const enabled = await readHostRemoteControl().catch(() => null);
    if (current() && version.current === request) {
      setAllowed(enabled);
      if (enabled !== false) setConfirmOpen(false);
    }
  }, [current]);
  useLayoutEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);
  useEffect(() => {
    void check();
    return onWindowFocus(() => void check());
  }, [check]);
  const applyRemoteControl = async (enabled: boolean) => {
    if (!current() || changing.current || (enabled && (!confirmOpen || allowRemote !== false)))
      return;
    version.current++;
    changing.current = true;
    setBusy(true);
    try {
      await setHostRemoteControl(enabled);
      if (!current()) return;
      const actual = await readHostRemoteControl();
      if (!current()) return;
      setAllowed(actual);
      setConfirmOpen(false);
      if (actual !== enabled) throw Error();
      try {
        await editPreference("remote.allow_control", actual);
      } catch {
        if (current())
          notify({
            message:
              "Access changed on this computer. Misty couldn’t save the matching preference.",
            tone: "error",
          });
      }
    } catch {
      if (!current()) return;
      setAllowed(null);
      setConfirmOpen(false);
      notify({
        message: "Couldn’t confirm the current access setting. Check it again.",
        tone: "error",
      });
    } finally {
      changing.current = false;
      if (current()) setBusy(false);
    }
  };
  return (
    <>
      <Row
        label="Allow control from my other devices"
        description={
          allowRemote === null
            ? "Misty couldn’t verify access on this computer."
            : "Let your phone and other devices run agents and use terminals here."
        }
      >
        {allowRemote === undefined ? (
          <PaneLoading label="Checking remote access" inline />
        ) : allowRemote === null ? (
          <>
            <Button variant="secondary" disabled={busy} onClick={() => void check()}>
              Retry
            </Button>
            <Button
              variant="secondary"
              disabled={busy}
              onClick={() => void applyRemoteControl(false)}
            >
              Turn off
            </Button>
          </>
        ) : (
          <Switch
            aria-label="Allow control from my other devices"
            checked={allowRemote}
            disabled={busy}
            onCheckedChange={(next) => {
              if (next) setConfirmOpen(true);
              else void applyRemoteControl(false);
            }}
          />
        )}
      </Row>
      <Row label="Control log" description="Remote control requests received on this computer.">
        <Button variant="secondary" icon={History} onClick={() => setLogOpen(true)}>
          View log
        </Button>
      </Row>
      <Dialog
        open={confirmOpen}
        onOpenChange={(next) => (next ? undefined : setConfirmOpen(false))}
      >
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Allow control from your other devices?</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              Your phone and other devices signed in to your account can run your agents here,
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
