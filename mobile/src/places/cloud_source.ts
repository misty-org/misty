import { File } from "expo-file-system";
import { phoneWord } from "@/shell/this_phone";
import { NoAnswer } from "../../modules/session";
import {
  deleteStored,
  deleteTrashed,
  fetchStored,
  lookAt,
  makeStorageFolder,
  moveStored,
  removeCopied,
  renameStored,
  sendStored,
  storedIn,
  trashedIn,
  untrash,
  type Seen,
  type StorageAccount,
  type Stored,
} from "../../modules/session/storage";
import { sameNames } from "./clashes";
import { folderAbove, freeName, keyOf, namesWith } from "./file_words";
import { comingFile, dropFile, openedFile, trimOpened } from "./phone_cache";
import { checkInto, folderOf, root } from "./phone/paths";
import { FilesProblem, type Brought, type FileSource, type Listed, type PhoneFile, type Trash, type TrashItem, type Work } from "./source";
import { keepsTrash } from "./storage_services";

const fileOf = (item: Stored): PhoneFile => ({
  path: `/${item.path}`,
  name: item.name,
  folder: item.folder,
  size: item.size,
  modifiedAt: item.modified,
  ...(item.name.startsWith(".") ? { hidden: true } : {}),
});
const seen = ({ path, folder, size, modifiedAt }: PhoneFile): Seen => ({ path, folder, size, modified: modifiedAt });
/** A name as a storage can keep it. One that starts with a dot is hidden there, and that is fine. */
function checkedName(name: string) {
  const kept = name.trim();
  if (!kept || kept === "." || kept === "..") throw new FilesProblem("name", kept ? `“${kept}” can't be used as a name.` : "Enter a name.");
  if (kept.includes("/")) throw new FilesProblem("name", "A name can't have a slash in it.");
  return kept;
}
/** The name of something from elsewhere, changed only where it has to be. */
const keepableName = (name: string) => name.replace(/\//g, "-").trim() || "File";
const inside = (folder: string, name: string) => (folder === root ? `/${name}` : `${folder}/${name}`);

/** What the names of an account's opened files start with, so they can go when it does. */
export const openedFrom = (accountId: string) => `${keyOf(accountId)}-`;

const mostFound = 200;
/** The folders looked in at once. More would only make the service answer slower. */
const atOnce = 6;

/** A storage account, which this phone reaches by itself. Nothing goes through Misty's server or a computer. */
export function cloudSource({ id, service, name: place }: StorageAccount): FileSource {
  /** Says what went wrong. `item` is what it was about. */
  const say = async <Value>(work: Promise<Value>, item = place): Promise<Value> => {
    try {
      return await work;
    } catch (cause) {
      if (cause instanceof FilesProblem || !(cause instanceof NoAnswer)) throw cause;
      const code = cause.why === "aborted" ? "stopped" : (cause.code ?? "failed");
      if (code === "stopped") throw new FilesProblem(code, "Stopped.");
      if (code === "gone") throw new FilesProblem(code, `“${item}” isn't there any more. It may have been moved or deleted.`);
      if (code === "changed") throw new FilesProblem(code, `“${item}” changed in ${place} in the meantime.`);
      if (code === "signed_out") throw new FilesProblem(code, `${place} needs you to sign in again. Open Settings to do that.`);
      throw new FilesProblem(code, cause.message);
    }
  };
  const newer = (over: PhoneFile) => (cause: unknown) => {
    if (cause instanceof FilesProblem && ["changed", "gone"].includes(cause.code))
      throw new FilesProblem("newer", `“${over.name}” changed after you were asked, so it wasn't replaced. Try again to keep both.`);
    throw cause;
  };
  /** Google's own documents have no file behind them, so they can only be seen here. */
  const list = async (path: string, signal?: AbortSignal) =>
    (await say(storedIn(id, path, signal), path.split("/").pop() || place)).map((item) => ({ ...fileOf(item), ...(item.onlineOnly ? { readOnly: true } : {}) }));
  /** A folder's names, or nothing once it isn't there. */
  const namesHeld = (folder: string) =>
    namesIn(folder).catch((error: unknown) => {
      if (error instanceof FilesProblem && error.code === "gone") return undefined;
      throw error;
    });
  const namesIn = async (folder: string) => new Set((await list(folder)).map((file) => file.name));

  /** Does it file by file. Trying again after a problem starts with the one that failed. */
  const each = <Item>(files: readonly Item[], act: (file: Item) => Promise<unknown>): Work => async (progress, signal) => {
    for (const [index, file] of files.entries()) {
      if (signal?.aborted) throw new FilesProblem("stopped", "Stopped.");
      progress?.(index, files.length);
      try {
        await act(file);
      } catch (error) {
        if (!(error instanceof FilesProblem) || error.code === "stopped") throw error;
        throw new FilesProblem(error.code, error.message, each(files.slice(index), act));
      }
    }
  };
  const keyFor = ({ path, size, modifiedAt }: PhoneFile) => openedFrom(id) + keyOf(`${path}\n${size}\n${modifiedAt}`);

  const contents: FileSource["contents"] = async (file, progress, signal, fresh): Promise<Brought> => {
    const now = fresh ? { ...file, ...fileOf(await say(lookAt(id, file.path), file.name)) } : file;
    const known = openedFile(keyFor(now), file.name);
    if (known.exists) return { uri: known.uri, file: now };
    const coming = comingFile(file.name);
    try {
      const got = fileOf(await say(fetchStored(id, file.path, coming.uri, progress, signal), file.name));
      const brought = { ...file, size: got.size, modifiedAt: got.modifiedAt };
      const kept = openedFile(keyFor(brought), file.name);
      dropFile(kept);
      await coming.move(kept);
      trimOpened(kept.uri);
      return { uri: kept.uri, file: brought };
    } catch (cause) {
      dropFile(coming);
      throw cause;
    }
  };

  const find = async (words: string, signal?: AbortSignal): Promise<Listed> => {
    const found: PhoneFile[] = [];
    if (!words.trim()) return found;
    const matches = namesWith(words);
    let folders = [root];
    while (folders.length && found.length < mostFound) {
      const now = folders.splice(0, atOnce);
      // A folder that can't be opened is passed over, but not the first one.
      const held = await Promise.all(now.map((folder) => (folder === root ? list(folder, signal) : list(folder, signal).catch(() => []))));
      if (signal?.aborted) throw new FilesProblem("stopped", "Stopped.");
      for (const file of held.flat()) {
        if (file.folder) folders.push(file.path);
        if (matches(file.name)) found.push(file);
      }
    }
    return Object.assign(found.slice(0, mostFound), { cut: folders.length > 0 || found.length > mostFound });
  };

  /** Makes a folder and those over it, as far as they are gone. */
  const makeAgain = async (folder: string): Promise<void> => {
    if (folder === root || (await namesHeld(folder))) return;
    await makeAgain(folderAbove(folder));
    await say(makeStorageFolder(id, folderAbove(folder), folder.split("/").pop()!), folder);
  };
  const trash: Trash = {
    list: async () =>
      (await say(trashedIn(id)))?.map((item) => ({
        id: item.id, name: item.name, folder: item.folder, size: item.size, trashedAt: item.trashedAt,
        from: item.path ? folderAbove(`/${item.path}`) : "",
      })),
    // A drive knows by itself where its items were, and its own names can be there twice.
    doubts: async (items) => {
      const held = new Map<string, Set<string> | undefined>();
      for (const { from } of items) if (from && !held.has(from)) held.set(from, await namesHeld(from));
      return items.flatMap((item): { item: TrashItem; why: "gone" | "taken" }[] => {
        if (!item.from) return [];
        const names = held.get(item.from);
        return !names ? [{ item, why: "gone" }] : names.has(item.name) ? [{ item, why: "taken" }] : [];
      });
    },
    putBack: async (items, progress, signal) => {
      const back = async ({ id: held, name, from, folder }: TrashItem) => {
        if (!from) return say(untrash(id, held, ""), name);
        await makeAgain(from);
        return say(untrash(id, held, inside(from, freeName(name, await namesIn(from), folder))), name);
      };
      await each(items, back)(progress, signal);
    },
    erase: (items, progress, signal) => each(items, (item) => say(deleteTrashed(id, item.id, item.folder), item.name))(progress, signal),
  };

  const moveOver = (from: string, over: PhoneFile) => say(moveStored(id, from, over.path, seen(over)), over.name).catch(newer(over));

  const source: FileSource = {
    far: true,
    list: async (path, signal, more) => {
      const files = await list(path, signal);
      return more?.hidden ? files : files.filter((file) => !file.hidden);
    },
    contents,
    find,
    createFolder: async (into, name) => {
      const kept = checkedName(name);
      return fileOf(await say(makeStorageFolder(id, into, kept), kept));
    },
    rename: async (file, name) => fileOf(await say(renameStored(id, file.path, checkedName(name), file.folder), file.name)),
    removes: keepsTrash(service) ? "trash" : "forever",
    // A service without a trash of its own gets a folder that keeps what was replaced.
    keepsReplaced: true,
    trash,
    remove: async (files) => {
      for (const file of files)
        await say(deleteStored(id, file.path, file.folder), file.name).catch((error: unknown) => {
          // Trying again after a problem finds that the first ones are gone already.
          if (!(error instanceof FilesProblem) || error.code !== "gone") throw error;
        });
    },
    // The service is asked once more what is there, right before the originals go.
    setOut: async (file, to, into, how) => {
      if (to === source && file.folder) checkInto([file], into);
      if (how === "copy") return undefined;
      return async (copied) => {
        try {
          await say(removeCopied(id, copied.map(seen)), file.name);
          return undefined;
        } catch (cause) {
          if (cause instanceof FilesProblem && cause.code === "changed") return file.folder ? "something in it changed while it was copied" : "it changed while it was copied";
          throw cause;
        }
      };
    },
    taken: async (files, into, here) => {
      const going = here ? files.filter((file) => folderOf(file.path) !== into) : files;
      return going.length ? sameNames(going, await list(into)) : new Map();
    },
    put: async (files, into, how, progress, signal, over) => {
      if (how === "copy") throw new FilesProblem("failed", `Copies here go through this ${phoneWord}.`);
      checkInto(files, into);
      const move = async (file: PhoneFile) => {
        const old = over?.get(file.path);
        if (!old) return say(moveStored(id, file.path, inside(into, freeName(file.name, await namesIn(into), file.folder))), file.name);
        return moveOver(file.path, old).catch((error: unknown) => {
          // Trying again keeps both, because the person was asked about something else.
          if (error instanceof FilesProblem && error.code === "newer") over?.delete(file.path);
          throw error;
        });
      };
      await each(files.filter((file) => folderOf(file.path) !== into), move)(progress, signal);
    },
    add: async (uri, name, into, progress, signal, over) => {
      if (over) return fileOf(await say(sendStored(id, uri, over.path, seen(over), progress, signal), over.name).catch(newer(over)));
      const kept = freeName(keepableName(name), await namesIn(into), false);
      return fileOf(await say(sendStored(id, uri, inside(into, kept), undefined, progress, signal), kept));
    },
    swap: async (path, over) => void (await moveOver(path, over)),
    save: async (file, uri) => {
      const saved = { ...file, ...fileOf(await say(sendStored(id, uri, file.path, seen(file)), file.name)) };
      // It is here already, so opening or sharing it doesn't bring it again.
      const kept = openedFile(keyFor(saved), file.name);
      await new File(uri).copy(kept, { overwrite: true }).catch(() => dropFile(kept));
      return saved;
    },
  };
  return source;
}
