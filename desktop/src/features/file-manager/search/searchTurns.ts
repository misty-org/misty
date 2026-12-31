import { disk, type FileEntry, type SearchNarrow } from "@/features/file-access";

const lines = new Map<string, (() => void)[]>();

/**
 * Searches this computer's index once no other pane is searching the same folder: there, a newer
 * search ends the one before it, whichever pane asked. `leave` gives the turn up.
 */
export function searchInTurn(
  needle: string,
  scope: string | null,
  limit: number,
  narrow?: SearchNarrow,
): { found: Promise<FileEntry[]>; leave(): void } {
  const key = `${limit} ${scope ?? ""}`;
  const line = lines.get(key) ?? [];
  lines.set(key, line);
  let start = () => {};
  const leave = () => {
    const at = line.indexOf(start);
    if (at < 0) return;
    line.splice(at, 1);
    if (!line.length) lines.delete(key);
    else if (at === 0) line[0]();
  };
  const found = new Promise<FileEntry[]>((resolve, reject) => {
    start = () =>
      void disk.search(needle, scope, limit, narrow).then(resolve, reject).finally(leave);
  });
  line.push(start);
  if (line.length === 1) start();
  return { found, leave };
}
