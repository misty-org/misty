import { extensionOf } from "@misty/work/files/file_kinds";
import { File } from "expo-file-system";
import { reasonOf } from "@/model/reason";
import { latest, useLibrary } from "@/model/library_store";
import type { LibraryFile, LibraryPlace } from "@/model/library_types";
import { keptFile } from "./contents";

/** "Untitled sheet.xlsx", then "Untitled sheet 2.xlsx". */
export function freeName(spaceId: string, name: string, extension: string) {
  const taken = new Set(useLibrary.getState().files.flatMap((file) => (file.spaceId === spaceId ? [file.name.toLocaleLowerCase()] : [])));
  let free = `${name}${extension}`;
  for (let count = 2; taken.has(free.toLocaleLowerCase()); count++) free = `${name} ${count}${extension}`;
  return free;
}

/** Adds files the person picks to a Space's Library. One that fails doesn't stop the others. */
export async function uploadFiles(spaceId: string, place?: LibraryPlace): Promise<string[]> {
  const picked = await File.pickFileAsync({ multipleFiles: true });
  if (picked.canceled) return [];
  const added: string[] = [];
  const failed: string[] = [];
  for (const from of picked.result) {
    try {
      const to = keptFile(from.name);
      await from.copy(to);
      const [, name = from.name, extension = ""] = /^(.*?)(\.[^.]+)?$/.exec(from.name) ?? [];
      added.push(await useLibrary.getState().add(spaceId, freeName(spaceId, name, extension), to.uri, to.size, place));
    } catch (reason) {
      failed.push(`${from.name} couldn’t upload. ${reasonOf(reason)}`);
    }
  }
  if (failed.length) throw new Error(failed.join("\n"));
  return added;
}

/** Puts a file the person picks in the place of the current version, which stays in the file's versions. */
export async function uploadVersion(file: LibraryFile): Promise<boolean> {
  const picked = await File.pickFileAsync();
  if (picked.canceled) return false;
  const from = picked.result;
  if (extensionOf(from.name) !== extensionOf(file.name)) throw new Error("Choose a file of the same type for this version.");
  const to = keptFile(file.name);
  await from.copy(to);
  await useLibrary.getState().save(file.id, to.uri, to.size, (file.lastVersion ?? latest(file).version) + 1);
  return true;
}
