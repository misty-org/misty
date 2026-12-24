import { Directory, File, Paths } from "expo-file-system";

const android = process.env.EXPO_OS === "android";

/**
 * Where the app keeps files that a person shouldn't meet outside Misty. iOS's Files app shows everything in the
 * Documents folder, so nothing but the "Misty" folder may be in there. Android shows that folder to nobody.
 */
export const privateFolder = android ? Paths.document : new Directory(Paths.document.parentDirectory, "Library", "Application Support");

/** Moves what is in one folder to another, without replacing anything there, and takes the empty folder away. */
export function moveAll(before: Directory, now: Directory) {
  if (!before.exists) return;
  now.create({ intermediates: true, idempotent: true });
  for (const item of before.list()) if (item instanceof File && !new File(now, item.name).exists) item.moveSync(now);
  if (!before.list().length) before.delete();
}

/**
 * Takes the Library's files, unsaved changes and kept choices out of Documents, where earlier versions kept them.
 * Nothing points at the Library's files when the app starts, because its list isn't kept between starts, and the rest
 * is found by its name alone.
 */
export function movePrivateData() {
  if (android) return;
  try {
    moveAll(new Directory(Paths.document, "library"), new Directory(privateFolder, "library"));
    moveAll(new Directory(Paths.document, "files", "unsaved"), new Directory(privateFolder, "files", "unsaved"));
    moveAll(new Directory(Paths.document, "kept"), new Directory(privateFolder, "kept"));
    const files = new Directory(Paths.document, "files");
    if (files.exists && !files.list().length) files.delete();
  } catch (error) {
    console.warn("Some of Misty's own files are still in Documents.", error);
  }
}

// Whoever needs the folder loads this first, so nothing that is in use moves.
movePrivateData();
