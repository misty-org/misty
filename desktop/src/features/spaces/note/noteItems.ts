import type { NoteHost, NoteItem } from "@features/spaces/note/noteEditor";

/** The Library as an open note reads it: everything but the note itself for "@", and all of it for
 *  the links and blocks that are already there. */
export function noteItems(self: string) {
  const listeners = new Set<() => void>();
  let found = new Map<string, NoteItem>();
  let listed: NoteItem[] = [];
  let ready = false;
  return {
    set(items: NoteItem[], all: boolean) {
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
    } satisfies NoteHost["items"],
  };
}
