import { createUiMemory } from "@misty-ui/desktop";
import {
  defaultInboxLook,
  readInboxLook,
  type InboxLook,
  type InboxSubject,
} from "@misty/core/tasks/inboxLook";

/** How the inbox of each Space looks on this device, over what it starts with. */
const kept = createUiMemory<Partial<InboxLook>>({
  scope: "tasks-inbox-look",
  normalize: (stored) => {
    const look = readInboxLook(stored);
    return Object.keys(look).length ? look : undefined;
  },
});

export function useInboxLook(spaceId: string) {
  const own = kept.useEntry(spaceId);
  const look: InboxLook = { ...defaultInboxLook, ...own };
  const change = (next: Partial<InboxLook>) => kept.set(spaceId, (now) => ({ ...now, ...next }));
  return {
    look,
    change,
    /** Leaves only what has one of these, or everything where there are none. */
    narrow: (subject: InboxSubject, values: string[]) =>
      change({ only: { ...look.only, [subject]: values } }),
  };
}
