import { Check, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  createSharedWorkspaceAccessApi,
  type SharedWorkspaceInvite,
} from "@misty/work/spaces/sharedWorkspaceAccess";
import { subscribeAccountEvents } from "@/api/accountEvents";
import { apiRequest } from "@/api/client/request";
import { shellSwitchSpace } from "@/shell/shellNavigationPort";
import { useUserStore } from "@/features/account";
import {
  blockedBySecondFactor,
  notifyJoinPending,
  notifySecondFactorNeeded,
  useSpacesStore,
} from "@/features/spaces";
import { IconButton, ListRow, NavGroupHeading, notify } from "@misty-ui/desktop";

export function SpaceInvitations() {
  const invitations = useSpacesStore((state) => state.invitations);
  const respondInvite = useSpacesStore((state) => state.respondInvite);
  const accessApi = useMemo(() => createSharedWorkspaceAccessApi(apiRequest), []);
  const [workspaceInvites, setWorkspaceInvites] = useState<SharedWorkspaceInvite[]>([]);
  const [answering, setAnswering] = useState<string | null>(null);

  const loadWorkspaceInvites = useCallback(async () => {
    const accountId = useUserStore.getState().me?.id;
    if (!accountId) {
      setWorkspaceInvites([]);
      return;
    }
    try {
      const incoming = await accessApi.incomingInvites();
      setWorkspaceInvites(incoming.filter((invite) => invite.status === "pending"));
    } catch {
      // Offline or unauthenticated: leave current invites untouched.
    }
  }, [accessApi]);

  useEffect(() => {
    let active = true;
    const refresh = () => {
      if (!active) return;
      void loadWorkspaceInvites();
    };
    refresh();
    const accountId = useUserStore.getState().me?.id;
    const unsubAccount = accountId
      ? subscribeAccountEvents(accountId, ({ topic }) => {
          if (topic === "reset" || topic === "workspaces") refresh();
        })
      : () => {};
    const unsubUser =
      typeof useUserStore.subscribe === "function" ? useUserStore.subscribe(refresh) : () => {};
    window.addEventListener("focus", refresh);
    return () => {
      active = false;
      unsubAccount();
      unsubUser();
      window.removeEventListener("focus", refresh);
    };
  }, [loadWorkspaceInvites]);

  if (!invitations.length && !workspaceInvites.length) return null;

  const respond = async (inviteId: string, spaceId: string, spaceName: string, accept: boolean) => {
    setAnswering(inviteId);
    try {
      const outcome = await respondInvite(inviteId, accept);
      if (outcome === "pending") notifyJoinPending(spaceName);
      if (outcome !== "joined") return;
      shellSwitchSpace(spaceId);
      if (!useUserStore.getState().me?.second_factor && (await blockedBySecondFactor(spaceId)))
        notifySecondFactorNeeded(spaceName);
    } catch {
      notify({
        message: accept
          ? "The invitation couldn't be accepted."
          : "The invitation couldn't be declined.",
        tone: "error",
      });
    } finally {
      setAnswering(null);
    }
  };

  const respondWorkspaceInvite = async (invite: SharedWorkspaceInvite, accept: boolean) => {
    const busyKey = `ws:${invite.id}`;
    setAnswering(busyKey);
    try {
      await accessApi.respondInvite(invite.id, accept ? "accept" : "decline");
      setWorkspaceInvites((prev) => prev.filter((item) => item.id !== invite.id));
      const label = invite.workspace_name || "shared workspace";
      if (accept) {
        notify({ message: `Joined ${label}.` });
        if (invite.space_id) shellSwitchSpace(invite.space_id);
      } else {
        notify({ message: `Declined invitation to ${label}.` });
      }
    } catch {
      notify({
        message: accept
          ? "The shared workspace invitation couldn't be accepted."
          : "The shared workspace invitation couldn't be declined.",
        tone: "error",
      });
    } finally {
      setAnswering(null);
    }
  };

  return (
    <section className="flex flex-none flex-col gap-0.5" aria-label="Invitations">
      <NavGroupHeading name="Invitations" />
      {invitations.map((invite) => (
        <ListRow
          key={invite.id}
          label={invite.space_name}
          description={invite.inviter_name ? `From ${invite.inviter_name}` : undefined}
          trailing={
            <>
              <IconButton
                label="Accept"
                disabled={answering === invite.id}
                onClick={() => void respond(invite.id, invite.space_id, invite.space_name, true)}
              >
                <Check />
              </IconButton>
              <IconButton
                label="Decline"
                disabled={answering === invite.id}
                onClick={() => void respond(invite.id, invite.space_id, invite.space_name, false)}
              >
                <X />
              </IconButton>
            </>
          }
        />
      ))}
      {workspaceInvites.map((invite) => {
        const busyKey = `ws:${invite.id}`;
        const parts = [
          invite.space_name ? `Shared workspace in ${invite.space_name}` : "Shared workspace",
          invite.inviter_name ? `from ${invite.inviter_name}` : "",
        ].filter(Boolean);
        return (
          <ListRow
            key={busyKey}
            label={invite.workspace_name || "Shared workspace"}
            description={parts.join(" ")}
            trailing={
              <>
                <IconButton
                  label="Accept"
                  disabled={answering === busyKey}
                  onClick={() => void respondWorkspaceInvite(invite, true)}
                >
                  <Check />
                </IconButton>
                <IconButton
                  label="Decline"
                  disabled={answering === busyKey}
                  onClick={() => void respondWorkspaceInvite(invite, false)}
                >
                  <X />
                </IconButton>
              </>
            }
          />
        );
      })}
    </section>
  );
}
