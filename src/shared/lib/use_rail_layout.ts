import { useMemo } from "react";
import { createUiMemory, type BarLayout } from "@misty/ui";

const memory = createUiMemory<BarLayout>({
  scope: "rail-layouts",
  normalize: (stored) => {
    if (!stored || typeof stored !== "object") return undefined;
    const { order, hidden } = stored as Partial<BarLayout>;
    const text = (list: unknown) =>
      Array.isArray(list) ? list.filter((id): id is string => typeof id === "string") : [];
    return { order: text(order), hidden: text(hidden) };
  },
});

/**
 * The arrangement of a rail of pages the person can reorder, kept on this device under `key`.
 * `ids` is the rail's pages in their default order (a constant, so the result stays stable); a page
 * added later lands at the end, and one that no longer exists is dropped.
 */
export function useRailLayout(key: string, ids: readonly string[]) {
  const stored = memory.useEntry(key);
  const layout = useMemo<BarLayout>(() => {
    const order = (stored?.order ?? []).filter((id) => ids.includes(id));
    return {
      order: [...order, ...ids.filter((id) => !order.includes(id))],
      hidden: (stored?.hidden ?? []).filter((id) => ids.includes(id)),
    };
  }, [stored, ids]);
  return {
    layout,
    save: (next: BarLayout) => memory.set(key, () => next),
    reset: () => memory.set(key, undefined),
  };
}
