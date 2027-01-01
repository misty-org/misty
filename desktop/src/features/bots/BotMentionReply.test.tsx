import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { BotMentionReply } from "./BotMentionReply";

const mocks = vi.hoisted(() => ({ list: vi.fn(), publish: vi.fn(), update: vi.fn() }));
vi.mock("@misty/agent-kit/bots/botsApi", async (original) => ({
  ...(await original<object>()),
  listOwnerBotMentions: mocks.list,
  publishOwnerBotMention: mocks.publish,
  updateOwnerBotMention: mocks.update,
}));

const record = {
  id: "mention1",
  bot_id: "b1",
  source_message_id: "m1",
  draft_body: "",
  status: "pending",
  revision: 3,
};
const show = () =>
  render(
    <BotMentionReply
      botId="b1"
      mention={{ messageId: "m1", channel: "#general" }}
      draft="It shipped Friday."
    />,
  );

beforeEach(() => {
  vi.clearAllMocks();
  mocks.list.mockResolvedValue([{ ...record, source_message_id: "older" }, record]);
});
afterEach(cleanup);

it("stays private until the owner posts it, with the owner's edits", async () => {
  mocks.publish.mockResolvedValue({ mention: { ...record, status: "published" } });
  show();
  const box = await screen.findByLabelText<HTMLTextAreaElement>("Reply in #general");
  expect(box.value).toBe("It shipped Friday.");
  expect(mocks.publish).not.toHaveBeenCalled();
  fireEvent.change(box, { target: { value: " It shipped Thursday. " } });
  fireEvent.click(screen.getByRole("button", { name: "Post" }));
  expect(await screen.findByText("Posted in #general")).toBeTruthy();
  expect(mocks.publish.mock.calls[0]![1]).toEqual({
    botId: "b1",
    mentionId: "mention1",
    body: "It shipped Thursday.",
  });
});

it("can be dropped without posting", async () => {
  mocks.update.mockResolvedValue({ ...record, status: "dismissed" });
  show();
  fireEvent.click(await screen.findByRole("button", { name: "Drop" }));
  await waitFor(() => expect(screen.queryByTestId("bot-mention-reply")).toBeNull());
  expect(mocks.update.mock.calls[0]![1]).toMatchObject({
    status: "dismissed",
    expectedRevision: 3,
  });
  expect(mocks.publish).not.toHaveBeenCalled();
});
