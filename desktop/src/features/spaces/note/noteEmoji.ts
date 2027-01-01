import { useMemo } from "react";
import type { NoteHost } from "@features/spaces/note/noteEditor";
import { emojiCategories } from "@features/spaces/chat/emoji/emojiCategories";
import {
  emojiName,
  searchEmoji,
  useEmojiData,
  useFrequentEmoji,
  useSkinTone,
  withSkinTone,
} from "@features/spaces/chat/emoji/emojiData";

export function useNoteEmoji(): NoteHost["emoji"] {
  const all = useEmojiData();
  const tone = useSkinTone((state) => state.value);
  const frequent = useFrequentEmoji((state) => state.value);
  return useMemo(
    () => ({
      sections: all ? emojiCategories(all, tone) : [],
      search: (query) =>
        all
          ? searchEmoji(all, query, frequent)
              .slice(0, 120)
              .map((emoji) => ({ emoji: withSkinTone(emoji, tone), name: emojiName(emoji) }))
          : [],
    }),
    [all, tone, frequent],
  );
}
