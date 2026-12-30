import {
  isNotificationSeverity,
  noticeKindOf,
  type NotificationSeverity,
} from "@misty/work/notices/phone_notices";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { severityEnabledForHost } from "@/shared/lib/notification_preferences";
import { playSeverityChime } from "@/shared/lib/sound_preferences";

export const MAX_NOTIFICATION_HISTORY = 200;
const DEDUPE_WINDOW_MS = 60_000;

export type NotificationSource =
  "agent" | "bot" | "shared_workspace" | "mention" | "task" | "system";

const VALID_SOURCES = new Set<string>([
  "agent",
  "bot",
  "shared_workspace",
  "mention",
  "task",
  "system",
]);

export interface NotificationItem {
  id: string;
  dedupeKey?: string;
  severity: NotificationSeverity;
  source: NotificationSource;
  title: string;
  body?: string;
  route?: string;
  hostDeviceId?: string;
  hostName?: string;
  actorName?: string;
  /** The agent it is about, for its logo. */
  engine?: string;
  /** The Bot it is about, for its face. */
  botId?: string;
  createdAt: number;
  read: boolean;
}

export interface RecordNotificationInput {
  id?: string;
  dedupeKey?: string;
  severity: NotificationSeverity;
  source: NotificationSource;
  title: string;
  body?: string;
  route?: string;
  hostDeviceId?: string;
  hostName?: string;
  actorName?: string;
  engine?: string;
  botId?: string;
  createdAt?: number;
  read?: boolean;
  /** Plays the configured severity chime when true (default true). */
  playSound?: boolean;
}

interface NotificationHistoryDoc {
  items: NotificationItem[];
}

function normalizeItem(raw: unknown): NotificationItem | null {
  if (!raw || typeof raw !== "object") return null;
  const record = raw as Partial<NotificationItem>;
  if (typeof record.id !== "string" || !record.id) return null;
  if (typeof record.title !== "string" || !record.title.trim()) return null;
  const severity: NotificationSeverity = isNotificationSeverity(record.severity)
    ? record.severity
    : "info";
  const source: NotificationSource =
    typeof record.source === "string" && VALID_SOURCES.has(record.source)
      ? (record.source as NotificationSource)
      : "system";
  const createdAt =
    typeof record.createdAt === "number" && Number.isFinite(record.createdAt)
      ? record.createdAt
      : Date.now();
  return {
    id: record.id,
    ...(typeof record.dedupeKey === "string" && record.dedupeKey
      ? { dedupeKey: record.dedupeKey }
      : {}),
    severity,
    source,
    title: record.title.trim().slice(0, 160),
    ...(typeof record.body === "string" && record.body.trim()
      ? { body: record.body.trim().slice(0, 280) }
      : {}),
    ...(typeof record.route === "string" && record.route.startsWith("/")
      ? { route: record.route }
      : {}),
    ...(typeof record.hostDeviceId === "string" && record.hostDeviceId
      ? { hostDeviceId: record.hostDeviceId }
      : {}),
    ...(typeof record.hostName === "string" && record.hostName
      ? { hostName: record.hostName }
      : {}),
    ...(typeof record.actorName === "string" && record.actorName
      ? { actorName: record.actorName }
      : {}),
    ...(typeof record.engine === "string" && record.engine ? { engine: record.engine } : {}),
    ...(typeof record.botId === "string" && record.botId ? { botId: record.botId } : {}),
    createdAt,
    read: Boolean(record.read),
  };
}

function trimHistory(items: NotificationItem[]): NotificationItem[] {
  return [...items].sort((a, b) => b.createdAt - a.createdAt).slice(0, MAX_NOTIFICATION_HISTORY);
}

/** Persisted recent notification history (up to 200 items, stored per device). */
export const useNotificationCenter = createDeviceSetting<NotificationHistoryDoc>({
  scope: "notification-center-history",
  defaults: { items: [] },
  normalize(stored) {
    if (!stored || typeof stored !== "object") return { items: [] };
    const rawItems = (stored as Partial<NotificationHistoryDoc>).items;
    if (!Array.isArray(rawItems)) return { items: [] };
    const normalized: NotificationItem[] = [];
    const seen = new Set<string>();
    for (const entry of rawItems) {
      const item = normalizeItem(entry);
      if (!item || seen.has(item.id)) continue;
      seen.add(item.id);
      normalized.push(item);
    }
    return { items: trimHistory(normalized) };
  },
});

let sequence = 0;
function nextNotificationId(): string {
  sequence += 1;
  return `ntf_${Date.now().toString(36)}_${sequence.toString(36)}`;
}

