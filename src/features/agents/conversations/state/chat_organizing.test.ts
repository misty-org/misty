import { beforeEach, describe, expect, it } from "vitest";
import {
  fileChats,
  forkChat,
  isChatUnread,
  setChatsArchived,
  setChatsPinned,
  setChatsUnread,
} from "./chat_organizing";
import { useMistyStore } from "./use_misty_store";
import type { GlobalAiConversation } from "./conversation_types";

const chat = (id: string, extra: Partial<GlobalAiConversation> = {}): GlobalAiConversation => ({
  id,
  title: `Chat ${id}`,
  createdAt: "2026-11-30T00:00:00Z",
  updatedAt: "2026-11-30T00:00:00Z",
  remote: false,
  messages: [],
  ...extra,
});

const get = (id: string) => useMistyStore.getState().conversations.find((item) => item.id === id)!;

beforeEach(() => {
  useMistyStore.setState({ conversations: [chat("a"), chat("b"), chat("c")] });
});

describe("organizing chats in the sidebar", () => {
  it("pins and unpins only the chats picked", () => {
    setChatsPinned(["a", "b"], true);
    expect(get("a").pinnedAt).toBeTruthy();
    expect(get("c").pinnedAt).toBeUndefined();
    setChatsPinned(["a"], false);
    expect(get("a").pinnedAt).toBeUndefined();
  });

  it("unpins a chat as it's archived, and brings it back", () => {
    setChatsPinned(["a"], true);
    setChatsArchived(["a"], true);
    expect(get("a")).toMatchObject({ pinnedAt: undefined, archivedAt: expect.any(String) });
    setChatsArchived(["a"], false);
    expect(get("a").archivedAt).toBeUndefined();
  });

  it("marks chats unread, and read again", () => {
    setChatsUnread(["b"], true);
    expect(isChatUnread(get("b"))).toBe(true);
    setChatsUnread(["b"], false);
    expect(get("b").markedUnread).toBeUndefined();
    expect(isChatUnread(get("b"))).toBe(false);
  });

  it("files chats into a section, and out again", () => {
    fileChats(["a", "c"], "work");
    expect([get("a").folderId, get("b").folderId, get("c").folderId]).toEqual([
      "work",
      undefined,
      "work",
    ]);
    fileChats(["a"], "");
    expect(get("a").folderId).toBeUndefined();
  });

  it("counts a chat unread once something new came after it was read", () => {
    expect(isChatUnread({ updatedAt: "2026-11-30T10:00:00Z" })).toBe(false);
    expect(
      isChatUnread({ updatedAt: "2026-11-30T10:00:00Z", lastReadAt: "2026-11-30T09:00:00Z" }),
    ).toBe(true);
    expect(
      isChatUnread({ updatedAt: "2026-11-30T08:00:00Z", lastReadAt: "2026-11-30T09:00:00Z" }),
    ).toBe(false);
  });
});

describe("forking a chat", () => {
  it("copies a chat's finished messages into a new chat at the top, read and unpinned", () => {
    useMistyStore.setState({
      conversations: [
        chat("a", {
          title: "Pricing",
          pinnedAt: "x",
          markedUnread: true,
          messages: [
            {
              id: "1",
              role: "user",
              mode: "ask",
              content: "hi",
              createdAt: "t",
              state: "completed",
            },
            {
              id: "2",
              role: "assistant",
              mode: "ask",
              content: "yo",
              createdAt: "t",
              state: "completed",
              activity: "Reading",
            },
            {
              id: "3",
              role: "assistant",
              mode: "ask",
              content: "",
              createdAt: "t",
              state: "streaming",
            },
          ],
        }),
      ],
    });
    const id = forkChat("a")!;
    const [first] = useMistyStore.getState().conversations;
    expect(first!.id).toBe(id);
    expect(first).toMatchObject({
      title: "Pricing (fork)",
      pinnedAt: undefined,
      markedUnread: undefined,
    });
    expect(first!.messages.map((message) => message.id)).toEqual(["1", "2"]);
    expect(first!.messages[1]).not.toHaveProperty("activity");
    expect(get("a").messages).toHaveLength(3);
  });

  it("forks nothing for a chat it doesn't know", () => {
    expect(forkChat("missing")).toBeNull();
  });
});
