import { plainName } from "./file_words";
import type { FileSource, Going, OpenPlace, Over, PhoneFile } from "./source";

/** Which of these have a name that `there` holds already. */
export function sameNames(going: readonly Going[], there: readonly PhoneFile[]): Over {
  const exact = new Map(there.map((file) => [file.name.normalize("NFC"), file]));
  // Most disks take two names that differ only in case for one, and so do people.
  const alike = new Map(there.map((file) => [plainName(file.name), file]));
  const taken: Over = new Map();
  for (const { path, name } of going) {
    const old = exact.get(name.normalize("NFC")) ?? alike.get(plainName(name));
    if (old) taken.set(path, old);
  }
  return taken;
}

/** Something whose name is taken where it goes. `replaces` says whether it could take the place of what is `there`. */
export type Clash = { item: Going; there: PhoneFile; replaces: boolean };
export type Answer = "both" | "skip" | "replace";
export type Answers = ReadonlyMap<string, Answer>;

/** Whether what is replaced can still be brought back from a trash. */
export const keepsReplaced = ({ removes, keepsReplaced: kept }: FileSource) => kept ?? removes === "trash";

const isInside = (path: string, folder: string) => path.startsWith(folder) && /^[\\/]/.test(path.slice(folder.length));

/** What the person has to be asked about before these go there. `here` says that they are in that place already. */
export async function findClashes(files: readonly Going[], { source }: OpenPlace, into: string, here: boolean): Promise<Clash[]> {
  const taken = files.length ? await source.taken?.(files, into, here) : undefined;
  if (!taken?.size) return [];
  return files.flatMap((item) => {
    const there = taken.get(item.path);
    if (!there) return [];
    // What is deleted for good is never more than the person can see: a file for a file, a folder for a folder.
    const alike = keepsReplaced(source) || item.folder === there.folder;
    // It would go away with the folder it is in.
    const within = here && isInside(item.path, there.path);
    // Two picked folders can hold the very same file, and a move would then replace it with itself and delete it.
    const itself = source.removes !== "trash" && item.size === there.size && item.modifiedAt === there.modifiedAt;
    return [{ item, there, replaces: alike && !within && !itself && !there.readOnly }];
  });
}

/** Gives the answer to the next clash, or to all that are left and can take it. The others are asked about in turn. */
export function answered(clashes: readonly Clash[], answers: Answers, answer: Answer, all: boolean): Answers {
  const next = new Map(answers);
  for (const { item, replaces } of clashes) {
    if (next.has(item.path) || (answer === "replace" && !replaces)) continue;
    next.set(item.path, answer);
    if (!all) break;
  }
  return next;
}

/** What goes there after the person has answered, and what of it replaces something. */
export function settled<Item extends Going>(files: readonly Item[], clashes: readonly Clash[], answers: Answers): { files: Item[]; over: Over } {
  const over: Over = new Map();
  const replaced = new Set<string>();
  for (const { item, there } of clashes) {
    // Two with one name can't both have its place, so the second gets a number.
    if (answers.get(item.path) !== "replace" || replaced.has(there.path)) continue;
    replaced.add(there.path);
    over.set(item.path, there);
  }
  return { files: files.filter((file) => answers.get(file.path) !== "skip"), over };
}
