import type { BotIconState } from "@misty/ui";
import type { NotificationSeverity } from "@misty/work/notices/phone_notices";
import {
  countUnreadEnabledNotifications,
  notificationNeedsYou,
  type NotificationItem,
} from "@/features/notifications";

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

/** Misty's own update, which stands above everything else. */
export interface InboxUpdateNotice {
  label: string;
  version?: string | null;
  /** How much of it has been downloaded, in percent. */
  progress?: number | null;
  retryOnly: boolean;
  onActivate(): void;
}

/** What is saved and isn't already said by something that waits right now. */
const savedBeside = (history: readonly NotificationItem[], live: readonly LiveInboxItem[]) => {
  const routes = new Set(live.map((item) => item.route));
  return history.filter((item) => !item.route || !routes.has(item.route));
};

/** Whether every word is somewhere in what the row says or whom it is from. */
const matches = (words: readonly string[], ...said: (string | undefined)[]) => {
  const text = said.filter(Boolean).join(" ").toLowerCase();
  return words.every((word) => text.includes(word));
};

/** The Inbox's two groups, narrowed by a search. Newest first, with what waits right now on top. */
export function inboxGroups(
  history: readonly NotificationItem[],
  live: readonly LiveInboxItem[],
  search: string,
) {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const saved = savedBeside(history, live).filter((item) =>
    matches(words, item.title, item.body, item.actorName, item.hostName),
  );
  return {
    waiting: live.filter((item) => matches(words, item.title, item.detail)),
    needsYou: saved.filter(notificationNeedsYou),
    updates: saved.filter((item) => !notificationNeedsYou(item)),
  };
}

export const inboxCount = (
  history: readonly NotificationItem[],
  live: readonly LiveInboxItem[],
): number => live.length + countUnreadEnabledNotifications(savedBeside(history, live));
