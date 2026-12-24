import { remoteRenameMany, remoteRenamePreview } from "@misty/work/files/remote_tools";
import { renamePreview, type RenamePreview } from "@misty/work/files/rename_names";
import type { RenameRule } from "@misty/work/files/rename_steps";
import { isComputer } from "../computer_source";
import { folderAbove, nameProblem } from "../file_words";
import { useFiles } from "../files_store";
import { followKept } from "../kept_items";
import { followPins } from "../pins";
import { FilesProblem, type OpenPlace, type PhoneFile } from "../source";

/** What each file would be called. The names already in a folder are asked for once and kept in `held`. */
export async function previewNames({ source }: OpenPlace, files: readonly PhoneFile[], rule: RenameRule, held: Map<string, string[]>): Promise<RenamePreview[]> {
  if (isComputer(source)) return source.say(remoteRenamePreview(source.computer.id, files.map(({ path }) => path), rule));
  const folder = folderAbove(files[0]!.path);
  if (!held.has(folder)) held.set(folder, (await source.list(folder, undefined, { hidden: true })).map(({ name }) => name));
  // This phone's own folders keep no hidden files.
  const problemWith = (name: string) => nameProblem(name) ?? (!source.far && name.startsWith(".") ? "A name can't start with a dot here" : undefined);
  return renamePreview(files, rule, held.get(folder)!, problemWith);
}

/** Renames those that have no problem, and answers with what went wrong with any of the others. It throws when none was renamed. */
export async function renameAll({ place, source }: OpenPlace, files: readonly PhoneFile[], rule: RenameRule, shown: readonly RenamePreview[]): Promise<string | undefined> {
  const follow = (file: PhoneFile, path: string, name: string) => {
    followPins(place.id, file, { path, name });
    followKept(place.id, file, { path, name });
  };
  const going = files.flatMap((file, index) => {
    const { to, clash } = shown[index] ?? { to: file.name, clash: true };
    return clash || to === file.name ? [] : [{ file, to }];
  });
  const problems: string[] = [];
  try {
    if (isComputer(source)) {
      const { created, failed, error } = await source.say(remoteRenameMany(source.computer.id, files.map(({ path }) => path), rule));
      const landed = new Set(created);
      for (const { file, to } of going) {
        const path = file.path.slice(0, -file.name.length) + to;
        if (landed.has(path)) follow(file, path, to);
      }
      problems.push(...failed.map((one) => one.error));
      if (error) await source.say(Promise.reject(error)).catch((cause: unknown) => problems.unshift((cause as Error).message));
    } else {
      const { rename } = source;
      if (!rename) throw new FilesProblem("failed", "Files here can't be renamed.");
      for (const { file, to } of going) {
        try {
          const now = await rename(file, to);
          follow(file, now.path, now.name);
        } catch (error) {
          problems.push(error instanceof Error ? error.message : `“${file.name}” couldn't be renamed.`);
        }
      }
      if (problems.length && problems.length === going.length) throw new FilesProblem("failed", problems[0]!);
    }
  } finally {
    useFiles.getState().changed(place.id);
  }
  return problems.length > 1 ? `${problems[0]} ${problems.length - 1} more had a problem too.` : problems[0];
}
