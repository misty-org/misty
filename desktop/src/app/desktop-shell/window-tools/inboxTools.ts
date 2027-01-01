import { useSearchDialog } from "@app/shell/searchStore";
import {
  markRead,
  notificationNeedsYou,
  useNotificationCenter,
} from "@features/settings/notifications";
import { text } from "./askedChat";
import type { WindowTools } from "./windowTools";

const notices = () =>
  [...useNotificationCenter.getState().value.items].sort((a, b) => b.createdAt - a.createdAt);

export const inboxTools = {
  "inbox.list": ({ unread, limit }) => {
    const all = notices().filter((item) => unread !== true || !item.read);
    const shown = all.slice(0, typeof limit === "number" ? limit : 30);
    return {
      notices: shown.map((item) => ({
        noticeId: item.id,
        title: item.title,
        ...(item.body ? { body: item.body } : {}),
        ...(item.actorName ? { from: item.actorName } : {}),
        at: new Date(item.createdAt).toISOString(),
        read: item.read,
        waitsForOwner: notificationNeedsYou(item),
        ...(item.route ? { route: item.route } : {}),
      })),
      ...(all.length > shown.length ? { older: all.length - shown.length } : {}),
    };
  },

  "inbox.mark_read": ({ noticeIds }) => {
    const asked = (noticeIds as string[]).map(text);
    const known = new Set(notices().map(({ id }) => id));
    const unknown = asked.find((id) => !known.has(id));
    if (unknown !== undefined)
      throw new Error(`The Inbox has no notice "${unknown}". Ask inbox_list again.`);
    asked.forEach(markRead);
    return { read: asked.length };
  },

  "inbox.open": async () => {
    // The Inbox brings much of the window's own code, so it loads with the first call.
    const { useInboxPopover } = await import("@shell/inbox/InboxButton");
    useInboxPopover.getState().setOpen(true);
    return { open: true };
  },

  "app.search": ({ query }) => {
    useSearchDialog.getState().setOpen(true, text(query));
    return { open: true };
  },
} satisfies WindowTools;
