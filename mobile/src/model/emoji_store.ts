import { withFrequent } from "@misty/work/emoji/emoji_catalog";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "./kept";

type EmojiUse = {
  /** The emoji used lately, the newest first. */
  lately: string[];
  /** 0 is no skin tone, 5 the darkest. */
  tone: number;
  note: (emoji: string) => void;
  setTone: (tone: number) => void;
};

export const useEmojiUse = create<EmojiUse>()(
  persist(
    (set) => ({
      lately: [],
      tone: 0,
      note: (emoji) => set(({ lately }) => ({ lately: withFrequent(lately, emoji) })),
      setTone: (tone) => set({ tone }),
    }),
    { name: "emoji-use", storage: keptOnPhone<Pick<EmojiUse, "lately" | "tone">>(), partialize: ({ lately, tone }) => ({ lately, tone }) },
  ),
);
