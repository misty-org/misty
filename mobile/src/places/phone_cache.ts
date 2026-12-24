import { Directory, File, Paths } from "expo-file-system";
import { accountFolder } from "@/model/account_folder";

const folder = (parent: Directory, name: string) => {
  const made = new Directory(parent, name);
  if (!made.exists) made.create({ intermediates: true });
  return made;
};
let count = 0;

/** The most that opened files may take up on this phone. */
const most = 500_000_000;

const extensionOf = (name: string) => /.(\.[a-z0-9]+)$/i.exec(name)?.[1] ?? "";
/** Not "files": the folders module keeps its own copies there, and empties it once after every start. */
const cache = new Directory(Paths.cache, "computer-files");
const opened = () => folder(cache, "opened");

/** Where the contents of an opened file are kept until iOS or `trimOpened` needs the room. */
export const openedFile = (key: string, name: string) => new File(opened(), key + extensionOf(name));

/** Where contents are written while they are still coming. */
export const comingFile = (name: string) => new File(folder(cache, "coming"), `${Date.now()}-${++count}${extensionOf(name)}`);

export const thumbnailFile = (key: string, extension: string) => new File(folder(cache, "thumbnails"), `${key}.${extension}`);

const unsaved = () => folder(accountFolder("files"), "unsaved");

/** A change that isn't in its place yet. It isn't in the cache, so iOS never takes it away, nor where iOS's Files app shows it. */
export const unsavedFile = (name: string) => new File(unsaved(), `${Date.now()}-${++count}${extensionOf(name)}`);

export const unsavedFiles = () => unsaved().list().filter((item) => item instanceof File);

/** A copy under the name people know it by, for another app. */
export function sharedFile(name: string) {
  const shared = folder(cache, "shared");
  return new File(folder(shared, String(++count)), name.replace(/[/\\:]/g, "-"));
}

export function dropFile(file: File) {
  try {
    if (file.exists) file.delete();
  } catch {
    // Something else has already taken it away.
  }
}

const inUse = new Map<string, number>();
/** Keeps an opened file while a page reads from it, until what this returns is called. */
export function holdOpened(uri: string) {
  inUse.set(uri, (inUse.get(uri) ?? 0) + 1);
  return () => {
    const left = (inUse.get(uri) ?? 1) - 1;
    if (left) inUse.set(uri, left);
    else inUse.delete(uri);
  };
}

/** Forgets the files that were opened longest ago, once they take up too much. */
export function trimOpened(keep: string) {
  const files = opened()
    .list()
    .filter((item) => item instanceof File)
    .map((file) => ({ file, at: file.lastModified ?? 0, size: file.size }))
    .sort((a, b) => b.at - a.at);
  let total = 0;
  for (const { file, size } of files) {
    total += size;
    if (total > most && file.uri !== keep && !inUse.has(file.uri)) dropFile(file);
  }
}

/** How much the files that were opened take up, and the pictures and copies made of them. */
export const openedSize = () => (cache.exists ? (cache.size ?? 0) : 0);

/** Forgets all of those that no page reads from right now. */
export function clearOpened() {
  for (const file of opened().list()) if (file instanceof File && !inUse.has(file.uri)) dropFile(file);
  for (const name of ["thumbnails", "shared"]) {
    const made = new Directory(cache, name);
    if (made.exists) made.delete();
  }
}

/** Forgets every file and picture that came from a far place, and the copies made for other apps. With `start`, only the opened files whose names start with it. */
export function forgetOpened(start?: string) {
  if (start) opened().list().forEach((item) => item instanceof File && item.name.startsWith(start) && dropFile(item));
  else if (cache.exists) cache.delete();
}
