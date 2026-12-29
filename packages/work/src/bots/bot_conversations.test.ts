import { describe, expect, it, vi } from "vitest";
import {
  botConversationOf,
  botSummary,
  hasNews,
  readBotConversation,
  type BotConversation,
} from "./bot_conversations";
import { listWaiting, seenWaiting } from "./waiting";

const chat = (id: string, more: Partial<BotConversation> = {}) =>
  botConversationOf({ id, bot_id: "b1", created_at: `2026-12-26T0${id}:00:00Z`, ...more });

describe("a Bot in the list", () => {
  it("shows its one chat, and the state that needs the owner most", () => {
    const all = [
      chat("3", { last_text: "Done" }),
      chat("2", { state: "waiting", group_id: "g1", unread: true }),
      chat("4", { state: "failed", archived_at: "2026-12-26T05:00:00Z", unread: true }),
      chat("5", { bot_id: "b2", state: "failed", unread: true }),
    ];
    const summary = botSummary(all, "b1");
    expect(summary).toMatchObject({ state: "waiting", unread: false });
    expect(summary.chat?.last_text).toBe("Done");
    expect(botSummary(all, "b3")).toEqual({ chat: undefined, state: "idle", unread: false });
    expect(all.filter(hasNews).map((item) => item.id)).toEqual(["5"]);
  });

  it("reads a row with nothing in it yet as a quiet conversation", () => {
    expect(chat("1")).toMatchObject({
      state: "idle",
      last_from: "you",
      last_at: "2026-12-26T01:00:00Z",
      unread: false,
      archived_at: null,
    });
  });
});

it("marks a conversation read", async () => {
  const request = vi.fn(async () => ({ id: "a/b" }));
  await readBotConversation(request as never, "a/b");
  expect(request).toHaveBeenCalledWith("/me/bot-conversations/a%2Fb", {
    method: "PATCH",
    body: '{"read":true}',
  });
});

describe("what waits for the owner", () => {
  it("puts what blocks work first, then the newest", async () => {
    const at = (hour: number) => `2026-12-26T0${hour}:00:00Z`;
    const request = vi.fn(async () => ({
      items: [
        { id: "old", kind: "finished", created_at: at(1) },
        { id: "new", kind: "failed", created_at: at(4) },
        { id: "ask", kind: "question", created_at: at(2), question: { id: "q1" } },
        { id: "sign", kind: "sign_in", created_at: at(3) },
      ],
    }));
    const items = await listWaiting(request as never);
    expect(items.map((item) => item.id)).toEqual(["sign", "ask", "new", "old"]);
    expect(items[1]!.question?.id).toBe("q1");
    expect(items[2]!.question).toBeNull();
  });

  it("takes something seen off the list", async () => {
    const request = vi.fn(async () => undefined);
    await seenWaiting(request as never, "w1");
    expect(request).toHaveBeenCalledWith("/me/waiting/w1/seen", { method: "POST", body: "{}" });
  });
});
