import { remoteChecksum, remoteFreeSpace, remoteRestoreVersion, remoteVersions, type FileVersion } from "@misty/work/files/remote_tools";
import { hasEngine } from "../../../modules/session";
import { sumOf } from "../../../modules/session/archive";
import { isComputer } from "../computer_source";
import { useFiles } from "../files_store";
import type { FileSource, OpenPlace, PhoneFile } from "../source";
import { growAll } from "./walk";

export const canSum = (source: FileSource, file: PhoneFile) => !file.folder && (isComputer(source) || hasEngine);

/** The SHA-256 of a file's contents. A computer reads the file itself, and any other one is brought here. */
export async function checksum(source: FileSource, file: PhoneFile, signal: AbortSignal) {
  if (isComputer(source)) return source.say(remoteChecksum(source.computer.id, file.path), signal);
  const { uri } = await source.contents(file, undefined, signal, true);
  return sumOf(uri, signal);
}

/** How much is in a folder. */
export async function folderFacts(source: FileSource, folder: PhoneFile, signal: AbortSignal) {
  if (isComputer(source)) return source.folderSize(folder.path);
  const { bytes, items } = await growAll(source, folder, signal, undefined, true);
  return { bytes, items };
}

/** What is left on the drive a folder is on. Only a computer says it. */
export const freeSpace = (source: FileSource, path: string) => (isComputer(source) ? source.say(remoteFreeSpace(source.computer.id, path)) : Promise.resolve(undefined));

/** The versions of a file that its computer kept when Misty replaced it. No other place has any. */
export const versionsOf = (source: FileSource, file: PhoneFile): Promise<FileVersion[]> =>
  isComputer(source) ? source.say(remoteVersions(source.computer.id, file.path)) : Promise.resolve([]);

export async function bringBackVersion({ place, source }: OpenPlace, file: PhoneFile, id: number) {
  if (!isComputer(source)) return;
  await source.say(remoteRestoreVersion(source.computer.id, file.path, id));
  useFiles.getState().changed(place.id);
}
