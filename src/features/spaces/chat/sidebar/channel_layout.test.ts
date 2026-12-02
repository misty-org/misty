import { afterEach, describe, expect, it, vi } from "vitest";
import type { SpaceChannelCategory, SpaceConversation } from "@/features/spaces/api/dto/entities";
import { channelLayout, channelsIn, moveTargets } from "./channel_layout";
import {
  conversationName,
  groupConversations,
  isGroupDirectMessage,
  isPrivateChannel,
} from "./conversation_groups";

const conversation = (id: string, patch: Partial<SpaceConversation> = {}) =>
  ({
    id,
    kind: "channel",
    title: id,
    category_id: null,
    created_at: "2026-01-01",
    updated_at: "2026-01-01",
    participants: [],
    ...patch,
  }) as SpaceConversation;
const category = (id: string, position: number, created_at = "2026-01-01") =>
  ({ id, name: id, position, created_at }) as SpaceChannelCategory;
const person = (user_id: string, name?: string) => ({ kind: "person", user_id, name }) as never;

afterEach(() => {
  localStorage.clear();
  vi.resetModules();
});

describe("the channel layout", () => {
  it("sorts channels into their categories and keeps the rest loose, leaving DMs out", () => {
    const layout = channelLayout(
      [
        conversation("b", { position: 1 }),
        conversation("a", { position: 1, created_at: "2025-01-01" }),
        conversation("c", { category_id: "cat" }),
        conversation("lost", { category_id: "gone" }),
        conversation("dm", { kind: "dm" }),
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
  it("lists channels oldest first and direct messages newest first", () => {
    const groups = groupConversations([
      conversation("new", { created_at: "2026-03-01" }),
      conversation("old", { created_at: "2025-03-01" }),
      conversation("dm1", { kind: "dm", updated_at: "2026-01-01" }),
      conversation("dm2", { kind: "dm", updated_at: "2026-05-01" }),
    ]);
    expect(groups[0].conversations.map((item) => item.id)).toEqual(["old", "new"]);
    expect(groups[1].conversations.map((item) => item.id)).toEqual(["dm2", "dm1"]);
  });

  it("tells a group direct message from a one-to-one", () => {
    const pair = conversation("p", { kind: "dm", participants: [person("me"), person("ana")] });
    const group = conversation("g", {
      kind: "dm",
      participants: [person("me"), person("ana"), person("bo")],
    });
    expect(isGroupDirectMessage(pair, "me")).toBe(false);
    expect(isGroupDirectMessage(group, "me")).toBe(true);
    expect(isGroupDirectMessage(conversation("c"), "me")).toBe(false);
  });

  it("names a direct message after the others in it, else its title", () => {
    const dm = conversation("d", {
      kind: "dm",
      title: "",
      participants: [
        person("me", "Me"),
        person("ana", "Ana"),
        person("bo"),
        { kind: "agent", agent_id: "ag", name: "Scout" } as never,
      ],
    });
    expect(conversationName(dm, "me")).toBe("Ana, Scout");
    expect(conversationName(conversation("x", { kind: "dm", title: "" }), "me")).toBe(
      "Conversation",
    );
    expect(conversationName(conversation("general"))).toBe("general");
  });

  it("calls a channel private when everyone is denied reading it", () => {
    const hidden = conversation("h", {
      overwrites: [{ role_id: "everyone", allow: [], deny: ["messages.read"] }],
    });
    expect(isPrivateChannel(hidden, "everyone")).toBe(true);
    expect(isPrivateChannel(hidden, "")).toBe(false);
    expect(isPrivateChannel(conversation("open"), "everyone")).toBe(false);
    expect(isPrivateChannel({ ...hidden, kind: "dm" }, "everyone")).toBe(false);
  });
});

describe("sidebar choices kept on this device", () => {
  it("keeps only the known on/off choices", async () => {
    localStorage.setItem(
      "misty.device:spaces.chat.sidebar",
      JSON.stringify({ direct: true, hideMembers: "yes", other: true }),
    );
    const { useChatSidebarPreferences } = await import("./chat_sidebar_preferences");
    expect(useChatSidebarPreferences.getState().value).toEqual({ direct: true });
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
