import { useEffect, useState } from "react";
import { create } from "zustand";
import { createDeviceSetting } from "@/shared/lib/deviceSetting";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceCustomEmoji, SpaceSticker } from "@misty/work/spaces/expressionApi";

interface ExpressionState {
  emojiBySpace: Record<string, SpaceCustomEmoji[]>;
  stickersBySpace: Record<string, SpaceSticker[]>;
  imageUrls: Record<string, string>;
  loadEmoji(spaceId: string, force?: boolean): Promise<void>;
  loadStickers(spaceId: string, force?: boolean): Promise<void>;
  setEmoji(spaceId: string, items: SpaceCustomEmoji[]): void;
  setStickers(spaceId: string, items: SpaceSticker[]): void;
  ensureEmojiUrl(spaceId: string, emojiId: string): void;
  ensureStickerUrl(spaceId: string, stickerId: string): void;
}

const loadingEmoji = new Set<string>();
const loadingStickers = new Set<string>();
const loadingImages = new Set<string>();

export const useSpaceExpressionStore = create<ExpressionState>((set, get) => ({
  emojiBySpace: {},
  stickersBySpace: {},
  imageUrls: {},
  async loadEmoji(spaceId, force = false) {
    if (!spaceId) return;
    if (!force && get().emojiBySpace[spaceId]) return;
    if (loadingEmoji.has(spaceId)) return;
    loadingEmoji.add(spaceId);
    try {
      const items = await spacesAPI.customEmoji(spaceId);
      set((state) => ({ emojiBySpace: { ...state.emojiBySpace, [spaceId]: items } }));
    } catch {
      // ignore offline
    } finally {
      loadingEmoji.delete(spaceId);
    }
  },
  async loadStickers(spaceId, force = false) {
    if (!spaceId) return;
    if (!force && get().stickersBySpace[spaceId]) return;
    if (loadingStickers.has(spaceId)) return;
    loadingStickers.add(spaceId);
    try {
      const items = await spacesAPI.stickers(spaceId);
      set((state) => ({ stickersBySpace: { ...state.stickersBySpace, [spaceId]: items } }));
    } catch {
      // ignore offline
    } finally {
      loadingStickers.delete(spaceId);
    }
  },
  setEmoji(spaceId, items) {
    set((state) => ({ emojiBySpace: { ...state.emojiBySpace, [spaceId]: items } }));
  },
  setStickers(spaceId, items) {
    set((state) => ({ stickersBySpace: { ...state.stickersBySpace, [spaceId]: items } }));
  },
  ensureEmojiUrl(spaceId, emojiId) {
    const key = `emoji:${spaceId}:${emojiId}`;
    if (get().imageUrls[key] || loadingImages.has(key)) return;
    loadingImages.add(key);
    void spacesAPI
      .customEmojiImage(spaceId, emojiId)
      .then((blob) => {
        const url = URL.createObjectURL(blob);
        set((state) => ({ imageUrls: { ...state.imageUrls, [key]: url } }));
      })
      .catch(() => undefined)
      .finally(() => {
        loadingImages.delete(key);
      });
  },
  ensureStickerUrl(spaceId, stickerId) {
    const key = `sticker:${spaceId}:${stickerId}`;
    if (get().imageUrls[key] || loadingImages.has(key)) return;
    loadingImages.add(key);
    void spacesAPI
      .stickerImage(spaceId, stickerId)
      .then((blob) => {
        const url = URL.createObjectURL(blob);
        set((state) => ({ imageUrls: { ...state.imageUrls, [key]: url } }));
      })
      .catch(() => undefined)
      .finally(() => {
        loadingImages.delete(key);
      });
  },
}));

const EMPTY_EMOJI: SpaceCustomEmoji[] = [];
const EMPTY_STICKERS: SpaceSticker[] = [];

export function useSpaceCustomEmoji(spaceId: string | undefined): SpaceCustomEmoji[] {
  const items = useSpaceExpressionStore((state) =>
    spaceId ? (state.emojiBySpace[spaceId] ?? EMPTY_EMOJI) : EMPTY_EMOJI,
  );
  useEffect(() => {
    if (spaceId) void useSpaceExpressionStore.getState().loadEmoji(spaceId);
  }, [spaceId]);
  return items;
}

export function useSpaceStickers(spaceId: string | undefined): SpaceSticker[] {
  const items = useSpaceExpressionStore((state) =>
    spaceId ? (state.stickersBySpace[spaceId] ?? EMPTY_STICKERS) : EMPTY_STICKERS,
  );
  useEffect(() => {
    if (spaceId) void useSpaceExpressionStore.getState().loadStickers(spaceId);
  }, [spaceId]);
  return items;
}

export function useCustomEmojiImageUrl(spaceId: string | undefined, emojiId: string | undefined) {
  const key = spaceId && emojiId ? `emoji:${spaceId}:${emojiId}` : "";
  const url = useSpaceExpressionStore((state) => (key ? state.imageUrls[key] : undefined));
  useEffect(() => {
    if (spaceId && emojiId) {
      useSpaceExpressionStore.getState().ensureEmojiUrl(spaceId, emojiId);
    }
  }, [spaceId, emojiId]);
  return url;
}

export function useStickerImageUrl(spaceId: string | undefined, stickerId: string | undefined) {
  const key = spaceId && stickerId ? `sticker:${spaceId}:${stickerId}` : "";
  const url = useSpaceExpressionStore((state) => (key ? state.imageUrls[key] : undefined));
  useEffect(() => {
    if (spaceId && stickerId) {
      useSpaceExpressionStore.getState().ensureStickerUrl(spaceId, stickerId);
    }
  }, [spaceId, stickerId]);
  return url;
}

export const useFavoriteEmojiSetting = createDeviceSetting<string[]>({
  scope: "spaces.chat.favorite-emoji",
  defaults: [],
  normalize: (stored) =>
    Array.isArray(stored)
      ? stored
          .filter((item): item is string => typeof item === "string" && item.length > 0)
          .slice(0, 64)
      : [],
});

let favoritesSynced = false;

export function useFavoriteEmoji() {
  const favorites = useFavoriteEmojiSetting((state) => state.value);
  const [syncing, setSyncing] = useState(false);

  useEffect(() => {
    if (favoritesSynced) return;
    favoritesSynced = true;
    void spacesAPI
      .emojiFavorites()
      .then((serverFavs) => {
        if (serverFavs.length > 0) useFavoriteEmojiSetting.getState().set(serverFavs);
      })
      .catch(() => {
        favoritesSynced = false;
      });
  }, []);

  const toggleFavorite = (emoji: string) => {
    const current = useFavoriteEmojiSetting.getState().value;
    const exists = current.includes(emoji);
    const next = exists
      ? current.filter((item) => item !== emoji)
      : [emoji, ...current].slice(0, 64);
    useFavoriteEmojiSetting.getState().set(next);
    setSyncing(true);
    void spacesAPI
      .setEmojiFavorites(next)
      .then((saved) => useFavoriteEmojiSetting.getState().set(saved))
      .catch(() => undefined)
      .finally(() => setSyncing(false));
  };

  return { favorites, syncing, toggleFavorite };
}
