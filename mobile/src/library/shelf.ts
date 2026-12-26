import type { LibraryFile } from "@/model/library_types";

/** Where something stands in its list, as everyone has it. */
const placeOf = (file: LibraryFile) => file.position ?? (file.createdAt ?? 0) / 1000;
const inOrder = (a: LibraryFile, b: LibraryFile) => placeOf(a) - placeOf(b) || a.id.localeCompare(b.id);

export type Shelf = {
  notebooks: LibraryFile[];
  /** Pages and files in no notebook. */
  loose: LibraryFile[];
  /** The notebook it shows under. A page in a notebook this person can't open is loose for them. */
  bookOf: (file: LibraryFile) => LibraryFile | undefined;
  pagesIn: (id: string) => LibraryFile[];
};

/** One Space's Library as this person sees it. */
export function shelfOf(files: LibraryFile[]): Shelf {
  const books = new Map(files.flatMap((file) => (file.notebook ? [[file.id, file] as const] : [])));
  const bookOf = (file: LibraryFile) => (file.notebookId ? books.get(file.notebookId) : undefined);
  const sorted = [...files].sort(inOrder);
  const pages = sorted.filter((file) => !file.notebook);
  return {
    notebooks: sorted.filter((file) => file.notebook),
    loose: pages.filter((file) => !bookOf(file)),
    bookOf,
    pagesIn: (id) => pages.filter((file) => bookOf(file)?.id === id),
  };
}
