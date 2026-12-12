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

type Asking = { kind: "one"; session: AccountSessionRow } | { kind: "others"; count: number };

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
              : asking?.count === 1
                ? "Sign out of 1 other session?"
                : `Sign out of ${asking?.count ?? 0} other sessions?`}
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

export function SessionsSection() {
  const sessions = useSessionsStore((state) => state.sessions);
  const error = useSessionsStore((state) => state.error);
  const load = useSessionsStore((state) => state.load);
  const now = useNow();
  const [asking, setAsking] = useState<Asking | null>(null);
  useEffect(() => {
    void load();
    return onWindowFocus(() => void load());
  }, [load]);

  const others = sessions?.filter((session) => !session.current) ?? [];
  return (
    <>
      {sessions ? (
        sessions.map((session) => (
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
      {others.length > 1 ? (
        <Row label="Sign out of other sessions">
          <Button
            variant="secondary"
            onClick={() => setAsking({ kind: "others", count: others.length })}
          >
            Sign out all…
          </Button>
        </Row>
      ) : null}
      <Row label="Sign in a device" description="Approve a computer running misty login">
        <Button variant="secondary" onClick={() => openDeviceApproval()}>
          Enter code
        </Button>
      </Row>
      <SignOutDialog asking={asking} onClose={() => setAsking(null)} />
    </>
  );
}
