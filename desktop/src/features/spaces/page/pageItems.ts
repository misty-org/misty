import type { PageHost, PageItem } from "@misty-ui/desktop/page";

/** The Library as an open page reads it: everything but the page itself for "@", and all of it for
 *  the links and blocks that are already there. */
export function pageItems(self: string) {
  const listeners = new Set<() => void>();
  let found = new Map<string, PageItem>();
  let listed: PageItem[] = [];
  let ready = false;
  return {
    set(items: PageItem[], all: boolean) {
      found = new Map(items.map((item) => [item.id, item]));
      listed = items.filter((item) => item.id !== self);
      ready = all;
      listeners.forEach((listener) => listener());
    },
    items: {
      subscribe(change: () => void) {
        listeners.add(change);
        return () => void listeners.delete(change);
      },
      list: () => listed,
      get: (id: string) => found.get(id) ?? (ready ? null : undefined),
    } satisfies PageHost["items"],
  };
}
