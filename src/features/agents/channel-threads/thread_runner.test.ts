import { afterEach, expect, it, vi } from "vitest";
import { setRealtimeConnectionId } from "@/api/realtime/realtime_extras";
import { threadAPI } from "./thread_api";
import { claimQueued, sendThreadMessage } from "./thread_runner";
import { useThreadStore } from "./thread_store";

vi.mock("./host_realtime", () => ({ hostConnectionId: () => "background-host" }));

const place = {
  spaceId: "space",
  channelId: "channel",
  projectId: "project",
  agentId: "agent",
  threadId: "thread",
};
const entry = { id: "entry", client_nonce: "nonce", sender_user_id: "me", body: {} };

afterEach(() => {
  setRealtimeConnectionId("");
  useThreadStore.setState({ threads: {} });
  vi.restoreAllMocks();
});

it("uses the desktop connection for chat even when the host is online", async () => {
  setRealtimeConnectionId("desktop");
  const send = vi.spyOn(threadAPI, "send").mockResolvedValue({ lease: false });
  await sendThreadMessage(place, place.agentId, "hello", { targetDeviceId: "mac" });
  expect(send.mock.calls[0]?.[3]).toMatchObject({
    connection_id: "desktop",
    target_device_id: "mac",
  });
});

it("does not silently send through the host when the desktop disconnects", async () => {
  const send = vi.spyOn(threadAPI, "send").mockResolvedValue({ lease: false });
  await expect(sendThreadMessage(place, place.agentId, "hello")).rejects.toThrow("isn't connected");
  expect(send).not.toHaveBeenCalled();
});

it("retries a failed request with the same nonce and replaces its failed bubble", async () => {
  setRealtimeConnectionId("desktop");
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
  const send = vi
    .spyOn(threadAPI, "send")
    .mockRejectedValueOnce(new Error("Lost response"))
    .mockResolvedValueOnce({ lease: false });
  const attempt = () => sendThreadMessage(place, place.agentId, "hello", { nonce: "msg_1" });
  const pending = () => useThreadStore.getState().threads.thread.pending;
  await expect(attempt()).rejects.toThrow("Lost response");
  expect(pending()).toMatchObject([
    { nonce: "msg_1", fromComposer: true, failed: "Lost response" },
  ]);
  const retried = attempt();
  expect(pending()).toHaveLength(1);
  expect(pending()[0]?.failed).toBeUndefined();
  await retried;
  expect(send.mock.calls.map((call) => call[3].client_nonce)).toEqual(["msg_1", "msg_1"]);
  expect(pending()).toEqual([]);
});

it("keeps targeted queue claims on the host and local claims on the desktop", async () => {
  setRealtimeConnectionId("desktop");
  const claim = vi.spyOn(threadAPI, "claim").mockResolvedValue({ lease: false });
  await claimQueued(place, place.agentId, entry, "local");
  await claimQueued(place, place.agentId, { ...entry, target_device_id: "mac" }, "remote");
  expect(claim.mock.calls.map((call) => call[4].connection_id)).toEqual([
    "desktop",
    "background-host",
  ]);
});

it("binds claims to versioned queue bodies without changing legacy requests", async () => {
  setRealtimeConnectionId("desktop");
  const claim = vi.spyOn(threadAPI, "claim").mockResolvedValue({ lease: false });
  await claimQueued(place, place.agentId, { ...entry, revision: "opaque" }, "draft");
  await claimQueued(place, place.agentId, entry, "legacy");
  expect(claim.mock.calls[0]?.[4]).toMatchObject({
    expected_revision: "opaque",
    body: { text: "draft" },
  });
  expect(claim.mock.calls[1]?.[4]).not.toHaveProperty("expected_revision");
});
