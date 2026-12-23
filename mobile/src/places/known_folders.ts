import type { Listed } from "./source";

/** What each folder held when it was last read, so going back to it doesn't start empty. */
const known = new Map<string, Listed>();
const most = 60;

const keyFor = (placeId: string, path: string, hidden: boolean) => `${placeId}\n${path}\n${hidden}`;

export const knownFolder = (placeId: string, path: string, hidden: boolean) => known.get(keyFor(placeId, path, hidden));

export function rememberFolder(placeId: string, path: string, hidden: boolean, files: Listed) {
  const key = keyFor(placeId, path, hidden);
  known.delete(key);
  known.set(key, files);
  if (known.size > most) known.delete(known.keys().next().value!);
}

/** Forgets the folders of the places this is true for. */
export function forgetFolders(gone: (placeId: string) => boolean) {
  for (const key of [...known.keys()]) if (gone(key.slice(0, key.indexOf("\n")))) known.delete(key);
}
