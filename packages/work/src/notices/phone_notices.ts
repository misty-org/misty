import type { ServerRequest } from "../conversation/conversations_api";
import type { SpaceNotices } from "../spaces/message_notices";

/** Which news of the owner's agents reaches a phone. */
export type AgentNotices = "all" | "needs_you" | "off";

export const agentNoticeChoices: { value: AgentNotices; label: string }[] = [
  { value: "all", label: "Needs you or finishes" },
  { value: "needs_you", label: "Needs you" },
  { value: "off", label: "Off" },
];

/** What a phone wants to be told. The server keeps it with the phone's session and holds back the rest. */
export type PhoneNoticeFilter = { spaces: SpaceNotices; agents: AgentNotices; muted: string[] };

export const saveNoticeFilter = (request: ServerRequest, filter: PhoneNoticeFilter) =>
  request<void>("/me/sessions/current/push/filter", {
    method: "PUT",
    body: JSON.stringify(filter),
  });

/** Says that the owner has Misty open here, so what agents did until now isn't news. */
export const sawAgentNotices = (request: ServerRequest) =>
  request<void>("/me/sessions/current/push/seen", { method: "PUT" });

/** Where a notice leads. */
export type NoticePlace =
  | { kind: "chat"; spaceId: string; conversationId: string }
  | { kind: "conversation"; id: string }
  | { kind: "work" }
  | { kind: "security" };

const text = (value: unknown) => (typeof value === "string" ? value : "");

/** Reads the "misty" part of a notice. It comes from outside the app, so anything unexpected leads nowhere. */
export function noticePlace(notice: unknown): NoticePlace | undefined {
  if (!notice || typeof notice !== "object") return;
  const { code, space, channel, conversation } = notice as Record<string, unknown>;
  if (code === "chat") {
    const [spaceId, conversationId] = [text(space), text(channel)];
    return spaceId && conversationId
      ? {
          kind: "chat",
          spaceId,
          conversationId: conversationId === "everyone" ? "" : conversationId,
        }
      : undefined;
  }
  if (code === "agents")
    return text(conversation) ? { kind: "conversation", id: text(conversation) } : { kind: "work" };
  if (text(code).startsWith("security.")) return { kind: "security" };
}
