import type { EmojiData } from "./emojiCatalog";

let data: Promise<EmojiData> | null = null;

export function loadEmojiData(): Promise<EmojiData> {
  data ??= import("./emojis.json")
    .then((module) => (module.default as { categories: EmojiData }).categories)
    .catch((error: unknown) => {
      data = null;
      throw error;
    });
  return data;
}
