import {
  asRemoteFilesError,
  remoteConflicts,
  remoteCreateFolder,
  remoteDuplicate,
  remoteFilesMessage,
  remoteFind,
  remoteFolderSize,
  remoteHello,
  remoteInfo,
  remoteList,
  remoteMarks,
  remotePutBack,
  remoteRename,
  remoteThumbnail,
  remoteTrash,
  type RemoteFailure,
  type RemoteFileEntry,
  type RemoteFilesError,
  type RemotePlace,
  type RemoteTrashed,
} from "@misty/work/files/remote_files";
import { remoteMedia, remotePutBackDoubts, remoteTrashed } from "@misty/work/files/remote_tools";
import { InsideTransfer, sendBetween, sendFile, takeFile, type Carrier } from "@misty/work/files/remote_transfers";
import { File } from "expo-file-system";
import { sameNames } from "./clashes";
import { folderAbove, keyOf, pictured } from "./file_words";
import { comingFile, dropFile, openedFile, thumbnailFile, trimOpened } from "./phone_cache";
import { FilesProblem, type Brought, type FileSource, type PhoneFile, type Progress, type PutBack, type Trash, type TrashItem, type Work } from "./source";

export type Computer = { id: string; name: string };

type Started = { home: string; places: RemotePlace[] };

export type ComputerSource = FileSource & {
  computer: Computer;
  carrier: Carrier;
  /** The folders a person starts from there. It is also how this phone asks to be allowed. */
  start: () => Promise<Started>;
  /** What it last answered, once it has. */
  started: () => Started | undefined;
  /** It has answered since Misty was opened, and nothing has kept its files away since. Asking it needs nobody's yes. */
  isOpen: () => boolean;
  folderSize: (path: string) => Promise<{ bytes: number; items: number }>;
  /** Asks it for something else that Files does there, and says what went wrong in this phone's words. */
  say: <T>(work: Promise<T>, signal?: AbortSignal) => Promise<T>;
  /** Forgets everything the computer said, because the person signs out. */
  forget: () => void;
};

export const isComputer = (source: FileSource): source is ComputerSource => "computer" in source;

const fileOf = (entry: RemoteFileEntry): PhoneFile => ({
  path: entry.path,
  name: entry.name,
  // A package is a folder that its computer shows as one file, and it only travels as a folder.
  folder: entry.kind === "folder" || entry.kind === "package",
  size: entry.size,
  modifiedAt: entry.modifiedMs,
  ...(entry.hidden ? { hidden: true } : {}),
  ...(entry.tags?.length ? { tags: entry.tags } : {}),
});

/** After these it takes the person, there or here, to reach its files again. */
const shut = new Set(["asleep", "gone", "off", "app_closed", "files_off", "device_waiting", "device_refused", "two_factor_required"]);

/** Says what went wrong with a computer. Only this phone's person can stop something here; a copy that ended there is a problem. */
function problemWith(cause: unknown, computer: string, signal?: AbortSignal, rest?: Work): FilesProblem {
  if (cause instanceof FilesProblem) return cause;
  const { code, message, unsure } = asRemoteFilesError(cause);
  if (code === "stopped" && signal?.aborted) return new FilesProblem(code, remoteFilesMessage(code, computer));
  const said = code === "stopped" ? `The copy was stopped on ${computer}.` : remoteFilesMessage(code, computer, message);
  if (rest || !unsure) return new FilesProblem(code === "stopped" ? "ended" : code, said, rest);
  return new FilesProblem(code === "stopped" ? "ended" : code, `${said} Some of it may be there already, so look before you try again.`, null);
}

/** Whether a file is the one that was just sent. A computer keeps its date, but some drives round it to one or two seconds. */
const isSent = (there: PhoneFile, sent: { size: number; modifiedMs: number }) => {
  const off = Math.abs(there.modifiedAt - sent.modifiedMs);
  return there.size === sent.size && (off === 0 || (there.modifiedAt % 1000 === 0 && off <= 2000));
};

