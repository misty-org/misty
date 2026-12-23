import type { SpaceMessage } from "@/features/spaces/api/dto/entities";

const claimMark = "Working on:";

/** What a person's message says they have started on, such as "Working on: the login page". */
export function claimedWork(
  message: Pick<SpaceMessage, "sender_kind" | "content" | "origin">,
): string | undefined {
  if (message.sender_kind !== "person" || message.origin?.kind) return undefined;
  const text = message.content
    .map((span) =>
      span.type === "text" ? span.text : span.type === "mention" ? `@${span.label}` : span.label,
    )
    .join("")
    .trimStart();
  if (text.slice(0, claimMark.length).toLowerCase() !== claimMark.toLowerCase()) return undefined;
  return text.slice(claimMark.length).trim().replace(/\s+/g, " ") || undefined;
}
