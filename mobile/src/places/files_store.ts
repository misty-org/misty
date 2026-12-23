import { Directory, File } from "expo-file-system";
import { create } from "zustand";
import type { FilesSort } from "./file_words";
import { privateFolder } from "./phone/private_data";
import type { FilePlace } from "./source";

/** How one place is shown, as far as the person chose it. */
type View = {
  layout?: "list" | "grid";
  sort?: FilesSort;
  /** What a computer keeps out of sight is listed too. */
  hidden?: boolean;
};

type Store = {
  /** By the place's ID, and kept between starts. */
  views: Record<string, View>;
  /** Counts what was changed from this phone in each place, so its open pages read their folder again. */
  changes: Record<string, number>;
  setView: (placeId: string, view: View) => void;
  /** Forgets the choices for the places this is true for. */
  forgetViews: (gone: (placeId: string) => boolean) => void;
  changed: (placeId: string) => void;
};

const kept = () => new File(new Directory(privateFolder, "files"), "views.json");

function readViews(): Record<string, View> {
  const views: Record<string, View> = {};
  try {
    const file = kept();
    const found: unknown = file.exists ? JSON.parse(file.textSync()) : undefined;
    for (const [id, view] of Object.entries(found ?? {}) as [string, View | null][])
      views[id] = {
        ...(view?.layout === "list" || view?.layout === "grid" ? { layout: view.layout } : {}),
        ...(view?.sort === "name" || view?.sort === "changed" || view?.sort === "size" ? { sort: view.sort } : {}),
        ...(view?.hidden === true ? { hidden: true } : {}),
      };
  } catch {
    // Only how lists look is lost, so they start as they would on a new phone.
  }
  return views;
}

function keepViews(views: Record<string, View>) {
  try {
    const file = kept();
    if (!file.parentDirectory.exists) file.parentDirectory.create({ intermediates: true });
    file.writeSync(JSON.stringify(views));
  } catch {
    // It still holds until Misty is closed.
  }
}

/** How Files is shown. */
export const useFiles = create<Store>((set, get) => ({
  views: readViews(),
  changes: {},
  setView: (placeId, view) => {
    set(({ views }) => ({ views: { ...views, [placeId]: { ...views[placeId], ...view } } }));
    keepViews(get().views);
  },
  forgetViews: (gone) => {
    set(({ views }) => ({ views: Object.fromEntries(Object.entries(views).filter(([id]) => !gone(id))) }));
    keepViews(get().views);
  },
  changed: (placeId) => set((now) => ({ changes: { ...now.changes, [placeId]: (now.changes[placeId] ?? 0) + 1 } })),
}));

/** How a place is shown now. Photos start as pictures with the newest first, and every other place as a list by name. */
export function useView(place: FilePlace): Required<View> {
  const view = useFiles((state) => state.views[place.id]);
  const photos = place.kind === "photos";
  // Photos doesn't say how large its files are, so they can't be sorted by it.
  const sort = (photos && view?.sort === "size" ? undefined : view?.sort) ?? (photos ? "changed" : "name");
  return { layout: view?.layout ?? (photos ? "grid" : "list"), sort, hidden: view?.hidden ?? false };
}
