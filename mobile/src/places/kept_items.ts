import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "@/model/kept";
import { kindOf } from "@/library/kinds";
import { keyOf, type Step } from "./file_words";
import type { PhoneFile } from "./source";

/** A file or folder in one of the places, as it was when it was last seen. */
export type KeptItem = { placeId: string; file: PhoneFile };
export type Tag = NonNullable<PhoneFile["tags"]>[number];
/** Pictures and videos put together by the person. The files stay where they are. */
export type Album = { id: string; name: string; items: KeptItem[] };

type Kept = {
  starred: KeptItem[];
  /** The last opened first. */
  recent: (KeptItem & { at: number })[];
  albums: Album[];
  /** The labels this phone gave, by place and path. A computer's files show their own instead. */
  tagged: (KeptItem & { tags: Tag[] })[];
};

/**
 * How the person arranged their own files on this phone. As on a computer, none of it is sent anywhere, and none of it
 * changes a file.
 */
export const useKept = create<Kept>()(
  persist((): Kept => ({ starred: [], recent: [], albums: [], tagged: [] }), { name: "arranged_files", storage: keptOnPhone<Kept>() }),
);
const set = useKept.setState;

/** The labels that are always offered, in the colors and numbers of Finder. */
export const tagColors: readonly Tag[] = [
  { name: "Red", color: 6 },
  { name: "Orange", color: 7 },
  { name: "Yellow", color: 5 },
  { name: "Green", color: 2 },
  { name: "Blue", color: 4 },
  { name: "Purple", color: 3 },
  { name: "Gray", color: 1 },
];

const mostRecent = 200;
/** How many are shown. The others take their place as these go. */
export const recentShown = 50;

export const keyFor = ({ placeId, file }: KeptItem) => `${placeId}\n${file.path}`;
const isOne = (placeId: string, path: string) => (item: KeptItem) => item.placeId === placeId && item.file.path === path;
/** Only what a list shows is kept. */
const plain = ({ path, name, folder, size, modifiedAt, readOnly }: PhoneFile): PhoneFile => ({ path, name, folder, size, modifiedAt, ...(readOnly ? { readOnly } : {}) });
const itemOf = (placeId: string, file: PhoneFile): KeptItem => ({ placeId, file: plain(file) });

export const isStarred = ({ starred }: Kept, placeId: string, path: string) => starred.some(isOne(placeId, path));

export function star(placeId: string, files: readonly PhoneFile[], on: boolean) {
  const paths = new Set(files.map(({ path }) => path));
  set(({ starred }) => {
    const others = starred.filter((item) => item.placeId !== placeId || !paths.has(item.file.path));
    return { starred: on ? [...files.map((file) => itemOf(placeId, file)), ...others] : others };
  });
}

export const noteOpened = (placeId: string, file: PhoneFile) =>
  set(({ recent }) => ({ recent: [{ ...itemOf(placeId, file), at: Date.now() }, ...recent.filter((item) => !isOne(placeId, file.path)(item))].slice(0, mostRecent) }));
export const forgetRecent = (gone?: KeptItem) => set(({ recent }) => ({ recent: gone ? recent.filter((item) => !isOne(gone.placeId, gone.file.path)(item)) : [] }));

/** Only pictures and videos go into an album. */
export const fitsAlbum = (file: PhoneFile) => !file.folder && ["image", "video"].includes(kindOf(file.name));

export function makeAlbum(name: string) {
  const album: Album = { id: `${Date.now().toString(36)}-${keyOf(name)}`, name, items: [] };
  set(({ albums }) => ({ albums: [...albums, album] }));
  return album.id;
}
const changeAlbum = (id: string, next: (album: Album) => Album) => set(({ albums }) => ({ albums: albums.map((album) => (album.id === id ? next(album) : album)) }));
export const nameAlbum = (id: string, name: string) => changeAlbum(id, (album) => ({ ...album, name }));
export const deleteAlbum = (id: string) => set(({ albums }) => ({ albums: albums.filter((album) => album.id !== id) }));
export const putInAlbum = (id: string, placeId: string, files: readonly PhoneFile[]) =>
  changeAlbum(id, (album) => {
    const items = [...album.items];
    for (const file of files) if (fitsAlbum(file) && !items.some(isOne(placeId, file.path))) items.push(itemOf(placeId, file));
    return { ...album, items };
  });
export const takeFromAlbum = (id: string, gone: readonly KeptItem[]) => {
  const keys = new Set(gone.map(keyFor));
  changeAlbum(id, (album) => ({ ...album, items: album.items.filter((item) => !keys.has(keyFor(item))) }));
};

/** The labels a file was given on this phone. */
export const tagsOf = ({ tagged }: Pick<Kept, "tagged">, placeId: string, path: string) => tagged.find(isOne(placeId, path))?.tags ?? [];

/** Every label in use, by name, with how many files have it. */
export function allTags({ tagged }: Pick<Kept, "tagged">) {
  const found = new Map<string, Tag & { count: number }>();
  for (const { tags } of tagged) for (const tag of tags) found.set(tag.name, { ...tag, count: (found.get(tag.name)?.count ?? 0) + 1 });
  return [...found.values()].sort((a, b) => a.name.localeCompare(b.name));
}

/** Gives these files a label, or takes it off them. */
export const label = (placeId: string, files: readonly PhoneFile[], tag: Tag, on: boolean) =>
  set(({ tagged }) => {
    const paths = new Set(files.map(({ path }) => path));
    const changed = files.flatMap((file) => {
      const others = tagsOf({ tagged }, placeId, file.path).filter(({ name }) => name !== tag.name);
      const tags = on ? [...others, { name: tag.name, color: tag.color }] : others;
      return tags.length ? [{ ...itemOf(placeId, file), tags }] : [];
    });
    return { tagged: [...tagged.filter((item) => item.placeId !== placeId || !paths.has(item.file.path)), ...changed] };
  });

const change = (next: <Item extends KeptItem>(items: Item[]) => Item[]) =>
  set(({ starred, recent, albums, tagged }) => ({
    starred: next(starred), recent: next(recent), tagged: next(tagged), albums: albums.map((album) => ({ ...album, items: next(album.items) })),
  }));

/** Keeps what was arranged for a file or folder that got another name or folder here, and for all that is in it. */
export function followKept(placeId: string, from: Step, to: Step) {
  change((items) =>
    items.map((item) => {
      if (item.placeId !== placeId) return item;
      const { path } = item.file;
      if (path === from.path) return { ...item, file: { ...item.file, path: to.path, name: to.name } };
      const rest = path.slice(from.path.length);
      return path.startsWith(from.path) && /^[\\/]/.test(rest) ? { ...item, file: { ...item.file, path: to.path + rest } } : item;
    }),
  );
}

/** Forgets everything about files that aren't there any more, with all that was in them. */
export function dropKept(placeId: string, paths: readonly string[]) {
  const isGone = (path: string) => paths.some((gone) => path === gone || (path.startsWith(gone) && /^[\\/]/.test(path.slice(gone.length))));
  change((items) => items.filter((item) => item.placeId !== placeId || !isGone(item.file.path)));
}

/** Forgets what was arranged in the places this is true for. */
export const forgetKept = (gone: (placeId: string) => boolean) => change((items) => items.filter((item) => !gone(item.placeId)));
