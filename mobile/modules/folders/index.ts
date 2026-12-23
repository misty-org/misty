import { requireOptionalNativeModule } from "expo";

export type FolderItem = { path: string; name: string; folder: boolean; size: number; modifiedAt: number; readOnly: boolean; /** Only with `hidden`: a hidden item or a link. */ hidden?: boolean };
/** Something a move has copied, as it was then. Its path is the one it was copied from. */
export type CopiedItem = Pick<FolderItem, "path" | "folder" | "size" | "modifiedAt">;

/**
 * Folders on this phone. `id` is "misty" for Misty's own folder, or one from `folders`. Paths in a folder start
 * with a slash. Problems have a `code`, which `src/places/phone/problems.ts` turns into a sentence.
 */
export type Folders = {
  /** The folders a person added, whether or not they still open. */
  folders: () => Promise<{ id: string; name: string }[]>;
  /** Shows iOS's folder picker. A picked folder is in `folders` afterwards; closing the picker changes nothing. */
  pick: () => Promise<void>;
  forget: (id: string) => Promise<void>;
  /** With `hidden` it also names hidden items and links, marked. */
  list: (id: string, path: string, hidden: boolean) => Promise<FolderItem[]>;
  createFolder: (id: string, into: string, name: string) => Promise<FolderItem>;
  rename: (id: string, path: string, name: string) => Promise<FolderItem>;
  remove: (id: string, path: string) => Promise<void>;
  /**
   * Ends a move to another place. The item is removed only while all that is in it now was copied as it is now, and
   * never when its copy is in it or gone. Otherwise nothing is removed, and the answer is how many things keep it here.
   * `toId` and `landed` say where the copy is, when that is on this phone.
   */
  removeCopied: (id: string, path: string, copied: CopiedItem[], toId: string | null, landed: string) => Promise<number>;
  /**
   * How a folder lies to an item, by their real addresses, because two added folders can hold the same files. "inside":
   * it is the item, or in it. "beside": the item is in that folder already.
   */
  lies: (id: string, path: string, toId: string, into: string) => Promise<"inside" | "beside" | "">;
  move: (id: string, path: string, into: string) => Promise<void>;
  copy: (id: string, path: string, into: string) => Promise<void>;
  add: (id: string, uri: string, name: string, into: string, job: string) => Promise<FolderItem>;
  /**
   * Like the three above, but the new item takes the place of the one at `old`, which is gone for good. The new one is
   * whole before that. With another size or age than given here, the old one stays and the code is "changed".
   */
  moveOver: (id: string, path: string, old: string, size: number, modifiedAt: number) => Promise<FolderItem>;
  copyOver: (id: string, path: string, old: string, size: number, modifiedAt: number) => Promise<void>;
  addOver: (id: string, uri: string, old: string, size: number, modifiedAt: number, job: string) => Promise<FolderItem>;
  save: (id: string, path: string, uri: string, size: number, modifiedAt: number) => Promise<FolderItem>;
  /** Copies a file to where this app can show it, fetching it first if it isn't on the phone. It also says what the file was then. */
  bring: (id: string, path: string, job: string) => Promise<{ uri: string; size: number; modifiedAt: number }>;
  thumbnail: (id: string, path: string, size: number) => Promise<string>;
  /** The same for a picture or video in Photos. */
  bringPhoto: (id: string, name: string, job: string) => Promise<{ uri: string; part: boolean }>;
  /** Shows iOS's question about which pictures Misty may see, and ends when it is closed. */
  choosePhotos: () => Promise<void>;
  /** Stops the work that was given this `job`. */
  stop: (job: string) => void;
  /** `part` is how much is done, from 0 to 1. */
  addListener: (event: "progress", told: (now: { job: string; part: number }) => void) => { remove: () => void };
};

/** Nothing in an app that was built before this module. */
export const folders = requireOptionalNativeModule<Folders>("MistyFolders");
