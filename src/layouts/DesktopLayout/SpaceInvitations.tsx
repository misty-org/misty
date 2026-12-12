import { Check, X } from "lucide-react";
import { useState } from "react";
import { shellSwitchSpace } from "@/shell/shell_navigation_port";
import { useUserStore } from "@/features/account";
import {
  blockedBySecondFactor,
  notifyJoinPending,
  notifySecondFactorNeeded,
  useSpacesStore,
} from "@/features/spaces";
import { IconButton, ListRow, NavGroupHeading, notify } from "@misty/ui";
import { chatSectionClass } from "./styles";

export function SpaceInvitations() {
  const invitations = useSpacesStore((state) => state.invitations);
  const respondInvite = useSpacesStore((state) => state.respondInvite);
  const [answering, setAnswering] = useState<string | null>(null);
  if (!invitations.length) return null;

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

  return (
    <section className={chatSectionClass} aria-label="Invitations">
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
    </section>
  );
}
