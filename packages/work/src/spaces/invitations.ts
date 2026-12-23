import type { createSpaceMembersAPI } from "./members_api";
import type { SpaceJoinRequest } from "./security_api";
import type { SpaceInvitation } from "./space_types";

export function invitationName(invitation: SpaceInvitation): string {
  return invitation.invited_user_name || invitation.invited_email;
}

export function expiresLine(expiresAt: string, now: number): string {
  const days = Math.ceil((Date.parse(expiresAt) - now) / 86_400_000);
  if (days <= 1) return "Expires today";
  if (days === 2) return "Expires tomorrow";
  return `Expires in ${days} days`;
}

/** Invites whoever was typed: an email address, or someone's username. */
export async function inviteTyped(
  api: Pick<ReturnType<typeof createSpaceMembersAPI>, "invite" | "inviteByUsername">,
  spaceId: string,
  typed: string,
) {
  const who = typed.trim();
  if (/^[^\s@]+@[^\s@]+$/.test(who)) return { who, invitation: await api.invite(spaceId, who) };
  const username = who.replace(/^@/, "");
  return { who: username, invitation: await api.inviteByUsername(spaceId, username) };
}

export const requestLine = (request: SpaceJoinRequest) =>
  request.invited_by_name ? `Invited by ${request.invited_by_name}` : "Waiting to join";
