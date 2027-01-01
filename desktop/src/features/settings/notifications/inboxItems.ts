import type { BotIconState } from "@misty-ui/desktop";
import type { NotificationSeverity } from "@misty/live/notices/phoneNotices";
import {
  countUnreadEnabledNotifications,
  notificationNeedsYou,
  type NotificationItem,
} from "./notificationCenterStore";

/** Something that waits for the person right now, and leaves the Inbox by itself once they have answered. */
export interface LiveInboxItem {
  id: string;
  severity: NotificationSeverity;
  title: string;
  detail?: string;
  route: string;
  engine?: string;
  botId?: string;
  avatar?: string | null;
  botState?: BotIconState;
}

/** A live agent or Bot that is currently working or recently finished. */
export interface LiveInboxActivityItem {
  id: string;
  title: string;
  detail?: string;
  route: string;
  engine?: string;
  botId?: string;
  avatar?: string | null;
  botState?: BotIconState;
}

/** Misty's own update, which stands above everything else. */
export interface InboxUpdateNotice {
  label: string;
  version?: string | null;
  /** How much of it has been downloaded, in percent. */
  progress?: number | null;
  retryOnly: boolean;
  onActivate(): void;
}

/** What is saved and isn't already said by a live row for the same route. */
const savedBeside = (history: readonly NotificationItem[], live: readonly { route: string }[]) => {
  const routes = new Set(live.map((item) => item.route));
  return history.filter((item) => !item.route || !routes.has(item.route));
};

/** Whether every word is somewhere in what the row says or whom it is from. */
const matches = (words: readonly string[], ...said: (string | undefined)[]) => {
  const text = said.filter(Boolean).join(" ").toLowerCase();
  return words.every((word) => text.includes(word));
};

/** The Inbox's groups, narrowed by a search: what needs you, what's working, and updates. */
export function inboxGroups(
  history: readonly NotificationItem[],
  live: readonly LiveInboxItem[],
  search: string,
  working: readonly LiveInboxActivityItem[] = [],
  done: readonly LiveInboxActivityItem[] = [],
) {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const activeRoutes = new Set([...live, ...working].map((item) => item.route));
  const uniqueDone = done.filter((item) => !activeRoutes.has(item.route));
  const saved = savedBeside(history, [...live, ...working, ...uniqueDone]).filter((item) =>
    matches(words, item.title, item.body, item.actorName, item.hostName),
  );
  return {
    waiting: live.filter((item) => matches(words, item.title, item.detail)),
    needsYou: saved.filter(notificationNeedsYou),
    working: working.filter((item) => matches(words, item.title, item.detail)),
    done: uniqueDone.filter((item) => matches(words, item.title, item.detail)),
    updates: saved.filter((item) => !notificationNeedsYou(item)),
  };
}

export const inboxCount = (
  history: readonly NotificationItem[],
  live: readonly LiveInboxItem[],
): number => live.length + countUnreadEnabledNotifications(savedBeside(history, live));
