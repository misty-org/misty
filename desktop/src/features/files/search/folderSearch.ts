import { disk, type FileEntry, type SearchNarrow } from "@features/files/access";
import { invoke } from "@api/native/invoke";

/** What a search of one folder found, and the limit that ended it early. */
export interface FolderFound {
  entries: FileEntry[];
  stopped: "time" | "items" | "found" | null;
}

export const endedEarly: Record<NonNullable<FolderFound["stopped"]>, string> = {
  time: "This folder is big, so Misty stopped looking after a while. Open a folder inside it to find more.",
  items:
    "This folder is big, so Misty looked through only part of it. Open a folder inside it to find more.",
  found: "Only the best matches are shown. Type more to narrow them down.",
};

/**
 * Looks for names in a folder and under it, where this computer's index doesn't reach. It finds
 * null when the index already covers the folder. `leave` stops it at once.
 */
export function searchFolder(
  query: string,
  path: string,
  narrow?: SearchNarrow,
): { found: Promise<FolderFound | null>; leave(): void } {
  const opId = `search-${crypto.randomUUID()}`;
  let running = true;
  const found = invoke<FolderFound | null | undefined>("files_op", {
    name: "files.search_folder",
    input: { path, query, narrow: narrow ?? null },
    opId,
  })
    .then((answer) => answer ?? null)
    .finally(() => (running = false));
  return {
    found,
    leave: () => {
      if (running) void disk.cancel(opId).catch(() => undefined);
    },
  };
}
