import { useEffect } from "react";

const pages = new Map<string, number>();

/** Whether a page about this is open. After the app was away, only those are read again at once. */
export const isOnScreen = (key: string) => pages.has(key);
export const onScreen = (kind: string) => [...pages.keys()].flatMap((key) => (key.startsWith(`${kind}:`) ? [key.slice(kind.length + 1)] : []));

export function useOnScreen(kind: string, id: string | undefined) {
  useEffect(() => {
    if (!id) return;
    const key = `${kind}:${id}`;
    pages.set(key, (pages.get(key) ?? 0) + 1);
    return () => {
      const left = (pages.get(key) ?? 1) - 1;
      if (left) pages.set(key, left);
      else pages.delete(key);
    };
  }, [id, kind]);
}
