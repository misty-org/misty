import { useRegistry } from "@/native/registry";

export type ExploreSort = "popular" | "name" | "maker" | "size";

export const failureText = (reason: unknown, fallback: string) =>
  reason instanceof Error && reason.message
    ? reason.message
    : typeof reason === "string" && reason
      ? reason
      : fallback;

export function wordsMatch(query: string, ...texts: (string | undefined)[]) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const haystack = texts.join(" ").toLowerCase();
  return words.every((word) => haystack.includes(word));
}

export function matching<T>(
  items: readonly T[],
  query: string,
  texts: (item: T) => (string | null | undefined)[],
): T[] {
  if (!query.trim()) return [...items];
  return items.filter((item) => wordsMatch(query, ...texts(item).map((text) => text ?? "")));
}

export function sortedApps<T extends { name: string; maker: string; size?: number }>(
  items: readonly T[],
  sort: ExploreSort,
  direction: "asc" | "desc" = "asc",
): T[] {
  if (sort === "popular") return [...items];
  const byName = (a: T, b: T) => a.name.localeCompare(b.name);
  const compare =
    sort === "maker"
      ? (a: T, b: T) => a.maker.localeCompare(b.maker) || byName(a, b)
      : sort === "size"
        ? (a: T, b: T) => (a.size ?? 0) - (b.size ?? 0) || byName(a, b)
        : byName;
  const sorted = [...items].sort(compare);
  return direction === "desc" ? sorted.reverse() : sorted;
}

export const useCategories = () => useRegistry((state) => state.categories);
export const usePicks = () => useRegistry((state) => state.picks);
