import { askAccess, type AccessQuestion } from "@misty/work/files/library_access";
import type { LibraryFile, LibraryPlace } from "@/model/library_types";
import { titleOf } from "./kinds";
import type { Shelf } from "./shelf";

/** What a change does to who can see something, and the question it needs first, if any. */
export function changeOf({ file, change, shelf, mine, space }: { file: LibraryFile; change: { notebook?: LibraryFile | null; shared?: boolean }; shelf: Shelf; mine: string | undefined; space: string }): {
  place: LibraryPlace;
  question?: AccessQuestion;
  /** Why it can't be done. */
  refused?: string;
} {
  const from = shelf.bookOf(file);
  const to = change.notebook === undefined ? from : (change.notebook ?? undefined);
  const isMine = file.createdBy === mine;
  const shared = change.shared ?? file.shared === true;
  const opens = shared && (!to || to.open === true);
  const place: LibraryPlace = {
    ...(change.notebook === undefined ? {} : { notebookId: to?.id ?? "" }),
    // Said outright, so the server never has to guess whether a move may open it.
    ...(isMine ? { shared } : {}),
  };
  if (opens === (file.open === true)) return { place };
  if (!isMine) return { place, refused: `Only the person who made ${titleOf(file.name)} can ${opens ? "share it" : "make it private"}.` };
  const inside = file.notebook ? shelf.pagesIn(file.id) : [];
  return {
    place,
    question: askAccess({
      title: titleOf(file.name),
      notebook: file.notebook === true,
      opens,
      to: change.notebook === undefined ? undefined : to ? titleOf(to.name) : from ? null : undefined,
      kept: inside.filter((page) => !page.shared && page.createdBy === mine).length,
      theirs: inside.filter((page) => page.createdBy !== mine).length,
      space,
    }),
  };
}
