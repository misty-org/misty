import { expect, it, vi } from "vitest";
import { createMistyToolRouter, type MistyToolContext } from "./domains.js";

const invoke = (
  context: Partial<MistyToolContext>,
  text = "  Keep formatting\n",
  channelId = "general",
) =>
  createMistyToolRouter().call(
    "spaces",
    { action: "message_send", spaceId: "s", channelId, text },
    {
      spaceId: "s",
      agent: { id: "a", name: "Agent" },
      ...context,
    },
  );

it("can only prepare a private draft through the host and never calls the human API", async () => {
  const sendMessage = vi.fn();
  const clients = {
    spaces: { sendMessage },
  } as unknown as MistyToolContext["clients"];
  const draftMessage = vi.fn(async () => {});
  expect((await invoke({ clients })).isError).toBe(true);
  const result = await invoke({ clients, draftMessage });
  expect(result.isError).toBeUndefined();
  expect(JSON.parse(result.content[0]!.text)).toEqual({
    status: "draft",
    sent: false,
    reviewRequired: true,
    channelId: "general",
  });
  expect(draftMessage).toHaveBeenCalledTimes(1);
  expect(draftMessage).toHaveBeenCalledWith("general", "  Keep formatting\n", {
    spaceId: "s",
    replyToMessageId: undefined,
    threadRootId: undefined,
    mentionId: undefined,
  });
  expect(sendMessage).not.toHaveBeenCalled();
});

it("rejects unavailable destinations and invalid text without falling back to a send", async () => {
  const draftMessage = vi.fn(async () => {
    throw Error("Unavailable channel.");
  });
  for (const text of ["", " ", "x".repeat(3001), "ok"]) {
    expect((await invoke({ draftMessage }, text, "team")).isError).toBe(true);
  }
  expect(draftMessage).toHaveBeenCalledOnce();
});
