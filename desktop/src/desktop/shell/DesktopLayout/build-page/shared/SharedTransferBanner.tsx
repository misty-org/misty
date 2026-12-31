import { useCallback, useEffect, useState } from "react";
import { Button, notify, Surface, Text, useNow } from "@misty-ui/desktop";
import type { Space } from "@/features/spaces";
import { errorText } from "@/shared/lib/format";
import {
  transferExpiryLabel,
  type SharedWorkspaceTransfer,
} from "@misty/work/spaces/sharedWorkspaceAccess";
import type { SharedWorkspace } from "@misty/work/spaces/sharedWorkspaces";
import { useSharedChanges } from "./sharedEvents";
import { useSpacePeople } from "./sharedPeople";
import {
  acceptSharedTransfer,
  cancelSharedTransfer,
  declineSharedTransfer,
  loadSharedWorkspaceTransfers,
  loadSpaceSharedTransfers,
} from "./shareWorkspace";

/** Loads pending incoming shared-workspace transfers for a Space via `listSpaceTransfers(spaceId)`. */
export function useIncomingSpaceTransfers(spaceId: string | undefined) {
  const [transfers, setTransfers] = useState<SharedWorkspaceTransfer[]>([]);

  const reload = useCallback(() => {
    if (!spaceId) {
      setTransfers([]);
      return;
    }
    void loadSpaceSharedTransfers(spaceId)
      .then((list) =>
        setTransfers(list.filter((item) => item.status === "pending" && item.can_accept)),
      )
      .catch(() => undefined);
  }, [spaceId]);

  useEffect(() => {
    reload();
  }, [reload]);

  useSharedChanges(spaceId, () => reload());

  return { transfers, reload };
}

/**
 * Surfaces pending incoming ownership transfers across the Space so recipients without prior
 * workspace access can still inspect and accept or decline them.
 */