/** What a file that is to be replaced should still be. A folder has no size and date that say so. */
const stillIs = (over?: PhoneFile) => (over && !over.folder ? { size: over.size, modified_ms: over.modifiedAt } : undefined);
const newer = (over: PhoneFile, computer: string) =>
  new FilesProblem("newer", `“${over.name}” changed on ${computer} after you were asked, so it wasn't replaced. Try again to keep both.`);

/** The most pictures asked for at once. */
const mostPictures = 4;
const mostFound = 200;

/**
 * The files on one of the person's computers. An empty path is where the computer starts, which is
 * known only once it has answered.
 */
export function computerSource(computer: Computer, carrier: Carrier): ComputerSource {
  const { id } = computer;
  let started: Started | undefined;
  let isOpen = false;
  /** Goes up when the person signs out. What was asked for before that is never written down after it. */
  let life = 0;
  const pictures = new Map<string, Promise<string | undefined>>();
  let drawing = 0;
  const waiting: (() => void)[] = [];

  const say = async <T>(work: Promise<T>, signal?: AbortSignal): Promise<T> => {
    try {
      const answer = await work;
      isOpen = true;
      return answer;
    } catch (cause) {
      const problem = problemWith(cause, computer.name, signal);
      if (shut.has(problem.code)) isOpen = false;
      throw problem;
    }
  };
  const start = () =>
    say(
      remoteHello(id).then(({ home, places }) => {
        started = { home, places };
        return started;
      }),
    );
  const at = async (path: string) => path || (started ?? (await start())).home;

  const keyFor = (path: string, size: number, modifiedAt: number) => keyOf(`${id}\n${path}\n${size}\n${modifiedAt}`);
  const infoOf = async (path: string) => fileOf((await remoteInfo(id, path)).entry);
  const bring = async (file: PhoneFile, progress?: Progress, signal?: AbortSignal, fresh?: boolean): Promise<Brought> => {
    // An older version can still be on this phone, so a copy asks first what the file is now.
    const { size, modifiedAt } = fresh ? await infoOf(file.path) : file;
    const known = openedFile(keyFor(file.path, size, modifiedAt), file.name);
    if (known.exists) return { uri: known.uri, file: { ...file, size, modifiedAt } };
    const coming = comingFile(file.name);
    const turn = life;
    try {
      const item = await takeFile(carrier, id, file.path, coming.uri, progress, signal);
      if (turn !== life) throw new FilesProblem("stopped", "Stopped.");
      const kept = openedFile(keyFor(file.path, item.size, item.modified_ms), file.name);
      dropFile(kept);
      await coming.move(kept);
      trimOpened(kept.uri);
      return { uri: kept.uri, file: { ...file, size: item.size, modifiedAt: item.modified_ms } };
    } catch (cause) {
      dropFile(coming);
      throw cause;
    }
  };

  /** Whether a file isn't there any more. A folder that can't be listed either is gone with it. */
  const isMissing = (path: string) =>
    remoteList(id, folderAbove(path), true).then(
      ({ entries, truncated }) => !truncated && !entries.some((entry) => entry.path === path),
      (cause: unknown) => asRemoteFilesError(cause).code === "failed",
    );

  const draw = async (file: PhoneFile, size: number, key: string) => {
    for (const type of ["jpg", "png"]) {
      const kept = thumbnailFile(key, type);
      if (kept.exists) return kept.uri;
    }
    const turn = life;
    if (drawing >= mostPictures) await new Promise<void>((go) => waiting.push(go));
    drawing++;
    try {
      if (turn !== life) return undefined;
      const picture = await remoteThumbnail(id, file.path, size);
      if (!picture || turn !== life) return undefined;
      const to = thumbnailFile(key, picture.mime === "image/png" ? "png" : "jpg");
      await to.write(picture.data, { encoding: "base64" });
      return to.uri;
    } finally {
      drawing--;
      // The newest first: those are the ones on screen.
      waiting.pop()?.();
    }
  };

  /** Goes on with copies on the computer, one after another. What fails says how to go on after it, when that is known. */
  const follow = (copies: readonly InsideTransfer[]): Work => async (progress, signal) => {
    const failed: { copy: InsideTransfer; cause: unknown }[] = [];
    const before = { done: 0, total: 0 };
    for (const copy of copies) {
      let now = { done: 0, total: 0 };
      try {
        await copy.go((done, total) => {
          now = { done, total };
          progress?.(before.done + done, before.total + total);
        }, signal);
      } catch (cause) {
        if (signal?.aborted) throw problemWith(cause, computer.name, signal);
        failed.push({ copy, cause });
      }
      before.done += now.done;
      before.total += now.total;
    }
    // When it can't be told what one of them did, going on with the others would look as if all of it worked.
    const lost = failed.find(({ copy }) => !copy.canGoOn);
    const first = lost ?? failed[0];
    if (!first) return;
    const problem = problemWith(first.cause, computer.name, signal, lost ? undefined : follow(failed.map(({ copy }) => copy)));
    // All of it landed, though not whole, so there is nothing left to try.
    throw problem.rest === undefined ? new FilesProblem(problem.code, problem.message, null) : problem;
  };

  const putBack = (items: readonly Pick<RemoteTrashed, "id" | "name">[]): PutBack => async () => {
    const { back, gone, failed, error } = await say(remotePutBack(id, items.map((item) => item.id)));
    const missing = items.filter((item) => !back.includes(item.id));
    if (!missing[0]) return;
    // What is gone from the Trash can't be put back any more.
    const left = missing.filter((item) => !gone.includes(item.id));
    const why = failed[0]?.error ?? (error ? problemWith(error, computer.name).message : "");
    throw new FilesProblem("failed", `“${missing[0].name}” couldn't be put back. ${why}`.trim(), left.length ? putBack(left) : null);
  };

  // Nothing there is deleted for good from here. That stays with the person at the computer.
  const trash: Trash = {
    list: async () => {
      const { items, cut } = await say(remoteTrashed(id));
      const shown = items.map(({ id: held, name, originalPath, trashedAt, kind, size }): TrashItem => ({
        id: held, name, folder: kind === "folder" || kind === "package", size, trashedAt, from: originalPath ? folderAbove(originalPath) : "",
      }));
      return Object.assign(shown.sort((a, b) => b.trashedAt - a.trashedAt), { cut });
    },
    doubts: async (items) => {
      const found = await say(remotePutBackDoubts(id, items.map((item) => item.id)));
      return found.flatMap(({ id: held, why }) => {
        const item = items.find((one) => one.id === held);
        return item ? [{ item, why }] : [];
      });
    },
    putBack: (items) => putBack(items)(),
  };

  /** Why some of a list wasn't done, though the rest was. */
  const partly = (failed: readonly RemoteFailure[], error?: RemoteFilesError) => {
    const [first] = failed;
    if (error) return problemWith(error, computer.name);
    return first && problemWith({ code: first.code ?? "failed", message: first.error }, computer.name);
  };

  return {
    computer,
    carrier,
    start,
    started: () => started,
    isOpen: () => isOpen,
    forget: () => {
      life++;
      started = undefined;
      isOpen = false;
      pictures.clear();
    },
    list: async (path, _signal, more) => {
      // The first page always asks the computer again, because its answer can have changed.
      const { entries, truncated } = await say(remoteList(id, path || (await start()).home, more?.hidden));
      return Object.assign(entries.map(fileOf), { cut: truncated === true });
    },
    thumbnail: async (file, size) => {
      if (!pictured(file)) return undefined;
      const key = keyOf(`${id}\n${file.path}\n${file.size}\n${file.modifiedAt}\n${size}`);
      if (!pictures.has(key))
        pictures.set(
          key,
          draw(file, size, key).catch(() => {
            // It may work the next time it is on screen.
            pictures.delete(key);
            return undefined;
          }),
        );
      return pictures.get(key);
    },
    contents: (file, progress, signal, fresh) => say(bring(file, progress, signal, fresh), signal),
    facts: (file) => say(remoteMedia(id, file.path)),
    find: async (words) => {
      const { items, state } = await say(remoteFind(id, words, mostFound));
      if (!items.length && state === "indexing")
        throw new FilesProblem("indexing", `${computer.name} is still getting its files ready to search. Try again in a while.`);
      if (!items.length && state !== "ready") throw new FilesProblem("no_index", `Search isn't ready on ${computer.name}. Open Files there first.`);
      return Object.assign(items.map(fileOf), { cut: items.length >= mostFound });
    },
    folderSize: (path) => say(remoteFolderSize(id, path)),
    say,
    createFolder: async (into, name) => fileOf(await say(remoteCreateFolder(id, await at(into), name))),
    rename: async (file, name) => fileOf(await say(remoteRename(id, file.path, name))),
    removes: "trash",
    trash,
    remove: async (files) => {
      const { trashed, failed, error } = await say(remoteTrash(id, files.map((file) => file.path)));
      const problem = partly(failed, error);
      const back = putBack(trashed);
      const stayed = files.filter((file) => !trashed.some((item) => item.originalPath === file.path));
      return problem ? Object.assign(back, { stayed: { files: stayed, problem } }) : back;
    },
    // The computer compares it right before it goes to the Trash there, so nothing newer goes with it.
    setOut: async (file, _to, _into, how) => {
      if (how === "copy") return undefined;
      const [marked] = await say(remoteMarks(id, [file.path]));
      const mark = marked?.mark ?? null;
      return async () => {
        if (mark === null) return `${computer.name} couldn't tell whether it changed`;
        try {
          await say(remoteTrash(id, [file.path], new Map([[file.path, mark]])));
        } catch (cause) {
          if (cause instanceof FilesProblem && cause.code === "changed") return "it changed while it was copied";
          throw cause;
        }
        return undefined;
      };
    },
    taken: async (files, into, here) => {
      const folder = await at(into);
      if (!here) return sameNames(files, (await say(remoteList(id, folder, true))).entries.map(fileOf));
      const found = await say(remoteConflicts(id, files.map((file) => file.path), folder));
      return new Map(found.map(({ source, existing }) => [source, fileOf(existing)]));
    },
    put: async (files, into, how, progress, signal, over) => {
      const folder = await at(into);
      for (const file of files) {
        const old = over?.get(file.path);
        if (!old || old.folder) continue;
        // One that is gone by now is no trouble: its name is free.
        const now = await say(infoOf(old.path)).catch(async (error: unknown) => {
          if (error instanceof FilesProblem && error.code === "failed" && (await isMissing(old.path))) return undefined;
          throw error;
        });
        if (!now || (now.size === old.size && now.modifiedAt === old.modifiedAt)) continue;
        // Nothing has begun yet, so trying again does all of it and keeps both of this one.
        over?.delete(file.path);
        throw newer(old, computer.name);
      }
      const copies = (["replace", "keep_both"] as const).flatMap((conflict) => {
        const paths = files.filter((file) => Boolean(over?.has(file.path)) === (conflict === "replace")).map((file) => file.path);
        return paths.length ? [new InsideTransfer(id, paths, { into: folder, move: how === "move", conflict })] : [];
      });
      await follow(copies)(progress, signal);
    },
    duplicate: async (files) => {
      const { failed, error } = await say(remoteDuplicate(id, files.map((file) => file.path)));
      const problem = partly(failed, error);
      // Trying all of them again would make a second copy of those that worked.
      if (problem) throw new FilesProblem(problem.code, problem.message, null);
    },
    add: async (uri, name, into, progress, signal, over) => {
      const folder = await at(into);
      const { size, lastModified } = new File(uri);
      // On a disk that tells capitals apart, only the old one's own name replaces it.
      const file = { uri, name: over?.name ?? name, size, modifiedMs: lastModified ?? Date.now() };
      const sending = sendFile(carrier, id, file, folder, over ? "replace" : "keep_both", progress, signal, stillIs(over));
      const path = await say(sending, signal).catch((error: unknown) => {
        throw over && error instanceof FilesProblem && error.code === "changed" ? newer(over, computer.name) : error;
      });
      const added: PhoneFile = { path: path ?? "", name: file.name, folder: false, size, modifiedAt: file.modifiedMs };
      if (!path) return added;
      // It is there, so a question that gets no answer must not look like a file that has to be added again.
      return remoteInfo(id, path).then(({ entry }) => fileOf(entry)).catch(() => added);
    },
    swap: async (path, over) => {
      const { entries, truncated } = await say(remoteList(id, folderAbove(over.path), true));
      const has = (wanted: string) => entries.some((entry) => entry.path === wanted);
      // An answer can get lost on the way back after the work was done, so each step looks first.
      if (!truncated && !has(path) && has(over.path)) return;
      if (truncated || has(over.path)) await say(remoteTrash(id, [over.path]));
      await say(remoteRename(id, path, over.name));
    },
    save: async (file, uri, sent = []) => {
      const turn = life;
      const changed = () => new FilesProblem("changed", `“${file.name}” changed on ${computer.name} while you were editing it.`);
      // The computer looks again before it replaces anything. Asking first saves sending a large file for nothing.
      const now = await say(infoOf(file.path)).catch(async (error: unknown) => {
        throw error instanceof FilesProblem && error.code === "failed" && (await isMissing(file.path)) ? changed() : error;
      });
      const isMine = sent.some(({ size, modifiedAt }) => isSent(now, { size, modifiedMs: modifiedAt }));
      if (!isMine && (now.size !== file.size || now.modifiedAt !== file.modifiedAt)) throw changed();
      const mine = { uri, name: file.name, size: new File(uri).size, modifiedMs: Date.now() };
      const version = { size: mine.size, modifiedAt: mine.modifiedMs };
      const expected = { size: now.size, modified_ms: now.modifiedAt };
      await say(sendFile(carrier, id, mine, folderAbove(file.path), "replace", undefined, undefined, expected)).catch((error: unknown) => {
        if (!(error instanceof FilesProblem)) throw error;
        throw error.code === "changed" ? changed() : new FilesProblem(error.code, error.message, error.rest, version);
      });
      // It is saved by now, so a question that gets no answer changes nothing about that.
      const there = await say(infoOf(file.path)).catch(() => undefined);
      // Someone can have changed it again already. The next save has to find what was sent here, not theirs.
      const saved = there && isSent(there, mine) ? there : { ...(there ?? file), ...version };
      // It is here already, so opening or sharing it doesn't bring it again.
      if (turn !== life) return saved;
      const kept = openedFile(keyFor(file.path, saved.size, saved.modifiedAt), file.name);
      await new File(uri).copy(kept, { overwrite: true }).catch(() => dropFile(kept));
      return saved;
    },
  };
}

/**
 * Copies a file or a folder from one computer to another. Its contents don't come to this phone. `over` has its name
 * there and goes to the Trash there once the new one is whole, if it is still what it was.
 */
export async function copyBetween(
  from: ComputerSource,
  file: PhoneFile,
  to: ComputerSource,
  into: string,
  over: PhoneFile | undefined,
  progress?: Progress,
  signal?: AbortSignal,
) {
  const names = { [from.computer.id]: from.computer.name, [to.computer.id]: to.computer.name };
  try {
    const folder = into || (await to.start()).home;
    await sendBetween(from.carrier, { computer: from.computer.id, path: file.path }, { computer: to.computer.id, into: folder }, over ? "replace" : "keep_both", progress, signal, stillIs(over));
  } catch (cause) {
    if (cause instanceof FilesProblem) throw cause;
    const error: RemoteFilesError = asRemoteFilesError(cause);
    // The computer it comes from says the same word when the file itself changed.
    if (over && error.code === "changed" && (error.computer ?? to.computer.id) === to.computer.id) throw newer(over, to.computer.name);
    throw problemWith(error, names[error.computer ?? to.computer.id] ?? to.computer.name, signal);
  }
}
