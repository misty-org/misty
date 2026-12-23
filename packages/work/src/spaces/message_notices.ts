/** Which Space messages notify a person: the ones aimed at them, all of them, or none. */
export type SpaceNotices = "mentions" | "all" | "off";

export const spaceNoticeChoices: { value: SpaceNotices; label: string }[] = [
  { value: "mentions", label: "Mentions" },
  { value: "all", label: "All" },
  { value: "off", label: "Off" },
];

/** Names one chat in a list of what is muted. A Space's own chat has no conversation. */
export const chatMuteId = (spaceId: string, conversationId = "") =>
  `${spaceId}/${conversationId || "everyone"}`;

/** A muted Space mutes every chat in it. */
export function noticesMuted(
  prefs: { muted: readonly string[] },
  spaceId: string,
  conversationId?: string,
): boolean {
  if (prefs.muted.includes(spaceId)) return true;
  return conversationId !== undefined && prefs.muted.includes(chatMuteId(spaceId, conversationId));
}

/** `muted` with one Space or chat added or taken out. */
export const withMuted = (muted: readonly string[], id: string, on: boolean): string[] => [
  ...muted.filter((each) => each !== id),
  ...(on ? [id] : []),
];
