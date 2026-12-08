import { afterEach, describe, expect, it, vi } from "vitest";
import type { SpaceChannelCategory, SpaceConversation } from "@/features/spaces/api/dto/entities";
import { channelLayout, channelsIn, moveTargets } from "./channel_layout";
import { conversationName, isPrivateChannel } from "./conversation_groups";

const conversation = (id: string, patch: Partial<SpaceConversation> = {}) =>
  ({
    id,
    kind: "text",
    title: id,
    category_id: null,
    created_at: "2026-01-01",
    updated_at: "2026-01-01",
    participants: [],
    ...patch,
  }) as SpaceConversation;
const category = (id: string, position: number, created_at = "2026-01-01") =>
  ({ id, name: id, position, created_at }) as SpaceChannelCategory;

afterEach(() => {
  localStorage.clear();
  vi.resetModules();
});

describe("the channel layout", () => {
  it("sorts channels into their categories and keeps the rest loose", () => {
    const layout = channelLayout(
      [
        conversation("b", { position: 1 }),
        conversation("a", { position: 1, created_at: "2025-01-01" }),
        conversation("c", { category_id: "cat" }),
        conversation("lost", { category_id: "gone" }),
        conversation("d", { position: 0 }),
      ],
      [category("later", 2), category("cat", 1), category("same", 1, "2026-02-01")],
    );
    expect(layout.loose.map((item) => item.id)).toEqual(["d", "lost", "a", "b"]);
    expect(layout.categories.map((group) => group.category.id)).toEqual(["cat", "same", "later"]);
    expect(channelsIn(layout, "cat").map((item) => item.id)).toEqual(["c"]);
    expect(channelsIn(layout, null)).toBe(layout.loose);
    expect(channelsIn(layout, "unknown")).toEqual([]);
  });

  it("names where an item moves up or down to", () => {
    const items = [{ id: "a" }, { id: "b" }, { id: "c" }];
    expect(moveTargets(items, "a")).toEqual({ up: undefined, down: "b" });
    expect(moveTargets(items, "b")).toEqual({ up: null, down: "c" });
    expect(moveTargets(items, "c")).toEqual({ up: "a", down: undefined });
    expect(moveTargets(items, "z")).toEqual({ up: undefined, down: undefined });
  });
});

describe("conversation groups", () => {
  it("names a channel by its title", () => {
    expect(conversationName(conversation("general"))).toBe("general");
    expect(conversationName(conversation("x", { title: "" }))).toBe("Conversation");
  });

  it("calls a channel private when everyone is denied reading it", () => {
    const hidden = conversation("h", {
      overwrites: [{ role_id: "everyone", allow: [], deny: ["messages.read"] }],
    });
    expect(isPrivateChannel(hidden, "everyone")).toBe(true);
    expect(isPrivateChannel(hidden, "")).toBe(false);
    expect(isPrivateChannel(conversation("open"), "everyone")).toBe(false);
  });
});

describe("sidebar choices kept on this device", () => {
  it("keeps only the known on/off choices", async () => {
    localStorage.setItem(
      "misty.device:spaces.chat.sidebar",
      JSON.stringify({ direct: true, hideMembers: true, other: true }),
    );
    const { useChatSidebarPreferences } = await import("./chat_sidebar_preferences");
    expect(useChatSidebarPreferences.getState().value).toEqual({ hideMembers: true });
  });

  it("ignores a stored list", async () => {
    localStorage.setItem("misty.device:spaces.chat.sidebar", JSON.stringify([true]));
    const { useChatSidebarPreferences } = await import("./chat_sidebar_preferences");
    expect(useChatSidebarPreferences.getState().value).toEqual({});
  });

  it("folds and unfolds a category, dropping anything that isn't an id", async () => {
    localStorage.setItem(
      "misty.device:sidebar-collapsed-categories",
      JSON.stringify(["a", 3, null]),
    );
    const { toggleCategory, useCollapsedCategories } = await import("./collapsed_categories");
    expect(useCollapsedCategories.getState().value).toEqual(["a"]);
    toggleCategory("b");
    expect(useCollapsedCategories.getState().value).toEqual(["a", "b"]);
    toggleCategory("a");
    expect(useCollapsedCategories.getState().value).toEqual(["b"]);
  });

  it("starts with nothing folded when the stored value isn't a list", async () => {
    localStorage.setItem("misty.device:sidebar-collapsed-categories", JSON.stringify({ a: 1 }));
    const { useCollapsedCategories } = await import("./collapsed_categories");
    expect(useCollapsedCategories.getState().value).toEqual([]);
  });
});
