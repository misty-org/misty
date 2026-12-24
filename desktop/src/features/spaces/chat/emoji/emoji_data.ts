import { useEffect, useState } from "react";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { frequentOf, withFrequent, type EmojiData } from "@misty/work/emoji/emoji_catalog";
import { loadEmojiData } from "@misty/work/emoji/load_emoji";

export * from "@misty/work/emoji/emoji_catalog";
export { loadEmojiData };

export function useEmojiData(): EmojiData | null {
  const [loaded, setLoaded] = useState<EmojiData | null>(null);
  useEffect(() => {
    let live = true;
    loadEmojiData()
      .then((found) => live && setLoaded(found))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, []);
  return loaded;
}

export const useFrequentEmoji = createDeviceSetting<string[]>({
  scope: "spaces.chat.recent-emoji",
  defaults: [],
  normalize: frequentOf,
});

export function rememberEmoji(emoji: string) {
  useFrequentEmoji.getState().set((current) => withFrequent(current, emoji));
}

export const useSkinTone = createDeviceSetting<number>({
  scope: "spaces.chat.skin-tone",
  defaults: 0,
  normalize: (stored) =>
    typeof stored === "number" && stored >= 0 && stored <= 5 ? Math.floor(stored) : 0,
});
