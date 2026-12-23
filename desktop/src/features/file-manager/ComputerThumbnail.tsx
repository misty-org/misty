import { useEffect, useState, type ReactNode } from "react";
import { computerFiles } from "@/features/files";
import type { FileItem } from "./model";

const AT_ONCE = 4;
const KEPT = 300;

/** Null is a file the other computer has no picture for. */
const kept = new Map<string, string | null>();
let asking = 0;
let waiting: (() => void)[] = [];

function next() {
  while (asking < AT_ONCE) {
    const start = waiting.shift();
    if (!start) return;
    asking += 1;
    start();
  }
}

function keep(key: string, url: string | null) {
  kept.set(key, url);
  for (const old of kept.keys()) {
    if (kept.size <= KEPT) break;
    kept.delete(old);
  }
}

/** Asks for the picture when its turn comes. What it returns gives that turn up. */
function ask(item: FileItem, key: string, size: number, done: (url: string | null) => void) {
  const { source } = item;
  if (source.kind !== "computer") return () => undefined;
  const start = () =>
    void computerFiles
      .thumbnail(source.device, source.entry.path, size)
      .then(
        (made) => {
          const url = made ? `data:${made.mime};base64,${made.data}` : null;
          keep(key, url);
          done(url);
        },
        () => done(null),
      )
      .finally(() => {
        asking -= 1;
        next();
      });
  waiting.push(start);
  next();
  return () => {
    waiting = waiting.filter((each) => each !== start);
  };
}

/** A picture made by the computer that has the file, or `fallback` while there is none. */
export function ComputerThumbnail({
  item,
  size,
  fallback,
  className,
}: {
  item: FileItem;
  size: number;
  fallback: ReactNode;
  /** Layout only. */
  className?: string;
}) {
  const key = `${item.id}:${item.modifiedMs}:${size}`;
  const [shown, setShown] = useState<{ key: string; url: string | null } | null>(null);
  useEffect(() => {
    if (kept.has(key)) return;
    let live = true;
    const stop = ask(item, key, size, (url) => live && setShown({ key, url }));
    return () => {
      live = false;
      stop();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  const url = kept.get(key) ?? (shown?.key === key ? shown.url : null);
  return url ? <img alt="" src={url} decoding="async" className={className} /> : fallback;
}
