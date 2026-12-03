import { beforeEach, describe, expect, it, vi } from "vitest";
import type { GlobalAiConversation, GlobalAiMessage } from "./conversation_types";

const native = vi.hoisted(() => ({
  calls: [] as Array<[string, Record<string, unknown>]>,
  replies: {} as Record<string, unknown>,
  desktop: true,
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    native.calls.push([command, args]);
    const reply = native.replies[command];
    return typeof reply === "function" ? (reply as (a: unknown) => unknown)(args) : reply;
  }),
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => native.desktop }));

import { keepUnchangedChats, localChats, markStoredChats } from "./local_chats";

function message(id: string, content = id, extra: Partial<GlobalAiMessage> = {}): GlobalAiMessage {
  return {
    id,
    role: "user",
    mode: "ask",
    content,
    createdAt: "2026-11-30T00:00:00.000Z",
    state: "completed",
    ...extra,
  };
}

function chat(id: string, messages: GlobalAiMessage[], extra: Partial<GlobalAiConversation> = {}) {
  return {
    id,
    title: "Chat",
    createdAt: "2026-11-30T00:00:00.000Z",
    updatedAt: "2026-11-30T00:00:00.000Z",
    remote: false,
    messages,
    ...extra,
  } as GlobalAiConversation;
}

const called = (command: string) => native.calls.filter(([name]) => name === command);

beforeEach(() => {
  native.calls.length = 0;
  native.replies = {};
  native.desktop = true;
});

describe("a chat's history on this device", () => {
  it("loads the newest 50 messages first and says whether older ones remain", async () => {
    native.replies.agent_chats_messages_page = {
      messages: [JSON.stringify(message("m51")), "{broken", JSON.stringify(message("m52"))],
      beforeSeq: 51,
      hasOlder: true,
    };
    const page = await localChats.messagesPage("acct", "c1");
    expect(called("agent_chats_messages_page")[0]![1]).toEqual({
      account: "acct",
      conversation: "c1",
      beforeSeq: null,
      limit: 50,
    });
    expect(page).toEqual({
      messages: [message("m51"), message("m52")],
      beforeSeq: 51,
      hasOlder: true,
    });
  });

  it("asks for the page before the oldest one shown when scrolling up", async () => {
    native.replies.agent_chats_messages_page = { messages: [], beforeSeq: null, hasOlder: false };
    const page = await localChats.messagesPage("acct", "c1", 51);
    expect(called("agent_chats_messages_page")[0]![1]).toMatchObject({ beforeSeq: 51 });
    expect(page).toEqual({ messages: [], beforeSeq: undefined, hasOlder: false });
  });

  it("opens each saved chat with its newest page of messages", async () => {
    native.replies.agent_chats_list = [
      JSON.stringify({ ...chat("c1", []), messages: undefined }),
      JSON.stringify(chat("c2", [message("old")])),
      "not json",
    ];
    native.replies.agent_chats_messages_page = {
      messages: [JSON.stringify(message("m1"))],
      beforeSeq: 7,
      hasOlder: true,
    };
    const chats = await localChats.conversations("acct");
    expect(chats.map((c) => c.id)).toEqual(["c1", "c2"]);
    expect(chats[0]).toMatchObject({
      messages: [message("m1")],
      messageBeforeSeq: 7,
      hasOlderMessages: true,
    });
    expect(chats[1]).toMatchObject({ messages: [message("old")], hasOlderMessages: false });
  });

  it("saves only the messages that changed, and drops the ones deleted", async () => {
    const first = chat("c1", [message("a"), message("b"), message("c")]);
    await localChats.saveConversation("acct", first);
    native.calls.length = 0;

    await localChats.saveChangedConversation(
      "acct",
      chat("c1", [message("a"), message("b", "edited"), message("d")]),
    );
    const [put] = called("agent_chats_put");
    expect(JSON.parse(put![1].document as string)).not.toHaveProperty("messages");
    const [upsert] = called("agent_chats_messages_upsert");
    expect((upsert![1].messages as string[]).map((doc) => JSON.parse(doc).id)).toEqual(["b", "d"]);
    expect(upsert![1].deleted).toEqual(["c"]);
  });

  it("never stores a message's live activity line", async () => {
    await localChats.saveConversation(
      "acct",
      chat("c9", [message("a", "a", { activity: "Reading" })]),
    );
    const [upsert] = called("agent_chats_messages_upsert");
    expect(JSON.parse((upsert![1].messages as string[])[0]!)).not.toHaveProperty("activity");
  });

  it("writes no messages when nothing in them changed", async () => {
    const saved = chat("c3", [message("a")]);
    markStoredChats([saved], "acct");
    await localChats.saveChangedConversation("acct", chat("c3", [message("a")], { title: "New" }));
    expect(called("agent_chats_put")).toHaveLength(1);
    expect(called("agent_chats_messages_upsert")).toHaveLength(0);
  });

  it("deletes a chat with its notebook and shared copy", async () => {
    await localChats.deleteConversation("acct", "c1");
    expect(called("agent_chats_delete").map(([, args]) => args.kind)).toEqual([
      "conversation",
      "collaboration",
      "notebook",
    ]);
  });

  it("does nothing off the desktop app or without an account", async () => {
    native.desktop = false;
    expect(await localChats.conversations("acct")).toEqual([]);
    expect(await localChats.messagesPage("acct", "c1")).toEqual({ messages: [], hasOlder: false });
    await localChats.saveConversation("acct", chat("c1", [message("a")]));
    native.desktop = true;
    await localChats.saveFolder("", { id: "f" } as never);
    expect(native.calls).toEqual([]);
  });
});

describe("keeping unchanged chats as they were", () => {
  it("hands back the very same list when nothing changed", () => {
    const before = [chat("c1", [message("a")])];
    const next = [chat("c1", [message("a")])];
    expect(keepUnchangedChats(before, next)).toBe(before);
  });

  it("keeps unchanged messages of a chat that gained one", () => {
    const kept = message("a");
    const before = [chat("c1", [kept])];
    const result = keepUnchangedChats(before, [chat("c1", [message("a"), message("b")])]);
    expect(result).not.toBe(before);
    expect(result[0]!.messages[0]).toBe(kept);
    expect(result[0]!.messages).toHaveLength(2);
  });

  it("keeps the messages but takes the new title of a renamed chat", () => {
    const before = [chat("c1", [message("a")])];
    const result = keepUnchangedChats(before, [chat("c1", [message("a")], { title: "Renamed" })]);
    expect(result[0]!.title).toBe("Renamed");
    expect(result[0]!.messages).toBe(before[0]!.messages);
  });

  it("notices when older messages have since loaded", () => {
    const before = [chat("c1", [message("a")], { hasOlderMessages: true, messageBeforeSeq: 5 })];
    const result = keepUnchangedChats(before, [
      chat("c1", [message("a")], { messageBeforeSeq: 2 }),
    ]);
    expect(result[0]).not.toBe(before[0]);
  });

  it("takes a new list as it is when there was none", () => {
    const next = [chat("c1", [])];
    expect(keepUnchangedChats([], next)).toBe(next);
  });
});
