import type { ArchiveItem } from "@misty/work/files/archive_tree";
import { remoteCompress, remoteExtract, remoteLookInside, type ArchiveLook } from "@misty/work/files/remote_tools";
import { Directory, File, Paths } from "expo-file-system";
import { hasEngine, NoAnswer } from "../../../modules/session";
import { lookInZip, packZip, unpackZip, type ZipEntry } from "../../../modules/session/archive";
import { isComputer } from "../computer_source";
import { run } from "../copy_list";
import { countText, folderAbove, titleFor } from "../file_words";
import { holdOpened } from "../phone_cache";
import { FilesProblem, type FileSource, type OpenPlace, type PhoneFile } from "../source";
import { freeBeside } from "./looking";
import { growAll, stopIf, type Grown } from "./walk";

const every = /.\.(zip|cbz|7z|rar|tar|tgz|tbz2?|txz|tar\.(gz|bz2|xz))$/i;
const zips = /.\.(zip|cbz)$/i;
const ending = /\.(tar\.(gz|bz2|xz)|[^.]+)$/i;

/** Whether Misty can look in it where it is. A computer opens every kind, and this phone only zips. */
export const opensArchive = (source: FileSource, file: PhoneFile) => !file.folder && (isComputer(source) ? every : zips).test(file.name) && (isComputer(source) || hasEngine);
export const canZip = (source: FileSource) => isComputer(source) || (hasEngine && Boolean(source.add));

const workFolder = () => {
  const folder = new Directory(Paths.cache, "archives", `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`);
  folder.create({ intermediates: true });
  return folder;
};
const drop = (folder: Directory) => {
  try {
    if (folder.exists) folder.delete();
  } catch {
    // The phone clears its cache by itself.
  }
};

/** Says what went wrong with a zip on this phone. */
const say = async <T>(work: Promise<T>): Promise<T> => {
  try {
    return await work;
  } catch (cause) {
    if (cause instanceof NoAnswer) throw new FilesProblem(cause.why === "aborted" ? "stopped" : (cause.code ?? "failed"), cause.why === "aborted" ? "Stopped." : cause.message);
    throw cause;
  }
};

const atOf = (at: [number, number, number, number, number, number] | null) => (at ? new Date(at[0], at[1] - 1, at[2], at[3], at[4], at[5]).getTime() : undefined);

export async function lookInside(source: FileSource, file: PhoneFile, signal: AbortSignal): Promise<ArchiveLook> {
  if (isComputer(source)) return source.say(remoteLookInside(source.computer.id, file.path, signal), signal);
  const { uri } = await source.contents(file, undefined, signal);
  const { items, leftOut, cut } = await say(lookInZip(uri, signal));
  return { items: items.map(({ modified, ...item }): ArchiveItem => ({ ...item, modifiedMs: atOf(modified) })), leftOut, cut };
}

/** Brings one file out of a zip on this phone, to look at it. */
export async function headInside(source: FileSource, file: PhoneFile, item: string, signal: AbortSignal) {
  const { uri } = await source.contents(file, undefined, signal);
  const folder = workFolder();
  const { entries } = await say(unpackZip(uri, folder.uri, [item], undefined, signal));
  const at = entries.find((entry) => entry.path === item)?.at;
  if (!at) throw new FilesProblem("failed", "This file couldn't be taken out of the archive.");
  return { uri: at, done: () => drop(folder) };
}

const leftWords = (leftOut: number) => (leftOut ? `${countText(leftOut, "item")} that Files won't unpack ${leftOut === 1 ? "was" : "were"} left out.` : undefined);

