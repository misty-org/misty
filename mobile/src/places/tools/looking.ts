import type { RemoteCut, SizePart } from "@misty/work/files/remote_tools";
import { remoteCompare, remoteDuplicates, remoteSizes, type CompareRow } from "@misty/work/files/remote_tools";
import { sumOf } from "../../../modules/session/archive";
import { hasEngine } from "../../../modules/session";
import { isComputer } from "../computer_source";
import { folderAbove, freeName } from "../file_words";
import { FilesProblem, type FileSource, type PhoneFile } from "../source";
import { filesIn, folderAt, growAll, stopIf, type Grown } from "./walk";

/** Says how far a tool is: "Looked at 1,200 items". */
export type Looked = (words: string) => void;
const seenWords = (seen: number) => `Looked at ${seen.toLocaleString()} item${seen === 1 ? "" : "s"}`;

/** Files with the very same contents. */
export type Same = { size: number; files: PhoneFile[] };

const nameOf = (path: string) => path.split(/[\\/]/).pop() || path;

/** Finds files in a folder that are the same. A computer does it by itself, and this phone brings only files of the same size. */
export async function findDuplicates(source: FileSource, path: string, signal: AbortSignal, told: Looked): Promise<RemoteCut<Same>> {
  if (isComputer(source)) {
    const { items, cut } = await source.say(remoteDuplicates(source.computer.id, path, signal), signal);
    return {
      items: items.map(({ size, paths }) => ({ size, files: paths.map((at) => ({ path: at, name: nameOf(at), folder: false, size, modifiedAt: 0 })) })),
      cut,
    };
  }
  if (!hasEngine) throw new FilesProblem("app_old", "This version of Misty can't do this yet. Update Misty, then try again.");
  const files = filesIn(await growAll(source, folderAt(path, nameOf(path)), signal, (seen) => told(seenWords(seen))));
  const bySize = new Map<number, PhoneFile[]>();
  // Google's own documents have no contents to compare, and an empty file is like every other.
  for (const file of files) if (file.size && !file.readOnly) bySize.set(file.size, [...(bySize.get(file.size) ?? []), file]);
  const alike = [...bySize.values()].filter((group) => group.length > 1);
  const count = alike.reduce((sum, group) => sum + group.length, 0);
  let done = 0;
  const found: Same[] = [];
  for (const group of alike) {
    const bySum = new Map<string, PhoneFile[]>();
    for (const file of group) {
      stopIf(signal);
      told(`Comparing ${(done++).toLocaleString()} of ${count.toLocaleString()} files`);
      const { uri } = await source.contents(file, undefined, signal);
      const sum = await sumOf(uri, signal);
      bySum.set(sum, [...(bySum.get(sum) ?? []), file]);
    }
    for (const same of bySum.values()) if (same.length > 1) found.push({ size: group[0]!.size, files: same });
  }
  return { items: found.sort((a, b) => b.size * (b.files.length - 1) - a.size * (a.files.length - 1)), cut: false };
}

/** What each thing in a folder takes up, the largest first. */
export async function sizesIn(source: FileSource, path: string, signal: AbortSignal, told: Looked): Promise<RemoteCut<SizePart>> {
  if (isComputer(source)) return source.say(remoteSizes(source.computer.id, path, signal), signal);
  const { inside } = await growAll(source, folderAt(path, nameOf(path)), signal, (seen) => told(seenWords(seen)), true);
  const items = inside.map(({ file, bytes, items: held }) => ({ name: file.name, path: file.path, folder: file.folder, bytes, items: held }));
  return { items: items.sort((a, b) => b.bytes - a.bytes), cut: false };
}

/** Everything under a folder by where it is in it. */
function byPlace(grown: Grown, above = "", all = new Map<string, PhoneFile>()) {
  for (const item of grown.inside) {
    const relative = above + item.file.name;
    all.set(relative, item.file);
    byPlace(item, `${relative}/`, all);
  }
  return all;
}

/** What is different between two folders, which can be in two places. Files of one size count as changed when their dates differ and so do their contents. */
export async function compareFolders(
  left: { source: FileSource; path: string },
  right: { source: FileSource; path: string },
  signal: AbortSignal,
  told: Looked,
): Promise<RemoteCut<CompareRow>> {
  const { source } = left;
  if (isComputer(source) && isComputer(right.source) && source.computer.id === right.source.computer.id)
    return source.say(remoteCompare(source.computer.id, left.path, right.path, signal), signal);
  const seen = [0, 0];
  const look = async (side: 0 | 1, { source: from, path }: typeof left) =>
    byPlace(await growAll(from, folderAt(path, nameOf(path)), signal, (now) => {
      seen[side] = now;
      told(seenWords(seen[0]! + seen[1]!));
    }));
  const [one, two] = await Promise.all([look(0, left), look(1, right)]);
  const rows: CompareRow[] = [];
  const again: { row: CompareRow; a: PhoneFile; b: PhoneFile }[] = [];
  for (const [relative, a] of one) {
    const b = two.get(relative);
    const row: CompareRow = { relative, state: b ? "same" : "only-left", folder: a.folder, leftSize: a.size, rightSize: b?.size };
    if (b && (a.folder !== b.folder || (!a.folder && a.size !== b.size))) row.state = "changed";
    // The same size with another date can still be the same file, so its contents say.
    else if (b && !a.folder && Math.abs(a.modifiedAt - b.modifiedAt) > 2000) again.push({ row, a, b });
    rows.push(row);
  }
  for (const [relative, b] of two) if (!one.has(relative)) rows.push({ relative, state: "only-right", folder: b.folder, rightSize: b.size });
  for (const [index, { row, a, b }] of again.entries()) {
    stopIf(signal);
    told(`Comparing ${index.toLocaleString()} of ${again.length.toLocaleString()} files`);
    if (!(await areSame(left.source, a, right.source, b, signal))) row.state = "changed";
  }
  return { items: rows.sort((x, y) => x.relative.localeCompare(y.relative)), cut: false };
}

/** Whether two files have the same contents. */
export async function areSame(from: FileSource, a: PhoneFile, to: FileSource, b: PhoneFile, signal: AbortSignal) {
  // Photos doesn't always know how big one is until it is brought here.
  if (a.size && b.size && a.size !== b.size) return false;
  const [one, two] = await Promise.all([from.contents(a, undefined, signal), to.contents(b, undefined, signal)]);
  const [first, second] = await Promise.all([sumOf(one.uri, signal), sumOf(two.uri, signal)]);
  return first === second;
}

/** A free name beside a file. */
export async function freeBeside(source: FileSource, file: PhoneFile, name: string, folder: boolean) {
  const above = folderAbove(file.path);
  const there = await source.list(above, undefined, { hidden: true });
  return { into: above, name: freeName(name, new Set(there.map((item) => item.name)), folder) };
}
