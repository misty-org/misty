import { create } from "zustand";
import { startPutBack } from "./copies";
import { addDone, addFailed } from "./copy_list";
import { titleFor } from "./file_words";
import { useFiles } from "./files_store";
import { dropKept } from "./kept_items";
import { wasStopped, type OpenPlace, type PhoneFile, type PutBack } from "./source";

/** What was moved to a computer's Trash from this phone, the last first. Only these can be put back from here. */
type Trashed = { placeId: string; what: string; back: PutBack };
const useTrashed = create<{ items: Trashed[] }>(() => ({ items: [] }));
const most = 20;

function putBack(item: Trashed) {
  useTrashed.setState(({ items }) => ({ items: items.filter((other) => other !== item) }));
  startPutBack(item.placeId, item.what, item.back);
}

/** The last thing moved to this place's Trash, and a way to put it back. */
export function usePutBack(placeId: string) {
  const last = useTrashed(({ items }) => items.find((item) => item.placeId === placeId));
  return last && { what: last.what, act: () => putBack(last) };
}

export const forgetTrashed = (gone: (placeId: string) => boolean) =>
  useTrashed.setState(({ items }) => ({ items: items.filter((item) => !gone(item.placeId)) }));

/** Removes files, and says whether they are gone. A no to iOS's own question is an answer, not a problem. */
export async function removeFiles({ place, source }: OpenPlace, files: readonly PhoneFile[]): Promise<boolean> {
  try {
    const back = (await source.remove?.([...files])) || undefined;
    if (!back) {
      // What waits in a trash can come back, and then its star and tags are still there.
      if (source.removes === "forever") dropKept(place.id, files.map(({ path }) => path));
      return true;
    }
    const { stayed } = back;
    const went = files.filter((file) => !stayed?.files.includes(file));
    const item = { placeId: place.id, what: titleFor(went), back };
    useTrashed.setState(({ items }) => ({ items: [item, ...items].slice(0, most) }));
    addDone({ label: `Moved ${item.what} to the Trash`, places: [place.id], again: { label: "Put back", act: () => putBack(item) } });
    if (stayed) throw stayed.problem;
    return true;
  } catch (error) {
    if (wasStopped(error)) return false;
    throw error;
  } finally {
    useFiles.getState().changed(place.id);
  }
}

/** Removes files where iOS asks about it itself. With no sheet to say a problem in, it goes on the list of copies. */
export async function removeAsked(at: OpenPlace, files: readonly PhoneFile[], onRemoved?: () => void): Promise<void> {
  try {
    if (await removeFiles(at, files)) onRemoved?.();
  } catch (error) {
    addFailed({
      label: `Couldn't delete ${titleFor(files)}`,
      problem: error instanceof Error ? error.message : "Something went wrong. Try again.",
      places: [at.place.id],
      again: { label: "Try again", act: () => void removeAsked(at, files, onRemoved) },
    });
  }
}
