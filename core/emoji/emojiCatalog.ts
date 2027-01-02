// Every emoji by category, with its names, and how one is found by them. Both apps share it.

export interface ChatEmoji {
  names: string[];
  surrogates: string;
  keywords?: string[];
  skins?: { names: string[]; surrogates: string }[];
}

export type EmojiCategoryKey =
  | "people"
  | "nature"
  | "food"
  | "activity"
  | "travel"
  | "objects"
  | "symbols"
  | "flags";

export const emojiCategoryLabels: Record<EmojiCategoryKey, string> = {
  people: "People",
  nature: "Nature",
  food: "Food & drink",
  activity: "Activities",
  travel: "Travel & places",
  objects: "Objects",
  symbols: "Symbols",
  flags: "Flags",
};

export type EmojiData = Record<EmojiCategoryKey, ChatEmoji[]>;

const FREQUENT_LIMIT = 36;

/** The emoji used lately, the newest first. */
export const withFrequent = (current: readonly string[], emoji: string): string[] =>
  [emoji, ...current.filter((item) => item !== emoji)].slice(0, FREQUENT_LIMIT);

export const frequentOf = (stored: unknown): string[] =>
  Array.isArray(stored)
    ? stored.filter((item): item is string => typeof item === "string").slice(0, FREQUENT_LIMIT)
    : [];

/** What it is called, for screen readers. */
export const emojiName = (emoji: ChatEmoji) => emoji.names[0]?.replace(/_/g, " ") ?? "";

export const skinToneModifiers = ["", "🏻", "🏼", "🏽", "🏾", "🏿"];
export const skinToneLabels = [
  "Default skin tone",
  "Light skin tone",
  "Medium-light skin tone",
  "Medium skin tone",
  "Medium-dark skin tone",
  "Dark skin tone",
];

export function withSkinTone(emoji: ChatEmoji, tone: number): string {
  return (tone > 0 && emoji.skins?.[tone - 1]?.surrogates) || emoji.surrogates;
}

function matchRank(emoji: ChatEmoji, query: string): number | undefined {
  const ranks: (number | undefined)[] = emoji.names.map((name) =>
    name === query
      ? 0
      : name.startsWith(query)
        ? 1
        : name.split("_").some((word) => word.startsWith(query))
          ? 2
          : name.includes(query)
            ? 3
            : undefined,
  );
  const best = Math.min(...ranks.filter((rank): rank is number => rank !== undefined));
  if (Number.isFinite(best)) return best;
  return emoji.keywords?.some((keyword) => keyword.startsWith(query.replace(/_/g, " ")))
    ? 4
    : undefined;
}

export function searchEmoji(all: EmojiData, query: string, frequent: string[]): ChatEmoji[] {
  const wanted = query.trim().toLowerCase().replace(/:/g, "").replace(/\s+/g, "_");
  if (!wanted) return [];
  const recency = (emoji: ChatEmoji) => {
    const index = frequent.indexOf(emoji.surrogates);
    return index < 0 ? frequent.length : index;
  };
  return Object.values(all)
    .flat()
    .flatMap((emoji, position) => {
      const rank = matchRank(emoji, wanted);
      return rank === undefined ? [] : [{ emoji, rank, position }];
    })
    .sort(
      (left, right) =>
        left.rank - right.rank ||
        recency(left.emoji) - recency(right.emoji) ||
        left.position - right.position,
    )
    .map((match) => match.emoji);
}

export function findEmoji(all: EmojiData | null, surrogates: string): ChatEmoji | undefined {
  if (!all) return undefined;
  for (const list of Object.values(all))
    for (const emoji of list)
      if (
        emoji.surrogates === surrogates ||
        emoji.skins?.some((skin) => skin.surrogates === surrogates)
      )
        return emoji;
  return undefined;
}