export function SpaceIncomingTransfersBanner({
  space,
  userId,
  excludeWorkspaceId,
  compact = false,
  transfers: transfersProp,
  onReload,
  onAccepted,
}: {
  space: Space | null | undefined;
  userId: string;
  excludeWorkspaceId?: string;
  compact?: boolean;
  transfers?: readonly SharedWorkspaceTransfer[];
  onReload?(): void;
  onAccepted?(workspace: SharedWorkspace): void;
}) {
  const loaded = useIncomingSpaceTransfers(transfersProp !== undefined ? undefined : space?.id);
  const transfers = transfersProp ?? loaded.transfers;
  const reload = onReload ?? loaded.reload;
  const [busyId, setBusyId] = useState<string | null>(null);
  const people = useSpacePeople(space?.id ?? "");
  const now = useNow();

  const visible = excludeWorkspaceId
    ? transfers.filter((item) => item.workspace_id !== excludeWorkspaceId)
    : transfers;

  if (!space || visible.length === 0) return null;

  const resolveName = (id: string | undefined, fallback: string | undefined, empty: string) => {
    const known = id ? people.nameOf(id) : "Someone";
    if (known !== "Someone") return known;
    return fallback || empty;
  };

  const accept = async (transfer: SharedWorkspaceTransfer) => {
    if (busyId) return;
    setBusyId(transfer.id);
    try {
      const result = await acceptSharedTransfer(space.id, transfer.id);
      notify({
        message: `Ownership of “${result.workspace?.name || transfer.workspace_name || "workspace"}” transferred`,
      });
      reload();
      if (result.workspace) onAccepted?.(result.workspace);
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusyId(null);
    }
  };

  const decline = async (transfer: SharedWorkspaceTransfer) => {
    if (busyId) return;
    setBusyId(transfer.id);
    try {
      await declineSharedTransfer(space.id, transfer.id);
      notify({ message: "Transfer request declined" });
      reload();
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div className={compact ? "flex flex-col gap-1.5 px-2 pb-1.5" : "flex flex-col gap-2"}>
      {visible.map((transfer) => {
        const fromName =
          transfer.from_user_id === userId
            ? "You"
            : resolveName(transfer.from_user_id, transfer.from_username, "Someone");
        const wsName = transfer.workspace_name || "a shared workspace";
        const targetLabel = transfer.to_team_id ? transfer.to_team_name || "your team" : "you";
        const expiry = transferExpiryLabel(transfer.expires_at, now);
        const busy = busyId === transfer.id;
        return (
          <Surface
            key={transfer.id}
            tone="card"
            edge="hairline"
            radius="lg"
            className={
              compact
                ? "flex min-w-0 flex-col gap-1.5 px-2.5 py-2"
                : "flex min-w-0 items-center justify-between gap-3 px-3 py-2"
            }
          >
            <div className="grid min-w-0 gap-0.5">
              <Text size={compact ? "meta" : "control"} weight="medium" wrap>
                {fromName} offered “{wsName}” to {targetLabel}
              </Text>
              <Text size={compact ? "caption" : "meta"} tone="muted" wrap>
                Pending ownership transfer, {expiry}.
              </Text>
              {transfer.message ? (
                <Text size={compact ? "caption" : "meta"} wrap>
                  {transfer.message}
                </Text>
              ) : null}
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
              <Button
                size={compact ? "sm" : undefined}
                variant="secondary"
                disabled={busy}
                onClick={() => void decline(transfer)}
              >
                Decline
              </Button>
              <Button
                size={compact ? "sm" : undefined}
                variant="primary"
                disabled={busy}
                onClick={() => void accept(transfer)}
              >
                Accept
              </Button>
            </div>
          </Surface>
        );
      })}
    </div>
  );
}

/** Shows an incoming or outgoing pending ownership transfer for a shared workspace. */
export function SharedTransferBanner({
  space,
  workspace,
  userId,
}: {
  space: Space;
  workspace: SharedWorkspace;
  userId: string;
}) {
  const [transfers, setTransfers] = useState<SharedWorkspaceTransfer[]>([]);
  const [busy, setBusy] = useState(false);
  const people = useSpacePeople(space.id);
  const now = useNow();

  const reload = useCallback(() => {
    void loadSharedWorkspaceTransfers(space.id, workspace.id)
      .then(setTransfers)
      .catch(() => undefined);
  }, [space.id, workspace.id]);

  useEffect(() => {
    reload();
  }, [reload]);

  useSharedChanges(space.id, (change) => {
    if (!change.workspaceId || change.workspaceId === workspace.id) reload();
  });

  const pending = transfers.find((item) => item.status === "pending");
  if (!pending) return null;

  const resolveName = (id: string | undefined, fallback: string | undefined, empty: string) => {
    const known = id ? people.nameOf(id) : "Someone";
    if (known !== "Someone") return known;
    return fallback || empty;
  };
  const fromName =
    pending.from_user_id === userId
      ? "You"
      : resolveName(pending.from_user_id, pending.from_username, "Someone");
  const targetName = pending.to_team_id
    ? pending.to_team_name || "the chosen team"
    : pending.to_user_id === userId
      ? "you"
      : resolveName(pending.to_user_id, pending.to_username, "the recipient");
  const expiry = transferExpiryLabel(pending.expires_at, now);

  const accept = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await acceptSharedTransfer(space.id, pending.id);
      notify({ message: `Ownership of “${workspace.name}” transferred` });
      reload();
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };

  const decline = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await declineSharedTransfer(space.id, pending.id);
      notify({ message: "Transfer request declined" });
      reload();
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };

  const cancel = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await cancelSharedTransfer(space.id, pending.id);
      notify({ message: "Transfer request canceled" });
      reload();
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };

  const headline = pending.can_accept
    ? pending.to_team_id
      ? `${fromName} asked ${targetName} to take over this workspace`
      : `${fromName} asked you to take over this workspace`
    : pending.can_cancel
      ? `Waiting for ${targetName} to accept ownership`
      : `Ownership transfer to ${targetName} is pending`;

  const detail = pending.can_accept
    ? `Accepting transfers conversation history and shared branch setup, and narrows access to ${targetName}. ${expiry}.`
    : `The workspace stays editable until accepted. ${expiry}.`;

  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="lg"
      className="flex min-w-0 items-center justify-between gap-3 px-3 py-2"
    >
      <div className="grid min-w-0 gap-0.5">
        <Text size="control" weight="medium" wrap>
          {headline}
        </Text>
        <Text size="meta" tone="muted" wrap>
          {detail}
        </Text>
        {pending.message ? (
          <Text size="meta" wrap>
            {pending.message}
          </Text>
        ) : null}
      </div>
      {pending.can_accept || pending.can_cancel ? (
        <div className="flex shrink-0 items-center gap-2">
          {pending.can_cancel && !pending.can_accept ? (
            <Button variant="secondary" disabled={busy} onClick={() => void cancel()}>
              Cancel request
            </Button>
          ) : null}
          {pending.can_accept ? (
            <>
              <Button variant="secondary" disabled={busy} onClick={() => void decline()}>
                Decline
              </Button>
              <Button variant="primary" disabled={busy} onClick={() => void accept()}>
                Accept
              </Button>
            </>
          ) : null}
        </div>
      ) : null}
    </Surface>
  );
}
