import { expect, it, vi } from "vitest";
import { askBotAboutMention, mentionOf, mentionPrompt } from "./bot_mentions";

const mention = {
  spaceId: "s1",
  channel: "#design (old)",
  messageId: "m1",
  conversationId: "c1",
  threadOf: "root",
  text: "@Scout what changed?\n\nSince Monday.",
};

it("reads the message back out of what the Bot was sent", () => {
  expect(mentionOf(mentionPrompt(mention))).toEqual({
    channel: "#design (old)",
    messageId: "m1",
    text: "@Scout what changed?\n\nSince Monday.",
  });
  expect(mentionOf(mentionPrompt({ ...mention, threadOf: undefined }))?.text).toBe(mention.text);
});

it("takes nothing a person typed for a mention", () => {
  expect(mentionOf("What changed?")).toBeNull();
  expect(mentionOf("Space mention in #design (Space s1).\nhello")).toBeNull();
});

it("asks in the Bot's one chat, on the Bot's computer", async () => {
  const calls: [string, Record<string, unknown>][] = [];
  const request = vi.fn(async (path: string, init?: { body?: unknown }) => {
    const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
    calls.push([path, body]);
    if (path.includes("mentions")) return { mention: { id: "bm1", source_message_id: "m1" } };
    return path.includes("bot-conversations") ? { id: "its_chat", ...body } : body;
  });
  const sign = vi.fn(async () => "proof");
  const bot = { id: "b1", name: "Scout", default_device_id: "mini" };
  const { chatId } = await askBotAboutMention(request as never, sign as never, bot, mention);

  expect(calls).toHaveLength(3);
  expect(chatId).toBe("its_chat");
  expect(calls[1]).toEqual(["/me/bot-conversations", { bot_id: "b1" }]);
  expect(calls[2]![1]).toMatchObject({ op: "bot.message", target_device_id: "mini" });
  expect(JSON.parse(String(calls[2]![1].args))).toEqual({
    session: chatId,
    bot_id: "b1",
    text: mentionPrompt(mention),
  });
});

it("says so before anything is sent when the Bot has no computer", async () => {
  const request = vi.fn();
  const bot = { id: "b1", name: "Scout", default_device_id: null };
  await expect(
    askBotAboutMention(request as never, vi.fn() as never, bot, mention),
  ).rejects.toThrow("Scout has no computer");
  expect(request).not.toHaveBeenCalled();
});
