import type { ServerRequest } from "../conversation/conversations_api";
import type { SpaceNotices } from "../spaces/message_notices";

/** Canonical notification severities shared across desktop, host daemon, server, and phone. */
export const notificationSeverities = ["needs_action", "failure", "done", "info"] as const;
export type NotificationSeverity = (typeof notificationSeverities)[number];

export type SeverityToggleMap = Record<NotificationSeverity, boolean>;

export const DEFAULT_DESKTOP_SEVERITIES: SeverityToggleMap = {
  needs_action: true,
  failure: true,
  done: true,
  info: false,
};

export const DEFAULT_PHONE_SEVERITIES: SeverityToggleMap = {
  needs_action: true,
  failure: true,
  done: true,
  info: true,
};

/**
 * The two kinds of notification people see, search and choose between, everywhere in Misty. A severity says what
 * happened and is what computers and the server pass on; a kind says whether the person has to do something.
 */
export type NoticeKind = "needs_you" | "update";

export const noticeKinds: ReadonlyArray<{
  id: NoticeKind;
  label: string;
  description: string;
  severities: readonly NotificationSeverity[];
}> = [
  {
    id: "needs_you",
    label: "Needs you",
    description: "Questions, approvals, mentions, and work that stopped.",
    severities: ["needs_action", "failure"],
  },
  {
    id: "update",
    label: "Updates",
    description: "Finished work and other news.",
    severities: ["done", "info"],
  },
];

export const noticeKindOf = (severity: NotificationSeverity): NoticeKind =>
  severity === "needs_action" || severity === "failure" ? "needs_you" : "update";

const severitiesOf = (kind: NoticeKind) => noticeKinds.find(({ id }) => id === kind)!.severities;

/** A kind is on while any of its severities is, so choices made before there were kinds still count. */
export const noticeKindOn = (map: SeverityToggleMap, kind: NoticeKind): boolean =>
  severitiesOf(kind).some((severity) => map[severity]);

export const withNoticeKind = (
  map: SeverityToggleMap,
  kind: NoticeKind,
  on: boolean,
): SeverityToggleMap => ({
  ...map,
  ...Object.fromEntries(severitiesOf(kind).map((severity) => [severity, on])),
});

export function isNotificationSeverity(value: unknown): value is NotificationSeverity {
  return value === "needs_action" || value === "failure" || value === "done" || value === "info";
}

export function normalizeSeverityMap(raw: unknown, defaults: SeverityToggleMap): SeverityToggleMap {
  const next: SeverityToggleMap = { ...defaults };
  if (!raw || typeof raw !== "object") return next;
  const record = raw as Partial<Record<NotificationSeverity, unknown>>;
  for (const key of notificationSeverities) {
    if (typeof record[key] === "boolean") next[key] = record[key];
  }
  return next;
}

/** Which news of the owner's agents reaches a phone (legacy 3-way filter kept for backwards compat). */
export type AgentNotices = "all" | "needs_you" | "off";

/** Maps fine-grained severity toggles onto the legacy 3-way session filter value. */
export function agentNoticesFromSeverities(map: SeverityToggleMap): AgentNotices {
  if (!map.needs_action && !map.failure && !map.done && !map.info) return "off";
  if (map.done || map.info) return "all";
  return "needs_you";
}

/** Migrates a legacy 3-way phone setting to individual severity toggles. */
export function severitiesFromAgentNotices(
  agents: AgentNotices,
  base: SeverityToggleMap = DEFAULT_PHONE_SEVERITIES,
): SeverityToggleMap {
  if (agents === "off") {
    return { needs_action: false, failure: false, done: false, info: false };
  }
  if (agents === "needs_you") {
    return { needs_action: true, failure: true, done: false, info: false };
  }
  return { ...base };
}

/** One persisted per-host severity preference row from the server (`host_device_id === ""` is default). */
export interface HostNotificationPreference {
  host_device_id: string;
  severities: SeverityToggleMap;
  updated_at?: string;
}

export interface NotificationPreferencesResponse {
  default: SeverityToggleMap;
  hosts: Record<string, SeverityToggleMap>;
  preferences: HostNotificationPreference[];
}

export function resolveHostSeverities(
  prefs: {
    default: SeverityToggleMap;
    hosts: Readonly<Record<string, SeverityToggleMap | undefined>>;
  },
  hostDeviceId?: string,
): SeverityToggleMap {
  if (hostDeviceId && prefs.hosts[hostDeviceId]) {
    return prefs.hosts[hostDeviceId]!;
  }
  return prefs.default;
}

export const fetchNotificationPreferences = async (
  request: ServerRequest,
  fallbackDefaults: SeverityToggleMap = DEFAULT_PHONE_SEVERITIES,
): Promise<{ default: SeverityToggleMap; hosts: Record<string, SeverityToggleMap> }> => {
  const raw = await request<Partial<NotificationPreferencesResponse>>(
    "/me/notification-preferences",
  );
  const base = normalizeSeverityMap(raw?.default, fallbackDefaults);
  const hosts: Record<string, SeverityToggleMap> = {};
  if (raw?.hosts && typeof raw.hosts === "object") {
    for (const [hostId, entry] of Object.entries(raw.hosts)) {
      if (hostId) hosts[hostId] = normalizeSeverityMap(entry, base);
    }
  }
  if (Array.isArray(raw?.preferences)) {
    for (const row of raw.preferences) {
      if (!row || typeof row.host_device_id !== "string") continue;
      if (row.host_device_id === "") {
        Object.assign(base, normalizeSeverityMap(row.severities, fallbackDefaults));
      } else {
        hosts[row.host_device_id] = normalizeSeverityMap(row.severities, base);
      }
    }
  }
  return { default: base, hosts };
};

export const saveNotificationPreferences = (
  request: ServerRequest,
  hostDeviceId: string,
  severities: SeverityToggleMap,
) =>
  request<HostNotificationPreference>("/me/notification-preferences", {
    method: "PUT",
    body: JSON.stringify({ host_device_id: hostDeviceId, severities }),
  });

export const deleteHostNotificationPreferences = (request: ServerRequest, hostDeviceId: string) =>
  request<void>(`/me/notification-preferences?host_device_id=${encodeURIComponent(hostDeviceId)}`, {
    method: "DELETE",
  });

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
  | { kind: "shared_workspace"; spaceId: string; workspaceId: string; chatId?: string }
  | { kind: "artifact"; spaceId: string; artifactId: string }
  | { kind: "security" };

const text = (value: unknown) => (typeof value === "string" ? value : "");

/** Reads the "misty" part of a notice. It comes from outside the app, so anything unexpected leads nowhere. */
export function noticePlace(notice: unknown): NoticePlace | undefined {
  if (!notice || typeof notice !== "object") return;
  const { code, space, channel, thread, conversation, task } = notice as Record<string, unknown>;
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
  if (code === "shared_waiting") {
    const [spaceId, workspaceId, chatId] = [text(space), text(channel), text(thread)];
    return spaceId && workspaceId
      ? { kind: "shared_workspace", spaceId, workspaceId, ...(chatId ? { chatId } : {}) }
      : { kind: "work" };
  }
  if (code === "comment_mention") {
    const [spaceId, artifactId] = [text(space), text(channel)];
    return spaceId && artifactId ? { kind: "artifact", spaceId, artifactId } : undefined;
  }
  if (text(code).startsWith("security.")) return { kind: "security" };
}
