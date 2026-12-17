// Thread-scoped host adapted from T3 Code GuestShareDialogHost and guestShareDialogState.
import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { GuestLinksDialog, type GuestLinksDialogProps } from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { currentAPIBase, useServerChoice } from "@/api/deployment/server_choice";
import { onSpaceWindowSwitch, useProfileWindowStore } from "@/features/app-windows";
import {
  createGuestSession,
  guestFailure,
  type GuestTarget,
  type GuestLinksState,
} from "./guest_links";

type Session = ReturnType<typeof createGuestSession>;
type Run = (session: Session) => Promise<GuestLinksState | void>;

export function GuestLinksController({
  target,
  spaceName,
  threadName,
  onClose,
}: {
  target: GuestTarget;
  spaceName: string;
  threadName: string;
  onClose(): void;
}) {
  const current = useRef<Session>(undefined);
  const pending = useRef(false);
  const [state, setState] = useState<GuestLinksState>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState<GuestLinksDialogProps["busy"]>("checking");
  const [copied, setCopied] = useState(false);
  const run = useCallback(async (kind: NonNullable<GuestLinksDialogProps["busy"]>, work: Run) => {
    const session = current.current;
    if (!session || pending.current) return false;
    pending.current = true;
    setBusy(kind);
    setCopied(false);
    setError(undefined);
    try {
      const update = await work(session);
      if (current.current !== session) return false;
      if (update) setState(update);
      else if (kind === "copying") setCopied(true);
      return true;
    } catch (error) {
      if (current.current === session) {
        if (kind !== "copying") setState(undefined);
        setError(guestFailure(error, kind === "saving"));
      }
      return false;
    } finally {
      if (current.current === session) {
        pending.current = false;
        setBusy(undefined);
      }
    }
  }, []);
  const { account, spaceId, channelId, threadId, administrator } = target;
  useLayoutEffect(() => {
    const base = currentAPIBase();
    const session = createGuestSession({ account, spaceId, channelId, threadId, administrator });
    const clear = () => {
      session.dispose();
      current.current = undefined;
      pending.current = false;
    };
    const close = () => {
      clear();
      onClose();
    };
    current.current = session;
    const space = onSpaceWindowSwitch(close);
    const profile = useProfileWindowStore.subscribe((next, before) => {
      if (next.windowId !== before.windowId || next.profile.id !== before.profile.id) close();
    });
    const server = useServerChoice.subscribe(() => {
      if (currentAPIBase() !== base) close();
    });
    window.addEventListener(apiSessionInvalidEvent, close);
    void run("checking", (session) => session.load());
    return () => {
      clear();
      space();
      profile();
      server();
      window.removeEventListener(apiSessionInvalidEvent, close);
    };
  }, [account, spaceId, channelId, threadId, administrator, onClose, run]);

  return (
    <GuestLinksDialog
      spaceName={spaceName}
      threadName={threadName}
      administrator={target.administrator}
      enabled={state?.enabled}
      links={state?.links ?? []}
      freshId={state?.freshId}
      copied={copied}
      busy={busy}
      error={error}
      onClose={onClose}
      onRefresh={() => void run("checking", (session) => session.load())}
      onCreate={(options) => run("saving", (session) => session.create(options))}
      onCopy={() => void run("copying", (session) => session.copy())}
      onRevoke={(id) => run("saving", (session) => session.revoke(id))}
      onEnabledChange={(enabled) => run("saving", (session) => session.setEnabled(enabled))}
    />
  );
}
