import type { SpaceRequest } from "@misty/core/request";

export interface SpaceCustomEmoji {
  id: string;
  space_id: string;
  name: string;
  animated: boolean;
  mime_type: string;
  created_by_user_id?: string;
  created_at: string;
}

export interface SpaceSticker {
  id: string;
  space_id: string;
  name: string;
  tags?: string;
  animated: boolean;
  mime_type: string;
  created_by_user_id?: string;
  created_at: string;
}

/** Format a sticker message line so phones display a clean readable line. */
export function formatStickerMessage(sticker: Pick<SpaceSticker, "id" | "name">): string {
  return `[Sticker: ${sticker.name}] (stk:${sticker.id})`;
}

const STICKER_LINE_RE = /^\[Sticker:\s*(.+?)\]\s*\(stk:([a-zA-Z0-9_-]+)\)$/;

export function parseStickerMessage(text: string): { id: string; name: string } | null {
  const m = text.trim().match(STICKER_LINE_RE);
  if (!m) return null;
  return { name: m[1] ?? "Sticker", id: m[2] ?? "" };
}

export function createSpaceExpressionAPI(request: SpaceRequest<string | Blob>) {
  return {
    customEmoji: (spaceId: string) =>
      request<{ emoji: SpaceCustomEmoji[] }>(`/spaces/${encodeURIComponent(spaceId)}/emoji`).then(
        (res) => res.emoji ?? [],
      ),
    uploadCustomEmoji: (spaceId: string, name: string, file: Blob) => {
      const contentType = (file as { type?: string }).type || "image/png";
      return request<{ emoji: SpaceCustomEmoji }>(
        `/spaces/${encodeURIComponent(spaceId)}/emoji?name=${encodeURIComponent(name)}`,
        { method: "POST", body: file, headers: { "Content-Type": contentType } },
      ).then((res) => res.emoji);
    },
    deleteCustomEmoji: (spaceId: string, emojiId: string) =>
      request<void>(`/spaces/${encodeURIComponent(spaceId)}/emoji/${encodeURIComponent(emojiId)}`, {
        method: "DELETE",
      }),
    stickers: (spaceId: string) =>
      request<{ stickers: SpaceSticker[] }>(`/spaces/${encodeURIComponent(spaceId)}/stickers`).then(
        (res) => res.stickers ?? [],
      ),
    uploadSticker: (spaceId: string, name: string, tags: string, file: Blob) => {
      const qs = new URLSearchParams({ name });
      if (tags.trim()) qs.set("tags", tags.trim());
      const contentType = (file as { type?: string }).type || "image/png";
      return request<{ sticker: SpaceSticker }>(
        `/spaces/${encodeURIComponent(spaceId)}/stickers?${qs.toString()}`,
        { method: "POST", body: file, headers: { "Content-Type": contentType } },
      ).then((res) => res.sticker);
    },
    deleteSticker: (spaceId: string, stickerId: string) =>
      request<void>(
        `/spaces/${encodeURIComponent(spaceId)}/stickers/${encodeURIComponent(stickerId)}`,
        { method: "DELETE" },
      ),
    emojiFavorites: () =>
      request<{ favorites: string[] }>("/me/emoji-favorites").then((res) => res.favorites ?? []),
    setEmojiFavorites: (favorites: string[]) =>
      request<{ favorites: string[] }>("/me/emoji-favorites", {
        method: "PUT",
        body: JSON.stringify({ favorites }),
      }).then((res) => res.favorites ?? []),
  };
}
