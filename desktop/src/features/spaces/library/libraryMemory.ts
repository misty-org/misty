import { createUiMemory } from "@misty-ui/desktop";
import { createDeviceSettingMap } from "@/shared/lib/deviceSettingMap";

const ids = (stored: unknown) =>
  Array.isArray(stored) ? stored.filter((id): id is string => typeof id === "string") : undefined;

const flip = (list: string[], id: string) =>
  list.includes(id) ? list.filter((other) => other !== id) : [...list, id];

const none: string[] = [];

/** What someone starred, theirs alone. */
const favorites = createDeviceSettingMap<string[]>({
  scope: "library.favorites.v1",
  normalize: ids,
});
const favoriteKey = (me: string, spaceId: string) => JSON.stringify([me, spaceId]);

export const useFavorites = (me: string, spaceId: string) =>
  favorites.useEntry(favoriteKey(me, spaceId)) ?? none;
export const toggleFavorite = (me: string, spaceId: string, id: string) =>
  favorites.set(favoriteKey(me, spaceId), (list) => flip(list ?? none, id));

/** The pages someone reads across the whole window. */
const wide = createDeviceSettingMap<boolean>({
  scope: "library.wide-pages.v1",
  normalize: (stored) => (stored === true ? true : undefined),
});
export const useWidePage = (id: string) => wide.useEntry(id) === true;
export const toggleWidePage = (id: string) => wide.set(id, (now) => !now);

const opened = createUiMemory<string[]>({ scope: "library-open-notebooks", normalize: ids });
const folded = createUiMemory<string[]>({ scope: "library-folded-sections", normalize: ids });

export const useOpenNotebooks = (spaceId: string) => opened.useEntry(spaceId) ?? none;
export const toggleNotebook = (spaceId: string, id: string) =>
  opened.set(spaceId, (list) => flip(list ?? none, id));
export const unfoldNotebook = (spaceId: string, id: string) =>
  opened.set(spaceId, (list) => (list?.includes(id) ? list : [...(list ?? none), id]));

export const useFoldedSections = (spaceId: string) => folded.useEntry(spaceId) ?? none;
export const toggleSection = (spaceId: string, name: string) =>
  folded.set(spaceId, (list) => flip(list ?? none, name));
