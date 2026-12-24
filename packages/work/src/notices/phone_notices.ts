import type { ServerRequest } from "../conversation/conversations_api";
import type { SpaceNotices } from "../spaces/message_notices";

/** Which news of the owner's agents reaches a phone. */
export type AgentNotices = "all" | "needs_you" | "off";

export const agentNoticeChoices: { value: AgentNotices; label: string }[] = [
  { value: "all", label: "Needs you or finishes" },
  { value: "needs_you", label: "Needs you" },
  { value: "off", label: "Off" },
];

/** Which news about tasks reaches a phone. "aimed" leaves out comments that don't name the person. */
export type TaskNotices = "all" | "aimed" | "off";

export const taskNoticeChoices: { value: TaskNotices; label: string }[] = [
  { value: "all", label: "Assigned, mentions and comments" },
  { value: "aimed", label: "Assigned and mentions" },
  { value: "off", label: "Off" },
];

/** How early someone hears of a due date. */
export type DueReminder = "off" | "day" | "day_before" | "three_days";

export const dueReminderChoices: { value: DueReminder; label: string }[] = [
  { value: "off", label: "Off" },
  { value: "day", label: "On the day" },
  { value: "day_before", label: "A day before" },
  { value: "three_days", label: "Three days before" },
];

/** What a phone wants to be told. The server keeps it with the phone's session and holds back the rest. */
export type PhoneNoticeFilter = {
  spaces: SpaceNotices;
  agents: AgentNotices;
  tasks: TaskNotices;
  due: DueReminder;
  /** The phone's own, so due dates are told in its morning. */
  timezone: string;
  muted: string[];
};

export const saveNoticeFilter = (request: ServerRequest, filter: PhoneNoticeFilter) =>
  request<void>("/me/sessions/current/push/filter", {
    method: "PUT",
    body: JSON.stringify(filter),
  });

/** Says that the owner has Misty open here, so what happened to agents and tasks until now isn't news. */
export const sawNotices = (request: ServerRequest) =>
  request<void>("/me/sessions/current/push/seen", { method: "PUT" });

/** Where a notice leads. */
export type NoticePlace =
  | { kind: "chat"; spaceId: string; conversationId: string }
  | { kind: "conversation"; id: string }
  | { kind: "work" }
  | { kind: "task"; spaceId: string; id: string }
  | { kind: "tasks" }
  | { kind: "security" };

const text = (value: unknown) => (typeof value === "string" ? value : "");

/** Reads the "misty" part of a notice. It comes from outside the app, so anything unexpected leads nowhere. */
export function noticePlace(notice: unknown): NoticePlace | undefined {
  if (!notice || typeof notice !== "object") return;
  const { code, space, channel, conversation, task } = notice as Record<string, unknown>;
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
  if (code === "tasks")
    return text(task) && text(space)
      ? { kind: "task", spaceId: text(space), id: text(task) }
      : { kind: "tasks" };
  if (text(code).startsWith("security.")) return { kind: "security" };
}