/**
 * Records a notification in the Inbox's saved history and optionally plays the
 * matching Web Audio chime (when that severity is enabled for alerts on this computer/host).
 */
export function recordNotification(input: RecordNotificationInput): NotificationItem | null {
  const title = input.title.trim().slice(0, 160);
  if (!title) return null;
  const now = input.createdAt ?? Date.now();
  let created: NotificationItem | null = null;
  let shouldPlay = input.playSound !== false;

  useNotificationCenter.getState().set((current) => {
    const existingIndex = input.dedupeKey
      ? current.items.findIndex(
          (item) =>
            item.dedupeKey === input.dedupeKey &&
            !item.read &&
            Math.abs(now - item.createdAt) < DEDUPE_WINDOW_MS,
        )
      : -1;

    if (existingIndex >= 0) {
      const existing = current.items[existingIndex]!;
      const updated: NotificationItem = {
        ...existing,
        title,
        ...(input.body !== undefined ? { body: input.body.trim().slice(0, 280) } : {}),
        ...(input.route !== undefined ? { route: input.route } : {}),
        createdAt: now,
      };
      created = updated;
      shouldPlay = false;
      const next = [...current.items];
      next.splice(existingIndex, 1);
      return { items: trimHistory([updated, ...next]) };
    }

    const item: NotificationItem = {
      id: input.id || nextNotificationId(),
      ...(input.dedupeKey ? { dedupeKey: input.dedupeKey } : {}),
      severity: input.severity,
      source: input.source,
      title,
      ...(input.body?.trim() ? { body: input.body.trim().slice(0, 280) } : {}),
      ...(input.route?.startsWith("/") ? { route: input.route } : {}),
      ...(input.hostDeviceId ? { hostDeviceId: input.hostDeviceId } : {}),
      ...(input.hostName ? { hostName: input.hostName } : {}),
      ...(input.actorName ? { actorName: input.actorName } : {}),
      ...(input.engine ? { engine: input.engine } : {}),
      ...(input.botId ? { botId: input.botId } : {}),
      createdAt: now,
      read: Boolean(input.read),
    };
    created = item;
    return { items: trimHistory([item, ...current.items]) };
  });

  if (shouldPlay && !input.read) {
    void playSeverityChime(input.severity, { hostDeviceId: input.hostDeviceId });
  }
  const emitted = created as NotificationItem | null;
  if (emitted && !input.read && typeof window !== "undefined") {
    window.dispatchEvent(
      new CustomEvent("misty:notification-recorded", {
        detail: {
          title: emitted.title,
          body: emitted.body,
          source: emitted.source,
          route: emitted.route,
          dedupeKey: emitted.dedupeKey,
          severity: emitted.severity,
        },
      }),
    );
  }
  return created;
}

export function markRead(id: string): void {
  useNotificationCenter.getState().set((current) => {
    let changed = false;
    const items = current.items.map((item) => {
      if (item.id !== id || item.read) return item;
      changed = true;
      return { ...item, read: true };
    });
    return changed ? { items } : current;
  });
}

export function markAllRead(): void {
  useNotificationCenter.getState().set((current) => {
    if (current.items.every((item) => item.read)) return current;
    return {
      items: current.items.map((item) => (item.read ? item : { ...item, read: true })),
    };
  });
}

/** The agent's chat is open, so what it had to say has been seen. */
export function markRouteRead(route: string): void {
  useNotificationCenter.getState().set((current) => {
    if (!current.items.some((item) => !item.read && item.route === route)) return current;
    return {
      items: current.items.map((item) =>
        !item.read && item.route === route ? { ...item, read: true } : item,
      ),
    };
  });
}

/** Removes notifications and gives back a function that puts them in again. */
export function removeNotifications(ids: readonly string[]): () => void {
  const gone = new Set(ids);
  const removed = useNotificationCenter.getState().value.items.filter((item) => gone.has(item.id));
  useNotificationCenter.getState().set((current) => ({
    items: current.items.filter((item) => !gone.has(item.id)),
  }));
  return () =>
    useNotificationCenter.getState().set((current) => {
      const here = new Set(current.items.map((item) => item.id));
      return {
        items: trimHistory([...current.items, ...removed.filter((item) => !here.has(item.id))]),
      };
    });
}

/** Whether it still waits for the person. Once they have read it, it is news like the rest. */
export function notificationNeedsYou(item: NotificationItem): boolean {
  return !item.read && noticeKindOf(item.severity) === "needs_you";
}

export function countUnreadEnabledNotifications(items: readonly NotificationItem[]): number {
  return items.filter(
    (item) => !item.read && severityEnabledForHost(item.severity, item.hostDeviceId),
  ).length;
}
