import { File } from "expo-file-system";
import { phoneWord } from "@/shell/this_phone";
import { isComputer } from "./computer_source";
import { addFailed, addNote } from "./copy_list";
import { useFiles } from "./files_store";
import { dropFile, unsavedFiles } from "./phone_cache";
import { mistyFolder, pickedKnown } from "./phone";
import { FilesProblem, inStorage, onComputer, type FilePlace, type FileSource, type PhoneFile, type Version } from "./source";
import { useStorage } from "./storage_accounts";

/**
 * A change that isn't in its place yet, with what it takes to put it there. `file` is what the change was made to, so a
 * save has to find that one. `sent` are versions of this change that may have landed without a word.
 */
export type Unsaved = { placeId: string; file: PhoneFile; folder: string; uri: string; sent?: Version[] };

/** The file an edit was made to isn't what it was, or isn't there any more, so the edit needs a place of its own. */
export const changedSince = (error: unknown, { kind }: FilePlace) =>
  // A computer that is "gone" is only offline.
  error instanceof FilesProblem && (error.code === "changed" || (kind !== "computer" && ["gone", "folder"].includes(error.code)));

const noteOf = (uri: string) => new File(`${uri}.json`);

/** Writes a change down beside its contents, so it is found again if Misty is closed first. */
export async function noteUnsaved(unsaved: Unsaved) {
  await noteOf(unsaved.uri).write(JSON.stringify(unsaved));
}

export const forgetNote = (uri: string) => dropFile(noteOf(uri));

export function forgetUnsaved(uri: string) {
  forgetNote(uri);
  dropFile(new File(uri));
}

/** "Notes (my changes).md" */
export const mineName = (name: string) => {
  const [, stem = name, extension = ""] = /^(.+?)(\.[^.]+)?$/.exec(name) ?? [];
  return `${stem} (my changes)${extension}`;
};

async function isFolderGone(source: FileSource, folder: string, error: unknown) {
  if (!(error instanceof FilesProblem)) return false;
  if (!isComputer(source)) return ["gone", "folder"].includes(error.code);
  // A computer has no word of its own for this, so it is asked whether it can still list the folder.
  return error.code === "failed" && source.list(folder).then(() => false, (cause: unknown) => cause instanceof FilesProblem && cause.code === "failed");
}

/**
 * Puts a change beside the file it was made to, which changed meanwhile. When that folder is gone, the change goes to
 * Misty's own folder on this phone, and `place` says so.
 */
export async function keepBoth(source: FileSource, { file, folder, uri }: Unsaved): Promise<{ file: PhoneFile; place?: FilePlace }> {
  const name = mineName(file.name);
  try {
    if (!source.add) throw new FilesProblem("no_adding", "A copy can't be kept there.");
    return { file: await source.add(uri, name, folder) };
  } catch (error) {
    const misty = mistyFolder();
    if (!misty?.source.add || !(await isFolderGone(source, folder, error))) throw error;
    return { file: await misty.source.add(uri, name, misty.place.root), place: misty.place };
  }
}

/** Lists a change that couldn't be saved before its file was closed. */
export function offerUnsaved(place: FilePlace, source: FileSource, unsaved: Unsaved, problem: string, both: boolean) {
  const { file, uri, sent } = unsaved;
  const act = async () => {
    try {
      const kept = both ? await keepBoth(source, unsaved) : void (await source.save?.(file, uri, sent));
      forgetUnsaved(uri);
      useFiles.getState().changed(kept?.place?.id ?? place.id);
      if (kept?.place) addNote(`Kept “${kept.file.name}” in ${kept.place.name}`, "The folder it was in is gone.", kept.place.id);
    } catch (error) {
      let now = unsaved;
      if (error instanceof FilesProblem && error.sent) {
        now = { ...unsaved, sent: [...(sent ?? []), error.sent] };
        await noteUnsaved(now).catch(() => undefined);
      }
      offerUnsaved(place, source, now, error instanceof Error ? error.message : problem, both || changedSince(error, place));
    }
  };
  addFailed({
    label: `Your changes to “${file.name}” aren't saved`,
    problem,
    places: [place.id],
    again: { label: both ? "Keep both" : "Try again", act: () => void act() },
    loses: { title: "Discard your changes?", body: `Your changes to “${file.name}” are only on this ${phoneWord}. You can't get them back.` },
    forget: () => forgetUnsaved(uri),
  });
}

/** Lists a change that couldn't even be written down on this phone before its file was closed, as when it is full. */
export function offerUnwritten(place: FilePlace, name: string, problem: string, again: () => void, forget: () => void) {
  addFailed({
    label: `Your last changes to “${name}” aren't kept yet`,
    problem: `${problem} Keep Misty open, or they are lost.`,
    places: [place.id],
    again: { label: "Try again", act: again },
    loses: { title: "Discard your changes?", body: `Your last changes to “${name}” aren't written down anywhere. You can't get them back.` },
    forget,
  });
}

/** The changes that were already here when Misty started. Those of files that are open now aren't among them. */
let before: Promise<Unsaved[]> | undefined;

async function readUnsaved(clean: boolean) {
  const found: Unsaved[] = [];
  for (const note of unsavedFiles().filter((file) => file.name.endsWith(".json"))) {
    // iOS moves the app's folders when it is updated, so only the name can be trusted.
    const contents = new File(note.uri.replace(/\.json$/, ""));
    const unsaved = await note.text().then((text) => JSON.parse(text) as Unsaved).catch(() => undefined);
    if (unsaved && contents.exists) found.push({ ...unsaved, uri: contents.uri });
    // While a file is open, its note may only be half written.
    else if (clean) dropFile(note);
  }
  return found;
}

/** Lists the changes that were left when Misty was closed, each once its place is known. */
export async function findUnsaved(places: readonly FilePlace[], sourceOf: (place: FilePlace) => FileSource) {
  const found = await (before ??= readUnsaved(true));
  for (const place of places)
    for (let at = found.findIndex((item) => item.placeId === place.id); at >= 0; at = found.findIndex((item) => item.placeId === place.id)) {
      const unsaved = found.splice(at, 1)[0]!;
      // Signing out can have settled it since.
      if (new File(unsaved.uri).exists) offerUnsaved(place, sourceOf(place), unsaved, "Misty was closed before they were saved.", false);
    }
  // A folder that was taken out of Files gets another ID when it is added again, so nothing would ever ask for these.
  const misty = places.find((place) => place.kind === "misty");
  if (!misty || !pickedKnown()) return;
  const { accounts } = useStorage.getState();
  for (const unsaved of found.filter(({ placeId }) => !onComputer(placeId) && (accounts || !inStorage(placeId)))) {
    found.splice(found.indexOf(unsaved), 1);
    offerUnsaved(misty, sourceOf(misty), { ...unsaved, folder: misty.root }, "The folder it was in isn't in Files any more.", true);
  }
}

/** Every change on this phone that isn't in its place yet, for the places this is true for. */
export const unsavedOf = async (wanted: (placeId: string) => boolean) => (await readUnsaved(false)).filter(({ placeId }) => wanted(placeId));