/** Unpacks an archive, or some of what is in it, into a new folder beside it. */
export function startExtract({ place, source }: OpenPlace, file: PhoneFile, items?: readonly string[]) {
  const what = items ? `${countText(items.length)} from “${file.name}”` : `“${file.name}”`;
  const labels = { doing: `Extracting ${what}`, done: `Extracted ${what}`, failed: `Couldn't extract ${what}` };
  if (isComputer(source)) {
    run({
      labels, places: [place.id], here: false, alone: false,
      act: async (_, signal) => {
        const { created, leftOut } = await source.say(remoteExtract(source.computer.id, file.path, items, signal), signal);
        return { label: `Extracted ${what} into “${created.split(/[\\/]/).pop()}”`, note: leftWords(leftOut) };
      },
    });
    return;
  }
  /** Outlast a problem, so trying again goes on with what isn't there yet. */
  let unpacked: { entries: ZipEntry[]; leftOut: number; folder: Directory } | undefined;
  let into: { folder: PhoneFile; name: string } | undefined;
  const made = new Map<string, string>();
  const there = new Set<string>();
  run({
    labels, places: [place.id], here: true, alone: false, rests: true,
    given: () => unpacked && drop(unpacked.folder),
    act: async (progress, signal, rest) => {
      const { add, createFolder } = source;
      if (!add || !createFolder) throw new FilesProblem("no_adding", "Files can't be added there.");
      if (!unpacked) {
        const { uri } = await source.contents(file, undefined, signal, true);
        const folder = workFolder();
        try {
          unpacked = { ...(await say(unpackZip(uri, folder.uri, items, progress, signal))), folder };
        } catch (error) {
          drop(folder);
          throw error;
        }
      }
      if (into === undefined) {
        const beside = await freeBeside(source, file, file.name.replace(ending, "") || "Archive", true);
        // One that was cut off never looks whole.
        into = { folder: await createFolder(beside.into, source.rename ? `${beside.name} (not finished)` : beside.name), name: beside.name };
      }
      const { entries, folder, leftOut } = unpacked;
      const root = into.folder.path;
      const folderFor = async (path: string): Promise<string> => {
        if (!path) return root;
        const known = made.get(path);
        if (known) return known;
        const above = await folderFor(path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "");
        const now = (await createFolder(above, path.slice(path.lastIndexOf("/") + 1))).path;
        made.set(path, now);
        return now;
      };
      for (const entry of entries) {
        await rest();
        stopIf(signal);
        if (there.has(entry.path)) continue;
        progress(there.size, entries.length, "files");
        if (entry.folder) await folderFor(entry.path);
        else if (entry.at) {
          const cut = entry.path.lastIndexOf("/");
          await add(entry.at, entry.path.slice(cut + 1), await folderFor(cut < 0 ? "" : entry.path.slice(0, cut)), undefined, signal);
          new File(entry.at).delete();
        }
        there.add(entry.path);
      }
      drop(folder);
      const whole = source.rename ? await source.rename(into.folder, into.name) : into.folder;
      return { label: `Extracted ${what} into “${whole.name}”`, note: leftWords(leftOut) };
    },
  });
}

/** Makes one zip of these beside them. */
export function startZip({ place, source }: OpenPlace, files: readonly PhoneFile[]) {
  const [first] = files;
  if (!first) return;
  const what = titleFor(files);
  const labels = { doing: `Making a zip of ${what}`, done: `Made a zip of ${what}`, failed: `Couldn't make a zip of ${what}` };
  if (isComputer(source)) {
    run({
      labels, places: [place.id], here: false, alone: false,
      act: async (_, signal) => {
        const made = await source.say(remoteCompress(source.computer.id, files.map(({ path }) => path), signal), signal);
        return { label: `Made “${made.split(/[\\/]/).pop()}”` };
      },
    });
    return;
  }
  run({
    labels, places: [place.id], here: true, alone: false, rests: true,
    act: async (progress, signal, rest) => {
      if (!source.add) throw new FilesProblem("no_adding", "Files can't be added there.");
      const grown: Grown[] = [];
      for (const file of files) grown.push(await growAll(source, file, signal, undefined, source.far));
      const entries: ZipEntry[] = [];
      const total = grown.reduce((sum, item) => sum + item.bytes, 0);
      let done = 0;
      const used = new Set<string>();
      /** What was brought stays on this phone until the zip is made. */
      const held: (() => void)[] = [];
      const gather = async ({ file, inside }: Grown, above: string) => {
        const path = above + file.name;
        // Files that a search found can have one name, and a zip has room for one of them.
        if (used.has(path)) throw new FilesProblem("name", `Two of these are called “${file.name}”. Rename one of them first.`);
        used.add(path);
        if (file.folder) {
          entries.push({ path, folder: true });
          for (const item of inside) await gather(item, `${path}/`);
          return;
        }
        await rest();
        stopIf(signal);
        const { uri } = await source.contents(file, (part, all) => progress(done + (all ? (file.size * part) / all : 0), total), signal, true);
        held.push(holdOpened(uri));
        done += file.size;
        entries.push({ path, folder: false, at: uri });
      };
      const folder = workFolder();
      try {
        for (const item of grown) await gather(item, "");
        const zip = new File(folder, "archive.zip");
        await say(packZip(entries, zip.uri, progress, signal));
        const stem = first.folder ? first.name : first.name.replace(/(?!^)\.[^.]+$/, "");
        const beside = await freeBeside(source, first, files.length === 1 ? `${stem}.zip` : "Archive.zip", false);
        const added = await source.add(zip.uri, beside.name, folderAbove(first.path), progress, signal);
        return { label: `Made “${added.name}”` };
      } finally {
        held.forEach((release) => release());
        drop(folder);
      }
    },
  });
}
