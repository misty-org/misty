import { expect, it, vi } from "vitest";
import { sayInBotGroup, sendBotToBot } from "./bot_errands";

const scout = { id: "b1", name: "Scout", default_device_id: "mini" };
const painter = { id: "b2", name: "Painter", default_device_id: "mini" };
const group = {
  id: "g1",
  name: "Release crew",
  bot_ids: ["b1", "b2"],
  revision: 1,
  archived_at: null,
  created_at: "",
  updated_at: "",
};

function world() {
  const calls: [string, Record<string, unknown>][] = [];
  const request = vi.fn(async (path: string, init?: { body?: unknown }) => {
    const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
    calls.push([path, body]);
    if (!path.includes("bot-conversations")) return body;
    return { ...body, id: body.group_id ? "standing" : "its_chat" };
  });
  return { calls, request: request as never, sign: vi.fn(async () => "proof") as never };
}

it("has the Bot itself ask the other one, in its one chat", async () => {
  const { calls, request, sign } = world();
  const { chatId } = await sendBotToBot(request, sign, {
    kind: "ask",
    from: scout,
    to: painter,
    text: " Which blue? ",
  });
  expect(calls.map(([path]) => path)).toEqual(["/me/bot-conversations", "/me/queued-messages"]);
  expect(chatId).toBe("its_chat");
  expect(calls[0]![1]).toEqual({ bot_id: "b1" });
  const args = JSON.parse(String(calls[1]![1].args)) as { session: string; text: string };
  expect(args).toMatchObject({ session: chatId, bot_id: "b1" });
  expect(args.text).toContain('my Bot "Painter" (Bot ID b2)');
  expect(args.text).toContain("bots_ask");
  expect(args.text.endsWith("\n\nWhich blue?")).toBe(true);
});

it("sends a group's message to the Bot it is for, in that Bot's conversation for the group", async () => {
  const { calls, request, sign } = world();
  await sayInBotGroup(request, sign, { group, bot: painter, text: "Finish it. " });
  expect(calls.map(([path]) => path)).toEqual([
    "/me/bot-conversations",
    "/me/queued-messages",
    "/me/bot-groups/g1/messages",
  ]);
  expect(calls[0]![1]).toMatchObject({ group_id: "g1", bot_id: "b2" });
  expect(JSON.parse(String(calls[1]![1].args))).toEqual({
    session: "standing",
    bot_id: "b2",
    text: "Finish it.",
    group_id: "g1",
  });
  expect(calls[2]![1]).toEqual({ body: "Finish it.", target_bot_id: "b2" });
});

it("keeps a message for no Bot as a note, and says nothing in the group when the Bot's computer can't", async () => {
  const note = world();
  await sayInBotGroup(note.request, note.sign, { group, text: "We ship on Friday." });
  expect(note.calls).toEqual([["/me/bot-groups/g1/messages", { body: "We ship on Friday." }]]);

  const homeless = world();
  await expect(
    sayInBotGroup(homeless.request, homeless.sign, {
      group,
      bot: { ...painter, default_device_id: null },
      text: "Finish it.",
    }),
  ).rejects.toThrow("Painter has no computer");
  expect(homeless.calls).toEqual([]);
});
