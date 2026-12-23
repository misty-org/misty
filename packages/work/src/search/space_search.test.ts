import { expect, it, vi } from "vitest";
import { createSpaceSearch } from "./space_search";

const message = {
  id: "m1",
  sender_name: "Ana",
  content: [
    { type: "text", text: "Hello " },
    { type: "mention", label: "Sam" },
  ],
  conversation_id: "c1",
  thread_root_id: "m0",
  created_at: "2026-07-15T00:00:00Z",
};

it("says where each message was sent", async () => {
  const search = createSpaceSearch(async <T>() => ({ messages: [message] }) as T);
  expect(await search("s1", "hello", { tasks: false })).toEqual([
    {
      kind: "message",
      id: "m1",
      spaceId: "s1",
      title: "Ana",
      text: "Hello @Sam",
      conversationId: "c1",
      threadId: "m0",
      updatedAt: message.created_at,
    },
  ]);
});

it("fails only when nothing could be searched", async () => {
  const request = vi.fn().mockRejectedValue(new Error("down"));
  const search = createSpaceSearch(request);
  await expect(search("s1", "x")).rejects.toThrow("down");
  request.mockResolvedValueOnce({ messages: [message] });
  expect(await search("s1", "x")).toHaveLength(1);
});
