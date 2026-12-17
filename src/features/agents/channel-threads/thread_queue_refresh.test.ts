import { afterEach, expect, it, vi } from "vitest";
import { threadAPI } from "./thread_api";
import { refreshQueue, useThreadStore } from "./thread_store";
import type { AgentQueueEntryRow } from "./thread_types";
const place = {
  spaceId: "space",
  channelId: "channel",
  agentId: "agent",
  threadId: "thread",
  projectId: "project",
};
const row = (id: string, position: number): AgentQueueEntryRow => ({
  id,
  thread_id: "thread",
  sender_user_id: "me",
  body: { text: id },
  position,
  client_nonce: id,
  created_at: "",
  edited_at: null,
});
afterEach(() => {
  vi.restoreAllMocks();
  useThreadStore.setState({ threads: {} });
});
it("keeps the latest positions and targets despite unchanged edit dates and a late response", async () => {
  useThreadStore.setState({
    threads: {
      thread: {
        place,
        messages: [],
        hasOlder: false,
        loaded: true,
        queue: [],
        pins: {},
        pinned: [],
        pinsLoaded: true,
        live: {},
        pending: [],
      },
    },
  });
  const original = { entries: [row("a", 1), row("b", 2)] };
  let resume!: () => void;
  const api = vi
    .spyOn(threadAPI, "queue")
    .mockResolvedValueOnce(original)
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resume = () => resolve(original);
        }),
    )
    .mockResolvedValueOnce({ entries: [row("a", 2), { ...row("b", 1), target_device_id: "Mac" }] });
  await refreshQueue(place);
  const slow = refreshQueue(place);
  await refreshQueue(place);
  resume();
  await slow;
  expect(api).toHaveBeenCalledTimes(3);
  const queue = useThreadStore.getState().threads.thread.queue;
  expect(queue.map((x) => [x.row.id, x.row.position, x.row.target_device_id])).toEqual([
    ["b", 1, "Mac"],
    ["a", 2, undefined],
  ]);
});
