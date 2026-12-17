import { LogOut } from "lucide-react";
import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  MenuItem,
  OptionSelect,
  PaneLoading,
  Text,
  notify,
  useNow,
} from "@misty/ui";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { openDeviceApproval } from "@/features/account/devices/device_approval_store";
import type { AccountSessionRow } from "@/features/account/api/account_types";
import { onWindowFocus } from "@/shared/platform/window_focus";
import { errorText } from "@/shared/lib/format";
import { platformNames, sessionName } from "./session_names";
import { useSessionsStore } from "./sessions_store";
import { useUserStore } from "@/features/account/sessions/use_user_store";
import { readAPISessionGeneration } from "@/api/client/session";

function activeWords(at: string, now: number) {
  const then = Date.parse(at);
  if (Number.isNaN(then)) return "";
  const minutes = Math.max(0, Math.floor((now - then) / 60_000));
  if (minutes < 2) return "Active now";
  if (minutes < 60) return `Active ${minutes} minutes ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return hours === 1 ? "Active an hour ago" : `Active ${hours} hours ago`;
  const days = Math.floor(hours / 24);
  if (days < 30) return days === 1 ? "Active yesterday" : `Active ${days} days ago`;
  return `Active ${new Date(then).toLocaleDateString(undefined, { month: "short", day: "numeric" })}`;
}

function where(session: AccountSessionRow) {
  return session.client === "cli"
    ? "Command line"
    : session.app_version
      ? `${platformNames[session.platform] ?? "Misty"} app ${session.app_version}`
      : platformNames[session.platform];
}

function when(session: AccountSessionRow, now: number) {
  return session.current ? "This device" : activeWords(session.last_used_at, now);
}

type Asking = { kind: "one"; session: AccountSessionRow } | { kind: "others"; ids: string[] };

function SignOutDialog(props: { asking: Asking | null; onClose(): void }) {
  const signOut = useSessionsStore((state) => state.signOut);
  const signOutOthers = useSessionsStore((state) => state.signOutOthers);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const asking = props.asking;
  const close = () => {
    if (busy) return;
    setError("");
    props.onClose();
  };
  const confirm = async () => {
    if (!asking) return;
    setBusy(true);
    setError("");
    try {
      if (asking.kind === "one") {
        await signOut(asking.session.id);
        notify({ message: `${sessionName(asking.session)} was signed out.` });
      } else {
        const count = await signOutOthers();
        notify({
          message:
            count === 1
              ? "1 other session was signed out."
              : `${count} other sessions were signed out.`,
        });
      }
      setBusy(false);
      props.onClose();
    } catch (reason) {
      setBusy(false);
      setError(errorText(reason));
    }
  };
  return (
    <Dialog open={Boolean(asking)} onOpenChange={(open) => (open ? undefined : close())}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>
            {asking?.kind === "one"
              ? `Sign out of ${sessionName(asking.session)}?`
              : asking?.ids.length === 1
                ? "Sign out of 1 other session?"
                : `Sign out of ${asking?.ids.length ?? 0} other sessions?`}
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-2">
          <Text as="p" size="body" tone="muted" wrap className="m-0">
            {asking?.kind === "one"
              ? "It has to sign in again to reach your account."
              : "Every other device has to sign in again to reach your account."}
          </Text>
          <FieldError message={error} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy} onClick={() => void confirm()}>
            Sign out
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function SessionsSection({ filterByDevice = false }: { filterByDevice?: boolean } = {}) {
  const user = useUserStore((state) => state.me?.id ?? state.accountId);
  return (
    <ScopedSessions
      key={JSON.stringify([user, readAPISessionGeneration()])}
      filterByDevice={filterByDevice}
    />
  );
}

function ScopedSessions({ filterByDevice }: { filterByDevice: boolean }) {
  const sessions = useSessionsStore((state) => state.sessions);
  const error = useSessionsStore((state) => state.error);
  const load = useSessionsStore((state) => state.load);
  const now = useNow();
  const [asking, setAsking] = useState<Asking | null>(null);
  const [device, setDevice] = useState("");
  useEffect(() => {
    void load();
    return onWindowFocus(() => void load());
  }, [load]);

  const choices = new Map<string, string>();
  if (filterByDevice)
    for (const session of sessions ?? []) {
      if (session.device_id && (!choices.has(session.device_id) || session.current))
        choices.set(
          session.device_id,
          sessionName(session) + (session.current ? " (this device)" : ""),
        );
    }
  const matches = sessions?.filter((session) => !device || session.device_id === device);
  const others = sessions?.filter((session) => !session.current) ?? [];
  const visible =
    !asking ||
    (asking.kind === "one"
      ? matches?.some((row) => !row.current && row.id === asking.session.id)
      : !device &&
        others.length === asking.ids.length &&
        others.every((row) => asking.ids.includes(row.id)));
  return (
    <>
      {filterByDevice && sessions && (device || choices.size > 0) && (
        <Row label="Filter sessions by device">
          <OptionSelect
            aria-label="Filter sessions by device"
            value={device}
            onValueChange={(value) => {
              setAsking(null);
              setDevice(value);
            }}
            options={[
              { value: "", label: "All devices" },
              ...(device && !choices.has(device)
                ? [{ value: device, label: "Unavailable device", disabled: true }]
                : []),
              ...Array.from(choices, ([value, label]) => ({ value, label })),
            ]}
          />
        </Row>
      )}
      {matches ? (
        matches.map((session) => (
          <Row
            key={session.id}
            label={sessionName(session)}
            description={where(session)}
            menu={
              session.current ? undefined : (
                <MenuItem
                  icon={LogOut}
                  label="Sign out"
                  onSelect={() => setAsking({ kind: "one", session })}
                />
              )
            }
          >
            <Text size="meta" tone="muted">
              {when(session, now)}
            </Text>
          </Row>
        ))
      ) : (
        <PaneLoading
          label="Loading sessions"
          inline
          what="your sessions"
          error={error || null}
          onRetry={() => void load()}
        />
      )}
      {device && !matches?.length && <Row label="No active sessions on that device">{null}</Row>}
      {!device && others.length > 1 ? (
        <Row label="Sign out of other sessions">
          <Button
            variant="secondary"
            onClick={() => setAsking({ kind: "others", ids: others.map((session) => session.id) })}
          >
            Sign out all…
          </Button>
        </Row>
      ) : null}
      <Row label="Sign in a device" description="Approve a device running misty login">
        <Button variant="secondary" onClick={() => openDeviceApproval()}>
          Enter code
        </Button>
      </Row>
      <SignOutDialog asking={visible ? asking : null} onClose={() => setAsking(null)} />
    </>
  );
}
