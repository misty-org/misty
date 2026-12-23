import { useCallback, useEffect, useState } from "react";
import { computerFiles, disk, fileUrl } from "@/features/files";
import { messageOf } from "./format";
import type { FileItem } from "./model";
import { watchTransfers } from "./transfers";
import { newOpId } from "./use_operations";

export type Fetched =
  | { status: "idle" }
  | { status: "fetching"; opId: string }
  | { status: "failed"; message: string; retry(): void }
  | { status: "ready"; url: string };

/** Copies a file of another computer here while it is looked at, and removes the copy after. */
export function useFetchedFile(item: FileItem, wanted: boolean): Fetched {
  const [fetched, setFetched] = useState<Fetched>({ status: "idle" });
  const [attempt, setAttempt] = useState(0);
  const retry = useCallback(() => setAttempt((count) => count + 1), []);
  const source = item.source;
  const device = source.kind === "computer" ? source.device : undefined;
  const path = source.kind === "computer" ? source.entry.path : "";
  const { modifiedMs } = item;
  useEffect(() => {
    if (!wanted || !device) return setFetched({ status: "idle" });
    const opId = newOpId();
    let live = true;
    let copy: string | null = null;
    const remove = (at: string) => void computerFiles.fetchDone(at).catch(() => undefined);
    watchTransfers();
    setFetched({ status: "fetching", opId });
    void computerFiles.fetch(device, path, opId).then(
      (got) => {
        if (!live) return remove(got.path);
        copy = got.path;
        setFetched({ status: "ready", url: fileUrl(got.path, modifiedMs) });
      },
      (cause) =>
        live &&
        setFetched({
          status: "failed",
          message: messageOf(cause, "The file couldn't be fetched."),
          retry,
        }),
    );
    return () => {
      live = false;
      if (copy) remove(copy);
      else void disk.cancel(opId).catch(() => undefined);
    };
  }, [wanted, device, path, modifiedMs, attempt, retry]);
  return fetched;
}
