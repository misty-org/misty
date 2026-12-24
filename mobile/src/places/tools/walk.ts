import { isComputer } from "../computer_source";
import { folderAbove } from "../file_words";
import { FilesProblem, type FileSource, type PhoneFile } from "../source";

export const stopIf = (signal?: AbortSignal) => {
  if (signal?.aborted) throw new FilesProblem("stopped", "Stopped.");
};

/** A folder with everything in it, all the way down. */
export type Grown = { file: PhoneFile; inside: Grown[]; bytes: number; items: number };

/** Looks through a folder on this phone or in a storage. `told` is given how many things it has seen so far. */
export async function growAll(source: FileSource, folder: PhoneFile, signal?: AbortSignal, told?: (seen: number) => void, hidden = false): Promise<Grown> {
  let seen = 0;
  const grow = async (file: PhoneFile): Promise<Grown> => {
    stopIf(signal);
    if (!file.folder) return { file, inside: [], bytes: file.size, items: 0 };
    const found = await source.list(file.path, signal, { hidden });
    if (found.cut) throw new FilesProblem("too_many", `“${file.name}” holds too many files to look through.`);
    seen += found.length;
    told?.(seen);
    const inside: Grown[] = [];
    for (const item of found) inside.push(await grow(item));
    return { file, inside, bytes: inside.reduce((sum, item) => sum + item.bytes, 0), items: inside.reduce((sum, item) => sum + 1 + item.items, 0) };
  };
  return grow(folder);
}

/** Every file in a folder, all the way down. */
export const filesIn = (grown: Grown): PhoneFile[] => (grown.file.folder ? grown.inside.flatMap(filesIn) : [grown.file]);

/** The folder of a page, as the tools take it. */
export const folderAt = (path: string, name: string): PhoneFile => ({ path, name, folder: true, size: 0, modifiedAt: 0 });

/** A folder's path as the tools need it. A computer's first folder has none of its own until the computer said it. */
export const realPath = async (source: FileSource, path: string) =>
  path || !isComputer(source) ? path : (source.started() ?? (await source.start())).home;

/** A file as it is now, for one that is only known by its path. */
export async function fileAt(source: FileSource, path: string, signal?: AbortSignal) {
  const found = (await source.list(folderAbove(path), signal, { hidden: true })).find((file) => file.path === path);
  if (!found) throw new FilesProblem("gone", `“${path.split(/[\\/]/).pop()}” isn't there any more. It may have been moved or deleted.`);
  return found;
}
