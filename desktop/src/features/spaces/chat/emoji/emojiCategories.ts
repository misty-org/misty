import {
  Bike,
  Flag,
  Gamepad2,
  Heart,
  Leaf,
  Lightbulb,
  Smile,
  Utensils,
  type LucideIcon,
} from "lucide-react";
import type { EmojiSection } from "@misty-ui/desktop";
import {
  emojiCategoryLabels,
  emojiName,
  withSkinTone,
  type EmojiCategoryKey,
  type EmojiData,
} from "@misty/core/emoji/emojiCatalog";

const categoryIcons: Record<EmojiCategoryKey, LucideIcon> = {
  people: Smile,
  nature: Leaf,
  food: Utensils,
  activity: Gamepad2,
  travel: Bike,
  objects: Lightbulb,
  symbols: Heart,
  flags: Flag,
};

// Hundreds of message actions can share the same catalog. Only recents
// belong to an individual open picker.
const categories = new WeakMap<EmojiData, Map<number, EmojiSection[]>>();
export function emojiCategories(data: EmojiData, tone: number) {
  const catalog = categories.get(data) ?? new Map<number, EmojiSection[]>();
  const known = catalog.get(tone);
  if (known) return known;
  const sections = (Object.keys(emojiCategoryLabels) as EmojiCategoryKey[]).map((key) => ({
    id: key,
    title: emojiCategoryLabels[key],
    icon: categoryIcons[key],
    emojis: (data[key] ?? []).map((emoji) => ({
      emoji: withSkinTone(emoji, tone),
      name: emojiName(emoji),
    })),
  }));
  catalog.set(tone, sections);
  categories.set(data, catalog);
  return sections;
}
