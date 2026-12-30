import type { Source } from "@/features/file-access";
import { countText } from "./format";
import type { FileItem, FilesPlace } from "./model";
import { serviceNamed, type StorageService } from "./settings/storage_services";
import { usePlacesStore } from "./sidebar/use_files_places";

/** What removing some items does, in words that hold for where each of them is. */
export interface TrashWords {
  label: string;
  /** Goes on from "couldn't". */
  verb: string;
  forGood: boolean;
  counted(count: number): string;
  named(name: string): string;
}

const intoTrash = (trash: string, the = `the ${trash}`): TrashWords => ({
  label: `Move to ${trash}`,
  verb: `be moved to ${the}`,
  forGood: false,
  counted: (count) => `Move ${countText(count)} to ${trash}`,
  named: (name) => `Move ${name} to ${the}`,
});

const forGood: TrashWords = {
  label: "Delete",
  verb: "be deleted",
  forGood: true,
  counted: (count) => `Delete ${countText(count)}`,
  named: (name) => `Delete ${name}`,
};

/** Where one item ends up: this computer's Trash, its service's own, or nowhere. */
function trashOf(source: Source | "disk" | undefined): string | undefined {
  if (!source) return undefined;
  if (source === "disk" || source.origin.type === "local") return "Trash";
  const { title, keepsTrash } = serviceNamed(source.origin.service as StorageService);
  return keepsTrash ? `${title} trash` : undefined;
}

export function trashWords(from: (Source | "disk" | undefined)[]): TrashWords {
  const trashes = new Set(from.map(trashOf));
  if (trashes.has(undefined)) return forGood;
  const [only = "Trash", ...others] = [...trashes] as string[];
  return others.length ? intoTrash("trash") : intoTrash(only);
}

const wordsFor = (items: FileItem[], sources: Source[]) =>
  trashWords(
    items.map(({ source }) =>
      source.kind === "source" ? sources.find((each) => each.id === source.source) : "disk",
    ),
  );

export const itemTrashWords = (items: FileItem[]) =>
  wordsFor(items, usePlacesStore.getState().sourcePlaces?.sources ?? []);

/** With nothing picked, what holds for the open place. */
export function useItemTrashWords(items: FileItem[], place?: FilesPlace) {
  const sources = usePlacesStore((state) => state.sourcePlaces)?.sources ?? [];
  if (!items.length && place?.kind === "source")
    return trashWords([sources.find((each) => each.id === place.source)]);
  return wordsFor(items, sources);
}
