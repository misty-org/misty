import { File } from "expo-file-system";
import { addFailed } from "./copies";
import { useFiles } from "./files_store";
import { dropFile, unsavedFiles } from "./phone_cache";
import { FilesProblem, type FilePlace, type FileSource, type PhoneFile } from "./source";

/** A change that isn't in its place yet, with what it takes to put it there. */
export type Unsaved = { placeId: string; file: PhoneFile; folder: string; uri: string };

const noteOf = (uri: string) => new File(`${uri}.json`);

/** Writes a change down beside its contents, so it is found again if Misty is closed first. */
export async function noteUnsaved(unsaved: Unsaved) {
  await noteOf(unsaved.uri).write(JSON.stringify(unsaved));
}

export function forgetUnsaved(uri: string) {
  dropFile(noteOf(uri));
  dropFile(new File(uri));
}

/** "Notes (my changes).md" */
export const mineName = (name: string) => {
  const [, stem = name, extension = ""] = /^(.+?)(\.[^.]+)?$/.exec(name) ?? [];
  return `${stem} (my changes)${extension}`;
};

/** Puts a change beside the file it was made to, which changed meanwhile. */
export async function keepBoth(source: FileSource, { file, folder, uri }: Unsaved): Promise<PhoneFile> {
  if (!source.add) throw new FilesProblem("no_adding", "A copy can't be kept there.");
  return source.add(uri, mineName(file.name), folder);
}

/** Lists a change that couldn't be saved before its file was closed. */
export function offerUnsaved(place: FilePlace, source: FileSource, unsaved: Unsaved, problem: string, both: boolean) {
  const { file, uri } = unsaved;
  const act = async () => {
    try {
      if (both) await keepBoth(source, unsaved);
      else await source.save?.(file, uri);
      forgetUnsaved(uri);
      useFiles.getState().changed(place.id);
    } catch (error) {
      const changed = error instanceof FilesProblem && error.code === "changed";
      offerUnsaved(place, source, unsaved, error instanceof Error ? error.message : problem, both || changed);
    }
  };
  addFailed({
    label: `Your changes to “${file.name}” aren't saved`,
    problem,
    places: [place.id],
    again: { label: both ? "Keep both" : "Try again", act: () => void act() },
    loses: { title: "Discard your changes?", body: `Your changes to “${file.name}” are only on this phone. You can't get them back.` },
    forget: () => forgetUnsaved(uri),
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
}

/** Every change on this phone that isn't in its place yet, for the places this is true for. */
export const unsavedOf = async (wanted: (placeId: string) => boolean) => (await readUnsaved(false)).filter(({ placeId }) => wanted(placeId));
