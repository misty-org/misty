import { sameNames } from "@/places/clashes";
import { countText } from "@/places/file_words";
import { FilesProblem, wasStopped, type FileSource, type PhoneFile, type Progress, type Work } from "@/places/source";
import type { Folders } from "../../../modules/folders";
import { findFiles } from "./find_files";
import { checkInto, checkedName, folderOf, keepableName } from "./paths";
import { explained, problem, unlessStopped } from "./problems";

let jobs = 0;

/** Gives work a job, so it can say how far it is and be stopped. */
export async function followed<Answer>(
  native: Folders,
  work: (job: string) => Promise<Answer>,
  told: (part: number) => void,
  signal?: AbortSignal,
): Promise<Answer> {
  if (signal?.aborted) throw problem("stopped", "");
  const job = String(++jobs);
  const listener = native.addListener("progress", (now) => now.job === job && told(now.part));
  const stop = () => native.stop(job);
  signal?.addEventListener("abort", stop);
  try {
    return await work(job);
  } finally {
    signal?.removeEventListener("abort", stop);
    listener.remove();
  }
}

const inBytes = (progress: Progress | undefined, size: number) => (part: number) => progress?.(Math.round(part * size), size);

/** Misty's own folder, or one from another app. Both work the same, through the folders module. */
export function folderSource(native: Folders, id: string, place: string): FileSource {
  const list = (path: string, hidden = false) => explained(native.list(id, path, hidden), path.split("/").pop() || place, place);
  const pictures = new Map<string, Promise<string | undefined>>();
  /** Does it file by file. One that fails leaves nothing behind, so trying again starts with that one. */
  const each = (files: readonly PhoneFile[], act: (file: PhoneFile) => Promise<unknown>): Work => async (progress, signal) => {
    for (const [index, file] of files.entries()) {
      if (signal?.aborted) throw problem("stopped", "");
      progress?.(index, files.length);
      try {
        await explained(act(file), file.name, place);
      } catch (error) {
        if (!(error instanceof FilesProblem) || wasStopped(error)) throw error;
        throw new FilesProblem(error.code, error.message, each(files.slice(index), act));
      }
    }
  };
  /** Nothing is replaced that isn't what the person was asked about any more. */
  const replacing = <Answer>(work: Promise<Answer>, old: PhoneFile) =>
    work.catch((error: unknown) => {
      throw (error as { code?: unknown } | undefined)?.code === "changed" ? problem("newer", old.name) : error;
    });
  return {
    folderId: id,
    list: (path, signal, more) => unlessStopped(list(path, more?.hidden), signal),
    find: (words, signal) => findFiles((path) => list(path), words, signal),
    thumbnail: (file, size) => {
      if (file.folder) return Promise.resolve(undefined);
      const key = JSON.stringify([file.path, file.modifiedAt, file.size, size]);
      const known = pictures.get(key);
      if (known) return known;
      const picture = native.thumbnail(id, file.path, size).catch(() => undefined);
      pictures.set(key, picture);
      return picture;
    },
    contents: (file, progress, signal) => {
      const bring = followed(native, (job) => native.bring(id, file.path, job), inBytes(progress, file.size), signal);
      // A download from iCloud can take a while to notice that it was stopped, so nobody waits for that.
      const brought = explained(bring, file.name, place).then(({ uri, size, modifiedAt }) => ({ uri, file: { ...file, size, modifiedAt } }));
      return unlessStopped(brought, signal);
    },
    createFolder: async (into, name) => {
      const kept = checkedName(name);
      return explained(native.createFolder(id, into, kept), kept, place);
    },
    rename: async (file, name) => explained(native.rename(id, file.path, checkedName(name)), file.name, place),
    removes: "forever",
    remove: async (files) => {
      for (const file of files)
        await explained(native.remove(id, file.path), file.name, place).catch((error: unknown) => {
          // Trying again after a problem finds that the first ones are gone already.
          if (!(error instanceof FilesProblem) || error.code !== "gone") throw error;
        });
    },
    // Nothing on this phone can be put back, so the phone itself compares and looks, right before it removes.
    setOut: async (file, to, into, how) => {
      const toId = to.folderId ?? null;
      const lies = toId === null ? "" : await explained(native.lies(id, file.path, toId, into), file.name, place);
      if (lies === "inside") throw problem("into_itself", file.name);
      if (lies === "beside" && how === "move") throw problem("beside", file.name);
      return async (copied, landed) => {
        const items = copied.map(({ path, folder, size, modifiedAt }) => ({ path, folder, size, modifiedAt }));
        const kept = await explained(native.removeCopied(id, file.path, items, toId, landed), file.name, place);
        if (!kept) return undefined;
        return file.folder ? `${countText(kept, "thing")} in it ${kept === 1 ? "wasn't" : "weren't"} copied` : "it changed while it was copied";
      };
    },
    taken: async (files, into, here) => {
      const going = here ? files.filter((file) => folderOf(file.path) !== into) : files.map((file) => ({ ...file, name: keepableName(file.name) }));
      return going.length ? sameNames(going, await list(into)) : new Map();
    },
    put: async (files, into, how, progress, signal, over) => {
      checkInto(files, into);
      const place = (file: PhoneFile): Promise<unknown> => {
        const old = over?.get(file.path);
        if (!old) return how === "move" ? native.move(id, file.path, into) : native.copy(id, file.path, into);
        const work: Promise<unknown> =
          how === "move" ? native.moveOver(id, file.path, old.path, old.size, old.modifiedAt) : native.copyOver(id, file.path, old.path, old.size, old.modifiedAt);
        return replacing(work, old).catch((error: unknown) => {
          // Trying again keeps both, because the person was asked about something else.
          if (error instanceof FilesProblem && error.code === "newer") over?.delete(file.path);
          throw error;
        });
      };
      await each(how === "move" ? files.filter((file) => folderOf(file.path) !== into) : files, place)(progress, signal);
    },
    duplicate: (files) => each(files, (file) => native.copy(id, file.path, folderOf(file.path)))(),
    // This waits even after a stop, because only the phone knows whether the file was already in place by then.
    add: (uri, name, into, progress, signal, over) => {
      const kept = keepableName(name);
      const add = (job: string) =>
        over ? replacing(native.addOver(id, uri, over.path, over.size, over.modifiedAt, job), over) : native.add(id, uri, kept, into, job);
      return explained(followed(native, add, (part) => progress?.(Math.round(part * 100), 100), signal), kept, place);
    },
    swap: async (path, over) => void (await explained(replacing(native.moveOver(id, path, over.path, over.size, over.modifiedAt), over), over.name, place)),
    save: (file: PhoneFile, uri) => explained(native.save(id, file.path, uri, file.size, file.modifiedAt), file.name, place),
  };
}
